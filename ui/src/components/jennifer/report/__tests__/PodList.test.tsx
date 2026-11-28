import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { Baseline, JenniferPod } from "../../../../api/jennifer";
import { PodList, PodListStyle } from "../PodList";

function pod(name: string, over: Partial<JenniferPod> = {}): JenniferPod {
  return {
    name,
    cpu_max: 10,
    cpu_avg: 5,
    heap_max: 300,
    mem_max: 700,
    tps_avg: 12.5,
    first_ms: 0,
    last_ms: 600_000,
    appeared: false,
    gone: false,
    cpu_spark: [1, 2, null, 4],
    ...over,
  };
}

function many(n: number): JenniferPod[] {
  return Array.from({ length: n }, (_, i) =>
    pod(`pod-${String(i).padStart(4, "0")}`, { cpu_max: n - i }),
  );
}

type Props = Parameters<typeof PodList>[0];
function setup(over: Partial<Props> = {}) {
  const onPick = vi.fn();
  const props: Props = {
    pods: [pod("pod-a", { cpu_max: 5 }), pod("pod-b", { cpu_max: 30 }), pod("pod-c")],
    truncated: false,
    shown: [],
    onPick,
    nodeCores: null,
    baseline: undefined,
    ...over,
  };
  const utils = render(<PodList {...props} />);
  return { onPick, ...utils };
}

function bodyRows(): HTMLElement[] {
  const tbody = document.querySelector("tbody");
  return tbody ? Array.from(tbody.querySelectorAll("tr")) : [];
}
function firstName(): string {
  return within(bodyRows()[0]).getAllByRole("cell")[0].textContent ?? "";
}
function th(label: string): HTMLElement {
  return screen.getByRole("columnheader", { name: new RegExp(label) });
}

