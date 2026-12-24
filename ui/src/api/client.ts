import { z } from "zod";
import {
  ApiErrorSchema,
  DatasetListSchema,
  DatasetPreviewSchema,
  DatasetRowsSchema,
  DatasetSchema,
  MetricSummarySchema,
  MixPreviewSchema,
  ReportSchema,
  RunListSchema,
  RunSchema,
  GroupUpdatedSchema,
  ScenarioListSchema,
  ScenarioSchema,
  ScenarioTraceSchema,
  SequentialTraceSchema,
  VersionSchema,
  WorkerHealthSecondsSchema,
  type Dataset,
  type DatasetPreview,
  type Profile,
  type RequestMix,
  type Run,
  type TestRunDatasetConfig,
  type ReportSampleName,
} from "./schemas";
import { ko } from "../i18n/ko";

const BASE = "/api";

type ReportBasisName = "steady" | "whole";
const basisQuery = (basis?: ReportBasisName) => (basis ? `?basis=${basis}` : "");
const reportQuery = (basis?: ReportBasisName, sample?: ReportSampleName) => {
  const parts = [basis ? `basis=${basis}` : "", sample ? `sample=${sample}` : ""].filter(Boolean);
  return parts.length > 0 ? `?${parts.join("&")}` : "";
};

export class ApiError extends Error {
  constructor(
    public readonly status: number,
    message: string,
  ) {
    super(message);
    this.name = "ApiError";
  }
}

export class PoolCapacityError extends Error {
  constructor(
    public readonly achievable_vus: number,
    public readonly requested_vus: number,
    public readonly worker_count: number | null,
  ) {
    super(ko.capacityGuard.shortError);
    this.name = "PoolCapacityError";
  }
}

async function createRunImpl(
  scenario_id: string,
  profile: Profile,
  env: Record<string, string>,
  opts?: { force?: boolean; label?: string },
): Promise<Run> {
  const res = await fetch(`${BASE}/runs${opts?.force ? "?force=true" : ""}`, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({
      scenario_id,
      profile,
      env,
      ...(opts?.label ? { label: opts.label } : {}),
    }),
  });
  const text = await res.text();
  if (res.status === 409) {
    const body = JSON.parse(text) as {
      achievable_vus?: unknown;
      requested_vus?: unknown;
      worker_count?: unknown;
    };
    if (typeof body.achievable_vus === "number" && typeof body.requested_vus === "number") {
      throw new PoolCapacityError(
        body.achievable_vus,
        body.requested_vus,
        typeof body.worker_count === "number" ? body.worker_count : null,
      );
    }
  }
  if (!res.ok) {
    let msg = text;
    try {
      msg = ApiErrorSchema.parse(JSON.parse(text)).error;
    } catch {
      // raw text
    }
    throw new ApiError(res.status, msg || `${res.status} ${res.statusText}`);
  }
  return RunSchema.parse(JSON.parse(text));
}

async function request<T>(
  path: string,
  init: RequestInit | undefined,
  parser: z.ZodType<T>,
): Promise<T> {
  const resp = await fetch(`${BASE}${path}`, {
    ...init,
    headers: {
      "content-type": "application/json",
      ...(init?.headers ?? {}),
    },
  });
  const text = await resp.text();
  if (!resp.ok) {
    let msg = text;
    try {
      const parsed = ApiErrorSchema.parse(JSON.parse(text));
      msg = parsed.error;
    } catch {
      // body is not in expected error shape — fall through with raw text.
    }
    throw new ApiError(resp.status, msg || `${resp.status} ${resp.statusText}`);
  }
  if (text.length === 0) {
    // For void responses; not used in slice 2 but cheap to allow.
    return parser.parse(undefined);
  }
  const json = JSON.parse(text);
  return parser.parse(json);
}

