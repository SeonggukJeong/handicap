import { describe, expect, it } from "vitest";
import { latencyShown, latencyUnitText } from "../../components/report/format";
import { formatDurationKo } from "../../i18n/duration";
import { partsText } from "../../i18n/lineParts";
import {
  anyFar,
  difference,
  isFar,
  leadParts,
  mixReasons,
  mixReportModel,
  reasonNotes,
  shareText,
  shortLeadParts,
  sumCells,
  type MixReportModel,
} from "../mixReport";
import { mixReportFixture, second, stoppedAt, type MixFixture } from "./mixFixture";

const noAddress = () => null;
const latency = (us: number) => latencyUnitText(latencyShown(Math.floor(us / 1000), us));

const model = (f: MixFixture, addressOf: (id: string) => string | null = noAddress) => {
  const m = mixReportModel(f, addressOf);
  if (m === null) throw new Error("model is null");
  return m;
};
const lead = (f: MixFixture) => partsText(leadParts(model(f), latency));

const HEAD =
  "요청이 가장 몰린 구간은 「오픈 → 마감」입니다. 이 구간에서 목표 230번 가운데 220번을 보냈고 ";
const SLOWEST = " 응답이 가장 느린 요청은 「구매하기」이고 p95는 210 ms입니다.";

/** 앞·뒤 구간과 실행 전체의 줄 1 오류를 바꾼다. */
function withErrors(first: number, last: number): MixFixture {
  const f = mixReportFixture();
  f.request_mix.segments[0].rows[1].errors = first;
  f.request_mix.segments[1].rows[1].errors = last;
  f.request_mix.rows[1].errors = first + last;
  return f;
}

/** 모델의 모든 수. */
function numbersIn(value: unknown, out: number[] = []): number[] {
  if (typeof value === "number") out.push(value);
  else if (Array.isArray(value)) for (const v of value) numbersIn(v, out);
  else if (value !== null && typeof value === "object") numbersIn(Object.values(value), out);
  return out;
}

function onlyStarts(started: number, loaded: boolean): MixFixture {
  const f = mixReportFixture();
  const mix = f.request_mix;
  mix.rows = [
    { row: { start: true }, target: 20, planned: 20, started, sent: started, seconds: [] },
  ];
  mix.segments = mix.segments.map((g) => ({ ...g, rows: [{ target: 10, planned: 10 }] }));
  if (!loaded) delete mix.started_at_ms;
  return f;
}

