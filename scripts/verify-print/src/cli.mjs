// 명령 줄: 인자 읽기, 화면 목록, 전체 흐름. 터미널에는 정해 둔 글과 보고서 경로만 찍는다.
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { startController, runVerify, withCleanup, filterVerifyLine } from "./spawn.mjs";
import { openBrowser } from "./extract.mjs";
import { outOfScope, verdictOutOfScope, checkScreen, checkCompareScreen, missingBranches, expectedBranches } from "./check.mjs";
import { compareScreens } from "./compare.mjs";
import { summarize, terminalLine, renderHtml, rawJson } from "./report.mjs";

const ULID = /^[0-9A-HJKMNP-TV-Z]{26}$/i;
const LOOPBACK = /^http:\/\/(127\.0\.0\.1|localhost|\[::1\]):\d{1,5}$/;
const MAX_BODY = 64 * 1024 * 1024;
const MAX_REPORT_STEPS = 10000;
const FETCH_TIMEOUT_MS = 30000;
const VALUE_FLAGS = {
  "--controller": "controller",
  "--run": "run",
  "--pair": "pair",
  "--out": "out",
  "--only": "only",
  "--controller-bin": "controllerBin",
  "--worker-bin": "workerBin",
  "--verify-bin": "verifyBin",
  "--ui-dir": "uiDir",
};
const USAGE = [
  "사용법:",
  "  just verify-print [--only <시험 id>] [--out <폴더>]",
  "  node scripts/verify-print/run.mjs --controller http://127.0.0.1:<포트> --run <run id> [--run <run id> …] [--out <폴더>]",
  "  node scripts/verify-print/run.mjs --controller http://127.0.0.1:<포트> --pair <run id>,<run id> [--pair <run id>,<run id> …] [--run <run id> …] [--out <폴더>]",
].join("\n");

/** `--pair`의 값: ULID 둘(서로 다름)을 쉼표로 이은 글. 아니면 null. */
function pairOf(value) {
  const ids = value.split(",");
  if (ids.length !== 2 || !ids.every((id) => ULID.test(id))) return null;
  return ids[0].toUpperCase() === ids[1].toUpperCase() ? null : ids;
}

function validController(url) {
  if (!LOOPBACK.test(url)) return false;
  const port = Number(url.slice(url.lastIndexOf(":") + 1));
  return port >= 1 && port <= 65535;
}

export function parseArgs(argv) {
  const got = { runs: [], pairs: [] };
  for (let i = 0; i < argv.length; i += 1) {
    const key = VALUE_FLAGS[argv[i]];
    if (key === undefined || i + 1 >= argv.length) return { usage: USAGE };
    const value = argv[i + 1];
    i += 1;
    if (value.startsWith("--")) return { usage: USAGE };
    if (key === "run") got.runs.push(value);
    else if (key === "pair") {
      const ids = pairOf(value);
      if (ids === null) return { usage: USAGE };
      got.pairs.push(ids);
    } else if (got[key] !== undefined) return { usage: USAGE };
    else got[key] = value;
  }
  if (got.controller !== undefined && !validController(got.controller)) return { usage: USAGE };
  if (got.runs.some((r) => !ULID.test(r))) return { usage: USAGE };
  if (got.runs.length > 0 || got.pairs.length > 0) {
    if (got.controller === undefined || got.only !== undefined) return { usage: USAGE };
    return { mode: "attach", controller: got.controller, runs: got.runs, pairs: got.pairs, out: got.out };
  }
  if (got.controller !== undefined) return { usage: USAGE };
  const { controllerBin, workerBin, verifyBin, uiDir } = got;
  if (!controllerBin || !workerBin || !verifyBin || !uiDir) return { usage: USAGE };
  return { mode: "spawn", runs: [], pairs: [], out: got.out, only: got.only, controllerBin, workerBin, verifyBin, uiDir };
}

