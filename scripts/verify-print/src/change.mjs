// 비교 화면의 변화 분류와 핵심 지표 줄 모델(spec F6–F9). 화면 코드를 불러 쓰지 않고 식을 따로 쓴다.
import { W } from "./words.mjs";
import {
  fmtCount,
  fmtPct,
  fmtRpsNumber,
  fmtMs,
  fmtMeanMs,
  pctText,
  rpsText,
  msExactText,
  hasSample,
  CAP_MS,
  CAP_US,
} from "./format.mjs";

export const FLOOR = { error_rate: 0.0005, ms: 5, rps: 0, count: 0 };

const SIMILAR_RATIO = 0.05;
const TOLERANCE = 1e-9; // 십진수로 딱 맞는 경계가 부동소수 오차로 뒤집히지 않게 두는 여유
const MAX_DIGITS = 6;

const belowFloor = (diff, floor) => diff < floor - TOLERANCE;
const withinRatio = (before, diff) => before > 0 && diff / before <= SIMILAR_RATIO + TOLERANCE;

/** F7: dir ∈ "lower"|"higher"|"neutral". */
export function classify(dir, before, after, floor) {
  if (before === after) return "similar";
  const diff = Math.abs(after - before);
  if (belowFloor(diff, floor)) return "similar";
  if (withinRatio(before, diff)) return "similar";
  const rose = after > before;
  if (dir === "neutral") return rose ? "up" : "down";
  const good = dir === "higher" ? rose : !rose;
  return good ? "better" : "worse";
}

/** 한쪽만 잘린(60초 칸) 응답 시간의 방향. 방향이 확정일 때만 말하고 아니면 null. 적어도 한쪽이 잘렸을 때 부른다. */
export function cutDirection(before, after, beforeCut, afterCut) {
  if (beforeCut && afterCut) return null;
  if (afterCut && after >= before) return "worse";
  if (beforeCut && before >= after) return "better";
  return null;
}

/** F8: 값 글자 둘. distinct이고 기본 글자가 같으면 자릿수를 늘린다(ms는 정확한 ms 글자, 백분율·처리량은 2–6자리). */
export function pairTexts(kind, before, after, distinct) {
  const base = (v) => {
    if (kind === "pct") return fmtPct(v);
    if (kind === "ms") return fmtMs(v);
    if (kind === "rps") return `${fmtRpsNumber(v)}${W.rpsUnit}`;
    return fmtCount(v);
  };
  const b = base(before);
  const a = base(after);
  if (!distinct || b !== a) return { b, a };
  if (kind === "ms") return { b: msExactText(before), a: msExactText(after) };
  if (kind === "pct" || kind === "rps") {
    const text = kind === "pct" ? pctText : rpsText;
    for (let d = 2; d <= MAX_DIGITS; d++) {
      const tb = text(before, d);
      const ta = text(after, d);
      if (tb !== ta) return { b: tb, a: ta };
    }
    return { b: text(before, MAX_DIGITS), a: text(after, MAX_DIGITS) };
  }
  return { b, a };
}

const wordOf = (cls) =>
  ({
    better: W.cmpBetter,
    worse: W.cmpWorse,
    similar: W.cmpSimilar,
    up: W.cmpUp,
    down: W.cmpDown,
    none: W.cmpNone,
  })[cls];

/** F8: 변화 칸의 앞 글자. info = { pct, isNew, before, after, cut? } (cut = 한쪽이 60초 칸). */
export function changeLead(kind, cls, info) {
  if (cls === "none") return W.dash;
  const { pct, isNew, before, after, cut = false } = info;
  if (cls === "similar") {
    const near = before === after || withinRatio(before, Math.abs(after - before));
    return `= ${near ? W.cmpWithinFive : W.cmpSmallDiff}`;
  }
  const fell = cut ? cls === "better" : after < before;
  const arrow = fell ? "▼" : "▲";
  if (cut) return `${arrow} ${W.cmpCutNoPct}`;
  const word = fell ? (kind === "ms" ? W.cmpShortened : W.cmpDecreased) : W.cmpIncreased;
  if (isNew) return `${arrow} ${W.cmpIsNew}`;
  const n = Math.round(pct * 100);
  return `${arrow} ${n === 0 ? W.cmpUnderOne(word) : W.cmpPct(n, word)}`;
}

const summaryOf = (report) => report.summary;
const notSentOf = (report) => report.steps.reduce((a, s) => a + (s.not_sent ?? 0), 0);

/** 기본 표본이 통과한 요청인데 통과한 요청이 하나도 없는가. */
function latencyMissing(report) {
  const s = summaryOf(report);
  const sample = report.sample?.default ?? "all";
  return sample === "passed" && !hasSample("passed", { count: s.count, errors: s.errors, notSent: notSentOf(report) });
}