describe("leadParts", () => {
  it("lead_of_the_busiest_segment", () => {
    const parts = leadParts(model(mixReportFixture()), latency);
    expect(partsText(parts)).toBe(`${HEAD}오류는 6번(2.7%)입니다.${SLOWEST}`);
    expect(parts.filter((p) => p.strong).map((p) => p.text)).toEqual([
      "「오픈 → 마감」",
      "220번",
      "6번(2.7%)",
      "「구매하기」",
      "210 ms",
    ]);
  });

  it("lead_mentions_errors_elsewhere", () => {
    expect(lead(withErrors(9, 6))).toBe(
      `${HEAD}오류는 6번(2.7%)입니다.${SLOWEST} 실행 전체의 오류는 15번이고, 「평상시 → 오픈」 구간에 9번으로 가장 많습니다.`,
    );

    expect(lead(withErrors(9, 0))).toBe(
      `${HEAD}오류는 없습니다.${SLOWEST} 실행 전체의 오류는 9번이고, 모두 「평상시 → 오픈」 구간에서 났습니다.`,
    );

    const few = withErrors(2, 6);
    expect(model(few).mostErrors).toBeNull();
    expect(lead(few)).toBe(
      `${HEAD}오류는 6번(2.7%)입니다.${SLOWEST} 실행 전체의 오류는 8번입니다.`,
    );

    const same = withErrors(6, 6);
    expect(model(same).mostErrors).toBeNull();
    expect(lead(same)).toContain(" 실행 전체의 오류는 12번입니다.");
  });

  it("short_lead_stops_at_the_busiest_segment", () => {
    const short = (f: MixFixture) => partsText(shortLeadParts(model(f)));
    expect(short(withErrors(9, 6))).toBe(`${HEAD}오류는 6번(2.7%)입니다.`);
    expect(short(withErrors(9, 0))).toBe(`${HEAD}오류는 없습니다.`);
    // 가장 몰린 구간을 말하지 않는 글은 짧은 꼴이 따로 없다
    const stopped = stoppedAt(mixReportFixture(), 8, "aborted", 8_000);
    for (const f of [stopped, onlyStarts(18, true), onlyStarts(0, false)]) {
      expect(short(f)).toBe(lead(f));
    }
  });

  it("lead_before_the_busiest_segment", () => {
    const at = (ranMs: number) => {
      const f = stoppedAt(mixReportFixture(), 8, "aborted", ranMs);
      f.request_mix.rows[0].sent = 80;
      f.request_mix.rows[1].sent = 20;
      return f;
    };
    const before =
      "요청이 가장 몰리는 구간 「오픈 → 마감」에 이르기 전에 실행이 멈췄습니다. 전체 목표 360번 가운데 100번을 보냈습니다.";
    expect(lead(at(8_000))).toBe(before);
    expect(model(at(8_000)).reached).toBe(false);
    expect(lead(at(10_000))).toBe(before);
    expect(lead(at(10_001))).toMatch(/^요청이 가장 몰린 구간은 /);

    const early = stoppedAt(mixReportFixture(), 8, "completed", 8_000);
    expect(lead(early)).toContain("이르기 전에 실행이 끝났습니다.");
  });

  it("drops the response clause when nothing was sent or nothing passed", () => {
    const nothing = mixReportFixture();
    for (const c of nothing.request_mix.segments[1].rows) {
      c.sent = 0;
      c.errors = 0;
    }
    expect(lead(nothing)).toContain("230번 가운데 0번을 보냈고 오류는 없습니다.");
    expect(lead(nothing)).not.toContain("응답이 가장 느린 요청");

    const unpassed = mixReportFixture();
    for (const c of unpassed.request_mix.segments[1].rows) delete c.p95_us;
    expect(lead(unpassed)).toContain("220번을 보냈고");
    expect(lead(unpassed)).not.toContain("응답이 가장 느린 요청");
  });

  it("one_segment_lead", () => {
    const f = mixReportFixture();
    f.request_mix.points = [f.request_mix.points[0]];
    f.request_mix.segments = [{ ...f.request_mix.segments[0], to: undefined, end_seconds: 20 }];
    expect(lead(f)).toMatch(/^목표 /);
    expect(model(f).segments[0].name).toBe("처음부터 끝까지");
  });

  it("only_starts_lead", () => {
    expect(lead(onlyStarts(18, true))).toBe(
      "목표를 요청이 아니라 시작 횟수로 적은 실행입니다. 목표 20번 가운데 18번 시작했습니다.",
    );
    expect(lead(onlyStarts(0, false))).toBe(
      "목표를 요청이 아니라 시작 횟수로 적은 실행입니다. 목표 20번 가운데 0번 시작했습니다.",
    );
    const m = model(onlyStarts(18, true));
    expect(m.requests).toEqual([]);
    expect(m.busiest).toBe(0);
    expect(m.others.map((r) => [r.kind, r.name])).toEqual([["start", "시나리오 시작"]]);
  });
});

