import { useEffect, useRef, useState, type ReactNode } from "react";
import { useDroppable } from "@dnd-kit/core";
import { ko } from "../../i18n/ko";
import { bandKey, dropId } from "../../scenario/dropRules";
import { flattenHttpSteps, MAX_FLOWS, type MixStep } from "../../scenario/model";
import { useScenarioEditor, type FlowStepKind } from "../../scenario/store";
import type { DragCtx } from "./FlowOutline";

const DASHED_BUTTON =
  "rounded-md border border-dashed border-accent-300 bg-white px-[9px] py-[3px] text-xs text-accent-800 disabled:cursor-not-allowed disabled:opacity-45";

const OTHER_KINDS: ReadonlyArray<{ kind: FlowStepKind; label: string }> = [
  { kind: "loop", label: ko.editor.addLoop },
  { kind: "if", label: ko.editor.addIf },
  { kind: "parallel", label: ko.editor.addParallel },
];

export function WarnIcon({ label }: { label: string }) {
  return (
    <span role="img" aria-label={label} title={label} className="shrink-0 text-amber-500">
      ⚠
    </span>
  );
}

/** 아웃라인의 흐름 나누기 카드. 흐름 안의 줄은 `renderFlowSteps(흐름 번호)`가 그린다. */
export function MixCard({
  step,
  header,
  renderFlowSteps,
  drag,
  warnFlows,
  onOpenFlowName,
}: {
  step: MixStep;
  header: ReactNode;
  renderFlowSteps: (index: number) => ReactNode;
  drag: DragCtx;
  /** 확인할 스텝이 든 흐름의 번호. */
  warnFlows: ReadonlySet<number>;
  onOpenFlowName: (index: number) => void;
}) {
  const selected = useScenarioEditor((s) => s.selectedStepId === step.id);
  const editLocked = useScenarioEditor((s) => s.yamlError !== null);
  const foldedFlows = useScenarioEditor((s) => s.foldedFlows);
  const setFoldedFlows = useScenarioEditor((s) => s.setFoldedFlows);
  const addFlow = useScenarioEditor((s) => s.addFlow);
  const names = step.flows.map((f) => f.name);
  const allFolded = names.every((n) => foldedFlows.includes(n));
  const full = step.flows.length >= MAX_FLOWS;

  return (
    <div
      data-mix-card=""
      className={`min-w-0 rounded-lg border-2 border-accent-500 bg-white p-[7px] text-sm ${
        selected ? "ring-2 ring-accent-200" : ""
      }`}
    >
      {header}
      <div className="ml-0.5 mt-[3px] flex justify-between gap-2 text-xs text-slate-600">
        <span>{ko.editor.mixOncePerIteration}</span>
        {step.flows.length > 1 && (
          <button
            type="button"
            className="whitespace-nowrap text-accent-700"
            onClick={() => setFoldedFlows(allFolded ? [] : names)}
          >
            {allFolded ? ko.editor.flowUnfoldAll : ko.editor.flowFoldAll}
          </button>
        )}
      </div>
      {step.flows.map((f, i) => {
        const folded = foldedFlows.includes(f.name);
        return (
          <Flow
            // 이름으로 묶으면 이름을 고친 뒤 이름 단추가 새로 그려져, 상세 창이 초점을 돌려줄 곳이 없다.
            key={i}
            mix={step}
            index={i}
            folded={folded}
            onToggleFold={() =>
              setFoldedFlows(
                folded ? foldedFlows.filter((n) => n !== f.name) : [...foldedFlows, f.name],
              )
            }
            warn={warnFlows.has(i)}
            drag={drag}
            editLocked={editLocked}
            onOpenName={() => onOpenFlowName(i)}
          >
            {folded ? null : renderFlowSteps(i)}
          </Flow>
        );
      })}
      <div className="mt-2.5 flex">
        <button
          type="button"
          disabled={editLocked || full}
          className={DASHED_BUTTON}
          onClick={() => {
            const index = addFlow();
            if (index !== null) onOpenFlowName(index);
          }}
        >
          {ko.editor.flowAdd}
        </button>
      </div>
      {full && <p className="mt-1.5 text-xs text-slate-500">{ko.editor.flowLimit}</p>}
    </div>
  );
}