// F6: 여덟 줄의 순서·이름·규칙. value는 값(없으면 null), cut은 60초 칸인가.
const SPECS = [
  { key: "error_rate", dir: "lower", floor: FLOOR.error_rate, major: true, kind: "pct", value: (s) => (s.count === 0 ? 0 : s.errors / s.count) },
  {
    key: "p99_ms",
    dir: "lower",
    floor: FLOOR.ms,
    major: true,
    kind: "ms",
    value: (s) => (s.stats ? s.stats.p99_us / 1000 : s.p99_ms),
    cut: (s) => (s.stats ? s.stats.p99_us >= CAP_US : s.p99_ms >= CAP_MS),
  },
  {
    key: "p95_ms",
    dir: "lower",
    floor: FLOOR.ms,
    major: true,
    kind: "ms",
    value: (s) => (s.stats ? s.stats.p95_us / 1000 : s.p95_ms),
    cut: (s) => (s.stats ? s.stats.p95_us >= CAP_US : s.p95_ms >= CAP_MS),
  },
  {
    key: "p90_ms",
    dir: "lower",
    floor: FLOOR.ms,
    major: false,
    standardOnly: true,
    kind: "ms",
    value: (s) => (s.stats ? s.stats.p90_us / 1000 : null),
    cut: (s) => (s.stats ? s.stats.p90_us >= CAP_US : false),
  },
  {
    key: "mean_ms",
    dir: "lower",
    floor: FLOOR.ms,
    major: true,
    kind: "ms",
    value: (s) => (s.stats ? s.stats.mean_us / 1000 : s.mean_ms),
    cut: (s) => (s.stats ? s.stats.capped : s.mean_ms >= CAP_MS),
  },
  {
    key: "max_ms",
    dir: "lower",
    floor: FLOOR.ms,
    major: false,
    standardOnly: true,
    kind: "ms",
    value: (s) => (s.stats ? s.stats.max_us / 1000 : null),
    cut: (s) => (s.stats ? s.stats.max_us >= CAP_US : false),
  },
  { key: "rps", dir: "higher", floor: FLOOR.rps, major: true, kind: "rps", value: (s) => s.rps },
  { key: "count", dir: "neutral", floor: FLOOR.count, major: false, kind: "count", value: (s) => s.count },
];

/** F6·F8: 두 리포트에서 핵심 지표 여덟 줄을 만든다. */
export function metricRows(beforeReport, afterReport) {
  const before = summaryOf(beforeReport);
  const after = summaryOf(afterReport);
  const noLatBefore = latencyMissing(beforeReport);
  const noLatAfter = latencyMissing(afterReport);
  return SPECS.map((spec) => {
    const rawB = spec.value(before);
    const rawA = spec.value(after);
    const bv = rawB ?? 0;
    const av = rawA ?? 0;
    const measured = spec.kind === "pct" || spec.kind === "ms"; // 요청 0건인 쪽은 잰 적이 없다
    const timed = spec.kind === "ms";
    const missB = (measured && before.count === 0) || (timed && noLatBefore) || rawB === null;
    const missA = (measured && after.count === 0) || (timed && noLatAfter) || rawA === null;
    const cutB = !missB && (spec.cut?.(before) ?? false);
    const cutA = !missA && (spec.cut?.(after) ?? false);
    const cut = cutB || cutA;
    const base = classify(spec.dir, bv, av, spec.floor);
    let cls = base;
    if (missB || missA) cls = "none";
    else if (cut) cls = cutDirection(bv, av, cutB, cutA) ?? "none";

    const texts = pairTexts(spec.kind, bv, av, !cut && (cls === "better" || cls === "worse") && bv !== av);
    const baseTexts = pairTexts(spec.kind, bv, av, false);
    const extended = !missB && !missA && (texts.b !== baseTexts.b || texts.a !== baseTexts.a);
    let beforeText = missB ? W.cmpNotMeasured : texts.b;
    let afterText = missA ? W.cmpNotMeasured : texts.a;
    // 평균은 분포가 잘렸으면 하한이라 「이상」(통계 칸이 있는 쪽만)
    if (spec.key === "mean_ms") {
      if (!missB && before.stats?.capped) beforeText = fmtMeanMs(bv, true);
      if (!missA && after.stats?.capped) afterText = fmtMeanMs(av, true);
    }
    const cutShown = cut && (cls === "better" || cls === "worse");
    const isNew = !cut && bv === 0 && av > 0 && base !== "similar";
    const pct = !cut && bv > 0 ? Math.abs(av - bv) / bv : null;
    return {
      key: spec.key,
      name: W.cmpMetric[spec.key],
      beforeText,
      afterText,
      cls,
      lead: changeLead(spec.kind, cls, { pct, isNew, before: bv, after: av, cut: cutShown }),
      word: wordOf(cls),
      major: spec.major,
      standardOnly: spec.standardOnly === true,
      isNew,
      pct,
      extended,
    };
  });
}

/** F9: 주요 지표 줄의 좋아짐·비슷·나빠짐 개수와 결론. */
export function headline(rows, signal = null) {
  let better = 0;
  let similar = 0;
  let worse = 0;
  for (const r of rows) {
    if (!r.major) continue;
    if (r.cls === "better") better += 1;
    else if (r.cls === "worse") worse += 1;
    else if (r.cls === "similar") similar += 1;
  }
  // 판정이 바뀐 쌍은 결론에만 한 표를 더한다. 개수 네 글자에는 들어가지 않는다.
  const voteBetter = better + (signal === "good" ? 1 : 0);
  const voteWorse = worse + (signal === "bad" ? 1 : 0);
  let answer = "similar";
  if (voteBetter >= 1 && voteWorse >= 1) answer = "mixed";
  else if (voteBetter >= 1) answer = "improved";
  else if (voteWorse >= 1) answer = "worsened";
  return { answer, total: better + similar + worse, better, similar, worse };
}

/** 「새로 생김」이 먼저, 다음은 변화율 큰 순(없으면 0), 같으면 표 순서. */
export function topRow(rows, cls) {
  const cands = rows.map((r, i) => ({ r, i })).filter(({ r }) => r.major && r.cls === cls);
  cands.sort((x, y) => Number(y.r.isNew) - Number(x.r.isNew) || (y.r.pct ?? 0) - (x.r.pct ?? 0) || x.i - y.i);
  return cands[0]?.r ?? null;
}
