// 비교 인쇄 화면의 날것(extract.mjs의 liftRawScreen)을 CompareScreen으로 바꾼다. 브라우저를 쓰지 않는 순수 함수.
// 이상한 입력에서도 던지지 않고 빈 구조를 낸다.
import { W } from "./words.mjs";
import { norm } from "./format.mjs";
import { joinFragments, sectionKey, withoutSmall, bodyRow } from "./dom.mjs";

const ULID_SIX = /^[0-9A-HJKMNP-TV-Z]{6}$/u;

const arr = (v) => (Array.isArray(v) ? v : []);
const str = (v) => norm(typeof v === "string" ? v : "");
const strOrNull = (v) => (typeof v === "string" ? norm(v) : null);

/** 상자 글자의 마지막 `#` 바로 뒤 여섯 글자(라벨에 `#`이 들 수 있다). ULID 글자가 아니면 null. */
function shortIdOf(text) {
  const t = str(text);
  const at = t.lastIndexOf("#");
  if (at < 0) return null;
  const six = t.slice(at + 1, at + 7);
  return ULID_SIX.test(six) ? `#${six}` : null;
}

/** 절 제목이 key인 날것 절들의 본문 줄(칸 하나가 표 폭 전체인 줄은 뺀다)에 rowFn을 적용한다. */
function rowsOf(sections, key, rowFn) {
  const rows = [];
  for (const sec of sections) {
    if (sectionKey(sec?.title) !== key) continue;
    for (const cells of arr(sec?.table?.body)) {
      if (!Array.isArray(cells) || cells.length === 0) continue;
      if (cells.length === 1 && (cells[0]?.colSpan ?? 1) >= 2) continue;
      rows.push(rowFn(cells));
    }
  }
  return rows;
}

const firstDiv = (cell) => str(arr(cell?.divs)[0]);

/** 이어진 조각을 이은 표. 머리글·조각 수·불일치 표시는 joinFragments가, 줄은 rowFn이 만든다. */
function tableOf(sections, joined, key, rowFn) {
  const group = joined.get(key);
  if (group === undefined) return null;
  return { ...group.table, rows: rowsOf(sections, key, rowFn) };
}

/** 덤벨 줄 둘째 글자를 낱말과 기준 넘나듦 글자로 가른다. */
function splitCross(text) {
  for (const cross of [W.cmpDbCrossIn, W.cmpDbCrossOver]) {
    if (text === cross) return { words: "", cross };
    if (text.endsWith(` ${cross}`)) return { words: text.slice(0, -(cross.length + 1)), cross };
  }
  return { words: text, cross: null };
}

function dumbbellOf(sections, joined, key) {
  const group = joined.get(key);
  if (group === undefined) return null;
  const rows = rowsOf(sections, key, (cells) => ({
    name: firstDiv(cells[0]),
    note: strOrNull(arr(cells[0]?.small)[0]),
    value: firstDiv(cells[2]),
    ...splitCross(str(arr(cells[2]?.divs)[1])),
    cellCount: cells.length,
    valueDivs: arr(cells[2]?.divs).length,
  }));
  return { headers: group.table.headers, rows, fragments: group.table.fragments };
}

/** 날것 → CompareScreen. 없는 절·상자는 null. */
export function toCompareScreen(raw) {
  const sections = arr(raw?.sections);
  const joined = joinFragments(sections);
  const title = (k) => norm(W[k]);
  const kpiKey = title("cmpSecKpi");
  const errKey = title("cmpSecErr");
  const speedKey = title("cmpSecSpeed");

  const kpi = tableOf(sections, joined, kpiKey, (cells) => ({ ...bodyRow(cells), name: withoutSmall(cells[0]) }));
  const errRows = tableOf(sections, joined, errKey, (cells) => ({ ...bodyRow(cells), name: firstDiv(cells[0]), note: strOrNull(arr(cells[0]?.small)[0]) }));
  const speed = tableOf(sections, joined, speedKey, (cells) => ({ ...bodyRow(cells), name: str(cells[0]?.nameText) }));
  const err =
    errRows === null
      ? null
      : {
          table: errRows,
          notes: joined.get(errKey).notes,
          stars: errRows.rows.reduce((n, r) => n + r.cells.reduce((m, t) => m + (t.match(/\*/gu) ?? []).length, 0), 0),
        };

  const box = raw?.cmpBox;
  return {
    runs: arr(raw?.cmpRuns).map((r) => ({ role: str(r?.role), shortId: shortIdOf(r?.text), verdict: str(r?.verdict) })),
    box:
      box !== null && typeof box === "object"
        ? {
            big: str(box.big),
            total: strOrNull(box.total),
            better: strOrNull(box.better),
            similar: strOrNull(box.similar),
            worse: strOrNull(box.worse),
            verdictLine: strOrNull(box.verdictLine),
            ref: box.ref === true,
          }
        : null,
    lines: arr(raw?.cmpLines).map(str),
    kpi,
    db: dumbbellOf(sections, joined, title("cmpSecDb")),
    dbm: dumbbellOf(sections, joined, title("cmpSecDbm")),
    err,
    speed:
      speed === null
        ? null
        : {
            table: speed,
            own: rowsOf(sections, speedKey, (cells) => strOrNull(arr(cells[0]?.small)[0])),
          },
  };
}
