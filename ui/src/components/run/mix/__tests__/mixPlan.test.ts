import { describe, expect, it } from "vitest";
import type { MixPreview, MixPreviewPoint, MixReason, RequestMix } from "../../../../api/schemas";
import { draftFromMix, type MixDraft } from "../mixDraft";
import {
  badCells,
  fixable,
  fixedValues,
  mixSeries,
  narrowestPeak,
  overshoot,
  reasonLines,
  repeatAt,
  requestSum,
  sentValues,
  shownRows,
  thinned,
  valuesAt,
} from "../mixPlan";
import { flowOf, stepInfo, tableOf } from "./mixDraftFixtures";

type Plan = NonNullable<MixPreview["plan"]>;

/** 시점마다 [시각, 줄별 값]. 시점 하나면 실행 시간은 600초. */
function draftAt(points: [number, number[]][], extra: Partial<RequestMix> = {}): MixDraft {
  return draftFromMix({
    entry: "rate",
    rows: points[0][1].map((_, k) => ({ steps: [{ id: `s${k}`, url: "GET /a" }] })),
    points: points.map(([at, values]) => ({ name: "", at_seconds: at, values })),
    repeat: 1,
    ...(points.length === 1 ? { length_seconds: 600 } : {}),
    ...extra,
  });
}

function pointOf(targets: number[], actual: number[], extra: object = {}): MixPreviewPoint {
  return { name: "", at_seconds: 0, targets, actual, starts: [], ...extra };
}
const problem = (reasons: MixReason[] = [], values: number[] = [], total_rps?: number) => ({
  problem: {
    reasons,
    fixed: { values, ...(total_rps === undefined ? {} : { total_rps }) },
  },
});
const planOf = (...points: MixPreviewPoint[]): Plan => ({
  points,
  peak_starts: 0,
  total_seconds: 600,
  expected_requests: [],
});

describe("requestSum · sentValues", () => {
  const rows = [
    { steps: [{ id: "s0", url: "GET /a" }] },
    { flow: "대기열" },
    { steps: [{ id: "s1", url: "GET /b" }] },
  ];
  const d = draftFromMix({
    entry: "rate",
    rows,
    points: [{ name: "", at_seconds: 0, values: [3, 100, 4] }],
    repeat: 1,
    length_seconds: 600,
  });

  it("adds the request rows only", () => {
    expect(requestSum(d)([3, 100, 4])).toBe(7);
  });

  it("takes the answer when there is one, else what is written", () => {
    expect(sentValues(d, null)).toEqual([[3, 100, 4]]);
    expect(sentValues(d, planOf(pointOf([3, 100, 4], [2, 90, 5])))).toEqual([[2, 90, 5]]);
  });
});

describe("mixSeries", () => {
  it("draws one point flat over the run length, without unrolling repeats", () => {
    const d = draftAt([[0, [1]]], { repeat: 2 });
    expect(mixSeries(d, [[5]])).toEqual([
      { t: 0, v: [5] },
      { t: 600, v: [5] },
    ]);
  });

  it("is flat before a first point later than zero", () => {
    const d = draftAt([
      [60, [1]],
      [600, [1]],
    ]);
    expect(mixSeries(d, [[5], [9]])).toEqual([
      { t: 0, v: [5] },
      { t: 60, v: [5] },
      { t: 600, v: [9] },
    ]);
  });

  it("joins three points and keeps each column's values with its time", () => {
    const d = draftAt([
      [0, [1]],
      [300, [1]],
      [600, [1]],
    ]);
    const s = mixSeries(d, [[10], [30], [20]]);
    expect(s).toEqual([
      { t: 0, v: [10] },
      { t: 300, v: [30] },
      { t: 600, v: [20] },
    ]);
    // 열이 아직 시각 순이 아니어도 값은 제 시각에 붙는다.
    const unsorted = draftAt([
      [600, [1]],
      [0, [1]],
    ]);
    expect(mixSeries(unsorted, [[10], [30]])).toEqual([
      { t: 0, v: [30] },
      { t: 600, v: [10] },
    ]);
  });
});

