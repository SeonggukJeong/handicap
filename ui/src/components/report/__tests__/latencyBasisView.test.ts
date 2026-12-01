import { describe, expect, it } from "vitest";
import type { BasisStats, LatencyBasisBlock } from "../../../api/schemas";
import { ko } from "../../../i18n/ko";
import { CAP_US } from "../format";
import { barPct, basisRows, basisValueText, scaleMax } from "../latencyBasisView";

function stats(p50: number, p95 = p50 * 2): BasisStats {
  return {
    min_us: 1,
    mean_us: p50,
    max_us: p95,
    stdev_us: 0,
    p50_us: p50,
    p90_us: p95,
    p95_us: p95,
    p99_us: p95,
    capped: false,
    count: 3,
  };
}

const block: LatencyBasisBlock = {
  selected: "body",
  steps: [
    { step_id: "a", header: stats(100), body: stats(300) },
    { step_id: "b", header: null, body: stats(500, 900) },
    { step_id: "c", header: stats(10), body: null },
  ],
};

describe("basisRows", () => {
  it("reportSteps 순서를 따르고 거기 없는 step_id는 서버 순서대로 뒤에 둔다", () => {
    const rows = basisRows(block, [{ step_id: "b" }, { step_id: "a" }], "p50");
    expect(rows.map((r) => r.stepId)).toEqual(["b", "a", "c"]);
  });

  it("고른 백분위의 값을 고른다", () => {
    expect(basisRows(block, [], "p50")[1]).toEqual({ stepId: "b", header: null, body: 500 });
    expect(basisRows(block, [], "p95")[1]).toEqual({ stepId: "b", header: null, body: 900 });
  });

  it("한쪽이 null이면 그 쪽만 null", () => {
    const rows = basisRows(block, [], "p50");
    expect(rows[2]).toEqual({ stepId: "c", header: 10, body: null });
  });

  it("steps가 없으면 빈 배열", () => {
    expect(basisRows({ selected: "header" }, [], "p50")).toEqual([]);
  });
});

describe("scaleMax / barPct", () => {
  it("60초를 넘는 값은 CAP_US로 잘라 최댓값을 구한다", () => {
    const rows = [{ stepId: "a", header: CAP_US * 3, body: 5 }];
    expect(scaleMax(rows)).toBe(CAP_US);
  });

  it("값이 없으면 0", () => {
    expect(scaleMax([{ stepId: "a", header: null, body: null }])).toBe(0);
    expect(scaleMax([])).toBe(0);
  });

  it("barPct", () => {
    expect(barPct(500, 1000)).toBe(50);
    expect(barPct(5, 0)).toBe(0);
    expect(barPct(null, 1000)).toBe(0);
    expect(barPct(CAP_US * 2, CAP_US)).toBe(100);
  });
});

describe("basisValueText", () => {
  it("스텝 표 칸과 같은 수", () => {
    expect(basisValueText(850)).toBe("850 µs");
    expect(basisValueText(12_000)).toBe("12 ms");
    expect(basisValueText(1_240_900)).toBe("1240 ms");
    expect(basisValueText(60_000_000)).toBe(`${ko.report.stats.capped} ms`);
  });
});
