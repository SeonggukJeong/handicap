import test from "node:test";
import assert from "node:assert/strict";
import { checkCmpHead, checkCmpBox, checkCmpLines, checkCmpKpi } from "../src/check-compare-head.mjs";
import { pairSlow, screenSlow, side, stepOf, yamlOf, BEFORE_ID, AFTER_ID, SHORT_BEFORE, SHORT_AFTER } from "./fixtures-compare.mjs";

const OUT_OF_SCOPE = "이 검사의 범위 밖(간단하지 않은 쌍)";
const clone = (x) => structuredClone(x);
const hasOutOfScope = (b) => b.bad.filter((x) => x.where.includes(OUT_OF_SCOPE));

/** 이후 run이 응답은 빨라지고 처리량만 절반이 된 쌍(엇갈림). 이전·이후 모두 준비 구간 실패가 있다. */
function mixedPair() {
  const pair = pairSlow();
  const fast = { mean_us: 4000, p90_us: 5000, p95_us: 5000, p99_us: 5000, max_us: 5000, capped: false };
  pair.after.report.summary = { count: 500, errors: 0, rps: 50, mean_ms: 4, p95_ms: 5, p99_ms: 5, stats: fast };
  pair.after.report.steps = [stepOf("a", 250, 5), stepOf("b", 250, 5)];
  pair.before.report.setup = { failed: 2 };
  pair.after.report.setup = { failed: 1 };
  return pair;
}

const kpiRow = (name, cells, word) => ({ name, cells: [...cells, ""], smalls: [[], [], [word], []] });

function mixedScreen(kind = "standard") {
  const s = screenSlow(kind);
  s.box = { big: "◆ 엇갈림", total: "주요 지표 5개 중", better: "3개 좋아짐", similar: "1개 비슷", worse: "1개 나빠짐", verdictLine: null, ref: false };
  s.lines = [
    "판정은 두 측정 모두 기준 미설정입니다.",
    "99% 응답 시간 0.02초 → 5ms (75% 단축).",
    "반면 처리량은 100건/초 → 50건/초로 줄었습니다.",
    "준비에 실패한 사용자가 2명에서 1명으로 줄었습니다.",
  ];
  const rows = [
    kpiRow("오류율", ["0.0%", "0.0%", "= ±5% 이내"], "비슷"),
    kpiRow("99% 응답 시간", ["0.02초", "5ms", "▼ 75% 단축"], "좋아짐"),
    kpiRow("95% 응답 시간", ["0.02초", "5ms", "▼ 75% 단축"], "좋아짐"),
    kpiRow("90% 응답 시간", ["0.02초", "5ms", "▼ 75% 단축"], "좋아짐"),
    kpiRow("평균 응답 시간", ["0.01초", "4ms", "▼ 67% 단축"], "좋아짐"),
    kpiRow("최대 응답 시간", ["0.02초", "5ms", "▼ 75% 단축"], "좋아짐"),
    kpiRow("처리량", ["100건/초", "50건/초", "▼ 50% 감소"], "나빠짐"),
    kpiRow("전체 요청 수", ["1,000", "500", "▼ 50% 감소"], "줄어듦"),
  ];
  s.kpi.rows =
    kind === "summary"
      ? rows
          .filter((r) => r.name !== "90% 응답 시간" && r.name !== "최대 응답 시간")
          .map((r) => ({ ...r, cells: r.cells.slice(0, 3), smalls: r.smalls.slice(0, 3) }))
      : rows;
  return s;
}

// ── 머리 ─────────────────────────────────────────────────────────────────

test("head_matches", () => {
  const b = checkCmpHead(screenSlow(), pairSlow());
  assert.equal(b.name, "머리");
  assert.equal(b.cells, 4);
  assert.deepEqual(b.bad, []);
});

test("head_sides_swapped", () => {
  const s = screenSlow();
  [s.runs[0].shortId, s.runs[1].shortId] = [s.runs[1].shortId, s.runs[0].shortId];
  assert.equal(checkCmpHead(s, pairSlow()).bad.length, 2);
});

test("head_roles_swapped", () => {
  const s = screenSlow();
  [s.runs[0].role, s.runs[1].role] = [s.runs[1].role, s.runs[0].role];
  const b = checkCmpHead(s, pairSlow());
  assert.ok(b.bad.length >= 1);
  assert.equal(b.cells, 4);
});

