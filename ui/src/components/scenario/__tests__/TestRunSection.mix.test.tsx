import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { TestRunSection } from "../TestRunSection";
import type { DatasetDraftState } from "../TestRunDatasetSection";
import { testRunRequestRange } from "../../run/sizing";
import { parseScenarioDoc } from "../../../scenario/yamlDoc";

vi.mock("../../../api/hooks", () => {
  const idle = () => ({
    mutate: vi.fn(),
    isPending: false,
    error: null,
    data: undefined,
    reset: vi.fn(),
  });
  return {
    useTestRun: idle,
    useTestRunSequential: idle,
    useEnvironment: () => ({ data: undefined }),
    useEnvironments: () => ({ data: [] }),
  };
});

// 데이터셋 칸이 받는 「행마다 도는 요청 수」를 잡고, 그 칸이 올려 보내는 상태를 흉내 낸다.
const leafCounts: number[] = [];
let setDataset: (s: DatasetDraftState | null) => void = () => {};
vi.mock("../TestRunDatasetSection", () => ({
  TestRunDatasetSection: (props: {
    expectedLeafCount: number;
    onChange: (s: DatasetDraftState | null) => void;
  }) => {
    leafCounts.push(props.expectedLeafCount);
    setDataset = props.onChange;
    return null;
  },
}));

const SEQUENTIAL: DatasetDraftState = {
  kind: "ready",
  requestedRows: 3,
  config: { mode: "sequential", bindings: [{ dataset_id: "d" }] },
};
const SINGLE_ROW: DatasetDraftState = {
  kind: "ready",
  requestedRows: 1,
  config: { mode: "single_row", bindings: [{ dataset_id: "d", row_index: 0 }] },
};

type Node = Record<string, unknown>;
let seq = 0;
const id = () => "01HX" + String(++seq).padStart(22, "0");
const http = (name: string, method = "GET"): Node => ({
  id: id(),
  name,
  type: "http",
  request: { method, url: "/x" },
});
const loop = (repeat: number, ...body: Node[]): Node => ({
  id: id(),
  name: "반복",
  type: "loop",
  repeat,
  do: body,
});
const whileLoop = (repeat: number, ...body: Node[]): Node => ({
  ...loop(repeat, ...body),
  while: { left: "{{s}}", op: "eq", right: "wait" },
});
const when = (then: Node[], otherwise: Node[] = []): Node => ({
  id: id(),
  name: "조건",
  type: "if",
  cond: { left: "{{s}}", op: "eq", right: "1" },
  then,
  else: otherwise,
});
const mix = (...flows: Node[][]): Node => ({
  id: id(),
  name: "하는 일",
  type: "mix",
  flows: flows.map((steps, i) => ({ name: `흐름${i + 1}`, steps })),
});
const yaml = (steps: Node[], setup: Node[] = []) =>
  JSON.stringify({
    version: 1,
    name: "m",
    ...(setup.length > 0 ? { setup: { steps: setup } } : {}),
    steps,
  });

/** 준비 1 + 밖 1 × 흐름 3 + 흐름 안 4 = 8. `extra`는 셋째 흐름의 끝에 붙는다. */
const race = (extra: Node[] = [], after = false) => {
  const setup = [http("로그인", "POST")];
  const outside = http("오늘 경주 확인");
  const m = mix(
    [http("경주 목록")],
    [http("배당률 조회")],
    [http("배당률 조회"), http("구매하기", "POST"), ...extra],
  );
  return yaml(after ? [m, outside] : [outside, m], setup);
};

const NOTICE = /흐름 \d+개를 한 번씩 모두 실행합니다\./;
const COUNT = /^(행마다 )?흐름 \d+개( · 요청 \d+개( 이상)?)?$/;
const WARN = "최대 요청 수보다 많아 뒤쪽 흐름은 실행되지 않을 수 있습니다";

const countText = () => screen.getByText(COUNT).textContent;
const setMax = (n: number) =>
  fireEvent.change(screen.getByRole("spinbutton"), { target: { value: String(n) } });

beforeEach(() => {
  leafCounts.length = 0;
});

