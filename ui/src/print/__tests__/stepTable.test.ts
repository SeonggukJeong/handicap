import { describe, expect, it } from "vitest";
import {
  buildColumns,
  buildStepTable,
  classifyCell,
  codeFamily,
  type CellClass,
} from "../stepTable";
import { readScenarioFacts, type ScenarioFacts, type StepFacts } from "../scenarioFacts";
import type { Report } from "../../api/schemas";

type RS = Report["steps"][number];

const rs = (id: string, status_counts: Record<string, number>, over: Partial<RS> = {}): RS => {
  const count = Object.values(status_counts).reduce((a, b) => a + b, 0);
  return {
    step_id: id,
    count,
    error_count: 0,
    status_counts,
    p50_ms: 1,
    p95_ms: 2,
    p99_ms: 3,
    ...over,
  };
};

const sf = (id: string, over: Partial<StepFacts> = {}): StepFacts => ({
  id,
  name: `이름${id}`,
  method: "GET",
  url: `/p/${id}`,
  statusChecks: [],
  fallibleExtract: false,
  bodyChecks: 0,
  bodyKeys: [],
  responseCharset: "auto",
  ...over,
});

const okFacts = (steps: StepFacts[]): ScenarioFacts => ({
  ok: true,
  name: null,
  steps,
  setupSteps: [],
});

const labels = (cols: { label: string }[]) => cols.map((c) => c.label);

describe("codeFamily", () => {
  it.each([
    [0, "none"],
    [200, "2xx"],
    [299, "2xx"],
    [301, "3xx"],
    [404, "4xx"],
    [503, "5xx"],
    [99, "other"],
    [101, "other"],
    [600, "other"],
  ] as const)("%i -> %s", (code, fam) => {
    expect(codeFamily(code)).toBe(fam);
  });
});

describe("classifyCell", () => {
  type SC = number[] | "any";
  type Fx = { statusChecks: SC[]; fallibleExtract: boolean; bodyChecks: number };
  const F = (statusChecks: SC[], fallibleExtract = false): Fx => ({
    statusChecks,
    fallibleExtract,
    bodyChecks: 0,
  });
  it.each<[number, Fx | null, CellClass]>([
    [0, F([[200]]), "counted"],
    [0, null, "counted"],
    [503, F([[200]]), "counted"],
    [200, F([[200], [201]]), "counted"],
    [200, F([[200, 201]]), "expected"],
    [201, F([[201]]), "expected"],
    [404, F([[404]]), "expected"],
    [409, F([[200, 409]]), "expected"],
    [503, F([]), "uncounted"],
    [503, F([], true), "unknown"],
    [200, F([]), "plain"],
    [302, F([]), "plain"],
    [99, F([]), "uncounted"],
    [101, F([], true), "unknown"],
    [600, F([[200]]), "counted"],
    [503, null, "unknown"],
    [200, null, "plain"],
    [404, F(["any"]), "uncounted"],
    [404, F(["any"], true), "unknown"],
  ])("classify_table_rows(rule 1) %i %j -> %s", (code, facts, expected) => {
    expect(classifyCell(code, facts, 1)).toBe(expected);
  });

  it.each<[number, Fx | null, CellClass]>([
    [200, F([]), "plain"],
    [404, F([]), "counted"],
    [0, F([]), "counted"],
    [409, F([[200, 409]]), "expected"],
    [404, F([[404]]), "expected"],
    [200, F(["any", [200]]), "expected"],
    [500, F([[200, 409]]), "counted"],
    [200, F([[404]]), "counted"],
    [200, F(["any"]), "plain"],
    [404, F(["any"]), "uncounted"],
    [404, F(["any"], true), "unknown"],
    [200, null, "plain"],
    [404, null, "unknown"],
    [101, F([]), "plain"],
    [99, F([]), "plain"],
    [101, F(["any"]), "plain"],
    [101, F(["any"], true), "plain"],
    [101, null, "plain"],
    [101, F([[200]]), "counted"],
  ])("classify_table_rows(rule 2) %i %j -> %s", (code, facts, expected) => {
    expect(classifyCell(code, facts, 2)).toBe(expected);
  });

  it("규칙 2 + any + 본문 검사: 503은 확정할 수 없다(본문 검사가 오류로 셌을 수 있다)", () => {
    const fx = (bodyChecks: number) => ({
      statusChecks: ["any" as const],
      fallibleExtract: false,
      bodyChecks,
    });
    expect(classifyCell(503, fx(1), 2)).toBe("unknown");
    expect(classifyCell(503, fx(0), 2)).toBe("uncounted");
    // 코드 줄이 있으면 본문 검사 유무와 상관없이 코드 줄이 판정한다.
    expect(classifyCell(503, { ...fx(1), statusChecks: [[200]] }, 2)).toBe("counted");
    // 규칙 1은 그대로.
    expect(classifyCell(503, fx(1), 1)).toBe("uncounted");
  });

  it("buildStepTable은 규칙 번호를 분류에 넘긴다", () => {
    const facts = okFacts([sf("A")]);
    const s = [rs("A", { "404": 3 })];
    expect(buildStepTable(s, facts, 1).rows[0].perCode[0].cls).toBe("uncounted");
    expect(buildStepTable(s, facts, 2).rows[0].perCode[0].cls).toBe("counted");
  });
});

