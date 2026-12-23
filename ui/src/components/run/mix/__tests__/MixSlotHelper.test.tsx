import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Scenario } from "../../../../scenario/model";
import { draftFromMix } from "../mixDraft";
import { MixSlotHelper, useMixSlots, type MixSlots } from "../MixSlotHelper";
import { mixTable } from "../mixTable";
import { mixOf, planOf, SURGE, type Plan } from "./mixEditorFixtures";
import { httpStep, mixStep, RACE_SCENARIO, scenarioOf, SURGE_STARTS_PLAN } from "./mixFlowFixtures";

vi.mock("../../../../api/hooks", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../../../api/hooks")>()),
  useScenarioRuns: vi.fn(),
  useRunReport: vi.fn(),
}));
import { useRunReport, useScenarioRuns } from "../../../../api/hooks";

type StepFixture = { step_id: string; p50_ms: number; count?: number; not_sent?: number };

function past(steps: StepFixture[] | null, insights: object[] = []) {
  const run = { id: "r1", status: "completed", created_at: 1, profile: { request_mix: {} } };
  vi.mocked(useScenarioRuns).mockReturnValue({
    data: { runs: steps === null ? [] : [run] },
  } as unknown as ReturnType<typeof useScenarioRuns>);
  vi.mocked(useRunReport).mockReturnValue({
    data: steps === null ? undefined : { insights, steps: steps.map((s) => ({ count: 10, ...s })) },
  } as unknown as ReturnType<typeof useRunReport>);
}
beforeEach(() => past(null));

type Query = { data?: unknown; isError?: boolean; fetchStatus?: string };
const RUNS = {
  data: {
    runs: [{ id: "r1", status: "completed", created_at: 1, profile: { request_mix: {} } }],
  },
};
function reading(runs: Query, report: Query = {}) {
  vi.mocked(useScenarioRuns).mockReturnValue(runs as ReturnType<typeof useScenarioRuns>);
  vi.mocked(useRunReport).mockReturnValue(report as ReturnType<typeof useRunReport>);
}

function show({
  scenario = RACE_SCENARIO,
  plan = SURGE_STARTS_PLAN as Plan | null,
  workers = 1,
  applyThink = true,
  fresh = true,
  mix = mixOf(SURGE),
}: {
  scenario?: Scenario;
  plan?: Plan | null;
  workers?: number;
  applyThink?: boolean;
  fresh?: boolean;
  mix?: ReturnType<typeof mixOf>;
} = {}) {
  let slots!: MixSlots;
  const onApply = vi.fn();
  const draft = draftFromMix(mix);
  const table = mixTable(scenario);
  function Helper() {
    slots = useMixSlots({ scenarioId: "s1", scenario, plan, workers, applyThink });
    return (
      <MixSlotHelper slots={slots} draft={draft} table={table} fresh={fresh} onApply={onApply} />
    );
  }
  render(<Helper />);
  return { user: userEvent.setup(), onApply, slots: () => slots };
}
const apply = () => screen.queryByRole("button", { name: "적용" });
const times = () => screen.getByRole("button", { name: "계산에 쓴 응답 시간" });
const one = (starts: number[]): Plan =>
  planOf([{ name: "", at_seconds: 0, targets: [], actual: [], starts }], []);
const single = mixOf([[1, 1, 1, 1]], { length_seconds: 60, repeat: 1 });

