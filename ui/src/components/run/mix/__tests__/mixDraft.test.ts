import { describe, expect, it } from "vitest";
import { RATE_MIX, SHARE_MIX, START_MIX } from "../../../../api/__tests__/requestMixFixtures";
import type { RequestMix } from "../../../../api/schemas";
import {
  addPoint,
  applyFixed,
  canSwitchEntry,
  inTimeOrder,
  cellOf,
  draftFromMix,
  draftShapeKey,
  initialMixDraft,
  limitText,
  mergeRows,
  mergeTarget,
  mixErrors,
  mixErrorText,
  mixFromDraft,
  overLimits,
  parseCell,
  pointLabel,
  pointLoad,
  pointRates,
  pointSum,
  removePoint,
  rowLabel,
  rowTexts,
  setCell,
  setEntry,
  setLength,
  setPointName,
  setPointTime,
  setRepeat,
  setTotal,
  sortPoints,
  splitRow,
  totalSeconds,
  type MixDraft,
  type MixError,
} from "../mixDraft";
import { flowOf, RACE, stepInfo, tableOf } from "./mixDraftFixtures";

const draftOf = (m: unknown): MixDraft => draftFromMix(m as RequestMix);
const rate = (rows: number, values: number[][], at: number[] = [0, 600]): MixDraft =>
  draftOf({
    entry: "rate",
    rows: Array.from({ length: rows }, (_, i) => ({ steps: [{ id: `s${i}`, url: "GET /a" }] })),
    points: values.map((v, i) => ({ name: "", at_seconds: at[i], values: v })),
    repeat: 1,
    ...(values.length === 1 ? { length_seconds: 600 } : {}),
  });
const kinds = (d: MixDraft) => mixErrors(d, RACE).map((e) => e.kind);
const rowIds = (d: MixDraft) =>
  d.rows.map((r) => (r.kind === "steps" ? r.steps.map((s) => s.id) : r.kind));
const cellValues = (d: MixDraft, i: number) => d.points[i].cells.map((c) => c.value);

describe("initialMixDraft", () => {
  it("initial_draft_runs_flows_equally", () => {
    const d = initialMixDraft(RACE);
    expect(d.entry).toBe("share");
    expect(d.points).toHaveLength(1);
    expect(d.points[0].total.value).toBe(100);
    expect(cellValues(d, 0)).toEqual([20, 40, 20, 20]);
    expect([d.lengthMin, d.lengthSec, d.repeat]).toEqual(["10", "0", "1"]);
    expect(totalSeconds(d)).toBe(600);
    expect(mixErrors(d, RACE)).toEqual([]);

    // 셀 수 없는 흐름 하나를 더하면 그 flow 줄은 20
    const withFlow = initialMixDraft(
      tableOf(
        [...RACE.steps.map((s) => ({ ...s, counts: [...s.counts!, 0] }))],
        [...RACE.flows, flowOf("대기열 확인", true)],
      ),
    );
    expect(withFlow.rows.at(-1)).toMatchObject({ kind: "flow", flow: "대기열 확인" });
    expect(cellValues(withFlow, 0)).toEqual([20, 40, 20, 20, 20]);

    const one = initialMixDraft(tableOf([stepInfo("A", "/a", [1])]));
    expect(one.entry).toBe("share");
    expect(cellValues(one, 0)).toEqual([100]);

    const flowsOnly = initialMixDraft(tableOf([], [flowOf("가", true), flowOf("나", true)]));
    expect(flowsOnly.entry).toBe("rate");
    expect(cellValues(flowsOnly, 0)).toEqual([50, 50]);

    const start = initialMixDraft({
      flows: [{ name: null, needsFlowRow: false }],
      needsStartRow: true,
      steps: [{ ...stepInfo("A", "/a", [1]), counts: null, uncounted: "if" }],
    });
    expect(start.entry).toBe("rate");
    expect(start.rows).toEqual([{ key: "start", kind: "start" }]);
    expect(cellValues(start, 0)).toEqual([100]);
  });

  it("same_address_steps_share_a_row", () => {
    const d = initialMixDraft(
      tableOf([
        stepInfo("A", "{{base}}/odds", [1]),
        stepInfo("B", "{{base}}/odds/", [1]),
        stepInfo("C", "{{base}}/odds?x=1", [1]),
      ]),
    );
    expect(rowIds(d)).toEqual([["A", "B"], ["C"]]);
    expect(mergeTarget(d, 1, tableOf([]))).toBe(0);
  });

  it("empty_scenario_has_no_rows", () => {
    const t = { flows: [{ name: null, needsFlowRow: false }], needsStartRow: true, steps: [] };
    const d = initialMixDraft(t);
    expect(d.rows).toEqual([]);
    expect(mixErrors(d, t).map((e) => e.kind)).toEqual(["no_steps"]);
  });
});

