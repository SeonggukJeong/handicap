// 「시간에 따른 목표와 실제」 상자 — 요청 하나를 크게 그려 고른 시각의 숫자를 읽어 주거나, 모두 작게 그린다.
import {
  memo,
  useCallback,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type RefObject,
} from "react";
import type { ReportRequestMix } from "../../../api/schemas";
import { formatDurationKo } from "../../../i18n/duration";
import { ko } from "../../../i18n/ko";
import { binAt, type MixBin } from "../../../report/mixBins";
import type { MixReportModel, MixRowView } from "../../../report/mixReport";
import { MIX_OTHER_COLOR } from "../../run/mix/mixPlan";
import { rateText } from "../../run/mix/mixView";
import { Select } from "../../ui/Select";
import { SampleTag } from "../SampleTag";
import {
  binSeconds,
  binsOf,
  centerOf,
  frameOf,
  plotColumns,
  smallChartWidth,
} from "./mixChartLayout";
import { BOX, BOX_HEAD, HINT } from "./mixGrid";
import { MixRequestChart } from "./MixRequestChart";
import { MixSmallCharts } from "./MixSmallCharts";
import { latencyText } from "./mixText";

const T = ko.mixReport;

export type MixView = "big" | "small";

/** 작은 그림에서는 요청마다 색이 달라 범례의 「실제」는 색을 갖지 않는다. */
const ANY_REQUEST = "#475569";

const MIN_WIDTH = 320;
const MAX_WIDTH = 1080;
const HEIGHTS: [number, number, number] = [190, 96, 62];
/** 옅게 겹쳐 그리는 다른 요청의 수. */
const FAINT = 12;
/** 막대 손잡이의 지름(px). */
const THUMB = 16;

/** 상자의 폭(px). 잴 수 없으면 가장 넓게. */
function useWidth(box: RefObject<HTMLElement>): number {
  const [width, setWidth] = useState(MAX_WIDTH);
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
  }, [box]);
  return width;
}

/** 처음 볼 시각: 가장 몰린 구간의 90% 자리. 구간이 하나면 한가운데. 실행이 그 앞에서 끝났으면 마지막 초. */
function firstTime({ segments, busiest, total, end }: MixReportModel): number {
  const g = segments[busiest];
  const wanted = segments.length > 1 ? g.end - (g.end - g.start) / 10 : Math.floor(total / 2);
  return Math.max(0, Math.min(wanted, end - 1));
}

/** 고른 칸의 시각과 숫자. */
function readings(bin: MixBin, model: MixReportModel): string[] {
  const round = Math.min(model.repeat - 1, Math.floor(bin.from / model.length));
  const time = formatDurationKo(bin.from - round * model.length);
  return [
    model.repeat > 1 ? ko.mixRun.roundTime(round + 1, time) : time,
    bin.target === null ? T.nowLate : T.nowTarget(rateText(bin.target)),
    ...(bin.sent === null
      ? [model.ending === "early" ? T.nowEnded : T.nowStopped]
      : [
          T.nowSent(rateText(bin.sent)),
          T.nowErrors(rateText(bin.errors ?? 0)),
          T.cellP95(latencyText(bin.p95Us)),
        ]),
  ];
}

