// 실행 중 응답(`worker_health_live`) → 실행 화면 띠가 보일 것(순수). 판정은 서버 값만 쓴다.
import type { WorkerHealthLive } from "../../api/schemas";
import { ko } from "../../i18n/ko";
import { STALL_US, bytesText, cpuPctText, delayText, workerLabel } from "./format";

export type Cause = "memory" | "load" | "other_programs" | "unknown";
export type ValueCell = { text: string; hot: boolean; extra?: string };
export type Values = {
  delay: ValueCell;
  procCpu: ValueCell;
  sysCpu: ValueCell;
  mem: ValueCell;
  swap: ValueCell;
};
export type WorkerRow = {
  workerId: string;
  label: string;
  hostname: string | null;
  state: "old" | "pending" | "normal" | "overloaded" | "silent" | "finished";
  cause: Cause | null;
  values: Values | null;
  overloadedSeconds: number;
};
export type StripView =
  | { kind: "single-normal"; values: Values }
  | { kind: "single-overloaded"; cause: Cause; values: Values; overloadedSeconds: number }
  | {
      kind: "message";
      tone: "plain" | "warn";
      text: "pending" | "oldOnly" | "finishedOnly" | "silent";
    }
  | {
      kind: "multi";
      total: number;
      overloaded: number;
      silent: number;
      normal: number;
      head:
        | "overloaded"
        | "silent"
        | "allPending"
        | "allOld"
        | "allFinished"
        | "allNormal"
        | "mixed";
      headCause: Cause | "mixed" | null;
      rows: WorkerRow[];
      tableOpenByDefault: boolean;
      tableSummary: string;
    };

type LiveWorker = WorkerHealthLive["workers"][number];

const DASH: ValueCell = { text: "—", hot: false };

function dashValues(): Values {
  return { delay: DASH, procCpu: DASH, sysCpu: DASH, mem: DASH, swap: DASH };
}

function cell(text: string, hot: boolean, extra: string | undefined): ValueCell {
  return extra === undefined ? { text, hot } : { text, hot, extra };
}

function valuesOf(w: LiveWorker, cause: Cause | null): Values {
  const l = w.latest;
  if (l === null) return dashValues();
  const memExtra = [
    w.total_mem_bytes !== null ? `/ ${bytesText(w.total_mem_bytes)}` : null,
    cause === "memory" && l.proc_mem_bytes !== null
      ? ko.workerHealth.procMem(bytesText(l.proc_mem_bytes))
      : null,
  ].filter((p): p is string => p !== null);
  const swapExtra =
    cause === "memory" && w.swap_growth_bytes !== null
      ? ko.workerHealth.swapGrew(bytesText(w.swap_growth_bytes))
      : undefined;
  return {
    delay: cell(delayText(l.delay_max_us), l.delay_max_us >= STALL_US, undefined),
    procCpu: cell(
      cpuPctText(l.proc_cpu_permille),
      cause === "load" && l.proc_cpu_permille !== null,
      undefined,
    ),
    sysCpu: cell(
      cpuPctText(l.sys_cpu_permille),
      cause === "other_programs" && l.sys_cpu_permille !== null,
      undefined,
    ),
    mem: cell(bytesText(l.used_mem_bytes), false, memExtra.length ? memExtra.join(" ") : undefined),
    swap: cell(
      bytesText(l.swap_used_bytes),
      cause === "memory" && l.swap_used_bytes !== null,
      swapExtra,
    ),
  };
}

export function workerRows(live: WorkerHealthLive): WorkerRow[] {
  return live.workers.map((w, i) => {
    const cause: Cause | null = w.state === "overloaded" ? (w.cause ?? "unknown") : null;
    const hasValues = w.state === "normal" || w.state === "overloaded";
    return {
      workerId: w.worker_id,
      label: workerLabel(i, w.hostname),
      hostname: w.hostname,
      state: w.state,
      cause,
      values: hasValues ? valuesOf(w, cause) : null,
      overloadedSeconds: w.overloaded_seconds,
    };
  });
}

export function liveStripView(live: WorkerHealthLive): StripView | null {
  const rows = workerRows(live);
  if (rows.length === 0) return null;

  if (rows.length === 1) {
    const r = rows[0];
    if (r.state === "normal" && r.values) return { kind: "single-normal", values: r.values };
    if (r.state === "overloaded" && r.values && r.cause) {
      return {
        kind: "single-overloaded",
        cause: r.cause,
        values: r.values,
        overloadedSeconds: r.overloadedSeconds,
      };
    }
    if (r.state === "silent") return { kind: "message", tone: "warn", text: "silent" };
    if (r.state === "old") return { kind: "message", tone: "plain", text: "oldOnly" };
    if (r.state === "finished") return { kind: "message", tone: "plain", text: "finishedOnly" };
    return { kind: "message", tone: "plain", text: "pending" };
  }

  const total = rows.length;
  const count = (s: WorkerRow["state"]) => rows.filter((r) => r.state === s).length;
  const overloaded = count("overloaded");
  const silent = count("silent");
  const normal = count("normal");

  let head:
    | "overloaded"
    | "silent"
    | "allPending"
    | "allOld"
    | "allFinished"
    | "allNormal"
    | "mixed";
  if (overloaded > 0) head = "overloaded";
  else if (silent > 0) head = "silent";
  else if (count("pending") === total) head = "allPending";
  else if (count("old") === total) head = "allOld";
  else if (count("finished") === total) head = "allFinished";
  else if (normal === total) head = "allNormal";
  else head = "mixed";

  let headCause: Cause | "mixed" | null = null;
  if (overloaded > 0) {
    const causes = new Set(rows.filter((r) => r.state === "overloaded").map((r) => r.cause));
    headCause = causes.size === 1 ? ([...causes][0] as Cause) : "mixed";
  }

  let tableSummary: string;
  if (overloaded > 0 && silent > 0) {
    tableSummary = ko.workerHealth.tableBoth(total, overloaded, silent);
  } else if (overloaded > 0) {
    tableSummary = ko.workerHealth.tableOverloaded(total, overloaded);
  } else if (silent > 0) {
    tableSummary = ko.workerHealth.tableSilent(total, silent);
  } else if (head === "allNormal") {
    tableSummary = ko.workerHealth.tableAllNormal(total);
  } else {
    tableSummary = ko.workerHealth.tableCount(total);
  }

  return {
    kind: "multi",
    total,
    overloaded,
    silent,
    normal,
    head,
    headCause,
    rows,
    tableOpenByDefault: overloaded > 0 || silent > 0,
    tableSummary,
  };
}
