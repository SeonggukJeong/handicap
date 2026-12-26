import { ko } from "../i18n/ko";
import { flattenHttpSteps, type Extract, type HttpStep, type Step } from "./model";
import { checkExtractPath } from "./extractPath";
import { pathReason, type PathField } from "./extractPathText";
import { bodyCheckIssueText, isBodyCheckIssue } from "./bodyCheck";
import { failureFieldPathIssueText, type FailureFieldPathIssue } from "./failureFields";

/** 배너 한 줄 (spec §5.4). step 항목 = 모델-가용(클릭 시 해당 스텝 선택),
 *  gate 항목 = YAML 파싱/Zod 게이트 실패(모델 stale — 스텝 선택 비활성). */
export type ScenarioProblem =
  | {
      kind: "step";
      stepId: string;
      message: string;
      /** `message`의 끝부분이고 백틱이 코드 표시인 글. 그 앞에는 사용자가 적은 이름이 있다. */
      reason?: string;
      /** 문제가 있는 추출 칸. index = 저장된 추출 목록의 번호, var = 그 추출의 변수 이름. */
      extract?: { index: number; field: PathField; var: string };
    }
  | { kind: "gate"; message: string }
  /** 모델은 유효하지만 스텝 선택으로 이어지지 않는 항목(준비 스텝 id 겹침). */
  | { kind: "plain"; message: string };

/** 게이트 에러(yamlError)가 있으면 모델은 stale — 모델-가용 항목은 내지 않는다
 *  (stale 모델 기준 스텝 선택은 거짓 정보, spec §5.4와 같은 근거). */
export function collectProblems(
  steps: ReadonlyArray<Step> | null,
  yamlError: string | null,
  setupSteps: ReadonlyArray<HttpStep> = [],
): ScenarioProblem[] {
  if (yamlError !== null) {
    return formatGateMessages(yamlError).map((message) => ({ kind: "gate" as const, message }));
  }
  if (!steps) return [];
  const out: ScenarioProblem[] = [];
  // id가 겹치면 어느 스텝을 가리킬지 정할 수 없어 연결 없는 `plain`으로 낸다.
  if (setupSteps.length > 0) {
    const seen = new Set<string>();
    const dup = new Set<string>();
    for (const id of [...setupSteps.map((s) => s.id), ...collectNodeIds(steps)]) {
      if (seen.has(id)) dup.add(id);
      seen.add(id);
    }
    for (const id of dup) {
      out.push({ kind: "plain", message: ko.editor.problemDuplicateStepId(id) });
    }
  }
  const stepProblems = (list: ReadonlyArray<HttpStep>): void => {
    const push = (s: HttpStep, message: string): void => {
      out.push({ kind: "step", stepId: s.id, message });
    };
    for (const s of list) {
      const url = s.request.url.trim();
      if (url === "") {
        push(s, ko.editor.problemEmptyUrl(s.name));
      } else if (startsWithVar(url)) {
        // ${...}/{{...}} 로 시작 = 변수 — 런타임 해석값을 모르므로 flag 안 함 (false-negative-safe, R6).
      } else if (!/^https?:\/\//i.test(url)) {
        // 변수-prefix가 아닌 리터럴인데 http(s):// 스킴이 없음 → 엔진 fail-fast(status 0). /login·//host·example.com/api·api/users 포괄 (R5/R7).
        push(s, ko.editor.problemUrlNeedsScheme(s.name));
      }
      s.extract.forEach((e, index) => {
        for (const [field, text] of extractPaths(e)) {
          const reason = pathReason(field, checkExtractPath(text));
          if (reason === null) continue;
          out.push({
            kind: "step",
            stepId: s.id,
            message: ko.editor.problemExtractPath(s.name, e.var, reason),
            reason,
            extract: { index, field, var: e.var },
          });
        }
      });
    }
  };
  stepProblems(setupSteps);
  stepProblems(flattenHttpSteps(steps));
  return out;
}

