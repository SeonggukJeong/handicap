import { beforeEach, describe, expect, it } from "vitest";
import { ko } from "../../i18n/ko";
import { isUntouchedRequest } from "../flows";
import {
  findMix,
  findStepById,
  type BodyLine,
  type HttpStep,
  type MixStep,
  type Step,
} from "../model";
import { saveBlockedText } from "../saveBlocked";
import { useScenarioEditor } from "../store";
import { parseScenarioDoc, serializeDoc } from "../yamlDoc";

const id = (n: number) => `01HX${String(n).padStart(22, "0")}`;
const BEFORE = id(1);
const MIX = id(2);
const LIST = id(3);
const ODDS = id(4);
const BUY = id(5);
const AFTER = id(6);
const LOOP = id(7);
const INNER = id(8);
const BLANK = id(9);

const http = (n: number, name: string, pad: string, extra = "") => `${pad}- id: "${id(n)}"
${pad}  name: ${name}
${pad}  type: http
${pad}  request:
${pad}    method: GET
${pad}    url: /${n}
${extra}`;
const IN = " ".repeat(10);
const blank = (n: number) => `${IN}- id: "${id(n)}"
${IN}  name: 새 요청
${IN}  type: http
${IN}  request: { method: GET, url: "" }
`;

/** 앞 → 흐름(목록 | 배당률, 구매하기) → 뒤. 주석은 흐름 첫 스텝 위·스텝 사이·흐름 위·뒤 스텝 위. */
const TWO_FLOWS = `version: 1
name: m
steps:
${http(1, "앞", "  ")}  - id: "${MIX}"
    name: 하는 일
    type: mix
    flows:
      - name: 목록
        steps:
          # 목록 첫 스텝 위
${http(3, "목록 보기", IN)}      # 구매 흐름 위
      - name: 구매
        steps:
          # 배당률 위
${http(4, "배당률", IN)}          # 구매하기 위
${http(
  5,
  "구매하기",
  IN,
  `${IN}  assert:
${IN}    - status: 200
${IN}  extract:
${IN}    # 표 번호
${IN}    - var: ticket
${IN}      from: status
`,
)}  # 뒤 스텝 위
${http(6, "뒤", "  ")}`;

const mixYaml = (flows: string, rest = "") => `version: 1
name: m
steps:
  - id: "${MIX}"
    name: 하는 일
    type: mix
    flows:
${flows}${rest}`;
const flowOf = (name: string, steps: string) => `      - name: ${name}
        steps:
${steps}`;

const st = () => useScenarioEditor.getState();
const load = (yaml = TWO_FLOWS) => {
  st().loadFromString(yaml);
  expect(st().model).not.toBeNull();
  expect(st().yamlError).toBeNull();
};
const top = () => st().model!.steps;
const mix = (): MixStep => findMix(top())!;
const flowNames = () => mix().flows.map((f) => f.name);
const rename = (index: number, name: string) => st().renameFlows([{ index, name }]);
const names = (steps: ReadonlyArray<Step>) => steps.map((s) => s.name);
const ids = (steps: ReadonlyArray<Step>) => steps.map((s) => s.id);
const step = (x: string) => findStepById(top(), x) as HttpStep;
/** 화면이 저장할 글자가 지금 모델과 같은 뜻인가. */
const expectSynced = () => {
  expect(st().yamlError).toBeNull();
  const r = parseScenarioDoc(st().yamlText);
  if ("error" in r) throw new Error(r.error);
  expect(r.model).toEqual(st().model);
};
/** 순서대로 나오는지(빠지면 실패). */
const expectOrder = (text: string, parts: string[]) => {
  const at = parts.map((p) => text.indexOf(p));
  at.forEach((i, k) => expect(i, parts[k]).toBeGreaterThanOrEqual(0));
  expect([...at].sort((a, b) => a - b)).toEqual(at);
};

beforeEach(() => useScenarioEditor.setState(useScenarioEditor.getInitialState()));