test("head_run_box_missing", () => {
  const s = screenSlow();
  s.runs.pop();
  const b = checkCmpHead(s, pairSlow());
  assert.ok(b.bad.length >= 1);
  assert.equal(b.cells, 4);
});

test("head_verdict_word_wrong", () => {
  const s = screenSlow();
  s.runs[1].verdict = "적합";
  assert.equal(checkCmpHead(s, pairSlow()).bad.length, 1);
});

test("head_criteria_run_skips_verdict_word", () => {
  const pair = pairSlow();
  pair.before.run.profile = { criteria: { max_p95_ms: 100 } };
  const s = screenSlow();
  s.runs[0].verdict = "부적합";
  const b = checkCmpHead(s, pair);
  assert.equal(b.cells, 3);
  assert.deepEqual(b.bad, []);
});

// ── 종합 상자 ────────────────────────────────────────────────────────────

test("box_matches", () => {
  const seen = new Set();
  const b = checkCmpBox(screenSlow(), pairSlow(), seen);
  assert.equal(b.name, "종합 상자");
  assert.equal(b.cells, 6);
  assert.deepEqual(b.bad, []);
  assert.ok(!seen.has("비교: 엇갈림"));
  assert.ok(!seen.has("비교: 참고용 상자"));
});

test("box_mixed_records_branch", () => {
  const seen = new Set();
  const b = checkCmpBox(mixedScreen(), mixedPair(), seen);
  assert.deepEqual(b.bad, []);
  assert.equal(b.cells, 6);
  assert.ok(seen.has("비교: 엇갈림"));
});

test("box_count_off_by_one", () => {
  const s = screenSlow();
  s.box.worse = "4개 나빠짐";
  const b = checkCmpBox(s, pairSlow(), new Set());
  assert.equal(b.bad.length, 1);
  assert.equal(b.bad[0].expected, "5개 나빠짐");
});

test("box_verdict_line_on_no_criteria_pair", () => {
  const s = screenSlow();
  s.box.verdictLine = "판정: 기준 통과";
  const b = checkCmpBox(s, pairSlow(), new Set());
  assert.equal(b.bad.length, 1);
  assert.deepEqual(b.bad[0], { where: "종합 상자 판정 줄", shown: "판정: 기준 통과", expected: "(없음)" });
});

test("box_verdict_line_left_to_b2_when_criteria_set", () => {
  const pair = pairSlow();
  pair.before.run.profile = { criteria: { max_p95_ms: 100 } };
  const s = screenSlow();
  s.box.verdictLine = "판정: 기준 통과";
  assert.deepEqual(checkCmpBox(s, pair, new Set()).bad, []);
});

test("box_missing", () => {
  const s = screenSlow();
  s.box = null;
  const b = checkCmpBox(s, pairSlow(), new Set());
  assert.ok(b.bad.length >= 1);
  assert.ok(b.cells >= 1);
});

test("reference_on_identical_pair", () => {
  const s = screenSlow();
  s.box.ref = true;
  s.box.big = "※ 참고용";
  const b = checkCmpBox(s, pairSlow(), new Set());
  assert.equal(b.bad.length, 1);
});

test("reference_word_when_ref", () => {
  const pair = pairSlow();
  pair.after.report.run.profile = { vus: 20, duration_seconds: 30 };
  const s = screenSlow();
  s.box.ref = true;
  s.box.big = "※ 참고용";
  const seen = new Set();
  const b = checkCmpBox(s, pair, seen);
  assert.deepEqual(b.bad, []);
  assert.equal(b.cells, 6);
  assert.ok(seen.has("비교: 참고용 상자"));
  // 개수는 그대로 맞댄다
  s.box.better = "1개 좋아짐";
  assert.equal(checkCmpBox(s, pair, new Set()).bad.length, 1);
});

test("ref_true_but_answer_word", () => {
  const pair = pairSlow();
  pair.after.report.run.profile = { vus: 20, duration_seconds: 30 };
  const s = screenSlow();
  s.box.ref = true; // 글자는 그대로 「▲ 악화」
  const b = checkCmpBox(s, pair, new Set());
  assert.equal(b.bad.length, 1);
  assert.equal(b.bad[0].expected, "※ 참고용");
});

