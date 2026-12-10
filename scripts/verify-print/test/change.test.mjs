import test from "node:test";
import assert from "node:assert/strict";
import { classify, cutDirection, pairTexts, metricRows, headline, topRow, changeLead } from "../src/change.mjs";

/** 리포트 한 쪽을 손으로 만든다. stats의 _us 값 = ms × 1000. */
function rep({
  count = 1000,
  errors = 0,
  rps = 100,
  p99 = 10,
  p95 = 10,
  p90 = 10,
  mean = 10,
  max = 10,
  capped = false,
  noStats = false,
  sample,
} = {}) {
  const summary = { count, errors, rps, mean_ms: mean, p95_ms: p95, p99_ms: p99 };
  if (!noStats) {
    summary.stats = {
      mean_us: mean * 1000,
      p90_us: p90 * 1000,
      p95_us: p95 * 1000,
      p99_us: p99 * 1000,
      max_us: max * 1000,
      capped,
    };
  }
  const report = { summary, steps: [] };
  if (sample) report.sample = { default: sample };
  return report;
}

const byKey = (rows, key) => rows.find((r) => r.key === key);

test("classify_boundaries", () => {
  // 하한 5ms: 차이가 하한보다 작으면 비슷
  assert.equal(classify("lower", 10, 14.999, 5), "similar");
  assert.equal(classify("lower", 10, 15, 5), "worse");
  assert.equal(classify("lower", 10, 15.001, 5), "worse");
  // 5% 이내는 비슷(경계 포함)
  assert.equal(classify("lower", 1000, 1049, 5), "similar");
  assert.equal(classify("lower", 1000, 1050, 5), "similar");
  assert.equal(classify("lower", 1000, 1051, 5), "worse");
  assert.equal(classify("lower", 100, 104.9, 5), "similar"); // 차이가 하한보다 작다
  assert.equal(classify("lower", 100, 105, 5), "similar"); // 꼭 5%
  assert.equal(classify("lower", 100, 105.1, 5), "worse");
  // 오류율 하한 0.0005
  assert.equal(classify("lower", 0.001, 0.0014, 0.0005), "similar");
  assert.equal(classify("lower", 0.001, 0.0015, 0.0005), "worse");
  assert.equal(classify("lower", 0.001, 0.0016, 0.0005), "worse");
  // 이전 0: 비율 규칙이 없다
  assert.equal(classify("lower", 0, 0.02, 0.0005), "worse");
  assert.equal(classify("lower", 20, 5, 5), "better");
  assert.equal(classify("higher", 100, 120, 0), "better");
  assert.equal(classify("higher", 100, 80, 0), "worse");
  assert.equal(classify("neutral", 100, 120, 0), "up");
  assert.equal(classify("neutral", 100, 104, 0), "similar");
  assert.equal(classify("lower", 7, 7, 5), "similar");
});

test("cut_direction", () => {
  assert.equal(cutDirection(10, 60000, false, true), "worse");
  assert.equal(cutDirection(60000, 10, true, false), "better");
  assert.equal(cutDirection(60000, 60000, true, true), null);
  assert.equal(cutDirection(70000, 60000, false, true), null); // 잘린 이후가 이전보다 작다 — 모름
});

test("pair_texts_digits", () => {
  assert.deepEqual(pairTexts("ms", 96, 104, true), { b: "96ms", a: "104ms" }); // 기본 글자는 둘 다 0.10초
  assert.deepEqual(pairTexts("ms", 96, 104, false), { b: "0.10초", a: "0.10초" });
  assert.deepEqual(pairTexts("pct", 0.0106, 0.0114, true), { b: "1.06%", a: "1.14%" }); // 기본 글자는 둘 다 1.1%
  assert.deepEqual(pairTexts("pct", 0, 0.1, true), { b: "0.0%", a: "10.0%" });
  assert.deepEqual(pairTexts("count", 1234, 1234, false), { b: "1,234", a: "1,234" });
});

