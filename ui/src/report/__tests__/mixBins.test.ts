import { describe, expect, it } from "vitest";
import type { ReportRequestMix } from "../../api/schemas";
import { binAt, binWidth, mixBins, mixMarks, targetArea, targetCorners } from "../mixBins";
import { mixReportModel } from "../mixReport";
import { mixReportFixture, second, STARTED_AT_MS, stoppedAt, type MixFixture } from "./mixFixture";

const model = (f: MixFixture) => {
  const m = mixReportModel(f, () => null);
  if (m === null) throw new Error("model is null");
  return m;
};
const bins = (f: MixFixture, row: number, columns: number) =>
  mixBins(f.request_mix, model(f), row, columns);

/** 시점 (초, 값) 목록으로 줄 하나짜리 목표를 만든다. */
function targetOnly(points: [number, number][], length: number, repeat = 1): ReportRequestMix {
  const f = mixReportFixture().request_mix;
  return {
    ...f,
    length_seconds: length,
    repeat,
    points: points.map(([at_seconds, v]) => ({
      name: "",
      at_seconds,
      targets: [v],
      actual: [v],
      starts: [v],
    })),
  };
}

describe("targetArea", () => {
  it("target_area_is_exact", () => {
    const once = mixReportFixture().request_mix;
    expect(targetArea(once, 1, 0, 10)).toBeCloseTo(30, 9);
    expect(targetArea(once, 1, 10, 20)).toBeCloseTo(130, 9);
    expect(targetArea(once, 1, 5, 15)).toBeCloseTo(65, 9);
    const twice = { ...once, repeat: 2 };
    expect(targetArea(twice, 1, 15, 25)).toBeCloseTo(95, 9);
    expect(targetArea(twice, 1, 20, 30)).toBeCloseTo(30, 9);
    expect(targetArea(twice, 1, 40, 50)).toBe(0);
    expect(targetArea(targetOnly([[0, 3]], 20), 0, 4, 11)).toBeCloseTo(21, 9);
    expect(
      targetArea(
        targetOnly(
          [
            [5, 4],
            [10, 4],
          ],
          10,
        ),
        0,
        0,
        5,
      ),
    ).toBeCloseTo(20, 9);
  });
});

describe("binWidth", () => {
  it("bin_width_steps", () => {
    expect(binWidth(1200, 1018)).toBe(2);
    expect(binWidth(20, 1018)).toBe(1);
    expect(binWidth(1300, 258)).toBe(10);
    expect(binWidth(2_678_400, 246)).toBe(21600);
  });
});

