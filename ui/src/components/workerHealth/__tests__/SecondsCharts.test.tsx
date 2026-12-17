import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ko } from "../../../i18n/ko";
import type { ChartWorker } from "../reportView";
import { SecondsCharts } from "../SecondsCharts";

const t = ko.workerHealth;

function body(workerId: string, over: Record<string, unknown> = {}) {
  return {
    origin_ts: 100,
    workers: [
      {
        worker_id: workerId,
        t: [0, 1, 2],
        delay_max_us: [100, 60_000, 100],
        proc_cpu_permille: [10, 20, 30],
        sys_cpu_permille: [500, 950, 500],
        proc_mem_bytes: [null, null, null],
        used_mem_bytes: [null, null, null],
        swap_used_bytes: [1_048_576, 2_097_152, 2_097_152],
        cause: [null, "load", null],
        ...over,
      },
    ],
  };
}

const two: ChartWorker[] = [
  { workerId: "w2", label: "부하기 2 · qa-pc-07", overloadedSeconds: 34 },
  { workerId: "w1", label: "부하기 1 · qa-pc-03", overloadedSeconds: 0 },
];
const one: ChartWorker[] = [two[0]];

let fetchMock: ReturnType<typeof vi.fn>;

function respond(make: (url: string) => { status?: number; json: unknown }) {
  fetchMock.mockImplementation((url: string) => {
    const r = make(url);
    return Promise.resolve(
      new Response(JSON.stringify(r.json), {
        status: r.status ?? 200,
        headers: { "content-type": "application/json" },
      }),
    );
  });
}

function renderIt(workers: ChartWorker[]) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={qc}>
      <SecondsCharts runId="r1" workers={workers} />
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  fetchMock = vi.fn();
  vi.stubGlobal("fetch", fetchMock);
  respond((url) => ({ json: body(new URL(url, "http://x").searchParams.get("worker_id")!) }));
});
afterEach(() => vi.unstubAllGlobals());

describe("SecondsCharts", () => {
  it("열기 전에는 조회하지 않는다", async () => {
    const user = userEvent.setup();
    renderIt(two);
    expect(fetchMock).toHaveBeenCalledTimes(0);
    await user.click(screen.getByText(t.secondsTitle));
    await screen.findByRole("img", { name: t.chartAria(t.chartDelay) });
    expect(fetchMock).toHaveBeenCalledTimes(1);
    expect(String(fetchMock.mock.calls[0][0])).toContain("worker_id=w2");
  });

  it("부하기를 바꾸면 그 부하기로 다시 조회", async () => {
    const user = userEvent.setup();
    renderIt(two);
    await user.click(screen.getByText(t.secondsTitle));
    await screen.findByRole("img", { name: t.chartAria(t.chartDelay) });
    await user.selectOptions(screen.getByLabelText(t.pickWorker), "w1");
    await vi.waitFor(() => expect(fetchMock).toHaveBeenCalledTimes(2));
    expect(String(fetchMock.mock.calls[1][0])).toContain("worker_id=w1");
  });

  it("마지막 보고를 다 받으면 한 번 더 읽고, 그동안 앞 그래프가 남는다", async () => {
    const user = userEvent.setup();
    const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const ui = (reportsPending: boolean) => (
      <QueryClientProvider client={qc}>
        <SecondsCharts runId="r1" workers={two} reportsPending={reportsPending} />
      </QueryClientProvider>
    );
    const { rerender } = render(ui(true));
    await user.click(screen.getByText(t.secondsTitle));
    const chart = { name: t.chartAria(t.chartDelay) };
    await screen.findByRole("img", chart);
    expect(fetchMock).toHaveBeenCalledTimes(1);

    let release: (r: Response) => void = () => {};
    fetchMock.mockImplementation(
      () =>
        new Promise<Response>((res) => {
          release = res;
        }),
    );
    rerender(ui(false));
    await vi.waitFor(() => expect(fetchMock).toHaveBeenCalledTimes(2));
    expect(screen.getByRole("img", chart)).toBeTruthy();
    expect(screen.queryByText(t.secondsLoading)).toBeNull();

    // 다른 부하기로 바꾸면 앞 부하기의 그래프를 남기지 않는다.
    release(new Response(JSON.stringify(body("w2")), { status: 200 }));
    await waitFor(() =>
      expect(qc.getQueryState(["run-worker-health-seconds", "r1", "w2", false])?.status).toBe(
        "success",
      ),
    );
    expect(screen.getByRole("img", chart)).toBeTruthy();
    await user.selectOptions(screen.getByLabelText(t.pickWorker), "w1");
    expect(await screen.findByText(t.secondsLoading)).toBeTruthy();
    expect(fetchMock).toHaveBeenCalledTimes(3);
  });

  it("한 대면 고르기가 없다", async () => {
    const user = userEvent.setup();
    renderIt(one);
    await user.click(screen.getByText(t.secondsTitle));
    await screen.findByRole("img", { name: t.chartAria(t.chartDelay) });
    expect(screen.queryByLabelText(t.pickWorker)).toBeNull();
  });

  it("고르기 선택지에 과부하였던 시간", () => {
    renderIt(two);
    expect(screen.getByRole("option", { name: "부하기 2 · qa-pc-07 (과부하 34초)" })).toBeTruthy();
    expect(screen.getByRole("option", { name: "부하기 1 · qa-pc-03" })).toBeTruthy();
  });

  it("조회 실패", async () => {
    respond(() => ({ status: 500, json: { error: "x" } }));
    const user = userEvent.setup();
    renderIt(one);
    await user.click(screen.getByText(t.secondsTitle));
    expect(await screen.findByText(t.secondsFailed)).toBeTruthy();
  });

  it("줄이 없는 부하기", async () => {
    respond(() => ({
      json: body("w2", {
        t: [],
        delay_max_us: [],
        proc_cpu_permille: [],
        sys_cpu_permille: [],
        proc_mem_bytes: [],
        used_mem_bytes: [],
        swap_used_bytes: [],
        cause: [],
      }),
    }));
    const user = userEvent.setup();
    renderIt(one);
    await user.click(screen.getByText(t.secondsTitle));
    expect(await screen.findByText(t.secondsEmpty)).toBeTruthy();
  });

  it("그림 셋의 이름표", async () => {
    const user = userEvent.setup();
    renderIt(one);
    await user.click(screen.getByText(t.secondsTitle));
    expect(
      await screen.findByRole("img", { name: "초별 부하기 처리 지연 (ms) 그림" }),
    ).toBeTruthy();
    expect(screen.getByRole("img", { name: "초별 CPU (PC 전체에 대한 %) 그림" })).toBeTruthy();
    expect(screen.getByRole("img", { name: "초별 스왑 (MB) 그림" })).toBeTruthy();
  });
});
