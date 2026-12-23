import { z } from "zod";
import { jsonBodyCastErrors } from "./cast";
import { GenSpecModel } from "./genVars";
import { BODY_CHECK_LIMITS, bodyCheckIssue } from "./bodyCheck";
import { failureFieldPathIssue } from "./failureFields";
import { flowNameIssue, MAX_FLOW_NAME_CHARS, MAX_FLOWS } from "./flows";

const ULID_RE = /^[0-9A-HJKMNP-TV-Z]{26}$/;

export const HttpMethod = z.enum(["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"]);
export type HttpMethod = z.infer<typeof HttpMethod>;

export const BodyModel = z
  .discriminatedUnion("kind", [
    z.object({ kind: z.literal("json"), value: z.unknown() }).strict(),
    z.object({ kind: z.literal("form"), value: z.record(z.string(), z.string()) }).strict(),
    z.object({ kind: z.literal("raw"), value: z.string() }).strict(),
  ])
  .superRefine((body, ctx) => {
    if (body.kind !== "json") return;
    for (const msg of jsonBodyCastErrors(body.value)) {
      ctx.addIssue({ code: z.ZodIssueCode.custom, message: msg, path: ["value"] });
    }
  });
export type Body = z.infer<typeof BodyModel>;

export const RequestModel = z
  .object({
    method: HttpMethod,
    url: z.string(),
    headers: z.record(z.string(), z.string()).default({}),
    body: BodyModel.optional(),
    disabled: z
      .object({
        headers: z.record(z.string(), z.string()).optional(),
        form: z.record(z.string(), z.string()).optional(),
      })
      .strict()
      .optional(),
  })
  .strict();
export type RequestSpec = z.infer<typeof RequestModel>;

/** 엔진 `MAX_STATUS_CODES`와 같은 값 — 오류 글자에 목록이 통째로 실리므로 길이를 묶는다. */
export const MAX_STATUS_CODES = 64;

const StatusCodesLineModel = z
  .object({
    kind: z.literal("status"),
    codes: z.array(z.number().int().min(100).max(599)).min(1).max(MAX_STATUS_CODES),
  })
  .strict();
const StatusAnyLineModel = z.object({ kind: z.literal("status_any") }).strict();

/** 엔진 `checks::CheckOp` 낱말 — 같은 순서. */
export const BODY_CHECK_OPS = [
  "exists",
  "not_exists",
  "not_empty",
  "empty",
  "eq",
  "ne",
  "contains",
  "not_contains",
  "one_of",
  "not_one_of",
  "matches",
  "not_matches",
  "gt",
  "gte",
  "lt",
  "lte",
] as const;
export type BodyCheckOp = (typeof BODY_CHECK_OPS)[number];

// 숫자·참거짓·빈 값도 기본 파싱을 통과시킨다 — 그래야 union `.superRefine`이 `value_quote`를 낸다
// (기본 파싱에서 떨어지면 「Expected string」만 남는다).
// map 꼴 값(`value: {a: 1}`)도 같은 까닭으로 기본 파싱을 통과시킨다(엔진도 따옴표 안내를 낸다).
const ScalarValue = z.union([
  z.string(),
  z.number(),
  z.boolean(),
  z.null(),
  z.record(z.string(), z.unknown()),
]);

/** 본문 검사 줄 (YAML `body: {path, op, value, ignore_case, trim}`, 엔진 `BodyCheckSpec`). */
export const BodyCheckModel = z
  .object({
    kind: z.literal("body"),
    path: z.string().optional(),
    op: z.enum(BODY_CHECK_OPS),
    value: z.union([ScalarValue, z.array(ScalarValue)]).optional(),
    ignore_case: z.boolean().optional(),
    trim: z.boolean().optional(),
  })
  .strict();

export type StatusLine = z.infer<typeof StatusCodesLineModel> | z.infer<typeof StatusAnyLineModel>;
export type BodyLine = z.infer<typeof BodyCheckModel>;

export const AssertionModel = z
  .discriminatedUnion("kind", [StatusCodesLineModel, StatusAnyLineModel, BodyCheckModel])
  // 멤버가 아니라 union 전체에 — 멤버 refine은 ZodEffects라 discriminatedUnion이 거부한다.
  // 영어 코드 글, problems.ts가 한국어로 바꾼다.
  .superRefine((a, ctx) => {
    if (a.kind !== "body") return;
    const issue = bodyCheckIssue(a);
    if (issue !== null) {
      ctx.addIssue({ code: z.ZodIssueCode.custom, message: `body check: ${issue}` });
    }
  });
