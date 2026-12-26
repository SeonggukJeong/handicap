import { beforeEach, describe, expect, it } from "vitest";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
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

/** 준비 스텝 하나만 있는 시나리오. */
const setupScenario = (line: string) => `version: 1
name: x
setup:
  steps:
    - id: "${S1}"
      name: 준비
      type: http
      request: { method: GET, url: "http://x/a" }
      extract:
        ${line}
steps: []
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

  it("펼친 「JSON 경로 쓰는 법」은 경로를 적고 벗어나거나 YAML에서 추출을 고쳐도 펼쳐져 있다", async () => {
    const user = await open(scenario(A, B));
    const toggle = () => screen.getByRole("button", { name: ko.editor.extractPathHelp.title });
    await user.click(toggle());
    await user.clear(paths()[0]);
    await user.type(paths()[0], "$.z");
    await user.tab();
    expect(saved()[0]).toEqual({ var: "a", from: "body", path: "$.z" });
    expect(toggle()).toHaveAttribute("aria-expanded", "true");
    act(() => {
      st().setPendingYamlText(st().yamlText.replace("$.b", "$.c"));
      st().commitPendingYaml();
    });
    expect(paths()[1]).toHaveValue("$.c");
    expect(toggle()).toHaveAttribute("aria-expanded", "true");
  });

  it("미리 실행 결과에서 더한 추출이 칸에 나온다", async () => {
    const user = await open(scenario(A, B));
    act(() => st().addStepExtract(S1, { var: "c", from: "status" }));
    expect(vars()).toHaveLength(3);
    await user.click(vars()[0]);
    await user.tab();
    expect(saved()).toHaveLength(3);
  });

  it("구획을 펼친 채 다른 HTTP 스텝을 고르면 그 스텝의 줄을 그 스텝에 저장한다", async () => {
    const S2 = "01HX0000000000000000000002";
    const user = await open(
      scenario(A) +
        `  - id: "${S2}"
    name: 상세
    type: http
    request:
      method: GET
      url: "http://x/b"
    extract:
      ${B}
