// 미리보기 답 읽기 — 시간에 따른 값·보일 줄·이유 문장·넘침. 답의 시점 번호는 초안의 열 번호,
// 줄 번호는 초안의 줄 번호다.
import type { MixPreview, MixPreviewPoint, MixReason } from "../../../api/schemas";
import { ko } from "../../../i18n/ko";
import {
  applyFixed,
  MAX_RATE,
  pointLoad,
  pointRates,
  pointSeconds,
  rowLabel,
  totalSeconds,
  type MixDraft,
} from "./mixDraft";
import type { MixTable } from "./mixTable";

type Plan = NonNullable<MixPreview["plan"]>;

export type MixSeries = { t: number; v: number[] }[];

/** 요청을 가리는 색 — 양이 많은 7개까지. 나머지는 「그 밖」 색 하나. */
export const MIX_COLORS = [
  "#257de0",
  "#f47230",
  "#00b894",
  "#f2a600",
  "#ee7fac",
  "#008a17",
  "#6a4ce2",
] as const;
export const MIX_OTHER_COLOR = "#94a3b8";

const SHOWN_ROWS = MIX_COLORS.length;
/** 엔진 explain.rs와 같은 값: 계산 끝자리로 보는 차이와 화면에서 볼 만한 차이. */
const NOISE = 1e-6;
const VISIBLE_RATE = 0.05;
const VISIBLE_SHARE = 0.01;
const OVERSHOOT = 1.01;

const sumOf = (a: number[]): number => a.reduce((x, y) => x + y, 0);

/** 줄마다의 값에서 요청 줄만 더하는 함수. */
export function requestSum(d: MixDraft): (perRow: number[]) => number {
  const isRequest = d.rows.map((r) => r.kind === "steps");
  return (perRow) => perRow.reduce((sum, v, k) => (isRequest[k] ? sum + v : sum), 0);
}

/** 시점마다 나갈 값. 답이 없으면 적은 값. */
export const sentValues = (d: MixDraft, plan: Plan | null): number[][] =>
  plan === null ? d.points.map((_, i) => pointRates(d, i)) : plan.points.map((p) => p.actual);

/** 한 번의 길이. 아직 읽지 못하면 0. */
const cycleSeconds = (d: MixDraft): number => totalSeconds({ ...d, repeat: "1" }) ?? 0;

/** 한 번의 모양만(반복은 펴지 않는다). `perPoint[i]`는 i번째 열의 값. */
export function mixSeries(d: MixDraft, perPoint: number[][]): MixSeries {
  if (d.points.length === 1) {
    return [
      { t: 0, v: perPoint[0] },
      { t: cycleSeconds(d), v: perPoint[0] },
    ];
  }
  const series = d.points
    .map((p, i) => ({ t: pointSeconds(p) ?? 0, v: perPoint[i] }))
    .sort((a, b) => a.t - b.t);
  return series[0].t > 0 ? [{ t: 0, v: series[0].v }, ...series] : series;
}

/** 한 번의 모양 `s`를 `repeat`번 편다(경계에는 앞 번의 끝과 다음 번의 처음, 점이 둘).
 *  `v` 배열은 반복끼리 함께 쓴다. */
export function unrolled(s: MixSeries, repeat: number): MixSeries {
  const cycle = s[s.length - 1].t;
  return Array.from({ length: repeat }, (_, i) =>
    s.map((p) => ({ t: i * cycle + p.t, v: p.v })),
  ).flat();
}

/** 이어서 반복할 때 합의 가장 좁은 봉우리나 골의 폭(초). 값이 같은 이웃 점들은 하나로 묶고, 묶음이
 *  양옆보다 모두 높거나 모두 낮으면 봉우리·골이다. 폭은 묶음의 길이 + 양옆 점까지의 시간의 절반,
 *  곧 양옆이 같은 높이일 때 그 절반 높이에서 잰 폭이다. 없으면 Infinity. */
