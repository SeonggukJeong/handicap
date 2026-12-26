import type { FocusEvent } from "react";
import { useEffect, useId, useMemo, useRef, useState } from "react";
import { useScenarioEditor } from "../../scenario/store";
import { ko } from "../../i18n/ko";
import type {
  CompareOp,
  Condition,
  Extract,
  ExtractDecode,
  HttpMethod,
  HttpStep,
  IfStep,
  LoopStep,
  ParallelStep,
  Step,
} from "../../scenario/model";
import {
  findStepSiblings,
  findStepById,
  isInMix,
  isOnlyInRequiredList,
  isTopPlace,
  isLoopStep,
  isIfStep,
  isMixStep,
  isParallelStep,
  isInsideParallelBranch,
  allSteps,
  isSetupStep,
  setupSteps,
  extractDefaultIssue,
  EXTRACT_DEFAULT_MAX,
} from "../../scenario/model";
import { classifyThink, formatThink } from "../../scenario/thinkTime";
import { loopCountLabel } from "../../scenario/loopLabel";
import { assertHeadHint } from "../../scenario/statusMode";
import { bodyLines } from "../../scenario/bodyCheck";
import { checkExtractPath, type PathVerdict } from "../../scenario/extractPath";
import { pathWarnings, type PathField } from "../../scenario/extractPathText";
import { AssertEditor } from "./AssertEditor";
import { FlowDeleteDialog } from "./FlowDeleteDialog";
import { ExtractPathHelp } from "./ExtractPathHelp";
import { FlowStrip } from "./FlowStrip";
import { MixInspector } from "./MixInspector";
import { needsConfirm, runDelete, type DeleteTarget } from "./flowDelete";
import { Field, SmallButton, StepNameField } from "./inspectorParts";
import { useWhenReleased } from "./pressHold";
import { useThinkTimePair } from "./useThinkTimePair";
import type { BranchSel } from "../../scenario/yamlDoc";
import { KeyValueGrid } from "./KeyValueGrid";
import { VarCheatSheet } from "./VarCheatSheet";
import { HelpTip } from "../HelpTip";
import { bareVarMatch, knownVarNames } from "../../scenario/condVarHint";
import { COMMON_HEADERS } from "../../scenario/commonHeaders";
import { CodeText } from "../ui/CodeText";
import { Input } from "../ui/Input";
import { Select } from "../ui/Select";
import { Textarea } from "../ui/Textarea";
import { Section } from "../ui/Section";
import { Callout } from "../ui/Callout";
import { SetupBadge } from "./SetupBadge";
import { loopWarnings } from "../../scenario/loopWarnings";
import {
  loadSectionPrefs,
  saveSectionPrefs,
  type SectionKey,
  type SectionPrefs,
} from "../../scenario/editorPrefs";

const METHODS: HttpMethod[] = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];
type BodyKind = "none" | "json" | "form" | "raw";

function buildDisabled(
  headers: Record<string, string> | undefined,
  form: Record<string, string> | undefined,
): { headers?: Record<string, string>; form?: Record<string, string> } | undefined {
  const h = headers && Object.keys(headers).length ? headers : undefined;
  const f = form && Object.keys(form).length ? form : undefined;
  if (!h && !f) return undefined; // setStepField(undefined) → deleteIn → clean YAML
  return { ...(h ? { headers: h } : {}), ...(f ? { form: f } : {}) };
}

// 셀렉터 fallback은 안정 참조 필수 — 인라인 `?? []`는 model=null 동안 무한 리렌더
const EMPTY_STEPS: Step[] = [];

export function Inspector() {
  const selectedStepId = useScenarioEditor((s) => s.selectedStepId);
  const model = useScenarioEditor((s) => s.model);
  const select = useScenarioEditor((s) => s.select);
  const steps = useMemo(() => (model ? allSteps(model) : EMPTY_STEPS), [model]);

  const step = useMemo<Step | null>(
    () => findStepById(steps, selectedStepId),
    [steps, selectedStepId],
  );

  useEffect(() => {
    if (selectedStepId !== null && step === null) select(null);
  }, [selectedStepId, step, select]);

  const [sectionPrefs, setSectionPrefs] = useState<SectionPrefs>(loadSectionPrefs);

  // 문제 목록이 데려온 스텝의 「값 추출」은 저장된 설정과 상관없이 펼친다. 렌더 중에 세운다 —
  // `EditorShell`의 effect가 칸을 찾을 때 이미 그려져 있어야 한다.
  const [peekStep, setPeekStep] = useState<string | null>(null);
  const focusStep = useScenarioEditor((s) =>
    s.flowFocus?.kind === "extract" ? s.flowFocus.stepId : null,
  );
  if (focusStep !== null && focusStep !== peekStep) setPeekStep(focusStep);
  const extractOpen = sectionPrefs.extract || (step !== null && peekStep === step.id);

  const toggleSection = (k: SectionKey) => {
    if (k === "extract") {
      setPeekStep(null);
      // 설정은 접힘인데 데려와서 펼친 것이면 접기만 한다.
      if (extractOpen !== sectionPrefs.extract) return;
    }
    const next = { ...sectionPrefs, [k]: !sectionPrefs[k] };
    setSectionPrefs(next);
    saveSectionPrefs(next);
  };

  const [deleteTarget, setDeleteTarget] = useState<DeleteTarget | null>(null);
  const requestDelete = (target: DeleteTarget) => {
    if (needsConfirm(target)) setDeleteTarget(target);
    else runDelete(target);
  };

  const body = () => {
    if (step === null) {
      return (
        <aside aria-label={ko.editor.inspectorAria} className="text-sm text-slate-400 italic">
          {ko.editor.inspectorEmpty}
        </aside>
      );
    }
    if (isMixStep(step)) return <MixInspector step={step} onDelete={requestDelete} />;
    const topLevel = isTopPlace(model?.steps ?? EMPTY_STEPS, step.id);
    if (isLoopStep(step))
      return <LoopInspector step={step} topLevel={topLevel} onDelete={requestDelete} />;
    if (isIfStep(step))
      return <IfInspector step={step} topLevel={topLevel} onDelete={requestDelete} />;
    if (isParallelStep(step)) return <ParallelInspector step={step} onDelete={requestDelete} />;
    return (
      <HttpStepInspector
        step={step}
        topLevel={topLevel}
        onDelete={requestDelete}
        sectionPrefs={{ ...sectionPrefs, extract: extractOpen }}
        onToggleSection={toggleSection}
      />
    );
  };

  return (
    <>
      {body()}
      <FlowDeleteDialog target={deleteTarget} onClose={() => setDeleteTarget(null)} />
    </>
  );
}

const OPS: CompareOp[] = [
  "eq",
  "ne",
  "contains",
  "matches",
  "lt",
  "gt",
  "lte",
  "gte",
  "exists",
  "empty",
];

const NEW_LEAF = (): Condition => ({ left: "", op: "eq", right: "" });

function isValidRegex(s: string): boolean {
  try {
    new RegExp(s);
    return true;
  } catch {
    return false;
  }
}

// Immutable edit of a condition tree by a path of child indices. Each path element
// indexes into the current group's all/any children array.
function setAtPath(node: Condition, path: number[], sub: Condition): Condition {
  if (path.length === 0) return sub;
  const key = "all" in node ? "all" : "any";
  const children = (node as { all?: Condition[]; any?: Condition[] })[key]!;
  const next = children.slice();
  next[path[0]] = setAtPath(next[path[0]], path.slice(1), sub);
  return { [key]: next } as Condition;
}

function removeAtPath(node: Condition, path: number[]): Condition {
  const key = "all" in node ? "all" : "any";
  const children = (node as { all?: Condition[]; any?: Condition[] })[key]!;
  if (path.length === 1) {
    return { [key]: children.filter((_, i) => i !== path[0]) } as Condition;
  }
  const next = children.slice();
  next[path[0]] = removeAtPath(next[path[0]], path.slice(1));
  return { [key]: next } as Condition;
}

const DISABLED = "disabled:cursor-not-allowed disabled:opacity-40";
const ADD_BUTTON = `px-2 py-1 text-xs border border-slate-300 rounded hover:bg-slate-100 ${DISABLED}`;

/** 흐름 안 스텝의 구조를 지금 바꿀 수 없는 까닭(단추를 끄고 `title`로 보인다). 바꿀 수 있거나 흐름
 *  밖이면 undefined. */
function useFlowLock(stepId: string): string | undefined {
  return useScenarioEditor((s) =>
    s.yamlError !== null && s.model !== null && isInMix(s.model.steps, stepId)
      ? ko.editor.flowStepYamlBroken
      : undefined,
  );
}

/** 스텝 설정 머리의 「삭제」. 흐름 안에서는 지울 수 없는 자리면 끄고 이유를 보인다. */
function DeleteStepButton({
  stepId,
  title,
  onDelete,
}: {
  stepId: string;
  title: string;
  onDelete: (target: DeleteTarget) => void;
}) {
  const model = useScenarioEditor((s) => s.model);
  const lock = useFlowLock(stepId);
  const required =
    model !== null && isInMix(model.steps, stepId) && isOnlyInRequiredList(model.steps, stepId);
  return (
    <SmallButton
      onClick={() => onDelete({ kind: "step", stepId })}
      label={ko.common.delete}
      title={required ? ko.editor.flowStepRequired : (lock ?? title)}
      disabled={required || lock !== undefined}
      danger
    />
  );
}

