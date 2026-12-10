// 표 묶음: 단계별 결과 표(R16·R20)·응답 시간 통계 표(R17)·준비 스텝 표(R18)·응답 속도 구간 표(R19).
// 화면에서 읽은 글자와 기대 글자는 대상에서 온 글자 그대로 Bundle.bad에 싣는다(자르기·이스케이프는 보고서 쪽).
// 기대 글자는 한 곳(cmp)에서 norm()을 거쳐 화면 글자(이미 norm을 거친 것)와 맞댄다.
import { W, ERROR_KIND_LABELS } from "./words.mjs";
import { norm, fmtCount, fmtPct, fmtMs, statCell, setupMs, fmtBoundary, hasSample, pctPair } from "./format.mjs";
import { stepLimit, notePair } from "./criteria.mjs";
import { pairRows } from "./steps.mjs";
import { bundle, compare } from "./check-head.mjs";

/** 기대 글자를 norm으로 다듬어 한 칸을 맞댄다. */
function cmp(b, where, shown, expected) {
  compare(b, where, shown, norm(expected));
}

const NO_CELL = "(칸 없음)";
const cellAt = (row, i) => (i >= 0 && row.cells[i] !== undefined ? row.cells[i] : NO_CELL);

/** 표가 있어야 하는데 화면에 없다: 칸 1개, 어긋남 1줄. */
function sectionMissing(b, where) {
  b.cells = 1;
  b.bad.push({ where, shown: "절이 없음", expected: "표가 있음" });
  return b;
}

/** 절이 없어야 하는 자리: 칸 1개. */
function sectionAbsent(b, where, present) {
  cmp(b, where, present ? "절이 있음" : "절이 없음", "절이 없음");
  return b;
}

/** 템플릿 함수에서 정규식을 만든다. 칸마다 patterns의 한 조각이 들어간다. */
function tpl(fn, patterns) {
  const text = fn(...patterns.map((_, i) => `\u0001${i}\u0001`));
  const esc = text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  return new RegExp(`^${esc.replace(/\u0001(\d)\u0001/g, (_, i) => `(${patterns[Number(i)]})`)}$`, "u");
}

/** 템플릿 함수의 칸 앞·뒤 고정 글자(칸 하나짜리 함수만). */
function splitTpl(fn) {
  const [head, tail] = fn("\u0001").split("\u0001");
  return { head, tail };
}

function reportStepsById(report) {
  const m = new Map();
  for (const s of report.steps) if (!m.has(s.step_id)) m.set(s.step_id, s);
  return m;
}

const refName = (refs, id) => refs.find((r) => r.id === id)?.name ?? id;

const stepCounts = (s) => ({ count: s.count, errors: s.error_count, notSent: s.not_sent ?? 0 });

/** 표의 줄을 단계와 짝짓는다. total이 이름이면 그 이름의 마지막 줄을 합계 줄로 떼어 낸다. */
function pairTable(rows, refs, ids, total) {
  let totalRow = null;
  let body = rows;
  if (total !== null) {
    const at = rows.findLastIndex((r) => norm(r.name) === total);
    if (at >= 0) {
      totalRow = rows[at];
      body = rows.filter((_, i) => i !== at);
    }
  }
  const { pairs, unpaired } = pairRows(body, refs, ids);
  return { body, totalRow, pairs, unpaired };
}

/** 짝이 없는 단계·줄을 어긋난 칸으로 적는다. */
function noteMissingAndExtra(b, { body, pairs, unpaired }, ids, refs, requireAll) {
  if (requireAll) {
    const paired = new Set(pairs.map((p) => p.id));
    for (const id of ids) {
      if (!paired.has(id)) b.bad.push({ where: `줄이 없음: ${refName(refs, id)}`, shown: "(줄 없음)", expected: "줄이 있음" });
    }
  }
  for (const i of unpaired) {
    b.bad.push({ where: `남는 줄: ${norm(body[i].name)}`, shown: body[i].name, expected: "(줄이 없어야 함)" });
  }
}

