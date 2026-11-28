import { describe, expect, it, vi } from "vitest";
import { createPodQueue } from "../podQueue";

function deferred<T = void>() {
  let resolve!: (v: T) => void;
  const promise = new Promise<T>((res) => {
    resolve = res;
  });
  return { promise, resolve };
}
const flush = () => new Promise((r) => setTimeout(r, 0));
const live = () => new AbortController().signal;

describe("createPodQueue", () => {
  it("한 번에 하나만 돈다", async () => {
    const q = createPodQueue();
    let running = 0;
    let peak = 0;
    const gates = [deferred(), deferred(), deferred()];
    const ps = gates.map((g) =>
      q.run(
        async () => {
          running++;
          peak = Math.max(peak, running);
          await g.promise;
          running--;
        },
        { signal: live(), front: false },
      ),
    );
    for (const g of gates) {
      await flush();
      g.resolve();
    }
    await Promise.all(ps);
    expect(peak).toBe(1);
  });

  it("front는 기다리는 back 앞에 서고, front끼리는 넣은 순서", async () => {
    const q = createPodQueue();
    const order: string[] = [];
    const gate = deferred();
    const job = (n: string) => async () => {
      order.push(n);
      if (n === "A") await gate.promise;
    };
    const ps = [
      q.run(job("A"), { signal: live(), front: false }),
      q.run(job("B"), { signal: live(), front: false }),
      q.run(job("C"), { signal: live(), front: true }),
      q.run(job("D"), { signal: live(), front: true }),
    ];
    await flush();
    gate.resolve();
    await Promise.all(ps);
    expect(order).toEqual(["A", "C", "D", "B"]);
  });

  it("queue_skips_aborted — 차례 전에 끊긴 것은 부르지 않는다", async () => {
    const q = createPodQueue();
    const gate = deferred();
    const first = q.run(() => gate.promise, { signal: live(), front: false });
    const ac = new AbortController();
    const spy = vi.fn(async () => 1);
    const second = q.run(spy, { signal: ac.signal, front: false });
    const rejected = expect(second).rejects.toMatchObject({ name: "AbortError" });
    ac.abort();
    gate.resolve();
    await first;
    await rejected;
    expect(spy).not.toHaveBeenCalled();
  });

  it("task는 자기 signal을 받는다", async () => {
    const q = createPodQueue();
    const ac = new AbortController();
    const got = await q.run(async (s) => s, { signal: ac.signal, front: false });
    expect(got).toBe(ac.signal);
  });

  it("실패해도 다음 것이 돈다", async () => {
    const q = createPodQueue();
    const bad = q.run(() => Promise.reject(new Error("x")), { signal: live(), front: false });
    const good = q.run(async () => "ok", { signal: live(), front: false });
    await expect(bad).rejects.toThrow("x");
    await expect(good).resolves.toBe("ok");
  });
});
