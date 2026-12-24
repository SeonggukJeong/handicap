import { sampleNotice } from "../../compare/sampleNotice";
import { ruleNotice } from "../../compare/statusRuleNotice";
import { ko } from "../../i18n/ko";
import { formatDurationKo } from "../../i18n/duration";
import { comparedConnections, type ConnectionName } from "../../api/connectionMode";
import { reportLatencyBasis } from "../../api/latencyBasis";
import {
  reportLatencyRule,
  reportStatusRule,
  type DataBinding,
  type Profile,
} from "../../api/schemas";
import { profileDurationSeconds, seedBindingsFrom } from "../../api/runPrefill";
import { deriveLoadMode, fixedTarget } from "../../components/run/loadModel";
import { conditionsBox, rampSeconds } from "../conditions";
import { stepNo } from "../format";
import { checkOf, type StatusCheck, type StepFacts } from "../scenarioFacts";
import { expandCriteria } from "../verdict";
import type { RunModel } from "./runModel";
import { setupShareName } from "../../compare/setupShareNotice";
import { setupSteps } from "../../scenario/model";
import { setupUsedVars } from "../../scenario/setupUsedVars";
import { parseScenarioDoc } from "../../scenario/yamlDoc";

export type FairKey = "load" | "env" | "scenario" | "criteria";
export type FairCard = { key: FairKey; title: string; same: boolean; line: string };
export type CondRow = { label: string; before: string; after: string; differs: boolean };
export type Fairness = {
  cards: FairCard[];
  statusLines: string[];
  anyDiff: boolean;
  diffNames: string[];
  criteriaSame: boolean;
  oneLine: string;
  condRows: CondRow[];
  /** 두 측정의 응답 시간 표본이 달라 숫자를 그대로 비교하기 어렵다는 안내. */
  sampleLine: string | null;
  ruleLine: string | null;
  /** 두 측정의 응답 시간 기준이 다를 때의 안내. */
  latencyBasisLine: string | null;
  /** 두 측정의 연결 방식이 다를 때의 안내. */
  connectionLine: string | null;
};

const F = ko.print.cmp.fair;
const C = ko.print.cmp.cond;
const L = ko.print.conditions.labels;

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);

/** null·undefined·키 없음은 같고, 객체 키 순서는 무시하며, 배열 순서는 유지한다. */
export function deepEqualLoose(a: unknown, b: unknown): boolean {
  if ((a === null || a === undefined) && (b === null || b === undefined)) return true;
  if (a === null || a === undefined || b === null || b === undefined) return false;
  if (Array.isArray(a) || Array.isArray(b)) {
    if (!Array.isArray(a) || !Array.isArray(b) || a.length !== b.length) return false;
    return a.every((x, i) => deepEqualLoose(x, b[i]));
  }
  if (isObj(a) && isObj(b)) {
    const keys = new Set([...Object.keys(a), ...Object.keys(b)]);
    for (const k of keys) if (!deepEqualLoose(a[k], b[k])) return false;
    return true;
  }
  return Object.is(a, b);
}

function omitNameNotes(o: Obj): Obj {
  const out: Obj = {};
  for (const [k, v] of Object.entries(o)) if (k !== "name" && k !== "notes") out[k] = v;
  return out;
}

function stripSteps(v: unknown): unknown {
  return Array.isArray(v) ? v.map(stripStep) : v;
}

function stripStep(s: unknown): unknown {
  if (!isObj(s)) return s;
  const out = omitNameNotes(s);
  for (const k of ["do", "then", "else"]) if (k in out) out[k] = stripSteps(out[k]);
  if (Array.isArray(out.elif)) {
    out.elif = out.elif.map((e) =>
      isObj(e) && "then" in e ? { ...e, then: stripSteps(e.then) } : e,
    );
  }
  if (Array.isArray(out.branches)) {
    out.branches = out.branches.map((b) =>
      isObj(b) && "steps" in b ? { ...b, steps: stripSteps(b.steps) } : b,
    );
  }
  if (Array.isArray(out.flows)) {
    out.flows = out.flows.map((f) =>
      isObj(f) && "steps" in f ? { ...f, steps: stripSteps(f.steps) } : f,
    );
  }
  return out;
}

