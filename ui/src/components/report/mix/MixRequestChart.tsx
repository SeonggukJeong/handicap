// 요청 하나의 시간 그림 — 초당 요청 수(목표와 실제) · p95 · 오류. 화면과 인쇄가 함께 쓰므로
// 상태가 없고, 색은 클래스가 아니라 SVG 속성으로 칠한다.
import { memo, type PointerEvent, type ReactNode } from "react";
import type { ReportRequestMix } from "../../../api/schemas";
import { ko } from "../../../i18n/ko";
import { binAt, mixMarks, targetCorners } from "../../../report/mixBins";
import type { MixReportModel } from "../../../report/mixReport";
import {
  binsOf,
  frameOf,
  linePath,
  peakName,
  placeLabels,
  plotColumns,
  scaleOf,
  spanOf,
  textWidth,
  TICK_GAP,
  timeTicks,
  type Panel,
} from "./mixChartLayout";

const T = ko.mixReport;

const TARGET = "#0f172a";
const ERROR = "#dc2626";
const INK = "#0f172a";
const MUTED = "#475569";
const GRID = "#e2e8f0";
const BASE = "#94a3b8";
const CURSOR = "#4f46e5";
const MARK = {
  repeat: { stroke: "#64748b" },
  peak: { stroke: "#475569", strokeDasharray: "2 3" },
  point: { stroke: "#cbd5e1", strokeDasharray: "2 3" },
};
/** 글자가 선 위에서도 읽히게 배경색으로 테두리를 두른다. */
const HALO = {
  stroke: "#fff",
  strokeWidth: 4,
  strokeLinejoin: "round",
  paintOrder: "stroke",
} as const;

type Drawing = {
  mix: ReportRequestMix;
  model: MixReportModel;
  row: number;
  width: number;
  heights: [number, number, number]; // 요청 수 · p95 · 오류
  small: boolean;
  color: string;
  context?: { row: number; color: string }[]; // 옅게 겹칠 요청
};

/** 부하가 시작된 run의 요청 줄에만 쓴다. */
export function MixRequestChart({
  cursor = null,
  onPoint,
  ...drawing
}: Drawing & {
  cursor?: number | null; // 칸 번호
  onPoint?: (bin: number) => void;
}) {
  const { mix, model, row, width, heights, small } = drawing;
  const bins = binsOf(mix, model, row, plotColumns(width, small));
  const { left, right, top, bottom, height } = frameOf(width, heights, small, bins);
  const span = spanOf(model);

  const point = (e: PointerEvent<SVGSVGElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    const x = ((e.clientX - rect.left) / rect.width) * width;
    onPoint?.(binAt(bins, ((x - left) / (right - left)) * span));
  };
  const at = cursor === null ? undefined : bins.bins[cursor];
  const x = at && left + ((right - left) * (at.from + at.to)) / 2 / span;
  return (
    <svg
      viewBox={`0 0 ${width} ${height}`}
      role="img"
      aria-label={T.chartLabel(model.rows[row].label)}
      fontSize={12}
      fill={MUTED}
      onPointerMove={onPoint && point}
      onPointerDown={onPoint && point}
      style={{ display: "block", width: "100%", height: "auto", touchAction: "pan-y" }}
    >
      <Plot {...drawing} />
      {x !== undefined && (
        <line x1={x} x2={x} y1={top} y2={bottom} stroke={CURSOR} strokeWidth={1.5} />
      )}
    </svg>
  );
}

