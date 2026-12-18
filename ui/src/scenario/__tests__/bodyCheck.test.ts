import { afterEach, describe, expect, it, vi } from "vitest";
import { readFileSync } from "node:fs";
import nodePath from "node:path";
import {
  BODY_CHECK_LIMITS,
  bodyCheckIssue,
  bodyCheckIssueText,
  bodyLines,
  opAllowsBodyText,
  opAllowsIgnoreCase,
  opAllowsTrim,
  opValueKind,
  statusLines,
  type BodyCheckIssue,
} from "../bodyCheck";
import { BODY_CHECK_OPS, type Assertion, type BodyLine } from "../model";

const line = (l: Omit<BodyLine, "kind">): BodyLine => ({ kind: "body", ...l }) as BodyLine;

describe("BODY_CHECK_LIMITS", () => {
  it("공용 픽스처 testdata/body_check_limits.json과 같다", () => {
    const fixture = JSON.parse(
      readFileSync(
        nodePath.resolve(__dirname, "../../../../testdata/body_check_limits.json"),
        "utf8",
      ),
    );
    expect(BODY_CHECK_LIMITS).toEqual(fixture);
  });
});

describe("op 표 (엔진 CheckOp과 같다)", () => {
  it("낱말 16개, 엔진 순서", () => {
    expect(BODY_CHECK_OPS).toEqual([
      "exists",
      "not_exists",
      "not_empty",
      "empty",
      "eq",
      "ne",
      "contains",
      "not_contains",
      "one_of",
      "not_one_of",
      "matches",
      "not_matches",
      "gt",
      "gte",
      "lt",
      "lte",
    ]);
  });

  it("본문 전체·값 모양·옵션 허용", () => {
    expect(BODY_CHECK_OPS.filter(opAllowsBodyText)).toEqual([
      "not_empty",
      "empty",
      "contains",
      "not_contains",
      "matches",
      "not_matches",
    ]);
    expect(BODY_CHECK_OPS.map(opValueKind)).toEqual([
      "none",
      "none",
      "none",
      "none",
      "one",
      "one",
      "non_empty",
      "non_empty",
      "list",
      "list",
      "regex",
      "regex",
      "number",
      "number",
      "number",
      "number",
    ]);
    expect(BODY_CHECK_OPS.filter(opAllowsIgnoreCase)).toEqual([
      "eq",
      "ne",
      "contains",
      "not_contains",
      "one_of",
      "not_one_of",
      "matches",
      "not_matches",
    ]);
    expect(BODY_CHECK_OPS.filter(opAllowsTrim)).toEqual([
      "eq",
      "ne",
      "contains",
      "not_contains",
      "one_of",
      "not_one_of",
    ]);
  });
});