export function screensFor(report) {
  const bases = report?.basis ? ["steady", "whole"] : [null];
  const out = [];
  for (const basis of bases) {
    for (const kind of ["standard", "summary"]) {
      const query = [];
      if (kind === "summary") query.push("kind=summary");
      if (basis) query.push(`basis=${basis}`);
      out.push({ kind, basis, path: query.length > 0 ? `?${query.join("&")}` : "" });
    }
  }
  return out.map((s) => ({ ...s, path: `/print${s.path}` }));
}

const STAGE = {
  spawn: "컨트롤러를 띄우지 못함",
  verify: "검증 도구가 실패함",
  read: "결과를 읽지 못함",
  browser: "브라우저를 띄우지 못함",
  write: "보고서를 쓰지 못함",
};

/** 단계별로 정해 둔 글. 오류의 글·스택은 경로를 품을 수 있어 싣지 않고, 있으면 `code`만 덧붙인다. */
export function stageMessage(stage, err) {
  const base = STAGE[stage] ?? STAGE.verify;
  const code = typeof err?.code === "string" ? err.code : null;
  return code === null ? base : `${base} (${code})`;
}

const MEASURE_LINE = /^\d+ \/ \d+ 항목 일치, 실행 실패 \d+건(, 돌리지 않음 \d+건)?$/;

/** 보고서·터미널에 싣는 측정 검증 요약 줄: 검증 도구가 찍는 고정 꼴만 받고, 그 밖은 null. */
export function measureLineOf(line, base) {
  if (line === null || line === undefined) return null;
  const filtered = filterVerifyLine(line, base);
  return filtered !== null && MEASURE_LINE.test(filtered) ? filtered : null;
}

/** 검증 도구를 돌린 뒤의 측정 결과 글: 요약 줄이 고정 꼴이 아니면 숨기지 않고 못 읽었다고 적는다. */
export function measureNote(line, base) {
  return measureLineOf(line, base) ?? "요약 줄을 읽지 못함";
}

const NAMELESS = "(이름 없음)";

const MIN_COMPARE_RUNS = 2;
const MAX_COMPARE_RUNS = 3; // crates/verify/src/exports_compare.rs MAX_RUNS

/** 비교 시험의 run id 목록: ULID 2~3개의 배열이 아니면 빈 배열(「run 없음」이 된다). */
function runIdsOf(value) {
  const ok =
    Array.isArray(value) &&
    value.length >= MIN_COMPARE_RUNS &&
    value.length <= MAX_COMPARE_RUNS &&
    value.every((id) => typeof id === "string" && ULID.test(id));
  return ok ? [...value] : [];
}

/**
 * `raw.json`의 시험 목록. run id가 없거나 ULID가 아니면 null, 이름이 없는 시험은 run 없이 「(이름 없음)」으로 남긴다.
 * 비교 시험(`compare: true`)은 `runIds`에 run id 배열을 싣고 `runId`는 null이다. 한 run짜리의 `runIds`는 null.
 */
export function casesOf(raw) {
  if (!Array.isArray(raw?.cases)) throw new Error("cases 없음");
  return raw.cases.map((c) => {
    if (typeof c?.id !== "string") return { id: NAMELESS, runId: null, runIds: null };
    if (c.compare === true) return { id: c.id, runId: null, runIds: runIdsOf(c.run_ids) };
    return { id: c.id, runId: typeof c.run_id === "string" && ULID.test(c.run_id) ? c.run_id : null, runIds: null };
  });
}

const pad = (n) => String(n).padStart(2, "0");

export function defaultOut(now = new Date()) {
  const stamp =
    `${now.getUTCFullYear()}${pad(now.getUTCMonth() + 1)}${pad(now.getUTCDate())}` +
    `-${pad(now.getUTCHours())}${pad(now.getUTCMinutes())}${pad(now.getUTCSeconds())}`;
  return `verify-print-report/${stamp}`;
}

export function assertReportSize(report) {
  const over = (a) => Array.isArray(a) && a.length > MAX_REPORT_STEPS;
  if (over(report?.steps) || over(report?.setup?.steps)) throw new Error("리포트가 너무 큼");
}

