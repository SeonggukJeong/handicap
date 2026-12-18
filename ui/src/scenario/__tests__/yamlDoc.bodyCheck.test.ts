import { describe, expect, it } from "vitest";
import { applyEdit, parseScenarioDoc, serializeDoc, type Edit } from "../yamlDoc";
import { collectProblems } from "../problems";
import type { Assertion, BodyLine, StatusLine } from "../model";

const ID1 = "01HX0000000000000000000001";
const QUOTE_TEXT = '값을 따옴표로 감싸세요(예: "0001")';

const mk = (assertBlock: string) => `version: 1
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
${assertBlock}
`;

function parsed(src: string) {
  const out = parseScenarioDoc(src);
  if ("error" in out) throw new Error(out.error);
  return out;
}

function asserts(src: string): Assertion[] {
  const s = parsed(src).model.steps[0];
  if (s.type !== "http") throw new Error("expected http");
  return s.assert;
}

function edit(src: string, e: Edit): string {
  const out = parsed(src);
  applyEdit(out.doc, e);
  return serializeDoc(out.doc);
}

function gateBanner(src: string): string[] {
  const out = parseScenarioDoc(src);
  if (!("error" in out)) throw new Error("expected a Zod error");
  return collectProblems(null, out.error).map((p) => p.message);
}

describe("normalizeAssertion — body 줄 읽기", () => {
  it("one_of 목록을 그대로 읽는다", () => {
    expect(
      asserts(mk('    assert:\n      - body: { path: $.c, op: one_of, value: ["0000", "0001"] }')),
    ).toEqual([{ kind: "body", path: "$.c", op: "one_of", value: ["0000", "0001"] }]);
  });

  it("크다·작다의 숫자 값은 그 글자로", () => {
    expect(asserts(mk("    assert:\n      - body: { op: gt, value: 5, path: $.n }"))).toEqual([
      { kind: "body", path: "$.n", op: "gt", value: "5" },
    ]);
  });

  it("옵션·키 순서와 무관하게 읽는다", () => {
    expect(
      asserts(
        mk(
          '    assert:\n      - body: { trim: true, value: "x", op: not_contains, ignore_case: true }',
        ),
      ),
    ).toEqual([{ kind: "body", op: "not_contains", value: "x", trim: true, ignore_case: true }]);
  });

  it("따옴표 없는 숫자 값(eq) → 배너에 따옴표 안내 (실제 parseScenarioDoc 통과)", () => {
    const banner = gateBanner(mk("    assert:\n      - body: { op: eq, value: 1, path: $.c }"));
    expect(banner.some((m) => m.includes(QUOTE_TEXT))).toBe(true);
  });

  it("한 항목에 status와 body가 함께 있으면 거절(status를 조용히 버리지 않는다)", () => {
    const out = parseScenarioDoc(
      mk("    assert:\n      - status: 200\n        body: { op: exists, path: $.a }"),
    );
    expect("error" in out).toBe(true);
    if ("error" in out) expect(out.error).toContain("status");
  });

  it("isStatusNode는 body도 가진 항목을 상태 줄로 보지 않는다 — 상태 단추가 그 항목을 지우지 않는다", () => {
    // 모델이 거절하므로 문서를 직접 편집해 본다(applyEdit는 Zod를 거치지 않는다).
    const good = parsed(mk("    assert:\n      - body: { op: exists, path: $.a }"));
    const step = good.doc.getIn(["steps", 0, "assert"], true) as {
      items: unknown[];
    };
    const both = good.doc.createNode({ status: 200, body: { op: "empty" } });
    step.items.push(both);
    applyEdit(good.doc, { type: "setStepStatusLines", stepId: ID1, lines: [] });
    const y = serializeDoc(good.doc);
    expect(y).toContain("status: 200");
    expect(y).toMatch(/op: empty/);
  });

  it("map 꼴 value는 따옴표 안내(value_quote)", () => {
    const banner = gateBanner(
      mk("    assert:\n      - body: { op: eq, value: { a: 1 }, path: $.c }"),
    );
    expect(
      banner.some((m) => m.includes(QUOTE_TEXT)),
      banner.join(" / "),
    ).toBe(true);
    const listBanner = gateBanner(
      mk('    assert:\n      - body: { op: one_of, value: [{ a: 1 }, "x"], path: $.c }'),
    );
    expect(
      listBanner.some((m) => m.includes(QUOTE_TEXT)),
      listBanner.join(" / "),
    ).toBe(true);
  });

  it("body 안의 kind 키는 모르는 키로 거절", () => {
    const out = parseScenarioDoc(
      mk("    assert:\n      - body: { op: exists, path: $.a, kind: status }"),
    );
    expect("error" in out).toBe(true);
  });
});