/** 이 추출이 읽는 경로들(칸 차례). */
function extractPaths(e: Extract): [PathField, string][] {
  const out: [PathField, string][] = [];
  if (e.from === "body") out.push(["path", e.path]);
  if (e.from !== "status" && e.decode && e.claim) out.push(["claim", e.claim]);
  return out;
}

/** 컨테이너를 포함한 모든 스텝 노드의 id(문서순). */
function collectNodeIds(steps: ReadonlyArray<Step>): string[] {
  const out: string[] = [];
  for (const s of steps) {
    out.push(s.id);
    if (s.type === "loop") out.push(...collectNodeIds(s.do));
    else if (s.type === "parallel")
      for (const b of s.branches) out.push(...collectNodeIds(b.steps));
    else if (s.type === "mix") for (const f of s.flows) out.push(...collectNodeIds(f.steps));
    else if (s.type === "if") {
      out.push(...collectNodeIds(s.then));
      for (const e of s.elif) out.push(...collectNodeIds(e.then));
      out.push(...collectNodeIds(s.else));
    }
  }
  return out;
}

function startsWithVar(url: string): boolean {
  return url.startsWith("${") || url.startsWith("{{");
}

/** Zod의 따옴표·파이프 구분 목록(`'a' | 'b'` / `'x', 'y'`)을 사람이 읽는 콤마 목록으로.
 *  discriminator/enum 허용값·unrecognized 키 이름에 적용 (spec R6). */
