// 화면 하나의 묶음 만들기와 run의 범위 판정(R4), 나오지 않은 갈래 목록(R21·R36).
import { scenarioSteps } from "./steps.mjs";
import { checkIdent, checkBasisOther, checkKpis, checkNoCriteriaBox } from "./check-head.mjs";
import { checkStepTable, checkStatsTable, checkSetupTable, checkSpeedTable } from "./check-tables.mjs";

/** 기준 칸 가운데 값이 있으면 기준이 걸린 것이다(`rps_warmup_seconds`는 기준이 아니다). */
const CRITERIA_FIELDS = [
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

function criteriaHasAny(c) {
  if (c === null || c === undefined) return false;
  if (CRITERIA_FIELDS.some((k) => c[k] !== undefined && c[k] !== null)) return true;
  if ((c.max_percentiles_ms?.length ?? 0) > 0) return true;
  return (c.step_criteria?.length ?? 0) > 0;
}

/** R4: 이 검사의 범위 밖인 run의 사유 글, 범위 안이면 null. */
export function outOfScope(run, report) {
  if (run.status !== "completed") return `run이 완료 상태가 아님 (${run.status})`;
  if (report.stair !== undefined && report.stair !== null) return "계단 부하 run은 이 검사의 범위 밖";
  if (report.summary.count === 0) return "요청이 0건인 run은 이 검사의 범위 밖";
  if (criteriaHasAny(run.profile?.criteria)) return "응답 시간·오류율 기준이 걸린 run은 이 검사(A1)의 범위 밖";
  return null;
}

/** 표준판은 R12–R19의 여덟 묶음, 요약판은 R12–R16의 다섯 묶음. */
export function checkScreen({ screen, report, runId, kind, seen }) {
  const steps = scenarioSteps(report.scenario_yaml);
  const head = [
    checkIdent(screen, runId),
    checkBasisOther(screen, report, seen),
    checkKpis(screen, report, seen),
    checkNoCriteriaBox(screen),
    checkStepTable(screen, report, steps, kind, seen),
  ];
  if (kind === "summary") return head;
  return [
    ...head,
    checkStatsTable(screen, report, steps, kind, seen),
    checkSetupTable(screen, report, steps, kind, seen),
    checkSpeedTable(screen, report, steps, kind, seen),
  ];
}

/** 검사기가 아는 표시 갈래(R36). */
export const BRANCHES = [
  "접힌 코드 칸",
  "보내지 않음 칸",
  "응답 없음 칸",
  "1ms 미만",
  "µs 칸",
  "60초 이상",
  "59.9초",
  "0.1% 미만",
  "표본 없는 통계 줄",
  "표본 없는 95% 칸",
  "통계 60초 칸",
  "평균 「이상」",
  "단계별 결과 줄",
  "준비 스텝 표",
  "두 구간 속도 표",
  "다른 기준 줄",
  "다른 기준 줄 값 없음",
  "요약판 나머지 줄",
  "이어진 표",
  "빈 속도 구간 줄",
];

/** 한 번도 맞대어지지 않은 갈래(목록 순서대로). */
export function missingBranches(seen) {
  return BRANCHES.filter((name) => !seen.has(name));
}

/** R21: 시험(caseId)이 반드시 맞대야 하는 갈래. */
export function expectedBranches(caseId) {
  return caseId === "over60" ? ["평균 「이상」", "통계 60초 칸", "단계별 결과 줄"] : [];
}
