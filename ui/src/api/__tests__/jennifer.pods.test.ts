import { afterEach, describe, expect, it, vi } from "vitest";
import { ko } from "../../i18n/ko";
import {
  JenniferPodSeriesSchema,
  JenniferPodsSchema,
  getRunJenniferPods,
  postRunJenniferPodSeries,
} from "../jennifer";

const POD = {
  name: "a",
  cpu_max: null,
  cpu_avg: 0.2,
  heap_max: null,
  mem_max: 100,
  tps_avg: null,
  first_ms: 0,
  last_ms: 5000,
  appeared: false,
  gone: true,
  cpu_spark: [null, 0.1],
};
const PODS = {
  domain_id: 10000,
  slots: 3,
  truncated: false,
  pods: [POD],
  top: { proc_cpu: ["a"], heap_used: [], proc_memory: ["a"] },
};

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("pod 응답 스키마", () => {
  it("pods 응답을 읽는다 — null 통계와 null 흐름 점", () => {
    const out = JenniferPodsSchema.parse(PODS);
    expect(out.pods[0].cpu_max).toBeNull();
    expect(out.pods[0].cpu_spark).toEqual([null, 0.1]);
  });

  it("모르는 키가 있으면 거부한다", () => {
    expect(() => JenniferPodsSchema.parse({ ...PODS, pods: [{ ...POD, extra: 1 }] })).toThrow();
  });

  const LINE = { proc_cpu: [null, 1], heap_used: [1, 2], proc_memory: [], response_time: [null] };

  it("series 응답을 읽는다 — 준 이름 순서의 배열", () => {
    const out = JenniferPodSeriesSchema.parse({
      domain_id: 10000,
      slots: 2,
      series: [
        { name: "b", ...LINE },
        { name: "a", ...LINE, proc_cpu: [0.5, null] },
      ],
    });
    expect(out.series.map((l) => l.name)).toEqual(["b", "a"]);
    expect(out.series[1].proc_cpu).toEqual([0.5, null]);
  });

  it("series 선의 이름이 __proto__여도 그대로 읽는다", () => {
    const wire = `{"domain_id":1,"slots":2,"series":[{"name":"__proto__","proc_cpu":[0.1,null],"heap_used":[],"proc_memory":[],"response_time":[]}]}`;
    const out = JenniferPodSeriesSchema.parse(JSON.parse(wire));
    expect(out.series).toHaveLength(1);
    expect(out.series[0].name).toBe("__proto__");
    expect(out.series[0].proc_cpu).toEqual([0.1, null]);
  });

  it("series 선에 모르는 키가 있거나 이름이 없으면 거부한다", () => {
    const base = { domain_id: 1, slots: 2 };
    expect(() =>
      JenniferPodSeriesSchema.parse({ ...base, series: [{ name: "a", ...LINE, extra: 1 }] }),
    ).toThrow();
    expect(() => JenniferPodSeriesSchema.parse({ ...base, series: [LINE] })).toThrow();
    expect(() => JenniferPodSeriesSchema.parse({ ...base, series: { a: LINE } })).toThrow();
  });
});

describe("pod 불러오기", () => {
  it("GET에 domain_id를 싣고 signal을 넘긴다", async () => {
    const f = vi.fn().mockResolvedValue(new Response(JSON.stringify(PODS), { status: 200 }));
    vi.stubGlobal("fetch", f);
    const ac = new AbortController();
    await getRunJenniferPods("r/1", 10000, ac.signal);
    const [url, init] = f.mock.calls[0] as [string, RequestInit];
    expect(url).toBe("/api/runs/r%2F1/jennifer/pods?domain_id=10000");
    expect(init.signal).toBe(ac.signal);
  });

  it("series를 POST JSON으로 보낸다", async () => {
    const f = vi
      .fn()
      .mockResolvedValue(
        new Response(JSON.stringify({ domain_id: 10000, slots: 1, series: [] }), { status: 200 }),
      );
    vi.stubGlobal("fetch", f);
    await postRunJenniferPodSeries("r1", 10000, ["a", "b"]);
    const [url, init] = f.mock.calls[0] as [string, RequestInit];
    expect(url).toBe("/api/runs/r1/jennifer/pods/series");
    expect(init.method).toBe("POST");
    expect(init.headers).toEqual({ "content-type": "application/json" });
    expect(JSON.parse(init.body as string)).toEqual({ domain_id: 10000, names: ["a", "b"] });
    expect(init.body).toBe('{"domain_id":10000,"names":["a","b"]}');
  });

  it("실패 응답은 서버 사유로 throw", async () => {
    vi.stubGlobal(
      "fetch",
      vi
        .fn()
        .mockImplementation(
          async () => new Response(JSON.stringify({ error: "나쁜 요청" }), { status: 400 }),
        ),
    );
    await expect(getRunJenniferPods("r1", 1)).rejects.toThrow("나쁜 요청");
    await expect(postRunJenniferPodSeries("r1", 1, [])).rejects.toThrow("나쁜 요청");
  });
});