`,
    );
    act(() => st().select(S2));
    expect(paths()[0]).toHaveValue("$.b");
    await user.clear(paths()[0]);
    await user.type(paths()[0], "$.b2");
    await user.tab();
    expect(st().model!.steps).toMatchObject([
      { id: S1, extract: [{ var: "a", from: "body", path: "$.a" }] },
      { id: S2, extract: [{ var: "b", from: "body", path: "$.b2" }] },
    ]);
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

const pathAt = (n: number) => screen.getByLabelText(`추출 ${n} 경로`) as HTMLInputElement;
const claimAt = (n: number) => screen.getByLabelText(ko.editor.extractClaimAria(n));
const type = (el: Element, value: string) => fireEvent.change(el, { target: { value } });

/** 칸의 `aria-describedby`가 가리키는 글. 속성이 없으면 null. */
function warningOf(el: Element): string | null {
  const id = el.getAttribute("aria-describedby");
  if (id === null) return null;
  const target = document.getElementById(id);
  if (target === null) throw new Error("aria-describedby가 없는 요소를 가리킨다");
  return target.textContent;
}

/** 칸에 들어가 있다가 키보드로 벗어난다. */
async function leave(user: ReturnType<typeof userEvent.setup>, el: HTMLElement) {
  act(() => el.focus());
  await user.tab();
}

const NO_DOLLAR = "추출 경로를 읽을 수 없습니다. $.data.token처럼 $로 시작해 적으세요. ";
const OTHER = "추출 경로를 읽을 수 없습니다. 「JSON 경로 쓰는 법」을 확인하세요. ";
const NO_VALUE = "실행하면 값을 뽑지 못합니다.";

describe("Inspector 값 추출 — 경로 경고", () => {
  beforeEach(() => {
    window.localStorage.clear();
    useScenarioEditor.setState(useScenarioEditor.getInitialState());
  });

  it("막힌 경로는 적는 중에 까닭이 뜨고 고치면 사라진다", async () => {
    const user = await open(scenario(A));
    act(() => pathAt(0).focus());
    type(pathAt(0), "$.items[?@..id].id");
    expect(warningOf(pathAt(0))).toBe(
      "추출 경로의 조건 안에서는 ..를 쓸 수 없습니다. 실행하면 이 스텝이 실패합니다.",
    );
    expect(screen.getByText("..").tagName).toBe("CODE");
    type(pathAt(0), "$.id");
    expect(warningOf(pathAt(0))).toBeNull();
    expect(screen.queryByText(/추출 경로/)).toBeNull();

    type(pathAt(0), "$.items[?@..id].id");
    await user.tab();
    expect(saved()).toEqual([{ var: "a", from: "body", path: "$.items[?@..id].id" }]);
    expect(warningOf(pathAt(0))).toContain("실행하면 이 스텝이 실패합니다.");
  });

  it("되는 경로를 한 글자씩 적는 동안 경고가 없다", async () => {
    await open(scenario(A));
    const path = "$.items[?@.type=='A' && @.on==true].id";
    for (let i = 1; i <= path.length; i++) {
      type(pathAt(0), path.slice(0, i));
      expect(warningOf(pathAt(0)), path.slice(0, i)).toBeNull();
    }
  });

  it("읽을 수 없는 경로는 칸을 벗어날 때 뜨고 고치는 동안 남는다", async () => {
    const user = await open(scenario(A));
    type(pathAt(0), "data.id");
    expect(warningOf(pathAt(0))).toBeNull();
    await leave(user, pathAt(0));
    expect(warningOf(pathAt(0))).toBe(NO_DOLLAR + NO_VALUE);
    expect(saved()).toEqual([{ var: "a", from: "body", path: "data.id" }]);

    type(pathAt(0), "data.i");
    expect(warningOf(pathAt(0))).toBe(NO_DOLLAR + NO_VALUE);
    type(pathAt(0), "$.data.i");
    expect(warningOf(pathAt(0))).toBeNull();
    type(pathAt(0), "$.data.");
    expect(warningOf(pathAt(0))).toBeNull();
    await leave(user, pathAt(0));
    expect(warningOf(pathAt(0))).toBe(OTHER + NO_VALUE);
  });

  it("저장돼 있던 읽을 수 없는 경로는 처음부터 뜬다", async () => {
    await open(scenario("- { var: a, from: body, path: data.id, decode: jwt, claim: sub }"));
    expect(warningOf(pathAt(0))).toBe(NO_DOLLAR + NO_VALUE);
    expect(warningOf(claimAt(0))).toBe(
      "claim 경로를 읽을 수 없습니다. $.data.token처럼 $로 시작해 적으세요. " + NO_VALUE,
    );
  });

  it("새 줄의 $.과 빈 칸에는 뜨지 않는다", async () => {
    const user = await open(scenario(A, "- { var: b, from: body, path: $. }"));
    expect(warningOf(pathAt(1))).toBe(OTHER + NO_VALUE);
    await addRow(user);
    await leave(user, pathAt(2));
    expect(warningOf(pathAt(2))).toBeNull();
    type(pathAt(2), "");
    await leave(user, pathAt(2));
    expect(warningOf(pathAt(2))).toBeNull();
    // 벗어난 적이 있어도 새로 적는 중에는 뜨지 않는다.
    type(pathAt(2), "d");
    expect(warningOf(pathAt(2))).toBeNull();

    type(pathAt(0), "");
    await leave(user, pathAt(0));
    expect(warningOf(pathAt(0))).toBeNull();
    expect(saved().map((e) => e.var)).toEqual(["b"]);
  });

  it("claim의 까닭은 종류와 디코딩을 바꿔도 남고 디코딩을 없애면 사라진다", async () => {
    const user = await open(scenario("- { var: a, from: header, name: X, decode: jwt }"));
    type(claimAt(0), "sub");
    expect(warningOf(claimAt(0))).toBeNull();
    await leave(user, claimAt(0));
    expect(warningOf(claimAt(0))).toContain("claim 경로를 읽을 수 없습니다.");
    await user.selectOptions(screen.getByLabelText(ko.editor.extractDecodeAria(0)), "base64");
    await user.selectOptions(screen.getByLabelText(ko.editor.extractFromAria(0)), "본문");
    expect(warningOf(claimAt(0))).toContain("claim 경로를 읽을 수 없습니다.");
    expect(saved()).toEqual([
      { var: "a", from: "body", path: "$.", decode: "base64", claim: "sub" },
    ]);

    const decode = screen.getByLabelText(ko.editor.extractDecodeAria(0));
    await user.selectOptions(decode, "");
    expect(screen.queryByText(/claim 경로를/)).toBeNull();
    await user.selectOptions(decode, "jwt");
    type(claimAt(0), "s");
    expect(warningOf(claimAt(0))).toBeNull();
  });

  it("기본값 칸에 저장되지 않는 글자만 있으면 기본값이 없는 것으로 적는다", async () => {
    const user = await open(scenario("- { var: a, from: body, path: data.id }"));
    await user.click(screen.getByLabelText(ko.editor.extractDefaultAddAria(0)));
    type(screen.getByLabelText(ko.editor.extractDefaultAria(0)), "{{x}}");
    expect(warningOf(pathAt(0))).toBe(NO_DOLLAR + NO_VALUE);
    type(screen.getByLabelText(ko.editor.extractDefaultAria(0)), "7");
    expect(warningOf(pathAt(0))).toBe(NO_DOLLAR + "실행하면 늘 기본값이 들어갑니다.");
  });

  it("준비 스텝은 기본값이 있어도 값을 뽑지 못한다고 적는다", async () => {
    await open(setupScenario('- { var: a, from: body, path: data.id, default: "7" }'));
    expect(warningOf(pathAt(0))).toBe(NO_DOLLAR + NO_VALUE);
  });

  it("저장된 적 없는 줄이라도 claim의 $.은 칸을 벗어날 때 뜬다", async () => {
    const user = await open(scenario(A));
    await addRow(user);
    await user.selectOptions(screen.getByLabelText(ko.editor.extractDecodeAria(1)), "jwt");
    type(claimAt(1), "$.");
    expect(warningOf(claimAt(1))).toBeNull();
    await leave(user, claimAt(1));
    expect(warningOf(claimAt(1))).toBe(
      "claim 경로를 읽을 수 없습니다. 「JSON 경로 쓰는 법」을 확인하세요. " + NO_VALUE,
    );
    expect(warningOf(pathAt(1))).toBeNull();
  });

  const addButton = () =>
    within(screen.getByRole("group", { name: ko.editor.extractsLegend })).getByRole("button", {
      name: ko.common.add,
    });
  /** 「추가」를 누르기 시작한다: 칸을 벗어나지만 아직 떼지 않았다. */
  const press = (field: HTMLElement) => {
    fireEvent.mouseDown(addButton());
    act(() => field.blur());
  };
  /** 단추를 뗀 뒤 다음 차례로 미뤄 둔 처리를 끝낸다. */
  const settle = () => act(async () => new Promise((r) => setTimeout(r, 5)));
  const release = () => {
    fireEvent.mouseUp(addButton());
    fireEvent.click(addButton());
  };

  it("누르는 동안에는 줄이 생기거나 사라지지 않는다", async () => {
    const user = await open(scenario(A));
    act(() => pathAt(0).focus());
    type(pathAt(0), "data.id");
    press(pathAt(0));
    expect(warningOf(pathAt(0))).toBeNull();
    expect(screen.queryByText(/추출 경로를/)).toBeNull();
    release();
    expect(paths()).toHaveLength(2);
    await screen.findByText(/추출 경로를 읽을 수 없습니다/);
    expect(warningOf(pathAt(0))).toBe(NO_DOLLAR + NO_VALUE);

    await user.click(screen.getByLabelText(ko.editor.extractDefaultAddAria(0)));
    const def = screen.getByLabelText(ko.editor.extractDefaultAria(0));
    type(def, "{{x}}");
    press(def);
    expect(screen.queryByRole("alert")).toBeNull();
    expect(def).not.toHaveAttribute("aria-describedby");
    release();
    expect(await screen.findByRole("alert")).toHaveTextContent(ko.editor.extractDefaultErrVars);
    expect(warningOf(def)).toBe(ko.editor.extractDefaultErrVars);
    expect(paths()).toHaveLength(3);
  });

  it("누르는 동안 사라질 경고는 뗄 때까지 남는다", async () => {
    await open(scenario("- { var: a, from: body, path: data.id }"));
    fireEvent.mouseDown(addButton());
    type(pathAt(0), "$.id");
    expect(warningOf(pathAt(0))).toBe(NO_DOLLAR + NO_VALUE);
    release();
    await waitFor(() => expect(warningOf(pathAt(0))).toBeNull());
    expect(paths()).toHaveLength(2);
  });

  it.each([
    ["본 스텝", scenario(A), 0],
    ["준비 스텝", setupScenario(A), 1],
  ])("빈 기본값 칸은 누르는 동안 열려 있고 뗀 뒤 접힌다 (%s)", async (_name, yaml, notes) => {
    await open(yaml);
    const field = () => screen.queryByLabelText(ko.editor.extractDefaultAria(0));
    const opener = () => screen.queryByLabelText(ko.editor.extractDefaultAddAria(0));
    // 여는 것은 단추를 떼는 처리를 기다리지 않는다.
    fireEvent.mouseDown(opener()!);
    fireEvent.mouseUp(opener()!);
    fireEvent.click(opener()!);
    expect(field()).toHaveFocus();
    await settle();
    press(field()!);
    expect(field()).not.toBeNull();
    expect(opener()).toBeNull();
    expect(screen.queryAllByText(ko.editor.setupDefaultUnused)).toHaveLength(notes);
    release();
    expect(paths()).toHaveLength(2);
    await waitFor(() => expect(field()).toBeNull());
    expect(opener()).not.toBeNull();
    expect(screen.queryAllByText(ko.editor.setupDefaultUnused)).toHaveLength(0);
  });

  it("줄 수가 그대로여도 빈 곳을 누르는 동안에는 경고가 바뀌지 않는다", async () => {
    await open(scenario(A));
    const leaveByPressing = () => {
      fireEvent.mouseDown(document.body);
      act(() => pathAt(0).blur());
    };
    act(() => pathAt(0).focus());
    type(pathAt(0), "data.id");
    leaveByPressing();
    expect(warningOf(pathAt(0))).toBeNull();
    fireEvent.mouseUp(document.body);
    await waitFor(() => expect(warningOf(pathAt(0))).toBe(NO_DOLLAR + NO_VALUE));

    fireEvent.mouseDown(document.body);
    type(pathAt(0), "$.id");
    expect(warningOf(pathAt(0))).toBe(NO_DOLLAR + NO_VALUE);
    fireEvent.mouseUp(document.body);
    await waitFor(() => expect(warningOf(pathAt(0))).toBeNull());
    expect(paths()).toHaveLength(1);
  });

  it("누르는 동안 열려 있는 기본값 칸에 적은 글자는 뗀 뒤에도 남는다", async () => {
    const user = await open(scenario(A));
    const field = () => screen.getByLabelText(ko.editor.extractDefaultAria(0));
    await user.click(screen.getByLabelText(ko.editor.extractDefaultAddAria(0)));
    fireEvent.mouseDown(document.body);
    act(() => field().blur());
    act(() => field().focus());
    type(field(), "7");
    fireEvent.mouseMove(document.body, { buttons: 0 });
    expect(field()).toHaveValue("7");
    await leave(user, field());
    expect(saved()).toEqual([{ var: "a", from: "body", path: "$.a", default: "7" }]);
  });

  it("저장된 줄을 본문으로 바꾸면 $.의 경고가 바로 뜨고 새 줄은 뜨지 않는다", async () => {
    const user = await open(scenario("- { var: a, from: header, name: X }"));
    await user.selectOptions(screen.getByLabelText(ko.editor.extractFromAria(0)), "본문");
    expect(warningOf(pathAt(0))).toBe(OTHER + NO_VALUE);

    await addRow(user);
    await user.selectOptions(screen.getByLabelText(ko.editor.extractFromAria(1)), "헤더");
    await user.selectOptions(screen.getByLabelText(ko.editor.extractFromAria(1)), "본문");
    expect(pathAt(1)).toHaveValue("$.");
    expect(warningOf(pathAt(1))).toBeNull();
  });

  it("줄을 지우면 뒤 줄이 지운 줄의 글과 열린 칸을 잠깐도 물려받지 않는다", async () => {
    const user = await open(scenario("- { var: a, from: body, path: data.id }", B));
    await user.click(screen.getByLabelText(ko.editor.extractDefaultAddAria(0)));
    const remove = screen.getByRole("button", { name: ko.editor.removeExtract(0) });
    fireEvent.mouseDown(remove);
    fireEvent.mouseUp(remove);
    fireEvent.click(remove);
    expect(vars().map((v) => v.value)).toEqual(["b"]);
    expect(warningOf(pathAt(0))).toBeNull();
    expect(screen.queryByLabelText(ko.editor.extractDefaultAria(0))).toBeNull();
    await settle();
  });

  it("경고는 줄의 맨 끝에 있다", async () => {
    await open(
      scenario("- { var: a, from: body, path: data.id, decode: jwt, claim: sub, default: '7' }"),
    );
    const row = pathAt(0).closest("li")!;
    const path = document.getElementById(pathAt(0).getAttribute("aria-describedby")!)!;
    const claim = document.getElementById(claimAt(0).getAttribute("aria-describedby")!)!;
    const remove = screen.getByRole("button", { name: ko.editor.removeExtract(0) });
    expect(row.lastElementChild).toBe(claim);
    expect(claim.previousElementSibling).toBe(path);
    expect(remove.compareDocumentPosition(path)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
  });
});
