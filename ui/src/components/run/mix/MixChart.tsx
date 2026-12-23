// 「초당 요청 수」 상자 — 요청별로 쌓은 그림과 시각 슬라이더.
import {
  memo,
  useCallback,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type PointerEvent,
} from "react";
import type { MixPreviewState } from "../../../api/hooks";
import { formatDurationKo } from "../../../i18n/duration";
import { ko } from "../../../i18n/ko";
import { Input } from "../../ui/Input";
import {
  mixErrorText,
  pointLabel,
  pointRates,
  pointSeconds,
  rowLabel,
  setLength,
  setRepeat,
  totalSeconds,
  type MixDraft,
} from "./mixDraft";
import { listedErrors, useMixErrorBoxId } from "./mixErrorBox";
import {
  MIX_OTHER_COLOR,
  mixSeries,
  narrowestPeak,
  repeatAt,
  unrolled,
  valuesAt,
  type MixSeries,
} from "./mixPlan";
import type { MixTable } from "./mixTable";
import { countText, percentText, rateText, rowColors } from "./mixView";
import { drawnSeconds, useMixTime, type MixCursor } from "./useMixCursor";
import type { MixForm } from "./useMixForm";

const T = ko.mixRun;

const FULL_WIDTH = 1040;
const TOP = 26;
const RIGHT = 12;
const BOTTOM = 28;
const LABEL_GAP = 8;
/** 반복 하나나 합의 봉우리·골이 이보다 좁으면(px) 한 번만 그린다. 다 그리면 화면 점에 걸리는 자리가
 *  달라 같은 봉우리의 높이가 반복마다 달라 보인다. */
const MIN_DRAWN_ROUND = 8;
const MIN_DRAWN_PEAK = 2;
/** 이보다 좁은 반복에는 봉우리 세로선을 하나만 긋는다. */
const MIN_ROUND_WIDTH = 24;
/** 시점 사이가 이보다 좁으면(px) 층 사이의 흰 선이 뾰족한 봉우리를 덮어 낮아 보인다. */
const MIN_GAP_FOR_EDGES = 20;

type Layer = { name: string; color: string; rows: number[] };
type Model = {
  layers: Layer[];
  series: MixSeries; // 한 번의 줄 값. 줄 번호로 읽는다
  written: MixSeries | null; // 적은 합이 나갈 합과 다를 때만
  peak: { t: number; name: string } | null;
  cycle: number;
  rounds: number;
};
type Frame = { width: number; height: number; left: number; max: number; step: number };

export function MixChart({
  form,
  preview,
  cursor,
}: {
  form: MixForm;
  preview: MixPreviewState;
  cursor: MixCursor;
}) {
  const { draft, table } = form;
  const { plan } = preview;
  const model = useMemo(
    () => (draft === null || table === null ? null : modelOf(draft, table, plan)),
    [draft, table, plan],
  );
  if (draft === null || model === null) return null;
  const actual = plan?.points.some((p) => p.problem !== undefined) || model.written !== null;
  const caption =
    plan === null
      ? T.chartWritten
      : actual
        ? [T.chartActual, ...(model.written === null ? [] : [T.chartDashed])].join(" ")
        : null;
  return (
    <section className="mb-3 rounded-lg border border-slate-200 bg-white p-3.5">
      <div className="mb-2 flex flex-wrap items-center justify-between gap-x-3.5 gap-y-2">
        <h3 className="text-sm font-semibold">{T.chartTitle}</h3>
        <Length form={form} draft={draft} />
      </div>
      <Picture draft={draft} model={model} cursor={cursor} caption={caption} />
    </section>
  );
}

function modelOf(d: MixDraft, table: MixTable, plan: MixPreviewState["plan"]): Model {
  const colors = rowColors(d, plan);
  const requests = d.rows.flatMap((r, k) => (r.kind === "steps" ? [k] : []));
  const rest = requests.filter((k) => colors[k] === MIX_OTHER_COLOR);
  const layers = requests
    .filter((k) => colors[k] !== MIX_OTHER_COLOR)
    .map((k) => ({ name: rowLabel(d.rows[k], table).name, color: colors[k]!, rows: [k] }));
  if (rest.length > 0)
    layers.push({ name: T.others(rest.length), color: MIX_OTHER_COLOR, rows: rest });

  const sum = (v: number[]) => requests.reduce((n, k) => n + v[k], 0);
  const amounts = plan?.points.map((p) => p.actual) ?? d.points.map((_, i) => pointRates(d, i));
  const sums = amounts.map(sum);
  const targets = plan?.points.map((p) => p.targets) ?? amounts;
  const highest = Math.max(...sums);
  const at = sums.indexOf(highest);
  return {
    layers,
    series: mixSeries(d, amounts),
    written: targets.some((v, i) => Math.abs(sum(v) - sums[i]) > 0.5)
      ? mixSeries(d, targets)
      : null,
    peak:
      d.points.length > 1 && highest > 0
        ? { t: pointSeconds(d.points[at]) ?? 0, name: pointLabel(d, at) }
        : null,
    ...drawnSeconds(d),
  };
}

