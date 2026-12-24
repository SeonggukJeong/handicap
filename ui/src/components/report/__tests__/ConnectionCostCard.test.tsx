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
