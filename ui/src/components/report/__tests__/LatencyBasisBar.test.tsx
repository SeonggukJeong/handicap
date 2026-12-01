import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { Report } from "../../../api/schemas";
import { ko } from "../../../i18n/ko";
import { LatencyBasisBar } from "../LatencyBasisBar";

const win = { t_unix_s: 1, count: 5 } as unknown as Report["windows"][number];
const t = ko.latencyBasis;

function bar(over: Partial<Pick<Report, "latency_basis" | "windows">>) {
  return render(<LatencyBasisBar report={{ windows: [win], ...over }} />);
}

describe("LatencyBasisBar", () => {
  it("본문 기준: 이름 칸이 강조색이고 본문 안내가 보인다", () => {
    const stat = {
      min_us: 1,
      mean_us: 2,
      max_us: 3,
      stdev_us: 0,
      p50_us: 2,
      p90_us: 3,
      p95_us: 3,
      p99_us: 3,
      capped: false,
      count: 1,
    };
    bar({
      latency_basis: { selected: "body", steps: [{ step_id: "s1", header: stat, body: stat }] },
    });
    expect(screen.getByText(t.title)).toBeInTheDocument();
    const name = screen.getByText(t.name.body);
    expect(name).toHaveClass("bg-accent-50", "text-accent-800", "rounded-full");
    expect(screen.getByText(t.reportHint.body)).toBeInTheDocument();
  });

  it("헤더 기준: 중립색이고 헤더 안내가 보인다", () => {
    bar({ latency_basis: { selected: "header" } });
    expect(screen.getByText(t.name.header)).toHaveClass("bg-slate-100");
    expect(screen.getByText(t.reportHint.header)).toBeInTheDocument();
  });

  it("블록이 없는 옛 run은 헤더까지와 같은 글", () => {
    bar({});
    expect(screen.getByText(t.name.header)).toHaveClass("bg-slate-100");
    expect(screen.getByText(t.reportHint.header)).toBeInTheDocument();
  });

  it("steps 없는 블록도 표지가 있다", () => {
    bar({ latency_basis: { selected: "body" } });
    expect(screen.getByText(t.name.body)).toHaveClass("bg-accent-50");
    expect(screen.getByText(t.reportHint.body)).toBeInTheDocument();
  });

  it("windows가 비면 아무것도 그리지 않는다", () => {
    const { container } = bar({ windows: [], latency_basis: { selected: "body" } });
    expect(container).toBeEmptyDOMElement();
  });

  it("이름 칸은 단추가 아니다", () => {
    bar({ latency_basis: { selected: "body" } });
    expect(screen.queryByRole("button", { name: /본문 다 받을 때까지/ })).not.toBeInTheDocument();
  });
});
