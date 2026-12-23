import { STAIR_DEFAULTS } from "../stair";
import { mixLinePoints, runSummary } from "../runSummary";
import type { LoadModelState } from "../loadModel";
import type { RequestMix } from "../../../api/schemas";
import { ko } from "../../../i18n/ko";
import { draftFromMix } from "../mix/mixDraft";
import type { MixSlots } from "../mix/MixSlotHelper";
import {
  answer,
  mixOf,
  planOf,
  RACE_ROWS,
  SHORT,
  SHORT_PLAN,
  SURGE,
  SURGE_PLAN,
  type Plan,
} from "../mix/__tests__/mixEditorFixtures";

// base 에 loadModel 없음 — 각 테스트에서 명시적으로 spread
const base: Omit<LoadModelState, "loadModel"> = {
  rateMode: "fixed",
  vus: 100,
  duration: 300,
  rampUp: 0,
  rampOpen: 0,
  discard: 0,
  targetRps: "100",
  maxInFlight: "200",
  stages: [],
  thinkMin: "",
  thinkMax: "",
  thinkSeed: "",
  rampDown: "graceful",
  workerCount: "1",
  gracefulCap: "",
  stair: STAIR_DEFAULTS,
  requestMix: null,
};

it("closed+fixed: main 세그먼트에 굵은 vus·time, sub=램프업", () => {
  const r = runSummary({ ...base, loadModel: "closed" });
  expect(r.curve).toBe(false);
  expect(r.tone).toBe("ok");
  expect(r.main.map((s) => s.text).join("")).toBe("동시 사용자 100명 · 5분");
  expect(r.main.filter((s) => s.bold).map((s) => s.text)).toEqual(["100", "5분"]);
  expect(r.sub).toBe("상승 없음");
});

it("open+fixed: 굵은 rate·total·time, sub=동시 요청 상한", () => {
  const r = runSummary({ ...base, loadModel: "open" });
  expect(r.main.map((s) => s.text).join("")).toBe("도착률 초당 100회 · 반복 약 30,000회 · 5분");
  expect(r.sub).toBe("동시 요청 상한 200");
});

it("open+fixed 상승: 반복 수는 상승 구간을 절반으로 센다", () => {
  const withRamp = runSummary({
    ...base,
    loadModel: "open",
    targetRps: "40",
    duration: 60,
    rampOpen: 20,
  });
  const text = withRamp.main.map((s) => s.text).join("");
  expect(text).toContain("2,000");
  expect(text).not.toContain("2,400");
  const noRamp = runSummary({ ...base, loadModel: "open", targetRps: "40", duration: 60 });
  expect(noRamp.main.map((s) => s.text).join("")).toContain("2,400");
});

it("invalid(closed vus=0): main='설정을 확인하세요'(굵음 없음) + warn sub", () => {
  const r = runSummary({ ...base, loadModel: "closed", vus: 0 });
  expect(r.tone).toBe("warn");
  expect(r.main).toEqual([{ text: "설정을 확인하세요" }]);
  expect(r.sub).toBe("동시 사용자·시간을 입력");
});

it("closed+curve: main 굵은 peak, curve=true", () => {
  const r = runSummary({
    ...base,
    loadModel: "closed",
    rateMode: "curve",
    stages: [{ target: "50", duration_seconds: "30" }],
  });
  expect(r.curve).toBe(true);
  expect(r.main.map((s) => s.text).join("")).toBe("최대 50명 (곡선)");
  expect(r.main.filter((s) => s.bold).map((s) => s.text)).toEqual(["50"]);
});

it("open+curve: summaryCurveRps 변형, curve=true", () => {
  const r = runSummary({
    ...base,
    loadModel: "open",
    rateMode: "curve",
    stages: [
      { target: "50", duration_seconds: "30" },
      { target: "100", duration_seconds: "60" },
      { target: "80", duration_seconds: "0" },
    ],
  });
  expect(r.curve).toBe(true);
  expect(r.main.map((s) => s.text).join("")).toBe("최대 초당 100회 반복 (곡선)");
  // 0-duration 제외 → 2단계
  expect(r.sub).toContain("2단계");
  expect(r.sub).not.toContain("3단계");
});

it("curve with no valid stages → warn + curve:true", () => {
  const r = runSummary({ ...base, loadModel: "closed", rateMode: "curve", stages: [] });
  expect(r.tone).toBe("warn");
  expect(r.curve).toBe(true);
});