describe("mixBins", () => {
  it("full_run_bins", () => {
    const b = bins(mixReportFixture(), 1, 1018);
    expect(b.width).toBe(1);
    expect(b.bins).toHaveLength(20);
    expect(b.bins[9].target).toBeCloseTo(4.8, 9);
    expect(b.bins[0]).toMatchObject({ from: 0, to: 1, sent: 0, errors: 0, p95Us: null });
    expect(b.bins[14]).toMatchObject({ sent: 12, errors: 1, p95Us: 210_000 });
  });

  it("spike_fully_sent_is_not_short", () => {
    const points: [number, number][] = [
      [0, 0],
      [6, 0],
      [7, 30],
      [9, 30],
      [10, 0],
      [20, 0],
    ];
    const f = mixReportFixture();
    f.request_mix = targetOnly(points, 20);
    f.request_mix.rows = [
      {
        ...mixReportFixture().request_mix.rows[1],
        seconds: Array.from({ length: 20 }, (_, t) =>
          second(t, targetArea(f.request_mix, 0, t, t + 1)),
        ),
      },
    ];
    const b = bins(f, 0, 4);
    expect(b.width).toBe(5);
    expect(Math.max(...b.bins.map((x) => x.sent ?? 0))).toBeGreaterThan(10);
    for (const x of b.bins) {
      expect(Math.abs((x.target ?? NaN) - (x.sent ?? NaN))).toBeLessThanOrEqual(1e-9);
    }
  });

  it("same_time_has_the_same_target_in_every_repeat", () => {
    const points: [number, number][] = [
      [0, 60],
      [12, 110],
      [20, 300],
      [25, 450],
      [30, 30],
    ];
    const f = mixReportFixture();
    f.request_mix = targetOnly(points, 30, 2);
    f.run.ended_at = STARTED_AT_MS + 60_000;
    const { width, bins: b } = bins(f, 0, 1018);
    expect(width).toBe(1);
    expect(b).toHaveLength(60);
    expect(b[1].target).toBe(66.25);
    expect(b[31].target).toBe(66.25);
    expect(b.slice(30).map((x) => x.target)).toEqual(b.slice(0, 30).map((x) => x.target));
  });

  it("a_short_bin_late_in_a_long_run_has_an_exact_target", () => {
    // 31일 동안 초당 70만 번 안팎. 실행이 멈춘 자리에서 끊긴 1초 칸도 값이 흐려지지 않는다.
    const day = 86_400;
    const f = mixReportFixture();
    f.request_mix = targetOnly(
      [
        [0, 700_000.1],
        [day, 700_000.4],
      ],
      day,
      31,
    );
    f.run.status = "aborted";
    f.run.ended_at = STARTED_AT_MS + (30 * day + 43_201) * 1000;
    const b = bins(f, 0, 1018).bins;
    const cut = b.find((x) => x.from === 30 * day + 43_200)!;
    expect(cut.to).toBe(cut.from + 1);
    // 700000.1 + 0.3 × 43200.5 ÷ 86400
    expect(cut.target).toBeCloseTo(700_000.250001736, 6);
  });

  it("stopped_run_bins", () => {
    const b = bins(stoppedAt(mixReportFixture(), 13, "aborted", 12_300), 1, 4);
    expect(b.width).toBe(5);
    expect(b.bins.map((x) => [x.from, x.to])).toEqual([
      [0, 5],
      [5, 10],
      [10, 13],
      [13, 15],
      [15, 20],
    ]);
    expect(b.bins[2].target).toBeCloseTo(22.2 / 3, 9);
    expect(b.bins[2].sent).toBe(12);
    for (const x of b.bins.slice(3)) {
      expect([x.sent, x.errors, x.p95Us]).toEqual([null, null, null]);
      expect(x.target).not.toBeNull();
    }
  });

  it("late_answers_have_their_own_bin", () => {
    const f = mixReportFixture();
    f.request_mix.rows[1].seconds.push(second(22, 2, 300_000));
    const b = bins(f, 1, 5);
    expect(b.bins.map((x) => [x.from, x.to])).toEqual([
      [0, 5],
      [5, 10],
      [10, 15],
      [15, 20],
      [20, 23],
    ]);
    expect(b.bins[4].target).toBeNull();
    expect(b.bins[4].sent).toBeCloseTo(2 / 3, 9);
    expect(b.bins[4].p95Us).toBe(300_000);
    expect(b.bins[3].target).not.toBeNull();
  });

  it("puts a second from before the start into the first bin", () => {
    const f = mixReportFixture();
    f.request_mix.rows[1].seconds.unshift(second(-1, 7, 500_000));
    const b = bins(f, 1, 1018);
    expect(b.bins[0]).toMatchObject({ sent: 7, p95Us: 500_000 });
  });

  it("a second absurdly far away changes nothing", () => {
    const plain = bins(mixReportFixture(), 1, 1018);
    for (const at of [20 + 86_400 + 1, 1e8, 1e12, -1e12]) {
      const f = mixReportFixture();
      f.request_mix.rows[1].seconds.push(second(at, 0));
      expect(model(f).end, `${at}`).toBe(20);
      expect(bins(f, 1, 1018), `${at}`).toEqual(plain);
    }
    // 그림에 들지 않는 초의 수를 마지막 칸에 얹지 않는다.
    const f = mixReportFixture();
    f.request_mix.rows[1].seconds.push(second(1e8, 7, 900_000, 5));
    expect(bins(f, 1, 1018)).toEqual(plain);
  });

  it("an answer up to a day after the end is still drawn", () => {
    const f = mixReportFixture();
    f.request_mix.rows[1].seconds.push(second(20 + 86_400, 3));
    expect(model(f).end).toBe(20 + 86_400 + 1);
    const last = bins(f, 1, 1018).bins.at(-1)!;
    expect((last.sent ?? 0) * (last.to - last.from)).toBeCloseTo(3, 9);
  });

  it("averages a bin from whole counts", () => {
    const f = mixReportFixture();
    f.request_mix.rows[1].seconds = Array.from({ length: 10 }, (_, t) =>
      second(t, 1, undefined, 1),
    );
    const b = bins(f, 1, 2);
    expect(b.width).toBe(10);
    expect(b.bins[0].sent).toBe(1);
    expect(b.bins[0].errors).toBe(1);
  });

  it("p95_of_a_bin_is_the_slowest_second", () => {
    const f = mixReportFixture();
    f.request_mix.rows[1].seconds = [second(0, 1, 90_000), second(1, 1), second(2, 1, 210_000)];
    expect(bins(f, 1, 4).bins[0].p95Us).toBe(210_000);
  });

  it("a_day_of_seconds_is_binned", () => {
    const f = mixReportFixture();
    f.run = { ...f.run, ended_at: STARTED_AT_MS + 200_000_000 };
    f.request_mix.length_seconds = 200;
    f.request_mix.repeat = 1000;
    f.request_mix.points = f.request_mix.points.map((p, i) => ({ ...p, at_seconds: i * 100 }));
    f.request_mix.rows[1].seconds = Array.from({ length: 200_000 }, (_, t) => second(t, 10));
    const b = bins(f, 1, 1018);
    expect(b.width).toBe(300);
    expect(b.bins).toHaveLength(667);
    expect(b.bins.reduce((n, x) => n + (x.sent ?? 0) * (x.to - x.from), 0)).toBe(2_000_000);
  });

  it("finds the bin of a second", () => {
    const b = bins(stoppedAt(mixReportFixture(), 13, "aborted", 12_300), 1, 4);
    expect([-1, 0, 4, 5, 12, 13, 14, 19, 20, 99].map((t) => binAt(b, t))).toEqual([
      0, 0, 0, 1, 2, 3, 3, 4, 4, 4,
    ]);
  });
});

