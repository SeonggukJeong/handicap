import { describe, expect, it } from "vitest";
import { nearestByHeader } from "../../components/scenario/FlowOutline";
import {
  SETUP_BAND,
  SETUP_DROP_ID,
  dropId,
  legalTargetBands,
  mixDropItems,
  mixDropTarget,
  parseMixPart,
} from "../dropRules";
import { findMix, setupSteps, type Step } from "../model";
import { resolveDrop } from "../reorder";
import { useScenarioEditor } from "../store";

const id = (n: number) => `01HX${String(n).padStart(22, "0")}`;

const http = (n: number) =>
  `{ id: "${id(n)}", name: s${n}, type: http, request: { method: GET, url: /${n} } }`;
const loop = (n: number, ...body: string[]) =>
  `{ id: "${id(n)}", name: s${n}, type: loop, repeat: 2, do: [${body.join(", ")}] }`;
const cond = (n: number, then: string[], orElse: string[] = []) =>
  `{ id: "${id(n)}", name: s${n}, type: if, cond: { left: "1", op: eq, right: "1" }, ` +
  `then: [${then.join(", ")}], else: [${orElse.join(", ")}] }`;
const par = (n: number, ...body: string[]) =>
  `{ id: "${id(n)}", name: s${n}, type: parallel, branches: [{ name: a, steps: [${body.join(", ")}] }] }`;
const mixOf = (n: number, flows: string[][]) =>
  `{ id: "${id(n)}", name: s${n}, type: mix, flows: [${flows
    .map((steps, i) => `{ name: f${i + 1}, steps: [${steps.join(", ")}] }`)
    .join(", ")}] }`;

const st = () => useScenarioEditor.getState();
function load(steps: string[], setup: string[] = []) {
  const setupBlock =
    setup.length === 0 ? "" : `setup:\n  steps:\n${setup.map((s) => `    - ${s}\n`).join("")}`;
  st().loadFromString(
    `version: 1\nname: m\n${setupBlock}steps:\n${steps.map((s) => `  - ${s}\n`).join("")}`,
  );
  expect(st().yamlError).toBeNull();
  const model = st().model!;
  return { steps: model.steps, setup: setupSteps(model) };
}
const ids = (list: ReadonlyArray<Step>) => list.map((s) => s.id);
const flowsOfMix = () => findMix(st().model!.steps)!.flows.map((f) => ids(f.steps));

/** 화면(`FlowOutline`의 `handleDragEnd`)이 하는 것과 같은 순서로 놓는다. */
function drop(activeId: string, overId: string, half: "above" | "below" | null) {
  const model = st().model!;
  const res = resolveDrop(model.steps, activeId, overId, half, setupSteps(model));
  if (res?.kind === "move") st().moveStep(res.stepId, res.toIndex);
  else if (res?.kind === "reparent") st().reparentStep(res.stepId, res.target);
}

// 맨 위: 1 http · 2 loop(http) · 3 if(http) · 4 loop(if) · 6 if(loop) · 8 parallel · 20 mix.
// 흐름 0: 21 http · 22 loop(if 23, http) · 흐름 1: 26 if(then loop 27, else http) · 29 parallel.
const KINDS = [
  http(1),
  loop(2, http(12)),
  cond(3, [http(13)]),
  loop(4, cond(5, [http(15)])),
  cond(6, [loop(7, http(17))]),
  par(8, http(18)),
  mixOf(20, [
    [http(21), loop(22, cond(23, [http(24)]), http(25))],
    [cond(26, [loop(27, http(28))], [http(31)]), par(29, http(30))],
  ]),
];
const SETUP = [http(40)];
const MIX = id(20);
const FLOW_BANDS = [`${MIX}:flow_0`, `${MIX}:flow_1`];

const legal = (activeId: string) => {
  const { steps, setup } = load(KINDS, SETUP);
  return legalTargetBands(steps, activeId, setup);
};

