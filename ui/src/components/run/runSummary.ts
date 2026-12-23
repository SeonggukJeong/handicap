import { loadModelErrors, steadyPlan, type LoadModelState } from "./loadModel";
import { peakStageTarget } from "./sizing";
import type { MixPreviewState } from "../../api/hooks";
import { ko } from "../../i18n/ko";
import { formatDurationKo } from "../../i18n/duration";
import { draftToStairConfig, stairSummary } from "./stair";
import { draftFromMix, pointLabel, pointRates, type MixDraft } from "./mix/mixDraft";
import { mixSeries, overshoot, thinned } from "./mix/mixPlan";
import type { MixSlots } from "./mix/MixSlotHelper";
import { countText, rateText } from "./mix/mixView";
import { drawnSeconds } from "./mix/useMixCursor";

/** 바닥 줄의 작은 꺾은선이 쓰는 가로 칸(px). */
const LINE_COLUMNS = 56;

export type SummarySegment = { text: string; bold?: boolean };

function fmtTime(sec: number): string | null {
  if (!Number.isFinite(sec) || sec <= 0) return null;
  const s = Math.round(sec);
  if (s < 60) return `${s}초`;
  const m = Math.floor(s / 60),
    r = s % 60;
  return r ? `${m}분 ${r}초` : `${m}분`;
}

type RunSummary = {
  main: SummarySegment[];
  sub: string;
  tone: "ok" | "warn";
  curve: boolean;
  /** 실행은 되지만 적은 것과 다르게 나갈 수 있는 점 — 노란 줄. */
  notes: string[];
};

export type MixSummaryInput = {
  /** 화면의 초안 — 답의 시점 번호는 이 초안의 열 번호다. */
  draft: MixDraft | null;
  preview: MixPreviewState;
  slots?: MixSlots;
};

/** 요청 줄의 합. 요청 줄이 없으면(시작 횟수로만 적는 시나리오) 모든 줄의 합. */
function mainSum(d: MixDraft): { requests: boolean; of: (perRow: number[]) => number } {
  const isRequest = d.rows.map((r) => r.kind === "steps");
  const requests = isRequest.includes(true);
  return {
    requests,
    of: (perRow) => perRow.reduce((sum, v, k) => (!requests || isRequest[k] ? sum + v : sum), 0),
  };
}

const sentRates = (d: MixDraft, plan: MixPreviewState["plan"]): number[][] =>
  plan === null ? d.points.map((_, i) => pointRates(d, i)) : plan.points.map((p) => p.actual);

/** 바닥 줄의 작은 꺾은선 — 나갈 합(답이 없으면 적은 합). */
export function mixLinePoints(
  d: MixDraft,
  plan: MixPreviewState["plan"],
): { t: number; y: number }[] {
  const { of } = mainSum(d);
  const { rounds } = drawnSeconds(d);
  return thinned(mixSeries(d, sentRates(d, plan)), rounds, LINE_COLUMNS, of).map((p) => ({
    t: p.t,
    y: of(p.v),
  }));
}

function mixSummary(s: LoadModelState, mix: MixSummaryInput | undefined): RunSummary {
  const T = ko.mixRun;
  if (s.requestMix === null)
    return { main: [{ text: T.summaryInvalid }], sub: "", tone: "warn", curve: false, notes: [] };
  const d = mix?.draft ?? draftFromMix(s.requestMix);
  const plan = mix?.preview.plan ?? null;
  const { requests, of } = mainSum(d);
  const rates = sentRates(d, plan);
  const peak = Math.max(...rates.map(of));
  const { cycle, rounds } = drawnSeconds(d);
  const series = mixSeries(d, rates);
  const sent =
    plan !== null
      ? of(plan.expected_requests)
      : rounds *
        series
          .slice(1)
          .reduce((n, b, i) => n + ((b.t - series[i].t) * (of(b.v) + of(series[i].v))) / 2, 0);

  const notes: string[] = [];
  const one = d.points.length === 1;
  if (plan !== null) {
    const short = plan.points.filter((p) => p.problem !== undefined).length;
    if (short > 0) notes.push(T.summaryCannotSend(one ? null : short));
    const more = overshoot(plan, d);
    if (more !== null)
      notes.push(
        T.overshoot(
          one ? null : pointLabel(d, more.point),
          rateText(more.written),
          rateText(more.actual),
          more.written > 0 ? rateText(more.actual / more.written) : null,
        ),
      );
  }
  const slots = mix?.slots;
  // 응답 시간을 읽는 동안의 권장값은 임시다.
  if (
    slots?.need &&
    slots.source !== "loading" &&
    !loadModelErrors(s).maxInFlightInvalid &&
    slots.need.slots > Number(s.maxInFlight)
  )
    notes.push(T.summarySlotsLow(countText(slots.need.slots)));

  const K = ko.runSummary;
  const peakText = requests ? K.peakRps(rateText(peak)) : K.peakStarts(rateText(peak));
  const total = requests ? T.summaryRequests(countText(sent)) : T.summaryStarts(countText(sent));
  return {
    main: [
      {
        text: `${K.requestMix} · ${peakText} · ${formatDurationKo(cycle * rounds)}`,
        bold: true,
      },
    ],
    sub: `${total} · ${ko.runDialog.summaryOpenSub(s.maxInFlight)}`,
    tone: "ok",
    curve: false,
    notes,
  };
}

