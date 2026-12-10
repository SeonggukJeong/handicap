import test from "node:test";
import assert from "node:assert/strict";
import { toScreen, leafHeaders, joinFragments } from "../src/dom.mjs";

const c = (text, opt = {}) => ({ text, small: [], rowSpan: 1, colSpan: 1, cls: "", nameText: null, ...opt });

/** 단계별 결과 표의 머리: 응답 코드별 묶음 아래 2xx·500 두 칸. */
const head6 = () => [
  [
    c("단계", { rowSpan: 2 }),
    c("요청 수", { rowSpan: 2 }),
    c("95% 응답", { rowSpan: 2 }),
    c("응답 코드별 건수", { colSpan: 2 }),
    c("상태", { rowSpan: 2 }),
  ],
  [c("2xx"), c("500")],
];
const HEAD6_LEAVES = ["요청 수", "95% 응답", "2xx", "500", "상태"];

const row = (name, extra = {}) => [
  c(`${name} GET /x`, { nameText: name }),
  c("210"),
  c("0.01초"),
  c("210"),
  c("–"),
  c("● 정상", extra.status ?? {}),
];
const table = (head, body) => ({ head, body });
const section = (title, tbl, extra = {}) => ({ title, lead: [], table: tbl, notes: [], ...extra });
const rawWith = (sections, extra = {}) => ({ meta: [], vbox: null, kpis: [], sections, ...extra });

test("leafHeaders resolves a two-row head in visual order", () => {
  const head = [
    [
      c("단계", { rowSpan: 2 }),
      c("요청 수", { rowSpan: 2 }),
      c("95% 응답", { rowSpan: 2 }),
      c("응답 코드별", { colSpan: 2 }),
      c("상태", { rowSpan: 2 }),
    ],
    [c("2xx"), c("500 서버 오류", { small: [" 서버 오류"] })],
  ];
  assert.deepEqual(leafHeaders(head), ["단계", "요청 수", "95% 응답", "2xx", "500", "상태"]);
});

test("leafHeaders of an empty or ragged head does not throw", () => {
  assert.deepEqual(leafHeaders([]), []);
  assert.deepEqual(leafHeaders([[]]), []);
  assert.deepEqual(leafHeaders(undefined), []);
  assert.deepEqual(leafHeaders([[c("a"), c("b")], [c("x")]]), ["x", "b"]);
});

test("leafHeaders reads a one-row head as is and drops small text", () => {
  const head = [[c("준비 스텝"), c("50% 응답ms", { small: ["ms"] }), c("실패막대와 별개", { small: ["막대와 별개"] })]];
  assert.deepEqual(leafHeaders(head), ["준비 스텝", "50% 응답", "실패"]);
});

test("row name comes from .p-name only, cells drop small text", () => {
  const raw = rawWith([
    section(
      "2. 단계별 결과",
      table(head6(), [
        [c("① a GET /x", { nameText: "① a" }), c("210"), c("0.01초"), c("210"), c("– ?", { small: ["?"] }), c("")],
      ]),
    ),
  ]);
  const s = toScreen(raw);
  assert.equal(s.steps.rows[0].name, "① a");
  assert.deepEqual(s.steps.rows[0].cells, ["210", "0.01초", "210", "–", ""]);
  assert.deepEqual(s.steps.rows[0].smalls, [[], [], [], ["?"], []]);
  assert.deepEqual(s.steps.headers, HEAD6_LEAVES);
});

test("row name without .p-name is empty and the request line never reaches the screen", () => {
  const raw = rawWith([
    section(
      "2. 단계별 결과",
      table(head6(), [[c("① a GET http://10.1.2.3/x"), c("210"), c("0.01초"), c("210"), c("–"), c("● 정상")]]),
    ),
  ]);
  const s = toScreen(raw);
  assert.equal(s.steps.rows[0].name, "");
  assert.deepEqual(s.steps.rows[0].cells, ["210", "0.01초", "210", "–", "● 정상"]);
  assert.ok(!JSON.stringify(s).includes("10.1.2.3"));
});

test("speed row: the own-note small beside .p-name stays out of the name", () => {
  const raw = rawWith([
    section(
      "5. 단계별 응답 속도 구간",
      table(
        [[c("단계"), c("응답 속도 비율")]],
        [[c("✕ ② b따로 적힌 기준", { nameText: "✕ ② b", small: ["따로 적힌 기준"] }), c("")]],
      ),
    ),
  ]);
  assert.equal(toScreen(raw).speed.rows[0].name, "✕ ② b");
});

