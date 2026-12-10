// 브라우저가 화면에서 떠 온 날것(RawScreen)을 검사기가 읽는 Screen으로 바꾼다(spec §3.3). 브라우저를 쓰지 않는 순수 함수.
// 이상한 입력(표 없음·빈 머리·들쭉날쭉한 줄)에서도 던지지 않고, 검사기가 불일치로 적을 모양의 Screen을 낸다.
import { W } from "./words.mjs";
import { norm } from "./format.mjs";

const MAX_SPAN = 256;
const NO_TABLE = "(표가 없음)";
const NO_HEAD = "(머리글이 없음)";
const FRAGMENT_HEAD_DIFFERS = "(조각마다 머리글이 다름)";
const UNKNOWN_LINE = "(알 수 없는 줄)";

const span = (n) => (Number.isInteger(n) && n >= 1 ? Math.min(n, MAX_SPAN) : 1);
const escapeRe = (text) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

const CONTINUED = norm(W.secContinued);
const [REMAINDER_HEAD] = W.remainderLine("\u0001", "").split("\u0001");
const REMAINDER = new RegExp(`^${escapeRe(norm(REMAINDER_HEAD))}\\s*\\d+`, "u");

/** 칸의 글자에서 그 칸 안 작은 글자를 뗀 것. 작은 글자는 칸 끝에 붙으므로 마지막 자리부터 뗀다. */
export function withoutSmall(cell) {
  let text = typeof cell?.text === "string" ? cell.text : "";
  for (const s of [...(cell?.small ?? [])].reverse()) {
    if (typeof s !== "string" || s === "") continue;
    const at = text.lastIndexOf(s);
    if (at >= 0) text = text.slice(0, at) + text.slice(at + s.length);
  }
  return norm(text);
}

/** 머리 줄들을 칸 합침(rowSpan·colSpan)대로 격자에 펴, 화면의 왼쪽 → 오른쪽 열마다 가장 아래 칸의 글자를 낸다. */
export function leafHeaders(head) {
  if (!Array.isArray(head)) return [];
  const grid = head.map(() => []);
  let width = 0;
  head.forEach((cells, r) => {
    let col = 0;
    for (const cell of Array.isArray(cells) ? cells : []) {
      while (grid[r][col] !== undefined) col += 1;
      const cs = span(cell?.colSpan);
      const rs = span(cell?.rowSpan);
      for (let dr = 0; dr < rs && r + dr < head.length; dr += 1) {
        for (let dc = 0; dc < cs; dc += 1) grid[r + dr][col + dc] = cell;
      }
      col += cs;
      width = Math.max(width, col);
    }
  });
  const out = [];
  for (let col = 0; col < width; col += 1) {
    let leaf;
    for (const line of grid) if (line[col] !== undefined) leaf = line[col];
    out.push(leaf === undefined ? "" : withoutSmall(leaf));
  }
  return out;
}

/** 제목에서 앞 번호와 「 (이어짐)」을 뗀 글자. */
export function sectionKey(title) {
  let key = norm(typeof title === "string" ? title : "").replace(/^\d+\.\s*/u, "");
  if (key.endsWith(CONTINUED)) key = key.slice(0, key.length - CONTINUED.length).trim();
  return key;
}

export function bodyRow(cells) {
  const [first, ...rest] = cells;
  const name = norm(first?.nameText ?? "");
  const out = [];
  const smalls = [];
  for (const cell of rest) {
    const extra = span(cell?.colSpan) - 1;
    out.push(withoutSmall(cell), ...Array(extra).fill(""));
    smalls.push((cell?.small ?? []).map(norm).filter((s) => s !== ""), ...Array.from({ length: extra }, () => []));
  }
  return { name, cells: out, smalls };
}

/** 한 조각의 본문: 표 폭 전체를 차지하는 줄은 줄이 아니다(「나머지 … 단계」 꼴이면 remainder, 아니면 버린다). */
function fragmentRows(table, columns) {
  const rows = [];
  let remainder = null;
  let unknown = false;
  for (const cells of Array.isArray(table.body) ? table.body : []) {
    if (!Array.isArray(cells) || cells.length === 0) continue;
    if (cells.length === 1 && columns >= 2 && span(cells[0]?.colSpan) >= columns) {
      const text = norm(cells[0]?.text ?? "");
      if (remainder === null && REMAINDER.test(text)) remainder = text;
      else unknown = true;
      continue;
    }
    rows.push(bodyRow(cells));
  }
  return { rows, remainder, unknown };
}

/**
 * 제목에서 번호·「 (이어짐)」을 뗀 글자가 같은 절들의 본문 줄을 순서대로 잇는다.
 * 머리글은 첫 표의 것, 다른 조각의 머리글이 다르면 `headers` 끝에 불일치 표시를 덧붙인다.
 * 값: { table, lead, notes, remainder }.
 */