export function MixPicture({
  mix,
  model,
  selected,
  onSelect,
  colorOf,
  sampleTag,
  view,
  onView,
  onOpen,
  opened,
}: {
  mix: ReportRequestMix;
  model: MixReportModel;
  selected: number; // 요청 줄의 번호
  onSelect: (row: number) => void;
  colorOf: (row: number) => string;
  sampleTag: string | null;
  view: MixView;
  onView: (view: MixView) => void;
  onOpen: (row: number) => void; // 작은 그림의 이름: 그 요청을 크게 연다
  opened: number; // 작은 보기에서 요청 하나를 크게 연 횟수
}) {
  const big = view === "big";
  const box = useRef<HTMLDivElement>(null);
  const boxWidth = useWidth(box);
  const width = Math.max(MIN_WIDTH, Math.min(MAX_WIDTH, boxWidth));
  const smallWidth = smallChartWidth(boxWidth);
  const grouped = binSeconds(model, big ? width : smallWidth, !big);
  const [othersShown, setOthersShown] = useState(true);
  const [allSmall, setAllSmall] = useState(false);
  // 작은 그림이 걷히면 누른 자리가 사라지거나 화면 밖으로 밀리므로, 열린 요청의 칩(없으면 선택 칸)으로 간다.
  const root = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    if (opened === 0) return;
    root.current
      ?.querySelector<HTMLElement>('[data-chips] [aria-pressed="true"], [data-chips] select')
      ?.focus();
  }, [opened]);
  // 칸 번호가 아니라 시각을 들고 있어 폭이 바뀌어도 같은 곳을 가리킨다.
  const [time, setTime] = useState(() => firstTime(model));
  const { requests } = model;
  const bins = binsOf(mix, model, selected, plotColumns(width, false));
  const cursor = binAt(bins, time);
  // 막대의 손잡이가 그림의 세로선 아래에 서도록, 첫 칸과 마지막 칸의 가운데 사이를 움직이게 한다.
  const frame = frameOf(width, HEIGHTS, false, bins);
  const firstX = centerOf(bins.bins[0], model, frame);
  const lastX = centerOf(bins.bins[bins.bins.length - 1], model, frame);
  const moveTo = useCallback((bin: number) => setTime(bins.bins[bin].from), [bins]);
  const context = useMemo(
    () =>
      othersShown
        ? requests
            .filter((r) => r.index !== selected)
            .sort((a, b) => b.target - a.target || a.index - b.index)
            .slice(0, FAINT)
            .map((r) => ({ row: r.index, color: colorOf(r.index) }))
        : [],
    [othersShown, requests, selected, colorOf],
  );
  const now = readings(bins.bins[cursor], model);
  const color = colorOf(selected);
  return (
    <div ref={root} className={BOX}>
      <div className={BOX_HEAD}>
        <div className="flex flex-wrap items-center gap-x-2">
          <h4 className="text-sm font-semibold leading-[1.45]">{T.pictureTitle}</h4>
          {sampleTag !== null && <SampleTag name={sampleTag} />}
        </div>
        <div className="flex flex-wrap items-center gap-x-4 gap-y-1 text-xs leading-[1.45] text-slate-600">
          <Key color="#0f172a" dashed text={T.headTarget} />
          <Key color={big ? color : ANY_REQUEST} text={T.keyActual} />
          {big && requests.length > 1 && (
            <label className="inline-flex items-center gap-[5px]">
              <input
                type="checkbox"
                checked={othersShown}
                onChange={(e) => setOthersShown(e.target.checked)}
                className="accent-accent-600"
              />
              {requests.length - 1 > FAINT ? T.showTopOthers(FAINT) : T.showOthers}
            </label>
          )}
          <ViewSwitch view={view} onView={onView} />
        </div>
      </div>
      {big && (
        <Chips requests={requests} selected={selected} onSelect={onSelect} colorOf={colorOf} />
      )}
      {/* 두 보기가 같은 상자를 쓴다 — 폭은 여기서 한 번만 잰다. */}
      <div ref={box}>
        {!big && (
          <MixSmallCharts
            mix={mix}
            model={model}
            width={smallWidth}
            colorOf={colorOf}
            all={allSmall}
            onAll={() => setAllSmall(true)}
            onOpen={onOpen}
          />
        )}
        {big && (
          <>
            <div
              data-testid="mix-readout"
              className="mb-1 mt-2.5 flex min-h-[45px] flex-wrap content-start items-baseline gap-x-[18px] gap-y-0.5 tabular-nums sm:min-h-[27px]"
            >
              {now.map((text, i) =>
                i === 0 ? (
                  <b key={i} className="whitespace-nowrap text-base font-semibold leading-[1.45]">
                    {text}
                  </b>
                ) : (
                  <span key={i} className="whitespace-nowrap text-slate-700">
                    {text}
                  </span>
                ),
              )}
            </div>
            <MixRequestChart
              mix={mix}
              model={model}
              row={selected}
              width={width}
              heights={HEIGHTS}
              small={false}
              color={color}
              context={context}
              cursor={cursor}
              onPoint={moveTo}
            />
            <input
              type="range"
              min={0}
              max={bins.bins.length - 1}
              step={1}
              value={cursor}
              onChange={(e) => moveTo(Number(e.target.value))}
              aria-label={T.timeLabel}
              aria-valuetext={now.join(", ")}
              className="mt-0.5 block accent-accent-600"
              style={{
                marginLeft: `calc(${(firstX / width) * 100}% - ${THUMB / 2}px)`,
                width: `calc(${((lastX - firstX) / width) * 100}% + ${THUMB}px)`,
              }}
            />
          </>
        )}
      </div>
      {big && bins.bins.every((b) => (b.errors ?? 0) === 0) && <p className={HINT}>{T.noErrors}</p>}
      {grouped > 1 && <p className={HINT}>{T.grouped(formatDurationKo(grouped))}</p>}
    </div>
  );
}