describe("valuesAt", () => {
  const s = [
    { t: 0, v: [10, 0] },
    { t: 100, v: [20, 40] },
    { t: 200, v: [0, 40] },
  ];
  it("follows the line between points and holds at both ends", () => {
    expect(valuesAt(s, 0)).toEqual([10, 0]);
    expect(valuesAt(s, 50)).toEqual([15, 20]);
    expect(valuesAt(s, 100)).toEqual([20, 40]);
    expect(valuesAt(s, 150)).toEqual([10, 40]);
    expect(valuesAt(s, 200)).toEqual([0, 40]);
    expect(valuesAt(s, -1)).toEqual([10, 0]);
    expect(valuesAt(s, 999)).toEqual([0, 40]);
  });
});

describe("repeatAt", () => {
  const d = draftAt([[0, [1]]], { repeat: 3 });
  it("starts the next round at a boundary and ends inside the last one", () => {
    expect(repeatAt(d, 0)).toEqual({ round: 1, inside: 0 });
    expect(repeatAt(d, 599)).toEqual({ round: 1, inside: 599 });
    expect(repeatAt(d, 600)).toEqual({ round: 2, inside: 0 });
    expect(repeatAt(d, 1200)).toEqual({ round: 3, inside: 0 });
    expect(repeatAt(d, 1800)).toEqual({ round: 3, inside: 600 });
  });
});

describe("thinned", () => {
  const sum = (v: number[]) => v.reduce((a, b) => a + b, 0);
  /** 10초마다 하나씩 100점. 57번째가 가장 크고 23번째가 가장 작다. */
  const hundred = Array.from({ length: 100 }, (_, i) => ({
    t: i * 10,
    v: i === 57 ? [900, 90] : i === 23 ? [0, 1] : [100 + (i % 7), 50 - (i % 5)],
  }));

  it("unrolls the repeats and drops nothing while there is room", () => {
    const s = [
      { t: 0, v: [1] },
      { t: 60, v: [5] },
      { t: 100, v: [2] },
    ];
    // 반복 경계에서는 한 시각에 점이 둘 — 마지막 값 → 첫 값.
    expect(thinned(s, 2, 1000, sum)).toEqual([...s, ...s.map((p) => ({ t: p.t + 100, v: p.v }))]);
    const whole = thinned(hundred, 3, 300, sum);
    expect(whole).toHaveLength(300);
    expect(whole[157]).toEqual({ t: 990 + 570, v: [900, 90] });
    expect(whole[157].v).toBe(hundred[57].v); // 줄 값 배열은 반복끼리 함께 쓴다
  });

  it("keeps the highest and the lowest sum and both ends of 100,000 points", () => {
    const thin = thinned(hundred, 1000, 982, sum);
    expect(thin.length).toBeLessThanOrEqual(982 * 4);
    expect(thin[0]).toEqual({ t: 0, v: hundred[0].v });
    expect(thin[thin.length - 1]).toEqual({ t: 990_000, v: hundred[99].v });
    expect(thin.every((p, i) => i === 0 || p.t >= thin[i - 1].t)).toBe(true);
    // 가로 칸마다 원래 점들의 가장 큰 합과 가장 작은 합이 그대로 있다.
    const span = (points: { t: number; v: number[] }[]) => {
      const cols = new Map<number, [number, number]>();
      for (const p of points) {
        const c = Math.min(981, Math.floor((p.t / 990_000) * 982));
        const [lo, hi] = cols.get(c) ?? [Infinity, -Infinity];
        cols.set(c, [Math.min(lo, sum(p.v)), Math.max(hi, sum(p.v))]);
      }
      return cols;
    };
    expect(span(thin)).toEqual(span(thinned(hundred, 1000, Infinity, sum)));
  });

  it("keeps where a long line starts, so its slope does not change", () => {
    // 앞 1%에 점이 몰려 있고 그 마지막 점에서 긴 직선이 시작된다.
    const crowded = Array.from({ length: 50 }, (_, i) => ({
      t: i / 10,
      v: [i === 20 ? 100 : i === 30 ? 0 : 40],
    }));
    const s = [...crowded, { t: 1000, v: [90] }];
    const thin = thinned(s, 1, 10, sum);
    expect(thin.map((p) => p.t)).toEqual([0, 2, 3, 4.9, 1000]);
  });

  it("draws a run of no length as it is", () => {
    const s = [
      { t: 0, v: [1] },
      { t: 0, v: [1] },
    ];
    expect(thinned(s, 1, 100, sum)).toEqual(s);
  });
});

