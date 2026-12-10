import test from "node:test";
import assert from "node:assert/strict";
import { W } from "../src/words.mjs";
import { scenarioSteps } from "../src/steps.mjs";
import { checkStepTable, checkStatsTable, checkSetupTable, checkSpeedTable } from "../src/check-tables.mjs";
import { reportSteps, reportSetup, reportOver60, screenSteps, screenFull, statsTable, speedTable, setupFixture } from "./fixtures.mjs";

const stepsOf = (r) => scenarioSteps(r.scenario_yaml);
const step = (s, r = reportSteps(), kind = "standard", seen = new Set()) => checkStepTable(s, r, stepsOf(r), kind, seen);
const stats = (s, r = reportSteps(), seen = new Set()) => checkStatsTable(s, r, stepsOf(r), "standard", seen);
const speed = (s, r = reportSteps(), seen = new Set(), criteria = undefined) => checkSpeedTable(s, r, stepsOf(r), "standard", seen, criteria);
const setup = (s, r = reportSetup(), seen = new Set()) => checkSetupTable(s, r, stepsOf(r), "standard", seen);
const setupScreen = () => ({ ...screenFull(), ...setupFixture() });
const noBad = (b) => assert.deepEqual(b.bad, []);

test("step table: all cells match", () => {
  const b = step(screenSteps());
  noBad(b);
  assert.equal(b.cells, 15); // 3줄 × (요청 수·95%·2xx·500) + 「오류 10.0%」 1 + 줄 수 1 + 코드 덮기 1
});
test("step table: one wrong count", () => {
  const s = screenSteps();
  s.steps.rows[2].cells[3] = "22";
  const b = step(s);
  assert.equal(b.bad.length, 1);
  assert.equal(b.bad[0].expected, "21");
  assert.equal(b.bad[0].shown, "22");
});
test("rows_missing_and_extra", () => {
  const miss = screenSteps();
  miss.steps.rows.pop();
  const m = step(miss);
  assert.equal(m.bad.length, 1);
  assert.equal(m.bad[0].where, "줄이 없음: c");
  const extra = screenSteps();
  extra.steps.rows.push({ name: "④ ghost", cells: ["5", "–", "5", "–", ""], smalls: [[], [], [], [], []] });
  const e = step(extra);
  assert.equal(e.bad.length, 1);
  assert.equal(e.bad[0].where, "남는 줄: ④ ghost");
});
test("fragment_missing: a table cut short is a mismatch", () => {
  const s = screenSteps();
  s.steps.rows = s.steps.rows.slice(0, 1);
  const b = step(s);
  assert.deepEqual(b.bad.map((x) => x.where), ["줄이 없음: b", "줄이 없음: c"]);
});
test("step table: section missing", () => {
  const s = screenSteps();
  s.steps = null;
  const b = step(s);
  assert.equal(b.bad.length, 1);
  assert.equal(b.cells, 1);
});
test("step table: uncovered code", () => {
  const s = screenSteps();
  s.steps.headers.splice(3, 1);
  s.steps.rows.forEach((r) => {
    r.cells.splice(3, 1);
    r.smalls.splice(3, 1);
  });
  const b = step(s);
  assert.deepEqual(b.bad.map((x) => x.where), ["코드 칸이 없음: 500"]);
});
test("step table: p95 dash when the sample has no requests", () => {
  const r = reportSteps();
  r.steps[2].error_count = 210; // 통과한 요청 없음
  const s = screenSteps();
  s.steps.rows[2].cells[1] = W.dash;
  const seen = new Set();
  const b = step(s, r, "standard", seen);
  assert.ok(!b.bad.some((x) => x.where.includes("95%")));
  assert.ok(seen.has("표본 없는 95% 칸"));
  // 같은 줄에 값을 찍으면 불일치
  s.steps.rows[2].cells[1] = "0.04초";
  const bad = step(s, r).bad.filter((x) => x.where.includes("95%"));
  assert.equal(bad.length, 1);
  assert.equal(bad[0].expected, W.dash);
});
test("step table: p95 under 1ms, 59.9s and 60s record their branches", () => {
  const seen = new Set();
  const r = reportSteps();
  r.steps[0].p95_ms = 0.4;
  r.steps[1].p95_ms = 59900;
  r.steps[2].p95_ms = 60000;
  const s = screenSteps();
  s.steps.rows[0].cells[1] = W.msUnderOne;
  s.steps.rows[1].cells[1] = W.secUnit("59.9");
  s.steps.rows[2].cells[1] = W.capSec;
  const b = step(s, r, "standard", seen);
  assert.ok(!b.bad.some((x) => x.where.includes("95%")));
  for (const name of ["1ms 미만", "59.9초", "60초 이상"]) assert.ok(seen.has(name), name);
});
test("folded column sums the codes in its footnote", () => {
  const r = reportSteps();
  r.steps[2].status_counts = { 200: 189, 401: 3, 403: 2 };
  r.steps[2].error_count = 5;
  const mk = () => {
    const s = screenSteps();
    s.steps.headers[3] = "기타 4xx";
    s.steps.rows[2].cells[3] = "5";
    s.steps.rows[2].smalls[4] = [W.errorSmall("2.4%")];
    s.foldNotes = ["※ 기타 4xx: 401 3건 · 403 2건"];
    return s;
  };
  const seen = new Set();
  const ok = step(mk(), r, "standard", seen);
  assert.ok(!ok.bad.some((x) => x.where.includes("기타 4xx")));
  assert.ok(seen.has("접힌 코드 칸"));
  const wrong = mk();
  wrong.steps.rows[2].cells[3] = "4";
  assert.equal(step(wrong, r).bad.filter((x) => x.where.includes("기타 4xx")).length, 1);
  const noNote = mk();
  noNote.foldNotes = [];
  const seen2 = new Set();
  const n = step(noNote, r, "standard", seen2);
  assert.ok(!seen2.has("접힌 코드 칸"));
  assert.equal(n.cells, ok.cells - 3 - 2 + 1); // 세 줄의 접힌 칸과 각주의 두 건수 칸이 빠지고, 각주가 없다는 맞댐 1칸이 더해진다
  assert.ok(n.bad.some((x) => x.where === "각주가 없음: 기타 4xx"));
  assert.ok(n.bad.some((x) => x.where === "코드 칸이 없음: 401"));
});
test("not-sent and no-response columns are compared and recorded", () => {
  const r = reportSteps();
  r.steps[1].not_sent = 4;
  r.steps[1].count = 214;
  r.steps[1].status_counts = { 200: 206, 0: 4 };
  r.steps[1].error_count = 4;
  const s = screenSteps();
  s.steps.headers.splice(4, 0, W.colNone, W.colNotSent);
  s.steps.rows[0].cells.splice(4, 0, W.dash, W.dash);
  s.steps.rows[1].cells.splice(4, 0, "4", "4");
  s.steps.rows[2].cells.splice(4, 0, W.dash, W.dash);
  s.steps.rows.forEach((r) => r.smalls.splice(4, 0, [], []));
  s.steps.rows[1].cells[0] = "214";
  s.steps.rows[1].cells[2] = "206";
  s.steps.rows[1].smalls[6] = [W.errorSmall("1.9%")];
  const seen = new Set();
  const b = step(s, r, "standard", seen);
  noBad(b);
  assert.ok(seen.has("응답 없음 칸"));
  assert.ok(seen.has("보내지 않음 칸"));
  s.steps.rows[1].cells[5] = "3";
  assert.equal(step(s, r).bad.length, 1);
});
test("residual column is skipped", () => {
  const s = screenSteps();
  s.steps.headers.splice(4, 0, W.colResidual);
  s.steps.rows.forEach((r) => {
    r.cells.splice(4, 0, "999");
    r.smalls.splice(4, 0, []);
  });
  const b = step(s);
  noBad(b);
  assert.equal(b.cells, 15);
});
test("summary edition: shown rows only, remainder count", () => {
  const mk = (remainder) => {
    const s = screenSteps();
    s.steps.rows = s.steps.rows.slice(1);
    s.remainder = remainder;
    return s;
  };
  const seen = new Set();
  const ok = step(mk("나머지 1개 단계: 모두 정상"), reportSteps(), "summary", seen);
  noBad(ok);
  assert.ok(seen.has("요약판 나머지 줄"));
  assert.ok(ok.cells >= 1);
  const typed = step(mk("나머지 1개 단계: 오류 1 (전체 목록은 표준판)"), reportSteps(), "summary");
  noBad(typed);
  const wrong = step(mk("나머지 2개 단계: 모두 정상"), reportSteps(), "summary");
  assert.equal(wrong.bad.length, 1);
  const none = step(mk(null), reportSteps(), "summary");
  assert.equal(none.bad.length, 1);
  // 모든 줄이 보이는데 나머지 줄이 있으면 불일치, 없으면 일치
  const full = screenSteps();
  noBad(step(full, reportSteps(), "summary"));
  full.remainder = "나머지 1개 단계: 모두 정상";
  assert.equal(step(full, reportSteps(), "summary").bad.length, 1);
  // 줄이 하나도 없으면 불일치
  const empty = mk(null);
  empty.steps.rows = [];
  empty.remainder = "나머지 3개 단계: 모두 정상";
  assert.ok(step(empty, reportSteps(), "summary").bad.some((x) => x.where === "보이는 줄이 없음"));
});
test("summary edition: a folded column without footnote is not compared", () => {
  const r = reportSteps();
  r.steps[2].status_counts = { 200: 189, 401: 3, 403: 2 };
  const s = screenSteps();
  s.steps.headers[3] = "기타 4xx";
  s.steps.rows[2].cells[3] = "999";
  const seen = new Set();
  const b = step(s, r, "summary", seen);
  assert.ok(!b.bad.some((x) => x.where.includes("기타 4xx")));
  assert.ok(!seen.has("접힌 코드 칸"));
});
test("step table: a scenario step absent from the report is a zero row, not an extra row", () => {
  const r = reportSteps();
  r.scenario_yaml += `  - id: d
    name: d
    type: http
    request: { method: GET, url: u }
`;
  const s = screenSteps();
  s.steps.rows.push({ name: "④ d", cells: ["0", W.dash, W.dash, W.dash, "– 실행 안 됨"], smalls: [[], [], [], [], []] });
  noBad(step(s, r));
  // 값이 있으면 불일치(요청 수·95%·2xx)
  s.steps.rows[3].cells = ["7", "8ms", "7", W.dash, "–"];
  assert.equal(step(s, r).bad.length, 3);
  // 줄 자체가 없어도 된다
  const t = screenSteps();
  noBad(step(t, r));
});
test("step table: an erroring row without the 오류 N% small text is a mismatch, and a clean row with it too", () => {
  const s = screenSteps();
  s.steps.rows[2].smalls[4] = [];
  assert.equal(step(s).bad.length, 1);
  const t = screenSteps();
  t.steps.rows[0].smalls[4] = [W.errorSmall("10.0%")];
  assert.equal(step(t).bad.length, 1);
  const u = screenSteps();
  u.steps.rows[2].smalls[4] = [W.errorSmall("9.9%")];
  const bad = step(u).bad;
  assert.equal(bad.length, 1);
  assert.equal(bad[0].expected, "오류 10.0%");
});
test("step table: error percent under 0.1% records its branch", () => {
  const r = reportSteps();
  r.steps[0].count = 10000;
  r.steps[0].error_count = 1;
  r.steps[0].status_counts = { 200: 9999, 500: 1 };
  const s = screenSteps();
  s.steps.rows[0].cells = ["10,000", "8ms", "9,999", "1", "▲ 오류 있음"];
  s.steps.rows[0].smalls[4] = [W.errorSmall(W.pctUnderTenth)];
  const seen = new Set();
  noBad(step(s, r, "standard", seen));
  assert.ok(seen.has("0.1% 미만"));
});
test("continued table records the branch", () => {
  const s = screenSteps();
  s.steps.fragments = 2;
  const seen = new Set();
  noBad(step(s, reportSteps(), "standard", seen));
  assert.ok(seen.has("이어진 표"));
  assert.ok(seen.has("단계별 결과 줄"));
});
test("step table: same-named steps pair by order", () => {
  const r = reportSteps();
  r.scenario_yaml = r.scenario_yaml.replace("name: b", "name: a");
  const s = screenSteps();
  s.steps.rows[1].name = "② a";
  noBad(step(s, r));
});

