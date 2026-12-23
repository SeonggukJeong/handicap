import { describe, expect, it } from "vitest";
import { draftFromMix } from "../mixDraft";
import { MIX_COLORS, MIX_OTHER_COLOR } from "../mixPlan";
import { countText, percentText, rateText, rowColors } from "../mixView";
import { exact, mixOf, planOf, SURGE } from "./mixEditorFixtures";

describe("rateText", () => {
  it.each([
    [0, "0"],
    [125, "125"],
    [1234567.04, "1,234,567"],
    [33.3333, "33.3"],
    // 판정이 「다르다」고 본 두 값이 같은 글자로 보이면 안 된다(1% 넘는 차이).
    [4.94, "4.94"],
    [0.0989, "0.0989"],
    [0.0012, "0.0012"],
  ])("%s → %s", (v, text) => expect(rateText(v)).toBe(text));
});

it("writes the same text as toLocaleString", () => {
  const old = (v: number) => v.toLocaleString("ko-KR", { maximumFractionDigits: 20 });
  const oldRate = (v: number) =>
    old(Number(v >= 10 ? v.toFixed(1) : v >= 1 ? v.toFixed(2) : v.toPrecision(3)));
  let s = 7;
  const next = () => (s = (s * 1_103_515_245 + 12_345) % 2_147_483_648) / 2_147_483_648;
  const values = Array.from({ length: 5_000 }, () => next() * 10 ** Math.floor(next() * 22 - 15));
  for (const v of [0, -0, 1e-7, 1e-20, 1e-21, 0.1 + 0.2, 1e21, ...values]) {
    expect(rateText(v)).toBe(oldRate(v));
    expect(countText(v)).toBe(old(Math.round(v)));
    expect(percentText(v)).toBe(`${old(Number(v >= 0.05 ? v.toFixed(1) : v.toPrecision(2)))}%`);
  }
});

describe("percentText", () => {
  it.each([
    [44.444, "44.4%"],
    [100, "100%"],
    [0, "0%"],
    [0.004, "0.004%"],
  ])("%s → %s", (v, text) => expect(percentText(v)).toBe(text));
});

it("rounds counts", () => expect(countText(223_200.4)).toBe("223,200"));

describe("rowColors", () => {
  it("gives each request its own colour up to seven, by row order", () => {
    const d = draftFromMix(mixOf(SURGE));
    expect(rowColors(d, null)).toEqual(MIX_COLORS.slice(0, 4));
    expect(rowColors(d, planOf(exact(SURGE), [1, 9, 3, 4]))).toEqual(MIX_COLORS.slice(0, 4));
  });

  const nine = (values: number[]) =>
    draftFromMix(
      mixOf([values], {
        length_seconds: 60,
        rows: [
          { flow: "대기열" },
          ...values.slice(1).map((_, k) => ({ steps: [{ id: `s${k}`, url: "GET /a" }] })),
        ],
      }),
    );

  it("greys all but the seven largest and gives flow rows none", () => {
    const d = nine([99, 1, 50, 50, 50, 2, 50, 50, 50, 50]);
    const expected = [null, MIX_OTHER_COLOR, ...MIX_COLORS.slice(0, 3), MIX_OTHER_COLOR];
    expect(rowColors(d, null).slice(0, 6)).toEqual(expected);
  });

  it("reads the size from the answer when there is one", () => {
    const d = nine([99, 1, 50, 50, 50, 2, 50, 50, 50, 50]);
    const plan = planOf([], [0, 9, 9, 9, 9, 9, 9, 9, 1, 1]);
    expect(rowColors(d, plan).slice(8)).toEqual([MIX_OTHER_COLOR, MIX_OTHER_COLOR]);
  });
});
