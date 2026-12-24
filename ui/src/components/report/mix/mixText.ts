// 「요청별 목표와 실제」 절이 함께 쓰는 숫자 글자.
import { ko } from "../../../i18n/ko";
import { difference, sumCells, type MixReportModel } from "../../../report/mixReport";
import { countText } from "../../run/mix/mixView";
import { POINT_WIDTH } from "../../run/mix/useGridWindow";
import { latencyShown, latencyUnitText } from "../format";

const T = ko.mixReport;

/** 늘면 `+`, 줄면 U+2212 `−`. `v`는 정수. */
export const signedText = (v: number): string =>
  v === 0 ? "0" : `${v > 0 ? "+" : "−"}${countText(Math.abs(v))}`;

/** 화면의 응답 시간 글자. 값이 없으면 「–」. */
export const latencyText = (us: number | null): string =>
  us === null ? "–" : latencyUnitText(latencyShown(Math.floor(us / 1000), us));

/** 칸 양옆의 안쪽 여백(px). */
export const CELL_PADDING = 20;

/** 굵은 글자 한 줄의 폭(px)을 넉넉하게: 한글·%, 숫자·부호, 나머지(쉼표·빈칸·괄호·가운뎃점). */
function roomFor(text: string, fontPx: number): number {
  let em = 0;
  for (const c of text) em += /[가-힣%]/.test(c) ? 1.05 : /[0-9+−]/.test(c) ? 0.68 : 0.42;
  return em * fontPx;
}

/** 어느 칸의 어느 줄도 꺾이지 않는 열 폭(px). 표에서 가장 큰 수들로 정한다. */
export function columnWidth({ rows, requests, segments }: MixReportModel): number {
  let target = 0;
  let sent = 0;
  let diff = 0;
  let errors = 0;
  const see = (c: { target: number; sent: number | null; errors: number | null }) => {
    target = Math.max(target, c.target);
    sent = Math.max(sent, c.sent ?? 0);
    errors = Math.max(errors, c.errors ?? 0);
    if (c.sent !== null) {
      diff = Math.max(diff, Math.abs(difference({ target: c.target, sent: c.sent })));
    }
  };
  rows.forEach(see);
  see(sumCells(requests));
  for (const g of segments) {
    g.cells.forEach(see);
    see(sumCells(requests.map((r) => g.cells[r.index])));
  }
  const targetLine =
    T.cellTarget(countText(target)) + (diff > 0 ? ` ${T.cellDifference(signedText(-diff))}` : "");
  const errorLine = T.cellErrors(countText(errors), errors > 0 ? T.shareNearlyAll : null);
  const widest = Math.max(
    roomFor(T.times(countText(sent)), 14),
    roomFor(targetLine, 12),
    roomFor(errorLine, 12),
  );
  return Math.max(POINT_WIDTH, Math.ceil(widest) + CELL_PADDING);
}
