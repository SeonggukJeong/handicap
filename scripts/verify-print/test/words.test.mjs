import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { W, ERROR_KIND_LABELS, CODE_NAMES } from "../src/words.mjs";

const koTs = readFileSync(new URL("../../../ui/src/i18n/ko.ts", import.meta.url), "utf8");

// ko.ts는 NBSP를   이스케이프로 적는다.
const encode = (text) => text.replaceAll(String.fromCharCode(0xa0), "\\u00a0");
const escRe = (text) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/** 열쇠 경로(바깥부터)의 블록 본문. 각 블록은 `  key: {` 줄에서 같은 들여쓰기의 닫는 줄까지다. */
function section(path) {
  let text = koTs;
  path.forEach((key, depth) => {
    const m = new RegExp(`^( {${2 * (depth + 1)}})${escRe(key)}: \\{\\n`, "m").exec(text);
    assert.ok(m, `ko.ts block ${path.join(".")} (at ${key}) not found`);
    const from = m.index + m[0].length;
    const close = new RegExp(`^${m[1]}\\},?$`, "m").exec(text.slice(from));
    assert.ok(close, `ko.ts block ${path.join(".")} has no closing line`);
    text = text.slice(from, from + close.index);
  });
  return text;
}

// W 열쇠 → [ko.ts 열쇠 경로, 글자 또는 템플릿 조각들].
// 글자(string)는 `열쇠: "글자"`로, 조각 배열은 열쇠 줄과 템플릿의 고정 글자가 모두 그 블록에 있는지로 대조한다.
const fmt = ["print", "fmt"];
const SENT = ["print", "sentence"];
const kpi = (name) => ["print", "kpi", name];
const MAP = {
  dash: [fmt, "noTarget", "–"],
  speedDash: [["print", "speed"], "dash", "—"],
  msUnderOne: [fmt, "msUnderOne", "1ms 미만"],
  capSec: [fmt, "capSec", "60초 이상"],
  pctUnderTenth: [fmt, "pctUnderTenth", "0.1% 미만"],
  rpsUnit: [fmt, "rpsUnit", "건/초"],
  statCapped: [["report", "stats"], "capped", "≥\u00a060,000"],
  orMore: [fmt, "orMore", ["orMore: (s: string) => `${s} 이상`"]],
  msUnit: [fmt, "ms", ["ms: (n: number) => `${n}ms`"]],
  secUnit: [fmt, "sec", ["sec: (v: string) => `${v}초`"]],
  statUs: [["print", "stats"], "us", ["us: (n: number) => `${n}µs`"]],
  noCriteria: [["print", "verdict"], "noCriteria", "기준 미설정"],
  kpiNoTarget: [["print", "kpi"], "noTarget", "목표 없음 (참고값)"],
  kpiRps: [kpi("rps"), "label", "처리량"],
  kpiMean: [kpi("mean"), "label", "평균 응답 시간"],
  kpiP95: [kpi("p95"), "label", "95% 응답 시간"],
  kpiErr: [kpi("errorRate"), "label", "오류율"],
  kpiRpsExplain: [kpi("rps"), "explain", "1초에 처리한 요청 수. 클수록 많이 감당합니다."],
  kpiMeanExplain: [kpi("mean"), "explain", "요청을 보내고 답을 받기까지 걸린 시간의 평균."],
  kpiP95Explain: [kpi("p95"), "explain", "100번 중 95번은 이 시간 안에 답을 받았습니다."],
  kpiErrExplain: [
    kpi("errorRate"),
    "explain",
    ["explain: (errors: string, total: string) =>", "`전체 요청 중 실패한 비율. 실패 ${errors}건 / 전체 ${total}건`"],
  ],
  basisSteady: [["report", "basis"], "steady", "유지 구간"],
  basisWhole: [["report", "basis"], "whole", "전체 구간"],
  otherLine: [
    ["report", "basis"],
    "otherLine",
    [
      "otherLine: (label: string, rps: string, p95: string | null, errPct: string) =>",
      "`${label}: 초당 요청 ${rps} · ${p95 === null ? \"p95 —\" : `p95 ${p95}`} · 오류 ${errPct}`",
    ],
  ],
  colCount: [["print", "columns"], "count", "요청 수"],
  colP95: [["print", "columns"], "p95", "95% 응답"],
  colStatus: [["print", "columns"], "status", "상태"],
  class2xx: [["print", "table"], "class2xx", "2xx"],
  statusOk: [["print", "status"], "ok", "● 정상"],
  statusHasErrors: [["print", "status"], "hasErrors", "▲ 오류 있음"],
  errorSmall: [["print", "status"], "errorSmall", ["errorSmall: (pct: string) => `오류 ${pct}`"]],
  msExact: [fmt, "msExact", ["msExact: (s: string) => `${s}ms`"]],
  class3xx: [["print", "table"], "class3xx", "3xx"],
  folded4xx: [["print", "table"], "folded4xx", "기타 4xx"],
  folded5xx: [["print", "table"], "folded5xx", "기타 5xx"],
  foldedOther: [["print", "table"], "foldedOther", "기타 코드"],
  colNone: [["print", "table"], "none", "응답 없음"],
  colNotSent: [["print", "table"], "notSent", "보내지 않음"],
  colResidual: [["print", "table"], "residual", "그중: 응답 받은 뒤 실패"],
  foldNote: [["print", "columns"], "foldNote", ["foldNote: (label: string, parts: string) => `※ ${label}: ${parts}`"]],
  foldPart: [["print", "columns"], "foldPart", ["foldPart: (code: number, n: string) => `${code} ${n}건`"]],
  remainderLine: [
    ["print", "status", "remainder"],
    "line",
    ["line: (n: number, parts: string) =>", "`나머지 ${n}개 단계: ${parts} (전체 목록은 표준판)`"],
  ],
  remainderAllOk: [["print", "status", "remainder"], "allOk", ["allOk: (n: number) => `나머지 ${n}개 단계: 모두 정상`"]],
  statsTotal: [["print", "stats"], "total", "모든 단계"],
  statsCols: [["print", "stats"], "cols", [`cols: [${W.statsCols.map((c) => JSON.stringify(c)).join(", ")}]`]],
  speedTotal: [["print", "speed"], "totalRow", "모든 단계"],
  speedColBar: [["print", "speed"], "colBar", "응답 속도 비율"],
  speedColFail: [["print", "speed"], "colFail", "실패"],
  speedHeadFast: [["print", "speed"], "headFast", "1초 미만"],
  speedHeadWithinMixed: [["print", "speed"], "headWithinMixed", "1초–기준"],
  speedHeadOverMixed: [["print", "speed"], "headOverMixed", "기준 초과"],
  speedHeadInMixed: [["print", "speed"], "headInMixed", "기준 이내"],
  speedHeadWithin: [["print", "speed"], "headWithin", ["headWithin: (b: string) => `1초–${b}`"]],
  speedHeadOver: [["print", "speed"], "headOver", ["headOver: (b: string) => `${b} 초과`"]],
  speedHeadIn: [["print", "speed"], "headIn", ["headIn: (b: string) => `${b} 이내`"]],
  speedWithinMerged: [["print", "speed"], "withinMerged", ["withinMerged: (b: string, p: string) => `${b} 이내 ${p}`"]],
  setupClosedPrefix: [["print", "setup", "closed"], "prefix", "가상 사용자 "],
  setupClosedUnit: [["print", "setup", "closed"], "unit", "명"],
  setupClosedGa: [["print", "setup", "closed"], "ga", "이"],
  setupClosedEun: [["print", "setup", "closed"], "eun", "은"],
  setupClosedFailedSentence: [["print", "setup", "closed"], "failedSentence", "실패한 사용자는 본 스텝을 실행하지 않았습니다. "],
  setupClosedTail: [
    ["print", "setup", "closed"],
    "tail",
    "준비 스텝은 사용자마다 한 번 실행하며, 위 단계별 결과와 요약 숫자에는 들어가지 않습니다.",
  ],
  setupOpenPrefix: [["print", "setup", "open"], "prefix", "슬롯 "],
  setupOpenUnit: [["print", "setup", "open"], "unit", "개"],
  setupOpenGa: [["print", "setup", "open"], "ga", "가"],
  setupOpenEun: [["print", "setup", "open"], "eun", "는"],
  setupOpenFailedSentence: [["print", "setup", "open"], "failedSentence", "실패한 슬롯은 run에서 빠졌습니다. "],
  setupOpenTail: [
    ["print", "setup", "open"],
    "tail",
    "준비 스텝은 슬롯마다 한 번 실행하며, 위 단계별 결과와 요약 숫자에는 들어가지 않습니다.",
  ],
  setupOf: [["print", "setup"], "of", " 중 "],
  setupDoneAll: [["print", "setup"], "doneAll", " 모두 준비를 마쳤습니다. "],
  setupDone: [["print", "setup"], "done", " 준비를 마쳤습니다. "],
  setupDoneThenFail: [["print", "setup"], "doneThenFail", " 준비를 마쳤고 "],
  setupColCount: [["print", "setup"], "colCount", "요청 수"],
  setupColErrors: [["print", "setup"], "colErrors", "오류"],
  setupColP50: [["print", "setup"], "colP50", "50% 응답"],
  setupColP95: [["print", "setup"], "colP95", "95% 응답"],
  setupColMax: [["print", "setup"], "colMax", "최대"],
  setupColCodes: [["print", "setup"], "colCodes", "응답 코드별 건수"],
  setupFailedWord: [["print", "setup"], "failedWord", "실패"],
  setupFailedEnd: [["print", "setup"], "failedEnd", "했습니다. "],
  setupInterrupted: [["print", "setup"], "interrupted", " 준비 도중 측정이 끝났습니다. "],
  setupKindsLead: [["print", "setup"], "kindsLead", "실패 종류: "],
  setupKindsSep: [["print", "setup"], "kindsSep", " · "],
  setupKindCount: [["print", "setup"], "kindCount", ["kindCount: (label: string, n: string) => `${label} ${n}`"]],
  setupCodeCount: [["print", "setup"], "codeCount", ["codeCount: (label: string, n: string) => `${label}: ${n}`"]],
  setupCodeSep: [["print", "setup"], "codeSep", " · "],
  otherOs: [["report", "errorKinds"], "otherOs", ["otherOs: (n: string) => `기타 (운영체제 오류 ${n})`"]],
  secSteps: [["print", "section"], "steps", ['steps: "2. 단계별 결과"']],
  secStats: [["print", "section"], "stats", ["stats: (n: number) => `${n}. 단계별 응답 시간 통계`"]],
  secSetup: [["print", "section"], "setup", ["setup: (n: number) => `${n}. 준비 스텝 결과`"]],
  secSpeed: [["print", "section"], "speed", ["speed: (n: number) => `${n}. 단계별 응답 속도 구간`"]],
  secOverview: [["print", "section"], "overview", ['overview: "1. 종합 결과"']],
  appendixOther: [
    ["print", "section"],
    "appendixOther",
    [
      "appendixOther: (no: string | null) =>",
      'no === null ? "부록. 그 밖의 기준 전체" : `부록 ${no}. 그 밖의 기준 전체`',
    ],
  ],
  criteriaTitle: [["print", "criteria"], "title", "그 밖의 기준"],
  secContinued: [["print", "section"], "continued", " (이어짐)"],
  metaIdent: [["print", "doc"], "metaIdent", "측정 식별"],
  metaBasisOther: [["print", "doc"], "metaBasisOther", "참고"],
  pctUnder: [fmt, "pctUnder", ["pctUnder: (unit: string) => `${unit}% 미만`"]],
  tiny: [fmt, "tiny", "(기준과 차이가 아주 작음)"],
  countUnit: [["print", "criteria"], "count", ["count: (n: string) => `${n}건`"]],
  noSample: [["report", "sample"], "noSample", "통과한 요청 없음"],
  verdictFail: [["print", "verdict"], "fail", "✕ 부적합"],
  verdictPass: [["print", "verdict"], "pass", "● 적합"],
  verdictSubFail: [
    ["print", "verdict"],
    "subFail",
    ["subFail: (n: number, m: number) => `평가한 기준 ${n}개 중 ${m}개 미달`"],
  ],
  verdictSubPass: [["print", "verdict"], "subPass", ["subPass: (n: number) => `평가한 기준 ${n}개 모두 달성`"]],
  kpiTargetMax: [["print", "kpi"], "targetMax", ["targetMax: (t: string) => `목표 ${t} 이하`"]],
  kpiTargetMin: [["print", "kpi"], "targetMin", ["targetMin: (t: string) => `목표 ${t} 이상`"]],
  kpiMet: [["print", "kpi"], "met", "● 달성"],
  kpiMissed: [["print", "kpi"], "missed", "✕ 미달"],
  kpiMeasured: [["print", "kpi"], "measured", ["measured: (v: string) => `(측정 ${v})`"]],
  kpiMeasuredTiny: [
    ["print", "kpi"],
    "measuredTiny",
    ["measuredTiny: (v: string) => `(측정 ${v}, 기준과 차이가 아주 작음)`"],
  ],
  kpiMeasuredNone: [["print", "kpi"], "measuredNone", ["measuredNone: (v: string) => `(${v})`"]],
  criteriaPass: [["print", "criteria"], "pass", "● 달성"],
  criteriaFail: [["print", "criteria"], "fail", "✕ 미달"],
  criteriaStepName: [
    ["print", "criteria"],
    "stepName",
    ["stepName: (step: string, name: string) => `${step} · ${name}`"],
  ],
  criteriaTargetMax: [["print", "criteria"], "targetMax", ["targetMax: (t: string) => `${t} 이하`"]],
  criteriaTargetMin: [["print", "criteria"], "targetMin", ["targetMin: (t: string) => `${t} 이상`"]],
  criteriaAllMet: [["print", "criteria"], "allMet", ["allMet: (n: number) => `외 ${n}개 기준 모두 달성`"]],
  criteriaRestMixed: [
    ["print", "criteria"],
    "restMixed",
    ["restMixed: (n: number, parts: string, ref: string) =>", "`외 ${n}개 기준(${parts}) — ${ref} 참조`"],
  ],
  criteriaRestPass: [["print", "criteria"], "restPass", ["restPass: (a: number) => `달성 ${a}`"]],
  criteriaRestFail: [["print", "criteria"], "restFail", ["restFail: (b: number) => `미달 ${b}`"]],
  criteriaRestFailOnly: [
    ["print", "criteria"],
    "restFailOnly",
    ["restFailOnly: (n: number) => `외 미달 ${n}개 — 표준판 참조`"],
  ],
  criteriaOneLine: [
    ["print", "criteria"],
    "oneLine",
    ["oneLine: (n: number, m: number) => `그 밖의 기준 ${n}개 중 ${m}개 미달 — 표준판 참조`"],
  ],
  percentileName: [["print", "criteria"], "percentileName", ["percentileName: (n: number) => `${n}% 응답 시간`"]],
  // 열두 줄 표: 줄마다 `열쇠: { name: "글자"`가 print.criteria 블록에 있어야 한다.
  criteriaNames: [
    ["print", "criteria"],
    "names",
    Object.entries(W.criteriaNames).map(([k, v]) => `${/^\d/.test(k) ? JSON.stringify(k) : k}: { name: ${JSON.stringify(v)}`),
  ],
  // 요약 문장: print.sentence 블록 안에 열쇠 줄과 고정 글자가 있어야 한다.
  sentAllMet: [SENT, "allMet", ["allMet: (n: number) => `기준 ${n}개를 모두 지켰습니다`"]],
  sentVerdictOver: [
    SENT,
    "verdictOver",
    ["verdictOver: (name: string, subj: string, actual: string, thr: string) =>", "`${name}${subj} 기준을 넘었습니다 (측정 ${actual}, 기준 ${thr} 이하)`"],
  ],
  sentVerdictUnder: [
    SENT,
    "verdictUnder",
    ["verdictUnder: (name: string, subj: string, actual: string, thr: string) =>", "`${name}${subj} 기준에 못 미쳤습니다 (측정 ${actual}, 기준 ${thr} 이상)`"],
  ],
  sentVerdictNoSample: [
    SENT,
    "verdictNoSample",
    ["verdictNoSample: (", "`${name}${subj} 기준을 지키지 못했습니다 (${noSample}, 기준 ${thr} ${op === \"max\" ? \"이하\" : \"이상\"})`"],
  ],
  sentMore: [SENT, "more", ["more: (n: number) => ` 외 ${n}개`"]],
  sentProblemHead: [SENT, "problemHead", "문제 단계: "],
  sentScattered: [
    SENT,
    "scattered",
    ["scattered: (step: string, pct: number) =>", "`오류가 여러 단계에 흩어져 있습니다(가장 많은 곳: '${step}' ${pct}%).`"],
  ],
  sentIdentityMain: [
    SENT,
    "identityMain",
    ["identityMain: (pct: number, step: string, what: string) =>", "`오류의 ${pct}%는 '${step}'에서 났고, ${what}`"],
  ],
  sentIdentityMostly: [SENT, "identityMostly", ["identityMostly: (code: string) => `대부분 ${code}입니다.`"]],
  sentIdentityResidual: [SENT, "identityResidual", "응답은 받았지만 값을 꺼내거나 본문을 읽지 못했습니다."],
  sentIdentityNotSent: [SENT, "identityNotSent", "앞 스텝이 값을 주지 않아 요청을 보내지 않았습니다."],
  sentNoneCodePrefix: [["print", "table"], "none", "응답 없음"],
  sentFirstSeen: [SENT, "firstSeen", ["firstSeen: (elapsed: string) => ` 시작 ${elapsed} 뒤 처음 나타났습니다.`"]],
  sentContinuing: [SENT, "continuing", ["continuing: (elapsed: string) => ` 시작 ${elapsed} 뒤부터 계속 났습니다.`"]],
  sentHiddenUncounted: [
    SENT,
    "hiddenUncounted",
    ["hiddenUncounted: (step: string, code: number, n: string) =>", "`'${step}'에서 ${code} 응답 ${n}건이 있었지만 응답 코드 검사가 없어 오류에서 제외됐습니다.`"],
  ],
  sentHiddenUncountedRule2: [
    SENT,
    "hiddenUncountedRule2",
    ["hiddenUncountedRule2: (step: string, code: number, n: string) =>", "`'${step}'에서 ${code} 응답 ${n}건이 있었지만 상태 코드를 보지 않도록 정한 단계라 오류에서 제외됐습니다.`"],
  ],
  sentHiddenUnknown: [
    SENT,
    "hiddenUnknown",
    ["hiddenUnknown: (step: string, code: number, n: string) =>", "`'${step}'에서 ${code} 응답 ${n}건이 있었지만 오류에 포함됐는지 확정할 수 없습니다.`"],
  ],
  sentSlow: [
    SENT,
    "slow",
    ["slow: (step: string, p95: string, thr: string) =>", "`'${step}'(은)는 느립니다 (95% 응답 ${p95}, 기준 ${thr})`"],
  ],
  sentFallback: [SENT, "fallback", ["fallback: (p95: string) => `오류 없이 끝났습니다. 95% 응답 시간은 ${p95}입니다.`"]],
  unknownSubj: [["print", "criteria"], "unknownSubj", "(이)가"],
  criteriaSubj: [
    ["print", "criteria"],
    "names",
    Object.entries(W.criteriaSubj).map(
      ([k, v]) => `${/^\d/.test(k) ? JSON.stringify(k) : k}: { name: ${JSON.stringify(W.criteriaNames[k])}, subj: ${JSON.stringify(v)}`,
    ),
  ],
  ...cmpMap(),
};

