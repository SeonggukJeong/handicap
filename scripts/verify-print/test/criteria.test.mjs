import test from "node:test";
import assert from "node:assert/strict";
import {
  CARD_METRICS,
  splitVerdict,
  criterionName,
  rowName,
  rowTexts,
  configuredCount,
  stepLimit,
  baseDigits,
  notePair,
} from "../src/criteria.mjs";
import { criterionPair } from "../src/format.mjs";

const row = (metric, direction, threshold, actual, passed, extra = {}) => ({
  metric,
  direction,
  threshold,
  actual,
  passed,
  ...extra,
});

test("CARD_METRICS maps the four kpi labels to their metrics", () => {
  assert.deepEqual(CARD_METRICS, {
    처리량: "rps",
    "평균 응답 시간": "mean_ms",
    "95% 응답 시간": "p95_ms",
    오류율: "error_rate",
  });
});

test("splitVerdict: the first untargeted row of a metric is the card's, the rest keep order in others", () => {
  const fixed = row("p95_ms", "max", 100, 90, true);
  const pct95 = row("p95_ms", "max", 200, 90, true); // 임의 백분위 95와 같은 이름
  const stepRow = row("p95_ms", "max", 50, 40, true, { target: "c" });
  const p90 = row("p90_ms", "max", 100, 90, true);
  const { cards, others } = splitVerdict([p90, fixed, stepRow, pct95]);
  assert.equal(cards.size, 1);
  assert.equal(cards.get("95% 응답 시간"), fixed);
  assert.deepEqual(others, [p90, stepRow, pct95]);
});

test("splitVerdict: a step row alone never takes a card", () => {
  const stepRow = row("error_rate", "max", 0.5, 0, true, { target: "a" });
  const { cards, others } = splitVerdict([stepRow]);
  assert.equal(cards.size, 0);
  assert.deepEqual(others, [stepRow]);
});

test("criterionName: fixed names, percentile numbers, then the metric itself", () => {
  assert.equal(criterionName("p95_ms"), "95% 응답 시간");
  assert.equal(criterionName("5xx_count"), "5xx 응답 수");
  assert.equal(criterionName("min_window_rps"), "가장 낮은 1초 처리량");
  assert.equal(criterionName("p90_ms"), "90% 응답 시간");
  assert.equal(criterionName("p99.9_ms"), "99.9% 응답 시간");
  assert.equal(criterionName("weird"), "weird");
  assert.equal(criterionName("constructor"), "constructor");
});

test("rowName: step rows read `단계 · 기준`", () => {
  const names = (id) => ({ c: "c", s1: "로그인 'x' (외 3개)" })[id] ?? id;
  assert.equal(rowName(row("p95_ms", "max", 1, 1, true), names), "95% 응답 시간");
  assert.equal(rowName(row("p95_ms", "max", 1, 1, true, { target: "c" }), names), "c · 95% 응답 시간");
  assert.equal(rowName(row("error_rate", "max", 1, 0, true, { target: "s1" }), names), "로그인 'x' (외 3개) · 오류율");
  assert.equal(rowName(row("error_rate", "max", 1, 0, true, { target: "zz" }), names), "zz · 오류율");
});

test("rowTexts: pass, fail, no_sample, capped and tiny rows as text", () => {
  const id = (s) => s;
  assert.deepEqual(rowTexts(row("p95_ms", "max", 5000, 42, true), id), {
    name: "95% 응답 시간",
    target: "5,000ms 이하",
    actual: "42ms",
    judgement: "● 달성",
  });
  assert.deepEqual(rowTexts(row("error_rate", "max", 0.01, 0.0333333333, false), id), {
    name: "오류율",
    target: "1.00% 이하",
    actual: "3.33%",
    judgement: "✕ 미달",
  });
  assert.deepEqual(rowTexts(row("rps", "min", 100000, 207.30503, false), id), {
    name: "처리량",
    target: "100,000.0건/초 이상",
    actual: "207.3건/초",
    judgement: "✕ 미달",
  });
  assert.deepEqual(rowTexts(row("p95_ms", "max", 100, 0, false, { no_sample: true }), id), {
    name: "95% 응답 시간",
    target: "100ms 이하",
    actual: "통과한 요청 없음",
    judgement: "✕ 미달",
  });
  assert.deepEqual(rowTexts(row("p99_ms", "max", 1000, 60000, false, { capped: true }), id), {
    name: "99% 응답 시간",
    target: "1,000ms 이하",
    actual: "≥ 60,000ms",
    judgement: "✕ 미달",
  });
  assert.deepEqual(rowTexts(row("p95_ms", "max", 100.0004, 100, true), id), {
    name: "95% 응답 시간",
    target: "100ms 이하",
    actual: "100ms (기준과 차이가 아주 작음)",
    judgement: "● 달성",
  });
  assert.deepEqual(rowTexts(row("5xx_count", "max", 0, 21, false, { target: "a" }), id), {
    name: "a · 5xx 응답 수",
    target: "0건 이하",
    actual: "21건",
    judgement: "✕ 미달",
  });
});