test("text is passed through norm (NBSP, runs of spaces)", () => {
  const raw = rawWith([
    section(
      "2. 단계별 결과",
      table(head6(), [
        [c("x", { nameText: " ① a  b " }), c(" 2 100 "), c("1"), c("1"), c("1"), c("1")],
      ]),
    ),
  ]);
  const r = toScreen(raw).steps.rows[0];
  assert.equal(r.name, "① a b");
  assert.equal(r.cells[0], "2 100");
});

test("joins_continued_fragments", () => {
  const raw = rawWith([
    section("2. 단계별 결과", table(head6(), [row("① a"), row("② b")]), { notes: ["※ 기타 4xx: 401 3건"] }),
    section("2. 단계별 결과 (이어짐)", table(head6(), [row("③ c")])),
  ]);
  const s = toScreen(raw);
  assert.deepEqual(s.steps.rows.map((r) => r.name), ["① a", "② b", "③ c"]);
  assert.equal(s.steps.fragments, 2);
  assert.deepEqual(s.steps.headers, HEAD6_LEAVES);
});

test("joinFragments keys by the title without number and continued suffix", () => {
  const m = joinFragments([
    section("3. 단계별 응답 시간 통계", table([[c("단계"), c("최소")]], [[c("① a", { nameText: "① a" }), c("1")]]), { lead: ["설명"] }),
    section("4. 단계별 응답 시간 통계 (이어짐)", table([[c("단계"), c("최소")]], [[c("② b", { nameText: "② b" }), c("2")]]), { notes: ["끝"] }),
    section("2. 단계별 결과", table(head6(), [row("① a")])),
  ]);
  assert.deepEqual([...m.keys()], ["단계별 응답 시간 통계", "단계별 결과"]);
  const stats = m.get("단계별 응답 시간 통계");
  assert.deepEqual(stats.table.rows.map((r) => r.name), ["① a", "② b"]);
  assert.equal(stats.table.fragments, 2);
  assert.deepEqual(stats.lead, ["설명"]);
  assert.deepEqual(stats.notes, ["끝"]);
});

test("status cell keeps its small text in smalls", () => {
  const raw = rawWith([
    section(
      "2. 단계별 결과",
      table(head6(), [
        [
          c("③ c GET /x", { nameText: "③ c" }),
          c("210"),
          c("0.04초"),
          c("189"),
          c("21"),
          c("오류 발생 오류 10.0%", { small: ["오류 10.0%"] }),
        ],
      ]),
    ),
  ]);
  const r = toScreen(raw).steps.rows[0];
  assert.equal(r.cells[4], "오류 발생");
  assert.deepEqual(r.smalls[4], ["오류 10.0%"]);
});

test("a fragment with a different head poisons the headers", () => {
  const other = [[c("단계"), c("요청 수"), c("상태")]];
  const raw = rawWith([
    section("2. 단계별 결과", table(head6(), [row("① a")])),
    section("2. 단계별 결과 (이어짐)", table(other, [[c("② b", { nameText: "② b" }), c("1"), c("● 정상")]])),
  ]);
  const s = toScreen(raw);
  assert.deepEqual(s.steps.headers, [...HEAD6_LEAVES, "(조각마다 머리글이 다름)"]);
  assert.equal(s.steps.rows.length, 2);
  assert.equal(s.steps.fragments, 2);
});

test("full-width body row: remainder line is lifted out, not a row", () => {
  const raw = rawWith([
    section(
      "2. 단계별 결과",
      table(head6(), [row("① a"), [c("나머지 2개 단계: 모두 정상", { colSpan: 6 })]]),
    ),
  ]);
  const s = toScreen(raw);
  assert.deepEqual(s.steps.rows.map((r) => r.name), ["① a"]);
  assert.equal(s.remainder, "나머지 2개 단계: 모두 정상");
});

test("full-width body row that is not a remainder line is dropped", () => {
  const raw = rawWith([
    section("2. 단계별 결과", table(head6(), [row("① a"), [c("그 밖의 글자", { colSpan: 6 })]])),
  ]);
  const s = toScreen(raw);
  assert.equal(s.steps.rows.length, 1);
  assert.equal(s.remainder, null);
});

