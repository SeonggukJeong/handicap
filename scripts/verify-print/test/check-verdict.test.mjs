import test from "node:test";
import assert from "node:assert/strict";
import { checkVerdictBox, checkOtherCriteria, checkAppendix } from "../src/check-verdict.mjs";
import { checkNoCriteriaBox } from "../src/check-head.mjs";
import { scenarioSteps } from "../src/steps.mjs";
import {
  reportSteps,
  screenSteps,
  reportCritFail,
  reportCritPass,
  screenCritFail,
  screenCritPass,
  critFailAllRows,
} from "./fixtures.mjs";

const stepsOf = (report) => scenarioSteps(report.scenario_yaml);

/** 세 묶음을 한 번에 돌린다. */
function runAll(screen, report, kind = "standard") {
  const seen = new Set();
  const steps = stepsOf(report);
  return {
    seen,
    box: checkVerdictBox(screen, report, seen),
    others: checkOtherCriteria(screen, report, steps, kind, seen),
    appendix: checkAppendix(screen, report, steps, seen),
  };
}

const clone = (v) => structuredClone(v);

const clean = (b) => {
  assert.deepEqual(b.bad, [], `${b.name} has bad cells`);
  assert.ok(b.cells >= 1);
};

test("crit_fail_standard_matches: all three bundles match with the counted cells", () => {
  const { seen, box, others, appendix } = runAll(screenCritFail("standard"), reportCritFail());
  clean(box);
  clean(others);
  clean(appendix);
  assert.equal(box.name, "판정 상자");
  assert.equal(box.cells, 2 + 4 * 3);
  assert.equal(others.name, "그 밖의 기준");
  assert.equal(others.cells, 6 * 4 + 2);
  assert.equal(appendix.name, "부록 판정 표");
  assert.equal(appendix.cells, 8 * 4 + 1);
  for (const branch of [
    "판정 상자 부적합",
    "지표 칸 미달 줄",
    "지표 칸 달성 줄",
    "본문 판정 표 6줄과 외 줄",
    "스텝 기준 줄",
    "임의 백분위 줄",
    "부록 판정 표",
    "부록 판정 표 8줄",
  ]) {
    assert.ok(seen.has(branch), `seen lacks ${branch}`);
  }
  assert.ok(!seen.has("판정 상자 적합"));
  assert.ok(!seen.has("이어진 표"));
});

test("crit_fail_summary_matches: three rows and the fail-only rest line", () => {
  // 요약판엔 부록이 없다 — 부록 묶음은 표준판 화면에만 돌린다.
  const { seen, box, others } = runAll(screenCritFail("summary"), reportCritFail(), "summary");
  clean(box);
  clean(others);
  assert.equal(others.cells, 1 + 3 * 4 + 1);
  assert.ok(seen.has("요약판 판정 표"));
  assert.ok(!seen.has("본문 판정 표 6줄과 외 줄"));
});

test("crit_pass_matches: a pass box, three met cards, one no-target card, no table", () => {
  const { seen, box, others, appendix } = runAll(screenCritPass(), reportCritPass());
  clean(box);
  clean(others);
  clean(appendix);
  assert.equal(others.cells, 1);
  assert.equal(appendix.cells, 1);
  assert.equal(box.cells, 2 + 3 * 3 + 1);
  assert.ok(seen.has("판정 상자 적합"));
  assert.ok(seen.has("지표 칸 달성 줄"));
  assert.ok(!seen.has("지표 칸 미달 줄"));
});

test("no_verdict_falls_back: without a verdict the box is the no-criteria box", () => {
  const screen = screenSteps();
  const got = checkVerdictBox(screen, reportSteps(), new Set());
  assert.deepEqual(got, checkNoCriteriaBox(screen));
});

// ---- 되돌려 확인(R39): 각 줄이 그 묶음에서 어긋난 칸 ≥ 1 ----

const badWhere = (b) => b.bad.map((x) => x.where);

test("box_word_wrong: a pass word on a failing run", () => {
  const screen = screenCritFail();
  screen.vbox.big = "● 적합";
  const { box, others, appendix } = runAll(screen, reportCritFail());
  assert.deepEqual(badWhere(box), ["판정 상자 큰 글자"]);
  assert.equal(box.bad[0].expected, "✕ 부적합");
  clean(others);
  clean(appendix);
});

