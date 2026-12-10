// 비교 화면의 첫 쪽 묶음: 머리·종합 상자·핵심 지표 표·요약 문장(spec R10–R14).
// 기대 글자는 두 리포트에서 따로 계산하고, 화면 글자는 대상에서 온 그대로 Bundle.bad에 싣는다.
import { W, CODE_NAMES } from "./words.mjs";
import { norm, fmtCount } from "./format.mjs";
import { bundle, compare } from "./check-head.mjs";
import { metricRows, headline, topRow } from "./change.mjs";
import { isOpenLoop } from "./check-tables.mjs";
import { isSimplePair, sameConditions, codeChange, verdictKind, verdictSignal } from "./compare.mjs";

const OUT_OF_SCOPE = "이 검사의 범위 밖(간단하지 않은 쌍)";
const NOT_FOUND = "(없음)";

// ui/src/print/compare/headline.ts 의 GLYPH(번역 글자가 아니라 모양이라 ko.ts에 없다)
const GLYPH = { improved: "▼", worsened: "▲", mixed: "◆", similar: "=", reference: "※" };

export const outOfScope = (b) => b.bad.push({ where: OUT_OF_SCOPE, shown: "", expected: "" });

const rowsOf = (pair) => metricRows(pair.before.report, pair.after.report);

const VERDICT_WORD = { pass: W.verdictPass, fail: W.verdictFail, none: W.noCriteria };

const verdictWord = (side) => VERDICT_WORD[verdictKind(side)];

/** R10·R28: 이전·이후 상자의 `#<끝 6자>` 둘과 판정 낱말 둘. */
export function checkCmpHead(screen, pair, seen = new Set()) {
  const b = bundle("머리");
  const sides = [
    { role: W.cmpRoleBefore, side: pair.before },
    { role: W.cmpRoleAfter, side: pair.after },
  ];
  sides.forEach(({ role, side }, i) => {
    const box = screen.runs[i];
    const shown = box === undefined ? "(상자 없음)" : `${box.role} ${box.shortId ?? "(id 없음)"}`;
    compare(b, `${role} 상자 id`, norm(shown), norm(`${role} #${side.id.slice(-6)}`));
  });
  sides.forEach(({ role, side }, i) => {
    const box = screen.runs[i];
    const shown = box === undefined ? "(상자 없음)" : box.verdict;
    const want = norm(verdictWord(side));
    compare(b, `${role} 상자 판정`, shown, want);
    if (shown === want && verdictKind(side) === "pass") seen.add("비교: 머리 적합");
    if (shown === want && verdictKind(side) === "fail") seen.add("비교: 머리 부적합");
  });
  if (screen.runs.length > sides.length) {
    b.bad.push({ where: "run 상자 수", shown: String(screen.runs.length), expected: String(sides.length) });
  }
  return b;
}

/** R11·R12: 주요 지표 개수 네 글자와 결론. 참고용은 화면이 말한 것을 따르되 조건이 같은 쌍에는 없어야 한다. */
export function checkCmpBox(screen, pair, seen) {
  const b = bundle("종합 상자");
  const box = screen.box;
  if (box === null) {
    b.cells = 1;
    b.bad.push({ where: "종합 상자", shown: "(상자 없음)", expected: "종합 상자" });
    return b;
  }
  if (box.ref) seen.add("비교: 참고용 상자");
  if (box.ref && sameConditions(pair)) {
    b.bad.push({ where: "참고용 줄", shown: W.cmpRefLine, expected: "(조건이 같은 쌍에는 없음)" });
  }
  const signal = verdictSignal(pair);
  const wantLine =
    signal === "good"
      ? W.cmpVerdictLine(W.cmpGlyphFail, W.cmpGlyphPass)
      : signal === "bad"
        ? W.cmpVerdictLine(W.cmpGlyphPass, W.cmpGlyphFail)
        : NOT_FOUND;
  const shownLine = box.verdictLine ?? NOT_FOUND;
  compare(b, "종합 상자 판정 줄", shownLine, norm(wantLine));
  if (signal !== null && shownLine === norm(wantLine)) seen.add("비교: 판정이 바뀐 상자");
  if (!isSimplePair(pair)) {
    compare(b, "종합 상자", "있음", "있음");
    outOfScope(b);
    return b;
  }
  const h = headline(rowsOf(pair), signal);
  if (h.answer === "mixed") seen.add("비교: 엇갈림");
  const shown = (text) => text ?? NOT_FOUND;
  compare(b, "주요 지표 수", shown(box.total), norm(W.cmpTotal(h.total)));
  compare(b, "좋아짐 수", shown(box.better), norm(W.cmpBetterCount(h.better)));
  compare(b, "비슷 수", shown(box.similar), norm(W.cmpSimilarCount(h.similar)));
  compare(b, "나빠짐 수", shown(box.worse), norm(W.cmpWorseCount(h.worse)));
  const key = box.ref ? "reference" : h.answer;
  compare(b, "결론", box.big, norm(`${GLYPH[key]} ${W.cmpWords[key]}`));
  return b;
}

