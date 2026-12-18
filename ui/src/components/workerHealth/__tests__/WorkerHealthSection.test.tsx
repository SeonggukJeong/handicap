import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen, within } from "@testing-library/react";
import type { ReactNode } from "react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router-dom";
import { describe, expect, it, vi } from "vitest";
import { ko } from "../../../i18n/ko";
import { WorkerHealthReportSchema, type Report } from "../../../api/schemas";
import { ReportView } from "../../report/ReportView";
import { WorkerHealthSection } from "../WorkerHealthSection";

vi.mock("../../../api/download", () => ({
  downloadFile: vi.fn(() => Promise.resolve()),
  downloadJson: vi.fn(() => Promise.resolve()),
}));
vi.mock("../../../api/hooks", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../../api/hooks")>()),
  useRunJennifer: () => ({ data: null, isError: false }),
}));

const t = ko.workerHealth;

function worker(id: string, over: Record<string, unknown> = {}) {
  return {
    worker_id: id,
    hostname: null,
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
    ...over,
  };
}

function interval(start: number, length: number, over: Record<string, unknown> = {}) {
  return {
    start_s: start,
    end_s: start + length - 1,
    length_s: length,
    overloaded_seconds: length,
    cause: "other_programs",
    delay_max_us: 52_000,
    proc_cpu_max_permille: 150,
    sys_cpu_max_permille: 950,
    swap_growth_bytes: null,
    ...over,
  };
}

function wh(workers: unknown[], over: Record<string, unknown> = {}) {
  return WorkerHealthReportSchema.parse({
    state: "measured",
    origin_ts: 100,
    overloaded_seconds: 10,
    measured_seconds: 300,
    interval_count: 1,
    workers,
    ...over,
  });
}

function withQuery(ui: ReactNode) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return <QueryClientProvider client={qc}>{ui}</QueryClientProvider>;
}

function section(w: ReturnType<typeof wh> | undefined) {
  return render(withQuery(<WorkerHealthSection runId="R1" workerHealth={w} basis={undefined} />));
}

function manyIntervals(n: number) {
  return Array.from({ length: n }, (_, i) => interval(i * 10, 20 - i));
}

function intervalTable() {
  return screen
    .queryAllByRole("table")
    .find((tb) => within(tb).queryByRole("columnheader", { name: t.colInterval }));
}