/** 세로선이 움직이는 동안 다시 그리지 않는 부분. */
const Plot = memo(function Plot({
  mix,
  model,
  row,
  width,
  heights,
  small,
  color,
  context = [],
}: Drawing) {
  const columns = plotColumns(width, small);
  const grouped = binsOf(mix, model, row, columns);
  const { bins } = grouped;
  const faint = context.map((c) => ({ ...c, bins: binsOf(mix, model, c.row, columns).bins }));
  const { left, right, top, bottom, rate, p95, errors } = frameOf(width, heights, small, grouped);
  const span = spanOf(model);
  const x = (t: number) => left + ((right - left) * t) / span;

  // 한 칸이 1초면 시점을 잇고, 묶은 칸이면 실제와 같이 칸의 평균을 잇는다.
  const corners = grouped.width === 1 ? targetCorners(mix, row) : null;
  let mostRate = 0;
  let mostMs = 0;
  let mostErrors = 0;
  for (const b of bins) {
    mostRate = Math.max(mostRate, b.sent ?? 0, corners === null ? (b.target ?? 0) : 0);
    mostMs = Math.max(mostMs, (b.p95Us ?? 0) / 1000);
    mostErrors = Math.max(mostErrors, b.errors ?? 0);
  }
  for (const c of corners ?? []) mostRate = Math.max(mostRate, c.v);
  for (const f of faint) for (const b of f.bins) mostRate = Math.max(mostRate, b.sent ?? 0);

  const marks = mixMarks(mix, model, right - left, small);
  const labels = small ? [] : placeLabels(marks, x, left, right, peakName(mix, marks));
  const line = { fill: "none", strokeLinejoin: "round" } as const;
  const side = { left, right, small };
  return (
    <>
      {marks.map((m) => (
        <line
          key={m.t}
          x1={x(m.t)}
          x2={x(m.t)}
          y1={small ? top : 19}
          y2={bottom}
          {...MARK[m.kind]}
        />
      ))}
      <Axes {...side} panel={rate} title={T.panelRate} most={mostRate} steps={small ? 2 : 4}>
        {(y) => (
          <>
            {faint.map((f) => (
              <path
                key={f.row}
                d={linePath(f.bins, (b) => b.sent, x, y)}
                stroke={f.color}
                strokeOpacity={0.38}
                strokeWidth={1.25}
                {...line}
              />
            ))}
            <path
              d={linePath(bins, (b) => b.sent, x, y)}
              stroke={color}
              strokeWidth={2}
              {...line}
            />
            <path
              d={
                corners === null
                  ? linePath(bins, (b) => b.target, x, y)
                  : `M${corners.map((c) => `${x(c.t).toFixed(2)},${y(c.v).toFixed(2)}`).join("L")}`
              }
              stroke={TARGET}
              strokeWidth={1.5}
              strokeDasharray="5 4"
              fill="none"
            />
          </>
        )}
      </Axes>
      <Axes {...side} panel={p95} title={T.panelP95} most={mostMs} steps={2}>
        {(y) => (
          <path
            d={linePath(bins, (b) => (b.p95Us === null ? null : b.p95Us / 1000), x, y)}
            stroke={color}
            strokeWidth={1.75}
            {...line}
          />
        )}
      </Axes>
      {errors !== null && (
        <Axes {...side} panel={errors} title={T.panelErrors} most={mostErrors} steps={1}>
          {(y) =>
            bins.map((b) => {
              if (b.errors === null || b.errors === 0) return null;
              // 드문 오류도 보이게 1px보다 낮거나 좁게 그리지 않는다.
              const h = Math.max(1, y(0) - y(b.errors));
              return (
                <rect
                  key={b.from}
                  x={x(b.from).toFixed(2)}
                  y={(y(0) - h).toFixed(2)}
                  width={Math.max(1, x(b.to) - x(b.from)).toFixed(2)}
                  height={h.toFixed(2)}
                  fill={ERROR}
                />
              );
            })
          }
        </Axes>
      )}
      {timeTicks(span, small || width < 600 ? 4 : 10).map(({ t, text }) => (
        <text
          key={t}
          x={x(t)}
          y={bottom + 17}
          textAnchor={t === 0 ? "start" : x(t) + textWidth(text) / 2 > width ? "end" : "middle"}
        >
          {text}
        </text>
      ))}
      {labels.map((l) => (
        <text
          key={l.x}
          x={l.x}
          y={13}
          textAnchor={l.anchor}
          {...HALO}
          {...(l.strong && { fill: INK, fontWeight: 600 })}
        >
          {l.text !== l.full && <title>{l.full}</title>}
          {l.text}
        </text>
      ))}
    </>
  );
});

/** 칸 하나: 가로 눈금선과 글자, 그 위에 데이터, 맨 위에 제목. */
function Axes({
  left,
  right,
  small,
  panel,
  title,
  most,
  steps,
  children,
}: {
  left: number;
  right: number;
  small: boolean;
  panel: Panel;
  title: string;
  most: number; // 그려진 것 가운데 가장 큰 값
  steps: number;
  children: (y: (v: number) => number) => ReactNode;
}) {
  const { max, ticks } = scaleOf(most, steps, left);
  const y = (v: number) => panel.y + panel.h - (panel.h * v) / max;
  return (
    <>
      {ticks.map(({ v, text }) => (
        <g key={v}>
          <line x1={left} x2={right} y1={y(v)} y2={y(v)} stroke={v === 0 ? BASE : GRID} />
          <text x={left - TICK_GAP} y={y(v) + 4} textAnchor="end">
            {text}
          </text>
        </g>
      ))}
      {children(y)}
      <text x={left + 4} y={panel.y - (small ? 3 : 7)} {...HALO} fill={INK} fontWeight={600}>
        {title}
      </text>
    </>
  );
}
