import React from "react";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { RunDetailPage } from "../RunDetailPage";

// jsdom은 크기를 재지 못해 ResponsiveContainer가 그림을 안 만든다 — 고정 크기로 대체.
vi.mock("recharts", async () => {
  const actual = await vi.importActual<typeof import("recharts")>("recharts");
  return {
    ...actual,
    ResponsiveContainer: ({ children }: { children: React.ReactElement }) =>
      React.cloneElement(children, { width: 400, height: 200 }),
  };
});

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

const win = (ts: number) => ({
  ts_second: ts,
  step_id: "01HX0000000000000000000B01",
  count: 10,
  error_count: 0,
  status_counts: {},
});
const WINDOWS = [100, 101, 102, 103, 104, 105].map(win);
const QA = { worker_id: "w3", number: 3, hostname: "QA-PC-07" };

const state: { status: string; metrics: Record<string, unknown> } = {
  status: "running",
  metrics: {},
};
const fetchMock = vi.fn();
const json = (body: unknown, code = 200) =>
  new Response(JSON.stringify(body), {
    status: code,
    headers: { "content-type": "application/json" },
  });

function renderPage(qc = new QueryClient({ defaultOptions: { queries: { retry: false } } })) {
  return {
    qc,
    ...render(
      <React.StrictMode>
        <QueryClientProvider client={qc}>
          <MemoryRouter initialEntries={["/runs/R"]}>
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
  state.metrics = { run_id: "R", windows: WINDOWS };
  fetchMock.mockReset();
  vi.stubGlobal("fetch", fetchMock);
  fetchMock.mockImplementation((url: string) => {
    if (/\/api\/runs\/[^/]+\/metrics$/.test(url)) return Promise.resolve(json(state.metrics));
    if (/\/api\/runs\/[^/]+\/report/.test(url)) return Promise.resolve(json({}, 404));
    const m = /\/api\/runs\/([^/?]+)$/.exec(url);
    if (m)
      return Promise.resolve(
        json({
          id: m[1],
          scenario_id: "S",
          scenario_yaml: YAML,
          status: state.status,
          profile: { vus: 50, ramp_up_seconds: 0, duration_seconds: 60 },
          env: {},
          started_at: 100,
          created_at: 99,
          ended_at: state.status === "running" ? null : 400,
          ...(state.status === "aborted" ? { message: "stopped" } : {}),
        }),
      );
    if (url.endsWith("/api/scenarios/S"))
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
    return Promise.resolve(json({}, 404));
  });
});

const section = () => screen.findByRole("region", { name: "라이브 궤적" });
const bands = (el: HTMLElement) => el.querySelectorAll(".recharts-reference-area").length;
const lines = (el: HTMLElement) => el.querySelectorAll(".recharts-line").length;

describe("RunDetailPage — 실행 중 그래프의 늦음", () => {
  it("늦은 부하기가 있으면 안내와 노란 바탕, 따라잡으면 사라진다", async () => {
    state.metrics = {
      run_id: "R",
      windows: WINDOWS,
      live_edge: {
        complete_through: 103,
        shown_through: 104,
        caught_up: false,
        late_workers: [QA],
      },
    };
    const { qc } = renderPage();
    const sec = await section();
    const note = await within(sec).findByRole("status");
    expect(note).toHaveTextContent("부하기 1대 보고 늦음");
    expect(note).toHaveTextContent("부하기 3 · QA-PC-07");
    expect(note).toHaveTextContent("노란 구간은 아직 다 오지 않은 값이라");
    expect(bands(sec)).toBe(2);
    expect(lines(sec)).toBe(4);

    state.metrics = {
      run_id: "R",
      windows: WINDOWS,
      live_edge: { complete_through: 105, shown_through: 105, caught_up: true, late_workers: [] },
    };
    await act(async () => {
      await qc.invalidateQueries({ queryKey: ["runs", "R", "metrics"] });
    });
    await waitFor(() => expect(within(sec).queryByRole("status")).toBeNull());
    expect(bands(sec)).toBe(0);
    expect(lines(sec)).toBe(2);
  });

  it("늦음이지만 그릴 점이 없으면 절과 첫 줄만", async () => {
    state.metrics = {
      run_id: "R",
      windows: [],
      live_edge: { complete_through: 1, shown_through: 2, caught_up: false, late_workers: [QA] },
    };
    renderPage();
    const sec = await section();
    const note = await within(sec).findByRole("status");
    expect(note).toHaveTextContent("부하기 1대 보고 늦음");
    expect(note).not.toHaveTextContent("노란 구간");
  });

  it("옅은 점이 없는 늦음은 첫 줄만", async () => {
    state.metrics = {
      run_id: "R",
      windows: WINDOWS,
      live_edge: {
        complete_through: 105,
        shown_through: 105,
        caught_up: false,
        late_workers: [QA],
      },
    };
    renderPage();
    const sec = await section();
    const note = await within(sec).findByRole("status");
    expect(note).toHaveTextContent("부하기 1대 보고 늦음");
    expect(note).not.toHaveTextContent("노란 구간");
    expect(bands(sec)).toBe(0);
  });

  it("live_edge가 없으면 안내 없이 지금 방식", async () => {
    renderPage();
    const sec = await section();
    expect(within(sec).queryByRole("status")).toBeNull();
    expect(bands(sec)).toBe(0);
    expect(lines(sec)).toBe(2);
    // 마지막 점은 최대 초 − 1(104) — 100..104는 5점이므로 x축 눈금은 0..4
    const ticks = Array.from(
      sec.querySelectorAll(".recharts-xAxis .recharts-cartesian-axis-tick-value"),
    ).map((t) => t.textContent);
    expect(ticks.slice(0, 5)).toEqual(["0", "1", "2", "3", "4"]);
    expect(ticks).not.toContain("5");
  });

  it("aborted로 바뀌고 리포트가 없으면 캐시에 live_edge가 남아도 안내·바탕 없음", async () => {
    state.metrics = {
      run_id: "R",
      windows: WINDOWS,
      live_edge: {
        complete_through: 103,
        shown_through: 104,
        caught_up: false,
        late_workers: [QA],
      },
    };
    const { qc } = renderPage();
    const sec = await section();
    await within(sec).findByRole("status");
    state.status = "aborted";
    await act(async () => {
      await qc.invalidateQueries({ queryKey: ["runs", "R"], exact: true });
    });
    await waitFor(() => expect(screen.queryByText("부하기 1대 보고 늦음")).toBeNull());
    const after = await section();
    expect(bands(after)).toBe(0);
  });
});
