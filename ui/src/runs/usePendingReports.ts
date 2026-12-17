import { useEffect, useState } from "react";
import type { UseQueryResult } from "@tanstack/react-query";
import type { Report, Run, WorkerRef } from "../api/schemas";
import { hasPendingReports, nextRefetch } from "./pendingReports";
import { TERMINAL_STATUSES } from "./runStatus";

const NONE: WorkerRef[] = [];
const RUN_REFETCH_DELAY_MS = 1000;

/**
 * 중단·실패한 run의 마지막 보고가 다 오면 리포트를 다시 읽고, 그동안 보일 안내의 상태를 돌려준다.
 * `workers`는 run이 알려 준 목록이고, 비워진 뒤에는 같은 run에서 마지막으로 받은 목록이다.
 */
export function usePendingReports(
  id: string | undefined,
  run: UseQueryResult<Pick<Run, "status" | "reports_pending">>,
  report: UseQueryResult<Report>,
): { visible: boolean; failed: boolean; workers: WorkerRef[] } {
  const terminal = run.data !== undefined && TERMINAL_STATUSES.includes(run.data.status);
  const runPending = terminal && hasPendingReports(run.data);
  const reportPending = report.data?.reports_pending === true;
  const failed = run.isError || report.isError;
  const runReadAt = run.dataUpdatedAt;
  const reportReadAt = report.dataUpdatedAt;
  const next = nextRefetch({
    terminal,
    runPending,
    reportPending,
    fetching: run.isFetching || report.isFetching,
    failed,
    runReadAt,
    reportReadAt,
  });

  const refetchRun = run.refetch;
  const refetchReport = report.refetch;
  useEffect(() => {
    // cancelRefetch: false — 이미 나간 요청이 있으면 취소하고 또 부르지 않고 그것을 쓴다.
    if (next === "report") void refetchReport({ cancelRefetch: false });
    if (next !== "run") return;
    const timer = setTimeout(() => void refetchRun({ cancelRefetch: false }), RUN_REFETCH_DELAY_MS);
    return () => clearTimeout(timer);
  }, [id, next, runReadAt, reportReadAt, refetchRun, refetchReport]);

  const list = runPending ? (run.data?.reports_pending ?? NONE) : NONE;
  const [last, setLast] = useState<{ id: string | undefined; workers: WorkerRef[] } | null>(null);
  if (list.length > 0 && (last === null || last.id !== id || last.workers !== list))
    setLast({ id, workers: list });
  const workers = list.length > 0 ? list : last !== null && last.id === id ? last.workers : NONE;

  const unreadable = report.isError && !report.data;
  // run을 다시 읽지 못해 남은 보고 목록이 옛 값이어도, 이 run의 리포트에 표시가 없으면 다 찬 것이다.
  // 기준·표본을 바꾸는 동안 남는 앞 리포트도 같은 run의 것이라 함께 본다.
  const complete = run.isError && report.data !== undefined && !reportPending;
  return {
    visible: terminal && (runPending || reportPending) && !unreadable && !complete,
    failed,
    workers,
  };
}
