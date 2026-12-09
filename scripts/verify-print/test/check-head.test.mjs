import test from "node:test";
import assert from "node:assert/strict";
import { W } from "../src/words.mjs";
import * as f from "../src/format.mjs";
import { checkIdent, checkBasisOther, checkKpis, checkNoCriteriaBox } from "../src/check-head.mjs";
import { reportSteps, reportSteady, screenSteps } from "./fixtures.mjs";

const RUN = "01M9DPMZ4M30YGTH0ETJD5C52E";
const otherLineText = (label, rps, p95, pct) => W.otherLine(label, rps, p95, pct);

test("fixture screen words equal the W words", () => {
  const s = screenSteps();
  assert.deepEqual(s.kpis.map((k) => k.label), [W.kpiRps, W.kpiMean, W.kpiP95, W.kpiErr]);
  assert.deepEqual(s.kpis.map((k) => k.explain), [W.kpiRpsExplain, W.kpiMeanExplain, W.kpiP95Explain, W.kpiErrExplain("21", "630")]);
  assert.equal(s.vbox.big, W.noCriteria);
  assert.ok(s.kpis.every((k) => k.target === W.kpiNoTarget));
  assert.deepEqual(s.steps.headers, [W.colCount, W.colP95, W.class2xx, "500", W.colStatus]);
  assert.equal(s.steps.rows[2].cells[4], W.statusHasErrors);
  assert.equal(s.steps.rows[0].cells[4], W.statusOk);
  assert.deepEqual(s.steps.rows[2].smalls[4], [W.errorSmall("10.0%")]);
});
test("ident matches last six of run id", () => {
  const b = checkIdent({ ...screenSteps(), ident: "#D5C52E" }, RUN);
  assert.equal(b.cells, 1);
  assert.equal(b.bad.length, 0);
  assert.equal(checkIdent({ ...screenSteps(), ident: "#AAAAAA" }, RUN).bad.length, 1);
  assert.equal(checkIdent({ ...screenSteps(), ident: null }, RUN).bad.length, 1);
});
test("ident accepts the labelled form", () => {
  assert.equal(checkIdent({ ...screenSteps(), ident: '#D5C52E · "야간"' }, RUN).bad.length, 0);
  assert.equal(checkIdent({ ...screenSteps(), ident: "#D5C52EX" }, RUN).bad.length, 1);
});
test("kpis: five cells from summary", () => {
  const b = checkKpis(screenSteps(), reportSteps(), new Set());
  assert.equal(b.cells, 5);
  assert.deepEqual(b.bad, []);
});
test("kpis: one wrong value is one bad cell", () => {
  const s = screenSteps();
  s.kpis[2].value = "0.05초";
  const b = checkKpis(s, reportSteps(), new Set());
  assert.equal(b.bad.length, 1);
  assert.equal(b.bad[0].expected, W.secUnit("0.04"));
});
test("kpis: wrong error explanation is one bad cell", () => {
  const s = screenSteps();
  s.kpis[3].explain = W.kpiErrExplain("20", "630");
  const b = checkKpis(s, reportSteps(), new Set());
  assert.equal(b.bad.length, 1);
  assert.equal(b.bad[0].where, `${W.kpiErr} 풀이`);
});
test("kpis: missing card is bad", () => {
  const s = screenSteps();
  s.kpis.pop();
  const b = checkKpis(s, reportSteps(), new Set());
  assert.equal(b.cells, 5);
  assert.equal(b.bad.length, 2);
});
test("kpis: capped mean records the 이상 branch", () => {
  const r = reportSteps();
  r.summary.stats.capped = true;
  const s = screenSteps();
  s.kpis.find((k) => k.label === W.kpiMean).value = f.fmtMeanMs(r.summary.mean_ms, true);
  const seen = new Set();
  assert.deepEqual(checkKpis(s, r, seen).bad, []);
  assert.ok(seen.has("평균 「이상」"));
});
test("kpis: edge branches are recorded in seen", () => {
  const r = reportSteps();
  r.summary.mean_ms = 0.4;
  r.summary.p95_ms = 59950;
  r.summary.errors = 0;
  const s = screenSteps();
  s.kpis[1].value = W.msUnderOne;
  s.kpis[2].value = W.secUnit("59.9");
  s.kpis[3].value = "0.0%";
  s.kpis[3].explain = W.kpiErrExplain("0", "630");
  const seen = new Set();
  assert.deepEqual(checkKpis(s, r, seen).bad, []);
  assert.ok(seen.has("1ms 미만") && seen.has("59.9초"));
  r.summary.p95_ms = 60000;
  r.summary.count = 5000;
  r.summary.errors = 1;
  s.kpis[2].value = W.capSec;
  s.kpis[3].value = W.pctUnderTenth;
  s.kpis[3].explain = W.kpiErrExplain("1", "5,000");
  assert.deepEqual(checkKpis(s, r, seen).bad, []);
  assert.ok(seen.has("60초 이상") && seen.has("0.1% 미만"));
});
test("hasSample", () => {
  assert.equal(f.hasSample("passed", { count: 5, errors: 5, notSent: 0 }), false);
  assert.equal(f.hasSample("passed", { count: 5, errors: 4, notSent: 0 }), true);
  assert.equal(f.hasSample("failed", { count: 5, errors: 2, notSent: 2 }), false);
  assert.equal(f.hasSample("failed", { count: 5, errors: 3, notSent: 2 }), true);
  assert.equal(f.hasSample("all", { count: 5, errors: 5, notSent: 5 }), false);
  assert.equal(f.hasSample("all", { count: 5, errors: 5, notSent: 4 }), true);
});
test("kpis: no sample means dashes for mean and p95", () => {
  const r = reportSteps();
  r.summary.errors = r.summary.count;
  const s = screenSteps();
  const b = checkKpis(s, r, new Set());
  assert.equal(b.bad.filter((x) => x.expected === W.dash).length, 2);
  s.kpis[1].value = W.dash;
  s.kpis[2].value = W.dash;
  assert.deepEqual(
    checkKpis(s, r, new Set()).bad.map((x) => x.where),
    [`${W.kpiErr} 값`, `${W.kpiErr} 풀이`],
  );
});
test("basis-other: absent block requires absent line", () => {
  const b = checkBasisOther(screenSteps(), reportSteps(), new Set());
  assert.deepEqual(b.bad, []);
  assert.equal(b.cells, 1);
  assert.equal(checkBasisOther({ ...screenSteps(), basisOther: "x" }, reportSteps(), new Set()).bad.length, 1);
});
test("basis-other: values from basis.other, dash rule both ways", () => {
  const r = reportSteady();
  const line = otherLineText(W.basisWhole, "182.2", "45 ms", "33.4%");
  const seen = new Set();
  const ok = checkBasisOther({ ...screenSteps(), basisOther: line }, r, seen);
  assert.deepEqual(ok.bad, []);
  assert.equal(ok.cells, 3);
  assert.ok(seen.has("다른 기준 줄"));
  const dead = structuredClone(r);
  dead.basis.other.error_rate = 1;
  const seenDead = new Set();
  assert.equal(checkBasisOther({ ...screenSteps(), basisOther: line }, dead, seenDead).bad.length >= 1, true);
  assert.ok(seenDead.has("다른 기준 줄 값 없음"));
  const deadLine = otherLineText(W.basisWhole, "182.2", null, "100.0%");
  assert.deepEqual(checkBasisOther({ ...screenSteps(), basisOther: deadLine }, dead, new Set()).bad, []);
  assert.equal(checkBasisOther({ ...screenSteps(), basisOther: deadLine }, r, new Set()).bad.length, 2);
});
test("basis-other: dash only for the passed sample", () => {
  const r = reportSteady();
  r.sample.selected = "all";
  r.basis.other.count = 0;
  const line = otherLineText(W.basisWhole, "182.2", "45 ms", "33.4%");
  assert.deepEqual(checkBasisOther({ ...screenSteps(), basisOther: line }, r, new Set()).bad, []);
});
test("basis-other: tiny error rate records the 0.1% branch; wrong label is bad", () => {
  const r = reportSteady();
  r.basis.other.error_rate = 0.0004;
  const seen = new Set();
  const line = otherLineText(W.basisSteady, "182.2", "45 ms", "<0.1%");
  const b = checkBasisOther({ ...screenSteps(), basisOther: line }, r, seen);
  assert.ok(seen.has("0.1% 미만"));
  assert.equal(b.bad.length, 1);
  assert.equal(b.bad[0].where, "다른 기준 줄 이름");
});
test("basis-other: unparsable line is one bad line", () => {
  const b = checkBasisOther({ ...screenSteps(), basisOther: "참고 없음" }, reportSteady(), new Set());
  assert.equal(b.bad.length, 1);
  assert.equal(b.cells, 3);
});
test("no-criteria box: 기준 미설정 + four 목표 없음", () => {
  const ok = checkNoCriteriaBox(screenSteps());
  assert.equal(ok.cells, 5);
  assert.deepEqual(ok.bad, []);
  const s = screenSteps();
  s.kpis[0].target = "목표 100 건/초 이상 충족";
  assert.equal(checkNoCriteriaBox(s).bad.length, 1);
  assert.equal(checkNoCriteriaBox({ ...screenSteps(), vbox: null }).bad.length, 1);
});
