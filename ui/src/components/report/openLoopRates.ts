import type { Insight, ReportBasis, ReportRequestMix } from "../../api/schemas";
import { errorRateText } from "./stair/stairFormat";

export type OpenLoopRates = {
  /** 목표 도착률(반복/초) — 곡선이면 최고 단계(피크) */
  target: number;
  /** stages 기반(피크 표기)이면 true */
  curve: boolean;
  /** 달성 도착률 — 고정 rate만. 곡선이거나 산출 불가면 null */
  achieved: number | null;
  /** 곡선일 때만 「보낸 비율」 글, 아니면 null */
  sent: string | null;
};

type LooseProfile = {
  target_rps?: number | null;
  stages?: { target: number }[] | null;
  steady?: { target?: number } | null;
} | null;

/** 곡선 run의 「보낸 비율」. 못 보낸 것이 없으면 completed이고 요청이 1건 이상일 때만 100%(합계는 마지막
 *  보고에만 실려, 부하기가 죽은 run은 0이 「다 보냄」을 뜻하지 않는다). 못 보낸 것이 있으면 서버의
 *  sent_ratio를 내려 적고 99.9%를 넘기지 않는다. */
function sentText(
  dropped: number,
  insights: Insight[],
  run: { status: string; requests: number },
): string {
  if (dropped === 0) return run.status === "completed" && run.requests > 0 ? "100%" : "—";
  const ratio = insights.find((i) => i.kind === "load_gen_saturated")?.sent_ratio;
  return ratio == null ? "—" : errorRateText(Math.min(ratio, 0.999));
}

/** run.profile(ReportRunSchema가 z.unknown())에서 open-loop 목표와 달성 도착률(고정)·보낸 비율(곡선) 도출.
 *  target 도출은 controller report.rs의 target_eff(target_rps.or_else(stages peak))와 동일 수식
 *  (peakStageTarget과 같은 max — 단 여기 profile.stages는 서버 직렬화 숫자라 draft 파싱 불요).
 *  achieved(고정 rate만) 우선순위: ① load_gen_saturated 인사이트의 achieved_per_sec(서버 실측)
 *  ② max(0, target − dropped/duration) — 서버 R2 achieved_arrival_rate와 동형
 *    (scheduled=target×duration이므로 (scheduled−dropped)/duration과 등가)
 *  곡선은 달성 도착률을 내지 않는다(목표가 시간마다 달라 피크와 견줄 값이 없다) — sentText.
 *  요청별 목표 run(mix)은 profile에 도착률이 없어 시점별 시작 횟수 합의 최댓값이 target(피크 표기).
 *  도착률 고정 + 상승 run(steady.target 있음)은 유지 구간 기준(basis.selected "steady")일 때만 고정 취급 —
 *  그 외엔 곡선 가지. 유지 구간 기준에서 dropped가 run 전체 값이면(전체 구간에 상승이 섞여 식이 안 맞는다) 인사이트 값만.
 *  closed-loop(둘 다 없음) → null → 소비처(Summary)가 카드 3종 통째 생략(기존 거동). */
export function openLoopRates(
  profile: unknown,
  dropped: number,
  durationSeconds: number,
  insights: Insight[],
  run: { status: string; requests: number },
  basis?: ReportBasis,
  mix?: ReportRequestMix,
): OpenLoopRates | null {
  const p = profile as LooseProfile;
  const stages = p?.stages ?? [];
  let target: number | null = null;
  let curve = false;
  if (mix) {
    const peak = Math.max(0, ...mix.points.map((pt) => pt.starts.reduce((a, b) => a + b, 0)));
    // 서버 starts_ceil과 같은 식 — 합의 부동소수 오차를 올림하지 않는다.
    target = Math.max(1, Math.ceil(peak * (1 - 1e-9)));
    curve = true;
  } else if (p?.target_rps != null) {
    target = p.target_rps;
  } else if (p?.steady?.target != null && basis?.selected === "steady") {
    target = p.steady.target;
  } else if (stages.length > 0) {
    target = Math.max(...stages.map((s) => s.target));
    curve = true;
  }
  if (target == null) return null;
  if (curve) return { target, curve, achieved: null, sent: sentText(dropped, insights, run) };
  const fromInsight = insights.find(
    (i) => i.kind === "load_gen_saturated" && i.achieved_per_sec != null,
  )?.achieved_per_sec;
  let achieved: number | null = fromInsight ?? null;
  const rampRunWholeDropped =
    p?.target_rps == null && basis?.selected === "steady" && basis.dropped_whole_run;
  if (achieved == null && !rampRunWholeDropped && durationSeconds > 0) {
    achieved = Math.max(0, target - dropped / durationSeconds);
  }
  return { target, curve, achieved, sent: null };
}