/** 최상위와 단계 객체의 name·notes만 지운다. 그 밖의 name(본문 필드·값 꺼내기·분기 이름·흐름 이름)은 동작을 바꾸므로 남긴다. */
export function stripScenarioNames(yamlObj: unknown): unknown {
  if (!isObj(yamlObj)) return yamlObj;
  const out = omitNameNotes(yamlObj);
  if ("steps" in out) out.steps = stripSteps(out.steps);
  if (isObj(out.setup) && "steps" in out.setup) {
    out.setup = { ...out.setup, steps: stripSteps(out.setup.steps) };
  }
  return out;
}

type ItemKey =
  | "model"
  | "size"
  | "duration"
  | "ramp"
  | "basis"
  | "think"
  | "timeout"
  | "connect"
  | "maxInFlight"
  | "workers"
  | "data"
  | "setupShare"
  | "stair"
  | "connection";

const ITEM_ORDER: ItemKey[] = [
  "model",
  "size",
  "duration",
  "ramp",
  "basis",
  "think",
  "timeout",
  "connect",
  "maxInFlight",
  "workers",
  "data",
  "setupShare",
  "stair",
  "connection",
];

const NAMED_PROFILE_KEYS = [
  "latency_basis",
  "vus",
  "target_rps",
  "stages",
  "vu_stages",
  "duration_seconds",
  "ramp_up_seconds",
  "think_time",
  "http_timeout_seconds",
  "connect_timeout_seconds",
  "max_in_flight",
  "worker_count",
  "stair",
  "steady",
  "criteria",
  "think_seed",
  "data_binding",
  "data_bindings",
  "setup_share",
  "request_mix",
  "connection_mode",
];

function sizeValue(p: Profile): unknown {
  const { loadModel, rateMode } = deriveLoadMode(p);
  if (rateMode === "mix") return p.request_mix;
  if (rateMode === "stair") return p.stair?.targets;
  if (loadModel === "closed") return rateMode === "curve" ? p.vu_stages : p.vus;
  return rateMode === "curve" ? p.stages : fixedTarget(p);
}

export function basisCondText(m: RunModel): string | null {
  const b = m.report.basis;
  if (!b) return null;
  return b.selected === "steady"
    ? C.basisSteady(b.config.ramp_seconds, b.config.discard_seconds)
    : C.basisWhole;
}

/** 시나리오의 준비 정보: 준비 스텝이 있는가, 준비가 쓰는 변수. 읽기 실패 = 없음. */
type SetupCtx = {
  hasSetup: boolean;
  used: ReadonlySet<string>;
  /** 「준비 스텝 실행」 행을 보인다 — 두 run 중 한쪽이라도 `setup_share` 키가 있을 때만(옛 run끼리는 행이 없다). */
  showShare: boolean;
};

/** 두 run을 함께 보고 정한 연결 방식의 이 run 몫. null = 견주지 않는다. */
type ItemCtx = SetupCtx & { connection: ConnectionName | null };

function setupCtxOf(m: RunModel): SetupCtx {
  const r = parseScenarioDoc(m.report.scenario_yaml);
  if ("error" in r) return { hasSetup: false, used: new Set(), showShare: false };
  return {
    hasSetup: setupSteps(r.model).length > 0,
    used: new Set(setupUsedVars(r.model)),
    showShare: false,
  };
}

const unitOf = (p: Profile): "slot" | "vu" =>
  deriveLoadMode(p).loadModel === "open" ? "slot" : "vu";

/** 준비 바인딩(열 매핑 변수가 준비에서 쓰이는 바인딩)의 정책은 실행 방식이 정한다. 키 없으면 그대로. */
function dataBindingsOf(p: Profile, ctx: SetupCtx): Array<{ b: DataBinding; setup: boolean }> {
  return seedBindingsFrom(p).map((b) => ({
    b,
    setup:
      ctx.hasSetup &&
      p.setup_share !== undefined &&
      b.mappings.some((m) => m.kind === "column" && ctx.used.has(m.var)),
  }));
}

