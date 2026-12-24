import { fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router-dom";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Profile, Report } from "../../../../api/schemas";
import { mixReportFixture, type MixFixture } from "../../../../report/__tests__/mixFixture";
import type { Scenario } from "../../../../scenario/model";
import { parseScenarioDoc } from "../../../../scenario/yamlDoc";
import { ReportView } from "../../ReportView";
import { MixReportSection } from "../MixReportSection";

vi.mock("../../../../api/hooks", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../../../api/hooks")>()),
  useRunJennifer: () => ({ data: null, isError: false }),
}));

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

const META = new Map([
  ["a", { id: "a", name: "목록 조회", method: "GET", url: "http://shop/list" }],
  ["b", { id: "b", name: "구매하기", method: "POST", url: "http://shop/buy" }],
]);

const reportOf = (f: MixFixture, over: Partial<Report> = {}): Report => ({
  ...BASE,
  ...f,
  ...over,
});

function show(f: MixFixture, over: Partial<Report> = {}, scenario: Scenario | null = null) {
  const view = render(
    <MixReportSection report={reportOf(f, over)} stepMeta={META} scenario={scenario} />,
  );
  return { user: userEvent.setup(), ...view };
}

const resultTable = () => screen.getByRole("table", { name: /^요청별(·구간별)? 결과$/ });
const heads = () => within(resultTable()).getAllByRole("columnheader");
const rowOf = (name: string | RegExp) =>
  within(resultTable()).getByRole("rowheader", { name }).closest("tr")!;
const cell = (tr: HTMLElement, at: number) => tr.children[at] as HTMLElement;
/** 칸 안의 줄마다의 글. */
const lines = (td: HTMLElement) => [...td.children].map((c) => c.textContent);

/** 줄 `rows`개 · 구간 `segments`개. 구간은 10초씩이고 `busy`번 구간의 목표가 두 배다. */
function wide(
  rows: number,
  segments: number,
  { busy = 2, errorsIn = null as number | null, id = "BIG" } = {},
): MixFixture {
  const f = mixReportFixture();
  const target = (s: number) => (s === busy ? 200 : 100);
  const errors = (s: number) => (s === errorsIn ? 5 : 0);
  const points = Array.from({ length: segments + 1 }, (_, i) => {
    const v = Array.from({ length: rows }, () => 10);
    return { name: `점${i}`, at_seconds: i * 10, targets: v, actual: v, starts: v };
  });
  const all = Array.from({ length: segments }, (_, s) => s);
  const sum = (of: (s: number) => number) => all.reduce((n, s) => n + of(s), 0);
  f.run = { ...f.run, id };
  f.request_mix = {
    ...f.request_mix,
    points,
    length_seconds: segments * 10,
    rows: Array.from({ length: rows }, (_, k) => ({
      row: { steps: [{ id: `s${k}`, name: `요청${k}` }] },
      target: sum(target),
      planned: sum(target),
      started: sum(target),
      sent: sum(target),
      errors: sum(errors),
      seconds: [],
    })),
    segments: all.map((s) => ({
      from: s,
      to: s + 1,
      start_seconds: s * 10,
      end_seconds: (s + 1) * 10,
      rows: Array.from({ length: rows }, () => ({
        target: target(s),
        planned: target(s),
        sent: target(s),
        errors: errors(s),
        p95_us: 1_000 * (s + 1),
      })),
    })),
  };
  f.run.ended_at = f.request_mix.started_at_ms! + segments * 10_000;
  return f;
}

