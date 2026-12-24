// 보고서 뷰 모델 · 블록 목록 (순수). spec §5·§5.1·§5.2·§9.

import { ko } from "../i18n/ko";
import { reportLatencyBasis } from "../api/latencyBasis";
import {
  ProfileSchema,
  reportSample,
  reportStatusRule,
  type Criteria,
  type Report,
  type ReportSampleName,
  type Run,
  type StairReport,
} from "../api/schemas";
import { hasLatency, summaryCounts } from "../report/hasLatency";
import { isPartialRun } from "../report/partialRun";
import { envValueToRecord } from "../api/runPrefill";
import { runShortLabel } from "../compare/runLabel";
import { fmtDate } from "./format";
import { readScenarioFacts } from "./scenarioFacts";
import { targetSystems } from "./redact";
import { discardWarningSteps } from "./stairTable";
import { stairKpiCards, stairSummaryText } from "./stairKpi";
import { suspendedLineText } from "../components/report/stair/stairFormat";
import { buildStepTable, type StepTableModel } from "./stepTable";
import {
  calloutOneLine,
  callouts as buildCallouts,
  glossary as buildGlossary,
  legendItems,
  selectTopRows,
  stepStatus,
  type RankedRow,
} from "./stepStatus";
import { conditionsBox, loadConditionLine, measuredWindow } from "./conditions";
import {
  expandCriteria,
  kpiCards,
  limitOtherRows,
  matchVerdict,
  otherCriteriaOneLine,
  otherCriteriaRows,
  verdictBox,
  type BoxState,
  type KpiCard,
  type OtherRow,
} from "./verdict";
import {
  buildChartModel,
  chartReadingLine,
  elapsedText,
  runT0,
  type ChartModel,
} from "./chartModel";
import { basisLine, basisOtherLine } from "../components/report/basisText";
import { summaryLines, type SummaryLine } from "./sentences";
import { buildSpeedModel, type SpeedModel } from "./speedBands";
import { buildSetupModel, type SetupPrintModel } from "./setupTable";
import { buildStatsModel, type StatsModel } from "./statsTable";
import { buildLatencyChart, type LatencyChartModel } from "./latencyChart";
import { buildStepLatAppendix, type StepLatModel } from "./stepLatencyAppendix";
import { mixPrintModel, type MixPrintModel, type MixTableId } from "./mixPrint";
import { reasonNotes } from "../report/mixReport";
import { deriveLoadMode } from "../components/run/loadModel";
import type { Block, LadderLevel } from "./paginate";

const D = ko.print.doc;
const V = ko.print.verdict;

export type PrintKind = "standard" | "summary";

export type PrintDoc = {
  title: string;
  shortId: string;
  createdDate: string;
  meta: {
    targets: string;
    window: string;
    load: string;
    ident: string;
    /** 응답 시간 기준 이름 — 옛 run(블록 없음)은 헤더까지. */
    latencyBasis: string;
    /** 연결 방식과 새 연결 수 — 저장된 값이 없는 run은 「기록 없음」. */
    connection: string;
    basis?: string;
    basisOther?: string;
    /** 준비 스텝이 있는 run의 머리 한 줄 안내. */
    setupNote?: string;
    /** 응답 시간 표본 한 줄 — 리포트에 창이 없으면 없다. */
    sampleNote?: string;
  };
  sample: ReportSampleName;
  box: BoxState;
  boxText: { big: string; sub: string };
  lines: SummaryLine[];
  kpis: KpiCard[];
  otherRows: OtherRow[];
  table: StepTableModel;
  ranked: RankedRow[];
  legend: string[];
  callouts: ReturnType<typeof buildCallouts>;
  /** 상태 코드 규칙 번호 — 범례·콜아웃 글이 이것을 따른다. */
  statusRule: 1 | 2;
  chart: ChartModel;
  latencyChart: LatencyChartModel | null;
  readingLine: string;
  conditions: ReturnType<typeof conditionsBox>;
  claims: { can: string[]; cannot: string[] } | null;
  glossary: ReturnType<typeof buildGlossary>;
  stair: StairReport | null;
  speed: SpeedModel | null;
  setup: SetupPrintModel | null;
  /** 요청별 목표와 실제 절 — 요청별 목표로 돈 run에만. */
  mix: MixPrintModel | null;
  /** 단계별 응답 시간 통계 절 — 그릴 칸이 하나도 없으면 null(절 없음). */
  stats: StatsModel | null;
  sectionNo: SectionNo;
  stepLat: StepLatModel | null;
  appendixNo: AppendixNo;
};

