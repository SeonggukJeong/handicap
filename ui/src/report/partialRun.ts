import type { Report } from "../api/schemas";

/** 실패·중단된 run — 부하기가 보고한 합계(새 연결 수 등)가 받은 보고까지만이다. */
export function isPartialRun(status: Report["run"]["status"]): boolean {
  return status === "failed" || status === "aborted";
}
