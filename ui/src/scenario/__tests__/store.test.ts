import { describe, expect, it, beforeEach } from "vitest";
import { useScenarioEditor } from "../store";
import type { Extract } from "../model";
import type { GenSpec } from "../genVars";

const VALID_YAML = `version: 1
name: "demo"
cookie_jar: auto
variables:
  base_url: "http://localhost"
steps:
  - id: "01HX0000000000000000000001"
    name: "login"
    type: http
    request:
      method: GET
      url: "{{base_url}}/"
    assert:
      - status: 200
`;

describe("useScenarioEditor", () => {
  beforeEach(() => {
    useScenarioEditor.setState(useScenarioEditor.getInitialState());
  });

  it("loadFromString sets model and yamlText", () => {
    useScenarioEditor.getState().loadFromString(VALID_YAML);
    const s = useScenarioEditor.getState();
    expect(s.model?.steps).toHaveLength(1);
    expect(s.yamlError).toBeNull();
    expect(s.yamlText).toContain("01HX0000000000000000000001");
  });

  it("loadFromString with invalid yaml sets yamlError and keeps prior model null", () => {
    useScenarioEditor.getState().loadFromString(":\n::");
    const s = useScenarioEditor.getState();
    expect(s.yamlError).not.toBeNull();
    expect(s.model).toBeNull();
  });

  it("setStepField mutates the doc and rederives the model", () => {
    useScenarioEditor.getState().loadFromString(VALID_YAML);
    useScenarioEditor
      .getState()
      .setStepField("01HX0000000000000000000001", ["request", "method"], "POST");
    const s = useScenarioEditor.getState();
    const step0 = s.model!.steps[0];
    if (step0.type === "http") expect(step0.request.method).toBe("POST");
    expect(s.yamlText).toContain("method: POST");
  });

  it("addStep appends a new step", () => {
    useScenarioEditor.getState().loadFromString(VALID_YAML);
    const before = useScenarioEditor.getState().model!.steps.length;
    useScenarioEditor.getState().addStep("New step");
    const s = useScenarioEditor.getState();
    expect(s.model!.steps).toHaveLength(before + 1);
    expect(s.model!.steps[before].name).toBe("New step");
  });

  it("removeStep drops by id", () => {
    useScenarioEditor.getState().loadFromString(VALID_YAML);
    useScenarioEditor.getState().removeStep("01HX0000000000000000000001");
    expect(useScenarioEditor.getState().model!.steps).toHaveLength(0);
  });

  it("selection state is updated by select()", () => {
    useScenarioEditor.getState().loadFromString(VALID_YAML);
    useScenarioEditor.getState().select("01HX0000000000000000000001");
    expect(useScenarioEditor.getState().selectedStepId).toBe("01HX0000000000000000000001");
    useScenarioEditor.getState().select(null);
    expect(useScenarioEditor.getState().selectedStepId).toBeNull();
  });

  it("setPendingYamlText holds invalid edits without changing model", () => {
    useScenarioEditor.getState().loadFromString(VALID_YAML);
    const initialModel = useScenarioEditor.getState().model;
    useScenarioEditor.getState().setPendingYamlText("garbage:::\n::");
    const s = useScenarioEditor.getState();
    // pending text held; model unchanged because pending text is invalid
    expect(s.pendingYamlText).toBe("garbage:::\n::");
    expect(s.model).toBe(initialModel);
  });

  it("commitPendingYaml swaps the doc when text is valid", () => {
    useScenarioEditor.getState().loadFromString(VALID_YAML);
    const NEW_YAML = VALID_YAML.replace("method: GET", "method: PUT");
    useScenarioEditor.getState().setPendingYamlText(NEW_YAML);
    useScenarioEditor.getState().commitPendingYaml();
    const step0 = useScenarioEditor.getState().model!.steps[0];
    if (step0.type === "http") expect(step0.request.method).toBe("PUT");
    expect(useScenarioEditor.getState().pendingYamlText).toBeNull();
  });

  it("commitPendingYaml leaves yamlError set when text is invalid", () => {
    useScenarioEditor.getState().loadFromString(VALID_YAML);
    const initialModel = useScenarioEditor.getState().model;
    useScenarioEditor.getState().setPendingYamlText(":\n::");
    useScenarioEditor.getState().commitPendingYaml();
    const s = useScenarioEditor.getState();
    expect(s.yamlError).not.toBeNull();
    expect(s.model).toBe(initialModel);
  });

  it("removeStep clears selection when the removed step was selected", () => {
    useScenarioEditor.getState().loadFromString(VALID_YAML);
    useScenarioEditor.getState().select("01HX0000000000000000000001");
    useScenarioEditor.getState().removeStep("01HX0000000000000000000001");
    const s = useScenarioEditor.getState();
    expect(s.selectedStepId).toBeNull();
    expect(s.model!.steps).toHaveLength(0);
  });

  it("removeStep keeps selection if a different step was selected", () => {
    const TWO_STEPS = `version: 1
name: "demo"
cookie_jar: auto
variables: {}
steps:
  - id: "01HX0000000000000000000001"
    name: "a"
    type: http
    request: { method: GET, url: "/a" }
    assert: [{status: 200}]
  - id: "01HX0000000000000000000002"
    name: "b"
    type: http
    request: { method: GET, url: "/b" }
    assert: [{status: 200}]
`;
    useScenarioEditor.getState().loadFromString(TWO_STEPS);
    useScenarioEditor.getState().select("01HX0000000000000000000002");
    useScenarioEditor.getState().removeStep("01HX0000000000000000000001");
    const s = useScenarioEditor.getState();
    expect(s.selectedStepId).toBe("01HX0000000000000000000002");
    expect(s.model!.steps).toHaveLength(1);
  });
});

