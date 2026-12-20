import { describe, expect, it } from "vitest";
import { HttpStepModel, ScenarioModel } from "../model";
import { applyEdit, parseScenarioDoc, serializeDoc } from "../yamlDoc";

// body-check B1: 스텝의 `failure_fields`는 B1에서 「읽고 그대로 다시 쓴다」만(에디터 칸은 B2).
const ID1 = "01HX0000000000000000000001";
const ID2 = "01HX0000000000000000000002";

const step = (extra: Record<string, unknown>) => ({
  id: ID1,
  name: "a",
  type: "http",
  request: { method: "GET", url: "/a", headers: {} },
  assert: [],
  extract: [],
  ...extra,
});

const scenario = (extra: Record<string, unknown>) => ({
  version: 1,
  name: "demo",
  cookie_jar: "auto",
  variables: {},
  steps: [step(extra)],
});

describe("HttpStepModel failure_fields", () => {
  it("코드·메시지 경로 둘 다", () => {
    const r = ScenarioModel.safeParse(
      scenario({ failure_fields: { code: "$.code", message: "$.message" } }),
    );
    expect(r.success).toBe(true);
    if (r.success) {
      const s = r.data.steps[0];
      if (s.type !== "http") throw new Error("http");
      expect(s.failure_fields).toEqual({ code: "$.code", message: "$.message" });
    }
  });

  it("코드 경로만", () => {
    expect(ScenarioModel.safeParse(scenario({ failure_fields: { code: "$.code" } })).success).toBe(
      true,
    );
  });

  it("칸이 없는 스텝은 그대로", () => {
    const r = HttpStepModel.safeParse(step({}));
    expect(r.success).toBe(true);
    if (r.success) expect(r.data.failure_fields).toBeUndefined();
  });

  it("맵 값(아직 쓸 수 없는 모양)·모르는 키·빈 경로는 거부", () => {
    for (const ff of [
      { code: { header: "X" } },
      { codee: "$.code" },
      { code: "$.code", extra: 1 },
      { code: "" },
      { code: "$.code", message: "" },
      { message: "$.message" },
    ]) {
      expect(
        ScenarioModel.safeParse(scenario({ failure_fields: ff })).success,
        JSON.stringify(ff),
      ).toBe(false);
    }
  });
});

const YAML = `version: 1
name: "demo"
cookie_jar: auto
variables: {}
steps:
  - id: "${ID1}"
    name: "a"
    type: http
    request:
      method: GET
      url: "/a"
    failure_fields:
      code: $.result.code
      message: $.result.message
  - id: "${ID2}"
    name: "b"
    type: http
    request:
      method: GET
      url: "/b"
    failure_fields: { code: $.err }
`;

describe("yamlDoc failure_fields 왕복", () => {
  it("모델로 읽고, 다른 칸을 고쳐도 failure_fields 블록은 바이트 그대로", () => {
    const out = parseScenarioDoc(YAML);
    if ("error" in out) throw new Error(out.error);
    const [a, b] = out.model.steps;
    if (a.type !== "http" || b.type !== "http") throw new Error("http");
    expect(a.failure_fields).toEqual({ code: "$.result.code", message: "$.result.message" });
    expect(b.failure_fields).toEqual({ code: "$.err" });

    const untouched = serializeDoc(out.doc);
    expect(untouched).toContain(
      "    failure_fields:\n      code: $.result.code\n      message: $.result.message\n",
    );
    expect(untouched).toContain("    failure_fields: { code: $.err }\n");

    applyEdit(out.doc, { type: "setStepField", stepId: ID1, path: ["name"], value: "a2" });
    const written = serializeDoc(out.doc);
    expect(written).toBe(untouched.replace('name: "a"', 'name: "a2"'));
    const again = parseScenarioDoc(written);
    if ("error" in again) throw new Error(again.error);
    const a2 = again.model.steps[0];
    if (a2.type !== "http") throw new Error("http");
    expect(a2.failure_fields).toEqual({ code: "$.result.code", message: "$.result.message" });
  });
});

describe("yamlDoc failure_fields 빈 message", () => {
  // 엔진은 `message: Option` + `#[serde(default)]`라 `message:`(값 없음)·`message: null`을 받는다 —
  // UI도 읽기를 거부하지 않고 모델에서는 「메시지 칸 없음」으로 본다.
  for (const [label, line] of [
    ["값 없음", "message:"],
    ["null", "message: null"],
    ["~", "message: ~"],
  ] as const) {
    it(`message ${label}`, () => {
      const text = `version: 1
name: "demo"
cookie_jar: auto
variables: {}
steps:
  - id: "${ID1}"
    name: "a"
    type: http
    request:
      method: GET
      url: "/a"
    failure_fields:
      code: $.code
      ${line}
`;
      const out = parseScenarioDoc(text);
      if ("error" in out) throw new Error(out.error);
      const a = out.model.steps[0];
      if (a.type !== "http") throw new Error("http");
      expect(a.failure_fields).toEqual({ code: "$.code" });
      expect("message" in (a.failure_fields ?? {})).toBe(false);
      // 다른 칸을 고쳐도 적힌 글자는 그대로.
      applyEdit(out.doc, { type: "setStepField", stepId: ID1, path: ["name"], value: "a2" });
      expect(serializeDoc(out.doc)).toBe(text.replace('name: "a"', 'name: "a2"'));
    });
  }

  it("flow 모양 { code, message: null }", () => {
    const text = `version: 1
name: "demo"
cookie_jar: auto
variables: {}
steps:
  - id: "${ID1}"
    name: "a"
    type: http
    request:
      method: GET
      url: "/a"
    failure_fields: { code: $.code, message: null }
`;
    const out = parseScenarioDoc(text);
    if ("error" in out) throw new Error(out.error);
    const a = out.model.steps[0];
    if (a.type !== "http") throw new Error("http");
    expect(a.failure_fields).toEqual({ code: "$.code" });
  });

  it("빈 message를 지워도 다른 잘못은 그대로 거부", () => {
    for (const ff of [
      "{ code: null, message: null }",
      "{ message: null }",
      "{ code: $.c, x: null }",
    ]) {
      const text = `version: 1
name: "demo"
cookie_jar: auto
variables: {}
steps:
  - id: "${ID1}"
    name: "a"
    type: http
    request:
      method: GET
      url: "/a"
    failure_fields: ${ff}
`;
      expect("error" in parseScenarioDoc(text), ff).toBe(true);
    }
  });
});