const layerValue = (layer: Layer, v: number[]): number => layer.rows.reduce((n, k) => n + v[k], 0);

/** 이웃한 시점 사이의 가장 짧은 시간(초). 시각이 같은 둘은 세지 않는다. */
const narrowestGap = (s: MixSeries): number =>
  Math.min(...s.slice(1).flatMap((p, i) => (p.t > s[i].t ? [p.t - s[i].t] : [])));

/** 1·2·2.5·5에 10의 거듭제곱을 곱한 수 가운데 `v` 이상인 가장 작은 것. */
function nice(v: number): number {
  const power = 10 ** Math.floor(Math.log10(v));
  const lead = v / power;
  return ([1, 2, 2.5, 5].find((n) => lead <= n + 1e-9) ?? 10) * power;
}

function frameOf(model: Model, width: number): Frame {
  const allRows = model.layers.flatMap((l) => l.rows);
  const sum = (v: number[]) => allRows.reduce((n, k) => n + v[k], 0);
  const drawn = [...model.series, ...(model.written ?? [])];
  const most = Math.max(...drawn.map((p) => sum(p.v))) || 1;
  const step = nice(most / 4);
  const max = Math.ceil(most / step - 1e-9) * step;
  const longest = Math.max(...ticks(max, step).map((v) => rateText(v).length));
  return {
    width,
    height: Math.round(Math.max(200, Math.min(270, (270 * width) / FULL_WIDTH))),
    left: Math.max(46, longest * 7 + LABEL_GAP + 2),
    max,
    step,
  };
}

const ticks = (max: number, step: number): number[] =>
  Array.from({ length: Math.round(max / step) + 1 }, (_, i) => i * step);

// ── 머리: 실행 시간 또는 반복 ────────────────────────────────────────────────

function Length({ form, draft }: { form: MixForm; draft: MixDraft }) {
  const one = draft.points.length === 1;
  // 시점 하나에 남아 있는 반복을 1로 고쳐도 적던 칸이 사라지지 않게.
  const [kept, setKept] = useState(false);
  const total = totalSeconds(draft);
  return (
    <div className="flex min-w-0 flex-wrap items-center gap-x-1.5 gap-y-1 text-sm text-slate-700">
      {one && (
        <>
          {T.runLength}
          <LengthField
            form={form}
            draft={draft}
            kind="length"
            label={T.lengthMinLabel}
            value={draft.lengthMin}
            onType={(text) => form.edit((d) => setLength(d, "min", text))}
          />
          {T.minute}
          <LengthField
            form={form}
            draft={draft}
            kind="length"
            label={T.lengthSecLabel}
            value={draft.lengthSec}
            onType={(text) => form.edit((d) => setLength(d, "sec", text))}
          />
          {T.second}
        </>
      )}
      {(!one || kept || draft.repeat !== "1") && (
        <>
          <span>{T.repeatBefore}</span>
          <LengthField
            form={form}
            draft={draft}
            kind="repeat"
            label={T.repeatLabel}
            value={draft.repeat}
            onType={(text) => {
              if (one) setKept(true);
              form.edit((d) => setRepeat(d, text));
            }}
          />
          <span>{T.repeatAfter}</span>
          <b className="font-semibold tabular-nums">
            {total === null ? T.unknown : formatDurationKo(total)}
          </b>
        </>
      )}
    </div>
  );
}

