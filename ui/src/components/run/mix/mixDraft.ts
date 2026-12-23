// 요청별 목표 편집기의 초안 — 처음 값·편집·검사·저장 모양. 화면에 붙지 않는 순수 함수만.
// 상한과 검사는 엔진 crates/engine/src/request_mix/plan.rs와 같은 값이다.
import type { RequestMix } from "../../../api/schemas";
import { formatDurationKo } from "../../../i18n/duration";
import { ko } from "../../../i18n/ko";
import { isForbiddenTextChar } from "../../../scenario/jsonPath";
import { addressKey } from "./mixAddress";
import type { MixStepInfo, MixTable } from "./mixTable";

export const MAX_ROWS = 200;
export const MAX_POINTS = 100;
export const MAX_REPEAT = 1_000;
export const MAX_TOTAL_SECONDS = 2_678_400;
export const MAX_RATE = 1_000_000;
export const MAX_ROW_URL_CHARS = 2_000;
export const MAX_NAME_CHARS = 100;

export type MixCell = { text: string; value: number | null }; // null = 잘못 적음
export type MixRowDraft =
  | { key: string; kind: "steps"; steps: { id: string; url: string }[]; isNew?: true }
  | { key: string; kind: "flow"; flow: string; isNew?: true }
  | { key: string; kind: "start" };
export type MixPointDraft = {
  key: string;
  name: string;
  min: string;
  sec: string;
  total: MixCell;
  cells: MixCell[];
};
export type MixDraft = {
  entry: "rate" | "share";
  rows: MixRowDraft[];
  points: MixPointDraft[];
  repeat: string;
  lengthMin: string;
  lengthSec: string;
};

export function cellOf(value: number): MixCell {
  // 0보다 크고 0.005보다 작은 값은 「0」으로 보이지 않게 유효 숫자 둘째 자리까지.
  const shown = value > 0 && value < 0.005 ? value.toPrecision(2) : value.toFixed(2);
  return { text: String(Number(shown)), value };
}

/** 빈칸과 천 단위 쉼표를 뗀 글자. 쉼표가 다른 자리에 있으면 null — `1,5`를 15로 읽지 않는다. */
function plain(text: string): string | null {
  const s = text.replace(/\s/g, "");
  if (!s.includes(",")) return s;
  return /^[1-9]\d{0,2}(,\d{3})+(\.\d*)?%?$/.test(s) ? s.replace(/,/g, "") : null;
}

export function parseCell(text: string, percent: boolean): MixCell {
  if (text.trim() === "") return { text, value: 0 };
  let s = plain(text);
  if (s === null) return { text, value: null };
  if (percent && s.endsWith("%")) s = s.slice(0, -1);
  if (!/^(\d+(\.\d*)?|\.\d+)([eE][+-]?\d+)?$/.test(s)) return { text, value: null };
  const value = Number(s);
  return { text, value: value <= MAX_RATE ? value : null };
}

const invalid = (text: string): MixCell => ({ text, value: null });
const bounded = (value: number): MixCell =>
  value <= MAX_RATE ? cellOf(value) : invalid(cellOf(value).text);

const valueOf = (c: MixCell): number => c.value ?? 0;
const sumOf = (a: number[]): number => a.reduce((x, y) => x + y, 0);

/** 저장하는 줄 주소 — `메서드 주소`를 2,000 코드 포인트로 자른다. */
export const cutUrl = (url: string): string => [...url].slice(0, MAX_ROW_URL_CHARS).join("");
export const stepUrl = (s: MixStepInfo): string => cutUrl(`${s.method} ${s.url}`);

export const stepsRowKey = (steps: { id: string }[]): string =>
  `s:${steps.map((s) => s.id).join("+")}`;

