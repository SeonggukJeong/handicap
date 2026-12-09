// 인쇄 화면의 낱말. ui/src/i18n/ko.ts에서 옮겨 적은 것이며 test/words.test.mjs가 글자를 대조한다.
export const W = {
  dash: "–", // ko.ts: print.fmt.noTarget (U+2013)
  speedDash: "—", // ko.ts: print.speed.dash (U+2014)
  msUnderOne: "1ms 미만", // ko.ts: print.fmt.msUnderOne
  capSec: "60초 이상", // ko.ts: print.fmt.capSec
  pctUnderTenth: "0.1% 미만", // ko.ts: print.fmt.pctUnderTenth
  rpsUnit: "건/초", // ko.ts: print.fmt.rpsUnit
  statCapped: "≥ 60,000", // ko.ts: report.stats.capped
  orMore: (s) => `${s} 이상`, // ko.ts: print.fmt.orMore
  msUnit: (n) => `${n}ms`, // ko.ts: print.fmt.ms
  secUnit: (v) => `${v}초`, // ko.ts: print.fmt.sec
  statUs: (n) => `${n}µs`, // ko.ts: print.stats.us
};
