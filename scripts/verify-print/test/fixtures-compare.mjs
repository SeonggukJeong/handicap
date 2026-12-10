// 비교 화면 시험용 쌍과 화면. 화면 글자는 검사기의 글자 함수를 쓰지 않고 손으로 적었다.
// 쌍 값은 손으로 계산했다: 이전 run은 1,000건·오류 0·처리량 100·응답 시간 20ms(평균 12ms),
// 이후 run은 500건·오류 25·처리량 50·응답 시간 40ms(평균 27ms).

export const BEFORE_ID = "01JABCDEFGHJKMNPQRSTVWXYZ0";
export const AFTER_ID = "01JZYXWVTSRQPNMKJHGFEDCBA9";
export const SHORT_BEFORE = "#VWXYZ0";
export const SHORT_AFTER = "#EDCBA9";

/** 요청 단계만 가진 시나리오 글. */
export function yamlOf(ids) {
  const steps = ids
    .map((id) => `  - id: ${id}\n    name: ${id}\n    type: http\n    request: { method: GET, url: u }\n`)
    .join("");
  return `version: 1\nname: slow\nsteps:\n${steps}`;
}

const stats = (p95ms, meanMs) => ({
  mean_us: meanMs * 1000,
  p90_us: p95ms * 1000,
  p95_us: p95ms * 1000,
  p99_us: p95ms * 1000,
  max_us: p95ms * 1000,
  capped: false,
});

export function stepOf(id, count, p95ms, over = {}) {
  return { step_id: id, count, error_count: 0, status_counts: { 200: count }, p95_ms: p95ms, stats: stats(p95ms, p95ms), ...over };
}

/** run 한 쪽. over로 run·report의 칸을 덮는다. */
export function side(id, over = {}) {
  const { run = {}, report = {}, reportRun = {} } = over;
  return {
    id,
    run: { id, status: "completed", started_at: 1000, created_at: 900, ...run },
    report: {
      run: { status_rule: 2, latency_rule: 2, profile: { vus: 10, duration_seconds: 30 }, env: {}, ...reportRun },
      scenario_yaml: yamlOf(["a", "b"]),
      summary: { count: 1000, errors: 0, rps: 100, mean_ms: 12, p95_ms: 20, p99_ms: 20, stats: stats(20, 12) },
      steps: [stepOf("a", 500, 5), stepOf("b", 500, 20)],
      sample: { default: "passed" },
      ...report,
    },
  };
}

/** 손으로 적은 쌍 하나: 이후 run이 느려지고 새 오류가 생겼다. */
export function pairSlow() {
  const before = side(BEFORE_ID);
  const after = side(AFTER_ID, {
    run: { started_at: 2000, created_at: 1900 },
    report: {
      summary: { count: 500, errors: 25, rps: 50, mean_ms: 27, p95_ms: 40, p99_ms: 40, stats: stats(40, 27) },
      steps: [
        stepOf("a", 250, 15),
        stepOf("b", 250, 40, { error_count: 25, status_counts: { 200: 225, 500: 25 } }),
      ],
    },
  });
  return { before, after };
}

export const CRIT = { max_p95_ms: 30, max_mean_ms: 30, max_error_rate: 0.01 };