export type Assertion = z.infer<typeof AssertionModel>;

// 스텝당 본문 줄 상한(`too_many`) — 한 줄 검사로는 못 내므로 배열에서. 33번째 본문 줄에 건다.
const AssertListModel = z.array(AssertionModel).superRefine((list, ctx) => {
  let n = 0;
  list.forEach((a, i) => {
    if (a.kind === "body" && ++n === BODY_CHECK_LIMITS.max_per_step + 1) {
      ctx.addIssue({ code: z.ZodIssueCode.custom, path: [i], message: "body check: too_many" });
    }
  });
});

export const ExtractDecodeModel = z.enum(["base64", "jwt"]);
export type ExtractDecode = z.infer<typeof ExtractDecodeModel>;

// extract-base64-decode: optional post-extract decoding (engine `Decode`).
// No `.default()` — nested default leaks `T | undefined` into parents (ui/CLAUDE.md).
const extractDecodeFields = {
  decode: ExtractDecodeModel.optional(),
  claim: z.string().min(1).optional(),
  // extract-default: 못 뽑았을 때 쓸 글자. 규칙은 union superRefine(extractDefaultIssue).
  default: z.string().optional(),
};

export const EXTRACT_DEFAULT_MAX = 256;

/** 기본값 규칙(엔진 `extract default …`와 같다). 순서: 빈 값 → {{ ${ → 길이 → 제어 문자. */
export function extractDefaultIssue(s: string): "empty" | "vars" | "long" | "control" | null {
  if (s === "") return "empty";
  if (s.includes("{{") || s.includes("${")) return "vars";
  if ([...s].length > EXTRACT_DEFAULT_MAX) return "long";
  if (/\p{Cc}/u.test(s)) return "control";
  return null;
}

const EXTRACT_DEFAULT_MSG = {
  empty: "default must not be empty",
  vars: "default must not contain {{ or ${",
  long: "default too long (max 256)",
  control: "default must not contain control characters",
} as const;

export const ExtractModel = z
  .discriminatedUnion("from", [
    z
      .object({
        var: z.string().min(1),
        from: z.literal("body"),
        path: z.string().min(1),
        ...extractDecodeFields,
      })
      .strict(),
    z
      .object({
        var: z.string().min(1),
        from: z.literal("header"),
        name: z.string().min(1),
        ...extractDecodeFields,
      })
      .strict(),
    z
      .object({
        var: z.string().min(1),
        from: z.literal("cookie"),
        name: z.string().min(1),
        ...extractDecodeFields,
      })
      .strict(),
    z
      .object({
        var: z.string().min(1),
        from: z.literal("status"),
      })
      .strict(),
  ])
  // Cross-field rule on the WHOLE union (a member-level refine makes a
  // ZodEffects that discriminatedUnion rejects — same as BodyModel/StepModel).
  // English wire text; problems.ts maps it to Korean.
  .superRefine((e, ctx) => {
    if (e.from !== "status" && e.claim !== undefined && e.decode === undefined) {
      ctx.addIssue({
        code: z.ZodIssueCode.custom,
        path: ["claim"],
        message: "claim requires decode",
      });
    }
    if (e.from !== "status" && e.default !== undefined) {
      const issue = extractDefaultIssue(e.default);
      if (issue !== null) {
        ctx.addIssue({
          code: z.ZodIssueCode.custom,
          path: ["default"],
          message: EXTRACT_DEFAULT_MSG[issue],
        });
      }
    }
  });
export type Extract = z.infer<typeof ExtractModel>;

export const ThinkTimeModel = z
  .object({
    min_ms: z.number().int().min(0),
    max_ms: z.number().int().min(0),
  })
  .refine((t) => t.min_ms <= t.max_ms && t.max_ms <= 600_000, {
    message: "min_ms <= max_ms <= 600000",
  });
export type ThinkTime = z.infer<typeof ThinkTimeModel>;

export const ResponseCharsetModel = z.enum(["utf-8", "euc-kr"]);
export type ResponseCharset = z.infer<typeof ResponseCharsetModel>;