test("stats table: eight cells per row and the total row", () => {
  const seen = new Set();
  const b = stats(screenFull(), reportSteps(), seen);
  noBad(b);
  assert.equal(b.cells, 33); // 4줄 × 8칸 + 줄 수 1
  assert.ok(seen.has("µs 칸"));
});
test("stats table: floor vs round", () => {
  const r = reportSteps();
  r.steps[2].stats.p95_us = 43999;
  r.steps[2].stats.mean_us = 22500;
  const s = screenFull();
  s.stats.rows[2].cells[4] = "43";
  s.stats.rows[2].cells[1] = "23";
  noBad(stats(s, r));
  s.stats.rows[2].cells[4] = "44";
  const b = stats(s, r);
  assert.equal(b.bad.length, 1);
  assert.equal(b.bad[0].expected, "43");
  s.stats.rows[2].cells[4] = "43";
  s.stats.rows[2].cells[1] = "22";
  assert.equal(stats(s, r).bad[0].expected, "23");
});
test("stats table: a 60-second cell is compared against the NBSP-free word", () => {
  const r = reportOver60();
  const s = screenFull();
  s.stats.rows[2].cells[6] = "≥ 60,000";
  s.stats.rows[3].cells[6] = "≥ 60,000";
  const seen = new Set();
  noBad(stats(s, r, seen));
  assert.ok(seen.has("통계 60초 칸"));
  s.stats.rows[2].cells[6] = "86";
  assert.equal(stats(s, r).bad.length, 1);
});
test("stats table: rows without sample are eight dashes, section absent when none", () => {
  // c 줄만 통과한 요청이 없다: 여덟 칸이 모두 「–」여야 한다(합계 줄은 값이 있다).
  const r = reportSteps();
  r.steps[2].error_count = 210;
  const s = screenFull();
  s.stats.rows[2].cells = Array(8).fill(W.dash);
  const seen = new Set();
  noBad(stats(s, r, seen));
  assert.ok(seen.has("표본 없는 통계 줄"));
  const withValues = screenFull();
  assert.equal(stats(withValues, r).bad.length, 8);
  // 모든 줄에 표본이 없으면 절이 없어야 한다.
  const none = reportSteps();
  for (const st of none.steps) st.error_count = st.count;
  none.summary.errors = none.summary.count;
  const absent = screenFull();
  absent.stats = null;
  const b = stats(absent, none);
  noBad(b);
  assert.equal(b.cells, 1);
  const shown = screenFull();
  assert.equal(stats(shown, none).bad.length, 1);
});
test("stats table: a step without stats object is eight dashes", () => {
  const r = reportSteps();
  delete r.steps[0].stats;
  const s = screenFull();
  s.stats.rows[0].cells = Array(8).fill(W.dash);
  noBad(stats(s, r));
});

