import { describe, it, expect, beforeEach, vi } from "vitest";
import { render, screen, act, fireEvent, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { FlowOutline, OutlineRowPreview, nearestByHeader } from "../FlowOutline";
import { useScenarioEditor } from "../../../scenario/store";
import { computeReorder, resolveDrop } from "../../../scenario/reorder";
import { ko } from "../../../i18n/ko";

const reset = () => useScenarioEditor.setState(useScenarioEditor.getInitialState());

const NESTED_YAML = `version: 1
name: x
cookie_jar: auto
variables: {}
steps:
  - id: "01HX0000000000000000000001"
    name: login
    type: http
    request:
      method: POST
      url: "/login"
    assert:
      - status: 200
  - id: "01HX0000000000000000000010"
    name: gate
    type: if
    cond:
      left: "{{code}}"
      op: eq
      right: "200"
    then:
      - id: "01HX0000000000000000000020"
        name: inner-loop
        type: loop
        repeat: 3
        do:
          - id: "01HX0000000000000000000021"
            name: ping
            type: http
            request:
              method: GET
              url: "/ping"
            assert:
              - status: 200
  - id: "01HX0000000000000000000030"
    name: fan-out
    type: parallel
    branches:
      - name: user
        steps:
          - id: "01HX0000000000000000000031"
            name: get-user
            type: http
            request:
              method: GET
              url: "/user"
            assert:
              - status: 200
      - name: feed
        steps:
          - id: "01HX0000000000000000000032"
            name: get-feed
            type: http
            request:
              method: GET
              url: "/feed"
            assert:
              - status: 200
`;

describe("FlowOutline render (full nesting)", () => {
  beforeEach(() => {
    reset();
    useScenarioEditor.getState().loadFromString(NESTED_YAML);
  });

  it("renders every leaf + container with full nesting", () => {
    render(<FlowOutline />);
    // top-level http
    expect(screen.getByText("login")).toBeInTheDocument();
    // method badge text (R6: color + text)
    expect(screen.getByText("POST")).toBeInTheDocument();
    // raw url shown (parity with old canvas — raw, not resolved)
    expect(screen.getByText("/login")).toBeInTheDocument();
    // if container + condition summary + THEN band
    expect(screen.getByText("gate")).toBeInTheDocument();
    expect(screen.getByText(/\{\{code\}\} eq 200/)).toBeInTheDocument();
    expect(screen.getByText("THEN")).toBeInTheDocument();
    // nested loop container + repeat badge + depth-2 leaf
    expect(screen.getByText("inner-loop")).toBeInTheDocument();
    expect(screen.getByText(/×\s*3/)).toBeInTheDocument();
    expect(screen.getByText("ping")).toBeInTheDocument();
    // parallel container + lane labels + branch leaves
    expect(screen.getByText("fan-out")).toBeInTheDocument();
    expect(screen.getByText("user")).toBeInTheDocument();
    expect(screen.getByText("feed")).toBeInTheDocument();
    expect(screen.getByText("get-user")).toBeInTheDocument();
    expect(screen.getByText("get-feed")).toBeInTheDocument();
  });

  it("긴 조건 요약은 행 안에서 말줄임되고 전체는 툴팁으로 보인다", () => {
    render(<FlowOutline />);
    const summary = screen.getByText(/\{\{code\}\} eq 200/);
    // 레이아웃은 jsdom이 못 재므로 클래스 계약으로 고정(실제 넘침 여부는 라이브 rect 실측).
    const tokens = summary.className.split(/\s+/);
    expect(tokens).toContain("truncate");
    expect(tokens).toContain("min-w-0");
    expect(tokens).not.toContain("shrink-0");
    expect(summary).toHaveAttribute("title", summary.textContent);
  });

  it("indents nested rows deeper than top-level rows", () => {
    render(<FlowOutline />);
    const top = screen.getByRole("option", { name: /login/ });
    const nested = screen.getByRole("option", { name: /ping/ });
    // depth is encoded as a data attribute (data-depth) for a deterministic assertion
    expect(Number(nested.getAttribute("data-depth"))).toBeGreaterThan(
      Number(top.getAttribute("data-depth")),
    );
  });

  it("R5: http leaf 의 이름과 URL 이 각각 truncate+title 한 줄이고 행은 items-center 다(드래그 핸들·메서드 배지 수직 중앙 정렬)", () => {
    render(<FlowOutline />);
    const name = screen.getByText("login");
    expect(name).toHaveClass("truncate");
    expect(name).toHaveAttribute("title", "login");
    const url = screen.getByText("/login");
    expect(url).toHaveClass("truncate");
    expect(url).toHaveAttribute("title", "/login");
    // 드래그 핸들(⠿)·메서드 배지를 2줄 이름/URL 블록에 대해 수직 중앙 정렬(사용자 요청 2026-06-29).
    // 블록이 최장 항목이라 스택은 시각적 무변경, 단일줄 형제(핸들/배지/⚠)만 중앙으로 내려온다.
    const row = screen.getByRole("option", { name: /login/ });
    expect(row).toHaveClass("items-center");
  });

  it("R6: 컨테이너 헤더 이름이 truncate+title 이고 행은 items-center 다", () => {
    render(<FlowOutline />);
    const gate = screen.getByText("gate"); // if 컨테이너 헤더
    expect(gate).toHaveClass("truncate");
    expect(gate).toHaveAttribute("title", "gate");
    const gateRow = screen.getByRole("option", { name: /gate/ });
    expect(gateRow).toHaveClass("items-center");
  });
});

describe("FlowOutline selection", () => {
  beforeEach(() => {
    reset();
    useScenarioEditor.getState().loadFromString(NESTED_YAML);
  });

  it("clicking a row selects that step", async () => {
    const user = userEvent.setup();
    render(<FlowOutline />);
    await user.click(screen.getByText("login"));
    expect(useScenarioEditor.getState().selectedStepId).toBe("01HX0000000000000000000001");
  });

  it("pressing Enter on a focused row selects it (keyboard a11y, M2)", async () => {
    const user = userEvent.setup();
    render(<FlowOutline />);
    const row = screen.getByRole("option", { name: /ping/ });
    row.focus();
    await user.keyboard("{Enter}");
    expect(useScenarioEditor.getState().selectedStepId).toBe("01HX0000000000000000000021");
  });

  it("clicking the empty background clears selection", async () => {
    const user = userEvent.setup();
    render(<FlowOutline />);
    // select() triggers a Zustand update that causes DndContext to re-render
    // OutlineRows outside any act() boundary → act warning cascade.
    // Wrapping the store update in act() flushes those re-renders synchronously.
    await act(async () => {
      useScenarioEditor.getState().select("01HX0000000000000000000001");
    });
    await user.click(screen.getByTestId("outline-blank"));
    expect(useScenarioEditor.getState().selectedStepId).toBeNull();
  });

  it("the selected row carries the accent highlight class", () => {
    useScenarioEditor.getState().select("01HX0000000000000000000001");
    render(<FlowOutline />);
    const row = screen.getByRole("option", { name: /login/ });
    expect(row.className).toMatch(/border-accent-500|ring-accent/);
  });
});

describe("FlowOutline url-missing badge + add buttons + empty state", () => {
  beforeEach(() => reset());

  it("renders a ⚠ badge only on http rows whose url is empty", () => {
    useScenarioEditor.getState().loadFromString(`version: 1
name: x
cookie_jar: auto
variables: {}
steps:
  - id: "01HX0000000000000000000040"
    name: "no-url"
    type: http
    request:
      method: GET
      url: ""
    assert:
      - status: 200
  - id: "01HX0000000000000000000041"
    name: "has-url"
    type: http
    request:
      method: GET
      url: "/ok"
    assert:
      - status: 200
`);
    render(<FlowOutline />);
    expect(screen.getAllByTitle("URL이 비어 있습니다")).toHaveLength(1);
  });

  it("url-missing ⚠ badge has role=img and aria-label for screen readers (a11y)", () => {
    useScenarioEditor.getState().loadFromString(`version: 1
name: x
cookie_jar: auto
variables: {}
steps:
  - id: "01HX0000000000000000000042"
    name: "empty-url"
    type: http
    request:
      method: GET
      url: ""
    assert:
      - status: 200
`);
    render(<FlowOutline />);
    const badge = screen.getByRole("img", { name: "URL이 비어 있습니다" });
    expect(badge).toBeInTheDocument();
    expect(badge).toHaveAttribute("title", "URL이 비어 있습니다");
  });

  it("shows the empty-state message and the 4 add buttons", () => {
    useScenarioEditor.getState().resetEmpty();
    render(<FlowOutline />);
    expect(screen.getByText(/HTTP 스텝을 추가해 시작하세요/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "+ HTTP 스텝" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "+ 반복(loop)" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "+ 조건(if)" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "+ 동시 실행(parallel)" })).toBeInTheDocument();
  });

  it("the add-HTTP button appends a step and selects it", async () => {
    const user = userEvent.setup();
    useScenarioEditor.getState().resetEmpty();
    render(<FlowOutline />);
    await user.click(screen.getByRole("button", { name: "+ HTTP 스텝" }));
    const st = useScenarioEditor.getState();
    expect(st.model!.steps.length).toBe(1);
    expect(st.selectedStepId).not.toBeNull();
  });

  it("selecting a top-level loop morphs the primary add button into the in-loop variant", async () => {
    const user = userEvent.setup();
    useScenarioEditor.getState().resetEmpty();
    const loopId = useScenarioEditor.getState().addLoopStep("L");
    useScenarioEditor.getState().select(loopId);
    render(<FlowOutline />);
    await user.click(screen.getByRole("button", { name: "+ 반복 안에 HTTP 스텝" }));
    const steps = useScenarioEditor.getState().model!.steps;
    expect(steps[0].type === "loop" && steps[0].do.length).toBe(2); // seed child + 1
  });
});

