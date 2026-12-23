import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { MixPreviewState } from "../../../../api/hooks";
import type { RequestMix } from "../../../../api/schemas";
import { draftFromMix, MAX_POINTS, type MixDraft } from "../mixDraft";
import { MixTargetTable } from "../MixTargetTable";
import type { MixTable } from "../mixTable";
import { nameColumn } from "../useGridWindow";
import { Holder } from "./DraftHolder";
import { flowOf, stepInfo, tableOf } from "./mixDraftFixtures";
import {
  answer,
  exact,
  mixOf,
  planOf,
  RACE_ROWS,
  RACE_TABLE,
  SHORT,
  SHORT_PLAN,
  SURGE,
  SURGE_PLAN,
} from "./mixEditorFixtures";

function show(mix: RequestMix, preview: MixPreviewState = answer(null), table = RACE_TABLE) {
  let latest!: MixDraft;
  const view = (p: MixPreviewState) => (
    <Holder mix={mix} table={table} onDraft={(d) => (latest = d)}>
      {(form) => <MixTargetTable form={form} preview={p} errorId="errors" />}
    </Holder>
  );
  const { rerender } = render(view(preview));
  return {
    user: userEvent.setup(),
    draft: () => latest,
    answerWith: (p: MixPreviewState) => rerender(view(p)),
  };
}

const rowOf = (name: string) => screen.getByText(name).closest("tr")!;
const cellTexts = (tr: HTMLElement) => [...tr.children].map((c) => c.textContent);
const names = () =>
  screen
    .getAllByRole("textbox", { name: /번째 시점 이름$/ })
    .map((e) => (e as HTMLInputElement).value);
const one = (values: number[], extra: Partial<RequestMix> = {}) =>
  mixOf([values], { length_seconds: 600, repeat: 1, ...extra });

describe("요청별 횟수로 적은 표", () => {
  it("shows the mockup numbers: names, times, percent, sums and the whole run", () => {
    show(mixOf(SURGE), answer(SURGE_PLAN));
    expect(names()).toEqual(["발매 시작", "마감 5분 전", "마감 1분 전", "마감", "마감 1분 뒤"]);
    expect(screen.getByRole("textbox", { name: "3번째 시점 분" })).toHaveValue("9");
    expect(screen.getByRole("textbox", { name: "3번째 시점 초" })).toHaveValue("0");
    expect(screen.getByRole("textbox", { name: "배당률 조회 마감" })).toHaveValue("450");
    expect(cellTexts(rowOf("구매하기")).slice(1)).toEqual([
      "4.5%",
      "11.1%",
      "28.3%",
      "34.5%",
      "0%",
      "93,300건",
    ]);
    expect(cellTexts(rowOf("배당률 조회")).at(-1)).toBe("223,200건");
    expect(cellTexts(rowOf("합계")).slice(1)).toEqual([
      "110 RPS",
      "180 RPS",
      "530 RPS",
      "870 RPS",
      "130 RPS",
      "401,400건",
    ]);
  });

  it("shows only the written numbers while there is no answer", () => {
    show(mixOf(SURGE));
    expect(cellTexts(rowOf("구매하기")).at(-1)).toBe("–");
    expect(cellTexts(rowOf("합계")).slice(-2)).toEqual(["130 RPS", "–"]);
  });

  it("marks what cannot be sent in yellow with the amount that will go out", () => {
    show(mixOf(SHORT), answer(SHORT_PLAN));
    const cell = screen.getByRole("textbox", { name: "배당률 조회 마감" });
    // `!` 없이는 Input의 slate 테두리가 이긴다(스타일시트 차례).
    expect(cell).toHaveClass("!border-amber-600", "bg-amber-50");
    expect(cell).not.toHaveAttribute("aria-invalid");
    expect(cell.closest("td")).toHaveTextContent("나갈 양 초당 210번");
    expect(cell).toHaveAccessibleDescription("나갈 양 초당 210번");
    const exactCell = screen.getByRole("textbox", { name: "배당률 조회 마감 5분 전" });
    expect(exactCell).not.toHaveClass("bg-amber-50");
    expect(exactCell).not.toHaveAttribute("aria-describedby");
  });

  it("reads each row's name as its header", () => {
    show(mixOf(SURGE), answer(SURGE_PLAN));
    const heads = screen.getAllByRole("rowheader").map((e) => e.textContent);
    expect(heads).toHaveLength(5);
    expect(heads[0]).toMatch(/^경주 목록/);
    expect(heads[4]).toBe("합계");
  });

  it("keeps the same inputs when an answer arrives", () => {
    const { answerWith } = show(mixOf(SHORT));
    const before = screen.getAllByRole("textbox");
    answerWith(answer(SHORT_PLAN));
    const after = screen.getAllByRole("textbox");
    expect(after).toHaveLength(before.length);
    after.forEach((el, i) => expect(el).toBe(before[i]));
  });

  it("puts flows that cannot be counted under their own heading, in starts", () => {
    const table: MixTable = {
      ...RACE_TABLE,
      flows: [...RACE_TABLE.flows, flowOf("대기열 확인", true)],
    };
    const values = SURGE.map((v) => [...v, 1]);
    const mix = mixOf(values, { rows: [...RACE_ROWS, { flow: "대기열 확인" }] });
    show(mix, answer(planOf(exact(values), [52_800, 223_200, 93_300, 32_100, 1_320])), table);
    const rows = screen.getAllByRole("row");
    const at = (text: string) => rows.indexOf(rowOf(text));
    expect(at("요청 수를 셀 수 없는 흐름")).toBe(at("합계") + 1);
    expect(at("대기열 확인")).toBe(at("합계") + 2);
    expect(rowOf("요청 수를 셀 수 없는 흐름")).toHaveTextContent("합계와 RPS에는 넣지 않습니다.");
    expect(rowOf("대기열 확인")).toHaveTextContent("초당 시작 횟수");
    expect(rowOf("대기열 확인")).toHaveTextContent("1,320번 시작");
    expect(rowOf("합계")).toHaveTextContent("870 RPS");
    expect(rowOf("합계")).toHaveTextContent("401,400건");
  });
});