// Move up/down buttons shared by every inspector (http leaf + loop/if
// containers). Siblings = the sequence the step actually lives in: top-level
// steps, a loop `do` body, or an if branch (then / elif[].then / else). Clamp
// against siblings, not the top-level list (a nested step has index -1 there,
// which would mis-disable the buttons).
function MoveButtons({ stepId }: { stepId: string }) {
  const moveStep = useScenarioEditor((s) => s.moveStep);
  const model = useScenarioEditor((s) => s.model);
  const siblings = useMemo<ReadonlyArray<Step>>(() => {
    if (!model) return EMPTY_STEPS;
    return isSetupStep(model, stepId) ? setupSteps(model) : findStepSiblings(model.steps, stepId);
  }, [model, stepId]);
  const index = siblings.findIndex((s) => s.id === stepId);
  const lock = useFlowLock(stepId);
  return (
    <>
      <SmallButton
        onClick={() => moveStep(stepId, Math.max(0, index - 1))}
        disabled={index === 0 || lock !== undefined}
        label="↑"
        title={lock ?? ko.common.moveUp}
      />
      <SmallButton
        onClick={() => moveStep(stepId, Math.min(siblings.length - 1, index + 1))}
        disabled={index === siblings.length - 1 || lock !== undefined}
        label="↓"
        title={lock ?? ko.common.moveDown}
      />
    </>
  );
}

function HttpStepInspector({
  step,
  topLevel,
  onDelete,
  sectionPrefs,
  onToggleSection,
}: {
  step: HttpStep;
  topLevel: boolean;
  onDelete: (target: DeleteTarget) => void;
  sectionPrefs: SectionPrefs;
  onToggleSection: (k: SectionKey) => void;
}) {
  const setStepField = useScenarioEditor((s) => s.setStepField);
  const moveStepToSection = useScenarioEditor((s) => s.moveStepToSection);
  const requestFlowFocus = useScenarioEditor((s) => s.requestFlowFocus);
  const yamlError = useScenarioEditor((s) => s.yamlError);
  // 추출 칸을 새로 만드는 키: rename(#5)과, 추출 칸 밖에서 바뀐 추출.
  const renameEpoch = useScenarioEditor((s) => s.renameEpoch);
  const extractEpoch = useScenarioEditor((s) => s.extractEpoch);
  const lock = useFlowLock(step.id);
  const moveTo = (to: "setup" | "steps") => {
    moveStepToSection(step.id, to);
    const { model: after } = useScenarioEditor.getState();
    // 옮겨지면 누른 단추가 사라진다.
    if (after !== null && isSetupStep(after, step.id) === (to === "setup"))
      requestFlowFocus({ kind: "stepName" });
  };

  // 시나리오 기본 think time 3상태(R8/R9): 상속(think_time 키 없음) / override(값
  // 명시) / "이 스텝만 대기 없음"({min_ms:0,max_ms:0}). parallel 분기 서브트리엔
  // 기본값이 적용되지 않는다(ADR-0033 — 분기는 브라우저 동시 로딩 구간) — 그 판정은
  // model.ts의 isInsideParallelBranch(엔진 runner/trace 배제 규칙의 UI 미러)와 동일.
  const model = useScenarioEditor((s) => s.model);
  const defaultThink = model?.default_think_time;
  const insideParallel = model ? isInsideParallelBranch(model.steps, step.id) : false;
  const inSetup = model ? isSetupStep(model, step.id) : false;
  const assertHead = assertHeadHint(
    step.assert,
    step.response_charset,
    step.failure_fields === undefined ? undefined : inSetup ? "setup" : "collect",
  );
  // 판정 단일 소스 = thinkTime.ts(엔진 규칙 미러). insideParallel은 state에서 유도하면
  // 안 된다 — 분기 안에 값이 지정된 스텝은 override/no_wait라 amber 안내가 사라진다.
  const think = classifyThink(step, defaultThink, insideParallel);
  const noWait = think.state === "no_wait";
  const inheriting = think.state === "inherited" || think.state === "inherited_none";

  // Numeric draft + commit-on-blur (F5 pattern), matching the loop Repeat field.
  // timeout_seconds is optional, so the draft round-trips the empty/undefined state.
  const [timeoutDraft, setTimeoutDraft] = useState(
    step.timeout_seconds !== undefined ? String(step.timeout_seconds) : "",
  );
  useEffect(() => {
    setTimeoutDraft(step.timeout_seconds !== undefined ? String(step.timeout_seconds) : "");
  }, [step.id, step.timeout_seconds]);
  const commitTimeout = () => {
    const raw = timeoutDraft.trim();
    if (raw === "") {
      setStepField(step.id, ["timeout_seconds"], undefined); // clears YAML key (byte-identical)
      return;
    }
    const n = Number(raw);
    if (Number.isInteger(n) && n >= 1 && n <= 600) {
      setStepField(step.id, ["timeout_seconds"], n);
    } else {
      // revert draft to last committed value (no NaN / out-of-range write)
      setTimeoutDraft(step.timeout_seconds !== undefined ? String(step.timeout_seconds) : "");
    }
  };

  // 짝 입력의 draft/커밋 규칙은 useThinkTimePair가 단일 소스(4 사이트 공용).
  // 여기선 store 배선만 한다.
  const { minProps: thinkMinProps, maxProps: thinkMaxProps } = useThinkTimePair({
    value: step.think_time,
    resetKey: step.id,
    onCommit: (v) => setStepField(step.id, ["think_time"], v),
    onClear: () => setStepField(step.id, ["think_time"], undefined),
  });

  const headerCount =
    Object.keys(step.request.headers ?? {}).length +
    Object.keys(step.request.disabled?.headers ?? {}).length;
  const bodyKind: BodyKind = step.request.body?.kind ?? "none";
  const bodyKindLabel: string | null =
    bodyKind === "none"
      ? null
      : bodyKind === "json"
        ? ko.editor.bodyJson
        : bodyKind === "form"
          ? ko.editor.bodyForm
          : ko.editor.bodyRaw;
  const hasTiming = step.timeout_seconds !== undefined || step.think_time !== undefined;

  return (
    <aside aria-label={ko.editor.inspectorAria} className="flex flex-col gap-4 text-sm">
      <header className="flex items-center justify-between">
        <h3 className="font-semibold text-slate-700">{ko.editor.httpPanelTitle}</h3>
        <div className="flex gap-1">
          <MoveButtons stepId={step.id} />
          <DeleteStepButton stepId={step.id} title={ko.editor.deleteStep} onDelete={onDelete} />
        </div>
      </header>

      <FlowStrip step={step} />

      {inSetup && (
        <div className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-accent-200 bg-accent-50 px-2 py-1.5">
          <span className="text-xs text-accent-800">
            <SetupBadge /> {ko.editor.setupStepHint}
          </span>
          <SmallButton
            onClick={() => moveTo("steps")}
            label={ko.editor.moveToMain}
            title={ko.editor.moveToMain}
            disabled={yamlError !== null}
          />
        </div>
      )}
      {topLevel && (
        <div className="flex justify-end">
          <SmallButton
            onClick={() => moveTo("setup")}
            label={ko.editor.moveToSetup}
            title={lock ?? ko.editor.moveToSetup}
            disabled={yamlError !== null}
          />
        </div>
      )}

      <StepNameField stepId={step.id} name={step.name} />

      <Section variant="card" title={ko.editor.requestLegend}>
        <div className="flex items-center text-xs text-slate-500">
          <span>{ko.editor.varCheatSheetContext}</span>
          <VarCheatSheet />
        </div>
        <Field label={ko.editor.fieldMethod}>
          <div className="w-fit">
            <Select
              value={step.request.method}
              onChange={(e) =>
                setStepField(step.id, ["request", "method"], e.target.value as HttpMethod)
              }
            >
              {METHODS.map((m) => (
                <option key={m} value={m}>
                  {m}
                </option>
              ))}
            </Select>
          </div>
        </Field>
        {step.request.method === "HEAD" && bodyLines(step.assert).length > 0 && (
          <p className="rounded-md border border-amber-300 bg-amber-50 px-2 py-1.5 text-xs text-amber-800">
            {ko.editor.bodyCheckHeadNotice}
          </p>
        )}
        <Field label={ko.editor.urlLabel}>
          <Input
            size="sm"
            className="font-mono"
            value={step.request.url}
            placeholder={ko.editor.urlPlaceholder}
            onChange={(e) => setStepField(step.id, ["request", "url"], e.target.value)}
          />
        </Field>
        {step.request.url.trim() === "" && (
          <p role="alert" className="text-xs text-amber-600">
            {ko.editor.urlEmptyWarning}
          </p>
        )}
      </Section>

      <Section
        variant="card"
        collapsible
        title={ko.editor.headersLabel}
        hint={headerCount > 0 ? ko.editor.sectionCountHint(headerCount) : null}
        open={sectionPrefs.headers}
        onToggle={() => onToggleSection("headers")}
      >
        <HeadersEditor step={step} />
      </Section>
      <Section
        variant="card"
        collapsible
        title={ko.editor.bodyLabel}
        hint={bodyKindLabel}
        open={sectionPrefs.body}
        onToggle={() => onToggleSection("body")}
      >
        <BodyEditor step={step} />
      </Section>
      <Section
        variant="card"
        collapsible
        title={ko.editor.sectionTiming}
        hint={hasTiming ? ko.editor.sectionSetHint : null}
        open={sectionPrefs.timing}
        onToggle={() => onToggleSection("timing")}
      >
        <Field label={ko.editor.fieldTimeout}>
          <Input
            numeric
            type="number"
            min={1}
            max={600}
            value={timeoutDraft}
            onChange={(e) => setTimeoutDraft(e.target.value)}
            onBlur={commitTimeout}
          />
        </Field>

        <label className="flex items-center gap-2 text-xs text-slate-600">
          <input
            type="checkbox"
            checked={noWait}
            onChange={(e) =>
              setStepField(
                step.id,
                ["think_time"],
                e.target.checked ? { min_ms: 0, max_ms: 0 } : undefined,
              )
            }
          />
          {ko.editor.stepNoWaitLabel}
        </label>
        <Field label={ko.editor.fieldThinkMin}>
          <Input numeric type="number" min={0} max={600000} disabled={noWait} {...thinkMinProps} />
        </Field>
        <Field label={ko.editor.fieldThinkMax}>
          <Input numeric type="number" min={0} max={600000} disabled={noWait} {...thinkMaxProps} />
        </Field>
        {insideParallel ? (
          <p className="text-xs text-amber-700">{ko.editor.parallelNoDefaultNote}</p>
        ) : inheriting && defaultThink ? (
          <p className="text-xs text-slate-500">
            {ko.editor.inheritedThink(formatThink(defaultThink))}
          </p>
        ) : null}
        <p className="text-xs text-slate-500">{ko.editor.thinkHint}</p>
      </Section>
      <Section
        variant="card"
        collapsible
        title={ko.editor.assertionsLegend}
        hint={assertHead?.text ?? null}
        hintTone={assertHead?.tone}
        hintAlways
        open={sectionPrefs.assert}
        onToggle={() => onToggleSection("assert")}
      >
        <AssertEditor step={step} inSetup={inSetup} />
      </Section>
      <Section
        variant="card"
        collapsible
        title={ko.editor.extractsLegend}
        hint={step.extract.length > 0 ? ko.editor.sectionCountHint(step.extract.length) : null}
        open={sectionPrefs.extract}
        onToggle={() => onToggleSection("extract")}
      >
        <p className="text-xs text-slate-500">{ko.editor.extractsHint}</p>
        <ExtractPathHelp />
        <ExtractEditor
          key={`${step.id}:${renameEpoch}:${extractEpoch}`}
          step={step}
          inSetup={inSetup}
        />
      </Section>
    </aside>
  );
}