describe("mixReportModel", () => {
  it("names_segments_and_fills_rows", () => {
    const f = mixReportFixture();
    f.request_mix.points[0].name = "";
    f.request_mix.segments = [
      { to: 0, start_seconds: 0, end_seconds: 1, rows: f.request_mix.segments[0].rows },
      ...f.request_mix.segments,
    ];
    const m = model(f, (id) => `GET /${id}`);
    expect(m.segments.map((g) => g.name)).toEqual([
      "시작 → 시점 1",
      "시점 1 → 오픈",
      "오픈 → 마감",
    ]);
    expect(m.rows[1]).toMatchObject({
      index: 1,
      kind: "request",
      name: "구매하기",
      label: "구매하기",
      merged: 1,
      address: "GET /b",
      target: 160,
      planned: 160,
      started: 155,
      sent: 150,
      errors: 6,
      p95Us: 210_000,
    });
    expect(sumCells(m.requests)).toEqual({ target: 360, sent: 350, errors: 6 });
    expect([m.total, m.repeat, m.length, m.dropped, m.slots, m.loadStarted]).toEqual([
      20,
      1,
      20,
      0,
      60,
      true,
    ]);
  });

  it("flow_lines_are_left_out_of_requests", () => {
    const f = mixReportFixture();
    f.request_mix.flows = [null, "구매 흐름"];
    f.request_mix.rows.push({
      row: { flow: 1 },
      target: 50,
      planned: 50,
      started: 40,
      sent: 40,
      seconds: [],
    });
    for (const g of f.request_mix.segments) g.rows.push({ target: 25, planned: 25 });
    const m = model(f);
    expect(m.requests.map((r) => r.index)).toEqual([0, 1]);
    expect(m.others).toHaveLength(1);
    expect(m.others[0]).toMatchObject({
      kind: "flow",
      name: "구매 흐름",
      sent: 40,
      errors: null,
      p95Us: null,
      address: null,
    });
    expect(m.segments[0].cells[2]).toEqual({
      target: 25,
      planned: 25,
      sent: null,
      errors: null,
      p95Us: null,
    });
    expect(mixReasons(m).find((r) => r.row.index === 2)?.cut).toBeNull();
    expect(lead(f)).toContain("목표 230번 가운데 220번");
  });

  it("the earlier of two equally busy segments wins", () => {
    const f = mixReportFixture();
    // 같은 초당 목표가 길이가 다른 구간에서 다른 끝자리로 나온다.
    const rows = (v: number) => [
      { target: v, planned: v, sent: 0, errors: 0 },
      { target: 0, planned: 0, sent: 0, errors: 0 },
    ];
    f.request_mix.segments = [
      { from: 0, to: 1, start_seconds: 0, end_seconds: 10, rows: rows(1) },
      { from: 1, to: 2, start_seconds: 10, end_seconds: 17, rows: rows(0.7000000000000001) },
    ];
    expect(model(f).busiest).toBe(0);
  });

  it("ending_and_end", () => {
    const at = (sec: number, status: string, ranMs: number) => {
      const m = model(stoppedAt(mixReportFixture(), sec, status, ranMs));
      return [m.ending, m.end];
    };
    expect(at(14, "completed", 15_000)).toEqual(["full", 20]);
    expect(at(14, "completed", 14_900)).toEqual(["full", 20]);
    expect(at(14, "completed", 14_000)).toEqual(["early", 14]);
    expect(at(13, "aborted", 12_300)).toEqual(["aborted", 13]);
    expect(at(12, "failed", 12_300)).toEqual(["failed", 13]);
    expect(at(20, "aborted", 20_000)).toEqual(["full", 20]);

    const late = mixReportFixture();
    late.request_mix.rows[0].seconds.push(second(22, 1));
    expect(model(late).end).toBe(23);
  });

  it("is null without rows, segments or the block", () => {
    const rows = mixReportFixture();
    rows.request_mix.rows = [];
    expect(mixReportModel(rows, noAddress)).toBeNull();
    const segments = mixReportFixture();
    segments.request_mix.segments = [];
    expect(mixReportModel(segments, noAddress)).toBeNull();
    const none = mixReportFixture();
    expect(mixReportModel({ run: none.run, dropped: 0 }, noAddress)).toBeNull();
  });

  it("same_names_are_told_apart", () => {
    const f = mixReportFixture();
    f.request_mix.rows[0].row = { steps: [{ id: "a", name: "조회" }] };
    f.request_mix.rows[1].row = { steps: [{ id: "b", name: "조회" }] };
    const address = (id: string) => `GET /${id}`;
    const m = model(f, address);
    expect(m.rows.map((r) => r.label)).toEqual(["조회 (GET /a)", "조회 (GET /b)"]);
    expect(m.rows.map((r) => r.name)).toEqual(["조회", "조회"]);
    expect(model(f).rows.map((r) => r.label)).toEqual(["조회", "조회"]);

    f.request_mix.rows[1].row = {
      steps: [
        { id: "b", name: "조회" },
        { id: "c", name: "상세" },
        { id: "d", name: "구매" },
      ],
    };
    const merged = model(f, address);
    expect(merged.rows.map((r) => r.label)).toEqual(["조회", "조회 외 2개"]);
    expect(merged.rows[1].merged).toBe(3);
    expect(merged.rows[1].name).toBe("조회");
  });

  it("nothing_was_sent", () => {
    const f = mixReportFixture();
    f.run = { ...f.run, status: "failed" };
    delete f.request_mix.started_at_ms;
    for (const r of f.request_mix.rows) {
      Object.assign(r, { started: 0, sent: 0, errors: 0, seconds: [], stats: undefined });
    }
    for (const g of f.request_mix.segments) {
      for (const c of g.rows) Object.assign(c, { sent: 0, errors: 0, p95_us: undefined });
    }
    const m = model(f);
    expect(lead(f)).toBe(
      "부하가 시작되기 전에 실행이 끝났습니다. 목표 360번 가운데 0번을 보냈습니다.",
    );
    expect([m.loadStarted, m.reached, m.end, m.ending]).toEqual([false, false, 0, "failed"]);
    const notes = reasonNotes(m, mixReasons(m));
    expect(notes.map((n) => n.text).join(" ")).not.toContain("실패로 끝나서");
    const numbers = numbersIn([m, mixReasons(m)]);
    expect(numbers.length).toBeGreaterThan(0);
    expect(numbers.filter((n) => !Number.isFinite(n) || Object.is(n, -0))).toEqual([]);
  });
});