test("box_sub_wrong: the small line counts the failed rows", () => {
  const screen = screenCritFail();
  screen.vbox.sub = "평가한 기준 12개 중 7개 미달";
  const { box } = runAll(screen, reportCritFail());
  assert.deepEqual(badWhere(box), ["판정 상자 작은 글자"]);
});

test("kpi_threshold_text_wrong: a threshold with one digit fewer", () => {
  const screen = screenCritFail();
  screen.kpis[3].target = "목표 1.0% 이하 ✕ 미달 (측정 3.33%)";
  const { box } = runAll(screen, reportCritFail());
  assert.equal(box.bad.length, 1);
  assert.match(box.bad[0].where, /오류율 목표/u);
  assert.equal(box.bad[0].shown, "목표 1.0% 이하");
  assert.equal(box.bad[0].expected, "목표 1.00% 이하");
});

test("kpi_judgement_wrong: met word on a missed target", () => {
  const screen = screenCritFail();
  screen.kpis[2].target = "목표 1ms 이하 ● 달성 (측정 42ms)";
  const { box } = runAll(screen, reportCritFail());
  assert.equal(box.bad.length, 1);
  assert.match(box.bad[0].where, /95% 응답 시간 판정/u);
});

test("kpi_measured_wrong: a different measured value", () => {
  const screen = screenCritFail();
  screen.kpis[0].target = "목표 100,000.0건/초 이상 ✕ 미달 (측정 207.4건/초)";
  const { box } = runAll(screen, reportCritFail());
  assert.equal(box.bad.length, 1);
  assert.match(box.bad[0].where, /처리량 실측/u);
});

test("kpi_line_unparsable: all three cells of the card are bad", () => {
  const screen = screenCritFail();
  screen.kpis[2].target = "목표 1ms 이하";
  const { box } = runAll(screen, reportCritFail());
  assert.equal(box.bad.length, 3);
  assert.equal(box.bad[0].shown, "목표 1ms 이하");
  assert.equal(box.bad[0].expected, "목표 1ms 이하 ✕ 미달 (측정 42ms)");
});

test("kpi_target_on_card_without_row: a no-target card must say so", () => {
  const screen = screenCritPass();
  screen.kpis[1].target = "목표 5,000ms 이하 ● 달성 (측정 23ms)";
  const { box } = runAll(screen, reportCritPass());
  assert.equal(box.bad.length, 1);
  assert.match(box.bad[0].where, /평균 응답 시간/u);
});

test("kpi_measured_forms: tiny, no-sample and capped cards", () => {
  const report = reportCritFail();
  // 95% 칸의 줄을 표본 없음으로, 평균 칸의 줄을 잘림으로 바꾼다.
  report.verdict.criteria[3] = { metric: "p95_ms", direction: "max", threshold: 1, actual: 0, passed: false, no_sample: true };
  report.verdict.criteria[0] = { metric: "mean_ms", direction: "max", threshold: 5000, actual: 60000, passed: false, capped: true };
  const screen = screenCritFail();
  screen.kpis[2].target = "목표 1ms 이하 ✕ 미달 (통과한 요청 없음)";
  screen.kpis[1].target = "목표 5,000ms 이하 ✕ 미달 (측정 ≥ 60,000ms)";
  const { seen, box } = runAll(screen, report);
  assert.deepEqual(box.bad.map((b) => b.where).filter((w) => !w.startsWith("판정 상자")), []);
  assert.ok(seen.has("표본 없는 기준 줄"));
  assert.ok(seen.has("잘린 기준 줄"));

  const tiny = reportCritFail();
  tiny.verdict.criteria[3] = { metric: "p95_ms", direction: "max", threshold: 42.0004, actual: 42, passed: true };
  const tinyScreen = screenCritFail();
  tinyScreen.kpis[2].target = "목표 42ms 이하 ● 달성 (측정 42ms, 기준과 차이가 아주 작음)";
  const got = runAll(tinyScreen, tiny);
  assert.deepEqual(got.box.bad.map((b) => b.where).filter((w) => !w.startsWith("판정 상자")), []);
  assert.ok(got.seen.has("판정 쌍 꼬리 표시"));
});

test("other_row_value_wrong: one actual cell differs", () => {
  const screen = screenCritFail();
  screen.others.rows[1].actual = "64ms";
  const { others, box, appendix } = runAll(screen, reportCritFail());
  assert.equal(others.bad.length, 1);
  assert.match(others.bad[0].where, /실측/u);
  assert.equal(others.bad[0].expected, "63ms");
  clean(box);
  clean(appendix);
});

