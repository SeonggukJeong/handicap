import { act, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { BodyCheckEditor } from "../BodyCheckEditor";
import { useScenarioEditor } from "../../../scenario/store";
import type { HttpStep } from "../../../scenario/model";

const ID1 = "01HX0000000000000000000001";
const ID2 = "01HX0000000000000000000002";

function yamlOf(assert1: string, method = "GET") {
  return `version: 1
name: "demo"
cookie_jar: auto
variables: {}
steps:
  - id: "${ID1}"
    name: "a"
    type: http
    request:
      method: ${method}
      url: "/a"
${assert1}
  - id: "${ID2}"
    name: "b"
    type: http
    request:
      method: GET
      url: "/b"
`;
}

const st = () => useScenarioEditor.getState();

function load(assert1: string) {
  useScenarioEditor.setState(useScenarioEditor.getInitialState());
  st().loadFromString(yamlOf(assert1));
  expect(st().model).not.toBeNull();
}

function Host({ id = ID1 }: { id?: string }) {
  const model = useScenarioEditor((s) => s.model);
  const step = model!.steps.find((s) => s.id === id) as HttpStep;
  return <BodyCheckEditor step={step} />;
}

const stepAssert = (id = ID1) => {
  const s = st().model!.steps.find((x) => x.id === id) as HttpStep;
  return s.assert;
};
const line = (n: number) => screen.getByRole("group", { name: `본문 검사 ${n}` });
const addBtn = () => screen.getByRole("button", { name: "+ 본문 검사 추가" });
const isRed = (el: HTMLElement) => el.classList.contains("border-red-300");

/** setStepBodyCheck 호출을 세는 스파이(원래 동작은 그대로). */
function spyWrites() {
  const orig = st().setStepBodyCheck;
  const spy = vi.fn(orig);
  useScenarioEditor.setState({ setStepBodyCheck: spy });
  return spy;
}

describe("BodyCheckEditor — 머리·바닥 글", () => {
  it("머리 「본문 검사」·「모든 줄을 통과해야 성공」, 바닥 안내", () => {
    load("    assert: []");
    render(<Host />);
    expect(screen.getByText("본문 검사")).toBeInTheDocument();
    expect(screen.getByText("모든 줄을 통과해야 성공")).toBeInTheDocument();
    expect(
      screen.getByText(
        "응답이 200이어도 본문이 조건에 맞지 않으면 오류로 셉니다. 상태 코드를 먼저 보고, 통과한 응답만 본문을 봅니다.",
      ),
    ).toBeInTheDocument();
  });
});

describe("BodyCheckEditor — 줄 추가와 쓰기 규칙", () => {
  beforeEach(() => load("    assert:\n      - status: 200"));

  it("「+ 본문 검사 추가」 → YAML에 쓰지 않은 초안 한 줄, 건드리기 전엔 빨갛지 않고 세지 않는다", async () => {
    const user = userEvent.setup();
    const before = st().yamlText;
    render(<Host />);
    await user.click(addBtn());
    const row = line(1);
    expect(within(row).getByRole("combobox", { name: "대상" })).toHaveValue("path");
    expect(within(row).getByRole("textbox", { name: "JSON 경로" })).toHaveValue("");
    expect(within(row).getByRole("combobox", { name: "비교" })).toHaveValue("eq");
    expect(within(row).getByRole("textbox", { name: "값" })).toHaveValue("");
    expect(isRed(row)).toBe(false);
    expect(within(row).queryByText(/JSON 경로는/)).not.toBeInTheDocument();
    expect(st().yamlText).toBe(before);
    expect(st().bodyDraftIssues()).toBe(0);
  });

  it("초안이 처음 올바르게 되면 맨 뒤에 쓰고 초안을 지운다", async () => {
    const user = userEvent.setup();
    render(<Host />);
    await user.click(addBtn());
    fireEvent.change(within(line(1)).getByRole("textbox", { name: "JSON 경로" }), {
      target: { value: "$.code" },
    });
    expect(stepAssert()).toEqual([
      { kind: "status", codes: [200] },
      { kind: "body", path: "$.code", op: "eq", value: "" },
    ]);
    expect(st().bodyDrafts).toEqual({});
    // 같은 줄이 계속 보인다(이제 YAML 줄)
    expect(within(line(1)).getByRole("textbox", { name: "JSON 경로" })).toHaveValue("$.code");
  });

  it("건드렸는데 잘못이면 빨강 + 이슈 문구, 세어진다", async () => {
    const user = userEvent.setup();
    render(<Host />);
    await user.click(addBtn());
    // 비교를 바꿔 건드린다(경로는 여전히 빔)
    fireEvent.change(within(line(1)).getByRole("combobox", { name: "비교" }), {
      target: { value: "ne" },
    });
    expect(isRed(line(1))).toBe(true);
    expect(within(line(1)).getByText("JSON 경로는 1–500자여야 합니다")).toBeInTheDocument();
    expect(st().bodyDraftIssues()).toBe(1);
  });

  it("쓰지 않은 초안이 있으면 추가 단추는 비활성(한 번에 한 줄)", async () => {
    const user = userEvent.setup();
    render(<Host />);
    await user.click(addBtn());
    expect(addBtn()).toBeDisabled();
  });

  it("본문 줄 32개면 추가 단추 비활성", () => {
    const lines = Array.from(
      { length: 32 },
      (_, i) => `      - body: { op: contains, value: "x${i}" }`,
    );
    load(`    assert:\n${lines.join("\n")}`);
    render(<Host />);
    expect(addBtn()).toBeDisabled();
  });

  it("초안은 다른 스텝을 골랐다 돌아와도 남는다", () => {
    load('    assert:\n      - body: { op: contains, value: "ok" }');
    const { rerender } = render(<Host />);
    fireEvent.change(within(line(1)).getByRole("textbox", { name: "값" }), {
      target: { value: "" },
    });
    expect(isRed(line(1))).toBe(true);
    rerender(<Host id={ID2} />);
    rerender(<Host id={ID1} />);
    expect(within(line(1)).getByRole("textbox", { name: "값" })).toHaveValue("");
    expect(isRed(line(1))).toBe(true);
    // YAML은 옛 값 그대로
    expect(stepAssert()).toEqual([{ kind: "body", op: "contains", value: "ok" }]);
  });
});

describe("BodyCheckEditor — 대상·비교·값 칸", () => {
  it("대상 「본문 전체」면 비교는 목업 ②의 여섯만", () => {
    load('    assert:\n      - body: { op: contains, value: "x" }');
    render(<Host />);
    const row = line(1);
    expect(within(row).getByRole("combobox", { name: "대상" })).toHaveValue("body");
    expect(within(row).queryByRole("textbox", { name: "JSON 경로" })).not.toBeInTheDocument();
    const ops = within(within(row).getByRole("combobox", { name: "비교" }))
      .getAllByRole("option")
      .map((o) => o.textContent);
    expect(ops).toEqual([
      "비어 있음",
      "비어 있지 않음",
      "포함",
      "포함하지 않음",
      "정규식에 맞음",
      "정규식에 안 맞음",
    ]);
  });

  it("JSON 경로면 비교 열여섯", () => {
    load("    assert:\n      - body: { path: $.a, op: exists }");
    render(<Host />);
    const ops = within(within(line(1)).getByRole("combobox", { name: "비교" })).getAllByRole(
      "option",
    );
    expect(ops).toHaveLength(16);
  });

  it("대상을 본문 전체로 바꾸면 맞지 않는 비교는 「포함」으로, 경로는 지운다", () => {
    load('    assert:\n      - body: { path: $.a, op: eq, value: "x" }');
    render(<Host />);
    fireEvent.change(within(line(1)).getByRole("combobox", { name: "대상" }), {
      target: { value: "body" },
    });
    expect(stepAssert()).toEqual([{ kind: "body", op: "contains", value: "x" }]);
  });

  it("「있음」이면 값 칸이 없다", () => {
    load("    assert:\n      - body: { path: $.a, op: exists }");
    render(<Host />);
    expect(within(line(1)).queryByRole("textbox", { name: "값" })).not.toBeInTheDocument();
    expect(within(line(1)).queryByRole("checkbox")).not.toBeInTheDocument();
  });

  it("비교를 「있음」으로 바꾸면 값과 옵션을 지운다", () => {
    load('    assert:\n      - body: { path: $.a, op: eq, value: "x", trim: true }');
    render(<Host />);
    fireEvent.change(within(line(1)).getByRole("combobox", { name: "비교" }), {
      target: { value: "exists" },
    });
    expect(stepAssert()).toEqual([{ kind: "body", path: "$.a", op: "exists" }]);
  });

  it("「없음」 줄 아래 JSON 아님 안내", () => {
    load("    assert:\n      - body: { path: $.error, op: not_exists }");
    render(<Host />);
    expect(
      within(line(1)).getByText("본문이 JSON이 아니면 이 줄도 실패로 셉니다."),
    ).toBeInTheDocument();
  });

  it("옵션 칸은 비교가 받을 때만 — 정규식은 대소문자만", () => {
    load('    assert:\n      - body: { path: $.m, op: matches, value: "a" }');
    render(<Host />);
    expect(within(line(1)).getByRole("checkbox", { name: "대소문자 무시" })).toBeInTheDocument();
    expect(
      within(line(1)).queryByRole("checkbox", { name: "앞뒤 공백 무시" }),
    ).not.toBeInTheDocument();
  });

  it("앞뒤 공백 무시를 켜면 trim: true로 쓴다", async () => {
    const user = userEvent.setup();
    load('    assert:\n      - body: { path: $.m, op: eq, value: "a" }');
    render(<Host />);
    await user.click(within(line(1)).getByRole("checkbox", { name: "앞뒤 공백 무시" }));
    expect(stepAssert()).toEqual([{ kind: "body", path: "$.m", op: "eq", value: "a", trim: true }]);
  });
});

describe("BodyCheckEditor — 목록 값", () => {
  it("칩 + 「추가」로 원소를 더하고, × 로 뺀다", async () => {
    const user = userEvent.setup();
    load('    assert:\n      - body: { path: $.code, op: one_of, value: ["0000"] }');
    render(<Host />);
    const row = line(1);
    await user.type(within(row).getByRole("textbox", { name: "값 더하기" }), "0001");
    await user.click(within(row).getByRole("button", { name: "추가" }));
    expect(stepAssert()).toEqual([
      { kind: "body", path: "$.code", op: "one_of", value: ["0000", "0001"] },
    ]);
    await user.click(within(line(1)).getByRole("button", { name: "0000 빼기" }));
    expect(stepAssert()).toEqual([{ kind: "body", path: "$.code", op: "one_of", value: ["0001"] }]);
  });

  it("칩 상자는 키보드로 스크롤할 수 있게 tabIndex 0 · max-h", () => {
    load('    assert:\n      - body: { path: $.code, op: one_of, value: ["0000"] }');
    render(<Host />);
    const box = within(line(1)).getByRole("list", { name: "값 목록" });
    expect(box).toHaveAttribute("tabindex", "0");
    expect(box).toHaveClass("max-h-[84px]", "overflow-auto");
  });

  it("긴 값 칩은 줄 폭 안에서 잘라 보이고 전체 글자는 title로", () => {
    const long = "ACCEPTED_PENDING_REVIEW_WITH_A_VERY_LONG_SUFFIX";
    load(`    assert:\n      - body: { path: $.code, op: one_of, value: ["${long}"] }`);
    render(<Host />);
    const chip = within(line(1)).getByRole("listitem");
    expect(chip).toHaveClass("max-w-full");
    const text = within(chip).getByText(long);
    expect(text).toHaveClass("min-w-0", "truncate");
    expect(text).toHaveAttribute("title", long);
  });

  it("× 로 줄을 지우면 다음 줄이 지운 줄의 「값 더하기」 글자를 물려받지 않는다", () => {
    load(
      '    assert:\n      - body: { path: $.a, op: one_of, value: ["1"] }\n      - body: { path: $.b, op: one_of, value: ["2"] }',
    );
    render(<Host />);
    fireEvent.change(within(line(1)).getByRole("textbox", { name: "값 더하기" }), {
      target: { value: "반쯤 친 값" },
    });
    fireEvent.click(within(line(1)).getByRole("button", { name: "본문 검사 1 지우기" }));
    expect(within(line(1)).getByRole("textbox", { name: "JSON 경로" })).toHaveValue("$.b");
    expect(within(line(1)).getByRole("textbox", { name: "값 더하기" })).toHaveValue("");
  });

  it("64개면 「64개 · 더 넣을 수 없음」, 추가 비활성", () => {
    const vals = Array.from({ length: 64 }, (_, i) => `"${1000 + i}"`).join(", ");
    load(`    assert:\n      - body: { path: $.code, op: one_of, value: [${vals}] }`);
    render(<Host />);
    const row = line(1);
    expect(within(row).getByText("64개 · 더 넣을 수 없음")).toBeInTheDocument();
    expect(within(row).getByRole("button", { name: "추가" })).toBeDisabled();
  });
});

describe("BodyCheckEditor — 잘못된 줄은 YAML에 쓰지 않는다 (US5)", () => {
  it("정규식 (?=x) → 줄 빨강 + 문구, setStepBodyCheck 0회, yamlError 없음", () => {
    load('    assert:\n      - body: { path: $.message, op: not_matches, value: "fail" }');
    const before = st().yamlText;
    const spy = spyWrites();
    render(<Host />);
    fireEvent.change(within(line(1)).getByRole("textbox", { name: "값" }), {
      target: { value: "(?=x)" },
    });
    expect(spy).not.toHaveBeenCalled();
    expect(st().yamlError).toBeNull();
    expect(st().yamlText).toBe(before);
    expect(isRed(line(1))).toBe(true);
    const msg = within(line(1)).getByText(
      (_, el) =>
        el?.tagName === "P" &&
        el.textContent === "이 정규식은 쓸 수 없습니다 — 앞뒤 살피기((?=·(?!)는 지원하지 않습니다.",
    );
    expect(msg.querySelectorAll("code")).toHaveLength(2);
    expect(within(line(1)).getByRole("textbox", { name: "값" })).toHaveAttribute(
      "aria-invalid",
      "true",
    );
    expect(st().bodyDraftIssues()).toBe(1);
    // 고치면 쓰고 초안이 사라진다
    fireEvent.change(within(line(1)).getByRole("textbox", { name: "값" }), {
      target: { value: "ok" },
    });
    expect(spy).toHaveBeenCalledTimes(1);
    expect(stepAssert()).toEqual([
      { kind: "body", path: "$.message", op: "not_matches", value: "ok" },
    ]);
    expect(st().bodyDraftIssues()).toBe(0);
    expect(isRed(line(1))).toBe(false);
  });

  it("UI가 못 잡는 정규식 오류 `(`는 YAML에 쓴다(서버가 막는다)", () => {
    load('    assert:\n      - body: { path: $.m, op: matches, value: "a" }');
    render(<Host />);
    fireEvent.change(within(line(1)).getByRole("textbox", { name: "값" }), {
      target: { value: "(" },
    });
    expect(stepAssert()).toEqual([{ kind: "body", path: "$.m", op: "matches", value: "(" }]);
  });
});

describe("BodyCheckEditor — 지우기", () => {
  it("× → 그 줄만 지운다", async () => {
    const user = userEvent.setup();
    load(
      '    assert:\n      - status: 200\n      - body: { op: contains, value: "a" }\n      - body: { op: contains, value: "b" }',
    );
    render(<Host />);
    await user.click(screen.getByRole("button", { name: "본문 검사 1 지우기" }));
    expect(stepAssert()).toEqual([
      { kind: "status", codes: [200] },
      { kind: "body", op: "contains", value: "b" },
    ]);
  });

  it("쓰지 않은 초안의 × 는 초안만 버린다", async () => {
    const user = userEvent.setup();
    load("    assert: []");
    const before = st().yamlText;
    render(<Host />);
    await user.click(addBtn());
    await user.click(screen.getByRole("button", { name: "본문 검사 1 지우기" }));
    expect(screen.queryByRole("group", { name: "본문 검사 1" })).not.toBeInTheDocument();
    expect(st().bodyDrafts).toEqual({});
    expect(st().yamlText).toBe(before);
  });
});

describe("BodyCheckEditor — 시나리오 전체 정규식 줄 상한 64 (F8)", () => {
  const ID3 = "01HX0000000000000000000003"; // 준비 스텝
  const ID4 = "01HX0000000000000000000004"; // 반복
  const ID5 = "01HX0000000000000000000005"; // 반복 안 스텝
  const regexLines = (n: number, indent: string) =>
    Array.from(
      { length: n },
      (_, i) => `${indent}- body: { op: ${i % 2 ? "not_matches" : "matches"}, value: "r${i}" }`,
    ).join("\n");
  /** 준비 20 + 스텝 a `top` + 반복 안 20 = 정규식 줄 40+top. 스텝 a의 1번 줄은 「있음」(정규식 아님). */
  const budgetYaml = (top: number) => `version: 1
name: "budget"
cookie_jar: auto
variables: {}
setup:
  steps:
    - id: "${ID3}"
      name: "s"
      type: http
      request:
        method: GET
        url: "/s"
      assert:
${regexLines(20, "        ")}
steps:
  - id: "${ID1}"
    name: "a"
    type: http
    request:
      method: GET
      url: "/a"
    assert:
      - body: { path: $.code, op: exists }
${regexLines(top, "      ")}
  - id: "${ID4}"
    name: "l"
    type: loop
    repeat: 1
    do:
      - id: "${ID5}"
        name: "in"
        type: http
        request:
          method: GET
          url: "/in"
        assert:
${regexLines(20, "          ")}
`;
  const loadBudget = (top: number) => {
    useScenarioEditor.setState(useScenarioEditor.getInitialState());
    st().loadFromString(budgetYaml(top));
    expect(st().model).not.toBeNull();
    expect(stepAssert()).toHaveLength(1 + top);
  };
  const CAP = "정규식 검사 줄은 시나리오 전체에서 64개까지입니다";
  /** 새 줄을 더해 「정규식과 맞음」·경로 $.m으로 만든다(줄 규칙으로는 올바른 줄). */
  const addRegexLine = async (n: number) => {
    const user = userEvent.setup();
    await user.click(addBtn());
    fireEvent.change(within(line(n)).getByRole("combobox", { name: "비교" }), {
      target: { value: "matches" },
    });
    fireEvent.change(within(line(n)).getByRole("textbox", { name: "JSON 경로" }), {
      target: { value: "$.m" },
    });
  };

  it("63개에서 새 정규식 줄 → 64번째는 쓴다", async () => {
    loadBudget(23);
    render(<Host />);
    await addRegexLine(25);
    expect(stepAssert()).toHaveLength(25);
    expect(stepAssert()[24]).toEqual({ kind: "body", path: "$.m", op: "matches", value: "" });
    expect(st().bodyDrafts).toEqual({});
    expect(screen.queryByText(CAP)).not.toBeInTheDocument();
  });

  it("64개에서 새 정규식 줄 → 65번째는 쓰지 않고 빨강 + 문구, 고칠 곳으로 센다", async () => {
    loadBudget(24);
    const before = st().yamlText;
    render(<Host />);
    await addRegexLine(26);
    expect(st().yamlText).toBe(before);
    expect(stepAssert()).toHaveLength(25);
    expect(isRed(line(26))).toBe(true);
    expect(within(line(26)).getByText(CAP)).toBeInTheDocument();
    expect(within(line(26)).getByRole("combobox", { name: "비교" })).toHaveAttribute(
      "aria-invalid",
      "true",
    );
    expect(st().bodyDraftIssues()).toBe(1);
    expect(st().bodyDraftIssueStepIds()).toEqual([ID1]);
    // 정규식이 아닌 비교로 바꾸면 쓴다
    fireEvent.change(within(line(26)).getByRole("combobox", { name: "비교" }), {
      target: { value: "exists" },
    });
    expect(stepAssert()).toHaveLength(26);
    expect(st().bodyDraftIssues()).toBe(0);
  });

  it("64개에서 정규식 아닌 줄의 비교를 정규식으로 바꾸면 쓰지 않는다", () => {
    loadBudget(24);
    const before = st().yamlText;
    const spy = spyWrites();
    render(<Host />);
    fireEvent.change(within(line(1)).getByRole("combobox", { name: "비교" }), {
      target: { value: "not_matches" },
    });
    expect(spy).not.toHaveBeenCalled();
    expect(st().yamlText).toBe(before);
    expect(isRed(line(1))).toBe(true);
    expect(within(line(1)).getByText(CAP)).toBeInTheDocument();
    expect(st().bodyDraftIssues()).toBe(1);
  });

  it("막힌 초안은 다른 곳에서 정규식 줄이 줄면 바로 쓴다(열려 있는 스텝)", async () => {
    loadBudget(24);
    render(<Host />);
    await addRegexLine(26);
    expect(stepAssert()).toHaveLength(25);
    act(() => st().setStepBodyCheck(ID3, 0, null)); // 준비 스텝 정규식 줄 하나 지우기 → 63
    expect(stepAssert()).toHaveLength(26);
    expect(stepAssert()[25]).toEqual({ kind: "body", path: "$.m", op: "matches", value: "" });
    expect(st().bodyDrafts).toEqual({});
    expect(st().bodyDraftIssues()).toBe(0);
  });

  it("막힌 정규식 초안은 상한 아래가 되어도 쓰기 전까지 고칠 곳으로 센다 — 그 스텝을 열면 쓴다", () => {
    loadBudget(24);
    const draft = { kind: "body" as const, path: "$.m", op: "matches" as const, value: "" };
    st().setBodyDraft(ID1, 25, draft);
    expect(st().bodyDraftIssues()).toBe(1);
    st().setStepBodyCheck(ID3, 0, null); // 63 — 에디터가 닫혀 있어 아직 YAML에 없다
    expect(stepAssert()).toHaveLength(25);
    expect(st().bodyDraftIssues()).toBe(1);
    expect(st().bodyDraftIssueStepIds()).toEqual([ID1]);
    render(<Host />);
    expect(stepAssert()).toHaveLength(26);
    expect(st().bodyDraftIssues()).toBe(0);
  });

  it("정규식 줄을 정규식 줄로 고치는 것은 막지 않는다 — YAML로 이미 넘은 시나리오도(서버가 저장 때 막는다)", () => {
    loadBudget(25); // 65개
    render(<Host />);
    fireEvent.change(within(line(2)).getByRole("textbox", { name: "값" }), {
      target: { value: "z" },
    });
    expect(stepAssert()[1]).toEqual({ kind: "body", op: "matches", value: "z" });
    fireEvent.change(within(line(3)).getByRole("combobox", { name: "비교" }), {
      target: { value: "matches" },
    });
    expect(stepAssert()[2]).toEqual({ kind: "body", op: "matches", value: "r1" });
    expect(isRed(line(2))).toBe(false);
    expect(st().bodyDraftIssues()).toBe(0);
  });
});
