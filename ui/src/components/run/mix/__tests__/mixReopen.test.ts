import { describe, expect, it } from "vitest";
import type { RequestMix } from "../../../../api/schemas";
import {
  draftFromMix,
  mixErrors,
  mixFromDraft,
  pointRates,
  setCell,
  type MixDraft,
} from "../mixDraft";
import { reopenMix } from "../mixReopen";
import type { MixTable } from "../mixTable";
import { flowOf, stepInfo, tableOf } from "./mixDraftFixtures";

const RACES = stepInfo("R", "{{base}}/races", [1], "경주 목록");
const ODDS = stepInfo("O", "{{base}}/odds", [1], "배당률 조회");
const NOTICE = stepInfo("N", "{{base}}/notices", [1], "공지");

const rowsOf = (...steps: (typeof RACES)[][]) =>
  steps.map((row) => ({ steps: row.map((s) => ({ id: s.id, url: `${s.method} ${s.url}` })) }));

const mixOf = (
  rows: unknown[],
  values: number[][],
  extra: Record<string, unknown> = {},
): MixDraft =>
  draftFromMix({
    entry: "rate",
    rows,
    points: values.map((v, i) => ({ name: "", at_seconds: i * 600, values: v })),
    repeat: 1,
    ...(values.length === 1 ? { length_seconds: 600 } : {}),
    ...extra,
  } as unknown as RequestMix);

const saved = (d: MixDraft, t: MixTable) => mixFromDraft(reopenMix(d, t).draft);
const notices = (d: MixDraft, t: MixTable) => reopenMix(d, t).notices;

