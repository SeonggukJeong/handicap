import type { ReportStep } from "../api/schemas";
import { errorKindLabel } from "./errorKindLabel";

export type FailureKindPart = { kind: string; label: string; count: number };

/** 스텝의 실패 종류 — 키 없음(옛 run·옛 부하기)은 null, 있으면 0건 뺀 목록(건수 내림차순·같으면 낱말 오름차순). */
export function stepFailureKinds(
  step: Pick<ReportStep, "failure_kinds">,
): FailureKindPart[] | null {
  const fk = step.failure_kinds;
  if (fk === undefined) return null;
  return Object.entries(fk)
    .filter(([, count]) => count > 0)
    .map(([kind, count]) => ({ kind, label: errorKindLabel(kind), count }))
    .sort((a, b) => b.count - a.count || (a.kind < b.kind ? -1 : a.kind > b.kind ? 1 : 0));
}

/** 오류가 있는데 종류 기록이 없는 스텝이 하나라도 있는가. */
export function kindsUnrecorded(
  steps: ReadonlyArray<Pick<ReportStep, "failure_kinds" | "error_count">>,
): boolean {
  return steps.some((s) => s.error_count > 0 && s.failure_kinds === undefined);
}
