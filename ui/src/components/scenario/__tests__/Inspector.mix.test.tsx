import { act, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { stringify } from "yaml";
import { ko } from "../../../i18n/ko";
import { findMix, type Step } from "../../../scenario/model";
import { useScenarioEditor } from "../../../scenario/store";
import { EditorShell } from "../EditorShell";
import { FlowOutline } from "../FlowOutline";
import { Inspector } from "../Inspector";

vi.mock("../MonacoYamlView", () => ({ MonacoYamlView: () => <div data-testid="yaml-view" /> }));

const id = (n: number) => `01HX${String(n).padStart(22, "0")}`;
const extracts = (names: string[]) => names.map((v) => ({ var: v, from: "body", path: "$.v" }));
const http = (n: number, name: string, url = `/${n}`, extract: string[] = []) => ({
  id: id(n),
  name,
  type: "http",
  request: { method: "GET", url },
  extract: extracts(extract),
});
const blank = (n: number) => ({
  id: id(n),
  name: "새 요청",
  type: "http",
  request: { method: "GET", url: "" },
});
const loop = (n: number, name: string, ...steps: unknown[]) => ({
  id: id(n),
  name,
  type: "loop",
  repeat: 2,
  do: steps,
});
const cond = (left = "a") => ({ left, op: "eq", right: "1" });
const iff = (n: number, name: string, then: unknown[], rest: object = {}) => ({
  id: id(n),
  name,
  type: "if",
  cond: cond(),
  then,
  ...rest,
});
const par = (n: number, name: string, ...branches: unknown[][]) => ({
  id: id(n),
  name,
  type: "parallel",
  branches: branches.map((steps, i) => ({ name: `b${i + 1}`, steps })),
});
const flow = (name: string, ...steps: unknown[]) => ({ name, steps });
const MIX = id(90);
const mix = (...flows: unknown[]) => ({ id: MIX, name: "하는 일", type: "mix", flows });
const RACE = [
  http(1, "오늘 경주 확인"),
  mix(
    flow("경주 목록 보기", http(2, "경주 목록")),
    flow("배당률 보기", http(3, "배당률")),
    flow("구매", http(4, "배당률 조회"), http(5, "구매하기")),
  ),
  http(6, "로그 남기기"),
];
const fifty = () =>
  Array.from({ length: 50 }, (_, i) => flow(`흐름 ${i + 1}`, http(100 + i, `요청 ${i + 1}`)));

const st = () => useScenarioEditor.getState();
const yamlOf = (steps: unknown[], extra: object = {}) =>
  stringify({ version: 1, name: "t", ...extra, steps });
function load(steps: unknown[], extra: object = {}) {
  st().loadFromString(yamlOf(steps, extra));
  expect(st().yamlError).toBeNull();
}
function open(steps: unknown[], n: number, extra: object = {}) {
  load(steps, extra);
  st().select(id(n));
  return render(<Inspector />);
}
function breakYaml() {
  st().setPendingYamlText("version: [");
  st().commitPendingYaml();
  expect(st().yamlError).not.toBeNull();
}
const flows = () => findMix(st().model!.steps)!.flows;
const flowNames = () => flows().map((f) => f.name);
const names = (steps: ReadonlyArray<Step>) => steps.map((s) => s.name);
const top = () => names(st().model!.steps);
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const nameField = (n: number) => screen.getByRole("textbox", { name: `${n}번째 흐름 이름` });
const nameValues = () =>
  screen
    .getAllByRole("textbox", { name: /번째 흐름 이름$/ })
    .map((e) => (e as HTMLInputElement).value);
const tokens = (el: Element) => el.className.split(/\s+/);

const MODES: [string, string | null][] = [
  ["기본", null],
  ["넓게 보기", ko.editor.wideToggleAria],
  ["변수 넓게", ko.editor.varsWideToggleAria],
];
/** 에디터 전체를 그 보기로 열고 스텝을 고른다. */
async function start(steps: unknown[], toggle: string | null, row: string, extra: object = {}) {
  const user = userEvent.setup();
  render(<EditorShell initialYaml={yamlOf(steps, extra)} />);
  if (toggle !== null) await user.click(button(toggle));
  await user.click(screen.getByRole("option", { name: `스텝: ${row}` }));
  return user;
}

beforeEach(() => {
  window.localStorage.clear();
  useScenarioEditor.setState(useScenarioEditor.getInitialState());
});

describe("흐름 고치기", () => {
  it("제목·안내·흐름마다 이름과 순서·지우기 단추, 안의 스텝 차례", () => {
    open(RACE, 90);
    expect(screen.getByRole("heading", { name: "흐름 나누기" })).toBeInTheDocument();
    expect(screen.getByLabelText("이름")).toHaveValue("하는 일");
    expect(
      screen.getByText(
        "시나리오를 한 번 반복할 때마다 아래 흐름 중 하나만 실행합니다. 요청을 얼마나 보낼지는 실행 창에서 정하고, 정하지 않으면 흐름을 차례로 똑같이 실행합니다.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByText("흐름 3개")).toBeInTheDocument();
    expect(nameValues()).toEqual(["경주 목록 보기", "배당률 보기", "구매"]);
    expect(screen.getByText("배당률 조회 → 구매하기")).toHaveAttribute(
      "title",
      "배당률 조회 → 구매하기",
    );
    expect(button("구매 지우기")).toHaveTextContent(/^지우기$/);
    expect(button("경주 목록 보기 위로")).toBeDisabled();
    expect(button("경주 목록 보기 아래로")).toBeEnabled();
    expect(button("구매 위로")).toBeEnabled();
    expect(button("구매 아래로")).toBeDisabled();
    expect(button("+ 흐름 추가")).toBeEnabled();
    expect(screen.queryByText("흐름은 50개까지 둘 수 있습니다.")).not.toBeInTheDocument();
  });

  it("이름을 고치면 아웃라인 머리도 바뀐다", () => {
    load(RACE);
    st().select(MIX);
    render(
      <>
        <FlowOutline />
        <Inspector />
      </>,
    );
    fireEvent.change(screen.getByLabelText("이름"), { target: { value: "사용자 종류" } });
    expect(screen.getByRole("option", { name: "스텝: 사용자 종류" })).toBeInTheDocument();
  });

  it("+ 흐름 추가를 누르면 새 이름 칸에 초점이 간다", async () => {
    const user = userEvent.setup();
    render(<EditorShell initialYaml={yamlOf(RACE)} />);
    await user.click(screen.getByRole("option", { name: "스텝: 하는 일" }));
    await user.click(document.querySelector("[data-flow-add]")!);
    expect(flowNames()).toEqual(["경주 목록 보기", "배당률 보기", "구매", "흐름 4"]);
    const field = nameField(4) as HTMLInputElement;
    expect(field).toHaveFocus();
    expect([field.selectionStart, field.selectionEnd]).toEqual([0, 4]);
  });

  it("50개면 더 만들 수 없고 이유가 보인다", () => {
    open([mix(...fifty())], 90);
    expect(button("+ 흐름 추가")).toBeDisabled();
    expect(screen.getByText("흐름은 50개까지 둘 수 있습니다.")).toBeInTheDocument();
  });

  it.each([
    ["", "흐름 이름을 적어 주세요"],
    ["   ", "흐름 이름을 적어 주세요"],
    ["배당률 보기", "2번째 흐름과 이름이 같습니다"],
    ["배당률 보기 ", "2번째 흐름과 이름이 같습니다"],
    ["가".repeat(101), "이름은 100자까지입니다"],
    ["구\u202e매", "쓸 수 없는 글자(제어·방향 제어·줄 구분 문자)가 있습니다"],
  ])("name_errors_show_while_typing: %j", (value, problem) => {
    open(RACE, 90);
    const text = `${problem} — 지금 이름은 「구매」 그대로입니다`;
    const before = st().yamlText;
    fireEvent.change(nameField(3), { target: { value } });
    const error = screen.getByText(text);
    expect(nameField(3)).toHaveAccessibleDescription(text);
    expect(nameField(3)).toBeInvalid();
    expect(st().yamlText).toBe(before);
    const lines = screen.getAllByText(/→|^경주 목록$|^배당률$|그대로입니다$/).length;
    fireEvent.blur(nameField(3));
    expect(error).toBeInTheDocument();
    expect(nameField(3)).toHaveValue(value);
    expect(screen.getAllByText(/→|^경주 목록$|^배당률$|그대로입니다$/)).toHaveLength(lines);
    expect(st().yamlText).toBe(before);
  });

  it("올바른 이름은 칸을 떠날 때 앞뒤 공백을 떼고 들어간다", () => {
    open(RACE, 90);
    fireEvent.change(nameField(3), { target: { value: "  구매까지 " } });
    expect(flowNames()[2]).toBe("구매");
    expect(nameField(3)).toBeValid();
    fireEvent.blur(nameField(3));
    expect(flowNames()[2]).toBe("구매까지");
    expect(nameField(3)).toHaveValue("구매까지");
    // 공백만 붙인 자기 이름은 바뀐 것이 없다.
    const before = st().yamlText;
    fireEvent.change(nameField(3), { target: { value: "구매까지 " } });
    expect(nameField(3)).toBeValid();
    fireEvent.blur(nameField(3));
    expect(nameField(3)).toHaveValue("구매까지");
    expect(st().yamlText).toBe(before);
  });

  describe("남겨 둔 이름", () => {
    const AB = [mix(flow("A", http(2, "a")), flow("B", http(3, "b")))];
    /** 칸에 적고 칸을 떠난다. */
    async function leave(user: ReturnType<typeof userEvent.setup>, n: number, value: string) {
      await user.clear(nameField(n));
      await user.type(nameField(n), value);
      await user.click(screen.getByRole("heading", { name: "흐름 나누기" }));
    }
    /** 저장된 이름이 이것이고, 칸도 같은 이름을 오류 없이 보인다. */
    const expectSaved = (...want: string[]) => {
      expect(flowNames()).toEqual(want);
      expect(nameValues()).toEqual(want);
      expect(screen.queryByRole("alert")).not.toBeInTheDocument();
      want.forEach((_, i) => expect(nameField(i + 1)).toBeValid());
    };

    it("겹치던 흐름의 이름이 바뀌면 들어간다", async () => {
      const user = userEvent.setup();
      open(AB, 90);
      await leave(user, 1, "B");
      expect(flowNames()).toEqual(["A", "B"]);
      expect(nameField(1)).toBeInvalid();
      await leave(user, 2, "C");
      expectSaved("B", "C");
    });

    it.each([
      ["아래", [flow("A", http(2, "a")), flow("B", http(3, "b"))], 1],
      ["위", [flow("B", http(3, "b")), flow("A", http(2, "a"))], 2],
    ])("겹치던 %s 흐름을 지우면 들어간다", async (_where, two, row) => {
      const user = userEvent.setup();
      open([mix(...two)], 90);
      await leave(user, row, "B");
      await user.click(button("B 지우기"));
      await user.click(
        within(screen.getByRole("dialog")).getByRole("button", { name: "흐름 지우기" }),
      );
      expectSaved("B");
      expect(names(flows()[0].steps)).toEqual(["a"]);
    });

    it.each([
      [1, "B", 2, "A"],
      [2, "A", 1, "B"],
    ])("두 이름을 맞바꾼다: %i번째 먼저", async (first, a, second, b) => {
      const user = userEvent.setup();
      open(AB, 90);
      await leave(user, first, a);
      await leave(user, second, b);
      expectSaved("B", "A");
      expect(names(flows()[0].steps)).toEqual(["a"]);
    });

    it("둘이 같은 이름을 기다리면 하나만 들어가고 다른 하나는 오류를 보인다", async () => {
      const user = userEvent.setup();
      open([mix(...["A", "B", "C"].map((n, i) => flow(n, http(2 + i, n.toLowerCase()))))], 90);
      await leave(user, 1, "C");
      await leave(user, 2, "C");
      await leave(user, 3, "D");
      expect(flowNames()).toEqual(["C", "B", "D"]);
      expect(nameValues()).toEqual(["C", "C", "D"]);
      expect(nameField(2)).toHaveAccessibleDescription(
        "1번째 흐름과 이름이 같습니다 — 지금 이름은 「B」 그대로입니다",
      );
      expect(nameField(1)).toBeValid();
    });

    it("YAML 창에서 겹치던 이름을 바꿔도 들어가고, 자기 이름을 바꾸면 초안을 버린다", async () => {
      const user = userEvent.setup();
      const rename = (from: string, to: string) =>
        act(() => {
          st().setPendingYamlText(st().yamlText.replace(`name: ${from}\n`, `name: ${to}\n`));
          st().commitPendingYaml();
        });
      const { unmount } = open(AB, 90);
      await leave(user, 1, "B");
      rename("B", "C");
      expectSaved("B", "C");
      unmount();
      open(AB, 90);
      await leave(user, 1, "B");
      rename("A", "Q");
      expectSaved("Q", "B");
      rename("Q", "A");
      expectSaved("A", "B");
    });

    it("옛 이름을 다시 적으면 바뀌는 것이 없다", async () => {
      const user = userEvent.setup();
      open(AB, 90);
      const before = st().yamlText;
      await leave(user, 1, "B");
      await leave(user, 1, "A");
      expectSaved("A", "B");
      expect(st().yamlText).toBe(before);
    });

    it("적고 있는 칸은 겹치던 이름이 없어져도 저장하지 않는다", async () => {
      const user = userEvent.setup();
      open(AB, 90);
      await user.clear(nameField(1));
      await user.type(nameField(1), "B");
      act(() => st().renameFlows([{ index: 1, name: "C" }]));
      expect(flowNames()).toEqual(["A", "C"]);
      await user.type(nameField(1), "2");
      await user.tab();
      expectSaved("B2", "C");
    });

    it("문서가 받지 않는 이름이면 지금 이름으로 돌아온다", async () => {
      const user = userEvent.setup();
      st().loadFromString(
        yamlOf(AB).replace("name: A\n", "name: &n A\n").replace("name: a\n", "name: *n\n"),
      );
      expect(st().yamlError).toBeNull();
      st().select(MIX);
      render(<Inspector />);
      await leave(user, 1, "X");
      expectSaved("A", "B");
    });

    it("적지 않고 칸을 떠나면 손으로 쓴 빈칸도 그대로다", async () => {
      const user = userEvent.setup();
      open([mix(flow("A ", http(2, "a")), flow("B", http(3, "b")))], 90);
      const before = st().yamlText;
      expect(flowNames()).toEqual(["A ", "B"]);
      await user.click(nameField(1));
      await user.tab();
      expect(st().yamlText).toBe(before);
      await user.type(nameField(1), "x{Backspace}");
      await user.tab();
      expect(st().yamlText).toBe(before);
      await leave(user, 2, "C");
      expect(flowNames()).toEqual(["A ", "C"]);
    });
  });

  it("이름을 고치고 바로 같은 줄 단추를 눌러도 그 클릭이 먹는다", async () => {
    const user = userEvent.setup();
    open(RACE, 90);
    await user.clear(nameField(3));
    await user.type(nameField(3), "사기");
    await user.click(button("구매 위로"));
    expect(flowNames()).toEqual(["경주 목록 보기", "사기", "배당률 보기"]);
  });

  it("순서를 바꾸면 칸의 값도 따라 바뀌고 앞 줄의 초안이 남지 않는다", async () => {
    const user = userEvent.setup();
    open(RACE, 90);
    await user.click(button("구매 위로"));
    expect(nameValues()).toEqual(["경주 목록 보기", "구매", "배당률 보기"]);
    await user.click(button("경주 목록 보기 아래로"));
    expect(nameValues()).toEqual(["구매", "경주 목록 보기", "배당률 보기"]);
    await user.clear(nameField(1));
    expect(nameField(1)).toBeInvalid();
    await user.click(button("구매 아래로"));
    expect(nameValues()).toEqual(["경주 목록 보기", "구매", "배당률 보기"]);
    expect(screen.queryByText(/그대로입니다/)).not.toBeInTheDocument();
  });

  it("YAML이 깨져 있으면 칸과 단추가 모두 막힌다", () => {
    load(RACE);
    st().select(MIX);
    breakYaml();
    render(<Inspector />);
    const panel = screen.getByRole("complementary", { name: ko.editor.inspectorAria });
    for (const el of [
      ...within(panel).getAllByRole("button"),
      ...within(panel).getAllByRole("textbox"),
    ])
      expect(el).toBeDisabled();
  });
});

describe("지우기", () => {
  const dialog = (name: string) => screen.getByRole("dialog", { name });
  const inDialog = (name: string) =>
    within(screen.getByRole("dialog")).getByRole("button", { name });
  /** 창 본문의 글을 문단·항목마다. */
  const dialogTexts = () =>
    [...screen.getByRole("dialog").querySelectorAll("p, li")].map((e) => e.textContent);
  const noDialog = () => expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

  it("흐름: 안의 스텝을 보여 주고, 취소하면 그대로며 누른 단추에 초점", async () => {
    const user = userEvent.setup();
    open(RACE, 90);
    await user.click(button("구매 지우기"));
    expect(dialog("흐름 지우기")).toBeInTheDocument();
    expect(dialogTexts()).toEqual([
      "「구매」 흐름과 안에 든 스텝을 지웁니다.",
      "배당률 조회",
      "구매하기",
      "남기고 싶은 스텝은 먼저 다른 흐름으로 옮기세요.",
    ]);
    const list = within(dialog("흐름 지우기")).getByRole("list");
    expect(tokens(list)).toEqual(expect.arrayContaining(["max-h-64", "overflow-auto"]));
    expect(list).toHaveAttribute("tabindex", "0");
    expect(within(list).getByTitle("구매하기").className).toContain("truncate");
    await user.click(inDialog("취소"));
    noDialog();
    expect(flowNames()).toHaveLength(3);
    expect(button("구매 지우기")).toHaveFocus();
    await user.click(button("구매 지우기"));
    await user.click(inDialog("흐름 지우기"));
    noDialog();
    expect(flowNames()).toEqual(["경주 목록 보기", "배당률 보기"]);
    expect(st().selectedStepId).toBe(MIX);
  });

  it("마지막 흐름이면 흐름 나누기도 지워진다고 알린다", async () => {
    const user = userEvent.setup();
    open([mix(flow("구매", http(4, "구매하기"))), http(6, "뒤")], 90);
    await user.click(button("구매 지우기"));
    expect(dialogTexts()[0]).toBe(
      "「구매」 흐름과 안에 든 스텝을 지웁니다. 마지막 흐름이라 흐름 나누기도 함께 지워집니다.",
    );
    await user.click(inDialog("흐름 지우기"));
    expect(top()).toEqual(["뒤"]);
  });

  it("손대지 않은 요청뿐이면 묻지 않지만, 마지막 흐름이면 묻는다", async () => {
    const user = userEvent.setup();
    open([mix(flow("A", blank(2), blank(3)), flow("B", blank(4)))], 90);
    await user.click(button("A 지우기"));
    noDialog();
    expect(flowNames()).toEqual(["B"]);
    await user.click(button("B 지우기"));
    expect(dialog("흐름 지우기")).toBeInTheDocument();
  });

  it("전체: 스텝은 남기기 / 스텝까지 모두 지우기", async () => {
    const user = userEvent.setup();
    const { unmount } = open(RACE, 90);
    await user.click(button("삭제"));
    expect(dialog("흐름 나누기 지우기")).toBeInTheDocument();
    expect(dialogTexts()).toEqual([
      "흐름 3개에 스텝 4개가 들어 있습니다.",
      "스텝을 남기면 그 자리에 차례로 놓이고, 반복할 때마다 모두 실행됩니다.",
    ]);
    expect(
      within(screen.getByRole("dialog"))
        .getAllByRole("button")
        .map((b) => b.textContent),
    ).toEqual(["✕", "취소", "스텝은 남기기", "스텝까지 모두 지우기"]);
    await user.click(inDialog("취소"));
    expect(flowNames()).toHaveLength(3);
    expect(button("삭제")).toHaveFocus();
    await user.click(button("삭제"));
    await user.click(inDialog("스텝은 남기기"));
    noDialog();
    expect(top()).toEqual([
      "오늘 경주 확인",
      "경주 목록",
      "배당률",
      "배당률 조회",
      "구매하기",
      "로그 남기기",
    ]);
    unmount();

    open(RACE, 90);
    await user.click(button("삭제"));
    await user.click(inDialog("스텝까지 모두 지우기"));
    noDialog();
    expect(top()).toEqual(["오늘 경주 확인", "로그 남기기"]);
  });

  it.each([
    ["http", http(3, "하나")],
    ["loop", loop(3, "하나", http(30, "안"))],
    ["if", iff(3, "하나", [http(30, "안")])],
    ["parallel", par(3, "하나", [http(30, "안")])],
  ])("흐름에 하나뿐인 스텝이면 흐름도 함께 지울지 묻는다: %s", async (_kind, step) => {
    const user = userEvent.setup();
    open([mix(flow("목록", http(2, "a")), flow("구매", step))], 3);
    await user.click(button("삭제"));
    expect(dialog("스텝과 흐름 지우기")).toBeInTheDocument();
    expect(dialogTexts()).toEqual([
      "「하나」는 「구매」 흐름에 하나뿐인 스텝입니다. 지우면 흐름도 함께 지워집니다.",
    ]);
    await user.click(inDialog("취소"));
    expect(flowNames()).toEqual(["목록", "구매"]);
    expect(button("삭제")).toHaveFocus();
    await user.click(button("삭제"));
    await user.click(inDialog("스텝과 흐름 지우기"));
    noDialog();
    expect(flowNames()).toEqual(["목록"]);
    expect(st().selectedStepId).toBeNull();
  });

  it("이름이 받침으로 끝나면 「은」으로 묻는다", async () => {
    const user = userEvent.setup();
    open([mix(flow("목록", http(2, "a")), flow("구매", http(3, "배당률")))], 3);
    await user.click(button("삭제"));
    expect(dialogTexts()[0]).toBe(
      "「배당률」은 「구매」 흐름에 하나뿐인 스텝입니다. 지우면 흐름도 함께 지워집니다.",
    );
  });

  it("손대지 않은 요청 하나뿐이면 묻지 않고, 초안이 있으면 묻는다", async () => {
    const user = userEvent.setup();
    const steps = [mix(flow("A", http(2, "a")), flow("B", blank(3)))];
    const { unmount } = open(steps, 3);
    await user.click(button("삭제"));
    noDialog();
    expect(flowNames()).toEqual(["A"]);
    unmount();

    load(steps);
    st().select(id(3));
    st().setBodyDraft(id(3), 0, { kind: "body", op: "exists", path: "$.a" } as never);
    render(<Inspector />);
    await user.click(button("삭제"));
    expect(dialog("스텝과 흐름 지우기")).toBeInTheDocument();
  });

  it("둘 이상이거나 흐름 밖이면 지금처럼 바로 지운다", async () => {
    const user = userEvent.setup();
    const { unmount } = open(RACE, 5);
    await user.click(button("삭제"));
    noDialog();
    expect(names(flows()[2].steps)).toEqual(["배당률 조회"]);
    unmount();
    open(RACE, 1);
    await user.click(button("삭제"));
    noDialog();
    expect(top()).toEqual(["하는 일", "로그 남기기"]);
  });

  const NESTED = [
    mix(
      flow("A", loop(3, "반복", http(30, "반복 안")), loop(4, "둘", http(40, "x"), http(41, "y"))),
      flow(
        "B",
        iff(5, "조건", [http(50, "참 안")], {
          elif: [{ cond: cond(), then: [http(51, "elif 안")] }],
          else: [loop(52, "거짓 안", http(53, "거짓 반복 안"))],
        }),
        par(6, "동시", [http(60, "분기 안")], [http(61, "분기 둘")]),
      ),
    ),
    loop(7, "밖 반복", http(70, "밖 반복 안")),
  ];

  it.each([30, 50, 51, 53, 60])(
    "비울 수 없는 자리에 하나 남은 스텝은 지우기가 꺼지고 이유가 보인다: %i",
    (n) => {
      open(NESTED, n);
      expect(button("삭제")).toBeDisabled();
      expect(button("삭제")).toHaveAttribute(
        "title",
        "반복·조건·분기에는 스텝이 하나는 있어야 해서 지울 수 없습니다",
      );
    },
  );

  it("지울 수 있는 자리와 흐름 밖은 켜져 있고 창도 뜨지 않는다", async () => {
    const user = userEvent.setup();
    for (const n of [40, 52, 70]) {
      const { unmount } = open(NESTED, n);
      expect(button("삭제")).toBeEnabled();
      expect(button("삭제")).not.toHaveAttribute("title", ko.editor.flowStepRequired);
      if (n !== 70) await user.click(button("삭제"));
      noDialog();
      if (n !== 70) expect(st().yamlText).not.toContain(id(n));
      unmount();
    }
  });

  describe("focus_after_delete", () => {
    const LONE = [
      http(1, "앞"),
      mix(flow("목록", http(2, "a")), flow("구매", http(3, "구매하기"))),
    ];
    const LAST = [http(1, "앞"), mix(flow("구매", http(3, "구매하기")))];
    const confirm = (name: string) =>
      within(screen.getAllByRole("dialog").at(-1)!).getByText(name, { selector: "button" });

    const expectAddHttpFocused = () => {
      expect(document.activeElement).toHaveAttribute("data-add-http");
      expect(document.activeElement).toHaveTextContent("+ HTTP 스텝");
      noDialog();
    };

    it.each(MODES)("%s: 흐름이 남으면 + 흐름 추가", async (_mode, toggle) => {
      const user = await start(RACE, toggle, "하는 일");
      await user.click(button("구매 지우기"));
      await user.click(confirm("흐름 지우기"));
      expect(flowNames()).toHaveLength(2);
      expect(document.activeElement).toHaveAttribute("data-flow-add");
    });

    it.each(MODES)("%s: 묻지 않고 지운 흐름도 + 흐름 추가", async (_mode, toggle) => {
      const user = await start([mix(flow("A", blank(2)), flow("B", blank(3)))], toggle, "하는 일");
      await user.click(button("B 지우기"));
      expect(flowNames()).toEqual(["A"]);
      expect(document.activeElement).toHaveAttribute("data-flow-add");
    });

    it.each(MODES)("%s: 마지막 흐름을 지우면 + HTTP 스텝", async (_mode, toggle) => {
      const user = await start(LAST, toggle, "하는 일");
      await user.click(button("구매 지우기"));
      await user.click(confirm("흐름 지우기"));
      expect(top()).toEqual(["앞"]);
      expectAddHttpFocused();
    });

    it.each(MODES)("%s: 하나뿐인 스텝을 지우면 + HTTP 스텝", async (_mode, toggle) => {
      const user = await start(LONE, toggle, "구매하기");
      await user.click(button("삭제"));
      await user.click(confirm("스텝과 흐름 지우기"));
      expect(flowNames()).toEqual(["목록"]);
      expectAddHttpFocused();
    });

    it.each(
      MODES.flatMap(([mode, toggle]) =>
        ["스텝은 남기기", "스텝까지 모두 지우기"].map((b) => [mode, b, toggle] as const),
      ),
    )("%s: 전체 지우기 「%s」 뒤 + HTTP 스텝", async (_mode, action, toggle) => {
      const user = await start(RACE, toggle, "하는 일");
      await user.click(button("삭제"));
      await user.click(confirm(action));
      expect(findMix(st().model!.steps)).toBeNull();
      expectAddHttpFocused();
    });
  });

  it("넓게 보기에서 확인 창에 Esc를 누르면 상세 창은 남고 누른 단추로 돌아간다", async () => {
    const user = userEvent.setup();
    render(<EditorShell initialYaml={yamlOf(RACE)} />);
    await user.click(button(ko.editor.wideToggleAria));
    await user.click(screen.getByRole("option", { name: "스텝: 하는 일" }));
    await user.click(button("구매 지우기"));
    expect(screen.getAllByRole("dialog")).toHaveLength(2);
    await user.keyboard("{Escape}");
    expect(screen.getByRole("dialog")).toHaveAccessibleName(ko.editor.stepDetailModalTitle);
    expect(button("구매 지우기")).toHaveFocus();
    expect(flowNames()).toHaveLength(3);
  });

  it("규칙에 걸려 지워지지 않으면 초점은 누른 단추에 남는다", async () => {
    const user = userEvent.setup();
    // 지우는 흐름의 앵커를 뒤 흐름이 가리켜 지울 수 없다.
    const yaml = yamlOf([mix(flow("A", http(2, "a")), flow("B", http(3, "b")))])
      .replace("url: /2", "url: /2\n              headers: &h { a: b }")
      .replace("url: /3", "url: /3\n              headers: *h");
    render(<EditorShell initialYaml={yaml} />);
    expect(st().yamlError).toBeNull();
    await user.click(screen.getByRole("option", { name: "스텝: 하는 일" }));
    await user.click(button("A 지우기"));
    await user.click(inDialog("흐름 지우기"));
    expect(flowNames()).toEqual(["A", "B"]);
    expect(button("A 지우기")).toHaveFocus();
  });
});

describe("실행하는 곳", () => {
  const place = () => screen.getByRole("combobox", { name: "실행하는 곳" });
  const noStrip = () =>
    expect(screen.queryByRole("combobox", { name: "실행하는 곳" })).not.toBeInTheDocument();
  const ONLY = "이 요청만 보내는 흐름 추가";
  const PLACES = [
    ...RACE,
    loop(10, "밖 반복", http(11, "반복 안")),
    iff(12, "밖 조건", [http(13, "조건 안")]),
    par(14, "밖 동시", [http(15, "분기 안")]),
  ];

  it.each([
    [1, "top"],
    [2, "0"],
    [5, "2"],
    [10, "top"],
    [12, "top"],
    [14, "top"],
  ])("맨 위와 흐름 바로 아래 스텝에 보인다: %i", (n, value) => {
    open(PLACES, n);
    expect(place()).toHaveValue(value);
    expect(
      within(place())
        .getAllByRole("option")
        .map((o) => o.textContent),
    ).toEqual(["모든 흐름 (흐름 나누기 밖)", "경주 목록 보기", "배당률 보기", "구매"]);
  });

  it("안쪽 스텝·준비 스텝·흐름 나누기가 없는 시나리오에는 없다", () => {
    for (const n of [11, 13, 15, 80]) {
      const { unmount } = open(PLACES, n, { setup: { steps: [http(80, "준비 요청")] } });
      noStrip();
      expect(screen.queryByRole("button", { name: ONLY })).not.toBeInTheDocument();
      unmount();
    }
    open([http(1, "a")], 1);
    noStrip();
  });

  it("흐름을 고르면 그 흐름 끝으로, 모든 흐름을 고르면 흐름 나누기 바로 뒤로 간다", async () => {
    const user = userEvent.setup();
    open(RACE, 1);
    await user.selectOptions(place(), "구매");
    expect(names(flows()[2].steps)).toEqual(["배당률 조회", "구매하기", "오늘 경주 확인"]);
    expect(place()).toHaveValue("2");
    expect(st().selectedStepId).toBe(id(1));
    await user.selectOptions(place(), "배당률 보기");
    expect(names(flows()[1].steps)).toEqual(["배당률", "오늘 경주 확인"]);
    await user.selectOptions(place(), "모든 흐름 (흐름 나누기 밖)");
    expect(top()).toEqual(["하는 일", "오늘 경주 확인", "로그 남기기"]);
    expect(place()).toHaveValue("top");
  });

  it("하나뿐인 스텝을 밖으로 옮기면 흐름이 없어지고 알린다", async () => {
    const user = userEvent.setup();
    open(RACE, 2);
    await user.selectOptions(place(), "모든 흐름 (흐름 나누기 밖)");
    expect(flowNames()).toEqual(["배당률 보기", "구매"]);
    expect(top()).toEqual(["오늘 경주 확인", "하는 일", "경주 목록", "로그 남기기"]);
    expect(st().flowNotice).toEqual({ kind: "flowGone", name: "경주 목록 보기" });
  });

  describe("누른 칸·단추가 사라지면 스텝 이름 칸에 초점", () => {
    const expectNameFocused = (name: string, toggle: string | null) => {
      const field = document.activeElement as HTMLInputElement;
      expect(field).toHaveAccessibleName("이름");
      expect(field).toHaveValue(name);
      expect(screen.getByRole("complementary", { name: ko.editor.inspectorAria })).toContainElement(
        field,
      );
      if (toggle !== null) expect(screen.getByRole("dialog")).toContainElement(field);
    };

    it.each(MODES)("%s: 마지막 흐름을 밖으로 옮길 때", async (_mode, toggle) => {
      const user = await start([mix(flow("A", http(2, "하나")))], toggle, "하나");
      await user.selectOptions(place(), "모든 흐름 (흐름 나누기 밖)");
      expect(top()).toEqual(["하나"]);
      noStrip();
      expectNameFocused("하나", toggle);
    });

    it.each(MODES)("%s: 준비 스텝으로, 다시 본 스텝으로", async (_mode, toggle) => {
      const user = await start(RACE, toggle, "구매하기");
      for (const name of [ko.editor.moveToSetup, ko.editor.moveToMain]) {
        await user.click(button(name));
        expect(screen.queryByRole("button", { name })).not.toBeInTheDocument();
        expectNameFocused("구매하기", toggle);
      }
    });

    it("흐름 나누기가 없는 시나리오에서도 같다", async () => {
      const user = await start([http(1, "a"), http(2, "b")], null, "b");
      for (const name of [ko.editor.moveToSetup, ko.editor.moveToMain]) {
        await user.click(button(name));
        expectNameFocused("b", null);
      }
    });

    it("띠가 남으면 초점도 고르기 칸에 남는다", async () => {
      const user = await start(RACE, null, "경주 목록");
      await user.selectOptions(place(), "모든 흐름 (흐름 나누기 밖)");
      expect(flowNames()).toHaveLength(2);
      expect(place()).toHaveFocus();
    });
  });

  it("이 요청만 보내는 흐름을 만들면 새 스텝이 골라진다", async () => {
    const user = userEvent.setup();
    open(RACE, 5);
    await user.click(button(ONLY));
    expect(flowNames()[3]).toBe("구매하기만");
    expect(st().selectedStepId).toBe(flows()[3].steps[0].id);
    expect(st().selectedStepId).not.toBe(id(5));
    expect(place()).toHaveValue("3");
  });

  describe("만들거나 옮긴 스텝의 아웃라인 줄이 보이게 스크롤한다", () => {
    const proto = Element.prototype as { scrollIntoView?: unknown };
    const before = proto.scrollIntoView;
    let scrolled: [string | null, unknown][] = [];
    beforeEach(() => {
      scrolled = [];
      proto.scrollIntoView = function (this: Element, opts: unknown) {
        scrolled.push([this.getAttribute("data-step-id"), opts]);
      };
    });
    afterEach(() => {
      proto.scrollIntoView = before;
    });
    const NEAREST = { block: "nearest" };

    it.each(MODES)("%s: 이 요청만 보내는 흐름 추가", async (_mode, toggle) => {
      const user = await start(RACE, toggle, "구매하기");
      await user.click(button(ONLY));
      expect(scrolled).toEqual([[flows()[3].steps[0].id, NEAREST]]);
      expect(button(ONLY)).toHaveFocus();
    });

    it("실행하는 곳을 접힌 흐름으로 바꾸면 그 흐름을 펴고 줄을 보인다", async () => {
      const user = await start(RACE, null, "오늘 경주 확인");
      await user.click(button("구매 접기"));
      await user.selectOptions(place(), "구매");
      expect(screen.getByRole("option", { name: "스텝: 오늘 경주 확인" })).toBeInTheDocument();
      expect(scrolled).toEqual([[id(1), NEAREST]]);
      expect(place()).toHaveFocus();
    });

    it("실행하는 곳을 모든 흐름으로 바꿔도 같다", async () => {
      const user = await start(RACE, null, "구매하기");
      await user.selectOptions(place(), "모든 흐름 (흐름 나누기 밖)");
      expect(scrolled).toEqual([[id(5), NEAREST]]);
      expect(place()).toHaveFocus();
    });
  });

  it("URL이 비었거나 http가 아니면 그 단추가 없다", () => {
    for (const step of [
      { ...http(2, "a"), request: { method: "GET", url: " " } },
      loop(2, "a", http(20, "b")),
    ]) {
      const { unmount } = open([mix(flow("A", step))], 2);
      expect(place()).toBeInTheDocument();
      expect(screen.queryByRole("button", { name: ONLY })).not.toBeInTheDocument();
      unmount();
    }
  });

  it("50개면 비활성이고 이유가 보인다", () => {
    open([mix(...fifty()), http(1, "a")], 1);
    expect(button(ONLY)).toBeDisabled();
    expect(screen.getByText("흐름은 50개까지 둘 수 있습니다.")).toBeInTheDocument();
  });

  it("YAML이 깨져 있으면 막힌다", () => {
    load(RACE);
    st().select(id(5));
    breakYaml();
    render(<Inspector />);
    expect(place()).toBeDisabled();
    expect(button(ONLY)).toBeDisabled();
  });

  it("YAML이 깨져 있으면 흐름 안 스텝의 구조 단추가 꺼지고 이유가 보인다", () => {
    const THEN = ko.editor.condThen;
    const kinds = (at: number) => [
      http(at, "요청"),
      http(at + 1, "요청 2"),
      loop(at + 2, "반복", http(at + 20, "a")),
      iff(at + 3, "조건", [http(at + 30, "b")], {
        elif: [{ cond: cond(), then: [http(at + 31, "c")] }],
      }),
      par(at + 4, "동시", [http(at + 40, "d")], [http(at + 41, "e")]),
    ];
    const extra: [number, string[]][] = [
      [1, [ko.editor.moveToSetup]],
      [2, [ko.editor.addStepToLoopBody, ko.editor.addIfToLoopBody]],
      [
        3,
        [
          ko.editor.addStepToLabel(THEN),
          ko.editor.addLoopToLabel(THEN),
          ko.editor.addStepToLabel(ko.editor.elifLabel(1)),
          ko.editor.addStepToLabel(ko.editor.condElse),
          ko.editor.removeElif(1),
          ko.editor.addElif,
        ],
      ],
      [4, [ko.editor.addStepToLabel("분기 0"), ko.editor.removeBranch(0), ko.editor.addBranch]],
    ];
    const WHY = "YAML 오류를 고칠 때까지 바꿀 수 없습니다";
    for (const [n, more] of extra)
      for (const base of [100, 200]) {
        load([...kinds(200), mix(flow("A", ...kinds(100)))]);
        st().select(id(base + n));
        breakYaml();
        const { unmount } = render(<Inspector />);
        for (const name of ["↑", "↓", "삭제", ...more]) {
          const label = `${base + n} ${name}`;
          const el = button(name);
          if (base === 100) {
            expect(el, label).toBeDisabled();
            expect(el, label).toHaveAttribute("title", WHY);
          } else {
            expect(el.title, label).not.toBe(WHY);
            // 준비로 옮기는 단추는 흐름 밖에서도 원래 꺼진다.
            expect((el as HTMLButtonElement).disabled, label).toBe(name === ko.editor.moveToSetup);
          }
        }
        unmount();
      }
  });

  it("흐름 안 스텝의 단추가 켜져 있다", async () => {
    const user = userEvent.setup();
    const steps = [
      mix(
        flow("A", http(2, "a"), http(3, "b"), http(4, "c")),
        flow(
          "B",
          iff(5, "조건", [http(50, "t")], { elif: [{ cond: cond(), then: [http(51, "e")] }] }),
          par(6, "동시", [http(60, "p")], [http(61, "q")]),
        ),
      ),
    ];
    const first = open(steps, 3);
    for (const name of ["↑", "↓", "삭제", ko.editor.moveToSetup])
      expect(button(name)).toBeEnabled();
    await user.click(button("↑"));
    expect(names(flows()[0].steps)).toEqual(["b", "a", "c"]);
    expect(button("↑")).toBeDisabled();
    await user.click(button(ko.editor.moveToSetup));
    expect(st().model!.setup!.steps.map((s) => s.name)).toEqual(["b"]);
    first.unmount();

    const second = open(steps, 5);
    for (const name of [
      ko.editor.addElif,
      ko.editor.removeElif(1),
      ko.editor.addStepToLabel(ko.editor.condThen),
    ])
      expect(button(name)).toBeEnabled();
    await user.click(button(ko.editor.removeElif(1)));
    expect(st().yamlText).not.toContain(id(51));
    second.unmount();

    open(steps, 6);
    for (const name of [
      ko.editor.addBranch,
      ko.editor.removeBranch(0),
      ko.editor.addStepToLabel("분기 0"),
    ])
      expect(button(name)).toBeEnabled();
    await user.click(button(ko.editor.addBranch));
    expect(st().yamlText).toContain("branch3");
  });

  it("흐름 바로 아래 loop·if에는 조건·반복을 넣을 수 있고 더 안쪽에는 없다", async () => {
    const user = userEvent.setup();
    const steps = [
      mix(
        flow("A", loop(3, "반복", iff(30, "안쪽 조건", [http(31, "a")]))),
        flow("B", iff(5, "조건", [loop(50, "안쪽 반복", http(51, "b"))])),
      ),
    ];
    const addLoop = ko.editor.addLoopToLabel(ko.editor.condThen);
    for (const [n, name, shown] of [
      [3, ko.editor.addIfToLoopBody, true],
      [50, ko.editor.addIfToLoopBody, false],
      [5, addLoop, true],
      [30, addLoop, false],
    ] as const) {
      const { unmount } = open(steps, n);
      if (shown) {
        await user.click(button(name));
        expect(st().yamlError).toBeNull();
        expect(st().selectedStepId).not.toBe(id(n));
      } else expect(screen.queryByRole("button", { name })).not.toBeInTheDocument();
      unmount();
    }
  });

  it("더하기가 되지 않으면 선택은 그대로다", async () => {
    const user = userEvent.setup();
    const steps = [
      loop(3, "반복", http(30, "a")),
      iff(5, "조건", [http(50, "b")]),
      par(6, "동시", [http(60, "c")]),
    ];
    for (const [n, buttons] of [
      [3, [ko.editor.addStepToLoopBody, ko.editor.addIfToLoopBody]],
      [
        5,
        [
          ko.editor.addStepToLabel(ko.editor.condThen),
          ko.editor.addLoopToLabel(ko.editor.condThen),
        ],
      ],
      [6, [ko.editor.addStepToLabel("분기 0")]],
    ] as const) {
      load(steps);
      st().select(id(n));
      breakYaml();
      const { unmount } = render(<Inspector />);
      for (const name of buttons) {
        await user.click(button(name));
        expect(st().selectedStepId, name).toBe(id(n));
      }
      unmount();
    }
  });
});

describe("값이 없는 반복이 있을 때", () => {
  // 반복 설정의 다른 안내도 note라, 굵은 제목이 있는 상자만 본다.
  const boxes = () =>
    screen
      .queryAllByRole("note")
      .filter((e) => e.querySelector("b") !== null)
      .map((e) => [...e.children].map((c) => c.textContent));
  const FIX = (flowsText: string, name: string) =>
    `고치는 방법: 이 스텝을 ${flowsText} 흐름으로 옮기거나, 모든 흐름에서 ${name} 값을 뽑으세요.`;
  const STOPS = (flowsText: string) =>
    `${flowsText} 흐름에서만 뽑는 값입니다. 다른 흐름을 실행한 반복은 이 스텝에서 끝납니다. 동시 사용자(VU) 방식이면 그 사용자는 run이 끝날 때까지 멈춥니다.`;
  const JUDGES = (flowsText: string) =>
    `${flowsText} 흐름에서만 뽑는 값입니다. 다른 흐름을 실행한 반복에서는 빈 값으로 판정합니다.`;
  const producer = mix(
    flow("목록", http(2, "a")),
    flow("구매", http(3, "구매하기", "/buy", ["ticket", "seat"])),
  );

  it("요청에 쓰면 반복이 끝난다고 알리고, 변수가 둘이면 상자도 둘이다", () => {
    open([producer, http(6, "내역", "/t/{{ticket}}/{{seat}}")], 6);
    expect(boxes()).toEqual([
      ["ticket 값이 없는 반복이 있습니다", STOPS("「구매」"), FIX("「구매」", "ticket")],
      ["seat 값이 없는 반복이 있습니다", STOPS("「구매」"), FIX("「구매」", "seat")],
    ]);
  });

  it("조건에만 쓰면 빈 값으로 판정한다고 알린다: if·조건 반복·그 안의 스텝", () => {
    const steps = [
      producer,
      iff(6, "조건", [http(60, "안", "/{{seat}}")], { cond: cond("{{ticket}}") }),
      {
        id: id(7),
        name: "반복",
        type: "loop",
        repeat: 2,
        while: cond("{{ticket}}"),
        do: [http(70, "x")],
      },
    ];
    for (const n of [6, 7]) {
      const { unmount } = open(steps, n);
      expect(boxes()).toEqual([
        ["ticket 값이 없는 반복이 있습니다", JUDGES("「구매」"), FIX("「구매」", "ticket")],
      ]);
      unmount();
    }
    open(steps, 60);
    expect(boxes()).toEqual([
      ["seat 값이 없는 반복이 있습니다", STOPS("「구매」"), FIX("「구매」", "seat")],
    ]);
  });

  it("값을 뽑는 흐름으로 옮기면 사라진다", async () => {
    const user = userEvent.setup();
    open([producer, http(6, "내역", "/t/{{ticket}}")], 6);
    expect(boxes()).toHaveLength(1);
    await user.selectOptions(screen.getByRole("combobox", { name: "실행하는 곳" }), "구매");
    expect(boxes()).toEqual([]);
  });

  it("값을 쓰지 않는 스텝에는 없다", () => {
    open([producer, http(6, "내역")], 6);
    expect(boxes()).toEqual([]);
  });
});
