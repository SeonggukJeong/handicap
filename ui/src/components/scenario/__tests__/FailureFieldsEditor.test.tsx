import { useLayoutEffect } from "react";
import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import { AssertEditor } from "../AssertEditor";
import { FailureFieldsEditor } from "../FailureFieldsEditor";
import { useScenarioEditor } from "../../../scenario/store";
import { bodyDraftBlockedText } from "../../../scenario/bodyDraftBlocked";
import type { HttpStep } from "../../../scenario/model";

const ID1 = "01HX0000000000000000000001";
const ID2 = "01HX0000000000000000000002";

function yamlOf(extra1: string, setupExtra = "") {
  return `version: 1
name: "demo"
cookie_jar: auto
variables: {}
${setupExtra === "" ? "" : `setup:\n  steps:\n    - id: "${ID2}"\n      name: "p"\n      type: http\n      request:\n        method: GET\n        url: "/p"\n${setupExtra}`}steps:
  - id: "${ID1}"
    name: "a"
    type: http
    request:
      method: GET
      url: "/a"
${extra1}`;
}

const st = () => useScenarioEditor.getState();

function load(extra1: string, setupExtra = "") {
  useScenarioEditor.setState(useScenarioEditor.getInitialState());
  st().loadFromString(yamlOf(extra1, setupExtra));
  expect(st().model).not.toBeNull();
  expect(st().yamlError).toBeNull();
}

function Host({ id = ID1 }: { id?: string }) {
  const model = useScenarioEditor((s) => s.model);
  const all = [...(model!.setup?.steps ?? []), ...model!.steps];
  const step = all.find((s) => s.id === id) as HttpStep;
  const inSetup = (model!.setup?.steps ?? []).some((s) => s.id === id);
  return (
    <div>
      <FailureFieldsEditor step={step} inSetup={inSetup} />
      <button type="button">밖</button>
    </div>
  );
}

const fields = (id = ID1) => {
  const m = st().model!;
  const s = [...(m.setup?.steps ?? []), ...m.steps].find((x) => x.id === id) as HttpStep;
  return s.failure_fields;
};
const codeInput = () => screen.getByLabelText("코드 칸 JSON 경로");
const msgInput = () => screen.getByLabelText("메시지 칸 JSON 경로");
const openBtn = () => screen.getByRole("button", { name: "+ 코드 칸 고르기" });

const BOTH = `    failure_fields:
      code: $.code
      message: $.message
`;

