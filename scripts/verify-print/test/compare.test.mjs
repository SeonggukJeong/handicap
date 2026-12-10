import test from "node:test";
import assert from "node:assert/strict";
import { orderPair, compareScreens, isSimplePair, sameConditions, verdictKind, sameCriteria, verdictSignal, sharedLimit, stepRows, codeChange, ruleOf } from "../src/compare.mjs";
import { pairSlow, side, yamlOf, stepOf, BEFORE_ID, AFTER_ID } from "./fixtures-compare.mjs";

test("order_by_started", () => {
  const early = side("01JBBBBBBBBBBBBBBBBBBBBBBB", { run: { started_at: 1000, created_at: 5 } });
  const late = side("01JAAAAAAAAAAAAAAAAAAAAAAA", { run: { started_at: 2000, created_at: 1 } });
  const p = orderPair(late, early);
  assert.equal(p.before.id, early.id);
  assert.equal(p.after.id, late.id);
  assert.equal(orderPair(early, late).before.id, early.id);
});

test("order_by_created_then_id", () => {
  const x = side("01JBBBBBBBBBBBBBBBBBBBBBBB", { run: { started_at: 1000, created_at: 10 } });
  const y = side("01JAAAAAAAAAAAAAAAAAAAAAAA", { run: { started_at: 1000, created_at: 20 } });
  assert.equal(orderPair(y, x).before.id, x.id);
  const same1 = side("01JBBBBBBBBBBBBBBBBBBBBBBB", { run: { started_at: 1000, created_at: 10 } });
  const same2 = side("01JAAAAAAAAAAAAAAAAAAAAAAA", { run: { started_at: 1000, created_at: 10 } });
  assert.equal(orderPair(same1, same2).before.id, same2.id);
  assert.equal(orderPair(same2, same1).before.id, same2.id);
});

test("order_started_null_uses_created", () => {
  const x = side("01JBBBBBBBBBBBBBBBBBBBBBBB", { run: { started_at: null, created_at: 3000 } });
  const y = side("01JAAAAAAAAAAAAAAAAAAAAAAA", { run: { started_at: 2000, created_at: 9000 } });
  assert.equal(orderPair(x, y).before.id, y.id);
  assert.equal(orderPair(x, y).after.id, x.id);
});

const three = () => [
  side("01JRRRRRRRRRRRRRRRRRRRRR01", { run: { started_at: 3000, created_at: 1 } }),
  side("01JRRRRRRRRRRRRRRRRRRRRR02", { run: { started_at: 1000, created_at: 2 } }),
  side("01JRRRRRRRRRRRRRRRRRRRRR03", { run: { started_at: 2000, created_at: 3 } }),
];

test("screens_for_two", () => {
  const a = side(BEFORE_ID);
  const b = side(AFTER_ID, { run: { started_at: 2000 } });
  const screens = compareScreens([a.id, b.id], [a, b]);
  assert.equal(screens.length, 3);
  assert.deepEqual(screens.map((s) => s.how), ["pair", "pair", "reversed"]);
  assert.deepEqual(screens.map((s) => s.kind), ["standard", "summary", "standard"]);
  assert.equal(screens[0].query, `?runs=${a.id},${b.id}&pair=${a.id},${b.id}`);
  assert.equal(screens[1].query, `?runs=${a.id},${b.id}&pair=${a.id},${b.id}&kind=summary`);
  assert.equal(screens[2].query, `?runs=${a.id},${b.id}&pair=${b.id},${a.id}`);
  for (const s of screens) assert.deepEqual([...s.pair].sort(), [a.id, b.id].sort());
});

