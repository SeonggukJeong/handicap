import { render, screen, within } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import { ko } from "../../../i18n/ko";
import { useScenarioEditor } from "../../../scenario/store";
import { FlowOutline } from "../FlowOutline";
import { Inspector } from "../Inspector";
import { TestFlowChips } from "../TestFlowChips";

const YAML = `version: 1
name: m
steps:
  - id: "01HX0000000000000000000002"
    name: 하는 일
    type: mix
    flows:
      - name: 목록 보기
        steps:
          - { id: "01HX0000000000000000000003", name: 목록, type: http, request: { method: GET, url: /list } }
      - name: 구매
        steps:
          - { id: "01HX0000000000000000000004", name: 구매하기, type: http, request: { method: GET, url: /buy } }
`;

beforeEach(() => {
  useScenarioEditor.setState(useScenarioEditor.getInitialState());
  useScenarioEditor.getState().loadFromString(YAML);
});

describe("흐름 나누기 화면", () => {
  it("아웃라인은 흐름마다 이름과 그 안의 스텝 행이다", () => {
    render(<FlowOutline />);
    expect(screen.getByRole("option", { name: "스텝: 하는 일" })).toHaveTextContent("흐름 나누기");
    for (const [flow, step] of [
      ["목록 보기", "목록"],
      ["구매", "구매하기"],
    ])
      expect(
        within(screen.getByRole("group", { name: flow })).getByRole("option", {
          name: `스텝: ${step}`,
        }),
      ).toBeInTheDocument();
  });

  it("칩은 흐름 이름 뒤에 그 흐름의 칩들이다", () => {
    const { container } = render(
      <TestFlowChips
        steps={useScenarioEditor.getState().model!.steps}
        trace={null}
        selectedStepId={null}
        onSelect={() => {}}
      />,
    );
    expect(container.textContent).toMatch(/하는 일.*목록 보기:.*목록.*구매:.*구매하기/);
  });

  it("Inspector는 이름 칸과 흐름마다 이름 칸이다", () => {
    useScenarioEditor.getState().select("01HX0000000000000000000002");
    render(<Inspector />);
    expect(screen.getByLabelText(ko.editor.fieldName)).toHaveValue("하는 일");
    expect(screen.getAllByRole("textbox").map((e) => (e as HTMLInputElement).value)).toEqual([
      "하는 일",
      "목록 보기",
      "구매",
    ]);
  });
});
