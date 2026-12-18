import { ko } from "../i18n/ko";
import { allSteps, findStepById } from "./model";
import { useScenarioEditor, type ScenarioEditorState } from "./store";

/** 안내에 넣는 스텝 이름의 최대 글자 수 — 넘으면 줄이고 「…」. */
const NAME_MAX = 20;

// 코드 포인트로 자른다 — UTF-16 단위로 자르면 이모지 같은 서로게이트 쌍이 반쪽만 남는다.
const shorten = (name: string) => {
  const chars = Array.from(name);
  return chars.length > NAME_MAX ? `${chars.slice(0, NAME_MAX).join("").trimEnd()}…` : name;
};

/**
 * 고칠 곳이 있는 본문 검사 초안이 있으면 저장·실행을 막는 이유 글(스텝 이름 포함), 없으면 null.
 * 초안은 스텝을 바꿔도 남으므로 어느 스텝을 고쳐야 하는지 이름을 붙인다.
 */
export function bodyDraftBlockedText(
  s: Pick<ScenarioEditorState, "model" | "bodyDraftIssueStepIds">,
): string | null {
  const ids = s.bodyDraftIssueStepIds();
  if (ids.length === 0) return null;
  const steps = s.model ? allSteps(s.model) : [];
  const names = ids.flatMap((id) => {
    const step = findStepById(steps, id);
    return step ? [shorten(step.name)] : [];
  });
  return ko.editor.bodyDraftBlocked(names);
}

/** 위 글을 구독한다 — 글자(원시값)를 돌려주므로 셀렉터가 매번 새 객체를 만들지 않는다. */
export function useBodyDraftBlocked(): string | null {
  return useScenarioEditor(bodyDraftBlockedText);
}
