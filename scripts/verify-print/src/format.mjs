// 인쇄 화면의 글자 규칙(spec F11–F13·F15, R27–R30). 화면 코드를 불러 쓰지 않고 식을 따로 쓴다.
import { W } from "./words.mjs";

export const CAP_MS = 60_000;
export const CAP_US = 60_000_000;

/** R30: 공백 묶음(`\s`는 U+00A0도 포함)을 한 칸으로, 앞뒤 공백 제거. */
export function norm(text) {
  return text.replace(/\s+/g, " ").trim();
}

/** R27: 천 단위 쉼표 정수. */
export function fmtCount(n) {
  return n.toLocaleString("en-US", { maximumFractionDigits: 0 });
}

/** R28: 0 → 「0.0%」, 0.1% 미만 → 정해진 글자, 그 밖은 소수 첫째 자리 고정. */
export function fmtPct(fraction) {
  if (fraction === 0) return "0.0%";
  if (fraction < 0.001) return W.pctUnderTenth;
  return `${(fraction * 100).toFixed(1)}%`;
}

/** R28: 소수 첫째 자리까지(뒤 0 없음), 천 단위 쉼표, 단위 없음. */
export function fmtRpsNumber(n) {
  return n.toLocaleString("en-US", { maximumFractionDigits: 1 });
}

/** F11: 응답 시간 글자. */
export function fmtMs(ms) {
  if (ms >= CAP_MS) return W.capSec;
  if (ms < 1) return W.msUnderOne;
  const whole = Math.round(ms);
  if (whole < 10) return W.msUnit(whole);
  if (ms < 1000) {
    const hundredths = Math.round(ms / 10);
    if (hundredths >= 100) return W.secUnit("1.0");
    return W.secUnit(`0.${String(hundredths).padStart(2, "0")}`);
  }
  const tenths = Math.min(Math.round(ms / 100), 599);
  return W.secUnit((tenths / 10).toFixed(1));
}

/** R29: 평균 칸 — capped이고 60초 아래면 뒤에 「이상」. */
export function fmtMeanMs(ms, capped) {
  const text = fmtMs(ms);
  return capped && ms < CAP_MS ? W.orMore(text) : text;
}

/** F12: 통계 표 칸(µs 입력). round는 평균·표준편차만 "round", 나머지는 "floor". */
export function statCell(us, round) {
  if (us >= CAP_US) return W.statCapped;
  if (us < 1000) return W.statUs(us);
  const ms = round === "round" ? Math.round(us / 1000) : Math.floor(us / 1000);
  return fmtCount(ms);
}

/** F13: 준비 스텝 표의 p50·p95·최대(ms 정수, null = 요청 0건). */
export function setupMs(v) {
  if (v === null) return W.dash;
  if (v >= CAP_MS) return W.statCapped;
  return fmtCount(v);
}

/** F15: 다른 기준 줄의 처리량(소수 첫째 자리 고정, 쉼표 없음). */
export function otherBasisRps(n) {
  return n.toFixed(1);
}

/** F15: 다른 기준 줄의 95% 응답 시간. */
export function otherBasisP95(ms) {
  return `${ms} ms`;
}

/** F15: 다른 기준 줄의 오류율. */
export function otherBasisPct(fraction) {
  if (fraction > 0 && fraction < 0.0005) return "<0.1%";
  return `${(fraction * 100).toFixed(1)}%`;
}

/** F10·F14: 응답 시간 표본이 있나. sample = 표본 이름(passed·failed·그 밖은 모든 요청). */
export function hasSample(sample, c) {
  if (sample === "passed") return c.count - c.errors > 0;
  if (sample === "failed") return c.errors - c.notSent > 0;
  return c.count - c.notSent > 0;
}

/** F14: 속도 구간 머리글의 경계 글자(ms 입력). 0이 아닌 1000의 배수는 「N초」, 그 밖은 소수 셋째 자리까지(뒤 0 없음)의 「Nms」. */
export function fmtBoundary(ms) {
  if (ms !== 0 && ms % 1000 === 0) return W.secUnit(String(ms / 1000));
  const text = (Math.round(ms * 1000) / 1000).toLocaleString("en-US", {
    minimumFractionDigits: 0,
    maximumFractionDigits: 3,
  });
  return W.msExact(text);
}

const MAX_DIGITS = 6;

function roundTo(v, d) {
  return Math.round(v * 10 ** d) / 10 ** d;
}

/** R31: 백분율 글자 — d자리 반올림이 0이 되는 양수는 「…% 미만」. */
export function pctText(fraction, d) {
  const p = roundTo(fraction * 100, d);
  if (fraction > 0 && p === 0) return W.pctUnder((10 ** -d).toFixed(d));
  return `${p.toFixed(d)}%`;
}

/** R31: 처리량 글자 — 소수 자릿수 d 고정, 천 단위 쉼표, 단위. */
export function rpsText(v, d) {
  const s = roundTo(v, d).toLocaleString("en-US", { minimumFractionDigits: d, maximumFractionDigits: d });
  return `${s}${W.rpsUnit}`;
}

/** R31: 시간(ms) 글자 — 소수 셋째 자리 반올림, 뒤 0 없음, 천 단위 쉼표. */
export function msExactText(ms) {
  const s = (Math.round(ms * 1000) / 1000).toLocaleString("en-US", {
    minimumFractionDigits: 0,
    maximumFractionDigits: 3,
  });
  return W.msExact(s);
}

/** 값이 다르면 base…6자리에서 글자가 처음 달라지는 자리로, 끝내 같으면 base 자리·tiny. */
function digitPair(actual, threshold, base, text) {
  if (actual !== threshold) {
    for (let d = base; d <= MAX_DIGITS; d++) {
      const a = text(actual, d);
      const t = text(threshold, d);
      if (a !== t) return { actual: a, threshold: t, tiny: false, digits: d };
    }
    return { actual: text(actual, base), threshold: text(threshold, base), tiny: true, digits: base };
  }
  return { actual: text(actual, base), threshold: text(threshold, base), tiny: false, digits: base };
}

export function pctPair(actual, threshold, base) {
  return digitPair(actual, threshold, base, pctText);
}

export function rpsPair(actual, threshold) {
  return digitPair(actual, threshold, 1, rpsText);
}

/** R31: 판정 쌍(실측·기준)의 기대 글자. 지표 이름 끝으로 갈래를 고른다. */
export function criterionPair(metric, actual, threshold, capped = false) {
  if (metric.endsWith("_ms")) {
    const a = msExactText(actual);
    const t = msExactText(threshold);
    if (capped) return { actual: `≥ ${a}`, threshold: t, tiny: false, digits: null };
    return { actual: a, threshold: t, tiny: actual !== threshold && a === t, digits: null };
  }
  if (metric.endsWith("_rate")) return pctPair(actual, threshold, 2);
  if (metric === "rps" || metric === "min_window_rps") return rpsPair(actual, threshold);
  if (metric.endsWith("_count")) {
    return { actual: W.countUnit(fmtCount(actual)), threshold: W.countUnit(fmtCount(threshold)), tiny: false, digits: null };
  }
  return { actual: String(actual), threshold: String(threshold), tiny: false, digits: null };
}
