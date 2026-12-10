// 비교 화면의 표 묶음: 단계별 95%·평균 응답 시간 표(R15·R16)·단계별 오류 표(R17)·속도 구간 비교 표(R18).
// 기대 글자는 두 리포트에서 따로 계산한다. 화면 글자는 대상에서 온 그대로 Bundle.bad에 싣는다.
import { W } from "./words.mjs";
import { norm, fmtMs, fmtMeanMs, fmtPct, fmtCount, fmtBoundary, msExactText, hasSample, CAP_MS, CAP_US } from "./format.mjs";
import { bundle, compare } from "./check-head.mjs";
import { classify, cutDirection, pairTexts, FLOOR } from "./change.mjs";
import { stripNo } from "./steps.mjs";
import { stepRows, isSimplePair, errorCells, ruleOf, sharedLimit } from "./compare.mjs";
import { bandTotal, boundaryMs } from "./check-tables.mjs";
import { outOfScope } from "./check-compare-head.mjs";

const NO_CELL = "(칸 없음)";
const NO_NOTE = "(덧말 없음)";
const NO_LINE = "(줄 없음)";
const NO_CROSS = "(없음)";
const NO_VALUE = W.dash;
const SPEED_DASH = W.speedDash;

/** 기대 글자를 norm으로 다듬어 한 칸을 맞댄다. */
function cmp(b, where, shown, expected) {
  compare(b, where, shown, norm(expected));
}

const noteText = (row) =>
  row.presence === "beforeOnly" ? W.cmpDbOnlyBefore : row.presence === "afterOnly" ? W.cmpDbOnlyAfter : NO_NOTE;

function rowBranches(row, seen) {
  if (row.presence === "beforeOnly") seen.add("비교: 한쪽에만 있는 단계(이후에 없음)");
  if (row.presence === "afterOnly") seen.add("비교: 한쪽에만 있는 단계(이전에 없음)");
}

/**
 * 표가 있어야 하는지(want)와 화면에 있는지(table)를 맞댄다. 줄을 맞대러 가도 되면 true.
 * 없어야 하는 자리와 있어야 하는데 없는 자리 모두 칸 1개를 센다.
 */
function presence(b, where, want, table) {
  if (!want) {
    cmp(b, where, table === null ? "절이 없음" : "절이 있음", "절이 없음");
    return false;
  }
  if (table === null) {
    b.cells += 1;
    b.bad.push({ where, shown: "절이 없음", expected: "표가 있음" });
    return false;
  }
  return true;
}

/** 기대한 줄 수와 화면 줄 수를 맞대고, 남는 줄은 줄마다 적는다. */
function rowCount(b, shownRows, wantRows) {
  shownRows.slice(wantRows.length).forEach((x) => {
    b.bad.push({ where: `남는 줄: ${x.name}`, shown: x.name, expected: "(기대한 줄이 아님)" });
  });
  compare(b, "줄 수", String(shownRows.length), String(wantRows.length));
}

// ── 덤벨 표 ──────────────────────────────────────────────────────────────

const DB_CELLS = 7; // 이름·덧말·값·낱말·기준 넘나듦·칸 수·값 칸의 줄 수
// DumbbellTable.tsx: 줄은 칸 셋(이름·그림·값), 값 칸은 div 둘(이전 → 이후 / 낱말). 머리글은 단계·그림·값이고 그림 칸의 글자는 떠 올 때 버린다.
const DB_ROW_CELLS = 3;
const DB_VALUE_DIVS = 2;
const DB_HEADERS = ["", W.cmpDbColValue].join(" | ");

/** 한 쪽의 한 단계 값(ms)과 그 값이 60초 칸인가. 잰 적이 없으면 null. */
function measured(report, step, metric) {
  if (step === null) return null;
  const notSent = step.not_sent ?? 0;
  if (step.count - notSent <= 0) return null;
  const sample = report.sample?.default ?? "all";
  if (sample === "passed" && !hasSample("passed", { count: step.count, errors: step.error_count, notSent })) return null;
  if (metric === "mean") return step.stats ? { ms: step.stats.mean_us / 1000, cut: step.stats.capped } : null;
  if (step.stats) return { ms: step.stats.p95_us / 1000, cut: step.stats.p95_us >= CAP_US };
  return { ms: step.p95_ms, cut: step.p95_ms >= CAP_MS };
}