/** 비교 화면 낱말(print.cmp.*)의 대조 표. */
function cmpMap() {
  const cmp = (...rest) => ["print", "cmp", ...rest];
  const metric = cmp("metric");
  const change = cmp("change");
  const headline = cmp("headline");
  const lines = cmp("lines");
  const db = cmp("db");
  const err = cmp("err");
  const issues = cmp("issues");
  const view = cmp("view");
  return {
    cmpMetric: [
      metric,
      "",
      [
        'errorRate: "오류율"',
        'p99: "99% 응답 시간"',
        'p95: "95% 응답 시간"',
        'p90: "90% 응답 시간"',
        'mean: "평균 응답 시간"',
        'max: "최대 응답 시간"',
        'rps: "처리량"',
        'count: "전체 요청 수"',
      ],
    ],
    cmpNotMeasured: [metric, "notMeasured", "–"],
    cmpIsNew: [change, "isNew", "새로 생김"],
    cmpCutNoPct: [change, "cutNoPct", "변화율 계산 불가"],
    cmpWithinFive: [change, "withinFive", "±5% 이내"],
    cmpSmallDiff: [change, "smallDiff", "차이 작음"],
    cmpPct: [change, "pct", ["pct: (pct: number, word: string) => `${pct}% ${word}`"]],
    cmpUnderOne: [change, "underOne", ["underOne: (word: string) => `1% 미만 ${word}`"]],
    cmpShortened: [change, "shortened", "단축"],
    cmpDecreased: [change, "decreased", "감소"],
    cmpIncreased: [change, "increased", "증가"],
    cmpBetter: [change, "better", "좋아짐"],
    cmpWorse: [change, "worse", "나빠짐"],
    cmpSimilar: [change, "similar", "비슷"],
    cmpUp: [change, "up", "늘어남"],
    cmpDown: [change, "down", "줄어듦"],
    cmpReference: [change, "reference", "참고용"],
    cmpNone: [change, "none", "–"],
    cmpWords: [
      cmp("headline", "words"),
      "",
      ['improved: "개선"', 'worsened: "악화"', 'mixed: "엇갈림"', 'similar: "비슷"', 'reference: "참고용"'],
    ],
    cmpTotal: [headline, "total", ["total: (n: number) => `주요 지표 ${n}개 중`"]],
    cmpBetterCount: [headline, "betterCount", ["betterCount: (n: number) => `${n}개 좋아짐`"]],
    cmpSimilarCount: [headline, "similarCount", ["similarCount: (n: number) => `${n}개 비슷`"]],
    cmpWorseCount: [headline, "worseCount", ["worseCount: (n: number) => `${n}개 나빠짐`"]],
    cmpRefLine: [headline, "reference", "조건이 달라 단정하지 않음"],
    cmpVerdictSame: [
      lines,
      "verdictSame",
      ["verdictSame: (word: LinePart): LinePart[] => [", 'plain("판정은 두 측정 모두 ")', 'plain("입니다.")'],
    ],
    cmpVerdictChanged: [
      lines,
      "verdictChanged",
      [
        "verdictChanged: (before: LinePart, after: LinePart): LinePart[] => [",
        'plain("판정이 ")',
        'plain(" → ")',
        'plain(`${josa(after.text, "으로/로")} 바뀌었습니다.`)',
      ],
    ],
    cmpVerdictWords: [
      lines,
      "verdictWords",
      [
        "verdictWords: (before: LinePart, after: LinePart): LinePart[] => [",
        'plain("판정은 이전 ")',
        'plain(", 이후 ")',
        'plain("입니다.")',
      ],
    ],
    cmpAllMet: [lines, "allMet", ["allMet: (n: number) => `기준 ${n}개를 모두 지켰습니다.`"]],
    cmpVerdictLine: [headline, "verdictLine", ["verdictLine: (before: string, after: string) => `판정 ${before} → ${after}`"]],
    cmpGlyphFail: [headline, "verdictFail", "✕"],
    cmpGlyphPass: [headline, "verdictPass", "●"],
    cmpDbCrossIn: [db, "crossIn", "기준 안으로"],
    cmpDbCrossOver: [db, "crossOver", "기준 초과"],
    cmpBiggest: [
      lines,
      "biggest",
      [
        "biggest: (name: string, before: string, after: string, change: string): LinePart[] => [",
        "strong(`${name} ${before} → ${after}`)",
        "plain(` (${change}).`)",
      ],
    ],
    cmpOpposite: [
      lines,
      "opposite",
      [
        "opposite: (name: string, before: string, after: string, rose: boolean): LinePart[] => [",
        'plain(`반면 ${name}${josa(name, "은/는")} `)',
        "strong(`${before} → ${after}`)",
        'plain(`${josa(after, "으로/로")} ${rose ? "늘었습니다" : "줄었습니다"}.`)',
      ],
    ],
    cmpCodeZeroed: [
      lines,
      "codeZeroed",
      [
        "codeZeroed: (label: string, code: string, n: string): LinePart[] => [",
        "plain(`'${label}'의 `)",
        "strong(`${code} ${n}건이 0건`)",
        'plain("이 되었습니다.")',
      ],
    ],
    cmpCodeReduced: [
      lines,
      "codeReduced",
      ["codeReduced: (label: string, code: string, n: string, m: string)", "strong(`${code} ${n}건이 ${m}건`)", 'plain("으로 줄었습니다.")'],
    ],
    cmpCodeIncreased: [
      lines,
      "codeIncreased",
      ["codeIncreased: (label: string, code: string, n: string, m: string)", "strong(`${code} ${n}건이 ${m}건`)", 'plain("으로 늘었습니다.")'],
    ],
    cmpCodeAppeared: [
      lines,
      "codeAppeared",
      ["codeAppeared: (label: string, code: string, m: string)", "strong(`${code} ${m}건`)", 'plain("이 새로 생겼습니다.")'],
    ],
    cmpSetupFailed: [
      lines,
      "setupFailed",
      [
        "setupFailed: (",
        'const verb = rose ? "늘었습니다" : "줄었습니다";',
        "`준비 실패가 ${before}에서 ${after}${josa(after, \"으로/로\")} ${verb}.`",
        'unit === "user" ? ["사용자", "명"] : ["슬롯", "개"]',
        "`준비에 실패한 ${noun}${josa(noun, \"이/가\")} ${before}${counter}에서 ${after}${counter}${josa(counter, \"으로/로\")} ${verb}.`",
      ],
    ],
    cmpRefLineHead: [lines, "reference", ['plain("두 측정의 ")']],
    cmpRefLineTail: [lines, "reference", ["${josa(names + tail, \"이/가\")} 달라 이 비교는 참고용입니다."]],
    cmpDbFaster: [db, "faster", "빨라짐"],
    cmpDbSlower: [db, "slower", "느려짐"],
    cmpDbSimilar: [db, "similar", "= 비슷"],
    cmpDbOnlyBefore: [db, "onlyBefore", "(이후 측정에 없음)"],
    cmpDbOnlyAfter: [db, "onlyAfter", "(이전 측정에 없음)"],
    cmpDbValue: [db, "value", ["value: (before: string, after: string) => `${before} → ${after}`"]],
    cmpDbPct: [db, "pct", ["pct: (sign: string, n: number) => `(${sign}${n}%)`"]],
    cmpErrOther: [err, "other", "그 밖의 코드"],
    cmpErrOtherNote: [err, "otherNote", ["otherNote: (parts: string[]) => `그 밖의 코드: ${parts.join(\", \")}`"]],
    cmpErrOtherPart: [
      err,
      "otherPart",
      ["otherPart: (code: number, before: string, after: string) =>", "`${code} ${before}건 → ${after}건`"],
    ],
    cmpErrResidual: [err, "residual", "응답 받은 뒤 실패"],
    cmpNoResponse: [issues, "noResponse", "응답 없음"],
    cmpNotSent: [issues, "notSent", "보내지 않음"],
    cmpCodeLine: [issues, "codeLine", ["codeLine: (code: string, name: string) => `${code} ${name}`"]],
    cmpKpiCols: [view, "", ['kpiColBefore: "이전"', 'kpiColAfter: "이후"', 'kpiColChange: "변화"']],
    cmpKpiBars: [view, "kpiColBars", "한눈에 보기"],
    cmpDbColValue: [view, "dbColValue", "이전 → 이후"],
    cmpErrColRate: [view, "errColRate", "오류율"],
    cmpErrColChange: [view, "errColChange", "변화"],
    cmpSpeedColRun: [cmp("speed"), "colRun", "측정"],
    cmpSecKpi: [cmp("view", "titles"), "kpi", "핵심 지표 비교"],
    cmpSecDb: [cmp("view", "titles"), "dumbbell", "단계별 95% 응답 시간 변화"],
    cmpSecDbm: [cmp("view", "titles"), "meanDumbbell", "단계별 평균 응답 시간 변화"],
    cmpSecErr: [cmp("view", "titles"), "errors", "단계별 오류 변화"],
    cmpSecSpeed: [cmp("view", "titles"), "speed", "응답 속도 구간 비교 (모든 단계)"],
    cmpRoleBefore: [cmp("doc"), "roleBefore", "이전"],
    cmpRoleAfter: [cmp("doc"), "roleAfter", "이후"],
    cmpSpeedBoundary: [cmp("speed"), "boundary", ["boundary: (b: string) => `${b} 기준`"]],
  };
}

