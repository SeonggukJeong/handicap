import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Report } from "../../../../api/schemas";
import { mixReportFixture, type MixFixture } from "../../../../report/__tests__/mixFixture";
import { MixReportSection } from "../MixReportSection";

afterEach(() => vi.restoreAllMocks());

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
    vi.spyOn(window, "scrollBy").mockImplementation(() => {});
    const user = show(many(14));
    await user.click(viewButton("모두 작게"));
    const of = (from: number) =>
      Array.from({ length: 14 - from }, (_, i) => `요청${from + i} 목표와 실제`);
    expect(charts()).toEqual(of(2));
    await user.click(screen.getByRole("button", { name: "나머지 2개도 그리기" }));
    expect(charts()).toEqual(of(0));
    expect(screen.queryByRole("button", { name: /개도 그리기$/ })).toBeNull();
    // 새 그림 둘(요청0·1)이 모두 앞에 끼어들어 단추 위 그림 뒤에는 아무것도 없다.
    expect(nameOnChart("요청13")).toHaveFocus();
    // 보기를 바꿔도 편 것은 그대로.
    await user.click(viewButton("하나씩 크게"));
    await user.click(viewButton("모두 작게"));
    expect(charts()).toHaveLength(14);
  });

  it("drawing_the_rest_keeps_the_place", async () => {
    // 늘 보이던 12개(요청2–13) 앞에 둘이 끼어들어 마지막 그림이 700 → 1,100으로 밀린 배치.
    const top = (row: string | undefined) => {
      if (row !== "13") return 0;
      return document.querySelector('[data-row="0"]') === null ? 700 : 1_100;
    };
    vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (
      this: HTMLElement,
    ) {
      return { top: top(this.dataset.row), width: 0, height: 0 } as DOMRect;
    });
    const scrollBy = vi.spyOn(window, "scrollBy").mockImplementation(() => {});
    const focus = vi.spyOn(HTMLElement.prototype, "focus");
    const user = show(many(14));
    await user.click(viewButton("모두 작게"));
    const rest = screen.getByRole("button", { name: "나머지 2개도 그리기" });
    focus.mockClear();
    await user.click(rest);
    expect(scrollBy.mock.calls).toEqual([[0, 400]]);
    expect(nameOnChart("요청13")).toHaveFocus();
    // 초점을 옮기며 화면이 그 그림으로 따라가지 않는다.
    expect(focus.mock.calls[focus.mock.calls.length - 1]).toEqual([{ preventScroll: true }]);
  });

  it("drawing_the_rest_focuses_the_chart_after_the_last_one", async () => {
    vi.spyOn(window, "scrollBy").mockImplementation(() => {});
    // 목표가 가장 작은 요청0과 요청13이 처음에 빠져, 새 그림이 맨 앞과 맨 뒤에 하나씩 선다.
    const f = many(14);
    f.request_mix.rows[13].target = 1;
    const user = show(f);
    await user.click(viewButton("모두 작게"));
    expect(charts()[0]).toBe("요청1 목표와 실제");
    expect(charts()[11]).toBe("요청12 목표와 실제");
    await user.click(screen.getByRole("button", { name: "나머지 2개도 그리기" }));
    expect(charts()).toHaveLength(14);
    expect(nameOnChart("요청13")).toHaveFocus();
  });

  it("wide_bins_say_so", async () => {
    const note = /^실행이 길어/;
    const user = show(mixReportFixture());
    await user.click(viewButton("모두 작게"));
    expect(screen.queryByText(note)).toBeNull();
    cleanup();

    const long = mixReportFixture();
    long.request_mix.length_seconds = 1_200;
    long.request_mix.points.forEach((p, i) => (p.at_seconds = i * 600));
    long.run.ended_at = long.run.started_at! + 1_200_000;
    show(long);
    // 큰 그림은 1,018칸, 작은 그림은 466칸이라 묶는 폭이 다르다.
    const big = screen.getByText(note);
    expect(big).toHaveTextContent(
      "실행이 길어 2초씩 묶어 그렸습니다. 요청 수와 오류 수는 초당 평균, 응답 시간은 그 사이 가장 느린 초의 p95입니다.",
    );
    const box = big.parentElement!;
    expect(box.lastElementChild).toBe(big);
    await user.click(viewButton("모두 작게"));
    const small = screen.getByText(note);
    expect(small).toHaveTextContent(
      "실행이 길어 5초씩 묶어 그렸습니다. 요청 수와 오류 수는 초당 평균, 응답 시간은 그 사이 가장 느린 초의 p95입니다.",
    );
    expect(box.lastElementChild).toBe(small);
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
