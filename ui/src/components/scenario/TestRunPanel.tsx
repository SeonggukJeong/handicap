import { Fragment, useMemo, useState } from "react";
import type { ScenarioTrace, StepTrace } from "../../api/schemas";
import {
  findMix,
  findStepById,
  isIfStep,
  summarizeCondition,
  type Step,
} from "../../scenario/model";
import { suggestVarName } from "../../scenario/jsonPath";
import type { Extract } from "../../scenario/model";
import { branchText } from "../../scenario/chipResults";
import { loopJudgeMeta } from "../../scenario/loopJudgeMeta";
import { DefaultRuleNote } from "../response/DefaultRuleNote";
import { traceErrorText } from "../../scenario/blockedText";
import { TraceErrorText } from "./TraceErrorText";
import { Callout } from "../ui/Callout";
import { LoopJudgeRow } from "./LoopJudgeRow";
import { SetupBadge } from "./SetupBadge";
import { BodyBlock } from "../response/BodyBlock";
import { HeaderTable } from "../response/HeaderTable";
import { ResponseBodyTree } from "./ResponseBodyTree";
import { ExtractConfirmRow } from "./ExtractConfirmRow";
import { ko } from "../../i18n/ko";
import { parseBodyJson } from "../../scenario/bodyJson";

function statusClass(status: number, error: string | null): string {
  if (error) return "bg-red-200 text-red-900";
  // 오류 없이 400 이상 = 스텝의 검사가 허용한 코드(엔진 판정) — 실패 아님, 눈에 띄게만.
  if (status >= 400) return "bg-amber-100 text-amber-900";
  if (status >= 200 && status < 300) return "bg-emerald-200 text-emerald-900";
  return "bg-slate-200 text-slate-700";
}

function chip(text: string, cls: string, tag?: string) {
  return (
    <span
      key={text}
      className={["inline-block rounded px-2 py-0.5 text-xs font-medium break-all", cls].join(" ")}
    >
      {text}
      {tag !== undefined && (
        <>
          {" "}
          <span className="rounded bg-white/70 px-1 text-[10px] leading-none font-medium">
            {tag}
          </span>
        </>
      )}
    </span>
  );
}

