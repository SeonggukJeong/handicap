// 비교 인쇄 화면의 쌍과 화면 목록, 쌍에서 따로 계산하는 기대 재료(spec R5·F3·F11·F12, 접근 (라)).
// 화면 코드(ui/src/print/compare)를 불러 쓰지 않고 규칙을 따로 쓴다.
import { parse } from "yaml";
import { scenarioSteps } from "./steps.mjs";

const isObj = (v) => typeof v === "object" && v !== null && !Array.isArray(v);

/** 잰 순서의 열쇠: `started_at ?? created_at` → `created_at` → id. */
function measuredKey(side) {
  const run = side.run;
  return [run.started_at ?? run.created_at, run.created_at, side.id];
}

function measuredBefore(x, y) {
  const kx = measuredKey(x);
  const ky = measuredKey(y);
  for (let i = 0; i < kx.length; i += 1) {
    if (kx[i] < ky[i]) return true;
    if (kx[i] > ky[i]) return false;
  }
  return true;
}

/** 두 Side를 잰 순서로 놓는다(F3). */
export function orderPair(x, y) {
  return measuredBefore(x, y) ? { before: x, after: y } : { before: y, after: x };
}

const query = (ids, rest = "") => `?runs=${ids.join(",")}${rest}`;

/** R5: 비교 시험 하나의 화면 목록. sides[i]는 runIds[i]의 Side. pair = 기대 쌍의 run id 둘(잰 순서). */
export function compareScreens(runIds, sides) {
  const byId = new Map(sides.map((s) => [s.id, s]));
  const measured = (a, b) => {
    const p = orderPair(byId.get(a), byId.get(b));
    return [p.before.id, p.after.id];
  };
  const out = [];
  for (let i = 0; i < runIds.length; i += 1) {
    for (let j = i + 1; j < runIds.length; j += 1) {
      const pair = measured(runIds[i], runIds[j]);
      const base = query(runIds, `&pair=${runIds[i]},${runIds[j]}`);
      out.push({ kind: "standard", how: "pair", query: base, pair });
      out.push({ kind: "summary", how: "pair", query: `${base}&kind=summary`, pair });
    }
  }
  out.push({
    kind: "standard",
    how: "reversed",
    query: query(runIds, `&pair=${runIds[1]},${runIds[0]}`),
    pair: measured(runIds[0], runIds[1]),
  });
  if (runIds.length >= 3) {
    const sorted = [...sides].sort((x, y) => (measuredBefore(x, y) ? -1 : 1));
    const last = sorted[sorted.length - 1].id;
    out.push({ kind: "standard", how: "default", query: query(runIds), pair: [sorted[0].id, last] });
    out.push({ kind: "standard", how: "baseline", query: query(runIds, `&baseline=${sorted[1].id}`), pair: [sorted[1].id, last] });
  }
  return out;
}

/** report.run[key]의 규칙 번호. 없으면 옛 규칙(1). */
export function ruleOf(report, key) {
  return report.run?.[key] ?? 1;
}

function readYaml(text) {
  try {
    const root = parse(text);
    return isObj(root) ? root : null;
  } catch {
    return null;
  }
}

const isStatusAssert = (a) => isObj(a) && ("status" in a || a.kind === "status" || a.kind === "status_any");

/** 시나리오 어디든(준비 스텝·반복·분기·동시 분기 안 포함) 상태 코드 검사가 있는가. */
function hasStatusAssert(node) {
  if (Array.isArray(node)) return node.some(hasStatusAssert);
  if (!isObj(node)) return false;
  if (Array.isArray(node.assert) && node.assert.some(isStatusAssert)) return true;
  return Object.values(node).some(hasStatusAssert);
}

/** 접근 (라): 규칙 번호가 둘 다 2이고 시나리오가 읽히고 상태 코드 검사가 없는 쌍. */
export function isSimplePair(pair) {
  for (const { report } of [pair.before, pair.after]) {
    if (ruleOf(report, "status_rule") !== 2) return false;
    const root = readYaml(report.scenario_yaml);
    if (root === null || hasStatusAssert(root)) return false;
  }
  return true;
}

/** 객체 키 순서를 무시한 JSON 글자. */
function canonical(value) {
  if (Array.isArray(value)) return `[${value.map(canonical).join(",")}]`;
  if (isObj(value)) {
    const keys = Object.keys(value).filter((k) => value[k] !== undefined).sort();
    return `{${keys.map((k) => `${JSON.stringify(k)}:${canonical(value[k])}`).join(",")}}`;
  }
  return JSON.stringify(value) ?? "null";
}

/** R12: 시나리오 글·profile·env·규칙 번호 둘·워커 수·기준(basis)이 모두 같은가. */
export function sameConditions(pair) {
  const [b, a] = [pair.before.report, pair.after.report];
  if (b.scenario_yaml !== a.scenario_yaml) return false;
  // 화면은 읽히지 않는 시나리오·프로필을 가진 쌍을 「다름」으로 적는다(fairness.ts) — 같다는 말이 더 넓어지면 안 된다
  if (readYaml(b.scenario_yaml) === null) return false;
  if (!isObj(b.run?.profile) || !isObj(a.run?.profile)) return false;
  if (canonical(b.run?.profile) !== canonical(a.run?.profile)) return false;
  if (canonical(b.run?.env) !== canonical(a.run?.env)) return false;
  for (const key of ["status_rule", "latency_rule"]) if (ruleOf(b, key) !== ruleOf(a, key)) return false;
  if ((b.worker_breakdown?.length ?? 0) !== (a.worker_breakdown?.length ?? 0)) return false;
  return (b.basis?.selected ?? null) === (a.basis?.selected ?? null);
}

