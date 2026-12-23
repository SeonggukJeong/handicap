import {
  allSteps,
  findMix,
  flattenHttpSteps,
  isParallelStep,
  setupSteps,
  type Scenario,
  type Step,
  type Condition,
  type HttpStep,
  type ParallelStep,
} from "./model";
import { splitFlowToken } from "./flowToken";
import { PURE_FLOW } from "./cast";
import { bodyCheckTemplateTexts } from "./bodyCheck";

const FLOW_VAR_RE = /\{\{\s*([^}]+?)\s*\}\}/g;

// ${ NAME } / ${ NAME:-default } — name only (mirrors templateParams.ENV_RE, datalist 힌트용).
const ENV_VAR_RE = /\$\{\s*([^}:]+?)\s*(?::-[^}]*)?\}/g;
const ENV_RESERVED = new Set(["vu_id", "iter_id", "loop_index"]);

function collectEnvFromString(s: string, out: Set<string>): void {
  for (const m of s.matchAll(ENV_VAR_RE)) {
    if (!ENV_RESERVED.has(m[1])) out.add(m[1]);
  }
}

function collectEnvFromJson(value: unknown, out: Set<string>): void {
  if (typeof value === "string") collectEnvFromString(value, out);
  else if (Array.isArray(value)) for (const v of value) collectEnvFromJson(v, out);
  else if (value && typeof value === "object")
    for (const v of Object.values(value)) collectEnvFromJson(v, out);
}

/** 시나리오가 참조하는 `${ENV}` 변수명(예약 시스템 변수 제외) — InsertTemplateModal
 *  파라미터화 datalist 힌트용. scanFlowVars의 env 대응(같은 http-leaf request 필드 스캔). */
export function scanEnvVars(scenario: Scenario): Set<string> {
  const out = new Set<string>();
  for (const step of flattenHttpSteps(allSteps(scenario))) {
    collectEnvFromString(step.request.url, out);
    for (const v of Object.values(step.request.headers)) collectEnvFromString(v, out);
    const body = step.request.body;
    if (body?.kind === "raw") collectEnvFromString(body.value, out);
    else if (body?.kind === "form")
      for (const v of Object.values(body.value)) collectEnvFromString(v, out);
    else if (body?.kind === "json") collectEnvFromJson(body.value, out);
    for (const t of bodyCheckTemplateTexts(step.assert)) collectEnvFromString(t, out);
  }
  return out;
}

function collectFromString(s: string, out: Set<string>): void {
  for (const m of s.matchAll(FLOW_VAR_RE)) {
    out.add(splitFlowToken(m[1]).base);
  }
}

function collectFromJson(value: unknown, out: Set<string>): void {
  if (typeof value === "string") {
    collectFromString(value, out);
  } else if (Array.isArray(value)) {
    for (const v of value) collectFromJson(v, out);
  } else if (value && typeof value === "object") {
    // Only string leaves are templated by the engine (8a) — keys are verbatim.
    for (const v of Object.values(value)) collectFromJson(v, out);
  }
}

/** http 스텝 요청이 strict 렌더하는 글자(url·헤더 값·본문)의 `{{var}}` 참조. */
function collectRequestRefs(step: HttpStep, out: Set<string>): void {
  collectFromString(step.request.url, out);
  for (const v of Object.values(step.request.headers)) collectFromString(v, out);
  const body = step.request.body;
  if (body?.kind === "raw") collectFromString(body.value, out);
  else if (body?.kind === "form")
    for (const v of Object.values(body.value)) collectFromString(v, out);
  else if (body?.kind === "json") collectFromJson(body.value, out);
}

/** 본문 검사 줄 값(목록 원소 포함, `matches` 계열 제외)의 `{{var}}` 참조 — 너그러운 렌더 자리. */
function collectBodyCheckRefs(step: HttpStep, out: Set<string>): void {
  for (const t of bodyCheckTemplateTexts(step.assert)) collectFromString(t, out);
}

/** http 스텝 한 개가 렌더하는 모든 자리의 `{{var}}` 참조 — url·헤더·본문 + 본문 검사 값.
 *  엔진 `request_flow_refs`(executor.rs)와 같은 자리; 새 렌더 자리는 여기에만 더한다. */
