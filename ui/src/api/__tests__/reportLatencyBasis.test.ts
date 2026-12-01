import { describe, it, expect } from "vitest";
import { ReportSchema } from "../schemas";

const base = {
  run: {
    id: "R",
    scenario_id: "S",
    status: "completed",
    profile: {},
    env: {},
    started_at: 100,
    ended_at: 102,
    created_at: 99,
  },
  scenario_yaml: "version: 1\nname: x\nsteps: []\n",
  summary: {
    count: 5,
    errors: 0,
    rps: 2.5,
    duration_seconds: 2,
    mean_ms: 22,
    p50_ms: 20,
    p95_ms: 30,
    p99_ms: 30,
  },
  windows: [],
  steps: [],
  status_distribution: { "200": 5 },
  dropped: 0,
};

function stats(count: number) {
  return {
    min_us: 1,
    mean_us: 2,
    max_us: 3,
    stdev_us: 4,
    p50_us: 5,
    p90_us: 6,
    p95_us: 7,
    p99_us: 8,
    capped: false,
    count,
  };
}

describe("ReportSchema latency_basis", () => {
  it("블록과 스텝 통계를 그대로 읽는다", () => {
    const block = {
      selected: "body",
      steps: [{ step_id: "s1", header: stats(3), body: stats(3) }],
    };
    const r = ReportSchema.parse({ ...base, latency_basis: block });
    expect(r.latency_basis).toEqual(block);
  });

  it("스텝의 한쪽이 null이어도 받는다", () => {
    const r = ReportSchema.parse({
      ...base,
      latency_basis: {
        selected: "header",
        steps: [{ step_id: "s1", header: null, body: stats(2) }],
      },
    });
    expect(r.latency_basis?.steps?.[0].header).toBeNull();
    expect(r.latency_basis?.steps?.[0].body?.count).toBe(2);
  });

  it("steps가 없는 블록을 받는다", () => {
    const r = ReportSchema.parse({ ...base, latency_basis: { selected: "header" } });
    expect(r.latency_basis?.selected).toBe("header");
    expect(r.latency_basis?.steps).toBeUndefined();
  });

  it("블록이 없는 옛 리포트는 latency_basis가 undefined", () => {
    expect(ReportSchema.parse(base).latency_basis).toBeUndefined();
  });

  it("모르는 기준 이름은 거부한다", () => {
    expect(() => ReportSchema.parse({ ...base, latency_basis: { selected: "ttfb" } })).toThrow();
  });

  it("통계에 모르는 칸이 있으면 거부한다", () => {
    expect(() =>
      ReportSchema.parse({
        ...base,
        latency_basis: {
          selected: "body",
          steps: [{ step_id: "s1", header: { ...stats(1), p42_us: 9 }, body: null }],
        },
      }),
    ).toThrow();
  });
});
