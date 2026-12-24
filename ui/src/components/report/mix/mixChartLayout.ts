// 「시간에 따른 목표와 실제」 그림의 자리와 길 — 화면과 인쇄가 함께 쓴다.
import type { ReportRequestMix } from "../../../api/schemas";
import { ko } from "../../../i18n/ko";
import {
  binWidth,
  labelWidth,
  mixBins,
  type MixBin,
  type MixBins,
  type MixMark,
} from "../../../report/mixBins";
import type { MixReportModel } from "../../../report/mixReport";
import { nice, rateText } from "../../run/mix/mixView";
import { formatAxisTick } from "../axisTick";

const RIGHT = 10;
/** 세로 눈금 글자와 그림 사이(px). */
export const TICK_GAP = 7;
const BOTTOM = 22;

const leftOf = (small: boolean): number => (small ? 44 : 52);

/** 그림 안 가로 칸 수(= 그림 안 폭 px). */
export const plotColumns = (width: number, small: boolean): number => width - leftOf(small) - RIGHT;

/** 그림이 덮는 시간(초). 목표가 끝난 뒤 온 응답까지. */
export const spanOf = (model: MixReportModel): number => Math.max(model.total, model.end);

/** 폭 `width`인 그림의 한 칸이 덮는 시간(초). */
export const binSeconds = (model: MixReportModel, width: number, small: boolean): number =>
  binWidth(spanOf(model), plotColumns(width, small));

const SMALL_MIN = 300;
const SMALL_MAX = 520;
/** 상자가 이 폭 이하면 작은 그림이 한 줄에 하나(`MixSmallCharts` 격자의 클래스와 같은 값). */
const ONE_COLUMN = 760;
const COLUMN_GAP = 22;

/** 「모두 작게」의 그림 하나의 폭. */
export function smallChartWidth(boxWidth: number): number {
  const column = boxWidth > ONE_COLUMN ? (boxWidth - COLUMN_GAP) / 2 : boxWidth;
  return Math.floor(Math.max(SMALL_MIN, Math.min(SMALL_MAX, column)));
}

const computed = new WeakMap<MixReportModel, Map<string, MixBins>>();

/** 줄 하나의 시간 칸. 하루 run이면 줄마다 86,400초를 훑으므로 (줄, 칸 폭)마다 한 번만 셈한다. */
export function binsOf(
  mix: ReportRequestMix,
  model: MixReportModel,
  row: number,
  columns: number,
): MixBins {
  let known = computed.get(model);
  if (known === undefined) {
    known = new Map();
    computed.set(model, known);
  }
  const key = `${row}:${binWidth(spanOf(model), columns)}`;
  let bins = known.get(key);
  if (bins === undefined) {
    bins = mixBins(mix, model, row, columns);
    known.set(key, bins);
  }
  return bins;
}

export type Panel = { y: number; h: number };
export type Frame = {
  left: number;
  right: number;
  top: number; // 첫 그림의 위
  bottom: number; // 마지막 그림의 아래
  height: number; // 전체 높이
  rate: Panel;
  p95: Panel;
  errors: Panel | null;
};

export function frameOf(
  width: number,
  heights: readonly [number, number, number],
  small: boolean,
  bins: MixBins,
): Frame {
  const top = small ? 14 : 40;
  const gap = small ? 14 : 26;
  const rate = { y: top, h: heights[0] };
  const p95 = { y: rate.y + rate.h + gap, h: heights[1] };
  const failed = bins.bins.some((b) => (b.errors ?? 0) > 0);
  const errors = failed ? { y: p95.y + p95.h + gap, h: heights[2] } : null;
  const last = errors ?? p95;
  const bottom = last.y + last.h;
  return {
    left: leftOf(small),
    right: width - RIGHT,
    top,
    bottom,
    height: bottom + BOTTOM,
    rate,
    p95,
    errors,
  };
}

/** 칸 가운데의 x. */
export const centerOf = (bin: MixBin, model: MixReportModel, { left, right }: Frame): number =>
  left + ((right - left) * (bin.from + bin.to)) / 2 / spanOf(model);

/** 이보다 작은 값은 0으로 본다. 5e-324쯤이면 눈금 간격(`nice`)이 0이 된다. */
const SMALLEST = 1e-9;