describe("WorkerHealthSection", () => {
  it("옛 run 한 줄", () => {
    section(undefined);
    const region = screen.getByRole("region", { name: t.title });
    expect(within(region).getByText(t.reportNone)).toBeInTheDocument();
    expect(within(region).getByText(new RegExp(t.reportNoneOldRun))).toBeInTheDocument();
  });

  it("부하를 시작하지 않은 run은 「옛 버전」 대신 시작 안 함 문장", () => {
    const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={qc}>
        <WorkerHealthSection runId="R1" workerHealth={undefined} basis={undefined} notStarted />
      </QueryClientProvider>,
    );
    const region = screen.getByRole("region", { name: t.title });
    expect(within(region).getByText(new RegExp(t.reportNoneNotStarted))).toBeInTheDocument();
    expect(within(region).queryByText(new RegExp(t.reportNoneOldRun))).not.toBeInTheDocument();
  });

  it("ReportView는 started_at이 null이면 시작 안 함 문장을 쓴다", () => {
    const report = {
      run: {
        id: "R1",
        scenario_id: "S1",
        status: "failed",
        profile: { vus: 1, ramp_up_seconds: 0, duration_seconds: 2 },
        env: {},
        started_at: null,
        ended_at: 102,
        created_at: 99,
      },
      scenario_yaml: "version: 1\nname: x\ncookie_jar: auto\nvariables: {}\nsteps: []\n",
      summary: {
        count: 0,
        errors: 0,
        rps: 0,
        duration_seconds: 0,
        mean_ms: 0,
        p50_ms: 0,
        p95_ms: 0,
        p99_ms: 0,
      },
      windows: [],
      steps: [],
      status_distribution: {},
      dropped: 0,
    } as unknown as Report;
    render(
      withQuery(
        <MemoryRouter>
          <ReportView report={report} profile={report.run.profile as never} />
        </MemoryRouter>,
      ),
    );
    const region = screen.getByRole("region", { name: t.title });
    expect(within(region).getByText(new RegExp(t.reportNoneNotStarted))).toBeInTheDocument();
  });

  it("과부하 없음 한 줄", () => {
    section(wh([worker("a")], { overloaded_seconds: 0, interval_count: 0 }));
    const region = screen.getByRole("region", { name: t.title });
    expect(within(region).getByText(t.reportOk)).toBeInTheDocument();
    expect(region).toHaveTextContent("실행하는 동안 부하기 처리 지연 최대 0.1ms");
    expect(intervalTable()).toBeUndefined();
  });

  it("과부하: 경고와 표", () => {
    section(wh([worker("a", { intervals: [interval(10, 20)] })], { overloaded_seconds: 20 }));
    expect(screen.getByText(/부하기 과부하 구간 1곳 · 모두 20초/)).toBeInTheDocument();
    expect(screen.getByText(t.reportWarnBody)).toBeInTheDocument();
    expect(
      within(intervalTable()!).queryByRole("columnheader", { name: t.colWorker }),
    ).not.toBeInTheDocument();
    for (const name of [
      t.colInterval,
      t.colLength,
      t.colCause,
      t.colDelayMax,
      t.procCpu,
      t.sysCpu,
      t.colSwapGrowth,
    ]) {
      expect(within(intervalTable()!).getByRole("columnheader", { name })).toBeInTheDocument();
    }
    const body = within(intervalTable()!).getAllByRole("row")[1];
    expect(within(body).getByText("10초 – 29초")).toBeInTheDocument();
    expect(within(body).getByText("20초")).toBeInTheDocument();
    expect(within(body).getByText(t.causeLong.other_programs)).toBeInTheDocument();
    expect(within(body).getByText("52ms")).toBeInTheDocument();
    expect(within(body).getByText("15%")).toBeInTheDocument();
    expect(within(body).getByText("95%")).toBeInTheDocument();
    expect(within(body).getByText("—")).toBeInTheDocument();
  });

  it("여러 대면 「부하기」 칸", () => {
    section(
      wh([
        worker("a", { hostname: "pc1", intervals: [interval(10, 20)] }),
        worker("b", { hostname: "pc2" }),
      ]),
    );
    expect(
      within(intervalTable()!).getByRole("columnheader", { name: t.colWorker }),
    ).toBeInTheDocument();
    const cell = within(intervalTable()!).getByRole("cell", { name: "부하기 1 · pc1" });
    expect(cell).toBeInTheDocument();
  });

  it("구간 12곳: 10줄 + 「나머지 2곳 보기」 → 누르면 12줄, 단추 없음", async () => {
    const user = userEvent.setup();
    section(wh([worker("a", { intervals: manyIntervals(12) })], { interval_count: 12 }));
    expect(within(intervalTable()!).getAllByRole("row")).toHaveLength(1 + 10);
    await user.click(screen.getByRole("button", { name: t.moreIntervals(2) }));
    expect(within(intervalTable()!).getAllByRole("row")).toHaveLength(1 + 12);
    expect(screen.queryByRole("button", { name: /곳 보기/ })).not.toBeInTheDocument();
  });

  it("구간 10곳이면 단추가 없다", () => {
    section(wh([worker("a", { intervals: manyIntervals(10) })], { interval_count: 10 }));
    expect(within(intervalTable()!).getAllByRole("row")).toHaveLength(1 + 10);
    expect(screen.queryByRole("button", { name: /곳 보기/ })).not.toBeInTheDocument();
  });

  it("기록되지 않은 run의 두 문장", () => {
    const { unmount } = section(
      wh([worker("a", { state: "pending" })], { state: "none", origin_ts: null }),
    );
    expect(screen.getByText(t.reportNoSeconds)).toBeInTheDocument();
    expect(screen.getByText(new RegExp(t.reportNoSecondsBody))).toBeInTheDocument();
    unmount();
    section(wh([worker("a", { state: "pending" })], { state: "none", origin_ts: 100 }));
    expect(screen.getByText(new RegExp(t.reportNoSecondsInWindow))).toBeInTheDocument();
  });

  it("여러 대 표의 긴 호스트 이름", () => {
    const host = "h".repeat(255);
    section(
      wh([
        worker("a", { hostname: host, intervals: [interval(10, 20)] }),
        worker("b", { hostname: "pc2" }),
      ]),
    );
    const label = `부하기 1 · ${host}`;
    const span = within(intervalTable()!).getByTitle(label);
    expect(span).toHaveTextContent(label);
    expect(span.className).toContain("max-w-[220px]");
    expect(span.className).toContain("truncate");
  });

  it("다시 읽어 정상에서 과부하로 바뀌어도 펼친 초별 그래프와 고른 부하기가 남는다", async () => {
    const user = userEvent.setup();
    vi.stubGlobal(
      "fetch",
      vi.fn(() => new Promise<Response>(() => {})),
    );
    const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const ui = (w: ReturnType<typeof wh>) => (
      <QueryClientProvider client={qc}>
        <WorkerHealthSection runId="R1" workerHealth={w} basis={undefined} />
      </QueryClientProvider>
    );
    const { rerender } = render(
      ui(wh([worker("a"), worker("b")], { overloaded_seconds: 0, interval_count: 0 })),
    );
    expect(screen.getByText(t.reportOk)).toBeInTheDocument();
    const details = () => screen.getByText(t.secondsTitle).closest("details");
    await user.click(screen.getByText(t.secondsTitle));
    await user.selectOptions(screen.getByLabelText(t.pickWorker), "b");
    expect(details()).toHaveAttribute("open");

    rerender(ui(wh([worker("a", { intervals: [interval(10, 20)] }), worker("b")])));
    expect(screen.getByText(t.reportWarnBody)).toBeInTheDocument();
    expect(details()).toHaveAttribute("open");
    expect(screen.getByLabelText(t.pickWorker)).toHaveValue("b");
    // 자리는 그대로: 구간 표 아래, 시계 차이 상자 위.
    const box = screen.getByText(t.clockTitle);
    expect(intervalTable()!.compareDocumentPosition(details()!)).toBe(
      Node.DOCUMENT_POSITION_FOLLOWING,
    );
    expect(details()!.compareDocumentPosition(box)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
    vi.unstubAllGlobals();
  });

  it("일부만 측정한 run은 안내 줄", () => {
    section(
      wh([worker("a", { intervals: [interval(10, 20)] }), worker("b", { state: "old" })], {
        state: "partial",
      }),
    );
    expect(screen.getByText(t.reportPartial(2, 1))).toBeInTheDocument();
  });
});