export function collectHttpStepRefs(step: HttpStep, out: Set<string>): void {
  collectRequestRefs(step, out);
  collectBodyCheckRefs(step, out);
}

/**
 * All distinct `{{var}}` names referenced by a scenario, across url, header
 * values, form body values, and JSON body string leaves — recursing into loop
 * `do:` bodies via flattenHttpSteps. `${ENV}` / `${vu_id}` are a different
 * namespace and are not returned (mirrors engine template.rs).
 */
export function scanFlowVars(scenario: Scenario): Set<string> {
  const out = new Set<string>();
  for (const step of flattenHttpSteps(allSteps(scenario))) collectHttpStepRefs(step, out);
  return out;
}

function collectCondRefs(c: Condition, out: Set<string>): void {
  if ("all" in c) {
    for (const x of c.all) collectCondRefs(x, out);
    return;
  }
  if ("any" in c) {
    for (const x of c.any) collectCondRefs(x, out);
    return;
  }
  collectFromString(c.left, out);
  if (c.right !== undefined) collectFromString(c.right, out);
}

/**
 * refName → 그 ref를 참조하는 STEP들의 문서순 stepId 배열. 표면 = 각 http 스텝의
 * url/header/body PLUS if/elif 조건 오퍼랜드(scanFlowVars가 건너뛰는). loop `do`,
 * if `then`/`elif[].then`/`else`, parallel `branches[].steps`, mix `flows[].steps`를 재귀한다. 한 스텝에서
 * 같은 ref를 여러 번 써도 그 스텝은 1회만 기록(Set). refName은 splitFlowToken.base로
 * 정규화되고 bare `{{x}}`→`x`, namespaced `{{b.v}}`→`b.v`로 등장 형태대로 키된다.
 */
export function buildVarRefIndex(scenario: Scenario): Map<string, string[]> {
  const index = new Map<string, string[]>();
  const record = (stepId: string, refs: Set<string>): void => {
    for (const name of refs) {
      const arr = index.get(name);
      if (arr) arr.push(stepId);
      else index.set(name, [stepId]);
    }
  };
  const walk = (steps: ReadonlyArray<Step>): void => {
    for (const s of steps) {
      if (s.type === "http") {
        const refs = new Set<string>();
        collectHttpStepRefs(s, refs);
        record(s.id, refs);
      } else if (s.type === "loop") {
        walk(s.do);
        // 조건 반복: 본문을 먼저 훑은 뒤 `while` 조건의 `{{…}}`를 이 loop 스텝의 참조로 센다.
        if (s.while) {
          const refs = new Set<string>();
          collectCondRefs(s.while, refs);
          record(s.id, refs);
        }
      } else if (s.type === "parallel") {
        for (const b of s.branches) walk(b.steps);
      } else if (s.type === "mix") {
        for (const f of s.flows) walk(f.steps);
      } else {
        const refs = new Set<string>();
        collectCondRefs(s.cond, refs);
        for (const e of s.elif) collectCondRefs(e.cond, refs);
        record(s.id, refs);
        walk(s.then);
        for (const e of s.elif) walk(e.then);
        walk(s.else);
      }
    }
  };
  walk(allSteps(scenario));
  return index;
}

/**
 * Per-variable count of how many STEPS reference each `{{var}}` (cast-normalized).
 * Derived from buildVarRefIndex (single walker) — a var used multiple times in one
 * step counts once. Read-only usage hint; condition operands included (a hint must
 * not lie). Return type/semantics unchanged from before (R13).
 */
export function countFlowVarUsage(scenario: Scenario): Map<string, number> {
  const counts = new Map<string, number>();
  for (const [name, ids] of buildVarRefIndex(scenario)) counts.set(name, ids.length);
  return counts;
}

/** 일부 흐름에서만 값이 생기는 이름 1건. */
export type PartialFlowVar = {
  /** `ticket` 또는 `분기.변수`. */
  name: string;
  /** 값을 뽑는 흐름 이름, 문서순. */
  flows: string[];
  /** 값이 없을 수 있는 참조만, 문서순. `strict`는 요청(url·헤더·본문)에 쓰는 참조. */
  refs: { stepId: string; strict: boolean }[];
};