// 실패 응답 칸(body-check B1): 실패한 응답에서 코드·메시지 칸을 모은다. 값은 JSON 경로 글자만 —
// 맵 값은 엔진과 같이 거부. 길이·문법은 superRefine이 코드포인트로 본다(Zod `.max`는 UTF-16 단위라
// 엔진의 코드포인트 500자와 어긋난다) — 영어 코드 글, problems.ts가 한국어로 바꾼다.
// 준비 스텝의 칸은 여기서 거절하지 않는다(옮기기가 조용히 무시되므로) — 저장·실행 막기가 맡는다.
export const FailureFieldsModel = z
  .object({
    code: z.string().min(1),
    message: z.string().min(1).optional(),
  })
  .strict()
  .superRefine((ff, ctx) => {
    for (const key of ["code", "message"] as const) {
      const v = ff[key];
      // ""는 `.min(1)`이 이미 거절 — 건너뛰지 않으면 같은 칸에 줄이 둘 생긴다.
      if (v === undefined || v === "") continue;
      const issue = failureFieldPathIssue(v);
      if (issue !== null) {
        ctx.addIssue({
          code: z.ZodIssueCode.custom,
          path: [key],
          message: `failure fields: ${issue}`,
        });
      }
    }
  });
export type FailureFields = z.infer<typeof FailureFieldsModel>;

/** 맨 위 본 스텝이 아닌 자리의 `mix` — `problems.ts`가 엔진 사유 글로 옮긴다. */
const MIX_NOT_TOP = "mix: not_top";

export const HttpStepModel = z
  .object({
    id: z.string().regex(ULID_RE, "step id must be a ULID"),
    name: z.string().min(1, "step name required"),
    type: z.literal("http", {
      errorMap: (_issue, ctx) => ({
        message: ctx.data === "mix" ? MIX_NOT_TOP : ctx.defaultError,
      }),
    }),
    request: RequestModel,
    assert: AssertListModel.default([]),
    extract: z.array(ExtractModel).default([]),
    timeout_seconds: z.number().int().min(1).max(600).optional(),
    think_time: ThinkTimeModel.optional(),
    response_charset: ResponseCharsetModel.optional(),
    failure_fields: FailureFieldsModel.optional(),
  })
  .strict();
export type HttpStep = z.infer<typeof HttpStepModel>;

export const CompareOpModel = z.enum([
  "eq",
  "ne",
  "contains",
  "matches",
  "lt",
  "gt",
  "lte",
  "gte",
  "exists",
  "empty",
]);
export type CompareOp = z.infer<typeof CompareOpModel>;

// Recursive condition tree. The three shapes share no discriminant key, so this is
// a z.union (NOT discriminatedUnion), distinguished by key presence (left / all /
// any) — a 1:1 match for the engine's manual serde (scenario.rs::Condition). z.lazy
// because it self-references; this is the model's first use of z.lazy.
export type Condition =
  | { left: string; op: CompareOp; right?: string }
  | { all: Condition[] }
  | { any: Condition[] };

export const ConditionModel: z.ZodType<Condition> = z.lazy(() =>
  z.union([
    z.object({ left: z.string(), op: CompareOpModel, right: z.string().optional() }).strict(),
    z.object({ all: z.array(ConditionModel) }).strict(),
    z.object({ any: z.array(ConditionModel) }).strict(),
  ]),
);

// ── Nested (one-level-down) container forms: bodies are http-only, so they
//    cannot nest further. These are exactly the pre-9c Loop/If shapes. ──
export const NestedLoopStepModel = z
  .object({
    id: z.string().regex(ULID_RE, "step id must be a ULID"),
    name: z.string().min(1, "step name required"),
    type: z.literal("loop"),
    repeat: z.number().int().min(1, "repeat must be >= 1").optional(),
    while: ConditionModel.optional(),
    keep_think: z.boolean().optional(),
    do: z.array(HttpStepModel).min(1, "loop body needs at least one step"),
  })
  .strict();
export type NestedLoopStep = z.infer<typeof NestedLoopStepModel>;

export const NestedElifBranchModel = z
  .object({
    cond: ConditionModel,
    then: z.array(HttpStepModel).min(1, "elif branch needs at least one step"),
  })
  .strict();