describe("narrowestPeak", () => {
  const of = (...points: [t: number, total: number][]) =>
    narrowestPeak(
      points.map(([t, total]) => ({ t, v: [total] })),
      ([total]) => total,
    );

  it("is the width of a peak or a dip at half its height", () => {
    // 양쪽 60초
    expect(of([0, 110], [300, 180], [540, 530], [600, 870], [660, 130])).toBe(60);
    expect(of([0, 50], [300, 50], [310, 10], [330, 50], [600, 50])).toBe(15);
    expect(of([0, 10], [299, 10], [300, 100], [301, 10], [600, 10])).toBe(1);
  });

  it("adds a flat top to half of both sides", () => {
    expect(of([0, 10], [299, 10], [300, 100], [301, 100], [302, 10], [600, 10])).toBe(2);
    expect(of([0, 90], [299, 90], [300, 10], [301, 10], [302, 90], [600, 90])).toBe(2);
    // 1초 만에 뛰어 5분 머문다. 처음의 낮은 구간이 299 + 0.5초로 가장 좁다.
    expect(of([0, 110], [299, 110], [300, 870], [600, 870])).toBe(299.5);
  });

  it("goes on into the next repeat at the end", () => {
    // 끝의 100과 처음의 100은 한 봉우리
    expect(of([0, 100], [1, 10], [599, 10], [600, 100])).toBe(1);
    // 끝에서 바로 떨어지는 봉우리
    expect(of([0, 10], [590, 10], [600, 100])).toBe(5);
    expect(of([0, 10], [300, 10], [301, 50], [599, 50], [600, 10])).toBe(299);
  });

  it("does not count short gaps on the way up or down", () => {
    expect(of([0, 10], [299, 40], [300, 50], [301, 60], [600, 100])).toBeGreaterThan(100);
  });

  it("reads two points at the same time as a wall", () => {
    expect(of([0, 10], [300, 10], [300, 50], [600, 50])).toBe(300);
    // 폭이 0인 봉우리는 그려지지 않는다.
    expect(of([0, 10], [300, 10], [300, 50], [300, 10], [600, 10])).toBe(600);
  });

  it("does not take the last digits of a sum for a peak", () => {
    expect(of([0, 10], [299, 10], [300, 870.0000001], [301, 870], [600, 870])).toBe(299.5);
  });

  it("finds nothing in a level line", () => {
    expect(of([0, 10], [600, 10])).toBe(Infinity);
    expect(of([0, 10], [1, 10], [600, 10])).toBe(Infinity);
  });

  describe("leaves out what is lower than the given height", () => {
    const low = (...points: [t: number, total: number][]) =>
      narrowestPeak(
        points.map(([t, total]) => ({ t, v: [total] })),
        ([total]) => total,
        1,
      );

    it("a lone dent, and not one of exactly that height", () => {
      expect(low([0, 100], [300, 100], [301, 99.5], [302, 100], [600, 100])).toBe(Infinity);
      expect(low([0, 100], [300, 100], [301, 99], [302, 100], [600, 100])).toBe(1);
      expect(low([0, 100], [300, 100], [301, 100.5], [302, 100], [600, 100])).toBe(Infinity);
      expect(low([0, 100], [300, 100], [301, 101], [302, 100], [600, 100])).toBe(1);
    });

    it("but still finds a real peak whose top is uneven", () => {
      // 꼭대기 2초 안의 0.5짜리 요철은 꼭대기의 일부다: 2 + (1 + 1) / 2
      expect(
        low([0, 10], [299, 10], [300, 100], [301, 99.5], [302, 100], [303, 10], [600, 10]),
      ).toBe(3);
      expect(
        low([0, 10], [299, 10], [300, 99.5], [301, 100], [302, 99.5], [303, 10], [600, 10]),
      ).toBe(3);
    });

    it("and does not take small steps on a slope for a flat", () => {
      expect(low([0, 10], [1, 10.6], [2, 11.2], [3, 11.8], [300, 50], [600, 10])).toBeGreaterThan(
        100,
      );
    });
  });
});

