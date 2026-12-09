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


const nothing = () => Array.from({ length: 8 }, () => []);

/** reportSteps()에 맞는 「응답 시간 통계」 표. 값은 손으로 계산해 적었다(최소·최대·p* 버림, 평균·표준편차 반올림). */
export function statsTable() {
  const row = (name, cells) => ({ name, cells, smalls: nothing() });
  return {
    headers: ["최소", "평균", "p50", "p90", "p95", "p99", "최대", "표준편차"],
    rows: [
      row("① a", ["900µs", "6", "4", "7", "8", "12", "16", "2"]),
      row("② b", ["900µs", "17", "12", "21", "24", "36", "48", "7"]),
      row("③ c", ["900µs", "30", "21", "38", "43", "64", "86", "13"]),
      row("모든 단계", ["900µs", "29", "21", "37", "42", "63", "84", "13"]),
    ],
    fragments: 1,
  };
}

/** reportSteps()에 맞는 「응답 속도 구간」 표. 막대 칸은 비워 둔다. */
export function speedTable() {
  const row = (name, cells) => ({ name, cells, smalls: cells.map(() => []) });
  return {
    headers: ["응답 속도 비율", "1초 미만", "1초–3초", "3초 초과", "실패"],
    rows: [
      row("① a", ["", "100.0%", "0.0%", "0.0%", "0.0%"]),
      row("② b", ["", "100.0%", "0.0%", "0.0%", "0.0%"]),
      row("③ c", ["", "100.0%", "0.0%", "0.0%", "▲ 10.0%"]),
      row("모든 단계", ["", "100.0%", "0.0%", "0.0%", "3.3%"]),
    ],
    fragments: 1,
  };
}

const SETUP_YAML = `version: 1
name: steps
setup:
  steps:
    - id: login
      name: login
      type: http
      request: { method: POST, url: u }
    - id: token
      name: token
      type: http
      request: { method: GET, url: u }
`;

/** 준비 스텝이 있는 리포트: login 5건(200 5건), token 5건(200 3건 · 응답 없음 2건, 연결 거부 2건). 본 단계는 reportSteps()와 같다. */
export function reportSetup() {
  const r = reportSteps();
  r.scenario_yaml = r.scenario_yaml.replace("version: 1\nname: steps\n", SETUP_YAML);
  r.setup = {
    ok: 3,
    failed: 2,
    interrupted: 0,
    steps: [
      { step_id: "login", count: 5, errors: 0, p50_ms: 12, p95_ms: 20, max_ms: 30, status_counts: { 200: 5 }, failure_kinds: {} },
      { step_id: "token", count: 5, errors: 2, p50_ms: 8, p95_ms: 60000, max_ms: 61000, status_counts: { 0: 2, 200: 3 }, failure_kinds: { connect_refused: 2 } },
    ],
  };
  return r;
}

/** reportSetup()에 맞는 준비 스텝 표·머리 문장·실패 종류 줄(닫힌 모델). 글자는 손으로 적었다. */
export function setupFixture() {
  const row = (name, cells) => ({ name, cells, smalls: cells.map(() => []) });
  return {
    setup: {
      headers: ["요청 수", "오류", "50% 응답", "95% 응답", "최대", "응답 코드별 건수"],
      rows: [
        row("1 login", ["5", "0", "12", "20", "30", "200: 5"]),
        row("2 token", ["5", "2", "8", "≥ 60,000", "≥ 60,000", "응답 없음: 2 · 200: 3"]),
      ],
      fragments: 1,
    },
    setupLead:
      "가상 사용자 5명 중 3명이 준비를 마쳤고 2명이 실패했습니다. 실패한 사용자는 본 스텝을 실행하지 않았습니다. 준비 스텝은 사용자마다 한 번 실행하며, 위 단계별 결과와 요약 숫자에는 들어가지 않습니다.",
    setupKinds: "실패 종류: 연결 거부 2",
  };
}

/** 60초를 넘긴 응답이 있는 리포트: c의 최대·p99가 60초 칸. 평균은 capped라 「이상」. */
export function reportOver60() {
  const r = reportSteps();
  for (const s of [r.steps[2].stats, r.summary.stats]) {
    s.max_us = 60_000_000;
    s.capped = true;
  }
  return r;
}

/** reportSteps()에 맞는 표준판 전체 화면(통계·속도 구간 표까지). */
export function screenFull() {
  return { ...screenSteps(), stats: statsTable(), speed: speedTable() };
}