test("setup table: lead numbers, rows, codes, kinds", () => {
  const seen = new Set();
  const b = setup(setupScreen(), reportSetup(), seen);
  noBad(b);
  assert.ok(seen.has("준비 스텝 표"));
  // 머리 문장 수 4(합·마친·실패·끊긴=0은 문장에 없음 → 합·마친·실패 3) + 줄 수 1 + 줄마다 6칸 × 2 + 종류 1
  assert.equal(b.cells, 3 + 1 + 12 + 1);
  const s = setupScreen();
  s.setupLead = s.setupLead.replace("2명이 실패", "1명이 실패");
  const lead = setup(s).bad;
  assert.equal(lead.length, 1);
  assert.equal(lead[0].where, "준비 스텝 머리 문장의 수 3");
  assert.equal(lead[0].expected, "2");
});
test("setup table: the all-done lead has only the ok count", () => {
  const r = reportSetup();
  r.setup.ok = 5;
  r.setup.failed = 0;
  r.setup.steps[1].errors = 0;
  r.setup.steps[1].failure_kinds = {};
  r.setup.steps[1].status_counts = { 200: 5 };
  r.setup.steps[1].p95_ms = 20;
  r.setup.steps[1].max_ms = 21;
  const s = setupScreen();
  s.setupLead =
    "가상 사용자 5명이 모두 준비를 마쳤습니다. 준비 스텝은 사용자마다 한 번 실행하며, 위 단계별 결과와 요약 숫자에는 들어가지 않습니다.";
  s.setupKinds = null;
  s.setup.rows[1].cells = ["5", "0", "8", "20", "21", "200: 5"];
  noBad(setup(s, r));
  // 닫힌 모델 run에 열린 모델의 문장은 불일치, 열린 모델 run(target_rps)이면 일치
  s.setupLead =
    "슬롯 5개가 모두 준비를 마쳤습니다. 준비 스텝은 슬롯마다 한 번 실행하며, 위 단계별 결과와 요약 숫자에는 들어가지 않습니다.";
  assert.equal(setup(s, r).bad.length, 1);
  r.run.profile = { target_rps: 5 };
  noBad(setup(s, r));
  s.setupLead =
    "가상 사용자 5명이 모두 준비를 마쳤습니다. 준비 스텝은 사용자마다 한 번 실행하며, 위 단계별 결과와 요약 숫자에는 들어가지 않습니다.";
  assert.equal(setup(s, r).bad.length, 1);
  // 판정 규칙은 loadModel.ts deriveLoadMode와 같다: stair·steady.target·stages는 열림, vu_stages가 있으면 닫힘
  for (const [profile, open] of [
    [{ stair: {} }, true],
    [{ steady: { target: 3 } }, true],
    [{ steady: {} }, false],
    [{ steady: {}, target_rps: 2 }, true],
    [{ vu_stages: [{ target: 1, duration_seconds: 1 }], target_rps: 2 }, false],
    [{ stages: [{ target: 1, duration_seconds: 1 }] }, true],
    [{}, false],
  ]) {
    r.run.profile = profile;
    s.setupLead = open
      ? "슬롯 5개가 모두 준비를 마쳤습니다. 준비 스텝은 슬롯마다 한 번 실행하며, 위 단계별 결과와 요약 숫자에는 들어가지 않습니다."
      : "가상 사용자 5명이 모두 준비를 마쳤습니다. 준비 스텝은 사용자마다 한 번 실행하며, 위 단계별 결과와 요약 숫자에는 들어가지 않습니다.";
    noBad(setup(s, r));
  }
  // 꼴이 다른 문장은 한 줄 불일치
  s.setupLead = "준비를 마쳤습니다.";
  assert.equal(setup(s, r).bad.length, 1);
});
test("setup table: interrupted count appears in the lead", () => {
  const r = reportSetup();
  r.setup = { ...r.setup, ok: 3, failed: 0, interrupted: 2 };
  r.setup.steps[1].failure_kinds = {};
  const s = setupScreen();
  s.setupLead =
    "가상 사용자 5명 중 3명이 준비를 마쳤습니다. 2명은 준비 도중 측정이 끝났습니다. 준비 스텝은 사용자마다 한 번 실행하며, 위 단계별 결과와 요약 숫자에는 들어가지 않습니다.";
  s.setupKinds = null;
  noBad(setup(s, r));
});
test("setup table: an unknown kind word and a wrong kind count are mismatches", () => {
  const s = setupScreen();
  s.setupKinds = "실패 종류: 처음 보는 낱말 2";
  const b = setup(s);
  assert.deepEqual(b.bad.map((x) => x.where), ["실패 종류: 연결 거부", "남는 실패 종류: 처음 보는 낱말"]);
  const t = setupScreen();
  t.setupKinds = "실패 종류: 연결 거부 3";
  assert.equal(setup(t).bad.length, 1);
  const u = setupScreen();
  u.setupKinds = null;
  assert.equal(setup(u).bad.length, 1);
  // 두 종류: 열쇠 글자 순서로 나열된다
  const r = reportSetup();
  r.setup.steps[0].failure_kinds = { timeout: 1 };
  const v = setupScreen();
  v.setupKinds = "실패 종류: 연결 거부 2 · 요청 타임아웃 1";
  noBad(setup(v, r));
  const w = setupScreen();
  w.setupKinds = "실패 종류: 연결 거부 2";
  assert.equal(setup(w, r).bad.length, 1);
});
test("setup table: must be absent without report.setup", () => {
  const r = reportSteps();
  const plain = { ...screenFull(), setup: null, setupLead: null, setupKinds: null };
  const b = setup(plain, r);
  noBad(b);
  assert.equal(b.cells, 1);
  const s = setupScreen();
  assert.equal(setup(s, r).bad.length, 1);
  const t = { ...plain, setupLead: "가상 사용자 1명이 모두 준비를 마쳤습니다." };
  assert.equal(setup(t, r).bad.length, 1);
});