test("screens_for_three", () => {
  const sides = three();
  const ids = sides.map((s) => s.id);
  const [m1, m2, m3] = ids; // 만든 순서: m1은 가장 늦게, m2는 가장 먼저, m3은 가운데 잰다
  const screens = compareScreens(ids, sides);
  assert.equal(screens.length, 9);
  assert.deepEqual(screens.map((s) => s.how), ["pair", "pair", "pair", "pair", "pair", "pair", "reversed", "default", "baseline"]);
  assert.deepEqual(screens.map((s) => s.kind), ["standard", "summary", "standard", "summary", "standard", "summary", "standard", "standard", "standard"]);
  for (const s of screens) assert.ok(s.query.startsWith(`?runs=${m1},${m2},${m3}`), s.query);
  // 쌍 셋(만든 순서 i < j)
  assert.deepEqual(screens.slice(0, 6).map((s) => [...s.pair].sort().join()), [
    [m1, m2].sort().join(),
    [m1, m2].sort().join(),
    [m1, m3].sort().join(),
    [m1, m3].sort().join(),
    [m2, m3].sort().join(),
    [m2, m3].sort().join(),
  ]);
  assert.ok(screens[0].query.includes(`pair=${m1},${m2}`));
  assert.ok(screens[6].query.includes(`pair=${m2},${m1}`));
  // pair 인자가 없는 화면: 기대 쌍은 가장 먼저 잰 m2와 가장 늦게 잰 m1
  assert.equal(screens[7].query, `?runs=${m1},${m2},${m3}`);
  assert.deepEqual([...screens[7].pair].sort(), [m1, m2].sort());
  // baseline = 둘째로 잰 m3, 기대 쌍은 m3과 가장 늦게 잰 m1
  assert.equal(screens[8].query, `?runs=${m1},${m2},${m3}&baseline=${m3}`);
  assert.deepEqual([...screens[8].pair].sort(), [m1, m3].sort());
});

test("simple_pair", () => {
  assert.equal(isSimplePair(pairSlow()), true);
  const oldRule = pairSlow();
  oldRule.before.report.run.status_rule = 1;
  assert.equal(isSimplePair(oldRule), false);
  const noRule = pairSlow();
  delete noRule.after.report.run.status_rule;
  assert.equal(isSimplePair(noRule), false);
  const asserted = pairSlow();
  asserted.after.report.scenario_yaml = `version: 1
name: slow
steps:
  - id: a
    name: a
    type: http
    request: { method: GET, url: u }
    assert: [{ status: 200 }]
`;
  assert.equal(isSimplePair(asserted), false);
  const broken = pairSlow();
  broken.before.report.scenario_yaml = "steps: [unclosed";
  assert.equal(isSimplePair(broken), false);
});

test("same_conditions", () => {
  assert.equal(sameConditions(pairSlow()), true);
  const vus = pairSlow();
  vus.after.report.run.profile = { vus: 20, duration_seconds: 30 };
  assert.equal(sameConditions(vus), false);
  const env = pairSlow();
  env.after.report.run.env = { HOST: "x" };
  assert.equal(sameConditions(env), false);
  const yaml = pairSlow();
  yaml.after.report.scenario_yaml += " ";
  assert.equal(sameConditions(yaml), false);
  const rule = pairSlow();
  rule.after.report.run.latency_rule = 1;
  assert.equal(sameConditions(rule), false);
  const workers = pairSlow();
  workers.after.report.worker_breakdown = [{}, {}];
  assert.equal(sameConditions(workers), false);
  const basis = pairSlow();
  basis.after.report.basis = { selected: "steady" };
  assert.equal(sameConditions(basis), false);
  const keyOrder = pairSlow();
  keyOrder.after.report.run.profile = { duration_seconds: 30, vus: 10 };
  assert.equal(sameConditions(keyOrder), true);
});

test("same_conditions_unreadable_is_not_same", () => {
  const yaml = pairSlow();
  yaml.before.report.scenario_yaml = "steps: [unclosed";
  yaml.after.report.scenario_yaml = "steps: [unclosed";
  assert.equal(sameConditions(yaml), false);
  const noProfile = pairSlow();
  delete noProfile.before.report.run.profile;
  delete noProfile.after.report.run.profile;
  assert.equal(sameConditions(noProfile), false);
  const oneNull = pairSlow();
  oneNull.after.report.run.profile = null;
  assert.equal(sameConditions(oneNull), false);
});

const pairOfYamls = (beforeIds, afterIds, over = {}) => ({
  before: side(BEFORE_ID, { report: { scenario_yaml: yamlOf(beforeIds), steps: over.beforeSteps ?? beforeIds.map((id) => stepOf(id, 10, 5)) } }),
  after: side(AFTER_ID, { report: { scenario_yaml: yamlOf(afterIds), steps: over.afterSteps ?? afterIds.map((id) => stepOf(id, 10, 5)) } }),
});

test("step_rows_union", () => {
  const rows = stepRows(pairOfYamls(["a", "b"], ["a", "c"]));
  assert.deepEqual(rows.map((r) => [r.id, r.presence]), [["a", "both"], ["c", "afterOnly"], ["b", "beforeOnly"]]);
  assert.equal(rows[0].before.step_id, "a");
  assert.equal(rows[0].after.step_id, "a");
  assert.equal(rows[1].before, null);
  assert.equal(rows[2].after, null);
});