describe("shownRows", () => {
  it("keeps the seven largest, earlier first on a tie, in row order", () => {
    const expected = [1, 9, 2, 8, 2, 7, 6, 5];
    expect(shownRows([0, 1, 2, 3, 4, 5, 6, 7], expected)).toEqual([1, 2, 3, 4, 5, 6, 7]);
    expect(shownRows([0, 1, 2, 3, 4, 5, 6, 7], [9, 9, 9, 9, 9, 9, 9, 9])).toEqual([
      0, 1, 2, 3, 4, 5, 6,
    ]);
  });

  it("keeps every row when there are seven or fewer", () => {
    expect(shownRows([0, 2, 5], [1, 0, 3, 0, 0, 2])).toEqual([0, 2, 5]);
  });
});

describe("badCells", () => {
  const bad = (targets: number[], actual: number[]) =>
    badCells(pointOf(targets, actual, problem()));

  it("marks only differences that can be seen", () => {
    // 전체 1,000,000의 1e-6배 = 1 이하
    expect(bad([1_000_000, 0], [1_000_000, 0.9])).toEqual([false, false]);
    // 0.05는 목표 10의 1%(0.1)보다 작아도 보인다
    expect(bad([10, 100], [10.05, 100])).toEqual([true, false]);
    // 0.04는 0.05보다 작지만 목표 2의 2%
    expect(bad([2, 100], [2.04, 100])).toEqual([true, false]);
    expect(bad([100, 100], [100.04, 100])).toEqual([false, false]);
  });

  it("marks nothing at a point without a problem", () => {
    expect(badCells(pointOf([100, 100], [200, 200]))).toEqual([false, false]);
  });
});

