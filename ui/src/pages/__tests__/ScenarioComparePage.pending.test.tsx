import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor } from "@testing-library/react";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../../api/client";
import { queryKeys } from "../../api/hooks";
import type { Report } from "../../api/schemas";
import { ScenarioComparePage } from "../ScenarioComparePage";

function report(id: string, p95: number, pending: boolean) {
  return {
    run: {
      id,
      scenario_id: "S1",
      status: "aborted",
      profile: { vus: 1, ramp_up_seconds: 0, duration_seconds: 5 },
      env: {},
      started_at: 100,
      ended_at: 105,
      created_at: 99,
    },
    scenario_yaml: "version: 1\nname: t\nsteps: []\n",
    summary: {
      count: 100,
      errors: 0,
      rps: 20,
      duration_seconds: 5,
      mean_ms: 18,
      p50_ms: 10,
      p95_ms: p95,
      p99_ms: 350,
      stats: {
        min_us: 5000,
        mean_us: 18000,
        max_us: 350000,
        stdev_us: 2500,
        p50_us: 10000,
        p90_us: p95 * 1000,
        p95_us: p95 * 1000,
        p99_us: 350000,
        capped: false,
      },
    },
    steps: [],
    status_distribution: {},
    windows: [],
    if_breakdown: [],
    verdict: null,
    dropped: 0,
    ...(pending ? { reports_pending: true } : {}),
  } as unknown as Report;
}

function renderPage(qc: QueryClient) {
  render(
    <QueryClientProvider client={qc}>
      <MemoryRouter initialEntries={["/scenarios/S1/compare?runs=A,B&baseline=A"]}>
        <Routes>
          <Route path="/scenarios/:id/compare" element={<ScenarioComparePage />} />
        </Routes>
      </MemoryRouter>
    </QueryClientProvider>,
  );
}

describe("ScenarioComparePage — 덜 찬 리포트", () => {
  beforeEach(() => {
    vi.spyOn(api, "getScenario").mockResolvedValue({
      id: "S1",
      name: "demo",
      yaml: "version: 1\nname: demo\nsteps: []\n",
      version: 1,
      created_at: 0,
      updated_at: 0,
      group: null,
    });
  });
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("compare_refetches_partial_report", async () => {
    const getReport = vi
      .spyOn(api, "getRunReport")
      .mockImplementation((id: string) => Promise.resolve(report(id, 222, false)));
    const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    qc.setQueryData(queryKeys.runReport("A"), report("A", 111, true));
    qc.setQueryData(queryKeys.runReport("B"), report("B", 333, false));
    renderPage(qc);
    const row = () => screen.getByText("p95_ms").closest("tr");
    await waitFor(() => expect(row()).toHaveTextContent("222"));
    expect(row()).not.toHaveTextContent("111");
    expect(row()).toHaveTextContent("333");
    expect(getReport.mock.calls.map((c) => c[0])).toEqual(["A"]);
  });
});