/** 겹치지 않는 key를 차례로 준다 — `base`가 이미 쓰였으면 비어 있는 가장 작은 번호를 붙인다. */
export function freshKeys(taken: ReadonlyArray<{ key: string }>): (base: string) => string {
  const used = new Set(taken.map((t) => t.key));
  const numbers = new Map<string, number>(); // base마다 다음에 볼 번호
  return (base) => {
    let key = base;
    let n = numbers.get(base) ?? 2;
    for (; used.has(key); n++) key = `${base}#${n}`;
    numbers.set(base, n);
    used.add(key);
    return key;
  };
}

// 지운 시점의 key를 다시 쓰면 앞 모양의 답이 새 시점에 붙는다.
let addedPoints = 0;

const timeParts = (seconds: number) => ({
  min: String(Math.floor(seconds / 60)),
  sec: String(seconds % 60),
});

/** 분·초 → 초. 둘 다 빈칸이거나 정수가 아니면 null. */
function seconds(min: string, sec: string): number | null {
  const [m, s] = [min, sec].map(plain);
  if (m === null || s === null || (m === "" && s === "")) return null;
  if (!/^\d*$/.test(m) || !/^\d*$/.test(s)) return null;
  return Number(m) * 60 + Number(s);
}

export const pointSeconds = (p: MixPointDraft): number | null => seconds(p.min, p.sec);

export function initialMixDraft(t: MixTable): MixDraft {
  const groups = new Map<string, MixStepInfo[]>();
  for (const step of t.steps) {
    if (step.counts === null) continue;
    const key = addressKey(step.method, step.url).full;
    const found = groups.get(key);
    if (found === undefined) groups.set(key, [step]);
    else found.push(step);
  }
  const rows: MixRowDraft[] = [];
  const counts: number[] = [];
  for (const group of groups.values()) {
    const steps = group.map((s) => ({ id: s.id, url: stepUrl(s) }));
    rows.push({ key: stepsRowKey(steps), kind: "steps", steps });
    counts.push(sumOf(group.map((s) => sumOf(s.counts ?? []))));
  }
  const requests = rows.length;
  const flows = t.flows.filter((f) => f.needsFlowRow);
  for (const f of flows) {
    if (f.name !== null) rows.push({ key: `f:${f.name}`, kind: "flow", flow: f.name });
  }
  // 본 스텝이 하나도 없으면 줄이 없다(`no_steps`).
  if (t.needsStartRow && t.steps.length > 0) rows.push({ key: "start", kind: "start" });

  // 흐름마다 초당 같은 횟수로 시작해 요청 줄의 합이 100이 되게 한다.
  const all = sumOf(counts);
  const values = rows.map((row, i) => {
    if (requests === 0) return row.kind === "start" ? 100 : 100 / flows.length;
    return row.kind === "steps" ? (counts[i] * 100) / all : 100 / all;
  });
  const share = requests > 0;
  return {
    entry: share ? "share" : "rate",
    rows,
    points: [
      {
        key: "p0",
        name: "",
        min: "0",
        sec: "0",
        total: cellOf(share ? 100 : 0),
        cells: values.map(cellOf),
      },
    ],
    repeat: "1",
    lengthMin: "10",
    lengthSec: "0",
  };
}