describe("value_quote_via_zod", () => {
  for (const [name, body] of [
    ["true", "{ op: eq, value: true, path: $.c }"],
    ["빈 값(null)", "{ op: eq, value:, path: $.c }"],
    ["목록 안 숫자", '{ op: one_of, value: [1, "a"], path: $.c }'],
  ] as const) {
    it(name, () => {
      const banner = gateBanner(mk(`    assert:\n      - body: ${body}`));
      expect(
        banner.some((m) => m.includes(QUOTE_TEXT)),
        banner.join(" / "),
      ).toBe(true);
    });
  }

  it("본문 줄 33개는 too_many", () => {
    const lines = Array.from(
      { length: 33 },
      (_, i) => `      - body: { op: contains, value: "x${i}" }`,
    );
    const banner = gateBanner(mk(`    assert:\n${lines.join("\n")}`));
    expect(banner.some((m) => m.includes("본문 검사는 스텝마다 32줄까지입니다"))).toBe(true);
    const ok = Array.from(
      { length: 32 },
      (_, i) => `      - body: { op: contains, value: "x${i}" }`,
    );
    expect(asserts(mk(`    assert:\n      - status: 200\n${ok.join("\n")}`))).toHaveLength(33);
  });
});

// 「바이트 그대로」의 기준은 편집 없이 다시 쓴 글(`yaml`은 flow map 안 띄어쓰기·주석 앞 공백을 늘
// 같은 꼴로 쓴다 — 에디터가 여는 순간 이 꼴이 된다). 편집 뒤 그 줄이 이 글과 같아야 한다.
function canonLine(src: string, needle: string): string {
  const line = serializeDoc(parsed(src).doc)
    .split("\n")
    .find((l) => l.includes(needle));
  if (line === undefined) throw new Error(`no line with ${needle}`);
  return line;
}

describe("setStepStatusLines", () => {
  const HAND = mk(`    assert:
      - body: {op: not_contains, value: "x"}  # 주석
      - status: 200`);
  const BODY_LINE = canonLine(HAND, "- body:");

  it("setStepStatusLines_keeps_body_nodes_and_comments — 기본", () => {
    const y = edit(HAND, { type: "setStepStatusLines", stepId: ID1, lines: [] });
    expect(BODY_LINE).toBe('      - body: { op: not_contains, value: "x" } # 주석');
    expect(y).toContain(`${BODY_LINE}\n`);
    expect(y).not.toContain("status:");
    expect(asserts(y)).toEqual([{ kind: "body", op: "not_contains", value: "x" }]);
  });

  it("setStepStatusLines_keeps_body_nodes_and_comments — 코드 200", () => {
    const base = edit(HAND, { type: "setStepStatusLines", stepId: ID1, lines: [] });
    const y = edit(base, {
      type: "setStepStatusLines",
      stepId: ID1,
      lines: [{ kind: "status", codes: [200] }],
    });
    expect(y).toContain(`    assert:\n      - status: 200\n${BODY_LINE}\n`);
    expect(asserts(y)).toEqual([
      { kind: "status", codes: [200] },
      { kind: "body", op: "not_contains", value: "x" },
    ]);
  });

  it("여러 코드·any도 상태 줄만 바꾼다", () => {
    const y = edit(HAND, {
      type: "setStepStatusLines",
      stepId: ID1,
      lines: [{ kind: "status", codes: [200, 409] }],
    });
    expect(asserts(y)).toEqual([
      { kind: "status", codes: [200, 409] },
      { kind: "body", op: "not_contains", value: "x" },
    ]);
    expect(y).toMatch(/- status: \[ ?200, 409 ?\]$/m);
  });

  // 기대 글은 지운 옛 `setStepAssert`가 같은 입력에 낸 글 그대로(2026-12-18 실행 결과를 옮겨 적음).
  it("no_body_lines_yaml_unchanged — 본문 줄 없으면 옛 setStepAssert와 바이트 같다", () => {
    const cases: Array<[StatusLine[], string]> = [
      [[{ kind: "status", codes: [200] }], "    assert:\n      - status: 200"],
      [[{ kind: "status", codes: [200, 409] }], "    assert:\n      - status: [ 200, 409 ]"],
      [[{ kind: "status_any" }], "    assert:\n      - status: any"],
      [[], "    assert: []"],
    ];
    const inputs = [mk(""), mk("    assert:\n      - status: 201  # 옛"), mk("    assert: []")];
    for (const src of inputs) {
      for (const [lines, block] of cases) {
        const b = edit(src, { type: "setStepStatusLines", stepId: ID1, lines });
        expect(b, JSON.stringify(lines)).toBe(mk(block));
      }
    }
    expect(edit(mk(""), { type: "setStepStatusLines", stepId: ID1, lines: [] })).toMatch(
      /assert: \[\]/,
    );
  });
});

