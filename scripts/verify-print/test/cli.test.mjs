import { test } from "node:test";
import assert from "node:assert/strict";
import { parseArgs, stageMessage, screensFor, measureLineOf, casesOf, defaultOut, assertReportSize } from "../src/cli.mjs";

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
test("measureLineOf: the base address never reaches the report line", () => {
  const base = "http://127.0.0.1:43211";
  const line = `13 / 13 항목 일치, 실행 실패 0건 (${base}/x)`;
  const out = measureLineOf(line, base);
  assert.ok(!out.includes("127.0.0.1") && !out.includes("43211"));
  assert.ok(out.startsWith("13 / 13 항목 일치"));
  assert.equal(measureLineOf(null, base), null);
});
test("casesOf: reads id and run_id, run-less cases have a null run id", () => {
  const cases = casesOf({ cases: [{ id: "steps", run_id: ID1 }, { id: "over60" }, { id: 5 }] });
  assert.deepEqual(cases, [
    { id: "steps", runId: ID1 },
    { id: "over60", runId: null },
  ]);
  assert.throws(() => casesOf({}));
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
