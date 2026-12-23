import { findMix, type Step } from "../../scenario/model";
import { useScenarioEditor } from "../../scenario/store";

/** Inspector의 삭제 단추가 지우려는 것. */
export type DeleteTarget =
  | { kind: "step"; stepId: string }
  | { kind: "flow"; index: number }
  | { kind: "mix" };

/** 이 스텝을 지우면 함께 없어지는 흐름의 번호 — 흐름 바로 아래에 하나뿐인 스텝일 때만. */
export function loneFlowIndex(steps: ReadonlyArray<Step>, stepId: string): number | null {
  const at =
    findMix(steps)?.flows.findIndex((f) => f.steps.length === 1 && f.steps[0].id === stepId) ?? -1;
  return at < 0 ? null : at;
}

/** 지우기 전에 물어야 하는가. 손대지 않은 요청만 없어지면 묻지 않는다. */
export function needsConfirm(target: DeleteTarget): boolean {
  const { model, isUntouched, yamlError } = useScenarioEditor.getState();
  const mix = model && yamlError === null ? findMix(model.steps) : null;
  if (model === null || mix === null) return false;
  switch (target.kind) {
    case "mix":
      return true;
    case "flow":
      return (
        mix.flows.length === 1 ||
        (mix.flows[target.index]?.steps.some((s) => !isUntouched(s.id)) ?? false)
      );
    case "step":
      return loneFlowIndex(model.steps, target.stepId) !== null && !isUntouched(target.stepId);
  }
}

/** 지운다. 흐름이 함께 없어졌으면 누른 단추도 사라지므로 초점을 남은 추가 단추로 보낸다. */
export function runDelete(target: DeleteTarget, keepSteps = false): void {
  const before = useScenarioEditor.getState();
  const mix = before.model ? findMix(before.model.steps) : null;
  const removesFlow =
    target.kind !== "step" ||
    (before.model !== null && loneFlowIndex(before.model.steps, target.stepId) !== null);

  if (target.kind === "step") before.removeStep(target.stepId);
  else if (target.kind === "flow") before.removeFlow(target.index);
  else if (keepSteps) before.dissolveMix();
  else if (mix !== null) before.removeStep(mix.id);

  if (removesFlow && useScenarioEditor.getState().model !== before.model)
    before.requestFlowFocus({ kind: "afterDelete" });
}
