import { afterEach, describe, expect, it, vi } from "vitest";
import { ProfileSchema } from "../schemas";
import {
  JenniferConnectionSchema,
  RunJenniferSchema,
  deleteJenniferConnection,
  getJenniferConnection,
  getJenniferDomains,
  getRunJennifer,
  putJenniferBaselines,
  putJenniferConnection,
} from "../jennifer";

const MIN = { vus: 1, duration_seconds: 10 };

describe("ProfileSchema jennifer", () => {
  it("jennifer를 보존한다", () => {
    const jennifer = {
      targets: [{ connection_id: 1, mode: "selected" as const, domain_ids: [10000] }],
    };
    const out = ProfileSchema.parse({ ...MIN, jennifer });
    expect(out.jennifer).toEqual(jennifer);
  });
  it("jennifer 없는 입력의 출력엔 키가 없다", () => {
    expect(Object.keys(ProfileSchema.parse(MIN))).not.toContain("jennifer");
  });
});

describe("JenniferConnectionSchema", () => {
  it("registered:false를 통과시킨다", () => {
    expect(JenniferConnectionSchema.parse({ registered: false })).toEqual({ registered: false });
  });
  it("node_cores null을 통과시킨다", () => {
    const v = JenniferConnectionSchema.parse({
      registered: true,
      id: 1,
      name: "Jennifer",
      base_url: "http://10.0.0.10:7900",
      node_cores: null,
      poll_seconds: 5,
      baselines: { "10000": { mem_request_mb: 2048 } },
    });
    expect(v.registered && v.node_cores).toBeNull();
  });
  it("모르는 키(token)를 거부한다", () => {
    expect(
      JenniferConnectionSchema.safeParse({
        registered: true,
        id: 1,
        name: "Jennifer",
        base_url: "http://x",
        node_cores: 8,
        poll_seconds: 5,
        baselines: {},
        token: "tok-test-1",
      }).success,
    ).toBe(false);
  });
});

const NULLS = [null, null, null];
const NORMAL_RUN = {
  collecting: false,
  note: null,
  snapshot: {
    connection_id: 1,
    connection_name: "Jennifer",
    poll_seconds: 5,
    node_cores: 8,
    mode: "selected",
    baselines: { "10000": { mem_request_mb: 2048 } },
    workers_local: true,
  },
  timing: {
    polls: 3,
    failed: 1,
    skipped: 0,
    elapsed_ms: { min: 1100, median: 1100, max: 1500 },
  },
  t0_ms: 1000000,
  end_ms: 20000,
  load: { t_ms: [0, 1000], rps: [120, 131] },
  stair_bounds_ms: [],
  clock_note: false,
  domains: [
    {
      connection_id: 1,
      domain_id: 10000,
      name: "로그인",
      t_ms: [2100, 7103, 12500],
      ok: [true, false, true],
      lag_seconds: null,
      pod_count: 1,
      metrics: {
        tps: { sum: [0.2, null, 0.4] },
        concurrent_user: { sum: NULLS },
        proc_cpu: { mean: NULLS, lo: NULLS, hi: NULLS },
        heap_used: { mean: NULLS, lo: NULLS, hi: NULLS },
        proc_memory: { mean: NULLS, lo: NULLS, hi: NULLS },
        response_time: { mean: NULLS, lo: NULLS, hi: NULLS },
      },
    },
  ],
};
const UNCOLLECTED_RUN = {
  collecting: false,
  note: "Jennifer 연결이 등록되어 있지 않아 수집하지 않았습니다",
  snapshot: null,
  timing: null,
  t0_ms: null,
  end_ms: null,
  load: null,
  stair_bounds_ms: [],
  clock_note: false,
  domains: [],
};

describe("RunJenniferSchema", () => {
  it("parses server shape with nulls", () => {
    const v = RunJenniferSchema.parse(NORMAL_RUN);
    expect(v.domains[0].lag_seconds).toBeNull();
    expect(v.domains[0].metrics.tps.sum).toEqual([0.2, null, 0.4]);
    expect(v.snapshot?.node_cores).toBe(8);
  });
  it("parses snapshot with null node_cores", () => {
    const v = RunJenniferSchema.parse({
      ...NORMAL_RUN,
      snapshot: { ...NORMAL_RUN.snapshot, node_cores: null },
    });
    expect(v.snapshot?.node_cores).toBeNull();
  });
  it("rejects fractional elapsed_ms", () => {
    const bad = {
      ...NORMAL_RUN,
      timing: { ...NORMAL_RUN.timing, elapsed_ms: { min: 1100.5, median: 1100, max: 1500 } },
    };
    expect(RunJenniferSchema.safeParse(bad).success).toBe(false);
  });
  it("rejects pods key", () => {
    const bad = { ...NORMAL_RUN, domains: [{ ...NORMAL_RUN.domains[0], pods: [] }] };
    expect(RunJenniferSchema.safeParse(bad).success).toBe(false);
  });
  it("parses uncollected run", () => {
    const v = RunJenniferSchema.parse(UNCOLLECTED_RUN);
    expect(v.snapshot).toBeNull();
  });
  it("rejects absent nullable key", () => {
    const rest: Record<string, unknown> = { ...UNCOLLECTED_RUN };
    delete rest.note;
    expect(RunJenniferSchema.safeParse(rest).success).toBe(false);
  });
});