function Flow({
  mix,
  index,
  folded,
  onToggleFold,
  warn,
  drag,
  editLocked,
  onOpenName,
  children,
}: {
  mix: MixStep;
  index: number;
  folded: boolean;
  onToggleFold: () => void;
  warn: boolean;
  drag: DragCtx;
  editLocked: boolean;
  onOpenName: () => void;
  children: ReactNode;
}) {
  const flow = mix.flows[index];
  const band = { parentId: mix.id, band: `flow_${index}` };
  const key = bandKey(band);
  // 접힌 흐름은 놓을 줄이 없어, 끄는 동안 머리가 놓을 자리가 된다.
  const { setNodeRef } = useDroppable({
    id: dropId(band),
    disabled: !folded || drag.activeId === null,
  });
  const isOver = drag.overBandKey === key && drag.activeBandKey !== key;
  const draggingLoneStep = flow.steps.length === 1 && flow.steps[0].id === drag.activeId;

  return (
    <div
      ref={setNodeRef}
      role="group"
      aria-label={flow.name}
      data-flow={index}
      className={`ml-0.5 mt-[9px] border-l-2 pl-2 ${
        isOver ? "border-l-accent-500 bg-accent-50" : "border-l-accent-200"
      }`}
    >
      <div className="mb-1 flex min-w-0 items-center gap-[5px] text-xs font-semibold text-accent-800">
        <button
          type="button"
          aria-expanded={!folded}
          aria-label={
            folded ? ko.editor.flowUnfoldAria(flow.name) : ko.editor.flowFoldAria(flow.name)
          }
          className="-ml-1 h-[22px] w-5 shrink-0 text-accent-600"
          onClick={onToggleFold}
        >
          {folded ? "▸" : "▾"}
        </button>
        <button
          type="button"
          disabled={editLocked}
          title={flow.name}
          className="min-w-0 flex-1 truncate py-0.5 text-left font-semibold enabled:hover:underline disabled:cursor-not-allowed"
          onClick={onOpenName}
        >
          {flow.name}
        </button>
        {folded && warn && <WarnIcon label={ko.editor.flowHasWarning} />}
        <span className="shrink-0 font-normal text-slate-500">
          {ko.editor.flowRequests(flattenHttpSteps(flow.steps).length)}
        </span>
      </div>
      {!folded && (
        <>
          <div className="flex flex-col gap-1">{children}</div>
          <div className="relative mt-[5px]">
            <div className={draggingLoneStep ? "invisible" : ""}>
              <FlowAdds index={index} name={flow.name} disabled={editLocked} />
            </div>
            {/* 끄는 스텝의 빈자리 쪽(위)으로만 자라 줄 높이를 바꾸지 않는다. */}
            {draggingLoneStep && (
              <p className="absolute inset-x-0 bottom-0 break-keep rounded border border-amber-300 bg-amber-50 px-[7px] py-[3px] text-xs text-amber-800">
                {ko.editor.flowLoneStepDragHint}
              </p>
            )}
          </div>
        </>
      )}
    </div>
  );
}

/** 흐름 끝에 스텝을 넣는 단추 줄 — HTTP와, 「▾」로 여는 나머지 셋. */
function FlowAdds({ index, name, disabled }: { index: number; name: string; disabled: boolean }) {
  const addStepInFlow = useScenarioEditor((s) => s.addStepInFlow);
  const select = useScenarioEditor((s) => s.select);
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);
  const toggleRef = useRef<HTMLButtonElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    menuRef.current?.scrollIntoView?.({ block: "nearest" });
    const onPointerDown = (e: Event) => {
      if (!rootRef.current?.contains(e.target as Node)) setOpen(false);
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      setOpen(false);
      toggleRef.current?.focus();
    };
    document.addEventListener("pointerdown", onPointerDown);
    document.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown);
      document.removeEventListener("keydown", onKeyDown);
    };
  }, [open]);

  const add = (kind: FlowStepKind) => {
    setOpen(false);
    const id = addStepInFlow(index, kind);
    if (id !== null) select(id);
  };

  return (
    <div ref={rootRef} className="relative flex gap-1">
      <button
        type="button"
        disabled={disabled}
        className={DASHED_BUTTON}
        onClick={() => add("http")}
      >
        {ko.editor.addHttpStep}
      </button>
      <button
        ref={toggleRef}
        type="button"
        disabled={disabled}
        aria-label={ko.editor.flowAddOtherAria(name)}
        aria-expanded={open}
        className={DASHED_BUTTON}
        onClick={() => setOpen((v) => !v)}
      >
        ▾
      </button>
      {open && !disabled && (
        <div
          ref={menuRef}
          className="absolute left-0 top-[30px] z-[5] flex min-w-[150px] flex-col rounded-md border border-slate-300 bg-white p-1 shadow-[0_6px_18px_#0f172a22]"
        >
          {OTHER_KINDS.map((k) => (
            <button
              key={k.kind}
              type="button"
              className="rounded px-2 py-1.5 text-left text-[13px] hover:bg-accent-50"
              onClick={() => {
                add(k.kind);
                toggleRef.current?.focus(); // 누른 단추는 목록과 함께 사라진다
              }}
            >
              {k.label}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
