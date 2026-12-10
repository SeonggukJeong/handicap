import test from "node:test";
import assert from "node:assert/strict";
import { checkSentences } from "../src/check-sentences.mjs";
import { scenarioSteps } from "../src/steps.mjs";
import { reportSteps, reportCritFail, reportCritPass } from "./fixtures.mjs";

const clone = (v) => structuredClone(v);

/** 화면 문장(손으로 적은 글자)을 묶음에 넣어 돌린다. */
function run(summary, report = reportCritFail(), criteria = null) {
  const seen = new Set();
  const b = checkSentences({ summary }, report, scenarioSteps(report.scenario_yaml), seen, criteria);
  return { b, seen };
}

const clean = (b, cells) => {
  assert.deepEqual(b.bad, [], "no bad cells");
  assert.equal(b.name, "요약 문장");
  assert.equal(b.cells, cells);
};

const badAt = (b, where) => {
  const hit = b.bad.find((x) => x.where === where);
  assert.ok(hit, `bad cell at ${where}; got ${JSON.stringify(b.bad.map((x) => x.where))}`);
  return hit;
};

// 오류 몫을 시험하는 리포트: 시나리오 단계 이름과 오류 건수를 정한다.
function reportWithSteps(defs, errors) {
  const r = reportSteps();
  const yaml = defs
    .map((d) => `  - id: ${d.id}\n    name: ${JSON.stringify(d.name)}\n    type: http\n    request: { method: GET, url: u }\n`)
    .join("");
  r.scenario_yaml = `version: 1\nname: t\nsteps:\n${yaml}`;
  r.steps = defs.map((d) => ({
    step_id: d.id,
    count: 100,
    error_count: d.errors,
    status_counts: d.codes,
    p95_ms: 5,
    stats: null,
  }));
  r.summary.errors = errors;
  return r;
}

test("all_met: 「기준 N개를 모두 지켰습니다」의 N은 판정 줄 수", () => {
  const { b, seen } = run(["기준 3개를 모두 지켰습니다"], reportCritPass());
  clean(b, 2);
  assert.ok(seen.has("문장: 모두 지킴"));
  const off = run(["기준 4개를 모두 지켰습니다"], reportCritPass()).b;
  const hit = badAt(off, "문장 1");
  assert.equal(hit.shown, "기준 4개를 모두 지켰습니다");
  assert.equal(hit.expected, "기준 3개를 모두 지켰습니다");
});

test("all_met_with_failed_rows_is_mismatch: 못 지킨 줄이 있는데 「모두 지켰습니다」면 불일치", () => {
  const text = "기준 12개를 모두 지켰습니다";
  const { b } = run([text], reportCritFail());
  const hit = badAt(b, "문장 1 모두 지킴");
  assert.equal(hit.shown, text);
  assert.equal(hit.expected, "못 지킨 기준이 있음");
  assert.equal(b.bad.length, 1);
});

test("all_met_without_verdict_is_mismatch: 판정이 없는데 「모두 지켰습니다」면 불일치", () => {
  const text = "기준 0개를 모두 지켰습니다";
  const { b } = run([text], reportSteps());
  const hit = badAt(b, "문장 1 모두 지킴");
  assert.equal(hit.shown, text);
  assert.equal(hit.expected, "판정 없음");
  assert.equal(b.bad.length, 1);
});

test("verdict_over_with_more: 첫 못 지킨 줄의 이름·실측·기준과 「 외 N개」", () => {
  const sentence = "90% 응답 시간이 기준을 넘었습니다 (측정 37.8ms, 기준 1ms 이하) 외 7개";
  const { b, seen } = run([sentence]);
  clean(b, 2);
  assert.ok(seen.has("문장: 넘음·모자람"));
  const digits = run(["90% 응답 시간이 기준을 넘었습니다 (측정 37.ms, 기준 1ms 이하) 외 7개"]).b;
  assert.equal(badAt(digits, "문장 1").expected, sentence);
  const more = run(["90% 응답 시간이 기준을 넘었습니다 (측정 37.8ms, 기준 1ms 이하) 외 6개"]).b;
  assert.equal(badAt(more, "문장 1").expected, sentence);
});