function recordRowBranches(r, seen) {
  if (r.cls === "better") seen.add("비교: 좋아짐 줄");
  if (r.cls === "worse") seen.add("비교: 나빠짐 줄");
  if (r.cls === "similar") seen.add("비교: 비슷 줄");
  if (r.cls === "none") seen.add("비교: 값 없음 줄");
  if (r.isNew) seen.add("비교: 새로 생김");
  if (r.lead.endsWith(W.cmpSmallDiff)) seen.add("비교: 차이 작음");
  if (r.extended) seen.add("비교: 자릿수 늘린 값");
  if (r.lead.endsWith(W.cmpCutNoPct)) seen.add("비교: 변화율 계산 불가");
  const orMore = W.orMore("").trim();
  if (r.key === "mean_ms" && [r.beforeText, r.afterText].some((t) => t.endsWith(` ${orMore}`))) seen.add("비교: 평균 이상");
}

/** R13: 머리글·줄마다 이전·이후·변화 앞 글자·낱말·줄 수. 요약판은 90%·최대 줄이 없다. */
export function checkCmpKpi(screen, pair, kind, seen) {
  const b = bundle("핵심 지표 표");
  const t = screen.kpi;
  if (t === null) {
    b.cells = 1;
    b.bad.push({ where: "핵심 지표 표", shown: "(표 없음)", expected: "핵심 지표 표" });
    return b;
  }
  const simple = isSimplePair(pair);
  const rows = rowsOf(pair).filter((r) => kind !== "summary" || !r.standardOnly);

  const withBars = [...W.cmpKpiCols, W.cmpKpiBars].map(norm);
  const plain = W.cmpKpiCols.map(norm);
  const accepted = kind === "summary" ? [plain, withBars] : [withBars];
  const shownHeaders = t.headers.join(" | ");
  const headerText = (cols) => cols.join(" | ");
  const columns = accepted.find((cols) => headerText(cols) === shownHeaders) ?? accepted[accepted.length - 1];
  compare(b, "머리글", shownHeaders, headerText(columns));

  const used = new Set();
  const order = [];
  for (const r of rows) {
    const name = norm(r.name);
    const at = t.rows.findIndex((x, i) => !used.has(i) && x.name === name);
    const skipChange = !simple && r.key === "error_rate";
    if (at < 0) {
      b.cells += skipChange ? 3 : 5; // 있는 줄이 맞대는 칸 수와 같다: 이전·이후·(변화·낱말)·칸 수
      b.bad.push({ where: `줄 없음: ${name}`, shown: "(줄 없음)", expected: name });
      continue;
    }
    used.add(at);
    order.push(at);
    const x = t.rows[at];
    compare(b, `${name} 이전`, x.cells[0] ?? "(칸 없음)", norm(r.beforeText));
    compare(b, `${name} 이후`, x.cells[1] ?? "(칸 없음)", norm(r.afterText));
    if (!skipChange) {
      recordRowBranches(r, seen);
      compare(b, `${name} 변화`, x.cells[2] ?? "(칸 없음)", norm(r.lead));
      compare(b, `${name} 낱말`, (x.smalls?.[2] ?? []).join(" ") || "(낱말 없음)", norm(r.word));
    }
    compare(b, `${name} 칸 수`, String(x.cells.length), String(columns.length));
  }
  t.rows.forEach((x, i) => {
    if (!used.has(i)) b.bad.push({ where: `남는 줄: ${x.name}`, shown: x.name, expected: "(기대한 줄이 아님)" });
  });
  if (order.some((at, i) => i > 0 && at < order[i - 1])) {
    b.bad.push({ where: "줄 순서", shown: t.rows.map((x) => x.name).join(", "), expected: rows.map((r) => norm(r.name)).join(", ") });
  }
  compare(b, "줄 수", String(t.rows.length), String(rows.length));
  if (!simple) outOfScope(b);
  return b;
}

