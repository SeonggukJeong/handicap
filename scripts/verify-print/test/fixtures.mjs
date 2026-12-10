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

// ---- 기준을 건 시험(verify-print A2 Task 4) ----
// reportSteps()의 숫자(630건·오류 21·처리량 207.30503·평균 23ms·p95 42ms·최대 84ms, 단계 c p95 43ms)에서 손으로 적은 판정 줄이다.
// 기준은 crates/verify의 crit_fail(12개)·crit_pass(3개). 화면 글자도 검사기의 글자 함수 없이 손으로 적었다.

const verdictRow = (metric, direction, threshold, actual, passed, extra = {}) => ({
  metric,
  direction,
  threshold,
  actual,
  passed,
  ...extra,
});

/** 못 지킨 기준 12개: 서버 평가 순서(평균·p50·p90·p95·p99·최대 → 오류율·4xx 수·5xx 수·처리량 → 단계 기준). 못 지킴 8 · 지킴 4. */
export function reportCritFail() {
  const r = reportSteps();
  r.verdict = {
    passed: false,
    criteria: [
      verdictRow("mean_ms", "max", 5000, 23, true),
      verdictRow("p50_ms", "max", 5000, 21, true),
      verdictRow("p90_ms", "max", 1, 37.8, false),
      verdictRow("p95_ms", "max", 1, 42, false),
      verdictRow("p99_ms", "max", 1, 63, false),
      verdictRow("max_ms", "max", 1, 84, false),
      verdictRow("error_rate", "max", 0.01, 0.0333333333, false),
      verdictRow("4xx_count", "max", 0, 0, true),
      verdictRow("5xx_count", "max", 0, 21, false),
      verdictRow("rps", "min", 100000, 207.30503, false),
      verdictRow("p95_ms", "max", 1, 43, false, { target: "c" }),
      verdictRow("error_rate", "max", 0.5, 0, true, { target: "a" }),
    ],
  };
  return r;
}

/** crates/verify의 crit_fail 기준 12개(판정 줄 12개와 1:1). */
export const critFailCriteria = () => ({
  max_mean_ms: 5000,
  max_p50_ms: 5000,
  max_percentiles_ms: [{ percentile: 90, max_ms: 1 }],
  max_p95_ms: 1,
  max_p99_ms: 1,
  max_max_ms: 1,
  max_error_rate: 0.01,
  max_4xx_count: 0,
  max_5xx_count: 0,
  min_rps: 100000,
  step_criteria: [
    { metric: "p95_ms", op: "max", threshold: 1, target: "c" },
    { metric: "error_rate", op: "max", threshold: 0.5, target: "a" },
  ],
});

/** crates/verify의 crit_pass 기준 3개. */
export const critPassCriteria = () => ({ max_p95_ms: 5000, max_error_rate: 0.5, min_rps: 1 });

/** 표의 한 줄(네 칸) — 손으로 적은 글자. */
const critRow = (name, target, actual, judgement) => ({ name, target, actual, judgement });

const R = {
  p50: critRow("50% 응답 시간", "5,000ms 이하", "21ms", "● 달성"),
  p90: critRow("90% 응답 시간", "1ms 이하", "37.8ms", "✕ 미달"),
  p99: critRow("99% 응답 시간", "1ms 이하", "63ms", "✕ 미달"),
  max: critRow("최대 응답 시간", "1ms 이하", "84ms", "✕ 미달"),
  c4xx: critRow("4xx 응답 수", "0건 이하", "0건", "● 달성"),
  c5xx: critRow("5xx 응답 수", "0건 이하", "21건", "✕ 미달"),
  stepP95: critRow("c · 95% 응답 시간", "1ms 이하", "43ms", "✕ 미달"),
  stepErr: critRow("a · 오류율", "50.00% 이하", "0.00%", "● 달성"),
};

const copyRows = (rows) => rows.map((r) => ({ ...r }));

/** 지표 칸 밖 줄 8개를 판정 줄 순서로(부록 표와 같다). */
export const critFailAllRows = () => copyRows([R.p50, R.p90, R.p99, R.max, R.c4xx, R.c5xx, R.stepP95, R.stepErr]);

