import { describe, it, expect, beforeEach } from "vitest";
import { useScenarioEditor } from "../store";

const YAML = `version: 1
name: "demo"
cookie_jar: auto
variables: {}
steps:
  - id: 01J0000000000000000000000A
    name: login
    type: http
    request:
      method: POST
      url: https://x/login
`;
const ID = "01J0000000000000000000000A";

// 깨진 YAML 버퍼(yamlError) 상태 진입: 유효 모델 적재 → 선택 → unparseable 버퍼 커밋 실패.
function enterYamlErrorState() {
  const s = useScenarioEditor.getState();
  s.loadFromString(YAML);
  s.select(ID);
  s.setPendingYamlText("version: 1\nsteps: [oops"); // unparseable
  s.commitPendingYaml(); // parse 실패 → yamlError 설정, model=last-good, pending 잔존
}

beforeEach(() => {
  useScenarioEditor.setState(useScenarioEditor.getInitialState());
});

describe("edit gate while yamlError is set (R1)", () => {
  it("dispatch-기반 편집은 no-op (model/doc/yamlText/yamlError/pendingYamlText/selectedStepId 불변)", () => {
    enterYamlErrorState();
    const s = useScenarioEditor.getState();
    expect(s.yamlError).not.toBeNull(); // 전제
    const before = {
      model: s.model,
      doc: s.doc,
      yamlText: s.yamlText,
      yamlError: s.yamlError,
      pendingYamlText: s.pendingYamlText,
      selectedStepId: s.selectedStepId,
    };
    s.setName("renamed");
    s.setStepField(ID, ["request", "url"], "https://y/login");
    s.moveStep(ID, 0);
    s.removeStep(ID);
    const after = useScenarioEditor.getState();
    expect(after.model).toBe(before.model); // 참조 동일 = 무변이 증명
    expect(after.doc).toBe(before.doc);
    expect(after.yamlText).toBe(before.yamlText);
    expect(after.yamlError).toBe(before.yamlError);
    expect(after.pendingYamlText).toBe(before.pendingYamlText);
    expect(after.selectedStepId).toBe(before.selectedStepId); // removeStep가 선택을 비우지 않음
  });

  it("reparentStep도 no-op", () => {
    enterYamlErrorState();
    const before = useScenarioEditor.getState().model;
    useScenarioEditor.getState().reparentStep(ID, { parentId: null, band: "top", index: 0 });
    expect(useScenarioEditor.getState().model).toBe(before);
  });

  it("id-반환 add 액션은 null 반환 (phantom-select 방지)", () => {
    enterYamlErrorState();
    const s = useScenarioEditor.getState();
    expect(s.addStep("x")).toBeNull();
    expect(s.addLoopStep("x")).toBeNull();
    expect(s.addIfStep("x")).toBeNull();
    expect(s.addParallelStep("x")).toBeNull();
    expect(s.addStepInLoop("nope", "x")).toBeNull();
    expect(s.addIfInLoop("nope", "x")).toBeNull();
    expect(s.addStepInParallelBranch("nope", 0, "x")).toBeNull();
    expect(s.addStepInBranch("nope", { kind: "then" }, "x")).toBeNull();
    expect(s.addLoopInBranch("nope", { kind: "then" }, "x")).toBeNull();
    expect(useScenarioEditor.getState().model).toBe(s.model); // 여전히 무변이
  });

  it("yamlError=null 정상 상태면 편집은 그대로 적용 (R8 회귀 제어)", () => {
    useScenarioEditor.getState().loadFromString(YAML);
    useScenarioEditor.getState().setName("renamed");
    expect(useScenarioEditor.getState().model!.name).toBe("renamed");
    expect(useScenarioEditor.getState().addStep("Step 2")).not.toBeNull();
  });
});

