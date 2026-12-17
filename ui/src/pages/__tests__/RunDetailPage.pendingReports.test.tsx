import React from "react";
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { MemoryRouter, Route, Routes, useNavigate } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ko } from "../../i18n/ko";
import { RunDetailPage } from "../RunDetailPage";

const STEP = "01HX0000000000000000000B01";
const YAML = `version: 1
name: x
cookie_jar: auto
variables: {}
steps:
  - id: ${STEP}
    name: b1
    type: http
    request:
      method: GET
      url: http://t/b
`;
const PROFILE = { vus: 50, ramp_up_seconds: 0, duration_seconds: 60 };
const QA = { worker_id: "w3", number: 3, hostname: "QA-PC-07" };

const HEAD = "부하기 1대의 마지막 보고를 받는 중";
const SUB = "다 받으면 아래 값이 한 번 갱신됩니다.";
const READING = "마지막 보고까지 넣은 값을 읽는 중";
const FAILED =
  "마지막 보고까지 넣은 값을 읽지 못했습니다. 아래는 그 전까지의 값입니다. 화면을 새로고침해 주세요.";

const json = (body: unknown, code = 200) =>
  new Response(JSON.stringify(body), {
    status: code,
    headers: { "content-type": "application/json" },
  });

function runBody(id: string, status: string, pending: unknown[] | null) {
  return {
    id,
    scenario_id: "S",
    scenario_yaml: YAML,
    status,
    profile: PROFILE,
    env: {},
    started_at: 100,
    created_at: 99,
    ended_at: status === "running" ? null : 400,
    ...(status === "aborted" ? { message: "사용자 중단" } : {}),
    ...(pending ? { reports_pending: pending } : {}),
  };
}

const HEALTH = {
  state: "measured",
  origin_ts: 100,
  overloaded_seconds: 0,
  measured_seconds: 3,
  interval_count: 0,
  workers: [
    {
      worker_id: "w3",
      hostname: "QA-PC-07",
      state: "measured",
      cpu_count: 8,
      total_mem_bytes: 1000,
      clock_offset_ms: null,
      clock_error_ms: null,
      clock_applied_ms: null,
      overloaded_seconds: 0,
      delay_max_us: 100,
      proc_cpu_max_permille: 10,
      sys_cpu_max_permille: 20,
      intervals: [],
    },
  ],
};

const SECONDS = {
  origin_ts: 100,
  workers: [
    {
      worker_id: "w3",
      t: [0, 1, 2],
      delay_max_us: [100, 100, 100],
      proc_cpu_permille: [10, 20, 30],
      sys_cpu_permille: [50, 60, 50],
      proc_mem_bytes: [null, null, null],
      used_mem_bytes: [null, null, null],
      swap_used_bytes: [0, 0, 0],
      cause: [null, null, null],
    },
  ],
};

function reportBody(id: string, count: number, pending: boolean) {
  return {
    run: {
      id,
      scenario_id: "S",
      status: "aborted",
      profile: PROFILE,
      env: {},
      started_at: 100,
      ended_at: 105,
      created_at: 99,
    },
    scenario_yaml: YAML,
    summary: {
      count,
      errors: 0,
      rps: 20,
      duration_seconds: 5,
      mean_ms: 18,
      p50_ms: 10,
      p95_ms: 25,
      p99_ms: 35,
    },
    steps: [],
    status_distribution: {},
    windows: [],
    if_breakdown: [],
    verdict: null,
    dropped: 0,
    worker_health: HEALTH,
    ...(pending ? { reports_pending: true } : {}),
  };
}

const metricsBody = (count: number) => ({
  run_id: "R",
  windows: [{ ts_second: 100, step_id: STEP, count, error_count: 0, status_counts: {} }],
});

type Reply = () => Response | Promise<Response>;
const replies: {
  run: Reply;
  report: Reply;
  reportWhole: Reply;
  metrics: Reply;
  runQ: Reply;
  reportQ: Reply;
} = {
  run: () => json({}, 404),
  report: () => json({}, 404),
  reportWhole: () => json({}, 404),
  metrics: () => json({}, 404),
  runQ: () => json({}, 404),
  reportQ: () => json({}, 404),
};

