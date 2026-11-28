import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ComponentProps } from "react";
import { afterEach, beforeEach, describe, expect, it, vi, type MockInstance } from "vitest";
import {
  getRunJenniferPods,
  JenniferPodSeriesSchema,
  postRunJenniferPodSeries,
  type JenniferPod,
  type JenniferPods,
  type JenniferPodSeries,
  type JenniferDomainSeries,
} from "../../../../api/jennifer";
import { ko } from "../../../../i18n/ko";
import { createPodQueue } from "../../../../jennifer/report/podQueue";
import { PodQueueContext } from "../../../../jennifer/report/podQueueContext";
import { DomainCard } from "../DomainCard";

vi.mock("../../../../api/jennifer", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../../../api/jennifer")>()),
  getRunJenniferPods: vi.fn(),
  postRunJenniferPodSeries: vi.fn(),
}));

const T = ko.jennifer.report;

let rectSpy: MockInstance<() => DOMRect>;
let client: QueryClient;
let queue = createPodQueue();

beforeEach(() => {
  client = new QueryClient();
  queue = createPodQueue();
  vi.mocked(getRunJenniferPods).mockReset();
  vi.mocked(postRunJenniferPodSeries).mockReset();
  rectSpy = vi.spyOn(SVGElement.prototype, "getBoundingClientRect");
  rectSpy.mockReturnValue({
    left: 0,
    top: 0,
    right: 360,
    bottom: 168,
    width: 360,
    height: 168,
    x: 0,
    y: 0,
    toJSON: () => ({}),
  } as DOMRect);
});

afterEach(() => {
  rectSpy.mockRestore();
});

const ALL = { tps: true, cpu: true, heap: true, mem: true, rt: true, users: true };

function domain(id: number, hiCpu = 0.2): JenniferDomainSeries {
  return {
    connection_id: 1,
    domain_id: id,
    name: `sample-api-${id}`,
    t_ms: [0, 5000, 10000],
    ok: [true, true, true],
    lag_seconds: 5,
    pod_count: 23,
    metrics: {
      tps: { sum: [10, 20, 30] },
      concurrent_user: { sum: [2, 3, 4] },
      proc_cpu: { mean: [0.1, 0.12, 0.11], lo: [0.05, 0.1, 0.1], hi: [0.12, hiCpu, 0.2] },
      heap_used: { mean: [1100, 1110, 1120], lo: [1000, 1000, 1000], hi: [1130, 1133, 1131] },
      proc_memory: { mean: [1000, 1200, 1300], lo: [900, 1000, 1100], hi: [1200, 1441, 1400] },
      response_time: { mean: [12.5, 14, 13], lo: [10, 11, 10], hi: [20, 22, 21] },
    },
  };
}

// 이름 끝 5자가 서로 다르다 — 범례·값 표시의 짧은 이름을 가른다.
const nm = (base: number, i: number) => `sample-api-${base}-7c9d-k${String(i).padStart(4, "0")}`;

function pod(name: string): JenniferPod {
  return {
    name,
    cpu_max: 0.2,
    cpu_avg: 0.1,
    heap_max: 1100,
    mem_max: 1200,
    tps_avg: 5,
    first_ms: 0,
    last_ms: 10000,
    appeared: false,
    gone: false,
    cpu_spark: [0.1, 0.2, 0.1],
  };
}

// 도메인마다 세 기준의 이름 셋이 서로 겹치지 않는다(base로 가른다).
function podsOf(base: number, over: Partial<JenniferPods> = {}): JenniferPods {
  const cpu = [nm(base, 3), nm(base, 1), nm(base, 2)];
  const heap = [nm(base, 10), nm(base, 11), nm(base, 9)];
  const mem = [nm(base, 20), nm(base, 21), nm(base, 22)];
  const names = Array.from({ length: 24 }, (_, i) => nm(base, i));
  return {
    domain_id: base,
    slots: 23,
    truncated: false,
    pods: names.map(pod),
    top: { proc_cpu: cpu, heap_used: heap, proc_memory: mem },
    ...over,
  };
}