test("step_rows_present_but_not_executed", () => {
  const rows = stepRows(pairOfYamls(["a", "b"], ["a", "b"], { afterSteps: [stepOf("a", 10, 5)] }));
  const b = rows.find((r) => r.id === "b");
  assert.equal(b.presence, "both");
  assert.equal(b.after, null);
  assert.equal(b.before.step_id, "b");
});

test("step_rows_report_only_id", () => {
  const rows = stepRows(pairOfYamls(["a", "b"], ["a", "b"], { afterSteps: [stepOf("a", 10, 5), stepOf("b", 10, 5), stepOf("x", 10, 5)] }));
  assert.deepEqual(rows.map((r) => r.id), ["a", "b", "x"]);
  const x = rows[2];
  assert.equal(x.name, "x");
  assert.equal(x.presence, "afterOnly");
  assert.equal(x.before, null);
});

test("step_rows_name_prefers_after", () => {
  const pair = pairOfYamls(["a"], ["a"]);
  pair.before.report.scenario_yaml = "version: 1\nname: s\nsteps:\n  - id: a\n    name: 옛 이름\n    type: http\n    request: { method: GET, url: u }\n";
  pair.after.report.scenario_yaml = "version: 1\nname: s\nsteps:\n  - id: a\n    name: 새 이름\n    type: http\n    request: { method: GET, url: u }\n";
  assert.equal(stepRows(pair)[0].name, "새 이름");
  const gone = pairOfYamls(["a", "b"], ["a"]);
  gone.before.report.scenario_yaml = yamlOf(["a", "b"]).replace("name: b", "name: 옛 b");
  assert.equal(stepRows(gone)[1].name, "옛 b");
});

test("rule_of_defaults_to_one", () => {
  assert.equal(ruleOf({ run: {} }, "status_rule"), 1);
  assert.equal(ruleOf({ run: { status_rule: 2 } }, "status_rule"), 2);
  assert.equal(ruleOf({ run: { latency_rule: 2 } }, "status_rule"), 1);
  assert.equal(ruleOf({ run: { latency_rule: 2 } }, "latency_rule"), 2);
  assert.equal(ruleOf({}, "latency_rule"), 1);
});

test("code_change_picks_largest", () => {
  assert.deepEqual(codeChange(pairSlow()), { name: "b", code: 500, before: 0, after: 25 });
});

test("code_change_skips_unexecuted_and_low_codes", () => {
  // 이후 리포트에 b가 없으면 b의 500은 고르지 않는다
  const pair = pairSlow();
  pair.after.report.steps = [stepOf("a", 250, 15)];
  assert.equal(codeChange(pair), null);
  // 400 미만 코드(302·301)는 오류가 아니라 고르지 않는다
  const low = pairOfYamls(["a"], ["a"]);
  low.before.report.steps = [stepOf("a", 100, 5, { status_counts: { 200: 100 } })];
  low.after.report.steps = [stepOf("a", 100, 5, { status_counts: { 200: 10, 302: 90 } })];
  assert.equal(codeChange(low), null);
});

test("code_change_ties_and_order", () => {
  // 차이가 같으면 줄 순서가 앞선 단계, 한 단계 안에서는 코드 오름차순
  const tie = pairOfYamls(["a", "b"], ["a", "b"]);
  tie.before.report.steps = [stepOf("a", 100, 5), stepOf("b", 100, 5)];
  tie.after.report.steps = [
    stepOf("a", 100, 5, { status_counts: { 200: 95, 503: 5 } }),
    stepOf("b", 100, 5, { status_counts: { 200: 95, 500: 5 } }),
  ];
  assert.deepEqual(codeChange(tie), { name: "a", code: 503, before: 0, after: 5 });
  const inStep = pairOfYamls(["a"], ["a"]);
  inStep.before.report.steps = [stepOf("a", 100, 5)];
  inStep.after.report.steps = [stepOf("a", 100, 5, { status_counts: { 200: 90, 500: 5, 404: 5 } })];
  assert.equal(codeChange(inStep).code, 404);
  // 코드 0(응답 없음)은 숫자 코드 뒤, 보내지 않음은 그 뒤
  const late = pairOfYamls(["a"], ["a"]);
  late.before.report.steps = [stepOf("a", 100, 5)];
  late.after.report.steps = [stepOf("a", 100, 5, { status_counts: { 200: 90, 0: 5, 500: 5 }, not_sent: 5 })];
  assert.equal(codeChange(late).code, 500);
  const none = pairOfYamls(["a"], ["a"]);
  none.before.report.steps = [stepOf("a", 100, 5)];
  none.after.report.steps = [stepOf("a", 100, 5, { status_counts: { 200: 90, 0: 5 }, not_sent: 5 })];
  assert.equal(codeChange(none).code, 0);
  const notSent = pairOfYamls(["a"], ["a"]);
  notSent.before.report.steps = [stepOf("a", 100, 5)];
  notSent.after.report.steps = [stepOf("a", 100, 5, { not_sent: 7 })];
  assert.deepEqual(codeChange(notSent), { name: "a", code: "notSent", before: 0, after: 7 });
});

