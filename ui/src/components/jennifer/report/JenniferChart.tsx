import {
  memo,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type PointerEvent as ReactPointerEvent,
} from "react";
import { ko } from "../../../i18n/ko";
import { bandPath, linePath, type Pt } from "../../../jennifer/report/curve";
import { nearestIndexWithin, stageAt } from "../../../jennifer/report/domainCalc";
import {
  digitsFor,
  fmtClock,
  fmtValue,
  niceTop,
  pxToMs,
  tickLabels,
} from "../../../jennifer/report/format";
import { C } from "./tokens";

export type ChartLine = { label: string; color: string; width: number; values: (number | null)[] };
export type ChartProps = {
  title: string;
  unit: string;
  tMs: number[];
  endMs: number;
  line: ChartLine;
  band?: { label: string; lo: (number | null)[]; hi: (number | null)[] };
  stairBoundsMs: number[];
  stageLabels?: boolean;
  fallbackWidth?: number;
  hoverMs: number | null;
  onHover: (ms: number | null) => void;
  showValues: "none" | "box" | "line";
  failedText: string;
};

const H = 168;
const ML = 40;
const MR = 8;
const MT = 14;
const MB = 22;
const PH = H - MT - MB;
const MIN_W = 280;

const T = ko.jennifer.report;

