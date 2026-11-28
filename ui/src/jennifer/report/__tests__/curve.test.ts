import { describe, expect, it } from "vitest";
import { bandPath, linePath, type Pt } from "../curve";

function numbersIn(d: string): number[] {
  return (d.match(/-?\d+(?:\.\d+)?/g) ?? []).map(Number);
}

describe("linePath", () => {
  it("peak gets a zero tangent", () => {
    expect(
      linePath([
        [0, 0],
        [10, 10],
        [20, 0],
      ]),
    ).toBe("M0.0 0.0C3.3 3.3 6.7 10.0 10.0 10.0C13.3 10.0 16.7 3.3 20.0 0.0");
  });

  it("a gap splits the line and single points become h0.01 dots", () => {
    expect(linePath([[0, 0], null, [20, 5]])).toBe("M0.0 0.0h0.01M20.0 5.0h0.01");
  });

  it("straight line stays straight", () => {
    expect(
      linePath([
        [0, 0],
        [10, 10],
        [20, 20],
      ]),
    ).toBe("M0.0 0.0C3.3 3.3 6.7 6.7 10.0 10.0C13.3 13.3 16.7 16.7 20.0 20.0");
  });

  it("empty input gives empty path", () => {
    expect(linePath([])).toBe("");
    expect(linePath([null, null])).toBe("");
  });

  it("never emits NaN, including duplicate x", () => {
    const cases: (Pt | null)[][] = [
      [[0, 0]],
      [
        [5, 1],
        [5, 2],
        [5, 3],
      ],
      [
        [0, 3],
        [10, 3],
        [20, 3],
      ],
      [[0, 0], null, [3, 3], [4, 9], null],
    ];
    for (const c of cases) expect(linePath(c)).not.toContain("NaN");
  });

  it("asymmetric peak never overshoots the data range", () => {
    const d = linePath([
      [0, 0],
      [10, 100],
      [20, 90],
    ]);
    const ys = numbersIn(d).filter((_, i) => i % 2 === 1);
    expect(ys.length).toBeGreaterThan(0);
    for (const y of ys) {
      expect(y).toBeGreaterThanOrEqual(0);
      expect(y).toBeLessThanOrEqual(100);
    }
  });
});

describe("bandPath", () => {
  it("hi forward, line to lo end, lo backward, close", () => {
    expect(
      bandPath(
        [
          [0, 0],
          [10, 0],
        ],
        [
          [0, 10],
          [10, 10],
        ],
      ),
    ).toBe("M0.0 0.0C3.3 0.0 6.7 0.0 10.0 0.0L10.0 10.0C6.7 10.0 3.3 10.0 0.0 10.0Z");
  });

  it("single-point runs are not drawn", () => {
    expect(bandPath([[0, 0]], [[0, 10]])).toBe("");
    expect(bandPath([[0, 0], null, [20, 0]], [[0, 10], null, [20, 10]])).toBe("");
  });

  it("lo null with hi present splits the band at that index", () => {
    expect(
      bandPath(
        [
          [0, 0],
          [10, 0],
          [20, 0],
          [30, 0],
          [40, 0],
        ],
        [[0, 10], [10, 10], null, [30, 10], [40, 10]],
      ),
    ).toBe(
      "M0.0 0.0C3.3 0.0 6.7 0.0 10.0 0.0L10.0 10.0C6.7 10.0 3.3 10.0 0.0 10.0Z" +
        "M30.0 0.0C33.3 0.0 36.7 0.0 40.0 0.0L40.0 10.0C36.7 10.0 33.3 10.0 30.0 10.0Z",
    );
  });

  it("two runs give two closed sub-paths", () => {
    const d = bandPath(
      [[0, 0], [10, 0], null, [30, 5], [40, 5]],
      [[0, 10], [10, 10], null, [30, 15], [40, 15]],
    );
    expect(d).toBe(
      "M0.0 0.0C3.3 0.0 6.7 0.0 10.0 0.0L10.0 10.0C6.7 10.0 3.3 10.0 0.0 10.0Z" +
        "M30.0 5.0C33.3 5.0 36.7 5.0 40.0 5.0L40.0 15.0C36.7 15.0 33.3 15.0 30.0 15.0Z",
    );
    expect(d.match(/M/g)).toHaveLength(2);
    expect(d.match(/Z/g)).toHaveLength(2);
  });
});