test("code_change_null_when_no_difference", () => {
  const same = pairOfYamls(["a"], ["a"]);
  same.before.report.steps = [stepOf("a", 100, 5, { status_counts: { 200: 90, 500: 10 } })];
  same.after.report.steps = [stepOf("a", 100, 5, { status_counts: { 200: 90, 500: 10 } })];
  assert.equal(codeChange(same), null);
});

const withCrit = (before, after, over = {}) => {
  const pair = pairSlow();
  pair.before.report.run.profile = { vus: 10, duration_seconds: 30, ...(before === undefined ? {} : { criteria: before }) };
  pair.after.report.run.profile = { vus: 10, duration_seconds: 30, ...(after === undefined ? {} : { criteria: after }) };
  if (over.before) pair.before.report.verdict = over.before;
  if (over.after) pair.after.report.verdict = over.after;
  return pair;
};
const PASS = { criteria: [{ passed: true }, { passed: true }] };
const FAIL = { criteria: [{ passed: true }, { passed: false }] };

test("verdict_kind", () => {
  assert.equal(verdictKind(pairSlow().before), "none");
  assert.equal(verdictKind({ report: { verdict: PASS } }), "pass");
  assert.equal(verdictKind({ report: { verdict: FAIL } }), "fail");
  for (const bad of [{ passed: null }, { passed: "false" }, {}]) {
    assert.equal(verdictKind({ report: { verdict: { criteria: [{ passed: true }, bad] } } }), "fail");
  }
});

test("same_criteria", () => {
  assert.equal(sameCriteria(withCrit({ max_p95_ms: 30, max_error_rate: 0.01 }, { max_error_rate: 0.01, max_p95_ms: 30 })), true);
  assert.equal(sameCriteria(withCrit({ max_p95_ms: 30 }, { max_p95_ms: 31 })), false);
  assert.equal(sameCriteria(withCrit({ max_p95_ms: 30 }, undefined)), false);
  assert.equal(sameCriteria(withCrit(undefined, undefined)), true);
  const notObj = withCrit({ max_p95_ms: 30 }, { max_p95_ms: 30 });
  notObj.after.report.run.profile = "x";
  assert.equal(sameCriteria(notObj), false);
});

test("verdict_signal", () => {
  const crit = { max_p95_ms: 30 };
  assert.equal(verdictSignal(withCrit(crit, crit, { before: FAIL, after: PASS })), "good");
  assert.equal(verdictSignal(withCrit(crit, crit, { before: PASS, after: FAIL })), "bad");
  assert.equal(verdictSignal(withCrit(crit, crit, { before: PASS, after: PASS })), null);
  assert.equal(verdictSignal(withCrit(crit, crit, { before: FAIL, after: FAIL })), null);
  assert.equal(verdictSignal(withCrit(crit, { max_p95_ms: 40 }, { before: FAIL, after: PASS })), null);
  assert.equal(verdictSignal(withCrit(crit, crit, { after: PASS })), null);
});

test("shared_limit", () => {
  const both = withCrit({ max_p95_ms: 30 }, { max_p95_ms: 30 });
  assert.equal(sharedLimit(both, "p95"), 30);
  assert.equal(sharedLimit(both, "mean"), null);
  assert.equal(sharedLimit(withCrit({ max_p95_ms: 30 }, { max_p95_ms: 40 }), "p95"), null);
  assert.equal(sharedLimit(withCrit({ max_p95_ms: 30 }, {}), "p95"), null);
  const step = withCrit(
    { max_p95_ms: 30, max_mean_ms: 20, step_criteria: [{ metric: "p95_ms", op: "max", threshold: 1, target: "a" }] },
    { max_p95_ms: 30, max_mean_ms: 20 },
  );
  assert.equal(sharedLimit(step, "p95"), null);
  assert.equal(sharedLimit(step, "mean"), 20);
  assert.equal(sharedLimit(withCrit(undefined, undefined), "p95"), null);
});
