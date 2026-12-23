// 요청별 목표를 적는 표 — 줄 = 요청, 열 = 시점.
import {
  memo,
  useCallback,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type FocusEvent,
  type ReactNode,
} from "react";
import type { MixPreviewState } from "../../../api/hooks";
import { ko } from "../../../i18n/ko";
import { Input } from "../../ui/Input";
import {
  addPoint,
  MAX_POINTS,
  mergeRows,
  mergeTarget,
  pointLabel,
  pointRates,
  pointSum,
  pointUnread,
  removePoint,
  rowLabel,
  setCell,
  setPointName,
  setPointTime,
  setTotal,
  sortPoints,
  splitRow,
  stepUrl,
  type MixCell,
  type MixDraft,
  type MixError,
  type MixRowDraft,
} from "./mixDraft";
import { badCells } from "./mixPlan";
import type { MixTable } from "./mixTable";
import { countText, percentText, rateText, rowColors } from "./mixView";
import { drawn, POINT_WIDTH, useGridWindow, withGaps } from "./useGridWindow";
import type { MixForm } from "./useMixForm";

const T = ko.mixRun;

const CELL = "border-b px-2 py-[7px] align-top tabular-nums";
const LINE = "border-slate-100 bg-white";
/** 옆으로 밀어도 남는 첫 열. 상자의 안쪽 여백(14px)까지 덮는다. */
const NAME =
  "sticky -left-3.5 z-[1] w-[222px] min-w-[222px] pl-3.5 text-left shadow-[1px_0_#e2e8f0] max-[760px]:w-[150px] max-[760px]:min-w-[150px]";
const POINT = "w-[140px] min-w-[140px] max-w-[140px] text-right";
const TOTAL = "min-w-[100px] whitespace-nowrap text-right";
const LINK = "text-left text-xs text-accent-700 underline";

/** 88px에 들어가지 않는 긴 수는 칸을 열 폭까지 넓힌다. */
const boxWidth = (text: string) => (text.length > 7 ? "w-full" : "w-[88px]");

type Edit = MixForm["edit"];

/** 값 칸 하나. 답이 바뀌어도 글자가 그대로면 다시 그리지 않는다. */
const ValueCell = memo(function ValueCell({
  row,
  point,
  at,
  text,
  label,
  note,
  bad,
  invalid,
  errorId,
  edit,
}: {
  row: number | null; // null = 전체 RPS
  point: number;
  at: string;
  text: string;
  label: string;
  note: string;
  bad: boolean;
  invalid: boolean;
  errorId: string;
  edit: Edit;
}) {
  return (
    <td
      data-at={at}
      className={`${CELL} ${POINT} ${row === null ? "border-slate-100 bg-accent-50" : LINE}`}
    >
      <div className={`ml-auto ${boxWidth(text)}`}>
        <Input
          numeric
          inputMode="decimal"
          aria-label={label}
          aria-invalid={invalid ? true : undefined}
          aria-describedby={invalid ? errorId : undefined}
          title={text.length > 12 ? text : undefined}
          value={text}
          onChange={(e) => {
            const typed = e.target.value;
            edit((d) => (row === null ? setTotal(d, point, typed) : setCell(d, point, row, typed)));
          }}
          className={`text-right ${row === null ? "font-semibold" : ""} ${
            bad && !invalid ? "!border-amber-600 bg-amber-50 focus:!border-accent-500" : "bg-white"
          }`}
        />
      </div>
      {note !== "" && (
        <small
          className={`mt-0.5 block text-xs ${bad ? "font-semibold text-amber-800" : "text-slate-600"}`}
        >
          {note}
        </small>
      )}
    </td>
  );
});

