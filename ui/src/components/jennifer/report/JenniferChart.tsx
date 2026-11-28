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
import { pctOfLimit, refLabelBelow, type RefLine } from "../../../jennifer/report/podCalc";
import { C, WRAP } from "./tokens";

export type ChartLine = {
  label: string;
  color: string;
  width: number;
  values: (number | null)[];
  /** 값 표시에서 `label` 대신 쓰는 짧은 이름. */
  short?: string;
};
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
  /** 자리마다 수집 성공 여부(`tMs`와 같은 길이). 없으면 모두 성공. */
  ok?: boolean[];
  /** 수집은 성공했지만 그 자리 값이 없을 때의 글자. */
  noValueText: string;
  /** pod 선(평균선 아래·띠 위). 참조가 같으면 같은 그림이다. */
  lines?: ChartLine[];
  /** 가로 기준선(requests·limits). 참조가 같으면 같은 그림이다. */
  refs?: RefLine[];
  /** 있으면 값 표시의 숫자 뒤에 이 값 대비 %를 붙인다(띠는 최대·최소 두 줄). */
  pctOf?: number;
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
  title: { fontSize: 13, fontWeight: 600, margin: "0 0 2px", color: C.fg, ...WRAP },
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
  pct: { color: C.muted, fontWeight: 400 },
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

/** 그려진 범위 `[0, endMs]` 안 자리의 유한한 값 중 최댓값(없으면 0). */
function maxInRange(
  tMs: number[],
  endMs: number,
  ...arrs: ((number | null)[] | undefined)[]
): number {
  let m = 0;
  for (const a of arrs) {
    if (!a) continue;
    for (let i = 0; i < a.length; i++) {
      const t = tMs[i];
      if (t === undefined || t < 0 || t > endMs) continue;
      const v = a[i];
      if (v !== null && Number.isFinite(v) && v > m) m = v;
    }
  }
  return m;
}

/** 단 이름표의 폭 추정(10px 글자): 숫자 6px, 그 밖의 글자(한글) 10px. */
function labelWidth(s: string): number {
  let w = 0;
  for (const ch of s) w += ch >= "0" && ch <= "9" ? 6 : 10;
  return w;
}

/** 양옆 자리가 모두 비었거나 없는 자리 — 선·띠로는 보이지 않는 점. */
function isLone(has: (i: number) => boolean, i: number, n: number): boolean {
  return has(i) && !(i > 0 && has(i - 1)) && !(i < n - 1 && has(i + 1));
}

const f1 = (v: number) => v.toFixed(1);

/** 선으로는 보이지 않는 홀로 선 표본의 점 좌표. */
function loneDotsOf(pts: (Pt | null)[]): Pt[] {
  const out: Pt[] = [];
  for (let i = 0; i < pts.length; i++) {
    const pt = pts[i];
    if (pt !== null && isLone((k) => pts[k] !== null, i, pts.length)) out.push(pt);
  }
  return out;
}

