import {
  useCallback,
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
} from "react";
import { useRunJennifer } from "../../../api/hooks";
import type { RunJennifer } from "../../../api/jennifer";
import { ko } from "../../../i18n/ko";
import { METRIC_IDS, nearestIndexWithin, stageAt } from "../../../jennifer/report/domainCalc";
import { fmtClock, fmtValue } from "../../../jennifer/report/format";
import { nextHover, type Hover } from "../../../jennifer/report/hover";
import { createPodQueue } from "../../../jennifer/report/podQueue";
import { PodQueueContext } from "../../../jennifer/report/podQueueContext";
import {
  loadPrefs,
  savePrefs,
  type HotBy,
  type HotMode,
  type HoverMode,
  type ViewPrefs,
} from "../../../jennifer/report/viewPrefs";
import { DomainCard } from "./DomainCard";
import { JenniferChart, type ChartLine } from "./JenniferChart";
import { PodListStyle } from "./PodList";
import { C, WRAP } from "./tokens";

const T = ko.jennifer.report;
const HOVER_MODES: HoverMode[] = ["one", "box", "line"];
const HOT_MODES: HotMode[] = ["off", "top3"];
const BY_MODES: HotBy[] = ["cpu", "heap", "mem"];
const LOAD_ID = "load";
const EMPTY: number[] = [];

const S = {
  sect: { display: "flex", flexDirection: "column", gap: 6 },
  h3: { fontSize: 18, fontWeight: 700, margin: 0, color: C.fg },
  fold: {
    position: "relative",
    display: "flex",
    flexWrap: "wrap",
    gap: "4px 12px",
    alignItems: "baseline",
    border: `1px solid ${C.line}`,
    borderRadius: 8,
    background: C.surface,
    padding: "10px 14px",
  },
  foldH3: { margin: 0, fontSize: 15, fontWeight: 700 },
  foldBtn: {
    font: "inherit",
    color: C.accent,
    background: "none",
    border: 0,
    padding: 0,
    cursor: "pointer",
  },
  body: { display: "flex", flexDirection: "column", gap: 16, marginTop: 16 },
  timing: {
    fontSize: 13,
    color: C.muted,
    margin: 0,
    fontVariantNumeric: "tabular-nums",
    ...WRAP,
  },
  timingB: { color: C.fg, fontWeight: 600 },
  note: {
    border: `1px solid ${C.line}`,
    borderLeft: `3px solid ${C.warnFg}`,
    background: C.warnBg,
    color: C.warnFg,
    borderRadius: 6,
    padding: "8px 12px",
    fontSize: 13,
    margin: 0,
    ...WRAP,
  },
  card: {
    background: C.surface,
    border: `1px solid ${C.line}`,
    borderRadius: 8,
    padding: "14px 16px",
    display: "flex",
    flexDirection: "column",
    gap: 12,
    minWidth: 0,
  },
  row: { display: "flex", flexWrap: "wrap", gap: "8px 16px", alignItems: "center" },
  titleWrap: { flex: "1 1 auto", minWidth: 0, fontSize: 15, color: C.fg, ...WRAP },
  h4: { display: "inline", fontSize: 15, fontWeight: 700, margin: 0 },
  lbl: { fontSize: 13, color: C.muted, ...WRAP },
  // 단추마다 제 테두리를 갖고 -1px로 겹친다 — 여러 줄로 감겨도 줄 사이·단추 사이 테두리가 한 줄이다.
  // 안쪽 여백 1px은 겹친 만큼을 되돌린다(한 줄일 때 크기 = 바깥 테두리 하나짜리 묶음과 같다).
  seg: { display: "inline-flex", flexWrap: "wrap", paddingTop: 1, paddingLeft: 1 },
} satisfies Record<string, CSSProperties>;

const FOCUS =
  "focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[color:var(--jn-focus)]";

function segBtnStyle(pressed: boolean, i: number, n: number): CSSProperties {
  return {
    font: "inherit",
    fontSize: 13,
    background: pressed ? C.accent : C.surface,
    color: pressed ? "#fff" : C.fg,
    border: `1px solid ${C.line}`,
    marginTop: -1,
    marginLeft: -1,
    padding: "4px 10px",
    cursor: "pointer",
    whiteSpace: "nowrap",
    borderRadius: n === 1 ? 6 : i === 0 ? "6px 0 0 6px" : i === n - 1 ? "0 6px 6px 0" : 0,
  };
}

const n = (v: number) => v.toLocaleString("ko-KR");

export function JenniferReportSection({ runId }: { runId: string }): JSX.Element | null {
  const q = useRunJennifer(runId);
  const d = q.data;
  if (!d) {
    if (!q.isError) return null;
    return (
      <section aria-label={T.title} className="mb-6" style={S.sect}>
        <h3 style={S.h3}>{T.title}</h3>
        <p role="alert" style={S.note}>
          {T.loadError}
        </p>
      </section>
    );
  }
  if (d.snapshot === null) {
    return (
      <section aria-label={T.title} className="mb-6" style={S.sect}>
        <h3 style={S.h3}>{T.title}</h3>
        {d.note !== null && (
          <div role="note" style={S.note}>
            {d.note}
          </div>
        )}
      </section>
    );
  }
  // run마다 새로 마운트한다 — 직접 고른 pod·펼친 목록·호출 줄이 다른 run으로 넘어가지 않게.
  return <Loaded key={runId} runId={runId} data={d} snapshot={d.snapshot} />;
}