/** 표준판의 본문 표: 못 지킨 5줄 먼저 + 지킨 첫 줄 = 6줄, 나머지 둘은 「외 2개 기준 모두 달성」. */
export const critFailStandardRows = () => copyRows([R.p90, R.p99, R.max, R.c5xx, R.stepP95, R.p50]);

const emptyOthers = () => ({ rows: [], rest: null, oneLine: null });

/** reportCritFail()에 맞는 화면. kind = "standard" | "summary". */
export function screenCritFail(kind = "standard") {
  const base = screenSteps();
  const targets = [
    "목표 100,000.0건/초 이상 ✕ 미달 (측정 207.3건/초)",
    "목표 5,000ms 이하 ● 달성 (측정 23ms)",
    "목표 1ms 이하 ✕ 미달 (측정 42ms)",
    "목표 1.00% 이하 ✕ 미달 (측정 3.33%)",
  ];
  const screen = {
    ...base,
    vbox: { big: "✕ 부적합", sub: "평가한 기준 12개 중 8개 미달" },
    kpis: base.kpis.map((k, i) => ({ ...k, target: targets[i] })),
    summary: ["90% 응답 시간이 기준을 넘었습니다 (측정 37.8ms, 기준 1ms 이하) 외 7개"],
    stats: statsTable(),
    speed: speedTable(),
    others: emptyOthers(),
    appendix: null,
  };
  if (kind === "summary") {
    screen.others = { rows: copyRows([R.p90, R.p99, R.max]), rest: "외 미달 2개 — 표준판 참조", oneLine: null };
  } else {
    screen.others = { rows: critFailStandardRows(), rest: "외 2개 기준 모두 달성", oneLine: null };
    screen.appendix = { rows: critFailAllRows(), fragments: 1 };
  }
  return screen;
}

/** 지킨 기준 3개(95% 응답 시간·오류율·처리량) — 평균 칸만 목표가 없다. */
export function reportCritPass() {
  const r = reportSteps();
  r.verdict = {
    passed: true,
    criteria: [
      verdictRow("p95_ms", "max", 5000, 42, true),
      verdictRow("error_rate", "max", 0.5, 0.0333333333, true),
      verdictRow("rps", "min", 1, 207.30503, true),
    ],
  };
  return r;
}

export function screenCritPass() {
  const base = screenSteps();
  const targets = [
    "목표 1.0건/초 이상 ● 달성 (측정 207.3건/초)",
    "목표 없음 (참고값)",
    "목표 5,000ms 이하 ● 달성 (측정 42ms)",
    "목표 50.00% 이하 ● 달성 (측정 3.33%)",
  ];
  return {
    ...base,
    vbox: { big: "● 적합", sub: "평가한 기준 3개 모두 달성" },
    kpis: base.kpis.map((k, i) => ({ ...k, target: targets[i] })),
    summary: ["기준 3개를 모두 지켰습니다"],
    stats: statsTable(),
    speed: speedTable(),
    others: emptyOthers(),
    appendix: null,
  };
}

// ---- 인쇄 화면의 날것(브라우저가 읽어 온 그대로): 단계별 결과 한 절 ----
const rawCell = (text, opt = {}) => ({ text, small: [], rowSpan: 1, colSpan: 1, cls: "", nameText: null, ...opt });

/** 기준이 없는 run의 날것 한 쪽(단계별 결과 표 하나). */
export function rawStepsPage() {
  const bad = rawCell("▲ 오류 있음오류 10.0%", { small: ["오류 10.0%"] });
  const head = [
    [rawCell("단계"), rawCell("요청 수"), rawCell("95% 응답"), rawCell("2xx"), rawCell("500"), rawCell("상태")],
  ];
  const line = (name, text, p95, ok, err, status) => [
    rawCell(`${name} GET /x`, { nameText: name }),
    rawCell(text),
    rawCell(p95),
    rawCell(ok),
    rawCell(err),
    status,
  ];
  return {
    meta: [],
    vbox: null,
    kpis: [],
    sections: [
      {
        title: "2. 단계별 결과",
        lead: [],
        notes: [],
        table: {
          head,
          body: [
            line("① a", "210", "8ms", "210", "–", rawCell("● 정상")),
            line("② b", "210", "0.02초", "210", "–", rawCell("● 정상")),
            line("③ c", "210", "0.04초", "189", "21", bad),
          ],
        },
      },
    ],
  };
}