describe("cell text", () => {
  it("cell_text_becomes_the_number_a_person_means", () => {
    expect(parseCell("1,200", false).value).toBe(1200);
    expect(parseCell("30%", true).value).toBe(30);
    expect(parseCell("30%", false).value).toBeNull();
    expect(parseCell(" 7 ", false).value).toBe(7);
    expect(parseCell("", false).value).toBe(0);
    expect(parseCell(".5", false).value).toBe(0.5);
    for (const bad of ["-1", "abc", "1e999", "1000001", "0x10", "%"]) {
      expect(parseCell(bad, true).value, bad).toBeNull();
    }
    expect(parseCell("1000000", false).value).toBe(1_000_000);
    // 적은 글자는 그대로 남는다
    expect(parseCell("1,200", false).text).toBe("1,200");
  });

  it("cellOf_shows_two_decimals_and_keeps_the_value", () => {
    expect(cellOf(33.333333333333336)).toEqual({ text: "33.33", value: 33.333333333333336 });
    expect(cellOf(0.0012)).toEqual({ text: "0.0012", value: 0.0012 });
    expect(cellOf(0.001234).text).toBe("0.0012");
    expect(cellOf(0).text).toBe("0");
    expect(cellOf(40).text).toBe("40");
  });
});

describe("저장 모양", () => {
  it("untouched_config_round_trips", () => {
    const fraction = {
      entry: "share",
      rows: RATE_MIX.rows,
      points: [
        {
          name: "",
          at_seconds: 0,
          total_rps: 33.333333333333336,
          values: [33.333333333333336, 0.0012, 1],
        },
      ],
      repeat: 1,
      length_seconds: 90,
    };
    for (const m of [RATE_MIX, SHARE_MIX, START_MIX, fraction]) {
      expect(JSON.stringify(mixFromDraft(draftOf(m)))).toBe(JSON.stringify(m));
    }
    const d = draftOf(fraction);
    expect(d.points[0].cells.map((c) => c.text)).toEqual(["33.33", "0.0012", "1"]);
    expect(d.points[0].total.text).toBe("33.33");
    expect([d.lengthMin, d.lengthSec]).toEqual(["1", "30"]);
  });

  it("typing_the_same_text_keeps_the_exact_value", () => {
    const d = rate(1, [[33.333333333333336]]);
    expect(setCell(d, 0, 0, "33.33")).toBe(d);
  });

  it("saved_points_are_in_time_order", () => {
    const d = setPointTime(rate(1, [[1], [2]], [0, 600]), 0, "min", "20");
    expect(mixFromDraft(d).points.map((p) => p.at_seconds)).toEqual([600, 1200]);
  });
});

describe("계산", () => {
  it("rates_sum_and_load", () => {
    const d = draftOf(SHARE_MIX);
    expect(pointRates(d, 1)).toEqual([54, 486, 1]);
    expect(pointSum(d, 1)).toBe(540);
    expect(pointLoad(d, 1)).toBe(541);
    expect(pointSum(draftOf(RATE_MIX), 1)).toBe(540);
    expect(pointLoad(draftOf(RATE_MIX), 1)).toBe(541);
    expect(pointRates(setCell(d, 1, 0, "abc"), 1)[0]).toBe(0);
  });

  it("labels", () => {
    const d = setPointName(rate(1, [[1], [2]]), 1, "마감‮");
    expect(pointLabel(d, 0)).toBe("시점 1");
    expect(pointLabel(d, 1)).toBe("마감");
    expect(rowLabel(initialMixDraft(RACE).rows[0], RACE)).toEqual({
      name: "경주 목록",
      url: "GET {{base}}/races",
    });
    expect(rowLabel({ key: "f", kind: "flow", flow: "대기열" }, RACE)).toEqual({
      name: "대기열",
      url: null,
    });
    expect(rowLabel({ key: "start", kind: "start" }, RACE).url).toBeNull();
    expect(
      rowLabel({ key: "x", kind: "steps", steps: [{ id: "none", url: "GET /old" }] }, RACE),
    ).toEqual({ name: "GET /old", url: "GET /old" });
  });

  it("row names leave out direction characters but the address stays as saved", () => {
    const t = tableOf([
      stepInfo("A", "/a\u202E?p=1", [1], "목록\u202E"),
      stepInfo("B", "/a\u202E?p=2", [1], "상세\u2066"),
    ]);
    const { rows } = initialMixDraft(t);
    expect(rowTexts(rows, t)).toEqual([
      {
        name: "목록",
        url: "GET /a\u202E?p=1",
        title: "목록\nGET /a\u202E?p=1",
        mergeName: "상세",
      },
      {
        name: "상세",
        url: "GET /a\u202E?p=2",
        title: "상세\nGET /a\u202E?p=2",
        mergeName: "목록",
      },
    ]);
    expect(rowLabel({ key: "f", kind: "flow", flow: "대기열\u202E" }, t).name).toBe("대기열");
  });
});