const RowName = memo(function RowName({
  row,
  at,
  name,
  url,
  title,
  color,
  mergeName,
  onSplit,
  onMerge,
}: {
  row: MixRowDraft;
  at: number;
  name: string;
  url: string | null;
  title: string;
  color: string | null;
  mergeName: string | null;
  onSplit: (row: number) => void;
  onMerge: (row: number) => void;
}) {
  const steps = row.kind === "steps" ? row.steps.length : 0;
  return (
    // 높이는 칸의 입력과 아래 글이 차지하는 만큼 — 칸을 그리지 않는 줄도 같은 높이로 남는다.
    <td
      title={title}
      className={`${CELL} ${LINE} ${NAME} ${row.kind === "steps" ? "h-[65px]" : ""}`}
    >
      <div className="flex gap-2">
        {color !== null && (
          <span
            aria-hidden="true"
            className="mt-1 h-[11px] w-[11px] flex-none rounded-[3px]"
            style={{ backgroundColor: color }}
          />
        )}
        <div className="min-w-0">
          <b className="block font-semibold">{name}</b>
          {url !== null && (
            <code className="line-clamp-5 font-mono text-xs text-slate-600">{url}</code>
          )}
          {row.kind !== "steps" && (
            <span className="block text-xs text-slate-600">{T.startsPerSecond}</span>
          )}
          {row.kind !== "start" && row.isNew && (
            <span className="block text-xs text-slate-600">
              {row.kind === "flow" ? T.newFlow : T.newRequest}
            </span>
          )}
          {steps > 1 && (
            <span className="block text-xs text-slate-600">
              {T.mergedSteps(steps)} ·{" "}
              <button
                type="button"
                aria-label={T.splitLabel(name)}
                onClick={() => onSplit(at)}
                className={LINK}
              >
                {T.split}
              </button>
            </span>
          )}
          {mergeName !== null && (
            <button type="button" onClick={() => onMerge(at)} className={LINK}>
              {T.merge(mergeName)}
            </button>
          )}
        </div>
      </div>
    </td>
  );
});

/** 시점마다 빨갛게 할 칸. */
type Marks = {
  names: Set<number>;
  times: Set<number>;
  totals: Set<number>;
  ratios: Set<number>; // 비율이 모두 0
  sums: Set<number>; // 합이 상한을 넘음
};

function marksOf(errors: MixError[]): Marks {
  const m: Marks = {
    names: new Set(),
    times: new Set(),
    totals: new Set(),
    ratios: new Set(),
    sums: new Set(),
  };
  for (const e of errors) {
    if (e.kind === "name") m.names.add(e.point);
    else if (e.kind === "time") m.times.add(e.point);
    else if (e.kind === "same_time") m.times.add(e.a).add(e.b);
    else if (e.kind === "total") m.totals.add(e.point);
    else if (e.kind === "ratio_zero") m.ratios.add(e.point);
    else if (e.kind === "sum") m.sums.add(e.point);
  }
  return m;
}

/** 줄 이름 칸의 글. 초안에서 `rows`만 읽으므로 칸 값을 고칠 때는 바뀌지 않는다. */
function rowTexts(d: MixDraft, t: MixTable) {
  const labels = d.rows.map((r) => rowLabel(r, t));
  return d.rows.map((row, k) => {
    const { name, url } = labels[k];
    const target = mergeTarget(d, k, t);
    const steps =
      row.kind !== "steps"
        ? [name]
        : row.steps.map((s) => {
            const found = t.steps.find((x) => x.id === s.id);
            return found === undefined ? s.url : `${found.name}\n${stepUrl(found)}`;
          });
    return {
      name,
      url,
      title: steps.join("\n"),
      mergeName: target === null ? null : labels[target].name,
    };
  });
}

export function MixTargetTable({
  form,
  preview,
  errorId,
}: {
  form: MixForm;
  preview: MixPreviewState;
  errorId: string; // 오류 글 상자의 id
}) {
  if (form.draft === null || form.table === null) return null;
  return (
    <TargetTable
      draft={form.draft}
      table={form.table}
      errors={form.errors}
      edit={form.edit}
      preview={preview}
      errorId={errorId}
    />
  );
}