test("box_ref_missing_when_conditions_differ_is_accepted", () => {
  // 조건이 달라도 화면이 참고용 줄을 안 그렸으면 결론 글자를 기대한다(조건 비교는 이 검사의 대상이 아니다)
  const pair = pairSlow();
  pair.after.report.run.profile = { vus: 20, duration_seconds: 30 };
  assert.deepEqual(checkCmpBox(screenSlow(), pair, new Set()).bad, []);
});

// ── 핵심 지표 표 ─────────────────────────────────────────────────────────

test("kpi_matches_standard", () => {
  const seen = new Set();
  const b = checkCmpKpi(screenSlow(), pairSlow(), "standard", seen);
  assert.equal(b.name, "핵심 지표 표");
  assert.equal(b.cells, 1 + 8 * 5 + 1);
  assert.deepEqual(b.bad, []);
  assert.ok(seen.has("비교: 나빠짐 줄"));
  assert.ok(seen.has("비교: 새로 생김"));
});

test("kpi_matches_summary", () => {
  const b = checkCmpKpi(screenSlow("summary"), pairSlow(), "summary", new Set());
  assert.equal(b.cells, 1 + 6 * 5 + 1);
  assert.deepEqual(b.bad, []);
});

test("kpi_summary_accepts_bars_header", () => {
  const s = screenSlow("summary");
  s.kpi.headers = ["이전", "이후", "변화", "한눈에 보기"];
  for (const r of s.kpi.rows) {
    r.cells.push("");
    r.smalls.push([]);
  }
  assert.deepEqual(checkCmpKpi(s, pairSlow(), "summary", new Set()).bad, []);
});

test("kpi_extra_cell", () => {
  const s = screenSlow();
  s.kpi.rows[3].cells.push("덤");
  const b = checkCmpKpi(s, pairSlow(), "standard", new Set());
  assert.equal(b.bad.length, 1);
  assert.deepEqual(b.bad[0], { where: "90% 응답 시간 칸 수", shown: "5", expected: "4" });
});

test("kpi_missing_bar_cell", () => {
  const s = screenSlow();
  s.kpi.rows[3].cells.pop();
  const b = checkCmpKpi(s, pairSlow(), "standard", new Set());
  assert.equal(b.bad.length, 1);
  assert.deepEqual(b.bad[0], { where: "90% 응답 시간 칸 수", shown: "3", expected: "4" });
});

test("kpi_summary_row_with_bar_cell_is_wrong", () => {
  const s = screenSlow("summary");
  s.kpi.rows[0].cells.push("");
  const b = checkCmpKpi(s, pairSlow(), "summary", new Set());
  assert.equal(b.bad.length, 1);
  assert.equal(b.bad[0].expected, "3");
});

test("kpi_sides_swapped", () => {
  const s = screenSlow();
  for (const r of s.kpi.rows) [r.cells[0], r.cells[1]] = [r.cells[1], r.cells[0]];
  const b = checkCmpKpi(s, pairSlow(), "standard", new Set());
  assert.equal(b.bad.length, 16);
});

test("kpi_arrow_reversed", () => {
  const s = screenSlow();
  s.kpi.rows[2].cells[2] = "▼ 100% 증가";
  const b = checkCmpKpi(s, pairSlow(), "standard", new Set());
  assert.equal(b.bad.length, 1);
  assert.equal(b.bad[0].expected, "▲ 100% 증가");
});

test("kpi_word_wrong", () => {
  const s = screenSlow();
  s.kpi.rows[7].smalls[2] = ["좋아짐"];
  assert.equal(checkCmpKpi(s, pairSlow(), "standard", new Set()).bad.length, 1);
});

test("kpi_row_missing", () => {
  const s = screenSlow();
  s.kpi.rows.splice(2, 1);
  const b = checkCmpKpi(s, pairSlow(), "standard", new Set());
  assert.ok(b.bad.length >= 1);
  assert.ok(b.bad.some((x) => x.where.includes("95% 응답 시간")));
  assert.equal(b.cells, 1 + 8 * 5 + 1); // 빠진 줄도 있는 줄과 같은 5칸
});