// ── 요약 문장 ────────────────────────────────────────────────────────────

// 줄 꼴의 머리 글자(ko.ts print.cmp.lines): 1번 「판정…」, 3번 「반면 …」, 5번 「준비…」
const HEAD_VERDICT = "판정";
const HEAD_OPPOSITE = "반면 ";
const HEAD_SETUP = "준비";
const SENTENCE_JOIN = " "; // ko.ts: print.cmp.lines.sentenceJoin
const LABEL = "\uE000"; // 단계 라벨 자리(대상 글자에 없는 글자)
const LABEL_FORM = "(?:[①-⑳]|\\d+\\.) ";

const escRe = (text) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/** 화면 줄의 번호(1–5), 어느 꼴에도 안 맞으면 null. */
function shapeOf(text) {
  if (text.startsWith(W.cmpRefLineHead) && text.endsWith(W.cmpRefLineTail)) return 4;
  if (text.startsWith(HEAD_VERDICT)) return 1;
  if (text.startsWith(HEAD_OPPOSITE)) return 3;
  if (text.startsWith(HEAD_SETUP)) return 5;
  if (Object.values(W.cmpMetric).some((name) => text.startsWith(`${name} `))) return 2;
  return null;
}

function codeSentence(c) {
  const code =
    c.code === "notSent"
      ? W.cmpNotSent
      : c.code === 0
        ? W.cmpNoResponse
        : CODE_NAMES[c.code] === undefined
          ? String(c.code)
          : W.cmpCodeLine(String(c.code), CODE_NAMES[c.code]);
  const n = fmtCount(c.before);
  const m = fmtCount(c.after);
  if (c.after === 0) return W.cmpCodeZeroed(LABEL, code, n);
  if (c.before === 0) return W.cmpCodeAppeared(LABEL, code, m);
  return c.after < c.before ? W.cmpCodeReduced(LABEL, code, n, m) : W.cmpCodeIncreased(LABEL, code, n, m);
}

/** 읽을 수 있는 프로필이 있으면 닫힌·열린 루프, 없으면 null. */
function loadKind(report) {
  const p = report.run?.profile;
  if (typeof p !== "object" || p === null) return null;
  return isOpenLoop(report) ? "open" : "closed";
}

function setupUnit(pair) {
  const kinds = [loadKind(pair.before.report), loadKind(pair.after.report)];
  if (kinds[0] === "closed" && kinds[1] === "closed") return "user";
  if (kinds[0] === "open" && kinds[1] === "open") return "slot";
  return null;
}

/** 1번 줄: 같은 낱말이면 「두 측정 모두」, 둘 다 판정이 있으면 「바뀌었습니다」, 아니면 낱말 나란히. 이후가 적합이면 기준 수 문장이 붙는다. */
function expectedFirstLine(pair) {
  const [before, after] = [verdictKind(pair.before), verdictKind(pair.after)];
  const [bw, aw] = [VERDICT_WORD[before], VERDICT_WORD[after]];
  let form = "same";
  let text = W.cmpVerdictSame(aw);
  if (bw !== aw) {
    const judged = before !== "none" && after !== "none";
    form = judged ? "changed" : "words";
    text = judged ? W.cmpVerdictChanged(bw, aw) : W.cmpVerdictWords(bw, aw);
  }
  const allMet = after === "pass";
  if (allMet) {
    const rows = pair.after.report.verdict.criteria;
    text += `${SENTENCE_JOIN}${W.cmpAllMet(Array.isArray(rows) ? rows.length : 0)}`;
  }
  return { text, form, allMet };
}

/** 기대 줄 하나: id, 글자(단계 라벨 자리가 있을 수 있다), 단계 이름(라벨이 있을 때). */
function expectedLines(pair, simple) {
  const rows = rowsOf(pair);
  const h = headline(rows, verdictSignal(pair));
  const out = new Map();
  if (simple) {
    const lead = h.answer === "improved" || h.answer === "mixed" ? topRow(rows, "better") : h.answer === "worsened" ? topRow(rows, "worse") : null;
    if (lead !== null) {
      const text = W.cmpBiggest(lead.name, lead.beforeText, lead.afterText, lead.lead.slice(2));
      const change = lead.key === "error_rate" ? codeChange(pair) : null;
      out.set(2, change === null ? { text } : { text: `${text}${SENTENCE_JOIN}${codeSentence(change)}`, name: change.name, code: true });
    }
    const down = h.answer === "mixed" ? topRow(rows, "worse") : null;
    if (down !== null) out.set(3, { text: W.cmpOpposite(down.name, down.beforeText, down.afterText, down.lead.startsWith("▲")) });
  }
  const before = pair.before.report.setup;
  const after = pair.after.report.setup;
  if (before && after && before.failed !== after.failed) {
    out.set(5, { text: W.cmpSetupFailed(setupUnit(pair), fmtCount(before.failed), fmtCount(after.failed), after.failed > before.failed) });
  }
  return out;
}

