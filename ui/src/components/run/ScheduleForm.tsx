import { useCallback, useId, useMemo, useState } from "react";
import type { Dispatch, SetStateAction } from "react";
import type { DataBinding, Profile, SetupShare } from "../../api/schemas";
import { DEFAULT_HTTP_TIMEOUT_SECONDS } from "../../api/schemas";
import type { ScheduleInput, TriggerInput } from "../../api/schedules";
import {
  useDatasets,
  useDefaultLatencyBasis,
  useEnvironment,
  usePoolWorkers,
  useScenario,
} from "../../api/hooks";
import { profileBasis, type LatencyBasis } from "../../api/latencyBasis";
import type { ConnectionMode } from "../../api/connectionMode";
import { LatencyBasisField } from "./LatencyBasisField";
import { normalizeProfile, seedBindingsFrom } from "../../api/runPrefill";
import { resolveEnv, type EnvEntry } from "../../api/envOverlay";
import { parseScenarioDoc } from "../../scenario/yamlDoc";
import { scenarioHasLoop, flattenHttpSteps, setupSteps } from "../../scenario/model";
import { NoMainStepsWarning } from "./NoMainStepsWarning";
import { SetupNotices } from "./SetupNotices";
import { SetupShareField } from "./SetupShareField";
import { autoSetupShare, setupShareView } from "./setupShareView";
import { loadFieldsForNotices } from "./setupNoticeRules";
import { LoadModelFields } from "./LoadModelFields";
import {
  loadModelErrors,
  deriveLoadMode,
  fixedTarget,
  steadyFormSeed,
  DEFAULT_DURATION_SECONDS,
  DEFAULT_VUS,
  type LoadModelState,
} from "./loadModel";
import { STAIR_DEFAULTS, stairDraftFromConfig, type StairDraft } from "./stair";
import { useFlowNotices } from "./mix/useFlowNotices";
import { useMixEditor } from "./mix/useMixEditor";
import { CriteriaFields } from "./CriteriaFields";
import {
  buildProfile as buildProfileShared,
  criteriaStateFrom,
  criteriaErrors,
  hasCriteriaErrors,
  criteriaHasValue,
  criteriaActiveCount,
  isConnectTimeoutDraftInvalid,
  defaultConnectTimeout,
  type CriteriaState,
  type StringCriteriaKey,
} from "./profileForm";
import { StepCriteriaFields, type StepOption } from "./StepCriteriaFields";
import { DataBindingPanel } from "./DataBindingPanel";
import { ConnectionModeField } from "./ConnectionModeField";
import { availablePcs } from "./portLimit";
import { EnvironmentPicker } from "./EnvironmentPicker";
import { TriggerBuilder } from "./TriggerBuilder";
import type { BuilderState } from "./triggerCron";
import { Button } from "../Button";
import { Input } from "../ui/Input";
import { Select } from "../ui/Select";
import { Section } from "../ui/Section";
import { Callout } from "../ui/Callout";
import { ko } from "../../i18n/ko";
import { ScenarioOptions } from "../scenario-groups/ScenarioOptions";
import type { Baselines, JenniferConnection } from "../../api/jennifer";
import {
  JenniferCollectFields,
  initialJenniferValue,
  jenniferErrors,
  type JenniferFieldsValue,
} from "../jennifer/JenniferCollectFields";
import { useJenniferFieldsState } from "../jennifer/useJenniferFieldsState";
import { configHint, selectionHint } from "../../jennifer/selection";

export type ScenarioOption = { id: string; name: string; group?: string | null };

type StageRow = { target: string; duration_seconds: string };

export type ScheduleSubmitExtras = { jenniferBaselines: Baselines };

type Props = {
  scenarioOptions: ScenarioOption[];
  onSubmit: (input: ScheduleInput, extras: ScheduleSubmitExtras) => void;
  submitting: boolean;
  initial?: {
    name: string;
    scenario_id: string;
    profile: Profile;
    env: Record<string, string>;
    trigger: TriggerInput;
    enabled: boolean;
  };
  onCancel?: () => void;
  /** 페이지가 읽어 내려준 Jennifer 연결. 이 폼은 연결을 직접 읽지 않는다. */
  jenniferConnection?: JenniferConnection;
};