function itemValues(
  p: Profile,
  workers: number,
  basis: string | null,
  ctx: ItemCtx,
): Record<ItemKey, unknown> {
  const { loadModel, rateMode } = deriveLoadMode(p);
  // 글이 단위(슬롯·VU)로 갈리는 값은 단위도 값에 넣어야 「글이 다르면 다름」이 선다.
  const unit = unitOf(p);
  const sharedPolicy = p.setup_share === "per_row" ? `fixed_row:${unit}` : "first_row";
  return {
    model: `${loadModel}/${rateMode}`,
    size: sizeValue(p),
    duration: profileDurationSeconds(p),
    ramp: rampSeconds(p),
    basis: basis ?? C.basisWhole,
    think: p.think_time,
    timeout: p.http_timeout_seconds,
    connect: p.connect_timeout_seconds,
    maxInFlight: p.max_in_flight,
    workers,
    data: dataBindingsOf(p, ctx).map((x) => (x.setup ? { ...x.b, policy: sharedPolicy } : x.b)),
    setupShare: ctx.hasSetup && ctx.showShare ? (p.setup_share ?? `per_unit:${unit}`) : null,
    stair: p.stair,
    connection: ctx.connection,
  };
}

function otherValues(p: Profile): Obj {
  const out: Obj = {};
  for (const [k, v] of Object.entries(p)) if (!NAMED_PROFILE_KEYS.includes(k)) out[k] = v;
  return out;
}

function sizeName(a: Profile, b: Profile): string {
  const ma = deriveLoadMode(a).loadModel;
  const mb = deriveLoadMode(b).loadModel;
  if (ma === "closed" && mb === "closed") return F.sizeClosed;
  if (ma === "open" && mb === "open") return F.sizeOpen;
  return F.sizeMixed;
}

function itemLabel(key: ItemKey, size: string): string {
  switch (key) {
    case "model":
      return L.model;
    case "size":
      return size;
    case "duration":
      return L.duration;
    case "ramp":
      return L.ramp;
    case "basis":
      return F.basis;
    case "think":
      return L.think;
    case "timeout":
      return L.timeout;
    case "connect":
      return F.connect;
    case "maxInFlight":
      return F.maxInFlight;
    case "workers":
      return L.workers;
    case "data":
      return F.data;
    case "setupShare":
      return F.setupShare;
    case "stair":
      return F.stair;
    case "connection":
      return ko.connectionMode.title;
  }
}

type ConditionsBox = ReturnType<typeof conditionsBox>;

function boxOf(m: RunModel): ConditionsBox {
  return conditionsBox({
    profileRaw: m.report.run.profile,
    workerBreakdownLen: m.report.worker_breakdown?.length ?? 0,
    envCount: Object.keys(m.env).length,
  });
}

function itemText(
  box: ConditionsBox,
  p: Profile,
  key: ItemKey,
  basis: string | null,
  ctx: ItemCtx,
): string | null {
  const boxRow = (label: string): string | null =>
    box.ok ? (box.rows.find((r) => r.label === label)?.value ?? null) : null;
  switch (key) {
    case "model":
      return boxRow(L.model);
    case "size":
      return boxRow(L.size);
    case "duration":
      return boxRow(L.duration);
    case "ramp":
      return boxRow(L.ramp);
    case "basis":
      return basis;
    case "think":
      return boxRow(L.think);
    case "timeout":
      return boxRow(L.timeout);
    case "workers":
      return boxRow(L.workers);
    case "connect":
      return p.connect_timeout_seconds != null ? formatDurationKo(p.connect_timeout_seconds) : null;
    case "maxInFlight":
      return p.max_in_flight != null ? C.inFlight(p.max_in_flight) : null;
    case "data": {
      const b = dataBindingsOf(p, ctx);
      const name = (x: (typeof b)[number]): string =>
        !x.setup
          ? C.policyNames[x.b.policy]
          : p.setup_share === "per_row"
            ? C.setupBindingPerRow(unitOf(p))
            : C.setupBindingOnce;
      return b.length > 0 ? C.dataLine(b.length, b.map(name).join(C.policyJoin)) : null;
    }
    case "setupShare":
      return ctx.hasSetup && ctx.showShare ? setupShareName(p) : null;
    case "stair":
      return p.stair
        ? C.stairLine(p.stair.targets.length, formatDurationKo(p.stair.hold_seconds))
        : null;
    case "connection":
      return ctx.connection && ko.connectionMode.name[ctx.connection];
  }
}

