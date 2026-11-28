export type PodQueue = {
  run<T>(
    task: (signal: AbortSignal) => Promise<T>,
    opts: { signal: AbortSignal; front: boolean },
  ): Promise<T>;
};

type Entry = {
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
      opts: { signal: AbortSignal; front: boolean },
    ): Promise<T> {
      return new Promise<T>((resolve, reject) => {
        const entry: Entry = {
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
  };
}