describe("getRunJennifer", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("404 is null, 500 throws", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => new Response(null, { status: 404 })),
    );
    expect(await getRunJennifer("r1")).toBeNull();
    vi.stubGlobal(
      "fetch",
      vi.fn(
        async () =>
          new Response(JSON.stringify({ error: "boom" }), {
            status: 500,
            headers: { "content-type": "application/json" },
          }),
      ),
    );
    await expect(getRunJennifer("r1")).rejects.toThrow("boom");
  });

  it("passes the abort signal to fetch", async () => {
    const fn = vi.fn(
      (_url: string, init?: RequestInit) =>
        new Promise<Response>((_resolve, reject) => {
          init?.signal?.addEventListener("abort", () =>
            reject(new DOMException("Aborted", "AbortError")),
          );
        }),
    );
    vi.stubGlobal("fetch", fn);
    const ac = new AbortController();
    const p = getRunJennifer("r1", ac.signal);
    expect(fn.mock.calls[0][1]?.signal).toBe(ac.signal);
    ac.abort();
    await expect(p).rejects.toMatchObject({ name: "AbortError" });
  });

  it("404 is null with a signal too", async () => {
    const fn = vi.fn(
      async (_url: string, _init?: RequestInit) => new Response(null, { status: 404 }),
    );
    vi.stubGlobal("fetch", fn);
    const ac = new AbortController();
    expect(await getRunJennifer("r1", ac.signal)).toBeNull();
    expect(fn.mock.calls[0][0]).toBe("/api/runs/r1/jennifer");
    expect(fn.mock.calls[0][1]?.signal).toBe(ac.signal);
  });
});

describe("jennifer fetch", () => {
  afterEach(() => vi.unstubAllGlobals());

  function stub(status: number, body: string | null, contentType = "application/json") {
    const fn = vi.fn(
      async () =>
        new Response(body, {
          status,
          headers: body === null ? {} : { "content-type": contentType },
        }),
    );
    vi.stubGlobal("fetch", fn);
    return fn;
  }

  it("연결 조회", async () => {
    stub(200, JSON.stringify({ registered: false }));
    expect(await getJenniferConnection()).toEqual({ registered: false });
  });

  it("PUT 연결은 본문을 JSON으로 보낸다", async () => {
    const fn = stub(
      200,
      JSON.stringify({
        registered: true,
        id: 1,
        name: "Jennifer",
        base_url: "http://x",
        node_cores: null,
        poll_seconds: 5,
        baselines: {},
      }),
    );
    await putJenniferConnection({
      base_url: "http://x",
      token: "tok-test-1",
      node_cores: null,
      poll_seconds: 5,
    });
    const [url, init] = fn.mock.calls[0] as unknown as [string, RequestInit];
    expect(url).toBe("/api/jennifer/connection");
    expect(init.method).toBe("PUT");
    expect(JSON.parse(init.body as string)).toEqual({
      base_url: "http://x",
      token: "tok-test-1",
      node_cores: null,
      poll_seconds: 5,
    });
  });

  it("기준선 PUT은 baselines를 벗겨 돌려준다", async () => {
    stub(200, JSON.stringify({ baselines: { "10000": { mem_limit_mb: 4096 } } }));
    expect(await putJenniferBaselines({ "10000": { mem_limit_mb: 4096 } })).toEqual({
      "10000": { mem_limit_mb: 4096 },
    });
  });

  it("DELETE는 204를 받아들인다", async () => {
    stub(204, null);
    await expect(deleteJenniferConnection()).resolves.toBeUndefined();
  });

  it("도메인 목록", async () => {
    stub(
      200,
      JSON.stringify({
        domains: [
          { domain_id: 10000, name: "테스트서비스A", instances_total: 3, instances_live: 2 },
        ],
      }),
    );
    expect(await getJenniferDomains()).toEqual([
      { domain_id: 10000, name: "테스트서비스A", instances_total: 3, instances_live: 2 },
    ]);
  });

  it("JSON 오류 본문의 error 문구를 메시지로 던진다", async () => {
    stub(502, JSON.stringify({ error: "Jennifer에 닿지 못했습니다" }));
    await expect(getJenniferDomains()).rejects.toThrow("Jennifer에 닿지 못했습니다");
  });

  it("JSON이 아닌 오류 본문(axum 422)은 HTTP 상태로 폴백한다", async () => {
    stub(422, "Failed to deserialize the JSON body", "text/plain");
    await expect(
      putJenniferConnection({ base_url: "x", node_cores: null, poll_seconds: 5 }),
    ).rejects.toThrow("HTTP 422");
  });
});
