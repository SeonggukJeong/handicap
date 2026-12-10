import test from "node:test";
import assert from "node:assert/strict";
import { toCompareScreen } from "../src/dom-compare.mjs";

const c = (text, opt = {}) => ({ text, small: [], rowSpan: 1, colSpan: 1, cls: "", nameText: null, divs: [], ...opt });
const table = (head, body) => ({ cls: "p-table", head, body });
const section = (title, tbl, extra = {}) => ({ title, lead: [], table: tbl, notes: [], ...extra });
const rawWith = (sections, extra = {}) => ({ meta: [], vbox: null, kpis: [], summary: [], sections, ...extra });

const KPI_HEAD = [[c("지표"), c("이전"), c("이후"), c("변화"), c("한눈에 보기 막대 설명", { small: [" 막대 설명"] })]];
const DB_HEAD = [[c("단계"), c(""), c("이전 → 이후")]];
const dbRow = (name, note, value, words) => [
  c(`${name}${note ?? ""}`, { divs: [name], small: note === null ? [] : [note] }),
  c(""),
  c(`${value}${words}`, { divs: [value, words] }),
];
const ERR_HEAD = [
  [c("단계", { rowSpan: 2 }), c("오류율", { rowSpan: 2 }), c("응답 코드별 건수", { colSpan: 2 }), c("변화", { rowSpan: 2 })],
  [c("500"), c("응답 없음")],
];

test("short_id_takes_last_hash", () => {
  const raw = { cmpRuns: [{ role: "이전", text: '이전 "#1 배포" #ABC1232026-12-10 10:00 – 10:00 · 판정 기준 미설정', verdict: "기준 미설정" }] };
  assert.equal(toCompareScreen(raw).runs[0].shortId, "#ABC123");
});

test("short_id is null when six ULID letters do not follow the last hash", () => {
  const raw = { cmpRuns: [{ role: "이전", text: "이전 #AB 끝", verdict: "x" }, { role: "이후", text: "이후 없음", verdict: "x" }] };
  const s = toCompareScreen(raw);
  assert.equal(s.runs[0].shortId, null);
  assert.equal(s.runs[1].shortId, null);
});

test("runs_and_box", () => {
  const raw = {
    cmpRuns: [
      { role: "이전", text: "이전 #ABC1232026-12-10 10:00 – 10:00 · 판정 기준 미설정", verdict: "기준 미설정" },
      { role: "이후", text: "이후 #DEF4562026-12-10 11:00 – 11:00 · 판정 통과", verdict: "통과" },
    ],
  };
  const s = toCompareScreen(raw);
  assert.deepEqual(s.runs[0], { role: "이전", shortId: "#ABC123", verdict: "기준 미설정" });
  assert.deepEqual(s.runs[1], { role: "이후", shortId: "#DEF456", verdict: "통과" });
});

test("box_counts", () => {
  const raw = {
    cmpBox: { big: "▲ 개선", total: "주요 지표 6개 중", better: "3개 좋아짐", similar: "2개 비슷", worse: "1개 나빠짐", verdictLine: null, ref: true },
  };
  assert.deepEqual(toCompareScreen(raw).box, {
    big: "▲ 개선",
    total: "주요 지표 6개 중",
    better: "3개 좋아짐",
    similar: "2개 비슷",
    worse: "1개 나빠짐",
    verdictLine: null,
    ref: true,
  });
  assert.equal(toCompareScreen({ cmpBox: null }).box, null);
  assert.equal(toCompareScreen({}).box, null);
});

test("lines_in_order", () => {
  const s = toCompareScreen({ cmpLines: ["첫째", "", "셋째  줄"] });
  assert.deepEqual(s.lines, ["첫째", "", "셋째 줄"]);
});

test("kpi_table", () => {
  const raw = rawWith([
    section(
      "2. 핵심 지표 비교",
      table(KPI_HEAD, [
        [c("95% 응답 시간설명", { small: ["설명"] }), c("0.01초"), c("0.02초"), c("▲ 100% 증가나빠짐", { small: ["나빠짐"] }), c("")],
      ]),
    ),
  ]);
  const k = toCompareScreen(raw).kpi;
  assert.deepEqual(k.headers, ["이전", "이후", "변화", "한눈에 보기"]);
  assert.equal(k.rows[0].name, "95% 응답 시간");
  assert.equal(k.rows[0].cells[2], "▲ 100% 증가");
  assert.deepEqual(k.rows[0].smalls[2], ["나빠짐"]);
  assert.equal(k.rows[0].cells[0], "0.01초");
});

test("db_rows_and_fragments", () => {
  const raw = rawWith([
    section("3. 단계별 95% 응답 시간 변화", table(DB_HEAD, [dbRow("① a", null, "5ms → 0.02초 (+200%)", "느려짐")])),
    section("3. 단계별 95% 응답 시간 변화 (이어짐)", table(DB_HEAD, [dbRow("b", "(이후 측정에 없음)", "5ms → –", "")])),
  ]);
  const db = toCompareScreen(raw).db;
  assert.equal(db.fragments, 2);
  assert.equal(db.rows.length, 2);
  assert.deepEqual(db.rows[0], { name: "① a", note: null, value: "5ms → 0.02초 (+200%)", words: "느려짐", cross: null, cellCount: 3, valueDivs: 2 });
  assert.equal(db.rows[1].name, "b");
  assert.equal(db.rows[1].note, "(이후 측정에 없음)");
  assert.deepEqual(db.headers, ["", "이전 → 이후"]);
});

