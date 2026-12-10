import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { spawn } from "node:child_process";
import { fileURLToPath } from "node:url";
import { reportCritFail, screenCritFail, critFailCriteria, reportCritPass, screenCritPass, critPassCriteria } from "./fixtures.mjs";
import { parseArgs, stageMessage, screensFor, measureLineOf, measureNote, casesOf, defaultOut, assertReportSize, checkRun, checkCompareCase } from "../src/cli.mjs";
import { summarize } from "../src/report.mjs";
import { pairSlow, screenSlow, side, BEFORE_ID, AFTER_ID } from "./fixtures-compare.mjs";

const ID1 = "01M9DPMZ4M30YGTH0ETJD5C52E";
const ID2 = "01M9DPN2Z7Z9NTWHTA0XVP6ER9";

test("parseArgs: spawn mode when the four paths are given", () => {
  assert.equal(parseArgs(["--controller-bin", "a", "--worker-bin", "b", "--verify-bin", "c", "--ui-dir", "d"]).mode, "spawn");
});
test("parseArgs: --run needs --controller", () => {
  assert.ok(parseArgs(["--run", ID1]).usage);
});
test("parseArgs: attach mode", () => {
  const a = parseArgs(["--controller", "http://127.0.0.1:8099", "--run", ID1, "--run", ID2]);
  assert.equal(a.mode, "attach");
  assert.equal(a.runs.length, 2);
});
test("parseArgs: only loopback controllers", () => {
  for (const u of ["http://10.0.0.5:8080", "https://example.com", "http://127.0.0.1.evil.com:80", "ftp://127.0.0.1:1"]) {
    assert.ok(parseArgs(["--controller", u, "--run", ID1]).usage, u);
  }
  for (const u of ["http://127.0.0.1:1", "http://localhost:8080", "http://[::1]:8080"]) {
    assert.equal(parseArgs(["--controller", u, "--run", ID1]).mode, "attach", u);
  }
});
test("parseArgs: run id must be a ULID", () => {
  assert.ok(parseArgs(["--controller", "http://127.0.0.1:1", "--run", "../../etc/passwd"]).usage);
  assert.ok(parseArgs(["--controller", "http://127.0.0.1:1", "--run", "01M9DPMZ4M30YGTH0ETJD5C52"]).usage);
});
test("parseArgs: unknown flag is a usage error", () => {
  assert.ok(parseArgs(["--nope"]).usage);
});
test("parseArgs: --controller alone, or spawn mode without the four paths, is a usage error", () => {
  assert.ok(parseArgs(["--controller", "http://127.0.0.1:1"]).usage);
  assert.ok(parseArgs(["--controller-bin", "x"]).usage);
});
test("parseArgs: attach mode does not take --only; spawn mode does", () => {
  assert.ok(parseArgs(["--controller", "http://127.0.0.1:1", "--run", ID1, "--only", "steps"]).usage);
  const s = parseArgs(["--controller-bin", "a", "--worker-bin", "b", "--verify-bin", "c", "--ui-dir", "d", "--only", "steps", "--out", "o"]);
  assert.equal(s.only, "steps");
  assert.equal(s.out, "o");
});
test("parseArgs: a flag without its value is a usage error", () => {
  assert.ok(parseArgs(["--controller-bin"]).usage);
});
test("stageMessage never echoes the error text", () => {
  const e = Object.assign(new Error("ENOENT: no such file, open '/Users/someone/secret/raw.json'"), { code: "ENOENT" });
  const m = stageMessage("read", e);
  assert.ok(!m.includes("/Users") && !m.includes("secret"));
  assert.ok(m.includes("결과를 읽지 못함") && m.includes("ENOENT"));
});
test("stageMessage: fixed text per stage, no code when the error has none", () => {
  assert.equal(stageMessage("spawn", new Error("x")), "컨트롤러를 띄우지 못함");
  assert.equal(stageMessage("verify", null), "검증 도구가 실패함");
  assert.equal(stageMessage("browser", { code: "E_X" }), "브라우저를 띄우지 못함 (E_X)");
  assert.equal(stageMessage("write", undefined), "보고서를 쓰지 못함");
});
test("screensFor: two without a basis block, four with", () => {
  assert.deepEqual(screensFor({}).map((s) => s.path), ["/print", "/print?kind=summary"]);
  assert.deepEqual(screensFor({ basis: { selected: "steady" } }).map((s) => s.path), [
    "/print?basis=steady",
    "/print?kind=summary&basis=steady",
    "/print?basis=whole",
    "/print?kind=summary&basis=whole",
  ]);
});
test("screensFor: kind and basis fields", () => {
  const s = screensFor({ basis: {} });
  assert.deepEqual(s.map((x) => [x.kind, x.basis]), [
    ["standard", "steady"],
    ["summary", "steady"],
    ["standard", "whole"],
    ["summary", "whole"],
  ]);
});
test("measureLineOf: only the fixed summary forms pass, nothing with an address, path or extra text", () => {
  const base = "http://127.0.0.1:43211";
  for (const ok of ["13 / 13 항목 일치, 실행 실패 0건", "51 / 52 항목 일치, 실행 실패 1건, 돌리지 않음 2건"]) {
    assert.equal(measureLineOf(ok, base), ok);
  }
  for (const bad of [
    `13 / 13 항목 일치, 실행 실패 0건 (${base}/x)`,
    `13 / 13 항목 일치, 실행 실패 0건 ${base}`,
    "13 / 13 항목 일치, 실행 실패 0건 /Users/x/out",
    "13 / 13 항목 일치, 실행 실패 0건\n/Users/x",
    "보고서: /tmp/x",
    "13 / 13 항목 일치",
  ]) {
    assert.equal(measureLineOf(bad, base), null, bad);
  }
  assert.equal(measureLineOf(null, base), null);
});
test("measureNote: unreadable summary line is stated, never omitted", () => {
  const base = "http://127.0.0.1:1";
  assert.equal(measureNote("3 / 3 항목 일치, 실행 실패 0건", base), "3 / 3 항목 일치, 실행 실패 0건");
  assert.equal(measureNote(null, base), "요약 줄을 읽지 못함");
  assert.equal(measureNote(`x ${base}`, base), "요약 줄을 읽지 못함");
});
test("casesOf: reads id and run_id, run-less cases have a null run id, nameless cases are kept as 이름 없음", () => {
  const cases = casesOf({ cases: [{ id: "steps", run_id: ID1 }, { id: "over60" }, { id: 5, run_id: ID2 }] });
  assert.deepEqual(cases, [
    { id: "steps", runId: ID1, runIds: null },
    { id: "over60", runId: null, runIds: null },
    { id: "(이름 없음)", runId: null, runIds: null },
  ]);
  assert.throws(() => casesOf({}));
});
test("parseArgs: controller port must be 1..65535", () => {
  for (const p of ["0", "65536", "99999"]) {
    assert.ok(parseArgs(["--controller", `http://127.0.0.1:${p}`, "--run", ID1]).usage, p);
  }
  assert.equal(parseArgs(["--controller", "http://127.0.0.1:65535", "--run", ID1]).mode, "attach");
});
test("parseArgs: repeated single-valued flags and flags taken as values are usage errors", () => {
  const four = ["--controller-bin", "a", "--worker-bin", "b", "--verify-bin", "c", "--ui-dir", "d"];
  assert.ok(parseArgs([...four, "--out", "x", "--out", "y"]).usage);
  assert.ok(parseArgs([...four, "--out", "--only", "steps"]).usage);
  assert.ok(parseArgs(["--controller-bin", "--worker-bin"]).usage);
});

