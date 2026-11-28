import { describe, expect, it } from "vitest";
import type { JenniferDomainSeries } from "../../../api/jennifer";
import {
  buildDomainView,
  cpuScale,
  METRIC_IDS,
  nearestIndex,
  nearestIndexWithin,
  scale,
  seriesMax,
  seriesMaxWithin,
  stageAt,
} from "../domainCalc";

const nulls = [null, null];
const emptyBand = { mean: nulls, lo: nulls, hi: nulls };

function domain(over: Partial<JenniferDomainSeries["metrics"]>): JenniferDomainSeries {
  return {
    connection_id: 1,
    domain_id: 7,
    name: "auth-api",
    t_ms: [2100, 7103],
    ok: [true, true],
    lag_seconds: null,
    pod_count: 2,
    metrics: {
      tps: { sum: nulls },
      concurrent_user: { sum: nulls },
      proc_cpu: emptyBand,
      heap_used: emptyBand,
      proc_memory: emptyBand,
      response_time: emptyBand,
      ...over,
    },
  };
}

describe("cpuScale / scale", () => {
  it("scales by node cores x 10 into milli units", () => {
    expect(cpuScale(8)).toEqual({ factor: 80, milli: true });
    expect(cpuScale(null)).toEqual({ factor: 1, milli: false });
  });

  it("scale keeps nulls", () => {
    const s = scale([0.127, null], 80);
    expect(s[0]).toBeCloseTo(10.16);
    expect(s[1]).toBeNull();
  });

  it("seriesMax", () => {
    expect(seriesMax([1, null, 5, 3])).toBe(5);
    expect(seriesMax([null, null])).toBeNull();
    expect(seriesMax([])).toBeNull();
  });

  it("seriesMaxWithin counts only samples with t in [lo, hi]", () => {
    expect(seriesMaxWithin([900, 5, 800], [-4000, 5000, 12000], 0, 10000)).toBe(5);
    expect(seriesMaxWithin([1, 2], [0, 10000], 0, 10000)).toBe(2);
    expect(seriesMaxWithin([900, 800], [-4000, 12000], 0, 10000)).toBeNull();
    expect(seriesMaxWithin([null, 3], [1000, 2000], 0, 10000)).toBe(3);
    expect(seriesMaxWithin([], [], 0, 10000)).toBeNull();
  });
});

describe("nearestIndex", () => {
  it("picks the closest slot, ties go to the earlier one", () => {
    expect(nearestIndex([2100, 7103, 12101], 9000)).toBe(1);
    expect(nearestIndex([2100, 7103, 12101], 4601.5)).toBe(0);
    expect(nearestIndex([], 5)).toBe(-1);
  });
});

describe("nearestIndexWithin", () => {
  it("ignores samples outside [lo, hi]", () => {
    expect(nearestIndexWithin([-4000, 5000, 12000], 0, 0, 10000)).toBe(1);
    expect(nearestIndexWithin([-4000, 5000, 12000], 11000, 0, 10000)).toBe(1);
    expect(nearestIndexWithin([-4000, 12000], 3000, 0, 10000)).toBe(-1);
    expect(nearestIndexWithin([], 5, 0, 10)).toBe(-1);
  });

  it("includes both ends and breaks ties toward the earlier sample", () => {
    expect(nearestIndexWithin([0, 10000], 0, 0, 10000)).toBe(0);
    expect(nearestIndexWithin([0, 10000], 10000, 0, 10000)).toBe(1);
    expect(nearestIndexWithin([0, 10], 5, 0, 10)).toBe(0);
  });
});

describe("stageAt", () => {
  it("counts boundaries reached, 1-based", () => {
    const b = [500, 65500, 130500];
    expect(stageAt(b, 499)).toBeNull();
    expect(stageAt(b, 500)).toBe(1);
    expect(stageAt(b, 65500)).toBe(2);
    expect(stageAt(b, 999999)).toBe(3);
    expect(stageAt([], 0)).toBeNull();
  });
});

describe("buildDomainView", () => {
  const d = domain({
    tps: { sum: [3, 5] },
    concurrent_user: { sum: [1, null] },
    proc_cpu: { mean: [0.25, 0.5], lo: [0.125, 0.25], hi: [0.5, 0.75] },
    heap_used: { mean: [1000, 1100], lo: [900, 1000], hi: [1100, 1200] },
  });

  it("rescales CPU with node cores", () => {
    const v = buildDomainView(d, 8, 10000);
    expect(v.metrics.tps).toEqual({ kind: "sum", line: [3, 5] });
    expect(v.metrics.cpu).toEqual({
      kind: "band",
      band: { mean: [20, 40], lo: [10, 20], hi: [40, 60] },
    });
    expect(v.metrics.rt.kind).toBe("band");
    if (v.metrics.rt.kind === "band") expect(v.metrics.rt.band.mean).toEqual(nulls);
    expect(v.peakTps).toBe(5);
    expect(v.peakCpu).toBe(60);
    expect(v.peakHeap).toBe(1200);
  });

  it("leaves CPU untouched without node cores", () => {
    const v = buildDomainView(d, null, 10000);
    if (v.metrics.cpu.kind !== "band") throw new Error("band expected");
    expect(v.metrics.cpu.band.hi).toEqual([0.5, 0.75]);
    expect(v.peakCpu).toBe(0.75);
  });

  it("peaks count only samples inside the drawn range", () => {
    const band = (v: (number | null)[]) => ({ mean: v, lo: v, hi: v });
    const out = {
      ...domain({
        tps: { sum: [900, 5, 800] },
        proc_cpu: band([0.9, 0.05, 0.8]),
        heap_used: band([900, 5, 800]),
      }),
      t_ms: [-4000, 5000, 12000],
    };
    const v = buildDomainView(out, null, 10000);
    expect(v.peakTps).toBe(5);
    expect(v.peakCpu).toBe(0.05);
    expect(v.peakHeap).toBe(5);
    // 그려진 범위 [0, 10000] 안에 표본이 하나도 없다
    const none = buildDomainView({ ...out, t_ms: [-4000, -1000, 12000] }, null, 10000);
    expect(none.peakTps).toBeNull();
    expect(none.peakCpu).toBeNull();
    expect(none.peakHeap).toBeNull();
  });

  it("peakMem ignores memory values outside the drawn range", () => {
    const band = (v: (number | null)[]) => ({ mean: v, lo: v, hi: v });
    const out = {
      ...domain({ proc_memory: band([1000, 1441, 9999]) }),
      t_ms: [0, 5000, 12000],
    };
    expect(buildDomainView(out, null, 10000).peakMem).toBe(1441);
    const none = buildDomainView({ ...out, t_ms: [-4000, -1000, 12000] }, null, 10000);
    expect(none.peakMem).toBeNull();
  });

  it("all-null domain has null peaks", () => {
    const v = buildDomainView(domain({}), 8, 10000);
    expect(v.peakTps).toBeNull();
    expect(v.peakCpu).toBeNull();
    expect(v.peakHeap).toBeNull();
    expect(METRIC_IDS).toEqual(["tps", "cpu", "heap", "mem", "rt", "users"]);
    for (const id of METRIC_IDS) expect(v.metrics[id]).toBeDefined();
  });
});
