import { describe, expect, it } from "vitest";
import type { Assertion } from "../model";
import {
  assertHeadHint,
  EDITOR_STATUS_RULE,
  mergeStatusLines,
  passingCodes,
  statusMode,
  statusUnchecked,
} from "../statusMode";

const one = (...codes: number[]): Assertion => ({ kind: "status", codes });
const any: Assertion = { kind: "status_any" };

describe("statusMode", () => {
  it("에디터 판정 규칙 번호는 2", () => {
    expect(EDITOR_STATUS_RULE).toBe(2);
  });
  it("줄 수·종류로 방식을 가른다", () => {
    expect(statusMode([])).toEqual({ kind: "default" });
    expect(statusMode([one(200)])).toEqual({ kind: "codes", codes: [200] });
    expect(statusMode([one(200, 409)])).toEqual({ kind: "codes", codes: [200, 409] });
    expect(statusMode([one(200, 200)])).toEqual({ kind: "codes", codes: [200] });
    expect(statusMode([any])).toEqual({ kind: "any" });
    expect(statusMode([any, any])).toEqual({ kind: "multi", lines: [any, any] });
    expect(statusMode([one(200), one(201)])).toEqual({
      kind: "multi",
      lines: [one(200), one(201)],
    });
  });
});

describe("statusUnchecked (엔진 status_unchecked와 같은 표)", () => {
  it("검사 줄이 있고 모두 any일 때만 참", () => {
    expect(statusUnchecked([])).toBe(false);
    expect(statusUnchecked([one(200)])).toBe(false);
    expect(statusUnchecked([any])).toBe(true);
    expect(statusUnchecked([any, any])).toBe(true);
    expect(statusUnchecked([any, one(200)])).toBe(false);
  });
});

describe("mergeStatusLines", () => {
  it("코드 줄을 처음 나온 순서로 합치고 any 줄은 뺀다", () => {
    expect(mergeStatusLines([one(200), one(201)])).toEqual([one(200, 201)]);
    expect(mergeStatusLines([one(200, 409), one(409, 500)])).toEqual([one(200, 409, 500)]);
    expect(mergeStatusLines([any, one(200)])).toEqual([one(200)]);
    expect(mergeStatusLines([any, any])).toEqual([any]);
    expect(mergeStatusLines([])).toEqual([]);
  });
});

describe("passingCodes", () => {
  it("모든 코드 줄에 함께 든 코드, 없으면 any", () => {
    expect(passingCodes([one(200), one(201)])).toEqual([]);
    expect(passingCodes([one(200), one(200)])).toEqual([200]);
    expect(passingCodes([one(200, 409), one(200)])).toEqual([200]);
    expect(passingCodes([one(409, 200), one(200, 409, 500)])).toEqual([409, 200]);
    expect(passingCodes([any, any])).toBe("any");
    expect(passingCodes([any, one(200)])).toEqual([200]);
  });
});

describe("assertHeadHint — 응답 검증 구획 머리 덧글", () => {
  it("기본은 덧글 없음", () => {
    expect(assertHeadHint([])).toBeNull();
  });
  it("코드는 muted, 둘 이하는 모두 적는다", () => {
    expect(assertHeadHint([one(200)])).toEqual({ text: "200만 통과", tone: "muted" });
    expect(assertHeadHint([one(200, 409)])).toEqual({ text: "200, 409만 통과", tone: "muted" });
  });
  it("셋 이상은 앞 둘 외 N개", () => {
    const codes = Array.from({ length: 12 }, (_, i) => 200 + i);
    expect(assertHeadHint([one(...codes)])).toEqual({
      text: "200, 201 외 10개만 통과",
      tone: "muted",
    });
  });
  it("보지 않음·여러 줄은 warn", () => {
    expect(assertHeadHint([any])).toEqual({ text: "상태 코드를 보지 않음", tone: "warn" });
    expect(assertHeadHint([one(200), one(201)])).toEqual({ text: "확인 필요", tone: "warn" });
  });
});