describe("targetCorners", () => {
  it("has two points at the same time where a repeat ends", () => {
    const twice = { ...mixReportFixture().request_mix, repeat: 2 };
    expect(targetCorners(twice, 1)).toEqual([
      { t: 0, v: 1 },
      { t: 10, v: 5 },
      { t: 20, v: 21 },
      { t: 20, v: 1 },
      { t: 30, v: 5 },
      { t: 40, v: 21 },
    ]);
  });

  it("holds the value before the first point and with a single point", () => {
    expect(targetCorners(targetOnly([[5, 4]], 10, 2), 0)).toEqual([
      { t: 0, v: 4 },
      { t: 5, v: 4 },
      { t: 10, v: 4 },
      { t: 10, v: 4 },
      { t: 15, v: 4 },
      { t: 20, v: 4 },
    ]);
    expect(
      targetCorners(
        targetOnly(
          [
            [5, 4],
            [10, 6],
          ],
          10,
        ),
        0,
      ),
    ).toEqual([
      { t: 0, v: 4 },
      { t: 5, v: 4 },
      { t: 10, v: 6 },
    ]);
  });
});

describe("mixMarks", () => {
  const marks = (repeat: number, width: number, small = false) => {
    const f = mixReportFixture();
    f.request_mix.repeat = repeat;
    return mixMarks(f.request_mix, model(f), width, small);
  };

  it("marks_thin_out", () => {
    expect(marks(1, 1000)).toEqual([
      { t: 0, kind: "point", label: "평상시" },
      { t: 10, kind: "point", label: "오픈" },
      { t: 20, kind: "peak", label: "마감", strong: true },
    ]);
    expect(marks(1, 60).map((x) => x.label)).toEqual([null, null, "마감"]);

    const many = marks(100, 1000);
    expect(many).toHaveLength(99);
    expect(many.every((x) => x.kind === "repeat" && x.label === null)).toBe(true);
    expect(marks(1000, 1000)).toEqual([]);

    expect(marks(2, 1000, true)).toEqual([
      { t: 20, kind: "repeat", label: null },
      { t: 40, kind: "peak", label: null },
    ]);
  });

  it("marks the boundary once between repeats", () => {
    expect(marks(2, 1000).map((x) => [x.t, x.kind, x.label])).toEqual([
      [0, "point", "평상시"],
      [10, "point", "오픈"],
      [20, "repeat", "마감"],
      [30, "point", "오픈"],
      [40, "peak", "마감"],
    ]);
  });
});