test("verdict_under: 처리량만 못 지킨 판정", () => {
  const r = reportCritPass();
  r.verdict.criteria = [
    { metric: "p95_ms", direction: "max", threshold: 5000, actual: 42, passed: true },
    { metric: "rps", direction: "min", threshold: 100000, actual: 207.30503, passed: false },
  ];
  const text = "처리량이 기준에 못 미쳤습니다 (측정 207.3건/초, 기준 100,000.0건/초 이상)";
  clean(run([text], r).b, 2);
  const bad = run(["처리량이 기준에 못 미쳤습니다 (측정 207.3건/초, 기준 100,000.0건/초 이상) 외 1개"], r).b;
  assert.equal(badAt(bad, "문장 1").expected, text);
});

test("verdict_step_subject: 스텝 기준 줄의 주어는 「c · 95% 응답 시간」", () => {
  const r = reportCritPass();
  r.verdict.criteria = [{ metric: "p95_ms", direction: "max", threshold: 1, actual: 43, passed: false, target: "c" }];
  const text = "c · 95% 응답 시간이 기준을 넘었습니다 (측정 43ms, 기준 1ms 이하)";
  clean(run([text], r).b, 2);
  const bad = run(["95% 응답 시간이 기준을 넘었습니다 (측정 43ms, 기준 1ms 이하)"], r).b;
  assert.equal(badAt(bad, "문장 1").expected, text);
});

test("verdict_no_sample: 표본 없는 줄은 「기준을 지키지 못했습니다」", () => {
  const r = reportCritPass();
  r.verdict.criteria = [{ metric: "p95_ms", direction: "max", threshold: 1000, actual: 0, passed: false, no_sample: true }];
  clean(run(["95% 응답 시간이 기준을 지키지 못했습니다 (통과한 요청 없음, 기준 1,000ms 이하)"], r).b, 2);
});

test("verdict_names_other_row: 화면이 둘째 못 지킨 줄을 적으면 불일치", () => {
  const other = "95% 응답 시간이 기준을 넘었습니다 (측정 42ms, 기준 1ms 이하) 외 7개";
  const b = run([other]).b;
  const hit = badAt(b, "문장 1");
  assert.equal(hit.shown, other);
  assert.equal(hit.expected, "90% 응답 시간이 기준을 넘었습니다 (측정 37.8ms, 기준 1ms 이하) 외 7개");
});

test("verdict_without_missed_row: 못 지킨 줄이 없는데 넘음 문장이 나오면 불일치", () => {
  const b = run(["95% 응답 시간이 기준을 넘었습니다 (측정 42ms, 기준 1ms 이하)"], reportCritPass()).b;
  assert.equal(badAt(b, "문장 1").expected, "(못 지킨 기준이 없음)");
});

test("problem_line_is_skipped: 문제 단계 문장은 읽지 않고, 맞대지 않았으니 갈래로도 세지 않는다", () => {
  const { b, seen } = run(["문제 단계: ③ c(오류), ② b(느림) 외 3개"]);
  clean(b, 1);
  assert.ok(!seen.has("문장: 문제 단계"));
  assert.equal(seen.size, 0);
});

test("share_boundary: 49%는 흩어짐 꼴, 50%·51%는 오류 몫 꼴 — N만 맞댄다", () => {
  const withErrors = (n) => {
    const r = reportSteps();
    r.summary.errors = n;
    return r;
  };
  const residual = "응답은 받았지만 값을 꺼내거나 본문을 읽지 못했습니다.";
  const s49 = run(["오류가 여러 단계에 흩어져 있습니다(가장 많은 곳: 'c' 49%)."], withErrors(43));
  clean(s49.b, 2);
  assert.ok(s49.seen.has("문장: 오류 흩어짐"));
  const s50 = run([`오류의 50%는 'c'에서 났고, ${residual}`], withErrors(42));
  clean(s50.b, 2);
  assert.ok(s50.seen.has("문장: 오류 몫"));
  clean(run([`오류의 51%는 'c'에서 났고, ${residual}`], withErrors(41)).b, 2);
  // 화면이 어느 꼴을 골랐는지는 보지 않는다 — N이 맞으면 일치
  clean(run([`오류의 49%는 'c'에서 났고, ${residual}`], withErrors(43)).b, 2);
  const off = run([`오류의 50%는 'c'에서 났고, ${residual}`], withErrors(41)).b;
  const hit = badAt(off, "문장 1 오류 몫");
  assert.equal(hit.shown, "50");
  assert.equal(hit.expected, "51");
});