/** `overLimits`가 비었을 때만 부른다 — 저장된 크기만큼 칸을 만든다. */
export function draftFromMix(mix: RequestMix): MixDraft {
  const rows: MixRowDraft[] = [];
  const key = freshKeys([]);
  for (const row of mix.rows) {
    if (row.steps !== undefined) {
      const steps = row.steps.map((s) => ({ id: s.id, url: s.url }));
      rows.push({ key: key(stepsRowKey(steps)), kind: "steps", steps });
    } else if (row.flow !== undefined) {
      rows.push({ key: key(`f:${row.flow}`), kind: "flow", flow: row.flow });
    } else {
      rows.push({ key: key("start"), kind: "start" });
    }
  }
  const length = mix.length_seconds ?? mix.points.at(-1)?.at_seconds ?? 0;
  const { min: lengthMin, sec: lengthSec } = timeParts(length);
  // 꺼진 예약은 서버 검사를 건너뛰어 모양이 어긋난 설정이 있을 수 있다. 어긋난 곳은 틀린 칸으로.
  const source: RequestMix["points"] =
    mix.points.length > 0 ? mix.points : [{ name: "", at_seconds: 0, values: [] }];
  // 범위 밖이거나 수가 아닌 저장 값은 적힌 그대로 보이고 읽지 못한 칸이 된다.
  const stored = (v: number): MixCell =>
    Number.isFinite(v) && v >= 0 && v <= MAX_RATE ? cellOf(v) : invalid(String(v));
  const cellsOf = (values: number[]): MixCell[] =>
    rows.map((_, k) => {
      if (k >= values.length) return invalid("");
      // 값이 줄보다 많으면 어느 값이 어느 줄의 것인지 모른다.
      return values.length > rows.length ? invalid(stored(values[k]).text) : stored(values[k]);
    });
  const totalOf = (total: number | undefined): MixCell => {
    if (total !== undefined) return stored(total);
    return mix.entry === "share" ? invalid("") : cellOf(0);
  };
  return {
    entry: mix.entry,
    rows,
    points: source.map((p, i) => ({
      key: `p${i}`,
      name: p.name,
      ...timeParts(p.at_seconds),
      total: totalOf(p.total_rps),
      cells: cellsOf(p.values),
    })),
    repeat: String(mix.repeat),
    lengthMin,
    lengthSec,
  };
}

/** `mixErrors`가 비었을 때만 부른다. */
export function mixFromDraft(d: MixDraft): RequestMix {
  const one = d.points.length === 1;
  const points = d.points
    .map((p) => ({ p, at: one ? 0 : (pointSeconds(p) ?? 0) }))
    .sort((a, b) => a.at - b.at)
    .map(({ p, at }) => ({
      name: p.name,
      at_seconds: at,
      ...(d.entry === "share" ? { total_rps: valueOf(p.total) } : {}),
      values: p.cells.map(valueOf),
    }));
  return {
    entry: d.entry,
    rows: d.rows.map((row) => {
      if (row.kind === "steps") return { steps: row.steps.map((s) => ({ id: s.id, url: s.url })) };
      if (row.kind === "flow") return { flow: row.flow };
      return { start: true };
    }),
    points,
    repeat: repeatCount(d) ?? 0,
    ...(one ? { length_seconds: seconds(d.lengthMin, d.lengthSec) ?? 0 } : {}),
  };
}

/** 요청 줄의 비율 합(비율 방식). */
const ratioSum = (d: MixDraft, i: number): number =>
  sumOf(d.points[i].cells.map((c, k) => (d.rows[k].kind === "steps" ? valueOf(c) : 0)));

export function pointRates(d: MixDraft, i: number): number[] {
  const p = d.points[i];
  if (d.entry === "rate") return p.cells.map(valueOf);
  const total = valueOf(p.total);
  const sum = ratioSum(d, i);
  return p.cells.map((c, k) => {
    if (d.rows[k].kind !== "steps") return valueOf(c);
    return sum > 0 ? (total * valueOf(c)) / sum : 0;
  });
}

export function pointSum(d: MixDraft, i: number): number {
  // 비율로 나눈 값을 다시 더하면 끝자리가 달라질 수 있어 적은 전체를 그대로 쓴다.
  if (d.entry === "share") return ratioSum(d, i) > 0 ? valueOf(d.points[i].total) : 0;
  return ratioSum(d, i);
}

export function pointLoad(d: MixDraft, i: number): number {
  const p = d.points[i];
  if (d.entry === "rate") return sumOf(p.cells.map(valueOf));
  const starts = p.cells.map((c, k) => (d.rows[k].kind === "steps" ? 0 : valueOf(c)));
  return valueOf(p.total) + sumOf(starts);
}

/** 글 속에 넣을 이름 — 제어·방향 글자를 뺀다. */
export const visibleText = (s: string): string =>
  [...s].filter((c) => !isForbiddenTextChar(c)).join("");

