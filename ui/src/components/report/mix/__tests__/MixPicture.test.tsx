import { fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  mixReportFixture,
  second,
  stoppedAt,
  type MixFixture,
} from "../../../../report/__tests__/mixFixture";
import { mixBins, mixMarks } from "../../../../report/mixBins";
import { mixReportModel } from "../../../../report/mixReport";
import { MIX_COLORS, MIX_OTHER_COLOR } from "../../../run/mix/mixPlan";
import { MixPicture } from "../MixPicture";

vi.mock("../../../../report/mixBins", async (importOriginal) => {
  const real = await importOriginal<typeof import("../../../../report/mixBins")>();
  return { ...real, mixBins: vi.fn(real.mixBins), mixMarks: vi.fn(real.mixMarks) };
});

afterEach(() => vi.restoreAllMocks());

/** 줄 번호가 7보다 작으면 자기 색이 있다. */
const colorOf = (row: number) => MIX_COLORS[row] ?? MIX_OTHER_COLOR;

function Host({ f, first }: { f: MixFixture; first: number }) {
  const [model] = useState(() => mixReportModel(f, () => null)!);
  const [selected, setSelected] = useState(first);
  return (
    <MixPicture
      mix={f.request_mix}
      model={model}
      selected={selected}
      onSelect={setSelected}
      colorOf={colorOf}
      sampleTag={null}
      view="big"
      onView={() => {}}
      onOpen={setSelected}
      opened={0}
    />
  );
}

function show(f: MixFixture, first = 1) {
  return { user: userEvent.setup(), ...render(<Host f={f} first={first} />) };
}

/** 요청 `n`개. 뒤 번호일수록 목표가 크고, 앞 7개만 자기 색을 갖는다. */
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

const slider = () => screen.getByRole("slider", { name: "볼 시각" });
const moveTo = (bin: number) => fireEvent.change(slider(), { target: { value: String(bin) } });
/** 읽는 줄의 조각들. */
const readout = () =>
  [...screen.getByTestId("mix-readout").children].map((c) => c.textContent as string);
/** 요청을 고르는 칩 줄(그림 보기 단추는 뺀다). */
const chips = () => within(document.querySelector<HTMLElement>("[data-chips]")!);
const faint = () => screen.getByRole("img").querySelectorAll('path[stroke-opacity="0.38"]');

