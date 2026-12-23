// 요청별 목표 run의 동시 요청 상한 권장.
import { useCallback, useId, useMemo, useState } from "react";
import { useRunReport, useScenarioRuns, type MixPreviewState } from "../../../api/hooks";
import type { Report, Run } from "../../../api/schemas";
import { ko } from "../../../i18n/ko";
import { flattenHttpSteps, type Scenario } from "../../../scenario/model";
import { Button } from "../../Button";
import { HelpTip } from "../../HelpTip";
import { Callout } from "../../ui/Callout";
import { Input } from "../../ui/Input";
import {
  flowPasses,
  iterationHoldMs,
  pickLatestOpenRun,
  recommendMixSlots,
  recordedStepTimes,
} from "../sizing";
import { parseCell, pointLabel, visibleText, type MixDraft } from "./mixDraft";
import type { MixTable } from "./mixTable";
import { countText } from "./mixView";

const T = ko.mixRun;

/** 한 run의 동시 요청 상한(서버 검증과 같은 값). */
const MAX_IN_FLIGHT = 10_000;
/** 응답 시간 기록이 없는 요청. */
const UNKNOWN_MS = 1000;
/** 이보다 많으면 높이를 묶고 스크롤한다. */
const FREE_TIMES = 12;
/** 출처 글 — [고친 것이 없을 때, 있을 때]. */
const SOURCE_TEXT = {
  run: [T.slotTimesRun, T.slotTimesRunEdited],
  default: [T.slotTimesDefault, T.slotTimesDefaultEdited],
  failed: [T.slotTimesFailed, T.slotTimesFailedEdited],
  loading: [T.slotTimesLoading, T.slotTimesLoading],
} as const;

export type MixSlots = {
  need: { slots: number; point: number } | null;
  perStep: Map<string, number>; // 읽지 못하는 글자를 적은 스텝은 없다
  typed: Map<string, string>; // 사용자가 적은 글자
  /** 응답 시간의 출처. default = 쓸 run이 없음, failed = 읽지 못함. loading이면 `need`도 아직 임시다. */
  source: "run" | "default" | "loading" | "failed";
  setMs: (stepId: string, text: string) => void;
};

// eslint-disable-next-line react-refresh/only-export-components
export function useMixSlots({
  scenarioId,
  scenario,
  plan,
  workers,
  applyThink,
}: {
  scenarioId: string | undefined;
  scenario: Scenario | null;
  plan: MixPreviewState["plan"];
  workers: number;
  applyThink: boolean;
}): MixSlots {
  const [typed, setTyped] = useState<Map<string, string>>(() => new Map());
  const { source, times: recorded } = useRecordedTimes(scenarioId);
  const setMs = useCallback(
    (stepId: string, text: string) => setTyped((old) => new Map(old).set(stepId, text)),
    [],
  );
  const perStep = useMemo(() => {
    const times = new Map<string, number>();
    for (const { id } of flattenHttpSteps(scenario?.steps ?? [])) {
      const text = typed.get(id);
      const ms = text === undefined ? (recorded?.get(id) ?? UNKNOWN_MS) : readMs(text);
      if (ms !== null) times.set(id, ms);
    }
    return times;
  }, [scenario, typed, recorded]);
  const need = useMemo(() => {
    if (scenario === null || plan === null) return null;
    if (flattenHttpSteps(scenario.steps).some((s) => !perStep.has(s.id))) return null;
    const holds = flowPasses(scenario.steps).map((pass) =>
      iterationHoldMs(
        pass,
        perStep,
        UNKNOWN_MS,
        scenario.default_think_time,
        applyThink ? "max" : "none",
      ),
    );
    const starts = plan.points.map((p) => p.starts);
    return recommendMixSlots(starts, holds, workers);
  }, [scenario, plan, perStep, workers, applyThink]);
  return { need, perStep, typed, source, setMs };
}

function readMs(text: string): number | null {
  const { value } = parseCell(text, false);
  return value !== null && value >= 1 ? value : null;
}

/** 최근 도착률 run의 스텝별 응답 시간. `source`가 "run"일 때만 있다. */
function useRecordedTimes(scenarioId: string | undefined): {
  source: MixSlots["source"];
  times: Map<string, number> | null;
} {
  const runs = useScenarioRuns(scenarioId);
  // 읽은 값은 온전한 Run[]이지만 Zod의 중첩 default 때문에 타입이 넓다.
  const latest = useMemo(() => pickLatestOpenRun((runs.data?.runs ?? []) as Run[]), [runs.data]);
  const report = useRunReport(latest?.id, Boolean(latest), undefined, "all");
  const times = useMemo(
    () => (report.data === undefined ? null : recordedTimes(report.data)),
    [report.data],
  );
  if (scenarioId === undefined) return { source: "default", times: null };
  const waiting = runs.data === undefined ? runs : latest === null ? null : report;
  if (waiting === null || waiting.data !== undefined)
    return { source: times === null ? "default" : "run", times };
  // 네트워크가 없으면 요청이 오류 없이 멈춰 있다.
  const failed = waiting.isError || waiting.fetchStatus === "paused";
  return { source: failed ? "failed" : "loading", times: null };
}