export const NestedIfStepModel = z
  .object({
    id: z.string().regex(ULID_RE, "step id must be a ULID"),
    name: z.string().min(1, "step name required"),
    type: z.literal("if"),
    cond: ConditionModel,
    then: z.array(HttpStepModel).min(1, "if branch needs at least one step"),
    elif: z.array(NestedElifBranchModel).default([]),
    else: z.array(HttpStepModel).default([]),
  })
  .strict();
export type NestedIfStep = z.infer<typeof NestedIfStepModel>;

// Body-element unions enforcing the §5 gate by construction:
//   loop.do      = http | nested-if   (NEVER a loop → no loop-in-loop)
//   if.branches  = http | nested-loop (NEVER an if  → no if-in-if)
const rejectMix: z.ZodErrorMap = (_issue, ctx) => ({
  message: (ctx.data as { type?: unknown } | null)?.type === "mix" ? MIX_NOT_TOP : ctx.defaultError,
});
const LoopBodyStep = z.discriminatedUnion("type", [HttpStepModel, NestedIfStepModel], {
  errorMap: rejectMix,
});
const IfBranchStep = z.discriminatedUnion("type", [HttpStepModel, NestedLoopStepModel], {
  errorMap: rejectMix,
});

// ── Top-level container forms: accept exactly one level of the OTHER type. ──
export const LoopStepModel = z
  .object({
    id: z.string().regex(ULID_RE, "step id must be a ULID"),
    name: z.string().min(1, "step name required"),
    type: z.literal("loop"),
    repeat: z.number().int().min(1, "repeat must be >= 1").optional(),
    while: ConditionModel.optional(),
    keep_think: z.boolean().optional(),
    // do: http | if (single-level mutual nesting, Slice 9c). Loop-in-loop rejected.
    do: z.array(LoopBodyStep).min(1, "loop body needs at least one step"),
  })
  .strict();
export type LoopStep = z.infer<typeof LoopStepModel>;

export const ElifBranchModel = z
  .object({
    cond: ConditionModel,
    then: z.array(IfBranchStep).min(1, "elif branch needs at least one step"),
  })
  .strict();
export type ElifBranch = z.infer<typeof ElifBranchModel>;

export const IfStepModel = z
  .object({
    id: z.string().regex(ULID_RE, "step id must be a ULID"),
    name: z.string().min(1, "step name required"),
    type: z.literal("if"),
    cond: ConditionModel,
    // branches: http | loop (single-level mutual nesting, Slice 9c). If-in-if rejected.
    then: z.array(IfBranchStep).min(1, "if branch needs at least one step"),
    elif: z.array(ElifBranchModel).default([]),
    else: z.array(IfBranchStep).default([]),
  })
  .strict();
export type IfStep = z.infer<typeof IfStepModel>;

// ── Parallel: top-level only (no nesting in v1). Branches are http-only sequences;
//    branch `name` is the namespace key for that branch's outputs ({{name.var}}). ──
export const BranchModel = z
  .object({
    name: z.string().min(1, "branch name required"),
    steps: z.array(HttpStepModel).min(1, "branch needs at least one step"),
  })
  .strict();
export type Branch = z.infer<typeof BranchModel>;

// Plain object (NO superRefine here) so it stays a valid discriminatedUnion member.
// Branch-name uniqueness is enforced on the StepModel union below (ZodEffects can't
// be a discriminatedUnion member — same constraint as BodyModel).
export const ParallelStepModel = z
  .object({
    id: z.string().regex(ULID_RE, "step id must be a ULID"),
    name: z.string().min(1, "step name required"),
    type: z.literal("parallel"),
    branches: z.array(BranchModel).min(1, "parallel needs at least one branch"),
  })
  .strict();
export type ParallelStep = z.infer<typeof ParallelStepModel>;

// repeat 없는 무조건 loop과 while 없는 keep_think: 엔진은 관대하다(loop을 한 번 돌리고 keep_think는
// 무시) — 작성 게이트는 UI뿐이라 여기서 막는다.
function checkLoop(
  l: { repeat?: number; while?: Condition; keep_think?: boolean },
  path: Array<string | number>,
  ctx: z.RefinementCtx,
): void {
  if (l.while === undefined && l.repeat === undefined) {
    ctx.addIssue({
      code: z.ZodIssueCode.custom,
      message: "repeat required when loop has no while",
      path: [...path, "repeat"],
    });
  }
  if (l.while === undefined && l.keep_think !== undefined) {
    ctx.addIssue({
      code: z.ZodIssueCode.custom,
      message: "keep_think needs while",
      path: [...path, "keep_think"],
    });
  }
}