describe("MixPicture", () => {
  it("readout_follows_the_slider", () => {
    show(mixReportFixture());
    moveTo(15);
    expect(readout()).toEqual([
      "15초",
      "목표 초당 13.8번",
      "실제 초당 12번",
      "오류 초당 1번",
      "p95 210 ms",
    ]);
    expect(slider()).toHaveAttribute(
      "aria-valuetext",
      "15초, 목표 초당 13.8번, 실제 초당 12번, 오류 초당 1번, p95 210 ms",
    );
  });

  it("the readout says which repeat it is in", () => {
    const f = mixReportFixture();
    f.request_mix.repeat = 2;
    f.run.ended_at = f.run.started_at! + 40_000;
    show(f);
    moveTo(25);
    expect(readout()[0]).toBe("2번째 반복 · 5초");
  });

  it("the readout says when the run had stopped", () => {
    const stopped = show(stoppedAt(mixReportFixture(), 13, "aborted", 12_300));
    moveTo(15);
    expect(readout()).toEqual(["15초", "목표 초당 13.8번", "멈춘 뒤"]);
    stopped.unmount();
    show(stoppedAt(mixReportFixture(), 13, "completed", 12_300));
    moveTo(15);
    expect(readout()).toEqual(["15초", "목표 초당 13.8번", "끝난 뒤"]);
  });

  it("a response after the end has no target", () => {
    const f = mixReportFixture();
    f.request_mix.rows[1].seconds.push(second(21, 2, 900));
    show(f);
    expect(slider()).toHaveAttribute("max", "21");
    moveTo(21);
    expect(readout()).toEqual([
      "21초",
      "끝난 뒤 도착한 응답",
      "실제 초당 2번",
      "오류 초당 0번",
      "p95 900 µs",
    ]);
    moveTo(20);
    expect(readout()[4]).toBe("p95 –");
  });

  it("first_view_is_the_worst_request_near_the_peak", () => {
    const at = (f: MixFixture) => {
      const { unmount } = show(f);
      const value = (slider() as HTMLInputElement).value;
      unmount();
      return value;
    };
    expect(at(mixReportFixture())).toBe("19");
    // 가장 몰린 구간(10–20초)에 이르지 못했다.
    expect(at(stoppedAt(mixReportFixture(), 8, "aborted", 8_000))).toBe("7");
    const one = mixReportFixture();
    one.request_mix.points = one.request_mix.points.slice(0, 1);
    one.request_mix.segments = [{ ...one.request_mix.segments[0], end_seconds: 20 }];
    delete one.request_mix.segments[0].from;
    delete one.request_mix.segments[0].to;
    expect(at(one)).toBe("10");
  });

  it("no_error_note_when_the_request_had_errors", async () => {
    const { user } = show(mixReportFixture());
    expect(screen.queryByText("이 요청에는 오류가 없습니다.")).toBeNull();
    await user.click(screen.getByRole("button", { name: "목록 조회" }));
    expect(screen.getByText("이 요청에는 오류가 없습니다.")).toBeInTheDocument();
  });

  it("more_than_seven_requests", async () => {
    const { user, unmount } = show(many(12));
    expect(
      chips()
        .getAllByRole("button")
        .map((b) => b.textContent),
    ).toEqual([0, 1, 2, 3, 4, 5, 6].map((k) => `요청${k}`));
    const rest = screen.getByRole("combobox", { name: "그 밖의 요청" });
    expect(within(rest).getAllByRole("option")[0]).toHaveTextContent(/^그 밖 5개$/);
    expect(within(rest).getAllByRole("option")).toHaveLength(6);
    expect(faint()).toHaveLength(11);

    await user.selectOptions(rest, "요청9");
    expect(screen.getByRole("img")).toHaveAccessibleName("요청9 목표와 실제");
    expect(rest).toHaveDisplayValue("요청9");
    // 칸 폭보다 긴 이름도 볼 수 있게.
    expect(rest).toHaveAttribute("title", "요청9");
    expect(chips().queryByRole("button", { pressed: true })).toBeNull();
    expect(faint()).toHaveLength(11);

    await user.click(screen.getByRole("button", { name: "요청2" }));
    expect(chips().getByRole("button", { pressed: true })).toHaveTextContent("요청2");
    expect(rest).toHaveDisplayValue("그 밖 5개");
    expect(rest).not.toHaveAttribute("title");

    await user.click(screen.getByRole("checkbox", { name: "다른 요청도 옅게 보기" }));
    expect(faint()).toHaveLength(0);
    unmount();

    show(many(14), 13);
    expect(screen.getByRole("checkbox", { name: "목표가 큰 요청 12개도 옅게 보기" })).toBeChecked();
    expect(faint()).toHaveLength(12);
  });

  it("one request has no others to show", () => {
    show(many(1), 0);
    expect(screen.queryByRole("checkbox")).toBeNull();
  });

  it("counts the seconds of a request only once", async () => {
    vi.mocked(mixBins).mockClear();
    const { user } = show(many(12));
    expect(mixBins).toHaveBeenCalledTimes(12);
    moveTo(3);
    await user.click(screen.getByRole("button", { name: "요청4" }));
    await user.click(screen.getByRole("checkbox"));
    expect(mixBins).toHaveBeenCalledTimes(12);
  });

  it("moving the time redraws only the line and the readout", async () => {
    const { user } = show(many(12));
    vi.mocked(mixMarks).mockClear();
    moveTo(3);
    moveTo(7);
    expect(readout()[0]).toBe("7초");
    expect(mixMarks).not.toHaveBeenCalled();
    // 다른 요청을 고르면 그림을 다시 그린다.
    await user.click(screen.getByRole("button", { name: "요청4" }));
    expect(mixMarks).toHaveBeenCalledTimes(1);
  });

  it("the slider thumb stands under the line of the picture", () => {
    const f = mixReportFixture();
    f.request_mix.length_seconds = 10;
    f.request_mix.points.forEach((p, i) => (p.at_seconds = i * 5));
    f.request_mix.segments.forEach((g, i) => {
      g.start_seconds = i * 5;
      g.end_seconds = (i + 1) * 5;
    });
    for (const r of f.request_mix.rows) r.seconds = [];
    f.run.ended_at = f.run.started_at! + 10_000;
    show(f);
    expect(slider()).toHaveAttribute("max", "9");
    /** 폭 1080인 상자에서 `calc(a% ± bpx)`의 px. */
    const px = (value: string) => {
      const [, percent, sign, rest] = value.match(/^calc\(([\d.]+)% ([+-]) ([\d.]+)px\)$/)!;
      return (1080 * Number(percent)) / 100 + (sign === "-" ? -1 : 1) * Number(rest);
    };
    const left = px(slider().style.marginLeft);
    const width = px(slider().style.width);
    for (const bin of [0, 4, 9]) {
      moveTo(bin);
      // 손잡이(지름 16px)의 중심은 막대의 양 끝에서 반지름만큼 안쪽 사이를 움직인다.
      const thumb = left + 8 + ((width - 16) * bin) / 9;
      const line = screen.getByRole("img").querySelector('line[stroke="#4f46e5"]')!;
      expect(thumb).toBeCloseTo(Number(line.getAttribute("x1")), 1);
    }
  });

  it("wide_bins_say_so", () => {
    const long = () => {
      const f = mixReportFixture();
      f.request_mix.length_seconds = 1_200;
      f.request_mix.points.forEach((p, i) => (p.at_seconds = i * 600));
      f.run.ended_at = f.run.started_at! + 1_200_000;
      return f;
    };
    const note = /^실행이 길어/;
    const short = show(mixReportFixture());
    expect(screen.queryByText(note)).toBeNull();
    short.unmount();

    vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(300);
    show(long());
    expect(screen.getByRole("img").getAttribute("viewBox")).toMatch(/^0 0 320 /);
    expect(
      screen.getByText(
        "실행이 길어 5초씩 묶어 그렸습니다. 요청 수와 오류 수는 초당 평균, 응답 시간은 그 사이 가장 느린 초의 p95입니다.",
      ),
    ).toBeInTheDocument();
    // 화살표 한 번 = 칸 하나.
    expect(slider()).toHaveAttribute("max", "239");
    moveTo(3);
    expect(readout()[0]).toBe("15초");
  });

  it("follows the pointer", () => {
    show(mixReportFixture());
    const svg = screen.getByRole("img");
    vi.spyOn(svg, "getBoundingClientRect").mockReturnValue({ left: 0, width: 1080 } as DOMRect);
    fireEvent(svg, new MouseEvent("pointermove", { bubbles: true, clientX: 52 + 1018 / 2 + 5 }));
    expect(slider()).toHaveValue("10");
    expect(readout()[0]).toBe("10초");
  });
});
