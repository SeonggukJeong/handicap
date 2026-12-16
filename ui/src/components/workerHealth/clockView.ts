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

export type ClockRow = {
  label: string;
  offset: string | null;
  err: string | null;
  // 값이 없는 까닭 — old = 시계 칸이 없던 옛 부하기, unmeasured = 새 부하기인데 재지 못함.
  unknown: "old" | "unmeasured" | null;
  // 부하기가 이 차이를 빼고 기록했는가(`clock_applied_ms` 있음).
  recorded: boolean;
};
export type ClockBox = { rows: ClockRow[]; summary: string; warn: boolean; corrected: boolean };

export function clockBoxView(wh: WorkerHealthReport | undefined): ClockBox | null {
  if (!wh || wh.workers.length === 0) return null;
  const known: { offset: number; err: number }[] = [];
  const residuals: number[] = [];
  let appliedOnly = 0;
  const rows: ClockRow[] = wh.workers.map((w, i) => {
    const label = workerLabel(i, w.hostname);
    const applied = w.clock_applied_ms;
    const recorded = applied !== null;
    if (w.clock_offset_ms === null || w.clock_error_ms === null) {
      if (applied !== null) {
        appliedOnly += 1;
        return { label, offset: clockOffsetText(applied), err: null, unknown: null, recorded };
      }
      return {
        label,
        offset: null,
        err: null,
        unknown: w.state === "old" ? "old" : "unmeasured",
        recorded,
      };
    }
    known.push({ offset: w.clock_offset_ms, err: w.clock_error_ms });
    residuals.push(w.clock_offset_ms - (applied ?? 0));
    return {
      label,
      offset: clockOffsetText(w.clock_offset_ms),
      err: t.clockErr(w.clock_error_ms),
      unknown: null,
      recorded,
    };
  });
  const corrected = rows.some((r) => r.recorded);
  const unknown = wh.workers.length - known.length;
  const sorted = [...known].sort((a, b) => a.offset - b.offset);
  // 오차 합은 보수적으로 — 같은 차이가 여럿이면 오차가 가장 큰 쪽을 끝값으로 본다.
  const minOffset = sorted[0]?.offset;
  const maxOffset = sorted[sorted.length - 1]?.offset;
  const largestErr = (xs: { offset: number; err: number }[]) =>
    xs.reduce((best, x) => (x.err > best.err ? x : best));
  let summary: string;
  let warn = false;
  if (sorted.length >= 2) {
    const lo = largestErr(sorted.filter((k) => k.offset === minOffset));
    const hi = largestErr(sorted.filter((k) => k.offset === maxOffset && k !== lo));
    const spread = hi.offset - lo.offset;
    summary = t.clockSpread(clockSpreadText(spread), lo.err + hi.err);
    warn = spread >= CLOCK_WARN_MS;
  } else if (sorted.length === 1) {
    summary = t.clockOne(clockOffsetText(sorted[0].offset), sorted[0].err);
  } else if (appliedOnly > 0) {
    summary = t.clockAppliedOnly;
  } else {
    summary = rows.every((r) => r.unknown === "old") ? t.clockAllUnknown : t.clockAllUnmeasured;
  }
  if (corrected) {
    // 맞춘 뒤 남은 차이 — 잰 값이 있는 부하기 2대 이상일 때만(기록에 쓴 값을 빼고 본다).
    if (residuals.length >= 2) {
      const residual = Math.max(...residuals) - Math.min(...residuals);
      summary += t.clockResidual(clockSpreadText(residual));
      warn = residual >= CLOCK_WARN_MS;
    } else {
      warn = false;
    }
  }
  if (sorted.length > 0 && unknown >= 1) summary += t.clockSkipped(unknown);
  return { rows, summary, warn, corrected };
}