test("speed table: denominator is the band sum, fail cell is error rate", () => {
  // c: fast 189, within 0, over 0 → 「100.0%」「0.0%」「0.0%」, 실패 「▲ 10.0%」 → ▲를 떼고 「10.0%」
  const b = speed(screenFull());
  noBad(b);
  assert.equal(b.cells, 4 * 4 + 2 + 1); // 4줄 × (구간 3 + 실패 1) + 머리글 경계 2 + 줄 수 1
  const r = reportSteps();
  r.speed_bands.steps[2].fast = 100;
  r.speed_bands.steps[2].within = 80;
  r.speed_bands.steps[2].over = 20; // 합 200, count 210과 다르다
  const s = screenFull();
  s.speed.rows[2].cells = ["", "50.0%", "40.0%", "10.0%", "▲ 10.0%"];
  noBad(speed(s, r));
  s.speed.rows[2].cells[1] = "47.6%"; // 분모를 count(210)로 잡은 값
  assert.equal(speed(s, r).bad.length, 1);
});
test("speed table: star in a no-criteria run is a mismatch", () => {
  const s = screenFull();
  s.speed.rows[2].cells[3] = "0.0%*";
  const b = speed(s);
  assert.equal(b.bad.length, 1);
  assert.equal(b.bad[0].shown, "0.0%*");
  const t = screenFull();
  t.speed.rows[2].cells[4] = "▲ 10.0%*";
  assert.equal(speed(t).bad.length, 1);
});
test("speed table: must be absent without speed_bands", () => {
  const r = reportSteps();
  delete r.speed_bands;
  const s = screenFull();
  s.speed = null;
  const b = speed(s, r);
  noBad(b);
  assert.equal(b.cells, 1);
  assert.equal(speed(screenFull(), r).bad.length, 1);
});
test("speed table: a step without a band row is all long dashes, not a missing row", () => {
  const r = reportSteps();
  r.speed_bands.steps = r.speed_bands.steps.filter((x) => x.step_id !== "c");
  r.speed_bands.overall.fast = 420;
  const s = screenFull();
  s.speed.rows[2].cells = ["", W.speedDash, W.speedDash, W.speedDash, "▲ 10.0%"];
  s.speed.rows[3].cells = ["", "100.0%", "0.0%", "0.0%", "3.3%"];
  const seen = new Set();
  noBad(speed(s, r, seen));
  assert.ok(seen.has("빈 속도 구간 줄"));
  s.speed.rows[2].cells[1] = W.dash; // 짧은 줄표
  const b = speed(s, r);
  assert.equal(b.bad.length, 1);
  assert.equal(b.bad[0].expected, W.speedDash);
});
// ---- 기준을 건 시험·두 구간 표·합친 칸(verify-print A2 Task 5). 화면 글자는 손으로 적었다. ----
const withBands = (r, slowMs, basis) => {
  r.speed_bands.overall = { ...r.speed_bands.overall, slow_ms: slowMs, basis };
  r.speed_bands.steps.forEach((x) => Object.assign(x, { slow_ms: slowMs, basis }));
  return r;
};
const headerOf = (s, b) => {
  s.speed.headers[2] = `1초–${b}`;
  s.speed.headers[3] = `${b} 초과`;
  return s;
};

