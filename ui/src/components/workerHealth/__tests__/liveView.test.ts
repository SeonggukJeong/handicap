import { readFileSync } from "node:fs";
import nodePath from "node:path";
import { WorkerHealthLiveSchema, type WorkerHealthLive } from "../../../api/schemas";
import { liveStripView, workerRows } from "../liveView";

// `import.meta.url`이 아니라 `__dirname` — ui/src/compare/CLAUDE.md의 fixture 읽기 함정.
const fixture = JSON.parse(
  readFileSync(
    nodePath.resolve(__dirname, "../../../../../testdata", "worker_health_live.json"),
    "utf8",
  ),
);

type Json = Record<string, unknown>;

const LATEST = {
  ts_second: 101,
  delay_max_us: 2_100,
  proc_cpu_permille: 400,
  sys_cpu_permille: 210,
  proc_mem_bytes: 1_000_000_000,
  used_mem_bytes: 7_100_000_000,
  swap_used_bytes: 0,
};

function worker(id: string, over: Json = {}, latest: Json | null | undefined = undefined): Json {
  const base: Json = {
    worker_id: id,
    hostname: null,
    cpu_count: 12,
    total_mem_bytes: 17_179_869_184,
    state: "normal",
    cause: null,
    latest: latest === null ? null : { ...LATEST, ...(latest ?? {}) },
    swap_growth_bytes: null,
    overloaded_seconds: 0,
  };
  return { ...base, ...over };
}

function live(workers: Json[], top: Json = {}): WorkerHealthLive {
  return WorkerHealthLiveSchema.parse({
    ...fixture,
    worker_count: workers.length,
    workers,
    ...top,
  });
}

function withStates(states: string[]): WorkerHealthLive {
  return live(
    states.map((s, i) => worker(`w${i}`, { state: s }, s === "normal" ? undefined : null)),
  );
}