function HeadersEditor({ step }: { step: HttpStep }) {
  const setStepField = useScenarioEditor((s) => s.setStepField);
  // rename(#5)이 열린 스텝의 header 값 draft를 실시간 재시드하게 resetKey에 태운다 —
  // KeyValueGrid는 resetKey 변화 시에만 entries/disabledEntries로부터 rows를 재시드.
  const renameEpoch = useScenarioEditor((s) => s.renameEpoch);
  return (
    <div className="min-w-0">
      <KeyValueGrid
        entries={step.request.headers ?? {}}
        disabledEntries={step.request.disabled?.headers ?? {}}
        onChange={(active, disabled) => {
          setStepField(step.id, ["request", "headers"], active);
          setStepField(
            step.id,
            ["request", "disabled"],
            buildDisabled(disabled, step.request.disabled?.form),
          );
        }}
        resetKey={`${step.id}:${renameEpoch}`}
        bulkFormat="header"
        itemLabel="header"
        keyPlaceholder={ko.editor.headerKeyPlaceholder}
        valuePlaceholder="value"
        emptyText={ko.editor.noHeaders}
        commonKeys={COMMON_HEADERS}
      />
    </div>
  );
}

function BodyEditor({ step }: { step: HttpStep }) {
  const setStepField = useScenarioEditor((s) => s.setStepField);

  const kind: BodyKind = step.request.body?.kind ?? "none";

  const setKind = (k: BodyKind) => {
    // leaving a form body → disabled.form no longer has an editor → drop the orphan
    if (k !== "form" && step.request.disabled?.form) {
      setStepField(
        step.id,
        ["request", "disabled"],
        buildDisabled(step.request.disabled?.headers, undefined),
      );
    }
    if (k === "none") {
      setStepField(step.id, ["request", "body"], undefined);
      return;
    }
    // YAML representation: body: { json: ... } not { kind: 'json', value: ... }
    const value: unknown = k === "json" ? {} : k === "form" ? {} : "";
    setStepField(step.id, ["request", "body"], { [k]: value });
  };

  return (
    <div>
      <div className="w-fit">
        <Select className="mb-2" value={kind} onChange={(e) => setKind(e.target.value as BodyKind)}>
          <option value="none">{ko.editor.bodyNone}</option>
          <option value="json">{ko.editor.bodyJson}</option>
          <option value="form">{ko.editor.bodyForm}</option>
          <option value="raw">{ko.editor.bodyRaw}</option>
        </Select>
      </div>
      {kind === "json" && <JsonBodyField step={step} />}
      {kind === "form" && <FormBodyField step={step} />}
      {kind === "raw" && <RawBodyField step={step} />}
    </div>
  );
}

function JsonBodyField({ step }: { step: HttpStep }) {
  const setStepField = useScenarioEditor((s) => s.setStepField);
  // rename(#5)이 열린 스텝의 JSON 바디 draft를 실시간 재시드하게 reseed dep에 태운다.
  const renameEpoch = useScenarioEditor((s) => s.renameEpoch);
  const body = step.request.body;
  const initial = body?.kind === "json" ? JSON.stringify(body.value, null, 2) : "{}";
  const [text, setText] = useState(initial);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    // Reset local textarea only when the user switches to a different step
    // (or a rename reseeds it), not on every body change (which would
    // overwrite in-progress edits).
    setText(body?.kind === "json" ? JSON.stringify(body.value, null, 2) : "{}");
    setError(null);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [step.id, renameEpoch]);

  const store = (parsed: unknown) => setStepField(step.id, ["request", "body"], { json: parsed });

  const commit = () => {
    try {
      store(JSON.parse(text));
      setError(null);
    } catch (e) {
      setError((e as Error).message);
    }
  };

  // Re-indent the buffer to 2 spaces and persist the parsed value (spec §B4 — no
  // external prettier; the same JSON.stringify the field already uses on load).
  const format = () => {
    try {
      const parsed = JSON.parse(text);
      setText(JSON.stringify(parsed, null, 2));
      setError(null);
      store(parsed);
    } catch (e) {
      setError((e as Error).message);
    }
  };

  return (
    <div>
      <div className="mb-1 flex items-center text-xs text-slate-500">
        <span>{ko.editor.jsonCastHint}</span>
        <HelpTip label={ko.editor.jsonCastLabel}>
          <span className="block">{ko.glossary.jsonCastIntro}</span>
          <span className="mt-1 block">{ko.glossary.jsonCastTypes}</span>
          <span className="mt-1 block">{ko.glossary.jsonCastTokens}</span>
          <span className="mt-1 block">{ko.glossary.jsonCastRule}</span>
        </HelpTip>
      </div>
      <Textarea
        size="sm"
        aria-label={ko.editor.jsonBodyAria}
        className="h-32 font-mono"
        value={text}
        onChange={(e) => setText(e.target.value)}
        onBlur={commit}
        spellCheck={false}
      />
      <div className="flex justify-end mt-1">
        <button
          type="button"
          className="shrink-0 px-2 py-1 text-xs border border-slate-300 rounded"
          onClick={format}
        >
          {ko.editor.formatButton}
        </button>
      </div>
      {error && <p className="text-xs text-red-600">JSON: {error}</p>}
    </div>
  );
}

function FormBodyField({ step }: { step: HttpStep }) {
  const setStepField = useScenarioEditor((s) => s.setStepField);
  // rename(#5)이 열린 스텝의 form-body 값 draft를 실시간 재시드하게 resetKey에 태운다.
  const renameEpoch = useScenarioEditor((s) => s.renameEpoch);
  const body = step.request.body;
  const map = body?.kind === "form" ? body.value : {};
  return (
    <KeyValueGrid
      entries={map ?? {}}
      disabledEntries={step.request.disabled?.form ?? {}}
      onChange={(active, disabled) => {
        setStepField(step.id, ["request", "body"], { form: active });
        setStepField(
          step.id,
          ["request", "disabled"],
          buildDisabled(step.request.disabled?.headers, disabled),
        );
      }}
      resetKey={`${step.id}:${renameEpoch}`}
      bulkFormat="form"
      itemLabel="form field"
      keyPlaceholder="field"
      valuePlaceholder="value"
      emptyText={ko.editor.noFormFields}
    />
  );
}

function RawBodyField({ step }: { step: HttpStep }) {
  const setStepField = useScenarioEditor((s) => s.setStepField);
  const body = step.request.body;
  const value = body?.kind === "raw" ? body.value : "";
  return (
    <Textarea
      size="sm"
      className="h-24 font-mono"
      value={value}
      onChange={(e) => setStepField(step.id, ["request", "body"], { raw: e.target.value })}
      spellCheck={false}
    />
  );
}

