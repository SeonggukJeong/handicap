// 큰 표에서 보이는 줄과 열의 칸만 그리기 위한 계산. 그리지 않는 줄의 높이는 표가 줄 이름 칸에 정해 둔다.
import { useCallback, useLayoutEffect, useState, type RefObject } from "react";

/** 칸이 이보다 적으면 모두 그린다. */
const DRAW_ALL_CELLS = 400;
/** 시점 열의 폭(px). 표의 `w-[140px]`와 같은 값. */
export const POINT_WIDTH = 140;
/** 줄 이름 열의 폭(px): 자리가 있을 때 · 다음 시점 열을 보이려고 줄이는 끝 · 가장 좁을 때. */
const NAME_WIDTH = 222;
const NAME_WITH_PEEK = 96;
const NAME_LEAST = 72;
/** 옆에 시점이 더 있음을 알리려고 다음 열에서 보이는 폭(px). */
const PEEK = 20;
/** 표 상자의 왼쪽 안쪽 여백(px). 좁으면 없앤다 — 이름 칸에도 같은 여백이 있다. */
export const BOX_INSET = 14;
const SPARE_ROWS = 3;
const SPARE_COLS = 2;

type Range = { from: number; to: number }; // to는 포함하지 않는다
export type GridWindow = { rows: Range; cols: Range } | null; // null = 모두 그린다

const FIRST_DRAW: GridWindow = { rows: { from: 0, to: 15 }, cols: { from: 0, to: 10 } };

const same = (a: Range, b: Range) => a.from === b.from && a.to === b.to;

export type NameColumn = { width: number; narrow: boolean };

/** 폭이 `box`인 표 상자에서 줄 이름 열의 폭. 첫 시점 열이 다 보이는 것이 먼저, 다음 열이 조금
 *  보이는 것이 그다음이다. 아직 재지 못했으면(0) 자리가 있을 때와 같다. */
export function nameColumn(box: number): NameColumn {
  if (box === 0 || box >= BOX_INSET + NAME_WIDTH + POINT_WIDTH + PEEK)
    return { width: NAME_WIDTH, narrow: false };
  const room = box - POINT_WIDTH;
  const width = Math.max(room - PEEK, Math.min(NAME_WITH_PEEK, room), NAME_LEAST);
  return { width: Math.min(NAME_WIDTH, width), narrow: true };
}

/** `box`의 폭이 바뀔 때마다 다시 잰 줄 이름 열. */
export function useNameColumn(box: RefObject<HTMLElement>): NameColumn {
  const [column, setColumn] = useState(() => nameColumn(0));
  useLayoutEffect(() => {
    const el = box.current;
    if (!el) return;
    const read = () => {
      const next = nameColumn(el.clientWidth);
      setColumn((old) => (old.width === next.width && old.narrow === next.narrow ? old : next));
    };
    read();
    const observer = new ResizeObserver(read);
    observer.observe(el);
    return () => observer.disconnect();
  }, [box]);
  return column;
}

/** `box` = 스크롤 상자. 줄은 `tr[data-pos]`를 화면 차례로 읽는다. 열은 모두 `colWidth`px. */
export function useGridWindow(
  box: RefObject<HTMLElement>,
  rowCount: number,
  colCount: number,
  colWidth = POINT_WIDTH,
): { window: GridWindow; onScroll: () => void } {
  const large = rowCount * colCount > DRAW_ALL_CELLS;
  const [seen, setSeen] = useState(FIRST_DRAW);

  const read = useCallback(() => {
    const el = box.current;
    const head = el?.querySelector("thead");
    if (!large || !el || !head || el.clientHeight === 0) return;
    const nameWidth = head.querySelector("th")?.offsetWidth ?? 0;
    const cols = {
      from: Math.floor(el.scrollLeft / colWidth) - SPARE_COLS,
      to: Math.ceil((el.scrollLeft + el.clientWidth - nameWidth) / colWidth) + SPARE_COLS,
    };
    const top = el.scrollTop + head.offsetHeight;
    const bottom = el.scrollTop + el.clientHeight;
    const trs = [...el.querySelectorAll<HTMLElement>("tr[data-pos]")];
    const first = trs.findIndex((tr) => tr.offsetTop + tr.offsetHeight > top);
    const after = trs.findIndex((tr) => tr.offsetTop >= bottom);
    const rows = {
      from: (first < 0 ? trs.length : first) - SPARE_ROWS,
      to: (after < 0 ? trs.length : after) + SPARE_ROWS,
    };
    setSeen((old) =>
      old !== null && same(old.rows, rows) && same(old.cols, cols) ? old : { rows, cols },
    );
  }, [box, large, colWidth]);

  useLayoutEffect(() => {
    read();
    const el = box.current;
    if (!large || !el) return;
    const observer = new ResizeObserver(read);
    observer.observe(el);
    if (el.firstElementChild) observer.observe(el.firstElementChild);
    return () => observer.disconnect();
  }, [read, box, large, rowCount, colCount]);

  return { window: large ? seen : null, onScroll: read };
}

/** `count`개 가운데 그릴 번호. `keep`은 보이지 않아도 남긴다. null이면 모두. */
export function drawn(range: Range | null, count: number, keep: number[]): number[] {
  const all = Array.from({ length: count }, (_, i) => i);
  if (range === null) return all;
  return all.filter((i) => (i >= range.from && i < range.to) || keep.includes(i));
}

/** 그리지 않는 자리를 잇달은 묶음으로: 번호 하나 또는 빈 묶음 하나. */
export function withGaps(
  shown: number[],
  count: number,
): ({ at: number } | { gap: number; from: number })[] {
  const out: ({ at: number } | { gap: number; from: number })[] = [];
  let next = 0;
  for (const at of shown) {
    if (at > next) out.push({ gap: at - next, from: next });
    out.push({ at });
    next = at + 1;
  }
  if (next < count) out.push({ gap: count - next, from: next });
  return out;
}
