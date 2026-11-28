import { render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { describe, expect, it, vi } from "vitest";
import { useRunJennifer } from "../../../api/hooks";
import type { RunJennifer } from "../../../api/jennifer";
import type { Profile, Report } from "../../../api/schemas";
import { ko } from "../../../i18n/ko";
import { ReportView } from "../ReportView";

vi.mock("../../../api/hooks", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../../api/hooks")>()),
  useRunJennifer: vi.fn(),
}));
vi.mock("../../../api/downloadJson", () => ({
  downloadJson: vi.fn().mockResolvedValue(undefined),
}));
vi.mock("../../../api/download", () => ({ downloadFile: vi.fn().mockResolvedValue(undefined) }));

const STEP_ID = "01HX0000000000000000000001";

// ReportView.test.tsx의 FIXTURE(그 파일의 지역 상수) 복사 + active_vu_series·worker_breakdown.
const FIXTURE: Report = {
  run: {
    id: "R1",
    scenario_id: "S1",
    status: "completed",
    profile: { vus: 1, ramp_up_seconds: 0, duration_seconds: 2 },
    env: { BASE_URL: "http://x" },
    started_at: 100,
    ended_at: 102,
    created_at: 99,
  },
  scenario_yaml: [
    "version: 1",
    "name: x",
    "cookie_jar: auto",
    "variables: {}",
    "steps:",
    `  - id: ${STEP_ID}`,
    "    name: login",
    "    type: http",
    "    request:",
    "      method: POST",
    "      url: ${BASE_URL}/login",
    "    assert: []",
    "    extract: []",
    "",
  ].join("\n"),
  summary: {
    count: 15,
    errors: 1,
    rps: 7.5,
    duration_seconds: 2,
    mean_ms: 20,
    p50_ms: 10,
    p95_ms: 50,
    p99_ms: 90,
  },
  windows: [
    {
      ts_second: 100,
      n: 0,
      step_id: STEP_ID,
      count: 10,
      error_count: 1,
      status_counts: { "200": 9, "500": 1 },
      p50_ms: 10,
      p95_ms: 40,
      p99_ms: 70,
    },
    {
      ts_second: 101,
      n: 0,
      step_id: STEP_ID,
      count: 5,
      error_count: 0,
      status_counts: { "200": 5 },
      p50_ms: 8,
      p95_ms: 50,
      p99_ms: 90,
    },
  ],
  steps: [
    {
      step_id: STEP_ID,
      count: 15,
      error_count: 1,
      status_counts: { "200": 14, "500": 1 },
      p50_ms: 10,
      p95_ms: 50,
      p99_ms: 90,
      loop_breakdown: [],
    },
  ],
  status_distribution: { "200": 14, "500": 1 },
  dropped: 0,
  active_vu_series: [
    { ts_second: 100, desired: 1, actual: 1 },
    { ts_second: 101, desired: 1, actual: 1 },
  ],
  worker_breakdown: [
    { worker_id: "w-a", count: 8, errors: 1, p50_ms: 10, p95_ms: 50, p99_ms: 90 },
    { worker_id: "w-b", count: 7, errors: 0, p50_ms: 9, p95_ms: 45, p99_ms: 80 },
  ],
};

const TEST_PROFILE: Profile = {
  vus: 1,
  ramp_up_seconds: 0,
  duration_seconds: 2,
  loop_breakdown_cap: 256,
  http_timeout_seconds: 30,
  measure_phases: false,
};

const JENNIFER: RunJennifer = {
  collecting: false,
  note: "Jennifer 연결이 등록되어 있지 않아 수집하지 않았습니다",
  snapshot: null,
  timing: null,
  t0_ms: null,
  end_ms: null,
  load: null,
  stair_bounds_ms: [],
  clock_note: false,
  domains: [],
};

function mockHook(d: RunJennifer | null) {
  vi.mocked(useRunJennifer).mockReturnValue({
    data: d,
    isError: false,
  } as unknown as ReturnType<typeof useRunJennifer>);
}

describe("ReportView — Jennifer 지표 절", () => {
  it("sits after the active VU chart and before the worker breakdown", () => {
    mockHook(JENNIFER);
    render(
      <MemoryRouter>
        <ReportView report={FIXTURE} profile={TEST_PROFILE} />
      </MemoryRouter>,
    );
    expect(vi.mocked(useRunJennifer)).toHaveBeenCalledWith("R1");
    const active = screen.getByRole("region", { name: ko.report.activeVuTitle });
    const jen = screen.getByRole("region", { name: "Jennifer 지표" });
    const worker = screen.getByRole("region", { name: ko.report.workerBreakdownLabel });
    expect(active.compareDocumentPosition(jen) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(jen.compareDocumentPosition(worker) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(active.contains(jen)).toBe(false);
  });

  it("no section when the run has no Jennifer record", () => {
    mockHook(null);
    render(
      <MemoryRouter>
        <ReportView report={FIXTURE} profile={TEST_PROFILE} />
      </MemoryRouter>,
    );
    expect(screen.queryByText(/Jennifer/)).toBeNull();
  });
});