test("merged body cell keeps the cell count", () => {
  const speedHead = [
    [
      c("단계"),
      c("응답 속도 비율"),
      c("1초 미만"),
      c("1초–3초"),
      c("3초 초과기준 넘음", { small: ["기준 넘음"] }),
      c("실패막대와 별개", { small: ["막대와 별개"] }),
    ],
  ];
  const raw = rawWith([
    section(
      "5. 단계별 응답 속도 구간",
      table(speedHead, [
        [c("① a", { nameText: "① a" }), c(""), c("100.0%", { colSpan: 2 }), c("0.0%"), c("0.0%")],
      ]),
    ),
  ]);
  const s = toScreen(raw);
  assert.deepEqual(s.speed.headers, ["응답 속도 비율", "1초 미만", "1초–3초", "3초 초과", "실패"]);
  assert.deepEqual(s.speed.rows[0].cells, ["", "100.0%", "", "0.0%", "0.0%"]);
  assert.equal(s.speed.rows[0].cells.length, s.speed.headers.length);
  assert.equal(s.speed.rows[0].smalls.length, 5);
});

test("a ragged row keeps its own cell count and does not throw", () => {
  const raw = rawWith([
    section("2. 단계별 결과", table(head6(), [row("① a").slice(0, 3), [...row("② b"), c("여분")]])),
  ]);
  const s = toScreen(raw);
  assert.equal(s.steps.rows[0].cells.length, 2);
  assert.equal(s.steps.rows[1].cells.length, 6);
  assert.equal(s.steps.rows[0].smalls.length, 2);
  assert.deepEqual(s.steps.headers, HEAD6_LEAVES);
});

test("a section without a table or with an empty head gets a poisoned header, no throw", () => {
  const s = toScreen(
    rawWith([
      section("2. 단계별 결과", null),
      section("3. 단계별 응답 시간 통계", table([], [[c("① a", { nameText: "① a" }), c("1")]])),
    ]),
  );
  assert.deepEqual(s.steps, { headers: ["(표가 없음)"], rows: [], fragments: 1 });
  assert.deepEqual(s.stats.headers, ["(머리글이 없음)"]);
  assert.equal(s.stats.rows.length, 1);
});

test("an empty row (no cells) is skipped", () => {
  const s = toScreen(rawWith([section("2. 단계별 결과", table(head6(), [[], row("① a")]))]));
  assert.deepEqual(s.steps.rows.map((r) => r.name), ["① a"]);
});

test("meta: only 측정 식별 and the other-basis label are read", () => {
  const s = toScreen(
    rawWith([], {
      meta: [
        { label: "측정 식별", value: "#D5C52E" },
        { label: "대상 시스템", value: "http://10.1.2.3:8080" },
        { label: "참고", value: " 전체  구간: 초당 요청 1.0 " },
      ],
    }),
  );
  assert.equal(s.ident, "#D5C52E");
  assert.equal(s.basisOther, "전체 구간: 초당 요청 1.0");
  assert.ok(!JSON.stringify(s).includes("10.1.2.3"));
});

test("meta absent: ident and basisOther are null", () => {
  const s = toScreen(rawWith([], { meta: [{ label: "대상 시스템", value: "x" }] }));
  assert.equal(s.ident, null);
  assert.equal(s.basisOther, null);
});

test("absent sections are null", () => {
  const s = toScreen(rawWith([]));
  assert.equal(s.steps, null);
  assert.equal(s.stats, null);
  assert.equal(s.speed, null);
  assert.equal(s.setup, null);
  assert.deepEqual(s.foldNotes, []);
  assert.equal(s.remainder, null);
  assert.equal(s.setupLead, null);
  assert.equal(s.setupKinds, null);
  assert.equal(s.vbox, null);
  assert.deepEqual(s.kpis, []);
});

test("kpis and vbox are copied with norm", () => {
  const s = toScreen(
    rawWith([], {
      vbox: { big: " 기준 미설정 ", sub: "판정  기준" },
      kpis: [{ label: " 처리량", value: "207.3 ", unit: "건/초", explain: "설명 문", target: "목표 없음" }],
    }),
  );
  assert.deepEqual(s.vbox, { big: "기준 미설정", sub: "판정 기준" });
  assert.deepEqual(s.kpis, [{ label: "처리량", value: "207.3", unit: "건/초", explain: "설명 문", target: "목표 없음" }]);
});