/** 틀렸을 때 가서 들을 글: 표 아래 상자에 적혀 있으면 그 상자, 아니면 칸이 가진 글. */
function LengthField({
  form,
  draft,
  kind,
  label,
  value,
  onType,
}: {
  form: MixForm;
  draft: MixDraft;
  kind: "length" | "repeat";
  label: string;
  value: string;
  onType: (text: string) => void;
}) {
  const boxId = useMixErrorBoxId();
  const ownId = useId();
  const error = form.errors.find((e) => e.kind === kind || e.kind === "too_long");
  const inBox =
    error !== undefined && boxId !== undefined && listedErrors(form.errors).includes(error);
  return (
    <>
      <Input
        numeric
        compact
        inputMode="numeric"
        aria-label={label}
        aria-invalid={error !== undefined || undefined}
        aria-describedby={error === undefined ? undefined : inBox ? boxId : ownId}
        value={value}
        onChange={(e) => onType(e.target.value)}
        className="text-right"
        style={{ width: `max(58px, calc(${value.length}ch + 20px))`, maxWidth: "100%" }}
      />
      {error !== undefined && !inBox && (
        <span id={ownId} hidden>
          {mixErrorText(error, draft)}
        </span>
      )}
    </>
  );
}

// ── 그림 + 슬라이더 ─────────────────────────────────────────────────────────

function Picture({
  draft,
  model: whole,
  cursor,
  caption,
}: {
  draft: MixDraft;
  model: Model;
  cursor: MixCursor;
  caption: string | null;
}) {
  const box = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(FULL_WIDTH);
  useLayoutEffect(() => {
    const el = box.current;
    if (el === null) return;
    const read = () => {
      if (el.clientWidth > 0) setWidth(el.clientWidth);
    };
    read();
    const observer = new ResizeObserver(read);
    observer.observe(el);
    return () => observer.disconnect();
  }, []);
  const frame = useMemo(() => frameOf(whole, width), [whole, width]);
  const plotWidth = width - frame.left - RIGHT;
  const roundWidth = plotWidth / whole.rounds;
  const narrowest = useMemo(() => {
    const allRows = whole.layers.flatMap((l) => l.rows);
    return narrowestPeak(whole.series, (v) => allRows.reduce((n, k) => n + v[k], 0));
  }, [whole]);
  const once =
    whole.rounds > 1 &&
    (roundWidth < MIN_DRAWN_ROUND || (roundWidth * narrowest) / whole.cycle < MIN_DRAWN_PEAK);
  const model = useMemo(() => (once ? { ...whole, rounds: 1 } : whole), [whole, once]);
  const end = model.cycle * model.rounds;
  const drawable = model.layers.length > 0 && end > 0;

  /** 그림의 `t`초로 옮긴다. */
  const moveTo = useCallback(
    (t: number) => cursor.set(once ? { round: 1, inside: t } : repeatAt(draft, t)),
    [cursor, once, draft],
  );
  const point = (e: PointerEvent<SVGSVGElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    const x = ((e.clientX - rect.left) / rect.width) * width - frame.left;
    moveTo(Math.round(Math.max(0, Math.min(1, x / plotWidth)) * end));
  };

  return (
    <div ref={box}>
      {drawable ? (
        <>
          <div className="relative">
            <svg
              viewBox={`0 0 ${width} ${frame.height}`}
              role="img"
              aria-label={T.chartLabel}
              onPointerMove={point}
              onPointerDown={point}
              className="block h-auto w-full touch-pan-y select-none text-xs"
            >
              <Plot model={model} frame={frame} />
              <CursorLine draft={draft} cursor={cursor} once={once} frame={frame} end={end} />
            </svg>
            {model.peak !== null && (
              <PeakLabels
                name={model.peak.name}
                xs={peakTimes(model).map((t) => frame.left + (plotWidth * t) / end)}
                left={frame.left}
                right={width - RIGHT}
              />
            )}
          </div>
          {once && (
            <p className="mb-1 text-xs text-slate-500">{T.drawnOnce(countText(whole.rounds))}</p>
          )}
          {caption !== null && <p className="mb-1 text-xs text-slate-500">{caption}</p>}
        </>
      ) : (
        <p
          className="flex items-center justify-center px-4 text-center text-sm text-slate-500"
          style={model.layers.length > 0 ? { height: frame.height } : undefined}
        >
          {model.layers.length > 0 ? T.chartNoTime : T.chartNoRequests}
        </p>
      )}
      <Now
        draft={draft}
        model={model}
        cursor={cursor}
        once={once}
        end={end}
        left={frame.left}
        moveTo={moveTo}
      />
    </div>
  );
}

