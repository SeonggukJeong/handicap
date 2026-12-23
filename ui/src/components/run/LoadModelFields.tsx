import {
  useId,
  useMemo,
  useState,
  type Dispatch,
  type ReactNode,
  type SetStateAction,
} from "react";
import { isWholeSeconds, steadyPlan, type LoadModelErrors, type LoadModelState } from "./loadModel";
import { LOAD_SHAPES } from "./loadShapes";
import { StageCurvePreview } from "./StageCurvePreview";
import { ko } from "../../i18n/ko";
import { HelpTip } from "../HelpTip";
import { Field } from "../ui/Field";
import { Input } from "../ui/Input";
import { VuSizingHelper } from "./VuSizingHelper";
import { SlotSizingHelper } from "./SlotSizingHelper";
import { WorkerSizingHelper } from "./WorkerSizingHelper";
import { iterationRequestRange, peakStageTarget, sizePresetsFor, targetRpsValid } from "./sizing";
import type { ClosedRunAnchor } from "./VuSizingHelper";
import { formatDurationKo } from "../../i18n/duration";
import type { Scenario } from "../../scenario/model";
import { openLoopWarnings, type OpenLoopWarning } from "./openLoopChecks";
import { Segmented } from "../ui/Segmented";
import { StairFields } from "./StairFields";
import { parseTargets, stairErrors, STAIR_DEFAULTS, type StairDraft } from "./stair";
import type { MixPreviewState } from "../../api/hooks";
import { MixChart } from "./mix/MixChart";
import { MixFlows } from "./mix/MixFlows";
import { MixSlotHelper, type MixSlots } from "./mix/MixSlotHelper";
import { RequestMixEditor } from "./mix/RequestMixEditor";
import { useMixCursor } from "./mix/useMixCursor";
import type { MixForm } from "./mix/useMixForm";

export type MixFields = {
  form: MixForm;
  preview: MixPreviewState;
  scenario: Scenario | null;
  slots?: MixSlots; // 없으면 상한 칸 옆의 도우미를 그리지 않는다
  errorNote?: string; // 오류 상자 바로 아래의 한 줄
};

type StageRow = { target: string; duration_seconds: string };

type Props = {
  // 준비 스텝 횟수 줄(RunDialog 전용 — ScheduleForm 미전달=미렌더). 세 자리에 그린다.
  setupLine?: ReactNode;
  loadModel: "closed" | "open";
  setLoadModel: (m: "closed" | "open") => void;
  rateMode: LoadModelState["rateMode"];
  setRateMode: (m: LoadModelState["rateMode"]) => void;
  vus: number;
  setVus: (n: number) => void;
  duration: number;
  setDuration: (n: number) => void;
  rampUp: number;
  setRampUp: (n: number) => void;
  rampOpen: number;
  setRampOpen: (n: number) => void;
  discard: number;
  setDiscard: (n: number) => void;
  targetRps: string;
  setTargetRps: (s: string) => void;
  maxInFlight: string;
  setMaxInFlight: (s: string) => void;
  stages: StageRow[];
  // 「계단」 탭 입력 draft. 둘 다 전달될 때만 계단 입력 블록을 렌더(RunDialog·ScheduleForm 공통).
  stair?: StairDraft;
  setStair?: (s: StairDraft) => void;
  setStages: Dispatch<SetStateAction<StageRow[]>>;
  rampDown: "graceful" | "immediate";
  setRampDown: (m: "graceful" | "immediate") => void;
  // graceful ramp-down 상한(초, §B9) — graceful일 때만 렌더(immediate엔 의미 없음).
  gracefulCap: string;
  setGracefulCap: (v: string) => void;
  errs: LoadModelErrors;
  // 닫힌 루프 사이징 헬퍼(RunDialog 전용 — ScheduleForm은 미전달, §3.1).
  // model Scenario(steps 보유)지 api Scenario 아님.
  sizingScenarioId?: string;
  sizingScenario?: Scenario | null;
  sizingEnv?: Record<string, string>;
  onApplyVus?: (n: number) => void;
  // "빠른 입력" 크기 칩 상대배수 사이징(Option C, RunDialog 전용 — ScheduleForm 미전달=undefined
  // →기존 고정 3개). RunDialog가 usePriorClosedRunAnchor로 계산해 내려준다.
  sizePresetAnchor?: ClosedRunAnchor | null;
  // 열린 루프 슬롯 사이징 힌트(RunDialog 전용 — ScheduleForm 미전달). open+fixed에서만.
  onApplyMaxInFlight?: (n: number) => void;
  // worker_count 사이징 헬퍼(RunDialog 전용 — ScheduleForm 미전달). open 모드에서만.
  onApplyWorkerCount?: (n: number) => void;
  // worker_count(open 전용 fan-out 노브) — RunDialog 전용. setWorkerCount 부재 = 미렌더
  // (ScheduleForm은 state로 round-trip만 하고 입력은 안 띄운다, spec §4.1).
  workerCount?: string;
  setWorkerCount?: (s: string) => void;
  // ② inert max_in_flight 판정용(RunDialog http_timeout). 미전달(ScheduleForm) → ② 미발생.
  httpTimeout?: number;
  // pool 모드 신호(RunDialog pool.data?.pool_mode). true → 두 경고 모두 suppress(R13).
  poolMode?: boolean;
  // open-loop think 무시 토글(RunDialog 전용 — ScheduleForm 미전달=미렌더). open 전체(fixed+curve).
  applyScenarioThink?: boolean;
  onApplyScenarioThinkChange?: (b: boolean) => void;
  scenarioHasThink?: boolean;
  // RunDialog 재구성 게이트 props (모두 optional → 미전달 시 ScheduleForm byte-identical, R12).
  simpleMode?: boolean; // 프로파일/곡선/rampDown/워커/경고 숨김 — 주 수치·크기 chips·사이징 헬퍼 유지
  loadModelTiles?: boolean; // 부하 모델 라디오 → 타일(button[role=radio]) 전환
  numeric?: boolean; // 주 수치 Input + raw curve/worker input에 tabular-nums 추가
  // 요청별 목표. 없으면 「요청별」을 고를 수 없고, 이미 그 방식이면 상한 칸까지만 그린다.
  mix?: MixFields;
  // 부하 모델·프로파일을 고르는 칸 바로 아래의 안내.
  notice?: ReactNode;
};

