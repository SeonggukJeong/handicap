import test from "node:test";
import assert from "node:assert/strict";
import { scenarioSteps, pairRows, stripNo } from "../src/steps.mjs";

test("scenarioSteps reads main and setup steps in order, nested included", () => {
  const y = `version: 1
setup:
  steps:
    - { id: S1, name: login, type: http, request: { method: GET, url: u } }
steps:
  - { id: A, name: a, type: http, request: { method: GET, url: u } }
  - type: loop
    id: L
    name: rep
    repeat: 2
    do:
      - { id: B, name: "", type: http, request: { method: GET, url: u } }
`;
  assert.deepEqual(scenarioSteps(y), {
    main: [{ id: "A", name: "a" }, { id: "B", name: "B" }],
    setup: [{ id: "S1", name: "login" }],
  });
});
test("scenarioSteps reaches if branches (then, elif, else) and parallel branches, skipping container nodes", () => {
  const h = (id) => `{ id: ${id}, name: ${id}, type: http, request: { method: GET, url: u } }`;
  const y = `version: 1
steps:
  - type: if
    id: I
    name: pick
    cond: { left: "{{k}}", op: eq, right: a }
    then:
      - ${h("T")}
    elif:
      - cond: { left: "{{k}}", op: eq, right: b }
        then:
          - ${h("E")}
    else:
      - ${h("F")}
  - type: parallel
    id: P
    name: fan
    branches:
      - name: x
        steps:
          - ${h("P1")}
      - name: y
        steps:
          - ${h("P2")}
          - ${h("P3")}
`;
  assert.deepEqual(
    scenarioSteps(y).main.map((s) => s.id),
    ["T", "E", "F", "P1", "P2", "P3"],
  );
});
test("scenarioSteps on unreadable yaml returns empty lists", () => {
  assert.deepEqual(scenarioSteps(":\n  - ]["), { main: [], setup: [] });
});
test("stripNo removes circled digits, plain numbers and the speed-table mark", () => {
  assert.equal(stripNo("① x"), "x");
  assert.equal(stripNo("⑳ x y"), "x y");
  assert.equal(stripNo("21. x"), "x");
  assert.equal(stripNo("1 login"), "login");
  assert.equal(stripNo("✕ ② x"), "x");
  assert.equal(stripNo("✕ 3 x"), "x");
  assert.equal(stripNo("x"), "x");
});
test("pairRows pairs by name, duplicates by order, report-only ids by id", () => {
  const refs = [{ id: "A", name: "x" }, { id: "B", name: "x" }];
  const rows = [{ name: "① x" }, { name: "② x" }, { name: "③ Z" }, { name: "④ ghost" }];
  assert.deepEqual(pairRows(rows, refs, ["A", "B", "Z"]), {
    pairs: [{ row: 0, id: "A" }, { row: 1, id: "B" }, { row: 2, id: "Z" }],
    unpaired: [3],
  });
});
test("pairRows does not reuse a step for a third row of the same name", () => {
  const refs = [{ id: "A", name: "x" }, { id: "B", name: "x" }];
  const rows = [{ name: "① x" }, { name: "② x" }, { name: "③ x" }];
  assert.deepEqual(pairRows(rows, refs, ["A", "B"]), {
    pairs: [{ row: 0, id: "A" }, { row: 1, id: "B" }],
    unpaired: [2],
  });
});

test("scenarioSteps reads steps inside flows in order", () => {
  const h = (id) => `{ id: ${id}, name: ${id}, type: http, request: { method: GET, url: u } }`;
  const y = `version: 1
steps:
  - ${h("A")}
  - id: M
    name: m
    type: mix
    flows:
      - name: x
        steps:
          - ${h("B")}
      - name: y
        steps:
          - ${h("C")}
`;
  assert.deepEqual(
    scenarioSteps(y).main.map((s) => s.id),
    ["A", "B", "C"],
  );
});