test("kpi_extra_row", () => {
  const s = screenSlow();
  s.kpi.rows.push(kpiRow("상태", ["a", "b", "c"], "d"));
  const b = checkCmpKpi(s, pairSlow(), "standard", new Set());
  assert.ok(b.bad.length >= 1);
});

test("kpi_rows_out_of_order", () => {
  const s = screenSlow();
  [s.kpi.rows[1], s.kpi.rows[2]] = [s.kpi.rows[2], s.kpi.rows[1]];
  assert.ok(checkCmpKpi(s, pairSlow(), "standard", new Set()).bad.length >= 1);
});

test("kpi_headers_wrong", () => {
  const s = screenSlow();
  s.kpi.headers = ["이전", "이후", "변화량", "한눈에 보기"];
  assert.equal(checkCmpKpi(s, pairSlow(), "standard", new Set()).bad.length, 1);
  const noBars = screenSlow();
  noBars.kpi.headers = ["이전", "이후", "변화"];
  assert.equal(checkCmpKpi(noBars, pairSlow(), "standard", new Set()).bad.length, 1);
});

test("kpi_summary_has_p90", () => {
  const s = screenSlow("summary");
  s.kpi.rows.splice(3, 0, screenSlow().kpi.rows[3]);
  assert.ok(checkCmpKpi(s, pairSlow(), "summary", new Set()).bad.length >= 1);
});

test("kpi_missing_table", () => {
  const s = screenSlow();
  s.kpi = null;
  const b = checkCmpKpi(s, pairSlow(), "standard", new Set());
  assert.equal(b.bad.length, 1);
  assert.ok(b.cells >= 1);
});

test("kpi_matches_mixed", () => {
  const seen = new Set();
  const b = checkCmpKpi(mixedScreen(), mixedPair(), "standard", seen);
  assert.deepEqual(b.bad, []);
  assert.ok(seen.has("비교: 좋아짐 줄"));
  assert.ok(seen.has("비교: 비슷 줄"));
});

test("kpi_records_cut_and_similar_branches", () => {
  const pair = pairSlow();
  const before = { mean_us: 12000, p90_us: 20000, p95_us: 20000, p99_us: 20000, max_us: 20000, capped: false };
  const after = { mean_us: 30_000_000, p90_us: 20000, p95_us: 20000, p99_us: 20000, max_us: 60_000_000, capped: true };
  pair.before.report.summary = { count: 1000, errors: 0, rps: 100, mean_ms: 12, p95_ms: 20, p99_ms: 20, stats: before };
  pair.after.report.summary = { count: 1000, errors: 0, rps: 100, mean_ms: 30000, p95_ms: 20, p99_ms: 20, stats: after };
  const s = screenSlow();
  s.kpi.rows = [
    kpiRow("오류율", ["0.0%", "0.0%", "= ±5% 이내"], "비슷"),
    kpiRow("99% 응답 시간", ["0.02초", "0.02초", "= ±5% 이내"], "비슷"),
    kpiRow("95% 응답 시간", ["0.02초", "0.02초", "= ±5% 이내"], "비슷"),
    kpiRow("90% 응답 시간", ["0.02초", "0.02초", "= ±5% 이내"], "비슷"),
    kpiRow("평균 응답 시간", ["0.01초", "30.0초 이상", "▲ 변화율 계산 불가"], "나빠짐"),
    kpiRow("최대 응답 시간", ["0.02초", "60초 이상", "▲ 변화율 계산 불가"], "나빠짐"),
    kpiRow("처리량", ["100건/초", "100건/초", "= ±5% 이내"], "비슷"),
    kpiRow("전체 요청 수", ["1,000", "1,000", "= ±5% 이내"], "비슷"),
  ];
  const seen = new Set();
  const b = checkCmpKpi(s, pair, "standard", seen);
  assert.deepEqual(b.bad, []);
  for (const name of ["비교: 변화율 계산 불가", "비교: 평균 이상", "비교: 비슷 줄", "비교: 나빠짐 줄"]) assert.ok(seen.has(name), name);
});