export type AppendixNo = { other: string | null; stepLat: string | null };

/** 부록이 둘일 때만 1·2 번호를 붙인다. */
export function appendixNumbers(a: { other: boolean; stepLat: boolean }): AppendixNo {
  return a.other && a.stepLat ? { other: "1", stepLat: "2" } : { other: null, stepLat: null };
}

function boxText(box: BoxState): { big: string; sub: string } {
  switch (box.kind) {
    case "fail":
      return { big: V.fail, sub: V.subFail(box.evaluated, box.failed) };
    case "pass":
      return { big: V.pass, sub: V.subPass(box.evaluated) };
    case "notJudged":
      return {
        big: V.notJudged,
        sub:
          box.reason === "zero" ? V.subZero : box.reason === "aborted" ? V.subAborted : V.subFailed,
      };
    case "notEvaluable":
      return { big: V.notEvaluable, sub: V.subNotEvaluable };
    case "noCriteria":
      return { big: V.noCriteria, sub: V.subNoCriteria };
  }
}

function connectionLine(status: Run["status"], report: Report): string {
  const t = ko.connectionMode;
  const c = report.connections;
  if (!c) return t.name.none;
  const name = t.name[c.mode];
  if (c.opened === null) return `${name} · ${t.openedUnknown}`;
  const line = `${name} · ${t.opened(c.opened)}`;
  const partial = isPartialRun(status);
  const whole = report.basis?.selected === "steady";
  if (partial && whole) return `${line} ${D.connectionPartialWhole}`;
  if (partial) return `${line} ${t.partial}`;
  return whole ? `${line} ${D.connectionWhole}` : line;
}

const claimText = (map: Record<string, string>, code: string): string => map[code] ?? code;

