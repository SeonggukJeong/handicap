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

export async function getJenniferDomains(): Promise<JenniferDomain[]> {
  const r = await fetch(`${BASE}/domains`);
  if (!r.ok) throw new Error(await errorMessage(r));
  return DomainsResponse.parse(await r.json()).domains;
}
