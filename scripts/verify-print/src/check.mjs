// 화면 하나의 묶음 만들기와 run의 범위 판정(R4), 나오지 않은 갈래 목록(R21·R36).
import { scenarioSteps } from "./steps.mjs";
import { checkIdent, checkBasisOther, checkKpis } from "./check-head.mjs";
import { checkVerdictBox, checkOtherCriteria, checkAppendix } from "./check-verdict.mjs";
import { checkSentences } from "./check-sentences.mjs";
import { configuredCount } from "./criteria.mjs";
import { checkStepTable, checkStatsTable, checkSetupTable, checkSpeedTable } from "./check-tables.mjs";

/** R4: 이 검사의 범위 밖인 run의 사유 글, 범위 안이면 null. */
export function outOfScope(run, report) {
  if (run.status !== "completed") return `run이 완료 상태가 아님 (${run.status})`;
  if (report.stair !== undefined && report.stair !== null) return "계단 부하 run은 이 검사의 범위 밖";
  if (report.summary.count === 0) return "요청이 0건인 run은 이 검사의 범위 밖";
  return verdictOutOfScope(run.profile?.criteria, report);
}

/** 기준 수와 판정 줄 수가 맞지 않는 리포트의 사유 글, 맞으면 null. run 전체(기본 리포트)와 기준별 리포트(`?basis=`)가 함께 쓴다.
 *  서버가 기준을 건너뛰면(없는 스텝·요청 0건 등) 화면이 「평가 불가」 줄을 그려 자리로 맞댈 수 없다.
 *  기준별 리포트는 서버가 범위 안 창·스텝으로 다시 판정하므로 기본 리포트와 줄 수가 다를 수 있다. */
export function verdictOutOfScope(criteria, report) {
  const configured = configuredCount(criteria);
  if (configured > 0 && !report.verdict) return "합격 기준은 있는데 판정이 없는 run은 이 검사의 범위 밖";
  if (report.verdict && (report.verdict.criteria?.length ?? 0) !== configured) {
    return "판정 줄 수가 기준 수와 다른 run은 이 검사의 범위 밖";
  }
  return null;
}

/** 표준판은 열한 묶음, 요약판은 일곱 묶음. criteria = run 설정의 profile.criteria(없으면 null). */
export function checkScreen({ screen, report, runId, kind, seen, criteria = null }) {
  const steps = scenarioSteps(report.scenario_yaml);
  const head = [
    checkIdent(screen, runId),
    checkBasisOther(screen, report, seen),
    checkKpis(screen, report, seen),
    checkVerdictBox(screen, report, seen),
    checkSentences(screen, report, steps, seen, criteria),
    checkOtherCriteria(screen, report, steps, kind, seen),
    checkStepTable(screen, report, steps, kind, seen),
  ];
  if (kind === "summary") return head;
  return [
    ...head,
    checkAppendix(screen, report, steps, seen),
    checkStatsTable(screen, report, steps, kind, seen),
    checkSetupTable(screen, report, steps, kind, seen),
    checkSpeedTable(screen, report, steps, kind, seen, criteria),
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
  "다른 기준 줄",
  "다른 기준 줄 값 없음",
  "요약판 나머지 줄",
  "이어진 표",
  "빈 속도 구간 줄",
  "판정 상자 적합",
  "판정 상자 부적합",
  "지표 칸 달성 줄",
  "지표 칸 미달 줄",
  "본문 판정 표 6줄과 외 줄",
  "부록 판정 표",
  "부록 판정 표 8줄",
  "스텝 기준 줄",
  "임의 백분위 줄",
  "요약판 판정 표",
  "요약판 판정 한 줄",
  "판정 쌍 자릿수 늘림",
  "판정 쌍 꼬리 표시",
  "잘린 기준 줄",
  "표본 없는 기준 줄",
  "두 구간 표",
  "합친 구간 칸",
  "속도 구간 판정 쌍 칸",
  "문장: 모두 지킴",
  "문장: 넘음·모자람",
  "문장: 오류 흩어짐",
  "문장: 오류 몫",
  "문장: 가려진 응답",
  "문장: 느린 단계",
  "문장: 오류 없이 끝남",
];

/** 한 번도 맞대어지지 않은 갈래(목록 순서대로). */
export function missingBranches(seen) {
  return BRANCHES.filter((name) => !seen.has(name));
}

/** R21: 시험(caseId)이 반드시 맞대야 하는 갈래. */
export function expectedBranches(caseId) {
  switch (caseId) {
    case "over60":
      return ["평균 「이상」", "통계 60초 칸", "단계별 결과 줄"];
    case "crit_pass":
      return ["판정 상자 적합", "지표 칸 달성 줄", "속도 구간 판정 쌍 칸"];
    case "crit_fail":
      return [
        "판정 상자 부적합",
        "지표 칸 달성 줄",
        "지표 칸 미달 줄",
        "본문 판정 표 6줄과 외 줄",
        "부록 판정 표 8줄",
        "스텝 기준 줄",
        "임의 백분위 줄",
        "속도 구간 판정 쌍 칸",
      ];
    default:
      return [];
  }
}