const NO_JENNIFER: JenniferConnection = { registered: false };

function jenniferHasValue(v: JenniferFieldsValue): boolean {
  return v.kind === "orphan" || v.selection.mode !== "none";
}

export function ScheduleForm({
  scenarioOptions,
  onSubmit,
  submitting,
  initial,
  onCancel,
  jenniferConnection = NO_JENNIFER,
}: Props) {
  const regConn = jenniferConnection.registered ? jenniferConnection : null;
  const init = initial ? normalizeProfile(initial.profile) : undefined;

  const [name, setName] = useState(initial?.name ?? "");
  const [scenarioId, setScenarioId] = useState(initial?.scenario_id ?? "");
  const [enabled, setEnabled] = useState(initial?.enabled ?? true);
  const [trigger, setTrigger] = useState<TriggerInput | null>(initial?.trigger ?? null);

  // ── scenario fetch (for DataBindingPanel + hasLoop) ──────────────────────
  const scenarioQuery = useScenario(scenarioId || undefined);
  const parsedScenario = useMemo(() => {
    const yaml = scenarioQuery.data?.yaml;
    if (!yaml) return null;
    const parsed = parseScenarioDoc(yaml);
    return "model" in parsed ? parsed.model : null;
  }, [scenarioQuery.data?.yaml]);
  const hasLoop = scenarioHasLoop(parsedScenario?.steps ?? []);

  // ── load model state (mirrors RunDialog EXACTLY, deriveLoadMode 단일화) ────
  const initMode = deriveLoadMode(init ?? {});
  const [loadModel, setLoadModel] = useState<"closed" | "open">(initMode.loadModel);
  const [rateMode, setRateMode] = useState<LoadModelState["rateMode"]>(initMode.rateMode);
  const isMix = loadModel === "open" && rateMode === "mix";
  const mix = useMixEditor({
    scenarioId: scenarioId || undefined,
    scenario: parsedScenario,
    saved: init?.request_mix ?? null,
    loading: scenarioQuery.isPending,
    isMix,
  });
  const [stair, setStair] = useState<StairDraft>(
    init?.stair ? stairDraftFromConfig(init.stair) : STAIR_DEFAULTS,
  );
  const seed = init ? steadyFormSeed(init) : null;
  const seededTarget = init ? fixedTarget(init) : null;
  const [targetRps, setTargetRps] = useState(seededTarget != null ? String(seededTarget) : "100");
  const [maxInFlight, setMaxInFlight] = useState(
    init?.max_in_flight != null ? String(init.max_in_flight) : "200",
  );
  // worker_count는 RunDialog에서만 편집 — ScheduleForm은 state로 round-trip만(입력 미렌더).
  const [workerCount] = useState(init?.worker_count != null ? String(init.worker_count) : "1");
  const [rampDown, setRampDown] = useState<"graceful" | "immediate">(init?.ramp_down ?? "graceful");
  // graceful ramp-down 상한(초, §B9). string draft — 빈칸 = 무제한(미설정).
  const [gracefulCap, setGracefulCap] = useState(
    init?.graceful_ramp_down_seconds != null ? String(init.graceful_ramp_down_seconds) : "",
  );
  const [stages, setStages] = useState<StageRow[]>(
    (init?.vu_stages?.length ? init.vu_stages : init?.stages)?.map((s) => ({
      target: String(s.target),
      duration_seconds: String(s.duration_seconds),
    })) ?? [{ target: "100", duration_seconds: "30" }],
  );
  const [vus, setVus] = useState(init?.vus || DEFAULT_VUS);
  const [duration, setDuration] = useState(seed?.duration ?? DEFAULT_DURATION_SECONDS);
  const [rampUp, setRampUp] = useState(seed?.rampUp ?? 0);
  const [rampOpen, setRampOpen] = useState(seed?.rampOpen ?? 0);
  const [discard, setDiscard] = useState(seed?.discard ?? 0);
  const [loopCap, setLoopCap] = useState(init?.loop_breakdown_cap ?? 256);
  const [httpTimeout, setHttpTimeout] = useState(
    init?.http_timeout_seconds ?? DEFAULT_HTTP_TIMEOUT_SECONDS,
  );
  // connect timeout 입력. null = 기본값을 따름(새 스케줄), 글자 = 고른 값("" = 미설정 —
  // buildProfile이 키를 생략). 저장된 스케줄은 가진 값 그대로(키 없음 = "").
  const [connectChoice, setConnectChoice] = useState<string | null>(
    init
      ? init.connect_timeout_seconds != null
        ? String(init.connect_timeout_seconds)
        : ""
      : null,
  );
  const connectTimeout = connectChoice ?? defaultConnectTimeout(httpTimeout);
  const connectHintId = useId();
  const loopCapHintId = useId();

  // ── think-time state — DEFERRED (no UI, kept as empty strings) ───────────
  const [thinkMin] = useState("");
  const [thinkMax] = useState("");
  const [thinkSeed] = useState("");

  // ── SLO criteria ──────────────────────────────────────────────────────────
  const initC = init?.criteria ?? undefined;
  const initCriteria = criteriaStateFrom(initC);
  const [criteria, setCriteriaState] = useState<CriteriaState>(initCriteria);
  const [sloOpen, setSloOpen] = useState(() => criteriaHasValue(initCriteria));

  const criteriaErrs = useMemo(() => criteriaErrors(criteria), [criteria]);
  const stepOptions = useMemo<StepOption[]>(() => {
    if (!parsedScenario) return [];
    return flattenHttpSteps(parsedScenario.steps).map((s) => ({
      id: s.id,
      label: `${s.name || s.id} (${s.request.method} ${s.request.url || "—"})`,
    }));
  }, [parsedScenario]);

  // 문자열 칸 하나 갱신 — 교차 규칙(minWindowRps를 채우면 closed-loop에선 rpsWarmup을
  // 상승 시간으로 채운다)까지 한 번의 상태 갱신 안에서 처리.
  const setCriteria = (key: StringCriteriaKey, val: string) => {
    setCriteriaState((c) => {
      const next = { ...c, [key]: val };
      if (
        key === "minWindowRps" &&
        val.trim() !== "" &&
        c.rpsWarmup.trim() === "" &&
        loadModel === "closed"
      ) {
        next.rpsWarmup = String(rampUp);
      }
      return next;
    });
  };

  // ── Jennifer 지표 수집 ────────────────────────────────────────────────────
  const [jenInit] = useState<JenniferFieldsValue>(() =>
    initialJenniferValue(init?.jennifer, regConn),
  );
  const jen = useJenniferFieldsState(regConn, jenInit);
  const jenValue = jen.value;
  const [jenOpen, setJenOpen] = useState(() => jenniferHasValue(jenInit));
  const jenShown = regConn !== null || jenValue.kind === "orphan";
  const jenErrs = jenniferErrors(jenValue);

  // ── measure phases (진단/고급) ───────────────────────────────────────────
  const { basis: defaultBasis } = useDefaultLatencyBasis();
  const [basisChoice, setBasisChoice] = useState<LatencyBasis | null>(
    init ? profileBasis(init) : null,
  );
  const latencyBasis = basisChoice ?? defaultBasis;
  // 준비 스텝 실행 방식. null = 아직 고르지 않음 → 매 렌더 `autoSetupShare`가 정한 것을 쓴다.
  // 고른 값 안의 `share: null`은 「슬롯·VU마다 한 번씩」을 고른 것이다. 저장된 스케줄은 그 값이 고른 값이다.
  const [setupChoice, setSetupChoice] = useState<{ share: SetupShare | null } | null>(
    init ? { share: init.setup_share ?? null } : null,
  );
  const [connectionMode, setConnectionMode] = useState<ConnectionMode>(
    init?.connection_mode ?? "reuse",
  );
  const [measurePhases, setMeasurePhases] = useState(init?.measure_phases ?? false);
  const [advancedOpen, setAdvancedOpen] = useState(() => init?.measure_phases ?? false);

  // ── data binding ──────────────────────────────────────────────────────────
  // 다중 데이터 바인딩 (RunDialog와 lockstep). 레거시 단일 data_binding은 한 카드로 복원.
  const [bindings, setBindings] = useState<DataBinding[]>(seedBindingsFrom(init));
  // DataBindingPanel 막힘 사유(ok + reasons). 패널의 emit effect deps에 onValidityChange가
  // 있어 인라인 화살표를 넘기면 부모 렌더마다 effect 재발화 → setState → 재렌더 루프 —
  // 반드시 stable useCallback으로 넘긴다.
  const [bindingBlock, setBindingBlock] = useState<{ ok: boolean; reasons: string[] }>({
    ok: true,
    reasons: [],
  });
  const onBindingValidity = useCallback(
    (ok: boolean, reasons: string[]) => setBindingBlock({ ok, reasons }),
    [],
  );
  // seedBindings drives DataBindingPanel's initialBindings; panelKey remounts the panel
  // on scenario change so it re-seeds with the reset ([]) bindings (mount-once contract).
  const [seedBindings, setSeedBindings] = useState<DataBinding[]>(seedBindingsFrom(init));
  const [panelKey, setPanelKey] = useState(0);

  // ── environment overlay ───────────────────────────────────────────────────
  const [selectedEnvId, setSelectedEnvId] = useState<string | null>(null);
  const selectedEnv = useEnvironment(selectedEnvId ?? undefined);
  const baseVars = selectedEnv.data?.vars ?? {};
  const [envEntries, setEnvEntries] = useState<EnvEntry[]>(
    initial ? Object.entries(initial.env).map(([key, value]) => ({ key, value })) : [],
  );

  // 흐름이 둘 이상인 시나리오의 안내 — 단추는 이 폼의 값을 바꾼다.
  const { loadFieldsRef, datasetsRef, flowNotice, sequentialNotice, randomRequest } =
    useFlowNotices({
      flowCount: mix.flowCount,
      isMix,
      bindings,
      onMix: () => {
        setLoadModel("open");
        setRateMode("mix");
      },
      onBindings: (next) => {
        setBindings(next);
        setSeedBindings(next);
      },
    });

  // ── derived values ────────────────────────────────────────────────────────
  // 꺼진 스케줄은 서버도 요청별 목표를 검사하지 않는다 — 손대지 않았으면 오류가 있어도 저장된 값
  // 그대로 저장한다. 바뀐 시나리오에 맞춘 값(알림)이 보낼 수 있는 값이면 화면대로 저장한다.
  // 고친 뒤에는 화면과 다른 값이 저장되므로 켜진 스케줄처럼 막는다.
  const mixForm = mix.form;
  const keepsMix = !enabled && !mixForm.touched && mixForm.saved !== null;
  const keptMix =
    keepsMix && (mixForm.config === null || mixForm.notices.length === 0) ? mixForm.saved : null;
  const loadState: LoadModelState = {
    loadModel,
    rateMode,
    stair,
    vus,
    duration,
    rampUp,
    rampOpen,
    discard,
    targetRps,
    maxInFlight,
    stages,
    thinkMin,
    thinkMax,
    thinkSeed,
    rampDown, // 실제 state 배선 (Task 7+8)
    workerCount,
    gracefulCap,
    requestMix: keptMix ?? mixForm.config,
  };
  const loadErrs = loadModelErrors(loadState);

  const loopCapInvalid = hasLoop && (loopCap < 0 || loopCap > 10000);
  const httpTimeoutInvalid = httpTimeout < 1 || httpTimeout > 600;
  const connectTimeoutInvalid = isConnectTimeoutDraftInvalid(connectTimeout, httpTimeout);

  const env: Record<string, string> = resolveEnv(baseVars, envEntries);

  const criteriaInvalid = hasCriteriaErrors(criteriaErrs);
  const datasetsQ = useDatasets();
  const pool = usePoolWorkers();
  const setupRadioName = useId();
  const hasSetup = parsedScenario !== null && setupSteps(parsedScenario).length > 0;
  const setupInput =
    hasSetup && parsedScenario
      ? {
          scenario: parsedScenario,
          ...loadFieldsForNotices({ loadModel, rateMode, vus, rampUp, stages, maxInFlight }),
          bindings,
          datasets: datasetsQ.data?.datasets ?? null,
          simpleMode: false,
          poolMode: pool.data?.pool_mode === true,
        }
      : null;
  const setupAuto = setupChoice === null && setupInput ? autoSetupShare(setupInput) : null;
  const setupShare = setupChoice ? setupChoice.share : (setupAuto?.share ?? null);
  const setupView = setupInput ? setupShareView({ ...setupInput, selected: setupShare }) : null;
  // 꺼진 스케줄은 서버도 이 검사를 하지 않는다(spec D1) — 켜진 채일 때만 막는다.
  const setupBlocked = enabled && setupView?.blocked === true;
  const canSubmit =
    !setupBlocked &&
    !criteriaInvalid &&
    name.trim() !== "" &&
    scenarioId !== "" &&
    trigger != null &&
    bindingBlock.ok &&
    !loopCapInvalid &&
    !httpTimeoutInvalid &&
    !connectTimeoutInvalid &&
    jenErrs.length === 0 &&
    (loadModel === "open"
      ? rateMode === "stair" || rateMode === "mix"
        ? !loadErrs.stairInvalid &&
          !loadErrs.mixInvalid &&
          !loadErrs.maxInFlightInvalid &&
          !loadErrs.workerCountInvalid
        : rateMode === "curve"
          ? !loadErrs.maxInFlightInvalid && !loadErrs.stagesInvalid
          : !loadErrs.durationInvalid &&
            !loadErrs.steadyInvalid &&
            !loadErrs.targetRpsInvalid &&
            !loadErrs.maxInFlightInvalid
      : rateMode === "curve"
        ? !loadErrs.stagesInvalid && !loadErrs.gracefulCapInvalid
        : !loadErrs.vusInvalid &&
          !loadErrs.durationInvalid &&
          !loadErrs.rampInvalid &&
          !loadErrs.steadyInvalid) &&
    !submitting;

  // 시나리오를 못 읽으면(null) 시드된 값을 그대로, 준비 스텝이 없으면 키를 싣지 않는다.
  const hasSetupOrUnknown = parsedScenario === null || setupSteps(parsedScenario).length > 0;

  function buildProfile(): Profile {
    const profile = buildProfileShared({
      hasLoop,
      loopCap,
      httpTimeout,
      bindings,
      loadState,
      criteria,
      measurePhases,
      connectTimeout,
      jennifer: jen.config,
      latencyBasis,
      connectionMode,
      setupShare: hasSetupOrUnknown ? (setupShare ?? undefined) : undefined,
    });
    // 이 폼에는 고르는 칸이 없다 — open-loop면 저장된 값을 그대로 돌려보낸다. 서버는 어느 방식에서나
    // 받지만 open-loop에서만 쓴다. 그 시나리오를 두고 고른 값이라 다른 시나리오에는 싣지 않는다.
    const applyThink =
      scenarioId === initial?.scenario_id ? init?.apply_scenario_think_time : undefined;
    return loadModel === "open" && applyThink !== undefined
      ? { ...profile, apply_scenario_think_time: applyThink }
      : profile;
  }

  const submit = () => {
    if (!canSubmit || !trigger) return;
    onSubmit(
      {
        name: name.trim(),
        scenario_id: scenarioId,
        profile: buildProfile(),
        env,
        trigger,
        enabled,
      },
      { jenniferBaselines: jen.baselineEdits },
    );
  };

  const sloActiveCount = criteriaActiveCount(criteria);

  return (
    <div className="border border-slate-200 rounded-md p-4 bg-white">
      {/* 기본 정보 */}
      <div className="grid grid-cols-2 gap-3 mb-3 max-w-2xl">
        <label className="block text-sm">
          <span className="text-slate-600">이름</span>
          <Input
            aria-label="이름"
            className="mt-1"
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
        </label>
        <label className="block text-sm">
          <span className="text-slate-600">시나리오</span>
          <Select
            aria-label="시나리오"
            className="mt-1"
            value={scenarioId}
            onChange={(e) => {
              const next = e.target.value;
              setScenarioId(next);
              // 시나리오에 매인 값은 비운다. 처음 시나리오로 돌아오면 저장된 값이 모두 돌아온다.
              const saved = next === initial?.scenario_id ? init : undefined;
              const savedBindings = seedBindingsFrom(saved);
              mix.form.reset(saved?.request_mix ?? null);
              setBindings(savedBindings);
              setSeedBindings(savedBindings);
              setBindingBlock({ ok: true, reasons: [] });
              setPanelKey((k) => k + 1);
              const { stepCriteria } = criteriaStateFrom(saved?.criteria);
              setCriteriaState((c) => ({ ...c, stepCriteria }));
            }}
          >
            <option value="">선택…</option>
            <ScenarioOptions scenarios={scenarioOptions} />
          </Select>
        </label>
      </div>

      {/* 트리거 */}
      <TriggerBuilder onChange={setTrigger} initial={triggerToInitial(initial?.trigger)} />

      {/* 부하 모델 */}
      <div ref={loadFieldsRef}>
        <LoadModelFields
          mix={{
            form: mixForm,
            preview: mix.preview,
            scenario: parsedScenario,
            errorNote: keepsMix ? ko.mixRun.keptWhileOff : undefined,
          }}
          notice={flowNotice}
          loadModel={loadModel}
          setLoadModel={setLoadModel}
          rateMode={rateMode}
          setRateMode={setRateMode}
          vus={vus}
          setVus={setVus}
          duration={duration}
          setDuration={setDuration}
          rampUp={rampUp}
          setRampUp={setRampUp}
          rampOpen={rampOpen}
          setRampOpen={setRampOpen}
          discard={discard}
          setDiscard={setDiscard}
          targetRps={targetRps}
          setTargetRps={setTargetRps}
          maxInFlight={maxInFlight}
          setMaxInFlight={setMaxInFlight}
          stages={stages}
          stair={stair}
          setStair={setStair}
          setStages={
            setStages as Dispatch<SetStateAction<{ target: string; duration_seconds: string }[]>>
          }
          rampDown={rampDown}
          setRampDown={setRampDown}
          gracefulCap={gracefulCap}
          setGracefulCap={setGracefulCap}
          errs={loadErrs}
        />
      </div>

      {/* HTTP timeout */}
      <div className="mb-3 max-w-xs">
        <label className="block text-sm">
          <span className="text-slate-600">{ko.loadModel.httpTimeout}</span>
          <Input
            type="number"
            min={1}
            max={600}
            aria-label={ko.loadModel.httpTimeout}
            value={httpTimeout}
            onChange={(e) => setHttpTimeout(Number(e.target.value))}
            className="mt-1"
            aria-invalid={httpTimeoutInvalid}
          />
        </label>
      </div>

      {/* Connect timeout (새 스케줄은 기본값이 채워짐 — 빈 칸 = 미설정) */}
      <div className="mb-3 max-w-xs">
        <label className="block text-sm">
          <span className="text-slate-600">{ko.loadModel.connectTimeout}</span>
          <Input
            type="number"
            min={1}
            max={600}
            aria-label={ko.loadModel.connectTimeout}
            placeholder={ko.loadModel.connectTimeoutPlaceholder}
            value={connectTimeout}
            onChange={(e) => setConnectChoice(e.target.value)}
            className="mt-1"
            aria-invalid={connectTimeoutInvalid}
            aria-describedby={connectHintId}
          />
        </label>
        <p id={connectHintId} className="mt-1 text-xs text-slate-500">
          {ko.loadModel.connectTimeoutHint}
        </p>
      </div>

      {/* Loop breakdown cap (loop 스텝이 있는 시나리오에서만) */}
      {hasLoop && (
        <div className="mb-3">
          <label className="block text-sm">
            {ko.loadModel.loopCap}
            <Input
              type="number"
              min={0}
              max={10000}
              aria-label={ko.loadModel.loopCap}
              value={loopCap}
              onChange={(e) => setLoopCap(Number(e.target.value))}
              className="mt-1"
              aria-invalid={loopCapInvalid}
              aria-describedby={loopCapHintId}
            />
            <span id={loopCapHintId} className="text-xs text-slate-500">
              {ko.loadModel.loopCapHint}
            </span>
          </label>
        </div>
      )}

      {/* SLO 기준 (선택) */}
      <Section
        title="SLO 기준 (선택)"
        collapsible
        open={sloOpen}
        onToggle={() => setSloOpen((v) => !v)}
        divider
        hint={!sloOpen && sloActiveCount > 0 ? `${sloActiveCount}개 설정됨` : undefined}
      >
        <CriteriaFields
          value={criteria}
          errors={criteriaErrs}
          onChange={setCriteria}
          onPercentilesChange={(rows) => setCriteriaState((c) => ({ ...c, percentiles: rows }))}
        />
        <StepCriteriaFields
          value={criteria.stepCriteria}
          options={stepOptions}
          errors={criteriaErrs.steps}
          onChange={(rows) => setCriteriaState((c) => ({ ...c, stepCriteria: rows }))}
        />
      </Section>

      {/* Jennifer 지표 수집 (선택) — 연결이 있거나 불러온 값이 있을 때만 */}
      {jenShown && (
        <Section
          title={ko.jennifer.sectionTitle}
          collapsible
          open={jenOpen}
          onToggle={() => setJenOpen((v) => !v)}
          divider
          hint={
            jenValue.kind === "selection"
              ? selectionHint(jenValue.selection)
              : configHint(jenValue.config)
          }
        >
          <JenniferCollectFields
            key={jen.resetKey}
            connection={regConn}
            value={jenValue}
            onChange={jen.onChange}
            saveNoteKey="schedule"
          />
        </Section>
      )}

      {/* 진단/고급 (선택) */}
      <Section
        title="진단/고급 (선택)"
        collapsible
        open={advancedOpen}
        onToggle={() => setAdvancedOpen((v) => !v)}
        divider
        hint={!advancedOpen && measurePhases ? "1개 설정됨" : undefined}
      >
        <label className="mt-2 flex items-center gap-2 text-sm">
          <input
            type="checkbox"
            checked={measurePhases}
            onChange={(e) => setMeasurePhases(e.target.checked)}
          />
          측정: 레이턴시 단계 분해(TTFB/다운로드)
        </label>
      </Section>

      <div className="mb-4">
        <LatencyBasisField
          value={latencyBasis}
          defaultBasis={defaultBasis}
          onChange={setBasisChoice}
        />
      </div>

      {/* 환경 */}
      <EnvironmentPicker
        selectedEnvId={selectedEnvId}
        onSelect={setSelectedEnvId}
        baseVars={baseVars}
        overrides={envEntries}
        onOverridesChange={setEnvEntries}
      />

      {/* 데이터 바인딩 (시나리오 파싱 완료 시) */}
      {parsedScenario && (
        <>
          {sequentialNotice}
          <div ref={datasetsRef}>
            <DataBindingPanel
              key={panelKey}
              scenario={parsedScenario}
              initialBindings={seedBindings}
              randomRequest={randomRequest}
              onChange={setBindings}
              onValidityChange={onBindingValidity}
            />
          </div>
        </>
      )}

      {/* 준비 스텝 칸 — 준비 스텝이 있는 시나리오만 */}
      {setupView && parsedScenario && (
        <fieldset className="mb-3">
          <legend className="mb-1 text-sm font-semibold text-slate-900">
            {ko.runDialog.setupShare.sectionTitle}
          </legend>
          <SetupShareField
            view={setupView}
            selected={setupShare}
            auto={setupAuto}
            onSelect={(share) => setSetupChoice({ share })}
            radioName={setupRadioName}
            notices={
              <SetupNotices
                variant="embedded"
                scenario={parsedScenario}
                {...loadFieldsForNotices({ loadModel, rateMode, vus, rampUp, stages, maxInFlight })}
                bindings={bindings}
              />
            }
          />
        </fieldset>
      )}

      {/* 연결 방식 */}
      <fieldset className="mb-3">
        <legend className="mb-1 text-sm font-semibold text-slate-900">
          {ko.connectionMode.title}
        </legend>
        <ConnectionModeField
          value={connectionMode}
          onChange={setConnectionMode}
          scenario={parsedScenario}
          loadState={loadState}
          mixPlan={mix.preview.fresh ? mix.preview.plan : null}
          availablePcs={availablePcs(pool.data, "later")}
        />
      </fieldset>

      {/* 활성화 */}
      <label className="mb-3 flex items-center gap-2 text-sm">
        <input type="checkbox" checked={enabled} onChange={(e) => setEnabled(e.target.checked)} />
        활성화 (체크 해제 시 발사 안 함)
      </label>

      {/* 막힘 사유 블록 — 저장 버튼 비활성 이유를 나열 */}
      {(() => {
        // ScheduleForm은 접힘 섹션이 없어 인라인 aria-invalid만 있고 에러 p가 없다.
        // 따라서 httpTimeout/loopCap invalid도 블록에 포함(중복 없음).
        const blockedReasons: string[] = [
          ...(loadErrs.mixInvalid && mix.blockedReason !== null ? [mix.blockedReason] : []),
          ...(loadErrs.vusInvalid ? [ko.validation.vus] : []),
          ...(loadErrs.durationInvalid ? [ko.mixRun.errorLength] : []),
          ...(setupBlocked ? [ko.runDialog.setupShare.blockedReason] : []),
          ...(!bindingBlock.ok
            ? bindingBlock.reasons.map((r) => ko.runDialog.bindingReasonPrefix + r)
            : []),
          ...(!sloOpen && criteriaInvalid ? [ko.validation.criteria] : []),
          ...(!jenOpen ? jenErrs : []),
          ...(httpTimeoutInvalid ? [ko.validation.httpTimeout] : []),
          ...(connectTimeoutInvalid ? [ko.validation.connectTimeout] : []),
          ...(loopCapInvalid ? [ko.validation.loopCap] : []),
        ];
        return (
          <>
            <NoMainStepsWarning scenario={parsedScenario} />
            {blockedReasons.length > 0 && (
              <Callout variant="warn" role="status" className="mb-3">
                <p className="font-medium">{ko.schedule.blockedReasonsIntro}</p>
                <ul className="list-disc pl-5">
                  {blockedReasons.map((r, i) => (
                    <li key={i}>{r}</li>
                  ))}
                </ul>
              </Callout>
            )}
          </>
        );
      })()}

      {/* 액션 버튼 */}
      <div className="flex gap-2">
        <Button onClick={submit} disabled={!canSubmit}>
          {submitting ? "저장 중…" : "저장"}
        </Button>
        {onCancel && (
          <Button variant="secondary" onClick={onCancel}>
            취소
          </Button>
        )}
      </div>
    </div>
  );
}

/** TriggerInput → TriggerBuilder initial 상태로 역변환. */
function triggerToInitial(t?: TriggerInput): Partial<BuilderState> | undefined {
  if (!t) return undefined;
  if (t.kind === "once") return { mode: "once", runAtLocal: msToLocalDatetime(t.run_at) };
  // cron: best-effort mode 추측(저장/수정 UX용) — 정확도보다 round-trip 안정성 우선
  return { mode: "advanced", raw: t.cron_expr };
}

function msToLocalDatetime(ms: number): string {
  const d = new Date(ms);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
}