/** pairSlow()의 두 리포트를 시간만 뒤집은 쌍: 이전이 느린 쪽(부적합), 이후가 빠른 쪽(적합). 기준은 둘 다 CRIT. */
export function pairCrit() {
  const profile = () => ({ vus: 10, duration_seconds: 30, criteria: { ...CRIT } });
  const before = side(BEFORE_ID, {
    reportRun: { profile: profile() },
    report: {
      summary: { count: 500, errors: 25, rps: 50, mean_ms: 27, p95_ms: 40, p99_ms: 40, stats: stats(40, 27) },
      steps: [
        stepOf("a", 250, 15),
        stepOf("b", 250, 40, { error_count: 25, status_counts: { 200: 225, 500: 25 } }),
      ],
      verdict: {
        passed: false,
        criteria: [
          { metric: "p95_ms", passed: false },
          { metric: "mean_ms", passed: true },
          { metric: "error_rate", passed: false },
        ],
      },
    },
  });
  const after = side(AFTER_ID, {
    run: { started_at: 2000, created_at: 1900 },
    reportRun: { profile: profile() },
    report: {
      summary: { count: 1000, errors: 0, rps: 100, mean_ms: 12, p95_ms: 20, p99_ms: 20, stats: stats(20, 12) },
      steps: [stepOf("a", 500, 5), stepOf("b", 500, 20)],
      verdict: {
        passed: true,
        criteria: [
          { metric: "p95_ms", passed: true },
          { metric: "mean_ms", passed: true },
          { metric: "error_rate", passed: true },
        ],
      },
    },
  });
  return { before, after };
}

const kpiRow = (name, cells, word) => ({ name, cells: [...cells, ""], smalls: [[], [], [word], []] });

const CRIT_ROWS = [
  kpiRow("오류율", ["5.0%", "0.0%", "▼ 100% 감소"], "좋아짐"),
  kpiRow("99% 응답 시간", ["0.04초", "0.02초", "▼ 50% 단축"], "좋아짐"),
  kpiRow("95% 응답 시간", ["0.04초", "0.02초", "▼ 50% 단축"], "좋아짐"),
  kpiRow("90% 응답 시간", ["0.04초", "0.02초", "▼ 50% 단축"], "좋아짐"),
  kpiRow("평균 응답 시간", ["0.03초", "0.01초", "▼ 56% 단축"], "좋아짐"),
  kpiRow("최대 응답 시간", ["0.04초", "0.02초", "▼ 50% 단축"], "좋아짐"),
  kpiRow("처리량", ["50건/초", "100건/초", "▲ 100% 증가"], "좋아짐"),
  kpiRow("전체 요청 수", ["500", "1,000", "▲ 100% 증가"], "늘어남"),
];

const SLOW_ROWS = [
  kpiRow("오류율", ["0.0%", "5.0%", "▲ 새로 생김"], "나빠짐"),
  kpiRow("99% 응답 시간", ["0.02초", "0.04초", "▲ 100% 증가"], "나빠짐"),
  kpiRow("95% 응답 시간", ["0.02초", "0.04초", "▲ 100% 증가"], "나빠짐"),
  kpiRow("90% 응답 시간", ["0.02초", "0.04초", "▲ 100% 증가"], "나빠짐"),
  kpiRow("평균 응답 시간", ["0.01초", "0.03초", "▲ 125% 증가"], "나빠짐"),
  kpiRow("최대 응답 시간", ["0.02초", "0.04초", "▲ 100% 증가"], "나빠짐"),
  kpiRow("처리량", ["100건/초", "50건/초", "▼ 50% 감소"], "나빠짐"),
  kpiRow("전체 요청 수", ["1,000", "500", "▼ 50% 감소"], "줄어듦"),
];

export const dbRow = (name, value, words, note = null, cross = null) => ({ name, note, value, words, cross, cellCount: 3, valueDivs: 2 });

const DB_HEADERS = ["", "이전 → 이후"];

/** 오류 표 줄 하나: cells = [오류율, ...코드 칸, 변화]. */
export const errRow = (name, cells, note = null) => ({ name, note, cells, smalls: cells.map(() => []) });