// ── 흐름 나누기: 맨 위에만. 반복마다 흐름 하나를 돈다. ──
const FlowStepModel = z.discriminatedUnion(
  "type",
  [HttpStepModel, LoopStepModel, IfStepModel, ParallelStepModel],
  { errorMap: rejectMix },
);
export type FlowStep = z.infer<typeof FlowStepModel>;

export { MAX_FLOWS, MAX_FLOW_NAME_CHARS };

// 개수·이름 규칙은 흐름 번호를 실어야 해서 StepModel의 superRefine에 있다(checkFlows).
export const MixFlowModel = z.object({ name: z.string(), steps: z.array(FlowStepModel) }).strict();
export type MixFlow = z.infer<typeof MixFlowModel>;

export const MixStepModel = z
  .object({
    id: z.string().regex(ULID_RE, "step id must be a ULID"),
    name: z.string().min(1, "step name required"),
    type: z.literal("mix"),
    flows: z.array(MixFlowModel),
  })
  .strict();
export type MixStep = z.infer<typeof MixStepModel>;

function checkStep(s: FlowStep, path: Array<string | number>, ctx: z.RefinementCtx): void {
  if (s.type === "loop") checkLoop(s, path, ctx);
  if (s.type === "if") {
    const branches: Array<[ReadonlyArray<{ type: string }>, Array<string | number>]> = [
      [s.then, ["then"]],
      ...s.elif.map((e, i): [ReadonlyArray<{ type: string }>, Array<string | number>] => [
        e.then,
        ["elif", i, "then"],
      ]),
      [s.else, ["else"]],
    ];
    for (const [steps, base] of branches) {
      steps.forEach((c, i) => {
        if (c.type === "loop") checkLoop(c as NestedLoopStep, [...path, ...base, i], ctx);
      });
    }
  }
  // Branch names must be unique within a parallel node — they are the namespace
  // keys for {{branch.var}}; duplicates would silently collapse downstream vars.
  if (s.type !== "parallel") return;
  const seen = new Set<string>();
  s.branches.forEach((b, i) => {
    if (seen.has(b.name)) {
      ctx.addIssue({
        code: z.ZodIssueCode.custom,
        message: `duplicate branch name "${b.name}"`,
        path: [...path, "branches", i, "name"],
      });
    }
    seen.add(b.name);
  });
}

/** 엔진 `mix::validate_flows`와 같은 규칙·같은 순서. 번호는 1부터. */
function checkFlows(mix: MixStep, ctx: z.RefinementCtx): void {
  const issue = (message: string, path: Array<string | number>): void => {
    ctx.addIssue({ code: z.ZodIssueCode.custom, message: `mix: ${message}`, path });
  };
  if (mix.flows.length < 1 || mix.flows.length > MAX_FLOWS) issue("flow_count", ["flows"]);
  const before: Array<{ index: number; name: string }> = [];
  mix.flows.forEach((flow, i) => {
    const n = i + 1;
    const bad = flowNameIssue(before, flow.name);
    if (bad !== null) {
      const which = bad.kind === "dup" ? `${bad.other + 1} ${n}` : `${n}`;
      issue(`name_${bad.kind} ${which}`, ["flows", i, "name"]);
    }
    before.push({ index: i, name: flow.name });
    if (flow.steps.length === 0) issue(`no_steps ${n}`, ["flows", i, "steps"]);
    flow.steps.forEach((s, j) => checkStep(s, ["flows", i, "steps", j], ctx));
  });
}

export const StepModel = z
  .discriminatedUnion("type", [
    HttpStepModel,
    LoopStepModel,
    IfStepModel,
    ParallelStepModel,
    MixStepModel,
  ])
  .superRefine((s, ctx) => {
    if (s.type === "mix") checkFlows(s, ctx);
    else checkStep(s, [], ctx);
  });
export type Step = z.infer<typeof StepModel>;

