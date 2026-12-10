import test from "node:test";
import assert from "node:assert/strict";
import { checkCmpDumbbell, checkCmpErrors, checkCmpSpeed } from "../src/check-compare-tables.mjs";
import { pairSlow, screenSlow, pairCrit, screenCrit, side, stepOf, yamlOf, dbRow, errRow, BEFORE_ID, AFTER_ID } from "./fixtures-compare.mjs";

const OUT_OF_SCOPE = "이 검사의 범위 밖(간단하지 않은 쌍)";
const DASH = "–";
const ROW_CELLS = 7; // 이름·덧말·값·낱말·기준 넘나듦·칸 수·값 칸의 줄 수
const DB_FIXED = 2; // 머리글·줄 수

const clone = (x) => structuredClone(x);
const db = (screen, pair, seen = new Set()) => checkCmpDumbbell(screen, pair, "p95", seen);
const dbm = (screen, pair, seen = new Set()) => checkCmpDumbbell(screen, pair, "mean", seen);
const err = (screen, pair, seen = new Set()) => checkCmpErrors(screen, pair, seen);
const speed = (screen, pair, seen = new Set()) => checkCmpSpeed(screen, pair, seen);

/** 단계 이름이 id인 시나리오와 그 id의 리포트 줄로 쌍을 만든다. */
function pairOf(beforeSteps, afterSteps, ids = {}) {
  const make = (id, steps, yamlIds, started) =>
    side(id, {
      run: { started_at: started, created_at: started - 100 },
      report: { scenario_yaml: yamlOf(yamlIds ?? steps.map((s) => s.step_id)), steps },
    });
  return {
    before: make(BEFORE_ID, beforeSteps, ids.before, 1000),
    after: make(AFTER_ID, afterSteps, ids.after, 2000),
  };
}

const failed = (id, count = 100) => stepOf(id, count, 5, { error_count: count, status_counts: { 500: count } });

// ── 덤벨 표 ──────────────────────────────────────────────────────────────

test("db_matches", () => {
  const seen = new Set();
  const b = db(screenSlow(), pairSlow(), seen);
  assert.equal(b.name, "단계별 95% 응답 시간 표");
  assert.deepEqual(b.bad, []);
  assert.equal(b.cells, 2 * ROW_CELLS + DB_FIXED);
  assert.ok(seen.has("비교: 덤벨 백분율"));
});

test("dbm_matches", () => {
  const b = dbm(screenSlow(), pairSlow());
  assert.equal(b.name, "단계별 평균 응답 시간 표");
  assert.deepEqual(b.bad, []);
  assert.equal(b.cells, 2 * ROW_CELLS + DB_FIXED);
});

test("db_sides_swapped", () => {
  const s = screenSlow();
  s.db.rows = [dbRow("① a", "0.02초 → 5ms (−75%)", "빨라짐"), dbRow("② b", "0.04초 → 0.02초 (−50%)", "빨라짐")];
  const b = db(s, pairSlow());
  assert.equal(b.bad.length, 4);
  assert.deepEqual(db(screenSlow(), pairSlow()).bad, []);
});

test("db_pct_wrong", () => {
  const s = screenSlow();
  s.db.rows[0].value = "5ms → 0.02초 (+199%)";
  const b = db(s, pairSlow());
  assert.equal(b.bad.length, 1);
  assert.match(b.bad[0].where, /① a|a 값|값/u);
});

test("db_word_wrong", () => {
  const s = screenSlow();
  s.db.rows[1].words = "빨라짐";
  assert.equal(db(s, pairSlow()).bad.length, 1);
});

test("db_row_missing", () => {
  const s = screenSlow();
  s.db.rows.pop();
  const b = db(s, pairSlow());
  assert.ok(b.bad.length >= 1);
  assert.equal(b.cells, 2 * ROW_CELLS + DB_FIXED);
});

test("db_extra_row", () => {
  const s = screenSlow();
  s.db.rows.push(dbRow("③ c", "5ms → 6ms", "= 비슷"));
  const b = db(s, pairSlow());
  assert.ok(b.bad.length >= 1);
  assert.ok(b.bad.some((x) => x.shown === "③ c" || x.where.includes("c")));
});

test("db_section_missing", () => {
  const s = screenSlow();
  s.db = null;
  const b = db(s, pairSlow());
  assert.equal(b.bad.length, 1);
  assert.equal(b.cells, 1);
  const m = screenSlow();
  m.dbm = null;
  assert.equal(dbm(m, pairSlow()).bad.length, 1);
});

test("db_no_steps_no_section", () => {
  const pair = pairOf([], [], { before: [], after: [] });
  const s = screenSlow();
  s.db = null;
  s.dbm = null;
  const b = db(s, pair);
  assert.deepEqual(b.bad, []);
  assert.equal(b.cells, 1);
  assert.deepEqual(dbm(s, pair).bad, []);
  const withSection = screenSlow();
  assert.equal(db(withSection, pair).bad.length, 1);
});