function TargetTable({
  draft,
  table,
  errors,
  edit,
  preview,
  errorId,
}: {
  draft: MixDraft;
  table: MixTable;
  errors: MixError[];
  edit: Edit;
  preview: MixPreviewState;
  errorId: string;
}) {
  const { plan, fresh } = preview;
  const { rows, points } = draft;
  const share = draft.entry === "share";
  const one = points.length === 1;
  const fullId = useId();
  const box = useRef<HTMLDivElement>(null);
  const addButton = useRef<HTMLButtonElement>(null);

  // 요청 줄 먼저, 셀 수 없는 흐름은 아래에.
  const order = useMemo(() => {
    const at = rows.map((_, k) => k);
    const request = (k: number) => rows[k].kind === "steps";
    return { requests: at.filter(request), others: at.filter((k) => !request(k)) };
  }, [rows]);

  // ── 보이는 칸만 그리기 ──
  const grid = useGridWindow(box, rows.length, points.length);
  // 초점이 든 칸은 화면 밖으로 나가도 남긴다. 정렬로 열이 옮겨져도 따라가게 key로 기억한다.
  const [active, setActive] = useState<{ row: string; point: string } | null>(null);
  const around = (at: number, count: number) => [0, count - 1, at - 1, at, at + 1];
  const activeCol = active === null ? 0 : points.findIndex((p) => p.key === active.point);
  const activeRow =
    active === null
      ? 0
      : [...order.requests, ...order.others].findIndex((k) => rows[k].key === active.row);
  const cols = withGaps(
    drawn(grid.window?.cols ?? null, points.length, around(activeCol, points.length)),
    points.length,
  );
  const drawnRows = new Set(
    drawn(grid.window?.rows ?? null, rows.length, around(activeRow, rows.length)),
  );
  const onFocus = (e: FocusEvent<HTMLElement>) => {
    const at = e.target.closest<HTMLElement>("[data-at]")?.dataset.at;
    if (grid.window === null || at === undefined) return;
    const [point, row] = JSON.parse(at) as [string, string];
    setActive({ row, point });
  };

  // ── 초점: 다음 그리기가 끝난 뒤 한 번 ──
  const afterDraw = useRef<(() => void) | null>(null);
  const latest = useRef(draft);
  useLayoutEffect(() => {
    latest.current = draft;
    const run = afterDraw.current;
    afterDraw.current = null;
    run?.();
  });
  const focusLater = (find: () => HTMLElement | null | undefined) => {
    afterDraw.current = () => find()?.focus();
  };
  const inBox = (selector: string) => box.current?.querySelector<HTMLElement>(selector);

  const add = () => {
    focusLater(() => inBox(`[data-name="${latest.current.points.length - 1}"]`));
    edit(addPoint);
  };
  const remove = (point: number) => {
    const next = Math.min(point, points.length - 2);
    focusLater(() => (points.length === 2 ? addButton.current : inBox(`[data-remove="${next}"]`)));
    edit((d) => removePoint(d, point));
  };
  const starts = useMemo(
    () => (fresh && plan !== null ? plan.points.map((p) => p.starts) : null),
    [fresh, plan],
  );
  const split = useCallback(
    (row: number) => {
      afterDraw.current = () =>
        box.current
          ?.querySelector<HTMLElement>(`tr[data-row="${row}"] :is(button, input)`)
          ?.focus();
      edit((d) => splitRow(d, row, table, starts));
    },
    [edit, table, starts],
  );
  const merge = useCallback(
    (row: number) => {
      const target = mergeTarget(latest.current, row, table);
      if (target === null) return;
      const into = Math.min(row, target);
      afterDraw.current = () =>
        box.current
          ?.querySelector<HTMLElement>(`tr[data-row="${into}"] :is(button, input)`)
          ?.focus();
      edit((d) => mergeRows(d, into, Math.max(row, target)));
    },
    [edit, table],
  );

  // ── 시각 순 정렬: 분·초 칸을 모두 떠난 뒤 ──
  const pressed = useRef(false); // 표 안에서 마우스를 누르고 있는가
  const waiting = useRef<string | null>(null);
  const sortNow = (key: string) => {
    const next = sortPoints(latest.current);
    if (next === latest.current) return;
    const el = document.activeElement;
    if (el instanceof HTMLElement && el.dataset.time === key) return;
    // 열은 point의 key를 따라 옮겨지고, 초점과 고른 글자는 React가 되돌린다(스크롤 자리도 그대로 둔다).
    if (el instanceof HTMLElement && box.current?.contains(el)) {
      afterDraw.current = () => el.scrollIntoView?.({ block: "nearest", inline: "nearest" });
    }
    edit(sortPoints);
  };
  const settle = (key: string) =>
    // 초점이 새 칸에 자리 잡은 뒤에. 누르는 중에 열이 움직이면 뗄 때 다른 단추 위라 눌리지 않는다.
    setTimeout(() => {
      if (pressed.current) waiting.current = key;
      else sortNow(key);
    }, 0);
  const onPress = () => {
    pressed.current = true;
    const release = () => {
      window.removeEventListener("pointerup", release);
      window.removeEventListener("pointercancel", release);
      // click이 끝난 뒤.
      setTimeout(() => {
        pressed.current = false;
        const key = waiting.current;
        waiting.current = null;
        if (key !== null) sortNow(key);
      }, 0);
    };
    window.addEventListener("pointerup", release);
    window.addEventListener("pointercancel", release);
  };
  const onTimeBlur = (e: FocusEvent<HTMLInputElement>, key: string) => {
    const to = e.relatedTarget;
    if (to instanceof HTMLElement && to.dataset.time === key) return;
    settle(key);
  };

  // ── 칸의 글 ──
  const marks = useMemo(() => marksOf(errors), [errors]);
  const texts = useMemo(() => rowTexts({ ...latest.current, rows }, table), [rows, table]);
  const colors = useMemo(() => rowColors(draft, plan), [draft, plan]);
  const columns = new Map(
    cols.flatMap((c) => {
      if (!("at" in c)) return [];
      const i = c.at;
      const unread = pointUnread(draft, i);
      const answer = plan?.points[i];
      return [
        [
          i,
          {
            label: one ? T.wholeRun : pointLabel(draft, i),
            unread,
            rates: pointRates(draft, i),
            sum: pointSum(draft, i),
            bad: answer === undefined ? [] : badCells(answer),
            actual: answer?.actual ?? [],
          },
        ] as const,
      ];
    }),
  );

  const across = (key: string, cell: (point: number) => ReactNode, className = LINE) =>
    cols.map((c) =>
      "at" in c ? (
        cell(c.at)
      ) : (
        <td
          key={`${key}-${c.from}`}
          colSpan={c.gap}
          style={{ minWidth: c.gap * POINT_WIDTH }}
          className={`border-b ${className}`}
        />
      ),
    );

  const noteOf = (k: number, i: number): { note: string; bad: boolean } => {
    const c = columns.get(i)!;
    if (c.bad[k]) return { note: T.willSend(rateText(c.actual[k])), bad: true };
    if (rows[k].kind !== "steps") return { note: "", bad: false };
    if (c.unread || c.sum <= 0) return { note: T.unknown, bad: false };
    const note = share
      ? T.perSecond(rateText(c.rates[k]))
      : percentText((c.rates[k] / c.sum) * 100);
    return { note, bad: false };
  };
  const isInvalid = (cell: MixCell, k: number, i: number) => {
    if (cell.value === null) return true;
    const request = rows[k].kind === "steps";
    if (marks.ratios.has(i) && request) return true;
    return marks.sums.has(i) && cell.value > 0 && !(share && request);
  };

  const expected = (k: number) => {
    if (plan === null) return T.unknown;
    const n = countText(plan.expected_requests[k] ?? 0);
    return rows[k].kind === "steps" ? T.expectedRequests(n) : T.expectedStarts(n);
  };
  const expectedSum = () =>
    plan === null
      ? T.unknown
      : T.expectedRequests(
          countText(order.requests.reduce((n, k) => n + (plan.expected_requests[k] ?? 0), 0)),
        );
  const sumText = (i: number) => {
    const c = columns.get(i)!;
    if (c.unread) return T.unknown;
    if (!share) return T.sumRps(rateText(c.sum));
    const ratios = order.requests.reduce((n, k) => n + (points[i].cells[k].value ?? 0), 0);
    if (ratios === 0) return percentText(0);
    return Math.abs(ratios - 100) < 0.05 ? percentText(100) : T.sumFitted(rateText(ratios));
  };

  const line = (k: number, pos: number) => (
    <tr key={rows[k].key} data-row={k} data-pos={pos}>
      <RowName
        row={rows[k]}
        at={k}
        name={texts[k].name}
        url={texts[k].url}
        title={texts[k].title}
        color={colors[k]}
        mergeName={texts[k].mergeName}
        onSplit={split}
        onMerge={merge}
      />
      {drawnRows.has(pos) ? (
        across("gap", (i) => {
          const cell = points[i].cells[k];
          return (
            <ValueCell
              key={points[i].key}
              row={k}
              point={i}
              at={JSON.stringify([points[i].key, rows[k].key])}
              text={cell.text}
              label={T.cellLabel(texts[k].name, columns.get(i)!.label)}
              {...noteOf(k, i)}
              invalid={isInvalid(cell, k, i)}
              errorId={errorId}
              edit={edit}
            />
          );
        })
      ) : (
        <td colSpan={points.length} className={`border-b ${LINE}`} />
      )}
      <td className={`${CELL} ${LINE} ${TOTAL} text-slate-700`}>{expected(k)}</td>
    </tr>
  );

  const full = points.length >= MAX_POINTS;
  return (
    <>
      <div
        ref={box}
        onScroll={grid.onScroll}
        onFocus={onFocus}
        onPointerDown={onPress}
        className="-mx-3.5 max-h-[600px] scroll-pl-[236px] scroll-pt-[84px] overflow-auto px-3.5 text-sm max-[760px]:scroll-pl-[164px]"
      >
        <table aria-label={T.tableLabel} className="w-max border-separate border-spacing-0">
          <thead>
            <tr>
              <th
                scope="col"
                className={`${CELL} sticky top-0 border-slate-300 bg-white font-semibold ${NAME} !z-[3]`}
              >
                {T.headRequest}
              </th>
              {cols.map((c) => {
                const head = "sticky top-0 z-[2] border-b border-slate-300 bg-white";
                if (!("at" in c)) {
                  return (
                    <td
                      key={`gap-${c.from}`}
                      colSpan={c.gap}
                      style={{ minWidth: c.gap * POINT_WIDTH }}
                      className={head}
                    />
                  );
                }
                const i = c.at;
                const p = points[i];
                if (one) {
                  return (
                    <th
                      key={p.key}
                      scope="col"
                      className={`${CELL} ${head} ${POINT} !px-1.5 font-semibold`}
                    >
                      {T.wholeRun}
                    </th>
                  );
                }
                const badTime = marks.times.has(i);
                const time = (part: "min" | "sec", label: string) => (
                  <span className="w-[38px] flex-none" style={wide(p[part])}>
                    <Input
                      numeric
                      inputMode="numeric"
                      data-time={p.key}
                      aria-label={label}
                      aria-invalid={badTime ? true : undefined}
                      aria-describedby={badTime ? errorId : undefined}
                      value={p[part]}
                      onChange={(e) => {
                        const typed = e.target.value;
                        edit((d) => setPointTime(d, i, part, typed));
                      }}
                      onBlur={(e) => onTimeBlur(e, p.key)}
                      className="!px-[5px] !py-[3px] text-right"
                    />
                  </span>
                );
                const badName = marks.names.has(i);
                return (
                  <th
                    key={p.key}
                    scope="col"
                    data-at={JSON.stringify([p.key, ""])}
                    className={`${CELL} ${head} ${POINT} !px-1.5`}
                  >
                    <Input
                      data-name={i}
                      aria-label={T.pointNameLabel(i + 1)}
                      aria-invalid={badName ? true : undefined}
                      aria-describedby={badName ? errorId : undefined}
                      placeholder={T.pointName(i + 1)}
                      title={p.name === "" ? undefined : p.name}
                      value={p.name}
                      onChange={(e) => {
                        const typed = e.target.value;
                        edit((d) => setPointName(d, i, typed));
                      }}
                      className="text-right font-semibold"
                    />
                    <span className="mt-1 flex flex-wrap items-center justify-end gap-0.5 font-normal text-slate-600">
                      {time("min", T.pointMinLabel(i + 1))}
                      {T.minute}
                      {time("sec", T.pointSecLabel(i + 1))}
                      {T.second}
                      <button
                        type="button"
                        data-remove={i}
                        aria-label={T.removePoint(columns.get(i)!.label)}
                        onClick={() => remove(i)}
                        className="pl-0.5 text-slate-500 hover:text-slate-900"
                      >
                        ×
                      </button>
                    </span>
                  </th>
                );
              })}
              <th
                scope="col"
                className={`${CELL} sticky top-0 z-[2] border-slate-300 bg-white font-semibold text-slate-700 ${TOTAL}`}
              >
                {T.headTotal}
              </th>
            </tr>
          </thead>
          <tbody>
            {share && (
              <tr className="font-semibold">
                <td className={`${CELL} ${NAME} border-slate-100 bg-accent-50`}>{T.totalRps}</td>
                {across(
                  "total",
                  (i) => {
                    const { total } = points[i];
                    return (
                      <ValueCell
                        key={points[i].key}
                        row={null}
                        point={i}
                        at={JSON.stringify([points[i].key, ""])}
                        text={total.text}
                        label={T.cellLabel(T.totalRps, columns.get(i)!.label)}
                        note=""
                        bad={false}
                        invalid={marks.totals.has(i) || marks.sums.has(i)}
                        errorId={errorId}
                        edit={edit}
                      />
                    );
                  },
                  "border-slate-100 bg-accent-50",
                )}
                <td className="border-b border-slate-100 bg-accent-50" />
              </tr>
            )}
            {order.requests.map((k, pos) => line(k, pos))}
            {order.requests.length > 0 && (
              <tr className="text-slate-600">
                <td className={`${CELL} ${NAME} border-transparent bg-white`}>{T.sum}</td>
                {across(
                  "sum",
                  (i) => (
                    <td
                      key={points[i].key}
                      className={`${CELL} ${POINT} border-transparent bg-white`}
                    >
                      {sumText(i)}
                    </td>
                  ),
                  "border-transparent bg-white",
                )}
                <td className={`${CELL} ${TOTAL} border-transparent bg-white`}>{expectedSum()}</td>
              </tr>
            )}
            {order.others.length > 0 && (
              <tr className="text-xs text-slate-600">
                <td className={`${CELL} ${NAME} border-slate-100 bg-slate-50`}>
                  {T.uncountedFlows}
                </td>
                <td
                  colSpan={points.length + 1}
                  className={`${CELL} border-slate-100 bg-slate-50 text-left`}
                >
                  {T.uncountedFlowsNote}
                </td>
              </tr>
            )}
            {order.others.map((k, i) => line(k, order.requests.length + i))}
          </tbody>
        </table>
      </div>
      <div className="mt-2.5 flex flex-wrap items-center gap-x-3 gap-y-1">
        <button
          ref={addButton}
          type="button"
          onClick={add}
          disabled={full}
          aria-describedby={full ? fullId : undefined}
          className="rounded-md border border-dashed border-slate-400 bg-white px-3 py-[5px] text-sm hover:bg-slate-50 disabled:cursor-not-allowed disabled:opacity-45"
        >
          {T.addPoint}
        </button>
        {full && (
          <span id={fullId} className="text-xs text-slate-500">
            {T.pointsFull}
          </span>
        )}
      </div>
    </>
  );
}

/** 세 글자를 넘는 분은 38px에 들어가지 않는다. */
const wide = (text: string) => (text.length > 2 ? { width: 14 + 9 * text.length } : undefined);