describe("reasonLines", () => {
  const table = tableOf(
    [
      stepInfo("s0", "/a", [1, 0], "구매하기"),
      stepInfo("s1", "/b", [1, 0], "배당률 조회"),
      stepInfo("s2", "/c", [1, 0], "상품 목록"),
      stepInfo("s3", "/d", [1, 0], "검색"),
      stepInfo("s4", "/e", [1, 0], "상품 상세"),
    ],
    [flowOf("가"), flowOf("대기열 확인", true)],
  );
  const d = draftFromMix({
    entry: "rate",
    rows: [
      ...[0, 1, 2, 3, 4].map((k) => ({ steps: [{ id: `s${k}`, url: "GET /a" }] })),
      { flow: "대기열 확인" },
      { start: true },
    ],
    points: [{ name: "", at_seconds: 0, values: [1, 1, 1, 1, 1, 1, 1] }],
    repeat: 1,
    length_seconds: 10,
  });
  const lines = (...reasons: MixReason[]) =>
    reasonLines(planOf(pointOf([], [], problem(reasons))), d, table);
  const pair = (row: number, per: [number, number], short = 1): MixReason => ({
    kind: "pair",
    row,
    needs: 1,
    per,
    short,
  });

  it("says how often the needed request goes out", () => {
    expect(lines(pair(0, [1, 1]))).toEqual([
      "구매하기를 1번 보낼 때마다 배당률 조회가 적어도 1번 나갑니다.",
    ]);
    expect(lines(pair(0, [2, 1]))).toEqual([
      "구매하기를 2번 보낼 때마다 배당률 조회가 적어도 1번 나갑니다.",
    ]);
    expect(lines(pair(5, [1, 3]))).toEqual([
      "「대기열 확인」 흐름을 1번 시작할 때마다 배당률 조회가 적어도 3번 나갑니다.",
    ]);
    expect(lines(pair(6, [1, 1]))).toEqual([
      "시나리오를 1번 시작할 때마다 배당률 조회가 적어도 1번 나갑니다.",
    ]);
  });

  it("says the same pair once for two points", () => {
    const plan = planOf(
      pointOf([], [], problem([pair(0, [1, 1], 50)])),
      pointOf([], []),
      pointOf([], [], problem([pair(0, [1, 1], 180)])),
    );
    expect(reasonLines(plan, d, table)).toEqual([
      "구매하기를 1번 보낼 때마다 배당률 조회가 적어도 1번 나갑니다.",
    ]);
  });

  it("names the tied requests", () => {
    expect(lines({ kind: "tied", short: [4, 3], more: [2] })).toEqual([
      "「상품 상세」와 「검색」을 적은 만큼 보내려면 「상품 목록」이 적은 것보다 더 나가야 합니다.",
    ]);
    expect(lines({ kind: "tied", short: [0], more: [2, 3] })).toEqual([
      "「구매하기」를 적은 만큼 보내려면 「상품 목록」과 「검색」 가운데 하나 이상이 적은 것보다 더 나가야 합니다.",
    ]);
  });

  it("calls a needed flow or start row something that is started", () => {
    const needs = (row: number, needsRow: number, per: [number, number]): MixReason => ({
      kind: "pair",
      row,
      needs: needsRow,
      per,
      short: 1,
    });
    expect(lines(needs(2, 5, [1, 1]))).toEqual([
      "상품 목록을 1번 보낼 때마다 「대기열 확인」 흐름이 적어도 1번 시작됩니다.",
    ]);
    expect(lines(needs(5, 6, [1, 2]))).toEqual([
      "「대기열 확인」 흐름을 1번 시작할 때마다 시나리오가 적어도 2번 시작됩니다.",
    ]);
    expect(lines(needs(6, 5, [3, 1]))).toEqual([
      "시나리오를 3번 시작할 때마다 「대기열 확인」 흐름이 적어도 1번 시작됩니다.",
    ]);
  });

  it("names a tied flow row as a flow", () => {
    expect(lines({ kind: "tied", short: [5], more: [2] })).toEqual([
      "「대기열 확인」 흐름을 적은 만큼 보내려면 「상품 목록」이 적은 것보다 더 나가야 합니다.",
    ]);
    expect(lines({ kind: "tied", short: [0], more: [5] })).toEqual([
      "「구매하기」를 적은 만큼 보내려면 「대기열 확인」 흐름이 적은 것보다 더 나가야 합니다.",
    ]);
    expect(lines({ kind: "tied", short: [0], more: [5, 2] })).toEqual([
      "「구매하기」를 적은 만큼 보내려면 「대기열 확인」 흐름과 「상품 목록」 가운데 하나 이상이 적은 것보다 더 나가야 합니다.",
    ]);
  });

  it("drops control and direction characters from the names", () => {
    const dirtyTable = tableOf(
      [
        stepInfo("s0", "/a", [1, 0], "구매\u202e하기"),
        stepInfo("s1", "/b", [1, 0], "배당률\u0007 조회"),
      ],
      [flowOf("가"), flowOf("대기열\u2066 확인", true)],
    );
    const dirty = draftFromMix({
      entry: "rate",
      rows: [
        { steps: [{ id: "s0", url: "GET /a" }] },
        { steps: [{ id: "s1", url: "GET /b" }] },
        { flow: "대기열\u2066 확인" },
      ],
      points: [{ name: "", at_seconds: 0, values: [1, 1, 1] }],
      repeat: 1,
      length_seconds: 10,
    });
    const reasons: MixReason[] = [
      pair(0, [1, 1]),
      { kind: "pair", row: 2, needs: 1, per: [1, 1], short: 1 },
      { kind: "pair", row: 0, needs: 2, per: [1, 1], short: 1 },
      { kind: "tied", short: [0], more: [2] },
    ];
    expect(reasonLines(planOf(pointOf([], [], problem(reasons))), dirty, dirtyTable)).toEqual([
      "구매하기를 1번 보낼 때마다 배당률 조회가 적어도 1번 나갑니다.",
      "「대기열 확인」 흐름을 1번 시작할 때마다 배당률 조회가 적어도 1번 나갑니다.",
      "구매하기를 1번 보낼 때마다 「대기열 확인」 흐름이 적어도 1번 시작됩니다.",
      "「구매하기」를 적은 만큼 보내려면 「대기열 확인」 흐름이 적은 것보다 더 나가야 합니다.",
    ]);
  });

  it("writes no line for a point that cannot be made but names no reason", () => {
    expect(lines()).toEqual([]);
  });

  it("lists three names and counts the rest", () => {
    expect(lines({ kind: "tied", short: [0, 1, 2, 3], more: [4] })).toEqual([
      "「구매하기」, 「배당률 조회」, 「상품 목록」 외 1개를 적은 만큼 보내려면 「상품 상세」가 적은 것보다 더 나가야 합니다.",
    ]);
    expect(lines({ kind: "tied", short: [4], more: [0, 1, 2] })).toEqual([
      "「상품 상세」를 적은 만큼 보내려면 「구매하기」, 「배당률 조회」, 「상품 목록」 가운데 하나 이상이 적은 것보다 더 나가야 합니다.",
    ]);
  });
});

