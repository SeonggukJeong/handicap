import {
  keepPreviousData,
  useMutation,
  useQueries,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";
import { api, ApiError } from "./client";
import type { DatasetUploadOptions, TestRunBody } from "./client";
import { cloneName } from "../scenario/cloneName";
import { renameScenarioYaml } from "../scenario/yamlDoc";
import { createPreset, deletePreset, listPresets, updatePreset, type PresetInput } from "./presets";
import {
  createEnvironment,
  deleteEnvironment,
  getEnvironment,
  listEnvironments,
  updateEnvironment,
  type Environment,
  type EnvironmentInput,
} from "./environments";
import {
  createSchedule,
  deleteSchedule,
  getSchedule,
  listSchedules,
  scheduleEvents,
  updateSchedule,
  type ScheduleInput,
} from "./schedules";
import {
  createStepTemplate,
  deleteStepTemplate,
  listStepTemplates,
  updateStepTemplate,
  type StepTemplateInput,
} from "./stepTemplates";
import { deleteSetting, getSettings, putSetting } from "./settings";
import {
  LATENCY_BASIS_SETTING_KEY,
  basisFromSettingValue,
  type LatencyBasis,
} from "./latencyBasis";
import {
  deleteJenniferConnection,
  getJenniferConnection,
  getJenniferDomains,
  getRunJennifer,
  getRunJenniferPods,
  postRunJenniferPodSeries,
  putJenniferConnection,
} from "./jennifer";
import { useContext, useEffect, useMemo, useState } from "react";
import { PodQueueContext } from "../jennifer/report/podQueueContext";
import { listPoolWorkers, patchPoolWorker, excludePoolWorker } from "./pool";
import type {
  MixPreview,
  Profile,
  Report,
  ReportSampleName,
  RequestMix,
  RunStatus,
} from "./schemas";
import { markRunCreated } from "../onboarding/state";
import { hasPendingReports } from "../runs/pendingReports";
import { TERMINAL_STATUSES } from "../runs/runStatus";

export const queryKeys = {
  scenarios: () => ["scenarios"] as const,
  scenario: (id: string) => ["scenarios", id] as const,
  scenarioRuns: (id: string) => ["scenarios", id, "runs"] as const,
  run: (id: string) => ["runs", id] as const,
  runMetrics: (id: string) => ["runs", id, "metrics"] as const,
  runReport: (id: string, basis?: "steady" | "whole", sample?: ReportSampleName) =>
    ["runs", id, "report", basis ?? "default", sample ?? "default"] as const,
  workerHealthSeconds: (runId: string, workerId: string, reportsPending: boolean) =>
    ["run-worker-health-seconds", runId, workerId, reportsPending] as const,
  datasets: () => ["datasets"] as const,
  dataset: (id: string) => ["datasets", id] as const,
  datasetRows: (id: string, offset: number, limit: number) =>
    ["datasets", id, "rows", offset, limit] as const,
  presets: (scenarioId: string) => ["presets", scenarioId] as const,
  preset: (id: string) => ["preset", id] as const,
  environments: () => ["environments"] as const,
  environment: (id: string) => ["environments", id] as const,
  schedules: () => ["schedules"] as const,
  schedule: (id: string) => ["schedules", id] as const,
  scheduleEvents: (id: string) => ["schedules", id, "events"] as const,
  stepTemplates: () => ["step-templates"] as const,
  stepTemplate: (id: string) => ["step-templates", id] as const,
  settings: () => ["settings"] as const,
  poolWorkers: () => ["pool", "workers"] as const,
  jenniferConnection: () => ["jennifer", "connection"] as const,
  jenniferDomains: () => ["jennifer", "domains"] as const,
  runJennifer: (id: string) => ["run-jennifer", id] as const,
  runJenniferPods: (id: string, domainId: number) => ["run-jennifer-pods", id, domainId] as const,
  runJenniferPodSeries: (id: string, domainId: number, names: string[]) =>
    ["run-jennifer-pod-series", id, domainId, ...names] as const,
  version: () => ["version"] as const,
};

export function useVersion() {
  return useQuery({
    queryKey: queryKeys.version(),
    queryFn: api.getVersion,
    staleTime: Infinity,
  });
}

export function useScenarios() {
  return useQuery({ queryKey: queryKeys.scenarios(), queryFn: api.listScenarios });
}

export function useScenario(id: string | undefined) {
  return useQuery({
    queryKey: id ? queryKeys.scenario(id) : ["scenarios", "missing"],
    queryFn: () => api.getScenario(id!),
    enabled: Boolean(id),
  });
}

export function useCreateScenario() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ yaml, group }: { yaml: string; group?: string | null }) =>
      api.createScenario(yaml, group),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: queryKeys.scenarios() });
    },
  });
}