export function pointLabel(d: Pick<MixDraft, "points">, i: number): string {
  const name = visibleText(d.points[i].name).trim();
  return name === "" ? ko.mixRun.pointName(i + 1) : name;
}

const stepMaps = new WeakMap<MixTable, Map<string, MixStepInfo>>();

/** 스텝 id → 횟수표의 줄. 횟수표마다 한 번 만든다. */
export function stepsById(t: MixTable): ReadonlyMap<string, MixStepInfo> {
  let map = stepMaps.get(t);
  if (map === undefined) {
    map = new Map();
    for (const s of t.steps) if (!map.has(s.id)) map.set(s.id, s);
    stepMaps.set(t, map);
  }
  return map;
}

/** 화면에 보일 줄 이름과 주소. 이름에서만 제어·방향 글자를 뺀다. */
export function rowLabel(row: MixRowDraft, t: MixTable): { name: string; url: string | null } {
  if (row.kind === "flow") return { name: visibleText(row.flow), url: null };
  if (row.kind === "start") return { name: ko.mixRun.startRowName, url: null };
  const first = row.steps[0];
  const found = first && stepsById(t).get(first.id);
  return found === undefined
    ? { name: visibleText(first?.url ?? ""), url: first?.url ?? null }
    : { name: visibleText(found.name), url: stepUrl(found) };
}

/** 줄 이름 칸의 글. */
export function rowTexts(rows: ReadonlyArray<MixRowDraft>, t: MixTable) {
  const labels = rows.map((r) => rowLabel(r, t));
  const targets = mergeTargets(rows, t);
  return rows.map((row, k) => {
    const { name, url } = labels[k];
    const target = targets[k];
    const steps =
      row.kind !== "steps"
        ? [name]
        : row.steps.map((s) => {
            const found = stepsById(t).get(s.id);
            return found === undefined ? s.url : `${visibleText(found.name)}\n${stepUrl(found)}`;
          });
    return {
      name,
      url,
      title: steps.join("\n"),
      mergeName: target === null ? null : labels[target].name,
    };
  });
}

export function totalSeconds(d: MixDraft): number | null {
  let length: number | null;
  if (d.points.length === 1) length = seconds(d.lengthMin, d.lengthSec);
  else {
    const times = d.points.map(pointSeconds);
    length = times.some((s) => s === null) ? null : Math.max(...(times as number[]));
  }
  const repeat = repeatCount(d);
  return length === null || repeat === null ? null : length * repeat;
}

function repeatCount(d: MixDraft): number | null {
  const s = plain(d.repeat) ?? "";
  const n = Number(s);
  return /^\d+$/.test(s) && n >= 1 && n <= MAX_REPEAT ? n : null;
}

/** 시점이 열 차례대로 늘어서 있는가. `mixFromDraft`는 시각 순으로 보내므로, 아니면 답의 시점과 열이 어긋난다. */
export function inTimeOrder(d: MixDraft): boolean {
  if (d.points.length < 2) return true;
  let before = -1;
  return d.points.every((p) => {
    const at = pointSeconds(p);
    if (at === null || at <= before) return false;
    before = at;
    return true;
  });
}

const totalUnread = (p: MixPointDraft): boolean =>
  p.total.value === null || p.total.text.trim() === "";

/** 이 시점에 읽지 못한 양이 있는가. */
export const pointUnread = (d: MixDraft, i: number): boolean =>
  d.points[i].cells.some((c) => c.value === null) ||
  (d.entry === "share" && totalUnread(d.points[i]));

/** 읽지 못하는 양은 다른 방식으로 옮길 수 없다. */
export function canSwitchEntry(d: MixDraft): boolean {
  return d.points.every((p, i) => {
    if (pointUnread(d, i)) return false;
    if (d.entry === "share" && valueOf(p.total) > 0 && ratioSum(d, i) <= 0) return false;
    return pointLoad(d, i) <= MAX_RATE;
  });
}