/** 머리글이 기대와 다르면 한 줄 불일치(칸은 위치로 맞댈 수 없다). 다르면 true. */
function headersDiffer(b, t, expected) {
  if (t.headers.length === expected.length && t.headers.every((h, i) => h === expected[i])) return false;
  b.cells += 1;
  b.bad.push({ where: "머리글이 다름", shown: t.headers.join(" | "), expected: expected.join(" | ") });
  return true;
}

/** 줄의 칸 수가 머리글 수와 다르면 한 줄 불일치(칸은 비교하지 않는다). 다르면 true. */
function widthDiffers(b, t, row) {
  if (row.cells.length === t.headers.length) return false;
  b.cells += 1;
  b.bad.push({ where: `칸 수가 다름: ${norm(row.name)}`, shown: String(row.cells.length), expected: String(t.headers.length) });
  return true;
}

function noteTimeBranch(text, seen) {
  if (text === W.msUnderOne) seen.add("1ms 미만");
  if (text === W.capSec) seen.add("60초 이상");
  if (text === W.secUnit("59.9")) seen.add("59.9초");
}

/* ───────────── 단계별 결과 표 ───────────── */

const CODE_LABEL = /^\d{3}$/;
const FOLD_SEP = " · ";

/** 머리글 라벨로 칸 종류를 가른다. 접힌 칸은 각주에서 코드 목록을 읽는다(없으면 codes = null). */
function columnsOf(headers, foldNotes, b, standard) {
  const partRe = tpl(W.foldPart, ["\\d+", "[\\d,]+"]);
  // 각주의 「코드 N건」 조각: 접힌 칸과 코드가 둘 이상인 2xx·3xx 칸이 같은 꼴로 단다. 각주가 없으면 null.
  const noteParts = (label) => {
    const { head } = splitTpl((x) => W.foldNote(label, x));
    const note = foldNotes.find((n) => n.startsWith(head));
    if (note === undefined) return null;
    const parts = [];
    for (const part of note.slice(head.length).split(FOLD_SEP)) {
      const m = partRe.exec(part);
      if (m === null) b.bad.push({ where: `각주 꼴: ${label}`, shown: part, expected: W.foldPart("코드", "건수") });
      else parts.push({ code: Number(m[1]), shown: m[2] });
    }
    return parts;
  };
  return headers.map((label, index) => {
    if (label === W.colCount) return { index, label, kind: "count" };
    if (label === W.colP95) return { index, label, kind: "p95" };
    if (label === W.colStatus) return { index, label, kind: "status" };
    if (label === W.class2xx) return { index, label, kind: "class", from: 200, to: 299, noteParts: noteParts(label) };
    if (label === W.class3xx) return { index, label, kind: "class", from: 300, to: 399, noteParts: noteParts(label) };
    if (label === W.colNone) return { index, label, kind: "none" };
    if (label === W.colNotSent) return { index, label, kind: "notSent" };
    if (label === W.colResidual) return { index, label, kind: "residual" };
    if (CODE_LABEL.test(label)) return { index, label, kind: "code", code: Number(label) };
    if (![W.folded4xx, W.folded5xx, W.foldedOther].includes(label)) {
      b.cells += 1;
      b.bad.push({ where: `모르는 칸: ${label}`, shown: label, expected: "알려진 머리글" });
      return { index, label, kind: "unknown" };
    }
    const parts = noteParts(label);
    if (parts === null) {
      // 표준판은 각주를 늘 그린다. 줄인 요약판만 각주 없이 접힌 칸을 둘 수 있다(R16).
      if (standard) {
        b.cells += 1;
        b.bad.push({ where: `각주가 없음: ${label}`, shown: "(각주 없음)", expected: W.foldNote(label, "…") });
      }
      return { index, label, kind: "folded", codes: null };
    }
    return { index, label, kind: "folded", codes: parts.map((p) => p.code), noteParts: parts };
  });
}