describe("요청별·구간별 결과", () => {
  it("shows_target_and_sent_per_segment", () => {
    show(mixReportFixture());
    expect(screen.getByRole("heading", { name: "요청별 목표와 실제" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "요청별·구간별 결과" })).toBeInTheDocument();
    expect(
      screen.getByText((_, el) => el?.tagName === "P" && /^요청이 가장 몰린/.test(el.textContent!)),
    ).toHaveTextContent(
      "요청이 가장 몰린 구간은 「오픈 → 마감」입니다. 이 구간에서 목표 230번 가운데 220번을 보냈고 오류는 6번(2.7%)입니다. 응답이 가장 느린 요청은 「구매하기」이고 p95는 210 ms입니다.",
    );
    // 숫자와 단위는 다른 줄로 갈라지지 않는다.
    expect(screen.getByRole("region", { name: "요청별 목표와 실제" }).textContent).toContain(
      "p95는 210\u00a0ms입니다.",
    );
    expect(heads().map((h) => h.textContent)).toEqual([
      "요청",
      "전체20초",
      "평상시 → 오픈0초 – 10초",
      "가장 몰린 구간오픈 → 마감10초 – 20초",
    ]);

    // 긴 구간 이름은 네 줄까지만 보이고 나머지는 title로 본다.
    const name = within(heads()[3]).getByText("오픈 → 마감");
    expect(name).toHaveClass("line-clamp-4", "max-w-[240px]");
    expect(name).toHaveAttribute("title", "오픈 → 마감");

    const buy = cell(rowOf(/^구매하기/), 3);
    expect(lines(buy)).toEqual(["120번", "목표 130 · −10", "오류 6 (5%)", "p95 210 ms"]);
    expect(buy.children[1]).toHaveClass("text-amber-800");
    expect(buy.children[2]).toHaveClass("text-red-700");

    const list = cell(rowOf(/^목록 조회/), 3);
    expect(lines(list)).toEqual(["100번", "목표 100", "오류 0", "p95 40 ms"]);
    expect(list.children[1]).not.toHaveClass("text-amber-800");
    expect(list.children[2]).not.toHaveClass("text-red-700");

    const sum = cell(rowOf("모든 요청"), 1);
    expect(lines(sum)).toEqual(["350번", "목표 360 · −10", "오류 6 (1.7%)"]);
    expect(sum.children[1]).not.toHaveClass("text-amber-800");
    expect(rowOf(/^구매하기/)).toHaveTextContent("POST http://shop/buy");
  });

  it("starts on the request with most errors, then on the farthest one", async () => {
    const { user, unmount } = show(mixReportFixture());
    const pressed = () =>
      within(resultTable())
        .getAllByRole("button", { pressed: true })
        .map((b) => b.textContent);
    expect(pressed()).toEqual([expect.stringMatching(/^구매하기/)]);
    // 접근성 이름이 보이는 이름으로 시작하고, 무엇을 하는지로 끝난다.
    await user.click(screen.getByRole("button", { name: /^목록 조회.*그림에서 보기$/ }));
    expect(pressed()).toEqual([expect.stringMatching(/^목록 조회/)]);
    unmount();

    const far = mixReportFixture();
    far.request_mix.rows[1].errors = 0;
    show(far);
    expect(pressed()).toEqual([expect.stringMatching(/^구매하기/)]);
  });

  it("many_segments_start_folded", async () => {
    const { user, unmount } = show(wide(2, 11, { busy: 2, errorsIn: 7 }));
    expect(heads().map((h) => h.textContent)).toEqual([
      "요청",
      "전체1분 50초",
      "가장 몰린 구간점2 → 점320초 – 30초",
      "오류가 가장 많은 구간점7 → 점81분 10초 – 1분 20초",
    ]);
    const more = screen.getByRole("button", { name: "모든 구간 보기 (11개)" });
    expect(more).toHaveAttribute("aria-expanded", "false");
    await user.click(more);
    expect(heads()).toHaveLength(13);
    expect(screen.getByRole("button", { name: "구간 줄여 보기" })).toHaveAttribute(
      "aria-expanded",
      "true",
    );
    unmount();

    const same = show(wide(2, 11, { busy: 2, errorsIn: 2 }));
    expect(heads()).toHaveLength(3);
    same.unmount();

    show(wide(2, 5));
    expect(heads()).toHaveLength(7);
    expect(screen.queryByRole("button", { name: /구간 보기|구간 줄여/ })).toBeNull();
  });

  it("one_segment_has_no_segment_columns", () => {
    const f = mixReportFixture();
    const [first] = f.request_mix.segments;
    f.request_mix.points = f.request_mix.points.slice(0, 1);
    f.request_mix.segments = [
      { start_seconds: 0, end_seconds: 20, rows: first.rows.map((r) => ({ ...r })) },
    ];
    show(f);
    expect(screen.getByRole("heading", { name: "요청별 결과" })).toBeInTheDocument();
    expect(heads().map((h) => h.textContent)).toEqual(["요청", "전체20초"]);
  });

  it("flow_rows_stay_out_of_the_sum", () => {
    const f = mixReportFixture();
    f.request_mix.flows = ["상세 흐름"];
    f.request_mix.rows.push({
      row: { flow: 0 },
      target: 50,
      planned: 50,
      started: 40,
      sent: 40,
      seconds: [],
    });
    for (const g of f.request_mix.segments) g.rows.push({ target: 25, planned: 25 });
    show(f);
    const group = within(resultTable()).getByText("요청 수를 셀 수 없는 흐름").closest("tr")!;
    expect(group).toHaveTextContent(
      "합계에 넣지 않습니다. 구간마다 몇 번 시작했는지는 세지 않습니다.",
    );
    const flow = rowOf(/^상세 흐름/);
    expect(flow).toHaveTextContent("시작 횟수");
    expect(within(flow).queryByRole("button")).toBeNull();
    expect(lines(cell(flow, 1))).toEqual(["40번", "목표 50 · −10"]);
    expect(lines(cell(flow, 2))).toEqual(["목표 25"]);
    expect(lines(cell(rowOf("모든 요청"), 1))).toEqual([
      "350번",
      "목표 360 · −10",
      "오류 6 (1.7%)",
    ]);
    expect(lines(cell(rowOf("모든 요청"), 3))[1]).toBe("목표 230 · −10");
  });

  it("a scenario whose requests cannot be counted has starts only", () => {
    const f = mixReportFixture();
    f.request_mix.rows = [
      { row: { start: true }, target: 50, planned: 50, started: 50, sent: 50, seconds: [] },
    ];
    for (const g of f.request_mix.segments) g.rows = [{ target: 25, planned: 25, sent: 25 }];
    show(f);
    const group = within(resultTable()).getByText("요청 수를 셀 수 없는 시나리오").closest("tr")!;
    expect(group.children[1].textContent).toBe("합계에 넣지 않습니다.");
    expect(lines(cell(rowOf(/^시나리오 시작/), 2))).toEqual(["25번", "목표 25"]);
    expect(within(resultTable()).queryByText("모든 요청")).toBeNull();
    expect(screen.queryByText(/가장 몰린 구간|모든 요청이/)).toBeNull();
  });

  it("uncounted_requests_are_named", () => {
    const id = (n: number) => `01HX000000000000000000000${n}`;
    const http = (n: number, name: string) =>
      `{ id: "${id(n)}", name: ${name}, type: http, request: { method: GET, url: "http://x/${n}" }, assert: [] }`;
    const parsed = parseScenarioDoc(
      [
        "version: 1",
        "name: x",
        "cookie_jar: auto",
        "variables: {}",
        "steps:",
        `  - ${http(1, "늘 나감")}`,
        `  - id: "${id(2)}"`,
        "    name: 갈림",
        "    type: if",
        '    cond: { left: "1", op: eq, right: "1" }',
        "    then:",
        `      - ${http(3, "조건 조회")}`,
        `  - id: "${id(4)}"`,
        "    name: 되풀이",
        "    type: loop",
        "    repeat: 2",
        "    do:",
        `      - ${http(5, "안 나감")}`,
        "",
      ].join("\n"),
    );
    if (!("model" in parsed)) throw new Error("시나리오를 읽지 못했다");
    const scenario = structuredClone(parsed.model);
    const loop = scenario.steps[2];
    if (loop.type !== "loop") throw new Error("반복이 아니다");
    loop.repeat = 0;
    const { unmount } = show(mixReportFixture(), {}, scenario);
    expect(
      screen.getByText(
        "조건에 따라 나가는 횟수가 달라 목표가 없는 요청: 조건 조회. 실제 결과는 아래 스텝 표에 있습니다.",
      ),
    ).toBeInTheDocument();
    unmount();
    show(mixReportFixture(), {}, null);
    expect(screen.queryByText(/목표가 없는 요청/)).toBeNull();
  });

  it("uncounted requests with the same name carry their address", () => {
    const id = (n: number) => `01HX000000000000000000000${n}`;
    const http = (n: number, name: string) =>
      `      - { id: "${id(n)}", name: ${name}, type: http, request: { method: GET, url: "http://x/${n}" }, assert: [] }`;
    const parsed = parseScenarioDoc(
      [
        "version: 1",
        "name: x",
        "cookie_jar: auto",
        "variables: {}",
        "steps:",
        `  - id: "${id(1)}"`,
        "    name: 갈림",
        "    type: if",
        '    cond: { left: "1", op: eq, right: "1" }',
        "    then:",
        http(2, "조회"),
        http(3, "조회"),
        http(4, "확인"),
        "",
      ].join("\n"),
    );
    if (!("model" in parsed)) throw new Error("시나리오를 읽지 못했다");
    const meta = new Map(
      [2, 3, 4].map((n) => [
        id(n),
        { id: id(n), name: "", method: "GET", url: `http://shop/${n}` },
      ]),
    );
    render(
      <MixReportSection
        report={reportOf(mixReportFixture())}
        stepMeta={meta}
        scenario={parsed.model}
      />,
    );
    expect(screen.getByText(/목표가 없는 요청/)).toHaveTextContent(
      "목표가 없는 요청: 조회 (GET http://shop/2), 조회 (GET http://shop/3), 확인. 실제",
    );
  });

  it("the p95 note follows the sample", () => {
    const sample = (selected: "passed" | "failed") => ({
      sample: { selected, default: "passed", split: true } as Report["sample"],
    });
    const { unmount } = show(mixReportFixture(), sample("passed"));
    expect(
      screen.getByText(
        "p95는 통과한 요청의 응답 시간입니다. 응답을 받은 때로 세므로, 느린 응답은 다음 구간에 들어갈 수 있습니다.",
      ),
    ).toBeInTheDocument();
    unmount();
    const twice = mixReportFixture();
    twice.request_mix.repeat = 2;
    const failed = show(twice, sample("failed"));
    expect(
      screen.getByText(
        /^구간 숫자는 2번 반복을 합친 것입니다\. p95는 실패한 요청의 응답 시간입니다\./,
      ),
    ).toBeInTheDocument();
    // 절 제목 옆과 그림 제목 옆.
    expect(screen.getAllByText("실패한 요청")).toHaveLength(2);
    failed.unmount();
    show(mixReportFixture());
    expect(screen.getByText(/^p95는 모든 요청의 응답 시간입니다\./)).toBeInTheDocument();
  });

  describe("큰 표", () => {
    afterEach(() => vi.restoreAllMocks());

    /** jsdom에는 배치가 없다 — 첫 열 230, 머리 80, 줄마다 90px로 둔다. */
    function layout() {
      vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(1100);
      vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(640);
      vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockReturnValue(230);
      vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockImplementation(function (
        this: HTMLElement,
      ) {
        return this.tagName === "THEAD" ? 80 : 90;
      });
      vi.spyOn(HTMLElement.prototype, "offsetTop", "get").mockImplementation(function (
        this: HTMLElement,
      ) {
        return this.dataset.pos === undefined ? 0 : 80 + Number(this.dataset.pos) * 90;
      });
    }

    it("keeps a focused name clear of the sticky head", () => {
      layout();
      show(mixReportFixture());
      expect(resultTable().parentElement!.style.scrollPaddingTop).toBe("80px");
    });

    it("widens every segment column so that the largest numbers stay on one line", async () => {
      layout();
      const f = wide(40, 30);
      const day = { target: 864_000_000, planned: 864_000_000, sent: 0, errors: 0 };
      Object.assign(f.request_mix.segments[25].rows[0], day);
      const { user } = show(f);
      await user.click(screen.getByRole("button", { name: "모든 구간 보기 (30개)" }));
      const head = (name: string) => within(resultTable()).queryByText(name)?.closest("th") ?? null;
      const width = parseFloat(head("점1 → 점2")!.style.width);
      expect(width).toBeGreaterThan(200);

      const box = resultTable().parentElement!;
      box.scrollLeft = 25 * width;
      fireEvent.scroll(box);
      expect(head("점25 → 점26")!.style.width).toBe(`${width}px`);
      expect(head("점1 → 점2")).toBeNull();
      const row = rowOf(/^요청0/);
      const big = [...row.children].find((c) => /864,000,000/.test(c.textContent!)) as HTMLElement;
      expect(lines(big)[1]).toBe("목표 864,000,000 · −864,000,000");
      expect(big).toHaveClass("whitespace-nowrap");
      expect(big.style.maxWidth).toBe(`${width}px`);
      const gap = [...row.children].find((c) => (c as HTMLTableCellElement).colSpan > 1);
      const { colSpan, style } = gap as HTMLTableCellElement;
      expect(style.minWidth).toBe(`${colSpan * width}px`);
    });

    it("draws only the cells in view, and the name and whole-run cell of every row", async () => {
      layout();
      const ROWS = 40;
      const COLS = 30;
      const { user } = show(wide(ROWS, COLS));
      await user.click(screen.getByRole("button", { name: `모든 구간 보기 (${COLS}개)` }));
      const count = (text: string | RegExp) => within(resultTable()).queryAllByText(text).length;
      const trs = () => within(resultTable()).getAllByRole("row");
      const spans = () =>
        new Set(
          trs().map((tr) =>
            [...tr.children].reduce((n, c) => n + (c as HTMLTableCellElement).colSpan, 0),
          ),
        );
      expect(count(/^요청\d+$/)).toBe(ROWS);
      expect(count("3,100번")).toBe(ROWS); // 「전체」 칸
      expect(count("점5 → 점6")).toBe(1);
      expect(count("점25 → 점26")).toBe(0);
      expect(count("100번")).toBeLessThan(200);
      expect(spans()).toEqual(new Set([COLS + 2]));

      const box = resultTable().parentElement!;
      box.scrollLeft = 25 * 140;
      box.scrollTop = 30 * 90;
      fireEvent.scroll(box);
      expect(count("점25 → 점26")).toBe(1);
      expect(count("점5 → 점6")).toBe(0);
      expect(count("3,100번")).toBe(ROWS);
      expect(lines(cell(rowOf(/^요청32/), 1))[0]).toBe("3,100번");
      expect(spans()).toEqual(new Set([COLS + 2]));
    });
  });
});

