import { describe, expect, it } from "vitest";
import { stringify } from "yaml";
import { ko } from "../../i18n/ko";
import type { Step } from "../model";
import { collectProblems, formatGateMessages, normalizeList } from "../problems";
import { parseScenarioDoc } from "../yamlDoc";
import { bodyCheckIssueText } from "../bodyCheck";
import { failureFieldPathIssueText } from "../failureFields";

const ULID_A = "01ARZ3NDEKTSV4RRFFQ69G5FA1";
const ULID_B = "01ARZ3NDEKTSV4RRFFQ69G5FA2";
const ULID_C = "01ARZ3NDEKTSV4RRFFQ69G5FA3";

function stepsOf(yaml: string): Step[] {
  const parsed = parseScenarioDoc(yaml);
  if (!("model" in parsed)) throw new Error(`fixture must parse: ${parsed.error}`);
  return parsed.model.steps;
}

describe("collectProblems — 모델-가용 항목", () => {
  it("빈 URL 스텝을 step 문제로 낸다", () => {
    const steps = stepsOf(`version: 1
name: s
steps:
  - type: http
    id: ${ULID_A}
    name: ping
    request:
      method: GET
      url: ""
`);
    expect(collectProblems(steps, null)).toEqual([
      { kind: "step", stepId: ULID_A, message: ko.editor.problemEmptyUrl("ping") },
    ]);
  });

  it("호스트 없는 / 시작 URL을 step 문제로 낸다 (addStep 시드 '/' 포함)", () => {
    const steps = stepsOf(`version: 1
name: s
steps:
  - type: http
    id: ${ULID_A}
    name: login
    request:
      method: GET
      url: /login
`);
    expect(collectProblems(steps, null)).toEqual([
      { kind: "step", stepId: ULID_A, message: ko.editor.problemUrlNeedsScheme("login") },
    ]);
  });

  it("절대 URL·환경변수·흐름변수 URL은 문제로 내지 않는다", () => {
    // 주의: TS 템플릿 리터럴이라 ${BASE_URL}는 \${BASE_URL}로 이스케이프
    const steps = stepsOf(`version: 1
name: s
steps:
  - type: http
    id: ${ULID_A}
    name: a
    request:
      method: GET
      url: https://api.example.com/health
  - type: http
    id: ${ULID_B}
    name: b
    request:
      method: GET
      url: "\${BASE_URL}/login"
  - type: http
    id: ${ULID_C}
    name: c
    request:
      method: GET
      url: "{{base}}/x"
`);
    expect(collectProblems(steps, null)).toEqual([]);
  });

  it("컨테이너(loop) 안의 빈 URL도 검출한다 (flattenHttpSteps 재귀)", () => {
    const steps = stepsOf(`version: 1
name: s
steps:
  - type: loop
    id: ${ULID_A}
    name: l
    repeat: 2
    do:
      - type: http
        id: ${ULID_B}
        name: inner
        request:
          method: GET
          url: ""
`);
    expect(collectProblems(steps, null)).toEqual([
      { kind: "step", stepId: ULID_B, message: ko.editor.problemEmptyUrl("inner") },
    ]);
  });

  it("공백-only URL은 빈 URL로 본다 (trim 가드)", () => {
    const steps = stepsOf(`version: 1
name: s
steps:
  - type: http
    id: ${ULID_A}
    name: ws
    request:
      method: GET
      url: "   "
`);
    expect(collectProblems(steps, null)).toEqual([
      { kind: "step", stepId: ULID_A, message: ko.editor.problemEmptyUrl("ws") },
    ]);
  });

  it("프로토콜-상대 //host/path도 호스트-없음으로 본다 (엔진은 비절대 URL 해석 불가 — 의도 고정)", () => {
    const steps = stepsOf(`version: 1
name: s
steps:
  - type: http
    id: ${ULID_A}
    name: pr
    request:
      method: GET
      url: //api.example.com/health
`);
    expect(collectProblems(steps, null)).toEqual([
      { kind: "step", stepId: ULID_A, message: ko.editor.problemUrlNeedsScheme("pr") },
    ]);
  });

  it("스킴 없는 리터럴 URL을 step 문제로 낸다 (example.com / localhost / 상대경로)", () => {
    const steps = stepsOf(`version: 1
name: s
steps:
  - type: http
    id: ${ULID_A}
    name: a
    request:
      method: GET
      url: example.com/api
  - type: http
    id: ${ULID_B}
    name: b
    request:
      method: GET
      url: "localhost:8080/x"
  - type: http
    id: ${ULID_C}
    name: c
    request:
      method: GET
      url: api/users
`);
    expect(collectProblems(steps, null)).toEqual([
      { kind: "step", stepId: ULID_A, message: ko.editor.problemUrlNeedsScheme("a") },
      { kind: "step", stepId: ULID_B, message: ko.editor.problemUrlNeedsScheme("b") },
      { kind: "step", stepId: ULID_C, message: ko.editor.problemUrlNeedsScheme("c") },
    ]);
  });

  it("변수로 시작하면 flag 안 함; 변수를 포함해도 리터럴 prefix면 flag (false-negative-safe)", () => {
    const steps = stepsOf(`version: 1
name: s
steps:
  - type: http
    id: ${ULID_A}
    name: a
    request:
      method: GET
      url: "\${BASE_URL}"
  - type: http
    id: ${ULID_B}
    name: b
    request:
      method: GET
      url: "api/\${path}"
`);
    expect(collectProblems(steps, null)).toEqual([
      { kind: "step", stepId: ULID_B, message: ko.editor.problemUrlNeedsScheme("b") },
    ]);
  });

  it("준비 스텝의 주소 문제는 스텝으로 가는 항목이다", () => {
    const parsed = parseScenarioDoc(`version: 1
name: s
setup:
  steps:
    - type: http
      id: ${ULID_A}
      name: prep
      request:
        method: GET
        url: ""
steps: []
`);
    if (!("model" in parsed)) throw new Error(parsed.error);
    expect(collectProblems(parsed.model.steps, null, parsed.model.setup?.steps)).toEqual([
      { kind: "step", stepId: ULID_A, message: ko.editor.problemEmptyUrl("prep") },
    ]);
  });

  it("steps가 null(pre-load)이고 yamlError도 없으면 빈 배열", () => {
    expect(collectProblems(null, null)).toEqual([]);
  });
});

