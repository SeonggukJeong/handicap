// 「요청별 목표와 실제」 시간 그림의 셈 — 시간 칸, 목표 넓이, 시점 선.
import type { ReportRequestMix } from "../api/schemas";
import { ko } from "../i18n/ko";
import type { MixReportModel } from "./mixReport";

export type MixBin = {
  from: number;
  to: number;
  target: number | null; // 칸의 초당 평균. total 뒤는 null
  sent: number | null; // 초당 평균. end 뒤는 null
  errors: number | null;
  p95Us: number | null; // 그 사이 가장 느린 초의 p95
};

export type MixBins = { width: number; bins: MixBin[] };

export type MixMark = {
  t: number;
  kind: "repeat" | "peak" | "point";
  label: string | null;
  strong?: true; // `label`이 목표가 가장 큰 시점의 이름. 반복의 경계(`repeat`)에도 붙는다
};

const WIDTHS = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 3600, 7200, 21600, 43200, 86400];

/** 한 번의 반복 안에서 목표가 꺾이는 자리. 첫 시점 앞과 마지막 시점 뒤는 그 값이 이어진다. */
function knots(mix: ReportRequestMix, row: number): { t: number; v: number }[] {
  const out = mix.points.map((p) => ({ t: p.at_seconds, v: p.targets[row] ?? 0 }));
  const first = out[0];
  if (!first) return out;
  if (first.t > 0) out.unshift({ t: 0, v: first.v });
  const last = out[out.length - 1];
  if (last.t < mix.length_seconds) out.push({ t: mix.length_seconds, v: last.v });
  return out;
}

/**
 * 줄 하나의 [from, to)초 목표 넓이를 내는 함수. 처음부터 쌓은 넓이끼리 빼지 않고 그 사이만 더하므로
 * 실행이 길어도 소수 오차가 커지지 않고, 반복마다 같은 시각의 넓이가 똑같다.
 */
function areaOf(mix: ReportRequestMix, row: number): (from: number, to: number) => number {
  const line = knots(mix, row);
  const length = mix.length_seconds;
  const total = length * mix.repeat;
  // 한 번의 반복 안의 넓이
  const within = (from: number, to: number): number => {
    let area = 0;
    for (let i = 0; i + 1 < line.length; i += 1) {
      const a = line[i];
      const b = line[i + 1];
      const lo = Math.max(from, a.t);
      const hi = Math.min(to, b.t);
      if (lo >= hi) continue;
      const at = (t: number) => a.v + ((b.v - a.v) * (t - a.t)) / (b.t - a.t);
      area += ((at(lo) + at(hi)) / 2) * (hi - lo);
    }
    return area;
  };
  const once = within(0, length);
  return (from, to) => {
    const lo = Math.max(0, from);
    const hi = Math.min(total, to);
    if (lo >= hi) return 0;
    const first = Math.floor(lo / length);
    const last = Math.floor(hi / length);
    if (first === last) return within(lo - first * length, hi - first * length);
    return (
      within(lo - first * length, length) +
      (last - first - 1) * once +
      within(0, hi - last * length)
    );
  };
}

/** 줄 하나의 [from, to)초 목표 넓이. 반복을 넘어가도 정확하다. total 밖은 0. */
export function targetArea(mix: ReportRequestMix, row: number, from: number, to: number): number {
  return areaOf(mix, row)(from, to);
}

/** 이진 소수 셈의 끝자리 오차를 지운다 — 66.24999999999997은 66.25다. */
const withoutNoise = (v: number): number => Number(v.toPrecision(12));

/** total ÷ 폭이 columns를 넘지 않는 가장 좁은 폭. */
export function binWidth(total: number, columns: number): number {
  return WIDTHS.find((w) => total / w <= columns) ?? WIDTHS[WIDTHS.length - 1];
}

/** t가 든 칸 번호, 밖이면 가까운 끝. */
export function binAt(b: MixBins, t: number): number {
  let low = 0;
  let high = b.bins.length - 1;
  while (low < high) {
    const mid = Math.ceil((low + high) / 2);
    if (b.bins[mid].from <= t) low = mid;
    else high = mid - 1;
  }
  return low;
}