test("kpi_records_digits_extended_and_missing_branches", () => {
  const pair = pairSlow();
  pair.before.report.summary = { count: 1_000_000, errors: 100, rps: 100, mean_ms: 12, p95_ms: 20, p99_ms: 20 };
  pair.after.report.summary = { count: 1_000_000, errors: 700, rps: 100, mean_ms: 12, p95_ms: 20, p99_ms: 20 };
  const seen = new Set();
  checkCmpKpi(screenSlow(), pair, "standard", seen); // 화면은 맞지 않아도 갈래 표시는 남는다
  assert.ok(seen.has("비교: 자릿수 늘린 값"));
  assert.ok(seen.has("비교: 값 없음 줄")); // 통계 칸이 없으면 90%·최대 줄은 값이 없다
});

test("kpi_records_small_difference", () => {
  const pair = pairSlow();
  pair.before.report.summary.rps = 100;
  pair.after.report.summary.rps = 103; // 하한이 0이라 5% 이내만 비슷 — 「차이 작음」은 하한 아래 차이
  pair.after.report.summary.stats = { ...pair.before.report.summary.stats };
  pair.before.report.summary.count = 1000;
  pair.after.report.summary.count = 1000;
  pair.before.report.summary.mean_ms = 12;
  pair.after.report.summary.mean_ms = 15; // 차이 3ms < 하한 5ms, 5%는 넘음
  pair.after.report.summary.stats.mean_us = 15000;
  const seen = new Set();
  checkCmpKpi(screenSlow(), pair, "standard", seen);
  assert.ok(seen.has("비교: 차이 작음"));
});

// ── 요약 문장 ────────────────────────────────────────────────────────────

test("lines_match", () => {
  const seen = new Set();
  const b = checkCmpLines(screenSlow(), pairSlow(), "standard", seen);
  assert.equal(b.name, "요약 문장");
  assert.deepEqual(b.bad, []);
  assert.equal(b.cells, 3); // 1번·2번 줄 + 4번 줄의 있고 없음
  assert.ok(seen.has("비교 문장: 가장 큰 변화"));
  assert.ok(seen.has("비교 문장: 코드 문장"));
});

test("lines_match_mixed_with_opposite_and_setup", () => {
  const seen = new Set();
  const b = checkCmpLines(mixedScreen(), mixedPair(), "standard", seen);
  assert.deepEqual(b.bad, []);
  assert.equal(b.cells, 5);
  assert.ok(seen.has("비교 문장: 반대 방향"));
  assert.ok(seen.has("비교 문장: 준비 실패"));
});

test("lines_line2_wrong_number", () => {
  const s = screenSlow();
  s.lines[1] = s.lines[1].replace("5.0%", "6.0%");
  assert.equal(checkCmpLines(s, pairSlow(), "standard", new Set()).bad.length, 1);
});

test("lines_code_sentence_wrong_count", () => {
  const s = screenSlow();
  s.lines[1] = s.lines[1].replace("25건", "24건");
  assert.equal(checkCmpLines(s, pairSlow(), "standard", new Set()).bad.length, 1);
});

test("lines_code_sentence_label_number_forms", () => {
  const s = screenSlow();
  s.lines[1] = s.lines[1].replace("② b", "2. b");
  assert.deepEqual(checkCmpLines(s, pairSlow(), "standard", new Set()).bad, []);
  s.lines[1] = s.lines[1].replace("2. b", "③ b");
  assert.deepEqual(checkCmpLines(s, pairSlow(), "standard", new Set()).bad, []);
  s.lines[1] = s.lines[1].replace("③ b", "c");
  assert.equal(checkCmpLines(s, pairSlow(), "standard", new Set()).bad.length, 1);
});

test("lines_code_sentence_name_with_quote", () => {
  const pair = pairSlow();
  pair.after.report.scenario_yaml = yamlOf(["a", "b"]).replace("name: b", "name: it's");
  const s = screenSlow();
  s.lines[1] = "오류율 0.0% → 5.0% (새로 생김). '② it's'의 500 서버 오류 25건이 새로 생겼습니다.";
  assert.deepEqual(checkCmpLines(s, pair, "standard", new Set()).bad, []);
});

test("lines_unknown_line", () => {
  const s = screenSlow();
  s.lines.push("엉뚱한 줄입니다.");
  const b = checkCmpLines(s, pairSlow(), "standard", new Set());
  assert.equal(b.bad.length, 1);
  assert.equal(b.bad[0].shown, "엉뚱한 줄입니다.");
});