describe("흐름 밴드", () => {
  it.each([
    ["http", id(1)],
    ["loop(안에 if)", id(4)],
    ["if(안에 loop)", id(6)],
    ["parallel", id(8)],
  ])("flow_bands_accept_top_level_kinds: %s", (_kind, activeId) => {
    const got = legal(activeId);
    for (const band of FLOW_BANDS) expect(got.has(band)).toBe(true);
  });

  it("flow_bands_accept_top_level_kinds: mix는 맨 위 말고 어디에도 못 놓는다", () => {
    expect([...legal(MIX)]).toEqual(["top"]);
  });

  it("containers_in_a_flow_act_like_top", () => {
    const flowLoop = `${id(22)}:do`;
    const flowIf = [`${id(26)}:then`, `${id(26)}:else`];
    // http만 든 if·loop는 흐름 바로 아래 loop·if 안으로 들어간다
    expect(legal(id(3)).has(flowLoop)).toBe(true);
    for (const band of flowIf) expect(legal(id(2)).has(band)).toBe(true);
    // 컨테이너를 품은 것은 못 들어간다
    expect(legal(id(6)).has(flowLoop)).toBe(false);
    // 한 단계 더 안쪽은 http만
    const deepIf = `${id(23)}:then`;
    const deepLoop = `${id(27)}:do`;
    expect(legal(id(2)).has(deepIf)).toBe(false);
    expect(legal(id(3)).has(deepLoop)).toBe(false);
    expect(legal(id(1)).has(deepIf)).toBe(true);
    expect(legal(id(1)).has(deepLoop)).toBe(true);
  });

  it("흐름 안 컨테이너를 끌 때도 맨 위와 같은 규칙이다", () => {
    const got = legal(id(29));
    expect(got).toEqual(new Set(["top", ...FLOW_BANDS]));
    expect(legal(id(22)).has(`${id(22)}:do`)).toBe(false); // 자기 안
    expect(legal(id(21)).has(`${id(8)}:branch_0`)).toBe(true);
  });

  it("a_lone_step_may_leave_its_flow", () => {
    const { steps, setup } = load(
      [mixOf(20, [[http(21)], [loop(22, http(23))]]), cond(3, [http(13)]), par(8, http(18))],
      SETUP,
    );
    const one = legalTargetBands(steps, id(21), setup);
    expect(one.has("top")).toBe(true);
    expect(one.has(`${MIX}:flow_1`)).toBe(true);
    expect(one.has("setup")).toBe(true);
    const lonelyLoop = legalTargetBands(steps, id(22), setup);
    expect(lonelyLoop.has("top")).toBe(true);
    expect(lonelyLoop.has(`${MIX}:flow_0`)).toBe(true);
    expect(lonelyLoop.has("setup")).toBe(false);
    // loop·if·분기의 하나뿐인 스텝은 자기 밴드만
    expect([...legalTargetBands(steps, id(23), setup)]).toEqual([`${id(22)}:do`]);
    expect([...legalTargetBands(steps, id(13), setup)]).toEqual([`${id(3)}:then`]);
    expect([...legalTargetBands(steps, id(18), setup)]).toEqual([`${id(8)}:branch_0`]);
  });
});

describe("접힌 흐름 머리에 놓기", () => {
  const flows = [
    mixOf(20, [
      [http(21), http(22)],
      [http(23), http(24)],
    ]),
    cond(3, [http(13)]),
  ];
  const flow1 = dropId({ parentId: MIX, band: "flow_1" });
  const indexOf = (activeId: string, overId: string) => {
    const { steps, setup } = load([http(1), ...flows]);
    const res = resolveDrop(steps, activeId, overId, null, setup);
    return res?.kind === "reparent" ? res.target.index : null;
  };

  it("folded_flow_header_appends", () => {
    expect(indexOf(id(1), flow1)).toBe(2);
    drop(id(1), flow1, null);
    expect(flowsOfMix()[1]).toEqual([id(23), id(24), id(1)]);
  });

  it("자기 흐름의 머리에 놓으면 그 흐름 끝으로 간다", () => {
    load(flows);
    drop(id(23), flow1, null);
    expect(flowsOfMix()[1]).toEqual([id(24), id(23)]);
  });

  it("빈 else·빈 준비는 0이다", () => {
    expect(indexOf(id(1), dropId({ parentId: id(3), band: "else" }))).toBe(0);
    expect(indexOf(id(1), SETUP_DROP_ID)).toBe(0);
    expect(dropId(SETUP_BAND)).toBe(SETUP_DROP_ID);
  });
});