function MixEditor({ form, preview, scenario, errorNote }: MixFields) {
  const cursor = useMixCursor();
  const { draft, table } = form;
  return (
    <RequestMixEditor
      form={form}
      preview={preview}
      chart={<MixChart form={form} preview={preview} cursor={cursor} />}
      errorNote={errorNote}
    >
      {scenario !== null && draft !== null && table !== null && (
        <MixFlows
          scenario={scenario}
          draft={draft}
          table={table}
          preview={preview}
          cursor={cursor}
        />
      )}
    </RequestMixEditor>
  );
}

const INPUT =
  "mt-1 block w-full rounded-md border border-slate-300 px-2 py-1 focus:border-accent-500 focus:outline-none focus:ring-2 focus:ring-accent-500/30";

export function LoadModelFields({
  loadModel,
  setLoadModel,
  rateMode,
  setRateMode,
  vus,
  setVus,
  duration,
  setDuration,
  rampUp,
  setRampUp,
  rampOpen,
  setRampOpen,
  discard,
  setDiscard,
  targetRps,
  setTargetRps,
  maxInFlight,
  setMaxInFlight,
  stages,
  stair,
  setStair,
  setStages,
  rampDown,
  setRampDown,
  gracefulCap,
  setGracefulCap,
  errs,
  sizingScenarioId,
  sizingScenario,
  sizingEnv,
  onApplyVus,
  sizePresetAnchor,
  onApplyMaxInFlight,
  onApplyWorkerCount,
  workerCount,
  setWorkerCount,
  httpTimeout,
  poolMode,
  applyScenarioThink,
  onApplyScenarioThinkChange,
  scenarioHasThink,
  simpleMode,
  setupLine,
  loadModelTiles,
  numeric,
  mix,
  notice,
}: Props) {
  const ids = {
    vus: useId(),
    durationClosed: useId(),
    rampUp: useId(),
    rampOpen: useId(),
    discardClosed: useId(),
    discardOpen: useId(),
    discardHint: useId(),
    steadyLine: useId(),
    targetRps: useId(),
    durationOpen: useId(),
    maxInFlight: useId(),
    maxInFlightHint: useId(),
    workerCount: useId(),
    gracefulCap: useId(),
    loadModelClosed: useId(),
    loadModelOpen: useId(),
  };
  // worker_count 접이식 disclosure — 기본 접힘, 시드된 값(>1)이면 자동 펼침
  // (ui-optional-sections-collapsible 이디엄). 무조건 호출 hook(모드 분기 위).
  const [workerOpen, setWorkerOpen] = useState(() => Number(workerCount ?? "1") > 1);

  // open+curve 슬롯 힌트의 기준 = 최고 단계 목표(peak). stages는 문자열 드래프트라
  // 유효 정수만 후보(peakStageTarget). 없으면 "" → 헬퍼가 needTargetCurve 표시.
  const peakStr = useMemo(() => {
    const p = peakStageTarget(stages);
    return p != null ? String(p) : "";
  }, [stages]);

  // open+stair의 기준 = 최대 목표(유효한 목록일 때만; 아니면 "" → 헬퍼가 안내).
  const stairTargets = useMemo(() => {
    const t = parseTargets((stair ?? STAIR_DEFAULTS).targets);
    return t.ok ? t.values : [];
  }, [stair]);
  const stairPeakStr = stairTargets.length > 0 ? String(Math.max(...stairTargets)) : "";
  const peakOrStairStr = rateMode === "stair" ? stairPeakStr : peakStr;

  // 고정 모드의 상승·버림이 서버 steady로 어떻게 나가는지 한 줄로 알린다(간단 모드에서도 그린다).
  const plan = steadyPlan({ loadModel, rateMode, duration, rampUp, rampOpen, discard, targetRps });
  const modeRamp = loadModel === "open" ? rampOpen : rampUp;
  // VU 고정에서 상승이 실행 시간보다 길면 칸 바로 아래 줄(ko.validation.rampUp)이 같은 원인을 말한다.
  const rampOverDuration = loadModel === "closed" && rateMode === "fixed" && errs.rampInvalid;
  const errReason =
    errs.steadyInvalid && plan.kind === "error" && !rampOverDuration ? plan.reason : null;
  const rampFlag =
    errReason === "not_whole_seconds"
      ? !isWholeSeconds(modeRamp)
      : errReason !== null && errReason !== "discard_too_long";
  const discardFlag =
    errReason === "not_whole_seconds"
      ? !isWholeSeconds(discard)
      : errReason !== null && errReason !== "ramp_too_long";
  const joinIds = (...parts: (string | false | undefined)[]) =>
    parts.filter(Boolean).join(" ") || undefined;
  const discardHint = modeRamp > 0 && discard === 0 ? ko.loadModel.discardRecommend : undefined;
  const steadyLine = (
    <>
      {plan.kind === "send" && (
        <p className="mb-3 text-sm text-slate-600">
          {ko.loadModel.steadySummary(
            plan.steady.ramp_seconds,
            plan.steady.hold_seconds,
            plan.steady.hold_seconds - plan.steady.discard_seconds,
          )}
        </p>
      )}
      {plan.kind === "fallback" && !rampOverDuration && (
        <p id={ids.steadyLine} role="status" className="mb-3 text-sm text-amber-800">
          {ko.loadModel.steadyFallback} — {ko.loadModel.steadyReason[plan.reason]}
        </p>
      )}
      {errReason !== null && (
        <p id={ids.steadyLine} role="alert" className="mb-3 text-sm text-red-600">
          {ko.loadModel.steadyError(ko.loadModel.steadyReason[errReason])}
        </p>
      )}
    </>
  );

  // 환산 힌트: 도착률(반복/초) → 초당 요청 수 범위. scenario 없으면(ScheduleForm) 미렌더.
  const reqRange = useMemo(
    () => (sizingScenario ? iterationRequestRange(sizingScenario.steps) : null),
    [sizingScenario],
  );
  const reqConversion = (rate: number | null, peak: boolean): string | null => {
    if (rate == null || !targetRpsValid(rate) || !reqRange || reqRange.max <= 0) return null;
    const lo = (rate * reqRange.min).toLocaleString();
    const hi = (rate * reqRange.max).toLocaleString();
    if (reqRange.min === reqRange.max)
      return peak ? ko.loadModel.reqPerSecPeakApprox(hi) : ko.loadModel.reqPerSecApprox(hi);
    return peak
      ? ko.loadModel.reqPerSecPeakApproxRange(lo, hi)
      : ko.loadModel.reqPerSecApproxRange(lo, hi);
  };

  // open-loop 구조 경고(순수·결정적). poolMode/closed/W>1 등 게이트는 openLoopWarnings 내부.
  const openLoopWarns = useMemo(
    () =>
      openLoopWarnings({
        loadModel,
        rateMode,
        targetRps,
        maxInFlight,
        stages,
        stairTargets,
        workerCount,
        httpTimeoutSeconds: httpTimeout,
        scenario: sizingScenario ?? null,
        poolMode,
      }),
    [
      loadModel,
      rateMode,
      targetRps,
      maxInFlight,
      stages,
      stairTargets,
      workerCount,
      httpTimeout,
      sizingScenario,
      poolMode,
    ],
  );
  // 판별 union 좁히기: 평범한 `=== ` 화살표는 `find`가 narrow 못 함(strict tsc) → 타입가드 술어 필수.
  const idleWarn = openLoopWarns.find(
    (w): w is Extract<OpenLoopWarning, { kind: "idle_workers" }> => w.kind === "idle_workers",
  );
  const inertWarn = openLoopWarns.find(
    (w): w is Extract<OpenLoopWarning, { kind: "inert_slots" }> => w.kind === "inert_slots",
  );

  // 계단·요청별은 open-loop 전용 — closed로 가면 고정으로 되돌려 closed 쪽 토글에 선택 없음 상태가 남지 않게.
  const pickLoadModel = (m: "closed" | "open") => {
    if (m === "closed" && (rateMode === "stair" || rateMode === "mix")) setRateMode("fixed");
    setLoadModel(m);
  };

  // 최대 동시 요청 칸 — open-loop 네 방식 공통, 1개
  const capField = (
    <>
      <div className="max-w-xs">
        <Field
          label={ko.loadModel.maxInFlight}
          htmlFor={ids.maxInFlight}
          help={<HelpTip label="max in-flight 설명">{ko.glossary.maxInFlight}</HelpTip>}
          hint={ko.loadModel.maxInFlightHint}
          hintId={ids.maxInFlightHint}
        >
          <Input
            id={ids.maxInFlight}
            type="number"
            min={1}
            max={10000}
            value={maxInFlight}
            onChange={(e) => setMaxInFlight(e.target.value)}
            aria-invalid={errs.maxInFlightInvalid}
            aria-describedby={
              errs.maxInFlightInvalid
                ? `max-in-flight-error ${ids.maxInFlightHint}`
                : ids.maxInFlightHint
            }
            numeric={numeric}
          />
        </Field>
      </div>
      {errs.maxInFlightInvalid && (
        <p id="max-in-flight-error" className="mb-3 text-red-600 text-sm">
          {ko.validation.maxInFlight}
        </p>
      )}
    </>
  );
  const mixHelper =
    rateMode === "mix" &&
    mix?.slots !== undefined &&
    mix.form.draft !== null &&
    mix.form.table !== null &&
    onApplyMaxInFlight !== undefined ? (
      <MixSlotHelper
        slots={mix.slots}
        draft={mix.form.draft}
        table={mix.form.table}
        fresh={mix.preview.fresh}
        onApply={onApplyMaxInFlight}
      />
    ) : null;

  // 곡선 에디터 블록 — open+curve / closed+curve 공유, 라벨만 모드 분기
  const curveEditor = (
    <div className="mb-3">
      <label className="block text-sm mb-2">
        <span className="text-slate-600">부하 모양</span>
        <select
          aria-label="부하 모양"
          defaultValue=""
          onChange={(e) => {
            const shape = LOAD_SHAPES.find((s) => s.id === e.target.value);
            if (shape) {
              setStages(
                shape.stages.map((s) => ({
                  target: String(s.target),
                  duration_seconds: String(s.duration_seconds),
                })),
              );
            }
          }}
          className={INPUT}
        >
          <option value="">직접 입력</option>
          {LOAD_SHAPES.map((s) => (
            <option key={s.id} value={s.id}>
              {s.label}
            </option>
          ))}
        </select>
      </label>
      <p className="text-xs text-slate-500 mb-1">
        {loadModel === "closed" ? ko.loadModel.curveHintVu : ko.loadModel.curveHintRps}
      </p>
      <p className="text-xs text-slate-500 mb-2">이 단계가 지속되는 시간(초)</p>
      {stages.map((s, i) => (
        <div key={i} className="flex items-end gap-2 mb-2">
          <label className="block text-sm flex-1 min-w-0">
            <span className="text-slate-600">
              {loadModel === "closed" ? ko.loadModel.curveTargetVu : ko.loadModel.curveTargetRps}
            </span>
            <input
              type="number"
              min={0}
              max={1000000}
              aria-label={ko.loadModelFields.stageTargetAria(i)}
              value={s.target}
              onChange={(e) =>
                setStages((prev) =>
                  prev.map((r, j) => (j === i ? { ...r, target: e.target.value } : r)),
                )
              }
              className={numeric ? `${INPUT} tabular-nums` : INPUT}
            />
          </label>
          <label className="block text-sm flex-1 min-w-0">
            <span className="text-slate-600">지속(s)</span>
            <input
              type="number"
              min={1}
              aria-label={ko.loadModelFields.stageDurationAria(i)}
              value={s.duration_seconds}
              onChange={(e) =>
                setStages((prev) =>
                  prev.map((r, j) => (j === i ? { ...r, duration_seconds: e.target.value } : r)),
                )
              }
              className={numeric ? `${INPUT} tabular-nums` : INPUT}
            />
          </label>
          <button
            type="button"
            aria-label={ko.loadModelFields.removeStageAria(i)}
            disabled={stages.length <= 1}
            onClick={() => setStages((prev) => prev.filter((_, j) => j !== i))}
            className="shrink-0 px-2 py-1 text-slate-500 hover:text-red-600 disabled:opacity-30"
          >
            ×
          </button>
        </div>
      ))}
      <div className="flex items-center">
        <button
          type="button"
          onClick={() => setStages((prev) => [...prev, { target: "100", duration_seconds: "30" }])}
          className="text-sm text-accent-600 hover:underline"
        >
          + 단계 추가
        </button>
        <span className="ml-3 text-xs text-slate-500">
          총 길이: {stages.reduce((a, s) => a + (Number(s.duration_seconds) || 0), 0)}s
        </span>
      </div>
      {errs.stagesInvalid && (
        <p role="alert" className="mt-2 text-red-600 text-sm">
          각 단계는 목표 0–1,000,000 · 지속 ≥1초, 최소 한 단계의 목표 &gt; 0 이어야 합니다
        </p>
      )}
      {(() => {
        const previewStages = stages
          .map((s) => ({
            target: Number(s.target),
            duration_seconds: Number(s.duration_seconds),
          }))
          .filter(
            (s) =>
              Number.isFinite(s.target) &&
              Number.isFinite(s.duration_seconds) &&
              s.duration_seconds > 0,
          );
        return previewStages.length > 0 ? (
          <div className="mt-2">
            <span className="text-xs text-slate-500">미리보기</span>
            <div
              className="h-32"
              role="img"
              aria-label={
                loadModel === "closed"
                  ? ko.loadModel.curvePreviewAriaVu
                  : ko.loadModel.curvePreviewAriaRps
              }
            >
              <StageCurvePreview
                stages={previewStages}
                unit={loadModel === "closed" ? " VU" : undefined}
              />
            </div>
          </div>
        ) : null;
      })()}
    </div>
  );
  const rateProfileTip = <HelpTip label="프로파일 설명">{ko.glossary.rateProfile}</HelpTip>;

  return (
    <>
      {/* 1차 축: 부하 모델 */}
      <fieldset className="mb-3">
        <legend className="sr-only">부하 모델</legend>
        {loadModelTiles ? (
          /* 타일 모드 — button[role=radio] accessible name = tileClosedTitle/tileOpenTitle + desc.
             HelpTip은 타일 button 바깥 형제 — 버튼 안에 넣으면 중첩 button + accname 오염 (U3).
             공유 closedLoop/openLoop 키는 라디오 분기(:336,:349)에 그대로 — ScheduleForm 보존(R2). */
          <div className="grid grid-cols-2 gap-3">
            {/* closed 타일 — div + sr-only native radio + stretched label(after:content-[''])
               HelpTip은 제목 옆 형제(라벨 밖)라 accname 비오염, relative z-10 래퍼로 오버레이 위. */}
            <div
              className={`relative flex items-start gap-3 rounded-lg border p-3 ${
                loadModel === "closed"
                  ? "border-accent-500 bg-accent-50"
                  : "border-slate-200 hover:border-slate-300"
              }`}
            >
              <input
                type="radio"
                name="load-model"
                id={ids.loadModelClosed}
                className="sr-only"
                checked={loadModel === "closed"}
                onChange={() => pickLoadModel("closed")}
              />
              <span
                aria-hidden="true"
                className={`mt-0.5 h-3.5 w-3.5 shrink-0 rounded-full border ${
                  loadModel === "closed" ? "border-accent-500 bg-accent-500" : "border-slate-300"
                }`}
              />
              <span className="flex flex-col min-w-0">
                <span className="flex items-center gap-1">
                  <label
                    htmlFor={ids.loadModelClosed}
                    className="font-semibold cursor-pointer after:content-[''] after:absolute after:inset-0"
                  >
                    {ko.loadModel.tileClosedTitle}
                  </label>
                  <span className="relative z-10">
                    <HelpTip label="closed-loop 설명">{ko.glossary.closedLoop}</HelpTip>
                  </span>
                </span>
                <span className="text-xs text-slate-500">{ko.loadModel.tileClosedDesc}</span>
              </span>
            </div>
            {/* open 타일 */}
            <div
              className={`relative flex items-start gap-3 rounded-lg border p-3 ${
                loadModel === "open"
                  ? "border-accent-500 bg-accent-50"
                  : "border-slate-200 hover:border-slate-300"
              }`}
            >
              <input
                type="radio"
                name="load-model"
                id={ids.loadModelOpen}
                className="sr-only"
                checked={loadModel === "open"}
                onChange={() => pickLoadModel("open")}
              />
              <span
                aria-hidden="true"
                className={`mt-0.5 h-3.5 w-3.5 shrink-0 rounded-full border ${
                  loadModel === "open" ? "border-accent-500 bg-accent-500" : "border-slate-300"
                }`}
              />
              <span className="flex flex-col min-w-0">
                <span className="flex items-center gap-1">
                  <label
                    htmlFor={ids.loadModelOpen}
                    className="font-semibold cursor-pointer after:content-[''] after:absolute after:inset-0"
                  >
                    {ko.loadModel.tileOpenTitle}
                  </label>
                  <span className="relative z-10">
                    <HelpTip label="open-loop 설명">{ko.glossary.openLoop}</HelpTip>
                  </span>
                </span>
                <span className="text-xs text-slate-500">{ko.loadModel.tileOpenDesc}</span>
              </span>
            </div>
          </div>
        ) : (
          /* 기존 라디오 모드 — ScheduleForm(RunDialog는 타일 모드) */
          <div className="flex items-center gap-4">
            <span className="flex items-center">
              <label className="flex items-center gap-1 text-sm cursor-pointer">
                <input
                  type="radio"
                  name="load-model"
                  value="closed"
                  checked={loadModel === "closed"}
                  onChange={() => {
                    pickLoadModel("closed");
                  }}
                />
                {ko.loadModel.closedLoop}
              </label>
              <HelpTip label="closed-loop 설명">{ko.glossary.closedLoop}</HelpTip>
            </span>
            <span className="flex items-center">
              <label className="flex items-center gap-1 text-sm cursor-pointer">
                <input
                  type="radio"
                  name="load-model"
                  value="open"
                  checked={loadModel === "open"}
                  onChange={() => pickLoadModel("open")}
                />
                {ko.loadModel.openLoop}
              </label>
              <HelpTip label="open-loop 설명">{ko.glossary.openLoop}</HelpTip>
            </span>
          </div>
        )}
      </fieldset>

      {/* 2차 축: 프로파일(고정/곡선, open이면 계단) — simpleMode면 숨김(RunDialog R3) */}
      {!simpleMode && (
        <fieldset className="mb-3">
          <legend className="text-[10px] font-semibold uppercase tracking-[0.15em] text-slate-500 mb-1">
            프로파일
          </legend>
          {loadModelTiles ? (
            <div className="flex items-center gap-1">
              <Segmented
                value={rateMode}
                onChange={(v) => setRateMode(v as LoadModelState["rateMode"])}
                options={[
                  { value: "fixed", label: "고정" },
                  { value: "curve", label: "곡선" },
                  ...(loadModel === "open"
                    ? [{ value: "stair" as const, label: ko.loadModel.stairTab }]
                    : []),
                  ...(loadModel === "open" && mix
                    ? [{ value: "mix" as const, label: ko.mixRun.tab }]
                    : []),
                ]}
                ariaLabel="프로파일"
              />
              {loadModel === "closed" ? (
                <HelpTip label="VU 곡선 설명">{ko.glossary.vuCurve}</HelpTip>
              ) : (
                rateProfileTip
              )}
            </div>
          ) : (
            /* 기존 라디오 — ScheduleForm */
            <div className="flex items-center gap-1">
              <div className="flex flex-wrap items-center gap-x-4 gap-y-1">
                <label className="flex items-center gap-1 text-sm cursor-pointer">
                  <input
                    type="radio"
                    name="rate-mode"
                    value="fixed"
                    checked={rateMode === "fixed"}
                    onChange={() => setRateMode("fixed")}
                  />
                  고정
                </label>
                {/* HelpTip은 label 밖 형제 — label 안에 넣으면 곡선 라디오 accname 오염 (U3) */}
                <span className="flex items-center gap-1">
                  <label className="flex items-center gap-1 text-sm cursor-pointer">
                    <input
                      type="radio"
                      name="rate-mode"
                      value="curve"
                      checked={rateMode === "curve"}
                      onChange={() => setRateMode("curve")}
                    />
                    곡선
                  </label>
                  {loadModel === "closed" && (
                    <HelpTip label="VU 곡선 설명">{ko.glossary.vuCurve}</HelpTip>
                  )}
                </span>
                {loadModel === "open" && (
                  <label className="flex items-center gap-1 text-sm cursor-pointer">
                    <input
                      type="radio"
                      name="rate-mode"
                      value="stair"
                      checked={rateMode === "stair"}
                      onChange={() => setRateMode("stair")}
                    />
                    {ko.loadModel.stairTab}
                  </label>
                )}
                {loadModel === "open" && mix && (
                  <label className="flex items-center gap-1 text-sm cursor-pointer">
                    <input
                      type="radio"
                      name="rate-mode"
                      value="mix"
                      checked={rateMode === "mix"}
                      onChange={() => setRateMode("mix")}
                    />
                    {ko.mixRun.tab}
                  </label>
                )}
              </div>
              {loadModel === "open" && rateProfileTip}
            </div>
          )}
        </fieldset>
      )}

      {notice}

      {loadModel === "closed" ? (
        rateMode === "curve" ? (
          /* simpleMode: 곡선 영역에 아무것도 안 그림 — RunDialog R17 카드(T8)가 채움 */
          simpleMode ? null : (
            <>
              {curveEditor}
              {setupLine}
              {/* ramp_down 라디오 — HelpTip은 그룹 라벨 밖 형제 (U3 accname 오염 방지);
                radiogroup+aria-label로 그룹 접근명 제공(파일 idiom: label+HelpTip 한 행) */}
              <div className="mb-3">
                <div className="flex items-center gap-1 mb-1">
                  <span className="text-sm text-slate-600">{ko.loadModel.rampDownLabel}</span>
                  <HelpTip label="줄이는 방식 설명">{ko.glossary.rampDown}</HelpTip>
                </div>
                <div
                  role="radiogroup"
                  aria-label={ko.loadModel.rampDownLabel}
                  className="flex flex-col gap-1"
                >
                  <label className="flex items-center gap-1 text-sm cursor-pointer">
                    <input
                      type="radio"
                      name="ramp-down"
                      value="graceful"
                      checked={rampDown === "graceful"}
                      onChange={() => setRampDown("graceful")}
                    />
                    {ko.loadModel.rampDownGraceful}
                  </label>
                  <label className="flex items-center gap-1 text-sm cursor-pointer">
                    <input
                      type="radio"
                      name="ramp-down"
                      value="immediate"
                      checked={rampDown === "immediate"}
                      onChange={() => setRampDown("immediate")}
                    />
                    {ko.loadModel.rampDownImmediate}
                  </label>
                </div>
              </div>
              {rampDown === "graceful" && (
                <div className="max-w-xs">
                  <Field
                    label={ko.loadModel.gracefulCapLabel}
                    htmlFor={ids.gracefulCap}
                    help={<HelpTip label="감축 상한 설명">{ko.glossary.gracefulCap}</HelpTip>}
                  >
                    <Input
                      id={ids.gracefulCap}
                      numeric={numeric}
                      min={1}
                      value={gracefulCap}
                      onChange={(e) => setGracefulCap(e.target.value)}
                      placeholder={ko.loadModel.gracefulCapPlaceholder}
                      aria-invalid={errs.gracefulCapInvalid}
                      aria-describedby={errs.gracefulCapInvalid ? "graceful-cap-error" : undefined}
                    />
                  </Field>
                  {errs.gracefulCapInvalid && (
                    <p id="graceful-cap-error" className="mb-3 text-red-600 text-sm">
                      {ko.validation.gracefulCap}
                    </p>
                  )}
                </div>
              )}
            </>
          )
        ) : (
          <>
            {/* 부하 크기 프리셋 chips — sizePresetAnchor 있으면 그 직전 run의 0.5×/1×/2×,
                없으면(ScheduleForm 미전달 등) ko.ts 고정 3개(sizePresetsFor(null) 폴백). */}
            <div
              role="group"
              aria-label={ko.loadModel.sizePresetsLabel}
              className="mb-2 flex flex-wrap gap-2"
            >
              {sizePresetsFor(sizePresetAnchor ?? null).map((p) => {
                const active = vus === p.vus && duration === p.durationSeconds;
                return (
                  <button
                    key={p.label}
                    type="button"
                    aria-pressed={active}
                    onClick={() => {
                      setVus(p.vus);
                      setDuration(p.durationSeconds);
                    }}
                    className={`rounded-full border px-3 py-1 text-sm ${
                      active
                        ? "border-accent-500 bg-accent-50 text-accent-700"
                        : "border-slate-300 text-slate-600 hover:bg-slate-50"
                    }`}
                  >
                    {p.label}
                  </button>
                );
              })}
            </div>
            <p className="mb-3 text-xs text-slate-500">
              {sizePresetAnchor
                ? ko.loadModel.sizePresetsCaptionFromPrior(
                    sizePresetAnchor.vus,
                    formatDurationKo(sizePresetAnchor.durationSeconds),
                  )
                : ko.loadModel.sizePresetsCaption}
            </p>
            <div className="grid grid-cols-3 gap-4 mb-3">
              <Field
                label={ko.loadModel.vus}
                htmlFor={ids.vus}
                help={<HelpTip label="VU 설명">{ko.glossary.vu}</HelpTip>}
              >
                <Input
                  id={ids.vus}
                  type="number"
                  min={1}
                  value={vus}
                  onChange={(e) => setVus(Number(e.target.value))}
                  aria-invalid={errs.vusInvalid}
                  numeric={numeric}
                />
              </Field>
              <Field
                label={ko.loadModel.duration}
                htmlFor={ids.durationClosed}
                help={
                  <HelpTip label={ko.loadModel.durationHelpLabel}>{ko.glossary.duration}</HelpTip>
                }
              >
                <Input
                  id={ids.durationClosed}
                  type="number"
                  min={1}
                  value={duration}
                  onChange={(e) => setDuration(Number(e.target.value))}
                  aria-invalid={errs.durationInvalid}
                  numeric={numeric}
                />
              </Field>
              <Field
                label={ko.loadModel.rampUp}
                htmlFor={ids.rampUp}
                help={
                  <HelpTip label={ko.loadModel.rampHelpLabel}>
                    {ko.glossary.rampUp}
                    <span className="block">{ko.loadModel.rampHelpVuMax}</span>
                  </HelpTip>
                }
              >
                <Input
                  id={ids.rampUp}
                  type="number"
                  min={0}
                  value={rampUp}
                  onChange={(e) => setRampUp(Number(e.target.value))}
                  aria-invalid={errs.rampInvalid || rampFlag}
                  aria-describedby={joinIds(
                    errs.rampInvalid && "ramp-up-error",
                    rampFlag && ids.steadyLine,
                  )}
                  numeric={numeric}
                />
              </Field>
            </div>
            {errs.rampInvalid && (
              <p id="ramp-up-error" className="mb-3 text-red-600 text-sm">
                {ko.validation.rampUp}
              </p>
            )}
            {setupLine}
            {!simpleMode && (
              <div className="grid grid-cols-3 gap-4 mb-3">
                <Field
                  label={ko.loadModel.discardSeconds}
                  htmlFor={ids.discardClosed}
                  help={
                    <HelpTip label={ko.loadModel.discardHelpLabel}>
                      {ko.loadModel.discardHelp}
                    </HelpTip>
                  }
                  hint={discardHint}
                  hintId={ids.discardHint}
                >
                  <Input
                    id={ids.discardClosed}
                    type="number"
                    min={0}
                    value={discard}
                    onChange={(e) => setDiscard(Number(e.target.value))}
                    aria-invalid={discardFlag}
                    aria-describedby={joinIds(
                      discardHint && ids.discardHint,
                      discardFlag && ids.steadyLine,
                    )}
                    numeric={numeric}
                  />
                </Field>
              </div>
            )}
            {steadyLine}
            {onApplyVus && sizingScenarioId !== undefined && (
              <VuSizingHelper
                scenarioId={sizingScenarioId}
                scenario={sizingScenario ?? null}
                env={sizingEnv ?? {}}
                onApply={onApplyVus}
              />
            )}
          </>
        )
      ) : (
        <>
          {!simpleMode && rateMode === "mix" && mix && <MixEditor {...mix} />}
          {mixHelper ? (
            <div className="mb-3 grid grid-cols-[320px_minmax(0,1fr)] items-start gap-4 max-[760px]:grid-cols-1 max-[760px]:gap-0">
              <div className="[overflow-wrap:anywhere] [word-break:keep-all]">{capField}</div>
              {mixHelper}
            </div>
          ) : (
            capField
          )}
          {setupLine}
          {!simpleMode && inertWarn && (
            <p role="status" className="mb-3 max-w-xs text-amber-700 text-sm">
              {ko.openLoopCheck.inertSlots}
            </p>
          )}

          {/* worker_count(수평 확장) 접이식 — RunDialog 전용(setWorkerCount 부재면 미렌더),
              open 모드 공통. 기본 접힘 + 값>1이면 자동 펼침·접힌 채면 "N개 설정됨"
              힌트로 비기본값 노출 (ui-optional-sections-collapsible). */}
          {!simpleMode && setWorkerCount !== undefined && loadModel === "open" && (
            <div className="mb-3 max-w-xs">
              <button
                type="button"
                aria-expanded={workerOpen}
                onClick={() => setWorkerOpen((o) => !o)}
                className="flex items-center gap-1 text-sm text-slate-600 hover:underline"
              >
                <span>{workerOpen ? "▾" : "▸"}</span>
                <span>{ko.loadModel.workerCount}</span>
                {!workerOpen && Number(workerCount ?? "1") > 1 ? (
                  <span className="ml-1 text-xs font-normal text-slate-500">
                    · {ko.loadModel.workerCountHint(Number(workerCount))}
                  </span>
                ) : null}
              </button>
              {workerOpen && (
                <div className="mt-1">
                  {/* HelpTip은 라벨 텍스트와 형제 — 입력 accname은 aria-label로(toggle 버튼이
                      라벨 텍스트를 이미 보유, 입력은 aria-label로 동일 접근명). */}
                  <div className="flex items-center gap-1">
                    <span className="text-xs text-slate-500">{ko.loadModel.workerCount}</span>
                    <HelpTip label="worker_count 설명">{ko.glossary.workerCount}</HelpTip>
                  </div>
                  <input
                    id={ids.workerCount}
                    type="number"
                    min={1}
                    max={64}
                    aria-label={ko.loadModel.workerCount}
                    value={workerCount ?? "1"}
                    onChange={(e) => setWorkerCount(e.target.value)}
                    className={numeric ? `${INPUT} tabular-nums` : INPUT}
                    aria-invalid={errs.workerCountInvalid}
                    aria-describedby={errs.workerCountInvalid ? "worker-count-error" : undefined}
                  />
                  {errs.workerCountInvalid && (
                    <p id="worker-count-error" role="alert" className="mt-1 text-red-600 text-sm">
                      {ko.validation.workerCount}
                    </p>
                  )}
                  {/* 이 도우미는 도착률 하나로 계산한다 — 요청별에는 그 값이 없다 */}
                  {onApplyWorkerCount && sizingScenarioId !== undefined && rateMode !== "mix" && (
                    <WorkerSizingHelper
                      scenarioId={sizingScenarioId}
                      targetRps={rateMode === "fixed" ? targetRps : peakOrStairStr}
                      peakBased={rateMode !== "fixed"}
                      stairBased={rateMode === "stair"}
                      maxInFlight={maxInFlight}
                      onApply={onApplyWorkerCount}
                    />
                  )}
                  {idleWarn && (
                    <p role="status" className="mt-2 text-amber-700 text-sm">
                      {(rateMode === "stair"
                        ? ko.openLoopCheck.idleWorkersStair
                        : ko.openLoopCheck.idleWorkers)(idleWarn.idle, idleWarn.peak)}{" "}
                      <button
                        type="button"
                        onClick={() => setWorkerCount?.(String(idleWarn.peak))}
                        className="text-accent-600 hover:underline"
                      >
                        {ko.openLoopCheck.apply(idleWarn.peak)}
                      </button>
                    </p>
                  )}
                </div>
              )}
            </div>
          )}

          {onApplyScenarioThinkChange && scenarioHasThink && (
            <div className="mb-3 rounded-md border border-slate-200 bg-slate-50 p-2">
              <label className="flex items-center gap-2 text-sm">
                <input
                  type="checkbox"
                  checked={!!applyScenarioThink}
                  onChange={(e) => onApplyScenarioThinkChange(e.target.checked)}
                />
                {ko.loadModel.applyScenarioThinkLabel}
              </label>
              <p className="mt-1 text-xs text-slate-500">
                {applyScenarioThink
                  ? ko.loadModel.applyScenarioThinkApplyNote
                  : ko.loadModel.applyScenarioThinkIgnoreNote}
              </p>
            </div>
          )}

          {rateMode === "fixed" ? (
            <>
              <div className="grid grid-cols-2 gap-4 mb-3">
                <Field
                  label={ko.loadModel.targetRps}
                  htmlFor={ids.targetRps}
                  help={<HelpTip label="도착률 설명">{ko.glossary.arrivalRate}</HelpTip>}
                >
                  <Input
                    id={ids.targetRps}
                    type="number"
                    min={1}
                    max={1000000}
                    value={targetRps}
                    onChange={(e) => setTargetRps(e.target.value)}
                    aria-invalid={errs.targetRpsInvalid}
                    aria-describedby={errs.targetRpsInvalid ? "target-rps-error" : undefined}
                    numeric={numeric}
                  />
                </Field>
                <Field
                  label={ko.loadModel.duration}
                  htmlFor={ids.durationOpen}
                  help={
                    <HelpTip label={ko.loadModel.durationHelpLabel}>{ko.glossary.duration}</HelpTip>
                  }
                >
                  <Input
                    id={ids.durationOpen}
                    type="number"
                    min={1}
                    value={duration}
                    onChange={(e) => setDuration(Number(e.target.value))}
                    aria-invalid={errs.durationInvalid}
                    numeric={numeric}
                  />
                </Field>
              </div>
              {errs.targetRpsInvalid && (
                <p id="target-rps-error" className="mb-3 text-red-600 text-sm">
                  {ko.validation.targetRps}
                </p>
              )}
              {(() => {
                const hint = reqConversion(Number(targetRps), false);
                return hint ? <p className="mb-3 -mt-2 text-xs text-slate-500">{hint}</p> : null;
              })()}
              {sizePresetAnchor && sizePresetAnchor.rps > 0 && (
                <p className="mb-3 -mt-1 text-xs text-slate-500">
                  {ko.loadModel.observedRpsAnchor(Math.round(sizePresetAnchor.rps))}{" "}
                  <button
                    type="button"
                    onClick={() => setTargetRps(String(Math.round(sizePresetAnchor.rps)))}
                    className="text-accent-600 hover:underline"
                  >
                    {ko.loadModel.observedRpsApply}
                  </button>
                </p>
              )}
              {!simpleMode && (
                <div className="grid grid-cols-2 gap-4 mb-3">
                  <Field
                    label={ko.loadModel.rampSeconds}
                    htmlFor={ids.rampOpen}
                    help={
                      <HelpTip label={ko.loadModel.rampHelpLabel}>
                        {ko.loadModel.rampHelpOpen}
                      </HelpTip>
                    }
                  >
                    <Input
                      id={ids.rampOpen}
                      type="number"
                      min={0}
                      value={rampOpen}
                      onChange={(e) => setRampOpen(Number(e.target.value))}
                      aria-invalid={rampFlag}
                      aria-describedby={joinIds(rampFlag && ids.steadyLine)}
                      numeric={numeric}
                    />
                  </Field>
                  <Field
                    label={ko.loadModel.discardSeconds}
                    htmlFor={ids.discardOpen}
                    help={
                      <HelpTip label={ko.loadModel.discardHelpLabel}>
                        {ko.loadModel.discardHelp}
                      </HelpTip>
                    }
                    hint={discardHint}
                    hintId={ids.discardHint}
                  >
                    <Input
                      id={ids.discardOpen}
                      type="number"
                      min={0}
                      value={discard}
                      onChange={(e) => setDiscard(Number(e.target.value))}
                      aria-invalid={discardFlag}
                      aria-describedby={joinIds(
                        discardHint && ids.discardHint,
                        discardFlag && ids.steadyLine,
                      )}
                      numeric={numeric}
                    />
                  </Field>
                </div>
              )}
              {steadyLine}
              {onApplyMaxInFlight && sizingScenarioId !== undefined && (
                <SlotSizingHelper
                  scenarioId={sizingScenarioId}
                  scenario={sizingScenario ?? null}
                  env={sizingEnv ?? {}}
                  targetRps={targetRps}
                  onApply={onApplyMaxInFlight}
                />
              )}
            </>
          ) : rateMode === "stair" ? (
            <>
              {!simpleMode && stair !== undefined && setStair !== undefined && (
                <StairFields value={stair} onChange={setStair} errors={stairErrors(stair)} />
              )}
              {!simpleMode &&
                (() => {
                  const hint = reqConversion(
                    stairTargets.length ? Math.max(...stairTargets) : null,
                    true,
                  );
                  return hint ? <p className="mb-3 text-xs text-slate-500">{hint}</p> : null;
                })()}
              {onApplyMaxInFlight && sizingScenarioId !== undefined && (
                <SlotSizingHelper
                  scenarioId={sizingScenarioId}
                  scenario={sizingScenario ?? null}
                  env={sizingEnv ?? {}}
                  targetRps={stairPeakStr}
                  peakBased
                  stairBased
                  onApply={onApplyMaxInFlight}
                />
              )}
            </>
          ) : rateMode === "mix" ? null : (
            <>
              {/* simpleMode: 곡선 영역은 null — RunDialog R17 카드(T8)가 채움 */}
              {!simpleMode && curveEditor}
              {!simpleMode &&
                (() => {
                  const hint = reqConversion(peakStageTarget(stages), true);
                  return hint ? <p className="mb-3 text-xs text-slate-500">{hint}</p> : null;
                })()}
              {onApplyMaxInFlight && sizingScenarioId !== undefined && (
                <SlotSizingHelper
                  scenarioId={sizingScenarioId}
                  scenario={sizingScenario ?? null}
                  env={sizingEnv ?? {}}
                  targetRps={peakStr}
                  peakBased
                  onApply={onApplyMaxInFlight}
                />
              )}
            </>
          )}
        </>
      )}
    </>
  );
}
