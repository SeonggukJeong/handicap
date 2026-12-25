import { describe, expect, it } from "vitest";
import { readFileSync } from "node:fs";
import nodePath from "node:path";
import { StairReportSchema, type StairReport } from "../../api/schemas";
import { stairKpiCards, stairSummaryText } from "../stairKpi";

const golden = StairReportSchema.parse(
  JSON.parse(
    readFileSync(
      nodePath.resolve(__dirname, "../../../../testdata/stair_report_golden.json"),
      "utf8",
    ),
  ),
);
const mk = (): StairReport => structuredClone(golden);

describe("stairKpiCards (stair-feedback §B101 c)", () => {
  it("포화 run: 마지막 정상 계단의 값 3칸 + 포화 시작 칸", () => {
    const cards = stairKpiCards(mk())!;
    expect(cards.map((c) => [c.label, c.value, c.unit, c.bad])).toEqual([
      ["마지막 정상 계단", "500", "iter/s", false],
      ["그 계단의 처리량", "500", "req/s", false],
      ["그 계단의 95% 응답 시간", "8", "ms", false],
      ["포화 시작", "600", "iter/s", true],
    ]);
    expect(cards[0].target).toBe("5번째 계단 · 달성 500 iter/s");
    expect(cards[1].target).toBe("오류율 0.0%");
    expect(cards[2].target).toBe("p99 8 ms");
    expect(cards[3].target).toBe("달성 25.0% · dropped 8,500 · p99 12.5×");
  });

  it("값은 전체 평균이 아니라 그 계단 행에서 온다", () => {
    const st = mk();
    st.steps[4] = { ...st.steps[4], throughput_rps: 432.1, p95_us: 77_000, error_rate: 0.012 };
    const cards = stairKpiCards(st)!;
    expect(cards[1].value).toBe("432.1");
    expect(cards[2].value).toBe("77");
    expect(cards[1].target).toBe("오류율 1.2%");
  });

  it("정상 계단이 없으면 「없음」과 「–」", () => {
    const st = mk();
    st.headline = { ...st.headline, last_ok_target: null };
    const cards = stairKpiCards(st)!;
    expect(cards.slice(0, 3).map((c) => c.value)).toEqual(["없음", "–", "–"]);
    expect(cards[0].unit).toBe("");
  });

  it("모든 계단 정상: 포화 칸은 「못 찾음」, 빨강 아님", () => {
    const st = mk();
    st.headline = {
      ...st.headline,
      kind: "all_ok",
      saturated_target: null,
      last_ok_target: null,
      through_target: 500,
    };
    const cards = stairKpiCards(st)!;
    expect(cards[0].value).toBe("500");
    expect([cards[3].value, cards[3].bad]).toEqual(["못 찾음", false]);
  });

  it("포화 의심은 이름이 다르고 빨강 아님", () => {
    const st = mk();
    st.headline = { ...st.headline, kind: "unconfirmed" };
    const c = stairKpiCards(st)![3];
    expect([c.label, c.value, c.bad]).toEqual(["포화 의심", "600", false]);
  });

  it("응답 시간 표본이 없는 계단(p99 0)은 「–」", () => {
    const st = mk();
    st.steps[4] = { ...st.steps[4], p50_us: 0, p95_us: 0, p99_us: 0 };
    const c = stairKpiCards(st)![2];
    expect([c.value, c.unit, c.target]).toEqual(["–", "", "–"]);
  });

  it("판정할 계단이 없으면 null(기존 칸 유지)", () => {
    const st = mk();
    st.headline = { ...st.headline, kind: "no_data" };
    expect(stairKpiCards(st)).toBeNull();
  });
});

describe("stairSummaryText — 첫 쪽 요약 문장 (stair-feedback §B101)", () => {
  it("포화 + 마지막 정상", () => {
    expect(stairSummaryText(mk())).toBe(
      "목표 600 iter/s 계단부터 포화했고, 마지막 정상 계단은 500 iter/s입니다(처리량 500 req/s · 95% 응답 시간 8 ms).",
    );
  });
  it("정상 계단 없음", () => {
    const st = mk();
    st.headline = { ...st.headline, last_ok_target: null };
    expect(stairSummaryText(st)).toBe("목표 600 iter/s 계단부터 포화했고, 정상 계단이 없습니다.");
  });
  it("포화 의심", () => {
    const st = mk();
    st.headline = { ...st.headline, kind: "unconfirmed" };
    expect(stairSummaryText(st)).toBe(
      "목표 600 iter/s 계단에서 포화가 의심되지만 다음 계단으로 확인하지 못했습니다. 마지막 정상 계단은 500 iter/s입니다(처리량 500 req/s · 95% 응답 시간 8 ms).",
    );
  });
  it("모두 정상 / 이후 측정 안 됨", () => {
    const st = mk();
    st.headline = {
      ...st.headline,
      kind: "all_ok",
      saturated_target: null,
      last_ok_target: null,
      through_target: 500,
    };
    expect(stairSummaryText(st)).toBe(
      "목표 500 iter/s까지 모든 계단이 정상이었고 포화 지점은 찾지 못했습니다(처리량 500 req/s · 95% 응답 시간 8 ms).",
    );
    st.headline = { ...st.headline, kind: "ok_then_unmeasured" };
    expect(stairSummaryText(st)).toBe(
      "목표 500 iter/s까지 정상이었고 이후 계단은 측정되지 않았습니다(처리량 500 req/s · 95% 응답 시간 8 ms).",
    );
  });
  it("응답 시간 표본이 없으면 처리량만, no_data는 null", () => {
    const st = mk();
    st.steps[4] = { ...st.steps[4], p50_us: 0, p95_us: 0, p99_us: 0 };
    expect(stairSummaryText(st)).toContain("입니다(처리량 500 req/s).");
    st.headline = { ...st.headline, kind: "no_data" };
    expect(stairSummaryText(st)).toBeNull();
  });
});

