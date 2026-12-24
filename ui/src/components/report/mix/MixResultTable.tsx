// 요청마다 구간마다의 목표와 실제 — 줄 = 요청, 열 = 전체와 구간.
import { useLayoutEffect, useMemo, useRef, useState, type ReactNode, type RefObject } from "react";
import { formatDurationKo } from "../../../i18n/duration";
import { ko } from "../../../i18n/ko";
import {
  difference,
  isFar,
  shareText,
  sumCells,
  type MixNumbers,
  type MixReportModel,
  type MixRowView,
} from "../../../report/mixReport";
import { countText } from "../../run/mix/mixView";
import { drawn, useGridWindow, withGaps } from "../../run/mix/useGridWindow";
import { BOX, BOX_HEAD, BUTTON, CELL, FRAME, HEAD, HINT, NAME, SCROLL, TABLE } from "./mixGrid";
import { CELL_PADDING, columnWidth, latencyText, signedText } from "./mixText";

const T = ko.mixReport;

/** 구간이 이보다 많으면 볼 만한 구간만 먼저 보인다. */
const SEGMENTS_AT_ONCE = 5;

const LINE = "border-slate-100";
const SMALL = "block text-xs leading-[1.45]";
const BADGE = "mb-0.5 inline-block rounded px-[5px] text-[11px] font-semibold leading-[1.45]";

type Cell = Omit<MixNumbers, "planned" | "p95Us"> & {
  p95Us?: number | null; // undefined = p95 줄이 없다
};

function CellLines({ cell }: { cell: Cell }) {
  const { target, sent, errors, p95Us } = cell;
  const diff = sent === null ? 0 : difference({ target, sent });
  return (
    <>
      {sent !== null && <b className="block font-semibold">{T.times(countText(sent))}</b>}
      <small
        className={`${SMALL} ${isFar(diff, target) ? "font-semibold text-amber-800" : "text-slate-600"}`}
      >
        {T.cellTarget(countText(target))}
        {diff !== 0 && ` ${T.cellDifference(signedText(diff))}`}
      </small>
      {errors !== null && (
        <small
          className={`${SMALL} ${errors > 0 ? "font-semibold text-red-700" : "text-slate-600"}`}
        >
          {T.cellErrors(countText(errors), errors > 0 ? shareText(errors, sent ?? 0) : null)}
        </small>
      )}
      {p95Us !== undefined && (
        <small className={`${SMALL} text-slate-600`}>{T.cellP95(latencyText(p95Us))}</small>
      )}
    </>
  );
}

/** 흐름 줄·시작 줄에는 응답 시간이 없다. */
const rowCell = (row: MixRowView, n: MixNumbers): Cell => ({
  target: n.target,
  sent: n.sent,
  errors: n.errors,
  p95Us: row.kind === "request" ? n.p95Us : undefined,
});

function RowName({
  row,
  color,
  pressed,
  onSelect,
}: {
  row: MixRowView;
  color: string;
  pressed: boolean;
  onSelect: ((row: number) => void) | null; // null = 볼 그림이 없다
}) {
  const request = row.kind === "request";
  const text = (
    <span className="min-w-0">
      <b className="block font-semibold">{row.name}</b>
      {request && row.address !== null && (
        <code
          title={row.address}
          className="line-clamp-5 break-all font-mono text-xs leading-[normal] text-slate-600"
        >
          {row.address}
        </code>
      )}
      {!request && <span className={`${SMALL} text-slate-600`}>{T.startCount}</span>}
      {row.merged > 1 && (
        <span className={`${SMALL} text-slate-600`}>{ko.mixRun.mergedSteps(row.merged)}</span>
      )}
    </span>
  );
  if (!request) return text;
  const inside = (
    <>
      <span
        aria-hidden="true"
        className="mt-1 h-[11px] w-[11px] flex-none rounded-[3px]"
        style={{ backgroundColor: color }}
      />
      {text}
    </>
  );
  if (onSelect === null) return <div className="flex gap-2">{inside}</div>;
  return (
    <button
      type="button"
      aria-pressed={pressed}
      onClick={() => onSelect(row.index)}
      className="flex w-full gap-2 text-left"
    >
      {inside}
      <span className="sr-only"> {T.showInPicture}</span>
    </button>
  );
}

