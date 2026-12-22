import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TestRunSection } from "../TestRunSection";
import { ko } from "../../../i18n/ko";

// Spy on the test-run mutation. We mock the whole hooks module so that
// useTestRun's mutate is observable and the EnvironmentPicker's data hooks
// (useEnvironment/useEnvironments) return empty stubs (no QueryClient needed).
const mutate = vi.fn();
let isPending = false;
// data controls whether TestRunPanel (and the addedNote region) renders
let testRunData: unknown = undefined;
// error controls whether the error Callout renders
let testRunError: unknown = null;
vi.mock("../../../api/hooks", () => ({
  useTestRun: () => ({ mutate, isPending, error: testRunError, data: testRunData, reset: vi.fn() }),
  useTestRunSequential: () => ({
    mutate: vi.fn(),
    isPending: false,
    error: null,
    data: undefined,
    reset: vi.fn(),
  }),
  useEnvironment: () => ({ data: undefined }),
  useEnvironments: () => ({ data: [] }),
}));

// Capture the onAddExtract callback from TestRunPanel so the test can invoke it
// without needing to simulate deep panel interactions or a real ScenarioTrace.
let capturedOnAddExtract: ((stepId: string, extract: { var: string }) => void) | undefined;
vi.mock("../TestRunPanel", () => ({
  TestRunPanel: (props: { onAddExtract?: (stepId: string, extract: { var: string }) => void }) => {
    capturedOnAddExtract = props.onAddExtract;
    return <div data-testid="test-run-panel-stub" />;
  },
}));

// 데이터셋 칸이 받는 「행마다 도는 요청 수」를 잡는다.
const leafCounts: number[] = [];
vi.mock("../TestRunDatasetSection", () => ({
  TestRunDatasetSection: (props: { expectedLeafCount: number }) => {
    leafCounts.push(props.expectedLeafCount);
    return null;
  },
}));

// Stub the scenario store so addStepExtract doesn't blow up.
const select = vi.fn();
// 고칠 곳이 있는 본문 검사 초안의 스텝 id(body-check A1) — 테스트마다 바꿀 수 있게.
const draft: { ids: string[] } = { ids: [] };
const DRAFT_MODEL = {
  version: 1,
  name: "s",
  cookie_jar: "auto",
  variables: {},
  steps: [{ id: "a", name: "로그인", type: "http", request: { method: "GET", url: "/" } }],
};
vi.mock("../../../scenario/store", () => ({
  useScenarioEditor: Object.assign(
    vi.fn((selector?: (s: never) => unknown) =>
      selector
        ? selector({
            selectedStepId: null,
            model: DRAFT_MODEL,
            bodyDraftIssueStepIds: () => draft.ids,
            failureFieldDraftIssueStepIds: () => [],
          } as never)
        : undefined,
    ),
    {
      getState: () => ({ addStepExtract: vi.fn(), select }),
    },
  ),
}));

const VALID_YAML = `version: 1
name: s
steps:
  - type: http
    id: a
    request:
      method: GET
      url: http://x/ping
`;

beforeEach(() => {
  mutate.mockReset();
  isPending = false;
  testRunData = undefined;
  testRunError = null;
  capturedOnAddExtract = undefined;
  select.mockReset();
  draft.ids = [];
});
afterEach(() => {
  vi.clearAllMocks();
});

describe("TestRunSection apply_think_time toggle", () => {
  it("passes apply_think_time when the toggle is checked", async () => {
    const user = userEvent.setup();
    render(<TestRunSection yamlText={VALID_YAML} />);

    await user.click(screen.getByRole("checkbox", { name: /think time/i }));
    await user.click(screen.getByRole("button", { name: /미리 실행/i }));

    expect(mutate).toHaveBeenCalledTimes(1);
    expect(mutate.mock.calls[0][0]).toMatchObject({ apply_think_time: true });
  });

  it("passes apply_think_time false when the toggle is unchecked", async () => {
    const user = userEvent.setup();
    render(<TestRunSection yamlText={VALID_YAML} />);

    await user.click(screen.getByRole("button", { name: /미리 실행/i }));

    expect(mutate).toHaveBeenCalledTimes(1);
    expect(mutate.mock.calls[0][0]).toMatchObject({ apply_think_time: false });
  });
});

describe("TestRunSection — 고칠 곳이 있는 본문 검사 초안 (body-check A1, US5)", () => {
  const BLOCKED = "본문 검사 줄에 고칠 곳이 있습니다 — 스텝 「로그인」";
  it("초안 문제가 있으면 미리 실행 비활성 + 스텝 이름을 넣은 안내, 없으면 안내 없음", () => {
    draft.ids = ["a"];
    const { unmount } = render(<TestRunSection yamlText={VALID_YAML} />);
    expect(screen.getByRole("button", { name: /미리 실행/i })).toBeDisabled();
    expect(screen.getByText(BLOCKED)).toBeInTheDocument();
    unmount();
    draft.ids = [];
    render(<TestRunSection yamlText={VALID_YAML} />);
    expect(screen.getByRole("button", { name: /미리 실행/i })).toBeEnabled();
    expect(screen.queryByText(BLOCKED)).not.toBeInTheDocument();
  });
});

describe("TestRunSection 제목/안내 (목적 자명화)", () => {
  it("컨트롤 제목과 안내 문구를 렌더한다", () => {
    render(<TestRunSection yamlText={VALID_YAML} />);
    expect(screen.getByRole("heading", { name: "시나리오 미리 테스트" })).toBeInTheDocument();
    expect(screen.getByText(/저장·부하 없이 현재 내용으로/)).toBeInTheDocument();
  });
});

