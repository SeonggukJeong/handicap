// 첫 쪽(표준판·요약판 공통)의 묶음: 측정 식별(R12)·다른 기준 줄(R13)·지표 칸(R14)·판정 상자(R15).
// 화면 글자와 기대 글자는 대상에서 온 글자 그대로 Bundle.bad에 싣는다(자르기·이스케이프는 보고서 쪽).
import { W } from "./words.mjs";
import {
  norm,
  fmtCount,
  fmtPct,
  fmtRpsNumber,
  fmtMs,
  fmtMeanMs,
  hasSample,
  otherBasisRps,
  otherBasisP95,
  otherBasisPct,
} from "./format.mjs";

export function bundle(name) {
  return { name, cells: 0, bad: [] };
}

/** 한 칸을 맞댄다: 칸 수 1을 올리고 다르면 어긋난 칸으로 적는다. */
export function compare(b, where, shown, expected) {
  b.cells += 1;
  if (shown !== expected) b.bad.push({ where, shown: String(shown), expected: String(expected) });
}

/** R12: 「측정 식별」의 `#` 뒤 여섯 글자 = run id의 끝 여섯 글자. 라벨이 붙으면 뒤에 ` · "라벨"`이 온다. */
export function checkIdent(screen, runId) {
  const b = bundle("측정 식별");
  const expected = `#${runId.slice(-6)}`;
  b.cells = 1;
  const shown = screen.ident;
  const ok = shown !== null && (shown === expected || shown.startsWith(`${expected} · `));
  if (!ok) b.bad.push({ where: "측정 식별", shown: shown === null ? "(없음)" : shown, expected });
  return b;
}

const OTHER_LINE = new RegExp(`^(.+): 초당 요청 (\\S+) · p95 (${W.speedDash}|\\S+ ms) · 오류 (\\S+)$`, "u");

/** R13: 다른 기준 줄. */
export function checkBasisOther(screen, report, seen) {
  const b = bundle("다른 기준 줄");
  const other = report.basis?.other;
  const line = screen.basisOther === null || screen.basisOther === undefined ? null : norm(screen.basisOther);
  if (!other) {
    compare(b, "다른 기준 줄", line === null ? "줄 없음" : line, "줄 없음");
    return b;
  }
  seen.add("다른 기준 줄");
  const m = line === null ? null : OTHER_LINE.exec(line);
  const sample = report.sample?.selected ?? "all";
  const dash = sample === "passed" && (other.count === 0 || other.error_rate >= 1);
  if (dash) seen.add("다른 기준 줄 값 없음");
  const pct = otherBasisPct(other.error_rate);
  if (pct === "<0.1%") seen.add("0.1% 미만");
  const want = {
    label: report.basis.selected === "steady" ? W.basisWhole : W.basisSteady,
    rps: otherBasisRps(other.rps),
    p95: dash ? W.speedDash : otherBasisP95(other.p95_ms),
    pct,
  };
  if (m === null) {
    // 줄이 없거나 꼴이 다르다: 값 세 칸이 모두 못 읽힌 것으로 센다.
    const shown = line === null ? "(줄 없음)" : line;
    const expected = W.otherLine(want.label, want.rps, dash ? null : want.p95, want.pct);
    b.cells = 3;
    b.bad.push({ where: "다른 기준 줄", shown, expected });
    return b;
  }
  const [, label, rps, p95, shownPct] = m;
  if (label !== want.label) b.bad.push({ where: "다른 기준 줄 이름", shown: label, expected: want.label });
  compare(b, "다른 기준 줄 처리량", rps, want.rps);
  compare(b, "다른 기준 줄 95% 응답", p95, want.p95);
  compare(b, "다른 기준 줄 오류율", shownPct, want.pct);
  return b;
}

/** R14: 지표 칸 넷의 값과 오류율 풀이의 「실패 N건 / 전체 M건」 = 칸 5. */
export function checkKpis(screen, report, seen) {
  const b = bundle("지표 칸");
  const { summary } = report;
  const notSent = report.steps.reduce((a, s) => a + (s.not_sent ?? 0), 0);
  const sampled = hasSample(report.sample?.default ?? "all", {
    count: summary.count,
    errors: summary.errors,
    notSent,
  });
  const find = (label) => screen.kpis.find((k) => k.label === label);
  const note = (text) => {
    if (text === W.msUnderOne) seen.add("1ms 미만");
    if (text === W.capSec) seen.add("60초 이상");
    if (text === W.secUnit("59.9")) seen.add("59.9초");
    if (text === W.pctUnderTenth) seen.add("0.1% 미만");
  };
  const cell = (label, part, shownOf, expected) => {
    const card = find(label);
    compare(b, `${label} ${part}`, card ? shownOf(card) : "(칸 없음)", expected);
  };

  cell(W.kpiRps, "값", (k) => norm(k.value), fmtRpsNumber(summary.rps));

  const capped = summary.stats?.capped ?? false;
  const mean = sampled ? fmtMeanMs(summary.mean_ms, capped) : W.dash;
  if (sampled && capped && summary.mean_ms < 60000) seen.add("평균 「이상」");
  note(mean);
  cell(W.kpiMean, "값", (k) => norm(k.value), mean);

  const p95 = sampled ? fmtMs(summary.p95_ms) : W.dash;
  note(p95);
  cell(W.kpiP95, "값", (k) => norm(k.value), p95);

  const pct = fmtPct(summary.count > 0 ? summary.errors / summary.count : 0);
  note(pct);
  cell(W.kpiErr, "값", (k) => norm(k.value), pct);
  cell(
    W.kpiErr,
    "풀이",
    (k) => norm(k.explain),
    W.kpiErrExplain(fmtCount(summary.errors), fmtCount(summary.count)),
  );
  return b;
}

/** R15: 기준이 없는 run의 판정 상자 「기준 미설정」과 지표 칸 넷의 「목표 없음」. */
export function checkNoCriteriaBox(screen) {
  const b = bundle("판정 상자");
  compare(b, "판정 상자", screen.vbox ? norm(screen.vbox.big) : "(상자 없음)", W.noCriteria);
  for (const label of [W.kpiRps, W.kpiMean, W.kpiP95, W.kpiErr]) {
    const card = screen.kpis.find((k) => k.label === label);
    compare(b, `${label} 목표`, card ? norm(card.target) : "(칸 없음)", W.kpiNoTarget);
  }
  return b;
}