describe("mixErrors", () => {
  const first = (d: MixDraft): MixError => mixErrors(d, RACE)[0];
  const base = () => rate(1, [[1], [2]]);

  it("one_of_each_kind", () => {
    expect(mixErrors(base(), RACE)).toEqual([]);
    expect(first(setCell(base(), 1, 0, "abc"))).toEqual({ kind: "cell", point: 1, row: 0 });
    const share = draftOf(SHARE_MIX);
    for (const t of ["", "abc"]) {
      expect(first(setTotal(share, 1, t))).toEqual({ kind: "total", point: 1 });
    }
    const zeroRatio = setCell(setCell(share, 0, 0, "0"), 0, 1, "0");
    expect(mixErrors(zeroRatio, RACE)).toContainEqual({ kind: "ratio_zero", point: 0 });
    expect(first(setPointTime(setPointTime(base(), 1, "min", ""), 1, "sec", ""))).toEqual({
      kind: "time",
      point: 1,
    });
    expect(kinds(setPointTime(base(), 1, "sec", "1.5"))).toEqual(["time"]);
    expect(kinds(setPointTime(base(), 1, "sec", ""))).toEqual([]);
    expect(first(setPointName(base(), 0, "가".repeat(101)))).toEqual({
      kind: "name",
      point: 0,
      issue: "long",
    });
    expect(kinds(setPointName(base(), 0, "가".repeat(100)))).toEqual([]);
    expect(first(setPointName(base(), 0, "a\nb"))).toEqual({
      kind: "name",
      point: 0,
      issue: "forbidden",
    });
    for (const repeat of ["", "0", "1001", "1.5"]) {
      expect(kinds({ ...base(), repeat }), repeat).toEqual(["repeat"]);
    }
    const one = rate(1, [[1]]);
    expect(kinds({ ...one, lengthMin: "0", lengthSec: "0" })).toEqual(["length"]);
    expect(kinds({ ...one, lengthMin: "", lengthSec: "" })).toEqual(["length"]);
    expect(kinds({ ...one, lengthMin: "", lengthSec: "5" })).toEqual([]);
  });

  it("same_time", () => {
    const d = setPointName(
      setPointName(rate(1, [[1], [2]], [540, 600]), 0, "마감 1분 전"),
      1,
      "마감",
    );
    const same = setPointTime(d, 0, "min", "10");
    const errors = mixErrors(same, RACE);
    expect(errors).toEqual([{ kind: "same_time", a: 0, b: 1 }]);
    expect(mixErrorText(errors[0], same)).toBe(
      "「마감 1분 전」과 「마감」의 시각이 둘 다 10분입니다. 하나를 바꾸세요.",
    );
  });

  it("all_zero", () => {
    const zero = rate(1, [[0], [0]]);
    expect(kinds(zero)).toEqual(["all_zero"]);
    expect(mixErrorText({ kind: "all_zero" }, zero)).toBe(
      "보낼 요청이 없습니다. 한 시점에는 0보다 큰 값을 적으세요.",
    );
    const share = setTotal(setTotal(draftOf(SHARE_MIX), 0, "0"), 1, "0");
    const noFlow = setCell(setCell(share, 0, 2, "0"), 1, 2, "0");
    expect(kinds(noFlow)).toEqual(["all_zero"]);
    // flow 줄에 값이 있으면 보낼 것이 있다
    expect(kinds(share)).toEqual([]);
    // 전체 0이고 비율도 0인 시점은 오류가 아니다
    const d = draftOf(SHARE_MIX);
    expect(kinds(setCell(setCell(setTotal(d, 0, "0"), 0, 0, "0"), 0, 1, "0"))).toEqual([]);
  });

  it("row_limit", () => {
    const d200 = rate(200, [Array.from({ length: 200 }, () => 1)]);
    expect(kinds(d200)).toEqual([]);
    const d201 = rate(201, [Array.from({ length: 201 }, () => 1)]);
    expect(kinds(d201)).toEqual(["too_many_rows"]);
    expect(mixErrorText({ kind: "too_many_rows" }, d201)).toBe(
      "요청이 200가지를 넘어 이 방식으로 실행할 수 없습니다.",
    );
  });

  it("point_limit", () => {
    const points = (n: number) => {
      const seconds = Array.from({ length: n }, (_, i) => i);
      return rate(
        1,
        seconds.map(() => [1]),
        seconds,
      );
    };
    expect(kinds(points(100))).toEqual([]);
    expect(kinds(points(101))).toEqual(["too_many_points"]);
    expect(mixErrorText({ kind: "too_many_points" }, points(101))).toBe(
      "시점이 100개를 넘어 이 방식으로 실행할 수 없습니다.",
    );
  });

  it("over_limits_reads_the_stored_mix_without_a_draft", () => {
    const stored = (rows: number, points: number): RequestMix => ({
      entry: "rate",
      rows: Array.from({ length: rows }, () => ({ start: true as const })),
      points: Array.from({ length: points }, (_, i) => ({ name: "", at_seconds: i, values: [] })),
      repeat: 1,
    });
    expect(overLimits(stored(200, 100))).toEqual([]);
    expect(overLimits(stored(201, 100))).toEqual([{ kind: "too_many_rows" }]);
    expect(overLimits(stored(200, 101))).toEqual([{ kind: "too_many_points" }]);
    expect(overLimits(stored(5000, 5000)).map(limitText)).toEqual([
      "요청이 200가지를 넘어 이 방식으로 실행할 수 없습니다.",
      "시점이 100개를 넘어 이 방식으로 실행할 수 없습니다.",
    ]);
  });

  it("names_in_messages_drop_control_and_direction_characters", () => {
    const dirty = tableOf([stepInfo("A", "/a", [1], "경\u0007주\u202e 목록")]);
    const d = setCell(initialMixDraft(dirty), 0, 0, "x");
    expect(mixErrorText({ kind: "cell", point: 0, row: 0 }, d, dirty)).toBe(
      "「경주 목록」 값을 0에서 1,000,000 사이의 수로 적으세요.",
    );
    const flow = {
      ...d,
      rows: [{ key: "f", kind: "flow" as const, flow: "대\u2066기열" }],
    };
    expect(mixErrorText({ kind: "cell", point: 0, row: 0 }, flow)).toBe(
      "「대기열」 값을 0에서 1,000,000 사이의 수로 적으세요.",
    );
  });

  it("sum_limit_counts_flow_rows", () => {
    expect(kinds(rate(2, [[999_999, 1]]))).toEqual([]);
    for (const m of [RATE_MIX, SHARE_MIX]) {
      const d = draftOf(m);
      const at =
        m.entry === "share"
          ? setTotal(d, 0, "999999")
          : setCell(setCell(d, 0, 0, "999999"), 0, 1, "0");
      expect(kinds(setCell(at, 0, 2, "1"))).toEqual([]);
      const over = setCell(at, 0, 2, "2");
      expect(mixErrors(over, RACE)).toEqual([{ kind: "sum", point: 0 }]);
    }
  });

  it("total_length_limit", () => {
    const d = rate(1, [[1]]);
    const at = (lengthSec: string) => ({ ...d, lengthMin: "0", lengthSec });
    expect(kinds(at("2678400"))).toEqual([]);
    expect(kinds(at("2678401"))).toEqual(["too_long"]);
    expect(kinds({ ...at("2678400"), repeat: "2" })).toEqual(["too_long"]);
  });

  it("every_kind_has_text", () => {
    const d = draftOf(SHARE_MIX);
    const errors: MixError[] = [
      { kind: "no_steps" },
      { kind: "cell", point: 0, row: 0 },
      { kind: "cell", point: 0, row: 2 },
      { kind: "total", point: 1 },
      { kind: "ratio_zero", point: 1 },
      { kind: "sum", point: 1 },
      { kind: "time", point: 1 },
      { kind: "name", point: 0, issue: "long" },
      { kind: "name", point: 0, issue: "forbidden" },
      { kind: "repeat" },
      { kind: "length" },
      { kind: "too_long" },
    ];
    for (const e of errors) expect(mixErrorText(e, d).length).toBeGreaterThan(5);
    expect(mixErrorText({ kind: "sum", point: 1 }, d)).toContain("「마감」");
    expect(mixErrorText({ kind: "cell", point: 0, row: 2 }, d)).toContain("「대기열 확인」");
  });
});