test("db_missing_side", () => {
  const seen = new Set();
  const pair = pairOf([stepOf("a", 250, 5), stepOf("b", 250, 20)], [stepOf("a", 250, 15), stepOf("c", 250, 40)]);
  const s = screenSlow();
  s.db.rows = [
    dbRow("① a", "5ms → 0.02초 (+200%)", "느려짐"),
    dbRow("② c", "– → 0.04초", "", "(이전 측정에 없음)"),
    dbRow("b", "0.02초 → –", "", "(이후 측정에 없음)"),
  ];
  const b = db(s, pair, seen);
  assert.deepEqual(b.bad, []);
  assert.equal(b.cells, 3 * ROW_CELLS + DB_FIXED);
  assert.ok(seen.has("비교: 한쪽에만 있는 단계(이후에 없음)"));
  assert.ok(seen.has("비교: 한쪽에만 있는 단계(이전에 없음)"));
  assert.ok(seen.has("비교: 덤벨 값 없음"));
  // 「–」를 0으로 읽거나 덧말을 빼면 어긋난다
  const zero = clone(s);
  zero.db.rows[2].value = "0.02초 → 0ms";
  assert.equal(db(zero, pair).bad.length, 1);
  const noNote = clone(s);
  noNote.db.rows[1].note = null;
  assert.equal(db(noNote, pair).bad.length, 1);
  const numbered = clone(s);
  numbered.db.rows[2].name = "② b";
  assert.deepEqual(db(numbered, pair).bad, []); // 번호 글자는 떼고 맞댄다
});

test("db_similar_no_pct", () => {
  const pair = pairSlow();
  pair.after.report.steps = [stepOf("a", 250, 15), stepOf("b", 250, 20.5)];
  const s = screenSlow();
  s.db.rows[1] = dbRow("② b", "0.02초 → 0.02초", "= 비슷");
  assert.deepEqual(db(s, pair).bad, []);
  s.db.rows[1] = dbRow("② b", "0.02초 → 0.02초 (+3%)", "= 비슷");
  assert.equal(db(s, pair).bad.length, 1);
});

test("db_exact_ms_when_same_text", () => {
  const seen = new Set();
  const pair = pairSlow();
  pair.before.report.steps = [stepOf("a", 250, 5), stepOf("b", 250, 96)];
  pair.after.report.steps = [stepOf("a", 250, 15), stepOf("b", 250, 104)];
  const s = screenSlow();
  s.db.rows[1] = dbRow("② b", "96ms → 104ms (+8%)", "느려짐");
  assert.deepEqual(db(s, pair, seen).bad, []);
  assert.ok(seen.has("비교: 덤벨 정확한 ms"));
  s.db.rows[1] = dbRow("② b", "0.10초 → 0.10초 (+8%)", "느려짐");
  assert.equal(db(s, pair).bad.length, 1);
});

test("db_cut_side", () => {
  const seen = new Set();
  const pair = pairSlow();
  pair.after.report.steps = [stepOf("a", 250, 15), stepOf("b", 250, 60000)];
  const s = screenSlow();
  s.db.rows[1] = dbRow("② b", "0.02초 → 60초 이상", "느려짐");
  assert.deepEqual(db(s, pair, seen).bad, []);
  assert.ok(seen.has("비교: 덤벨 60초 칸"));
  s.db.rows[1] = dbRow("② b", "0.02초 → 60초 이상 (+299900%)", "느려짐");
  assert.equal(db(s, pair).bad.length, 1);
});

test("db_no_passed_sample", () => {
  const pair = pairSlow();
  pair.after.report.steps = [failed("a"), failed("b")];
  const s = screenSlow();
  s.db.rows = [dbRow("① a", "5ms → –", ""), dbRow("② b", "0.02초 → –", "")];
  assert.deepEqual(db(s, pair).bad, []);
  assert.deepEqual(dbm(Object.assign(clone(s), { dbm: s.db }), pair).bad, []);
  // 모든 요청을 표본으로 쓰는 run이면 실패한 요청의 시간도 값이다
  const all = clone(pair);
  all.after.report.sample = { default: "all" };
  assert.ok(db(s, all).bad.length >= 1);
});

test("dbm_no_stats_is_dash", () => {
  const pair = pairSlow();
  pair.after.report.steps = [stepOf("a", 250, 15), stepOf("b", 250, 40, { stats: undefined })];
  const s = screenSlow();
  s.dbm.rows[1] = dbRow("② b", "0.02초 → –", "");
  assert.deepEqual(dbm(s, pair).bad, []);
  assert.deepEqual(db(s, pair).bad, []); // 95% 표는 p95_ms에서 읽는다
});

test("db_minus_sign", () => {
  const pair = pairSlow();
  pair.after.report.steps = [stepOf("a", 250, 15), stepOf("b", 250, 5)];
  const s = screenSlow();
  s.db.rows[1] = dbRow("② b", "0.02초 → 5ms (−75%)", "빨라짐");
  assert.deepEqual(db(s, pair).bad, []);
  s.db.rows[1] = dbRow("② b", "0.02초 → 5ms (-75%)", "빨라짐");
  assert.equal(db(s, pair).bad.length, 1);
});

test("db_fragments_seen", () => {
  const seen = new Set();
  const s = screenSlow();
  s.db.fragments = 2;
  db(s, pairSlow(), seen);
  assert.ok(seen.has("비교: 이어진 표"));
});

test("db_extra_cell", () => {
  const s = screenSlow();
  s.db.rows[0].cellCount = 4;
  const b = db(s, pairSlow());
  assert.ok(b.bad.length >= 1);
  assert.match(b.bad[0].where, /칸 수/u);
  s.db.rows[0].cellCount = 2;
  assert.ok(db(s, pairSlow()).bad.length >= 1);
});