function recordedTimes(report: Report): Map<string, number> | null {
  // 대상이 멈춰 있던 run의 응답 시간으로는 계산하지 않는다.
  const stalled = report.insights?.some(
    (i) => i.kind === "load_gen_saturated" && i.cause === "stall",
  );
  if (stalled) return null;
  // 응답 시간 칸은 1ms부터 받는다.
  return new Map([...recordedStepTimes(report.steps)].map(([id, ms]) => [id, Math.max(1, ms)]));
}

export function MixSlotHelper({
  slots,
  draft,
  table,
  fresh,
  onApply,
}: {
  slots: MixSlots;
  draft: MixDraft;
  table: MixTable;
  /** 지금 적은 값의 답으로 계산했는가. */
  fresh: boolean;
  onApply: (n: number) => void;
}) {
  const [open, setOpen] = useState(false);
  const listId = useId();
  const { need, typed } = slots;
  const steps = table.steps.filter((s) => s.uncounted !== "never");
  const invalid = steps.some((s) => typed.has(s.id) && !slots.perStep.has(s.id));
  const many = steps.length > FREE_TIMES;
  const loading = slots.source === "loading";
  const [untouched, edited] = SOURCE_TEXT[slots.source];
  const source = steps.some((s) => typed.has(s.id)) ? edited : untouched;
  return (
    <div className="rounded border border-slate-200 bg-slate-50 p-3 text-sm [overflow-wrap:anywhere] [word-break:keep-all]">
      <div className="flex items-center gap-1">
        <b className="font-semibold">{ko.slotSizing.title}</b>
        <HelpTip label={ko.slotSizing.helpLabel}>{ko.slotSizing.help}</HelpTip>
      </div>
      {need !== null && need.slots <= MAX_IN_FLIGHT && (
        <p className="mt-1.5 flex flex-wrap items-center gap-x-2 gap-y-1">
          <span>
            {T.slotsBefore} <b className="font-bold tabular-nums">{countText(need.slots)}</b>
            {T.slotsAfter}
          </span>
          <Button
            type="button"
            className="!px-2.5 !py-0.5"
            disabled={!fresh || loading}
            onClick={() => onApply(need.slots)}
          >
            {ko.slotSizing.apply}
          </Button>
          {draft.points.length > 1 && (
            <span className="min-w-0 text-xs text-slate-500">
              {T.slotsPoint(pointLabel(draft, need.point))}
            </span>
          )}
        </p>
      )}
      {need !== null && need.slots > MAX_IN_FLIGHT && !loading && (
        <Callout variant="warn" role="status" className="mt-1.5 px-3 py-2.5">
          {T.slotsOver(countText(need.slots), countText(MAX_IN_FLIGHT))}
        </Callout>
      )}
      {need === null && !invalid && <p className="mt-1.5 text-slate-600">{T.slotsUnknown}</p>}
      <p className="mt-1.5 text-xs text-slate-500">{T.slotsNote}</p>
      <p className="mt-1.5">
        <button
          type="button"
          aria-expanded={open}
          aria-controls={open ? listId : undefined}
          onClick={() => setOpen(!open)}
          className="text-left text-slate-600"
        >
          <span aria-hidden="true">{open ? "▾" : "▸"} </span>
          {T.slotTimes}
        </button>{" "}
        <span className="text-xs text-slate-500">{source}</span>
      </p>
      {invalid && (
        <p id={`${listId}-error`} role="alert" className="mt-1.5 text-xs text-red-700">
          {T.slotTimeInvalid}
        </p>
      )}
      {open && (
        <div
          id={listId}
          className={`mt-2 flex flex-wrap gap-x-[18px] gap-y-2 ${many ? "max-h-60 overflow-y-auto p-0.5" : ""}`}
        >
          {steps.map((s) => {
            const bad = typed.has(s.id) && !slots.perStep.has(s.id);
            const name = visibleText(s.name);
            return (
              <label key={s.id} className="flex max-w-full items-center gap-1.5 text-[13px]">
                <span title={`${s.method} ${s.url}`} className="min-w-0">
                  {name}
                </span>
                <span className="flex flex-none items-center gap-1.5">
                  <Input
                    numeric
                    compact
                    inputMode="numeric"
                    aria-label={T.slotTimeLabel(name)}
                    aria-invalid={bad || undefined}
                    aria-describedby={bad ? `${listId}-error` : undefined}
                    value={typed.get(s.id) ?? String(slots.perStep.get(s.id) ?? UNKNOWN_MS)}
                    onChange={(e) => slots.setMs(s.id, e.target.value)}
                    className="!w-[78px] text-right"
                  />
                  ms
                </span>
              </label>
            );
          })}
        </div>
      )}
    </div>
  );
}