describe("collectProblems — 게이트 에러 short-circuit", () => {
  it("yamlError가 있으면 (stale) 모델 문제는 숨기고 게이트 항목만 낸다", () => {
    const steps = stepsOf(`version: 1
name: s
steps:
  - type: http
    id: ${ULID_A}
    name: ping
    request:
      method: GET
      url: ""
`);
    const out = collectProblems(steps, "steps.0.request.url: Required");
    expect(out).toEqual([{ kind: "gate", message: ko.editor.gateRequired("steps.0.request.url") }]);
  });
});

describe("formatGateMessages — Zod 원문 → 한국어 매핑 + fallback", () => {
  it("Required를 매핑한다", () => {
    expect(formatGateMessages("steps.0.request.url: Required")).toEqual([
      ko.editor.gateRequired("steps.0.request.url"),
    ]);
  });

  it("Invalid literal을 매핑한다 (version: 1)", () => {
    expect(formatGateMessages("version: Invalid literal value, expected 1")).toEqual([
      ko.editor.gateInvalidLiteral("version", "1"),
    ]);
  });

  it("invalid_type(Expected/received)을 매핑한다", () => {
    expect(formatGateMessages("steps.0.repeat: Expected number, received string")).toEqual([
      ko.editor.gateInvalidType("steps.0.repeat", "number", "string"),
    ]);
  });

  it("자체 superRefine 문구(name required / duplicate branch name)를 매핑한다", () => {
    expect(formatGateMessages("steps.0.name: step name required")).toEqual([
      ko.editor.gateNameRequired("steps.0.name"),
    ]);
    // superRefine issue path는 스텝 기준 ["branches", i, "name"] — 실제 join 결과는 아래 형식
    expect(formatGateMessages('steps.1.branches.1.name: duplicate branch name "b1"')).toEqual([
      ko.editor.gateDuplicateBranch("steps.1.branches.1.name", "b1"),
    ]);
  });

  it("여러 세그먼트를 분리하고, 미지의 문구는 원문 그대로 둔다", () => {
    expect(
      formatGateMessages("a: Required; Nested mappings are not allowed in compact mappings"),
    ).toEqual([ko.editor.gateRequired("a"), "Nested mappings are not allowed in compact mappings"]);
  });

  it("실제 Zod 에러(parseScenarioDoc 경유)도 매핑된다 — zod 버전 드리프트 가드", () => {
    // 손으로 쓴 메시지 문자열이 아니라 진짜 Zod가 만든 에러로 매핑을 고정 —
    // zod 마이너 범프로 메시지 문구가 바뀌면 이 테스트만 빨개진다(조용한 영어 fallback 강등 방지).
    const parsed = parseScenarioDoc(`version: 1
name: s
steps:
  - type: http
    id: ${ULID_A}
    name: ping
`);
    if (!("error" in parsed)) throw new Error("fixture must fail to parse");
    expect(formatGateMessages(parsed.error)).toContain(ko.editor.gateRequired("steps.0.request"));
  });
});

