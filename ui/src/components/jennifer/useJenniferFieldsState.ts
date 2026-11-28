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

function isNone(v: JenniferFieldsValue): boolean {
  return v.kind === "selection" && v.selection.mode === "none";
}

/**
 * 값은 고를 때의 연결 번호에 묶인다. 지금 연결이 묶인 번호와 다르고 값이 「수집 안 함」이
 * 아니면 묶인 번호로 만든 연결 없는 설정으로 보이고 제출된다. 연결 없는 설정을 빼거나 값이
 * 「수집 안 함」일 때 바뀌는 값은 지금 연결에 다시 묶인다.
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
    raw.kind === "selection" && !isNone(raw) && boundId !== undefined && boundId !== liveId;
  const value: JenniferFieldsValue = orphaned
    ? { kind: "orphan", config: selectionToConfig(raw.selection, boundId) as JenniferRunConfig }
    : raw;

  const onChange = (next: JenniferFieldsValue) =>
    setState((s) => {
      const wasOrphan =
        s.raw.kind === "orphan" ||
        (s.raw.kind === "selection" &&
          !isNone(s.raw) &&
          s.boundId !== undefined &&
          s.boundId !== liveId);
      const rebind = wasOrphan || isNone(s.raw) || isNone(next);
      return {
        raw: next,
        boundId: rebind ? liveId : s.boundId,
        resetKey: wasOrphan ? s.resetKey + 1 : s.resetKey,
      };
    });

  const reset = (v: JenniferFieldsValue) =>
    setState((s) => ({ raw: v, boundId: liveId, resetKey: s.resetKey + 1 }));

  const clearBaselineEdits = () =>
    setState((s) =>
      s.raw.kind === "selection" ? { ...s, raw: { ...s.raw, baselineEdits: {} } } : s,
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