// FormData 업로드용: content-type을 설정하지 않는다(브라우저가 boundary 포함해 자동 설정).
async function requestMultipart<T>(path: string, fd: FormData, parser: z.ZodType<T>): Promise<T> {
  const resp = await fetch(`${BASE}${path}`, { method: "POST", body: fd }); // headers 미지정 = JSON 강제 안 함
  const text = await resp.text();
  if (!resp.ok) {
    let msg = text;
    try {
      const parsed = ApiErrorSchema.parse(JSON.parse(text));
      msg = parsed.error;
    } catch {
      // non-JSON / unexpected error shape — fall through with raw text.
    }
    throw new ApiError(resp.status, msg || `${resp.status} ${resp.statusText}`);
  }
  return parser.parse(JSON.parse(text));
}

export type DatasetUploadOptions = {
  name?: string;
  header?: boolean;
  delimiter?: string;
  encoding?: string;
  sheet?: string;
};

export interface TestRunBody {
  scenario_yaml: string;
  env: Record<string, string>;
  max_requests?: number;
  apply_think_time?: boolean;
  dataset?: TestRunDatasetConfig;
}

export type PresetRef = { preset_id: string; name: string; scenario_id: string };
export type DeleteDatasetResult = { deleted: true } | { deleted: false; presets: PresetRef[] };

/** DELETE a dataset. 204 → deleted. Soft 409 (only presets reference it) →
 *  {deleted:false, presets}. Hard 409 (active run) or other error → throws. */
async function deleteDatasetImpl(id: string, force: boolean): Promise<DeleteDatasetResult> {
  const res = await fetch(
    `${BASE}/datasets/${encodeURIComponent(id)}${force ? "?force=true" : ""}`,
    { method: "DELETE" },
  );
  if (res.status === 204) return { deleted: true };
  if (res.status === 409) {
    const body = await res.json().catch(() => ({}) as Record<string, unknown>);
    if (Array.isArray((body as { presets?: unknown }).presets)) {
      return { deleted: false, presets: (body as { presets: PresetRef[] }).presets };
    }
    throw new ApiError(
      409,
      typeof (body as { error?: unknown }).error === "string"
        ? (body as { error: string }).error
        : "conflict",
    );
  }
  throw new ApiError(res.status, `${res.status} ${res.statusText}`);
}

export type ScenarioDeleteRefs = { runs: number; presets: number; schedules: number };
export type DeleteScenarioResult = { deleted: true } | { deleted: false; refs: ScenarioDeleteRefs };

/** DELETE a scenario. 204 → deleted. Soft 409 (참조 카운트 포함) →
 *  {deleted:false, refs}. Hard 409 (활성 run — 문자열 error만)·기타 비-2xx → throws.
 *  판별자: soft 409 본문에만 숫자 runs/presets/schedules 키가 있다 (deleteDatasetImpl 미러). */
async function deleteScenarioImpl(id: string, force: boolean): Promise<DeleteScenarioResult> {
  const res = await fetch(
    `${BASE}/scenarios/${encodeURIComponent(id)}${force ? "?force=true" : ""}`,
    { method: "DELETE" },
  );
  if (res.status === 204) return { deleted: true };
  if (res.status === 409) {
    const body = await res.json().catch(() => ({}) as Record<string, unknown>);
    const b = body as { runs?: unknown; presets?: unknown; schedules?: unknown; error?: unknown };
    if (
      typeof b.runs === "number" &&
      typeof b.presets === "number" &&
      typeof b.schedules === "number"
    ) {
      return {
        deleted: false,
        refs: { runs: b.runs, presets: b.presets, schedules: b.schedules },
      };
    }
    throw new ApiError(409, typeof b.error === "string" ? b.error : "conflict");
  }
  const body = await res.json().catch(() => ({}) as Record<string, unknown>);
  const msg = (body as { error?: unknown }).error;
  throw new ApiError(res.status, typeof msg === "string" ? msg : `${res.status} ${res.statusText}`);
}

function buildDatasetForm(file: File, opts?: DatasetUploadOptions): FormData {
  const fd = new FormData();
  fd.append("file", file);
  if (opts?.name) fd.append("name", opts.name);
  if (opts?.header !== undefined) fd.append("header", String(opts.header));
  if (opts?.delimiter) fd.append("delimiter", opts.delimiter);
  if (opts?.encoding) fd.append("encoding", opts.encoding);
  if (opts?.sheet) fd.append("sheet", opts.sheet);
  return fd;
}

