import { describe, expect, it } from "vitest";
import { parseScenarioDoc } from "../../../scenario/yamlDoc";
import type { DataBinding } from "../../../api/schemas";
import { autoSetupShare, type SetupShareInput } from "../setupShareView";

const MAIN = `steps:
  - { id: "01HX0000000000000000000002", name: main, type: http, request: { method: GET, url: "http://h/{{acct}}" }, assert: [] }
`;

function scenarioOf(loginUrl: string | null, opts: { main?: string; variables?: string } = {}) {
  const setup =
    loginUrl === null
      ? ""
      : `setup:
  steps:
    - { id: "01HX0000000000000000000001", name: login, type: http, request: { method: GET, url: "${loginUrl}" }, assert: [] }
`;
  const r = parseScenarioDoc(
    `version: 1\nname: t\n${opts.variables ?? ""}${setup}${opts.main ?? MAIN}`,
  );
  if (!("model" in r)) throw new Error(`parse failed: ${r.error}`);
  return r.model;
}

const USER_URL = "http://h/login/{{user}}";

function binding(over: Partial<DataBinding> = {}): DataBinding {
  return {
    dataset_id: "d1",
    policy: "per_vu",
    mappings: [{ kind: "column", var: "user", column: "u" }],
    ...over,
  };
}

const withMainColumn: DataBinding["mappings"] = [
  { kind: "column", var: "user", column: "u" },
  { kind: "column", var: "acct", column: "a" },
];

function input(
  over: Partial<Omit<SetupShareInput, "selected">> = {},
): Omit<SetupShareInput, "selected"> {
  return {
    scenario: scenarioOf(USER_URL),
    loadModel: "open",
    rateMode: "fixed",
    vus: null,
    vuPeak: null,
    maxInFlight: 50,
    bindings: [],
    datasets: [{ id: "d1", name: "accounts.csv", row_count: 5 }],
    simpleMode: false,
    poolMode: false,
    ...over,
  };
}

describe("autoSetupShare", () => {
  it("same_values_picks_once", () => {
    expect(autoSetupShare(input())).toEqual({ share: "once" });
    expect(autoSetupShare(input({ loadModel: "closed", vus: 2, maxInFlight: null }))).toEqual({
      share: "once",
    });
  });

  it("fewer_rows_than_units_picks_per_row", () => {
    expect(autoSetupShare(input({ bindings: [binding()] }))).toEqual({
      share: "per_row",
      rows: 5,
      units: 50,
    });
  });

  it("enough_rows_keeps_per_unit", () => {
    const rows = (n: number) => [{ id: "d1", name: "accounts.csv", row_count: n }];
    expect(autoSetupShare(input({ bindings: [binding()], datasets: rows(49) }))).not.toBeNull();
    expect(autoSetupShare(input({ bindings: [binding()], datasets: rows(50) }))).toBeNull();
    expect(autoSetupShare(input({ bindings: [binding()], datasets: rows(51) }))).toBeNull();
  });

  it("unknown_counts_keep_per_unit", () => {
    expect(autoSetupShare(input({ bindings: [binding()], datasets: null }))).toBeNull();
    expect(autoSetupShare(input({ bindings: [binding()], datasets: [] }))).toBeNull();
    expect(autoSetupShare(input({ maxInFlight: null }))).toBeNull();
  });

  it("values_that_differ_per_unit_keep_per_unit", () => {
    expect(autoSetupShare(input({ scenario: scenarioOf("http://h/${vu_id}") }))).toBeNull();
    expect(
      autoSetupShare(
        input({
          scenario: scenarioOf(USER_URL, { variables: "variables:\n  user: { gen: uuid }\n" }),
        }),
      ),
    ).toBeNull();
  });

  it("no_setup_or_no_main_steps_keeps_per_unit", () => {
    expect(autoSetupShare(input({ scenario: scenarioOf(null) }))).toBeNull();
    // 본 스텝이 없으면 준비 요청 자체가 부하다.
    expect(
      autoSetupShare(input({ scenario: scenarioOf(USER_URL, { main: "steps: []\n" }) })),
    ).toBeNull();
  });

  // 「데이터 한 행에 한 번씩」은 데이터셋 칸에서 고른 방식을 무시하고 행을 고정한다.
  it("per_row_is_not_picked_when_it_would_change_main_step_data", () => {
    const pick = (b: Partial<DataBinding>) => autoSetupShare(input({ bindings: [binding(b)] }));
    expect(pick({ policy: "iter_sequential", mappings: withMainColumn })).toBeNull();
    expect(pick({ policy: "iter_random", mappings: withMainColumn })).toBeNull();
    expect(pick({ policy: "unique" })).toBeNull();
    expect(pick({ policy: "iter_sequential" })?.share).toBe("per_row");
    expect(pick({ policy: "per_vu", mappings: withMainColumn })?.share).toBe("per_row");
    // 준비가 쓰는 그 값을 본 스텝도 쓰는 경우
    const shared = scenarioOf(USER_URL, { main: MAIN.replace("{{acct}}", "{{user}}") });
    expect(
      autoSetupShare(
        input({ scenario: shared, bindings: [binding({ policy: "iter_sequential" })] }),
      ),
    ).toBeNull();
  });
});