describe("PodList", () => {
  it("처음엔 최고 CPU 내림차순", () => {
    setup();
    expect(firstName()).toBe("pod-b");
    expect(th("최고 CPU")).toHaveAttribute("aria-sort", "descending");
    expect(th("최고 CPU").textContent).toBe("최고 CPU ▼");
  });

  it("머리 칸을 누르면 정렬되고 다시 누르면 뒤집힌다 — Enter로도", async () => {
    const user = userEvent.setup();
    setup();
    await user.click(th("pod 이름"));
    expect(firstName()).toBe("pod-a");
    expect(th("pod 이름")).toHaveAttribute("aria-sort", "ascending");
    expect(th("pod 이름").textContent).toBe("pod 이름 ▲");
    await user.click(th("pod 이름"));
    expect(firstName()).toBe("pod-c");
    th("평균 CPU").focus();
    await user.keyboard("{Enter}");
    expect(th("평균 CPU")).toHaveAttribute("aria-sort", "descending");
    expect(th("최고 CPU")).not.toHaveAttribute("aria-sort");
    th("최고 힙").focus();
    await user.keyboard(" ");
    expect(th("최고 힙")).toHaveAttribute("aria-sort", "descending");
  });

  it("행을 누르거나 Enter·Space면 onPick", async () => {
    const user = userEvent.setup();
    const { onPick } = setup();
    await user.click(bodyRows()[0]);
    expect(onPick).toHaveBeenLastCalledWith("pod-b");
    bodyRows()[1].focus();
    await user.keyboard("{Enter}");
    expect(onPick).toHaveBeenCalledTimes(2);
    await user.keyboard(" ");
    expect(onPick).toHaveBeenCalledTimes(3);
  });

  it("그려진 pod는 색 견본과 aria-selected", () => {
    setup({ shown: [{ name: "pod-a", slot: 1 }] });
    const rows = bodyRows();
    const a = rows.find((r) => r.textContent?.startsWith("pod-a"))!;
    expect(a).toHaveAttribute("aria-selected", "true");
    const sw = a.querySelector("td span") as HTMLElement;
    expect(sw.style.background).toBe("rgb(244, 114, 48)");
    const b = rows.find((r) => r.textContent?.startsWith("pod-b"))!;
    expect(b).toHaveAttribute("aria-selected", "false");
    expect(b.querySelector("td span")).toBeNull();
  });

  it("50개 이하면 찾기 칸·더 보기가 없다", () => {
    setup({ pods: many(50) });
    expect(bodyRows()).toHaveLength(50);
    expect(screen.queryByRole("searchbox")).toBeNull();
    expect(screen.queryByRole("button", { name: /더 보기/ })).toBeNull();
  });

  it("51개면 50행 + 「1개 더 보기」, 누르면 51행", async () => {
    const user = userEvent.setup();
    setup({ pods: many(51) });
    expect(bodyRows()).toHaveLength(50);
    expect(screen.getByText("51개 가운데 50개 보는 중")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "1개 더 보기" }));
    expect(bodyRows()).toHaveLength(51);
    expect(screen.queryByRole("button", { name: /더 보기/ })).toBeNull();
  });

  it("120개면 「50개 더 보기」 → 100행 → 「20개 더 보기」", async () => {
    const user = userEvent.setup();
    setup({ pods: many(120) });
    expect(bodyRows()).toHaveLength(50);
    await user.click(screen.getByRole("button", { name: "50개 더 보기" }));
    expect(bodyRows()).toHaveLength(100);
    expect(screen.getByRole("button", { name: "20개 더 보기" })).toBeInTheDocument();
  });

  it("찾으면 걸린 것만, 「k개 찾음 · N개 가운데 n개 보는 중」", async () => {
    const user = userEvent.setup();
    setup({ pods: many(120) });
    await user.type(screen.getByRole("searchbox", { name: "pod 이름으로 찾기" }), "pod-001");
    expect(bodyRows()).toHaveLength(10);
    const line = screen.getByText(/개 찾음/);
    expect(line.textContent).toBe("10개 찾음 · 10개 가운데 10개 보는 중");
    expect(line.textContent).toContain("10");
  });

  it("찾은 것이 없으면 안내 한 행", async () => {
    const user = userEvent.setup();
    setup({ pods: many(60) });
    await user.type(screen.getByRole("searchbox"), "zzz");
    expect(bodyRows()).toHaveLength(1);
    expect(bodyRows()[0].textContent).toBe("이 이름이 들어간 pod가 없습니다");
  });

  it("정렬·찾기를 바꾸면 다시 50개부터", async () => {
    const user = userEvent.setup();
    setup({ pods: many(120) });
    await user.click(screen.getByRole("button", { name: "50개 더 보기" }));
    expect(bodyRows()).toHaveLength(100);
    await user.click(th("평균 CPU"));
    expect(bodyRows()).toHaveLength(50);
    await user.click(screen.getByRole("button", { name: "50개 더 보기" }));
    await user.type(screen.getByRole("searchbox"), "pod-0");
    expect(bodyRows()).toHaveLength(50);
    expect(screen.getByText(/120개 찾음/)).toBeInTheDocument();
  });

  it("비고 — 나타남·사라짐·둘 다", () => {
    setup({
      pods: [
        pod("pod-a", { appeared: true, first_ms: 370_000 }),
        pod("pod-b", { gone: true, last_ms: 125_000 }),
        pod("pod-c", { appeared: true, first_ms: 60_000, gone: true, last_ms: 540_000 }),
        pod("pod-d"),
      ],
    });
    const note = (n: string) => {
      const r = bodyRows().find((x) => x.textContent?.startsWith(n))!;
      const cells = within(r).getAllByRole("cell");
      return cells[cells.length - 1].textContent;
    };
    expect(note("pod-a")).toBe("6분 10초에 나타남");
    expect(note("pod-b")).toBe("2분 05초에 사라짐");
    expect(note("pod-c")).toBe("1분 00초에 나타남, 9분 00초에 사라짐");
    expect(note("pod-d")).toBe("");
  });

  it("limits가 있으면 최고 CPU·최고 메모리 칸에 %", () => {
    const baseline: Baseline = { cpu_limit_m: 2000, mem_limit_mb: 1000 };
    const pods = [pod("pod-a", { cpu_max: 21.0125, mem_max: 700 })];
    const { unmount } = setup({ pods, nodeCores: 8, baseline });
    const cells = within(bodyRows()[0]).getAllByRole("cell");
    expect(cells[1].textContent).toBe("1,681 m · 84%");
    expect(cells[4].textContent).toBe("700 MB · 70%");
    unmount();
    setup({ pods, nodeCores: null, baseline });
    const c2 = within(bodyRows()[0]).getAllByRole("cell");
    expect(c2[1].textContent).toBe("21.0%");
    expect(c2[4].textContent).toBe("700 MB · 70%");
  });

  it("null 통계는 –", () => {
    setup({
      pods: [
        pod("pod-a", {
          cpu_max: null,
          cpu_avg: null,
          heap_max: null,
          mem_max: null,
          tps_avg: null,
        }),
      ],
      nodeCores: 8,
      baseline: { cpu_limit_m: 2000 },
    });
    const cells = within(bodyRows()[0]).getAllByRole("cell");
    expect(cells.slice(1, 6).map((c) => c.textContent)).toEqual(["–", "–", "–", "–", "–"]);
  });

  it("CPU 흐름 선은 숨김 SVG", () => {
    setup();
    const svg = bodyRows()[0].querySelector("svg") as SVGElement;
    expect(svg).toHaveAttribute("aria-hidden", "true");
    expect(svg).toHaveAttribute("width", "80");
    expect(svg.querySelector("path")?.getAttribute("d")).toMatch(/^M/);
  });

  it("CPU 흐름에서 홀로 남은 칸은 점으로, 이웃이 있으면 점이 없다", () => {
    const { unmount } = setup({ pods: [pod("pod-a", { cpu_spark: [null, 0.3, null] })] });
    const svg = () => bodyRows()[0].querySelector("svg") as SVGElement;
    expect(svg().querySelectorAll("[data-spark-lone-point]")).toHaveLength(1);
    unmount();
    setup({ pods: [pod("pod-a", { cpu_spark: [0.1, 0.2] })] });
    expect(svg().querySelectorAll("[data-spark-lone-point]")).toHaveLength(0);
  });

  it("truncated면 안내가 보인다", () => {
    const { unmount } = setup({ truncated: true });
    expect(
      screen.getByText("일부 pod는 목록에 없습니다(pod가 10,000개를 넘거나 이름이 너무 깁니다)"),
    ).toBeInTheDocument();
    unmount();
    setup({ truncated: false });
    expect(screen.queryByText(/일부 pod는 목록에 없습니다/)).toBeNull();
  });

  it("표 아래 안내와 키보드 스크롤 상자", () => {
    setup();
    expect(
      screen.getByText(
        "머리 칸을 누르면 정렬됩니다. 행을 누르면 그 pod의 선이 위 그래프에 겹쳐집니다.",
      ),
    ).toBeInTheDocument();
    const box = document.querySelector("table")!.parentElement!;
    expect(box).toHaveAttribute("tabindex", "0");
    expect(box).toHaveAttribute("aria-label", "pod 목록");
  });

  it("찾기 칸은 친 글자를 그대로 두고, 거를 때만 앞뒤 빈칸을 뺀다", async () => {
    const user = userEvent.setup();
    setup({ pods: many(60) });
    const input = screen.getByRole("searchbox");
    await user.type(input, "a b");
    expect(input).toHaveValue("a b");
    await user.clear(input);
    await user.type(input, "  pod-005");
    expect(input).toHaveValue("  pod-005");
    expect(screen.getByText("10개 찾음 · 10개 가운데 10개 보는 중")).toBeInTheDocument();
    await user.clear(input);
    await user.type(input, "  ");
    expect(input).toHaveValue("  ");
    expect(screen.getByText("60개 가운데 50개 보는 중")).toBeInTheDocument();
  });

  it("표 글자색은 토큰 --fg(#1b1e2b)다 — 페이지에서 물려받지 않는다", () => {
    render(
      <>
        <PodListStyle />
        <PodList
          pods={[pod("pod-a")]}
          truncated={false}
          shown={[]}
          onPick={vi.fn()}
          nodeCores={null}
          baseline={undefined}
        />
      </>,
    );
    const td = document.querySelector("tbody td") as HTMLElement;
    expect(getComputedStyle(td).color).toBe("rgb(27, 30, 43)");
  });
});