describe("reasons", () => {
  it("reasons_add_up", () => {
    const m = model(mixReportFixture());
    const reasons = mixReasons(m);
    expect(reasons).toHaveLength(1);
    expect(reasons[0]).toMatchObject({ target: 160, unmatched: 0, notStarted: -5, cut: -5 });
    expect(reasons[0].row.index).toBe(1);
    const r = reasons[0];
    expect(r.unmatched + r.notStarted + (r.cut ?? 0)).toBe(150 - 160);
    expect(anyFar(reasons)).toBe(true);

    const close = mixReportFixture();
    Object.assign(close.request_mix.rows[1], { planned: 159.6, started: 160, sent: 160 });
    expect(mixReasons(model(close))).toEqual([]);

    const small = mixReportFixture();
    Object.assign(small.request_mix.rows[1], { started: 157, sent: 157 });
    expect(anyFar(mixReasons(model(small)))).toBe(false);

    const unmatched = mixReportFixture();
    Object.assign(unmatched.request_mix.rows[1], { planned: 180, started: 160, sent: 160 });
    expect(anyFar(mixReasons(model(unmatched)))).toBe(true);
  });

  it("reason_notes_follow_the_facts", () => {
    const notes = (m: MixReportModel) => reasonNotes(m, mixReasons(m));
    const text = (m: MixReportModel) => notes(m).find((n) => n.title === "시작하지 못함")?.text;
    const base = "시작할 차례에 흐름을 시작하지 못했습니다.";
    const cap = " 동시 요청 상한(60개)이 모두 쓰이고 있어 시작하지 못한 것이 5번입니다.";

    const full = model(mixReportFixture());
    expect(notes(full).map((n) => n.title)).toEqual(["시작하지 못함", "흐름이 끊김"]);
    expect(text(full)).toBe(base);
    expect(notes(full)[1].text).toBe(
      "흐름이 이 요청까지 가지 못했습니다. 앞 요청이 실패했거나 실행이 끝났을 때입니다.",
    );
    expect(text(model({ ...mixReportFixture(), dropped: 5 }))).toBe(base + cap);

    for (const [status, stop] of [
      ["aborted", (t: string) => ` 실행을 ${t}에 중단해서 그 뒤의 몫도 여기 들어 있습니다.`],
      ["failed", (t: string) => ` 실행이 ${t}에 실패로 끝나서 그 뒤의 몫도 여기 들어 있습니다.`],
      ["completed", (t: string) => ` 실행이 ${t}에 일찍 끝나서 그 뒤의 몫도 여기 들어 있습니다.`],
    ] as const) {
      const m = model({ ...stoppedAt(mixReportFixture(), 12, status, 12_000), dropped: 5 });
      expect(text(m)).toBe(base + stop(formatDurationKo(12)) + cap);
    }

    const unmatched = mixReportFixture();
    unmatched.request_mix.rows[1].planned = 180;
    expect(notes(model(unmatched))[0]).toEqual({
      title: "숫자를 함께 맞출 수 없음",
      text: "한 흐름에 든 요청은 함께 나가서, 적은 숫자를 모두 맞출 수 없었습니다. 가장 가까운 숫자로 보냈습니다.",
    });
  });

  it("starting more than planned is not a failure to start", () => {
    const f = mixReportFixture({ dropped: 5 });
    Object.assign(f.request_mix.rows[1], { planned: 180.4, started: 181, sent: 181 });
    const m = model(stoppedAt(f, 12, "aborted", 12_000));
    const reasons = mixReasons(m);
    expect(reasons).toMatchObject([{ unmatched: 20, notStarted: 1, cut: 0 }]);
    expect(reasonNotes(m, reasons).map((n) => n.title)).toEqual(["숫자를 함께 맞출 수 없음"]);
  });

  it("sending more than was started is not a broken flow", () => {
    const f = mixReportFixture();
    Object.assign(f.request_mix.rows[1], { started: 155, sent: 156 });
    const m = model(f);
    const reasons = mixReasons(m);
    expect(reasons).toMatchObject([{ notStarted: -5, cut: 1 }]);
    expect(reasonNotes(m, reasons).map((n) => n.title)).toEqual(["시작하지 못함"]);
  });

  it("zero_target_has_no_ratio", () => {
    const d = difference({ target: 0, sent: 0 });
    expect(d).toBe(0);
    expect(Object.is(d, -0)).toBe(false);
    expect(isFar(d, 0)).toBe(false);
    expect(shareText(0, 0)).toBe("0%");
    expect(isFar(difference({ target: 0, sent: 3 }), 0)).toBe(true);
  });

  it("share_text", () => {
    expect(shareText(6, 220)).toBe("2.7%");
    expect(shareText(1, 5000)).toBe("0.1% 미만");
    expect(shareText(4999, 5000)).toBe("99.9% 초과");
    expect(shareText(5000, 5000)).toBe("100%");
    expect(shareText(1, 10)).toBe("10%");
  });

  it("groups thousands in sentences", () => {
    const f = mixReportFixture();
    for (const c of f.request_mix.segments[1].rows) {
      c.target *= 100;
      c.sent = (c.sent ?? 0) * 100;
    }
    expect(lead(f)).toContain("목표 23,000번 가운데 22,000번");
  });
});
