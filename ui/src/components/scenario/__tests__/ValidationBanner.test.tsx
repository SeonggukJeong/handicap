import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { ko } from "../../../i18n/ko";
import { useScenarioEditor } from "../../../scenario/store";
import { ValidationBanner } from "../ValidationBanner";

const ULID_A = "01ARZ3NDEKTSV4RRFFQ69G5FA1";

const EMPTY_URL_YAML = `version: 1
name: s
steps:
  - type: http
    id: ${ULID_A}
    name: ping
    request:
      method: GET
      url: ""
`;

beforeEach(() => {
  useScenarioEditor.setState(useScenarioEditor.getInitialState());
});

describe("ValidationBanner", () => {
  it("문제 0건이면 렌더하지 않는다", () => {
    useScenarioEditor.getState().loadFromString('version: 1\nname: "x"\nsteps: []\n');
    render(<ValidationBanner />);
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
  });

  it("빈 URL 스텝을 나열하고 클릭 시 해당 스텝을 선택한다 (탭 전환 없음)", async () => {
    const user = userEvent.setup();
    useScenarioEditor.getState().loadFromString(EMPTY_URL_YAML);
    render(<ValidationBanner />);

    expect(screen.getByText(ko.editor.problemsBannerTitle(1))).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /"ping" 스텝의 URL이 비어/ }));
    expect(useScenarioEditor.getState().selectedStepId).toBe(ULID_A);
  });

  it("배너는 role=status + aria-label + Callout warn 캐넌 클래스(rounded-md/bg-amber-50)로 렌더된다", () => {
    useScenarioEditor.getState().loadFromString(EMPTY_URL_YAML);
    render(<ValidationBanner />);
    const banner = screen.getByRole("status", { name: ko.editor.problemsBannerAria });
    expect(banner).toHaveClass("rounded-md");
    expect(banner).toHaveClass("bg-amber-50");
  });

  it("게이트 에러는 스텝 항목을 숨기고 한국어 매핑 + YAML 모달 열기 버튼만 보인다", async () => {
    const user = userEvent.setup();
    const onOpenYaml = vi.fn();
    useScenarioEditor.getState().loadFromString(EMPTY_URL_YAML);
    useScenarioEditor.setState({ yamlError: "steps.0.request.url: Required" });
    render(<ValidationBanner onOpenYaml={onOpenYaml} />);

    expect(screen.queryByRole("button", { name: /"ping"/ })).not.toBeInTheDocument();
    expect(screen.getAllByRole("button")).toHaveLength(1);
    expect(screen.getByText(ko.editor.gateRequired("steps.0.request.url"))).toBeInTheDocument();
    expect(screen.getByText(ko.editor.problemGateIntro)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: ko.editor.problemGateAction }));
    expect(onOpenYaml).toHaveBeenCalledTimes(1);
  });

  it("yamlError 상태면 편집 차단 안내를 렌더한다 (R4)", () => {
    useScenarioEditor.getState().loadFromString(EMPTY_URL_YAML);
    useScenarioEditor.setState({ yamlError: "steps.0.request.url: Required" });
    render(<ValidationBanner />);
    expect(screen.getByText(ko.editor.editBlockedWhileInvalid)).toBeInTheDocument();
  });

  it("step 문제만 있고 yamlError가 없으면 편집 차단 안내는 없다 (R4)", () => {
    useScenarioEditor.getState().loadFromString(EMPTY_URL_YAML); // 빈 URL=step 문제, yamlError=null
    render(<ValidationBanner />);
    expect(screen.queryByText(ko.editor.editBlockedWhileInvalid)).not.toBeInTheDocument();
  });

  it("게이트 배너 낭독 순서: 제목 → intro → 액션 버튼 (a11y-bundle C1)", () => {
    useScenarioEditor.getState().loadFromString(EMPTY_URL_YAML);
    useScenarioEditor.setState({ yamlError: "steps.0.request.url: Required" });
    render(<ValidationBanner />);

    const title = screen.getByText(/시나리오 문제 \d+건/);
    const intro = screen.getByText(ko.editor.problemGateIntro);
    const action = screen.getByRole("button", { name: ko.editor.problemGateAction });

    expect(title.compareDocumentPosition(intro) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(intro.compareDocumentPosition(action) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });
});