// Draft type mirrors Extract but allows empty strings during editing.
// default = 칸에 적힌 글자(편집 중), defaultOk = 직전에 규칙을 통과한 값(커밋용).
type DecodeDraft = {
  decode?: ExtractDecode;
  claim?: string;
  default?: string;
  defaultOk?: string;
  defaultTouched?: boolean;
  // 기본값 칸이 열려 있는가(편집 UI 상태 — YAML에는 안 간다). default가 있으면 열린 채 시드.
  defaultOpen?: boolean;
  // claim을 읽을 수 없다는 글을 보일 때가 되었는가(편집 UI 상태).
  claimShown?: boolean;
};
// pathShown = 경로를 읽을 수 없다는 글을 보일 때가 되었는가(편집 UI 상태).
// saved = 한 번이라도 저장된 줄(편집 UI 상태 — YAML에는 안 간다).
type DraftExtract = (
  | ({ var: string; from: "body"; path: string; pathShown?: boolean } & DecodeDraft)
  | ({ var: string; from: "header"; name: string } & DecodeDraft)
  | ({ var: string; from: "cookie"; name: string } & DecodeDraft)
  | { var: string; from: "status" }
) & { saved?: boolean };

function draftFromExtract(e: Extract): DraftExtract {
  const d = (
    e.from !== "status" && e.default !== undefined
      ? { ...e, defaultOk: e.default, defaultOpen: true, saved: true }
      : { ...e, saved: true }
  ) as DraftExtract;
  return showUnreadable(showUnreadable(d, "path"), "claim");
}

// 경로·claim 칸의 답. 칸이 없거나 비었으면 null. 저장된 적 없는 줄의 경로 `$.`도 저장되지 않으므로
// null이다(claim의 `$.`은 저장된다).
function fieldVerdict(d: DraftExtract, field: PathField): PathVerdict | null {
  const text =
    field === "path"
      ? d.from === "body"
        ? d.path
        : undefined
      : d.from !== "status" && d.decode
        ? d.claim
        : undefined;
  if (!text || (field === "path" && text === "$." && !d.saved)) return null;
  return checkExtractPath(text);
}

// 읽을 수 없는 칸이면 그 글을 보이게 한다.
function showUnreadable(d: DraftExtract, field: PathField): DraftExtract {
  if (fieldVerdict(d, field)?.kind !== "unreadable") return d;
  return { ...d, [field === "path" ? "pathShown" : "claimShown"]: true };
}

// 막힘은 늘, 읽을 수 없음은 보일 때가 된 칸만.
function shownVerdict(d: DraftExtract, field: PathField): PathVerdict | null {
  const v = fieldVerdict(d, field);
  if (v?.kind !== "unreadable") return v;
  const shown =
    field === "path" ? d.from === "body" && d.pathShown : d.from !== "status" && d.claimShown;
  return shown ? v : null;
}

// 고치는 동안 글이 남는가: 되는 경로가 되면 끈다.
const keepShown = (shown: boolean | undefined, text: string) =>
  shown && checkExtractPath(text).kind !== "ok";

// 추출 한 줄에서 높이를 바꾸는 것: 줄 아래의 글과 기본값 칸이 열려 있는가.
type RowExtras = {
  path: string | null;
  claim: string | null;
  default: string | null;
  defaultOpen: boolean;
};

function rowExtras(d: DraftExtract, inSetup: boolean): RowExtras {
  return {
    ...pathWarnings({
      path: shownVerdict(d, "path"),
      claim: shownVerdict(d, "claim"),
      hasDefault: defaultField(d).default !== undefined,
      inSetup,
    }),
    default: d.from !== "status" && d.defaultTouched ? defaultMsg(d.default) : null,
    defaultOpen: d.from !== "status" && d.defaultOpen === true,
  };
}

// 못 뽑았을 때 값: 빈 칸 → 키 없음, 규칙 통과 → 그 값, 위반 → 직전 유효 값(없으면 키 없음).
function defaultField(d: DraftExtract): { default?: string } {
  if (d.from === "status") return {};
  const cur = d.default;
  if (cur === undefined || cur === "") return {};
  const v = extractDefaultIssue(cur) === null ? cur : d.defaultOk;
  return v === undefined ? {} : { default: v };
}

// R11: never write `decode: undefined`/`claim: ""` — only present, non-empty keys.
function decodeFields(d: DraftExtract): DecodeDraft {
  if (d.from === "status" || !d.decode) return {};
  return d.claim ? { decode: d.decode, claim: d.claim } : { decode: d.decode };
}

function toExtract(d: DraftExtract): Extract {
  switch (d.from) {
    case "body":
      return { var: d.var, from: "body", path: d.path, ...decodeFields(d), ...defaultField(d) };
    case "header":
      return { var: d.var, from: "header", name: d.name, ...decodeFields(d), ...defaultField(d) };
    case "cookie":
      return { var: d.var, from: "cookie", name: d.name, ...decodeFields(d), ...defaultField(d) };
    case "status":
      return { var: d.var, from: "status" };
  }
}

// 저장할 수 있는 줄: var와 종류별 둘째 칸이 차 있다. 「+ 추가」가 넣는 경로 `$.`은 저장된 적 있는
// 줄에서만 저장한다.
function savable(d: DraftExtract): boolean {
  if (!d.var) return false;
  if (d.from === "body") return d.path.length > 0 && (d.path !== "$." || d.saved === true);
  if (d.from === "header" || d.from === "cookie") return d.name.length > 0;
  return true; // status needs no extra field
}

function defaultMsg(v: string | undefined): string | null {
  if (v === undefined) return null;
  const issue = extractDefaultIssue(v);
  if (issue === "vars") return ko.editor.extractDefaultErrVars;
  if (issue === "control") return ko.editor.extractDefaultErrControl;
  return null;
}

function PathWarning({ id, text }: { id: string; text: string }) {
  return (
    <p
      id={id}
      className="-mt-1 mb-1 basis-full min-w-0 break-keep text-xs text-amber-700 [overflow-wrap:anywhere]"
    >
      <CodeText text={text} />
    </p>
  );
}

