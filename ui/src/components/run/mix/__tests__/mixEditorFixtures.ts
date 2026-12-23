import type { MixPreviewState } from "../../../../api/hooks";
import type { MixPreview, RequestMix } from "../../../../api/schemas";
import { mixErrors, mixFromDraft, type MixDraft } from "../mixDraft";
import type { MixTable } from "../mixTable";
import type { MixForm } from "../useMixForm";
import { flowOf, stepInfo, tableOf } from "./mixDraftFixtures";

export type Plan = NonNullable<MixPreview["plan"]>;

/** 목업의 「경마」 줄 — 배당률 조회는 스텝 둘을 합친 줄이다. */
export const RACE_TABLE: MixTable = tableOf(
  [
    stepInfo("01A", "{{base}}/races", [1, 0, 0, 0], "경주 목록"),
    stepInfo("01B", "{{base}}/odds", [0, 1, 0, 0], "배당률 조회"),
    stepInfo("01E", "{{base}}/odds?from=bet", [0, 0, 1, 0], "구매 전 배당률"),
    stepInfo("01C", "{{base}}/bets", [0, 0, 1, 0], "구매하기", "POST"),
    stepInfo("01D", "{{base}}/bets/mine", [0, 0, 0, 1], "구매 내역 조회"),
  ],
  [flowOf("목록 보기"), flowOf("배당률 보기"), flowOf("구매"), flowOf("구매 내역 보기")],
);

export const RACE_ROWS: RequestMix["rows"] = [
  { steps: [{ id: "01A", url: "GET {{base}}/races" }] },
  {
    steps: [
      { id: "01B", url: "GET {{base}}/odds" },
      { id: "01E", url: "GET {{base}}/odds?from=bet" },
    ],
  },
  { steps: [{ id: "01C", url: "POST {{base}}/bets" }] },
  { steps: [{ id: "01D", url: "GET {{base}}/bets/mine" }] },
];

export const POINTS: [string, number][] = [
  ["발매 시작", 0],
  ["마감 5분 전", 300],
  ["마감 1분 전", 540],
  ["마감", 600],
  ["마감 1분 뒤", 660],
];

export const mixOf = (values: number[][], extra: Partial<RequestMix> = {}): RequestMix => ({
  entry: "rate",
  rows: RACE_ROWS,
  points: values.map((v, i) => ({ name: POINTS[i][0], at_seconds: POINTS[i][1], values: v })),
  repeat: 2,
  ...extra,
});

/** 목업 탭 2 「마감에 급증」. */
export const SURGE = [
  [40, 60, 5, 5],
  [40, 110, 20, 10],
  [40, 300, 150, 40],
  [40, 450, 300, 80],
  [40, 30, 0, 60],
];
/** 목업 탭 3 「만들 수 없는 숫자」. */
export const SHORT = [
  [40, 40, 5, 5],
  [40, 60, 20, 10],
  [40, 100, 150, 40],
  [40, 120, 300, 80],
  [40, 30, 0, 60],
];

export const planOf = (points: Plan["points"], expected: number[]): Plan => ({
  points,
  peak_starts: 0,
  total_seconds: 1320,
  expected_requests: expected,
});

export const exact = (values: number[][]): Plan["points"] =>
  values.map((v, i) => ({
    name: "",
    at_seconds: POINTS[i][1],
    targets: v,
    actual: v,
    starts: [],
  }));

export const SURGE_PLAN = planOf(exact(SURGE), [52_800, 223_200.4, 93_300, 32_100]);

const needsOdds = { kind: "pair" as const, row: 2, needs: 1, per: [1, 1] as [number, number] };
export const SHORT_PLAN = planOf(
  exact(SHORT).map((p, i) => {
    if (i === 2)
      return {
        ...p,
        actual: [40, 125, 125, 40],
        problem: {
          reasons: [{ ...needsOdds, short: 50 }],
          fixed: { values: [40, 150, 150, 40] },
        },
      };
    if (i === 3)
      return {
        ...p,
        actual: [40, 210, 210, 80],
        problem: {
          reasons: [{ ...needsOdds, short: 180 }],
          fixed: { values: [40, 300, 300, 80] },
        },
      };
    return p;
  }),
  [52_800, 108_900, 75_000, 32_100],
);

export const answer = (
  plan: Plan | null,
  extra: Partial<MixPreviewState> = {},
): MixPreviewState => ({
  plan,
  fresh: plan !== null,
  pending: false,
  failure: null,
  retry: () => {},
  ...extra,
});

export function formOf(
  draft: MixDraft,
  table: MixTable,
  edit: MixForm["edit"] = () => {},
  extra: Partial<MixForm> = {},
): MixForm {
  const errors = mixErrors(draft, table);
  return {
    state: "ready",
    draft,
    table,
    notices: [],
    errors,
    touched: false,
    saved: null,
    config: errors.length > 0 ? null : mixFromDraft(draft),
    edit,
    reset: () => {},
    ...extra,
  };
}
