// 부하기 상태 값 → 화면 글자(순수). 모두 내림. 없는 값(null)은 「—」.
import type { WorkerRef } from "../../api/schemas";
import { ko } from "../../i18n/ko";

// testdata/worker_health_constants.json과 같아야 한다(format.test.ts가 맞춘다).
export const STALL_US = 50_000;
export const CPU_SATURATED_PERMILLE = 900;

const MIB = 1_048_576;
const GIB = 1_073_741_824;

function oneDecimal(x: number): string {
  return x.toFixed(1);
}

export function delayText(us: number): string {
  if (us < 10_000) return `${oneDecimal(Math.floor(us / 100) / 10)}ms`;
  if (us < 1_000_000) return `${Math.floor(us / 1000)}ms`;
  return `${oneDecimal(Math.floor(us / 100_000) / 10)}초`;
}

export function cpuPctText(permille: number | null): string {
  if (permille === null) return "—";
  return `${Math.floor(permille / 10)}%`;
}

export function bytesText(bytes: number | null): string {
  if (bytes === null) return "—";
  const gb = Math.floor((bytes / GIB) * 10) / 10;
  if (gb >= 0.1) return `${gb % 1 === 0 ? String(gb) : oneDecimal(gb)}GB`;
  if (bytes === 0) return "0GB";
  const mb = Math.floor(bytes / MIB);
  return mb === 0 ? "1MB 미만" : `${mb}MB`;
}

export function durationText(seconds: number): string {
  if (seconds < 60) return `${seconds}초`;
  if (seconds < 3600) {
    const m = Math.floor(seconds / 60);
    const s = seconds % 60;
    return s === 0 ? `${m}분` : `${m}분 ${s}초`;
  }
  const h = Math.floor(seconds / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  return m === 0 ? `${h}시간` : `${h}시간 ${m}분`;
}

export function pctText(part: number, whole: number): string {
  if (whole === 0) return "—";
  if (part === 0) return "0%";
  const p = Math.floor((part * 100) / whole);
  return p === 0 ? "1% 미만" : `${p}%`;
}

export function intervalText(startS: number, endS: number): string {
  return startS === endS ? `${startS}초` : `${startS}초 – ${endS}초`;
}

// index는 0부터.
export function workerLabel(index: number, hostname: string | null): string {
  const base = `부하기 ${index + 1}`;
  return hostname ? `${base} · ${hostname}` : base;
}

// 늦은 부하기 이름 줄 — 둘까지 `부하기 N · 호스트`로 쓰고 나머지는 「외 N대」.
// 번호가 없으면(null) worker_id를 그대로 쓴다.
export function workerNames(refs: WorkerRef[]): string {
  const name = (r: WorkerRef) =>
    r.number === null ? r.worker_id : workerLabel(r.number - 1, r.hostname);
  const shown = refs.slice(0, 2).map(name).join(", ");
  return refs.length > 2 ? `${shown}${ko.runDetail.workerNamesMore(refs.length - 2)}` : shown;
}