export function useCloneScenario() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({
      sourceYaml,
      sourceName,
      existingNames,
      sourceGroup,
    }: {
      sourceYaml: string;
      sourceName: string;
      existingNames: string[];
      sourceGroup?: string | null;
    }) => {
      const newName = cloneName(sourceName, existingNames);
      const newYaml = renameScenarioYaml(sourceYaml, newName);
      return api.createScenario(newYaml, sourceGroup);
    },
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: queryKeys.scenarios() });
    },
  });
}

export function useAssignScenarioGroup() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ ids, group }: { ids: string[]; group: string | null }) =>
      api.assignScenarioGroup(ids, group),
    // 다시 읽기를 기다린다 — 호출부의 onSuccess·mutateAsync는 새 목록이 든 뒤에 이어진다.
    onSuccess: () => qc.invalidateQueries({ queryKey: queryKeys.scenarios() }),
  });
}

export function useRenameScenarioGroup() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ from, to }: { from: string; to: string }) => api.renameScenarioGroup(from, to),
    // 다시 읽기를 기다린다 — 호출부의 onSuccess는 새 목록이 든 뒤에 돈다.
    onSuccess: () => qc.invalidateQueries({ queryKey: queryKeys.scenarios() }),
  });
}

export function useUpdateScenario(id: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ yaml, version }: { yaml: string; version: number }) =>
      api.updateScenario(id, yaml, version),
    onSuccess: (updated) => {
      qc.invalidateQueries({ queryKey: queryKeys.scenarios() });
      qc.setQueryData(queryKeys.scenario(id), updated);
    },
  });
}

/** 목록에 running run이 있으면 5s 폴링(stall 배지 신선도 — frozen last_metric_ts 오탐 방지),
 *  없으면 정지. 임계 120s ≫ 5s라 healthy 오탐 구조적 불가. G1b 목록 배지. */
export function runsRefetchInterval(
  data: { runs: { status: RunStatus }[] } | undefined,
): number | false {
  return data?.runs.some((r) => r.status === "running") ? 5000 : false;
}

export function useScenarioRuns(scenarioId: string | undefined) {
  return useQuery({
    queryKey: scenarioId ? queryKeys.scenarioRuns(scenarioId) : ["scenarios", "missing", "runs"],
    queryFn: () => api.listRunsForScenario(scenarioId!),
    enabled: Boolean(scenarioId),
    refetchInterval: (q) => runsRefetchInterval(q.state.data),
  });
}

export function useCreateRun() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({
      scenarioId,
      profile,
      env,
      force,
      label,
    }: {
      scenarioId: string;
      profile: Profile;
      env: Record<string, string>;
      force?: boolean;
      label?: string;
    }) => api.createRun(scenarioId, profile, env, { force, label }),
    onSuccess: (run) => {
      markRunCreated(); // U2 온보딩 ②: UI 경유 run 생성 성공 시 1회성 플래그
      qc.invalidateQueries({ queryKey: queryKeys.scenarioRuns(run.scenario_id) });
    },
  });
}

export function useRun(id: string | undefined) {
  return useQuery({
    queryKey: id ? queryKeys.run(id) : ["runs", "missing"],
    queryFn: () => api.getRun(id!),
    enabled: Boolean(id),
    // Poll at 1s while not terminal, or while a terminal run still awaits last reports.
    // Returning `false` stops polling.
    refetchInterval: (q) => {
      const data = q.state.data;
      if (!data) return 1000;
      if (!TERMINAL_STATUSES.includes(data.status)) return 1000;
      // query-core는 실패 뒤에도 간격을 다시 건다 — 끝난 run은 실패하면 되풀이하지 않는다.
      if (q.state.status === "error") return false;
      return hasPendingReports(data) ? 1000 : false;
    },
  });
}

