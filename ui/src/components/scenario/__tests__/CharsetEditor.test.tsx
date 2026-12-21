import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import { CharsetEditor } from "../CharsetEditor";
import { useScenarioEditor } from "../../../scenario/store";
import type { HttpStep } from "../../../scenario/model";

const ID = "01HX0000000000000000000001";

const AUTO_HELP =
  "본문이 올바른 UTF-8이면 UTF-8로, 아니면 응답 헤더나 HTML <meta>에 적힌 인코딩으로 읽습니다. 미리 실행에서 한글이 깨져 보이면 EUC-KR로 바꿔 보세요.";
const UTF8_HELP =
  "응답을 늘 UTF-8로 읽습니다. 서버가 헤더에 다른 인코딩을 적었어도 이것을 따릅니다.";
const EUC_HELP =
  "응답을 늘 EUC-KR로 읽습니다. 서버가 헤더에 다른 인코딩을 적었어도 이것을 따릅니다.";
const SCOPE =
  "본문 검사·실패 응답 칸·미리 실행 화면에 쓰입니다. 값 추출은 늘 UTF-8로 읽어서, EUC-KR로 된 JSON에서는 값 추출이 「본문이 JSON이 아님」으로 실패할 수 있습니다.";

function load(extra: string) {
  useScenarioEditor.setState(useScenarioEditor.getInitialState());
  useScenarioEditor.getState().loadFromString(`version: 1
name: "demo"
cookie_jar: auto
variables: {}
steps:
  - id: "${ID}"
    name: "a"
    type: http
    request:
      method: GET
      url: "/a"
    assert: []
${extra}
`);
  useScenarioEditor.getState().select(ID);
}

function Host() {
  const model = useScenarioEditor((s) => s.model);
  const step = model!.steps.find((s) => s.id === ID) as HttpStep;
  return <CharsetEditor step={step} />;
}

const radio = (name: string) => screen.getByRole("radio", { name });
const charsetOf = () =>
  (useScenarioEditor.getState().model!.steps.find((s) => s.id === ID) as HttpStep).response_charset;
const helpTexts = () => [...document.querySelectorAll("p")].map((p) => p.textContent);

describe("CharsetEditor", () => {
  beforeEach(() => window.localStorage.clear());

  it("칸 없음 → 자동 선택, 자동 안내 + 둘째 글, 묶음 이름", () => {
    load("");
    render(<Host />);
    expect(screen.getByRole("radiogroup", { name: "응답 글자 인코딩" })).toBeInTheDocument();
    expect(radio("자동")).toHaveAttribute("aria-checked", "true");
    expect(radio("UTF-8")).toHaveAttribute("aria-checked", "false");
    expect(helpTexts()).toEqual([AUTO_HELP, SCOPE]);
    expect(document.querySelector("p code")?.textContent).toBe("<meta>");
  });

  it("EUC-KR 누름 → 칸 기록·안내 갈음, 자동으로 돌아오면 칸 삭제", async () => {
    const user = userEvent.setup();
    load("");
    render(<Host />);
    await user.click(radio("EUC-KR"));
    expect(charsetOf()).toBe("euc-kr");
    expect(useScenarioEditor.getState().yamlText).toContain("response_charset: euc-kr");
    expect(radio("EUC-KR")).toHaveAttribute("aria-checked", "true");
    expect(helpTexts()).toEqual([EUC_HELP, SCOPE]);
    await user.click(radio("자동"));
    expect(charsetOf()).toBeUndefined();
    expect(useScenarioEditor.getState().yamlText).not.toContain("response_charset");
    expect(helpTexts()).toEqual([AUTO_HELP, SCOPE]);
  });

  it("utf-8 스텝 → UTF-8 선택·UTF-8 안내", () => {
    load("    response_charset: utf-8");
    render(<Host />);
    expect(radio("UTF-8")).toHaveAttribute("aria-checked", "true");
    expect(helpTexts()).toEqual([UTF8_HELP, SCOPE]);
  });

  it("yamlError가 있으면 세 단추 모두 비활성", () => {
    load("");
    useScenarioEditor.getState().setPendingYamlText("a: [");
    useScenarioEditor.getState().commitPendingYaml();
    expect(useScenarioEditor.getState().yamlError).not.toBeNull();
    render(<Host />);
    for (const n of ["자동", "UTF-8", "EUC-KR"]) expect(radio(n)).toBeDisabled();
  });
});