it("open+stair: N계단 · 총 · 계단마다 측정 K초", () => {
  const r = runSummary({
    ...base,
    loadModel: "open",
    rateMode: "stair",
    stair: { ...STAIR_DEFAULTS, targets: "100,200,300" },
  });
  expect(r.main.map((s) => s.text).join("")).toBe("3계단 · 총 3분 15초 · 계단마다 측정 45초");
  expect(r.main.filter((s) => s.bold).map((s) => s.text)).toEqual(["3계단"]);
  expect(r.tone).toBe("ok");
  expect(r.curve).toBe(true);
});

describe("요청별", () => {
  const load = (mix: RequestMix | null, over: Partial<LoadModelState> = {}): LoadModelState => ({
    ...base,
    loadModel: "open",
    rateMode: "mix",
    requestMix: mix,
    ...over,
  });
  const view = (mix: RequestMix, plan: Plan | null, slots?: MixSlots) => ({
    draft: draftFromMix(mix),
    preview: answer(plan),
    slots,
  });
  const slotsOf = (need: number, source: MixSlots["source"] = "run"): MixSlots => ({
    need: { slots: need, point: 3 },
    perStep: new Map(),
    typed: new Map(),
    source,
    setMs: () => {},
  });
  const text = (r: ReturnType<typeof runSummary>) => r.main.map((s) => s.text).join("");

  it("한 줄과 아랫줄", () => {
    const mix = mixOf(SURGE);
    const r = runSummary(load(mix), view(mix, SURGE_PLAN));
    expect(text(r)).toBe("요청별 · 최고 870 RPS · 22분");
    expect(r.sub).toBe("요청 모두 401,400건 · 동시 요청 상한 200");
    expect(r.notes).toEqual([]);
    expect(r.tone).toBe("ok");
  });

  it("답이 없거나 둘째 인자가 없으면 적은 값으로", () => {
    const mix = mixOf(SURGE);
    for (const r of [runSummary(load(mix), view(mix, null)), runSummary(load(mix))]) {
      expect(text(r)).toBe("요청별 · 최고 870 RPS · 22분");
      expect(r.sub).toBe("요청 모두 401,400건 · 동시 요청 상한 200");
    }
    // 비율로 적은 목표도 같은 수가 나온다
    const share: RequestMix = {
      ...mix,
      entry: "share",
      points: mix.points.map((p) => {
        const sum = p.values.reduce((a, b) => a + b, 0);
        return { ...p, total_rps: sum, values: p.values };
      }),
    };
    expect(text(runSummary(load(share)))).toBe("요청별 · 최고 870 RPS · 22분");
    expect(runSummary(load(share)).sub).toBe("요청 모두 401,400건 · 동시 요청 상한 200");
  });

  /** 「마감」에 적은 합(870)보다 조금 많은 875가 나가는 답. */
  const MORE_PLAN = planOf(
    SURGE_PLAN.points.map((p, i) =>
      i === 3
        ? {
            ...p,
            actual: [45, 450, 300, 80],
            problem: { reasons: [], fixed: { values: [45, 450, 300, 80] } },
          }
        : p,
    ),
    [53_000, 223_200.4, 93_300, 32_100],
  );

  it("최고와 건수는 나갈 양이다", () => {
    const mix = mixOf(SURGE);
    const r = runSummary(load(mix), view(mix, MORE_PLAN));
    expect(text(r)).toBe("요청별 · 최고 875 RPS · 22분");
    expect(r.sub).toBe("요청 모두 401,600건 · 동시 요청 상한 200");
    expect(r.notes).toEqual(["시점 1개는 적은 대로 보낼 수 없습니다"]); // 1% 안이라 넘침은 없다
  });

  it("만들 수 없는 시점 수", () => {
    const mix = mixOf(SHORT);
    const r = runSummary(load(mix), view(mix, SHORT_PLAN));
    expect(text(r)).toBe("요청별 · 최고 540 RPS · 22분");
    expect(r.notes).toEqual(["시점 2개는 적은 대로 보낼 수 없습니다"]);
  });

  it("시점이 하나면 개수를 적지 않는다", () => {
    const mix: RequestMix = {
      entry: "rate",
      rows: RACE_ROWS,
      points: [{ name: "", at_seconds: 0, values: SHORT[2] }],
      repeat: 1,
      length_seconds: 60,
    };
    const plan = planOf([SHORT_PLAN.points[2]], [2400, 7500, 7500, 2400]);
    expect(runSummary(load(mix), view(mix, plan)).notes).toEqual(["적은 대로 보낼 수 없습니다"]);
  });

  it("적은 합보다 많이 나가면 어느 시점에 몇 배인지", () => {
    const mix = mixOf(SURGE);
    const plan = planOf(
      SURGE_PLAN.points.map((p, i) =>
        i === 1
          ? {
              ...p,
              actual: [40, 230, 20, 10],
              problem: { reasons: [], fixed: { values: [40, 230, 20, 10] } },
            }
          : p,
      ),
      SURGE_PLAN.expected_requests,
    );
    expect(runSummary(load(mix), view(mix, plan)).notes).toEqual([
      "시점 1개는 적은 대로 보낼 수 없습니다",
      ko.mixRun.overshoot("마감 5분 전", "180", "300", "1.67"),
    ]);
  });

  it("상한이 권장 최소값보다 작으면 — 응답 시간을 읽는 동안은 말하지 않는다", () => {
    const mix = mixOf(SURGE);
    const notes = (slots: MixSlots, maxInFlight = "200") =>
      runSummary(load(mix, { maxInFlight }), view(mix, SURGE_PLAN, slots)).notes;
    expect(notes(slotsOf(1340))).toEqual(["동시 요청 상한이 권장 최소값 1,340보다 작습니다"]);
    expect(notes(slotsOf(200))).toEqual([]);
    expect(notes(slotsOf(1340, "loading"))).toEqual([]);
    expect(notes(slotsOf(1340), "")).toEqual([]); // 칸이 비면 칸 아래 오류가 말한다
  });

  it("요청 줄이 없으면 시작 횟수로", () => {
    const mix: RequestMix = {
      entry: "rate",
      rows: [{ start: true }],
      points: [{ name: "", at_seconds: 0, values: [20] }],
      repeat: 1,
      length_seconds: 1320,
    };
    const r = runSummary(load(mix));
    expect(text(r)).toBe("요청별 · 최고 초당 20번 시작 · 22분");
    expect(r.sub).toBe("시작 모두 26,400번 · 동시 요청 상한 200");
  });

  it("흐름 줄은 합과 건수에 넣지 않는다", () => {
    const mix: RequestMix = {
      entry: "rate",
      rows: [RACE_ROWS[0], { flow: "대기열" }],
      points: [{ name: "", at_seconds: 0, values: [10, 500] }],
      repeat: 1,
      length_seconds: 60,
    };
    const r = runSummary(load(mix));
    expect(text(r)).toBe("요청별 · 최고 10 RPS · 1분");
    expect(r.sub).toContain("요청 모두 600건");
  });

  it("오류가 있으면", () => {
    const r = runSummary(load(null));
    expect(r.main).toEqual([{ text: "요청별 목표를 확인하세요" }]);
    expect(r.sub).toBe("");
    expect(r.tone).toBe("warn");
    expect(r.notes).toEqual([]);
  });

  it("바닥 줄의 꺾은선: 나갈 합, 답이 없으면 적은 합", () => {
    const surge = draftFromMix(mixOf(SURGE));
    const written = mixLinePoints(surge, null);
    expect(written).toHaveLength(10); // 2번 반복
    expect(written.slice(0, 5)).toEqual([
      { t: 0, y: 110 },
      { t: 300, y: 180 },
      { t: 540, y: 530 },
      { t: 600, y: 870 },
      { t: 660, y: 130 },
    ]);
    expect(mixLinePoints(surge, MORE_PLAN)[3]).toEqual({ t: 600, y: 875 });
    const long = draftFromMix(mixOf(SURGE, { repeat: 1000 }));
    expect(mixLinePoints(long, null).length).toBeLessThanOrEqual(56 * 4);
  });
});

it("다른 방식에는 노란 줄이 없다", () => {
  expect(runSummary({ ...base, loadModel: "closed" }).notes).toEqual([]);
  expect(runSummary({ ...base, loadModel: "open" }).notes).toEqual([]);
});

it("open+stair 입력 오류면 warn", () => {
  const r = runSummary({
    ...base,
    loadModel: "open",
    rateMode: "stair",
    stair: { ...STAIR_DEFAULTS, targets: "" },
  });
  expect(r.tone).toBe("warn");
  expect(r.main).toEqual([{ text: "설정을 확인하세요" }]);
});