describe("FlowOutline drag wiring", () => {
  beforeEach(() => {
    reset();
    useScenarioEditor.getState().loadFromString(`version: 1
name: x
cookie_jar: auto
variables: {}
steps:
  - id: "01HX0000000000000000000001"
    name: first
    type: http
    request: { method: GET, url: "/1" }
    assert: [{ status: 200 }]
  - id: "01HX0000000000000000000002"
    name: second
    type: http
    request: { method: GET, url: "/2" }
    assert: [{ status: 200 }]
`);
  });

  it("renders a keyboard-operable drag handle per row", () => {
    render(<FlowOutline />);
    expect(screen.getByRole("button", { name: /"first" 스텝 순서 이동/ })).toBeInTheDocument();
  });

  it("computeReorder maps a same-group drop to moveStep's toIndex", () => {
    // 순수 매핑 단언(헬퍼는 reorder.test가 전수) — 여기선 그룹 id 순서가 모델과 일치함을 핀
    const ids = useScenarioEditor.getState().model!.steps.map((s) => s.id);
    expect(computeReorder(ids, ids[0], ids[1])).toBe(1);
  });
});

describe("FlowOutline 드래그 게이트 (yamlError, R3)", () => {
  beforeEach(() => reset());

  it("YAML 오류(yamlError) 상태면 드래그 핸들이 비활성 (R3)", () => {
    useScenarioEditor.getState().loadFromString(NESTED_YAML);
    useScenarioEditor.setState({ yamlError: "boom" });
    render(<FlowOutline />);
    expect(screen.getByRole("button", { name: ko.editor.dragHandleAria("login") })).toBeDisabled();
  });

  it("정상 상태면 드래그 핸들이 활성 (R8)", () => {
    useScenarioEditor.getState().loadFromString(NESTED_YAML);
    render(<FlowOutline />);
    expect(screen.getByRole("button", { name: ko.editor.dragHandleAria("login") })).toBeEnabled();
  });
});

