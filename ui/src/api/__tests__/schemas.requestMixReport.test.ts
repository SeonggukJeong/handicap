import { describe, expect, it } from "vitest";
import { api } from "../client";
import { ReportSchema } from "../schemas";

const base = {
  run: {
    id: "R1",
    scenario_id: "S1",
    status: "completed",
    profile: {},
    env: {},
    started_at: 100,
    ended_at: 102,
    created_at: 99,
  },
  scenario_yaml: "",
  summary: {
    count: 7,
    errors: 1,
    rps: 3.5,
    duration_seconds: 2,
    mean_ms: 20,
    p50_ms: 10,
    p95_ms: 50,
    p99_ms: 90,
  },
  windows: [],
  steps: [],
  status_distribution: {},
  dropped: 0,
};

const stats = {
  min_us: 1,
  mean_us: 2,
  max_us: 3,
  stdev_us: 0,
  p50_us: 2,
  p90_us: 3,
  p95_us: 3,
  p99_us: 3,
  capped: false,
};

/** 서버가 생략할 수 있는 키를 하나도 싣지 않은 모양. */
const bare = {
  flows: [null, "b"],
  points: [{ name: "", at_seconds: 0, targets: [5, 1, 1], actual: [5, 1, 1], starts: [5, 1] }],
  length_seconds: 2,
  repeat: 1,
  rows: [
    {
      row: { steps: [{ id: "s1", name: "ping" }] },
      target: 10,
      planned: 10,
      started: 7,
      sent: 7,
      seconds: [{ ts_second: 100, sent: 3 }],
    },
    { row: { flow: 1 }, target: 2, planned: 2, started: 2, sent: 2, seconds: [] },
    { row: { start: true }, target: 2, planned: 2, started: 2, sent: 2, seconds: [] },
  ],
  segments: [
    {
      start_seconds: 0,
      end_seconds: 2,
      rows: [
        { target: 10, planned: 10 },
        { target: 2, planned: 2 },
        { target: 2, planned: 2 },
      ],
    },
  ],
};

/** 생략할 수 있는 키를 모두 실은 모양. */
const full = {
  ...bare,
  started_at_ms: 100_000,
  rows: [
    {
      ...bare.rows[0],
      errors: 1,
      stats,
      seconds: [{ ts_second: 100, sent: 3, errors: 0, p95_us: 60_000_000, capped: true }],
    },
    ...bare.rows.slice(1),
  ],
  segments: [
    {
      from: 0,
      to: 1,
      start_seconds: 0,
      end_seconds: 2,
      rows: [
        { target: 10, planned: 10, sent: 7, errors: 1, p95_us: 3, capped: true },
        ...bare.segments[0].rows.slice(1),
      ],
    },
  ],
};

const flowStarts = [
  { flow: 0, name: "a", count: 7 },
  { flow: 1, name: "b", count: 0 },
];

describe("ReportSchema request_mix·flow_starts", () => {
  it.each([
    ["생략 키 없음", bare],
    ["생략 키 있음", full],
  ])("요청별 목표 리포트를 읽는다(%s)", (_, request_mix) => {
    const parsed = ReportSchema.parse({ ...base, flow_starts: flowStarts, request_mix });
    expect(parsed.request_mix).toEqual(request_mix);
    expect(parsed.flow_starts).toEqual(flowStarts);
  });

  it("두 키가 없는 리포트도 그대로 읽는다", () => {
    const parsed = ReportSchema.parse(base);
    expect(parsed.request_mix).toBeUndefined();
    expect(parsed.flow_starts).toBeUndefined();
  });

  it("서버가 보내지 않는 null은 거절한다", () => {
    expect(ReportSchema.safeParse({ ...base, request_mix: null }).success).toBe(false);
    expect(ReportSchema.safeParse({ ...base, flow_starts: null }).success).toBe(false);
  });
});

describe("reportRequestMixCsvUrl", () => {
  it("run id를 인코딩한 report-request-mix.csv 주소다", () => {
    expect(api.reportRequestMixCsvUrl("a/b")).toMatch(/\/runs\/a%2Fb\/report-request-mix\.csv$/);
  });
});