describe("시점 하나", () => {
  it("has no point name, time or remove button", () => {
    show(one([40, 60, 5, 5]));
    expect(screen.getByRole("columnheader", { name: "처음부터 끝까지" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /지우기$/ })).toBeNull();
    expect(screen.queryByRole("textbox", { name: /번째 시점/ })).toBeNull();
    expect(screen.getByRole("textbox", { name: "구매하기 처음부터 끝까지" })).toHaveValue("5");
  });
});

describe("비율로 적은 표", () => {
  const share = (values: number[], total_rps = 200) =>
    one(values, {
      entry: "share",
      points: [{ name: "", at_seconds: 0, total_rps, values }],
    });

  it("starts with the total, shows requests per second and says how the sum is fitted", () => {
    show(share([20, 40, 40, 20]));
    const rows = screen.getAllByRole("row");
    expect(within(rows[1]).getByRole("rowheader")).toHaveTextContent("전체 RPS");
    expect(screen.getByRole("textbox", { name: "전체 RPS 처음부터 끝까지" })).toHaveValue("200");
    expect(rowOf("배당률 조회")).toHaveTextContent("초당 66.7번");
    expect(rowOf("합계")).toHaveTextContent("120 → 100%로 맞춤");
  });

  it("says 100% when the sum is already 100", () => {
    show(share([20, 40, 20, 20]));
    expect(cellTexts(rowOf("합계"))[1]).toBe("100%");
  });

  it("does not add up a column it cannot read", async () => {
    const { user } = show(share([20, 40, 20, 20]));
    const cell = screen.getByRole("textbox", { name: "구매하기 처음부터 끝까지" });
    await user.type(cell, "x");
    expect(cell).toHaveAttribute("aria-invalid", "true");
    expect(cell).toHaveAttribute("aria-describedby", "errors");
    expect(cellTexts(rowOf("합계"))[1]).toBe("–");
    expect(rowOf("경주 목록")).toHaveTextContent("–");
    expect(rowOf("경주 목록")).not.toHaveTextContent("초당");
  });
});

