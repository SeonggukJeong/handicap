import { act, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { stringify } from "yaml";
import { useScenarioEditor } from "../../../scenario/store";
import { findMix, type Step } from "../../../scenario/model";
import { DragPreview, FlowOutline } from "../FlowOutline";

const id = (n: number) => `01HX${String(n).padStart(22, "0")}`;
const http = (n: number, name: string, url = `/${n}`, extract: string[] = []) => ({
  id: id(n),
  name,
  type: "http",
  request: { method: "GET", url },
  extract: extract.map((v) => ({ var: v, from: "body", path: "$.v" })),
});
const flow = (name: string, ...steps: unknown[]) => ({ name, steps });
const MIX = id(90);
const mix = (...flows: unknown[]) => ({ id: MIX, name: "하는 일", type: "mix", flows });

const st = () => useScenarioEditor.getState();
function load(steps: unknown[], setup: unknown[] = []) {
  st().loadFromString(
    stringify({
      version: 1,
      name: "t",
      ...(setup.length > 0 ? { setup: { steps: setup } } : {}),
      steps,
    }),
  );
  expect(st().yamlError).toBeNull();
}
const flows = () => findMix(st().model!.steps)!.flows;
const row = (name: string) => screen.getByRole("option", { name: `스텝: ${name}` });
const flowBox = (name: string) => screen.getByRole("group", { name });
const button = (name: string) => screen.getByRole("button", { name });
const tokens = (el: Element) => el.className.split(/\s+/);

const RACE = [
  http(1, "오늘 경주 확인"),
  mix(
    flow("목록 보기", http(2, "경주 목록")),
    flow("구매", http(3, "배당률 조회"), http(4, "구매하기")),
  ),
];

beforeEach(() => {
  useScenarioEditor.setState(useScenarioEditor.getInitialState());
});

describe("흐름 나누기 카드", () => {
  it("머리·흐름 이름·요청 수·안의 스텝을 모두 보인다", () => {
    load(RACE);
    render(<FlowOutline />);
    expect(row("하는 일")).toHaveTextContent("⑂ 흐름 나누기하는 일");
    expect(screen.getByText("반복할 때마다 하나만 실행")).toBeInTheDocument();
    expect(within(flowBox("목록 보기")).getByText("요청 1개")).toBeInTheDocument();
    expect(within(flowBox("구매")).getByText("요청 2개")).toBeInTheDocument();
    expect(
      within(flowBox("구매"))
        .getAllByRole("option")
        .map((r) => r.getAttribute("aria-label")),
    ).toEqual(["스텝: 배당률 조회", "스텝: 구매하기"]);
    expect(row("경주 목록")).toHaveAttribute("data-depth", "0");
    expect(row("경주 목록")).toHaveAttribute("data-step-id", id(2));
    expect(screen.queryByText(/YAML에서 고칩니다/)).not.toBeInTheDocument();
  });

  it("요청 수는 반복·조건 안의 요청까지 센다", () => {
    load([
      mix(
        flow("구매", http(2, "a"), {
          id: id(3),
          name: "다시",
          type: "loop",
          repeat: 5,
          do: [http(4, "b"), http(5, "c")],
        }),
      ),
    ]);
    render(<FlowOutline />);
    expect(screen.getByText("요청 3개")).toBeInTheDocument();
    expect(row("b")).toHaveAttribute("data-step-id", id(4));
  });

  it("머리와 스텝의 손잡이는 켜져 있고, 머리를 누르면 흐름 나누기가 골라진다", async () => {
    const user = userEvent.setup();
    load(RACE);
    render(<FlowOutline />);
    for (const name of ["하는 일", "경주 목록"])
      expect(button(`"${name}" 스텝 순서 이동 (드래그)`)).toBeEnabled();
    await user.click(row("하는 일"));
    expect(st().selectedStepId).toBe(MIX);
    expect(row("하는 일")).toHaveAttribute("aria-selected", "true");
  });

  it("긴 이름은 줄이고 title로 끝까지 보인다", () => {
    const long = "가".repeat(100);
    load([mix(flow(long, http(2, "a")))]);
    render(<FlowOutline />);
    const name = button(long);
    expect(tokens(name)).toContain("truncate");
    expect(name).toHaveAttribute("title", long);
  });
});

describe("좁은 흐름 안의 행", () => {
  const LOOP = { id: id(2), name: "다시", type: "loop", repeat: 5, do: [http(3, "a")] };
  const IF = {
    id: id(4),
    name: "한도를 넘었을 때",
    type: "if",
    cond: { left: "{{limit}}", op: "eq", right: "0" },
    then: [http(5, "빈 주소", "")],
  };
  const nameColumn = (name: string) => within(row(name)).getByTitle(name).parentElement!;

  it("반복 횟수·조건은 이름 아래 줄에, ⚠는 행 오른쪽 끝에 온다", () => {
    load([mix(flow("구매", LOOP, IF))]);
    render(<FlowOutline />);
    expect(nameColumn("다시")).toHaveTextContent("다시× 5");
    expect(nameColumn("한도를 넘었을 때")).toHaveTextContent("{{limit}}");
    for (const name of ["다시", "한도를 넘었을 때", "빈 주소"])
      expect(tokens(nameColumn(name))).toEqual(
        expect.arrayContaining(["min-w-0", "flex-1", "flex-col"]),
      );
  });

  it("흐름 나누기가 없으면 행은 전과 같다", () => {
    load([LOOP, IF]);
    render(<FlowOutline />);
    expect(nameColumn("다시")).toBe(row("다시"));
    expect(nameColumn("한도를 넘었을 때")).toBe(row("한도를 넘었을 때"));
    expect(tokens(nameColumn("빈 주소"))).toEqual(["flex", "min-w-0", "flex-col"]);
    expect(within(row("빈 주소")).getByTitle("").textContent).toBe("");
    expect(tokens(screen.getByTestId("outline-blank"))).not.toContain("px-0.5");
  });
});

describe("접기", () => {
  it("흐름 하나를 접고 편다", async () => {
    const user = userEvent.setup();
    load(RACE);
    render(<FlowOutline />);
    expect(button("구매 접기")).toHaveAttribute("aria-expanded", "true");
    await user.click(button("구매 접기"));
    expect(screen.queryByRole("option", { name: "스텝: 구매하기" })).not.toBeInTheDocument();
    expect(within(flowBox("구매")).queryByText("+ HTTP 스텝")).not.toBeInTheDocument();
    expect(row("경주 목록")).toBeInTheDocument();
    expect(button("구매 펼치기")).toHaveAttribute("aria-expanded", "false");
    await user.click(button("구매 펼치기"));
    expect(row("구매하기")).toBeInTheDocument();
  });

  it("모두 접기 ↔ 모두 펼치기", async () => {
    const user = userEvent.setup();
    load(RACE);
    render(<FlowOutline />);
    await user.click(button("구매 접기"));
    await user.click(button("모두 접기")); // 하나만 접혀 있으면 아직 「모두 접기」
    expect(screen.queryByRole("option", { name: "스텝: 경주 목록" })).not.toBeInTheDocument();
    await user.click(button("모두 펼치기"));
    expect(row("경주 목록")).toBeInTheDocument();
    expect(row("구매하기")).toBeInTheDocument();
    expect(button("모두 접기")).toBeInTheDocument();
  });

  it("흐름이 하나면 모두 접기 단추가 없다", () => {
    load([mix(flow("구매", http(2, "a")))]);
    render(<FlowOutline />);
    expect(screen.queryByRole("button", { name: "모두 접기" })).not.toBeInTheDocument();
    expect(button("구매 접기")).toBeInTheDocument();
  });

  const HINT = "이 흐름 안에 확인할 스텝이 있습니다";
  const loop = (child: unknown) => ({
    id: id(8),
    name: "다시",
    type: "loop",
    repeat: 3,
    while: { left: "{{code}}", op: "ne", right: "OK" },
    do: [child],
  });
  it.each([
    ["URL 빈 칸", [mix(flow("구매", http(2, "a", "")), flow("그 밖", http(3, "b")))]],
    [
      "일부 흐름 값",
      [
        mix(
          flow("구매", http(2, "a", "/{{ticket}}")),
          flow("그 밖", http(3, "b", "/b", ["ticket"])),
        ),
      ],
    ],
    [
      "반복 경고(대기 없음)",
      [mix(flow("구매", loop(http(2, "a", "/a", ["code"]))), flow("그 밖", http(3, "b")))],
    ],
    [
      "반복 안의 URL 빈 칸",
      [
        mix(
          flow("구매", {
            id: id(8),
            name: "다시",
            type: "loop",
            repeat: 3,
            do: [http(2, "a", "")],
          }),
          flow("그 밖", http(3, "b")),
        ),
      ],
    ],
  ])("접힌 흐름 안에 확인할 스텝이 있으면 이름 옆에 ⚠: %s", async (_kind, steps) => {
    const user = userEvent.setup();
    load(steps);
    render(<FlowOutline />);
    expect(screen.queryByLabelText(HINT)).not.toBeInTheDocument();
    await user.click(button("모두 접기"));
    expect(within(flowBox("구매")).getByLabelText(HINT)).toHaveAttribute("title", HINT);
    expect(within(flowBox("그 밖")).queryByLabelText(HINT)).not.toBeInTheDocument();
    await user.click(button("모두 펼치기"));
    expect(screen.queryByLabelText(HINT)).not.toBeInTheDocument();
  });
});

describe("흐름에 스텝 넣기", () => {
  it("+ HTTP 스텝은 그 흐름 끝에 새 요청을 넣고 고른다", async () => {
    const user = userEvent.setup();
    load(RACE);
    render(<FlowOutline />);
    await user.click(within(flowBox("목록 보기")).getByRole("button", { name: "+ HTTP 스텝" }));
    const steps = flows()[0].steps;
    expect(steps.map((s) => s.name)).toEqual(["경주 목록", "새 요청"]);
    expect(st().selectedStepId).toBe(steps[1].id);
    expect(st().model!.steps).toHaveLength(2);
  });

  it.each([
    ["+ 반복(loop)", "loop"],
    ["+ 조건(if)", "if"],
    ["+ 동시 실행(parallel)", "parallel"],
  ])("▾에서 %s을 넣는다", async (label, type) => {
    const user = userEvent.setup();
    load(RACE);
    render(<FlowOutline />);
    const open = button("구매에 다른 스텝 넣기");
    expect(open).toHaveAttribute("aria-expanded", "false");
    await user.click(open);
    expect(open).toHaveAttribute("aria-expanded", "true");
    await user.click(within(flowBox("구매")).getByRole("button", { name: label }));
    const added = flows()[1].steps[2];
    expect(added.type).toBe(type);
    expect(st().selectedStepId).toBe(added.id);
    expect(within(flowBox("구매")).queryByRole("button", { name: label })).not.toBeInTheDocument();
  });

  it("▾ 목록은 세 항목이고 Esc와 바깥 클릭으로 닫힌다", async () => {
    const user = userEvent.setup();
    load(RACE);
    render(<FlowOutline />);
    const box = within(flowBox("구매"));
    const items = () => box.queryAllByRole("button", { name: /^\+ (반복|조건|동시)/ });
    expect(items()).toHaveLength(0);
    await user.click(button("구매에 다른 스텝 넣기"));
    expect(items()).toHaveLength(3);
    await user.keyboard("{Escape}");
    expect(items()).toHaveLength(0);
    expect(button("구매에 다른 스텝 넣기")).toHaveFocus();
    await user.click(button("구매에 다른 스텝 넣기"));
    await user.click(screen.getByText("반복할 때마다 하나만 실행"));
    expect(items()).toHaveLength(0);
    await user.click(button("구매에 다른 스텝 넣기"));
    await user.click(button("구매에 다른 스텝 넣기"));
    expect(items()).toHaveLength(0);
  });
});

describe("흐름 추가", () => {
  const LIMIT = "흐름은 50개까지 둘 수 있습니다.";

  it("맨 아래에 새 흐름을 만들고 이름 칸에 초점을 부탁한다", async () => {
    const user = userEvent.setup();
    load(RACE);
    const onActivateStep = vi.fn();
    render(<FlowOutline onActivateStep={onActivateStep} />);
    expect(screen.queryByText(LIMIT)).not.toBeInTheDocument();
    await user.click(button("+ 흐름 추가"));
    expect(flows().map((f) => f.name)).toEqual(["목록 보기", "구매", "흐름 3"]);
    expect(st().selectedStepId).toBe(MIX);
    expect(st().flowFocus).toEqual({ kind: "name", index: 2 });
    expect(onActivateStep).toHaveBeenCalledWith(MIX);
  });

  it("50개면 꺼지고 이유가 나온다", () => {
    load([mix(...Array.from({ length: 50 }, (_, i) => flow(`f${i}`, http(i + 1, `s${i}`))))]);
    render(<FlowOutline />);
    expect(button("+ 흐름 추가")).toBeDisabled();
    expect(screen.getByText(LIMIT)).toBeInTheDocument();
  });

  it("흐름 이름을 누르면 흐름 나누기를 고르고 그 이름 칸에 초점을 부탁한다", async () => {
    const user = userEvent.setup();
    load(RACE);
    const onActivateStep = vi.fn();
    render(<FlowOutline onActivateStep={onActivateStep} />);
    await user.click(button("구매"));
    expect(st().selectedStepId).toBe(MIX);
    expect(st().flowFocus).toEqual({ kind: "name", index: 1 });
    expect(onActivateStep).toHaveBeenCalledWith(MIX);
  });
});

describe("추가 줄", () => {
  const WHY =
    "흐름 나누기는 사용자마다 다른 일을 하게 할 때 씁니다. 예: 목록만 보는 사용자와 구매까지 하는 사용자";
  const ONE =
    "흐름 나누기는 시나리오에 하나만 둘 수 있습니다. 흐름을 더하려면 「+ 흐름 추가」를 누르세요.";
  const CONTAINERS = "반복·조건·동시 실행은 HTTP 스텝을 묶는 컨테이너입니다.";

  it("흐름 나누기를 만들면 단추가 꺼지고 이유가 나온다", async () => {
    const user = userEvent.setup();
    load([http(1, "a")]);
    render(<FlowOutline />);
    expect(screen.getByText(WHY)).toBeInTheDocument();
    expect(screen.getByText(CONTAINERS)).toBeInTheDocument();
    await user.click(button("+ 흐름 나누기(mix)"));
    const made = findMix(st().model!.steps)!;
    expect(made.flows.map((f) => f.name)).toEqual(["흐름 1", "흐름 2"]);
    expect(st().selectedStepId).toBe(made.id);
    expect(button("+ 흐름 나누기(mix)")).toBeDisabled();
    expect(screen.getByText(ONE)).toBeInTheDocument();
    expect(screen.queryByText(WHY)).not.toBeInTheDocument();
    expect(screen.getByText(CONTAINERS)).toBeInTheDocument();
  });

  it("더하지 못한 추가 단추는 지금 선택을 지우지 않는다", async () => {
    const user = userEvent.setup();
    load([http(1, "a")]);
    st().select(id(1));
    useScenarioEditor.setState({ yamlError: "깨짐" });
    render(<FlowOutline />);
    for (const name of [
      "+ HTTP 스텝",
      "+ 반복(loop)",
      "+ 조건(if)",
      "+ 동시 실행(parallel)",
      "+ 준비 스텝",
    ]) {
      await user.click(button(name));
      expect(st().selectedStepId, name).toBe(id(1));
    }
  });
});

describe("행 ⚠", () => {
  const TICKET = "ticket 값이 없는 반복이 있습니다";
  const withPartial = (...after: unknown[]) => [
    mix(flow("조회", http(2, "목록")), flow("구매", http(3, "사기", "/b", ["ticket", "code"]))),
    ...after,
  ];

  it("일부 흐름 값을 쓰는 요청·조건·반복에 붙는다", () => {
    load(
      withPartial(
        http(5, "내역", "/{{ticket}}"),
        {
          id: id(6),
          name: "있으면",
          type: "if",
          cond: { left: "{{ticket}}", op: "exists" },
          then: [http(7, "t")],
        },
        {
          id: id(8),
          name: "기다리기",
          type: "loop",
          repeat: 3,
          while: { left: "{{ticket}}", op: "eq", right: "WAIT" },
          do: [{ ...http(9, "w"), think_time: { min_ms: 10, max_ms: 10 } }],
        },
        http(10, "둘 다", "/{{ticket}}/{{code}}"),
      ),
    );
    render(<FlowOutline />);
    for (const name of ["내역", "있으면", "기다리기"])
      expect(within(row(name)).getByLabelText(TICKET), name).toHaveAttribute("title", TICKET);
    expect(
      within(row("둘 다")).getByLabelText("ticket, code 값이 없는 반복이 있습니다"),
    ).toBeInTheDocument();
    expect(within(row("t")).queryByRole("img")).not.toBeInTheDocument();
    expect(within(row("사기")).queryByRole("img")).not.toBeInTheDocument();
  });

  it("이름이 많으면 셋까지 적는다", () => {
    const names = ["a", "b", "c", "d", "e"];
    load([
      mix(flow("조회", http(2, "목록")), flow("구매", http(3, "사기", "/b", names))),
      http(5, "내역", names.map((n) => `/{{${n}}}`).join("")),
    ]);
    render(<FlowOutline />);
    expect(
      within(row("내역")).getByLabelText("a, b, c 외 2개 값이 없는 반복이 있습니다"),
    ).toBeInTheDocument();
  });

  it("이미 있는 경고가 먼저다", () => {
    load(
      withPartial(
        {
          ...http(5, "내역"),
          request: { method: "GET", url: "", headers: { "X-Ticket": "{{ticket}}" } },
        },
        {
          id: id(8),
          name: "기다리기",
          type: "loop",
          repeat: 3,
          while: { left: "{{ticket}}", op: "eq", right: "WAIT" },
          do: [http(9, "w")],
        },
      ),
    );
    render(<FlowOutline />);
    const only = (name: string) => within(row(name)).getAllByRole("img");
    expect(only("내역")).toHaveLength(1);
    expect(only("내역")[0]).toHaveAccessibleName("URL이 비어 있습니다");
    expect(only("기다리기")).toHaveLength(1);
    expect(only("기다리기")[0]).toHaveAccessibleName("기다리기 반복 조건 주의");
  });
});

it("yamlError가 있으면 흐름 단추가 꺼지고 접기는 된다", async () => {
  const user = userEvent.setup();
  load(RACE);
  useScenarioEditor.setState({ yamlError: "깨짐" });
  render(<FlowOutline />);
  for (const name of ["구매", "구매에 다른 스텝 넣기", "+ 흐름 추가", "+ 흐름 나누기(mix)"])
    expect(button(name), name).toBeDisabled();
  expect(within(flowBox("구매")).getByRole("button", { name: "+ HTTP 스텝" })).toBeDisabled();
  await user.click(button("구매 접기"));
  expect(screen.queryByRole("option", { name: "스텝: 구매하기" })).not.toBeInTheDocument();
  await user.click(button("모두 접기"));
  expect(button("모두 펼치기")).toBeEnabled();
});

it("끄는 미리보기는 머리와 흐름 수다", () => {
  load(RACE);
  const step = findMix(st().model!.steps) as Step;
  render(<DragPreview step={step} toSetup={false} />);
  expect(screen.getByText("하는 일")).toBeInTheDocument();
  expect(screen.getByText("흐름 2개")).toBeInTheDocument();
  expect(screen.queryByText("경주 목록")).not.toBeInTheDocument();
});

// jsdom에는 배치가 없어 줄마다 자리를 정해 주고 실제 포인터 센서로 끈다.
describe("끌어 놓기", () => {
  const ROW = 40;
  const BAND_LABEL = 16;
  const EMPTY_ELSE = 50;
  type Layout = Map<string, { top: number; height: number }>;
  let layout: Layout;
  /** 끄는 동안 빈 ELSE마다 놓을 자리가 열려 아래 줄이 밀린 배치. */
  let elseOpen: Layout;
  /** 키보드로 집은 스텝의 id. 포인터로 끌 때는 빈 글자(미리보기를 재지 않는다). */
  let grabbed = "";

  /** 머리·행 = 40px, 카드 머리 두 줄 = 60px, 추가 줄 = 40px. 카드 아래 끝 = 「+ 흐름 추가」. */
  function measure(steps: ReadonlyArray<Step>, emptyElse = 0): Layout {
    const out: Layout = new Map();
    let y = 0;
    const put = (s: Step) => {
      const top = y;
      if (s.type === "mix") {
        y += 60;
        s.flows.forEach((f, i) => {
          const flowTop = y;
          y += 30;
          if (!st().foldedFlows.includes(f.name)) {
            f.steps.forEach(put);
            y += 40;
          }
          out.set(`flow-${i}`, { top: flowTop, height: y - flowTop });
        });
        y += 50;
      } else {
        y += ROW;
        if (s.type === "loop") s.do.forEach(put);
        const bands: Step[][] =
          s.type === "parallel"
            ? s.branches.map((b) => b.steps)
            : s.type === "if"
              ? [s.then, ...s.elif.map((e) => e.then), ...(s.else.length > 0 ? [s.else] : [])]
              : [];
        for (const band of bands) {
          y += BAND_LABEL;
          band.forEach(put);
        }
        if (s.type === "if" && s.else.length === 0) y += emptyElse;
      }
      out.set(s.id, { top, height: y - top });
    };
    steps.forEach(put);
    return out;
  }

  beforeEach(() => {
    grabbed = "";
    HTMLElement.prototype.scrollIntoView ??= () => {}; // 키보드로 집을 때 dnd-kit이 부른다
    vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (
      this: HTMLElement,
    ) {
      const child = this.firstElementChild as HTMLElement | null;
      const key = child?.hasAttribute("data-mix-card")
        ? MIX
        : this.dataset.flow !== undefined
          ? `flow-${this.dataset.flow}`
          : (this.dataset.stepId ?? child?.dataset.stepId ?? "");
      const now = screen.queryAllByText("여기로 드롭").length > 0 ? elseOpen : layout;
      let r = now.get(key) ?? { top: 0, height: 0 };
      // 끄는 미리보기: 자리는 dnd-kit이 준 것, 흐름 나누기는 흐름을 그리지 않아 카드보다 훨씬 낮다.
      const overlay = this.parentElement?.style;
      if (grabbed !== "" && overlay?.position === "fixed")
        r = {
          top: parseFloat(overlay.top),
          height: grabbed === MIX ? 62 : layout.get(grabbed)!.height,
        };
      return new DOMRect(0, r.top, r.height === 0 ? 0 : 300, r.height);
    });
  });
  afterEach(() => vi.restoreAllMocks());

  const fire = async (target: EventTarget, type: string, y: number) => {
    const e = new MouseEvent(type, { bubbles: true, cancelable: true, clientX: 10, clientY: y });
    Object.defineProperty(e, "isPrimary", { value: true });
    await act(async () => {
      target.dispatchEvent(e);
      await new Promise((r) => setTimeout(r, 0));
    });
  };
  const at = (key: string, part = 0.5) => {
    const r = layout.get(key)!;
    return r.top + r.height * part;
  };

  function start(steps: unknown[], opts: { setup?: unknown[]; folded?: string[] } = {}) {
    load(steps, opts.setup);
    if (opts.folded) st().setFoldedFlows(opts.folded);
    const rows = [...(st().model!.setup?.steps ?? []), ...st().model!.steps];
    layout = measure(rows);
    elseOpen = measure(rows, EMPTY_ELSE);
    render(<FlowOutline onActivateStep={() => {}} />);
  }
  async function pick(name: string, y: number) {
    await fire(button(`"${name}" 스텝 순서 이동 (드래그)`), "pointerdown", y);
  }
  // dnd-kit의 over는 한 번 늦게 바뀐다 — 실제 포인터처럼 이어서 움직인다.
  const hover = async (y: number) => {
    await fire(document, "pointermove", y - 1);
    await fire(document, "pointermove", y);
  };
  const release = (y: number) => fire(document, "pointerup", y);
  const top = () => st().model!.steps.map((s) => s.name);
  const inFlows = () => flows().map((f) => f.steps.map((s) => s.name));

  // 앞 · 카드(목록 | 조회·사기) · 뒤1 · 뒤2
  const AROUND = [
    http(1, "앞1"),
    http(2, "앞2"),
    mix(flow("목록 보기", http(3, "목록")), flow("구매", http(4, "조회"), http(5, "사기"))),
    http(6, "뒤1"),
    http(7, "뒤2"),
  ];
  const headY = () => layout.get(MIX)!.top + 10;
  const footY = () => layout.get(MIX)!.top + layout.get(MIX)!.height - 10;

  it.each([
    ["앞1", 1, headY, ["앞2", "앞1", "하는 일", "뒤1", "뒤2"]],
    ["앞1", 1, footY, ["앞2", "하는 일", "앞1", "뒤1", "뒤2"]],
    ["뒤2", 7, headY, ["앞1", "앞2", "뒤2", "하는 일", "뒤1"]],
    ["뒤2", 7, footY, ["앞1", "앞2", "하는 일", "뒤2", "뒤1"]],
  ])("맨 위 스텝을 카드 머리·바닥에 놓는다: %s", async (name, n, y, expected) => {
    start(AROUND);
    await pick(name, at(id(n)));
    await hover(y());
    await release(y());
    expect(top()).toEqual(expected);
    expect(inFlows()).toEqual([["목록"], ["조회", "사기"]]);
  });

  it("흐름 안 스텝을 카드 머리·바닥으로 끄는 동안 놓일 자리에 선이 보인다", async () => {
    start(AROUND);
    await pick("사기", at(id(5)));
    await hover(headY());
    const card = () => row("하는 일").closest("[data-mix-card]")!.parentElement!;
    expect(tokens(card())).toContain("before:bg-accent-500");
    await hover(footY());
    expect(tokens(card())).toContain("after:bg-accent-500");
    expect(tokens(card())).not.toContain("before:bg-accent-500");
    await release(footY());
    expect(top()).toEqual(["앞1", "앞2", "하는 일", "사기", "뒤1", "뒤2"]);
    expect(inFlows()).toEqual([["목록"], ["조회"]]);
  });

  it("맨 위 스텝을 흐름 안 두 스텝 사이에 놓는다 — 그 흐름에 바탕과 선이 켜진다", async () => {
    start(AROUND);
    await pick("앞1", at(id(1)));
    await hover(at(id(5), 0.2));
    expect(tokens(flowBox("구매"))).toEqual(
      expect.arrayContaining(["bg-accent-50", "border-l-accent-500"]),
    );
    expect(tokens(flowBox("목록 보기"))).not.toContain("bg-accent-50");
    expect(tokens(row("사기"))).toContain("before:bg-accent-500");
    await release(at(id(5), 0.2));
    expect(inFlows()).toEqual([["목록"], ["조회", "앞1", "사기"]]);
  });

  it("같은 흐름 안 순서 바꾸기는 흐름을 칠하지 않는다", async () => {
    start(AROUND);
    await pick("조회", at(id(4)));
    await hover(at(id(5), 0.8));
    expect(tokens(flowBox("구매"))).not.toContain("bg-accent-50");
    await release(at(id(5), 0.8));
    expect(inFlows()).toEqual([["목록"], ["사기", "조회"]]);
  });

  it("접힌 흐름 머리에 놓으면 그 흐름 끝에 들어가고 접힘은 남는다", async () => {
    start(AROUND, { folded: ["구매"] });
    await pick("앞1", at(id(1)));
    await hover(at("flow-1"));
    expect(tokens(flowBox("구매"))).toContain("bg-accent-50");
    await release(at("flow-1"));
    expect(inFlows()).toEqual([["목록"], ["조회", "사기", "앞1"]]);
    expect(st().foldedFlows).toEqual(["구매"]);
  });

  const GONE = "이 스텝을 밖으로 빼면 이 흐름은 없어집니다";
  it("하나뿐인 스텝을 끄는 동안 그 흐름의 추가 단추 줄 자리에 알린다", async () => {
    start(AROUND);
    const box = () => within(flowBox("목록 보기"));
    const adds = box().getByRole("button", { name: "+ HTTP 스텝" });
    await pick("목록", at(id(3)));
    await hover(at(id(3)) + 5);
    expect(screen.getAllByText(GONE)).toHaveLength(1);
    expect(box().getByText(GONE)).toBeInTheDocument();
    expect(adds).toBeInTheDocument(); // 자리는 남는다 — 높이가 바뀌지 않게
    expect(adds.closest(".invisible")).not.toBeNull();
    await hover(at(id(6), 0.8));
    await release(at(id(6), 0.8));
    expect(screen.queryByText(GONE)).not.toBeInTheDocument();
    expect(top()).toEqual(["앞1", "앞2", "하는 일", "뒤1", "목록", "뒤2"]);
    expect(flows().map((f) => f.name)).toEqual(["구매"]);
    expect(st().flowNotice).toEqual({ kind: "flowGone", name: "목록 보기" });
  });

  it("스텝이 둘인 흐름에서는 알리지 않는다", async () => {
    start(AROUND);
    await pick("조회", at(id(4)));
    await hover(at(id(4)) + 5);
    expect(screen.queryByText(GONE)).not.toBeInTheDocument();
    await release(at(id(4)) + 5);
  });

  it("흐름 나누기를 통째로 옮긴다", async () => {
    start(AROUND);
    await pick("하는 일", headY());
    await hover(at(id(1)));
    await release(at(id(1)));
    expect(top()).toEqual(["하는 일", "앞1", "앞2", "뒤1", "뒤2"]);
  });

  it("준비 스텝을 카드 바닥에 놓으면 바로 뒤로 간다", async () => {
    start(AROUND, { setup: [http(40, "준비")] });
    await pick("준비", 0);
    await hover(footY());
    await release(footY());
    expect(top()).toEqual(["앞1", "앞2", "하는 일", "준비", "뒤1", "뒤2"]);
  });

  // ── 키보드 ──
  type Arrow = "ArrowUp" | "ArrowDown";
  const press = async (target: Element, code: string) => {
    await act(async () => {
      fireEvent.keyDown(target, { code });
      await new Promise((r) => setTimeout(r, 0));
    });
  };
  async function grab(name: string) {
    const handle = button(`"${name}" 스텝 순서 이동 (드래그)`);
    grabbed = handle.closest<HTMLElement>("[data-step-id]")!.dataset.stepId!;
    handle.focus();
    await press(handle, "Space");
    return handle;
  }
  /** 손잡이에서 Space로 집고, 화살표를 누르고, Space로 놓는다. */
  async function byKeyboard(name: string, ...arrows: Arrow[]) {
    const handle = await grab(name);
    for (const a of arrows) await press(handle, a);
    await press(handle, "Space");
  }
  const TOP = ["앞1", "앞2", "하는 일", "뒤1", "뒤2"];

  const cond = { left: "{{x}}", op: "eq", right: "1" };
  const loop = (n: number, name: string, ...body: unknown[]) => ({
    id: id(n),
    name,
    type: "loop",
    repeat: 2,
    do: body,
  });
  const when = (n: number, name: string, then: unknown[], rest: object = {}) => ({
    id: id(n),
    name,
    type: "if",
    cond,
    then,
    ...rest,
  });
  const parallel = (n: number, name: string, ...lanes: unknown[][]) => ({
    id: id(n),
    name,
    type: "parallel",
    branches: lanes.map((steps, i) => ({ name: `b${i}`, steps })),
  });
  const [A, B, C, D] = ["a", "b", "c", "d"].map((name, i) => http(10 + i, name));

  /** 앞1 · 앞2 · 이 컨테이너 · 뒤1 · 뒤2. 접을 수 있는 것은 흐름뿐이다. */
  const MIDDLES: Array<[string, unknown, string[]?]> = [
    ["흐름 나누기", AROUND[2]],
    ["모두 접은 흐름 나누기", AROUND[2], ["목록 보기", "구매"]],
    ["반복", loop(20, "하는 일", A, B)],
    ["조건", when(20, "하는 일", [A, B], { elif: [{ cond, then: [C] }], else: [D] })],
    ["ELSE가 빈 조건", when(20, "하는 일", [A, B])],
    ["동시 실행", parallel(20, "하는 일", [A, B], [C])],
  ];

  describe.each(MIDDLES)("%s 앞뒤에서 키보드로 옮기기", (_kind, middle, folded) => {
    const begin = () => start([AROUND[0], AROUND[1], middle, AROUND[3], AROUND[4]], { folded });
    const inner = () => st().model!.steps.find((s) => s.name === "하는 일");

    it.each(TOP)("집었다 그대로 놓으면 아무것도 바뀌지 않는다: %s", async (name) => {
      begin();
      const before = st().yamlText;
      await byKeyboard(name);
      expect(st().yamlText).toBe(before);
    });

    it.each<[string, Arrow[], string[]]>([
      ["하는 일", ["ArrowDown"], ["앞1", "앞2", "뒤1", "하는 일", "뒤2"]],
      ["하는 일", ["ArrowDown", "ArrowDown"], ["앞1", "앞2", "뒤1", "뒤2", "하는 일"]],
      ["하는 일", ["ArrowUp"], ["앞1", "하는 일", "앞2", "뒤1", "뒤2"]],
      ["하는 일", ["ArrowUp", "ArrowUp"], ["하는 일", "앞1", "앞2", "뒤1", "뒤2"]],
      ["하는 일", ["ArrowUp", "ArrowDown"], TOP],
      ["앞2", ["ArrowDown"], ["앞1", "하는 일", "앞2", "뒤1", "뒤2"]],
      ["앞2", ["ArrowDown", "ArrowDown"], ["앞1", "하는 일", "뒤1", "앞2", "뒤2"]],
      ["앞2", ["ArrowDown", "ArrowUp"], TOP],
      ["뒤1", ["ArrowUp"], ["앞1", "앞2", "뒤1", "하는 일", "뒤2"]],
      ["뒤1", ["ArrowUp", "ArrowUp"], ["앞1", "뒤1", "앞2", "하는 일", "뒤2"]],
      ["뒤2", ["ArrowDown"], TOP],
      ["앞1", ["ArrowUp"], TOP],
    ])("화살표 한 번에 형제 한 칸씩 옮긴다: %s %j", async (name, arrows, expected) => {
      begin();
      const before = inner();
      await byKeyboard(name, ...arrows);
      expect(top()).toEqual(expected);
      expect(inner()).toEqual(before);
    });
  });

  it("흐름 안 스텝도 집었다 그대로 놓으면 바뀌지 않는다", async () => {
    start(AROUND);
    const before = st().yamlText;
    await byKeyboard("조회");
    expect(st().yamlText).toBe(before);
  });

  it("흐름 안 스텝은 화살표로 자기 흐름 안에서만 움직인다", async () => {
    start(AROUND);
    await byKeyboard("목록", "ArrowDown", "ArrowUp", "ArrowUp");
    expect(inFlows()).toEqual([["목록"], ["조회", "사기"]]);
    await byKeyboard("조회", "ArrowDown", "ArrowDown");
    expect(inFlows()).toEqual([["목록"], ["사기", "조회"]]);
    expect(top()).toEqual(TOP);
  });

  describe("컨테이너 안과 준비 구획의 스텝은 자기 자리 안에서만 한 칸씩 움직인다", () => {
    const ONE = http(1, "앞1");
    /** 스텝이 든 목록의 이름들(준비 구획 포함). */
    const siblings = (name: string) => {
      const found: string[][] = [];
      const visit = (list: ReadonlyArray<Step>) => {
        const names = list.map((s) => s.name);
        if (names.includes(name)) found.push(names);
        for (const s of list) {
          if (s.type === "loop") visit(s.do);
          if (s.type === "if") [s.then, ...s.elif.map((e) => e.then), s.else].forEach(visit);
          if (s.type === "parallel") s.branches.forEach((b) => visit(b.steps));
        }
      };
      visit(st().model!.setup?.steps ?? []);
      visit(st().model!.steps);
      expect(found).toHaveLength(1);
      return found[0];
    };
    const abc = [A, B, C];
    const tall = when(30, "b", [http(31, "안1"), http(32, "안2")]);
    const PLACES: Array<[string, unknown[], unknown[]?]> = [
      ["반복", [ONE, loop(20, "묶음", ...abc), D]],
      ["반복 안에 조건", [ONE, loop(20, "묶음", A, tall, C), D]],
      ["조건의 THEN", [ONE, when(20, "묶음", abc, { else: [D] })]],
      ["조건의 ELIF", [ONE, when(20, "묶음", [D], { elif: [{ cond, then: abc }] })]],
      ["조건의 ELSE", [ONE, when(20, "묶음", [D], { else: abc })]],
      ["조건 안에 반복", [when(20, "묶음", [A, loop(30, "b", http(31, "안1")), C]), D]],
      ["동시 실행의 분기", [ONE, parallel(20, "묶음", [D], abc)]],
      ["준비 구획", [ONE, loop(20, "묶음", D)], abc],
    ];

    it.each(
      PLACES.flatMap(([place, steps, setup]) =>
        (
          [
            ["a", [], "abc"],
            ["b", [], "abc"],
            ["c", [], "abc"],
            ["a", ["ArrowDown"], "bac"],
            ["a", ["ArrowDown", "ArrowDown"], "bca"],
            ["a", ["ArrowDown", "ArrowDown", "ArrowDown"], "bca"],
            ["b", ["ArrowDown"], "acb"],
            ["b", ["ArrowUp"], "bac"],
            ["b", ["ArrowDown", "ArrowUp"], "abc"],
            ["c", ["ArrowUp"], "acb"],
            ["c", ["ArrowUp", "ArrowUp", "ArrowUp"], "cab"],
          ] as Array<[string, Arrow[], string]>
        ).map(([name, arrows, want]) => ({ place, steps, setup, name, arrows, want })),
      ),
    )("$place: $name $arrows", async ({ steps, setup, name, arrows, want }) => {
      start(steps, { setup });
      const [before, tops] = [st().yamlText, top()];
      await byKeyboard(name, ...arrows);
      expect(siblings(name).join("")).toBe(want);
      expect(top()).toEqual(tops);
      if (want === "abc") expect(st().yamlText).toBe(before);
    });
  });

  // 요청을 집으면 위쪽 조건마다 빈 ELSE 자리가 열려 집은 줄까지 아래로 밀린다.
  it.each<[string, Arrow[], string[]]>([
    ["뒤2", [], ["조건1", "조건2", "조건3", "뒤1", "뒤2"]],
    ["뒤2", ["ArrowUp"], ["조건1", "조건2", "조건3", "뒤2", "뒤1"]],
    ["뒤1", ["ArrowUp"], ["조건1", "조건2", "뒤1", "조건3", "뒤2"]],
    ["뒤1", ["ArrowDown"], ["조건1", "조건2", "조건3", "뒤2", "뒤1"]],
  ])("ELSE가 빈 조건이 여럿 위에 있어도 정확하다: %s %j", async (name, arrows, expected) => {
    start([
      when(20, "조건1", [A]),
      when(21, "조건2", [B]),
      when(22, "조건3", [C]),
      http(1, "뒤1"),
      http(2, "뒤2"),
    ]);
    const handle = await grab(name);
    expect(screen.getAllByText("여기로 드롭")).toHaveLength(3);
    for (const a of arrows) await press(handle, a);
    await press(handle, "Space");
    expect(top()).toEqual(expected);
  });

  it("화면 밖 형제로 가는 스크롤은 바로 끝난다", async () => {
    start([http(1, "앞1"), loop(20, "묶음", A, B), http(2, "뒤1")]);
    const list = screen.getByTestId("outline-blank");
    list.style.overflowY = "auto";
    Object.defineProperties(list, { scrollHeight: { value: 1000 }, clientHeight: { value: 100 } });
    const scrollTo = vi.fn();
    list.scrollTo = scrollTo;
    const handle = await grab("앞1");
    await press(handle, "ArrowDown");
    expect(scrollTo.mock.calls).toEqual([[{ top: 120, behavior: "auto" }]]);
    await press(handle, "Escape");
  });
});
