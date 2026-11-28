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

  it("끊긴 것을 건너뛴 뒤에도 줄이 이어진다", async () => {
    const q = createPodQueue();
    const gate = deferred();
    const first = q.run(() => gate.promise, { signal: live(), front: false });
    const ac = new AbortController();
    const skipped = q.run(async () => "no", { signal: ac.signal, front: false });
    const rejected = expect(skipped).rejects.toMatchObject({ name: "AbortError" });
    const after = vi.fn(async () => "after");
    const third = q.run(after, { signal: live(), front: false });
    ac.abort();
    gate.resolve();
    await first;
    await rejected;
    await expect(third).resolves.toBe("after");
    expect(after).toHaveBeenCalledTimes(1);
  });

  it("task가 곧바로(동기로) throw해도 줄이 멈추지 않는다", async () => {
    const q = createPodQueue();
    const bad = q.run(
      () => {
        throw new Error("sync");
      },
      { signal: live(), front: false },
    );
    const good = q.run(async () => "ok", { signal: live(), front: false });
    await expect(bad).rejects.toThrow("sync");
    await expect(good).resolves.toBe("ok");
  });

  it("넣을 때 이미 끊긴 첫 호출은 부르지 않고 다음 것이 돈다", async () => {
    const q = createPodQueue();
    const ac = new AbortController();
    ac.abort();
    const spy = vi.fn(async () => 1);
    const first = q.run(spy, { signal: ac.signal, front: false });
    const second = q.run(async () => 2, { signal: live(), front: false });
    await expect(first).rejects.toMatchObject({ name: "AbortError" });
    await expect(second).resolves.toBe(2);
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

  it("promote — 기다리는 back을 다른 back 앞, 이미 기다리던 front 뒤로 올린다", async () => {
    const q = createPodQueue();
    const order: string[] = [];
    const gate = deferred();
    const job = (n: string) => async () => {
      order.push(n);
      if (n === "A") await gate.promise;
    };
    const ps = [
      q.run(job("A"), { signal: live(), front: false, key: "A" }),
      q.run(job("B"), { signal: live(), front: false, key: "B" }),
      q.run(job("C"), { signal: live(), front: false, key: "C" }),
      q.run(job("F"), { signal: live(), front: true, key: "F" }),
    ];
    await flush();
    q.promote("C");
    gate.resolve();
    await Promise.all(ps);
    expect(order).toEqual(["A", "F", "C", "B"]);
  });

  it("promote — 돌고 있는 것·없는 키는 아무 일도 없다", async () => {
    const q = createPodQueue();
    const order: string[] = [];
    const gate = deferred();
    const ps = [
      q.run(
        async () => {
          order.push("A");
          await gate.promise;
        },
        { signal: live(), front: false, key: "A" },
      ),
      q.run(async () => void order.push("B"), { signal: live(), front: false, key: "B" }),
    ];
    await flush();
    q.promote("A");
    q.promote("nope");
    gate.resolve();
    await Promise.all(ps);
    expect(order).toEqual(["A", "B"]);
  });

  it("promote — 끊긴 같은 키 호출이 앞에 있어도 살아 있는 호출을 올린다", async () => {
    const q = createPodQueue();
    const order: string[] = [];
    const gate = deferred();
    const dead = new AbortController();
    const job = (n: string) => async () => {
      order.push(n);
      if (n === "A") await gate.promise;
    };
    const ps = [
      q.run(job("A"), { signal: live(), front: false, key: "A" }),
      q.run(job("dead"), { signal: dead.signal, front: false, key: "K" }),
      q.run(job("B"), { signal: live(), front: false, key: "B" }),
      q.run(job("K"), { signal: live(), front: false, key: "K" }),
    ];
    ps[1].catch(() => {});
    await flush();
    dead.abort();
    q.promote("K");
    gate.resolve();
    await Promise.allSettled(ps);
    expect(order).toEqual(["A", "K", "B"]);
  });
});