describe("useMixSlots", () => {
  it("counts every step as 1,000ms when no run can be used", () => {
    const { slots } = show();
    // 마감: 40 + 150 + 300 × 2 + 80 = 870, 부하기 1대
    expect(slots().need).toEqual({ slots: 871, point: 3 });
    expect(slots().source).toBe("default");
    expect(slots().perStep.get("01C")).toBe(1000);
  });

  it("adds the steps around the flows but not the setup steps", () => {
    const scenario = scenarioOf(
      [
        httpStep("P", "대문", "/"),
        mixStep([
          ["가", [httpStep("A", "가1", "/a")]],
          ["나", [httpStep("B", "나1", "/b"), httpStep("C", "나2", "/c")]],
        ]),
        httpStep("Q", "나가기", "/q"),
      ],
      { setup: { steps: [httpStep("S", "로그인", "/login")] } },
    );
    // 가 = 3초 × 2, 나 = 4초 × 5, 부하기 3대
    const { slots } = show({ scenario, plan: one([2, 5]), workers: 3, mix: single });
    expect(slots().need).toEqual({ slots: 29, point: 0 });
    expect(slots().perStep.has("S")).toBe(false);
  });

  it("uses the latest run's times, 1ms for a recorded 0ms and 1,000ms for what it did not record", () => {
    past([
      { step_id: "01A", p50_ms: 500 },
      { step_id: "01B", p50_ms: 0 },
      { step_id: "01E", p50_ms: 0, count: 5, not_sent: 5 },
      { step_id: "01C", p50_ms: 0, count: 0 },
    ]);
    const { slots } = show();
    expect(slots().source).toBe("run");
    expect(Object.fromEntries(slots().perStep)).toEqual({
      "01A": 500,
      "01B": 1,
      "01E": 1000,
      "01C": 1000,
      "01D": 1000,
    });
  });

  it("does not use a run in which the target stalled", () => {
    past([{ step_id: "01A", p50_ms: 5 }], [{ kind: "load_gen_saturated", cause: "stall" }]);
    const { slots } = show();
    expect(slots().source).toBe("default");
    expect(slots().perStep.get("01A")).toBe(1000);
  });

  it("counts the longest think time, and none when it is turned off", () => {
    const scenario = scenarioOf([httpStep("A", "가", "/a")], {
      default_think_time: { min_ms: 1000, max_ms: 3000 },
    });
    expect(show({ scenario, plan: one([10]), mix: single }).slots().need?.slots).toBe(41);
    expect(
      show({ scenario, plan: one([10]), mix: single, applyThink: false }).slots().need?.slots,
    ).toBe(11);
  });

  it("has nothing to recommend without an answer", () => {
    expect(show({ plan: null }).slots().need).toBeNull();
  });
});