describe("bodyCheckIssue — 엔진 검증 표(checks::tests::validation_table)와 같은 판정", () => {
  const a1001 = "a".repeat(1001);
  const path501 = `$.${"a".repeat(499)}`;
  const list65 = Array.from({ length: 65 }, (_, i) => String(i));
  const rows: Array<[string, BodyLine, BodyCheckIssue | null]> = [
    ["eq 본문 전체", line({ op: "eq", value: "a" }), "target_op"],
    ["one_of 본문 전체", line({ op: "one_of", value: ["a"] }), "target_op"],
    ["exists + 값", line({ path: "$.a", op: "exists", value: "x" }), "value_forbidden"],
    ["eq 값 없음", line({ path: "$.a", op: "eq" }), "value_required"],
    ["one_of 글자 하나", line({ path: "$.a", op: "one_of", value: "x" }), "value_shape"],
    ["eq 목록", line({ path: "$.a", op: "eq", value: ["x"] }), "value_shape"],
    [
      "exists ignore_case",
      line({ path: "$.a", op: "exists", ignore_case: true }),
      "ignore_case_na",
    ],
    ["gt trim", line({ path: "$.a", op: "gt", value: "1", trim: true }), "trim_na"],
    ["빈 경로", line({ path: "", op: "exists" }), "path_len"],
    ["501자 경로", line({ path: path501, op: "exists" }), "path_len"],
    // 엔진은 「읽을 수 없습니다」(jsonpath_is_valid)로 막는다 — UI는 허용 문법 밖이라 path_syntax로 먼저 잡는다.
    ["읽을 수 없는 경로 $[", line({ path: "$[", op: "exists" }), "path_syntax"],
    ["1,001자 값", line({ path: "$.a", op: "eq", value: a1001 }), "value_len"],
    ["한글 1,001자 값", line({ path: "$.a", op: "eq", value: "가".repeat(1001) }), "value_len"],
    ["목록 원소 1,001자", line({ path: "$.a", op: "one_of", value: ["x", a1001] }), "value_len"],
    ["빈 목록", line({ path: "$.a", op: "one_of", value: [] }), "list_len"],
    ["65개 목록", line({ path: "$.a", op: "not_one_of", value: list65 }), "list_len"],
    ["contains 빈 값", line({ op: "contains", value: "" }), "contains_empty"],
    ["not_contains 빈 값", line({ path: "$.a", op: "not_contains", value: "" }), "contains_empty"],
    // 서버만 잡는 행 ①: 정규식 문법 오류 — UI는 정규식을 컴파일하지 않는다.
    ["정규식 문법 오류 (", line({ op: "matches", value: "(" }), null],
    ["1,001자 정규식", line({ op: "not_matches", value: a1001 }), "regex_len"],
    ["gt 숫자 아님", line({ path: "$.n", op: "gt", value: "abc" }), "order_not_number"],
    ["lte .inf", line({ path: "$.n", op: "lte", value: ".inf" }), "order_not_number"],
    ["필터 경로", line({ path: "$..a..b", op: "exists" }), "path_syntax"],
    ["필터 경로 ?", line({ path: "$[?@.a]", op: "exists" }), "path_syntax"],
    ["여러 선택", line({ path: "$[0,1]", op: "exists" }), "path_syntax"],
    // 서버만 잡는 행 ②: 경로의 escape 유효성(jsonpath_is_valid) — 허용 문법엔 맞는다.
    ["escape가 틀린 경로", line({ path: "$['a\\qb']", op: "exists" }), null],
  ];
  for (const [name, l, want] of rows) {
    it(name, () => {
      expect(bodyCheckIssue(l)).toBe(want);
    });
  }

  it("올바른 줄은 null", () => {
    expect(bodyCheckIssue(line({ path: "$.code", op: "one_of", value: ["0000", "0001"] }))).toBe(
      null,
    );
    expect(
      bodyCheckIssue(line({ op: "not_contains", value: "Exception", ignore_case: true })),
    ).toBe(null);
    expect(bodyCheckIssue(line({ path: "$.n", op: "gte", value: "{{min}}" }))).toBe(null);
    expect(bodyCheckIssue(line({ path: "$.n", op: "lt", value: " 1.5 " }))).toBe(null);
  });
});

describe("bodyCheckIssue — 따옴표 규칙(value_quote)", () => {
  it("글자가 아닌 값은 value_quote", () => {
    expect(bodyCheckIssue(line({ path: "$.c", op: "eq", value: 1 }))).toBe("value_quote");
    expect(bodyCheckIssue(line({ path: "$.c", op: "eq", value: true }))).toBe("value_quote");
    expect(bodyCheckIssue(line({ path: "$.c", op: "eq", value: null }))).toBe("value_quote");
    expect(bodyCheckIssue(line({ path: "$.c", op: "one_of", value: [1, "a"] }))).toBe(
      "value_quote",
    );
    // 값이 필요 없는 op도 키가 있으면 모양을 먼저 본다(엔진 역직렬화 순서).
    expect(bodyCheckIssue(line({ path: "$.c", op: "exists", value: null }))).toBe("value_quote");
  });

  it("크다·작다는 숫자를 받는다", () => {
    expect(bodyCheckIssue(line({ path: "$.n", op: "gt", value: 5 }))).toBe(null);
    expect(bodyCheckIssue(line({ path: "$.n", op: "gt", value: true }))).toBe("value_quote");
  });
});