export function isConditionalLoop(s: { while?: Condition }): boolean {
  return s.while !== undefined;
}

/** 추정용 회차: 조건 반복이면 upper ? (repeat ?? 1) : 1, 아니면 repeat ?? 1 */
export function loopPassesForEstimate(
  s: LoopStep | NestedLoopStep,
  bound: "lower" | "upper",
): number {
  if (isConditionalLoop(s)) return bound === "upper" ? (s.repeat ?? 1) : 1;
  return s.repeat ?? 1;
}

export function isLoopStep(s: Step): s is LoopStep {
  return s.type === "loop";
}
export function isHttpStep(s: Step): s is HttpStep {
  return s.type === "http";
}
export function isIfStep(s: Step): s is IfStep {
  return s.type === "if";
}
export function isParallelStep(s: Step): s is ParallelStep {
  return s.type === "parallel";
}
export function isMixStep(s: Step): s is MixStep {
  return s.type === "mix";
}

/** 맨 위의 흐름 나누기 스텝. */
export function findMix(steps: ReadonlyArray<Step>): MixStep | null {
  return steps.find(isMixStep) ?? null;
}

/** `stepId`가 흐름 나누기 자신이거나 그 흐름 안의 스텝인가. */
export function isInMix(steps: ReadonlyArray<Step>, stepId: string): boolean {
  const mix = findMix(steps);
  return mix !== null && findStepById([mix], stepId) !== null;
}

/** 맨 위이거나 흐름 바로 아래인가 — 흐름 바로 아래는 맨 위와 같은 스텝을 담을 수 있다. */
export function isTopPlace(steps: ReadonlyArray<Step>, stepId: string): boolean {
  const lists: ReadonlyArray<Step>[] = [
    steps,
    ...(findMix(steps)?.flows.map((f) => f.steps) ?? []),
  ];
  return lists.some((list) => list.some((s) => s.id === stepId));
}

/** 비울 수 없는 목록(반복 본문·참 가지·elif 가지·분기)에 하나 남은 스텝인가. 흐름은 비면 함께
 *  없어지므로 여기 들지 않는다. */
export function isOnlyInRequiredList(steps: ReadonlyArray<Step>, stepId: string): boolean {
  return steps.some((s) => {
    const required: ReadonlyArray<Step>[] =
      s.type === "loop"
        ? [s.do]
        : s.type === "if"
          ? [s.then, ...s.elif.map((e) => e.then)]
          : s.type === "parallel"
            ? s.branches.map((b) => b.steps)
            : [];
    const others: ReadonlyArray<Step>[] =
      s.type === "if" ? [s.else] : s.type === "mix" ? s.flows.map((f) => f.steps) : [];
    return (
      required.some((list) => list.length === 1 && list[0].id === stepId) ||
      [...required, ...others].some((list) => isOnlyInRequiredList(list, stepId))
    );
  });
}

/** 스텝이 든 흐름의 번호(0부터, 어느 깊이든). 흐름 밖이거나 흐름 나누기 자신이면 null. */
export function flowIndexOf(steps: ReadonlyArray<Step>, stepId: string): number | null {
  const at = findMix(steps)?.flows.findIndex((f) => findStepById(f.steps, stepId) !== null) ?? -1;
  return at < 0 ? null : at;
}

/** 어느 깊이에든 loop가 있는가 — 회차별 집계 상한 칸을 보일지 정한다. */
export function scenarioHasLoop(steps: ReadonlyArray<Step>): boolean {
  return steps.some((s) => {
    if (s.type === "loop") return true;
    if (s.type === "if")
      return [s.then, ...s.elif.map((e) => e.then), s.else].some(scenarioHasLoop);
    if (s.type === "mix") return s.flows.some((f) => scenarioHasLoop(f.steps));
    return false;
  });
}

/** Depth-first list of every http leaf, recursing through both container types
 *  to any depth (9c: bodies/branches are now Step[]). Return type unchanged. */
