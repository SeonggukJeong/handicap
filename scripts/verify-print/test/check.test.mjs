import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { checkScreen, checkCompareScreen, outOfScope, BRANCHES, missingBranches, expectedBranches } from "../src/check.mjs";
import { pairSlow, screenSlow, pairCrit, screenCrit } from "./fixtures-compare.mjs";
import {
  reportSteps,
  reportSetup,
  reportOver60,
  screenSteps,
  screenFull,
  setupFixture,
  reportCritFail,
  reportCritPass,
  screenCritFail,
  screenCritPass,
  critFailCriteria,
  critPassCriteria,
} from "./fixtures.mjs";
import { configuredCount } from "../src/criteria.mjs";

const RUN = "01M9DPMZ4M30YGTH0ETJD5C52E";
const check = (screen, report, kind, seen = new Set(), criteria = null) =>
  checkScreen({ screen, report, runId: RUN, kind, seen, criteria });
// reportSteps()의 오류 21건은 모두 단계 c의 500이다(status_counts { 200: 189, 500: 21 }, error_count 21).
const SENTENCE = "오류의 100%는 'c'에서 났고, 대부분 500(서버 오류)입니다.";
/** 기준이 없는 A1 화면에 요약 문장 한 줄을 더한 것. */
const noCrit = (screen) => ({ ...screen, summary: [SENTENCE] });

