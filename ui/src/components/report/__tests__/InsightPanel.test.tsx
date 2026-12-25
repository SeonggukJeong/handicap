import { render, screen } from "@testing-library/react";
import { beforeEach, describe, it, expect } from "vitest";
import userEvent from "@testing-library/user-event";
import { InsightPanel } from "../InsightPanel";
import { InsightSchema, type Insight } from "../../../api/schemas";
import { ko } from "../../../i18n/ko";

const meta = new Map([["s1", { id: "s1", name: "checkout", method: "GET", url: "/c" }]]);

// 픽스처 상수 — D7·remount 두 테스트가 공유한다.
const statusClass5xx: Insight = {
  kind: "status_class",
  severity: "critical",
  status_class: "5xx",
  pct: 0.12,
  count: 1203,
};
const saturatedWithSlots: Insight = {
  kind: "load_gen_saturated",
  severity: "warning",
  value: 40,
  count: 260,
  cause: "slots",
  recommended: 23,
  achieved_per_sec: 2.7,
  target_per_sec: 20,
};

beforeEach(() => window.localStorage.clear()); // 저장소의 localStorage 파일간 누수 선례

describe("InsightPanel", () => {
  it("renders nothing when empty", () => {
    const { container } = render(<InsightPanel insights={[]} meta={new Map()} />);
    expect(container).toBeEmptyDOMElement();
  });

  it("renders a message per kind, resolving step name from meta", () => {
    const insights: Insight[] = [
      { kind: "slo_failure", severity: "critical", count: 2 },
      { kind: "status_class", severity: "critical", status_class: "5xx", pct: 0.12, count: 1203 },
      { kind: "slowest_step", severity: "info", step_id: "s1", metric: "p95_ms", value: 1240 },
    ];
    render(<InsightPanel insights={insights} meta={meta} />);
    expect(screen.getByText(/SLO 실패: 2개 기준 미달/)).toBeInTheDocument();
    expect(screen.getByText(/5xx가 응답의 12\.0% \(1,203건\)/)).toBeInTheDocument();
    expect(screen.getByText(/checkout.*p95 1,240ms로 가장 느림/)).toBeInTheDocument();
  });

  it("preserves backend order", () => {
    const insights: Insight[] = [
      { kind: "slo_failure", severity: "critical", count: 1 },
      { kind: "slowest_step", severity: "info", step_id: "s1", value: 10 },
    ];
    render(<InsightPanel insights={insights} meta={meta} />);
    const items = screen.getAllByTestId("insight").map((e) => e.textContent);
    expect(items[0]).toMatch(/SLO 실패/);
    expect(items[1]).toMatch(/가장 느림/);
  });

  it("kind별 '다음 행동' 줄이 렌더된다", async () => {
    const insights: Insight[] = [
      { kind: "slowest_step", severity: "info", step_id: "s1", metric: "p95_ms", value: 1240 },
      { kind: "status_class", severity: "critical", status_class: "5xx", pct: 0.12, count: 3 },
    ];
    render(<InsightPanel insights={insights} meta={meta} />);
    await userEvent
      .setup()
      .click(screen.getByRole("checkbox", { name: ko.report.insightActionsToggle }));
    const action = screen.getByText(/스텝 표를 내보내 개발팀과 공유하세요/);
    expect(action).toBeInTheDocument();
    expect(screen.getByText(/5xx면 서버 측 문제부터 확인하세요/)).toBeInTheDocument();
    // 화살표는 장식 글리프 — 스크린리더가 "right arrow"를 읽지 않게 aria-hidden (repo 컨벤션: ↳/›)
    expect(action.querySelector('[aria-hidden="true"]')).not.toBeNull();
  });

  it("load_gen_saturated cause 없음 — 헤드라인 + 폴백 행동 줄 (워커 CPU 언급 없음, ADR-0046)", async () => {
    const insights: Insight[] = [
      { kind: "load_gen_saturated", severity: "warning", value: 7500, count: 320 },
    ];
    render(<InsightPanel insights={insights} meta={meta} />);
    await userEvent
      .setup()
      .click(screen.getByRole("checkbox", { name: ko.report.insightActionsToggle }));
    // 헤드라인: 초당 최대 N건 + 못 보낸 요청 M건 (천단위 구분)
    expect(screen.getByText(/초당 최대 7,500건.*못 보낸 요청이 320건/)).toBeInTheDocument();
    // 폴백 행동 줄 (R13 2-way: cause=slots|sut|없음 뿐, 워커 CPU 언급 없음)
    expect(
      screen.getByText(/동시 실행 수\(max_in_flight\)를 늘려 다시 실행하세요/),
    ).toBeInTheDocument();
    expect(screen.queryByText(/워커 CPU/)).toBeNull();
  });

  it("slo_pass·미지 kind엔 토글을 켜도 조치 줄이 없다", async () => {
    const insights: Insight[] = [
      { kind: "slo_pass", severity: "info" },
      { kind: "future_kind", severity: "info" },
    ];
    render(<InsightPanel insights={insights} meta={meta} />);
    await userEvent
      .setup()
      .click(screen.getByRole("checkbox", { name: ko.report.insightActionsToggle }));
    expect(screen.queryByText(/→/)).toBeNull();
  });

  it("기본(숨김)에서 일반 안내는 감추되 계산된 권장치는 남긴다", () => {
    render(<InsightPanel insights={[statusClass5xx, saturatedWithSlots]} meta={new Map()} />);
    // 일반 코칭은 숨김.
    // ⚠ `new RegExp(ko.insightActions.status_class)`를 쓰지 말 것 — 그 문구의
    // "(인증·파라미터)"가 캡처 그룹으로 소비돼 괄호 없는 문자열을 요구하게 되고,
    // 그러면 일반 코칭이 *실제로 보여도* 이 단언이 통과한다(공허). 메타문자 없는
    // 리터럴 조각으로 고정한다.
    expect(screen.queryByText(/서버 측 문제부터 확인하세요/)).toBeNull();
    // 측정값 기반 권장치는 항상 표시 — 이 단언이 없으면 "조치문 렌더를 통째로
    // 지워도 통과"하는 공허한 테스트가 된다. 두 단언은 반드시 짝으로.
    expect(screen.getByText(/max_in_flight/)).toBeInTheDocument();
  });

  // US2 — 영속 배선. 이 테스트가 없으면 구현자가 `useState(false)`로 써도
  // ① prefs 단위 테스트 ② 토글 ON 테스트들 ③ 기본-숨김 테스트가 전부 통과해
  // US2의 자동 증거가 0이 된다(라이브에서만 드러남).
  it("토글 선택은 재마운트 후에도 유지된다", async () => {
    const user = userEvent.setup();
    const { unmount } = render(<InsightPanel insights={[statusClass5xx]} meta={new Map()} />);
    await user.click(screen.getByRole("checkbox", { name: ko.report.insightActionsToggle }));
    expect(screen.getByText(/서버 측 문제부터 확인하세요/)).toBeInTheDocument();

    unmount();
    render(<InsightPanel insights={[statusClass5xx]} meta={new Map()} />);
    expect(screen.getByText(/서버 측 문제부터 확인하세요/)).toBeInTheDocument();
    expect(screen.getByRole("checkbox", { name: ko.report.insightActionsToggle })).toBeChecked();
  });

  it("load_gen_saturated slots — 목표/달성 도착률·유실·권장 슬롯 수치를 행동 줄에 렌더 (R12)", () => {
    const insights: Insight[] = [
      {
        kind: "load_gen_saturated",
        severity: "warning",
        value: 3,
        count: 260,
        cause: "slots",
        recommended: 23,
        target_per_sec: 20,
        achieved_per_sec: 2.7,
      },
    ];
    render(<InsightPanel insights={insights} meta={meta} />);
    expect(screen.getByText(/초당 20회/)).toBeInTheDocument();
    expect(screen.getByText(/2\.7회/)).toBeInTheDocument();
    // Math.max(0, 20-2.7)=17.3 → toFixed(1)="17.3", "~17"은 그 부분문자열
    expect(screen.getByText(/~17/)).toBeInTheDocument();
    expect(screen.getByText(/최소 ~23\(으\)로 올려/)).toBeInTheDocument();
    // 상한(10,000) 미도달이면 slotsAtCap 문구는 없다
    expect(screen.queryByText(/슬롯 상한/)).toBeNull();
  });

  it("load_gen_saturated slots — recommended가 슬롯 상한(10,000) 이상이면 상한 문구를 덧붙인다 (R13)", () => {
    const insights: Insight[] = [
      {
        kind: "load_gen_saturated",
        severity: "warning",
        value: 50,
        count: 9000,
        cause: "slots",
        recommended: 10_000,
        target_per_sec: 100,
        achieved_per_sec: 0.5,
      },
    ];
    render(<InsightPanel insights={insights} meta={meta} />);
    expect(screen.getByText(/최소 ~10,000\(으\)로 올려/)).toBeInTheDocument();
    expect(screen.getByText(/슬롯 상한\(10,000\)에 도달했어요/)).toBeInTheDocument();
  });

  it("load_gen_saturated slots — target_per_sec/achieved_per_sec/recommended 중 하나라도 없으면 폴백 (구식 리포트 방어)", async () => {
    const insights: Insight[] = [
      { kind: "load_gen_saturated", severity: "warning", value: 9000, count: 12, cause: "slots" },
    ];
    render(<InsightPanel insights={insights} meta={meta} />);
    await userEvent
      .setup()
      .click(screen.getByRole("checkbox", { name: ko.report.insightActionsToggle }));
    expect(
      screen.getByText(/동시 실행 수\(max_in_flight\)를 늘려 다시 실행하세요/),
    ).toBeInTheDocument();
  });

  it("load_gen_saturated sut — 서버 응답 열화 신호 + 슬롯·부하 증설을 보류하라는 행동 줄", () => {
    const insights: Insight[] = [
      { kind: "load_gen_saturated", severity: "warning", value: 800, count: 90, cause: "sut" },
    ];
    render(<InsightPanel insights={insights} meta={meta} />);
    expect(screen.getByText(/대상 서버\(SUT\)가 응답 열화 신호를 보여요/)).toBeInTheDocument();
    expect(screen.getByText(/지금 슬롯·부하를 늘리면 서버만 더 힘들어져요/)).toBeInTheDocument();
    expect(screen.queryByText(/worker_count를/)).toBeNull();
  });

  describe("목표가 변하는 run의 원인별 글", () => {
    const sut: Insight = {
      kind: "load_gen_saturated",
      severity: "warning",
      value: 800,
      count: 783,
      cause: "sut",
    };
    const curveSlots: Insight = {
      kind: "load_gen_saturated",
      severity: "warning",
      value: 100,
      count: 7500,
      cause: "slots",
      attempted_per_sec: 183.33333,
      achieved_per_sec: 100,
      drop_seconds: 90,
      target_per_sec: 200,
      recommended: 100,
    };
    const rowText = () => screen.getByTestId("insight").textContent;

    it("sut + 계단이 설명함 → T1, 올려 다시 실행하라는 말 없음", () => {
      render(<InsightPanel insights={[sut]} meta={meta} stairExplainsDropped />);
      expect(
        screen.getByText(
          "못 보낸 요청은 모두 지연·오류로 무너진 계단이나 그 뒤에서 나왔어요. 동시 실행 수(max_in_flight)를 올려도 해결되지 않으니 서버 용량·설정부터 점검하세요.",
        ),
      ).toBeInTheDocument();
      expect(rowText()).not.toContain("올려 다시 실행하세요");
    });

    it("sut만이면 지금 글", () => {
      render(<InsightPanel insights={[sut]} meta={meta} />);
      expect(rowText()).toContain(
        "대상 서버(SUT)가 응답 열화 신호를 보여요(에러·지연 상승) — 지금 슬롯·부하를 늘리면 서버만 더 힘들어져요. 서버 용량·설정부터 점검한 뒤 다시 실행하세요.",
      );
      expect(rowText()).not.toContain("무너진 계단");
    });

    it("slots + attempted_per_sec → T2 전문", () => {
      render(<InsightPanel insights={[curveSlots]} meta={meta} />);
      expect(
        screen.getByText(
          "다 보내지 못한 90초 동안 초당 평균 183.3회를 시작해야 했는데 100회만 시작됐어요(초당 ~83.3회 유실). 동시 실행 수(max_in_flight)가 부족한 것이니 최고 목표 200에 맞춰 최소 ~100(으)로 올려 다시 실행하세요.",
        ),
      ).toBeInTheDocument();
      expect(rowText()).not.toContain("슬롯 상한");
    });

    it("권장 10,000이면 상한 글을 뒤에 붙인다", () => {
      render(<InsightPanel insights={[{ ...curveSlots, recommended: 10_000 }]} meta={meta} />);
      expect(rowText()).toContain(
        "최소 ~10,000(으)로 올려 다시 실행하세요. 권장값이 단일 run 슬롯 상한(10,000)에 도달했어요",
      );
    });

    it("고정 도착률 글은 「올려 다시 실행하세요.」로 끝난다", () => {
      render(<InsightPanel insights={[saturatedWithSlots]} meta={meta} />);
      expect(rowText()).toMatch(/최소 ~23\(으\)로 올려 다시 실행하세요\.$/);
      expect(rowText()).not.toContain("곡선 run은");
    });

    it("숫자가 없는 slots는 토글을 켰을 때만 일반 안내", async () => {
      render(
        <InsightPanel
          insights={[
            {
              kind: "load_gen_saturated",
              severity: "warning",
              value: 100,
              count: 5,
              cause: "slots",
              target_per_sec: 200,
            },
          ]}
          meta={meta}
        />,
      );
      expect(rowText()).not.toContain("동시 실행 수");
      await userEvent
        .setup()
        .click(screen.getByRole("checkbox", { name: ko.report.insightActionsToggle }));
      expect(rowText()).toContain("동시 실행 수(max_in_flight)를 늘려 다시 실행하세요.");
    });
  });

  it("nonzero<0.05% pct는 '<0.1%'로 floor (R5)", () => {
    const insights: Insight[] = [
      { kind: "status_class", severity: "critical", status_class: "5xx", pct: 0.0003, count: 1 },
    ];
    render(<InsightPanel insights={insights} meta={meta} />);
    expect(screen.getByText(/<0\.1%/)).toBeInTheDocument();
  });

  it("load_gen_saturated onset_second면 포화 시점 절을 헤드라인에 렌더", () => {
    const insights: Insight[] = [
      {
        kind: "load_gen_saturated",
        severity: "warning",
        value: 7500,
        count: 320,
        onset_second: 12,
      },
    ];
    render(<InsightPanel insights={insights} meta={meta} />);
    expect(screen.getByText(/약 12초 지점부터 포화/)).toBeInTheDocument();
  });

  it("느린 스텝은 격차와 배수를 함께 말한다", () => {
    render(
      <InsightPanel
        insights={[
          {
            kind: "slowest_step",
            severity: "info",
            step_id: "a",
            metric: "p95_ms",
            value: 210,
            runner_up_ms: 50,
          },
        ]}
        meta={new Map()}
      />,
    );
    const line = screen.getByTestId("insight");
    // 보간 소실을 잡기 위해 렌더된 *숫자*를 직접 확인한다 —
    // ko.report.slowestStep(...)을 기대값으로 쓰면 자기참조라 카피 변이를 못 잡는다.
    expect(line).toHaveTextContent("160"); // 210 − 50
    expect(line).toHaveTextContent("4.2"); // 210 ÷ 50
  });

  it("배수가 정수배면 소수점 없이 렌더한다 (rate() 재사용, .0 접미사 금지)", () => {
    render(
      <InsightPanel
        insights={[
          {
            kind: "slowest_step",
            severity: "info",
            step_id: "a",
            metric: "p95_ms",
            value: 220,
            runner_up_ms: 20,
          },
        ]}
        meta={new Map()}
      />,
    );
    const line = screen.getByTestId("insight");
    // 220 ÷ 20 = 11 (정수) → "11"이어야 함, "11.0"이면 안 됨.
    expect(line).toHaveTextContent("11");
    expect(line.textContent).not.toContain("11.0");
  });

  it("2위가 0ms면 배수를 말하지 않는다 (Infinity 금지)", () => {
    render(
      <InsightPanel
        insights={[
          {
            kind: "slowest_step",
            severity: "info",
            step_id: "a",
            metric: "p95_ms",
            value: 300,
            runner_up_ms: 0,
          },
        ]}
        meta={new Map()}
      />,
    );
    const line = screen.getByTestId("insight");
    expect(line).toHaveTextContent("300");
    expect(line.textContent).not.toContain("Infinity");
  });

  it("병목이라 단정하지 않는다", () => {
    expect(ko.insightActions.slowest_step).not.toContain("병목");
    expect(ko.narrative.can.bottleneck_step).not.toContain("병목");
  });

  it("onset 인사이트를 렌더하고 조치문을 토글 off에서도 보여준다", () => {
    // computed:true 계약 — 새 브라우저 프로필(토글 기본 false)에서도 보여야 한다.
    window.localStorage.clear();
    render(
      <InsightPanel
        insights={[
          {
            kind: "midrun_error_onset",
            severity: "critical",
            onset_second: 20,
            count: 1500,
            status_class: "5xx",
            error_kind: "connection_reset",
          },
        ]}
        meta={new Map()}
      />,
    );
    const line = screen.getByTestId("insight");
    expect(line).toHaveTextContent("20");
    expect(line).toHaveTextContent("5xx 동반");
    expect(screen.getByText(ko.errorOnset.sutExhaustion)).toBeInTheDocument();
  });

  it("status_class가 없으면 '5xx 동반'을 붙이지 않는다", () => {
    window.localStorage.clear();
    const ins: Insight = {
      kind: "midrun_error_onset",
      severity: "critical",
      onset_second: 7,
      count: 30,
    };
    render(<InsightPanel insights={[ins]} meta={new Map()} />);
    expect(screen.getByTestId("insight")).not.toHaveTextContent("5xx 동반");
  });

  it("지배 kind에 따라 조치문이 갈린다", () => {
    window.localStorage.clear();
    // `severity`를 string으로 widening시키지 않도록 반드시 Insight로 annotate한다
    // (annotate 없으면 pnpm test는 통과하고 pnpm build의 tsc -b만 잡는다).
    const base: Insight = {
      kind: "midrun_error_onset",
      severity: "critical",
      onset_second: 5,
      count: 10,
    };
    const { rerender } = render(
      <InsightPanel insights={[{ ...base, error_kind: "connect_refused" }]} meta={new Map()} />,
    );
    expect(screen.getByText(ko.errorOnset.refused)).toBeInTheDocument();

    rerender(<InsightPanel insights={[base]} meta={new Map()} />);
    expect(screen.getByText(ko.errorOnset.generic)).toBeInTheDocument();
    expect(screen.queryByText(ko.errorOnset.refused)).not.toBeInTheDocument();

    // F3: `timeout`은 오늘 http_timeout 만료로 도달 가능하고, `connect_timeout`은
    // E3의 헤드라인 kind다. 둘 다 sutExhaustion 조치문으로 라우팅돼야 하는데
    // (InsightPanel.tsx의 3-way OR), 리터럴 오타가 있어도 generic으로 조용히
    // 격하될 뿐이라 이 두 분기는 별도로 운동시켜야 한다.
    rerender(<InsightPanel insights={[{ ...base, error_kind: "timeout" }]} meta={new Map()} />);
    expect(screen.getByText(ko.errorOnset.sutExhaustion)).toBeInTheDocument();
    expect(screen.queryByText(ko.errorOnset.generic)).not.toBeInTheDocument();

    rerender(
      <InsightPanel insights={[{ ...base, error_kind: "connect_timeout" }]} meta={new Map()} />,
    );
    expect(screen.getByText(ko.errorOnset.sutExhaustion)).toBeInTheDocument();
    expect(screen.queryByText(ko.errorOnset.generic)).not.toBeInTheDocument();
  });

  it("loadgen 포트 고갈은 대상 서버 문제가 아님을 명시한다", () => {
    window.localStorage.clear();
    render(
      <InsightPanel
        insights={[
          {
            kind: "loadgen_port_exhaustion",
            severity: "critical",
            count: 3,
            error_kind: "local_port_exhaustion",
          },
        ]}
        meta={new Map()}
      />,
    );
    expect(screen.getByText(ko.errorOnset.loadgen)).toBeInTheDocument();
  });

  it("error_kind가 없는 과거 리포트도 파싱된다", () => {
    // 서버 skip_serializing_if → 키 부재(null 아님). Zod .optional() 계약.
    expect(
      InsightSchema.safeParse({ kind: "midrun_error_onset", severity: "critical" }).success,
    ).toBe(true);
  });

  it("error_kind가 있으면 값을 보존해 파싱한다 (F9 — 스키마에서 필드를 지워도 위 부재 테스트는 안 죽는다)", () => {
    expect(
      InsightSchema.parse({
        kind: "midrun_error_onset",
        severity: "critical",
        error_kind: "connection_reset",
      }).error_kind,
    ).toBe("connection_reset");
  });
  const stallInsight: Insight = {
    kind: "load_gen_saturated",
    severity: "warning",
    value: 7000,
    count: 1203,
    onset_second: 12,
    cause: "stall",
    typical_in_flight: 14,
    max_in_flight: 2500,
    drop_seconds: 18,
    measured_seconds: 86400,
    target_per_sec: 7000,
    achieved_per_sec: 6980,
  };

  it("stall insight shows stall head and action with numbers", () => {
    render(<InsightPanel insights={[stallInsight]} meta={meta} />);
    const row = screen.getByTestId("insight");
    expect(row.textContent).toContain("1,203");
    expect(row.textContent).toContain("86,400초");
    expect(row.textContent).toContain("18초");
    expect(row.textContent).not.toContain("지점부터 포화");
    // 조치문 토글 꺼짐(기본)에서도 안내가 보인다
    expect(
      screen.getByRole("checkbox", { name: ko.report.insightActionsToggle }),
    ).not.toBeChecked();
    expect(row.textContent).toContain("14개");
    expect(row.textContent).toContain("2,500개");
    expect(row.textContent).toContain(ko.report.latencyChart.title);
    expect(row.textContent).toContain(
      `「${ko.report.latencyChart.title}」 그래프의 평균선이 위로 튄 곳이에요.`,
    );
    expect(row.textContent).toContain(
      `한 스텝만 멈췄다면 그 아래 「${ko.report.stepLatency.toggle}」에서 더 잘 보여요.`,
    );
    expect(ko.report.stepLatency.toggle).toBe("스텝별로 보기");
    expect(document.body.textContent).not.toContain("올려 다시 실행");
  });

  it("stall insight without new fields falls back", () => {
    render(
      <InsightPanel
        insights={[
          {
            kind: "load_gen_saturated",
            severity: "warning",
            value: 7000,
            count: 5,
            cause: "stall",
          },
        ]}
        meta={meta}
      />,
    );
    const row = screen.getByTestId("insight");
    expect(row.textContent).toContain("목표한 부하를 다 걸지 못했어요");
    expect(row.textContent?.trimStart().startsWith("목표한 부하를 다 걸지 못했어요")).toBe(true);
    // 토글 꺼짐(기본) — computed:false인 일반 안내는 감춘다
    expect(
      screen.getByRole("checkbox", { name: ko.report.insightActionsToggle }),
    ).not.toBeChecked();
    expect(row.textContent).not.toContain(ko.insightActions.load_gen_saturated);
    expect(row.textContent).not.toContain("가끔 멈춰");
    expect(row.textContent).not.toContain("평소에는");
  });

  it("InsightSchema는 stall 4필드를 보존한다", () => {
    const r = InsightSchema.parse(stallInsight);
    expect([r.typical_in_flight, r.max_in_flight, r.drop_seconds, r.measured_seconds]).toEqual([
      14, 2500, 18, 86400,
    ]);
  });
});
