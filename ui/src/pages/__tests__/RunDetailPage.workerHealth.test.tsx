import React from "react";
import { act, render, screen, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { MemoryRouter, Route, Routes, useNavigate } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { RunDetailPage } from "../RunDetailPage";

const YAML = `version: 1
name: x
cookie_jar: auto
variables: {}
steps:
  - id: 01HX0000000000000000000B01
    name: b1
    type: http
    request:
      method: GET
      url: http://t/b
`;

const PROFILE = { vus: 50, ramp_up_seconds: 0, duration_seconds: 60 };

const liveFor = (delayUs: number) => ({
  worker_count: 1,
  measured: 1,
  pending: 0,
  old: 0,
  overloaded: 0,
  silent: 0,
  workers: [
    {
      worker_id: "a",
      hostname: null,
      cpu_count: 12,
      total_mem_bytes: 17_179_869_184,
      state: "normal",
      cause: null,
      latest: {
        ts_second: 101,
        delay_max_us: delayUs,
        proc_cpu_permille: 90,
        sys_cpu_permille: 210,
        proc_mem_bytes: null,
        used_mem_bytes: 7_100_000_000,
        swap_used_bytes: 0,
      },
      swap_growth_bytes: null,
      overloaded_seconds: 0,
    },
  ],
});

const state: { status: string; live: unknown; runs: Record<string, unknown> } = {
  status: "running",
  live: liveFor(2_100),
  runs: {},
};

const fetchMock = vi.fn();
const json = (body: unknown, code = 200) =>
  new Response(JSON.stringify(body), {
    status: code,
    headers: { "content-type": "application/json" },
  });

function runBody(id: string) {
  return {
    id,
    scenario_id: "S",
    scenario_yaml: YAML,
    status: state.status,
    profile: PROFILE,
    env: {},
    started_at: 100,
    created_at: 99,
    ended_at: state.status === "completed" ? 400 : null,
    ...(state.runs[id] === undefined ? {} : { worker_health_live: state.runs[id] }),
  };
}

let goto: (to: string) => void = () => {};
function Nav() {
  const nav = useNavigate();
  goto = (to) => nav(to);
  return null;
}

function renderPage(qc = new QueryClient({ defaultOptions: { queries: { retry: false } } })) {
  return {
    qc,
    ...render(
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
    ),
  };
}

beforeEach(() => {
  state.status = "running";
  state.runs = { R: liveFor(2_100), R2: liveFor(7_700) };
  fetchMock.mockReset();
  vi.stubGlobal("fetch", fetchMock);
  fetchMock.mockImplementation((url: string) => {
    const m = /\/api\/runs\/([^/]+)$/.exec(url);
    if (m) return Promise.resolve(json(runBody(m[1])));
    if (/\/api\/runs\/[^/]+\/metrics$/.test(url))
      return Promise.resolve(json({ run_id: "R", windows: [] }));
    if (url.endsWith("/api/scenarios/S")) {
      return Promise.resolve(
        json({
          id: "S",
          name: "x",
          yaml: YAML,
          version: 1,
          created_at: 1,
          updated_at: 1,
          group: null,
        }),
      );
    }
    return Promise.resolve(json({}, 404));
  });
});

describe("RunDetailPage — 부하기 상태 띠", () => {
  it("running이고 worker_health_live가 있으면 띠가 보인다", async () => {
    renderPage();
    expect(await screen.findByText("2.1ms")).toBeInTheDocument();
    expect(screen.getByText("정상")).toBeInTheDocument();
  });

  it("keeps last value when key is missing once", async () => {
    const { qc } = renderPage();
    expect(await screen.findByText("2.1ms")).toBeInTheDocument();
    delete state.runs.R;
    await act(async () => {
      await qc.invalidateQueries({ queryKey: ["runs", "R"] });
    });
    await waitFor(() => {
      const calls = fetchMock.mock.calls.filter((c) => String(c[0]).endsWith("/api/runs/R"));
      expect(calls.length).toBeGreaterThan(1);
    });
    expect(screen.getByText("2.1ms")).toBeInTheDocument();
    expect(screen.getByText("정상")).toBeInTheDocument();
  });

  it("한 번도 받지 못했으면 띠가 없다", async () => {
    delete state.runs.R;
    renderPage();
    await screen.findByTestId("run-cards");
    expect(screen.queryByText("부하기 상태")).toBeNull();
  });

  it("끝난 run에는 띠가 없다", async () => {
    state.status = "completed";
    renderPage();
    await screen.findByTestId("run-cards");
    expect(screen.queryByText("부하기 상태")).toBeNull();
    expect(screen.queryByText("2.1ms")).toBeNull();
  });

  it("다른 run으로 옮기면 앞 run의 값을 보이지 않는다", async () => {
    const r2Calls = () =>
      fetchMock.mock.calls.filter((c) => String(c[0]).endsWith("/api/runs/R2")).length;
    delete state.runs.R2;
    renderPage();
    expect(await screen.findByText("2.1ms")).toBeInTheDocument();
    // R2(키 없는 running)를 캐시에 먼저 넣는다.
    act(() => goto("/runs/R2"));
    await waitFor(() => expect(r2Calls()).toBeGreaterThan(0));
    await screen.findByTestId("run-cards");
    expect(screen.queryByText("부하기 상태")).toBeNull();
    // R로 돌아가 값을 기억시킨다.
    act(() => goto("/runs/R"));
    expect(await screen.findByText("2.1ms")).toBeInTheDocument();
    // R2는 캐시에서 곧바로 running·키 없음으로 그려진다 — R의 기억만이 새어 나올 수 있다.
    act(() => goto("/runs/R2"));
    expect(screen.queryByText("2.1ms")).toBeNull();
    expect(screen.queryByText("부하기 상태")).toBeNull();
    await waitFor(() => expect(r2Calls()).toBeGreaterThan(1));
    expect(screen.queryByText("2.1ms")).toBeNull();
  });
});
