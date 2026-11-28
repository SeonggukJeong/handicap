import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
  act,
  fireEvent,
  render as rtlRender,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { StrictMode, type ReactElement } from "react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi, type MockInstance } from "vitest";
import { useRunJennifer } from "../../../../api/hooks";
import {
  getRunJenniferPods,
  postRunJenniferPodSeries,
  type JenniferDomainSeries,
  type RunJennifer,
} from "../../../../api/jennifer";
import { ko } from "../../../../i18n/ko";
import * as curve from "../../../../jennifer/report/curve";
import { JenniferReportSection } from "../JenniferReportSection";
import { C } from "../tokens";

const cardRenders = vi.hoisted(() => ({ count: 0 }));

vi.mock("../DomainCard", async (importOriginal) => {
  const real = await importOriginal<typeof import("../DomainCard")>();
  return {
    ...real,
    DomainCard: (p: Parameters<typeof real.DomainCard>[0]) => {
      cardRenders.count++;
      return real.DomainCard(p);
    },
  };
});

vi.mock("../../../../api/hooks", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../../../api/hooks")>()),
  useRunJennifer: vi.fn(),
}));

vi.mock("../../../../api/jennifer", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../../../api/jennifer")>()),
  getRunJenniferPods: vi.fn(),
  postRunJenniferPodSeries: vi.fn(),
}));

vi.mock("../../../../jennifer/report/curve", async (importOriginal) => {
  const real = await importOriginal<typeof import("../../../../jennifer/report/curve")>();
  return { ...real, linePath: vi.fn(real.linePath), bandPath: vi.fn(real.bandPath) };
});

if (typeof window.PointerEvent === "undefined") {
  class PointerEventPolyfill extends MouseEvent {}
  (window as unknown as { PointerEvent: unknown }).PointerEvent = PointerEventPolyfill;
  (globalThis as unknown as { PointerEvent: unknown }).PointerEvent = PointerEventPolyfill;
}

function render(ui: ReactElement) {
  const client = new QueryClient();
  return rtlRender(<QueryClientProvider client={client}>{ui}</QueryClientProvider>);
}

const KEY = "handicap:report:jennifer-view:v1";
const T = ko.jennifer.report;

let rectSpy: MockInstance<() => DOMRect>;