export function buildPrintDoc(a: {
  run: Pick<Run, "id" | "status" | "started_at" | "ended_at" | "label" | "message">;
  report: Report;
  fallbackScenarioName: string | null;
  now: number;
}): PrintDoc {
  const { run, report } = a;
  const facts = readScenarioFacts(report.scenario_yaml);
  const statusRule = reportStatusRule(report);
  const env = envValueToRecord(report.run.env);
  const parsed = ProfileSchema.safeParse(report.run.profile);
  const criteria: Criteria | null = parsed.success ? (parsed.data.criteria ?? null) : null;

  const table = buildStepTable(report.steps, facts, statusRule);
  const nameById = new Map(table.rows.map((r) => [r.stepId, r.name]));
  const stepName = (id: string): string => nameById.get(id) || id;
  const ranked: RankedRow[] = table.rows.map((r) => ({
    ...r,
    status: stepStatus(r, criteria, report.verdict?.criteria ?? null),
  }));

  const matched = matchVerdict(expandCriteria(criteria), report.verdict);
  const box = verdictBox({
    count: report.summary.count,
    status: run.status,
    criteria,
    verdict: report.verdict,
  });
  const t0 = runT0(run.started_at, report.windows);
  const basis = report.basis;
  const bw = basis?.window ?? null;
  const steadyMarks =
    basis && bw && t0 !== null
      ? { startSec: bw.start_ms / 1000 - t0, endSec: bw.end_ms / 1000 - t0 }
      : undefined;
  const chart = buildChartModel(report.windows, t0, table.rows, steadyMarks);
  const scoped = basis?.selected === "steady" && bw !== null && t0 !== null;
  const summaryWindows = scoped
    ? report.windows.filter(
        (w) => w.ts_second >= bw.start_ms / 1000 && w.ts_second < bw.end_ms / 1000,
      )
    : report.windows;
  const scopeEndSec = scoped ? bw.end_ms / 1000 - t0 : undefined;
  const sample = reportSample(report).default;
  const hasTime = hasLatency(summaryCounts(report), sample);
  const sampleNote =
    report.windows.length === 0 ? null : sample === "passed" ? D.sampleNotePassed : D.sampleNoteAll;
  const basisOther = basis ? basisOtherLine(basis, reportSample(report).selected) : null;
  const readingBase = chartReadingLine(chart);
  const readingLine =
    basis && chart.steady
      ? `${readingBase.endsWith(".") ? readingBase : `${readingBase}.`} ${ko.print.chart.readingSteady(
          elapsedText(chart.steady.startSec),
          elapsedText(chart.steady.endSec),
          basis.selected,
        )}`
      : readingBase;

  const speed = report.speed_bands
    ? buildSpeedModel({
        bands: report.speed_bands,
        ranked,
        summary: report.summary,
        matched,
        criteria,
        anyNotSent: table.rows.some((r) => r.notSent > 0),
        split: sample === "passed",
      })
    : null;

  const setup = report.setup
    ? buildSetupModel({
        setup: report.setup,
        facts: facts.ok ? facts.setupSteps : [],
        open: parsed.success ? deriveLoadMode(parsed.data).loadModel === "open" : false,
        share: parsed.success ? parsed.data.setup_share : undefined,
        loadStarted: report.run.started_at !== null,
      })
    : null;

  const mix = mixPrintModel(report, table.rows);

  const stats = buildStatsModel({
    rows: table.rows,
    summary: report.summary,
    sample,
    hasTime,
  });

  const rawName = facts.ok ? facts.name : null;
  const name =
    (rawName && rawName.trim()) ||
    (a.fallbackScenarioName && a.fallbackScenarioName.trim()) ||
    D.titleFallbackName;
  const shortId = runShortLabel(run.id);
  const label = run.label?.trim() ? run.label : null;

  const nar = report.narrative;
  const can = (nar?.can_claim ?? []).map((c) => claimText(ko.narrative.can, c));
  const cannot = (nar?.cannot_claim ?? []).map((c) => claimText(ko.narrative.cannot, c));

  const stairKpis = report.stair ? stairKpiCards(report.stair) : null;
  const otherRows = otherCriteriaRows(matched, box, stepName, { cards: stairKpis === null });
  const stepLat = buildStepLatAppendix(report.windows, table.rows, t0, chart);
  return {
    title: D.title(name),
    shortId,
    createdDate: fmtDate(a.now),
    meta: {
      targets: targetSystems(facts.ok ? [...facts.setupSteps, ...facts.steps] : [], env),
      window: measuredWindow(run.started_at, run.ended_at, run.status),
      load: parsed.success ? loadConditionLine(parsed.data) : ko.print.fmt.noTarget,
      ident: label ? D.identLabeled(shortId, label) : shortId,
      latencyBasis: ko.latencyBasis.name[reportLatencyBasis(report)],
      connection: connectionLine(run.status, report),
      ...(basis ? { basis: basisLine(basis) } : {}),
      ...(basisOther !== null ? { basisOther } : {}),
      ...(report.setup && report.run.started_at !== null
        ? { setupNote: ko.report.setup.summaryLine }
        : {}),
      ...(sampleNote !== null ? { sampleNote } : {}),
    },
    sample,
    box,
    boxText: boxText(box),
    lines: summaryLines({
      status: run.status,
      message: run.message ?? null,
      startedMs: run.started_at,
      endedMs: run.ended_at,
      summary: report.summary,
      box,
      matched,
      ranked,
      rows: table.rows,
      windows: summaryWindows,
      t0,
      ...(scopeEndSec !== undefined ? { scopeEndSec } : {}),
      chart,
      stepName,
      statusRule,
      criteria,
      latency: hasTime,
      stairText: report.stair ? stairSummaryText(report.stair) : null,
    }),
    kpis: stairKpis ?? kpiCards(report.summary, matched, box, { latency: hasTime }),
    otherRows,
    table,
    ranked,
    legend: legendItems(table, ranked, statusRule),
    statusRule,
    callouts: buildCallouts(ranked, report.summary, statusRule),
    chart,
    latencyChart: buildLatencyChart(report.latency_by_second ?? [], t0, chart),
    readingLine,
    conditions: conditionsBox({
      profileRaw: report.run.profile,
      workerBreakdownLen: report.worker_breakdown?.length ?? 0,
      envCount: Object.keys(env).length,
    }),
    claims: can.length === 0 && cannot.length === 0 ? null : { can, cannot },
    glossary: buildGlossary(table, ranked, report.error_kinds, statusRule),
    stair: report.stair ?? null,
    speed,
    setup,
    mix,
    stats,
    sectionNo: sectionNumbers({
      mix: mix !== null,
      stats: stats !== null,
      setup: setup !== null,
      speed: speed !== null,
    }),
    stepLat,
    appendixNo: appendixNumbers({
      other: limitOtherRows(otherRows, "standard").truncated,
      stepLat: stepLat !== null,
    }),
  };
}

