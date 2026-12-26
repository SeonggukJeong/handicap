import { beforeEach, describe, expect, it } from "vitest";
import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Inspector } from "../Inspector";
import { useScenarioEditor } from "../../../scenario/store";
import { ko } from "../../../i18n/ko";

const S1 = "01HX0000000000000000000001";
const st = () => useScenarioEditor.getState();

const A = "- { var: a, from: body, path: $.a }";
const B = "- { var: b, from: body, path: $.b }";

const scenario = (...lines: string[]) => `version: 1
name: x
steps:
  - id: "${S1}"
    name: 조회
    type: http
    request:
      method: GET
      url: "http://x/a"
    extract:
${lines.map((l) => `      ${l}`).join("\n")}
`;

const saved = () => {
  const step = st().model!.steps[0];
  if (step.type !== "http") throw new Error("http 스텝이 아니다");
  return step.extract;
};

const vars = () => screen.queryAllByPlaceholderText("var") as HTMLInputElement[];
const paths = () => screen.queryAllByPlaceholderText("$.path") as HTMLInputElement[];

async function open(yaml: string) {
  const user = userEvent.setup();
  st().loadFromString(yaml);
  expect(st().model).not.toBeNull();
  st().select(S1);
  render(<Inspector />);
  await user.click(screen.getByRole("button", { name: ko.editor.extractsLegend }));
  return user;
}

const addRow = (user: ReturnType<typeof userEvent.setup>) =>
  user.click(
    within(screen.getByRole("group", { name: ko.editor.extractsLegend })).getByRole("button", {
      name: ko.common.add,
    }),
  );

describe("Inspector 값 추출 — 저장된 내용 지키기", () => {
  beforeEach(() => {
    window.localStorage.clear();
    useScenarioEditor.setState(useScenarioEditor.getInitialState());
  });

  it("칸에 들어갔다 나오기만 하면 YAML 글자가 그대로다", async () => {
    const user = await open(scenario(A, B));
    const before = st().yamlText;
    await user.click(paths()[0]);
    await user.tab();
    expect(st().yamlText).toBe(before);
  });

  it("빈 새 줄을 둔 채 다른 줄을 지워도 편집이 잠기지 않는다", async () => {
    const user = await open(scenario(A, B));
    await addRow(user);
    await user.click(screen.getByRole("button", { name: ko.editor.removeExtract(0) }));
    expect(st().yamlError).toBeNull();
    expect(saved().map((e) => e.var)).toEqual(["b"]);
    expect(vars().map((v) => v.value)).toEqual(["b", ""]);
  });

  it("저장돼 있던 $. 줄은 칸을 벗어나도 남는다", async () => {
    const user = await open(scenario(A, "- { var: b, from: body, path: $. }"));
    await user.click(paths()[1]);
    await user.tab();
    await user.clear(vars()[0]);
    await user.type(vars()[0], "a2");
    await user.tab();
    expect(saved()).toEqual([
      { var: "a2", from: "body", path: "$.a" },
      { var: "b", from: "body", path: "$." },
    ]);
  });

  it("새 줄의 $.은 저장되지 않는다", async () => {
    const user = await open(scenario(A, B));
    await addRow(user);
    await user.type(vars()[2], "t");
    await user.tab();
    expect(saved()).toHaveLength(2);
  });

  it("YAML 창에서 고친 추출이 칸에 나오고 덮어써지지 않는다", async () => {
    const user = await open(scenario(A, B));
    act(() => {
      st().setPendingYamlText(st().yamlText.replace("$.b", "$.c"));
      st().commitPendingYaml();
    });
    expect(paths()[1]).toHaveValue("$.c");
    await user.click(paths()[1]);
    await user.tab();
    expect(saved()[1]).toEqual({ var: "b", from: "body", path: "$.c" });
  });

  it("미리 실행 결과에서 더한 추출이 칸에 나온다", async () => {
    const user = await open(scenario(A, B));
    act(() => st().addStepExtract(S1, { var: "c", from: "status" }));
    expect(vars()).toHaveLength(3);
    await user.click(vars()[0]);
    await user.tab();
    expect(saved()).toHaveLength(3);
  });

  it("저장된 헤더 줄을 본문으로 바꾸면 추출이 남고 경로가 $.이다", async () => {
    const user = await open(scenario("- { var: a, from: header, name: X-Id }", B));
    await user.selectOptions(screen.getByLabelText(ko.editor.extractFromAria(0)), "본문");
    expect(saved()).toEqual([
      { var: "a", from: "body", path: "$." },
      { var: "b", from: "body", path: "$.b" },
    ]);
  });

  it("YAML 오류 중에 상태로 바꿨다가 본문으로 바꿔도 저장된 줄로 남는다", async () => {
    const user = await open(scenario(A, B));
    act(() => {
      st().setPendingYamlText("::\n:");
      st().commitPendingYaml();
    });
    const kind = () => screen.getByLabelText(ko.editor.extractFromAria(0));
    await user.selectOptions(kind(), "상태");
    await user.selectOptions(kind(), "본문");
    act(() => st().clearPendingYaml());
    await user.click(paths()[0]);
    await user.tab();
    expect(saved()[0]).toEqual({ var: "a", from: "body", path: "$." });
  });

  it("YAML 오류로 저장되지 않은 새 줄은 저장된 줄로 치지 않는다", async () => {
    const user = await open(scenario(A));
    await addRow(user);
    act(() => {
      st().setPendingYamlText("::\n:");
      st().commitPendingYaml();
    });
    await user.type(vars()[1], "t");
    await user.clear(paths()[1]);
    await user.type(paths()[1], "$.x");
    await user.tab();
    act(() => st().clearPendingYaml());
    await user.clear(paths()[1]);
    await user.type(paths()[1], "$.");
    await user.tab();
    expect(saved()).toHaveLength(1);
  });
});