function joinNames(names: string[]): { head: string; rest: number } {
  return { head: names.slice(0, 2).join(F.itemJoin), rest: Math.max(0, names.length - 2) };
}

type StepDiff = { kind: "steps" | "request" | "assert" | "extract"; text: string };

/** 검사 줄 묶음이 같은가 — 줄 순서는 무관하고, 줄 안의 코드 순서도 무관하다. */
function sameChecks(a: StatusCheck[], b: StatusCheck[]): boolean {
  const key = (l: StatusCheck): string =>
    l === "any" ? "any" : [...l].sort((p, q) => p - q).join(",");
  const x = a.map(key).sort();
  const y = b.map(key).sort();
  return x.length === y.length && x.every((v, i) => v === y[i]);
}

type CheckMode = "legacyNone" | "default" | "codes" | "any";
type Rules = { before: 1 | 2; after: 1 | 2 };

function checkModeOf(checks: StatusCheck[], rule: 1 | 2): CheckMode {
  if (checks.length === 0) return rule === 1 ? "legacyNone" : "default";
  return checks.some((l) => l !== "any") ? "codes" : "any";
}

/** 코드 줄마다 `·`, 줄 사이 ` / `. `any` 줄은 건너뛴다. */
function codesText(checks: StatusCheck[]): string {
  return checks
    .filter((l): l is number[] => l !== "any")
    .map((l) => l.join("·"))
    .join(" / ");
}

function assertDiff(no: string, prev: StepFacts, s: StepFacts, rules: Rules): StepDiff | null {
  const pc = prev.statusChecks;
  const sc = s.statusChecks;
  if (rules.before === 1 && rules.after === 1) {
    if (pc.length === 0 && sc.length > 0) return { kind: "assert", text: F.assertAdded(no) };
    if (pc.length > 0 && sc.length === 0) return { kind: "assert", text: F.assertRemoved(no) };
    if (!sameChecks(pc, sc)) return { kind: "assert", text: F.assertChanged(no) };
    return null;
  }
  const ma = checkModeOf(pc, rules.before);
  const mb = checkModeOf(sc, rules.after);
  const noneLike = (m: CheckMode) => m === "legacyNone" || m === "default";
  if (noneLike(ma) && noneLike(mb)) return null;
  if (ma !== mb) {
    return {
      kind: "assert",
      text: F.assertModeChanged(no, F.checkModeNames[ma], F.checkModeNames[mb]),
    };
  }
  if (ma === "codes") {
    const codeLines = (c: StatusCheck[]) => c.filter((l) => l !== "any");
    if (!sameChecks(codeLines(pc), codeLines(sc))) {
      return {
        kind: "assert",
        text: F.assertCodesChanged(no, codesText(pc), codesText(sc)),
      };
    }
  }
  return null;
}

/**
 * 본문 검사가 같은지 견주는 글자: 줄 글자 + (줄이 있으면) 응답 글자 인코딩. 인코딩은 본문 검사 줄의
 * 판정을 바꾸지만, 줄이 없으면 미리 실행 화면 글자만 바꾸고 run 결과는 그대로다(A3).
 */
function bodyIdentity(s: StepFacts): string {
  if (s.bodyKeys.length === 0) return "";
  return [...s.bodyKeys, `response_charset:${s.responseCharset}`].join("\n");
}

