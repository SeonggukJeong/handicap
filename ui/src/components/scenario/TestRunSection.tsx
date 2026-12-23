import { useSaveBlocked } from "../../scenario/saveBlocked";
import { useMemo, useState } from "react";
import { useParams } from "react-router-dom";
import { useEnvironment, useTestRun, useTestRunSequential } from "../../api/hooks";
import { ko } from "../../i18n/ko";
import { resolveEnv, type EnvEntry } from "../../api/envOverlay";
import { parseScenarioDoc } from "../../scenario/yamlDoc";
import {
  allSteps,
  findMix,
  flattenHttpSteps,
  setupSteps,
  testRunLeafCount,
  type Step,
} from "../../scenario/model";
import { testRunRequestRange } from "../run/sizing";
import type { ScenarioTrace } from "../../api/schemas";
import { useScenarioEditor } from "../../scenario/store";
import { DRAFT_KEY, fingerprintHash, recordVerified } from "../../scenario/trustPrefs";
import { Button } from "../Button";
import { Callout } from "../ui/Callout";
import { Input } from "../ui/Input";
import { EnvironmentPicker } from "../run/EnvironmentPicker";
import { TestFlowChips } from "./TestFlowChips";
import { TestRunPanel } from "./TestRunPanel";
import { SequentialRunPanel, defaultExpandedRow } from "./SequentialRunPanel";
import { TestRunDatasetSection, type DatasetDraftState } from "./TestRunDatasetSection";
import type { TestRunBody } from "../../api/client";

/** Test-run controls + result panel for a scenario editor buffer. Self-contained
 *  unit whose only input is the live `yamlText` — so both the new-scenario page
 *  and the edit page reuse it (works on an unsaved draft; ephemeral, nothing is
 *  persisted). The `steps` parsed from the buffer feed `TestRunPanel`'s if-row
 *  condition summaries (the `ScenarioTrace` wire contract carries no cond text). */