test("scattered: 흩어짐의 N", () => {
  const r = reportSteps();
  r.summary.errors = 43;
  const bad = run(["오류가 여러 단계에 흩어져 있습니다(가장 많은 곳: 'c' 48%)."], r).b;
  const hit = badAt(bad, "문장 1 오류 몫");
  assert.equal(hit.shown, "48");
  assert.equal(hit.expected, "49");
});

test("identity_code: N과 코드 두 칸, 시각은 읽지 않는다", () => {
  const head = "오류의 100%는 'c'에서 났고, 대부분 500(서버 오류)입니다.";
  const { b } = run([`${head} 시작 1초 뒤부터 계속 났습니다.`], reportSteps());
  clean(b, 3);
  clean(run([`${head} 시작 7분 3초 뒤 처음 나타났습니다.`], reportSteps()).b, 3);
  clean(run([head], reportSteps()).b, 3);
  const bad = run(["오류의 100%는 'c'에서 났고, 대부분 503(서버가 바쁨)입니다."], reportSteps()).b;
  badAt(bad, "문장 1 코드");
  const nothing = run(["오류의 100%는 'c'에서 났고, 대부분 응답 없음(코드 없음)입니다."], reportSteps()).b;
  badAt(nothing, "문장 1 코드");
  const r = reportSteps();
  r.steps[2].status_counts["0"] = 3;
  clean(run(["오류의 100%는 'c'에서 났고, 대부분 응답 없음(코드 없음)입니다."], r).b, 3);
});

test("identity_residual · identity_not_sent: 코드 칸 없이 N만", () => {
  const r = reportSteps();
  const resid = run(["오류의 100%는 'c'에서 났고, 응답은 받았지만 값을 꺼내거나 본문을 읽지 못했습니다. 시작 2초 뒤 처음 나타났습니다."], r);
  clean(resid.b, 2);
  const notSent = run(["오류의 100%는 'c'에서 났고, 앞 스텝이 값을 주지 않아 요청을 보내지 않았습니다."], r);
  clean(notSent.b, 2);
  const bad = run(["오류의 99%는 'c'에서 났고, 앞 스텝이 값을 주지 않아 요청을 보내지 않았습니다."], r).b;
  badAt(bad, "문장 1 오류 몫");
});

test("hidden: 세 꼬리, 건수는 status_counts", () => {
  const r = reportSteps();
  r.steps[2].status_counts["404"] = 1234;
  const tails = [
    "응답 코드 검사가 없어 오류에서 제외됐습니다.",
    "상태 코드를 보지 않도록 정한 단계라 오류에서 제외됐습니다.",
    "오류에 포함됐는지 확정할 수 없습니다.",
  ];
  for (const tail of tails) {
    const { b, seen } = run([`'c'에서 404 응답 1,234건이 있었지만 ${tail}`], r);
    clean(b, 2);
    assert.ok(seen.has("문장: 가려진 응답"));
    const bad = run([`'c'에서 404 응답 1,233건이 있었지만 ${tail}`], r).b;
    const hit = badAt(bad, "문장 1 건수");
    assert.equal(hit.shown, "1,233");
    assert.equal(hit.expected, "1,234");
  }
});

