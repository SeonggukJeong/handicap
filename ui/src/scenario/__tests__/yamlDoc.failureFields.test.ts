import { describe, expect, it } from "vitest";
import { applyEdit, parseScenarioDoc, serializeDoc, type Edit } from "../yamlDoc";
import type { FailureFields } from "../model";

const ID1 = "01HX0000000000000000000001";
const SETUP_ID = "01HX0000000000000000000002";

const mk = (extra: string) => `version: 1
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
${extra}`;

function parsed(src: string) {
  const out = parseScenarioDoc(src);
  if ("error" in out) throw new Error(out.error);
  return out;
}

function fieldsOf(src: string): FailureFields | undefined {
  const s = parsed(src).model.steps[0];
  if (s.type !== "http") throw new Error("expected http");
  return s.failure_fields;
}

function set(src: string, fields: FailureFields | null, stepId = ID1): string {
  const out = parsed(src);
  const e: Edit = { type: "setStepFailureFields", stepId, fields };
  applyEdit(out.doc, e);
  return serializeDoc(out.doc);
}

const count = (text: string, re: RegExp) => text.split("\n").filter((l) => re.test(l)).length;

describe("setStepFailureFields — YAML 쓰기 (body-check B2)", () => {
  it("adds_block_map: 칸 없는 스텝에 block 맵으로 쓴다", () => {
    const src = mk("");
    expect(parsed(src).model).not.toBeNull();
    const out = set(src, { code: "$.code" });
    expect(fieldsOf(out)).toEqual({ code: "$.code" });
    expect(out).toMatch(/failure_fields:\n\s+code: \$\.code\n/);
  });

  it("keeps_comment_on_code_change: 코드 칸만 바꾸면 주석이 남는다", () => {
    const src = mk("    failure_fields:\n      # 묶는 칸\n      code: $.a\n");
    expect(parsed(src).model).not.toBeNull();
    const out = set(src, { code: "$.b" });
    expect(out).toContain("# 묶는 칸");
    expect(out).toContain("code: $.b");
    expect(fieldsOf(out)).toEqual({ code: "$.b" });
  });

  describe.each([
    ["message: null", "      message: null\n"],
    ["message:", "      message:\n"],
  ])("message_null_lines — %s", (_label, msgLine) => {
    const src = mk(`    failure_fields:\n      code: $.c\n${msgLine}`);
    it("ⓐ 메시지를 채우면 message 줄이 정확히 1", () => {
      expect(parsed(src).model).not.toBeNull();
      const out = set(src, { code: "$.c", message: "$.m" });
      expect(count(out, /^\s*message:/)).toBe(1);
      expect(fieldsOf(out)).toEqual({ code: "$.c", message: "$.m" });
    });
    it("ⓑ 메시지 없이 쓰면 message 줄 0", () => {
      expect(parsed(src).model).not.toBeNull();
      const out = set(src, { code: "$.c2" });
      expect(count(out, /^\s*message:/)).toBe(0);
      expect(fieldsOf(out)).toEqual({ code: "$.c2" });
    });
    it("ⓒ null이면 failure_fields·message 줄 모두 0", () => {
      expect(parsed(src).model).not.toBeNull();
      const out = set(src, null);
      expect(count(out, /failure_fields/)).toBe(0);
      expect(count(out, /^\s*message:/)).toBe(0);
    });
  });

  it("flow_map_message_null: flow 맵의 message: null 뒤 메시지 채우기", () => {
    const src = mk("    failure_fields: { code: $.code, message: null }\n");
    expect(parsed(src).model).not.toBeNull();
    const out = set(src, { code: "$.code", message: "$.m" });
    expect(fieldsOf(out)).toEqual({ code: "$.code", message: "$.m" });
    expect(count(out, /message:/)).toBe(1);
  });

  it("assert_and_fields_do_not_clobber: 서로의 블록 글자를 건드리지 않는다", () => {
    const src = mk(
      "    assert:\n      # 검사 주석\n      - status: 200\n    failure_fields:\n      # 묶는 칸\n      code: $.a\n      message: $.m\n",
    );
    expect(parsed(src).model).not.toBeNull();
    const block = (t: string, key: string) => {
      const lines = t.split("\n");
      const start = lines.findIndex((l) => l.startsWith(`    ${key}:`));
      let end = start + 1;
      while (end < lines.length && /^ {5,}/.test(lines[end])) end++;
      return lines.slice(start, end).join("\n");
    };
    const o = parsed(src);
    applyEdit(o.doc, { type: "setStepStatusLines", stepId: ID1, lines: [{ kind: "status", codes: [201] }] });
    applyEdit(o.doc, {
      type: "setStepBodyCheck",
      stepId: ID1,
      index: 0,
      line: { kind: "body", op: "contains", value: "ok" },
    });
    const mid = serializeDoc(o.doc);
    expect(block(mid, "failure_fields")).toBe(block(src, "failure_fields"));
    expect(block(mid, "assert")).not.toBe(block(src, "assert"));

    const after = set(mid, { code: "$.z", message: "$.m" });
    expect(block(after, "assert")).toBe(block(mid, "assert"));
    expect(fieldsOf(after)).toEqual({ code: "$.z", message: "$.m" });
  });

  it("setup_step_path: 준비 스텝의 칸도 null로 지워진다", () => {
    const src = `version: 1
name: "demo"
cookie_jar: auto
variables: {}
setup:
  steps:
    - id: "${SETUP_ID}"
      name: "s"
      type: http
      request:
        method: GET
        url: "/s"
      failure_fields:
        code: $.code
steps:
  - id: "${ID1}"
    name: "a"
    type: http
    request:
      method: GET
      url: "/a"
`;
    const o = parsed(src);
    expect(o.model.setup?.steps[0].failure_fields).toEqual({ code: "$.code" });
    const out = set(src, null, SETUP_ID);
    expect(out).not.toContain("failure_fields");
    expect(parsed(out).model.setup?.steps[0].failure_fields).toBeUndefined();
  });

  it("no_fields_bytes_identical: 칸 없는 스텝에 null → 바이트 그대로", () => {
    const src = mk("");
    expect(parsed(src).model).not.toBeNull();
    expect(set(src, null)).toBe(serializeDoc(parsed(src).doc));
    expect(set(src, null)).toBe(src);
  });
});
