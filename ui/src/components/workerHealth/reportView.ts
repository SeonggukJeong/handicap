// 리포트 `worker_health` → 「부하기 상태」 절이 보일 것(순수). 판정은 서버 값만 쓴다.
import type { ReportBasis, WorkerHealthReport } from "../../api/schemas";
import { ko } from "../../i18n/ko";
import {
  bytesText,
  cpuPctText,
  delayText,
  durationText,
  intervalText,
  pctText,
  workerLabel,
} from "./format";
import type { Cause } from "./liveView";

const t = ko.workerHealth;

export const INTERVAL_ROWS_SHOWN = 10;

export type IntervalRow = {
  key: string;
  workerLabel: string;
  workerId: string;
  interval: string;
  length: string;
  cause: Cause;
  delayMax: string;
  procCpuMax: string;
  sysCpuMax: string;
  swapGrowth: string;
};
export type ChartWorker = { workerId: string; label: string; overloadedSeconds: number };
type Partial_ = { total: number; unmeasured: number } | null;
export type SectionView =
  | { kind: "none"; reason: "oldRun" | "oldWorker" | "notStarted" }
  | { kind: "noSeconds"; reason: "noWindow" | "inWindow" }
  | { kind: "ok"; maxParts: string[]; partial: Partial_; chartWorkers: ChartWorker[] }
  | {
      kind: "overloaded";
      head: string;
      inWindow: string | null;
      originNote: string | null;
      partial: Partial_;
      multi: boolean;
      rows: IntervalRow[];
      chartWorkers: ChartWorker[];
    };

function maxOf(values: (number | null)[]): number | null {
  const present = values.filter((v): v is number => v !== null);
  return present.length === 0 ? null : Math.max(...present);
}

export function sectionView(
  wh: WorkerHealthReport | undefined,
  basis: ReportBasis | undefined,
  notStarted = false,
): SectionView {
  if (notStarted) return { kind: "none", reason: "notStarted" };
  if (wh === undefined) return { kind: "none", reason: "oldRun" };
  const workers = wh.workers;
  if (workers.length > 0 && workers.every((w) => w.state === "old")) {
    return { kind: "none", reason: "oldWorker" };
  }
  if (wh.origin_ts === null) return { kind: "noSeconds", reason: "noWindow" };
  if (wh.state === "none" || wh.measured_seconds === 0) {
    return { kind: "noSeconds", reason: "inWindow" };
  }

  const partial: Partial_ =
    wh.state === "partial"
      ? { total: workers.length, unmeasured: workers.filter((w) => w.state !== "measured").length }
      : null;

  const chartWorkers: ChartWorker[] = workers
    .map((w, i) => ({ w, i }))
    .filter(({ w }) => w.state === "measured")
    .sort((a, b) => b.w.overloaded_seconds - a.w.overloaded_seconds || a.i - b.i)
    .map(({ w, i }) => ({
      workerId: w.worker_id,
      label: workerLabel(i, w.hostname),
      overloadedSeconds: w.overloaded_seconds,
    }));

  if (wh.overloaded_seconds === 0) {
    const delay = maxOf(workers.map((w) => w.delay_max_us));
    const proc = maxOf(workers.map((w) => w.proc_cpu_max_permille));
    const sys = maxOf(workers.map((w) => w.sys_cpu_max_permille));
    const maxParts: string[] = [];
    if (delay !== null) maxParts.push(t.maxDelay(delayText(delay)));
    if (proc !== null) maxParts.push(t.maxProcCpu(cpuPctText(proc)));
    if (sys !== null) maxParts.push(t.maxSysCpu(cpuPctText(sys)));
    return { kind: "ok", maxParts, partial, chartWorkers };
  }

  const head = t.reportWarnHead(
    wh.interval_count,
    durationText(wh.overloaded_seconds),
    durationText(wh.measured_seconds),
    pctText(wh.overloaded_seconds, wh.measured_seconds),
  );
  const inWindow =
    wh.overloaded_seconds_in_window !== undefined
      ? t.reportInWindow(durationText(wh.overloaded_seconds_in_window))
      : null;
  const originNote =
    basis?.selected === "steady" && basis.window
      ? t.reportOriginNote(Math.floor(basis.window.start_ms / 1000) - wh.origin_ts)
      : null;

  const rows = workers
    .flatMap((w, i) => w.intervals.map((iv) => ({ w, i, iv })))
    .sort((a, b) => b.iv.length_s - a.iv.length_s || a.iv.start_s - b.iv.start_s || a.i - b.i)
    .map(({ w, i, iv }) => ({
      key: `${w.worker_id}:${iv.start_s}`,
      workerLabel: workerLabel(i, w.hostname),
      workerId: w.worker_id,
      interval: intervalText(iv.start_s, iv.end_s),
      length: durationText(iv.length_s),
      cause: iv.cause,
      delayMax: delayText(iv.delay_max_us),
      procCpuMax: cpuPctText(iv.proc_cpu_max_permille),
      sysCpuMax: cpuPctText(iv.sys_cpu_max_permille),
      swapGrowth: bytesText(iv.swap_growth_bytes),
    }));

  return {
    kind: "overloaded",
    head,
    inWindow,
    originNote,
    partial,
    multi: workers.length > 1,
    rows,
    chartWorkers,
  };
}