const S = {
  wrap: { position: "relative", minWidth: 0 },
  title: { fontSize: 13, fontWeight: 600, margin: "0 0 2px", color: C.fg },
  titleUnit: { fontWeight: 400, color: C.muted },
  svg: {
    display: "block",
    width: "100%",
    height: "auto",
    touchAction: "pan-y",
    fontSize: 10,
    fontVariantNumeric: "tabular-nums",
  },
  tip: {
    position: "absolute",
    top: 22,
    pointerEvents: "none",
    background: C.surface,
    color: C.fg,
    border: `1px solid ${C.line}`,
    borderRadius: 6,
    padding: "6px 8px",
    fontSize: 12,
    lineHeight: 1.45,
    boxShadow: "0 2px 8px rgba(0,0,0,.12)",
    whiteSpace: "nowrap",
    zIndex: 2,
    fontVariantNumeric: "tabular-nums",
  },
  vals: {
    display: "flex",
    flexWrap: "wrap",
    gap: "0 12px",
    fontSize: 12,
    lineHeight: 1.5,
    fontVariantNumeric: "tabular-nums",
    whiteSpace: "nowrap",
    minHeight: 36,
    color: C.fg,
  },
  b: { fontWeight: 600 },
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

function xOf(t: number, endMs: number, pw: number): number {
  return ML + (t / Math.max(endMs, 1)) * pw;
}

function yOf(v: number, top: number): number {
  return MT + PH - (v / top) * PH;
}

/** 숫자가 아닌 값(NaN·±Infinity)은 값 없음(null)으로 — 선이 끊긴다. */
function finite(v: number | null | undefined): number | null {
  return v !== null && v !== undefined && Number.isFinite(v) ? v : null;
}

function maxOf(...arrs: ((number | null)[] | undefined)[]): number {
  let m = 0;
  for (const a of arrs) {
    if (!a) continue;
    for (const v of a) if (v !== null && Number.isFinite(v) && v > m) m = v;
  }
  return m;
}

type StaticProps = {
  w: number;
  endMs: number;
  top: number;
  digits: number;
  tMs: number[];
  values: (number | null)[];
  color: string;
  width: number;
  lo: (number | null)[] | undefined;
  hi: (number | null)[] | undefined;
  stairBoundsMs: number[];
  stageLabels: boolean;
  clipId: string;
};

/** 눈금·단 경계·띠·선. 올린 시각이 바뀌어도 다시 그리지 않는다. */
const StaticLayer = memo(function StaticLayer(p: StaticProps) {
  const pw = p.w - ML - MR;
  const X = (t: number) => xOf(t, p.endMs, pw);
  const Y = (v: number) => yOf(v, p.top);
  const toPts = (vals: (number | null)[]): (Pt | null)[] =>
    p.tMs.map((t, i) => {
      const v = finite(vals[i]);
      return v === null ? null : [X(t), Y(v)];
    });
  const ticks = tickLabels(p.endMs);
  const bounds = p.stairBoundsMs;
  return (
    <>
      <defs>
        <clipPath id={p.clipId}>
          <rect x={ML} y={0} width={pw} height={H} />
        </clipPath>
      </defs>
      {[0, 1, 2].map((g) => {
        const v = (p.top * g) / 2;
        const y = Y(v);
        return (
          <g key={`grid${g}`}>
            <line data-grid x1={ML} x2={p.w - MR} y1={y} y2={y} stroke={C.grid} strokeWidth={1} />
            <text data-grid-label x={ML - 5} y={y + 3} textAnchor="end" fill={C.muted}>
              {fmtValue(v, p.digits)}
            </text>
          </g>
        );
      })}
      {ticks.map((tk, i) => (
        <text
          key={`tick${i}`}
          data-tick
          x={X(tk.ms)}
          y={H - 7}
          textAnchor={i === 0 ? "start" : i === ticks.length - 1 ? "end" : "middle"}
          fill={C.muted}
        >
          {tk.unit === "m" ? T.tickMinutes(tk.n) : T.tickSeconds(tk.n)}
        </text>
      ))}
      {bounds.map((b, i) =>
        i >= 1 && b > 0 && b < p.endMs ? (
          <line
            key={`bound${i}`}
            x1={X(b)}
            x2={X(b)}
            y1={MT}
            y2={MT + PH}
            stroke={C.line}
            strokeWidth={1}
            strokeDasharray="2 3"
          />
        ) : null,
      )}
      {p.stageLabels &&
        bounds.map((b, i) => {
          const start = Math.max(0, b);
          const end = Math.min(p.endMs, bounds[i + 1] ?? p.endMs);
          if (!(end > start)) return null;
          return (
            <text
              key={`stage${i}`}
              x={X((start + end) / 2)}
              y={MT - 4}
              textAnchor="middle"
              fill={C.muted}
            >
              {T.stage(i + 1)}
            </text>
          );
        })}
      <g clipPath={`url(#${p.clipId})`}>
        {p.lo && p.hi && (
          <path
            d={bandPath(toPts(p.hi), toPts(p.lo))}
            fill={C.band}
            fillOpacity={0.55}
            stroke="none"
          />
        )}
        <path
          d={linePath(toPts(p.values))}
          fill="none"
          stroke={p.color}
          strokeWidth={p.width}
          strokeLinejoin="round"
          strokeLinecap="round"
        />
      </g>
    </>
  );
});

export function JenniferChart(props: ChartProps): JSX.Element {
  const { tMs, endMs, line, band, stairBoundsMs, hoverMs, onHover, showValues } = props;
  const wrapRef = useRef<HTMLDivElement>(null);
  const [measured, setMeasured] = useState(0);
  const clipId = `jc-${useId().replace(/[^A-Za-z0-9_-]/g, "")}`;

  useLayoutEffect(() => {
    const el = wrapRef.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    setMeasured(el.clientWidth);
    const ro = new ResizeObserver(() => setMeasured(el.clientWidth));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const w = measured > 0 ? Math.max(MIN_W, measured) : (props.fallbackWidth ?? 360);
  const pw = w - ML - MR;
  const top = useMemo(() => niceTop(maxOf(line.values, band?.hi, band?.lo)), [line.values, band]);
  const digits = digitsFor(top);

  const inRange = hoverMs !== null && hoverMs >= 0 && hoverMs <= endMs;
  const hoverX = inRange ? xOf(hoverMs, endMs, pw) : null;

  const move = (e: ReactPointerEvent<SVGSVGElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    const ms = pxToMs(e.clientX, r.left, r.width, w, ML, MR, endMs);
    if (ms !== null) onHover(ms);
  };

  const rows: JSX.Element[] = [];
  if (inRange && showValues !== "none") {
    const idx = nearestIndexWithin(tMs, hoverMs, 0, endMs);
    // 시각·단은 값을 꺼낸 표본의 시각으로 — 숫자와 시각이 같은 자리를 가리킨다.
    const at = idx >= 0 ? tMs[idx] : hoverMs;
    const { m, s } = fmtClock(at);
    const stage = stageAt(stairBoundsMs, at);
    const v = idx >= 0 ? finite(line.values[idx]) : null;
    rows.push(
      <span key="time">
        <b style={S.b}>{T.time(m, s)}</b>
        {stage !== null ? ` · ${T.stage(stage)}` : ""}
      </span>,
    );
    if (v === null) {
      rows.push(<span key="failed">{props.failedText}</span>);
    } else {
      rows.push(
        <span key="line">
          <span style={{ ...S.swLn, background: line.color }} />
          {line.label} <b style={S.b}>{fmtValue(v, digits)}</b>
        </span>,
      );
      if (band) {
        const lo = finite(band.lo[idx]);
        const hi = finite(band.hi[idx]);
        rows.push(
          <span key="band">
            <span style={{ ...S.sw, background: C.band }} />
            {band.label}{" "}
            <b style={S.b}>
              {fmtValue(lo, digits)} ~ {fmtValue(hi, digits)}
            </b>
          </span>,
        );
      }
    }
  }

  let tip: JSX.Element | null = null;
  if (showValues === "box" && hoverX !== null) {
    const hostW = measured > 0 ? measured : w;
    const xp = (hoverX / w) * hostW;
    const side: CSSProperties = xp > hostW / 2 ? { right: hostW - xp + 10 } : { left: xp + 10 };
    tip = (
      <div role="tooltip" style={{ ...S.tip, ...side }}>
        {rows.map((r) => (
          <div key={r.key}>{r}</div>
        ))}
      </div>
    );
  }

  return (
    <div ref={wrapRef} style={S.wrap}>
      <h5 style={S.title}>
        {props.title} <span style={S.titleUnit}>{props.unit}</span>
      </h5>
      <svg
        viewBox={`0 0 ${w} ${H}`}
        role="img"
        aria-label={props.title}
        style={S.svg}
        onPointerMove={move}
        onPointerDown={move}
        onPointerLeave={() => onHover(null)}
      >
        <StaticLayer
          w={w}
          endMs={endMs}
          top={top}
          digits={digits}
          tMs={tMs}
          values={line.values}
          color={line.color}
          width={line.width}
          lo={band?.lo}
          hi={band?.hi}
          stairBoundsMs={stairBoundsMs}
          stageLabels={props.stageLabels ?? false}
          clipId={clipId}
        />
        {hoverX !== null && (
          <line
            data-crosshair
            x1={hoverX}
            x2={hoverX}
            y1={MT}
            y2={MT + PH}
            stroke={C.muted}
            strokeWidth={1}
            pointerEvents="none"
          />
        )}
      </svg>
      {tip}
      {showValues === "line" && (
        <div data-chart-values style={S.vals}>
          {rows}
        </div>
      )}
    </div>
  );
}