test("slow: 실측·기준 두 칸, 「 외 N개」는 읽지 않는다", () => {
  const criteria = { step_criteria: [{ op: "max", target: "c", metric: "p95_ms", threshold: 1 }] };
  const text = "'c'(은)는 느립니다 (95% 응답 43ms, 기준 1ms)";
  const { b, seen } = run([text], reportSteps(), criteria);
  clean(b, 3);
  assert.ok(seen.has("문장: 느린 단계"));
  clean(run([`${text} 외 2개`], reportSteps(), criteria).b, 3);
  const limit = run(["'c'(은)는 느립니다 (95% 응답 43ms, 기준 2ms)"], reportSteps(), criteria).b;
  assert.equal(badAt(limit, "문장 1 기준").expected, "1ms");
  const actual = run(["'c'(은)는 느립니다 (95% 응답 44ms, 기준 1ms)"], reportSteps(), criteria).b;
  assert.equal(badAt(actual, "문장 1 실측").expected, "43ms");
  const none = run([text], reportSteps(), { step_criteria: [] }).b;
  badAt(none, "문장 1 기준");
  const noCriteria = run([text], reportSteps(), null).b;
  badAt(noCriteria, "문장 1 기준");
});

test("slow_cut: 60초 칸에 잘린 실측은 「≥」", () => {
  const r = reportSteps();
  r.steps[2].stats.p95_us = 60_000_000;
  const criteria = { step_criteria: [{ op: "max", target: "c", metric: "p95_ms", threshold: 1000 }] };
  clean(run(["'c'(은)는 느립니다 (95% 응답 ≥ 60,000ms, 기준 1,000ms)"], r, criteria).b, 3);
});

/** 오류 0건인 리포트(단계 c의 500 21건을 200으로). */
function reportNoErrors() {
  const r = reportSteps();
  r.summary.errors = 0;
  r.steps[2].error_count = 0;
  r.steps[2].status_counts = { 200: 210 };
  return r;
}

test("fallback: 오류 0건 리포트의 「오류 없이 끝났습니다」는 95% 값을 맞댄다", () => {
  const { b, seen } = run(["오류 없이 끝났습니다. 95% 응답 시간은 0.04초입니다."], reportNoErrors());
  clean(b, 2);
  assert.ok(seen.has("문장: 오류 없이 끝남"));
  const bad = run(["오류 없이 끝났습니다. 95% 응답 시간은 0.05초입니다."], reportNoErrors()).b;
  assert.equal(badAt(bad, "문장 1").expected, "오류 없이 끝났습니다. 95% 응답 시간은 0.04초입니다.");
});

test("fallback_with_errors_is_mismatch: 오류가 있는 리포트에 「오류 없이 끝났습니다」면 불일치", () => {
  const text = "오류 없이 끝났습니다. 95% 응답 시간은 0.04초입니다.";
  const { b } = run([text], reportSteps());
  const hit = badAt(b, "문장 1 오류 없이 끝남");
  assert.equal(hit.shown, text);
  assert.equal(hit.expected, "오류가 있음");
  assert.equal(b.bad.length, 1);
});

test("fallback_with_all_met_verdict_is_mismatch: 모두 지킨 판정이 있으면 화면은 「모두 지켰습니다」를 낸다", () => {
  const r = reportCritPass();
  Object.assign(r.summary, { errors: 0 });
  r.steps[2].error_count = 0;
  r.steps[2].status_counts = { 200: 210 };
  const text = "오류 없이 끝났습니다. 95% 응답 시간은 0.04초입니다.";
  const { b } = run([text], r);
  const hit = badAt(b, "문장 1 오류 없이 끝남");
  assert.equal(hit.expected, "판정이 있음");
  assert.equal(b.bad.length, 1);
});

test("fallback_with_failed_verdict_is_mismatch: 못 지킨 판정이 있어도 「오류 없이 끝났습니다」는 판정 없는 run의 문장이다", () => {
  const r = reportCritFail();
  Object.assign(r.summary, { errors: 0 });
  for (const s of r.steps) {
    s.error_count = 0;
    s.status_counts = { 200: s.count };
  }
  const text = "오류 없이 끝났습니다. 95% 응답 시간은 0.04초입니다.";
  const { b } = run([text], r);
  const hit = badAt(b, "문장 1 오류 없이 끝남");
  assert.equal(hit.expected, "판정이 있음");
  assert.equal(b.bad.length, 1);
});

