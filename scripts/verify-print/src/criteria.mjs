// 판정 줄(report.verdict.criteria)을 지표 칸과 그 밖의 표로 나누고, 기준 이름·글자를 만든다.
// 판정 묶음·속도 구간 묶음·문장 묶음이 함께 쓴다. 화면 코드(ui/src/print/verdict.ts)를 불러 쓰지 않고 같은 약속을 따로 쓴다.
import { W } from "./words.mjs";
import { criterionPair } from "./format.mjs";

/** 지표 칸 이름 → 그 칸이 보여 주는 판정 지표. */
export const CARD_METRICS = {
  [W.kpiRps]: "rps",
  [W.kpiMean]: "mean_ms",
  [W.kpiP95]: "p95_ms",
  [W.kpiErr]: "error_rate",
};

/** 기준 칸 가운데 값이 있으면 기준이 걸린 것이다(`rps_warmup_seconds`는 기준이 아니다). */
export const CRITERIA_FIELDS = [
  "max_mean_ms",
  "max_max_ms",
  "max_p50_ms",
  "max_p95_ms",
  "max_p99_ms",
  "max_error_rate",
  "min_rps",
  "max_4xx_rate",
  "max_5xx_rate",
  "max_4xx_count",
  "max_5xx_count",
  "min_window_rps",
];

const has = (v) => v !== undefined && v !== null;
const CARD_LABEL = new Map(Object.entries(CARD_METRICS).map(([label, metric]) => [metric, label]));

/** 지표마다 `target`이 없는 첫 줄이 그 지표 칸의 줄이고, 나머지는 순서 그대로 others. */
export function splitVerdict(rows) {
  const cards = new Map();
  const others = [];
  for (const row of rows) {
    const label = has(row.target) ? undefined : CARD_LABEL.get(row.metric);
    if (label !== undefined && !cards.has(label)) cards.set(label, row);
    else others.push(row);
  }
  return { cards, others };
}

const PERCENTILE = /^p(\d+(?:\.\d+)?)_ms$/;

/** 이름 표에 없는 `p…_ms`(임의 백분위) 지표인가. */
export function isArbitraryPercentile(metric) {
  return !Object.hasOwn(W.criteriaNames, metric) && PERCENTILE.test(metric);
}

export function criterionName(metric) {
  if (Object.hasOwn(W.criteriaNames, metric)) return W.criteriaNames[metric];
  const m = PERCENTILE.exec(metric);
  if (m !== null) return W.percentileName(Number(m[1]));
  return metric;
}

/** stepName(id) = 시나리오의 단계 이름(없으면 id). */
export function rowName(row, stepName) {
  const base = criterionName(row.metric);
  return has(row.target) ? W.criteriaStepName(stepName(row.target), base) : base;
}

/** 한 줄의 판정 쌍(실측·기준 글자). */
export function rowPair(row) {
  return criterionPair(row.metric, row.actual, row.threshold, row.capped ?? false);
}

/** 표 한 줄의 기대 글자 네 칸. */
export function rowTexts(row, stepName) {
  const pair = rowPair(row);
  const target = row.direction === "max" ? W.criteriaTargetMax(pair.threshold) : W.criteriaTargetMin(pair.threshold);
  let actual = pair.actual;
  if (row.no_sample) actual = W.noSample;
  else if (pair.tiny) actual = `${pair.actual} ${W.tiny}`;
  return {
    name: rowName(row, stepName),
    target,
    actual,
    judgement: row.passed ? W.criteriaPass : W.criteriaFail,
  };
}

/** run 설정에서 값이 있는 기준 수. */
export function configuredCount(criteria) {
  if (!has(criteria)) return 0;
  const fields = CRITERIA_FIELDS.filter((k) => has(criteria[k])).length;
  return fields + (criteria.max_percentiles_ms?.length ?? 0) + (criteria.step_criteria?.length ?? 0);
}

const RUN_LIMIT_FIELD = { error_rate: "max_error_rate", p95_ms: "max_p95_ms" };

/** 그 단계에 걸린 `max` 스텝 기준의 가장 작은 값, 없으면 run 기준, 그것도 없으면 null. */
export function stepLimit(criteria, stepId, metric) {
  if (!has(criteria)) return null;
  const limits = (criteria.step_criteria ?? [])
    .filter((c) => c.op === "max" && c.target === stepId && c.metric === metric)
    .map((c) => c.threshold);
  if (limits.length > 0) return Math.min(...limits);
  const field = RUN_LIMIT_FIELD[metric];
  return field !== undefined && has(criteria[field]) ? criteria[field] : null;
}

/** 쌍의 기본 소수 자릿수(백분율 2·처리량 1). 그 밖의 지표는 null. */
export function baseDigits(metric) {
  if (metric.endsWith("_rate")) return 2;
  if (metric === "rps" || metric === "min_window_rps") return 1;
  return null;
}

/** 한 줄을 맞댈 때 만난 표시 갈래를 센다. */
export function notePair(pair, base, row, seen) {
  if (pair.digits !== null && base !== null && pair.digits > base) seen.add("판정 쌍 자릿수 늘림");
  if (pair.tiny) seen.add("판정 쌍 꼬리 표시");
  if (row.capped) seen.add("잘린 기준 줄");
  if (row.no_sample) seen.add("표본 없는 기준 줄");
}
