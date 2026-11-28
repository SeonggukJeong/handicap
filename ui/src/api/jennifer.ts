import { z } from "zod";
import { errorMessage } from "./settings";

const BASE = "/api/jennifer";

export const BaselineSchema = z
  .object({
    mem_request_mb: z.number().int().optional(),
    mem_limit_mb: z.number().int().optional(),
    cpu_request_m: z.number().int().optional(),
    cpu_limit_m: z.number().int().optional(),
  })
  .strict();
export type Baseline = z.infer<typeof BaselineSchema>;
export type Baselines = Record<string, Baseline>;

export const JenniferConnectionSchema = z.discriminatedUnion("registered", [
  z.object({ registered: z.literal(false) }).strict(),
  z
    .object({
      registered: z.literal(true),
      id: z.number().int(),
      name: z.string(),
      base_url: z.string(),
      node_cores: z.number().int().nullable(),
      poll_seconds: z.number().int(),
      baselines: z.record(z.string(), BaselineSchema),
    })
    .strict(),
]);
export type JenniferConnection = z.infer<typeof JenniferConnectionSchema>;

export const JenniferDomainSchema = z
  .object({
    domain_id: z.number().int(),
    name: z.string(),
    instances_total: z.number().int(),
    instances_live: z.number().int(),
  })
  .strict();
export type JenniferDomain = z.infer<typeof JenniferDomainSchema>;

const SeriesSchema = z.array(z.number().nullable());
const SumSeriesSchema = z.object({ sum: SeriesSchema }).strict();
const BandSeriesSchema = z
  .object({ mean: SeriesSchema, lo: SeriesSchema, hi: SeriesSchema })
  .strict();

export const JenniferDomainMetricsSchema = z
  .object({
    tps: SumSeriesSchema,
    concurrent_user: SumSeriesSchema,
    proc_cpu: BandSeriesSchema,
    heap_used: BandSeriesSchema,
    proc_memory: BandSeriesSchema,
    response_time: BandSeriesSchema,
  })
  .strict();

export const JenniferDomainSeriesSchema = z
  .object({
    connection_id: z.number().int(),
    domain_id: z.number().int(),
    name: z.string().nullable(),
    t_ms: z.array(z.number().int()),
    ok: z.array(z.boolean()),
    lag_seconds: z.number().int().nullable(),
    pod_count: z.number().int(),
    metrics: JenniferDomainMetricsSchema,
  })
  .strict();

export const RunJenniferSchema = z
  .object({
    collecting: z.boolean(),
    note: z.string().nullable(),
    snapshot: z
      .object({
        connection_id: z.number().int(),
        connection_name: z.string(),
        poll_seconds: z.number().int(),
        node_cores: z.number().int().nullable(),
        mode: z.enum(["all", "selected"]),
        workers_local: z.boolean(),
        baselines: z.record(z.string(), BaselineSchema),
      })
      .strict()
      .nullable(),
    timing: z
      .object({
        polls: z.number().int(),
        failed: z.number().int(),
        skipped: z.number().int(),
        elapsed_ms: z
          .object({ min: z.number().int(), median: z.number().int(), max: z.number().int() })
          .strict()
          .nullable(),
      })
      .strict()
      .nullable(),
    t0_ms: z.number().int().nullable(),
    end_ms: z.number().int().nullable(),
    load: z
      .object({ t_ms: z.array(z.number().int()), rps: z.array(z.number().int()) })
      .strict()
      .nullable(),
    stair_bounds_ms: z.array(z.number().int()),
    clock_note: z.boolean(),
    domains: z.array(JenniferDomainSeriesSchema),
  })
  .strict();

export type Series = z.infer<typeof SeriesSchema>;
export type SumSeries = z.infer<typeof SumSeriesSchema>;
export type BandSeries = z.infer<typeof BandSeriesSchema>;
export type JenniferDomainMetrics = z.infer<typeof JenniferDomainMetricsSchema>;
export type JenniferDomainSeries = z.infer<typeof JenniferDomainSeriesSchema>;
export type RunJennifer = z.infer<typeof RunJenniferSchema>;

const BaselinesResponse = z.object({ baselines: z.record(z.string(), BaselineSchema) }).strict();
const DomainsResponse = z.object({ domains: z.array(JenniferDomainSchema) }).strict();

function putJson(url: string, body: unknown): Promise<Response> {
  return fetch(url, {
    method: "PUT",
    headers: { "content-type": "application/json" },
    body: JSON.stringify(body),
  });
}

export async function getJenniferConnection(): Promise<JenniferConnection> {
  const r = await fetch(`${BASE}/connection`);
  if (!r.ok) throw new Error(await errorMessage(r));
  return JenniferConnectionSchema.parse(await r.json());
}

export async function putJenniferConnection(body: {
  base_url: string;
  token?: string;
  node_cores: number | null;
  poll_seconds: number;
}): Promise<JenniferConnection> {
  const r = await putJson(`${BASE}/connection`, body);
  if (!r.ok) throw new Error(await errorMessage(r));
  return JenniferConnectionSchema.parse(await r.json());
}

export async function putJenniferBaselines(patch: Baselines): Promise<Baselines> {
  const r = await putJson(`${BASE}/baselines`, patch);
  if (!r.ok) throw new Error(await errorMessage(r));
  return BaselinesResponse.parse(await r.json()).baselines;
}

export async function deleteJenniferConnection(): Promise<void> {
  const r = await fetch(`${BASE}/connection`, { method: "DELETE" });
  if (!r.ok && r.status !== 204) throw new Error(await errorMessage(r));
}

/** 404 → null(그 run에는 수집 기록이 없다). 그 밖의 실패는 throw. `signal`이 끊기면 fetch가 AbortError로 거부한다. */
export async function getRunJennifer(
  runId: string,
  signal?: AbortSignal,
): Promise<RunJennifer | null> {
  const r = await fetch(`/api/runs/${encodeURIComponent(runId)}/jennifer`, { signal });
  if (r.status === 404) return null;
  if (!r.ok) throw new Error(await errorMessage(r));
  return RunJenniferSchema.parse(await r.json());
}

export async function getJenniferDomains(): Promise<JenniferDomain[]> {
  const r = await fetch(`${BASE}/domains`);
  if (!r.ok) throw new Error(await errorMessage(r));
  return DomainsResponse.parse(await r.json()).domains;
}