/** 이전이 상한 밖·이후가 상한 안이면 「기준 안으로」, 반대면 「기준 초과」. 잘린 값은 하한이라 상한 안쪽에 놓인 쪽이 잘렸으면 말하지 않는다. */
function crossExpected(mb, ma, limit) {
  if (limit === null || mb === null || ma === null) return null;
  if (mb.ms > limit && ma.ms <= limit) return ma.cut ? null : W.cmpDbCrossIn;
  if (mb.ms <= limit && ma.ms > limit) return mb.cut ? null : W.cmpDbCrossOver;
  return null;
}

function dbExpected(row, pair, metric, limit) {
  const mb = measured(pair.before.report, row.before, metric);
  const ma = measured(pair.after.report, row.after, metric);
  const both = mb !== null && ma !== null;
  const cut = both && (mb.cut || ma.cut);
  let cls = null;
  if (both) cls = cut ? cutDirection(mb.ms, ma.ms, mb.cut, ma.cut) : classify("lower", mb.ms, ma.ms, FLOOR.ms);

  const text = (m) => (m === null ? NO_VALUE : m.cut ? fmtMeanMs(m.ms, true) : fmtMs(m.ms));
  let before = text(mb);
  let after = text(ma);
  let exact = false;
  if (both && !cut && cls !== "similar" && before === after) {
    before = msExactText(mb.ms);
    after = msExactText(ma.ms);
    exact = true;
  }
  let pct = false;
  if (both && !cut && cls !== "similar" && mb.ms > 0) {
    const n = Math.round((Math.abs(ma.ms - mb.ms) / mb.ms) * 100);
    after += ` ${W.cmpDbPct(ma.ms > mb.ms ? "+" : "−", n)}`;
    pct = true;
  }
  const words = cls === "better" ? W.cmpDbFaster : cls === "worse" ? W.cmpDbSlower : cls === "similar" ? W.cmpDbSimilar : "";
  return {
    value: W.cmpDbValue(before, after),
    words,
    cross: crossExpected(mb, ma, limit),
    exact,
    pct,
    cut: mb?.cut === true || ma?.cut === true,
    missing: mb === null || ma === null,
  };
}

/** R15·R16: metric ∈ "p95"|"mean". 줄은 F11의 순서·이름·덧말, 값 칸·낱말 칸은 두 리포트에서 따로 계산한 글자. */
export function checkCmpDumbbell(screen, pair, metric, seen) {
  const p95 = metric === "p95";
  const b = bundle(p95 ? "단계별 95% 응답 시간 표" : "단계별 평균 응답 시간 표");
  const t = p95 ? screen.db : screen.dbm;
  const rows = stepRows(pair);
  const limit = sharedLimit(pair, metric);
  if (!presence(b, p95 ? W.cmpSecDb : W.cmpSecDbm, rows.length > 0, t)) return b;
  if (t.fragments > 1) seen.add("비교: 이어진 표");
  compare(b, "머리글", t.headers.join(" | "), DB_HEADERS);

  rows.forEach((row, i) => {
    const name = norm(row.name);
    const shown = t.rows[i];
    if (shown === undefined) {
      b.cells += DB_CELLS;
      b.bad.push({ where: `줄 없음: ${name}`, shown: NO_LINE, expected: name });
      return;
    }
    const want = dbExpected(row, pair, metric, limit);
    cmp(b, `${name} 이름`, stripNo(shown.name), name);
    cmp(b, `${name} 덧말`, shown.note ?? NO_NOTE, noteText(row));
    cmp(b, `${name} 값`, shown.value, want.value);
    cmp(b, `${name} 낱말`, shown.words, want.words);
    cmp(b, `${name} 기준 넘나듦`, shown.cross ?? NO_CROSS, want.cross ?? NO_CROSS);
    if (want.cross === W.cmpDbCrossIn && shown.cross === want.cross) seen.add("비교: 기준 안으로");
    if (want.cross === W.cmpDbCrossOver && shown.cross === want.cross) seen.add("비교: 기준 초과");
    compare(b, `${name} 칸 수`, String(shown.cellCount), String(DB_ROW_CELLS));
    compare(b, `${name} 값 칸의 줄 수`, String(shown.valueDivs), String(DB_VALUE_DIVS));
    rowBranches(row, seen);
    if (want.pct) seen.add("비교: 덤벨 백분율");
    if (want.exact) seen.add("비교: 덤벨 정확한 ms");
    if (want.cut) seen.add("비교: 덤벨 60초 칸");
    if (want.missing) seen.add("비교: 덤벨 값 없음");
  });
  rowCount(b, t.rows, rows);
  return b;
}

