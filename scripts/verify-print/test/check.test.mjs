import test from "node:test";
import assert from "node:assert/strict";
import { checkScreen, outOfScope, BRANCHES, missingBranches, expectedBranches } from "../src/check.mjs";
import { reportSteps, reportSetup, reportOver60, screenSteps, screenFull, setupFixture } from "./fixtures.mjs";

const RUN = "01M9DPMZ4M30YGTH0ETJD5C52E";
const check = (screen, report, kind, seen = new Set()) => checkScreen({ screen, report, runId: RUN, kind, seen });

test("checkScreen standard: eight bundles, summary: five", () => {
  const std = check(screenFull(), reportSteps(), "standard");
  assert.deepEqual(std.map((b) => b.name), [
    "측정 식별",
    "다른 기준 줄",
    "지표 칸",
    "판정 상자",
    "단계별 결과 표",
    "응답 시간 통계 표",
    "준비 스텝 표",
    "응답 속도 구간 표",
  ]);
  for (const b of std) {
    assert.deepEqual(b.bad, [], b.name);
    assert.ok(b.cells >= 1, b.name);
  }
  // 리포트에 없어야 하는 절은 「절이 없음」을 맞댄 칸 1개
  assert.equal(std[6].cells, 1);
  const sum = check(screenSteps(), reportSteps(), "summary");
  assert.deepEqual(sum.map((b) => b.name), ["측정 식별", "다른 기준 줄", "지표 칸", "판정 상자", "단계별 결과 표"]);
  for (const b of sum) assert.deepEqual(b.bad, [], b.name);
});
test("checkScreen standard: a setup report brings the setup table in", () => {
  const screen = { ...screenFull(), ...setupFixture() };
  const std = check(screen, reportSetup(), "standard");
  for (const b of std) assert.deepEqual(b.bad, [], b.name);
  assert.ok(std[6].cells > 1);
});
test("checkScreen: a missing statistics section is one bad line in its own bundle", () => {
  const screen = screenFull();
  screen.stats = null;
  const std = check(screen, reportSteps(), "standard");
  assert.equal(std[5].bad.length, 1);
  assert.equal(std.filter((b) => b.bad.length > 0).length, 1);
});
test("checkScreen: the over60 report records the three awaited branches", () => {
  const screen = screenFull();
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
  assert.ok(outOfScope({ status: "completed", profile: { criteria: { max_p95_ms: 1 } } }, reportSteps()));
  assert.ok(outOfScope({ status: "completed", profile: {} }, { ...reportSteps(), stair: {} }));
});
test("outOfScope: zero requests and every criteria field", () => {
  const zero = reportSteps();
  zero.summary.count = 0;
  assert.ok(outOfScope({ status: "completed", profile: {} }, zero));
  assert.equal(outOfScope({ status: "completed", profile: {} }, reportSteps()), null);
  assert.equal(outOfScope({ status: "completed" }, reportSteps()), null);
  const fields = [
    "max_mean_ms", "max_max_ms", "max_p50_ms", "max_p95_ms", "max_p99_ms", "max_error_rate",
    "min_rps", "max_4xx_rate", "max_5xx_rate", "max_4xx_count", "max_5xx_count", "min_window_rps",
  ];
  for (const f of fields) {
    assert.ok(outOfScope({ status: "completed", profile: { criteria: { [f]: 0 } } }, reportSteps()), f);
  }
  const profile = (criteria) => ({ status: "completed", profile: { criteria } });
  assert.ok(outOfScope(profile({ max_percentiles_ms: [{ percentile: 90, max_ms: 1 }] }), reportSteps()));
  assert.ok(outOfScope(profile({ step_criteria: [{ metric: "p95_ms", op: "max", threshold: 1, target: "c" }] }), reportSteps()));
  // 빈 배열·null·경고 전용 칸은 기준이 아니다
  assert.equal(outOfScope(profile({ max_percentiles_ms: [], step_criteria: [], max_p95_ms: null, rps_warmup_seconds: 5 }), reportSteps()), null);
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
test("BRANCHES is the nineteen branches the checker compares, each once", () => {
  assert.equal(BRANCHES.length, 19);
  assert.equal(new Set(BRANCHES).size, 19);
  assert.ok(!BRANCHES.includes("두 구간 속도 표"));
  for (const n of expectedBranches("over60")) assert.ok(BRANCHES.includes(n), n);
});