describe("formatGateMessages — 신규 게이트 클래스 (손-세그먼트)", () => {
  it("discriminator(invalid_union_discriminator)를 매핑한다", () => {
    expect(
      formatGateMessages(
        "steps.0.type: Invalid discriminator value. Expected 'http' | 'loop' | 'if' | 'parallel'",
      ),
    ).toEqual([ko.editor.gateInvalidChoice("steps.0.type", "http, loop, if, parallel")]);
  });

  it("enum(invalid_enum_value)을 매핑한다", () => {
    expect(
      formatGateMessages(
        "steps.0.request.method: Invalid enum value. Expected 'GET' | 'POST', received 'BOGUS'",
      ),
    ).toEqual([
      ko.editor.gateInvalidChoiceReceived("steps.0.request.method", "GET, POST", "BOGUS"),
    ]);
  });

  it("unrecognized_keys(키 1개·2개)를 매핑한다", () => {
    expect(formatGateMessages("steps.0.extract.0: Unrecognized key(s) in object: 'bogus'")).toEqual(
      [ko.editor.gateUnknownKeys("steps.0.extract.0", "bogus")],
    );
    expect(
      formatGateMessages("steps.0.extract.0: Unrecognized key(s) in object: 'bogus', 'other'"),
    ).toEqual([ko.editor.gateUnknownKeys("steps.0.extract.0", "bogus, other")]);
  });

  it("string min(1)(빈 값)을 매핑한다", () => {
    expect(
      formatGateMessages("steps.0.extract.0.var: String must contain at least 1 character(s)"),
    ).toEqual([ko.editor.gateEmptyValue("steps.0.extract.0.var")]);
  });

  it("커스텀 컨테이너/숫자 min 문구 6종을 매핑한다", () => {
    expect(formatGateMessages("steps.0.do: loop body needs at least one step")).toEqual([
      ko.editor.gateLoopBodyMin("steps.0.do"),
    ]);
    expect(formatGateMessages("steps.0.then: if branch needs at least one step")).toEqual([
      ko.editor.gateIfBranchMin("steps.0.then"),
    ]);
    expect(formatGateMessages("steps.0.elif.0.then: elif branch needs at least one step")).toEqual([
      ko.editor.gateElifBranchMin("steps.0.elif.0.then"),
    ]);
    expect(formatGateMessages("steps.0.branches: parallel needs at least one branch")).toEqual([
      ko.editor.gateParallelBranchesMin("steps.0.branches"),
    ]);
    expect(formatGateMessages("steps.0.branches.0.steps: branch needs at least one step")).toEqual([
      ko.editor.gateBranchStepsMin("steps.0.branches.0.steps"),
    ]);
    expect(formatGateMessages("steps.0.repeat: repeat must be >= 1")).toEqual([
      ko.editor.gateRepeatMin("steps.0.repeat"),
    ]);
  });
});

describe("loop-do-while gate messages", () => {
  it("한국어 정본 문구", () => {
    expect(formatGateMessages("steps.0.repeat: repeat required when loop has no while")).toEqual([
      "steps.0.repeat: 반복 조건이 없으면 반복 횟수가 필요합니다",
    ]);
    expect(formatGateMessages("steps.0.keep_think: keep_think needs while")).toEqual([
      "steps.0.keep_think: keep_think는 반복 조건(while)이 있을 때만 쓸 수 있습니다",
    ]);
  });
});