describe("setVariableGen (스칼라↔맵)", () => {
  beforeEach(() => {
    useScenarioEditor.setState(useScenarioEditor.getInitialState());
  });

  it("writes a generator spec and the model exposes it as a GenSpec", () => {
    useScenarioEditor.getState().loadFromString(VALID_YAML);
    const spec: GenSpec = { gen: "date", offset: "+7d" };
    useScenarioEditor.getState().setVariableGen("checkin", spec);
    const s = useScenarioEditor.getState();
    expect(s.yamlError).toBeNull();
    expect(s.model!.variables.checkin).toEqual(spec);
    expect(s.yamlText).toContain("gen: date");
  });

  it("is a no-op while yamlError is set (dispatch gate)", () => {
    useScenarioEditor.getState().loadFromString(VALID_YAML);
    useScenarioEditor.getState().setPendingYamlText("version: 1\nsteps: [oops");
    useScenarioEditor.getState().commitPendingYaml();
    expect(useScenarioEditor.getState().yamlError).not.toBeNull();
    const before = useScenarioEditor.getState().model;
    useScenarioEditor.getState().setVariableGen("checkin", { gen: "uuid" });
    const s = useScenarioEditor.getState();
    expect(s.model).toBe(before); // 참조 동일 = 무변이 증명
  });
});