const CRIT_FAIL = {
  max_error_rate: 0.01,
  max_p95_ms: 1,
  max_mean_ms: 5000,
  min_rps: 100000,
  max_p50_ms: 5000,
  max_p99_ms: 1,
  max_max_ms: 1,
  max_percentiles_ms: [{ percentile: 90, max_ms: 1 }],
  max_4xx_count: 0,
  max_5xx_count: 0,
  step_criteria: [
    { metric: "p95_ms", op: "max", threshold: 1, target: "c" },
    { metric: "error_rate", op: "max", threshold: 0.5, target: "a" },
  ],
};

test("configuredCount: crit_fail's criteria are 12, a warm-up alone is 0", () => {
  assert.equal(configuredCount(CRIT_FAIL), 12);
  assert.equal(configuredCount({ rps_warmup_seconds: 5 }), 0);
  assert.equal(configuredCount({ max_error_rate: 0, max_percentiles_ms: [] }), 1);
  assert.equal(configuredCount(null), 0);
  assert.equal(configuredCount(undefined), 0);
});

test("configuredCount: each of the server's twelve single-value criteria fields counts as one", () => {
  // crates/controller/src/store/runs.rs `Criteria`의 기준 칸(Option 값 하나짜리)을 손으로 옮겨 적었다.
  const fields = [
    "max_p50_ms",
    "max_p95_ms",
    "max_p99_ms",
    "max_error_rate",
    "min_rps",
    "max_4xx_rate",
    "max_5xx_rate",
    "max_4xx_count",
    "max_5xx_count",
    "min_window_rps",
    "max_mean_ms",
    "max_max_ms",
  ];
  assert.equal(new Set(fields).size, 12);
  for (const f of fields) assert.equal(configuredCount({ [f]: 0 }), 1, f);
  assert.equal(configuredCount(Object.fromEntries(fields.map((f) => [f, 0]))), 12);
  // 경고 전용 칸은 기준이 아니다
  assert.equal(configuredCount({ rps_warmup_seconds: 5 }), 0);
});

test("stepLimit: smallest max step criterion, else the run criterion, else null", () => {
  const c = {
    max_p95_ms: 900,
    max_error_rate: 0.2,
    step_criteria: [
      { metric: "p95_ms", op: "max", threshold: 300, target: "c" },
      { metric: "p95_ms", op: "max", threshold: 200, target: "c" },
      { metric: "p95_ms", op: "min", threshold: 1, target: "c" },
      { metric: "p95_ms", op: "max", threshold: 50, target: "a" },
    ],
  };
  assert.equal(stepLimit(c, "c", "p95_ms"), 200);
  assert.equal(stepLimit(c, "b", "p95_ms"), 900);
  assert.equal(stepLimit(c, "b", "error_rate"), 0.2);
  assert.equal(stepLimit(c, "b", "mean_ms"), null);
  assert.equal(stepLimit({ step_criteria: [] }, "b", "p95_ms"), null);
  assert.equal(stepLimit(null, "b", "p95_ms"), null);
});

test("baseDigits and notePair name the display branches", () => {
  assert.equal(baseDigits("error_rate"), 2);
  assert.equal(baseDigits("rps"), 1);
  assert.equal(baseDigits("min_window_rps"), 1);
  assert.equal(baseDigits("p95_ms"), null);

  const seen = new Set();
  const r = row("error_rate", "max", 0.0100001, 0.01, true);
  notePair(criterionPair(r.metric, r.actual, r.threshold), baseDigits(r.metric), r, seen);
  assert.deepEqual([...seen], ["판정 쌍 자릿수 늘림"]);

  const seen2 = new Set();
  const t = row("p95_ms", "max", 100.0004, 100, true);
  notePair(criterionPair(t.metric, t.actual, t.threshold), null, t, seen2);
  assert.deepEqual([...seen2], ["판정 쌍 꼬리 표시"]);

  const seen3 = new Set();
  const c = row("p99_ms", "max", 1000, 60000, false, { capped: true, no_sample: true });
  notePair(criterionPair(c.metric, c.actual, c.threshold, true), null, c, seen3);
  assert.deepEqual([...seen3].sort(), ["잘린 기준 줄", "표본 없는 기준 줄"]);

  const seen4 = new Set();
  const plain = row("rps", "min", 1, 207.30503, true);
  notePair(criterionPair(plain.metric, plain.actual, plain.threshold), 1, plain, seen4);
  assert.equal(seen4.size, 0);
});
