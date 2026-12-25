import { describe, expect, it } from "vitest";
import { openLoopRates } from "../openLoopRates";
import type { Insight, ReportRequestMix } from "../../../api/schemas";

const sat = (achieved: number): Insight[] => [
  { kind: "load_gen_saturated", severity: "warning", achieved_per_sec: achieved } as Insight,
];

const ratio = (sent_ratio?: number): Insight[] => [
  { kind: "load_gen_saturated", severity: "warning", sent_ratio } as Insight,
];

const DONE = { status: "completed", requests: 100 };

describe("openLoopRates", () => {
  it("closed-loop(profile에 target_rps·stages 없음) → null", () => {
    expect(openLoopRates({ vus: 10 }, 0, 15, [], DONE)).toBeNull();
  });
  it("고정 rate·dropped 0 → 달성=목표", () => {
    expect(openLoopRates({ target_rps: 20 }, 0, 15, [], DONE)).toEqual({
      target: 20,
      curve: false,
      achieved: 20,
      sent: null,
    });
  });
  it("고정 rate·dropped 260·15s → 달성 = 20 − 260/15 ≈ 2.667 (서버 R2 공식과 동형)", () => {
    const r = openLoopRates({ target_rps: 20 }, 260, 15, [], DONE);
    expect(r?.achieved).toBeCloseTo(20 - 260 / 15, 5);
  });
  it("인사이트 achieved_per_sec가 있으면 그 값 우선(고정 rate도)", () => {
    expect(openLoopRates({ target_rps: 20 }, 260, 15, sat(2.7), DONE)?.achieved).toBe(2.7);
  });
  it("곡선 → target=피크·curve=true·달성 null·보낸 비율은 합계가 없으면 「—」", () => {
    expect(
      openLoopRates({ stages: [{ target: 10 }, { target: 30 }, { target: 5 }] }, 100, 20, [], DONE),
    ).toEqual({ target: 30, curve: true, achieved: null, sent: "—" });
  });
  it("곡선 + 인사이트에 achieved_per_sec가 있어도 달성은 null", () => {
    expect(
      openLoopRates({ stages: [{ target: 30 }] }, 100, 20, sat(7.5), DONE)?.achieved,
    ).toBeNull();
  });
  it("달성 음수는 0으로 클램프·duration 0 가드 → null", () => {
    expect(openLoopRates({ target_rps: 1 }, 1000, 15, [], DONE)?.achieved).toBe(0);
    expect(openLoopRates({ target_rps: 20 }, 10, 0, [], DONE)?.achieved).toBeNull();
  });
  describe("곡선 run의 보낸 비율", () => {
    const sent = (dropped: number, insights: Insight[], status = "completed", requests = 100) =>
      openLoopRates({ stages: [{ target: 30 }] }, dropped, 20, insights, { status, requests })
        ?.sent;

    it("못 보냄 0·completed·요청 1건 이상 → 100%", () => {
      expect(sent(0, [], "completed", 1)).toBe("100%");
    });
    it("못 보냄 0이어도 completed가 아니거나 요청 0이면 「—」", () => {
      expect(sent(0, [], "aborted")).toBe("—");
      expect(sent(0, [], "failed")).toBe("—");
      expect(sent(0, [], "running")).toBe("—");
      expect(sent(0, [], "completed", 0)).toBe("—");
    });
    it("못 보낸 것이 있으면 sent_ratio를 소수 1자리로 내린다", () => {
      expect(sent(783, ratio(2371 / 3154))).toBe("75.1%");
      expect(sent(1, ratio(0.999999))).toBe("99.9%");
      expect(sent(1, ratio(0.0004))).toBe("<0.1%");
      expect(sent(1, ratio(0))).toBe("0.0%");
    });
    it("못 보낸 것이 있으면 비율이 아무리 1에 가까워도 100%가 아니다", () => {
      expect(sent(1, ratio(1 - 1e-13))).toBe("99.9%");
    });
    it("못 보낸 것이 있는데 sent_ratio가 없으면 「—」", () => {
      expect(sent(1, ratio(undefined))).toBe("—");
      expect(sent(1, [])).toBe("—");
    });
    it("못 보낸 것이 있으면 aborted여도 sent_ratio를 보인다", () => {
      expect(sent(1, ratio(0.5), "aborted")).toBe("50.0%");
    });
    it("요청별 목표 run도 같은 규칙", () => {
      const m = { points: [{ starts: [10] }] } as unknown as ReportRequestMix;
      const mixSent = (dropped: number, insights: Insight[], status: string) =>
        openLoopRates(
          { max_in_flight: 10 },
          dropped,
          20,
          insights,
          { status, requests: 5 },
          undefined,
          m,
        )?.sent;
      expect(mixSent(0, [], "completed")).toBe("100%");
      expect(mixSent(0, [], "aborted")).toBe("—");
      expect(mixSent(783, ratio(2371 / 3154), "completed")).toBe("75.1%");
    });
  });
  describe("steady_run_reads_as_fixed_everywhere", () => {
    const STEADY_OPEN = {
      stages: [{ target: 80 }, { target: 80 }],
      steady: { target: 80, ramp_seconds: 30, hold_seconds: 270, discard_seconds: 5 },
    };
    const basis = (selected: "steady" | "whole", droppedWhole = false) =>
      ({
        selected,
        default: "steady",
        state: "measured",
        config: STEADY_OPEN.steady,
        window: null,
        t0_estimated: false,
        dropped_whole_run: droppedWhole,
        other: null,
      }) as const;
    it("상승 run + 유지 구간 기준 → 고정, 달성 = 80 − dropped/duration", () => {
      expect(openLoopRates(STEADY_OPEN, 100, 20, [], DONE, basis("steady"))).toEqual({
        target: 80,
        curve: false,
        achieved: 75,
        sent: null,
      });
    });
    it("상승 run + 전체 구간 기준 또는 basis 없음 → 곡선 가지", () => {
      const curve = { target: 80, curve: true, achieved: null, sent: "—" };
      expect(openLoopRates(STEADY_OPEN, 100, 20, [], DONE, basis("whole"))).toEqual(curve);
      expect(openLoopRates(STEADY_OPEN, 100, 20, [], DONE)).toEqual(curve);
    });
    it("상승 run + 유지 구간 기준 + 버림이 전체 값이면 식을 쓰지 않는다(인사이트만)", () => {
      expect(openLoopRates(STEADY_OPEN, 100, 20, [], DONE, basis("steady", true))).toEqual({
        target: 80,
        curve: false,
        achieved: null,
        sent: null,
      });
      expect(
        openLoopRates(STEADY_OPEN, 100, 20, sat(7.5), DONE, basis("steady", true))?.achieved,
      ).toBe(7.5);
    });
    it("버림만 쓰는 steady run(target_rps 있음)은 두 기준 모두 고정", () => {
      const p = {
        target_rps: 80,
        steady: { ramp_seconds: 0, hold_seconds: 300, discard_seconds: 5 },
      };
      expect(openLoopRates(p, 100, 20, [], DONE, basis("steady"))).toEqual({
        target: 80,
        curve: false,
        achieved: 75,
        sent: null,
      });
      expect(openLoopRates(p, 100, 20, [], DONE, basis("whole"))).toEqual({
        target: 80,
        curve: false,
        achieved: 75,
        sent: null,
      });
    });
  });
  describe("요청별 목표", () => {
    // 그 방식의 profile에는 target_rps·stages가 없다.
    const mix = (...starts: number[][]) =>
      ({ points: starts.map((s) => ({ starts: s })) }) as unknown as ReportRequestMix;
    const rates = (m: ReportRequestMix, insights: Insight[] = []) =>
      openLoopRates({ max_in_flight: 10 }, 100, 20, insights, DONE, undefined, m);

    it("목표 = 시점별 시작 횟수 합의 최댓값(피크), 달성 null", () => {
      expect(rates(mix([6, 4], [12.5, 8]))).toEqual({
        target: 21,
        curve: true,
        achieved: null,
        sent: "—",
      });
    });
    it("포화 진단에 achieved_per_sec가 있어도 달성 null", () => {
      expect(rates(mix([6, 4]), sat(7.5))?.achieved).toBeNull();
    });
    it("합의 부동소수 오차는 올림하지 않는다(서버 starts_ceil과 같은 식)", () => {
      expect(rates(mix([540, 0.0000001]))?.target).toBe(540);
    });
    it("목표는 1 이상이다", () => {
      expect(rates(mix([0, 0]))?.target).toBe(1);
    });
    it("mix가 없으면 지금과 같다", () => {
      expect(openLoopRates({ max_in_flight: 10 }, 100, 20, [], DONE)).toBeNull();
    });
  });
  it("profile null/unknown 형태 관대 처리 → null", () => {
    expect(openLoopRates(null, 0, 15, [], DONE)).toBeNull();
  });
});
