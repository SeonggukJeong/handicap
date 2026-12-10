// 명령 줄: 인자 읽기, 화면 목록, 전체 흐름. 터미널에는 정해 둔 글과 보고서 경로만 찍는다.
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { startController, runVerify, withCleanup, filterVerifyLine } from "./spawn.mjs";
import { openBrowser } from "./extract.mjs";
import { outOfScope, verdictOutOfScope, checkScreen, missingBranches, expectedBranches } from "./check.mjs";
import { summarize, terminalLine, renderHtml, rawJson } from "./report.mjs";

const ULID = /^[0-9A-HJKMNP-TV-Z]{26}$/i;
const LOOPBACK = /^http:\/\/(127\.0\.0\.1|localhost|\[::1\]):\d{1,5}$/;
const MAX_BODY = 64 * 1024 * 1024;
const MAX_REPORT_STEPS = 10000;
const FETCH_TIMEOUT_MS = 30000;
const VALUE_FLAGS = {
  "--controller": "controller",
  "--run": "run",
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
].join("\n");

function validController(url) {
  if (!LOOPBACK.test(url)) return false;
  const port = Number(url.slice(url.lastIndexOf(":") + 1));
  return port >= 1 && port <= 65535;
}

export function parseArgs(argv) {
  const got = { runs: [] };
  for (let i = 0; i < argv.length; i += 1) {
    const key = VALUE_FLAGS[argv[i]];
    if (key === undefined || i + 1 >= argv.length) return { usage: USAGE };
    const value = argv[i + 1];
    i += 1;
    if (value.startsWith("--")) return { usage: USAGE };
    if (key === "run") got.runs.push(value);
    else if (got[key] !== undefined) return { usage: USAGE };
    else got[key] = value;
  }
  if (got.controller !== undefined && !validController(got.controller)) return { usage: USAGE };
  if (got.runs.some((r) => !ULID.test(r))) return { usage: USAGE };
  if (got.runs.length > 0) {
    if (got.controller === undefined || got.only !== undefined) return { usage: USAGE };
    return { mode: "attach", controller: got.controller, runs: got.runs, out: got.out };
  }
  if (got.controller !== undefined) return { usage: USAGE };
  const { controllerBin, workerBin, verifyBin, uiDir } = got;
  if (!controllerBin || !workerBin || !verifyBin || !uiDir) return { usage: USAGE };
  return { mode: "spawn", runs: [], out: got.out, only: got.only, controllerBin, workerBin, verifyBin, uiDir };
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

/** `raw.json`의 시험 목록. run id가 없거나 ULID가 아니면 null, 이름이 없는 시험은 run 없이 「(이름 없음)」으로 남긴다. */
export function casesOf(raw) {
  if (!Array.isArray(raw?.cases)) throw new Error("cases 없음");
  return raw.cases.map((c) =>
    typeof c?.id === "string"
      ? { id: c.id, runId: typeof c.run_id === "string" && ULID.test(c.run_id) ? c.run_id : null }
      : { id: NAMELESS, runId: null },
  );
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
    cases = args.runs.map((runId) => ({ id: null, runId }));
  }
  if (scope.closed) throw new Error("끊김");
  const browser = await stage("browser", () => openBrowser(base));
  scope.register(() => browser.close());

  const runs = [];
  const waited = [];
  const allSeen = new Set();
  for (const c of cases) {
    if (scope.closed) return 130;
    const { result, seen } = await checkRun({ base, browser, caseId: c.id, runId: c.runId, scope });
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