/** `mix`는 요청별에서만 쓴다 — 없거나 답이 없으면 적은 값으로 적는다. */
export function runSummary(s: LoadModelState, mix?: MixSummaryInput): RunSummary {
  if (s.loadModel === "open" && s.rateMode === "mix") return mixSummary(s, mix);
  return { ...plainSummary(s), notes: [] };
}

function plainSummary(s: LoadModelState): Omit<RunSummary, "notes"> {
  if (s.rateMode === "stair") {
    const cfg = draftToStairConfig(s.stair);
    if (!cfg)
      return { main: [{ text: ko.runDialog.summaryInvalid }], sub: "", tone: "warn", curve: true };
    const sm = stairSummary(cfg);
    return {
      main: ko.loadModel.stairSummary(
        sm.steps,
        formatDurationKo(sm.totalSeconds),
        sm.measureSeconds,
      ),
      sub: ko.runDialog.summaryOpenSub(s.maxInFlight),
      tone: "ok",
      curve: true,
    };
  }
  if (s.rateMode === "curve") {
    const valid = s.stages
      .map((x) => ({ t: Number(x.target), d: Number(x.duration_seconds) }))
      .filter((x) => Number.isFinite(x.t) && Number.isFinite(x.d) && x.d > 0);
    const peak = peakStageTarget(s.stages);
    if (valid.length === 0 || peak == null)
      return { main: [{ text: ko.runDialog.summaryInvalid }], sub: "", tone: "warn", curve: true };
    const total = valid.reduce((a, x) => a + x.d, 0);
    const main =
      s.loadModel === "closed"
        ? ko.runDialog.summaryCurveVu(peak)
        : ko.runDialog.summaryCurveRps(peak);
    return {
      main,
      sub: ko.runDialog.summaryCurveSub(total, valid.length),
      tone: "ok",
      curve: true,
    };
  }
  if (s.loadModel === "closed") {
    const time = fmtTime(s.duration);
    if (!(s.vus >= 1) || !time)
      return {
        main: [{ text: ko.runDialog.summaryInvalid }],
        sub: ko.runDialog.summaryWarnClosedSub,
        tone: "warn",
        curve: false,
      };
    return {
      main: ko.runDialog.summaryClosed(s.vus, time),
      sub: ko.runDialog.summaryRampUp(s.rampUp),
      tone: "ok",
      curve: false,
    };
  }
  const rps = Number(s.targetRps),
    time = fmtTime(s.duration);
  if (!(rps >= 1) || !time)
    return {
      main: [{ text: ko.runDialog.summaryInvalid }],
      sub: ko.runDialog.summaryWarnOpenSub,
      tone: "warn",
      curve: false,
    };
  // 상승이 있으면 상승 구간은 0에서 목표까지 선형이라 그 구간 반복 수는 목표 × 상승 ÷ 2.
  const plan = steadyPlan(s);
  const ramp = plan.kind === "send" ? plan.steady.ramp_seconds : 0;
  const seconds = Math.round(s.duration);
  const total = Math.round(rps * (seconds - ramp) + (rps * ramp) / 2).toLocaleString("ko");
  return {
    main: ko.runDialog.summaryOpen(rps, total, time),
    sub: ko.runDialog.summaryOpenSub(s.maxInFlight),
    tone: "ok",
    curve: false,
  };
}
