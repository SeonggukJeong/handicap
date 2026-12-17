import type { ReactNode } from "react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { queryKeys, useReports, useRun, useRunReport } from "../hooks";
import type { Report } from "../schemas";

const PROFILE = { vus: 1, ramp_up_seconds: 0, duration_seconds: 5 };
const QA = { worker_id: "w3", number: 3, hostname: "QA-PC-07" };

function runBody(status: string, pending: unknown[] | null) {
  return {
    id: "R",
    scenario_id: "S",
    scenario_yaml: "version: 1\nname: x\nsteps: []\n",
    status,
    profile: PROFILE,
    env: {},
    started_at: 100,
    created_at: 99,
    ended_at: status === "running" ? null : 400,
    ...(pending ? { reports_pending: pending } : {}),
  };
}

function reportBody(pending: boolean) {
  return {
    run: {
      id: "R",
      scenario_id: "S",
      status: "aborted",
      profile: PROFILE,
      env: {},
      started_at: 100,
      ended_at: 105,
      created_at: 99,
    },
    scenario_yaml: "version: 1\nname: x\nsteps: []\n",
    summary: {
      count: pending ? 70 : 100,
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
    ...(pending ? { reports_pending: true } : {}),
  };
}

const json = (body: unknown, code = 200) =>
  new Response(JSON.stringify(body), {
    status: code,
    headers: { "content-type": "application/json" },
  });

const fetchMock = vi.fn();
let runReply: () => Response;

const calls = (suffix: string) =>
  fetchMock.mock.calls.filter((c) => String(c[0]).endsWith(suffix)).length;

// 앱(App.tsx)과 같은 재시도 1번.
const newClient = () => new QueryClient({ defaultOptions: { queries: { retry: 1 } } });
const wrapperOf =
  (qc: QueryClient) =>
  ({ children }: { children: ReactNode }) => (
    <QueryClientProvider client={qc}>{children}</QueryClientProvider>
  );

async function pass(ms: number) {
  for (let t = 0; t < ms; t += 100) {
    await act(async () => {
      await vi.advanceTimersByTimeAsync(100);
    });
  }
}

beforeEach(() => {
  vi.useFakeTimers();
  fetchMock.mockReset();
  vi.stubGlobal("fetch", fetchMock);
  fetchMock.mockImplementation((url: string) =>
    Promise.resolve(url.endsWith("/report") ? json(reportBody(false)) : runReply()),
  );
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe("useRun — 끝난 run의 남은 보고", () => {
  it("terminal_run_keeps_polling_while_pending", async () => {
    runReply = () => json(runBody("aborted", [QA]));
    const { result } = renderHook(() => useRun("R"), { wrapper: wrapperOf(newClient()) });
    await pass(500);
    expect(result.current.data?.reports_pending).toEqual([QA]);
    expect(calls("/runs/R")).toBe(1);
    await pass(1000);
    expect(calls("/runs/R")).toBe(2);

    runReply = () => json(runBody("aborted", null));
    await pass(1000);
    expect(calls("/runs/R")).toBe(3);
    expect(result.current.data?.reports_pending).toBeUndefined();
    await pass(5000);
    expect(calls("/runs/R")).toBe(3);
  });

  it("terminal_run_stops_polling_on_error", async () => {
    runReply = () => json(runBody("aborted", [QA]));
    const { result } = renderHook(() => useRun("R"), { wrapper: wrapperOf(newClient()) });
    await pass(500);
    runReply = () => json({ error: "boom" }, 500);
    await pass(4000);
    expect(result.current.isError).toBe(true);
    const settled = calls("/runs/R");
    expect(settled).toBe(3); // 첫 읽기 + 실패 + 재시도
    await pass(10_000);
    expect(calls("/runs/R")).toBe(settled);
  });

  it("실행 중 run은 읽기가 실패해도 계속 읽는다", async () => {
    runReply = () => json(runBody("running", null));
    renderHook(() => useRun("R"), { wrapper: wrapperOf(newClient()) });
    await pass(500);
    runReply = () => json({ error: "boom" }, 500);
    await pass(4000);
    const before = calls("/runs/R");
    await pass(10_000);
    expect(calls("/runs/R")).toBeGreaterThan(before + 3);
  });
});

describe("덜 찬 리포트의 캐시", () => {
  const HOOKS = [
    ["useRunReport", () => useRunReport("R", true).data],
    ["useReports", () => useReports(["R"])[0].data],
  ] as const;

  it.each(HOOKS)("partial_report_is_refetched_on_mount — %s", async (_name, hook) => {
    const qc = newClient();
    qc.setQueryData(queryKeys.runReport("R"), reportBody(true) as unknown as Report);
    const { result } = renderHook(hook, { wrapper: wrapperOf(qc) });
    expect(result.current?.summary.count).toBe(70);
    await pass(3000);
    expect(calls("/report")).toBe(1);
    expect(result.current?.summary.count).toBe(100);
  });

  it.each(HOOKS)("다 찬 리포트는 다시 읽지 않는다 — %s", async (_name, hook) => {
    const qc = newClient();
    qc.setQueryData(queryKeys.runReport("R"), reportBody(false) as unknown as Report);
    const { result } = renderHook(hook, { wrapper: wrapperOf(qc) });
    await pass(3000);
    expect(result.current?.summary.count).toBe(100);
    expect(calls("/report")).toBe(0);
  });
});
