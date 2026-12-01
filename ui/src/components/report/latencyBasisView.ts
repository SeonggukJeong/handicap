import type { LatencyBasisBlock } from "../../api/schemas";
import { CAP_US, latencyShown, latencyUnitText } from "./format";

export type Pct = "p50" | "p95" | "p99";

/** 두 값은 µs, 고른 백분위의 값. 표본이 없는 쪽은 null. */
export type BasisRow = { stepId: string; header: number | null; body: number | null };

export function basisRows(
  block: LatencyBasisBlock,
  reportSteps: { step_id: string }[],
  pct: Pct,
): BasisRow[] {
  const key = `${pct}_us` as const;
  const steps = block.steps ?? [];
  const byId = new Map(steps.map((s) => [s.step_id, s] as const));
  const order = reportSteps.map((s) => s.step_id).filter((id) => byId.has(id));
  const seen = new Set(order);
  for (const s of steps) if (!seen.has(s.step_id)) order.push(s.step_id);
  return order.map((id) => {
    const s = byId.get(id)!;
    return { stepId: id, header: s.header?.[key] ?? null, body: s.body?.[key] ?? null };
  });
}

export function scaleMax(rows: BasisRow[]): number {
  let max = 0;
  for (const r of rows) {
    for (const v of [r.header, r.body]) if (v !== null) max = Math.max(max, Math.min(v, CAP_US));
  }
  return max;
}

export function barPct(us: number | null, max: number): number {
  if (us === null || max === 0) return 0;
  return (Math.min(us, CAP_US) / max) * 100;
}

export function basisValueText(us: number): string {
  return latencyUnitText(latencyShown(Math.floor(us / 1000), us));
}