/**
 * 흐름 나누기의 일부 흐름만 뽑는 값과, 그 값이 없는 반복에서 닿는 참조.
 * 선언·준비 스텝·흐름 밖 스텝이 값을 주면 빠진다. 준비 스텝의 참조와 추출 순서는 보지 않는다.
 * 아무 흐름도 뽑지 않는 이름은 `undefinedVarRefs`가 맡는다. 참조 자리는 `buildVarRefIndex`와 같다.
 */
export function partialFlowVars(scenario: Scenario): PartialFlowVar[] {
  const mix = findMix(scenario.steps);
  if (!mix) return [];

  const producedBy = (steps: Step[]): Set<string> => {
    const sub: Scenario = { ...scenario, setup: undefined, steps };
    return new Set([...flatExtractNames(sub), ...collectNamespacedProducers(sub)]);
  };
  const flows = mix.flows.map((f) => ({ name: f.name, produced: producedBy(f.steps) }));
  // 모든 반복에 있는 값: 선언 + 흐름 나누기 밖(준비 스텝 포함)의 추출.
  const everywhere = new Set([
    ...Object.keys(scenario.variables),
    ...setupSteps(scenario).flatMap((s) => s.extract.map((e) => e.var)),
    ...producedBy(scenario.steps.filter((s) => s !== mix)),
  ]);

  const found = new Map<string, PartialFlowVar>();
  for (const f of flows) {
    for (const name of f.produced) {
      if (everywhere.has(name)) continue;
      const hit = found.get(name);
      if (!hit) found.set(name, { name, flows: [f.name], refs: [] });
      else if (!hit.flows.includes(f.name)) hit.flows.push(f.name);
    }
  }

  const record = (
    stepId: string,
    strict: Set<string>,
    lenient: Set<string>,
    has: ReadonlySet<string>,
  ): void => {
    for (const name of new Set([...strict, ...lenient])) {
      if (has.has(name)) continue;
      found.get(name)?.refs.push({ stepId, strict: strict.has(name) });
    }
  };
  const NONE: Set<string> = new Set();
  // `has` = 이 자리에 오는 반복이면 반드시 지나는 흐름·분기가 뽑는 이름.
  const walk = (steps: ReadonlyArray<Step>, has: ReadonlySet<string>): void => {
    for (const s of steps) {
      if (s.type === "http") {
        const strict = new Set<string>();
        collectRequestRefs(s, strict);
        const lenient = new Set<string>();
        collectBodyCheckRefs(s, lenient);
        record(s.id, strict, lenient, has);
      } else if (s.type === "loop") {
        walk(s.do, has);
        if (s.while) {
          const refs = new Set<string>();
          collectCondRefs(s.while, refs);
          record(s.id, NONE, refs, has);
        }
      } else if (s.type === "parallel") {
        for (const b of s.branches)
          walk(b.steps, new Set([...has, ...collectSubtreeExtractNames(b.steps)]));
      } else if (s.type === "mix") {
        s.flows.forEach((f, i) => walk(f.steps, flows[i].produced));
      } else {
        const refs = new Set<string>();
        collectCondRefs(s.cond, refs);
        for (const e of s.elif) collectCondRefs(e.cond, refs);
        record(s.id, NONE, refs, has);
        walk(s.then, has);
        for (const e of s.elif) walk(e.then, has);
        walk(s.else, has);
      }
    }
  };
  walk(scenario.steps, NONE);

  // 반복마다 흐름 하나를 실행하므로, 모든 흐름이 뽑으면 없는 반복이 없다.
  return [...found.values()].filter((v) => v.refs.length > 0 && v.flows.length < flows.length);
}

/** 선언 키 ∪ 모든 http 스텝(분기 포함)의 extract var bare 이름 (R2). */
export function collectProducedVars(scenario: Scenario): Set<string> {
  const out = new Set<string>();
  for (const k of Object.keys(scenario.variables)) out.add(k);
  for (const step of flattenHttpSteps(allSteps(scenario)))
    for (const e of step.extract) out.add(e.var);
  return out;
}