// ── 오류 표 ──────────────────────────────────────────────────────────────

const CODE_HEADER = /^\d{3}$/u;
const NOTE_PART = /(?<!\d)(\d+) [\d,]+건 → [\d,]+건/gu;
const LOW_CODE = 400;
const MAX_MID_COLS = 5; // ui errorTable.ts ERR_MAX_COLS: 고정 칸(응답 없음·보내지 않음·응답 받은 뒤 실패)과 코드 칸·그 밖의 코드 칸을 합쳐

/** 머리글 한 칸의 종류. */
function columnOf(header) {
  if (CODE_HEADER.test(header)) return { kind: "code", code: Number(header) };
  if (header === norm(W.cmpNoResponse)) return { kind: "none" };
  if (header === norm(W.cmpNotSent)) return { kind: "notSent" };
  if (header === norm(W.cmpErrResidual)) return { kind: "residual" };
  if (header === norm(W.cmpErrOther)) return { kind: "other" };
  return { kind: "unknown" };
}

const errRate = (step) => (step === null || step.count === 0 ? 0 : step.error_count / step.count);

/** 두 칸의 건수 합을 화면 글자로. 두 쪽 다 0이면 「–」, 실행 안 된 쪽도 「–」. */
function countText(row, before, after) {
  if (before + after === 0) return NO_VALUE;
  return W.cmpDbValue(row.before === null ? NO_VALUE : fmtCount(before), row.after === null ? NO_VALUE : fmtCount(after));
}

function cellOf(cells, code) {
  return cells.find((c) => c.code === code) ?? { before: 0, after: 0 };
}

/** 줄의 오류율·변화 칸 기대. */
function errRowExpected(row) {
  const rb = errRate(row.before);
  const ra = errRate(row.after);
  const both = row.before !== null && row.after !== null;
  const cls = classify("lower", rb, ra, FLOOR.error_rate);
  const distinct = both && (cls === "better" || cls === "worse") && rb !== ra;
  const texts = pairTexts("pct", rb, ra, distinct);
  const base = pairTexts("pct", rb, ra, false);
  const glyph = cls === "better" ? `▼ ${W.cmpBetter}` : cls === "worse" ? `▲ ${W.cmpWorse}` : `= ${W.cmpSimilar}`;
  return {
    rate: W.cmpDbValue(row.before === null ? NO_VALUE : texts.b, row.after === null ? NO_VALUE : texts.a),
    change: both ? glyph : W.dash,
    extended: texts.b !== base.b || texts.a !== base.a,
  };
}

/** 표 아래 「그 밖의 코드」 덧글에서 접힌 코드 목록. */
const foldedCodes = (note) => [...note.matchAll(NOTE_PART)].map((m) => Number(m[1]));

