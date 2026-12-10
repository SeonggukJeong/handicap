// 판정 묶음: 판정 상자·지표 칸 목표 줄(R22·R23), 그 밖의 기준 표(R24), 부록 판정 표.
// 화면이 줄을 고르는 약속(표준판 6줄·못 지킨 줄 먼저, 요약판 세 꼴)은 ui/src/print/verdict.ts를 불러 쓰지 않고 자리로 따로 쓴다.
import { W } from "./words.mjs";
import { norm } from "./format.mjs";
import { bundle, compare, checkNoCriteriaBox } from "./check-head.mjs";
import {
  CARD_METRICS,
  splitVerdict,
  rowTexts,
  rowPair,
  baseDigits,
  notePair,
  isArbitraryPercentile,
} from "./criteria.mjs";

const STANDARD_MAX = 6;
const MISSING_ROW = "(줄 없음)";
const NONE = "(없음)";
const KPI_LINE = /^목표 (.+) (이하|이상) (● 달성|✕ 미달) \((.+)\)$/u;
const APPENDIX_REF = /^부록(?: \d+)?$/u;

/** 시나리오의 단계 이름을 찾는 함수(없으면 id). */
function stepNamer(steps) {
  const names = new Map([...steps.main, ...steps.setup].map((s) => [s.id, s.name]));
  return (id) => names.get(id) ?? id;
}

const stripParens = (text) => text.slice(1, -1);

/** 지표 칸 한 줄의 기대 글자(바깥 괄호를 뗀 실측 글자까지). */
function expectedCard(row) {
  const pair = rowPair(row);
  const head = row.direction === "max" ? W.kpiTargetMax(pair.threshold) : W.kpiTargetMin(pair.threshold);
  const word = row.passed ? W.kpiMet : W.kpiMissed;
  let measured;
  if (row.no_sample) measured = W.kpiMeasuredNone(W.noSample);
  else if (pair.tiny) measured = W.kpiMeasuredTiny(pair.actual);
  else measured = W.kpiMeasured(pair.actual);
  return { pair, head, word, measured: stripParens(measured), line: `${head} ${word} ${measured}` };
}

/** 판정 상자(R22)와 지표 칸 넷의 목표 줄(R23). 판정이 없는 run은 「기준 미설정」 맞대기로 돌아간다. */
export function checkVerdictBox(screen, report, seen) {
  if (!report.verdict) return checkNoCriteriaBox(screen);
  const b = bundle("판정 상자");
  const rows = report.verdict.criteria;
  const failed = rows.filter((r) => !r.passed).length;
  seen.add(failed > 0 ? "판정 상자 부적합" : "판정 상자 적합");
  compare(
    b,
    "판정 상자 큰 글자",
    screen.vbox ? norm(screen.vbox.big) : "(상자 없음)",
    failed > 0 ? W.verdictFail : W.verdictPass,
  );
  compare(
    b,
    "판정 상자 작은 글자",
    screen.vbox ? norm(screen.vbox.sub) : "(상자 없음)",
    failed > 0 ? W.verdictSubFail(rows.length, failed) : W.verdictSubPass(rows.length),
  );
  const { cards } = splitVerdict(rows);
  for (const label of Object.keys(CARD_METRICS)) {
    const card = screen.kpis.find((k) => k.label === label);
    const shown = card ? norm(card.target) : "(칸 없음)";
    const row = cards.get(label);
    if (row === undefined) {
      compare(b, `${label} 목표`, shown, W.kpiNoTarget);
      continue;
    }
    const want = expectedCard(row);
    seen.add(row.passed ? "지표 칸 달성 줄" : "지표 칸 미달 줄");
    notePair(want.pair, baseDigits(row.metric), row, seen);
    const m = KPI_LINE.exec(shown);
    if (m === null) {
      // 풀리지 않는 줄: 세 칸 모두 어긋난 칸이다.
      b.cells += 3;
      for (const part of ["목표", "판정", "실측"]) b.bad.push({ where: `${label} ${part}`, shown, expected: want.line });
      continue;
    }
    compare(b, `${label} 목표`, `목표 ${m[1]} ${m[2]}`, want.head);
    compare(b, `${label} 판정`, m[3], want.word);
    compare(b, `${label} 실측`, m[4], want.measured);
  }
  return b;
}

/** 화면의 i번째 줄과 기대의 i번째 줄을 네 칸으로 맞댄다. 한쪽에만 있는 줄은 줄마다 어긋난 칸 하나. */
function compareRows(b, label, shownRows, wantRows, seen, note) {
  const n = Math.max(shownRows.length, wantRows.length);
  for (let i = 0; i < n; i++) {
    const shown = shownRows[i];
    const want = wantRows[i];
    const at = `${label} 줄 ${i + 1}`;
    if (shown === undefined) {
      compare(b, at, MISSING_ROW, want.name);
    } else if (want === undefined) {
      compare(b, at, shown.name, MISSING_ROW);
    } else {
      compare(b, `${at} 이름`, shown.name, want.name);
      compare(b, `${at} 기준`, shown.target, want.target);
      compare(b, `${at} 실측`, shown.actual, want.actual);
      compare(b, `${at} 판정`, shown.judgement, want.judgement);
      if (note) note(i);
    }
  }
}

const countOf = (rows) => rows.filter((r) => !r.passed);