test("screen_bundle_names: standard has eleven bundles, summary seven, in the plan's order", () => {
  const std = check(noCrit(screenFull()), reportSteps(), "standard");
  assert.deepEqual(std.map((x) => x.name), [
    "측정 식별",
    "다른 기준 줄",
    "지표 칸",
    "판정 상자",
    "요약 문장",
    "그 밖의 기준",
    "단계별 결과 표",
    "부록 판정 표",
    "응답 시간 통계 표",
    "준비 스텝 표",
    "응답 속도 구간 표",
  ]);
  for (const x of std) {
    assert.deepEqual(x.bad, [], x.name);
    assert.ok(x.cells >= 1, x.name);
  }
  // 리포트에 없어야 하는 절은 「절이 없음」을 맞댄 칸 1개
  assert.equal(std[9].cells, 1);
  const sum = check(noCrit(screenSteps()), reportSteps(), "summary");
  assert.deepEqual(sum.map((x) => x.name), [
    "측정 식별",
    "다른 기준 줄",
    "지표 칸",
    "판정 상자",
    "요약 문장",
    "그 밖의 기준",
    "단계별 결과 표",
  ]);
  for (const x of sum) {
    assert.deepEqual(x.bad, [], x.name);
    assert.ok(x.cells >= 1, x.name);
  }
});
test("no_criteria_screen_all_match: the A1 screen plus one summary line matches in every bundle", () => {
  for (const x of check(noCrit(screenFull()), reportSteps(), "standard")) assert.deepEqual(x.bad, [], x.name);
});
test("crit_fail_screen_all_match: every bundle matches and the awaited branches were all seen", () => {
  const seen = new Set();
  const std = check(screenCritFail("standard"), reportCritFail(), "standard", seen, critFailCriteria());
  for (const x of std) {
    assert.deepEqual(x.bad, [], x.name);
    assert.ok(x.cells >= 1, x.name);
  }
  assert.deepEqual(expectedBranches("crit_fail").filter((n) => !seen.has(n)), []);
  const sum = check(screenCritFail("summary"), reportCritFail(), "summary", new Set(), critFailCriteria());
  for (const x of sum) assert.deepEqual(x.bad, [], x.name);
});
test("crit_pass_screen_all_match", () => {
  const seen = new Set();
  const std = check(screenCritPass(), reportCritPass(), "standard", seen, critPassCriteria());
  for (const x of std) assert.deepEqual(x.bad, [], x.name);
  assert.deepEqual(expectedBranches("crit_pass").filter((n) => !seen.has(n)), []);
});
test("checkScreen standard: a setup report brings the setup table in", () => {
  const screen = { ...noCrit(screenFull()), ...setupFixture() };
  const std = check(screen, reportSetup(), "standard");
  for (const x of std) assert.deepEqual(x.bad, [], x.name);
  assert.ok(std[9].cells > 1);
});
test("checkScreen: a missing statistics section is one bad line in its own bundle", () => {
  const screen = noCrit(screenFull());
  screen.stats = null;
  const std = check(screen, reportSteps(), "standard");
  assert.equal(std[8].name, "응답 시간 통계 표");
  assert.equal(std[8].bad.length, 1);
  assert.equal(std.filter((b) => b.bad.length > 0).length, 1);
});
test("checkScreen: the over60 report records the three awaited branches", () => {
  const screen = noCrit(screenFull());
  screen.kpis[1].value = "0.02초 이상";
  screen.stats.rows[2].cells[6] = "≥ 60,000";
  screen.stats.rows[3].cells[6] = "≥ 60,000";
  const seen = new Set();
  const std = check(screen, reportOver60(), "standard", seen);
  for (const b of std) assert.deepEqual(b.bad, [], b.name);
  assert.deepEqual(expectedBranches("over60").filter((n) => !seen.has(n)), []);
});
test("outOfScope", () => {
  assert.equal(outOfScope({ status: "completed", profile: { criteria: null } }, reportSteps()), null);
  assert.ok(outOfScope({ status: "aborted", profile: {} }, reportSteps()));
  assert.ok(outOfScope({ status: "completed", profile: {} }, { ...reportSteps(), stair: {} }));
});
test("criteria_run_is_in_scope: criteria with a verdict of the same row count", () => {
  assert.equal(outOfScope({ status: "completed", profile: { criteria: critFailCriteria() } }, reportCritFail()), null);
  assert.equal(outOfScope({ status: "completed", profile: { criteria: critPassCriteria() } }, reportCritPass()), null);
});
test("criteria_without_verdict_is_out_of_scope", () => {
  const why = outOfScope({ status: "completed", profile: { criteria: { max_p95_ms: 1 } } }, reportSteps());
  assert.equal(why, "합격 기준은 있는데 판정이 없는 run은 이 검사의 범위 밖");
});
test("verdict_row_count_differs_is_out_of_scope", () => {
  const report = reportCritFail();
  report.verdict.criteria.pop();
  const why = outOfScope({ status: "completed", profile: { criteria: critFailCriteria() } }, report);
  assert.equal(why, "판정 줄 수가 기준 수와 다른 run은 이 검사의 범위 밖");
  // 판정은 있는데 기준이 없는 run도 같은 사유다
  assert.equal(outOfScope({ status: "completed", profile: {} }, reportCritPass()), "판정 줄 수가 기준 수와 다른 run은 이 검사의 범위 밖");
});
test("configuredCount counts what the server turns into verdict rows: the 12 crit_fail criteria, 3 crit_pass ones", () => {
  assert.equal(configuredCount(critFailCriteria()), 12);
  assert.equal(configuredCount(critFailCriteria()), reportCritFail().verdict.criteria.length);
  assert.equal(configuredCount(critPassCriteria()), 3);
  assert.equal(configuredCount(critPassCriteria()), reportCritPass().verdict.criteria.length);
  // 경고 전용 칸은 기준이 아니다. 백분위 배열은 원소마다, 스텝 기준은 줄마다 한 줄
  assert.equal(configuredCount({ rps_warmup_seconds: 5 }), 0);
  assert.equal(configuredCount({ max_percentiles_ms: [{ percentile: 90, max_ms: 1 }, { percentile: 80, max_ms: 1 }] }), 2);
  assert.equal(configuredCount({ step_criteria: [{}, {}, {}] }), 3);
  assert.equal(configuredCount(null), 0);
});
test("outOfScope: zero requests", () => {
  const zero = reportSteps();
  zero.summary.count = 0;
  assert.ok(outOfScope({ status: "completed", profile: {} }, zero));
  assert.equal(outOfScope({ status: "completed" }, reportSteps()), null);
});
test("expectedBranches: over60 waits for three", () => {
  assert.deepEqual(expectedBranches("over60"), ["평균 「이상」", "통계 60초 칸", "단계별 결과 줄"]);
  assert.deepEqual(expectedBranches("steps"), []);
});
test("missingBranches lists what was never compared", () => {
  assert.deepEqual(missingBranches(new Set(BRANCHES)), []);
  const seen = new Set(BRANCHES);
  seen.delete("µs 칸");
  seen.delete("이어진 표");
  assert.deepEqual(missingBranches(seen), ["µs 칸", "이어진 표"]);
  assert.deepEqual(missingBranches(new Set()), BRANCHES);
});
test("expected_branches_for_crit_cases", () => {
  assert.deepEqual(expectedBranches("crit_pass"), ["판정 상자 적합", "지표 칸 달성 줄", "속도 구간 판정 쌍 칸"]);
  assert.deepEqual(expectedBranches("crit_fail"), [
    "판정 상자 부적합",
    "지표 칸 달성 줄",
    "지표 칸 미달 줄",
    "본문 판정 표 6줄과 외 줄",
    "부록 판정 표 8줄",
    "스텝 기준 줄",
    "임의 백분위 줄",
    "속도 구간 판정 쌍 칸",
  ]);
  for (const id of ["crit_pass", "crit_fail", "over60"]) for (const n of expectedBranches(id)) assert.ok(BRANCHES.includes(n), n);
});
test("branches_cover_every_seen_name: every name the checkers record is in BRANCHES", () => {
  const seen = new Set();
  const runs = [
    () => check(noCrit(screenFull()), reportSteps(), "standard", seen),
    () => check(screenCritFail("standard"), reportCritFail(), "standard", seen, critFailCriteria()),
    () => check(screenCritFail("summary"), reportCritFail(), "summary", seen, critFailCriteria()),
    () => check(screenCritPass(), reportCritPass(), "standard", seen, critPassCriteria()),
    () => check({ ...noCrit(screenFull()), ...setupFixture() }, reportSetup(), "standard", seen),
  ];
  for (const go of runs) go();
  assert.ok(seen.size > 0);
  assert.deepEqual([...seen].filter((n) => !BRANCHES.includes(n)), []);
  // 이 시험들이 밟지 않는 갈래의 이름도 BRANCHES에 있다(plan이 적은 이름 전부)
  for (const n of [
    "판정 상자 적합", "판정 상자 부적합", "지표 칸 달성 줄", "지표 칸 미달 줄", "본문 판정 표 6줄과 외 줄", "부록 판정 표",
    "부록 판정 표 8줄", "스텝 기준 줄", "임의 백분위 줄", "요약판 판정 표", "요약판 판정 한 줄", "판정 쌍 자릿수 늘림",
    "판정 쌍 꼬리 표시", "잘린 기준 줄", "표본 없는 기준 줄", "두 구간 표", "합친 구간 칸", "속도 구간 판정 쌍 칸",
    "문장: 모두 지킴", "문장: 넘음·모자람", "문장: 오류 흩어짐", "문장: 오류 몫", "문장: 가려진 응답",
    "문장: 느린 단계", "문장: 오류 없이 끝남",
  ]) assert.ok(BRANCHES.includes(n), n);
});
test("compare_screen_bundle_counts: standard has eight bundles, summary four, in the spec's order", () => {
  const std = checkCompareScreen({ screen: screenSlow(), pair: pairSlow(), kind: "standard", seen: new Set() });
  assert.deepEqual(std.map((x) => x.name), [
    "머리",
    "종합 상자",
    "요약 문장",
    "핵심 지표 표",
    "단계별 95% 응답 시간 표",
    "단계별 평균 응답 시간 표",
    "단계별 오류 표",
    "속도 구간 비교 표",
  ]);
  for (const x of std) {
    assert.deepEqual(x.bad, [], x.name);
    assert.ok(x.cells >= 1, x.name);
  }
  const sum = checkCompareScreen({ screen: screenSlow("summary"), pair: pairSlow(), kind: "summary", seen: new Set() });
  assert.deepEqual(sum.map((x) => x.name), ["머리", "종합 상자", "요약 문장", "핵심 지표 표"]);
  for (const x of sum) {
    assert.deepEqual(x.bad, [], x.name);
    assert.ok(x.cells >= 1, x.name);
  }
});
test("expected_branches_compare", () => {
  assert.deepEqual(expectedBranches("cmp_change"), [
    "비교: 나빠짐 줄",
    "비교: 좋아짐 줄",
    "비교: 값 없음 줄",
    "비교 문장: 코드 문장",
    "비교: 오류 표 코드 칸",
    "비교: 덤벨 백분율",
    "비교: 쌍을 주지 않은 화면",
    "비교: 기준 run을 준 화면",
    "비교: 거꾸로 준 쌍",
  ]);
  assert.deepEqual(expectedBranches("cmp_steps"), [
    "비교: 한쪽에만 있는 단계(이후에 없음)",
    "비교: 한쪽에만 있는 단계(이전에 없음)",
    "비교: 참고용 상자",
    "비교: 거꾸로 준 쌍",
  ]);
  assert.deepEqual(expectedBranches("cmp_setup"), ["비교 문장: 준비 실패"]);
  assert.deepEqual(expectedBranches("cmp_over60"), ["비교: 변화율 계산 불가", "비교: 평균 이상"]);
  for (const id of ["cmp_change", "cmp_steps", "cmp_setup", "cmp_over60"]) for (const n of expectedBranches(id)) assert.ok(BRANCHES.includes(n), n);
});
test("expected_branches_cmp_crit", () => {
  const want = [
    "비교: 머리 적합",
    "비교: 머리 부적합",
    "비교: 판정이 바뀐 상자",
    "비교 문장: 판정이 바뀜",
    "비교 문장: 기준 모두 지킴",
    "비교: 기준 안으로",
    "비교: 거꾸로 준 쌍",
  ];
  assert.deepEqual(expectedBranches("cmp_crit"), want);
  for (const n of want) assert.ok(BRANCHES.includes(n), n);
});
test("branches_list_has_b2", () => {
  for (const n of [
    "비교: 머리 적합",
    "비교: 머리 부적합",
    "비교: 판정이 바뀐 상자",
    "비교 문장: 판정이 바뀜",
    "비교 문장: 판정 낱말 나란히",
    "비교 문장: 기준 모두 지킴",
    "비교: 기준 안으로",
    "비교: 기준 초과",
  ]) assert.ok(BRANCHES.includes(n), n);
});
test("compare_screen_crit_all_match", () => {
  const seen = new Set();
  const all = checkCompareScreen({ screen: screenCrit(), pair: pairCrit(), kind: "standard", seen });
  assert.equal(all.length, 8);
  for (const x of all) {
    assert.deepEqual(x.bad, [], x.name);
    assert.ok(x.cells >= 1, x.name);
  }
  assert.ok(seen.has("비교: 기준 안으로"));
});
test("branches_list_has_compare: every name the compare code records, read from its source, is in BRANCHES", () => {
  const dir = path.join(path.dirname(fileURLToPath(import.meta.url)), "../src");
  const recorded = new Set();
  for (const file of ["check-compare-head.mjs", "check-compare-tables.mjs", "cli.mjs"]) {
    const text = fs.readFileSync(path.join(dir, file), "utf8");
    for (const m of text.matchAll(/seen\.add\("([^"]+)"\)/gu)) recorded.add(m[1]);
  }
  const names = [...recorded].filter((n) => n.startsWith("비교"));
  assert.equal(names.length, 39);
  assert.deepEqual(names.filter((n) => !BRANCHES.includes(n)), []);
  // 흐름(cli.mjs)이 더하는 셋도 소스에서 읽혔다
  for (const n of ["비교: 쌍을 주지 않은 화면", "비교: 기준 run을 준 화면", "비교: 거꾸로 준 쌍"]) assert.ok(names.includes(n), n);
});
test("BRANCHES: the nineteen A1 branches, the twenty-five A2 ones and the thirty-nine compare ones, each once", () => {
  assert.equal(BRANCHES.length, 44 + 39);
  assert.equal(new Set(BRANCHES).size, 44 + 39);
  assert.equal(BRANCHES.filter((n) => n.startsWith("비교")).length, 39);
  assert.ok(!BRANCHES.includes("두 구간 속도 표"));
  // 문제 단계 문장은 칸을 맞대지 않으므로 갈래가 아니다
  assert.ok(!BRANCHES.includes("문장: 문제 단계"));
});