export function flattenHttpSteps(steps: ReadonlyArray<Step>): HttpStep[] {
  const out: HttpStep[] = [];
  for (const s of steps) {
    if (s.type === "http") out.push(s);
    else if (s.type === "loop") out.push(...flattenHttpSteps(s.do));
    else if (s.type === "parallel") {
      for (const b of s.branches) out.push(...flattenHttpSteps(b.steps));
    } else if (s.type === "mix") {
      for (const f of s.flows) out.push(...flattenHttpSteps(f.steps));
    } else {
      // if
      out.push(...flattenHttpSteps(s.then));
      for (const e of s.elif) out.push(...flattenHttpSteps(e.then));
      out.push(...flattenHttpSteps(s.else));
    }
  }
  return out;
}

/** 반복 1회의 http 스텝 수. 흐름 나누기는 반복마다 한 흐름만 돌므로 흐름 평균이다. */
export function iterationLeafAverage(steps: ReadonlyArray<Step>): number {
  const mix = findMix(steps);
  if (mix === null) return flattenHttpSteps(steps).length;
  const outside = flattenHttpSteps(steps.filter((s) => s !== mix)).length;
  return outside + flattenHttpSteps([mix]).length / mix.flows.length;
}

/** 미리 실행 1회의 http 스텝 수. 흐름마다 앞 스텝 → 흐름 → 뒤 스텝을 한 번씩 돈다. */
export function testRunLeafCount(steps: ReadonlyArray<Step>): number {
  const mix = findMix(steps);
  if (mix === null) return flattenHttpSteps(steps).length;
  const outside = flattenHttpSteps(steps.filter((s) => s !== mix)).length;
  return outside * mix.flows.length + flattenHttpSteps([mix]).length;
}

/** True when the scenario applies any think time — root default or any (nested)
 *  step's think_time. Drives the open-loop ignore toggle's visibility and the
 *  buildProfile field gate (spec §6.4). */
export function scenarioHasThink(sc: Scenario): boolean {
  if (sc.default_think_time != null) return true;
  return flattenHttpSteps(allSteps(sc)).some((h) => h.think_time != null);
}

/** The sequence a step actually lives in — used by the inspector to clamp move
 *  up/down. Fully recursive (9c). Falls back to the top-level list if not found. */
export function findStepSiblings(steps: ReadonlyArray<Step>, stepId: string): ReadonlyArray<Step> {
  return siblingsOrNull(steps, stepId) ?? steps;
}

function siblingsOrNull(steps: ReadonlyArray<Step>, stepId: string): ReadonlyArray<Step> | null {
  if (steps.some((s) => s.id === stepId)) return steps;
  for (const s of steps) {
    if (s.type === "loop") {
      const r = siblingsOrNull(s.do, stepId);
      if (r) return r;
    } else if (s.type === "parallel") {
      for (const b of s.branches) {
        const r = siblingsOrNull(b.steps, stepId);
        if (r) return r;
      }
    } else if (s.type === "mix") {
      for (const f of s.flows) {
        const r = siblingsOrNull(f.steps, stepId);
        if (r) return r;
      }
    } else if (s.type === "if") {
      let r = siblingsOrNull(s.then, stepId);
      if (r) return r;
      for (const e of s.elif) {
        r = siblingsOrNull(e.then, stepId);
        if (r) return r;
      }
      r = siblingsOrNull(s.else, stepId);
      if (r) return r;
    }
  }
  return null;
}

/** One-line human summary of an if/elif condition tree (leaf "left op right",
 *  groups joined by AND/OR; exists/empty drop the right operand). Shared by the
 *  canvas if-node and the test-run panel. */
export function summarizeCondition(c: Condition): string {
  if ("all" in c) return c.all.map(summarizeCondition).join(" AND ");
  if ("any" in c) return c.any.map(summarizeCondition).join(" OR ");
  const noRight = c.op === "exists" || c.op === "empty";
  return `${c.left || "?"} ${c.op}${noRight ? "" : ` ${c.right ?? ""}`}`;
}

/** Find a step of ANY type by id, descending into both container types (9c).
 *  Needed so the inspector can select a nested loop/if container, not just an
 *  http leaf (flattenHttpSteps only returns leaves). */