export type SectionNo = {
  mix: string | null;
  stats: string | null;
  setup: string | null;
  speed: string | null;
  chart: string;
  conditions: string;
  glossary: string;
};

/** 있는 절만 요청별 목표 → 통계 → 준비 → 속도 구간 → 그림 → 조건 → 용어 순서로 3부터 센다. */
export function sectionNumbers(a: {
  mix: boolean;
  stats: boolean;
  setup: boolean;
  speed: boolean;
}): SectionNo {
  const s = ko.print.section;
  let n = 3;
  const mix = a.mix ? s.mix(n++) : null;
  const stats = a.stats ? s.stats(n++) : null;
  const setup = a.setup ? s.setup(n++) : null;
  const speed = a.speed ? s.speed(n++) : null;
  return {
    mix,
    stats,
    setup,
    speed,
    chart: s.chart(n++),
    conditions: s.conditions(n++),
    glossary: s.glossary(n),
  };
}

// ── 블록 ──────────────────────────────────────────────────────────────────

export type Heights = Map<string, number>;

export const MEASURE_IDS = {
  tableTitle: "table:title",
  tableHeader: "table:header",
  appendixTitle: "appendix:title",
  appendixHeader: "appendix:header",
  rowId: (stepId: string): string => `row:${stepId}`,
  remainderId: (n: number): string => `table:remainder:${n}`,
  appendixRowId: (i: number): string => `appendix:row:${i}`,
  stairTitle: "stair:title",
  stairHeader: "stair:header",
  stairRowId: (i: number): string => `stair:row:${i}`,
  speedTitle: "speed:title",
  speedHeader: "speed:header",
  speedRowId: (key: string): string => `speed:row:${key}`,
  setupTitle: "setup:title",
  setupHeader: "setup:header",
  setupRowId: (stepId: string): string => `setup:row:${stepId}`,
  statsTitle: "stats:title",
  statsHeader: "stats:header",
  statsRowId: (i: number): string => `stats:row:${i}`,
  mixTitle: (table: MixTableId): string => `${table}:title`,
  mixHeader: (table: MixTableId): string => `${table}:header`,
  mixRowId: (table: MixTableId, i: number): string => `${table}:row:${i}`,
  stepLatTitle: "steplat:title",
  stepLatRowId: (i: number): string => `steplat:row:${i}`,
} as const;

const atom = (h: Heights, id: string): Block => ({
  kind: "atomic",
  id,
  heightMm: h.get(id) ?? 0,
});

const hasCallouts = (doc: PrintDoc): boolean =>
  doc.callouts.uncounted !== null || doc.callouts.unknown !== null;

/** 정지 줄(노랑) 또는 보류 줄(회색)이 있으면 `stair:stop` 블록 — 기록이 없으면 블록 없음. */
const hasStairStop = (doc: PrintDoc): boolean =>
  doc.stair !== null &&
  (doc.stair.auto_stop?.stop != null || suspendedLineText(doc.stair) !== null);