describe("FlowOutline 오버레이 배선 (메커니즘은 Task 3 Playwright)", () => {
  beforeEach(() => {
    reset();
    useScenarioEditor.getState().loadFromString(NESTED_YAML);
  });

  it("오버레이 배선 후에도 live(sortable) 행의 선택 accent·드래그 핸들 button 이 유지된다", () => {
    useScenarioEditor.getState().select("01HX0000000000000000000001");
    render(<FlowOutline />);
    // live 행은 여전히 accent (overlay 추가가 선택 표시를 회귀시키지 않음)
    expect(screen.getByRole("option", { name: /login/ }).className).toMatch(
      /border-accent-500|ring-accent/,
    );
    // live 드래그 핸들은 여전히 진짜 button (프리뷰 핸들은 정적 span — 드래그 없으면 미렌더)
    expect(screen.getByRole("button", { name: /"login" 스텝 순서 이동/ })).toBeInTheDocument();
    // 컨테이너 자식 재정렬도 그대로 마운트(중첩 SortableContext 회귀 없음)
    expect(screen.getByText("ping")).toBeInTheDocument();
  });
});

describe("FlowOutline 컨테이너 노드 = 외곽 wrapper (형제 재정렬 프리뷰; 실측은 Playwright)", () => {
  beforeEach(() => {
    reset();
    useScenarioEditor.getState().loadFromString(NESTED_YAML);
  });

  it("컨테이너 헤더와 자식 밴드가 단일 wrapper 아래 함께 있다 (sortable 노드=wrapper)", () => {
    // 드래그 shift-transform 자체는 jsdom 불가(spec §6.2). 여기선 컨테이너의
    // sortable 노드가 헤더가 아니라 헤더+자식 밴드를 감싼 *외곽 wrapper*라는
    // 구조 계약만 락인한다 — 이 wrapper가 useSortable setNodeRef/transform 을
    // 받아 재정렬 프리뷰 때 컨테이너 전체(헤더+자식)가 함께 이동한다(Problem 2 fix).
    // 실제 transform 추종은 Playwright(orchestrator)로 실측.
    render(<FlowOutline />);
    const gateHeader = screen.getByRole("option", { name: /gate/ }); // if 컨테이너 헤더
    const wrapper = gateHeader.parentElement!;
    // wrapper 는 헤더 자신이 아니라 그 부모(role 없는 외곽 div)
    expect(wrapper).not.toBe(gateHeader);
    expect(wrapper.getAttribute("role")).toBeNull();
    // 같은 wrapper 안에 헤더와 깊은 자식('ping')이 함께 존재 → transform 이 둘 다 옮긴다
    expect(wrapper.contains(gateHeader)).toBe(true);
    expect(wrapper.querySelector('[aria-label="스텝: ping"]')).not.toBeNull();
  });

  it("leaf 행은 자신이 sortable 노드 — 불필요한 wrapper 로 감싸지 않는다", () => {
    render(<FlowOutline />);
    const loginRow = screen.getByRole("option", { name: /login/ }); // http leaf
    // leaf 의 부모는 그룹 컨테이너(SortableContext 래퍼 등)이고, leaf 자신이
    // role=option 인 단일 행 div — 컨테이너처럼 별도 헤더+밴드 wrapper 가 없다.
    expect(loginRow.getAttribute("data-depth")).toBe("0");
    expect(loginRow.tagName).toBe("DIV");
  });
});

