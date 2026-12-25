import { useEffect, useMemo, useRef, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { Link, useNavigate, useParams, useSearchParams } from "react-router-dom";
import {
  queryKeys,
  useAbortRun,
  useCreatePreset,
  useCreateRun,
  useRun,
  useRunMetrics,
  useRunReport,
  useScenario,
  useUpdateRunLabel,
} from "../api/hooks";
import { useNow } from "../hooks/useNow";
import { withExplicitBasis } from "../api/latencyBasis";
import { computeRunStall } from "../api/runStall";
import { formatDurationKo } from "../i18n/duration";
import {
  appliedTimeoutKnobs,
  envValueToRecord,
  normalizeProfile,
  profileDurationSeconds,
} from "../api/runPrefill";
import { DEFAULT_HTTP_TIMEOUT_SECONDS, reportSample } from "../api/schemas";
import { Breadcrumb } from "../components/Breadcrumb";
import { StatusBadge } from "../components/StatusBadge";
import { AutoStopBadge } from "../components/AutoStopBadge";
import { VerdictBadge } from "../components/VerdictBadge";
import { ValidityBadge } from "../components/ValidityBadge";
import { ReportView } from "../components/report/ReportView";
import { WholeRunBadge } from "../components/report/WholeRunBadge";
import type { Profile, ReportSampleName } from "../api/schemas";
import { ko } from "../i18n/ko";
import { markReportViewed } from "../onboarding/state";
import { parseScenarioDoc } from "../scenario/yamlDoc";
import { flattenHttpSteps, setupSteps } from "../scenario/model";
import { SetupPendingLine } from "../components/run/SetupPendingLine";
import { SetupLiveLine } from "../components/run/SetupLiveLine";
import { setupLiveView } from "../components/run/setupLive";
import { resolveForDisplay } from "../scenario/template";
import { RunVuCell } from "../components/run/RunVuCell";
import { deriveLoadMode, fixedTarget } from "../components/run/loadModel";
import { RerunCapacityGuard } from "../components/run/RerunCapacityGuard";
import { PoolCapacityError } from "../api/client";
import { StairLivePanel } from "../components/run/StairLivePanel";
import { Callout } from "../components/ui/Callout";
import { PageSection } from "../components/ui/PageSection";
import { Input } from "../components/ui/Input";
import { TimeSeriesChart } from "../components/report/TimeSeriesChart";
import { WorkerHealthStrip } from "../components/workerHealth/WorkerHealthStrip";
import { useStickyLive } from "../components/workerHealth/useStickyLive";
import { liveView } from "../runs/liveSeries";
import { useStickyLate } from "../runs/useStickyLate";
import { LateReportNotice } from "../components/run/LateReportNotice";
import { hasPendingReports } from "../runs/pendingReports";
import { TERMINAL_STATUSES } from "../runs/runStatus";
import { runAvgRpsText, runDuration } from "../runs/runDuration";
import { usePendingReports } from "../runs/usePendingReports";
import { PendingReportNotice } from "../components/run/PendingReportNotice";
import { profileSummary } from "../runs/profileSummary";
import { runDisplayLabel, runShortLabel, RUN_LABEL_MAX_CHARS } from "../compare/runLabel";

type StepMeta = { name: string; method: string; url: string };

export function RunDetailPage() {
  const { id } = useParams<{ id: string }>();
  const navigate = useNavigate();
  const run = useRun(id);
  const abort = useAbortRun(id ?? "");
  const createRun = useCreateRun();
  const rerunBtnRef = useRef<HTMLButtonElement>(null);
  const createPreset = useCreatePreset(run.data?.scenario_id ?? "");
  const updateLabel = useUpdateRunLabel();
  // run-identity Task 7: 라벨 인라인 편집(US4) — ScenarioEditPage 이름-편집 캐넌(로컬
  // draft·Enter/blur 커밋·ESC 취소 ref) 재사용, 편집 실패는 role=alert 배너로.
  const [labelEditing, setLabelEditing] = useState(false);
  const [labelDraft, setLabelDraft] = useState("");
  const labelEscapedRef = useRef(false);
  const terminal = run.data ? TERMINAL_STATUSES.includes(run.data.status) : false;
  const metrics = useRunMetrics(id, terminal);
  const [searchParams, setSearchParams] = useSearchParams();
  const basisParam = searchParams.get("basis");
  const basis = basisParam === "steady" || basisParam === "whole" ? basisParam : undefined;
  const sampleParam = searchParams.get("sample");
  const sample: ReportSampleName | undefined =
    sampleParam === "passed" || sampleParam === "failed" || sampleParam === "all"
      ? sampleParam
      : undefined;
  const report = useRunReport(id, terminal, basis, sample);
  const pendingReports = usePendingReports(id, run, report);

  // run이 끝났고 남은 보고도 없게 되면 위쪽 카드의 지표를 한 번 다시 읽는다(마지막 초까지).
  // 첫 요청이 도는 중이면 무효화가 그 요청을 그대로 쓰므로 먼저 취소한다.
  const qc = useQueryClient();
  const hasRun = run.data !== undefined;
  const settled = terminal && !hasPendingReports(run.data);
  const settledRef = useRef<{ id: string; settled: boolean } | null>(null);
  useEffect(() => {
    if (!id || !hasRun) return;
    const prev = settledRef.current;
    settledRef.current = { id, settled };
    if (!settled || prev === null || prev.id !== id || prev.settled) return;
    const queryKey = queryKeys.runMetrics(id);
    void qc.cancelQueries({ queryKey }).then(() => qc.invalidateQueries({ queryKey }));
  }, [id, hasRun, settled, qc]);

  const selectBasis = (b: "steady" | "whole") => {
    const next = new URLSearchParams(searchParams);
    if (b === report.data?.basis?.default) next.delete("basis");
    else next.set("basis", b);
    setSearchParams(next, { replace: true });
  };
  const selectSample = (s: ReportSampleName) => {
    const next = new URLSearchParams(searchParams);
    if (report.data && s === reportSample(report.data).default) next.delete("sample");
    else next.set("sample", s);
    setSearchParams(next, { replace: true });
  };
  const scenario = useScenario(run.data?.scenario_id);
  const now = useNow(run.data?.status === "running" ? 1000 : null);

  // U2 온보딩 ③: 종료된 run의 리포트가 실제 화면에 렌더된 시점 기록
  useEffect(() => {
    if (terminal && report.data) markReportViewed();
  }, [terminal, report.data]);

  const stepOrder = useMemo<Array<{ id: string } & StepMeta>>(() => {
    const yaml = scenario.data?.yaml;
    if (!yaml) return [];
    const parsed = parseScenarioDoc(yaml);
    if (!("model" in parsed)) return [];
    return flattenHttpSteps(parsed.model.steps).map((s) => ({
      id: s.id,
      name: s.name,
      method: s.request.method,
      url: s.request.url,
    }));
  }, [scenario.data?.yaml]);

  const hasSetup = useMemo(() => {
    const yaml = run.data?.scenario_yaml;
    if (!yaml) return false;
    const parsed = parseScenarioDoc(yaml);
    return "model" in parsed ? setupSteps(parsed.model).length > 0 : false;
  }, [run.data?.scenario_yaml]);

  const stepMap = useMemo(() => {
    const m = new Map<string, StepMeta>();
    for (const s of stepOrder) m.set(s.id, s);
    return m;
  }, [stepOrder]);

  const stepTotals = useMemo(() => {
    const m = new Map<string, { count: number; errors: number }>();
    for (const w of metrics.data?.windows ?? []) {
      const cur = m.get(w.step_id) ?? { count: 0, errors: 0 };
      m.set(w.step_id, {
        count: cur.count + w.count,
        errors: cur.errors + w.error_count,
      });
    }
    return m;
  }, [metrics.data]);

  const liveEdge = run.data?.status === "running" ? metrics.data?.live_edge : undefined;
  const live = useMemo(
    () => liveView(metrics.data?.windows ?? [], liveEdge),
    [metrics.data, liveEdge],
  );
  const liveSeconds = live.points;
  const lateWorkers = useStickyLate(id ?? "", run.data?.status === "running", liveEdge);
  const stickyLive = useStickyLive(
    id ?? "",
    run.data?.status === "running",
    run.data?.worker_health_live,
  );

  if (run.isLoading) return <p className="text-slate-500">{ko.common.loading}</p>;
  // 끝난 run은 다시 읽기가 실패해도 들고 있는 값과 리포트를 그대로 보인다.
  if (run.error && !terminal)
    return <Callout variant="error">{(run.error as Error).message}</Callout>;
  if (!run.data) return <p className="text-slate-500">{ko.common.notFound}</p>;

  const r = run.data;
  const envMap: Record<string, string> = {};
  if (r.env && typeof r.env === "object" && !Array.isArray(r.env)) {
    for (const [k, v] of Object.entries(r.env as Record<string, unknown>)) {
      if (typeof v === "string") envMap[k] = v;
    }
  }
  const totalCount = metrics.data?.windows.reduce((acc, w) => acc + w.count, 0) ?? 0;
  // startup(메트릭 0)·midrun(메트릭 흐른 뒤 침묵) stall 판정을 단일 헬퍼로(상호배제, 플래시 가드 포함).
  const stall = computeRunStall(r, metrics.data?.windows, now);
  const totalErrors = metrics.data?.windows.reduce((acc, w) => acc + w.error_count, 0) ?? 0;
  const duration = runDuration(r);
  const wholeCards = r.profile.steady != null;
  const rps = runAvgRpsText(r, totalCount, now);

  function saveAsPreset() {
    const name = window.prompt("프리셋 이름")?.trim();
    if (!name) return;
    createPreset.mutate({
      name,
      profile: normalizeProfile(r.profile),
      env: envValueToRecord(r.env),
    });
  }

  // run-identity Task 7 — 라벨 인라인 편집 시작/커밋(ScenarioEditPage 이름-편집 캐넌).
  function startLabelEdit() {
    labelEscapedRef.current = false;
    setLabelDraft(r.label ?? "");
    setLabelEditing(true);
  }
  function commitLabel() {
    if (labelEscapedRef.current) {
      labelEscapedRef.current = false;
      setLabelEditing(false);
      return;
    }
    setLabelEditing(false);
    const trimmed = labelDraft.trim();
    const next = trimmed.length === 0 ? null : trimmed;
    if (next === (r.label ?? null)) return; // no-op — 미변경 커밋은 PUT 생략
    updateLabel.mutate({ id: r.id, scenarioId: r.scenario_id, label: next });
  }

  return (
    <div>
      <Breadcrumb
        items={[
          { label: ko.nav.scenarios, to: "/" },
          {
            label: scenario.data?.name ?? r.scenario_id.slice(0, 8),
            to: `/scenarios/${r.scenario_id}`,
          },
          { label: ko.breadcrumb.runs, to: `/scenarios/${r.scenario_id}/runs` },
          { label: runDisplayLabel(r.id, r.label) },
        ]}
      />
      <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-3 mb-6">
        <div className="flex flex-wrap items-center gap-3">
          <h2 className="text-xl font-semibold flex items-center gap-3">
            {ko.runDetail.heading}{" "}
            <span className="font-mono text-base text-slate-600">{runShortLabel(r.id)}</span>
          </h2>
          <StatusBadge status={r.status} />
          <AutoStopBadge run={r} />
          <VerdictBadge verdict={report.data?.verdict} />
          <ValidityBadge validity={report.data?.validity} />
        </div>
        <div className="flex items-center gap-2">
          {(r.status === "running" || (r.status === "pending" && r.setup_live !== undefined)) && (
            <button
              type="button"
              onClick={() => abort.mutate()}
              disabled={abort.isPending}
              className="px-3 py-1.5 text-sm bg-red-600 text-white rounded hover:bg-red-700 disabled:opacity-50"
            >
              {abort.isPending ? ko.common.aborting : ko.common.abort}
            </button>
          )}
          {terminal && (
            <>
              <button
                type="button"
                ref={rerunBtnRef}
                onClick={() =>
                  createRun.mutate(
                    {
                      scenarioId: r.scenario_id,
                      profile: withExplicitBasis(normalizeProfile(r.profile)),
                      env: envValueToRecord(r.env),
                      ...(r.label ? { label: r.label } : {}),
                    },
                    { onSuccess: (created) => navigate(`/runs/${created.id}`) },
                  )
                }
                disabled={createRun.isPending}
                className="px-3 py-1.5 text-sm border border-slate-300 rounded hover:bg-slate-100 disabled:opacity-50"
              >
                {createRun.isPending ? ko.runDialog.running : "동일 설정 즉시 재실행"}
              </button>
              <Link
                to={`/scenarios/${r.scenario_id}/runs?retry=${r.id}`}
                className="px-3 py-1.5 text-sm border border-slate-300 rounded hover:bg-slate-100"
              >
                다시 실행
              </Link>
              <button
                type="button"
                onClick={saveAsPreset}
                disabled={createPreset.isPending}
                className="px-3 py-1.5 text-sm border border-slate-300 rounded hover:bg-slate-100 disabled:opacity-50"
              >
                {createPreset.isPending ? "저장 중…" : "프리셋으로 저장"}
              </button>
            </>
          )}
        </div>
      </div>

      {/* run-identity Task 7: 라벨 표시/편집(US4) — h2 밖 형제 행(배지 형제 배치 캐넌)
          + 그 아래 설정 요약 한 줄(US6, profileSummary). */}
      <div className="flex items-center gap-2 mb-1">
        {labelEditing ? (
          <div className="w-64">
            <Input
              autoFocus
              aria-label={ko.runDetail.labelInputAria}
              value={labelDraft}
              onChange={(e) => setLabelDraft(e.target.value)}
              onBlur={commitLabel}
              onKeyDown={(e) => {
                if (e.key === "Enter") commitLabel();
                if (e.key === "Escape") {
                  labelEscapedRef.current = true;
                  setLabelEditing(false);
                }
              }}
              maxLength={RUN_LABEL_MAX_CHARS}
              placeholder={ko.runDetail.labelEmpty}
            />
          </div>
        ) : (
          <>
            <span className="text-sm text-slate-700">{runDisplayLabel(r.id, r.label)}</span>
            <button
              type="button"
              onClick={startLabelEdit}
              aria-label={ko.runDetail.labelEdit(runDisplayLabel(r.id, r.label))}
              className="text-slate-500 hover:text-slate-700"
            >
              <span aria-hidden="true">✎</span>
            </button>
          </>
        )}
      </div>
      <p className="text-sm text-slate-500 mb-6">{profileSummary(r.profile)}</p>
      {updateLabel.error && (
        <Callout variant="error" role="alert" className="mb-4">
          {ko.runDetail.labelSaveFail}: {(updateLabel.error as Error).message}
        </Callout>
      )}

      {createRun.error && !(createRun.error instanceof PoolCapacityError) && (
        <Callout variant="error" role="alert" className="mb-4">
          재실행 실패: {(createRun.error as Error).message}
        </Callout>
      )}
      <RerunCapacityGuard
        mutation={createRun}
        onCreated={(runId) => navigate(`/runs/${runId}`)}
        restoreFocusTo={() => rerunBtnRef.current}
      />
      {createPreset.error && (
        <Callout variant="error" role="alert" className="mb-4">
          프리셋 저장 실패: {(createPreset.error as Error).message}
        </Callout>
      )}
      {stall.kind === "startup" && (
        <Callout variant="warn" role="status" className="mb-4">
          {ko.runDetail.stalledRunning}
        </Callout>
      )}
      {stall.kind === "midrun" && (
        <Callout
          variant="warn"
          role="status"
          className="mb-4 flex items-center justify-between gap-3"
        >
          <span>{ko.runDetail.midRunStall(formatDurationKo(stall.silentSeconds))}</span>
          <button
            type="button"
            onClick={() => abort.mutate()}
            disabled={abort.isPending}
            className="shrink-0 px-3 py-1.5 text-sm bg-red-600 text-white rounded hover:bg-red-700 disabled:opacity-50"
          >
            {abort.isPending ? ko.common.aborting : ko.common.abort}
          </button>
        </Callout>
      )}

      <div data-testid="run-cards">
        <div className="grid grid-cols-2 sm:grid-cols-4 gap-4 mb-6 text-sm">
          <Card label={ko.runDetail.cardVus}>
            <RunVuCell profile={r.profile} />
          </Card>
          <Card label={ko.runDetail.cardDuration} whole={wholeCards}>
            {duration.seconds}s
            {duration.planned != null && (
              <div className="text-xs font-normal text-slate-500">
                {ko.runDetail.plannedDuration(duration.planned)}
              </div>
            )}
          </Card>
          <Card label={ko.runDetail.cardTotalRequests} whole={wholeCards}>
            {totalCount}
          </Card>
          <Card label={ko.runDetail.cardErrors} whole={wholeCards}>
            {totalErrors}
          </Card>
        </div>

        <div className="grid grid-cols-2 gap-4 mb-6 text-sm">
          <Card label={ko.runDetail.cardAvgRps} whole={wholeCards}>
            {rps}
          </Card>
          <Card label={ko.runDetail.cardCreated}>{new Date(r.created_at).toLocaleString()}</Card>
        </div>
      </div>

      {r.status === "pending" && r.setup_live?.total !== undefined && (
        <SetupPendingLine ok={r.setup_live.ok} total={r.setup_live.total} />
      )}

      {r.status === "running" && hasSetup && r.profile.setup_share === undefined && (
        <SetupLiveLine view={setupLiveView(r.profile, r.setup_live)} />
      )}

      {r.status === "running" && stickyLive && <WorkerHealthStrip live={stickyLive} />}

      {r.status === "failed" && typeof r.message === "string" && r.message.length > 0 && (
        <Callout variant="error" role="alert" className="mb-4">
          <span className="font-semibold">{ko.runDetail.failReason}:</span> {r.message}
        </Callout>
      )}
      {r.status === "aborted" && typeof r.message === "string" && r.message.length > 0 && (
        <Callout variant="warn" className="mb-4">
          <span className="font-semibold">{ko.runDetail.abortReason}:</span> {r.message}
        </Callout>
      )}

      {pendingReports.visible && (
        <PendingReportNotice failed={pendingReports.failed} workers={pendingReports.workers} />
      )}

      {terminal && report.data ? (
        <ReportView
          report={report.data}
          profile={normalizeProfile(r.profile)}
          onSelectBasis={selectBasis}
          requestedSample={sample}
          onSelectSample={selectSample}
          pending={report.isPlaceholderData}
        />
      ) : (
        <>
          {terminal && report.error && (
            <Callout variant="error" role="alert" className="mb-4">
              {ko.runDetail.reportLoadFailed}: {(report.error as Error).message}
            </Callout>
          )}
          {terminal && report.isLoading && (
            <div
              role="status"
              className="mb-4 p-3 border border-slate-200 bg-slate-50 text-sm text-slate-600 rounded"
            >
              {ko.runDetail.reportGenerating}
            </div>
          )}
          {r.status === "running" && r.auto_stop_live && r.profile.stair && (
            <PageSection
              ariaLabel={ko.runDetail.stairLive.title}
              title={ko.runDetail.stairLive.title}
              className="mb-6"
            >
              <StairLivePanel live={r.auto_stop_live} stair={r.profile.stair} />
            </PageSection>
          )}
          {(liveSeconds.length > 0 || lateWorkers.length > 0) && (
            <PageSection
              ariaLabel={ko.runDetail.liveSectionTitle}
              title={ko.runDetail.liveSectionTitle}
              className="mb-6"
            >
              <LateReportNotice workers={lateWorkers} hasPartial={live.partialFrom !== null} />
              {liveSeconds.length > 0 && (
                <>
                  <TimeSeriesChart
                    title={ko.report.timeSeriesRequests}
                    yLabel="req/s"
                    data={liveSeconds.map((s) => ({ ts_second: s.ts_second, value: s.count }))}
                    partialFrom={lateWorkers.length > 0 ? live.partialFrom : null}
                  />
                  <TimeSeriesChart
                    title={ko.report.timeSeriesErrors}
                    yLabel="errors"
                    data={liveSeconds.map((s) => ({ ts_second: s.ts_second, value: s.errors }))}
                    partialFrom={lateWorkers.length > 0 ? live.partialFrom : null}
                  />
                </>
              )}
            </PageSection>
          )}
          <EnvBlock env={r.env} />

          <PageSection
            ariaLabel={ko.runDetail.profileLabel}
            title={ko.runDetail.profileTitle}
            className="mb-6 text-sm"
          >
            <ul className="font-mono text-slate-700">
              <ProfileLoadLines
                profile={r.profile}
                durationSeconds={profileDurationSeconds(r.profile)}
              />
              {(() => {
                const knobs = appliedTimeoutKnobs(r.profile);
                return (
                  <>
                    {knobs.http !== DEFAULT_HTTP_TIMEOUT_SECONDS && (
                      <li>http_timeout = {knobs.http}s</li>
                    )}
                    {knobs.connect != null && <li>connect_timeout = {knobs.connect}s</li>}
                  </>
                );
              })()}
            </ul>
          </PageSection>

          {stepOrder.length > 0 && (
            <PageSection ariaLabel={ko.runDetail.stepsLabel} title={ko.runDetail.stepsTitle}>
              <div className="overflow-x-auto">
                <table className="min-w-full text-sm">
                  <thead className="border-b border-slate-200 text-left text-slate-600">
                    <tr>
                      <th className="py-2 pr-4 font-medium">#</th>
                      <th className="py-2 pr-4 font-medium">{ko.runDetail.colName}</th>
                      <th className="py-2 pr-4 font-medium">{ko.report.colMethod}</th>
                      <th className="py-2 pr-4 font-medium">URL</th>
                      <th className="py-2 pr-4 font-medium">{ko.runDetail.colRequests}</th>
                      <th className="py-2 pr-4 font-medium">{ko.runDetail.colErrors}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {stepOrder.map((s, idx) => {
                      const totals = stepTotals.get(s.id);
                      const resolved = resolveForDisplay(s.url, envMap);
                      return (
                        <tr key={s.id} className="border-b border-slate-100">
                          <td className="py-2 pr-4 text-slate-500">{idx + 1}</td>
                          <td className="py-2 pr-4 font-medium">{s.name}</td>
                          <td className="py-2 pr-4 font-mono text-xs">{s.method}</td>
                          <td className="py-2 pr-4 font-mono text-xs break-all">
                            <div>{resolved}</div>
                            {resolved !== s.url && (
                              <div className="text-slate-500 text-[10px]">template: {s.url}</div>
                            )}
                          </td>
                          <td className="py-2 pr-4">{totals?.count ?? 0}</td>
                          <td className="py-2 pr-4">{totals?.errors ?? 0}</td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
            </PageSection>
          )}

          <h3 className="text-lg font-semibold mb-2">{ko.runDetail.metricWindowsTitle}</h3>
          {!metrics.data || metrics.data.windows.length === 0 ? (
            <p className="text-slate-500 text-sm">
              {terminal ? ko.runDetail.noMetrics : ko.runDetail.waitingFirstBatch}
            </p>
          ) : (
            <div className="overflow-x-auto">
              <table className="min-w-full text-sm">
                <thead className="border-b border-slate-200 text-left text-slate-600">
                  <tr>
                    <th className="py-2 pr-4 font-medium">{ko.report.colSecond}</th>
                    <th className="py-2 pr-4 font-medium">{ko.report.colStep}</th>
                    <th className="py-2 pr-4 font-medium">{ko.report.colCount}</th>
                    <th className="py-2 pr-4 font-medium">{ko.report.colErrors}</th>
                    <th className="py-2 pr-4 font-medium">{ko.report.colStatusCodes}</th>
                  </tr>
                </thead>
                <tbody>
                  {metrics.data.windows.map((w) => {
                    const meta = stepMap.get(w.step_id);
                    return (
                      <tr key={`${w.ts_second}-${w.step_id}`} className="border-b border-slate-100">
                        <td className="py-2 pr-4 font-mono">{w.ts_second}</td>
                        <td className="py-2 pr-4">
                          {meta ? (
                            <span>
                              <span className="font-medium">{meta.name}</span>{" "}
                              <span className="font-mono text-xs text-slate-500">
                                {meta.method} {resolveForDisplay(meta.url, envMap)}
                              </span>
                            </span>
                          ) : (
                            <span className="font-mono text-xs">{w.step_id}</span>
                          )}
                        </td>
                        <td className="py-2 pr-4">{w.count}</td>
                        <td className="py-2 pr-4">{w.error_count}</td>
                        <td className="py-2 pr-4 font-mono text-xs">
                          {Object.entries(w.status_counts)
                            .map(([s, c]) => `${s}:${c}`)
                            .join(" ")}
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
          )}
        </>
      )}
    </div>
  );
}

/** 프로필 구역의 부하 줄 — 그 run의 부하 모드가 실제로 쓰는 값만 적는다.
 *  곡선·열린·계단 run은 서버가 `vus: 0`·`duration_seconds: 0`으로 저장하므로 그 두 값을
 *  그대로 찍지 않는다(길이는 `profileDurationSeconds`). 모드 판정은 `deriveLoadMode` 단일 소스. */
function ProfileLoadLines({
  profile,
  durationSeconds,
}: {
  profile: Parameters<typeof profileSummary>[0] &
    Partial<Pick<Profile, "ramp_up_seconds" | "max_in_flight">>;
  durationSeconds: number;
}) {
  const { loadModel, rateMode } = deriveLoadMode(profile);
  const duration = <li>duration = {durationSeconds}s</li>;
  const steadyLine = profile.steady ? (
    <li>
      {ko.runDetail.profileSteady(profile.steady.ramp_seconds, profile.steady.discard_seconds)}
    </li>
  ) : null;
  const maxInFlight =
    profile.max_in_flight != null ? <li>max_in_flight = {profile.max_in_flight}</li> : null;
  if (rateMode === "mix") {
    return (
      <>
        <li>{profileSummary(profile)}</li>
        {duration}
        {maxInFlight}
      </>
    );
  }
  if (loadModel === "open") {
    return (
      <>
        {rateMode === "stair" && profile.stair ? (
          <li>
            stair ={" "}
            {ko.runDetail.profileStair(
              profile.stair.targets.length,
              Math.max(...profile.stair.targets),
              profile.stair.hold_seconds,
              profile.stair.ramp_seconds,
            )}
          </li>
        ) : rateMode !== "fixed" ? (
          <li>
            stages ={" "}
            {ko.runDetail.profileRateStages(
              Math.max(...(profile.stages ?? []).map((s) => s.target)),
              (profile.stages ?? []).length,
            )}
          </li>
        ) : (
          <li>target_rps = {fixedTarget(profile) ?? 0}/s</li>
        )}
        {duration}
        {maxInFlight}
        {steadyLine}
      </>
    );
  }
  if (rateMode === "curve") {
    const stages = profile.vu_stages ?? [];
    return (
      <>
        <li>
          vu_stages ={" "}
          {ko.runDetail.profileVuStages(Math.max(...stages.map((s) => s.target)), stages.length)}
        </li>
        {duration}
      </>
    );
  }
  return (
    <>
      <li>vus = {profile.vus}</li>
      {duration}
      <li>ramp_up = {profile.ramp_up_seconds ?? 0}s</li>
      {steadyLine}
    </>
  );
}

const CARD_WHOLE_HELP = {
  label: ko.runDetail.cardWholeHelpLabel,
  text: ko.runDetail.cardWholeHelp,
};

function Card({
  label,
  whole,
  children,
}: {
  label: string;
  /** 상승·버림이 있는 run에서 이 카드가 run 전체 값임을 알리는 표지. */
  whole?: boolean;
  children: React.ReactNode;
}) {
  return (
    <div data-card className="flex flex-col border border-slate-200 rounded-md p-3 bg-white">
      <div className="flex flex-wrap items-center gap-x-1 text-slate-500 text-xs">
        <span>{label}</span>
        {whole && <WholeRunBadge help={CARD_WHOLE_HELP} />}
      </div>
      <div className="mt-auto text-lg font-semibold">{children}</div>
    </div>
  );
}

function EnvBlock({ env }: { env: unknown }) {
  const entries =
    env && typeof env === "object" && !Array.isArray(env)
      ? Object.entries(env as Record<string, unknown>)
      : [];
  return (
    <PageSection ariaLabel={ko.runDetail.envLabel} title={ko.runDetail.envTitle}>
      {entries.length === 0 ? (
        <p className="text-slate-500 text-sm italic">{ko.runDetail.noEnvSent}</p>
      ) : (
        <ul className="text-sm font-mono">
          {entries.map(([k, v]) => (
            <li key={k} className="py-0.5 break-all">
              <span className="text-slate-600">{k}</span>
              <span className="text-slate-400"> = </span>
              <span>{typeof v === "string" ? v : JSON.stringify(v)}</span>
            </li>
          ))}
        </ul>
      )}
    </PageSection>
  );
}
