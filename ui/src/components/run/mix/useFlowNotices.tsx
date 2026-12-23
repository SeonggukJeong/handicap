// 실행 창과 예약 폼이 함께 쓰는 흐름 안내 배선 — 언제 보이는지, 단추가 무엇을 바꾸는지, 초점.
import { useEffect, useRef, useState, type ReactNode, type RefObject } from "react";
import type { DataBinding } from "../../../api/schemas";
import { FlowNotice, SequentialNotice } from "./FlowNotices";

/** 고른 프로파일 — 실행 창은 Segmented, 예약 폼은 라디오. */
const PICKED_MIX =
  '[role="radiogroup"] [role="radio"][aria-checked="true"], input[type="radio"][value="mix"]';

/**
 * 단추는 누르면 사라진다 — 바뀐 화면이 그려진 뒤 바꾼 것이 있는 칸으로 초점을 옮긴다.
 * `loadFieldsRef`는 부하 모델 칸을, `datasetsRef`는 데이터셋 칸을 감싼 요소에 단다.
 */
export function useFlowNotices({
  flowCount,
  isMix,
  bindings,
  onMix,
  onBindings,
  datasetsFallbackRef,
}: {
  flowCount: number;
  isMix: boolean;
  bindings: DataBinding[];
  /** 「요청별」로 바꾼다. */
  onMix: () => void;
  /** 폼이 가진 바인딩과, 데이터셋 칸이 다음에 화면에 나올 때 읽을 값을 바꾼다. */
  onBindings: (next: DataBinding[]) => void;
  /** 데이터셋 칸이 화면에 없을 때 초점을 받을 단추. */
  datasetsFallbackRef?: RefObject<HTMLButtonElement>;
}): {
  loadFieldsRef: RefObject<HTMLDivElement>;
  datasetsRef: RefObject<HTMLDivElement>;
  flowNotice: ReactNode;
  sequentialNotice: ReactNode;
  /** 데이터셋 칸에 넘긴다 — 늘어나면 칸들이 「순서대로」를 「무작위」로 바꾼다. */
  randomRequest: number;
} {
  const loadFieldsRef = useRef<HTMLDivElement>(null);
  const datasetsRef = useRef<HTMLDivElement>(null);
  const focusNext = useRef<"mix" | "datasets" | null>(null);
  useEffect(() => {
    const to = focusNext.current;
    if (to === null) return;
    focusNext.current = null;
    if (to === "mix") loadFieldsRef.current?.querySelector<HTMLElement>(PICKED_MIX)?.focus();
    else
      (
        datasetsRef.current?.querySelector<HTMLElement>("button:not(:disabled)") ??
        datasetsFallbackRef?.current
      )?.focus();
  });
  const switchToMix = () => {
    focusNext.current = "mix";
    onMix();
  };
  const [randomRequest, setRandomRequest] = useState(0);
  const switchToRandom = () => {
    focusNext.current = "datasets";
    setRandomRequest((n) => n + 1);
    onBindings(
      bindings.map((b) =>
        b.policy === "iter_sequential" ? { ...b, policy: "iter_random" as const } : b,
      ),
    );
  };
  const many = flowCount >= 2;
  return {
    loadFieldsRef,
    datasetsRef,
    flowNotice:
      many && !isMix ? <FlowNotice flows={flowCount} onSwitch={switchToMix} /> : undefined,
    sequentialNotice:
      many && bindings.some((b) => b.policy === "iter_sequential") ? (
        <SequentialNotice onSwitch={switchToRandom} />
      ) : null,
    randomRequest,
  };
}