test("db_extra_div", () => {
  const s = screenSlow();
  s.db.rows[1].valueDivs = 3;
  const b = db(s, pairSlow());
  assert.ok(b.bad.length >= 1);
  assert.match(b.bad[0].where, /줄 수/u);
  s.db.rows[1].valueDivs = 1;
  assert.ok(db(s, pairSlow()).bad.length >= 1);
});

test("db_headers_mismatch_marker", () => {
  const s = screenSlow();
  s.dbm.headers = ["", "이전 → 이후", "(조각마다 머리글이 다름)"];
  const b = dbm(s, pairSlow());
  assert.ok(b.bad.length >= 1);
  assert.equal(b.bad[0].where, "머리글");
  const other = screenSlow();
  other.db.headers = ["", "이후 → 이전"];
  assert.ok(db(other, pairSlow()).bad.length >= 1);
});

test("db_missing_row_counts_every_cell", () => {
  const s = screenSlow();
  s.db.rows.pop();
  const b = db(s, pairSlow());
  // 머리글 1 + 줄 하나(7) + 없는 줄(7) + 줄 수 1
  assert.equal(b.cells, 1 + ROW_CELLS + ROW_CELLS + 1);
});

// ── 덤벨 표: 기준 넘나듦 ──────────────────────────────────────────────────

const CROSS = "기준 넘나듦";
const crossBad = (b) => b.bad.filter((x) => x.where.endsWith(CROSS));
/** 두 쪽의 기준 상한을 같은 값으로 건다. */
function limitBoth(pair, over) {
  for (const s of [pair.before, pair.after]) {
    s.report.run.profile.criteria = { ...s.report.run.profile.criteria, ...over };
  }
  return pair;
}
/** 평균만 정하고 잘림 여부를 따로 주는 단계 줄. */
const meanStep = (id, meanMs, capped) =>
  stepOf(id, 250, 20, { stats: { mean_us: meanMs * 1000, p90_us: 20000, p95_us: 20000, p99_us: 20000, max_us: 20000, capped } });

test("db_cross_in_matches", () => {
  for (const metric of ["p95", "mean"]) {
    const seen = new Set();
    const b = checkCmpDumbbell(screenCrit(), pairCrit(), metric, seen);
    assert.deepEqual(b.bad, [], metric);
    assert.ok(seen.has("비교: 기준 안으로"), metric);
  }
});

test("db_cross_missing", () => {
  const s = screenCrit();
  s.db.rows[1].cross = null;
  assert.deepEqual(db(s, pairCrit()).bad, [{ where: "b 기준 넘나듦", shown: "(없음)", expected: "기준 안으로" }]);
});

test("db_cross_wrong_word", () => {
  const s = screenCrit();
  s.db.rows[1].cross = "기준 초과";
  const b = db(s, pairCrit());
  assert.equal(b.bad.length, 1);
  assert.equal(b.bad[0].where, "b 기준 넘나듦");
  assert.equal(b.bad[0].expected, "기준 안으로");
});

test("db_cross_on_row_that_does_not_cross", () => {
  const s = screenCrit();
  s.db.rows[0].cross = "기준 안으로";
  assert.deepEqual(db(s, pairCrit()).bad, [{ where: "a 기준 넘나듦", shown: "기준 안으로", expected: "(없음)" }]);
});

test("db_cross_without_shared_limit", () => {
  const pair = pairCrit();
  pair.after.report.run.profile.criteria.max_p95_ms = 40;
  assert.deepEqual(db(screenCrit(), pair).bad, [{ where: "b 기준 넘나듦", shown: "기준 안으로", expected: "(없음)" }]);
  const s = screenCrit();
  s.db.rows[1].cross = null;
  assert.deepEqual(db(s, pair).bad, []);
  assert.deepEqual(dbm(screenCrit(), pair).bad, []);
});

test("db_cross_with_step_criterion", () => {
  const pair = pairCrit();
  pair.before.report.run.profile.criteria.step_criteria = [{ metric: "p95_ms", op: "max", threshold: 1, target: "a" }];
  assert.deepEqual(db(screenCrit(), pair).bad, [{ where: "b 기준 넘나듦", shown: "기준 안으로", expected: "(없음)" }]);
  const s = screenCrit();
  s.db.rows[1].cross = null;
  assert.deepEqual(db(s, pair).bad, []);
});

test("db_cross_over", () => {
  const pair = limitBoth(pairSlow(), { max_p95_ms: 30 });
  const s = screenSlow();
  s.db.rows[1].cross = "기준 초과";
  const seen = new Set();
  assert.deepEqual(db(s, pair, seen).bad, []);
  assert.ok(seen.has("비교: 기준 초과"));
});

test("db_cross_boundary", () => {
  const inside = limitBoth(pairCrit(), { max_p95_ms: 20 });
  assert.deepEqual(db(screenCrit(), inside).bad, []);
  const over = limitBoth(pairSlow(), { max_p95_ms: 20 });
  const s = screenSlow();
  s.db.rows[1].cross = "기준 초과";
  assert.deepEqual(db(s, over).bad, []);
  const quiet = limitBoth(pairCrit(), { max_p95_ms: 40 });
  const t = screenCrit();
  t.db.rows[1].cross = null;
  assert.deepEqual(db(t, quiet).bad, []);
  assert.deepEqual(crossBad(db(screenCrit(), quiet)), [{ where: "b 기준 넘나듦", shown: "기준 안으로", expected: "(없음)" }]);
});

