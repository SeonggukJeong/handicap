import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import {
  mixReportFixture,
  second,
  stoppedAt,
  type MixFixture,
} from "../../../../report/__tests__/mixFixture";
import { mixReportModel } from "../../../../report/mixReport";
import { MixRequestChart } from "../MixRequestChart";

const TARGET = "#0f172a";
const ACTUAL = "#f47230";
const OTHER = "#257de0";
const ERROR = "#dc2626";
/** 그림 안 왼쪽 끝과 1초의 폭(px): 폭 1080, 20초. */
const LEFT = 52;
const SECOND = 1018 / 20;

type Props = Parameters<typeof MixRequestChart>[0];

function draw(f: MixFixture, over: Partial<Props> = {}) {
  const model = mixReportModel(f, () => null)!;
  return render(
    <MixRequestChart
      mix={f.request_mix}
      model={model}
      row={1}
      width={1080}
      heights={[190, 96, 62]}
      small={false}
      color={ACTUAL}
      {...over}
    />,
  );
}

const svg = () => screen.getByRole("img");
const paths = (color: string) => [...svg().querySelectorAll(`path[stroke="${color}"]`)];
const panels = () =>
  [...svg().querySelectorAll("text")]
    .map((t) => t.textContent!)
    .filter((t) => /^(초당|응답 시간)/.test(t));

/** 길 하나의 선들. 선마다 [x, y]의 목록. */
function lines(path: Element): [number, number][][] {
  const out: [number, number][][] = [];
  for (const [, op, a, b] of path
    .getAttribute("d")!
    .matchAll(/([MLH])(-?[\d.]+)(?:,(-?[\d.]+))?/g)) {
    if (op === "M") out.push([]);
    const line = out[out.length - 1];
    line.push([Number(a), op === "H" ? line[line.length - 1][1] : Number(b)]);
  }
  return out;
}
const lastX = (path: Element) => Math.max(...lines(path).flatMap((l) => l.map(([x]) => x)));

