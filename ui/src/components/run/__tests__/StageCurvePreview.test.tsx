import { render } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { StageCurvePreview, toControlPoints } from "../StageCurvePreview";

describe("toControlPoints", () => {
  it("builds cumulative (t, rate) points starting at (0,0)", () => {
    expect(
      toControlPoints([
        { target: 200, duration_seconds: 30 },
        { target: 0, duration_seconds: 30 },
      ]),
    ).toEqual([
      { t: 0, rate: 0 },
      { t: 30, rate: 200 },
      { t: 60, rate: 0 },
    ]);
  });
  it("returns just the origin for empty stages", () => {
    expect(toControlPoints([])).toEqual([{ t: 0, rate: 0 }]);
  });
  it("handles a single stage (origin → one control point)", () => {
    expect(toControlPoints([{ target: 100, duration_seconds: 10 }])).toEqual([
      { t: 0, rate: 0 },
      { t: 10, rate: 100 },
    ]);
  });
});

describe("StageCurvePreview", () => {
  it("renders an SVG line chart with explicit size", () => {
    const { container } = render(
      <StageCurvePreview
        stages={[
          { target: 200, duration_seconds: 30 },
          { target: 0, duration_seconds: 30 },
        ]}
        width={300}
        height={120}
      />,
    );
    expect(container.querySelector("svg")).toBeInTheDocument();
  });
});

describe("StageCurvePreview unit", () => {
  const stages = [{ target: 200, duration_seconds: 30 }];
  it("defaults to rps", () => {
    const { container } = render(<StageCurvePreview stages={stages} width={300} height={120} />);
    expect(container.querySelector(".recharts-yAxis")?.textContent).toContain("rps");
  });
  it("shows VU when unit is ' VU'", () => {
    const { container } = render(
      <StageCurvePreview stages={stages} width={300} height={120} unit=" VU" />,
    );
    const text = container.querySelector(".recharts-yAxis")?.textContent ?? "";
    expect(text).toContain("VU");
    expect(text).not.toContain("rps");
  });
});

describe("StageCurvePreview compact ticks", () => {
  it("compacts large targets and keeps the unit after the compact number", () => {
    const { container } = render(
      <StageCurvePreview
        stages={[{ target: 3_500_000, duration_seconds: 30 }]}
        width={300}
        height={120}
      />,
    );
    const text = container.querySelector(".recharts-yAxis")?.textContent ?? "";
    expect(text).toMatch(/\dM rps/);
    expect(text).not.toMatch(/\d{7}/);
  });

  it("y축 폭 84 — 단위 붙은 눈금(`2.85M rps`)이 들어갈 폭", () => {
    const { container } = render(
      <StageCurvePreview
        stages={[{ target: 2_850_000, duration_seconds: 30 }]}
        width={300}
        height={120}
      />,
    );
    const ticks = container.querySelectorAll(".recharts-yAxis .recharts-cartesian-axis-tick-value");
    expect(ticks.length).toBeGreaterThan(0);
    for (const t of ticks) {
      expect(t.getAttribute("width")).toBe("84");
    }
  });
});