/** 한 쪽의 판정 종류: 판정 줄에 못 지킨 것이 있으면 fail, 없으면 pass, 판정 자체가 없으면(기준 미설정) none. */
export function verdictKind(side) {
  const verdict = side.report.verdict;
  if (!isObj(verdict)) return "none";
  const failed = (Array.isArray(verdict.criteria) ? verdict.criteria : []).some((c) => c?.passed === false);
  return failed ? "fail" : "pass";
}

/** 두 리포트의 합격 기준이 열쇠 순서를 빼고 같은가. 읽을 수 없는 profile은 같다고 하지 않는다. */
export function sameCriteria(pair) {
  const [b, a] = [pair.before.report.run?.profile, pair.after.report.run?.profile];
  if (!isObj(b) || !isObj(a)) return false;
  return canonical(b.criteria ?? null) === canonical(a.criteria ?? null);
}

/** 기준이 같은 쌍에서 부적합 → 적합이면 good, 적합 → 부적합이면 bad, 그 밖은 null. */
export function verdictSignal(pair) {
  if (!sameCriteria(pair)) return null;
  const [b, a] = [verdictKind(pair.before), verdictKind(pair.after)];
  if (b === "fail" && a === "pass") return "good";
  if (b === "pass" && a === "fail") return "bad";
  return null;
}

/** 두 쪽이 같은 값으로 건 전체 상한(ms). 스텝 기준에 같은 지표가 있거나 값이 다르면 null. */
export function sharedLimit(pair, metric) {
  const field = metric === "mean" ? "max_mean_ms" : "max_p95_ms";
  const stepMetric = metric === "mean" ? "mean_ms" : "p95_ms";
  const crits = [pair.before.report.run?.profile?.criteria, pair.after.report.run?.profile?.criteria];
  if (!crits.every(isObj)) return null;
  const [b, a] = crits.map((c) => c[field]);
  if (typeof b !== "number" || typeof a !== "number" || b !== a) return null;
  const onStep = crits.some((c) => (Array.isArray(c.step_criteria) ? c.step_criteria : []).some((s) => s?.metric === stepMetric));
  return onStep ? null : b;
}

/** 한 쪽의 단계 줄: 그 쪽 시나리오의 단계 뒤에 그 쪽 리포트에만 있는 스텝 id. 같은 id는 첫 줄만. */
function linesOf(side) {
  const reportById = new Map();
  for (const s of side.report.steps ?? []) if (!reportById.has(s.step_id)) reportById.set(s.step_id, s);
  const lines = [];
  const seen = new Set();
  for (const s of scenarioSteps(side.report.scenario_yaml).main) {
    if (seen.has(s.id)) continue;
    seen.add(s.id);
    lines.push({ id: s.id, name: s.name });
  }
  for (const id of reportById.keys()) {
    if (seen.has(id)) continue;
    seen.add(id);
    lines.push({ id, name: id });
  }
  return { lines, reportById };
}

/** F11: 이후 쪽의 단계 줄 + 이전 쪽에만 있는 단계 줄. before·after = 그 리포트의 스텝 줄(없으면 null = 실행 안 됨). */
export function stepRows(pair) {
  const b = linesOf(pair.before);
  const a = linesOf(pair.after);
  const beforeIds = new Set(b.lines.map((l) => l.id));
  const afterIds = new Set(a.lines.map((l) => l.id));
  const row = (id, name, presence) => ({
    id,
    name,
    presence,
    before: b.reportById.get(id) ?? null,
    after: a.reportById.get(id) ?? null,
  });
  return [
    ...a.lines.map((l) => row(l.id, l.name, beforeIds.has(l.id) ? "both" : "afterOnly")),
    ...b.lines.filter((l) => !afterIds.has(l.id)).map((l) => row(l.id, l.name, "beforeOnly")),
  ];
}

const countOf = (step, code) => step?.status_counts?.[code] ?? 0;

/**
 * 한 단계가 오류로 세는 코드 칸(간단한 쌍): 400 이상·코드 0, 줄 순서는 코드 오름차순에 0이 숫자 뒤, 그다음 보내지 않음.
 * 건수가 어느 쪽에도 없는 칸은 내지 않는다. 실행되지 않은 쪽(null)의 건수는 0이다.
 */
export function errorCells(before, after) {
  const real = new Set();
  for (const step of [before, after]) {
    for (const [key, n] of Object.entries(step?.status_counts ?? {})) {
      if (/^\d+$/u.test(key) && n > 0) real.add(Number(key));
    }
  }
  const codes = [...real].filter((c) => c === 0 || c >= 400).sort((x, y) => (x === 0 ? 1 : y === 0 ? -1 : x - y));
  const cells = codes.map((code) => ({ code, before: countOf(before, code), after: countOf(after, code) }));
  const notSent = { code: "notSent", before: before?.not_sent ?? 0, after: after?.not_sent ?? 0 };
  if (notSent.before > 0 || notSent.after > 0) cells.push(notSent);
  return cells;
}

/** R14: 두 쪽 모두 실행된 단계의 오류 코드 가운데 건수 차이가 가장 큰 칸. 같으면 줄 순서가 앞선 것. 차이가 없으면 null. */
export function codeChange(pair) {
  let best = null;
  let bestDiff = 0;
  for (const row of stepRows(pair)) {
    if (row.before === null || row.after === null) continue;
    for (const cell of errorCells(row.before, row.after)) {
      const diff = Math.abs(cell.after - cell.before);
      if (diff > bestDiff) {
        bestDiff = diff;
        best = { name: row.name, code: cell.code, before: cell.before, after: cell.after };
      }
    }
  }
  return best;
}