describe("잘못 적은 칸", () => {
  const invalid = () =>
    screen
      .getAllByRole("textbox")
      .filter((e) => e.getAttribute("aria-invalid") === "true")
      .map((e) => e.getAttribute("aria-label"));

  it("gives a cell its own words when the box below does not list its error", async () => {
    const { user } = show(mixOf(SURGE));
    const field = (name: string) => screen.getByRole("textbox", { name });
    for (const row of ["경주 목록", "배당률 조회", "구매하기", "구매 내역 조회"]) {
      await user.type(field(`${row} 발매 시작`), "x");
    }
    await user.type(field("4번째 시점 초"), "x");
    await user.type(field("5번째 시점 이름"), "\u202e");
    for (const row of ["경주 목록", "배당률 조회", "구매하기"]) {
      expect(field(`${row} 발매 시작`)).toHaveAttribute("aria-describedby", "errors");
    }
    expect(field("구매 내역 조회 발매 시작")).toHaveAccessibleDescription(
      "「발매 시작」 시점의 「구매 내역 조회」 값을 0에서 1,000,000 사이의 수로 적으세요.",
    );
    expect(field("4번째 시점 분")).toHaveAccessibleDescription(
      "「마감」 시점의 시각을 분과 초의 정수로 적으세요.",
    );
    expect(field("5번째 시점 이름")).toHaveAccessibleDescription(
      "5번째 시점의 이름에 쓸 수 없는 글자(제어·방향 제어·줄 구분 문자)가 있습니다.",
    );
  });

  it("marks both points at the same time", () => {
    show(
      mixOf(SURGE.slice(0, 2), {
        points: [
          { name: "가", at_seconds: 60, values: SURGE[0] },
          { name: "나", at_seconds: 60, values: SURGE[1] },
        ],
      }),
    );
    expect(invalid()).toEqual(["1번째 시점 분", "1번째 시점 초", "2번째 시점 분", "2번째 시점 초"]);
  });

  it("marks the values that add up to too much", () => {
    show(one([900_000, 0, 200_000, 0]));
    expect(invalid()).toEqual(["경주 목록 처음부터 끝까지", "구매하기 처음부터 끝까지"]);
  });

  it("marks ratios that are all zero under a total", () => {
    show(
      one([0, 0, 0, 0], {
        entry: "share",
        points: [{ name: "", at_seconds: 0, total_rps: 10, values: [0, 0, 0, 0] }],
      }),
    );
    expect(invalid()).toHaveLength(4);
  });

  it("marks a point name with a forbidden character", () => {
    const mix = mixOf(SURGE.slice(0, 2));
    mix.points[1].name = "마\u202e감";
    show(mix);
    expect(invalid()).toEqual(["2번째 시점 이름"]);
  });
});

describe("시점 더하고 지우기", () => {
  it("moves to the name of the added point", async () => {
    const { user, draft } = show(one([40, 60, 5, 5]));
    await user.click(screen.getByRole("button", { name: "+ 시점 추가" }));
    expect(draft().points).toHaveLength(2);
    expect(screen.getByRole("textbox", { name: "2번째 시점 이름" })).toHaveFocus();
  });

  it("moves to the neighbour's remove button, then to the add button", async () => {
    const { user } = show(mixOf(SURGE.slice(0, 3)));
    await user.click(screen.getByRole("button", { name: "발매 시작 지우기" }));
    expect(screen.getByRole("button", { name: "마감 5분 전 지우기" })).toHaveFocus();
    await user.click(screen.getByRole("button", { name: "마감 1분 전 지우기" }));
    expect(screen.getByRole("button", { name: "+ 시점 추가" })).toHaveFocus();
  });

  it("moves to the point before when the last one is removed", async () => {
    const { user } = show(mixOf(SURGE.slice(0, 3)));
    await user.click(screen.getByRole("button", { name: "마감 1분 전 지우기" }));
    expect(screen.getByRole("button", { name: "마감 5분 전 지우기" })).toHaveFocus();
  });

  it("stops at 100 points and says why", () => {
    const points = Array.from({ length: MAX_POINTS }, (_, i) => ({
      name: "",
      at_seconds: i * 60,
      values: [1, 1, 1, 1],
    }));
    show(mixOf([], { points }));
    const add = screen.getByRole("button", { name: "+ 시점 추가" });
    expect(add).toBeDisabled();
    expect(add).toHaveAccessibleDescription("시점은 100개까지 적을 수 있습니다.");
  });
});