test("db_cross_cut_outside_still_speaks", () => {
  const pair = limitBoth(pairCrit(), { max_p95_ms: 50000 });
  pair.before.report.steps[1] = stepOf("b", 250, 60000);
  const s = screenCrit();
  s.db.rows[1] = dbRow("② b", "60초 이상 → 0.02초", "빨라짐", null, "기준 안으로");
  assert.deepEqual(db(s, pair).bad, []);

  const over = limitBoth(pairCrit(), { max_p95_ms: 50000 });
  over.before.report.steps[1] = stepOf("b", 250, 20);
  over.after.report.steps[1] = stepOf("b", 250, 60000);
  const t = screenCrit();
  t.db.rows[1] = dbRow("② b", "0.02초 → 60초 이상", "느려짐", null, "기준 초과");
  assert.deepEqual(db(t, over).bad, []);
});

test("db_cross_cut_inside_is_silent", () => {
  const pair = limitBoth(pairCrit(), { max_mean_ms: 30000 });
  pair.before.report.steps[1] = meanStep("b", 40000, false);
  pair.after.report.steps[1] = meanStep("b", 20000, true);
  const s = screenCrit();
  s.dbm.rows[1] = dbRow("② b", "40초 → 20초 이상", "빨라짐", null, "기준 안으로");
  assert.deepEqual(crossBad(dbm(s, pair)), [{ where: "b 기준 넘나듦", shown: "기준 안으로", expected: "(없음)" }]);
  s.dbm.rows[1].cross = null;
  assert.deepEqual(crossBad(dbm(s, pair)), []);

  const over = limitBoth(pairCrit(), { max_mean_ms: 30000 });
  over.before.report.steps[1] = meanStep("b", 20000, true);
  over.after.report.steps[1] = meanStep("b", 40000, false);
  const t = screenCrit();
  t.dbm.rows[1] = dbRow("② b", "20초 이상 → 40초", "느려짐", null, null);
  assert.deepEqual(crossBad(dbm(t, over)), []);
  t.dbm.rows[1].cross = "기준 초과";
  assert.deepEqual(crossBad(dbm(t, over)), [{ where: "b 기준 넘나듦", shown: "기준 초과", expected: "(없음)" }]);
});

test("db_cross_missing_side", () => {
  const pair = pairCrit();
  pair.after.report.scenario_yaml = yamlOf(["a"]);
  pair.after.report.steps = [stepOf("a", 500, 5)];
  const s = screenCrit();
  s.db.rows[1] = dbRow("② b", "0.04초 → –", "", "이후에 없음", "기준 안으로");
  assert.deepEqual(crossBad(db(s, pair)), [{ where: "b 기준 넘나듦", shown: "기준 안으로", expected: "(없음)" }]);
  s.db.rows[1].cross = null;
  assert.deepEqual(crossBad(db(s, pair)), []);
});

test("db_rows_count_seven_cells", () => {
  const b = db(screenSlow(), pairSlow());
  assert.deepEqual(b.bad, []);
  assert.equal(b.cells, 16);
});

// ── 오류 표 ──────────────────────────────────────────────────────────────

test("err_missing_row_counts_every_cell", () => {
  const s = screenSlow();
  s.err.table.rows.pop();
  const b = err(s, pairSlow());
  // 있는 줄은 이름·덧말·오류율·코드 칸 하나·변화·칸 수 여섯 칸을 센다. 없는 줄도 같은 수를 세므로 전체는 err_matches와 같다.
  assert.equal(b.cells, 18);
  assert.ok(b.bad.length >= 1);
});

test("err_matches", () => {
  const seen = new Set();
  const b = err(screenSlow(), pairSlow(), seen);
  assert.equal(b.name, "단계별 오류 표");
  assert.deepEqual(b.bad, []);
  assert.equal(b.cells, 18);
  assert.ok(seen.has("비교: 오류 표 코드 칸"));
});

test("err_sides_swapped", () => {
  const s = screenSlow();
  s.err.table.rows[1] = errRow("② b", ["10.0% → 0.0%", "25 → 0", "▲ 나빠짐"]);
  const b = err(s, pairSlow());
  assert.equal(b.bad.length, 2);
});

test("err_count_wrong", () => {
  const s = screenSlow();
  s.err.table.rows[1].cells[1] = "0 → 24";
  assert.equal(err(s, pairSlow()).bad.length, 1);
});

test("err_rate_digits", () => {
  const seen = new Set();
  const pair = pairSlow();
  pair.before.report.steps = [stepOf("a", 500, 5), stepOf("b", 10000, 20, { error_count: 106, status_counts: { 200: 9894, 500: 106 } })];
  pair.after.report.steps = [stepOf("a", 250, 15), stepOf("b", 10000, 40, { error_count: 114, status_counts: { 200: 9886, 500: 114 } })];
  const s = screenSlow();
  s.err.table.rows[1] = errRow("② b", ["1.06% → 1.14%", "106 → 114", "▲ 나빠짐"]);
  assert.deepEqual(err(s, pair, seen).bad, []);
  assert.ok(seen.has("비교: 오류 표 자릿수 늘림"));
  s.err.table.rows[1].cells[0] = "1.1% → 1.1%";
  assert.equal(err(s, pair).bad.length, 1);
});

test("err_change_word_wrong", () => {
  const s = screenSlow();
  s.err.table.rows[1].cells[2] = "▼ 좋아짐";
  assert.equal(err(s, pairSlow()).bad.length, 1);
});