/** R17: 간단한 쌍만. 칸 종류는 머리글로 가리고, 건수는 두 리포트의 status_counts·not_sent와 맞댄다. */
export function checkCmpErrors(screen, pair, seen) {
  const b = bundle("단계별 오류 표");
  if (!isSimplePair(pair)) {
    b.cells = 1;
    outOfScope(b);
    return b;
  }
  const rows = stepRows(pair);
  const t = screen.err;
  if (!presence(b, W.cmpSecErr, rows.length > 0, t)) return b;
  const table = t.table;
  if (table.fragments > 1) seen.add("비교: 이어진 표");

  const cellsOf = rows.map((r) => errorCells(r.before, r.after));
  const expected = { codes: new Set(), none: false, notSent: false };
  for (const cells of cellsOf) {
    for (const c of cells) {
      if (c.code === "notSent") expected.notSent = true;
      else if (c.code === 0) expected.none = true;
      else expected.codes.add(c.code);
    }
  }

  // 머리글: 첫 칸·끝 칸, 가운데는 칸 종류
  const headers = table.headers;
  cmp(b, "머리글 첫 칸", headers[0] ?? NO_CELL, W.cmpErrColRate);
  cmp(b, "머리글 끝 칸", headers.length >= 2 ? headers[headers.length - 1] : NO_CELL, W.cmpErrColChange);
  const mid = headers.slice(1, -1).map((h) => ({ header: h, ...columnOf(h) }));
  const has = (kind, code) => mid.some((c) => c.kind === kind && (code === undefined || c.code === code));

  // 접힌 코드: 「그 밖의 코드」 덧글
  const noteIdx = t.notes.findIndex((n) => n.startsWith(norm(W.cmpErrOther)));
  const note = noteIdx < 0 ? null : t.notes[noteIdx];
  const folded = note === null ? [] : foldedCodes(note);
  t.notes.forEach((n, i) => {
    if (i !== noteIdx) b.bad.push({ where: "알 수 없는 덧글", shown: n, expected: "(덧글 없음)" });
  });
  if (has("other") || note !== null) {
    seen.add("비교: 그 밖의 코드 칸");
    const sums = (code) => cellsOf.reduce((n, cells) => ({ b: n.b + cellOf(cells, code).before, a: n.a + cellOf(cells, code).after }), { b: 0, a: 0 });
    const parts = [...folded].sort((x, y) => x - y).map((code) => W.cmpErrOtherPart(code, fmtCount(sums(code).b), fmtCount(sums(code).a)));
    cmp(b, "그 밖의 코드 덧글", note ?? "(덧글 없음)", W.cmpErrOtherNote(parts));
    cmp(b, "그 밖의 코드 칸", has("other") ? "칸 있음" : "칸 없음", note !== null ? "칸 있음" : "칸 없음");
  }
  for (const code of folded) {
    if (!expected.codes.has(code)) b.bad.push({ where: `접힌 코드 ${code}`, shown: String(code), expected: "(오류로 센 코드가 아님)" });
    if (has("code", code)) b.bad.push({ where: `접힌 코드 ${code}`, shown: "칸도 있음", expected: "(접힌 코드는 자기 칸이 없음)" });
  }
  compare(b, "가운데 칸 수", String(mid.length), String(Math.min(mid.length, MAX_MID_COLS)));

  // 코드 덮기: 건수가 있는 400 이상 코드·코드 0·보내지 않음은 칸이 있거나 접힌 코드 목록에 있어야 한다
  for (const code of [...expected.codes].sort((x, y) => x - y)) {
    cmp(b, `코드 ${code} 칸`, has("code", code) || folded.includes(code) ? "칸 있음" : "칸 없음", "칸 있음");
  }
  if (expected.none) cmp(b, `${W.cmpNoResponse} 칸`, has("none") ? "칸 있음" : "칸 없음", "칸 있음");
  if (expected.notSent) cmp(b, `${W.cmpNotSent} 칸`, has("notSent") ? "칸 있음" : "칸 없음", "칸 있음");
  // 읽을 수 없는 칸·찍지 않는 코드의 칸
  const readable = new Set();
  mid.forEach((c, j) => {
    const wrong =
      c.kind === "unknown"
        ? "알 수 없는 머리글"
        : c.kind === "code" && c.code < LOW_CODE
          ? "오류로 세지 않는 코드의 칸"
          : c.kind === "code" && !expected.codes.has(c.code)
            ? "건수가 없는 코드의 칸"
            : c.kind === "none" && !expected.none
              ? "건수가 없는 칸"
              : c.kind === "notSent" && !expected.notSent
                ? "건수가 없는 칸"
                : null;
    if (wrong !== null) {
      b.cells += 1;
      b.bad.push({ where: `머리글 ${c.header}`, shown: c.header, expected: `(${wrong})` });
    } else if (c.kind !== "residual") {
      readable.add(j);
    }
  });

  // 별표(*)는 간단한 쌍에서 생길 까닭이 없다
  compare(b, "별표(*)", String(t.stars), "0");

  rows.forEach((row, i) => {
    const name = norm(row.name);
    const shown = table.rows[i];
    if (shown === undefined) {
      b.cells += 5 + readable.size; // 있는 줄이 세는 칸: 이름·덧말·오류율·읽는 칸마다·변화·칸 수
      b.bad.push({ where: `줄 없음: ${name}`, shown: NO_LINE, expected: name });
      return;
    }
    const want = errRowExpected(row);
    cmp(b, `${name} 이름`, stripNo(shown.name), name);
    cmp(b, `${name} 덧말`, shown.note ?? NO_NOTE, noteText(row));
    cmp(b, `${name} 오류율`, shown.cells[0] ?? NO_CELL, want.rate);
    if (want.extended) seen.add("비교: 오류 표 자릿수 늘림");
    for (const j of readable) {
      const col = mid[j];
      const cells = cellsOf[i];
      let before;
      let after;
      if (col.kind === "code") ({ before, after } = cellOf(cells, col.code));
      else if (col.kind === "none") ({ before, after } = cellOf(cells, 0));
      else if (col.kind === "notSent") ({ before, after } = cellOf(cells, "notSent"));
      else {
        before = folded.reduce((n, code) => n + cellOf(cells, code).before, 0);
        after = folded.reduce((n, code) => n + cellOf(cells, code).after, 0);
      }
      cmp(b, `${name} ${col.header}`, shown.cells[1 + j] ?? NO_CELL, countText(row, before, after));
      seen.add("비교: 오류 표 코드 칸");
    }
    cmp(b, `${name} 변화`, shown.cells[1 + mid.length] ?? NO_CELL, want.change);
    compare(b, `${name} 칸 수`, String(shown.cells.length), String(2 + mid.length));
  });
  rowCount(b, table.rows, rows);
  return b;
}

