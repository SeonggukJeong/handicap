import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { stringify } from "yaml";
import { ko } from "../../../i18n/ko";
import { findMix } from "../../../scenario/model";
import { useScenarioEditor, type FlowNotice } from "../../../scenario/store";
import { EditorShell } from "../EditorShell";

vi.mock("../MonacoYamlView", () => ({ MonacoYamlView: () => <div data-testid="yaml-view" /> }));

const id = (n: number) => `01HX${String(n).padStart(22, "0")}`;
const http = (n: number, name: string, url = `/${n}`, extract: string[] = []) => ({
  id: id(n),
  name,
  type: "http",
  request: { method: "GET", url: `http://127.0.0.1:9999${url}` },
  extract: extract.map((v) => ({ var: v, from: "body", path: "$.v" })),
});
const MIX = id(90);
const YAML = stringify({
  version: 1,
  name: "t",
  steps: [
    {
      id: MIX,
      name: "하는 일",
      type: "mix",
      flows: [
        { name: "목록 보기", steps: [http(2, "경주 목록", "/list", ["race"])] },
        { name: "구매", steps: [http(3, "구매하기", "/buy/{{race}}")] },
      ],
    },
  ],
});

const st = () => useScenarioEditor.getState();
const button = (name: string) => screen.getByRole("button", { name });

beforeEach(() => {
  useScenarioEditor.setState(useScenarioEditor.getInitialState());
});

describe("흐름 이름 칸으로 초점 옮기기", () => {
  const nameField = (n: number) => screen.getByRole("textbox", { name: `${n}번째 흐름 이름` });

  it("흐름 이름을 누르면 흐름 나누기가 골라지고 그 이름 칸에 초점이 간다", async () => {
    const user = userEvent.setup();
    render(<EditorShell initialYaml={YAML} />);
    await user.click(button("구매"));
    expect(st().selectedStepId).toBe(MIX);
    expect(nameField(2)).toHaveFocus();
    expect(st().flowFocus).toBeNull();
  });

  it.each([ko.editor.wideToggleAria, ko.editor.varsWideToggleAria])(
    "%s에서는 상세 창이 열린 뒤 그 칸에 초점이 있다",
    async (toggle) => {
      const user = userEvent.setup();
      render(<EditorShell initialYaml={YAML} />);
      await user.click(button(toggle));
      await user.click(button("구매"));
      expect(screen.getByRole("dialog")).toHaveAccessibleName(ko.editor.stepDetailModalTitle);
      expect(nameField(2)).toHaveFocus();
    },
  );

  it.each([ko.editor.wideToggleAria, ko.editor.varsWideToggleAria])(
    "%s: 카드에서 + 흐름 추가를 누르면 상세 창의 새 이름 칸에 초점이 있다",
    async (toggle) => {
      const user = userEvent.setup();
      render(<EditorShell initialYaml={YAML} />);
      await user.click(button(toggle));
      await user.click(button("+ 흐름 추가"));
      expect(findMix(st().model!.steps)!.flows).toHaveLength(3);
      expect(nameField(3)).toHaveFocus();
      expect(st().flowFocus).toBeNull();
    },
  );

  it.each([ko.editor.wideToggleAria, ko.editor.varsWideToggleAria])(
    "%s: 상세 창에서 이름을 바꾸고 닫으면 누른 흐름 이름으로 초점이 돌아온다",
    async (toggle) => {
      const user = userEvent.setup();
      render(<EditorShell initialYaml={YAML} />);
      await user.click(button(toggle));
      await user.click(button("구매"));
      await user.clear(nameField(2));
      await user.type(nameField(2), "주문");
      await user.keyboard("{Escape}");
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
      expect(button("주문")).toHaveFocus();
    },
  );

  it.each([ko.editor.wideToggleAria, ko.editor.varsWideToggleAria])(
    "%s: 누른 흐름 이름이 사라졌으면 고른 스텝의 아웃라인 줄로 초점이 간다",
    async (toggle) => {
      const user = userEvent.setup();
      render(<EditorShell initialYaml={YAML} />);
      await user.click(button(toggle));
      await user.click(button("구매"));
      await user.click(button("목록 보기 지우기"));
      await user.click(button(ko.editor.flowDeleteTitle));
      await user.keyboard("{Escape}");
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
      expect(screen.getByRole("option", { name: "스텝: 하는 일" })).toHaveFocus();
    },
  );

  it("고른 스텝도 없으면 추가 줄의 + HTTP 스텝으로 간다", async () => {
    const user = userEvent.setup();
    render(<EditorShell initialYaml={YAML} />);
    await user.click(button(ko.editor.wideToggleAria));
    await user.click(button("구매"));
    // 누른 단추와 고른 스텝이 함께 없어지고 흐름 나누기는 남는 편집(YAML 창과 같은 길).
    act(() => {
      st().setPendingYamlText(YAML.replace(MIX, id(91)).replace(/ {6}- name: 구매\n[\s\S]*$/, ""));
      st().commitPendingYaml();
    });
    expect(findMix(st().model!.steps)!.flows).toHaveLength(1);
    expect(st().selectedStepId).toBeNull();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(document.activeElement).toHaveAttribute("data-add-http");
  });

  describe("흐름 나누기가 없는 시나리오", () => {
    const PLAIN = stringify({ version: 1, name: "t", steps: [http(1, "하나"), http(2, "둘")] });
    const line = (name: string) => screen.getByRole("option", { name: `스텝: ${name}` });
    const inDialog = (name: string) =>
      within(screen.getByRole("dialog")).getByRole("button", { name });
    const TOGGLES = [ko.editor.wideToggleAria, ko.editor.varsWideToggleAria];

    it.each(TOGGLES)("%s: 연 스텝을 지우면 + HTTP 스텝으로 초점이 간다", async (toggle) => {
      const user = userEvent.setup();
      render(<EditorShell initialYaml={PLAIN} />);
      await user.click(button(toggle));
      await user.click(line("둘"));
      await user.click(inDialog("삭제"));
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
      expect(document.activeElement).toHaveAttribute("data-add-http");
    });

    it.each(TOGGLES)(
      "%s: 준비 구간으로 옮겨 연 줄이 바뀌어도 고른 스텝의 줄로 초점이 간다",
      async (toggle) => {
        const user = userEvent.setup();
        render(<EditorShell initialYaml={PLAIN} />);
        await user.click(button(toggle));
        const opener = line("둘");
        await user.click(opener);
        await user.click(inDialog(ko.editor.moveToSetup));
        expect(opener).not.toBeInTheDocument();
        await user.keyboard("{Escape}");
        expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
        expect(line("둘")).toHaveFocus();
      },
    );

    it("연 줄이 그대로면 그 줄로 돌아온다", async () => {
      const user = userEvent.setup();
      render(<EditorShell initialYaml={PLAIN} />);
      await user.click(button(ko.editor.wideToggleAria));
      await user.click(line("하나"));
      await user.keyboard("{Escape}");
      expect(line("하나")).toHaveFocus();
    });
  });

  it("칸을 찾지 못해도 신호는 지운다", () => {
    render(<EditorShell initialYaml={YAML} />);
    act(() => st().requestFlowFocus({ kind: "name", index: 9 }));
    expect(st().flowFocus).toBeNull();
  });
});