describe("WorkerHealthSection 시계 차이 상자", () => {
  const boxSummary = () => screen.queryByText(t.clockTitle);

  it("네 상태 모두 맨 아래에 상자", () => {
    section(wh([worker("a", { state: "old" })], { state: "none" }));
    expect(boxSummary()).toBeInTheDocument();
    cleanup();
    section(wh([worker("a", { state: "pending" })], { state: "none", origin_ts: null }));
    expect(boxSummary()).toBeInTheDocument();
    cleanup();
    section(wh([worker("a")], { overloaded_seconds: 0, interval_count: 0 }));
    expect(boxSummary()).toBeInTheDocument();
    cleanup();
    section(wh([worker("a", { intervals: [interval(10, 20)] })], { overloaded_seconds: 20 }));
    expect(boxSummary()).toBeInTheDocument();
  });

  it("옛 run·부하기 0대에는 없다", () => {
    section(undefined);
    expect(boxSummary()).not.toBeInTheDocument();
    cleanup();
    section(wh([], { state: "none" }));
    expect(boxSummary()).not.toBeInTheDocument();
  });

  it("부분 측정 안내 글의 class는 그대로", () => {
    section(
      wh([worker("a", { intervals: [interval(10, 20)] }), worker("b", { state: "old" })], {
        state: "partial",
      }),
    );
    expect(screen.getByText(t.reportPartial(2, 1)).className).toBe(
      "mt-2 text-[13px] text-slate-600",
    );
  });
});