// 자리 수는 도메인 그래프의 자리 수(`t_ms` 3개)와 같다.
function seriesOf(domainId: number, names: string[], cpu = 0.21): JenniferPodSeries {
  return {
    domain_id: domainId,
    slots: 3,
    series: names.map((name) => ({
      name,
      proc_cpu: [cpu, cpu, cpu],
      heap_used: [1000, 1010, 1020],
      proc_memory: [1100, 1200, 1300],
      response_time: [11, 12, 13],
    })),
  };
}

function wire() {
  vi.mocked(getRunJenniferPods).mockImplementation(async (_r, d) => podsOf(d));
  vi.mocked(postRunJenniferPodSeries).mockImplementation(async (_r, d, names) =>
    seriesOf(d, names),
  );
}

function cards(over: Partial<ComponentProps<typeof DomainCard>>[] = [{}]) {
  return (
    <QueryClientProvider client={client}>
      <PodQueueContext.Provider value={queue}>
        {over.map((o, i) => (
          <DomainCard
            key={i}
            runId="R1"
            collecting={false}
            hot="top3"
            by="cpu"
            domain={domain(1001 + i)}
            nodeCores={null}
            endMs={10000}
            stairBoundsMs={[]}
            metrics={ALL}
            hover={null}
            hoverMode="one"
            setHover={vi.fn()}
            baseline={undefined}
            {...o}
          />
        ))}
      </PodQueueContext.Provider>
    </QueryClientProvider>
  );
}

const sorted = (xs: string[]) => xs.slice().sort();

async function flush(ms = 30) {
  await act(async () => {
    await new Promise((r) => setTimeout(r, ms));
  });
}

function chart(container: HTMLElement, title: string): HTMLElement {
  const svg = container.querySelector(`svg[aria-label="${title}"]`);
  if (!svg || !svg.parentElement) throw new Error(`no chart ${title}`);
  return svg.parentElement;
}