test("unknown_sentence_with_digits · without_digits · no_sentences", () => {
  const digits = run(["알 수 없는 문장 3개"]).b;
  badAt(digits, "문장 1 알 수 없는 문장");
  const plain = run(["측정이 도중에 중단되었습니다."]).b;
  clean(plain, 1);
  const none = run([]).b;
  badAt(none, "문장 없음");
  assert.equal(none.cells, 1);
});

test("step_name_with_quotes: 이름은 긴 것부터 시나리오 목록에서 찾는다", () => {
  // 짧은 이름 'p'의 틀에도 맞는 글자 — 긴 이름을 먼저 찾아야 코드가 500으로 읽힌다.
  const long = "p'에서 났고, 대부분 5";
  const r = reportWithSteps(
    [
      { id: "a", name: "p", errors: 5, codes: { 200: 95, 500: 5 } },
      { id: "b", name: long, errors: 10, codes: { 200: 90, 500: 10 } },
    ],
    10,
  );
  const { b } = run([`오류의 100%는 '${long}'에서 났고, 대부분 500입니다.`], r);
  clean(b, 3);
});

test("step_name_with_quotes_pair: 「'x' 외 3개」와 「'x'」는 각자의 오류 몫과 맞댄다", () => {
  const r = reportWithSteps(
    [
      { id: "a", name: "'x'", errors: 2, codes: { 200: 98, 500: 2 } },
      { id: "b", name: "'x' 외 3개", errors: 8, codes: { 200: 92, 500: 8 } },
    ],
    10,
  );
  const resid = "응답은 받았지만 값을 꺼내거나 본문을 읽지 못했습니다.";
  clean(run([`오류의 80%는 ''x' 외 3개'에서 났고, ${resid}`], r).b, 2);
  const wrong = run([`오류의 20%는 ''x' 외 3개'에서 났고, ${resid}`], r).b;
  assert.equal(badAt(wrong, "문장 1 오류 몫").expected, "80");
  clean(run([`오류의 20%는 ''x''에서 났고, ${resid}`], r).b, 2);
});

test("several_sentences: 문장마다 칸을 센다", () => {
  const { b } = run([
    "90% 응답 시간이 기준을 넘었습니다 (측정 37.8ms, 기준 1ms 이하) 외 7개",
    "오류의 100%는 'c'에서 났고, 대부분 500(서버 오류)입니다.",
  ], reportCritFail());
  clean(b, 1 + 1 + 2);
});

test("name_whitespace: 이름의 겹공백·앞뒤 공백·NBSP는 화면과 같이 다듬어 찾는다", () => {
  const resid = "응답은 받았지만 값을 꺼내거나 본문을 읽지 못했습니다.";
  const r = reportWithSteps([{ id: "a", name: "  a   b  ", errors: 10, codes: { 200: 90, 500: 10 } }], 10);
  // 화면은 이름을 다듬지 않고 따옴표 안에 넣는다 — 문장 전체를 다듬으면 이름 앞뒤의 공백은 한 칸으로 남는다.
  clean(run([`오류의 100%는 ' a b '에서 났고, ${resid}`], r).b, 2);
  const off = run([`오류의 99%는 ' a b '에서 났고, ${resid}`], r).b;
  assert.equal(badAt(off, "문장 1 오류 몫").expected, "100");
});

test("same_name_steps: 같은 이름 둘은 어느 하나와 맞으면 일치, 모두 안 맞으면 첫 id 기준 불일치", () => {
  const r = reportWithSteps(
    [
      { id: "a", name: "dup", errors: 0, codes: { 200: 100 } },
      { id: "b", name: "dup", errors: 10, codes: { 200: 90, 500: 10 } },
    ],
    10,
  );
  const resid = "응답은 받았지만 값을 꺼내거나 본문을 읽지 못했습니다.";
  clean(run([`오류의 100%는 'dup'에서 났고, ${resid}`], r).b, 2);
  clean(run(["오류의 100%는 'dup'에서 났고, 대부분 500입니다."], r).b, 3);
  const off = run([`오류의 60%는 'dup'에서 났고, ${resid}`], r).b;
  const hit = badAt(off, "문장 1 오류 몫");
  assert.equal(hit.shown, "60");
  assert.equal(hit.expected, "0");
});