let reportAt: number[] = [];
let runAt: number[] = [];
let metricsAt: number[] = [];
let secondsCalls = 0;
let metricsQCalls = 0;
let wholeCalls = 0;

const fetchMock = vi.fn();

/** 손에 쥔 응답 — `release`를 부를 때 끝난다. */
function held() {
  let release: (r: Response) => void = () => {};
  const promise = new Promise<Response>((res) => {
    release = res;
  });
  return { promise, release };
}

let goto: (to: string) => void = () => {};
function Nav() {
  const nav = useNavigate();
  goto = (to) => nav(to);
  return null;
}

function renderPage() {
  // 앱(App.tsx)과 같은 재시도 1번.
  const qc = new QueryClient({ defaultOptions: { queries: { retry: 1 } } });
  return render(
    <React.StrictMode>
      <QueryClientProvider client={qc}>
        <MemoryRouter initialEntries={["/runs/R"]}>
          <Nav />
          <Routes>
            <Route path="/runs/:id" element={<RunDetailPage />} />
          </Routes>
        </MemoryRouter>
      </QueryClientProvider>
    </React.StrictMode>,
  );
}

// 100ms씩 넘긴다 — 한 번에 크게 넘기면 그 안에서 React가 다시 그리지 않는다.
async function pass(ms: number) {
  for (let t = 0; t < ms; t += 100) {
    await act(async () => {
      await vi.advanceTimersByTimeAsync(100);
    });
  }
}

const notice = () => screen.queryByText(HEAD)?.closest('[role="status"]') ?? null;
const totalCard = () =>
  within(screen.getByTestId("run-cards"))
    .getByText(ko.runDetail.cardTotalRequests)
    .closest("[data-card]");