describe("시간에 따른 목표와 실제", () => {
  const picture = () => screen.queryByRole("img", { name: /목표와 실제$/ });
  const chip = (name: string) => screen.getByRole("button", { name });

  it("table_name_opens_it_in_the_picture", async () => {
    const { user } = show(mixReportFixture());
    expect(picture()).toHaveAccessibleName("구매하기 목표와 실제");
    expect(chip("구매하기")).toHaveAttribute("aria-pressed", "true");
    await user.click(within(resultTable()).getByRole("button", { name: /^목록 조회/ }));
    expect(picture()).toHaveAccessibleName("목록 조회 목표와 실제");
    expect(chip("목록 조회")).toHaveAttribute("aria-pressed", "true");
    expect(chip("구매하기")).toHaveAttribute("aria-pressed", "false");
  });

  it("changing_the_sample_keeps_the_chosen_request", async () => {
    const page = (selected: "passed" | "failed") => (
      <MixReportSection
        report={reportOf(mixReportFixture(), {
          sample: { selected, default: "passed", split: true },
        })}
        stepMeta={META}
        scenario={null}
      />
    );
    const user = userEvent.setup();
    const { rerender } = render(page("passed"));
    await user.click(chip("목록 조회"));
    fireEvent.change(screen.getByRole("slider"), { target: { value: "4" } });
    expect(screen.queryByText("실패한 요청")).toBeNull();
    rerender(page("failed"));
    expect(picture()).toHaveAccessibleName("목록 조회 목표와 실제");
    expect(screen.getByRole("slider")).toHaveValue("4");
    const title = screen.getByRole("heading", { name: "시간에 따른 목표와 실제" });
    expect(within(title.parentElement!).getByText("실패한 요청")).toBeInTheDocument();
  });

  it("no_picture_without_a_start", () => {
    const f = mixReportFixture();
    delete f.request_mix.started_at_ms;
    const { unmount } = show(f);
    expect(picture()).toBeNull();
    expect(screen.queryByText("시간에 따른 목표와 실제")).toBeNull();
    unmount();

    const starts = mixReportFixture();
    starts.request_mix.rows = [
      { row: { start: true }, target: 50, planned: 50, started: 50, sent: 50, seconds: [] },
    ];
    for (const g of starts.request_mix.segments) {
      g.rows = [{ target: 25, planned: 25, sent: 25 }];
    }
    show(starts);
    expect(screen.queryByText("시간에 따른 목표와 실제")).toBeNull();
  });
});