describe("ReportView 마운트", () => {
  const BASE = {
    run: {
      id: "R1",
      scenario_id: "S1",
      status: "completed",
      profile: { vus: 1, ramp_up_seconds: 0, duration_seconds: 2 },
      env: {},
      started_at: 100,
      ended_at: 102,
      created_at: 99,
    },
    scenario_yaml: "version: 1\nname: x\ncookie_jar: auto\nvariables: {}\nsteps: []\n",
    summary: {
      count: 15,
      errors: 0,
      rps: 7.5,
      duration_seconds: 2,
      mean_ms: 20,
      p50_ms: 10,
      p95_ms: 50,
      p99_ms: 90,
    },
    windows: [],
    steps: [],
    status_distribution: { "200": 15 },
    dropped: 0,
  } as unknown as Report;

  it("ReportView가 유효성 안내 바로 아래에 절을 그린다", () => {
    const report: Report = {
      ...BASE,
      validity: {
        level: "suspect",
        reasons: [{ kind: "transport_heavy", severity: "critical", pct: 0.8, count: 80 }],
      },
      narrative: {
        can_claim: ["client_reachability_issue"],
        cannot_claim: ["sut_capacity", "production_identity"],
      },
      verdict: { passed: true, criteria: [] },
      worker_health: wh([worker("a", { intervals: [interval(10, 20)] })]),
    } as unknown as Report;
    render(
      withQuery(
        <MemoryRouter>
          <ReportView report={report} profile={BASE.run.profile as never} />
        </MemoryRouter>,
      ),
    );
    const banner = screen.getByRole("region", { name: ko.validity.bannerAria });
    const mine = screen.getByRole("region", { name: t.title });
    const verdict = screen.getByRole("region", { name: ko.report.verdictSectionLabel });
    expect(banner.compareDocumentPosition(mine) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(mine.compareDocumentPosition(verdict) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("다른 run으로 옮기면 초별 그림은 닫히고 그 run의 부하기로 조회한다", async () => {
    const user = userEvent.setup();
    const fetchMock = vi.fn((url: string) => {
      const id = new URL(url, "http://x").searchParams.get("worker_id") ?? "";
      return Promise.resolve(
        new Response(
          JSON.stringify({
            origin_ts: 100,
            workers: [
              {
                worker_id: id,
                t: [0, 1],
                delay_max_us: [100, 100],
                proc_cpu_permille: [10, 10],
                sys_cpu_permille: [10, 10],
                proc_mem_bytes: [null, null],
                used_mem_bytes: [null, null],
                swap_used_bytes: [null, null],
                cause: [null, null],
              },
            ],
          }),
          { status: 200, headers: { "content-type": "application/json" } },
        ),
      );
    });
    vi.stubGlobal("fetch", fetchMock);
    const mk = (runId: string, workerId: string) =>
      ({
        ...BASE,
        run: { ...BASE.run, id: runId },
        worker_health: wh([worker(workerId, { intervals: [interval(10, 20)] })]),
      }) as unknown as Report;
    const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const tree = (r: Report) => (
      <QueryClientProvider client={qc}>
        <MemoryRouter>
          <ReportView report={r} profile={BASE.run.profile as never} />
        </MemoryRouter>
      </QueryClientProvider>
    );
    const seconds = () =>
      fetchMock.mock.calls
        .map((c) => String(c[0]))
        .filter((u) => u.includes("worker-health/seconds"));
    const { rerender } = render(tree(mk("RB", "wb")));
    await user.click(screen.getByText(t.secondsTitle));
    await screen.findByRole("img", { name: t.chartAria(t.chartDelay) });
    expect(seconds()).toHaveLength(1);
    expect(seconds()[0]).toContain("/runs/RB/");
    expect(seconds()[0]).toContain("worker_id=wb");

    rerender(tree(mk("RA", "wa")));
    expect(screen.queryByRole("img", { name: t.chartAria(t.chartDelay) })).not.toBeInTheDocument();
    expect(seconds()).toHaveLength(1);
    await user.click(screen.getByText(t.secondsTitle));
    await screen.findByRole("img", { name: t.chartAria(t.chartDelay) });
    expect(seconds()).toHaveLength(2);
    expect(seconds()[1]).toContain("/runs/RA/");
    expect(seconds()[1]).toContain("worker_id=wa");
    vi.unstubAllGlobals();
  });

  it("worker_health가 없는 리포트는 옛 run 한 줄", () => {
    render(
      withQuery(
        <MemoryRouter>
          <ReportView report={BASE} profile={BASE.run.profile as never} />
        </MemoryRouter>,
      ),
    );
    expect(screen.getByText(t.reportNone)).toBeInTheDocument();
  });
});
