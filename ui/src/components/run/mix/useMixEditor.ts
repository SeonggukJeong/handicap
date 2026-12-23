// 실행 창과 예약 폼이 똑같이 하는 요청별 목표 배선 — 초안, 미리보기, 막는 이유, 흐름 수.
import { useMemo } from "react";
import { useRequestMixPreview, type MixPreviewState } from "../../../api/hooks";
import type { RequestMix } from "../../../api/schemas";
import { ko } from "../../../i18n/ko";
import { findMix, type Scenario } from "../../../scenario/model";
import { draftShapeKey, inTimeOrder, mixErrorText } from "./mixDraft";
import { mixTableKey } from "./mixTable";
import { useMixForm, type MixForm } from "./useMixForm";

export type MixEditor = {
  form: MixForm;
  preview: MixPreviewState;
  /** 보낼 목표가 없는 이유. 있으면 null. */
  blockedReason: string | null;
  /** 시나리오의 흐름 수. 흐름 나누기가 없거나 시나리오를 모르면 0. */
  flowCount: number;
};

export function useMixEditor({
  scenarioId,
  scenario,
  saved,
  loading,
  isMix,
}: {
  scenarioId: string | undefined; // undefined = 아직 고르지 않음
  scenario: Scenario | null;
  saved: RequestMix | null;
  loading?: boolean;
  /** 지금 「요청별」을 고른 상태인가. 미리보기는 그동안에만 부른다. */
  isMix: boolean;
}): MixEditor {
  // 다른 방식을 고른 동안에도 적던 목표가 남는다.
  const base = useMixForm(scenario, saved, loading);
  const form: MixForm = scenarioId === undefined ? { ...base, state: "unpicked" } : base;
  const { draft, table, config } = form;
  // 시각을 고치는 동안에는 열 차례와 보낼 차례가 다르다 — 답이 다른 열에 붙지 않게 정렬될 때까지 묻지 않는다.
  const preview = useRequestMixPreview(
    scenarioId,
    isMix && draft !== null && inTimeOrder(draft) ? config : null,
    draft === null ? "" : draftShapeKey(draft),
    table === null ? "" : mixTableKey(table),
  );
  const flowCount = useMemo(
    () => (scenario === null ? 0 : (findMix(scenario.steps)?.flows.length ?? 0)),
    [scenario],
  );
  return { form, preview, blockedReason: reasonOf(form), flowCount };
}

function reasonOf({ state, draft, table, errors, config, touched }: MixForm): string | null {
  if (config !== null) return null;
  if (state === "unpicked") return ko.mixRun.pickScenario;
  if (state === "loading") return ko.mixRun.loadingScenario;
  if (draft === null || table === null) {
    return touched ? ko.mixRun.noScenarioEdited : ko.mixRun.noScenario;
  }
  const [first, ...rest] = errors;
  const text = mixErrorText(first, draft, table);
  return rest.length > 0 ? `${text} ${ko.mixRun.more(rest.length)}` : text;
}