/** 분기 값이 생기는 parallel 노드 — 맨 위와 흐름 바로 아래, 문서순. */
function parallelSteps(scenario: Scenario): ParallelStep[] {
  return scenario.steps
    .flatMap((s): Step[] => (s.type === "mix" ? s.flows.flatMap((f) => f.steps) : [s]))
    .filter(isParallelStep);
}

/** parallel 분기 B의 http extract var마다 `${B.name}.${var}` → 구조적 분해(R3/R4).
 *  **문자열 분해 금지의 단일 소스** — 분기명에 점이 있어도 안전하다. */
export function namespacedProducerIndex(
  scenario: Scenario,
): Map<string, { branchName: string; varName: string }> {
  const out = new Map<string, { branchName: string; varName: string }>();
  for (const s of parallelSteps(scenario)) {
    for (const b of s.branches)
      for (const step of flattenHttpSteps(b.steps))
        for (const e of step.extract) {
          const display = `${b.name}.${e.var}`;
          if (!out.has(display)) out.set(display, { branchName: b.name, varName: e.var });
        }
  }
  return out;
}

/** 위 index의 키 집합. 순회 정의를 하나로 유지한다(거동 불변). */
export function collectNamespacedProducers(scenario: Scenario): Set<string> {
  return new Set(namespacedProducerIndex(scenario).keys());
}

/** parallel 분기에서 추출되는 bare 이름 집합 (R8 shadow 판정). */
export function parallelExtractNames(scenario: Scenario): Set<string> {
  const out = new Set<string>();
  for (const s of parallelSteps(scenario)) {
    for (const b of s.branches)
      for (const step of flattenHttpSteps(b.steps)) for (const e of step.extract) out.add(e.var);
  }
  return out;
}

/** 비-parallel 서브트리(최상위·loop `do`·if `then`/`elif[].then`/`else`)의 http extract
 *  var 집합 — 선언 키 미포함. parallel branches는 미하강: 분기 extract는 flat이 아니라
 *  `{{branch.var}}`로 네임스페이스되기 때문. 선언↔추출 충돌 배지 판정의 flat 항. */
export function flatExtractNames(scenario: Scenario): Set<string> {
  const out = new Set<string>();
  const walk = (steps: ReadonlyArray<Step>): void => {
    for (const s of steps) {
      if (s.type === "http") {
        for (const e of s.extract) out.add(e.var);
      } else if (s.type === "loop") {
        walk(s.do);
      } else if (s.type === "if") {
        walk(s.then);
        for (const e of s.elif) walk(e.then);
        walk(s.else);
      } else if (s.type === "mix") {
        for (const f of s.flows) walk(f.steps);
      }
      // parallel: NOT descended (branch extracts are namespaced, not flat).
    }
  };
  walk(allSteps(scenario));
  return out;
}

/** 선언 키 ∪ parallel 분기 **밖** http extract var (R2) = 선언 ∪ flatExtractNames.
 *  shadow 판정용 — walker는 flatExtractNames와 단일화. */
export function flatProducerNames(scenario: Scenario): Set<string> {
  const out = flatExtractNames(scenario);
  for (const k of Object.keys(scenario.variables)) out.add(k);
  return out;
}

/** key `${branch.name}.${base}` → 그 branch 서브트리에서 base를 참조하는 문서순 stepId (R3).
 *  같은 이름 branch가 여러 parallel 노드에 있으면 합쳐진다(엔진 branch-이름 네임스페이스 충실).
 *  분기 내부 자기 extract는 항상 bare `{{s}}`(base `s`)로 참조되므로 이 맵은 분기 내부 참조만
 *  담고, 다운스트림 `{{B.s}}`(base `B.s`)는 buildVarRefIndex가 담당한다(R4에서 합류). */