describe("MixRequestChart", () => {
  it("target_is_dashed_and_actual_is_solid", () => {
    draw(mixReportFixture());
    expect(svg()).toHaveAccessibleName("구매하기 목표와 실제");
    const [target, ...moreTargets] = paths(TARGET);
    expect(moreTargets).toEqual([]);
    expect(target).toHaveAttribute("stroke-dasharray", "5 4");
    // 요청 수의 실선 하나와 p95의 실선 하나.
    const solid = paths(ACTUAL);
    expect(solid).toHaveLength(2);
    for (const p of solid) expect(p).not.toHaveAttribute("stroke-dasharray");

    // 목표는 시점을 잇는다: 초당 1번 → 5번 → 21번.
    const [corners] = lines(target);
    expect(corners.map(([x]) => x)).toEqual([LEFT, LEFT + 10 * SECOND, LEFT + 20 * SECOND]);
    const [low, middle, high] = corners.map(([, y]) => y);
    expect((low - middle) / (low - high)).toBeCloseTo(4 / 20, 2);
    // 실제는 같은 눈금에 그린다: 19초의 12번은 5번과 21번 사이.
    const actual = lines(solid[0])[0];
    expect(actual).toHaveLength(20);
    expect((low - actual[19][1]) / (low - high)).toBeCloseTo(11 / 20, 2);
  });

  it("no_error_panel_without_errors", () => {
    const { unmount } = draw(mixReportFixture(), { row: 0 });
    expect(panels()).toEqual(["초당 요청 수", "응답 시간 p95 (ms)"]);
    expect(svg().querySelectorAll(`[fill="${ERROR}"]`)).toHaveLength(0);
    const short = Number(svg().getAttribute("viewBox")!.split(" ")[3]);
    unmount();

    draw(mixReportFixture());
    expect(panels()).toEqual(["초당 요청 수", "응답 시간 p95 (ms)", "초당 오류 수"]);
    const bars = [...svg().querySelectorAll(`rect[fill="${ERROR}"]`)];
    expect(bars).toHaveLength(6);
    expect(Number(bars[0].getAttribute("x"))).toBeCloseTo(LEFT + 14 * SECOND, 1);
    expect(Number(bars[0].getAttribute("width"))).toBeCloseTo(SECOND, 1);
    expect(Number(bars[0].getAttribute("height"))).toBeCloseTo(62, 1);
    expect(Number(svg().getAttribute("viewBox")!.split(" ")[3])).toBe(short + 62 + 26);
  });

  it("a rare error is still visible beside a burst", () => {
    const f = mixReportFixture();
    f.request_mix.rows[1].seconds = [second(3, 5_000, 90_000, 1), second(9, 5_000, 90_000, 5_000)];
    draw(f);
    const heights = [...svg().querySelectorAll(`rect[fill="${ERROR}"]`)].map((r) =>
      Number(r.getAttribute("height")),
    );
    expect(heights).toEqual([1, 62]);
  });

  it("a_lonely_second_is_still_drawn", () => {
    const f = mixReportFixture();
    f.request_mix.rows[1].seconds = [second(4, 3), second(5, 3, 90_000), second(6, 3)];
    draw(f);
    const drawn = lines(paths(ACTUAL)[1]);
    expect(drawn).toHaveLength(1);
    const [[from, y], [to, same]] = drawn[0];
    expect(from).toBeCloseTo(LEFT + 5 * SECOND, 1);
    expect(to).toBeCloseTo(LEFT + 6 * SECOND, 1);
    expect(same).toBe(y);
  });

  it("breaks the p95 line where nothing was received", () => {
    const f = mixReportFixture();
    f.request_mix.rows[1].seconds = [2, 3, 4, 8, 9].map((t) => second(t, 3, 90_000));
    draw(f);
    expect(lines(paths(ACTUAL)[1]).map((l) => l.length)).toEqual([3, 2]);
  });

  it("actual_line_stops_where_the_run_stopped", () => {
    draw(stoppedAt(mixReportFixture(), 13, "aborted", 12_300));
    const [actual] = paths(ACTUAL);
    const [target] = paths(TARGET);
    expect(lastX(actual)).toBeCloseTo(LEFT + 12.5 * SECOND, 1);
    expect(lastX(target)).toBeCloseTo(LEFT + 20 * SECOND, 1);
    expect(lines(actual)).toHaveLength(1);
    // 멈춘 자리에서 0으로 떨어지지 않는다: 끝 초도 초당 12번이다.
    const ys = lines(actual)[0].map(([, y]) => y);
    expect(ys[12]).toBe(ys[10]);
    expect(ys[0]).toBeGreaterThan(ys[12]);
  });

  it("draws the average target when seconds are grouped", () => {
    const f = mixReportFixture();
    // 폭 72 → 칸 10개 → 2초씩. 목표도 실제도 칸 가운데의 점 10개다.
    draw(f, { width: 72 });
    const [target] = lines(paths(TARGET)[0]);
    const [actual] = lines(paths(ACTUAL)[0]);
    expect(target).toHaveLength(10);
    expect(target.map(([x]) => x)).toEqual(actual.map(([x]) => x));
  });

  it("nothing is drawn above its own panel", () => {
    const f = mixReportFixture();
    f.request_mix.rows[1].seconds = [second(3, 997, 59_999_000, 333), second(4, 2, 100, 1)];
    draw(f, { context: [{ row: 0, color: OTHER }] });
    const top = 40;
    const tops = [top, top, top + 190 + 26];
    [paths(TARGET)[0], ...paths(ACTUAL)].forEach((p, i) => {
      for (const [, y] of lines(p).flat()) expect(y).toBeGreaterThanOrEqual(tops[i]);
    });
    for (const r of svg().querySelectorAll(`rect[fill="${ERROR}"]`)) {
      expect(Number(r.getAttribute("y"))).toBeGreaterThanOrEqual(top + 190 + 26 + 96 + 26);
    }
  });

  it("scales to what is drawn, not to a request that is hidden", () => {
    const f = mixReportFixture();
    f.request_mix.rows[0].seconds = [second(3, 4_000, 40_000)];
    const { unmount } = draw(f);
    expect(screen.queryByText("4,000")).toBeNull();
    unmount();
    draw(f, { context: [{ row: 0, color: OTHER }] });
    expect(screen.getByText("4,000")).toBeInTheDocument();
    const [faint] = paths(OTHER);
    expect(faint).toHaveAttribute("stroke-opacity", "0.38");
  });

  it("a slow request has ticks that tell each other apart", () => {
    const f = mixReportFixture();
    for (const p of f.request_mix.points) p.targets[1] = 1;
    f.request_mix.rows[1].seconds = [];
    draw(f);
    for (const t of ["0.25", "0.5", "0.75", "1"]) {
      expect(screen.getAllByText(t).length).toBeGreaterThan(0);
    }
  });

  it("a target too small to draw is drawn as zero", () => {
    const texts = (target: number) => {
      const f = mixReportFixture();
      for (const p of f.request_mix.points) p.targets[1] = target;
      f.request_mix.rows[1].seconds = [];
      const { unmount } = draw(f);
      const all = [...svg().querySelectorAll("text")].map((t) => t.textContent);
      expect(svg().innerHTML).not.toContain("NaN");
      unmount();
      return all;
    };
    const zero = texts(0);
    for (const target of [5e-324, 1e-320, 1e-300, 9e-10]) {
      expect(texts(target), `${target}`).toEqual(zero);
    }
  });

  it("writes ticks too wide for the margin in short form", () => {
    const f = mixReportFixture();
    f.request_mix.rows[1].seconds = [second(3, 1_000_000, 40_000)];
    draw(f);
    expect(screen.getByText("750K")).toBeInTheDocument();
    expect(screen.getByText("1M")).toBeInTheDocument();
  });

  it("names the points above the picture", () => {
    draw(mixReportFixture());
    const label = (name: string) => screen.getByText(name);
    expect(label("평상시")).toHaveAttribute("text-anchor", "start");
    expect(label("오픈")).toHaveAttribute("text-anchor", "middle");
    expect(label("마감")).toHaveAttribute("text-anchor", "end");
    expect(label("마감")).toHaveAttribute("font-weight", "600");
    // 데이터보다 뒤에(위에) 그린다.
    const order = [...svg().querySelectorAll("path, text")];
    const last = Math.max(...[...svg().querySelectorAll("path")].map((p) => order.indexOf(p)));
    expect(order.indexOf(label("오픈"))).toBeGreaterThan(last);
    expect(label("오픈")).toHaveAttribute("paint-order", "stroke");
  });

  it("shortens a point name that does not fit and keeps the whole name", () => {
    const f = mixReportFixture();
    const name = "아주긴시점이름".repeat(14);
    f.request_mix.points[2].name = name;
    draw(f, { width: 320 });
    const label = [...svg().querySelectorAll("text")].find((t) => /아주긴/.test(t.textContent!))!;
    expect(label.querySelector("title")).toHaveTextContent(name);
    const shown = label.lastChild!.textContent!;
    expect(shown).toMatch(/^아주긴.*…$/);
    // 오른쪽 끝에서 왼쪽으로, 가운데 시점(「오픈」 글자의 오른쪽 끝)까지만.
    expect(label).toHaveAttribute("text-anchor", "end");
    expect(shown.length * 12.5).toBeLessThanOrEqual(258 / 2 - 12.5 - 10);
    expect(screen.getByText("오픈")).toHaveAttribute("text-anchor", "middle");
  });

  it("the busiest point is bold on every repeat, also when it is the last point", () => {
    const f = mixReportFixture();
    f.request_mix.repeat = 3;
    f.run.ended_at = f.run.started_at! + 60_000;
    draw(f);
    const bold = (name: string) =>
      screen.getAllByText(name).map((t) => t.getAttribute("font-weight"));
    expect(bold("마감")).toEqual(["600", "600", "600"]);
    expect(bold("오픈")).toEqual([null, null, null]);
    // 반복의 경계 둘은 실선이다.
    const edges = [...svg().querySelectorAll('line[stroke="#64748b"]')];
    expect(edges.map((l) => l.hasAttribute("stroke-dasharray"))).toEqual([false, false]);
  });

  it("of two points with the same name only the busiest is bold", () => {
    const f = mixReportFixture();
    f.request_mix.points[0].name = "마감";
    draw(f);
    expect(screen.getAllByText("마감").map((t) => t.getAttribute("font-weight"))).toEqual([
      null,
      "600",
    ]);
  });

  it("small charts have lines but no names", () => {
    draw(mixReportFixture(), { small: true, width: 470, heights: [84, 50, 30] });
    expect(screen.queryByText("마감")).toBeNull();
    expect(svg().querySelectorAll('line[stroke="#475569"]')).toHaveLength(1);
    expect(svg()).toHaveAttribute("viewBox", `0 0 470 ${14 + 84 + 14 + 50 + 14 + 30 + 22}`);
  });

  it("paints without class names", () => {
    draw(mixReportFixture(), { cursor: 3, context: [{ row: 0, color: OTHER }] });
    expect(svg().hasAttribute("class")).toBe(false);
    expect(svg().querySelectorAll("[class]")).toHaveLength(0);
  });

  it("tells which bin the pointer is on", () => {
    const onPoint = vi.fn();
    draw(mixReportFixture(), { onPoint, cursor: 3 });
    // 고른 칸의 가운데에 세로선.
    const cursor = svg().querySelector('line[stroke="#4f46e5"]')!;
    expect(Number(cursor.getAttribute("x1"))).toBeCloseTo(LEFT + 3.5 * SECOND, 1);
    // 그림이 절반 크기로 보인다.
    vi.spyOn(svg(), "getBoundingClientRect").mockReturnValue({ left: 100, width: 540 } as DOMRect);
    const at = (clientX: number) =>
      fireEvent(svg(), new MouseEvent("pointermove", { bubbles: true, clientX }));
    at(100 + (LEFT + 7.5 * SECOND) / 2);
    at(0);
    at(5_000);
    expect(onPoint.mock.calls).toEqual([[7], [0], [19]]);
  });
});

describe("시간 눈금", () => {
  const axis = (lengthSeconds: number) => {
    const f = mixReportFixture();
    f.request_mix.points = [f.request_mix.points[0]];
    f.request_mix.length_seconds = lengthSeconds;
    for (const r of f.request_mix.rows) r.seconds = [];
    f.run.ended_at = f.run.started_at! + lengthSeconds * 1000;
    const { unmount } = draw(f);
    const out = [...svg().querySelectorAll("text")]
      .map((t) => t.textContent!)
      .filter((t) => /^[\d.,]+(초|분|시간)$/.test(t));
    unmount();
    return out;
  };

  it("uses seconds, minutes or hours by the length of the run", () => {
    expect(axis(3)).toEqual(["0초", "1초", "2초", "3초"]);
    expect(axis(1_200).slice(0, 3)).toEqual(["0분", "2분", "4분"]);
    expect(axis(86_400).slice(0, 3)).toEqual(["0시간", "2.5시간", "5시간"]);
  });
});