describe("overshoot", () => {
  const d = draftFromMix({
    entry: "rate",
    rows: [
      { steps: [{ id: "s0", url: "GET /a" }] },
      { steps: [{ id: "s1", url: "GET /b" }] },
      { flow: "대기" },
    ],
    points: [
      { name: "", at_seconds: 0, values: [1, 1, 1] },
      { name: "마감", at_seconds: 600, values: [1, 1, 1] },
    ],
    repeat: 1,
  });

  it("picks the point that sends the most times what was written", () => {
    const plan = planOf(
      pointOf([100, 0, 5], [200, 0, 5]),
      // flow 줄(셋째)은 세지 않는다.
      pointOf([60, 40, 500], [600, 150, 500]),
    );
    expect(overshoot(plan, d)).toEqual({ point: 1, written: 100, actual: 750 });
  });

  it("ignores one percent or less", () => {
    expect(overshoot(planOf(pointOf([100, 0, 0], [101, 0, 0])), d)).toBeNull();
    expect(overshoot(planOf(pointOf([100, 0, 0], [101.1, 0, 0])), d)).toEqual({
      point: 0,
      written: 100,
      actual: 101.1,
    });
  });

  it("counts a point that wrote nothing but still sends", () => {
    const plan = planOf(pointOf([100, 0, 0], [500, 0, 0]), pointOf([0, 0, 10], [10, 0, 10]));
    expect(overshoot(plan, d)).toEqual({ point: 1, written: 0, actual: 10 });
    expect(overshoot(planOf(pointOf([0, 0, 10], [1e-12, 0, 10])), d)).toBeNull();
  });
});

describe("fixedValues", () => {
  it("takes the fixed values of the points that have a problem", () => {
    const plan = planOf(
      pointOf([1, 1], [1, 1]),
      pointOf([1, 2], [1, 1], problem([], [2, 2])),
      pointOf([1, 3], [1, 1], problem([], [50, 50], 6)),
    );
    expect(fixedValues(plan)).toEqual([
      { point: 1, values: [2, 2], total: undefined },
      { point: 2, values: [50, 50], total: 6 },
    ]);
  });
});

describe("fixable", () => {
  const rateDraft = draftAt([[0, [1, 1]]]);
  const fixedPlan = (values: number[], total?: number) =>
    planOf(pointOf([1, 1], [1, 1], problem([], values, total)));

  it("is true while the fixed values stay within the limit", () => {
    expect(fixable(fixedPlan([500_000, 500_000]), rateDraft)).toBe(true);
    expect(fixable(fixedPlan([500_000, 500_001]), rateDraft)).toBe(false);
  });

  it("adds flow starts to the total in share entry", () => {
    const share = draftFromMix({
      entry: "share",
      rows: [{ steps: [{ id: "s0", url: "GET /a" }] }, { flow: "대기" }],
      points: [{ name: "", at_seconds: 0, total_rps: 1, values: [100, 1] }],
      repeat: 1,
      length_seconds: 10,
    });
    expect(fixable(fixedPlan([999_999, 1], 999_999), share)).toBe(true);
    expect(fixable(fixedPlan([999_999, 2], 999_999), share)).toBe(false);
  });
});
