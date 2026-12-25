import { profileDurationSeconds } from "../api/runPrefill";
import type { Run } from "../api/schemas";
import { TERMINAL_STATUSES } from "./runStatus";

// profile은 길이 계산이 읽는 칸만 받는다(`useRun`이 주는 profile 타입도 들어오게).
type TimedRun = Pick<Run, "status" | "started_at" | "ended_at"> & {
  profile: Parameters<typeof profileDurationSeconds>[0];
};

/** planned = 「설정 N s」로 덧붙일 계획 시간. 덧붙이지 않으면 null. */
export function runDuration(run: TimedRun): { seconds: number; planned: number | null } {
  const planned = profileDurationSeconds(run.profile);
  const asPlanned = { seconds: planned, planned: null };
  if (!TERMINAL_STATUSES.includes(run.status)) return asPlanned;
  let ms = 0;
  if (run.started_at != null) {
    if (run.ended_at == null) return asPlanned;
    ms = Math.max(0, run.ended_at - run.started_at);
  }
  return {
    seconds: Math.floor(ms / 1000),
    planned: planned * 1000 - ms >= 1000 ? planned : null,
  };
}

/** 머리 카드의 평균 RPS 글(소수 1자리). */
export function runAvgRpsText(run: TimedRun, requests: number, nowMs: number): string {
  let ms = 0;
  if (run.started_at != null) {
    const end = TERMINAL_STATUSES.includes(run.status) ? run.ended_at : nowMs;
    ms = end == null ? profileDurationSeconds(run.profile) * 1000 : end - run.started_at;
  }
  // 곱한 뒤 나눈다: 서버의 평균 RPS와 같은 계산 순서.
  return (ms > 0 ? (requests * 1000) / ms : 0).toFixed(1);
}