export type LimitError = { kind: "too_many_rows" } | { kind: "too_many_points" };
export type MixError =
  | LimitError
  | { kind: "no_steps" }
  | { kind: "all_zero" }
  | { kind: "cell"; point: number; row: number }
  | { kind: "total"; point: number }
  | { kind: "ratio_zero"; point: number }
  | { kind: "sum"; point: number }
  | { kind: "time"; point: number }
  | { kind: "same_time"; a: number; b: number }
  | { kind: "name"; point: number; issue: "long" | "forbidden" }
  | { kind: "repeat" }
  | { kind: "length" }
  | { kind: "too_long" };

/** 줄과 시점의 수가 한도를 넘는가. 초안과 저장된 설정 어느 쪽이든 본다. */
export function overLimits(m: { rows: unknown[]; points: unknown[] }): LimitError[] {
  return [
    ...(m.rows.length > MAX_ROWS ? [{ kind: "too_many_rows" as const }] : []),
    ...(m.points.length > MAX_POINTS ? [{ kind: "too_many_points" as const }] : []),
  ];
}

export const limitText = (e: LimitError): string =>
  e.kind === "too_many_rows"
    ? ko.mixRun.errorTooManyRows
    : ko.mixRun.errorTooManyPoints(MAX_POINTS);

export function mixErrors(d: MixDraft, t: MixTable): MixError[] {
  // 본 스텝이 빈 시나리오의 횟수표: 스텝도 흐름 나누기도 없다.
  const empty = t.steps.length === 0 && t.flows.every((f) => f.name === null);
  if (empty || d.rows.length === 0) return [{ kind: "no_steps" }];
  const errors: MixError[] = overLimits(d);
  const share = d.entry === "share";
  const many = d.points.length > 1;
  const seen = new Map<number, number>();
  let unread = false;
  d.points.forEach((p, point) => {
    const chars = [...p.name];
    if (chars.length > MAX_NAME_CHARS) errors.push({ kind: "name", point, issue: "long" });
    else if (chars.some(isForbiddenTextChar))
      errors.push({ kind: "name", point, issue: "forbidden" });
    if (many) {
      const at = pointSeconds(p);
      const same = at === null ? undefined : seen.get(at);
      if (at === null) errors.push({ kind: "time", point });
      else if (same === undefined) seen.set(at, point);
      else errors.push({ kind: "same_time", a: same, b: point });
    }
    const badTotal = share && totalUnread(p);
    if (badTotal) errors.push({ kind: "total", point });
    let badCell = false;
    p.cells.forEach((c, row) => {
      if (c.value !== null) return;
      badCell = true;
      errors.push({ kind: "cell", point, row });
    });
    unread ||= badTotal || badCell;
    if (badTotal || badCell) return;
    if (share && valueOf(p.total) > 0 && ratioSum(d, point) <= 0)
      errors.push({ kind: "ratio_zero", point });
    else if (pointLoad(d, point) > MAX_RATE) errors.push({ kind: "sum", point });
  });
  if (repeatCount(d) === null) errors.push({ kind: "repeat" });
  if (!many && !((seconds(d.lengthMin, d.lengthSec) ?? 0) >= 1)) errors.push({ kind: "length" });
  const total = totalSeconds(d);
  if (total !== null && total > MAX_TOTAL_SECONDS) errors.push({ kind: "too_long" });
  const nothing = d.points.every((_, i) => pointRates(d, i).every((v) => v <= 0));
  // 비율 합이 0이라고 이미 말한 설정에는 덧붙이지 않는다.
  if (!unread && nothing && !errors.some((e) => e.kind === "ratio_zero"))
    errors.push({ kind: "all_zero" });
  return errors;
}

/** `t`를 주면 요청을 표와 같은 이름으로, 없으면 저장된 주소로 부른다. 초안 없이 나오는 오류는
 *  한도 오류뿐이다. */
