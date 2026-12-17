import { fireEvent, render } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { TimeSeriesChart } from "../TimeSeriesChart";

const data = [1000, 1001, 1002, 1003, 1004].map((t, i) => ({ ts_second: t, value: i + 1 }));
const strip = (h: string) => h.replace(/recharts\d*-clip/g, "clip");

function draw(partialFrom?: number | null) {
  return render(
    <TimeSeriesChart
      title="RPS"
      yLabel="req/s"
      data={data}
      width={400}
      height={200}
      {...(partialFrom === undefined ? {} : { partialFrom })}
    />,
  );
}

describe("TimeSeriesChart partialFrom", () => {
  it("no_partial_is_unchanged", () => {
    const base = draw();
    const none = draw(null);
    expect(strip(none.container.innerHTML)).toBe(strip(base.container.innerHTML));
    expect(base.container.querySelectorAll(".recharts-line").length).toBe(1);
    expect(base.container.querySelectorAll(".recharts-reference-area").length).toBe(0);
  });

  it("partial_draws_band_and_faint_line", () => {
    const { container } = draw(1003);
    expect(container.querySelectorAll(".recharts-line").length).toBe(2);
    const bands = container.querySelectorAll(".recharts-reference-area path");
    expect(bands.length).toBe(1);
    expect(bands[0].getAttribute("fill")).toBe("#f59e0b");
    expect(bands[0].getAttribute("fill-opacity")).toBe("0.16");
    expect(container.querySelector('path[stroke-opacity="0.4"]')).not.toBeNull();
  });

  it("all_partial", () => {
    const { container } = draw(1000);
    expect(container.querySelectorAll(".recharts-reference-area").length).toBe(1);
    const lines = container.querySelectorAll(".recharts-line");
    expect(lines.length).toBe(2);
    // 진한 선(나중에 그림)은 점이 없어 그려진 곡선 d가 비어 있다. 옅은 선은 5점.
    expect(lines[1].querySelector("path")?.getAttribute("d") ?? "").toBe("");
    expect(lines[0].querySelector("path")?.getAttribute("d")).toMatch(/^M/);
  });

  it("tooltip_value_once_at_junction", () => {
    const { container } = draw(1003);
    const wrapper = container.querySelector(".recharts-wrapper") as HTMLElement;
    // data 5점이 x 0..4로 plot(65–395)에 균등 — 만나는 점(x=2, 마지막 진한 점)은 clientX 230.
    fireEvent.mouseMove(wrapper, { clientX: 230, clientY: 100 });
    const items = container.querySelectorAll(".recharts-tooltip-item");
    expect(items.length).toBe(1);
    expect(items[0]).toHaveTextContent("y");
    expect(items[0]).toHaveTextContent("3");
  });
});