describe("TestRunSection 흐름 나누기 안내", () => {
  it("흐름 수와 실제로 나가는 쓰기 요청을 단추 앞에 적는다", () => {
    render(<TestRunSection yamlText={race()} />);
    expect(
      screen.getByText("흐름 3개를 한 번씩 모두 실행합니다. 「구매하기」 요청도 실제로 나갑니다."),
    ).toBeInTheDocument();
  });

  it("GET·HEAD·OPTIONS뿐이면 뒤 문장이 없다 (준비 요청은 적지 않는다)", () => {
    render(
      <TestRunSection
        yamlText={yaml(
          [mix([http("a")], [http("b", "HEAD")], [http("c", "OPTIONS")])],
          [http("로그인", "POST")],
        )}
      />,
    );
    expect(screen.getByText(NOTICE).textContent).toBe("흐름 3개를 한 번씩 모두 실행합니다.");
  });

  it("같은 이름은 한 번, 넷 이상이면 셋과 「 외 n개」", () => {
    render(
      <TestRunSection
        yamlText={yaml([
          http("기록", "POST"),
          mix(
            [http("구매", "PUT"), http("구매", "POST")],
            [http("취소", "DELETE"), http("수정", "PATCH")],
          ),
          http("마감", "POST"),
        ])}
      />,
    );
    expect(screen.getByText(NOTICE).textContent).toBe(
      "흐름 2개를 한 번씩 모두 실행합니다. 「기록」·「구매」·「취소」 외 2개 요청도 실제로 나갑니다.",
    );
  });

  // [이름, 시나리오, 데이터셋 없음·한 행, 데이터셋 차례로]
  it.each([
    ["횟수가 정해진 것만", race(), "흐름 3개 · 요청 8개", "행마다 흐름 3개 · 요청 7개"],
    [
      "흐름 안 3번 반복",
      race([loop(3, http("확인"))]),
      "흐름 3개 · 요청 11개",
      "행마다 흐름 3개 · 요청 10개",
    ],
    [
      "흐름 끝 조건 반복, 밖 스텝이 앞",
      race([whileLoop(5, http("대기"))]),
      "흐름 3개 · 요청 9개 이상",
      "행마다 흐름 3개 · 요청 8개 이상",
    ],
    [
      "흐름 끝 조건 반복, 밖 스텝이 뒤",
      race([whileLoop(5, http("대기"))], true),
      "흐름 3개 · 요청 8개 이상",
      "행마다 흐름 3개 · 요청 7개 이상",
    ],
    [
      "최대 1회 조건 반복",
      race([whileLoop(1, http("대기"))]),
      "흐름 3개 · 요청 9개 이상",
      "행마다 흐름 3개 · 요청 8개 이상",
    ],
    [
      "가지마다 수가 다른 if",
      race([when([http("a"), http("b")], [http("c")])]),
      "흐름 3개 · 요청 9개 이상",
      "행마다 흐름 3개 · 요청 8개 이상",
    ],
    [
      "가지마다 수가 같은 if",
      race([when([http("a")], [http("b")])]),
      "흐름 3개 · 요청 9개",
      "행마다 흐름 3개 · 요청 8개",
    ],
    [
      "적게 나갈 때가 0",
      yaml([mix([when([http("a")])], [when([http("b")])])]),
      "흐름 2개",
      "행마다 흐름 2개",
    ],
  ])("개수: %s", (_name, text, plain, sequential) => {
    render(<TestRunSection yamlText={text} />);
    expect(countText()).toBe(plain);
    act(() => setDataset(SINGLE_ROW));
    expect(countText()).toBe(plain);
    act(() => setDataset(SEQUENTIAL));
    expect(countText()).toBe(sequential);
  });

  it.each([
    ["횟수가 정해짐", race(), 8],
    ["「이상」", race([whileLoop(5, http("대기"))]), 9],
  ])("warns_when_flows_exceed_the_cap: %s", (_name, text, count) => {
    render(<TestRunSection yamlText={text} />);
    setMax(count);
    expect(screen.queryByText(WARN)).not.toBeInTheDocument();
    setMax(count - 1);
    expect(screen.getByText(WARN)).toHaveClass("text-amber-700");
    act(() => setDataset(SINGLE_ROW));
    expect(screen.getByText(WARN)).toBeInTheDocument();
    act(() => setDataset(SEQUENTIAL));
    setMax(1);
    expect(screen.queryByText(WARN)).not.toBeInTheDocument();
  });

  it.each(["", "0", "-1", "1.5"])("최대 요청 수가 「%s」이면 노란 글이 없다", (value) => {
    render(<TestRunSection yamlText={race()} />);
    setMax(1);
    expect(screen.getByText(WARN)).toBeInTheDocument();
    fireEvent.change(screen.getByRole("spinbutton"), { target: { value } });
    expect(screen.queryByText(WARN)).not.toBeInTheDocument();
  });

  it("데이터셋 칸을 덜 채운 동안에도 고른 방식대로 센다", () => {
    render(<TestRunSection yamlText={race()} />);
    setMax(1);
    act(() => setDataset({ kind: "incomplete", mode: "sequential", reason: "이유" }));
    expect(countText()).toBe("행마다 흐름 3개 · 요청 7개");
    expect(screen.queryByText(WARN)).not.toBeInTheDocument();
    act(() => setDataset({ kind: "incomplete", mode: "single_row", reason: "이유" }));
    expect(countText()).toBe("흐름 3개 · 요청 8개");
    expect(screen.getByText(WARN)).toBeInTheDocument();
  });

  it("dataset_hint_uses_the_same_count", () => {
    const text = yaml([
      http("앞"),
      mix([http("a")], [http("b")], [http("c"), http("d"), loop(3, http("e"))]),
    ]);
    render(<TestRunSection yamlText={text} />);
    expect(leafCounts.at(-1)).toBe(10);
    act(() => setDataset(SEQUENTIAL));
    expect(countText()).toBe("행마다 흐름 3개 · 요청 10개");
  });

  it("mix가 없으면 안내·개수·노란 글이 없고 데이터셋 칸의 숫자는 그대로다", () => {
    render(<TestRunSection yamlText={yaml([loop(3, http("구매", "POST"))])} />);
    setMax(1);
    expect(screen.queryByText(NOTICE)).not.toBeInTheDocument();
    expect(screen.queryByText(COUNT)).not.toBeInTheDocument();
    expect(screen.queryByText(WARN)).not.toBeInTheDocument();
    expect(leafCounts.at(-1)).toBe(1);
  });
});

