// 그릴 요청 고르기와 요청의 색 — 화면과 인쇄가 함께 쓴다.
import type { MixReportModel, MixRowView } from "../../../report/mixReport";
import { MIX_COLORS, MIX_OTHER_COLOR, shownRows } from "../../run/mix/mixPlan";

/** 목표가 큰 요청 `count`개를 줄 순서대로. */
export function largest(requests: MixRowView[], count: number): MixRowView[] {
  return [...requests]
    .sort((a, b) => b.target - a.target || a.index - b.index)
    .slice(0, count)
    .sort((a, b) => a.index - b.index);
}

/** 줄 번호 → 색. 색이 붙는 요청은 실행 창과 같은 규칙으로 고른다. */
export function rowColors(model: MixReportModel): (row: number) => string {
  const colored = shownRows(
    model.requests.map((r) => r.index),
    model.rows.map((r) => r.target),
  );
  return (row) => {
    const at = colored.indexOf(row);
    return at < 0 ? MIX_OTHER_COLOR : MIX_COLORS[at];
  };
}