/** 이전에만 있는 단계 b(오류 3건)가 있는 쌍. */
function beforeOnlyPair() {
  const pair = pairOf(
    [stepOf("a", 500, 5), stepOf("b", 100, 20, { error_count: 3, status_counts: { 200: 97, 500: 3 } })],
    [stepOf("a", 250, 15)],
  );
  return pair;
}

test("err_not_executed_side_is_dash", () => {
  const pair = beforeOnlyPair();
  const s = screenSlow();
  s.err.table.rows = [
    errRow("① a", ["0.0% → 0.0%", "–", "= 비슷"]),
    errRow("b", ["3.0% → –", "3 → –", "–"], "(이후 측정에 없음)"),
  ];
  assert.deepEqual(err(s, pair).bad, []);
  // 「–」를 0으로 읽지 않는다
  const zero = clone(s);
  zero.err.table.rows[1].cells = ["3.0% → 0.0%", "3 → 0", "–"];
  assert.equal(err(zero, pair).bad.length, 2);
  // 실행된 쪽의 0은 「0」이다
  const dash = clone(s);
  dash.err.table.rows[0].cells[1] = "0 → –";
  assert.equal(err(dash, pair).bad.length, 1);
  const noNote = clone(s);
  noNote.err.table.rows[1].note = null;
  assert.equal(err(noNote, pair).bad.length, 1);
});

test("err_present_but_not_executed", () => {
  const pair = pairOf(
    [stepOf("a", 500, 5), stepOf("b", 100, 20, { error_count: 3, status_counts: { 200: 97, 500: 3 } })],
    [stepOf("a", 250, 15)],
    { after: ["a", "b"] },
  );
  const s = screenSlow();
  s.err.table.rows = [
    errRow("① a", ["0.0% → 0.0%", "–", "= 비슷"]),
    errRow("② b", ["3.0% → –", "3 → –", "–"]),
  ];
  assert.deepEqual(err(s, pair).bad, []);
});

test("err_zero_both_is_dash", () => {
  const s = screenSlow();
  s.err.table.rows[0].cells[1] = "0 → 0";
  assert.equal(err(s, pairSlow()).bad.length, 1);
});

/** 이후 b에 500 20건·503 5건이 있는 쌍. */
function pair503() {
  const pair = pairSlow();
  pair.after.report.steps = [
    stepOf("a", 250, 15),
    stepOf("b", 250, 40, { error_count: 25, status_counts: { 200: 225, 500: 20, 503: 5 } }),
  ];
  return pair;
}

test("err_missing_code_column", () => {
  const s = screenSlow();
  s.err.table.rows[1].cells = ["0.0% → 10.0%", "0 → 20", "▲ 나빠짐"];
  const b = err(s, pair503());
  assert.equal(b.bad.length, 1);
  assert.match(b.bad[0].where, /503/u);
});

test("err_low_code_column", () => {
  const s = screenSlow();
  s.err.table.headers = ["오류율", "200", "500", "변화"];
  s.err.table.rows = [
    errRow("① a", ["0.0% → 0.0%", "500 → 250", "–", "= 비슷"]),
    errRow("② b", ["0.0% → 10.0%", "500 → 225", "0 → 25", "▲ 나빠짐"]),
  ];
  const b = err(s, pairSlow());
  assert.ok(b.bad.some((x) => x.where.includes("200")));
});

test("err_unknown_header", () => {
  const s = screenSlow();
  s.err.table.headers = ["오류율", "500", "이상한 칸", "변화"];
  s.err.table.rows = [
    errRow("① a", ["0.0% → 0.0%", "–", "–", "= 비슷"]),
    errRow("② b", ["0.0% → 10.0%", "0 → 25", "–", "▲ 나빠짐"]),
  ];
  const b = err(s, pairSlow());
  assert.equal(b.bad.length, 1);
  assert.match(b.bad[0].where, /이상한 칸/u);
});

test("err_star_is_mismatch", () => {
  const s = screenSlow();
  s.err.stars = 1;
  assert.equal(err(s, pairSlow()).bad.length, 1);
});

test("err_section_missing", () => {
  const s = screenSlow();
  s.err = null;
  const b = err(s, pairSlow());
  assert.equal(b.cells, 1);
  assert.equal(b.bad.length, 1);
});

test("err_no_steps_no_section", () => {
  const s = screenSlow();
  s.err = null;
  const b = err(s, pairOf([], [], { before: [], after: [] }));
  assert.deepEqual(b.bad, []);
  assert.equal(b.cells, 1);
});

function foldedCase() {
  const pair = pairSlow();
  pair.before.report.steps = [stepOf("a", 500, 5), stepOf("b", 100, 20, { error_count: 3, status_counts: { 200: 97, 502: 3 } })];
  pair.after.report.steps = [stepOf("a", 250, 15), stepOf("b", 100, 40, { error_count: 27, status_counts: { 200: 73, 500: 25, 503: 2 } })];
  const s = screenSlow();
  s.err.table.headers = ["오류율", "500", "그 밖의 코드", "변화"];
  s.err.table.rows = [errRow("① a", ["0.0% → 0.0%", "–", "–", "= 비슷"]), errRow("② b", ["3.0% → 27.0%", "0 → 25", "3 → 2", "▲ 나빠짐"])];
  s.err.notes = ["그 밖의 코드: 502 3건 → 0건, 503 0건 → 2건"];
  return { s, pair };
}