describe("흐름 나누기 카드의 두 자리", () => {
  it("mix_has_a_head_and_a_foot_target", () => {
    const card = mixDropItems(MIX, 100, 600, 44);
    expect(card.map((i) => i.id)).toEqual([`${MIX}#head`, `${MIX}#foot`]);
    const lastFlowStep = { id: id(23), top: 620, height: 36, isContainer: false };
    const at = (y: number) => nearestByHeader([...card, lastFlowStep], y, 44);
    expect(at(690)).toBe(`${MIX}#foot`);
    expect(at(640)).toBe(id(23));
    expect(at(110)).toBe(`${MIX}#head`);
  });

  it("자리 id를 되읽고, 행 id와 놓을 자리 id는 아니다", () => {
    expect(parseMixPart(`${MIX}#head`)).toEqual({ mixId: MIX, part: "head" });
    expect(parseMixPart(`${MIX}#foot`)).toEqual({ mixId: MIX, part: "foot" });
    expect(parseMixPart(MIX)).toBeNull();
    expect(parseMixPart(dropId({ parentId: MIX, band: "flow_0" }))).toBeNull();
  });

  it("끄는 것이 흐름 나누기 자신이면 자기를 가리킨다", () => {
    const { steps } = load([http(8), mixOf(20, [[http(21)]])]);
    expect(mixDropTarget(steps, MIX, { mixId: MIX, part: "head" }).overId).toBe(MIX);
    expect(mixDropTarget(steps, MIX, { mixId: MIX, part: "foot" }).overId).toBe(MIX);
  });

  const s8 = id(8);
  const s9 = id(9);
  const s14 = id(14);
  const s15 = id(15);
  const around = [http(8), http(9), mixOf(20, [[http(21), http(22)]]), http(14), http(15)];
  const dropOnPart = (activeId: string, part: "head" | "foot") => {
    const { steps } = load(around);
    const target = mixDropTarget(steps, activeId, { mixId: MIX, part });
    expect(target.half).toBe(part === "head" ? "above" : "below");
    drop(activeId, target.overId, target.half);
    const order = ids(st().model!.steps);
    expect(order.indexOf(activeId)).toBe(order.indexOf(MIX) + (part === "head" ? -1 : 1));
    return order;
  };

  it.each([
    [s8, "head", [s9, s8, MIX, s14, s15]],
    [s9, "head", [s8, s9, MIX, s14, s15]],
    [s14, "head", [s8, s9, s14, MIX, s15]],
    [s15, "head", [s8, s9, s15, MIX, s14]],
    [s8, "foot", [s9, MIX, s8, s14, s15]],
    [s9, "foot", [s8, MIX, s9, s14, s15]],
    [s14, "foot", [s8, s9, MIX, s14, s15]],
    [s15, "foot", [s8, s9, MIX, s15, s14]],
  ] as const)("drops_land_right_beside_the_mix: %s %s", (activeId, part, expected) => {
    expect(dropOnPart(activeId, part)).toEqual(expected);
  });

  it.each([
    ["head", [s8, id(40), MIX]],
    ["foot", [s8, MIX, id(40)]],
  ] as const)("drops_land_right_beside_the_mix: 준비 스텝 %s", (part, expected) => {
    const { steps } = load([http(8), mixOf(20, [[http(21)]])], [http(40)]);
    const target = mixDropTarget(steps, id(40), { mixId: MIX, part });
    drop(id(40), target.overId, target.half);
    expect(ids(st().model!.steps)).toEqual(expected);
    expect(setupSteps(st().model!)).toEqual([]);
  });

  it.each([
    ["head", [s8, s9, id(21), MIX, s14, s15]],
    ["foot", [s8, s9, MIX, id(21), s14, s15]],
  ] as const)("drops_land_right_beside_the_mix: 흐름 안 스텝 %s", (part, expected) => {
    expect(dropOnPart(id(21), part)).toEqual(expected);
    expect(flowsOfMix()).toEqual([[id(22)]]);
  });
});
