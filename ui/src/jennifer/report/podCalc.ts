import type { Baseline, JenniferPod } from "../../api/jennifer";
import { ko } from "../../i18n/ko";
import type { HotMode } from "./viewPrefs";

export type PodSortKey = "name" | "cpu_max" | "cpu_avg" | "heap_max" | "mem_max" | "tps_avg";
export type PodSort = { key: PodSortKey; dir: 1 | -1 };
export const DEFAULT_POD_SORT: PodSort = { key: "cpu_max", dir: -1 };
export const POD_PAGE = 50;

/** 같은 칸을 다시 누르면 방향만 뒤집고, 다른 칸은 이름 오름차순·숫자 내림차순으로 시작한다. */
export function nextSort(prev: PodSort, key: PodSortKey): PodSort {
  if (prev.key === key) return { key, dir: prev.dir === 1 ? -1 : 1 };
  return { key, dir: key === "name" ? 1 : -1 };
}

/** 이름은 글자 코드 순(`<`) — localeCompare는 로케일마다 순서가 달라 같은 목록이 다르게 보인다. */
function byName(a: JenniferPod, b: JenniferPod): number {
  return a.name < b.name ? -1 : a.name > b.name ? 1 : 0;
}

export function sortPods(pods: JenniferPod[], s: PodSort): JenniferPod[] {
  const out = pods.slice();
  if (s.key === "name") {
    return out.sort((a, b) => s.dir * byName(a, b));
  }
  const key = s.key;
  return out.sort((a, b) => {
    const x = a[key];
    const y = b[key];
    if (x === null && y === null) return byName(a, b);
    if (x === null) return 1;
    if (y === null) return -1;
    if (x !== y) return x < y ? -s.dir : s.dir;
    return byName(a, b);
  });
}

export function filterPods(pods: JenniferPod[], q: string): JenniferPod[] {
  if (q === "") return pods;
  return pods.filter((p) => p.name.includes(q));
}

export type Picked = { name: string; slot: 0 | 1 | 2 };

export function togglePick(picked: Picked[], name: string): Picked[] {
  if (picked.some((p) => p.name === name)) return picked.filter((p) => p.name !== name);
  const kept = picked.length >= 3 ? picked.slice(picked.length - 2) : picked;
  const used = new Set(kept.map((p) => p.slot));
  const slot = ([0, 1, 2] as const).find((s) => !used.has(s)) ?? 0;
  return [...kept, { name, slot }];
}

export function shownPods(picked: Picked[], hot: HotMode, top: string[]): Picked[] {
  if (picked.length > 0) return picked;
  if (hot !== "top3") return [];
  return top.slice(0, 3).map((name, i) => ({ name, slot: i as 0 | 1 | 2 }));
}

export function pctOfLimit(v: number | null, limit: number | undefined): number | null {
  if (v === null || limit === undefined) return null;
  if (!Number.isFinite(v) || !Number.isFinite(limit) || limit <= 0) return null;
  return Math.round((v / limit) * 100);
}

export function sparkTop(pods: JenniferPod[]): number {
  let top = 0;
  for (const p of pods) if (p.cpu_max !== null && p.cpu_max > top) top = p.cpu_max;
  return top > 0 ? top : 1;
}

export type RefLine = { kind: "rq" | "lm"; value: number; label: string };

export function baselineRefs(
  b: Baseline | undefined,
  metric: "cpu" | "mem",
  milli: boolean,
): RefLine[] {
  if (!b) return [];
  if (metric === "cpu" && !milli) return [];
  const [rq, lm, unit] =
    metric === "mem"
      ? ([b.mem_request_mb, b.mem_limit_mb, "MB"] as const)
      : ([b.cpu_request_m, b.cpu_limit_m, "m"] as const);
  const out: RefLine[] = [];
  if (rq !== undefined) {
    out.push({
      kind: "rq",
      value: rq,
      label: ko.jennifer.report.baselineRequests(rq.toLocaleString("ko-KR"), unit),
    });
  }
  if (lm !== undefined) {
    out.push({
      kind: "lm",
      value: lm,
      label: ko.jennifer.report.baselineLimits(lm.toLocaleString("ko-KR"), unit),
    });
  }
  return out;
}

export function cpuBaselineHidden(b: Baseline | undefined, milli: boolean): boolean {
  if (milli || !b) return false;
  return b.cpu_request_m !== undefined || b.cpu_limit_m !== undefined;
}

/** 두 기준선이 12px보다 가까우면 이름표 하나를 선 아래로 내려 겹침을 피한다. */
export function refLabelBelow(refs: { kind: "rq" | "lm"; y: number }[]): "rq" | "lm" | null {
  if (refs.length !== 2) return null;
  const [a, b] = refs;
  if (Math.abs(a.y - b.y) >= 12) return null;
  if (a.y === b.y) return "rq";
  return a.y > b.y ? a.kind : b.kind;
}
