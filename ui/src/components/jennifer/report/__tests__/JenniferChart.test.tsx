import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi, type MockInstance } from "vitest";
import { ko } from "../../../../i18n/ko";
import * as curve from "../../../../jennifer/report/curve";
import { JenniferChart, type ChartProps } from "../JenniferChart";
import { C } from "../tokens";

vi.mock("../../../../jennifer/report/curve", async (importOriginal) => {
  const real = await importOriginal<typeof import("../../../../jennifer/report/curve")>();
  return { ...real, linePath: vi.fn(real.linePath), bandPath: vi.fn(real.bandPath) };
});

if (typeof window.PointerEvent === "undefined") {
  class PointerEventPolyfill extends MouseEvent {}
  (window as unknown as { PointerEvent: unknown }).PointerEvent = PointerEventPolyfill;
  (globalThis as unknown as { PointerEvent: unknown }).PointerEvent = PointerEventPolyfill;
}

let rectSpy: MockInstance<() => DOMRect>;

function mockRect(width: number) {
  rectSpy.mockReturnValue({
    left: 0,
    top: 0,
    right: width,
    bottom: 168,
    width,
    height: 168,
    x: 0,
    y: 0,
    toJSON: () => ({}),
  } as DOMRect);
}

beforeEach(() => {
  rectSpy = vi.spyOn(SVGElement.prototype, "getBoundingClientRect");
  mockRect(360);
});

afterEach(() => {
  rectSpy.mockRestore();
});

const FAILED = ko.jennifer.report.failedSlot;

function props(over: Partial<ChartProps> = {}): ChartProps {
  return {
    title: "TPS",
    unit: "도메인 합계",
    tMs: [0, 5000, 10000],
    endMs: 10000,
    line: { label: "합계", color: C.accent, width: 2, values: [1, 2, 3] },
    stairBoundsMs: [],
    hoverMs: null,
    onHover: () => {},
    showValues: "none",
    failedText: FAILED,
    ...over,
  };
}

function svgOf(container: HTMLElement): SVGSVGElement {
  const svg = container.querySelector("svg");
  if (!svg) throw new Error("no svg");
  return svg;
}

function linePathEl(container: HTMLElement): SVGPathElement {
  const p = container.querySelector<SVGPathElement>('path[fill="none"]');
  if (!p) throw new Error("no line path");
  return p;
}