// run-identity Task 7: 사후 라벨 편집(US4). invalidate 프리픽스 `runs(id)`가
// `["runs", id, "report"]`(runReport)까지 도달(spec C24) — 라벨을 포함한 리포트
// 파생 표면도 함께 신선해진다.
export function useUpdateRunLabel() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, label }: { id: string; scenarioId: string; label: string | null }) =>
      api.updateRunLabel(id, label),
    onSuccess: (_run, vars) => {
      qc.invalidateQueries({ queryKey: queryKeys.run(vars.id) }); // prefix → report까지
      qc.invalidateQueries({ queryKey: queryKeys.scenarioRuns(vars.scenarioId) });
    },
  });
}

export function useAbortRun(runId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: () => api.abortRun(runId),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: queryKeys.run(runId) });
    },
  });
}

export function useRunMetrics(id: string | undefined, paused: boolean) {
  return useQuery({
    queryKey: id ? queryKeys.runMetrics(id) : ["runs", "missing", "metrics"],
    queryFn: () => api.getRunMetrics(id!),
    enabled: Boolean(id),
    // Same 1s cadence while live; once paused (terminal status) refetch once and stop.
    refetchInterval: paused ? false : 1000,
  });
}

/** 이전 쿼리 키의 종류 다음 자리들이 `parts`와 모두 같을 때만 이전 데이터를 남긴다 — 다른 run·도메인의 값을 보여 주지 않는다. */
export function sameKeyPlaceholder(...parts: unknown[]) {
  return <T>(
    prev: T | undefined,
    prevQuery: { queryKey: readonly unknown[] } | undefined,
  ): T | undefined =>
    prevQuery !== undefined && parts.every((p, i) => prevQuery.queryKey[i + 1] === p)
      ? prev
      : undefined;
}

/** 기준 전환 중에는 같은 run의 이전 기준 리포트만 남긴다. run이 바뀌면 비운다. */
export function sameRunPlaceholder(id: string | undefined) {
  return sameKeyPlaceholder(id);
}

/** 마지막 보고가 덜 들어온 리포트만 다음에 열 때 다시 읽는다. 다 찬 리포트는 바뀌지 않는다. */
export function reportStaleTime(q: { state: { data?: Report } }): number {
  return q.state.data?.reports_pending ? 0 : Infinity;
}

export function useRunReport(
  id: string | undefined,
  terminal: boolean,
  basis?: "steady" | "whole",
  sample?: ReportSampleName,
) {
  return useQuery({
    queryKey: id ? queryKeys.runReport(id, basis, sample) : ["runs", "missing", "report"],
    queryFn: () => api.getRunReport(id!, basis, sample),
    placeholderData: sameRunPlaceholder(id),
    enabled: terminal && Boolean(id),
    refetchInterval: false,
    refetchOnWindowFocus: false,
    staleTime: reportStaleTime,
  });
}

export function useWorkerHealthSeconds(
  runId: string,
  workerId: string | null,
  enabled: boolean,
  reportsPending: boolean,
) {
  return useQuery({
    queryKey: queryKeys.workerHealthSeconds(runId, workerId ?? "", reportsPending),
    queryFn: () => api.getWorkerHealthSeconds(runId, workerId!),
    enabled: enabled && workerId !== null,
    placeholderData: sameKeyPlaceholder(runId, workerId),
    // 마지막 보고까지 받은 run의 값은 바뀌지 않는다 — 받기 전후는 키의 마지막 칸이 가른다.
    refetchInterval: false,
    refetchOnWindowFocus: false,
    staleTime: Infinity,
  });
}

export function useReports(runIds: string[]) {
  return useQueries({
    queries: runIds.map((id) => ({
      queryKey: queryKeys.runReport(id),
      queryFn: () => api.getRunReport(id),
      staleTime: reportStaleTime,
      refetchInterval: false as const,
    })),
  });
}

export function useDatasets() {
  return useQuery({ queryKey: queryKeys.datasets(), queryFn: api.listDatasets });
}

export function useDataset(id: string | undefined) {
  return useQuery({
    queryKey: id ? queryKeys.dataset(id) : ["datasets", "missing"],
    queryFn: () => api.getDataset(id!),
    enabled: Boolean(id),
  });
}

