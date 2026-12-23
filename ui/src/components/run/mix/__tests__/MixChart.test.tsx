import { act, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { MixPreviewState } from "../../../../api/hooks";
import type { RequestMix } from "../../../../api/schemas";
import { MixChart } from "../MixChart";
import type { MixDraft } from "../mixDraft";
import * as mixPlan from "../mixPlan";
import type { MixTable } from "../mixTable";
import { RequestMixEditor } from "../RequestMixEditor";
import { useMixCursor } from "../useMixCursor";
import { Holder } from "./DraftHolder";
import { flowOf, stepInfo, tableOf } from "./mixDraftFixtures";
import {
  answer,
  exact,
  mixOf,
  planOf,
  POINTS,
  RACE_TABLE,
  SHORT,
  SHORT_PLAN,
  SURGE,
  SURGE_PLAN,
} from "./mixEditorFixtures";

function Chart({
  mix,
  preview,
  table,
  onDraft,
}: {
  mix: RequestMix;
  preview: MixPreviewState;
  table: MixTable;
  onDraft: (d: MixDraft) => void;
}) {
  const cursor = useMixCursor();
  return (
    <Holder mix={mix} table={table} onDraft={onDraft}>
      {(form) => <MixChart form={form} preview={preview} cursor={cursor} />}
    </Holder>
  );
}

function show(mix: RequestMix, preview = answer(null), table = RACE_TABLE) {
  let latest!: MixDraft;
  const props = { mix, table, onDraft: (d: MixDraft) => (latest = d) };
  const view = render(<Chart {...props} preview={preview} />);
  return {
    user: userEvent.setup(),
    draft: () => latest,
    unmount: view.unmount,
    answerWith: (next: MixPreviewState) => view.rerender(<Chart {...props} preview={next} />),
  };
}

const slider = () => screen.getByRole("slider", { name: "볼 시각(초)" });
const move = (t: number) => fireEvent.change(slider(), { target: { value: String(t) } });
const layers = () =>
  [...document.querySelectorAll("[data-layer]")].map((p) => [
    p.getAttribute("data-layer"),
    p.getAttribute("fill"),
  ]);
const legend = () =>
  [...document.querySelectorAll("[data-legend]")].map((k) =>
    [...k.querySelectorAll("[data-part]")].map((e) => e.textContent),
  );
const [BLUE, ORANGE, GREEN, YELLOW] = mixPlan.MIX_COLORS;

/** 요청 n개, 시점 하나(600초). */
const many = (values: number[]) => ({
  mix: mixOf([values], {
    length_seconds: 600,
    repeat: 1,
    rows: values.map((_, k) => ({ steps: [{ id: `s${k}`, url: `GET /${k}` }] })),
  }),
  table: tableOf(values.map((_, k) => stepInfo(`s${k}`, `/${k}`, [1], `요청 ${k}`))),
});

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe("MixChart", () => {
  it("shows the amounts at the slider's time", () => {
    show(mixOf(SURGE), answer(SURGE_PLAN));
    // 처음은 한 번의 95% 자리(660초 × 0.95).
    expect(slider()).toHaveValue("627");
    expect(slider()).toHaveAttribute("max", "1320");
    expect(screen.getByText("1번째 반복 · 10분 27초")).toBeInTheDocument();
    expect(screen.getByText("전체 537 RPS")).toBeInTheDocument();

    move(960);
    expect(screen.getByText("2번째 반복 · 5분")).toBeInTheDocument();
    expect(slider()).toHaveAttribute("aria-valuetext", "2번째 반복 · 5분");
    expect(screen.getByText("전체 180 RPS")).toBeInTheDocument();
    expect(legend()).toEqual([
      ["경주 목록", "22.2%", "초당 40번"],
      ["배당률 조회", "61.1%", "초당 110번"],
      ["구매하기", "11.1%", "초당 20번"],
      ["구매 내역 조회", "5.6%", "초당 10번"],
    ]);
  });

  it("names no repeat when the shape runs once", () => {
    show(mixOf(SURGE, { repeat: 1 }), answer(SURGE_PLAN));
    move(600);
    expect(screen.getByText("10분", { selector: "b" })).toBeInTheDocument();
    expect(slider()).toHaveAttribute("aria-valuetext", "10분");
    expect(screen.getByText("전체 870 RPS")).toBeInTheDocument();
  });

  it("does not draw the layers again when only the slider moves", () => {
    const unrolled = vi.spyOn(mixPlan, "unrolled");
    show(mixOf(SURGE), answer(SURGE_PLAN));
    const drawn = unrolled.mock.calls.length;
    expect(drawn).toBeGreaterThan(0);
    const [first] = document.querySelectorAll("[data-layer]");
    move(960);
    expect(screen.getByText("2번째 반복 · 5분")).toBeInTheDocument();
    expect(unrolled.mock.calls.length).toBe(drawn);
    expect(document.querySelector("[data-layer]")).toBe(first);
  });

  describe("with very many repeats", () => {
    const repeat = () => screen.getByRole("textbox", { name: "반복 횟수" });
    const repeatTo = (n: number) => fireEvent.change(repeat(), { target: { value: String(n) } });
    const once = () => screen.queryByText(/번 모두 같은 모양이라 한 번만 그렸습니다\.$/);
    const drawn = (repeat: number, ...points: [t: number, rate: number][]) =>
      show(
        mixOf([], {
          points: points.map(([at_seconds, rate]) => ({
            name: "",
            at_seconds,
            values: [rate, 0, 0, 0],
          })),
          repeat,
        }),
      );

    it("draws one repeat when each would be narrower than 8px", () => {
      // 그림 폭 982px: 122번이면 8.05px, 123번이면 7.98px
      drawn(122, [0, 10], [660, 20]);
      expect(once()).toBeNull();
      repeatTo(123);
      expect(once()).toBeInTheDocument();
    });

    it("draws one repeat when one of 100 points stands out by less than 2px", () => {
      // 봉우리 양쪽이 10초: 4번이면 2.48px, 5번이면 1.98px
      drawn(
        4,
        ...Array.from({ length: 100 }, (_, i): [number, number] => [i * 10, i === 57 ? 100 : 50]),
      );
      expect(once()).toBeNull();
      repeatTo(5);
      expect(once()).toBeInTheDocument();
    });

    it("draws every repeat when the only dent is too low to see", () => {
      const level = (dent: number) =>
        Array.from({ length: 100 }, (_, i): [number, number] => [i * 10, i === 57 ? dent : 100]);
      const { unmount } = drawn(5, ...level(99.99));
      expect(once()).toBeNull();
      repeatTo(122);
      expect(once()).toBeNull();
      unmount();
      // 세로 216px가 0–100이라 1px는 0.463 RPS
      const lower = drawn(5, ...level(99.55));
      expect(once()).toBeNull();
      lower.unmount();
      drawn(5, ...level(99.53));
      expect(once()).toBeInTheDocument();
    });

    it("draws every repeat of a shape that jumps in one second and stays", () => {
      drawn(2, [0, 110], [299, 110], [300, 870], [600, 870]);
      expect(once()).toBeNull();
      repeatTo(60);
      expect(once()).toBeNull();
      expect(slider()).toHaveAttribute("max", "36000");
    });

    it("draws one repeat when the top lasts a second or less", () => {
      const { unmount } = drawn(60, [0, 10], [299, 10], [300, 100], [301, 10], [600, 10]);
      expect(once()).toBeInTheDocument();
      unmount();
      drawn(60, [0, 10], [299, 10], [300, 100], [301, 100], [302, 10], [600, 10]);
      expect(once()).toBeInTheDocument();
    });

    it("always draws the whole run when the shape runs once", () => {
      drawn(1, [0, 10], [49_999, 10], [50_000, 100], [50_001, 10], [100_000, 10]);
      expect(once()).toBeNull();
      repeatTo(2);
      expect(once()).toBeInTheDocument();
    });

    it("says so and covers only that repeat", () => {
      // 1분 간격: 44번이면 2.03px, 45번이면 1.98px
      show(mixOf(SURGE, { repeat: 44 }), answer(SURGE_PLAN));
      expect(slider()).toHaveAttribute("max", String(44 * 660));
      expect(once()).toBeNull();

      repeatTo(45);
      expect(screen.getByText("45번 모두 같은 모양이라 한 번만 그렸습니다.")).toBeInTheDocument();
      expect(slider()).toHaveAttribute("max", "660");
      expect(screen.getByText("반복마다 · 10분 27초")).toBeInTheDocument();
      expect(slider()).toHaveAttribute("aria-valuetext", "반복마다 · 10분 27초");
      expect([...document.querySelectorAll("[data-x-tick]")].at(-1)).toHaveTextContent("10분");
      expect(document.querySelectorAll("[data-peak]")).toHaveLength(1);
      expect(screen.getByText("마감")).toBeInTheDocument();
      expect(screen.queryByText("· 반복마다")).toBeNull();

      repeatTo(1000);
      expect(
        screen.getByText("1,000번 모두 같은 모양이라 한 번만 그렸습니다."),
      ).toBeInTheDocument();
      expect(screen.getByText("183시간 20분")).toBeInTheDocument(); // 머리는 실행 전체
    });

    it("moves the pointer and the slider inside that one repeat", () => {
      show(mixOf(SURGE, { repeat: 300 }), answer(SURGE_PLAN));
      const svg = screen.getByRole("img", { name: "시간에 따른 요청별 초당 요청 수" });
      vi.spyOn(svg, "getBoundingClientRect").mockReturnValue({ left: 0, width: 1040 } as DOMRect);
      fireEvent(svg, new MouseEvent("pointermove", { bubbles: true, clientX: 46 + 491 }));
      expect(slider()).toHaveValue("330");
      move(660);
      expect(slider()).toHaveValue("660");
      expect(screen.getByText("반복마다 · 11분")).toBeInTheDocument();
      expect(screen.getByText("전체 130 RPS")).toBeInTheDocument();
    });

    it("stays at the same moment when the number of repeats changes", () => {
      show(mixOf(SURGE), answer(SURGE_PLAN));
      move(960);
      repeatTo(300);
      expect(slider()).toHaveValue("300");
      expect(screen.getByText("반복마다 · 5분")).toBeInTheDocument();
      expect(screen.getByText("전체 180 RPS")).toBeInTheDocument();
      repeatTo(44);
      expect(screen.getByText("2번째 반복 · 5분")).toBeInTheDocument();
      move(39 * 660 + 300);
      expect(screen.getByText("40번째 반복 · 5분")).toBeInTheDocument();
      repeatTo(2);
      expect(screen.getByText("2번째 반복 · 5분")).toBeInTheDocument();
      // 모양의 끝도 처음으로 넘어가지 않는다.
      repeatTo(300);
      move(660);
      repeatTo(400);
      expect(slider()).toHaveValue("660");
      repeatTo(2);
      expect(screen.getByText("1번째 반복 · 11분")).toBeInTheDocument();
      expect(screen.getByText("전체 130 RPS")).toBeInTheDocument();
    });

    it("stays at the same moment when the width changes", () => {
      let resized!: () => void;
      vi.stubGlobal(
        "ResizeObserver",
        class {
          constructor(changed: () => void) {
            resized = changed;
          }
          observe() {}
          disconnect() {}
        },
      );
      const width = vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(1040);
      show(mixOf(SURGE, { repeat: 40 }), answer(SURGE_PLAN));
      move(960);
      width.mockReturnValue(356);
      act(resized);
      expect(screen.getByText("반복마다 · 5분")).toBeInTheDocument();
      expect(slider()).toHaveValue("300");
      width.mockReturnValue(1040);
      act(resized);
      expect(screen.getByText("2번째 반복 · 5분")).toBeInTheDocument();
      expect(slider()).toHaveValue("960");
    });
  });

  it("moves the time to where the pointer is on the chart", () => {
    show(mixOf(SURGE), answer(SURGE_PLAN));
    const svg = screen.getByRole("img", { name: "시간에 따른 요청별 초당 요청 수" });
    vi.spyOn(svg, "getBoundingClientRect").mockReturnValue({ left: 100, width: 520 } as DOMRect);
    // 그림은 1040 폭의 절반으로 보인다: 왼쪽 46 + 그림 982의 절반 = 537 → 화면 100 + 268.5
    fireEvent(svg, new MouseEvent("pointermove", { bubbles: true, clientX: 368.5 }));
    expect(slider()).toHaveValue("660");
    fireEvent(svg, new MouseEvent("pointermove", { bubbles: true, clientX: 0 }));
    expect(slider()).toHaveValue("0");
    fireEvent(svg, new MouseEvent("pointermove", { bubbles: true, clientX: 900 }));
    expect(slider()).toHaveValue("1320");
  });

  describe("layers", () => {
    it("keep each request's place and colour when the amounts change", () => {
      const { answerWith } = show(mixOf(SURGE), answer(SURGE_PLAN));
      const first = [
        ["경주 목록", BLUE],
        ["배당률 조회", ORANGE],
        ["구매하기", GREEN],
        ["구매 내역 조회", YELLOW],
      ];
      expect(layers()).toEqual(first);
      answerWith(answer(planOf(exact(SURGE), [1, 2, 9_999, 3])));
      expect(layers()).toEqual(first);
    });

    it.each([
      [7, 7, null],
      [8, 8, "그 밖 1개"],
      [9, 8, "그 밖 2개"],
    ])("draws %i requests as %i layers", (n, count, rest) => {
      const { mix, table } = many(Array.from({ length: n }, (_, k) => (k === 0 ? 1 : 10 + k)));
      show(mix, answer(null), table);
      expect(layers()).toHaveLength(count);
      if (rest === null) return;
      expect(layers()[7]).toEqual([rest, mixPlan.MIX_OTHER_COLOR]);
      // 가장 적은 「요청 0」이 묶인다.
      expect(layers().some(([name]) => name === "요청 0")).toBe(false);
      const others = n === 8 ? 1 : 12;
      expect(legend()[7].slice(0, 1)).toEqual([rest]);
      expect(legend()[7][2]).toBe(`초당 ${others}번`);
    });

    it("have white edges only where the edges do not hide a narrow peak", () => {
      const edge = () => document.querySelector("[data-layer]")!.getAttribute("stroke");
      show(mixOf(SURGE), answer(SURGE_PLAN));
      // 가장 좁은 구간(60초)이 44.6px
      expect(edge()).toBe("#fff");
      const repeat = screen.getByRole("textbox", { name: "반복 횟수" });
      fireEvent.change(repeat, { target: { value: "8" } }); // 11.2px
      expect(edge()).toBe("none");
    });

    it("leave flows whose requests cannot be counted out of the picture and the total", () => {
      const mix = mixOf([[40, 60, 500]], {
        length_seconds: 60,
        repeat: 1,
        rows: [
          { steps: [{ id: "a", url: "GET /a" }] },
          { steps: [{ id: "b", url: "GET /b" }] },
          { flow: "대기열" },
        ],
      });
      const table = tableOf(
        [stepInfo("a", "/a", [1, 0], "가"), stepInfo("b", "/b", [1, 0], "나")],
        [flowOf("앞"), flowOf("대기열", true)],
      );
      show(mix, answer(null), table);
      expect(layers().map(([name]) => name)).toEqual(["가", "나"]);
      expect(screen.getByText("전체 100 RPS")).toBeInTheDocument();
    });
  });

  describe("the dashed line of what was written", () => {
    const dashed = () => document.querySelector("[data-written]");
    const withGap = (gap: number) =>
      planOf(
        exact(SURGE).map((p, i) =>
          i === 3 ? { ...p, actual: [p.targets[0] + gap, ...p.targets.slice(1)] } : p,
        ),
        [1, 1, 1, 1],
      );

    it("appears only when the sums differ by more than 0.5", () => {
      const { answerWith } = show(mixOf(SURGE), answer(withGap(0.5)));
      expect(dashed()).toBeNull();
      answerWith(answer(withGap(0.6)));
      expect(dashed()).not.toBeNull();
      answerWith(answer(withGap(-0.6)));
      expect(dashed()).not.toBeNull();
    });

    it("is explained together with what the picture shows", () => {
      // 적은 합과 나갈 합이 같으면 나누는 비율만 다르다 — 점선이 없다.
      const { answerWith } = show(mixOf(SHORT), answer(SHORT_PLAN));
      expect(screen.getByText("그림은 실제로 나갈 양입니다.")).toBeInTheDocument();
      expect(dashed()).toBeNull();
      answerWith(answer(withGap(50)));
      expect(
        screen.getByText("그림은 실제로 나갈 양입니다. 점선은 적은 값의 합입니다."),
      ).toBeInTheDocument();
    });
  });

  it("says the picture is what was written while there is no answer", () => {
    const { answerWith } = show(mixOf(SHORT));
    expect(screen.getByText("그림은 적은 값입니다.")).toBeInTheDocument();
    move(600);
    expect(screen.getByText("전체 540 RPS")).toBeInTheDocument();
    answerWith(answer(SURGE_PLAN));
    expect(screen.queryByText(/^그림은/)).toBeNull();
    expect(screen.getByText("전체 870 RPS")).toBeInTheDocument();
  });

  describe("the header", () => {
    it("asks for the run length when there is one point", async () => {
      const { user, draft } = show(mixOf([SURGE[0]], { length_seconds: 600, repeat: 1 }));
      expect(screen.queryByRole("textbox", { name: "반복 횟수" })).toBeNull();
      const min = screen.getByRole("textbox", { name: "실행 시간 분" });
      expect(min).toHaveValue("10");
      await user.clear(min);
      await user.type(min, "5");
      const sec = screen.getByRole("textbox", { name: "실행 시간 초" });
      await user.clear(sec);
      await user.type(sec, "30");
      expect([draft().lengthMin, draft().lengthSec]).toEqual(["5", "30"]);
      expect(slider()).toHaveAttribute("max", "330");
      expect(slider()).toHaveValue("0");
    });

    it("asks for the repeats and shows the whole length when there are several", async () => {
      const { user, draft } = show(mixOf(SURGE));
      expect(screen.queryByRole("textbox", { name: "실행 시간 분" })).toBeNull();
      expect(screen.getByText("22분")).toBeInTheDocument();
      const repeat = screen.getByRole("textbox", { name: "반복 횟수" });
      await user.clear(repeat);
      await user.type(repeat, "3");
      expect(draft().repeat).toBe("3");
      expect(screen.getByText("33분")).toBeInTheDocument();
    });

    it("does not hide a repeat that a single point still has", async () => {
      const { user } = show(mixOf([SURGE[0]], { length_seconds: 600, repeat: 2 }));
      const repeat = screen.getByRole("textbox", { name: "반복 횟수" });
      expect(repeat).toHaveValue("2");
      expect(screen.getByText("20분", { selector: "b" })).toBeInTheDocument();
      // 1로 고쳐도 적던 칸이 사라지지 않는다.
      await user.clear(repeat);
      await user.type(repeat, "1");
      expect(repeat).toBeInTheDocument();
      expect(repeat).toHaveFocus();
    });

    it("marks a repeat or a length that cannot be read and keeps the picture's place", async () => {
      const { user } = show(mixOf(SURGE));
      const repeat = screen.getByRole("textbox", { name: "반복 횟수" });
      await user.clear(repeat);
      expect(repeat).toHaveAttribute("aria-invalid", "true");
      expect(layers()).toHaveLength(4); // 한 번의 모양으로 그린다
      expect(slider()).toHaveAttribute("max", "660");
    });

    describe("tells what is wrong in the field itself", () => {
      const type = (name: string, value: string) =>
        fireEvent.change(screen.getByRole("textbox", { name }), { target: { value } });
      /** 칸이 가리키는 글이 화면에 보이는 오류 상자인가. */
      const inBox = (field: HTMLElement) =>
        !document.getElementById(field.getAttribute("aria-describedby")!)!.hidden;
      const editor = (mix: RequestMix) => {
        const Editor = () => {
          const cursor = useMixCursor();
          return (
            <Holder mix={mix}>
              {(form) => (
                <RequestMixEditor
                  form={form}
                  preview={answer(null)}
                  chart={<MixChart form={form} preview={answer(null)} cursor={cursor} />}
                />
              )}
            </Holder>
          );
        };
        render(<Editor />);
      };
      const REPEAT = "반복은 1에서 1,000 사이의 정수로 적으세요.";

      it("by the box below the table when the error is listed there", () => {
        editor(mixOf(SURGE));
        const repeat = screen.getByRole("textbox", { name: "반복 횟수" });
        expect(repeat).not.toHaveAttribute("aria-describedby");
        type("반복 횟수", "0");
        expect(repeat).toHaveAccessibleDescription(REPEAT);
        expect(inBox(repeat)).toBe(true);
      });

      it("by its own text when the box only counts the error", () => {
        editor(mixOf(SURGE));
        for (const at of ["발매 시작", "마감 5분 전", "마감 1분 전"]) type(`구매하기 ${at}`, "x");
        type("반복 횟수", "0");
        const repeat = screen.getByRole("textbox", { name: "반복 횟수" });
        expect(repeat).toHaveAccessibleDescription(REPEAT);
        expect(inBox(repeat)).toBe(false);
      });

      it("for both fields of the run length, and for a run that is too long", () => {
        show(mixOf([SURGE[0]], { length_seconds: 600, repeat: 1 }));
        const min = screen.getByRole("textbox", { name: "실행 시간 분" });
        const sec = screen.getByRole("textbox", { name: "실행 시간 초" });
        type("실행 시간 분", "0");
        for (const field of [min, sec])
          expect(field).toHaveAccessibleDescription("실행 시간을 1초 이상으로 적으세요.");
        type("실행 시간 분", "99999");
        for (const field of [min, sec])
          expect(field).toHaveAccessibleDescription(
            "전체 길이는 2,678,400초(31일) 이하여야 합니다. 시간이나 반복을 줄이세요.",
          );
      });
    });

    it("says why there is no picture when the times cannot be read", async () => {
      const { user } = show(mixOf([SURGE[0]], { length_seconds: 600, repeat: 1 }));
      await user.clear(screen.getByRole("textbox", { name: "실행 시간 분" }));
      await user.clear(screen.getByRole("textbox", { name: "실행 시간 초" }));
      expect(screen.getByRole("textbox", { name: "실행 시간 분" })).toHaveAttribute(
        "aria-invalid",
        "true",
      );
      expect(screen.getByText("시간을 적으면 그림이 보입니다.")).toBeInTheDocument();
      expect(layers()).toHaveLength(0);
      expect(slider()).toBeDisabled();
    });
  });

  describe("the name of the highest point", () => {
    it("is written once for each repeat", () => {
      show(mixOf(SURGE), answer(SURGE_PLAN));
      expect(screen.getAllByText("마감")).toHaveLength(2);
      expect(document.querySelectorAll("[data-peak]")).toHaveLength(2);
    });

    it("is written once when the repeats are too close together", () => {
      // 반복 하나가 22.3px, 이름이 24px
      vi.spyOn(HTMLElement.prototype, "scrollWidth", "get").mockReturnValue(24);
      show(mixOf(SURGE, { repeat: 44 }), answer(SURGE_PLAN));
      expect(screen.getAllByText("마감")).toHaveLength(1);
      expect(screen.getByText("· 반복마다")).toBeInTheDocument();
      expect(document.querySelectorAll("[data-peak]")).toHaveLength(1);
    });

    it("leaves out direction control characters", () => {
      const mix = mixOf(SURGE, { repeat: 1 });
      mix.points = mix.points.map((p, i) => ({
        ...p,
        name: i === 3 ? "마\u202e감" : POINTS[i][0],
      }));
      show(mix);
      expect(screen.getByText("마감")).toBeInTheDocument();
      expect(document.body.textContent).not.toContain("\u202e");
    });

    it.each([
      ["there is one point", mixOf([SURGE[0]], { length_seconds: 600 })],
      ["nothing goes out at any point", mixOf(SURGE.map(() => [0, 0, 0, 0]))],
    ])("is not written when %s", (_, mix) => {
      show(mix);
      expect(layers()).toHaveLength(4);
      expect(document.querySelectorAll("[data-peak]")).toHaveLength(0);
      expect(document.querySelectorAll("[data-peak-name]")).toHaveLength(0);
    });
  });

  it("draws no picture when no request can be counted, but keeps the times", () => {
    const mix = mixOf([[20]], { length_seconds: 60, repeat: 1, rows: [{ start: true }] });
    show(mix, answer(null), {
      ...tableOf([{ ...stepInfo("a", "/a", [0]), counts: null, uncounted: "if" }]),
      needsStartRow: true,
    });
    expect(screen.queryByRole("img")).toBeNull();
    expect(
      screen.getByText("요청 수를 셀 수 있는 요청이 없어 그림을 그리지 않습니다."),
    ).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "실행 시간 분" })).toBeInTheDocument();
    expect(slider()).toBeInTheDocument();
    expect(screen.queryByText(/RPS/)).toBeNull();
  });

  it("writes small amounts on the axis instead of an empty picture", () => {
    show(mixOf([[0.01, 0, 0, 0]], { length_seconds: 600, repeat: 1 }));
    const ticks = [...document.querySelectorAll("[data-y-tick]")].map((e) => e.textContent);
    expect(ticks).toEqual(["0", "0.0025", "0.005", "0.0075", "0.01"]);
  });

  it("counts long runs in hours", () => {
    show(mixOf([[1, 0, 0, 0]], { length_seconds: 2_678_400, repeat: 1 }));
    const ticks = [...document.querySelectorAll("[data-x-tick]")].map((e) => e.textContent);
    expect(ticks).toEqual([
      "0시간",
      "100시간",
      "200시간",
      "300시간",
      "400시간",
      "500시간",
      "600시간",
      "700시간",
    ]);
  });
});