test("every W entry is tied to a ko.ts key in the map", () => {
  assert.deepEqual(Object.keys(W).sort(), Object.keys(MAP).sort());
});

test("plain words: key and value match together inside the named block", () => {
  for (const [name, [path, key, want]] of Object.entries(MAP)) {
    if (typeof want !== "string") continue;
    assert.equal(W[name], want, `W.${name} differs from the map`);
    const block = section(path);
    const re = new RegExp(`^ *${escRe(key)}:\\s*"${escRe(encode(want))}",?$`, "m");
    assert.ok(re.test(block), `W.${name} = ${JSON.stringify(want)} not at ${path.join(".")}.${key}`);
  }
});

test("function words: key line and fixed template text match inside the named block", () => {
  for (const [name, [path, , parts]] of Object.entries(MAP)) {
    if (typeof parts === "string") continue;
    const block = section(path);
    for (const part of parts) {
      assert.ok(block.includes(encode(part)), `W.${name}: ${part} not in ${path.join(".")}`);
    }
  }
});

test("function words produce the template's output", () => {
  assert.equal(W.orMore("X"), "X 이상");
  assert.equal(W.msUnit(9), "9ms");
  assert.equal(W.secUnit("0.01"), "0.01초");
  assert.equal(W.statUs(999), "999µs");
  assert.equal(W.kpiErrExplain("21", "630"), "전체 요청 중 실패한 비율. 실패 21건 / 전체 630건");
  assert.equal(W.otherLine("유지 구간", "1.0", "5 ms", "0.0%"), "유지 구간: 초당 요청 1.0 · p95 5 ms · 오류 0.0%");
  assert.equal(W.otherLine("전체 구간", "1.0", null, "0.0%"), "전체 구간: 초당 요청 1.0 · p95 — · 오류 0.0%");
  assert.equal(W.errorSmall("10.0%"), "오류 10.0%");
  assert.equal(W.pctUnder("0.01"), "0.01% 미만");
  assert.equal(W.countUnit("1,234"), "1,234건");
  assert.equal(W.appendixOther(null), "부록. 그 밖의 기준 전체");
  assert.equal(W.appendixOther("2"), "부록 2. 그 밖의 기준 전체");
});