function fakeBrowser(screens = []) {
  return {
    async readScreen() {
      return screens.shift() ?? null;
    },
  };
}
const idle = { closed: false };

test("checkRun: a malformed 200 report makes that run 'run을 읽지 못함', never throws", async () => {
  const fetchJson = async (url) => (url.endsWith("/report") ? {} : { status: "completed" });
  const { result } = await checkRun({ base: "http://127.0.0.1:1", browser: fakeBrowser(), caseId: "x", runId: ID1, scope: idle, fetchJson });
  assert.equal(result.note, "run을 읽지 못함");
  assert.deepEqual(result.screens, []);
});
test("checkRun: a run without an id is 'run 없음'", async () => {
  const { result } = await checkRun({ base: "http://127.0.0.1:1", browser: fakeBrowser(), caseId: "x", runId: null, scope: idle });
  assert.equal(result.note, "run 없음");
});
test("checkRun: a screen that cannot be read is opened:false", async () => {
  const report = { summary: { count: 5 }, scenario_yaml: "" };
  const fetchJson = async (url) => (url.endsWith("/report") ? report : { status: "completed", profile: {} });
  const { result } = await checkRun({ base: "http://127.0.0.1:1", browser: fakeBrowser(), caseId: "x", runId: ID1, scope: idle, fetchJson });
  assert.equal(result.note, null);
  assert.deepEqual(result.screens.map((s) => s.opened), [false, false]);
});