function stepDiffs(before: StepFacts[], after: StepFacts[], rules: Rules): StepDiff[] {
  const out: StepDiff[] = [];
  const bIdx = new Map(before.map((s, i) => [s.id, i]));
  const aIdx = new Map(after.map((s, i) => [s.id, i]));
  const commonB = before.filter((s) => aIdx.has(s.id)).map((s) => s.id);
  const commonA = after.filter((s) => bIdx.has(s.id)).map((s) => s.id);
  if (commonB.some((id, i) => id !== commonA[i])) {
    out.push({ kind: "steps", text: F.stepReordered });
  }
  for (const s of before) {
    if (!aIdx.has(s.id)) {
      out.push({ kind: "steps", text: F.stepRemoved(stepNo(bIdx.get(s.id) ?? 0)) });
    }
  }
  after.forEach((s, i) => {
    const no = stepNo(i);
    const prev = bIdx.has(s.id) ? before[bIdx.get(s.id) ?? 0] : undefined;
    if (!prev) {
      out.push({ kind: "steps", text: F.stepAdded(no) });
      return;
    }
    if (prev.method !== s.method || prev.url !== s.url) {
      out.push({ kind: "request", text: F.stepRequest(no) });
    }
    const ad = assertDiff(no, prev, s, rules);
    if (ad) out.push(ad);
    if (bodyIdentity(prev) !== bodyIdentity(s)) {
      out.push({ kind: "assert", text: F.bodyChanged(no) });
    }
    if (!prev.fallibleExtract && s.fallibleExtract) {
      out.push({ kind: "extract", text: F.extractAdded(no) });
    } else if (prev.fallibleExtract && !s.fallibleExtract) {
      out.push({ kind: "extract", text: F.extractRemoved(no) });
    }
  });
  return out;
}

/** 준비 스텝의 본문 검사 차이 — 두 run에 같은 id로 있는 스텝만 본다(추가·삭제·순서는 「그 밖의 설정」 몫). */
function setupBodyDiffs(before: StepFacts[], after: StepFacts[]): StepDiff[] {
  const bIdx = new Map(before.map((s) => [s.id, s]));
  const out: StepDiff[] = [];
  after.forEach((s, i) => {
    const prev = bIdx.get(s.id);
    if (prev && bodyIdentity(prev) !== bodyIdentity(s)) {
      out.push({ kind: "assert", text: F.setupBodyChanged(stepNo(i)) });
    }
  });
  return out;
}

type ScenarioResult = { readable: false } | { readable: true; diffs: StepDiff[]; other: boolean };

/** 규칙 2 쪽 비교용: 판정이 같은 `assert` 표기를 하나로 맞춘다(빈 값 삭제·줄 안 코드 정렬·코드 줄이 있으면 any 줄 삭제·줄 정렬). */
function normalizeAssert(a: unknown): unknown[] {
  if (!Array.isArray(a)) return [];
  const codeLines: string[] = [];
  const anyLines: string[] = [];
  const raw: string[] = [];
  for (const item of a) {
    let c: StatusCheck | null = null;
    if (isObj(item)) {
      if ("status" in item) c = checkOf(item.status);
      else if (item.kind === "status") c = checkOf(item.codes);
      else if (item.kind === "status_any") c = "any";
    }
    if (c === "any") anyLines.push("any");
    else if (c !== null) codeLines.push(JSON.stringify([...c].sort((p, q) => p - q)));
    // 본문 줄은 상태 줄이 아니다 — `raw`에 넣지 않는다(본문 비교는 `stepDiffs`가 따로 한다).
    else if (isObj(item) && ("body" in item || item.kind === "body")) continue;
    else raw.push(JSON.stringify(item));
  }
  return [...(codeLines.length > 0 ? [] : anyLines), ...codeLines, ...raw].sort();
}

