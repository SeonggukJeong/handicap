import { useState } from "react";
import type { Baselines, JenniferConnection } from "../../api/jennifer";
import type { JenniferRunConfig } from "../../api/schemas";
import { selectionToConfig } from "../../jennifer/selection";
import { jenniferConfigOf, type JenniferFieldsValue } from "./JenniferCollectFields";

type Registered = Extract<JenniferConnection, { registered: true }>;

type State = { raw: JenniferFieldsValue; boundId: number | undefined; resetKey: number };

export type JenniferFieldsState = {
  /** 화면에 보이는 값. 묶인 연결이 지금 연결과 다르면 연결 없는 설정으로 보인다. */
  value: JenniferFieldsValue;
  onChange: (v: JenniferFieldsValue) => void;
  /** 제출할 수집 설정. */
  config: JenniferRunConfig | undefined;
  baselineEdits: Baselines;
  clearBaselineEdits: () => void;
  /** 값을 통째로 바꾸고 지금 연결에 묶는다(프리셋 불러오기). */
  reset: (v: JenniferFieldsValue) => void;
  /** 칸 안의 임시 글자를 버려야 할 때 바뀌는 번호. */
  resetKey: number;
};

/** 실제로 고른 것이 있는 값(전체, 또는 도메인 1개 이상). */
function holdsSelection(v: JenniferFieldsValue): boolean {
  if (v.kind !== "selection") return false;
  const s = v.selection;
  return s.mode === "all" || (s.mode === "selected" && s.domainIds.length > 0);
}

/**
 * 값은 고를 때의 연결 번호에 묶인다. 지금 연결이 묶인 번호와 다르고 값이 고른 것을 담고
 * 있으면 묶인 번호로 만든 연결 없는 설정으로 보이고 제출된다. 연결 없는 설정을 빼거나 값이
 * 고른 것을 담지 않을 때(「수집 안 함」, 도메인 0개) 바뀌는 값은 지금 연결에 다시 묶인다.
 */
export function useJenniferFieldsState(
  connection: Registered | null,
  initial: JenniferFieldsValue,
): JenniferFieldsState {
  const liveId = connection?.id;
  const [state, setState] = useState<State>({
    raw: initial,
    boundId: liveId,
    resetKey: 0,
  });
  const { raw, boundId } = state;

  const orphaned =
    raw.kind === "selection" && holdsSelection(raw) && boundId !== undefined && boundId !== liveId;
  const emptyWithoutConnection =
    liveId === undefined && raw.kind === "selection" && !holdsSelection(raw);
  const value: JenniferFieldsValue = orphaned
    ? { kind: "orphan", config: selectionToConfig(raw.selection, boundId) as JenniferRunConfig }
    : emptyWithoutConnection
      ? { kind: "selection", selection: { mode: "none" }, baselineEdits: {} }
      : raw;

  const onChange = (next: JenniferFieldsValue) =>
    setState((s) => {
      const wasOrphan =
        s.raw.kind === "orphan" ||
        (holdsSelection(s.raw) && s.boundId !== undefined && s.boundId !== liveId);
      const rebind = wasOrphan || !holdsSelection(s.raw) || !holdsSelection(next);
      return { ...s, raw: next, boundId: rebind ? liveId : s.boundId };
    });

  const reset = (v: JenniferFieldsValue) =>
    setState((s) => ({ raw: v, boundId: liveId, resetKey: s.resetKey + 1 }));

  const clearBaselineEdits = () =>
    setState((s) =>
      s.raw.kind === "selection"
        ? { ...s, raw: { kind: "selection", selection: s.raw.selection, baselineEdits: {} } }
        : s,
    );

  return {
    value,
    onChange,
    config: jenniferConfigOf(value, liveId),
    baselineEdits: value.kind === "selection" ? value.baselineEdits : {},
    clearBaselineEdits,
    reset,
    resetKey: state.resetKey,
  };
}
