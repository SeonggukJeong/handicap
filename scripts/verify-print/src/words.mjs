// 인쇄 화면의 낱말. ui/src/i18n/ko.ts에서 옮겨 적은 것이며 test/words.test.mjs가 주석의 ko.ts 열쇠와 함께 글자를 대조한다.
export const W = {
  dash: "–", // ko.ts: print.fmt.noTarget (U+2013)
  speedDash: "—", // ko.ts: print.speed.dash (U+2014)
  msUnderOne: "1ms 미만", // ko.ts: print.fmt.msUnderOne
  capSec: "60초 이상", // ko.ts: print.fmt.capSec
  pctUnderTenth: "0.1% 미만", // ko.ts: print.fmt.pctUnderTenth
  rpsUnit: "건/초", // ko.ts: print.fmt.rpsUnit
  statCapped: "≥\u00a060,000", // ko.ts: report.stats.capped
  orMore: (s) => `${s} 이상`, // ko.ts: print.fmt.orMore
  msUnit: (n) => `${n}ms`, // ko.ts: print.fmt.ms
  secUnit: (v) => `${v}초`, // ko.ts: print.fmt.sec
  statUs: (n) => `${n}µs`, // ko.ts: print.stats.us
  noCriteria: "기준 미설정", // ko.ts: print.verdict.noCriteria
  kpiNoTarget: "목표 없음 (참고값)", // ko.ts: print.kpi.noTarget
  kpiRps: "처리량", // ko.ts: print.kpi.rps.label
  kpiMean: "평균 응답 시간", // ko.ts: print.kpi.mean.label
  kpiP95: "95% 응답 시간", // ko.ts: print.kpi.p95.label
  kpiErr: "오류율", // ko.ts: print.kpi.errorRate.label
  kpiRpsExplain: "1초에 처리한 요청 수. 클수록 많이 감당합니다.", // ko.ts: print.kpi.rps.explain
  kpiMeanExplain: "요청을 보내고 답을 받기까지 걸린 시간의 평균.", // ko.ts: print.kpi.mean.explain
  kpiP95Explain: "100번 중 95번은 이 시간 안에 답을 받았습니다.", // ko.ts: print.kpi.p95.explain
  kpiErrExplain: (errors, total) => `전체 요청 중 실패한 비율. 실패 ${errors}건 / 전체 ${total}건`, // ko.ts: print.kpi.errorRate.explain
  basisSteady: "유지 구간", // ko.ts: report.basis.steady
  basisWhole: "전체 구간", // ko.ts: report.basis.whole
  otherLine: (label, rps, p95, errPct) =>
    `${label}: 초당 요청 ${rps} · ${p95 === null ? "p95 —" : `p95 ${p95}`} · 오류 ${errPct}`, // ko.ts: report.basis.otherLine
  colCount: "요청 수", // ko.ts: print.columns.count
  colP95: "95% 응답", // ko.ts: print.columns.p95
  colStatus: "상태", // ko.ts: print.columns.status
  class2xx: "2xx", // ko.ts: print.table.class2xx
  statusOk: "● 정상", // ko.ts: print.status.ok
  statusHasErrors: "▲ 오류 있음", // ko.ts: print.status.hasErrors
  errorSmall: (pct) => `오류 ${pct}`, // ko.ts: print.status.errorSmall
  msExact: (s) => `${s}ms`, // ko.ts: print.fmt.msExact
  class3xx: "3xx", // ko.ts: print.table.class3xx
  folded4xx: "기타 4xx", // ko.ts: print.table.folded4xx
  folded5xx: "기타 5xx", // ko.ts: print.table.folded5xx
  foldedOther: "기타 코드", // ko.ts: print.table.foldedOther
  colNone: "응답 없음", // ko.ts: print.table.none
  colNotSent: "보내지 않음", // ko.ts: print.table.notSent
  colResidual: "그중: 응답 받은 뒤 실패", // ko.ts: print.table.residual
  foldNote: (label, parts) => `※ ${label}: ${parts}`, // ko.ts: print.columns.foldNote
  foldPart: (code, n) => `${code} ${n}건`, // ko.ts: print.columns.foldPart
  remainderLine: (n, parts) => `나머지 ${n}개 단계: ${parts} (전체 목록은 표준판)`, // ko.ts: print.status.remainder.line
  remainderAllOk: (n) => `나머지 ${n}개 단계: 모두 정상`, // ko.ts: print.status.remainder.allOk
  statsTotal: "모든 단계", // ko.ts: print.stats.total
  statsCols: ["단계", "최소", "평균", "p50", "p90", "p95", "p99", "최대", "표준편차"], // ko.ts: print.stats.cols
  speedTotal: "모든 단계", // ko.ts: print.speed.totalRow
  speedColBar: "응답 속도 비율", // ko.ts: print.speed.colBar
  speedColFail: "실패", // ko.ts: print.speed.colFail
  speedHeadWithin: (b) => `1초–${b}`, // ko.ts: print.speed.headWithin
  speedHeadOver: (b) => `${b} 초과`, // ko.ts: print.speed.headOver
  speedHeadIn: (b) => `${b} 이내`, // ko.ts: print.speed.headIn
  speedWithinMerged: (b, p) => `${b} 이내 ${p}`, // ko.ts: print.speed.withinMerged
  setupClosedPrefix: "가상 사용자 ", // ko.ts: print.setup.closed.prefix
  setupClosedUnit: "명", // ko.ts: print.setup.closed.unit
  setupClosedGa: "이", // ko.ts: print.setup.closed.ga
  setupClosedEun: "은", // ko.ts: print.setup.closed.eun
  setupClosedFailedSentence: "실패한 사용자는 본 스텝을 실행하지 않았습니다. ", // ko.ts: print.setup.closed.failedSentence
  setupClosedTail: "준비 스텝은 사용자마다 한 번 실행하며, 위 단계별 결과와 요약 숫자에는 들어가지 않습니다.", // ko.ts: print.setup.closed.tail
  setupOpenPrefix: "슬롯 ", // ko.ts: print.setup.open.prefix
  setupOpenUnit: "개", // ko.ts: print.setup.open.unit
  setupOpenGa: "가", // ko.ts: print.setup.open.ga
  setupOpenEun: "는", // ko.ts: print.setup.open.eun
  setupOpenFailedSentence: "실패한 슬롯은 run에서 빠졌습니다. ", // ko.ts: print.setup.open.failedSentence
  setupOpenTail: "준비 스텝은 슬롯마다 한 번 실행하며, 위 단계별 결과와 요약 숫자에는 들어가지 않습니다.", // ko.ts: print.setup.open.tail
  setupOf: " 중 ", // ko.ts: print.setup.of
  setupDoneAll: " 모두 준비를 마쳤습니다. ", // ko.ts: print.setup.doneAll
  setupDone: " 준비를 마쳤습니다. ", // ko.ts: print.setup.done
  setupDoneThenFail: " 준비를 마쳤고 ", // ko.ts: print.setup.doneThenFail
  setupColCount: "요청 수", // ko.ts: print.setup.colCount
  setupColErrors: "오류", // ko.ts: print.setup.colErrors
  setupColP50: "50% 응답", // ko.ts: print.setup.colP50
  setupColP95: "95% 응답", // ko.ts: print.setup.colP95
  setupColMax: "최대", // ko.ts: print.setup.colMax
  setupColCodes: "응답 코드별 건수", // ko.ts: print.setup.colCodes
  setupFailedWord: "실패", // ko.ts: print.setup.failedWord
  setupFailedEnd: "했습니다. ", // ko.ts: print.setup.failedEnd
  setupInterrupted: " 준비 도중 측정이 끝났습니다. ", // ko.ts: print.setup.interrupted
  setupKindsLead: "실패 종류: ", // ko.ts: print.setup.kindsLead
  setupKindsSep: " · ", // ko.ts: print.setup.kindsSep
  setupKindCount: (label, n) => `${label} ${n}`, // ko.ts: print.setup.kindCount
  setupCodeCount: (label, n) => `${label}: ${n}`, // ko.ts: print.setup.codeCount
  setupCodeSep: " · ", // ko.ts: print.setup.codeSep
  otherOs: (n) => `기타 (운영체제 오류 ${n})`, // ko.ts: report.errorKinds.otherOs
  secSteps: "단계별 결과", // ko.ts: print.section.steps (번호 뗀 글자)
  secStats: "단계별 응답 시간 통계", // ko.ts: print.section.stats (번호 뗀 글자)
  secSetup: "준비 스텝 결과", // ko.ts: print.section.setup (번호 뗀 글자)
  secSpeed: "단계별 응답 속도 구간", // ko.ts: print.section.speed (번호 뗀 글자)
  secOverview: "종합 결과", // ko.ts: print.section.overview (번호 뗀 글자)
  appendixOther: (no) => (no === null ? "부록. 그 밖의 기준 전체" : `부록 ${no}. 그 밖의 기준 전체`), // ko.ts: print.section.appendixOther
  criteriaTitle: "그 밖의 기준", // ko.ts: print.criteria.title
  secContinued: " (이어짐)", // ko.ts: print.section.continued
  metaIdent: "측정 식별", // ko.ts: print.doc.metaIdent
  metaBasisOther: "참고", // ko.ts: print.doc.metaBasisOther
  pctUnder: (unit) => `${unit}% 미만`, // ko.ts: print.fmt.pctUnder
  tiny: "(기준과 차이가 아주 작음)", // ko.ts: print.fmt.tiny
  countUnit: (n) => `${n}건`, // ko.ts: print.criteria.count
  noSample: "통과한 요청 없음", // ko.ts: report.sample.noSample
  verdictFail: "✕ 부적합", // ko.ts: print.verdict.fail
  verdictPass: "● 적합", // ko.ts: print.verdict.pass
  verdictSubFail: (n, m) => `평가한 기준 ${n}개 중 ${m}개 미달`, // ko.ts: print.verdict.subFail
  verdictSubPass: (n) => `평가한 기준 ${n}개 모두 달성`, // ko.ts: print.verdict.subPass
  kpiTargetMax: (t) => `목표 ${t} 이하`, // ko.ts: print.kpi.targetMax
  kpiTargetMin: (t) => `목표 ${t} 이상`, // ko.ts: print.kpi.targetMin
  kpiMet: "● 달성", // ko.ts: print.kpi.met
  kpiMissed: "✕ 미달", // ko.ts: print.kpi.missed
  kpiMeasured: (v) => `(측정 ${v})`, // ko.ts: print.kpi.measured
  kpiMeasuredTiny: (v) => `(측정 ${v}, 기준과 차이가 아주 작음)`, // ko.ts: print.kpi.measuredTiny
  kpiMeasuredNone: (v) => `(${v})`, // ko.ts: print.kpi.measuredNone
  criteriaPass: "● 달성", // ko.ts: print.criteria.pass
  criteriaFail: "✕ 미달", // ko.ts: print.criteria.fail
  criteriaStepName: (step, name) => `${step} · ${name}`, // ko.ts: print.criteria.stepName
  criteriaTargetMax: (t) => `${t} 이하`, // ko.ts: print.criteria.targetMax
  criteriaTargetMin: (t) => `${t} 이상`, // ko.ts: print.criteria.targetMin
  criteriaAllMet: (n) => `외 ${n}개 기준 모두 달성`, // ko.ts: print.criteria.allMet
  criteriaRestMixed: (n, parts, ref) => `외 ${n}개 기준(${parts}) — ${ref} 참조`, // ko.ts: print.criteria.restMixed
  criteriaRestPass: (a) => `달성 ${a}`, // ko.ts: print.criteria.restPass
  criteriaRestFail: (b) => `미달 ${b}`, // ko.ts: print.criteria.restFail
  criteriaRestFailOnly: (n) => `외 미달 ${n}개 — 표준판 참조`, // ko.ts: print.criteria.restFailOnly
  criteriaOneLine: (n, m) => `그 밖의 기준 ${n}개 중 ${m}개 미달 — 표준판 참조`, // ko.ts: print.criteria.oneLine
  percentileName: (n) => `${n}% 응답 시간`, // ko.ts: print.criteria.percentileName
  // ko.ts: print.criteria.names (열쇠마다 name만 옮겼다)
  criteriaNames: {
    mean_ms: "평균 응답 시간",
    max_ms: "최대 응답 시간",
    p50_ms: "50% 응답 시간",
    p95_ms: "95% 응답 시간",
    p99_ms: "99% 응답 시간",
    error_rate: "오류율",
    rps: "처리량",
    "4xx_rate": "4xx 응답 비율",
    "5xx_rate": "5xx 응답 비율",
    "4xx_count": "4xx 응답 수",
    "5xx_count": "5xx 응답 수",
    min_window_rps: "가장 낮은 1초 처리량",
  },
  // 요약 문장(ko.ts print.sentence.*)
  sentAllMet: (n) => `기준 ${n}개를 모두 지켰습니다`, // ko.ts: print.sentence.allMet
  sentVerdictOver: (name, subj, actual, thr) => `${name}${subj} 기준을 넘었습니다 (측정 ${actual}, 기준 ${thr} 이하)`, // ko.ts: print.sentence.verdictOver
  sentVerdictUnder: (name, subj, actual, thr) => `${name}${subj} 기준에 못 미쳤습니다 (측정 ${actual}, 기준 ${thr} 이상)`, // ko.ts: print.sentence.verdictUnder
  sentVerdictNoSample: (name, subj, noSample, thr, op) =>
    `${name}${subj} 기준을 지키지 못했습니다 (${noSample}, 기준 ${thr} ${op === "max" ? "이하" : "이상"})`, // ko.ts: print.sentence.verdictNoSample
  sentMore: (n) => ` 외 ${n}개`, // ko.ts: print.sentence.more
  sentProblemHead: "문제 단계: ", // ko.ts: print.sentence.problemHead
  sentScattered: (step, pct) => `오류가 여러 단계에 흩어져 있습니다(가장 많은 곳: '${step}' ${pct}%).`, // ko.ts: print.sentence.scattered
  sentIdentityMain: (pct, step, what) => `오류의 ${pct}%는 '${step}'에서 났고, ${what}`, // ko.ts: print.sentence.identityMain
  sentIdentityMostly: (code) => `대부분 ${code}입니다.`, // ko.ts: print.sentence.identityMostly
  sentIdentityResidual: "응답은 받았지만 값을 꺼내거나 본문을 읽지 못했습니다.", // ko.ts: print.sentence.identityResidual
  sentIdentityNotSent: "앞 스텝이 값을 주지 않아 요청을 보내지 않았습니다.", // ko.ts: print.sentence.identityNotSent
  sentNoneCodePrefix: "응답 없음", // ko.ts: print.table.none
  sentFirstSeen: (elapsed) => ` 시작 ${elapsed} 뒤 처음 나타났습니다.`, // ko.ts: print.sentence.firstSeen
  sentContinuing: (elapsed) => ` 시작 ${elapsed} 뒤부터 계속 났습니다.`, // ko.ts: print.sentence.continuing
  sentHiddenUncounted: (step, code, n) => `'${step}'에서 ${code} 응답 ${n}건이 있었지만 응답 코드 검사가 없어 오류에서 제외됐습니다.`, // ko.ts: print.sentence.hiddenUncounted
  sentHiddenUncountedRule2: (step, code, n) =>
    `'${step}'에서 ${code} 응답 ${n}건이 있었지만 상태 코드를 보지 않도록 정한 단계라 오류에서 제외됐습니다.`, // ko.ts: print.sentence.hiddenUncountedRule2
  sentHiddenUnknown: (step, code, n) => `'${step}'에서 ${code} 응답 ${n}건이 있었지만 오류에 포함됐는지 확정할 수 없습니다.`, // ko.ts: print.sentence.hiddenUnknown
  sentSlow: (step, p95, thr) => `'${step}'(은)는 느립니다 (95% 응답 ${p95}, 기준 ${thr})`, // ko.ts: print.sentence.slow
  sentFallback: (p95) => `오류 없이 끝났습니다. 95% 응답 시간은 ${p95}입니다.`, // ko.ts: print.sentence.fallback
  unknownSubj: "(이)가", // ko.ts: print.criteria.unknownSubj
  // ko.ts: print.criteria.names (열쇠마다 subj만 옮겼다)
  criteriaSubj: {
    mean_ms: "이",
    max_ms: "이",
    p50_ms: "이",
    p95_ms: "이",
    p99_ms: "이",
    error_rate: "이",
    rps: "이",
    "4xx_rate": "이",
    "5xx_rate": "이",
    "4xx_count": "가",
    "5xx_count": "가",
    min_window_rps: "이",
  },
};

/** 전송 실패 종류(와이어 글자) → 화면 낱말. ko.ts: report.errorKinds.labels (test/words.test.mjs가 열쇠마다 대조한다). */
export const ERROR_KIND_LABELS = {
  connect_refused: "연결 거부",
  connection_reset: "연결 끊김(reset)",
  connect_timeout: "연결 수립 타임아웃",
  timeout: "요청 타임아웃",
  dns: "DNS 실패",
  tls: "TLS 실패",
  local_port_exhaustion: "테스터 포트 고갈",
  blank_var: "보내지 않음 (앞 스텝 값 없음)",
  read_body: "응답 본문 읽기 실패",
  status_assert: "상태 코드 검증 실패",
  http_status: "상태 코드 400 이상",
  extract: "값 추출 실패",
  unknown_var: "정의되지 않은 변수",
  malformed_template: "잘못된 변수 표기",
  cast_failed: "타입 변환 실패",
  connection_aborted: "연결 중단(abort)",
  network_unreachable: "네트워크 도달 불가",
  permission_denied: "연결 차단됨(권한)",
  too_many_open_files: "테스터 파일 핸들 부족",
  canceled: "요청 취소됨(연결 닫힘)",
  other: "기타",
};