test("other_row_name_target_judgement_wrong: each of the other three cells", () => {
  for (const [field, text, part] of [
    ["name", "99% 응답", /줄 2 이름$/u],
    ["target", "2ms 이하", /줄 2 기준$/u],
    ["judgement", "● 달성", /줄 2 판정$/u],
  ]) {
    const screen = screenCritFail();
    screen.others.rows[1][field] = text;
    const { others } = runAll(screen, reportCritFail());
    assert.equal(others.bad.length, 1, field);
    assert.match(others.bad[0].where, part);
  }
});

test("other_row_missing: one screen row short", () => {
  const screen = screenCritFail();
  screen.others.rows.splice(2, 1);
  const { others } = runAll(screen, reportCritFail());
  assert.ok(others.bad.length >= 1);
  assert.ok(others.bad.some((b) => b.where === "그 밖의 기준 줄 수"));
});

test("other_row_extra: one screen row too many", () => {
  const screen = screenCritFail();
  screen.others.rows.push({ ...screen.others.rows[0] });
  const { others } = runAll(screen, reportCritFail());
  assert.ok(others.bad.some((b) => b.where === "그 밖의 기준 줄 수"));
  assert.ok(others.bad.some((b) => b.expected === "(줄 없음)"));
});

test("rest_count_wrong: 「외 2개」 said as 「외 3개」", () => {
  const screen = screenCritFail();
  screen.others.rest = "외 3개 기준 모두 달성";
  const { others } = runAll(screen, reportCritFail());
  assert.equal(others.bad.length, 1);
  assert.equal(others.bad[0].where, "그 밖의 기준 「외」 줄");
  assert.equal(others.bad[0].expected, "외 2개 기준 모두 달성");
});

test("rest_line_missing_and_unexpected", () => {
  const missing = screenCritFail();
  missing.others.rest = null;
  assert.equal(runAll(missing, reportCritFail()).others.bad.length, 1);
  const extra = screenCritPass();
  extra.others.rest = "외 2개 기준 모두 달성";
  assert.ok(runAll(extra, reportCritPass()).others.bad.length >= 1);
});

test("appendix_absent: eight rows but no appendix", () => {
  const screen = screenCritFail();
  screen.appendix = null;
  const { appendix, others } = runAll(screen, reportCritFail());
  assert.equal(appendix.bad.length, 1);
  assert.equal(appendix.bad[0].where, "부록 판정 표");
  clean(others);
});

test("appendix_present_unexpected: an appendix on a run with at most six rows", () => {
  const screen = screenCritPass();
  screen.appendix = { rows: [], fragments: 1 };
  const { appendix } = runAll(screen, reportCritPass());
  assert.equal(appendix.bad.length, 1);
});

test("appendix_fragment_missing: the last three rows are gone", () => {
  const screen = screenCritFail();
  screen.appendix = { rows: critFailAllRows().slice(0, 5), fragments: 1 };
  const { appendix } = runAll(screen, reportCritFail());
  assert.ok(appendix.bad.some((b) => b.where === "부록 판정 표 줄 수"));
  assert.equal(appendix.bad.filter((b) => b.shown === "(줄 없음)").length, 3);
});

test("appendix_fragments: more than one fragment is the 「이어진 표」 branch", () => {
  const screen = screenCritFail();
  screen.appendix.fragments = 2;
  const { seen, appendix } = runAll(screen, reportCritFail());
  clean(appendix);
  assert.ok(seen.has("이어진 표"));
});

test("appendix_row_value_wrong: compared by position", () => {
  const screen = screenCritFail();
  screen.appendix.rows[7].actual = "0.01%";
  const { appendix } = runAll(screen, reportCritFail());
  assert.equal(appendix.bad.length, 1);
});

// ---- Review Focus ----

test("other_rows_unsorted: three met rows first and the failed ones pushed to the rest line", () => {
  // 화면이 지킨 줄 3개를 앞에 보이고, 못 지킨 줄 3개와 함께 6줄, 나머지 둘이 못 지킨 줄.
  const screen = screenCritFail();
  const all = critFailAllRows();
  const [p50, p90, p99, max, c4xx, , , stepErr] = all;
  screen.others.rows = [p50, c4xx, stepErr, p90, p99, max];
  screen.others.rest = "외 2개 기준(미달 2) — 부록 1 참조";
  const { others } = runAll(screen, reportCritFail());
  assert.ok(others.bad.length >= 1);
  assert.ok(others.bad.some((b) => /^그 밖의 기준 줄 1 /u.test(b.where)));
  assert.ok(others.bad.some((b) => b.where === "그 밖의 기준 「외」 줄"));
});

