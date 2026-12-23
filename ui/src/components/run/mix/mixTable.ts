// 횟수표 — 흐름을 한 번 지날 때 스텝마다 요청이 몇 번 나가는가.
// 엔진 crates/engine/src/request_mix/counts.rs와 같은 규칙. 두 쪽이 같은 픽스처를 읽는다.
import { findMix, type HttpStep, type Scenario, type Step } from "../../../scenario/model";

export type MixStepInfo = {
  id: string;
  name: string;
  method: string;
  url: string;
  counts: number[] | null; // 흐름마다. null이면 uncounted가 있다
  uncounted: "if" | "while" | "never" | null;
};

export type MixTable = {
  flows: { name: string | null; needsFlowRow: boolean }[]; // 흐름 나누기가 없으면 이름 null 하나
  needsStartRow: boolean;
  steps: MixStepInfo[]; // 시나리오 순서, 같은 id는 하나로 합침. 준비 스텝은 넣지 않는다.
};

const U32_MAX = 0xffff_ffff;

type Condition = "if" | "while" | null;

export function mixTable(scenario: Scenario): MixTable {
  const mix = findMix(scenario.steps);
  const flowCount = mix === null ? 1 : mix.flows.length;
  const steps: MixStepInfo[] = [];
  const index = new Map<string, MixStepInfo>();

  const record = (h: HttpStep, times: number, cond: Condition, flow: number | null): string => {
    // 반복 0은 조건보다 먼저다 — 조건이 무엇이든 나가지 않는다.
    const uncounted = times === 0 ? "never" : cond;
    const counts =
      uncounted === null
        ? Array.from({ length: flowCount }, (_, f) => (flow === null || flow === f ? times : 0))
        : null;
    const found = index.get(h.id);
    if (found === undefined) {
      const info: MixStepInfo = {
        id: h.id,
        name: h.name,
        method: h.request.method,
        url: h.request.url,
        counts,
        uncounted,
      };
      index.set(h.id, info);
      steps.push(info);
    } else {
      addCounts(found, counts, uncounted);
    }
    return h.id;
  };

  const visit = (
    list: ReadonlyArray<Step>,
    times: number,
    cond: Condition,
    flow: number | null,
    found: string[],
  ): void => {
    for (const step of list) {
      switch (step.type) {
        case "http":
          found.push(record(step, times, cond, flow));
          break;
        case "loop":
          if (step.while !== undefined) visit(step.do, times, cond ?? "while", flow, found);
          else visit(step.do, Math.min(times * (step.repeat ?? 1), U32_MAX), cond, flow, found);
          break;
        case "if":
          for (const branch of [step.then, ...step.elif.map((e) => e.then), step.else])
            visit(branch, times, cond ?? "if", flow, found);
          break;
        case "parallel":
          for (const b of step.branches) visit(b.steps, times, cond, flow, found);
          break;
        case "mix":
          // 맨 위의 하나는 아래에서 흐름마다 부른다. 다른 자리에는 둘 수 없다.
          break;
      }
    }
  };

  if (mix === null) {
    visit(scenario.steps, 1, null, null, []);
    return {
      flows: [{ name: null, needsFlowRow: false }],
      needsStartRow: !steps.some((s) => s.counts !== null),
      steps,
    };
  }

  const at = scenario.steps.indexOf(mix);
  visit(scenario.steps.slice(0, at), 1, null, null, []);
  const own = mix.flows.map((flow, i) => {
    const found: string[] = [];
    visit(flow.steps, 1, null, i, found);
    return found;
  });
  visit(scenario.steps.slice(at + 1), 1, null, null, []);
  // 뒤에 나온 같은 id가 횟수를 바꿀 수 있어 다 훑은 뒤에 정한다.
  return {
    flows: mix.flows.map((flow, i) => ({
      name: flow.name,
      needsFlowRow: !own[i].some((id) => (index.get(id)?.counts?.[i] ?? 0) > 0),
    })),
    needsStartRow: false,
    steps,
  };
}

/** id가 같은 스텝을 합친다: 셀 수 없음 > 횟수 > 나가지 않음. 셀 수 없음끼리는 먼저 본 이유. */
function addCounts(
  into: MixStepInfo,
  counts: number[] | null,
  uncounted: MixStepInfo["uncounted"],
): void {
  if (into.counts !== null && counts !== null) {
    into.counts = into.counts.map((a, f) => Math.min(a + counts[f], U32_MAX));
    return;
  }
  if (uncounted === "never" || into.uncounted === "if" || into.uncounted === "while") return;
  into.counts = counts;
  into.uncounted = uncounted;
}

/** 시나리오가 바뀌었는지 보는 데 쓴다. */
export function mixTableKey(t: MixTable): string {
  return JSON.stringify(t);
}