const codeCounts = (s) =>
  new Map(
    Object.entries(s.status_counts ?? {})
      .filter(([k, v]) => /^\d+$/.test(k) && v > 0)
      .map(([k, v]) => [Number(k), v]),
  );

function columnSum(col, s, counts) {
  switch (col.kind) {
    case "code":
      return counts.get(col.code) ?? 0;
    case "class": {
      let n = 0;
      for (const [code, v] of counts) if (code >= col.from && code <= col.to) n += v;
      return n;
    }
    case "none":
      return counts.get(0) ?? 0;
    case "notSent":
      return s.not_sent ?? 0;
    default: {
      let n = 0;
      for (const code of col.codes) n += counts.get(code) ?? 0;
      return n;
    }
  }
}

const columnTakes = (col, code) =>
  (col.kind === "code" && col.code === code) ||
  (col.kind === "class" && code >= col.from && code <= col.to) ||
  (col.kind === "none" && code === 0) ||
  (col.kind === "folded" && col.codes !== null && col.codes.includes(code));

/** 요약판의 「나머지 N개 단계」 줄. 몇 개가 가려졌는지 N을 맞댄다. */
function checkRemainder(b, screen, expectedN, seen) {
  const shown = screen.remainder === null || screen.remainder === undefined ? null : norm(screen.remainder);
  if (expectedN <= 0) {
    cmp(b, "나머지 줄", shown === null ? "줄 없음" : shown, "줄 없음");
    return;
  }
  seen.add("요약판 나머지 줄");
  const { head, tail } = splitTpl((x) => W.remainderLine(expectedN, x));
  const allOk = norm(W.remainderAllOk(expectedN));
  const ok =
    shown !== null &&
    (shown === allOk || (shown.startsWith(head) && shown.endsWith(tail) && shown.length > head.length + tail.length));
  b.cells += 1;
  if (!ok) b.bad.push({ where: "나머지 줄", shown: shown === null ? "(줄 없음)" : shown, expected: allOk });
}

