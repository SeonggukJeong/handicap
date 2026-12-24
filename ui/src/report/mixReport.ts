// 「요청별 목표와 실제」의 읽기 모델 — 리포트 화면과 인쇄가 함께 읽는다.
import type { Report, ReportRequestMix } from "../api/schemas";
import { formatDurationKo } from "../i18n/duration";
import { ko } from "../i18n/ko";
import { joinParts, plain, type LinePart } from "../i18n/lineParts";

export type MixNumbers = {
  target: number;
  planned: number;
  sent: number | null; // null = 세지 않음(흐름 줄의 구간)
  errors: number | null; // null = 흐름 줄·시작 줄
  p95Us: number | null;
};

export type MixRowView = MixNumbers & {
  /** run 전체의 보낸 수는 늘 있다(흐름 줄·시작 줄은 시작한 수). */
  sent: number;
  index: number; // request_mix.rows의 번호. 색·고르기의 열쇠
  kind: "request" | "flow" | "start";
  name: string; // 첫 스텝 이름 · 흐름 이름 · 「시나리오 시작」
  label: string; // 한 줄 자리의 이름(「외 N개」, 이름이 같으면 `SameName`이 만든 것)
  merged: number; // 합친 스텝 수(아니면 1)
  address: string | null;
  started: number;
};

export type MixSegmentView = {
  index: number;
  name: string;
  start: number;
  end: number;
  cells: MixNumbers[]; // cells[row.index]
};

export type MixEnding = "full" | "aborted" | "failed" | "early";

export type MixReportModel = {
  rows: MixRowView[];
  requests: MixRowView[];
  others: MixRowView[]; // 흐름 줄 + 시작 줄
  segments: MixSegmentView[];
  busiest: number; // 초당 목표 합이 가장 큰 구간(같으면 앞). 요청 줄이 없으면 0
  mostErrors: number | null; // busiest보다 오류가 많은 구간 가운데 가장 많은 것(같으면 앞)
  loadStarted: boolean; // request_mix.started_at_ms가 있나
  reached: boolean; // busiest에 이르렀나
  total: number;
  end: number;
  ending: MixEnding;
  repeat: number;
  length: number;
  dropped: number;
  slots: number | null; // run.profile의 max_in_flight — 숫자일 때만
};

export type MixSource = Pick<Report, "request_mix" | "run" | "dropped">;

export type MixReason = {
  row: MixRowView;
  target: number;
  unmatched: number;
  notStarted: number;
  cut: number | null;
};

type AddressOf = (stepId: string) => string | null;

/** 다른 줄과 이름이 같은 요청 줄의 `label`을 첫 스텝을 보고 만든다. */
export type SameName = (label: string, stepId: string) => string;

/** 보통 이만큼까지는 일찍 끝나도 끝까지 돈 것으로 본다(초). */
const FULL_SLACK = 5;

export function sumCells(cells: MixNumbers[]): { target: number; sent: number; errors: number } {
  const sum = { target: 0, sent: 0, errors: 0 };
  for (const c of cells) {
    sum.target += c.target;
    sum.sent += c.sent ?? 0;
    sum.errors += c.errors ?? 0;
  }
  return sum;
}

export function shareText(part: number, whole: number): string {
  if (part === 0 || whole === 0) return "0%";
  const percent = (part / whole) * 100;
  if (percent < 0.1) return ko.mixReport.shareTiny;
  const rounded = Math.round(percent * 10) / 10;
  if (rounded === 100 && part < whole) return ko.mixReport.shareNearlyAll;
  return `${rounded}%`;
}

export const difference = (n: { target: number; sent: number }): number =>
  n.sent - Math.round(n.target);

export const isFar = (diff: number, target: number): boolean =>
  diff !== 0 && Math.abs(diff) > target * 0.05;

const count = (v: number): string => Math.round(v).toLocaleString("en-US");

const withAddress =
  (addressOf: AddressOf): SameName =>
  (label, stepId) => {
    const address = addressOf(stepId);
    return address === null ? label : ko.mixReport.sameNameLabel(label, address);
  };

function rowsOf(mix: ReportRequestMix, addressOf: AddressOf, sameName: SameName): MixRowView[] {
  const rows = mix.rows.map((line, index): MixRowView => {
    const { row } = line;
    const step = "steps" in row ? row.steps[0] : undefined;
    const merged = "steps" in row ? Math.max(1, row.steps.length) : 1;
    const kind = "steps" in row ? "request" : "flow" in row ? "flow" : "start";
    const name =
      "steps" in row
        ? (step?.name ?? "")
        : "flow" in row
          ? (mix.flows[row.flow] ?? "")
          : ko.mixRun.startRowName;
    const request = kind === "request";
    return {
      index,
      kind,
      name,
      label: merged > 1 ? ko.mixReport.mergedLabel(name, merged - 1) : name,
      merged,
      address: step ? addressOf(step.id) : null,
      target: line.target,
      planned: line.planned,
      started: line.started,
      sent: line.sent,
      errors: request ? (line.errors ?? 0) : null,
      p95Us: request ? (line.stats?.p95_us ?? null) : null,
    };
  });
  const uses = new Map<string, number>();
  for (const r of rows) uses.set(r.label, (uses.get(r.label) ?? 0) + 1);
  return rows.map((r) => {
    const { row } = mix.rows[r.index];
    const step = "steps" in row ? row.steps[0] : undefined;
    return step && (uses.get(r.label) ?? 0) > 1 ? { ...r, label: sameName(r.label, step.id) } : r;
  });
}

