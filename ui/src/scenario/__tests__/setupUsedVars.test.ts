import { describe, expect, it } from "vitest";
import { readFileSync } from "node:fs";
import nodePath from "node:path";
import { parseScenarioDoc } from "../yamlDoc";
import { setupUsedVars } from "../setupUsedVars";

interface Case {
  name: string;
  scenario_yaml: string;
  candidates: string[];
  used: string[];
}

function scenarioOf(yaml: string) {
  const r = parseScenarioDoc(yaml);
  if (!("model" in r)) throw new Error(`parse failed: ${r.error}`);
  return r.model;
}

describe("setupUsedVars", () => {
  it("matches_shared_table", () => {
    const cases: Case[] = JSON.parse(
      readFileSync(
        nodePath.resolve(__dirname, "../../../../testdata/setup_used_vars.json"),
        "utf8",
      ),
    );
    expect(cases).toHaveLength(12);
    for (const c of cases) {
      const r = parseScenarioDoc(c.scenario_yaml);
      expect("model" in r, `parse ${c.name}`).toBe(true);
      const model = scenarioOf(c.scenario_yaml);
      const used = new Set(setupUsedVars(model));
      const got = c.candidates.filter((n) => used.has(n));
      expect(got, `case ${c.name}`).toEqual(c.used);
    }
  });

  it("order_and_dedup", () => {
    const yaml = `version: 1
name: t
setup:
  steps:
    - { id: "01HX0000000000000000000001", name: s1, type: http, request: { method: GET, url: "http://h/{{b}}/{{a}}" }, assert: [] }
    - { id: "01HX0000000000000000000002", name: s2, type: http, request: { method: GET, url: "http://h/{{b}}" }, assert: [] }
steps: []
`;
    expect(setupUsedVars(scenarioOf(yaml))).toEqual(["b", "a"]);
  });

  it("empty_token_is_not_a_name", () => {
    const yaml = `version: 1
name: t
setup:
  steps:
    - { id: "01HX0000000000000000000001", name: s1, type: http, request: { method: GET, url: "http://h/{{ }}/{{a}}" }, assert: [] }
steps: []
`;
    expect(setupUsedVars(scenarioOf(yaml))).toEqual(["a"]);
  });

  it("empty_cast_token_is_not_a_name", () => {
    const yaml = `version: 1
name: t
setup:
  steps:
    - { id: "01HX0000000000000000000001", name: s1, type: http, request: { method: POST, url: "http://h/x", headers: {}, body: { kind: json, value: { n: "{{ :num }}", m: "{{a:num}}" } } }, assert: [] }
steps: []
`;
    expect(setupUsedVars(scenarioOf(yaml))).toEqual(["a"]);
  });
});