export function checkStepTable(screen, report, steps, kind, seen) {
  const b = bundle("단계별 결과 표");
  const t = screen.steps;
  if (t === null || t === undefined) return sectionMissing(b, "단계별 결과 표");
  if (t.fragments > 1) seen.add("이어진 표");
  const standard = kind === "standard";
  const sample = report.sample?.default ?? "all";
  const byId = reportStepsById(report);
  const ids = [...byId.keys()];
  const table = pairTable(t.rows, steps.main, ids, null);
  const cols = columnsOf(t.headers, screen.foldNotes ?? [], b, standard);
  const countCol = cols.find((c) => c.kind === "count");
  const p95Col = cols.find((c) => c.kind === "p95");
  const statusCol = cols.find((c) => c.kind === "status");
  for (const [col, label] of [[countCol, W.colCount], [p95Col, W.colP95], [statusCol, W.colStatus]]) {
    if (col === undefined) {
      b.cells += 1;
      b.bad.push({ where: `머리글 ${label}`, shown: "(없음)", expected: label });
    }
  }
  const codeCols = cols.filter((c) => ["code", "class", "none", "notSent", "folded"].includes(c.kind));
  const errPrefix = splitTpl(W.errorSmall).head;

  for (const { row: at, id } of table.pairs) {
    const row = table.body[at];
    const name = norm(row.name);
    const s = byId.get(id);
    if (widthDiffers(b, t, row)) continue;
    const zero = s === undefined;
    const c = zero ? { count: 0, error_count: 0, status_counts: {}, not_sent: 0, p95_ms: 0 } : s;
    if (!zero) seen.add("단계별 결과 줄");
    if (countCol) cmp(b, `${name} ${W.colCount}`, cellAt(row, countCol.index), fmtCount(c.count));
    if (p95Col) {
      const sampled = !zero && hasSample(sample, stepCounts(c));
      const want = sampled ? fmtMs(c.p95_ms) : W.dash;
      if (!zero && !sampled) seen.add("표본 없는 95% 칸");
      noteTimeBranch(want, seen);
      cmp(b, `${name} ${W.colP95}`, cellAt(row, p95Col.index), want);
    }
    const counts = codeCounts(c);
    for (const col of codeCols) {
      if (col.kind === "folded" && col.codes === null) continue;
      const n = columnSum(col, c, counts);
      if (!zero) {
        if (col.kind === "folded") seen.add("접힌 코드 칸");
        if (col.kind === "notSent") seen.add("보내지 않음 칸");
        if (col.kind === "none") seen.add("응답 없음 칸");
      }
      cmp(b, `${name} ${col.label}`, cellAt(row, col.index), n > 0 ? fmtCount(n) : W.dash);
    }
    if (statusCol) {
      const smalls = (row.smalls[statusCol.index] ?? []).filter((x) => x.startsWith(errPrefix));
      if (c.error_count > 0) {
        const pct = fmtPct(c.count > 0 ? c.error_count / c.count : 0);
        if (pct === W.pctUnderTenth) seen.add("0.1% 미만");
        const shown = smalls.length === 0 ? "(없음)" : smalls.join(" / ");
        cmp(b, `${name} 오류 비율`, shown, W.errorSmall(pct));
      } else if (smalls.length > 0) {
        b.bad.push({ where: `${name} 오류 비율`, shown: smalls.join(" / "), expected: "(없음)" });
      }
    }
  }

  noteMissingAndExtra(b, table, ids, steps.main, standard);
  b.cells += 1; // 줄 수
  if (!standard && table.body.length === 0) b.bad.push({ where: "보이는 줄이 없음", shown: "(줄 없음)", expected: "1줄 이상" });

  const totals = new Map();
  for (const s of byId.values()) for (const [code, n] of codeCounts(s)) totals.set(code, (totals.get(code) ?? 0) + n);
  for (const col of cols) {
    for (const p of col.noteParts ?? []) cmp(b, `각주 ${col.label} ${p.code}`, p.shown, fmtCount(totals.get(p.code) ?? 0));
  }

  if (standard) {
    b.cells += 1; // 코드 덮기
    for (const code of [...totals.keys()].sort((x, y) => x - y)) {
      if (!codeCols.some((col) => columnTakes(col, code))) {
        b.bad.push({ where: `코드 칸이 없음: ${code}`, shown: "(칸 없음)", expected: `${code} 칸` });
      }
    }
  } else {
    const hidden = steps.main.length + ids.filter((id) => !steps.main.some((r) => r.id === id)).length - t.rows.length;
    checkRemainder(b, screen, hidden, seen);
  }
  return b;
}

/* ───────────── 응답 시간 통계 표 ───────────── */

function statCells(st) {
  return [
    statCell(st.min_us, "floor"),
    statCell(st.mean_us, "round"),
    statCell(st.p50_us, "floor"),
    statCell(st.p90_us, "floor"),
    statCell(st.p95_us, "floor"),
    statCell(st.p99_us, "floor"),
    statCell(st.max_us, "floor"),
    statCell(st.stdev_us, "round"),
  ];
}