test("checkRun: the run's profile.criteria reaches checkScreen, so the speed table's fail cells pair with the limits", async () => {
  const report = reportCritFail();
  const run = { status: "completed", profile: { criteria: critFailCriteria() } };
  const fetchJson = async (url) => (url.endsWith("/report") ? report : run);
  const browser = fakeBrowser([screenCritFail("standard"), screenCritFail("summary")]);
  const { result, seen } = await checkRun({ base: "http://127.0.0.1:1", browser, caseId: "crit_fail", runId: ID1, scope: idle, fetchJson });
  assert.equal(result.note, null);
  assert.deepEqual(result.screens.map((x) => x.opened), [true, true]);
  for (const x of result.screens) for (const b of x.bundles) assert.deepEqual(b.bad, [], b.name);
  assert.ok(seen.has("속도 구간 판정 쌍 칸"));
  // 기준을 넘기지 않으면(옛 동작) 그 갈래는 나오지 않는다
  const bare = { status: "completed", profile: {} };
  const f2 = async (url) => (url.endsWith("/report") ? { ...report, verdict: undefined } : bare);
  const r2 = await checkRun({ base: "http://127.0.0.1:1", browser: fakeBrowser([screenCritFail("standard")]), caseId: "x", runId: ID1, scope: idle, fetchJson: f2 });
  assert.ok(!r2.seen.has("속도 구간 판정 쌍 칸"));
});

test("checkRun: a basis report whose verdict rows fall short of the criteria puts that basis's screens out of scope", async () => {
  // 기본 리포트는 판정 줄 3개 = 기준 3개, 유지 구간 기준 리포트는 서버가 다시 판정해 한 줄이 모자란다.
  const report = { ...reportCritPass(), basis: { selected: "steady" } };
  const steady = structuredClone(report);
  steady.verdict.criteria.pop();
  const whole = structuredClone(report);
  const run = { status: "completed", profile: { criteria: critPassCriteria() } };
  const fetchJson = async (url) => {
    if (url.endsWith("/report?basis=steady")) return steady;
    if (url.endsWith("/report?basis=whole")) return whole;
    if (url.endsWith("/report")) return report;
    return run;
  };
  const read = [];
  const browser = {
    async readScreen(url) {
      read.push(url.slice(url.indexOf("/print")));
      return screenCritPass();
    },
  };
  const { result } = await checkRun({ base: "http://127.0.0.1:1", browser, caseId: "crit_pass", runId: ID1, scope: idle, fetchJson });
  assert.equal(result.note, null);
  assert.deepEqual(read, ["/print?basis=whole", "/print?kind=summary&basis=whole"]);
  const why = "이 검사의 범위 밖(판정 줄 수가 기준 수와 다른 run은 이 검사의 범위 밖)";
  assert.deepEqual(
    result.screens.map((s) => [s.kind, s.basis, s.opened, s.note ?? null, s.bundles.length]),
    [
      ["standard", "steady", false, why, 0],
      ["summary", "steady", false, why, 0],
      ["standard", "whole", true, null, 11],
      ["summary", "whole", true, null, 7],
    ],
  );
  // 범위 밖 화면은 묶음 없이 어긋난 묶음 하나로 센다
  const sum = summarize([result], []);
  assert.equal(sum.bundles, 2 + 11 + 7);
  assert.equal(sum.pass, false);
  // 판정이 아예 없는 기준별 리포트도 같다
  const noVerdict = async (url) => (url.endsWith("/report?basis=steady") ? { ...steady, verdict: undefined } : fetchJson(url));
  const r2 = await checkRun({ base: "http://127.0.0.1:1", browser, caseId: "crit_pass", runId: ID1, scope: idle, fetchJson: noVerdict });
  assert.equal(r2.result.screens[0].note, "이 검사의 범위 밖(합격 기준은 있는데 판정이 없는 run은 이 검사의 범위 밖)");
});

