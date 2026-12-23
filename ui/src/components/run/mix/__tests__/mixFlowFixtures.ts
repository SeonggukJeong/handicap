import type { Scenario, Step } from "../../../../scenario/model";
import { exact, planOf, SURGE, type Plan } from "./mixEditorFixtures";

export const httpStep = (id: string, name: string, url: string, over: object = {}): Step =>
  ({
    type: "http",
    id,
    name,
    request: { method: "GET", url, headers: {} },
    assert: [],
    extract: [],
    ...over,
  }) as unknown as Step;

export const scenarioOf = (steps: Step[], over: object = {}): Scenario =>
  ({ version: 1, name: "경마", variables: {}, steps, ...over }) as unknown as Scenario;

export const mixStep = (flows: [string, Step[]][]): Step =>
  ({
    type: "mix",
    id: "01M",
    name: "흐름 나누기",
    flows: flows.map(([name, steps]) => ({ name, steps })),
  }) as unknown as Step;

/** `RACE_TABLE`이 나오는 시나리오. */
export const RACE_SCENARIO = scenarioOf([
  mixStep([
    ["목록 보기", [httpStep("01A", "경주 목록", "{{base}}/races")]],
    ["배당률 보기", [httpStep("01B", "배당률 조회", "{{base}}/odds")]],
    [
      "구매",
      [
        httpStep("01E", "구매 전 배당률", "{{base}}/odds?from=bet"),
        httpStep("01C", "구매하기", "{{base}}/bets"),
      ],
    ],
    ["구매 내역 보기", [httpStep("01D", "구매 내역 조회", "{{base}}/bets/mine")]],
  ]),
]);

/** 목업 탭 2의 답 — 흐름마다의 시작 횟수까지. */
export const SURGE_STARTS_PLAN: Plan = planOf(
  exact(SURGE).map((p, i) => {
    const [list, odds, bets, mine] = SURGE[i];
    return { ...p, starts: [list, odds - bets, bets, mine] };
  }),
  [52_800, 223_200.4, 93_300, 32_100],
);
