// 리포트 `worker_health.workers[*]` 시계 차이 → 「부하기 시계 차이」 상자가 보일 것(순수).
import type { WorkerHealthReport } from "../../api/schemas";
import { ko } from "../../i18n/ko";
import { workerLabel } from "./format";

const t = ko.workerHealth;

export const CLOCK_WARN_MS = 500;

function magnitudeText(abs: number): string {
  if (abs >= 1000) {
    const c = Math.floor((abs + 5) / 10);
    return `${Math.floor(c / 100)}.${String(c % 100).padStart(2, "0")}초`;
  }
  return `${abs} ms`;
}

export function clockOffsetText(ms: number): string {
  const sign = ms > 0 ? "+" : ms < 0 ? "−" : "";
  return `${sign}${magnitudeText(Math.abs(ms))}`;
}

export function clockSpreadText(ms: number): string {
  return magnitudeText(Math.abs(ms));
}

export type ClockRow = { label: string; offset: string | null; err: string | null };
export type ClockBox = { rows: ClockRow[]; summary: string; warn: boolean };

export function clockBoxView(wh: WorkerHealthReport | undefined): ClockBox | null {
  if (!wh || wh.workers.length === 0) return null;
  const known: { offset: number; err: number }[] = [];
  const rows: ClockRow[] = wh.workers.map((w, i) => {
    const label = workerLabel(i, w.hostname);
    if (w.clock_offset_ms === null || w.clock_error_ms === null) {
      return { label, offset: null, err: null };
    }
    known.push({ offset: w.clock_offset_ms, err: w.clock_error_ms });
    return { label, offset: clockOffsetText(w.clock_offset_ms), err: t.clockErr(w.clock_error_ms) };
  });
  const unknown = wh.workers.length - known.length;
  const sorted = [...known].sort((a, b) => a.offset - b.offset);
  let summary: string;
  let warn = false;
  if (sorted.length >= 2) {
    const lo = sorted[0];
    const hi = sorted[sorted.length - 1];
    const spread = hi.offset - lo.offset;
    summary = t.clockSpread(clockSpreadText(spread), lo.err + hi.err);
    warn = spread >= CLOCK_WARN_MS;
  } else if (sorted.length === 1) {
    summary = t.clockOne(clockOffsetText(sorted[0].offset), sorted[0].err);
  } else {
    summary = t.clockAllUnknown;
  }
  if (sorted.length > 0 && unknown >= 1) summary += t.clockSkipped(unknown);
  return { rows, summary, warn };
}
