import { beforeEach, describe, expect, it } from "vitest";
import { render, screen, within } from "@testing-library/react";
import { VariablesPanel } from "../VariablesPanel";
import { useScenarioEditor } from "../../../scenario/store";
import { ScenarioModel } from "../../../scenario/model";

const id = (n: number) => `01HX00000000000000000000${String(n).padStart(2, "0")}`;

const http = (n: number, name: string, url: string, extract: string[] = []) => ({
  id: id(n),
  type: "http",
  name,
  request: { method: "GET", url },
  extract: extract.map((v) => ({ var: v, from: "body", path: "$.v" })),
});
const flow = (name: string, ...steps: unknown[]) => ({ name, steps });
const mix = (...flows: unknown[]) => ({ id: id(90), type: "mix", name: "하는 일", flows });

function load(steps: unknown[]) {
  const model = ScenarioModel.parse({ version: 1, name: "t", steps });
  useScenarioEditor.setState({ model, yamlError: null });
}

const rowOf = (name: string) => screen.getByTitle(name).closest("li")!;

describe("VariablesPanel — 일부 흐름에만 있는 값", () => {
  beforeEach(() => {
    useScenarioEditor.setState(useScenarioEditor.getInitialState());
  });

  it("replaces 「추출됨」 with an amber badge and names the flow and the step", () => {
    load([
      mix(
        flow("조회", http(1, "목록", "/list", ["page"])),
        flow("구매", http(2, "구매하기", "/buy", ["ticket"])),
      ),
      http(3, "구매 내역", "/history/{{ticket}}"),
    ]);
    render(<VariablesPanel />);
    const row = within(rowOf("ticket"));
    const badge = row.getByText("일부 흐름만");
    expect(badge.className.split(/\s+/)).toEqual(
      expect.arrayContaining(["rounded", "bg-amber-50", "text-amber-700", "text-xs"]),
    );
    expect(row.queryByText("추출됨")).not.toBeInTheDocument();
    expect(
      row.getByText("「구매」 흐름에서만 값이 생깁니다. 「구매 내역」에서 쓰고 있습니다."),
    ).toBeInTheDocument();

    const clean = within(rowOf("page"));
    expect(clean.getByText("추출됨")).toBeInTheDocument();
    expect(clean.queryByText("일부 흐름만")).not.toBeInTheDocument();
    expect(clean.queryByText(/흐름에서만 값이 생깁니다/)).not.toBeInTheDocument();
  });

  it("cuts long flow and step name lists to three", () => {
    const producers = ["A", "B", "C", "D", "E"].map((name, i) =>
      flow(name, http(i + 1, `뽑기 ${name}`, "/x", ["ticket"])),
    );
    load([
      mix(...producers, flow("F", http(10, "목록", "/list"))),
      http(11, "하나", "/{{ticket}}"),
      http(12, "둘", "/{{ticket}}"),
      http(13, "셋", "/{{ticket}}"),
      http(14, "넷", "/{{ticket}}"),
    ]);
    render(<VariablesPanel />);
    expect(
      screen.getByText(
        "「A」·「B」·「C」 외 2개 흐름에서만 값이 생깁니다. 「하나」, 「둘」, 「셋」 외 1개에서 쓰고 있습니다.",
      ),
    ).toBeInTheDocument();
  });

  it("keeps the 「분기」 badge on a branch variable and only adds the hint", () => {
    load([
      mix(
        flow("조회", http(1, "목록", "/list")),
        flow("구매", {
          id: id(20),
          type: "parallel",
          name: "p",
          branches: [{ name: "b", steps: [http(2, "가격", "/price", ["v"])] }],
        }),
      ),
      http(3, "구매 내역", "/history/{{b.v}}"),
    ]);
    render(<VariablesPanel />);
    const row = within(rowOf("b.v"));
    expect(row.getByText("분기")).toBeInTheDocument();
    expect(row.queryByText("일부 흐름만")).not.toBeInTheDocument();
    expect(
      row.getByText("「구매」 흐름에서만 값이 생깁니다. 「구매 내역」에서 쓰고 있습니다."),
    ).toBeInTheDocument();
  });
});
