import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { summarize, terminalLine, renderHtml, rawJson, clip, esc } from "../src/report.mjs";

const bundle = (name, cells, bad) => ({ name, cells, bad });
const bad = () => ({ where: "칸", shown: "1", expected: "2" });
const screen = (bundles, kind = "standard", basis = null) => ({ kind, basis, bundles, opened: true });
const run = (screens, caseId = "steps", runId = "01HZ") => ({ caseId, runId, note: null, screens });
const args = (runs, over = {}) => {
  const waited = over.waited ?? [];
  return {
    runs,
    sum: summarize(runs, waited),
    measureLine: "측정 검증: 12 / 12 항목 일치",
    missing: [],
    waited,
    startedUtc: "2026-12-10T01:02:03Z",
    version: "0.19.0",
    ...over,
  };
};

test("zero_cells_is_not_pass", () => {
  assert.equal(summarize([], []).pass, false);
  assert.equal(summarize([run([screen([bundle("x", 0, [])])])], []).pass, false);
});

test("pass needs every bundle clean, no notes, all screens opened, nothing waited", () => {
  const ok = [run([screen([bundle("x", 3, [])])])];
  assert.equal(summarize(ok, []).pass, true);
  assert.equal(summarize(ok, ["통계 60초 칸"]).pass, false);
  assert.equal(summarize([run([screen([bundle("x", 3, [bad()])])])], []).pass, false);
  assert.equal(summarize([{ caseId: "a", runId: null, note: "run 없음", screens: [] }], []).pass, false);
  assert.equal(summarize([run([{ kind: "standard", basis: null, bundles: [], opened: false }])], []).pass, false);
});

test("summarize counts bundles, matched bundles and cells", () => {
  const runs = [run([screen([bundle("a", 3, []), bundle("b", 2, [bad()])]), screen([bundle("c", 5, [])], "summary")])];
  assert.deepEqual(summarize(runs, []), { bundles: 3, matched: 2, cells: 10, pass: false });
});

test("terminalLine", () => {
  assert.equal(terminalLine({ bundles: 10, matched: 9, cells: 123, pass: false }), "인쇄 숫자: 9 / 10 묶음 일치(칸 123개)");
});

test("clip counts code points and esc escapes html", () => {
  assert.equal(clip("가".repeat(64)), "가".repeat(64));
  assert.equal(clip("가".repeat(65)), "가".repeat(64) + "…");
  assert.equal(clip("😀".repeat(70)), "😀".repeat(64) + "…");
  assert.equal(esc(`<a href="x">&'</a>`), "&lt;a href=&quot;x&quot;&gt;&amp;&#39;&lt;/a&gt;");
});

test("escapes_and_clips", () => {
  const html = renderHtml(args([run([screen([bundle("x", 1, [{ where: "a", shown: "<script>alert(1)</script>" + "가".repeat(100), expected: "1" }])])])]));
  assert.ok(!html.includes("<script>alert"));
  assert.ok(html.includes("&lt;script&gt;"));
  assert.ok(!html.includes("가".repeat(65)));
  // 단계 이름은 대상의 시나리오에서 온다 — where·expected도 같은 길을 거친다
  const h2 = renderHtml(args([run([screen([bundle("x", 1, [{ where: "<img src=x>" + "나".repeat(100), shown: "1", expected: "<b>" + "다".repeat(100) }])])])]));
  assert.ok(!h2.includes("<img") && !h2.includes("<b>"));
  assert.ok(!h2.includes("나".repeat(65)) && !h2.includes("다".repeat(65)));
  const raw = rawJson(args([run([screen([bundle("x", 1, [{ where: "나".repeat(100), shown: "가".repeat(100), expected: "다".repeat(100) }])])])]));
  const b0 = raw.runs[0].screens[0].bundles[0].bad[0];
  assert.ok([...b0.where].length <= 65 && [...b0.shown].length <= 65 && [...b0.expected].length <= 65);
});