test("speed_three_band_with_criteria: over cell and fail cell pair with the criteria", () => {
  const r = withBands(reportSteps(), 5000, "p95");
  const s = headerOf(screenFull(), "5초");
  const criteria = { max_p95_ms: 5000, max_error_rate: 0.5 };
  const seen = new Set();
  const b = speed(s, r, seen, criteria);
  noBad(b);
  assert.equal(b.cells, 4 * 4 + 2 + 1);
  assert.ok(seen.has("속도 구간 판정 쌍 칸"));
  // c 줄 초과 32건 / 630건 = 5.079…% → 「5.1%」
  const r32 = withBands(reportSteps(), 5000, "p95");
  Object.assign(r32.speed_bands.steps[2], { fast: 598, within: 0, over: 32 });
  const s32 = headerOf(screenFull(), "5초");
  s32.speed.rows[2].cells = ["", "94.9%", "0.0%", "5.1%", "▲ 10.0%"];
  noBad(speed(s32, r32, new Set(), criteria));
  s32.speed.rows[2].cells[3] = "5.0%";
  assert.equal(speed(s32, r32, new Set(), criteria).bad.length, 1);
  // 31건 / 630건 = 4.92…% → 「4.9%」
  const r31 = withBands(reportSteps(), 5000, "p95");
  Object.assign(r31.speed_bands.steps[2], { fast: 599, within: 0, over: 31 });
  const s31 = headerOf(screenFull(), "5초");
  s31.speed.rows[2].cells = ["", "95.1%", "0.0%", "4.9%", "▲ 10.0%"];
  noBad(speed(s31, r31, new Set(), criteria));
  s31.speed.rows[2].cells[3] = "5.0%";
  assert.equal(speed(s31, r31, new Set(), criteria).bad.length, 1);
});
test("speed_pair_digits_grow: the over cell grows digits until it differs from the allowance", () => {
  const r = withBands(reportSteps(), 3000, "p95");
  Object.assign(r.speed_bands.steps[2], { fast: 94996, within: 0, over: 5004 });
  const s = screenFull();
  s.speed.rows[2].cells = ["", "95.0%", "0.0%", "5.004%", "▲ 10.0%"];
  const seen = new Set();
  noBad(speed(s, r, seen));
  assert.ok(seen.has("판정 쌍 자릿수 늘림"));
  s.speed.rows[2].cells[3] = "5.0%";
  const b = speed(s, r);
  assert.equal(b.bad.length, 1);
  assert.equal(b.bad[0].expected, "5.004%");
});
test("speed_star_missing: a fail rate that equals the limit to six digits carries a star", () => {
  const criteria = { max_error_rate: 0.1000000001 };
  const s = screenFull();
  s.speed.rows[2].cells[4] = "▲ 10.0%*";
  const seen = new Set();
  noBad(speed(s, reportSteps(), seen, criteria));
  assert.ok(seen.has("판정 쌍 꼬리 표시"));
  s.speed.rows[2].cells[4] = "▲ 10.0%";
  const b = speed(s, reportSteps(), new Set(), criteria);
  assert.equal(b.bad.length, 1);
  assert.equal(b.bad[0].expected, "10.0%*");
});
test("speed_star_without_criteria: a star on a cell that has no criteria is a mismatch", () => {
  const s = screenFull();
  s.speed.rows[1].cells[3] = "0.0%*";
  assert.equal(speed(s).bad.length, 1);
  const t = screenFull();
  t.speed.rows[1].cells[4] = "0.0%*";
  assert.equal(speed(t).bad.length, 1);
});
test("speed_step_error_limit: only the step with its own error_rate criterion shows a pair text", () => {
  const r = reportSteps();
  r.steps[0].error_count = 7; // a: 7 / 210 = 3.333…%
  const criteria = { step_criteria: [{ op: "max", target: "a", metric: "error_rate", threshold: 0.0333 }] };
  const s = screenFull();
  s.speed.rows[0].cells[4] = "3.333%";
  noBad(speed(s, r, new Set(), criteria));
  s.speed.rows[0].cells[4] = "3.3%";
  const b = speed(s, r, new Set(), criteria);
  assert.equal(b.bad.length, 1);
  assert.equal(b.bad[0].expected, "3.333%");
  // 기준이 없으면 같은 줄도 소수 첫째 자리
  assert.equal(speed(s, r).bad.length, 0);
});
test("speed_two_band: every row has fast null, so the table has within / over / fail only", () => {
  const r = withBands(reportSteps(), 1, "p95");
  r.speed_bands.overall = { ...r.speed_bands.overall, fast: null, within: 609 };
  r.speed_bands.steps.forEach((x) => Object.assign(x, { fast: null, within: x.fast }));
  const row = (name, cells) => ({ name, cells, smalls: cells.map(() => []) });
  const s = screenFull();
  s.speed = {
    headers: ["응답 속도 비율", "1ms 이내", "1ms 초과", "실패"],
    rows: [
      row("① a", ["", "100.0%", "0.0%", "0.0%"]),
      row("② b", ["", "100.0%", "0.0%", "0.0%"]),
      row("③ c", ["", "100.0%", "0.0%", "▲ 10.0%"]),
      row("모든 단계", ["", "100.0%", "0.0%", "3.3%"]),
    ],
    fragments: 1,
  };
  const seen = new Set();
  const b = speed(s, r, seen);
  noBad(b);
  assert.ok(seen.has("두 구간 표"));
  assert.equal(b.cells, 4 * 3 + 2 + 1);
  s.speed.rows[1].cells[1] = "99.0%";
  assert.equal(speed(s, r).bad.length, 1);
  s.speed.rows[1].cells[1] = "100.0%";
  s.speed.headers[2] = "2ms 초과";
  assert.equal(speed(s, r).bad.length, 1);
  // 머리글을 읽지 못해 구간 칸을 맞대지 않았으면 「두 구간 표」를 나왔다고 세지 않는다
  s.speed.headers[2] = "1ms 초과";
  s.speed.headers[0] = "응답 비율";
  const unread = new Set();
  const broken = speed(s, r, unread);
  assert.equal(broken.bad.length, 1);
  assert.ok(!unread.has("두 구간 표"));
});
test("speed_merged_row / speed_merged_row_empty: a row with fast null in a three-band table is one merged cell", () => {
  const r = withBands(reportSteps(), 500, "default");
  Object.assign(r.speed_bands.steps[2], { fast: null, within: 189, over: 21 });
  const s = headerOf(screenFull(), "500ms");
  s.speed.rows[2].cells = ["", "500ms 이내 90.0%", "", "10.0%", "▲ 10.0%"];
  const seen = new Set();
  noBad(speed(s, r, seen));
  assert.ok(seen.has("합친 구간 칸"));
  s.speed.rows[2].cells[2] = "0.0%";
  assert.equal(speed(s, r).bad.length, 1);
  // 구간 건수가 모두 0이면 합친 칸이 아니라 「—」 셋
  const e = withBands(reportSteps(), 500, "default");
  Object.assign(e.speed_bands.steps[2], { fast: null, within: 0, over: 0 });
  const t = headerOf(screenFull(), "500ms");
  const dash = W.speedDash;
  t.speed.rows[2].cells = ["", dash, dash, dash, "▲ 10.0%"];
  const seenE = new Set();
  noBad(speed(t, e, seenE));
  assert.ok(!seenE.has("합친 구간 칸"));
  t.speed.rows[2].cells = ["", "500ms 이내 0.0%", "", dash, "▲ 10.0%"];
  assert.ok(speed(t, e).bad.length >= 1);
});
test("speed_mixed_boundaries_skip_header: no header boundary comparison when rows differ", () => {
  const r = reportSteps();
  r.speed_bands.steps[0].slow_ms = 1000;
  const s = screenFull();
  s.speed.headers[2] = "아무 글자";
  s.speed.headers[3] = "아무 글자 초과";
  const b = speed(s, r);
  noBad(b);
  assert.equal(b.cells, 4 * 4 + 1);
});
test("speed_no_criteria_unchanged: the A1 call with five arguments still passes", () => {
  noBad(checkSpeedTable(screenFull(), reportSteps(), stepsOf(reportSteps()), "standard", new Set()));
});
test("speed table: a step that did not run has a long dash in the fail cell too", () => {
  const r = reportSteps();
  r.scenario_yaml += `  - id: d
    name: d
    type: http
    request: { method: GET, url: u }
`;
  const s = screenFull();
  const dash = W.speedDash;
  s.speed.rows.splice(3, 0, { name: "④ d", cells: ["", dash, dash, dash, dash], smalls: [[], [], [], [], []] });
  noBad(speed(s, r));
  s.speed.rows[3].cells[4] = "0.0%";
  const b = speed(s, r);
  assert.equal(b.bad.length, 1);
  assert.equal(b.bad[0].expected, W.speedDash);
});
test("speed table: header boundary text", () => {
  const s = screenFull();
  s.speed.headers[2] = "1초–2초";
  assert.equal(speed(s).bad.length, 1);
  const r = reportSteps();
  r.speed_bands.overall.slow_ms = 1500;
  r.speed_bands.steps.forEach((x) => (x.slow_ms = 1500));
  const t = screenFull();
  t.speed.headers[2] = "1초–1,500ms";
  t.speed.headers[3] = "1,500ms 초과";
  noBad(speed(t, r));
  // µs 경계가 있으면 그것이 이긴다
  r.speed_bands.overall.slow_us = 2_500_000;
  r.speed_bands.steps.forEach((x) => (x.slow_us = 2_500_000));
  t.speed.headers[2] = "1초–2,500ms";
  t.speed.headers[3] = "2,500ms 초과";
  noBad(speed(t, r));
});
test("speed table: step rows missing the ✕ prefix pair by name", () => {
  const s = screenFull();
  s.speed.rows[2].name = "✕ ③ c";
  noBad(speed(s));
});