const peakTimes = (m: Model): number[] =>
  m.peak === null ? [] : Array.from({ length: m.rounds }, (_, i) => i * m.cycle + m.peak!.t);

const Plot = memo(function Plot({ model, frame }: { model: Model; frame: Frame }) {
  const { width, height, left, max, step } = frame;
  const end = model.cycle * model.rounds;
  const plotWidth = width - left - RIGHT;
  const bottom = height - BOTTOM;
  const x = (t: number) => left + (plotWidth * t) / end;
  const y = (v: number) => bottom - ((bottom - TOP) * v) / max;
  const at = (t: number, v: number) => `${x(t).toFixed(2)},${y(v).toFixed(2)}`;
  const allRows = model.layers.flatMap((l) => l.rows);
  const sum = (v: number[]) => allRows.reduce((n, k) => n + v[k], 0);

  const points = unrolled(model.series, model.rounds);
  let base = points.map(() => 0);
  const areas = model.layers.map((layer) => {
    const from = base;
    base = points.map((p, i) => from[i] + layerValue(layer, p.v));
    const up = points.map((p, i) => at(p.t, base[i]));
    const down = points.map((p, i) => at(p.t, from[i])).reverse();
    return { ...layer, d: `M${[...up, ...down].join("L")}Z` };
  });
  const edges = (plotWidth * narrowestGap(model.series)) / end >= MIN_GAP_FOR_EDGES;
  const edgeWidth = model.layers.length > 4 ? 0.75 : 2;

  const peaks = peakTimes(model);
  const roomy = plotWidth / model.rounds >= MIN_ROUND_WIDTH;
  const unit = end >= 14_400 ? 3600 : end >= 240 ? 60 : 1;
  const unitText = { 3600: T.axisHours, 60: T.axisMinutes, 1: T.axisSeconds }[unit]!;
  const wanted = nice(end / unit / Math.min(8, Math.max(2, Math.floor(plotWidth / 64))));
  const gap = unit === 1 ? Math.max(1, wanted) : wanted;
  const times = Array.from({ length: Math.floor(end / unit / gap + 1e-9) + 1 }, (_, i) => i * gap);
  return (
    <>
      {ticks(max, step).map((v) => (
        <g key={v}>
          <line x1={left} x2={width - RIGHT} y1={y(v)} y2={y(v)} className="stroke-slate-200" />
          <text
            data-y-tick
            x={left - LABEL_GAP}
            y={y(v) + 4}
            textAnchor="end"
            className="fill-slate-600"
          >
            {rateText(v)}
          </text>
        </g>
      ))}
      {areas.map((a, i) => (
        <path
          key={i}
          data-layer={a.name}
          d={a.d}
          fill={a.color}
          stroke={edges ? "#fff" : "none"}
          strokeWidth={edgeWidth}
          strokeLinejoin="round"
        />
      ))}
      {model.written !== null && (
        <path
          data-written
          d={`M${unrolled(model.written, model.rounds)
            .map((p) => at(p.t, sum(p.v)))
            .join("L")}`}
          fill="none"
          strokeWidth={2}
          strokeDasharray="6 4"
          className="stroke-slate-900"
        />
      )}
      {(roomy ? peaks : peaks.slice(0, 1)).map((t) => (
        <line
          key={t}
          data-peak
          x1={x(t)}
          x2={x(t)}
          y1={TOP - 6}
          y2={bottom}
          strokeDasharray="2 3"
          className="stroke-slate-900"
        />
      ))}
      {times.map((n) => {
        const at = x(n * unit);
        return (
          <text
            key={n}
            data-x-tick
            x={at}
            y={height - 8}
            textAnchor={n === 0 ? "start" : at > width - 24 ? "end" : "middle"}
            className="fill-slate-600"
          >
            {unitText(rateText(n))}
          </text>
        );
      })}
    </>
  );
});

function CursorLine({
  draft,
  cursor,
  once,
  frame,
  end,
}: {
  draft: MixDraft;
  cursor: MixCursor;
  once: boolean;
  frame: Frame;
  end: number;
}) {
  const { at, inside } = useMixTime(cursor, draft);
  const x = frame.left + ((frame.width - frame.left - RIGHT) * (once ? inside : at)) / end;
  return (
    <line
      x1={x}
      x2={x}
      y1={TOP}
      y2={frame.height - BOTTOM}
      strokeWidth={2}
      className="stroke-accent-600"
    />
  );
}