export function mixErrorText(e: MixError, d: MixDraft | null, t?: MixTable | null): string {
  if (e.kind === "too_many_rows" || e.kind === "too_many_points") return limitText(e);
  if (d === null) return "";
  const at = (point: number) => (d.points.length === 1 ? null : pointLabel(d, point));
  switch (e.kind) {
    case "no_steps":
      return ko.mixRun.errorNoSteps;
    case "all_zero":
      return ko.mixRun.errorAllZero;
    case "cell": {
      const row = d.rows[e.row];
      const name =
        t != null
          ? rowLabel(row, t).name
          : row.kind === "steps"
            ? (row.steps[0]?.url ?? "")
            : row.kind === "flow"
              ? row.flow
              : ko.mixRun.startRowName;
      return ko.mixRun.errorCell(at(e.point), visibleText(name));
    }
    case "total":
      return ko.mixRun.errorTotal(at(e.point));
    case "ratio_zero":
      return ko.mixRun.errorRatioZero(at(e.point));
    case "sum":
      return ko.mixRun.errorSum(at(e.point));
    case "time":
      return ko.mixRun.errorTime(pointLabel(d, e.point));
    case "same_time":
      return ko.mixRun.errorSameTime(
        pointLabel(d, e.a),
        pointLabel(d, e.b),
        formatDurationKo(pointSeconds(d.points[e.a]) ?? 0),
      );
    case "name":
      return e.issue === "long"
        ? ko.mixRun.errorNameLong(e.point + 1)
        : ko.mixRun.errorNameForbidden(e.point + 1);
    case "repeat":
      return ko.mixRun.errorRepeat;
    case "length":
      return ko.mixRun.errorLength;
    case "too_long":
      return ko.mixRun.errorTooLong;
  }
}

export function draftShapeKey(d: MixDraft): string {
  return JSON.stringify([d.rows.map((r) => r.key), d.points.map((p) => p.key)]);
}

// ── 편집. 바뀌는 것이 없으면 받은 초안을 그대로 돌려준다. ─────────────────────

const withPoint = (d: MixDraft, i: number, next: MixPointDraft): MixDraft => ({
  ...d,
  points: d.points.map((p, j) => (j === i ? next : p)),
});

export function setEntry(d: MixDraft, entry: MixDraft["entry"]): MixDraft {
  if (d.entry === entry || !canSwitchEntry(d)) return d;
  const points = d.points.map((p, i) => {
    const request = (k: number) => d.rows[k].kind === "steps";
    if (entry === "share") {
      const sum = ratioSum(d, i);
      return {
        ...p,
        total: cellOf(sum),
        cells: p.cells.map((c, k) =>
          request(k) ? cellOf(sum > 0 ? (valueOf(c) / sum) * 100 : 0) : c,
        ),
      };
    }
    const rates = pointRates(d, i);
    return { ...p, cells: p.cells.map((c, k) => (request(k) ? cellOf(rates[k]) : c)) };
  });
  return { ...d, entry, points };
}

/** 보이는 글자는 반올림한 것이라, 같은 글자면 가진 값을 둔다. 틀린 칸은 다시 읽는다. */
const unchanged = (cell: MixCell, next: MixCell): boolean =>
  cell.text === next.text && (cell.value !== null || next.value === null);

export function setCell(d: MixDraft, point: number, row: number, text: string): MixDraft {
  const p = d.points[point];
  const percent = d.entry === "share" && d.rows[row].kind === "steps";
  const next = parseCell(text, percent);
  if (unchanged(p.cells[row], next)) return d;
  const cells = p.cells.map((c, k) => (k === row ? next : c));
  return withPoint(d, point, { ...p, cells });
}

export function setTotal(d: MixDraft, point: number, text: string): MixDraft {
  const p = d.points[point];
  const next = parseCell(text, false);
  return unchanged(p.total, next) ? d : withPoint(d, point, { ...p, total: next });
}

export function setRepeat(d: MixDraft, text: string): MixDraft {
  return d.repeat === text ? d : { ...d, repeat: text };
}

export function setLength(d: MixDraft, part: "min" | "sec", text: string): MixDraft {
  const key = part === "min" ? "lengthMin" : "lengthSec";
  return d[key] === text ? d : { ...d, [key]: text };
}

