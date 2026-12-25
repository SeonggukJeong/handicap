import { describe, expect, it } from "vitest";
import type { Run } from "../../api/schemas";
import { runAvgRpsText, runDuration } from "../runDuration";

/** 계획 100초 run. */
function mkRun(status: Run["status"], started_at: number | null, ended_at: number | null) {
  return {
    status,
    started_at,
    ended_at,
    profile: {
      vus: 1,
      ramp_up_seconds: 0,
      duration_seconds: 100,
      loop_breakdown_cap: 256,
      http_timeout_seconds: 30,
      measure_phases: false,
    },
  };
}
const ended = (start: number, end: number) => mkRun("completed", start, end);
const running = (start: number) => mkRun("running", start, null);
const abortedBeforeStart = (end: number) => mkRun("aborted", null, end);
const completedWithoutEnd = (start: number) => mkRun("completed", start, null);

describe("runDuration", () => {
  it.each([
    ["completed", 1_000, 83_508, 82, 100],
    ["aborted", 1_000, 31_000, 30, 100],
    ["failed", 1_000, 500, 0, 100],
    ["completed", 1_000, 101_000, 100, null],
    ["completed", 1_000, 100_001, 99, null], // 999 ms 짧음
    ["completed", 1_000, 100_000, 99, 100], // 1,000 ms 짧음
    ["aborted", null, 5_000, 0, 100],
    ["aborted", null, null, 0, 100],
    ["completed", 1_000, null, 100, null],
    ["running", 1_000, null, 100, null],
    ["pending", null, null, 100, null],
  ] as const)("%s %s→%s: %s초, 설정 %s", (status, start, end, seconds, planned) => {
    expect(runDuration(mkRun(status, start, end))).toEqual({ seconds, planned });
  });
});

describe("runAvgRpsText", () => {
  it("평균 RPS는 서버와 같은 순서로 셈한다", () => {
    expect(runAvgRpsText(ended(0, 179_872), 16_863, 0)).toBe("93.8"); // 초로 먼저 나누면 93.7
    expect(runAvgRpsText(ended(0, 20_000), 167, 0)).toBe("8.3"); // Math.round면 8.4
  });
  it("실행 중이면 지금까지의 시간, 시작 전이면 0.0", () => {
    expect(runAvgRpsText(running(10_000), 500, 20_000)).toBe("50.0");
    expect(runAvgRpsText(running(10_000), 500, 10_000)).toBe("0.0");
    expect(runAvgRpsText(running(10_000), 500, 9_000)).toBe("0.0");
    expect(runAvgRpsText(abortedBeforeStart(5_000), 0, 0)).toBe("0.0");
  });
  it("끝 시각만 없으면 계획 시간으로 나눈다", () => {
    expect(runAvgRpsText(completedWithoutEnd(1_000), 1_000, 0)).toBe("10.0");
  });
});