/** 기대 줄과 화면 줄을 맞댄다. 단계 라벨이 있으면 번호 자리는 ①–⑳·`N.` 어느 것이든 받는다. */
function compareLine(b, where, shown, want) {
  const text = norm(want.text);
  if (want.name === undefined) {
    compare(b, where, shown, text);
    return;
  }
  const name = norm(want.name);
  const [head, tail] = text.split(LABEL);
  const re = new RegExp(`^${escRe(head)}${LABEL_FORM}${escRe(name)}${escRe(tail)}$`, "u");
  b.cells += 1;
  if (!re.test(shown)) b.bad.push({ where, shown, expected: `${head}(번호) ${name}${tail}` });
}

/** R14: 번호 줄을 꼴로 가려 기대 글자와 맞댄다. 요약판에서 2·3·5번 줄이 모두 없는 것은 줄인 판으로 받아들인다. */
export function checkCmpLines(screen, pair, kind, seen) {
  const b = bundle("요약 문장");
  const simple = isSimplePair(pair);
  const byId = new Map();
  const sequence = [];
  for (const text of screen.lines) {
    const id = shapeOf(text);
    if (id === null) {
      b.bad.push({ where: "알 수 없는 줄", shown: text, expected: "(어느 꼴에도 맞지 않음)" });
    } else if (byId.has(id)) {
      b.bad.push({ where: `요약 ${id}번 줄이 둘`, shown: text, expected: "(한 줄만)" });
    } else {
      byId.set(id, text);
      sequence.push(id);
    }
  }
  if (sequence.some((id, i) => i > 0 && id < sequence[i - 1])) {
    b.bad.push({ where: "요약 줄 순서", shown: sequence.join(", "), expected: [...sequence].sort((x, y) => x - y).join(", ") });
  }

  const want = expectedLines(pair, simple);
  const hasBars = screen.kpi?.headers?.includes(W.cmpKpiBars) ?? false;
  const optional = [2, 3, 5].filter((id) => want.has(id));
  const shortened = kind === "summary" && !hasBars && optional.length > 0 && optional.every((id) => !byId.has(id));
  if (shortened) seen.add("비교: 줄인 요약판");

  const first = expectedFirstLine(pair);
  const shownFirst = byId.get(1) ?? "(줄 없음)";
  compare(b, "요약 1번 줄", shownFirst, norm(first.text));
  if (shownFirst === norm(first.text)) {
    if (first.form === "changed") seen.add("비교 문장: 판정이 바뀜");
    if (first.form === "words") seen.add("비교 문장: 판정 낱말 나란히");
    if (first.allMet) seen.add("비교 문장: 기준 모두 지킴");
  }

  for (const id of [2, 3, 5]) {
    const w = want.get(id);
    const shown = byId.get(id);
    const unchecked = !simple && id !== 5; // 간단하지 않은 쌍의 2·3번 줄은 맞대지 않는다
    if (w === undefined) {
      if (shown !== undefined && !unchecked) b.bad.push({ where: `요약 ${id}번 줄`, shown, expected: "(없어야 하는 줄)" });
      continue;
    }
    if (shortened) continue;
    if (shown === undefined) {
      compare(b, `요약 ${id}번 줄`, "(줄 없음)", norm(w.text));
      continue;
    }
    if (id === 2) seen.add("비교 문장: 가장 큰 변화");
    if (id === 2 && w.code) seen.add("비교 문장: 코드 문장");
    if (id === 3) seen.add("비교 문장: 반대 방향");
    if (id === 5) seen.add("비교 문장: 준비 실패");
    compareLine(b, `요약 ${id}번 줄`, shown, w);
  }

  const ref = screen.box?.ref === true;
  compare(b, "요약 4번 줄", byId.has(4) ? "있음" : "없음", ref ? "있음" : "없음");
  if (!simple) outOfScope(b);
  return b;
}
