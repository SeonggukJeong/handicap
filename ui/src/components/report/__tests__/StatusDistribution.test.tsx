import { render, screen } from "@testing-library/react";
import { describe, it, expect } from "vitest";
import { StatusDistribution } from "../StatusDistribution";

describe("StatusDistribution", () => {
  it("renders an SVG bar chart when distribution is non-empty", () => {
    render(
      <StatusDistribution width={400} height={200} distribution={{ "200": 950, "500": 50 }} />,
    );
    const region = screen.getByRole("region", { name: /상태 코드 분포/ });
    expect(region.querySelector("svg")).not.toBeNull();
    expect(region).toHaveTextContent("상태 코드");
  });

  it("shows empty-state text when no status data", () => {
    render(<StatusDistribution distribution={{}} />);
    expect(screen.getByText(/상태 코드 데이터가 없습니다/)).toBeInTheDocument();
  });

  it("compacts large y-axis ticks (K/M)", () => {
    const { container } = render(
      <StatusDistribution width={400} height={200} distribution={{ "200": 3500000 }} />,
    );
    const text = container.querySelector(".recharts-yAxis")?.textContent ?? "";
    expect(text).toContain("1.8M");
    expect(text).not.toMatch(/\d{7}/);
  });
});