test("err_folded_note_two_codes_both_read", () => {
  const { s, pair } = foldedCase();
  assert.deepEqual(err(s, pair).bad, []);
  s.err.notes = ["그 밖의 코드: 502 3건 → 0건"]; // 503이 덧글에서 빠지면 어긋난다
  assert.ok(err(s, pair).bad.length >= 1);
});

test("err_folded_note_long_digit_run_is_fast", () => {
  const { s, pair } = foldedCase();
  s.err.notes = [`그 밖의 코드: ${"1".repeat(200000)}건 → 1건`];
  const t0 = Date.now();
  err(s, pair);
  assert.ok(Date.now() - t0 < 1000, `${Date.now() - t0}ms`);
});

test("err_folded_other", () => {
  const seen = new Set();
  const pair = pairSlow();
  pair.before.report.steps = [
    stepOf("a", 500, 5),
    stepOf("b", 100, 20, { error_count: 3, status_counts: { 200: 97, 502: 3 } }),
  ];
  pair.after.report.steps = [
    stepOf("a", 250, 15),
    stepOf("b", 100, 40, { error_count: 27, status_counts: { 200: 73, 500: 25, 503: 2 } }),
  ];
  const s = screenSlow();
  s.err.table.headers = ["오류율", "500", "그 밖의 코드", "변화"];
  s.err.table.rows = [
    errRow("① a", ["0.0% → 0.0%", "–", "–", "= 비슷"]),
    errRow("② b", ["3.0% → 27.0%", "0 → 25", "3 → 2", "▲ 나빠짐"]),
  ];
  s.err.notes = ["그 밖의 코드: 502 3건 → 0건, 503 0건 → 2건"];
  assert.deepEqual(err(s, pair, seen).bad, []);
  assert.ok(seen.has("비교: 그 밖의 코드 칸"));

  const sum = clone(s);
  sum.err.table.rows[1].cells[2] = "3 → 3";
  assert.equal(err(sum, pair).bad.length, 1);
  const note = clone(s);
  note.err.notes = ["그 밖의 코드: 502 4건 → 0건, 503 0건 → 2건"];
  assert.equal(err(note, pair).bad.length, 1);
  const noNote = clone(s);
  noNote.err.notes = [];
  assert.ok(err(noNote, pair).bad.length >= 1);
  const unknownNote = clone(s);
  unknownNote.err.notes.push("* 이상한 덧글");
  assert.equal(err(unknownNote, pair).bad.length, 1);
});

test("err_folded_code_needs_no_own_column", () => {
  // 502가 접힌 코드 목록에 있으면 칸이 없어도 덮인 것이다
  const pair = pairSlow();
  pair.after.report.steps = [
    stepOf("a", 250, 15),
    stepOf("b", 250, 40, { error_count: 25, status_counts: { 200: 225, 500: 20, 502: 5 } }),
  ];
  const s = screenSlow();
  s.err.table.headers = ["오류율", "그 밖의 코드", "변화"];
  s.err.table.rows = [
    errRow("① a", ["0.0% → 0.0%", "–", "= 비슷"]),
    errRow("② b", ["0.0% → 10.0%", "0 → 25", "▲ 나빠짐"]),
  ];
  s.err.notes = ["그 밖의 코드: 500 0건 → 20건, 502 0건 → 5건"];
  assert.deepEqual(err(s, pair).bad, []);
});

test("err_none_and_not_sent_columns", () => {
  const pair = pairSlow();
  pair.after.report.steps = [
    stepOf("a", 250, 15),
    stepOf("b", 250, 40, { error_count: 7, status_counts: { 200: 243, 0: 4 }, not_sent: 3 }),
  ];
  const s = screenSlow();
  s.err.table.headers = ["오류율", "응답 없음", "보내지 않음", "변화"];
  s.err.table.rows = [
    errRow("① a", ["0.0% → 0.0%", "–", "–", "= 비슷"]),
    errRow("② b", ["0.0% → 2.8%", "0 → 4", "0 → 3", "▲ 나빠짐"]),
  ];
  assert.deepEqual(err(s, pair).bad, []);
  s.err.table.rows[1].cells[2] = "0 → 4";
  assert.equal(err(s, pair).bad.length, 1);
});

test("err_residual_not_read", () => {
  const s = screenSlow();
  s.err.table.headers = ["오류율", "500", "응답 받은 뒤 실패", "변화"];
  s.err.table.rows = [
    errRow("① a", ["0.0% → 0.0%", "–", "무엇이든", "= 비슷"]),
    errRow("② b", ["0.0% → 10.0%", "0 → 25", "0 → 1", "▲ 나빠짐"]),
  ];
  assert.deepEqual(err(s, pairSlow()).bad, []);
});

test("err_non_simple_pair", () => {
  const pair = pairSlow();
  pair.before.report.run.status_rule = 1;
  const s = screenSlow();
  s.err.table.rows[1].cells[1] = "99 → 99";
  const b = err(s, pair);
  assert.equal(b.cells, 1);
  assert.equal(b.bad.length, 1);
  assert.equal(b.bad[0].where, OUT_OF_SCOPE);
});

test("err_extra_cell", () => {
  const s = screenSlow();
  s.err.table.rows[1].cells.push("999 → 999");
  const b = err(s, pairSlow());
  assert.equal(b.bad.length, 1);
  assert.match(b.bad[0].where, /칸 수/u);
});