function segmentsOf(mix: ReportRequestMix, rows: MixRowView[]): MixSegmentView[] {
  const point = (i: number) => mix.points[i]?.name || ko.mixRun.pointName(i + 1);
  return mix.segments.map((g, index) => ({
    index,
    name:
      g.to === undefined
        ? ko.mixReport.segmentWhole
        : g.from === undefined
          ? ko.mixReport.segmentFromStart(point(g.to))
          : ko.mixReport.segmentBetween(point(g.from), point(g.to)),
    start: g.start_seconds,
    end: g.end_seconds,
    cells: rows.map((r): MixNumbers => {
      const c = g.rows[r.index];
      const request = r.kind === "request";
      return {
        target: c?.target ?? 0,
        planned: c?.planned ?? 0,
        sent: c?.sent ?? null,
        errors: request ? (c?.errors ?? 0) : null,
        p95Us: c?.p95_us ?? null,
      };
    }),
  }));
}

const requestCells = (g: MixSegmentView, requests: MixRowView[]): MixNumbers[] =>
  requests.map((r) => g.cells[r.index]);

function busiestOf(segments: MixSegmentView[], requests: MixRowView[]): number {
  let best = 0;
  let bestRate = 0;
  for (const g of segments) {
    const rate = sumCells(requestCells(g, requests)).target / (g.end - g.start);
    // 길이가 다른 구간의 같은 초당 목표는 마지막 자리에서 갈린다.
    if (rate > bestRate * (1 + 1e-9)) {
      best = g.index;
      bestRate = rate;
    }
  }
  return best;
}

function mostErrorsOf(
  segments: MixSegmentView[],
  requests: MixRowView[],
  busiest: number,
): number | null {
  let most: number | null = null;
  let mostCount = sumCells(requestCells(segments[busiest], requests)).errors;
  for (const g of segments) {
    const errors = sumCells(requestCells(g, requests)).errors;
    if (errors > mostCount) {
      most = g.index;
      mostCount = errors;
    }
  }
  return most;
}

/** 목표가 끝나고 이만큼(초) 넘게 지난 기록은 그림에 넣지 않는다. 시각이 잘못된 기록 하나에 그림이 끝없이 길어진다. */
const LATEST_AFTER_END = 86_400;

/** 기록이 있는 마지막 초의 다음 자리. 시작보다 앞선 초는 0번 초다. */
function recordedSeconds(mix: ReportRequestMix, startedAtMs: number, total: number): number {
  const first = Math.floor(startedAtMs / 1000);
  let last = 0;
  for (const row of mix.rows) {
    for (const s of row.seconds) {
      const at = Math.max(0, s.ts_second - first);
      if (at >= last && at <= total + LATEST_AFTER_END) last = at + 1;
    }
  }
  return last;
}

function endingOf(
  mix: ReportRequestMix,
  run: Report["run"],
  total: number,
): { end: number; ending: MixEnding } {
  const stopped: MixEnding =
    run.status === "aborted" ? "aborted" : run.status === "failed" ? "failed" : "early";
  const startedAtMs = mix.started_at_ms;
  if (startedAtMs === undefined) return { end: 0, ending: stopped };
  const last = recordedSeconds(mix, startedAtMs, total);
  const ran = run.ended_at === null ? total : Math.ceil((run.ended_at - startedAtMs) / 1000);
  if (ran >= total || (run.status === "completed" && ran >= total - FULL_SLACK)) {
    return { end: Math.max(last, total), ending: "full" };
  }
  return { end: Math.max(last, ran), ending: stopped };
}

function slotsOf(profile: unknown): number | null {
  if (typeof profile !== "object" || profile === null || !("max_in_flight" in profile)) return null;
  return typeof profile.max_in_flight === "number" ? profile.max_in_flight : null;
}

/** request_mix가 없거나 줄·구간이 비면 null. 이름이 같은 요청은 주소로 가르고, 인쇄는 `sameName`을 준다. */
export function mixReportModel(
  report: MixSource,
  addressOf: AddressOf,
  sameName: SameName = withAddress(addressOf),
): MixReportModel | null {
  const mix = report.request_mix;
  if (!mix || mix.rows.length === 0 || mix.segments.length === 0) return null;
  const rows = rowsOf(mix, addressOf, sameName);
  const requests = rows.filter((r) => r.kind === "request");
  const segments = segmentsOf(mix, rows);
  const busiest = busiestOf(segments, requests);
  const total = mix.length_seconds * mix.repeat;
  const { end, ending } = endingOf(mix, report.run, total);
  const loadStarted = mix.started_at_ms !== undefined;
  return {
    rows,
    requests,
    others: rows.filter((r) => r.kind !== "request"),
    segments,
    busiest,
    mostErrors: mostErrorsOf(segments, requests, busiest),
    loadStarted,
    reached: loadStarted && end > segments[busiest].start,
    total,
    end,
    ending,
    repeat: mix.repeat,
    length: mix.length_seconds,
    dropped: report.dropped,
    slots: slotsOf(report.run.profile),
  };
}