describe("문서를 글자로 쓸 수 없게 만드는 편집", () => {
  const A = "01HX0000000000000000000001";
  const B = "01HX0000000000000000000002";
  // B의 별칭은 A의 앵커 뒤에 있어야 한다.
  const ANCHORED = `version: 1
name: m
steps:
  - id: "${A}"
    name: a
    type: http
    request: { method: GET, url: /a, headers: &h { a: "1" } }
  - id: "${B}"
    name: b
    type: http
    request: { method: GET, url: /b, headers: *h }
`;
  const st = () => useScenarioEditor.getState();

  beforeEach(() => {
    useScenarioEditor.setState(useScenarioEditor.getInitialState());
  });

  it("changes nothing and later edits still work", () => {
    const runs: Array<[string, () => unknown]> = [
      ["moveStep", () => st().moveStep(B, 0)],
      ["removeStep", () => st().removeStep(A)],
      [
        "insertTemplateSteps",
        () =>
          st().insertTemplateSteps({
            preparedYaml: `- id: "01HX0000000000000000000003"\n  name: t\n  type: http\n  request: { method: GET, url: /t, headers: *gone }\n`,
            firstId: "01HX0000000000000000000003",
          }),
      ],
    ];
    for (const [label, run] of runs) {
      st().loadFromString(ANCHORED);
      expect(st().model, label).not.toBeNull();
      st().select(A);
      const { model, yamlText } = st();
      expect(run() ?? null, label).toBeNull();
      expect(st().model, label).toBe(model);
      expect(st().yamlText, label).toBe(yamlText);
      expect(st().yamlError, label).toBeNull();
      expect(st().selectedStepId, label).toBe(A);

      st().setName("다음 편집");
      expect(st().yamlText, label).toBe(yamlText.replace("name: m\n", "name: 다음 편집\n"));
      expect(st().model!.name, label).toBe("다음 편집");
      const added = st().addStep("c");
      expect(
        st().model!.steps.map((s) => s.id),
        label,
      ).toEqual([A, B, added]);
    }
  });

  it("an edit that serializes but breaks the rules still shows the error", () => {
    st().loadFromString(ANCHORED);
    const loop = st().addLoopStep("l")!;
    const { model, yamlText } = st();
    const step = model!.steps[2];
    if (step.type !== "loop") throw new Error("loop");
    st().select(step.do[0].id);
    st().removeStep(step.do[0].id);
    expect(st().yamlError).not.toBeNull();
    expect(st().model).toBe(model);
    expect(st().yamlText).toBe(yamlText);
    expect(st().selectedStepId).toBeNull();
    expect(step.id).toBe(loop);
  });
});

describe("store loop actions", () => {
  beforeEach(() => {
    useScenarioEditor.setState(useScenarioEditor.getInitialState());
    useScenarioEditor.getState().resetEmpty();
  });

  it("addLoopStep adds a loop containing one http step", () => {
    const id = useScenarioEditor.getState().addLoopStep("Loop 1");
    const steps = useScenarioEditor.getState().model!.steps;
    const loop = steps.find((s) => s.id === id)!;
    expect(loop.type).toBe("loop");
    if (loop.type === "loop") expect(loop.do).toHaveLength(1);
  });

  it("addStepInLoop appends to the loop body", () => {
    const loopId = useScenarioEditor.getState().addLoopStep("Loop")!;
    useScenarioEditor.getState().addStepInLoop(loopId, "inner-2");
    const loop = useScenarioEditor.getState().model!.steps.find((s) => s.id === loopId)!;
    if (loop.type === "loop") expect(loop.do).toHaveLength(2);
  });

  it("setLoopRepeat updates repeat", () => {
    const loopId = useScenarioEditor.getState().addLoopStep("Loop")!;
    useScenarioEditor.getState().setLoopRepeat(loopId, 5);
    const loop = useScenarioEditor.getState().model!.steps.find((s) => s.id === loopId)!;
    if (loop.type === "loop") expect(loop.repeat).toBe(5);
  });
});

describe("conditional loop store actions (loop-do-while)", () => {
  beforeEach(() => {
    useScenarioEditor.setState(useScenarioEditor.getInitialState());
    useScenarioEditor.getState().resetEmpty();
  });
  const COND = { left: "{{code}}", op: "eq" as const, right: "200" };
  const getLoop = (id: string) => {
    const l = useScenarioEditor.getState().model!.steps.find((s) => s.id === id)!;
    if (l.type !== "loop") throw new Error("not a loop");
    return l;
  };

  it("setLoopWhile / setLoopRepeat(undefined) / setLoopKeepThink", () => {
    const id = useScenarioEditor.getState().addLoopStep("Loop")!;
    useScenarioEditor.getState().setLoopWhile(id, COND);
    useScenarioEditor.getState().setLoopRepeat(id, undefined);
    expect(getLoop(id).while).toEqual(COND);
    expect(getLoop(id).repeat).toBeUndefined();
    expect(useScenarioEditor.getState().yamlError).toBeNull();
    useScenarioEditor.getState().setLoopKeepThink(id, false);
    expect(getLoop(id).keep_think).toBe(false);
    useScenarioEditor.getState().setLoopKeepThink(id, true);
    expect(getLoop(id).keep_think).toBeUndefined();
    useScenarioEditor.getState().setLoopWhile(id, undefined);
    expect(getLoop(id).while).toBeUndefined();
    expect(getLoop(id).repeat).toBe(1);
  });
});