test("section title words are the number-less tail of the ko.ts titles", () => {
  const block = section(["print", "section"]);
  assert.ok(block.includes(`steps: "2. ${W.secSteps}"`));
  assert.ok(block.includes(`overview: "1. ${W.secOverview}"`));
  assert.ok(block.includes("stats: (n: number) => `${n}. " + W.secStats + "`"));
  assert.ok(block.includes("setup: (n: number) => `${n}. " + W.secSetup + "`"));
  assert.ok(block.includes("speed: (n: number) => `${n}. " + W.secSpeed + "`"));
});

test("error kind labels: every key and word sits in report.errorKinds.labels", () => {
  // labels 블록은 `} as Record<string, string>,`로 닫혀 section()이 못 읽는다.
  const kinds = section(["report", "errorKinds"]);
  const from = kinds.indexOf("labels: {\n") + "labels: {\n".length;
  const block = kinds.slice(from, kinds.indexOf("} as Record<string, string>", from));
  for (const [kind, word] of Object.entries(ERROR_KIND_LABELS)) {
    const re = new RegExp(`^ *${escRe(kind)}: "${escRe(encode(word))}",?$`, "m");
    assert.ok(re.test(block), `${kind}: ${word} not in report.errorKinds.labels`);
  }
  const keys = [...block.matchAll(/^ {8}(\w+):/gm)].map((m) => m[1]);
  assert.deepEqual(Object.keys(ERROR_KIND_LABELS).sort(), keys.sort());
});

