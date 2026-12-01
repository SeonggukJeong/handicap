import { fireEvent, render, screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { BasisStats, LatencyBasisBlock } from "../../../api/schemas";
import { ko } from "../../../i18n/ko";
import { LatencyBasisCompare } from "../LatencyBasisCompare";

const t = ko.latencyBasis;

function stats(p50: number, p95 = p50 * 2): BasisStats {
  return {
    min_us: 1,
    mean_us: p50,
    max_us: p95,
    stdev_us: 0,
    p50_us: p50,
    p90_us: p95,
    p95_us: p95,
    p99_us: p95,
    capped: false,
    count: 3,
  };
}

const meta = new Map([["s1", { id: "s1", name: "로그인", method: "GET", url: "/x" }]]);

function block(over: Partial<LatencyBasisBlock> = {}): LatencyBasisBlock {
  return {
    selected: "body",
    steps: [{ step_id: "s1", header: stats(500_000, 800_000), body: stats(1_000_000, 2_000_000) }],
    ...over,
  };
}

function view(b: LatencyBasisBlock | undefined, sample: "passed" | "failed" | "all" = "passed") {
  return render(
    <LatencyBasisCompare
      block={b}
      reportSteps={(b?.steps ?? []).map((s) => ({ step_id: s.step_id }))}
      stepMeta={meta}
      sample={sample}
    />,
  );
}

function open() {
  fireEvent.click(screen.getByRole("button", { name: new RegExp(t.compareTitle) }));
}

describe("LatencyBasisCompare", () => {
  it("(a) 블록·steps가 없거나 비면 절이 없다", () => {
    for (const b of [undefined, { selected: "body" as const }, block({ steps: [] })]) {
      const { unmount } = view(b);
      expect(screen.queryByRole("region", { name: t.compareTitle })).toBeNull();
      unmount();
    }
  });

  it("(b) 기본 접힘", () => {
    view(block());
    expect(screen.getByRole("button", { name: new RegExp(t.compareTitle) })).toHaveAttribute(
      "aria-expanded",
      "false",
    );
    expect(screen.queryByRole("radiogroup")).toBeNull();
    expect(screen.queryByText("로그인")).toBeNull();
  });

  it("(c) 펼치면 이름·주소·줄 이름·값", () => {
    view(block());
    open();
    expect(screen.getByText("로그인")).toBeInTheDocument();
    expect(screen.getByText("GET /x")).toBeInTheDocument();
    expect(screen.getAllByText(t.short.header).length).toBeGreaterThan(0);
    expect(screen.getByText(t.short.body)).toBeInTheDocument();
    expect(screen.getByText("500 ms")).toBeInTheDocument();
    expect(screen.getByText("1000 ms")).toBeInTheDocument();
  });

  it("(d) 기준 쪽 채움이 강조색, 범례에 이 run의 기준", () => {
    const { container, unmount } = view(block({ selected: "body" }));
    open();
    const fills = container.querySelectorAll<HTMLElement>("[style*='width']");
    expect(fills).toHaveLength(2);
    expect(fills[0]).toHaveClass("bg-slate-400");
    expect(fills[1]).toHaveClass("bg-accent-600");
    expect(screen.getByText(t.legendSelected(t.name.body))).toBeInTheDocument();
    unmount();

    const h = view(block({ selected: "header" }));
    open();
    const fills2 = h.container.querySelectorAll<HTMLElement>("[style*='width']");
    expect(fills2[0]).toHaveClass("bg-accent-600");
    expect(fills2[1]).toHaveClass("bg-slate-400");
    expect(screen.getByText(t.legendSelected(t.name.header))).toBeInTheDocument();
  });

  it("(e) p95를 누르면 p95 값", () => {
    view(block());
    open();
    fireEvent.click(screen.getByRole("radio", { name: "p95" }));
    expect(screen.getByText("800 ms")).toBeInTheDocument();
    expect(screen.getByText("2000 ms")).toBeInTheDocument();
  });

  it("(f) 한쪽 null이면 값 없음·채움 없음·안내", () => {
    const b = block({ steps: [{ step_id: "s1", header: null, body: stats(1_000_000) }] });
    const { container } = view(b);
    open();
    expect(screen.getByText(t.noValue)).toBeInTheDocument();
    expect(container.querySelectorAll("[style*='width']")).toHaveLength(1);
    expect(screen.getByText(t.noValueNote)).toBeInTheDocument();
  });

  it("(f2) null이 없으면 안내 없음", () => {
    view(block());
    open();
    expect(screen.queryByText(t.noValueNote)).toBeNull();
  });

  it("(g) 실패한 요청 표본이면 끝 줄에 그 이름", () => {
    view(block(), "failed");
    open();
    expect(screen.getByText(t.sameScope(ko.report.sample.failed))).toBeInTheDocument();
  });

  it("(h) 스텝 50개: 이름 50개, 넘침 방지 클래스", () => {
    const steps = Array.from({ length: 50 }, (_, i) => ({
      step_id: `step-${i}`,
      header: stats(1000),
      body: stats(2000),
    }));
    const { container } = view(block({ steps }));
    open();
    const names = screen.getAllByText(/^step-\d+$/);
    expect(names).toHaveLength(50);
    expect(names[0]).toHaveClass("[overflow-wrap:anywhere]", "min-w-0", "text-sm");
    expect(
      container.querySelector(".grid-cols-\\[minmax\\(120px\\,1\\.1fr\\)_minmax\\(0\\,3fr\\)\\]"),
    ).not.toBeNull();
  });

  it("(i) 채움 폭은 값/최대", () => {
    const b = block({ steps: [{ step_id: "s1", header: stats(500), body: stats(1000) }] });
    const { container } = view(b);
    open();
    const fills = container.querySelectorAll<HTMLElement>("[style*='width']");
    expect(fills[0]).toHaveStyle({ width: "50%" });
    expect(fills[1]).toHaveStyle({ width: "100%" });
  });

  it("절은 흰 카드 바탕이다", () => {
    view(block());
    expect(screen.getByRole("region", { name: t.compareTitle })).toHaveClass("bg-white");
  });

  it("머리 단추의 aria-controls가 펼친 본문의 id를 가리킨다", () => {
    view(block());
    open();
    const btn = screen.getByRole("button", { name: new RegExp(t.compareTitle) });
    const id = btn.getAttribute("aria-controls");
    expect(id).toBeTruthy();
    expect(document.getElementById(id!)).toContainElement(screen.getByText("로그인"));
  });

  it("접힌 머리 단추에는 aria-controls가 없다(없는 요소를 가리키지 않는다)", () => {
    view(block());
    const btn = screen.getByRole("button", { name: new RegExp(t.compareTitle) });
    expect(btn).not.toHaveAttribute("aria-controls");
  });

  it("접힌 머리에는 절 이름이 있고 region으로 잡힌다", () => {
    view(block());
    const region = screen.getByRole("region", { name: t.compareTitle });
    expect(within(region).getByRole("button")).toBeInTheDocument();
  });
});
