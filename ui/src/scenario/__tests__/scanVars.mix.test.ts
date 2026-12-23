import { describe, it, expect } from "vitest";
import { partialFlowVars } from "../scanVars";
import { ScenarioModel, type Scenario } from "../model";

const id = (n: number) => `01HX00000000000000000000${String(n).padStart(2, "0")}`;

type Extra = { extract?: string[]; assert?: unknown[] };
const http = (n: number, url: string, extra: Extra = {}) => ({
  id: id(n),
  type: "http",
  name: `s${n}`,
  request: { method: "GET", url },
  extract: (extra.extract ?? []).map((v) => ({ var: v, from: "body", path: "$.v" })),
  assert: extra.assert ?? [],
});
const flow = (name: string, ...steps: unknown[]) => ({ name, steps });
const mix = (...flows: unknown[]) => ({ id: id(90), type: "mix", name: "하는 일", flows });

function scenario(steps: unknown[], extra: Record<string, unknown> = {}): Scenario {
  return ScenarioModel.parse({ version: 1, name: "t", steps, ...extra });
}

const browse = flow("조회", http(1, "/list"));
const buy = flow("구매", http(2, "/buy", { extract: ["ticket"] }));

describe("partialFlowVars", () => {
  it("is empty without mix", () => {
    expect(partialFlowVars(scenario([http(1, "/{{ticket}}", { extract: ["ticket"] })]))).toEqual(
      [],
    );
  });

  it("outside_ref_of_a_one_flow_value", () => {
    const s = scenario([mix(browse, buy), http(3, "/history/{{ticket}}")]);
    expect(partialFlowVars(s)).toEqual([
      { name: "ticket", flows: ["구매"], refs: [{ stepId: id(3), strict: true }] },
    ]);
  });

  it("other_flow_ref", () => {
    const s = scenario([
      mix(
        flow("조회", http(1, "/list/{{ticket:num}}")),
        flow("구매", http(2, "/buy", { extract: ["ticket"] }), http(3, "/pay/{{ticket}}")),
      ),
    ]);
    expect(partialFlowVars(s)).toEqual([
      { name: "ticket", flows: ["구매"], refs: [{ stepId: id(1), strict: true }] },
    ]);
  });

  it("clean_when_every_flow_extracts", () => {
    const s = scenario([
      mix(flow("조회", http(1, "/list", { extract: ["ticket"] })), buy),
      http(3, "/{{ticket}}"),
    ]);
    expect(partialFlowVars(s)).toEqual([]);
  });

  it("clean_when_declared", () => {
    const s = scenario([mix(browse, buy), http(3, "/{{ticket}}")], {
      variables: { ticket: "0" },
    });
    expect(partialFlowVars(s)).toEqual([]);
  });

  it("clean_when_setup_or_outside_extracts", () => {
    const steps = [mix(browse, buy), http(3, "/{{ticket}}")];
    expect(
      partialFlowVars(
        scenario(steps, { setup: { steps: [http(4, "/s", { extract: ["ticket"] })] } }),
      ),
    ).toEqual([]);
    expect(
      partialFlowVars(scenario([...steps, http(5, "/after", { extract: ["ticket"] })])),
    ).toEqual([]);
  });

  it("lenient_refs_are_not_strict", () => {
    const cond = { left: "{{ticket}}", op: "exists" };
    const check = { kind: "body", path: "$.a", op: "eq", value: "{{ticket}}" };
    const s = scenario([
      mix(browse, buy),
      { id: id(3), type: "if", name: "i", cond, then: [http(4, "/a")] },
      {
        id: id(5),
        type: "if",
        name: "e",
        cond: { left: "1", op: "eq", right: "1" },
        then: [http(6, "/b")],
        elif: [{ cond, then: [http(7, "/c")] }],
      },
      { id: id(8), type: "loop", name: "w", while: cond, repeat: 2, do: [http(9, "/d")] },
      http(10, "/e", { assert: [check] }),
      http(11, "/f/{{ticket}}", { assert: [check] }),
    ]);
    expect(partialFlowVars(s)[0].refs).toEqual([
      { stepId: id(3), strict: false },
      { stepId: id(5), strict: false },
      { stepId: id(8), strict: false },
      { stepId: id(10), strict: false },
      { stepId: id(11), strict: true },
    ]);
  });

  it("branch_values_use_their_namespace", () => {
    const par = {
      id: id(20),
      type: "parallel",
      name: "p",
      branches: [
        {
          name: "b",
          steps: [http(21, "/x", { extract: ["v"] }), http(22, "/own/{{v}}")],
        },
      ],
    };
    // 다른 흐름이 같은 이름을 평평하게 뽑아도 분기의 자기 `{{v}}`는 그대로다.
    const other = flow("조회", http(1, "/list", { extract: ["v"] }));
    const s = scenario([mix(other, flow("구매", par)), http(3, "/{{b.v}}")]);
    expect(partialFlowVars(s)).toEqual([
      { name: "b.v", flows: ["구매"], refs: [{ stepId: id(3), strict: true }] },
    ]);
  });

  it("values_no_flow_extracts_are_left_to_undefined", () => {
    const s = scenario([mix(browse, buy), http(3, "/{{ghost}}/{{b.ghost}}")]);
    expect(partialFlowVars(s)).toEqual([]);
  });

  it("lists every extracting flow once, in document order", () => {
    const s = scenario([
      mix(
        flow("A", http(1, "/a", { extract: ["ticket"] }), http(2, "/a2", { extract: ["ticket"] })),
        browse,
        flow("C", http(4, "/c", { extract: ["ticket"] })),
      ),
      http(3, "/{{ticket}}"),
    ]);
    expect(partialFlowVars(s)[0].flows).toEqual(["A", "C"]);
  });
});