describe("nearestByHeader (드롭 대상=헤더 근접도 — Problem 1)", () => {
  // 컨테이너의 sortable rect 는 자식 밴드까지 포함해 키가 크다. 드롭 대상을
  // rect 전체 중심(closestCenter)으로 고르면 중심이 자식 영역으로 내려가
  // "자식이 닿아야" 순서가 바뀐다 → nearestByHeader 는 컨테이너를 *헤더 띠*
  // 중심으로만 비교해 부모 헤더 위치가 드롭을 결정하게 한다.
  const HB = 44;

  it("키 큰 컨테이너를 rect 전체 중심이 아니라 헤더 띠 중심으로 고른다", () => {
    // leaf a: top0 h40 → 중심 20. 컨테이너 b: top50 h200 → 헤더중심 72, 전체중심 150.
    // 포인터 70: 헤더 기준이면 b(거리2), 전체중심 기준이면 a(거리50) → b 여야 한다.
    const items = [
      { id: "a", top: 0, height: 40, isContainer: false },
      { id: "b", top: 50, height: 200, isContainer: true },
    ];
    expect(nearestByHeader(items, 70, HB)).toBe("b");
  });

  it("포인터가 leaf 헤더에 가까우면 leaf 를 고른다", () => {
    const items = [
      { id: "a", top: 0, height: 40, isContainer: false },
      { id: "b", top: 50, height: 200, isContainer: true },
    ];
    expect(nearestByHeader(items, 15, HB)).toBe("a");
  });

  it("여러 형제 중 헤더 중심이 포인터에 가장 가까운 것을 고른다", () => {
    const items = [
      { id: "a", top: 0, height: 40, isContainer: false }, // 중심 20
      { id: "b", top: 44, height: 40, isContainer: false }, // 중심 64
      { id: "c", top: 88, height: 200, isContainer: true }, // 헤더중심 110
    ];
    expect(nearestByHeader(items, 60, HB)).toBe("b");
    expect(nearestByHeader(items, 108, HB)).toBe("c");
  });

  it("빈 목록은 null", () => {
    expect(nearestByHeader([], 100, HB)).toBeNull();
  });
});

describe("OutlineRowPreview (DragOverlay 프리뷰 — 비대화형 재귀)", () => {
  beforeEach(() => {
    reset();
    useScenarioEditor.getState().loadFromString(NESTED_YAML);
  });

  const stepById = (id: string) =>
    useScenarioEditor.getState().model!.steps.find((s) => s.id === id)!;

  it("컨테이너 프리뷰가 헤더 + 자식 서브트리를 재귀로 렌더한다 (#4)", () => {
    // 'gate'(if) → THEN → 'inner-loop'(loop) → 'ping'(http leaf)
    render(<OutlineRowPreview step={stepById("01HX0000000000000000000010")} depth={0} />);
    expect(screen.getByText("gate")).toBeInTheDocument();
    expect(screen.getByText("THEN")).toBeInTheDocument();
    expect(screen.getByText("inner-loop")).toBeInTheDocument();
    expect(screen.getByText("ping")).toBeInTheDocument(); // depth-2 자식까지
  });

  it("프리뷰 root 는 aria-hidden (SR 이중 구술 방지)", () => {
    const { container } = render(
      <OutlineRowPreview step={stepById("01HX0000000000000000000001")} depth={0} />,
    );
    expect(container.firstChild).toHaveAttribute("aria-hidden", "true");
  });

  it("프리뷰는 비대화형 — 진짜 button 이 없고 핸들은 정적 aria-hidden span 이다", () => {
    const { container } = render(
      <OutlineRowPreview step={stepById("01HX0000000000000000000001")} depth={0} />,
    );
    // 프리뷰 root 가 aria-hidden 이라 getByRole 은 서브트리를 제외(teeth 없음) →
    // DOM 레벨로 단언해야 진짜 button 누출을 잡는다([[implementation-rigor-over-spec]]).
    expect(container.querySelector("button")).toBeNull();
    // 핸들 글리프(⠿)는 정적 span(aria-hidden) — leaf 프리뷰엔 정확히 이 1개
    const handle = container.querySelector('span[aria-hidden="true"]');
    expect(handle?.textContent).toContain("⠿");
  });

  it("선택된 스텝이어도 프리뷰는 accent 를 표시하지 않는다 (F3 — store 미접촉)", () => {
    useScenarioEditor.getState().select("01HX0000000000000000000010"); // 'gate' 선택
    render(<OutlineRowPreview step={stepById("01HX0000000000000000000010")} depth={0} />);
    const headerRow = screen.getByText("gate").parentElement!;
    expect(headerRow.className).not.toMatch(/border-accent-500|ring-accent/);
    expect(headerRow.className).toMatch(/border-slate-200/);
  });

  it("http leaf 프리뷰가 이름/URL/메서드 배지를 렌더한다", () => {
    render(<OutlineRowPreview step={stepById("01HX0000000000000000000001")} depth={0} />);
    expect(screen.getByText("login")).toBeInTheDocument();
    expect(screen.getByText("POST")).toBeInTheDocument();
    expect(screen.getByText("/login")).toBeInTheDocument();
  });
});