export function collectBranchInternalRefs(scenario: Scenario): Map<string, string[]> {
  const index = new Map<string, string[]>();
  for (const s of parallelSteps(scenario)) {
    for (const b of s.branches) {
      for (const step of flattenHttpSteps(b.steps)) {
        const refs = new Set<string>();
        collectHttpStepRefs(step, refs);
        for (const base of refs) {
          const key = `${b.name}.${base}`;
          const arr = index.get(key);
          if (arr) arr.push(step.id);
          else index.set(key, [step.id]);
        }
      }
    }
  }
  return index;
}

/** `undefinedVarRefs`의 판정 결과 1건 (Task 3, US1). */
export type UndefinedRef = {
  /** 위반 참조의 문서순 stepId만(정당한 위치 참조 제외). */
  stepIds: string[];
  /** 이 bare 이름을 추출하는 분기명, 문서순·dedup. namespaced 키는 항상 []. */
  candidates: string[];
  /** 위반 참조가 **같은 parallel 노드** 안 형제 분기 서브트리에만 있으면 "sibling", 하나라도
   *  그 밖(최상위·분기 밖 loop/if·다른 parallel 노드의 분기·namespaced)이면 "downstream"(더
   *  흔하고 수정 가능한 쪽 우선). 서로 다른 top-level parallel 노드는 순차 실행(엔진이 다음
   *  노드를 시작하기 전에 앞 노드가 `join_all`로 병합·완료)이므로, 한 노드의 분기에서 **다른**
   *  노드의 분기 extract를 bare로 참조해도 실제로는 정의돼 있다 — 그런 참조는 "sibling"이
   *  아니라 "downstream"(fix-2 blocker: 노드 정체성 없이 "어떤 분기 안이냐"만 봤을 땐 이걸
   *  형제로 오분류해 틀린 힌트를 냈다). */
  kind: "downstream" | "sibling";
  /** 위반 참조 중 하나라도 http 요청 표면(url/헤더/바디 — strict 렌더 → VU 전멸)에 있으면 true.
   *  false = 전부 if/elif cond 오퍼랜드(lenient `""` 평가 — run은 완주, 분기 오분류). */
  hasStrictRef: boolean;
};

/** parallel 분기 B **자신의** http extract var 집합 — B의 steps를 재귀한다(Trap A: 분기 안
 *  loop `do:`/if `then`/`elif[].then`/`else`까지 하강, 중첩 parallel은 하강 안 함). `flatExtractNames`의
 *  narrowing 관용구를 그대로 본뜬 것 — 대상이 scenario.steps 대신 임의 서브트리라는 점만 다르다. */
function collectSubtreeExtractNames(steps: ReadonlyArray<Step>): Set<string> {
  const out = new Set<string>();
  const walk = (list: ReadonlyArray<Step>): void => {
    for (const s of list) {
      if (s.type === "http") {
        for (const e of s.extract) out.add(e.var);
      } else if (s.type === "loop") {
        walk(s.do);
      } else if (s.type === "if") {
        walk(s.then);
        for (const e of s.elif) walk(e.then);
        walk(s.else);
      }
      // mix: 맨 위에만 있어 분기 안에는 없다.
      // parallel: 분기 안 재중첩은 비목표(ADR-0033 top-level-only) — 하강 안 함.
    }
  };
  walk(steps);
  return out;
}

/**
 * 참조를 **위치**로 판정하는 미정의 변수 맵(Task 3/4, US1 — VariablesPanel의 유일한 판정 소스,
 * 옛 전역·conservative `undefinedVars`는 Task 4에서 제거됨). 각 `{{token}}` 참조가 트리의
 * **어디**에 있는지로 판정한다:
 *   - parallel 분기 B의 서브트리 **안**(B 안 중첩 loop/if 포함, Trap A) = 선언 ∪ flatExtractNames ∪
 *     B **자신의** extract.
 *   - 그 외(최상위·분기 밖 loop/if·다른 형제 분기) = 선언 ∪ flatExtractNames만(B의 extract는 안 셈).
 *   - namespaced(점 포함) 참조는 위치 무관하게 `collectNamespacedProducers`로 전역 해석 — 같은
 *     parallel 노드 **안**에서 `{{B.v}}`를 참조해도 정의됨으로 본다(런타임은 `join_all` 이후에나
 *     병합돼 미해결이지만, spec §2.2.2가 명시한 의도된 false-negative — 고치지 말 것).
 * `candidates`(bare 전용) = 그 이름을 자신의 extract로 갖는 분기명, 문서순·dedup 배열 — 점으로
 * 쪼개 매칭하지 않는다(namespaced 미정의 키는 항상 `candidates: []`).
 */