test("rest_ref_forms: 부록 and 부록 N are read back, anything else is bad", () => {
  // 못 지킴 7 · 지킴 1: 앞 6줄(못 지킨 줄 순서대로) 뒤에 못 지킨 단계 c 줄과 지킨 줄이 남아 섞인 꼴이 된다.
  const report = reportCritFail();
  report.verdict.criteria[1] = { metric: "p50_ms", direction: "max", threshold: 5000, actual: 99999, passed: false };
  report.verdict.criteria[7] = { metric: "4xx_count", direction: "max", threshold: 0, actual: 3, passed: false };
  const all = critFailAllRows();
  const p50 = { name: "50% 응답 시간", target: "5,000ms 이하", actual: "99,999ms", judgement: "✕ 미달" };
  const c4xx = { name: "4xx 응답 수", target: "0건 이하", actual: "3건", judgement: "✕ 미달" };
  const screen = screenCritFail();
  screen.others.rows = [p50, all[1], all[2], all[3], c4xx, all[5]];
  const withRest = (rest) => {
    const copy = clone(screen);
    copy.others.rest = rest;
    return runAll(copy, report).others;
  };
  assert.deepEqual(withRest("외 2개 기준(달성 1 · 미달 1) — 부록 참조").bad, []);
  assert.deepEqual(withRest("외 2개 기준(달성 1 · 미달 1) — 부록 2 참조").bad, []);
  assert.equal(withRest("외 2개 기준(달성 1 · 미달 1) — 표준판 참조").bad.length, 1);
  assert.equal(withRest("외 2개 기준(미달 1 · 달성 1) — 부록 참조").bad.length, 1);
  assert.equal(withRest("외 2개 기준 모두 달성").bad.length, 1);
});

test("duplicate_names_by_position: two step p95 rows of one step are compared by position", () => {
  const report = reportSteps();
  report.verdict = {
    passed: false,
    criteria: [
      { metric: "p95_ms", direction: "max", threshold: 1, actual: 43, passed: false, target: "c" },
      { metric: "p95_ms", direction: "max", threshold: 2, actual: 43, passed: false, target: "c" },
    ],
  };
  const first = { name: "c · 95% 응답 시간", target: "1ms 이하", actual: "43ms", judgement: "✕ 미달" };
  const second = { name: "c · 95% 응답 시간", target: "2ms 이하", actual: "43ms", judgement: "✕ 미달" };
  const screen = screenCritFail();
  screen.others = { rows: [first, second], rest: null, oneLine: null };
  screen.appendix = null;
  assert.deepEqual(runAll(screen, report).others.bad, []);
  screen.others.rows = [second, first];
  const swapped = runAll(screen, report).others;
  assert.equal(swapped.bad.length, 2);
  assert.ok(swapped.bad.every((b) => /기준$/u.test(b.where)));
});

// 요약판: 못 지킨 줄 5개(p90·p99·최대·5xx·단계 c p95).
const summaryScreen = (rows, rest, oneLine = null) => {
  const screen = screenCritFail("summary");
  screen.others = { rows, rest, oneLine };
  return screen;
};
const FAILS = () => {
  const all = critFailAllRows();
  return [all[1], all[2], all[3], all[5], all[6]];
};

test("summary_wrong_fail: the single row is not the first failed row", () => {
  const f = FAILS();
  const screen = summaryScreen([f[1]], "외 미달 4개 — 표준판 참조");
  const { others } = runAll(screen, reportCritFail(), "summary");
  assert.ok(others.bad.length >= 1);
  assert.ok(others.bad.some((b) => /이름/u.test(b.where)));
});

test("summary_three_rows_and_rest: match, and a wrong rest count", () => {
  const f = FAILS();
  const ok = runAll(summaryScreen(f.slice(0, 3), "외 미달 2개 — 표준판 참조"), reportCritFail(), "summary").others;
  assert.deepEqual(ok.bad, []);
  const bad = runAll(summaryScreen(f.slice(0, 3), "외 미달 1개 — 표준판 참조"), reportCritFail(), "summary").others;
  assert.equal(bad.bad.length, 1);
  assert.equal(bad.bad[0].where, "그 밖의 기준 「외」 줄");
});

