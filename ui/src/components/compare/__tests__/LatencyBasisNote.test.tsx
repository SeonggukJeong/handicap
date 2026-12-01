import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { LatencyBasisNote } from "../LatencyBasisNote";

const text =
  "응답 시간 기준이 다릅니다 — 기준 run은 「헤더까지」, 비교 run은 「본문 다 받을 때까지」입니다. 응답 시간 차이에는 본문을 받는 시간이 들어 있습니다.";
const notice = {
  text,
  runs: [
    { id: "a", basis: "header" as const, baseline: true },
    { id: "b", basis: "body" as const, baseline: false },
  ],
};

describe("LatencyBasisNote", () => {
  it("amber 안내 글과 run마다 이름·기준 배지 줄", () => {
    render(<LatencyBasisNote notice={notice} labels={{ a: "#AAAAAA" }} />);
    const status = screen.getAllByRole("status");
    expect(status).toHaveLength(1);
    expect(status[0]).toHaveTextContent(text);
    expect(status[0].className).toContain("border-amber-300");

    const baseRow = screen.getByText("#AAAAAA").parentElement as HTMLElement;
    expect(baseRow.textContent).toContain("기준 run");
    const headerBadge = within(baseRow).getByText("헤더까지");
    expect(headerBadge.className).toContain("bg-slate-100");

    const otherRow = screen.getByText("b").parentElement as HTMLElement;
    expect(otherRow.textContent).toContain("비교 run");
    const bodyBadge = within(otherRow).getByText("본문 다 받을 때까지");
    expect(bodyBadge.className).toContain("bg-accent-50");
  });

  it("두 run이면 접는 버튼 없이 줄이 바로 보인다", () => {
    render(<LatencyBasisNote notice={notice} labels={{}} />);
    expect(screen.queryByRole("button")).toBeNull();
    expect(screen.getByText("a")).toBeInTheDocument();
  });

  it("셋 이상이면 run별 기준 목록은 기본 접힘이고 펼치면 순서대로 보인다", async () => {
    const user = userEvent.setup();
    const many = {
      text: "안내",
      runs: [
        { id: "b", basis: "body" as const, baseline: false },
        { id: "c", basis: "body" as const, baseline: true },
        { id: "d", basis: "header" as const, baseline: false },
      ],
    };
    render(<LatencyBasisNote notice={many} labels={{ b: "run-bb", c: "run-cc", d: "run-dd" }} />);
    const toggle = screen.getByRole("button", {
      name: "run별 응답 시간 기준 — 헤더까지 1개 · 본문 다 받을 때까지 2개",
    });
    expect(toggle).toHaveAttribute("aria-expanded", "false");
    expect(toggle).not.toHaveAttribute("aria-controls");
    expect(screen.queryByText("run-bb")).not.toBeInTheDocument();
    expect(screen.queryByText("run-cc")).not.toBeInTheDocument();
    expect(screen.queryByText("run-dd")).not.toBeInTheDocument();

    await user.click(toggle);
    expect(toggle).toHaveAttribute("aria-expanded", "true");
    const list = document.getElementById(
      toggle.getAttribute("aria-controls") as string,
    ) as HTMLElement;
    const names = within(list)
      .getAllByText(/^run-/)
      .map((e) => e.textContent);
    expect(names).toEqual(["run-bb", "run-cc", "run-dd"]);
    const cRow = screen.getByText("run-cc").parentElement as HTMLElement;
    expect(cRow.textContent).toContain("기준 run");
    expect(within(cRow).getByText("본문 다 받을 때까지")).toBeInTheDocument();
    const dRow = screen.getByText("run-dd").parentElement as HTMLElement;
    expect(within(dRow).getByText("헤더까지")).toBeInTheDocument();
  });
});