describe("지운 뒤 초점", () => {
  it("추가 줄의 + HTTP 스텝으로 간다", () => {
    render(<EditorShell initialYaml={YAML} />);
    act(() => st().requestFlowFocus({ kind: "afterDelete" }));
    const inFlows = [...document.querySelectorAll("[data-mix-card] button")];
    expect(document.activeElement).toHaveTextContent("+ HTTP 스텝");
    expect(inFlows).not.toContain(document.activeElement);
    expect(st().flowFocus).toBeNull();
  });

  it("Inspector에 + 흐름 추가가 있으면 그것으로 간다", () => {
    render(<EditorShell initialYaml={YAML} />);
    act(() => st().select(MIX));
    act(() => st().requestFlowFocus({ kind: "afterDelete" }));
    const inspector = screen.getByRole("complementary", { name: ko.editor.inspectorAria });
    expect(within(inspector).getByRole("button", { name: "+ 흐름 추가" })).toHaveFocus();
  });
});

describe("흐름 알림", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());
  const notify = (flowNotice: FlowNotice) => act(() => useScenarioEditor.setState({ flowNotice }));
  // dnd-kit이 끌기 안내용 status를 하나 둔다 — 그것은 뺀다.
  const notice = () =>
    screen.queryAllByRole("status").find((e) => !e.id.startsWith("DndLiveRegion")) ?? null;
  const pass = (ms: number) => act(() => vi.advanceTimersByTime(ms));

  it("알림이 없으면 요소도 없고, 서면 4.2초 뒤 사라진다", () => {
    render(<EditorShell initialYaml={YAML} />);
    expect(notice()).not.toBeInTheDocument();
    notify({ kind: "flowGone", name: "구매" });
    expect(notice()).toHaveTextContent(/^「구매」 흐름은 스텝이 없어 함께 없앴습니다$/);
    pass(4199);
    expect(notice()).toBeInTheDocument();
    pass(1);
    expect(notice()).not.toBeInTheDocument();
    expect(st().flowNotice).toBeNull();
  });

  it("같은 알림이 다시 오면 4.2초를 새로 센다", () => {
    render(<EditorShell initialYaml={YAML} />);
    notify({ kind: "flowGone", name: "구매" });
    pass(3000);
    notify({ kind: "flowGone", name: "구매" });
    pass(3000);
    expect(notice()).toBeInTheDocument();
    pass(1200);
    expect(notice()).not.toBeInTheDocument();
  });

  it.each<[FlowNotice, string]>([
    [{ kind: "mixGone" }, "흐름이 하나도 남지 않아 흐름 나누기를 없앴습니다"],
    [
      { kind: "onlyFlowAdded", name: "구매하기" },
      "「구매하기」만 보내는 흐름을 맨 아래에 만들었습니다",
    ],
  ])("알림 글 %#", (flowNotice, text) => {
    render(<EditorShell initialYaml={YAML} />);
    notify(flowNotice);
    expect(notice()?.textContent).toBe(text);
  });
});

it("변수 패널에서 접힌 흐름 안 스텝으로 가면 펴지고 그 행이 보이게 스크롤된다", async () => {
  const user = userEvent.setup();
  const scrolled: (string | null)[] = [];
  const proto = Element.prototype as { scrollIntoView?: unknown };
  const before = proto.scrollIntoView;
  proto.scrollIntoView = function (this: Element) {
    scrolled.push(this.getAttribute("aria-label"));
  };
  try {
    render(<EditorShell initialYaml={YAML} />);
    await user.click(button("구매 접기"));
    expect(screen.queryByRole("option", { name: "스텝: 구매하기" })).not.toBeInTheDocument();
    await user.click(button(ko.editor.variableUsageNavAria("race")));
    await user.click(within(screen.getByRole("menu")).getByText("구매하기"));
    expect(screen.getByRole("option", { name: "스텝: 구매하기" })).toHaveAttribute(
      "aria-selected",
      "true",
    );
    expect(scrolled).toEqual(["스텝: 구매하기"]);
  } finally {
    proto.scrollIntoView = before;
  }
});
