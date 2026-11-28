import { useCallback, useId, useMemo, useState, type CSSProperties } from "react";
import { useRunJennifer } from "../../../api/hooks";
import type { RunJennifer } from "../../../api/jennifer";
import { ko } from "../../../i18n/ko";
import { METRIC_IDS, nearestIndexWithin, stageAt } from "../../../jennifer/report/domainCalc";
import { fmtClock, fmtValue } from "../../../jennifer/report/format";
import {
  loadPrefs,
  savePrefs,
  type HoverMode,
  type ViewPrefs,
} from "../../../jennifer/report/viewPrefs";
import { DomainCard, type Hover } from "./DomainCard";
import { JenniferChart, type ChartLine } from "./JenniferChart";
import { C } from "./tokens";

const T = ko.jennifer.report;
const HOVER_MODES: HoverMode[] = ["one", "box", "line"];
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
  titleWrap: { flex: "1 1 auto", minWidth: 0, fontSize: 15, color: C.fg },
  h4: { display: "inline", fontSize: 15, fontWeight: 700, margin: 0 },
  lbl: { fontSize: 13, color: C.muted },
  seg: { display: "inline-flex", border: `1px solid ${C.line}`, borderRadius: 6 },
} satisfies Record<string, CSSProperties>;

const FOCUS =
  "focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[color:var(--jn-focus)]";

function segBtnStyle(pressed: boolean, i: number, n: number): CSSProperties {
  return {
    font: "inherit",
    fontSize: 13,
    background: pressed ? C.accent : C.surface,
    color: pressed ? "#fff" : C.fg,
    border: 0,
    borderLeft: i > 0 ? `1px solid ${C.line}` : 0,
    padding: "4px 10px",
    cursor: "pointer",
    borderRadius: n === 1 ? 5 : i === 0 ? "5px 0 0 5px" : i === n - 1 ? "0 5px 5px 0" : 0,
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
  return <Loaded data={d} snapshot={d.snapshot} />;
}

type Snapshot = NonNullable<RunJennifer["snapshot"]>;

function Loaded({ data, snapshot }: { data: RunJennifer; snapshot: Snapshot }): JSX.Element {
  const [prefs, setPrefs] = useState<ViewPrefs>(loadPrefs);
  const [hover, setHover] = useState<Hover | null>(null);
  const bodyId = useId();
  const metricsLblId = useId();
  const hoverLblId = useId();

  const update = (change: (prev: ViewPrefs) => ViewPrefs) => {
    setPrefs((prev) => {
      const next = change(prev);
      savePrefs(next);
      return next;
    });
  };

  const loadT = data.load?.t_ms ?? EMPTY;
  const loadLine = useMemo<ChartLine>(
    () => ({ label: T.loadSeries, color: C.accent, width: 2, values: data.load?.rps ?? EMPTY }),
    [data.load],
  );
  const onLoadHover = useCallback(
    (ms: number | null) =>
      setHover((prev) =>
        ms === null
          ? null
          : prev !== null && prev.ms === ms && prev.chartId === LOAD_ID
            ? prev
            : { ms, chartId: LOAD_ID },
      ),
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
                />
              </section>
              <div style={S.card}>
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
                  domain={dom}
                  nodeCores={snapshot.node_cores}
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
  );
}
