import { describe, expect, it } from "vitest";
import { liveBySecond, liveView } from "../liveSeries";
import type { WindowSummary } from "../../api/schemas";

// 기대 ts 값은 전부 하드코딩 리터럴 — LIVE_TRIM_TRAILING_SECONDS import 금지(자기참조 공허 차단, spec §7).
function w(ts_second: number, step_id: string, count: number, error_count: number): WindowSummary {
  return { ts_second, step_id, count, error_count, status_counts: {} };
}

describe("liveBySecond", () => {
  it("같은 초의 스텝 간 count·error를 합산하고 ts 오름차순으로 정렬한다", () => {
    const out = liveBySecond([
      w(101, "b", 5, 1),
      w(100, "a", 3, 0),
      w(100, "b", 7, 2),
      w(102, "a", 4, 0), // max_ts — 트림으로 제외
    ]);
    expect(out).toEqual([
      { ts_second: 100, count: 10, errors: 2 },
      { ts_second: 101, count: 5, errors: 1 },
    ]);
  });

  it("후미 트림: max_ts 초는 표시에서 제외된다", () => {
    const out = liveBySecond([w(100, "a", 1, 0), w(101, "a", 2, 0)]);
    expect(out).toEqual([{ ts_second: 100, count: 1, errors: 0 }]);
  });

  it("빈 입력은 빈 배열", () => {
    expect(liveBySecond([])).toEqual([]);
  });

  it("단일 초 입력은 전량 트림되어 빈 배열", () => {
    expect(liveBySecond([w(100, "a", 9, 3)])).toEqual([]);
  });

  it("무-트래픽 중간 초는 채우지 않는다 (리포트 bySecond와 동일 정책)", () => {
    const out = liveBySecond([w(100, "a", 1, 0), w(105, "a", 2, 1), w(106, "a", 3, 0)]);
    expect(out).toEqual([
      { ts_second: 100, count: 1, errors: 0 },
      { ts_second: 105, count: 2, errors: 1 },
    ]);
  });
});

describe("liveView", () => {
  const wins = [100, 101, 102, 103, 104, 105].map((t) => w(t, "a", 1, 0));
  const edge = (complete_through: number, shown_through: number) => ({
    complete_through,
    shown_through,
    caught_up: false,
    late_workers: [],
  });
  const secs = (v: { points: { ts_second: number }[] }) => v.points.map((p) => p.ts_second);

  it("edge가 없으면 liveBySecond와 같다", () => {
    const v = liveView(wins, undefined);
    expect(secs(v)).toEqual([100, 101, 102, 103, 104]);
    expect(v.partialFrom).toBeNull();
  });
  it("complete 103, shown 104 → 100–104, partialFrom 104", () => {
    const v = liveView(wins, edge(103, 104));
    expect(secs(v)).toEqual([100, 101, 102, 103, 104]);
    expect(v.partialFrom).toBe(104);
  });
  it("complete = shown = 105 → 100–105, partialFrom null", () => {
    const v = liveView(wins, edge(105, 105));
    expect(secs(v)).toEqual([100, 101, 102, 103, 104, 105]);
    expect(v.partialFrom).toBeNull();
  });
  it("요청 없는 뒤쪽 초(complete 110)는 partialFrom null", () => {
    const v = liveView(wins, edge(110, 110));
    expect(v.partialFrom).toBeNull();
    expect(secs(v)).toEqual([100, 101, 102, 103, 104, 105]);
  });
  it("complete 99, shown 102 → partialFrom 100", () => {
    const v = liveView(wins, edge(99, 102));
    expect(secs(v)).toEqual([100, 101, 102]);
    expect(v.partialFrom).toBe(100);
  });
  it("창이 없으면 빈 점", () => {
    expect(liveView([], edge(1, 2))).toEqual({ points: [], partialFrom: null });
  });
});