describe("시각 순 정렬", () => {
  it("typing_continues_in_the_same_point_after_sorting", async () => {
    const { user, draft } = show(mixOf(SURGE));
    // 첫 시점이 맨 뒤로 간다.
    await user.clear(screen.getByRole("textbox", { name: "1번째 시점 분" }));
    await user.type(screen.getByRole("textbox", { name: "1번째 시점 분" }), "20");
    const second = screen.getByRole("textbox", { name: "2번째 시점 이름" });
    await user.click(second);
    await waitFor(() => expect(names()[4]).toBe("발매 시작"));
    expect(second).toHaveFocus();
    await user.keyboard("!");
    expect(draft().points.map((p) => p.name)).toEqual([
      "마감 5분 전!",
      "마감 1분 전",
      "마감",
      "마감 1분 뒤",
      "발매 시작",
    ]);

    // 맨 뒤 시점이 앞으로 와서, 누른 칸이 든 열이 DOM에서 옮겨진다.
    await user.clear(screen.getByRole("textbox", { name: "5번째 시점 분" }));
    await user.type(screen.getByRole("textbox", { name: "5번째 시점 분" }), "1");
    const moved = screen.getByRole("textbox", { name: "구매하기 마감 1분 전" }) as HTMLInputElement;
    await user.click(moved);
    moved.setSelectionRange(1, 2);
    await waitFor(() => expect(names()[0]).toBe("발매 시작"));
    expect(moved).toHaveFocus();
    expect([moved.selectionStart, moved.selectionEnd]).toEqual([1, 2]);
    await user.keyboard("7");
    expect(draft().points.map((p) => [p.name, p.cells[2].text])).toEqual([
      ["발매 시작", "5"],
      ["마감 5분 전!", "20"],
      ["마감 1분 전", "170"],
      ["마감", "300"],
      ["마감 1분 뒤", "0"],
    ]);
  });

  it("waits while moving between the minute and second of one point", async () => {
    const { user } = show(mixOf(SURGE));
    const min = screen.getByRole("textbox", { name: "1번째 시점 분" });
    await user.clear(min);
    await user.type(min, "20");
    await user.tab();
    expect(screen.getByRole("textbox", { name: "1번째 시점 초" })).toHaveFocus();
    await new Promise((r) => setTimeout(r, 20));
    expect(names()[0]).toBe("발매 시작");
    await user.tab();
    await waitFor(() => expect(names()[4]).toBe("발매 시작"));
    expect(screen.getByRole("button", { name: "발매 시작 지우기" })).toHaveFocus();
  });

  it("brings the focused cell back into view when its column moved away", async () => {
    const seen = vi.fn();
    Object.defineProperty(HTMLElement.prototype, "scrollIntoView", {
      configurable: true,
      value(this: HTMLElement) {
        seen(this.getAttribute("aria-label"));
      },
    });
    try {
      const { user } = show(mixOf(SURGE));
      await user.clear(screen.getByRole("textbox", { name: "1번째 시점 분" }));
      await user.type(screen.getByRole("textbox", { name: "1번째 시점 분" }), "20");
      await user.tab();
      await user.tab();
      await waitFor(() => expect(names()[4]).toBe("발매 시작"));
      expect(seen.mock.calls).toEqual([["발매 시작 지우기"]]);
    } finally {
      Reflect.deleteProperty(HTMLElement.prototype, "scrollIntoView");
    }
  });

  it("does not move columns under a pressed button", async () => {
    const { user, draft } = show(mixOf(SURGE));
    await user.clear(screen.getByRole("textbox", { name: "1번째 시점 분" }));
    await user.type(screen.getByRole("textbox", { name: "1번째 시점 분" }), "20");
    const remove = screen.getByRole("button", { name: "마감 지우기" });
    await user.pointer({ keys: "[MouseLeft>]", target: remove });
    await new Promise((r) => setTimeout(r, 20));
    expect(names()[0]).toBe("발매 시작");
    await user.pointer({ keys: "[/MouseLeft]", target: remove });
    await waitFor(() => expect(names().at(-1)).toBe("발매 시작"));
    expect(draft().points.map((p) => p.name)).toEqual([
      "마감 5분 전",
      "마감 1분 전",
      "마감 1분 뒤",
      "발매 시작",
    ]);
  });
});