test("db_cross_split", () => {
  const rowFor = (second) => {
    const raw = rawWith([
      section("3. 단계별 95% 응답 시간 변화", table(DB_HEAD, [dbRow("① a", null, "0.04초 → 0.02초 (−50%)", second)])),
    ]);
    const { words, cross } = toCompareScreen(raw).db.rows[0];
    return { words, cross };
  };
  assert.deepEqual(rowFor("빨라짐 기준 안으로"), { words: "빨라짐", cross: "기준 안으로" });
  assert.deepEqual(rowFor("= 비슷 기준 초과"), { words: "= 비슷", cross: "기준 초과" });
  assert.deepEqual(rowFor("기준 초과"), { words: "", cross: "기준 초과" });
  assert.deepEqual(rowFor("느려짐"), { words: "느려짐", cross: null });
  assert.deepEqual(rowFor(""), { words: "", cross: null });
});

test("db_keeps_extra_cells_divs_and_header_marker", () => {
  const extra = dbRow("① a", null, "5ms → 6ms (+20%)", "느려짐");
  extra.push(c("덤"));
  extra[2] = c("5ms → 6ms (+20%)느려짐여분", { divs: ["5ms → 6ms (+20%)", "느려짐", "여분"] });
  const other = [[c("단계"), c(""), c("이후 → 이전")]];
  const raw = rawWith([
    section("3. 단계별 95% 응답 시간 변화", table(DB_HEAD, [extra])),
    section("3. 단계별 95% 응답 시간 변화 (이어짐)", table(other, [dbRow("b", null, "5ms → –", "")])),
  ]);
  const db = toCompareScreen(raw).db;
  assert.equal(db.rows[0].cellCount, 4);
  assert.equal(db.rows[0].valueDivs, 3);
  assert.deepEqual(db.headers, ["", "이전 → 이후", "(조각마다 머리글이 다름)"]);
});

test("dbm_separate", () => {
  const raw = rawWith([
    section("4. 단계별 평균 응답 시간 변화", table(DB_HEAD, [dbRow("① a", null, "5ms → 6ms (+20%)", "느려짐")])),
  ]);
  const s = toCompareScreen(raw);
  assert.equal(s.db, null);
  assert.equal(s.dbm.rows.length, 1);
  assert.equal(s.dbm.fragments, 1);
});

test("err_row_names", () => {
  const raw = rawWith([
    section(
      "5. 단계별 오류 변화",
      table(ERR_HEAD, [
        [c("① a보조", { divs: ["① a"], small: ["보조"] }), c("0% → 5%"), c("0 → 21*"), c("–"), c("▲ 악화")],
      ]),
    ),
  ]);
  const e = toCompareScreen(raw).err;
  assert.equal(e.table.rows[0].name, "① a");
  assert.notEqual(e.table.rows[0].name, "");
});

test("err_row_note", () => {
  const raw = rawWith([
    section(
      "5. 단계별 오류 변화",
      table(ERR_HEAD, [
        [c("b(이후 측정에 없음)", { divs: ["b"], small: ["(이후 측정에 없음)"] }), c("3% → –"), c("3 → –"), c("–"), c("–")],
        [c("① a", { divs: ["① a"] }), c("0% → 5%"), c("0 → 21"), c("–"), c("▲ 악화")],
      ]),
    ),
  ]);
  const rows = toCompareScreen(raw).err.table.rows;
  assert.equal(rows[0].note, "(이후 측정에 없음)");
  assert.equal(rows[1].note, null);
});

test("err_two_row_header", () => {
  const raw = rawWith([
    section(
      "5. 단계별 오류 변화",
      table(ERR_HEAD, [[c("① a", { divs: ["① a"] }), c("0% → 5%"), c("0 → 21*"), c("–"), c("▲ 악화")]]),
      { notes: ["* 이전엔 실행 안 됨"] },
    ),
  ]);
  const e = toCompareScreen(raw).err;
  assert.deepEqual(e.table.headers, ["오류율", "500", "응답 없음", "변화"]);
  assert.equal(e.stars, 1);
  assert.deepEqual(e.notes, ["* 이전엔 실행 안 됨"]);
});

test("speed_own_boundary", () => {
  const raw = rawWith([
    section(
      "6. 응답 속도 구간 비교 (모든 단계)",
      table(
        [[c("측정"), c("막대"), c("빠름"), c("느림")]],
        [
          [c("이전0.5초 기준", { nameText: "이전", small: ["0.5초 기준"] }), c(""), c("90%"), c("10%")],
          [c("이후", { nameText: "이후" }), c(""), c("80%"), c("20%")],
        ],
      ),
    ),
  ]);
  const sp = toCompareScreen(raw).speed;
  assert.deepEqual(sp.own, ["0.5초 기준", null]);
  assert.deepEqual(sp.table.rows.map((r) => r.name), ["이전", "이후"]);
  assert.deepEqual(sp.table.headers, ["막대", "빠름", "느림"]);
});

test("missing_sections_are_null", () => {
  const s = toCompareScreen(rawWith([]));
  for (const k of ["kpi", "db", "dbm", "err", "speed"]) assert.equal(s[k], null, k);
  assert.deepEqual(s.runs, []);
  assert.deepEqual(s.lines, []);
});

test("garbage_input", () => {
  for (const raw of [null, undefined, { sections: "x" }, { sections: [null, 1, { title: 3 }], cmpRuns: "x", cmpLines: 5, cmpBox: "x" }]) {
    const s = toCompareScreen(raw);
    assert.deepEqual(s.runs, []);
    assert.deepEqual(s.lines, []);
    assert.equal(s.box, null);
    for (const k of ["kpi", "db", "dbm", "err", "speed"]) assert.equal(s[k], null, k);
  }
});
