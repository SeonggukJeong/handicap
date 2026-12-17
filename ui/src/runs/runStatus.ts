import type { RunStatus } from "../api/schemas";

/** 더 바뀌지 않는 run 상태. */
export const TERMINAL_STATUSES: ReadonlyArray<RunStatus> = ["completed", "failed", "aborted"];