function ExtractEditor({ step, inSetup }: { step: HttpStep; inSetup: boolean }) {
  const setStepExtract = useScenarioEditor((s) => s.setStepExtract);
  const yamlError = useScenarioEditor((s) => s.yamlError);

  // Local drafts let us show in-progress rows before they pass Zod validation.
  // 저장된 내용으로 다시 채우는 것은 부모의 `key`(스텝·rename·밖에서 바뀐 추출)가 한다.
  const [drafts, setDrafts] = useState<DraftExtract[]>(() => step.extract.map(draftFromExtract));

  // 저장할 수 있는 줄만 store에 보낸다. 저장된 것과 같으면 보내지 않는다(YAML 글자를 다시 쓰지
  // 않는다). YAML 오류 중에는 store가 받지 않으므로 줄에 saved를 붙이지 않는다.
  const commitDrafts = (next: DraftExtract[]) => {
    const marked =
      yamlError === null ? next.map((d) => (savable(d) ? { ...d, saved: true } : d)) : next;
    setDrafts(marked);
    const valid = marked.filter(savable).map(toExtract);
    const stored = step.extract.map((e) => toExtract(draftFromExtract(e)));
    if (JSON.stringify(valid) === JSON.stringify(stored)) return;
    setStepExtract(step.id, valid);
  };

  // Update a single draft row locally — does NOT commit to the store.
  const updateDraft = (idx: number, next: DraftExtract) => {
    const list = drafts.slice();
    list[idx] = next;
    setDrafts(list);
  };

  // Commit the current drafts to the store (called on input blur).
  const commitFromBlur = () => {
    commitDrafts(drafts);
  };

  // 경로·claim 칸 blur: 읽을 수 없으면 그 글을 보이게 하고 커밋한다.
  const commitPathBlur = (idx: number, field: PathField) => {
    const list = drafts.slice();
    list[idx] = showUnreadable(list[idx], field);
    commitDrafts(list);
  };

  // 기본값 칸 blur: touched 표시 + 유효하면 defaultOk 갱신 후 커밋(유효하지 않으면 직전 값 유지).
  // 비어 있고 직전에 커밋된 기본값도 없으면 바뀐 게 없으므로 저장소에는 아무것도 보내지 않는다.
  const commitDefaultBlur = (idx: number) => {
    const x = drafts[idx];
    if (x.from === "status") return;
    const next: DraftExtract = { ...x, defaultTouched: true };
    const cur = x.default;
    const empty = cur === undefined || cur === "";
    if (cur === undefined || cur === "") delete next.defaultOk;
    else if (extractDefaultIssue(cur) === null) next.defaultOk = cur;
    const list = drafts.slice();
    list[idx] = next;
    if (empty && x.defaultOk === undefined) {
      setDrafts(list);
      return;
    }
    commitDrafts(list);
  };

  // 줄 밖으로 포커스가 나가면 빈 기본값 칸을 다시 접는다. 같은 줄 안의 조작(×·도움말·다른 칸 등)은
  // 브라우저가 클릭한 버튼에 포커스를 안 줘도(Safari) 접지 않는다 — mousedown을 줄 단위로 기록해 거른다.
  const rowPointerIdx = useRef<number | null>(null);
  const markRowPointer = (idx: number) => {
    rowPointerIdx.current = idx;
    setTimeout(() => {
      if (rowPointerIdx.current === idx) rowPointerIdx.current = null;
    }, 0);
  };
  const collapseIfLeft = (idx: number, e: FocusEvent<HTMLLIElement>) => {
    if (e.relatedTarget && e.currentTarget.contains(e.relatedTarget as Node)) return;
    if (rowPointerIdx.current === idx) return;
    setDrafts((prev) => {
      const x = prev[idx];
      if (!x || x.from === "status" || !x.defaultOpen) return prev;
      if (x.default !== undefined && x.default !== "") return prev;
      const list = prev.slice();
      list[idx] = { ...x, defaultOpen: false, defaultTouched: false };
      return list;
    });
  };

  // Structural from-kind change: update draft AND commit immediately.
  const setFromKind = (idx: number, from: Extract["from"]) => {
    const x = drafts[idx];
    const keep = {
      ...(x.saved ? { saved: true } : {}),
      ...decodeFields(x),
      ...(x.from !== "status" && x.default !== undefined
        ? { default: x.default, defaultOk: x.defaultOk, defaultTouched: x.defaultTouched }
        : {}),
      ...(x.from !== "status" && x.defaultOpen ? { defaultOpen: true } : {}),
      ...(x.from !== "status" && x.claimShown ? { claimShown: true } : {}),
    };
    const list = drafts.slice();
    if (from === "body")
      list[idx] = { var: x.var, from, path: (x as { path?: string }).path ?? "$.", ...keep };
    else if (from === "header")
      list[idx] = { var: x.var, from, name: (x as { name?: string }).name ?? "", ...keep };
    else if (from === "cookie")
      list[idx] = { var: x.var, from, name: (x as { name?: string }).name ?? "", ...keep };
    else list[idx] = { var: x.var, from: "status", ...(x.saved ? { saved: true } : {}) };
    // 저장된 줄은 경로가 `$.`인 채로 바로 저장되므로 그 글도 바로 보인다.
    list[idx] = showUnreadable(list[idx], "path");
    commitDrafts(list); // structural change — commit immediately
  };

  // Decode choice is structural (like from-kind): commit immediately. "" = none →
  // drop both keys (R9/R11).
  const setDecode = (idx: number, value: string) => {
    const x = drafts[idx];
    if (x.from === "status") return;
    const next = { ...x };
    if (value === "") {
      delete next.decode;
      delete next.claim;
      delete next.claimShown;
    } else {
      next.decode = value as ExtractDecode;
    }
    const list = drafts.slice();
    list[idx] = next;
    commitDrafts(list);
  };

  const remove = (idx: number) => {
    commitDrafts(drafts.filter((_, i) => i !== idx));
  };

  // 누르던 단추가 밀리지 않게, 줄의 높이를 바꾸는 것은 마우스 단추를 뗀 뒤에 바뀐다. 줄 수가
  // 달라졌으면 클릭이 이미 처리된 것이고 붙잡아 둔 값의 순서도 맞지 않으므로 지금 값을 그린다.
  const extras = drafts.map((d) => rowExtras(d, inSetup));
  const held = useWhenReleased(extras);
  const drawn = held.length === extras.length ? held : extras;

  // 줄마다 저장된 추출 목록의 번호. 저장되지 않는 줄은 null.
  let savedCount = 0;
  const savedIdx = drafts.map((d) => (savable(d) ? savedCount++ : null));

  const alertBase = useId();
  // 「+ 기본값」으로 열린 칸에 포커스를 주기 위한 표시(ref 콜백이 마운트 때 한 번 쓴다).
  const focusDefaultIdx = useRef<number | null>(null);
  const openDefault = (idx: number) => {
    const x = drafts[idx];
    if (x.from === "status") return;
    focusDefaultIdx.current = idx;
    updateDraft(idx, { ...x, defaultOpen: true });
  };
  const append = () => {
    const list: DraftExtract[] = [...drafts, { var: "", from: "body", path: "$." }];
    setDrafts(list);
    // Don't commit yet — the new row is empty and won't pass validation.
  };

  return (
    <div className="flex flex-col gap-2 min-w-0">
      <ul className="flex flex-col gap-2">
        {drafts.map((x, idx) => {
          const msg = drawn[idx];
          // 여는 것은 바로, 닫는 것만 뗀 뒤에.
          const defaultOpen = extras[idx].defaultOpen || msg.defaultOpen;
          const alertId = `${alertBase}-${idx}`;
          const pathId = `${alertId}-path`;
          const claimId = `${alertId}-claim`;
          const fieldMark = (field: PathField) =>
            savedIdx[idx] === null ? undefined : `${savedIdx[idx]}:${field}`;
          return (
            <li
              key={idx}
              className="flex flex-wrap gap-2 items-center text-xs"
              onMouseDownCapture={() => markRowPointer(idx)}
              onBlur={(e) => collapseIfLeft(idx, e)}
            >
              <div className="w-24">
                <Input
                  size="sm"
                  placeholder="var"
                  className="font-mono"
                  value={x.var}
                  onChange={(e) => updateDraft(idx, { ...x, var: e.target.value })}
                  onBlur={commitFromBlur}
                />
              </div>
              <div className="w-fit">
                <Select
                  size="sm"
                  aria-label={ko.editor.extractFromAria(idx)}
                  value={x.from}
                  onChange={(e) => setFromKind(idx, e.target.value as Extract["from"])}
                >
                  <option value="body">본문</option>
                  <option value="header">헤더</option>
                  <option value="cookie">쿠키</option>
                  <option value="status">상태</option>
                </Select>
              </div>
              {x.from === "body" && (
                <div className="flex-1 min-w-[120px]">
                  <Input
                    size="sm"
                    placeholder="$.path"
                    aria-label={ko.editor.extractPathAria(idx)}
                    data-extract-field={fieldMark("path")}
                    aria-describedby={msg.path !== null ? pathId : undefined}
                    className="font-mono"
                    value={x.path}
                    onChange={(e) =>
                      updateDraft(idx, {
                        ...x,
                        path: e.target.value,
                        pathShown: keepShown(x.pathShown, e.target.value),
                      })
                    }
                    onBlur={() => commitPathBlur(idx, "path")}
                  />
                </div>
              )}
              {(x.from === "header" || x.from === "cookie") && (
                <div className="flex-1 min-w-[120px]">
                  <Input
                    size="sm"
                    placeholder={
                      x.from === "header"
                        ? ko.editor.headerNamePlaceholder
                        : ko.editor.cookieNamePlaceholder
                    }
                    className="font-mono"
                    value={x.name}
                    onChange={(e) => updateDraft(idx, { ...x, name: e.target.value })}
                    onBlur={commitFromBlur}
                  />
                </div>
              )}
              {x.from !== "status" && (
                <div className="w-fit">
                  <Select
                    size="sm"
                    aria-label={ko.editor.extractDecodeAria(idx)}
                    value={x.decode ?? ""}
                    disabled={yamlError !== null}
                    onChange={(e) => setDecode(idx, e.target.value)}
                  >
                    <option value="">{ko.editor.extractDecodeNone}</option>
                    <option value="base64">{ko.editor.extractDecodeBase64}</option>
                    <option value="jwt">{ko.editor.extractDecodeJwt}</option>
                  </Select>
                </div>
              )}
              {x.from !== "status" && x.decode && (
                <div className="flex-1 min-w-[96px]">
                  <Input
                    size="sm"
                    placeholder="$.sub"
                    aria-label={ko.editor.extractClaimAria(idx)}
                    data-extract-field={fieldMark("claim")}
                    aria-describedby={msg.claim !== null ? claimId : undefined}
                    className="font-mono"
                    value={x.claim ?? ""}
                    disabled={yamlError !== null}
                    onChange={(e) =>
                      updateDraft(idx, {
                        ...x,
                        claim: e.target.value,
                        claimShown: keepShown(x.claimShown, e.target.value),
                      })
                    }
                    onBlur={() => commitPathBlur(idx, "claim")}
                  />
                </div>
              )}
              {x.from !== "status" && !defaultOpen && (
                <button
                  type="button"
                  aria-label={ko.editor.extractDefaultAddAria(idx)}
                  className="shrink-0 px-1.5 py-0.5 text-xs text-slate-500 border border-slate-300 rounded hover:bg-slate-100 disabled:opacity-50"
                  disabled={yamlError !== null}
                  onClick={() => openDefault(idx)}
                >
                  {ko.editor.extractDefaultAdd}
                </button>
              )}
              {x.from !== "status" && defaultOpen && (
                <div className="flex min-w-0 flex-1 basis-[140px] items-center gap-1">
                  <div className="min-w-0 flex-1">
                    <Input
                      size="sm"
                      placeholder={ko.editor.extractDefaultPlaceholder}
                      aria-label={ko.editor.extractDefaultAria(idx)}
                      aria-invalid={msg.default !== null ? true : undefined}
                      aria-describedby={msg.default !== null ? alertId : undefined}
                      maxLength={EXTRACT_DEFAULT_MAX}
                      className="min-w-0"
                      value={x.default ?? ""}
                      disabled={yamlError !== null}
                      onChange={(e) =>
                        // 닫힐 칸을 붙잡아 그린 동안 적어도 뗀 뒤에 닫히지 않는다.
                        updateDraft(idx, { ...x, default: e.target.value, defaultOpen: true })
                      }
                      ref={(el) => {
                        if (el && focusDefaultIdx.current === idx) {
                          focusDefaultIdx.current = null;
                          el.focus();
                        }
                      }}
                      onBlur={() => commitDefaultBlur(idx)}
                    />
                  </div>
                  <HelpTip label={ko.editor.extractDefaultHelpAria(idx)}>
                    <span className="block">{ko.glossary.extractDefault1}</span>
                    <span className="mt-1 block">{ko.glossary.extractDefault2}</span>
                    <span className="mt-1 block">{ko.glossary.extractDefault3}</span>
                    <span className="mt-1 block">{ko.glossary.extractDefault4}</span>
                  </HelpTip>
                </div>
              )}
              {x.from === "status" && (
                <span className="text-slate-400 italic flex-1">{ko.editor.noExtraField}</span>
              )}
              <button
                type="button"
                aria-label={ko.editor.removeExtract(idx)}
                className="text-slate-500 hover:text-red-600"
                onClick={() => remove(idx)}
              >
                ×
              </button>
              {msg.default !== null && (
                <p id={alertId} role="alert" className="basis-full text-xs text-red-700">
                  {msg.default}
                </p>
              )}
              {x.from !== "status" && defaultOpen && inSetup && (
                <span className="basis-full text-xs text-amber-700">
                  {ko.editor.setupDefaultUnused}
                </span>
              )}
              {msg.path !== null && <PathWarning id={pathId} text={msg.path} />}
              {msg.claim !== null && <PathWarning id={claimId} text={msg.claim} />}
            </li>
          );
        })}
        {drafts.length === 0 && (
          <li className="text-xs text-slate-400 italic">{ko.editor.noExtracts}</li>
        )}
      </ul>
      <button
        type="button"
        className="self-start px-2 py-1 text-xs border border-slate-300 rounded hover:bg-slate-100"
        onClick={append}
      >
        {ko.common.add}
      </button>
    </div>
  );
}