test("table-check function words produce the template's output", () => {
  assert.equal(W.foldNote("기타 4xx", "401 3건 · 403 2건"), "※ 기타 4xx: 401 3건 · 403 2건");
  assert.equal(W.foldPart(401, "3"), "401 3건");
  assert.equal(W.remainderAllOk(1), "나머지 1개 단계: 모두 정상");
  assert.equal(W.remainderLine(2, "오류 1 · 주의 1"), "나머지 2개 단계: 오류 1 · 주의 1 (전체 목록은 표준판)");
  assert.equal(W.speedHeadWithin("3초"), "1초–3초");
  assert.equal(W.speedHeadOver("3초"), "3초 초과");
  assert.equal(W.speedHeadIn("3초"), "3초 이내");
  assert.equal(W.speedWithinMerged("500ms", "90.0%"), "500ms 이내 90.0%");
  assert.equal(W.msExact("1,500"), "1,500ms");
  assert.equal(W.setupKindCount("연결 거부", "2"), "연결 거부 2");
  assert.equal(W.setupCodeCount("200", "5"), "200: 5");
  assert.equal(W.otherOs("5"), "기타 (운영체제 오류 5)");
});

test("criteria function words produce the template's output", () => {
  assert.equal(W.verdictSubFail(12, 8), "평가한 기준 12개 중 8개 미달");
  assert.equal(W.verdictSubPass(3), "평가한 기준 3개 모두 달성");
  assert.equal(W.kpiTargetMax("1ms"), "목표 1ms 이하");
  assert.equal(W.kpiTargetMin("1.0건/초"), "목표 1.0건/초 이상");
  assert.equal(W.kpiMeasured("42ms"), "(측정 42ms)");
  assert.equal(W.kpiMeasuredTiny("42ms"), "(측정 42ms, 기준과 차이가 아주 작음)");
  assert.equal(W.kpiMeasuredNone("통과한 요청 없음"), "(통과한 요청 없음)");
  assert.equal(W.criteriaStepName("c", "95% 응답 시간"), "c · 95% 응답 시간");
  assert.equal(W.criteriaTargetMax("1ms"), "1ms 이하");
  assert.equal(W.criteriaTargetMin("100건"), "100건 이상");
  assert.equal(W.criteriaAllMet(2), "외 2개 기준 모두 달성");
  assert.equal(W.criteriaRestMixed(2, "달성 1 · 미달 1", "부록"), "외 2개 기준(달성 1 · 미달 1) — 부록 참조");
  assert.equal(W.criteriaRestPass(1), "달성 1");
  assert.equal(W.criteriaRestFail(1), "미달 1");
  assert.equal(W.criteriaRestFailOnly(2), "외 미달 2개 — 표준판 참조");
  assert.equal(W.criteriaOneLine(8, 5), "그 밖의 기준 8개 중 5개 미달 — 표준판 참조");
  assert.equal(W.percentileName(99.9), "99.9% 응답 시간");
  assert.equal(Object.keys(W.criteriaNames).length, 12);
});

