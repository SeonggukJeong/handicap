import { render, screen } from "@testing-library/react";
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
const SUMMARY = "흐름 2개: 목록 보기, 구매";

beforeEach(() => {
  useScenarioEditor.setState(useScenarioEditor.getInitialState());
  useScenarioEditor.getState().loadFromString(YAML);
});

describe("흐름 나누기 화면", () => {
  it("아웃라인 줄은 이름과 흐름 요약이다", () => {
    render(<FlowOutline />);
    const row = screen.getByRole("option", { name: "스텝: 하는 일" });
    expect(row).toHaveTextContent("흐름 나누기");
    expect(row.textContent).toContain(`하는 일${SUMMARY}`);
    // 요약이 이름 아랫줄이라 잇는 줄표가 없다.
    expect(row.textContent).not.toContain("—");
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

  it("Inspector는 이름과 안내 한 줄이다", () => {
    useScenarioEditor.getState().select("01HX0000000000000000000002");
    render(<Inspector />);
    expect(screen.getByText("하는 일")).toBeInTheDocument();
    expect(screen.getByText(ko.editor.mixYamlOnly)).toBeInTheDocument();
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
  });
});
