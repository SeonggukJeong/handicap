import { useEffect, useId, useState } from "react";
import { ko } from "../../i18n/ko";
import { flowNameIssue, type FlowNameIssue } from "../../scenario/flows";
import { findMix, MAX_FLOWS, type MixStep } from "../../scenario/model";
import { useScenarioEditor } from "../../scenario/store";
import type { DeleteTarget } from "./flowDelete";
import { SmallButton, StepNameField } from "./inspectorParts";

const FOCUS =
  "focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-accent-500 disabled:cursor-not-allowed disabled:opacity-45";
const ROW_BUTTON = `shrink-0 rounded border bg-white px-[9px] py-[3px] text-xs ${FOCUS} `;

function issueText(issue: FlowNameIssue): string {
  switch (issue.kind) {
    case "empty":
      return ko.editor.flowNameEmpty;
    case "dup":
      return ko.editor.flowNameDup(issue.other + 1);
    case "long":
      return ko.editor.flowNameLong;
    case "forbidden":
      return ko.editor.flowNameForbidden;
  }
}

export function MixInspector({
  step,
  onDelete,
}: {
  step: MixStep;
  onDelete: (target: DeleteTarget) => void;
}) {
  const locked = useScenarioEditor((s) => s.yamlError !== null);
  const addFlow = useScenarioEditor((s) => s.addFlow);
  const requestFlowFocus = useScenarioEditor((s) => s.requestFlowFocus);
  const full = step.flows.length >= MAX_FLOWS;
  return (
    <aside
      aria-label={ko.editor.inspectorAria}
      className="flex min-w-0 flex-col gap-3 break-keep text-sm [overflow-wrap:anywhere]"
    >
      <header className="flex items-center justify-between gap-2">
        <h3 className="font-semibold text-slate-700">{ko.editor.containerMix}</h3>
        <SmallButton
          onClick={() => onDelete({ kind: "mix" })}
          label={ko.common.delete}
          title={ko.editor.mixDelete}
          disabled={locked}
          danger
        />
      </header>
      <StepNameField stepId={step.id} name={step.name} disabled={locked} />
      <p className="text-[13px] text-slate-600">{ko.editor.mixIntro}</p>
      <div>
        <div className="mb-1 text-xs font-semibold text-slate-600">
          {ko.editor.flowCount(step.flows.length)}
        </div>
        {step.flows.map((_, i) => (
          // 번호로 묶는다 — 이름으로 묶으면 이름을 고친 뒤 누른 단추가 새로 그려져 클릭이 사라진다.
          <FlowRow key={i} flows={step.flows} index={i} locked={locked} onDelete={onDelete} />
        ))}
        <button
          type="button"
          data-flow-add=""
          disabled={locked || full}
          className={`rounded-md border border-dashed border-accent-300 bg-white px-[9px] py-[3px] text-xs text-accent-800 ${FOCUS}`}
          onClick={() => {
            const index = addFlow();
            if (index !== null) requestFlowFocus({ kind: "name", index });
          }}
        >
          {ko.editor.flowAdd}
        </button>
        {full && <p className="mt-1.5 text-xs text-slate-500">{ko.editor.flowLimit}</p>}
      </div>
    </aside>
  );
}

function FlowRow({
  flows,
  index,
  locked,
  onDelete,
}: {
  flows: MixStep["flows"];
  index: number;
  locked: boolean;
  onDelete: (target: DeleteTarget) => void;
}) {
  const renameFlow = useScenarioEditor((s) => s.renameFlow);
  const moveFlow = useScenarioEditor((s) => s.moveFlow);
  const errorId = useId();
  const { name, steps } = flows[index];
  const [draft, setDraft] = useState(name);
  useEffect(() => setDraft(name), [name]);

  const others = flows.flatMap((f, i) => (i === index ? [] : [{ index: i, name: f.name }]));
  const issue = flowNameIssue(others, draft.trim());
  const commit = () => {
    if (issue !== null) return;
    renameFlow(index, draft.trim());
    // 문서가 이름을 받지 않았으면 지금 이름으로 돌아온다.
    const { model } = useScenarioEditor.getState();
    setDraft((model && findMix(model.steps)?.flows[index]?.name) ?? name);
  };
  const order = steps.map((s) => s.name).join(" → ");

  return (
    <div className="mb-1.5 rounded-md border border-slate-200 px-[9px] py-[7px]">
      <div className="flex items-center gap-1.5">
        <span className="w-5 shrink-0 text-right text-xs text-slate-500">{index + 1}</span>
        <input
          data-flow-name={index}
          aria-label={ko.editor.flowNameAria(index + 1)}
          aria-invalid={issue !== null}
          aria-describedby={issue !== null ? errorId : undefined}
          disabled={locked}
          value={draft}
          className={`min-w-0 flex-1 rounded-md border border-slate-300 bg-white px-[9px] py-1.5 text-slate-900 ${FOCUS}`}
          onChange={(e) => setDraft(e.target.value)}
          onBlur={commit}
        />
        <button
          type="button"
          aria-label={ko.editor.flowMoveUpAria(name)}
          disabled={locked || index === 0}
          className={`${ROW_BUTTON} border-slate-300`}
          onClick={() => moveFlow(index, index - 1)}
        >
          ↑
        </button>
        <button
          type="button"
          aria-label={ko.editor.flowMoveDownAria(name)}
          disabled={locked || index === flows.length - 1}
          className={`${ROW_BUTTON} border-slate-300`}
          onClick={() => moveFlow(index, index + 1)}
        >
          ↓
        </button>
        <button
          type="button"
          aria-label={ko.editor.flowDeleteAria(name)}
          disabled={locked}
          className={`${ROW_BUTTON} border-red-200 text-red-700`}
          onClick={() => onDelete({ kind: "flow", index })}
        >
          {ko.editor.flowDelete}
        </button>
      </div>
      <p title={order} className="ml-[27px] mt-1 truncate text-xs text-slate-500">
        {order}
      </p>
      {issue !== null && (
        <p id={errorId} role="alert" className="ml-[27px] mt-1 text-xs text-red-700">
          {ko.editor.flowNameKept(issueText(issue), name)}
        </p>
      )}
    </div>
  );
}
