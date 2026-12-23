// 실행 창과 예약 폼이 함께 쓰는 요청별 목표 상태.
import { useCallback, useMemo, useState } from "react";
import type { RequestMix } from "../../../api/schemas";
import type { Scenario } from "../../../scenario/model";
import {
  draftFromMix,
  initialMixDraft,
  mixErrors,
  mixFromDraft,
  overLimits,
  type MixDraft,
  type MixError,
} from "./mixDraft";
import { reopenMix } from "./mixReopen";
import { mixTable, mixTableKey, type MixTable } from "./mixTable";

export type MixForm = {
  state: "ready" | "no_scenario" | "loading" | "unpicked"; // unpicked = 시나리오를 고르기 전(`useMixEditor`)
  draft: MixDraft | null; // 시나리오를 모르거나, 저장된 값이 한도를 넘으면(`errors`에 이유) null
  table: MixTable | null;
  notices: string[];
  errors: MixError[];
  touched: boolean;
  saved: RequestMix | null; // 열거나 `reset`할 때 받은 값 그대로
  config: RequestMix | null; // 보낼 값. null이면 실행할 수 없다
  edit: (f: (d: MixDraft) => MixDraft) => void;
  reset: (saved: RequestMix | null) => void; // 프리셋 불러오기·시나리오 바꾸기
};

type State = {
  saved: RequestMix | null;
  draft: MixDraft | null; // 고친 초안. null이면 저장된 값(없으면 처음 값)을 보인다
  tableKey: string; // `draft`를 맞춘 횟수표
  notices: string[]; // `draft`를 만들 때까지 쌓인 알림
};

const start = (saved: RequestMix | null): State => ({
  saved,
  draft: null,
  tableKey: "",
  notices: [],
});

/** 고치지 않은 저장된 값이 한도를 넘는가. 넘으면 초안을 만들지 않는다 — 그 크기만큼 칸을 만들고
 *  그리게 된다. */
const limitsOf = (s: State): MixError[] =>
  s.draft === null && s.saved !== null ? overLimits(s.saved) : [];

/** 화면에 보일 초안 — 시나리오와 어긋날 수 있는 것은 지금 횟수표에 맞춘다. */
function fit(
  s: State,
  table: MixTable,
  key: string,
): { draft: MixDraft; notices: string[] } | null {
  if (limitsOf(s).length > 0) return null;
  if (s.draft !== null && s.tableKey === key) return { draft: s.draft, notices: s.notices };
  const base = s.draft ?? (s.saved === null ? null : draftFromMix(s.saved));
  if (base === null) return { draft: initialMixDraft(table), notices: [] };
  const fitted = reopenMix(base, table);
  return { draft: fitted.draft, notices: [...s.notices, ...fitted.notices] };
}

export function useMixForm(
  scenario: Scenario | null,
  saved: RequestMix | null,
  loading?: boolean,
): MixForm {
  const [state, setState] = useState(() => start(saved));
  const table = useMemo(() => (scenario === null ? null : mixTable(scenario)), [scenario]);
  const key = useMemo(() => (table === null ? "" : mixTableKey(table)), [table]);
  const view = useMemo(() => (table === null ? null : fit(state, table, key)), [state, table, key]);
  const errors = useMemo(
    () => (view === null || table === null ? limitsOf(state) : mixErrors(view.draft, table)),
    [state, view, table],
  );
  const config = useMemo(() => {
    if (errors.length > 0) return null;
    // 고친 값은 시나리오 없이 만들 수 없다. 저장된 값을 대신 보내면 고친 것이 말없이 사라진다.
    if (view === null) return state.draft === null ? state.saved : null;
    return mixFromDraft(view.draft);
  }, [view, errors, state.draft, state.saved]);

  const edit = useCallback(
    (f: (d: MixDraft) => MixDraft) => {
      if (table === null) return;
      setState((prev) => {
        const now = fit(prev, table, key);
        if (now === null) return prev;
        const next = f(now.draft);
        if (next === now.draft) return prev;
        return { saved: prev.saved, draft: next, tableKey: key, notices: now.notices };
      });
    },
    [table, key],
  );
  const reset = useCallback((next: RequestMix | null) => setState(start(next)), []);

  return {
    state: table !== null ? "ready" : loading ? "loading" : "no_scenario",
    draft: view?.draft ?? null,
    table,
    notices: view?.notices ?? [],
    errors,
    touched: state.draft !== null,
    saved: state.saved,
    config,
    edit,
    reset,
  };
}