describe("목표와 다른 까닭", () => {
  const reasonTable = () => screen.getByRole("table", { name: "목표와 다른 까닭" });
  const reasonRows = () =>
    within(reasonTable())
      .getAllByRole("row")
      .slice(1)
      .map((tr) => [...tr.children].map((c) => c.textContent));

  it("reasons_open_only_when_far", async () => {
    const { user, unmount } = show(mixReportFixture());
    const open = screen.getByRole("button", { name: "목표와 다른 까닭" });
    expect(open).toHaveAttribute("aria-expanded", "true");
    expect(reasonRows()).toEqual([["구매하기", "160", "–", "−5", "−5", "150"]]);
    expect(screen.getByText(/시작할 차례에 흐름을 시작하지 못했습니다\./)).toBeInTheDocument();
    await user.click(open);
    expect(screen.queryByRole("table", { name: "목표와 다른 까닭" })).toBeNull();
    unmount();

    const near = mixReportFixture();
    Object.assign(near.request_mix.rows[1], { started: 157, sent: 157 });
    const second = show(near);
    const folded = screen.getByRole("button", {
      name: "목표와 다른 까닭 · 가장 큰 차이는 구매하기 −3번",
    });
    expect(folded).toHaveAttribute("aria-expanded", "false");
    await second.user.click(folded);
    expect(reasonRows()).toEqual([["구매하기", "160", "–", "−3", "–", "157"]]);
    second.unmount();

    const equal = mixReportFixture();
    Object.assign(equal.request_mix.rows[1], { started: 160, sent: 160 });
    show(equal);
    expect(screen.getByText("모든 요청이 목표만큼 나갔습니다(차이 1번 이하).")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /목표와 다른 까닭/ })).toBeNull();
  });

  it("leaves no empty list when there is nothing to explain", () => {
    const f = mixReportFixture();
    Object.assign(f.request_mix.rows[1], { started: 180, sent: 180 });
    show(f);
    expect(reasonRows()).toEqual([["구매하기", "160", "–", "+20", "–", "180"]]);
    expect(screen.queryByRole("list")).toBeNull();
  });

  it("folding and unfolding keep the focus on the same button", async () => {
    const { user } = show(mixReportFixture());
    const button = screen.getByRole("button", { name: "목표와 다른 까닭" });
    button.focus();
    await user.keyboard("{Enter}");
    expect(button).toHaveAttribute("aria-expanded", "false");
    expect(button).toHaveAccessibleName("목표와 다른 까닭 · 가장 큰 차이는 구매하기 −10번");
    expect(button).toHaveFocus();
    await user.keyboard("{Enter}");
    expect(button).toHaveAttribute("aria-expanded", "true");
    expect(button).toHaveFocus();
    expect(reasonRows()).toHaveLength(1);
  });

  it("many_reasons_show_five", async () => {
    const f = wide(7, 2);
    [-2, -30, -4, -50, -6, -7, -80].forEach((d, k) => {
      const r = f.request_mix.rows[k];
      Object.assign(r, { started: r.sent + d, sent: r.sent + d });
    });
    const { user } = show(f);
    const names = () => reasonRows().map((r) => r[0]);
    expect(names()).toEqual(["요청6", "요청3", "요청1", "요청5", "요청4"]);
    const more = screen.getByRole("button", { name: "모두 보기 (7개)" });
    expect(more).toHaveAttribute("aria-expanded", "false");
    await user.click(more);
    expect(names()).toEqual(["요청0", "요청1", "요청2", "요청3", "요청4", "요청5", "요청6"]);
    const fewer = screen.getByRole("button", { name: "차이가 큰 5개만 보기" });
    expect(fewer).toHaveAttribute("aria-expanded", "true");
    await user.click(fewer);
    expect(names()).toHaveLength(5);
  });
});