export function setPointName(d: MixDraft, point: number, name: string): MixDraft {
  const p = d.points[point];
  return p.name === name ? d : withPoint(d, point, { ...p, name });
}

export function setPointTime(
  d: MixDraft,
  point: number,
  part: "min" | "sec",
  text: string,
): MixDraft {
  const p = d.points[point];
  return p[part] === text ? d : withPoint(d, point, { ...p, [part]: text });
}

/** 시각 순. 읽지 못하는 시각이 있으면 옮기지 않는다. */
export function sortPoints(d: MixDraft): MixDraft {
  const times = d.points.map(pointSeconds);
  if (times.some((t) => t === null)) return d;
  const points = d.points
    .map((p, i) => ({ p, at: times[i] as number }))
    .sort((a, b) => a.at - b.at)
    .map((x) => x.p);
  return points.every((p, i) => p === d.points[i]) ? d : { ...d, points };
}

export function addPoint(d: MixDraft): MixDraft {
  if (d.points.length >= MAX_POINTS) return d;
  const sorted = sortPoints(d);
  const last = sorted.points[sorted.points.length - 1];
  const one = sorted.points.length === 1;
  const base = one ? seconds(d.lengthMin, d.lengthSec) : pointSeconds(last);
  const at = base === null ? { min: "", sec: "" } : timeParts(one ? base : base + 60);
  const added = { ...last, key: `a${++addedPoints}`, name: "", ...at, cells: [...last.cells] };
  return { ...sorted, points: [...sorted.points, added] };
}

export function removePoint(d: MixDraft, point: number): MixDraft {
  if (d.points.length === 1) return d;
  const points = d.points.filter((_, i) => i !== point);
  if (points.length > 1) return { ...d, points };
  const times = d.points.map(pointSeconds).filter((t): t is number => t !== null);
  const length =
    times.length > 0 ? timeParts(Math.max(...times)) : { min: d.lengthMin, sec: d.lengthSec };
  return {
    ...d,
    points: [{ ...points[0], min: "0", sec: "0" }],
    lengthMin: length.min,
    lengthSec: length.sec,
  };
}

function addCells(a: MixCell, b: MixCell): MixCell {
  if (a.value === null) return a;
  if (b.value === null) return b;
  return bounded(a.value + b.value);
}

export function mergeRows(d: MixDraft, into: number, from: number): MixDraft {
  const a = d.rows[into];
  const b = d.rows[from];
  if (into === from || a?.kind !== "steps" || b?.kind !== "steps") return d;
  const steps = [...a.steps, ...b.steps];
  const others = d.rows.filter((_, k) => k !== into && k !== from);
  const merged: MixRowDraft = {
    key: freshKeys(others)(stepsRowKey(steps)),
    kind: "steps",
    steps,
    ...(a.isNew && b.isNew ? { isNew: true as const } : {}),
  };
  const keep = (_: unknown, k: number) => k !== from;
  return {
    ...d,
    rows: d.rows.map((r, k) => (k === into ? merged : r)).filter(keep),
    points: d.points.map((p) => ({
      ...p,
      cells: p.cells.map((c, k) => (k === into ? addCells(c, p.cells[from]) : c)).filter(keep),
    })),
  };
}

/** 저장된 줄 주소를 메서드와 주소로. 메서드가 없으면(API로 만든 설정) null. */
export function splitStoredUrl(url: string): { method: string | null; address: string } {
  const m = /^([A-Z]+) /.exec(url);
  return m === null
    ? { method: null, address: url }
    : { method: m[1], address: url.slice(m[0].length) };
}

function stepAddress(step: { id: string; url: string }, t: MixTable) {
  const found = stepsById(t).get(step.id);
  if (found !== undefined) return addressKey(found.method, found.url);
  const stored = splitStoredUrl(step.url);
  return addressKey(stored.method ?? "", stored.address);
}