describe("DomainCard pod 선", () => {
  it("튀는 pod가 꺼져 있고 목록이 접혀 있으면 아무것도 부르지 않는다", async () => {
    wire();
    render(cards([{ hot: "off" }]));
    await flush();
    expect(getRunJenniferPods).not.toHaveBeenCalled();
    expect(postRunJenniferPodSeries).not.toHaveBeenCalled();
  });

  it("위에서 3개면 요약을 부르고, 기준의 이름으로 선을 부른다", async () => {
    wire();
    render(cards([{ by: "heap" }]));
    await waitFor(() => expect(postRunJenniferPodSeries).toHaveBeenCalledTimes(1));
    expect(getRunJenniferPods).toHaveBeenCalledWith("R1", 1001, expect.anything());
    expect(postRunJenniferPodSeries).toHaveBeenCalledWith(
      "R1",
      1001,
      sorted([nm(1001, 10), nm(1001, 11), nm(1001, 9)]),
      expect.anything(),
    );
  });

  it("선이 오면 띠 그래프 넷에 pod 선이 3개씩 그려진다", async () => {
    wire();
    const { container } = render(cards());
    await waitFor(() => expect(container.querySelectorAll("[data-pod-line]")).toHaveLength(12));
    expect(chart(container, T.metric.tps).querySelectorAll("[data-pod-line]")).toHaveLength(0);
    for (const id of ["cpu", "heap", "mem", "rt"] as const) {
      expect(chart(container, T.metric[id]).querySelectorAll("[data-pod-line]")).toHaveLength(3);
    }
  });

  it("CPU pod 선은 밀리코어로 환산된다", async () => {
    wire();
    const hover = { ms: 5000, chartId: "1:1001:cpu" };
    const { container } = render(
      cards([{ nodeCores: 8, domain: domain(1001, 2.0), hoverMode: "box", hover }]),
    );
    await waitFor(() => expect(container.querySelectorAll("[data-pod-line]")).toHaveLength(12));
    const tip = within(chart(container, T.metric.cpu)).getByRole("tooltip");
    const short = nm(1001, 3).slice(-5);
    expect(tip.textContent).toContain(`${short} 17`);
  });

  it("값 표시의 짧은 이름은 끝 5글자를 코드 포인트 단위로 자른다", async () => {
    const a = String.fromCodePoint(0x1f600);
    const name = `sample-pod-${a}${a}${a}`;
    vi.mocked(getRunJenniferPods).mockImplementation(async (_r, d) =>
      podsOf(d, { top: { proc_cpu: [name], heap_used: [], proc_memory: [] } }),
    );
    vi.mocked(postRunJenniferPodSeries).mockImplementation(async (_r, d, names) =>
      seriesOf(d, names),
    );
    const hover = { ms: 5000, chartId: "1:1001:cpu" };
    const { container } = render(
      cards([{ nodeCores: 8, domain: domain(1001, 2.0), hoverMode: "box", hover }]),
    );
    await waitFor(() => expect(container.querySelectorAll("[data-pod-line]")).toHaveLength(4));
    const tip = within(chart(container, T.metric.cpu)).getByRole("tooltip");
    expect(tip.textContent).toContain(`d-${a}${a}${a} 17`);
  });

  it("범례의 pod 이름은 좁은 카드에서 줄을 바꾼다", async () => {
    wire();
    const { container } = render(cards());
    await waitFor(() => expect(container.querySelectorAll("[data-pod-line]")).toHaveLength(12));
    const name = screen.getByText(nm(1001, 3));
    expect(name.style.overflowWrap).toBe("anywhere");
    expect(name.style.wordBreak).toBe("keep-all");
    const item = name.parentElement!;
    expect(item.style.minWidth).toMatch(/^0(px)?$/);
    expect(item.style.maxWidth).toBe("100%");
  });

  it("선 응답의 자리 수가 도메인 그래프와 다르면 pod 선을 그리지 않는다", async () => {
    vi.mocked(getRunJenniferPods).mockImplementation(async (_r, d) => podsOf(d));
    vi.mocked(postRunJenniferPodSeries).mockImplementation(async (_r, d, names) => ({
      ...seriesOf(d, names),
      slots: 4,
    }));
    const { container } = render(cards());
    await waitFor(() => expect(postRunJenniferPodSeries).toHaveBeenCalled());
    await flush();
    expect(container.querySelectorAll("[data-pod-line]")).toHaveLength(0);
    expect(screen.queryByText(nm(1001, 3))).toBeNull();
  });

  it("다른 pod로 바꾸는 동안 남는 pod의 선은 그대로, 새 pod의 선은 받은 뒤에 그린다", async () => {
    const [a, b, c, n] = [nm(1001, 3), nm(1001, 1), nm(1001, 2), nm(1001, 10)];
    vi.mocked(getRunJenniferPods).mockImplementation(async (_r, d) =>
      podsOf(d, { top: { proc_cpu: [a, b, c], heap_used: [a, b, n], proc_memory: [] } }),
    );
    let release: () => void = () => {};
    vi.mocked(postRunJenniferPodSeries).mockImplementation((_r, d, names) =>
      names.includes(n)
        ? new Promise<JenniferPodSeries>((res) => {
            release = () => res(seriesOf(d, names));
          })
        : Promise.resolve(seriesOf(d, names)),
    );
    const { container, rerender } = render(cards());
    await waitFor(() => expect(container.querySelectorAll("[data-pod-line]")).toHaveLength(12));
    rerender(cards([{ by: "heap" }]));
    await waitFor(() => expect(postRunJenniferPodSeries).toHaveBeenCalledTimes(2));
    await flush();
    expect(chart(container, T.metric.cpu).querySelectorAll("[data-pod-line]")).toHaveLength(2);
    expect(container.querySelectorAll("[data-pod-line]")).toHaveLength(8);
    expect(screen.getByText(a)).toBeInTheDocument();
    expect(screen.getByText(b)).toBeInTheDocument();
    expect(screen.queryByText(c)).toBeNull();
    expect(screen.queryByText(n)).toBeNull();
    await act(async () => {
      release();
    });
    await waitFor(() => expect(container.querySelectorAll("[data-pod-line]")).toHaveLength(12));
    expect(screen.getByText(n)).toBeInTheDocument();
  });

  it("다른 run으로 바뀌면 받는 동안 앞 run의 선을 그리지 않는다", async () => {
    vi.mocked(getRunJenniferPods).mockImplementation(async (_r, d) => podsOf(d));
    let release: () => void = () => {};
    vi.mocked(postRunJenniferPodSeries).mockImplementation((r, d, names) =>
      r === "R2"
        ? new Promise<JenniferPodSeries>((res) => {
            release = () => res(seriesOf(d, names));
          })
        : Promise.resolve(seriesOf(d, names)),
    );
    const { container, rerender } = render(cards([{ runId: "R1" }]));
    await waitFor(() => expect(container.querySelectorAll("[data-pod-line]")).toHaveLength(12));
    rerender(cards([{ runId: "R2" }]));
    await waitFor(() =>
      expect(postRunJenniferPodSeries).toHaveBeenCalledWith(
        "R2",
        1001,
        sorted([nm(1001, 3), nm(1001, 1), nm(1001, 2)]),
        expect.anything(),
      ),
    );
    await flush();
    expect(container.querySelectorAll("[data-pod-line]")).toHaveLength(0);
    await act(async () => {
      release();
    });
    await waitFor(() => expect(container.querySelectorAll("[data-pod-line]")).toHaveLength(12));
  });

  it("collecting이면 부르지 않는다", async () => {
    wire();
    render(cards([{ collecting: true }]));
    await flush();
    expect(getRunJenniferPods).not.toHaveBeenCalled();
    expect(postRunJenniferPodSeries).not.toHaveBeenCalled();
  });

  it("목록을 펼치면 요약을 부르고 제목에 수가 붙는다", async () => {
    wire();
    const user = userEvent.setup();
    const { unmount } = render(cards([{ hot: "off" }]));
    await user.click(screen.getByText(T.podList));
    expect(await screen.findByText(T.podListCountMax("24", "23"))).toBeInTheDocument();
    expect(screen.getByText(T.podCountNote)).toBeInTheDocument();
    unmount();

    client = new QueryClient();
    vi.mocked(getRunJenniferPods).mockImplementation(async (_r, d) =>
      podsOf(d, { pods: podsOf(d).pods.slice(0, 23) }),
    );
    render(cards([{ hot: "off" }]));
    await user.click(screen.getByText(T.podList));
    expect(await screen.findByText(T.podListCount("23"))).toBeInTheDocument();
    expect(screen.queryByText(T.podCountNote)).toBeNull();
  });

  it("행을 누르면 그 pod의 선으로 바뀌고, 해제하면 튀는 pod로 돌아온다", async () => {
    wire();
    const user = userEvent.setup();
    render(cards());
    await waitFor(() => expect(postRunJenniferPodSeries).toHaveBeenCalledTimes(1));
    await user.click(screen.getByText(T.podList, { exact: false }));
    const target = nm(1001, 15);
    await user.click(await screen.findByRole("row", { name: new RegExp(target) }));
    await waitFor(() => {
      const last = vi.mocked(postRunJenniferPodSeries).mock.calls.at(-1);
      expect(last?.[2]).toEqual([target]);
    });
    const clear = await screen.findByRole("button", { name: T.podClearPicked });
    await user.click(clear);
    await waitFor(() =>
      expect(screen.getByRole("row", { name: new RegExp(nm(1001, 3)) })).toHaveAttribute(
        "aria-selected",
        "true",
      ),
    );
    expect(screen.getByRole("row", { name: new RegExp(target) })).toHaveAttribute(
      "aria-selected",
      "false",
    );
    expect(screen.queryByRole("button", { name: T.podClearPicked })).toBeNull();
  });

  it("stale_series_not_drawn — 응답에 없는 이름의 선은 그리지 않는다", async () => {
    vi.mocked(getRunJenniferPods).mockImplementation(async (_r, d) => podsOf(d));
    vi.mocked(postRunJenniferPodSeries).mockImplementation(async (_r, d) =>
      seriesOf(d, ["other-pod-zzzzz"]),
    );
    const { container } = render(cards());
    await waitFor(() => expect(postRunJenniferPodSeries).toHaveBeenCalled());
    await flush();
    expect(container.querySelectorAll("[data-pod-line]")).toHaveLength(0);
  });

  it("pod 이름이 __proto__·constructor여도 카드가 그려지고, 응답에 없는 이름은 그리지 않는다", async () => {
    const proto = "__proto__";
    const ctor = "constructor";
    const third = nm(1001, 3);
    vi.mocked(getRunJenniferPods).mockImplementation(async (_r, d) =>
      podsOf(d, { top: { proc_cpu: [proto, ctor, third], heap_used: [], proc_memory: [] } }),
    );
    // 선 응답은 실제 와이어처럼 글자를 스키마로 읽는다. constructor는 응답에 없다.
    vi.mocked(postRunJenniferPodSeries).mockImplementation(async (_r, d, names) =>
      JenniferPodSeriesSchema.parse(
        JSON.parse(
          JSON.stringify(
            seriesOf(
              d,
              names.filter((n) => n !== ctor),
            ),
          ),
        ),
      ),
    );
    const { container } = render(cards());
    await waitFor(() => expect(container.querySelectorAll("[data-pod-line]")).toHaveLength(8));
    expect(postRunJenniferPodSeries).toHaveBeenCalledWith(
      "R1",
      1001,
      sorted([proto, ctor, third]),
      expect.anything(),
    );
    for (const id of ["cpu", "heap", "mem", "rt"] as const) {
      expect(chart(container, T.metric[id]).querySelectorAll("[data-pod-line]")).toHaveLength(2);
    }
    expect(screen.getByText(proto)).toBeInTheDocument();
    expect(screen.queryByText(ctor)).toBeNull();
  });

  it("기준을 바꾸면 아직 보내지 않은 옛 선 호출은 나가지 않는다", async () => {
    let release: (v: JenniferPodSeries) => void = () => {};
    let held = true;
    vi.mocked(getRunJenniferPods).mockImplementation(async (_r, d) => podsOf(d));
    vi.mocked(postRunJenniferPodSeries).mockImplementation((_r, d, names) => {
      if (held) {
        held = false;
        return new Promise<JenniferPodSeries>((res) => {
          release = res;
        });
      }
      return Promise.resolve(seriesOf(d, names));
    });
    const mk = (by: "cpu" | "heap") => (
      <QueryClientProvider client={client}>
        <PodQueueContext.Provider value={queue}>
          {[1001, 1002].map((id) => (
            <DomainCard
              key={id}
              runId="R1"
              collecting={false}
              hot="top3"
              by={by}
              domain={domain(id)}
              nodeCores={null}
              endMs={10000}
              stairBoundsMs={[]}
              metrics={ALL}
              hover={null}
              hoverMode="one"
              setHover={vi.fn()}
              baseline={undefined}
            />
          ))}
        </PodQueueContext.Provider>
      </QueryClientProvider>
    );
    const { rerender } = render(mk("cpu"));
    await waitFor(() => expect(getRunJenniferPods).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(postRunJenniferPodSeries).toHaveBeenCalledTimes(1));
    await flush();
    rerender(mk("heap"));
    await flush();
    await act(async () => {
      release(seriesOf(1001, []));
    });
    const heap2 = sorted([nm(1002, 10), nm(1002, 11), nm(1002, 9)]);
    await waitFor(() => {
      const names = vi.mocked(postRunJenniferPodSeries).mock.calls.map((c) => c[2]);
      expect(names).toContainEqual(heap2);
    });
    const cpu2 = new Set([nm(1002, 3), nm(1002, 1), nm(1002, 2)]);
    const sent = vi
      .mocked(postRunJenniferPodSeries)
      .mock.calls.filter((c) => c[1] === 1002 && c[2].some((n) => cpu2.has(n)));
    expect(sent).toHaveLength(0);
  });

  it("실패하면 안내와 다시 시도, 누르면 다시 부른다", async () => {
    vi.mocked(getRunJenniferPods).mockImplementation(async (_r, d) => podsOf(d));
    vi.mocked(postRunJenniferPodSeries)
      .mockRejectedValueOnce(new Error("boom"))
      .mockImplementation(async (_r, d, names) => seriesOf(d, names));
    const user = userEvent.setup();
    const { container } = render(cards());
    expect(await screen.findByText(T.podsFailed)).toBeInTheDocument();
    expect(container.querySelectorAll("[data-pod-line]")).toHaveLength(0);
    await user.click(screen.getByRole("button", { name: T.podsRetry }));
    await waitFor(() => expect(container.querySelectorAll("[data-pod-line]")).toHaveLength(12));
    expect(screen.queryByText(T.podsFailed)).toBeNull();
    expect(postRunJenniferPodSeries).toHaveBeenCalledTimes(2);
  });

  it("truncated면 목록 위에 안내", async () => {
    vi.mocked(getRunJenniferPods).mockImplementation(async (_r, d) =>
      podsOf(d, { truncated: true }),
    );
    vi.mocked(postRunJenniferPodSeries).mockImplementation(async (_r, d, n) => seriesOf(d, n));
    const user = userEvent.setup();
    render(cards([{ hot: "off" }]));
    await user.click(screen.getByText(T.podList));
    expect(await screen.findByText(T.podsTruncated)).toBeInTheDocument();
  });

  it("범례 순서는 목업과 같다 — 평균·띠, pod 이름, requests·limits, 직접 고른 pod 해제", async () => {
    wire();
    const user = userEvent.setup();
    const { container } = render(
      cards([{ baseline: { mem_request_mb: 1000, mem_limit_mb: 2048 } }]),
    );
    await waitFor(() => expect(container.querySelectorAll("[data-pod-line]")).toHaveLength(12));
    const at = (el: Element) => Array.from(el.parentElement!.children).indexOf(el);
    const item = (text: string) => screen.getByText(text).closest("div > span") as HTMLElement;
    const names = [nm(1001, 3), nm(1001, 1), nm(1001, 2)].map((n) =>
      screen.getByText(n).closest("div > span"),
    ) as HTMLElement[];
    const order = [item(T.legendMean), item(T.legendBand), ...names, item(T.legendBaseline)].map(
      at,
    );
    expect(order).toEqual([0, 1, 2, 3, 4, 5]);
    expect(screen.queryByRole("button", { name: T.podClearPicked })).toBeNull();
    await user.click(screen.getByText(T.podList, { exact: false }));
    await user.click(await screen.findByRole("row", { name: new RegExp(nm(1001, 15)) }));
    const clear = await screen.findByRole("button", { name: T.podClearPicked });
    expect(at(clear)).toBe(at(item(T.legendBaseline)) + 1);
  });

  it("쓰지 않는 요약·선의 실패 안내는 거두어진다", async () => {
    vi.mocked(getRunJenniferPods).mockRejectedValue(new Error("boom"));
    const { rerender } = render(cards());
    expect(await screen.findByText(T.podsFailed)).toBeInTheDocument();
    rerender(cards([{ hot: "off" }]));
    expect(screen.queryByText(T.podsFailed)).toBeNull();

    vi.mocked(getRunJenniferPods).mockImplementation(async (_r, d) => podsOf(d));
    vi.mocked(postRunJenniferPodSeries).mockRejectedValue(new Error("boom"));
    client = new QueryClient();
    queue = createPodQueue();
    const second = render(cards([{ domain: domain(2001) }]));
    expect(await screen.findByText(T.podsFailed)).toBeInTheDocument();
    second.rerender(cards([{ domain: domain(2001), hot: "off" }]));
    expect(screen.queryByText(T.podsFailed)).toBeNull();
  });
});