function HttpRow({
  step,
  steps,
  onAddExtract,
  divider = false,
  showName = false,
}: {
  step: StepTrace;
  steps?: ReadonlyArray<Step>;
  onAddExtract?: (stepId: string, extract: Extract) => void;
  /** 굵은 구분선을 그리는 행 — 바로 다음 행이 본 스텝 행인 준비 행, 그리고 `setupEndDivider`가
   *  넘어온 준비 행만 있는 목록의 마지막 행. */
  divider?: boolean;
  /** 목록에 준비 행이 있을 때만 — 모든 행 앞에 스텝 이름을 보인다. */
  showName?: boolean;
}) {
  const isSetupRow = step.section === "setup";
  const rowName = showName && steps ? findStepById(steps, step.step_id)?.name : undefined;
  const errorText = traceErrorText(step, (id) =>
    steps ? findStepById(steps, id)?.name : undefined,
  );
  const [open, setOpen] = useState(false);
  // Pending extract shown in an ExtractConfirmRow right under the button that opened it:
  // the header / cookie row (`rowKey`) or the status button.
  const [pending, setPending] = useState<{
    extract: Extract;
    at: "header" | "cookie" | "status";
    rowKey: string;
  } | null>(null);
  const req = step.request;
  const resp = step.response;
  const extracted = Object.entries(step.extracted);
  const defaultedKeys = new Set(step.defaulted ?? []);
  const onCreate = onAddExtract
    ? (extract: Extract) => onAddExtract(step.step_id, extract)
    : undefined;
  // 접힌 줄은 본문을 읽지 않는다 — 한 번에 요청이 수천 줄, 줄마다 본문 최대 1 MiB.
  const canTree = open && onCreate !== undefined && !!resp && !!resp.body && !resp.body_truncated;
  const respBody = resp?.body;
  const parsedBody = useMemo(
    () => (canTree && respBody ? parseBodyJson(respBody) : null),
    [canTree, respBody],
  );
  const confirmAt = (at: "header" | "cookie" | "status") =>
    pending !== null && pending.at === at && onCreate && resp
      ? {
          rowKey: pending.rowKey,
          content: (
            <ExtractConfirmRow
              key={`${pending.at}:${pending.rowKey}`}
              proposed={pending.extract}
              preview={pending.at === "status" ? String(resp.status) : undefined}
              onConfirm={(ex) => {
                onCreate(ex);
                setPending(null);
              }}
              onCancel={() => setPending(null)}
            />
          ),
        }
      : undefined;
  return (
    <li
      className={`${divider ? "border-b-2 border-accent-200" : "border-b border-slate-100"} py-2`}
    >
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        className="flex w-full flex-wrap items-center gap-2 text-left"
      >
        <span className="font-mono text-xs text-slate-400">{open ? "▾" : "▸"}</span>
        {isSetupRow && <SetupBadge />}
        {rowName !== undefined && <span className="text-sm font-medium">{rowName}</span>}
        {step.loop_index !== null && chip(`#${step.loop_index}`, "bg-slate-100 text-slate-600")}
        {chip(req?.method ?? "—", "bg-slate-800 text-white")}
        <span className="font-mono text-xs break-all">{req?.url ?? "(no request)"}</span>
        {resp && chip(String(resp.status), statusClass(resp.status, step.error))}
        {resp && (
          <span className="text-xs text-slate-500">
            TTFB {resp.latency_ms}ms / 다운로드 {resp.download_ms ?? "—"}ms
          </span>
        )}
        {extracted.map(([k, v]) =>
          chip(
            `${k}=${v}`,
            "bg-indigo-100 text-indigo-800",
            defaultedKeys.has(k) ? ko.common.defaultedTag : undefined,
          ),
        )}
      </button>
      <DefaultRuleNote error={step.error} />
      {errorText && (
        <div className="mt-1 text-xs text-red-700">
          <TraceErrorText text={errorText} />
        </div>
      )}
      {!step.blocked && step.unbound_vars.length > 0 && (
        <div className="mt-1 flex flex-wrap items-center gap-1">
          <span className="text-xs text-amber-700">unbound:</span>
          {step.unbound_vars.map((v) => chip(v, "bg-amber-100 text-amber-800"))}
        </div>
      )}
      {open && (
        <div className="mt-2 rounded bg-slate-50 p-3">
          {req && (
            <>
              <HeaderTable
                title={ko.report.requestHeadersTitle}
                rows={Object.entries(req.headers)}
              />
              {req.body && <BodyBlock body={req.body} label="요청 본문" />}
            </>
          )}
          {resp && (
            <>
              <HeaderTable
                title={ko.report.responseHeadersTitle}
                rows={Object.entries(resp.headers)}
                action={
                  onCreate
                    ? {
                        label: "추출",
                        ariaLabelFor: (k) => `${k} 추출`,
                        onClick: (name) =>
                          setPending({
                            extract: { var: suggestVarName(name), from: "header", name },
                            at: "header",
                            rowKey: name,
                          }),
                      }
                    : undefined
                }
                expanded={confirmAt("header")}
              />
              {resp.set_cookies.length > 0 && (
                <HeaderTable
                  title="Set-Cookie"
                  rows={resp.set_cookies.map((c, i) => [String(i), c])}
                  action={
                    onCreate
                      ? {
                          label: "추출",
                          ariaLabelFor: (rowKey) => {
                            const cookie = resp.set_cookies[Number(rowKey)];
                            return `${cookie.split("=")[0].trim()} 추출`;
                          },
                          // HeaderTable passes the ROW KEY ("0","1"); resolve the cookie by index.
                          onClick: (rowKey) => {
                            const cookie = resp.set_cookies[Number(rowKey)];
                            const name = cookie.split("=")[0].trim();
                            setPending({
                              extract: { var: suggestVarName(name), from: "cookie", name },
                              at: "cookie",
                              rowKey,
                            });
                          },
                        }
                      : undefined
                  }
                  expanded={confirmAt("cookie")}
                />
              )}
              {onCreate && (
                <div className="mb-2">
                  <button
                    type="button"
                    onClick={() =>
                      setPending({
                        extract: { var: "status", from: "status" },
                        at: "status",
                        rowKey: "",
                      })
                    }
                    className="rounded bg-slate-200 px-2 py-0.5 text-xs hover:bg-slate-300"
                  >
                    상태 추출
                  </button>
                </div>
              )}
              {confirmAt("status")?.content}
              <BodyBlock
                body={resp.body}
                truncated={resp.body_truncated}
                label="응답 본문"
                tree={
                  onCreate
                    ? {
                        render: (v) => (
                          <>
                            {parsedBody !== null && parsedBody.unwrapped >= 1 && (
                              <p className="mb-1 text-xs text-slate-600">
                                {ko.common.jsonUnwrappedNotice}
                              </p>
                            )}
                            <ResponseBodyTree
                              value={parsedBody !== null ? parsedBody.value : v}
                              onCreate={onCreate}
                            />
                          </>
                        ),
                        openLabel: "전체 보기·추출",
                        fallbackNotice: (t) => (
                          <Callout variant="warn" className="mb-1">
                            {t ? "본문이 잘려" : "본문이 JSON이 아니라"} 본문 필드 추출 불가 —
                            Inspector에서 수동 입력 (헤더·쿠키·상태는 가능)
                          </Callout>
                        ),
                      }
                    : undefined
                }
              />
            </>
          )}
        </div>
      )}
    </li>
  );
}