const ENGINE_YAML = `version: 1
name: 시험
steps:
  - id: 01JABCDEFGHJKMNPQRSTVWXYZ0
    name: 로그인
    type: http
    request:
      method: POST
      url: "\${BASE_URL}/login"
    assert:
      - status: 200
`;

// 4xx 접힘 유도: 코드 9개(B=6)
const BIG = { "200": 1, "404": 50, "500": 9, "501": 8, "502": 7, "503": 6, "504": 5 };

const SPEC_COUNTS = {
  "200": 100,
  "0": 7,
  "503": 2880,
  "404": 120,
  "500": 60,
  "504": 40,
  "400": 10,
  "401": 5,
  "403": 3,
  "502": 2,
};

describe("buildStepTable", () => {
  it("classify_uses_saved_status_shape", () => {
    const facts = readScenarioFacts(ENGINE_YAML);
    const t = buildStepTable(
      [rs("01JABCDEFGHJKMNPQRSTVWXYZ0", { "200": 5, "503": 3 }, { error_count: 3 })],
      facts,
      1,
    );
    const row = t.rows[0];
    expect(row.factsKnown).toBe(true);
    expect(row.perCode.find((p) => p.code === 503)?.cls).toBe("counted");
    expect(row.cells["c503"].cls).toBe("counted");
  });

  it("stats는 그 스텝 ReportStep.stats를 그대로 싣고 없으면 undefined", () => {
    const stats = {
      min_us: 1,
      mean_us: 2,
      max_us: 3,
      stdev_us: 4,
      p50_us: 5,
      p90_us: 6,
      p95_us: 7,
      p99_us: 8,
      capped: false,
    };
    const facts = okFacts([sf("A"), sf("B")]);
    const t = buildStepTable([rs("A", { "200": 1 }, { stats }), rs("B", { "200": 1 })], facts, 1);
    expect(t.rows[0].stats).toBe(stats);
    expect(t.rows[1].stats).toBeUndefined();
  });

  it("residual_is_subset_and_floored", () => {
    const facts = okFacts([sf("A", { statusChecks: [[200]] })]);
    const t = buildStepTable(
      [rs("A", { "200": 80, "503": 20 }, { count: 100, error_count: 30 })],
      facts,
      1,
    );
    expect(t.rows[0].perCode.find((p) => p.code === 503)).toMatchObject({
      count: 20,
      cls: "counted",
    });
    expect(t.rows[0].residual).toBe(10);
    expect(t.rows[0].residualUncertain).toBe(false);
    const t2 = buildStepTable(
      [rs("A", { "200": 80, "503": 20 }, { count: 100, error_count: 5 })],
      facts,
      1,
    );
    expect(t2.rows[0].residual).toBe(0);
  });

  it("residual_uncertain_only_with_unknown_cell_and_residual", () => {
    const facts = okFacts([sf("A", { fallibleExtract: true })]);
    const t = buildStepTable([rs("A", { "200": 8, "503": 2 }, { error_count: 3 })], facts, 1);
    expect(t.rows[0].residual).toBe(3);
    expect(t.rows[0].residualUncertain).toBe(true);
    const t2 = buildStepTable([rs("A", { "200": 8, "503": 2 }, { error_count: 0 })], facts, 1);
    expect(t2.rows[0].residual).toBe(0);
    expect(t2.rows[0].residualUncertain).toBe(false);
  });

  it("ignores non-integer status keys and zero counts", () => {
    const t = buildStepTable(
      [
        rs("A", {
          "200": 4,
          abc: 3,
          "2.5": 1,
          "404": 0,
          "": 2,
          " 200 ": 2,
          "1e3": 2,
          "0x10": 2,
        }),
      ],
      okFacts([sf("A")]),
      1,
    );
    expect(t.rows[0].perCode).toEqual([{ code: 200, count: 4, cls: "plain" }]);
  });

  it("fold_spec_example", () => {
    const facts = okFacts([sf("A", { statusChecks: [[200]] })]);
    const t = buildStepTable([rs("A", SPEC_COUNTS, { error_count: 99999 })], facts, 1);
    expect(labels(t.columns)).toEqual([
      "2xx",
      "404",
      "기타 4xx",
      "503",
      "기타 5xx",
      "응답 없음",
      "그중: 응답 받은 뒤 실패",
    ]);
    expect(t.columns).toHaveLength(7);
    expect(t.columns.find((c) => c.label === "기타 4xx")?.codes).toEqual([400, 401, 403]);
    expect(t.columns.find((c) => c.label === "기타 5xx")?.codes).toEqual([500, 502, 504]);
  });

  it("fold_single_code_family_keeps_name", () => {
    const totals = new Map<number, number>([
      [200, 10],
      [0, 5],
      [503, 100],
      [502, 90],
      [500, 80],
      [501, 70],
      [404, 1],
    ]);
    // 고정 3(2xx·응답 없음·잔차) → B=4, |K|=5 → 접힘. F={500,501,404}: 4xx 는 404 하나뿐
    const out = labels(buildColumns(totals, true));
    expect(out).toEqual([
      "2xx",
      "404",
      "502",
      "503",
      "기타 5xx",
      "응답 없음",
      "그중: 응답 받은 뒤 실패",
    ]);
    expect(out).toContain("404");
    expect(out).not.toContain("기타 4xx");
    expect(out).toContain("기타 5xx");
  });

  it("no_fold_when_within_budget", () => {
    // 고정 1(2xx) → B=6, K 5개 → 접지 않음
    const totals = new Map<number, number>([
      [200, 1],
      [404, 5],
      [400, 4],
      [503, 3],
      [500, 2],
      [99, 1],
    ]);
    expect(labels(buildColumns(totals, false))).toEqual(["2xx", "400", "404", "500", "503", "99"]);
    // 전 계열: 2xx, 3xx, 4xx↑, 5xx↑, other↑, 응답 없음, 잔차 순
    const all = new Map<number, number>([
      [200, 1],
      [301, 1],
      [404, 1],
      [503, 1],
      [0, 1],
    ]);
    expect(labels(buildColumns(all, true))).toEqual([
      "2xx",
      "3xx",
      "404",
      "503",
      "응답 없음",
      "그중: 응답 받은 뒤 실패",
    ]);
  });

  it("folded_cell_takes_strongest", () => {
    // A: 검사 없음 → 4xx 전부 uncounted. B: 검사 [200] → 400 은 counted.
    // 한 행에서 접힌 칸 구성이 uncounted + counted 이면 counted.
    const facts = okFacts([sf("A", { statusChecks: [] }), sf("B", { statusChecks: [[404]] })]);
    const steps = [
      rs("A", { ...BIG, "400": 3, "401": 2, "403": 1 }),
      rs("B", { "200": 1, "401": 3 }),
    ];
    const t = buildStepTable(steps, facts, 1);
    const folded = t.columns.find((c) => c.key === "f4xx");
    expect(folded).toBeDefined();
    expect(folded!.codes).toEqual([400, 401, 403]);
    expect(t.rows[0].cells["f4xx"].cls).toBe("uncounted");
    // B: 401 은 S=[404] 불일치 → counted. 접힌 칸 = counted
    expect(t.rows[1].cells["f4xx"]).toMatchObject({ count: 3, cls: "counted" });
  });

  it("folded_cell_mixed_in_one_row", () => {
    // 한 행: 접힌 칸에 uncounted(검사 없음)가 아니라 expected + counted 가 섞이는 경우
    const facts = okFacts([sf("A", { statusChecks: [[400]] })]);
    const steps = [rs("A", { ...BIG, "400": 3, "401": 2, "403": 1 })];
    const t = buildStepTable(steps, facts, 1);
    // 400 은 expected, 401·403 은 counted → 접힌 4xx 칸은 counted
    expect(t.rows[0].cells["f4xx"]).toMatchObject({ count: 6, cls: "counted" });
  });

  it("class2xx_column_takes_strongest", () => {
    const facts = okFacts([sf("A", { statusChecks: [[201]] })]);
    const t = buildStepTable([rs("A", { "200": 3, "201": 2 })], facts, 1);
    const c = t.rows[0].cells["2xx"];
    expect(c.count).toBe(5);
    expect(c.cls).toBe("counted");
  });

  it("strongest_marks_max_counted_column", () => {
    const facts = okFacts([sf("A", { statusChecks: [[200]] })]);
    const t = buildStepTable([rs("A", { "200": 50, "503": 5, "502": 5, "404": 1 })], facts, 1);
    const cells = t.rows[0].cells;
    expect(cells["c502"].strongest).toBe(true);
    expect(cells["c503"].strongest).toBe(false);
    expect(cells["c404"].strongest).toBe(false);
    expect(cells["2xx"].strongest).toBe(false);
  });

  it("fold_notes", () => {
    const facts = okFacts([sf("A", { statusChecks: [[200]] })]);
    const t = buildStepTable(
      [rs("A", { ...SPEC_COUNTS, "201": 7 }, { error_count: 99999 })],
      facts,
      1,
    );
    expect(t.foldNotes).toEqual([
      {
        columnLabel: "2xx",
        parts: [
          { code: 200, count: 100 },
          { code: 201, count: 7 },
        ],
      },
      {
        columnLabel: "기타 4xx",
        parts: [
          { code: 400, count: 10 },
          { code: 401, count: 5 },
          { code: 403, count: 3 },
        ],
      },
      {
        columnLabel: "기타 5xx",
        parts: [
          { code: 500, count: 60 },
          { code: 502, count: 2 },
          { code: 504, count: 40 },
        ],
      },
    ]);
  });

  it("rows_order_and_missing", () => {
    const facts = okFacts([sf("A"), sf("B"), sf("C")]);
    const t = buildStepTable(
      [rs("A", { "200": 1 }), rs("C", { "200": 1 }), rs("Z", { "404": 2, "0": 1 })],
      facts,
      1,
    );
    expect(t.rows.map((r) => r.stepId)).toEqual(["A", "B", "C", "Z"]);
    expect(t.rows.map((r) => r.no)).toEqual(["①", "②", "③", "④"]);
    expect(t.rows[1]).toMatchObject({ executed: false, count: 0, errorCount: 0, factsKnown: true });
    expect(t.rows[3]).toMatchObject({
      name: "Z",
      requestLine: null,
      factsKnown: false,
      executed: true,
    });
    expect(t.rows[3].cells["c404"].cls).toBe("unknown");
    expect(t.rows[3].cells["none"].cls).toBe("counted");
    expect(t.rows[0].requestLine).toBe("GET /p/A");
    expect(t.rows[0].name).toBe("이름A");
    expect(t.scenarioUnreadable).toBe(false);
  });

  it("unreadable_scenario", () => {
    const t = buildStepTable([rs("A", { "404": 1 }), rs("B", { "200": 1 })], { ok: false }, 1);
    expect(t.scenarioUnreadable).toBe(true);
    expect(t.rows.every((r) => !r.factsKnown)).toBe(true);
    expect(t.rows[0].cells["c404"].cls).toBe("unknown");
  });
});