function ParallelBranchEditor({
  parallelId,
  branchIndex,
  branchName,
  stepsCount,
  canRemove,
  allBranchNames,
}: {
  parallelId: string;
  branchIndex: number;
  branchName: string;
  stepsCount: number;
  canRemove: boolean;
  allBranchNames: ReadonlyArray<string>;
}) {
  const addStepInParallelBranch = useScenarioEditor((s) => s.addStepInParallelBranch);
  const setBranchName = useScenarioEditor((s) => s.setBranchName);
  const removeBranch = useScenarioEditor((s) => s.removeBranch);
  const select = useScenarioEditor((s) => s.select);
  const lock = useFlowLock(parallelId);

  // F5 onBlur-commit pattern: local draft for the branch name input.
  // Per-branch draft keyed by branchIndex — avoids cross-field one-empty no-op issue.
  const [nameDraft, setNameDraft] = useState(branchName);

  // Re-seed when the committed name changes (e.g. after a remote edit or step switch).
  useEffect(() => {
    setNameDraft(branchName);
  }, [branchName]);

  const commitName = () => {
    const trimmed = nameDraft.trim();
    if (trimmed === "") {
      // Empty name not valid; revert draft to last committed value
      setNameDraft(branchName);
      return;
    }
    if (trimmed !== branchName) {
      setBranchName(parallelId, branchIndex, trimmed);
    }
  };

  // Duplicate name: the current draft value matches another branch's committed name.
  // Zod's superRefine hard-blocks duplicate committed names; this is a visual preview
  // warning that fires when the draft (being typed / just committed) would conflict.
  // We check nameDraft against other branches' committed names (excluding this branch's
  // own index so a branch renaming to its current name doesn't self-warn).
  const isDuplicate =
    nameDraft.trim() !== "" &&
    allBranchNames.some((n, i) => i !== branchIndex && n === nameDraft.trim());

  return (
    <div className="border border-slate-200 rounded p-2 flex flex-col gap-2">
      <div className="flex items-center gap-2">
        <label className="text-xs font-semibold text-slate-600 shrink-0">
          {ko.editor.branchLabel(branchIndex + 1)}
        </label>
        <div className="flex-1 min-w-0">
          <Input
            size="sm"
            aria-label={ko.editor.branchNameAria(branchIndex)}
            value={nameDraft}
            onChange={(e) => setNameDraft(e.target.value)}
            onBlur={commitName}
          />
        </div>
        {canRemove && (
          <button
            type="button"
            aria-label={ko.editor.removeBranch(branchIndex)}
            disabled={lock !== undefined}
            title={lock}
            className={`shrink-0 text-slate-500 hover:text-red-600 text-xs border border-slate-200 rounded px-2 py-1 ${DISABLED}`}
            onClick={() => removeBranch(parallelId, branchIndex)}
          >
            ✕
          </button>
        )}
      </div>
      {isDuplicate && (
        <span role="alert" className="text-[11px] text-amber-600">
          중복된 분기 이름
        </span>
      )}
      <div className="text-xs text-slate-400 italic ml-1">
        {stepsCount} step{stepsCount !== 1 ? "s" : ""}
      </div>
      <button
        type="button"
        aria-label={ko.editor.addStepToLabel(`분기 ${branchIndex}`)}
        disabled={lock !== undefined}
        title={lock}
        className={`self-start ${ADD_BUTTON}`}
        onClick={() => {
          const id = addStepInParallelBranch(parallelId, branchIndex, "Step");
          if (id !== null) select(id);
        }}
      >
        {ko.editor.addStepInBranch}
      </button>
    </div>
  );
}

function ParallelInspector({
  step,
  onDelete,
}: {
  step: ParallelStep;
  onDelete: (target: DeleteTarget) => void;
}) {
  const addBranch = useScenarioEditor((s) => s.addBranch);
  const lock = useFlowLock(step.id);

  const allBranchNames = step.branches.map((b) => b.name);
  const canRemove = step.branches.length > 1;

  return (
    <aside aria-label={ko.editor.inspectorAria} className="flex flex-col gap-4 text-sm">
      <header className="flex items-center justify-between">
        <h3 className="font-semibold text-slate-700">{ko.editor.parallelPanelTitle}</h3>
        <div className="flex gap-1">
          <MoveButtons stepId={step.id} />
          <DeleteStepButton stepId={step.id} title={ko.editor.deleteParallel} onDelete={onDelete} />
        </div>
      </header>

      <FlowStrip step={step} />

      <StepNameField stepId={step.id} name={step.name} />

      <div className="flex flex-col gap-2">
        <div className="text-xs font-semibold text-slate-600">{ko.editor.branchesLabel}</div>
        {step.branches.map((branch, i) => (
          <ParallelBranchEditor
            key={i}
            parallelId={step.id}
            branchIndex={i}
            branchName={branch.name}
            stepsCount={branch.steps.length}
            canRemove={canRemove}
            allBranchNames={allBranchNames}
          />
        ))}
        <button
          type="button"
          disabled={lock !== undefined}
          title={lock}
          className={`self-start ${ADD_BUTTON}`}
          onClick={() => addBranch(step.id)}
        >
          {ko.editor.addBranch}
        </button>
      </div>
    </aside>
  );
}

function ChildStepButton({ step, onClick }: { step: Step; onClick: () => void }) {
  const meta =
    step.type === "http"
      ? `${step.request.method} ${step.request.url}`
      : step.type === "loop"
        ? step.while !== undefined
          ? loopCountLabel(step)
          : `loop ×${step.repeat ?? 1}`
        : step.type === "parallel"
          ? `parallel ×${step.branches.length}`
          : "if";
  return (
    <button
      type="button"
      title={`${step.name} — ${meta}`}
      className="block w-full truncate text-left px-2 py-1 text-xs border border-slate-200 rounded hover:bg-slate-100"
      onClick={onClick}
    >
      <span className="font-medium">{step.name}</span>{" "}
      <span className="font-mono text-slate-500">{meta}</span>
    </button>
  );
}

