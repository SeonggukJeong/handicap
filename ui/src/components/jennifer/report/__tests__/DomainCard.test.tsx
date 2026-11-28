import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, within } from "@testing-library/react";
import type { ComponentProps } from "react";
import { afterEach, beforeEach, describe, expect, it, vi, type MockInstance } from "vitest";
import {
  getRunJenniferPods,
  postRunJenniferPodSeries,
  type Baseline,
  type JenniferDomainSeries,
} from "../../../../api/jennifer";
import { ko } from "../../../../i18n/ko";
import * as podCalc from "../../../../jennifer/report/podCalc";
import { DomainCard } from "../DomainCard";
import { C } from "../tokens";

vi.mock("../../../../api/jennifer", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../../../api/jennifer")>()),
  getRunJenniferPods: vi.fn(),
  postRunJenniferPodSeries: vi.fn(),
}));

vi.mock("../../../../jennifer/report/podCalc", async (importOriginal) => {
  const real = await importOriginal<typeof import("../../../../jennifer/report/podCalc")>();
  return { ...real, refLabelBelow: vi.fn(real.refLabelBelow) };
});

const T = ko.jennifer.report;

let rectSpy: MockInstance<() => DOMRect>;

const client = new QueryClient();

beforeEach(() => {
  vi.mocked(getRunJenniferPods)
    .mockReset()
    .mockImplementation(() => new Promise(() => {}));
  vi.mocked(postRunJenniferPodSeries)
    .mockReset()
    .mockImplementation(() => new Promise(() => {}));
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

// 코어 8 → CPU 비율 × 80 = 밀리코어. 0.2101 × 80 = 16.8, 21.0125 × 80 = 1,681.
function domain(): JenniferDomainSeries {
  return {
    connection_id: 1,
    domain_id: 1001,
    name: "sample-api",
    t_ms: [0, 5000, 10000],
    ok: [true, true, true],
    lag_seconds: 5,
    pod_count: 3,
    metrics: {
      tps: { sum: [10, 20, 30] },
      concurrent_user: { sum: [2, 3, 4] },
      proc_cpu: { mean: [0.1, 0.12, 0.11], lo: [0.05, 0.1, 0.1], hi: [0.12, 21.0125, 0.2] },
      heap_used: { mean: [1100, 1110, 1120], lo: [1000, 1000, 1000], hi: [1130, 1133, 1131] },
      proc_memory: { mean: [1000, 1200, 1300], lo: [900, 1000, 1100], hi: [1200, 1441, 1400] },
      response_time: { mean: [12.5, 14, 13], lo: [10, 11, 10], hi: [20, 22, 21] },
    },
  };
}

const DOMAIN = domain();
const STAIRS: number[] = [];
const ALL = { tps: true, cpu: true, heap: true, mem: true, rt: true, users: true };
const NONE = { tps: false, cpu: false, heap: false, mem: false, rt: false, users: false };

const setHover = vi.fn();

function ui(over: Partial<ComponentProps<typeof DomainCard>> = {}) {
  return (
    <QueryClientProvider client={client}>
      <DomainCard
        runId="R1"
        collecting={false}
        hot="off"
        by="cpu"
        domain={DOMAIN}
        nodeCores={null}
        endMs={10000}
        stairBoundsMs={STAIRS}
        metrics={ALL}
        hover={null}
        hoverMode="one"
        setHover={setHover}
        baseline={undefined}
        {...over}
      />
    </QueryClientProvider>
  );
}

function chart(container: HTMLElement, title: string): HTMLElement {
  const svg = container.querySelector(`svg[aria-label="${title}"]`);
  if (!svg || !svg.parentElement) throw new Error(`no chart ${title}`);
  return svg.parentElement;
}

const kpi = (label: string) => screen.getByText(label).closest("span") as HTMLElement;

const FULL: Baseline = {
  cpu_request_m: 500,
  cpu_limit_m: 2000,
  mem_request_mb: 1024,
  mem_limit_mb: 2048,
};

describe("DomainCard baselines", () => {
  it("메모리 요약은 늘 보이고 limits가 있으면 %가 붙는다", () => {
    const { rerender } = render(ui({ baseline: { mem_limit_mb: 2048 } }));
    expect(within(kpi(T.kpiMem)).getByText("1,441 MB")).toBeInTheDocument();
    expect(kpi(T.kpiMem)).toHaveTextContent("(limits의 70%)");
    rerender(ui({ baseline: undefined }));
    expect(within(kpi(T.kpiMem)).getByText("1,441 MB")).toBeInTheDocument();
    expect(kpi(T.kpiMem).textContent).not.toContain("limits의");
  });

  it("CPU 요약 %는 밀리코어이고 cpu_limit_m이 있을 때만", () => {
    const { rerender } = render(ui({ nodeCores: 8, baseline: { cpu_limit_m: 2000 } }));
    expect(within(kpi(T.kpiCpu)).getByText("1,681 m")).toBeInTheDocument();
    expect(kpi(T.kpiCpu)).toHaveTextContent("(limits의 84%)");
    rerender(ui({ nodeCores: null, baseline: { cpu_limit_m: 2000 } }));
    expect(kpi(T.kpiCpu).textContent).not.toContain("limits의");
    rerender(ui({ nodeCores: 8, baseline: { mem_limit_mb: 2048 } }));
    expect(kpi(T.kpiCpu).textContent).not.toContain("limits의");
  });

  it("기준선이 있으면 그래프에 넘기고 범례에 적는다", () => {
    const { container } = render(ui({ nodeCores: 8, baseline: FULL }));
    expect(container.querySelectorAll("line[data-ref]")).toHaveLength(4);
    expect(chart(container, T.metric.mem).querySelectorAll("line[data-ref]")).toHaveLength(2);
    expect(chart(container, T.metric.cpu).querySelectorAll("line[data-ref]")).toHaveLength(2);
    expect(screen.getByText(T.legendBaseline)).toBeInTheDocument();
    expect(screen.queryByText(T.legendCpuBaselineNeedsCores)).toBeNull();
  });

  it("기준선이 없으면 범례 글도 없다", () => {
    const { container } = render(ui({ baseline: undefined }));
    expect(container.querySelectorAll("[data-ref]")).toHaveLength(0);
    expect(screen.queryByText(T.legendBaseline)).toBeNull();
    expect(screen.queryByText(T.legendCpuBaselineNeedsCores)).toBeNull();
  });

  it("코어 수가 없으면 CPU 기준선을 안 그리고 이유를 적는다", () => {
    const { container } = render(ui({ nodeCores: null, baseline: FULL }));
    expect(chart(container, T.metric.cpu).querySelectorAll("[data-ref]")).toHaveLength(0);
    expect(chart(container, T.metric.mem).querySelectorAll("line[data-ref]")).toHaveLength(2);
    expect(screen.getByText(T.legendCpuBaselineNeedsCores)).toBeInTheDocument();
  });

  it("CPU 기준선 이유 줄은 CPU 그래프를 켰을 때만 — requests·limits 범례와 같다", () => {
    const { rerender } = render(
      ui({ nodeCores: null, baseline: FULL, metrics: { ...NONE, tps: true, mem: true } }),
    );
    expect(screen.getByText(T.legendBaseline)).toBeInTheDocument();
    expect(screen.queryByText(T.legendCpuBaselineNeedsCores)).toBeNull();
    rerender(ui({ nodeCores: null, baseline: FULL, metrics: { ...NONE, tps: true } }));
    expect(screen.queryByText(T.legendCpuBaselineNeedsCores)).toBeNull();
    rerender(ui({ nodeCores: null, baseline: FULL, metrics: { ...NONE, cpu: true } }));
    expect(screen.getByText(T.legendCpuBaselineNeedsCores)).toBeInTheDocument();
  });

  it("범례 점선 견본은 requests·limits 색이다", () => {
    render(ui({ baseline: FULL }));
    const legend = screen.getByText(T.legendBaseline).closest("span") as HTMLElement;
    const dashes = Array.from(legend.querySelectorAll<HTMLElement>("[data-legend-dash]"));
    expect(dashes.map((d) => d.style.borderTopColor)).toEqual([
      "rgb(154, 98, 0)",
      "rgb(192, 54, 44)",
    ]);
    expect([C.rq, C.lm]).toEqual(["#9a6200", "#c0362c"]);
  });

  it("올린 시각이 바뀌어도 기준선 그림은 다시 만들어지지 않는다", () => {
    const refLabel = vi.mocked(podCalc.refLabelBelow);
    const { rerender } = render(ui({ baseline: FULL, hoverMode: "box" }));
    const calls = refLabel.mock.calls.length;
    expect(calls).toBeGreaterThan(0);
    rerender(ui({ baseline: FULL, hoverMode: "box", hover: { ms: 5000, chartId: "1:1001:mem" } }));
    rerender(ui({ baseline: FULL, hoverMode: "box", hover: { ms: 10000, chartId: "1:1001:mem" } }));
    expect(refLabel.mock.calls.length).toBe(calls);
  });
});