describe("testRunRequestRange", () => {
  const range = (steps: Node[]) => {
    const parsed = parseScenarioDoc(yaml(steps));
    if (!("model" in parsed)) throw new Error("parse");
    return testRunRequestRange(parsed.model.steps);
  };

  it("if 가지 안의 조건 반복은 그 가지로 갈 때만 뒤를 버린다", () => {
    const tail = [http("t1"), http("t2"), http("t3")];
    // then: 조건 반복 첫 회차 1개에서 끝남 · else: 2개 + 뒤 3개
    const node = when([whileLoop(5, http("w"))], [http("a"), http("b")]);
    expect(range([node, ...tail])).toEqual({ min: 1, exact: false });
    // then: 4개에서 끝남 · else: 0개 + 뒤 3개
    const long = when([whileLoop(5, http("1"), http("2"), http("3"), http("4"))]);
    expect(range([long, ...tail])).toEqual({ min: 3, exact: false });
  });

  it("횟수 반복 안의 if는 적은 가지를 횟수만큼 곱한다", () => {
    const node = when([http("a"), http("b")], [http("c")]);
    expect(range([loop(10, node), http("t")])).toEqual({ min: 11, exact: false });
  });

  it("조건 반복 뒤의 조건 반복은 세지 않는다", () => {
    const steps = [whileLoop(5, http("a")), whileLoop(5, http("b"), http("c"))];
    expect(range(steps)).toEqual({ min: 1, exact: false });
  });

  it("동시 실행은 분기를 모두 더한다", () => {
    const par = {
      id: id(),
      name: "동시",
      type: "parallel",
      branches: [
        { name: "a", steps: [http("1")] },
        { name: "b", steps: [http("2"), http("3")] },
      ],
    };
    expect(range([par])).toEqual({ min: 3, exact: true });
  });
});
