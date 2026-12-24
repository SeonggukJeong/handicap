import { fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import type { Report } from "../../../../api/schemas";
import { mixReportFixture, type MixFixture } from "../../../../report/__tests__/mixFixture";
import { MixReportSection } from "../MixReportSection";

const BASE: Omit<Report, "run"> = {
  scenario_yaml: "",
  summary: {
    count: 350,
    errors: 6,
    rps: 17.5,
    duration_seconds: 20,
    mean_ms: 20,
    p50_ms: 10,
    p95_ms: 50,
    p99_ms: 90,
  },
  windows: [],
  steps: [],
  status_distribution: {},
  dropped: 0,
};

function show(f: MixFixture) {
  render(<MixReportSection report={{ ...BASE, ...f }} stepMeta={new Map()} scenario={null} />);
  return userEvent.setup();
}

/** 요청 `n`개. 뒤 번호일수록 목표가 크다 — 자기 색(칩)은 뒤의 7개가 갖는다. */
function many(n: number): MixFixture {
  const f = mixReportFixture();
  const [row] = f.request_mix.rows;
  f.request_mix.points.forEach((p) => {
    p.targets = Array.from({ length: n }, () => 10);
  });
  f.request_mix.rows = Array.from({ length: n }, (_, k) => ({
    ...row,
    row: { steps: [{ id: `s${k}`, name: `요청${k}` }] },
    target: 200 + k,
  }));
  for (const g of f.request_mix.segments) {
    g.rows = Array.from({ length: n }, () => ({ ...g.rows[0] }));
  }
  return f;
}

const views = () => within(screen.getByRole("group", { name: "그림 보기" }));
const viewButton = (name: string) => views().getByRole("button", { name });
const charts = () => screen.getAllByRole("img").map((s) => s.getAttribute("aria-label"));
const resultTable = () => screen.getByRole("table", { name: "요청별·구간별 결과" });
const nameInTable = (name: RegExp) =>
  within(within(resultTable()).getByRole("rowheader", { name })).getByRole("button");
/** 작은 그림 위의 이름 단추. */
const nameOnChart = (name: string) => screen.getByTitle(`${name} 크게 보기`);
const slider = () => screen.getByRole("slider", { name: "볼 시각" });
const HINT = "세로 눈금은 요청마다 다릅니다. 이름을 누르면 크게 봅니다.";

describe("MixSmallCharts", () => {
  it("switches_between_views", async () => {
    const user = show(mixReportFixture());
    expect(views().getAllByRole("button")).toHaveLength(2);
    expect(viewButton("하나씩 크게")).toHaveAttribute("aria-pressed", "true");
    expect(viewButton("모두 작게")).toHaveAttribute("aria-pressed", "false");
    await user.click(screen.getByRole("button", { name: "목록 조회" }));
    fireEvent.change(slider(), { target: { value: "15" } });
    await user.click(screen.getByRole("checkbox"));

    await user.click(viewButton("모두 작게"));
    expect(viewButton("모두 작게")).toHaveAttribute("aria-pressed", "true");
    expect(viewButton("모두 작게")).toHaveFocus();
    expect(charts()).toEqual(["목록 조회 목표와 실제", "구매하기 목표와 실제"]);
    expect(screen.queryByRole("button", { name: "목록 조회" })).toHaveAttribute(
      "title",
      "목록 조회 크게 보기",
    );
    expect(screen.queryByRole("slider")).toBeNull();
    expect(screen.queryByRole("checkbox")).toBeNull();
    expect(screen.queryByTestId("mix-readout")).toBeNull();
    expect(screen.getByText(HINT)).toBeInTheDocument();
    expect(within(resultTable()).queryByRole("button", { pressed: true })).toBeNull();

    await user.click(viewButton("하나씩 크게"));
    expect(charts()).toEqual(["목록 조회 목표와 실제"]);
    expect(slider()).toHaveValue("15");
    expect(screen.getByRole("checkbox")).not.toBeChecked();
    expect(screen.queryByText(HINT)).toBeNull();
  });

  it("name_opens_big", async () => {
    const user = show(many(12));
    await user.click(viewButton("모두 작게"));
    await user.click(nameOnChart("요청9"));
    expect(viewButton("하나씩 크게")).toHaveAttribute("aria-pressed", "true");
    expect(charts()).toEqual(["요청9 목표와 실제"]);
    expect(screen.getByRole("button", { name: "요청9" })).toHaveFocus();

    // 칩이 없는 요청이면 선택 칸에.
    await user.click(viewButton("모두 작게"));
    await user.click(nameOnChart("요청2"));
    expect(charts()).toEqual(["요청2 목표와 실제"]);
    expect(screen.getByRole("combobox", { name: "그 밖의 요청" })).toHaveFocus();
  });

  it("twelve_first", async () => {
    const user = show(many(14));
    await user.click(viewButton("모두 작게"));
    const of = (from: number) =>
      Array.from({ length: 14 - from }, (_, i) => `요청${from + i} 목표와 실제`);
    expect(charts()).toEqual(of(2));
    await user.click(screen.getByRole("button", { name: "나머지 2개도 그리기" }));
    expect(charts()).toEqual(of(0));
    expect(screen.queryByRole("button", { name: /개도 그리기$/ })).toBeNull();
    expect(nameOnChart("요청0")).toHaveFocus();
    // 보기를 바꿔도 편 것은 그대로.
    await user.click(viewButton("하나씩 크게"));
    await user.click(viewButton("모두 작게"));
    expect(charts()).toHaveLength(14);
  });

  it("small_view_from_the_table", async () => {
    const user = show(mixReportFixture());
    await user.click(viewButton("모두 작게"));
    await user.click(nameInTable(/목록 조회/));
    expect(viewButton("하나씩 크게")).toHaveAttribute("aria-pressed", "true");
    expect(charts()).toEqual(["목록 조회 목표와 실제"]);
    expect(nameInTable(/목록 조회/)).toHaveAttribute("aria-pressed", "true");
    // 작은 그림이 걷히면 표가 화면 밖으로 밀리므로 열린 그림의 칩으로 간다.
    expect(screen.getByRole("button", { name: "목록 조회" })).toHaveFocus();
    // 큰 보기에서 표를 누를 때는 초점이 표에 남는다.
    await user.click(nameInTable(/구매하기/));
    expect(charts()).toEqual(["구매하기 목표와 실제"]);
    expect(nameInTable(/구매하기/)).toHaveFocus();
  });
});
