import { useMemo, useState } from "react";
import { Link, useParams, useSearchParams } from "react-router-dom";
import { useReports, useScenario } from "../api/hooks";
import { api } from "../api/client";
import { downloadFile } from "../api/download";
import { compareReports } from "../compare/compareReports";
import { Breadcrumb, type Crumb } from "../components/Breadcrumb";
import { Callout } from "../components/ui/Callout";
import { CompareMatrix } from "../components/compare/CompareMatrix";
import { CompareOverlaySection } from "../components/compare/CompareOverlaySection";
import { InsightCompareMatrix } from "../components/compare/InsightCompareMatrix";
import { runDisplayLabel } from "../compare/runLabel";
import { basisNotice } from "../compare/basisNotice";
import { connectionModeNotice } from "../compare/connectionModeNotice";
import { latencyBasisNotice } from "../compare/latencyBasisNotice";
import { setupShareNotice } from "../compare/setupShareNotice";
import { LatencyBasisNote } from "../components/compare/LatencyBasisNote";
import { ConnectionModeNote } from "../components/compare/ConnectionModeNote";
import { sampleNotice } from "../compare/sampleNotice";
import { ruleNotice } from "../compare/statusRuleNotice";
import { profileSummary } from "../runs/profileSummary";
import { ko } from "../i18n/ko";
import { parseScenarioDoc } from "../scenario/yamlDoc";
import { flattenHttpSteps, setupSteps } from "../scenario/model";
import { ProfileSchema } from "../api/schemas";
import type { Report } from "../api/schemas";

export function ScenarioComparePage() {
  const { id: scenarioId } = useParams<{ id: string }>();
  const [params, setParams] = useSearchParams();
  const [err, setErr] = useState<string | null>(null);

  const runIds = useMemo(
    () =>
      (params.get("runs") ?? "")
        .split(",")
        .map((s) => s.trim())
        .filter(Boolean),
    [params],
  );

  const baseline = params.get("baseline") ?? runIds[0] ?? "";

  const results = useReports(runIds);
  const scenario = useScenario(scenarioId);

  const crumbs: Crumb[] = [
    { label: ko.nav.scenarios, to: "/" },
    {
      label: scenario.data?.name ?? scenarioId?.slice(0, 8) ?? "",
      to: `/scenarios/${scenarioId}`,
    },
    { label: ko.breadcrumb.runs, to: `/scenarios/${scenarioId}/runs` },
    { label: ko.breadcrumb.compare },
  ];

  if (runIds.length < 2) {
    return (
      <div className="p-6">
        <Breadcrumb items={crumbs} />
        <p className="text-slate-600">비교하려면 런을 2개 이상 선택하세요</p>
      </div>
    );
  }

  const isLoading = results.some((r) => r.isLoading);
  const isError = results.some((r) => r.isError);

  if (isLoading) {
    return (
      <div className="p-6">
        <Breadcrumb items={crumbs} />
        <p role="status" className="text-slate-600">
          비교할 런 리포트를 불러오는 중…
        </p>
      </div>
    );
  }

  if (isError) {
    const errorResult = results.find((r) => r.isError);
    const msg = errorResult?.error instanceof Error ? errorResult.error.message : "알 수 없는 오류";
    return (
      <div className="p-6">
        <Breadcrumb items={crumbs} />
        <Callout variant="error" role="alert">
          리포트 로드 실패: {msg}
        </Callout>
      </div>
    );
  }

  const reports = results.map((r) => r.data as Report);

  return (
    <ScenarioCompareInner
      scenarioId={scenarioId!}
      runIds={runIds}
      baseline={baseline}
      reports={reports}
      crumbs={crumbs}
      err={err}
      setErr={setErr}
      onBaselineChange={(rid) => setParams({ runs: runIds.join(","), baseline: rid })}
    />
  );
}

type InnerProps = {
  scenarioId: string;
  runIds: string[];
  baseline: string;
  reports: Report[];
  crumbs: Crumb[];
  err: string | null;
  setErr: (e: string | null) => void;
  onBaselineChange: (rid: string) => void;
};

