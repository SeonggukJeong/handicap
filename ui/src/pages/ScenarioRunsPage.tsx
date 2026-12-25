import { useEffect, useMemo, useRef, useState } from "react";
import { Link, useNavigate, useParams, useSearchParams } from "react-router-dom";
import { api, PoolCapacityError } from "../api/client";
import { withExplicitBasis } from "../api/latencyBasis";
import { downloadFile } from "../api/download";
import {
  useCreateRun,
  useJenniferConnection,
  useScenario,
  useScenarioRuns,
  useUpdateRunLabel,
} from "../api/hooks";
import { formatDurationKo } from "../i18n/duration";
import { useNow } from "../hooks/useNow";
import { runDuration } from "../runs/runDuration";
import {
  envValueToRecord,
  normalizeProfile,
  type RunPrefill,
} from "../api/runPrefill";
import type { Run } from "../api/schemas";
import { Callout } from "../components/ui/Callout";
import { Input } from "../components/ui/Input";
import { Breadcrumb } from "../components/Breadcrumb";
import { Button } from "../components/Button";
import { EmptyState } from "../components/EmptyState";
import { RerunCapacityGuard } from "../components/run/RerunCapacityGuard";
import { RunDialog } from "../components/run/RunDialog";
import { RunListControls } from "../components/run/RunListControls";
import { StatusBadge } from "../components/StatusBadge";
import { AutoStopBadge } from "../components/AutoStopBadge";
import { classifyRunStall } from "../api/runStall";
import { VerdictBadge } from "../components/VerdictBadge";
import { RunVuCell } from "../components/run/RunVuCell";
import { ko } from "../i18n/ko";
import { scenarioHasLoop } from "../scenario/model";
import { parseScenarioDoc } from "../scenario/yamlDoc";
import { runDisplayLabel, runShortLabel, RUN_LABEL_MAX_CHARS } from "../compare/runLabel";
import {
  DEFAULT_SORT,
  filterRuns,
  parseRunControls,
  promoteSort,
  serializeRunControls,
  sortRuns,
  type SortField,
} from "../runs/runFilterSort";

/** Snapshot we keep in state for the open prefill dialog. */
type PrefillState = {
  /** Stable key for RunDialog `key=` prop (prevents stale form on row change). */
  runId: string;
  /** The scenario YAML snapshot the run was executed against (drift check). */
  runScenarioYaml: string;
  /** Already-normalised profile + decoded env for RunDialog `initial=`. */
  prefill: RunPrefill;
};