/** 세로 눈금. 맨 위 눈금이 `highest` 이상이라 그래프가 칸 위로 넘지 않는다. */
export function scaleOf(
  highest: number,
  steps: number,
  left: number,
): { max: number; ticks: { v: number; text: string }[] } {
  const most = highest < SMALLEST ? 0 : highest;
  const step = nice((most > 0 ? most : 1) / steps);
  const n = Math.max(1, Math.ceil(most / step - 1e-9));
  const values = Array.from({ length: n + 1 }, (_, i) => i * step);
  // 숫자 하나를 7px로 보아 여백을 넘는 눈금이 있으면 모두 K·M으로 적는다.
  const wide = values.some((v) => rateText(v).length * 7 > left - TICK_GAP);
  return {
    max: n * step,
    ticks: values.map((v) => ({ v, text: wide && v >= 1000 ? formatAxisTick(v) : rateText(v) })),
  };
}

/** 칸마다의 값을 칸 가운데로 잇는다. 값이 없는 칸에서 끊고, 홀로 남은 칸은 칸 폭만큼의 선분이다. */
export function linePath(
  bins: MixBin[],
  valueOf: (b: MixBin) => number | null,
  x: (t: number) => number,
  y: (v: number) => number,
): string {
  let d = "";
  let before = false;
  bins.forEach((b, i) => {
    const v = valueOf(b);
    if (v === null) {
      before = false;
      return;
    }
    const next = bins[i + 1];
    const alone = !before && (next === undefined || valueOf(next) === null);
    d += alone
      ? `M${x(b.from).toFixed(2)},${y(v).toFixed(2)}H${x(b.to).toFixed(2)}`
      : `${before ? "L" : "M"}${x((b.from + b.to) / 2).toFixed(2)},${y(v).toFixed(2)}`;
    before = true;
  });
  return d;
}

/** 가로축 눈금. 0에서 시작하고, 눈금 사이 간격이 `count`개를 넘지 않는다. */
export function timeTicks(end: number, count: number): { t: number; text: string }[] {
  const T = ko.mixRun;
  const unit = end >= 14_400 ? 3600 : end >= 240 ? 60 : 1;
  const text = { 3600: T.axisHours, 60: T.axisMinutes, 1: T.axisSeconds }[unit];
  const wanted = nice(end / unit / count);
  const step = unit === 1 ? Math.max(1, wanted) : wanted;
  return Array.from({ length: Math.floor(end / unit / step + 1e-9) + 1 }, (_, i) => ({
    t: i * step * unit,
    text: text(rateText(i * step)),
  }));
}

function shortened(text: string, room: number): string {
  if (labelWidth(text) <= room) return text;
  let out = "";
  for (const c of text) {
    if (labelWidth(`${out}${c}…`) > room) break;
    out += c;
  }
  return out === "" ? "" : `${out}…`;
}

export type PlacedLabel = {
  x: number;
  anchor: "start" | "middle" | "end";
  text: string;
  full: string;
  strong: boolean;
};

/** 시점 이름의 자리. 그림보다 넓은 이름은 자리가 넓은 쪽으로 놓고 줄인다. */
export function placeLabels(
  marks: MixMark[],
  x: (t: number) => number,
  left: number,
  right: number,
): PlacedLabel[] {
  const out: PlacedLabel[] = [];
  const taken: [number, number][] = [];
  const long: { at: number; full: string; strong: boolean }[] = [];
  for (const m of marks) {
    if (m.label === null) continue;
    const at = x(m.t);
    const width = labelWidth(m.label);
    const strong = m.strong === true;
    const anchor: PlacedLabel["anchor"] =
      at - width / 2 < left ? "start" : at + width / 2 > right ? "end" : "middle";
    const from = anchor === "start" ? at : anchor === "end" ? at - width : at - width / 2;
    if (from < left || from + width > right) {
      long.push({ at, full: m.label, strong });
      continue;
    }
    taken.push([from, from + width]);
    out.push({ x: at, anchor, text: m.label, full: m.label, strong });
  }
  for (const { at, full, strong } of long) {
    let before = left;
    let after = right;
    for (const [from, to] of taken) {
      if (to <= at) before = Math.max(before, to + 10);
      else after = Math.min(after, from - 10);
    }
    const start = after - at >= at - before;
    const text = shortened(full, start ? after - at : at - before);
    if (text === "") continue;
    const width = labelWidth(text);
    taken.push(start ? [at, at + width] : [at - width, at]);
    out.push({ x: at, anchor: start ? "start" : "end", text, full, strong });
  }
  return out;
}
