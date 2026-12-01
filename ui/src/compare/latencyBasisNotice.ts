import { reportLatencyBasis, type LatencyBasis } from "../api/latencyBasis";
import type { Report } from "../api/schemas";
import { ko } from "../i18n/ko";

export interface LatencyBasisNoticeRun {
  id: string;
  basis: LatencyBasis;
  baseline: boolean;
}

/** 비교하는 run의 응답 시간 기준이 서로 다를 때만 안내를 만든다(집계 기준 `basisNotice`와 별개). */
export function latencyBasisNotice(
  reports: Array<Pick<Report, "run" | "latency_basis">>,
  baselineId: string,
): { text: string; runs: LatencyBasisNoticeRun[] } | null {
  if (reports.length === 0) return null;
  const bases = reports.map(reportLatencyBasis);
  if (bases.every((b) => b === bases[0])) return null;

  const baseIdx = Math.max(
    0,
    reports.findIndex((r) => r.run.id === baselineId),
  );
  const runs = reports.map((r, i) => ({
    id: r.run.id,
    basis: bases[i],
    baseline: i === baseIdx,
  }));
  const t = ko.compare;
  const name = ko.latencyBasis.name;
  let text: string = t.latencyBasisMany;
  if (reports.length === 2) {
    text = t.latencyBasisPair(name[bases[baseIdx]], name[bases[1 - baseIdx]]);
  }
  return { text, runs };
}
