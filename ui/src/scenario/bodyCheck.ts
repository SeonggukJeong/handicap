import { ko } from "../i18n/ko";
import type { Assertion, BodyCheckOp, BodyLine, HttpStep, StatusLine } from "./model";
import { jsonPathIsSimple } from "./jsonPathSimple";

/** 엔진 `checks::limits`와 같은 값 — 공용 픽스처 `testdata/body_check_limits.json`이 묶는다. */
export const BODY_CHECK_LIMITS = {
  max_per_step: 32,
  path_max: 500,
  value_max: 1000,
  one_of_max: 64,
  regex_max: 1000,
  regex_size_limit: 1 << 20,
  shown_actual_max: 200,
  /** 시나리오 전체 정규식 줄 수 — 에디터는 상한을 새로 넘기는 편집만 초안으로 막고(`bodyDraftIssue`),
   *  YAML로 이미 넘은 줄은 저장 때 서버가 거부한다. */
  regex_lines_max: 64,
} as const;

/** 에디터가 미리 잡는 본문 검사 줄의 문제(엔진 `checks::prepare` 사유와 짝). */
export type BodyCheckIssue =
  | "target_op"
  | "value_required"
  | "value_forbidden"
  | "value_shape"
  | "value_quote"
  | "ignore_case_na"
  | "trim_na"
  | "path_len"
  | "path_syntax"
  | "value_len"
  | "list_len"
  | "contains_empty"
  | "regex_len"
  | "regex_lookaround"
  | "regex_backref"
  | "order_not_number"
  | "too_many"
  | "regex_lines";

const ISSUES: ReadonlySet<string> = new Set<BodyCheckIssue>([
  "target_op",
  "value_required",
  "value_forbidden",
  "value_shape",
  "value_quote",
  "ignore_case_na",
  "trim_na",
  "path_len",
  "path_syntax",
  "value_len",
  "list_len",
  "contains_empty",
  "regex_len",
  "regex_lookaround",
  "regex_backref",
  "order_not_number",
  "too_many",
  "regex_lines",
]);

export function isBodyCheckIssue(s: string): s is BodyCheckIssue {
  return ISSUES.has(s);
}

/** `op`가 받는 `value`의 모양 (엔진 `ValueKind`). */
export type BodyValueKind = "none" | "one" | "non_empty" | "list" | "regex" | "number";

/** 경로 없이 본문 전체 글자에 쓸 수 있는가 (엔진 `allows_body_text`). */
export function opAllowsBodyText(op: BodyCheckOp): boolean {
  return (
    op === "not_empty" ||
    op === "empty" ||
    op === "contains" ||
    op === "not_contains" ||
    op === "matches" ||
    op === "not_matches"
  );
}

export function opValueKind(op: BodyCheckOp): BodyValueKind {
  switch (op) {
    case "exists":
    case "not_exists":
    case "not_empty":
    case "empty":
      return "none";
    case "eq":
    case "ne":
      return "one";
    case "contains":
    case "not_contains":
      return "non_empty";
    case "one_of":
    case "not_one_of":
      return "list";
    case "matches":
    case "not_matches":
      return "regex";
    case "gt":
    case "gte":
    case "lt":
    case "lte":
      return "number";
  }
}

/** 「대소문자 무시」를 쓸 수 있는가 (엔진 `allows_ignore_case`). */
export function opAllowsIgnoreCase(op: BodyCheckOp): boolean {
  return opAllowsTrim(op) || op === "matches" || op === "not_matches";
}

/** 「앞뒤 공백 무시」를 쓸 수 있는가 (엔진 `allows_trim`). */
export function opAllowsTrim(op: BodyCheckOp): boolean {
  return (
    op === "eq" ||
    op === "ne" ||
    op === "contains" ||
    op === "not_contains" ||
    op === "one_of" ||
    op === "not_one_of"
  );
}

export function statusLines(asserts: ReadonlyArray<Assertion>): StatusLine[] {
  return asserts.filter((a): a is StatusLine => a.kind !== "body");
}