export function joinFragments(sections) {
  const groups = new Map();
  for (const sec of Array.isArray(sections) ? sections : []) {
    const key = sectionKey(sec?.title);
    if (!groups.has(key)) groups.set(key, []);
    groups.get(key).push(sec);
  }
  const out = new Map();
  for (const [key, secs] of groups) {
    const rows = [];
    const lead = [];
    const notes = [];
    let remainder = null;
    let reference = null;
    let differs = false;
    let unknown = false;
    let tableless = false;
    for (const sec of secs) {
      lead.push(...(sec?.lead ?? []).map(norm));
      notes.push(...(sec?.notes ?? []).map(norm));
      const table = sec?.table ?? null;
      const leaves = table === null ? null : leafHeaders(table.head);
      if (leaves !== null) {
        if (reference === null) reference = leaves;
        else if (JSON.stringify(leaves) !== JSON.stringify(reference)) differs = true;
        const part = fragmentRows(table, leaves.length);
        rows.push(...part.rows);
        if (part.remainder !== null) {
          if (remainder === null) remainder = part.remainder;
          else unknown = true;
        }
        if (part.unknown) unknown = true;
      } else {
        tableless = true;
      }
    }
    if (tableless && reference !== null) differs = true;
    let headers;
    if (reference === null) headers = [NO_TABLE];
    else if (reference.length === 0) headers = [NO_HEAD];
    else headers = reference.slice(1);
    if (unknown) headers.push(UNKNOWN_LINE);
    if (differs) headers.push(FRAGMENT_HEAD_DIFFERS);
    out.set(key, { table: { headers, rows, fragments: secs.length }, lead, notes, remainder });
  }
  return out;
}

const metaValue = (meta, label) => {
  const found = (Array.isArray(meta) ? meta : []).find((m) => norm(m?.label ?? "") === label);
  return found === undefined ? null : norm(found.value ?? "");
};

const NOTE_MARK = "※";
const KINDS_LEAD = norm(W.setupKindsLead);

const APPENDIX_TITLE = /^부록(?: \d+)?\. 그 밖의 기준 전체(?: \(이어짐\))?$/u;
const REST_LEAD = "외 ";
const ONE_LINE_LEAD = `${norm(W.criteriaTitle)} `;
const CRIT_COLS = 4;

const isCriteria = (table) => typeof table?.cls === "string" && table.cls.split(/\s+/).includes("p-criteria");

/** 기준 표의 본문 줄: 네 칸의 글자 그대로, 모자란 칸은 빈 글자로 채운다(맞대기에서 불일치가 난다). */
function critRows(table) {
  const out = [];
  for (const cells of Array.isArray(table?.body) ? table.body : []) {
    if (!Array.isArray(cells)) continue;
    const t = Array.from({ length: CRIT_COLS }, (_, i) => withoutSmall(cells[i]));
    out.push({ name: t[0], target: t[1], actual: t[2], judgement: t[3] });
  }
  return out;
}

/** 「종합 결과」 절들의 그 밖의 기준 표·풀이 줄. */
function liftOthers(sections) {
  const rows = [];
  let rest = null;
  let oneLine = null;
  for (const sec of sections) {
    if (sectionKey(sec?.title) !== W.secOverview) continue;
    const table = sec?.table ?? null;
    if (isCriteria(table)) rows.push(...critRows(table));
    if (rest === null) rest = (sec?.notes ?? []).map(norm).find((n) => n.startsWith(REST_LEAD)) ?? null;
    if (oneLine === null) {
      oneLine = [...(sec?.lead ?? []), ...(sec?.notes ?? [])].map(norm).find((n) => n.startsWith(ONE_LINE_LEAD)) ?? null;
    }
  }
  return { rows, rest, oneLine };
}

/** 「부록. 그 밖의 기준 전체」 절들(이어진 조각 포함)의 기준 표 줄을 잇는다. 없으면 null. */
function liftAppendix(sections) {
  const rows = [];
  let fragments = 0;
  for (const sec of sections) {
    if (!APPENDIX_TITLE.test(norm(typeof sec?.title === "string" ? sec.title : ""))) continue;
    fragments += 1;
    if (isCriteria(sec?.table)) rows.push(...critRows(sec.table));
  }
  return fragments === 0 ? null : { rows, fragments };
}

/** 날것 → Screen. 없는 절은 null. */
export function toScreen(raw) {
  const sections = Array.isArray(raw?.sections) ? raw.sections : [];
  const joined = joinFragments(sections);
  const tableOf = (title) => joined.get(title)?.table ?? null;
  const steps = joined.get(W.secSteps);
  const setup = joined.get(W.secSetup);
  const card = (k) => ({
    label: norm(k?.label ?? ""),
    value: norm(k?.value ?? ""),
    unit: norm(k?.unit ?? ""),
    explain: norm(k?.explain ?? ""),
    target: norm(k?.target ?? ""),
  });
  return {
    ident: metaValue(raw?.meta, norm(W.metaIdent)),
    basisOther: metaValue(raw?.meta, norm(W.metaBasisOther)),
    vbox: raw?.vbox ? { big: norm(raw.vbox.big ?? ""), sub: norm(raw.vbox.sub ?? "") } : null,
    kpis: (Array.isArray(raw?.kpis) ? raw.kpis : []).map(card),
    steps: tableOf(W.secSteps),
    stats: tableOf(W.secStats),
    speed: tableOf(W.secSpeed),
    setup: tableOf(W.secSetup),
    summary: (Array.isArray(raw?.summary) ? raw.summary : []).map((l) => norm(l ?? "")),
    others: liftOthers(sections),
    appendix: liftAppendix(sections),
    foldNotes: (steps?.notes ?? []).filter((n) => n.startsWith(NOTE_MARK)),
    remainder: steps?.remainder ?? null,
    setupLead: setup?.lead[0] ?? null,
    setupKinds: setup?.notes.find((n) => n.startsWith(KINDS_LEAD)) ?? null,
  };
}