describe("JenniferChart", () => {
  it("renders line and band paths", () => {
    const { container } = render(
      <JenniferChart
        {...props({ band: { label: "최소~최대", lo: [0.5, 1, 2], hi: [2, 3, 4] } })}
      />,
    );
    const paths = container.querySelectorAll("path");
    expect(paths).toHaveLength(2);
    for (const p of paths) expect(p.getAttribute("d")).not.toContain("NaN");
    const band = container.querySelector(`path[fill="${C.band}"]`);
    expect(band).not.toBeNull();
    expect(band?.getAttribute("fill-opacity")).toBe("0.55");
    expect(linePathEl(container).getAttribute("stroke")).toBe(C.accent);
  });

  it("line breaks at null", () => {
    const { container } = render(
      <JenniferChart
        {...props({ line: { label: "합계", color: C.accent, width: 2, values: [1, null, 3] } })}
      />,
    );
    const d = linePathEl(container).getAttribute("d") ?? "";
    expect(d.match(/M/g)).toHaveLength(2);
  });

  it("single point renders", () => {
    const { container } = render(
      <JenniferChart
        {...props({ tMs: [0], line: { label: "합계", color: C.accent, width: 2, values: [5] } })}
      />,
    );
    const d = linePathEl(container).getAttribute("d") ?? "";
    expect(d).toMatch(/h0\.01$/);
    expect(d).not.toContain("NaN");
  });

  it("clips plot area", () => {
    const { container } = render(
      <JenniferChart
        {...props({ band: { label: "최소~최대", lo: [0.5, 1, 2], hi: [2, 3, 4] } })}
      />,
    );
    const svg = svgOf(container);
    const line = linePathEl(container);
    const g = line.closest("g[clip-path]");
    expect(g).not.toBeNull();
    const band = container.querySelector(`path[fill="${C.band}"]`);
    expect(band?.closest("g[clip-path]")).toBe(g);
    const m = /^url\(#(.+)\)$/.exec(g?.getAttribute("clip-path") ?? "");
    expect(m).not.toBeNull();
    const clip = svg.querySelector(`clipPath[id="${m?.[1]}"]`);
    expect(clip).not.toBeNull();
    const rect = clip?.querySelector("rect");
    expect(rect?.getAttribute("x")).toBe("40");
    expect(rect?.getAttribute("width")).toBe("312");
  });

  it("stage bounds", () => {
    const { container } = render(
      <JenniferChart {...props({ stairBoundsMs: [0, 5000], stageLabels: true })} />,
    );
    const dashed = container.querySelectorAll("[stroke-dasharray]");
    expect(dashed).toHaveLength(1);
    expect(dashed[0].getAttribute("stroke-dasharray")).toBe("2 3");
    expect(dashed[0].getAttribute("x1")).toBe("196");
    expect(screen.getByText("1단")).toBeInTheDocument();
    expect(screen.getByText("2단")).toBeInTheDocument();
  });

  it("hover line follows hoverMs", () => {
    const { container, rerender } = render(<JenniferChart {...props({ hoverMs: 5000 })} />);
    const xh = container.querySelector("[data-crosshair]");
    expect(xh).not.toBeNull();
    expect(xh?.getAttribute("x1")).toBe("196");
    expect(xh?.getAttribute("x2")).toBe("196");
    rerender(<JenniferChart {...props({ hoverMs: null })} />);
    expect(container.querySelector("[data-crosshair]")).toBeNull();
    rerender(<JenniferChart {...props({ hoverMs: 20000 })} />);
    expect(container.querySelector("[data-crosshair]")).toBeNull();
  });

  it("pointer move reports time", () => {
    const onHover = vi.fn();
    const { container } = render(<JenniferChart {...props({ onHover })} />);
    fireEvent.pointerMove(svgOf(container), { clientX: 196 });
    expect(onHover).toHaveBeenCalledTimes(1);
    expect(onHover).toHaveBeenCalledWith(5000);
    fireEvent.pointerDown(svgOf(container), { clientX: 352 });
    expect(onHover).toHaveBeenLastCalledWith(10000);
    onHover.mockClear();
    mockRect(0);
    fireEvent.pointerMove(svgOf(container), { clientX: 196 });
    expect(onHover).not.toHaveBeenCalled();
  });

  it("negative and beyond-end points", () => {
    let container!: HTMLElement;
    expect(() => {
      ({ container } = render(<JenniferChart {...props({ tMs: [-1000, 5000, 12000] })} />));
    }).not.toThrow();
    const d = linePathEl(container).getAttribute("d") ?? "";
    expect(d).not.toContain("NaN");
    expect(d.match(/C/g)).toHaveLength(2);
    // X(-1000) = 40 - 0.1 × 312 = 8.8, Y(1) = 14 + 132 - 1/5 × 132 = 119.6 (top = niceTop(3) = 5)
    expect(d.startsWith("M8.8 119.6")).toBe(true);
    // X(12000) = 40 + 1.2 × 312 = 414.4, Y(3) = 146 - 3/5 × 132 = 66.8
    expect(d.endsWith("414.4 66.8")).toBe(true);
  });

  it("zero endMs", () => {
    const { container } = render(
      <JenniferChart
        {...props({
          endMs: 0,
          tMs: [0],
          hoverMs: 0,
          showValues: "box",
          line: { label: "합계", color: C.accent, width: 2, values: [5] },
        })}
      />,
    );
    expect(container.innerHTML).not.toContain("NaN");
    expect(container.innerHTML).not.toContain("Infinity");
  });

  it("stage in tooltip", () => {
    render(
      <JenniferChart {...props({ stairBoundsMs: [0, 5000], hoverMs: 6000, showValues: "box" })} />,
    );
    const tip = screen.getByRole("tooltip");
    expect(tip).toHaveTextContent("0분 05초 · 2단");
  });

  it("value display shows the sample's own time and stage", () => {
    const { container } = render(
      <JenniferChart {...props({ stairBoundsMs: [0, 6000], hoverMs: 7000, showValues: "box" })} />,
    );
    const tip = screen.getByRole("tooltip");
    expect(tip).toHaveTextContent("0분 05초 · 1단");
    expect(tip).not.toHaveTextContent("0분 07초");
    expect(tip).toHaveTextContent("합계 2.00");
    // 세로선은 올린 시각 그대로: X(7000) = 40 + 0.7 × 312 = 258.4
    expect(container.querySelector("[data-crosshair]")?.getAttribute("x1")).toBe("258.4");
  });

  it("value display picks among samples inside the drawn range", () => {
    render(
      <JenniferChart
        {...props({
          tMs: [-4000, 5000, 12000],
          endMs: 10000,
          hoverMs: 0,
          showValues: "box",
          line: { label: "합계", color: C.accent, width: 2, values: [1, 2, 3] },
        })}
      />,
    );
    const tip = screen.getByRole("tooltip");
    expect(tip).toHaveTextContent("0분 05초");
    expect(tip).not.toHaveTextContent("0분 00초");
    expect(tip).toHaveTextContent("합계 2.00");
  });

  it("no sample inside the drawn range shows the failed state", () => {
    const { container } = render(
      <JenniferChart
        {...props({
          tMs: [-4000, 12000],
          endMs: 10000,
          hoverMs: 3000,
          showValues: "line",
          line: { label: "합계", color: C.accent, width: 2, values: [1, 3] },
        })}
      />,
    );
    const vals = container.querySelector("[data-chart-values]");
    expect(vals).toHaveTextContent(FAILED);
    expect(vals).not.toHaveTextContent("합계");
  });

  it("chart title is a level-5 heading", () => {
    render(<JenniferChart {...props()} />);
    expect(screen.getByRole("heading", { level: 5, name: /TPS/ })).toBeInTheDocument();
    expect(screen.queryByRole("heading", { level: 3 })).toBeNull();
  });

  it("non-finite values are gaps", () => {
    const { container } = render(
      <JenniferChart
        {...props({
          hoverMs: 5000,
          showValues: "line",
          line: { label: "합계", color: C.accent, width: 2, values: [1, NaN, 3] },
          band: { label: "최소~최대", lo: [0, Infinity, 1], hi: [2, -Infinity, 4] },
        })}
      />,
    );
    const d = linePathEl(container).getAttribute("d") ?? "";
    expect(d.match(/M/g)).toHaveLength(2);
    expect(container.innerHTML).not.toContain("NaN");
    expect(container.innerHTML).not.toContain("Infinity");
    expect(container.querySelector("[data-chart-values]")).toHaveTextContent(FAILED);
  });

  it("each chart has its own clip id", () => {
    const { container } = render(
      <>
        <JenniferChart {...props()} />
        <JenniferChart {...props()} />
      </>,
    );
    const clips = Array.from(container.querySelectorAll("clipPath"));
    expect(clips).toHaveLength(2);
    const ids = clips.map((c) => c.id);
    expect(ids[0]).not.toBe(ids[1]);
    const svgs = Array.from(container.querySelectorAll("svg"));
    expect(svgs).toHaveLength(2);
    svgs.forEach((svg, i) => {
      const g = svg.querySelector("g[clip-path]");
      expect(g?.getAttribute("clip-path")).toBe(`url(#${ids[i]})`);
      expect(svg.querySelector("clipPath")?.id).toBe(ids[i]);
    });
  });

  it("shows failed text at null slot", () => {
    const { container } = render(
      <JenniferChart
        {...props({
          showValues: "line",
          hoverMs: 5000,
          line: { label: "합계", color: C.accent, width: 2, values: [1, null, 3] },
        })}
      />,
    );
    const vals = container.querySelector("[data-chart-values]");
    expect(vals).toHaveTextContent(FAILED);
    expect(vals).not.toHaveTextContent("합계");
  });

  it("box and line modes", () => {
    const band = { label: "최소~최대", lo: [0.5, 1, 2], hi: [2, 3, 4] };
    const { container, rerender } = render(
      <JenniferChart {...props({ hoverMs: 5000, showValues: "box", band })} />,
    );
    const tip = screen.getByRole("tooltip");
    expect(tip).toHaveTextContent("0분 05초");
    // top = niceTop(4) = 5 → 소수 둘째 자리
    expect(tip).toHaveTextContent("합계 2.00");
    expect(tip).toHaveTextContent("최소~최대 1.00 ~ 3.00");
    expect(container.querySelector("[data-chart-values]")).toBeNull();

    rerender(<JenniferChart {...props({ hoverMs: 5000, showValues: "line", band })} />);
    expect(screen.queryByRole("tooltip")).toBeNull();
    const vals = container.querySelector<HTMLElement>("[data-chart-values]");
    expect(vals).toHaveTextContent("합계 2.00");
    expect(vals).toHaveTextContent("최소~최대 1.00 ~ 3.00");
    expect(vals?.style.minHeight).toBe("36px");

    rerender(<JenniferChart {...props({ hoverMs: 5000, showValues: "none", band })} />);
    expect(screen.queryByRole("tooltip")).toBeNull();
    expect(container.querySelector("[data-chart-values]")).toBeNull();
  });

  it("tooltip flips to the left on the right half", () => {
    const { rerender } = render(<JenniferChart {...props({ hoverMs: 2500, showValues: "box" })} />);
    // X(2500) = 40 + 0.25 × 312 = 118 → 왼쪽 절반 → left = 118 + 10
    expect(screen.getByRole("tooltip").style.left).toBe("128px");
    rerender(<JenniferChart {...props({ hoverMs: 7500, showValues: "box" })} />);
    // X(7500) = 274 → 오른쪽 절반 → right = 360 - 274 + 10
    const tip = screen.getByRole("tooltip");
    expect(tip.style.right).toBe("96px");
    expect(tip.style.left).toBe("");
  });

  it("empty series", () => {
    let container!: HTMLElement;
    expect(() => {
      ({ container } = render(
        <JenniferChart
          {...props({
            tMs: [],
            hoverMs: 5000,
            showValues: "box",
            line: { label: "합계", color: C.accent, width: 2, values: [] },
          })}
        />,
      ));
    }).not.toThrow();
    expect(linePathEl(container).getAttribute("d")).toBe("");
    expect(container.innerHTML).not.toContain("NaN");
    expect(screen.getByRole("tooltip")).toHaveTextContent(FAILED);
  });

  it("pointerleave clears", () => {
    const onHover = vi.fn();
    const { container } = render(<JenniferChart {...props({ onHover })} />);
    fireEvent.pointerLeave(svgOf(container));
    expect(onHover).toHaveBeenCalledWith(null);
  });

  it("axis ticks and grid", () => {
    const { container } = render(<JenniferChart {...props()} />);
    const svg = svgOf(container);
    expect(svg.getAttribute("viewBox")).toBe("0 0 360 168");
    expect(svg.getAttribute("role")).toBe("img");
    expect(svg.getAttribute("aria-label")).toBe("TPS");
    const ticks = Array.from(svg.querySelectorAll("text[data-tick]"));
    expect(ticks.map((t) => t.textContent)).toEqual(["0초", "2초", "4초", "6초", "8초", "10초"]);
    expect(ticks.map((t) => t.getAttribute("text-anchor"))).toEqual([
      "start",
      "middle",
      "middle",
      "middle",
      "middle",
      "end",
    ]);
    const grid = Array.from(svg.querySelectorAll("line[data-grid]"));
    expect(grid.map((l) => l.getAttribute("y1"))).toEqual(["146", "80", "14"]);
    const labels = Array.from(svg.querySelectorAll("text[data-grid-label]"));
    expect(labels.map((t) => t.textContent)).toEqual(["0.00", "2.50", "5.00"]);
  });

  it("hover change re-renders only crosshair and values", () => {
    const linePath = vi.mocked(curve.linePath);
    const base = props({ band: { label: "최소~최대", lo: [0.5, 1, 2], hi: [2, 3, 4] } });
    const { rerender } = render(<JenniferChart {...base} hoverMs={null} />);
    const lineCalls = linePath.mock.calls.length;
    const bandCalls = vi.mocked(curve.bandPath).mock.calls.length;
    expect(lineCalls).toBeGreaterThan(0);
    rerender(<JenniferChart {...base} hoverMs={5000} showValues="box" />);
    rerender(<JenniferChart {...base} hoverMs={6000} showValues="box" />);
    expect(linePath.mock.calls.length).toBe(lineCalls);
    expect(vi.mocked(curve.bandPath).mock.calls.length).toBe(bandCalls);
    rerender(<JenniferChart {...base} endMs={20000} hoverMs={6000} />);
    expect(linePath.mock.calls.length).toBeGreaterThan(lineCalls);
  });
});
