import type { Run } from "../api/schemas";

/** 끝난 run에서 아직 마지막 보고를 보내지 않은 부하기가 있는가. */
export function hasPendingReports(run: Pick<Run, "reports_pending"> | undefined): boolean {
  return (run?.reports_pending?.length ?? 0) > 0;
}

/**
 * 덜 찬 리포트를 들고 있는데 run에는 남은 보고가 없을 때 무엇을 다시 읽을지 정한다.
 * run을 리포트보다 나중에 읽었으면 다 온 것을 확인한 뒤이므로 리포트를, 아니면 run을 먼저 읽는다.
 * 실패한 읽기는 되풀이하지 않는다.
 */
export function nextRefetch(s: {
  terminal: boolean;
  runPending: boolean;
  reportPending: boolean;
  fetching: boolean;
  failed: boolean;
  runReadAt: number;
  reportReadAt: number;
}): "report" | "run" | null {
  if (!s.terminal || s.runPending || !s.reportPending || s.fetching || s.failed) return null;
  return s.runReadAt > s.reportReadAt ? "report" : "run";
}