function LoopInspector({
  step,
  topLevel,
  onDelete,
}: {
  step: LoopStep;
  topLevel: boolean;
  onDelete: (target: DeleteTarget) => void;
}) {
  const setLoopRepeat = useScenarioEditor((s) => s.setLoopRepeat);
  const select = useScenarioEditor((s) => s.select);
  const addStepInLoop = useScenarioEditor((s) => s.addStepInLoop);
  const addIfInLoop = useScenarioEditor((s) => s.addIfInLoop);
  const lock = useFlowLock(step.id);

  // Numeric draft + commit-on-blur (F5 pattern): local state echoes every
  // keystroke; the model is only updated when a valid integer is committed.
  const hasWhile = step.while !== undefined;
  const repeatText = step.repeat === undefined ? (hasWhile ? "" : "1") : String(step.repeat);
  const [repeatDraft, setRepeatDraft] = useState(repeatText);

  useEffect(() => {
    setRepeatDraft(repeatText);
  }, [step.id, step.repeat, repeatText]);

  const setLoopWhile = useScenarioEditor((s) => s.setLoopWhile);
  const defaultThink = useScenarioEditor((s) => s.model?.default_think_time);
  const warn = useMemo(() => loopWarnings(step, defaultThink), [step, defaultThink]);
  const hasWarn = warn.noThink || warn.thinkNotKept || warn.retryOnFailure;
  const setLoopKeepThink = useScenarioEditor((s) => s.setLoopKeepThink);
  const [condOpen, setCondOpen] = useState(hasWhile);
  useEffect(() => {
    setCondOpen(step.while !== undefined);
  }, [step.id]); // eslint-disable-line react-hooks/exhaustive-deps

  const commitRepeat = (e: FocusEvent<HTMLInputElement>) => {
    // 브라우저 number 입력은 잘못된 글자(`1e`, `-`, `abc`)도 value === ""로 보고한다 — 빈 칸(무제한)과 구분.
    if (e.currentTarget.validity.badInput) {
      setRepeatDraft(repeatText);
      return;
    }
    // 조건 있을 때만 빈 값 = 무제한(undefined). 조건 없는 loop은 repeat이 필수라 되돌린다.
    if (repeatDraft.trim() === "" && hasWhile) {
      setLoopRepeat(step.id, undefined);
      return;
    }
    const n = Number(repeatDraft);
    if (repeatDraft.trim() !== "" && Number.isInteger(n) && n >= 1) setLoopRepeat(step.id, n);
    else setRepeatDraft(repeatText);
  };

  return (
    <aside aria-label={ko.editor.inspectorAria} className="flex flex-col gap-4 text-sm">
      <header className="flex items-center justify-between">
        <h3 className="font-semibold text-slate-700">{ko.editor.loopPanelTitle}</h3>
        <div className="flex gap-1">
          <MoveButtons stepId={step.id} />
          <DeleteStepButton stepId={step.id} title={ko.editor.deleteLoop} onDelete={onDelete} />
        </div>
      </header>

      <FlowStrip step={step} />

      <StepNameField stepId={step.id} name={step.name} />

      <Field label={hasWhile ? ko.editor.fieldRepeatMax : ko.editor.fieldRepeat}>
        <div className="w-24">
          <Input
            numeric
            type="number"
            min={1}
            aria-label={hasWhile ? ko.editor.fieldRepeatMax : ko.editor.fieldRepeat}
            value={repeatDraft}
            onChange={(e) => setRepeatDraft(e.target.value)}
            onBlur={commitRepeat}
          />
        </div>
        {hasWhile && step.repeat === undefined && (
          <p className="mt-1 text-xs text-slate-500">{ko.editor.loopRepeatUnlimitedHint}</p>
        )}
      </Field>

      <Section
        variant="card"
        collapsible
        title={ko.editor.loopCondSection}
        hint={hasWhile ? ko.editor.sectionSetHint : null}
        open={condOpen}
        onToggle={() => setCondOpen((o) => !o)}
      >
        {step.while === undefined ? (
          <>
            <p className="text-xs text-slate-500">{ko.editor.loopCondIntro}</p>
            <button
              type="button"
              className="self-start px-2 py-1 text-xs border border-slate-300 rounded hover:bg-slate-100"
              onClick={() => {
                setLoopWhile(step.id, { left: "", op: "eq", right: "" });
                setCondOpen(true);
              }}
            >
              {ko.editor.loopCondAdd}
            </button>
          </>
        ) : (
          <>
            <ConditionEditor cond={step.while} onCommit={(c) => setLoopWhile(step.id, c)} />
            {hasWarn && (
              <Callout variant="warn" role="note">
                <ul className="flex flex-col gap-1">
                  {warn.noThink && <li>{ko.editor.loopWarnNoThink}</li>}
                  {warn.thinkNotKept && <li>{ko.editor.loopWarnThinkNotKept}</li>}
                  {warn.retryOnFailure && <li>{ko.editor.loopWarnRetryOnFailure}</li>}
                  {warn.unlimited && <li>{ko.editor.loopWarnUnlimitedSuffix}</li>}
                </ul>
              </Callout>
            )}
            <div className="flex items-center gap-1">
              <label className="flex items-center gap-1.5 text-xs text-slate-700">
                <input
                  type="checkbox"
                  checked={step.keep_think !== false}
                  onChange={(e) => setLoopKeepThink(step.id, e.target.checked)}
                />
                {ko.editor.loopKeepThink}
              </label>
              <HelpTip label={ko.editor.loopKeepThinkHelpLabel}>
                <span className="block">{ko.editor.loopKeepThinkHelp}</span>
              </HelpTip>
            </div>
            <p className="text-xs text-slate-500">{ko.editor.loopLenientExtractHelp}</p>
            <button
              type="button"
              className="self-start px-2 py-1 text-xs border border-slate-300 rounded hover:bg-slate-100"
              onClick={() => setLoopWhile(step.id, undefined)}
            >
              {ko.editor.loopCondRemove}
            </button>
          </>
        )}
      </Section>

      <div>
        <div className="text-xs font-semibold text-slate-600 mb-1">{ko.editor.bodyStepsLabel}</div>
        <ul className="flex flex-col gap-1">
          {step.do.map((c) => (
            <li key={c.id}>
              <ChildStepButton step={c} onClick={() => select(c.id)} />
            </li>
          ))}
          {step.do.length === 0 && (
            <li className="text-xs text-slate-400 italic">{ko.editor.noSteps}</li>
          )}
        </ul>
        <div className="flex gap-2 mt-1">
          <button
            type="button"
            aria-label={ko.editor.addStepToLoopBody}
            disabled={lock !== undefined}
            title={lock}
            className={ADD_BUTTON}
            onClick={() => {
              const id = addStepInLoop(step.id, "Step");
              if (id !== null) select(id);
            }}
          >
            {ko.editor.addStep}
          </button>
          {topLevel && (
            <button
              type="button"
              aria-label={ko.editor.addIfToLoopBody}
              disabled={lock !== undefined}
              title={lock}
              className={ADD_BUTTON}
              onClick={() => {
                const id = addIfInLoop(step.id, "If");
                if (id !== null) select(id);
              }}
            >
              {ko.editor.addIfToLoopBody}
            </button>
          )}
        </div>
      </div>
    </aside>
  );
}

function ConditionEditor({
  cond,
  onCommit,
}: {
  cond: Condition;
  onCommit: (c: Condition) => void;
}) {
  // Local draft tree (ExtractEditor pattern): text inputs update the draft and
  // commit on blur; structural changes update + commit immediately.
  const [draft, setDraft] = useState<Condition>(cond);
  const draftRef = useRef(draft);
  draftRef.current = draft;

  // Re-seed the draft when the committed cond changes. A self-commit re-parses the
  // model, so cond is a new-but-structurally-equal object and this re-fires harmlessly;
  // its real purpose is resetting the draft when the user switches to a different step/elif.
  useEffect(() => {
    setDraft(cond);
  }, [cond]);

  const editLocal = (path: number[], sub: Condition) => setDraft((d) => setAtPath(d, path, sub));
  const editCommit = (path: number[], sub: Condition) => {
    const next = setAtPath(draftRef.current, path, sub);
    setDraft(next);
    onCommit(next);
  };
  const removeChild = (path: number[]) => {
    const next = removeAtPath(draftRef.current, path);
    setDraft(next);
    onCommit(next);
  };
  const commitText = () => onCommit(draftRef.current);
  const model = useScenarioEditor((s) => s.model);
  const knownVars = useMemo(() => knownVarNames(model), [model]);

  const isGroup = "all" in draft || "any" in draft;

  return (
    <div className="flex flex-col gap-2">
      <ConditionNode
        value={draft}
        path={[]}
        editLocal={editLocal}
        editCommit={editCommit}
        removeChild={removeChild}
        commitText={commitText}
        knownVars={knownVars}
      />
      {!isGroup && (
        <button
          type="button"
          className="self-start px-2 py-1 text-xs border border-slate-300 rounded hover:bg-slate-100"
          onClick={() => {
            const next: Condition = { all: [draftRef.current] };
            setDraft(next);
            onCommit(next);
          }}
        >
          {ko.editor.wrapInGroup}
        </button>
      )}
    </div>
  );
}

