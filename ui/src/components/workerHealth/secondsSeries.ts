// 초별 줄 → 그림 점·과부하 띠·가로축 눈금(순수). 판정은 서버의 cause 값만 쓴다.
import type { WorkerSeconds } from "../../api/schemas";

export type SwapUnit = "GB" | "MB";
export type SecondPoint = {
  x: number;
  delayMs: number;
  procPct: number | null;
  sysPct: number | null;
  swap: number | null;
};
export type Band = { x1: number; x2: number };

const GIB = 1_073_741_824;
const MIB = 1_048_576;
export const MAX_BANDS = 600;

const TICK_STEPS = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200];

export function swapUnitOf(w: WorkerSeconds): SwapUnit {
  let max = 0;
  for (const v of w.swap_used_bytes) if (v !== null && v > max) max = v;
  return max >= GIB ? "GB" : "MB";
}

export function secondsPoints(w: WorkerSeconds, unit: SwapUnit): SecondPoint[] {
  const div = unit === "GB" ? GIB : MIB;
  return w.t.map((x, i) => {
    const proc = w.proc_cpu_permille[i];
    const sys = w.sys_cpu_permille[i];
    const swap = w.swap_used_bytes[i];
    return {
      x,
      delayMs: w.delay_max_us[i] / 1000,
      procPct: proc === null ? null : proc / 10,
      sysPct: sys === null ? null : sys / 10,
      swap: swap === null ? null : swap / div,
    };
  });
}

export function secondTicks(first: number, last: number): number[] {
  const span = last - first;
  const step = TICK_STEPS.find((s) => span / s <= 6) ?? 3600 * Math.ceil(span / 6 / 3600);
  const ticks: number[] = [];
  for (let v = Math.ceil(first / step) * step; v <= last; v += step) ticks.push(v);
  return ticks;
}

type Run = { first: number; last: number };

export function overloadedBands(w: WorkerSeconds, maxBands: number = MAX_BANDS): Band[] {
  const runs: Run[] = [];
  let cur: Run | null = null;
  for (let i = 0; i < w.t.length; i++) {
    if (w.cause[i] === null) {
      cur = null;
      continue;
    }
    const s = w.t[i];
    if (cur !== null && s === cur.last + 1 && w.t[i - 1] === cur.last) {
      cur.last = s;
    } else {
      cur = { first: s, last: s };
      runs.push(cur);
    }
  }
  if (runs.length === 0) return [];
  const step = Math.ceil((w.t[w.t.length - 1] - w.t[0] + 1) / maxBands);
  const merged: Run[] = [];
  for (const r of runs) {
    const prev = merged[merged.length - 1];
    if (step >= 2 && prev !== undefined && r.first - prev.last - 1 < step) {
      prev.last = r.last;
    } else {
      merged.push({ ...r });
    }
  }
  const lo = w.t[0] - 0.5;
  const hi = w.t[w.t.length - 1] + 0.5;
  const out: Band[] = [];
  for (const r of merged) {
    let x1 = r.first - 0.5;
    let x2 = r.last + 0.5;
    if (x2 - x1 < step) {
      const mid = (x1 + x2) / 2;
      x1 = mid - step / 2;
      x2 = mid + step / 2;
    }
    if (x1 < lo) {
      x2 += lo - x1;
      x1 = lo;
    }
    if (x2 > hi) {
      x1 -= x2 - hi;
      x2 = hi;
    }
    const prev = out[out.length - 1];
    if (prev !== undefined && x1 < prev.x2) {
      prev.x2 = Math.max(prev.x2, x2);
    } else {
      out.push({ x1, x2 });
    }
  }
  return out;
}