/** 루프백 컨트롤러에서 JSON을 받는다. 리다이렉트는 오류, 본문은 64 MiB까지. */
async function getJson(url) {
  const res = await fetch(url, { redirect: "error", signal: AbortSignal.timeout(FETCH_TIMEOUT_MS) });
  if (res.status !== 200) {
    await res.body?.cancel();
    throw new Error("200이 아님");
  }
  const chunks = [];
  let size = 0;
  for await (const chunk of res.body) {
    size += chunk.length;
    if (size > MAX_BODY) {
      await res.body.cancel();
      throw new Error("본문이 너무 큼");
    }
    chunks.push(chunk);
  }
  return JSON.parse(Buffer.concat(chunks).toString("utf8"));
}

const apiRun = (base, id) => `${base}/api/runs/${id}`;

/** run 하나를 읽고 화면마다 맞댄다. 맞대는 도중 무엇이 던져져도 그 run만 「run을 읽지 못함」이 된다. */
export async function checkRun(args) {
  try {
    return await checkRunUnguarded(args);
  } catch {
    return { result: { caseId: args.caseId, runId: args.runId, note: "run을 읽지 못함", screens: [] }, seen: new Set() };
  }
}

async function checkRunUnguarded({ base, browser, caseId, runId, scope, fetchJson = getJson }) {
  const result = { caseId, runId, note: null, screens: [] };
  const seen = new Set();
  if (runId === null) return { result: { ...result, note: "run 없음" }, seen };
  let run;
  let report;
  try {
    run = await fetchJson(apiRun(base, runId));
    report = await fetchJson(`${apiRun(base, runId)}/report`);
    assertReportSize(report);
  } catch {
    return { result: { ...result, note: "run을 읽지 못함" }, seen };
  }
  const reason = outOfScope(run, report);
  if (reason !== null) return { result: { ...result, note: `이 검사의 범위 밖(${reason})` }, seen };
  const criteria = run.profile?.criteria ?? null;
  for (const s of screensFor(report)) {
    if (scope.closed) break;
    let basisReport = report;
    if (s.basis !== null) {
      try {
        basisReport = await fetchJson(`${apiRun(base, runId)}/report?basis=${s.basis}`);
        assertReportSize(basisReport);
      } catch {
        result.screens.push({ kind: s.kind, basis: s.basis, bundles: [], opened: false });
        continue;
      }
      // 기준별 리포트는 다시 판정한 것이라 판정 줄 수가 기본 리포트와 다를 수 있다 — 그 화면만 열지 않고 범위 밖으로 둔다.
      const why = verdictOutOfScope(criteria, basisReport);
      if (why !== null) {
        result.screens.push({ kind: s.kind, basis: s.basis, bundles: [], opened: false, note: `이 검사의 범위 밖(${why})` });
        continue;
      }
    }
    const screen = await browser.readScreen(`${base}/runs/${runId}${s.path}`);
    if (screen === null) {
      result.screens.push({ kind: s.kind, basis: s.basis, bundles: [], opened: false });
      continue;
    }
    const bundles = checkScreen({ screen, report: basisReport, runId, kind: s.kind, seen, criteria });
    result.screens.push({ kind: s.kind, basis: s.basis, bundles, opened: true });
  }
  return { result, seen };
}

const shortOf = (id) => `#${id.slice(-6)}`;

/**
 * 비교 시험 하나를 읽고 화면마다 맞댄다. caseId가 null이면 붙기 방식의 `--pair`라 고른 쌍의 두 화면만 연다.
 * 무엇이 던져져도 그 시험만 「run을 읽지 못함」이 된다.
 */
export async function checkCompareCase(args) {
  try {
    return await checkCompareCaseUnguarded(args);
  } catch {
    const runIds = Array.isArray(args.runIds) ? args.runIds : [];
    return { result: { caseId: args.caseId, runId: null, runIds, note: "run을 읽지 못함", screens: [] }, seen: new Set() };
  }
}