// ── 속도 구간 비교 표 ─────────────────────────────────────────────────────

/** 구간 칸의 기대(막대 칸 뒤, 실패 칸 앞). 세 구간 표에서 fast가 없는 줄은 합친 칸 + 빈 칸. */
function bandCells(o, threeCols) {
  const tot = bandTotal(o);
  if (tot === 0) return threeCols ? [SPEED_DASH, SPEED_DASH, SPEED_DASH] : [SPEED_DASH, SPEED_DASH];
  const over = fmtPct(o.over / tot);
  if (!threeCols) return [fmtPct(o.within / tot), over];
  if (o.fast === null) return [W.speedWithinMerged(fmtBoundary(boundaryMs(o)), fmtPct(o.within / tot)), "", over];
  return [fmtPct(o.fast / tot), fmtPct(o.within / tot), over];
}

/** R18: 두 리포트에 모두 speed_bands가 있으면 표가 있어야 하고, 하나라도 없으면 절이 없어야 한다. */
export function checkCmpSpeed(screen, pair, seen) {
  const b = bundle("속도 구간 비교 표");
  const sides = [pair.before, pair.after];
  const overall = sides.map((s) => s.report.speed_bands?.overall ?? null);
  const t = screen.speed;
  if (!presence(b, W.cmpSecSpeed, overall.every((o) => o !== null), t)) return b;
  seen.add("비교: 속도 구간 표");
  if (t.table.fragments > 1) seen.add("비교: 이어진 표");

  const [before, after] = overall;
  const same =
    boundaryMs(before) === boundaryMs(after) &&
    before.basis === after.basis &&
    (before.fast === null) === (after.fast === null) &&
    ruleOf(pair.before.report, "latency_rule") === ruleOf(pair.after.report, "latency_rule");
  if (!same) seen.add("비교: 경계가 다른 속도 구간 표");
  const threeCols = before.fast !== null || after.fast !== null;
  const B = fmtBoundary(boundaryMs(before));
  const head = same
    ? threeCols
      ? [W.speedHeadFast, W.speedHeadWithin(B), W.speedHeadOver(B)]
      : [W.speedHeadIn(B), W.speedHeadOver(B)]
    : threeCols
      ? [W.speedHeadFast, W.speedHeadWithinMixed, W.speedHeadOverMixed]
      : [W.speedHeadInMixed, W.speedHeadOverMixed];
  cmp(b, "머리글", t.table.headers.join(" | "), [W.speedColBar, ...head, W.speedColFail].join(" | "));

  const roles = [W.cmpRoleBefore, W.cmpRoleAfter];
  sides.forEach(({ report }, i) => {
    const o = overall[i];
    const shown = t.table.rows[i];
    const band = bandCells(o, threeCols);
    if (shown === undefined) {
      b.cells += band.length + 4;
      b.bad.push({ where: `줄 없음: ${roles[i]}`, shown: NO_LINE, expected: roles[i] });
      return;
    }
    cmp(b, `${roles[i]} 이름`, shown.name, roles[i]);
    cmp(b, `${roles[i]} 경계 글자`, t.own[i] ?? "(없음)", same ? "(없음)" : W.cmpSpeedBoundary(fmtBoundary(boundaryMs(o))));
    compare(b, `${roles[i]} 칸 수`, String(shown.cells.length), String(band.length + 2));
    band.forEach((text, j) => cmp(b, `${roles[i]} 구간 ${j + 1}`, shown.cells[1 + j] ?? NO_CELL, text));
    const { count, errors } = report.summary;
    cmp(b, `${roles[i]} 실패`, shown.cells[1 + band.length] ?? NO_CELL, count === 0 ? SPEED_DASH : fmtPct(errors / count));
  });
  rowCount(b, t.table.rows, roles);
  return b;
}