/** 주소가 서로 다르면 주소마다, 모두 같으면 스텝마다 나눈다. `starts` = 시점마다 흐름별 시작 횟수. */
export function splitRow(
  d: MixDraft,
  row: number,
  t: MixTable,
  starts: number[][] | null,
): MixDraft {
  const source = d.rows[row];
  if (source?.kind !== "steps" || source.steps.length < 2) return d;
  const byAddress = new Map<string, { id: string; url: string }[]>();
  for (const step of source.steps) {
    const key = stepAddress(step, t).full;
    const found = byAddress.get(key);
    if (found === undefined) byAddress.set(key, [step]);
    else found.push(step);
  }
  const groups = byAddress.size > 1 ? [...byAddress.values()] : source.steps.map((s) => [s]);

  const countsOf = (group: { id: string }[]): number[][] =>
    group.map((s) => stepsById(t).get(s.id)?.counts ?? []);
  const byCounts = groups.map((g) => sumOf(countsOf(g).map(sumOf)));
  const weights = d.points.map((_, p) => {
    const flowStarts = starts?.[p];
    const w = flowStarts
      ? groups.map((g) =>
          sumOf(countsOf(g).map((c) => sumOf(c.map((n, f) => n * (flowStarts[f] ?? 0))))),
        )
      : byCounts;
    const used = sumOf(w) > 0 ? w : byCounts;
    return sumOf(used) > 0 ? used : groups.map(() => 1);
  });

  const key = freshKeys(d.rows.filter((_, k) => k !== row));
  const rows = groups.map(
    (steps): MixRowDraft => ({ key: key(stepsRowKey(steps)), kind: "steps", steps }),
  );
  return {
    ...d,
    rows: [...d.rows.slice(0, row), ...rows, ...d.rows.slice(row + 1)],
    points: d.points.map((p, i) => {
      const cell = p.cells[row];
      const all = sumOf(weights[i]);
      let left = valueOf(cell);
      const cells = groups.map((_, g) => {
        if (cell.value === null) return cell;
        // 마지막 몫은 남은 값 — 합이 그대로다.
        const v = g === groups.length - 1 ? left : (cell.value * weights[i][g]) / all;
        left = Math.max(0, left - v);
        return cellOf(v);
      });
      return { ...p, cells: [...p.cells.slice(0, row), ...cells, ...p.cells.slice(row + 1)] };
    }),
  };
}

export function applyFixed(
  d: MixDraft,
  fixed: { point: number; values: number[]; total?: number }[],
): MixDraft {
  const points = d.points.map((p, i) => {
    const f = fixed.find((x) => x.point === i);
    if (f === undefined) return p;
    const request = (k: number) => d.rows[k].kind === "steps";
    if (d.entry === "rate") return { ...p, cells: f.values.map(cellOf) };
    const total = f.total ?? sumOf(f.values.filter((_, k) => request(k)));
    return {
      ...p,
      total: cellOf(total),
      cells: f.values.map((v, k) => cellOf(request(k) ? (total > 0 ? (v / total) * 100 : 0) : v)),
    };
  });
  return { ...d, points };
}

/** 줄마다 `?` 앞이 같은 첫 다른 줄. */
export function mergeTargets(rows: ReadonlyArray<MixRowDraft>, t: MixTable): (number | null)[] {
  const bases = rows.map((r) =>
    r.kind === "steps" && r.steps.length > 0 ? stepAddress(r.steps[0], t).base : null,
  );
  // 주소마다 앞의 두 줄이면 어느 줄에서든 첫 다른 줄을 안다.
  const firstTwo = new Map<string, number[]>();
  bases.forEach((base, k) => {
    if (base === null) return;
    const found = firstTwo.get(base);
    if (found === undefined) firstTwo.set(base, [k]);
    else if (found.length < 2) found.push(k);
  });
  return bases.map((base, k) =>
    base === null ? null : (firstTwo.get(base)?.find((at) => at !== k) ?? null),
  );
}

export const mergeTarget = (d: MixDraft, row: number, t: MixTable): number | null =>
  mergeTargets(d.rows, t)[row] ?? null;