// R39 — 통계·속도 구간·준비 스텝 표마다: 값 하나가 다름 / 줄이 빠짐 / 줄이 남음 / 절이 없음 → 각각 불일치
const R39 = [
  ["stats", () => reportSteps(), (s, r) => stats(s, r), "stats", (s) => (s.stats.rows[1].cells[3] = "99")],
  ["speed", () => reportSteps(), (s, r) => speed(s, r), "speed", (s) => (s.speed.rows[1].cells[2] = "9.9%")],
  ["setup", () => reportSetup(), (s, r) => setup(s, r), "setup", (s) => (s.setup.rows[1].cells[0] = "6")],
];
for (const [name, mkReport, check, key, corrupt] of R39) {
  test(`${name} table: wrong value / missing row / extra row / missing section are mismatches`, () => {
    const mk = () => setupScreen();
    // 일치
    noBad(check(mk(), mkReport()));
    // 값 하나가 다름: 그 칸 하나만
    const wrong = mk();
    corrupt(wrong);
    assert.equal(check(wrong, mkReport()).bad.length, 1, "wrong value");
    // 줄이 빠짐
    const miss = mk();
    miss[key].rows.splice(1, 1);
    const m = check(miss, mkReport());
    assert.equal(m.bad.length, 1, "missing row");
    assert.ok(m.bad[0].where.startsWith("줄이 없음"));
    // 줄이 남음
    const extra = mk();
    const ghost = structuredClone(extra[key].rows[0]);
    ghost.name = "9 ghost";
    extra[key].rows.push(ghost);
    const e = check(extra, mkReport());
    assert.equal(e.bad.length, 1, "extra row");
    assert.ok(e.bad[0].where.startsWith("남는 줄"));
    // 절이 없음
    const gone = mk();
    gone[key] = null;
    if (key === "setup") {
      gone.setupLead = null;
      gone.setupKinds = null;
    }
    const g = check(gone, mkReport());
    assert.equal(g.bad.length, 1, "missing section");
    assert.ok(g.cells >= 1);
  });
}