describe("setStepExtract", () => {
  beforeEach(() => {
    useScenarioEditor.setState(useScenarioEditor.getInitialState());
  });

  it("replaces the extract list and reflects in yamlText", () => {
    useScenarioEditor.getState().loadFromString(VALID_YAML);
    const stepId = "01HX0000000000000000000001";
    const extracts: Extract[] = [{ var: "token", from: "body", path: "$.access_token" }];
    useScenarioEditor.getState().setStepExtract(stepId, extracts);
    const s = useScenarioEditor.getState();
    const step0 = s.model!.steps[0];
    if (step0.type === "http") expect(step0.extract).toEqual(extracts);
    expect(s.yamlText).toContain("$.access_token");
  });
});

describe("useScenarioEditor — if actions", () => {
  beforeEach(() => {
    useScenarioEditor.setState(useScenarioEditor.getInitialState());
    useScenarioEditor.getState().loadFromString(VALID_YAML);
  });

  it("addIfStep appends an if step and returns its id", () => {
    const id = useScenarioEditor.getState().addIfStep("Branch");
    const step = useScenarioEditor.getState().model!.steps.find((s) => s.id === id);
    expect(step?.type).toBe("if");
  });

  it("setIfCond replaces the condition", () => {
    const id = useScenarioEditor.getState().addIfStep("Branch")!;
    useScenarioEditor.getState().setIfCond(id, { left: "{{x}}", op: "eq", right: "1" });
    const step = useScenarioEditor.getState().model!.steps.find((s) => s.id === id);
    if (step?.type === "if") expect(step.cond).toEqual({ left: "{{x}}", op: "eq", right: "1" });
    else throw new Error("expected if step");
  });

  it("addStepInBranch adds an http step to else and returns its id", () => {
    const id = useScenarioEditor.getState().addIfStep("Branch")!;
    const childId = useScenarioEditor.getState().addStepInBranch(id, { kind: "else" }, "E");
    const step = useScenarioEditor.getState().model!.steps.find((s) => s.id === id);
    if (step?.type === "if") {
      expect(step.else).toHaveLength(1);
      expect(step.else[0].id).toBe(childId);
    } else throw new Error("expected if step");
  });

  it("addElif then setElifCond then removeElif", () => {
    const id = useScenarioEditor.getState().addIfStep("Branch")!;
    useScenarioEditor.getState().addElif(id);
    useScenarioEditor.getState().setElifCond(id, 0, { left: "{{c}}", op: "eq", right: "2" });
    let step = useScenarioEditor.getState().model!.steps.find((s) => s.id === id);
    if (step?.type === "if") {
      expect(step.elif).toHaveLength(1);
      const ec = step.elif[0].cond;
      if (!("all" in ec) && !("any" in ec)) expect(ec.right).toBe("2");
    } else throw new Error("expected if step");
    useScenarioEditor.getState().removeElif(id, 0);
    step = useScenarioEditor.getState().model!.steps.find((s) => s.id === id);
    if (step?.type === "if") expect(step.elif).toHaveLength(0);
  });

  it("addIfInLoop nests an if in a top-level loop body and returns its id (9c)", () => {
    const loopId = useScenarioEditor.getState().addLoopStep("Loop")!;
    const ifId = useScenarioEditor.getState().addIfInLoop(loopId, "Inner if");
    const loop = useScenarioEditor.getState().model!.steps.find((s) => s.id === loopId);
    if (loop?.type === "loop") {
      const nested = loop.do.find((c) => c.id === ifId);
      expect(nested?.type).toBe("if");
    } else throw new Error("expected loop step");
  });

  it("addLoopInBranch nests a loop in a top-level if branch and returns its id (9c)", () => {
    const ifId = useScenarioEditor.getState().addIfStep("Branch")!;
    const loopId = useScenarioEditor
      .getState()
      .addLoopInBranch(ifId, { kind: "then" }, "Inner loop");
    const step = useScenarioEditor.getState().model!.steps.find((s) => s.id === ifId);
    if (step?.type === "if") {
      const nested = step.then.find((c) => c.id === loopId);
      expect(nested?.type).toBe("loop");
    } else throw new Error("expected if step");
  });
});