/** 초점을 받은 이름 단추가 붙박이 머리 밑에 가리지 않게, 머리 높이만큼 비워 두고 굴린다. */
function useHeadClearance(box: RefObject<HTMLElement>) {
  useLayoutEffect(() => {
    const el = box.current;
    const head = el?.querySelector("thead");
    if (!el || !head) return;
    const read = () => {
      el.style.scrollPaddingTop = `${head.offsetHeight}px`;
    };
    read();
    const observer = new ResizeObserver(read);
    observer.observe(head);
    return () => observer.disconnect();
  }, [box]);
}

export function MixResultTable({
  model,
  selected,
  onSelect,
  sampleHint,
  uncounted,
  colorOf,
}: {
  model: MixReportModel;
  selected: number | null;
  onSelect: (row: number) => void;
  sampleHint: string;
  uncounted: string[]; // 목표가 없는 요청의 이름
  colorOf: (row: number) => string;
}) {
  const { rows, requests, others, segments } = model;
  const [all, setAll] = useState(false);
  const box = useRef<HTMLDivElement>(null);

  const split = segments.length > 1;
  const many = segments.length > SEGMENTS_AT_ONCE;
  // 요청 줄이 없으면 어디가 몰렸는지 말할 수 없다.
  const busiest = split && requests.length > 0 ? model.busiest : null;
  const mostErrors = split ? model.mostErrors : null;
  const shown = split
    ? segments.filter((g) => !many || all || g.index === busiest || g.index === mostErrors)
    : [];

  // 0번 열은 「전체」, 그 뒤가 구간. 「전체」 칸은 화면 밖이어도 그려 줄 높이를 지킨다.
  const columnCount = shown.length + 1;
  const columnPx = useMemo(() => columnWidth(model), [model]);
  const grid = useGridWindow(box, rows.length, columnCount, columnPx);
  useHeadClearance(box);
  const windowed = grid.window !== null;
  const columns = withGaps(drawn(grid.window?.cols ?? null, columnCount, [0]), columnCount);
  const drawnRows = new Set(drawn(grid.window?.rows ?? null, rows.length, []));
  // 보이는 칸만 그릴 때는 모든 열이 같은 폭이다 — 열 자리를 폭으로 셈한다.
  const width = windowed ? { width: columnPx, minWidth: columnPx, maxWidth: columnPx } : undefined;

  const across = (line: string, cell: (column: number) => ReactNode, look: string) =>
    columns.map((c) =>
      "at" in c ? (
        cell(c.at)
      ) : (
        <td
          key={`${line}-${c.from}`}
          colSpan={c.gap}
          style={{ minWidth: c.gap * columnPx }}
          className={look}
        />
      ),
    );
  const tint = (column: number) =>
    column > 0 && shown[column - 1].index === busiest ? "bg-accent-50" : "bg-white";

  const line = (row: MixRowView, pos: number) => {
    const on = row.index === selected;
    const cell = (column: number) => (
      <td
        key={column}
        style={width}
        className={`${CELL} ${LINE} whitespace-nowrap ${tint(column)}`}
      >
        <CellLines cell={rowCell(row, column === 0 ? row : shown[column - 1].cells[row.index])} />
      </td>
    );
    return (
      <tr key={row.index} data-pos={pos}>
        <th
          scope="row"
          className={`${CELL} ${LINE} ${NAME} font-normal ${on ? "bg-slate-100" : "bg-white"}`}
        >
          <RowName
            row={row}
            color={colorOf(row.index)}
            pressed={on}
            onSelect={model.loadStarted ? onSelect : null}
          />
        </th>
        {drawnRows.has(pos) ? (
          across("gap", cell, `border-b ${LINE} bg-white`)
        ) : (
          <>
            {cell(0)}
            {shown.length > 0 && (
              <td colSpan={shown.length} className={`border-b ${LINE} bg-white`} />
            )}
          </>
        )}
      </tr>
    );
  };

  const sumCell = (column: number): Cell => {
    const cells = column === 0 ? requests : requests.map((r) => shown[column - 1].cells[r.index]);
    return sumCells(cells);
  };

  const title = split ? T.resultTitle : T.resultTitleWhole;
  const startsOnly = others.some((r) => r.kind === "start");
  return (
    <div className={BOX}>
      <div className={BOX_HEAD}>
        <h4 className="text-sm font-semibold leading-[1.45]">{title}</h4>
        {many && (
          <button type="button" aria-expanded={all} onClick={() => setAll(!all)} className={BUTTON}>
            {all ? T.showFewerSegments : T.showAllSegments(segments.length)}
          </button>
        )}
      </div>
      <div className={FRAME}>
        <div
          ref={box}
          onScroll={grid.onScroll}
          tabIndex={0}
          role="group"
          aria-label={title}
          className={SCROLL}
        >
          <table aria-label={title} className={TABLE}>
            <thead>
              <tr>
                <th scope="col" className={`${HEAD} ${NAME} top-0 !z-[3] bg-white`}>
                  {T.headRequest}
                </th>
                {across(
                  "head",
                  (column) => {
                    const look = `${HEAD} sticky top-0 z-[2] ${windowed ? "" : "whitespace-nowrap"} ${tint(column)}`;
                    if (column === 0) {
                      return (
                        <th key={column} scope="col" style={width} className={look}>
                          {T.headWhole}
                          <small className={`${SMALL} font-normal text-slate-600`}>
                            {formatDurationKo(model.total)}
                          </small>
                        </th>
                      );
                    }
                    const g = shown[column - 1];
                    return (
                      <th key={column} scope="col" style={width} className={look}>
                        {g.index === busiest && (
                          <span className={`${BADGE} bg-accent-100 text-accent-800`}>
                            {model.reached ? T.busiestBadge : T.busiestBadgeAhead}
                          </span>
                        )}
                        {g.index === mostErrors && (
                          <span className={`${BADGE} bg-red-100 text-red-700`}>
                            {T.mostErrorsBadge}
                          </span>
                        )}
                        <span
                          title={g.name}
                          style={windowed ? { maxWidth: columnPx - CELL_PADDING } : undefined}
                          className="ml-auto line-clamp-4 w-max max-w-[240px] whitespace-normal"
                        >
                          {g.name}
                        </span>
                        <small className={`${SMALL} font-normal text-slate-600`}>
                          {T.timeRange(formatDurationKo(g.start), formatDurationKo(g.end))}
                        </small>
                      </th>
                    );
                  },
                  "sticky top-0 z-[2] border-b border-slate-300 bg-white",
                )}
              </tr>
            </thead>
            <tbody>
              {requests.map((r, pos) => line(r, pos))}
              {requests.length > 0 && (
                <tr className="text-slate-700">
                  <th
                    scope="row"
                    className={`${CELL} ${NAME} border-transparent bg-white font-normal`}
                  >
                    {T.sumRow}
                  </th>
                  {across(
                    "sum",
                    (column) => (
                      <td
                        key={column}
                        style={width}
                        className={`${CELL} whitespace-nowrap border-transparent ${tint(column)}`}
                      >
                        <CellLines cell={sumCell(column)} />
                      </td>
                    ),
                    "bg-white",
                  )}
                </tr>
              )}
              {others.length > 0 && (
                <tr className="text-xs leading-[1.45] text-slate-600">
                  <td className={`${CELL} ${LINE} ${NAME} bg-slate-50`}>
                    {startsOnly ? T.startGroup : ko.mixRun.uncountedFlows}
                  </td>
                  <td colSpan={columnCount} className={`${CELL} ${LINE} bg-slate-50 !text-left`}>
                    {startsOnly ? T.startGroupNote : T.flowGroupNote}
                  </td>
                </tr>
              )}
              {others.map((r, i) => line(r, requests.length + i))}
            </tbody>
          </table>
        </div>
      </div>
      <p className={HINT}>
        {model.repeat > 1 && split && T.repeatHint(countText(model.repeat))}
        {sampleHint}
        {T.receivedHint}
      </p>
      {uncounted.length > 0 && <p className={HINT}>{T.noTargetHint(uncounted.join(", "))}</p>}
    </div>
  );
}
