import { beforeEach, describe, expect, it } from "vitest";
import { ko } from "../../i18n/ko";
import { loopJudgeMeta } from "../loopJudgeMeta";
import {
  findStepById,
  flattenHttpSteps,
  isInMix,
  isOnlyInRequiredList,
  findMix,
  scenarioHasLoop,
  scenarioHasThink,
  type Scenario,
} from "../model";
import { collectProblems, formatGateMessages } from "../problems";
import {
  buildVarRefIndex,
  flatExtractNames,
  namespacedProducerIndex,
  parallelVarIdentities,
  undefinedVarRefs,
} from "../scanVars";
import { useScenarioEditor } from "../store";
import { buildThinkRows } from "../thinkTime";
import { fingerprintHash } from "../trustPrefs";
import { parseScenarioDoc, prepareTemplateInsertion } from "../yamlDoc";

const id = (c: string) => `01HX000000000000000000000${c}`;
const BEFORE = id("1");
const MIX = id("2");
const LIST = id("3");
const ODDS = id("4");
const LOOP = id("5");
const BUY = id("6");
const PAR = id("7");
const PA = id("8");
const PB = id("9");
const AFTER = id("A");

const MIX_BLOCK = `  - id: "${MIX}"
    name: 하는 일
    type: mix
    flows:
      # 흐름 안 주석
      - name: 목록 보기
        steps:
          - id: "${LIST}"
            name: 목록
            type: http
            request:
              method: GET
              url: /list
      - name: 구매
        steps:
          - id: "${ODDS}"
            name: 배당률
            type: http
            request:
              method: GET
              url: /odds
            extract:
              - var: token
                from: status
          - id: "${LOOP}"
            name: 재시도
            type: loop
            repeat: 2
            while:
              left: "{{token}}"
              op: eq
              right: x
            do:
              - id: "${BUY}"
                name: 구매하기
                type: http
                request:
                  method: GET
                  url: /buy?t={{token}}
          - id: "${PAR}"
            name: 함께
            type: parallel
            branches:
              - name: a
                steps:
                  - id: "${PA}"
                    name: pa
                    type: http
                    request:
                      method: GET
                      url: /pa
                    extract:
                      - var: x
                        from: status
              - name: b
                steps:
                  - id: "${PB}"
                    name: pb
                    type: http
                    request:
                      method: GET
                      url: /pb
`;

const YAML = `version: 1
name: m
cookie_jar: auto
variables: {}
steps:
  - id: "${BEFORE}"
    name: 앞
    type: http
    request:
      method: GET
      url: /before
${MIX_BLOCK}  - id: "${AFTER}"
    name: 뒤
    type: http
    request:
      method: GET
      url: /after?v={{a.x}}
`;

function model(yaml = YAML): Scenario {
  const r = parseScenarioDoc(yaml);
  if ("error" in r) throw new Error(r.error);
  return r.model;
}
const st = () => useScenarioEditor.getState();
const text = () => st().yamlText;
const load = (yaml = YAML) => {
  st().loadFromString(yaml);
  expect(st().yamlError).toBeNull();
};

beforeEach(() => useScenarioEditor.setState(useScenarioEditor.getInitialState()));