/** 가장 높은 시점의 이름. 반복마다 적으면 겹칠 때는 처음 것만 적고 「반복마다」를 붙인다. */
function PeakLabels({
  name,
  xs,
  left,
  right,
}: {
  name: string;
  xs: number[];
  left: number;
  right: number;
}) {
  const first = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ name: 0, more: 0 });
  const startOf = (x: number, w: number) => Math.max(left, Math.min(right - w, x - w / 2));
  const apart = xs.every(
    (x, i) =>
      i === 0 || startOf(x, size.name) - (startOf(xs[i - 1], size.name) + size.name) >= LABEL_GAP,
  );
  useLayoutEffect(() => {
    const [text, more] = [...(first.current?.children ?? [])] as HTMLElement[];
    if (text === undefined) return;
    setSize((old) => ({ name: text.scrollWidth, more: more?.offsetWidth ?? old.more }));
  }, [name, apart]);
  const width = Math.min(size.name + (apart ? 0 : size.more + 4), right - left);
  return (
    <div aria-hidden="true" className="pointer-events-none absolute inset-x-0 top-0.5">
      {(apart ? xs : xs.slice(0, 1)).map((x, i) => (
        <div
          key={i}
          ref={i === 0 ? first : undefined}
          data-peak-name
          className="absolute flex gap-1 whitespace-nowrap text-xs font-semibold text-slate-900"
          style={{ left: startOf(x, width), maxWidth: right - left }}
        >
          <span title={name} className="pointer-events-auto min-w-0 truncate">
            {name}
          </span>
          {!apart && <span className="shrink-0">{T.everyRound}</span>}
        </div>
      ))}
    </div>
  );
}

function Now({
  draft,
  model,
  cursor,
  once,
  end,
  left,
  moveTo,
}: {
  draft: MixDraft;
  model: Model;
  cursor: MixCursor;
  once: boolean;
  end: number;
  left: number;
  moveTo: (t: number) => void;
}) {
  const { round, inside, at } = useMixTime(cursor, draft);
  const time = formatDurationKo(inside);
  const text = once ? T.everyRoundTime(time) : model.rounds > 1 ? T.roundTime(round, time) : time;
  const values = valuesAt(model.series, inside);
  const amounts = model.layers.map((l) => ({ ...l, rate: layerValue(l, values) }));
  const total = amounts.reduce((n, a) => n + a.rate, 0);
  return (
    <>
      <input
        type="range"
        min={0}
        max={end}
        step={1}
        value={once ? inside : at}
        disabled={end === 0}
        onChange={(e) => moveTo(Number(e.target.value))}
        aria-label={T.timeLabel}
        aria-valuetext={text}
        className="mt-1 block accent-accent-600"
        style={{ marginLeft: left - 8, width: `calc(100% - ${left + RIGHT - 16}px)` }}
      />
      <div className="my-2 flex flex-wrap items-baseline gap-x-4 gap-y-0.5 text-sm tabular-nums">
        <b className="text-lg font-bold leading-7">{text}</b>
        {amounts.length > 0 && <span>{T.allRps(rateText(total))}</span>}
      </div>
      {amounts.length > 0 && (
        <>
          <div aria-hidden="true" className="flex h-5 gap-0.5">
            {amounts.map(
              (a, i) =>
                a.rate > 0 && (
                  <i
                    key={i}
                    className="min-w-0 rounded"
                    style={{ flex: `${a.rate / total} 0 0`, background: a.color }}
                  />
                ),
            )}
          </div>
          <div className="mt-2.5 grid grid-cols-4 gap-x-3 gap-y-2 max-[760px]:grid-cols-2">
            {amounts.map((a, i) => (
              <div key={i} data-legend className="flex min-w-0 gap-2">
                <i
                  aria-hidden="true"
                  className="mt-1 h-[11px] w-[11px] flex-none rounded-[3px]"
                  style={{ background: a.color }}
                />
                <div className="min-w-0 tabular-nums">
                  <span data-part title={a.name} className="block truncate text-xs text-slate-600">
                    {a.name}
                  </span>
                  <b data-part className="text-base font-bold">
                    {percentText(total > 0 ? (a.rate / total) * 100 : 0)}
                  </b>
                  <span data-part className="block truncate text-xs text-slate-600">
                    {T.perSecond(rateText(a.rate))}
                  </span>
                </div>
              </div>
            ))}
          </div>
        </>
      )}
    </>
  );
}
