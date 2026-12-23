import { useEffect, useId, useRef, useState } from "react";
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
  const drafts = useNameDrafts(step.flows, locked);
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
          <FlowRow
            key={i}
            flows={step.flows}
            index={i}
            locked={locked}
            drafts={drafts}
            onDelete={onDelete}
          />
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

type Flows = MixStep["flows"];

/** 적었지만 아직 저장하지 않은 이름. `flow` = 그 흐름 첫 스텝의 id, `name` = 적을 때 저장돼 있던 이름 —
 *  흐름의 자리가 바뀌어도 따라가고, 이름이 바뀌면(저장·YAML 창) 짝을 잃어 버려진다. */
type Draft = { flow: string; name: string; text: string };

const draftIndex = (flows: Flows, d: Draft) =>
  flows.findIndex((f) => f.name === d.name && f.steps[0].id === d.flow);

function nameIssue(flows: Flows, index: number, text: string): FlowNameIssue | null {
  const others = flows.flatMap((f, i) => (i === index ? [] : [{ index: i, name: f.name }]));
  return flowNameIssue(others, text.trim());
}

/** 이름 칸들의 초안. 칸을 떠날 때, 그리고 흐름이 다른 길로 바뀔 때마다 남은 초안을 함께 견줘 이제
 *  맞는 것을 저장한다. 저장할 수 없는 초안은 칸에 남고 그 줄에 오류가 보인다. */
function useNameDrafts(flows: Flows, locked: boolean) {
  const renameFlows = useScenarioEditor((s) => s.renameFlows);
  const [drafts, setDrafts] = useState<ReadonlyArray<Draft>>([]);

  /** `typing` = 지금 적고 있는 칸의 번호 — 그 초안은 건드리지 않는다. */
  const settle = (typing: number | null) => {
    if (locked || drafts.length === 0) return;
    renameFlows(
      drafts.flatMap((d) => {
        const index = draftIndex(flows, d);
        return index === -1 || index === typing ? [] : [{ index, name: d.text.trim() }];
      }),
    );
    const { model } = useScenarioEditor.getState();
    const after = (model && findMix(model.steps)?.flows) ?? [];
    // 오류가 없는데도 저장되지 않았으면 문서가 받지 않은 이름이다 — 지금 이름으로 돌아온다.
    setDrafts((ds) =>
      ds.filter((d) => {
        const index = draftIndex(after, d);
        return index !== -1 && (index === typing || nameIssue(after, index, d.text) !== null);
      }),
    );
  };

  const settleRef = useRef(settle);
  useEffect(() => {
    settleRef.current = settle;
  });
  useEffect(() => {
    const typing = document.activeElement?.getAttribute("data-flow-name") ?? null;
    settleRef.current(typing === null ? null : Number(typing));
  }, [flows, locked]);

  return {
    textOf: (index: number) => drafts.find((d) => draftIndex(flows, d) === index)?.text,
    /** 저장된 이름 그대로면 초안이 아니다. */
    write: (index: number, text: string) => {
      const { name, steps } = flows[index];
      const flow = steps[0].id;
      setDrafts((ds) => [
        ...ds.filter((d) => d.flow !== flow),
        ...(text === name ? [] : [{ flow, name, text }]),
      ]);
    },
    drop: (indexes: ReadonlyArray<number>) =>
      setDrafts((ds) => ds.filter((d) => !indexes.includes(draftIndex(flows, d)))),
    leave: () => settle(null),
  };
}

function FlowRow({
  flows,
  index,
  locked,
  drafts,
  onDelete,
}: {
  flows: Flows;
  index: number;
  locked: boolean;
  drafts: ReturnType<typeof useNameDrafts>;
  onDelete: (target: DeleteTarget) => void;
}) {
  const moveFlow = useScenarioEditor((s) => s.moveFlow);
  const errorId = useId();
  const { name, steps } = flows[index];
  const draft = drafts.textOf(index);
  const issue = draft === undefined ? null : nameIssue(flows, index, draft);
  const move = (to: number) => {
    drafts.drop([index, to]);
    moveFlow(index, to);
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
          value={draft ?? name}
          className={`min-w-0 flex-1 rounded-md border border-slate-300 bg-white px-[9px] py-1.5 text-slate-900 ${FOCUS}`}
          onChange={(e) => drafts.write(index, e.target.value)}
          onBlur={drafts.leave}
        />
        <button
          type="button"
          aria-label={ko.editor.flowMoveUpAria(name)}
          disabled={locked || index === 0}
          className={`${ROW_BUTTON} border-slate-300`}
          onClick={() => move(index - 1)}
        >
          ↑
        </button>
        <button
          type="button"
          aria-label={ko.editor.flowMoveDownAria(name)}
          disabled={locked || index === flows.length - 1}
          className={`${ROW_BUTTON} border-slate-300`}
          onClick={() => move(index + 1)}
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