type Snapshot = NonNullable<RunJennifer["snapshot"]>;

function Loaded({
  runId,
  data,
  snapshot,
}: {
  runId: string;
  data: RunJennifer;
  snapshot: Snapshot;
}): JSX.Element {
  const [prefs, setPrefs] = useState<ViewPrefs>(loadPrefs);
  const [hover, setHover] = useState<Hover | null>(null);
  const bodyId = useId();
  const metricsLblId = useId();
  const hoverLblId = useId();
  const hotLblId = useId();
  const byLblId = useId();
  // 모든 카드가 이 줄 하나를 나눠 쓴다 — pod 호출은 한 번에 하나만 나간다.
  const [podQueue] = useState(() => createPodQueue());

  // 불러온 그대로인 동안(처음 마운트)은 저장하지 않는다 — 바뀐 뒤의 값만 쓴다.
  const loaded = useRef(prefs);
  useEffect(() => {
    if (prefs !== loaded.current) savePrefs(prefs);
  }, [prefs]);

  const update = (change: (prev: ViewPrefs) => ViewPrefs) => setPrefs(change);

  const loadT = data.load?.t_ms ?? EMPTY;
  const loadLine = useMemo<ChartLine>(
    () => ({ label: T.loadSeries, color: C.accent, width: 2, values: data.load?.rps ?? EMPTY }),
    [data.load],
  );
  const onLoadHover = useCallback(
    (ms: number | null) => setHover((prev) => nextHover(prev, ms, LOAD_ID)),
    [],
  );

  const timing = data.timing;
  const pods = data.domains.reduce((s, x) => s + x.pod_count, 0);
  const summary = T.foldSummary(
    data.domains.length,
    pods,
    snapshot.poll_seconds,
    timing?.failed ?? 0,
    timing?.skipped ?? 0,
  );
  const open = prefs.open;
  const endMs = data.end_ms;
  const hasSamples = data.t0_ms !== null && endMs !== null && data.domains.length > 0;

  let clock: string = T.hoverIdle;
  if (hover !== null && endMs !== null) {
    const idx = nearestIndexWithin(loadT, hover.ms, 0, endMs);
    const at = idx >= 0 ? loadT[idx] : hover.ms;
    const { m, s } = fmtClock(at);
    clock = T.hoverClock(
      T.time(m, s),
      stageAt(data.stair_bounds_ms, at),
      fmtValue(idx >= 0 ? (loadLine.values[idx] ?? null) : null, 0),
    );
  }

  return (
    <PodQueueContext.Provider value={podQueue}>
      <section
        aria-label={T.title}
        className="mb-6"
        style={{ "--jn-focus": C.accent } as CSSProperties}
      >
        <div style={S.fold}>
          <h3 style={S.foldH3}>
            <button
              type="button"
              aria-expanded={open}
              aria-controls={open ? bodyId : undefined}
              aria-label={T.toggleAria(open)}
              onClick={() => update((p) => ({ ...p, open: !p.open }))}
              className={`rounded-[4px] after:absolute after:inset-0 after:content-[''] ${FOCUS}`}
              style={S.foldBtn}
            >
              <span aria-hidden="true">{open ? "▾ " : "▸ "}</span>
              {T.title}
            </button>
          </h3>
          <span style={S.lbl}>{summary}</span>
        </div>
        {open && (
          <div id={bodyId} style={S.body}>
            <PodListStyle />
            <div style={S.sect}>
              {timing !== null && (
                <p style={S.timing}>
                  {T.timingLead}
                  <b style={S.timingB}>{T.pollUnit(n(snapshot.poll_seconds))}</b>
                  {timing.elapsed_ms !== null ? (
                    <>
                      {T.elapsedLead}
                      <b style={S.timingB}>{T.elapsedMs(n(timing.elapsed_ms.median))}</b>
                      {T.elapsedRange(n(timing.elapsed_ms.min), n(timing.elapsed_ms.max))}
                    </>
                  ) : (
                    T.elapsedNone
                  )}
                  {T.failedLead}
                  <b style={S.timingB}>{T.times(n(timing.failed))}</b>
                  {T.skippedLead}
                  <b style={S.timingB}>{T.times(n(timing.skipped))}</b>
                </p>
              )}
              {hasSamples && (
                <p style={S.timing}>
                  {T.lagHint}
                  {data.clock_note && (
                    <>
                      {" "}
                      <span>{T.clockNote}</span>
                    </>
                  )}
                </p>
              )}
              {data.note !== null && (
                <div role="note" style={S.note}>
                  {data.note}
                </div>
              )}
              {data.collecting && (
                <p role="status" style={S.timing}>
                  {T.collecting}
                </p>
              )}
            </div>
            {hasSamples && endMs !== null && (
              <>
                <section aria-label={T.loadTitle} style={S.card}>
                  <div style={S.row}>
                    <div style={S.titleWrap}>
                      <h4 style={S.h4}>{T.loadTitle}</h4> <span style={S.lbl}>{T.loadSub}</span>
                    </div>
                    <span style={S.lbl}>{clock}</span>
                  </div>
                  <JenniferChart
                    title={T.loadChartTitle}
                    unit={T.loadChartUnit}
                    tMs={loadT}
                    endMs={endMs}
                    line={loadLine}
                    stairBoundsMs={data.stair_bounds_ms}
                    stageLabels
                    fallbackWidth={1100}
                    hoverMs={hover?.ms ?? null}
                    onHover={onLoadHover}
                    showValues={
                      prefs.hover === "one"
                        ? hover?.chartId === LOAD_ID
                          ? "box"
                          : "none"
                        : prefs.hover
                    }
                    failedText={T.failedSlot}
                    noValueText={T.noValue}
                  />
                </section>
                <div style={S.card}>
                  <div style={S.row}>
                    <span id={hotLblId} style={S.lbl}>
                      {T.hotLabel}
                    </span>
                    <div role="group" aria-labelledby={hotLblId} style={S.seg}>
                      {HOT_MODES.map((mode, i) => {
                        const on = prefs.hot === mode;
                        return (
                          <button
                            key={mode}
                            type="button"
                            aria-pressed={on}
                            onClick={() => update((p) => ({ ...p, hot: mode }))}
                            className={`focus-visible:relative focus-visible:z-10 ${FOCUS}`}
                            style={segBtnStyle(on, i, HOT_MODES.length)}
                          >
                            {T.hotModes[mode]}
                          </button>
                        );
                      })}
                    </div>
                    <span id={byLblId} style={S.lbl}>
                      {T.byLabel}
                    </span>
                    <div role="group" aria-labelledby={byLblId} style={S.seg}>
                      {BY_MODES.map((mode, i) => {
                        const on = prefs.by === mode;
                        return (
                          <button
                            key={mode}
                            type="button"
                            aria-pressed={on}
                            onClick={() => update((p) => ({ ...p, by: mode }))}
                            className={`focus-visible:relative focus-visible:z-10 ${FOCUS}`}
                            style={segBtnStyle(on, i, BY_MODES.length)}
                          >
                            {T.byModes[mode]}
                          </button>
                        );
                      })}
                    </div>
                  </div>
                  <p style={{ ...S.timing, margin: 0, fontSize: 12 }}>{T.pickHint}</p>
                  <div style={S.row}>
                    <span id={metricsLblId} style={S.lbl}>
                      {T.metricsLabel}
                    </span>
                    <div role="group" aria-labelledby={metricsLblId} style={S.seg}>
                      {METRIC_IDS.map((id, i) => {
                        const on = prefs.metrics[id];
                        return (
                          <button
                            key={id}
                            type="button"
                            aria-pressed={on}
                            onClick={() =>
                              update((p) => ({
                                ...p,
                                metrics: { ...p.metrics, [id]: !p.metrics[id] },
                              }))
                            }
                            className={`focus-visible:relative focus-visible:z-10 ${FOCUS}`}
                            style={segBtnStyle(on, i, METRIC_IDS.length)}
                          >
                            {T.metric[id]}
                          </button>
                        );
                      })}
                    </div>
                    <span id={hoverLblId} style={S.lbl}>
                      {T.hoverLabel}
                    </span>
                    <div role="group" aria-labelledby={hoverLblId} style={S.seg}>
                      {HOVER_MODES.map((mode, i) => {
                        const on = prefs.hover === mode;
                        return (
                          <button
                            key={mode}
                            type="button"
                            aria-pressed={on}
                            onClick={() => update((p) => ({ ...p, hover: mode }))}
                            className={`focus-visible:relative focus-visible:z-10 ${FOCUS}`}
                            style={segBtnStyle(on, i, HOVER_MODES.length)}
                          >
                            {T.hoverModes[mode]}
                          </button>
                        );
                      })}
                    </div>
                  </div>
                </div>
                {data.domains.map((dom) => (
                  <DomainCard
                    key={`${dom.connection_id}:${dom.domain_id}`}
                    runId={runId}
                    collecting={data.collecting}
                    hot={prefs.hot}
                    by={prefs.by}
                    domain={dom}
                    nodeCores={snapshot.node_cores}
                    baseline={snapshot.baselines[String(dom.domain_id)]}
                    endMs={endMs}
                    stairBoundsMs={data.stair_bounds_ms}
                    metrics={prefs.metrics}
                    hover={hover}
                    hoverMode={prefs.hover}
                    setHover={setHover}
                  />
                ))}
              </>
            )}
          </div>
        )}
      </section>
    </PodQueueContext.Provider>
  );
}