describe("TestRunSection addedNote transience", () => {
  it("새 test-run 발사 시 이전 '추출 추가됨' 안내가 지워진다", async () => {
    const user = userEvent.setup();
    // 1) data가 있으면 TestRunPanel(stub)이 렌더되고 onAddExtract가 캡처된다
    testRunData = { steps: [] };
    render(<TestRunSection yamlText={VALID_YAML} />);

    // stub이 렌더됐는지 + onAddExtract가 캡처됐는지 확인
    expect(screen.getByTestId("test-run-panel-stub")).toBeInTheDocument();
    expect(capturedOnAddExtract).toBeDefined();

    // 2) onAddExtract를 직접 호출해 addedNote를 설정한다
    act(() => {
      capturedOnAddExtract!("step-1", { var: "token" });
    });
    expect(screen.getByRole("status", { hidden: true })).toHaveTextContent("추출 추가됨");

    // 3) 새 test-run 발사 — fire() 안에서 setAddedNote(null)이 불려야 한다
    await user.click(screen.getByRole("button", { name: /미리 실행/i }));

    // 안내가 사라졌어야 한다
    expect(screen.queryByRole("status", { hidden: true })).not.toBeInTheDocument();
  });
});

// 스트립 렌더용 fixture — id는 유효 ULID 필수(비-ULID면 parseScenarioDoc가 실패해 스트립이 안 뜸)
const CHIP_YAML = `version: 1
name: s
steps:
  - id: "01HX0000000000000000000001"
    name: ping
    type: http
    request:
      method: GET
      url: http://x/ping
`;

describe("TestRunSection flow chip strip (spec R1/R6)", () => {
  it("파싱 가능한 버퍼면 스트립을 렌더하고 칩 클릭이 store select로 배선된다", async () => {
    const user = userEvent.setup();
    render(<TestRunSection yamlText={CHIP_YAML} />);
    expect(screen.getByRole("group", { name: "테스트 흐름" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "ping" }));
    expect(select).toHaveBeenCalledWith("01HX0000000000000000000001");
  });

  it("파싱 불가 버퍼면 스트립을 렌더하지 않는다", () => {
    render(<TestRunSection yamlText={"version: ["} />);
    expect(screen.queryByRole("group", { name: "테스트 흐름" })).not.toBeInTheDocument();
  });
});

describe("TestRunSection — maxRequests input adopts primitive Input (design-system-editor)", () => {
  it("maxRequests input uses primitive Input with accent focus-ring class", () => {
    render(<TestRunSection yamlText={VALID_YAML} />);
    const maxRequests = screen.getByLabelText("최대 요청 수") as HTMLInputElement;
    expect(maxRequests).toHaveClass("focus:ring-accent-500/30"); // Input BASE — RED before migration
    expect(maxRequests.type).toBe("number");
  });
});

describe("TestRunSection — error state adopts Callout (design-system-editor)", () => {
  it("renders the test-run error as a roleless error Callout box", () => {
    testRunError = new Error("boom");
    render(<TestRunSection yamlText={VALID_YAML} />);
    const message = screen.getByText("boom");
    const box = message.closest("div");
    expect(box).toHaveClass("rounded-md"); // Callout box — RED before migration (raw <p> has no box)
    expect(box).toHaveClass("bg-red-50");
    expect(box).not.toHaveAttribute("role"); // roleless (R7)
  });

  it("keeps the success emerald role=status inline note untouched (frozen R7)", () => {
    testRunData = { steps: [] };
    render(<TestRunSection yamlText={VALID_YAML} />);
    act(() => {
      capturedOnAddExtract!("step-1", { var: "token" });
    });
    const note = screen.getByRole("status", { hidden: true });
    expect(note).toHaveClass("text-emerald-700");
  });
});

describe("TestRunSection 칩 스트립 캡+펼치기 토글 (editor-wide-view-overflow US1)", () => {
  // Element.prototype getter spy는 단언 throw에도 반드시 원복돼야 한다(누수 시 후속
  // 케이스 오염) — in-body restore가 아니라 afterEach로. 파일 기존 afterEach의
  // clearAllMocks는 spy 원복을 안 한다.
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("칩 스트립 overflow 시 펼치기 토글 노출 — expandable 배선", () => {
    // jsdom getter mock은 render 전에, Element.prototype 대상 (spec 리스크 노트)
    vi.spyOn(Element.prototype, "scrollHeight", "get").mockReturnValue(300);
    vi.spyOn(Element.prototype, "clientHeight", "get").mockReturnValue(96);
    render(<TestRunSection yamlText={CHIP_YAML} />);
    const strip = screen.getByRole("group", { name: ko.editor.testFlowTitle });
    expect(
      within(strip).getByRole("button", { name: ko.editor.chipStripExpand }),
    ).toBeInTheDocument();
  });
});

describe("TestRunSection 흐름 나누기", () => {
  it("행마다 도는 요청 수는 앞뒤 스텝 × 흐름 수 + 흐름 안 스텝", () => {
    const http = (n: number) =>
      `{ id: "01HX00000000000000000000${n}", name: s${n}, type: http, request: { method: GET, url: /s } }`;
    leafCounts.length = 0;
    render(
      <TestRunSection
        yamlText={`version: 1
name: m
steps:
  - ${http(10)}
  - id: "01HX0000000000000000000090"
    name: mix
    type: mix
    flows:
      - { name: a, steps: [${http(11)}] }
      - { name: b, steps: [${http(12)}, ${http(13)}, ${http(14)}] }
  - ${http(15)}
`}
      />,
    );
    expect(leafCounts.at(-1)).toBe(8);
  });
});
