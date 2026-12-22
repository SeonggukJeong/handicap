import { useEffect, useMemo, useRef, useState } from "react";
import { previewCheck, newPanel } from "../../api/monitors";
import type {
  CheckGroup,
  Condition,
  DisplayItem,
  PanelConfig,
  PreviewResult as Preview,
} from "../../api/monitors";
import type { Scenario } from "../../api/schemas";
import type { EnvironmentSummary } from "../../api/environments";
import { Button } from "../Button";
import { Callout } from "../ui/Callout";
import { Field } from "../ui/Field";
import { Input } from "../ui/Input";
import { Select } from "../ui/Select";
import { ko } from "../../i18n/ko";
import { ScenarioOptions } from "../scenario-groups/ScenarioOptions";
import { loopJudgeMeta } from "../../scenario/loopJudgeMeta";
import { parseScenarioDoc } from "../../scenario/yamlDoc";
import { allSteps, findMix, flattenHttpSteps, setupSteps } from "../../scenario/model";
import { SetupBadge } from "../scenario/SetupBadge";
import { PreviewResult } from "./PreviewResult";
import { ConditionRow } from "./ConditionRow";
import { conditionSummary, targetLabel } from "../../monitor/conditions";
import { panelSummary } from "../../monitor/panelSummary";
import { setPanelStep, withMirror, type StepOption } from "../../monitor/groups";

const MAX_THRESHOLDS = 5;
const THRESHOLD_COLORS = ["#f59e0b", "#ef4444", "#a855f7", "#3b82f6", "#14b8a6"];

type Props = {
  panel: PanelConfig;
  index: number;
  scenarios: Scenario[];
  environments: EnvironmentSummary[];
  scenarioError: boolean;
  canRemove: boolean;
  expanded: boolean;
  /** Server/client validation reason for this panel; shown in the header. */
  error?: string;
  onToggle: () => void;
  onChange: (next: PanelConfig) => void;
  onRemove: () => void;
  /** Set for a panel inside a check group: the panel watches one step of the group's run. */
  group?: CheckGroup;
  /** The group scenario's http steps (only used with `group`). */
  stepOptions?: StepOption[];
  /** A solo panel on a board that also has groups (summary gets the solo prefix/suffix). */
  solo?: boolean;
};

const toNum = (v: string): number => (v === "" ? 0 : Number(v));

/** Number of advanced settings that differ from a fresh panel's defaults. A step panel's
 *  latency source is always its step, so it is not counted there. */
function advancedCount(p: PanelConfig, stepPanel: boolean): number {
  const d = newPanel();
  let n = 0;
  if (p.timeout_seconds !== d.timeout_seconds) n++;
  if (!stepPanel && p.latency_source.kind !== "total") n++;
  if (p.bar_count !== d.bar_count) n++;
  if (p.graph_max_ms !== d.graph_max_ms) n++;
  return n;
}

/** Collapsed-header summary of a step panel; the IF-branch hint is set off in violet (mockup 01). */
function StepSummary({
  panel,
  stepName,
  branchHint,
}: {
  panel: PanelConfig;
  stepName: string;
  branchHint: string | null;
}) {
  const full = panelSummary(panel, undefined, { stepName });
  const head = ko.monitor.summaryStep(stepName);
  return (
    <span className="min-w-0 truncate text-xs text-slate-500">
      {head}
      {branchHint !== null && (
        <>
          {" "}
          <span className="text-violet-600">{ko.monitor.stepBranchHint(branchHint)}</span>
        </>
      )}
      {full.slice(head.length)}
    </span>
  );
}