describe("흐름별 시작 횟수", () => {
  const STARTS = [
    { flow: 0, name: "목록 보기", count: 30 },
    { flow: 1, name: "구매", count: 10 },
  ];

  it("flow_starts_without_targets", async () => {
    const user = userEvent.setup();
    const { run } = mixReportFixture();
    const { container } = render(
      <MixReportSection
        report={{ ...BASE, run, flow_starts: STARTS }}
        stepMeta={META}
        scenario={null}
      />,
    );
    const line = screen.getByRole("button", { name: "흐름별 시작 횟수 · 흐름 2개, 모두 40번" });
    expect(line).toHaveAttribute("aria-expanded", "false");
    expect(container.textContent).toBe("▸ 흐름별 시작 횟수 · 흐름 2개, 모두 40번");
    await user.click(line);
    const rows = within(screen.getByRole("table")).getAllByRole("row");
    expect(rows.map((tr) => [...tr.children].map((c) => c.textContent))).toEqual([
      ["흐름", "시작한 횟수", "비율"],
      ["목록 보기", "30번", "75%"],
      ["구매", "10번", "25%"],
    ]);
  });

  it("sits under the targets when the run has both", () => {
    show(mixReportFixture(), { flow_starts: STARTS });
    expect(screen.getByRole("heading", { name: "요청별 목표와 실제" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /^흐름별 시작 횟수/ })).toBeInTheDocument();
  });
});