function Dots(p: { pts: Pt[]; color: string; keyPrefix: string; pod?: boolean }) {
  return (
    <>
      {p.pts.map((d, i) => (
        <circle
          key={`${p.keyPrefix}${i}`}
          {...(p.pod ? { "data-pod-lone-point": true } : { "data-lone-point": true })}
          cx={f1(d[0])}
          cy={f1(d[1])}
          r={2.5}
          fill={p.color}
        />
      ))}
    </>
  );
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
  lines: ChartLine[] | undefined;
  refs: RefLine[] | undefined;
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
  const podLines = (p.lines ?? []).map((l) => ({
    color: l.color,
    width: l.width,
    pts: toPts(l.values),
  }));
  const refs = (p.refs ?? []).map((r) => ({ ...r, y: Y(r.value) }));
  const below = refLabelBelow(refs);
  const ticks = tickLabels(p.endMs);
  const bounds = p.stairBoundsMs;
  const linePts = toPts(p.values);
  const hiPts = p.lo && p.hi ? toPts(p.hi) : null;
  const loPts = p.lo && p.hi ? toPts(p.lo) : null;
  const n = p.tMs.length;
  const loneDots = loneDotsOf(linePts);
  // 띠는 hi·lo 어느 쪽이든 비면 끊긴다(`bandPath`와 같은 규칙).
  const loneBars: { x: number; lo: number; hi: number }[] = [];
  if (hiPts && loPts) {
    const both = (k: number) => hiPts[k] !== null && loPts[k] !== null;
    for (let i = 0; i < n; i++) {
      const h = hiPts[i];
      const l = loPts[i];
      if (h !== null && l !== null && isLone(both, i, n))
        loneBars.push({ x: h[0], lo: l[1], hi: h[1] });
    }
  }
  return (
    <>
      <defs>
        <clipPath id={p.clipId}>
          <rect x={ML} y={MT - 2} width={pw} height={PH + 4} />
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
          const label = T.stage(i + 1);
          const lw = labelWidth(label);
          // 단 폭이 이름표 + 4px보다 좁으면 그리지 않는다(단은 값 표시에 나온다).
          if (X(end) - X(start) < lw + 4) return null;
          return (
            <text
              key={`stage${i}`}
              data-stage-label
              x={Math.max(X((start + end) / 2), ML + 2 + lw / 2)}
              y={MT - 4}
              textAnchor="middle"
              fill={C.muted}
            >
              {label}
            </text>
          );
        })}
      {refs.map((r, i) => (
        <line
          key={`refline${i}`}
          data-ref={r.kind}
          x1={ML}
          x2={p.w - MR}
          y1={r.y}
          y2={r.y}
          stroke={C[r.kind]}
          strokeWidth={1.2}
          strokeDasharray="6 3"
        />
      ))}
      <g clipPath={`url(#${p.clipId})`}>
        {hiPts && loPts && (
          <path d={bandPath(hiPts, loPts)} fill={C.band} fillOpacity={0.55} stroke="none" />
        )}
        {loneBars.map((b, i) => (
          <line
            key={`lb${i}`}
            data-lone-band
            x1={f1(b.x)}
            x2={f1(b.x)}
            y1={f1(b.lo)}
            y2={f1(b.hi)}
            stroke={C.band}
            strokeWidth={4}
            strokeOpacity={0.55}
          />
        ))}
        {podLines.map((l, i) => (
          <g key={`pod${i}`}>
            <path
              data-pod-line
              d={linePath(l.pts)}
              fill="none"
              stroke={l.color}
              strokeWidth={l.width}
              strokeLinejoin="round"
              strokeLinecap="round"
            />
            <Dots pts={loneDotsOf(l.pts)} color={l.color} keyPrefix="pd" pod />
          </g>
        ))}
        <path
          d={linePath(linePts)}
          fill="none"
          stroke={p.color}
          strokeWidth={p.width}
          strokeLinejoin="round"
          strokeLinecap="round"
        />
        <Dots pts={loneDots} color={p.color} keyPrefix="lp" />
      </g>
      {refs.map((r, i) => (
        <text
          key={`reflabel${i}`}
          data-ref={r.kind}
          x={ML + 4}
          y={below === r.kind ? r.y + 11 : r.y - 3}
          textAnchor="start"
          fill={C[r.kind]}
          stroke={C.surface}
          strokeWidth={3}
          strokeLinejoin="round"
          paintOrder="stroke"
        >
          {r.label}
        </text>
      ))}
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
  const top = useMemo(() => {
    const m = maxInRange(
      tMs,
      endMs,
      line.values,
      band?.hi,
      band?.lo,
      ...(props.lines ?? []).map((l) => l.values),
    );
    let refMax = 0;
    for (const r of props.refs ?? [])
      if (Number.isFinite(r.value) && r.value > refMax) refMax = r.value;
    return niceTop(Math.max(m, refMax));
  }, [tMs, endMs, line.values, band, props.lines, props.refs]);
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
    const timeText = T.time(m, s);
    const timeLine = stage !== null ? T.timeWithStage(timeText, T.stage(stage)) : timeText;
    rows.push(
      // `timeWithStage`는 시각으로 시작한다 — 굵은 글자는 시각만(목업 `.tip` 첫 줄).
      <span key="time">
        <b style={S.b}>{timeText}</b>
        {timeLine.slice(timeText.length)}
      </span>,
    );
    if (v === null) {
      // failedText는 그 자리 표본의 수집이 실패했을 때만. 그린 범위 안에 표본이 없거나 값만 없으면 noValueText.
      const collected = idx < 0 || props.ok?.[idx] !== false;
      rows.push(<span key="empty">{collected ? props.noValueText : props.failedText}</span>);
    } else {
      // 값 칸: 숫자만, 또는 limits 대비 %를 흐린 글자로 덧붙인다.
      const val = (x: number | null) => {
        const n = pctOfLimit(x, props.pctOf);
        return (
          <b style={S.b}>
            {fmtValue(x, digits)}
            {n !== null && <span style={S.pct}>{` · ${T.pctOfLimit(n)}`}</span>}
          </b>
        );
      };
      rows.push(
        <span key="line">
          <span style={{ ...S.swLn, background: line.color }} />
          {line.label} {val(v)}
        </span>,
      );
      if (band) {
        const lo = finite(band.lo[idx]);
        const hi = finite(band.hi[idx]);
        if (props.pctOf !== undefined) {
          rows.push(
            <span key="bandMax">
              <span style={{ ...S.sw, background: C.band }} />
              {T.seriesBandMax} {val(hi)}
            </span>,
            <span key="bandMin">
              <span style={{ ...S.sw, background: C.band }} />
              {T.seriesBandMin} {val(lo)}
            </span>,
          );
        } else {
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
      (props.lines ?? []).forEach((l, i) => {
        rows.push(
          <span key={`pod${i}`}>
            <span style={{ ...S.swLn, background: l.color }} />
            {l.short ?? l.label} {val(finite(l.values[idx]))}
          </span>,
        );
      });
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
          lines={props.lines}
          refs={props.refs}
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