export function narrowestPeak(s: MixSeries, sum: (v: number[]) => number): number {
  const cycle = s[s.length - 1].t;
  const same = (a: number, b: number) => Math.abs(a - b) <= NOISE * Math.max(a, b);
  const flats: { from: number; to: number; value: number }[] = [];
  for (const p of s) {
    const value = sum(p.v);
    const last = flats[flats.length - 1];
    if (last !== undefined && same(last.value, value)) last.to = p.t;
    else flats.push({ from: p.t, to: p.t, value });
  }
  if (flats.length > 1 && same(flats[0].value, flats[flats.length - 1].value))
    flats[0].from = flats.pop()!.from - cycle;
  if (flats.length === 1) return Infinity;

  const widths = flats.map((f, i) => {
    const first = i === 0;
    const last = i === flats.length - 1;
    const before = flats[first ? flats.length - 1 : i - 1];
    const after = flats[last ? 0 : i + 1];
    if (f.value > before.value !== f.value > after.value) return Infinity;
    const rise = f.from - before.to + (first ? cycle : 0);
    const fall = after.from - f.to + (last ? cycle : 0);
    return f.to - f.from + (rise + fall) / 2 || Infinity; // 폭이 0이면 그려지지 않는다
  });
  return Math.min(...widths);
}

/** 합만 그릴 때의 점 — `unrolled`에서, 점이 가로 칸 `columns`보다 많으면 칸마다 합이 가장 큰 점·
 *  가장 작은 점과 양 끝 점만 남긴다. 끝 점이 있어야 칸 밖으로 이어지는 선의 기울기가 그대로다.
 *  줄마다의 값은 지켜지지 않는다. */
export function thinned(
  s: MixSeries,
  repeat: number,
  columns: number,
  sum: (v: number[]) => number,
): MixSeries {
  const cycle = s[s.length - 1].t;
  const at = (i: number) => ({
    t: Math.floor(i / s.length) * cycle + s[i % s.length].t,
    v: s[i % s.length].v,
  });
  const count = s.length * repeat;
  const end = cycle * repeat;
  if (count <= columns || end <= 0) return unrolled(s, repeat);

  const sums = s.map((p) => sum(p.v));
  const out: MixSeries = [];
  let column = -1;
  let keep: { first: number; low: number; high: number; last: number } | null = null;
  const flush = () => {
    if (keep === null) return;
    const { first, low, high, last } = keep;
    for (const i of [...new Set([first, low, high, last])].sort((a, b) => a - b)) out.push(at(i));
  };
  for (let i = 0; i < count; i++) {
    const t = Math.floor(i / s.length) * cycle + s[i % s.length].t;
    const here = Math.min(columns - 1, Math.floor((t / end) * columns));
    if (keep === null || here !== column) {
      flush();
      column = here;
      keep = { first: i, low: i, high: i, last: i };
      continue;
    }
    const value = sums[i % s.length];
    if (value < sums[keep.low % s.length]) keep.low = i;
    if (value > sums[keep.high % s.length]) keep.high = i;
    keep.last = i;
  }
  flush();
  return out;
}

/** `t` = 한 번 안의 초. */
export function valuesAt(s: MixSeries, t: number): number[] {
  const next = s.findIndex((p) => p.t >= t);
  if (next === 0) return s[0].v;
  if (next < 0) return s[s.length - 1].v;
  const a = s[next - 1];
  const b = s[next];
  const f = (t - a.t) / (b.t - a.t);
  return a.v.map((v, k) => v + (b.v[k] - v) * f);
}

/** 실행 시작부터 `t`초가 몇 번째 반복(1부터)의 몇 초인가. */
export function repeatAt(d: MixDraft, t: number): { round: number; inside: number } {
  const cycle = cycleSeconds(d);
  if (cycle <= 0) return { round: 1, inside: 0 };
  const rounds = (totalSeconds(d) ?? cycle) / cycle;
  const before = Math.min(Math.floor(t / cycle), rounds - 1);
  return { round: before + 1, inside: t - before * cycle };
}