test("verdict_arbitrary_percentile_subject: 임의 백분위는 「이」", () => {
  const r = reportCritPass();
  r.verdict.criteria = [{ metric: "p99.9_ms", direction: "max", threshold: 100, actual: 250, passed: false }];
  clean(run(["99.9% 응답 시간이 기준을 넘었습니다 (측정 250ms, 기준 100ms 이하)"], r).b, 2);
  const bad = run(["99.9% 응답 시간가 기준을 넘었습니다 (측정 250ms, 기준 100ms 이하)"], r).b;
  assert.equal(badAt(bad, "문장 1").expected, "99.9% 응답 시간이 기준을 넘었습니다 (측정 250ms, 기준 100ms 이하)");
});

test("verdict_unknown_metric_subject: 모르는 지표는 「(이)가」", () => {
  const r = reportCritPass();
  r.verdict.criteria = [{ metric: "mystery", direction: "max", threshold: 1, actual: 2, passed: false }];
  clean(run(["mystery(이)가 기준을 넘었습니다 (측정 2, 기준 1 이하)"], r).b, 2);
  const bad = run(["mystery이 기준을 넘었습니다 (측정 2, 기준 1 이하)"], r).b;
  assert.equal(badAt(bad, "문장 1").expected, "mystery(이)가 기준을 넘었습니다 (측정 2, 기준 1 이하)");
});

test("placeholder_in_step_name: 이름에 든 \\u0001<숫자>\\u0001은 정규식 칸이 되지 않는다", () => {
  // 이름이 칸이 되면 '\u00010\u0001'의 틀이 '7'의 문장에 맞고, 그 단계의 몫 7이 이름 자리의 「7」과 같아 조용히 일치한다.
  const r = reportWithSteps(
    [
      { id: "a", name: "\u00010\u0001", errors: 7, codes: { 200: 93, 500: 7 } },
      { id: "b", name: "\u00011\u0001", errors: 0, codes: { 200: 100 } },
      { id: "c", name: "7", errors: 49, codes: { 200: 51, 500: 49 } },
    ],
    100,
  );
  const off = run(["오류가 여러 단계에 흩어져 있습니다(가장 많은 곳: '7' 48%)."], r).b;
  const hit = badAt(off, "문장 1 오류 몫");
  assert.equal(hit.shown, "48");
  assert.equal(hit.expected, "49");
  clean(run(["오류가 여러 단계에 흩어져 있습니다(가장 많은 곳: '7' 49%)."], r).b, 2);
  // 가려진 응답 꼴(칸 둘)도 같다: '7'의 404 건수와 맞댄다
  r.steps[2].status_counts["404"] = 5;
  r.steps[0].status_counts["404"] = 3;
  const hidden = run(["'7'에서 404 응답 3건이 있었지만 오류에 포함됐는지 확정할 수 없습니다."], r).b;
  assert.equal(badAt(hidden, "문장 1 건수").expected, "5");
});

test("many_step_names: 이름 5,000개 시나리오에서 문장 4개를 맞대는 데 5초 안", () => {
  const r = reportSteps();
  const long = "x".repeat(1000);
  const main = Array.from({ length: 5000 }, (_, i) => ({ id: `s${i}`, name: `${long}${i}` }));
  main.push({ id: "c", name: "c" });
  const steps = { main, setup: [] };
  const lines = [
    "오류의 100%는 'c'에서 났고, 대부분 500(서버 오류)입니다.",
    "오류가 여러 단계에 흩어져 있습니다(가장 많은 곳: 'c' 100%).",
    "'c'에서 404 응답 1건이 있었지만 오류에 포함됐는지 확정할 수 없습니다.",
    "알 수 없는 문장 3개",
  ];
  const started = performance.now();
  const b = checkSentences({ summary: lines }, r, steps, new Set(), null);
  const took = performance.now() - started;
  assert.ok(took < 5000, `took ${took}ms`);
  // 결과는 그대로: 몫 두 칸·코드 한 칸 일치, 404 건수 0과 어긋남, 알 수 없는 문장
  assert.deepEqual(
    b.bad.map((x) => x.where),
    ["문장 3 건수", "문장 4 알 수 없는 문장"],
  );
});
