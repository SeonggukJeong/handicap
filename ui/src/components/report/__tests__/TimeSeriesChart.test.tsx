import { render, screen } from "@testing-library/react";
import { describe, it, expect } from "vitest";
import { TimeSeriesChart } from "../TimeSeriesChart";

describe("TimeSeriesChart", () => {
  it("renders an SVG with the title heading", () => {
    render(
      <TimeSeriesChart
        title="RPS"
        yLabel="req/s"
        data={[
          { ts_second: 100, value: 0 },
          { ts_second: 101, value: 50 },
          { ts_second: 102, value: 75 },
        ]}
        width={400}
        height={200}
      />,
    );
    const region = screen.getByRole("region", { name: /시계열 — RPS/ });
    expect(region.querySelector("svg")).not.toBeNull();
  });

  it("survives empty data without throwing", () => {
    render(<TimeSeriesChart title="Errors" yLabel="errors" data={[]} width={400} height={200} />);
    expect(screen.getByRole("region", { name: /시계열 — Errors/ })).toBeInTheDocument();
  });

  it("서브 캐넌 클래스 lockstep", () => {
    render(
      <TimeSeriesChart
        title="RPS"
        yLabel="req/s"
        data={[
          { ts_second: 100, value: 0 },
          { ts_second: 101, value: 50 },
          { ts_second: 102, value: 75 },
        ]}
        width={400}
        height={200}
      />,
    );
    expect(screen.getByRole("heading", { level: 4 }).className).toBe(
      "text-sm font-semibold text-slate-700 mb-2",
    );
  });

  it("compacts large y-axis ticks", () => {
    const { container } = render(
      <TimeSeriesChart
        title="RPS"
        yLabel="req/s"
        data={[
          { ts_second: 100, value: 0 },
          { ts_second: 101, value: 3_500_000 },
        ]}
        width={400}
        height={200}
      />,
    );
    const text = container.querySelector(".recharts-yAxis")?.textContent ?? "";
    expect(text).toMatch(/\dM/);
    expect(text).not.toMatch(/\d{7}/);
  });
});
