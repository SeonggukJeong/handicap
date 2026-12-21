import { ko } from "../i18n/ko";
import type { Assertion, ResponseCharset, StatusLine } from "./model";
import { bodyLines, statusLines } from "./bodyCheck";

/** 에디터가 다루는 시나리오의 판정 규칙 번호(서버 `STATUS_RULE_CURRENT`와 같은 값). */
export const EDITOR_STATUS_RULE = 2 as const;

export type StatusMode =
  | { kind: "default" }
  | { kind: "codes"; codes: number[] }
  | { kind: "any" }
  | { kind: "multi"; lines: StatusLine[] };

// 아래 함수는 모두 상태 코드 줄만 본다 — 본문 검사 줄은 상태 코드 규칙과 무관하다(body-check R3).

type CodeLine = Extract<StatusLine, { kind: "status" }>;

function codeLines(asserts: ReadonlyArray<Assertion>): CodeLine[] {
  return statusLines(asserts).filter((a): a is CodeLine => a.kind === "status");
}

function dedupe(codes: Iterable<number>): number[] {
  return [...new Set(codes)];
}

/** 검사 줄 구성에서 스텝의 검사 방식을 정하는 단일 소스. */
export function statusMode(asserts: ReadonlyArray<Assertion>): StatusMode {
  const lines = statusLines(asserts);
  if (lines.length === 0) return { kind: "default" };
  if (lines.length === 1) {
    const only = lines[0];
    return only.kind === "status" ? { kind: "codes", codes: dedupe(only.codes) } : { kind: "any" };
  }
  return { kind: "multi", lines };
}

/** 엔진 `status_unchecked`와 같다: 상태 코드 줄이 1개 이상이고 모두 `status_any`일 때만 참. */
export function statusUnchecked(asserts: ReadonlyArray<Assertion>): boolean {
  const lines = statusLines(asserts);
  return lines.length > 0 && lines.every((a) => a.kind === "status_any");
}

/** 여러 줄을 한 줄로 합친다: 코드 줄의 코드를 처음 나온 순서로, 겹침 없이. `any` 줄은 뺀다. */
export function mergeStatusLines(asserts: ReadonlyArray<Assertion>): StatusLine[] {
  const lines = codeLines(asserts);
  if (lines.length > 0) return [{ kind: "status", codes: dedupe(lines.flatMap((l) => l.codes)) }];
  return statusLines(asserts).length > 0 ? [{ kind: "status_any" }] : [];
}

/** 지금 통과하는 코드. 코드 줄이 없으면 "any", 모든 코드 줄에 함께 든 코드가 없으면 빈 배열(항상 실패). */
export function passingCodes(asserts: ReadonlyArray<Assertion>): number[] | "any" {
  const lines = codeLines(asserts);
  if (lines.length === 0) return "any";
  const [first, ...rest] = lines;
  return dedupe(first.codes).filter((c) => rest.every((l) => l.codes.includes(c)));
}

/** 「응답 검증」 구획 머리 덧글. 기본(검사 없음)은 덧글이 없다. 본문 검사 줄이 있으면 개수를 덧붙인다
 *  (상태 쪽이 기본이면 개수만, muted). */
export function assertHeadHint(
  asserts: ReadonlyArray<Assertion>,
  charset?: ResponseCharset,
  failureFields?: "collect" | "setup",
): { text: string; tone: "muted" | "warn" } | null {
  let hint = assertHeadHintBase(asserts);
  if (failureFields !== undefined) {
    const piece =
      failureFields === "setup"
        ? ko.editor.assertHeadFailureFieldsSetup
        : ko.editor.assertHeadFailureFields;
    const tone = failureFields === "setup" ? "warn" : (hint?.tone ?? "muted");
    hint =
      hint === null
        ? { text: piece, tone }
        : {
            text: ko.editor.assertHeadWithCharset(hint.text, piece),
            tone: failureFields === "setup" ? "warn" : hint.tone,
          };
  }
  if (charset === undefined) return hint;
  const name = ko.editor.charsetNames[charset];
  if (hint === null) return { text: name, tone: "muted" };
  return { text: ko.editor.assertHeadWithCharset(hint.text, name), tone: hint.tone };
}

function assertHeadHintBase(
  asserts: ReadonlyArray<Assertion>,
): { text: string; tone: "muted" | "warn" } | null {
  const status = statusHeadHint(asserts);
  const n = bodyLines(asserts).length;
  if (n === 0) return status;
  if (status === null) return { text: ko.editor.assertHeadBody(n), tone: "muted" };
  return { text: ko.editor.assertHeadWithBody(status.text, n), tone: status.tone };
}

function statusHeadHint(
  asserts: ReadonlyArray<Assertion>,
): { text: string; tone: "muted" | "warn" } | null {
  const m = statusMode(asserts);
  switch (m.kind) {
    case "default":
      return null;
    case "codes":
      return { text: ko.editor.assertHeadCodes(m.codes), tone: "muted" };
    case "any":
      return { text: ko.editor.assertHeadAny, tone: "warn" };
    case "multi":
      return { text: ko.editor.assertHeadMulti, tone: "warn" };
  }
}