describe("reopenMix", () => {
  it("nothing_changed", () => {
    const d = mixOf(rowsOf([RACES], [ODDS]), [[1, 2]]);
    const out = reopenMix(d, tableOf([RACES, ODDS]));
    expect(out.notices).toEqual([]);
    expect(out.draft).toEqual(d);
  });

  it("new_step_gets_a_zero_row", () => {
    const refund = stepInfo("F", "{{base}}/refunds", [1], "환불 신청", "POST");
    const d = mixOf(rowsOf([RACES]), [[5], [7]]);
    const t = tableOf([RACES, refund]);
    const out = reopenMix(d, t);
    expect(out.notices).toEqual(["「환불 신청」이 새로 생겼습니다. 목표 0으로 넣었습니다."]);
    expect(out.draft.rows[1]).toMatchObject({ kind: "steps", isNew: true });
    expect(saved(d, t).points.map((p) => p.values)).toEqual([
      [5, 0],
      [7, 0],
    ]);
    expect(saved(d, t).rows[1]).toEqual({ steps: [{ id: "F", url: "POST {{base}}/refunds" }] });
  });

  it("new_step_joins_the_row_with_its_address", () => {
    const again = stepInfo("R2", "{{base}}/races/", [1], "다시 보기");
    const d = mixOf(rowsOf([RACES]), [[5]]);
    const t = tableOf([RACES, again]);
    expect(notices(d, t)).toEqual(["「다시 보기」를 같은 주소의 「경주 목록」 줄에 넣었습니다."]);
    expect(saved(d, t).rows).toEqual([
      {
        steps: [
          { id: "R", url: "GET {{base}}/races" },
          { id: "R2", url: "GET {{base}}/races/" },
        ],
      },
    ]);
    expect(saved(d, t).points[0].values).toEqual([5]);
  });

  it("address_change_keeps_the_value", () => {
    const d = mixOf(rowsOf([RACES]), [[5]]);
    const t = tableOf([{ ...RACES, url: "{{base}}/v2/races" }]);
    expect(notices(d, t)).toEqual([
      "「경주 목록」의 주소가 바뀌었습니다: GET {{base}}/races → GET {{base}}/v2/races. 목표는 그대로 두었습니다.",
    ]);
    expect(saved(d, t)).toMatchObject({
      rows: [{ steps: [{ id: "R", url: "GET {{base}}/v2/races" }] }],
      points: [{ values: [5] }],
    });
  });

  it("removed_step_says_what_the_target_was", () => {
    const d = mixOf(rowsOf([RACES], [NOTICE]), [
      [1, 10],
      [1, 10],
    ]);
    const t = tableOf([RACES]);
    expect(notices(d, t)).toEqual([
      "「GET {{base}}/notices」가 시나리오에서 없어져 뺐습니다. 목표는 초당 10번이었습니다.",
    ]);
    expect(saved(d, t).rows).toHaveLength(1);
    expect(saved(d, t).points.map((p) => p.values)).toEqual([[1], [1]]);
    const varying = mixOf(rowsOf([RACES], [NOTICE]), [
      [1, 10],
      [1, 4],
    ]);
    expect(notices(varying, t)[0]).toContain("목표는 최고 초당 10번이었습니다.");
  });

  it("removed_step_in_share_is_told_as_a_rate", () => {
    const d = draftFromMix({
      entry: "share",
      rows: rowsOf([RACES], [NOTICE]),
      points: [{ name: "", at_seconds: 0, total_rps: 200, values: [95, 5] }],
      repeat: 1,
      length_seconds: 60,
    });
    const out = reopenMix(d, tableOf([RACES]));
    expect(out.notices[0]).toContain("목표는 초당 10번이었습니다.");
    expect(out.notices[1]).toBe("뺀 만큼 전체 RPS를 줄였습니다. 다른 요청의 양은 그대로입니다.");
    expect(out.draft.entry).toBe("share");
    expect(out.draft.points[0].total).toEqual({ text: "190", value: 190 });
    expect(out.draft.points[0].cells[0]).toBe(d.points[0].cells[0]);
    expect(pointRates(out.draft, 0)[0]).toBeCloseTo(pointRates(d, 0)[0], 9);
  });

  it("share_total_shrinks_only_where_the_removed_row_sent", () => {
    const d = draftFromMix({
      entry: "share",
      rows: rowsOf([RACES], [ODDS], [NOTICE]),
      points: [
        { name: "", at_seconds: 0, total_rps: 100, values: [3, 4, 0] },
        { name: "", at_seconds: 60, total_rps: 90, values: [10, 20, 60] },
        { name: "", at_seconds: 120, total_rps: 50, values: [0, 0, 7] },
      ],
      repeat: 1,
    });
    const unreadable = setCell(d, 1, 0, "abc");
    const t = tableOf([RACES, ODDS]);
    const out = reopenMix(d, t).draft;
    expect(out.points[0].total).toBe(d.points[0].total);
    expect(out.points[2].total.value).toBe(0);
    for (const i of [0, 1, 2]) {
      pointRates(out, i).forEach((v, k) => expect(v).toBeCloseTo(pointRates(d, i)[k], 9));
    }
    expect(mixErrors(out, t)).toEqual([]);
    expect(reopenMix(unreadable, t).draft.points[1].total).toBe(unreadable.points[1].total);
  });

  it("share_note_only_when_a_total_changed", () => {
    const d = draftFromMix({
      entry: "share",
      rows: rowsOf([RACES], [NOTICE]),
      points: [{ name: "", at_seconds: 0, total_rps: 200, values: [100, 0] }],
      repeat: 1,
      length_seconds: 60,
    });
    expect(notices(d, tableOf([RACES]))).toHaveLength(1);
  });

  it("unreadable_points_are_left_out_of_the_removed_target", () => {
    const d = mixOf(rowsOf([RACES], [NOTICE]), [
      [1, 4],
      [1, 9],
    ]);
    const t = tableOf([RACES]);
    expect(notices(setCell(d, 1, 1, "abc"), t)).toEqual([
      "「GET {{base}}/notices」가 시나리오에서 없어져 뺐습니다. 목표는 초당 4번이었습니다.",
    ]);
    expect(notices(setCell(setCell(d, 0, 1, "abc"), 1, 1, "x"), t)).toEqual([
      "「GET {{base}}/notices」가 시나리오에서 없어져 뺐습니다.",
    ]);
  });

  const sharePoints = (points: { name: string; typed?: [number, string] }[]) => {
    let d = draftFromMix({
      entry: "share",
      rows: rowsOf([RACES], [ODDS], [NOTICE]),
      points: points.map((p, i) => ({
        name: p.name,
        at_seconds: i * 60,
        total_rps: 90,
        values: [10, 20, 60],
      })),
      repeat: 1,
      ...(points.length === 1 ? { length_seconds: 600 } : {}),
    } as unknown as RequestMix);
    points.forEach((p, i) => {
      if (p.typed) d = setCell(d, i, p.typed[0], p.typed[1]);
    });
    return d;
  };
  const GONE = "「GET {{base}}/notices」가 시나리오에서 없어져 뺐습니다.";
  const two = tableOf([RACES, ODDS]);

  it("uncut_point_is_named_beside_the_cut_ones", () => {
    const d = sharePoints([{ name: "" }, { name: "마감", typed: [0, "abc"] }]);
    const out = reopenMix(d, two);
    expect(out.notices).toEqual([
      `${GONE} 목표는 초당 60번이었습니다.`,
      "「마감」 시점은 읽지 못한 값이 있어 전체 RPS를 줄이지 못했습니다. 전체 RPS를 확인하세요.",
      "나머지 시점은 뺀 만큼 전체 RPS를 줄였습니다. 다른 요청의 양은 그대로입니다.",
    ]);
    expect(out.draft.points[0].total.value).toBe(30);
    expect(out.draft.points[1].total).toBe(d.points[1].total);
  });

  it("single_uncut_point_has_no_name", () => {
    const uncut = "읽지 못한 값이 있어 전체 RPS를 줄이지 못했습니다. 전체 RPS를 확인하세요.";
    expect(notices(sharePoints([{ name: "마감", typed: [0, "abc"] }]), two)).toEqual([GONE, uncut]);
    // 뺀 줄의 비율을 못 읽어도 알린다
    expect(notices(sharePoints([{ name: "", typed: [2, "abc"] }]), two)).toEqual([GONE, uncut]);
    // 뺀 줄의 비율이 0이면 줄일 것이 없었다
    expect(
      notices(setCell(sharePoints([{ name: "", typed: [0, "abc"] }]), 0, 2, "0"), two),
    ).toEqual([GONE]);
  });

  it("uncut_points_past_three_are_counted", () => {
    const bad: [number, string] = [0, "abc"];
    const d = sharePoints([
      { name: "" },
      { name: "마감", typed: bad },
      { name: "", typed: bad },
      { name: "끝", typed: bad },
      { name: "밤", typed: bad },
    ]);
    expect(notices(d, two)[1]).toBe(
      "「마감」, 「시점 3」, 「끝」 외 1개 시점은 읽지 못한 값이 있어 전체 RPS를 줄이지 못했습니다. 전체 RPS를 확인하세요.",
    );
  });

  it("broken_stored_config_is_fitted_without_throwing", () => {
    const t = tableOf([RACES]);
    for (const d of [
      mixOf([], []),
      mixOf([{ steps: [] }], [[1]]),
      mixOf(rowsOf([RACES], [NOTICE]), [[1]]),
      mixOf(rowsOf([NOTICE]), [[1, 2]], { entry: "share" }),
    ]) {
      const out = reopenMix(d, t);
      expect(out.draft.points.every((p) => p.cells.length === out.draft.rows.length)).toBe(true);
    }
    expect(notices(mixOf([{ steps: [] }, ...rowsOf([RACES])], [[0, 5]]), t)).toEqual([
      "스텝이 없는 줄을 뺐습니다. 목표는 초당 0번이었습니다.",
    ]);
  });

  it("two_new_steps_with_one_name_are_told_twice", () => {
    const a = stepInfo("X", "/x", [1], "조회");
    const b = stepInfo("Y", "/y", [1], "조회");
    expect(notices(mixOf(rowsOf([RACES]), [[5]]), tableOf([RACES, a, b]))).toHaveLength(2);
  });

  it("share_without_request_rows_becomes_rate", () => {
    const d = draftFromMix({
      entry: "share",
      rows: [...rowsOf([NOTICE]), { flow: "대기" }],
      points: [{ name: "", at_seconds: 0, total_rps: 100, values: [50, 3] }],
      repeat: 1,
      length_seconds: 60,
    });
    const t = tableOf([], [flowOf("대기", true)]);
    const out = reopenMix(d, t);
    expect(out.draft.entry).toBe("rate");
    expect(saved(d, t)).toEqual({
      entry: "rate",
      rows: [{ flow: "대기" }],
      points: [{ name: "", at_seconds: 0, values: [3] }],
      repeat: 1,
      length_seconds: 60,
    });
    expect(mixErrors(out.draft, t)).toEqual([]);
  });

  it("moved_into_if_or_while", () => {
    const d = mixOf(rowsOf([RACES], [NOTICE]), [[1, 10]]);
    for (const uncounted of ["if", "while"] as const) {
      const t = tableOf([RACES, { ...NOTICE, counts: null, uncounted }]);
      expect(notices(d, t)).toEqual([
        "「공지」는 조건에 따라 나가는 횟수가 달라져 뺐습니다. 목표는 초당 10번이었습니다.",
      ]);
      expect(saved(d, t).rows).toHaveLength(1);
    }
    const never = tableOf([RACES, { ...NOTICE, counts: null, uncounted: "never" }]);
    expect(notices(d, never)[0]).toContain("반복 횟수가 0이라");
  });

  it("one_of_a_merged_row_leaves_and_the_row_keeps_its_value", () => {
    const d = mixOf(rowsOf([RACES, NOTICE]), [[10]]);
    const t = tableOf([RACES]);
    expect(notices(d, t)).toEqual([
      "「GET {{base}}/notices」가 시나리오에서 없어져 뺐습니다. 「경주 목록」 줄의 목표는 그대로 두었습니다.",
    ]);
    expect(saved(d, t).points[0].values).toEqual([10]);
  });

  it("merged_step_with_another_path_is_detached", () => {
    const second = stepInfo("O2", "{{base}}/odds/", [1], "배당률 다시");
    const d = mixOf(rowsOf([ODDS, second]), [[10]]);
    const t = tableOf([ODDS, { ...second, url: "{{base}}/live" }]);
    expect(notices(d, t)).toEqual([
      "「배당률 다시」의 주소가 바뀌었습니다: GET {{base}}/odds/ → GET {{base}}/live. 합친 줄에서 떼어 목표 0인 새 줄에 넣었습니다.",
    ]);
    expect(saved(d, t).rows).toEqual([
      { steps: [{ id: "O", url: "GET {{base}}/odds" }] },
      { steps: [{ id: "O2", url: "GET {{base}}/live" }] },
    ]);
    expect(saved(d, t).points[0].values).toEqual([10, 0]);
  });

  it("merged_step_with_another_query_stays", () => {
    const second = stepInfo("O2", "{{base}}/odds/", [1], "배당률 다시");
    const d = mixOf(rowsOf([ODDS, second]), [[10]]);
    const t = tableOf([ODDS, { ...second, url: "{{base}}/odds?type=win" }]);
    expect(notices(d, t)).toEqual([
      "「배당률 다시」의 주소가 바뀌었습니다: GET {{base}}/odds/ → GET {{base}}/odds?type=win. 목표는 그대로 두었습니다.",
    ]);
    expect(saved(d, t).rows).toHaveLength(1);
  });

  it("merged_steps_that_move_together_stay_together", () => {
    const second = stepInfo("O2", "{{base}}/odds/", [1], "배당률 다시");
    const d = mixOf(rowsOf([ODDS, second]), [[10]]);
    const t = tableOf([
      { ...ODDS, url: "{{base}}/v2/odds" },
      { ...second, url: "{{base}}/v2/odds" },
    ]);
    expect(saved(d, t).rows).toHaveLength(1);
    expect(notices(d, t)).toHaveLength(2);
  });

  it("api_made_row_with_two_paths_is_left_alone", () => {
    const d = mixOf(rowsOf([RACES, ODDS]), [[10]]);
    const out = reopenMix(d, tableOf([RACES, ODDS]));
    expect(out.notices).toEqual([]);
    expect(out.draft).toEqual(d);
  });

  it("flow_rows_follow_the_flows", () => {
    const d = mixOf([...rowsOf([RACES]), { flow: "대기" }], [[5, 3]]);
    const renamed = tableOf([RACES], [flowOf("목록"), flowOf("대기열", true)]);
    expect(notices(d, renamed)).toEqual([
      "「대기열」 흐름의 줄을 목표 0으로 넣었습니다.",
      "「대기」 흐름이 없어져 그 줄을 뺐습니다. 목표는 초당 3번 시작이었습니다.",
    ]);
    expect(saved(d, renamed).rows).toEqual([
      { steps: [{ id: "R", url: "GET {{base}}/races" }] },
      { flow: "대기열" },
    ]);
    expect(saved(d, renamed).points[0].values).toEqual([5, 0]);
    const countable = tableOf([RACES], [flowOf("목록"), flowOf("대기")]);
    expect(notices(d, countable)).toEqual([
      "「대기」 흐름에 요청 수를 셀 수 있는 요청이 생겨 그 흐름 줄을 뺐습니다. 목표는 초당 3번 시작이었습니다.",
    ]);
  });

  it("notices_drop_control_and_direction_characters_from_names", () => {
    const dirty = (id: string, url: string, name: string) =>
      stepInfo(id, url, [1], `${name}\u202e\u0007`);
    const d = mixOf(
      [
        ...rowsOf([dirty("A", "/a", "가"), dirty("B", "/a", "나")]),
        { steps: [{ id: "GONE", url: "GET /go\u2066ne" }] },
        { flow: "대\u202e기" },
      ],
      [[1, 2, 3]],
    );
    const t = tableOf(
      [
        dirty("A", "/a", "가"),
        dirty("B", "/b\u2066", "나"),
        dirty("N", "/a", "다"),
        dirty("M", "/m", "라"),
        { ...dirty("U", "/u", "마"), counts: null, uncounted: "if" },
      ],
      [flowOf("목록"), flowOf("새\u202e 흐름", true)],
    );
    const got = notices(d, t);
    expect(got.join("")).not.toMatch(/[\p{Cc}\p{Cf}]/u);
    expect(got).toContain("「다」를 같은 주소의 「가」 줄에 넣었습니다.");
    expect(got).toContain("「새 흐름」 흐름의 줄을 목표 0으로 넣었습니다.");
    expect(got.some((n) => n.startsWith("「GET /gone」가 시나리오에서 없어져"))).toBe(true);
    expect(got.some((n) => n.startsWith("「대기」 흐름이 없어져"))).toBe(true);
    const conditional = tableOf([
      { ...dirty("A", "/a", "가"), counts: null, uncounted: "if" },
      { ...dirty("B", "/a", "나"), counts: null, uncounted: "never" },
    ]);
    expect(notices(d, conditional).join("")).not.toMatch(/[\p{Cc}\p{Cf}]/u);
  });

  it("start_row_follows_the_scenario", () => {
    const d = mixOf([{ start: true }], [[20]]);
    const t = tableOf([RACES]);
    expect(notices(d, t)).toEqual([
      "「경주 목록」이 새로 생겼습니다. 목표 0으로 넣었습니다.",
      "「시나리오 시작」 줄을 뺐습니다. 목표는 초당 20번 시작이었습니다.",
    ]);
    const uncounted: MixTable = {
      flows: [flowOf(null)],
      needsStartRow: true,
      steps: [{ ...RACES, counts: null, uncounted: "if" }],
    };
    const back = mixOf(rowsOf([RACES]), [[5]]);
    expect(saved(back, uncounted).rows).toEqual([{ start: true }]);
    expect(notices(back, uncounted)[0]).toBe("「시나리오 시작」 줄을 목표 0으로 넣었습니다.");
  });

  it("long_url_is_cut_and_not_reported_as_changed", () => {
    const long = stepInfo("L", `{{base}}/${"가".repeat(1000)}${"😀".repeat(1500)}`, [1], "긴 주소");
    const t = tableOf([long]);
    const first = saved(mixOf([], [[]]), t);
    const url = (first.rows[0].steps ?? [])[0].url;
    expect([...url]).toHaveLength(2000);
    expect(url.startsWith("GET {{base}}/")).toBe(true);
    const again = mixOf(first.rows, [[1]]);
    expect(notices(again, t)).toEqual([]);
    expect(saved(again, t).rows).toEqual(first.rows);
  });

  it("url_without_method_is_compared_as_an_address", () => {
    const d = mixOf([{ steps: [{ id: "R", url: "{{base}}/races" }] }], [[5]]);
    expect(notices(d, tableOf([RACES]))).toEqual([]);
    expect(saved(d, tableOf([RACES])).rows).toEqual([
      { steps: [{ id: "R", url: "{{base}}/races" }] },
    ]);
    const moved = tableOf([{ ...RACES, url: "{{base}}/v2/races" }]);
    expect(saved(d, moved).rows).toEqual([{ steps: [{ id: "R", url: "GET {{base}}/v2/races" }] }]);
  });
});