export function mixBins(
  mix: ReportRequestMix,
  m: MixReportModel,
  row: number,
  columns: number,
): MixBins {
  const limit = Math.max(m.total, m.end);
  const width = binWidth(limit, columns);
  const area = areaOf(mix, row);
  const bins: MixBin[] = [];
  for (let from = 0; from < limit; ) {
    let to = Math.min(limit, (Math.floor(from / width) + 1) * width);
    // 실제가 끝나는 곳과 목표가 끝나는 곳에서 칸을 끊는다.
    for (const cut of [m.end, m.total]) if (cut > from && cut < to) to = cut;
    const ran = from < m.end;
    bins.push({
      from,
      to,
      target: from < m.total ? withoutNoise(area(from, to) / (to - from)) : null,
      sent: ran ? 0 : null,
      errors: ran ? 0 : null,
      p95Us: null,
    });
    from = to;
  }
  const out = { width, bins };
  const first = Math.floor((mix.started_at_ms ?? 0) / 1000);
  for (const s of mix.rows[row]?.seconds ?? []) {
    const at = Math.max(0, s.ts_second - first);
    if (at >= limit) continue;
    const bin = bins[binAt(out, at)];
    if (!bin || bin.sent === null || bin.errors === null) continue;
    bin.sent += s.sent;
    bin.errors += s.errors ?? 0;
    if (s.p95_us !== undefined && (bin.p95Us === null || s.p95_us > bin.p95Us)) {
      bin.p95Us = s.p95_us;
    }
  }
  // 합을 다 낸 뒤 한 번만 나눈다.
  for (const bin of bins) {
    if (bin.sent !== null) bin.sent /= bin.to - bin.from;
    if (bin.errors !== null) bin.errors /= bin.to - bin.from;
  }
  return out;
}

/** 한 칸이 1초일 때의 목표 꺾은선. 반복 경계는 같은 시각의 점 둘. */
export function targetCorners(mix: ReportRequestMix, row: number): { t: number; v: number }[] {
  const line = knots(mix, row);
  const out: { t: number; v: number }[] = [];
  for (let i = 0; i < mix.repeat; i += 1) {
    for (const k of line) out.push({ t: i * mix.length_seconds + k.t, v: k.v });
  }
  return out;
}

/** 그림 위 글자 폭의 어림(넓은 글자 12.5, 좁은 글자 7). */
export function labelWidth(text: string): number {
  let width = 0;
  for (const ch of text) width += ch > "\u2000" ? 12.5 : 7;
  return width;
}

export function mixMarks(
  mix: ReportRequestMix,
  m: MixReportModel,
  plotWidth: number,
  small: boolean,
): MixMark[] {
  const span = Math.max(m.total, m.end);
  if (mix.points.length < 2 || span <= 0) return [];
  const scale = plotWidth / span;
  const length = mix.length_seconds;
  const repeatWidth = length * scale;
  if (repeatWidth < 6) return [];
  const boundaries = Array.from({ length: Math.max(0, mix.repeat - 1) }, (_, i) => ({
    t: (i + 1) * length,
    kind: "repeat" as const,
    label: null,
  }));
  if (repeatWidth < 24) return boundaries;

  let peak = 0;
  let peakSum = -1;
  mix.points.forEach((p, j) => {
    let sum = 0;
    for (const r of m.requests) sum += p.targets[r.index] ?? 0;
    if (sum > peakSum) {
      peak = j;
      peakSum = sum;
    }
  });

  const marks = new Map<number, MixMark>();
  for (const b of boundaries) marks.set(b.t, b);
  for (let i = 0; i < mix.repeat; i += 1) {
    mix.points.forEach((p, j) => {
      const t = i * length + p.at_seconds;
      // 뒤 반복의 0초는 앞 반복의 경계와 같은 자리다.
      if (i > 0 && p.at_seconds === 0) return;
      if (!marks.has(t)) marks.set(t, { t, kind: j === peak ? "peak" : "point", label: null });
    });
  }
  const sorted = [...marks.values()].sort((a, b) => a.t - b.t);
  if (small) return sorted.filter((x) => x.kind !== "point");

  const taken: [number, number][] = [];
  const put = (t: number, j: number) => {
    const mark = marks.get(t);
    if (!mark) return;
    const name = mix.points[j].name || ko.mixRun.pointName(j + 1);
    const width = labelWidth(name);
    const x = t * scale;
    const left = x - width / 2 < 0 ? x : x + width / 2 > plotWidth ? x - width : x - width / 2;
    if (taken.some(([a, b]) => left < b + 10 && left + width > a - 10)) return;
    taken.push([left, left + width]);
    mark.label = name;
    if (j === peak) mark.strong = true;
  };
  // 목표가 가장 큰 시점의 이름이 자리를 먼저 잡는다.
  for (let i = 0; i < mix.repeat; i += 1) put(i * length + mix.points[peak].at_seconds, peak);
  for (let i = 0; i < mix.repeat; i += 1) {
    mix.points.forEach((p, j) => {
      if (j !== peak && (j > 0 || i === 0)) put(i * length + p.at_seconds, j);
    });
  }
  return sorted;
}