describe("setStepBodyCheck", () => {
  const ONE_OF: BodyLine = { kind: "body", path: "$.code", op: "one_of", value: ["0000", "0001"] };

  it("setStepBodyCheck_writes_flow_map — 새 줄을 상태 줄 뒤에 flow map 한 줄로", () => {
    const src = mk("    assert:\n      - status: 200");
    const y = edit(src, { type: "setStepBodyCheck", stepId: ID1, index: 0, line: ONE_OF });
    expect(y).toContain(
      '    assert:\n      - status: 200\n      - body: { path: $.code, op: one_of, value: [ "0000", "0001" ] }\n',
    );
    expect(asserts(y)).toEqual([{ kind: "status", codes: [200] }, ONE_OF]);
  });

  it("키 순서 path, op, value, ignore_case, trim · false·빈 경로는 쓰지 않는다 · 값은 늘 큰따옴표", () => {
    const y = edit(mk(""), {
      type: "setStepBodyCheck",
      stepId: ID1,
      index: 0,
      line: { kind: "body", op: "contains", value: "0001", trim: true, ignore_case: true },
    });
    expect(y).toContain('- body: { op: contains, value: "0001", ignore_case: true, trim: true }');
    const z = edit(mk(""), {
      type: "setStepBodyCheck",
      stepId: ID1,
      index: 0,
      line: {
        kind: "body",
        path: "",
        op: "not_empty",
        ignore_case: false,
        trim: false,
      },
    });
    expect(z).toContain("- body: { op: not_empty }");
  });

  it("평문이 아닌 경로는 큰따옴표", () => {
    const y = edit(mk(""), {
      type: "setStepBodyCheck",
      stepId: ID1,
      index: 0,
      line: { kind: "body", path: "$.items[0].sku", op: "exists" },
    });
    expect(y).toContain('- body: { path: "$.items[0].sku", op: exists }');
    expect(asserts(y)).toEqual([{ kind: "body", path: "$.items[0].sku", op: "exists" }]);
  });

  it("index로 그 노드만 바꾸고, null이면 지운다", () => {
    const src = mk(`    assert:
      - body: { op: contains, value: "a" }  # 첫째
      - status: 200
      - body: { op: contains, value: "b" }  # 둘째`);
    const y = edit(src, {
      type: "setStepBodyCheck",
      stepId: ID1,
      index: 1,
      line: { kind: "body", op: "contains", value: "c" },
    });
    expect(y).toContain('      - body: { op: contains, value: "a" } # 첫째\n');
    expect(asserts(y)).toEqual([
      { kind: "body", op: "contains", value: "a" },
      { kind: "status", codes: [200] },
      { kind: "body", op: "contains", value: "c" },
    ]);
    const z = edit(src, { type: "setStepBodyCheck", stepId: ID1, index: 0, line: null });
    expect(z).not.toContain("첫째");
    expect(z).toContain('      - body: { op: contains, value: "b" } # 둘째\n');
    expect(asserts(z)).toEqual([
      { kind: "status", codes: [200] },
      { kind: "body", op: "contains", value: "b" },
    ]);
  });

  it("flow_assert_becomes_block", () => {
    for (const block of ["    assert: []", "    assert: [ { status: 200 } ]"]) {
      const y = edit(mk(block), { type: "setStepBodyCheck", stepId: ID1, index: 0, line: ONE_OF });
      expect(y).toMatch(/^ {4}assert:\n {6}- /m);
      expect(y).toContain('      - body: { path: $.code, op: one_of, value: [ "0000", "0001" ] }');
      const before = asserts(mk(block));
      expect(asserts(y)).toEqual([...before, ONE_OF]);
    }
  });

  it("쓴 결과를 다시 읽으면 같은 모델", () => {
    const lines: BodyLine[] = [
      ONE_OF,
      { kind: "body", op: "not_contains", value: 'a "q" \\ b', ignore_case: true, trim: true },
      { kind: "body", path: "$['weird key']", op: "gte", value: "10" },
      { kind: "body", path: "$.t", op: "eq", value: "{{tok}}" },
    ];
    let y = mk("    assert:\n      - status: any");
    lines.forEach((line, index) => {
      y = edit(y, { type: "setStepBodyCheck", stepId: ID1, index, line });
    });
    expect(asserts(y)).toEqual([{ kind: "status_any" }, ...lines]);
  });
});