describe("흐름 만들기", () => {
  it("add_mix_seeds_two_blank_flows", () => {
    load(`version: 1\nname: m\nsteps:\n${http(1, "앞", "  ")}`);
    const made = st().addMix();
    expectSynced();
    expect(top()).toHaveLength(2);
    expect(top()[1]).toMatchObject({ id: made, name: "하는 일", type: "mix" });
    expect(flowNames()).toEqual(["흐름 1", "흐름 2"]);
    for (const f of mix().flows) {
      expect(f.steps).toHaveLength(1);
      expect(isUntouchedRequest(f.steps[0])).toBe(true);
    }

    const before = st().yamlText;
    expect(st().addMix()).toBeNull();
    expect(st().yamlText).toBe(before);
  });

  it("add_mix_to_an_empty_scenario_writes_block_yaml", () => {
    load("version: 1\nname: m\nsteps: []\n");
    expect(st().addMix()).not.toBeNull();
    expectSynced();
    expect(st().yamlText).toMatch(/^steps:\n {2}- id: /m);
  });

  it("add_flow_picks_a_free_name", () => {
    load(mixYaml(flowOf("A", blank(20)) + flowOf("흐름 3", blank(21))));
    expect(st().addFlow()).toBe(2);
    expectSynced();
    expect(flowNames()).toEqual(["A", "흐름 3", "흐름 3 2"]);
    expect(isUntouchedRequest(mix().flows[2].steps[0])).toBe(true);
  });

  it("no_flow_is_added_past_fifty", () => {
    const many = Array.from({ length: 50 }, (_, i) => flowOf(`f${i}`, http(100 + i, "s", IN))).join(
      "",
    );
    load(mixYaml(many));
    const before = st().yamlText;
    expect(st().addFlow()).toBeNull();
    expect(st().addOnlyFlow(id(100))).toBeNull();
    expect(st().yamlText).toBe(before);
  });

  it("nothing_is_added_without_a_mix", () => {
    load(`version: 1\nname: m\nsteps:\n${http(1, "앞", "  ")}`);
    const before = st().yamlText;
    expect(st().addFlow()).toBeNull();
    expect(st().addStepInFlow(0, "http")).toBeNull();
    expect(st().addOnlyFlow(BEFORE)).toBeNull();
    expect(st().yamlText).toBe(before);
  });

  it("add_step_in_flow_seeds_each_kind", () => {
    const seeds = [
      ["http", "새 요청"],
      ["loop", "새 반복"],
      ["if", "새 조건"],
      ["parallel", "새 동시 실행"],
    ] as const;
    for (const [kind, name] of seeds) {
      load();
      const made = st().addStepInFlow(1, kind);
      expectSynced();
      const steps = mix().flows[1].steps;
      expect(steps, kind).toHaveLength(3);
      const s = steps[2];
      expect([s.id, s.type, s.name]).toEqual([made, kind, name]);
      const first =
        s.type === "loop"
          ? s.do[0]
          : s.type === "if"
            ? s.then[0]
            : s.type === "parallel"
              ? s.branches[0].steps[0]
              : s;
      expect(isUntouchedRequest(first), kind).toBe(true);
    }
    const before = st().yamlText;
    expect(st().addStepInFlow(2, "http")).toBeNull();
    expect(st().yamlText).toBe(before);
  });

  it("only_flow_copies_with_a_new_id", () => {
    load();
    const source = step(BUY);
    const made = st().addOnlyFlow(BUY)!;
    expectSynced();
    expect(flowNames()).toEqual(["목록", "구매", "구매하기만"]);
    expect(made).not.toBe(BUY);
    expect(mix().flows[2].steps).toEqual([{ ...source, id: made }]);
    expect(step(BUY)).toEqual(source);
    expect(st().yamlText.match(/# 표 번호/g)).toHaveLength(2);
    expect(st().yamlText.match(/# 구매하기 위/g)).toHaveLength(2);
    expect(st().flowNotice).toEqual({ kind: "onlyFlowAdded", name: "구매하기" });
    st().clearFlowNotice();
    expect(st().flowNotice).toBeNull();
  });

  it("only_flow_copies_a_first_step_with_its_comment", () => {
    load();
    st().addOnlyFlow(ODDS);
    expectSynced();
    expect(st().yamlText.match(/# 배당률 위/g)).toHaveLength(2);
  });

  it("only_flow_copies_a_step_that_uses_anchors", () => {
    // 사본은 앵커(뒤 스텝)보다 앞에 놓이므로 별칭이 남으면 읽히지 않고, 앵커가 남으면 둘이 된다.
    load(
      mixYaml(
        flowOf("A", http(3, "a", IN)),
        `  - id: "${AFTER}"
    name: 뒤
    type: http
    request: { method: GET, url: /after, headers: &h { a: "1" } }
  - id: "${id(30)}"
    name: 더 뒤
    type: http
    request: { method: GET, url: /last, headers: *h }
`,
      ),
    );
    for (const source of [AFTER, id(30)]) {
      const made = st().addOnlyFlow(source)!;
      expectSynced();
      expect(step(made).request).toEqual(step(source).request);
      expect(st().yamlText.match(/&h/g)).toHaveLength(1);
      expect(st().yamlText.match(/\*h/g)).toHaveLength(1);
    }
  });

  it("only_flow_is_for_requests", () => {
    load(TWO_FLOWS);
    const before = st().yamlText;
    expect(st().addOnlyFlow(MIX)).toBeNull();
    expect(st().addOnlyFlow("nope")).toBeNull();
    expect(st().yamlText).toBe(before);
    expect(st().flowNotice).toBeNull();
  });

  // 경로가 비어 있어 아직 YAML에 쓰이지 않은 줄.
  const badLine = (): BodyLine => ({ kind: "body", path: "", op: "one_of", value: ["a", "b"] });

  it("only_flow_takes_the_body_drafts_along", () => {
    load();
    const [first, second] = [badLine(), { ...badLine(), op: "exists" as const, value: undefined }];
    st().setBodyDraft(BUY, 0, first);
    st().setBodyDraft(BUY, 1, second);
    st().setBodyDraft(ODDS, 0, badLine());
    const made = st().addOnlyFlow(BUY)!;
    expect(st().bodyDrafts).toEqual({
      [`${BUY}:0`]: first,
      [`${BUY}:1`]: second,
      [`${ODDS}:0`]: badLine(),
      [`${made}:0`]: first,
      [`${made}:1`]: second,
    });
    expect(st().bodyDraftIssueStepIds()).toEqual([BUY, ODDS, made]);
    expect(saveBlockedText(st())).toBe(
      ko.editor.bodyDraftBlocked(["구매하기", "배당률", "구매하기"]),
    );

    const [from, to] = [st().bodyDrafts[`${BUY}:0`], st().bodyDrafts[`${made}:0`]];
    expect(to).not.toBe(from);
    expect(to.value).not.toBe(from.value);
    st().setBodyDraft(made, 0, null);
    expect(st().bodyDrafts[`${BUY}:0`]).toEqual(first);
    st().setBodyDraft(BUY, 1, null);
    expect(st().bodyDrafts[`${made}:1`]).toEqual(second);
  });

  it("only_flow_keeps_an_untouched_body_draft_untouched", () => {
    load();
    st().setBodyDraft(BUY, 0, badLine(), false);
    const made = st().addOnlyFlow(BUY)!;
    expect(st().bodyDrafts[`${made}:0`]).toEqual(badLine());
    expect(st().isBodyDraftTouched(made, 0)).toBe(false);
    expect(st().bodyDraftIssueStepIds()).toEqual([]);
    st().setBodyDraft(made, 0, badLine());
    expect(st().isBodyDraftTouched(made, 0)).toBe(true);
    expect(st().isBodyDraftTouched(BUY, 0)).toBe(false);
  });

  it.each([
    ["잘못된 경로", { code: "$[", message: "" }],
    ["코드가 빈 메시지", { code: "", message: "$.m" }],
  ])("only_flow_takes_the_failure_field_draft_along: %s", (_label, draft) => {
    load();
    st().editFailureFields(BUY, draft);
    const made = st().addOnlyFlow(BUY)!;
    expect(st().failureFieldDrafts).toEqual({ [BUY]: draft, [made]: draft });
    expect(st().failureFieldDrafts[made]).not.toBe(st().failureFieldDrafts[BUY]);
    expect(st().failureFieldDraftIssueStepIds()).toEqual(draft.code === "" ? [] : [BUY, made]);
    st().clearFailureFields(made);
    expect(st().failureFieldDrafts).toEqual({ [BUY]: draft });
  });

  it("a_refused_only_flow_leaves_no_drafts", () => {
    load();
    st().setBodyDraft(BUY, 0, badLine());
    st().setBodyDraft(BUY, 1, badLine(), false);
    st().editFailureFields(BUY, { code: "$[", message: "" });
    st().setPendingYamlText("version: [");
    st().commitPendingYaml();
    const { bodyDrafts, untouchedBodyDrafts, failureFieldDrafts } = st();
    expect(Object.keys(bodyDrafts)).toHaveLength(2);
    expect(st().addOnlyFlow(BUY)).toBeNull();
    expect(st().bodyDrafts).toBe(bodyDrafts);
    expect(st().untouchedBodyDrafts).toBe(untouchedBodyDrafts);
    expect(st().failureFieldDrafts).toBe(failureFieldDrafts);
  });
});

describe("흐름 고치기", () => {
  it("rename_reorder_remove", () => {
    load();
    rename(1, "사기");
    expectSynced();
    expect(flowNames()).toEqual(["목록", "사기"]);

    st().moveFlow(1, 0);
    expectSynced();
    expect(flowNames()).toEqual(["사기", "목록"]);
    expect(names(mix().flows[0].steps)).toEqual(["배당률", "구매하기"]);
    expectOrder(st().yamlText, ["# 구매 흐름 위", "name: 사기", "name: 목록"]);

    const before = st().yamlText;
    for (const bad of ["", "  ", "목록", "가".repeat(101), "a\u202eb"]) rename(0, bad);
    rename(2, "없는 흐름");
    rename(0, "사기");
    st().moveFlow(0, 2);
    st().moveFlow(-1, 0);
    st().removeFlow(2);
    expect(st().yamlText).toBe(before);

    st().removeFlow(0);
    expectSynced();
    expect(flowNames()).toEqual(["목록"]);
    st().removeFlow(0);
    expectSynced();
    expect(ids(top())).toEqual([BEFORE, AFTER]);
    expect(st().flowNotice).toBeNull();
  });

  it("two_flows_swap_names_in_one_edit", () => {
    load();
    st().setFoldedFlows(["목록"]);
    st().renameFlows([
      { index: 0, name: "구매" },
      { index: 1, name: "목록" },
    ]);
    expectSynced();
    expect(flowNames()).toEqual(["구매", "목록"]);
    expect(names(mix().flows[0].steps)).toEqual(["목록 보기"]);
    expect(st().foldedFlows).toEqual(["구매"]);
  });

  it("a_flow_comment_stays_with_its_flow", () => {
    const yaml = mixYaml(
      `      # A 위\n${flowOf("A", http(3, "a", IN))}      # B 위\n${flowOf("B", http(4, "b", IN))}`,
    );
    load(yaml);
    st().moveFlow(0, 1);
    expectSynced();
    expectOrder(st().yamlText, ["# B 위", "name: B", "# A 위", "name: A"]);
    load(yaml);
    st().removeFlow(0);
    expect(st().yamlText).not.toContain("# A 위");
    expect(st().yamlText).toContain("# B 위");
  });

  it("a_name_yaml_would_misread_stays_text", () => {
    load();
    for (const name of ["123", "true", "null", "a: b", "0b101"]) {
      rename(0, name);
      expectSynced();
      expect(flowNames()[0]).toBe(name);
    }
  });

  it("last_step_out_drops_the_flow", () => {
    load();
    st().reparentStep(LIST, { parentId: null, band: "top", index: 0 });
    expectSynced();
    expect(ids(top())).toEqual([LIST, BEFORE, MIX, AFTER]);
    expect(flowNames()).toEqual(["구매"]);
    expect(st().flowNotice).toEqual({ kind: "flowGone", name: "목록" });

    load();
    st().moveStepToSection(LIST, "setup");
    expectSynced();
    expect(ids(st().model!.setup!.steps)).toEqual([LIST]);
    expect(flowNames()).toEqual(["구매"]);
    expect(st().flowNotice).toEqual({ kind: "flowGone", name: "목록" });

    const single = mixYaml(flowOf("A", http(3, "a", IN)), http(6, "뒤", "  "));
    load(single);
    st().reparentStep(LIST, { parentId: null, band: "top", index: 2 });
    expectSynced();
    expect(ids(top())).toEqual([AFTER, LIST]);
    expect(st().flowNotice).toEqual({ kind: "mixGone" });

    load(single);
    st().moveStepToSection(LIST, "setup");
    expectSynced();
    expect(ids(top())).toEqual([AFTER]);
    expect(ids(st().model!.setup!.steps)).toEqual([LIST]);
    expect(st().flowNotice).toEqual({ kind: "mixGone" });
  });

  it("moving_one_of_several_steps_is_silent", () => {
    load();
    st().reparentStep(ODDS, { parentId: MIX, band: "flow_0", index: 1 });
    expectSynced();
    expect(ids(mix().flows[0].steps)).toEqual([LIST, ODDS]);
    expect(ids(mix().flows[1].steps)).toEqual([BUY]);
    expect(st().flowNotice).toBeNull();
  });

  it("deleting_the_last_step_drops_the_flow_without_a_notice", () => {
    load();
    st().removeStep(LIST);
    expectSynced();
    expect(flowNames()).toEqual(["구매"]);
    expect(st().flowNotice).toBeNull();
  });

  it("blank_request_leaves_when_a_step_arrives", () => {
    const yaml = mixYaml(
      flowOf("A", blank(9)) + flowOf("B", http(4, "b", IN) + http(5, "c", IN)),
      http(6, "뒤", "  "),
    );
    load(yaml);
    st().reparentStep(AFTER, { parentId: MIX, band: "flow_0", index: 1 });
    expectSynced();
    expect(ids(mix().flows[0].steps)).toEqual([AFTER]);

    load(yaml);
    st().reparentStep(ODDS, { parentId: MIX, band: "flow_0", index: 0 });
    expect(ids(mix().flows[0].steps)).toEqual([ODDS]);

    load(yaml);
    const added = st().addStepInFlow(0, "http")!;
    expect(ids(mix().flows[0].steps)).toEqual([BLANK, added]);
    st().moveStep(added, 0);
    expect(ids(mix().flows[0].steps)).toEqual([added, BLANK]);
    st().reparentStep(AFTER, { parentId: MIX, band: "flow_0", index: 0 });
    expect(ids(mix().flows[0].steps)).toEqual([AFTER, added, BLANK]);

    load(yaml);
    st().reparentStep(BLANK, { parentId: MIX, band: "flow_0", index: 0 });
    expect(ids(mix().flows[0].steps)).toEqual([BLANK]);
    st().reparentStep("nope", { parentId: MIX, band: "flow_0", index: 0 });
    expect(ids(mix().flows[0].steps)).toEqual([BLANK]);

    load(yaml);
    expect(st().isUntouched(BLANK)).toBe(true);
    st().setBodyDraft(BLANK, 0, { kind: "body", op: "exists", path: "$.a" });
    expect(st().isUntouched(BLANK)).toBe(false);
    st().reparentStep(AFTER, { parentId: MIX, band: "flow_0", index: 1 });
    expect(ids(mix().flows[0].steps)).toEqual([BLANK, AFTER]);

    load(yaml);
    st().editFailureFields(BLANK, { code: "$[", message: "" });
    expect(st().isUntouched(BLANK)).toBe(false);
    expect(st().isUntouched(ODDS)).toBe(false);
    expect(st().isUntouched("nope")).toBe(false);
  });

  it("selection_never_points_at_a_gone_step", () => {
    const yaml = mixYaml(
      flowOf("A", blank(9)) + flowOf("B", http(4, "b", IN)),
      http(6, "뒤", "  "),
    );
    const cases: Array<[string, string, () => void]> = [
      [
        "치워진 새 요청",
        BLANK,
        () => st().reparentStep(AFTER, { parentId: MIX, band: "flow_0", index: 1 }),
      ],
      ["지운 흐름 안 스텝", ODDS, () => st().removeFlow(1)],
      ["지운 mix 안 스텝", ODDS, () => st().removeStep(MIX)],
      ["지운 스텝", ODDS, () => st().removeStep(ODDS)],
      ["풀린 mix", MIX, () => st().dissolveMix()],
    ];
    for (const [label, selected, run] of cases) {
      load(yaml);
      st().select(selected);
      run();
      expectSynced();
      expect(findStepById(top(), selected), label).toBeNull();
      expect(st().selectedStepId, label).toBeNull();
    }
    load(mixYaml(flowOf("A", http(3, "a", IN))));
    st().select(MIX);
    st().reparentStep(LIST, { parentId: null, band: "top", index: 0 });
    expect(findMix(top())).toBeNull();
    expect(st().selectedStepId).toBeNull();

    load(yaml);
    st().select(AFTER);
    st().reparentStep(AFTER, { parentId: MIX, band: "flow_0", index: 1 });
    expect(st().selectedStepId).toBe(AFTER);
  });

  it("dissolve_keeps_touched_steps_in_order", () => {
    load(
      TWO_FLOWS.replace(
        "      # 구매 흐름 위\n",
        `      - name: 빈 흐름\n        steps:\n${blank(9)}      # 구매 흐름 위\n`,
      ),
    );
    expect(mix().flows).toHaveLength(3);
    st().dissolveMix();
    expectSynced();
    expect(ids(top())).toEqual([BEFORE, LIST, ODDS, BUY, AFTER]);
    const text = st().yamlText;
    st().dissolveMix();
    expect(st().yamlText).toBe(text);
  });

  it("dissolve_keeps_a_blank_with_a_draft", () => {
    load(mixYaml(flowOf("A", blank(9)) + flowOf("B", blank(10))));
    st().setBodyDraft(BLANK, 0, { kind: "body", op: "exists", path: "$.a" });
    st().dissolveMix();
    expect(ids(top())).toEqual([BLANK]);
    expect(Object.keys(st().bodyDrafts)).toHaveLength(1);
  });
});

describe("YAML 보존과 되돌림", () => {
  it("moving_keeps_comments_and_flow_style_yaml", () => {
    load();
    st().reparentStep(LIST, { parentId: null, band: "top", index: 0 });
    expectSynced();
    expectOrder(st().yamlText, ["# 목록 첫 스텝 위", LIST, BEFORE, "# 구매 흐름 위", "name: 구매"]);

    load();
    st().reparentStep(ODDS, { parentId: null, band: "top", index: 3 });
    expectSynced();
    expectOrder(st().yamlText, ["# 구매하기 위", BUY, "# 뒤 스텝 위", AFTER, "# 배당률 위", ODDS]);

    load();
    st().moveStep(BUY, 0);
    expectSynced();
    expectOrder(st().yamlText, ["# 구매하기 위", BUY, "# 배당률 위", ODDS]);

    load();
    st().reparentStep(LIST, { parentId: MIX, band: "flow_1", index: 0 });
    expectSynced();
    expectOrder(st().yamlText, ["# 목록 첫 스텝 위", LIST, "# 배당률 위", ODDS]);

    load();
    st().removeStep(ODDS);
    expect(st().yamlText).not.toContain("# 배당률 위");
    expect(st().yamlText).toContain("# 구매하기 위");

    load();
    st().dissolveMix();
    expectSynced();
    expectOrder(st().yamlText, [
      BEFORE,
      "# 목록 첫 스텝 위",
      LIST,
      "# 배당률 위",
      ODDS,
      "# 구매하기 위",
      BUY,
      "# 뒤 스텝 위",
      AFTER,
    ]);

    const s = (n: number) =>
      `{ id: "${id(n)}", name: s${n}, type: http, request: { method: GET, url: /${n} } }`;
    const inline = `version: 1
name: m
steps:
${http(1, "앞", "  ", "    # 앞 스텝 안 주석\n    timeout_seconds: 5\n")}  - id: "${MIX}"
    name: m
    type: mix
    flows: [{name: A, steps: [${s(3)}, ${s(4)}]}, {name: B, steps: [${s(5)}]}]
`;
    load(inline);
    st().reparentStep(BEFORE, { parentId: MIX, band: "flow_1", index: 1 });
    expectSynced();
    expect(ids(mix().flows[1].steps)).toEqual([BUY, BEFORE]);
    expect(st().yamlText).toContain("# 앞 스텝 안 주석");
    st().reparentStep(LIST, { parentId: null, band: "top", index: 1 });
    expectSynced();
    expect(ids(top())).toEqual([MIX, LIST]);
    st().addFlow();
    expectSynced();
    st().addStepInFlow(0, "if");
    expectSynced();
    st().addOnlyFlow(BEFORE);
    expectSynced();
    st().dissolveMix();
    expectSynced();
    expect(top()).toHaveLength(6);
  });

  it("comments_left_at_the_end_of_a_gone_list_move_on", () => {
    // `yaml`은 더 깊이 들여 쓴 꼬리 주석 뒤에 오는 주석까지 그 안쪽 목록에 붙인다.
    const yaml = mixYaml(
      `${flowOf("A", http(3, "a", IN))}          # A 꼬리\n      # B 위\n${flowOf("B", http(4, "b", IN))}          # B 꼬리\n`,
      `  # 뒤 스텝 위\n${http(6, "뒤", "  ")}`,
    );
    load(yaml);
    st().dissolveMix();
    expectSynced();
    expectOrder(st().yamlText, [
      LIST,
      "# A 꼬리",
      "# B 위",
      ODDS,
      "# B 꼬리",
      "# 뒤 스텝 위",
      AFTER,
    ]);

    load(yaml);
    st().reparentStep(LIST, { parentId: null, band: "top", index: 0 });
    expectOrder(st().yamlText, [LIST, "# A 꼬리", "# B 위", "name: B"]);
    st().reparentStep(ODDS, { parentId: null, band: "top", index: 0 });
    expectSynced();
    expect(ids(top())).toEqual([ODDS, LIST, AFTER]);
    expectOrder(st().yamlText, [LIST, "# B 꼬리", "# 뒤 스텝 위", AFTER]);
  });

  it("failed_edit_changes_nothing", () => {
    load(
      mixYaml(
        flowOf(
          "A",
          `${IN}- { id: "${LOOP}", name: l, type: loop, repeat: 1, do: [{ id: "${INNER}", name: i, type: http, request: { method: GET, url: /i } }] }\n`,
        ),
        `  - { id: "${id(30)}", name: 밖, type: loop, repeat: 1, do: [{ id: "${id(31)}", name: j, type: http, request: { method: GET, url: /j } }] }\n`,
      ),
    );
    st().select(id(30));
    const { doc, model, yamlText } = st();
    const text = serializeDoc(doc!);
    const expectSame = () => {
      expect(serializeDoc(st().doc!)).toBe(text);
      expect(st().model).toBe(model);
      expect(st().yamlText).toBe(yamlText);
      expect(st().yamlError).toBeNull();
      expect(st().selectedStepId).toBe(id(30));
      expect(st().flowNotice).toBeNull();
    };
    st().reparentStep(id(30), { parentId: LOOP, band: "do", index: 0 });
    expectSame();
    st().removeStep(INNER);
    expectSame();
    st().reparentStep(MIX, { parentId: MIX, band: "flow_0", index: 0 });
    expectSame();
    st().reparentStep(id(31), { parentId: MIX, band: "flow_7", index: 0 });
    expectSame();
  });

  // 별칭(`*h`)이 앵커(`&h`)보다 앞에 놓이거나 앵커가 없어지면 문서를 글자로 쓸 수 없다.
  const ANCHOR = 'headers: &h { a: "1" }';
  const withHeaders = (n: number, name: string, pad: string, headers: string) =>
    http(n, name, pad, `${pad}    ${headers}\n`);
  /** `run`이 아무것도 바꾸지 않고, 그 뒤의 편집은 그대로 먹는지. */
  const expectNothingThenWorks = (label: string, yaml: string, run: () => unknown) => {
    load(yaml);
    st().select(LIST);
    const { doc, model, yamlText } = st();
    const text = serializeDoc(doc!);
    const result = run();
    expect(result ?? null, label).toBeNull();
    expect(serializeDoc(st().doc!), label).toBe(text);
    expect(st().model, label).toBe(model);
    expect(st().yamlText, label).toBe(yamlText);
    expect(st().yamlError, label).toBeNull();
    expect(st().selectedStepId, label).toBe(LIST);
    expect(st().flowNotice, label).toBeNull();
    rename(0, "다음 편집");
    st().setName("다음 이름");
    expectSynced();
    expect(flowNames()[0], label).toBe("다음 편집");
    expect(st().model!.name, label).toBe("다음 이름");
  };

  it("an_edit_that_breaks_an_anchor_changes_nothing", () => {
    const across = mixYaml(
      flowOf("A", withHeaders(3, "a", IN, ANCHOR) + http(5, "c", IN)) +
        flowOf("B", withHeaders(4, "b", IN, "headers: *h") + http(8, "d", IN)),
    );
    expectNothingThenWorks("removeFlow", across, () => st().removeFlow(0));
    expectNothingThenWorks("moveFlow", across, () => st().moveFlow(0, 1));
    expectNothingThenWorks("removeStep", across, () => st().removeStep(LIST));
    expectNothingThenWorks("reparentStep", across, () =>
      st().reparentStep(ODDS, { parentId: null, band: "top", index: 0 }),
    );
    expectNothingThenWorks("moveStepToSection", across, () =>
      st().moveStepToSection(ODDS, "setup"),
    );

    const within = mixYaml(
      flowOf("A", withHeaders(3, "a", IN, ANCHOR) + withHeaders(4, "b", IN, "headers: *h")),
    );
    expectNothingThenWorks("moveStep", within, () => st().moveStep(ODDS, 0));

    const before = `version: 1\nname: m\nsteps:\n${withHeaders(1, "앞", "  ", ANCHOR)}${mixYaml(
      flowOf("A", withHeaders(3, "a", IN, "headers: *h")),
    )
      .split("steps:\n")
      .slice(1)
      .join("steps:\n")}`;
    expectNothingThenWorks("moveStep mix", before, () => st().moveStep(MIX, 0));
    expectNothingThenWorks("moveStep past the mix", before, () => st().moveStep(BEFORE, 1));
  });

  it("a_shape_edit_that_breaks_the_rules_in_a_flow_changes_nothing", () => {
    const req = (n: number, more = "") =>
      `{ id: "${id(n)}", name: s, type: http, request: { method: GET, url: /${n}${more} } }`;
    const cond = "cond: { left: a, op: eq, right: b }";
    const yaml = mixYaml(
      flowOf(
        "A",
        [
          req(3),
          `{ id: "${id(40)}", name: i, type: if, ${cond}, then: [{ id: "${id(41)}", name: l, type: loop, repeat: 1, do: [${req(42)}] }], elif: [{ ${cond}, then: [${req(43, ', headers: &h { a: "1" }')}] }] }`,
          `{ id: "${id(44)}", name: l, type: loop, repeat: 1, do: [{ id: "${id(45)}", name: i, type: if, ${cond}, then: [${req(46, ", headers: *h")}] }] }`,
          `{ id: "${id(47)}", name: p, type: parallel, branches: [{ name: a, steps: [${req(48)}] }] }`,
        ]
          .map((s) => `${IN}- ${s}\n`)
          .join(""),
      ),
    );
    expectNothingThenWorks("addIfInLoop", yaml, () => st().addIfInLoop(id(41), "n"));
    expectNothingThenWorks("addLoopInBranch", yaml, () =>
      st().addLoopInBranch(id(45), { kind: "then" }, "n"),
    );
    expectNothingThenWorks("removeElif", yaml, () => st().removeElif(id(40), 0));
    expectNothingThenWorks("removeBranch", yaml, () => st().removeBranch(id(47), 0));
  });

  it("removing_a_flow_keeps_the_comment_of_what_follows", () => {
    const yaml = mixYaml(
      `${flowOf("A", http(3, "a", IN))}          # A 꼬리\n      # B 위\n${flowOf("B", http(4, "b", IN))}          # B 꼬리\n`,
      `  # 뒤 스텝 위\n${http(6, "뒤", "  ")}`,
    );
    load(yaml);
    st().removeFlow(0);
    expectSynced();
    expectOrder(st().yamlText, ["# B 위", "name: B", "# B 꼬리", "# 뒤 스텝 위", AFTER]);
    st().removeFlow(0);
    expectSynced();
    expect(ids(top())).toEqual([AFTER]);
    expectOrder(st().yamlText, ["# 뒤 스텝 위", AFTER]);

    load(yaml);
    st().removeFlow(1);
    expectSynced();
    expect(flowNames()).toEqual(["A"]);
    expectOrder(st().yamlText, [LIST, "# 뒤 스텝 위", AFTER]);
  });

  it("removing_the_whole_mix_keeps_the_comment_of_what_follows", () => {
    const flows = `${flowOf("A", http(3, "a", IN))}          # A 꼬리\n      # B 위\n${flowOf("B", http(4, "b", IN))}          # B 꼬리\n`;
    load(mixYaml(flows, `  # 뒤 스텝 위\n${http(6, "뒤", "  ")}`));
    st().removeStep(MIX);
    expectSynced();
    expect(ids(top())).toEqual([AFTER]);
    expectOrder(st().yamlText, ["# 뒤 스텝 위", AFTER]);
    expect(st().yamlText).not.toContain("# B 위");

    // 주석이 없으면 뒤 스텝에 아무것도 붙지 않는다.
    load(mixYaml(flowOf("A", http(3, "a", IN)), http(6, "뒤", "  ")));
    st().removeStep(MIX);
    expectSynced();
    expect(st().yamlText).not.toContain("#");
  });

  it("only_flow_copies_the_value_the_alias_had", () => {
    load(
      mixYaml(
        flowOf(
          "A",
          withHeaders(3, "a", IN, ANCHOR) +
            withHeaders(4, "b", IN, "headers: *h") +
            withHeaders(5, "c", IN, 'headers: &h { a: "2" }'),
        ),
      ),
    );
    const made = st().addOnlyFlow(ODDS)!;
    expectSynced();
    expect(step(ODDS).request.headers).toEqual({ a: "1" });
    expect(step(made).request.headers).toEqual({ a: "1" });
  });

  it("only_flow_copies_an_alias_inside_an_aliased_value", () => {
    load(
      mixYaml(
        flowOf(
          "A",
          withHeaders(3, "a", IN, "body: { json: &o { x: &i { v: 1 }, y: *i } }") +
            withHeaders(4, "b", IN, "body: { json: *o }"),
        ),
      ),
    );
    const made = st().addOnlyFlow(ODDS)!;
    expectSynced();
    expect(step(made).request.body).toEqual({ kind: "json", value: { x: { v: 1 }, y: { v: 1 } } });
    const copy = st().yamlText.slice(st().yamlText.indexOf(made));
    expect(copy).not.toMatch(/[&*][oi]\b/);
  });

  it("renaming_a_flow_keeps_its_comments", () => {
    load(mixYaml(flowOf("A # 까닭", http(3, "a", IN))));
    expect(flowNames()).toEqual(["A"]);
    rename(0, "Q");
    expectSynced();
    expect(st().yamlText).toContain("- name: Q # 까닭\n");

    load(mixYaml(flowOf("\n          # 이름 위\n          A", http(3, "a", IN))));
    expect(flowNames()).toEqual(["A"]);
    rename(0, "Q");
    expectSynced();
    expect(flowNames()).toEqual(["Q"]);
    expect(st().yamlText).toContain("# 이름 위\n");
  });

  it("every_action_waits_while_the_yaml_is_broken", () => {
    load();
    st().setPendingYamlText("version: [");
    st().commitPendingYaml();
    expect(st().yamlError).not.toBeNull();
    const { model, yamlText } = st();
    expect(st().addMix()).toBeNull();
    expect(st().addFlow()).toBeNull();
    expect(st().addStepInFlow(0, "http")).toBeNull();
    expect(st().addOnlyFlow(BUY)).toBeNull();
    rename(0, "새 이름");
    st().moveFlow(0, 1);
    st().removeFlow(0);
    st().removeStep(LIST);
    st().reparentStep(LIST, { parentId: null, band: "top", index: 0 });
    st().moveStepToSection(LIST, "setup");
    st().dissolveMix();
    expect(st().model).toBe(model);
    expect(st().yamlText).toBe(yamlText);
    expect(st().flowNotice).toBeNull();
  });
});

describe("화면 신호", () => {
  it("select_unfolds_the_flow", () => {
    load();
    st().setFoldedFlows(["목록", "구매"]);
    st().select(MIX);
    st().select(AFTER);
    st().select(null);
    expect(st().foldedFlows).toEqual(["목록", "구매"]);
    st().select(BUY);
    expect(st().selectedStepId).toBe(BUY);
    expect(st().foldedFlows).toEqual(["목록"]);

    rename(0, "보기");
    expect(st().foldedFlows).toEqual(["보기"]);
    st().moveFlow(0, 1);
    expect(st().foldedFlows).toEqual(["보기"]);
    st().removeFlow(1);
    expect(flowNames()).toEqual(["구매"]);
    expect(st().foldedFlows).toEqual([]);

    load();
    st().setFoldedFlows(["목록", "구매"]);
    st().setPendingYamlText(st().yamlText.replace("name: 구매\n", "name: 다른 이름\n"));
    st().commitPendingYaml();
    expect(flowNames()).toEqual(["목록", "다른 이름"]);
    expect(st().foldedFlows).toEqual(["목록"]);
  });

  it("flow_focus_on_a_name_selects_the_mix", () => {
    load();
    st().select(BUY);
    st().requestFlowFocus({ kind: "afterDelete" });
    expect(st().flowFocus).toEqual({ kind: "afterDelete" });
    expect(st().selectedStepId).toBe(BUY);
    st().requestFlowFocus({ kind: "name", index: 1 });
    expect(st().flowFocus).toEqual({ kind: "name", index: 1 });
    expect(st().selectedStepId).toBe(MIX);
    st().requestFlowFocus(null);
    expect(st().flowFocus).toBeNull();
    expect(st().selectedStepId).toBe(MIX);
  });

  it("loading_clears_the_signals", () => {
    load();
    st().addOnlyFlow(BUY);
    st().setFoldedFlows(["목록"]);
    st().requestFlowFocus({ kind: "name", index: 0 });
    expect(st().flowNotice).not.toBeNull();
    load();
    expect([st().flowNotice, st().flowFocus, st().foldedFlows]).toEqual([null, null, []]);
  });
});
