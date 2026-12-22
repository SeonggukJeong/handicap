import { render, screen } from "@testing-library/react";
import { ko } from "../../../i18n/ko";
import userEvent from "@testing-library/user-event";
import { describe, it, expect } from "vitest";
import { BranchStatsTable } from "../BranchStatsTable";
import type { IfBreakdown } from "../../../api/schemas";

describe("BranchStatsTable", () => {
  const breakdown: IfBreakdown[] = [
    {
      step_id: "if1",
      branches: [
        { branch: "else", count: 100 },
        { branch: "then", count: 930 },
        { branch: "elif_0", count: 210 },
        { branch: "none", count: 0 },
      ],
    },
  ];
  const meta = new Map([["if1", { name: "branch-on-status" }]]);

  it("renders one row per if-node, branch rows hidden until expanded", () => {
    render(<BranchStatsTable breakdown={breakdown} meta={meta} />);
    expect(screen.getByText(/branch-on-status/)).toBeInTheDocument();
    expect(screen.queryByText("then")).not.toBeInTheDocument();
    expect(screen.getByText("조건(if) 노드")).toBeInTheDocument();
    expect(screen.getByText("분기 결정 수")).toBeInTheDocument();
  });

  it("expands to per-branch decision counts incl the none bucket, in display order", async () => {
    const user = userEvent.setup();
    render(<BranchStatsTable breakdown={breakdown} meta={meta} />);
    await user.click(screen.getByRole("button", { name: /branch-on-status/i }));
    expect(screen.getByText("then")).toBeInTheDocument();
    expect(screen.getByText("elif_0")).toBeInTheDocument();
    expect(screen.getByText("else")).toBeInTheDocument();
    expect(screen.getByText("(미매치)")).toBeInTheDocument();
    // display order: then < elif_0 < else < none
    const labels = screen.getAllByTestId("branch-label").map((e) => e.textContent);
    expect(labels).toEqual(["then", "elif_0", "else", "(미매치)"]);
  });

  it("renders nothing when there are no if-nodes", () => {
    const { container } = render(<BranchStatsTable breakdown={[]} meta={new Map()} />);
    expect(container).toBeEmptyDOMElement();
  });

  it("흐름은 번호 순서다(10 이상 포함)", async () => {
    const user = userEvent.setup();
    const names = Array.from({ length: 12 }, (_, i) => `flow_${i}`);
    render(
      <BranchStatsTable
        breakdown={[
          { step_id: "m1", branches: [...names].sort().map((branch) => ({ branch, count: 1 })) },
        ]}
        meta={new Map([["m1", { name: "n", mix: true }]])}
      />,
    );
    await user.click(screen.getByRole("button", { name: ko.report.toggleBranchBreakdown("n") }));
    expect(screen.getAllByTestId("branch-label").map((e) => e.textContent)).toEqual(names);
  });

  it("흐름 나누기 줄은 if라고 적지 않는다", () => {
    render(
      <BranchStatsTable
        breakdown={breakdown}
        meta={new Map([["if1", { name: "n", mix: true }]])}
      />,
    );
    expect(screen.getByText("(흐름 나누기)")).toBeInTheDocument();
    expect(screen.queryByText("(if)")).not.toBeInTheDocument();
  });
});