/** 구간에서 p95가 가장 큰 요청(같으면 앞). */
export function slowest(
  segment: MixSegmentView,
  requests: MixRowView[],
): { row: MixRowView; us: number } | null {
  let found: { row: MixRowView; us: number } | null = null;
  for (const row of requests) {
    const us = segment.cells[row.index].p95Us;
    if (us !== null && (found === null || us > found.us)) found = { row, us };
  }
  return found;
}

/** 가장 몰린 구간의 목표·보냄·오류까지. 그 구간이 없거나 이르지 못했으면 그 사정. */
export function shortLeadParts(m: MixReportModel): LinePart[] {
  const t = ko.mixReport;
  if (m.requests.length === 0) {
    let target = 0;
    let started = 0;
    for (const r of m.others) {
      target += r.target;
      started += r.started;
    }
    return joinParts(t.leadStartsOnly(count(target), count(started)));
  }
  const whole = sumCells(m.requests);
  if (!m.loadStarted) return joinParts(t.leadNotStarted(count(whole.target)));
  const segment = m.segments[m.busiest];
  if (!m.reached) {
    return joinParts(
      t.leadNotReached(segment.name, m.ending === "early", count(whole.target), count(whole.sent)),
    );
  }
  const here = sumCells(requestCells(segment, m.requests));
  return joinParts(
    m.segments.length > 1 ? t.leadBusiest(segment.name) : [],
    t.leadSent(count(here.target), count(here.sent)),
    here.errors > 0
      ? t.leadErrors(count(here.errors), shareText(here.errors, here.sent))
      : [plain(t.leadNoErrors)],
  );
}

/**
 * 짧은 글에 가장 느린 요청과 실행 전체의 오류를 잇는다.
 * 화면과 인쇄의 응답 시간 꼴이 달라 글자는 부르는 쪽이 만든다.
 */
export function leadParts(m: MixReportModel, latencyText: (us: number) => string): LinePart[] {
  const short = shortLeadParts(m);
  if (m.requests.length === 0 || !m.reached) return short;
  const t = ko.mixReport;
  const whole = sumCells(m.requests);
  const segment = m.segments[m.busiest];
  const here = sumCells(requestCells(segment, m.requests));
  const slow = here.sent > 0 ? slowest(segment, m.requests) : null;
  let elsewhere: LinePart[] = [];
  if (whole.errors > here.errors) {
    const all = count(whole.errors);
    if (m.mostErrors === null) {
      elsewhere = t.leadAllErrors(all);
    } else {
      const other = m.segments[m.mostErrors];
      const most = sumCells(requestCells(other, m.requests)).errors;
      elsewhere =
        most === whole.errors
          ? t.leadErrorsAllIn(all, other.name)
          : t.leadErrorsMostIn(all, other.name, count(most));
    }
  }
  return joinParts(
    short,
    slow ? t.leadSlowest(slow.row.label, latencyText(slow.us)) : [],
    elsewhere,
  );
}

/** |보냄 − 목표| > 1 또는 |나갈 수 − 목표| > 1인 줄, 줄 순서. cut은 흐름 줄·시작 줄이면 null. */
export function mixReasons(m: MixReportModel): MixReason[] {
  const out: MixReason[] = [];
  for (const row of m.rows) {
    const target = Math.round(row.target);
    const planned = Math.round(row.planned);
    const unmatched = planned - target;
    if (Math.abs(row.sent - target) <= 1 && Math.abs(unmatched) <= 1) continue;
    out.push({
      row,
      target,
      unmatched,
      notStarted: row.started - planned,
      cut: row.kind === "request" ? row.sent - row.started : null,
    });
  }
  return out;
}

export const anyFar = (reasons: MixReason[]): boolean =>
  reasons.some((r) => isFar(difference(r.row), r.target) || isFar(r.unmatched, r.target));

export function reasonNotes(
  m: MixReportModel,
  reasons: MixReason[],
): { title: string; text: string }[] {
  const t = ko.mixReport;
  const notes: { title: string; text: string }[] = [];
  if (reasons.some((r) => r.unmatched !== 0)) {
    notes.push({ title: t.unmatchedTitle, text: t.unmatchedText });
  }
  if (reasons.some((r) => r.notStarted < 0)) {
    let text: string = t.notStartedText;
    if (m.loadStarted && m.ending !== "full") {
      const stop = { aborted: t.stopAborted, failed: t.stopFailed, early: t.stopEarly }[m.ending];
      text += stop(formatDurationKo(m.end));
    }
    if (m.dropped > 0 && m.slots !== null) text += t.slotsFull(count(m.slots), count(m.dropped));
    notes.push({ title: t.notStartedTitle, text });
  }
  if (reasons.some((r) => r.cut !== null && r.cut < 0)) {
    notes.push({ title: t.cutTitle, text: t.cutText });
  }
  return notes;
}
