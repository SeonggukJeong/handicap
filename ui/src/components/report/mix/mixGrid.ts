// 이 절의 흰 상자와 표가 함께 쓰는 모양.

export const BOX =
  "mb-3 rounded-lg border border-slate-200 bg-white p-3.5 text-sm leading-[1.45] [overflow-wrap:anywhere] [word-break:keep-all]";
export const BOX_HEAD = "mb-2.5 flex flex-wrap items-center justify-between gap-x-3.5 gap-y-2";
export const BUTTON =
  "rounded-md border border-slate-400 bg-white px-3 py-1 text-sm hover:bg-slate-50";
export const HINT = "mt-2 text-xs leading-[1.45] text-slate-500";

/** 첫 열의 폭을 상자의 폭으로 정하려고 스크롤 상자를 한 번 감싼다. */
export const FRAME = "[container-type:inline-size]";
const NAME_WIDTH = "[--name:230px] [@container_(max-width:760px)]:[--name:150px]";
/** 상자의 안쪽 여백까지 쓰는 스크롤 상자. */
export const SCROLL = `-mx-3.5 max-h-[640px] scroll-pt-[84px] overflow-auto px-3.5 ${NAME_WIDTH}`;
/** 스크롤하지 않는 작은 표. */
export const PLAIN = NAME_WIDTH;

export const TABLE = "border-separate border-spacing-0";
export const CELL = "border-b px-2.5 py-2 text-right align-top tabular-nums";
/** 바탕색은 넣지 않는다 — 열마다 다르고, 붙박이 칸이라 반드시 있어야 한다. */
export const HEAD = `${CELL} border-slate-300 !align-bottom font-semibold`;
/** 옆으로 밀어도 남는 첫 열. 상자의 안쪽 여백까지 덮는다. */
export const NAME =
  "sticky -left-3.5 z-[1] w-[var(--name)] min-w-[var(--name)] max-w-[var(--name)] !pl-3.5 !text-left shadow-[1px_0_#e2e8f0]";