test("criteriaSubj has the same keys as criteriaNames", () => {
  assert.deepEqual(Object.keys(W.criteriaSubj), Object.keys(W.criteriaNames));
});

test("compare words produce the template's output", () => {
  assert.equal(W.cmpPct(50, "감소"), "50% 감소");
  assert.equal(W.cmpUnderOne("증가"), "1% 미만 증가");
  assert.equal(W.cmpTotal(5), "주요 지표 5개 중");
  assert.equal(W.cmpBetterCount(1), "1개 좋아짐");
  assert.equal(W.cmpVerdictSame("● 적합"), "판정은 두 측정 모두 ● 적합입니다.");
  assert.equal(W.cmpVerdictChanged("✕ 부적합", "● 적합"), "판정이 ✕ 부적합 → ● 적합으로 바뀌었습니다.");
  assert.equal(W.cmpVerdictChanged("● 적합", "✕ 부적합"), "판정이 ● 적합 → ✕ 부적합으로 바뀌었습니다.");
  assert.equal(W.cmpVerdictWords("기준 미설정", "● 적합"), "판정은 이전 기준 미설정, 이후 ● 적합입니다.");
  assert.equal(W.cmpAllMet(3), "기준 3개를 모두 지켰습니다.");
  assert.equal(W.cmpVerdictLine(W.cmpGlyphFail, W.cmpGlyphPass), "판정 ✕ → ●");
  assert.equal(W.cmpDbCrossIn, "기준 안으로");
  assert.equal(W.cmpDbCrossOver, "기준 초과");
  assert.equal(W.cmpBiggest("오류율", "0.0%", "10.0%", "▲ 새로 생김"), "오류율 0.0% → 10.0% (▲ 새로 생김).");
  assert.equal(W.cmpOpposite("처리량", "100건/초", "50건/초", false), "반면 처리량은 100건/초 → 50건/초로 줄었습니다.");
  assert.equal(W.cmpOpposite("오류율", "0.0%", "10.0%", true), "반면 오류율은 0.0% → 10.0%로 늘었습니다.");
  assert.equal(W.cmpCodeZeroed("로그인", "401", "5"), "'로그인'의 401 5건이 0건이 되었습니다.");
  assert.equal(W.cmpCodeReduced("로그인", "401", "5", "2"), "'로그인'의 401 5건이 2건으로 줄었습니다.");
  assert.equal(W.cmpCodeAppeared("로그인", "500", "3"), "'로그인'의 500 3건이 새로 생겼습니다.");
  assert.equal(W.cmpSetupFailed("user", "2", "3", true), "준비에 실패한 사용자가 2명에서 3명으로 늘었습니다.");
  assert.equal(W.cmpSetupFailed("slot", "3", "2", false), "준비에 실패한 슬롯이 3개에서 2개로 줄었습니다.");
  assert.equal(W.cmpSetupFailed(null, "2", "3", true), "준비 실패가 2에서 3으로 늘었습니다.");
  assert.equal(W.cmpDbValue("0.02초", "0.04초"), "0.02초 → 0.04초");
  assert.equal(W.cmpDbPct("+", 100), "(+100%)");
  assert.equal(W.cmpErrOtherNote(["418 1건 → 2건", "451 0건 → 3건"]), "그 밖의 코드: 418 1건 → 2건, 451 0건 → 3건");
  assert.equal(W.cmpErrOtherPart(418, "1", "2"), "418 1건 → 2건");
  assert.equal(W.cmpCodeLine("404", "없는 주소"), "404 없는 주소");
  assert.equal(W.cmpSpeedBoundary("1초"), "1초 기준");
  assert.equal(W.cmpRefLineHead + "응답 시간 판정 규칙" + "이" + W.cmpRefLineTail, "두 측정의 응답 시간 판정 규칙이 달라 이 비교는 참고용입니다.");
});

test("error code names: every code and word sits in print.table.codeNames", () => {
  // codeNames 블록은 `} as Record<number, string>,`로 닫혀 section()이 못 읽는다.
  const table = section(["print", "table"]);
  const from = table.indexOf("codeNames: {\n") + "codeNames: {\n".length;
  const block = table.slice(from, table.indexOf("} as Record<number, string>", from));
  for (const [code, word] of Object.entries(CODE_NAMES)) {
    const re = new RegExp(`^ *${code}: "${escRe(encode(word))}",?$`, "m");
    assert.ok(re.test(block), `${code}: ${word} not in print.table.codeNames`);
  }
  assert.equal(Object.keys(CODE_NAMES).length, block.split("\n").filter((l) => /^ *\d+: "/.test(l)).length);
});
