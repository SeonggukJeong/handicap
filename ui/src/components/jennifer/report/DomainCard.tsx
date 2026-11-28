import {
  useCallback,
  useMemo,
  useState,
  type CSSProperties,
  type Dispatch,
  type SetStateAction,
} from "react";
import { useRunJenniferPods, useRunJenniferPodSeries } from "../../../api/hooks";
import type { Baseline, JenniferDomainSeries } from "../../../api/jennifer";
import { ko } from "../../../i18n/ko";
import {
  buildDomainView,
  cpuScale,
  METRIC_IDS,
  scale,
  type MetricId,
} from "../../../jennifer/report/domainCalc";
import { fmtAuto, fmtValue } from "../../../jennifer/report/format";
import { nextHover, type Hover } from "../../../jennifer/report/hover";
import {
  baselineRefs,
  cpuBaselineHidden,
  pctOfLimit,
  shownPods,
  togglePick,
  type Picked,
} from "../../../jennifer/report/podCalc";
import type { HotBy, HotMode, HoverMode } from "../../../jennifer/report/viewPrefs";
import { JenniferChart, type ChartLine, type ChartProps } from "./JenniferChart";
import { PodList } from "./PodList";
import { C, POD_COLORS, WRAP } from "./tokens";

const T = ko.jennifer.report;

type Props = {
  runId: string;
  collecting: boolean;
  hot: HotMode;
  by: HotBy;
  domain: JenniferDomainSeries;
  nodeCores: number | null;
  endMs: number;
  stairBoundsMs: number[];
  metrics: Record<MetricId, boolean>;
  hover: Hover | null;
  hoverMode: HoverMode;
  setHover: Dispatch<SetStateAction<Hover | null>>;
  baseline: Baseline | undefined;
};

const S = {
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
  row: {
    display: "flex",
    flexWrap: "wrap",
    gap: "8px 16px",
    alignItems: "center",
  },
  titleWrap: { flex: "1 1 auto", minWidth: 0, fontSize: 15, color: C.fg, ...WRAP },
  h4: { display: "inline", fontSize: 15, fontWeight: 700, margin: 0 },
  lbl: { fontSize: 13, color: C.muted, fontWeight: 400, ...WRAP },
  lag: {
    fontSize: 12,
    fontWeight: 400,
    color: C.muted,
    border: `1px solid ${C.line}`,
    borderRadius: 999,
    padding: "1px 8px",
    whiteSpace: "nowrap",
  },
  kpis: {
    display: "flex",
    flexWrap: "wrap",
    gap: "4px 20px",
    fontSize: 13,
    color: C.muted,
    fontVariantNumeric: "tabular-nums",
    ...WRAP,
  },
  kpiB: { color: C.fg, fontWeight: 600 },
  pct: { color: C.muted, fontWeight: 400 },
  legend: {
    display: "flex",
    flexWrap: "wrap",
    gap: "4px 14px",
    fontSize: 12,
    color: C.fg,
  },
  sw: {
    display: "inline-block",
    width: 10,
    height: 10,
    borderRadius: 2,
    marginRight: 5,
    verticalAlign: -1,
  },
  swDash: {
    display: "inline-block",
    width: 14,
    height: 0,
    borderTop: "2px dashed",
    marginRight: 5,
    verticalAlign: 3,
  },
  mono: {
    fontFamily: 'ui-monospace, "SF Mono", Menlo, Consolas, monospace',
    fontSize: 11.5,
    ...WRAP,
  },
  legendItem: { minWidth: 0, maxWidth: "100%" },
  linkbtn: {
    font: "inherit",
    fontSize: 12,
    background: "none",
    border: 0,
    color: C.accent,
    cursor: "pointer",
    padding: 0,
    textDecoration: "underline",
  },
  summary: {
    cursor: "pointer",
    fontSize: 13,
    fontWeight: 600,
    color: C.accent,
    width: "max-content",
    maxWidth: "100%",
  },
  hint: { fontSize: 12, color: C.muted, margin: "6px 0 0" },
  note: {
    border: `1px solid ${C.line}`,
    borderLeft: `3px solid ${C.warnFg}`,
    background: C.warnBg,
    color: C.warnFg,
    borderRadius: 6,
    padding: "8px 12px",
    fontSize: 13,
    margin: 0,
    display: "flex",
    flexWrap: "wrap",
    gap: "4px 12px",
    alignItems: "center",
    ...WRAP,
  },
  retry: {
    font: "inherit",
    fontSize: 13,
    background: C.surface,
    color: C.accent,
    border: `1px solid ${C.line}`,
    borderRadius: 6,
    padding: "3px 10px",
    cursor: "pointer",
    whiteSpace: "nowrap",
  },
  swLn: {
    display: "inline-block",
    width: 10,
    height: 2,
    borderRadius: 2,
    marginRight: 5,
    verticalAlign: 3,
  },
} satisfies Record<string, CSSProperties>;

