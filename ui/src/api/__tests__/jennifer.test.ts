import { afterEach, describe, expect, it, vi } from "vitest";
import { ProfileSchema } from "../schemas";
import {
  JenniferConnectionSchema,
  deleteJenniferConnection,
  getJenniferConnection,
  getJenniferDomains,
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