describe("useScenarioEditor — parallel addBranch", () => {
  beforeEach(() => {
    useScenarioEditor.setState(useScenarioEditor.getInitialState());
    useScenarioEditor.getState().resetEmpty();
  });

  it("addBranch generates a non-colliding default name based on existing branch names", () => {
    const parallelId = useScenarioEditor.getState().addParallelStep("Fan-out")!;
    // After addParallelStep the node has branch1 + branch2; addBranch should produce branch3
    useScenarioEditor.getState().addBranch(parallelId);
    const step = useScenarioEditor.getState().model!.steps.find((s) => s.id === parallelId);
    if (step?.type !== "parallel") throw new Error("expected parallel step");
    expect(step.branches).toHaveLength(3);
    expect(step.branches[2].name).toBe("branch3");
  });

  it("addBranch with a collision at size+1 increments to the next free slot", () => {
    const parallelId = useScenarioEditor.getState().addParallelStep("Fan-out")!;
    // addParallelStep seeds branch1 + branch2; rename branch2 → branch3
    // existing names = {branch1, branch3}; size=2, n starts at 3, collides → n=4
    useScenarioEditor.getState().setBranchName(parallelId, 1, "branch3");
    useScenarioEditor.getState().addBranch(parallelId);
    const step = useScenarioEditor.getState().model!.steps.find((s) => s.id === parallelId);
    if (step?.type !== "parallel") throw new Error("expected parallel step");
    expect(step.branches[2].name).toBe("branch4");
  });
});