describe("FailureFieldsEditor", () => {
  beforeEach(() => window.localStorage.clear());

  it("closed_by_default: 칸 없는 스텝은 접혀 있다", () => {
    load("");
    render(<Host />);
    expect(screen.getByText("실패 응답에서 모을 칸")).toBeInTheDocument();
    expect(screen.getByText("모으지 않음")).toBeInTheDocument();
    expect(openBtn()).toBeInTheDocument();
    expect(screen.queryByRole("textbox")).toBeNull();
  });

  it("open_focuses_code: 단추를 누르면 코드 칸에 포커스, 메시지 칸은 잠기고 YAML은 그대로", async () => {
    const user = userEvent.setup();
    load("");
    const before = st().yamlText;
    render(<Host />);
    await user.click(openBtn());
    expect(codeInput()).toHaveFocus();
    expect(msgInput()).toBeDisabled();
    expect(st().yamlText).toBe(before);
  });

  it("stays_open_on_blur: 열고 비운 채 묶음 밖으로 나가도 접히지 않는다", async () => {
    const user = userEvent.setup();
    load("");
    render(<Host />);
    await user.click(openBtn());
    await user.tab(); // 코드 칸 → (메시지 칸은 disabled) → 밖 단추 쪽
    await user.tab();
    expect(codeInput()).toBeInTheDocument();
    expect(msgInput()).toBeInTheDocument();
  });

  it("focus_through_is_noop: 칸이 든 스텝을 지나가도 YAML은 바이트 그대로", async () => {
    const user = userEvent.setup();
    load(`    failure_fields:\n      code: $.code  # 주석\n`);
    const before = st().yamlText;
    render(<Host />);
    await user.click(codeInput());
    await user.tab();
    await user.tab();
    expect(st().yamlText).toBe(before);
  });

  it("writes_on_change: 칠 때마다 모델에 쓴다", async () => {
    const user = userEvent.setup();
    load("");
    render(<Host />);
    await user.click(openBtn());
    await user.type(codeInput(), "$.code");
    expect(fields()).toEqual({ code: "$.code" });
    expect(codeInput()).toHaveFocus();
    await user.type(msgInput(), "$.message");
    expect(fields()).toEqual({ code: "$.code", message: "$.message" });
  });

  it("invalid_path_marks_and_holds: 잘못된 경로는 빨갛게 표시하고 모델은 그대로", async () => {
    const user = userEvent.setup();
    load("");
    render(<Host />);
    await user.click(openBtn());
    await user.type(codeInput(), "$..a..b");
    expect(codeInput()).toHaveAttribute("aria-invalid", "true");
    expect(screen.getByText(/읽을 수 없거나 쓸 수 없는 문법/)).toBeInTheDocument();
    expect(codeInput()).toHaveAccessibleDescription(/읽을 수 없거나 쓸 수 없는 문법/);
    // 한 글자씩 치므로 모델에는 마지막으로 올바랐던 `$..a`가 남고, 잘못된 `$..a..b`는 쓰이지 않는다.
    expect(fields()).toEqual({ code: "$..a" });
    expect(st().yamlText).not.toContain("..b");
    expect(st().failureFieldDraftIssueStepIds()).toEqual([ID1]);
  });

  it("code_cleared_keeps_message_draft: 코드를 지우면 키는 없고 메시지 초안·노란 안내가 남는다", async () => {
    const user = userEvent.setup();
    load(BOTH);
    render(<Host />);
    await user.clear(codeInput());
    expect(st().yamlText).not.toContain("failure_fields");
    expect(
      screen.getByText(
        "코드 칸이 비어 있어 모으지 않습니다. 코드 칸을 채우면 메시지 칸도 함께 저장됩니다.",
      ),
    ).toBeInTheDocument();
    expect(msgInput()).toBeDisabled();
    expect(msgInput()).toHaveValue("$.message");
  });

  it("remove_button_clears_key: 모으지 않기는 키를 지우고 접는다", async () => {
    const user = userEvent.setup();
    load(BOTH);
    render(<Host />);
    await user.click(screen.getByRole("button", { name: "모으지 않기" }));
    expect(st().yamlText).not.toContain("failure_fields");
    expect(openBtn()).toBeInTheDocument();
  });

  it("remove_button_drops_bad_draft: 칸 없는 스텝의 잘못된 초안도 모으지 않기로 버린다", async () => {
    const user = userEvent.setup();
    load("");
    render(<Host />);
    await user.click(openBtn());
    await user.type(codeInput(), "$..a..b");
    expect(bodyDraftBlockedText(st())).not.toBeNull();
    await user.click(screen.getByRole("button", { name: "모으지 않기" }));
    expect(openBtn()).toBeInTheDocument();
    expect(bodyDraftBlockedText(st())).toBeNull();
  });

  it("erase_code_only_stays_open: 코드만 있던 스텝에서 코드를 다 지워도 칸이 남아 다시 칠 수 있다", async () => {
    const user = userEvent.setup();
    load(`    failure_fields:\n      code: $.c\n`);
    render(<Host />);
    await user.clear(codeInput());
    expect(fields()).toBeUndefined();
    expect(codeInput()).toBeInTheDocument();
    expect(msgInput()).toBeInTheDocument();
    expect(codeInput()).toHaveFocus();
    await user.type(codeInput(), "$.d");
    expect(st().yamlText).toContain("code: $.d");
  });

  it("message_null_yaml: message: null 스텝도 메시지를 치면 줄 하나", async () => {
    const user = userEvent.setup();
    load(`    failure_fields:\n      code: $.c\n      message: null\n`);
    render(<Host />);
    expect(msgInput()).toHaveValue("");
    await user.type(msgInput(), "$.m");
    expect(fields()).toEqual({ code: "$.c", message: "$.m" });
    expect(st().yamlText.match(/message:/g)).toHaveLength(1);
  });

  it("locked_disables: 깨진 YAML에서는 단추·입력이 잠긴다", () => {
    load("");
    act(() => {
      st().setPendingYamlText("steps: [");
      st().commitPendingYaml();
    });
    expect(st().yamlError).not.toBeNull();
    const { unmount } = render(<Host />);
    expect(openBtn()).toBeDisabled();
    unmount();
    load(BOTH);
    act(() => {
      st().setPendingYamlText("steps: [");
      st().commitPendingYaml();
    });
    render(<Host />);
    expect(codeInput()).toBeDisabled();
    expect(msgInput()).toBeDisabled();
    expect(screen.getByRole("button", { name: "모으지 않기" })).toBeDisabled();
  });

  it("locked_disables_setup: 깨진 YAML에서는 칸 지우기도 잠긴다", () => {
    load("", BOTH.replace(/^ {4}/gm, "      "));
    act(() => {
      st().setPendingYamlText("steps: [");
      st().commitPendingYaml();
    });
    render(<Host id={ID2} />);
    expect(screen.getByRole("button", { name: "칸 지우기" })).toBeDisabled();
  });

  it("step_switch_resets_open: 다른 스텝으로 바꾸면 첫 렌더부터 접혀 있다", async () => {
    const user = userEvent.setup();
    useScenarioEditor.setState(useScenarioEditor.getInitialState());
    st().loadFromString(`version: 1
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
  - id: "${ID2}"
    name: "b"
    type: http
    request:
      method: GET
      url: "/b"
`);
    st().select(ID1);
    function Switch() {
      const model = useScenarioEditor((x) => x.model);
      const sel = useScenarioEditor((x) => x.selectedStepId);
      const step = model!.steps.find((x) => x.id === sel) as HttpStep;
      return (
        <>
          <AssertEditor step={step} inSetup={false} />
          <Probe id={sel} />
        </>
      );
    }
    // 커밋 직후(passive effect보다 먼저) DOM을 본다 — effect로 접으면 한 렌더 동안 이전 스텝의 열림이 비친다.
    const seen: Array<[string | null, boolean]> = [];
    function Probe({ id }: { id: string | null }) {
      useLayoutEffect(() => {
        seen.push([id, screen.queryByLabelText("코드 칸 JSON 경로") !== null]);
      });
      return null;
    }
    render(<Switch />);
    await user.click(openBtn());
    expect(codeInput()).toBeInTheDocument();
    act(() => st().select(ID2));
    expect(screen.queryByLabelText("코드 칸 JSON 경로")).toBeNull();
    expect(openBtn()).toBeInTheDocument();
    expect(seen.filter(([id]) => id === ID2).every(([, open]) => !open)).toBe(true);
    expect(seen.some(([id]) => id === ID2)).toBe(true);
  });

  it("setup_warning_and_clear_fields: 칸 든 준비 스텝은 경고와 요약, 칸 지우기로 묶음째 사라진다", async () => {
    const user = userEvent.setup();
    load("", BOTH.replace(/^ {4}/gm, "      "));
    render(<Host id={ID2} />);
    expect(
      screen.getByText(
        "준비 스텝에서는 실패 응답 칸을 모을 수 없습니다. 이대로는 저장·실행이 막힙니다.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByText("코드 $.code · 메시지 $.message")).toBeInTheDocument();
    expect(bodyDraftBlockedText(st())).not.toBeNull();
    await user.click(screen.getByRole("button", { name: "칸 지우기" }));
    expect(fields(ID2)).toBeUndefined();
    expect(screen.queryByText("실패 응답에서 모을 칸")).toBeNull();
    expect(bodyDraftBlockedText(st())).toBeNull();
  });

  it("setup_no_fields_renders_nothing: 칸 없는 준비 스텝에는 아무것도 보이지 않는다", () => {
    load("", "      assert: []\n");
    const { container } = render(<Host id={ID2} />);
    expect(screen.queryByText(/실패 응답에서 모을 칸/)).toBeNull();
    expect(container.querySelector(".border-t")).toBeNull();
  });
});