/** 미리보기 페이지 크기 옵션 (opt-in 슬라이스 R2 — 서버 limit 1–200 내). */
export const DATASET_ROWS_PAGE_SIZES = [10, 25, 50, 100] as const;
export const DATASET_ROWS_DEFAULT_PAGE_SIZE = 10;

export function useDatasetRows(id: string | undefined, offset: number, limit: number) {
  return useQuery({
    queryKey: id ? queryKeys.datasetRows(id, offset, limit) : ["datasets", "missing", "rows"],
    queryFn: () => api.getDatasetRows(id!, offset, limit),
    enabled: Boolean(id),
    placeholderData: keepPreviousData,
  });
}

export function useUploadDataset() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ file, opts }: { file: File; opts?: DatasetUploadOptions }) =>
      api.uploadDataset(file, opts),
    onSuccess: () => qc.invalidateQueries({ queryKey: queryKeys.datasets() }),
  });
}

export function useDeleteDataset() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, force }: { id: string; force?: boolean }) => api.deleteDataset(id, force),
    onSuccess: (result) => {
      if (result.deleted) qc.invalidateQueries({ queryKey: queryKeys.datasets() });
    },
  });
}

export function useDeleteScenario() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, force }: { id: string; force?: boolean }) => api.deleteScenario(id, force),
    onSuccess: (result) => {
      if (result.deleted) qc.invalidateQueries({ queryKey: queryKeys.scenarios() });
    },
  });
}

export function usePresets(scenarioId: string | undefined) {
  return useQuery({
    queryKey: scenarioId ? queryKeys.presets(scenarioId) : ["presets", "missing"],
    queryFn: () => listPresets(scenarioId!),
    enabled: Boolean(scenarioId),
  });
}

export function useCreatePreset(scenarioId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: PresetInput) => createPreset(scenarioId, input),
    onSuccess: () => qc.invalidateQueries({ queryKey: queryKeys.presets(scenarioId) }),
  });
}

export function useUpdatePreset(scenarioId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, body }: { id: string; body: PresetInput }) => updatePreset(id, body),
    onSuccess: () => qc.invalidateQueries({ queryKey: queryKeys.presets(scenarioId) }),
  });
}

export function useDeletePreset(scenarioId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => deletePreset(id),
    onSuccess: () => qc.invalidateQueries({ queryKey: queryKeys.presets(scenarioId) }),
  });
}

export function useEnvironments() {
  return useQuery({ queryKey: queryKeys.environments(), queryFn: listEnvironments });
}

export function useEnvironment(id: string | undefined) {
  return useQuery({
    queryKey: id ? queryKeys.environment(id) : ["environments", "missing"],
    queryFn: () => getEnvironment(id!),
    enabled: Boolean(id),
  });
}

// settle된 환경만 모은다 — 쿼리별 에러 격리(부분 결과 허용, spec R6 fail-soft).
// 모듈 스코프 정의: 인라인이면 combine identity가 매 렌더 바뀌어 내부 memo가 무효
// (참조 자체는 replaceEqualDeep이 지켜주지만 재계산 낭비, spec R1).
const combineEnvironments = (results: Array<{ data: Environment | undefined }>): Environment[] =>
  results.flatMap((r) => (r.data !== undefined ? [r.data] : []));

const ENV_FANOUT_CAP = 20;

export function useEnvironmentsWithVars(enabled: boolean): Environment[] {
  const list = useQuery({
    // 공유 useEnvironments()와 같은 queryKey — 캐시 공유, 시그니처는 비접촉 (spec R1)
    queryKey: queryKeys.environments(),
    queryFn: listEnvironments,
    enabled,
  });
  const topK = [...(list.data ?? [])]
    .sort((a, b) => b.updated_at - a.updated_at)
    .slice(0, ENV_FANOUT_CAP);
  return useQueries({
    queries: topK.map((s) => ({
      queryKey: queryKeys.environment(s.id),
      queryFn: () => getEnvironment(s.id),
      enabled,
    })),
    combine: combineEnvironments,
  });
}

export function useCreateEnvironment() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: EnvironmentInput) => createEnvironment(input),
    onSuccess: () => qc.invalidateQueries({ queryKey: queryKeys.environments() }),
  });
}

