import { describe, expect, it } from "vitest";
import {
  flowNameIssue,
  isUntouchedRequest,
  onlyFlowName,
  settleFlowNames,
  uniqueFlowName,
} from "../flows";
import { flowIndexOf, isTopPlace, type HttpStep, type Step } from "../model";
import { formatGateMessages } from "../problems";
import { parseScenarioDoc } from "../yamlDoc";

const id = (n: number) => `01HX${String(n).padStart(22, "0")}`;
const cp = (s: string) => [...s].length;
const named = (...names: string[]) => names.map((name, index) => ({ index, name }));

const request = (over: Partial<HttpStep> = {}): HttpStep => ({
  id: id(1),
  name: "새 요청",
  type: "http",
  request: { method: "GET", url: "", headers: {} },
  assert: [],
  extract: [],
  ...over,
});

describe("흐름 이름", () => {
  it("name_rules_match_the_parser", () => {
    for (const blank of ["", "  ", "\u3000"]) {
      expect(flowNameIssue([], blank), JSON.stringify(blank)).toEqual({ kind: "empty" });
    }
    expect(flowNameIssue([], "가".repeat(100))).toBeNull();
    expect(flowNameIssue([], "가".repeat(101))).toEqual({ kind: "long" });
    expect(flowNameIssue([], "😀".repeat(100))).toBeNull();
    expect(flowNameIssue([], "a\u202eb")).toEqual({ kind: "forbidden" });
    expect(flowNameIssue(named("목록", "구매"), "구매")).toEqual({ kind: "dup", other: 1 });
    expect(flowNameIssue([{ index: 4, name: "구매" }], "구매")).toEqual({ kind: "dup", other: 4 });
    expect(flowNameIssue(named("목록"), "구매")).toBeNull();
    expect(flowNameIssue([], "구매")).toBeNull();
  });

  it("parser_reports_a_duplicate_once", () => {
    const flow = (n: number) =>
      `{ name: A, steps: [{ id: "${id(n)}", name: s, type: http, request: { method: GET, url: /s } }] }`;
    const r = parseScenarioDoc(
      `version: 1\nname: m\nsteps:\n  - { id: "${id(9)}", name: m, type: mix, flows: [${flow(1)}, ${flow(2)}] }\n`,
    );
    if (!("error" in r)) throw new Error("expected an error");
    const msgs = formatGateMessages(r.error);
    expect(msgs).toHaveLength(1);
    expect(msgs[0]).toContain("1번째와 2번째");
  });

  it("unique_flow_name_adds_a_number", () => {
    expect(uniqueFlowName([], "흐름 3")).toBe("흐름 3");
    expect(uniqueFlowName(["흐름 3"], "흐름 3")).toBe("흐름 3 2");
    expect(uniqueFlowName(["흐름 3", "흐름 3 2"], "흐름 3")).toBe("흐름 3 3");
  });

  it("settled_names_are_the_wanted_ones_that_fit_together", () => {
    const settle = (saved: string[], wanted: Record<number, string>) =>
      settleFlowNames(
        saved,
        Object.entries(wanted).map(([index, name]) => ({ index: Number(index), name })),
      );
    expect(settle(["A", "B"], {})).toEqual(["A", "B"]);
    expect(settle(["A", "B"], { 0: "B" })).toEqual(["A", "B"]);
    expect(settle(["A", "B"], { 0: "B", 1: "C" })).toEqual(["B", "C"]);
    expect(settle(["A", "B"], { 0: "B", 1: "A" })).toEqual(["B", "A"]);
    expect(settle(["A", "B", "C"], { 0: "B", 1: "C", 2: "A" })).toEqual(["B", "C", "A"]);
    // 둘이 같은 이름을 바라면 앞 흐름이 가진다.
    expect(settle(["A", "B"], { 0: "X", 1: "X" })).toEqual(["X", "B"]);
    // 가운데가 잘못된 이름이면 그 이름을 기다리던 앞도 그대로다.
    expect(settle(["A", "B", "C"], { 0: "B", 1: "", 2: "D" })).toEqual(["A", "B", "D"]);
    expect(settle(["A", "B", "C"], { 0: "B", 1: "C" })).toEqual(["A", "B", "C"]);
    expect(settle(["A"], { 3: "X" })).toEqual(["A"]);
  });

  it("only_flow_name_fits_the_rules", () => {
    const long = "가".repeat(100);
    const first = onlyFlowName([], long);
    const second = onlyFlowName([first], long);
    expect(onlyFlowName([], "구매하기")).toBe("구매하기만");
    expect(onlyFlowName(["구매하기만"], "구매하기")).toBe("구매하기만 2");
    expect(cp(first)).toBe(100);
    expect(first.endsWith("만")).toBe(true);
    expect(cp(second)).toBeLessThanOrEqual(100);
    expect(second).not.toBe(first);
    expect(onlyFlowName(["A", "B"], "\u0007\u202e")).toBe("흐름 3");
    expect(onlyFlowName(["A", "흐름 3"], "\u0007")).toBe("흐름 3 2");
    expect(onlyFlowName([], "구\u0007매")).toBe("구매만");

    const cases: Array<[string[], string]> = [
      [[], "구매하기"],
      [["구매하기만"], "구매하기"],
      [[], long],
      [[first], long],
      [[first, second], long],
      [[], "😀".repeat(120)],
      [["A"], "\u0007"],
      [[], "   "],
    ];
    for (const [taken, step] of cases) {
      const name = onlyFlowName(taken, step);
      expect(flowNameIssue(named(...taken), name), name).toBeNull();
    }
  });
});