test("lines_line1_missing", () => {
  const s = screenSlow();
  s.lines.shift();
  assert.ok(checkCmpLines(s, pairSlow(), "standard", new Set()).bad.length >= 1);
});

test("lines_standard_missing_line2", () => {
  const s = screenSlow();
  s.lines.pop();
  assert.ok(checkCmpLines(s, pairSlow(), "standard", new Set()).bad.length >= 1);
});

test("lines_unexpected_line3_when_not_mixed", () => {
  const s = screenSlow();
  s.lines.push("반면 처리량은 100건/초 → 50건/초로 줄었습니다.");
  assert.ok(checkCmpLines(s, pairSlow(), "standard", new Set()).bad.length >= 1);
});

test("lines_out_of_order", () => {
  const s = screenSlow();
  s.lines.reverse();
  assert.ok(checkCmpLines(s, pairSlow(), "standard", new Set()).bad.length >= 1);
});

test("summary_partial_lines", () => {
  // 요약판, 「한눈에 보기」 칸 없음: 2·3번 줄은 있고 5번 줄이 없다
  const s = mixedScreen("summary");
  s.lines.pop();
  const b = checkCmpLines(s, mixedPair(), "summary", new Set());
  assert.ok(b.bad.length >= 1);
  assert.ok(b.bad.some((x) => x.where.includes("5")));
});

test("summary_all_short_ok", () => {
  const s = mixedScreen("summary");
  s.lines = [s.lines[0]];
  const seen = new Set();
  const b = checkCmpLines(s, mixedPair(), "summary", seen);
  assert.deepEqual(b.bad, []);
  assert.ok(b.cells >= 1);
  assert.ok(seen.has("비교: 줄인 요약판"));
});

test("unshortened_summary_requires_lines", () => {
  const s = mixedScreen("summary");
  s.kpi.headers = ["이전", "이후", "변화", "한눈에 보기"];
  s.lines = [s.lines[0]];
  const b = checkCmpLines(s, mixedPair(), "summary", new Set());
  assert.ok(b.bad.length >= 1);
});

test("standard_never_accepts_short_lines", () => {
  const s = mixedScreen();
  s.lines = [s.lines[0]];
  assert.ok(checkCmpLines(s, mixedPair(), "standard", new Set()).bad.length >= 1);
});

test("line4_presence_follows_box", () => {
  const REF = "두 측정의 부하 크기가 달라 이 비교는 참고용입니다.";
  const withRef = screenSlow();
  withRef.box.ref = true;
  withRef.lines.push(REF);
  assert.deepEqual(checkCmpLines(withRef, pairSlow(), "standard", new Set()).bad, []);
  const missing = screenSlow();
  missing.box.ref = true;
  assert.equal(checkCmpLines(missing, pairSlow(), "standard", new Set()).bad.length, 1);
  const extra = screenSlow();
  extra.lines.push(REF);
  assert.equal(checkCmpLines(extra, pairSlow(), "standard", new Set()).bad.length, 1);
});

test("line5_setup_failed", () => {
  const pair = mixedPair();
  const s = mixedScreen();
  const b = checkCmpLines(s, pair, "standard", new Set());
  assert.deepEqual(b.bad, []);
  s.lines[3] = "준비에 실패한 사용자가 2명에서 3명으로 늘었습니다.";
  assert.equal(checkCmpLines(s, pair, "standard", new Set()).bad.length, 1);
});

test("line5_open_loop_and_unreadable_profile_units", () => {
  const open = mixedPair();
  open.before.report.run.profile = { target_rps: 50, duration_seconds: 30 };
  open.after.report.run.profile = { target_rps: 50, duration_seconds: 30 };
  const s = mixedScreen();
  s.lines[3] = "준비에 실패한 슬롯이 2개에서 1개로 줄었습니다.";
  assert.deepEqual(checkCmpLines(s, open, "standard", new Set()).bad, []);
  const mixedKinds = mixedPair();
  mixedKinds.after.report.run.profile = { target_rps: 50, duration_seconds: 30 };
  s.lines[3] = "준비 실패가 2에서 1로 줄었습니다.";
  assert.deepEqual(checkCmpLines(s, mixedKinds, "standard", new Set()).bad, []);
  const unreadable = mixedPair();
  unreadable.before.report.run.profile = null;
  assert.deepEqual(checkCmpLines(s, unreadable, "standard", new Set()).bad, []);
});