test("foldNotes come from the steps section's ※ lines; setup lead and kinds from the setup section", () => {
  const setupHead = [
    [
      c("준비 스텝"),
      c("요청 수"),
      c("오류"),
      c("50% 응답ms", { small: ["ms"] }),
      c("95% 응답ms", { small: ["ms"] }),
      c("최대ms", { small: ["ms"] }),
      c("응답 코드별 건수"),
    ],
  ];
  const raw = rawWith([
    section("2. 단계별 결과", table(head6(), [row("① a")]), {
      lead: ["※ 머리 문단은 각주가 아님"],
      notes: ["※ 기타 4xx: 401 3건 · 403 2건", "범례 줄", "※ 기타 5xx: 502 1건"],
    }),
    section("2. 단계별 결과 (이어짐)", table(head6(), [row("② b")]), { notes: ["※ 기타 코드: 301 1건"] }),
    section("3. 준비 스텝 결과", table(setupHead, [[c("1 login", { nameText: "1 login" }), c("5"), c("0"), c("3"), c("4"), c("5"), c("200: 5")]]), {
      lead: ["가상 사용자 5명이 모두 준비를 마쳤습니다.", "둘째 문단"],
      notes: ["실패 종류: 연결 거부 2", "※ 다른 각주"],
    }),
  ]);
  const s = toScreen(raw);
  assert.deepEqual(s.foldNotes, ["※ 기타 4xx: 401 3건 · 403 2건", "※ 기타 5xx: 502 1건", "※ 기타 코드: 301 1건"]);
  assert.equal(s.setupLead, "가상 사용자 5명이 모두 준비를 마쳤습니다.");
  assert.equal(s.setupKinds, "실패 종류: 연결 거부 2");
  assert.deepEqual(s.setup.headers, ["요청 수", "오류", "50% 응답", "95% 응답", "최대", "응답 코드별 건수"]);
  assert.equal(s.setup.rows[0].name, "1 login");
});

test("setup section without a kinds line leaves setupKinds null", () => {
  const raw = rawWith([
    section("3. 준비 스텝 결과", table([[c("단계"), c("요청 수")]], [[c("1 a", { nameText: "1 a" }), c("1")]]), {
      lead: ["문장"],
      notes: ["다른 줄"],
    }),
  ]);
  assert.equal(toScreen(raw).setupKinds, null);
  assert.equal(toScreen(raw).setupLead, "문장");
});

test("sections with other titles are ignored", () => {
  const s = toScreen(rawWith([section("1. 종합 결과", null), section("부록 A. 그 밖의 기준 전체", table(head6(), [row("① a")]))]));
  assert.equal(s.steps, null);
});

test("a page laid out like the real step table gives the shape the checkers' fixture has", async () => {
  const { screenSteps } = await import("./fixtures.mjs");
  const bad = c("▲ 오류 있음오류 10.0%", { small: ["오류 10.0%"] });
  const raw = rawWith([
    section(
      "2. 단계별 결과",
      table(head6(), [
        [c("① a GET /x", { nameText: "① a" }), c("210"), c("8ms"), c("210"), c("–"), c("● 정상")],
        [c("② b GET /x", { nameText: "② b" }), c("210"), c("0.02초"), c("210"), c("–"), c("● 정상")],
        [c("③ c GET /x", { nameText: "③ c" }), c("210"), c("0.04초"), c("189"), c("21"), bad],
      ]),
    ),
  ]);
  const want = screenSteps().steps;
  const got = toScreen(raw).steps;
  assert.deepEqual(got.headers, want.headers);
  assert.deepEqual(got.rows.map((r) => r.name), want.rows.map((r) => r.name));
  assert.deepEqual(got.rows.map((r) => r.cells.slice(0, 4)), want.rows.map((r) => r.cells.slice(0, 4)));
  assert.equal(got.rows[2].cells[4], "▲ 오류 있음");
  assert.deepEqual(got.rows[2].smalls[4], ["오류 10.0%"]);
  assert.equal(got.fragments, want.fragments);
});