function ConditionNode({
  value,
  path,
  editLocal,
  editCommit,
  removeChild,
  commitText,
  knownVars,
}: {
  value: Condition;
  path: number[];
  editLocal: (path: number[], sub: Condition) => void;
  editCommit: (path: number[], sub: Condition) => void;
  removeChild: (path: number[]) => void;
  commitText: () => void;
  knownVars: ReadonlySet<string>;
}) {
  if ("all" in value || "any" in value) {
    const kind: "all" | "any" = "all" in value ? "all" : "any";
    const children = "all" in value ? value.all : (value as { any: Condition[] }).any;
    const wrap = (next: Condition[]): Condition => (kind === "all" ? { all: next } : { any: next });
    return (
      <div className="flex flex-col gap-2 border-l-2 border-accent-200 pl-2">
        <div className="w-32">
          <Select
            size="sm"
            aria-label={ko.editor.condGroupKindAria}
            value={kind}
            onChange={(e) => {
              const k = e.target.value as "all" | "any";
              editCommit(path, (k === "all" ? { all: children } : { any: children }) as Condition);
            }}
          >
            <option value="all">{ko.editor.condAll}</option>
            <option value="any">{ko.editor.condAny}</option>
          </Select>
        </div>
        {children.map((c, i) => (
          <div key={i} className="flex gap-1 items-start">
            <ConditionNode
              value={c}
              path={[...path, i]}
              editLocal={editLocal}
              editCommit={editCommit}
              removeChild={removeChild}
              commitText={commitText}
              knownVars={knownVars}
            />
            {/* Only offer removal when >1 child: a group must never reach zero
                children (engine reads empty `all` as vacuous-true / empty `any`
                as false), so a 1-child group has no removable child. */}
            {children.length > 1 && (
              <button
                type="button"
                aria-label={ko.editor.removeCondition}
                className="text-slate-500 hover:text-red-600 shrink-0"
                onClick={() => removeChild([...path, i])}
              >
                ×
              </button>
            )}
          </div>
        ))}
        <div className="flex gap-2">
          <button
            type="button"
            className="px-2 py-1 text-xs border border-slate-300 rounded hover:bg-slate-100"
            onClick={() => editCommit(path, wrap([...children, NEW_LEAF()]))}
          >
            {ko.editor.addCondition}
          </button>
          <button
            type="button"
            className="px-2 py-1 text-xs border border-slate-300 rounded hover:bg-slate-100"
            onClick={() =>
              editCommit(path, wrap([...children, { all: [NEW_LEAF()] } as Condition]))
            }
          >
            {ko.editor.addGroup}
          </button>
        </div>
      </div>
    );
  }

  const leaf = value as { left: string; op: CompareOp; right?: string };
  const noRight = leaf.op === "exists" || leaf.op === "empty";
  const regexBad = leaf.op === "matches" && !isValidRegex(leaf.right ?? "");
  // {{ }} 없이 변수명만 쓴 칸 — 엔진은 글자 그대로 비교하므로 안내 + 한 번에 고치기.
  const bareLeft = bareVarMatch(leaf.left, knownVars);
  const bareRight = noRight ? null : bareVarMatch(leaf.right ?? "", knownVars);
  const bareHints: { side: string; name: string; fix: Condition }[] = [];
  if (bareLeft)
    bareHints.push({
      side: ko.editor.condLeftPlaceholder,
      name: bareLeft,
      fix: { ...leaf, left: `{{${bareLeft}}}` },
    });
  if (bareRight)
    bareHints.push({
      side: ko.editor.condRightPlaceholder,
      name: bareRight,
      fix: { ...leaf, right: `{{${bareRight}}}` },
    });
  return (
    <div className="flex flex-col gap-1">
      <div className="flex flex-wrap gap-1 items-center">
        <div className="w-28 min-w-0">
          <Input
            size="sm"
            className="min-w-0 font-mono"
            aria-label={ko.editor.condLeftAria}
            placeholder={ko.editor.condLeftPlaceholder}
            value={leaf.left}
            onChange={(e) => editLocal(path, { ...leaf, left: e.target.value })}
            onBlur={commitText}
          />
        </div>
        <div className="w-fit">
          <Select
            size="sm"
            aria-label={ko.editor.condOpAria}
            value={leaf.op}
            onChange={(e) => {
              const op = e.target.value as CompareOp;
              const next: Condition =
                op === "exists" || op === "empty"
                  ? { left: leaf.left, op }
                  : { left: leaf.left, op, right: leaf.right ?? "" };
              editCommit(path, next);
            }}
          >
            {OPS.map((o) => (
              <option key={o} value={o}>
                {o}
              </option>
            ))}
          </Select>
        </div>
        {!noRight && (
          <div className="w-28 min-w-0">
            <Input
              size="sm"
              className="min-w-0 font-mono"
              aria-label={ko.editor.condRightAria}
              placeholder={ko.editor.condRightPlaceholder}
              value={leaf.right ?? ""}
              onChange={(e) => editLocal(path, { ...leaf, right: e.target.value })}
              onBlur={commitText}
            />
          </div>
        )}
      </div>
      {regexBad && <span className="text-[11px] text-amber-600">⚠ invalid regex</span>}
      {bareHints.map((h) => (
        <div key={h.side} className="flex flex-wrap items-center gap-x-2 gap-y-1 text-[11px]">
          <span className="min-w-0 break-words text-amber-700">
            {ko.editor.condBareVarHint(h.name)}
          </span>
          <button
            type="button"
            aria-label={ko.editor.condBareVarFixAria(h.side, h.name)}
            className="shrink-0 rounded border border-slate-300 px-1.5 py-0.5 text-slate-700 hover:bg-slate-100"
            onClick={() => editCommit(path, h.fix)}
          >
            {ko.editor.condBareVarFix}
          </button>
        </div>
      ))}
    </div>
  );
}

function BranchPanel({
  label,
  branch,
  steps,
  ifId,
  loopAllowed,
}: {
  label: string;
  branch: BranchSel;
  steps: ReadonlyArray<Step>;
  ifId: string;
  loopAllowed: boolean;
}) {
  const addStepInBranch = useScenarioEditor((s) => s.addStepInBranch);
  const addLoopInBranch = useScenarioEditor((s) => s.addLoopInBranch);
  const select = useScenarioEditor((s) => s.select);
  const lock = useFlowLock(ifId);
  return (
    <div>
      <div className="text-xs font-semibold text-slate-600 mb-1">{label}</div>
      <ul className="flex flex-col gap-1">
        {steps.map((c) => (
          <li key={c.id}>
            <ChildStepButton step={c} onClick={() => select(c.id)} />
          </li>
        ))}
        {steps.length === 0 && (
          <li className="text-xs text-slate-400 italic">{ko.editor.noSteps}</li>
        )}
      </ul>
      <div className="flex gap-2 mt-1">
        <button
          type="button"
          aria-label={ko.editor.addStepToLabel(label)}
          disabled={lock !== undefined}
          title={lock}
          className={ADD_BUTTON}
          onClick={() => {
            const id = addStepInBranch(ifId, branch, "Step");
            if (id !== null) select(id);
          }}
        >
          {ko.editor.addStep}
        </button>
        {loopAllowed && (
          <button
            type="button"
            aria-label={ko.editor.addLoopToLabel(label)}
            disabled={lock !== undefined}
            title={lock}
            className={ADD_BUTTON}
            onClick={() => {
              const id = addLoopInBranch(ifId, branch, "Loop");
              if (id !== null) select(id);
            }}
          >
            {ko.editor.addLoopInBranch}
          </button>
        )}
      </div>
    </div>
  );
}

function IfInspector({
  step,
  topLevel,
  onDelete,
}: {
  step: IfStep;
  topLevel: boolean;
  onDelete: (target: DeleteTarget) => void;
}) {
  const setIfCond = useScenarioEditor((s) => s.setIfCond);
  const setElifCond = useScenarioEditor((s) => s.setElifCond);
  const addElif = useScenarioEditor((s) => s.addElif);
  const removeElif = useScenarioEditor((s) => s.removeElif);
  const lock = useFlowLock(step.id);

  return (
    <aside aria-label={ko.editor.inspectorAria} className="flex flex-col gap-4 text-sm">
      <header className="flex items-center justify-between">
        <h3 className="font-semibold text-slate-700">{ko.editor.ifPanelTitle}</h3>
        <div className="flex gap-1">
          <MoveButtons stepId={step.id} />
          <DeleteStepButton stepId={step.id} title={ko.editor.deleteIf} onDelete={onDelete} />
        </div>
      </header>

      <FlowStrip step={step} />

      <StepNameField stepId={step.id} name={step.name} />

      <Section
        variant="card"
        title={ko.editor.conditionLegend}
        aria-label={ko.editor.conditionLegend}
      >
        <ConditionEditor cond={step.cond} onCommit={(c) => setIfCond(step.id, c)} />
      </Section>

      <BranchPanel
        label={ko.editor.condThen}
        branch={{ kind: "then" }}
        steps={step.then}
        ifId={step.id}
        loopAllowed={topLevel}
      />

      {step.elif.map((e, i) => (
        <fieldset
          key={i}
          className="flex flex-col gap-2 min-w-0 border border-slate-200 rounded p-3"
        >
          <legend className="px-1 text-xs font-semibold text-slate-600 flex items-center gap-2">
            <span>{ko.editor.elifLabel(i + 1)}</span>
            <button
              type="button"
              aria-label={ko.editor.removeElif(i + 1)}
              disabled={lock !== undefined}
              title={lock}
              className={`text-slate-500 hover:text-red-600 ${DISABLED}`}
              onClick={() => removeElif(step.id, i)}
            >
              ×
            </button>
          </legend>
          <ConditionEditor cond={e.cond} onCommit={(c) => setElifCond(step.id, i, c)} />
          <BranchPanel
            label={ko.editor.elifLabel(i + 1)}
            branch={{ kind: "elif", index: i }}
            steps={e.then}
            ifId={step.id}
            loopAllowed={topLevel}
          />
        </fieldset>
      ))}

      <button
        type="button"
        disabled={lock !== undefined}
        title={lock}
        className={`self-start ${ADD_BUTTON}`}
        onClick={() => addElif(step.id)}
      >
        {ko.editor.addElif}
      </button>

      <BranchPanel
        label={ko.editor.condElse}
        branch={{ kind: "else" }}
        steps={step.else}
        ifId={step.id}
        loopAllowed={topLevel}
      />
    </aside>
  );
}