test("err_short_row", () => {
  const s = screenSlow();
  s.err.table.rows[1].cells.pop();
  assert.ok(err(s, pairSlow()).bad.length >= 1);
});

test("err_folded_code_also_has_column", () => {
  const s = screenSlow();
  s.err.table.headers = ["오류율", "500", "그 밖의 코드", "변화"];
  s.err.table.rows = [
    errRow("① a", ["0.0% → 0.0%", "–", "–", "= 비슷"]),
    errRow("② b", ["0.0% → 10.0%", "0 → 25", "0 → 25", "▲ 나빠짐"]),
  ];
  s.err.notes = ["그 밖의 코드: 500 0건 → 25건"];
  assert.ok(err(s, pairSlow()).bad.some((x) => x.where === "접힌 코드 500"));
});

test("err_too_many_columns", () => {
  const s = screenSlow();
  const codes = ["500", "501", "502", "503", "504", "505"];
  s.err.table.headers = ["오류율", ...codes, "변화"];
  s.err.table.rows = [
    errRow("① a", ["0.0% → 0.0%", ...codes.map(() => "–"), "= 비슷"]),
    errRow("② b", ["0.0% → 10.0%", "0 → 25", ...codes.slice(1).map(() => "–"), "▲ 나빠짐"]),
  ];
  assert.ok(err(s, pairSlow()).bad.some((x) => x.where === "가운데 칸 수"));
  const five = screenSlow();
  five.err.table.headers = ["오류율", "500", "응답 없음", "보내지 않음", "응답 받은 뒤 실패", "그 밖의 코드", "변화"];
  assert.ok(!err(five, pairSlow()).bad.some((x) => x.where === "가운데 칸 수"));
});

test("err_header_ends", () => {
  const s = screenSlow();
  s.err.table.headers = ["오류", "500", "변화"];
  assert.equal(err(s, pairSlow()).bad.length, 1);
  const t = screenSlow();
  t.err.table.headers = ["오류율", "500", "달라짐"];
  assert.equal(err(t, pairSlow()).bad.length, 1);
});

// ── 속도 구간 비교 표 ─────────────────────────────────────────────────────

const band = (over = {}) => ({ slow_ms: 3000, slow_us: 3_000_000, basis: "default", own: false, fast: 300, within: 600, over: 100, ...over });

function speedPair(before = band(), after = band({ fast: 200, within: 600, over: 200 })) {
  const pair = pairSlow();
  pair.before.report.speed_bands = { overall: before, steps: [] };
  pair.after.report.speed_bands = { overall: after, steps: [] };
  return pair;
}

const speedRow = (name, cells) => ({ name, cells, smalls: cells.map(() => []) });

function speedScreen({ headers, rows, own = [null, null], fragments = 1 }) {
  const s = screenSlow();
  s.speed = { table: { headers, rows, fragments }, own };
  return s;
}

const THREE = ["응답 속도 비율", "1초 미만", "1초–3초", "3초 초과", "실패"];
const threeScreen = () =>
  speedScreen({
    headers: THREE,
    rows: [speedRow("이전", ["", "30.0%", "60.0%", "10.0%", "0.0%"]), speedRow("이후", ["", "20.0%", "60.0%", "20.0%", "5.0%"])],
  });

test("speed_matches_same_bounds", () => {
  const seen = new Set();
  const b = speed(threeScreen(), speedPair(), seen);
  assert.equal(b.name, "속도 구간 비교 표");
  assert.deepEqual(b.bad, []);
  assert.ok(b.cells >= 1);
  assert.ok(seen.has("비교: 속도 구간 표"));
  assert.ok(!seen.has("비교: 경계가 다른 속도 구간 표"));
});

test("speed_two_band_table", () => {
  const pair = speedPair(band({ fast: null, within: 900, over: 100 }), band({ fast: null, within: 800, over: 200 }));
  const s = speedScreen({
    headers: ["응답 속도 비율", "3초 이내", "3초 초과", "실패"],
    rows: [speedRow("이전", ["", "90.0%", "10.0%", "0.0%"]), speedRow("이후", ["", "80.0%", "20.0%", "5.0%"])],
  });
  assert.deepEqual(speed(s, pair).bad, []);
});

test("speed_merged_cell_in_three_col_table", () => {
  const pair = speedPair(band(), band({ fast: null, within: 800, over: 200 }));
  // 한쪽만 fast가 없으면 두 표의 구간이 달라 경계가 다른 표가 되고, 그 줄은 합친 칸이다
  const s = speedScreen({
    headers: ["응답 속도 비율", "1초 미만", "1초–기준", "기준 초과", "실패"],
    rows: [speedRow("이전", ["", "30.0%", "60.0%", "10.0%", "0.0%"]), speedRow("이후", ["", "3초 이내 80.0%", "", "20.0%", "5.0%"])],
    own: ["3초 기준", "3초 기준"],
  });
  const seen = new Set();
  assert.deepEqual(speed(s, pair, seen).bad, []);
  assert.ok(seen.has("비교: 경계가 다른 속도 구간 표"));
});