export function findStepById(steps: ReadonlyArray<Step>, stepId: string | null): Step | null {
  if (stepId === null) return null;
  for (const s of steps) {
    if (s.id === stepId) return s;
    if (s.type === "loop") {
      const r = findStepById(s.do, stepId);
      if (r) return r;
    } else if (s.type === "parallel") {
      for (const b of s.branches) {
        const r = findStepById(b.steps, stepId);
        if (r) return r;
      }
    } else if (s.type === "mix") {
      for (const f of s.flows) {
        const r = findStepById(f.steps, stepId);
        if (r) return r;
      }
    } else if (s.type === "if") {
      let r = findStepById(s.then, stepId);
      if (r) return r;
      for (const e of s.elif) {
        r = findStepById(e.then, stepId);
        if (r) return r;
      }
      r = findStepById(s.else, stepId);
      if (r) return r;
    }
  }
  return null;
}

/** stepId가 parallel 분기 서브트리 안에 있으면 true(분기 안의 중첩 loop/if 포함).
 *  시나리오 기본 think time이 **적용되지 않는** 영역 판정 — 엔진 runner/trace의 Parallel arm이
 *  분기 재귀에 default를 넘기지 않는 규칙(spec R4)의 UI 미러. 못 찾으면 false. */
export function isInsideParallelBranch(steps: ReadonlyArray<Step>, stepId: string): boolean {
  const walk = (list: ReadonlyArray<Step>, inBranch: boolean): boolean | null => {
    for (const s of list) {
      if (s.id === stepId) return inBranch;
      if (s.type === "loop") {
        const r = walk(s.do, inBranch);
        if (r !== null) return r;
      } else if (s.type === "parallel") {
        for (const b of s.branches) {
          const r = walk(b.steps, true);
          if (r !== null) return r;
        }
      } else if (s.type === "mix") {
        for (const f of s.flows) {
          const r = walk(f.steps, inBranch);
          if (r !== null) return r;
        }
      } else if (s.type === "if") {
        for (const list2 of [s.then, ...s.elif.map((e) => e.then), s.else]) {
          const r = walk(list2, inBranch);
          if (r !== null) return r;
        }
      }
    }
    return null;
  };
  return walk(steps, false) ?? false;
}

/** 스텝이 속한 최상위 조상의 인덱스 (중첩이면 그 컨테이너, 최상위면 자신).
 *  저장 다이얼로그 기본 체크와 삽입 위치("선택 스텝의 최상위 조상 바로 뒤")가 공유. */
export function topAncestorIndex(steps: ReadonlyArray<Step>, stepId: string | null): number | null {
  if (stepId === null) return null;
  for (let i = 0; i < steps.length; i++) {
    if (findStepById([steps[i]], stepId)) return i;
  }
  return null;
}

export const CookieJarMode = z.enum(["auto", "off"]);
export type CookieJarMode = z.infer<typeof CookieJarMode>;

export const ScenarioModel = z
  .object({
    version: z.literal(1),
    name: z.string().min(1, "name required"),
    cookie_jar: CookieJarMode.default("auto"),
    variables: z.record(z.string(), z.union([z.string(), GenSpecModel])).default({}),
    default_think_time: ThinkTimeModel.optional(),
    notes: z.string().optional(),
    // VU당 한 번 도는 준비 구간. http 스텝만 둔다.
    setup: z
      .object({ steps: z.array(HttpStepModel) })
      .strict()
      .optional(),
    steps: z
      .array(StepModel)
      .superRefine((steps, ctx) => {
        // 흐름 나누기는 시나리오에 하나만.
        steps
          .flatMap((s, i) => (s.type === "mix" ? [i] : []))
          .slice(1)
          .forEach((i) => {
            ctx.addIssue({
              code: z.ZodIssueCode.custom,
              message: "mix: only_one",
              path: [i],
            });
          });
      })
      .default([]),
  })
  .strict();
export type Scenario = z.infer<typeof ScenarioModel>;

/** 준비 스텝(없으면 빈 배열). */
export function setupSteps(s: Scenario): HttpStep[] {
  return s.setup?.steps ?? [];
}

/** 최상위 준비 스텝인가. */
export function isSetupStep(s: Scenario, stepId: string): boolean {
  return setupSteps(s).some((x) => x.id === stepId);
}

/** 준비 스텝 → 본 스텝 순서의 모든 스텝. */
export function allSteps(s: Scenario): Step[] {
  return [...setupSteps(s), ...s.steps];
}

export function newEmptyScenario(name = "Untitled"): Scenario {
  return {
    version: 1,
    name,
    cookie_jar: "auto",
    variables: {},
    steps: [],
  };
}