describe("normalizeList", () => {
  it("따옴표 제거 + 파이프→콤마", () => {
    expect(normalizeList("'http' | 'loop' | 'if'")).toBe("http, loop, if");
    expect(normalizeList("'bogus', 'other'")).toBe("bogus, other");
    expect(normalizeList("'GET'")).toBe("GET");
  });
});

describe("실-Zod 드리프트 가드 — 신규 클래스 (parseScenarioDoc 경유)", () => {
  // 손-작성 문자열이 아니라 진짜 Zod가 만든 에러로 매핑을 고정 —
  // zod 마이너 범프로 문구가 바뀌면 이 테스트만 빨개진다(조용한 영어 fallback 강등 방지, spec R9).
  function gateError(yaml: string): string {
    const parsed = parseScenarioDoc(yaml);
    if (!("error" in parsed)) throw new Error("fixture must fail to parse");
    return parsed.error;
  }

  it("discriminator: 잘못된 type", () => {
    const err = gateError(`version: 1
name: s
steps:
  - type: bogus
    id: ${ULID_A}
    name: x
`);
    expect(formatGateMessages(err)).toContain(
      ko.editor.gateInvalidChoice("steps.0.type", "http, loop, if, parallel, mix"),
    );
  });

  it("enum: 잘못된 method", () => {
    const err = gateError(`version: 1
name: s
steps:
  - type: http
    id: ${ULID_A}
    name: x
    request:
      method: BOGUS
      url: ""
`);
    expect(formatGateMessages(err)).toContain(
      ko.editor.gateInvalidChoiceReceived(
        "steps.0.request.method",
        "GET, POST, PUT, PATCH, DELETE, HEAD, OPTIONS",
        "BOGUS",
      ),
    );
  });

  it("unrecognized: extract 원소 여분 키", () => {
    const err = gateError(`version: 1
name: s
steps:
  - type: http
    id: ${ULID_A}
    name: x
    request:
      method: GET
      url: ""
    extract:
      - var: v
        from: status
        bogus: 1
`);
    expect(formatGateMessages(err)).toContain(
      ko.editor.gateUnknownKeys("steps.0.extract.0", "bogus"),
    );
  });

  it("string min: 빈 extract var", () => {
    const err = gateError(`version: 1
name: s
steps:
  - type: http
    id: ${ULID_A}
    name: x
    request:
      method: GET
      url: ""
    extract:
      - var: ""
        from: status
`);
    expect(formatGateMessages(err)).toContain(ko.editor.gateEmptyValue("steps.0.extract.0.var"));
  });

  it("커스텀: 빈 loop do", () => {
    const err = gateError(`version: 1
name: s
steps:
  - type: loop
    id: ${ULID_A}
    name: l
    repeat: 2
    do: []
`);
    expect(formatGateMessages(err)).toContain(ko.editor.gateLoopBodyMin("steps.0.do"));
  });

  it("커스텀: repeat 0", () => {
    const err = gateError(`version: 1
name: s
steps:
  - type: loop
    id: ${ULID_A}
    name: l
    repeat: 0
    do:
      - type: http
        id: ${ULID_B}
        name: inner
        request:
          method: GET
          url: ""
`);
    expect(formatGateMessages(err)).toContain(ko.editor.gateRepeatMin("steps.0.repeat"));
  });

  it("extract claim without decode → 한국어 게이트 문구", () => {
    const err = gateError(`version: 1
name: s
steps:
  - type: http
    id: ${ULID_A}
    name: x
    request: { method: GET, url: /x }
    extract:
      - var: uid
        from: header
        name: Authorization
        claim: $.sub
`);
    expect(formatGateMessages(err)).toContain(
      ko.editor.gateExtractClaimNeedsDecode("steps.0.extract.0.claim"),
    );
  });

  it.each([
    ['""', "gateExtractDefaultEmpty"],
    ['"a{{x}}"', "gateExtractDefaultVars"],
    ['"${X}"', "gateExtractDefaultVars"],
    [`"${"x".repeat(257)}"`, "gateExtractDefaultLong"],
    ['"a\\nb"', "gateExtractDefaultControl"],
  ] as const)("extract default %s → 한국어 게이트 문구 %s", (lit, key) => {
    const err = gateError(`version: 1
name: s
steps:
  - type: http
    id: ${ULID_A}
    name: x
    request: { method: GET, url: /x }
    extract:
      - var: uid
        from: body
        path: $.a
        default: ${lit}
`);
    expect(formatGateMessages(err)).toContain(ko.editor[key]("steps.0.extract.0.default"));
  });
});

