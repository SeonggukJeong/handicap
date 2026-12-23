import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import type { Scenario, Step } from "../../../../scenario/model";
import { draftFromMix } from "../mixDraft";
import { MixFlows } from "../MixFlows";
import { repeatAt } from "../mixPlan";
import { mixTable } from "../mixTable";
import { useMixCursor, type MixCursor } from "../useMixCursor";
import { answer, mixOf, planOf, SURGE } from "./mixEditorFixtures";
import { httpStep, mixStep, RACE_SCENARIO, scenarioOf, SURGE_STARTS_PLAN } from "./mixFlowFixtures";

function show(scenario: Scenario, preview = answer(SURGE_STARTS_PLAN), mix = mixOf(SURGE)) {
  let cursor!: MixCursor;
  const draft = draftFromMix(mix);
  const table = mixTable(scenario);
  function Flows() {
    cursor = useMixCursor();
    return (
      <MixFlows scenario={scenario} draft={draft} table={table} preview={preview} cursor={cursor} />
    );
  }
  render(<Flows />);
  return {
    user: userEvent.setup(),
    at: (t: number) => act(() => cursor.set(repeatAt(draft, t))),
  };
}
const toggle = (n: number) => screen.getByRole("button", { name: `시나리오의 흐름 ${n}개` });
const cards = () =>
  screen
    .getAllByRole("listitem")
    .filter((el) => el.dataset.flow !== undefined)
    .map((el) => [...el.querySelectorAll("[data-part]")].map((e) => e.textContent));

describe("MixFlows", () => {
  it("stays closed until asked", async () => {
    const { user } = show(RACE_SCENARIO);
    expect(toggle(4)).toHaveAttribute("aria-expanded", "false");
    expect(screen.queryByText("목록 보기")).toBeNull();
    await user.click(toggle(4));
    expect(toggle(4)).toHaveAttribute("aria-expanded", "true");
    expect(screen.getByText("목록 보기")).toBeInTheDocument();
  });

  it("shows each flow's requests and how often it starts at the slider's time", async () => {
    const { user, at } = show(RACE_SCENARIO);
    await user.click(toggle(4));
    at(600);
    expect(cards()).toEqual([
      ["목록 보기", "이때 초당 40번 시작", "경주 목록"],
      ["배당률 보기", "이때 초당 150번 시작", "배당률 조회"],
      ["구매", "이때 초당 300번 시작", "구매 전 배당률", "구매하기"],
      ["구매 내역 보기", "이때 초당 80번 시작", "구매 내역 조회"],
    ]);
    // 둘째 반복의 5분
    at(960);
    expect(cards().map((c) => c[1])).toEqual([
      "이때 초당 40번 시작",
      "이때 초당 90번 시작",
      "이때 초당 20번 시작",
      "이때 초당 10번 시작",
    ]);
  });

  it("starts are unknown without an answer", async () => {
    const { user } = show(RACE_SCENARIO, answer(null));
    await user.click(toggle(4));
    expect(cards()[0]).toEqual(["목록 보기", "이때 초당 –번 시작", "경주 목록"]);
  });

  it("counts repeats, adds the steps around the flows and says which requests vary", async () => {
    const loop = (over: object, body: Step[]) =>
      ({ type: "loop", id: "L", name: "L", do: body, ...over }) as unknown as Step;
    const scenario = scenarioOf([
      httpStep("P", "대문", "/"),
      mixStep([
        ["가", [loop({ repeat: 3 }, [httpStep("A", "목록", "/a")])]],
        [
          "나",
          [loop({ while: { left: "a", op: "eq", right: "b" } }, [httpStep("B", "순번", "/b")])],
        ],
      ]),
      httpStep("Q", "나가기", "/q"),
    ]);
    const plan = planOf(
      [{ name: "", at_seconds: 0, targets: [], actual: [], starts: [5, 0.5] }],
      [],
    );
    const { user } = show(
      scenario,
      answer(plan),
      mixOf([[1, 1, 1, 1]], { length_seconds: 60, repeat: 1 }),
    );
    await user.click(toggle(2));
    expect(cards()).toEqual([
      ["가", "이때 초당 5번 시작", "대문", "목록 × 3", "나가기"],
      ["나", "이때 초당 0.5번 시작", "대문", "순번 (횟수가 그때마다 다름)", "나가기"],
    ]);
  });

  it("leaves out direction characters so the count after a name reads as written", async () => {
    const loop = (over: object, body: Step[]) =>
      ({ type: "loop", id: "L", name: "L", do: body, ...over }) as unknown as Step;
    const scenario = scenarioOf([
      mixStep([
        ["가\u202E", [loop({ repeat: 12 }, [httpStep("A", "목록\u202E", "/a")])]],
        [
          "나",
          [
            loop({ while: { left: "a", op: "eq", right: "b" } }, [
              httpStep("B", "순번\u202E", "/b"),
            ]),
          ],
        ],
      ]),
    ]);
    const { user } = show(
      scenario,
      answer(null),
      mixOf([[1, 1, 1, 1]], { length_seconds: 60, repeat: 1 }),
    );
    await user.click(toggle(2));
    expect(cards()).toEqual([
      ["가", "이때 초당 –번 시작", "목록 × 12"],
      ["나", "이때 초당 –번 시작", "순번 (횟수가 그때마다 다름)"],
    ]);
  });

  it("calls a scenario without flows by its whole", async () => {
    const { user } = show(
      scenarioOf([httpStep("A", "목록", "/a")]),
      answer(null),
      mixOf([[1, 1, 1, 1]], { length_seconds: 60, repeat: 1 }),
    );
    await user.click(toggle(1));
    const [card] = screen.getAllByRole("listitem");
    expect(within(card).getByText("시나리오 전체")).toBeInTheDocument();
  });
});