describe("본문 검사 줄 store 액션·초안 (body-check A1)", () => {
  const ID = "01HX0000000000000000000001";
  const ID2 = "01HX0000000000000000000002";
  const TWO = `version: 1
name: "demo"
cookie_jar: auto
variables: {}
steps:
  - id: "${ID}"
    name: "a"
    type: http
    request:
      method: GET
      url: "http://h/a"
    assert:
      - status: 200
  - id: "${ID2}"
    name: "b"
    type: http
    request:
      method: GET
      url: "http://h/b"
`;
  const st = () => useScenarioEditor.getState();
  const firstAssert = () => {
    const s = st().model!.steps[0];
    if (s.type !== "http") throw new Error("expected http");
    return s.assert;
  };
  const bad = { kind: "body" as const, op: "matches" as const, value: "(?=a)" };
  const good = { kind: "body" as const, op: "contains" as const, value: "ok" };

  beforeEach(() => {
    useScenarioEditor.setState(useScenarioEditor.getInitialState());
    st().loadFromString(TWO);
    expect(st().model).not.toBeNull();
  });

  it("setStepBodyCheck·setStepStatusLines가 문서를 고친다", () => {
    st().setStepBodyCheck(ID, 0, good);
    expect(firstAssert()).toEqual([{ kind: "status", codes: [200] }, good]);
    st().setStepStatusLines(ID, []);
    expect(firstAssert()).toEqual([good]);
    st().setStepBodyCheck(ID, 0, null);
    expect(firstAssert()).toEqual([]);
  });

  it("setStepFailureFields가 문서를 고치고, yamlError면 아무 일도 하지 않는다 (B2)", () => {
    st().setStepFailureFields(ID, { code: "$.code", message: "$.message" });
    expect(st().model).not.toBeNull();
    expect(st().yamlText).toContain("failure_fields:");
    const s0 = st().model!.steps[0];
    if (s0.type !== "http") throw new Error("expected http");
    expect(s0.failure_fields).toEqual({ code: "$.code", message: "$.message" });
    st().setStepFailureFields(ID, null);
    expect(st().yamlText).not.toContain("failure_fields");

    st().setPendingYamlText(":\n::");
    st().commitPendingYaml();
    expect(st().yamlError).not.toBeNull();
    const before = st().yamlText;
    st().setStepFailureFields(ID, { code: "$.x" });
    expect(st().yamlText).toBe(before);
  });

  it("초안: setBodyDraft 후 bodyDraftIssues() 1, 올바른 초안은 세지 않는다, null이면 지운다", () => {
    expect(st().bodyDraftIssues()).toBe(0);
    st().setBodyDraft(ID, 0, bad);
    expect(st().bodyDrafts[`${ID}:0`]).toEqual(bad);
    expect(st().bodyDraftIssues()).toBe(1);
    st().setBodyDraft(ID2, 0, good);
    expect(st().bodyDraftIssues()).toBe(1);
    st().setBodyDraft(ID, 0, null);
    expect(st().bodyDraftIssues()).toBe(0);
    expect(st().bodyDrafts[`${ID}:0`]).toBeUndefined();
  });

  it("YAML 패널에서 그 스텝의 assert를 바꾸면 그 스텝 초안만 사라진다", () => {
    st().setBodyDraft(ID, 1, bad);
    st().setBodyDraft(ID2, 0, bad);
    st().setPendingYamlText(
      st().yamlText.replace(
        "      - status: 200",
        "      - status: 200\n      - body: { op: empty }",
      ),
    );
    st().commitPendingYaml();
    expect(st().yamlError).toBeNull();
    expect(st().bodyDrafts[`${ID}:1`]).toBeUndefined();
    expect(st().bodyDrafts[`${ID2}:0`]).toEqual(bad);
    expect(st().bodyDraftIssues()).toBe(1);
  });

  it("YAML 패널에서 다른 곳만 바꾸면 초안은 남는다", () => {
    st().setBodyDraft(ID, 1, bad);
    st().setPendingYamlText(st().yamlText.replace('name: "demo"', 'name: "demo2"'));
    st().commitPendingYaml();
    expect(st().bodyDrafts[`${ID}:1`]).toEqual(bad);
  });

  it("건드리지 않은 초안(touched=false)은 세지 않고, 한 번 건드리면 센다", () => {
    const fresh = { kind: "body" as const, path: "", op: "eq" as const, value: "" };
    st().setBodyDraft(ID, 1, fresh, false);
    expect(st().bodyDrafts[`${ID}:1`]).toEqual(fresh);
    expect(st().bodyDraftIssues()).toBe(0);
    expect(st().isBodyDraftTouched(ID, 1)).toBe(false);
    st().setBodyDraft(ID, 1, { ...fresh, op: "ne" });
    expect(st().isBodyDraftTouched(ID, 1)).toBe(true);
    expect(st().bodyDraftIssues()).toBe(1);
    // 지우면 건드림 표시도 사라진다 — 같은 자리 새 초안은 다시 건드리지 않은 상태
    st().setBodyDraft(ID, 1, null);
    st().setBodyDraft(ID, 1, fresh, false);
    expect(st().bodyDraftIssues()).toBe(0);
  });

  it("bodyDraftIssueStepIds — 고칠 곳이 있는 건드린 초안의 스텝 id(겹침 없이, 처음 나온 순서)", () => {
    expect(st().bodyDraftIssueStepIds()).toEqual([]);
    st().setBodyDraft(ID2, 0, bad);
    st().setBodyDraft(ID, 1, bad);
    st().setBodyDraft(ID, 2, bad);
    st().setBodyDraft(ID, 3, bad, false); // 건드리지 않은 초안은 빼고
    st().setBodyDraft(ID, 4, good); // 문제 없는 초안도 빼고
    expect(st().bodyDraftIssueStepIds()).toEqual([ID2, ID]);
  });

  it("GUI에서 본문 줄을 지우면(setStepBodyCheck null) 그 스텝 다른 초안을 모두 버린다", () => {
    st().setStepBodyCheck(ID, 0, good);
    st().setStepBodyCheck(ID, 1, good);
    st().setBodyDraft(ID, 1, bad);
    st().setBodyDraft(ID, 2, bad, false);
    st().setBodyDraft(ID2, 0, bad);
    st().setStepBodyCheck(ID, 0, null);
    expect(firstAssert()).toEqual([{ kind: "status", codes: [200] }, good]);
    expect(Object.keys(st().bodyDrafts)).toEqual([`${ID2}:0`]);
    expect(st().bodyDraftIssues()).toBe(1);
  });

  it("본문 줄을 쓰기(null 아님)는 다른 초안을 남긴다", () => {
    st().setBodyDraft(ID, 1, bad);
    st().setStepBodyCheck(ID, 0, good);
    expect(st().bodyDrafts[`${ID}:1`]).toEqual(bad);
  });

  it("스텝이 지워지면 그 스텝 초안을 버린다 · loadFromString은 모두 버린다", () => {
    st().setBodyDraft(ID, 0, bad);
    st().setBodyDraft(ID2, 0, bad);
    st().removeStep(ID2);
    expect(Object.keys(st().bodyDrafts)).toEqual([`${ID}:0`]);
    st().loadFromString(TWO);
    expect(st().bodyDrafts).toEqual({});
  });
});

