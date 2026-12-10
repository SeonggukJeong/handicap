import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { spawn } from "node:child_process";
import { fileURLToPath } from "node:url";
import { reportCritFail, screenCritFail, critFailCriteria, reportCritPass, screenCritPass, critPassCriteria } from "./fixtures.mjs";
import { parseArgs, stageMessage, screensFor, measureLineOf, measureNote, casesOf, defaultOut, assertReportSize, checkRun } from "../src/cli.mjs";
import { summarize } from "../src/report.mjs";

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
    { id: "steps", runId: ID1 },
    { id: "over60", runId: null },
    { id: "(이름 없음)", runId: null },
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
  assert.deepEqual(casesOf({ cases: [{ id: "a", run_id: "../x" }] }), [{ id: "a", runId: null }]);
});
test("defaultOut is relative and UTC-stamped", () => {
  assert.equal(defaultOut(new Date(Date.UTC(2026, 11, 10, 3, 4, 5))), "verify-print-report/20261210-030405");
});
test("assertReportSize: more than 10,000 steps rows is refused", () => {
  assertReportSize({ steps: new Array(10000).fill(0), setup: { steps: [] } });
  assert.throws(() => assertReportSize({ steps: new Array(10001).fill(0) }));
  assert.throws(() => assertReportSize({ steps: [], setup: { steps: new Array(10001).fill(0) } }));
});