describe("손대지 않은 요청", () => {
  it("untouched_request_is_exact", () => {
    expect(isUntouchedRequest(request())).toBe(true);
    const req = (over: Partial<HttpStep["request"]>) =>
      request({ request: { method: "GET", url: "", headers: {}, ...over } });
    const touched: Array<[string, Step]> = [
      ["이름", request({ name: "새 요청 2" })],
      ["메서드", req({ method: "POST" })],
      ["URL", req({ url: "/" })],
      ["헤더", req({ headers: { a: "b" } })],
      ["본문", req({ body: { kind: "raw", value: "" } })],
      ["끈 헤더", req({ disabled: { headers: { a: "b" } } })],
      ["끈 폼 줄", req({ disabled: { form: { a: "b" } } })],
      ["검사", request({ assert: [{ kind: "status", codes: [200] }] })],
      ["추출", request({ extract: [{ var: "v", from: "status" }] })],
      ["think_time", request({ think_time: { min_ms: 0, max_ms: 0 } })],
      ["timeout_seconds", request({ timeout_seconds: 5 })],
      ["response_charset", request({ response_charset: "utf-8" })],
      ["failure_fields", request({ failure_fields: { code: "$.code" } })],
      ["loop", { id: id(2), name: "새 요청", type: "loop", repeat: 1, do: [request()] }],
    ];
    for (const [label, step] of touched) expect(isUntouchedRequest(step), label).toBe(false);
  });
});

describe("흐름 안 자리", () => {
  const steps: Step[] = [
    request({ id: id(1) }),
    {
      id: id(2),
      name: "m",
      type: "mix",
      flows: [
        { name: "A", steps: [request({ id: id(3) })] },
        {
          name: "B",
          steps: [{ id: id(4), name: "l", type: "loop", repeat: 1, do: [request({ id: id(5) })] }],
        },
      ],
    },
  ];

  it("top_place_is_the_top_or_right_under_a_flow", () => {
    for (const n of [1, 2, 3, 4]) expect(isTopPlace(steps, id(n)), String(n)).toBe(true);
    expect(isTopPlace(steps, id(5))).toBe(false);
    expect(isTopPlace(steps, id(9))).toBe(false);
  });

  it("flow_index_is_found_at_any_depth", () => {
    expect(flowIndexOf(steps, id(3))).toBe(0);
    expect(flowIndexOf(steps, id(4))).toBe(1);
    expect(flowIndexOf(steps, id(5))).toBe(1);
    for (const n of [1, 2, 9]) expect(flowIndexOf(steps, id(n)), String(n)).toBeNull();
  });
});