export function useUpdateEnvironment() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, input }: { id: string; input: EnvironmentInput }) =>
      updateEnvironment(id, input),
    onSuccess: (_data, vars) => {
      qc.invalidateQueries({ queryKey: queryKeys.environments() });
      qc.invalidateQueries({ queryKey: queryKeys.environment(vars.id) });
    },
  });
}

export function useDeleteEnvironment() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => deleteEnvironment(id),
    onSuccess: () => qc.invalidateQueries({ queryKey: queryKeys.environments() }),
  });
}

export function useSchedules() {
  return useQuery({ queryKey: queryKeys.schedules(), queryFn: listSchedules });
}

export function useSchedule(id: string | undefined) {
  return useQuery({
    queryKey: id ? queryKeys.schedule(id) : ["schedules", "missing"],
    queryFn: () => getSchedule(id as string),
    enabled: !!id,
  });
}

export function useScheduleEvents(id: string | undefined) {
  return useQuery({
    queryKey: id ? queryKeys.scheduleEvents(id) : ["schedules", "missing", "events"],
    queryFn: () => scheduleEvents(id as string),
    enabled: !!id,
  });
}

export function useCreateSchedule() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: ScheduleInput) => createSchedule(input),
    onSuccess: () => qc.invalidateQueries({ queryKey: queryKeys.schedules() }),
  });
}

export function useUpdateSchedule() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (vars: { id: string; input: ScheduleInput }) => updateSchedule(vars.id, vars.input),
    onSuccess: (_data, vars) => {
      qc.invalidateQueries({ queryKey: queryKeys.schedules() });
      qc.invalidateQueries({ queryKey: queryKeys.schedule(vars.id) });
      qc.invalidateQueries({ queryKey: queryKeys.scheduleEvents(vars.id) });
    },
  });
}

export function useDeleteSchedule() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => deleteSchedule(id),
    onSuccess: () => qc.invalidateQueries({ queryKey: queryKeys.schedules() }),
  });
}

export function useStepTemplates() {
  return useQuery({ queryKey: queryKeys.stepTemplates(), queryFn: listStepTemplates });
}

export function useCreateStepTemplate() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: StepTemplateInput) => createStepTemplate(input),
    onSuccess: () => qc.invalidateQueries({ queryKey: queryKeys.stepTemplates() }),
  });
}

export function useUpdateStepTemplate() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, input }: { id: string; input: StepTemplateInput }) =>
      updateStepTemplate(id, input),
    onSuccess: () => qc.invalidateQueries({ queryKey: queryKeys.stepTemplates() }),
  });
}

export function useDeleteStepTemplate() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => deleteStepTemplate(id),
    onSuccess: () => qc.invalidateQueries({ queryKey: queryKeys.stepTemplates() }),
  });
}

export function useSettings() {
  return useQuery({ queryKey: queryKeys.settings(), queryFn: getSettings });
}

export function useDefaultLatencyBasis(): { basis: LatencyBasis; ready: boolean } {
  const query = useSettings();
  const row = query.data?.find((s) => s.key === LATENCY_BASIS_SETTING_KEY);
  return { basis: basisFromSettingValue(row?.value), ready: !query.isPending };
}

export function usePutSetting() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ key, value }: { key: string; value: number }) => putSetting(key, value),
    onSuccess: () => qc.invalidateQueries({ queryKey: queryKeys.settings() }),
  });
}

export function useJenniferConnection() {
  return useQuery({ queryKey: queryKeys.jenniferConnection(), queryFn: getJenniferConnection });
}

export function usePutJenniferConnection() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: putJenniferConnection,
    gcTime: 0,
    onSuccess: () => qc.invalidateQueries({ queryKey: ["jennifer"] }),
  });
}

export function useDeleteJenniferConnection() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: deleteJenniferConnection,
    onSuccess: () => qc.invalidateQueries({ queryKey: ["jennifer"] }),
  });
}

export function useJenniferDomains(enabled: boolean) {
  return useQuery({
    queryKey: queryKeys.jenniferDomains(),
    queryFn: getJenniferDomains,
    enabled,
    retry: false,
    staleTime: 0,
  });
}

export function useRunJennifer(runId: string) {
  return useQuery({
    queryKey: queryKeys.runJennifer(runId),
    queryFn: ({ signal }) => getRunJennifer(runId, signal),
    refetchInterval: (q) => (q.state.data?.collecting ? 5000 : false),
    staleTime: (q) => (q.state.data?.collecting ? 0 : Infinity),
  });
}

