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

test("pctText", () => {
  assert.equal(f.pctText(0, 1), "0.0%");
  assert.equal(f.pctText(0.0004, 1), "0.1% 미만"); // 0.04% → 0.0으로 반올림
  assert.equal(f.pctText(0.0007, 1), "0.1%"); // fmtPct라면 「0.1% 미만」 — 다른 규칙이다
  assert.equal(f.pctText(0.00004, 2), "0.01% 미만");
  assert.equal(f.pctText(0.0333, 2), "3.33%");
  assert.equal(f.pctText(1, 2), "100.00%");
});
test("pair digits", () => {
  assert.deepEqual(f.pctPair(0.05, 0.05, 1), { actual: "5.0%", threshold: "5.0%", tiny: false, digits: 1 });
  assert.deepEqual(f.pctPair(0.0333, 0.01, 2), { actual: "3.33%", threshold: "1.00%", tiny: false, digits: 2 });
  assert.deepEqual(f.pctPair(0.05004, 0.05, 1), { actual: "5.004%", threshold: "5.000%", tiny: false, digits: 3 });
  assert.deepEqual(f.pctPair(0.050000004, 0.05, 1), { actual: "5.0%", threshold: "5.0%", tiny: true, digits: 1 });
  assert.deepEqual(f.rpsPair(99.96, 100), { actual: "99.96건/초", threshold: "100.00건/초", tiny: false, digits: 2 });
  assert.deepEqual(f.rpsPair(1234.5, 100000), { actual: "1,234.5건/초", threshold: "100,000.0건/초", tiny: false, digits: 1 });
});
test("criterionPair", () => {
  assert.deepEqual(f.criterionPair("p95_ms", 43.2104, 1), { actual: "43.21ms", threshold: "1ms", tiny: false, digits: null });
  assert.deepEqual(f.criterionPair("p95_ms", 1.0004, 1), { actual: "1ms", threshold: "1ms", tiny: true, digits: null });
  assert.deepEqual(f.criterionPair("max_ms", 60000, 1, true), { actual: "≥ 60,000ms", threshold: "1ms", tiny: false, digits: null });
  assert.deepEqual(f.criterionPair("5xx_count", 1234, 0), { actual: "1,234건", threshold: "0건", tiny: false, digits: null });
  assert.deepEqual(f.criterionPair("error_rate", 0.0333, 0.01), { actual: "3.33%", threshold: "1.00%", tiny: false, digits: 2 });
  assert.deepEqual(f.criterionPair("rps", 99.96, 100), f.rpsPair(99.96, 100));
  assert.deepEqual(f.criterionPair("whatever", 3, 4), { actual: "3", threshold: "4", tiny: false, digits: null });
});
test("pair_regressions", () => {
  assert.notEqual(f.pctPair(0.0333, 0.01, 2).actual, "3.3%");
  assert.notEqual(f.pctPair(0.05004, 0.05, 1).actual, "5.00%");
  assert.equal(f.pctPair(0.050000004, 0.05, 1).tiny, true);
});