test("metric_rows_slower_with_new_errors", () => {
  const rows = metricRows(
    rep({ count: 1000, errors: 0, rps: 100, p99: 20, p95: 20, p90: 20, mean: 12, max: 20 }),
    rep({ count: 500, errors: 50, rps: 50, p99: 40, p95: 40, p90: 40, mean: 27, max: 40 }),
  );
  assert.deepEqual(
    rows.map((r) => r.key),
    ["error_rate", "p99_ms", "p95_ms", "p90_ms", "mean_ms", "max_ms", "rps", "count"],
  );
  const err = byKey(rows, "error_rate");
  assert.equal(err.beforeText, "0.0%");
  assert.equal(err.afterText, "10.0%");
  assert.equal(err.cls, "worse");
  assert.equal(err.lead, "▲ 새로 생김");
  assert.equal(err.word, "나빠짐");
  assert.equal(err.isNew, true);
  const p95 = byKey(rows, "p95_ms");
  assert.equal(p95.beforeText, "0.02초");
  assert.equal(p95.afterText, "0.04초");
  assert.equal(p95.cls, "worse");
  assert.equal(p95.lead, "▲ 100% 증가");
  const mean = byKey(rows, "mean_ms");
  assert.equal(mean.beforeText, "0.01초");
  assert.equal(mean.afterText, "0.03초");
  assert.equal(mean.lead, "▲ 125% 증가");
  const rps = byKey(rows, "rps");
  assert.equal(rps.beforeText, "100건/초");
  assert.equal(rps.afterText, "50건/초");
  assert.equal(rps.cls, "worse");
  assert.equal(rps.lead, "▼ 50% 감소");
  assert.equal(rps.word, "나빠짐");
  const count = byKey(rows, "count");
  assert.equal(count.beforeText, "1,000");
  assert.equal(count.afterText, "500");
  assert.equal(count.cls, "down");
  assert.equal(count.lead, "▼ 50% 감소");
  assert.equal(count.word, "줄어듦");
  assert.deepEqual(headline(rows), { answer: "worsened", total: 5, better: 0, similar: 0, worse: 5 });
  assert.equal(topRow(rows, "worse").key, "error_rate");
});

test("metric_rows_similar", () => {
  const rows = metricRows(rep(), rep());
  for (const r of rows) {
    assert.equal(r.cls, "similar", r.key);
    assert.equal(r.lead, "= ±5% 이내", r.key);
    assert.equal(r.word, "비슷", r.key);
  }
  assert.deepEqual(headline(rows), { answer: "similar", total: 5, better: 0, similar: 5, worse: 0 });
});

test("metric_rows_small_diff", () => {
  const rows = metricRows(rep({ p95: 2 }), rep({ p95: 4 }));
  const p95 = byKey(rows, "p95_ms");
  assert.equal(p95.cls, "similar");
  assert.equal(p95.lead, "= 차이 작음");
});

test("metric_rows_faster", () => {
  const rows = metricRows(rep({ p95: 40 }), rep({ p95: 20 }));
  const p95 = byKey(rows, "p95_ms");
  assert.equal(p95.cls, "better");
  assert.equal(p95.lead, "▼ 50% 단축");
  assert.equal(p95.word, "좋아짐");
});

test("metric_rows_no_passed_side", () => {
  const rows = metricRows(rep({ sample: "passed" }), rep({ count: 100, errors: 100, sample: "passed" }));
  for (const key of ["p99_ms", "p95_ms", "p90_ms", "mean_ms", "max_ms"]) {
    const r = byKey(rows, key);
    assert.notEqual(r.beforeText, "–", key);
    assert.equal(r.afterText, "–", key);
    assert.equal(r.cls, "none", key);
    assert.equal(r.lead, "–", key);
    assert.equal(r.word, "–", key);
  }
  assert.equal(byKey(rows, "error_rate").afterText, "100.0%");
  assert.equal(headline(rows).total, 2);
});

