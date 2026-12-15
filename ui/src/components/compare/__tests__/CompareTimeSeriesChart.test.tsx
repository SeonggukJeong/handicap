import { describe, it, expect } from "vitest";
import { render, screen } from "@testing-library/react";
import { CompareTimeSeriesChart } from "../CompareTimeSeriesChart";
import type { OverlayRow, OverlayRun } from "../../../compare/overlaySeries";

const runs: OverlayRun[] = [
  { key: "run0", label: "#111111", color: "#2563eb", baseline: true },
  { key: "run1", label: "#222222", color: "#dc2626", baseline: false },
];
const rows: OverlayRow[] = [
  { elapsed: 0, run0: 10, run1: 20 },
  { elapsed: 1, run0: 12, run1: null },
];

describe("CompareTimeSeriesChart", () => {
  it("renders a labeled region with a legend entry per run, baseline tagged", () => {
    render(
      <CompareTimeSeriesChart
        title="초당 요청 수 (RPS)"
        yLabel="req/s"
        rows={rows}
        runs={runs}
        width={400}
        height={200}
      />,
    );
    // Region role from <section aria-label> wrapper.
    expect(screen.getByRole("region", { name: /초당 요청 수/ })).toBeInTheDocument();
    // Legend entries identified BY TEXT (not index — Recharts <li> trap, ui/CLAUDE.md).
    expect(screen.getByText("#111111 (기준)")).toBeInTheDocument();
    expect(screen.getByText("#222222")).toBeInTheDocument();
  });
});

describe("CompareTimeSeriesChart compactY", () => {
  const big: OverlayRow[] = [
    { elapsed: 0, run0: 3500000, run1: 1000000 },
    { elapsed: 1, run0: 3500000, run1: 1000000 },
  ];
  it("keeps raw tick numbers when compactY is off", () => {
    const { container } = render(
      <CompareTimeSeriesChart
        title="t"
        yLabel="req/s"
        rows={big}
        runs={runs}
        width={400}
        height={200}
      />,
    );
    const text = container.querySelector(".recharts-yAxis")?.textContent ?? "";
    expect(text).toMatch(/\d{7}/);
    expect(text).not.toMatch(/M/);
  });
  it("compacts tick numbers when compactY is on", () => {
    const { container } = render(
      <CompareTimeSeriesChart
        title="t"
        yLabel="req/s"
        rows={big}
        runs={runs}
        width={400}
        height={200}
        compactY
      />,
    );
    const text = container.querySelector(".recharts-yAxis")?.textContent ?? "";
    expect(text).toMatch(/M/);
    expect(text).not.toMatch(/3500000/);
  });
  it("축 폭: compactY와 상관없이 76 — 위아래로 쌓인 겹쳐 보기 그래프의 같은 초가 같은 x에", () => {
    const tickW = (compactY: boolean) => {
      const { container, unmount } = render(
        <CompareTimeSeriesChart
          title="t"
          yLabel="req/s"
          rows={big}
          runs={runs}
          width={400}
          height={200}
          compactY={compactY}
        />,
      );
      const v = container
        .querySelector(".recharts-yAxis .recharts-cartesian-axis-tick-value")
        ?.getAttribute("width");
      unmount();
      return v;
    };
    expect(tickW(true)).toBe("76");
    expect(tickW(false)).toBe("76");
  });
});
