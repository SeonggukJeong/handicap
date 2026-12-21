import { ko } from "../i18n/ko";
import { allSteps, findStepById } from "./model";
import { setupFailureFieldStepIds } from "./failureFields";
import { useScenarioEditor, type ScenarioEditorState } from "./store";

/** 안내에 넣는 스텝 이름의 최대 글자 수 — 넘으면 줄이고 「…」. */
const NAME_MAX = 20;

// 코드 포인트로 자른다 — UTF-16 단위로 자르면 이모지 같은 서로게이트 쌍이 반쪽만 남는다.
const shorten = (name: string) => {
  const chars = Array.from(name);
  return chars.length > NAME_MAX ? `${chars.slice(0, NAME_MAX).join("").trimEnd()}…` : name;
};

/**
 * 저장·실행을 막는 이유 글(스텝 이름 포함), 없으면 null. 이름은 그대로 두고 뜻만 넓혔다.
 * 이유는 셋이다 — 본문 검사 초안, 실패 응답 칸 초안, 준비 스텝에 든 실패 응답 칸 — 있는 것만 ` · `로 잇는다.
 * 초안은 스텝을 바꿔도 남으므로 어느 스텝을 고쳐야 하는지 이름을 붙인다.
 * 준비 스텝 칸이 이탈 확인에 들어가도 괜찮다: 서버가 그런 시나리오의 저장을 거절하므로(400)
 * 그 상태는 늘 저장 안 된 편집이다.
 */
export function bodyDraftBlockedText(
  s: Pick<ScenarioEditorState, "model" | "bodyDraftIssueStepIds" | "failureFieldDraftIssueStepIds">,
): string | null {
  const steps = s.model ? allSteps(s.model) : [];
  const namesOf = (ids: ReadonlyArray<string>) =>
    ids.flatMap((id) => {
      const step = findStepById(steps, id);
      return step ? [shorten(step.name)] : [];
    });
  const bodyIds = s.bodyDraftIssueStepIds();
  const fieldIds = s.failureFieldDraftIssueStepIds();
  const setupIds = s.model ? setupFailureFieldStepIds(s.model) : [];
  const reasons = [
    bodyIds.length > 0 ? ko.editor.bodyDraftBlocked(namesOf(bodyIds)) : null,
    fieldIds.length > 0 ? ko.editor.failureFieldsBlocked(namesOf(fieldIds)) : null,
    setupIds.length > 0 ? ko.editor.failureFieldsSetupBlocked(namesOf(setupIds)) : null,
  ].filter((r): r is string => r !== null);
  return reasons.length === 0 ? null : reasons.join(" · ");
}

/** 위 글을 구독한다 — 글자(원시값)를 돌려주므로 셀렉터가 매번 새 객체를 만들지 않는다. */
export function useBodyDraftBlocked(): string | null {
  return useScenarioEditor(bodyDraftBlockedText);
}