test("setup table: a screen row for a setup step the report lacks is an extra row, not a throw", () => {
  const r = reportSetup();
  r.setup.steps.pop(); // token 줄이 리포트에 없다
  const s = setupScreen();
  s.setupKinds = null;
  const b = setup(s, r);
  assert.ok(b.bad.some((x) => x.where === "남는 줄: 2 token"));
});
test("step table: an unknown column label is a mismatch, not a silent skip", () => {
  const s = screenSteps();
  s.steps.headers[3] = "zzz";
  s.steps.rows.forEach((row) => (row.cells[3] = "12345"));
  const b = step(s);
  assert.ok(b.bad.some((x) => x.where === "모르는 칸: zzz"));
  // 고른 세 낱말은 접힌 칸이다
  for (const label of [W.folded4xx, W.folded5xx, W.foldedOther]) {
    const t = screenSteps();
    t.steps.headers[3] = label;
    assert.ok(!step(t).bad.some((x) => x.where.startsWith("모르는 칸")), label);
  }
});
test("step table: a folded column without its footnote is a mismatch in the standard edition only", () => {
  const r = reportSteps();
  r.steps[2].status_counts = { 200: 189, 401: 3, 403: 2 };
  r.steps[2].error_count = 5;
  const mk = () => {
    const s = screenSteps();
    s.steps.headers[3] = "기타 4xx";
    s.steps.rows[2].cells[3] = "5";
    s.steps.rows[2].smalls[4] = [W.errorSmall("2.4%")];
    s.foldNotes = [];
    return s;
  };
  const std = step(mk(), r, "standard");
  assert.equal(std.bad.filter((x) => x.where === "각주가 없음: 기타 4xx").length, 1);
  const seenSum = new Set();
  const sum = step(mk(), r, "summary", seenSum);
  assert.ok(!sum.bad.some((x) => x.where.includes("기타 4xx")));
  assert.ok(!seenSum.has("접힌 코드 칸"));
});
test("speed table: the empty-band branch is not recorded when the band cells were not compared", () => {
  const r = reportSteps();
  r.speed_bands.overall.fast = null;
  r.speed_bands.steps = r.speed_bands.steps.filter((x) => x.step_id !== "c");
  r.speed_bands.steps.forEach((x) => (x.fast = null));
  const s = screenFull();
  s.speed.headers = ["(머리글이 없음)", "3초 이내", "3초 초과", "실패"]; // 막대 머리글이 없으면 구간 칸을 맞대지 않는다
  s.speed.rows.forEach((row) => row.cells.splice(1, 1));
  const seen = new Set();
  speed(s, r, seen);
  assert.ok(!seen.has("빈 속도 구간 줄"));
});

test("speed table: a branch is recorded only where its cell is compared, not on rows of the wrong width", () => {
  const r = withBands(reportSteps(), 5000, "p95");
  const s = headerOf(screenFull(), "5초");
  s.speed.rows.forEach((row) => row.cells.push("여분")); // 줄 폭이 달라 칸을 맞대지 않는다
  const seen = new Set();
  speed(s, r, seen, { max_p95_ms: 5000, max_error_rate: 0.5 });
  assert.ok(!seen.has("속도 구간 판정 쌍 칸"));
  assert.ok(!seen.has("판정 쌍 꼬리 표시"));
});
test("speed table: the merged-cell branch is not recorded when the band cells were not read", () => {
  const r = withBands(reportSteps(), 500, "default");
  Object.assign(r.speed_bands.steps[2], { fast: null, within: 189, over: 21 });
  const s = headerOf(screenFull(), "500ms");
  s.speed.headers = ["(머리글이 없음)", "x", "x", "x", "실패"]; // 막대 머리글이 없으면 구간 칸을 읽지 못한다
  const seen = new Set();
  speed(s, r, seen);
  assert.ok(!seen.has("합친 구간 칸"));
});