/** 요청별 목표와 실제 절의 블록. 요청 줄이 없으면 제목과 문장만. */
function mixBlocks({ model, charts, reasons }: MixPrintModel, h: Heights): Block[] {
  if (model.requests.length === 0) return [atom(h, "mix:only")];
  const table = (id: MixTableId, rows: number): Block => ({
    kind: "table",
    id,
    titleMm: h.get(MEASURE_IDS.mixTitle(id)) ?? 0,
    // 그림 줄에는 머리가 없다.
    headerMm: id === "mixcharts" ? 0 : (h.get(MEASURE_IDS.mixHeader(id)) ?? 0),
    rowsMm: Array.from({ length: rows }, (_, i) => h.get(MEASURE_IDS.mixRowId(id, i)) ?? 0),
  });
  const out = [table("mix", model.requests.length)];
  if (model.segments.length > 1) out.push(table("mixseg", model.segments.length));
  if (charts.length > 0) out.push(table("mixcharts", charts.length));
  if (reasons.length > 0) {
    out.push(table("mixwhy", reasons.length));
    if (reasonNotes(model, reasons).length > 0) out.push(atom(h, "mix:whynotes"));
  }
  return out;
}

export function standardBlocks(doc: PrintDoc, h: Heights): Block[] {
  const out: Block[] = [atom(h, "header"), atom(h, "verdict:full"), atom(h, "kpis")];
  if (doc.stair !== null) {
    if (hasStairStop(doc)) out.push(atom(h, "stair:stop"));
    out.push(atom(h, "stair:headline"), {
      kind: "table",
      id: "stair",
      titleMm: h.get(MEASURE_IDS.stairTitle) ?? 0,
      headerMm: h.get(MEASURE_IDS.stairHeader) ?? 0,
      rowsMm: doc.stair.steps.map((_, i) => h.get(MEASURE_IDS.stairRowId(i)) ?? 0),
    });
    if (discardWarningSteps(doc.stair).length > 0) {
      out.push(atom(h, "stair:warnings"));
    }
    out.push(atom(h, "stair:units"));
  }
  if (doc.otherRows.length > 0) out.push(atom(h, "other:standard"));
  out.push({
    kind: "table",
    id: "table",
    titleMm: h.get(MEASURE_IDS.tableTitle) ?? 0,
    headerMm: h.get(MEASURE_IDS.tableHeader) ?? 0,
    rowsMm: doc.table.rows.map((r) => h.get(MEASURE_IDS.rowId(r.stepId)) ?? 0),
  });
  out.push(atom(h, "legend:full"));
  if (hasCallouts(doc)) out.push(atom(h, "callouts:full"));
  if (doc.table.foldNotes.length > 0) out.push(atom(h, "notes:fold"));
  if (doc.table.scenarioUnreadable) out.push(atom(h, "notes:unreadable"));
  if (doc.table.kindsUnrecorded) out.push(atom(h, "notes:kindsUnrecorded"));
  if (doc.mix !== null) out.push(...mixBlocks(doc.mix, h));
  if (doc.stats !== null) {
    out.push({
      kind: "table",
      id: "stats",
      titleMm: h.get(MEASURE_IDS.statsTitle) ?? 0,
      headerMm: h.get(MEASURE_IDS.statsHeader) ?? 0,
      // 단계 행 + 마지막 「모든 단계」 행
      rowsMm: [...doc.stats.rows, doc.stats.total].map(
        (_, i) => h.get(MEASURE_IDS.statsRowId(i)) ?? 0,
      ),
    });
    if (doc.stats.cappedNote) out.push(atom(h, "stats:note"));
  }
  if (doc.setup !== null) {
    out.push({
      kind: "table",
      id: "setup",
      titleMm: h.get(MEASURE_IDS.setupTitle) ?? 0,
      headerMm: h.get(MEASURE_IDS.setupHeader) ?? 0,
      rowsMm: doc.setup.rows.map((r) => h.get(MEASURE_IDS.setupRowId(r.stepId)) ?? 0),
    });
    if (doc.setup.kindsLine !== null) out.push(atom(h, "setup:kinds"));
  }
  if (doc.speed !== null) {
    out.push(
      {
        kind: "table",
        id: "speed",
        titleMm: h.get(MEASURE_IDS.speedTitle) ?? 0,
        headerMm: h.get(MEASURE_IDS.speedHeader) ?? 0,
        rowsMm: doc.speed.rows.map((r) => h.get(MEASURE_IDS.speedRowId(r.key)) ?? 0),
      },
      atom(h, "speed:notes"),
    );
  }
  out.push(atom(h, "chart"));
  if (doc.latencyChart !== null) out.push(atom(h, "chart:latency"));
  out.push(atom(h, "conditions"), atom(h, "glossary"));
  if (limitOtherRows(doc.otherRows, "standard").truncated) {
    out.push({
      kind: "table",
      id: "appendix",
      titleMm: h.get(MEASURE_IDS.appendixTitle) ?? 0,
      headerMm: h.get(MEASURE_IDS.appendixHeader) ?? 0,
      rowsMm: doc.otherRows.map((_, i) => h.get(MEASURE_IDS.appendixRowId(i)) ?? 0),
    });
  }
  if (doc.stepLat !== null) {
    out.push({
      kind: "table",
      id: "steplat",
      titleMm: h.get(MEASURE_IDS.stepLatTitle) ?? 0,
      headerMm: 0,
      rowsMm: doc.stepLat.pairs.map((_, i) => h.get(MEASURE_IDS.stepLatRowId(i)) ?? 0),
    });
  }
  out.push(atom(h, "signature"));
  return out;
}