export function normalizeList(s: string): string {
  return s.replace(/'/g, "").replace(/ \| /g, ", ");
}

/** parseScenarioDoc은 Zod issues를 "path: message; path: message"로 join한다(yamlDoc.ts) —
 *  세그먼트별로 알려진 문구를 한국어로 매핑, 못 알아보면 원문 유지(spec §5.4 fallback).
 *  알려진 한계: 메시지 자체에 "; "가 들어 있으면(YAML 라이브러리 멀티 에러 등) 둘로
 *  쪼개진다 — 둘 다 매핑 불가 fallback으로 떨어질 뿐 정보 손실은 없다. */
export function formatGateMessages(yamlError: string): string[] {
  const segments = yamlError.split("; ");
  // http만 두는 자리의 `mix`는 request 없음·모르는 키까지 함께 나온다 — 이유 한 줄만 남긴다.
  const notTop = segments.flatMap((seg) => {
    const m = /^(.+)\.type: mix: not_top$/.exec(seg);
    return m ? [m[1]] : [];
  });
  return segments
    .filter(
      (seg) => !notTop.some((p) => seg.startsWith(`${p}: `) || seg.startsWith(`${p}.request: `)),
    )
    .map(formatSegment);
}

function formatSegment(seg: string): string {
  let m = /^(.+): Required$/.exec(seg);
  if (m) return ko.editor.gateRequired(m[1]);
  m = /^(.+): (?:step name|branch name|name) required$/.exec(seg);
  if (m) return ko.editor.gateNameRequired(m[1]);
  m = /^(.+): Invalid literal value, expected (.+)$/.exec(seg);
  if (m) return ko.editor.gateInvalidLiteral(m[1], m[2]);
  m = /^(.+): Expected (.+), received (.+)$/.exec(seg);
  if (m) return ko.editor.gateInvalidType(m[1], m[2], m[3]);
  m = /^(.+): duplicate branch name "(.+)"$/.exec(seg);
  if (m) return ko.editor.gateDuplicateBranch(m[1], m[2]);
  m = /^(.+): Invalid discriminator value\. Expected (.+)$/.exec(seg);
  if (m) return ko.editor.gateInvalidChoice(m[1], normalizeList(m[2]));
  m = /^(.+): Invalid enum value\. Expected (.+), received (.+)$/.exec(seg);
  if (m) return ko.editor.gateInvalidChoiceReceived(m[1], normalizeList(m[2]), normalizeList(m[3]));
  m = /^(.+): Unrecognized key\(s\) in object: (.+)$/.exec(seg);
  if (m) return ko.editor.gateUnknownKeys(m[1], normalizeList(m[2]));
  m = /^(.+): String must contain at least 1 character\(s\)$/.exec(seg);
  if (m) return ko.editor.gateEmptyValue(m[1]);
  m = /^(.+): loop body needs at least one step$/.exec(seg);
  if (m) return ko.editor.gateLoopBodyMin(m[1]);
  m = /^(.+): if branch needs at least one step$/.exec(seg);
  if (m) return ko.editor.gateIfBranchMin(m[1]);
  m = /^(.+): elif branch needs at least one step$/.exec(seg);
  if (m) return ko.editor.gateElifBranchMin(m[1]);
  m = /^(.+): parallel needs at least one branch$/.exec(seg);
  if (m) return ko.editor.gateParallelBranchesMin(m[1]);
  m = /^(.+): branch needs at least one step$/.exec(seg);
  if (m) return ko.editor.gateBranchStepsMin(m[1]);
  m = /^(.+): repeat must be >= 1$/.exec(seg);
  if (m) return ko.editor.gateRepeatMin(m[1]);
  m = /^(.+): repeat required when loop has no while$/.exec(seg);
  if (m) return ko.editor.gateLoopRepeatRequired(m[1]);
  m = /^(.+): keep_think needs while$/.exec(seg);
  if (m) return ko.editor.gateLoopKeepThinkNeedsWhile(m[1]);
  m = /^(.+): claim requires decode$/.exec(seg);
  if (m) return ko.editor.gateExtractClaimNeedsDecode(m[1]);
  m = /^(.+): default must not be empty$/.exec(seg);
  if (m) return ko.editor.gateExtractDefaultEmpty(m[1]);
  m = /^(.+): default must not contain \{\{ or \$\{$/.exec(seg);
  if (m) return ko.editor.gateExtractDefaultVars(m[1]);
  m = /^(.+): default too long \(max 256\)$/.exec(seg);
  if (m) return ko.editor.gateExtractDefaultLong(m[1]);
  m = /^(.+): default must not contain control characters$/.exec(seg);
  if (m) return ko.editor.gateExtractDefaultControl(m[1]);
  m = /^(.+): body check: ([a-z_]+)$/.exec(seg);
  if (m && isBodyCheckIssue(m[2])) return ko.editor.gateBodyCheck(m[1], bodyCheckIssueText(m[2]));
  m = /^(.+): failure fields: (path_len|path_syntax)$/.exec(seg);
  if (m) {
    return ko.editor.gateFailureFields(
      m[1],
      failureFieldPathIssueText(m[2] as FailureFieldPathIssue),
    );
  }
  m = /^(.+): mix: ([a-z_]+)(?: (\d+))?(?: (\d+))?$/.exec(seg);
  if (m) {
    const reason = mixReason(m[2], Number(m[3]), Number(m[4]));
    if (reason !== null) return ko.editor.gateMix(m[1], reason);
  }
  return seg;
}

function mixReason(code: string, a: number, b: number): string | null {
  switch (code) {
    case "flow_count":
      return ko.editor.mixReasonFlowCount;
    case "name_empty":
      return ko.editor.mixReasonNameEmpty(a);
    case "name_long":
      return ko.editor.mixReasonNameLong(a);
    case "name_forbidden":
      return ko.editor.mixReasonNameForbidden(a);
    case "name_dup":
      return ko.editor.mixReasonNameDup(a, b);
    case "no_steps":
      return ko.editor.mixReasonNoSteps(a);
    case "not_top":
      return ko.editor.mixReasonNotTop;
    case "only_one":
      return ko.editor.mixReasonOnlyOne;
    default:
      return null;
  }
}
