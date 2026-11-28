export type PodQueue = {
  run<T>(
    task: (signal: AbortSignal) => Promise<T>,
    opts: { signal: AbortSignal; front: boolean; key?: string },
  ): Promise<T>;
  /** 아직 차례가 오지 않고 기다리는 `key` 호출을 앞줄 맨 뒤로 올린다. 돌고 있거나 없는 키는 그대로. */
  promote(key: string): void;
};

type Entry = {
  key: string | undefined;
  signal: AbortSignal;
  start: () => Promise<void>;
  skip: () => void;
};

function abortError(): DOMException {
  return new DOMException("The operation was aborted.", "AbortError");
}

/** 한 번에 하나만 부른다 — 컨트롤러가 pod 읽기 한 건당 본문을 통째로 훑으므로 겹치면 부담이 커진다. */
export function createPodQueue(): PodQueue {
  const front: Entry[] = [];
  const back: Entry[] = [];
  let busy = false;

  async function pump(): Promise<void> {
    if (busy) return;
    busy = true;
    try {
      for (;;) {
        const next = front.shift() ?? back.shift();
        if (!next) return;
        if (next.signal.aborted) {
          next.skip();
          continue;
        }
        await next.start();
      }
    } finally {
      busy = false;
    }
  }

  return {
    run<T>(
      task: (signal: AbortSignal) => Promise<T>,
      opts: { signal: AbortSignal; front: boolean; key?: string },
    ): Promise<T> {
      return new Promise<T>((resolve, reject) => {
        const entry: Entry = {
          key: opts.key,
          signal: opts.signal,
          skip: () => reject(abortError()),
          start: async () => {
            try {
              resolve(await task(opts.signal));
            } catch (e) {
              reject(e);
            }
          },
        };
        (opts.front ? front : back).push(entry);
        void pump();
      });
    },
    promote(key: string): void {
      // 끊긴 같은 키 호출은 차례가 올 때까지 뒷줄에 남아 있으므로, 살아 있는 호출만 올린다.
      const i = back.findIndex((e) => e.key === key && !e.signal.aborted);
      if (i >= 0) front.push(...back.splice(i, 1));
    },
  };
}