const SWITCH =
  "whitespace-nowrap px-3 py-1 focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-accent-600";

/** 「하나씩 크게 / 모두 작게」. */
function ViewSwitch({ view, onView }: { view: MixView; onView: (view: MixView) => void }) {
  const button = (value: MixView, text: string) => (
    <button
      type="button"
      aria-pressed={view === value}
      onClick={() => onView(value)}
      className={`${SWITCH} ${value === "small" ? "border-l border-slate-300" : ""} ${
        view === value ? "bg-accent-50 font-semibold text-accent-800" : "bg-white"
      }`}
    >
      {text}
    </button>
  );
  return (
    <div
      role="group"
      aria-label={T.viewGroup}
      className="inline-flex overflow-hidden rounded-md border border-slate-300 text-[13px] text-slate-900"
    >
      {button("big", T.viewBig)}
      {button("small", T.viewSmall)}
    </div>
  );
}

function Key({ color, dashed = false, text }: { color: string; dashed?: boolean; text: string }) {
  return (
    <span>
      <span
        aria-hidden="true"
        className={`mr-[5px] inline-block w-5 border-t-2 align-[4px] ${dashed ? "border-dashed" : ""}`}
        style={{ borderColor: color }}
      />
      {text}
    </span>
  );
}

const CHIP =
  "inline-flex max-w-[260px] items-center gap-1.5 rounded-md border bg-white px-2.5 py-1";

/** 색이 있는 요청은 단추로, 나머지는 선택 칸으로 고른다. */
const Chips = memo(function Chips({
  requests,
  selected,
  onSelect,
  colorOf,
}: {
  requests: MixRowView[];
  selected: number;
  onSelect: (row: number) => void;
  colorOf: (row: number) => string;
}) {
  const chips = requests.filter((r) => colorOf(r.index) !== MIX_OTHER_COLOR);
  const rest = requests.filter((r) => colorOf(r.index) === MIX_OTHER_COLOR);
  const chosen = rest.find((r) => r.index === selected);
  return (
    <div data-chips="" className="flex flex-wrap gap-1.5">
      {chips.map((r) => {
        const on = r.index === selected;
        return (
          <button
            key={r.index}
            type="button"
            aria-pressed={on}
            onClick={() => onSelect(r.index)}
            className={`${CHIP} ${
              on
                ? "border-slate-900 font-semibold shadow-[inset_0_0_0_1px_#0f172a]"
                : "border-slate-300"
            }`}
          >
            <span
              aria-hidden="true"
              className="h-[11px] w-[11px] flex-none rounded-[3px]"
              style={{ backgroundColor: colorOf(r.index) }}
            />
            <span title={r.label} className="truncate">
              {r.label}
            </span>
          </button>
        );
      })}
      {rest.length > 0 && (
        <div className="max-w-[260px]">
          <Select
            aria-label={T.otherRequests}
            title={chosen?.label}
            value={chosen?.index ?? ""}
            onChange={(e) => {
              if (e.target.value !== "") onSelect(Number(e.target.value));
            }}
          >
            <option value="">{ko.mixRun.others(rest.length)}</option>
            {rest.map((r) => (
              <option key={r.index} value={r.index}>
                {r.label}
              </option>
            ))}
          </Select>
        </div>
      )}
    </div>
  );
});