/** 한 번에 하나만 나가는 줄(`PodQueueContext`)을 거친다 — 쿼리가 취소되면 신호가 줄에 닿아 아직 안 나간 호출은 건너뛴다. */
export function useRunJenniferPods(
  runId: string,
  domainId: number,
  opts: { enabled: boolean; front: boolean },
) {
  const queue = useContext(PodQueueContext);
  const key = `pods:${runId}:${domainId}`;
  // 앞줄로 보낼 때(목록을 펼침) 이미 뒷줄에서 기다리는 같은 호출을 올린다.
  useEffect(() => {
    if (opts.front) queue?.promote(key);
  }, [opts.front, queue, key]);
  return useQuery({
    queryKey: queryKeys.runJenniferPods(runId, domainId),
    queryFn: ({ signal }) =>
      queue
        ? queue.run((s) => getRunJenniferPods(runId, domainId, s), {
            signal,
            front: opts.front,
            key,
          })
        : getRunJenniferPods(runId, domainId, signal),
    enabled: opts.enabled,
    staleTime: Infinity,
    retry: false,
  });
}

export function useRunJenniferPodSeries(
  runId: string,
  domainId: number,
  names: string[],
  opts: { enabled: boolean; front: boolean },
) {
  const queue = useContext(PodQueueContext);
  const sorted = [...names].sort();
  return useQuery({
    queryKey: queryKeys.runJenniferPodSeries(runId, domainId, sorted),
    queryFn: ({ signal }) =>
      queue
        ? queue.run((s) => postRunJenniferPodSeries(runId, domainId, sorted, s), {
            signal,
            front: opts.front,
          })
        : postRunJenniferPodSeries(runId, domainId, sorted, signal),
    enabled: opts.enabled,
    // 같은 run·도메인에서 다른 pod를 받는 동안 옛 선을 쥐고 있는다 — 그리는 쪽이 지금 그릴 이름만 골라 쓰므로
    // 남는 pod의 선만 그대로 보인다. run·도메인이 바뀌면 쥐지 않는다.
    placeholderData: sameKeyPlaceholder(runId, domainId),
    staleTime: Infinity,
    retry: false,
  });
}

export function useResetSetting() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (key: string) => deleteSetting(key),
    onSuccess: () => qc.invalidateQueries({ queryKey: queryKeys.settings() }),
  });
}

export function useTestRun() {
  return useMutation({
    mutationFn: (body: TestRunBody) => api.createTestRun(body),
  });
}

/** sequential 모드 test-run — ephemeral이라 무invalidation (C-2 이디엄). */
export function useTestRunSequential() {
  return useMutation({
    mutationFn: (body: TestRunBody) => api.createTestRunSequential(body),
  });
}

export function usePoolWorkers() {
  return useQuery({
    queryKey: queryKeys.poolWorkers(),
    queryFn: listPoolWorkers,
    refetchInterval: (q) => (q.state.data?.pool_mode ? 3000 : false),
  });
}

export function usePatchPoolWorker() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, body }: { id: string; body: Parameters<typeof patchPoolWorker>[1] }) =>
      patchPoolWorker(id, body),
    onSuccess: () => qc.invalidateQueries({ queryKey: queryKeys.poolWorkers() }),
  });
}

export function useExcludePoolWorker() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, reason }: { id: string; reason: string }) => excludePoolWorker(id, reason),
    onSuccess: () => qc.invalidateQueries({ queryKey: queryKeys.poolWorkers() }),
  });
}

// ── 요청별 목표 미리보기 ──────────────────────────────────────────────────────

type MixPreviewPlan = NonNullable<MixPreview["plan"]>;

export type MixPreviewState = {
  plan: MixPreviewPlan | null; // 줄·시점 짜임이 지금과 같은 가장 최근 답
  fresh: boolean; // plan이 지금 값의 답인가
  pending: boolean; // 멈추기를 기다리는 시간도 포함
  failure: { kind: "rejected"; text: string } | { kind: "unknown" } | null;
  retry: () => void;
};

