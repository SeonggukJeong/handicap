import type { ReactNode } from "react";
import { ko } from "../../i18n/ko";
import { findMix, findStepById, type MixStep } from "../../scenario/model";
import { useScenarioEditor } from "../../scenario/store";
import { Modal } from "../Modal";
import { loneFlowIndex, runDelete, type DeleteTarget } from "./flowDelete";

const BUTTON =
  "rounded-md border px-[13px] py-[7px] focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-accent-500 ";
const TONE = {
  plain: "border-slate-300 bg-white hover:bg-slate-50",
  keep: "border-accent-500 bg-white text-accent-800 hover:bg-accent-50",
  danger: "border-red-600 bg-red-600 text-white hover:bg-red-700",
};

type View = {
  title: string;
  body: ReactNode;
  actions: { label: string; tone: "keep" | "danger"; keepSteps?: boolean }[];
};

function viewOf(target: DeleteTarget, mix: MixStep): View | null {
  switch (target.kind) {
    case "flow": {
      const flow = mix.flows[target.index];
      if (flow === undefined) return null;
      return {
        title: ko.editor.flowDeleteTitle,
        body: (
          <>
            <p>{ko.editor.flowDeleteBody(flow.name, mix.flows.length === 1)}</p>
            {/* 항목이 단추가 아니라서, 목록이 초점을 받아야 키보드로 끝까지 볼 수 있다. */}
            <ul
              tabIndex={0}
              aria-label={ko.editor.flowDeleteStepsAria}
              className="mb-1 max-h-64 list-disc overflow-auto pl-[18px]"
            >
              {flow.steps.map((s) => (
                <li key={s.id}>
                  <span title={s.name} className="block truncate">
                    {s.name}
                  </span>
                </li>
              ))}
            </ul>
            <p className="text-[13px] text-slate-600">{ko.editor.flowDeleteHint}</p>
          </>
        ),
        actions: [{ label: ko.editor.flowDeleteTitle, tone: "danger" }],
      };
    }
    case "step": {
      const at = loneFlowIndex([mix], target.stepId);
      const step = findStepById([mix], target.stepId);
      if (at === null || step === null) return null;
      return {
        title: ko.editor.loneStepDeleteTitle,
        body: <p>{ko.editor.loneStepDeleteBody(step.name, mix.flows[at].name)}</p>,
        actions: [{ label: ko.editor.loneStepDeleteTitle, tone: "danger" }],
      };
    }
    case "mix":
      return {
        title: ko.editor.mixDeleteTitle,
        body: (
          <>
            <p>
              {ko.editor.mixDeleteBody(
                mix.flows.length,
                mix.flows.reduce((n, f) => n + f.steps.length, 0),
              )}
            </p>
            <p className="text-[13px] text-slate-600">{ko.editor.mixDeleteHint}</p>
          </>
        ),
        actions: [
          { label: ko.editor.mixDeleteKeepSteps, tone: "keep", keepSteps: true },
          { label: ko.editor.mixDeleteAll, tone: "danger" },
        ],
      };
  }
}

/** 흐름이 없어지는 지우기를 확인하는 창. `target`이 null이면 닫혀 있다. */
export function FlowDeleteDialog({
  target,
  onClose,
}: {
  target: DeleteTarget | null;
  onClose: () => void;
}) {
  const mix = useScenarioEditor((s) => (s.model ? findMix(s.model.steps) : null));
  const view = target !== null && mix !== null ? viewOf(target, mix) : null;
  return (
    <Modal open={view !== null} onClose={onClose} title={view?.title ?? ""} size="sm">
      <div className="flex flex-col gap-2 break-keep text-sm [overflow-wrap:anywhere]">
        {view?.body}
      </div>
      <div className="mt-3.5 flex flex-wrap justify-end gap-2 text-sm">
        <button type="button" className={BUTTON + TONE.plain} onClick={onClose}>
          {ko.common.cancel}
        </button>
        {view?.actions.map((a) => (
          <button
            key={a.label}
            type="button"
            className={BUTTON + TONE[a.tone]}
            onClick={() => {
              onClose();
              if (target !== null) runDelete(target, a.keepSteps);
            }}
          >
            {a.label}
          </button>
        ))}
      </div>
    </Modal>
  );
}