test("bundle names, case ids and notes are escaped too", () => {
  const runs = [
    run([screen([bundle("<i>묶음</i>", 1, [])])], "<u>case</u>"),
    { caseId: null, runId: null, note: "<s>run 없음</s>", screens: [] },
  ];
  const html = renderHtml(args(runs, { missing: ["<m>"], waited: ["<w>"] }));
  for (const tag of ["<i>", "<u>", "<s>", "<m>", "<w>"]) assert.ok(!html.includes(tag), tag);
});

test("at most 20 bad cells per bundle, then a rest line", () => {
  const bads = Array.from({ length: 25 }, (_, i) => ({ where: `c${i}`, shown: "1", expected: "2" }));
  const html = renderHtml(args([run([screen([bundle("x", 25, bads)])])]));
  assert.ok(html.includes("보이지 않은 나머지 5칸"));
  assert.ok(!html.includes("c20"));
  assert.equal(rawJson(args([run([screen([bundle("x", 25, bads)])])])).runs[0].screens[0].bundles[0].bad.length, 20);
});

test("html is one self-contained file", () => {
  const html = renderHtml(args([]));
  assert.ok(!/<script|<link|<img|src=|url\(/i.test(html));
  assert.ok(html.includes("@media print"));
});

test("html says what was and was not checked (spec §4)", () => {
  const html = renderHtml(args([]));
  for (const s of ["비교 인쇄", "계단 부하 run", "그림"]) assert.ok(html.includes(s), s);
  for (const s of ["이 결과로 확인된 것", "이 결과만으로 판단할 수 없는 것", "이 판에서 나오지 않은 갈래"]) assert.ok(html.includes(s), s);
});

test("compare_print_lines_in_the_text (spec §4): the old next-piece line is gone and each §4 item is stated", () => {
  const html = renderHtml(args([]));
  assert.ok(!html.includes("다음 조각에서 다룬다"));
  assert.ok(!html.includes("비교 인쇄 보고서 — "));
  assert.ok(
    html.includes(
      "비교 인쇄 화면(쌍마다 표준판·요약판)의 머리의 이전·이후 id와 판정 낱말, 종합 상자의 개수·결론·판정이 바뀐 줄, 요약 문장 속 숫자, 핵심 지표 표·단계별 95%·평균 응답 시간 표·단계별 오류 표·속도 구간 비교 표의 이전·이후 값과 변화를 두 run의 리포트에서 따로 계산한 기대 글자와 칸마다 맞댔다. 이전·이후가 뒤바뀐 화면은 표마다 불일치로 잡는다. 합격 기준이 같은 쌍에서는 단계별 응답 시간 표의 「기준 안으로」·「기준 초과」 글자도 두 run의 값과 상한으로 맞댄다.",
    ),
  );
  for (const line of [
    "비교 인쇄: 조건 카드·측정 조건 대조 표·요약 문장 4번 줄의 글자 — run 설정을 옮겨 적고 견준 것이다. 종합 상자가 참고용인지도 화면에서 읽는다.",
    "비교 인쇄: 「남은 문제」 목록과 오류 표의 「남은 문제」 작은 글자.",
    "비교 인쇄: 그림 — 덤벨의 점·화살표·눈금·기준 선, 핵심 지표의 막대, 겹쳐 보기(처리량·오류·평균 응답 시간) 그림과 그 읽는 법 글, 속도 구간 막대.",
    "비교 인쇄: 오류로 센 코드의 분류에 기대는 것 — 간단하지 않은 쌍(상태 코드 검사가 있는 시나리오·규칙 번호가 2가 아닌 run)의 오류율 줄 분류·오류 표·코드 문장, 별표(*)와 그 각주, 「응답 받은 뒤 실패」 칸.",
    "비교 인쇄: 요청 0건인 run이 낀 비교(「비교 불가」), 중단·실패한 run이 낀 비교, 계단 부하 run이 낀 비교.",
    "비교 인쇄: run 넷 이상에서 쌍 고르기, run 둘에 baseline을 준 화면(쌍이 달라지지 않는다).",
    "비교 인쇄: 요약판이 몇 단계로 줄었는지 — 「한눈에 보기」 칸이 없는 요약판에서 요약 문장 2·3·5번 줄이 모두 빠져도 되는 판(3단계 이상)인지는 가리지 못한다.",
    "비교 인쇄: 머리의 측정 기간·라벨·시나리오 이름·작성일, 쪽 아래 글, 쪽 번호.",
  ]) {
    assert.ok(html.includes(line), line);
  }
});

test("the confirmed list names the verdict boxes and sentences", () => {
  const html = renderHtml(args([]));
  assert.ok(!html.includes("판정 숫자(기준을 건 run의 판정 칸)"));
  assert.ok(
    html.includes(
      "합격 기준을 건 run의 판정 상자·지표 칸의 목표 줄·그 밖의 기준 표·부록 표·속도 구간의 판정 쌍 칸을 리포트의 판정 줄에서 만든 기대 글자와 맞댔다. 요약 문장은 꼴을 알아본 문장의 판정·오류 몫·건수·응답 시간 숫자를 리포트 값과 맞댔다(보지 않는 문장과 수는 아래).",
    ),
  );
  assert.ok(!html.includes("그리고 요약 문장 속 숫자를"));
  // 문장이 말하는 단계·코드 분류에 기대는 것은 여전히 확인하지 못한 것이다
  assert.ok(html.includes("오류로 센 코드의 분류에 기대는 것"));
  assert.ok(
    html.includes(
      "요약 문장 가운데 화면이 어느 꼴의 문장을 골랐는지 — 못 지킨 기준이 있는데 판정 문장이 화면에 없어도 지나간다(보이는 문장만 본다).",
    ),
  );
  assert.ok(
    html.includes(
      "이름이 같은 단계가 둘 이상이면 문장이 그 가운데 어느 단계를 말하는지 — 같은 이름의 어느 한 단계와 수가 맞으면 일치로 본다.",
    ),
  );
});

test("a screen put out of scope shows its reason, counts as one unmatched bundle and keeps the reason in rawJson", () => {
  const why = "이 검사의 범위 밖(판정 줄 수가 기준 수와 다른 run은 이 검사의 범위 밖)";
  const runs = [run([{ kind: "standard", basis: "steady", bundles: [], opened: false, note: why }, screen([bundle("x", 3, [])], "standard", "whole")])];
  assert.deepEqual(summarize(runs, []), { bundles: 2, matched: 1, cells: 3, pass: false });
  const html = renderHtml(args(runs));
  assert.ok(html.includes(why));
  assert.equal(html.split("화면을 열지 못했다.").length - 1, 0);
  const raw = rawJson(args(runs));
  assert.equal(raw.runs[0].screens[0].note, why);
  assert.equal(raw.runs[0].screens[1].note, null);
});

test("header shows the verdict, measurement line, time and version; attach mode omits the measurement line", () => {
  const runs = [run([screen([bundle("x", 3, [])])])];
  const html = renderHtml(args(runs));
  assert.ok(html.includes("1 / 1 묶음 일치"));
  assert.ok(html.includes("측정 검증: 12 / 12 항목 일치"));
  assert.ok(html.includes("2026-12-10T01:02:03Z") && html.includes("0.19.0"));
  const none = renderHtml(args(runs, { measureLine: null }));
  assert.ok(!none.includes("측정 검증"));
});

test("screen titles carry the basis", () => {
  const runs = [run([screen([bundle("x", 1, [])], "standard", "steady"), screen([bundle("y", 1, [])], "summary", "whole"), screen([bundle("z", 1, [])], "summary", null)])];
  const html = renderHtml(args(runs));
  assert.ok(html.includes("표준판 · 유지 구간 기준"));
  assert.ok(html.includes("요약판 · run 전체 기준"));
  assert.ok(/요약판(?! ·)/.test(html));
});

test("rawJson lists screens, bundles, verdicts, missing branches", () => {
  const runs = [run([screen([bundle("a", 3, []), bundle("b", 2, [bad()])])])];
  const raw = rawJson(args(runs, { missing: ["1ms 미만"], waited: ["x"] }));
  const bs = raw.runs[0].screens[0].bundles;
  assert.equal(bs[0].cells, 3);
  assert.equal(bs[0].match, true);
  assert.equal(bs[1].match, false);
  assert.deepEqual(raw.missing, ["1ms 미만"]);
  assert.deepEqual(raw.waited, ["x"]);
  assert.equal(raw.summary.cells, 5);
  assert.equal(JSON.stringify(raw), JSON.stringify(JSON.parse(JSON.stringify(raw))));
});

test("sample file for the shape check", () => {
  const longKo = (n) => `${n}번 칸에 찍힌 아주 긴 글자 ` + "가나다라마바사".repeat(12);
  const okRun = run(
    [
      screen([bundle("머리", 12, []), bundle("판정 표", 40, [])], "standard", "steady"),
      screen([bundle("머리", 12, [])], "standard", "whole"),
      screen([bundle("머리", 12, [])], "summary", "steady"),
      screen([bundle("머리", 12, [])], "summary", "whole"),
    ],
    "steps",
    "01HZ0000000000000000000001",
  );
  const bads = Array.from({ length: 25 }, (_, i) => ({ where: longKo(i), shown: longKo(i + 100), expected: longKo(i + 200) }));
  const badRun = run([screen([bundle("단계별 결과 표", 80, bads), bundle("통계 표", 9, [])], "standard", null)], "multi", "01HZ0000000000000000000002");
  const noRun = { caseId: "over60", runId: null, note: "run 없음", screens: [] };
  const missing = ["접힌 코드 칸", "보내지 않음 칸", "응답 없음 칸", "1ms 미만", "60초 이상"];
  const html = renderHtml(args([okRun, badRun, noRun], { missing, waited: ["통계 60초 칸"] }));
  assert.ok(html.includes("보이지 않은 나머지 5칸"));
  assert.ok(html.includes("run 없음"));
  for (const m of missing) assert.ok(html.includes(m), m);
  const dir = process.env.VERIFY_PRINT_SAMPLE_OUT;
  if (dir) {
    mkdirSync(dir, { recursive: true });
    writeFileSync(join(dir, "print-report.html"), html);
  }
});

test("unreadable run, unopened screen and waited entry each count as one unmatched bundle", () => {
  const note = { caseId: "a", runId: null, note: "run을 읽지 못함", screens: [] };
  assert.deepEqual(summarize([note], []), { bundles: 1, matched: 0, cells: 0, pass: false });
  const good = [run([screen([bundle("x", 3, []), bundle("y", 2, [])])])];
  assert.deepEqual(summarize(good, []), { bundles: 2, matched: 2, cells: 5, pass: true });
  const unopened = [...good, run([{ kind: "summary", basis: null, bundles: [], opened: false }])];
  assert.deepEqual(summarize(unopened, []), { bundles: 3, matched: 2, cells: 5, pass: false });
  assert.deepEqual(summarize(good, ["통계 60초 칸"]), { bundles: 3, matched: 2, cells: 5, pass: false });
  assert.deepEqual(summarize([...good, note], ["a", "b"]), { bundles: 5, matched: 2, cells: 5, pass: false });
});

test("html top line and rawJson summary use the same numbers as summarize", () => {
  const runs = [run([screen([bundle("x", 3, [])])]), { caseId: "a", runId: null, note: "run 없음", screens: [] }];
  const a = args(runs);
  assert.ok(renderHtml(a).includes("1 / 2 묶음 일치(칸 3개)"));
  assert.deepEqual(rawJson(a).summary, { bundles: 2, matched: 1, cells: 3, pass: false });
  assert.equal(terminalLine(a.sum), "인쇄 숫자: 1 / 2 묶음 일치(칸 3개)");
});

test("html shows the unopened screen row, the rest line and the zero-cell bundle", () => {
  const html = renderHtml(args([run([{ kind: "summary", basis: null, bundles: [], opened: false }, screen([bundle("빈", 0, [])])])]));
  assert.ok(html.includes("화면을 열지 못했다."));
  assert.ok(html.includes("맞댄 칸이 없다"));
  const bads = Array.from({ length: 23 }, (_, i) => ({ where: `c${i}`, shown: "1", expected: "2" }));
  assert.ok(renderHtml(args([run([screen([bundle("x", 23, bads)])])])).includes("보이지 않은 나머지 3칸"));
});

test("S4: csp meta, control and format characters shown as text, nothing fetchable", () => {
  const html = renderHtml(args([run([screen([bundle("x", 1, [{ where: "a‮b", shown: "n\u0000ul", expected: "z​z" }])])])]));
  assert.ok(html.includes(`<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'">`));
  assert.ok(html.includes("\\u{202E}") && html.includes("\\u{0}") && html.includes("\\u{200B}"));
  assert.ok(!html.includes("‮") && !html.includes("\u0000"));
  assert.ok(!/<script|src=|href=/i.test(html));
  const long = renderHtml(args([run([screen([bundle("x", 1, [{ where: "‮".repeat(30), shown: "1", expected: "2" }])])])]));
  assert.ok(!long.includes("‮"));
});

// ── 비교 화면 ────────────────────────────────────────────────────────────

const R1 = "01JABCDEFGHJKMNPQRSTVWXYZ0";
const R2 = "01JZYXWVTSRQPNMKJHGFEDCBA9";
const R3 = "01JKKKKKKKKKKKKKKKKKKKKKK1";
const cmpScreen = (bundles, over = {}) => ({
  kind: "standard",
  basis: null,
  bundles,
  opened: true,
  pair: { before: "#AAAAAA", after: "#BBBBBB" },
  how: "pair",
  ...over,
});
const cmpRun = (screens, over = {}) => ({ caseId: "cmp_change", runId: null, runIds: [R1, R2, R3], note: null, screens, ...over });

test("compare_block_labels", () => {
  const runs = [
    cmpRun([
      cmpScreen([bundle("머리", 4, [])]),
      cmpScreen([bundle("머리", 4, [])], { kind: "summary" }),
      cmpScreen([bundle("머리", 4, [])], { how: "reversed" }),
      cmpScreen([bundle("머리", 4, [])], { how: "default" }),
      cmpScreen([bundle("머리", 4, [])], { how: "baseline" }),
    ]),
  ];
  const html = renderHtml(args(runs));
  assert.ok(html.includes("<h4>이전 #AAAAAA → 이후 #BBBBBB · 표준판</h4>"));
  assert.ok(html.includes("<h4>이전 #AAAAAA → 이후 #BBBBBB · 요약판</h4>"));
  assert.ok(html.includes("<h4>이전 #AAAAAA → 이후 #BBBBBB · 표준판 · 쌍을 거꾸로 줌</h4>"));
  assert.ok(html.includes("<h4>이전 #AAAAAA → 이후 #BBBBBB · 표준판 · 쌍을 주지 않음</h4>"));
  assert.ok(html.includes("<h4>이전 #AAAAAA → 이후 #BBBBBB · 표준판 · 기준 run을 줌</h4>"));
  assert.ok(html.includes(`<h3>1. cmp_change · run ${R1} · ${R2} · ${R3}</h3>`));
  // run 하나의 시험 제목은 그대로다
  const single = renderHtml(args([run([screen([bundle("x", 1, [])])])]));
  assert.ok(single.includes("<h3>1. steps · run 01HZ</h3>"));
});

test("compare_counts_in_summary: compare screens count with the single-run ones; unopened and out-of-scope ones are one unmatched bundle", () => {
  const good = cmpRun([cmpScreen([bundle("머리", 4, []), bundle("종합 상자", 5, [])])]);
  assert.deepEqual(summarize([good], []), { bundles: 2, matched: 2, cells: 9, pass: true });
  const mixed = [run([screen([bundle("x", 3, [])])]), good];
  assert.deepEqual(summarize(mixed, []), { bundles: 3, matched: 3, cells: 12, pass: true });
  const unopened = cmpRun([cmpScreen([], { opened: false })]);
  assert.deepEqual(summarize([unopened], []), { bundles: 1, matched: 0, cells: 0, pass: false });
  const out = cmpRun([cmpScreen([], { opened: false, note: "이 검사의 범위 밖(run이 완료 상태가 아님 (aborted))" })]);
  assert.deepEqual(summarize([good, out], []), { bundles: 3, matched: 2, cells: 9, pass: false });
  const noRuns = cmpRun([], { runIds: [], note: "run 없음" });
  assert.deepEqual(summarize([noRuns], []), { bundles: 1, matched: 0, cells: 0, pass: false });
  assert.ok(renderHtml(args([good, out])).includes("2 / 3 묶음 일치(칸 9개)"));
});

test("compare_raw_json: pair, how and run ids are carried and clipped", () => {
  const runs = [
    cmpRun([cmpScreen([bundle("머리", 4, [])], { how: "reversed" })], { runIds: [R1, "가".repeat(100)] }),
    run([screen([bundle("x", 1, [])])]),
  ];
  const raw = rawJson(args(runs));
  assert.deepEqual(raw.runs[0].runIds, [R1, "가".repeat(64) + "…"]);
  assert.equal(raw.runs[0].runId, null);
  assert.deepEqual(raw.runs[0].screens[0].pair, { before: "#AAAAAA", after: "#BBBBBB" });
  assert.equal(raw.runs[0].screens[0].how, "reversed");
  // run 하나의 결과에는 새 칸이 없다
  assert.ok(!("runIds" in raw.runs[1]));
  assert.ok(!("pair" in raw.runs[1].screens[0]) && !("how" in raw.runs[1].screens[0]));
  assert.equal(JSON.stringify(raw), JSON.stringify(JSON.parse(JSON.stringify(raw))));
});

test("compare_report_widest_case: nine screens with eight bundles of twenty-five 64-character notes render and are cut at twenty", () => {
  const long = (n) => `${n}`.padStart(3, "0") + "가".repeat(80);
  const bads = Array.from({ length: 25 }, (_, i) => ({ where: long(i), shown: long(i + 100), expected: long(i + 200) }));
  const names = ["머리", "종합 상자", "요약 문장", "핵심 지표 표", "단계별 95% 응답 시간 표", "단계별 평균 응답 시간 표", "단계별 오류 표", "속도 구간 비교 표"];
  const how = ["pair", "pair", "pair", "pair", "pair", "pair", "reversed", "default", "baseline"];
  const screens = how.map((h, i) => cmpScreen(names.map((n) => bundle(n, 30, bads)), { how: h, kind: i % 2 === 0 ? "standard" : "summary" }));
  const runs = [cmpRun(screens)];
  const html = renderHtml(args(runs));
  assert.equal(html.split("보이지 않은 나머지 5칸").length - 1, 9 * 8);
  assert.ok(!html.includes("가".repeat(65)));
  assert.ok(!html.includes(long(20)));
  const raw = rawJson(args(runs));
  for (const s of raw.runs[0].screens) for (const b of s.bundles) assert.equal(b.bad.length, 20);
});

test("compare_block_title_text_is_escaped", () => {
  const runs = [cmpRun([cmpScreen([bundle("머리", 1, [])], { pair: { before: "<b>#A", after: "#B&" } })], { runIds: ["<i>x"] })];
  const html = renderHtml(args(runs));
  assert.ok(!html.includes("<b>#A") && !html.includes("<i>x"));
  assert.ok(html.includes("&lt;b&gt;#A"));
});