/** 시나리오 저장 라우트의 axum 기본 DefaultBodyLimit(2MiB) — app.rs:35의 256MiB 상향은
 *  데이터셋 라우트 전용이라 시나리오 저장은 기본값이 문이다(spec R6). 클라 임계(>=)가
 *  서버 초과 기준(>)과 같거나 엄격 → UI 경로는 항상 사전 차단(서버 상태코드 매핑 불요). */
const SCENARIO_SAVE_BODY_LIMIT = 2 * 1024 * 1024;

function guardScenarioBody(body: string): string {
  const size = new Blob([body]).size;
  if (size >= SCENARIO_SAVE_BODY_LIMIT) {
    throw new Error(ko.scenarioNotes.sizeLimitError((size / (1024 * 1024)).toFixed(1)));
  }
  return body;
}

export const api = {
  getVersion: () => request("/version", { method: "GET" }, VersionSchema),
  listScenarios: () => request("/scenarios", { method: "GET" }, ScenarioListSchema),
  getScenario: (id: string) =>
    request(`/scenarios/${encodeURIComponent(id)}`, { method: "GET" }, ScenarioSchema),
  createScenario: async (yaml: string, group?: string | null) =>
    request(
      "/scenarios",
      {
        method: "POST",
        body: guardScenarioBody(JSON.stringify(group == null ? { yaml } : { yaml, group })),
      },
      ScenarioSchema,
    ),
  assignScenarioGroup: (ids: string[], group: string | null) =>
    request(
      "/scenario-groups/assign",
      { method: "POST", body: JSON.stringify({ scenario_ids: ids, group }) },
      GroupUpdatedSchema,
    ),
  renameScenarioGroup: (from: string, to: string) =>
    request(
      "/scenario-groups/rename",
      { method: "POST", body: JSON.stringify({ from, to }) },
      GroupUpdatedSchema,
    ),
  updateScenario: async (id: string, yaml: string, version: number) =>
    request(
      `/scenarios/${encodeURIComponent(id)}`,
      { method: "PUT", body: guardScenarioBody(JSON.stringify({ yaml, version })) },
      ScenarioSchema,
    ),
  listRunsForScenario: (id: string) =>
    request(`/scenarios/${encodeURIComponent(id)}/runs`, { method: "GET" }, RunListSchema),
  createRun: (
    scenario_id: string,
    profile: Profile,
    env: Record<string, string>,
    opts?: { force?: boolean; label?: string },
  ) => createRunImpl(scenario_id, profile, env, opts),
  createTestRun: (body: TestRunBody) =>
    request("/test-runs", { method: "POST", body: JSON.stringify(body) }, ScenarioTraceSchema),
  previewRequestMix: (scenarioId: string, mix: RequestMix, signal?: AbortSignal) =>
    request(
      `/scenarios/${encodeURIComponent(scenarioId)}/request-mix/preview`,
      { method: "POST", body: JSON.stringify({ request_mix: mix }), signal },
      MixPreviewSchema,
    ),
  createTestRunSequential: (body: TestRunBody) =>
    request("/test-runs", { method: "POST", body: JSON.stringify(body) }, SequentialTraceSchema),
  getRun: (id: string) => request(`/runs/${encodeURIComponent(id)}`, { method: "GET" }, RunSchema),
  getRunMetrics: (id: string) =>
    request(`/runs/${encodeURIComponent(id)}/metrics`, { method: "GET" }, MetricSummarySchema),
  getRunReport: (id: string, basis?: "steady" | "whole", sample?: ReportSampleName) =>
    request(
      `/runs/${encodeURIComponent(id)}/report${reportQuery(basis, sample)}`,
      { method: "GET" },
      ReportSchema,
    ),
  getWorkerHealthSeconds: (runId: string, workerId: string) =>
    request(
      `/runs/${encodeURIComponent(runId)}/worker-health/seconds?worker_id=${encodeURIComponent(workerId)}`,
      { method: "GET" },
      WorkerHealthSecondsSchema,
    ),
  abortRun: (id: string) =>
    request(
      `/runs/${encodeURIComponent(id)}/abort`,
      { method: "POST" },
      z.object({}).passthrough(),
    ),
  // run-identity Task 7: 사후 라벨 편집(US4) — Task 3 PUT /api/runs/{id}/label,
  // body {label: string|null}(빈 문자열=제거는 호출부가 trim해 null로 넘긴다) → RunResponse.
  // Task 8 fold-in(리뷰): 형제 run 엔드포인트 전부의 encodeURIComponent(id) 패턴으로
  // retrofit — id는 ULID라 실질 값 불변, 기존 테스트 무영향.
  updateRunLabel: (id: string, label: string | null) =>
    request(
      `/runs/${encodeURIComponent(id)}/label`,
      { method: "PUT", body: JSON.stringify({ label }) },
      RunSchema,
    ),
  listDatasets: () => request("/datasets", { method: "GET" }, DatasetListSchema),
  getDataset: (id: string) =>
    request(`/datasets/${encodeURIComponent(id)}`, { method: "GET" }, DatasetSchema),
  getDatasetRows: (id: string, offset: number, limit: number) =>
    request(
      `/datasets/${encodeURIComponent(id)}/rows?offset=${offset}&limit=${limit}`,
      { method: "GET" },
      DatasetRowsSchema,
    ),
  uploadDataset: (file: File, opts?: DatasetUploadOptions): Promise<Dataset> =>
    requestMultipart("/datasets", buildDatasetForm(file, opts), DatasetSchema),
  previewDataset: (file: File, opts?: DatasetUploadOptions): Promise<DatasetPreview> =>
    requestMultipart("/datasets/preview", buildDatasetForm(file, opts), DatasetPreviewSchema),
  deleteDataset: (id: string, force = false): Promise<DeleteDatasetResult> =>
    deleteDatasetImpl(id, force),
  deleteScenario: (id: string, force = false): Promise<DeleteScenarioResult> =>
    deleteScenarioImpl(id, force),

  // File download URL builders — return raw URL strings (do NOT go through request()).
  reportCsvUrl: (runId: string, basis?: ReportBasisName) =>
    `${BASE}/runs/${encodeURIComponent(runId)}/report.csv${basisQuery(basis)}`,
  reportXlsxUrl: (runId: string, basis?: ReportBasisName) =>
    `${BASE}/runs/${encodeURIComponent(runId)}/report.xlsx${basisQuery(basis)}`,
  compareCsvUrl: (scenarioId: string, runIds: string[], baseline: string) =>
    `${BASE}/scenarios/${encodeURIComponent(scenarioId)}/runs/compare.csv?run_ids=${runIds.map(encodeURIComponent).join(",")}&baseline=${encodeURIComponent(baseline)}`,
  compareXlsxUrl: (scenarioId: string, runIds: string[], baseline: string) =>
    `${BASE}/scenarios/${encodeURIComponent(scenarioId)}/runs/compare.xlsx?run_ids=${runIds.map(encodeURIComponent).join(",")}&baseline=${encodeURIComponent(baseline)}`,
  reportInsightsCsvUrl: (runId: string, basis?: ReportBasisName) =>
    `${BASE}/runs/${encodeURIComponent(runId)}/report-insights.csv${basisQuery(basis)}`,
  reportStairsCsvUrl: (runId: string) =>
    `${BASE}/runs/${encodeURIComponent(runId)}/report-stairs.csv`,
  reportRequestMixCsvUrl: (runId: string) =>
    `${BASE}/runs/${encodeURIComponent(runId)}/report-request-mix.csv`,
  compareInsightsCsvUrl: (scenarioId: string, runIds: string[], baseline: string) =>
    `${BASE}/scenarios/${encodeURIComponent(scenarioId)}/runs/compare-insights.csv?run_ids=${runIds.map(encodeURIComponent).join(",")}&baseline=${encodeURIComponent(baseline)}`,
};
