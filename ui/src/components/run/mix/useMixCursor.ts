// 그림에서 보고 있는 시각. 그림·흐름 목록만 구독해, 슬라이더를 움직여도 실행 창은 다시 그리지 않는다.
import { useState, useSyncExternalStore } from "react";
import { totalSeconds, type MixDraft } from "./mixDraft";

export type MixCursor = {
  get: () => number | null; // 실행 시작부터의 초. null = 아직 옮기지 않음
  set: (t: number) => void;
  subscribe: (changed: () => void) => () => void;
};

function createCursor(): MixCursor {
  let now: number | null = null;
  const listeners = new Set<() => void>();
  return {
    get: () => now,
    set: (t) => {
      if (t === now) return;
      now = t;
      listeners.forEach((changed) => changed());
    },
    subscribe: (changed) => {
      listeners.add(changed);
      return () => listeners.delete(changed);
    },
  };
}

export function useMixCursor(): MixCursor {
  return useState(createCursor)[0];
}

/** 그림의 길이 — 반복을 읽지 못하면 한 번만. 시간을 읽지 못하면 0. */
export function drawnSeconds(d: MixDraft): { cycle: number; rounds: number } {
  const cycle = totalSeconds({ ...d, repeat: "1" }) ?? 0;
  const total = totalSeconds(d) ?? cycle;
  return { cycle, rounds: cycle > 0 ? total / cycle : 1 };
}

/** 보고 있는 시각(초). 옮기기 전에는 시점이 여럿이면 한 번의 95% 자리, 하나면 0. */
export function useMixTime(cursor: MixCursor, d: MixDraft): number {
  const moved = useSyncExternalStore(cursor.subscribe, cursor.get);
  const { cycle, rounds } = drawnSeconds(d);
  if (moved === null) return d.points.length > 1 ? Math.round(cycle * 0.95) : 0;
  return Math.min(moved, cycle * rounds);
}