type ChartConf = Pick<
  ChartProps,
  "title" | "unit" | "line" | "band" | "onHover" | "refs" | "pctOf" | "lines"
> & {
  id: MetricId;
  chartId: string;
};

const TOP_KEY = { cpu: "proc_cpu", heap: "heap_used", mem: "proc_memory" } as const;
const NO_NAMES: string[] = [];
type PodMetricId = "cpu" | "heap" | "mem" | "rt";

export function DomainCard(p: Props): JSX.Element {
  const { domain: d, nodeCores, setHover, baseline } = p;
  const key = `${d.connection_id}:${d.domain_id}`;
  const title = d.name ?? ko.jennifer.domainIdOnly(d.domain_id);
  const pods = d.pod_count.toLocaleString("ko-KR");
  const sub = d.name === null ? T.domainSubNoName(pods) : T.domainSub(d.domain_id, pods);
  const milli = cpuScale(nodeCores).milli;

  const [open, setOpen] = useState(false);
  const [picked, setPicked] = useState<Picked[]>([]);
  // 올린 시각이 바뀔 때마다 카드가 다시 그려져도 PodList의 행이 다시 그려지지 않도록 참조를 지킨다.
  const onPick = useCallback((name: string) => setPicked((prev) => togglePick(prev, name)), []);

  const podsQ = useRunJenniferPods(p.runId, d.domain_id, {
    enabled: !p.collecting && (p.hot === "top3" || open),
    front: open,
  });
  const topNames = podsQ.data?.top[TOP_KEY[p.by]] ?? NO_NAMES;
  const drawn = useMemo(() => shownPods(picked, p.hot, topNames), [picked, p.hot, topNames]);
  const drawnNames = useMemo(() => drawn.map((x) => x.name), [drawn]);
  // 선 호출은 늘 앞줄 — 직접 고르기·기준 바꾸기로 생긴 호출이 줄에 남은 다른 카드의 요약보다 먼저 나간다.
  const seriesQ = useRunJenniferPodSeries(p.runId, d.domain_id, drawnNames, {
    enabled: !p.collecting && drawnNames.length >= 1,
    front: true,
  });
  const factor = cpuScale(nodeCores).factor;
  const podLines = useMemo(() => {
    const sr = seriesQ.data;
    // 자리 수가 도메인 그래프와 다르면 시각이 어긋나므로 그리지 않는다.
    if (!sr || sr.slots !== d.t_ms.length) return null;
    const lines: Record<PodMetricId, ChartLine[]> = { cpu: [], heap: [], mem: [], rt: [] };
    const present: Picked[] = [];
    for (const dp of drawn) {
      // 이름 비교로 찾는다(선은 3개 이하) — pod 이름을 객체 키로 쓰지 않는다.
      const l = sr.series.find((x) => x.name === dp.name);
      if (!l) continue;
      present.push(dp);
      const meta = {
        label: dp.name,
        // 코드 포인트로 센다 — 서로게이트 쌍을 가르지 않는다.
        short: Array.from(dp.name).slice(-5).join(""),
        color: POD_COLORS[dp.slot],
        width: 1.6,
      };
      lines.cpu.push({ ...meta, values: scale(l.proc_cpu, factor) });
      lines.heap.push({ ...meta, values: l.heap_used });
      lines.mem.push({ ...meta, values: l.proc_memory });
      lines.rt.push({ ...meta, values: l.response_time });
    }
    return { lines, present };
  }, [seriesQ.data, drawn, factor, d.t_ms.length]);

  const view = useMemo(() => buildDomainView(d, nodeCores, p.endMs), [d, nodeCores, p.endMs]);

  // 그래프에 넘기는 값(선·띠·콜백)은 올린 시각이 바뀌어도 같은 참조를 유지한다 — 그래프의 정적 층이 다시 그려지지 않는다.
  const charts = useMemo<ChartConf[]>(
    () =>
      METRIC_IDS.map((id) => {
        const m = view.metrics[id];
        const chartId = `${key}:${id}`;
        const onHover = (ms: number | null) => setHover((prev) => nextHover(prev, ms, chartId));
        const unit =
          id === "cpu"
            ? nodeCores !== null
              ? T.unitCpuMilli(nodeCores)
              : T.unitCpuPct
            : id === "rt"
              ? T.unitMsPod
              : id === "heap" || id === "mem"
                ? T.unitMbPod
                : T.unitSum;
        if (m.kind === "sum") {
          return {
            id,
            chartId,
            title: T.metric[id],
            unit,
            onHover,
            line: { label: T.seriesSum, color: C.accent, width: 2, values: m.line },
          };
        }
        return {
          id,
          chartId,
          title: T.metric[id],
          unit,
          onHover,
          // 응답 시간의 선은 서버가 요청 수로 가중한 평균(Σ tps×rt ÷ Σ tps, R40)이다.
          line: {
            label: id === "rt" ? T.seriesWeighted : T.seriesMean,
            color: C.mean,
            width: 2,
            values: m.band.mean,
          },
          band: { label: T.seriesBand, lo: m.band.lo, hi: m.band.hi },
          lines: podLines?.lines[id as PodMetricId],
          ...(id === "mem"
            ? { refs: baselineRefs(baseline, "mem", milli), pctOf: baseline?.mem_limit_mb }
            : id === "cpu"
              ? {
                  refs: baselineRefs(baseline, "cpu", milli),
                  pctOf: milli ? baseline?.cpu_limit_m : undefined,
                }
              : {}),
        };
      }),
    [view, nodeCores, milli, key, setHover, baseline, podLines],
  );

  const shown = charts.filter((c) => p.metrics[c.id]);
  const hasBand = shown.some((c) => c.band !== undefined);
  const hasRefs = shown.some((c) => (c.refs?.length ?? 0) > 0);
  // requests·limits 범례처럼 CPU 그래프를 켰을 때만 이유를 적는다.
  const cpuRefsHidden = p.metrics.cpu && cpuBaselineHidden(baseline, milli);
  const cpuPct = milli ? pctOfLimit(view.peakCpu, baseline?.cpu_limit_m) : null;
  const memPct = pctOfLimit(view.peakMem, baseline?.mem_limit_mb);

  const legendPods = podLines?.present ?? [];
  // 아무도 찾지 않는 데이터의 실패는 알리지 않는다.
  const podsFailed = podsQ.isError && (p.hot === "top3" || open);
  const seriesFailed = seriesQ.isError && drawnNames.length > 0;
  const failed = podsFailed || seriesFailed;
  const retry = () => {
    if (podsFailed) void podsQ.refetch();
    if (seriesFailed) void seriesQ.refetch();
  };
  const podsTotal = podsQ.data?.pods.length;
  const listTitle =
    podsTotal === undefined
      ? T.podList
      : podsTotal > d.pod_count
        ? T.podListCountMax(podsTotal.toLocaleString("ko-KR"), pods)
        : T.podListCount(podsTotal.toLocaleString("ko-KR"));

  const cpuText =
    view.peakCpu === null
      ? T.none
      : milli
        ? T.kpiCpuMilli(fmtValue(view.peakCpu, 0))
        : T.kpiCpuPct(fmtAuto(view.peakCpu));

  return (
    <section aria-label={title} style={S.card}>
      <div style={S.row}>
        <div style={S.titleWrap}>
          <h4 style={S.h4}>{title}</h4> <span style={S.lbl}>{sub}</span>{" "}
          <span style={S.lag}>{d.lag_seconds === null ? T.lagNone : T.lag(d.lag_seconds)}</span>
        </div>
        <div style={S.kpis}>
          <span>
            {T.kpiTps}{" "}
            <b style={S.kpiB}>{view.peakTps === null ? T.none : fmtAuto(view.peakTps)}</b>
          </span>
          <span>
            {T.kpiCpu} <b style={S.kpiB}>{cpuText}</b>
            {cpuPct !== null && <span style={S.pct}> ({T.pctOfLimit(cpuPct)})</span>}
          </span>
          <span>
            {T.kpiHeap}{" "}
            <b style={S.kpiB}>
              {view.peakHeap === null ? T.none : T.kpiMb(fmtValue(view.peakHeap, 0))}
            </b>
          </span>
          <span>
            {T.kpiMem}{" "}
            <b style={S.kpiB}>
              {view.peakMem === null ? T.none : T.kpiMb(fmtValue(view.peakMem, 0))}
            </b>
            {memPct !== null && <span style={S.pct}> ({T.pctOfLimit(memPct)})</span>}
          </span>
        </div>
      </div>
      {shown.length > 0 && (
        <div className="grid grid-cols-1 gap-3 min-[861px]:grid-cols-3">
          {shown.map((c) => (
            <JenniferChart
              key={c.chartId}
              title={c.title}
              unit={c.unit}
              tMs={d.t_ms}
              endMs={p.endMs}
              line={c.line}
              band={c.band}
              stairBoundsMs={p.stairBoundsMs}
              hoverMs={p.hover?.ms ?? null}
              onHover={c.onHover}
              refs={c.refs}
              pctOf={c.pctOf}
              lines={c.lines}
              showValues={
                p.hoverMode === "one"
                  ? p.hover?.chartId === c.chartId
                    ? "box"
                    : "none"
                  : p.hoverMode
              }
              failedText={T.failedSlot}
              ok={d.ok}
              noValueText={T.noValue}
            />
          ))}
        </div>
      )}
      {(hasBand || hasRefs || cpuRefsHidden || legendPods.length > 0 || picked.length > 0) && (
        <div style={S.legend}>
          {hasBand && (
            <>
              <span>
                <span aria-hidden="true" style={{ ...S.swLn, background: C.mean }} />
                {T.legendMean}
              </span>
              <span>
                <span aria-hidden="true" style={{ ...S.sw, background: C.band }} />
                {T.legendBand}
              </span>
            </>
          )}
          {legendPods.map((x) => (
            <span key={x.name} style={S.legendItem}>
              <span aria-hidden="true" style={{ ...S.swLn, background: POD_COLORS[x.slot] }} />
              <span style={S.mono}>{x.name}</span>
            </span>
          ))}
          {hasRefs && (
            <span>
              <span
                aria-hidden="true"
                data-legend-dash
                style={{ ...S.swDash, borderTopColor: C.rq }}
              />
              <span
                aria-hidden="true"
                data-legend-dash
                style={{ ...S.swDash, borderTopColor: C.lm }}
              />
              {T.legendBaseline}
            </span>
          )}
          {cpuRefsHidden && <span>{T.legendCpuBaselineNeedsCores}</span>}
          {picked.length > 0 && (
            <button type="button" style={S.linkbtn} onClick={() => setPicked([])}>
              {T.podClearPicked}
            </button>
          )}
        </div>
      )}
      {failed && (
        <p role="alert" style={S.note}>
          <span>{T.podsFailed}</span>
          <button type="button" style={S.retry} onClick={retry}>
            {T.podsRetry}
          </button>
        </p>
      )}
      <details open={open}>
        <summary
          style={S.summary}
          onClick={(e) => {
            e.preventDefault();
            setOpen((v) => !v);
          }}
        >
          {listTitle}
        </summary>
        {open && podsQ.data && (
          <>
            <PodList
              pods={podsQ.data.pods}
              truncated={podsQ.data.truncated}
              shown={drawn}
              onPick={onPick}
              nodeCores={nodeCores}
              baseline={baseline}
            />
            {podsTotal !== undefined && podsTotal > d.pod_count && (
              <p style={S.hint}>{T.podCountNote}</p>
            )}
          </>
        )}
      </details>
    </section>
  );
}