describe("ValidationBanner — 추출 경로", () => {
  const A = "01HX0000000000000000000001";
  const B = "01HX0000000000000000000002";
  const st = () => useScenarioEditor.getState();
  const step = (id: string, name: string, url: string, extracts: string[]) => `  - type: http
    id: ${id}
    name: '${name}'
    request: { method: GET, url: "${url}" }
    extract: [${extracts.join(", ")}]
`;
  const load = (...steps: string[]) => {
    st().loadFromString(`version: 1\nname: s\nsteps:\n${steps.join("")}`);
    expect(st().model).not.toBeNull();
  };
  const ok = (v: string) => `{ var: ${v}, from: body, path: $.a }`;
  const bad = (v: string) => `{ var: ${v}, from: body, path: $..a..b }`;
  const URL = "http://x/a";
  const lines = () => within(screen.getByRole("list")).getAllByRole("listitem");
  const line = (name: string) => screen.getByRole("button", { name: new RegExp(`^"${name}"`) });

  it("추출 줄을 누르면 스텝을 고른 뒤 그 칸으로 초점을 청한다", async () => {
    const user = userEvent.setup();
    load(step(A, "가", "", [ok("a"), bad("b")]));
    const seen: unknown[] = [];
    const onSelectStep = vi.fn(() => void seen.push(st().flowFocus));
    render(<ValidationBanner onSelectStep={onSelectStep} />);
    await user.click(screen.getByRole("button", { name: /URL이 비어/ }));
    expect(onSelectStep).toHaveBeenLastCalledWith(A);
    expect(st().flowFocus).toBeNull();

    const extractLine = screen.getByRole("button", { name: /추출 b/ });
    expect(extractLine).toHaveTextContent(
      '"가" 스텝의 추출 b: 추출 경로에는 ..를 한 번만 쓸 수 있습니다',
    );
    expect(within(extractLine).getByText("..").tagName).toBe("CODE");
    await user.click(extractLine);
    expect(onSelectStep).toHaveBeenCalledTimes(2);
    expect(onSelectStep).toHaveBeenLastCalledWith(A);
    expect(st().flowFocus).toEqual({ kind: "extract", stepId: A, index: 1, field: "path" });
    // 스텝을 고르는 동안에는 아직 청하지 않았다.
    expect(seen).toEqual([null, null]);
  });

  it("onSelectStep이 없으면 스토어에서 스텝을 고른다", async () => {
    const user = userEvent.setup();
    load(step(A, "가", URL, [bad("a")]));
    render(<ValidationBanner />);
    await user.click(line("가"));
    expect(st().selectedStepId).toBe(A);
  });

  it("스텝 이름의 백틱은 글자 그대로 보인다", () => {
    load(step(A, "a`b", URL, [bad("v")]), step(B, "c`d", "", []));
    render(<ValidationBanner />);
    expect(lines().map((l) => l.textContent)).toEqual([
      '"a`b" 스텝의 추출 v: 추출 경로에는 ..를 한 번만 쓸 수 있습니다',
      ko.editor.problemEmptyUrl("c`d"),
    ]);
  });

  it("누르는 동안 목록이 바뀌지 않는다", async () => {
    load(step(A, "가", URL, [bad("a")]), step(B, "나", URL, [bad("b")]));
    const onSelectStep = vi.fn();
    render(<ValidationBanner onSelectStep={onSelectStep} />);
    const pressed = line("나");
    fireEvent.mouseDown(pressed);
    act(() => st().setStepExtract(A, [{ var: "a", from: "body", path: "$.a" }]));
    expect(lines()).toHaveLength(2);
    expect(screen.getByText(ko.editor.problemsBannerTitle(2))).toBeInTheDocument();
    fireEvent.mouseUp(pressed);
    fireEvent.click(pressed);
    expect(onSelectStep).toHaveBeenCalledWith(B);
    expect(st().flowFocus).toEqual({ kind: "extract", stepId: B, index: 0, field: "path" });
    await waitFor(() => expect(lines()).toHaveLength(1));

    fireEvent.mouseDown(document.body);
    act(() => st().setStepExtract(B, []));
    expect(lines()).toHaveLength(1);
    fireEvent.mouseUp(document.body);
    await waitFor(() => expect(screen.queryByRole("status")).not.toBeInTheDocument());
  });

  it("누르는 동안 앞의 추출이 빠졌으면 지금 번호로, 그 문제가 없어졌으면 스텝만 고른다", () => {
    load(step(A, "가", URL, [ok("a"), bad("b")]));
    const onSelectStep = vi.fn();
    render(<ValidationBanner onSelectStep={onSelectStep} />);
    const press = (during: () => void) => {
      const pressed = line("가");
      fireEvent.mouseDown(pressed);
      act(during);
      fireEvent.mouseUp(pressed);
      fireEvent.click(pressed);
    };
    press(() => st().setStepExtract(A, [{ var: "b", from: "body", path: "$..a..b" }]));
    expect(st().flowFocus).toEqual({ kind: "extract", stepId: A, index: 0, field: "path" });

    act(() => st().requestFlowFocus(null));
    press(() => st().setStepExtract(A, [{ var: "b", from: "body", path: "$.a" }]));
    expect(onSelectStep).toHaveBeenCalledTimes(2);
    expect(st().flowFocus).toBeNull();
  });

  it("스텝 줄이 있는 목록만 높이를 묶고 안에서 스크롤한다", () => {
    load(step(A, "가", URL, [bad("a")]));
    render(<ValidationBanner />);
    expect(screen.getByRole("list")).toHaveClass("max-h-40", "overflow-auto");
    act(() => useScenarioEditor.setState({ yamlError: "steps.0.request.url: Required" }));
    expect(screen.getByRole("list")).not.toHaveClass("max-h-40");
    expect(screen.getByRole("list")).not.toHaveClass("overflow-auto");
  });
});