export function checkStatsTable(screen, report, steps, kind, seen) {
  const b = bundle("응답 시간 통계 표");
  const t = screen.stats;
  const sample = report.sample?.default ?? "all";
  const byId = reportStepsById(report);
  const ids = [...byId.keys()];
  const valued = (s) => s.stats !== undefined && s.stats !== null && hasSample(sample, stepCounts(s));
  const sum = report.summary;
  const totalValued =
    sum.stats !== undefined &&
    sum.stats !== null &&
    hasSample(sample, {
      count: sum.count,
      errors: sum.errors,
      notSent: report.steps.reduce((a, s) => a + (s.not_sent ?? 0), 0),
    });
  const anyValue = totalValued || [...byId.values()].some(valued);
  if (!anyValue) return sectionAbsent(b, "응답 시간 통계 표", t !== null && t !== undefined);
  if (t === null || t === undefined) return sectionMissing(b, "응답 시간 통계 표");
  if (t.fragments > 1) seen.add("이어진 표");

  const dashes = () => Array(8).fill(W.dash);
  if (headersDiffer(b, t, W.statsCols.slice(1))) return b;
  const compareRow = (name, row, want, sampleless) => {
    if (widthDiffers(b, t, row)) return;
    if (sampleless) seen.add("표본 없는 통계 줄");
    want.forEach((raw, j) => {
      const text = norm(raw);
      if (text === norm(W.statCapped)) seen.add("통계 60초 칸");
      if (text.endsWith("µs")) seen.add("µs 칸");
      cmp(b, `${name} ${W.statsCols[j + 1]}`, cellAt(row, j), text);
    });
  };

  const table = pairTable(t.rows, steps.main, ids, W.statsTotal);
  for (const { row: at, id } of table.pairs) {
    const row = table.body[at];
    const s = byId.get(id);
    if (s === undefined) compareRow(norm(row.name), row, dashes(), false);
    else if (valued(s)) compareRow(norm(row.name), row, statCells(s.stats), false);
    else compareRow(norm(row.name), row, dashes(), true);
  }
  if (table.totalRow === null) {
    b.bad.push({ where: `줄이 없음: ${W.statsTotal}`, shown: "(줄 없음)", expected: "줄이 있음" });
  } else {
    compareRow(W.statsTotal, table.totalRow, totalValued ? statCells(sum.stats) : dashes(), false);
  }
  noteMissingAndExtra(b, table, ids, steps.main, true);
  b.cells += 1; // 줄 수
  return b;
}

/* ───────────── 준비 스텝 표 ───────────── */

const SETUP_VARIANTS = [
  {
    prefix: W.setupClosedPrefix,
    unit: W.setupClosedUnit,
    ga: W.setupClosedGa,
    eun: W.setupClosedEun,
    failedSentence: W.setupClosedFailedSentence,
    tail: W.setupClosedTail,
  },
  {
    prefix: W.setupOpenPrefix,
    unit: W.setupOpenUnit,
    ga: W.setupOpenGa,
    eun: W.setupOpenEun,
    failedSentence: W.setupOpenFailedSentence,
    tail: W.setupOpenTail,
  },
];

/** 머리 문장. 실패·끊김이 0이면 마친 수만 찍힌다. */
function leadText(v, s) {
  const n = (x) => `${fmtCount(x)}${v.unit}`;
  let text = v.prefix;
  if (s.failed === 0 && s.interrupted === 0) {
    text += `${n(s.ok)}${v.ga}${W.setupDoneAll}`;
  } else {
    text += `${n(s.ok + s.failed + s.interrupted)}${W.setupOf}${n(s.ok)}`;
    if (s.failed > 0) {
      text += `${v.ga}${W.setupDoneThenFail}${n(s.failed)}${v.ga} ${W.setupFailedWord}${W.setupFailedEnd}${v.failedSentence}`;
    } else {
      text += `${v.ga}${W.setupDone}`;
    }
    if (s.interrupted > 0) text += `${n(s.interrupted)}${v.eun}${W.setupInterrupted}`;
  }
  return norm(text + v.tail);
}

const NUMBER = /\d[\d,]*/g;
const skeleton = (text) => text.replace(NUMBER, "#");

/** 열린 모델이면 「슬롯」 문장. UI(`buildPrintDoc.ts` → `deriveLoadMode`, `loadModel.ts`)와 같은 순서로 `report.run.profile`에서 가른다. */
function isOpenLoop(report) {
  const p = report.run?.profile;
  if (p === null || typeof p !== "object") return false;
  if (p.stair) return true;
  if (p.steady) return p.steady.target != null || p.target_rps != null;
  if (p.vu_stages && p.vu_stages.length > 0) return false;
  if (p.stages && p.stages.length > 0) return true;
  return p.target_rps != null;
}