type Limit = NonNullable<StairReport["headline"]["limit"]>;

/** 골든 run(마지막 정상 = 500, 처리량 500, p95 8ms)의 머리글을 한계 구간 머리글로 바꾼다. */
function limited(limit: Partial<Limit>): StairReport {
  const st = mk();
  const l: Limit = {
    above: 500,
    below: 600,
    stop_target: 600,
    stop_phase: "ramp",
    confirmed: false,
    next: false,
    slot_target: null,
    ...limit,
  };
  st.headline = {
    kind: l.confirmed ? "saturated" : "unconfirmed",
    saturated_target: l.below,
    last_ok_target: l.above,
    through_target: null,
    first_fail_hint: false,
    limit: l,
  };
  // (다)·(나): 정지를 정한 계단은 「즉시 정지」 행.
  if (!l.confirmed && l.below === l.stop_target) st.steps[5].state = "emergency_stopped";
  return st;
}

const card = (st: StairReport) => {
  const c = stairKpiCards(st)![3];
  return [c.label, c.value, c.unit, c.explain, c.target, c.bad];
};

describe("첫 쪽 — 한계 구간 네 갈래 (field-report-1-4 T8)", () => {
  const DETAIL = "처리량 500 req/s · 95% 응답 시간 8 ms";

  it("(가) 확정: 지금의 「포화」 글 그대로", () => {
    const st = limited({ confirmed: true, next: true, stop_target: 1000 });
    expect(card(st)).toEqual([
      "포화 시작",
      "600",
      "iter/s",
      "이 목표부터 판정 기준을 넘었습니다.",
      "달성 25.0% · dropped 8,500 · p99 12.5×",
      true,
    ]);
    expect(stairSummaryText(st)).toBe(
      `목표 600 iter/s 계단부터 포화했고, 마지막 정상 계단은 500 iter/s입니다(${DETAIL}).`,
    );
  });

  it("(다) 첫 무너짐: 정지한 계단 {d}", () => {
    const st = limited({});
    expect(card(st)).toEqual([
      "포화 의심",
      "600",
      "iter/s",
      "이 계단에서 무너져 자동 정지했습니다.",
      "한계는 500~600 iter/s 사이",
      false,
    ]);
    expect(stairSummaryText(st)).toBe(
      `목표 600 iter/s 계단에서 무너져 자동 정지했습니다. 한계는 마지막 정상 계단 500 iter/s와 600 iter/s 사이로 보입니다(${DETAIL}).`,
    );
  });

  it("(나) 슬롯 실패 뒤: (다)와 같은 글", () => {
    const st = limited({ slot_target: 400 });
    expect(card(st)).toEqual([
      "포화 의심",
      "600",
      "iter/s",
      "이 계단에서 무너져 자동 정지했습니다.",
      "한계는 500~600 iter/s 사이",
      false,
    ]);
    expect(stairSummaryText(st)).toBe(
      `목표 600 iter/s 계단에서 무너져 자동 정지했습니다. 한계는 마지막 정상 계단 500 iter/s와 600 iter/s 사이로 보입니다(${DETAIL}).`,
    );
  });

  it("(라) 연속이 이어진 경우: 실패 계단 {k}", () => {
    const st = limited({ stop_target: 1000 });
    expect(card(st)).toEqual([
      "포화 의심",
      "600",
      "iter/s",
      "이 계단이 실패한 뒤 자동 정지했습니다.",
      "한계는 500~600 iter/s 사이",
      false,
    ]);
    expect(stairSummaryText(st)).toBe(
      `목표 600 iter/s 계단이 실패한 뒤 자동 정지했습니다. 한계는 마지막 정상 계단 500 iter/s와 600 iter/s 사이로 보입니다(${DETAIL}).`,
    );
  });

  it("(다) 정상 계단 없음", () => {
    const st = limited({ above: null });
    expect(card(st).slice(3, 5)).toEqual([
      "이 계단에서 무너져 자동 정지했습니다.",
      "한계는 600 iter/s보다 아래",
    ]);
    expect(stairSummaryText(st)).toBe(
      "목표 600 iter/s 계단에서 무너져 자동 정지했습니다. 정상으로 확인된 계단이 없습니다.",
    );
  });

  it("(라) 정상 계단 없음", () => {
    const st = limited({ above: null, stop_target: 1000 });
    expect(card(st)[4]).toBe("한계는 600 iter/s보다 아래");
    expect(stairSummaryText(st)).toBe(
      "목표 600 iter/s 계단이 실패한 뒤 자동 정지했습니다. 정상으로 확인된 계단이 없습니다.",
    );
  });

  it("(가) 정상 계단 없음: 지금 글", () => {
    const st = limited({ above: null, confirmed: true, stop_target: 1000 });
    expect(stairSummaryText(st)).toBe("목표 600 iter/s 계단부터 포화했고, 정상 계단이 없습니다.");
  });

  it("인쇄의 숫자는 en-US 쉼표", () => {
    const st = limited({ above: 40, below: 1_000_000, stop_target: 1_000_000 });
    st.steps[5].target = 1_000_000;
    expect(card(st)[1]).toBe("1,000,000");
    expect(card(st)[4]).toBe("한계는 40~1,000,000 iter/s 사이");
    st.steps[4].target = 40;
    expect(stairSummaryText(st)).toContain(
      "마지막 정상 계단 40 iter/s와 1,000,000 iter/s 사이로 보입니다(",
    );
  });
});