test("a full-width row that is not the remainder line marks the table's headers", () => {
  const s = toScreen(rawWith([section("2. 단계별 결과", table(head6(), [row("① a"), [c("그 밖의 글자", { colSpan: 6 })]]))]));
  assert.deepEqual(s.steps.headers, [...HEAD6_LEAVES, "(알 수 없는 줄)"]);
  assert.equal(s.steps.rows.length, 1);
});

test("a second remainder line marks the table's headers and the first stays", () => {
  const s = toScreen(
    rawWith([
      section(
        "2. 단계별 결과",
        table(head6(), [
          row("① a"),
          [c("나머지 2개 단계: 모두 정상", { colSpan: 6 })],
          [c("나머지 3개 단계: 모두 정상", { colSpan: 6 })],
        ]),
      ),
    ]),
  );
  assert.equal(s.remainder, "나머지 2개 단계: 모두 정상");
  assert.deepEqual(s.steps.headers, [...HEAD6_LEAVES, "(알 수 없는 줄)"]);
});

test("one remainder line alone does not mark the headers", () => {
  const s = toScreen(rawWith([section("2. 단계별 결과", table(head6(), [[c("나머지 1개 단계: 모두 정상", { colSpan: 6 })]]))]));
  assert.deepEqual(s.steps.headers, HEAD6_LEAVES);
});

test("a first fragment without a table, then one with a table, poisons the headers", () => {
  const s = toScreen(
    rawWith([section("2. 단계별 결과", null), section("2. 단계별 결과 (이어짐)", table(head6(), [row("① a")]))]),
  );
  assert.deepEqual(s.steps.headers, [...HEAD6_LEAVES, "(조각마다 머리글이 다름)"]);
  assert.equal(s.steps.rows.length, 1);
});

test("a fragment whose name-column header differs poisons the headers though it is not in headers", () => {
  const renamed = head6();
  renamed[0][0] = c("스텝", { rowSpan: 2 });
  const s = toScreen(
    rawWith([
      section("2. 단계별 결과", table(head6(), [row("① a")])),
      section("2. 단계별 결과 (이어짐)", table(renamed, [row("② b")])),
    ]),
  );
  assert.deepEqual(s.steps.headers, [...HEAD6_LEAVES, "(조각마다 머리글이 다름)"]);
});

test("both markers can be present at once", () => {
  const s = toScreen(
    rawWith([
      section("2. 단계별 결과", table(head6(), [row("① a"), [c("낯선 줄", { colSpan: 6 })]])),
      section("2. 단계별 결과 (이어짐)", table([[c("단계")]], [])),
    ]),
  );
  assert.deepEqual(s.steps.headers, [...HEAD6_LEAVES, "(알 수 없는 줄)", "(조각마다 머리글이 다름)"]);
});

test("remainder lines in two joined fragments mark the headers; the first stays", () => {
  const s = toScreen(
    rawWith([
      section("2. 단계별 결과", table(head6(), [row("① a"), [c("나머지 2개 단계: 모두 정상", { colSpan: 6 })]])),
      section("2. 단계별 결과 (이어짐)", table(head6(), [row("② b"), [c("나머지 3개 단계: 모두 정상", { colSpan: 6 })]])),
    ]),
  );
  assert.equal(s.remainder, "나머지 2개 단계: 모두 정상");
  assert.deepEqual(s.steps.headers, [...HEAD6_LEAVES, "(알 수 없는 줄)"]);
});

const critHead = () => [[c("기준"), c("목표"), c("측정값"), c("판정")]];
const critRow = (name, target, actual, judgement) => [c(name), c(target), c(actual), c(judgement)];
const critTable = (body, cls = "p-table p-criteria") => ({ cls, head: critHead(), body });

test("lifts_summary_lines", () => {
  const s = toScreen(rawWith([], { summary: ["  기준 3개를 모두 지켰습니다 ", "문제 단계: ③ c(오류 있음)"] }));
  assert.deepEqual(s.summary, ["기준 3개를 모두 지켰습니다", "문제 단계: ③ c(오류 있음)"]);
});

