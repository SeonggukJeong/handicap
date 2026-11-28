import { METRIC_IDS, type MetricId } from "./domainCalc";

const KEY = "handicap:report:jennifer-view:v1";

export type HoverMode = "one" | "box" | "line";
export type HotMode = "off" | "top3";
export type HotBy = "cpu" | "heap" | "mem";
export type ViewPrefs = {
  open: boolean;
  metrics: Record<MetricId, boolean>;
  hover: HoverMode;
  hot: HotMode;
  by: HotBy;
};

export const DEFAULT_PREFS: ViewPrefs = {
  open: false,
  metrics: { tps: true, cpu: true, heap: true, mem: true, rt: false, users: false },
  hover: "one",
  hot: "top3",
  by: "cpu",
};

function clonedDefaults(): ViewPrefs {
  return { ...DEFAULT_PREFS, metrics: { ...DEFAULT_PREFS.metrics } };
}

export function loadPrefs(): ViewPrefs {
  const out = clonedDefaults();
  try {
    const raw = window.localStorage.getItem(KEY);
    if (raw === null) return out;
    const j: unknown = JSON.parse(raw);
    if (typeof j !== "object" || j === null) return out;
    const o = j as Record<string, unknown>;
    if (typeof o.open === "boolean") out.open = o.open;
    if (o.hover === "one" || o.hover === "box" || o.hover === "line") out.hover = o.hover;
    if (o.hot === "off" || o.hot === "top3") out.hot = o.hot;
    if (o.by === "cpu" || o.by === "heap" || o.by === "mem") out.by = o.by;
    if (typeof o.metrics === "object" && o.metrics !== null) {
      const m = o.metrics as Record<string, unknown>;
      for (const id of METRIC_IDS) {
        const v = m[id];
        if (typeof v === "boolean") out.metrics[id] = v;
      }
    }
  } catch {
    return clonedDefaults();
  }
  return out;
}

export function savePrefs(p: ViewPrefs): void {
  try {
    window.localStorage.setItem(KEY, JSON.stringify(p));
  } catch {
    // 저장소를 쓸 수 없으면 이번 화면에서만 적용된다.
  }
}
