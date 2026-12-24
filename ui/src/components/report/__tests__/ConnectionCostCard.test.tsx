import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { ConnectionCostCard } from "../ConnectionCostCard";

const stats = {
  dns: { count: 5, p50_ms: 2, p95_ms: 8, p99_ms: 8, max_ms: 9 },
  connect: { count: 5, p50_ms: 15, p95_ms: 40, p99_ms: 40, max_ms: 41 },
  connections_opened: 5,
  requests_total: 1000,
  reuse_ratio: 0.995,
};

describe("ConnectionCostCard", () => {
  it("renders reuse ratio, connections opened, and dns/connect percentiles", () => {
    render(<ConnectionCostCard stats={stats} />);
    expect(screen.getByText(/99\.5%|99,5%/)).toBeInTheDocument(); // reuse ratio
    expect(screen.getByText("5")).toBeInTheDocument(); // connections opened
    expect(screen.getByText(/DNS/i)).toBeInTheDocument();
    expect(screen.getByRole("region", { name: /연결/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "연결 재사용률" })).toBeInTheDocument();
  });
});

const ADDED =
  "재사용률은 본 스텝 요청 기준이고, 새로 연 연결에는 준비 스텝과 배경에서 맺은 연결도 들어 있습니다.";

function headSentence(n: number) {
  return screen.getByText(new RegExp(`^요청을 ${n}개 연결로 처리했어요`));
}

function openedCell() {
  return screen.getByText("새로 연 연결").parentElement!;
}

async function cardHelp() {
  const user = userEvent.setup();
  await user.click(screen.getByRole("button", { name: "연결 비용" }));
  return screen.getByRole("note").textContent ?? "";
}

describe("ConnectionCostCard — 부하기가 센 새 연결 수", () => {
  it("머리 문장에 센 수를 보인다", () => {
    render(<ConnectionCostCard stats={stats} opened={12} />);
    expect(headSentence(12)).toBeInTheDocument();
  });

  it("숫자 칸에 센 수를 보인다", () => {
    render(<ConnectionCostCard stats={stats} opened={12} />);
    expect(within(openedCell()).getByText("12")).toBeInTheDocument();
  });

  it("재사용률은 opened 없이 그린 것과 같다", () => {
    const { unmount } = render(<ConnectionCostCard stats={stats} />);
    const without = screen.getByText(/%$/).textContent;
    unmount();
    render(<ConnectionCostCard stats={stats} opened={12} />);
    expect(screen.getByText(/%$/).textContent).toBe(without);
    expect(without).toBe("99.5%");
  });

  it("도움말에 세는 범위 문장이 붙는다", async () => {
    render(<ConnectionCostCard stats={stats} opened={12} />);
    expect(await cardHelp()).toContain(ADDED);
  });

  it("0도 센 수다", async () => {
    render(<ConnectionCostCard stats={stats} opened={0} />);
    expect(headSentence(0)).toBeInTheDocument();
    expect(within(openedCell()).getByText("0")).toBeInTheDocument();
    expect(await cardHelp()).toContain(ADDED);
  });

  it.each([
    ["null", null],
    ["생략", undefined],
  ])("opened가 %s이면 연결 표본 수를 보이고 새 문장이 없다", async (_name, opened) => {
    render(<ConnectionCostCard stats={stats} opened={opened} />);
    expect(headSentence(5)).toBeInTheDocument();
    expect(within(openedCell()).getByText("5")).toBeInTheDocument();
    const help = await cardHelp();
    expect(help).toContain("DNS·TCP·TLS는 연결을 새로 맺을 때만 듭니다.");
    expect(help).not.toContain(ADDED);
  });
});

const TAIL =
  "반복마다 새로 연결하도록 고른 run이라 재사용률은 낮게 나오는 것이 정상입니다.";
const PER_ITERATION_HELP =
  "한 반복 안의 요청끼리만 연결을 다시 씁니다. 반복이 바뀌면 새로 맺으므로, 스텝이 하나면 0%에 가깝습니다.";

function reuseBar() {
  return screen.getByText("연결 재사용률").parentElement!.querySelector("[style]")!;
}

async function reuseHelp() {
  const user = userEvent.setup();
  await user.click(screen.getByRole("button", { name: "연결 재사용률" }));
  return screen.getByRole("note").textContent ?? "";
}

describe("ConnectionCostCard — 반복마다 새 연결 run", () => {
  it("머리글·회색 막대·수", () => {
    render(<ConnectionCostCard stats={stats} mode="per_iteration" opened={48120} />);
    expect(screen.getByText(`run 동안 연결 48,120개를 새로 맺었습니다. ${TAIL}`)).toBeInTheDocument();
    expect(reuseBar()).toHaveClass("bg-slate-400");
    expect(reuseBar()).not.toHaveClass("bg-green-500");
    expect(within(openedCell()).getByText("48,120")).toBeInTheDocument();
  });

  it("재사용률 도움말이 바뀐다", async () => {
    render(<ConnectionCostCard stats={stats} mode="per_iteration" opened={48120} />);
    const help = await reuseHelp();
    expect(help).toBe(PER_ITERATION_HELP);
    expect(help).not.toContain("90% 미만");
  });

  it("실패·중단된 run은 받은 보고까지라고 적는다", () => {
    render(<ConnectionCostCard stats={stats} mode="per_iteration" opened={48120} partial />);
    expect(
      screen.getByText(`받은 보고까지 연결 48,120개를 새로 맺었습니다. ${TAIL}`),
    ).toBeInTheDocument();
  });

  it("수를 모르면 수 없는 머리글이고 칸은 연결 표본 수다", () => {
    render(<ConnectionCostCard stats={stats} mode="per_iteration" opened={null} partial />);
    expect(screen.getByText(TAIL)).toBeInTheDocument();
    expect(screen.queryByText(/개를 새로 맺었습니다/)).toBeNull();
    expect(within(openedCell()).getByText("5")).toBeInTheDocument();
  });

  it.each([
    ["reuse", "reuse" as const],
    ["생략", undefined],
  ])("mode가 %s이면 지금 머리글·초록 막대·지금 도움말", async (_name, mode) => {
    render(<ConnectionCostCard stats={stats} mode={mode} opened={12} />);
    expect(headSentence(12)).toBeInTheDocument();
    expect(reuseBar()).toHaveClass("bg-green-500");
    expect(await reuseHelp()).toContain("90% 미만");
  });
});

describe("ConnectionCostCard — 1,000 이상인 수의 쉼표", () => {
  it.each([
    ["센 수", { ...stats }, 1234567],
    ["연결 표본 수", { ...stats, connections_opened: 1234567 }, null],
  ])("%s: 머리글과 「새로 연 연결」 칸", (_name, s, opened) => {
    render(<ConnectionCostCard stats={s} opened={opened} />);
    expect(
      screen.getByText(
        "요청을 1,234,567개 연결로 처리했어요. 재사용률이 높을수록 연결 오버헤드가 줄어 좋습니다.",
      ),
    ).toBeInTheDocument();
    expect(within(openedCell()).getByText("1,234,567")).toBeInTheDocument();
  });
});
