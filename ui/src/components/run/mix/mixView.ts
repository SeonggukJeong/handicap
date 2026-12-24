// 요청별 목표 화면이 함께 쓰는 숫자 글자와 줄 색.
import type { MixPreview } from "../../../api/schemas";
import { pointRates, type MixDraft } from "./mixDraft";
import { MIX_COLORS, MIX_OTHER_COLOR, mixSeries, shownRows } from "./mixPlan";

type Plan = NonNullable<MixPreview["plan"]>;

// `toLocaleString`은 부를 때마다 이것을 새로 만든다. 한 답에서 수만 번 쓴다.
const NUMBER = new Intl.NumberFormat("ko-KR", { maximumFractionDigits: 20 });
const localized = (v: number): string => NUMBER.format(v);

/** 초당 횟수. 1% 넘게 다른 두 값이 같은 글자가 되지 않게 작을수록 자세히 적는다. */
export function rateText(v: number): string {
  if (v >= 10) return localized(Number(v.toFixed(1)));
  if (v >= 1) return localized(Number(v.toFixed(2)));
  return localized(Number(v.toPrecision(3)));
}

/** 백분율(0–100). */
export const percentText = (v: number): string =>
  `${localized(v >= 0.05 ? Number(v.toFixed(1)) : Number(v.toPrecision(2)))}%`;

export const countText = (v: number): string => localized(Math.round(v));

/** 눈금 간격: 1·2·2.5·5에 10의 거듭제곱을 곱한 수 가운데 `v` 이상인 가장 작은 것. `v`는 0보다 크다. */
export function nice(v: number): number {
  const power = 10 ** Math.floor(Math.log10(v));
  const lead = v / power;
  return ([1, 2, 2.5, 5].find((n) => lead <= n + 1e-9) ?? 10) * power;
}

/** 줄마다의 색. 예상 건수(답이 없으면 적은 값으로 센 건수)가 많은 7개까지 다른 색을 쓰고,
 *  요청 수를 셀 수 없는 줄은 null. */
export function rowColors(d: MixDraft, plan: Plan | null): (string | null)[] {
  const requests = d.rows.flatMap((r, k) => (r.kind === "steps" ? [k] : []));
  // 7개까지는 양과 무관하게 줄 차례대로다.
  const expected =
    requests.length <= MIX_COLORS.length
      ? d.rows.map(() => 0)
      : (plan?.expected_requests ?? writtenCounts(d));
  const shown = shownRows(requests, expected);
  return d.rows.map((r, k) => {
    if (r.kind !== "steps") return null;
    const at = shown.indexOf(k);
    return at < 0 ? MIX_OTHER_COLOR : MIX_COLORS[at];
  });
}

/** 적은 값대로 한 번 나갈 때 줄마다의 건수. */
function writtenCounts(d: MixDraft): number[] {
  const series = mixSeries(
    d,
    d.points.map((_, i) => pointRates(d, i)),
  );
  return d.rows.map((_, k) =>
    series
      .slice(1)
      .reduce((n, b, i) => n + ((b.t - series[i].t) * (b.v[k] + series[i].v[k])) / 2, 0),
  );
}