function checkLead(b, screen, setup, open) {
  const want = [leadText(SETUP_VARIANTS[open ? 1 : 0], setup)];
  const shown = screen.setupLead === null || screen.setupLead === undefined ? null : norm(screen.setupLead);
  if (shown === null) {
    b.cells += 1;
    b.bad.push({ where: "준비 스텝 머리 문장", shown: "(문장 없음)", expected: want[0] });
    return;
  }
  const same = want.find((w) => skeleton(w) === skeleton(shown));
  if (same === undefined) {
    b.cells += 1;
    b.bad.push({ where: "준비 스텝 머리 문장", shown, expected: want[0] });
    return;
  }
  const wantNums = same.match(NUMBER);
  const shownNums = shown.match(NUMBER);
  wantNums.forEach((num, i) => compare(b, `준비 스텝 머리 문장의 수 ${i + 1}`, shownNums[i], num));
}

const OTHER_OS = /^other_os_([1-9][0-9]{0,4})$/;

function kindLabel(kind) {
  if (Object.hasOwn(ERROR_KIND_LABELS, kind)) return ERROR_KIND_LABELS[kind];
  const m = OTHER_OS.exec(kind);
  return m === null ? kind : W.otherOs(m[1]);
}

function checkKinds(b, screen, setup) {
  const total = new Map();
  for (const st of setup.steps) {
    for (const [kind, n] of Object.entries(st.failure_kinds ?? {})) if (n > 0) total.set(kind, (total.get(kind) ?? 0) + n);
  }
  const shown = screen.setupKinds === null || screen.setupKinds === undefined ? null : norm(screen.setupKinds);
  if (total.size === 0) {
    cmp(b, "실패 종류 줄", shown === null ? "줄 없음" : shown, "줄 없음");
    return;
  }
  const want = new Map();
  for (const [kind, n] of total) want.set(kindLabel(kind), fmtCount(n));
  if (shown === null || !shown.startsWith(W.setupKindsLead)) {
    b.cells += 1;
    b.bad.push({
      where: "실패 종류 줄",
      shown: shown === null ? "(줄 없음)" : shown,
      expected: `${W.setupKindsLead}${[...want].map(([l, n]) => W.setupKindCount(l, n)).join(W.setupKindsSep)}`,
    });
    return;
  }
  const partRe = tpl(W.setupKindCount, [".+?", "[\\d,]+"]);
  const got = new Map();
  for (const part of shown.slice(W.setupKindsLead.length).split(W.setupKindsSep)) {
    const m = partRe.exec(part);
    if (m === null) b.bad.push({ where: "실패 종류 꼴", shown: part, expected: W.setupKindCount("종류", "건수") });
    else got.set(m[1], m[2]);
  }
  for (const [label, n] of want) cmp(b, `실패 종류: ${label}`, got.get(label) ?? "(없음)", n);
  for (const label of got.keys()) {
    if (!want.has(label)) b.bad.push({ where: `남는 실패 종류: ${label}`, shown: got.get(label), expected: "(없어야 함)" });
  }
}

const codeOrder = (a, b) => {
  const na = Number(a);
  const nb = Number(b);
  if (Number.isFinite(na) && Number.isFinite(nb) && na !== nb) return na - nb;
  return a < b ? -1 : a > b ? 1 : 0;
};