describe("notSent column", () => {
  it("blocked step -> notSent column, no residual, cell strongest", () => {
    const facts = okFacts([sf("A")]);
    const t = buildStepTable(
      [rs("A", { "200": 6 }, { error_count: 4, count: 10, not_sent: 4 })],
      facts,
      1,
    );
    const keys = t.columns.map((c) => c.key);
    expect(keys).toContain("notSent");
    expect(keys).not.toContain("residual");
    expect(t.rows[0].notSent).toBe(4);
    expect(t.rows[0].residual).toBe(0);
    expect(t.rows[0].cells.notSent).toEqual({ count: 4, cls: "counted", strongest: true });
  });

  it("notSent ties the largest counted code cell -> notSent gets the strongest mark", () => {
    const t = buildStepTable(
      [rs("A", { "200": 4, "0": 3 }, { error_count: 6, count: 10, not_sent: 3 })],
      okFacts([sf("A")]),
      1,
    );
    expect(t.rows[0].cells.none).toEqual({ count: 3, cls: "counted", strongest: false });
    expect(t.rows[0].cells.notSent).toEqual({ count: 3, cls: "counted", strongest: true });
  });

  it("no not_sent -> no notSent column and row.notSent is 0", () => {
    const t = buildStepTable([rs("A", { "200": 6 }, { error_count: 2 })], okFacts([sf("A")]), 1);
    expect(t.columns.map((c) => c.key)).not.toContain("notSent");
    expect(t.rows[0].notSent).toBe(0);
    expect(t.rows[0].residual).toBe(2);
  });

  it("column order: none, notSent, residual", () => {
    const totals = new Map<number, number>([
      [200, 1],
      [0, 1],
    ]);
    expect(buildColumns(totals, true, true).map((c) => c.key)).toEqual([
      "2xx",
      "none",
      "notSent",
      "residual",
    ]);
    expect(labels(buildColumns(totals, true, true))).toContain("보내지 않음");
  });

  it("fixed 5 columns + three 4xx codes -> 7 columns", () => {
    const totals = new Map<number, number>([
      [200, 1],
      [301, 1],
      [0, 1],
      [400, 5],
      [404, 4],
      [409, 3],
    ]);
    const cols = buildColumns(totals, true, true);
    expect(cols).toHaveLength(7);
    expect(cols.filter((c) => c.kind === "folded")).toHaveLength(1);
  });

  it("fixed 5 columns + one each of 4xx, 5xx, other -> 8 columns", () => {
    const totals = new Map<number, number>([
      [200, 1],
      [301, 1],
      [0, 1],
      [404, 1],
      [503, 1],
      [99, 1],
    ]);
    expect(buildColumns(totals, true, true)).toHaveLength(8);
  });

  it("hasNotSent false -> same as two-argument behavior", () => {
    const totals = new Map<number, number>([
      [200, 1],
      [0, 1],
    ]);
    expect(buildColumns(totals, true, false)).toEqual(buildColumns(totals, true));
  });
});