export function ScenarioRunsPage() {
  const { id } = useParams<{ id: string }>();
  const navigate = useNavigate();
  const [searchParams, setSearchParams] = useSearchParams();
  const scenario = useScenario(id);
  const runs = useScenarioRuns(id);
  const createRun = useCreateRun();
  const rerunBtnRef = useRef<HTMLButtonElement | null>(null);
  const jenniferQ = useJenniferConnection();
  const updateLabel = useUpdateRunLabel();
  const [showDialog, setShowDialog] = useState(false);
  const [prefillState, setPrefillState] = useState<PrefillState | null>(null);
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set());
  const [exportErr, setExportErr] = useState<string | null>(null);
  // run-identity Task 8: 목록 인라인 라벨 편집(US4) — 페이지 레벨 1쌍(한 번에 한 행 편집).
  const [editingLabelId, setEditingLabelId] = useState<string | null>(null);
  const [labelDraft, setLabelDraft] = useState("");
  // 최종 리뷰 I1/M2 fix: RunDetailPage.tsx의 labelEscapedRef 패턴 미러(ESC 커밋 억제).
  const labelEscapedRef = useRef(false);

  // onSuccess에서만 편집 종료=draft 폐기 — invalidate 재페치가 서버 값을 렌더하게 한다
  // (per-row stale draft 함정 회피, brief Step 4 이빨 실증 대상).
  //
  // 최종 리뷰 I1 fix: ① no-op 가드 — draft가 기존 라벨과 같으면 PUT을 생략하고 그 행만
  // 즉시 닫는다(무변경 blur가 불필요한 네트워크·invalidate·실패 배너를 만드는 것 방지).
  // ② onSuccess는 행-스코프(cur===r.id일 때만 닫음) — 행 A 편집 중 행 B로 옮겨가면 A의
  // blur가 A의 PUT을 쏘지만, 그 응답이 늦게 도착했을 때 이미 열려 있는 B의 편집기를
  // 잘못 닫아버리면 안 된다.
  function commitLabel(r: Run) {
    if (labelEscapedRef.current) {
      labelEscapedRef.current = false;
      setEditingLabelId((cur) => (cur === r.id ? null : cur));
      return;
    }
    const next = labelDraft.trim() || null;
    if (next === (r.label ?? null)) {
      setEditingLabelId((cur) => (cur === r.id ? null : cur));
      return;
    }
    updateLabel.mutate(
      { id: r.id, scenarioId: r.scenario_id, label: next },
      { onSuccess: () => setEditingLabelId((cur) => (cur === r.id ? null : cur)) },
    );
  }

  const hasRunning = runs.data?.runs.some((r) => r.status === "running") ?? false;
  const now = useNow(hasRunning ? 1000 : null);

  const { filter, sort: parsedSort } = parseRunControls(searchParams);
  const sortKeys = parsedSort.length ? parsedSort : DEFAULT_SORT;
  const dateNow = now; // useNow snapshot; date boundaries re-eval on filter/URL change/refetch

  const applyControls = (next: { filter: typeof filter; sort: typeof sortKeys }) => {
    const sp = serializeRunControls(next.filter, next.sort);
    // preserve unrelated params (e.g. ?retry=) that this page also reads
    const retry = searchParams.get("retry");
    if (retry) sp.set("retry", retry);
    setSearchParams(sp, { replace: true });
  };
  const onHeaderSort = (field: SortField) =>
    applyControls({ filter, sort: promoteSort(sortKeys, field) });

  // Parse the scenario YAML once for both hasLoop + DataBindingPanel.
  // Parse failures fall back to null (no binding panel, no cap UI).
  const parsedScenario = useMemo(() => {
    const yaml = scenario.data?.yaml;
    if (!yaml) return null;
    const parsed = parseScenarioDoc(yaml);
    return "model" in parsed ? parsed.model : null;
  }, [scenario.data?.yaml]);

  const hasLoop = scenarioHasLoop(parsedScenario?.steps ?? []);

  // ?retry=<runId> deep-link: open the dialog prefilled from that run.
  // consumedRetry guards against re-opening when the runs list refetches
  // (createRun invalidates the query → refetch → effect re-fires with fresh
  // runs.data reference → would re-open a dialog the user just cancelled).
  const retryId = searchParams.get("retry");
  const consumedRetry = useRef<string | null>(null);
  useEffect(() => {
    if (!retryId || !runs.data) return;
    if (consumedRetry.current === retryId) return;
    const target = runs.data.runs.find((r) => r.id === retryId);
    if (target) {
      // Re-navigating to the same ?retry=<id> URL within this component's
      // lifetime will NOT re-open the dialog (the ref already consumed that id);
      // use the row's 다시 실행 button to re-open.
      consumedRetry.current = retryId;
      createRun.reset();
      setPrefillState({
        runId: target.id,
        runScenarioYaml: target.scenario_yaml,
        prefill: {
          profile: normalizeProfile(target.profile),
          env: envValueToRecord(target.env),
          label: target.label,
        },
      });
      setShowDialog(true);
    }
    // createRun is in deps for exhaustive-deps; the consumedRetry guard above
    // makes re-fires (from createRun's identity changing) a no-op per retryId.
  }, [retryId, runs.data, createRun]);

  function openBlank() {
    createRun.reset();
    setPrefillState(null);
    setShowDialog(true);
  }

  const isTerminal = (s: string) => ["completed", "failed", "aborted"].includes(s);

  function toggleSelect(runId: string) {
    setSelectedIds((prev) => {
      const next = new Set(prev);
      if (next.has(runId)) {
        next.delete(runId);
      } else {
        next.add(runId);
      }
      return next;
    });
  }

  if (scenario.isLoading) return <p className="text-slate-500">{ko.common.loading}</p>;
  if (scenario.error) return <Callout variant="error">{(scenario.error as Error).message}</Callout>;
  if (!scenario.data) return <p className="text-slate-500">{ko.common.notFound}</p>;

  const scenarioChanged = !!prefillState && prefillState.runScenarioYaml !== scenario.data.yaml;

  return (
    <div>
      <Breadcrumb
        items={[
          { label: ko.nav.scenarios, to: "/" },
          { label: scenario.data.name, to: `/scenarios/${scenario.data.id}` },
          { label: ko.breadcrumb.runs },
        ]}
      />
      <div className="flex items-center justify-between gap-4 mb-4">
        <h2
          className="min-w-0 truncate text-xl font-semibold"
          title={`${ko.pages.runsTitle} · ${scenario.data.name}`}
        >
          {ko.pages.runsTitle} · {scenario.data.name}
        </h2>
        {!showDialog && (
          <Button className="shrink-0 whitespace-nowrap" onClick={openBlank}>
            {ko.pages.runScenario}
          </Button>
        )}
      </div>

      {showDialog && !jenniferQ.isLoading && (
        <div className="mb-6">
          <RunDialog
            key={prefillState ? prefillState.runId : "new"}
            scenarioId={scenario.data.id}
            hasLoop={hasLoop}
            scenario={parsedScenario}
            initial={prefillState?.prefill}
            scenarioChangedWarning={scenarioChanged}
            jenniferConnection={jenniferQ.data ?? { registered: false }}
            onCreated={(runId) => {
              setShowDialog(false);
              setPrefillState(null);
              navigate(`/runs/${runId}`);
            }}
            onCancel={() => {
              setShowDialog(false);
              setPrefillState(null);
            }}
          />
        </div>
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

      {updateLabel.error && (
        <Callout variant="error" role="alert" className="mb-4">
          {ko.runFilter.labelSaveFail}: {(updateLabel.error as Error).message}
        </Callout>
      )}

      {runs.isLoading && <p className="text-slate-500">{ko.common.loadingRuns}</p>}
      {runs.data && runs.data.runs.length === 0 && (
        <EmptyState
          body={ko.empty.runs}
          action={
            !showDialog ? (
              <button
                type="button"
                onClick={openBlank}
                className="text-slate-700 underline hover:text-slate-900"
              >
                {ko.empty.runsCta} →
              </button>
            ) : undefined
          }
        />
      )}
      {runs.data &&
        runs.data.runs.length > 0 &&
        (() => {
          const allRuns = runs.data!.runs as Run[]; // Zod .default() input-type leak workaround
          const visible = sortRuns(filterRuns(allRuns, filter, dateNow), sortKeys);
          const selected = allRuns.filter((r) => selectedIds.has(r.id)); // R16: over full set
          const n = selected.length;
          const baseline =
            n > 0
              ? selected.reduce((oldest, r) => (r.created_at < oldest.created_at ? r : oldest)).id
              : "";
          return (
            <>
              <RunListControls
                filter={filter}
                sort={sortKeys}
                total={allRuns.length}
                shown={visible.length}
                onChange={applyControls}
              />
              {n >= 1 && (
                <div className="mb-3 flex flex-wrap items-center gap-3 text-sm">
                  {n > 50 ? (
                    <span className="text-red-600">최대 50개까지 선택할 수 있습니다.</span>
                  ) : n > 5 ? (
                    <>
                      <span className="text-slate-600">
                        화면에선 5개까지 비교됩니다. 전체는 Export로 보세요.
                      </span>
                      <button
                        type="button"
                        onClick={() =>
                          downloadFile(
                            api.compareXlsxUrl(
                              id!,
                              selected.map((r) => r.id),
                              baseline,
                            ),
                            "comparison.xlsx",
                            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
                          ).catch((e) => setExportErr((e as Error).message))
                        }
                        className="rounded border border-slate-300 bg-white px-3 py-1 hover:bg-slate-50"
                      >
                        Export XLSX
                      </button>
                      <button
                        type="button"
                        disabled
                        className="rounded bg-slate-100 px-3 py-1 text-slate-400 disabled:opacity-50"
                      >
                        {`비교 (${n})`}
                      </button>
                    </>
                  ) : n >= 2 ? (
                    <button
                      type="button"
                      onClick={() =>
                        navigate(
                          `/scenarios/${id}/compare?runs=${selected.map((r) => r.id).join(",")}&baseline=${baseline}`,
                        )
                      }
                      className="rounded bg-accent-600 px-3 py-1 text-white hover:bg-accent-700"
                    >
                      {`비교 (${n})`}
                    </button>
                  ) : (
                    <span className="text-slate-500">비교하려면 2개 이상 선택</span>
                  )}
                  {exportErr && (
                    <span role="alert" className="text-red-600">
                      {exportErr}
                    </span>
                  )}
                </div>
              )}
              <div className="overflow-x-auto">
                <table className="min-w-full text-sm">
                  <thead className="border-b border-slate-200 text-left text-slate-600">
                    <tr>
                      <th className="py-2 pr-2 font-medium">비교</th>
                      <th className="py-2 pr-4 font-medium">{ko.runFilter.labelCol}</th>
                      <SortableTh
                        field="status"
                        label={ko.runFilter.statusLabel}
                        sort={sortKeys}
                        onSort={onHeaderSort}
                      />
                      <SortableTh
                        field="verdict"
                        label={ko.runFilter.verdictLabel}
                        sort={sortKeys}
                        onSort={onHeaderSort}
                      />
                      <SortableTh
                        field="vu"
                        label={ko.report.colVus}
                        sort={sortKeys}
                        onSort={onHeaderSort}
                      />
                      <SortableTh
                        field="duration"
                        label={ko.report.colDuration}
                        sort={sortKeys}
                        onSort={onHeaderSort}
                      />
                      <SortableTh
                        field="created"
                        label={ko.report.colCreated}
                        sort={sortKeys}
                        onSort={onHeaderSort}
                      />
                      <th />
                    </tr>
                  </thead>
                  <tbody>
                    {visible.map((r) => {
                      const normalised = normalizeProfile(r.profile);
                      const env = envValueToRecord(r.env);
                      const duration = runDuration(r);
                      const stall = classifyRunStall(
                        r.status,
                        r.started_at ?? r.created_at,
                        r.last_metric_ts ?? null,
                        now,
                      );
                      return (
                        <tr key={r.id} className="border-b border-slate-100">
                          <td className="py-3 pr-2">
                            <input
                              type="checkbox"
                              checked={selectedIds.has(r.id)}
                              disabled={!isTerminal(r.status)}
                              onChange={() => toggleSelect(r.id)}
                              aria-label={ko.report.selectRunAria(r.id)}
                            />
                          </td>
                          <td className="py-3 pr-4">
                            {editingLabelId === r.id ? (
                              <Input
                                value={labelDraft}
                                onChange={(e) => setLabelDraft(e.target.value)}
                                maxLength={RUN_LABEL_MAX_CHARS}
                                aria-label={ko.runFilter.labelEditAria(
                                  runDisplayLabel(r.id, r.label),
                                )}
                                onKeyDown={(e) => {
                                  if (e.key === "Enter") commitLabel(r);
                                  if (e.key === "Escape") {
                                    labelEscapedRef.current = true;
                                    setEditingLabelId(null);
                                  }
                                }}
                                onBlur={() => commitLabel(r)}
                                autoFocus
                              />
                            ) : (
                              <button
                                type="button"
                                onClick={() => {
                                  // 재리뷰 gap fix: RunDetailPage.tsx startLabelEdit()의
                                  // labelEscapedRef 리셋을 미러 — 없으면 ESC 후 blur가
                                  // 발화하지 않는 브라우저에서 플래그가 true로 남아 *다음*
                                  // 정상 편집의 commitLabel이 escape 분기를 타 조용히 버려진다.
                                  labelEscapedRef.current = false;
                                  setEditingLabelId(r.id);
                                  setLabelDraft(r.label ?? "");
                                }}
                                className="max-w-[16rem] truncate block text-left hover:underline"
                                title={r.label ?? undefined}
                                aria-label={ko.runFilter.labelEditAria(
                                  runDisplayLabel(r.id, r.label),
                                )}
                              >
                                {r.label ? (
                                  r.label
                                ) : (
                                  <span className="font-mono text-slate-400">
                                    {runShortLabel(r.id)}
                                  </span>
                                )}
                              </button>
                            )}
                          </td>
                          <td className="py-3 pr-4">
                            <StatusBadge status={r.status} />
                            <AutoStopBadge run={r} />
                            {stall.kind !== "none" && (
                              <span
                                className="ml-1 inline-block rounded bg-amber-100 px-1.5 py-0.5 text-xs text-amber-800"
                                title={
                                  stall.kind === "midrun"
                                    ? ko.runStall.badgeTitleMidrun(
                                        formatDurationKo(stall.silentSeconds),
                                      )
                                    : ko.runStall.badgeTitleStartup
                                }
                              >
                                ⚠ {ko.runStall.badge}
                              </span>
                            )}
                          </td>
                          <td className="py-3 pr-4">
                            <VerdictBadge verdict={r.verdict} />
                          </td>
                          <td className="py-3 pr-4">
                            <RunVuCell profile={r.profile} />
                          </td>
                          <td className="py-3 pr-4">
                            {duration.seconds}s
                            {duration.planned != null && (
                              <span className="ml-1 text-xs text-slate-500">
                                / {ko.runDetail.plannedDuration(duration.planned)}
                              </span>
                            )}
                            {r.status === "running" && (
                              <span className="ml-1 text-xs text-slate-500">
                                ·{" "}
                                {ko.runDetail.elapsed(
                                  formatDurationKo((now - (r.started_at ?? r.created_at)) / 1000),
                                )}
                              </span>
                            )}
                          </td>
                          <td className="py-3 pr-4 text-slate-600">
                            {new Date(r.created_at).toLocaleString()}
                          </td>
                          <td className="py-3 pr-4 text-right">
                            <div className="flex justify-end gap-3">
                              <button
                                type="button"
                                onClick={() => {
                                  createRun.reset();
                                  setPrefillState({
                                    runId: r.id,
                                    runScenarioYaml: r.scenario_yaml,
                                    prefill: { profile: normalised, env, label: r.label },
                                  });
                                  setShowDialog(true);
                                }}
                                className="text-slate-700 hover:underline"
                              >
                                다시 실행
                              </button>
                              <button
                                type="button"
                                onClick={(e) => {
                                  rerunBtnRef.current = e.currentTarget;
                                  createRun.mutate(
                                    {
                                      scenarioId: r.scenario_id,
                                      profile: withExplicitBasis(normalised),
                                      env,
                                      ...(r.label ? { label: r.label } : {}),
                                    },
                                    { onSuccess: (created) => navigate(`/runs/${created.id}`) },
                                  );
                                }}
                                disabled={createRun.isPending}
                                className="text-slate-700 hover:underline disabled:opacity-50"
                              >
                                즉시 재실행
                              </button>
                              <Link to={`/runs/${r.id}`} className="text-slate-700 hover:underline">
                                view →
                              </Link>
                            </div>
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
              {visible.length === 0 && (
                <p className="mt-3 text-sm text-slate-500">{ko.runFilter.emptyFiltered}</p>
              )}
            </>
          );
        })()}
    </div>
  );
}

function SortableTh({
  field,
  label,
  sort,
  onSort,
}: {
  field: SortField;
  label: string;
  sort: { field: SortField; dir: "asc" | "desc" }[];
  onSort: (f: SortField) => void;
}) {
  const idx = sort.findIndex((k) => k.field === field);
  const active = sort[idx];
  return (
    <th
      className="py-2 pr-4 font-medium"
      aria-sort={active ? (active.dir === "asc" ? "ascending" : "descending") : "none"}
    >
      <button
        type="button"
        onClick={() => onSort(field)}
        aria-label={ko.runSort.sortByHeaderAria(label)}
        className="inline-flex items-center gap-1 hover:text-slate-900"
      >
        {label}
        {active && (
          <span className="text-xs text-accent-600">
            {active.dir === "asc" ? "▲" : "▼"}
            {sort.length > 1 ? idx + 1 : ""}
          </span>
        )}
      </button>
    </th>
  );
}