describe("상태 코드 규칙은 상태 코드 줄만 본다 (body-check R3)", () => {
  const body: Assertion = { kind: "body", op: "not_contains", value: "Exception" };

  it("[body] → default", () => {
    expect(statusMode([body])).toEqual({ kind: "default" });
    expect(statusUnchecked([body])).toBe(false);
    expect(passingCodes([body])).toBe("any");
    expect(mergeStatusLines([body])).toEqual([]);
  });

  it("[status 200, body] → codes [200]", () => {
    expect(statusMode([one(200), body])).toEqual({ kind: "codes", codes: [200] });
    expect(statusMode([body, one(200)])).toEqual({ kind: "codes", codes: [200] });
    expect(passingCodes([body, one(200, 409)])).toEqual([200, 409]);
    expect(mergeStatusLines([one(200), body, one(201)])).toEqual([one(200, 201)]);
  });

  it("[any, body] → any · statusUnchecked 참", () => {
    expect(statusMode([any, body])).toEqual({ kind: "any" });
    expect(statusUnchecked([any, body])).toBe(true);
    expect(statusMode([any, any, body])).toEqual({ kind: "multi", lines: [any, any] });
  });

  it("머리 덧글에 본문 검사 개수", () => {
    expect(assertHeadHint([body, body, body])).toEqual({ text: "본문 검사 3개", tone: "muted" });
    expect(assertHeadHint([one(200, 409), body])).toEqual({
      text: "200, 409만 통과 · 본문 검사 1개",
      tone: "muted",
    });
    expect(assertHeadHint([any, body, body])).toEqual({
      text: "상태 코드를 보지 않음 · 본문 검사 2개",
      tone: "warn",
    });
  });
});

describe("assertHeadHint — 응답 글자 인코딩 조각 (body-check A3)", () => {
  const body: Assertion = { kind: "body", op: "not_contains", value: "Exception" };

  it("앞 덧글 뒤 맨 끝에 붙는다", () => {
    expect(assertHeadHint([body], "euc-kr")).toEqual({
      text: "본문 검사 1개 · EUC-KR",
      tone: "muted",
    });
  });
  it("앞 덧글이 없으면 이름만, muted", () => {
    expect(assertHeadHint([], "euc-kr")).toEqual({ text: "EUC-KR", tone: "muted" });
    expect(assertHeadHint([], "utf-8")).toEqual({ text: "UTF-8", tone: "muted" });
  });
  it("앞 덧글의 tone을 그대로 둔다", () => {
    expect(assertHeadHint([any, ...Array.from({ length: 32 }, () => body)], "utf-8")).toEqual({
      text: "상태 코드를 보지 않음 · 본문 검사 32개 · UTF-8",
      tone: "warn",
    });
  });
  it("인코딩 없음(자동)이면 지금 결과와 같다", () => {
    expect(assertHeadHint([body])).toEqual({ text: "본문 검사 1개", tone: "muted" });
    expect(assertHeadHint([])).toBeNull();
    expect(assertHeadHint([body], undefined)).toEqual({ text: "본문 검사 1개", tone: "muted" });
  });
});

describe("assertHeadHint — 실패 칸 조각 (body-check B2)", () => {
  const body: Assertion = { kind: "body", op: "contains", value: "x" } as Assertion;
  it("칸만 있으면 이름만, muted", () => {
    expect(assertHeadHint([], undefined, "collect")).toEqual({
      text: "실패 칸 모음",
      tone: "muted",
    });
  });
  it("본문 검사 뒤에 붙는다", () => {
    expect(assertHeadHint([body], undefined, "collect")).toEqual({
      text: "본문 검사 1개 · 실패 칸 모음",
      tone: "muted",
    });
  });
  it("상태·본문·칸·인코딩 순서, tone은 앞 덧글", () => {
    expect(
      assertHeadHint([any, ...Array.from({ length: 32 }, () => body)], "utf-8", "collect"),
    ).toEqual({
      text: "상태 코드를 보지 않음 · 본문 검사 32개 · 실패 칸 모음 · UTF-8",
      tone: "warn",
    });
  });
  it("준비 스텝이면 쓸 수 없음 + warn", () => {
    expect(assertHeadHint([body], undefined, "setup")).toEqual({
      text: "본문 검사 1개 · 실패 칸 쓸 수 없음",
      tone: "warn",
    });
  });
  it("셋째 인자가 없으면 지금 결과와 같다", () => {
    expect(assertHeadHint([body], "euc-kr")).toEqual({
      text: "본문 검사 1개 · EUC-KR",
      tone: "muted",
    });
    expect(assertHeadHint([])).toBeNull();
  });
});
