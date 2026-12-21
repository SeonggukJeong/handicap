import { useEffect, useId, useRef, useState } from "react";
import { ko } from "../../i18n/ko";
import {
  draftFromFields,
  failureFieldPathIssueText,
  failureFieldsSummary,
  resolveDraft,
  type FailureFieldsDraft,
} from "../../scenario/failureFields";
import type { HttpStep } from "../../scenario/model";
import { useScenarioEditor } from "../../scenario/store";
import { Input } from "../ui/Input";

const WRAP = "mt-1 flex min-w-0 flex-col gap-2 border-t border-slate-200 pt-2";
const NOTE_AMBER =
  "rounded-md border border-amber-300 bg-amber-50 px-2 py-1.5 text-xs text-amber-800";
const BTN =
  "self-start rounded border border-slate-300 bg-white px-2 py-1 text-xs disabled:opacity-50";
const ROW = "flex min-w-0 items-center gap-1.5";
const NAME = "w-12 shrink-0 text-[11px] text-slate-500";
const FIELD = "min-w-0 bg-white font-mono";

/**
 * 「응답 검증」 구획의 「실패 응답에서 모을 칸」 묶음(body-check B2, 안 B — 접혀 있다 열기).
 * 입력은 store 초안을 그대로 보이는 제어 입력이다. 칸에서 나가도 접지 않는다 —
 * 스텝이 바뀌면 상태가 새로 시작하도록 쓰는 쪽(AssertEditor)이 key={step.id}로 세운다.
 * blur로 접으면 아래 인코딩 단추 클릭이 삼켜진다(extract-default 함정, scenario CLAUDE.md).
 */
export function FailureFieldsEditor({ step, inSetup }: { step: HttpStep; inSetup: boolean }) {
  const draft = useScenarioEditor((s) => s.failureFieldDrafts[step.id]);
  const editFailureFields = useScenarioEditor((s) => s.editFailureFields);
  const clearFailureFields = useScenarioEditor((s) => s.clearFailureFields);
  const yamlError = useScenarioEditor((s) => s.yamlError);
  const locked = yamlError !== null;
  const [opened, setOpened] = useState(false);
  const codeIssueId = useId();
  const messageIssueId = useId();
  const codeRef = useRef<HTMLInputElement>(null);
  const focusCode = useRef(false);
  useEffect(() => {
    if (focusCode.current && opened) {
      focusCode.current = false;
      codeRef.current?.focus();
    }
  });

  const ff = step.failure_fields;

  // ⑤ 준비 스텝: 묶음 대신 경고만. 칸이 없으면 아무것도 그리지 않는다.
  if (inSetup) {
    if (ff === undefined) return null;
    return (
      <div className={WRAP}>
        <p className={NOTE_AMBER}>{ko.editor.failureFieldsSetupWarn}</p>
        <p className="font-mono text-[11px] text-slate-500 [overflow-wrap:anywhere]">
          {failureFieldsSummary(ff)}
        </p>
        <button
          type="button"
          className={BTN}
          disabled={locked}
          onClick={() => clearFailureFields(step.id)}
        >
          {ko.editor.failureFieldsClear}
        </button>
      </div>
    );
  }

  const shown: FailureFieldsDraft = draft ?? draftFromFields(ff);
  const isOpen = ff !== undefined || draft !== undefined || opened;

  // ③ 접힘
  if (!isOpen) {
    return (
      <div className={WRAP}>
        <div className="flex items-center justify-between gap-2">
          <span className="text-xs text-slate-600">{ko.editor.failureFieldsLabel}</span>
          <span className="text-[11px] text-slate-400">{ko.editor.failureFieldsOff}</span>
        </div>
        <button
          type="button"
          className={BTN}
          disabled={locked}
          onClick={() => {
            focusCode.current = true;
            setOpened(true);
          }}
        >
          {ko.editor.failureFieldsOpen}
        </button>
        <p className="text-xs text-slate-500">
          {ko.editor.failureFieldsClosedHintBefore}
          <code>$.code</code>
          {ko.editor.failureFieldsClosedHintAfter}
        </p>
      </div>
    );
  }

  // ③′ 열림 (+ ④ 잘못된 경로, ②′ 코드 빔)
  const verdict = draft !== undefined ? resolveDraft(draft) : null;
  const codeIssue = verdict?.kind === "invalid" ? verdict.code : null;
  const messageIssue = verdict?.kind === "invalid" ? verdict.message : null;
  const edit = (key: keyof FailureFieldsDraft, value: string) => {
    setOpened(true);
    editFailureFields(step.id, { ...shown, [key]: value });
  };

  return (
    <div className={WRAP}>
      <div className="flex items-center justify-between gap-2">
        <span className="text-xs text-slate-600">{ko.editor.failureFieldsLabel}</span>
        <button
          type="button"
          className="rounded px-1 text-[11px] text-slate-500 hover:text-red-600 disabled:opacity-50"
          disabled={locked}
          onClick={() => {
            clearFailureFields(step.id);
            setOpened(false);
          }}
        >
          {ko.editor.failureFieldsRemove}
        </button>
      </div>
      <div className="flex min-w-0 flex-col gap-1.5 rounded-md border border-slate-200 bg-slate-50 p-2 text-xs">
        <label className={ROW}>
          <span className={NAME}>{ko.editor.failureFieldsCodeName}</span>
          <Input
            ref={codeRef}
            size="sm"
            compact
            className={FIELD}
            aria-label={ko.editor.failureFieldsCodeAria}
            aria-invalid={codeIssue !== null ? true : undefined}
            aria-describedby={codeIssue !== null ? codeIssueId : undefined}
            placeholder={ko.editor.failureFieldsCodePlaceholder}
            disabled={locked}
            value={shown.code}
            onChange={(e) => edit("code", e.target.value)}
          />
        </label>
        {codeIssue !== null && (
          <p id={codeIssueId} className="text-xs text-red-700">
            {failureFieldPathIssueText(codeIssue)}
          </p>
        )}
        <label className={ROW}>
          <span className={NAME}>{ko.editor.failureFieldsMessageName}</span>
          <Input
            size="sm"
            compact
            className={FIELD}
            aria-label={ko.editor.failureFieldsMessageAria}
            aria-invalid={messageIssue !== null ? true : undefined}
            aria-describedby={messageIssue !== null ? messageIssueId : undefined}
            placeholder={ko.editor.failureFieldsMessagePlaceholder}
            disabled={locked || shown.code === ""}
            value={shown.message}
            onChange={(e) => edit("message", e.target.value)}
          />
        </label>
        {messageIssue !== null && (
          <p id={messageIssueId} className="text-xs text-red-700">
            {failureFieldPathIssueText(messageIssue)}
          </p>
        )}
      </div>
      {shown.code === "" && shown.message !== "" && (
        <p className={NOTE_AMBER}>{ko.editor.failureFieldsCodeEmpty}</p>
      )}
      <p className="text-xs text-slate-500">{ko.editor.failureFieldsOpenHint}</p>
    </div>
  );
}