describe("끝난 모양", () => {
  it("a_run_that_never_started_shows_zeros", () => {
    const f = mixReportFixture();
    f.run = { ...f.run, status: "failed" };
    delete f.request_mix.started_at_ms;
    for (const r of f.request_mix.rows) {
      Object.assign(r, { started: 0, sent: 0, errors: 0, seconds: [], stats: undefined });
    }
    for (const g of f.request_mix.segments) {
      for (const c of g.rows) Object.assign(c, { sent: 0, errors: 0, p95_us: undefined });
    }
    const { container } = show(f, { flow_starts: [{ flow: 0, name: "구매", count: 0 }] });
    expect(container).toHaveTextContent("부하가 시작되기 전에 실행이 끝났습니다.");
    expect(container.textContent).not.toMatch(/NaN|Infinity|undefined|[-−]0(?!\d)/);
    expect(lines(cell(rowOf(/^구매하기/), 1))).toEqual([
      "0번",
      "목표 160 · −160",
      "오류 0",
      "p95 –",
    ]);
    // 그림이 없는 run이라 「그림에서 보기」도 없다.
    expect(within(resultTable()).queryByRole("button")).toBeNull();
    expect(heads()[3]).toHaveTextContent("가장 몰리는 구간");
  });

  it("another_run_starts_fresh", async () => {
    const user = userEvent.setup();
    const profile = { vus: 0, ramp_up_seconds: 0, duration_seconds: 110 } as Profile;
    const page = (f: MixFixture) => (
      <MemoryRouter>
        <ReportView report={reportOf(f)} profile={profile} />
      </MemoryRouter>
    );
    const { rerender } = render(page(wide(12, 11, { id: "R1" })));
    await user.click(screen.getByRole("button", { name: /^요청11/ }));
    await user.click(screen.getByRole("button", { name: "모든 구간 보기 (11개)" }));
    rerender(page(wide(2, 11, { id: "R2" })));
    expect(rowOf(/^요청0/).querySelector("button")).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByRole("button", { name: "모든 구간 보기 (11개)" })).toBeInTheDocument();
  });
});