export function bodyLines(asserts: ReadonlyArray<Assertion>): BodyLine[] {
  return asserts.filter((a): a is BodyLine => a.kind === "body");
}

/** 변수를 렌더하는 본문 줄 값(목록 원소 포함) — 정규식(`matches` 계열)은 변수를 쓰지 않아 뺀다.
 *  엔진 `checks::render_check_values`와 같은 자리. 글자가 아닌 값은 Zod가 따로 막는다. */
export function bodyCheckTemplateTexts(asserts: ReadonlyArray<Assertion>): string[] {
  const out: string[] = [];
  for (const l of bodyLines(asserts)) {
    if (opValueKind(l.op) === "regex") continue;
    const v = l.value;
    if (typeof v === "string") out.push(v);
    else if (Array.isArray(v)) for (const x of v) if (typeof x === "string") out.push(x);
  }
  return out;
}

export const cpLen = (s: string): number => [...s].length;

function hasTemplate(s: string): boolean {
  return s.includes("{{") || s.includes("${");
}

/** 엔진 `cmp::parse_finite`(Rust `f64` 문법 + 유한)과 같은 판정. `Number()`는 `0x10`·빈 글자를
 *  숫자로 읽으므로 Rust 소수 문법을 먼저 본다. */
function parseFinite(s: string): number | null {
  const t = s.trim();
  if (!/^[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?$/.test(t)) return null;
  const n = Number(t);
  return Number.isFinite(n) ? n : null;
}

/**
 * 브라우저 `RegExp`와 Rust `regex`가 명백히 다른 것만 본다 — 앞뒤 살피기와 역참조. 정규식은
 * 컴파일·실행하지 않는다(정규식 문법 오류는 서버가 저장·미리 실행에서 사유 글로 막는다).
 * 이스케이프한 글자와 글자 묶음(`[…]`, 중첩 포함) 안은 건너뛴다.
 */
function regexIssue(re: string): "regex_lookaround" | "regex_backref" | null {
  const cs = [...re];
  let depth = 0; // 글자 묶음 깊이
  for (let i = 0; i < cs.length; i++) {
    const c = cs[i];
    if (c === "\\") {
      const n = cs[i + 1];
      if (n !== undefined && n >= "1" && n <= "9") return "regex_backref";
      if (n === "k" && cs[i + 2] === "<") return "regex_backref";
      i++;
      continue;
    }
    if (depth > 0) {
      if (c === "[") depth++;
      else if (c === "]") depth--;
      continue;
    }
    if (c === "[") {
      depth = 1;
      // `[]…]`·`[^]…]`의 첫 `]`는 글자다.
      if (cs[i + 1] === "^") i++;
      if (cs[i + 1] === "]") i++;
      continue;
    }
    if (c === "(" && cs[i + 1] === "?") {
      const a = cs[i + 2];
      const b = cs[i + 3];
      if (a === "=" || a === "!") return "regex_lookaround";
      if (a === "<" && (b === "=" || b === "!")) return "regex_lookaround";
    }
  }
  return null;
}

/**
 * 본문 검사 줄 하나의 첫 문제(없으면 null). 순서는 엔진과 같다: 따옴표 규칙(읽기) → 대상 →
 * 경로 → 값 있음/없음/모양 → 옵션 → 값 종류별 길이·내용. 길이는 코드포인트.
 * UI가 잡지 않는 것: 정규식 문법 오류 전체와 경로의 escape 유효성 — 서버가 막는다.
 */
export function bodyCheckIssue(line: BodyLine): BodyCheckIssue | null {
  const kind = opValueKind(line.op);
  const v = line.value;
  const textOk = (x: unknown): boolean =>
    typeof x === "string" || (kind === "number" && typeof x === "number");
  if (v !== undefined && !(Array.isArray(v) ? v.every(textOk) : textOk(v))) return "value_quote";

  if (line.path === undefined && !opAllowsBodyText(line.op)) return "target_op";
  if (line.path !== undefined) {
    const n = cpLen(line.path);
    if (n === 0 || n > BODY_CHECK_LIMITS.path_max) return "path_len";
    if (!jsonPathIsSimple(line.path)) return "path_syntax";
  }

  if (kind === "none") {
    if (v !== undefined) return "value_forbidden";
  } else {
    if (v === undefined) return "value_required";
    if ((kind === "list") !== Array.isArray(v)) return "value_shape";
  }
  if (line.ignore_case === true && !opAllowsIgnoreCase(line.op)) return "ignore_case_na";
  if (line.trim === true && !opAllowsTrim(line.op)) return "trim_na";

  if (v === undefined || v === null) return null;
  if (Array.isArray(v)) {
    if (v.length === 0 || v.length > BODY_CHECK_LIMITS.one_of_max) return "list_len";
    for (const x of v) if (cpLen(String(x)) > BODY_CHECK_LIMITS.value_max) return "value_len";
    return null;
  }
  const text = String(v);
  switch (kind) {
    case "regex":
      if (cpLen(text) > BODY_CHECK_LIMITS.regex_max) return "regex_len";
      return regexIssue(text);
    case "non_empty":
      if (cpLen(text) > BODY_CHECK_LIMITS.value_max) return "value_len";
      return text === "" ? "contains_empty" : null;
    case "number":
      if (cpLen(text) > BODY_CHECK_LIMITS.value_max) return "value_len";
      return !hasTemplate(text) && parseFinite(text) === null ? "order_not_number" : null;
    default:
      return cpLen(text) > BODY_CHECK_LIMITS.value_max ? "value_len" : null;
  }
}

/** 정규식 줄(`matches`·`not_matches`) 수 — 엔진 `checks::regex_line_count`와 같은 셈. */
export function regexLineCount(httpSteps: ReadonlyArray<HttpStep>): number {
  let n = 0;
  for (const s of httpSteps) for (const l of bodyLines(s.assert)) if (opValueKind(l.op) === "regex") n++;
  return n;
}

/**
 * 스텝 `stepId`의 `index`번째 자리에 둘 초안 줄의 첫 문제: 줄 규칙(`bodyCheckIssue`) 다음, 시나리오
 * 전체 정규식 줄 상한(엔진 `check_regex_line_budget`). `httpSteps` = 시나리오의 모든 http 스텝(준비
 * 스텝·loop·if·parallel 안 포함 — `flattenHttpSteps(allSteps(model))`). 상한은 이 편집이 정규식 줄을
 * **늘릴 때만**(새 줄이거나 정규식 아닌 줄을 정규식으로 바꿀 때) 본다 — YAML로 이미 넘은 줄을 고치는
 * 편집은 막지 않고 저장 때 서버 사유 글에 맡긴다.
 */
export function bodyDraftIssue(
  httpSteps: ReadonlyArray<HttpStep>,
  stepId: string,
  index: number,
  line: BodyLine,
): BodyCheckIssue | null {
  const own = bodyCheckIssue(line);
  if (own !== null || opValueKind(line.op) !== "regex") return own;
  const step = httpSteps.find((s) => s.id === stepId);
  const old = step ? bodyLines(step.assert)[index] : undefined;
  if (old !== undefined && opValueKind(old.op) === "regex") return null;
  return regexLineCount(httpSteps) >= BODY_CHECK_LIMITS.regex_lines_max ? "regex_lines" : null;
}

/** 문제 코드의 한국어 사유 — 엔진 사유 글과 같은 말(에디터·서버 400이 같게 읽힌다). */
export function bodyCheckIssueText(issue: BodyCheckIssue): string {
  const t = ko.editor.bodyCheckIssue;
  const L = BODY_CHECK_LIMITS;
  switch (issue) {
    case "path_len":
      return t.pathLen(L.path_max);
    case "value_len":
      return t.valueLen(L.value_max);
    case "list_len":
      return t.listLen(L.one_of_max);
    case "regex_len":
      return t.regexLen(L.regex_max);
    case "too_many":
      return t.tooMany(L.max_per_step);
    case "regex_lines":
      return t.regexLines(L.regex_lines_max);
    default:
      return t.fixed[issue];
  }
}