export function undefinedVarRefs(scenario: Scenario): Map<string, UndefinedRef> {
  const flatBase = flatProducerNames(scenario); // 선언 ∪ 비-parallel extract
  const namespaced = collectNamespacedProducers(scenario);

  // 최상위·흐름 바로 아래 parallel 노드 각 분기의 자기 extract 집합 — candidates 산출 전용, 문서순.
  // `collectSubtreeExtractNames`가 여기와 아래 `walk`의 parallel arm 두 곳에서 각자
  // 다시 호출된다(공유 메모 없음) — 여긴 `parallelSteps`(최상위·흐름 바로 아래)만
  // 보고, `walk`는 자신이 순회하며 만나는 parallel(어떤 깊이든)을 전부 본다. 둘이 지금
  // 일치하는 건 ADR-0033의 top-level-only 강제(분기 안 재중첩 parallel을 UI가 만들 수
  // 없음) 덕분 — 이 강제가 풀려 분기 안에 parallel을 authoring할 수 있게 되면 이 둘의
  // 스캔 범위가 갈라진다(재검토 필요, 아래 `walk` parallel arm의 짝 주석 참고).
  const branchOwn: { name: string; nodeId: string; names: Set<string> }[] = [];
  for (const s of parallelSteps(scenario)) {
    for (const b of s.branches)
      branchOwn.push({ name: b.name, nodeId: s.id, names: collectSubtreeExtractNames(b.steps) });
  }
  const candidatesFor = (bareName: string): string[] => {
    const out: string[] = [];
    for (const bp of branchOwn)
      if (bp.names.has(bareName) && !out.includes(bp.name)) out.push(bp.name);
    return out;
  };
  // 이 bare 이름을 추출하는 후보 분기들이 속한 parallel **노드** id 집합(fix-2 blocker) —
  // candidatesFor와 같은 branchOwn 소스를 노드-id 축으로 인덱싱, kind(sibling/downstream)
  // 재판정의 "같은 노드" 여부를 가리는 데만 쓰인다(candidates 자체는 여전히 bare 분기명만).
  const candidateNodeIdsFor = (bareName: string): Set<string> => {
    const out = new Set<string>();
    for (const bp of branchOwn) if (bp.names.has(bareName)) out.add(bp.nodeId);
    return out;
  };

  const acc = new Map<
    string,
    { stepIds: string[]; sawDownstream: boolean; sawStrict: boolean; ownerNodeIds: Set<string> }
  >();
  const record = (
    name: string,
    stepId: string,
    insideBranch: boolean,
    ownerNodeId: string | null,
    strict: boolean,
  ): void => {
    let a = acc.get(name);
    if (!a) {
      a = { stepIds: [], sawDownstream: false, sawStrict: false, ownerNodeIds: new Set() };
      acc.set(name, a);
    }
    a.stepIds.push(stepId);
    if (strict) a.sawStrict = true;
    if (!insideBranch) a.sawDownstream = true;
    else if (ownerNodeId !== null) a.ownerNodeIds.add(ownerNodeId);
  };

  // own = 현재 위치가 속한 분기의 자기 extract 집합 + 그 분기를 소유한 parallel 노드 id(분기
  // 밖이면 null). nodeId는 fix-2 blocker의 sibling/downstream 재판정(같은 노드인지)에만 쓰인다.
  // namespaced는 own과 무관하게 전역 `namespaced`로만 해석(위 doc의 declared-limit).
  const judge = (
    refs: Set<string>,
    stepId: string,
    own: { nodeId: string; names: Set<string> } | null,
    strict: boolean,
  ): void => {
    for (const name of refs) {
      if (flatBase.has(name)) continue;
      if (name.includes(".")) {
        if (namespaced.has(name)) continue;
        // `insideBranch=false` here is a *policy* choice, not a positional fact
        // about where this ref sits — namespaced (`B.v`) refs are always
        // classified "downstream" regardless of whether the ref is textually
        // inside a parallel branch, because a dotted ref only resolves after
        // the branch's `join_all` completes (never "sibling" — see `judge`'s
        // doc above and `UndefinedRef.kind`).
        record(name, stepId, false, null, strict);
        continue;
      }
      if (own !== null && own.names.has(name)) continue;
      record(name, stepId, own !== null, own?.nodeId ?? null, strict);
    }
  };

  const walk = (
    steps: ReadonlyArray<Step>,
    own: { nodeId: string; names: Set<string> } | null,
  ): void => {
    for (const s of steps) {
      if (s.type === "http") {
        const refs = new Set<string>();
        collectRequestRefs(s, refs);
        judge(refs, s.id, own, true);
        // 본문 검사 값은 너그럽게 렌더된다(풀리지 않으면 그 줄 실패, VU 생존) → strict=false.
        // 요청에도 쓴 이름은 위에서 이미 셌다(한 스텝은 이름마다 한 번).
        const checkRefs = new Set<string>();
        collectBodyCheckRefs(s, checkRefs);
        for (const n of refs) checkRefs.delete(n);
        judge(checkRefs, s.id, own, false);
      } else if (s.type === "loop") {
        walk(s.do, own);
        // 조건 반복: 본문 뒤에 `while` 조건을 판정(lenient 평가 → strict=false).
        if (s.while) {
          const refs = new Set<string>();
          collectCondRefs(s.while, refs);
          judge(refs, s.id, own, false);
        }
      } else if (s.type === "parallel") {
        // `collectSubtreeExtractNames` re-derived here (no shared memo with the
        // `branchOwn` precompute above) — this call sees *whatever* parallel
        // `walk` recurses into, any depth, while `branchOwn` only scans
        // `parallelSteps` (top level and directly under a flow). Currently equivalent
        // by construction (ADR-0033 forbids authoring a parallel nested inside
        // a branch), so this only ever fires for those same parallels — see
        // the `branchOwn` comment above for the invariant this depends on.
        for (const b of s.branches)
          walk(b.steps, { nodeId: s.id, names: collectSubtreeExtractNames(b.steps) });
      } else if (s.type === "mix") {
        for (const f of s.flows) walk(f.steps, own);
      } else {
        const refs = new Set<string>();
        collectCondRefs(s.cond, refs);
        for (const e of s.elif) collectCondRefs(e.cond, refs);
        judge(refs, s.id, own, false);
        walk(s.then, own);
        for (const e of s.elif) walk(e.then, own);
        walk(s.else, own);
      }
    }
  };
  // 준비 스텝은 선언과 자기 구간 안의 추출만 본다 — 본 스텝의 추출은 준비 뒤에 생긴다.
  const setupBase = new Set(Object.keys(scenario.variables));
  for (const s of setupSteps(scenario)) for (const e of s.extract) setupBase.add(e.var);
  for (const s of setupSteps(scenario)) {
    const refs = new Set<string>();
    collectRequestRefs(s, refs);
    for (const name of refs) if (!setupBase.has(name)) record(name, s.id, false, null, true);
    const checkRefs = new Set<string>();
    collectBodyCheckRefs(s, checkRefs);
    for (const n of refs) checkRefs.delete(n);
    for (const name of checkRefs) if (!setupBase.has(name)) record(name, s.id, false, null, false);
  }
  walk(scenario.steps, null);

  const out = new Map<string, UndefinedRef>();
  for (const [name, a] of acc) {
    // sibling = 다운스트림 occurrence가 전혀 없고(sawDownstream===false) *그리고* 위반이
    // 일어난 분기의 소유 노드 중 적어도 하나가 그 이름을 추출하는 후보 분기의 소유 노드와
    // 일치할 때만(fix-2 blocker) — 서로 다른 top-level parallel 노드는 순차 실행(join_all 후
    // 다음 노드)이라 노드 경계를 넘는 참조는 실제로 정의돼 있으므로 "downstream"으로 분류해
    // 올바른 {{branch.var}} 힌트를 보여준다.
    //
    // 혼합 케이스 tie-break(`.some()`): 한 이름이 같은-노드 위반과 교차-노드 위반에 **동시에**
    // 걸리면 "sibling"이 이긴다. 행은 하나뿐인데 두 occurrence의 정답이 달라(교차-노드 쪽만
    // {{B.v}}로 고칠 수 있다) 어느 문구를 골라도 한쪽엔 안 맞는 자리다 — 현재는 보수적으로
    // "참조 불가"를 알린다. `.every()`로 바꾸면 실행 가능한 힌트 쪽을 우선하게 된다(§B13 후속).
    let kind: "downstream" | "sibling";
    if (a.sawDownstream) {
      kind = "downstream";
    } else {
      const candidateNodeIds = candidateNodeIdsFor(name);
      const sameNode = [...a.ownerNodeIds].some((nid) => candidateNodeIds.has(nid));
      kind = sameNode ? "sibling" : "downstream";
    }
    out.set(name, {
      stepIds: a.stepIds,
      candidates: name.includes(".") ? [] : candidatesFor(name),
      kind,
      hasStrictRef: a.sawStrict,
    });
  }
  return out;
}