function normalizeStepAsserts(v: unknown): unknown {
  if (!Array.isArray(v)) return v;
  return v.map((s) => {
    if (!isObj(s)) return s;
    const out: Obj = { ...s };
    if ("assert" in out) {
      const n = normalizeAssert(out.assert);
      if (n.length > 0) out.assert = n;
      else delete out.assert;
    }
    for (const k of ["do", "then", "else"]) if (k in out) out[k] = normalizeStepAsserts(out[k]);
    if (Array.isArray(out.elif)) {
      out.elif = out.elif.map((e) =>
        isObj(e) && "then" in e ? { ...e, then: normalizeStepAsserts(e.then) } : e,
      );
    }
    if (Array.isArray(out.branches)) {
      out.branches = out.branches.map((b) =>
        isObj(b) && "steps" in b ? { ...b, steps: normalizeStepAsserts(b.steps) } : b,
      );
    }
    if (Array.isArray(out.flows)) {
      out.flows = out.flows.map((f) =>
        isObj(f) && "steps" in f ? { ...f, steps: normalizeStepAsserts(f.steps) } : f,
      );
    }
    return out;
  });
}

function normalizeScenarioAsserts(yamlObj: unknown): unknown {
  if (!isObj(yamlObj)) return yamlObj;
  const out: Obj = { ...yamlObj };
  if ("steps" in out) out.steps = normalizeStepAsserts(out.steps);
  if (isObj(out.setup) && "steps" in out.setup) {
    out.setup = { ...out.setup, steps: normalizeStepAsserts(out.setup.steps) };
  }
  return out;
}

function compareScenario(before: RunModel, after: RunModel, rules: Rules): ScenarioResult {
  if (before.yamlObj === null || after.yamlObj === null) return { readable: false };
  const diffs =
    before.facts.ok && after.facts.ok
      ? [
          ...stepDiffs(before.facts.steps, after.facts.steps, rules),
          ...setupBodyDiffs(before.facts.setupSteps, after.facts.setupSteps),
        ]
      : [];
  const bothRule1 = rules.before === 1 && rules.after === 1;
  const prep = (m: RunModel) =>
    bothRule1
      ? stripScenarioNames(m.yamlObj)
      : normalizeScenarioAsserts(stripScenarioNames(m.yamlObj));
  const other = diffs.length === 0 && !deepEqualLoose(prep(before), prep(after));
  return { readable: true, diffs, other };
}

function criteriaMap(m: RunModel): Map<string, number> {
  return new Map(
    expandCriteria(m.criteria).map((c) => [`${c.metric}|${c.target ?? ""}|${c.op}`, c.threshold]),
  );
}

function envDiffKeys(a: Record<string, string>, b: Record<string, string>): string[] {
  const keys = [...new Set([...Object.keys(a), ...Object.keys(b)])].sort();
  return keys.filter((k) => Object.hasOwn(a, k) !== Object.hasOwn(b, k) || a[k] !== b[k]);
}

function statusLine(m: RunModel, side: string): string | null {
  if (m.meta.status === "failed") return F.failed(side);
  if (m.meta.status !== "aborted") return null;
  const { started_at: s, ended_at: e } = m.meta;
  return F.aborted(side, s !== null && e !== null ? formatDurationKo((e - s) / 1000) : null);
}

