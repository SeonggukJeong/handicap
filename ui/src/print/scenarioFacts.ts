import { parse } from "yaml";

export type StatusCheck = number[] | "any";

export type StepFacts = {
  id: string;
  name: string;
  method: string;
  url: string;
  /** 줄마다 하나: 코드 목록(`status: 200`·`status: [200, 409]`) 또는 "any"(`status: any`). */
  statusChecks: StatusCheck[];
  fallibleExtract: boolean;
  /** 본문 검사 줄 수(`assert`의 `body:` 항목). 상태 줄(`statusChecks`)에는 들지 않는다. */
  bodyChecks: number;
  /** 본문 검사 줄마다 판정이 같으면 같은 글자(키 순서·꺼진 옵션·숫자/글자 표기 무관), 정렬됨 — 비교 안내용. */
  bodyKeys: string[];
  /** 스텝의 `response_charset` 적힌 그대로, 없으면 "auto" — 본문 검사 줄의 판정을 바꾼다(A3, 비교 안내용). */
  responseCharset: string;
};

export type ScenarioFacts =
  | { ok: true; name: string | null; steps: StepFacts[]; setupSteps: StepFacts[] }
  | { ok: false };

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);

const str = (v: unknown): string => (v === undefined || v === null ? "" : String(v));

function statusCodeOf(v: unknown): number | null {
  const okType = typeof v === "number" || (typeof v === "string" && v.trim() !== "");
  if (!okType) return null;
  const n = Number(v);
  return Number.isInteger(n) ? n : null;
}

/** 한 검사 줄의 값(와이어 `status:`·모델 `codes`)을 읽는다. 읽을 수 없으면 null. */
export function checkOf(v: unknown): StatusCheck | null {
  if (v === "any") return "any";
  if (Array.isArray(v)) {
    const codes = v.map(statusCodeOf).filter((n): n is number => n !== null);
    return codes.length > 0 ? codes : null;
  }
  const n = statusCodeOf(v);
  return n === null ? null : [n];
}

/** 본문 검사 줄 하나의 비교용 글자. 줄 안 목록 순서는 판정에 영향이 있으므로(첫 값 등) 그대로 둔다. */
export function bodyKeyOf(b: unknown): string {
  if (!isObj(b)) return JSON.stringify(b ?? null);
  const scalar = (v: unknown): unknown => (typeof v === "number" ? String(v) : v);
  const out: Obj = {};
  for (const k of Object.keys(b).sort()) {
    const v = b[k];
    if ((k === "ignore_case" || k === "trim") && v === false) continue;
    out[k] = Array.isArray(v) ? v.map(scalar) : scalar(v);
  }
  return JSON.stringify(out);
}

function factsOf(s: Obj, request: Obj): StepFacts {
  const statusChecks: StatusCheck[] = [];
  const bodyKeys: string[] = [];
  if (Array.isArray(s.assert)) {
    for (const a of s.assert) {
      if (!isObj(a)) continue;
      if ("body" in a || a.kind === "body") {
        bodyKeys.push(bodyKeyOf("body" in a ? a.body : a));
        continue;
      }
      let c: StatusCheck | null;
      if ("status" in a) c = checkOf(a.status);
      else if (a.kind === "status") c = checkOf(a.codes);
      else if (a.kind === "status_any") c = "any";
      else continue;
      if (c !== null) statusChecks.push(c);
    }
  }
  const fallibleExtract =
    Array.isArray(s.extract) &&
    s.extract.some(
      (e) => isObj(e) && (e.from === "body" || e.from === "header" || e.from === "cookie"),
    );
  return {
    id: str(s.id),
    name: str(s.name),
    method: typeof request.method === "string" ? request.method : "",
    url: typeof request.url === "string" ? request.url : "",
    statusChecks,
    fallibleExtract,
    bodyChecks: bodyKeys.length,
    bodyKeys: bodyKeys.sort(),
    responseCharset:
      s.response_charset === undefined || s.response_charset === null
        ? "auto"
        : String(s.response_charset),
  };
}

function walk(arr: unknown, out: StepFacts[]): void {
  if (!Array.isArray(arr)) return;
  for (const s of arr) {
    if (!isObj(s)) continue;
    if (s.type === "loop") {
      walk(s.do, out);
    } else if (s.type === "if") {
      walk(s.then, out);
      if (Array.isArray(s.elif)) {
        for (const e of s.elif) if (isObj(e)) walk(e.then, out);
      }
      walk(s.else, out);
    } else if (s.type === "parallel") {
      if (Array.isArray(s.branches)) {
        for (const b of s.branches) if (isObj(b)) walk(b.steps, out);
      }
    } else if (s.type === "mix") {
      if (Array.isArray(s.flows)) {
        for (const f of s.flows) if (isObj(f)) walk(f.steps, out);
      }
    } else if (isObj(s.request)) {
      out.push(factsOf(s, s.request));
    }
  }
}

/** Zod를 거치지 않고 YAML을 직접 읽는다 — 모델 검증에 실패하는 시나리오도 보고서는 낼 수 있어야 한다. */
export function readScenarioFacts(yamlText: string): ScenarioFacts {
  let root: unknown;
  try {
    root = parse(yamlText);
  } catch {
    return { ok: false };
  }
  if (!isObj(root)) return { ok: true, name: null, steps: [], setupSteps: [] };
  const steps: StepFacts[] = [];
  const setupSteps: StepFacts[] = [];
  if (isObj(root.setup)) walk(root.setup.steps, setupSteps);
  walk(root.steps, steps);
  return {
    ok: true,
    name: typeof root.name === "string" ? root.name : null,
    steps,
    setupSteps,
  };
}