/** 그 밖의 기준 표(표준판 6줄과 「외」 줄·요약판 세 꼴). */
export function checkOtherCriteria(screen, report, steps, kind, seen) {
  const b = bundle("그 밖의 기준");
  const { others } = splitVerdict(report.verdict?.criteria ?? []);
  const fails = countOf(others);
  const name = stepNamer(steps);
  const shown = screen.others ?? { rows: [], rest: null, oneLine: null };
  const wantOf = (rows) => rows.map((r) => rowTexts(r, name));
  const noteRow = (rows) => (i) => {
    const row = rows[i];
    notePair(rowPair(row), baseDigits(row.metric), row, seen);
    if (row.target !== undefined && row.target !== null) seen.add("스텝 기준 줄");
    if (isArbitraryPercentile(row.metric)) seen.add("임의 백분위 줄");
  };

  if (kind === "summary") {
    summaryOthers(b, shown, others, fails, wantOf, noteRow, seen);
    return b;
  }

  if (others.length === 0) {
    const present = shown.rows.length > 0 || shown.rest !== null;
    compare(b, "그 밖의 기준 표", present ? `표 있음 (${shown.rows.length}줄)` : "표 없음", "표 없음");
    return b;
  }
  if (others.length <= STANDARD_MAX) {
    compare(b, "그 밖의 기준 줄 수", shown.rows.length, others.length);
    compareRows(b, "그 밖의 기준", shown.rows, wantOf(others), seen, noteRow(others));
    compare(b, "그 밖의 기준 「외」 줄", shown.rest ?? NONE, NONE);
    return b;
  }
  seen.add("본문 판정 표 6줄과 외 줄");
  // 못 지킨 줄 먼저, 같은 쪽 안에서는 판정 줄 순서(안정 정렬).
  const sorted = [...others.filter((r) => !r.passed), ...others.filter((r) => r.passed)];
  const top = sorted.slice(0, STANDARD_MAX);
  const rest = sorted.slice(STANDARD_MAX);
  compare(b, "그 밖의 기준 줄 수", shown.rows.length, top.length);
  compareRows(b, "그 밖의 기준", shown.rows, wantOf(top), seen, noteRow(top));
  const pass = rest.filter((r) => r.passed).length;
  const fail = rest.length - pass;
  let want;
  if (fail === 0) {
    want = W.criteriaAllMet(rest.length);
  } else {
    const parts = [];
    if (pass > 0) parts.push(W.criteriaRestPass(pass));
    if (fail > 0) parts.push(W.criteriaRestFail(fail));
    // 「부록」 글자는 화면이 정하는 쪽수 번호가 붙을 수 있어 읽어 온다. 부록 꼴이 아니면 기대와 달라져 어긋난 칸이 된다.
    const m = /^외 .* — (.+) 참조$/u.exec(shown.rest ?? "");
    const ref = m !== null && APPENDIX_REF.test(m[1]) ? m[1] : "부록";
    want = W.criteriaRestMixed(rest.length, parts.join(" · "), ref);
  }
  compare(b, "그 밖의 기준 「외」 줄", shown.rest ?? NONE, want);
  return b;
}

function summaryOthers(b, shown, others, fails, wantOf, noteRow, seen) {
  const f = fails.length;
  if (shown.rows.length > 0) {
    seen.add("요약판 판정 표");
    const k = shown.rows.length;
    const allowed = [Math.min(3, f), Math.min(1, f)];
    compare(
      b,
      "그 밖의 기준 줄 수",
      k,
      allowed.includes(k) ? k : [...new Set(allowed)].join(" 또는 "),
    );
    const want = fails.slice(0, k);
    compareRows(b, "그 밖의 기준", shown.rows, wantOf(want), seen, noteRow(want));
    compare(b, "그 밖의 기준 「외」 줄", shown.rest ?? NONE, f - k > 0 ? W.criteriaRestFailOnly(f - k) : NONE);
    return;
  }
  if (shown.oneLine !== null) {
    seen.add("요약판 판정 한 줄");
    compare(b, "요약판 판정 한 줄", shown.oneLine, f > 0 ? W.criteriaOneLine(others.length, f) : NONE);
    return;
  }
  if (f > 0) {
    b.cells += 1;
    b.bad.push({
      where: "판정 표가 어느 꼴로도 없음",
      shown: "(표도 한 줄도 없음)",
      expected: `못 지킨 ${f}줄을 보이는 표 또는 한 줄`,
    });
    return;
  }
  compare(b, "요약판 판정 표", "표도 한 줄도 없음", "표도 한 줄도 없음");
}

/** 부록 판정 표: 지표 칸 밖 줄이 6개를 넘을 때만 있고, 판정 줄 순서 그대로 전부 싣는다. */
export function checkAppendix(screen, report, steps, seen) {
  const b = bundle("부록 판정 표");
  const { others } = splitVerdict(report.verdict?.criteria ?? []);
  const appendix = screen.appendix ?? null;
  if (others.length <= STANDARD_MAX) {
    compare(b, "부록 판정 표", appendix === null ? "없음" : "있음", "없음");
    return b;
  }
  if (appendix === null) {
    compare(b, "부록 판정 표", "없음", "있음");
    return b;
  }
  seen.add("부록 판정 표");
  if (appendix.fragments > 1) seen.add("이어진 표");
  const name = stepNamer(steps);
  compare(b, "부록 판정 표 줄 수", appendix.rows.length, others.length);
  compareRows(b, "부록 판정 표", appendix.rows, others.map((r) => rowTexts(r, name)), seen, null);
  if (others.length === 8 && appendix.rows.length === 8) seen.add("부록 판정 표 8줄");
  return b;
}
