import type { Report } from "./schemas";

export type LatencyBasis = "header" | "body";

export const LATENCY_BASIS_SETTING_KEY = "default_latency_basis";

/** 서버 설정 등록부의 `default_latency_basis` 기본값(1)과 같은 값. */
export const FALLBACK_LATENCY_BASIS: LatencyBasis = "body";

export function basisFromSettingValue(v: number | undefined): LatencyBasis {
  if (v === 0) return "header";
  if (v === 1) return "body";
  return FALLBACK_LATENCY_BASIS;
}

export function settingValueOf(b: LatencyBasis): 0 | 1 {
  return b === "header" ? 0 : 1;
}

/** 저장된 설정에 기준이 없으면 옛 run이므로 「헤더까지」. */
export function profileBasis(p: { latency_basis?: LatencyBasis }): LatencyBasis {
  return p.latency_basis ?? "header";
}

export function withExplicitBasis<T extends { latency_basis?: LatencyBasis }>(
  p: T,
): T & { latency_basis: LatencyBasis } {
  return { ...p, latency_basis: profileBasis(p) };
}

/** 응답 시간 기준(`report.basis`의 유지/전체 구간 「집계 기준」과 다르다). 블록이 없는 옛 리포트는 「헤더까지」. */
export function reportLatencyBasis(r: Pick<Report, "latency_basis">): LatencyBasis {
  return r.latency_basis?.selected ?? "header";
}
