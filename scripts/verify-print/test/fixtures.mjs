// 시험용 리포트·화면. 2026-12-10 짧은 판 `steps` 시험(스텝 a·b·c, 각 210건, c는 500 응답 21건)에서 받은 리포트를 줄인 것이다.
// 호스트·포트·경로는 넣지 않았다. 화면 글자는 검사기의 글자 규칙 함수를 쓰지 않고 손으로 적었다.

const SCENARIO_YAML = `version: 1
name: steps
steps:
  - id: a
    name: a
    type: http
    request: { method: GET, url: u }
  - id: b
    name: b
    type: http
    request: { method: GET, url: u }
  - id: c
    name: c
    type: http
    request: { method: GET, url: u }
`;

const stats = (p95ms) => ({
  min_us: 900,
  mean_us: p95ms * 700,
  max_us: p95ms * 2000,
  stdev_us: p95ms * 300,
  p50_us: p95ms * 500,
  p90_us: p95ms * 900,
  p95_us: p95ms * 1000,
  p99_us: p95ms * 1500,
  capped: false,
});

export function reportSteps() {
  return {
    run: { id: "01M9DPMZ4M30YGTH0ETJD5C52E" },
    scenario_yaml: SCENARIO_YAML,
    summary: {
      count: 630,
      errors: 21,
      rps: 207.30503,
      mean_ms: 23,
      p95_ms: 42,
      stats: stats(42),
    },
    steps: [
      { step_id: "a", count: 210, error_count: 0, status_counts: { 200: 210 }, p95_ms: 8, stats: stats(8) },
      { step_id: "b", count: 210, error_count: 0, status_counts: { 200: 210 }, p95_ms: 24, stats: stats(24) },
      { step_id: "c", count: 210, error_count: 21, status_counts: { 200: 189, 500: 21 }, p95_ms: 43, stats: stats(43) },
    ],
    speed_bands: {
      overall: { slow_ms: 3000, basis: "default", own: false, fast: 609, within: 0, over: 0 },
      steps: [
        { step_id: "a", slow_ms: 3000, basis: "default", own: false, fast: 210, within: 0, over: 0 },
        { step_id: "b", slow_ms: 3000, basis: "default", own: false, fast: 210, within: 0, over: 0 },
        { step_id: "c", slow_ms: 3000, basis: "default", own: false, fast: 189, within: 0, over: 0 },
      ],
    },
    sample: { selected: "passed", default: "passed", split: true },
  };
}

/** 유지 구간으로 본 run: 다른 기준(전체 구간)의 값이 든 `basis` 블록이 더해진다. */
export function reportSteady() {
  return {
    ...reportSteps(),
    basis: {
      selected: "steady",
      other: { rps: 182.1647, p95_ms: 45, error_rate: 0.33393994540491356, count: 1099 },
    },
  };
}

/** reportSteps()에 맞는 인쇄 화면(표준판)에서 읽은 것. */
export function screenSteps() {
  return {
    ident: "#D5C52E",
    basisOther: null,
    vbox: { big: "기준 미설정", sub: "판정 기준을 정하지 않은 측정" },
    kpis: [
      { label: "처리량", value: "207.3", unit: "건/초", explain: "1초에 처리한 요청 수. 클수록 많이 감당합니다.", target: "목표 없음 (참고값)" },
      { label: "평균 응답 시간", value: "0.02초", unit: "", explain: "요청을 보내고 답을 받기까지 걸린 시간의 평균.", target: "목표 없음 (참고값)" },
      { label: "95% 응답 시간", value: "0.04초", unit: "", explain: "100번 중 95번은 이 시간 안에 답을 받았습니다.", target: "목표 없음 (참고값)" },
      { label: "오류율", value: "3.3%", unit: "", explain: "전체 요청 중 실패한 비율. 실패 21건 / 전체 630건", target: "목표 없음 (참고값)" },
    ],
    steps: {
      headers: ["요청 수", "95% 응답", "2xx", "500", "상태"],
      rows: [
        { name: "① a", cells: ["210", "8ms", "210", "–", "● 정상"], smalls: [[], [], [], [], []] },
        { name: "② b", cells: ["210", "0.02초", "210", "–", "● 정상"], smalls: [[], [], [], [], []] },
        { name: "③ c", cells: ["210", "0.04초", "189", "21", "▲ 오류 있음"], smalls: [[], [], [], [], ["오류 10.0%"]] },
      ],
      fragments: 1,
    },
    stats: null,
    speed: null,
    setup: null,
    foldNotes: [],
    remainder: null,
    setupLead: null,
    setupKinds: null,
  };
}

