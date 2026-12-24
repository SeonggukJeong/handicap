import { useCallback, useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import {
  useCreatePreset,
  useCreateRun,
  useDatasets,
  useDeletePreset,
  useDefaultLatencyBasis,
  useEnvironment,
  usePoolWorkers,
  usePresets,
  useUpdatePreset,
  queryKeys,
} from "../../api/hooks";
import type { DataBinding, Profile, SetupShare } from "../../api/schemas";
import { DEFAULT_HTTP_TIMEOUT_SECONDS } from "../../api/schemas";
import type { Scenario } from "../../scenario/model";
import { flattenHttpSteps, scenarioHasThink, setupSteps } from "../../scenario/model";
import { NoMainStepsWarning } from "./NoMainStepsWarning";
import { SetupNotices } from "./SetupNotices";
import { SetupRunsLine, SetupShareField } from "./SetupShareField";
import { autoSetupShare, setupShareView } from "./setupShareView";
import { loadFieldsForNotices } from "./setupNoticeRules";
import { bFailMode, evaluateTrust, isTrustApplicable } from "../../scenario/trust";
import { DataBindingPanel } from "./DataBindingPanel";
import { ConnectionModeField } from "./ConnectionModeField";
import { availablePcs } from "./portLimit";
import { Button } from "../Button";
import type { RunPrefill } from "../../api/runPrefill";
import { envValueToRecord, normalizeProfile, seedBindingsFrom } from "../../api/runPrefill";
import { getPreset } from "../../api/presets";
import { putJenniferBaselines, type JenniferConnection } from "../../api/jennifer";
import {
  JenniferCollectFields,
  initialJenniferValue,
  jenniferErrors,
  type JenniferFieldsValue,
} from "../jennifer/JenniferCollectFields";
import { useJenniferFieldsState } from "../jennifer/useJenniferFieldsState";
import {
  configHint,
  readRememberedSelection,
  selectionFromConfig,
  selectionHint,
  writeRememberedSelection,
} from "../../jennifer/selection";
import type { PresetInput } from "../../api/presets";
import { EnvironmentPicker } from "./EnvironmentPicker";
import { resolveEnv, type EnvEntry } from "../../api/envOverlay";
import { LoadModelFields } from "./LoadModelFields";
import {
  loadModelErrors,
  deriveLoadMode,
  fixedTarget,
  steadyFormSeed,
  DEFAULT_DURATION_SECONDS,
  DEFAULT_VUS,
  steadyPlan,
  type LoadModelState,
} from "./loadModel";
import {
  STAIR_DEFAULTS,
  draftToStairConfig,
  expandStair,
  autoStopSummary,
  stairDraftFromConfig,
  stairSummary,
  type StairDraft,
} from "./stair";
import {
  buildProfile as buildProfileShared,
  type CriteriaState,
  type StringCriteriaKey,
  criteriaStateFrom,
  criteriaErrors,
  hasCriteriaErrors,
  criteriaHasValue,
  criteriaActiveCount,
  isConnectTimeoutDraftInvalid,
  defaultConnectTimeout,
  connectDiffersFromDefault,
} from "./profileForm";
import { profileBasis, type LatencyBasis } from "../../api/latencyBasis";
import type { ConnectionMode } from "../../api/connectionMode";
import { LatencyBasisField } from "./LatencyBasisField";
import { CriteriaFields } from "./CriteriaFields";
import { StepCriteriaFields, type StepOption } from "./StepCriteriaFields";
import { ko } from "../../i18n/ko";
import { HelpTip } from "../HelpTip";
import { PoolCapacityError } from "../../api/client";
import { peakStageTarget } from "./sizing";
import { CapacityConflictDialog } from "./CapacityConflictDialog";
import { useCapacityConflict } from "./capacityConflict";
import { RUN_LABEL_MAX_CHARS } from "../../compare/runLabel";
import { usePriorClosedRunAnchor } from "./VuSizingHelper";
import { useFlowNotices } from "./mix/useFlowNotices";
import { draftFromMix } from "./mix/mixDraft";
import { useMixSlots } from "./mix/MixSlotHelper";
import { MixNotices } from "./mix/MixWarning";
import { useMixEditor } from "./mix/useMixEditor";
import { mixLinePoints, runSummary } from "./runSummary";
import { StageCurvePreview } from "./StageCurvePreview";
import { LoadShapePreview } from "./LoadShapePreview";
import { Section } from "../ui/Section";
import { formatDurationKo } from "../../i18n/duration";
import { Badge } from "../ui/Badge";
import { Callout } from "../ui/Callout";
import { Field } from "../ui/Field";
import { Input } from "../ui/Input";
import { Select } from "../ui/Select";
import { Segmented } from "../ui/Segmented";

type Props = {
  scenarioId: string;
  /** Whether the scenario contains a loop step. When false, the loop-breakdown
   *  cap control is hidden and the run is created with cap = 0 (no breakdown
   *  bookkeeping in the engine at all). */
  hasLoop: boolean;
  /** Parsed scenario model, used to power the DataBindingPanel. Pass null when
   *  the scenario YAML is unavailable or failed to parse (binding panel is hidden). */
  scenario: Scenario | null;
  /** When set, seed every form field from this past run's profile + env (retry
   *  prefill). The parent remounts the dialog (React key) to reseed; there is no
   *  reseed effect. */
  initial?: RunPrefill;
  /** True when `initial` came from a run whose scenario snapshot differs from the
   *  current live scenario — renders a drift warning. */
  scenarioChangedWarning?: boolean;
  /** 페이지가 읽어 내려준 Jennifer 연결. 이 창은 연결을 직접 읽지 않는다. */
  jenniferConnection?: JenniferConnection;
  onCreated: (runId: string) => void;
  onCancel: () => void;
};

const NO_JENNIFER: JenniferConnection = { registered: false };

function jenniferHasValue(v: JenniferFieldsValue): boolean {
  return v.kind === "orphan" || v.selection.mode !== "none";
}

export function RunDialog({
  scenarioId,
  hasLoop,
  scenario,
  initial,
  scenarioChangedWarning = false,
  jenniferConnection = NO_JENNIFER,
  onCreated,
  onCancel,
}: Props) {
  const regConn = jenniferConnection.registered ? jenniferConnection : null;
  // Load model: "closed" = closed-loop (VUs), "open" = open-loop (arrival rate).
  // deriveLoadMode is the single source of truth for reverse-derivation (RunDialog init /
  // RunDialog loadPreset / ScheduleForm init).
  const initMode = deriveLoadMode(initial?.profile ?? {});
  const [loadModel, setLoadModel] = useState<"closed" | "open">(initMode.loadModel);
  const [rateMode, setRateMode] = useState<LoadModelState["rateMode"]>(initMode.rateMode);
  const [stair, setStair] = useState<StairDraft>(
    initial?.profile.stair ? stairDraftFromConfig(initial.profile.stair) : STAIR_DEFAULTS,
  );
  const isMix = loadModel === "open" && rateMode === "mix";
  const {
    form: mixForm,
    preview: mixPreview,
    blockedReason: mixReason,
    flowCount,
  } = useMixEditor({
    scenarioId,
    scenario,
    saved: initial?.profile.request_mix ?? null,
    isMix,
  });
  const seed = initial ? steadyFormSeed(initial.profile) : null;
  const seededTarget = initial ? fixedTarget(initial.profile) : null;
  const [targetRps, setTargetRps] = useState(seededTarget != null ? String(seededTarget) : "100");
  const [maxInFlight, setMaxInFlight] = useState(
    initial?.profile.max_in_flight != null ? String(initial.profile.max_in_flight) : "200",
  );
  const [workerCount, setWorkerCount] = useState(
    initial?.profile.worker_count != null ? String(initial.profile.worker_count) : "1",
  );
  const [rampDown, setRampDown] = useState<"graceful" | "immediate">(
    initial?.profile.ramp_down ?? "graceful",
  );
  // graceful ramp-down 상한(초, §B9). string draft — 빈칸 = 무제한(미설정).
  const [gracefulCap, setGracefulCap] = useState(
    initial?.profile.graceful_ramp_down_seconds != null
      ? String(initial.profile.graceful_ramp_down_seconds)
      : "",
  );
  // 연결 수립 타임아웃(초, E3). null = 기본값을 따름(새 run), 글자 = 고른 값("" = 미설정).
  // 프리필은 프로필이 가진 값 그대로(키 없음 = "").
  const [connectChoice, setConnectChoice] = useState<string | null>(
    initial
      ? initial.profile.connect_timeout_seconds != null
        ? String(initial.profile.connect_timeout_seconds)
        : ""
      : null,
  );
  const [stages, setStages] = useState<{ target: string; duration_seconds: string }[]>(
    (initial?.profile.vu_stages?.length ? initial.profile.vu_stages : initial?.profile.stages)?.map(
      (s) => ({
        target: String(s.target),
        duration_seconds: String(s.duration_seconds),
      }),
    ) ?? [{ target: "100", duration_seconds: "30" }],
  );
  // run-identity §8: 생성 시 라벨(선택). trim → 빈 = 제출 시 payload에서 키 자체 생략(byte-identical).
  const [label, setLabel] = useState(initial?.label ?? "");
  const [vus, setVus] = useState(initial?.profile.vus || DEFAULT_VUS);
  const [duration, setDuration] = useState(seed?.duration ?? DEFAULT_DURATION_SECONDS);
  const [rampUp, setRampUp] = useState(seed?.rampUp ?? 0);
  const [rampOpen, setRampOpen] = useState(seed?.rampOpen ?? 0);
  const [discard, setDiscard] = useState(seed?.discard ?? 0);
  const [loopCap, setLoopCap] = useState(initial?.profile.loop_breakdown_cap ?? 256);
  const [httpTimeout, setHttpTimeout] = useState(
    initial?.profile.http_timeout_seconds ?? DEFAULT_HTTP_TIMEOUT_SECONDS,
  );
  const connectTimeout = connectChoice ?? defaultConnectTimeout(httpTimeout);
  const initC = initial?.profile.criteria ?? undefined;
  const initCriteria = criteriaStateFrom(initC);
  const [criteria, setCriteriaState] = useState<CriteriaState>(initCriteria);
  // think time(페이싱) draft. Empty inputs omit think_time / think_seed entirely
  // (byte-identical to pre-feature submit).
  const numToStr = (n?: number | null) => (n == null ? "" : String(n));
  const initTT = initial?.profile.think_time;
  const [thinkMin, setThinkMin] = useState(numToStr(initTT?.min_ms));
  const [thinkMax, setThinkMax] = useState(numToStr(initTT?.max_ms));
  const [thinkSeed, setThinkSeed] = useState(numToStr(initial?.profile.think_seed));
  // open-loop 시나리오 think time 무시 토글(§B21 ②). 신규 run(initial 없음) 기본
  // false=무시. retry/preset 프리필(initial 있음)은 `apply_scenario_think_time ?? true`
  // — 이 필드는 apply일 때 skip-when-true로 생략되므로(과거 open+think run도 부재)
  // 부재=apply로 해석해야 한다(spec §6.4). 명시 false만 무시로 프리필.
  const [applyScenarioThink, setApplyScenarioThink] = useState(
    initial ? (initial.profile.apply_scenario_think_time ?? true) : false,
  );
  const [envEntries, setEnvEntries] = useState<EnvEntry[]>(() =>
    initial ? Object.entries(initial.env).map(([key, value]) => ({ key, value })) : [],
  );
  const [measurePhases, setMeasurePhases] = useState(initial?.profile.measure_phases ?? false);
  // 상세 모드 예측 술어 — mode 초기값·advancedOpen 초기값 양쪽에서 재사용.
  function advancedPrefill(init: RunPrefill | undefined): boolean {
    const iC = init?.profile.criteria ?? undefined;
    const iCriteria = criteriaStateFrom(iC);
    const iTT = init?.profile.think_time;
    return (
      criteriaHasValue(iCriteria) ||
      iTT != null ||
      init?.profile.think_seed != null ||
      (init?.profile.measure_phases ?? false) ||
      (init?.profile.http_timeout_seconds != null &&
        init.profile.http_timeout_seconds !== DEFAULT_HTTP_TIMEOUT_SECONDS) ||
      (init != null &&
        connectDiffersFromDefault(
          init.profile.connect_timeout_seconds != null
            ? String(init.profile.connect_timeout_seconds)
            : "",
          init.profile.http_timeout_seconds ?? DEFAULT_HTTP_TIMEOUT_SECONDS,
        )) ||
      (hasLoop &&
        init?.profile.loop_breakdown_cap != null &&
        init.profile.loop_breakdown_cap !== 256)
    );
  }
  const { basis: defaultBasis, ready: defaultReady } = useDefaultLatencyBasis();
  const [basisChoice, setBasisChoice] = useState<LatencyBasis | null>(
    initial ? profileBasis(initial.profile) : null,
  );
  const latencyBasis = basisChoice ?? defaultBasis;
  // 준비 스텝 실행 방식. null = 아직 고르지 않음 → 매 렌더 `autoSetupShare`가 정한 것을 쓴다.
  // 고른 값 안의 `share: null`은 「슬롯·VU마다 한 번씩」을 고른 것이다. 프리셋·다시 실행은 저장된 값이 고른 값이다.
  const [setupChoice, setSetupChoice] = useState<{ share: SetupShare | null } | null>(
    initial ? { share: initial.profile.setup_share ?? null } : null,
  );
  const [connectionMode, setConnectionMode] = useState<ConnectionMode>(
    initial?.profile.connection_mode ?? "reuse",
  );

  // 상세 모드를 열어야 하는지 판단 — profile + env 기준. loadPreset과 mode 초기값에서 공유.
  // 단방향 전환(상세→간단은 이 술어로 강제하지 않음).
  function opensDetailed(profile: Profile, env: Record<string, string>): boolean {
    return (
      advancedPrefill({ profile, env }) ||
      deriveLoadMode(profile).rateMode !== "fixed" ||
      (profile.steady?.discard_seconds ?? 0) > 0 ||
      profile.steady?.target != null ||
      Number(profile.worker_count ?? 1) > 1 ||
      Object.keys(env).length > 0 ||
      seedBindingsFrom(profile).length > 0 ||
      profile.jennifer != null ||
      profileBasis(profile) !== defaultBasis
    );
  }
  // '판정·고급' 단일 토글(SLO·페이싱·진단 통합, spec §6.1). 시드된 비기본값이 접힌
  // 그룹에 숨지 않게, 하나라도 있으면 펼친 채 시작.
  const [advancedOpen, setAdvancedOpen] = useState(() => advancedPrefill(initial));
  // 간단/상세 모드. 시드된 값이 상세-전용이면 상세로 시작.
  const [jenInit] = useState<JenniferFieldsValue>(() => {
    if (initial) return initialJenniferValue(initial.profile.jennifer, regConn);
    const remembered = regConn ? readRememberedSelection() : null;
    if (regConn && remembered !== null && remembered !== "none") {
      const r = selectionFromConfig(remembered, regConn.id);
      if (r.kind === "selection") return initialJenniferValue(remembered, regConn);
    }
    return initialJenniferValue(undefined, regConn);
  });
  const jen = useJenniferFieldsState(regConn, jenInit);
  const jenValue = jen.value;
  const [jenOpen, setJenOpen] = useState(() => jenniferHasValue(jenInit));
  const [jenSaveError, setJenSaveError] = useState<string | null>(null);
  const [savingBaselines, setSavingBaselines] = useState(false);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);
  const [mode, setMode] = useState<"simple" | "detailed">(() =>
    (initial != null ? opensDetailed(initial.profile, initial.env) : jenniferHasValue(jenInit))
      ? "detailed"
      : "simple",
  );
  // 다중 데이터 바인딩. 레거시 단일 data_binding은 한 카드로 복원(읽기 호환).
  const [bindings, setBindings] = useState<DataBinding[]>(seedBindingsFrom(initial?.profile));
  // 패널이 마지막으로 알린 것: 바인딩마다 자동 연결이 끝났는가(열 정보를 기다리는 동안은 아니다).
  const [bindingsSettled, setBindingsSettled] = useState<boolean[]>([]);
  const onBindings = useCallback((next: DataBinding[], settled: boolean[]) => {
    setBindings(next);
    setBindingsSettled(settled);
  }, []);
  // DataBindingPanel이 화면에 나올 때 읽는 값.
  // bumping panelKey remounts the panel so it re-seeds from the loaded preset's bindings.
  const [bindingSeed, setBindingSeed] = useState({ bindings, settled: bindingsSettled });
  const [panelKey, setPanelKey] = useState(0);
  /** 모드는 여기서만 바꾼다 — 「상세」를 떠나면 패널이 사라지므로 고친 바인딩을 남겨 둔다. */
  const changeMode = useCallback(
    (next: "simple" | "detailed") => {
      if (mode === "detailed" && next === "simple")
        setBindingSeed({ bindings, settled: bindingsSettled });
      setMode(next);
    },
    [mode, bindings, bindingsSettled],
  );
  // 설정이 mount 뒤에 도착하면 지금 값과 진짜 기본값을 그때 견준다(상세로만 단방향).
  const basisChecked = useRef(false);
  const basisSeeded = useRef(false);
  useEffect(() => {
    if (!defaultReady || basisChecked.current) return;
    basisChecked.current = true;
    if ((initial || basisSeeded.current) && latencyBasis !== defaultBasis) changeMode("detailed");
  }, [defaultReady, defaultBasis, latencyBasis, initial, changeMode]);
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
  // B-2 environment overlay. Prefill (preset/retry) is override-only (env = none):
  // the stored env is already a resolved snapshot, so it seeds envEntries with no base.
  const [selectedEnvId, setSelectedEnvId] = useState<string | null>(null);
  const selectedEnv = useEnvironment(selectedEnvId ?? undefined);
  const baseVars = selectedEnv.data?.vars ?? {};

  // loadedPresetId / presetName: used by save/rename/delete preset controls.
  const [loadedPresetId, setLoadedPresetId] = useState<string | null>(null);
  // 1b: 드롭다운 표시는 render-derived (loadedPresetId 미클리어 — rename/delete 보존).
  const [presetSnapshotKey, setPresetSnapshotKey] = useState<string>("");
  const [presetLoadTick, setPresetLoadTick] = useState(0);
  const [presetName, setPresetName] = useState("");
  const [presetError, setPresetError] = useState<string | null>(null);

  const presets = usePresets(scenarioId);
  const sizePresetAnchor = usePriorClosedRunAnchor(scenarioId);
  const pool = usePoolWorkers();
  const datasetsQ = useDatasets();
  const setupRadioName = useId();
  const setupSectionId = useId();
  const qc = useQueryClient();

  // Stable ids for Field+Input pairs (B3). Must be at hook call site (Rules of Hooks).
  const labelFieldId = useId();
  const thinkMinId = useId();
  const thinkMaxId = useId();
  const thinkHintId = useId();
  const thinkSeedId = useId();
  const httpTimeoutId = useId();
  const connectTimeoutId = useId();
  const connectTimeoutHintId = useId();
  const loopCapId = useId();
  const loopCapHintId = useId();

  async function loadPreset(id: string) {
    if (!id) return;
    setPresetError(null);
    try {
      const p = await qc.fetchQuery({
        queryKey: queryKeys.preset(id),
        queryFn: () => getPreset(id),
      });
      const prof = normalizeProfile(p.profile);
      basisSeeded.current = true;
      setBasisChoice(profileBasis(prof));
      setSetupChoice({ share: prof.setup_share ?? null });
      setConnectionMode(prof.connection_mode ?? "reuse");
      setVus(prof.vus || DEFAULT_VUS);
      const pseed = steadyFormSeed(prof);
      setDuration(pseed.duration);
      setRampUp(pseed.rampUp);
      setRampOpen(pseed.rampOpen);
      setDiscard(pseed.discard);
      setLoopCap(prof.loop_breakdown_cap);
      setHttpTimeout(prof.http_timeout_seconds);
      const presetConnect =
        prof.connect_timeout_seconds != null ? String(prof.connect_timeout_seconds) : "";
      setConnectChoice(presetConnect);
      setEnvEntries(
        Object.entries(envValueToRecord(p.env)).map(([key, value]) => ({ key, value })),
      );
      const b = seedBindingsFrom(prof);
      setBindings(b);
      setBindingSeed({ bindings: b, settled: [] });
      setPanelKey((k) => k + 1);
      const pc = criteriaStateFrom(prof.criteria ?? undefined);
      setCriteriaState(pc);
      const ptt = prof.think_time ?? undefined;
      setThinkMin(numToStr(ptt?.min_ms));
      setThinkMax(numToStr(ptt?.max_ms));
      setThinkSeed(numToStr(prof.think_seed ?? undefined));
      // §B21 ② fix: think 무시 토글도 프리셋 값으로 재시딩(apply-skip-when-true라
      // 부재=apply). 우리 필드는 실제 부하를 바꾸므로 measure_phases(관측-only)의
      // 의도적 제외와 달리 반드시 재시딩해야 한다 — 안 하면 apply 프리셋 로드 후에도
      // 토글이 이전 값(대개 무시)에 머물러 조용히 다른 부하를 낸다.
      setApplyScenarioThink(prof.apply_scenario_think_time ?? true);
      // 프리셋의 비기본 고급 값이 접힌 그룹에 숨지 않게 펼침. measure_phases는 의도적
      // 제외 — loadPreset이 measurePhases state를 시드하지 않는 기존 갭이 있어(수정은
      // U1b 범위 밖), 조건에 넣으면 "펼쳤는데 체크박스 꺼짐" 불일치가 생긴다.
      if (
        criteriaHasValue(pc) ||
        ptt != null ||
        prof.think_seed != null ||
        prof.http_timeout_seconds !== DEFAULT_HTTP_TIMEOUT_SECONDS ||
        connectDiffersFromDefault(presetConnect, prof.http_timeout_seconds) ||
        (hasLoop && prof.loop_breakdown_cap !== 256)
      ) {
        setAdvancedOpen(true);
      }
      // 모드 역도출은 deriveLoadMode 단일화 (vu_stages → closed+curve, stages → open+curve, etc.)
      const mode = deriveLoadMode(prof);
      setLoadModel(mode.loadModel);
      setRateMode(mode.rateMode);
      mixForm.reset(prof.request_mix ?? null);
      setStair(prof.stair ? stairDraftFromConfig(prof.stair) : STAIR_DEFAULTS);
      const ptarget = fixedTarget(prof);
      if (ptarget != null) setTargetRps(String(ptarget));
      if (prof.max_in_flight != null) setMaxInFlight(String(prof.max_in_flight));
      if (prof.worker_count != null) setWorkerCount(String(prof.worker_count));
      else setWorkerCount("1");
      const curveStages = prof.vu_stages?.length ? prof.vu_stages : prof.stages;
      if (curveStages && curveStages.length > 0) {
        setStages(
          curveStages.map((s) => ({
            target: String(s.target),
            duration_seconds: String(s.duration_seconds),
          })),
        );
      }
      const jv = initialJenniferValue(prof.jennifer, regConn);
      jen.reset(jv);
      setJenSaveError(null);
      if (jenniferHasValue(jv)) setJenOpen(true);
      setRampDown(prof.ramp_down ?? "graceful");
      setGracefulCap(
        prof.graceful_ramp_down_seconds != null ? String(prof.graceful_ramp_down_seconds) : "",
      );
      // Fix-1b: 프리셋이 상세-전용 설정(바인딩·곡선·멀티워커·env·고급)을 포함하면
      // 간단 모드였어도 상세로 단방향 전환. 역방향(상세→간단) 강제는 없음.
      if (opensDetailed(prof, envValueToRecord(p.env))) changeMode("detailed");
      setLoadedPresetId(id);
      setPresetName(p.name);
      // run-identity §8: 라벨이 비어 있을 때만 프리셋 이름으로 시드 — 사용자가 이미
      // 입력한 라벨은 no-clobber(프리셋 name-echo가 덮지 않음).
      setLabel((cur) => (cur.trim() ? cur : p.name));
      setPresetLoadTick((t) => t + 1); // 1b: commit 후 스냅샷 재캡처 트리거
    } catch (e) {
      setPresetError((e as Error).message);
    }
  }

  const createPreset = useCreatePreset(scenarioId);
  const updatePreset = useUpdatePreset(scenarioId);
  const deletePreset = useDeletePreset(scenarioId);

  const mutation = useCreateRun();

  // 풀 과부하 가드: 용량 409는 가운데 팝업(CapacityConflictDialog)이 받는다.
  const { conflict, cancel: cancelConflict } = useCapacityConflict(mutation);
  // 팝업을 닫으면 초점을 실행 버튼으로 — Button은 ref를 받지 않아 감싼 칸에서 찾는다.
  const footerActionsRef = useRef<HTMLDivElement>(null);

  const criteriaErrs = useMemo(() => criteriaErrors(criteria), [criteria]);
  const stepOptions = useMemo<StepOption[]>(() => {
    if (!scenario) return [];
    return flattenHttpSteps(scenario.steps).map((s) => ({
      id: s.id,
      label: `${s.name || s.id} (${s.request.method} ${s.request.url || "—"})`,
    }));
  }, [scenario]);
  // D(test-run 검증)는 여기 관여하지 않는다 — evaluateTrust가 그 상태를 받지 않으므로
  // 지문·브라우저 저장소 경로가 이 화면에 아예 없다(spec D19/FR1).
  const trust = useMemo(
    () => (scenario && isTrustApplicable(scenario) ? evaluateTrust(scenario) : null),
    [scenario],
  );
  // B 억제는 "바인딩 존재"가 아니라 "공급 여부"(spec P5): uncovered = B.vars − 매핑 var.
  // 엔진이 바인딩 행 키를 렌더 전에 iter_vars에 넣으므로(runner.rs) 공급된 변수의 참조는
  // 실제로 해석된다 — 공급 안 된 변수가 남으면 결과 문구(전멸/오분기), 전부 공급이면 등급
  // 한 줄. cond-only 변수는 bindingBlock(scanFlowVars가 cond 미스캔)에 안 걸려 제출이
  // 허용되므로 이 줄이 유일한 경고다(soft, D2 — 막지 않고 말만 정확히 한다).
  const trustBMode = useMemo(() => {
    const bVars = trust?.checks.find((c) => c.id === "undefined_vars")?.vars ?? [];
    const supplied = new Set(bindings.flatMap((b) => b.mappings.map((m) => m.var)));
    return bFailMode(bVars.filter((v) => !supplied.has(v.name)));
  }, [trust, bindings]);
  // Only meaningful while the cap control is shown (scenario has a loop step).
  const loopCapInvalid = hasLoop && (loopCap < 0 || loopCap > 10000);
  const httpTimeoutInvalid = httpTimeout < 1 || httpTimeout > 600;
  // 빈칸은 유효(미설정). 값이 있으면 1..600 정수 AND < httpTimeout.
  const connectTimeoutInvalid = isConnectTimeoutDraftInvalid(connectTimeout, httpTimeout);
  // Count of filled SLO inputs — shown as a hint on the toggle when collapsed so
  // active criteria aren't silently hidden.
  const sloActiveCount = criteriaActiveCount(criteria);
  // think_time requires both min & max (one alone is invalid); min ≤ max ≤ 600000.
  const thinkInvalid =
    (thinkMin.trim() !== "" || thinkMax.trim() !== "") &&
    (thinkMin.trim() === "" ||
      thinkMax.trim() === "" ||
      Number(thinkMin) < 0 ||
      Number(thinkMax) < Number(thinkMin) ||
      Number(thinkMax) > 600_000);
  const pacingActiveCount = [thinkMin, thinkMax, thinkSeed].filter((s) => s.trim() !== "").length;
  // '판정·고급' 접힘 힌트 카운트. 타임아웃·루프캡은 항상 값이 있는 기본 입력이라 제외.
  // open 모드에서는 think time 입력이 비노출·payload 미포함이라 계산에서 제외.
  const advancedActiveCount =
    sloActiveCount + (loadModel === "closed" ? pacingActiveCount : 0) + (measurePhases ? 1 : 0);
  // 판정·고급 접힘 힌트: measure는 이제 별도 섹션이라 collapse 힌트에서 제외 (R9·리뷰 A).
  const collapseHintCount =
    sloActiveCount +
    (loadModel === "closed" ? pacingActiveCount : 0) +
    // 연결 수립 타임아웃은 기본값(HTTP 타임아웃에서 도출)과 글자가 다를 때만 센다.
    (connectDiffersFromDefault(connectTimeout, httpTimeout) ? 1 : 0);
  // 간단 모드에서 숨겨진 상세 설정 수 (R6). measure는 advancedActiveCount 경유로만 — 이중 계수 금지.
  const detailedAppliedCount =
    advancedActiveCount +
    (rateMode !== "fixed" ? 1 : 0) +
    (Number(workerCount) > 1 ? 1 : 0) +
    (httpTimeout !== DEFAULT_HTTP_TIMEOUT_SECONDS ? 1 : 0) +
    (connectDiffersFromDefault(connectTimeout, httpTimeout) ? 1 : 0) +
    (hasLoop && loopCap !== 256 ? 1 : 0) +
    (loadModel === "closed" && rateMode === "curve" && rampDown !== "graceful" ? 1 : 0) +
    (loadModel === "closed" &&
    rateMode === "curve" &&
    rampDown === "graceful" &&
    gracefulCap.trim() !== ""
      ? 1
      : 0) +
    // Fix-1c: 데이터 바인딩이 활성 상태면 카운트에 포함 (간단 모드에선 패널이 숨겨짐).
    (bindings.length > 0 ? 1 : 0) +
    (jenniferHasValue(jenValue) ? 1 : 0) +
    (latencyBasis !== defaultBasis ? 1 : 0);
  // 이 시나리오에 think time이 있는가(§B21 ② 게이트) — 없으면 무시 토글 자체가 미렌더.
  const scHasThink = scenario ? scenarioHasThink(scenario) : false;
  // 모드 state를 모아 순수 헬퍼에 위임(필드 형태·검증). 나머지 state는 RunDialog 소유.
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
    requestMix: mixForm.config,
  };
  const loadErrs = loadModelErrors(loadState);
  const steadyBlock = steadyPlan(loadState);
  const { draft: mixDraft, config: mixConfig } = mixForm;
  const mixSlots = useMixSlots({
    scenarioId: isMix ? scenarioId : undefined,
    scenario: isMix ? scenario : null,
    plan: mixPreview.plan,
    workers: loadErrs.workerCountInvalid ? 1 : Math.max(1, Number(workerCount)),
    applyThink: applyScenarioThink,
  });
  // 실시간 요약 footer (R8). loadState가 곧 form 상태라 sum은 항상 라이브.
  const sum = runSummary(loadState, { draft: mixDraft, preview: mixPreview, slots: mixSlots });
  const mixLine = useMemo(
    () =>
      isMix && mixConfig !== null
        ? mixLinePoints(mixDraft ?? draftFromMix(mixConfig), mixPreview.plan)
        : null,
    [isMix, mixConfig, mixDraft, mixPreview.plan],
  );
  // StageCurvePreview용 숫자 변환 (string-draft → Stage[], 유효 행만)
  const stairConfig = rateMode === "stair" ? draftToStairConfig(stair) : null;
  const previewStages = (
    rateMode === "stair" ? (stairConfig ? expandStair(stairConfig) : []) : stages
  )
    .map((s) => ({ target: Number(s.target), duration_seconds: Number(s.duration_seconds) }))
    .filter(
      (s) =>
        Number.isFinite(s.target) && Number.isFinite(s.duration_seconds) && s.duration_seconds > 0,
    );
  const criteriaInvalid = hasCriteriaErrors(criteriaErrs);
  const jenErrors = jenniferErrors(jenValue);
  const jenShown = regConn !== null || jenValue.kind === "orphan";
  const hasSetup = scenario !== null && setupSteps(scenario).length > 0;
  const setupInput =
    hasSetup && scenario
      ? {
          scenario,
          ...loadFieldsForNotices({ loadModel, rateMode, vus, rampUp, stages, maxInFlight }),
          bindings,
          datasets: datasetsQ.data?.datasets ?? null,
          simpleMode: mode === "simple",
          poolMode: pool.data?.pool_mode === true,
        }
      : null;
  const setupAuto = setupChoice === null && setupInput ? autoSetupShare(setupInput) : null;
  const setupShare = setupChoice ? setupChoice.share : (setupAuto?.share ?? null);
  const setupView = setupInput ? setupShareView({ ...setupInput, selected: setupShare }) : null;
  const setupBlocked = setupView?.blocked === true;
  const focusSetupChoice = () => {
    document.getElementById(setupSectionId)?.scrollIntoView({ block: "center" });
    const v = setupShare === null ? "unit" : setupShare;
    const chosen = document.getElementById(`${setupRadioName}-${v}`) as HTMLInputElement | null;
    // 고른 줄을 쓸 수 없으면(비활성 라디오는 초점을 못 받는다) 고를 수 있는 첫 줄로
    const target =
      chosen && !chosen.disabled
        ? chosen
        : document.querySelector<HTMLInputElement>(
            `input[name="${setupRadioName}"]:not(:disabled)`,
          );
    target?.focus();
  };
  // 「상세 모드로 바꾸기」: 누른 단추가 사라지므로 모드가 바뀐 뒤 같은 칸의 라디오로 초점을 옮긴다
  const focusAfterSwitch = useRef(false);
  useEffect(() => {
    if (mode === "detailed" && focusAfterSwitch.current) {
      focusAfterSwitch.current = false;
      focusSetupChoice();
    }
  });
  const detailChipRef = useRef<HTMLButtonElement>(null);
  const { loadFieldsRef, datasetsRef, flowNotice, sequentialNotice, randomRequest } =
    useFlowNotices({
      flowCount,
      isMix,
      bindings,
      onMix: () => {
        changeMode("detailed");
        setLoadModel("open");
        setRateMode("mix");
      },
      onBindings: (next) => {
        setBindings(next);
        setBindingSeed((seed) => ({ ...seed, bindings: next }));
      },
      datasetsFallbackRef: detailChipRef,
    });
  const canSubmit =
    !conflict &&
    !setupBlocked &&
    !criteriaInvalid &&
    jenErrors.length === 0 &&
    !savingBaselines &&
    (loadModel === "open"
      ? rateMode === "stair" || rateMode === "mix"
        ? !loadErrs.stairInvalid &&
          !loadErrs.mixInvalid &&
          !loadErrs.maxInFlightInvalid &&
          !loadErrs.workerCountInvalid &&
          !loopCapInvalid &&
          !httpTimeoutInvalid &&
          !connectTimeoutInvalid &&
          bindingBlock.ok &&
          !mutation.isPending
        : rateMode === "curve"
          ? !loadErrs.maxInFlightInvalid &&
            !loadErrs.stagesInvalid &&
            !loadErrs.workerCountInvalid &&
            !loopCapInvalid &&
            !httpTimeoutInvalid &&
            !connectTimeoutInvalid &&
            bindingBlock.ok &&
            !mutation.isPending
          : !loadErrs.durationInvalid &&
            !loadErrs.steadyInvalid &&
            !loadErrs.targetRpsInvalid &&
            !loadErrs.maxInFlightInvalid &&
            !loadErrs.workerCountInvalid &&
            !loopCapInvalid &&
            !httpTimeoutInvalid &&
            !connectTimeoutInvalid &&
            bindingBlock.ok &&
            !mutation.isPending
      : rateMode === "curve"
        ? !loadErrs.stagesInvalid &&
          !loadErrs.gracefulCapInvalid &&
          !loopCapInvalid &&
          !httpTimeoutInvalid &&
          !connectTimeoutInvalid &&
          !thinkInvalid &&
          bindingBlock.ok &&
          !mutation.isPending
        : !loadErrs.vusInvalid &&
          !loadErrs.durationInvalid &&
          !loadErrs.rampInvalid &&
          !loadErrs.steadyInvalid &&
          !loopCapInvalid &&
          !httpTimeoutInvalid &&
          !connectTimeoutInvalid &&
          !thinkInvalid &&
          bindingBlock.ok &&
          !mutation.isPending);

  // Merge selected environment (base) under the per-run override rows. With no env
  // selected, baseVars is {} and this is byte-identical to the old loop.
  const env: Record<string, string> = resolveEnv(baseVars, envEntries);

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

  const hasSetupOrUnknown = scenario === null || setupSteps(scenario).length > 0;

  function buildProfile(): Profile {
    return buildProfileShared({
      hasLoop,
      loopCap,
      httpTimeout,
      bindings,
      loadState,
      criteria,
      measurePhases,
      applyScenarioThink,
      scenarioHasThink: scHasThink,
      connectTimeout,
      jennifer: jen.config,
      latencyBasis,
      connectionMode,
      // 시나리오를 못 읽으면(null) 시드된 값을 그대로, 준비 스텝이 없으면 키를 싣지 않는다.
      setupShare: hasSetupOrUnknown ? (setupShare ?? undefined) : undefined,
    });
  }

  // 오류 검사 → 고친 기준선 저장 → run 생성. 저장이 실패하면 run을 만들지 않는다.
  // 기준선은 저장에 성공하면 비우므로 풀 용량 부족 뒤의 다시 제출은 두 번 저장하지 않는다.
  async function startRun(profile: Profile, force = false) {
    if (loadErrs.mixInvalid || jenErrors.length > 0) return;
    setJenSaveError(null);
    const edits = jen.baselineEdits;
    if (Object.keys(edits).length > 0) {
      setSavingBaselines(true);
      try {
        await putJenniferBaselines(edits);
      } catch (e) {
        if (mounted.current) {
          setJenSaveError(ko.jennifer.baselineSaveFailed((e as Error).message));
          setSavingBaselines(false);
        }
        return;
      }
      if (!mounted.current) return;
      setSavingBaselines(false);
      jen.clearBaselineEdits();
      void qc.invalidateQueries({ queryKey: queryKeys.jenniferConnection() });
    }
    mutation.mutate(
      {
        scenarioId,
        profile,
        env,
        ...(force ? { force: true } : {}),
        ...(label.trim() ? { label: label.trim() } : {}),
      },
      {
        onSuccess: (run) => {
          if (regConn && jenValue.kind === "selection") {
            writeRememberedSelection(jen.config ?? "none");
          }
          onCreated(run.id);
        },
      },
    );
  }

  function currentInput(): PresetInput {
    return {
      name: presetName.trim(),
      profile: buildProfile(),
      env,
    };
  }

  function savePreset() {
    if (loadErrs.mixInvalid) return;
    const name = presetName.trim();
    if (!name) {
      setPresetError("프리셋 이름을 입력하세요");
      return;
    }
    setPresetError(null);
    const existing = presets.data?.find((p) => p.name === name);
    if (existing) {
      if (!window.confirm(`'${name}' 프리셋을 덮어쓸까요?`)) return;
      updatePreset.mutate(
        { id: existing.id, body: currentInput() },
        {
          onError: (e) => setPresetError((e as Error).message),
          onSuccess: () => {
            setLoadedPresetId(existing.id);
            setPresetLoadTick((t) => t + 1);
          },
        },
      );
    } else {
      createPreset.mutate(currentInput(), {
        onError: (e) => setPresetError((e as Error).message),
        onSuccess: (p) => {
          setLoadedPresetId(p.id);
          setPresetLoadTick((t) => t + 1);
        },
      });
    }
  }

  // NOTE (UX, spec §3 #12 deviation): rename PUTs currentInput() i.e. the live
  // form state — so editing the form after loading then renaming also persists
  // those edits ("save current state under a new name", not a pure metadata
  // rename). Intentional and safe (rename only offered when a preset is loaded).
  function renamePreset() {
    if (loadErrs.mixInvalid || !loadedPresetId) return;
    const next = window.prompt("새 이름", presetName)?.trim();
    if (!next) return;
    setPresetError(null);
    updatePreset.mutate(
      { id: loadedPresetId, body: { ...currentInput(), name: next } },
      {
        onError: (e) => setPresetError((e as Error).message),
        onSuccess: () => {
          setPresetName(next);
          setPresetLoadTick((t) => t + 1);
        },
      },
    );
  }

  function removePreset() {
    if (!loadedPresetId) return;
    if (!window.confirm(`'${presetName}' 프리셋을 삭제할까요?`)) return;
    setPresetError(null);
    deletePreset.mutate(loadedPresetId, {
      onError: (e) => setPresetError((e as Error).message),
      onSuccess: () => {
        setLoadedPresetId(null);
        setPresetName("");
      },
    });
  }

  // 1b: 현재 폼의 정규화 키 + latest-value ref (effect가 ref로 읽어 exhaustive-deps 회피).
  const currentProfileKey = JSON.stringify(buildProfile());
  const keyRef = useRef(currentProfileKey);
  keyRef.current = currentProfileKey;
  // load/save/rename이 commit된 뒤 그 시점 폼으로 스냅샷 캡처(단일 발화).
  // currentProfileKey를 dep에 넣지 말 것 — 매 수정마다 재캡처돼 드롭다운이 복귀 안 함.
  useEffect(() => {
    setPresetSnapshotKey(keyRef.current);
  }, [presetLoadTick]);
  const showsPreset = loadedPresetId !== null && currentProfileKey === presetSnapshotKey;
  // 창이 열린 동안 시나리오가 바뀌면 폼이 새 시나리오에 맞춰진다(데이터셋 칸은 몇 번에 나눠 알린다).
  // 사용자가 누르거나 고치기 전까지의 변화는 고친 것이 아니므로 스냅샷도 따라간다.
  const refitting = useRef(false);
  const before = useRef({ scenario, showsPreset });
  useLayoutEffect(() => {
    if (before.current.scenario !== scenario && before.current.showsPreset)
      refitting.current = true;
    if (refitting.current) setPresetSnapshotKey(currentProfileKey);
    before.current = { scenario, showsPreset: showsPreset || refitting.current };
  }, [scenario, currentProfileKey, showsPreset]);
  const endRefit = () => {
    refitting.current = false;
  };

  // 정밀계기 룩 — 섹션 타이틀 eyebrow 스타일 (RunDialog 국소)
  const eyebrowCls = "text-[10px] font-semibold uppercase tracking-[0.15em] text-slate-500";

  return (
    <div
      className="border border-slate-200 rounded-md p-4 bg-white shadow-sm"
      onClickCapture={endRefit}
      onChangeCapture={endRefit}
    >
      <div className="flex items-center justify-between mb-3">
        <h3 className="text-lg font-semibold">{ko.runDialog.title}</h3>
        <Segmented
          value={mode}
          onChange={changeMode}
          options={[
            { value: "simple", label: ko.runDialog.modeSimple },
            { value: "detailed", label: ko.runDialog.modeDetail },
          ]}
          ariaLabel={ko.runDialog.modeAria}
        />
      </div>
      {/* 최종 리뷰 M6 fix: 형제들과 동일한 Field 프리미티브(ui/src/components/ui/CLAUDE.md
          "caller-소유 id 주입 계약") — htmlFor/label이 접근명을 제공하므로 중복 aria-label 제거. */}
      <Field label={ko.runDialog.labelField} htmlFor={labelFieldId}>
        <Input
          id={labelFieldId}
          value={label}
          onChange={(e) => setLabel(e.target.value)}
          maxLength={RUN_LABEL_MAX_CHARS}
          placeholder={ko.runDialog.labelPlaceholder}
        />
      </Field>
      {scenarioChangedWarning && (
        <Callout variant="warn" role="alert" className="mb-3">
          이 시나리오는 이 run 이후 수정됨 — 설정이 안 맞을 수 있습니다.
        </Callout>
      )}
      {presets.data && presets.data.length > 0 && (
        <div className="mb-3 flex items-center gap-2">
          <label
            className="text-sm text-slate-600 shrink-0 whitespace-nowrap"
            htmlFor="load-preset"
          >
            프리셋 불러오기
          </label>
          <Select
            id="load-preset"
            aria-label={ko.runDialog.loadPresetAria}
            value={showsPreset ? loadedPresetId : ""}
            onChange={(e) => {
              if (e.target.value) void loadPreset(e.target.value);
            }}
          >
            <option value="">— 선택 —</option>
            {presets.data.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}
              </option>
            ))}
          </Select>
        </div>
      )}
      {presetError && (
        <Callout variant="error" role="alert" className="mb-3">
          프리셋 오류: {presetError}
        </Callout>
      )}
      {/* 그룹 1: 부하 정의 — 항상 펼침 */}
      <Section
        index={1}
        title={<span className={eyebrowCls}>{ko.runDialog.sectionLoadTitle}</span>}
        badge={<Badge tone="required">{ko.common.required}</Badge>}
      >
        {!loadErrs.mixInvalid && (
          <p className="mb-2 text-xs text-accent-700">{ko.runDialog.recommendedNotice}</p>
        )}
        <div ref={loadFieldsRef}>
          <LoadModelFields
            mix={{ form: mixForm, preview: mixPreview, scenario, slots: mixSlots }}
            notice={flowNotice}
            setupLine={
              setupView ? (
                <SetupRunsLine view={setupView} selected={setupShare} onChange={focusSetupChoice} />
              ) : undefined
            }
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
            setStages={setStages}
            stair={stair}
            setStair={setStair}
            rampDown={rampDown}
            setRampDown={setRampDown}
            gracefulCap={gracefulCap}
            setGracefulCap={setGracefulCap}
            errs={loadErrs}
            sizingScenarioId={scenarioId}
            sizingScenario={scenario}
            sizingEnv={env}
            sizePresetAnchor={sizePresetAnchor}
            onApplyVus={setVus}
            onApplyMaxInFlight={(n) => setMaxInFlight(String(n))}
            workerCount={workerCount}
            setWorkerCount={setWorkerCount}
            onApplyWorkerCount={(n) => setWorkerCount(String(n))}
            httpTimeout={httpTimeout}
            poolMode={pool.data?.pool_mode}
            applyScenarioThink={applyScenarioThink}
            onApplyScenarioThinkChange={setApplyScenarioThink}
            scenarioHasThink={scHasThink}
            simpleMode={mode === "simple"}
            loadModelTiles
            numeric
          />
        </div>
        {/* R17: 간단 모드에서 곡선이 설정된 경우 읽기전용 카드 표시. rateMode는 절대 변경하지 않음. */}
        {mode === "simple" && rateMode === "curve" && previewStages.length > 0 && (
          <div className="mt-3 rounded border border-slate-200 bg-slate-50 p-3">
            <p className="text-sm font-medium">{ko.runDialog.curveCardTitle}</p>
            <p className="text-xs text-slate-500 mb-1">{ko.runDialog.curveCardHint}</p>
            {/* Fix-2: 카드 내 프리뷰는 장식용 — aria-hidden으로 SR 중복 억제.
                푸터의 role="img"가 유일한 SR 구술 지점. */}
            <div aria-hidden="true" className="h-20">
              <StageCurvePreview
                stages={previewStages}
                width={300}
                height={80}
                unit={loadModel === "closed" ? " VU" : undefined}
              />
            </div>
          </div>
        )}
        {/* 간단 모드에서 계단이 설정된 경우 읽기전용 카드. rateMode는 바꾸지 않는다. */}
        {mode === "simple" && loadModel === "open" && rateMode === "stair" && stairConfig && (
          <div className="mt-3 rounded border border-slate-200 bg-slate-50 p-3">
            <p className="text-sm font-medium">{ko.runDialog.stairCardTitle}</p>
            <p className="text-sm text-slate-700">
              {ko.runDialog.stairCard(
                stairConfig.targets.length,
                stairConfig.targets[0],
                stairConfig.targets[stairConfig.targets.length - 1],
                formatDurationKo(stairSummary(stairConfig).totalSeconds),
              )}
            </p>
            <p className="text-sm text-slate-700">{autoStopSummary(stairConfig)}</p>
            <p className="text-xs text-slate-500">{ko.runDialog.stairCardHint}</p>
          </div>
        )}
        {/* 간단 모드에서 요청별 목표가 설정된 경우 읽기전용 카드. rateMode는 바꾸지 않는다. */}
        {mode === "simple" && isMix && (
          <>
            <MixNotices notices={mixForm.notices} className="mt-3" />
            <div className="mt-3 rounded border border-slate-200 bg-slate-50 p-3 [overflow-wrap:anywhere] [word-break:keep-all]">
              <p className="text-sm font-semibold">{ko.mixRun.cardTitle}</p>
              <p className="text-sm text-slate-700">{sum.main.map((seg) => seg.text).join("")}</p>
              <p className="mt-1 text-xs text-slate-500">
                {loadErrs.mixInvalid
                  ? ko.mixRun.cardEdit
                  : `${ko.mixRun.cardEdit} ${ko.mixRun.cardRuns}`}
              </p>
            </div>
          </>
        )}
      </Section>
      {pool.data?.pool_mode
        ? (() => {
            const idle = pool.data.workers.filter((w) => !w.drained && !w.busy);
            const idleCapacity = idle.reduce(
              (sum, w) => sum + Math.max(w.capacity_override ?? w.capacity_vus, 1),
              0,
            );
            const drainedCount = pool.data.workers.filter((w) => w.drained && !w.busy).length;
            const closedFixed = loadModel === "closed" && rateMode === "fixed";
            const closedCurve = loadModel === "closed" && rateMode === "curve";
            const isOpenLoop = loadModel === "open";
            const curvePeak = closedCurve ? peakStageTarget(stages) : null; // number | null
            const overClosed = closedFixed && Number(vus) > idleCapacity;
            const overOpen =
              isOpenLoop && maxInFlight.trim() !== "" && Number(maxInFlight) > idleCapacity;
            const overCurve = closedCurve && curvePeak != null && curvePeak > idleCapacity;
            const over = overClosed || overOpen || overCurve;
            return (
              <div className="mb-4">
                <p className="text-sm text-slate-600">
                  {ko.workers.poolPreview(idle.length)} ·{" "}
                  {ko.capacityGuard.totalCapacity(idleCapacity)}
                  {drainedCount > 0 ? " " + ko.workers.poolPreviewDrained(drainedCount) : ""}
                </p>
                {over ? (
                  <Callout variant="warn" role="status">
                    {overCurve
                      ? ko.capacityGuard.overHintCurve(idleCapacity)
                      : overOpen
                        ? ko.capacityGuard.overHintOpen(idleCapacity)
                        : ko.capacityGuard.overHint(idleCapacity)}
                  </Callout>
                ) : null}
              </div>
            );
          })()
        : null}

      {/* 그룹 2: 환경 — 항상 펼침 */}
      <Section
        index={2}
        divider
        title={<span className={eyebrowCls}>{ko.runDialog.sectionEnvTitle}</span>}
        badge={<Badge tone="optional">{ko.common.optional}</Badge>}
      >
        <EnvironmentPicker
          selectedEnvId={selectedEnvId}
          onSelect={setSelectedEnvId}
          baseVars={baseVars}
          overrides={envEntries}
          onOverridesChange={setEnvEntries}
          showOverrides={mode === "detailed"}
        />
      </Section>

      {/* 그룹 3: 데이터셋 바인딩 — 상세+시나리오 존재 시만 */}
      {mode === "detailed" && scenario && (
        <Section
          index={3}
          divider
          title={<span className={eyebrowCls}>{ko.runDialog.sectionDatasetTitle}</span>}
          badge={<Badge tone="optional">{ko.common.optional}</Badge>}
        >
          {sequentialNotice}
          <div ref={datasetsRef}>
            <DataBindingPanel
              key={panelKey}
              scenario={scenario}
              initialBindings={bindingSeed.bindings}
              settled={bindingSeed.settled}
              randomRequest={randomRequest}
              onChange={onBindings}
              onValidityChange={onBindingValidity}
            />
          </div>
        </Section>
      )}
      {mode === "simple" && sequentialNotice}

      {/* 준비 스텝 칸 — 시나리오에 준비 스텝이 있을 때만(간단·상세 공통, setup-share) */}
      {setupView && (
        <Section
          index={mode === "detailed" ? 4 : 3}
          divider
          title={<span className={eyebrowCls}>{ko.runDialog.setupShare.sectionTitle}</span>}
          badge={<Badge tone="optional">{ko.common.optional}</Badge>}
        >
          <div id={setupSectionId}>
            <SetupShareField
              view={setupView}
              selected={setupShare}
              auto={setupAuto}
              onSelect={(share) => setSetupChoice({ share })}
              onSwitchToDetailed={() => {
                focusAfterSwitch.current = true;
                changeMode("detailed");
              }}
              radioName={setupRadioName}
              notices={
                scenario && (
                  <SetupNotices
                    variant="embedded"
                    scenario={scenario}
                    {...loadFieldsForNotices({
                      loadModel,
                      rateMode,
                      vus,
                      rampUp,
                      stages,
                      maxInFlight,
                    })}
                    bindings={bindings}
                  />
                )
              }
            />
          </div>
        </Section>
      )}

      {/* 연결 방식 — 간단·상세 공통 */}
      <Section
        index={(mode === "detailed" ? 4 : 3) + (hasSetup ? 1 : 0)}
        divider
        title={<span className={eyebrowCls}>{ko.connectionMode.title}</span>}
      >
        <ConnectionModeField
          value={connectionMode}
          onChange={setConnectionMode}
          scenario={scenario}
          loadState={loadState}
          mixPlan={mixPreview.fresh ? mixPreview.plan : null}
          availablePcs={availablePcs(pool.data, "now")}
        />
      </Section>

      {/* 그룹 4: 측정 — 상세-only (R13·R14③) */}
      {mode === "detailed" && (
        <Section
          index={hasSetup ? 6 : 5}
          divider
          title={<span className={eyebrowCls}>{ko.runDialog.sectionMeasureTitle}</span>}
          badge={<Badge tone="optional">{ko.common.optional}</Badge>}
        >
          <div className="flex items-start gap-3 rounded-lg border border-slate-200 p-3">
            <button
              type="button"
              role="switch"
              aria-checked={measurePhases}
              aria-label={ko.runDialog.measureTitle}
              onClick={() => setMeasurePhases(!measurePhases)}
              className={`relative mt-0.5 h-[22px] w-[38px] shrink-0 rounded-full transition-colors ${measurePhases ? "bg-accent-600" : "bg-slate-300"}`}
            >
              <span
                aria-hidden="true"
                className={`absolute top-0.5 h-[18px] w-[18px] rounded-full bg-white shadow transition-all ${measurePhases ? "left-[18px]" : "left-0.5"}`}
              />
            </button>
            <span className="flex flex-col">
              <span className="flex items-center gap-1 text-sm font-semibold">
                {ko.runDialog.measureTitle}
                <HelpTip label={ko.runDialog.measureTitle}>{ko.runDialog.measureHelp}</HelpTip>
              </span>
              <span className="text-xs text-slate-500">{ko.runDialog.measureDesc}</span>
            </span>
          </div>
          <div className="mt-3">
            <LatencyBasisField
              value={latencyBasis}
              defaultBasis={defaultBasis}
              onChange={setBasisChoice}
            />
          </div>
        </Section>
      )}

      {/* 그룹 5: 판정·고급 — Section 접힘(Section이 open 게이트 소유) */}
      {mode === "detailed" && (
        <Section
          index={hasSetup ? 7 : 6}
          divider
          title={<span className={eyebrowCls}>{ko.runDialog.sectionAdvancedTitle}</span>}
          badge={<Badge tone="optional">{ko.common.optional}</Badge>}
          collapsible
          open={advancedOpen}
          onToggle={() => setAdvancedOpen((v) => !v)}
          hint={collapseHintCount > 0 ? ko.runDialog.advancedSetHint(collapseHintCount) : undefined}
        >
          <>
            <h4 className={`mt-2 ${eyebrowCls}`}>
              {ko.runDialog.sectionSlo}
              <HelpTip label="SLO 설명">{ko.glossary.slo}</HelpTip>
            </h4>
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

            {loadModel === "closed" && (
              <>
                <h4 className={`mt-3 ${eyebrowCls}`}>
                  {ko.runDialog.sectionPacing}
                  <HelpTip label="think time 설명">{ko.glossary.thinkTime}</HelpTip>
                </h4>
                <div className="grid grid-cols-2 gap-2">
                  <Field label={ko.loadModel.thinkMin} htmlFor={thinkMinId}>
                    <Input
                      id={thinkMinId}
                      type="number"
                      min="0"
                      value={thinkMin}
                      onChange={(e) => setThinkMin(e.target.value)}
                      aria-invalid={thinkInvalid}
                      aria-describedby={
                        thinkInvalid ? `think-time-error ${thinkHintId}` : thinkHintId
                      }
                    />
                  </Field>
                  <Field label={ko.loadModel.thinkMax} htmlFor={thinkMaxId}>
                    <Input
                      id={thinkMaxId}
                      type="number"
                      min="0"
                      value={thinkMax}
                      onChange={(e) => setThinkMax(e.target.value)}
                      aria-invalid={thinkInvalid}
                      aria-describedby={
                        thinkInvalid ? `think-time-error ${thinkHintId}` : thinkHintId
                      }
                    />
                  </Field>
                  <Field label={ko.loadModel.thinkSeed} htmlFor={thinkSeedId}>
                    <Input
                      id={thinkSeedId}
                      type="number"
                      min="0"
                      value={thinkSeed}
                      onChange={(e) => setThinkSeed(e.target.value)}
                    />
                  </Field>
                </div>
                {thinkInvalid && (
                  <p id="think-time-error" className="mt-1 text-red-600 text-sm">
                    min ≤ max ≤ 600000, 둘 다 입력
                  </p>
                )}
                <p id={thinkHintId} className="mt-1 text-xs text-slate-500">
                  {ko.loadModel.thinkHint}
                </p>
              </>
            )}

            <h4 className={`mt-3 ${eyebrowCls}`}>{ko.runDialog.sectionDiag}</h4>
            {/* transport 타임아웃 2종 — 모든 모드 공통 */}
            <div className="max-w-xs">
              <Field label={ko.loadModel.httpTimeout} htmlFor={httpTimeoutId}>
                <Input
                  id={httpTimeoutId}
                  type="number"
                  min={1}
                  max={600}
                  value={httpTimeout}
                  onChange={(e) => setHttpTimeout(Number(e.target.value))}
                  aria-invalid={httpTimeoutInvalid}
                  aria-describedby={httpTimeoutInvalid ? "http-timeout-error" : undefined}
                />
              </Field>
              <Field
                label={ko.loadModel.connectTimeout}
                htmlFor={connectTimeoutId}
                hint={ko.loadModel.connectTimeoutHint}
                hintId={connectTimeoutHintId}
              >
                <Input
                  id={connectTimeoutId}
                  type="number"
                  min={1}
                  max={600}
                  value={connectTimeout}
                  onChange={(e) => setConnectChoice(e.target.value)}
                  placeholder={ko.loadModel.connectTimeoutPlaceholder}
                  aria-invalid={connectTimeoutInvalid}
                  aria-describedby={
                    connectTimeoutInvalid
                      ? `connect-timeout-error ${connectTimeoutHintId}`
                      : connectTimeoutHintId
                  }
                />
              </Field>
            </div>

            {hasLoop && (
              <Field
                label={ko.loadModel.loopCap}
                htmlFor={loopCapId}
                hint={ko.loadModel.loopCapHint}
                hintId={loopCapHintId}
              >
                <Input
                  id={loopCapId}
                  type="number"
                  min={0}
                  max={10000}
                  value={loopCap}
                  onChange={(e) => setLoopCap(Number(e.target.value))}
                  aria-invalid={loopCapInvalid}
                  aria-describedby={
                    loopCapInvalid ? `loop-cap-error ${loopCapHintId}` : loopCapHintId
                  }
                />
              </Field>
            )}

            {loopCapInvalid && (
              <p id="loop-cap-error" className="mb-3 text-red-600 text-sm">
                0 ~ 10000 사이여야 합니다.
              </p>
            )}

            {httpTimeoutInvalid && (
              <p id="http-timeout-error" className="mb-3 text-red-600 text-sm">
                {ko.validation.httpTimeout}
              </p>
            )}

            {connectTimeoutInvalid && (
              <p id="connect-timeout-error" className="mb-3 text-red-600 text-sm">
                {ko.validation.connectTimeout}
              </p>
            )}
          </>
        </Section>
      )}

      {/* 그룹 6: Jennifer 지표 수집 — 연결이 있거나 불러온 값이 있을 때만 */}
      {mode === "detailed" && jenShown && (
        <Section
          index={hasSetup ? 8 : 7}
          divider
          title={<span className={eyebrowCls}>{ko.jennifer.sectionTitle}</span>}
          badge={<Badge tone="optional">{ko.common.optional}</Badge>}
          collapsible
          open={jenOpen}
          onToggle={() => setJenOpen((v) => !v)}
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
            saveNoteKey="run"
          />
        </Section>
      )}

      {/* 그룹 6/7: 이 설정 저장 — 상세-only, 본문 최하단 (R7) */}
      {mode === "detailed" && (
        <Section
          index={(jenShown ? 8 : 7) + (hasSetup ? 1 : 0)}
          divider
          title={<span className={eyebrowCls}>{ko.runDialog.sectionSaveTitle}</span>}
          badge={<Badge tone="optional">{ko.common.optional}</Badge>}
        >
          <div className="mb-3 flex items-center gap-2">
            <Input
              className="w-48"
              aria-label={ko.runDialog.presetNameAria}
              placeholder="프리셋 이름"
              value={presetName}
              onChange={(e) => setPresetName(e.target.value)}
            />
            <button
              type="button"
              onClick={savePreset}
              disabled={
                createPreset.isPending ||
                updatePreset.isPending ||
                deletePreset.isPending ||
                criteriaInvalid ||
                setupBlocked ||
                loadErrs.mixInvalid
              }
              className="px-2 py-1 text-sm border border-slate-300 rounded disabled:opacity-50"
            >
              프리셋으로 저장
            </button>
            {loadedPresetId && (
              <>
                <button
                  type="button"
                  onClick={renamePreset}
                  disabled={
                    updatePreset.isPending || criteriaInvalid || setupBlocked || loadErrs.mixInvalid
                  }
                  className="text-slate-700 hover:underline text-sm disabled:opacity-50"
                >
                  이름 변경
                </button>
                <button
                  type="button"
                  onClick={removePreset}
                  disabled={deletePreset.isPending}
                  className="text-red-600 hover:underline text-sm disabled:opacity-50"
                >
                  프리셋 삭제
                </button>
              </>
            )}
          </div>
          {criteriaInvalid && <p className="text-xs text-red-600">{ko.criteria.presetBlocked}</p>}
        </Section>
      )}

      {jenSaveError && (
        <Callout variant="error" role="alert" className="mb-3">
          {jenSaveError}
        </Callout>
      )}

      {mutation.error && !(mutation.error instanceof PoolCapacityError) && (
        <Callout variant="error" role="alert" className="mb-3">
          {(mutation.error as Error).message}
        </Callout>
      )}

      {/* 간단 모드 적용-요약 칩 — 클릭하면 상세 모드 (R3·R6) */}
      {mode === "simple" && (
        <button
          ref={detailChipRef}
          type="button"
          onClick={() => changeMode("detailed")}
          className="mb-3 inline-flex items-center gap-1.5 rounded-md bg-accent-50 px-2.5 py-1 text-xs text-accent-700 hover:bg-accent-100"
        >
          <span aria-hidden="true">⚙</span>
          {ko.runDialog.appliedDetail(detailedAppliedCount)}
        </button>
      )}

      {(() => {
        // 접힌 그룹의 진단 값이 invalid면 인라인 에러 p가 DOM에 없어 사유가 안 보인다.
        // advancedOpen(펼침)이면 인라인 에러가 이미 보이므로 중복 표시 안 함.
        // 간단 모드(mode==="simple")에서도 숨겨진 invalid 값을 표면화 (R5).
        const blockedReasons: string[] = [
          ...(loadErrs.mixInvalid && mixReason !== null ? [mixReason] : []),
          ...(loadErrs.vusInvalid ? [ko.validation.vus] : []),
          ...(loadErrs.durationInvalid ? [ko.mixRun.errorLength] : []),
          ...(setupBlocked ? [ko.runDialog.setupShare.blockedReason] : []),
          ...(!bindingBlock.ok
            ? bindingBlock.reasons.map((r) => ko.runDialog.bindingReasonPrefix + r)
            : []),
          ...((mode === "simple" || !advancedOpen) && criteriaInvalid
            ? [ko.validation.criteria]
            : []),
          ...((mode === "simple" || !advancedOpen) && httpTimeoutInvalid
            ? [ko.validation.httpTimeout]
            : []),
          ...((mode === "simple" || !advancedOpen) && connectTimeoutInvalid
            ? [ko.validation.connectTimeout]
            : []),
          ...((mode === "simple" || !advancedOpen) && loopCapInvalid
            ? [ko.validation.loopCap]
            : []),
          ...((mode === "simple" || !advancedOpen) && loadModel === "closed" && thinkInvalid
            ? [ko.validation.think]
            : []),
          ...(mode === "simple" || !jenOpen ? jenErrors : []),
          ...(mode === "simple" && loadModel === "open" && loadErrs.workerCountInvalid
            ? [ko.validation.workerCount]
            : []),
          ...(mode === "simple" && loadErrs.steadyInvalid && steadyBlock.kind === "error"
            ? [ko.loadModel.steadyError(ko.loadModel.steadyReason[steadyBlock.reason])]
            : []),
        ];
        return (
          blockedReasons.length > 0 && (
            <Callout
              variant="warn"
              role="status"
              className="mb-3"
              title={ko.runDialog.blockedReasonsIntro}
            >
              <ul className="list-disc pl-5">
                {blockedReasons.map((r, i) => (
                  <li key={i}>{r}</li>
                ))}
              </ul>
            </Callout>
          )
        );
      })()}

      <NoMainStepsWarning scenario={scenario} />

      {trust && trust.level !== "good" && (
        <Callout variant="warn" role="status" className="mb-3">
          <div className="flex items-center justify-between gap-2">
            <span>
              <span aria-hidden="true">◈</span>{" "}
              {trustBMode === "annihilation"
                ? ko.trust.runDialogBFail
                : trustBMode === "misroute"
                  ? ko.trust.runDialogBFailCond
                  : ko.trust.runDialogLine(ko.trust.level[trust.level], trust.failed)}
            </span>
            {/* Router 비의존 — 기존 RunDialog 테스트 96곳에 Router가 없다. <Link> 금지. */}
            <a
              href={`/scenarios/${scenarioId}`}
              className="shrink-0 underline hover:text-amber-900"
            >
              {ko.trust.runDialogLink}
            </a>
          </div>
        </Callout>
      )}

      <CapacityConflictDialog
        conflict={conflict}
        pending={mutation.isPending || savingBaselines}
        onReduce={(p) => void startRun(p)}
        onForce={(p) => void startRun(p, true)}
        onRetry={(p) => void startRun(p)}
        onCancel={cancelConflict}
        restoreFocusTo={() => footerActionsRef.current?.querySelector("button") ?? null}
      />

      {/* 실행 요약 footer (R8): 좌측 요약 시그니처 + 우측 Run/취소 버튼 */}
      <div className="sticky bottom-0 z-10 bg-white border-t border-slate-200 pt-3 pb-3 mt-3 flex flex-wrap items-center justify-between gap-3">
        {/* 좌측: 강조 바 + 선택적 곡선 미리보기 + 요약 텍스트 */}
        <div className="flex min-w-[200px] flex-1 items-center gap-3">
          <span className="w-0.5 self-stretch rounded bg-accent-600" />
          {sum.tone !== "warn" && (
            <LoadShapePreview
              kind={mixLine ? "line" : sum.curve ? "curve" : "flat"}
              stages={sum.curve ? previewStages : undefined}
              points={mixLine ?? undefined}
              width={60}
              height={30}
              role="img"
              aria-label={
                sum.curve
                  ? loadModel === "closed"
                    ? ko.loadModel.curvePreviewAriaVu
                    : ko.loadModel.curvePreviewAriaRps
                  : ko.runDialog.loadShapeAria
              }
              className="shrink-0"
            />
          )}
          <span
            className={`text-sm [overflow-wrap:anywhere] [word-break:keep-all] ${
              sum.tone === "warn" ? "text-amber-700" : "text-slate-900"
            }`}
          >
            <span>
              {sum.main.map((seg, i) =>
                seg.bold ? (
                  <b key={i} className="font-bold tabular-nums">
                    {seg.text}
                  </b>
                ) : (
                  <span key={i}>{seg.text}</span>
                ),
              )}
            </span>
            {sum.sub && <span className="block text-xs text-slate-500">{sum.sub}</span>}
            {sum.notes.map((note) => (
              <span key={note} className="block text-xs text-amber-800">
                {note}
              </span>
            ))}
          </span>
        </div>
        {/* 우측: Run/취소 */}
        <div ref={footerActionsRef} className="flex gap-2 shrink-0">
          <Button onClick={() => void startRun(buildProfile())} disabled={!canSubmit}>
            {mutation.isPending || savingBaselines ? ko.runDialog.running : ko.runDialog.run}
          </Button>
          <Button variant="secondary" onClick={onCancel}>
            {ko.runDialog.cancel}
          </Button>
        </div>
      </div>
    </div>
  );
}