describe("편집", () => {
  it("draft_shape_key_follows_rows_and_points", () => {
    const d = draftOf(RATE_MIX);
    expect(draftShapeKey(setCell(d, 0, 0, "9"))).toBe(draftShapeKey(d));
    expect(draftShapeKey(removePoint(d, 0))).not.toBe(draftShapeKey(d));
    const swapped = sortPoints(setPointTime(d, 0, "min", "99"));
    expect(draftShapeKey(swapped)).not.toBe(draftShapeKey(d));
    // 지우고 더한 시점은 지운 시점의 key를 다시 쓰지 않는다
    expect(draftShapeKey(addPoint(removePoint(d, 1)))).not.toBe(draftShapeKey(d));
  });

  it("switching_entry_keeps_the_rates", () => {
    const d = draftOf(RATE_MIX);
    const share = setEntry(d, "share");
    const back = setEntry(share, "rate");
    for (const next of [share, back]) {
      for (const i of [0, 1]) {
        pointRates(next, i).forEach((v, k) => expect(v).toBeCloseTo(pointRates(d, i)[k], 9));
        expect(next.points[i].cells[2].value).toBe(1);
      }
    }
    expect(share.points[1].total.value).toBe(540);
    const zero = setEntry(rate(2, [[0, 0]]), "share");
    expect(cellValues(zero, 0)).toEqual([0, 0]);
    expect(pointRates(zero, 0)).toEqual([0, 0]);
    expect(setEntry(d, "rate")).toBe(d);
  });

  it("unreadable_amounts_are_not_converted", () => {
    const share = draftOf(SHARE_MIX);
    const zeroRatio = setCell(setCell(share, 0, 0, "0"), 0, 1, "0");
    const cases: MixDraft[] = [
      setCell(draftOf(RATE_MIX), 0, 0, "abc"),
      setTotal(share, 0, ""),
      setTotal(share, 0, "abc"),
      setCell(share, 1, 0, "abc"),
      zeroRatio,
      rate(2, [[800_000, 700_000]]),
      setTotal(share, 1, "999999.5"),
    ];
    for (const d of cases) {
      const other = d.entry === "share" ? "rate" : "share";
      expect(canSwitchEntry(d)).toBe(false);
      expect(setEntry(d, other)).toBe(d);
    }
    expect(canSwitchEntry(share)).toBe(true);
    expect(canSwitchEntry(draftOf(RATE_MIX))).toBe(true);
    // 횟수 방식의 전체 칸은 쓰지 않는 칸이다
    expect(canSwitchEntry(setTotal(draftOf(RATE_MIX), 0, "abc"))).toBe(true);
  });

  it("commas_are_only_thousands_separators", () => {
    expect(parseCell("1,200", false).value).toBe(1200);
    expect(parseCell("12,345.5", false).value).toBe(12345.5);
    expect(parseCell("1,000,000", false).value).toBe(1_000_000);
    expect(parseCell("1,200.5", false).value).toBe(1200.5);
    expect(parseCell("1,200%", true).value).toBe(1200);
    for (const bad of ["1,5", "1,20", "1,,200", "12,34", ",", ",5", "1200,", "0,500", "1.000,5"]) {
      expect(parseCell(bad, false).value, bad).toBeNull();
    }
    expect(parseCell("  ", false).value).toBe(0);
    // 시각·실행 시간·반복도 같다
    const d = rate(1, [[1], [2]]);
    expect(kinds(setPointTime(d, 1, "min", "1,5"))).toEqual(["time"]);
    expect(kinds({ ...d, repeat: "1,0" })).toEqual(["repeat"]);
    expect(mixFromDraft({ ...d, repeat: "1,000" }).repeat).toBe(1000);
    expect(kinds({ ...rate(1, [[1]]), lengthMin: "1,5" })).toEqual(["length"]);
  });

  it("broken_stored_config_does_not_throw", () => {
    const row = (id: string) => ({ steps: [{ id, url: "GET /a" }] });
    const make = (over: Record<string, unknown>) =>
      draftOf({
        entry: "rate",
        rows: [row("01A"), row("01B")],
        points: [{ name: "", at_seconds: 0, values: [1, 2] }],
        repeat: 1,
        length_seconds: 60,
        ...over,
      });
    const point = (values: number[]) => [{ name: "", at_seconds: 0, values }];
    const short = make({ points: point([1]) });
    expect(short.points[0].cells).toEqual([cellOf(1), { text: "", value: null }]);
    expect(kinds(short)).toContain("cell");
    const long = make({ points: point([1, 2, 3]) });
    expect(long.points[0].cells.map((c) => [c.text, c.value])).toEqual([
      ["1", null],
      ["2", null],
    ]);
    // 같은 글자를 다시 넣으면 읽힌다
    expect(setCell(long, 0, 0, "1").points[0].cells[0]).toEqual(cellOf(1));
    const noTotal = make({ entry: "share" });
    expect(noTotal.points[0].total).toEqual({ text: "", value: null });
    expect(kinds(noTotal)).toContain("total");
    const noPoints = make({ points: [] });
    expect(noPoints.points).toHaveLength(1);
    expect(kinds(noPoints)).toContain("cell");
    expect(addPoint(noPoints).points).toHaveLength(2);
    const empty = make({ rows: [], points: [] });
    expect(kinds(empty)).toEqual(["no_steps"]);
    const noSteps = make({ rows: [{ steps: [] }, row("01B")], points: point([1, -1]) });
    const bad = setCell(noSteps, 0, 0, "abc");
    for (const d of [short, long, noTotal, noPoints, empty, noSteps, bad]) {
      for (const e of mixErrors(d, RACE)) expect(mixErrorText(e, d)).not.toBe("");
      d.points.forEach((_, i) => pointRates(d, i));
      d.rows.forEach((r, i) => {
        rowLabel(r, RACE);
        mergeTarget(d, i, RACE);
      });
    }
  });

  it("out_of_range_stored_amounts_are_unreadable", () => {
    const rows = [{ steps: [{ id: "01A", url: "GET /a" }] }, { start: true as const }];
    const stored = (entry: "rate" | "share", values: number[], total?: number) =>
      draftOf({
        entry,
        rows,
        points: [
          { name: "", at_seconds: 0, values, ...(total === undefined ? {} : { total_rps: total }) },
        ],
        repeat: 1,
        length_seconds: 60,
      });
    const negative = stored("rate", [5, -1]);
    expect(negative.points[0].cells).toEqual([cellOf(5), { text: "-1", value: null }]);
    expect(kinds(negative)).toEqual(["cell"]);
    const big = stored("share", [1, 0], 2_000_000);
    expect(big.points[0].total).toEqual({ text: "2000000", value: null });
    expect(kinds(big)).toContain("total");
    expect(stored("rate", [Number.NaN, 1_000_000.5]).points[0].cells.map((c) => c.value)).toEqual([
      null,
      null,
    ]);
    expect(stored("rate", [0, 1_000_000]).points[0].cells.map((c) => c.value)).toEqual([
      0, 1_000_000,
    ]);
  });

  it("in_time_order", () => {
    const d = rate(1, [[1], [2]], [0, 600]);
    expect(inTimeOrder(d)).toBe(true);
    expect(inTimeOrder(setPointTime(d, 0, "min", "20"))).toBe(false);
    expect(inTimeOrder(setPointTime(d, 0, "min", "10"))).toBe(false);
    expect(inTimeOrder(setPointTime(d, 1, "sec", "x"))).toBe(false);
    expect(inTimeOrder(sortPoints(setPointTime(d, 0, "min", "20")))).toBe(true);
    expect(inTimeOrder(rate(1, [[1]]))).toBe(true);
  });

  it("added_point_copies_the_last_one", () => {
    const one = rate(1, [[7]]);
    const two = addPoint(one);
    expect(two.points).toHaveLength(2);
    expect([two.points[1].min, two.points[1].sec, two.points[1].name]).toEqual(["10", "0", ""]);
    expect(cellValues(two, 1)).toEqual([7]);
    const three = addPoint(setPointName(two, 1, "마감"));
    expect([three.points[2].min, three.points[2].sec, three.points[2].name]).toEqual([
      "11",
      "0",
      "",
    ]);
    expect(new Set(three.points.map((p) => p.key)).size).toBe(3);
    let many = three;
    for (let i = 0; i < 200; i++) many = addPoint(many);
    expect(many.points).toHaveLength(100);
  });

  it("repeat_and_length_take_the_typed_text", () => {
    const d = rate(1, [[1]]);
    expect(setRepeat(d, "3").repeat).toBe("3");
    expect(setRepeat(d, "1")).toBe(d);
    expect(setLength(d, "min", "7").lengthMin).toBe("7");
    expect(setLength(d, "sec", "30").lengthSec).toBe("30");
    expect(totalSeconds(setLength(setLength(d, "min", "7"), "sec", "30"))).toBe(450);
    expect(setLength(d, "min", "10")).toBe(d);
    expect(kinds(setLength(d, "min", "x"))).toEqual(["length"]);
  });

  it("removing_down_to_one_keeps_the_length", () => {
    const d = rate(1, [[1], [2]], [60, 750]);
    for (const i of [0, 1]) {
      const one = removePoint(d, i);
      expect([one.points[0].min, one.points[0].sec]).toEqual(["0", "0"]);
      expect(totalSeconds(one)).toBe(750);
    }
    expect(removePoint(removePoint(d, 0), 0).points).toHaveLength(1);
  });

  it("merge_adds_and_split_shares_by_starts", () => {
    const table = tableOf(
      [stepInfo("A", "/o?x=1", [1, 0]), stepInfo("B", "/o?x=2", [0, 1])],
      [flowOf("가"), flowOf("나")],
    );
    const d = draftOf({
      entry: "rate",
      rows: [
        { steps: [{ id: "A", url: "GET /o?x=1" }] },
        { steps: [{ id: "B", url: "GET /o?x=2" }] },
      ],
      points: [{ name: "", at_seconds: 0, values: [30, 60] }],
      repeat: 1,
      length_seconds: 10,
    });
    expect(mergeTarget(d, 0, table)).toBe(1);
    const merged = mergeRows(d, 0, 1);
    expect(rowIds(merged)).toEqual([["A", "B"]]);
    expect(cellValues(merged, 0)).toEqual([90]);
    expect(mergeTarget(merged, 0, table)).toBeNull();

    const split = splitRow(merged, 0, table, [[1, 2]]);
    expect(rowIds(split)).toEqual([["A"], ["B"]]);
    expect(cellValues(split, 0)).toEqual([30, 60]);
    expect(new Set(split.rows.map((r) => r.key)).size).toBe(2);

    // starts가 없으면 스텝별 횟수 합의 비
    expect(cellValues(splitRow(merged, 0, table, null), 0)).toEqual([45, 45]);
    // starts가 모두 0이어도 합은 그대로다
    expect(cellValues(splitRow(merged, 0, table, [[0, 0]]), 0)).toEqual([45, 45]);
  });

  it("split_goes_by_address_first_then_by_step", () => {
    const table = tableOf([
      stepInfo("A", "/o?x=1", [1]),
      stepInfo("B", "/o?x=1", [1]),
      stepInfo("C", "/o?x=2", [2]),
    ]);
    const d = mergeRows(initialMixDraft(table), 0, 1);
    expect(rowIds(d)).toEqual([["A", "B", "C"]]);
    const split = splitRow(d, 0, table, null);
    expect(rowIds(split)).toEqual([["A", "B"], ["C"]]);
    expect(cellValues(split, 0)).toEqual([50, 50]);
    expect(rowIds(splitRow(split, 0, table, null))).toEqual([["A"], ["B"], ["C"]]);
    expect(splitRow(split, 1, table, null)).toBe(split);
  });

  it("apply_fixed_in_share_changes_total_and_ratios", () => {
    const d = draftOf(SHARE_MIX);
    const values = [60.5, 486.1, 3];
    const next = applyFixed(d, [{ point: 1, values, total: 546.6 }]);
    expect(next.points[1].total.value).toBe(546.6);
    expect(next.points[1].cells[2].value).toBe(3);
    pointRates(next, 1).forEach((v, k) =>
      expect(Math.abs(v - values[k]) / values[k]).toBeLessThan(1e-12),
    );
    expect(next.points[0]).toBe(d.points[0]);
    const inRate = applyFixed(draftOf(RATE_MIX), [{ point: 0, values }]);
    expect(cellValues(inRate, 0)).toEqual(values);
  });
});
