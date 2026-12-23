import type { MixStepInfo, MixTable } from "../mixTable";

export const stepInfo = (
  id: string,
  url: string,
  counts: number[],
  name = id,
  method = "GET",
): MixStepInfo => ({ id, name, method, url, counts, uncounted: null });

export const flowOf = (name: string | null, needsFlowRow = false) => ({ name, needsFlowRow });

export const tableOf = (steps: MixStepInfo[], flows = [flowOf(null)]): MixTable => ({
  flows,
  needsStartRow: false,
  steps,
});

/** 목업의 「경마」 — 흐름 넷, 배당률 조회는 두 흐름이 보낸다. */
export const RACE: MixTable = tableOf(
  [
    stepInfo("01A", "{{base}}/races", [1, 0, 0, 0], "경주 목록"),
    stepInfo("01B", "{{base}}/odds", [0, 1, 1, 0], "배당률 조회"),
    stepInfo("01C", "{{base}}/bets", [0, 0, 1, 0], "구매하기", "POST"),
    stepInfo("01D", "{{base}}/bets/mine", [0, 0, 0, 1], "구매 내역 조회"),
  ],
  [flowOf("목록 보기"), flowOf("배당률 보기"), flowOf("구매"), flowOf("구매 내역 보기")],
);
