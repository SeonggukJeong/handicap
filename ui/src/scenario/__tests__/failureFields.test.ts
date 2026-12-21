import { describe, expect, it } from "vitest";
import {
  draftFromFields,
  failureFieldPathIssue,
  failureFieldPathIssueText,
  failureFieldsSummary,
  resolveDraft,
  setupFailureFieldStepIds,
} from "../failureFields";
import { ScenarioModel } from "../model";

const ID1 = "01HX0000000000000000000001";
const ID2 = "01HX0000000000000000000002";
const ID3 = "01HX0000000000000000000003";

describe("failureFieldPathIssue", () => {
  it("빈 경로·길이·문법", () => {
    expect(failureFieldPathIssue("")).toBe("path_len");
    expect(failureFieldPathIssue("$." + "가".repeat(498))).toBeNull();
    expect(failureFieldPathIssue("$." + "가".repeat(499))).toBe("path_len");
    expect(failureFieldPathIssue("$..a..b")).toBe("path_syntax");
    expect(failureFieldPathIssue("$.items[?(@.ok)].code")).toBe("path_syntax");
    expect(failureFieldPathIssue(" $.code")).toBe("path_syntax");
    expect(failureFieldPathIssue("$.code")).toBeNull();
  });

  it("사유 글은 본문 검사 글을 쓴다", () => {
    expect(failureFieldPathIssueText("path_len")).toContain("500");
    expect(failureFieldPathIssueText("path_syntax")).toContain("JSON 경로");
  });
});

describe("resolveDraft", () => {
  it("코드만 → write, message 키 없음", () => {
    const r = resolveDraft({ code: "$.code", message: "" });
    expect(r.kind).toBe("write");
    if (r.kind !== "write") return;
    expect(r.fields).toEqual({ code: "$.code" });
    expect("message" in r.fields).toBe(false);
  });
  it("둘 다 → write", () => {
    expect(resolveDraft({ code: "$.code", message: "$.message" })).toEqual({
      kind: "write",
      fields: { code: "$.code", message: "$.message" },
    });
  });
  it("둘 다 빔 → clear", () => {
    expect(resolveDraft({ code: "", message: "" })).toEqual({ kind: "clear" });
  });
  it("코드 빔 + 메시지 → code_empty (메시지가 잘못돼도)", () => {
    expect(resolveDraft({ code: "", message: "$.m" })).toEqual({ kind: "code_empty" });
    expect(resolveDraft({ code: "", message: "$..a..b" })).toEqual({ kind: "code_empty" });
  });
  it("잘못된 경로 → invalid", () => {
    expect(resolveDraft({ code: "$..a..b", message: "$.m" })).toEqual({
      kind: "invalid",
      code: "path_syntax",
      message: null,
    });
    expect(resolveDraft({ code: "$.c", message: "$..a..b" })).toEqual({
      kind: "invalid",
      code: null,
      message: "path_syntax",
    });
  });
});

describe("draftFromFields", () => {
  it("없으면 빈 둘, 있으면 그 값", () => {
    expect(draftFromFields(undefined)).toEqual({ code: "", message: "" });
    expect(draftFromFields({ code: "$.c" })).toEqual({ code: "$.c", message: "" });
    expect(draftFromFields({ code: "$.c", message: "$.m" })).toEqual({
      code: "$.c",
      message: "$.m",
    });
  });
});

describe("setupFailureFieldStepIds", () => {
  it("준비 스텝 중 칸 있는 것만, 본 스텝은 세지 않음", () => {
    const http = (id: string, extra: Record<string, unknown>) => ({
      id,
      name: id,
      type: "http",
      request: { method: "GET", url: "/a", headers: {} },
      assert: [],
      extract: [],
      ...extra,
    });
    const s = ScenarioModel.parse({
      version: 1,
      name: "d",
      setup: { steps: [http(ID1, {}), http(ID2, { failure_fields: { code: "$.c" } })] },
      steps: [http(ID3, { failure_fields: { code: "$.c" } })],
    });
    expect(setupFailureFieldStepIds(s)).toEqual([ID2]);
  });
});

describe("failureFieldsSummary", () => {
  it("코드만 / 코드·메시지", () => {
    expect(failureFieldsSummary({ code: "$.c" })).toBe("코드 $.c");
    expect(failureFieldsSummary({ code: "$.c", message: "$.m" })).toBe("코드 $.c · 메시지 $.m");
  });
});
