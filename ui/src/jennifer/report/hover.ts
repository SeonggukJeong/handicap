/** 올린 시각과 올린 그래프. 절 하나에 하나. */
export type Hover = { ms: number; chartId: string };

/** 같은 시각·같은 그래프면 이전 값을 그대로 돌려준다 — 상태가 바뀌지 않아 절이 다시 그려지지 않는다. */
export function nextHover(prev: Hover | null, ms: number | null, chartId: string): Hover | null {
  if (ms === null) return null;
  if (prev !== null && prev.ms === ms && prev.chartId === chartId) return prev;
  return { ms, chartId };
}