function ScenarioCompareInner({
  scenarioId,
  runIds,
  baseline,
  reports,
  crumbs,
  err,
  setErr,
  onBaselineChange,
}: InnerProps) {
  const result = useMemo(() => compareReports(reports, baseline), [reports, baseline]);

  // Build step label map from baseline scenario_yaml
  const stepLabelMap = useMemo(() => {
    const m = new Map<string, string>();
    const baselineReport = reports.find((r) => r.run.id === baseline) ?? reports[0];
    const parsed = parseScenarioDoc(baselineReport.scenario_yaml);
    if ("model" in parsed) {
      for (const s of flattenHttpSteps(parsed.model.steps)) {
        const label = s.name?.trim() ? s.name.trim() : `${s.request.method} ${s.request.url}`;
        m.set(s.id, label);
      }
    }
    return m;
  }, [reports, baseline]);

  // Setup-step names: kept apart from stepLabelMap so a shared id never renames a main-step row.
  // Baseline first, then the other runs in order; the first name seen for an id wins.
  const setupLabelMap = useMemo(() => {
    const m = new Map<string, string>();
    const baselineReport = reports.find((r) => r.run.id === baseline) ?? reports[0];
    for (const rep of [baselineReport, ...reports.filter((r) => r !== baselineReport)]) {
      const parsed = parseScenarioDoc(rep.scenario_yaml);
      if (!("model" in parsed)) continue;
      for (const s of setupSteps(parsed.model)) {
        if (m.has(s.id)) continue;
        m.set(s.id, s.name?.trim() ? s.name.trim() : `${s.request.method} ${s.request.url}`);
      }
    }
    return m;
  }, [reports, baseline]);

  // Apply friendly labels to step rows
  const labeledResult = useMemo(
    () => ({
      ...result,
      steps: result.steps.map((row) => ({
        ...row,
        label: stepLabelMap.get(row.label) ?? row.label,
      })),
      setup: result.setup.map((row) => {
        if (row.metric === "setup_ok") return { ...row, label: ko.compare.setupOk };
        if (row.metric === "setup_failed") return { ...row, label: ko.compare.setupFailed };
        if (row.id === undefined) return row;
        const name = setupLabelMap.get(row.id) ?? row.id;
        return {
          ...row,
          label:
            row.metric === "setup_errors"
              ? ko.compare.setupStepErrors(name)
              : ko.compare.setupStepP95(name),
        };
      }),
    }),
    [result, stepLabelMap, setupLabelMap],
  );

  // Run column labels: user label if set, else short human id (run-identity US1)
  const runLabels = useMemo<Record<string, string>>(() => {
    const labels: Record<string, string> = {};
    for (const id of runIds) {
      labels[id] = runDisplayLabel(id, reports.find((r) => r.run.id === id)?.run.label);
    }
    return labels;
  }, [runIds, reports]);

  const notice = useMemo(() => basisNotice(reports, runLabels), [reports, runLabels]);
  const latencyBasisMismatch = useMemo(
    () => latencyBasisNotice(reports, baseline),
    [reports, baseline],
  );
  const connectionModeMismatch = useMemo(
    () => connectionModeNotice(reports, baseline),
    [reports, baseline],
  );
  const setupShareMismatch = useMemo(
    () => setupShareNotice(reports, baseline),
    [reports, baseline],
  );
  const sampleNote = useMemo(() => sampleNotice(reports), [reports]);
  const ruleNote = useMemo(() => ruleNotice(reports), [reports]);

  // Run column sublines: created-at timestamp + profile summary (run-identity US1/US6).
  // fail-soft — an unparseable profile still shows the timestamp alone.
  const runSublines = useMemo<Record<string, string>>(() => {
    const m: Record<string, string> = {};
    for (const rep of reports) {
      const parsed = ProfileSchema.safeParse(rep.run.profile);
      const ts = new Date(rep.run.created_at).toLocaleString();
      m[rep.run.id] = parsed.success ? `${ts} · ${profileSummary(parsed.data)}` : ts;
    }
    return m;
  }, [reports]);

  const handleExportCsv = () => {
    downloadFile(
      api.compareCsvUrl(scenarioId, runIds, baseline),
      "comparison.csv",
      "text/csv",
    ).catch((e) => setErr((e as Error).message));
  };

  const handleExportXlsx = () => {
    downloadFile(
      api.compareXlsxUrl(scenarioId, runIds, baseline),
      "comparison.xlsx",
      "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    ).catch((e) => setErr((e as Error).message));
  };

  const handleExportInsightsCsv = () => {
    downloadFile(
      api.compareInsightsCsvUrl(scenarioId, runIds, baseline),
      "comparison-insights.csv",
      "text/csv",
    ).catch((e) => setErr((e as Error).message));
  };

  return (
    <div className="p-6 max-w-6xl">
      <Breadcrumb items={crumbs} />
      {/* Page header */}
      <div className="flex items-center justify-between mb-6">
        <div className="flex items-center gap-3">
          <h2 className="text-xl font-semibold">런 비교</h2>
          <span className="text-sm text-slate-500">{runIds.length}개 런</span>
        </div>
        <div className="flex gap-2">
          <Link
            to={`/scenarios/${scenarioId}/compare/print?${new URLSearchParams({
              runs: runIds.join(","),
              baseline,
            }).toString()}`}
            className="px-3 py-1.5 text-sm border border-slate-300 dark:border-slate-600 rounded hover:bg-slate-50 dark:hover:bg-slate-800"
          >
            {ko.print.cmp.page.openPrint}
          </Link>
          <button
            type="button"
            onClick={handleExportCsv}
            className="px-3 py-1.5 text-sm border border-slate-300 dark:border-slate-600 rounded hover:bg-slate-50 dark:hover:bg-slate-800"
          >
            Export CSV
          </button>
          <button
            type="button"
            onClick={handleExportXlsx}
            className="px-3 py-1.5 text-sm border border-slate-300 dark:border-slate-600 rounded hover:bg-slate-50 dark:hover:bg-slate-800"
          >
            Export XLSX
          </button>
          <button
            type="button"
            onClick={handleExportInsightsCsv}
            className="px-3 py-1.5 text-sm border border-slate-300 dark:border-slate-600 rounded hover:bg-slate-50 dark:hover:bg-slate-800"
          >
            Export 인사이트 CSV
          </button>
        </div>
      </div>

      {/* Error banner for export failures */}
      {err && (
        <Callout variant="error" role="alert" className="mb-4">
          내보내기 실패: {err}
          <button
            type="button"
            onClick={() => setErr(null)}
            className="ml-2 underline text-red-600"
          >
            닫기
          </button>
        </Callout>
      )}

      {notice && (
        <Callout variant="info" role="status" className="mb-4">
          {notice}
        </Callout>
      )}

      {latencyBasisMismatch && (
        <LatencyBasisNote notice={latencyBasisMismatch} labels={runLabels} />
      )}
      {connectionModeMismatch && (
        <ConnectionModeNote notice={connectionModeMismatch} labels={runLabels} />
      )}
      {setupShareMismatch && (
        <div className="mb-4">
          <Callout variant="warn" role="status">
            {setupShareMismatch.text}
          </Callout>
        </div>
      )}

      {sampleNote && (
        <Callout variant="info" role="status" className="mb-4">
          {sampleNote}
        </Callout>
      )}

      {ruleNote && (
        <Callout variant="info" role="status" className="mb-4">
          {ruleNote}
        </Callout>
      )}

      <CompareMatrix
        result={labeledResult}
        labels={runLabels}
        sublines={runSublines}
        onBaselineChange={onBaselineChange}
      />

      <CompareOverlaySection reports={reports} baselineIdx={result.baselineIdx} />

      <InsightCompareMatrix reports={reports} stepLabelMap={stepLabelMap} labels={runLabels} />
    </div>
  );
}