beforeEach(() => {
  vi.useFakeTimers();
  reportAt = [];
  runAt = [];
  metricsAt = [];
  secondsCalls = 0;
  metricsQCalls = 0;
  wholeCalls = 0;
  replies.metrics = () => json(metricsBody(10));
  replies.runQ = () => json(runBody("Q", "completed", null));
  replies.reportQ = () => json(reportBody("Q", 5005, false));
  fetchMock.mockReset();
  vi.stubGlobal("fetch", fetchMock);
  fetchMock.mockImplementation(async (url: string) => {
    if (/\/runs\/R$/.test(url)) {
      runAt.push(Date.now());
      return replies.run();
    }
    if (/\/runs\/R\/report$/.test(url)) {
      reportAt.push(Date.now());
      return replies.report();
    }
    if (/\/runs\/R\/report\?basis=whole$/.test(url)) {
      wholeCalls += 1;
      return replies.reportWhole();
    }
    if (/\/runs\/R\/metrics$/.test(url)) {
      metricsAt.push(Date.now());
      return replies.metrics();
    }
    if (/\/runs\/Q$/.test(url)) return replies.runQ();
    if (/\/runs\/Q\/report$/.test(url)) return replies.reportQ();
    if (/\/runs\/Q\/metrics$/.test(url)) {
      metricsQCalls += 1;
      return json(metricsBody(3));
    }
    if (url.includes("worker_id=")) {
      secondsCalls += 1;
      return json(SECONDS);
    }
    if (url.endsWith("/api/scenarios/S"))
      return json({
        id: "S",
        name: "x",
        yaml: YAML,
        version: 1,
        created_at: 1,
        updated_at: 1,
        group: null,
      });
    return json({}, 404);
  });
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe("RunDetailPage — 마지막 보고를 받는 동안", () => {
  it("notice_then_single_refetch", async () => {
    replies.run = () => json(runBody("R", "aborted", [QA]));
    replies.report = () => json(reportBody("R", 7001, true));
    renderPage();
    await pass(500);

    const box = notice();
    expect(box).not.toBeNull();
    expect(box).toHaveTextContent(`${HEAD} — 부하기 3 · QA-PC-07`);
    expect(box).toHaveTextContent(SUB);
    expect(screen.getByText("7,001")).toBeInTheDocument();
    // 중단 사유 아래, 리포트 위.
    const reason = screen.getByText(/사용자 중단/);
    expect(reason.compareDocumentPosition(box!)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
    expect(box!.compareDocumentPosition(screen.getByText("7,001"))).toBe(
      Node.DOCUMENT_POSITION_FOLLOWING,
    );
    await pass(3000);
    expect(reportAt).toHaveLength(1);

    const second = held();
    replies.report = () => second.promise;
    replies.run = () => json(runBody("R", "aborted", null));
    await pass(2000);
    expect(reportAt).toHaveLength(2);
    // 다시 읽는 동안에도 앞 값과 마지막으로 받은 이름이 남는다.
    expect(notice()).toHaveTextContent("부하기 3 · QA-PC-07");
    expect(screen.getByText("7,001")).toBeInTheDocument();

    second.release(json(reportBody("R", 9009, false)));
    await pass(500);
    expect(screen.getByText("9,009")).toBeInTheDocument();
    expect(screen.queryByText("7,001")).toBeNull();
    expect(notice()).toBeNull();
    const runs = runAt.length;
    await pass(5000);
    expect(reportAt).toHaveLength(2);
    expect(runAt).toHaveLength(runs);
  });

  it("first_report_still_loading_when_pending_clears", async () => {
    const first = held();
    replies.run = () => json(runBody("R", "aborted", [QA]));
    replies.report = () => first.promise;
    renderPage();
    await pass(500);
    expect(notice()).not.toBeNull();
    expect(screen.getByText(ko.runDetail.reportGenerating)).toBeInTheDocument();

    replies.run = () => json(runBody("R", "aborted", null));
    await pass(2000);
    replies.report = () => json(reportBody("R", 9009, false));
    first.release(json(reportBody("R", 7001, true)));
    await pass(3000);
    expect(screen.getByText("9,009")).toBeInTheDocument();
    expect(screen.queryByText("7,001")).toBeNull();
    expect(notice()).toBeNull();
    expect(reportAt).toHaveLength(2);
  });

  it("returning_to_run_refetches_partial_report", async () => {
    replies.run = () => json(runBody("R", "aborted", [QA]));
    replies.report = () => json(reportBody("R", 7001, true));
    renderPage();
    await pass(500);
    expect(screen.getByText("7,001")).toBeInTheDocument();

    act(() => goto("/runs/Q"));
    await pass(500);
    expect(screen.getByText("5,005")).toBeInTheDocument();
    expect(notice()).toBeNull();

    replies.run = () => json(runBody("R", "aborted", null));
    replies.report = () => json(reportBody("R", 9009, false));
    act(() => goto("/runs/R"));
    await pass(3000);
    expect(screen.getByText("9,009")).toBeInTheDocument();
    expect(notice()).toBeNull();
    expect(reportAt).toHaveLength(2);
  });

  it("failed_refetch_stops — 리포트", async () => {
    replies.run = () => json(runBody("R", "aborted", [QA]));
    replies.report = () => json(reportBody("R", 7001, true));
    renderPage();
    await pass(500);
    replies.run = () => json(runBody("R", "aborted", null));
    replies.report = () => json({ error: "boom" }, 500);
    await pass(4000);
    const box = screen.getByText(FAILED).closest('[role="status"]');
    expect(box).toHaveClass("bg-amber-50");
    expect(screen.queryByText(HEAD)).toBeNull();
    expect(screen.getByText("7,001")).toBeInTheDocument();

    const before = { report: reportAt.length, run: runAt.length };
    expect(before.report).toBe(3); // 첫 읽기 + 실패 + 재시도
    await pass(10_000);
    expect(reportAt).toHaveLength(before.report);
    expect(runAt).toHaveLength(before.run);
    expect(screen.getByText(FAILED)).toBeInTheDocument();
  });

  it("failed_refetch_stops — 받는 중에 run", async () => {
    replies.run = () => json(runBody("R", "aborted", [QA]));
    replies.report = () => json(reportBody("R", 7001, true));
    renderPage();
    await pass(500);
    replies.run = () => json({ error: "boom" }, 500);
    await pass(4000);
    expect(screen.getByText(FAILED)).toBeInTheDocument();
    expect(screen.getByText("7,001")).toBeInTheDocument();
    expect(screen.queryByText("boom")).toBeNull();

    const before = { report: reportAt.length, run: runAt.length };
    expect(before).toEqual({ report: 1, run: 3 });
    await pass(10_000);
    expect({ report: reportAt.length, run: runAt.length }).toEqual(before);
  });

  it("run 읽기가 실패해도 다 찬 리포트를 받았으면 안내가 없다", async () => {
    const first = held();
    replies.run = () => json(runBody("R", "aborted", [QA]));
    replies.report = () => first.promise;
    renderPage();
    await pass(500);
    replies.run = () => json({ error: "boom" }, 500);
    await pass(4000);
    expect(runAt).toHaveLength(3); // 첫 읽기 + 실패 + 재시도
    first.release(json(reportBody("R", 9009, false)));
    await pass(500);
    expect(screen.getByText("9,009")).toBeInTheDocument();
    expect(screen.queryByText(FAILED)).toBeNull();
    expect(notice()).toBeNull();
  });

  it("run 읽기가 실패한 뒤 기준을 바꿔 다시 읽는 동안에도 안내가 없다", async () => {
    const first = held();
    replies.run = () => json(runBody("R", "aborted", [QA]));
    replies.report = () => first.promise;
    renderPage();
    await pass(500);
    replies.run = () => json({ error: "boom" }, 500);
    await pass(4000);
    first.release(json(reportBody("R", 9009, false)));
    await pass(500);
    expect(screen.getByText("9,009")).toBeInTheDocument();

    const whole = held();
    replies.reportWhole = () => whole.promise;
    act(() => goto("/runs/R?basis=whole"));
    await pass(500);
    expect(wholeCalls).toBe(1);
    expect(screen.getByText("9,009")).toBeInTheDocument();
    expect(screen.queryByText(FAILED)).toBeNull();
    expect(notice()).toBeNull();

    whole.release(json(reportBody("R", 8008, false)));
    await pass(500);
    expect(screen.getByText("8,008")).toBeInTheDocument();
    expect(screen.queryByText(FAILED)).toBeNull();
  });

  it("다른 run으로 옮기면 앞 run의 부하기 이름을 쓰지 않는다", async () => {
    replies.run = () => json(runBody("R", "aborted", [QA]));
    replies.report = () => json(reportBody("R", 7001, true));
    replies.runQ = () => json(runBody("Q", "aborted", null));
    replies.reportQ = () => json(reportBody("Q", 5005, true));
    renderPage();
    await pass(500);
    expect(notice()).toHaveTextContent("QA-PC-07");
    act(() => goto("/runs/Q"));
    await pass(500);
    expect(screen.getByText("5,005")).toBeInTheDocument();
    expect(screen.getByText(READING)).toBeInTheDocument();
    expect(notice()).toBeNull();
  });

  it("report_key_persisting_is_paced", async () => {
    replies.run = () => json(runBody("R", "aborted", null));
    replies.report = () => json(reportBody("R", 7001, true));
    renderPage();
    await pass(5000);
    expect(reportAt.length).toBeGreaterThanOrEqual(3);
    const gaps = reportAt.slice(1).map((t, i) => t - reportAt[i]);
    expect(Math.min(...gaps)).toBeGreaterThanOrEqual(1000);
    // 남은 보고 목록을 받은 적이 없으면 한 줄만.
    const box = screen.getByText(READING).closest('[role="status"]');
    expect(box).toHaveTextContent(new RegExp(`^${READING}$`));
  });

  it("리포트를 한 번도 못 읽고 실패하면 지금의 오류 글만 보인다", async () => {
    replies.run = () => json(runBody("R", "aborted", [QA]));
    replies.report = () => json({ error: "boom" }, 500);
    renderPage();
    await pass(3000);
    expect(screen.getByText(`${ko.runDetail.reportLoadFailed}: boom`)).toBeInTheDocument();
    expect(notice()).toBeNull();
    expect(screen.queryByText(FAILED)).toBeNull();
  });

  it("notice_hidden_for_settled_run", async () => {
    replies.run = () => json(runBody("R", "aborted", null));
    replies.report = () => json(reportBody("R", 9009, false));
    renderPage();
    await pass(5000);
    expect(screen.getByText("9,009")).toBeInTheDocument();
    expect(notice()).toBeNull();
    expect(screen.queryByText(READING)).toBeNull();
    expect(reportAt).toHaveLength(1);
    expect(runAt).toHaveLength(1);
  });

  it("펼친 초별 부하기 그래프도 다 받으면 한 번 다시 읽는다", async () => {
    replies.run = () => json(runBody("R", "aborted", [QA]));
    replies.report = () => json(reportBody("R", 7001, true));
    renderPage();
    await pass(500);
    const details = screen.getByText(ko.workerHealth.secondsTitle).closest("details")!;
    details.open = true;
    fireEvent(details, new Event("toggle"));
    await pass(500);
    expect(secondsCalls).toBe(1);

    replies.run = () => json(runBody("R", "aborted", null));
    replies.report = () => json(reportBody("R", 9009, false));
    await pass(3000);
    expect(screen.getByText("9,009")).toBeInTheDocument();
    expect(secondsCalls).toBe(2);
  });
});

describe("RunDetailPage — 끝난 뒤의 위쪽 카드", () => {
  it("cards_refresh_when_run_settles", async () => {
    replies.run = () => json(runBody("R", "running", null));
    replies.metrics = () => json(metricsBody(10));
    replies.report = () => json(reportBody("R", 9009, false));
    renderPage();
    await pass(500);
    expect(totalCard()).toHaveTextContent("10");

    // 이 뒤의 지표 요청은 손에 쥔다: 끝나기 전에 나간 폴링에는 옛 값, 그 뒤 요청에는 새 값.
    const inFlight: ReturnType<typeof held>[] = [];
    replies.metrics = () => {
      const h = held();
      inFlight.push(h);
      return h.promise;
    };
    await pass(1000);
    expect(inFlight).toHaveLength(1);
    replies.run = () => json(runBody("R", "aborted", null));
    await pass(1500);
    expect(inFlight).toHaveLength(2);
    inFlight[0].release(json(metricsBody(10)));
    inFlight[1].release(json(metricsBody(77)));
    await pass(500);
    expect(totalCard()).toHaveTextContent("77");
    await pass(3000);
    expect(inFlight).toHaveLength(2);
  });

  it("cards_refresh_when_run_settles — 첫 지표 요청이 끝나지 않은 채 끝남", async () => {
    const inFlight: ReturnType<typeof held>[] = [];
    replies.metrics = () => {
      const h = held();
      inFlight.push(h);
      return h.promise;
    };
    replies.run = () => json(runBody("R", "running", null));
    replies.report = () => json(reportBody("R", 9009, false));
    renderPage();
    await pass(500);
    expect(inFlight).toHaveLength(1);
    replies.run = () => json(runBody("R", "aborted", null));
    await pass(1500);
    expect(inFlight).toHaveLength(2);
    inFlight[0].release(json(metricsBody(10)));
    inFlight[1].release(json(metricsBody(77)));
    await pass(500);
    expect(totalCard()).toHaveTextContent("77");
  });

  it("남은 보고가 비워질 때도 한 번 다시 읽는다", async () => {
    replies.run = () => json(runBody("R", "aborted", [QA]));
    replies.report = () => json(reportBody("R", 7001, true));
    renderPage();
    await pass(3000);
    expect(metricsAt).toHaveLength(1);
    expect(totalCard()).toHaveTextContent("10");
    replies.run = () => json(runBody("R", "aborted", null));
    replies.report = () => json(reportBody("R", 9009, false));
    replies.metrics = () => json(metricsBody(77));
    await pass(3000);
    expect(metricsAt).toHaveLength(2);
    expect(totalCard()).toHaveTextContent("77");
  });

  it("실행 중인 run에서 이미 끝난 run으로 옮기면 지표를 한 번만 읽는다", async () => {
    replies.run = () => json(runBody("R", "running", null));
    renderPage();
    await pass(500);
    expect(totalCard()).toHaveTextContent("10");
    act(() => goto("/runs/Q"));
    await pass(5000);
    expect(screen.getByText("5,005")).toBeInTheDocument();
    expect(metricsQCalls).toBe(1);
  });

  it("처음부터 끝난 run은 지표를 한 번만 읽는다", async () => {
    replies.run = () => json(runBody("R", "aborted", null));
    replies.report = () => json(reportBody("R", 9009, false));
    renderPage();
    await pass(5000);
    expect(totalCard()).toHaveTextContent("10");
    expect(metricsAt).toHaveLength(1);
  });
});