export function PanelEditor({
  panel,
  index,
  scenarios,
  environments,
  scenarioError,
  canRemove,
  expanded,
  error,
  onToggle,
  onChange,
  onRemove,
  group,
  stepOptions = [],
  solo = false,
}: Props) {
  const pid = panel.id;
  const [advOpen, setAdvOpen] = useState(false);
  const [condOpen, setCondOpen] = useState(panel.conditions.length > 0);
  const [dispOpen, setDispOpen] = useState(panel.display_items.length > 0);
  const [editingCond, setEditingCond] = useState<number | null>(null);
  const [previewing, setPreviewing] = useState(false);
  const [preview, setPreview] = useState<Preview | null>(null);
  const [previewErr, setPreviewErr] = useState<string | null>(null);
  const [localScenarioErr, setLocalScenarioErr] = useState(false);
  // Bumped whenever the preview's inputs (scenario/environment) change or a new preview
  // starts, so a stale result — whose step ids/values belong to the old scenario — is dropped.
  const previewSeq = useRef(0);

  const scenario = scenarios.find((s) => s.id === (group?.scenario_id ?? panel.scenario_id));
  const steps = useMemo(() => {
    if (!scenario) return [];
    const parsed = parseScenarioDoc(scenario.yaml);
    if ("error" in parsed) return [];
    return flattenHttpSteps(parsed.model.steps);
  }, [scenario]);
  const loopMeta = useMemo(() => {
    if (!scenario) return {};
    const parsed = parseScenarioDoc(scenario.yaml);
    if ("error" in parsed) return {};
    return loopJudgeMeta(parsed.model);
  }, [scenario]);
  const namedSteps = useMemo(() => {
    if (!scenario) return [];
    const parsed = parseScenarioDoc(scenario.yaml);
    if ("error" in parsed) return [];
    return flattenHttpSteps(allSteps(parsed.model));
  }, [scenario]);
  const setupIds = useMemo(() => {
    if (!scenario) return new Set<string>();
    const parsed = parseScenarioDoc(scenario.yaml);
    if ("error" in parsed) return new Set<string>();
    return new Set(setupSteps(parsed.model).map((s) => s.id));
  }, [scenario]);
  const hasMix = useMemo(() => {
    if (!scenario) return false;
    const parsed = parseScenarioDoc(scenario.yaml);
    return !("error" in parsed) && findMix(parsed.model.steps) !== null;
  }, [scenario]);
  const stepNames = useMemo(
    () => Object.fromEntries(namedSteps.map((s) => [s.id, s.name])) as Record<string, string>,
    [namedSteps],
  );

  const set = (patch: Partial<PanelConfig>) => onChange({ ...panel, ...patch });
  const advN = advancedCount(panel, group !== undefined);
  const stepOpt = group ? stepOptions.find((o) => o.id === panel.step_id) : undefined;
  // The group's scenario no longer has this panel's step: warn, but never block saving.
  const stepMissing = group !== undefined && !!panel.step_id && !!scenario && !stepOpt;
  const stepLabel = (o: StepOption) =>
    o.branchHint === null ? o.name : `${o.name} ${ko.monitor.stepBranchHint(o.branchHint)}`;
  const latencyValue =
    panel.latency_source.kind === "step" ? `step:${panel.latency_source.step_id}` : "total";
  const stepGone =
    panel.latency_source.kind === "step" &&
    !steps.some((s) => s.id === (panel.latency_source as { step_id: string }).step_id);

  const setThreshold = (i: number, patch: Partial<{ ms: number; color: string }>) =>
    set({ thresholds: panel.thresholds.map((t, k) => (k === i ? { ...t, ...patch } : t)) });
  const addThreshold = () => {
    const last = panel.thresholds[panel.thresholds.length - 1];
    set({
      thresholds: [
        ...panel.thresholds,
        {
          ms: last ? last.ms + 1000 : 1000,
          color: THRESHOLD_COLORS[panel.thresholds.length % THRESHOLD_COLORS.length],
        },
      ],
    });
  };

  const clearPreview = () => {
    previewSeq.current++;
    setPreview(null);
    setPreviewErr(null);
    setPreviewing(false);
  };

  // A step panel's preview inputs live on its group: changing them drops a stale result.
  const groupScenario = group?.scenario_id;
  const groupEnv = group?.environment_id;
  useEffect(() => {
    if (groupScenario !== undefined) clearPreview();
  }, [groupScenario, groupEnv]);

  const runPreview = async () => {
    clearPreview();
    if (group) {
      // Group inputs are edited in the box above; say what is missing here instead.
      if (!group.scenario_id) {
        setPreviewErr(ko.monitor.scenarioRequired);
        return;
      }
      if (!panel.step_id) {
        setPreviewErr(ko.monitor.stepRequired);
        return;
      }
    } else if (!panel.scenario_id) {
      setLocalScenarioErr(true);
      return;
    }
    setLocalScenarioErr(false);
    const seq = previewSeq.current;
    setPreviewing(true);
    try {
      // A step panel is previewed alone: the group's scenario/env/interval mirrored in,
      // group_id omitted, step_id kept (the server runs it as a one-panel group).
      const base = group ? withMirror(panel, group) : panel;
      // The server requires a 1–40 char title; a blank form title must not fail the preview.
      const payload = base.title.trim() ? base : { ...base, title: ko.monitor.preview };
      const res = await previewCheck(payload);
      if (seq === previewSeq.current) setPreview(res);
    } catch (e) {
      if (seq === previewSeq.current) setPreviewErr((e as Error).message);
    } finally {
      if (seq === previewSeq.current) setPreviewing(false);
    }
  };

  const setCondAt = (i: number, c: Condition) =>
    set({ conditions: panel.conditions.map((x, k) => (k === i ? c : x)) });

  // A step panel's conditions/display values always target its own step.
  const ownStep = group ? panel.step_id : undefined;

  const addCondition = (c: Condition) => {
    set({ conditions: [...panel.conditions, ownStep ? { ...c, step_id: ownStep } : c] });
    setCondOpen(true);
  };

  const addDisplay = (d: DisplayItem) => {
    set({ display_items: [...panel.display_items, ownStep ? { ...d, step_id: ownStep } : d] });
    setDispOpen(true);
  };
  const swapDisplay = () => set({ display_items: [...panel.display_items].reverse() });

  const showScenarioErr = (scenarioError || localScenarioErr) && !panel.scenario_id;

  return (
    <section
      id={`panel-${panel.id}`}
      aria-label={`${ko.monitor.panels} ${index + 1}`}
      className={`rounded-md border bg-white ${expanded ? "p-4" : "px-4 py-2"} ${
        error ? "border-red-500" : expanded ? "border-accent-500" : "border-slate-200"
      }`}
    >
      <div className={`flex items-center justify-between gap-2 ${expanded ? "mb-3" : ""}`}>
        <button
          type="button"
          aria-expanded={expanded}
          onClick={onToggle}
          className="flex min-w-0 flex-1 items-baseline gap-2 text-left text-sm"
        >
          <span className="shrink-0 whitespace-nowrap font-semibold text-slate-700">
            {expanded ? "▾" : "▸"} {ko.monitor.panels} {index + 1}
          </span>
          <span className="truncate font-medium text-slate-900">
            {panel.title.trim() || ko.monitor.noTitle}
          </span>
          {error ? (
            <span className="min-w-0 truncate text-xs font-medium text-red-700">{`⚠ ${error}`}</span>
          ) : group ? (
            <>
              <StepSummary
                panel={panel}
                stepName={stepOpt?.name ?? ko.monitor.noValue}
                branchHint={stepOpt?.branchHint ?? null}
              />
              {stepMissing && (
                <span className="shrink-0 text-xs text-amber-700">{ko.monitor.condStepGone}</span>
              )}
            </>
          ) : (
            <span className="min-w-0 truncate text-xs text-slate-500">
              {panelSummary(panel, scenario?.name, { solo })}
            </span>
          )}
        </button>
        {expanded && canRemove && (
          <Button variant="secondary" type="button" onClick={onRemove}>
            {ko.monitor.removePanel}
          </Button>
        )}
      </div>

      <div hidden={!expanded}>
        {hasMix && (
          <Callout variant="warn" className="mb-3">
            {ko.monitor.mixScenarioNote}
          </Callout>
        )}
        <div className="grid gap-x-4 sm:grid-cols-2">
          <Field label={ko.monitor.panelTitle} htmlFor={`${pid}-title`}>
            <Input
              id={`${pid}-title`}
              value={panel.title}
              onChange={(e) => set({ title: e.target.value })}
            />
          </Field>
          {group ? (
            <Field label={ko.monitor.stepPick} htmlFor={`${pid}-step`}>
              <Select
                id={`${pid}-step`}
                value={panel.step_id ?? ""}
                aria-describedby={stepMissing ? `${pid}-step-missing` : undefined}
                onChange={(e) => {
                  if (e.target.value === "") return;
                  clearPreview();
                  onChange(setPanelStep(panel, e.target.value));
                }}
              >
                {!panel.step_id && <option value="">{ko.monitor.noValue}</option>}
                {stepMissing && panel.step_id && (
                  <option value={panel.step_id}>{panel.step_id}</option>
                )}
                {stepOptions.map((o) => (
                  <option key={o.id} value={o.id}>
                    {stepLabel(o)}
                  </option>
                ))}
              </Select>
              {stepMissing && (
                <p id={`${pid}-step-missing`} className="mt-1 text-xs text-amber-700">
                  {ko.monitor.stepMissingInScenario}
                </p>
              )}
            </Field>
          ) : (
            <>
              <Field label={ko.monitor.interval} htmlFor={`${pid}-interval`}>
                <Input
                  id={`${pid}-interval`}
                  type="number"
                  numeric
                  min={1}
                  max={3600}
                  value={panel.interval_seconds}
                  onChange={(e) => set({ interval_seconds: toNum(e.target.value) })}
                />
              </Field>
              <Field
                label={ko.monitor.scenario}
                htmlFor={`${pid}-scenario`}
                error={showScenarioErr ? ko.monitor.scenarioRequired : undefined}
                errorId={`${pid}-scenario-err`}
              >
                <Select
                  id={`${pid}-scenario`}
                  value={panel.scenario_id}
                  aria-invalid={showScenarioErr || undefined}
                  aria-describedby={showScenarioErr ? `${pid}-scenario-err` : undefined}
                  onChange={(e) => {
                    clearPreview();
                    set({ scenario_id: e.target.value, latency_source: { kind: "total" } });
                  }}
                >
                  <option value="">{ko.monitor.noValue}</option>
                  <ScenarioOptions scenarios={scenarios} />
                </Select>
              </Field>
              <Field label={ko.monitor.environment} htmlFor={`${pid}-env`}>
                <Select
                  id={`${pid}-env`}
                  value={panel.environment_id ?? ""}
                  onChange={(e) => {
                    clearPreview();
                    set({ environment_id: e.target.value === "" ? null : e.target.value });
                  }}
                >
                  <option value="">{ko.monitor.environmentNone}</option>
                  {environments.map((e) => (
                    <option key={e.id} value={e.id}>
                      {e.name}
                    </option>
                  ))}
                </Select>
              </Field>
            </>
          )}
        </div>

        <fieldset className="mb-3 min-w-0">
          <legend className="mb-1 text-sm text-slate-700">{ko.monitor.thresholds}</legend>
          <ul className="flex flex-col gap-2">
            {panel.thresholds.map((t, i) => (
              <li key={i} className="flex items-center gap-2">
                <div className="w-32">
                  <Input
                    aria-label={`${ko.monitor.thresholds} ${i + 1} ${ko.monitor.thresholdMs}`}
                    type="number"
                    numeric
                    min={1}
                    value={t.ms}
                    onChange={(e) => setThreshold(i, { ms: toNum(e.target.value) })}
                  />
                </div>
                <span className="text-sm text-slate-500">{ko.monitor.thresholdMs}</span>
                <input
                  type="color"
                  aria-label={`${ko.monitor.thresholds} ${i + 1}`}
                  value={t.color}
                  onChange={(e) => setThreshold(i, { color: e.target.value })}
                  className="h-8 w-10 cursor-pointer rounded border border-slate-300 bg-white p-0.5"
                />
                <Button
                  variant="secondary"
                  type="button"
                  aria-label={`${ko.monitor.thresholds} ${i + 1} ${ko.monitor.removeThreshold}`}
                  onClick={() => set({ thresholds: panel.thresholds.filter((_, k) => k !== i) })}
                >
                  {ko.monitor.removeThreshold}
                </Button>
              </li>
            ))}
          </ul>
          <div className="mt-2">
            <Button
              variant="secondary"
              type="button"
              disabled={panel.thresholds.length >= MAX_THRESHOLDS}
              onClick={addThreshold}
            >
              {ko.monitor.addThreshold}
            </Button>
          </div>
        </fieldset>

        <fieldset className="mb-3 min-w-0">
          <legend className="flex items-center gap-2 text-sm font-semibold text-slate-700">
            <button
              type="button"
              aria-expanded={advOpen}
              onClick={() => setAdvOpen((v) => !v)}
              className="hover:underline"
            >
              {advOpen ? "▾" : "▸"} {ko.monitor.advanced}
            </button>
            {!advOpen && advN > 0 && (
              <span className="text-xs font-normal text-slate-500">
                {ko.monitor.advancedSet(advN)}
              </span>
            )}
          </legend>
          {advOpen && (
            <div className="mt-2 grid gap-x-4 sm:grid-cols-2">
              <Field label={ko.monitor.timeout} htmlFor={`${pid}-timeout`}>
                <Input
                  id={`${pid}-timeout`}
                  type="number"
                  numeric
                  min={1}
                  max={30}
                  value={panel.timeout_seconds}
                  onChange={(e) => set({ timeout_seconds: toNum(e.target.value) })}
                />
              </Field>
              {!group && (
                <Field label={ko.monitor.latencySource} htmlFor={`${pid}-latency`}>
                  <Select
                    id={`${pid}-latency`}
                    value={latencyValue}
                    onChange={(e) => {
                      const v = e.target.value;
                      set({
                        latency_source:
                          v === "total" ? { kind: "total" } : { kind: "step", step_id: v.slice(5) },
                      });
                    }}
                  >
                    <option value="total">{ko.monitor.latencyTotal}</option>
                    {stepGone && panel.latency_source.kind === "step" && (
                      <option value={latencyValue}>
                        {stepNames[panel.latency_source.step_id] ?? panel.latency_source.step_id}
                      </option>
                    )}
                    {steps.map((s) => (
                      <option key={s.id} value={`step:${s.id}`}>
                        {s.name}
                      </option>
                    ))}
                  </Select>
                </Field>
              )}
              <Field label={ko.monitor.barCount} htmlFor={`${pid}-bars`}>
                <Input
                  id={`${pid}-bars`}
                  type="number"
                  numeric
                  min={10}
                  max={300}
                  value={panel.bar_count}
                  onChange={(e) => set({ bar_count: toNum(e.target.value) })}
                />
              </Field>
              <Field label={ko.monitor.graphMax} htmlFor={`${pid}-gmax`}>
                <Input
                  id={`${pid}-gmax`}
                  type="number"
                  numeric
                  min={100}
                  max={600000}
                  value={panel.graph_max_ms}
                  onChange={(e) => set({ graph_max_ms: toNum(e.target.value) })}
                />
              </Field>
            </div>
          )}
        </fieldset>

        <div className="flex items-center gap-3">
          <Button variant="secondary" type="button" disabled={previewing} onClick={runPreview}>
            {previewing ? ko.monitor.previewRunning : ko.monitor.preview}
          </Button>
        </div>
        {previewErr && (
          <Callout variant="error" role="alert" className="mt-2">
            {previewErr}
          </Callout>
        )}
        {preview && (
          <PreviewResult
            preview={preview}
            stepNames={stepNames}
            loopMeta={loopMeta}
            onAddCondition={addCondition}
            conditionCount={panel.conditions.length}
            displayItems={panel.display_items}
            onAddDisplay={addDisplay}
            onlyStepId={ownStep}
          />
        )}

        <fieldset className="mt-3 min-w-0">
          <legend className="flex items-center gap-2 text-sm font-semibold text-slate-700">
            <button
              type="button"
              aria-expanded={condOpen}
              onClick={() => setCondOpen((v) => !v)}
              className="hover:underline"
            >
              {condOpen ? "▾" : "▸"} {ko.monitor.conditions}
            </button>
            {!condOpen && panel.conditions.length > 0 && (
              <span className="text-xs font-normal text-slate-500">
                {ko.monitor.advancedSet(panel.conditions.length)}
              </span>
            )}
          </legend>
          {condOpen && (
            <div className="mt-2">
              <div className="mb-2 text-xs text-slate-500">
                <p>{ko.monitor.conditionsIntro}</p>
                {!group && <p>{ko.monitor.branchStepsHelp}</p>}
              </div>
              {panel.conditions.length === 0 ? (
                <p className="text-sm text-slate-500">{ko.monitor.conditionsEmpty}</p>
              ) : (
                <ul className="flex flex-col gap-1">
                  {panel.conditions.map((c, i) =>
                    editingCond === i ? (
                      <li key={i}>
                        <ConditionRow
                          initial={c}
                          mode="edit"
                          submitAriaLabel={ko.monitor.condSaveAria(i + 1)}
                          onSubmit={(next) => {
                            setCondAt(i, next);
                            setEditingCond(null);
                          }}
                          onCancel={() => setEditingCond(null)}
                        />
                      </li>
                    ) : (
                      <li key={i} className="flex items-center gap-2 text-sm text-slate-700">
                        <span className="min-w-0 break-words">
                          {conditionSummary(c, stepNames[c.step_id])}
                        </span>
                        {setupIds.has(c.step_id) && <SetupBadge />}
                        {!group &&
                          scenario &&
                          namedSteps.length > 0 &&
                          !(c.step_id in stepNames) && (
                            <span className="text-xs text-amber-700">
                              {ko.monitor.condStepGone}
                            </span>
                          )}
                        <button
                          type="button"
                          aria-label={ko.monitor.condEdit(i + 1)}
                          onClick={() => setEditingCond(i)}
                          className="rounded px-1 hover:bg-slate-100"
                        >
                          ✎
                        </button>
                        <button
                          type="button"
                          aria-label={ko.monitor.condRemove(i + 1)}
                          onClick={() => {
                            set({ conditions: panel.conditions.filter((_, k) => k !== i) });
                            setEditingCond(null);
                          }}
                          className="rounded px-1 hover:bg-slate-100"
                        >
                          🗑
                        </button>
                      </li>
                    ),
                  )}
                </ul>
              )}
            </div>
          )}
        </fieldset>

        <fieldset className="mt-3 min-w-0">
          <legend className="flex items-center gap-2 text-sm font-semibold text-slate-700">
            <button
              type="button"
              aria-expanded={dispOpen}
              onClick={() => setDispOpen((v) => !v)}
              className="hover:underline"
            >
              {dispOpen ? "▾" : "▸"} {ko.monitor.displayTitle}
            </button>
            {!dispOpen && panel.display_items.length > 0 && (
              <span className="text-xs font-normal text-slate-500">
                {ko.monitor.advancedSet(panel.display_items.length)}
              </span>
            )}
          </legend>
          {dispOpen && (
            <div className="mt-2">
              <p className="mb-2 text-xs text-slate-500">{ko.monitor.displayIntro}</p>
              {panel.display_items.length === 0 ? (
                <p className="text-sm text-slate-500">{ko.monitor.displayEmpty}</p>
              ) : (
                <ul className="flex flex-col gap-1">
                  {panel.display_items.map((d, i) => (
                    <li key={i} className="flex items-center gap-2 text-sm text-slate-700">
                      <span className="min-w-0 break-words">
                        {`${ko.monitor.displayRank[i]} ${targetLabel(d)} · ${stepNames[d.step_id] ?? d.step_id}`}
                      </span>
                      {setupIds.has(d.step_id) && <SetupBadge />}
                      {!group && scenario && namedSteps.length > 0 && !(d.step_id in stepNames) && (
                        <span className="text-xs text-amber-700">{ko.monitor.condStepGone}</span>
                      )}
                      <button
                        type="button"
                        aria-label={ko.monitor.displayRemove(i + 1)}
                        onClick={() =>
                          set({ display_items: panel.display_items.filter((_, k) => k !== i) })
                        }
                        className="rounded px-1 hover:bg-slate-100"
                      >
                        🗑
                      </button>
                    </li>
                  ))}
                </ul>
              )}
              {panel.display_items.length === 2 && (
                <div className="mt-2">
                  <Button variant="secondary" type="button" onClick={swapDisplay}>
                    {ko.monitor.displaySwap}
                  </Button>
                </div>
              )}
            </div>
          )}
        </fieldset>
      </div>
    </section>
  );
}