describe("줄 이름", () => {
  it("names every merged step in the title and splits them", async () => {
    const { user, draft } = show(mixOf(SURGE), answer(SURGE_PLAN));
    const row = rowOf("배당률 조회");
    expect(row).toHaveTextContent("스텝 2개를 합침 · 나누기");
    expect(within(row).getByRole("rowheader")).toHaveAttribute(
      "title",
      "배당률 조회\nGET {{base}}/odds\n구매 전 배당률\nGET {{base}}/odds?from=bet",
    );
    await user.click(screen.getByRole("button", { name: "배당률 조회 나누기" }));
    expect(draft().rows).toHaveLength(5);
    // 나눈 줄에서 이어서 다시 합칠 수 있다.
    const merge = within(rowOf("배당률 조회")).getByRole("button", {
      name: "「구매 전 배당률」과 하나로 합치기",
    });
    expect(merge).toHaveFocus();
    await user.click(merge);
    expect(draft().rows).toHaveLength(4);
    expect(screen.getByRole("button", { name: "배당률 조회 나누기" })).toHaveFocus();
  });

  it("merges into the upper row from either side", async () => {
    const table = tableOf([
      stepInfo("a", "/search?type=horse", [1], "마명 검색"),
      stepInfo("b", "/search?type=jockey", [1], "기수 검색"),
    ]);
    const rows = [
      { steps: [{ id: "a", url: "GET /search?type=horse" }] },
      { steps: [{ id: "b", url: "GET /search?type=jockey" }] },
    ];
    const { user, draft } = show(one([30, 20], { rows }), answer(null), table);
    await user.click(screen.getByRole("button", { name: "「마명 검색」과 하나로 합치기" }));
    expect(draft().rows[0]).toMatchObject({ steps: [{ id: "a" }, { id: "b" }] });
    expect(draft().points[0].cells[0].text).toBe("50");
  });

  it("marks a request that is new in the scenario", () => {
    const draft = draftFromMix(one([1, 1, 1, 1]));
    const row = draft.rows[0];
    if (row.kind === "steps") draft.rows[0] = { ...row, isNew: true };
    render(
      <Holder draft={draft}>
        {(form) => <MixTargetTable form={form} preview={answer(null)} errorId="e" />}
      </Holder>,
    );
    expect(rowOf("경주 목록")).toHaveTextContent("새로 생긴 요청");
    expect(rowOf("구매하기")).not.toHaveTextContent("새로 생긴 요청");
  });
});

describe("첫 열의 폭", () => {
  const POINT = 140;
  /** 첫 열의 시작이 상자 안쪽 여백만큼 들어가 있는가 — 넓을 때만. */
  const inset = (w: { width: number; narrow: boolean }) => (w.narrow ? 0 : 14);

  it("자리가 있으면 222이고, 좁으면 첫 시점 열이 다 보이고 다음 열이 20px 넘게 보인다", () => {
    expect(nameColumn(1068)).toEqual({ width: 222, narrow: false });
    expect(nameColumn(0)).toEqual({ width: 222, narrow: false }); // 아직 재지 않음
    for (let box = 256; box <= 1068; box++) {
      const w = nameColumn(box);
      expect(box - inset(w) - w.width - POINT).toBeGreaterThanOrEqual(20);
      expect(w.width).toBeLessThanOrEqual(222);
    }
  });

  it("더 좁으면 첫 시점 열을 먼저 지킨다", () => {
    for (let box = 212; box < 256; box++) {
      const w = nameColumn(box);
      expect(box - w.width - POINT).toBeGreaterThanOrEqual(0);
      expect(w.width).toBeGreaterThanOrEqual(72);
    }
  });

  it("화면이 아니라 표 상자의 폭을 잰다", () => {
    const width = vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(272);
    show(mixOf(SURGE));
    const box = screen.getByRole("table").parentElement!;
    expect(box.style.getPropertyValue("--name-width")).toBe(`${nameColumn(272).width}px`);
    width.mockRestore();
  });
});