test("speed_same_needs_basis_fast_rule", () => {
  const mixedHead = ["응답 속도 비율", "1초 미만", "1초–기준", "기준 초과", "실패"];
  const own = ["3초 기준", "3초 기준"];
  const rows = [speedRow("이전", ["", "30.0%", "60.0%", "10.0%", "0.0%"]), speedRow("이후", ["", "20.0%", "60.0%", "20.0%", "5.0%"])];

  // 경계가 같아도 기준 종류가 다르면 경계가 다른 표다
  const basis = speedPair(band(), band({ basis: "p95", fast: 200, within: 600, over: 200 }));
  const seen = new Set();
  assert.deepEqual(speed(speedScreen({ headers: mixedHead, rows, own }), basis, seen).bad, []);
  assert.ok(seen.has("비교: 경계가 다른 속도 구간 표"));
  assert.ok(speed(threeScreen(), basis).bad.length >= 1);

  // 한쪽만 fast가 있으면 다른 표다
  const fast = speedPair(band(), band({ fast: null, within: 800, over: 200 }));
  const fastRows = [rows[0], speedRow("이후", ["", "3초 이내 80.0%", "", "20.0%", "5.0%"])];
  assert.deepEqual(speed(speedScreen({ headers: mixedHead, rows: fastRows, own }), fast).bad, []);
  const fastSame = threeScreen();
  fastSame.speed.table.rows[1].cells = fastRows[1].cells;
  assert.ok(speed(fastSame, fast).bad.length >= 1);

  // 지연 시간 규칙이 다르면 다른 표다
  const rule = speedPair(band(), band({ fast: 200, within: 600, over: 200 }));
  rule.after.report.run.latency_rule = 1;
  assert.deepEqual(speed(speedScreen({ headers: mixedHead, rows, own }), rule).bad, []);
  assert.ok(speed(threeScreen(), rule).bad.length >= 1);
});

test("speed_different_bounds", () => {
  const pair = speedPair(band(), band({ slow_ms: 5000, slow_us: 5_000_000, fast: 200, within: 600, over: 200 }));
  const s = speedScreen({
    headers: ["응답 속도 비율", "1초 미만", "1초–기준", "기준 초과", "실패"],
    rows: [speedRow("이전", ["", "30.0%", "60.0%", "10.0%", "0.0%"]), speedRow("이후", ["", "20.0%", "60.0%", "20.0%", "5.0%"])],
    own: ["3초 기준", "5초 기준"],
  });
  assert.deepEqual(speed(s, pair).bad, []);
  s.speed.own = ["3초 기준", "3초 기준"];
  assert.equal(speed(s, pair).bad.length, 1);
  s.speed.own = [null, null];
  assert.equal(speed(s, pair).bad.length, 2);
});

test("speed_same_bounds_have_no_own_note", () => {
  const s = threeScreen();
  s.speed.own = ["3초 기준", null];
  assert.equal(speed(s, speedPair()).bad.length, 1);
});

test("speed_sides_swapped", () => {
  const s = threeScreen();
  s.speed.table.rows = [
    speedRow("이전", ["", "20.0%", "60.0%", "20.0%", "5.0%"]),
    speedRow("이후", ["", "30.0%", "60.0%", "10.0%", "0.0%"]),
  ];
  const b = speed(s, speedPair());
  assert.equal(b.bad.length, 6); // 줄마다 빠름·초과·실패 칸
  const names = threeScreen();
  names.speed.table.rows.reverse();
  assert.ok(speed(names, speedPair()).bad.length >= 2);
});

test("speed_section_absent_when_one_lacks", () => {
  const pair = speedPair();
  delete pair.after.report.speed_bands;
  const none = screenSlow();
  none.speed = null;
  const b = speed(none, pair);
  assert.deepEqual(b.bad, []);
  assert.equal(b.cells, 1);
  assert.equal(speed(threeScreen(), pair).bad.length, 1);
  const neither = pairSlow();
  assert.deepEqual(speed(none, neither).bad, []);
});

test("speed_section_missing", () => {
  const s = screenSlow();
  s.speed = null;
  const b = speed(s, speedPair());
  assert.equal(b.cells, 1);
  assert.equal(b.bad.length, 1);
});

test("speed_empty_bands_dash", () => {
  const pair = speedPair(band({ fast: 0, within: 0, over: 0 }));
  const s = threeScreen();
  s.speed.table.rows[0].cells = ["—", "—", "—", "—", "0.0%"];
  assert.deepEqual(speed(s, pair).bad, []);
  s.speed.table.rows[0].cells = ["", "0.0%", "0.0%", "0.0%", "0.0%"];
  assert.equal(speed(s, pair).bad.length, 3);
});

test("speed_fail_dash_when_no_requests", () => {
  const pair = speedPair();
  pair.before.report.summary = { ...pair.before.report.summary, count: 0, errors: 0 };
  const s = threeScreen();
  s.speed.table.rows[0].cells[4] = "—";
  assert.deepEqual(speed(s, pair).bad, []);
});

test("speed_row_count_and_fragments", () => {
  const s = threeScreen();
  s.speed.table.rows.push(speedRow("이후", ["", "20.0%", "60.0%", "20.0%", "5.0%"]));
  assert.ok(speed(s, speedPair()).bad.length >= 1);
  const t = threeScreen();
  t.speed.table.fragments = 2;
  const seen = new Set();
  speed(t, speedPair(), seen);
  assert.ok(seen.has("비교: 이어진 표"));
});

test("speed_header_wrong", () => {
  const s = threeScreen();
  s.speed.table.headers = ["응답 속도 비율", "1초 미만", "1초–5초", "5초 초과", "실패"];
  assert.equal(speed(s, speedPair()).bad.length, 1);
});