// 수정 2 — 머리글(G1)·칸 수(G2). dom.mjs가 머리글 끝에 붙이는 표지 글자.
const POISON = ["(조각마다 머리글이 다름)", "(머리글이 없음)", "(표가 없음)"];
const joined = (xs) => xs.join(" | ");

test("G1 stats: a wrong or poisoned header is one bad line and no positional comparison", () => {
  for (const mark of POISON) {
    const s = screenFull();
    s.stats.headers = [...s.stats.headers, mark];
    s.stats.rows[0].cells[3] = "999"; // 머리글이 틀리면 칸은 비교하지 않는다
    const b = stats(s);
    assert.equal(b.bad.length, 1, mark);
    assert.equal(b.bad[0].where, "머리글이 다름");
    assert.equal(b.bad[0].expected, joined(W.statsCols.slice(1)));
    assert.equal(b.bad[0].shown, joined([...W.statsCols.slice(1), mark]));
  }
  const s = screenFull();
  s.stats.headers[2] = "p51";
  assert.equal(stats(s).bad.length, 1);
});
test("G1 setup: a wrong or poisoned header is one bad line and no positional comparison", () => {
  for (const mark of POISON) {
    const s = setupScreen();
    s.setup.headers = [...s.setup.headers, mark];
    s.setup.rows[0].cells[0] = "999";
    const b = setup(s);
    assert.equal(b.bad.length, 1, mark);
    assert.equal(b.bad[0].where, "머리글이 다름");
    assert.equal(b.bad[0].expected, joined([W.setupColCount, W.setupColErrors, W.setupColP50, W.setupColP95, W.setupColMax, W.setupColCodes]));
  }
  const s = setupScreen();
  s.setup.headers[4] = "최소";
  assert.equal(setup(s).bad.length, 1);
});
test("G1 step and speed: the dom.mjs markers cannot pass as labels", () => {
  for (const mark of POISON) {
    const s = screenFull();
    s.steps.headers = [...s.steps.headers, mark];
    assert.ok(step(s).bad.some((x) => x.where === `모르는 칸: ${mark}`), mark);
    const t = screenFull();
    t.speed.headers = [...t.speed.headers, mark];
    assert.ok(speed(t).bad.length >= 1, mark);
  }
});
test("G2: a body row with more or fewer cells than headers is one bad line, not compared", () => {
  const cases = [
    ["step", (s) => s.steps, step],
    ["stats", (s) => s.stats, stats],
    ["speed", (s) => s.speed, speed],
    ["setup", (s) => s.setup, (s) => setup(s)],
  ];
  for (const [name, table, check] of cases) {
    for (const change of [(c) => c.push("9"), (c) => c.pop()]) {
      const s = setupScreen();
      const row = table(s).rows[0];
      const label = row.name;
      change(row.cells);
      const b = check(s);
      assert.equal(b.bad.length, 1, `${name} ${row.cells.length}`);
      assert.equal(b.bad[0].where, `칸 수가 다름: ${label}`);
      assert.equal(b.bad[0].expected, String(table(s).headers.length));
      assert.equal(b.bad[0].shown, String(row.cells.length));
    }
  }
});
test("G2: the stats total row and the speed total row are checked too", () => {
  const s = screenFull();
  s.stats.rows[3].cells.pop();
  assert.equal(stats(s).bad[0].where, "칸 수가 다름: 모든 단계");
  const t = screenFull();
  t.speed.rows[3].cells.push("x");
  assert.equal(speed(t).bad[0].where, "칸 수가 다름: 모든 단계");
});
test("fold note counts are compared with the report's totals per code", () => {
  const r = reportSteps();
  r.steps[2].status_counts = { 200: 189, 401: 3, 403: 2 };
  r.steps[2].error_count = 5;
  const mk = (note) => {
    const s = screenSteps();
    s.steps.headers[3] = "기타 4xx";
    s.steps.rows[2].cells[3] = "5";
    s.steps.rows[2].smalls[4] = [W.errorSmall("2.4%")];
    s.foldNotes = [note];
    return s;
  };
  const ok = step(mk("※ 기타 4xx: 401 3건 · 403 2건"), r, "standard");
  assert.deepEqual(ok.bad.filter((x) => x.where.includes("각주")), []);
  const wrong = step(mk("※ 기타 4xx: 401 3건 · 403 9건"), r, "standard");
  assert.deepEqual(wrong.bad.filter((x) => x.where.includes("각주")), [{ where: "각주 기타 4xx 403", shown: "9", expected: "2" }]);
  assert.equal(wrong.cells, ok.cells);
  const absent = step(mk("※ 기타 4xx: 401 3건 · 403 2건 · 404 1건"), r, "standard");
  assert.deepEqual(absent.bad.filter((x) => x.where.includes("각주")), [{ where: "각주 기타 4xx 404", shown: "1", expected: "0" }]);
  assert.equal(absent.cells, ok.cells + 1);
});
test("class column notes (2xx with two codes) are compared the same way", () => {
  const r = reportSteps();
  r.steps[2].status_counts = { 200: 180, 204: 9 };
  const mk = (note) => {
    const s = screenSteps();
    s.foldNotes = [note];
    return s;
  };
  const good = step(mk("※ 2xx: 200 600건 · 204 9건"), r, "standard");
  assert.deepEqual(good.bad.filter((x) => x.where.includes("각주")), []);
  const bad = step(mk("※ 2xx: 200 600건 · 204 8건"), r, "standard");
  assert.deepEqual(bad.bad.filter((x) => x.where.includes("각주")), [{ where: "각주 2xx 204", shown: "8", expected: "9" }]);
});