describe("본문 검사 게이트 글 (body-check A1)", () => {
  it("손-세그먼트: body check: <code> → 한국어 사유", () => {
    expect(formatGateMessages("steps.0.assert.1: body check: value_quote")).toEqual([
      ko.editor.gateBodyCheck("steps.0.assert.1", bodyCheckIssueText("value_quote")),
    ]);
    expect(formatGateMessages("steps.0.assert.1: body check: value_quote")[0]).toBe(
      'steps.0.assert.1: 본문 검사 — 값을 따옴표로 감싸세요(예: "0001")',
    );
    // 모르는 코드는 원문 그대로(영어 fallback 보존).
    expect(formatGateMessages("x: body check: bogus")).toEqual(["x: body check: bogus"]);
  });

  it("실-Zod: 정규식 앞뒤 살피기", () => {
    const parsed = parseScenarioDoc(`version: 1
name: s
steps:
  - type: http
    id: ${ULID_A}
    name: x
    request:
      method: GET
      url: "http://h/"
    assert:
      - status: 200
      - body: { op: matches, value: "(?=a)" }
`);
    if (!("error" in parsed)) throw new Error("fixture must fail to parse");
    expect(formatGateMessages(parsed.error)).toContain(
      ko.editor.gateBodyCheck("steps.0.assert.1", bodyCheckIssueText("regex_lookaround")),
    );
  });
});

describe("response_charset 낱말 오류 (body-check A3)", () => {
  it("실-Zod 드리프트 가드: EUC-KR(대문자)은 기존 enum 갈래의 한국어 글로 나온다", () => {
    const parsed = parseScenarioDoc(`version: 1
name: s
steps:
  - type: http
    id: ${ULID_A}
    name: ping
    request:
      method: GET
      url: http://x
    response_charset: EUC-KR
`);
    if (!("error" in parsed)) throw new Error("must fail");
    expect(parsed.error).toContain("response_charset");
    expect(formatGateMessages(parsed.error).join("\n")).toContain(
      ko.editor.gateInvalidChoiceReceived("steps.0.response_charset", "utf-8, euc-kr", "EUC-KR"),
    );
  });
});

describe("실패 응답 칸 검증 배너 (body-check B2)", () => {
  const yamlWith = (code: string) => `version: 1
name: s
steps:
  - type: http
    id: ${ULID_A}
    name: ping
    request:
      method: GET
      url: /a
      headers: {}
    failure_fields:
      code: ${code}
`;
  const lines = (code: string) => {
    const parsed = parseScenarioDoc(yamlWith(code));
    if (!("error" in parsed)) throw new Error("fixture must fail to parse");
    return formatGateMessages(parsed.error);
  };

  it("손 세그먼트", () => {
    expect(formatGateMessages("steps.0.failure_fields.code: failure fields: path_syntax")).toEqual([
      ko.editor.gateFailureFields(
        "steps.0.failure_fields.code",
        failureFieldPathIssueText("path_syntax"),
      ),
    ]);
  });

  it("gate_failure_fields_real_zod", () => {
    const out = lines("$..a..b");
    expect(out).toHaveLength(1);
    expect(out[0]).toContain("실패 응답 칸 — ");
  });

  it("path_len_real_zod: 501자 경로는 한 줄, 길이 이유 글", () => {
    const out = lines("$." + "가".repeat(499));
    expect(out).toHaveLength(1);
    expect(out[0]).toContain("failure_fields.code");
    expect(out[0]).toContain("실패 응답 칸 — ");
    expect(out[0]).toContain(ko.editor.bodyCheckIssue.pathLen(500));
  });

  it("empty_code_one_banner_line", () => {
    const out = lines('""').filter((l) => l.includes("failure_fields.code"));
    expect(out).toHaveLength(1);
  });
});

