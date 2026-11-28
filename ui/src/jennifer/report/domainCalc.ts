import type { BandSeries, JenniferDomainSeries, Series } from "../../api/jennifer";

// 합계·평균·최소·최대·가중 평균은 컨트롤러가 계산해 보낸다(R38–R40) — 화면은 다시 계산하지 않는다.
export type { Series } from "../../api/jennifer";
export type Band = BandSeries;

export function cpuScale(nodeCores: number | null): { factor: number; milli: boolean } {
  return nodeCores === null ? { factor: 1, milli: false } : { factor: nodeCores * 10, milli: true };
}

export function scale(s: Series, factor: number): Series {
  return s.map((v) => (v === null ? null : v * factor));
}

export function seriesMax(s: Series): number | null {
  let best: number | null = null;
  for (const v of s) if (v !== null && (best === null || v > best)) best = v;
  return best;
}

export function nearestIndex(tMs: number[], t: number): number {
  let best = -1;
  let bestDist = Infinity;
  for (let i = 0; i < tMs.length; i++) {
    const dist = Math.abs(tMs[i] - t);
    if (dist < bestDist) {
      best = i;
      bestDist = dist;
    }
  }
  return best;
}

/** `[lo, hi]` 안에 든 표본만 대상으로 가장 가까운 자리. 안에 든 표본이 없으면 -1. */
export function nearestIndexWithin(tMs: number[], t: number, lo: number, hi: number): number {
  let best = -1;
  let bestDist = Infinity;
  for (let i = 0; i < tMs.length; i++) {
    if (tMs[i] < lo || tMs[i] > hi) continue;
    const dist = Math.abs(tMs[i] - t);
    if (dist < bestDist) {
      best = i;
      bestDist = dist;
    }
  }
  return best;
}

export function stageAt(boundsMs: number[], t: number): number | null {
  let n = 0;
  for (const b of boundsMs) if (b <= t) n++;
  return n === 0 ? null : n;
}

export type MetricId = "tps" | "cpu" | "heap" | "mem" | "rt" | "users";
export const METRIC_IDS: MetricId[] = ["tps", "cpu", "heap", "mem", "rt", "users"];

export type DomainView = {
  metrics: Record<MetricId, { kind: "sum"; line: Series } | { kind: "band"; band: Band }>;
  peakTps: number | null;
  peakCpu: number | null;
  peakHeap: number | null;
};

function scaleBand(b: BandSeries, factor: number): Band {
  return { mean: scale(b.mean, factor), lo: scale(b.lo, factor), hi: scale(b.hi, factor) };
}

export function buildDomainView(d: JenniferDomainSeries, nodeCores: number | null): DomainView {
  const { factor } = cpuScale(nodeCores);
  const m = d.metrics;
  const cpu = scaleBand(m.proc_cpu, factor);
  return {
    metrics: {
      tps: { kind: "sum", line: m.tps.sum },
      cpu: { kind: "band", band: cpu },
      heap: { kind: "band", band: m.heap_used },
      mem: { kind: "band", band: m.proc_memory },
      rt: { kind: "band", band: m.response_time },
      users: { kind: "sum", line: m.concurrent_user.sum },
    },
    peakTps: seriesMax(m.tps.sum),
    peakCpu: seriesMax(cpu.hi),
    peakHeap: seriesMax(m.heap_used.hi),
  };
}