export function summaryRows(
  doc: PrintDoc,
  level: LadderLevel,
): { shown: RankedRow[]; remainderLine: string | null } {
  return selectTopRows(doc.ranked, summaryN(level));
}

const summaryN = (level: LadderLevel): number => (level >= 8 ? 4 : level >= 7 ? 6 : 8);

export function summaryBlocks(doc: PrintDoc, h: Heights, level: LadderLevel): Block[] {
  const out: Block[] = [
    atom(h, "header"),
    atom(h, level >= 6 ? "verdict:short" : "verdict:full"),
    atom(h, "kpis"),
  ];
  if (doc.stair !== null) {
    if (hasStairStop(doc)) out.push(atom(h, "stair:stop"));
    out.push(atom(h, "stair:headline:short"));
  }
  if (doc.mix !== null) out.push(atom(h, level >= 6 ? "mix:summary:short" : "mix:summary"));
  if (doc.otherRows.some((r) => r.judgement === "fail")) {
    out.push(atom(h, level >= 5 ? "other:line" : level >= 4 ? "other:summary1" : "other:summary3"));
  }
  const { shown, remainderLine } = summaryRows(doc, level);
  const rowsMm = shown.map((r) => h.get(MEASURE_IDS.rowId(r.stepId)) ?? 0);
  if (remainderLine !== null) rowsMm.push(h.get(MEASURE_IDS.remainderId(summaryN(level))) ?? 0);
  out.push({
    kind: "table",
    id: "table",
    titleMm: h.get(MEASURE_IDS.tableTitle) ?? 0,
    headerMm: h.get(MEASURE_IDS.tableHeader) ?? 0,
    rowsMm,
  });
  out.push(atom(h, level >= 2 ? "legend:short" : "legend:full"));
  if (hasCallouts(doc)) out.push(atom(h, level >= 3 ? "callouts:line" : "callouts:full"));
  if (level < 1 && doc.table.foldNotes.length > 0) out.push(atom(h, "notes:fold"));
  if (doc.table.scenarioUnreadable) out.push(atom(h, "notes:unreadable"));
  if (doc.table.kindsUnrecorded) out.push(atom(h, "notes:kindsUnrecorded"));
  return out;
}

// 렌더러가 쓰는 재수출(한 줄 문구 단일 소스).
export { calloutOneLine, otherCriteriaOneLine };
