import { describe, expect, it } from "vitest";
import { digitsFor, fmtClock, fmtValue, niceTop, pxToMs, tickLabels } from "../format";

describe("format", () => {
  it("niceTop", () => {
    expect(niceTop(616)).toBe(1000);
    expect(niceTop(99)).toBe(200);
    expect(niceTop(0)).toBe(1);
    expect(niceTop(1140)).toBe(2000);
  });

  it("digitsFor", () => {
    expect(digitsFor(1)).toBe(2);
    expect(digitsFor(50)).toBe(1);
    expect(digitsFor(1000)).toBe(0);
  });

  it("fmtValue", () => {
    expect(fmtValue(null, 0)).toBe("–");
    expect(fmtValue(3034.4, 0)).toBe("3,034");
    expect(fmtValue(0.127, 2)).toBe("0.13");
  });

  it("fmtClock", () => {
    expect(fmtClock(215_900)).toEqual({ m: 3, s: 35 });
  });
});

describe("tickLabels", () => {
  it("minutes", () => {
    const t = tickLabels(600_000);
    expect(t.map((x) => x.n)).toEqual(["0", "2", "4", "6", "8", "10"]);
    expect(t.every((x) => x.unit === "m")).toBe(true);
    expect(t.map((x) => x.ms)).toEqual([0, 120_000, 240_000, 360_000, 480_000, 600_000]);
    expect(tickLabels(720_000).map((x) => x.n)).toEqual(["0", "2.4", "4.8", "7.2", "9.6", "12"]);
  });

  it("seconds under five minutes", () => {
    const t = tickLabels(90_000);
    expect(t.map((x) => x.n)).toEqual(["0", "18", "36", "54", "72", "90"]);
    expect(t.every((x) => x.unit === "s")).toBe(true);
  });
});

describe("pxToMs", () => {
  it("maps pointer x to time", () => {
    expect(pxToMs(196, 0, 360, 360, 40, 8, 10_000)).toBe(5000);
  });
  it("clamps to [0, endMs]", () => {
    expect(pxToMs(0, 0, 360, 360, 40, 8, 10_000)).toBe(0);
    expect(pxToMs(999, 0, 360, 360, 40, 8, 10_000)).toBe(10_000);
  });
  it("scales with the rendered width", () => {
    expect(pxToMs(392, 0, 720, 360, 40, 8, 10_000)).toBe(5000);
  });
  it("subtracts a non-zero rectLeft", () => {
    expect(pxToMs(296, 100, 360, 360, 40, 8, 10_000)).toBe(5000);
  });
  it("unknown width gives null", () => {
    expect(pxToMs(100, 0, 0, 360, 40, 8, 10_000)).toBeNull();
  });
});