export function checkSetupTable(screen, report, steps, kind, seen) {
  const b = bundle("준비 스텝 표");
  const t = screen.setup;
  const setup = report.setup;
  if (setup === undefined || setup === null) {
    const present = [screen.setup, screen.setupLead, screen.setupKinds].some((x) => x !== null && x !== undefined);
    return sectionAbsent(b, "준비 스텝 표", present);
  }
  if (t === null || t === undefined) return sectionMissing(b, "준비 스텝 표");
  seen.add("준비 스텝 표");
  if (t.fragments > 1) seen.add("이어진 표");

  const wantHeaders = [W.setupColCount, W.setupColErrors, W.setupColP50, W.setupColP95, W.setupColMax, W.setupColCodes];
  if (headersDiffer(b, t, wantHeaders)) return b;
  checkLead(b, screen, setup, isOpenLoop(report));
  checkKinds(b, screen, setup);

  const ids = setup.steps.map((s) => s.step_id);
  const byId = new Map(setup.steps.map((s) => [s.step_id, s]));
  const table = pairTable(t.rows, steps.setup, ids, null);
  for (const { row: at, id } of table.pairs) {
    const row = table.body[at];
    const name = norm(row.name);
    const st = byId.get(id);
    if (st === undefined) {
      b.bad.push({ where: `남는 줄: ${name}`, shown: row.name, expected: "(리포트의 준비 스텝에 없음)" });
      continue;
    }
    if (widthDiffers(b, t, row)) continue;
    const measured = st.count > 0;
    const codes = Object.entries(st.status_counts ?? {})
      .sort(([x], [y]) => codeOrder(x, y))
      .map(([code, n]) => W.setupCodeCount(code === "0" ? W.colNone : code, fmtCount(n)))
      .join(W.setupCodeSep);
    const want = [
      ["요청 수", fmtCount(st.count)],
      ["오류", fmtCount(st.errors)],
      ["p50", setupMs(measured ? st.p50_ms : null)],
      ["p95", setupMs(measured ? st.p95_ms : null)],
      ["최대", setupMs(measured ? st.max_ms : null)],
      ["코드별 건수", codes],
    ];
    want.forEach(([label, text], j) => cmp(b, `${name} ${label}`, cellAt(row, j), text));
  }
  noteMissingAndExtra(b, table, ids, steps.setup, true);
  b.cells += 1; // 줄 수
  return b;
}

/* ───────────── 응답 속도 구간 표 ───────────── */

const GLYPH = /^[▲✕]\s*/u;
const bandTotal = (r) => (r.fast ?? 0) + r.within + r.over;
const boundaryMs = (r) => (r.slow_us !== undefined && r.slow_us !== null ? r.slow_us / 1000 : r.slow_ms);
/** 판정 기준이 걸린 속도 구간의 허용 몫(화면 코드의 값과 따로 적었다). */
const ALLOWED = { p95: 0.05, p99: 0.01, p50: 0.5 };

/** 판정 쌍으로 맞댄 칸의 기대 글자: 실측 글자에 꼬리 표시면 `*`. 쌍의 갈래도 센다. */
function pairCell(pair, seen) {
  seen.add("속도 구간 판정 쌍 칸");
  notePair(pair, 1, {}, seen);
  return pair.tiny ? `${pair.actual}*` : pair.actual;
}

/** 초과 칸의 기대 글자. 기준 없는 구간 기준(default)은 일반 백분율 글자. */
function overWant(r, tot, seen) {
  const allowed = Object.hasOwn(ALLOWED, r.basis) ? ALLOWED[r.basis] : null;
  const frac = r.over / tot;
  return allowed === null ? fmtPct(frac) : pairCell(pctPair(frac, allowed, 1), seen);
}

/** 실패 칸의 기대 글자. limit이 null이면 일반 백분율 글자. */
function failWant(rate, limit, seen) {
  return limit === null ? fmtPct(rate) : pairCell(pctPair(rate, limit, 1), seen);
}