function IfRow({ step, steps }: { step: StepTrace; steps?: ReadonlyArray<Step> }) {
  const node = steps ? findStepById(steps, step.step_id) : null;
  const condSummary = node && isIfStep(node) ? summarizeCondition(node.cond) : null;
  return (
    <li className="border-b border-slate-100 py-2">
      <div className="flex flex-wrap items-center gap-2">
        {step.loop_index !== null && chip(`#${step.loop_index}`, "bg-slate-100 text-slate-600")}
        {chip("if", "bg-violet-200 text-violet-900")}
        {condSummary && <span className="font-mono text-xs text-slate-700">{condSummary}</span>}
        <span className="text-xs text-slate-600">→</span>
        {chip(branchText(step.branch ?? "none"), "bg-violet-100 text-violet-800")}
        <span className="font-mono text-xs text-slate-400 break-all">{step.step_id}</span>
      </div>
      {step.unbound_vars.length > 0 && (
        <div className="mt-1 flex flex-wrap items-center gap-1">
          <span className="text-xs text-amber-700">조건 unbound:</span>
          {step.unbound_vars.map((v) => chip(v, "bg-amber-100 text-amber-800"))}
        </div>
      )}
    </li>
  );
}

/** trace.steps 행 리스트 — TestRunPanel 본문이자 순차 결과 행 펼침 공유 (R13). */
export function TraceStepList({
  trace,
  steps,
  onAddExtract,
  setupEndDivider = false,
}: {
  trace: ScenarioTrace;
  steps?: ReadonlyArray<Step>;
  onAddExtract?: (stepId: string, extract: Extract) => void;
  /** 준비 행만 든 목록(순차 모드의 준비 구간)의 마지막 준비 행에 구분선을 그린다. */
  setupEndDivider?: boolean;
}) {
  const meta = useMemo(() => loopJudgeMeta({ steps: steps ?? [] }), [steps]);
  const flows = trace.flows ?? [];
  if (trace.steps.length === 0 && flows.length === 0) {
    return <p className="text-sm text-slate-500">실행할 스텝이 없습니다.</p>;
  }
  const hasSetupRow = trace.steps.some((s) => s.section === "setup");
  const mix = findMix(steps ?? []);
  // 분모는 시나리오의 흐름 수 — 잘려서 돌지 않은 흐름이 있음이 보인다.
  const flowCount = Math.max(mix?.flows.length ?? 0, flows.length);
  const indexed = trace.steps.map((step, i) => ({ step, i }));

  // 최대 횟수로 끝나면 그 loop의 `exhausted` 판정 줄이 같은 실행의 행에 있다. 없으면 요청을 못
  // 보낸 회차로 끝난 것.
  const endedNote = (endedId: string, rows: ReadonlyArray<StepTrace>) => {
    const exhausted = rows.some(
      (s) => s.kind === "loop" && s.step_id === endedId && s.branch === "exhausted",
    );
    return (
      <Callout variant="warn" className="mb-2">
        {(exhausted ? ko.editor.endedByLoop : ko.editor.endedByLoopNotSent)(
          meta[endedId]?.name ?? endedId,
        )}
      </Callout>
    );
  };

  const renderRow = ({ step, i }: { step: StepTrace; i: number }) => {
    const key = `${step.step_id}-${i}`;
    if (step.kind === "if") return <IfRow key={key} step={step} steps={steps} />;
    if (step.kind === "loop") {
      const m = meta[step.step_id];
      return (
        <li key={key} className="border-b border-slate-100 py-2">
          <LoopJudgeRow step={step} loopName={m?.name ?? step.step_id} maxPasses={m?.maxPasses} />
        </li>
      );
    }
    const next = trace.steps[i + 1];
    return (
      <HttpRow
        key={key}
        step={step}
        steps={steps}
        onAddExtract={onAddExtract}
        showName={hasSetupRow}
        divider={
          step.section === "setup" &&
          (next !== undefined ? next.section !== "setup" : setupEndDivider || flows.length > 0)
        }
      />
    );
  };

  return (
    <>
      {trace.ended_by_loop !== undefined && endedNote(trace.ended_by_loop, trace.steps)}
      <ul>
        {indexed.filter(({ step }) => flows.length === 0 || step.flow === undefined).map(renderRow)}
        {flows.map((f) => {
          const rows = indexed.filter(({ step }) => step.flow === f.flow);
          return (
            <Fragment key={`flow-${f.flow}`}>
              <li className="pt-3">
                <p className="mb-1 text-[13px] font-semibold text-slate-700 [overflow-wrap:anywhere]">
                  {ko.editor.flowHead(f.flow + 1, flowCount, mix?.flows[f.flow]?.name)}
                </p>
                {f.ended_by_loop !== undefined &&
                  endedNote(
                    f.ended_by_loop,
                    rows.map((r) => r.step),
                  )}
              </li>
              {rows.map(renderRow)}
            </Fragment>
          );
        })}
      </ul>
    </>
  );
}

