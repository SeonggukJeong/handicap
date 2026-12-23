import { describe, expect, it } from "vitest";
import { readFileSync } from "node:fs";
import path from "node:path";
import { parseScenarioDoc } from "../../../../scenario/yamlDoc";
import type { HttpStep, Scenario, Step } from "../../../../scenario/model";
import { mixTable, mixTableKey } from "../mixTable";

// 엔진 crates/engine/tests/request_mix_counts_fixture.rs와 같은 파일.
type FixtureCase = {
  name: string;
  ui_parses: boolean;
  yaml: string;
  expect: {
    flows: { name: string | null; needs_flow_row: boolean }[];
    needs_start_row: boolean;
    steps: ({ id: string; counts: number[] } | { id: string; uncounted: string })[];
  };
};
const CASES = JSON.parse(
  readFileSync(
    path.resolve(
      __dirname,
      "../../../../../../crates/engine/tests/fixtures/request_mix_counts.json",
    ),
    "utf8",
  ),
) as FixtureCase[];

// `ui_parses: false` 사례가 거절돼야 하는 까닭 — 다른 파싱 오류로는 통과하지 않는다.
const REJECTIONS: Record<string, RegExp> = {
  repeat_inside_repeat: /^steps\.0\.do\.0\.type: Invalid discriminator value\. [^;]*$/,
  inside_repeat_zero_alone_and_in_while:
    /^steps\.1\.repeat: repeat must be >= 1; steps\.2\.do\.1\.type: Invalid discriminator value\. [^;]*$/,
};

describe("mixTable ↔ 엔진 공용 픽스처", () => {
  it("matches_the_engine_fixture", () => {
    expect(CASES).toHaveLength(11);
    for (const c of CASES) {
      const parsed = parseScenarioDoc(c.yaml);
      if (!c.ui_parses) {
        // 화면 모델이 넓어지면 여기가 깨진다 — 그때 ui_parses를 true로 바꿔 짝 검사로 옮긴다.
        expect("error" in parsed, c.name).toBe(true);
        expect("error" in parsed ? parsed.error : "", c.name).toMatch(REJECTIONS[c.name] ?? /^$/);
        continue;
      }
      if ("error" in parsed) throw new Error(`${c.name}: ${parsed.error}`);
      const table = mixTable(parsed.model);
      const actual = {
        flows: table.flows.map((f) => ({ name: f.name, needs_flow_row: f.needsFlowRow })),
        needs_start_row: table.needsStartRow,
        steps: table.steps.map((s) =>
          s.uncounted === null
            ? { id: s.id, counts: s.counts }
            : { id: s.id, uncounted: s.uncounted === "never" ? "never" : "conditional" },
        ),
      };
      expect(actual, c.name).toEqual(c.expect);
    }
  });
});

const ID = (s: string) => `01HX0000000000000000000${s}`;

const http = (id: string): HttpStep => ({
  id: ID(id),
  name: id,
  type: "http",
  request: { method: "GET", url: `/${id}`, headers: {} },
  assert: [],
  extract: [],
});

const COND = { left: "1", op: "eq" as const, right: "1" };

const scenarioOf = (steps: unknown[]): Scenario =>
  ({
    version: 1,
    name: "t",
    cookie_jar: "auto",
    variables: {},
    steps: steps as Step[],
  }) as Scenario;

const whileLoop = (id: string, body: unknown[]) => ({
  id: ID(id),
  name: id,
  type: "loop",
  while: COND,
  do: body,
});
const repeatLoop = (id: string, repeat: number, body: unknown[]) => ({
  id: ID(id),
  name: id,
  type: "loop",
  repeat,
  do: body,
});
const ifStep = (id: string, then: unknown[]) => ({
  id: ID(id),
  name: id,
  type: "if",
  cond: COND,
  then,
  elif: [],
  else: [],
});

const only = (steps: unknown[]) => {
  const table = mixTable(scenarioOf(steps));
  expect(table.steps).toHaveLength(1);
  return table.steps[0];
};

describe("mixTable", () => {
  it("uncounted_reason", () => {
    // 바깥 조건이 이유가 된다
    expect(only([whileLoop("M1", [ifStep("M2", [http("0A1")])])]).uncounted).toBe("while");
    expect(only([ifStep("M1", [whileLoop("M2", [http("0A1")])])]).uncounted).toBe("if");
    expect(only([repeatLoop("M1", 0, [http("0A1")])]).uncounted).toBe("never");
    expect(only([ifStep("M1", [repeatLoop("M2", 0, [http("0A1")])])]).uncounted).toBe("never");
    expect(only([whileLoop("M1", [repeatLoop("M2", 0, [http("0A1")])])]).uncounted).toBe("never");
    // 셀 수 없음 > 횟수 > 나가지 않음 — 순서와 무관
    const inIf = ifStep("M1", [http("0A1")]);
    for (const steps of [
      [inIf, http("0A1")],
      [http("0A1"), inIf],
    ]) {
      const s = only(steps);
      expect(s.counts).toBeNull();
      expect(s.uncounted).toBe("if");
    }
    const zero = repeatLoop("M2", 0, [http("0A1")]);
    for (const steps of [
      [zero, http("0A1")],
      [http("0A1"), zero],
    ]) {
      expect(only(steps).counts).toEqual([1]);
    }
    for (const steps of [
      [zero, inIf],
      [inIf, zero],
    ]) {
      expect(only(steps).uncounted).toBe("if");
    }
  });

  it("carries_name_method_url_and_skips_setup", () => {
    const scenario = scenarioOf([http("0A1")]);
    const withSetup = { ...scenario, setup: { steps: [http("0B1")] } } as Scenario;
    expect(mixTable(withSetup).steps).toEqual([
      {
        id: ID("0A1"),
        name: "0A1",
        method: "GET",
        url: "/0A1",
        counts: [1],
        uncounted: null,
      },
    ]);
  });

  it("key_changes_with_the_table", () => {
    const one = mixTable(scenarioOf([http("0A1")]));
    const same = mixTable(scenarioOf([http("0A1")]));
    const twice = mixTable(scenarioOf([repeatLoop("M1", 2, [http("0A1")])]));
    expect(mixTableKey(one)).toBe(mixTableKey(same));
    expect(mixTableKey(one)).not.toBe(mixTableKey(twice));
  });
});