/** 한 번의 물음. `structure`가 지금과 다른 답은 다른 줄·시점에 붙으므로 버린다. */
type MixAsk = {
  id: string; // 짜임 + 보내는 값
  structure: string;
  scenarioId: string;
  shapeKey: string;
  scenarioKey: string;
  mix: RequestMix;
};

type MixAsked = { asked: MixAsk | null; held: { ask: MixAsk; plan: MixPreviewPlan } | null };

const PREVIEW_PAUSE_MS = 400;

/** `mix`가 null이면(오류가 있거나 요청별이 아님) 부르지 않는다. */
export function useRequestMixPreview(
  scenarioId: string | undefined,
  mix: RequestMix | null,
  shapeKey: string,
  scenarioKey: string,
): MixPreviewState {
  // 시점 이름은 답을 바꾸지 않아 빈칸으로 보낸다 — 이름만 고칠 때는 다시 묻지 않는다.
  const sent =
    mix === null || scenarioId === undefined
      ? null
      : { ...mix, points: mix.points.map((p) => ({ ...p, name: "" })) };
  const body = sent === null ? null : JSON.stringify(sent);
  const structure =
    sent === null
      ? null
      : JSON.stringify([
          scenarioId,
          scenarioKey,
          shapeKey,
          sent.rows,
          sent.points.map((p) => p.at_seconds),
        ]);
  const current = useMemo<MixAsk | null>(
    () =>
      body === null || structure === null || scenarioId === undefined
        ? null
        : {
            id: structure + body,
            structure,
            scenarioId,
            shapeKey,
            scenarioKey,
            mix: JSON.parse(body) as RequestMix,
          },
    [body, structure, scenarioId, shapeKey, scenarioKey],
  );

  const [state, setState] = useState<MixAsked>({ asked: null, held: null });
  const obsolete = (ask: MixAsk) =>
    ask.scenarioId !== scenarioId ||
    ask.shapeKey !== shapeKey ||
    ask.scenarioKey !== scenarioKey ||
    (current !== null && ask.structure !== current.structure);
  const asked = state.asked !== null && !obsolete(state.asked) ? state.asked : null;
  let held = state.held !== null && !obsolete(state.held.ask) ? state.held : null;

  const query = useQuery({
    queryKey: ["requestMixPreview", asked?.id ?? null],
    queryFn: ({ signal }) => api.previewRequestMix(asked!.scenarioId, asked!.mix, signal),
    enabled: asked !== null && current !== null,
    retry: false,
    gcTime: 0,
    staleTime: Infinity,
    refetchOnWindowFocus: false,
    refetchOnReconnect: false,
    // 컨트롤러는 같은 PC에 있을 수 있다 — 브라우저가 오프라인이라 해도 요청을 멈추지 않는다.
    networkMode: "always",
  });
  const currentAsked = current !== null && asked?.id === current.id;

  // 실패한 query에 남은 옛 data는 읽지 않는다 — 지운 답이 되살아난다.
  const plan = query.isError ? undefined : query.data?.plan;
  if (asked !== null && plan !== undefined && held?.plan !== plan) held = { ask: asked, plan };
  // 지금 값의 요청이 실패하면 옛 숫자를 새 값 옆에 남기지 않는다.
  if (currentAsked && query.isError) held = null;
  if (asked !== state.asked || held?.plan !== state.held?.plan) setState({ asked, held });

  useEffect(() => {
    if (current === null) return;
    const timer = setTimeout(
      () => setState((s) => (s.asked?.id === current.id ? s : { ...s, asked: current })),
      PREVIEW_PAUSE_MS,
    );
    return () => clearTimeout(timer);
  }, [current]);

  const settled = currentAsked && !query.isFetching && (query.isSuccess || query.isError);
  const failure: MixPreviewState["failure"] = !(currentAsked && query.isError)
    ? null
    : query.error instanceof ApiError && query.error.status === 400
      ? { kind: "rejected", text: query.error.message }
      : { kind: "unknown" };
  const shown = current === null ? null : held;
  const { refetch } = query;

  return {
    plan: shown?.plan ?? null,
    fresh: shown !== null && shown.ask.id === current?.id,
    pending: current !== null && !settled,
    failure,
    // refetch는 enabled를 보지 않으므로 실패가 없을 때는 부르지 않는다.
    retry: () => {
      if (failure !== null) void refetch();
    },
  };
}