describe("bodyCheckIssue — 정규식(서버와 문법이 다른 것만 UI가 막는다)", () => {
  const re = (value: string) => bodyCheckIssue(line({ op: "matches", value }));

  it("앞뒤 살피기", () => {
    expect(re("(?=a)")).toBe("regex_lookaround");
    expect(re("x(?!a)")).toBe("regex_lookaround");
    expect(re("(?<=a)b")).toBe("regex_lookaround");
    expect(re("(?<!a)")).toBe("regex_lookaround");
  });

  it("역참조", () => {
    expect(re("(a)\\1")).toBe("regex_backref");
    expect(re("(?<n>a)\\k<n>")).toBe("regex_backref");
  });

  it("올바른 Rust 식은 거부하지 않는다", () => {
    expect(re("(?i)abc")).toBe(null);
    expect(re("[[:alpha:]]+")).toBe(null);
    expect(re("abc\\z")).toBe(null);
    expect(re("(?<name>a)")).toBe(null);
    // 이스케이프된 괄호·글자 묶음 안의 글자는 앞뒤 살피기가 아니다.
    expect(re("\\(?=")).toBe(null);
    expect(re("[(?=]")).toBe(null);
    // 이스케이프된 역슬래시 뒤 숫자는 역참조가 아니다.
    expect(re("\\\\1")).toBe(null);
  });

  describe("정규식을 컴파일·실행하지 않는다", () => {
    afterEach(() => vi.restoreAllMocks());
    it("RegExp 생성자 호출 0", () => {
      const spy = vi.spyOn(globalThis, "RegExp");
      for (const v of ["(?=a)", "(a)\\1", "(?i)abc", "^(a+)+$", "("]) re(v);
      bodyCheckIssue(line({ op: "not_matches", value: "x".repeat(1000) }));
      expect(spy).not.toHaveBeenCalled();
    });
  });
});

describe("bodyCheckIssue — 길이는 코드포인트", () => {
  it("이모지 1,000개 → null, 1,001개 → value_len", () => {
    expect(bodyCheckIssue(line({ path: "$.a", op: "eq", value: "😀".repeat(1000) }))).toBe(null);
    expect(bodyCheckIssue(line({ path: "$.a", op: "eq", value: "😀".repeat(1001) }))).toBe(
      "value_len",
    );
  });
});

describe("bodyCheckIssueText", () => {
  it("엔진 사유 글과 같은 글", () => {
    expect(bodyCheckIssueText("value_quote")).toBe('값을 따옴표로 감싸세요(예: "0001")');
    expect(bodyCheckIssueText("value_len")).toBe("값은 1,000자까지입니다");
    expect(bodyCheckIssueText("list_len")).toBe("목록은 1–64개여야 합니다");
    expect(bodyCheckIssueText("path_len")).toBe("JSON 경로는 1–500자여야 합니다");
    expect(bodyCheckIssueText("regex_len")).toBe("정규식은 1,000자까지입니다");
    expect(bodyCheckIssueText("too_many")).toBe("본문 검사는 스텝마다 32줄까지입니다");
    expect(bodyCheckIssueText("order_not_number")).toBe("크다·작다 비교의 값은 숫자여야 합니다");
  });
});

describe("statusLines·bodyLines", () => {
  it("줄 종류로 나누고 순서를 지킨다", () => {
    const b1 = line({ op: "contains", value: "a" });
    const b2 = line({ path: "$.x", op: "exists" });
    const asserts: Assertion[] = [b1, { kind: "status", codes: [200] }, b2, { kind: "status_any" }];
    expect(statusLines(asserts)).toEqual([
      { kind: "status", codes: [200] },
      { kind: "status_any" },
    ]);
    expect(bodyLines(asserts)).toEqual([b1, b2]);
  });
});