export function TestRunPanel({
  trace,
  steps,
  onAddExtract,
}: {
  trace: ScenarioTrace;
  steps?: ReadonlyArray<Step>;
  onAddExtract?: (stepId: string, extract: Extract) => void;
}) {
  const setupCount = trace.steps.filter((s) => s.section === "setup").length;
  return (
    <section
      aria-label={ko.editor.testRunResultAria}
      className="rounded border border-slate-200 p-4"
    >
      <div className="mb-2 flex items-center gap-2">
        <h3 className="text-lg font-semibold">{ko.editor.testRunResultTitle}</h3>
        {chip(
          trace.ok ? ko.editor.testRunOk : ko.editor.testRunFail,
          trace.ok ? "bg-emerald-200 text-emerald-900" : "bg-red-200 text-red-900",
        )}
        <span className="text-xs text-slate-500">
          {trace.total_ms}ms · {trace.steps.length - setupCount} steps
          {setupCount > 0 && ` · ${ko.editor.testRunSetupCount(setupCount)}`}
        </span>
      </div>
      {trace.error && <div className="mb-2 text-sm text-red-700">{trace.error}</div>}
      {trace.setup_failed && (
        <Callout variant="warn" className="mb-2">
          {ko.editor.testRunSetupFailed}
        </Callout>
      )}
      {trace.truncated && (
        <Callout variant="warn" className="mb-2">
          {ko.editor.testRunTruncated}
        </Callout>
      )}
      <TraceStepList trace={trace} steps={steps} onAddExtract={onAddExtract} />
    </section>
  );
}