test("line5_absent_when_setup_failures_equal", () => {
  const pair = mixedPair();
  pair.after.report.setup = { failed: 2 };
  const s = mixedScreen();
  s.lines.pop();
  assert.deepEqual(checkCmpLines(s, pair, "standard", new Set()).bad, []);
  const withLine = mixedScreen();
  assert.ok(checkCmpLines(withLine, pair, "standard", new Set()).bad.length >= 1);
});

test("line3_opposite", () => {
  const s = mixedScreen();
  assert.deepEqual(checkCmpLines(s, mixedPair(), "standard", new Set()).bad, []);
  s.lines[2] = "반면 처리량은 100건/초 → 50건/초로 늘었습니다.";
  assert.equal(checkCmpLines(s, mixedPair(), "standard", new Set()).bad.length, 1);
});

test("lines_criteria_run_only_needs_a_judgement_line", () => {
  const pair = pairSlow();
  pair.after.run.profile = { criteria: { max_p95_ms: 100 } };
  const s = screenSlow();
  s.lines[0] = "판정이 부적합 → 적합으로 바뀌었습니다.";
  const b = checkCmpLines(s, pair, "standard", new Set());
  assert.deepEqual(b.bad, []);
  assert.equal(b.cells, 2); // 2번 줄 + 4번 줄의 있고 없음 — 판정 줄은 칸으로 세지 않는다
  s.lines.shift();
  const missing = checkCmpLines(s, pair, "standard", new Set());
  assert.ok(missing.bad.length >= 1);
  assert.ok(!missing.bad[0].expected.includes("기준 미설정"));
});

// ── 간단하지 않은 쌍 ─────────────────────────────────────────────────────

test("non_simple_pair_skips_error_parts", () => {
  const pair = pairSlow();
  pair.after.report.run.status_rule = 1;

  const box = screenSlow();
  box.box.worse = "3개 나빠짐";
  box.box.big = "◆ 엇갈림";
  const boxResult = checkCmpBox(box, pair, new Set());
  assert.equal(boxResult.bad.length, 1);
  assert.equal(hasOutOfScope(boxResult).length, 1);
  assert.ok(boxResult.cells >= 1);

  const kpi = screenSlow();
  kpi.kpi.rows[0].cells[2] = "= ±5% 이내";
  kpi.kpi.rows[0].smalls[2] = ["참고용"];
  const kpiResult = checkCmpKpi(kpi, pair, "standard", new Set());
  assert.equal(kpiResult.bad.length, 1);
  assert.equal(hasOutOfScope(kpiResult).length, 1);
  // 오류율 줄의 값 칸은 그대로 맞댄다
  kpi.kpi.rows[0].cells[1] = "9.0%";
  assert.equal(checkCmpKpi(kpi, pair, "standard", new Set()).bad.length, 2);

  const lines = screenSlow();
  lines.lines[1] = "오류율 0.0% → 5.0% (새로 생김).";
  const linesResult = checkCmpLines(lines, pair, "standard", new Set());
  assert.equal(linesResult.bad.length, 1);
  assert.equal(hasOutOfScope(linesResult).length, 1);
  assert.ok(linesResult.cells >= 1);
});

test("simple_pair_has_no_out_of_scope_line", () => {
  const pair = pairSlow();
  assert.equal(hasOutOfScope(checkCmpBox(screenSlow(), pair, new Set())).length, 0);
  assert.equal(hasOutOfScope(checkCmpKpi(screenSlow(), pair, "standard", new Set())).length, 0);
  assert.equal(hasOutOfScope(checkCmpLines(screenSlow(), pair, "standard", new Set())).length, 0);
});

test("fixture ids are what the screen shows", () => {
  assert.equal(BEFORE_ID.slice(-6), SHORT_BEFORE.slice(1));
  assert.equal(AFTER_ID.slice(-6), SHORT_AFTER.slice(1));
  assert.equal(side(BEFORE_ID).run.status, "completed");
});
