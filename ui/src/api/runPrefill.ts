import {
  DEFAULT_HTTP_TIMEOUT_SECONDS,
  ProfileSchema,
  type DataBinding,
  type Profile,
} from "./schemas";

/** Decode a stored run/preset env (arbitrary JSON value) into a string→string
 *  record, dropping non-string values. The backend now rejects non-string env at
 *  the boundary, but stored/legacy values may still be anything — be defensive.
 *  Used to prefill the run dialog from a past run (spec §5). */
export function envValueToRecord(env: unknown): Record<string, string> {
  const out: Record<string, string> = {};
  if (env && typeof env === "object" && !Array.isArray(env)) {
    for (const [k, v] of Object.entries(env as Record<string, unknown>)) {
      if (typeof v === "string") out[k] = v;
    }
  }
  return out;
}

/** Re-parse a run's `profile` into a clean `Profile`.
 *
 *  WHY THIS EXISTS: `RunSchema.profile` nests `ProfileSchema`, and Zod's nested
 *  `.default()` leaks `number | undefined` into the parent infer (ui/CLAUDE.md
 *  "Zod 중첩 .default() input 타입 누출"). So `run.profile` is typed with
 *  `ramp_up_seconds`/`loop_breakdown_cap` as `number | undefined`, which is NOT
 *  assignable to the standalone `Profile` type that `RunPrefill`/`useCreateRun`
 *  expect — a hard `tsc -b` error. Re-parsing collapses the type to ProfileSchema's
 *  output (clean `number`). At runtime it's an idempotent re-validation (the value
 *  was already ProfileSchema-validated when RunSchema parsed it). */
export function normalizeProfile(profile: unknown): Profile {
  return ProfileSchema.parse(profile);
}

/** Effective run length in seconds. Curve runs store `duration_seconds: 0` and carry
 *  the real length in `stages` (open-loop, S-D) or `vu_stages` (closed-loop VU 곡선);
 *  the worker derives the engine deadline as the stage-duration sum. Every other run
 *  uses the flat `duration_seconds`. Mirrors the worker's `run_duration_secs`. Takes
 *  only the fields it reads so a `RunSchema.profile` (nested-default leaks
 *  `number|undefined` on other fields — ui/CLAUDE.md) is assignable without
 *  `normalizeProfile`. */
export function profileDurationSeconds(
  profile: Pick<Profile, "duration_seconds" | "stages" | "vu_stages"> &
    Partial<Pick<Profile, "request_mix">>,
): number {
  const mix = profile.request_mix;
  if (mix) {
    // 시점이 하나면 `length_seconds`, 둘 이상이면 마지막 시점이 한 번의 길이다.
    const once = mix.length_seconds ?? mix.points[mix.points.length - 1]?.at_seconds ?? 0;
    return once * mix.repeat;
  }
  const curve = profile.vu_stages?.length ? profile.vu_stages : profile.stages;
  if (curve && curve.length > 0) {
    return curve.reduce((acc, s) => acc + s.duration_seconds, 0);
  }
  return profile.duration_seconds;
}

/** Restore the form's data-binding cards from a stored profile (run/preset/schedule).
 *  Prefers the new `data_bindings` array; falls back to the legacy single
 *  `data_binding` (rendered as one card) so old runs/presets still load. Takes only
 *  the fields it reads so a `RunSchema.profile` (nested-default leaks) is assignable
 *  without `normalizeProfile`. */
export function seedBindingsFrom(
  profile: Pick<Profile, "data_binding" | "data_bindings"> | undefined,
): DataBinding[] {
  if (!profile) return [];
  if (profile.data_bindings && profile.data_bindings.length > 0) return profile.data_bindings;
  return profile.data_binding ? [profile.data_binding] : [];
}

/** Shape of RunDialog's `initial` prop — a past run's profile + decoded env.
 *  `label` carries the source run's label forward (retry/즉시재실행 승계, run-identity §8) —
 *  optional/nullish since older runs predate the field. */
export type RunPrefill = { profile: Profile; env: Record<string, string>; label?: string | null };

/** 적용 타임아웃 노브 표시 판정(spec §4). 입력을 느슨한 구조 타입으로 받는 이유:
 *  normalizeProfile 통과 Profile(http 항상 number)과 raw RunSchema.profile
 *  (중첩 .default() 누출 → number|undefined) 양쪽을 한 헬퍼로 수용해야 해서다
 *  (Pick<Profile,…>이면 raw 쪽에서 tsc -b가 깨진다 — ui/CLAUDE.md 누출 함정). */
export function appliedTimeoutKnobs(p: {
  http_timeout_seconds?: number;
  connect_timeout_seconds?: number | null;
}): { http: number; connect: number | null; show: boolean } {
  const http = p.http_timeout_seconds ?? DEFAULT_HTTP_TIMEOUT_SECONDS;
  const connect = p.connect_timeout_seconds ?? null;
  return { http, connect, show: connect != null || http !== DEFAULT_HTTP_TIMEOUT_SECONDS };
}