const REPARENT_YAML = `version: 1
name: rp
steps:
  - id: "01HX0000000000000000000001"
    name: ping
    type: http
    request: { method: GET, url: /ping }
  - id: "01HX0000000000000000000005"
    name: gate
    type: if
    cond: { left: "1", op: eq, right: "1" }
    then:
      - id: "01HX0000000000000000000006"
        name: t1
        type: http
        request: { method: GET, url: /t1 }
`;

describe("FlowOutline re-parent 배선 (spec R3/R5)", () => {
  beforeEach(() => reset());

  it("ko placeholder 키가 존재하고, 드래그 중이 아니면 placeholder가 렌더되지 않는다", () => {
    // ko 키 단언이 Task 3 Step 3 전까지 RED(esbuild 런타임 undefined) — 이 task의 RED 씨앗.
    expect(ko.editor.emptyBandDropHint).toBeTruthy();
    useScenarioEditor.getState().loadFromString(REPARENT_YAML);
    render(<FlowOutline />);
    expect(screen.queryByText(ko.editor.emptyBandDropHint)).not.toBeInTheDocument();
  });

  it("케이스 13 순수 계약 핀 — 헤더 행 드롭은 재정렬(FlowOutline이 쓰는 resolveDrop과 동일 모듈)", () => {
    useScenarioEditor.getState().loadFromString(REPARENT_YAML);
    const steps = useScenarioEditor.getState().model!.steps;
    const res = resolveDrop(steps, steps[0].id, steps[1].id, "below");
    expect(res?.kind).toBe("move");
  });
});

const RICH_ROW_YAML = `version: 1
name: "demo"
cookie_jar: auto
variables: {}
steps:
  - id: "01HX0000000000000000000001"
    name: "login"
    type: http
    request:
      method: POST
      url: "/login"
    think_time: { min_ms: 100, max_ms: 200 }
    assert:
      - status: 200
    extract:
      - var: token
        from: body
        path: "$.token"
`;

function seedRich() {
  useScenarioEditor.setState(useScenarioEditor.getInitialState());
  useScenarioEditor.getState().loadFromString(RICH_ROW_YAML);
}

const ZERO_CHIP_YAML = `version: 1
name: "demo"
cookie_jar: auto
variables: {}
steps:
  - id: "01HX0000000000000000000001"
    name: "instant"
    type: http
    request:
      method: GET
      url: "/now"
    think_time: { min_ms: 0, max_ms: 0 }
  - id: "01HX0000000000000000000002"
    name: "inherit"
    type: http
    request:
      method: GET
      url: "/later"
`;

function seedZeroChip() {
  useScenarioEditor.setState(useScenarioEditor.getInitialState());
  useScenarioEditor.getState().loadFromString(ZERO_CHIP_YAML);
}