/** pairSlow()의 화면. kind = "standard" | "summary". 요약판은 90%·최대 줄이 없고 막대 칸이 없다. */
export function screenSlow(kind = "standard") {
  const summary = kind === "summary";
  const rows = SLOW_ROWS.filter((r) => !(summary && (r.name === "90% 응답 시간" || r.name === "최대 응답 시간"))).map((r) =>
    summary ? { ...r, cells: r.cells.slice(0, 3), smalls: r.smalls.slice(0, 3) } : r,
  );
  return {
    runs: [
      { role: "이전", shortId: SHORT_BEFORE, verdict: "기준 미설정" },
      { role: "이후", shortId: SHORT_AFTER, verdict: "기준 미설정" },
    ],
    box: {
      big: "▲ 악화",
      total: "주요 지표 5개 중",
      better: "0개 좋아짐",
      similar: "0개 비슷",
      worse: "5개 나빠짐",
      verdictLine: null,
      ref: false,
    },
    lines: [
      "판정은 두 측정 모두 기준 미설정입니다.",
      "오류율 0.0% → 5.0% (새로 생김). '② b'의 500 서버 오류 25건이 새로 생겼습니다.",
    ],
    kpi: {
      headers: summary ? ["이전", "이후", "변화"] : ["이전", "이후", "변화", "한눈에 보기"],
      rows: structuredClone(rows),
      fragments: 1,
    },
    db: {
      headers: [...DB_HEADERS],
      rows: [dbRow("① a", "5ms → 0.02초 (+200%)", "느려짐"), dbRow("② b", "0.02초 → 0.04초 (+100%)", "느려짐")],
      fragments: 1,
    },
    dbm: {
      headers: [...DB_HEADERS],
      rows: [dbRow("① a", "5ms → 0.02초 (+200%)", "느려짐"), dbRow("② b", "0.02초 → 0.04초 (+100%)", "느려짐")],
      fragments: 1,
    },
    err: {
      table: {
        headers: ["오류율", "500", "변화"],
        rows: [errRow("① a", ["0.0% → 0.0%", "–", "= 비슷"]), errRow("② b", ["0.0% → 10.0%", "0 → 25", "▲ 나빠짐"])],
        fragments: 1,
      },
      notes: [],
      stars: 0,
    },
    speed: null,
  };
}

/** pairCrit()의 표준판 화면. */
export function screenCrit() {
  return {
    runs: [
      { role: "이전", shortId: SHORT_BEFORE, verdict: "✕ 부적합" },
      { role: "이후", shortId: SHORT_AFTER, verdict: "● 적합" },
    ],
    box: {
      big: "▼ 개선",
      total: "주요 지표 5개 중",
      better: "5개 좋아짐",
      similar: "0개 비슷",
      worse: "0개 나빠짐",
      verdictLine: "판정 ✕ → ●",
      ref: false,
    },
    lines: [
      "판정이 ✕ 부적합 → ● 적합으로 바뀌었습니다. 기준 3개를 모두 지켰습니다.",
      "오류율 5.0% → 0.0% (100% 감소). '② b'의 500 서버 오류 25건이 0건이 되었습니다.",
    ],
    kpi: {
      headers: ["이전", "이후", "변화", "한눈에 보기"],
      rows: structuredClone(CRIT_ROWS),
      fragments: 1,
    },
    db: {
      headers: [...DB_HEADERS],
      rows: [dbRow("① a", "0.02초 → 5ms (−67%)", "빨라짐"), dbRow("② b", "0.04초 → 0.02초 (−50%)", "빨라짐", null, "기준 안으로")],
      fragments: 1,
    },
    dbm: {
      headers: [...DB_HEADERS],
      rows: [dbRow("① a", "0.02초 → 5ms (−67%)", "빨라짐"), dbRow("② b", "0.04초 → 0.02초 (−50%)", "빨라짐", null, "기준 안으로")],
      fragments: 1,
    },
    err: {
      table: {
        headers: ["오류율", "500", "변화"],
        rows: [errRow("① a", ["0.0% → 0.0%", "–", "= 비슷"]), errRow("② b", ["10.0% → 0.0%", "25 → 0", "▼ 좋아짐"])],
        fragments: 1,
      },
      notes: [],
      stars: 0,
    },
    speed: null,
  };
}
