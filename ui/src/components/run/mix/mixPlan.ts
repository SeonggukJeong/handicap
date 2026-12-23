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
  visibleText,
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

/** 이어서 반복할 때 합의 가장 좁은 봉우리나 골의 폭(초). 점마다 값의 차이가 `minHeight`보다 작은
 *  이웃 점들을 양쪽으로 묶고, 묶음 바로 밖의 두 점이 모두 낮거나 모두 높으면 봉우리·골이다 —
 *  `minHeight`보다 낮은 것은 세지 않는다. 폭은 묶음의 길이 + 밖의 두 점까지의 시간의 절반,
 *  곧 양옆이 같은 높이일 때 그 절반 높이에서 잰 폭이다. 없으면 Infinity. */
export function narrowestPeak(s: MixSeries, sum: (v: number[]) => number, minHeight = 0): number {
  const n = s.length;
  const cycle = s[n - 1].t;
  const sums = s.map((p) => sum(p.v));
  // 앞뒤로 이어진 반복의 점까지 -n ~ 2n번으로 센다.
  const valueAt = (i: number) => sums[(i + n) % n];
  const timeAt = (i: number) => s[(i + n) % n].t + Math.floor(i / n) * cycle;

  const widths = sums.map((value, i) => {
    const near = (j: number) => {
      const gap = Math.abs(valueAt(j) - value);
      return gap < minHeight || gap <= NOISE * Math.max(valueAt(j), value);
    };
    let before = i - 1;
    while (before > i - n && near(before)) before--;
    if (before === i - n) return Infinity; // 한 바퀴가 모두 평평하다
    let after = i + 1;
    while (near(after)) after++;
    if (value > valueAt(before) !== value > valueAt(after)) return Infinity;
    const flat = timeAt(after - 1) - timeAt(before + 1);
    const rise = timeAt(before + 1) - timeAt(before);
    const fall = timeAt(after) - timeAt(after - 1);
    return flat + (rise + fall) / 2 || Infinity; // 폭이 0이면 그려지지 않는다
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
  /** 흐름 줄은 흐름 이름, 요청 줄은 요청 이름. */
  const nameOf = (k: number) => visibleText(rowLabel(d.rows[k], t).name);
  if (r.kind === "tied") {
    const quoted = (k: number) =>
      (d.rows[k].kind === "flow" ? ko.mixRun.quotedFlow : ko.mixRun.quotedName)(nameOf(k));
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
      ? ko.mixRun.reasonWhenFlow(nameOf(r.row), sends)
      : row.kind === "start"
        ? ko.mixRun.reasonWhenStart(sends)
        : ko.mixRun.reasonWhenRequest(nameOf(r.row), sends);
  const then =
    needs.kind === "flow"
      ? ko.mixRun.reasonThenFlow(nameOf(r.needs), least)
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