describe("큰 표", () => {
  const ROWS = 60;
  const COLS = 100;
  const bigTable = tableOf(
    Array.from({ length: ROWS }, (_, k) => stepInfo(`s${k}`, `/r${k}`, [1], `요청${k}`)),
  );
  const big: RequestMix = {
    entry: "rate",
    rows: Array.from({ length: ROWS }, (_, k) => ({ steps: [{ id: `s${k}`, url: `GET /r${k}` }] })),
    points: Array.from({ length: COLS }, (_, i) => ({
      name: `점${i}`,
      at_seconds: i * 60,
      values: Array.from({ length: ROWS }, () => i),
    })),
    repeat: 1,
  };

  afterEach(() => vi.restoreAllMocks());

  /** jsdom에는 배치가 없다 — 첫 열 222, 머리 80, 줄마다 63px로 둔다. */
  function layout() {
    vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(1068);
    vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(600);
    vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockReturnValue(222);
    vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockImplementation(function (
      this: HTMLElement,
    ) {
      return this.tagName === "THEAD" ? 80 : 63;
    });
    vi.spyOn(HTMLElement.prototype, "offsetTop", "get").mockImplementation(function (
      this: HTMLElement,
    ) {
      const pos = this.dataset.pos;
      return pos === undefined ? 0 : 80 + Number(pos) * 63;
    });
  }
  const has = (row: number, col: number) => screen.queryByLabelText(`요청${row} 점${col}`) !== null;

  it("draws only the cells in view, keeps every row name and the edges reachable by Tab", () => {
    layout();
    show(big, answer(null), bigTable);
    expect(screen.getAllByText(/^요청\d+$/)).toHaveLength(ROWS);
    expect(document.querySelectorAll("input").length).toBeLessThan(400);
    expect(has(0, 0)).toBe(true);
    expect(has(3, 3)).toBe(true);
    expect(has(3, 99)).toBe(true); // 줄 끝에서 Tab이 다음 줄 처음으로 간다
    expect(has(59, 99)).toBe(true);
    expect(has(3, 50)).toBe(false);
    expect(has(30, 3)).toBe(false);
    // 빈 자리는 열을 건너뛰지 않는다.
    for (const tr of screen.getAllByRole("row")) {
      const span = [...tr.children].reduce((n, c) => n + (c as HTMLTableCellElement).colSpan, 0);
      expect(span).toBe(COLS + 2);
    }
  });

  it("keeps the focus on the neighbour when a point out of view is removed", async () => {
    layout();
    const { user, draft } = show(big, answer(null), bigTable);
    act(() => screen.getByRole("button", { name: "점3 지우기" }).focus());
    const box = screen.getByRole("table").parentElement!;
    box.scrollLeft = 50 * 140;
    fireEvent.scroll(box);
    await user.keyboard("{Enter}");
    expect(draft().points).toHaveLength(COLS - 1);
    expect(screen.getByRole("button", { name: "점4 지우기" })).toHaveFocus();
  });

  it("keeps room for a two-line note in a row whose cells are not drawn", () => {
    layout();
    const values = big.points.map((p) => p.values);
    const plan = planOf(
      values.map((v, i) => ({
        name: "",
        at_seconds: i * 60,
        targets: v,
        actual: v.map((n, k) => (i === 50 && k === 40 ? 999_999.94 : i === 50 && k === 41 ? 7 : n)),
        starts: [],
        ...(i === 50 ? { problem: { reasons: [], fixed: { values: v } } } : {}),
      })),
      [],
    );
    show(big, answer(plan), bigTable);
    expect(has(40, 50)).toBe(false);
    const height = (k: number) => within(rowOf(`요청${k}`)).getByRole("rowheader").style.height;
    expect([height(39), height(40), height(41)]).toEqual(["65px", "79px", "65px"]);
  });

  it("follows the scroll and never drops the cell being typed in", async () => {
    layout();
    const { user, draft } = show(big, answer(null), bigTable);
    const cell = screen.getByLabelText("요청3 점3");
    await user.click(cell);
    const box = screen.getByRole("table").parentElement!;
    box.scrollLeft = 50 * 140;
    box.scrollTop = 30 * 63;
    fireEvent.scroll(box);
    expect(has(32, 52)).toBe(true);
    expect(has(4, 5)).toBe(false);
    expect(cell).toHaveFocus();
    await user.keyboard("9");
    expect(draft().points[3].cells[3].text).toBe("39");
  });
});
