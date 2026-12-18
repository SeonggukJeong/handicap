import { describe, expect, it } from "vitest";
import { parseScenarioDoc } from "../../../scenario/yamlDoc";
import type { DataBinding } from "../../../api/schemas";
import { setupShareView, type SetupShareInput } from "../setupShareView";

function scenarioOf(yaml: string) {
  const r = parseScenarioDoc(yaml);
  if (!("model" in r)) throw new Error(`parse failed: ${r.error}`);
  return r.model;
}

const LOGIN = `version: 1
name: t
setup:
  steps:
    - { id: "01HX0000000000000000000001", name: login, type: http, request: { method: POST, url: "http://h/login", body: { form: { u: "{{username}}", p: "{{password}}", c: "{{clientId}}" } } }, assert: [] }
steps: []
`;
const NO_VARS = `version: 1
name: t
setup:
  steps:
    - { id: "01HX0000000000000000000001", name: login, type: http, request: { method: GET, url: "http://h/ping" }, assert: [] }
steps: []
`;
const GEN_VAR = `version: 1
name: t
variables:
  username: { gen: uuid }
setup:
  steps:
    - { id: "01HX0000000000000000000001", name: login, type: http, request: { method: GET, url: "http://h/{{username}}" }, assert: [] }
steps: []
`;
const VU_URL = `version: 1
name: t
setup:
  steps:
    - { id: "01HX0000000000000000000001", name: login, type: http, request: { method: GET, url: "http://h/\${vu_id}/{{username}}" }, assert: [] }
steps: []
`;

const acct: DataBinding = {
  dataset_id: "d1",
  policy: "per_vu",
  mappings: [
    { kind: "column", var: "username", column: "u" },
    { kind: "column", var: "password", column: "p" },
  ],
};

function input(over: Partial<SetupShareInput> = {}): SetupShareInput {
  return {
    scenario: scenarioOf(LOGIN),
    loadModel: "open",
    rateMode: "fixed",
    vus: null,
    vuPeak: null,
    maxInFlight: 200,
    bindings: [],
    datasets: [{ id: "d1", name: "accounts.csv", row_count: 5 }],
    simpleMode: false,
    poolMode: false,
    selected: null,
    ...over,
  };
}

describe("setupShareView", () => {
  it("unit_and_max_follow_load_model", () => {
    const o = setupShareView(input());
    expect([o.unit, o.perUnit]).toEqual(["slot", { count: 200, max: true }]);
    const c = setupShareView(input({ loadModel: "closed", vus: 50, maxInFlight: null }));
    expect([c.unit, c.perUnit]).toEqual(["vu", { count: 50, max: false }]);
    const v = setupShareView(
      input({ loadModel: "closed", rateMode: "curve", vuPeak: 30, vus: 5, maxInFlight: null }),
    );
    expect([v.unit, v.perUnit]).toEqual(["vu", { count: 30, max: true }]);
  });

  it("per_row_states", () => {
    const none = scenarioOf(NO_VARS);
    expect(setupShareView(input({ scenario: none })).perRow).toEqual({ kind: "hidden" });
    const blocked = setupShareView(input({ scenario: none, selected: "per_row" }));
    expect(blocked.perRow).toEqual({ kind: "no_vars" });
    expect(blocked.blocked).toBe(true);
    expect(setupShareView(input()).perRow).toEqual({
      kind: "unconnected",
      vars: ["username", "password", "clientId"],
    });
    expect(setupShareView(input({ simpleMode: true })).perRow).toEqual({ kind: "simple" });
    expect(setupShareView(input({ simpleMode: true, bindings: [acct] })).perRow.kind).toBe("ready");
  });

  it("ready_counts", () => {
    const a = setupShareView(input({ bindings: [acct] }));
    expect(a.perRow).toEqual({
      kind: "ready",
      varying: ["username", "password"],
      fixed: ["clientId"],
      count: 5,
      rows: 5,
      truncated: false,
    });
    const big = setupShareView(
      input({
        bindings: [acct],
        maxInFlight: 10000,
        datasets: [{ id: "d1", name: "accounts.csv", row_count: 250000 }],
      }),
    );
    expect(big.perRow).toMatchObject({ count: 10000, rows: 250000, truncated: true });
    const two = setupShareView(
      input({
        loadModel: "closed",
        vus: 50,
        maxInFlight: null,
        bindings: [
          acct,
          { dataset_id: "d2", policy: "per_vu", mappings: [{ kind: "column", var: "clientId", column: "c" }] },
        ],
        datasets: [
          { id: "d1", name: "a.csv", row_count: 3 },
          { id: "d2", name: "b.csv", row_count: 7 },
        ],
      }),
    );
    expect(two.perRow).toMatchObject({ count: 7, rows: 7, truncated: false });
  });

  it("row_counts_unknown_leaves_count_blank", () => {
    const v = setupShareView(input({ bindings: [acct], datasets: null, selected: "per_row" }));
    expect(v.perRow).toMatchObject({ kind: "ready", count: null, rows: null, truncated: false });
    expect(v.blocked).toBe(false);
    // 하나라도 목록에 없으면 아는 것만의 최댓값을 쓰지 않는다
    const partial = setupShareView(
      input({
        bindings: [
          acct,
          { dataset_id: "d2", policy: "per_vu", mappings: [{ kind: "column", var: "clientId", column: "c" }] },
        ],
      }),
    );
    expect(partial.perRow).toMatchObject({ kind: "ready", rows: null, count: null });
  });

  it("literal_mapping_is_not_varying", () => {
    const lit: DataBinding = {
      dataset_id: "d1",
      policy: "per_vu",
      mappings: [{ kind: "literal", var: "username", value: "x" }],
    };
    expect(setupShareView(input({ bindings: [lit] })).perRow.kind).toBe("unconnected");
  });

  it("binding_notes", () => {
    const b: DataBinding = {
      dataset_id: "d1",
      policy: "per_vu",
      mappings: [
        { kind: "column", var: "username", column: "u" },
        { kind: "column", var: "account_no", column: "n" },
      ],
    };
    expect(setupShareView(input({ bindings: [b], selected: "once" })).bindingNotes).toEqual([
      { datasetName: "accounts.csv", extraColumns: true },
    ]);
    expect(setupShareView(input({ bindings: [b] })).bindingNotes).toEqual([]);
  });

  it("same_values_hint", () => {
    expect(setupShareView(input()).sameValuesHint).toBe(true);
    expect(setupShareView(input({ scenario: scenarioOf(GEN_VAR) })).sameValuesHint).toBe(false);
    expect(setupShareView(input({ scenario: scenarioOf(VU_URL) })).sameValuesHint).toBe(false);
    expect(setupShareView(input({ maxInFlight: 1 })).sameValuesHint).toBe(false);
    expect(setupShareView(input({ selected: "once" })).sameValuesHint).toBe(false);
  });

  it("pool_note", () => {
    expect(setupShareView(input({ poolMode: true, selected: "once" })).poolNote).toBe(true);
    expect(setupShareView(input({ poolMode: true })).poolNote).toBe(false);
  });

  it("selected_count", () => {
    expect(setupShareView(input({ bindings: [acct], selected: "per_row" })).selectedCount).toEqual({
      count: 5,
      max: false,
    });
    expect(setupShareView(input({ selected: "once" })).selectedCount).toEqual({ count: 1, max: false });
    expect(setupShareView(input()).selectedCount).toEqual({ count: 200, max: true });
  });
});
