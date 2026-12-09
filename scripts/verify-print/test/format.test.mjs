import test from "node:test";
import assert from "node:assert/strict";
import { W } from "../src/words.mjs";
import * as f from "../src/format.mjs";

test("norm folds whitespace incl. NBSP", () => {
  const nbsp = String.fromCharCode(0xa0);
  assert.equal(f.norm(`  ≥${nbsp}60,000 \n x${nbsp}`), "≥ 60,000 x");
});
test("fmtCount", () => {
  assert.equal(f.fmtCount(0), "0");
  assert.equal(f.fmtCount(1234567), "1,234,567");
});
test("fmtPct boundaries", () => {
  assert.equal(f.fmtPct(0), "0.0%");
  assert.equal(f.fmtPct(0.0009), W.pctUnderTenth);
  assert.equal(f.fmtPct(0.001), "0.1%");
  assert.equal(f.fmtPct(0.0333), "3.3%");
  assert.equal(f.fmtPct(1), "100.0%");
});
test("fmtRpsNumber", () => {
  assert.equal(f.fmtRpsNumber(207.30503), "207.3");
  assert.equal(f.fmtRpsNumber(200), "200");
  assert.equal(f.fmtRpsNumber(12345.67), "12,345.7");
});
test("fmtMs ladder (spec F11)", () => {
  const cases = [
    [0.4, W.msUnderOne], [0.5, W.msUnderOne], [0.99, W.msUnderOne],
    [1, W.msUnit(1)], [9.4, W.msUnit(9)],
    [9.5, W.secUnit("0.01")], [9.99, W.secUnit("0.01")], [10, W.secUnit("0.01")],
    [24, W.secUnit("0.02")], [994, W.secUnit("0.99")],
    [995, W.secUnit("1.0")], [999.9, W.secUnit("1.0")], [1000, W.secUnit("1.0")],
    [59949, W.secUnit("59.9")], [59950, W.secUnit("59.9")], [59999, W.secUnit("59.9")],
    [60000, W.capSec], [75000, W.capSec],
  ];
  for (const [ms, want] of cases) assert.equal(f.fmtMs(ms), want, `ms=${ms}`);
});
test("fmtMeanMs adds 이상 only when capped and below 60s", () => {
  assert.equal(f.fmtMeanMs(30, true), W.orMore(f.fmtMs(30)));
  assert.equal(f.fmtMeanMs(30, false), f.fmtMs(30));
  assert.equal(f.fmtMeanMs(60000, true), W.capSec);
});
test("statCell (spec F12)", () => {
  assert.equal(f.statCell(999, "floor"), W.statUs(999));
  assert.equal(f.statCell(1000, "floor"), "1");
  assert.equal(f.statCell(1999, "floor"), "1");
  assert.equal(f.statCell(1500, "round"), "2");
  assert.equal(f.statCell(1234567, "floor"), "1,234");
  assert.equal(f.statCell(60_000_000, "floor"), W.statCapped);
});
test("setupMs (spec F13)", () => {
  assert.equal(f.setupMs(null), W.dash);
  assert.equal(f.setupMs(1234), "1,234");
  assert.equal(f.setupMs(60000), W.statCapped);
});
test("other-basis line pieces (spec F15)", () => {
  assert.equal(f.otherBasisRps(182.1647), "182.2");
  assert.equal(f.otherBasisRps(200), "200.0");
  assert.equal(f.otherBasisP95(45), "45 ms");
  assert.equal(f.otherBasisPct(0), "0.0%");
  assert.equal(f.otherBasisPct(0.0004), "<0.1%");
  assert.equal(f.otherBasisPct(0.0007), "0.1%");
  assert.equal(f.otherBasisPct(0.33393994540491356), "33.4%");
});
test("fmtBoundary: multiples of 1000 are seconds, others exact ms", () => {
  assert.equal(f.fmtBoundary(3000), W.secUnit("3"));
  assert.equal(f.fmtBoundary(1000), "1초");
  assert.equal(f.fmtBoundary(1500), "1,500ms");
  assert.equal(f.fmtBoundary(2999.5), "2,999.5ms");
  assert.equal(f.fmtBoundary(2500.1234), "2,500.123ms");
  assert.equal(f.fmtBoundary(0), "0ms");
  assert.equal(f.fmtBoundary(500), "500ms");
  assert.equal(f.fmtBoundary(60000), "60초");
});