export interface ParallelVarIdentity {
  branchName: string;
  varName: string;
  /** `${branchName}.${varName}` — 엔진 다운스트림 네임스페이스 형(runner.rs:690). */
  display: string;
  /** varName이 flat producer(선언/비-parallel extract)와 충돌 = rename 비활성 근거. */
  isShadow: boolean;
  /** 분기 내부에서 bare `{{varName}}`을 참조하는 문서순 stepId. */
  branchRefIds: string[];
  /** 다운스트림 `{{display}}`을 참조하는 문서순 stepId. */
  namespacedRefIds: string[];
}

/** 최상위·흐름 바로 아래 parallel 노드의 각 branch × 각 http extract var마다 1 identity (R1/R4).
 *  display로 dedup(동명 branch·여러 스텝의 같은 var). 문자열 분해 없이 구조적 branch/var 유지. */
export function parallelVarIdentities(scenario: Scenario): ParallelVarIdentity[] {
  const flat = flatProducerNames(scenario);
  const branchInternal = collectBranchInternalRefs(scenario);
  const refIndex = buildVarRefIndex(scenario);
  const out: ParallelVarIdentity[] = [];
  const seen = new Set<string>();
  for (const s of parallelSteps(scenario)) {
    for (const b of s.branches) {
      for (const step of flattenHttpSteps(b.steps)) {
        for (const e of step.extract) {
          const display = `${b.name}.${e.var}`;
          if (seen.has(display)) continue;
          seen.add(display);
          out.push({
            branchName: b.name,
            varName: e.var,
            display,
            isShadow: flat.has(e.var),
            branchRefIds: branchInternal.get(display) ?? [],
            namespacedRefIds: refIndex.get(display) ?? [],
          });
        }
      }
    }
  }
  return out;
}

/** JSON 바디에서 **순수 단일 flow 토큰** `"{{x:json}}"`으로 쓰인 변수의 base 이름(pick-array
 *  spec §5) — 미정의 행의 `배열로 추가` 노출 조건. 혼합 leaf·캐스트 없음·env 토큰은 제외. */
export function jsonCastVarNames(scenario: Scenario): Set<string> {
  const out = new Set<string>();
  const walk = (v: unknown): void => {
    if (typeof v === "string") {
      const m = PURE_FLOW.exec(v.trim());
      if (m) {
        const { base, cast } = splitFlowToken(m[1]);
        if (cast === "json") out.add(base);
      }
    } else if (Array.isArray(v)) {
      for (const x of v) walk(x);
    } else if (v !== null && typeof v === "object") {
      for (const x of Object.values(v as Record<string, unknown>)) walk(x);
    }
  };
  for (const s of flattenHttpSteps(allSteps(scenario))) {
    const b = s.request.body;
    if (b && b.kind === "json") walk(b.value);
  }
  return out;
}