test("summary_one_row: match, and a wrong rest count", () => {
  const f = FAILS();
  const ok = runAll(summaryScreen(f.slice(0, 1), "외 미달 4개 — 표준판 참조"), reportCritFail(), "summary").others;
  assert.deepEqual(ok.bad, []);
  const bad = runAll(summaryScreen(f.slice(0, 1), "외 미달 3개 — 표준판 참조"), reportCritFail(), "summary").others;
  assert.equal(bad.bad.length, 1);
});

test("summary_one_line: match, and a wrong count", () => {
  const ok = runAll(summaryScreen([], null, "그 밖의 기준 8개 중 5개 미달 — 표준판 참조"), reportCritFail(), "summary");
  assert.deepEqual(ok.others.bad, []);
  assert.equal(ok.others.cells, 1);
  assert.ok(ok.seen.has("요약판 판정 한 줄"));
  const bad = runAll(summaryScreen([], null, "그 밖의 기준 8개 중 4개 미달 — 표준판 참조"), reportCritFail(), "summary").others;
  assert.equal(bad.bad.length, 1);
});

test("summary_missing_all_forms: neither table nor line while rows failed", () => {
  const { others } = runAll(summaryScreen([], null), reportCritFail(), "summary");
  assert.equal(others.bad.length, 1);
  assert.equal(others.bad[0].where, "판정 표가 어느 꼴로도 없음");
});

test("summary_no_fails_no_block: nothing failed outside the cards means no table and no line", () => {
  const report = reportCritFail();
  report.verdict.criteria = report.verdict.criteria.map((r, i) => (i === 3 || i === 6 || i === 9 ? r : { ...r, passed: true }));
  const none = summaryScreen([], null);
  const got = runAll(none, report, "summary").others;
  assert.deepEqual(got.bad, []);
  assert.ok(got.cells >= 1);
  const withRow = summaryScreen([critFailAllRows()[1]], null);
  assert.ok(runAll(withRow, report, "summary").others.bad.length >= 1);
  const withLine = summaryScreen([], null, "그 밖의 기준 8개 중 0개 미달 — 표준판 참조");
  assert.ok(runAll(withLine, report, "summary").others.bad.length >= 1);
});

test("summary_zero_failed_rows_with_a_table: the expected count reads 0, not 「0 또는 0」", () => {
  const report = reportCritFail();
  report.verdict.criteria = report.verdict.criteria.map((r) => ({ ...r, passed: true }));
  const got = runAll(summaryScreen([critFailAllRows()[1]], null), report, "summary").others;
  assert.equal(got.bad.length >= 1, true);
  assert.equal(got.bad[0].expected, "0");
});

test("summary_two_rows_is_wrong: five failed rows cannot show two", () => {
  const f = FAILS();
  const { others } = runAll(summaryScreen(f.slice(0, 2), "외 미달 3개 — 표준판 참조"), reportCritFail(), "summary");
  assert.ok(others.bad.length >= 1);
  assert.ok(others.bad.some((b) => b.where === "그 밖의 기준 줄 수"));
});

test("standard: no other rows means no table and no rest line", () => {
  const { others } = runAll(screenCritPass(), reportCritPass());
  assert.equal(others.cells, 1);
  assert.deepEqual(others.bad, []);
  const screen = screenCritPass();
  screen.others = { rows: [critFailAllRows()[0]], rest: null, oneLine: null };
  assert.equal(runAll(screen, reportCritPass()).others.bad.length, 1);
});

test("standard: up to six other rows show as they are, without a rest line", () => {
  const report = reportCritFail();
  report.verdict.criteria = report.verdict.criteria.slice(0, 11); // 칸 4 + 밖 줄 7 → 지표 칸 밖 줄을 6개로
  report.verdict.criteria.splice(1, 1); // p50 제거 → 밖 줄 6
  const screen = screenCritFail();
  const all = critFailAllRows();
  screen.others = { rows: [all[1], all[2], all[3], all[4], all[5], all[6]], rest: null, oneLine: null };
  screen.appendix = null;
  const got = runAll(screen, report);
  assert.deepEqual(got.others.bad, []);
  assert.equal(got.others.cells, 1 + 6 * 4 + 1);
  assert.deepEqual(got.appendix.bad, []);
  assert.equal(got.appendix.cells, 1);
});