describe("useScenarioEditor extractEpoch", () => {
  const A = "01HX0000000000000000000001";
  const B = "01HX0000000000000000000002";
  const step = (id: string, name: string) => `  - id: "${id}"
    name: ${name}
    type: http
    request:
      method: GET
      url: "http://x/${name}"
    extract:
      - { var: ${name}, from: body, path: $.${name} }
`;
  const YAML = `version: 1
name: x
steps:
${step(A, "one")}${step(B, "two")}`;
  const st = () => useScenarioEditor.getState();
  const commitText = (from: string, to: string) => {
    st().setPendingYamlText(st().yamlText.replace(from, to));
    st().commitPendingYaml();
  };

  beforeEach(() => {
    useScenarioEditor.setState(useScenarioEditor.getInitialState());
    st().loadFromString(YAML);
    expect(st().model).not.toBeNull();
    st().select(A);
  });

  it("고른 스텝의 추출이 바뀐 YAML 커밋에서 1 는다", () => {
    expect(st().extractEpoch).toBe(0);
    commitText("$.one", "$.other");
    expect(st().extractEpoch).toBe(1);
  });

  it("addStepExtract에서 1 는다", () => {
    st().addStepExtract(A, { var: "c", from: "status" });
    expect(st().extractEpoch).toBe(1);
  });

  it("커밋 안 된 YAML이 있는 채 addStepExtract를 불러도 둘 다 센다", () => {
    st().setPendingYamlText(st().yamlText.replace("$.one", "$.other"));
    st().addStepExtract(A, { var: "c", from: "status" });
    expect(st().extractEpoch).toBe(2);
  });

  it("이름만 바뀐 YAML에서는 늘지 않는다", () => {
    commitText("name: one", "name: renamed");
    expect(st().extractEpoch).toBe(0);
  });

  it("고르지 않은 스텝의 추출이 바뀌면 늘지 않는다", () => {
    commitText("$.two", "$.other");
    st().addStepExtract(B, { var: "c", from: "status" });
    expect(st().extractEpoch).toBe(0);
  });

  it("읽을 수 없는 YAML에서는 늘지 않는다", () => {
    st().setPendingYamlText("::\n:");
    st().commitPendingYaml();
    expect(st().yamlError).not.toBeNull();
    expect(st().extractEpoch).toBe(0);
  });

  it("YAML 오류가 풀리면 추출이 그대로여도 1 는다", () => {
    const good = st().yamlText;
    st().setPendingYamlText("::\n:");
    st().commitPendingYaml();
    st().setPendingYamlText(good);
    st().commitPendingYaml();
    expect(st().yamlError).toBeNull();
    expect(st().extractEpoch).toBe(1);
  });

  it("setStepExtract에서는 늘지 않는다", () => {
    st().setStepExtract(A, [{ var: "c", from: "status" }]);
    expect(st().extractEpoch).toBe(0);
  });
});
