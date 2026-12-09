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
};