/** `rows` 가운데 예상 건수가 큰 7개까지, 줄 번호 순. `expected`는 줄 번호로 읽는다. */
export function shownRows(rows: number[], expected: number[]): number[] {
  return [...rows]
    .sort((a, b) => expected[b] - expected[a] || a - b)
    .slice(0, SHOWN_ROWS)
    .sort((a, b) => a - b);
}

export function badCells(p: MixPreviewPoint): boolean[] {
  const total = sumOf(p.targets);
  return p.targets.map((target, k) => {
    if (p.problem === undefined) return false;
    const gap = Math.abs(p.actual[k] - target);
    return gap > NOISE * total && (gap >= VISIBLE_RATE || gap > VISIBLE_SHARE * target);
  });
}

function reasonText(r: MixReason, d: MixDraft, t: MixTable): string {
  const nameOf = (k: number) => rowLabel(d.rows[k], t).name;
  if (r.kind === "tied") {
    const quoted = (k: number) => {
      const row = d.rows[k];
      return row.kind === "flow" ? ko.mixRun.quotedFlow(row.flow) : ko.mixRun.quotedName(nameOf(k));
    };
    return ko.mixRun.reasonTied(
      ko.mixRun.nameList(r.short.map(quoted)),
      ko.mixRun.nameList(r.more.map(quoted)),
      r.more.length,
    );
  }
  const [sends, least] = r.per;
  const row = d.rows[r.row];
  const needs = d.rows[r.needs];
  const when =
    row.kind === "flow"
      ? ko.mixRun.reasonWhenFlow(row.flow, sends)
      : row.kind === "start"
        ? ko.mixRun.reasonWhenStart(sends)
        : ko.mixRun.reasonWhenRequest(nameOf(r.row), sends);
  const then =
    needs.kind === "flow"
      ? ko.mixRun.reasonThenFlow(needs.flow, least)
      : needs.kind === "start"
        ? ko.mixRun.reasonThenStart(least)
        : ko.mixRun.reasonThenRequest(nameOf(r.needs), least);
  return `${when} ${then}`;
}

/** 시점을 합쳐 겹치는 문장은 한 번. */
export function reasonLines(plan: Plan, d: MixDraft, t: MixTable): string[] {
  const lines = plan.points.flatMap((p) =>
    (p.problem?.reasons ?? []).map((r) => reasonText(r, d, t)),
  );
  return [...new Set(lines)];
}

/** 적은 합보다 1% 넘게 더 나가는 시점 가운데 배수가 가장 큰 하나. 요청 줄만 센다. */
export function overshoot(
  plan: Plan,
  d: MixDraft,
): { point: number; written: number; actual: number } | null {
  const requests = requestSum(d);
  let worst: { point: number; written: number; actual: number } | null = null;
  let most = 0;
  plan.points.forEach((p, point) => {
    const written = requests(p.targets);
    const actual = requests(p.actual);
    if (actual <= written * OVERSHOOT || actual - written <= NOISE * sumOf(p.targets)) return;
    const times = actual / written; // 적은 합이 0이면 Infinity
    if (times > most) {
      most = times;
      worst = { point, written, actual };
    }
  });
  return worst;
}

/** 적은 대로 보낼 수 없는 시점들의 「고치면」 값 — `applyFixed`에 넣는 꼴. */
export const fixedValues = (plan: Plan) =>
  plan.points.flatMap((p, point) =>
    p.problem === undefined
      ? []
      : [{ point, values: p.problem.fixed.values, total: p.problem.fixed.total_rps }],
  );

/** 「고치면」 값을 넣은 초안이 모든 시점에서 상한 안인가. */
export function fixable(plan: Plan, d: MixDraft): boolean {
  const fixed = applyFixed(d, fixedValues(plan));
  return fixed.points.every((_, i) => pointLoad(fixed, i) <= MAX_RATE);
}
