import { flushSync } from "react-dom";
import { useScenarioEditor } from "../../scenario/store";

/** 이 스텝의 아웃라인 줄. 화면에 없으면 null. */
export function outlineRow(stepId: string): HTMLElement | null {
  return document.querySelector<HTMLElement>(`[data-step-id="${stepId}"]`);
}

/** 스텝을 고르고 그 아웃라인 줄이 보이게 스크롤한다. 초점은 옮기지 않는다. */
export function jumpToStep(stepId: string): void {
  // 접힌 흐름은 고를 때 펴진다 — 편 행이 화면에 있어야 찾을 수 있다.
  flushSync(() => useScenarioEditor.getState().select(stepId));
  // jsdom은 scrollIntoView 미구현 — 옵셔널 호출. block:nearest = 중첩 스크롤에서 페이지 이동 최소화.
  outlineRow(stepId)?.scrollIntoView?.({ block: "nearest" });
}