for (const sig of ["SIGINT", "SIGHUP"]) test(`${sig} with the browser up: withCleanup finishes the slow stop and exits 130 (Playwright's own handler must be off)`, async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "vp-sigint-"));
  const marker = path.join(dir, "marker.txt");
  const child = spawn(process.execPath, [fileURLToPath(new URL("./sigint-child.mjs", import.meta.url)), marker], { stdio: "ignore" });
  try {
    let ended = false;
    const exited = new Promise((resolve) =>
      child.once("exit", (code) => {
        ended = true;
        resolve(code);
      }),
    );
    const deadline = Date.now() + 60000;
    while (!(fs.existsSync(marker) && fs.readFileSync(marker, "utf8").includes("ready"))) {
      assert.ok(!ended, "child ended before the browser was up (Chromium may not be installed; `just verify-print` installs it)");
      assert.ok(Date.now() < deadline, "child never became ready");
      await new Promise((r) => setTimeout(r, 100));
    }
    child.kill(sig);
    const code = await exited;
    const text = fs.readFileSync(marker, "utf8");
    assert.ok(text.includes("slow-stop done"), text);
    assert.equal(code, 130);
  } finally {
    if (child.exitCode === null && child.signalCode === null) child.kill("SIGKILL");
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
test("casesOf: a run id that is not a ULID is dropped", () => {
  assert.deepEqual(casesOf({ cases: [{ id: "a", run_id: "../x" }] }), [{ id: "a", runId: null, runIds: null }]);
});
test("cases_of_reads_run_ids", () => {
  const u1 = ID1;
  const u2 = ID2;
  const u3 = "01JKKKKKKKKKKKKKKKKKKKKKK1";
  assert.deepEqual(casesOf({ cases: [{ id: "cmp_change", compare: true, run_ids: [u1, u2, u3] }] }), [
    { id: "cmp_change", runId: null, runIds: [u1, u2, u3] },
  ]);
  assert.deepEqual(casesOf({ cases: [{ id: "cmp", compare: true, run_ids: [u1, u2] }] })[0].runIds, [u1, u2]);
  for (const bad of [[u1], [u1, u2, u3, u1], [u1, "../x"], "x", null, undefined, { 0: u1, 1: u2 }]) {
    assert.deepEqual(casesOf({ cases: [{ id: "cmp", compare: true, run_ids: bad }] }), [{ id: "cmp", runId: null, runIds: [] }]);
  }
  // 한 run짜리는 compare 표시가 없다
  assert.equal(casesOf({ cases: [{ id: "steps", run_id: ID1, run_ids: [u1, u2] }] })[0].runIds, null);
});
test("parse_args_pair", () => {
  const a = parseArgs(["--controller", "http://127.0.0.1:8099", "--pair", `${ID1},${ID2}`]);
  assert.equal(a.mode, "attach");
  assert.deepEqual(a.pairs, [[ID1, ID2]]);
  assert.deepEqual(a.runs, []);
  const b = parseArgs(["--controller", "http://127.0.0.1:8099", "--pair", `${ID1},${ID2}`, "--run", ID1, "--pair", `${ID2},${ID1}`]);
  assert.equal(b.mode, "attach");
  assert.deepEqual(b.pairs, [[ID1, ID2], [ID2, ID1]]);
  assert.deepEqual(b.runs, [ID1]);
  const c = ["--controller", "http://127.0.0.1:8099"];
  for (const bad of [`${ID1},${ID1}`, ID1, "x,y", `${ID1},${ID2},${ID1}`, `${ID1},`, ",", `${ID1.toLowerCase()},${ID1}`]) {
    assert.ok(parseArgs([...c, "--pair", bad]).usage, bad);
  }
  assert.ok(parseArgs([...c, "--pair"]).usage);
  assert.ok(parseArgs(c).usage);
  const four = ["--controller-bin", "a", "--worker-bin", "b", "--verify-bin", "c", "--ui-dir", "d"];
  assert.ok(parseArgs([...four, "--pair", `${ID1},${ID2}`]).usage);
  assert.ok(parseArgs([...c, "--pair", `${ID1},${ID2}`, "--only", "x"]).usage);
  assert.ok(parseArgs(["--pair", `${ID1},${ID2}`]).usage);
});

// ── 비교 시험 ────────────────────────────────────────────────────────────

const SCEN = "01JSCENSCENSCENSCENSCENS01";
const C1 = BEFORE_ID;
const C2 = AFTER_ID;
const C3 = "01JKKKKKKKKKKKKKKKKKKKKKK1";

/** 세 run: 만든 순서 = 잰 순서. 둘째가 pairSlow의 이후 run이다. */
function sidesOf(over3 = {}) {
  const pair = pairSlow();
  const one = pair.before;
  const two = pair.after;
  const three = side(C3, { run: { started_at: 3000, created_at: 2900, ...over3 }, report: structuredClone(pair.after.report) });
  for (const s of [one, two, three]) s.run.scenario_id = SCEN;
  return [one, two, three];
}

/** 주소마다 불린 횟수를 세는 가짜 fetchJson. fail = 실패시킬 주소 조각. */
function fakeFetch(sides, fail = null) {
  const counts = new Map();
  const fetchJson = async (url) => {
    counts.set(url, (counts.get(url) ?? 0) + 1);
    if (fail !== null && url.includes(fail)) throw new Error("200이 아님");
    const m = /\/api\/runs\/([0-9A-Z]{26})(\/report)?(\?.*)?$/u.exec(url);
    const s = sides.find((x) => x.id === m?.[1]);
    if (s === undefined) throw new Error("없음");
    return m[2] ? s.report : s.run;
  };
  return { fetchJson, counts };
}

function compareBrowser(answer = (kind) => screenSlow(kind)) {
  const urls = [];
  return {
    urls,
    async readCompareScreen(url) {
      urls.push(url);
      return answer(url.includes("kind=summary") ? "summary" : "standard", url);
    },
  };
}

const BASE = "http://127.0.0.1:1";

test("check_compare_case_reads_each_run_once", async () => {
  const sides = sidesOf();
  const { fetchJson, counts } = fakeFetch(sides);
  const browser = compareBrowser();
  const { result } = await checkCompareCase({ base: BASE, browser, caseId: "cmp_change", runIds: [C1, C2, C3], scope: idle, fetchJson });
  assert.equal(result.note, null);
  assert.equal(result.screens.length, 9);
  assert.equal(counts.size, 6);
  for (const [url, n] of counts) {
    assert.equal(n, 1, url);
    assert.ok(!url.includes("basis="), url);
  }
  for (const id of [C1, C2, C3]) {
    assert.equal(counts.get(`${BASE}/api/runs/${id}`), 1);
    assert.equal(counts.get(`${BASE}/api/runs/${id}/report`), 1);
  }
  assert.deepEqual(result.runIds, [C1, C2, C3]);
  assert.equal(result.runId, null);
});

test("check_compare_case_scenario_from_the_runs", async () => {
  const other = "01JFRSTFRSTFRSTFRSTFRSTF01";
  const sides = sidesOf();
  for (const s of sides) s.run.scenario_id = other;
  const { fetchJson } = fakeFetch(sides);
  const browser = compareBrowser();
  await checkCompareCase({ base: BASE, browser, caseId: "cmp_change", runIds: [C1, C2, C3], scope: idle, fetchJson });
  assert.ok(browser.urls.length > 0);
  for (const url of browser.urls) assert.ok(url.startsWith(`${BASE}/scenarios/${other}/compare/print?runs=${C1},${C2},${C3}`), url);
});

test("check_compare_case_scenario_id_not_a_ulid_opens_nothing", async () => {
  for (const bad of ["..", "a/b", "01JSCENSCENSCENSCENSCENS0", "01JSCENSCENSCENSCENSCENSO1"]) {
    const sides = sidesOf();
    for (const s of sides) s.run.scenario_id = bad;
    const { fetchJson } = fakeFetch(sides);
    const browser = compareBrowser();
    const { result } = await checkCompareCase({ base: BASE, browser, caseId: "cmp_change", runIds: [C1, C2, C3], scope: idle, fetchJson });
    assert.equal(result.note, "run을 읽지 못함", bad);
    assert.deepEqual(result.screens, []);
    assert.deepEqual(browser.urls, [], bad);
  }
});

test("check_compare_case_different_scenarios_still_open_the_screens", async () => {
  // 다른 시나리오의 run이 섞였는지는 미리 가리지 않는다: 화면을 열고, 화면이 안내 글을 그려 열리지 않음이 된다(spec R6).
  for (const which of [1, 2]) {
    const sides = sidesOf();
    sides[which].run.scenario_id = "01JFRSTFRSTFRSTFRSTFRSTF01";
    const { fetchJson } = fakeFetch(sides);
    const browser = compareBrowser(() => null);
    const { result } = await checkCompareCase({ base: BASE, browser, caseId: "cmp_change", runIds: [C1, C2, C3], scope: idle, fetchJson });
    assert.equal(result.note, null);
    assert.equal(browser.urls.length, 9);
    assert.equal(result.screens.length, 9);
    assert.ok(result.screens.every((s) => s.opened === false));
    assert.ok(browser.urls.every((u) => u.startsWith(`${BASE}/scenarios/${sides[0].run.scenario_id}/compare/print?`)));
  }
});

test("attach_pair_does_not_claim_the_three_run_default_branch", async () => {
  const sides = sidesOf().slice(0, 2);
  const { fetchJson } = fakeFetch(sides);
  const { result, seen } = await checkCompareCase({ base: BASE, browser: compareBrowser(), caseId: null, runIds: [C1, C2], scope: idle, fetchJson });
  assert.equal(result.screens[0].bundles[0].bad.length, 0);
  assert.equal(seen.has("비교: 쌍을 주지 않은 화면"), false);
});

test("check_compare_case_screen_labels_and_seen_branches", async () => {
  const sides = sidesOf();
  const { fetchJson } = fakeFetch(sides);
  const { result, seen } = await checkCompareCase({ base: BASE, browser: compareBrowser(), caseId: "cmp_change", runIds: [C1, C2, C3], scope: idle, fetchJson });
  assert.deepEqual(
    result.screens.map((s) => [s.kind, s.how, s.pair.before, s.pair.after]),
    [
      ["standard", "pair", "#VWXYZ0", "#EDCBA9"],
      ["summary", "pair", "#VWXYZ0", "#EDCBA9"],
      ["standard", "pair", "#VWXYZ0", "#KKKKK1"],
      ["summary", "pair", "#VWXYZ0", "#KKKKK1"],
      ["standard", "pair", "#EDCBA9", "#KKKKK1"],
      ["summary", "pair", "#EDCBA9", "#KKKKK1"],
      ["standard", "reversed", "#VWXYZ0", "#EDCBA9"],
      ["standard", "default", "#VWXYZ0", "#KKKKK1"],
      ["standard", "baseline", "#EDCBA9", "#KKKKK1"],
    ],
  );
  assert.equal(result.screens.every((s) => s.basis === null && s.opened), true);
  assert.deepEqual(result.screens[0].bundles.map((b) => b.name).slice(0, 2), ["머리", "종합 상자"]);
  assert.equal(result.screens[0].bundles.length, 8);
  assert.equal(result.screens[1].bundles.length, 4);
  assert.ok(seen instanceof Set);
});

test("check_compare_case_flow_branches_need_a_matching_head", async () => {
  // 첫째·둘째 run의 쌍은 screenSlow의 머리와 맞는다.
  const sides = sidesOf();
  const { fetchJson } = fakeFetch(sides);
  const matching = await checkCompareCase({ base: BASE, browser: compareBrowser(), caseId: "x", runIds: [C1, C2], scope: idle, fetchJson });
  assert.deepEqual(matching.result.screens.map((s) => s.bundles[0].bad.length), [0, 0, 0]);
  assert.ok(matching.seen.has("비교: 거꾸로 준 쌍"));
  assert.ok(!matching.seen.has("비교: 쌍을 주지 않은 화면"));
  assert.ok(!matching.seen.has("비교: 기준 run을 준 화면"));
  // 머리가 어긋난 화면은 갈래를 더하지 않는다
  const wrong = compareBrowser((kind) => {
    const s = screenSlow(kind);
    s.runs[0].shortId = "#ZZZZZZ";
    return s;
  });
  const bad = await checkCompareCase({ base: BASE, browser: wrong, caseId: "x", runIds: [C1, C2], scope: idle, fetchJson });
  assert.ok(bad.result.screens.every((s) => s.bundles[0].bad.length > 0));
  assert.ok(!bad.seen.has("비교: 거꾸로 준 쌍"));
});

test("check_compare_case_default_and_baseline_screens_add_their_branches", async () => {
  // 셋째 run을 잰 순서 맨 끝에 두고, 화면의 머리가 기대 쌍의 id를 말하게 한다.
  const sides = sidesOf();
  const { fetchJson } = fakeFetch(sides);
  const browser = compareBrowser((kind, url) => {
    const s = screenSlow(kind);
    const q = new URL(url).searchParams;
    if (q.has("baseline")) s.runs[0].shortId = "#EDCBA9";
    if (!q.has("pair")) s.runs[1].shortId = "#KKKKK1";
    return s;
  });
  const { result, seen } = await checkCompareCase({ base: BASE, browser, caseId: "cmp_change", runIds: [C1, C2, C3], scope: idle, fetchJson });
  const byHow = (how) => result.screens.filter((s) => s.how === how);
  assert.equal(byHow("default")[0].bundles[0].bad.length, 0);
  assert.equal(byHow("baseline")[0].bundles[0].bad.length, 0);
  assert.ok(seen.has("비교: 쌍을 주지 않은 화면"));
  assert.ok(seen.has("비교: 기준 run을 준 화면"));
});

test("check_compare_case_unreadable", async () => {
  const sides = sidesOf();
  const { fetchJson } = fakeFetch(sides, `${C2}/report`);
  const browser = compareBrowser();
  const { result } = await checkCompareCase({ base: BASE, browser, caseId: "cmp_change", runIds: [C1, C2, C3], scope: idle, fetchJson });
  assert.equal(result.note, "run을 읽지 못함");
  assert.deepEqual(result.screens, []);
  assert.deepEqual(browser.urls, []);
  // 던져도 그 시험만 같은 글이 된다
  const throwing = { async readCompareScreen() { throw new Error("x"); } };
  const r2 = await checkCompareCase({ base: BASE, browser: throwing, caseId: "cmp_change", runIds: [C1, C2], scope: idle, fetchJson: fakeFetch(sides).fetchJson });
  assert.equal(r2.result.note, "run을 읽지 못함");
  assert.deepEqual(r2.result.screens, []);
});

test("check_compare_case_out_of_scope_pair", async () => {
  const sides = sidesOf({ status: "aborted" });
  const { fetchJson } = fakeFetch(sides);
  const browser = compareBrowser();
  const { result } = await checkCompareCase({ base: BASE, browser, caseId: "cmp_change", runIds: [C1, C2, C3], scope: idle, fetchJson });
  const why = "이 검사의 범위 밖(run이 완료 상태가 아님 (aborted))";
  assert.deepEqual(
    result.screens.map((s) => [s.how, s.opened, s.note ?? null, s.bundles.length]),
    [
      ["pair", true, null, 8],
      ["pair", true, null, 4],
      ["pair", false, why, 0],
      ["pair", false, why, 0],
      ["pair", false, why, 0],
      ["pair", false, why, 0],
      ["reversed", true, null, 8],
      ["default", false, why, 0],
      ["baseline", false, why, 0],
    ],
  );
  // 범위 밖인 화면은 열지 않으므로 묶음 함수도 돌지 않는다
  assert.equal(browser.urls.length, 3);
  for (const url of browser.urls) assert.ok(!new URL(url).searchParams.get("pair").includes(C3), url);
  assert.ok(!browser.urls.some((u) => u.includes("baseline=")));
});

test("check_compare_case_screen_not_opened", async () => {
  const sides = sidesOf();
  const { fetchJson } = fakeFetch(sides);
  const { result } = await checkCompareCase({ base: BASE, browser: compareBrowser(() => null), caseId: "cmp_change", runIds: [C1, C2], scope: idle, fetchJson });
  assert.equal(result.note, null);
  assert.equal(result.screens.length, 3);
  for (const s of result.screens) {
    assert.equal(s.opened, false);
    assert.deepEqual(s.bundles, []);
    assert.equal(s.note, undefined);
  }
  // 어긋난 묶음 하나씩으로 센다
  assert.equal(summarize([result], []).bundles, 3);
});

test("check_compare_case_no_runs", async () => {
  const browser = compareBrowser();
  for (const runIds of [[], null, [C1], [C1, C1]]) {
    const { result } = await checkCompareCase({ base: BASE, browser, caseId: "cmp_change", runIds, scope: idle, fetchJson: fakeFetch([]).fetchJson });
    assert.equal(result.note, "run 없음", JSON.stringify(runIds));
    assert.deepEqual(result.screens, []);
  }
  assert.deepEqual(browser.urls, []);
});

test("attach_pair_opens_two_screens", async () => {
  const sides = sidesOf();
  const { fetchJson } = fakeFetch(sides);
  const browser = compareBrowser();
  const { result } = await checkCompareCase({ base: BASE, browser, caseId: null, runIds: [C2, C1], scope: idle, fetchJson });
  assert.equal(result.caseId, null);
  assert.deepEqual(result.screens.map((s) => [s.kind, s.how, s.opened]), [
    ["standard", "default", true],
    ["summary", "default", true],
  ]);
  assert.equal(browser.urls.length, 2);
  for (const url of browser.urls) {
    assert.equal(new URL(url).searchParams.get("runs"), `${C2},${C1}`);
    assert.ok(!url.includes("pair="), url);
  }
  assert.ok(!browser.urls[0].includes("kind="));
  assert.ok(browser.urls[1].endsWith("&kind=summary"));
  // 이전·이후는 입력한 순서(C2,C1)가 아니라 잰 순서(C1이 먼저)로 정해진다
  for (const s of result.screens) {
    assert.deepEqual(s.pair, { before: "#VWXYZ0", after: "#EDCBA9" });
    assert.equal(s.bundles[0].name, "머리");
    assert.equal(s.bundles[0].bad.length, 0);
  }
});
test("defaultOut is relative and UTC-stamped", () => {
  assert.equal(defaultOut(new Date(Date.UTC(2026, 11, 10, 3, 4, 5))), "verify-print-report/20261210-030405");
});
test("assertReportSize: more than 10,000 steps rows is refused", () => {
  assertReportSize({ steps: new Array(10000).fill(0), setup: { steps: [] } });
  assert.throws(() => assertReportSize({ steps: new Array(10001).fill(0) }));
  assert.throws(() => assertReportSize({ steps: [], setup: { steps: new Array(10001).fill(0) } }));
});
