import { describe, expect, it } from "vitest";
import { nextHover, type Hover } from "../hover";

describe("nextHover", () => {
  it("null time clears", () => {
    expect(nextHover({ ms: 5000, chartId: "a" }, null, "a")).toBeNull();
    expect(nextHover(null, null, "a")).toBeNull();
  });

  it("same time on the same chart keeps the previous object", () => {
    const prev: Hover = { ms: 5000, chartId: "a" };
    expect(nextHover(prev, 5000, "a")).toBe(prev);
  });

  it("a new time or another chart gives a new value", () => {
    const prev: Hover = { ms: 5000, chartId: "a" };
    expect(nextHover(prev, 6000, "a")).toEqual({ ms: 6000, chartId: "a" });
    const other = nextHover(prev, 5000, "b");
    expect(other).toEqual({ ms: 5000, chartId: "b" });
    expect(other).not.toBe(prev);
    expect(nextHover(null, 0, "load")).toEqual({ ms: 0, chartId: "load" });
  });
});
