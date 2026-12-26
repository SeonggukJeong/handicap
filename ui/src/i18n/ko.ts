import type { BindingPolicy } from "../api/schemas";
import type { SetupUnit } from "../components/run/setupShareView";
import type { PathRefusal, UnreadableHint } from "../scenario/extractPath";
import { josa } from "./josa";
import { plain, strong, type LinePart } from "./lineParts";

/**
 * UI 한국어 메시지 카탈로그 (ADR-0035).
 * - 모든 사용자 노출 문구(본문·버튼·표 헤더·placeholder·aria-label·title·배너)는 이 카탈로그 경유다 — 인라인 영어/한국어 금지. (기술 고유명사 VU/RPS/p95/YAML/URL 등은 원어 유지 + 설명 병기.)
 * - i18n 라이브러리 없음 — 나중에 en.ts + 컨텍스트 스위치를 더할 수 있는 구조만 유지.
 * - 용어 정의(glossary)는 전 화면 HelpTip의 단일 소스 — 화면마다 설명이 달라지면 안 된다.
 */
/** 「스텝별로 보기」 단추 이름 — 포화 안내(`saturation.stall`)가 같은 이름을 가리킨다. */
const STEP_LATENCY_TOGGLE = "스텝별로 보기";

// 준비 스텝 칸의 단위 낱말(setup-share B). 컴포넌트는 SetupUnit만 넘긴다.
const SETUP_UNIT_WORD: Record<SetupUnit, string> = { slot: "슬롯", vu: "VU" };

/** 문장 속에 이름을 늘어놓을 때 — 셋까지 적고 나머지는 「외 n개」. */
function listNames(names: ReadonlyArray<string>, separator: string, quote: boolean): string {
  const shown = names
    .slice(0, 3)
    .map((n) => (quote ? `「${n}」` : n))
    .join(separator);
  return names.length > 3 ? `${shown} 외 ${names.length - 3}개` : shown;
}
const quotedNames = (names: ReadonlyArray<string>, separator: string) =>
  listNames(names, separator, true);

/** 저장·실행 막기 이유 글 — 스텝 이름은 둘까지, 나머지는 「외 N개」. */
function blockedWithNames(base: string, names: ReadonlyArray<string>): string {
  if (names.length === 0) return base;
  const shown = names
    .slice(0, 2)
    .map((n) => `「${n}」`)
    .join("·");
  const more = names.length > 2 ? ` 외 ${names.length - 2}개` : "";
  return `${base} — 스텝 ${shown}${more}`;
}

/** 연결 방식이 다른 run을 견줄 때의 안내 뒷부분 — 비교 화면과 비교 인쇄가 함께 쓴다. */
const CONNECTION_MODE_TAIL =
  "응답 시간 차이에 연결을 맺는 시간이 섞여 있을 수 있어, 서버가 빨라지거나 느려졌다고 보기 어렵습니다.";

export const ko = {
  // 크로스커팅 UI 동작/상태 — 의미가 어디서나 동일한 것만(ADR-0035, spec R2).
  // 도메인 한정 라벨(Name/Method/VUs/표 헤더 등)은 여기 두지 말고 도메인 네임스페이스로.
  common: {
    loading: "불러오는 중…",
    loadingRuns: "실행 목록 불러오는 중…",
    failedToLoad: (msg: string) => `불러오기 실패: ${msg}`,
    notFound: "찾을 수 없습니다.",
    jsonUnwrappedNotice: "문자열로 감싼 JSON을 풀어서 표시 중",
    /** 미리 실행 오류 `body check #N: …`의 머리(목업 ⑥) — 뒤의 값·규칙은 엔진 글 그대로. */
    bodyCheckHead: (n: number) => `본문 검사 ${n}번째 줄`,
    blockedByBlank: (step: string, vars: string) =>
      `앞 스텝 ${step}이(가) ${vars} 값을 주지 않아 요청을 보내지 않음`,
    defaultRuleExplain: (n: number) =>
      `상태 코드 ${n}${josa(String(n), "을/를")} 받아 오류로 셌습니다. 검사를 따로 적지 않은 스텝은 400 이상을 오류로 봅니다. ${n}${josa(String(n), "이/가")} 정상이면 「응답 검증」에서 기대하는 코드에 ${n}${josa(String(n), "을/를")} 넣으세요.`,
    save: "저장",
    saving: "저장 중…",
    cancel: "취소",
    close: "닫기",
    copied: "복사됨",
    copyFailed: "복사 안 됨 — Ctrl+C로 복사하세요",
    versionTitle: "컨트롤러 버전",
    delete: "삭제",
    edit: "편집",
    add: "추가",
    remove: "제거",
    moveUp: "위로",
    moveDown: "아래로",
    abort: "중단",
    aborting: "중단 중…",
    parsing: "분석 중…",
    removeItemAria: (label: string, key: string) => `${label} ${key} 제거`,
    newItemKeyAria: (label: string) => `새 ${label} 키`,
    newItemValueAria: (label: string) => `새 ${label} 값`,
    required: "필수",
    optional: "선택",
    recommended: "추천",
    defaultedTag: "기본값",
    defaultedNames: (names: string) => `기본값 사용: ${names}`,
  },
  glossary: {
    extractDefault1:
      "응답에 값이 없을 때(JSON null 포함) 이 글자가 대신 들어갑니다. 요청이 실패했거나 응답 검증에 실패했거나 보내지 못한 스텝에서도 들어갑니다.",
    extractDefault2:
      "기본값이 들어간 값은 받은 값으로 취급합니다. 뒤 요청 주소에 써도 막히지 않고, 그 스텝은 값 누락 때문에 에러로 세지 않습니다.",
    extractDefault3:
      "적은 글자가 그대로 들어갑니다. {{변수}}·${ENV}는 적을 수 없고, 디코딩(base64·JWT)은 적용되지 않습니다. 비밀 값은 적지 마세요 — 시나리오에 그대로 저장됩니다.",
    extractDefault4:
      "기본값이 쓰였는지는 시험 실행과 모니터 기록의 「기본값」 표시로 봅니다. 부하 실행 리포트에는 표시되지 않습니다.",
    vu: "동시 사용자(VU) — 동시에 요청을 보내는 가상 사용자 수입니다.",
    rps: "RPS — 초당 요청 수(Requests Per Second)입니다.",
    p50: "p50(중앙값) — 요청의 50%가 이 시간 안에 응답했다는 뜻입니다. 낮을수록 좋습니다.",
    p95: "p95 — 요청의 95%가 이 시간 안에 응답했다는 뜻입니다(꼬리 지연). 낮을수록 좋습니다.",
    mean: "평균 — 응답 시간을 모두 더해 요청 수로 나눈 값입니다. 느린 응답 몇 건이 있어도 낮게 나올 수 있어 p95와 함께 보세요.",
    stdev:
      "표준편차 — 응답 시간이 평균에서 얼마나 흩어져 있는지입니다. 클수록 응답 시간이 들쭉날쭉합니다.",
    p90: "p90 — 요청의 90%가 이 시간 안에 응답했다는 뜻입니다. 낮을수록 좋습니다.",
    max: "최대 — 가장 느린 응답의 시간입니다. 60초를 넘긴 응답은 60초로 기록됩니다.",
    p99: "p99 — 요청의 99%가 이 시간 안에 응답했다는 뜻입니다(최악에 가까운 지연). 낮을수록 좋습니다.",
    rampUp: "상승 시간(ramp-up) — 부하를 0에서 목표치까지 서서히 올리는 시간입니다.",
    closedLoop:
      "사용자 수 기준(closed-loop) — 가상 사용자 N명이 각자 응답을 받은 뒤 다음 요청을 보내는 방식입니다. 일반 시나리오에 적합합니다.",
    openLoop:
      "도착률 기준(open-loop) — 응답 속도와 무관하게 매초 정해진 횟수만큼 시나리오 반복을 시작하는 방식입니다. 처리량 한계 측정에 적합합니다.",
    thinkTime: "think time — 실제 사용자처럼 요청 사이에 쉬는 시간입니다.",
    maxInFlight:
      "동시 요청 상한(max in-flight) — 동시에 진행 중일 수 있는 요청 수의 상한입니다. 서버가 목표 속도를 못 따라가면 초과분은 drop으로 집계됩니다.",
    workerCount:
      "open-loop 부하를 여러 워커에 나눠 더 높은 도착률을 냅니다. 한 워커가 목표를 못 내면 늘리세요 — 리포트가 권장값을 알려줍니다.",
    arrivalRate:
      "도착률(iter/s) — 매초 시작하는 시나리오 반복 횟수(iterations per second)입니다. 반복 1회 = 시나리오 전체(모든 스텝) 실행이라, 초당 요청 수는 도착률 × 반복당 요청 수가 됩니다.",
    slo: "합격 기준(SLO) — 응답시간·에러율 등의 임계값입니다. 설정하면 run 종료 시 합격/불합격을 자동 판정합니다.",
    rateProfile:
      "고정은 처음부터 끝까지 같은 속도로, 곡선은 시간에 따라 바뀌는 속도로, 계단은 한 단계씩 올리는 속도로 시나리오를 시작합니다. 요청별은 요청마다 초당 몇 번 보낼지 따로 정합니다.",
    vuCurve:
      "VU 곡선 — 동시 사용자 수를 시간에 따라 단계별로 늘렸다 줄이는 부하 방식입니다. 점심 피크, 이벤트 오픈처럼 사용자 수가 변하는 상황을 재현합니다.",
    rampDown:
      "줄이는 방식 — 곡선이 내려갈 때 초과분 사용자를 정리하는 방법입니다. '요청을 마친 뒤'는 안전하지만 약간 늦게 줄고, '즉시'는 곡선에 충실하지만 진행 중이던 요청 1개는 마저 끝납니다.",
    gracefulCap:
      "감축(ramp-down) 중 은퇴한 VU가 현재 반복을 마칠 때까지 기다리는 최대 시간(초)입니다. 비우면 무제한이며, 초과하면 다음 스텝 경계에서 중단합니다.",
    scenario: "시나리오 — 부하를 줄 API 요청 흐름의 정의입니다.",
    step: "스텝 — 부하 중 반복 실행될 HTTP 요청 1개입니다.",
    run: "실행(run) — 시나리오에 부하 설정을 적용해 한 번 돌린 기록입니다.",
    varFlow: "{{변수}} — 흐름 변수. 시나리오 변수·값 추출·데이터셋 바인딩이 채웁니다.",
    varEnv: "${ENV} — 환경 변수. 실행 시 선택한 환경에서 주입됩니다.",
    varSys: "${vu_id} 등 — 시스템 변수. 엔진이 자동으로 채웁니다(가상 사용자 번호 등).",
    jsonCastIntro:
      "JSON 값에 변수를 넣을 땐 따옴표 안에 캐스트를 붙입니다 — 그래야 숫자/불리언/JSON으로 들어갑니다.",
    jsonCastTypes:
      '예: "{{age:num}}"→숫자, "{{ok:bool}}"→불리언, "{{zip:str}}"→문자열, "{{obj:json}}"→객체/배열/null.',
    jsonCastTokens: "흐름 변수 {{var}}와 환경·시스템 변수 ${VAR} 둘 다 캐스트할 수 있습니다.",
    jsonCastRule:
      "따옴표 안에 캐스트 토큰 하나만 있어야 합니다. :json은 유효한 JSON이어야 하니(객체·배열·숫자·불리언·null·따옴표 친 문자열) 평범한 문자열엔 :str을 쓰세요.",
    duration: "실행 시간 — 부하를 주는 총 시간(초)입니다. 짧게 시작해 점차 늘려보세요.",
    genRefreshIntro:
      "켜면 이 변수를 쓰는 요청이 나갈 때마다 새 값을 뽑습니다. 끄면 반복(시나리오 1회 실행) 동안 같은 값을 씁니다.",
    genRefreshPriority: "같은 이름을 데이터셋이나 추출 값이 채우면 그 값이 우선합니다.",
  },
  runDialog: {
    setupNotice: {
      noMainSetupOnly: "본 스텝이 없습니다. 준비 스텝만 한 번 실행하고 run이 끝납니다.",
      noMainEmpty: "본 스텝이 없습니다. 보낼 요청이 없어 run이 바로 끝납니다.",
      title: "준비 스텝 안내",
      burst: "준비 스텝이 VU 수만큼 한꺼번에 나갑니다. 상승 시간을 두면 나눠서 나갑니다.",
      sharedRows: (rows: number, units: number, unit: "vu" | "slot") =>
        unit === "vu"
          ? `데이터 ${rows.toLocaleString("en-US")}행을 VU ${units.toLocaleString("en-US")}개가 나눠 씁니다. 같은 행으로 준비 스텝이 여러 번 실행됩니다. 값 하나가 틀리면 그 행을 받은 VU가 모두 준비에 실패합니다.`
          : `데이터 ${rows.toLocaleString("en-US")}행을 슬롯 ${units.toLocaleString("en-US")}개가 나눠 씁니다. 같은 행으로 준비 스텝이 여러 번 실행됩니다. 값 하나가 틀리면 그 행을 받은 슬롯이 모두 준비에 실패합니다.`,
      notPerVu: (vars: string[]) =>
        `준비 스텝은 VU마다 첫 반복의 값으로 한 번만 실행됩니다. ${vars.map((v) => `\`${v}\``).join(", ")} 값이 VU마다 고정돼야 한다면 데이터셋 방식을 '${ko.binding.policyPerVu}'으로 두세요.`,
    },
    // setup-share B: 준비 스텝 실행 방식 칸 (spec D11). {u} = 슬롯 | VU.
    setupShare: {
      sectionTitle: "준비 스텝",
      question: "준비 스텝을 몇 번 실행할까요?",
      perUnitTitle: (u: SetupUnit) => `${SETUP_UNIT_WORD[u]}마다 한 번씩`,
      onceTitle: "딱 한 번만",
      perRowTitle: "데이터 한 행에 한 번씩",
      runs: (n: number, max: boolean) => `${max ? "최대 " : ""}${n.toLocaleString("en-US")}번 실행`,
      perUnitExample: (u: SetupUnit, n: number | null) =>
        n === null
          ? `예: 로그인이라면 ${SETUP_UNIT_WORD[u]}마다 각자 로그인합니다.`
          : u === "slot"
            ? `예: 로그인이라면 슬롯(동시 요청 상한) ${n.toLocaleString("en-US")}개가 각자 로그인합니다.`
            : `예: 로그인이라면 ${SETUP_UNIT_WORD[u]} ${n.toLocaleString("en-US")}개가 각자 로그인합니다.`,
      onceExample: "예: 한 번 로그인해서 받은 토큰을 모두가 함께 씁니다.",
      perRowExample: (k: number | null) =>
        k === null
          ? "예: 계정마다 한 번씩 로그인하고, 받은 토큰을 나눠 씁니다."
          : `예: 계정 ${k.toLocaleString("en-US")}개로 한 번씩 로그인하고, 토큰 ${k.toLocaleString("en-US")}개를 나눠 씁니다.`,
      varyingLabel: "행마다 바뀌는 값: ",
      fixedLabel: " · 고정된 값: ",
      unconnectedLead: "준비 스텝에서 쓰는 값(",
      unconnectedTail: ") 중 행마다 달라질 값을 위에서 데이터셋에 연결하세요.",
      simpleGuide: "상세 모드에서 데이터셋을 연결하면 고를 수 있습니다.",
      switchToDetailed: "상세 모드로 바꾸기",
      noVars: "준비 스텝에 데이터로 바꿀 값이 없습니다. 다른 방식을 고르세요.",
      manyRows: (rows: number, n: number, u: SetupUnit) =>
        `데이터 ${rows.toLocaleString("en-US")}행 중 앞의 ${n.toLocaleString("en-US")}행만 씁니다. ${SETUP_UNIT_WORD[u]} 하나가 한 행을 쓰기 때문입니다.`,
      bindingPerRow: (file: string, u: SetupUnit) =>
        `${file}${josa(file, "은/는")} ${SETUP_UNIT_WORD[u]}마다 한 행을 끝까지 씁니다. 데이터셋 칸에서 고른 방식은 쓰지 않습니다.`,
      bindingOnce: (file: string) =>
        `${file}${josa(file, "은/는")} 첫 행만 씁니다. 데이터셋 칸에서 고른 방식은 쓰지 않습니다.`,
      bindingExtra: " 계속 바꿀 열이 있으면 그 파일을 데이터셋에 한 번 더 연결하세요.",
      poolNote: (u: SetupUnit) =>
        `준비 요청은 컨트롤러가 켜진 PC에서 보냅니다. 받은 값을 요청한 PC에서만 쓸 수 있는 서버라면 「${SETUP_UNIT_WORD[u]}마다 한 번씩」을 고르세요.`,
      sameValues: (n: number, max: boolean) =>
        `모두 같은 값으로 ${max ? "최대 " : ""}${n.toLocaleString("en-US")}번 실행됩니다. 한 번 실행한 결과를 함께 써도 된다면 「딱 한 번만」을 고르세요.`,
      autoOnce: (u: SetupUnit) =>
        `준비 스텝이 모두 같은 값을 쓰기 때문에 한 번만 실행하도록 골라 두었습니다. ${SETUP_UNIT_WORD[u]}마다 결과를 따로 받아야 하면 「${SETUP_UNIT_WORD[u]}마다 한 번씩」을 고르세요.`,
      autoPerRow: (rows: number, units: number, u: SetupUnit) =>
        `데이터가 ${rows.toLocaleString("en-US")}행이라 ${SETUP_UNIT_WORD[u]} ${units.toLocaleString("en-US")}개보다 적습니다. 같은 행으로 여러 번 실행하지 않도록 골라 두었습니다. ${SETUP_UNIT_WORD[u]}마다 결과를 따로 받아야 하면 「${SETUP_UNIT_WORD[u]}마다 한 번씩」을 고르세요.`,
      runsLineLead: "준비 스텝 ",
      runsLineCount: (n: number, max: boolean) =>
        `${max ? "최대 " : ""}${n.toLocaleString("en-US")}번`,
      runsLineTail: " 실행 · ",
      runsLineUnknown: (title: string) => `준비 스텝 실행 방식: ${title} · `,
      change: "바꾸기",
      blockedReason:
        "준비 스텝: '데이터 한 행에 한 번씩'을 지금은 쓸 수 없습니다 — 준비 스텝 칸의 안내를 보세요",
    },
    title: "실행 설정",
    run: "실행하기",
    running: "시작 중…",
    cancel: "취소",
    // run-identity §8: 생성 시 라벨 입력(선택). 빈 값 제출 시 payload에 label 키 자체가
    // 없어야 함(byte-identical) — trim은 제출부에서.
    labelField: "라벨 (선택)",
    labelPlaceholder: "예: 커넥션 풀 2배 후",
    // Section 프리미티브용 라벨 (B1)
    sectionLoadTitle: "부하 모델", // was "부하 정의" (R14① 단일 헤더)
    sectionEnvTitle: "환경",
    sectionDatasetTitle: "데이터셋 바인딩",
    sectionMeasureTitle: "측정",
    sectionSaveTitle: "이 설정 저장",
    sectionAdvancedTitle: "판정·고급",
    advancedSetHint: (n: number) => `${n}개 설정됨`,
    sectionSlo: "합격 기준(SLO)",
    sectionPacing: "페이싱 (think time)",
    sectionDiag: "진단",
    blockedReasonsIntro: "실행하려면 다음을 해결하세요:",
    bindingReasonPrefix: "데이터 바인딩: ",
    // ── EnvironmentPicker 라벨/aria ──
    envVarsRegion: "환경 변수",
    envSelectAria: "환경 선택",
    envNewKeyAria: "새 환경 변수 키",
    envNewValueAria: "새 환경 변수 값",
    envKeyAria: (idx: number) => `환경 변수 키 ${idx}`,
    envValueAria: (idx: number) => `환경 변수 값 ${idx}`,
    envRemoveAria: (key: string) => `${key} 환경변수 제거`,
    envNoVars: "환경 변수 없음",
    envBaseNoVars: "이 환경엔 변수가 없습니다",
    envHeading: "환경 변수",
    envHeadingOverride: "이 run 한정 재정의",
    envOverrideBtn: "재정의",
    envOverriddenLabel: "재정의됨",
    envShadowsBase: (key: string) => `${key} 재정의`,
    envBaseFrom: (name: string) => `${name} 기반 (읽기 전용):`,
    envAppliedHint: (n: number) => `변수 ${n}개 적용됨 (상세에서 편집)`,
    loadPresetAria: "프리셋 불러오기",
    presetNameAria: "프리셋 이름",
    recommendedNotice: "기본값이 채워져 있어 바로 실행할 수 있습니다 — 대상에 맞게 조정하세요.",
    // ── 실행 요약 footer (R8) ──
    // main: 굵은(bold) 수치 + 회색 레이블 세그먼트 배열; sub: 회색 보조 텍스트
    summaryClosed: (vus: number, time: string) => [
      { text: "동시 사용자 " },
      { text: String(vus), bold: true },
      { text: "명 · " },
      { text: time, bold: true },
    ],
    summaryRampUp: (sec: number) => (sec > 0 ? `상승 ${sec}초` : "상승 없음"),
    summaryOpen: (rate: number, total: string, time: string) => [
      { text: "도착률 초당 " },
      { text: String(rate), bold: true },
      { text: "회 · 반복 약 " },
      { text: total, bold: true },
      { text: "회 · " },
      { text: time, bold: true },
    ],
    summaryOpenSub: (mif: string) => `동시 요청 상한 ${mif || "—"}`,
    summaryCurveVu: (peak: number) => [
      { text: "최대 " },
      { text: String(peak), bold: true },
      { text: "명 (곡선)" },
    ],
    summaryCurveRps: (peak: number) => [
      { text: "최대 초당 " },
      { text: String(peak), bold: true },
      { text: "회 반복 (곡선)" },
    ],
    summaryCurveSub: (totalSec: number, stages: number) => `총 ${totalSec}초 · ${stages}단계`,
    summaryInvalid: "설정을 확인하세요",
    summaryWarnClosedSub: "동시 사용자·시간을 입력",
    summaryWarnOpenSub: "목표 도착률·시간을 입력",
    loadShapeAria: "부하 모양 미리보기",
    modeSimple: "간단",
    modeDetail: "상세",
    modeAria: "설정 모드",
    // 측정 섹션 (R9)
    measureTitle: "응답 시간 단계 분해",
    measureDesc: "응답 시간을 DNS·연결·대기·다운로드로 나눠 측정 — 리포트에서 어디서 느린지 진단",
    measureHelp:
      "응답 시간을 네 단계로 나눕니다 — DNS(주소 조회) → 연결(TCP+TLS 핸드셰이크) → 대기(요청 전송부터 첫 바이트까지 ≈ 서버 처리 시간) → 다운로드(본문 수신). " +
      "keep-alive로 연결을 재사용하면 DNS·연결 비용은 첫 요청에만 들고 그다음 요청은 0입니다. " +
      "각 단계의 퍼센타일은 비가산이라 네 단계의 합이 전체 응답 시간과 다를 수 있습니다. " +
      "서버 자원에 여유가 없으면 VU나 도착률을 올려도 '대기' 단계만 길어지고 처리량은 더 오르지 않습니다 — 이때 단계 분해로 병목이 서버(대기)인지 네트워크(DNS·연결)인지 가려냅니다." +
      " 응답 시간 기준이 「헤더까지」인 run은 다운로드가 응답 시간에 들어 있지 않고, 「본문 다 받을 때까지」인 run은 들어 있습니다.",
    // 간단 모드 상세 적용 힌트 (R6)
    appliedDetail: (n: number) => `상세 설정 ${n}개 적용됨`,
    // 간단 모드 곡선 읽기전용 카드 (R17)
    curveCardTitle: "곡선 부하 설정됨",
    curveCardHint: "상세 모드에서 편집",
    stairCard: (steps: number, min: number, max: number, total: string) =>
      `${steps}계단 · ${min.toLocaleString()}–${max.toLocaleString()} iter/s · 총 ${total}`,
    stairCardTitle: "계단 부하 설정됨",
    stairCardHint: "상세에서 수정",
  },
  binding: {
    policyPerVu: "per_vu — VU마다 한 행 (고정)",
    sectionTitle: "데이터 바인딩",
    addDataset: "데이터셋 추가",
    removeBinding: (n: number) => `바인딩 ${n} 제거`,
    cardLabel: (n: number) => `바인딩 ${n}`,
    rowCount: (n: number) => `${n}행`,
    // 카드 접힘 시 설정 요약(데이터셋명 또는 매핑 수). 비어 있으면 "미설정".
    collapsedUnset: "미설정",
    collapsedSummary: (dataset: string, mappingCount: number) =>
      `${dataset} · 매핑 ${mappingCount}개`,
    // 교차-카드 변수명 중복 경고 (클라이언트 측 — 최종 400은 서버가 낸다, Task 5와 동일 문구).
    dupVar: (name: string) => `변수 '${name}'이 여러 데이터셋에 중복 매핑됨`,
    datasetLabel: "데이터셋",
    policyLabel: "정책",
    mappingVarNameAria: "매핑 변수명",
    sourceForAria: (v: string) => `${v || "변수"} 소스`,
    literalForAria: (v: string) => `${v || "변수"} 리터럴 값`,
    removeMappingAria: (v: string | number) => `${v} 매핑 제거`,
    // 분기 변수 그룹 헤더. 가시 텍스트 = `${branchGroupLead} ${분기명}`,
    // 접근명 = 가시 텍스트 + ` ${branchGroupAriaTail}` (aria ⊇ visible, WCAG 2.5.3).
    branchGroupLead: "분기",
    branchGroupAriaTail: "변수 매핑",
  },
  loadModel: {
    stairTab: "계단",
    stairHelperTitle: "목표 목록 만들기",
    stairGoalLabel: "목표 (iter/s)",
    stairGoalHelp:
      "버텨야 할 초당 시나리오 반복 수(iter/s)입니다. 반복 1회 = 시나리오 전체 실행이라, 스텝이 여러 개면 초당 요청 수(req/s)는 iter/s × 반복당 요청 수가 됩니다. 운영 피크가 req/s로 있으면 반복당 요청 수로 나눠 넣으세요.",
    stairMultipleLabel: "최대 배수",
    stairMakeList: "목록 만들기",
    stairHelperNote:
      "목표의 25%·50%·75%·100% 뒤로 25%씩 최대 배수까지 만듭니다. 만든 목록은 고칠 수 있습니다.",
    stairTargetsLabel: "목표 목록 (iter/s)",
    stairTargetsPlaceholder: "100, 200, 300",
    stairHoldLabel: "계단 유지 (초)",
    stairRampLabel: "상승 (초)",
    stairDiscardLabel: "앞부분 버림 (초)",
    stairDiscardHelp:
      "목표를 올린 직후 시스템이 적응하는 시간. 이 구간은 판정에서 빼고 차트에 회색으로 보여 줍니다. 자동 확장(HPA)이 있으면 늘리세요.",
    stairJudgeToggle: "판정 기준",
    stairJudgeRules:
      "달성 ≥ 목표의 95% · dropped 0 · 오류율 < 1% · p99 < 아래 계단의 3배(아래 계단이 1 ms 미만이면 5 ms)",
    stairP99CapLabel: "절대 p99 상한 (ms, 선택)",
    stairP99CapHelp: "넣으면 '아래 계단의 3배' 규칙 대신 이 값으로 판정합니다.",
    stairJudgeSetHint: (n: number) => `${n}개 설정됨`,
    stairTargetsEmpty: "목표를 쉼표로 구분해 적어 주세요 (예: 100, 200, 300)",
    stairTargetsNotInteger:
      "목표는 정수만 적을 수 있어요. 쉼표로 구분해 적어 주세요 (예: 100, 200, 300)",
    stairTargetsOutOfRange: "목표는 1 이상 1,000,000 이하여야 해요 (예: 100, 200, 300)",
    stairTargetsNotIncreasing: "목표는 앞의 값보다 커지게 적어 주세요 (예: 100, 200, 300)",
    stairTargetsTooFew: "목표를 2개 이상 적어 주세요 (예: 100, 200)",
    stairTargetsTooMany: "목표는 50개까지 적을 수 있어요. 간격을 넓혀 개수를 줄여 주세요",
    stairHoldInvalid: "계단 유지는 20~3600초의 정수로 적어 주세요 (예: 60)",
    stairRampInvalid: "상승 시간은 1~600초의 정수로 적어 주세요 (예: 5)",
    stairDiscardInvalid: (maxDiscard: number | null) =>
      maxDiscard === null
        ? "앞부분 버림은 0 이상의 정수(초)로 적어 주세요 (예: 15)"
        : `앞부분 버림은 0~${maxDiscard}초의 정수로 적어 주세요. 계단 유지보다 10초 이상 짧아야 측정 구간이 남아요 (예: 15)`,
    stairP99CapInvalid:
      "절대 p99 상한은 1~600000 ms의 정수로 적어 주세요 (예: 500). 쓰지 않으려면 비워 두세요",
    stairAutoStopErrorRateInvalid:
      "즉시 정지 오류율은 0보다 크고 100 이하인 숫자(%)로 적어 주세요 (예: 5)",
    stairAutoStopP99Invalid: "즉시 정지 p99는 1~600000 ms의 정수로 적어 주세요 (예: 2000)",
    stairAutoStopSecondsInvalid: "연속 초는 1~60의 정수로 적어 주세요 (예: 3)",
    stairAutoStopMinRequestsInvalid: "초당 완료 개수 기준은 1~100000의 정수로 적어 주세요 (예: 20)",
    stairAutoStopSummaryPrefix: "자동 정지: ",
    stairAutoStopSummaryOff: "자동 정지: 꺼짐",
    stairAutoStopSummarySat: {
      two_fails: "연속 두 계단 실패",
      first_fail: "첫 실패에서 바로 정지",
    },
    stairAutoStopSummaryEmergency: (pct: number, p99Ms: number, seconds: number) =>
      `즉시 정지 ${pct}%/${p99Ms} ms/${seconds}초`,
    stairAutoStopLegend: "자동 정지",
    stairAutoStopSat: "포화가 확정되면 남은 계단을 실행하지 않음",
    stairAutoStopSatTwoFails: "연속 두 계단 실패 시 (튄 계단은 넘김)",
    stairAutoStopSatFirstFail: "첫 실패에서 바로 정지",
    stairAutoStopSatFirstFailWarn:
      "한 번 튄 계단으로도 멈출 수 있고, 리포트는 「포화 확인 못 함」으로 남습니다.",
    stairAutoStopEm: "즉시 정지",
    stairAutoStopEmLead: "— 오류율",
    stairAutoStopEmErrorPctAria: "오류율 %",
    stairAutoStopEmPctUnit: "% 초과 또는 p99",
    stairAutoStopEmP99Aria: "p99 ms",
    stairAutoStopEmMsUnit: "ms 초과가",
    stairAutoStopEmSecondsAria: "초 연속",
    stairAutoStopEmSecondsUnit: "초 연속",
    stairAutoStopEmMinLead: "(초당 완료",
    stairAutoStopEmMinAria: "초당 완료 개수 이상",
    stairAutoStopEmMinTail: "개 이상인 초만 판정)",
    stairAutoStopEmHelp:
      "상승·버림 구간도 감시합니다. 부하기 데이터가 1–2초 늦게 오므로 실제 정지는 기준을 넘은 뒤 몇 초 걸립니다.",
    stairAutoStopFinalWarn:
      "자동 정지가 걸리면 설정한 계단을 다 돌지 않습니다. 판정한 다음 계단에 몇 초 들어간 뒤 멈출 수 있습니다. 실제로 준 부하와 멈춘 이유는 리포트 맨 위에 남습니다.",
    stairSummary: (steps: number, total: string, measureSeconds: number) => [
      { text: `${steps}계단`, bold: true },
      { text: ` · 총 ${total} · 계단마다 측정 ${measureSeconds}초` },
    ],
    closedLoop: "사용자 수 기준 (closed-loop)",
    openLoop: "도착률 기준 (open-loop)",
    vus: "동시 사용자(VU)",
    duration: "실행 시간(초)",
    durationHelpLabel: "실행 시간 설명",
    rampUp: "상승 시간(초)",
    rampSeconds: "상승 시간(초)",
    discardSeconds: "앞부분 버림(초)",
    discardHelp: "목표 부하에 도달한 직후 몇 초는 불안정합니다. 그 초를 유지 구간 집계에서 뺍니다.",
    rampHelpOpen:
      "처음부터 목표 도착률로 보내지 않고 0에서 목표까지 이 시간 동안 올립니다. 실행 시간에 포함됩니다.",
    rampHelpVuMax: "VU 수가 상승 초보다 적으면 더 일찍 다 뜹니다 — 상승 시간은 최대값입니다.",
    rampHelpLabel: "상승 시간 설명",
    discardHelpLabel: "앞부분 버림 설명",
    discardRecommend: "권장 5초",
    steadySummary: (ramp: number, hold: number, measured: number) =>
      ramp === 0
        ? `유지 ${hold}초 · 리포트 기본 기준은 뒤 ${measured}초`
        : `상승 ${ramp}초 → 유지 ${hold}초 · 리포트 기본 기준은 뒤 ${measured}초`,
    steadyFallback: "이 설정으로는 유지 구간을 잴 수 없어 리포트는 전체 구간 기준입니다",
    steadyReason: {
      ramp_ge_duration: "상승이 실행 시간과 같거나 깁니다",
      hold_too_short: "상승 뒤 남는 시간이 5초보다 짧습니다",
      ramp_too_long: "상승이 3600초를 넘습니다",
      discard_too_long: "앞부분 버림이 3600초를 넘습니다",
      hold_too_long: "상승 뒤 남는 시간이 24시간을 넘습니다",
      not_whole_seconds: "상승·버림 초는 0 이상의 정수여야 합니다",
    },
    steadyError: (reason: string) => `유지 구간을 잴 수 없습니다 — ${reason}`,
    targetRps: "도착률(iter/s)",
    maxInFlight: "동시 요청 상한",
    maxInFlightHint: "서비스가 목표 속도를 못 따라가면 초과분은 drop되어 리포트에 표시됩니다",
    workerCount: "부하 생성기 워커 수 (수평 확장)",
    workerCountHint: (n: number) => `${n}개 설정됨`,
    httpTimeout: "HTTP 타임아웃(초)",
    connectTimeout: "연결 수립 타임아웃(초)",
    connectTimeoutHint:
      "새 run은 10초로 시작(HTTP 타임아웃이 10초 이하면 그보다 1초 짧게) · 비워두면 미설정 — HTTP 타임아웃이나 운영체제 한계까지 기다립니다 · HTTP 타임아웃보다 작아야 합니다 · connect 단계 정지를 HTTP 타임아웃과 구분해 분류합니다",
    connectTimeoutPlaceholder: "미설정",
    loopCap: "루프 집계 상한",
    loopCapHint: "0 = 끄기 · 루프 스텝의 loop_index별 집계 상한",
    thinkMin: "think 최소(ms)",
    thinkMax: "think 최대(ms)",
    thinkHint: "min=max면 고정 지연",
    thinkSeed: "think 시드 (선택)",
    curveTargetVu: "목표 VU",
    curveTargetRps: "목표 도착률",
    curveHintVu: "각 단계가 끝날 때의 목표 동시 사용자 수 (이전 값에서 선형 변화)",
    curveHintRps: "각 단계가 끝날 때의 목표 도착률(iter/s) (이전 값에서 선형 변화)",
    curvePreviewAriaVu: "VU 곡선 미리보기 (x: 누적 초, y: VU)",
    curvePreviewAriaRps: "레이트 곡선 미리보기 (x: 누적 초, y: 도착률)",
    rampDownLabel: "줄이는 방식",
    rampDownGraceful: "요청을 마친 뒤 줄이기 (권장) — 안전하지만 곡선보다 약간 늦게 줄어듭니다",
    rampDownImmediate: "즉시 줄이기 — 곡선에 충실하지만 진행 중이던 요청 1개는 마저 끝납니다",
    gracefulCapLabel: "느슨한 감축 상한(초)",
    gracefulCapPlaceholder: "비우면 무제한",
    sizePresetsLabel: "빠른 입력",
    sizePresetsCaption: "대상 시스템에 맞게 조정하세요",
    sizePresets: [
      { label: "10명 · 30초", vus: 10, durationSeconds: 30 },
      { label: "50명 · 1분", vus: 50, durationSeconds: 60 },
      { label: "200명 · 3분", vus: 200, durationSeconds: 180 },
    ],
    sizePresetsCaptionFromPrior: (vus: number, durationLabel: string) =>
      `직전 run(${vus}명 · ${durationLabel}) 기준입니다`,
    tileClosedTitle: "동시 사용자 (VU)",
    tileOpenTitle: "도착률 (iter/s)",
    tileClosedDesc: "N명이 동시에 반복 요청",
    tileOpenDesc: "초당 N회씩 반복 시작",
    reqPerSecApprox: (n: string) => `≈ 초당 요청 ${n}건`,
    reqPerSecApproxRange: (lo: string, hi: string) => `≈ 초당 요청 ${lo}~${hi}건`,
    reqPerSecPeakApprox: (n: string) => `최고 단계 기준 ≈ 초당 요청 ${n}건`,
    reqPerSecPeakApproxRange: (lo: string, hi: string) =>
      `최고 단계 기준 ≈ 초당 요청 ${lo}~${hi}건`,
    applyScenarioThinkLabel: "시나리오 think time 적용",
    applyScenarioThinkIgnoreNote:
      "think time 무시 중 (open-loop 기본) — 도착률로만 부하를 제어합니다. 적용하려면 켜세요. 조건 반복 안의 think time은 반복 설정에 따라 그대로 적용됩니다.",
    applyScenarioThinkApplyNote:
      "think time이 슬롯을 점유합니다 — 아래 슬롯 사이징 도우미로 max_in_flight를 확인하세요.",
    observedRpsAnchor: (n: number) => `직전 실행 관측 ≈ ${n} RPS`,
    observedRpsApply: "이 값으로",
  },
  validation: {
    vus: "동시 사용자(VU)는 1명 이상이어야 합니다.",
    rampUp: "상승 시간은 실행 시간 이하여야 합니다.",
    targetRps: "도착률(iter/s)은 1 ~ 1,000,000 사이여야 합니다.",
    maxInFlight: "동시 요청 상한은 1 ~ 10,000 사이여야 합니다.",
    workerCount: "워커 수는 1~64 사이 정수여야 합니다.",
    gracefulCap: "느슨한 감축 상한은 1 이상의 정수여야 합니다(비우면 무제한).",
    httpTimeout: "HTTP 타임아웃은 1 ~ 600초 사이여야 합니다.",
    connectTimeout: "연결 수립 타임아웃은 1초 이상, HTTP 타임아웃보다 작아야 합니다.",
    loopCap: "루프 집계 상한은 0 ~ 10000 사이여야 합니다.",
    criteria: "판정 기준에 고칠 값이 있습니다 — 판정 기준 칸의 붉은 안내를 확인하세요.",
    think: "페이싱(think time)은 min ≤ max ≤ 600000, 두 칸 모두 입력해야 합니다.",
  },
  nav: {
    scenarios: "시나리오",
    datasets: "데이터셋",
    environments: "환경",
    schedules: "스케줄",
    settings: "설정",
    stepTemplates: "스텝 템플릿",
    monitors: "모니터",
    workers: "워커",
    modeSwitch: "모드 전환",
    poolChip: (n: number) => `서버 · 부하기 ${n}대`,
    poolChipTitle: "부하기 목록 보기",
    // 메뉴 묶음 접근명(화면엔 구분선만 — 사용자 결정 2026-11-20)
    groupBuild: "만들기",
    groupRun: "실행",
    groupOps: "부하기·설정",
    // 좁은 화면(lg 미만)에서 메뉴를 접는 버튼
    menu: "메뉴",
  },
  capacityGuard: {
    // PoolCapacityError.message — 팝업이 숫자를 보여 주므로 짧게.
    shortError: "풀 용량이 부족합니다",
    // RunDialog preview + confirm dialog (closed-loop)
    totalCapacity: (vus: number) => `총 용량 ${vus} VU`,
    overHint: (achievable: number) =>
      `요청 VU가 풀 용량 ${achievable.toLocaleString("ko-KR")} VU를 초과합니다 — 실행하면 줄여서 할지 그대로 할지 고르게 됩니다.`,
    // open-loop preview hint (max_in_flight > idle capacity)
    overHintOpen: (achievable: number) =>
      `동시 요청 수(슬롯)가 풀 용량 ${achievable.toLocaleString("ko-KR")} VU를 초과합니다 — 실행하면 줄여서 할지 그대로 할지 고르게 됩니다.`,
    dialogTitle: "풀 용량 부족",
    // 용량 부족 팝업(usage-fixes 1) — 모드: fixed 고정 VU / open 도착률 / curve VU 곡선.
    body: (mode: "fixed" | "open" | "curve", req: number, ach: number, n: number | null) => {
      const r = req.toLocaleString("ko-KR");
      const a = ach.toLocaleString("ko-KR");
      const cap = n === null ? "" : `부하기 ${n.toLocaleString("ko-KR")}대의 `;
      const head =
        mode === "open"
          ? `동시 요청 수 ${r}개가`
          : mode === "curve"
            ? `곡선 최고점 ${r} VU가`
            : `요청한 ${r} VU가`;
      return `${head} ${cap}용량 합계 ${a} VU보다 많습니다.`;
    },
    // 「기본 1000 VU」 출처: crates/worker/src/lib.rs `--capacity-vus`,
    // desktop/src-tauri/src/role.rs `SELF_WORKER_CAPACITY_VUS` — 둘 중 하나가 바뀌면 이 문구도 바꾼다.
    note: "용량은 부하기마다 미리 정해 둔 상한이고(기본 1000 VU), 그 PC가 실제로 버틸 수 있는 한계를 잰 값은 아닙니다.",
    recommendedTag: "권장",
    reduceTitle: (mode: "fixed" | "open" | "curve", ach: number) => {
      const a = ach.toLocaleString("ko-KR");
      return mode === "open"
        ? `동시 요청 ${a}개로 줄여 진행`
        : mode === "curve"
          ? `최고점 ${a} VU로 줄여 진행`
          : `${a} VU로 줄여 진행`;
    },
    reduceDesc: (mode: "fixed" | "open" | "curve") =>
      mode === "open"
        ? "동시 요청 수만 줄입니다. 목표 도착률은 그대로라, 응답이 느리면 보내지 못한 요청이 늘 수 있습니다."
        : mode === "curve"
          ? "곡선 전체를 같은 비율로 낮춰 실행합니다. 각 단계가 설정보다 낮아집니다."
          : "설정보다 낮은 부하로 실행합니다. 부하기마다 정해 둔 용량 안에서 돕니다.",
    forceTitle: (mode: "fixed" | "open" | "curve", req: number) => {
      const r = req.toLocaleString("ko-KR");
      return mode === "open"
        ? `동시 요청 ${r}개 그대로 실행`
        : mode === "curve"
          ? `최고점 ${r} VU 곡선 그대로 실행`
          : `${r} VU 그대로 실행`;
    },
    forceDesc:
      "정해 둔 용량보다 많이 맡깁니다. 부하기가 감당하지 못하면 실제 부하가 목표보다 낮아질 수 있고, 그랬는지는 리포트의 「부하기 상태」에 「부하기 과부하」로 표시됩니다.",
    raiseTitle: "용량을 늘려서 실행하려면",
    raiseGuide: (req: number) =>
      `부하기의 용량을 올리세요. 합계가 ${req.toLocaleString("ko-KR")} VU 이상이면 그대로 실행됩니다. 부하기 PC를 더 연결해도 됩니다.`,
    colWorker: "부하기",
    colCapacity: "용량 (VU)",
    capacityInputAria: (name: string) => `${name} 용량 (VU)`,
    sumAfter: (sum: number | null) =>
      sum === null ? "바꾼 뒤 합계 —" : `바꾼 뒤 합계 ${sum.toLocaleString("ko-KR")} VU`,
    raiseButton: "용량 바꾸고 다시 실행",
    persistNote:
      "바꾼 용량은 이 run만이 아니라 그 부하기에 계속 남습니다(「연결된 워커」 화면에서 되돌릴 수 있습니다).",
    listError:
      "부하기 목록을 불러오지 못했습니다. 「연결된 워커」 화면의 「용량 조정」으로도 바꿀 수 있습니다.",
    noIdle: "지금 용량을 바꿀 수 있는 유휴 부하기가 없습니다.",
    outOfRange: "1 이상 1,000,000 이하의 정수",
    cancel: "취소",
    overHintCurve: (cap: number) =>
      `곡선 최고점이 풀 유휴 용량 ${cap.toLocaleString("ko-KR")} VU를 초과합니다 — 실행하면 줄여서 할지 그대로 할지 고르게 됩니다.`,
  },
  workers: {
    title: "연결된 워커",
    subtitle: "풀 모드 컨트롤러에 연결된 LAN 워커",
    colHostname: "호스트",
    colWorkerId: "워커 ID",
    colStatus: "상태",
    colCapacity: "용량(VU)",
    statusIdle: "유휴",
    statusBusy: "실행 중",
    countSummary: (idle: number, busy: number) => `유휴 ${idle} · 실행 중 ${busy}`,
    emptyNotPool:
      "이 컨트롤러는 풀 모드가 아닙니다. 풀 모드로 실행하면 연결된 워커가 여기 표시됩니다.",
    emptyNoWorkers: "연결된 워커가 없습니다. 각 PC에서 워커를 풀 모드로 기동하세요.",
    runbookHint: "설정 방법: 운영 런북(docs/dev/lan-workers.md) 참고",
    loadError: "워커 목록을 불러오지 못했습니다.",
    poolPreview: (idle: number) =>
      `연결된 유휴 워커 ${idle}대 — 이 run은 유휴 워커에 분산 실행됩니다(use-all).`,
    colLastSeen: "마지막 응답",
    secsAgo: (n: number) => `${n}초 전`,
    stale: "응답 없음",
    // actions
    actionsLabel: "동작",
    drain: "비우기",
    undrain: "되돌리기",
    exclude: "제외",
    editCapacity: "용량 조정",
    editLabel: "메모",
    // badges / columns
    drainedBadge: "비우는 중",
    colLabel: "메모",
    capacityManual: (n: number) => `${n} (수동)`,
    // drain confirm (reversible)
    drainConfirmTitle: "워커 비우기",
    drainConfirmBody:
      "이 워커에 새 작업 배정을 중단합니다. 진행 중인 작업은 그대로 끝까지 실행되고, 언제든 '되돌리기'로 복구할 수 있습니다.",
    // exclude confirm (destructive)
    excludeConfirmTitle: "워커 제외",
    excludeConfirmBody:
      "이 워커를 풀에서 제외하고 워커 프로그램을 종료합니다. 다시 추가하려면 해당 PC에서 워커를 직접 재실행해야 합니다. 앱의 「부하기로 접속」으로 붙은 PC는 그 PC의 앱에서 「다시 접속」을 누르면 됩니다.",
    excludeBusyWarn: (runId: string) =>
      `주의: 이 워커는 현재 run ${runId}을(를) 실행 중입니다. 제외하면 그 run이 실패합니다.`,
    // edit modals (apply note)
    capacityApplyNote: "변경한 용량은 새 run의 부하 배분 계산에 즉시 반영됩니다.",
    labelApplyNote: "메모는 표시용이며 부하에는 영향이 없습니다.",
    confirmProceed: "계속",
    cancel: "취소",
    apply: "적용",
    // mutation error feedback
    actionError: (msg: string) => `작업 실패: ${msg}`,
    bannerDismiss: "닫기",
    pending: "처리 중…",
    // preview note for drained workers in RunDialog
    poolPreviewDrained: (n: number) => `(비우는 중 ${n}대 제외)`,
    // ephemeral (non-stable) worker — control state not durable across controller restart
    ephemeralBadge: "일시적",
    ephemeralHint:
      "이 워커는 안정 id가 없어 컨트롤러 재시작 시 이 설정이 유지되지 않습니다. 유지하려면 워커를 '--worker-id'로 기동하세요.",
  },
  breadcrumb: {
    ariaLabel: "탐색 경로",
    runs: "실행 목록",
    compare: "런 비교",
    // "새 시나리오" crumb은 ko.pages.newScenario 재사용(단일 소스) — 별도 키 만들지 말 것.
  },
  onboarding: {
    ariaLabel: "시작 가이드",
    title: "처음이신가요? 3단계로 시작해 보세요",
    dismiss: "가이드 닫기",
    done: "완료",
    step1Title: "시나리오 만들기",
    step1Desc: "테스트할 API 요청 흐름을 정의합니다.",
    // "새 시나리오 만들기"(empty.scenariosCta)와 다른 문구여야 한다 — 같은 화면(빈 홈)에서
    // 두 링크의 accessible name이 충돌하면 RTL getByRole 단독 조회가 깨지고 UX상도 중복.
    step1Cta: "시나리오 만들러 가기",
    step2Title: "실행하기",
    step2Desc: "동시 사용자 수와 시간을 정해 부하를 보냅니다.",
    step2Cta: "실행하러 가기",
    step2Blocked: "먼저 시나리오를 만들어 주세요.",
    step3Title: "결과 읽기",
    step3Desc: "응답 속도와 에러로 합격 여부를 판단합니다.",
    step3Cta: "결과 보러 가기",
    step3Blocked: "먼저 실행(run)을 만들어 주세요.",
  },
  empty: {
    scenarios: "시나리오는 부하를 줄 API 요청 흐름입니다. 템플릿에서 시작해 보세요.",
    scenariosCta: "새 시나리오 만들기",
    datasets:
      "데이터셋은 시나리오의 {{변수}}에 줄 단위로 주입할 CSV/XLSX 표입니다. 시나리오가 변수를 쓸 때만 필요해요.",
    datasetsCta: "위 업로드 패널에서 CSV/XLSX 파일을 올려 보세요.",
    environments:
      "환경은 ${BASE_URL} 같은 환경 변수 묶음입니다. 같은 시나리오를 dev/stage에 번갈아 쏠 때 씁니다.",
    environmentsCta: "환경 만들기",
    schedules:
      "스케줄은 시나리오를 정해진 시각(1회) 또는 주기(cron)로 자동 실행합니다. 합격 기준과 함께 쓰면 회귀 감시가 됩니다.",
    schedulesCta: "스케줄 만들기",
    runs: "아직 실행 기록이 없습니다. 부하 설정을 정해 첫 실행을 만들어 보세요.",
    runsCta: "실행하기",
    stepTemplates: '저장된 스텝 템플릿이 없습니다. 에디터 헤더의 "템플릿으로 저장"으로 만드세요.',
  },
  pages: {
    newScenario: "새 시나리오",
    nameCol: "이름",
    versionCol: "버전",
    updatedCol: "수정",
    duplicate: "복제",
    runsLink: "실행 →",
    newEnvironment: "새 환경",
    editEnvironment: "환경 편집",
    newSchedule: "새 스케줄",
    editSchedule: "스케줄 편집",
    runsTitle: "실행 목록",
    runScenario: "실행하기",
    editStepTemplate: "스텝 템플릿 편집",
    runsBtn: "실행 목록",
    duplicateBtn: "복제",
    duplicatingBtn: "복제 중…",
    deleteBtn: "삭제",
    deleteConfirm: (name: string) => `'${name}' 시나리오를 삭제할까요?`,
    deleteCascadeConfirm: (name: string, runs: number, presets: number, schedules: number) => {
      const parts = [
        runs > 0 ? `run 이력 ${runs}건` : null,
        presets > 0 ? `프리셋 ${presets}건` : null,
        schedules > 0 ? `스케줄 ${schedules}건` : null,
      ].filter((p): p is string => p !== null);
      return `'${name}' 시나리오를 참조하는 ${parts.join("·")}이(가) 함께 삭제됩니다. 계속할까요?`;
    },
    deleteFailed: (msg: string) => `삭제 실패: ${msg}`,
    cloneFailed: (msg: string) => `복제 실패: ${msg}`,
  },
  // ── 시나리오 공유 메모 (scenario-notes) ──
  scenarioNotes: {
    title: "공유 메모",
    addLine: "＋ 공유 메모 추가 — 팀원에게 전할 주의점을 남겨두세요",
    addAria: "공유 메모 추가 — 팀원에게 전할 주의점을 남겨두세요",
    collapse: "접기",
    collapseAria: "공유 메모 접기",
    expand: "펼치기",
    expandAria: "공유 메모 펼치기",
    edit: "편집",
    editAria: "공유 메모 편집",
    done: "완료",
    doneAria: "공유 메모 편집 완료",
    cancel: "취소",
    cancelAria: "공유 메모 편집 취소",
    textareaAria: "공유 메모 내용",
    sizeLimitError: (mb: string) =>
      `시나리오가 저장 한도(2MB)를 초과했습니다 (현재 ${mb}MB) — 공유 메모나 스텝 수를 줄여주세요.`,
  },
  // ── 시나리오 그룹 (scenario-groups, ADR-0060) ──
  scenarioGroups: {
    searchPlaceholder: "이름·그룹으로 검색",
    searchEmpty: "검색 결과가 없습니다",
    createHint: "묶고 싶은 시나리오를 체크한 뒤 「그룹 지정」을 누르면 그룹이 만들어집니다.",
    selectedCount: (n: number) => `${n}개 선택됨`,
    assign: "그룹 지정",
    clearSelection: "선택 해제",
    tooMany: "한 번에 500개까지 옮길 수 있습니다",
    assignManyText: (n: number) =>
      `고른 시나리오 ${n}개를 옮길 그룹을 정해 주세요. 비워 두면 그룹에서 뺍니다.`,
    assignOneText: "이 시나리오를 넣을 그룹을 정해 주세요. 비워 두면 그룹에서 뺍니다.",
    apply: "적용",
    chip: (name: string) => `그룹: ${name}`,
    fieldLabel: "그룹 이름",
    fieldPlaceholder: "비워 두면 그룹에 넣지 않습니다",
    errTooLong: "그룹 이름은 40자까지 쓸 수 있습니다",
    errForbidden: "그룹 이름에 쓸 수 없는 글자가 들어 있습니다",
    rename: "이름 바꾸기",
    renameGroupLabel: (name: string) => `${name} 그룹 이름 바꾸기`,
    renameTitle: "그룹 이름 바꾸기",
    renameText: (name: string) => `「${name}」 그룹의 새 이름을 입력해 주세요.`,
    renameOk: "바꾸기",
    mergeHint: (a: number, b: number) =>
      `이미 있는 그룹입니다. 바꾸면 두 그룹이 합쳐집니다(${a}개 + ${b}개).`,
    mergeOk: "합치기",
    selectAll: "전체 선택",
    selectRow: (name: string) => `${name} 선택`,
    selectGroup: (name: string) => `${name} 그룹 전체 선택`,
    groupCount: (n: number) => `(${n})`,
    failed: (msg: string) => `그룹을 바꾸지 못했습니다: ${msg}`,
  },
  editor: {
    varRefLoopCond: "반복 조건",
    // ── 스텝 설정 패널(구 Inspector) ──
    inspectorAria: "스텝 설정",
    inspectorEmpty: "아웃라인에서 스텝을 선택하면 여기서 설정합니다.",
    httpPanelTitle: "HTTP 스텝",
    loopPanelTitle: "반복(loop)",
    ifPanelTitle: "조건(if)",
    parallelPanelTitle: "동시 실행(parallel)",
    assertionsLegend: "응답 검증",
    assertStatusAny: "보지 않음",
    assertStatusLabel: "상태 코드",
    assertModeAria: "상태 코드 검사 방식",
    assertModeDefault: "400 이상은 오류",
    assertModeCodes: "적은 코드만 통과",
    assertModeAny: "보지 않음",
    assertHintDefault:
      "따로 적지 않아도 400 이상(4xx·5xx) 응답은 오류로 셉니다. 399까지는 통과입니다.",
    assertHintCodes: "적은 코드 가운데 하나를 받으면 통과입니다. 그 밖의 코드는 오류로 셉니다.",
    assertHintAny:
      "이 스텝은 어떤 상태 코드를 받아도 오류로 세지 않습니다. 4xx·5xx를 받으면 리포트가 따로 알려 줍니다.",
    assertCodePlaceholder: "예: 201",
    assertRemoveCode: (n: number) => `${n} 빼기`,
    assertHeadCodes: (codes: ReadonlyArray<number>) =>
      codes.length <= 2
        ? `${codes.join(", ")}만 통과`
        : `${codes[0]}, ${codes[1]} 외 ${codes.length - 2}개만 통과`,
    assertHeadAny: "상태 코드를 보지 않음",
    assertHeadMulti: "확인 필요",
    assertHeadBody: (n: number) => `본문 검사 ${n}개`,
    assertHeadWithBody: (status: string, n: number) => `${status} · 본문 검사 ${n}개`,
    assertHeadWith: (head: string, piece: string) => `${head} · ${piece}`,
    assertHeadFailureFields: "실패 칸 모음",
    assertHeadFailureFieldsSetup: "실패 칸 쓸 수 없음",
    charsetNames: { "utf-8": "UTF-8", "euc-kr": "EUC-KR" } as const,
    charsetLabel: "응답 글자 인코딩",
    charsetAuto: "자동",
    charsetUtf8: "UTF-8",
    charsetEucKr: "EUC-KR",
    charsetHelpAutoBefore: "본문이 올바른 UTF-8이면 UTF-8로, 아니면 응답 헤더나 HTML ",
    charsetHelpAutoAfter:
      "에 적힌 인코딩으로 읽습니다. 미리 실행에서 한글이 깨져 보이면 EUC-KR로 바꿔 보세요.",
    charsetHelpUtf8:
      "응답을 늘 UTF-8로 읽습니다. 서버가 헤더에 다른 인코딩을 적었어도 이것을 따릅니다.",
    charsetHelpEucKr:
      "응답을 늘 EUC-KR로 읽습니다. 서버가 헤더에 다른 인코딩을 적었어도 이것을 따릅니다.",
    charsetHelpScope:
      "본문 검사·실패 응답 칸·미리 실행 화면에 쓰입니다. 값 추출은 늘 UTF-8로 읽어서, EUC-KR로 된 JSON에서는 값 추출이 「본문이 JSON이 아님」으로 실패할 수 있습니다.",
    // ── 실패 응답 칸 고르기 묶음(body-check B2, 목업 ③·③′·②′·⑤) ──
    failureFieldsLabel: "실패 응답에서 모을 칸",
    failureFieldsOff: "모으지 않음",
    failureFieldsOpen: "+ 코드 칸 고르기",
    failureFieldsClosedHintBefore: "실패한 응답의 코드 칸(예: ",
    failureFieldsClosedHintAfter: ")을 고르면 리포트에 코드별 건수가 나옵니다.",
    failureFieldsRemove: "모으지 않기",
    failureFieldsCodeName: "코드",
    failureFieldsMessageName: "메시지",
    failureFieldsCodePlaceholder: "$.code",
    failureFieldsMessagePlaceholder: "(선택)",
    failureFieldsCodeAria: "코드 칸 JSON 경로",
    failureFieldsMessageAria: "메시지 칸 JSON 경로",
    failureFieldsOpenHint:
      "실패한 요청에서만 이 칸의 값을 모아 리포트에 코드별 건수로 보여 줍니다. 고른 칸의 값은 run 리포트와 내보내기 파일에 저장됩니다. 메시지에 토큰 같은 요청 값이 섞여 있으면 그대로 저장됩니다.",
    failureFieldsCodeEmpty:
      "코드 칸이 비어 있어 모으지 않습니다. 코드 칸을 채우면 메시지 칸도 함께 저장됩니다.",
    failureFieldsSetupWarn:
      "준비 스텝에서는 실패 응답 칸을 모을 수 없습니다. 이대로는 저장·실행이 막힙니다.",
    failureFieldsClear: "칸 지우기",
    // ── 본문 검사 줄 편집(body-check A1, 목업 ①–④) ──
    bodyCheckLabel: "본문 검사",
    bodyCheckAllMustPass: "모든 줄을 통과해야 성공",
    bodyCheckFootnote:
      "응답이 200이어도 본문이 조건에 맞지 않으면 오류로 셉니다. 상태 코드를 먼저 보고, 통과한 응답만 본문을 봅니다.",
    bodyCheckAdd: "+ 본문 검사 추가",
    bodyCheckLineAria: (n: number) => `본문 검사 ${n}`,
    bodyCheckRemove: (n: number) => `본문 검사 ${n} 지우기`,
    bodyCheckTargetAria: "대상",
    bodyCheckTargetPath: "JSON 경로",
    bodyCheckTargetBody: "본문 전체",
    bodyCheckPathAria: "JSON 경로",
    bodyCheckPathPlaceholder: "$.code",
    bodyCheckOpAria: "비교",
    bodyCheckValueAria: "값",
    bodyCheckListAria: "값 목록",
    bodyCheckListAdd: "값 더하기",
    bodyCheckListRemove: (v: string) => `${v} 빼기`,
    bodyCheckListFull: (n: number) => `${n}개 · 더 넣을 수 없음`,
    bodyCheckIgnoreCase: "대소문자 무시",
    bodyCheckTrim: "앞뒤 공백 무시",
    bodyCheckNotJsonNote: "본문이 JSON이 아니면 이 줄도 실패로 셉니다.",
    bodyCheckOp: {
      exists: "있음",
      not_exists: "없음",
      empty: "비어 있음",
      not_empty: "비어 있지 않음",
      eq: "같음",
      ne: "같지 않음",
      contains: "포함",
      not_contains: "포함하지 않음",
      one_of: "목록 중 하나",
      not_one_of: "목록에 없음",
      matches: "정규식에 맞음",
      not_matches: "정규식에 안 맞음",
      gt: "보다 큼",
      gte: "이상",
      lt: "보다 작음",
      lte: "이하",
    },
    bodyCheckHeadNotice: "HEAD 응답에는 본문이 없습니다. 본문 검사는 빈 본문을 보고 판정합니다.",
    /** 저장·실행을 막는 이유 — 고칠 곳이 있는 스텝 이름(둘까지, 나머지는 「외 N개」). */
    bodyDraftBlocked: (names: ReadonlyArray<string>) =>
      blockedWithNames("본문 검사 줄에 고칠 곳이 있습니다", names),
    /** 실패 응답 칸 초안에 고칠 곳이 있을 때(저장·실행 막기). */
    failureFieldsBlocked: (names: ReadonlyArray<string>) =>
      blockedWithNames("실패 응답 칸에 고칠 곳이 있습니다", names),
    /** 준비 스텝에 실패 응답 칸이 있을 때(저장·실행 막기). */
    failureFieldsSetupBlocked: (names: ReadonlyArray<string>) =>
      blockedWithNames("준비 스텝에서는 실패 응답 칸을 모을 수 없습니다", names),
    // 본문 검사 줄 문제(엔진 `checks::prepare` 사유와 같은 말 — 서버 400 글과 맞춘다).
    bodyCheckIssue: {
      fixed: {
        target_op: "이 비교는 본문 전체에 쓸 수 없습니다 — JSON 경로를 적으세요",
        value_required: "값이 필요합니다",
        value_forbidden: "이 비교에는 값을 적지 않습니다",
        value_shape: "목록 중 하나·목록에 없음은 목록으로, 나머지는 글자 하나로 적습니다",
        value_quote: '값을 따옴표로 감싸세요(예: "0001")',
        ignore_case_na: "이 비교에는 「대소문자 무시」를 쓸 수 없습니다",
        trim_na: "이 비교에는 「앞뒤 공백 무시」를 쓸 수 없습니다",
        path_syntax:
          "이 JSON 경로는 읽을 수 없거나 쓸 수 없는 문법입니다($로 시작 · 필터·여러 선택·`..` 두 번 이상은 쓸 수 없습니다)",
        contains_empty: "「포함」·「포함하지 않음」의 값은 비울 수 없습니다",
        regex_lookaround:
          "이 정규식은 쓸 수 없습니다 — 앞뒤 살피기(`(?=`·`(?!`)는 지원하지 않습니다.",
        regex_backref: "이 정규식은 쓸 수 없습니다 — 역참조(`\\1`)는 지원하지 않습니다.",
        order_not_number: "크다·작다 비교의 값은 숫자여야 합니다",
      },
      pathLen: (max: number) => `JSON 경로는 1–${max}자여야 합니다`,
      valueLen: (max: number) => `값은 ${max.toLocaleString("en-US")}자까지입니다`,
      listLen: (max: number) => `목록은 1–${max}개여야 합니다`,
      regexLen: (max: number) => `정규식은 ${max.toLocaleString("en-US")}자까지입니다`,
      tooMany: (max: number) => `본문 검사는 스텝마다 ${max}줄까지입니다`,
      regexLines: (max: number) => `정규식 검사 줄은 시나리오 전체에서 ${max}개까지입니다`,
    },
    assertMultiFails: (k: number, labels: string) =>
      `상태 코드 검사가 ${k}줄입니다(${labels}). 줄을 모두 만족해야 통과라서 이 스텝은 항상 실패합니다.`,
    assertMultiPassing: (k: number, labels: string, codes: ReadonlyArray<number>) =>
      `상태 코드 검사가 ${k}줄입니다(${labels}). 지금은 ${codes.join(", ")}만 통과합니다.`,
    assertMultiAny: (k: number, labels: string) =>
      `상태 코드 검사가 ${k}줄입니다(${labels}). 지금은 상태 코드를 보지 않습니다.`,
    assertMergeCodes: (codes: ReadonlyArray<number>) =>
      codes.length === 1
        ? `「${codes[0]}만 통과」로 합치기`
        : `「${codes.join(", ")} 가운데 하나면 통과」로 합치기`,
    assertMergeAny: "「보지 않음」 한 줄로 합치기",
    extractsLegend: "값 추출",
    extractsHint: "응답에서 값을 꺼내 다음 스텝에서 {{이름}}으로 사용합니다.",
    // ── URL 필수 표시 (§5.2) ──
    urlLabel: "URL *",
    urlPlaceholder: "https://api.example.com/login 또는 ${BASE_URL}/login",
    urlEmptyWarning: "URL을 입력하세요 — 비어 있으면 요청이 실패합니다.",
    urlMissingTitle: "URL이 비어 있습니다",
    // ── 아웃라인 재설계 (R14) ──
    varsToggle: "변수·기본값",
    varsToggleAria: "변수·기본값 패널 접기/펼치기",
    varsPanelAria: "변수·시나리오 기본값",
    wideToggle: "스텝 넓게 보기",
    wideToggleAria: "스텝 넓게 보기 전환",
    varsWideToggle: "변수 넓게 보기",
    varsWideToggleAria: "변수 넓게 보기 전환",
    varsWideActiveTitle: "변수 넓게 보기 중",
    wideFlowStripAria: "스텝 흐름 (넓게 보기)",
    chromeCollapse: "헤더 접기",
    chromeExpand: "헤더 펴기",
    stepDetailModalTitle: "스텝 편집",
    openYaml: "YAML",
    yamlModalTitle: "YAML 편집",
    // ── YAML 파일 가져오기/내보내기 (file-I/O) ──
    importYaml: "파일에서 열기",
    importYamlAria: "파일에서 열기 — YAML 파일을 선택해 시나리오를 불러옵니다",
    exportYaml: "파일로 저장",
    exportYamlAria: "파일로 저장 — 현재 시나리오를 YAML 파일로 저장합니다",
    importReplaceConfirm: "현재 내용을 가져온 파일로 대체합니다. 계속할까요?",
    importReadError: (msg: string) => `파일을 읽지 못했습니다: ${msg}`,
    dragHandleAria: (name: string) => `"${name}" 스텝 순서 이동 (드래그)`,
    outlineRowAria: (name: string) => `스텝: ${name}`,
    emptyBandDropHint: "여기로 드롭",
    chipAssertCodes: (codes: number[]) =>
      codes.length <= 2 ? `검증 ${codes.join("·")}` : `검증 ${codes[0]} 외 ${codes.length - 1}`,
    chipAssertAny: "상태 코드 안 봄",
    chipAssertMulti: "검증 확인 필요",
    wideChipBody: (n: number) => `본문 검사 ${n}`,
    wideChipFailureFields: "실패 칸",
    wideChipExtract: (n: number) => `추출 ${n}`,
    wideChipThink: (formatted: string) => `think ${formatted}`,
    containerLoop: "반복",
    containerIf: "조건",
    containerParallel: "동시",
    containerMix: "흐름 나누기",
    mixOncePerIteration: "반복할 때마다 하나만 실행",
    flowFoldAll: "모두 접기",
    flowUnfoldAll: "모두 펼치기",
    flowFoldAria: (name: string) => `${name} 접기`,
    flowUnfoldAria: (name: string) => `${name} 펼치기`,
    flowCount: (n: number) => `흐름 ${n}개`,
    flowRequests: (n: number) => `요청 ${n}개`,
    flowHasWarning: "이 흐름 안에 확인할 스텝이 있습니다",
    flowAddOtherAria: (name: string) => `${name}에 다른 스텝 넣기`,
    flowAdd: "+ 흐름 추가",
    flowLimit: "흐름은 50개까지 둘 수 있습니다.",
    flowLoneStepDragHint: "이 스텝을 밖으로 빼면 이 흐름은 없어집니다",
    noticeFlowGone: (name: string) => `「${name}」 흐름은 스텝이 없어 함께 없앴습니다`,
    noticeMixGone: "흐름이 하나도 남지 않아 흐름 나누기를 없앴습니다",
    noticeOnlyFlowAdded: (stepName: string) =>
      `「${stepName}」만 보내는 흐름을 맨 아래에 만들었습니다`,
    partialVarWarn: (names: ReadonlyArray<string>) =>
      `${listNames(names, ", ", false)} 값이 없는 반복이 있습니다`,
    partialVarStops: (flows: ReadonlyArray<string>) =>
      `${quotedNames(flows, "·")} 흐름에서만 뽑는 값입니다. 다른 흐름을 실행한 반복은 이 스텝에서 끝납니다. 동시 사용자(VU) 방식이면 그 사용자는 run이 끝날 때까지 멈춥니다.`,
    partialVarJudgedEmpty: (flows: ReadonlyArray<string>) =>
      `${quotedNames(flows, "·")} 흐름에서만 뽑는 값입니다. 다른 흐름을 실행한 반복에서는 빈 값으로 판정합니다.`,
    partialVarFix: (flows: ReadonlyArray<string>, name: string) =>
      `고치는 방법: 이 스텝을 ${quotedNames(flows, "·")} 흐름으로 옮기거나, 모든 흐름에서 ${name} 값을 뽑으세요.`,
    // ── 흐름 나누기 설정 ──
    mixIntro:
      "시나리오를 한 번 반복할 때마다 아래 흐름 중 하나만 실행합니다. 요청을 얼마나 보낼지는 실행 창에서 정하고, 정하지 않으면 흐름을 차례로 똑같이 실행합니다.",
    flowNameAria: (n: number) => `${n}번째 흐름 이름`,
    flowMoveUpAria: (name: string) => `${name} 위로`,
    flowMoveDownAria: (name: string) => `${name} 아래로`,
    flowDeleteAria: (name: string) => `${name} 지우기`,
    flowDelete: "지우기",
    flowNameKept: (problem: string, name: string) =>
      `${problem} — 지금 이름은 「${name}」 그대로입니다`,
    flowNameEmpty: "흐름 이름을 적어 주세요",
    flowNameDup: (n: number) => `${n}번째 흐름과 이름이 같습니다`,
    flowNameLong: "이름은 100자까지입니다",
    flowNameForbidden: "쓸 수 없는 글자(제어·방향 제어·줄 구분 문자)가 있습니다",
    // ── 흐름 나누기 지우기 창 ──
    flowDeleteTitle: "흐름 지우기",
    flowDeleteBody: (name: string, last: boolean) =>
      `「${name}」 흐름과 안에 든 스텝을 지웁니다.${last ? " 마지막 흐름이라 흐름 나누기도 함께 지워집니다." : ""}`,
    flowDeleteStepsAria: "함께 지워지는 스텝",
    flowDeleteHint: "남기고 싶은 스텝은 먼저 다른 흐름으로 옮기세요.",
    mixDelete: "흐름 나누기 삭제",
    mixDeleteTitle: "흐름 나누기 지우기",
    mixDeleteBody: (flows: number, steps: number) =>
      `흐름 ${flows}개에 스텝 ${steps}개가 들어 있습니다.`,
    mixDeleteHint: "스텝을 남기면 그 자리에 차례로 놓이고, 반복할 때마다 모두 실행됩니다.",
    mixDeleteKeepSteps: "스텝은 남기기",
    mixDeleteAll: "스텝까지 모두 지우기",
    loneStepDeleteTitle: "스텝과 흐름 지우기",
    loneStepDeleteBody: (step: string, flow: string) =>
      `「${step}」${josa(step, "은/는")} 「${flow}」 흐름에 하나뿐인 스텝입니다. 지우면 흐름도 함께 지워집니다.`,
    flowStepRequired: "반복·조건·분기에는 스텝이 하나는 있어야 해서 지울 수 없습니다",
    flowStepYamlBroken: "YAML 오류를 고칠 때까지 바꿀 수 없습니다",
    // ── 스텝이 실행되는 곳 ──
    stepPlaceLabel: "실행하는 곳",
    stepPlaceAll: "모든 흐름 (흐름 나누기 밖)",
    onlyFlowAdd: "이 요청만 보내는 흐름 추가",
    // 흐름 화면이 만드는 이름 — YAML에 그대로 쓴다.
    mixDefaultName: "하는 일",
    flowDefaultName: (n: number) => `흐름 ${n}`,
    onlyFlowSuffix: "만",
    newRequestName: "새 요청",
    newLoopName: "새 반복",
    newIfName: "새 조건",
    newParallelName: "새 동시 실행",
    gateMix: (path: string, reason: string) => `${path}: ${reason}`,
    // 엔진 `mix.rs`의 사유와 같은 글. 번호는 1부터.
    mixReasonFlowCount: "흐름은 1개 이상 50개 이하여야 합니다",
    mixReasonNameEmpty: (n: number) => `${n}번째 흐름의 이름이 비어 있습니다`,
    mixReasonNameLong: (n: number) => `${n}번째 흐름의 이름은 100자 이하여야 합니다`,
    mixReasonNameForbidden: (n: number) =>
      `${n}번째 흐름의 이름에 쓸 수 없는 글자(제어·방향 제어·줄 구분 문자)가 있습니다`,
    mixReasonNameDup: (a: number, b: number) => `${a}번째와 ${b}번째 흐름의 이름이 같습니다`,
    mixReasonNoSteps: (n: number) => `${n}번째 흐름에 스텝이 없습니다`,
    mixReasonNotTop:
      "맨 위 본 스텝에만 둘 수 있습니다(반복·조건·동시·다른 흐름 안에는 둘 수 없습니다)",
    mixReasonOnlyOne: "시나리오에 하나만 둘 수 있습니다",
    // ── 캔버스 (§5.1) ──
    canvasEmpty: "HTTP 스텝을 추가해 시작하세요. 스텝은 부하 중 반복 실행될 HTTP 요청 1개입니다.",
    addHttpStep: "+ HTTP 스텝",
    addHttpStepInLoop: "+ 반복 안에 HTTP 스텝",
    addLoop: "+ 반복(loop)",
    addIf: "+ 조건(if)",
    addParallel: "+ 동시 실행(parallel)",
    addMix: "+ 흐름 나누기(mix)",
    containerCaption: "반복·조건·동시 실행은 HTTP 스텝을 묶는 컨테이너입니다.",
    mixCaption:
      "흐름 나누기는 사용자마다 다른 일을 하게 할 때 씁니다. 예: 목록만 보는 사용자와 구매까지 하는 사용자",
    mixOnlyOneCaption:
      "흐름 나누기는 시나리오에 하나만 둘 수 있습니다. 흐름을 더하려면 「+ 흐름 추가」를 누르세요.",
    panelHint: "오른쪽 '스텝 설정' 패널에서 스텝을 설정하세요.",
    // ── 변수 표기 치트시트 (§5.3) ──
    varCheatSheetLabel: "변수 표기 도움말",
    jsonCastLabel: "JSON 캐스트 도움말",
    jsonCastHint: "변수를 숫자·불리언·JSON으로",
    varCheatSheetContext: "변수 표기",
    // ── Variables 패널 (치트시트 부착 표면 동반 정리) ──
    variablesTitle: "변수",
    variablesEmpty: "변수 없음",
    variablesAdd: "추가",
    varSearchPlaceholder: "변수 검색",
    varSearchEmpty: "일치하는 변수 없음",
    variableUnused: "미사용",
    variableUsage: (n: number) => `${n}개 스텝에서 사용`,
    variableValueAria: (name: string) => `${name} 값`,
    variableExtracted: "추출됨",
    variablePartial: "일부 흐름만",
    variablePartialHint: (flows: ReadonlyArray<string>, steps: ReadonlyArray<string>) =>
      `${quotedNames(flows, "·")} 흐름에서만 값이 생깁니다. ${quotedNames(steps, ", ")}에서 쓰고 있습니다.`,
    variableBranch: "분기",
    variableBranchInfoTitle: "분기 변수 — 다운스트림에서 {{분기명.변수}}로 참조됩니다",
    variableBranchShadowTitle: "이름 충돌 — 이름 바꾸기 불가",
    variableUndefined: "정의안됨",
    variableUndefinedAria: (name: string) => `${name} — 정의되지 않은 변수`,
    variableOverwritten: "추출 덮어씀",
    variableOverwrittenTitle:
      "스텝 추출이 같은 이름에 값을 쓸 수 있습니다 — 추출이 실행된 이후 스텝은 선언값 대신 추출값을 봅니다",
    variableDeclareAdd: "선언 추가",
    variableDeclareAddAria: (name: string) => `${name}을(를) 변수로 선언`,
    // ── 분기 미스코프 힌트 (parallel-var-scope Task 4, US1) ──
    variableBranchCandidateHint: (branch: string, name: string) =>
      `parallel 분기 ${branch}에서 추출됨 — {{${branch}.${name}}}(으)로 참조하세요`,
    variableBranchCandidatesHint: (branches: string[], name: string) =>
      `parallel 분기 ${branches.join(", ")} 중 하나에서 추출됨 — {{분기명.${name}}} 형태로 참조하세요`,
    variableSiblingBranchHint: "형제 분기의 값은 참조할 수 없습니다(동시 실행)",
    renameVariableAria: (name: string) => `${name} 이름 바꾸기`,
    variableRenameInputAria: (name: string) => `${name} 새 이름`,
    variableRenameCollision: (name: string) => `이미 존재하는 이름입니다: ${name}`,
    variableRenameInvalid: "변수 이름에 공백·{ } : 문자를 쓸 수 없습니다",
    variableUsageNavAria: (name: string) => `${name}을(를) 사용하는 스텝으로 이동`,
    varUsageListAria: "사용 스텝 목록",
    varExpandAria: (name: string) => `${name} 펼치기/접기`,
    // ── 사용중인 변수 삭제 확인 (var-delete-confirm) ──
    varDeleteTitle: "변수 삭제",
    varDeleteBody: (name: string, n: number) =>
      `${name} 변수를 참조하는 스텝이 ${n}개 있습니다. 삭제하면 그 참조를 채우던 선언이 사라져 실행이 실패하거나 조건 분기가 잘못 갈 수 있습니다.`,
    varDeleteUsageListAria: "삭제할 변수를 참조하는 스텝",
    // ── 동적 변수 생성기 (dynamic-vars T4) ──
    genTypeDate: "날짜",
    genTypeRandomInt: "랜덤 정수",
    genTypeUuid: "UUID",
    genTypeRandomString: "랜덤 문자열",
    genTypePickArray: "선택 배열",
    genTypeStatic: "고정값",
    genDateToday: "오늘",
    genTzWorkerLocal: "워커 로컬",
    genStepUnit: "단위",
    genSamplePrefix: "예:",
    genSampleUnsupported: "미리보기 불가 — 실행 시 적용",
    // ── 예시 안정화 배선 (genvar-preview-ux T2) ──
    genSampleRefreshAria: (name: string) => `${name} 예시 다시 뽑기`,
    genSampleRefreshTitle: "다시 뽑기 — 실행 시 반복마다 새 값이 생성됩니다",
    genSampleRefreshTitleRequest: "다시 뽑기 — 실행 시 요청마다 새 값이 생성됩니다",
    // ── 요청마다 새로 뽑기 (genvar-per-request) ──
    genRefreshLabel: "요청마다 새로 뽑기",
    genRefreshAria: (name: string) => `${name} 요청마다 새로 뽑기`,
    genRefreshHelpLabel: "요청마다 새로 뽑기 도움말",
    genRefreshBadge: "요청마다",
    // ── 생성기 펼침 편집기 필드 (dynamic-vars T6) ──
    genFieldType: (name: string) => `${name} 타입`,
    genFieldFormatPreset: (name: string) => `${name} 날짜 형식`,
    genFieldFormatCustom: (name: string) => `${name} 형식 문자열`,
    genFormatCustomOption: "직접 입력…",
    genFieldOffset: (name: string) => `${name} 오프셋`,
    genFieldTz: (name: string) => `${name} 타임존`,
    genFieldMin: (name: string) => `${name} 최소`,
    genFieldMax: (name: string) => `${name} 최대`,
    genFieldStep: (name: string) => `${name} 단위`,
    genFieldLength: (name: string) => `${name} 길이`,
    // ── 위 genField*는 aria-label 전용(name 프리픽스) — 시각 라벨은 아래 bare 문구
    // (dynamic-vars T6 리뷰 Finding 1: WCAG 2.5.3, bare ⊆ aria-label 부분문자열) ──
    genFieldLabelMin: "최소",
    genFieldLabelMax: "최대",
    genFieldLabelLength: "길이",
    genLengthSuffix: "자",
    genFieldLabelOffset: "오프셋",
    genFieldLabelTz: "타임존",
    genFieldLabelFormat: "날짜 형식",
    genFieldLabelCustomFormat: "형식 문자열",
    // ── gen 입력 구속 + 인라인 안내 (genvar-preview-ux T3) ──
    genLengthInvalid: "1~64 사이 정수만 적용됩니다",
    genStepInvalid: "단위는 1 이상 정수만 적용됩니다",
    genIntInvalid: "정수만 입력할 수 있습니다",
    genMinMaxConflict: "최소가 최대보다 커서 적용되지 않습니다",
    // ── 선택 배열 (pick-array) — 값이 불리언이라는 전제 문구 금지(spec §3) ──
    pickSummary: (
      length: number,
      min: number,
      max: number,
      candidates: number | null,
      values: string | null,
    ) =>
      `${length}칸 · ${min === max ? `${min}개 선택` : `${min}~${max}개 선택`} · ${
        candidates === null ? "전체 자리" : `후보 ${candidates}자리`
      }${values ? ` · ${values}` : ""}`,
    pickSectionSize: "크기",
    pickFieldLength: "배열 길이 (1~1000)",
    pickFieldMin: "선택 개수 최소",
    pickFieldMax: "선택 개수 최대",
    pickSectionPositions: "선택될 수 있는 자리",
    pickPositionsHint: "쉼표와 범위로 · 예: 1-5, 8, 12-20 · 후보가 아닌 자리는 항상 나머지 자리 값",
    pickAll: "전체",
    pickNone: "모두 끄기",
    pickLegendOn: "선택 후보",
    pickLegendOff: "항상 나머지 자리 값",
    pickLegendRange: "Shift+클릭 = 범위",
    pickGridAria: "선택될 수 있는 자리 칸 (방향키로 이동, Shift+클릭 또는 Shift+Space로 범위)",
    pickCellAria: (i: number) => `${i}번 자리`,
    pickValuesToggle: (pick: string, rest: string) => `값 형식: ${pick} / ${rest}`,
    pickValuesAria: "값 형식",
    pickValueCustom: "직접 입력",
    pickFieldPick: "선택 자리 값",
    pickFieldRest: "나머지 자리 값",
    pickValueKind: { boolean: "불리언", number: "숫자", string: "문자열", null: "null" } as const,
    pickValueKindHint:
      'true·false·null·숫자는 그 타입으로, 나머지는 문자열로 · 숫자를 문자열로 보내려면 "1"',
    pickPreviewTitle: "미리보기 (반복마다 새로 뽑힘)",
    pickPreviewTitleRequest: "미리보기 (요청마다 새로 뽑힘)",
    pickPreviewReroll: "↻ 다시 뽑기",
    pickPreviewInvalid: "설정을 고치면 예시가 나와요",
    pickUsageHint: (name: string) => `JSON 바디에서 "{{${name}:json}}" 로 쓰면 배열로 들어갑니다.`,
    pickApply: "적용",
    pickErrLength: "길이는 1~1000 사이 정수예요",
    pickErrCount: "선택 개수는 0 이상 정수예요",
    pickErrMinGtMax: "최소가 최대보다 커요",
    pickErrMaxGtLength: "최대가 길이보다 커요",
    pickErrNoCandidates: "선택될 수 있는 자리를 1개 이상 지정하세요",
    pickErrMinGtCandidates: (c: number) => `후보가 ${c}자리뿐이라 최소 개수를 채울 수 없어요`,
    pickWarnMaxGtCandidates: (c: number) => `후보가 ${c}자리라 최대 ${c}개까지만 선택돼요`,
    pickErrTooLong: "자리 목록이 너무 길어요 (4096자 이하)",
    pickErrBadItem: (i: number) => `${i}번째 항목을 읽을 수 없어요 · 예: 1-5, 8`,
    pickErrOutOfRange: (i: number, len: number) => `${i}번째 항목: 자리는 1~${len}`,
    pickErrReversed: (i: number) => `${i}번째 항목: 앞 번호가 더 커요`,
    pickErrValueEmpty: "값을 입력하세요",
    pickErrValueQuoted: "따옴표 문자열이 올바르지 않아요",
    pickErrValueNonFinite: "너무 큰 숫자예요",
    pickErrValueTooLong: "값은 64자 이하로 입력하세요",
    pickEdit: "편집",
    pickEditAria: (name: string) => `${name} 선택 배열 편집`,
    pickEditOpen: "편집…",
    pickEditOpenAria: (name: string) => `${name} 선택 배열 편집…`,
    pickDeclare: "배열로 추가",
    pickDeclareAria: (name: string) => `${name} 배열로 추가`,
    // ── 시나리오 기본값 섹션 (think-time-defaults, R7) ──
    scenarioDefaultsTitle: "시나리오 기본값",
    defaultThinkSetHint: "설정됨",
    fieldDefaultThinkMin: "기본 think 최솟값 (ms)",
    fieldDefaultThinkMax: "기본 think 최댓값 (ms)",
    defaultThinkHint:
      "모든 http 스텝이 요청 후 이만큼 쉽니다. 스텝에서 값을 입력하면 그 스텝만 그 값을 씁니다.",
    defaultThinkParallelHelpLabel: "병렬 분기 미적용 설명",
    defaultThinkParallelHelp:
      "병렬(parallel) 분기 안의 요청에는 기본값이 적용되지 않습니다. 병렬 분기는 브라우저가 페이지 리소스를 동시에 받는 구간이라 사람이 쉬는 자리가 아니고, 여기에 대기를 넣으면 그룹(페이지) 응답 시간 지표가 그만큼 부풀기 때문입니다. 그 분기 스텝에 think time을 직접 입력하면 그대로 적용됩니다.",
    // ── 새 시나리오 페이지 chrome ──
    create: "만들기",
    creating: "생성 중…",
    cancel: "취소",
    discardConfirm: "저장하지 않은 변경을 버릴까요?",
    // ── 저장 안 됨 이탈 가드 (unsaved-changes-guard) ──
    unsavedTitle: "저장되지 않은 변경",
    unsavedBodyEdit: "저장되지 않은 변경이 있습니다. 이동하기 전에 저장할까요?",
    leaveCancel: "취소",
    leaveDiscard: "저장 안 하고 이동",
    leaveSave: "저장 후 이동",
    stayEditing: "계속 편집",
    discardAndLeave: "버리고 이동",
    // ── 시나리오 문제 요약 배너 (§5.4, U4) ──
    problemsBannerAria: "시나리오 문제 요약",
    problemsBannerTitle: (n: number) => `시나리오 문제 ${n}건`,
    problemEmptyUrl: (stepName: string) =>
      `"${stepName}" 스텝의 URL이 비어 있습니다 — 실행하면 요청이 실패합니다.`,
    problemUrlNeedsScheme: (stepName: string) =>
      `"${stepName}" 스텝의 URL은 http:// 또는 https:// 로 시작해야 합니다 — 예: https://api.example.com/path 또는 \${BASE_URL}/path`,
    problemExtractPath: (stepName: string, varName: string, reason: string) =>
      `"${stepName}" 스텝의 추출 ${varName}: ${reason}`,
    problemDuplicateStepId: (id: string) => `스텝 id가 겹칩니다: ${id}`,
    setupSectionName: "준비 스텝",
    setupSectionNote: "— 본 스텝보다 먼저 실행",
    mainSectionTitle: "본 스텝 — 반복 실행",
    moveToSetup: "준비 스텝으로 옮기기",
    moveToMain: "본 스텝으로 옮기기",
    setupStepHint: "본 스텝보다 먼저 실행됩니다. 몇 번 실행할지는 실행 창에서 고릅니다.",
    setupBadge: "준비",
    addSetupStep: "+ 준비 스텝",
    setupDropHint: "여기에 놓으면 준비 스텝이 됩니다",
    setupDropPreviewHint: "놓으면 준비 스텝이 됩니다",
    setupDefaultUnused: "준비 스텝에서는 쓰이지 않습니다",
    problemGateIntro: "YAML이 유효하지 않아 에디터가 마지막 정상 상태로 표시될 수 있습니다.",
    editBlockedWhileInvalid: "YAML 오류를 고칠 때까지 아웃라인·인스펙터 편집이 차단됩니다.",
    problemGateAction: "YAML 열어 확인",
    gateRequired: (path: string) => `${path}: 필수 항목이 없습니다`,
    gateNameRequired: (path: string) => `${path}: 이름이 비어 있습니다`,
    gateInvalidLiteral: (path: string, expected: string) =>
      `${path}: 값이 올바르지 않습니다 (기대값 ${expected})`,
    gateInvalidType: (path: string, expected: string, received: string) =>
      `${path}: 타입이 올바르지 않습니다 (기대 ${expected}, 입력 ${received})`,
    gateDuplicateBranch: (path: string, name: string) =>
      `${path}: 분기 이름 "${name}"이 중복됩니다`,
    gateInvalidChoice: (path: string, allowed: string) =>
      `${path}: 값이 올바르지 않습니다 (허용: ${allowed})`,
    gateInvalidChoiceReceived: (path: string, allowed: string, received: string) =>
      `${path}: 값이 올바르지 않습니다 (허용: ${allowed}, 입력 ${received})`,
    gateUnknownKeys: (path: string, keys: string) =>
      `${path}: 알 수 없는 항목이 있습니다 (${keys})`,
    gateEmptyValue: (path: string) => `${path}: 값이 비어 있습니다`,
    gateLoopBodyMin: (path: string) => `${path}: 루프 본문에 스텝이 최소 1개 필요합니다`,
    gateIfBranchMin: (path: string) => `${path}: if 분기에 스텝이 최소 1개 필요합니다`,
    gateElifBranchMin: (path: string) => `${path}: elif 분기에 스텝이 최소 1개 필요합니다`,
    gateParallelBranchesMin: (path: string) =>
      `${path}: parallel 노드에 분기가 최소 1개 필요합니다`,
    gateBranchStepsMin: (path: string) => `${path}: 분기에 스텝이 최소 1개 필요합니다`,
    gateRepeatMin: (path: string) => `${path}: 반복 횟수는 1 이상이어야 합니다`,
    gateLoopRepeatRequired: (path: string) => `${path}: 반복 조건이 없으면 반복 횟수가 필요합니다`,
    gateLoopKeepThinkNeedsWhile: (path: string) =>
      `${path}: keep_think는 반복 조건(while)이 있을 때만 쓸 수 있습니다`,
    gateExtractClaimNeedsDecode: (path: string) =>
      `${path}: claim 경로를 쓰려면 디코딩(base64/JWT)을 먼저 선택해야 합니다`,
    gateExtractDefaultEmpty: (path: string) =>
      `${path}: 기본값은 비울 수 없습니다(쓰지 않으려면 default 줄을 지우세요)`,
    gateExtractDefaultVars: (path: string) =>
      `${path}: 기본값에는 {{변수}}나 ${"${ENV}"}를 적을 수 없습니다`,
    gateExtractDefaultLong: (path: string) => `${path}: 기본값은 256자까지입니다`,
    gateExtractDefaultControl: (path: string) => `${path}: 기본값에는 제어 문자를 적을 수 없습니다`,
    gateBodyCheck: (path: string, reason: string) => `${path}: 본문 검사 — ${reason}`,
    gateFailureFields: (path: string, reason: string) => `${path}: 실패 응답 칸 — ${reason}`,
    failureFieldsSummaryCode: (code: string) => `코드 ${code}`,
    failureFieldsSummaryBoth: (code: string, message: string) => `코드 ${code} · 메시지 ${message}`,
    // ── Inspector 필드 라벨 ──
    fieldName: "이름",
    fieldMethod: "메서드",
    fieldTimeout: "타임아웃 (초)",
    fieldThinkMin: "think 최솟값 (ms)",
    fieldThinkMax: "think 최댓값 (ms)",
    fieldRepeat: "반복 횟수",
    fieldRepeatMax: "최대 반복 횟수",
    loopCondSection: "반복 조건",
    loopCondAdd: "조건 추가",
    loopCondRemove: "조건 삭제",
    loopCondIntro: "본문을 한 번 실행한 뒤 이 조건이 참이면 다시 실행합니다.",
    loopRepeatUnlimitedHint:
      "비우면 run이 끝날 때까지 반복합니다. 그동안 이 가상 사용자는 천천히 줄이는(graceful) 감소 구간에서 상한 시간이 없으면 빠지지 않고, 도착률 기준에서는 자리를 계속 차지합니다.",
    loopKeepThink: "이 반복 안의 think time은 항상 적용",
    loopKeepThinkHelpLabel: "think time 항상 적용 도움말",
    loopKeepThinkHelp:
      "도착률 기준 실행·시험 실행·운영 모니터처럼 think time을 무시하는 실행에서도 이 반복 안에서는 쉽니다. 운영 모니터에서는 재시도와 대기 시간만큼 점검 제한 시간을 넉넉히 잡으세요.",
    loopLenientExtractHelp:
      "이 반복 안에서는 응답에 없는 값을 빈 값으로 두고 에러로 세지 않습니다. 요청이 실패한 스텝이 뽑는 값도 빈 값이 됩니다. 빈 값이 된 값을 뒤 스텝의 요청 주소에 쓰면(예: /orders/{{orderId}}) 그 요청은 보내지 않고 에러로 셉니다. 헤더·본문에는 빈 값이 그대로 들어가므로, 뒤에서 그 값을 쓰기 전에 조건 분기로 확인하세요. 추출 줄의 「값이 없을 때」에 기본값을 적으면 빈 값 대신 그 글자가 들어가고, 주소에 써도 막히지 않습니다.",
    loopCondLabelMax: (n: number) => `조건 반복 · 최대 ${n}`,
    loopCondLabelUnlimited: "조건 반복 · 무제한",
    loopJudgeAgain: "조건이 참 → 다시 실행",
    loopJudgeDone: "조건이 거짓 → 다음 스텝",
    loopJudgeExhausted: (n: number) => `최대 ${n}회 → 이번 반복 종료`,
    loopJudgePass: (i: number) => `${i}회차`,
    endedByLoop: (name: string) =>
      `조건 반복 「${name}」이(가) 최대 횟수까지 풀리지 않아 여기서 끝났습니다.`,
    endedByLoopNotSent: (name: string) =>
      `조건 반복 「${name}」 안의 요청을 보내지 못해 여기서 끝났습니다.`,
    loopWarnNoThink:
      "대기 없이 재시도합니다. 응답이 빠르면 초당 수백 번 다시 요청할 수 있습니다. 반복 안 스텝에 think time을 넣으세요.",
    loopWarnThinkNotKept:
      "think time을 무시하는 실행(도착률 기준·시험 실행·운영 모니터)에서는 대기 없이 재시도합니다.",
    loopWarnRetryOnFailure:
      "요청이 실패해 값을 못 뽑아도 조건이 참이라 계속 반복합니다. '대기 값과 같다'처럼 값을 받았을 때만 참이 되는 조건을 권합니다.",
    loopWarnUnlimitedSuffix: "최대 횟수도 없어 run이 끝날 때까지 이어집니다.",
    loopWarnIconAria: (name: string) => `${name} 반복 조건 주의`,
    // ── Inspector 섹션 범례·라벨 ──
    requestLegend: "요청",
    headersLabel: "헤더",
    headerKeyPlaceholder: "헤더 이름",
    headerNamePlaceholder: "헤더 이름",
    cookieNamePlaceholder: "쿠키 이름",
    bodyLabel: "본문",
    bodyNone: "없음",
    bodyJson: "JSON",
    bodyForm: "폼",
    bodyRaw: "원문",
    bodyStepsLabel: "본문 스텝",
    branchesLabel: "분기",
    conditionLegend: "조건",
    // ── Inspector 빈 상태 ──
    noExtracts: "추출 없음",
    noSteps: "스텝 없음",
    noExtraField: "추가 필드 없음",
    noHeaders: "헤더 없음",
    noFormFields: "필드 없음",
    // ── Inspector think time 도움말 ──
    thinkHint: "min=max면 고정 지연 (요청 후 대기)",
    // ── Inspector think time 3상태 (think-time-defaults, R8/R9) ──
    stepNoWaitLabel: "이 스텝은 대기 없음",
    inheritedThink: (formatted: string) => `시나리오 기본값 ${formatted} 상속 중`,
    parallelNoDefaultNote:
      "병렬 분기 내부 — 시나리오 기본값이 적용되지 않습니다. 대기가 필요하면 아래에 직접 입력하세요.",
    // ── think-time 현황판 (think-time-dashboard) ──
    thinkBoardOpen: "페이싱",
    thinkBoardOpenAria: "페이싱 현황판 열기",
    thinkBoardTitle: "페이싱 현황판",
    thinkBoardTableAria: "스텝별 think time",
    thinkBoardEmpty: "스텝이 없습니다. 스텝을 추가하면 여기에 페이싱 설정이 표시됩니다.",
    thinkBoardColStep: "스텝",
    thinkBoardColState: "설정",
    thinkBoardColMin: "min",
    thinkBoardColMax: "max",
    thinkBoardColReset: "되돌리기",
    thinkBoardColEffective: "실효 대기",
    thinkStateInherited: "상속",
    thinkStateInheritedNone: "기본값 없음",
    thinkStateOverride: "지정",
    thinkStateNoWait: "대기없음",
    thinkStateParallelUnset: "미적용",
    thinkNoWait: "대기없음",
    thinkRange: (min: number, max: number) => `${min}–${max}ms`,
    thinkBoardDefaultNone: "없음 — 상속 스텝은 모두 대기없음",
    thinkBoardDefaultLabel: "기본 think time",
    thinkBoardDefaultMinAria: "현황판 기본 대기 최솟값 (ms)",
    thinkBoardDefaultMaxAria: "현황판 기본 대기 최댓값 (ms)",
    thinkBoardRowMinAria: "이 스텝 think 최솟값 (ms)",
    thinkBoardRowMaxAria: "이 스텝 think 최댓값 (ms)",
    thinkBoardResetAria: "상속으로 되돌리기",
    thinkBoardSelectAllAria: "전체 선택",
    thinkBoardSelectRowAria: (name: string) => `${name} 선택`,
    thinkBoardBulkAria: "선택한 스텝 일괄 적용",
    thinkBoardBulkMinAria: "일괄 think 최솟값 (ms)",
    thinkBoardBulkMaxAria: "일괄 think 최댓값 (ms)",
    thinkBoardBulkApply: "적용",
    thinkBoardBulkInherit: "상속으로",
    thinkBoardBulkNoWait: "대기없음으로",
    thinkBoardSelectedCount: (n: number) => `${n}개 선택`,
    thinkBoardParallelWarn: (n: number) =>
      `선택에 병렬 분기 스텝 ${n}개 — 상속으로 되돌리면 대기없음이 됩니다.`,
    // ── Inspector 접이식 섹션 (R1–R3) ──
    sectionTiming: "타이밍",
    sectionSetHint: "설정됨",
    sectionCountHint: (n: number) => `${n}개`,
    // ── Inspector JSON 바디 ──
    jsonBodyAria: "JSON 본문",
    formatButton: "포맷",
    // ── Inspector 삭제 대상 title ──
    deleteStep: "스텝 삭제",
    deleteLoop: "반복 삭제",
    deleteIf: "조건 삭제",
    deleteParallel: "동시 실행 삭제",
    // ── Inspector 조건 빌더 ──
    condAll: "ALL (AND)",
    condAny: "ANY (OR)",
    condThen: "Then",
    condElse: "Else",
    addCondition: "+ 조건",
    addGroup: "+ 그룹",
    wrapInGroup: "그룹으로 묶기",
    removeCondition: "조건 제거",
    // ── Inspector 분기(elif/branch) ──
    elifLabel: (n: number) => `Elif ${n}`,
    branchLabel: (n: number) => `분기 ${n}`,
    // ── Inspector 추가/제거 동작 (보간 aria) ──
    addStep: "+ 스텝 추가",
    addBranch: "+ 분기 추가",
    addElif: "+ Elif 추가",
    addStepInBranch: "+ 스텝 추가",
    addLoopInBranch: "+ 반복 추가",
    addStepToLabel: (label: string) => `${label}에 스텝 추가`,
    addLoopToLabel: (label: string) => `${label}에 반복 추가`,
    addStepToLoopBody: "반복 본문에 스텝 추가",
    addIfToLoopBody: "반복 본문에 조건 추가",
    removeBranch: (n: number) => `분기 ${n} 제거`,
    removeExtract: (n: number) => `추출 ${n} 제거`,
    removeElif: (n: number) => `Elif ${n} 제거`,
    testRunTitle: "시나리오 미리 테스트",
    testRunResultTitle: "미리 테스트 결과",
    testRunIntro:
      "저장·부하 없이 현재 내용으로 요청을 1회 보내 동작을 확인합니다. 실제 부하 실행은 시나리오를 저장한 뒤 '실행 목록'에서 합니다.",
    testRunThinkTime: "think time 적용 (천천히 전송)",
    testRunControlsAria: "미리 실행 컨트롤",
    testRunResultAria: "미리 실행 결과",
    testRunRunning: "실행 중…",
    testRunRun: "미리 실행",
    testRunOk: "성공",
    testRunFail: "실패",
    testRunTruncated: "상한 도달 — 일부만 실행됨 (요청 수·판정 줄 수·변수 크기 또는 시간 상한)",
    testRunMaxRequests: "최대 요청 수",
    // ── 순차 검증 결과 (R13) ──
    seqResultTitle: "순차 검증 결과",
    seqResultAria: "순차 검증 결과",
    seqRowCount: (n: number) => `${n}행`,
    seqRowLabel: (n: number) => `행 ${n}`,
    seqTruncated: (requested: number, done: number) =>
      `상한 도달로 ${requested}행 중 ${done}행만 실행됨`,
    testRunSetupCount: (n: number) => `준비 ${n}`,
    testRunSetupFailed: "준비 스텝이 실패해 본 스텝을 실행하지 않았습니다",
    flowHead: (i: number, n: number, name: string | undefined) =>
      name === undefined ? `흐름 ${i}/${n}` : `흐름 ${i}/${n}: ${name}`,
    flowRunNotice: (flows: number, writeNames: ReadonlyArray<string>) =>
      `흐름 ${flows}개를 한 번씩 모두 실행합니다.` +
      (writeNames.length > 0 ? ` ${quotedNames(writeNames, "·")} 요청도 실제로 나갑니다.` : ""),
    flowRunCount: (flows: number, requests: number, exact: boolean, perRow: boolean) =>
      (perRow ? "행마다 " : "") +
      `흐름 ${flows}개` +
      (requests > 0 ? ` · 요청 ${requests}개${exact ? "" : " 이상"}` : ""),
    flowRunOverCap: "최대 요청 수보다 많아 뒤쪽 흐름은 실행되지 않을 수 있습니다",
    seqSetupTitle: "준비 스텝 — 첫 행 앞에 한 번 실행",
    seqRowTruncated: "이 행은 상한 도달로 중간에 잘렸습니다",
    // ── 테스트 흐름 칩 스트립 (B13 슬라이스 2) ──
    testFlowTitle: "테스트 흐름",
    chipAriaPass: (name: string) => `${name} — 성공`,
    chipAriaFail: (name: string) => `${name} — 실패`,
    chipAriaNotRun: (name: string) => `${name} — 미실행`,
    chipStripExpand: "전체 펼치기",
    chipStripCollapse: "접기",
    extractVarNameAria: "추출 변수명",
    condGroupKindAria: "그룹 조건 종류",
    condLeftAria: "조건 왼쪽 값",
    condLeftPlaceholder: "왼쪽",
    condOpAria: "조건 연산자",
    condRightAria: "조건 오른쪽 값",
    condRightPlaceholder: "오른쪽",
    // 조건 칸에 {{ }} 없이 변수명만 쓴 경우 — 엔진은 글자 그대로 비교한다.
    condBareVarHint: (name: string) =>
      `같은 이름의 변수가 있습니다. {{${name}}}(으)로 수정하시겠습니까?`,
    condBareVarFix: "수정",
    condBareVarFixAria: (side: string, name: string) => `${side} 칸을 {{${name}}}(으)로 수정`,
    branchNameAria: (n: number) => `분기 ${n} 이름`,
    extractFromAria: (n: number) => `추출 ${n} 종류`,
    extractDecodeAria: (n: number) => `추출 ${n} 디코딩`,
    extractPathAria: (n: number) => `추출 ${n} 경로`,
    extractClaimAria: (n: number) => `추출 ${n} claim 경로`,
    extractDefaultAdd: "+ 기본값",
    extractDefaultAddAria: (n: number) => `추출 ${n} 기본값 추가`,
    extractDefaultPlaceholder: "값이 없을 때",
    extractDefaultAria: (n: number) => `추출 ${n} 값이 없을 때 쓸 값`,
    extractDefaultHelpAria: (n: number) => `추출 ${n} 기본값 도움말`,
    extractDefaultErrVars:
      "기본값에는 {{변수}}나 ${ENV}를 적을 수 없습니다. 적은 글자가 그대로 들어갑니다.",
    extractDefaultErrControl: "기본값에는 줄바꿈·탭 같은 제어 문자를 적을 수 없습니다.",
    extractDecodeNone: "디코딩 없음",
    extractDecodeBase64: "base64",
    extractDecodeJwt: "JWT",
    // 추출 경로·claim 경로 검사 — 까닭 문장은 엔진과 같다(testdata/extract_path_cases.json).
    extractPathWhat: { path: "추출 경로", claim: "claim 경로" },
    extractPathRefused: {
      TooLong: (what: string) => `${what}는 1,000자까지 쓸 수 있습니다`,
      FilterDepth: (what: string) => `${what}의 조건 \`[?…]\`은 5겹까지 쓸 수 있습니다`,
      ParenDepth: (what: string) => `${what}의 괄호는 32겹까지 쓸 수 있습니다`,
      SecondDescend: (what: string) => `${what}에는 \`..\`를 한 번만 쓸 수 있습니다`,
      DescendInFilter: (what: string) => `${what}의 조건 안에서는 \`..\`를 쓸 수 없습니다`,
      SecondList: (what: string) =>
        `${what}에서 여러 개 고르기 \`[a, b]\`는 한 번만 쓸 수 있습니다`,
      AfterList: (what: string) =>
        `${what}에서 여러 개 고르기 \`[a, b]\` 뒤에는 이름과 번호만 쓸 수 있습니다`,
      LongList: (what: string) => `${what}에서 여러 개 고르기 \`[a, b]\`는 16개까지 쓸 수 있습니다`,
      RootInFilter: (what: string) =>
        `${what}의 조건 안에서 \`$\`는 \`$.a.b\`처럼 값 하나를 가리켜 한쪽에만 쓸 수 있습니다`,
      ManyCompares: (what: string) =>
        `${what}에서 \`@.a == @.b\`처럼 값끼리 견주는 비교는 4번까지 쓸 수 있습니다`,
      RegexNotLiteral: (what: string) =>
        `${what}의 \`match\`·\`search\`에는 정규식을 따옴표로 직접 적어야 합니다`,
      ManyRegexes: (what: string) => `${what}의 정규식은 4개까지 쓸 수 있습니다`,
    } satisfies Record<PathRefusal, (what: string) => string>,
    extractPathUnreadable: (what: string) => `${what}를 읽을 수 없습니다`,
    extractPathHint: {
      noDollar: "`$.data.token`처럼 `$`로 시작해 적으세요.",
      manyCompared: "조건에서 견줄 때는 `@.a`처럼 값 하나를 가리켜야 합니다.",
      trailingBlank: "끝에 있는 빈칸을 지우세요.",
      other: "「JSON 경로 쓰는 법」을 확인하세요.",
    } satisfies Record<UnreadableHint, string>,
    extractPathResult: {
      refused: "실행하면 이 스텝이 실패합니다.",
      refusedDefault: "기본값이 있어도 실행하면 이 스텝이 실패합니다.",
      unreadable: "실행하면 값을 뽑지 못합니다.",
      unreadableDefault: "실행하면 늘 기본값이 들어갑니다.",
    },
    extractPathHelp: {
      title: "JSON 경로 쓰는 법",
      lead: "여러 개가 맞으면 첫 번째 값을 씁니다.",
      rows: [
        { label: "이름을 따라가기", examples: ["$.data.token"] },
        { label: "이름에 빈칸이나 `-`가 있을 때", examples: ["$['user name']"] },
        { label: "목록의 첫째 · 마지막", examples: ["$.items[0].id", "$.items[-1].id"] },
        { label: "어디에 있든 이름으로", examples: ["$..id"] },
        { label: "조건에 맞는 항목", examples: ["$.items[?@.type=='A'].id"] },
        { label: "조건 여러 개", examples: ["$.items[?@.type=='A' && @.on==true].id"] },
        { label: "글자가 들어 있는 항목", examples: ["$.items[?search(@.name,'할인')].id"] },
        { label: "글자 전체가 맞는 항목", examples: ["$.items[?match(@.code,'A[0-9]+')].id"] },
      ],
      cannotTitle: "쓸 수 없는 것",
      cannot: [
        "조건 `[?…]` 안의 `..`, `..` 두 번",
        "`['a','b']`처럼 여러 개 고르기를 두 번, 또는 그 뒤에 `*`·`..`·자르기·조건",
        "`match`·`search`의 정규식 자리에 응답 값(`@.code`)",
        "조건 6겹, 괄호 33겹, 정규식 5개, 1,000자 초과",
      ],
      regex: "정규식이 올바른지는 여기서 확인하지 못합니다. 미리 실행으로 확인하세요.",
    },
    removeVariableAria: (key: string) => `${key} 변수 제거`,
    // ── 시나리오 이름 인라인 편집 (scenario-delete-name-sync R8) ──
    renameAria: "시나리오 이름 편집",
    renameTitle: "이름을 클릭해 바로 수정합니다 (Enter 저장, Esc 취소)",
    renameDisabledTitle: "YAML 파싱 오류를 먼저 해결해야 이름을 편집할 수 있습니다",
    nameInputAria: "시나리오 이름",
    // ── test-run 데이터셋 (R11/R14/R15, ADR-0047) ──
    dsSectionTitle: "데이터셋 (선택)",
    dsSectionAria: "테스트 데이터셋 구성",
    dsPickLabel: "데이터셋",
    dsPickNone: "— 선택 안 함 —",
    dsModeSingle: "특정 행",
    dsModeSeq: "순차 검증",
    dsRowNumLabel: "행 번호",
    dsStartRowLabel: "시작 행",
    dsRowLimitLabel: "행 수 (비움=전체)",
    dsIncompleteRow: "행 번호를 선택하세요 — 미리보기에서 행을 클릭하거나 직접 입력",
    dsIncompleteSeq: "시작 행/행 수 입력이 올바르지 않습니다",
    dsPreviewToggle: "데이터 확인",
    dsMappingAuto: "매핑: 자동 (컬럼명=변수명)",
    dsMappingEdit: "매핑 편집",
    dsMappingAdd: "+ 매핑 추가",
    dsMappingRemoveAria: (i: number) => `매핑 삭제 ${i}`,
    dsMappingColAria: (i: number) => `매핑 컬럼 ${i}`,
    dsMappingVarAria: (i: number) => `매핑 변수 ${i}`,
    dsSummary: (name: string, mode: string) => `${name} · ${mode}`,
    dsBudgetHint: (expected: number, max: number) =>
      `예상 요청 수 ${expected}개가 최대 요청 수 ${max}개를 넘어 일부 행만 실행될 수 있습니다`,
  },
  templates: {
    galleryAria: "시나리오 템플릿 선택",
    galleryTitle: "어떤 시나리오로 시작할까요?",
    galleryHint: "선택 후 아웃라인·YAML에서 자유롭게 고칠 수 있습니다.",
    blankName: "빈 시나리오",
    blankDesc: "아무것도 없는 상태에서 직접 만듭니다.",
    getName: "단순 GET",
    getDesc: "URL 하나에 GET을 보내는 1스텝 헬스체크 — 가장 단순한 부하 테스트.",
    loginName: "로그인 흐름",
    loginDesc: "로그인(POST) → 토큰 값 추출 → 인증 GET. 값 추출과 {{변수}} 사용법 예시.",
    dataName: "데이터 기반",
    dataDesc:
      "CSV 데이터셋의 행을 {{변수}}로 주입하는 폼 전송 — 실행 시 데이터 바인딩과 함께 씁니다.",
  },
  stepTemplates: {
    // ── 진입점 (에디터 헤더, 두 페이지) ──
    saveButton: "템플릿으로 저장",
    insertButton: "템플릿 삽입",
    gateTooltip: "시나리오 문제를 해결해야 템플릿 기능을 쓸 수 있습니다.",
    // ── 저장 다이얼로그 ──
    saveTitle: "스텝 템플릿으로 저장",
    nameLabel: "이름",
    namePlaceholder: "템플릿 이름",
    descriptionLabel: "설명 (선택)",
    stepsLegend: "담을 스텝",
    unnamedStep: (n: number) => `스텝 ${n}`,
    saveAction: "저장",
    saving: "저장 중…",
    overwriteConfirm: (name: string) => `"${name}" 이름의 템플릿이 이미 있습니다. 덮어쓸까요?`,
    overwriteAction: "덮어쓰기",
    cancel: "취소",
    // ── 삽입 모달 ──
    insertTitle: "스텝 템플릿 삽입",
    empty: '저장된 템플릿이 없습니다. 에디터 헤더의 "템플릿으로 저장"으로 만드세요.',
    insertAction: "삽입",
    deleteAction: "삭제",
    deleteConfirm: (name: string) => `템플릿 "${name}"을(를) 삭제할까요?`,
    incompatible: "이 템플릿은 에디터 규칙과 호환되지 않습니다",
    notInserted: "템플릿을 넣지 못했습니다. YAML에 오류가 있는지 확인하세요.",
    stepCount: (n: number) => `스텝 ${n}개`,
    // ── 삽입 시 파라미터화 ──
    paramTitle: "변수 조정 후 삽입",
    paramIntro:
      "이 템플릿의 변수를 대상 시나리오에 맞게 조정할 수 있습니다. 기본값은 모두 그대로 유지입니다.",
    flowSection: "흐름 변수 {{ }}",
    envSection: "환경 변수 ${ }",
    optKeep: "그대로 유지",
    optRename: "다른 이름으로",
    optLiteral: "값으로 교체",
    renamePlaceholder: "새 변수명",
    literalPlaceholder: "리터럴 값",
    renameHintLabel: "대상 시나리오의 기존 변수",
    saveFailed: (msg: string) => `저장 실패: ${msg}`,
    renameAria: (name: string) => `${name} 새 변수명`,
    literalAria: (name: string) => `${name} 리터럴 값`,
    badRename: "변수명에 공백/중괄호/콜론을 쓸 수 없습니다",
    // 템플릿이 이 변수를 JSON 본문에서 숫자·true/false·JSON 값으로 보내는 자리(`{{x:num}}` 등)에 쓸 때.
    badLiteralNum: "숫자로 보내는 자리입니다. 숫자를 넣으세요 (예: 5, 1.5)",
    badLiteralBool: "true/false로 보내는 자리입니다. true 또는 false를 넣으세요",
    badLiteralJson: 'JSON 값으로 보내는 자리입니다. JSON을 넣으세요 (예: {"a": 1}, [1, 2])',
    confirmInsert: "삽입",
    back: "뒤로",
    typeLabel: {
      http: "HTTP",
      loop: "반복",
      if: "조건",
      parallel: "동시 실행",
      mix: "흐름 나누기",
    } as Record<string, string>,
    mixExcluded: "흐름 나누기는 템플릿에 담을 수 없습니다",
    // ── 관리 페이지 ──
    colName: "이름",
    colSteps: "스텝 수",
    colDescription: "설명",
    colUpdated: "수정",
    colActions: "",
    editAction: "편집",
    previewLegend: "스텝 미리보기",
    save: "저장",
    saveProgress: "저장 중…",
    loadFailed: (msg: string) => `불러오기 실패: ${msg}`,
    deleteFailed: (msg: string) => `삭제 실패: ${msg}`,
  },
  report: {
    // 응답 시간 통계 표시(시간 칸 공용 글자)
    stats: {
      capped: "≥\u00a060,000",
      toggleMore: "응답 시간 통계 더 보기",
      toggleLess: "응답 시간 통계 접기",
      allSteps: "모든 스텝",
      colMin: "최소 ms",
      colMean: "평균 ms",
      colMax: "최대 ms",
      colStdev: "표준편차 ms",
      helpMean: "평균 설명",
      helpMax: "최대 설명",
      helpStdev: "표준편차 설명",
      // 스텝 표 아래 안내 — 접힌 표(p 칸만) / 펼친 표(평균·최대·표준편차 칸 포함)
      cappedNoteCollapsed:
        "「≥ 60,000」: 60초를 넘긴 응답이 있습니다. 그런 응답은 60초로 기록되므로 「≥ 60,000」인 값은 실제로 더 클 수 있습니다.",
      cappedNoteExpanded:
        "「≥ 60,000」: 60초를 넘긴 응답이 있습니다. 그런 응답은 60초로 기록되므로 이 스텝의 평균·최대·표준편차는 실제보다 작게 나온 값입니다.",
    },
    // 준비 스텝(VU당 한 번 도는 구간) 리포트 구획
    setup: {
      title: "준비 스텝",
      headline: (steps: number, ready: number, open: boolean) =>
        `준비 스텝 ${steps}개 · ${open ? "슬롯" : "VU"} ${ready}개 준비 완료`,
      warnVu: (n: number) =>
        `VU ${n}개가 준비 스텝에 실패해 본 스텝을 실행하지 않았습니다. 실제 부하는 설정보다 적었습니다.`,
      warnOpen: (n: number) =>
        `슬롯 ${n}개가 준비 스텝에 실패해 run에서 빠졌습니다. 그만큼 보내지 못한 요청이 늘었을 수 있습니다.`,
      interrupted: (n: number, open: boolean) =>
        `${open ? "슬롯" : "VU"} ${n}개는 준비 도중 run이 끝났습니다.`,
      steadyNote: "유지 구간 안에서도 준비가 실행됐을 수 있습니다.",
      // setup-share: 공유 실행(once/per_row)이면 숫자는 슬롯·VU가 아니라 실행 횟수다.
      headlineOnce: (steps: number) =>
        `준비 스텝 ${steps.toLocaleString("en-US")}개 · 한 번 실행해 모두 함께 씀`,
      headlinePerRow: (steps: number, rows: number) =>
        `준비 스텝 ${steps.toLocaleString("en-US")}개 · 데이터 ${rows.toLocaleString("en-US")}행을 한 번씩 실행해 나눠 씀`,
      headlineNotStarted: (steps: number) =>
        `준비 스텝 ${steps.toLocaleString("en-US")}개 · 부하를 시작하지 않음`,
      failedShared: (n: number) =>
        `준비 스텝 실행 ${n.toLocaleString("en-US")}번이 실패해 부하를 시작하지 않았습니다.`,
      interruptedShared: (n: number) =>
        `준비 스텝 실행 ${n.toLocaleString("en-US")}번은 끝나기 전에 run이 멈췄습니다.`,
      summaryLine:
        "요약·판정에는 준비 스텝이 들어 있지 않습니다. 본 스텝은 준비 스텝을 마친 상태에서 측정했습니다.",
      colMax: "최대 ms",
      colStatus: "상태 코드",
      failureKinds: "실패 종류",
      stepsLabel: "준비 스텝 통계",
    },
    // 집계 기준(유지 구간/전체 구간) 전환·기준 줄·표지 (steady-window)
    basis: {
      switchAria: "집계 기준",
      helpLabel: "집계 기준 설명",
      wholeBadgeHelpLabel: "전체 구간 표지 설명",
      steady: "유지 구간",
      whole: "전체 구간",
      lineSteady: (from: string, to: string, secs: number, ramp: number, discard: number) => {
        const parts = [
          ...(ramp > 0 ? [`상승 ${ramp}초`] : []),
          ...(discard > 0 ? [`버림 ${discard}초`] : []),
        ];
        const exclude = parts.length > 0 ? ` · ${parts.join("·")} 제외` : "";
        return `유지 구간 · ${from}–${to} (${secs}초)${exclude}`;
      },
      lineWhole: (ramp: number) => (ramp > 0 ? `전체 구간 · 상승 ${ramp}초 포함` : "전체 구간"),
      partial: (planned: number, got: number) => `일찍 끝남 — 계획 ${planned}초 중 ${got}초`,
      estimated: "시작 시각 추정",
      notReached: "유지 구간에 닿기 전에 끝나 전체 구간만 볼 수 있습니다",
      noCommonWindow:
        "워커 시작 시각 차이가 커서 공통 유지 구간이 없습니다 — 전체 구간만 볼 수 있습니다",
      otherNameWithSample: (name: string, sample: string) => `${name} (${sample})`,
      otherLine: (label: string, rps: string, p95: string | null, errPct: string) =>
        `${label}: 초당 요청 ${rps} · ${p95 === null ? "p95 —" : `p95 ${p95}`} · 오류 ${errPct}`,
      chartLegend: (hasRamp: boolean, hasDiscard: boolean) => {
        const bands =
          hasRamp && hasDiscard
            ? "회색 띠는 상승 구간, 노란 띠는 앞부분 버림 구간입니다. "
            : hasRamp
              ? "회색 띠는 상승 구간입니다. "
              : hasDiscard
                ? "노란 띠는 앞부분 버림 구간입니다. "
                : "";
        return `${bands}점선 사이가 유지 구간입니다.`;
      },
      wholeBadge: "전체 구간",
      wholeBadgeHelp:
        "이 값은 초 단위로 저장되지 않아 유지 구간만 따로 셀 수 없습니다. run 전체 값입니다.",
      rampOnlyLine: (ramp: number) => `상승 ${ramp}초 포함 전체 구간 값`,
      latencyNote:
        "응답 시간은 응답이 끝난 초에 기록됩니다. 상승 끝에 보낸 느린 요청은 유지 구간 첫 초들에 들어갈 수 있어 앞부분 버림으로 뺍니다.",
    },
    // 응답 시간 표본 줄·「실패 포함」 표지 (passed-latency)
    sample: {
      barLabel: "응답 시간 표본",
      passed: "통과한 요청",
      all: "모든 요청 (실패한 요청 포함)",
      passedHint:
        "응답 시간은 통과한 요청만으로 계산했습니다. 실패한 요청은 오류 수에 들어 있습니다.",
      allHint:
        "이 run은 통과한 요청과 실패한 요청의 응답 시간을 따로 기록하지 않았습니다. 응답 시간에 실패한 요청이 들어 있습니다.",
      passedHelp:
        "오류로 세지 않은 요청입니다. 상태 코드 검사가 없는 스텝에서는 4xx·5xx 응답도 통과로 셉니다.",
      passedHelpRule2:
        "오류로 세지 않은 요청입니다. 상태 코드 검사를 적지 않은 스텝은 400 이상 응답을 오류로 셉니다.",
      helpLabel: "응답 시간 표본 설명",
      failed: "실패한 요청",
      allShort: "모든 요청",
      switchAria: "응답 시간 표본 고르기",
      whenPassed: "성공한 요청이 얼마나 빠른지 볼 때 고릅니다. 판정 기준도 이 값으로 판정합니다.",
      lookPassed: "p95·p99가 목표 안인지, 시간대별 그래프가 부하를 올릴 때 함께 올라가는지 봅니다.",
      whenFailed: "요청이 어떻게 실패하는지 볼 때 고릅니다.",
      lookFailed:
        "값이 몇 ms면 서버가 바로 거절한 것이고, 시간 초과 값에 몰려 있으면 서버가 붙잡고 있다가 실패한 것입니다. 스텝별 표에서 어느 요청이 느리게 실패하는지 봅니다.",
      whenAll:
        "서버가 요청을 얼마나 오래 붙잡고 있었는지 볼 때(용량 판단), 또는 이전 run·다른 도구의 숫자와 맞춰 볼 때 고릅니다.",
      lookAll: "평균과 p99를 봅니다. 시간 초과가 섞이면 통과한 요청보다 크게 나옵니다.",
      failedHint: "실패한 요청이 실패할 때까지 걸린 시간입니다.",
      allSelectedHint: "통과한 요청과 실패한 요청을 함께 계산한 응답 시간입니다.",
      switchedNote: (name: string) =>
        `응답 시간 숫자만 ${name} 기준으로 바꿔 보여 줍니다. 판정·인사이트·계단 표는 바뀌지 않습니다. 인쇄·CSV·XLSX는 통과한 요청 기준입니다.`,
      waterfallNote: (chipsLabel: string) =>
        `이 보기의 값은 표본을 따르지 않습니다. 표본별 응답 시간은 「${chipsLabel}」 보기에서 봅니다.`,
      passedHelpLead: "「통과」는 ",
      noFailed: "실패한 요청 없음",
      noFailedMeasured: "실패한 요청은 모두 보내기 전에 실패해 잰 시간이 없음",
      noMeasured: "요청이 모두 보내기 전에 실패해 잰 시간이 없음",
      mixedBadge: "실패 포함",
      mixedTitle: "이 구획의 응답 시간은 실패한 요청도 포함합니다.",
      mixedHelpLabel: "실패 포함 표지 설명",
      noSample: "통과한 요청 없음",
      stairP99Help: "통과한 요청의 p99입니다.",
      stairP99HelpLabel: "p99 표본 설명",
    },
    // 계단 시험 결과 섹션 (stage-saturation-table) — 보간 인자는 이미 형식화된 문자열.
    // 머리말·사유 문구는 crates/controller/src/export.rs `stair_headline_text`와 같은 뜻(이중 소스).
    stair: {
      title: "계단 결과",
      headlineSaturated: (t: string, last: string) =>
        `포화 계단 ${t} iter/s · 마지막 정상 ${last} iter/s`,
      headlineSaturatedNoLast: (t: string) =>
        `포화 계단 ${t} iter/s · 정상 계단 없음 — 첫 계단부터 실패`,
      firstFailHint:
        "첫 계단만 일시적으로 튀었을 수 있습니다 — 앞부분 버림을 늘려 다시 실행해 보세요",
      headlineUnconfirmed: (t: string, last: string) =>
        `포화 의심 ${t} iter/s — 확인할 다음 계단 전에 run이 끝남 · 마지막 정상 ${last} iter/s`,
      headlineUnconfirmedNoLast: (t: string) =>
        `포화 의심 ${t} iter/s — 확인할 다음 계단 전에 run이 끝남 · 정상 계단 없음`,
      headlineAllOk: (t: string) => `${t} iter/s까지 정상 (포화 못 찾음 — 더 높은 목표로 다시)`,
      headlineOkThenUnmeasured: (t: string) => `${t} iter/s까지 정상 · 이후 계단은 측정 안 됨`,
      headlineNoData: "판정할 수 없음 — 측정이 끝난 계단이 없습니다",
      // 즉시 정지로 좁힌 한계 구간 — 내보내기(export.rs)와 같은 글자(stairExportParity 테스트가 잠근다)
      limitConfirmed: (u: string, above: string) =>
        `포화 계단 ${u} iter/s · 마지막 정상 ${above} iter/s — 한계는 ${above}~${u} iter/s 사이`,
      limitConfirmedNoLast: (u: string) =>
        `포화 계단 ${u} iter/s · 정상 계단 없음 — 한계는 ${u} iter/s보다 아래`,
      limitSuspect: (u: string, above: string) =>
        `포화 의심 — 한계는 ${above}~${u} iter/s 사이 · 마지막 정상 ${above} iter/s`,
      limitSuspectNoLast: (u: string) =>
        `포화 의심 — 한계는 ${u} iter/s보다 아래 · 정상으로 확인된 계단 없음`,
      limitSecondConfirmed: (d: string, ramp: boolean) =>
        `다음 계단(${d} iter/s)${ramp ? "으로 올리는 중" : "에서"} 정지 기준을 넘어 포화로 확정했습니다.`,
      limitSecondContinued: (k: string, d: string, next: boolean, ramp: boolean) =>
        `${k} iter/s 계단이 실패한 뒤 ${d} iter/s 계단${ramp ? "으로 올리는 중" : "에서"} 자동 정지했습니다. ${next ? "두 번 따로 무너진 것인지 알 수 없어" : "사이의 계단을 재지 못해"} 포화로 확정하지 않았습니다.`,
      limitSecondCollapsed: (d: string, ramp: boolean) =>
        `${d} iter/s 계단${ramp ? "으로 올리는 중" : "에서"} 무너져 자동 정지했습니다.`,
      limitSecondAlone: "이 계단 하나만으로는 포화로 확정하지 않습니다.",
      limitSecondAfterSlot: (k: string) =>
        `앞의 ${k} iter/s 계단은 지연·오류가 정상인데 다 보내지 못해, 포화로 확정하는 근거로 쓰지 않았습니다.`,
      knee: (k: string, x: string) =>
        `지연 상승 시작 ≈ ${k} iter/s (p99가 아래 계단의 ${x}배 — 판정 기준 안이지만 참고)`,
      kneeNoRatio: (k: string) => `지연 상승 시작 ≈ ${k} iter/s (판정 기준 안이지만 참고)`,
      spikes: (n: number, list: string) => `튄 계단 ${n}개(${list} iter/s) 넘김`,
      droppedExplained: (n: string) =>
        `부하기가 못 보낸 요청 ${n}개는 모두 지연·오류로 무너진 계단에서 발생 — 시스템 포화로 판정에 반영됨`,
      slotLimited: (list: string, m: string) =>
        `계단 ${list} iter/s은(는) 지연·오류는 정상인데 요청을 다 못 보냄 — 동시 실행 한도(max_in_flight = ${m})가 부족할 수 있어 시스템 한계로 단정할 수 없음. 한도를 늘려 다시 실행하세요`,
      slotLimitedNoCap: (list: string) =>
        `계단 ${list} iter/s은(는) 지연·오류는 정상인데 요청을 다 못 보냄 — 동시 실행 한도(max_in_flight)가 부족할 수 있어 시스템 한계로 단정할 수 없음. 한도를 늘려 다시 실행하세요`,
      noteT0:
        "ⓘ 부하기 일부가 예전 버전이라 계단 시작 시각을 첫 데이터로 추정했습니다(±1초). 측정 구간 경계가 조금 어긋날 수 있습니다.",
      noteOpenLoopUnknown:
        "ⓘ 예전 버전 부하기라 계단별 달성·dropped를 모릅니다 — 판정은 지연·오류로만 했습니다.",
      chart: {
        curveLabel: "계단 곡선 차트",
        bandLabel: "1초 계단 띠 차트",
        curveTitle: "계단 곡선",
        bandTitle: "1초 계단 띠",
        legendP99: "p99",
        legendP50: "p50",
        legendKnee: "지연 상승 시작",
        legendAfter: "포화 이후",
        legendSuspectAfter: "포화 의심 이후",
        labelSpike: "튐",
        labelSaturated: "포화",
        labelUnconfirmed: "확인 못 함",
        labelKnee: "↑시작",
        legendStatesLabel: "점 색 범례",
        axisTarget: "목표 (iter/s)",
        axisMs: "지연 (ms, 로그)",
        achievedRow: "달성률",
        achievedHint: "달성/목표 — 95% 미만은 빨강",
        legendTarget: "목표",
        legendLaunched: "실제 시작",
        legendP99Right: "p99 (오른쪽 축)",
        legendBandRamp: "상승·버림 구간",
        legendBandMeasure: "측정 구간",
        axisSeconds: "경과 (초)",
        axisRps: "시작 (iter/s)",
        axisP99: "p99 (ms, 로그)",
      },
      configLine: (ramp: number, hold: number, discard: number) =>
        `계단마다 상승 ${ramp}초 · 유지 ${hold}초(앞 ${discard}초 버림)`,
      steepest: (from: string, to: string, perSec: string) =>
        `가장 가파른 상승 ${from} → ${to} iter/s (초당 +${perSec})`,
      markLastOk: "▲ 마지막 정상",
      markSatStart: "▼ 여기부터 포화",
      markSuspectStart: "▼ 포화 의심 시작",
      tableLabel: "계단 표",
      tinyErrorRate: "<0.1%",
      cols: {
        index: "#",
        target: "목표(iter/s)",
        achieved: "달성(iter/s)",
        throughput: "처리량(req/s)",
        p50: "p50",
        p95: "p95",
        p99: "p99",
        errorRate: "오류율",
        dropped: "dropped",
        window: "측정 구간",
        connections: "새 연결",
        state: "판정",
      },
      states: {
        ok: "정상",
        spike: "튄 계단",
        saturated: "포화",
        unconfirmed: "확인 못 한 실패",
        after: "포화 이후",
        not_measured: "측정 안 됨",
        emergency_stopped: "즉시 정지",
        partial: "일부 실행",
        skipped: "실행 안 함",
      },
      reasonAchieved: (pct: string) => `달성 ${pct}`,
      reasonDropped: (n: string) => `dropped ${n}`,
      reasonErrors: (pct: string) => `오류 ${pct}`,
      reasonP99Relative: (x: string) => `p99 ${x}×`,
      reasonP99Fast: "p99 5 ms 이상",
      reasonP99Cap: "p99 상한 초과",
      reasonSlotLimited: "슬롯 부족 의심",
      // 자동 정지 줄·행 문구 — 내보내기(export.rs)와 같은 글자(stairExportParity 테스트가 잠근다)
      stopLabel: (n: number, target?: number) =>
        target == null ? `${n}계단` : `${n}계단(${target} iter/s)`,
      stopSaturationHead: (label: string) => `${label} 판정 뒤 자동 정지`,
      stopEmergencyHead: (label: string, phase: string) => `${label} ${phase} 중 즉시 정지`,
      stopPhaseName: { ramp: "상승", discard: "버림", measure: "측정" },
      stopTwoFailsReason: (list: string) => `${list}계단 연속 실패`,
      stopFirstFailReason: (list: string) => `${list}계단 실패, 첫 실패에서 정지(포화 확인 못 함)`,
      stopSlotLimitedSuffix: " (슬롯 부족 의심 — 부하기 한계일 수 있음)",
      stopErrorRate: (r: string) => `오류율 ${r}`,
      stopP99: (ms: string) => `p99 ${ms} ms`,
      stopConsecutive: (n: number) => `${n}초 연속`,
      stopLastOk: (label: string) => `마지막 정상 ${label}`,
      stopLastOkTarget: (target: number) => `마지막 정상 ${target} iter/s`,
      stopNoOk: "정상 계단 없음",
      stopPartialClause: (n: number, where: string) => `${n}계단 ${where} 멈춤`,
      stopPartialRamp: (s: number) => `상승 ${s}초 진입 후`,
      stopPartialDiscard: (s: number) => `시작 ${s}초 뒤(버림 중)`,
      stopPartialMeasure: (s: number) => `시작 ${s}초 뒤(측정 중)`,
      stopSkippedOne: (n: number) => `${n}계단 실행 안 함`,
      stopSkippedRange: (a: number, b: number) => `${a}–${b}계단 실행 안 함`,
      stopSuspendedLine: (secs: number) =>
        `자동 정지 감시가 ${secs}초 보류됐습니다(부하기 등록·데이터 지연) — 그동안 즉시 정지는 동작하지 않았습니다`,
      rowEmergency: "즉시 정지",
      rowSkipped: "실행 안 함",
      rowPartial: "일부 실행",
      rowPartialRamp: (where: string) => `일부 실행 — ${where} 정지`,
      rowPartialBand: (where: string) => `일부 실행 — 계단 ${where} 정지`,
      discardWarning: (i: number, r: string, d: number) =>
        `⚠ 계단 ${i}: 측정 구간 첫 10초 p99가 나머지의 ${r}배 — 앞부분 버림(${d}초)이 짧았을 수 있습니다.`,
      unitsNote:
        "단위: iter/s·req/s·ms. 측정 구간은 경계의 부분 초를 뺀 실제 구간입니다. 운영 환경 실사용자 트래픽은 handicap이 모릅니다.",
    },
    // 조건 반복 리포트 표시 (loop-while-report) — 보간 인자는 이미 형식화된 문자열
    loopExit: {
      badge: "재시도 포함",
      splitFinal: "반복을 끝낸 응답",
      splitRetry: "재시도로 이어진 응답",
      splitHelpLabel: (name: string) => `「${name}」 나뉜 응답 시간 설명`,
      splitHelpFinal: "반복을 끝낸 응답 = 조건이 풀려 반복이 끝난 회차에서 받은 응답.",
      splitHelpRetry:
        "재시도로 이어진 응답 = 그 밖의 회차에서 받은 응답. 최대 횟수에 걸려 중단된 회차와 run 종료·중지·오류로 끊긴 회차도 여기에 들어갑니다.",
      splitBarLine: (
        label: string,
        count: string,
        errors: string,
        p50: string,
        p95: string,
        p99: string,
      ) => `${label} · ${count}건 · 에러 ${errors} · p50 ${p50} · p95 ${p95} · p99 ${p99} ms`,
      summaryLabel: "조건 반복 풀이",
      summaryLine: (
        name: string,
        entered: string,
        retries: string,
        pct: string,
        exhausted: string,
      ) =>
        `조건 반복 「${name}」 — 진입 ${entered} · 재시도 ${retries} (본문 실행의 ${pct}) · 중단 ${exhausted}`,
      summaryTruncated: (n: string) => ` · 마치지 못함 ${n}`,
      summaryHelpLabel: "조건 반복 풀이 도움말",
      summaryHelpEntered: "진입 = 이 조건 반복에 들어간 횟수.",
      summaryHelpRetries: "재시도 = 2번째 이후 본문 실행을 시작한 횟수.",
      summaryHelpExhausted:
        "중단 = 최대 횟수까지 조건이 풀리지 않아 이번 시나리오 반복을 끝낸 횟수.",
      summaryHelpTruncated:
        "마치지 못함 = run이 끝나거나 중지되어, 오류로, 또는 앞 스텝 값이 없어 요청을 보내지 못해 조건 반복 도중에 끊긴 횟수.",
      panelTitle: "조건 반복",
      panelLabel: "조건 반복 회차 분포",
      panelHeading: (name: string, entered: string) =>
        `「${name}」 — 진입 ${entered}회가 몇 번째 시도에서 끝났나`,
      rowNth: (n: number) => `${n}번째`,
      rowOver: "21번째 이후",
      rowExhausted: "중단",
      rowTruncated: "마치지 못함",
      rowValue: (count: string, pct: string) => `${count} · ${pct}`,
      kindFirst: "재시도 없이 끝남",
      kindRetried: "재시도 후 끝남",
      exhaustedNote: (n: string) => `최대 ${n}번까지 조건이 풀리지 않아 이번 반복을 끝냄`,
      exhaustedNoteNoMax: "최대 횟수까지 조건이 풀리지 않아 이번 반복을 끝냄",
      truncatedNote:
        "run이 끝나거나 중지되어, 오류로, 또는 앞 스텝 값이 없어 요청을 보내지 못해 조건 반복 도중에 끊김",
      legendFirst: "1번째 = 재시도 없이 끝남",
      legendRetried: "2번째 이후 = 재시도 후 끝남",
      barLabel: (row: string, kind: string, count: string, pct: string) =>
        kind === "" ? `${row}, ${count}건, ${pct}` : `${row}, ${kind}, ${count}건, ${pct}`,
      noticeLabel: "조건 반복 해석 주의",
      noticeHeadRetry: "해석 주의 · 조건 반복의 재시도가 섞여 있습니다",
      noticeHeadExhausted: "해석 주의 · 최대 횟수에서 중단된 조건 반복이 있습니다",
      noticeRetryLine: (name: string, passes: string, retries: string, pct: string) =>
        `「${name}」: 본문 실행 ${passes}회 중 ${retries}회(${pct})가 재시도`,
      noticeExhaustedSuffix: (n: string) => ` · 최대 횟수에 걸려 중단된 반복 ${n}건`,
      noticeExhaustedOnly: (name: string, n: string) =>
        `「${name}」: 최대 횟수에 걸려 중단된 반복 ${n}건`,
      noticeMore: (n: string) => `외 ${n}개 조건 반복`,
      noticeTail: "해당 스텝과 전체 응답 시간·초당 요청 수에는 재시도 응답이 포함돼 있습니다.",
    },
    // §7.0 리포트 공통 UI 표면 (R2: 도메인 라벨은 여기)
    // ── 섹션 제목/aria-label ──
    summaryLabel: "리포트 요약",
    summaryTitle: "요약",
    statusCodesTitle: "상태 코드",
    statusDistributionLabel: "상태 코드 분포",
    errorKinds: {
      title: "Transport 실패 분류",
      headerKind: "종류",
      headerCount: "건수",
      headerShare: "비율",
      labels: {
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
        body_check: "본문 검사 실패",
        connection_aborted: "연결 중단(abort)",
        network_unreachable: "네트워크 도달 불가",
        permission_denied: "연결 차단됨(권한)",
        too_many_open_files: "테스터 파일 핸들 부족",
        canceled: "요청 취소됨(연결 닫힘)",
        other: "기타",
      } as Record<string, string>,
      otherOs: (n: string) => `기타 (운영체제 오류 ${n})`,
    },
    failureKinds: {
      listLabel: (step: string) => `${step} 실패 종류`,
      unrecorded:
        "이 run에는 스텝별 실패 종류 기록이 없습니다 — 실패 종류를 기록하기 전 버전에서 돌린 run이거나, 옛 버전 부하기가 섞였거나, 받을 때 앞뒤가 맞지 않는 기록을 뺀 경우입니다. 오류 수는 그대로 맞습니다.",
    },
    failureFields: {
      summaryHead: (n: number) => `실패 응답 코드 ${n.toLocaleString("en-US")}가지`,
      more: (n: number) => `외 ${n.toLocaleString("en-US")}가지`,
      unextractedShort: "값을 뽑지 못함",
      otherShort: "그 밖의 값",
      sep: " · ",
      listLabel: (step: string) => `${step} 실패 응답 코드`,
      codePathLabel: "코드 칸 ",
      messagePathLabel: " · 메시지 칸 ",
      limits: (k: number, l: number) =>
        ` · 이 run의 상한: 값 ${k.toLocaleString("en-US")}가지 · 값 길이 ${l.toLocaleString("en-US")}자`,
      colCode: "코드",
      colCount: "건수",
      colMessage: "메시지",
      same: "모두 같음",
      varies: "여러 가지",
      firstReceived: "처음 받은 것:",
      noMessage: "메시지 없음",
      firstNoMessage: "처음 받은 것: 메시지 없음",
      firstUnrecorded: "처음 받은 것: 기록 못 함(메시지 상한)",
      unknown: "알 수 없음(메시지 상한)",
      unknownHelp: (k: number) =>
        `부하기마다 기억할 수 있는 메시지 종류(${k.toLocaleString("en-US")}가지)가 차서 이 코드의 메시지를 모두 기록하지 못했습니다.`,
      truncated: (l: number) => `앞 ${l.toLocaleString("en-US")}자`,
      showAll: (n: number) => `모두 보기 (${n.toLocaleString("en-US")}가지)`,
      showFirst: "처음 10줄만 보기",
      showFull: "전체 보기",
      showLess: "줄이기",
      branchNoBody: "값을 뽑지 못함 — 본문 없음",
      branchNoBodyNote: "(보내기·본문 읽기 실패, 보내지 않음)",
      branchNotJson: "값을 뽑지 못함 — JSON 아님",
      branchMissing: "값을 뽑지 못함 — 칸 없음",
      branchNotScalar: "값을 뽑지 못함 — 객체·배열·null",
      otherNote: (k: number) => `(종류 상한 ${k.toLocaleString("en-US")}가지를 넘음)`,
      otherHelp: (k: number) =>
        `「그 밖의 값」: 부하기마다 먼저 나온 ${k.toLocaleString("en-US")}가지만 기억하고 그 뒤 새 값은 여기에 셉니다. 여러 부하기를 합친 뒤에는 건수 많은 ${k.toLocaleString("en-US")}가지만 보이고 나머지도 여기에 더합니다.`,
      otherHint: (n: number) =>
        `그 밖의 값이 ${n.toLocaleString("en-US")}건입니다. 코드 칸이 시각·ID처럼 매번 다른 값을 가리키고 있지 않은지 확인하세요.`,
      unrecorded:
        "실패 응답 코드 — 기록 없음: 이 스텝의 1초 기록 일부가 없거나 맞지 않아 코드별 건수를 보이지 않습니다(옛 버전 부하기가 섞였거나 받을 때 맞지 않는 기록을 뺀 경우). 오류 수는 그대로 맞습니다.",
    },
    latencyTitle: "지연",
    latencyHistogramLabel: "지연 분포",
    latencyDistTitle: "지연 분포",
    latencyPercentileCurveLabel: "지연 분위 곡선",
    pageLoadLatencyLabel: "페이지 로드 지연",
    pageLoadLatencyTitle: "페이지 로드 지연",
    perStepStatsLabel: "스텝별 통계",
    stepsHeading: "스텝",
    // ── 연결 비용 (transaction breakdown) ──
    connectionLabel: "연결 비용",
    connectionReuse: "연결 재사용률",
    connectionsOpened: "새로 연 연결",
    connectionUnitCount: "개",
    connectionDns: "DNS 조회",
    connectionConnect: "connect (TCP+TLS)",
    connectionPercentiles: (p50: number, p95: number) => `p50 ${p50}ms · p95 ${p95}ms`,
    connectionBeginner: (opened: number) =>
      `요청을 ${opened.toLocaleString("ko-KR")}개 연결로 처리했어요. 재사용률이 높을수록 연결 오버헤드가 줄어 좋습니다.`,
    connectionBeginnerPerIteration: (opened: number | null, partial: boolean) => {
      const tail = "반복마다 새로 연결하도록 고른 run이라 재사용률은 낮게 나오는 것이 정상입니다.";
      if (opened === null) return tail;
      const lead = partial ? "받은 보고까지" : "run 동안";
      return `${lead} 연결 ${opened.toLocaleString("ko-KR")}개를 새로 맺었습니다. ${tail}`;
    },
    connectionReuseHelpPerIteration:
      "한 반복 안의 요청끼리만 연결을 다시 씁니다. 반복이 바뀌면 새로 맺으므로, 스텝이 하나면 0%에 가깝습니다.",
    connectionHelp:
      "DNS·TCP·TLS는 연결을 새로 맺을 때만 듭니다. keep-alive로 연결을 재사용하면 그 다음 요청들은 이 비용이 0이라, 요청당 평균이 아니라 연결 단위로 모아서 보여줍니다.",
    connectionOpenedHelp:
      "재사용률은 본 스텝 요청 기준이고, 새로 연 연결에는 준비 스텝과 배경에서 맺은 연결도 들어 있습니다.",
    connectionReuseHelp:
      "재사용률이 낮으면(90% 미만) keep-alive가 꺼졌거나 서버가 연결을 끊는 것일 수 있어요.",
    connectionDnsHelp: "DNS 조회가 느리면 리졸버나 네임서버가 느린 것입니다.",
    // ── 스텝별 단계 분해 (wait/download) ──
    phaseWait: "대기(서버)",
    phaseDownload: "다운로드",
    phaseWaitHelp:
      "대기 = 요청을 보내고 첫 바이트가 올 때까지 = 거의 서버 처리 시간. 대기가 길면 서버가 느린 것이니 에러율·상태 코드 분포를 함께 보세요.",
    phaseCaveat: (basis: "header" | "body") =>
      basis === "body"
        ? "응답 시간(본문까지) = 요청~본문 끝이라 다운로드를 포함합니다. 다운로드 = 본문 수신. 퍼센타일은 더할 수 없습니다."
        : "응답 시간(헤더까지) = 요청~헤더, 다운로드 = 본문 수신. 합 ≠ 전체(퍼센타일 비가산).",
    phaseViewWaterfall: "막대",
    phaseViewChips: "칩",
    phaseViewToggleLabel: "스텝 분해 보기 방식",
    branchDecisionsLabel: "분기 결정",
    branchDecisionsTitle: "분기 결정",
    scenarioSnapshotLabel: "시나리오 스냅샷",
    scenarioSnapshotButton: "시나리오 YAML (실행 당시 스냅샷)",
    reportTitle: "리포트",
    // ── 적용 타임아웃 한 줄 (US3) ──
    appliedTimeoutsLead: "적용 타임아웃",
    appliedTimeoutsHttp: (n: number) => `요청 ${n}s`,
    appliedTimeoutsHttpDefault: (n: number) => `요청 ${n}s (기본값)`,
    appliedTimeoutsConnect: (n: number) => `연결 ${n}s`,
    appliedTimeoutsStepOverride: "일부 스텝은 자체 타임아웃 사용",
    downloadMenu: "내려받기",
    downloadHelpAria: "파일 형식 설명",
    downloadInsightsCsv: "인사이트 CSV",
    downloadStairsCsv: "계단 표 CSV",
    downloadHelp: {
      json: "원시 전체 데이터 — 프로그램·재분석용",
      csv: "표 형식 요약 — 엑셀·구글시트로 열기",
      xlsx: "엑셀 통합문서 — 서식 포함",
      insights: "자동 분석 결과만 표로",
      stairs: "계단별 판정 표(계단 run 전용)",
    },
    // ── 빈 상태 ──
    noStatusData: "상태 코드 데이터가 없습니다.",
    noLatencyData: "지연 데이터가 없습니다.",
    // ── 시계열 차트 제목 (ReportView에서 title=로 전달) ──
    timeSeriesRequests: "초당 요청 수 (RPS)",
    timeSeriesP95: "p95 응답 시간 (ms)",
    timeSeriesErrors: "초당 에러",
    // ── 「스텝별로 보기」 작은 평균 그래프 격자 (④a) ──
    stepLatency: {
      toggle: STEP_LATENCY_TOGGLE,
      hint: (yMax: string) =>
        `스텝마다 평균 응답 시간입니다. 모든 그래프가 같은 세로 눈금(0–${yMax} ms)이라 높이로 서로 비교할 수 있습니다. 순서는 스텝 표와 같습니다.`,
      hintCapped: "60초를 넘긴 응답이 있는 초의 평균은 실제보다 작게 나온 값입니다.",
      mean: (v: string) => `평균 ${v}`,
      noData: "응답 시간 없음",
      viewGrid: "작은 그래프",
    },
    // ── 응답 시간 그래프 (평균·p95 두 선, ④a) ──
    latencyChart: {
      title: "응답 시간 (ms)",
      mean: "평균",
      p95: "p95",
      hint: "모든 스텝의 요청을 초마다 합쳐 낸 값입니다.",
      hintCapped: "60초를 넘긴 응답이 있는 초의 평균은 실제보다 작게 나온 값입니다(툴팁에 「≥」).",
      cappedValue: "≥ 60,000 ms",
    },
    // ── 시계열 aria-label (보간) ──
    timeSeriesAria: (title: string) => `시계열 — ${title}`,
    // ── 표 헤더 (run 목록 열) ──
    colStatus: "상태",
    colVus: "VU",
    vusCurvePeak: (n: number) => `최대 ${n} (곡선)`,
    vusOpenHint: "VU 해당 없음 — 열린 루프(도착률·슬롯 기반)",
    colDuration: "실행 시간",
    colCreated: "생성 시각",
    colName: "이름",
    colSecond: "초",
    colStatusCodes: "상태 코드",
    // ── 토글 루프/분기 분해 aria ──
    toggleLoopBreakdown: (name: string) => `${name} 루프 분해 표시 전환`,
    toggleBranchBreakdown: (name: string) => `${name} 분기 분해 표시 전환`,
    // ── InsightPanel 섹션 aria ──
    insightsLabel: "인사이트",
    insightsTitle: "핵심 인사이트",
    insightActionsToggle: "조치 안내 보기",
    // ko.insight* 접두는 이미 셋(insightCompare/insightLabels/insightActions)이라
    // 느린-스텝 문구는 새 네임스페이스 대신 여기(ko.report)에 둔다.
    slowestStep: (name: string, ms: string, gap: string, ratio: string | null) =>
      ratio === null
        ? `스텝 ${name}이(가) p95 ${ms}ms — 2위 스텝보다 ${gap}ms 느립니다`
        : `스텝 ${name}이(가) p95 ${ms}ms — 2위 스텝보다 ${gap}ms 느립니다(${ratio}배)`,
    // E2 인사이트 본문. 숫자는 호출부에서 en-US toLocaleString으로 고정.
    midrunOnset: (sec: string, count: string, with5xx: boolean) =>
      `약 ${sec}초 지점까지는 정상이었는데, 그 뒤로 실패가 급증했어요` +
      `(${count}건${with5xx ? ", 5xx 동반" : ""})`,
    loadgenPortExhaustion: (count: string) =>
      `부하 발생기 머신의 포트가 부족했어요 (${count}건) — 이 run의 측정치가 오염됐을 수 있어요`,
    // ── VerdictPanel 섹션 aria + 표 헤더 ──
    verdictSectionLabel: "SLO 판정",
    verdictMetric: "지표",
    verdictThreshold: "기준",
    verdictActual: "실측값",
    verdictResult: "결과",
    verdictMetricMean: "평균 응답 시간",
    verdictMetricMax: "최대 응답 시간",
    verdictCappedNote:
      "60초를 넘긴 응답이 있습니다. 그런 응답은 60초로 기록되므로 「≥」가 붙은 실측은 실제보다 작게 나온 값이고, 상한 기준은 실패로 판정합니다.",
    // ── TestRunPanel 헤더 제목 ──
    requestHeadersTitle: "요청 헤더",
    responseHeadersTitle: "응답 헤더",
    // §7.1 쉬운 요약 — 매개변수 문구는 함수 상수(spec §2.1). 숫자는 호출부에서
    // en-US toLocaleString으로 고정(천단위 콤마 결정성 — InsightPanel 전례).
    headlineClosed: (p: {
      duration: string;
      vus: number;
      count: string;
      latency: string;
      errPct: string;
    }) =>
      `${p.duration} 동안 동시 사용자 ${p.vus}명이 ${p.count}회 요청 — ${p.latency}, 에러 ${p.errPct}`,
    headlineOpenFixed: (p: {
      duration: string;
      targetRps: number;
      count: string;
      latency: string;
      errPct: string;
    }) =>
      `${p.duration} 동안 목표 도착률 초당 ${p.targetRps}회로 ${p.count}회 요청 — ${p.latency}, 에러 ${p.errPct}`,
    headlineRequestMix: (p: { duration: string; count: string; latency: string; errPct: string }) =>
      `${p.duration} 동안 요청별 목표로 ${p.count}회 요청 — ${p.latency}, 에러 ${p.errPct}`,
    headlineStairTotals: (p: { duration: string; count: string; errPct: string }) =>
      `전체 ${p.duration} 동안 ${p.count}회 요청 · 에러 ${p.errPct}`,
    headlineOpenCurve: (p: { duration: string; count: string; latency: string; errPct: string }) =>
      `${p.duration} 동안 단계별 도착률 곡선으로 ${p.count}회 요청 — ${p.latency}, 에러 ${p.errPct}`,
    headlineClosedCurve: (p: {
      duration: string;
      count: string;
      latency: string;
      errPct: string;
    }) =>
      `${p.duration} 동안 단계별 VU 곡선으로 ${p.count}회 요청 — ${p.latency}, 에러 ${p.errPct}`,
    headlineLatency: (p95: string | null) =>
      p95 === null ? "통과한 요청 없음" : `95%가 ${p95} 안에 응답`,
    headlineLatencyFailed: (p95: string) => `실패한 요청의 95%가 ${p95} 안에 실패`,
    headlineLatencyAll: (p95: string) => `모든 요청의 95%가 ${p95} 안에 끝남`,
    headlineLatencyCapped: "5% 이상이 60초를 넘겨 응답",
    headlineLatencyFailedCapped: "실패한 요청의 5% 이상이 60초를 넘겨 실패",
    headlineLatencyAllCapped: "모든 요청의 5% 이상이 60초를 넘김",
    headlineNoRequests: "요청이 기록되지 않았습니다 — 시나리오 URL과 워커 상태를 확인하세요.",
    headlineSetupFailed:
      "준비 스텝이 실패해서 본 스텝을 실행하지 못했습니다 — 아래 「준비 스텝」에서 원인을 확인하세요.",
    headlineSetupInterrupted:
      "준비 스텝이 끝나기 전에 실행이 끝나서 본 스텝을 실행하지 못했습니다.",
    headlineSetupOnly: "본 스텝이 없어서 준비 스텝만 실행했습니다.",
    // A11: SLO 수치 통과이더라도 시험 유효성이 limited/suspect일 때 emerald 강조 금지용 병기
    headlineSloPassLimited: "SLO 수치는 통과 · 시험 해석은 제한적",
    headlineSloPassSuspect: "SLO 수치는 통과 · 시험 해석 주의",
    headlineAria: "쉬운 요약",
    verdictPass: "합격",
    verdictFail: "불합격",
    headlineNotJudged: "판정하지 않음 — 요청이 없어 판정할 값이 없습니다",
    headlineNotJudgedAborted: "판정하지 않음 — 측정이 중단되어 기준 판정은 하지 않았습니다",
    headlineNotJudgedFailed: "판정하지 않음 — 측정이 실패해 기준 판정은 하지 않았습니다",
    headlineNotEvaluable: "판정하지 않음 — 기준은 있었지만 평가할 데이터가 부족했습니다",
    sloHint: "합격 기준(SLO)을 설정하면 다음 실행부터 합격/불합격을 자동 판정합니다.",
    failReasonTitle: "미달 기준",
    // §7.2 결과 표면 라벨 (Summary 카드 + 표 헤더 3종)
    cardTotalRequests: "총 요청",
    cardErrors: "에러",
    cardAvgRps: "평균 RPS",
    cardDuration: "측정 시간",
    cardMean: "평균",
    cardTargetRps: "목표 도착률",
    cardTargetRatePeak: "목표 도착률(피크)",
    cardAchievedRate: "달성 도착률",
    cardAchievedRateHelp:
      "실제로 시작된 초당 반복 수입니다. 드롭(유실)이 있으면 목표보다 낮아집니다.",
    cardSentRatio: "보낸 비율",
    cardSentRatioHelp:
      "보내려던 반복 중 실제로 시작된 비율입니다. 나머지는 동시 실행 수가 다 차서 보내지 못했습니다.",
    cardSentRatioNote: "보내려던 반복 중 시작된 비율",
    cardDropped: "드롭",
    colStep: "스텝",
    colMethod: "메서드",
    colRequests: "요청 수",
    colErrors: "에러",
    colCount: "횟수",
    colParallelNode: "동시 실행 노드 / 분기",
    colIfNode: "조건(if) 노드",
    colDecisions: "분기 결정 수",
    colBranch: "분기",
    colDecisionsInner: "결정 수",
    activeVuTitle: "활성 VU (시간별)",
    activeVuDesired: "목표",
    activeVuActual: "실제",
    activeVuViewTotal: "합계",
    activeVuViewByWorker: "워커별",
    activeVuViewToggleLabel: "VU 곡선 보기 방식",
    activeVuWorkerLabel: (n: number) => `워커 ${n}`,
    activeVuFanout: (n: number) => `${n}개 워커로 분산 실행`,
    selectRunAria: (id: string) => `실행 ${id} 선택`,
    verdictSloTitle: "SLO",
    colMaxMs: "최대 ms",
    colWorker: "워커",
    colErrorRate: "오류율",
    workerBreakdownLabel: "워커별 분해",
    workerBreakdownTitle: (n: number) => `워커별 분해 (${n}개 워커)`,
    workerLabel: (n: number) => `워커 ${n}`,
  },
  // A11 시험 유효성 (status/SLO와 직교). 배지·배너 문구.
  validity: {
    bannerAria: "시험 유효성",
    title: "시험 유효성",
    level: {
      ok: "해석 가능",
      limited: "제한적 해석",
      suspect: "해석 주의",
    },
    reason: {
      zero_requests: "요청이 한 건도 기록되지 않았습니다",
      // pct/count는 호출부에서 표시 문자열로 포맷(floorPct·toLocaleString) 후 전달
      transport_heavy: (pct: string, count: string) =>
        `전송 실패(연결 단계)가 전체의 ${pct}% (${count}건)입니다 — 대상 서버 한계로 읽지 마세요`,
      silent_http_errors: "HTTP 오류 상태코드가 있으나 엔진 에러 수는 0입니다(응답 검증 부재 가능)",
      no_response_validation:
        "응답 검증(status assert)과 SLO 기준이 없어 성공·실패를 확정할 수 없습니다",
      no_response_validation_rule2:
        "상태 코드 검사와 판정 기준이 없어 성공·실패를 확정할 수 없습니다",
      status_unchecked_errors: (name: string, count: string) =>
        `상태 코드를 보지 않는 스텝 「${name}」이 4xx·5xx 응답 ${count}건을 받았습니다. 상태 코드로는 오류로 세지 않았습니다`,
      load_not_delivered: "목표한 부하를 다 걸지 못했습니다(도착 실패/드롭)",
      setup_failed: "준비 스텝 실패로 부하가 설정보다 적었습니다",
      setup_failed_shared: "준비 스텝에 실패해 부하를 시작하지 않았습니다",
      loadgen_port_exhaustion: (count: string) =>
        `부하 발생기 머신의 포트가 부족했습니다 (${count}건) — 대상 서버(SUT) 문제가 아니며 이 run의 수치는 오염됐습니다`,
    },
  },
  // 결과 해석 — can_claim + cannot_claim 코드 맵 (spec §5.1). ValidityBanner의 접이식 상세.
  narrative: {
    title: "결과 해석",
    canHeading: "이 결과로 확인된 것",
    cannotHeading: "이 결과만으로 판단할 수 없는 것",
    can: {
      client_reachability_issue: "클라이언트 도달·연결 문제(대상 서버 한계가 아님)가 있습니다",
      http_error_statuses_seen: "HTTP 오류 상태코드가 관측되었습니다",
      throughput_measured: "처리량(요청 수·RPS)은 측정되었습니다",
      delivery_interrupted_by_stall:
        "서버 응답이 가끔 멈춘 동안 부하를 다 보내지 못했습니다(슬롯 설정이 부족해서는 아닙니다)",
      delivery_ceiling_observed: "부하 전달 상한(이 구성으로 보낼 수 있는 한계)이 관측되었습니다",
      slo_held: "설정한 SLO 기준을 통과했습니다",
      sut_errors_observed: "대상 서버(SUT) 오류가 관측되었습니다",
      bottleneck_step: "상대적으로 느린 스텝을 식별할 수 있습니다",
    },
    cannot: {
      any_performance_claim: "성능·용량에 대한 어떠한 주장도",
      sut_capacity: "대상 서버(SUT) 용량 한계",
      slo_as_capacity: "SLO 통과를 용량 증명으로 해석하는 것",
      zero_engine_errors_means_ok: "엔진 에러 0 = 서비스 정상",
      unchecked_steps_error_free: "상태 코드를 보지 않는 스텝이 정상 응답했다",
      functional_correctness: "기능 정확성(응답 본문·비즈니스 규칙)",
      error_free_service: "무오류 서비스",
      target_load_applied: "목표한 부하가 전부 걸렸다는 것",
      slo_gate: "SLO 게이트 판정(기준 미설정)",
      production_identity: "프로덕션과 동일한 환경·데이터·트래픽 패턴",
    },
  },
  runDetail: {
    setupPending: {
      label: "준비 스텝",
      ofTotal: (total: string) => ` / ${total}번 완료`,
      tail: "모두 끝나면 부하를 시작합니다",
      barAria: "준비 스텝 진행",
    },
    setupLive: {
      label: "준비 스텝",
      ofTotal: (total: string, slot: boolean) =>
        slot ? ` / ${total} 슬롯 완료` : ` / ${total}명 완료`,
      doneSuffix: (slot: boolean) => (slot ? " 슬롯 완료" : "명 완료"),
      failed: (n: string, slot: boolean) => (slot ? `실패 ${n} 슬롯` : `실패 ${n}명`),
      hintVu:
        "준비에 실패한 사용자는 본 스텝을 실행하지 않습니다. 끝난 뒤 리포트의 「준비 스텝」에서 원인을 볼 수 있습니다.",
      hintSlot:
        "준비에 실패한 슬롯은 run에서 빠집니다. 끝난 뒤 리포트의 「준비 스텝」에서 원인을 볼 수 있습니다.",
    },
    stairLive: {
      title: "계단 진행",
      chipsLabel: "계단별 판정",
      chipLabel: (n: number, state: string) => `${n}계단 ${state}`,
      measuring: "측정 중",
      pending: "예정",
      frozen: "판정 중단",
      unconfirmedPending: "실패(다음 계단 확인 중)",
      withReasons: (label: string, reasons: string) => `${label}(${reasons})`,
      unconfirmedPendingWith: (reasons: string) => `실패(${reasons}, 다음 계단 확인 중)`,
      head: (cur: number, n: number, target: number, phase: string) =>
        `계단 ${cur}/${n} (${target} iter/s) ${phase} 중`,
      waitingFirst: "첫 데이터 대기 중",
      group: (a: number, b: number, label: string) =>
        a === b ? `${a} ${label}` : `${a}–${b} ${label}`,
      forecast: (n: number) => `→ ${n}계단이 실패하면 자동 정지`,
      frozenLine: "판정 중단 — 부하기 데이터 소진",
      emergency: (
        rate: string,
        p99: string,
        limRate: number,
        limP99: number,
        secs: number,
        streak: number,
      ) =>
        `즉시 정지 감시: 오류율 ${rate} · p99 ${p99} (기준 ${limRate}% · ${limP99} ms 초과, ${secs}초 연속) · 연속 초과 ${streak}초`,
      /** 즉시 정지 줄의 p99 값(단위 포함). 통과한 요청이 없는 초는 값이 아니라 「—」(단위 없음). */
      emergencyP99: (ms: string | null) => (ms === null ? "—" : `${ms} ms`),
      emergencyHeld: (min: number, limRate: number, limP99: number, secs: number) =>
        `즉시 정지 감시: 초당 완료 ${min}개 미만 — 판정 보류 (기준 ${limRate}% · ${limP99} ms 초과, ${secs}초 연속)`,
      emergencyWaiting: "즉시 정지 감시: 첫 판정 대기",
    },
    autoStopBadge: "자동 정지",
    abortReason: "중단 사유",
    // §7.4 영영-running 갭의 UI 측 완화(갭 자체 수정은 범위 밖)
    stalledRunning:
      "워커가 시작하지 못했을 수 있습니다 — 시나리오 URL과 컨트롤러 로그를 확인하세요.",
    midRunStall: (d: string) => `⚠ ${d} 진행 없음 — 워커가 멈췄을 수 있어요`,
    elapsed: (d: string) => `경과 ${d}`,
    // ── 카드 라벨 (R2: 도메인 한정) ──
    cardVus: "VU",
    cardDuration: "실행 시간",
    plannedDuration: (s: number) => `설정 ${s}s`,
    cardTotalRequests: "총 요청 수",
    cardErrors: "에러",
    cardAvgRps: "평균 RPS",
    cardCreated: "생성 시각",
    cardWholeHelpLabel: "전체 구간 값 설명",
    cardWholeHelp:
      "상승·버림 구간까지 포함한 run 전체 값입니다. 유지 구간만 센 값은 아래 리포트에서 볼 수 있습니다.",
    // ── 섹션 제목/aria-label ──
    liveSectionTitle: "라이브 궤적",
    lateReportHead: (n: number) => `부하기 ${n}대 보고 늦음`,
    lateReportSub:
      "노란 구간은 아직 다 오지 않은 값이라 실제보다 낮게 보입니다. 보고가 오면 사라집니다.",
    pendingReportHead: (n: number) => `부하기 ${n}대의 마지막 보고를 받는 중`,
    pendingReportSub: "다 받으면 아래 값이 한 번 갱신됩니다.",
    pendingReportReading: "마지막 보고까지 넣은 값을 읽는 중",
    pendingReportFailed:
      "마지막 보고까지 넣은 값을 읽지 못했습니다. 아래는 그 전까지의 값입니다. 화면을 새로고침해 주세요.",
    workerNamesMore: (n: number) => ` 외 ${n}대`,
    profileLabel: "프로필",
    profileTitle: "프로필",
    profileVuStages: (peak: number, count: number) => `최대 ${peak} · ${count}단계`,
    profileRateStages: (peak: number, count: number) => `최대 ${peak}/s · ${count}단계`,
    profileSteady: (ramp: number, discard: number) => `상승 ${ramp}초 · 앞부분 버림 ${discard}초`,
    profileStair: (steps: number, peak: number, hold: number, ramp: number) =>
      `계단 ${steps}개 · 최대 ${peak}/s · 유지 ${hold}s · 상승 ${ramp}s`,
    stepsLabel: "스텝",
    stepsTitle: "스텝",
    envLabel: "환경 변수",
    envTitle: "환경 변수",
    metricWindowsTitle: "메트릭 윈도우",
    colName: "이름",
    colRequests: "요청 수",
    colErrors: "에러",
    // ── 빈 상태 ──
    noMetrics: "기록된 메트릭이 없습니다.",
    waitingFirstBatch: "첫 배치 대기 중…",
    noEnvSent: "전송된 환경 변수가 없습니다.",
    // ── 인라인 혼합 문구 (인라인 한국어·영어 혼합 카탈로그화) ──
    failReason: "실패 사유",
    reportLoadFailed: "리포트 로드 실패",
    reportGenerating: "리포트 생성 중…",
    // ── h2 Run 제목 ──
    heading: "실행",
    // ── run-identity Task 7: 라벨 표시/편집(US4) + 설정 요약 줄(US6) ──
    // 편집 버튼 aria는 WCAG 2.5.3 조립식(가시 라벨 + " 편집") — scenario-preflight의
    // "가시 라벨 + 꼬리" 캐넌과 동일해 라벨 텍스트가 바뀌어도 접근명이 못 어긋난다.
    labelEdit: (visible: string) => `${visible} 편집`,
    labelInputAria: "실행 라벨",
    labelEmpty: "라벨 없음",
    labelSaveFail: "라벨 저장 실패",
  },
  runStall: {
    badge: "정지 의심",
    badgeTitleMidrun: (d: string) => `${d} 진행 없음 — 워커가 멈췄을 수 있어요`,
    badgeTitleStartup: "부하 시작 전 — 워커가 멈췄을 수 있어요",
  },
  // run-identity §8 자동 설정 요약(profileSummary). 어휘는 기존 표면과 일치: "곡선"·"최대"는
  // RunVuCell(report.vusCurvePeak) 문구, 열린 루프 쪽은 모드 필터 칩(runFilter.modeOpenFixed/
  // Curve "열린+…")·vusOpenHint("열린 루프")와 통일해 "열린"을 쓴다("개방"은 카탈로그
  // 어디에도 없는 신규 동의어라 배제).
  runSummary: {
    closedFixed: (vus: number, s: number) => `고정 ${vus} VU · ${s}s`,
    closedCurve: (peak: number, s: number) => `곡선 최대 ${peak} VU · ${s}s`,
    openFixed: (rps: number, s: number) => `열린 ${rps}/s · ${s}s`,
    openCurve: (peak: number, s: number) => `열린 곡선 최대 ${peak}/s · ${s}s`,
    openStair: (steps: number, peak: number) => `계단 ${steps}개 · 최대 ${peak}/s`,
    requestMix: "요청별",
    peakRps: (n: number | string) => `최고 ${n} RPS`,
    peakStarts: (n: number | string) => `최고 초당 ${n}번 시작`,
    steadySuffix: (ramp: number, discard: number) =>
      [ramp > 0 ? `상승 ${ramp}초` : "", discard > 0 ? `버림 ${discard}초` : ""]
        .filter((x) => x !== "")
        .join(" · "),
  },
  runFilter: {
    // run-identity Task 8: 목록 라벨 열 + 인라인 편집(US4/US2·US5 관찰). aria는 WCAG 2.5.3
    // 조립식(가시 라벨 + " 라벨 편집") — runDetail.labelEdit(" 편집")과는 다른 문구(목록
    // 전용 함수형 키, 자기참조 회피용 명명 분리).
    labelCol: "라벨",
    labelEditAria: (name: string) => `${name} 라벨 편집`,
    // 최종 리뷰 M7 fix: runDetail.labelSaveFail 크로스 참조 해소(네임스페이스 카탈로그
    // 컨벤션 — 이 페이지 전용 실패 배너는 이 페이지 네임스페이스의 키를 쓴다).
    labelSaveFail: "라벨 저장 실패",
    verdictLabel: "결과",
    statusLabel: "상태",
    modeLabel: "부하모드",
    dateLabel: "기간",
    verdictPass: "합격",
    verdictFail: "불합격",
    verdictNone: "기준없음",
    statusPending: "대기중",
    statusRunning: "실행중",
    statusCompleted: "완료",
    statusFailed: "실패",
    statusAborted: "중단",
    modeClosedFixed: "닫힌+고정",
    modeClosedCurve: "닫힌+곡선",
    modeOpenFixed: "열린+고정",
    modeOpenCurve: "열린+곡선",
    modeOpenStair: "계단",
    modeRequestMix: "요청별",
    dateAll: "전체",
    dateToday: "오늘",
    date7d: "최근 7일",
    date30d: "최근 30일",
    dateCustom: "사용자 지정",
    dateFromAria: "시작일",
    dateToAria: "종료일",
    // run-identity Task 10: 목록 검색 축 q(US3). placeholder도 동일 문구(짧은 라벨·ID
    // 검색 힌트라 aria-label과 굳이 분리할 정보가 없다).
    searchLabel: "라벨·ID 검색",
    searchPlaceholder: "라벨·ID 검색",
    count: (shown: number, total: number) => `전체 ${total}개 중 ${shown}개 표시`,
    reset: "필터 초기화",
    emptyFiltered: "조건에 맞는 run이 없습니다.",
  },
  runSort: {
    label: "정렬",
    add: "정렬 추가",
    fieldCreated: "생성 시각",
    fieldDuration: "실행 시간",
    fieldVu: "VU/peak",
    fieldVerdict: "결과",
    fieldStatus: "상태",
    dirAsc: "오름차순",
    dirDesc: "내림차순",
    removeKeyAria: (field: string) => `${field} 정렬 제거`,
    toggleDirAria: (field: string) => `${field} 정렬 방향 전환`,
    moveUpAria: (field: string) => `${field} 정렬 우선순위 올리기`,
    moveDownAria: (field: string) => `${field} 정렬 우선순위 내리기`,
    fieldSelectAria: (n: number) => `${n}차 정렬 기준`,
    sortByHeaderAria: (field: string) => `${field}(으)로 정렬`,
  },
  // 비교 화면 인사이트 매트릭스(kind×run). 행 = 인사이트, 열 = run.
  insightCompare: {
    title: "인사이트 비교",
    colInsight: "인사이트",
    empty: "감지된 인사이트가 없습니다.",
    // 배지 심각도 라벨(엔진 critical/warning/info → 한국어). 색 단독 의존 회피(a11y).
    severity: { critical: "심각", warning: "경고", info: "정보" },
  },
  // 인사이트 kind → 짧은 라벨(매트릭스 행 머리). InsightPanel.message()의 산문과 별개.
  insightLabels: {
    slowest_step: "가장 느린 스텝",
    error_hotspot: "에러 핫스팟",
    no_request_step: "요청 없는 스텝",
    slo_failure: "SLO 실패",
    slo_pass: "SLO 통과",
    status_class: "상태 코드 비율",
    status_temporal: "후반 5xx 등장",
    load_gen_saturated: "부하 생성기 포화",
    midrun_error_onset: "런 도중 실패 급증",
    loadgen_port_exhaustion: "부하 발생기 포트 고갈",
  },
  // §7.3 인사이트 kind → "다음 행동" 한 줄 (slo_pass는 의도적 부재 — 행동 없음).
  insightActions: {
    slowest_step: "다른 스텝보다 뚜렷하게 느립니다 — 스텝 표를 내보내 개발팀과 공유하세요.",
    error_hotspot: "이 스텝의 응답 검증 조건과 서버 로그를 확인하세요.",
    no_request_step: "이 스텝에 요청이 없었습니다 — 조건 분기·시나리오 구조를 확인하세요.",
    status_class: "4xx면 요청 형식(인증·파라미터), 5xx면 서버 측 문제부터 확인하세요.",
    status_temporal: "테스트 후반 5xx 증가 — 서버 자원 고갈 의심. 더 긴 soak 테스트를 고려하세요.",
    slo_failure: "미달 기준 행을 확인하고 임계값과 서버 성능 중 무엇을 조정할지 정하세요.",
    load_gen_saturated:
      "동시 실행 수(max_in_flight)를 늘려 다시 실행하세요. 에러·지연이 함께 높으면 대상 서버 한계일 수 있어요.",
  },
  // 사이징 권장(load_gen_saturated cause 분기, ADR-0046 2-way). 조사 병기((으)로 등, ADR-0035).
  saturation: {
    slots: (target: string, achieved: string, lost: string, rec: string) =>
      `목표는 초당 ${target}회 반복(시나리오 실행) 시작이었는데 실제로는 초당 ${achieved}회만 시작됐어요` +
      `(초당 ~${lost}회 유실). 동시 실행 수(max_in_flight)가 부족한 것이니 최소 ~${rec}(으)로 올려 다시 실행하세요.`,
    slotsCurve: (
      seconds: string,
      attempted: string,
      achieved: string,
      lost: string,
      peak: string,
      rec: string,
    ) =>
      `다 보내지 못한 ${seconds}초 동안 초당 평균 ${attempted}회를 시작해야 했는데 ${achieved}회만 시작됐어요` +
      `(초당 ~${lost}회 유실). 동시 실행 수(max_in_flight)가 부족한 것이니 최고 목표 ${peak}에 맞춰 최소 ~${rec}(으)로 올려 다시 실행하세요.`,
    slotsAtCap:
      `권장값이 단일 run 슬롯 상한(10,000)에 도달했어요 — 달성률이 매우 낮아 정확한 추정이 어려워요. ` +
      `반복 1회 시간(생각 시간·스텝 수)을 줄이거나 목표를 낮춰 다시 측정하세요.`,
    stallHead: (count: string, measured: string, drop: string) =>
      `서버 응답이 가끔 멈춰서 반복(시나리오 실행) ${count}회를 보내지 못했어요. 실행한 ${measured}초 중 ${drop}초에 몰려 있어요.`,
    stall: (typical: string, m: string, chart: string) =>
      `평소에는 동시 실행이 ${typical}개만 쓰였어요(설정 ${m}개). 못 보낸 순간에는 응답이 멈춰서 슬롯이 잠깐 다 찼던 거예요. ` +
      `슬롯 수를 바꾸기 전에 그 시각에 서버에서 무슨 일이 있었는지 먼저 확인해 보세요(드물게 부하기 쪽이 멈춘 경우도 있어요). ` +
      `멈춘 시각은 아래 「${chart}」 그래프의 평균선이 위로 튄 곳이에요. ` +
      `한 스텝만 멈췄다면 그 아래 「${STEP_LATENCY_TOGGLE}」에서 더 잘 보여요.`,
    sut:
      `대상 서버(SUT)가 응답 열화 신호를 보여요(에러·지연 상승) — 지금 슬롯·부하를 늘리면 서버만 더 힘들어져요. ` +
      `서버 용량·설정부터 점검한 뒤 다시 실행하세요.`,
    sutStair:
      `못 보낸 요청은 모두 지연·오류로 무너진 계단이나 그 뒤에서 나왔어요. ` +
      `동시 실행 수(max_in_flight)를 올려도 해결되지 않으니 서버 용량·설정부터 점검하세요.`,
  },
  // E2 원인 후보 안내(ADR-0050). 전부 computed:true로 렌더되므로 조치문 토글과
  // 무관하게 보인다. **단정 금지** — 지배 kind는 SUT가 유도할 수 있는 입력이고
  // (h2 GOAWAY debug-data가 tls 오분류를 낼 수 있다, roadmap §B27), 용량 주장도
  // 하지 않는다(narrative cannot_claim: sut_capacity와의 공존 정책, spec §5.4).
  errorOnset: {
    sutExhaustion:
      "대상 서버(SUT) 쪽 소켓·자원 고갈 가능성이 있어요. 측정치(RPS·응답 시간)로 서버 용량을 판단하지 말고(유효성 안내 참고), 서버 상태를 점검하세요: TIME_WAIT와 소켓 재사용(SO_REUSEADDR·tcp_tw_reuse) 설정, 연결 대기열(backlog), 파일 디스크립터(FD) 한도.",
    refused:
      "연결이 거부됐어요(connection refused) — 서비스가 내려갔거나 포트·주소가 잘못됐을 가능성이 있어요. 대상 주소와 서버 프로세스 상태를 확인하세요.",
    generic:
      "실패가 런 도중부터 늘었어요 — 그 시점의 서버 로그와 자원 지표(CPU·메모리·연결 수)를 확인하세요.",
    loadgen:
      "부하 발생기 머신 자체의 문제예요 — 대상 서버(SUT) 문제가 아닙니다. 이 머신의 임시 포트 범위(ephemeral port range)와 소켓 재사용 설정을 확인하세요. 이 run의 측정치는 신뢰하기 어렵습니다.",
  },
  // 열린 루프 생성 시점 슬롯 사이징 헬퍼. 조사 병기((으)로 등) — 변수 뒤 조사 고정 금지(ADR-0035).
  slotSizing: {
    title: "동시 요청 수(슬롯) 도우미",
    helpLabel: "슬롯 사이징 도우미 설명",
    help: "목표 도착률을 내려면 동시 요청 상한(max_in_flight)을 몇으로 잡아야 하는지 추정해 드려요. 너무 낮으면 요청이 버려져요(drop). 권장값은 최소 출발점이에요.",
    estMs: "반복 1회 예상 시간(ms) — 모든 스텝 응답 + 생각 시간 포함",
    measureBtn: "test-run으로 측정",
    measuring: "측정 중…",
    measureCaveat:
      "방금 측정은 부하 없는 1회 실행이라 실제보다 빨라요. 부하가 걸리면 더 느려져 슬롯이 더 필요할 수 있어, 이 권장값은 최소 출발점이에요.",
    truncated: "시나리오가 길어 측정이 잘렸어요 — 예상 응답시간을 직접 입력하세요.",
    setupFailed:
      "준비 스텝이 실패해서 측정하지 못했어요. 미리 실행에서 준비 스텝을 먼저 확인해 주세요.",
    measureError: "측정에 실패했어요. 환경 변수(${BASE_URL} 등)와 시나리오를 확인하세요.",
    fromStallRun:
      "직전 run에서는 서버 응답이 가끔 잠깐씩 멈췄어요. 응답 시간으로 계산한 값으로는 그런 순간을 버티지 못하니, 슬롯 수는 그대로 두고 서버가 왜 멈췄는지부터 확인해 보세요.",
    fromSaturatedRun:
      "직전 실행이 포화였어요 — 그 실행의 실측 반복 점유시간 기준이라 가장 정확한 추정이에요.",
    fromPriorRunWalk: (holdMs: number) =>
      `지난 실행의 스텝별 응답시간으로 계산한 반복 1회 ~${holdMs}ms 기준 추정이에요.`,
    measured: (req: number, holdMs: number) => `측정됨: 요청 ${req}개 · 반복 1회 ~${holdMs}ms`,
    measuredLongestFlow: (holdMs: number) => `측정됨: 가장 긴 흐름 기준 반복 1회 ~${holdMs}ms`,
    recommend: (n: number) => `max_in_flight를 최소 ~${n}(으)로 설정하세요`,
    formula: (targetRps: number, holdMs: number, n: number) =>
      `목표 도착 초당 ${targetRps}회 × 반복 1회 ${holdMs}ms ≈ 동시 ${n}슬롯`,
    apply: "적용",
    needTarget: "위에서 목표 도착률을 먼저 입력하세요.",
    cannotCompute: "응답시간 정보가 없어요 — 예상 응답시간을 입력하거나 test-run으로 측정하세요.",
    overCapacity:
      "권장값이 단일 워커 슬롯 상한(10,000)을 넘어요 — 목표 도착률을 낮추거나 워커를 늘려야 합니다.",
    formulaPeak: (targetRps: number, holdMs: number, n: number) =>
      `최고 단계 목표 초당 ${targetRps}회 × 반복 1회 ${holdMs}ms ≈ 동시 ${n}슬롯`,
    needTargetCurve: "단계 목표를 먼저 입력하세요.",
    formulaStair: (targetRps: number, holdMs: number, n: number) =>
      `최대 목표 초당 ${targetRps}회 × 반복 1회 ${holdMs}ms ≈ 동시 ${n}슬롯`,
    needTargetStair: "목표 목록을 먼저 입력하세요.",
  },
  // 열린 루프 create-time worker_count 사이징(ADR-0038). 조사 병기((으)로 등) — 변수 뒤 조사 고정 금지(ADR-0035).
  workerSizing: {
    title: "워커 수 도우미",
    helpLabel: "워커 수 사이징 설명",
    help: "워커 한 대가 낼 수 있는 최대 도착률은 요청 지연·페이로드·대상 서버에 따라 달라 고정값이 없어요. 그래서 한 번 돌려 워커가 한계에 부딪힐 때(드롭 발생) 비로소 정확히 알 수 있어요.",
    strongBasis: (wc: number, achieved: number, dropped: number) =>
      `지난 run이 워커 ${wc}대로 초당 ~${achieved}회 반복까지만 시작했어요(유실 ${dropped}건) → 워커당 초당 ~${Math.round(
        achieved / wc,
      )}회가 한계예요.`,
    weakBasis: (wc: number, target: number) =>
      `지난 run은 워커 ${wc}대로 목표(초당 ${target}회 반복)를 유실 없이 소화했어요 — 한계까진 안 밀어서 워커당 진짜 천장은 아직 몰라요.`,
    recommend: (n: number) => `목표엔 워커 ~${n}대가 필요해요.`,
    recommendPeak: (n: number) => `최고 단계 목표엔 워커 ~${n}대가 필요해요.`,
    recommendStair: (n: number) => `목표 목록의 최대값엔 워커 ~${n}대가 필요해요.`,
    weakRecommend: (n: number) =>
      `보수적으로 ~${n}대를 제안해요 (여유가 있었다면 더 적어도 됩니다).`,
    weakHint: "정확히 줄이려면 더 높은 목표로 한 번 돌려 드롭이 날 때까지 포화시켜 보세요.",
    noBasis:
      "참고할 종료된 열린 루프 run이 없어요. 1대로 시작하고, 리포트에 드롭(밀린 요청)이 보이면 그 권장값만큼 늘리세요.",
    apply: "적용",
    overCap: (n: number) =>
      `권장 ${n}대가 상한(64)을 넘어요 — 64대로도 목표에 못 미칠 수 있어요. 목표를 낮추거나 워커당 부하(payload·지연)를 점검하세요.`,
    needMaxInFlight: (n: number, cur: number) =>
      `worker_count는 max_in_flight 이하여야 해요 — max_in_flight도 최소 ${n}(으)로 함께 올리세요 (현재 ${cur}).`,
    slotSplitNote:
      "워커를 늘려도 동시 슬롯 총량(max_in_flight)은 워커별로 나눠져요 — 슬롯 부족(포화 인사이트 cause=slots)이 원인이면 max_in_flight부터 올리세요.",
  },
  // open-loop 구조 경고(create-time advisory). 조사 병기((으)로) — 변수 뒤 조사 고정 금지(ADR-0035).
  openLoopCheck: {
    idleWorkers: (idle: number, peak: number) =>
      `워커 ${idle}대가 할 일이 없어요 — 곡선 최고점이 ${peak}라 워커 ${peak}대까지만 일하고 나머지는 유휴예요.`,
    idleWorkersStair: (idle: number, peak: number) =>
      `워커 ${idle}대가 할 일이 없어요 — 목표 목록의 최대값이 ${peak}라 워커 ${peak}대까지만 일하고 나머지는 유휴예요.`,
    apply: (peak: number) => `워커 수를 ${peak}(으)로 맞추기`,
    inertSlots:
      "지금 목표 속도·타임아웃에선 동시 요청이 동시 요청 상한(max_in_flight)에 절대 도달하지 않아 이 값이 부하에 영향을 주지 않아요 — 부하 세기는 max_in_flight가 아니라 목표 도착률로 정해져요.",
  },
  // 닫힌 루프 생성 시점 VU 사이징 헬퍼. 조사 병기((으)로 등) — 변수 뒤 조사 고정 금지(ADR-0035).
  sizing: {
    title: "VU 사이징 도우미",
    helpLabel: "VU 사이징 도우미 설명",
    help: "목표 RPS를 입력하면 필요한 동시 사용자(VU) 수를 추정해 드려요. 권장값은 최소 출발점이에요.",
    targetRps: "목표 RPS",
    estMs: "1회 반복 예상 지연(ms)",
    measureBtn: "test-run으로 측정",
    measuring: "측정 중…",
    measureCaveat:
      "방금 측정은 부하 없는 1회 실행이라 실제보다 빨라요. 부하가 걸리면 더 느려질 수 있어, 이 권장값은 최소 출발점이에요.",
    truncated: "시나리오가 길어 측정이 잘렸어요 — 1회 반복 지연을 직접 입력하세요.",
    setupFailed:
      "준비 스텝이 실패해서 측정하지 못했어요. 미리 실행에서 준비 스텝을 먼저 확인해 주세요.",
    measureError: "측정에 실패했어요. 환경 변수(${BASE_URL} 등)와 시나리오를 확인하세요.",
    fromPriorRun: (vus: number, rps: number) =>
      `지난 실행(VU ${vus}개 → ${rps} RPS) 기준 추정이에요. 목표를 바꾸면 권장 VU가 함께 바뀌어요.`,
    measured: (req: number, ms: number) => `측정됨: 1회 반복에 요청 ${req}개 · ${ms}ms`,
    recommend: (n: number) => `권장 VU: 최소 ~${n}개부터`,
    apply: "적용",
    cannotCompute: "처리량 정보가 없어요 — 1회 반복 지연을 입력하거나 test-run으로 측정하세요.",
    overCapacity: "이 값은 워커 용량(기본 2,000)을 넘을 수 있어요.",
  },
  dataset: {
    uploadAria: "데이터셋 업로드",
    chooseFileSr: "파일 선택",
    chooseFileAria: "파일 선택",
    nameLabel: "이름",
    headerLabel: "헤더",
    delimiterLabel: "구분자",
    encodingLabel: "인코딩",
    sheetLabel: "시트",
    colName: "이름",
    colColumns: "컬럼",
    colRows: "행",
    saveDataset: "데이터셋 저장",
    listAria: "데이터셋 목록",
    optionAuto: "자동",
    delimiterComma: ", (쉼표)",
    delimiterSemicolon: "; (세미콜론)",
    delimiterTab: "탭",
    previewToggle: "미리보기",
    previewAria: (name: string) => `${name} 행 미리보기`,
    prevPage: "이전",
    nextPage: "다음",
    rowsRange: (from: number, to: number, total: number) => `${from}–${to} / 총 ${total}행`,
    rowNumHeader: "#",
    jumpLabel: "행 이동",
    jumpGo: "이동",
    noRows: "행이 없습니다",
    selectRowAria: (n: number) => `행 ${n} 선택`,
    pageSizeLabel: "표시 행 수",
  },
  bulkEdit: {
    panelAria: "일괄 편집",
    textAria: "일괄 편집 텍스트",
    apply: "적용",
  },
  schedule: {
    formAria: "스케줄 폼",
    blockedReasonsIntro: "저장하려면 다음을 해결하세요:",
    listAria: "스케줄 목록",
    eventsAria: "스케줄 이벤트",
    colName: "이름",
    colTrigger: "트리거",
    colNextRun: "다음 실행",
    colLastStatus: "최근 상태",
    colEnabled: "활성",
    toggleEnabledAria: (name: string) => `${name} 활성 전환`,
    toggleFailed: (msg: string) => `활성 상태를 바꾸지 못했습니다: ${msg}`,
    deleteFailed: (msg: string) => `삭제 실패: ${msg}`,
    editBtn: "편집",
    deleteBtn: "삭제",
  },
  environment: {
    formAria: "환경 폼",
    listAria: "환경 목록",
    nameLabel: "이름",
    nameAria: "환경 이름",
    variablesTitle: "변수",
    noVariables: "변수 없음",
    varKeyAria: (idx: number) => `변수 키 ${idx}`,
    varValueAria: (idx: number) => `변수 값 ${idx}`,
    removeVarAria: (key: string | number) => `${key} 변수 제거`,
    newVarKeyAria: "새 변수 키",
    newVarValueAria: "새 변수 값",
    newVarValuePlaceholder: "값 (예: https://staging.example)",
    addBtn: "추가",
    saveBtn: "저장",
    savingBtn: "저장 중…",
    cancelBtn: "취소",
    colName: "이름",
    colVariables: "변수",
  },
  compare: {
    basisMismatch: (parts: string) => `집계 기준이 다릅니다 — ${parts}`,
    latencyBasisPair: (base: string, other: string) =>
      `응답 시간 기준이 다릅니다 — 기준 run은 「${base}」, 비교 run은 「${other}」입니다. 응답 시간 차이에는 본문을 받는 시간이 들어 있습니다.`,
    latencyBasisMany:
      "응답 시간 기준이 다릅니다 — 아래에서 run마다 적힌 기준을 펼쳐 확인하세요. 응답 시간 차이에는 본문을 받는 시간이 들어 있습니다.",
    latencyBasisListToggle: (header: number, body: number) =>
      `run별 응답 시간 기준 — 헤더까지 ${header}개 · 본문 다 받을 때까지 ${body}개`,
    setupShareNoticePair: (base: string, other: string) =>
      `기준 run은 준비 스텝을 「${base}」, 비교 run은 「${other}」 실행했습니다. 「준비 성공」·「준비 실패」는 방식에 따라 슬롯·VU 수이거나 실행 횟수라 그대로 비교할 수 없습니다.`,
    setupShareNoticeMany:
      "run마다 준비 스텝 실행 방식이 다릅니다. 「준비 성공」·「준비 실패」는 방식에 따라 슬롯·VU 수이거나 실행 횟수라 그대로 비교할 수 없습니다.",
    latencyBasisBaseRun: "기준 run",
    latencyBasisOtherRun: "비교 run",
    connectionModePairLead: "두 run의 연결 방식이 다릅니다",
    connectionModePairRuns: (base: string, other: string) =>
      `(기준 run: ${base}, 비교 run: ${other}).`,
    connectionModeManyLead: "run마다 연결 방식이 다릅니다.",
    connectionModeTail: CONNECTION_MODE_TAIL,
    connectionModeListToggle: (counts: Array<{ name: string; n: number }>) =>
      `run별 연결 방식 — ${counts.map((c) => `${c.name} ${c.n.toLocaleString("ko-KR")}개`).join(" · ")}`,
    sampleNotice:
      "고른 run 중 일부는 실패한 요청을 포함해 응답 시간을 계산했습니다. 응답 시간을 그대로 비교하기 어렵습니다.",
    statusRuleNotice:
      "선택한 run 가운데 오류 집계 규칙이 다른 run이 있습니다. 이 변경 전에 실행한 run은 상태 코드 검사가 없는 스텝의 4xx·5xx를 오류로 세지 않았습니다 — 오류율을 그대로 견주지 마세요.",
    latencyRuleNotice:
      "선택한 run 가운데 응답 시간 판정 규칙이 다른 run이 있습니다. 이 변경 전에 실행한 run은 응답 시간 판정 기준을 ms 정수로 내려 비교했습니다(예: 43.9 ms가 「≤ 43 ms」를 통과) — 기준 ±1 ms 안쪽의 판정과 응답 속도 구간 건수를 그대로 견주지 마세요.",
    bothRulesNotice:
      "선택한 run 가운데 판정 규칙이 다른 run이 있습니다. 이 변경 전에 실행한 run은 상태 코드 검사가 없는 스텝의 4xx·5xx를 오류로 세지 않았고, 응답 시간 판정 기준을 ms 정수로 내려 비교했습니다 — 오류율과 기준 ±1 ms 안쪽의 판정을 그대로 견주지 마세요.",
    worseAria: (text: string) => `더 나쁨: ${text}`,
    betterAria: (text: string) => `더 좋음: ${text}`,
    neutralAria: (text: string) => `동일: ${text}`,
    statLabel: {
      p90_ms: "p90",
      mean_ms: "평균",
      min_ms: "최소",
      max_ms: "최대",
      stdev_ms: "표준편차",
    },
    stepStatLabel: (name: string) => `└ ${name}`,
    cappedDeltaTitle: "60초를 넘긴 응답이 있어 변화율을 계산할 수 없습니다",
    setupOk: "준비 성공",
    setupFailed: "준비 실패",
    setupStepP95: (name: string) => `${name} p95 ms`,
    setupStepErrors: (name: string) => `${name} 오류`,
    verdictWorse: "악화",
    verdictBetter: "개선",
    overlayBaselineLabel: (label: string) => `${label} (기준)`,
    overlayTitle: "초당 시계열 비교",
    overlayMetricsAria: "오버레이 메트릭 선택",
    overlayNoData: "시계열 데이터가 없습니다.",
    overlayMean: "평균 응답 시간 (ms)",
  },
  triggerBuilder: {
    cronExpressionAria: "cron 표현식",
  },
  loadModelFields: {
    stageTargetAria: (i: number) => `스테이지 ${i} 목표`,
    stageDurationAria: (i: number) => `스테이지 ${i} 지속시간`,
    removeStageAria: (i: number) => `스테이지 ${i} 제거`,
  },
  import: {
    title: "가져오기",
    intro:
      "캡처한 HAR 파일을 올리면 요청을 시나리오 스텝으로 변환합니다. (HTTP Toolkit·브라우저 DevTools 등에서 HAR로 내보내세요.)",
    chooseFile: "HAR 파일 선택",
    parseError: "HAR을 읽지 못했습니다",
    nameLabel: "시나리오 이름",
    options: "변환 옵션",
    excludeStatic: "정적 리소스(이미지·CSS·JS 등) 제외",
    headerMode: "헤더 처리",
    headerModeAll: "전부 유지",
    headerModeStrip: "자동·휘발성 헤더 제거",
    headerModeSemantic: "의미 헤더만",
    statusAssert: "캡처된 응답 상태코드로 검증(assert) 추가",
    hosts: "호스트",
    requests: "요청",
    noRequests: "표시할 요청이 없습니다",
    preview: "변환된 시나리오 YAML",
    copy: "복사",
    toEditor: "편집기로 보내기",
    // 선택 툴바·중복 (Task 2)
    selectAll: "전체 선택",
    deselectAll: "전체 해제",
    dedup: "중복 해제",
    selectionSummary: (n: number, m: number, k: number) =>
      `선택 ${n} / 전체 ${m} · 중복 ${k} (method+경로 기준)`,
    dupBadge: "중복",
    // 호스트→env (Task 5)
    hostToEnv: "호스트를 환경변수로 (선택)",
    hostToEnvHint: "호스트를 ${변수}로 바꾸기",
    varNameLabel: (host: string) => `${host} 변수명`,
    envNameLabel: "환경 이름",
    registerEnv: "환경으로 등록",
    envRegistered: (name: string) => `'${name}' 환경을 등록했습니다.`,
    hostRegisteredIn: (env: string, varName: string) => `'${env}' 환경에 ${varName}(으)로 등록됨`,
    hostRegisteredMore: (n: number) => `외 ${n}개 환경`,
    hostsRegisteredSummary: (n: number) => `호스트 ${n}개가 이미 환경에 등록돼 있습니다`,
    varNameEmpty: "변수명을 입력하세요.",
    varNameDup: "변수명이 중복됩니다.",
    varNameInvalid: "변수명은 영문자·숫자·밑줄만 쓸 수 있고 숫자로 시작할 수 없습니다.",
    varNameReserved: (name: string) =>
      `'${name}'은(는) 예약어라 실행 시 시스템 값으로 채워집니다. 다른 이름을 권장합니다.`,
    envNameEmpty: "환경 이름을 입력하세요.",
  },
  opsSettings: {
    title: "설정",
    groupLimits: "운영 상한",
    groupIntegrations: "외부 연동",
    applyNote: "여기서 바꾼 값은 다음에 시작하는 run부터 적용됩니다(진행 중인 run엔 영향 없음).",
    heartbeatMarginHint:
      "권장: stale 타임아웃을 ping 주기의 2배 이상으로 두세요. 너무 가까우면 일시적 지연에도 건강한 워커가 응답 없음으로 잘못 처리될 수 있습니다.",
    heartbeatApplyNote:
      "하트비트 ping 주기·stale 타임아웃은 진행 중인 풀에 다음 하트비트 점검부터 즉시 적용됩니다(위 '다음 run부터' 안내는 이 두 값엔 해당하지 않음).",
    save: "저장",
    reset: "기본값 복원",
    rangeHint: (min: number, max: number) => `허용 범위 ${min}~${max}`,
    defaultHint: (d: number | string) => `기본값 ${d}`,
    readonlyNote: "Helm/CLI 배포 설정으로 변경",
    groupCommon: "모든 배포 공통",
    groupPool: "분산 워커 풀(LAN) 전용",
    subMutable: "조정 가능",
    subReadonly: "읽기 전용",
    poolGroupNote:
      "풀(LAN 분산 워커) 모드에서만 효과가 있습니다 — Windows 단일 exe·로컬 실행에서는 무시됩니다.",
    modeActivePool: "● 현재 풀 모드로 실행 중 — 이 그룹 설정이 적용됩니다.",
    modeInactive: "○ 현재 풀 모드가 아님 — 이 그룹 설정은 효과가 없습니다.",
    envNote: {
      workerCapacityPoolIgnored:
        "풀 모드에서는 이 값을 쓰지 않습니다 — 유휴 워커 수와 부하에 맞춰 워커 수를 정합니다.",
      poolKeepaliveAllModes:
        "풀 전용이 아닙니다 — 모든 배포의 gRPC 워커 연결에 적용되며, 특히 LAN 풀 워커의 끊긴 연결 감지·복구에 중요합니다.",
    },
    runStartupStallLabel: "Run 시작 후 메트릭 미도착 경고 (advisory)",
    runMidrunStallLabel: "Run 진행 중 메트릭 침묵 경고 (advisory)",
    outOfRange: "허용 범위를 벗어났습니다",
    desc: {
      worker_capacity_vus:
        '워커 한 대가 맡는 가상 사용자(VU) 수. 컨트롤러가 "필요 워커 수 = 올림(총 VU ÷ 이 값)"으로 몇 대 띄울지 계산합니다.',
      dataset_max_rows:
        '데이터셋을 "반복마다" 바인딩할 때 워커로 보낼 수 있는 최대 행 수. 워커 메모리를 지킵니다(VU별 바인딩은 미적용).',
      max_open_loop_worker_count: "열린 루프(도착률) run에서 지정 가능한 워커 수의 최댓값.",
      max_data_bindings: "한 run에 동시에 붙일 수 있는 독립 데이터셋 바인딩 개수.",
      max_loop_breakdown_cap:
        'loop 노드 메트릭을 "회차별로" 몇 개까지 집계할지 정하는 run 설정값의 허용 상한. 초과 회차는 "상한 초과" 한 칸으로 합쳐집니다.',
      max_test_run_requests: '에디터 "시나리오 미리 테스트"가 한 번에 보낼 수 있는 최대 요청 수.',
      trace_body_cap_bytes: "테스트 실행 시 응답 본문을 최대 몇 바이트까지 보관할지(초과분 잘림).",
      scheduler_tick_seconds: "예약된 run을 얼마나 자주 점검할지(초).",
      pool_heartbeat_interval_seconds: "풀 컨트롤러가 유휴/실행 중 워커에 ping을 보내는 주기(초).",
      pool_stale_timeout_seconds:
        "이 시간(초) 동안 워커 응답(pong)이 없으면 풀에서 제외합니다. ping 주기보다 충분히 커야 합니다.",
      pool_keepalive_seconds:
        "컨트롤러 gRPC 서버측 HTTP/2 keepalive 주기(초). 배포 설정(재시작 필요).",
      run_startup_grace_seconds:
        "등록 후 첫 메트릭(부하 시작)을 기다리는 최소 시간(초). 실제 적용값은 이 값과 HTTP 타임아웃+여유·선두 무부하 구간 중 큰 값입니다. 이 안에 부하가 안 잡히면 hung으로 보고 run을 실패 처리합니다.",
      run_backstop_grace_seconds:
        "run 예상 종료 시각을 넘어 완료를 기다리는 여유 시간(초). 이 시간을 넘기면 hung으로 보고 run을 실패 처리합니다.",
      failure_field_max_values:
        "스텝마다 부하기 한 대가 따로 세는 코드 값의 가짓수. 넘친 값은 리포트에서 「그 밖의 값」으로 합쳐 셉니다. 바꾼 값은 다음 run부터 쓰입니다.",
      failure_field_max_chars:
        "코드·메시지 값을 몇 자까지 남길지. 더 긴 값은 이 길이에서 자르고 리포트에 「잘림」으로 표시합니다. 바꾼 값은 다음 run부터 쓰입니다.",
    },
    effect: {
      worker_capacity_vus:
        "⬆ 올리면 워커 한 대에 VU를 더 몰아 워커 수가 줄어듭니다(자원 절약). 너무 높이면 한 대가 과부하돼 부하 생성이 부정확해집니다.\n⬇ 내리면 워커를 더 많이 띄웁니다(분산↑·정확도↑). 대신 K8s Pod·프로세스가 늘어 클러스터 자원을 더 씁니다.",
      dataset_max_rows:
        '⬆ 올리면 더 큰 데이터셋을 반복 바인딩에 쓸 수 있습니다. 대신 워커 메모리 사용량이 커져 OOM 위험이 늘어납니다.\n⬇ 내리면 메모리는 안전하지만, 행이 많은 데이터셋 run은 "행 수 초과"로 거부됩니다.',
      max_open_loop_worker_count:
        "⬆ 올리면 매우 높은 도착률 목표를 더 많은 워커로 분산할 수 있습니다. 대신 한 번에 많은 워커 Pod가 떠 클러스터를 압박합니다.\n⬇ 내리면 안전하지만, 아주 높은 도착률 목표를 워커가 못 따라가 포화(요청 누락)될 수 있습니다.",
      max_data_bindings:
        "⬆ 올리면 더 복잡한 다중 데이터셋 시나리오가 가능합니다. 대신 워커의 다중 스트림 관리 부담이 커집니다.\n⬇ 내리면 단순·가볍지만, 바인딩이 많은 run은 거부됩니다.",
      max_loop_breakdown_cap:
        "⬆ 올리면 반복이 많은 loop도 회차별로 세밀히 볼 수 있습니다. 대신 저장·리포트 행(메트릭 양)이 늘어납니다.\n⬇ 내리면 메트릭은 가벼워지지만, 회차별 분해 해상도가 줄어듭니다.",
      max_test_run_requests:
        "⬆ 올리면 더 긴 시나리오를 미리 끝까지 실행해볼 수 있습니다. 대신 미리보기가 느려지고 대상 서버에 요청이 더 갑니다.\n⬇ 내리면 빠르고 가볍지만, 긴 시나리오는 앞부분까지만 미리 실행됩니다.",
      pool_heartbeat_interval_seconds:
        "⬆ 올리면 ping이 뜸해져 네트워크 부담이 줄지만, 죽은 워커 감지가 느려집니다.\n⬇ 내리면 빨리 감지하지만 ping이 잦아집니다. stale 타임아웃을 항상 이 값의 2배 이상으로 유지하세요.",
      pool_stale_timeout_seconds:
        "⬆ 올리면 느린 워커에 관대해지지만 죽은 워커가 오래 남습니다.\n⬇ 내리면 빨리 정리하지만, ping 주기에 너무 가까우면 건강한 워커를 잘못 제외합니다(최소 2배 권장).",
      run_startup_grace_seconds:
        "⬆ 올리면 느리게 시작하는 SUT·콜드스타트에 관대해집니다. 대신 정말 멈춘(hung) run을 늦게 감지합니다.\n⬇ 내리면 빨리 감지하지만, 정상이지만 느린 시작을 잘못 실패 처리할 수 있습니다(실제 적용값은 HTTP 타임아웃+15초 이상으로 보호).",
      run_backstop_grace_seconds:
        "⬆ 올리면 종료가 늦는 run에 관대해집니다. 대신 멈춘 run이 오래 남습니다.\n⬇ 내리면 멈춘 run을 빨리 정리하지만, 정상이지만 조금 늦게 끝나는 run을 잘못 실패 처리할 수 있습니다.",
      failure_field_max_values:
        "⬆ 올리면 코드가 많은 서버도 「그 밖의 값」 없이 셀 수 있습니다. 서로 다른 코드가 이만큼 매초 되풀이되면 run 결과 DB가 커질 수 있습니다 — 기본값으로도 대부분 충분합니다.\n⬇ 내리면 가볍지만, 코드가 많으면 「그 밖의 값」이 늘어납니다.",
      failure_field_max_chars:
        "⬆ 올리면 긴 메시지를 자르지 않고 볼 수 있습니다. 길이는 run 결과 DB가 run 길이에 따라 커지게 하지 않습니다(값마다 한 번만 저장).\n⬇ 내리면 가볍지만, 긴 메시지가 잘리고 앞부분이 같은 값은 한 줄로 합쳐집니다.",
    },
  },
  trust: {
    // ── 칩 (EditorShell) ──
    chipLabel: "신뢰도",
    /** 등급 미반영 D 접미 (spec D19) — 색·등급을 바꾸지 않는다. */
    chipUnverifiedSuffix: "(미확인)",
    /** yamlError 판정 보류 (spec §7.4) */
    chipPending: "—",
    /**
     * 칩 접근명 **꼬리** (WCAG 2.5.3 Label in Name) — 접근명 = `가시 라벨 + " " + 꼬리`.
     * 가시 라벨(`신뢰도 · <등급>[ N][ (미확인)]`)이 그대로 접근명 접두가 되므로 꼬리만 둔다.
     */
    chipAriaTailGood:
      "— 시험이 실패를 감지할 수 있다는 뜻이며, 대상 시스템 성능 평가가 아닙니다. 열기",
    /** 가시 라벨의 맨숫자(`보완 필요 2`의 2)를 해설한다 — 숫자 단독은 접근명에서 무의미. */
    chipAriaTail: (failed: number) => `— 고칠 곳 ${failed}개. 열기`,
    /**
     * 보류 칩의 가시 라벨이 이미 `—`(보류 표시)라 꼬리엔 대시를 쓰지 않는다 — 접근명에
     * 대시가 둘이면 스크린리더 구두점 상세 모드에서 "대시 … 대시"로 두 번 읽힌다.
     */
    chipAriaTailPending: "판정 보류입니다. 열기",

    // ── 등급 어휘 ──
    level: {
      good: "양호",
      caution: "보완 필요",
      weak: "취약",
    },

    // ── 모달 (TrustBoard) ──
    boardTitle: "시나리오 신뢰도",
    /** 상시 부제 — boardGoodNote와 부분문자열이 겹치지 않아야 한다(spec §8). */
    boardSubtitle: "이 점검은 시나리오가 실패를 감지할 수 있는 시험인지를 봅니다.",
    /** good일 때만 (US5) */
    boardGoodNote:
      "대상 시스템의 성능이 좋다는 뜻은 아닙니다 — 그건 실행 후 리포트에서 확인하세요.",
    boardCount: (passed: number, applicable: number) => `점검 ${applicable}개 중 ${passed}개 통과`,
    boardPassedFold: (n: number) => `통과한 점검 ${n}개`,
    /** report === null (spec §7.4 보류) */
    boardGateBlocked: "YAML 오류를 먼저 해결하세요",

    // ── 점검 A: 응답 검증 ──
    checkAFailTitle: "상태 코드를 보지 않는 스텝이 있습니다",
    checkAFailWhy: "이 스텝은 4xx·5xx가 와도 실패로 잡히지 않습니다",
    checkAPass: "모든 스텝이 오류 응답을 실패로 잡습니다",
    /** na — 통과 줄과 같이 **어떤 점검이 왜** 해당 없는지 말한다(맥락 없는 "해당 항목 없음" 금지). */
    checkANa: "요청 스텝이 없어 응답 검증을 점검할 것이 없습니다",

    // ── 점검 B: 미정의 변수 ──
    /** D14: B도 C(`checkCFailTitle`)와 같이 "개수 + 링크"를 낸다. */
    checkBFailTitle: (n: number) => `정의되지 않은 변수 ${n}개를 참조합니다`,
    /** 엔진 strict(UnknownVar → all VUs failed) — "조용히 통과" 서사 금지(spec F1) */
    checkBFailWhy: "이대로 부하를 걸면 시작하자마자 모든 VU가 실패합니다",
    /** B 위반 참조가 전부 if/elif cond일 때 — 엔진은 lenient(`""` 평가)라 run이 완주하고
     *  분기만 오분류된다(spec US1). strict 포함이면 기존 checkBFailWhy. 문안 확정: spec §6. */
    checkBFailWhyCond:
      "이대로 부하를 걸면 조건이 빈 값으로 평가되어 의도한 분기를 타지 않습니다 — run은 실패 없이 끝나 결함이 숨습니다",
    checkBPass: "참조하는 변수가 모두 정의돼 있습니다",
    /** na — 현재 판정에선 도달하지 않지만(B는 항상 pass/fail) 타입 완전성을 위해 둔다. */
    checkBNa: "참조하는 변수가 없어 점검할 것이 없습니다",

    // ── 점검 C: 끊긴 추출 체인 ──
    checkCFailTitle: (n: number) => `추출한 변수 ${n}개를 아무도 쓰지 않습니다`,
    checkCFailWhy: "인증 토큰이 끊겼을 수 있습니다",
    checkCPass: "추출한 변수를 모두 사용합니다",
    /** na — 실제로 사용자가 보는 유일한 na(추출이 아예 없는 시나리오). */
    checkCNa: "추출한 변수가 없어 점검할 것이 없습니다",
    /** B·C의 위임 링크 — 스텝 칩 대신(spec D14) */
    varsPanelLink: "변수 패널에서 보기",

    // ── D: 시험 실행 (등급 미반영) ──
    testRunNever: "아직 시험 실행으로 확인하지 않았습니다",
    testRunStale: "시험 실행 이후 시나리오가 바뀌었습니다",
    testRunVerified: "현재 내용으로 시험 실행해 확인했습니다",
    testRunScope: "이 브라우저 기준입니다",

    // ── RunDialog 한 줄 ──
    runDialogLine: (level: string, failed: number) => `시나리오 신뢰도: ${level} (${failed}건)`,
    /** B fail 전용 분기 — 등급 단어 대신 결과를 말한다(spec §7.3) */
    runDialogBFail: "이대로 실행하면 시작하자마자 모든 VU가 실패합니다",
    /** uncovered가 전부 cond-only일 때 — run은 완주하고 분기만 오분류(spec US2). 문안 확정: spec §6. */
    runDialogBFailCond: "이대로 실행하면 조건이 빈 값으로 평가되어 의도한 분기를 타지 않습니다",
    runDialogLink: "에디터에서 보기",
  },
  monitor: {
    /** 보드 내보내기/가져오기(ops-monitor-export) — 문구 정본: 슬라이스 global-constraints 표 */
    transfer: {
      exportSelected: (n: number) => `선택한 보드 내보내기 (${n})`,
      importFromFile: "파일에서 가져오기",
      tooManyToExport: "한 번에 50개까지 내보낼 수 있습니다",
      selectAll: "모든 보드 선택",
      selectBoard: (name: string) => `'${name}' 선택`,
      plaintextNotice:
        "환경 값과 시나리오·성공 조건에 직접 적은 값(비밀번호·토큰 포함)이 그대로 파일에 담깁니다. 파일 보관에 주의하세요.",
      exportGone: "내보낼 보드 중 이미 지워진 것이 있습니다. 목록을 새로 고친 뒤 다시 고르세요.",
      exportFromSettings: "파일로 내보내기",
      unsavedTitle: "저장되지 않은 내용",
      unsavedBody: "저장되지 않은 내용이 있습니다. 저장 후 내보내시겠습니까?",
      cancel: "취소",
      saveAndExport: "저장 후 내보내기",
      tooLarge: "파일이 너무 큽니다(최대 32MB).",
      errorTitle: "가져올 수 없습니다",
      close: "닫기",
      conflictTitle: "이 PC에 이미 있는 항목과 겹칩니다",
      conflictLead: "아무것도 가져오지 않았습니다. 겹치는 항목:",
      conflictNote: "겹치는 보드를 덮어쓰거나 새 보드로 추가하는 기능은 아직 없습니다.",
      conflictBoard: (name: string) => `보드 '${name}': 이 PC에 이미 있음`,
      conflictScenario: (name: string, board: string) =>
        `시나리오 '${name}': 이 PC의 것과 내용이 다름(보드 '${board}'이(가) 사용)`,
      conflictEnv: (name: string, board: string) =>
        `환경 '${name}': 이 PC의 것과 내용이 다름(보드 '${board}'이(가) 사용)`,
      resultHead: (n: number, parts: string) => `보드 ${n}개 가져옴${parts ? `(${parts})` : ""}`,
      resultAdded: (a: number) => `새로 ${a}`,
      resultScenarios: (added: number, used: number) =>
        `시나리오: ${[added ? `새로 ${added}` : "", used ? `기존 것 사용 ${used}` : ""].filter(Boolean).join(" · ")}`,
      resultEnvs: (added: number, used: number) =>
        `환경: ${[added ? `새로 ${added}` : "", used ? `기존 것 사용 ${used}` : ""].filter(Boolean).join(" · ")}`,
      renamed: (to: string, kind: string, from: string) =>
        `이름이 겹쳐 '${to}'(으)로 추가: ${kind} '${from}'`,
      kindBoard: "보드",
      kindEnv: "환경",
      kindScenario: "시나리오",
      warningHead: (name: string) => `보드 '${name}' 확인 필요:`,
      defaultFileSingle: (safe: string) => `${safe || "monitor-board"}.handicap-board.json`,
      defaultFileMulti: (n: number) => `monitor-boards-${n}.handicap-board.json`,
    },
    listTitle: "모니터",
    newBoard: "새 모니터",
    openDisplay: "화면 열기",
    panelCount: (n: number) => `칸 ${n}개`,
    enabledOn: "점검 중",
    enabledOff: "꺼짐",
    boardName: "이름",
    fontScale: "글자 크기",
    fontScaleOptions: { small: "작게", medium: "보통", large: "크게", xlarge: "아주 크게" },
    displayStyle: "화면 방식",
    displayStyleOptions: {
      fill: "신호등 (칸 전체 색)",
      border: "테두리 (기본)",
      focus: "실패만 크게",
    },
    blink: "깜빡임",
    blinkOptions: { off: "끄기", fail: "실패만", slow_and_fail: "느림+실패" },
    recordLimit: "점검 기록 상한 (KB)",
    recordLimitHint: (x: string) => `이 보드 최대 약 ${x} MB (본문 기준)`,
    recordLimitRange: "16~1024 사이로 입력하세요",
    recordTitle: (title: string, when: string) => `${title} · ${when}`,
    recordMissing: "이 점검의 기록이 없습니다 — 기록은 막대 구간만큼만 보관되어 이미 지워졌습니다",
    recordLoadError: (msg: string) => `기록을 불러오지 못했습니다: ${msg}`,
    recordNoTraceConfig: "요청을 보내기 전에 멈췄습니다(설정 오류) — 요청·응답 기록 없음",
    recordNoTraceTimeout: "응답이 오기 전에 시간 초과 — 요청·응답 기록 없음",
    recordTraceError: (e: string) => `점검 준비 중 오류: ${e}`,
    recordTraceCut: "점검이 중간에 끊겨 그 전 스텝까지만 기록됐습니다",
    recordReqHeaders: "요청 헤더",
    recordReqBody: "요청 본문",
    recordRespHeaders: "응답 헤더",
    recordRespBody: "응답 본문",
    recordIfRow: (branch: string) => `조건 분기 → ${branch}`,
    recordMaskedHint: "인증 값은 ••••로 가렸습니다",
    recordReqBodyHidden: "요청 본문은 가려져 있습니다",
    recordReveal: "보기",
    recordHide: "가리기",
    recordRevealAria: (step: string) => `${step} 요청 본문 보기`,
    recordHideAria: (step: string) => `${step} 요청 본문 가리기`,
    recordClipped: (kb: number) => `기록 상한 ${kb}KB에서 잘림`,
    recordEngineTruncated: "1 MiB에서 잘림 — 실제 응답은 더 큼",
    recordTreeTooLarge: "64KB를 넘는 본문은 원문으로 표시합니다",
    recordTreeTooDeep: "너무 깊게 중첩된 본문은 원문으로 표시합니다",
    recordViewTree: "트리",
    recordViewRaw: "원문",
    panels: "칸",
    addSoloPanel: "+ 칸 추가 (단독 실행)",
    addGroup: "+ 점검 묶음 추가 (스텝 골라 칸 여러 개)",
    removePanel: "칸 삭제",
    groupTitle: (n: number) => `점검 묶음 ${n}`,
    groupRunsEvery: (s: number) => `${s}초마다 한 번 실행`,
    groupEnv: (name: string) => `${name} 환경`,
    groupPanelCount: (k: number) => `칸 ${k}`,
    groupAddPanel: "+ 이 묶음에 칸 추가",
    removeGroup: "묶음 삭제",
    stepPick: "볼 스텝",
    stepBranchHint: (name: string) =>
      name.trimEnd().endsWith("분기") ? `(${name} 안)` : `(${name} 분기 안)`,
    stepRequired: "볼 스텝을 선택하세요",
    stepMissingInScenario: "이 스텝이 시나리오에 없습니다",
    mixScenarioNote:
      "이 시나리오에는 흐름 나누기가 있어 운영 모니터에서 점검할 수 없습니다. 칸에는 「흐름 나누기 지원 안 함」으로 보입니다.",
    branchStepsHelp: "분기에 따라 달라지는 스텝은 점검 묶음 칸으로 보세요",
    soloPrefix: "단독 실행",
    wholeScenario: "시나리오 전체",
    summaryStep: (name: string) => `스텝: ${name}`,
    summaryLimit: (n: number) => `제한 ${n}초`,
    expandAll: "모두 펼치기",
    collapseAll: "모두 접기",
    noTitle: "(제목 없음)",
    noScenario: "시나리오 —",
    summaryInterval: (n: number) => `${n}초`,
    summaryConds: (n: number) => `조건 ${n}`,
    summaryDisplays: (n: number) => `표시 ${n}`,
    navTitle: "칸 목록",
    navJumpActions: "저장 · 모니터 시작 ↓",
    navPanelError: "오류 있음",
    panelTitle: "제목",
    scenario: "시나리오",
    scenarioRequired: "시나리오를 선택하세요",
    environment: "환경",
    environmentNone: "환경 없음",
    interval: "점검 주기(초)",
    thresholds: "응답속도 기준선",
    thresholdMs: "ms 이상",
    addThreshold: "+ 기준선 추가",
    removeThreshold: "삭제",
    advanced: "고급",
    advancedSet: (n: number) => `${n}개 설정됨`,
    timeout: "제한 시간(초)",
    latencySource: "표시할 응답 시간",
    latencyTotal: "시나리오 전체",
    barCount: "막대 개수",
    graphMax: "그래프 최대 높이(ms)",
    preview: "미리 실행",
    previewRunning: "실행 중…",
    save: "저장",
    start: "모니터 시작",
    stop: "점검 정지",
    toolbarFullscreen: "전체화면",
    toolbarSettings: "설정으로",
    stopError: (msg: string) => `점검을 멈추지 못했습니다: ${msg}`,
    resume: "점검 시작",
    resumeError: (msg: string) => `점검을 시작하지 못했습니다: ${msg}`,
    statsAvg: "평균",
    statsMax: "최대",
    toolbarStats: "평균·최대",
    statsError: (msg: string) => `평균·최대 표시를 바꾸지 못했습니다: ${msg}`,
    lastCheck: (hms: string) => `마지막 점검 ${hms}`,
    everyN: (n: number) => `${n}초 주기`,
    serverDown: "서버 응답 없음",
    stateOk: "✔ 정상",
    stateSlow: "▲ 느림",
    stateFail: "✖ 실패",
    stateConfigError: "⚠ 설정 오류",
    stateBlocked: "― 확인 못 함",
    stateSkipped: "○ 분기 제외",
    verdictUpstreamFailed: "확인 못 함",
    verdictBranchSkipped: "분기 제외",
    stateStale: "– 확인 불가",
    stateStaleOff: "– 확인 불가 · 점검 꺼짐",
    statePending: "… 확인 중",
    consecutive: (n: number, hms: string) => `${n}회 연속 · ${hms}부터`,
    axisAgo: (label: string) => `${label} 전`,
    conditions: "성공 조건",
    conditionsIntro: "아래 조건을 모두 만족하면 정상 (AND) · 시나리오 자체 판정에 더해서",
    conditionsEmpty: "미리 실행 결과에서 값을 눌러 조건을 만듭니다",
    condAdd: "+ 추가",
    condAddBodyText: "+ 본문 전체 포함 조건",
    condAddAria: (target: string) => `+ 추가 (${target})`,
    condOp: "규칙",
    condOpOptions: {
      eq: "=",
      ne: "≠",
      exists: "키 있음 (null 허용)",
      not_empty: "값 있음 (null·빈값·빈 목록 아님)",
      contains: "글자 포함",
      gt: ">",
      lt: "<",
      gte: "≥",
      lte: "≤",
      one_of: "∈ 여러 값 중 하나",
    },
    condOpLabel: {
      eq: "=",
      ne: "≠",
      exists: "키 있음",
      not_empty: "값 있음",
      contains: "글자 포함",
      gt: ">",
      lt: "<",
      gte: "≥",
      lte: "≤",
      one_of: "∈",
    },
    condOpSpoken: {
      eq: "같음",
      ne: "다름",
      gt: "보다 큼",
      lt: "보다 작음",
      gte: "이상",
      lte: "이하",
      one_of: "여러 값 중 하나",
      contains: "글자 포함",
      exists: "키 있음",
      not_empty: "값 있음",
    },
    condValue: "비교값",
    condPath: "대상 경로",
    condIgnoreCase: "대소문자 무시",
    condTrim: "앞뒤 공백 무시",
    condConfirm: "추가",
    condSave: "저장",
    condCancel: "취소",
    condVolatileHint: "매번 바뀌는 값이면 '='은 매 점검 실패하고 그 값이 화면에 표시됩니다",
    condSecretHint: "이름이 비밀 값처럼 보여 비교값을 채우지 않았습니다",
    condValueOneOfPlaceholder: "0000, 0020",
    condErrOneOf: "후보값을 하나 이상 입력하세요",
    condStepGone: "⚠ 스텝 없음",
    setupNotAddable: "준비 스텝의 값은 아직 칸에 쓸 수 없습니다",
    condEdit: (n: number) => `조건 ${n} 편집`,
    condRemove: (n: number) => `조건 ${n} 삭제`,
    condSaveAria: (n: number) => `조건 ${n} 저장`,
    condMax: "조건은 최대 10개까지 추가할 수 있습니다",
    condChooseCondition: "조건으로 추가",
    condChooseDisplay: "화면에 추가",
    displayTitle: "화면에 표시",
    displayIntro: "판정과 무관 · 최대 2개 · 첫째는 큰 글자, 둘째는 작은 줄",
    displayEmpty: "미리 실행 결과에서 값을 눌러 화면에 표시할 값을 고릅니다",
    displayRank: ["① 큰 글자", "② 작은 줄"],
    displaySwap: "↕ 순서 바꾸기",
    displayRemove: (n: number) => `표시 항목 ${n} 삭제`,
    displayMax: "화면 표시는 최대 2개까지",
    displayDup: "이미 화면에 표시 중",
    displayAuthHeader: "인증 헤더는 화면에 표시할 수 없음",
    displaySecretNote: "이름이 비밀 값처럼 보입니다 — 화면에 늘 보입니다",
    condErrValue: "비교값을 입력하세요",
    condErrNumber: "숫자를 입력하세요",
    condErrTooLong: "비교값은 200자 이하여야 합니다",
    condErrPath: "대상 경로를 입력하세요",
    condTargetBody: (p: string) => p,
    condTargetBodyRoot: "본문",
    condTargetHeader: (n: string) => `헤더 ${n}`,
    condTargetStatus: "상태코드",
    condTargetBodyText: "본문 전체",
    previewHeaders: "응답 헤더",
    previewBodyClickHint: "응답 본문 — 값을 누르면 조건이나 화면 표시를 추가합니다",
    previewOpenFullCondition: "전체 보기·조건",
    axisNow: "지금",
    axisUnit: "(ms)",
    noValue: "—",
    lastCheckNone: "마지막 점검 —",
    notFound: "모니터를 찾을 수 없음",
    emptyList: "아직 만든 모니터가 없습니다. ‘새 모니터’로 운영실 화면을 만들어 보세요.",
    colName: "이름",
    colPanels: "칸",
    colState: "상태",
    deleteBoard: "모니터 삭제",
    deleteConfirm: (name: string) => `‘${name}’ 모니터를 삭제할까요? 점검도 함께 멈춥니다.`,
    deleteConfirmOk: "삭제",
    cancel: "취소",
    loading: "불러오는 중…",
    loadError: (msg: string) => `불러오지 못했습니다: ${msg}`,
    saved: "저장했습니다",
    previewVerdict: "판정",
    previewStep: "스텝",
    previewStatus: "상태",
    previewLatency: "응답 시간",
    previewError: "오류",
    previewBody: "응답 본문",
    previewNoTrace: "시나리오를 실행하지 못했습니다(시간 초과 또는 설정 오류).",
  },
  // 판정 기준 입력 검사 문구(실행 창·스케줄 폼 공용)
  criteria: {
    presetBlocked: "판정 기준에 고칠 값이 있어 프리셋으로 저장할 수 없습니다.",
    errTime: "0 이상 60,000 이하, 소수 셋째 자리까지 적어 주세요.",
    errPercentileRange: "백분위는 0보다 크고 100보다 작은 수(소수 셋째 자리까지)로 적어 주세요.",
    errPercentileFormat: "90처럼 앞의 0·지수 표기 없이 적어 주세요.",
    errPercentileMissing: "백분위를 적어 주세요.",
    errPercentileFixed: (n: string) =>
      `p${n}${josa(`p${n}`, "은/는")} 위의 「최대 p${n}(ms)」 칸을 쓰세요.`,
    errPercentileDuplicate: (n: string) => `p${n} 기준이 이미 있습니다.`,
    errPercentilesMax: "백분위 기준은 10개까지입니다.",
    meanLabel: "평균 응답 시간(ms)",
    maxLabel: "최대 응답 시간(ms)",
    meanHelp:
      "평균은 느린 응답 몇 건이 있어도 낮게 나올 수 있습니다. 대부분의 사용자가 겪는 속도를 보려면 p95를 함께 거세요.",
    percentilesTitle: "다른 백분위 기준 (선택)",
    addPercentile: "+ 백분위 기준 추가",
    percentileAria: (i: number) => `백분위 ${i}`,
    percentileMsAria: (i: number) => `기준 ${i}`,
    removePercentile: (i: number) => `백분위 기준 ${i} 삭제`,
    stepMean: "평균(ms)",
    stepMax: "최대(ms)",
    stepPercentile: "백분위(ms)",
    stepPercentileAria: (i: number) => `스텝 기준 ${i} 백분위`,
    maxRowsHint: "백분위 기준은 10개까지 걸 수 있습니다",
  },
  print: {
    stair: {
      title: "계단 부하 판정 결과",
      continued: " (이어짐)",
      summaryNote: "계단 표는 표준 보고서에 있습니다.",
      summary: {
        detail: (rps: string) => `처리량 ${rps} req/s`,
        detailP95: (rps: string, p95: string) => `처리량 ${rps} req/s · 95% 응답 시간 ${p95} ms`,
        saturated: (t: string, last: string, d: string) =>
          `목표 ${t} iter/s 계단부터 포화했고, 마지막 정상 계단은 ${last} iter/s입니다(${d}).`,
        saturatedNoLast: (t: string) => `목표 ${t} iter/s 계단부터 포화했고, 정상 계단이 없습니다.`,
        unconfirmed: (t: string, last: string, d: string) =>
          `목표 ${t} iter/s 계단에서 포화가 의심되지만 다음 계단으로 확인하지 못했습니다. 마지막 정상 계단은 ${last} iter/s입니다(${d}).`,
        unconfirmedNoLast: (t: string) =>
          `목표 ${t} iter/s 계단에서 포화가 의심되지만 다음 계단으로 확인하지 못했습니다. 정상 계단이 없습니다.`,
        allOk: (t: string, d: string) =>
          `목표 ${t} iter/s까지 모든 계단이 정상이었고 포화 지점은 찾지 못했습니다(${d}).`,
        okThenUnmeasured: (t: string, d: string) =>
          `목표 ${t} iter/s까지 정상이었고 이후 계단은 측정되지 않았습니다(${d}).`,
        collapsed: (t: string, last: string, d: string) =>
          `목표 ${t} iter/s 계단에서 무너져 자동 정지했습니다. 한계는 마지막 정상 계단 ${last} iter/s와 ${t} iter/s 사이로 보입니다(${d}).`,
        collapsedNoLast: (t: string) =>
          `목표 ${t} iter/s 계단에서 무너져 자동 정지했습니다. 정상으로 확인된 계단이 없습니다.`,
        continued: (t: string, last: string, d: string) =>
          `목표 ${t} iter/s 계단이 실패한 뒤 자동 정지했습니다. 한계는 마지막 정상 계단 ${last} iter/s와 ${t} iter/s 사이로 보입니다(${d}).`,
        continuedNoLast: (t: string) =>
          `목표 ${t} iter/s 계단이 실패한 뒤 자동 정지했습니다. 정상으로 확인된 계단이 없습니다.`,
      },
      kpi: {
        unitTarget: "iter/s",
        unitThroughput: "req/s",
        unitMs: "ms",
        none: "–",
        lastOk: {
          label: "마지막 정상 계단",
          explain: "판정 기준 안에서 버틴 가장 높은 목표입니다.",
          noneValue: "없음",
          noneExplain: "정상으로 판정된 계단이 없습니다.",
          where: (n: number) => `${n}번째 계단`,
          achieved: (v: string) => `달성 ${v} iter/s`,
        },
        throughput: {
          label: "그 계단의 처리량",
          explain: "마지막 정상 계단에서 1초에 처리한 요청 수.",
          errorRate: (v: string) => `오류율 ${v}`,
        },
        p95: {
          label: "그 계단의 95% 응답 시간",
          explain: "마지막 정상 계단에서 100번 중 95번은 이 시간 안에 답을 받았습니다.",
          p99: (v: string) => `p99 ${v} ms`,
        },
        saturation: {
          label: "포화 시작",
          labelSuspect: "포화 의심",
          explain: "이 목표부터 판정 기준을 넘었습니다.",
          explainSuspect: "다음 계단으로 확인하기 전에 측정이 끝났습니다.",
          explainCollapsed: "이 계단에서 무너져 자동 정지했습니다.",
          explainContinued: "이 계단이 실패한 뒤 자동 정지했습니다.",
          between: (above: string, u: string) => `한계는 ${above}~${u} iter/s 사이`,
          below: (u: string) => `한계는 ${u} iter/s보다 아래`,
          notFound: "못 찾음",
          explainAllOk: "모든 계단이 정상입니다. 더 높은 목표로 다시 측정하세요.",
          explainUnmeasured: "이후 계단은 측정되지 않았습니다.",
        },
      },
    },
    page: {
      openPrint: "보고서 인쇄",
      kindGroup: "보고서 종류",
      standard: "표준판",
      summary: "요약판",
      print: "인쇄 / PDF 저장",
      back: "돌아가기",
      urlHint: "인쇄가 안 되면 브라우저에서 이 주소를 여세요",
      copy: "주소 복사",
      copied: "복사했습니다",
      ladderNotice: "1장에 맞추려고 일부를 줄였습니다(표준판에 전체)",
      loading: "보고서를 준비하는 중…",
      notTerminal: "측정이 끝난 뒤 출력할 수 있습니다",
      loadFailed: (reason: string) => `보고서를 불러오지 못했습니다: ${reason}`,
    },
    cmp: {
      none: "–",
      metric: {
        errorRate: "오류율",
        errorRateHint: "전체 요청 중 실패한 비율",
        p99: "99% 응답 시간",
        p99Hint: "느린 쪽 1% 요청을 뺀 나머지가 이 시간 안에 끝난 값",
        p95: "95% 응답 시간",
        p95Hint: "느린 쪽 5% 요청을 뺀 나머지가 이 시간 안에 끝난 값",
        p90: "90% 응답 시간",
        p90Hint: "느린 쪽 10% 요청을 뺀 나머지가 이 시간 안에 끝난 값",
        max: "최대 응답 시간",
        maxHint: "가장 오래 걸린 요청 하나의 응답 시간",
        mean: "평균 응답 시간",
        meanHint: "모든 요청 응답 시간의 평균",
        rps: "처리량",
        rpsHint: "초당 처리한 요청 수",
        count: "전체 요청 수",
        countHint: "",
        notMeasured: "–",
      },
      change: {
        isNew: "새로 생김",
        cutNoPct: "변화율 계산 불가",
        withinFive: "±5% 이내",
        smallDiff: "차이 작음",
        pct: (pct: number, word: string) => `${pct}% ${word}`,
        underOne: (word: string) => `1% 미만 ${word}`,
        shortened: "단축",
        decreased: "감소",
        increased: "증가",
        better: "좋아짐",
        worse: "나빠짐",
        similar: "비슷",
        up: "늘어남",
        down: "줄어듦",
        reference: "참고용",
        none: "–",
      },
      fair: {
        titles: {
          load: "부하 조건",
          env: "환경 변수",
          scenario: "시나리오 내용",
          criteria: "판정 기준",
        },
        statusName: "측정 상태",
        statusRuleName: "오류 집계 규칙",
        latencyRuleName: "응답 시간 판정 규칙",
        latencyBasisLine: (before: string, after: string) =>
          `응답 시간 기준이 다릅니다 — 이전 측정은 「${before}」, 이후 측정은 「${after}」입니다. 응답 시간 차이에는 본문을 받는 시간이 들어 있습니다.`,
        rulesName: "판정 규칙",
        connectionLine: (before: string, after: string) =>
          `연결 방식이 다릅니다(이전: ${before}, 이후: ${after}). ${CONNECTION_MODE_TAIL}`,
        checkModeNames: {
          legacyNone: "검사 없음",
          default: "400 이상은 오류",
          codes: "적은 코드만 통과",
          any: "보지 않음",
        },
        assertModeChanged: (no: string, a: string, b: string) =>
          `${no}의 상태 코드 검사 방식 바뀜: ${a} → ${b}`,
        assertCodesChanged: (no: string, a: string, b: string) =>
          `${no}의 기대 코드 바뀜: ${a} → ${b}`,
        unreadable: "설정을 읽을 수 없음",
        scenarioUnreadable: "시나리오를 읽지 못해 확인하지 못함",
        sizeClosed: "동시 사용자",
        sizeOpen: "초당 목표",
        sizeMixed: "크기",
        connect: "연결 제한 시간",
        maxInFlight: "동시 요청 상한",
        data: "데이터 연결",
        setupShare: "준비 스텝 실행",
        stair: "계단 시험 설정",
        basis: "집계 기준",
        other: "그 밖의 설정",
        itemJoin: " · ",
        keyJoin: ", ",
        loadDiff: (names: string, rest: number) =>
          `${names}${rest > 0 ? ` 외 ${rest}개` : ""} 다름`,
        envSame: (n: number) => (n === 0 ? "사용 안 함" : `${n}개 모두 같음`),
        envDiff: (n: number, names: string, rest: number) =>
          `${n}개 다름: ${names}${rest > 0 ? ` 외 ${rest}개` : ""}`,
        scenarioSame: (n: number) => `단계 ${n}개 · 내용 같음`,
        scenarioDiff: (n: number, first: string, rest: number) =>
          `${n}곳 다름: ${first}${rest > 0 ? ` 외 ${rest}곳` : ""}`,
        scenarioOther: "그 밖의 설정 다름(쉬는 시간·반복·조건·헤더·본문 등)",
        stepAdded: (no: string) => `${no} 단계 추가됨`,
        stepRemoved: (no: string) => `${no} 단계 삭제됨`,
        stepReordered: "단계 순서 바뀜",
        stepRequest: (no: string) => `${no} 요청(방식·주소) 바뀜`,
        assertAdded: (no: string) => `${no}에 응답 코드 검사 추가됨`,
        assertRemoved: (no: string) => `${no}에서 응답 코드 검사 제거됨`,
        assertChanged: (no: string) => `${no}의 응답 코드 검사 바뀜`,
        bodyChanged: (no: string) => `${no}의 본문 검사 바뀜`,
        setupBodyChanged: (no: string) => `준비 스텝 ${no}의 본문 검사 바뀜`,
        extractAdded: (no: string) => `${no}에 값 꺼내기 추가됨`,
        extractRemoved: (no: string) => `${no}에서 값 꺼내기 제거됨`,
        criteriaSame: (n: number) => (n === 0 ? "기준 없음" : `기준 ${n}개 같음`),
        criteriaDiff: (n: number) => `기준 ${n}개 다름`,
        criteriaOneSided: "한쪽만 기준 있음",
        aborted: (side: string, dur: string | null) =>
          `▲ ${side} 측정은 도중에 중단되었습니다${dur === null ? "" : `(${dur}까지 측정)`}`,
        failed: (side: string) => `▲ ${side} 측정은 실패로 끝났습니다`,
        oneLine: (same: string[], diff: string[]) =>
          [
            same.length > 0 ? `${same.join("·")} 같음` : "",
            diff.length > 0 ? `${diff.join("·")} 다름` : "",
          ]
            .filter((s) => s !== "")
            .join(" / "),
      },
      cond: {
        none: "–",
        differs: "다름",
        differsTag: " · 다름",
        unreadable: "읽을 수 없음",
        statusRule: "오류 집계 규칙",
        latencyRule: "응답 시간 판정 규칙",
        latencyRuleText: {
          1: "ms 정수로 내려 비교",
          2: "µs까지 정확히 비교",
        } as Record<1 | 2, string>,
        statusRuleText: {
          1: "검사 없는 스텝은 모두 통과",
          2: "검사 없는 스텝은 400 이상이 오류",
        } as Record<1 | 2, string>,
        envCount: "환경 변수 개수",
        envCountDiff: (n: number, keys: number) => `${n}개 · 다른 키 ${keys}개`,
        criteriaCount: "판정 기준 개수",
        scenarioKinds: {
          steps: "시나리오 단계 구성",
          request: "시나리오 요청",
          assert: "시나리오 응답 코드 검사",
          extract: "시나리오 값 꺼내기",
          other: "시나리오 그 밖의 설정",
        },
        count: (n: number) => `${n}개`,
        inFlight: (n: number) => `${n}건`,
        policyNames: {
          per_vu: "사용자마다 고정",
          iter_sequential: "반복마다 순서대로",
          iter_random: "반복마다 무작위",
          unique: "한 번씩만 사용",
        } satisfies Record<BindingPolicy, string>,
        policyJoin: "·",
        setupBindingPerRow: (u: "slot" | "vu") => `${u === "slot" ? "슬롯" : "VU"}마다 한 행 고정`,
        setupBindingOnce: "첫 행만",
        dataLine: (n: number, policies: string) => `${n}개 연결(${policies})`,
        stairLine: (steps: number, hold: string) => `${steps}계단 · 계단마다 ${hold} 유지`,
        basisSteady: (ramp: number, discard: number) => {
          const parts = [
            ...(ramp > 0 ? [`상승 ${ramp}초`] : []),
            ...(discard > 0 ? [`버림 ${discard}초`] : []),
          ];
          return parts.length > 0 ? `유지 구간(${parts.join("·")} 제외)` : "유지 구간";
        },
        basisWhole: "전체 구간",
      },
      db: {
        tickSec: (n: number) => `${n}초`,
        tickMs: (n: number) => `${n}ms`,
        baseline: (text: string) => `기준 ${text}`,
        faster: "빨라짐",
        slower: "느려짐",
        similar: "= 비슷",
        crossIn: "기준 안으로",
        crossOver: "기준 초과",
        onlyBefore: "(이후 측정에 없음)",
        onlyAfter: "(이전 측정에 없음)",
        legendBefore: "이전",
        legendAfter: "이후",
        legendArrow: "화살표 왼쪽 = 빨라짐, 오른쪽 = 느려짐",
        ariaBefore: "회색 점 = 이전",
        ariaAfter: "파란 점 = 이후",
        ariaBase: (label: string) => `빨간 점선 = ${label}`,
        value: (before: string, after: string) => `${before} → ${after}`,
        pct: (sign: string, n: number) => `(${sign}${n}%)`,
        ariaLabel: (value: string, word: string) => (word ? `${value} ${word}` : value),
      },
      err: {
        residual: "응답 받은 뒤 실패",
        other: "그 밖의 코드",
        otherPart: (code: number, before: string, after: string) =>
          `${code} ${before}건 → ${after}건`,
        otherNote: (parts: string[]) => `그 밖의 코드: ${parts.join(", ")}`,
      },
      overlay: {
        aria: "이전·이후 처리량과 오류를 시간 순서로 겹쳐 그린 그래프",
        legendBeforeRps: "이전 처리량",
        legendAfterRps: "이후 처리량",
        legendBeforeErr: "이전 오류(건/초)",
        legendAfterErr: "이후 오류(건/초)",
        legendNoErrors: "두 측정 모두 오류 없음",
        readingPrefix: "읽는 법: ",
        readingDropped: (before: string) =>
          `이전에는 ${before} 지점부터 오류가 쌓였지만, 이후에는 거의 없습니다.`,
        readingBoth: (before: string, after: string) =>
          `두 측정 모두 오류가 있습니다(이전 ${before}부터, 이후 ${after}부터).`,
        readingAfterOnly: (after: string) => `이후 측정에서 ${after} 지점부터 오류가 생겼습니다.`,
        readingNone: "두 측정 모두 오류가 없었습니다. 선은 1초에 처리한 요청 수입니다.",
        durationNote: (before: string, after: string) =>
          `(측정 시간이 다릅니다: 이전 ${before}, 이후 ${after})`,
        latency: {
          title: "평균 응답 시간 (ms)",
          aria: "이전·이후 평균 응답 시간을 시간 순서로 겹쳐 그린 그래프",
          legendBefore: "이전 평균 응답 시간",
          legendAfter: "이후 평균 응답 시간",
          missingBefore: "이전 측정에는 응답 시간 값이 없습니다.",
          missingAfter: "이후 측정에는 응답 시간 값이 없습니다.",
          caption: (bin: string) =>
            `모든 단계의 요청을 합친 값입니다. 한 칸 = ${bin}, 그 칸 안 요청 전체의 평균입니다.`,
        },
      },
      speed: {
        aria: "이전·이후 모든 단계의 응답 속도 구간 비교",
        colRun: "측정",
        boundary: (b: string) => `${b} 기준`,
        warn: "▲ 두 측정의 응답 시간 판정 기준이 달라 구간을 그대로 비교할 수 없습니다.",
        warnRule:
          "▲ 두 측정은 응답 시간 경계를 세는 규칙이 달라(이전 run은 ms 정수로 내려 셈) 구간을 그대로 비교할 수 없습니다.",
      },
      star: {
        before: "이전",
        after: "이후",
        tail: " 이 단계의 오류율 비교는 참고용입니다.",
        notCountedOtherCounts: (step: string, code: string, n: string, side: string) =>
          `'${step}'의 ${code} ${n}건은 ${side} 측정에서 오류율에 포함되지 않았습니다(다른 측정에서는 오류로 셉니다).`,
        notCountedOtherUnknown: (
          step: string,
          code: string,
          n: string,
          side: string,
          other: string,
        ) =>
          `'${step}'의 ${code} ${n}건은 ${side} 측정에서 오류율에 포함되지 않았습니다(${other} 측정에서는 같은 응답을 오류로 세는지 확정할 수 없습니다).`,
        unknown: (step: string, code: string, n: string, side: string) =>
          `'${step}'의 ${code} ${n}건이 ${side} 측정에서 오류로 세었는지 확정할 수 없습니다.`,
        countedOnly: (step: string, code: string, n: string, side: string) =>
          `'${step}'의 ${code} ${n}건은 ${side} 측정에서만 오류로 세었습니다.`,
        countedOtherUnknown: (step: string, code: string, n: string, side: string, other: string) =>
          `'${step}'의 ${code} ${n}건은 ${side} 측정에서 오류로 세었지만, ${other} 측정에서는 같은 응답을 오류로 세는지 확정할 수 없습니다.`,
        more: (n: number) => `외 ${n}곳`,
        join: " ",
      },
      issues: {
        noResponse: "응답 없음",
        merge: (head: string, rest: string) => `${head}. ${rest}`,
        wordJoin: " · ",
        sentenceJoin: " ",
        codeLine: (code: string, name: string) => `${code} ${name}`,
        notSent: "보내지 않음",
        stepStatus: (label: string, words: string, rate: string | null) =>
          `${label}: ${words}${rate === null ? "" : ` (${rate})`}`,
        ofStep: (label: string, sentence: string) => `${label}의 ${sentence}`,
        unchanged: (code: string, n: string) => `${code} ${n}건은 그대로입니다.`,
        increased: (code: string, before: string, after: string) =>
          `${code} ${before}건 → ${after}건으로 늘었습니다.`,
        appeared: (code: string, n: string) => `${code} ${n}건이 새로 생겼습니다.`,
      },
      headline: {
        title: "비교 결과",
        words: {
          improved: "개선",
          worsened: "악화",
          mixed: "엇갈림",
          similar: "비슷",
          incomparable: "비교 불가",
          reference: "참고용",
        },
        counts: (total: number, good: number, similar: number, bad: number) =>
          `주요 지표 ${total}개 중 ${good}개 좋아짐 · ${similar}개 비슷 · ${bad}개 나빠짐`,
        verdictFail: "✕",
        verdictPass: "●",
        verdictTail: (before: string, after: string) => ` · 판정 ${before} → ${after}`,
        verdictLine: (before: string, after: string) => `판정 ${before} → ${after}`,
        total: (n: number) => `주요 지표 ${n}개 중`,
        betterCount: (n: number) => `${n}개 좋아짐`,
        similarCount: (n: number) => `${n}개 비슷`,
        worseCount: (n: number) => `${n}개 나빠짐`,
        countJoin: " · ",
        reference: "조건이 달라 단정하지 않음",
        incomparable: "요청이 실행되지 않은 측정이 있어 비교하지 않았습니다",
      },
      lines: {
        title: "요약 (자동 작성)",
        incomparable: "요청이 실행되지 않은 측정이 있어 비교하지 않았습니다.",
        verdictChanged: (before: LinePart, after: LinePart): LinePart[] => [
          plain("판정이 "),
          before,
          plain(" → "),
          after,
          plain(`${josa(after.text, "으로/로")} 바뀌었습니다.`),
        ],
        verdictSame: (word: LinePart): LinePart[] => [
          plain("판정은 두 측정 모두 "),
          word,
          plain("입니다."),
        ],
        verdictWords: (before: LinePart, after: LinePart): LinePart[] => [
          plain("판정은 이전 "),
          before,
          plain(", 이후 "),
          after,
          plain("입니다."),
        ],
        allMet: (n: number) => `기준 ${n}개를 모두 지켰습니다.`,
        sentenceJoin: " ",
        biggest: (name: string, before: string, after: string, change: string): LinePart[] => [
          strong(`${name} ${before} → ${after}`),
          plain(` (${change}).`),
        ],
        codeZeroed: (label: string, code: string, n: string): LinePart[] => [
          plain(`'${label}'의 `),
          strong(`${code} ${n}건이 0건`),
          plain("이 되었습니다."),
        ],
        codeReduced: (label: string, code: string, n: string, m: string): LinePart[] => [
          plain(`'${label}'의 `),
          strong(`${code} ${n}건이 ${m}건`),
          plain("으로 줄었습니다."),
        ],
        codeIncreased: (label: string, code: string, n: string, m: string): LinePart[] => [
          plain(`'${label}'의 `),
          strong(`${code} ${n}건이 ${m}건`),
          plain("으로 늘었습니다."),
        ],
        codeAppeared: (label: string, code: string, m: string): LinePart[] => [
          plain(`'${label}'의 `),
          strong(`${code} ${m}건`),
          plain("이 새로 생겼습니다."),
        ],
        opposite: (name: string, before: string, after: string, rose: boolean): LinePart[] => [
          plain(`반면 ${name}${josa(name, "은/는")} `),
          strong(`${before} → ${after}`),
          plain(`${josa(after, "으로/로")} ${rose ? "늘었습니다" : "줄었습니다"}.`),
        ],
        reference: (names: string, rest: number): LinePart[] => {
          const tail = rest > 0 ? ` 외 ${rest}개` : "";
          return [
            plain("두 측정의 "),
            strong(names),
            plain(`${tail}${josa(names + tail, "이/가")} 달라 이 비교는 참고용입니다.`),
          ];
        },
        nameJoin: "·",
        setupFailed: (
          unit: "user" | "slot" | null,
          before: string,
          after: string,
          rose: boolean,
        ): LinePart[] => {
          const verb = rose ? "늘었습니다" : "줄었습니다";
          if (unit === null) {
            return [plain(`준비 실패가 ${before}에서 ${after}${josa(after, "으로/로")} ${verb}.`)];
          }
          const [noun, counter] = unit === "user" ? ["사용자", "명"] : ["슬롯", "개"];
          return [
            plain(
              `준비에 실패한 ${noun}${josa(noun, "이/가")} ${before}${counter}에서 ${after}${counter}${josa(counter, "으로/로")} ${verb}.`,
            ),
          ];
        },
      },
      doc: {
        kicker: "성능 비교 보고서",
        title: (name: string) => `${name} — 이전·이후 비교`,
        roleBefore: "이전",
        roleAfter: "이후",
        footerTitle: (name: string) => `${name} 이전·이후 비교`,
        footerIds: (before: string, after: string) => ` · ${before} → ${after}`,
      },
      view: {
        titles: {
          overview: "종합",
          kpi: "핵심 지표 비교",
          dumbbell: "단계별 95% 응답 시간 변화",
          meanDumbbell: "단계별 평균 응답 시간 변화",
          errors: "단계별 오류 변화",
          overlay: "시간에 따른 변화 — 겹쳐 보기",
          speed: "응답 속도 구간 비교 (모든 단계)",
          cond: "측정 조건 대조",
          issues: "남은 문제",
        },
        continued: " (이어짐)",
        verdictPrefix: "판정",
        sideSep: " · ",
        sectionNo: (no: string) => `${no}. `,
        pairArrow: "→",
        quoted: (label: string) => `"${label}"`,
        reasonLabel: (side: string) => `${side} 측정 사유`,
        fairSame: "같음",
        fairDiff: "다름",
        fairSameGlyph: "●",
        fairDiffGlyph: "▲",
        warnGlyph: "▲",
        kpiColMetric: "지표",
        kpiColBefore: "이전",
        kpiColAfter: "이후",
        kpiColChange: "변화",
        kpiColBars: "한눈에 보기",
        kpiBarsLegend: "회색 = 이전 · 파랑 = 이후",
        kpiNote:
          "변화가 5% 이내면 '비슷'으로 표시합니다. 응답 시간·오류율은 낮아지면, 처리량은 높아지면 좋아진 것입니다.",
        dbColStep: "단계",
        dbColValue: "이전 → 이후",
        errColStep: "단계",
        errColRate: "오류율",
        errColRateSub: "이전 → 이후",
        errGroup: "응답 코드별 건수",
        errGroupSub: "(이전 → 이후, 둘 중 한쪽이라도 나온 코드만)",
        errColChange: "변화",
        errRemaining: "남은 문제",
        condColItem: "항목",
        condColBefore: "이전",
        condColAfter: "이후",
        issuesNone: "남은 문제 없음",
        issuesNoneBody: "이후 측정에서 문제 단계와 줄지 않은 오류가 없습니다.",
        issuesIncomparable: "요청이 실행되지 않은 측정이 있어 확인하지 않았습니다.",
        issuesMore: (n: number) => `외 ${n}개`,
        issuesMoreSummary: (n: number) => `외 ${n}개 — 표준판 참조`,
      },
      page: {
        openPrint: "비교 보고서 인쇄",
        tooFew: "비교하려면 측정을 2개 이상 고르세요",
        foreign: "이 시나리오의 측정이 아니거나 없는 측정이 있어 비교 보고서를 만들 수 없습니다",
        pairGroup: "비교할 측정",
        pairSelect: (n: number) => `비교할 측정 ${n}`,
        pairOption: (label: string, when: string) => `${label} · ${when}`,
        noStart: "–",
      },
    },
    fmt: {
      msUnderOne: "1ms 미만",
      capSec: "60초 이상",
      orMore: (s: string) => `${s} 이상`,
      ms: (n: number) => `${n}ms`,
      sec: (v: string) => `${v}초`,
      pctUnderTenth: "0.1% 미만",
      msExact: (s: string) => `${s}ms`,
      pctUnder: (unit: string) => `${unit}% 미만`,
      tiny: "(기준과 차이가 아주 작음)",
      rpsUnit: "건/초",
      noTarget: "–",
      targetMore: (n: number) => ` 외 ${n}곳`,
    },
    table: {
      class2xx: "2xx",
      class2xxSub: "성공 계열",
      class3xx: "3xx",
      class3xxSub: "이동 계열",
      none: "응답 없음",
      noneSub: "코드 없음",
      notSent: "보내지 않음",
      residual: "그중: 응답 받은 뒤 실패",
      residualSub: "(어느 코드였는지는 기록되지 않음)",
      folded4xx: "기타 4xx",
      folded5xx: "기타 5xx",
      foldedOther: "기타 코드",
      codeNames: {
        400: "잘못된 요청",
        401: "인증 필요",
        403: "권한 없음",
        404: "없는 주소",
        405: "허용 안 된 방식",
        408: "요청 시간 초과",
        409: "충돌",
        413: "요청이 너무 큼",
        415: "지원 안 하는 형식",
        422: "처리할 수 없는 내용",
        429: "요청이 너무 많음",
        500: "서버 오류",
        501: "지원 안 함",
        502: "중계 서버 오류",
        503: "서버가 바쁨",
        504: "중계 시간 초과",
      } as Record<number, string>,
    },
    status: {
      error: "✕ 오류",
      slow: "▲ 느림",
      hasErrors: "▲ 오류 있음",
      uncounted: "▲ 오류 제외",
      unknown: "▲ 확인 불가",
      ok: "● 정상",
      notRun: "– 실행 안 됨",
      errorSmall: (pct: string) => `오류 ${pct}`,
      short: {
        error: "오류",
        slow: "느림",
        hasErrors: "오류 있음",
        uncounted: "오류 제외",
        unknown: "확인 불가",
      },
      remainder: {
        error: "오류",
        caution: "주의",
        ok: "정상",
        notRun: "실행 안 됨",
        line: (n: number, parts: string) => `나머지 ${n}개 단계: ${parts} (전체 목록은 표준판)`,
        allOk: (n: number) => `나머지 ${n}개 단계: 모두 정상`,
      },
    },
    callout: {
      // b는 fmtPct 결과: "3.0%"(퍼센트'가') 또는 "0.1% 미만"(미만'이')
      uncounted: (items: string, a: string, b: string) =>
        `확인 필요: ${items}은 응답 코드 검사가 없어 오류율에 포함되지 않았습니다. 포함하면 오류율은 ${a} → ${b}${b.endsWith("%") ? "가" : "이"} 됩니다. 이 단계에 응답 코드 검사를 추가하길 권합니다.`,
      uncountedRule2: (items: string, a: string, b: string) =>
        `확인 필요: ${items}은 상태 코드를 보지 않도록 정한 단계라 오류율에 포함되지 않았습니다. 포함하면 오류율은 ${a} → ${b}${b.endsWith("%") ? "가" : "이"} 됩니다.`,
      unknownRule2: (items: string) =>
        `${items}은 오류에 포함됐는지 확정할 수 없습니다(상태 코드를 보지 않고 값을 꺼내거나 본문을 검사하는 단계).`,
      unknown: (items: string) =>
        `${items}은 오류에 포함됐는지 확정할 수 없습니다(응답 코드 검사 없이 값을 꺼내는 단계). 응답 코드 검사를 추가하면 정확히 판정할 수 있습니다.`,
      item: (name: string, code: number, n: string) => `'${name}'의 ${code} 응답 ${n}건`,
      more: (n: number) => ` 외 ${n}곳`,
      oneLine: (n: number) => `확인 필요: 응답 코드 검사가 없는 단계 ${n}곳 — 표준판 참조`,
      oneLineRule2: (n: number) => `확인 필요: 상태 코드를 보지 않는 단계 ${n}곳 — 표준판 참조`,
    },
    legend: {
      error: "✕ 오류: 단계 오류율이 기준을 넘음",
      caution: "▲ 주의: 느림·오류 있음·검사 확인 필요",
      ok: "● 정상",
      counted: "오류에 포함된 응답",
      strongest: "그중 가장 많은 것",
      uncounted: "오류에서 제외된 응답(검사 없음)",
      uncountedRule2: "오류에서 제외된 응답(상태 코드 안 봄)",
      unknown: "확인 불가(?)",
      residual: "‘그중’ 열은 앞 칸들에 이미 포함된 건수입니다(더하지 마세요)",
      short: "✕ 오류 · ▲ 주의 · ● 정상",
    },
    verdict: {
      title: "종합 판정",
      fail: "✕ 부적합",
      pass: "● 적합",
      notJudged: "판정 안 함",
      notEvaluable: "평가 불가",
      noCriteria: "기준 미설정",
      subFail: (n: number, m: number) => `평가한 기준 ${n}개 중 ${m}개 미달`,
      subPass: (n: number) => `평가한 기준 ${n}개 모두 달성`,
      subZero: "요청이 실행되지 않아 판정하지 않았습니다",
      subAborted: "측정이 중단되어 판정하지 않았습니다",
      subFailed: "측정이 실패해 판정하지 않았습니다",
      subNotEvaluable: "평가할 수 있는 기준이 없었습니다(데이터 부족)",
      subNoCriteria: "판정 기준을 정하지 않은 측정",
    },
    kpi: {
      rps: {
        label: "처리량",
        unit: "건/초",
        explain: "1초에 처리한 요청 수. 클수록 많이 감당합니다.",
      },
      mean: {
        label: "평균 응답 시간",
        unit: "",
        explain: "요청을 보내고 답을 받기까지 걸린 시간의 평균.",
      },
      p95: {
        label: "95% 응답 시간",
        unit: "",
        explain: "100번 중 95번은 이 시간 안에 답을 받았습니다.",
      },
      errorRate: {
        label: "오류율",
        unit: "",
        explain: (errors: string, total: string) =>
          `전체 요청 중 실패한 비율. 실패 ${errors}건 / 전체 ${total}건`,
      },
      targetMax: (t: string) => `목표 ${t} 이하`,
      targetMin: (t: string) => `목표 ${t} 이상`,
      met: "● 달성",
      missed: "✕ 미달",
      measured: (v: string) => `(측정 ${v})`,
      measuredTiny: (v: string) => `(측정 ${v}, 기준과 차이가 아주 작음)`,
      measuredNone: (v: string) => `(${v})`,
      notJudged: "(판정 안 함)",
      notEvaluable: "(평가 불가)",
      noTarget: "목표 없음 (참고값)",
    },
    criteria: {
      title: "그 밖의 기준",
      colCriterion: "기준",
      colTarget: "목표",
      colActual: "측정값",
      colJudgement: "판정",
      pass: "● 달성",
      fail: "✕ 미달",
      notJudged: "판정 안 함",
      notEvaluable: "평가 불가",
      stepName: (step: string, name: string) => `${step} · ${name}`,
      targetMax: (t: string) => `${t} 이하`,
      targetMin: (t: string) => `${t} 이상`,
      allMet: (n: number) => `외 ${n}개 기준 모두 달성`,
      restMixed: (n: number, parts: string, ref: string) =>
        `외 ${n}개 기준(${parts}) — ${ref} 참조`,
      restPass: (a: number) => `달성 ${a}`,
      restFail: (b: number) => `미달 ${b}`,
      restNotEvaluable: (c: number) => `평가 불가 ${c}`,
      restNotJudged: (d: number) => `판정 안 함 ${d}`,
      restFailOnly: (n: number) => `외 미달 ${n}개 — 표준판 참조`,
      oneLine: (n: number, m: number) => `그 밖의 기준 ${n}개 중 ${m}개 미달 — 표준판 참조`,
      percentileName: (n: number) => `${n}% 응답 시간`,
      names: {
        mean_ms: { name: "평균 응답 시간", subj: "이" },
        max_ms: { name: "최대 응답 시간", subj: "이" },
        p50_ms: { name: "50% 응답 시간", subj: "이" },
        p95_ms: { name: "95% 응답 시간", subj: "이" },
        p99_ms: { name: "99% 응답 시간", subj: "이" },
        error_rate: { name: "오류율", subj: "이" },
        rps: { name: "처리량", subj: "이" },
        "4xx_rate": { name: "4xx 응답 비율", subj: "이" },
        "5xx_rate": { name: "5xx 응답 비율", subj: "이" },
        "4xx_count": { name: "4xx 응답 수", subj: "가" },
        "5xx_count": { name: "5xx 응답 수", subj: "가" },
        min_window_rps: { name: "가장 낮은 1초 처리량", subj: "이" },
      } as Record<string, { name: string; subj: string }>,
      unknownSubj: "(이)가",
      count: (n: string) => `${n}건`,
    },
    conditions: {
      title: "측정 조건",
      unreadable: "설정 정보를 읽을 수 없음",
      windowSep: " ~ ",
      aborted: " (중단됨)",
      failed: " (실패)",
      labels: {
        model: "부하 모델",
        size: "크기",
        duration: "기간",
        ramp: "시작 늘림",
        think: "단계 사이 쉼",
        timeout: "요청 제한 시간",
        workers: "워커 수",
        data: "데이터",
        env: "환경 변수",
      },
      modelClosedFixed: "동시 사용자 고정",
      modelClosedCurve: "동시 사용자 곡선",
      modelOpenFixed: "초당 목표 고정",
      modelOpenCurve: "초당 목표 곡선",
      sizeClosedFixed: (n: number) => `${n}명`,
      sizeClosedCurve: (n: number, k: number) => `최대 ${n}명 · ${k}단계`,
      sizeOpenFixed: (n: number) => `초당 ${n}회`,
      sizeOpenCurve: (n: number, k: number) => `최대 초당 ${n}회 · ${k}단계`,
      ramp: (d: string) => `${d}에 걸쳐 늘림`,
      rampStair: (ramp: string) => `계단마다 ${ramp}에 걸쳐 늘림`,
      think: (min: string, max: string) => `${min}–${max} 무작위`,
      workers: (n: number) => `워커 ${n}대`,
      data: (n: number) => `데이터 ${n}개 연결`,
      env: (n: number) => `환경 변수 ${n}개 사용`,
      lineClosedFixed: (n: number, d: string) => `동시 사용자 ${n}명 · ${d}`,
      lineClosedCurve: (n: number, d: string) => `동시 사용자 곡선 최대 ${n}명 · ${d}`,
      lineOpenFixed: (n: number, d: string) => `초당 ${n}회 목표 · ${d}`,
      modelOpenStair: "초당 목표 계단",
      sizeOpenStair: (steps: number, min: number, max: number) =>
        `${steps}계단 · 초당 ${min}–${max}회`,
      lineOpenStair: (steps: number, min: number, max: number) =>
        `열린 루프 계단 · ${steps}계단 ${min}–${max} iter/s`,
      lineOpenCurve: (n: number, d: string) => `초당 목표 곡선 최대 ${n}회 · ${d}`,
    },
    glossary: {
      throughput: { term: "처리량", text: "1초에 처리한 요청 수" },
      mean: { term: "평균 응답 시간", text: "응답까지 걸린 시간의 평균" },
      p95: { term: "95% 응답 시간", text: "요청의 95%가 이 시간 안에 응답한 기준선" },
      errorRate: { term: "오류율", text: "도구가 오류로 판정한 요청의 비율" },
      class2xx: "2xx(성공 계열)",
      class3xx: "3xx(이동 계열)",
      classText: "서버가 처리했다는 응답. 검사가 다른 코드를 기대하면 오류일 수 있음",
      codeFallback: "표준 HTTP 응답 코드",
      none: { term: "응답 없음", text: "연결 거부·시간 초과·DNS 실패 등으로 응답을 받지 못함" },
      notSent: { term: "보내지 않음", text: "앞 스텝이 값을 주지 않아 요청을 보내지 않음" },
      residual: {
        term: "응답 받은 뒤 실패",
        text: "응답은 받았지만 값 꺼내기나 본문 읽기에 실패함",
      },
      uncounted: { term: "검사 없음(제외)", text: "응답 코드 검사가 없어 오류에서 제외된 응답" },
      uncountedRule2: {
        term: "보지 않음(제외)",
        text: "상태 코드를 보지 않도록 정한 단계라 오류에서 제외된 응답",
      },
      unknown: { term: "확인 불가(?)", text: "오류에 포함됐는지 기록상 확정할 수 없는 응답" },
      errorKindLine: (parts: string) => `응답 없음 내역: ${parts}`,
    },
    chart: {
      legendRps: "처리량(건/초)",
      legendTop: (no: string, name: string) => `오류/초 — ${no} ${name}`,
      legendOther: "오류/초 — 그 밖의 단계",
      legendNone: "오류 없음",
      marker: (elapsed: string, no: string) => `${elapsed}: ${no} 오류 시작`,
      aria: "시간에 따른 처리량과 오류 차트",
      zeroSec: "0초",
      readingErrors: (elapsed: string) => `${elapsed}부터 빨간 막대(오류)가 생깁니다`,
      readingDrop: ", 같은 시점에 처리량 선이 내려갑니다",
      readingNone: "측정 내내 오류가 없었습니다. 선은 1초에 처리한 요청 수입니다.",
      readingSteady: (from: string, to: string, selected: "steady" | "whole") =>
        `긴 점선 사이(${from}–${to})가 유지 구간입니다.` +
        (selected === "steady" ? " 표와 판정은 이 구간의 값입니다." : ""),
    },
    stepLat: {
      caption: (yMax: string) =>
        `단계마다 시간에 따른 평균 응답 시간입니다. 모든 그림이 같은 세로 눈금(0–${yMax} ms)·같은 가로 시간축입니다. 순서는 「단계별 결과」 표와 같습니다.`,
      noData: "응답 시간 없음",
    },
    latencyChart: {
      title: "응답 시간",
      mean: "평균",
      p95: "p95",
      p95Bin: "p95 (구간 안에서 가장 느린 초)",
      caption: (bin: string) =>
        `모든 단계의 요청을 합친 값입니다. 한 칸 = ${bin}. 평균은 그 칸 안 요청 전체의 평균, p95는 칸이 1초보다 길면 칸 안에서 가장 느린 1초의 p95입니다.`,
      capped: "60초를 넘긴 응답이 있어 그 구간의 값은 실제보다 작게 그려졌습니다.",
      aria: "응답 시간 그래프",
    },
    doc: {
      title: (name: string) => `${name} 부하 측정`,
      titleFallbackName: "시나리오",
      identLabeled: (id: string, label: string) => `${id} · "${label}"`,
      kicker: "성능 측정 결과 보고서",
      docNo: "문서번호: ____________",
      created: (date: string) => `작성일 ${date}`,
      metaTargets: "대상 시스템",
      metaWindow: "측정 일시",
      metaLoad: "부하 조건",
      metaIdent: "측정 식별",
      metaLatencyBasis: "응답 시간 기준",
      connectionWhole: "(전체 구간)",
      connectionPartialWhole: "(받은 보고까지, 전체 구간)",
      metaBasis: "집계 기준",
      metaBasisOther: "참고",
      sampleNotePassed: "응답 시간 표본: 통과한 요청",
      sampleNoteAll: "응답 시간 표본: 모든 요청 (실패한 요청 포함)",
      footerTitle: (title: string, id: string) => `${title} · ${id}`,
      footerTool: "Handicap 부하 테스트 도구로 생성",
      footerPage: (n: number, total: number) => `${n} / ${total}`,
      signTester: "시험자",
      signReviewer: "검토자",
      signApprover: "확인자",
    },
    section: {
      overview: "1. 종합 결과",
      summaryBox: "요약 (자동 작성)",
      steps: "2. 단계별 결과",
      mix: (n: number) => `${n}. 요청별 목표와 실제`,
      stats: (n: number) => `${n}. 단계별 응답 시간 통계`,
      setup: (n: number) => `${n}. 준비 스텝 결과`,
      speed: (n: number) => `${n}. 단계별 응답 속도 구간`,
      chart: (n: number) => `${n}. 시간에 따른 변화`,
      conditions: (n: number) => `${n}. 측정 조건과 해석 범위`,
      glossary: (n: number) => `${n}. 용어 풀이`,
      appendixOther: (no: string | null) =>
        no === null ? "부록. 그 밖의 기준 전체" : `부록 ${no}. 그 밖의 기준 전체`,
      appendixStepLat: (no: string | null) =>
        no === null ? "부록. 단계별 평균 응답 시간" : `부록 ${no}. 단계별 평균 응답 시간`,
      appendixRef: (no: string | null) => (no === null ? "부록" : `부록 ${no}`),
      continued: " (이어짐)",
    },
    // 요청별 목표와 실제 절. 화면과 같은 글은 `mixReport`의 것을 쓴다.
    mix: {
      numberedLabel: (no: string, label: string) => `${no} ${label}`,
      headDifference: "차이",
      headErrors: "오류",
      headP95: "p95",
      errorCell: (n: string, share: string) => `${n} (${share})`,
      segmentsTitle: "구간별 결과",
      segmentsCaption: "모든 요청을 합친 수입니다.",
      segmentsRepeat: (n: string) => ` ${n}번 반복을 합쳤습니다.`,
      headSegment: "구간",
      headSlowest: "가장 느린 요청 · p95",
      slowestCell: (name: string, latency: string) => `${name} · ${latency}`,
      chartsCaption: (n: number) =>
        `점선은 목표, 실선은 실제입니다. 목표 건수가 많은 요청부터 ${n}개까지 싣습니다. 세로 눈금은 요청마다 다릅니다.`,
    },
    // 준비 스텝 결과 절(b2 spec §3.2–§3.3). 요약 줄은 조각으로 조립한다 — 단위 뒤 조사는 변형마다 고정.
    setup: {
      closed: {
        prefix: "가상 사용자 ",
        unit: "명",
        ga: "이",
        eun: "은",
        failedSentence: "실패한 사용자는 본 스텝을 실행하지 않았습니다. ",
        tail: "준비 스텝은 사용자마다 한 번 실행하며, 위 단계별 결과와 요약 숫자에는 들어가지 않습니다.",
      },
      open: {
        prefix: "슬롯 ",
        unit: "개",
        ga: "가",
        eun: "는",
        failedSentence: "실패한 슬롯은 run에서 빠졌습니다. ",
        tail: "준비 스텝은 슬롯마다 한 번 실행하며, 위 단계별 결과와 요약 숫자에는 들어가지 않습니다.",
      },
      // setup-share: 공유 실행 run의 요약 줄 (숫자 = 실행 횟수). 끝의 공백은 글자의 일부.
      shared: {
        onceDone: "준비 스텝을 한 번 실행해 그 결과를 모두가 함께 썼습니다. ",
        perRowDone: ["준비 스텝을 데이터 ", "행에 한 번씩 실행해 결과를 나눠 썼습니다. "] as const,
        failed: ["준비 스텝 실행 ", "번 중 ", "번이 실패해 부하를 시작하지 않았습니다. "] as const,
        stopped: ["준비 스텝을 ", "번 마친 뒤 run이 멈춰 부하를 시작하지 않았습니다. "] as const,
        stoppedNone: "준비 스텝을 마치기 전에 run이 멈춰 부하를 시작하지 않았습니다. ",
        tail: "준비 스텝은 본 스텝보다 먼저 실행하며, 위 단계별 결과와 요약 숫자에는 들어가지 않습니다.",
      },
      of: " 중 ",
      doneAll: " 모두 준비를 마쳤습니다. ",
      done: " 준비를 마쳤습니다. ",
      doneThenFail: " 준비를 마쳤고 ",
      failedWord: "실패",
      failedEnd: "했습니다. ",
      interrupted: " 준비 도중 측정이 끝났습니다. ",
      kindsLead: "실패 종류: ",
      kindsSep: " · ",
      kindCount: (label: string, n: string) => `${label} ${n}`,
      codeCount: (label: string, n: string) => `${label}: ${n}`,
      codeSep: " · ",
      colStep: "준비 스텝",
      colCount: "요청 수",
      colErrors: "오류",
      colP50: "50% 응답",
      colP95: "95% 응답",
      colMax: "최대",
      colCodes: "응답 코드별 건수",
      unitMs: "ms",
    },
    // 단계별 응답 시간 통계 절(④b R-B8).
    stats: {
      caption: (sample: string) => `${sample} 기준 · 단위 ms (1ms 미만은 µs)`,
      samplePassed: "통과한 요청",
      sampleAll: "모든 요청",
      cols: ["단계", "최소", "평균", "p50", "p90", "p95", "p99", "최대", "표준편차"],
      total: "모든 단계",
      us: (n: number) => `${n}µs`,
      cappedNote:
        "「≥ 60,000」 = 60초를 넘긴 응답이 있어 실제 값은 더 큽니다(그 단계의 평균·표준편차도 실제보다 작게 나온 값입니다).",
    },
    // 응답 속도 구간 절(spec §7.3–§7.5). 동적 이름 뒤 조사는 병기형(ADR-0035).
    speed: {
      colStep: "단계",
      colBar: "응답 속도 비율",
      colFail: "실패",
      dash: "—",
      totalRow: "모든 단계",
      failSub: "막대와 별개",
      overSubOver: "기준 넘음",
      overSubNoCriteria: "기준 없는 단계는 3초",
      overSubMixed: (b: string) => `${b} (따로 적힌 단계 제외)`,
      headFast: "1초 미만",
      headWithin: (b: string) => `1초–${b}`,
      headWithinMixed: "1초–기준",
      headOver: (b: string) => `${b} 초과`,
      headOverMixed: "기준 초과",
      headIn: (b: string) => `${b} 이내`,
      headInMixed: "기준 이내",
      legendOver: (over: string) => `${over} (기준 넘음)`,
      ownNote: (b: string) => `이 단계 기준 ${b}`,
      withinMerged: (b: string, p: string) => `${b} 이내 ${p}`,
      rule: (
        crit: string,
        b: string,
        allow: string,
        pct: string,
        verdict: "pass" | "fail" | null,
      ): Array<{ text: string; strong?: boolean; bad?: boolean }> => [
        { text: `기준 「${crit}」는 ` },
        { text: `${b} 초과가 ${allow} 이하`, strong: true },
        { text: "여야 통과입니다. 이번 측정은 모든 단계를 합친 요청의 " },
        { text: pct, strong: true },
        ...(verdict === null
          ? [{ text: `가 ${b}를 넘었습니다.` }]
          : [
              { text: `가 ${b}를 넘어 ` },
              verdict === "fail"
                ? { text: "이 기준은 미달", strong: true, bad: true }
                : { text: "이 기준은 통과", strong: true },
              { text: "입니다." },
            ]),
      ],
      stepRule: (
        label: string,
        b: string,
        pct: string,
        verdict: "pass" | "fail" | null,
      ): Array<{ text: string; strong?: boolean; bad?: boolean }> => [
        { text: `단계 기준 「${label}」: ${b} 초과 ` },
        { text: pct, strong: true },
        ...(verdict === null
          ? [{ text: "." }]
          : [
              { text: " — " },
              verdict === "fail"
                ? { text: "미달", strong: true, bad: true }
                : { text: "통과", strong: true },
              { text: "." },
            ]),
      ],
      stepRulesRest: (n: number) => `그 밖의 단계 기준 ${n}건은 「그 밖의 기준」 표를 보십시오.`,
      noteDefault:
        "※ 이 측정에는 응답 시간 판정 기준이 없어 1초·3초로 나눠 보였습니다(판정과 무관).",
      noteDefaultMixed:
        "※ 응답 시간 판정 기준이 없는 단계와 모든 단계 합계는 1초·3초로 나눠 보였습니다(판정과 무관).",
      noteBars: "※ 막대에는 실패한 응답의 시간도 들어 있습니다.",
      noteBarsPassed: "※ 막대에는 통과한 요청만 들어 있습니다.",
      noteNamed: (
        glyph: string,
        name: string,
        pct: string,
      ): Array<{ text: string; strong?: boolean }> => [
        { text: `${glyph} ${name}`, strong: true },
        {
          text: `은(는) 요청의 ${pct}가 실패했고, 실패한 응답은 금방 돌아오는 경우가 많아 막대가 빠르게 보일 수 있습니다. 어떤 응답 코드였는지는 2절 표를 보십시오.`,
        },
      ],
      noteNamedMore: (n: number) => `외 ${n}단계도 실패 비율이 10% 이상입니다.`,
      noteNotSent: "※ 보내지 않은 요청은 응답 시간이 없어 막대에는 없고 실패 칸에만 들어 있습니다.",
      noteStar: "* 기준과 차이가 아주 작은 값입니다.",
    },
    columns: {
      step: "단계",
      count: "요청 수",
      p95: "95% 응답",
      group: "응답 코드별 건수 (이번 측정에서 나온 코드만)",
      status: "상태",
      cellUncounted: "제외",
      cellUnknown: "?",
      residualUncertain: "(일부는 ? 칸과 같은 응답)",
      foldNote: (label: string, parts: string) => `※ ${label}: ${parts}`,
      foldPart: (code: number, n: string) => `${code} ${n}건`,
      unreadable: "시나리오를 읽지 못해 일부 응답의 오류 여부를 확정하지 못했습니다",
      kindsLead: "실패 종류: ",
      kindsSep: " · ",
      kindsUnrecorded: "이 run에는 스텝별 실패 종류 기록이 없습니다.",
      codesLead: "실패 코드(",
      codesTail: "): ",
      codesMore: (n: number) => ` 외 ${n}가지`,
      codesUnextracted: "값을 뽑지 못함",
      codesOther: "그 밖의 값",
      codesUnrecorded: "기록 없음",
    },
    claims: {
      title: "결과 해석의 범위와 한계",
      can: "이 결과로 확인된 것",
      cannot: "이 결과만으로 판단할 수 없는 것",
    },
    sentence: {
      verdictOver: (name: string, subj: string, actual: string, thr: string) =>
        `${name}${subj} 기준을 넘었습니다 (측정 ${actual}, 기준 ${thr} 이하)`,
      verdictUnder: (name: string, subj: string, actual: string, thr: string) =>
        `${name}${subj} 기준에 못 미쳤습니다 (측정 ${actual}, 기준 ${thr} 이상)`,
      verdictNoSample: (
        name: string,
        subj: string,
        noSample: string,
        thr: string,
        op: "max" | "min",
      ) =>
        `${name}${subj} 기준을 지키지 못했습니다 (${noSample}, 기준 ${thr} ${op === "max" ? "이하" : "이상"})`,
      more: (n: number) => ` 외 ${n}개`,
      allMet: (n: number) => `기준 ${n}개를 모두 지켰습니다`,
      notJudgedAborted: "측정이 중단되어 기준 판정은 하지 않았습니다",
      notJudgedFailed: "측정이 실패해 기준 판정은 하지 않았습니다",
      notEvaluable: "기준은 있었지만 평가할 데이터가 부족했습니다",
      problemHead: "문제 단계: ",
      problemItem: (no: string, name: string, tag: string) => `${no} ${name}(${tag})`,
      identityMain: (pct: number, step: string, what: string) =>
        `오류의 ${pct}%는 '${step}'에서 났고, ${what}`,
      identityMostly: (code: string) => `대부분 ${code}입니다.`,
      identityResidual: "응답은 받았지만 값을 꺼내거나 본문을 읽지 못했습니다.",
      identityNotSent: "앞 스텝이 값을 주지 않아 요청을 보내지 않았습니다.",
      noneCode: "응답 없음(코드 없음)",
      codeWithName: (code: number, name: string) => `${code}(${name})`,
      firstSeen: (elapsed: string) => ` 시작 ${elapsed} 뒤 처음 나타났습니다.`,
      continuing: (elapsed: string) => ` 시작 ${elapsed} 뒤부터 계속 났습니다.`,
      scattered: (step: string, pct: number) =>
        `오류가 여러 단계에 흩어져 있습니다(가장 많은 곳: '${step}' ${pct}%).`,
      hiddenUncounted: (step: string, code: number, n: string) =>
        `'${step}'에서 ${code} 응답 ${n}건이 있었지만 응답 코드 검사가 없어 오류에서 제외됐습니다.`,
      hiddenUncountedRule2: (step: string, code: number, n: string) =>
        `'${step}'에서 ${code} 응답 ${n}건이 있었지만 상태 코드를 보지 않도록 정한 단계라 오류에서 제외됐습니다.`,
      hiddenUnknown: (step: string, code: number, n: string) =>
        `'${step}'에서 ${code} 응답 ${n}건이 있었지만 오류에 포함됐는지 확정할 수 없습니다.`,
      slow: (step: string, p95: string, thr: string) =>
        `'${step}'(은)는 느립니다 (95% 응답 ${p95}, 기준 ${thr})`,
      zero: "요청이 하나도 실행되지 않았습니다.",
      reason: (m: string) => ` 사유: ${m}`,
      abortedAt: (elapsed: string) => `측정이 도중에 중단되었습니다(${elapsed}까지 측정).`,
      abortedNoElapsed: "측정이 도중에 중단되었습니다.",
      abortedBeforeStart: "측정이 시작되기 전에 중단되었습니다.",
      failedRun: "측정이 실패로 끝났습니다.",
      fallback: (p95: string) => `오류 없이 끝났습니다. 95% 응답 시간은 ${p95}입니다.`,
      fallbackNoLatency: "응답 시간을 계산할 요청이 없습니다.",
    },
  },
  jennifer: {
    settingsTitle: "Jennifer 연동",
    settingsHint: "run이 도는 동안 Jennifer의 서버 지표를 모아 리포트에 남깁니다",
    registered: "등록됨",
    notRegistered: "등록하지 않음",
    urlLabel: "Jennifer 주소",
    urlDesc: "컨트롤러가 도는 PC에서 닿는 주소를 적습니다. 예: http://10.0.0.10:7900",
    tokenLabel: "토큰",
    tokenDesc:
      "Jennifer Open API 토큰. 「Bearer」 없이 토큰만 적습니다. 저장한 뒤에는 다시 보이지 않습니다. 주소를 바꾸면 토큰도 다시 적어야 합니다.",
    tokenSaved: "저장됨",
    tokenChange: "토큰 바꾸기",
    tokenPlaceholder: "토큰을 붙여 넣으세요",
    coresLabel: "노드 코어 수",
    coresUnit: "코어",
    coresDesc: "적으면 리포트의 CPU가 밀리코어(m)로 보입니다. 비우면 「노드 대비 %」로 보입니다.",
    coresRange: "범위 1–1,024",
    pollLabel: "갱신 주기",
    pollUnit: "초",
    pollDesc: "Jennifer에 값을 물어보는 간격입니다. 리포트 그래프의 점 간격이 됩니다.",
    pollRange: "범위 5–60 · 기본 5",
    check: "연결 확인",
    save: "저장",
    remove: "연결 지우기",
    removeConfirm: "Jennifer 연결을 지울까요? 이미 모은 run의 값은 남습니다.",
    removeYes: "지우기",
    checkOk: (n: number) => `연결됨 — 도메인 ${n}개를 찾았습니다.`,
    checkNeedsSave: "먼저 저장한 뒤 확인해 주세요.",
    sectionTitle: "Jennifer 지표 수집",
    modeLabel: "Jennifer 지표 수집",
    modeNone: "수집 안 함",
    modeAll: "전체 도메인",
    modeSelected: "도메인 선택",
    noneNote: "이 run에서는 Jennifer 지표를 모으지 않습니다.",
    allNote: (domains: number, pods: number) =>
      `run이 시작할 때 Jennifer에 있는 모든 도메인(지금 ${domains}개 · pod ${pods}개)을 모읍니다.`,
    allNoteNoList: "run이 시작할 때 Jennifer에 있는 모든 도메인을 모읍니다.",
    pickedCount: (n: number) => `${n}개 고름`,
    missingBaselines: (m: number) => `기준선 없는 도메인 ${m}개`,
    reload: "목록 다시 불러오기",
    reloadShort: "다시 불러오기",
    pods: (n: number) => `pod ${n}개`,
    baselineNone: "기준선 없음",
    baselineEdit: "수정",
    baselineAdd: "수정",
    baselineButtonAria: (label: string, name: string) => `${label} — ${name}`,
    memRequest: "메모리 requests (MB)",
    memLimit: "메모리 limits (MB)",
    cpuRequest: "CPU requests (m)",
    cpuLimit: "CPU limits (m)",
    baselineRange: "1–10,000,000 사이의 정수로 적어 주세요.",
    baselineNote: "requests·limits는 선택 칸입니다. 적으면 리포트 그래프에 기준선으로 그려집니다.",
    baselineSaveOnRun: "「실행」을 누를 때 저장됩니다.",
    baselineSaveOnSchedule: "「저장」을 누를 때 저장됩니다.",
    listFailed: (reason: string) => `도메인 목록을 불러오지 못했습니다 — ${reason}`,
    allWithoutList: "「전체 도메인」은 목록 없이도 고를 수 있습니다.",
    selectedNeedsOne: "도메인을 하나 이상 골라 주세요.",
    selectedTooMany: "도메인은 64개까지 고를 수 있습니다.",
    orphan:
      "이 설정에는 Jennifer 지표 수집이 들어 있지만, 연결이 등록되어 있지 않아 수집되지 않습니다.",
    orphanRemove: "수집 설정 제거",
    baselineSaveFailed: (reason: string) =>
      `기준선을 저장하지 못해 실행하지 않았습니다 — ${reason}`,
    baselineSaveFailedSchedule: (reason: string) =>
      `기준선을 저장하지 못해 예약을 저장하지 않았습니다 — ${reason}`,
    hintAll: "전체 도메인",
    hintSelected: (n: number) => `도메인 ${n}개`,
    summaryMemLabel: "메모리",
    summaryCpuLabel: "CPU",
    summaryMemValue: (req: string, lim: string) => `${req} / ${lim} MB`,
    summaryCpuValue: (req: string, lim: string) => `${req} / ${lim} m`,
    summarySuffix: "(requests / limits)",
    tokenRequired: "토큰을 적어 주세요.",
    checkFailed: (reason: string) => `연결하지 못했습니다 — ${reason}`,
    baselineBlank: "비움",
    unlistedDomain: (id: number) => `도메인 ${id} (지금 목록에 없음)`,
    domainIdOnly: (id: number) => `도메인 ${id}`,
    report: {
      stage: (n: number) => `${n}단`,
      tickMinutes: (n: string | number) => `${n}분`,
      tickSeconds: (n: string | number) => `${n}초`,
      failedSlot: "수집 실패 — 값 없음",
      noValue: "값 없음",
      time: (m: number, s: number) => `${m}분 ${String(s).padStart(2, "0")}초`,
      timeWithStage: (time: string, stage: string) => `${time} · ${stage}`,
      title: "Jennifer 지표",
      foldSummary: (domains: number, pods: number, poll: number, failed: number, skipped: number) =>
        `도메인 ${domains.toLocaleString("ko-KR")}개 · pod ${pods.toLocaleString("ko-KR")}개 · 갱신 주기 ${poll.toLocaleString("ko-KR")}초 · 실패 ${failed.toLocaleString("ko-KR")}회 · 건너뜀 ${skipped.toLocaleString("ko-KR")}회`,
      toggleAria: (open: boolean) => `Jennifer 지표 ${open ? "접기" : "펼치기"}`,
      timingLead: "값의 시각 = handicap이 받은 시각 · 갱신 주기 ",
      pollUnit: (n: string | number) => `${n}초`,
      elapsedLead: " · 요청 걸린 시간 중앙 ",
      elapsedMs: (n: string | number) => `${n} ms`,
      elapsedRange: (min: string | number, max: string | number) => `(최소 ${min} ~ 최대 ${max})`,
      elapsedNone: " · 요청 걸린 시간 –",
      failedLead: " · 실패 ",
      skippedLead: " · 건너뜀 ",
      times: (n: string | number) => `${n}회`,
      lagHint:
        "지연 추정은 도메인 제목 옆에 있습니다(handicap 요청 수와 Jennifer TPS가 가장 잘 맞는 밀림 — 값을 보정하지는 않습니다).",
      clockNote: "부하기 PC와 컨트롤러 PC의 시계 차이가 포함됩니다",
      lag: (seconds: number) => `지연 추정 ${seconds}초`,
      lagNone: "지연 추정 불가",
      collecting: "수집을 마무리하는 중입니다…",
      loadError: "Jennifer 지표를 불러오지 못했습니다",
      loadTitle: "부하",
      loadSub: "handicap의 초당 요청 수",
      loadChartTitle: "요청 수",
      loadChartUnit: "초당",
      loadSeries: "요청 수",
      hoverIdle: "그래프 위에 올리면 모든 그래프에 같은 시각 선이 생깁니다",
      hoverClock: (time: string, stage: number | null, rps: string) =>
        `시각 ${time}${stage !== null ? ` · ${stage}단` : ""} · 요청 ${rps}/초`,
      metricsLabel: "보일 지표",
      hoverLabel: "마우스를 올렸을 때 값",
      hoverModes: {
        one: "올린 그래프만",
        box: "모든 그래프에 상자로",
        line: "모든 그래프 아래 한 줄로",
      },
      metric: {
        tps: "TPS",
        cpu: "CPU",
        heap: "힙 사용",
        mem: "메모리",
        rt: "응답 시간",
        users: "동시 사용자",
      },
      unitSum: "도메인 합계",
      unitMbPod: "MB · pod별",
      unitMsPod: "ms · pod별",
      unitCpuPct: "노드 대비 % · pod별",
      unitCpuMilli: (cores: number) => `m · pod별 · 노드 ${cores}코어 기준 환산(추정)`,
      domainSub: (id: number, pods: string | number) => `도메인 ${id} · pod ${pods}개`,
      domainSubNoName: (pods: string | number) => `pod ${pods}개`,
      kpiTps: "최고 TPS 합계",
      kpiCpu: "pod 최고 CPU",
      kpiHeap: "pod 최고 힙",
      kpiCpuMilli: (v: string) => `${v} m`,
      kpiCpuPct: (v: string) => `${v}%`,
      kpiMb: (v: string) => `${v} MB`,
      none: "–",
      legendMean: "pod 평균",
      legendBand: "pod 최소~최대",
      seriesSum: "합계",
      seriesMean: "pod 평균",
      seriesWeighted: "가중 평균",
      seriesBand: "최소~최대",
      hotLabel: "튀는 pod 표시",
      hotModes: { off: "끔", top3: "위에서 3개" },
      byLabel: "기준",
      byModes: { cpu: "CPU 최고", heap: "힙 최고", mem: "메모리 최고" },
      pickHint: "pod 목록에서 행을 누르면 그 pod를 직접 골라 볼 수 있습니다 (도메인마다 3개까지)",
      podList: "pod 목록",
      podListCount: (n: string) => `pod 목록 (${n}개)`,
      podListCountMax: (n: string, m: string) => `pod 목록 (${n}개 — 동시에 가장 많았을 때 ${m}개)`,
      podCol: {
        name: "pod 이름",
        cpuMax: "최고 CPU",
        cpuAvg: "평균 CPU",
        heapMax: "최고 힙",
        memMax: "최고 메모리",
        tpsAvg: "평균 TPS",
        spark: "CPU 흐름",
        note: "비고",
      },
      podAppeared: (time: string) => `${time}에 나타남`,
      podGone: (time: string) => `${time}에 사라짐`,
      podCountNote:
        "목록의 수는 run 동안 나타난 적 있는 pod를 모두 센 것이라, pod가 바뀐 run에서는 제목의 pod 수보다 많습니다.",
      podListHint: "머리 칸을 누르면 정렬됩니다. 행을 누르면 그 pod의 선이 위 그래프에 겹쳐집니다.",
      podMore: (n: string) => `${n}개 더 보기`,
      podFind: "pod 이름으로 찾기",
      podShowing: (total: string, n: string) => `${total}개 가운데 ${n}개 보는 중`,
      podFound: (k: string) => `${k}개 찾음 · `,
      podNotFound: "이 이름이 들어간 pod가 없습니다",
      podClearPicked: "직접 고른 pod 해제",
      podsFailed: "pod 값을 불러오지 못했습니다",
      podsRetry: "다시 시도",
      podsTruncated: "일부 pod는 목록에 없습니다(pod가 10,000개를 넘거나 이름이 너무 깁니다)",
      baselineRequests: (v: string, unit: string) => `requests ${v} ${unit}`,
      baselineLimits: (v: string, unit: string) => `limits ${v} ${unit}`,
      legendBaseline: "requests·limits는 손으로 적은 값",
      legendCpuBaselineNeedsCores: "CPU 기준선은 노드 코어 수를 적어야 그려집니다",
      kpiMem: "pod 최고 메모리",
      pctOfLimit: (n: number) => `limits의 ${n}%`,
      seriesBandMax: "최대",
      seriesBandMin: "최소",
      pctCell: (n: number) => `· ${n}%`,
    },
  },
  connectionMode: {
    title: "연결 방식",
    name: { reuse: "연결 이어 쓰기", per_iteration: "반복마다 새 연결", none: "기록 없음" },
    opened: (n: number) => `새 연결 ${n.toLocaleString("ko-KR")}개`,
    openedUnknown: "새 연결 —",
    partial: "(받은 보고까지)",
    noRecord: "연결 방식을 기록하기 전 버전에서 돌린 run입니다.",
    reportReuseDesc:
      "연결을 다시 쓰도록 실행했습니다. 서버가 연결을 끊으면 새로 맺고, 그 시간은 응답 시간에 들어갑니다.",
    question: "시험할 주소에 실제로 누가 접속하나요?",
    questionHint: "잘 모르겠으면 「연결 이어 쓰기」를 그대로 두세요.",
    defaultTag: "기본",
    reuse: {
      title: "다른 서버나 Gateway → 연결 이어 쓰기",
      desc: "한 번 연 연결을 계속 다시 씁니다. 응답 시간에 연결을 맺는 시간이 거의 섞이지 않습니다.",
      example: "예: 사내 시스템끼리 부르는 API, Gateway 뒤에 있는 서비스",
    },
    perIteration: {
      title: "사용자의 브라우저나 앱 → 반복마다 새 연결",
      desc: "시나리오를 한 번 돌 때마다 연결을 새로 엽니다. 응답 시간에 연결을 맺는 시간이 들어갑니다.",
      example: "예: 사용자가 직접 여는 웹 사이트, 새 접속이 몰리는 행사 첫날",
    },
    vuNote: "VU가 많거나 응답이 빠르면 부하 PC의 포트가 모자랄 수 있습니다.",
    portWarnTitle: "부하 PC가 먼저 막힐 수 있습니다.",
    portWarnBody: (peak: number, pcs: number, count: number) =>
      `최고 초당 ${peak.toLocaleString("ko-KR", { maximumFractionDigits: 1 })}번, 부하 PC ${pcs.toLocaleString("ko-KR")}대 기준으로 한 대가 4분 안에 연결을 최대 ${count.toLocaleString("ko-KR")}개 새로 엽니다. 시나리오가 여러 서버를 부르거나 요청을 동시에 보내면 더 열릴 수 있습니다. Windows PC 한 대는 약 16,000개부터 새 연결을 못 열 수 있습니다. 부하 PC를 늘리거나 목표를 낮추세요.`,
    closeHeader: "Connection: close",
    closeTitleLead: (steps: number) => `이 시나리오의 스텝 ${steps.toLocaleString("ko-KR")}개에 `,
    closeTitleTail: " 헤더가 있습니다.",
    closeBody:
      "이 스텝은 「연결 이어 쓰기」를 골라도 서버가 요청마다 연결을 끊을 수 있습니다. 연결을 이어 쓰게 하려면 시나리오에서 이 헤더를 끄세요.",
    closeStepsLabel: "스텝:",
    closeStepsMore: (rest: number) => ` 외 ${rest.toLocaleString("ko-KR")}개`,
    guideToggle: "무엇을 골라야 할지 모르겠어요",
    guide: {
      whatTitle: "연결이 뭔가요?",
      what: "요청을 보내기 전에 서버와 길을 트는 일입니다. 전화로 치면 「이어 쓰기」는 전화를 끊지 않고 여러 용건을 이어서 묻는 것이고, 「새 연결」은 사람이 바뀔 때마다 끊고 다시 거는 것입니다. 다시 거는 만큼 시간이 더 들고, 서버도 할 일이 늘어납니다.",
      casesTitle: "상황별로 고르기",
      caseHead: "이런 시험이면",
      pickHead: "이것을 고르세요",
      rows: [
        { when: "화면 뒤에서 서버끼리 주고받는 API를 시험한다", pick: "연결 이어 쓰기" },
        {
          when: "사용자가 Gateway로 접속하지만, 궁금한 것은 그 뒤 서비스의 성능이다",
          pick: "연결 이어 쓰기",
        },
        {
          when: "개선 전후의 처리 성능을 비교한다",
          pick: "연결 이어 쓰기 (두 번 모두 같은 방식으로)",
        },
        {
          when: "많은 사용자가 한꺼번에 접속할 때 앞단(Gateway·로드밸런서)이 버티는지 본다",
          pick: "반복마다 새 연결",
        },
        {
          when: "연결마다 사용자를 기억하는 서버를 시험한다 (예: Windows 통합 인증)",
          pick: "반복마다 새 연결",
        },
      ],
      wrongTitle: "잘못 고르면 어떻게 되나요?",
      wrong:
        "숫자의 뜻이 달라집니다. 서버끼리 부르는 API를 「새 연결」로 재면 실제보다 느리게 나옵니다. 고른 방식은 리포트에 적히니, 다르게 골라 한 번 더 돌려 비교해도 됩니다.",
    },
    picLoadgen: "부하기",
    picServer: "서버",
  },
  latencyBasis: {
    title: "응답 시간 기준",
    name: { header: "헤더까지", body: "본문 다 받을 때까지" },
    short: { header: "헤더까지", body: "본문까지" },
    changed: "기본값에서 바꿈",
    fieldHint:
      "요약·그래프·판정에 쓸 응답 시간입니다. 다른 쪽 값도 스텝별로 함께 남습니다. 실행한 뒤에는 바꿀 수 없습니다.",
    reportHint: {
      body: "요청을 보낸 뒤 응답 본문을 끝까지 받은 시각까지 잰 값입니다. 요약·그래프·판정이 이 값을 씁니다.",
      header:
        "응답 헤더를 받은 시각까지 잰 값입니다(본문을 받는 시간 제외). 요약·그래프·판정이 이 값을 씁니다.",
    },
    settingSection: "새 run의 기본값",
    settingLabel: "응답 시간 기준 (새 run의 기본값)",
    settingHint:
      "실행 창과 새 스케줄이 이 값으로 열립니다. 이미 끝난 run과 저장된 프리셋·스케줄은 바뀌지 않습니다.",
    compareTitle: "헤더까지 · 본문까지 비교",
    percentileAria: "비교할 백분위",
    legendSelected: (name: string) => `${name} (이 run의 기준)`,
    sameScope: (sample: string) =>
      `두 값 모두 위 스텝 표와 같은 집계 구간·같은 표본(${sample})으로 계산합니다.`,
    noValue: "없음",
    noValueNote: "없음: 이 표본에 든 요청이 없거나 기록을 읽지 못해 값을 낼 수 없습니다.",
  },
  workerHealth: {
    title: "부하기 상태",
    normal: "정상",
    // 값 이름
    delay: "부하기 처리 지연",
    procCpu: "부하기 CPU",
    sysCpu: "PC 전체 CPU",
    mem: "PC 메모리",
    swap: "스왑",
    overloadedFor: "과부하였던 시간",
    workerNoun: "부하기",
    workers: (n: number) => `${n}대`,
    swapGrew: (text: string) => `— 실행 중 ${text} 늘어남`,
    procMem: (text: string) => `(부하기 ${text})`,
    swapHelp:
      "스왑은 메모리가 모자랄 때 디스크를 메모리처럼 쓰는 양입니다. 실행 중에 빠르게 늘면 PC의 메모리가 부족하다는 뜻입니다.",
    delayHelp:
      "부하기가 제때 일하지 못하고 늦어진 시간입니다. 그 1초 동안 가장 컸던 값을 보입니다. 응답 시간과는 다른 값입니다.",
    // 한 대 — 원인별 머리 문장·조치
    head: {
      other_programs: "부하기 과부하 — 이 PC의 다른 프로그램이 자원을 사용 중입니다",
      load: "부하기 과부하 — 부하량이 이 PC의 처리 한계를 넘었습니다",
      memory: "부하기 과부하 — 이 PC의 메모리가 부족합니다",
      unknown: "부하기 과부하 — 원인을 가르지 못했습니다",
    },
    effect: "지금 기록되는 응답 시간은 실제보다 길 수 있습니다.",
    effectMemory:
      "지금 기록되는 응답 시간은 실제보다 길 수 있고, 부하기가 중간에 멈출 수 있습니다.",
    action: {
      other_programs: "자원을 많이 쓰는 다른 작업을 멈추면 사라집니다.",
      load: "부하기를 늘리거나 VU·목표 처리량을 줄여 다시 실행해 보세요.",
      memory: "다른 프로그램을 닫거나 VU·목표 처리량을 줄여 다시 실행해 보세요.",
      unknown:
        "CPU와 스왑은 여유가 있습니다. 이 PC에서 디스크·보안 프로그램 등 다른 작업이 돌고 있는지 확인해 보세요.",
    },
    pending: "부하기 상태 값을 기다리는 중입니다",
    oldOnly: "부하기 상태를 측정하지 않는 옛 버전 부하기입니다",
    finishedOnly: "부하기가 실행을 마쳤습니다",
    silentHead: "부하기에서 상태 값이 오지 않습니다 — 부하기가 멈췄을 수 있습니다",
    silentAction: "부하기 PC가 켜져 있는지, 네트워크가 이어져 있는지 확인해 보세요.",
    // 여러 대
    multiHead: (n: number, k: number, cause: string) =>
      `부하기 ${n}대 가운데 ${k}대 과부하 — ${cause}`,
    multiCause: {
      other_programs: "그 PC의 다른 프로그램이 자원을 사용 중입니다",
      load: "부하량이 그 PC의 처리 한계를 넘었습니다",
      memory: "그 PC의 메모리가 부족합니다",
      unknown: "원인을 가르지 못했습니다",
    },
    multiCauseMixed: "부하기마다 원인이 다릅니다",
    multiEffect: "과부하인 부하기가 보낸 요청의 응답 시간은 실제보다 길 수 있습니다.",
    multiActionMixed: "아래 「부하기별 상태」에서 부하기마다 원인을 확인해 보세요.",
    multiAllFinished: "부하기가 모두 실행을 마쳤습니다",
    multiSomeNormal: (n: number, k: number) => `부하기 ${n}대 가운데 ${k}대 정상`,
    multiCountOnly: (n: number) => `부하기 ${n}대`,
    multiSilentHead: (n: number, s: number) =>
      `부하기 ${n}대 가운데 ${s}대에서 상태 값이 오지 않습니다 — 부하기가 멈췄을 수 있습니다`,
    tableTitle: "부하기별 상태",
    tableAllNormal: (n: number) => `${n}대 · 모두 정상`,
    tableOverloaded: (n: number, k: number) => `${n}대 · 과부하 ${k}대`,
    tableSilent: (n: number, s: number) => `${n}대 · 값이 오지 않음 ${s}대`,
    tableBoth: (n: number, k: number, s: number) =>
      `${n}대 · 과부하 ${k}대 · 값이 오지 않음 ${s}대`,
    tableCount: (n: number) => `${n}대`,
    clockTitle: "부하기 시계 차이",
    clockSpread: (v: string, e: number) => `부하기 사이 최대 ${v} (±${e} ms)`,
    clockOne: (v: string, e: number) => `부하기 1대 · ${v} (±${e} ms)`,
    clockAllUnknown: "모두 모름 — 옛 버전 부하기",
    clockAllUnmeasured: "모두 모름 — 재지 못함",
    clockSkipped: (n: number) => ` · 잴 수 없는 부하기 ${n}대는 빠짐`,
    clockErr: (e: number) => `(±${e} ms)`,
    clockUnknown: "모름 — 옛 버전 부하기",
    clockUnmeasured: "모름 — 재지 못함",
    clockColValue: "시계 차이",
    clockColRecord: "기록",
    clockRecorded: "기록 맞춤",
    clockNotRecorded: "맞추지 않음",
    clockResidual: (v: string) => ` · 맞춘 뒤 남은 차이 ${v}`,
    clockNoteRecorded:
      "「기록 맞춤」은 부하기가 이 차이를 빼고 컨트롤러 시계로 초를 기록했다는 뜻입니다. 맞춘 뒤 남은 차이는 기록에 쓴 값과 run을 시작한 뒤 다시 잰 값으로 본 추정값입니다. run 초반에 잰 값이라, run이 길면 끝 무렵에 다시 벌어진 차이는 보이지 않을 수 있습니다.",
    clockWarnRecorded:
      "맞춘 뒤에도 부하기끼리 0.5초 이상 어긋나 있습니다 — 실행 중 그래프의 오른쪽 끝이 떨어져 보일 수 있습니다.",
    clockAppliedOnly: "다시 재지 못함 — 기록에 쓴 값만 있음",
    clockNote:
      "PC 시계가 컨트롤러 시계보다 앞선(+)·늦은(−) 정도입니다. 괄호는 잰 값의 최대 오차입니다. 부하기 사이 최대 차이는 가장 앞선 부하기와 가장 늦은 부하기의 차이이고, ±는 그 두 부하기의 오차를 더한 값입니다.",
    clockWarn:
      "부하기끼리 시계가 0.5초 이상 어긋나 있습니다 — 실행 중 그래프의 오른쪽 끝이 떨어져 보일 수 있습니다.",
    colWorker: "부하기",
    colState: "상태",
    tag: {
      normal: "정상",
      overloaded: (cause: string) => `과부하 · ${cause}`,
      pending: "기다리는 중",
      old: "측정하지 않음(옛 버전 부하기)",
      silent: "값이 오지 않음",
      finished: "실행을 마침",
    },
    causeShort: {
      other_programs: "다른 프로그램",
      load: "부하량 초과",
      memory: "메모리 부족",
      unknown: "원인 모름",
    },
    // 리포트
    reportWarnHead: (n: number, dur: string, measured: string, pct: string) =>
      `부하기 과부하 구간 ${n}곳 · 모두 ${dur} (측정한 ${measured}의 ${pct})`,
    reportWarnBody:
      "이 구간의 응답 시간은 실제보다 길게 기록됐을 수 있습니다. 이 구간이 결과에 중요하면 다시 실행해 보세요.",
    reportInWindow: (dur: string) => `이 가운데 측정 구간 안: ${dur}`,
    reportOriginNote: (s: number) =>
      `구간의 초는 실행 시작부터 셉니다. 측정 구간은 ${s}초부터입니다.`,
    reportOk: "부하기 과부하 없음",
    reportOkMax: (parts: string[]) => `실행하는 동안 ${parts.join(" · ")}`,
    maxDelay: (t: string) => `부하기 처리 지연 최대 ${t}`,
    maxProcCpu: (t: string) => `부하기 CPU 최대 ${t}`,
    maxSysCpu: (t: string) => `PC 전체 CPU 최대 ${t}`,
    reportPartial: (n: number, k: number) => `부하기 ${n}대 가운데 ${k}대는 측정하지 않았습니다.`,
    reportNone: "부하기 상태를 측정하지 않은 run",
    reportNoneOldRun: "이 run은 부하기 상태를 기록하기 전 버전으로 실행했습니다.",
    reportNoneNotStarted: "이 run은 부하를 시작하지 않아 부하기 상태가 없습니다.",
    reportNoneOldWorker: "부하기 상태를 측정하지 않는 옛 버전 부하기로 실행했습니다.",
    reportNoSeconds: "부하기 상태 값이 기록되지 않은 run",
    reportNoSecondsBody: "요청을 보낸 시간이 없어 판정할 초가 없습니다.",
    reportNoSecondsInWindow: "요청을 보낸 시간 안에 받은 부하기 상태 값이 없습니다.",
    colInterval: "구간",
    colLength: "길이",
    colCause: "원인",
    colDelayMax: "부하기 처리 지연 (최대)",
    colSwapGrowth: "스왑 (늘어난 양)",
    causeLong: {
      other_programs: "이 PC의 다른 프로그램이 자원을 사용",
      load: "부하량이 이 PC의 처리 한계를 넘음",
      memory: "이 PC의 메모리가 부족",
      unknown: "원인을 가르지 못함",
    },
    moreIntervals: (n: number) => `나머지 ${n}곳 보기`,
    secondsTitle: "초별 그림",
    secondsSub: "부하기 처리 지연 · CPU · 스왑",
    pickWorker: "부하기",
    pickOption: (label: string, dur: string | null) => (dur ? `${label} (과부하 ${dur})` : label),
    chartDelay: "부하기 처리 지연 (ms)",
    chartCpu: "CPU (PC 전체에 대한 %)",
    chartSwap: (unit: "GB" | "MB") => `스왑 (${unit})`,
    tickSeconds: (n: number) => `${n}초`,
    guideDelay: (ms: number) => `${ms}ms`,
    guideCpu: (pct: number) => `${pct}%`,
    chartAria: (name: string) => `초별 ${name} 그림`,
    legendOverloaded: "부하기 과부하였던 초",
    secondsLoading: "초별 값을 불러오는 중입니다",
    secondsFailed: "초별 값을 불러오지 못했습니다",
    secondsEmpty: "이 부하기는 판정받은 초가 없습니다",
  },
  // 요청별 목표(실행 창). 이름은 「」 안에 그대로 넣고 조사는 josa()로 고른다.
  mixRun: {
    startRowName: "시나리오 시작",
    pointName: (n: number) => `시점 ${n}`,
    errorNoSteps: "본 스텝이 없는 시나리오는 요청별 목표로 실행할 수 없습니다.",
    errorTooManyRows: "요청이 200가지를 넘어 이 방식으로 실행할 수 없습니다.",
    errorTooManyPoints: (most: number) => `시점이 ${most}개를 넘어 이 방식으로 실행할 수 없습니다.`,
    errorAllZero: "보낼 요청이 없습니다. 한 시점에는 0보다 큰 값을 적으세요.",
    /** `point`가 null이면 시점이 하나뿐이다. */
    errorCell: (point: string | null, row: string) =>
      `${point === null ? "" : `「${point}」 시점의 `}「${row}」 값을 0에서 1,000,000 사이의 수로 적으세요.`,
    errorTotal: (point: string | null) =>
      `${point === null ? "" : `「${point}」 시점의 `}전체 RPS를 0에서 1,000,000 사이의 수로 적으세요.`,
    errorRatioZero: (point: string | null) =>
      `${point === null ? "" : `「${point}」 시점은 `}전체 RPS가 있는데 비율이 모두 0입니다. 비율을 적거나 전체 RPS를 0으로 하세요.`,
    errorSum: (point: string | null) =>
      `${point === null ? "" : `「${point}」 시점의 `}합이 1,000,000을 넘습니다. 값을 줄이세요.`,
    errorTime: (point: string) => `「${point}」 시점의 시각을 분과 초의 정수로 적으세요.`,
    errorSameTime: (a: string, b: string, time: string) =>
      `「${a}」${josa(a, "과/와")} 「${b}」의 시각이 둘 다 ${time}입니다. 하나를 바꾸세요.`,
    errorNameLong: (n: number) => `${n}번째 시점의 이름은 100자 이하여야 합니다.`,
    errorNameForbidden: (n: number) =>
      `${n}번째 시점의 이름에 쓸 수 없는 글자(제어·방향 제어·줄 구분 문자)가 있습니다.`,
    errorRepeat: "반복은 1에서 1,000 사이의 정수로 적으세요.",
    errorLength: "실행 시간을 1초 이상으로 적으세요.",
    errorTooLong: "전체 길이는 2,678,400초(31일) 이하여야 합니다. 시간이나 반복을 줄이세요.",
    // 저장한 설정을 바뀐 시나리오에 맞춘 알림
    noticeNew: (name: string) =>
      `「${name}」${josa(name, "이/가")} 새로 생겼습니다. 목표 0으로 넣었습니다.`,
    noticeJoined: (name: string, row: string) =>
      `「${name}」${josa(name, "을/를")} 같은 주소의 「${row}」 줄에 넣었습니다.`,
    noticeAddress: (name: string, before: string, after: string) =>
      `「${name}」의 주소가 바뀌었습니다: ${before} → ${after}. 목표는 그대로 두었습니다.`,
    noticeDetached: (name: string, before: string, after: string) =>
      `「${name}」의 주소가 바뀌었습니다: ${before} → ${after}. 합친 줄에서 떼어 목표 0인 새 줄에 넣었습니다.`,
    /** `particle`은 이름 뒤 「이/가」 — 이름을 몰라 주소로 부를 때는 josa가 고르지 못한다. */
    noticeGone: (name: string, particle: string) =>
      `「${name}」${particle} 시나리오에서 없어져 뺐습니다.`,
    noticeConditional: (name: string) =>
      `「${name}」${josa(name, "은/는")} 조건에 따라 나가는 횟수가 달라져 뺐습니다.`,
    noticeNever: (name: string) =>
      `「${name}」${josa(name, "은/는")} 반복 횟수가 0이라 나가지 않아 뺐습니다.`,
    noticeWas: (rate: string) => `목표는 초당 ${rate}번이었습니다.`,
    noticeWasPeak: (rate: string) => `목표는 최고 초당 ${rate}번이었습니다.`,
    noticeWasStarts: (rate: string) => `목표는 초당 ${rate}번 시작이었습니다.`,
    noticeWasStartsPeak: (rate: string) => `목표는 최고 초당 ${rate}번 시작이었습니다.`,
    noticeRowKept: (row: string) => `「${row}」 줄의 목표는 그대로 두었습니다.`,
    noticeShareTotalCut: "뺀 만큼 전체 RPS를 줄였습니다. 다른 요청의 양은 그대로입니다.",
    noticeShareTotalCutRest:
      "나머지 시점은 뺀 만큼 전체 RPS를 줄였습니다. 다른 요청의 양은 그대로입니다.",
    noticeShareTotalUncut: (points: string | null) =>
      `${points === null ? "" : `${points} 시점은 `}읽지 못한 값이 있어 전체 RPS를 줄이지 못했습니다. 전체 RPS를 확인하세요.`,
    noticeEmptyRow: "스텝이 없는 줄을 뺐습니다.",
    noticeFlowAdded: (flow: string) => `「${flow}」 흐름의 줄을 목표 0으로 넣었습니다.`,
    noticeFlowGone: (flow: string) => `「${flow}」 흐름이 없어져 그 줄을 뺐습니다.`,
    noticeFlowCountable: (flow: string) =>
      `「${flow}」 흐름에 요청 수를 셀 수 있는 요청이 생겨 그 흐름 줄을 뺐습니다.`,
    noticeStartAdded: "「시나리오 시작」 줄을 목표 0으로 넣었습니다.",
    noticeStartGone: "「시나리오 시작」 줄을 뺐습니다.",
    // 적은 대로 보낼 수 없는 이유
    // 앞 절(`reasonWhen…`)과 뒤 절(`reasonThen…`)을 빈칸으로 잇는다 — 줄의 종류는 절마다 따로다.
    reasonWhenRequest: (name: string, sends: number) =>
      `${name}${josa(name, "을/를")} ${sends}번 보낼 때마다`,
    reasonWhenFlow: (flow: string, sends: number) => `「${flow}」 흐름을 ${sends}번 시작할 때마다`,
    reasonWhenStart: (sends: number) => `시나리오를 ${sends}번 시작할 때마다`,
    reasonThenRequest: (name: string, least: number) =>
      `${name}${josa(name, "이/가")} 적어도 ${least}번 나갑니다.`,
    reasonThenFlow: (flow: string, least: number) =>
      `「${flow}」 흐름이 적어도 ${least}번 시작됩니다.`,
    reasonThenStart: (least: number) => `시나리오가 적어도 ${least}번 시작됩니다.`,
    quotedName: (name: string) => `「${name}」`,
    quotedFlow: (flow: string) => `「${flow}」 흐름`,
    /** `quotedName`·`quotedFlow`의 글. 셋까지 적고 나머지는 센다. 뒤에 조사를 붙여 쓴다. */
    nameList: (names: string[]) => {
      const shown = names.slice(0, 3);
      if (names.length > 3) return `${shown.join(", ")} 외 ${names.length - 3}개`;
      if (names.length === 2) return `${shown[0]}${josa(shown[0], "과/와")} ${shown[1]}`;
      return shown.join(", ");
    },
    /** `short`·`more`는 `nameList`의 글, `moreCount`는 `more`의 이름 수. */
    reasonTied: (short: string, more: string, moreCount: number) =>
      `${short}${josa(short, "을/를")} 적은 만큼 보내려면 ${more}${
        moreCount === 1 ? josa(more, "이/가") : " 가운데 하나 이상이"
      } 적은 것보다 더 나가야 합니다.`,
    // 편집기
    noScenarioKept:
      "시나리오를 읽지 못해 요청별 목표를 고칠 수 없습니다. 저장된 설정 그대로 실행합니다.",
    noScenario: "시나리오를 읽지 못해 요청별 목표를 적을 수 없습니다.",
    noScenarioEdited: "시나리오를 읽지 못해 고친 요청별 목표를 쓸 수 없습니다.",
    /** 꺼진 예약의 목표에 오류가 있을 때. 다른 칸은 저장을 막을 수 있다. */
    keptWhileOff:
      "예약이 꺼져 있어 이 오류가 있어도 저장을 막지 않습니다. 요청별 목표는 고치기 전까지 저장된 값 그대로 둡니다.",
    loadingScenario: "시나리오를 읽는 중…",
    pickScenario: "시나리오를 먼저 고르세요.",
    editorTitle: "얼마나 보낼지 적기",
    computing: "계산 중…",
    entryLabel: "적는 방식",
    entryShare: "전체 RPS와 비율로",
    entryRate: "요청별 횟수로",
    entryLocked: "빨간 칸을 먼저 고치면 바꿀 수 있습니다.",
    hintShare:
      "전체 RPS를 적고 요청별로 비율을 나눕니다. 비율 칸에는 %나 건수 중 편한 것을 적으세요.",
    hintRate: "요청별로 초당 몇 번 보낼지 적습니다.",
    hintStarts: "흐름을 초당 몇 번 시작할지 적습니다.",
    hintOnePoint: "시간에 따라 바꾸려면 시점을 추가하세요.",
    hintManyPoints: "시점과 시점 사이는 조금씩 늘거나 줄어듭니다.",
    flowNote:
      "흐름에서 뒤에 있는 요청은 앞 요청의 응답 시간과 think time만큼 늦게 나갑니다. 실행이 끝날 때 돌고 있던 흐름은 중간에 멈춥니다.",
    uncountedTitle: (n: number) => `목표를 적을 수 없는 요청 ${n}개`,
    uncountedIf: "조건(if) 안에 있어 나가는 횟수가 그때마다 달라집니다.",
    uncountedWhile: "조건 반복 안에 있어 나가는 횟수가 그때마다 달라집니다.",
    uncountedNever: "반복 횟수가 0이라 나가지 않습니다.",
    // 표
    tableLabel: "요청별 목표",
    headRequest: "요청",
    headTotal: "실행 전체",
    wholeRun: "처음부터 끝까지",
    totalRps: "전체 RPS",
    sum: "합계",
    unknown: "–",
    cellLabel: (row: string, point: string) => `${row} ${point}`,
    pointNameLabel: (n: number) => `${n}번째 시점 이름`,
    pointMinLabel: (n: number) => `${n}번째 시점 분`,
    pointSecLabel: (n: number) => `${n}번째 시점 초`,
    minute: "분",
    second: "초",
    removePoint: (point: string) => `${point} 지우기`,
    addPoint: "+ 시점 추가",
    pointsFull: "시점은 100개까지 적을 수 있습니다.",
    willSend: (rate: string) => `나갈 양 초당 ${rate}번`,
    perSecond: (rate: string) => `초당 ${rate}번`,
    sumRps: (rate: string) => `${rate} RPS`,
    sumFitted: (sum: string) => `${sum} → 100%로 맞춤`,
    expectedRequests: (n: string) => `${n}건`,
    expectedStarts: (n: string) => `${n}번 시작`,
    uncountedFlows: "요청 수를 셀 수 없는 흐름",
    uncountedFlowsNote: "합계와 RPS에는 넣지 않습니다.",
    startsPerSecond: "초당 시작 횟수",
    newRequest: "새로 생긴 요청",
    newFlow: "새로 생긴 흐름",
    mergedSteps: (n: number) => `스텝 ${n}개를 합침`,
    split: "나누기",
    splitLabel: (row: string) => `${row} 나누기`,
    merge: (row: string) => `「${row}」${josa(row, "과/와")} 하나로 합치기`,
    // 경고
    noticesTitle: "저장한 뒤 시나리오가 바뀌어 목표를 맞췄습니다.",
    more: (n: number) => `외 ${n}개`,
    moreLines: (n: number) => `외 ${n}줄`,
    /** `names`가 null이면 시점이 하나뿐이다. */
    cannotSend: (names: string | null) =>
      `${names === null ? "" : `${names} 시점은 `}적은 대로 보낼 수 없습니다.`,
    /** `point`가 null이면 시점이 하나뿐이다. `times`가 null이면 적은 합이 0이다. */
    overshoot: (point: string | null, written: string, actual: string, times: string | null) =>
      `${point === null ? "" : `「${point}」 시점은 `}적은 합 ${written} RPS보다 많은 ${actual} RPS가 나갑니다${
        times === null ? "" : `(${times}배)`
      }.`,
    fixPoint: "시점",
    fixWritten: "적은 값",
    fixActual: "그대로 실행하면",
    fixValue: "고치면",
    fix: "「고치면」 값으로 바꾸기",
    fixOverLimit: "고친 값의 합이 1,000,000을 넘어 넣을 수 없습니다. 적은 값을 줄이세요.",
    keepNote: "고치지 않아도 실행할 수 있습니다. 그때는 적은 값에 가장 가깝게 보냅니다.",
    unchecked: "적은 대로 보낼 수 있는지 확인하지 못했습니다. 실행은 할 수 있습니다.",
    checkAgain: "다시 확인",
    // 그림
    chartTitle: "초당 요청 수",
    chartLabel: "시간에 따른 요청별 초당 요청 수",
    runLength: "실행 시간",
    lengthMinLabel: "실행 시간 분",
    lengthSecLabel: "실행 시간 초",
    repeatBefore: "이 모양을",
    repeatLabel: "반복 횟수",
    repeatAfter: "번 반복 · 모두",
    timeLabel: "볼 시각(초)",
    roundTime: (round: number, time: string) => `${round}번째 반복 · ${time}`,
    everyRoundTime: (time: string) => `반복마다 · ${time}`,
    drawnOnce: (n: string) => `${n}번 모두 같은 모양이라 한 번만 그렸습니다.`,
    allRps: (rate: string) => `전체 ${rate} RPS`,
    others: (n: number) => `그 밖 ${n}개`,
    /** 봉우리 이름을 한 번만 적을 때 그 뒤에. */
    everyRound: "· 반복마다",
    axisHours: (n: string) => `${n}시간`,
    axisMinutes: (n: string) => `${n}분`,
    axisSeconds: (n: string) => `${n}초`,
    chartWritten: "그림은 적은 값입니다.",
    chartActual: "그림은 실제로 나갈 양입니다.",
    chartDashed: "점선은 적은 값의 합입니다.",
    chartNoTime: "시간을 적으면 그림이 보입니다.",
    chartNoRequests: "요청 수를 셀 수 있는 요청이 없어 그림을 그리지 않습니다.",
    // 흐름 목록
    flowsToggle: (n: number) => `시나리오의 흐름 ${n}개`,
    wholeScenario: "시나리오 전체",
    startsNow: (rate: string) => `이때 초당 ${rate}번 시작`,
    timesPerFlow: (name: string, n: number) => (n === 1 ? name : `${name} × ${n}`),
    variesPerFlow: (name: string) => `${name} (횟수가 그때마다 다름)`,
    // 슬롯 권장
    slotsBefore: "권장 최소값",
    slotsAfter: "개",
    slotsPoint: (point: string) => `「${point}」 시점 기준`,
    slotsNote: "응답이 느려지면 더 필요합니다. 부하기가 여러 대면 넉넉히 잡으세요.",
    slotsOver: (n: string, cap: string) =>
      `계산한 권장 최소값은 ${n}개입니다. 한 run의 상한 ${cap}을 넘어 적용할 수 없습니다.`,
    slotsUnknown: "계산을 받지 못해 권장값이 없습니다",
    slotTimes: "계산에 쓴 응답 시간",
    slotTimesDefault: "· 쓸 수 있는 최근 run이 없어 모두 1,000ms로 계산",
    slotTimesDefaultEdited: "· 쓸 수 있는 최근 run이 없어 고친 요청 말고는 1,000ms로 계산",
    slotTimesFailed: "· 최근 run을 읽지 못해 모두 1,000ms로 계산",
    slotTimesFailedEdited: "· 최근 run을 읽지 못해 고친 요청 말고는 1,000ms로 계산",
    slotTimesLoading: "· 최근 run의 응답 시간을 불러오는 중…",
    slotTimesRun: "· 최근 run의 응답 시간으로 계산, 기록이 없는 요청은 1,000ms",
    slotTimesRunEdited:
      "· 고친 요청 말고는 최근 run의 응답 시간으로 계산, 기록이 없는 요청은 1,000ms",
    slotTimeLabel: (name: string) => `${name} 응답 시간(ms)`,
    slotTimeInvalid: "응답 시간을 1에서 1,000,000 사이의 수로 적으세요.",
    // 실행 창 바닥의 요약
    summaryInvalid: "요청별 목표를 확인하세요",
    summaryRequests: (n: string) => `요청 모두 ${n}건`,
    summaryStarts: (n: string) => `시작 모두 ${n}번`,
    /** null이면 시점이 하나뿐이다. */
    summaryCannotSend: (points: number | null) =>
      `${points === null ? "" : `시점 ${points}개는 `}적은 대로 보낼 수 없습니다`,
    summarySlotsLow: (least: string) => `동시 요청 상한이 권장 최소값 ${least}보다 작습니다`,
    // 「간단」의 읽기 전용 카드
    cardTitle: "요청별 목표가 설정되어 있습니다",
    cardEdit: "바꾸려면 「상세」로 여세요.",
    cardRuns: "지금 실행하면 이 설정대로 나갑니다.",
    tab: "요청별",
    // 흐름이 둘 이상인 시나리오의 안내
    flowNotice: (flows: number) =>
      `이 방식에서는 흐름 ${flows}개를 차례로 똑같이 실행합니다. 흐름마다 같은 횟수로 나갑니다.`,
    flowNoticeAdvice: "요청마다 양을 다르게 보내려면 「요청별」을 고르세요.",
    switchToMix: "요청별로 바꾸기",
    sequentialNotice:
      "흐름이 둘 이상이면 「순서대로」는 흐름마다 데이터 일부만 되풀이할 수 있습니다. 모든 행을 고르게 쓰려면 「무작위」를 고르세요.",
    switchToRandom: "무작위로 바꾸기",
  },
  // 리포트의 「요청별 목표와 실제」 절(request-mix D). 화면과 인쇄가 함께 읽는다.
  mixReport: {
    segmentFromStart: (to: string) => `시작 → ${to}`,
    segmentBetween: (from: string, to: string) => `${from} → ${to}`,
    segmentWhole: "처음부터 끝까지",
    mergedLabel: (name: string, others: number) => `${name} 외 ${others}개`,
    sameNameLabel: (label: string, address: string) => `${label} (${address})`,
    shareTiny: "0.1% 미만",
    shareNearlyAll: "99.9% 초과",
    leadBusiest: (segment: string): LinePart[] => [
      plain("요청이 가장 몰린 구간은 "),
      strong(`「${segment}」`),
      plain("입니다. 이 구간에서 "),
    ],
    leadSent: (target: string, sent: string): LinePart[] => [
      plain(`목표 ${target}번 가운데 `),
      strong(`${sent}번`),
      plain("을 보냈고 "),
    ],
    leadErrors: (errors: string, share: string): LinePart[] => [
      plain("오류는 "),
      strong(`${errors}번(${share})`),
      plain("입니다."),
    ],
    leadNoErrors: "오류는 없습니다.",
    leadSlowest: (name: string, latency: string): LinePart[] => [
      plain(" 응답이 가장 느린 요청은 "),
      strong(`「${name}」`),
      plain("이고 p95는 "),
      strong(latency),
      plain("입니다."),
    ],
    leadAllErrors: (all: string): LinePart[] => [
      plain(" 실행 전체의 오류는 "),
      strong(`${all}번`),
      plain("입니다."),
    ],
    leadErrorsAllIn: (all: string, segment: string): LinePart[] => [
      plain(" 실행 전체의 오류는 "),
      strong(`${all}번`),
      plain("이고, 모두 "),
      strong(`「${segment}」`),
      plain(" 구간에서 났습니다."),
    ],
    leadErrorsMostIn: (all: string, segment: string, most: string): LinePart[] => [
      plain(" 실행 전체의 오류는 "),
      strong(`${all}번`),
      plain("이고, "),
      strong(`「${segment}」`),
      plain(" 구간에 "),
      strong(`${most}번`),
      plain("으로 가장 많습니다."),
    ],
    leadNotReached: (
      segment: string,
      endedEarly: boolean,
      target: string,
      sent: string,
    ): LinePart[] => [
      plain("요청이 가장 몰리는 구간 "),
      strong(`「${segment}」`),
      plain(
        `에 이르기 전에 실행이 ${endedEarly ? "끝났습니다" : "멈췄습니다"}. 전체 목표 ${target}번 가운데 `,
      ),
      strong(`${sent}번`),
      plain("을 보냈습니다."),
    ],
    leadNotStarted: (target: string): LinePart[] => [
      plain(`부하가 시작되기 전에 실행이 끝났습니다. 목표 ${target}번 가운데 `),
      strong("0번"),
      plain("을 보냈습니다."),
    ],
    leadStartsOnly: (target: string, started: string): LinePart[] => [
      plain(`목표를 요청이 아니라 시작 횟수로 적은 실행입니다. 목표 ${target}번 가운데 `),
      strong(`${started}번`),
      plain(" 시작했습니다."),
    ],
    unmatchedTitle: "숫자를 함께 맞출 수 없음",
    unmatchedText:
      "한 흐름에 든 요청은 함께 나가서, 적은 숫자를 모두 맞출 수 없었습니다. 가장 가까운 숫자로 보냈습니다.",
    notStartedTitle: "시작하지 못함",
    notStartedText: "시작할 차례에 흐름을 시작하지 못했습니다.",
    stopAborted: (time: string) => ` 실행을 ${time}에 중단해서 그 뒤의 몫도 여기 들어 있습니다.`,
    stopFailed: (time: string) =>
      ` 실행이 ${time}에 실패로 끝나서 그 뒤의 몫도 여기 들어 있습니다.`,
    stopEarly: (time: string) => ` 실행이 ${time}에 일찍 끝나서 그 뒤의 몫도 여기 들어 있습니다.`,
    slotsFull: (slots: string, dropped: string) =>
      ` 동시 요청 상한(${slots}개)이 모두 쓰이고 있어 시작하지 못한 것이 ${dropped}번입니다.`,
    cutTitle: "흐름이 끊김",
    cutText: "흐름이 이 요청까지 가지 못했습니다. 앞 요청이 실패했거나 실행이 끝났을 때입니다.",
    title: "요청별 목표와 실제",
    // 그림
    pictureTitle: "시간에 따른 목표와 실제",
    keyActual: "실제",
    showOthers: "다른 요청도 옅게 보기",
    showTopOthers: (n: number) => `목표가 큰 요청 ${n}개도 옅게 보기`,
    otherRequests: "그 밖의 요청",
    timeLabel: "볼 시각",
    chartLabel: (name: string) => `${name} 목표와 실제`,
    panelRate: "초당 요청 수",
    panelP95: "응답 시간 p95 (ms)",
    panelErrors: "초당 오류 수",
    nowTarget: (rate: string) => `목표 초당 ${rate}번`,
    nowSent: (rate: string) => `실제 초당 ${rate}번`,
    nowErrors: (rate: string) => `오류 초당 ${rate}번`,
    nowStopped: "멈춘 뒤",
    nowEnded: "끝난 뒤",
    nowLate: "끝난 뒤 도착한 응답",
    noErrors: "이 요청에는 오류가 없습니다.",
    grouped: (time: string) =>
      `실행이 길어 ${time}씩 묶어 그렸습니다. 요청 수와 오류 수는 초당 평균, 응답 시간은 그 사이 가장 느린 초의 p95입니다.`,
    viewGroup: "그림 보기",
    viewBig: "하나씩 크게",
    viewSmall: "모두 작게",
    smallHint: "세로 눈금은 요청마다 다릅니다. 이름을 누르면 크게 봅니다.",
    openBig: (name: string) => `${name} 크게 보기`,
    drawRest: (n: number) => `나머지 ${n}개도 그리기`,
    // 표
    resultTitle: "요청별·구간별 결과",
    resultTitleWhole: "요청별 결과",
    showAllSegments: (n: number) => `모든 구간 보기 (${n}개)`,
    showFewerSegments: "구간 줄여 보기",
    headRequest: "요청",
    headWhole: "전체",
    busiestBadge: "가장 몰린 구간",
    busiestBadgeAhead: "가장 몰리는 구간",
    mostErrorsBadge: "오류가 가장 많은 구간",
    timeRange: (from: string, to: string) => `${from} – ${to}`,
    showInPicture: "그림에서 보기",
    startCount: "시작 횟수",
    sumRow: "모든 요청",
    times: (n: string) => `${n}번`,
    cellTarget: (n: string) => `목표 ${n}`,
    cellDifference: (signed: string) => `· ${signed}`,
    cellErrors: (n: string, share: string | null) =>
      share === null ? `오류 ${n}` : `오류 ${n} (${share})`,
    cellP95: (latency: string) => `p95 ${latency}`,
    flowGroupNote: "합계에 넣지 않습니다. 구간마다 몇 번 시작했는지는 세지 않습니다.",
    startGroup: "요청 수를 셀 수 없는 시나리오",
    startGroupNote: "합계에 넣지 않습니다.",
    repeatHint: (n: string) => `구간 숫자는 ${n}번 반복을 합친 것입니다. `,
    p95Of: {
      passed: "p95는 통과한 요청의 응답 시간입니다.",
      failed: "p95는 실패한 요청의 응답 시간입니다.",
      all: "p95는 모든 요청의 응답 시간입니다.",
    },
    receivedHint: " 응답을 받은 때로 세므로, 느린 응답은 다음 구간에 들어갈 수 있습니다.",
    noTargetHint: (names: string) =>
      `조건에 따라 나가는 횟수가 달라 목표가 없는 요청: ${names}. 실제 결과는 아래 스텝 표에 있습니다.`,
    // 까닭
    reasonsTitle: "목표와 다른 까닭",
    reasonsWorst: (name: string, signed: string) => ` · 가장 큰 차이는 ${name} ${signed}번`,
    reasonsNone: "모든 요청이 목표만큼 나갔습니다(차이 1번 이하).",
    reasonsShowAll: (n: number) => `모두 보기 (${n}개)`,
    reasonsShowFewer: (n: number) => `차이가 큰 ${n}개만 보기`,
    headTarget: "목표",
    headUnmatched: "숫자를 함께\n맞출 수 없음",
    headSent: "보냄",
    // 흐름별 시작 횟수
    flowStartsTitle: "흐름별 시작 횟수",
    flowStartsSummary: (flows: number, total: string) => ` · 흐름 ${flows}개, 모두 ${total}번`,
    headFlow: "흐름",
    headStarted: "시작한 횟수",
    headShare: "비율",
    // 내려받기
    downloadCsv: "요청별 목표 CSV",
    downloadHelp:
      "요청마다 구간마다의 목표·보낸 수·오류·p95. XLSX에는 요청마다 한 줄인 시트도 함께 들어갑니다.",
  },
} as const;
