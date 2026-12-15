import { describe, expect, it } from "vitest";
import { formatAxisTick } from "../axisTick";

describe("formatAxisTick", () => {
  it.each([
    [0, "0"],
    [0.5, "0.5"],
    [999, "999"],
    [1000, "1K"],
    [1250, "1.25K"],
    [12500, "12.5K"],
    [999950, "999.95K"],
    [1000000, "1M"],
    [1050000, "1.05M"],
    [3500000, "3.5M"],
    [1200000000, "1.2B"],
  ])("%d -> %s", (v, expected) => {
    expect(formatAxisTick(v)).toBe(expected);
  });
});
