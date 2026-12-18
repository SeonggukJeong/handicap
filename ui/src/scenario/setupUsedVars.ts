import { FLOW_TOKEN, PURE_FLOW } from "./cast";
import { splitFlowToken } from "./flowToken";
import { setupSteps, type HttpStep, type Scenario } from "./model";

/**
 * 준비 스텝이 `{{이름}}`으로 부르는 변수 이름 — 엔진 `setup_bundle::setup_used_names`
 * (`request_flow_refs`)의 거울. 공유 표 `testdata/setup_used_vars.json`으로 묶인다.
 * 그 스텝보다 앞선 준비 스텝이 추출하는 이름은 뺀다. `scanFlowVars`는 캐스트를 어디서나
 * 떼어 엔진과 답이 갈리므로 쓰지 않는다(spec D4). 처음 나온 순서, 중복 없음.
 */
export function setupUsedVars(scenario: Scenario): string[] {
  const out: string[] = [];
  const seen = new Set<string>();
  const extractedBefore = new Set<string>();
  for (const step of setupSteps(scenario)) {
    for (const name of requestFlowNames(step)) {
      if (extractedBefore.has(name) || seen.has(name)) continue;
      seen.add(name);
      out.push(name);
    }
    for (const e of step.extract) extractedBefore.add(e.var);
  }
  return out;
}

/** 준비 요청 글자 전부(url·헤더 값·form 값·raw·JSON 잎) — 변수 이름 판정과 `${vu_id}` 검사가 같이 쓴다. */
export function setupRequestTexts(step: HttpStep): string[] {
  const r = step.request;
  const texts = [r.url, ...Object.values(r.headers)];
  const b = r.body;
  if (b?.kind === "form") texts.push(...Object.values(b.value));
  else if (b?.kind === "raw") texts.push(b.value);
  else if (b?.kind === "json") jsonLeaves(b.value, texts);
  return texts;
}

function jsonLeaves(v: unknown, out: string[]): void {
  if (typeof v === "string") out.push(v);
  else if (Array.isArray(v)) for (const x of v) jsonLeaves(x, out);
  else if (v !== null && typeof v === "object")
    for (const x of Object.values(v as Record<string, unknown>)) jsonLeaves(x, out);
}

function tokenNames(text: string): string[] {
  return Array.from(text.matchAll(FLOW_TOKEN), (m) => m[1].trim());
}

function requestFlowNames(step: HttpStep): string[] {
  const r = step.request;
  const names: string[] = [];
  const b = r.body;
  const plain = [r.url, ...Object.values(r.headers)];
  if (b?.kind === "form") plain.push(...Object.values(b.value));
  else if (b?.kind === "raw") plain.push(b.value);
  for (const t of plain) names.push(...tokenNames(t));
  if (b?.kind === "json") {
    const leaves: string[] = [];
    jsonLeaves(b.value, leaves);
    for (const leaf of leaves) {
      const pure = PURE_FLOW.exec(leaf.trim());
      const split = pure ? splitFlowToken(pure[1]) : null;
      if (split && split.cast !== null) names.push(split.base);
      else names.push(...tokenNames(leaf));
    }
  }
  return names;
}