describe("wide 모드 행 (R9) + 활성화 훅 (R8 전제)", () => {
  it("wide: http 행에 부가 칩 + data-step-id", () => {
    seedRich();
    render(<FlowOutline wide />);
    const row = screen.getByRole("option", { name: ko.editor.outlineRowAria("login") });
    expect(row).toHaveAttribute("data-step-id", "01HX0000000000000000000001");
    expect(within(row).getByText("검증 200")).toBeInTheDocument();
    expect(within(row).getByText(ko.editor.chipAssertCodes([200]))).toBeInTheDocument();
    expect(within(row).getByText(ko.editor.wideChipExtract(1))).toHaveAttribute("title", "token");
    expect(
      within(row).getByText(ko.editor.wideChipThink(ko.editor.thinkRange(100, 200))),
    ).toBeInTheDocument();
  });

  const chipYaml = (assertBlock: string) => `version: 1
name: "demo"
cookie_jar: auto
variables: {}
steps:
  - id: "01HX0000000000000000000001"
    name: "chip"
    type: http
    request:
      method: GET
      url: "/x"
${assertBlock}`;
  const renderChip = (assertBlock: string) => {
    reset();
    useScenarioEditor.getState().loadFromString(chipYaml(assertBlock));
    render(<FlowOutline wide />);
    return screen.getByRole("option", { name: ko.editor.outlineRowAria("chip") });
  };

  it("검사 없는 스텝 — 검증 칩이 없다", () => {
    const row = renderChip("");
    expect(within(row).queryByText(/^검증/)).not.toBeInTheDocument();
    expect(within(row).queryByText("상태 코드 안 봄")).not.toBeInTheDocument();
  });

  it("코드 둘 — 「검증 200·409」", () => {
    const row = renderChip("    assert:\n      - status: [200, 409]\n");
    expect(within(row).getByText("검증 200·409")).toBeInTheDocument();
    expect(within(row).getByText(ko.editor.chipAssertCodes([200, 409]))).toBeInTheDocument();
  });

  it("코드 열둘 — 「검증 200 외 11」", () => {
    const codes = Array.from({ length: 12 }, (_, i) => 200 + i).join(", ");
    const row = renderChip(`    assert:\n      - status: [${codes}]\n`);
    expect(within(row).getByText("검증 200 외 11")).toBeInTheDocument();
  });

  it("any — 「상태 코드 안 봄」 + 주의색", () => {
    const row = renderChip("    assert:\n      - status: any\n");
    const chip = within(row).getByText("상태 코드 안 봄");
    expect(within(row).getByText(ko.editor.chipAssertAny)).toBe(chip);
    expect(chip.className).toContain("text-amber-800");
  });

  it("검사 두 줄 — 「검증 확인 필요」 + 주의색", () => {
    const row = renderChip("    assert:\n      - status: 200\n      - status: 201\n");
    const chip = within(row).getByText("검증 확인 필요");
    expect(within(row).getByText(ko.editor.chipAssertMulti)).toBe(chip);
    expect(chip.className).toContain("text-amber-800");
  });

  it("본문 줄 2개 — 회색 「본문 검사 2」 칩, 추출 칩 앞", () => {
    const row = renderChip(
      '    assert:\n      - body: { op: contains, value: "a" }\n      - body: { op: empty }\n    extract:\n      - var: t\n        from: body\n        path: "$.t"\n',
    );
    const chip = within(row).getByText(/^본문 검사 2$/);
    expect(chip.className).toContain("text-slate-600");
    const extract = within(row).getByText(ko.editor.wideChipExtract(1));
    expect(chip.compareDocumentPosition(extract) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    // 상태 코드 줄이 없으면 검증 칩은 없다
    expect(within(row).queryByText(/^검증/)).not.toBeInTheDocument();
  });

  it("칸 든 스텝 — 회색 「실패 칸」 칩, title = 요약 줄, 본문 검사 칩 뒤 (B2)", () => {
    const row = renderChip(
      '    assert:\n      - body: { op: contains, value: "a" }\n    failure_fields:\n      code: $.code\n      message: $.message\n',
    );
    const chip = within(row).getByText("실패 칸");
    expect(chip).toHaveAttribute("title", "코드 $.code · 메시지 $.message");
    expect(chip.className).toContain("text-slate-600");
    const body = within(row).getByText(/^본문 검사 1$/);
    expect(body.compareDocumentPosition(chip) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("칸만 든 스텝도 칩 묶음이 나온다 (B2)", () => {
    const row = renderChip("    failure_fields:\n      code: $.code\n");
    expect(within(row).getByText("실패 칸")).toHaveAttribute("title", "코드 $.code");
  });

  it("칸 없는 스텝은 칩 없음 (B2)", () => {
    const row = renderChip("");
    expect(within(row).queryByText("실패 칸")).not.toBeInTheDocument();
  });

  it("넓게 보기가 아니면 칸이 있어도 칩 없음 (B2)", () => {
    reset();
    useScenarioEditor
      .getState()
      .loadFromString(chipYaml("    failure_fields:\n      code: $.code\n"));
    render(<FlowOutline />);
    expect(screen.queryByText("실패 칸")).not.toBeInTheDocument();
  });

  it("any + 본문 줄 — 노란 칩도 그대로, 본문 검사 칩은 그 뒤", () => {
    const row = renderChip(
      '    assert:\n      - status: any\n      - body: { op: contains, value: "a" }\n',
    );
    const any = within(row).getByText(ko.editor.chipAssertAny);
    expect(any.className).toContain("text-amber-800");
    const chip = within(row).getByText(/^본문 검사 1$/);
    expect(any.compareDocumentPosition(chip) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("본문 줄 없는 스텝 — 본문 검사 칩 없음", () => {
    const row = renderChip("    assert:\n      - status: 200\n");
    expect(within(row).queryByText(/^본문 검사/)).not.toBeInTheDocument();
  });

  it("비-wide: 칩·data-step-id 부재 (byte-identical, R9)", () => {
    seedRich();
    render(<FlowOutline />);
    const row = screen.getByRole("option", { name: ko.editor.outlineRowAria("login") });
    expect(row).not.toHaveAttribute("data-step-id");
    expect(within(row).queryByText("검증 200")).not.toBeInTheDocument();
  });

  it("행 클릭/Enter/Space는 onActivateStep 호출, 드래그 핸들 클릭은 select만", async () => {
    seedRich();
    const user = userEvent.setup();
    const onActivate = vi.fn();
    render(<FlowOutline wide onActivateStep={onActivate} />);
    const row = screen.getByRole("option", { name: ko.editor.outlineRowAria("login") });
    await user.click(row);
    expect(onActivate).toHaveBeenCalledWith("01HX0000000000000000000001");
    onActivate.mockClear();
    fireEvent.keyDown(row, { key: "Enter" });
    fireEvent.keyDown(row, { key: " " });
    expect(onActivate).toHaveBeenCalledTimes(2);
    onActivate.mockClear();
    await user.click(screen.getByRole("button", { name: ko.editor.dragHandleAria("login") }));
    expect(onActivate).not.toHaveBeenCalled(); // 핸들 무이동 클릭은 모달 활성화 제외
    expect(useScenarioEditor.getState().selectedStepId).toBe("01HX0000000000000000000001"); // select는 유지
  });

  it("US2-②: {0,0} 스텝 칩은 'think 0–0ms'가 아니라 'think 대기없음'이다", () => {
    seedZeroChip();
    render(<FlowOutline wide />);
    const zeroRow = screen.getByRole("option", { name: ko.editor.outlineRowAria("instant") });
    expect(
      within(zeroRow).getByText(ko.editor.wideChipThink(ko.editor.thinkNoWait)),
    ).toBeInTheDocument();
    expect(within(zeroRow).queryByText(/think 0–0ms/)).not.toBeInTheDocument();
  });

  // 비목표 락인 — 표시 조건(step.think_time !== undefined)은 이 슬라이스에서
  // 바뀌지 않는다. 상속 스텝에 칩을 새로 띄우는 것은 범위 밖.
  it("US2-②: think_time이 없는 스텝엔 여전히 think 칩이 없다", () => {
    seedZeroChip();
    render(<FlowOutline wide />);
    const inheritRow = screen.getByRole("option", { name: ko.editor.outlineRowAria("inherit") });
    expect(within(inheritRow).queryByText(/^think /)).not.toBeInTheDocument();
  });
});

const DEFAULTS_ONLY_YAML = `version: 1
name: "demo"
default_think_time:
  min_ms: 500
  max_ms: 1000
steps:
  - id: "01HX0000000000000000000001"
    name: "login"
    type: http
    request:
      method: POST
      url: "/login"
`;

describe("FlowOutline wide 칩 — 시나리오 기본값 lock-in (R11, think-time-defaults)", () => {
  beforeEach(reset);

  it("wide 칩은 스텝 명시값만 — 시나리오 기본값 상속 스텝엔 think 칩이 없다", () => {
    // default_think_time만 있고 스텝엔 think_time이 없는 시나리오 — 게이트는 여전히
    // step.think_time !== undefined(FlowOutline.tsx 구현 변경 0)이라 칩이 뜨면 안 된다.
    act(() => useScenarioEditor.getState().loadFromString(DEFAULTS_ONLY_YAML));
    render(<FlowOutline wide />);
    expect(screen.queryByText(/think \d+–\d+ms/)).not.toBeInTheDocument();
  });
});

describe("FlowOutline — 조건 반복 라벨", () => {
  const Y = (extra: string) => `version: 1
name: x
cookie_jar: auto
variables: {}
steps:
  - id: "01HX0000000000000000000040"
    name: poll
    type: loop
${extra}
    do:
      - id: "01HX0000000000000000000041"
        name: ping
        type: http
        request:
          method: GET
          url: "/ping"
`;
  beforeEach(reset);

  it("조건 loop 행에 라벨과 조건 요약이 보인다", () => {
    useScenarioEditor
      .getState()
      .loadFromString(
        Y(`    repeat: 5\n    while:\n      left: "{{code}}"\n      op: eq\n      right: "200"`),
      );
    render(<FlowOutline />);
    expect(screen.getByText("조건 반복 · 최대 5")).toBeInTheDocument();
    expect(screen.getByText(/\{\{code\}\} eq 200/)).toBeInTheDocument();
  });

  it("조건 loop 행: 이름 줄 아래 둘째 줄에 조건 요약 (클래스·구조 계약 — 실제 레이아웃은 라이브 실측)", () => {
    useScenarioEditor
      .getState()
      .loadFromString(
        Y(`    repeat: 5\n    while:\n      left: "{{code}}"\n      op: eq\n      right: "200"`),
      );
    render(<FlowOutline />);
    const name = screen.getByText("poll");
    expect(name).toHaveAttribute("title", "poll");
    const nameTokens = name.className.split(/\s+/);
    expect(nameTokens).toContain("min-w-0");
    expect(nameTokens).toContain("truncate");
    const summary = screen.getByText(/\{\{code\}\} eq 200/);
    const sumTokens = summary.className.split(/\s+/);
    expect(sumTokens).toContain("truncate");
    expect(sumTokens).not.toContain("shrink-[999]");
    expect(summary).toHaveAttribute("title", "{{code}} eq 200");
    // 요약은 이름 줄(이름·개수 라벨·⚠)의 flex 형제가 아니라 둘째 줄이다.
    const nameLine = name.parentElement as HTMLElement;
    expect(summary.parentElement).toBe(nameLine.parentElement);
    expect(summary.parentElement).not.toBe(nameLine);
    expect(nameLine.contains(screen.getByText("조건 반복 · 최대 5"))).toBe(true);
    expect(nameLine.contains(summary)).toBe(false);
    expect((summary.parentElement as HTMLElement).className.split(/\s+/)).toContain("flex-col");
  });

  it("while 없는 loop은 한 줄 그대로 — 이름 클래스·요약 없음", () => {
    useScenarioEditor.getState().loadFromString(Y("    repeat: 3"));
    render(<FlowOutline />);
    const name = screen.getByText("poll");
    expect(name.className.split(/\s+/)).toContain("min-w-0");
    // 이름과 개수 라벨은 같은 부모(행)의 형제 — 둘째 줄 구조가 아니다.
    expect(name.parentElement).toBe(screen.getByText("× 3").parentElement);
  });

  it("while 없는 loop은 × 3 그대로", () => {
    useScenarioEditor.getState().loadFromString(Y("    repeat: 3"));
    render(<FlowOutline />);
    expect(screen.getByText("× 3")).toBeInTheDocument();
  });
});

const warnOutlineYaml = (think: string) => `version: 1
name: "demo"
cookie_jar: auto
variables: {}
steps:
  - id: "01HX0000000000000000000070"
    name: "주문 재시도"
    type: loop
    while:
      left: "{{code}}"
      op: ne
      right: "OK"
    do:
      - id: "01HX0000000000000000000071"
        name: "poll"
        type: http
        request:
          method: GET
          url: "/poll"
${think}        extract:
          - var: code
            from: body
            path: "$.code"
`;

describe("FlowOutline — 조건 반복 주의 아이콘 (US3)", () => {
  beforeEach(reset);

  it("경고 있는 loop 행에는 아이콘, 없는 행에는 없음", () => {
    useScenarioEditor.getState().loadFromString(warnOutlineYaml(""));
    const { unmount } = render(<FlowOutline />);
    expect(screen.getByLabelText("주문 재시도 반복 조건 주의")).toBeInTheDocument();
    unmount();
    useScenarioEditor
      .getState()
      .loadFromString(
        warnOutlineYaml("        think_time: { min_ms: 500, max_ms: 500 }\n").replace(
          'op: ne\n      right: "OK"',
          'op: eq\n      right: "WAIT"',
        ),
      );
    render(<FlowOutline />);
    expect(screen.queryByLabelText("주문 재시도 반복 조건 주의")).toBeNull();
  });
});

describe("FlowOutline 흐름 나누기", () => {
  beforeEach(reset);

  it("mix_row_truncates_with_title", () => {
    const names = Array.from({ length: 50 }, (_, i) => `${i}`.padStart(100, "가"));
    const stepId = (i: number) => `01HY${String(i).padStart(22, "0")}`;
    useScenarioEditor.getState().loadFromString(`version: 1
name: m
steps:
  - { id: "${stepId(98)}", name: 앞, type: http, request: { method: GET, url: /a } }
  - id: "${stepId(99)}"
    name: 하는 일
    type: mix
    flows:
${names
  .map(
    (n, i) =>
      `      - { name: "${n}", steps: [{ id: "${stepId(i)}", name: in${i}, type: http, request: { method: GET, url: /s } }] }`,
  )
  .join("\n")}
`);
    expect(useScenarioEditor.getState().yamlError).toBeNull();
    render(<FlowOutline />);

    const summary = ko.editor.mixFlows(50, names);
    const el = screen.getByTitle((t) => t === summary.trim() || t === summary, {
      normalizer: (x) => x,
    });
    expect(el.className.split(/\s+/)).toContain("truncate");
    expect(el.getAttribute("title")).toBe(summary);

    const handle = screen.getByRole("button", { name: ko.editor.dragHandleAria("하는 일") });
    expect(handle).toBeDisabled();
    expect(handle).toHaveAttribute("title", ko.editor.mixLocked);
    expect(screen.getByRole("button", { name: ko.editor.dragHandleAria("앞") })).toBeEnabled();

    expect(screen.getAllByRole("option")).toHaveLength(2);

    const note = screen.getByText(ko.editor.mixYamlOnly);
    expect(note.className.split(/\s+/)).toContain("shrink-0");
    expect(el.contains(note)).toBe(false);
  });
});