describe("liveStripView", () => {
  it("한 대 · 정상", () => {
    const v = liveStripView(live([worker("a")]));
    expect(v?.kind).toBe("single-normal");
    if (v?.kind !== "single-normal") return;
    expect(v.values.delay.text).toBe("2.1ms");
    expect(v.values.sysCpu.text).toBe("21%");
    expect(v.values.mem.text).toBe("6.6GB");
    expect(v.values.mem.extra).toBe("/ 16GB");
    expect(v.values.swap.text).toBe("0GB");
    for (const c of Object.values(v.values)) expect(c.hot).toBe(false);
  });

  it("한 대 · 다른 프로그램", () => {
    const v = liveStripView(
      live([
        worker(
          "a",
          { state: "overloaded", cause: "other_programs", overloaded_seconds: 12 },
          { sys_cpu_permille: 950 },
        ),
      ]),
    );
    expect(v?.kind).toBe("single-overloaded");
    if (v?.kind !== "single-overloaded") return;
    expect(v.cause).toBe("other_programs");
    expect(v.values.sysCpu.hot).toBe(true);
    expect(v.values.procCpu.hot).toBe(false);
    expect(v.overloadedSeconds).toBe(12);
  });

  it("한 대 · 부하량", () => {
    const v = liveStripView(
      live([worker("a", { state: "overloaded", cause: "load" }, { proc_cpu_permille: 950 })]),
    );
    if (v?.kind !== "single-overloaded") throw new Error("kind");
    expect(v.values.procCpu.hot).toBe(true);
    expect(v.values.sysCpu.hot).toBe(false);
  });

  it("한 대 · 메모리", () => {
    const v = liveStripView(
      live([
        worker(
          "a",
          { state: "overloaded", cause: "memory", swap_growth_bytes: 5_200_000_000 },
          { proc_mem_bytes: 4_200_000_000, swap_used_bytes: 6_000_000_000 },
        ),
      ]),
    );
    if (v?.kind !== "single-overloaded") throw new Error("kind");
    expect(v.values.swap.hot).toBe(true);
    expect(v.values.swap.extra).toBe("— 실행 중 4.8GB 늘어남");
    expect(v.values.mem.extra).toBe("/ 16GB (부하기 3.9GB)");
    expect(v.values.mem.hot).toBe(false);
  });

  it("처리 지연 50ms부터 붉다", () => {
    const hotOf = (state: string, us: number) => {
      const w = worker(
        "a",
        state === "overloaded" ? { state, cause: "other_programs" } : { state },
        { delay_max_us: us },
      );
      const v = liveStripView(live([w]));
      if (v?.kind !== "single-normal" && v?.kind !== "single-overloaded") throw new Error("kind");
      return v.values.delay.hot;
    };
    for (const state of ["normal", "overloaded"]) {
      expect(hotOf(state, 49_999)).toBe(false);
      expect(hotOf(state, 50_000)).toBe(true);
    }
  });

  it("null 값이 섞인 띠", () => {
    const v = liveStripView(live([worker("a", {}, { sys_cpu_permille: null })]));
    if (v?.kind !== "single-normal") throw new Error("kind");
    expect(v.values.sysCpu.text).toBe("—");
    expect(v.values.delay.text).toBe("2.1ms");
  });

  it("latest가 null인 정상은 다섯 칸 모두 —", () => {
    const v = liveStripView(live([worker("a", {}, null)]));
    if (v?.kind !== "single-normal") throw new Error("kind");
    for (const c of Object.values(v.values)) {
      expect(c.text).toBe("—");
      expect(c.hot).toBe(false);
    }
  });

  it("원인이 맞아도 값이 없는 칸은 붉지 않다", () => {
    const hotOf = (cause: string, over: Json) => {
      const v = liveStripView(live([worker("a", { state: "overloaded", cause }, over)]));
      if (v?.kind !== "single-overloaded") throw new Error("kind");
      return v.values;
    };
    const a = hotOf("other_programs", { sys_cpu_permille: null });
    expect(a.sysCpu).toEqual({ text: "—", hot: false });
    const b = hotOf("load", { proc_cpu_permille: null });
    expect(b.procCpu).toEqual({ text: "—", hot: false });
    const c = hotOf("memory", { swap_used_bytes: null });
    expect(c.swap.text).toBe("—");
    expect(c.swap.hot).toBe(false);
  });

  it("PC 메모리 전체 값이 없으면 뒷글이 없다", () => {
    const v = liveStripView(live([worker("a", { total_mem_bytes: null })]));
    if (v?.kind !== "single-normal") throw new Error("kind");
    expect("extra" in v.values.mem).toBe(false);
    expect("extra" in v.values.swap).toBe(false);
  });

  it.each([
    ["pending", "pending", "plain"],
    ["old", "oldOnly", "plain"],
    ["finished", "finishedOnly", "plain"],
    ["silent", "silent", "warn"],
  ])("한 대 · 그 밖의 상태 %s", (state, text, tone) => {
    expect(liveStripView(withStates([state]))).toEqual({ kind: "message", tone, text });
  });

  it("여러 대 · 모두 정상", () => {
    const v = liveStripView(withStates(["normal", "normal", "normal"]));
    if (v?.kind !== "multi") throw new Error("kind");
    expect(v.head).toBe("allNormal");
    expect(v.overloaded).toBe(0);
    expect(v.silent).toBe(0);
    expect(v.normal).toBe(3);
    expect(v.total).toBe(3);
    expect(v.tableOpenByDefault).toBe(false);
    expect(v.tableSummary).toBe("3대 · 모두 정상");
  });

  it.each([
    [["pending", "pending", "pending"], "allPending", 0, "3대"],
    [["old", "old", "old"], "allOld", 0, "3대"],
    [["finished", "finished", "finished"], "allFinished", 0, "3대"],
    [["normal", "finished", "finished"], "mixed", 1, "3대"],
    [["old", "pending", "finished"], "mixed", 0, "3대"],
    [["normal", "pending"], "mixed", 1, "2대"],
  ])("여러 대 · 머리 일곱 갈래 %j", (states, head, normal, summary) => {
    const v = liveStripView(withStates(states));
    if (v?.kind !== "multi") throw new Error("kind");
    expect(v.head).toBe(head);
    expect(v.normal).toBe(normal);
    expect(v.tableSummary).toBe(summary);
    expect(v.headCause).toBeNull();
    expect(v.tableOpenByDefault).toBe(false);
  });

  const over = (id: string, cause: string | null) =>
    worker(id, { state: "overloaded", cause, overloaded_seconds: 3 }, { sys_cpu_permille: 950 });

  it("여러 대 · 원인이 같다", () => {
    const v = liveStripView(live([over("a", "other_programs"), worker("b"), worker("c")]));
    if (v?.kind !== "multi") throw new Error("kind");
    expect(v.head).toBe("overloaded");
    expect(v.overloaded).toBe(1);
    expect(v.headCause).toBe("other_programs");
    expect(v.tableSummary).toBe("3대 · 과부하 1대");
    expect(v.tableOpenByDefault).toBe(true);
  });

  it("여러 대 · 원인이 다르다", () => {
    const v = liveStripView(live([over("a", "other_programs"), over("b", "load")]));
    if (v?.kind !== "multi") throw new Error("kind");
    expect(v.headCause).toBe("mixed");
  });

  it("여러 대 · 원인 값이 없는 과부하", () => {
    const v = liveStripView(live([over("a", null), over("b", null)]));
    if (v?.kind !== "multi") throw new Error("kind");
    expect(v.headCause).toBe("unknown");
    expect(v.rows[0].cause).toBe("unknown");
    expect(v.rows[1].cause).toBe("unknown");
  });

  it("한 대 · 원인 값이 없는 과부하는 unknown", () => {
    const v = liveStripView(live([over("a", null)]));
    if (v?.kind !== "single-overloaded") throw new Error("kind");
    expect(v.cause).toBe("unknown");
  });

  it("여러 대 · 값이 오지 않음과 끝난 부하기", () => {
    const v = liveStripView(withStates(["normal", "silent", "finished", "normal"]));
    if (v?.kind !== "multi") throw new Error("kind");
    expect(v.head).toBe("silent");
    expect(v.silent).toBe(1);
    expect(v.rows[2].state).toBe("finished");
    expect(v.rows[2].values).toBeNull();
    expect(v.rows[1].values).toBeNull();
    expect(v.tableSummary).toBe("4대 · 값이 오지 않음 1대");
    expect(v.tableOpenByDefault).toBe(true);
  });

  it("과부하와 값이 오지 않음이 함께", () => {
    const v = liveStripView(live([over("a", "load"), worker("b", { state: "silent" }, null)]));
    if (v?.kind !== "multi") throw new Error("kind");
    expect(v.head).toBe("overloaded");
    expect(v.tableSummary).toBe("2대 · 과부하 1대 · 값이 오지 않음 1대");
  });

  it("끝난 부하기는 과부하에 세지 않는다", () => {
    const v = liveStripView(
      live([worker("a", { state: "finished", cause: "load" }, null), worker("b")]),
    );
    if (v?.kind !== "multi") throw new Error("kind");
    expect(v.overloaded).toBe(0);
    expect(v.rows[0].cause).toBeNull();
    expect(v.headCause).toBeNull();
  });

  it("요약의 수가 아니라 부하기별 상태로 센다", () => {
    const v = liveStripView(
      live([worker("a"), worker("b")], { overloaded: 9, silent: 7, measured: 5 }),
    );
    if (v?.kind !== "multi") throw new Error("kind");
    expect(v.overloaded).toBe(0);
    expect(v.silent).toBe(0);
    expect(v.head).toBe("allNormal");
  });

  it("부하기 번호는 배열 자리", () => {
    const rows = workerRows(live([worker("a"), worker("b", { hostname: "qa-pc-07" })]));
    expect(rows[0].label).toBe("부하기 1");
    expect(rows[1].label).toBe("부하기 2 · qa-pc-07");
    expect(rows[1].hostname).toBe("qa-pc-07");
    expect(rows[1].workerId).toBe("b");
  });

  it("끝난 부하기는 낡은 값을 보이지 않는다", () => {
    const rows = workerRows(live([worker("a", { state: "finished" })]));
    expect(rows[0].state).toBe("finished");
    expect(rows[0].values).toBeNull();
  });

  it("workers가 비면 null", () => {
    expect(liveStripView(live([]))).toBeNull();
  });
});