describe("shape edits in a mix", () => {
  const id = (n: number) => `01HX00000000000000000000${String(n).padStart(2, "0")}`;
  const http = (n: number) =>
    `{ id: "${id(n)}", name: s${n}, type: http, request: { method: GET, url: /s${n} } }`;
  // 흐름 안(1x)과 밖(2x)에 같은 모양의 컨테이너를 둔다: loop·if(elif·else)·parallel.
  const containers = (base: number) => [
    `{ id: "${id(base)}", name: l, type: loop, repeat: 1, do: [${http(base + 1)}, ${http(base + 2)}] }`,
    `{ id: "${id(base + 3)}", name: i, type: if, cond: { left: a, op: eq, right: b }, then: [${http(base + 4)}], elif: [{ cond: { left: a, op: eq, right: c }, then: [${http(base + 5)}] }], else: [] }`,
    `{ id: "${id(base + 6)}", name: p, type: parallel, branches: [{ name: a, steps: [${http(base + 7)}] }, { name: b, steps: [${http(base + 8)}] }] }`,
  ];
  const MIX = id(90);
  const BEFORE = id(91);
  const FLOW_A = id(92);
  const FLOW_B = id(93);
  const inFlow = { loop: id(10), loopChild: id(11), if: id(13), par: id(16) };
  const out = { loop: id(20), loopChild: id(21), if: id(23), par: id(26) };
  const YAML = `version: 1
name: m
steps:
  - ${http(91)}
  - id: "${MIX}"
    name: mix
    type: mix
    flows:
      - name: one
        steps:
          - ${http(92)}
          - ${http(93)}
          - ${containers(10).join("\n          - ")}
  - ${containers(20).join("\n  - ")}
`;
  type State = ReturnType<typeof useScenarioEditor.getState>;
  type Case = [string, (s: State) => unknown, string?];
  const load = () => {
    useScenarioEditor.getState().loadFromString(YAML);
    expect(useScenarioEditor.getState().yamlError).toBeNull();
  };
  const cases = (t: typeof inFlow): Case[] => [
    ["removeStep", (s) => s.removeStep(t.loopChild), t.loopChild],
    ["moveStep", (s) => s.moveStep(t.loopChild, 1)],
    [
      "reparentStep out",
      (s) => s.reparentStep(t.loopChild, { parentId: null, band: "top", index: 0 }),
    ],
    ["reparentStep in", (s) => s.reparentStep(BEFORE, { parentId: t.loop, band: "do", index: 0 })],
    ["addStepInLoop", (s) => s.addStepInLoop(t.loop, "n")],
    ["addIfInLoop", (s) => s.addIfInLoop(t.loop, "n")],
    ["addStepInBranch", (s) => s.addStepInBranch(t.if, { kind: "then" }, "n")],
    ["addLoopInBranch", (s) => s.addLoopInBranch(t.if, { kind: "then" }, "n")],
    ["addElif", (s) => s.addElif(t.if)],
    ["removeElif", (s) => s.removeElif(t.if, 0)],
    ["addBranch", (s) => s.addBranch(t.par)],
    ["removeBranch", (s) => s.removeBranch(t.par, 0)],
    ["addStepInParallelBranch", (s) => s.addStepInParallelBranch(t.par, 0, "n")],
  ];
  const idReturning = [
    "addStepInLoop",
    "addIfInLoop",
    "addStepInBranch",
    "addLoopInBranch",
    "addStepInParallelBranch",
  ];
  const mixCases: Case[] = [
    ...cases(inFlow),
    ["removeStep mix", (s) => s.removeStep(MIX), MIX],
    ["removeStep flow step", (s) => s.removeStep(FLOW_A), FLOW_A],
    ["moveStep mix", (s) => s.moveStep(MIX, 0)],
    ["moveStep flow step", (s) => s.moveStep(FLOW_A, 1)],
    ["moveStepToSection flow step", (s) => s.moveStepToSection(FLOW_B, "setup")],
    ["reparentStep mix", (s) => s.reparentStep(MIX, { parentId: null, band: "top", index: 0 })],
  ];

  it("shape_edits_in_mix_apply", () => {
    for (const [label, run, selected] of mixCases) {
      load();
      if (selected) useScenarioEditor.getState().select(selected);
      const before = useScenarioEditor.getState();
      const result = run(before);
      const after = useScenarioEditor.getState();
      expect(after.yamlText, label).not.toBe(before.yamlText);
      expect(after.model, label).not.toEqual(before.model);
      expect(after.yamlError, label).toBeNull();
      if (idReturning.includes(label)) expect(after.yamlText, label).toContain(result);
      if (selected) expect(after.selectedStepId, label).toBeNull();
    }
  });

  it("the mix itself never moves to the setup section", () => {
    load();
    const before = useScenarioEditor.getState();
    before.moveStepToSection(MIX, "setup");
    const after = useScenarioEditor.getState();
    expect(after.yamlText).toBe(before.yamlText);
    expect(after.yamlError).toBeNull();
  });

  it("the same edits outside the mix change the yaml", () => {
    const controls: Case[] = [
      ...cases(out),
      ["moveStep past the mix", (s) => s.moveStep(BEFORE, 1)],
      ["moveStepToSection", (s) => s.moveStepToSection(BEFORE, "setup")],
    ];
    for (const [label, run] of controls) {
      load();
      const before = useScenarioEditor.getState().yamlText;
      run(useScenarioEditor.getState());
      expect(useScenarioEditor.getState().yamlText, label).not.toBe(before);
      expect(useScenarioEditor.getState().yamlError, label).toBeNull();
    }
  });
});