test("others_table_and_rest", () => {
  const s = toScreen(
    rawWith([
      section(
        "1. 종합 결과",
        critTable([
          critRow("50% 응답 시간", "5,000ms 이하", "20.3ms", "● 달성"),
          critRow("99% 응답 시간", "5,000ms 이하", "30.1ms", "● 달성"),
        ]),
        { notes: ["외 2개 기준 모두 달성"] },
      ),
    ]),
  );
  assert.equal(s.others.rows.length, 2);
  assert.deepEqual(s.others.rows[0], { name: "50% 응답 시간", target: "5,000ms 이하", actual: "20.3ms", judgement: "● 달성" });
  assert.equal(s.others.rest, "외 2개 기준 모두 달성");
  assert.equal(s.others.oneLine, null);
});

test("others_one_line", () => {
  const s = toScreen(rawWith([section("1. 종합 결과", null, { lead: ["그 밖의 기준 8개 중 5개 미달 — 표준판 참조"] })]));
  assert.deepEqual(s.others.rows, []);
  assert.equal(s.others.oneLine, "그 밖의 기준 8개 중 5개 미달 — 표준판 참조");
  assert.equal(s.others.rest, null);
});

test("appendix_joins_fragments", () => {
  const five = Array.from({ length: 5 }, (_, i) => critRow(`기준 ${i}`, "1ms 이하", "2ms", "✕ 미달"));
  const three = Array.from({ length: 3 }, (_, i) => critRow(`기준 ${i + 5}`, "1ms 이하", "0ms", "● 달성"));
  const s = toScreen(
    rawWith([
      section("부록 1. 그 밖의 기준 전체", critTable(five)),
      section("부록 1. 그 밖의 기준 전체 (이어짐)", critTable(three)),
      section("부록 2. 단계별 평균 응답 시간", critTable([critRow("x", "y", "z", "w")])),
    ]),
  );
  assert.equal(s.appendix.rows.length, 8);
  assert.equal(s.appendix.fragments, 2);
  assert.deepEqual(s.appendix.rows.map((r) => r.name), ["기준 0", "기준 1", "기준 2", "기준 3", "기준 4", "기준 5", "기준 6", "기준 7"]);
});

test("appendix title without a number matches", () => {
  const s = toScreen(rawWith([section("부록. 그 밖의 기준 전체", critTable([critRow("a", "b", "c", "d")]))]));
  assert.equal(s.appendix.fragments, 1);
});

test("no_criteria_screen", async () => {
  const { rawStepsPage } = await import("./fixtures.mjs");
  const s = toScreen(rawStepsPage());
  assert.deepEqual(s.summary, []);
  assert.deepEqual(s.others, { rows: [], rest: null, oneLine: null });
  assert.equal(s.appendix, null);
});

test("ignores_other_tables_in_overview", () => {
  const s = toScreen(rawWith([section("1. 종합 결과", { cls: "p-table", head: critHead(), body: [critRow("a", "b", "c", "d")] })]));
  assert.deepEqual(s.others.rows, []);
});

test("criteria rows with fewer than four cells are padded with empty text", () => {
  const s = toScreen(rawWith([section("1. 종합 결과", critTable([[c("a"), c("b")]]))]));
  assert.deepEqual(s.others.rows, [{ name: "a", target: "b", actual: "", judgement: "" }]);
});

test("others.rest ignores an 「외 」 line in the lead before the table", () => {
  const s = toScreen(rawWith([section("1. 종합 결과", critTable([critRow("a", "b", "c", "d")]), { lead: ["외 2개 기준 모두 달성"] })]));
  assert.equal(s.others.rest, null);
});

test("others.oneLine is found in the notes after the table as well", () => {
  const s = toScreen(rawWith([section("1. 종합 결과", critTable([critRow("a", "b", "c", "d")]), { notes: ["그 밖의 기준 8개 중 5개 미달 — 표준판 참조"] })]));
  assert.equal(s.others.oneLine, "그 밖의 기준 8개 중 5개 미달 — 표준판 참조");
});

test("an appendix section whose table lacks p-criteria counts the fragment but adds no rows", () => {
  const s = toScreen(
    rawWith([
      section("부록 1. 그 밖의 기준 전체", { cls: "p-table", head: critHead(), body: [critRow("a", "b", "c", "d")] }),
      section("부록 1. 그 밖의 기준 전체 (이어짐)", critTable([critRow("x", "y", "z", "w")])),
    ]),
  );
  assert.equal(s.appendix.fragments, 2);
  assert.deepEqual(s.appendix.rows.map((r) => r.name), ["x"]);
});