describe("MixSlotHelper", () => {
  it("applies the recommendation only when asked", async () => {
    const { user, onApply } = show();
    expect(screen.getByText("동시 요청 수(슬롯) 도우미")).toBeInTheDocument();
    expect(screen.getByText("871")).toBeInTheDocument();
    expect(screen.getByText("「마감」 시점 기준")).toBeInTheDocument();
    expect(onApply).not.toHaveBeenCalled();
    await user.click(apply()!);
    expect(onApply).toHaveBeenCalledWith(871);
  });

  it("names no point when there is one", () => {
    show({ plan: one([10, 0, 0, 0]), mix: single });
    expect(screen.getByText("11")).toBeInTheDocument();
    expect(screen.queryByText(/시점 기준/)).toBeNull();
  });

  it("waits for the answer to the present values", () => {
    show({ fresh: false });
    expect(apply()).toBeDisabled();
  });

  it("follows a corrected response time at once", async () => {
    const { user, slots } = show();
    expect(
      screen.getByText("· 쓸 수 있는 최근 run이 없어 모두 1,000ms로 계산"),
    ).toBeInTheDocument();
    await user.click(times());
    const bets = screen.getByRole("textbox", { name: "구매하기 응답 시간(ms)" });
    expect(bets).toHaveValue("1000");
    await user.clear(bets);
    // 빈칸은 0이 아니다 — 권장을 멈추고 이유를 보인다.
    expect(bets).toHaveAttribute("aria-invalid", "true");
    expect(slots().need).toBeNull();
    expect(apply()).toBeNull();
    expect(
      screen.getByText("응답 시간을 1에서 1,000,000 사이의 수로 적으세요."),
    ).toBeInTheDocument();
    await user.type(bets, "3000");
    // 40 + 150 + 300 × (1 + 3) + 80
    expect(slots().need?.slots).toBe(1471);
    expect(screen.getByText("1,471")).toBeInTheDocument();
    expect(
      screen.getByText("· 쓸 수 있는 최근 run이 없어 고친 요청 말고는 1,000ms로 계산"),
    ).toBeInTheDocument();
  });

  it("says when the times come from a run", () => {
    past([{ step_id: "01A", p50_ms: 500 }]);
    show();
    expect(
      screen.getByText("· 최근 run의 응답 시간으로 계산, 기록이 없는 요청은 1,000ms"),
    ).toBeInTheDocument();
  });

  it("leaves out direction characters so the time next to a name reads as written", async () => {
    const { user } = show({
      scenario: scenarioOf([httpStep("A", "목록\u202E 12", "/a")]),
      plan: one([1]),
      mix: single,
    });
    await user.click(times());
    const time = screen.getByRole("textbox", { name: "목록 12 응답 시간(ms)" });
    expect(time.closest("label")).toHaveTextContent(/^목록 12ms$/);
  });

  it("says so when some of a run's times were corrected", async () => {
    past([{ step_id: "01A", p50_ms: 500 }]);
    const { user } = show();
    await user.click(times());
    await user.type(screen.getByRole("textbox", { name: "경주 목록 응답 시간(ms)" }), "0");
    expect(
      screen.getByText(
        "· 고친 요청 말고는 최근 run의 응답 시간으로 계산, 기록이 없는 요청은 1,000ms",
      ),
    ).toBeInTheDocument();
  });

  it.each([
    ["the runs", { fetchStatus: "fetching" }, {}],
    ["the report", RUNS, { fetchStatus: "fetching" }],
  ])("cannot be applied while %s are being read", (_, runs: Query, report: Query) => {
    reading(runs, report);
    const { slots } = show();
    expect(slots().source).toBe("loading");
    expect(screen.getByText("· 최근 run의 응답 시간을 불러오는 중…")).toBeInTheDocument();
    expect(screen.queryByText(/run이 없어/)).toBeNull();
    expect(apply()).toBeDisabled();
  });

  it("does not call the number too large before the times are read", () => {
    reading({ fetchStatus: "fetching" });
    show({ plan: one([14_199, 0, 0, 0]), mix: single });
    expect(screen.queryByText(/넘어 적용할 수 없습니다/)).toBeNull();
  });

  it.each([
    ["the runs", { isError: true }, {}],
    ["the report", RUNS, { isError: true }],
    ["the runs without a network", { fetchStatus: "paused" }, {}],
  ])("counts 1,000ms and says why when %s cannot be read", async (_, runs: Query, report) => {
    reading(runs, report as Query);
    const { user, slots } = show();
    expect(slots().source).toBe("failed");
    expect(screen.getByText("· 최근 run을 읽지 못해 모두 1,000ms로 계산")).toBeInTheDocument();
    expect(apply()).toBeEnabled();
    await user.click(times());
    await user.type(screen.getByRole("textbox", { name: "경주 목록 응답 시간(ms)" }), "0");
    expect(
      screen.getByText("· 최근 run을 읽지 못해 고친 요청 말고는 1,000ms로 계산"),
    ).toBeInTheDocument();
  });

  it("keeps using the times it has when reading them again fails", () => {
    past([{ step_id: "01A", p50_ms: 500 }]);
    const { data } = vi.mocked(useRunReport)(undefined, true);
    reading({ ...RUNS, isError: true }, { data, isError: true });
    expect(show().slots().source).toBe("run");
  });

  it("offers nothing to apply above the limit of a run", () => {
    show({ plan: one([14_199, 0, 0, 0]), mix: single });
    expect(
      screen.getByText(
        "계산한 권장 최소값은 14,200개입니다. 한 run의 상한 10,000을 넘어 적용할 수 없습니다.",
      ),
    ).toBeInTheDocument();
    expect(apply()).toBeNull();
  });

  it("allows exactly the limit", () => {
    show({ plan: one([9_999, 0, 0, 0]), mix: single });
    expect(apply()).toBeEnabled();
  });

  it("says there is no recommendation without an answer", () => {
    show({ plan: null });
    expect(screen.getByText("계산을 받지 못해 권장값이 없습니다")).toBeInTheDocument();
    expect(apply()).toBeNull();
  });
});
