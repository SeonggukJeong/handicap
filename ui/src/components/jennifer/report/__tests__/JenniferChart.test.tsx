import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi, type MockInstance } from "vitest";
import { ko } from "../../../../i18n/ko";
import * as curve from "../../../../jennifer/report/curve";
import * as podCalc from "../../../../jennifer/report/podCalc";
import { JenniferChart, type ChartProps } from "../JenniferChart";
import { C } from "../tokens";

vi.mock("../../../../jennifer/report/curve", async (importOriginal) => {
  const real = await importOriginal<typeof import("../../../../jennifer/report/curve")>();
  return { ...real, linePath: vi.fn(real.linePath), bandPath: vi.fn(real.bandPath) };
});

vi.mock("../../../../jennifer/report/podCalc", async (importOriginal) => {
  const real = await importOriginal<typeof import("../../../../jennifer/report/podCalc")>();
  return { ...real, refLabelBelow: vi.fn(real.refLabelBelow) };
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
const NO_VALUE = ko.jennifer.report.noValue;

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
    noValueText: NO_VALUE,
    ...over,
  };
}

function gridLabels(container: HTMLElement): (string | null)[] {
  return Array.from(container.querySelectorAll("text[data-grid-label]")).map((t) => t.textContent);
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
    expect(rect?.getAttribute("y")).toBe("12");
    expect(rect?.getAttribute("height")).toBe("136");
  });

  it("chart title does not break inside a word", () => {
    render(<JenniferChart {...props()} />);
    const h = screen.getByRole("heading", { level: 5 });
    expect(h.style.wordBreak).toBe("keep-all");
    expect(h.style.overflowWrap).toBe("anywhere");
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
    // 세로축은 그려진 범위 안의 값(5000 ms의 2)만으로: top = niceTop(2) = 2.5
    // X(-1000) = 40 - 0.1 × 312 = 8.8, Y(1) = 14 + 132 - 1/2.5 × 132 = 93.2
    expect(d.startsWith("M8.8 93.2")).toBe(true);
    // X(12000) = 40 + 1.2 × 312 = 414.4, Y(3) = 146 - 3/2.5 × 132 = -12.4
    expect(d.endsWith("414.4 -12.4")).toBe(true);
  });

  it("y axis uses only values inside the drawn range", () => {
    const { container, rerender } = render(
      <JenniferChart
        {...props({
          tMs: [-4000, 5000, 12000],
          line: { label: "합계", color: C.accent, width: 2, values: [900, 5, 800] },
          band: { label: "최소~최대", lo: [800, 4, 700], hi: [1000, 6, 900] },
        })}
      />,
    );
    // 범위 안 최댓값 6 → top = niceTop(6) = 10 → 소수 한 자리
    expect(gridLabels(container)).toEqual(["0.0", "5.0", "10.0"]);
    rerender(
      <JenniferChart
        {...props({
          tMs: [-4000, -1000, 12000],
          line: { label: "합계", color: C.accent, width: 2, values: [900, 5, 800] },
        })}
      />,
    );
    // 범위 안 표본 없음 → top = 1
    expect(gridLabels(container)).toEqual(["0.00", "0.50", "1.00"]);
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
    // 굵은 글자는 시각만(목업 `.tip` 첫 줄)
    expect(tip.firstElementChild?.textContent).toBe("0분 05초 · 2단");
    expect(tip.querySelector("b")?.textContent).toBe("0분 05초");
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

  it("no sample inside the drawn range shows the no-value text, not the failed state", () => {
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
    expect(vals).toHaveTextContent(NO_VALUE);
    expect(vals).not.toHaveTextContent(FAILED);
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
    // 수집은 성공한 자리(ok 없음 = 모두 성공)라 「값 없음」
    const vals = container.querySelector("[data-chart-values]");
    expect(vals).toHaveTextContent(NO_VALUE);
    expect(vals).not.toHaveTextContent(FAILED);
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
          ok: [true, false, true],
          line: { label: "합계", color: C.accent, width: 2, values: [1, null, 3] },
        })}
      />,
    );
    const vals = container.querySelector("[data-chart-values]");
    expect(vals).toHaveTextContent(FAILED);
    expect(vals).not.toHaveTextContent("합계");
  });

  it("a successful slot without a value says no value, a failed slot says failed", () => {
    const line = { label: "합계", color: C.accent, width: 2, values: [1, null, 3] };
    const { container, rerender } = render(
      <JenniferChart
        {...props({ showValues: "line", hoverMs: 5000, ok: [true, true, true], line })}
      />,
    );
    const vals = () => container.querySelector("[data-chart-values]");
    expect(vals()?.textContent).toBe(`0분 05초${NO_VALUE}`);
    expect(vals()).not.toHaveTextContent("수집 실패");
    rerender(
      <JenniferChart
        {...props({ showValues: "line", hoverMs: 5000, ok: [true, false, true], line })}
      />,
    );
    expect(vals()?.textContent).toBe("0분 05초수집 실패 — 값 없음");
  });

  it("draws a dot at each lone sample", () => {
    const { container, rerender } = render(
      <JenniferChart
        {...props({ line: { label: "합계", color: C.accent, width: 2, values: [1, null, 3] } })}
      />,
    );
    const dots = () =>
      Array.from(container.querySelectorAll("circle[data-lone-point]")).map((c) => [
        c.getAttribute("cx"),
        c.getAttribute("cy"),
        c.getAttribute("r"),
        c.getAttribute("fill"),
      ]);
    // top = niceTop(3) = 5; X(0) = 40, Y(1) = 146 - 1/5 × 132 = 119.6; X(10000) = 352, Y(3) = 146 - 3/5 × 132 = 66.8
    expect(dots()).toEqual([
      ["40.0", "119.6", "2.5", C.accent],
      ["352.0", "66.8", "2.5", C.accent],
    ]);
    const dot = container.querySelector("circle[data-lone-point]");
    expect(dot?.closest("g[clip-path]")).not.toBeNull();
    rerender(
      <JenniferChart
        {...props({
          tMs: [0, 2000, 4000, 8000],
          line: { label: "합계", color: C.mean, width: 2, values: [1, 2, null, 4] },
        })}
      />,
    );
    // top = niceTop(4) = 5; X(8000) = 40 + 0.8 × 312 = 289.6, Y(4) = 146 - 4/5 × 132 = 40.4
    expect(dots()).toEqual([["289.6", "40.4", "2.5", C.mean]]);
    rerender(
      <JenniferChart
        {...props({ tMs: [0], line: { label: "합계", color: C.accent, width: 2, values: [5] } })}
      />,
    );
    expect(dots()).toHaveLength(1);
  });

  it("draws a bar at each lone band sample", () => {
    const { container } = render(
      <JenniferChart
        {...props({
          tMs: [0, 2000, 4000, 8000],
          line: { label: "pod 평균", color: C.mean, width: 2, values: [1.5, 2, null, 3] },
          // 2번 자리는 lo만 비었다 — 띠는 hi·lo 어느 쪽이든 비면 끊긴다
          band: { label: "최소~최대", lo: [1, 1, null, 2], hi: [2, 3, 3.5, 4] },
        })}
      />,
    );
    const bars = Array.from(container.querySelectorAll("line[data-lone-band]"));
    expect(bars).toHaveLength(1);
    const b = bars[0];
    // top = niceTop(4) = 5; X(8000) = 289.6, Y(lo 2) = 146 - 2/5 × 132 = 93.2, Y(hi 4) = 40.4
    expect([b.getAttribute("x1"), b.getAttribute("x2")]).toEqual(["289.6", "289.6"]);
    expect([b.getAttribute("y1"), b.getAttribute("y2")]).toEqual(["93.2", "40.4"]);
    expect(b.getAttribute("stroke")).toBe(C.band);
    expect(b.getAttribute("stroke-width")).toBe("4");
    expect(b.getAttribute("stroke-opacity")).toBe("0.55");
    expect(b.closest("g[clip-path]")).not.toBeNull();
    // 선의 혼자 남은 점은 3번 자리 하나: Y(3) = 146 - 3/5 × 132 = 66.8
    const dots = Array.from(container.querySelectorAll("circle[data-lone-point]"));
    expect(dots.map((c) => [c.getAttribute("cx"), c.getAttribute("cy")])).toEqual([
      ["289.6", "66.8"],
    ]);
  });

  it("stage labels appear only where the stage is wide enough", () => {
    const labels = (c: HTMLElement) =>
      Array.from(c.querySelectorAll("text[data-stage-label]")).map((t) => t.textContent);
    const { container, rerender } = render(
      <JenniferChart {...props({ stairBoundsMs: [0, 5000], stageLabels: true })} />,
    );
    expect(labels(container)).toEqual(["1단", "2단"]);
    // 1·2단은 0.01 × 312 = 3.12 px — 이름표(10 + 6 = 16 px) + 4보다 좁다
    rerender(<JenniferChart {...props({ stairBoundsMs: [0, 100, 200], stageLabels: true })} />);
    expect(labels(container)).toEqual(["3단"]);
    // 3단 가운데 = X((200 + 10000) / 2) = 40 + 0.51 × 312 = 199.12
    expect(container.querySelector("text[data-stage-label]")?.getAttribute("x")).toBe("199.12");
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
    expect(screen.getByRole("tooltip")).toHaveTextContent(NO_VALUE);
    expect(screen.getByRole("tooltip")).not.toHaveTextContent(FAILED);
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

  describe("pod lines, reference lines and percent", () => {
    const RQ = { kind: "rq", value: 1024, label: "requests 1,024 MB" } as const;
    const LM = { kind: "lm", value: 2048, label: "limits 2,048 MB" } as const;
    const pod = (values: (number | null)[], label = "x2k4q") => ({
      label,
      color: C.s1,
      width: 1.6,
      values,
    });
    const valueRows = (container: HTMLElement) =>
      Array.from(container.querySelector("[data-chart-values]")?.children ?? []).map(
        (c) => c.textContent,
      );

    it("lines, refs and pctOf absent means no data-pod-line or data-ref elements", () => {
      const { container } = render(<JenniferChart {...props()} />);
      expect(container.querySelectorAll("[data-pod-line]")).toHaveLength(0);
      expect(container.querySelectorAll("[data-ref]")).toHaveLength(0);
    });

    it("draws as many pod lines as given", () => {
      const lines = [
        { ...pod([1, 2, 3], "a"), color: C.s1 },
        { ...pod([2, 3, 4], "b"), color: C.s2 },
        { ...pod([3, 4, 5], "c"), color: C.s3 },
      ];
      const { container } = render(<JenniferChart {...props({ lines })} />);
      const els = Array.from(container.querySelectorAll("path[data-pod-line]"));
      expect(els.map((e) => e.getAttribute("stroke"))).toEqual([C.s1, C.s2, C.s3]);
      expect(els.map((e) => e.getAttribute("stroke-width"))).toEqual(["1.6", "1.6", "1.6"]);
    });

    it("draws reference lines dashed with their label", () => {
      const { container } = render(<JenniferChart {...props({ refs: [RQ, LM] })} />);
      const lines = Array.from(container.querySelectorAll("line[data-ref]"));
      expect(lines.map((l) => l.getAttribute("data-ref"))).toEqual(["rq", "lm"]);
      expect(lines.map((l) => l.getAttribute("stroke"))).toEqual([C.rq, C.lm]);
      expect(lines[0].getAttribute("stroke-dasharray")).toBe("6 3");
      expect(lines[0].getAttribute("stroke-width")).toBe("1.2");
      const texts = Array.from(container.querySelectorAll("text[data-ref]"));
      expect(texts.map((t) => t.textContent)).toEqual(["requests 1,024 MB", "limits 2,048 MB"]);
      expect(texts[0].getAttribute("x")).toBe("44");
    });

    it("y axis holds the reference lines", () => {
      const { container } = render(
        <JenniferChart
          {...props({
            line: { label: "합계", color: C.accent, width: 2, values: [10, 50, 100] },
            refs: [RQ, LM],
          })}
        />,
      );
      const labels = gridLabels(container);
      const topNum = Number((labels[2] ?? "").replace(/,/g, ""));
      expect(topNum).toBeGreaterThanOrEqual(2048);
    });

    it("y axis ignores pod values outside the drawn range", () => {
      const { container } = render(
        <JenniferChart
          {...props({
            tMs: [0, 5000, 12000],
            line: { label: "합계", color: C.accent, width: 2, values: [1, 2, 3] },
            lines: [pod([1, 2, 9999])],
          })}
        />,
      );
      const topNum = Number((gridLabels(container)[2] ?? "").replace(/,/g, ""));
      expect(topNum).toBeLessThan(9999);
    });

    it("reference labels are drawn above the data while the dashed lines stay below", () => {
      const { container } = render(
        <JenniferChart {...props({ lines: [pod([1, 2, 3])], refs: [RQ, LM] })} />,
      );
      const before = (a: Element, b: Element) =>
        Boolean(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING);
      const main = linePathEl(container);
      const podPath = container.querySelector("path[data-pod-line]") as Element;
      const refLines = Array.from(container.querySelectorAll("line[data-ref]"));
      const refTexts = Array.from(container.querySelectorAll("text[data-ref]"));
      expect(refLines).toHaveLength(2);
      expect(refTexts).toHaveLength(2);
      for (const l of refLines) {
        expect(before(l, main)).toBe(true);
        expect(before(l, podPath)).toBe(true);
      }
      for (const t of refTexts) {
        expect(before(main, t)).toBe(true);
        expect(before(podPath, t)).toBe(true);
      }
    });

    it("reference labels carry a background halo", () => {
      const { container } = render(<JenniferChart {...props({ refs: [RQ, LM] })} />);
      const texts = Array.from(container.querySelectorAll("text[data-ref]"));
      expect(texts).toHaveLength(2);
      for (const t of texts) {
        expect(t.getAttribute("paint-order")).toBe("stroke");
        expect(t.getAttribute("stroke")).toBe(C.surface);
        expect(t.getAttribute("stroke-width")).toBe("3");
        expect(t.getAttribute("stroke-linejoin")).toBe("round");
      }
    });

    it("the lower of two close reference lines puts its label below the line", () => {
      const same = [
        { ...RQ, value: 1500 },
        { ...LM, value: 1500 },
      ];
      const { container } = render(<JenniferChart {...props({ refs: same })} />);
      const y = (sel: string) => Number(container.querySelector(sel)?.getAttribute("y"));
      const lineY = Number(container.querySelector('line[data-ref="rq"]')?.getAttribute("y1"));
      expect(y('text[data-ref="rq"]')).toBeGreaterThan(lineY);
      expect(y('text[data-ref="lm"]')).toBeLessThan(lineY);
    });

    it("value display adds pod rows and the percent of limits", () => {
      const { container } = render(
        <JenniferChart
          {...props({
            tMs: [0, 5000, 10000],
            line: { label: "평균", color: C.accent, width: 2, values: [1000, 1200, 1300] },
            band: { label: "최소~최대", lo: [500, 577, 600], hi: [900, 993, 1000] },
            lines: [pod([1500, 1681, 1700])],
            pctOf: 2000,
            hoverMs: 5000,
            showValues: "line",
          })}
        />,
      );
      const rows = valueRows(container);
      expect(rows).toContain("x2k4q 1,681 · limits의 84%");
      expect(rows).toContain("평균 1,200 · limits의 60%");
      expect(rows).toContain("최대 993 · limits의 50%");
      expect(rows).toContain("최소 577 · limits의 29%");
      expect(rows.some((r) => r?.includes("최소~최대"))).toBe(false);
    });

    it("without pctOf there is no percent and the band is one min-max row", () => {
      const { container } = render(
        <JenniferChart
          {...props({
            band: { label: "최소~최대", lo: [1, 2, 3], hi: [2, 3, 4] },
            lines: [pod([1, 2, 3])],
            hoverMs: 5000,
            showValues: "line",
          })}
        />,
      );
      const rows = valueRows(container);
      expect(rows.some((r) => r?.includes("limits의"))).toBe(false);
      expect(rows.some((r) => r?.startsWith("최소~최대"))).toBe(true);
    });

    it("a slot without the pod value shows a dash", () => {
      const { container } = render(
        <JenniferChart
          {...props({ lines: [pod([1, null, 3])], pctOf: 2000, hoverMs: 5000, showValues: "line" })}
        />,
      );
      expect(valueRows(container)).toContain("x2k4q –");
    });

    it("pod labels use short when given", () => {
      const { container } = render(
        <JenniferChart
          {...props({
            lines: [{ ...pod([1, 2, 3], "app-5d9f8-x2k4q"), short: "x2k4q" }],
            hoverMs: 5000,
            showValues: "line",
          })}
        />,
      );
      expect(valueRows(container).some((r) => r?.startsWith("x2k4q "))).toBe(true);
    });

    it("hover move does not redraw pod lines or refs", () => {
      const linePath = vi.mocked(curve.linePath);
      const refLabel = vi.mocked(podCalc.refLabelBelow);
      const base = props({ lines: [pod([1, 2, 3])], refs: [RQ, LM], pctOf: 2000 });
      const { rerender } = render(<JenniferChart {...base} hoverMs={null} />);
      const calls = linePath.mock.calls.length;
      const refCalls = refLabel.mock.calls.length;
      expect(refCalls).toBeGreaterThan(0);
      rerender(<JenniferChart {...base} hoverMs={5000} showValues="box" />);
      rerender(<JenniferChart {...base} hoverMs={6000} showValues="box" />);
      expect(linePath.mock.calls.length).toBe(calls);
      expect(refLabel.mock.calls.length).toBe(refCalls);
    });

    it("box mode lists the pod row with its percent inside the tooltip", () => {
      render(
        <JenniferChart
          {...props({
            lines: [pod([1500, 1681, 1700])],
            pctOf: 2000,
            hoverMs: 5000,
            showValues: "box",
          })}
        />,
      );
      const rows = Array.from(screen.getByRole("tooltip").children).map((c) => c.textContent);
      expect(rows).toContain("x2k4q 1,681 · limits의 84%");
    });

    it("a lone pod sample gets a pod dot, not the main line's dot attribute", () => {
      const { container } = render(
        <JenniferChart
          {...props({
            line: { label: "합계", color: C.accent, width: 2, values: [1, 2, 3] },
            lines: [pod([null, 2, null])],
          })}
        />,
      );
      expect(container.querySelectorAll("circle[data-pod-lone-point]")).toHaveLength(1);
      expect(container.querySelectorAll("circle[data-lone-point]")).toHaveLength(0);
    });
  });
});