export function TestRunSection({ yamlText }: { yamlText: string }) {
  const testRun = useTestRun();
  const testRunSeq = useTestRunSequential();
  const { id } = useParams<{ id: string }>();
  const scenarioKey = id ?? DRAFT_KEY;
  const bumpTestRunEpoch = useScenarioEditor((s) => s.bumpTestRunEpoch);
  const selectedStepId = useScenarioEditor((s) => s.selectedStepId);
  const [selectedEnvId, setSelectedEnvId] = useState<string | null>(null);
  const [envEntries, setEnvEntries] = useState<EnvEntry[]>([]);
  const [maxRequests, setMaxRequests] = useState<number>(50);
  const [applyThinkTime, setApplyThinkTime] = useState(false);
  const [addedNote, setAddedNote] = useState<string | null>(null);
  const [dsState, setDsState] = useState<DatasetDraftState | null>(null);
  const [expandedRow, setExpandedRow] = useState<number | null>(null);
  const [seqRequested, setSeqRequested] = useState(0);
  const selectedEnv = useEnvironment(selectedEnvId ?? undefined);
  const baseVars = selectedEnv.data?.vars ?? {};
  const { traceSteps, bodySteps, setupCount } = useMemo(() => {
    const parsed = parseScenarioDoc(yamlText);
    if (!("model" in parsed)) {
      return { traceSteps: [] as Step[], bodySteps: [] as Step[], setupCount: 0 };
    }
    return {
      traceSteps: allSteps(parsed.model),
      bodySteps: parsed.model.steps,
      setupCount: setupSteps(parsed.model).length,
    };
  }, [yamlText]);
  // 흐름 나누기가 있으면 누르기 전에 알릴 것: 흐름 수, 나갈 요청 수, 되돌릴 수 없는 요청의 이름.
  const flowRun = useMemo(() => {
    const mix = findMix(bodySteps);
    if (mix === null) return null;
    const writes = flattenHttpSteps(bodySteps)
      .filter((s) => !["GET", "HEAD", "OPTIONS"].includes(s.request.method))
      .map((s) => s.name);
    return {
      flows: mix.flows.length,
      writeNames: [...new Set(writes)],
      ...testRunRequestRange(bodySteps),
    };
  }, [bodySteps]);
  // 행마다 도는 요청 수 = 본 스텝만. 준비 요청은 한 번뿐이라 setupCount로 따로 센다.
  const leafCount = flowRun ? flowRun.min : testRunLeafCount(bodySteps);
  // 데이터셋을 차례로 돌면 개수는 행 하나치이고, 상한 안내는 데이터셋 칸이 행 수를 곱해 낸다.
  const dsMode = dsState?.kind === "ready" ? dsState.config.mode : dsState?.mode;
  const perRow = dsMode === "sequential";
  const flowRequests = flowRun ? flowRun.min + (perRow ? 0 : setupCount) : 0;
  // 1 이상의 정수가 아닌 상한은 서버가 실행을 거절한다 — 흐름이 잘리는 일이 없다.
  const capValid = Number.isInteger(maxRequests) && maxRequests >= 1;
  const isPending = testRun.isPending || testRunSeq.isPending;
  const dsIncomplete = dsState?.kind === "incomplete";
  // 고칠 곳이 있는 본문 검사 초안은 버퍼에 없다 — 그대로 돌리면 그 검사가 조용히 빠진다(US5).
  const draftBlocked = useSaveBlocked();
  const seqData = testRunSeq.data ?? null;
  const chipTrace = useMemo<ScenarioTrace | null>(() => {
    if (!seqData) return testRun.data ?? null;
    const rowTrace = seqData.rows.find((r) => r.row_index === expandedRow)?.trace ?? null;
    const setupRows = seqData.setup_steps ?? [];
    if (rowTrace)
      return setupRows.length > 0
        ? { ...rowTrace, steps: [...setupRows, ...rowTrace.steps] }
        : rowTrace;
    if (setupRows.length === 0) return null;
    return {
      ok: !seqData.setup_failed,
      total_ms: seqData.setup_ms ?? 0,
      steps: setupRows,
      final_vars: {},
      truncated: false,
      error: null,
    };
  }, [seqData, testRun.data, expandedRow]);

  const fire = () => {
    if (isPending || dsIncomplete) return;
    setAddedNote(null);
    const base: TestRunBody = {
      scenario_yaml: yamlText,
      env: resolveEnv(baseVars, envEntries),
      max_requests: maxRequests,
      apply_think_time: applyThinkTime,
    };

    // 지문은 지금 보내는 내용 기준으로 고정한다 — onSuccess 시점에 다시 계산하면
    // 그 사이 편집한 다른 내용이 verified로 기록된다.
    const snap = parseScenarioDoc(yamlText);
    const snapHash = "model" in snap ? fingerprintHash(snap.model) : null;

    const markVerified = (ok: boolean, truncated: boolean) => {
      // 클라 파싱 실패(snapHash===null)면 기록을 건너뛴다 — 무기록이 거짓 verified보다 안전.
      if (snapHash === null || !ok || truncated) return;
      recordVerified(scenarioKey, snapHash);
      bumpTestRunEpoch();
    };

    if (dsState?.kind === "ready" && dsState.config.mode === "sequential") {
      testRun.reset();
      setSeqRequested(dsState.requestedRows);
      testRunSeq.mutate(
        { ...base, dataset: dsState.config },
        {
          onSuccess: (s) => {
            setExpandedRow(defaultExpandedRow(s));
            markVerified(s.ok, s.truncated);
          },
        },
      );
    } else {
      testRunSeq.reset();
      const body = {
        ...base,
        ...(dsState?.kind === "ready" ? { dataset: dsState.config } : {}),
      };
      testRun.mutate(body, {
        onSuccess: (t) => markVerified(t.ok, t.truncated),
      });
    }
  };

  return (
    <>
      <section
        aria-label={ko.editor.testRunControlsAria}
        className="flex flex-col gap-3 rounded border border-slate-200 p-4"
      >
        <h3 className="text-lg font-semibold">{ko.editor.testRunTitle}</h3>
        <p className="text-sm text-slate-600">{ko.editor.testRunIntro}</p>
        <TestFlowChips
          steps={traceSteps}
          setupCount={setupCount}
          trace={chipTrace}
          selectedStepId={selectedStepId ?? null}
          onSelect={(id) => useScenarioEditor.getState().select(id)}
          expandable
        />
        <EnvironmentPicker
          selectedEnvId={selectedEnvId}
          onSelect={setSelectedEnvId}
          baseVars={baseVars}
          overrides={envEntries}
          onOverridesChange={setEnvEntries}
        />
        <TestRunDatasetSection
          onChange={setDsState}
          expectedLeafCount={leafCount}
          setupRequestCount={setupCount}
          maxRequests={maxRequests}
        />
        <label className="flex items-center gap-2 text-sm">
          <span className="text-slate-600">{ko.editor.testRunMaxRequests}</span>
          <div className="w-28">
            <Input
              numeric
              type="number"
              min={1}
              max={10000}
              value={maxRequests}
              onChange={(e) => setMaxRequests(Number(e.target.value))}
            />
          </div>
        </label>
        <label className="flex items-center gap-2 text-sm">
          <input
            type="checkbox"
            checked={applyThinkTime}
            onChange={(e) => setApplyThinkTime(e.target.checked)}
          />
          <span className="text-slate-600">{ko.editor.testRunThinkTime}</span>
        </label>
        {flowRun && (
          <p className="text-[13px] text-slate-600 [overflow-wrap:anywhere] [word-break:keep-all]">
            {ko.editor.flowRunNotice(flowRun.flows, flowRun.writeNames)}
          </p>
        )}
        <div className={`flex items-center gap-2${flowRun ? " flex-wrap" : ""}`}>
          <Button onClick={fire} disabled={isPending || dsIncomplete || draftBlocked !== null}>
            {isPending ? ko.editor.testRunRunning : ko.editor.testRunRun}
          </Button>
          {flowRun && (
            <span className="ml-0.5 text-[13px] text-slate-600">
              {ko.editor.flowRunCount(flowRun.flows, flowRequests, flowRun.exact, perRow)}
            </span>
          )}
          {draftBlocked !== null && <span className="text-xs text-amber-700">{draftBlocked}</span>}
          {dsState?.kind === "incomplete" && (
            <span className="text-xs text-amber-700">{dsState.reason}</span>
          )}
        </div>
        {flowRun && !perRow && capValid && flowRequests > maxRequests && (
          <p className="text-xs text-amber-700 [word-break:keep-all]">{ko.editor.flowRunOverCap}</p>
        )}
        {(testRun.error ?? testRunSeq.error) && (
          <Callout variant="error">
            {((testRun.error ?? testRunSeq.error) as Error).message}
          </Callout>
        )}
      </section>

      {testRun.data && (
        <>
          <TestRunPanel
            trace={testRun.data}
            steps={traceSteps}
            onAddExtract={(stepId, extract) => {
              useScenarioEditor.getState().addStepExtract(stepId, extract);
              setAddedNote(`추출 추가됨 — ${extract.var} (Inspector·YAML에서 확인)`);
            }}
          />
          {addedNote && (
            <div role="status" className="mt-1 text-xs text-emerald-700">
              {addedNote}
            </div>
          )}
        </>
      )}
      {seqData && (
        <SequentialRunPanel
          seq={seqData}
          steps={traceSteps}
          requestedRows={seqRequested}
          expandedRow={expandedRow}
          onExpandRow={setExpandedRow}
          onAddExtract={(stepId, extract) => {
            useScenarioEditor.getState().addStepExtract(stepId, extract);
            setAddedNote(`추출 추가됨 — ${extract.var} (Inspector·YAML에서 확인)`);
          }}
        />
      )}
    </>
  );
}