async function checkCompareCaseUnguarded({ base, browser, caseId, runIds, scope, fetchJson = getJson }) {
  const ids = Array.isArray(runIds) ? runIds : [];
  const result = { caseId, runId: null, runIds: ids, note: null, screens: [] };
  const seen = new Set();
  const distinct = new Set(ids.map((id) => id.toUpperCase())).size === ids.length;
  if (ids.length < MIN_COMPARE_RUNS || ids.length > MAX_COMPARE_RUNS || !distinct) return { result: { ...result, note: "run 없음" }, seen };
  const sides = [];
  try {
    for (const id of ids) {
      const run = await fetchJson(apiRun(base, id));
      const report = await fetchJson(`${apiRun(base, id)}/report`);
      assertReportSize(report);
      sides.push({ id, run, report });
    }
    // 주소에 들어가는 값이라 ULID만 받는다. 다른 시나리오의 run이 섞였는지는 가리지 않는다 — 화면이 안내 글을 그려 「열리지 않음」이 된다(spec R6).
    const scenario = sides[0].run.scenario_id;
    if (typeof scenario !== "string" || !ULID.test(scenario)) throw new Error("시나리오 없음");
  } catch {
    return { result: { ...result, note: "run을 읽지 못함" }, seen };
  }
  // 범위 밖인 run이 낀 쌍은 열지 않는다: 묶음 함수가 요청 0건 쪽의 「–」 표시 같은 것을 모른다(spec R7).
  const reasons = new Map(sides.map((s) => [s.id, outOfScope(s.run, s.report)]));
  const byId = new Map(sides.map((s) => [s.id, s]));
  const screenBase = `${base}/scenarios/${encodeURIComponent(sides[0].run.scenario_id)}/compare/print`;
  // 붙기 방식의 `--pair`는 주소에 쌍을 주지 않고(`runs=a,b`) 이전·이후는 잰 순서로 정한다(spec R9)
  const attachList = () =>
    compareScreens(ids, sides)
      .filter((s) => s.how === "pair")
      .map((s) => ({ ...s, how: "default", query: `?runs=${ids.join(",")}${s.kind === "summary" ? "&kind=summary" : ""}` }));
  const list = caseId === null ? attachList() : compareScreens(ids, sides);
  for (const s of list) {
    if (scope.closed) break;
    const label = { kind: s.kind, basis: null, pair: { before: shortOf(s.pair[0]), after: shortOf(s.pair[1]) }, how: s.how };
    const reason = reasons.get(s.pair[0]) ?? reasons.get(s.pair[1]) ?? null;
    if (reason !== null) {
      result.screens.push({ ...label, bundles: [], opened: false, note: `이 검사의 범위 밖(${reason})` });
      continue;
    }
    const screen = await browser.readCompareScreen(`${screenBase}${s.query}`);
    if (screen === null) {
      result.screens.push({ ...label, bundles: [], opened: false });
      continue;
    }
    const pair = { before: byId.get(s.pair[0]), after: byId.get(s.pair[1]) };
    const bundles = checkCompareScreen({ screen, pair, kind: s.kind, seen });
    result.screens.push({ ...label, bundles, opened: true });
    // 쌍을 어떻게 줬는지는 머리가 맞아야 말할 수 있다: 열린 화면의 머리 묶음이 일치했을 때만 갈래를 더한다.
    const head = bundles[0];
    // `--pair`의 run 둘짜리 화면은 run 셋에서 쌍을 고르는 갈래를 밟은 것이 아니다.
    if (caseId !== null && head.bad.length === 0 && head.cells >= 1) {
      if (s.how === "default") seen.add("비교: 쌍을 주지 않은 화면");
      if (s.how === "baseline") seen.add("비교: 기준 run을 준 화면");
      if (s.how === "reversed") seen.add("비교: 거꾸로 준 쌍");
    }
  }
  return { result, seen };
}

function waitedFor(result, seen) {
  if (result.caseId === null) return [];
  return expectedBranches(result.caseId)
    .filter((b) => !seen.has(b))
    .map((b) => `${result.caseId}: ${b}`);
}