test("metric_rows_no_stats", () => {
  const rows = metricRows(
    rep({ noStats: true, p99: 60, p95: 40, mean: 100 }),
    rep({ noStats: true, p99: 30, p95: 20, mean: 50 }),
  );
  for (const key of ["p90_ms", "max_ms"]) {
    const r = byKey(rows, key);
    assert.equal(r.beforeText, "–", key);
    assert.equal(r.afterText, "–", key);
    assert.equal(r.cls, "none", key);
  }
  const p95 = byKey(rows, "p95_ms");
  assert.equal(p95.beforeText, "0.04초");
  assert.equal(p95.afterText, "0.02초");
  assert.equal(p95.lead, "▼ 50% 단축");
  // 통계 칸이 없으면 99%·평균도 정수 ms 칸을 읽는다
  const p99 = byKey(rows, "p99_ms");
  assert.equal(p99.beforeText, "0.06초");
  assert.equal(p99.afterText, "0.03초");
  assert.equal(p99.cls, "better");
  const mean = byKey(rows, "mean_ms");
  assert.equal(mean.beforeText, "0.10초");
  assert.equal(mean.afterText, "0.05초");
  assert.equal(mean.cls, "better");
});

test("metric_rows_extended_flag", () => {
  // 기본 글자가 같아 자릿수를 늘린 줄만 extended
  const rows = metricRows(rep({ count: 1_000_000, errors: 100 }), rep({ count: 1_000_000, errors: 700 }));
  const err = byKey(rows, "error_rate");
  assert.equal(err.beforeText, "0.01%");
  assert.equal(err.afterText, "0.07%");
  assert.equal(err.extended, true);
  assert.equal(byKey(rows, "rps").extended, false);
  const plain = metricRows(rep(), rep({ errors: 25 }));
  assert.equal(byKey(plain, "error_rate").extended, false);
});

test("metric_rows_cut_after", () => {
  const rows = metricRows(rep(), rep({ max: 60000, capped: true, mean: 30000 }));
  const max = byKey(rows, "max_ms");
  assert.equal(max.lead, "▲ 변화율 계산 불가");
  assert.equal(max.cls, "worse");
  assert.equal(max.pct, null);
  const mean = byKey(rows, "mean_ms");
  assert.equal(mean.afterText, "30.0초 이상");
  assert.equal(mean.lead, "▲ 변화율 계산 불가");
});

test("metric_rows_cut_both", () => {
  const rows = metricRows(rep({ max: 60000 }), rep({ max: 60000 }));
  const max = byKey(rows, "max_ms");
  assert.equal(max.cls, "none");
  assert.equal(max.lead, "–");
});

test("top_row_null_pct_is_zero", () => {
  const rows = [
    { key: "mean_ms", major: true, cls: "worse", isNew: false, pct: null },
    { key: "rps", major: true, cls: "worse", isNew: false, pct: 0.2 },
  ];
  assert.equal(topRow(rows, "worse").key, "rps");
});

test("headline_mixed", () => {
  const rows = [
    { key: "p95_ms", major: true, cls: "better", isNew: false, pct: 0.5 },
    { key: "rps", major: true, cls: "worse", isNew: false, pct: 0.5 },
  ];
  assert.equal(headline(rows).answer, "mixed");
});

test("headline_signal_good_only", () => {
  const rows = metricRows(rep(), rep());
  assert.deepEqual(headline(rows, "good"), { answer: "improved", total: 5, better: 0, similar: 5, worse: 0 });
});

test("headline_signal_bad_only", () => {
  const rows = metricRows(rep(), rep());
  assert.deepEqual(headline(rows, "bad"), { answer: "worsened", total: 5, better: 0, similar: 5, worse: 0 });
});

test("headline_signal_makes_mixed", () => {
  const rows = metricRows(rep({ p95: 40 }), rep({ p95: 20 }));
  assert.equal(headline(rows).worse, 0);
  assert.ok(headline(rows).better >= 1);
  assert.equal(headline(rows, "bad").answer, "mixed");
  assert.equal(headline(rows, "bad").worse, 0);
});

test("headline_signal_null_unchanged", () => {
  const rows = metricRows(rep({ p95: 40 }), rep({ p95: 20 }));
  assert.deepEqual(headline(rows), headline(rows, null));
});

test("under_one_text", () => {
  assert.equal(changeLead("ms", "worse", { pct: 0.004, isNew: false, before: 100, after: 100.4 }), "▲ 1% 미만 증가");
  assert.equal(changeLead("ms", "worse", { pct: 0.005, isNew: false, before: 100, after: 100.5 }), "▲ 1% 증가");
});
