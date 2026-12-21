import { ko } from "../i18n/ko";
import { BODY_CHECK_LIMITS, cpLen } from "./bodyCheck";
import { jsonPathIsSimple } from "./jsonPathSimple";
import type { FailureFields, Scenario } from "./model";

// 실패 응답 칸(body-check B2)의 규칙 — 경로 검사·초안 판정. 엔진 R1과 같은 허용 문법.
// model.ts가 이 파일을 값으로 가져오므로 여기서는 model의 값을 가져오지 않는다(순환 방지).

export type FailureFieldPathIssue = "path_len" | "path_syntax";

/** 코드포인트 1–500자 → 허용 문법. 앞뒤 공백은 다듬지 않는다(본문 검사와 같음). */
export function failureFieldPathIssue(path: string): FailureFieldPathIssue | null {
  const n = cpLen(path);
  if (n < 1 || n > BODY_CHECK_LIMITS.path_max) return "path_len";
  if (!jsonPathIsSimple(path)) return "path_syntax";
  return null;
}

export function failureFieldPathIssueText(issue: FailureFieldPathIssue): string {
  return issue === "path_len"
    ? ko.editor.bodyCheckIssue.pathLen(BODY_CHECK_LIMITS.path_max)
    : ko.editor.bodyCheckIssue.fixed.path_syntax;
}

export interface FailureFieldsDraft {
  code: string;
  message: string;
}

export function draftFromFields(ff: FailureFields | undefined): FailureFieldsDraft {
  return { code: ff?.code ?? "", message: ff?.message ?? "" };
}

export type DraftCommit =
  | { kind: "write"; fields: FailureFields }
  | { kind: "clear" }
  | { kind: "code_empty" }
  | { kind: "invalid"; code: FailureFieldPathIssue | null; message: FailureFieldPathIssue | null };

/** 초안 → 할 일. 코드가 비면 메시지가 잘못돼도 `code_empty`(메시지는 쓰이지 않는 초안이라 막지 않는다). */
export function resolveDraft(d: FailureFieldsDraft): DraftCommit {
  if (d.code === "") return d.message === "" ? { kind: "clear" } : { kind: "code_empty" };
  const code = failureFieldPathIssue(d.code);
  const message = d.message === "" ? null : failureFieldPathIssue(d.message);
  if (code !== null || message !== null) return { kind: "invalid", code, message };
  return {
    kind: "write",
    fields: d.message === "" ? { code: d.code } : { code: d.code, message: d.message },
  };
}

/** 준비 스텝 중 칸이 있는 것의 id, 순서대로. */
export function setupFailureFieldStepIds(model: Scenario): string[] {
  return (model.setup?.steps ?? []).filter((s) => s.failure_fields !== undefined).map((s) => s.id);
}

export function failureFieldsSummary(ff: FailureFields): string {
  return ff.message === undefined
    ? ko.editor.failureFieldsSummaryCode(ff.code)
    : ko.editor.failureFieldsSummaryBoth(ff.code, ff.message);
}