export function checkSpeedTable(screen, report, steps, kind, seen, criteria = null) {
  const b = bundle("응답 속도 구간 표");
  const t = screen.speed;
  const bands = report.speed_bands;
  if (bands === undefined || bands === null) return sectionAbsent(b, "응답 속도 구간 표", t !== null && t !== undefined);
  if (t === null || t === undefined) return sectionMissing(b, "응답 속도 구간 표");
  if (t.fragments > 1) seen.add("이어진 표");

  const byId = reportStepsById(report);
  const ids = [...byId.keys()];
  const stepBands = new Map(bands.steps.map((s) => [s.step_id, s]));
  const twoBand = bands.overall.fast == null && bands.steps.every((s) => s.fast == null);
  if (twoBand) seen.add("두 구간 표");
  const base = t.headers.indexOf(W.speedColBar);
  const failHeader = t.headers[t.headers.length - 1];
  if (failHeader !== W.speedColFail) {
    b.cells += 1;
    b.bad.push({ where: `머리글 ${W.speedColFail}`, shown: failHeader ?? "(없음)", expected: W.speedColFail });
  }
  if (base < 0) {
    b.cells += 1;
    b.bad.push({ where: `머리글 ${W.speedColBar}`, shown: "(없음)", expected: W.speedColBar });
  }
  const bandsReadable = base >= 0;

  const uniform = bands.steps.every((s) => boundaryMs(s) === boundaryMs(bands.overall));
  if (bandsReadable && uniform) {
    const B = fmtBoundary(boundaryMs(bands.overall));
    const at = base + (twoBand ? 1 : 2);
    cmp(b, "머리글 경계(이내 칸)", t.headers[at] ?? NO_CELL, twoBand ? W.speedHeadIn(B) : W.speedHeadWithin(B));
    cmp(b, "머리글 경계(초과 칸)", t.headers[at + 1] ?? NO_CELL, W.speedHeadOver(B));
  }

  const labels = twoBand ? ["이내 구간", "초과 구간"] : ["빠른 구간", "중간 구간", "초과 구간"];
  const strip = (text) => (text === NO_CELL ? text : text.replace(GLYPH, ""));
  const compareRow = (name, row, want) => {
    if (widthDiffers(b, t, row)) return;
    if (bandsReadable) {
      labels.forEach((label, j) => {
        if (want.bands[j] === W.pctUnderTenth) seen.add("0.1% 미만");
        cmp(b, `${name} ${label}`, strip(cellAt(row, base + 1 + j)), want.bands[j]);
      });
    }
    if (want.fail === W.pctUnderTenth) seen.add("0.1% 미만");
    cmp(b, `${name} ${W.speedColFail}`, strip(cellAt(row, row.cells.length - 1)), want.fail);
  };
  const dashes = { bands: Array(labels.length).fill(W.speedDash), fail: W.speedDash };
  const rowWant = (r) => {
    const tot = bandTotal(r);
    if (tot === 0) return dashes.bands;
    const over = overWant(r, tot, seen);
    if (twoBand) return [fmtPct(r.within / tot), over];
    if (r.fast == null) {
      seen.add("합친 구간 칸");
      return [W.speedWithinMerged(fmtBoundary(boundaryMs(r)), fmtPct(r.within / tot)), "", over];
    }
    return [fmtPct(r.fast / tot), fmtPct(r.within / tot), over];
  };

  const table = pairTable(t.rows, steps.main, ids, W.speedTotal);
  for (const { row: at, id } of table.pairs) {
    const row = table.body[at];
    const name = norm(row.name);
    const s = byId.get(id);
    if (s === undefined) {
      compareRow(name, row, dashes);
      continue;
    }
    const sb = stepBands.get(id);
    if (bandsReadable && (sb === undefined || bandTotal(sb) === 0)) seen.add("빈 속도 구간 줄");
    compareRow(name, row, {
      bands: sb === undefined ? dashes.bands : rowWant(sb),
      fail: failWant(s.count > 0 ? s.error_count / s.count : 0, stepLimit(criteria, id, "error_rate"), seen),
    });
  }
  if (table.totalRow === null) {
    b.bad.push({ where: `줄이 없음: ${W.speedTotal}`, shown: "(줄 없음)", expected: "줄이 있음" });
  } else {
    const { count, errors } = report.summary;
    compareRow(W.speedTotal, table.totalRow, {
      bands: rowWant(bands.overall),
      fail: count === 0 ? W.speedDash : failWant(errors / count, criteria?.max_error_rate ?? null, seen),
    });
  }
  noteMissingAndExtra(b, table, ids, steps.main, true);
  b.cells += 1; // 줄 수
  return b;
}
