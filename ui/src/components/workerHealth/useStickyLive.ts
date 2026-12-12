import { useState } from "react";
import type { WorkerHealthLive } from "../../api/schemas";

/**
 * 실행 중 응답에서 `worker_health_live` 키가 한 번 빠져도 띠가 깜박이지 않게
 * 같은 run에서 마지막으로 받은 값을 돌려준다. run이 바뀌거나 실행이 끝나면 지운다.
 */
export function useStickyLive(
  runId: string,
  running: boolean,
  live: WorkerHealthLive | undefined,
): WorkerHealthLive | undefined {
  const [mem, setMem] = useState<{ runId: string; live: WorkerHealthLive } | null>(null);

  if (!running) {
    if (mem !== null) setMem(null);
    return undefined;
  }
  if (live !== undefined) {
    if (mem === null || mem.runId !== runId || mem.live !== live) setMem({ runId, live });
    return live;
  }
  if (mem !== null && mem.runId !== runId) {
    setMem(null);
    return undefined;
  }
  return mem?.live;
}