describe("collectProblems — 추출 경로", () => {
  const id = (n: number) => `01HX${String(n).padStart(22, "0")}`;
  const http = (n: number, name: string, extract: unknown[], url = "http://x/a") => ({
    id: id(n),
    name,
    type: "http",
    request: { method: "GET", url },
    extract,
  });
  const refused = { var: "v", from: "body", path: "$..a..b" };
  const problemsOf = (scenario: Record<string, unknown>, yamlError: string | null = null) => {
    const parsed = parseScenarioDoc(stringify({ version: 1, name: "t", ...scenario }));
    if (!("model" in parsed)) throw new Error(`fixture must parse: ${parsed.error}`);
    return collectProblems(parsed.model.steps, yamlError, parsed.model.setup?.steps);
  };

  it("준비 스텝부터 문서 차례로, 모든 노드 안의 막힌 경로를 낸다", () => {
    const cond = { left: "1", op: "eq", right: "1" };
    const out = problemsOf({
      setup: { steps: [http(1, "준비", [refused])] },
      steps: [
        http(2, "본", [refused]),
        {
          id: id(20),
          name: "조건",
          type: "if",
          cond,
          then: [http(3, "then", [refused])],
          elif: [{ cond, then: [http(4, "elif", [refused])] }],
          else: [http(5, "else", [refused])],
        },
        { id: id(21), name: "반복", type: "loop", repeat: 2, do: [http(6, "반복 안", [refused])] },
        {
          id: id(22),
          name: "동시",
          type: "parallel",
          branches: [{ name: "가", steps: [http(7, "동시 안", [refused])] }],
        },
        {
          id: id(23),
          name: "나누기",
          type: "mix",
          flows: [
            { name: "하나", steps: [http(8, "흐름 1", [refused])] },
            { name: "둘", steps: [http(9, "흐름 2", [refused])] },
          ],
        },
      ],
    });
    expect(out.map((p) => p.kind === "step" && p.stepId)).toEqual(
      [1, 2, 3, 4, 5, 6, 7, 8, 9].map(id),
    );
    expect(out.every((p) => p.kind === "step" && p.extract?.index === 0)).toBe(true);
  });

  it("한 스텝에서 URL 다음에 추출을 저장된 번호와 함께 낸다", () => {
    const out = problemsOf({
      steps: [
        http(
          1,
          "s",
          [
            { var: "a", from: "body", path: "$.a" },
            { var: "b", from: "body", path: "$..a..b" },
            { var: "c", from: "header", name: "X-T", decode: "jwt", claim: "sub" },
          ],
          "",
        ),
      ],
    });
    expect(out).toEqual([
      { kind: "step", stepId: id(1), message: ko.editor.problemEmptyUrl("s") },
      {
        kind: "step",
        stepId: id(1),
        message: '"s" 스텝의 추출 b: 추출 경로에는 `..`를 한 번만 쓸 수 있습니다',
        reason: "추출 경로에는 `..`를 한 번만 쓸 수 있습니다",
        extract: { index: 1, field: "path", var: "b" },
      },
      {
        kind: "step",
        stepId: id(1),
        message: '"s" 스텝의 추출 c: claim 경로를 읽을 수 없습니다',
        reason: "claim 경로를 읽을 수 없습니다",
        extract: { index: 2, field: "claim", var: "c" },
      },
    ]);
  });

  it("한 추출의 경로와 claim이 둘 다 문제면 두 줄이다", () => {
    const out = problemsOf({
      steps: [
        http(1, "s", [{ var: "a", from: "body", path: "data", decode: "jwt", claim: "sub" }]),
      ],
    });
    expect(out.map((p) => p.kind === "step" && p.extract)).toEqual([
      { index: 0, field: "path", var: "a" },
      { index: 0, field: "claim", var: "a" },
    ]);
  });

  it("검사할 칸이 없거나 화면이 판정하지 않는 것은 내지 않는다", () => {
    const steps = [
      http(1, "s", [
        { var: "a", from: "header", name: "X-T", decode: "jwt" },
        { var: "b", from: "status" },
        { var: "c", from: "body", path: "$[?search(@,'(')]" },
      ]),
    ];
    expect(problemsOf({ steps })).toEqual([]);
  });

  it("YAML 오류가 있으면 추출 줄은 없다", () => {
    const out = problemsOf({ steps: [http(1, "s", [refused])] }, "steps.0.name: Required");
    expect(out.map((p) => p.kind)).toEqual(["gate"]);
  });
});
