import { useMemo, type CSSProperties, type Dispatch, type SetStateAction } from "react";
import type { JenniferDomainSeries } from "../../../api/jennifer";
import { ko } from "../../../i18n/ko";
import {
  buildDomainView,
  cpuScale,
  METRIC_IDS,
  type MetricId,
} from "../../../jennifer/report/domainCalc";
import { digitsFor, fmtValue, niceTop } from "../../../jennifer/report/format";
import { nextHover, type Hover } from "../../../jennifer/report/hover";
import type { HoverMode } from "../../../jennifer/report/viewPrefs";
import { JenniferChart, type ChartProps } from "./JenniferChart";
import { C } from "./tokens";

const T = ko.jennifer.report;

/** 한글 낱말 안에서 줄을 바꾸지 않는다. 끊을 곳이 없는 긴 글자는 아무 데서나 끊는다. */
const WRAP = { wordBreak: "keep-all", overflowWrap: "anywhere" } satisfies CSSProperties;

type Props = {
  domain: JenniferDomainSeries;
  nodeCores: number | null;
  endMs: number;
  stairBoundsMs: number[];
  metrics: Record<MetricId, boolean>;
  hover: Hover | null;
  hoverMode: HoverMode;
  setHover: Dispatch<SetStateAction<Hover | null>>;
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
  swLn: {
    display: "inline-block",
    width: 10,
    height: 2,
    borderRadius: 2,
    marginRight: 5,
    verticalAlign: 3,
  },
} satisfies Record<string, CSSProperties>;

function fmtAuto(v: number): string {
  return fmtValue(v, digitsFor(niceTop(v)));
}

type ChartConf = Pick<ChartProps, "title" | "unit" | "line" | "band" | "onHover"> & {
  id: MetricId;
  chartId: string;
};

export function DomainCard(p: Props): JSX.Element {
  const { domain: d, nodeCores, setHover } = p;
  const key = `${d.connection_id}:${d.domain_id}`;
  const title = d.name ?? ko.jennifer.domainIdOnly(d.domain_id);
  const pods = d.pod_count.toLocaleString("ko-KR");
  const sub = d.name === null ? T.domainSubNoName(pods) : T.domainSub(d.domain_id, pods);
  const milli = cpuScale(nodeCores).milli;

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
        };
      }),
    [view, nodeCores, key, setHover],
  );

  const shown = charts.filter((c) => p.metrics[c.id]);
  const hasBand = shown.some((c) => c.band !== undefined);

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
          </span>
          <span>
            {T.kpiHeap}{" "}
            <b style={S.kpiB}>
              {view.peakHeap === null ? T.none : T.kpiMb(fmtValue(view.peakHeap, 0))}
            </b>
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
      {hasBand && (
        <div style={S.legend}>
          <span>
            <span aria-hidden="true" style={{ ...S.swLn, background: C.mean }} />
            {T.legendMean}
          </span>
          <span>
            <span aria-hidden="true" style={{ ...S.sw, background: C.band }} />
            {T.legendBand}
          </span>
        </div>
      )}
    </section>
  );
}
