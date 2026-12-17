import { useState } from "react";
import type { LiveEdge, WorkerRef } from "../api/schemas";

const NONE: WorkerRef[] = [];

/**
 * 늦은 부하기 목록이 한 번 비어도(`caught_up`이 아직 거짓) 안내가 깜박이지 않게 같은 run에서
 * 마지막으로 받은 목록을 돌려준다. 따라잡았거나(`caught_up`) 실행이 끝났거나 run이 바뀌면 지운다.
 */
export function useStickyLate(
  runId: string,
  running: boolean,
  edge: LiveEdge | undefined,
): WorkerRef[] {
  const [mem, setMem] = useState<{ runId: string; late: WorkerRef[] } | null>(null);

  if (!running || edge === undefined) {
    if (mem !== null) setMem(null);
    return NONE;
  }
  if (edge.late_workers.length > 0) {
    if (mem === null || mem.runId !== runId || mem.late !== edge.late_workers)
      setMem({ runId, late: edge.late_workers });
    return edge.late_workers;
  }
  if (edge.caught_up) {
    if (mem !== null) setMem(null);
    return NONE;
  }
  if (mem !== null && mem.runId !== runId) {
    setMem(null);
    return NONE;
  }
  return mem?.late ?? NONE;
}