export function buildFairness(before: RunModel, after: RunModel): Fairness {
  const pa = before.profile;
  const pb = after.profile;
  const profileReadable = pa !== null && pb !== null;

  const showShare = pa?.setup_share !== undefined || pb?.setup_share !== undefined;
  const [connA = null, connB = null] = comparedConnections([before.report, after.report]) ?? [];
  const ctxA = { ...setupCtxOf(before), showShare, connection: connA };
  const ctxB = { ...setupCtxOf(after), showShare, connection: connB };
  const boxA = boxOf(before);
  const boxB = boxOf(after);
  const basisA = basisCondText(before);
  const basisB = basisCondText(after);
  const anyBasis = basisA !== null || basisB !== null;
  const basisTextA = anyBasis ? (basisA ?? C.basisWhole) : null;
  const basisTextB = anyBasis ? (basisB ?? C.basisWhole) : null;

  const load = ((): { card: FairCard; differs: Set<ItemKey>; other: boolean; size: string } => {
    if (!profileReadable) {
      return {
        card: { key: "load", title: F.titles.load, same: false, line: F.unreadable },
        differs: new Set(),
        other: false,
        size: F.sizeMixed,
      };
    }
    const size = sizeName(pa, pb);
    const va = itemValues(pa, before.workers, basisA, ctxA);
    const vb = itemValues(pb, after.workers, basisB, ctxB);
    const differs = new Set<ItemKey>();
    for (const k of ITEM_ORDER) if (!deepEqualLoose(va[k], vb[k])) differs.add(k);
    if (va.model !== vb.model) differs.add("size");
    const other = !deepEqualLoose(otherValues(pa), otherValues(pb));
    const names = ITEM_ORDER.filter((k) => differs.has(k)).map((k) => itemLabel(k, size));
    if (other) names.push(F.other);
    const same = names.length === 0;
    const { head, rest } = joinNames(names);
    const line = same
      ? [
          itemText(boxB, pb, "model", basisTextB, ctxB),
          itemText(boxB, pb, "size", basisTextB, ctxB),
        ]
          .filter((s): s is string => s !== null)
          .join(F.itemJoin)
      : F.loadDiff(head, rest);
    return { card: { key: "load", title: F.titles.load, same, line }, differs, other, size };
  })();

  const envKeys = envDiffKeys(before.env, after.env);
  const envSame = envKeys.length === 0;
  const envCard: FairCard = {
    key: "env",
    title: F.titles.env,
    same: envSame,
    line: envSame
      ? F.envSame(Object.keys(after.env).length)
      : F.envDiff(
          envKeys.length,
          envKeys.slice(0, 2).join(F.keyJoin),
          Math.max(0, envKeys.length - 2),
        ),
  };

  const rules: Rules = {
    before: reportStatusRule(before.report),
    after: reportStatusRule(after.report),
  };
  const sc = compareScenario(before, after, rules);
  const scenarioOf = (same: boolean, line: string): FairCard => ({
    key: "scenario",
    title: F.titles.scenario,
    same,
    line,
  });
  let scenarioCard: FairCard;
  if (!sc.readable) {
    scenarioCard = scenarioOf(false, F.scenarioUnreadable);
  } else if (sc.diffs.length > 0) {
    scenarioCard = scenarioOf(
      false,
      F.scenarioDiff(sc.diffs.length, sc.diffs[0]?.text ?? "", sc.diffs.length - 1),
    );
  } else if (sc.other) {
    scenarioCard = scenarioOf(false, F.scenarioOther);
  } else {
    scenarioCard = scenarioOf(true, F.scenarioSame(after.facts.ok ? after.facts.steps.length : 0));
  }

  const ca = criteriaMap(before);
  const cb = criteriaMap(after);
  let criteriaCard: FairCard;
  if (!profileReadable) {
    criteriaCard = { key: "criteria", title: F.titles.criteria, same: false, line: F.unreadable };
  } else if ((ca.size === 0) !== (cb.size === 0)) {
    criteriaCard = {
      key: "criteria",
      title: F.titles.criteria,
      same: false,
      line: F.criteriaOneSided,
    };
  } else {
    let n = 0;
    for (const k of new Set([...ca.keys(), ...cb.keys()])) if (ca.get(k) !== cb.get(k)) n += 1;
    criteriaCard = {
      key: "criteria",
      title: F.titles.criteria,
      same: n === 0,
      line: n === 0 ? F.criteriaSame(ca.size) : F.criteriaDiff(n),
    };
  }

  const cards = [load.card, envCard, scenarioCard, criteriaCard];
  const statusLines = [
    statusLine(before, ko.print.cmp.star.before),
    statusLine(after, ko.print.cmp.star.after),
  ].filter((s): s is string => s !== null);
  const diffNames = cards.filter((c) => !c.same).map((c) => c.title);
  if (statusLines.length > 0) diffNames.push(F.statusName);
  const ruleDiffers = rules.before !== rules.after;
  const latencyRules = {
    before: reportLatencyRule(before.report),
    after: reportLatencyRule(after.report),
  };
  const latencyDiffers = latencyRules.before !== latencyRules.after;
  // 둘 다 다르면 이름 하나로 — 머리말은 앞 두 이름만 쓴다(옛↔새 run은 늘 둘 다 다르다).
  const ruleName =
    ruleDiffers && latencyDiffers
      ? F.rulesName
      : ruleDiffers
        ? F.statusRuleName
        : latencyDiffers
          ? F.latencyRuleName
          : null;
  if (ruleName) diffNames.unshift(ruleName);
  const basisNames = {
    before: ko.latencyBasis.name[reportLatencyBasis(before.report)],
    after: ko.latencyBasis.name[reportLatencyBasis(after.report)],
  };
  const basisDiffers = basisNames.before !== basisNames.after;
  if (basisDiffers) diffNames.unshift(ko.latencyBasis.title);

  const condRows: CondRow[] = [];
  const addRow = (
    label: string,
    b: string | null,
    a: string | null,
    differs: boolean,
    optional: boolean,
  ) => {
    if (optional && b === null && a === null) return;
    const before = b ?? C.none;
    const after = a ?? C.none;
    const needsTag = differs && before === after && before !== C.differs;
    condRows.push({ label, before, after: needsTag ? after + C.differsTag : after, differs });
  };
  if (pa && pb) {
    const optional = new Set<ItemKey>([
      "ramp",
      "basis",
      "think",
      "connect",
      "maxInFlight",
      "workers",
      "data",
      "setupShare",
      "stair",
      "connection",
    ]);
    for (const k of ITEM_ORDER) {
      addRow(
        itemLabel(k, load.size),
        itemText(boxA, pa, k, basisTextA, ctxA),
        itemText(boxB, pb, k, basisTextB, ctxB),
        load.differs.has(k),
        optional.has(k),
      );
    }
    if (load.other) addRow(F.other, C.differs, C.differs, true, false);
  } else {
    addRow(
      ko.print.conditions.title,
      pa ? C.none : C.unreadable,
      pb ? C.none : C.unreadable,
      !(pa === null && pb === null),
      false,
    );
  }
  const envAfterCount = Object.keys(after.env).length;
  addRow(
    C.envCount,
    C.count(Object.keys(before.env).length),
    envSame ? C.count(envAfterCount) : C.envCountDiff(envAfterCount, envKeys.length),
    !envSame,
    false,
  );
  if (profileReadable) {
    addRow(C.criteriaCount, C.count(ca.size), C.count(cb.size), !criteriaCard.same, false);
  }
  if (sc.readable) {
    const kinds: Array<[StepDiff["kind"], string]> = [
      ["steps", C.scenarioKinds.steps],
      ["request", C.scenarioKinds.request],
      ["assert", C.scenarioKinds.assert],
      ["extract", C.scenarioKinds.extract],
    ];
    for (const [kind, label] of kinds) {
      const n = sc.diffs.filter((d) => d.kind === kind).length;
      if (n > 0) addRow(label, C.differs, C.differs, true, false);
    }
    if (sc.other) addRow(C.scenarioKinds.other, C.differs, C.differs, true, false);
  }
  if (ruleDiffers) {
    addRow(
      C.statusRule,
      C.statusRuleText[rules.before],
      C.statusRuleText[rules.after],
      true,
      false,
    );
  }
  if (latencyDiffers) {
    addRow(
      C.latencyRule,
      C.latencyRuleText[latencyRules.before],
      C.latencyRuleText[latencyRules.after],
      true,
      false,
    );
  }
  addRow(ko.latencyBasis.title, basisNames.before, basisNames.after, basisDiffers, false);

  const same = cards.filter((c) => c.same).map((c) => c.title);
  const diff = cards.filter((c) => !c.same).map((c) => c.title);
  return {
    cards,
    statusLines,
    anyDiff: diffNames.length > 0,
    diffNames,
    criteriaSame: criteriaCard.same,
    oneLine: F.oneLine(same, diff),
    condRows,
    sampleLine: sampleNotice([before.report, after.report]),
    ruleLine: ruleNotice([before.report, after.report]),
    latencyBasisLine: basisDiffers ? F.latencyBasisLine(basisNames.before, basisNames.after) : null,
    connectionLine:
      connA && connB && connA !== connB
        ? F.connectionLine(ko.connectionMode.name[connA], ko.connectionMode.name[connB])
        : null,
  };
}