beforeEach(() => {
  window.localStorage.clear();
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

function domain(over: Partial<JenniferDomainSeries> = {}): JenniferDomainSeries {
  return {
    connection_id: 1,
    domain_id: 1001,
    name: "로그인",
    t_ms: [0, 5000, 10000],
    ok: [true, true, true],
    lag_seconds: 5,
    pod_count: 3,
    metrics: {
      tps: { sum: [10, 20, 30] },
      concurrent_user: { sum: [2, 3, 4] },
      proc_cpu: { mean: [0.1, 0.12, 0.11], lo: [0.05, 0.1, 0.1], hi: [0.12, 0.127, 0.12] },
      heap_used: { mean: [1100, 1110, 1120], lo: [1000, 1000, 1000], hi: [1130, 1133, 1131] },
      proc_memory: { mean: [2200, 2210, 2220], lo: [2100, 2100, 2100], hi: [2300, 2300, 2300] },
      response_time: { mean: [12.5, 14, 13], lo: [10, 11, 10], hi: [20, 22, 21] },
    },
    ...over,
  };
}

function data(over: Partial<RunJennifer> = {}): RunJennifer {
  return {
    collecting: false,
    note: null,
    snapshot: {
      connection_id: 1,
      connection_name: "Jennifer",
      poll_seconds: 5,
      node_cores: null,
      mode: "selected",
      workers_local: true,
      baselines: {},
    },
    timing: {
      polls: 3,
      failed: 3,
      skipped: 1,
      elapsed_ms: { min: 1237, median: 1500, max: 1855 },
    },
    t0_ms: 1795000000000,
    end_ms: 10000,
    load: {
      t_ms: [0, 1000, 2000, 3000, 4000, 5000, 6000, 7000, 8000, 9000, 10000],
      rps: [100, 110, 120, 125, 128, 130, 131, 129, 127, 126, 120],
    },
    stair_bounds_ms: [],
    clock_note: false,
    domains: [
      domain(),
      domain({ domain_id: 1002, name: "배당률 조회", pod_count: 2, lag_seconds: null }),
    ],
    ...over,
  };
}

function mockHook(d: RunJennifer | null | undefined, extra: Record<string, unknown> = {}) {
  vi.mocked(useRunJennifer).mockReturnValue({
    data: d,
    isError: false,
    ...extra,
  } as unknown as ReturnType<typeof useRunJennifer>);
}

function openPrefs(over: Record<string, unknown> = {}) {
  window.localStorage.setItem(KEY, JSON.stringify({ open: true, ...over }));
}

function section(): HTMLElement {
  return screen.getByRole("region", { name: "Jennifer 지표" });
}

function card(name: string): HTMLElement {
  return screen.getByRole("region", { name });
}

function timingLine(): HTMLElement {
  return screen.getByText(
    (_, el) => el?.tagName === "P" && el.textContent?.startsWith(T.timingLead) === true,
  );
}

describe("JenniferReportSection", () => {
  it("renders nothing for 404", () => {
    mockHook(null);
    const { container } = render(<JenniferReportSection runId="R1" />);
    expect(container).toBeEmptyDOMElement();
  });

  it("renders nothing while loading", () => {
    mockHook(undefined);
    const { container } = render(<JenniferReportSection runId="R1" />);
    expect(container).toBeEmptyDOMElement();
  });

  it("load error alert", () => {
    mockHook(undefined, { isError: true });
    render(<JenniferReportSection runId="R1" />);
    expect(screen.getByRole("alert")).toHaveTextContent("Jennifer 지표를 불러오지 못했습니다");
  });

  it("note only when snapshot is null", () => {
    mockHook({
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
    });
    render(<JenniferReportSection runId="R1" />);
    const s = section();
    expect(within(s).getByRole("heading", { name: "Jennifer 지표" })).toBeInTheDocument();
    expect(within(s).getByRole("note")).toHaveTextContent(
      "Jennifer 연결이 등록되어 있지 않아 수집하지 않았습니다",
    );
    expect(within(s).queryByRole("button")).toBeNull();
    expect(within(s).queryByRole("img")).toBeNull();
  });

  it("collapsed by default with summary", () => {
    mockHook(data());
    render(<JenniferReportSection runId="R1" />);
    expect(
      screen.getByText("도메인 2개 · pod 5개 · 갱신 주기 5초 · 실패 3회 · 건너뜀 1회"),
    ).toBeInTheDocument();
    const btn = screen.getByRole("button", { name: "Jennifer 지표 펼치기" });
    expect(btn).toHaveAttribute("aria-expanded", "false");
    expect(btn).not.toHaveAttribute("aria-controls");
    expect(screen.queryByRole("img")).toBeNull();
    expect(screen.queryByText(T.loadTitle)).toBeNull();
    expect(
      screen.queryByText((_, el) => el?.textContent?.startsWith(T.timingLead) === true),
    ).toBeNull();
  });

  it("expands and remembers", async () => {
    const user = userEvent.setup();
    mockHook(data());
    const { unmount } = render(<JenniferReportSection runId="R1" />);
    await user.click(screen.getByRole("button", { name: "Jennifer 지표 펼치기" }));
    const btn = screen.getByRole("button", { name: "Jennifer 지표 접기" });
    expect(btn).toHaveAttribute("aria-expanded", "true");
    const body = document.getElementById(btn.getAttribute("aria-controls") ?? "");
    expect(body).not.toBeNull();
    expect(within(body as HTMLElement).getAllByRole("img").length).toBeGreaterThan(0);
    expect(window.localStorage.getItem(KEY)).toContain('"open":true');
    unmount();
    render(<JenniferReportSection runId="R1" />);
    expect(screen.getByRole("button", { name: "Jennifer 지표 접기" })).toHaveAttribute(
      "aria-expanded",
      "true",
    );
    expect(screen.getAllByRole("img").length).toBeGreaterThan(0);
  });

  it("timing line literal", () => {
    openPrefs();
    mockHook(data());
    const { unmount } = render(<JenniferReportSection runId="R1" />);
    const p = timingLine();
    expect(p.textContent).toBe(
      "값의 시각 = handicap이 받은 시각 · 갱신 주기 5초 · 요청 걸린 시간 중앙 1,500 ms(최소 1,237 ~ 최대 1,855) · 실패 3회 · 건너뜀 1회",
    );
    expect(Array.from(p.querySelectorAll("b")).map((b) => b.textContent)).toEqual([
      "5초",
      "1,500 ms",
      "3회",
      "1회",
    ]);
    unmount();
    mockHook(data({ timing: { polls: 3, failed: 3, skipped: 1, elapsed_ms: null } }));
    render(<JenniferReportSection runId="R1" />);
    expect(timingLine().textContent).toBe(
      "값의 시각 = handicap이 받은 시각 · 갱신 주기 5초 · 요청 걸린 시간 – · 실패 3회 · 건너뜀 1회",
    );
  });

  it("lag chips", () => {
    openPrefs();
    mockHook(data());
    render(<JenniferReportSection runId="R1" />);
    expect(within(card("로그인")).getByText("지연 추정 5초")).toBeInTheDocument();
    expect(within(card("배당률 조회")).getByText("지연 추정 불가")).toBeInTheDocument();
    expect(within(card("로그인")).queryByText("지연 추정 불가")).toBeNull();
    expect(screen.getByText(T.lagHint)).toBeInTheDocument();
  });

  it("clock note only when flagged", () => {
    openPrefs();
    mockHook(data({ clock_note: true }));
    const { unmount } = render(<JenniferReportSection runId="R1" />);
    expect(
      screen.getByText("부하기 PC와 컨트롤러 PC의 시계 차이가 포함됩니다"),
    ).toBeInTheDocument();
    unmount();
    mockHook(data({ clock_note: false }));
    render(<JenniferReportSection runId="R1" />);
    expect(screen.queryByText("부하기 PC와 컨트롤러 PC의 시계 차이가 포함됩니다")).toBeNull();
  });

  it("metric toggles", async () => {
    const user = userEvent.setup();
    openPrefs();
    mockHook(data());
    render(<JenniferReportSection runId="R1" />);
    for (const name of ["로그인", "배당률 조회"]) {
      expect(
        within(card(name))
          .getAllByRole("img")
          .map((el) => el.getAttribute("aria-label")),
      ).toEqual(["TPS", "CPU", "힙 사용", "메모리"]);
    }
    await user.click(screen.getByRole("button", { name: "응답 시간", pressed: false }));
    expect(within(card("로그인")).getAllByRole("img")).toHaveLength(5);
    expect(screen.getByRole("button", { name: "응답 시간" })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
    await user.click(screen.getByRole("button", { name: "TPS", pressed: true }));
    expect(within(card("로그인")).queryByRole("img", { name: "TPS" })).toBeNull();
    expect(within(card("로그인")).getAllByRole("img")).toHaveLength(4);
    const saved = JSON.parse(window.localStorage.getItem(KEY) ?? "{}") as {
      metrics: Record<string, boolean>;
    };
    expect(saved.metrics).toEqual({
      tps: false,
      cpu: true,
      heap: true,
      mem: true,
      rt: true,
      users: false,
    });
  });

  it("cpu unit follows node_cores", () => {
    openPrefs();
    const base = data();
    mockHook({ ...base, snapshot: { ...base.snapshot!, node_cores: 8 } });
    const { unmount } = render(<JenniferReportSection runId="R1" />);
    expect(
      within(card("로그인")).getByText("m · pod별 · 노드 8코어 기준 환산(추정)"),
    ).toBeInTheDocument();
    // 0.127 × 8 × 10 = 10.16 → 정수
    expect(within(card("로그인")).getByText("10 m")).toBeInTheDocument();
    unmount();
    mockHook(data());
    render(<JenniferReportSection runId="R1" />);
    expect(within(card("로그인")).getByText("노드 대비 % · pod별")).toBeInTheDocument();
    expect(within(card("로그인")).getByText("0.13%")).toBeInTheDocument();
    expect(within(card("로그인")).getByText("1,133 MB")).toBeInTheDocument();
  });

  it("domain name fallback", () => {
    openPrefs();
    mockHook(data({ domains: [domain({ name: null, domain_id: 10000, pod_count: 2 })] }));
    render(<JenniferReportSection runId="R1" />);
    const c = card("도메인 10000");
    const h = within(c).getByRole("heading", { level: 4, name: "도메인 10000" });
    expect(h.nextElementSibling?.textContent).toBe("pod 2개");
    expect((c.textContent ?? "").split("도메인 10000")).toHaveLength(2);
  });

  it("named domain shows id and pods beside the title", () => {
    openPrefs();
    mockHook(data());
    render(<JenniferReportSection runId="R1" />);
    const h = within(card("로그인")).getByRole("heading", { level: 4, name: "로그인" });
    expect(h.nextElementSibling?.textContent).toBe("도메인 1001 · pod 3개");
  });

  it("no samples", () => {
    openPrefs();
    mockHook(
      data({
        note: "run이 수집을 시작하기 전에 끝나 모은 값이 없습니다",
        timing: { polls: 0, failed: 0, skipped: 0, elapsed_ms: null },
        t0_ms: null,
        end_ms: null,
        load: null,
        stair_bounds_ms: [],
        domains: [],
      }),
    );
    render(<JenniferReportSection runId="R1" />);
    expect(timingLine().textContent).toBe(
      "값의 시각 = handicap이 받은 시각 · 갱신 주기 5초 · 요청 걸린 시간 – · 실패 0회 · 건너뜀 0회",
    );
    expect(within(section()).getByRole("note")).toHaveTextContent(
      "run이 수집을 시작하기 전에 끝나 모은 값이 없습니다",
    );
    expect(screen.queryByRole("img")).toBeNull();
    expect(screen.queryByText(T.metricsLabel)).toBeNull();
    expect(screen.queryByText(T.lagHint)).toBeNull();
    expect(screen.queryByText(T.loadTitle)).toBeNull();
  });

  it("stops at the note when there are no domains, even with a start time", () => {
    openPrefs();
    mockHook(
      data({
        note: "모은 값이 없습니다",
        timing: { polls: 0, failed: 0, skipped: 0, elapsed_ms: null },
        domains: [],
      }),
    );
    render(<JenniferReportSection runId="R1" />);
    expect(timingLine().textContent).toContain(T.timingLead);
    expect(within(section()).getByRole("note")).toHaveTextContent("모은 값이 없습니다");
    expect(screen.queryByRole("img")).toBeNull();
    expect(screen.queryByText(T.metricsLabel)).toBeNull();
    expect(screen.queryByText(T.lagHint)).toBeNull();
    expect(screen.queryByText(T.loadTitle)).toBeNull();
  });

  it("stops at the note when there is no start time, even with a domain", () => {
    openPrefs();
    mockHook(
      data({
        note: "모은 값이 없습니다",
        t0_ms: null,
        domains: [domain()],
      }),
    );
    render(<JenniferReportSection runId="R1" />);
    expect(timingLine().textContent).toContain(T.timingLead);
    expect(within(section()).getByRole("note")).toHaveTextContent("모은 값이 없습니다");
    expect(screen.queryByRole("img")).toBeNull();
    expect(screen.queryByText(T.metricsLabel)).toBeNull();
    expect(screen.queryByText(T.lagHint)).toBeNull();
    expect(screen.queryByText(T.loadTitle)).toBeNull();
  });

  it("chart titles are level-5 headings under the card's level-4 heading", () => {
    openPrefs();
    mockHook(data());
    render(<JenniferReportSection runId="R1" />);
    for (const name of ["로그인", "배당률 조회"]) {
      const c = card(name);
      expect(within(c).getAllByRole("heading", { level: 5 })).toHaveLength(4);
      expect(within(c).queryAllByRole("heading", { level: 3 })).toHaveLength(0);
    }
  });

  it("focus outline colour comes from the accent token", () => {
    openPrefs();
    mockHook(data());
    render(<JenniferReportSection runId="R1" />);
    expect(section().style.getPropertyValue("--jn-focus")).toBe(C.accent);
    const btn = screen.getByRole("button", { name: "Jennifer 지표 접기" });
    expect(btn.className).toContain("focus-visible:outline-[color:var(--jn-focus)]");
    expect(btn.className).not.toContain("#4f46e5");
  });

  it("hover clock uses a load sample inside the drawn range", () => {
    openPrefs();
    mockHook(
      data({
        load: { t_ms: [-4000, 5000, 12000], rps: [1, 2, 3] },
      }),
    );
    render(<JenniferReportSection runId="R1" />);
    const svgs = Array.from(section().querySelectorAll("svg"));
    fireEvent.pointerMove(svgs[0], { clientX: 40 });
    expect(screen.getByText("시각 0분 05초 · 요청 2/초")).toBeInTheDocument();
  });

  it("an identical pointer move does not render the cards again", () => {
    openPrefs();
    mockHook(data());
    render(<JenniferReportSection runId="R1" />);
    const svgs = Array.from(section().querySelectorAll("svg"));
    fireEvent.pointerMove(svgs[1], { clientX: 196 });
    const after = cardRenders.count;
    fireEvent.pointerMove(svgs[1], { clientX: 196 });
    expect(cardRenders.count).toBe(after);
    fireEvent.pointerMove(svgs[1], { clientX: 217.84 });
    expect(cardRenders.count).toBeGreaterThan(after);
    fireEvent.pointerMove(svgs[0], { clientX: 196 });
    const afterLoad = cardRenders.count;
    fireEvent.pointerMove(svgs[0], { clientX: 196 });
    expect(cardRenders.count).toBe(afterLoad);
  });

  it("two preference updates in one tick both apply", () => {
    openPrefs();
    mockHook(data());
    render(<JenniferReportSection runId="R1" />);
    const rt = screen.getByRole("button", { name: "응답 시간", pressed: false });
    const tps = screen.getByRole("button", { name: "TPS", pressed: true });
    act(() => {
      rt.click();
      tps.click();
    });
    const saved = JSON.parse(window.localStorage.getItem(KEY) ?? "{}") as {
      metrics: Record<string, boolean>;
    };
    expect(saved.metrics.rt).toBe(true);
    expect(saved.metrics.tps).toBe(false);
  });

  it("collecting status", () => {
    openPrefs();
    mockHook(data({ collecting: true }));
    render(<JenniferReportSection runId="R1" />);
    expect(screen.getByRole("status")).toHaveTextContent("수집을 마무리하는 중입니다…");
  });

  it("hover syncs every chart", () => {
    openPrefs();
    mockHook(data({ stair_bounds_ms: [0, 4000] }));
    render(<JenniferReportSection runId="R1" />);
    const s = section();
    expect(screen.getByText(T.hoverIdle)).toBeInTheDocument();
    const svgs = Array.from(s.querySelectorAll("svg"));
    // 부하 1 + 도메인 2 × 4
    expect(svgs).toHaveLength(9);
    fireEvent.pointerMove(svgs[1], { clientX: 196 });
    for (const svg of svgs) expect(svg.querySelectorAll("[data-crosshair]")).toHaveLength(1);
    expect(screen.getByText("시각 0분 05초 · 2단 · 요청 130/초")).toBeInTheDocument();
    expect(screen.queryByText(T.hoverIdle)).toBeNull();
    fireEvent.pointerLeave(svgs[1]);
    expect(s.querySelectorAll("[data-crosshair]")).toHaveLength(0);
    expect(screen.getByText(T.hoverIdle)).toBeInTheDocument();
  });

  it("hover clock shows the nearest load second's own time", () => {
    openPrefs();
    mockHook(data());
    render(<JenniferReportSection runId="R1" />);
    const svgs = Array.from(section().querySelectorAll("svg"));
    // 360 폭 그래프에서 clientX 217.84 → (217.84 - 40) / 312 × 10000 = 5700 ms → 가장 가까운 초 6000
    fireEvent.pointerMove(svgs[1], { clientX: 217.84 });
    expect(screen.getByText("시각 0분 06초 · 요청 131/초")).toBeInTheDocument();
  });

  it("hover modes", async () => {
    const user = userEvent.setup();
    openPrefs();
    mockHook(data());
    render(<JenniferReportSection runId="R1" />);
    const s = section();
    const svgs = () => Array.from(s.querySelectorAll("svg"));

    await user.click(screen.getByRole("button", { name: "모든 그래프 아래 한 줄로" }));
    fireEvent.pointerMove(svgs()[1], { clientX: 196 });
    expect(screen.queryAllByRole("tooltip")).toHaveLength(0);
    expect(s.querySelectorAll("[data-chart-values]")).toHaveLength(svgs().length);
    for (const v of s.querySelectorAll("[data-chart-values]")) expect(v.textContent).not.toBe("");

    await user.click(screen.getByRole("button", { name: "모든 그래프에 상자로" }));
    fireEvent.pointerMove(svgs()[1], { clientX: 196 });
    expect(screen.getAllByRole("tooltip")).toHaveLength(svgs().length);

    await user.click(screen.getByRole("button", { name: "올린 그래프만" }));
    expect(screen.getByRole("button", { name: "올린 그래프만" })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
    fireEvent.pointerMove(svgs()[2], { clientX: 196 });
    const tips = screen.getAllByRole("tooltip");
    expect(tips).toHaveLength(1);
    expect(svgs()[2].parentElement?.contains(tips[0])).toBe(true);
    const saved = JSON.parse(window.localStorage.getItem(KEY) ?? "{}") as { hover: string };
    expect(saved.hover).toBe("one");
  });

  it("a successful slot without a value is not called a failed collection", async () => {
    const user = userEvent.setup();
    openPrefs({ hover: "line" });
    const n3 = [null, null, null];
    mockHook(
      data({
        domains: [
          domain({
            ok: [true, true, true],
            metrics: { ...domain().metrics, response_time: { mean: n3, lo: n3, hi: n3 } },
          }),
        ],
      }),
    );
    render(<JenniferReportSection runId="R1" />);
    await user.click(screen.getByRole("button", { name: "응답 시간", pressed: false }));
    const s = section();
    fireEvent.pointerMove(s.querySelectorAll("svg")[1], { clientX: 196 });
    const rt = within(card("로그인")).getByRole("img", { name: "응답 시간" }).parentElement;
    expect(rt?.querySelector("[data-chart-values]")).toHaveTextContent(T.noValue);
    expect(s.textContent).not.toContain("수집 실패");
  });

  it("response time value is labelled as a weighted mean", async () => {
    const user = userEvent.setup();
    openPrefs({ hover: "box" });
    mockHook(data());
    render(<JenniferReportSection runId="R1" />);
    await user.click(screen.getByRole("button", { name: "응답 시간", pressed: false }));
    fireEvent.pointerMove(section().querySelectorAll("svg")[1], { clientX: 196 });
    const c = card("로그인");
    const tipOf = (name: string) =>
      within(within(c).getByRole("img", { name }).parentElement as HTMLElement).getByRole(
        "tooltip",
      );
    expect(tipOf("응답 시간")).toHaveTextContent("가중 평균");
    expect(tipOf("응답 시간")).not.toHaveTextContent("pod 평균");
    expect(tipOf("힙 사용")).toHaveTextContent("pod 평균");
    // 카드 아래 범례는 그대로
    expect(
      within(c)
        .getAllByText(T.legendMean)
        .filter((el) => el.closest('[role="tooltip"]') === null),
    ).toHaveLength(1);
  });

  it("does not write the view preferences on mount", () => {
    mockHook(data());
    render(<JenniferReportSection runId="R1" />);
    expect(window.localStorage.getItem(KEY)).toBeNull();
  });

  it("summary numbers without values show a dash", () => {
    openPrefs();
    const n3 = [null, null, null];
    const nb = { mean: n3, lo: n3, hi: n3 };
    mockHook(
      data({
        domains: [
          domain({
            metrics: {
              ...domain().metrics,
              tps: { sum: n3 },
              proc_cpu: nb,
              heap_used: nb,
              proc_memory: nb,
            },
          }),
        ],
      }),
    );
    render(<JenniferReportSection runId="R1" />);
    const bs = Array.from(card("로그인").querySelectorAll("b")).map((b) => b.textContent);
    expect(bs).toEqual(["–", "–", "–", "–"]);
  });

  it("text wraps between words and controls keep their labels on one line", () => {
    openPrefs();
    mockHook(data({ clock_note: true, note: "일부 표본이 비었습니다" }));
    render(<JenniferReportSection runId="R1" />);
    const s = section();
    // 도메인 카드의 pod 목록(`<details>`)도 group 역할이라 단추 묶음만 가린다.
    const segs = within(s)
      .getAllByRole("group")
      .filter((el) => el.tagName !== "DETAILS");
    for (const g of segs) {
      expect(g.style.flexWrap).toBe("wrap");
      for (const b of within(g).getAllByRole("button")) expect(b.style.whiteSpace).toBe("nowrap");
    }
    expect(segs).toHaveLength(4);
    const c = card("로그인");
    const h4 = within(c).getByRole("heading", { level: 4, name: "로그인" });
    const kpiRow = within(c).getByText(T.kpiTps).parentElement as HTMLElement;
    const textBlocks: HTMLElement[] = [
      screen.getByText("도메인 2개 · pod 5개 · 갱신 주기 5초 · 실패 3회 · 건너뜀 1회"),
      timingLine(),
      screen.getByText(T.lagHint),
      within(s).getByRole("note"),
      screen.getByText(T.hoverIdle),
      h4.parentElement as HTMLElement,
      h4.nextElementSibling as HTMLElement,
      kpiRow,
    ];
    for (const el of textBlocks) {
      expect(el.style.wordBreak).toBe("keep-all");
      expect(el.style.overflowWrap).toBe("anywhere");
    }
  });

  it("hover does not redraw the static layers", () => {
    openPrefs();
    mockHook(data());
    render(<JenniferReportSection runId="R1" />);
    const linePath = vi.mocked(curve.linePath);
    const before = linePath.mock.calls.length;
    expect(before).toBeGreaterThan(0);
    const svgs = Array.from(section().querySelectorAll("svg"));
    fireEvent.pointerMove(svgs[1], { clientX: 120 });
    fireEvent.pointerMove(svgs[3], { clientX: 250 });
    expect(linePath.mock.calls.length).toBe(before);
  });

  it("조작 줄에 튀는 pod·기준 단추가 있고 고르면 저장된다", async () => {
    const user = userEvent.setup();
    openPrefs();
    mockHook(data());
    render(<JenniferReportSection runId="R1" />);
    const hot = within(screen.getByRole("group", { name: T.hotLabel }));
    const by = within(screen.getByRole("group", { name: T.byLabel }));
    expect(hot.getByRole("button", { name: T.hotModes.top3 })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
    expect(by.getByRole("button", { name: T.byModes.cpu })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByText(T.pickHint)).toBeInTheDocument();
    await user.click(hot.getByRole("button", { name: T.hotModes.off }));
    await user.click(by.getByRole("button", { name: T.byModes.heap }));
    const saved = JSON.parse(window.localStorage.getItem(KEY) ?? "{}");
    expect(saved.hot).toBe("off");
    expect(saved.by).toBe("heap");
    expect(hot.getByRole("button", { name: T.hotModes.off })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
  });

  it("pod 호출은 한 번에 하나만 나간다", async () => {
    let inflight = 0;
    let peak = 0;
    let calls = 0;
    const track = async <R,>(make: () => R): Promise<R> => {
      calls++;
      inflight++;
      peak = Math.max(peak, inflight);
      await new Promise((r) => setTimeout(r, 5));
      inflight--;
      return make();
    };
    vi.mocked(getRunJenniferPods).mockImplementation((_r, d) =>
      track(() => ({
        domain_id: d,
        slots: 1,
        truncated: false,
        pods: [],
        top: { proc_cpu: [`sample-pod-${d}`], heap_used: [], proc_memory: [] },
      })),
    );
    vi.mocked(postRunJenniferPodSeries).mockImplementation((_r, d) =>
      track(() => ({ domain_id: d, slots: 1, series: [] })),
    );
    openPrefs();
    mockHook(
      data({
        domains: [
          domain({ domain_id: 1001 }),
          domain({ domain_id: 1002 }),
          domain({ domain_id: 1003 }),
        ],
      }),
    );
    render(<JenniferReportSection runId="R1" />);
    await waitFor(() => expect(calls).toBe(6));
    await waitFor(() => expect(inflight).toBe(0));
    expect(peak).toBe(1);
  });

  const podOf = (name: string) => ({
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
  });
  const podsFor = (d: number) => ({
    domain_id: d,
    slots: 2,
    truncated: false,
    pods: [podOf(`sample-pod-${d}-aaaaa`), podOf(`sample-pod-${d}-bbbbb`)],
    top: { proc_cpu: [`sample-pod-${d}-aaaaa`], heap_used: [], proc_memory: [] },
  });
  const threeDomains = () =>
    data({
      domains: [
        domain({ domain_id: 1001 }),
        domain({ domain_id: 1002 }),
        domain({ domain_id: 1003 }),
      ],
    });

  it("pod 목록의 표 모양은 카드가 여럿이어도 한 번만 깐다", async () => {
    const user = userEvent.setup();
    vi.mocked(getRunJenniferPods).mockImplementation(async (_r, d) => podsFor(d));
    openPrefs({ hot: "off" });
    mockHook(threeDomains());
    render(<JenniferReportSection runId="R1" />);
    for (const t of screen.getAllByText(T.podList)) await user.click(t);
    await waitFor(() => expect(document.querySelectorAll("tbody tr")).toHaveLength(6));
    const styles = Array.from(document.querySelectorAll("style")).filter((el) =>
      el.textContent?.includes(".jpl-tbl"),
    );
    expect(styles).toHaveLength(1);
  });

  it("올린 시각이 바뀌어도 펼친 pod 목록의 행을 다시 그리지 않는다", async () => {
    const user = userEvent.setup();
    vi.mocked(getRunJenniferPods).mockImplementation(async (_r, d) => podsFor(d));
    openPrefs({ hot: "off" });
    mockHook(data());
    render(<JenniferReportSection runId="R1" />);
    await user.click(screen.getAllByText(T.podList)[0]);
    await waitFor(() => expect(document.querySelectorAll("tbody tr")).toHaveLength(2));
    const linePath = vi.mocked(curve.linePath);
    const before = linePath.mock.calls.length;
    const svgs = Array.from(section().querySelectorAll("svg"));
    fireEvent.pointerMove(svgs[1], { clientX: 120 });
    expect(screen.queryByText(T.hoverIdle)).toBeNull();
    expect(linePath.mock.calls.length).toBe(before);
  });

  it("pod 선이 그려진 채로 올려도 정적 층을 다시 그리지 않는다", async () => {
    vi.mocked(getRunJenniferPods).mockImplementation(async (_r, d) => podsFor(d));
    vi.mocked(postRunJenniferPodSeries).mockImplementation(async (_r, d, names) => ({
      domain_id: d,
      slots: 3,
      series: names.map((name) => ({
        name,
        proc_cpu: [0.1, 0.2, 0.1],
        heap_used: [1000, 1010, 1020],
        proc_memory: [1100, 1200, 1300],
        response_time: [11, 12, 13],
      })),
    }));
    openPrefs();
    mockHook(data());
    render(<JenniferReportSection runId="R1" />);
    await waitFor(() =>
      expect(section().querySelectorAll("[data-pod-line]").length).toBeGreaterThan(0),
    );
    const linePath = vi.mocked(curve.linePath);
    const before = linePath.mock.calls.length;
    const svgs = Array.from(section().querySelectorAll("svg"));
    fireEvent.pointerMove(svgs[1], { clientX: 120 });
    fireEvent.pointerMove(svgs[3], { clientX: 250 });
    expect(screen.queryByText(T.hoverIdle)).toBeNull();
    expect(linePath.mock.calls.length).toBe(before);
  });

  it("다른 run으로 바뀌면 직접 고른 pod와 펼친 pod 목록이 남지 않는다", async () => {
    const user = userEvent.setup();
    vi.mocked(getRunJenniferPods).mockImplementation(async (_r, d) => podsFor(d));
    vi.mocked(postRunJenniferPodSeries).mockImplementation(async (_r, d, names) => ({
      domain_id: d,
      slots: 3,
      series: names.map((name) => ({
        name,
        proc_cpu: [0.1, 0.2, 0.1],
        heap_used: [1000, 1010, 1020],
        proc_memory: [1100, 1200, 1300],
        response_time: [11, 12, 13],
      })),
    }));
    openPrefs();
    mockHook(data());
    const client = new QueryClient();
    const at = (runId: string) => (
      <QueryClientProvider client={client}>
        <JenniferReportSection runId={runId} />
      </QueryClientProvider>
    );
    const { rerender } = rtlRender(at("R1"));
    await user.click(screen.getAllByText(/^pod 목록/, { selector: "summary" })[0]);
    await user.click(await screen.findByRole("row", { name: /sample-pod-1001-bbbbb/ }));
    expect(await screen.findByRole("button", { name: T.podClearPicked })).toBeInTheDocument();
    expect(document.querySelectorAll("tbody tr")).toHaveLength(2);
    rerender(at("R2"));
    expect(screen.queryByRole("button", { name: T.podClearPicked })).toBeNull();
    expect(document.querySelectorAll("tbody tr")).toHaveLength(0);
  });

  it("펼친 카드의 요약 호출은 기다리는 다른 카드보다 앞으로 간다", async () => {
    const user = userEvent.setup();
    const held: { d: number; release: () => void }[] = [];
    vi.mocked(getRunJenniferPods).mockImplementation(
      (_r, d) =>
        new Promise((res) => {
          held.push({ d, release: () => res(podsFor(d)) });
        }),
    );
    vi.mocked(postRunJenniferPodSeries).mockImplementation(async (_r, d) => ({
      domain_id: d,
      slots: 1,
      series: [],
    }));
    openPrefs();
    mockHook(threeDomains());
    render(<JenniferReportSection runId="R1" />);
    await waitFor(() => expect(held).toHaveLength(1));
    expect(held[0].d).toBe(1001);
    await user.click(screen.getAllByText(T.podList)[2]);
    await act(async () => {
      held[0].release();
    });
    await waitFor(() => expect(held).toHaveLength(2));
    expect(held[1].d).toBe(1003);
  });

  it("StrictMode처럼 마운트가 되풀이돼도 펼친 카드의 요약 호출이 앞으로 간다", async () => {
    const user = userEvent.setup();
    const held: { d: number; release: () => void }[] = [];
    vi.mocked(getRunJenniferPods).mockImplementation(
      (_r, d) =>
        new Promise((res) => {
          held.push({ d, release: () => res(podsFor(d)) });
        }),
    );
    vi.mocked(postRunJenniferPodSeries).mockImplementation(async (_r, d) => ({
      domain_id: d,
      slots: 1,
      series: [],
    }));
    openPrefs();
    mockHook(threeDomains());
    render(
      <StrictMode>
        <JenniferReportSection runId="R1" />
      </StrictMode>,
    );
    await waitFor(() => expect(held.length).toBeGreaterThan(0));
    await user.click(screen.getAllByText(T.podList)[2]);
    const first = held.length;
    // StrictMode가 끊은 첫 시도가 줄을 쥐고 있다 — 그것을 풀어야 다음 차례가 나간다.
    const running = held.find((h) => h.d === 1001)!;
    await act(async () => {
      running.release();
    });
    await waitFor(() => expect(held.length).toBeGreaterThan(first));
    const next = held.slice(first).map((h) => h.d);
    expect(next[0]).toBe(1003);
  });
});
