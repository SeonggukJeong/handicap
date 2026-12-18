import { flowTokenRegex, PURE_FLOW } from "./cast";
import { splitFlowToken } from "./flowToken";
import { setupSteps, type HttpStep, type Scenario } from "./model";
import { bodyCheckTemplateTexts } from "./bodyCheck";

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

/**
 * 준비 요청이 템플릿으로 렌더되는 글자 — `plain`(url·헤더 값·form 값·raw·본문 검사 값)과 JSON 본문의 문자열 잎.
 * 변수 이름 판정과 `${vu_id}` 검사가 둘 다 이 한 곳을 쓴다(새 렌더 필드는 여기에만 더한다).
 */
export function setupRequestTexts(step: HttpStep): { plain: string[]; jsonLeaves: string[] } {
  const r = step.request;
  const plain = [r.url, ...Object.values(r.headers)];
  const leaves: string[] = [];
  const b = r.body;
  if (b?.kind === "form") plain.push(...Object.values(b.value));
  else if (b?.kind === "raw") plain.push(b.value);
  else if (b?.kind === "json") jsonLeaves(b.value, leaves);
  // 본문 검사 값(정규식 제외)도 렌더된다 — 엔진 `request_flow_refs`와 짝(body-check A1).
  plain.push(...bodyCheckTemplateTexts(step.assert));
  return { plain, jsonLeaves: leaves };
}

function jsonLeaves(v: unknown, out: string[]): void {
  if (typeof v === "string") out.push(v);
  else if (Array.isArray(v)) for (const x of v) jsonLeaves(x, out);
  else if (v !== null && typeof v === "object")
    for (const x of Object.values(v as Record<string, unknown>)) jsonLeaves(x, out);
}

function tokenNames(text: string): string[] {
  return Array.from(text.matchAll(flowTokenRegex()), (m) => m[1].trim()).filter((n) => n !== "");
}

function requestFlowNames(step: HttpStep): string[] {
  const { plain, jsonLeaves: leaves } = setupRequestTexts(step);
  const names: string[] = [];
  for (const t of plain) names.push(...tokenNames(t));
  for (const leaf of leaves) {
    const pure = PURE_FLOW.exec(leaf.trim());
    const split = pure ? splitFlowToken(pure[1]) : null;
    if (split && split.cast !== null) {
      if (split.base !== "") names.push(split.base);
    } else names.push(...tokenNames(leaf));
  }
  return names;
}