class StageError extends Error {
  constructor(stage, cause) {
    super(stage);
    this.stage = stage;
    this.cause = cause;
  }
}

async function stage(name, fn) {
  try {
    return await fn();
  } catch (e) {
    if (e instanceof StageError) throw e;
    throw new StageError(name, e);
  }
}

async function flow(args, scope, out) {
  const outAbs = path.resolve(out);
  await stage("write", () => fs.mkdir(outAbs, { recursive: true }));

  let base;
  let measureLine = null;
  let cases;
  let version = "";
  if (args.mode === "spawn") {
    const tmp = await stage("spawn", () => fs.mkdtemp(path.join(os.tmpdir(), "verify-print-")));
    scope.register(() => fs.rm(tmp, { recursive: true, force: true }));
    const started = await stage("spawn", () =>
      startController({ bin: args.controllerBin, workerBin: args.workerBin, uiDir: args.uiDir, dbDir: tmp, scope }),
    );
    base = started.base;
    const measureDir = path.join(outAbs, "measure");
    const verified = await stage("verify", () =>
      runVerify({ bin: args.verifyBin, base, outDir: measureDir, only: args.only, scope, hide: [tmp, outAbs] }),
    );
    if (scope.closed) return 130;
    if (verified.code === 130) return 130;
    if (verified.code !== 0 && verified.code !== 1) throw new StageError("verify", null);
    measureLine = measureNote(verified.summaryLine, base);
    const raw = await stage("read", async () => JSON.parse(await fs.readFile(path.join(measureDir, "raw.json"), "utf8")));
    cases = await stage("read", async () => casesOf(raw));
    version = typeof raw.version === "string" ? raw.version : "";
  } else {
    base = args.controller;
    cases = [
      ...args.runs.map((runId) => ({ id: null, runId, runIds: null })),
      ...args.pairs.map((pair) => ({ id: null, runId: null, runIds: pair })),
    ];
  }
  if (scope.closed) throw new Error("끊김");
  const browser = await stage("browser", () => openBrowser(base));
  scope.register(() => browser.close());

  const runs = [];
  const waited = [];
  const allSeen = new Set();
  for (const c of cases) {
    if (scope.closed) return 130;
    const { result, seen } =
      c.runIds === null
        ? await checkRun({ base, browser, caseId: c.id, runId: c.runId, scope })
        : await checkCompareCase({ base, browser, caseId: c.id, runIds: c.runIds, scope });
    runs.push(result);
    waited.push(...waitedFor(result, seen));
    for (const b of seen) allSeen.add(b);
  }
  if (scope.closed) return 130;

  const sum = summarize(runs, waited);
  const missing = missingBranches(allSeen);
  const doc = { runs, sum, measureLine, missing, waited, startedUtc: new Date().toISOString(), version };
  await stage("write", async () => {
    await fs.writeFile(path.join(outAbs, "print-report.html"), renderHtml(doc));
    await fs.writeFile(path.join(outAbs, "print-raw.json"), JSON.stringify(rawJson(doc), null, 2) + "\n");
  });
  if (scope.closed) return 130;
  process.stdout.write(`${terminalLine(sum)}\n`);
  if (measureLine !== null) process.stdout.write(`측정 검증: ${measureLine}\n`);
  process.stdout.write(`보고서: ${out.replace(/\/+$/, "")}/print-report.html\n`);
  return sum.pass ? 0 : 1;
}

export async function main(argv) {
  const args = parseArgs(argv);
  if (args.usage !== undefined) {
    process.stderr.write(`${args.usage}\n`);
    return 2;
  }
  const out = args.out ?? defaultOut();
  try {
    return await withCleanup(async (scope) => {
      try {
        return await flow(args, scope, out);
      } catch (e) {
        if (scope.closed) return 2;
        if (e instanceof StageError) process.stderr.write(`${stageMessage(e.stage, e.cause)}\n`);
        else process.stderr.write(`${stageMessage("verify", e)}\n`);
        return 2;
      }
    });
  } catch {
    process.stderr.write("프로세스를 내리지 못함\n");
    return 2;
  }
}