describe("문구 표", () => {
  it("문구 표의 값이 그대로 들어 있다", () => {
    const r = ko.jennifer.report;
    expect(r.podListCountMax("24", "23")).toBe("pod 목록 (24개 — 동시에 가장 많았을 때 23개)");
    expect(r.pctOfLimit(84)).toBe("limits의 84%");
    expect(r.baselineLimits("2,000", "m")).toBe("limits 2,000 m");
    expect(r.baselineRequests("512", "MB")).toBe("requests 512 MB");
    expect(r.podMore("50")).toBe("50개 더 보기");
    expect(r.podListCount("24")).toBe("pod 목록 (24개)");
    expect(r.podAppeared("1분 05초")).toBe("1분 05초에 나타남");
    expect(r.podGone("1분 05초")).toBe("1분 05초에 사라짐");
    expect(r.podShowing("1,000", "50")).toBe("1,000개 가운데 50개 보는 중");
    expect(r.podFound("3")).toBe("3개 찾음 · ");
    expect(r.pctCell(7)).toBe("· 7%");
    expect(r.hotLabel).toBe("튀는 pod 표시");
    expect(r.hotModes).toEqual({ off: "끔", top3: "위에서 3개" });
    expect(r.byLabel).toBe("기준");
    expect(r.byModes).toEqual({ cpu: "CPU 최고", heap: "힙 최고", mem: "메모리 최고" });
    expect(r.pickHint).toBe(
      "pod 목록에서 행을 누르면 그 pod를 직접 골라 볼 수 있습니다 (도메인마다 3개까지)",
    );
    expect(r.podList).toBe("pod 목록");
    expect(r.podCol).toEqual({
      name: "pod 이름",
      cpuMax: "최고 CPU",
      cpuAvg: "평균 CPU",
      heapMax: "최고 힙",
      memMax: "최고 메모리",
      tpsAvg: "평균 TPS",
      spark: "CPU 흐름",
      note: "비고",
    });
    expect(r.podCountNote).toBe(
      "목록의 수는 run 동안 나타난 적 있는 pod를 모두 센 것이라, pod가 바뀐 run에서는 제목의 pod 수보다 많습니다.",
    );
    expect(r.podListHint).toBe(
      "머리 칸을 누르면 정렬됩니다. 행을 누르면 그 pod의 선이 위 그래프에 겹쳐집니다.",
    );
    expect(r.podFind).toBe("pod 이름으로 찾기");
    expect(r.podNotFound).toBe("이 이름이 들어간 pod가 없습니다");
    expect(r.podClearPicked).toBe("직접 고른 pod 해제");
    expect(r.podsFailed).toBe("pod 값을 불러오지 못했습니다");
    expect(r.podsRetry).toBe("다시 시도");
    expect(r.podsTruncated).toBe(
      "일부 pod는 목록에 없습니다(pod가 10,000개를 넘거나 이름이 너무 깁니다)",
    );
    expect(r.legendBaseline).toBe("requests·limits는 손으로 적은 값");
    expect(r.legendCpuBaselineNeedsCores).toBe("CPU 기준선은 노드 코어 수를 적어야 그려집니다");
    expect(r.kpiMem).toBe("pod 최고 메모리");
    expect(r.seriesBandMax).toBe("최대");
    expect(r.seriesBandMin).toBe("최소");
  });
});
