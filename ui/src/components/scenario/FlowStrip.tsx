import { useId, useMemo } from "react";
import { ko } from "../../i18n/ko";
import { findMix, flowIndexOf, isTopPlace, MAX_FLOWS, type Step } from "../../scenario/model";
import { partialFlowVars } from "../../scenario/scanVars";
import { useScenarioEditor } from "../../scenario/store";
import { jumpToStep } from "./outlineRow";

const FOCUS =
  "focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-accent-500 disabled:cursor-not-allowed disabled:opacity-45";

/** 흐름 나누기가 있는 시나리오에서 스텝 설정 맨 위에 놓인다 — 일부 흐름에서만 생기는 값을 쓴다는
 *  알림과, 이 스텝을 어느 흐름에서 실행할지 고르는 띠. 둘 다 없으면 아무것도 그리지 않는다. */
export function FlowStrip({ step }: { step: Step }) {
  const model = useScenarioEditor((s) => s.model);
  const locked = useScenarioEditor((s) => s.yamlError !== null);
  const reparentStep = useScenarioEditor((s) => s.reparentStep);
  const addOnlyFlow = useScenarioEditor((s) => s.addOnlyFlow);
  const requestFlowFocus = useScenarioEditor((s) => s.requestFlowFocus);
  const selectId = useId();
  const partial = useMemo(() => (model ? partialFlowVars(model) : []), [model]);

  const mix = model ? findMix(model.steps) : null;
  if (model === null || mix === null) return null;
  const warnings = partial.flatMap((v) => {
    const refs = v.refs.filter((r) => r.stepId === step.id);
    return refs.length === 0 ? [] : [{ ...v, strict: refs.some((r) => r.strict) }];
  });
  const movable = isTopPlace(model.steps, step.id);
  if (!movable && warnings.length === 0) return null;

  const at = flowIndexOf(model.steps, step.id);
  const full = mix.flows.length >= MAX_FLOWS;
  const moveTo = (value: string) => {
    if (value === "top") {
      reparentStep(step.id, { parentId: null, band: "top", index: model.steps.indexOf(mix) + 1 });
      jumpToStep(step.id);
      const after = useScenarioEditor.getState().model;
      // 마지막 흐름이 없어지면 이 띠도 사라진다.
      if (after !== null && findMix(after.steps) === null) requestFlowFocus({ kind: "stepName" });
      return;
    }
    const i = Number(value);
    const index = mix.flows[i].steps.length;
    reparentStep(step.id, { parentId: mix.id, band: `flow_${i}`, index });
    jumpToStep(step.id);
  };

  return (
    <div className="-my-1 flex min-w-0 flex-col gap-3 break-keep text-[13px] [overflow-wrap:anywhere]">
      {warnings.map((w) => (
        <div
          key={w.name}
          role="note"
          className="rounded-md border border-amber-300 bg-amber-50 px-3 py-[9px] text-slate-900"
        >
          <b>{ko.editor.partialVarWarn([w.name])}</b>
          <p className="mt-[3px]">
            {w.strict
              ? ko.editor.partialVarStops(w.flows)
              : ko.editor.partialVarJudgedEmpty(w.flows)}
          </p>
          <p className="mt-[3px]">{ko.editor.partialVarFix(w.flows, w.name)}</p>
        </div>
      ))}
      {movable && (
        <div className="flex flex-wrap items-center gap-x-3.5 gap-y-2 rounded-md border border-accent-200 bg-accent-50 px-2.5 py-2">
          <div className="flex min-w-0 items-center gap-[7px]">
            <label htmlFor={selectId} className="shrink-0">
              {ko.editor.stepPlaceLabel}
            </label>
            <select
              id={selectId}
              disabled={locked}
              value={at === null ? "top" : String(at)}
              title={at === null ? ko.editor.stepPlaceAll : mix.flows[at].name}
              className={`min-w-0 max-w-[220px] rounded-md border border-slate-300 bg-white px-2 py-1 ${FOCUS}`}
              onChange={(e) => moveTo(e.target.value)}
            >
              <option value="top">{ko.editor.stepPlaceAll}</option>
              {mix.flows.map((f, i) => (
                <option key={f.name} value={i}>
                  {f.name}
                </option>
              ))}
            </select>
          </div>
          {step.type === "http" && step.request.url.trim() !== "" && (
            <>
              <button
                type="button"
                disabled={locked || full}
                className={`rounded-md border border-accent-300 bg-white px-2.5 py-1 text-accent-800 ${FOCUS}`}
                onClick={() => {
                  const id = addOnlyFlow(step.id);
                  if (id !== null) jumpToStep(id);
                }}
              >
                {ko.editor.onlyFlowAdd}
              </button>
              {full && <p className="text-xs text-slate-500">{ko.editor.flowLimit}</p>}
            </>
          )}
        </div>
      )}
    </div>
  );
}