describe("mix model", () => {
  it("parse_and_serialize_keep_text", () => {
    load();
    st().setStepField(BEFORE, ["name"], "앞 수정");
    expect(st().yamlError).toBeNull();
    expect(text()).toContain("앞 수정");
    expect(text()).toContain(MIX_BLOCK);
    expect(findMix(st().model!.steps)?.flows.map((f) => f.name)).toEqual(["목록 보기", "구매"]);
  });

  it("edit_inside_flow_reaches_yaml", () => {
    load();
    st().setStepField(BUY, ["request", "url"], "/purchase?t={{token}}");
    expect(text()).toContain("/purchase?t={{token}}");
    expect(text()).not.toContain("/buy?");

    st().setStepsThinkTime([BUY], { min_ms: 11, max_ms: 22 });
    expect(text()).toContain("min_ms: 11");

    expect(st().renameVariable("token", "ticket")).toBeNull();
    expect(text()).toContain("var: ticket");
    expect(text()).toContain("/purchase?t={{ticket}}");
    expect(text()).not.toContain("{{token}}");
    expect(text()).not.toContain("var: token");

    expect(st().renameParallelVar("a", "x", "y")).toBeNull();
    expect(text()).toContain("var: y");
    expect(text()).toContain("/after?v={{a.y}}");
    expect(text()).not.toContain("var: x");
  });

  const flow = (name: string, stepId: string) =>
    `      - name: ${JSON.stringify(name)}
        steps:
          - { id: "${stepId}", name: s, type: http, request: { method: GET, url: /s } }
`;
  const nthId = (i: number) => `01HY${String(i).padStart(22, "0")}`;
  const mixStep = (flows: string, stepId = MIX, extra = "") =>
    `  - id: "${stepId}"
    name: m
    type: mix
${extra}    flows:
${flows}`;
  const doc = (steps: string) => `version: 1\nname: m\nsteps:\n${steps}`;
  const errorsOf = (yaml: string): string[] => {
    const r = parseScenarioDoc(yaml);
    if (!("error" in r)) throw new Error("expected an error");
    return formatGateMessages(r.error);
  };

  it("rejects", () => {
    const R = ko.editor;
    const many = (n: number) =>
      Array.from({ length: n }, (_, i) => flow(`f${i}`, nthId(i))).join("");
    expect("model" in parseScenarioDoc(doc(mixStep(many(50))))).toBe(true);
    expect("model" in parseScenarioDoc(doc(mixStep(flow("가".repeat(100), nthId(1)))))).toBe(true);
    const inner = `{ id: "${nthId(90)}", name: in, type: mix, flows: [{ name: z, steps: [{ id: "${nthId(91)}", name: s, type: http, request: { method: GET, url: /s } }] }] }`;
    const cases: Array<[string, string, string]> = [
      ["0개", doc(mixStep("      []\n")), R.mixReasonFlowCount],
      ["51개", doc(mixStep(many(51))), R.mixReasonFlowCount],
      ["공백 이름", doc(mixStep(flow("  　", nthId(1)))), R.mixReasonNameEmpty(1)],
      ["101자", doc(mixStep(flow("가".repeat(101), nthId(1)))), R.mixReasonNameLong(1)],
      ["방향 제어", doc(mixStep(flow("a‮b", nthId(1)))), R.mixReasonNameForbidden(1)],
      [
        "같은 이름",
        doc(mixStep(flow("a", nthId(1)) + flow("b", nthId(2)) + flow("a", nthId(3)))),
        R.mixReasonNameDup(1, 3),
      ],
      ["빈 steps", doc(mixStep("      - { name: a, steps: [] }\n")), R.mixReasonNoSteps(1)],
      [
        "loop 안",
        doc(`  - { id: "${nthId(5)}", name: l, type: loop, repeat: 1, do: [${inner}] }\n`),
        R.mixReasonNotTop,
      ],
      ["흐름 안", doc(mixStep(`      - { name: a, steps: [${inner}] }\n`)), R.mixReasonNotTop],
      [
        "if 가지 바로 안",
        doc(
          `  - { id: "${nthId(5)}", name: i, type: if, cond: { left: a, op: eq, right: b }, then: [${inner}] }\n`,
        ),
        R.mixReasonNotTop,
      ],
      [
        "준비 스텝",
        `version: 1\nname: m\nsetup:\n  steps:\n    - ${inner}\nsteps: []\n`,
        R.mixReasonNotTop,
      ],
      [
        "동시 분기 안",
        doc(
          `  - { id: "${nthId(5)}", name: p, type: parallel, branches: [{ name: a, steps: [${inner}] }] }\n`,
        ),
        R.mixReasonNotTop,
      ],
      [
        "맨 위 둘",
        doc(mixStep(flow("a", nthId(1))) + mixStep(flow("b", nthId(2)), nthId(6))),
        R.mixReasonOnlyOne,
      ],
    ];
    for (const [label, yaml, reason] of cases) {
      const msgs = errorsOf(yaml);
      expect(msgs.join(" | "), label).toContain(reason);
      expect(msgs.join(" | "), label).not.toMatch(/\bflow\b|\brequired\b|\bmix:/i);
    }
  });

  it("name length counts code points", () => {
    const emoji = (n: number) => doc(mixStep(flow("😀".repeat(n), nthId(1))));
    expect("model" in parseScenarioDoc(emoji(100))).toBe(true);
    expect(errorsOf(emoji(101)).join()).toContain(ko.editor.mixReasonNameLong(1));
  });

  it("misplaced mix reports only the reason", () => {
    const inner = `{ id: "${nthId(90)}", name: in, type: mix, flows: [{ name: z, steps: [{ id: "${nthId(91)}", name: s, type: http, request: { method: GET, url: /s } }] }] }`;
    const places: Array<[string, string, string]> = [
      [
        "동시 분기 안",
        doc(
          `  - { id: "${nthId(5)}", name: p, type: parallel, branches: [{ name: a, steps: [${inner}] }] }\n`,
        ),
        "steps.0.branches.0.steps.0.type",
      ],
      [
        "준비 스텝",
        `version: 1\nname: m\nsetup:\n  steps:\n    - ${inner}\nsteps: []\n`,
        "setup.steps.0.type",
      ],
      [
        "loop 안 if의 가지",
        doc(
          `  - { id: "${nthId(5)}", name: l, type: loop, repeat: 1, do: [{ id: "${nthId(6)}", name: i, type: if, cond: { left: a, op: eq, right: b }, then: [${inner}] }] }\n`,
        ),
        "steps.0.do.0.then.0.type",
      ],
    ];
    for (const [label, yaml, path] of places) {
      expect(errorsOf(yaml), label).toEqual([ko.editor.gateMix(path, ko.editor.mixReasonNotTop)]);
    }
  });

  it("misplaced mix keeps other steps' errors", () => {
    const inner = `{ id: "${nthId(90)}", name: in, type: mix, flows: [] }`;
    const msgs = errorsOf(
      doc(
        `  - { id: "${nthId(5)}", name: p, type: parallel, branches: [{ name: a, steps: [${inner}] }] }\n  - { id: "${nthId(7)}", name: bad, type: http }\n`,
      ),
    );
    expect(msgs).toContain(ko.editor.gateRequired("steps.1.request"));
    expect(msgs).toHaveLength(2);
  });

  it("value edit and rename keep flow comments and reach both flows", () => {
    load(YAML.replace("url: /list\n", "url: /list?t={{token}}\n"));
    st().setStepField(BUY, ["request", "url"], "/purchase?t={{token}}");
    expect(st().renameVariable("token", "ticket")).toBeNull();
    expect(text()).toContain("url: /list?t={{ticket}}");
    expect(text()).toContain("url: /purchase?t={{ticket}}");
    expect(text()).toContain("# 흐름 안 주석");
  });

  it("rejects unknown keys on the step and on a flow", () => {
    expect(errorsOf(doc(mixStep(flow("a", nthId(1)), MIX, "    bogus: 1\n"))).join()).toContain(
      "bogus",
    );
    expect(
      errorsOf(
        doc(
          mixStep(
            `      - { name: a, extra: 1, steps: [{ id: "${nthId(1)}", name: s, type: http, request: { method: GET, url: /s } }] }\n`,
          ),
        ),
      ).join(),
    ).toContain("extra");
  });

  it("rules_inside_flows", () => {
    const noRepeat = YAML.replace(
      `            repeat: 2
            while:
              left: "{{token}}"
              op: eq
              right: x
`,
      "",
    );
    expect(errorsOf(noRepeat).join()).toContain(
      ko.editor.gateLoopRepeatRequired("steps.1.flows.1.steps.1.repeat"),
    );
    const dup = YAML.replace("- name: b\n", "- name: a\n");
    expect(errorsOf(dup).join()).toContain(
      ko.editor.gateDuplicateBranch("steps.1.flows.1.steps.2.branches.1.name", "a"),
    );
  });

  it("walkers_see_flows", () => {
    const m = model();
    expect(flattenHttpSteps(m.steps).map((s) => s.id)).toEqual([
      BEFORE,
      LIST,
      ODDS,
      BUY,
      PA,
      PB,
      AFTER,
    ]);
    expect(findStepById(m.steps, BUY)?.name).toBe("구매하기");
    expect([MIX, LIST, LOOP, BUY, PA].every((x) => isInMix(m.steps, x))).toBe(true);
    expect([BEFORE, AFTER, "nope"].some((x) => isInMix(m.steps, x))).toBe(false);
    expect(scenarioHasLoop(m.steps)).toBe(true);
    expect(scenarioHasThink(m)).toBe(false);
    expect(
      scenarioHasThink(
        model(
          YAML.replace(
            "url: /list\n",
            "url: /list\n            think_time: { min_ms: 1, max_ms: 2 }\n",
          ),
        ),
      ),
    ).toBe(true);

    expect(buildVarRefIndex(m).get("token")).toEqual([BUY, LOOP]);
    expect([...flatExtractNames(m)]).toEqual(["token"]);
    expect([...namespacedProducerIndex(m).keys()]).toEqual(["a.x"]);
    expect(parallelVarIdentities(m).map((p) => [p.display, p.namespacedRefIds])).toEqual([
      ["a.x", [AFTER]],
    ]);
    expect([...undefinedVarRefs(m).keys()]).toEqual([]);
    const typo = undefinedVarRefs(model(YAML.replace("/buy?t={{token}}", "/buy?t={{tokne}}")));
    expect(typo.get("tokne")?.stepIds).toEqual([BUY]);
    const bare = undefinedVarRefs(model(YAML.replace("/after?v={{a.x}}", "/after?v={{x}}")));
    expect(bare.get("x")?.candidates).toEqual(["a"]);

    const dup = collectProblems(m.steps, null, [{ ...flattenHttpSteps(m.steps)[1], name: "준비" }]);
    expect(dup).toContainEqual({ kind: "plain", message: ko.editor.problemDuplicateStepId(LIST) });
    expect(Object.keys(loopJudgeMeta(m))).toEqual([LOOP]);
    expect(fingerprintHash(model(YAML.replace("url: /list", "url: /list2")))).not.toBe(
      fingerprintHash(m),
    );
    expect(buildThinkRows(m).map((r) => r.stepId)).toEqual([
      BEFORE,
      LIST,
      ODDS,
      BUY,
      PA,
      PB,
      AFTER,
    ]);
    expect(buildThinkRows(m)[1].path).toBe("하는 일·목록 보기");
  });

  it("isOnlyInRequiredList: 비울 수 없는 목록에 하나 남은 스텝만", () => {
    const only = (yaml: string, stepId: string) => isOnlyInRequiredList(model(yaml).steps, stepId);
    // 반복 안·분기 안 하나는 맞고, 맨 위와 흐름 바로 아래는 아니다(흐름은 비면 함께 없어진다).
    for (const x of [BUY, PA, PB]) expect(only(YAML, x), x).toBe(true);
    for (const x of [BEFORE, MIX, LIST, LOOP, AFTER, "nope"]) expect(only(YAML, x), x).toBe(false);

    const s = (n: number) =>
      `{ id: "${nthId(n)}", name: s, type: http, request: { method: GET, url: /s } }`;
    const cond = "{ left: a, op: eq, right: b }";
    const y = doc(
      `  - { id: "${nthId(1)}", name: i, type: if, cond: ${cond}, then: [${s(2)}], elif: [{ cond: ${cond}, then: [${s(3)}] }], else: [{ id: "${nthId(4)}", name: l, type: loop, repeat: 1, do: [${s(5)}] }] }\n` +
        `  - { id: "${nthId(6)}", name: l, type: loop, repeat: 1, do: [${s(7)}, ${s(8)}] }\n`,
    );
    for (const n of [2, 3, 5]) expect(only(y, nthId(n)), String(n)).toBe(true);
    // 거짓 가지는 비울 수 있고, 둘이 있으면 하나를 지울 수 있다.
    for (const n of [1, 4, 6, 7, 8]) expect(only(y, nthId(n)), String(n)).toBe(false);
  });

  it("loop inside an if only also counts as a loop", () => {
    const y = doc(
      `  - { id: "${nthId(1)}", name: i, type: if, cond: { left: a, op: eq, right: b }, then: [{ id: "${nthId(2)}", name: l, type: loop, repeat: 2, do: [{ id: "${nthId(3)}", name: s, type: http, request: { method: GET, url: /s } }] }] }\n`,
    );
    expect(scenarioHasLoop(model(y).steps)).toBe(true);
  });

  it("reissue_ids_inside_flows", () => {
    let n = 0;
    const r = prepareTemplateInsertion(
      MIX_BLOCK.replace(/^ {2}/gm, ""),
      () => `01HZ${String(n++).padStart(22, "0")}`,
    );
    if (!r.ok) throw new Error(r.error);
    for (const old of [MIX, LIST, ODDS, LOOP, BUY, PAR, PA, PB]) {
      expect(r.preparedYaml).not.toContain(old);
    }
    expect(n).toBe(8);
  });
});
