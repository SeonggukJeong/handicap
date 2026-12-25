import { describe, expect, it } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import { readFileSync } from "node:fs";
import nodePath from "node:path";
import { PrintDocument } from "../PrintDocument";
import {
  buildPrintDoc,
  standardBlocks,
  summaryBlocks,
  type Heights,
  type PrintDoc,
} from "../buildPrintDoc";
import { PAGE_BODY_MM, paginate, type Block, type LadderLevel } from "../paginate";
import { buildStairRows } from "../stairTable";
import { StairPrintTable } from "../components/StairPrintTable";
import { otherCriteriaRows } from "../verdict";
import { shortSummary } from "../sentences";
import {
  clockText,
  headlineParts,
  headlineText,
  reasonTexts,
  showsNumbers,
  stateLabel,
  stopLineText,
  suspendedLineText,
} from "../../components/report/stair/stairFormat";
import { StairReportSchema, type Report, type Run, type StairReport } from "../../api/schemas";
import { ko } from "../../i18n/ko";

const golden = StairReportSchema.parse(
  JSON.parse(
    readFileSync(
      nodePath.resolve(__dirname, "../../../../testdata/stair_report_golden.json"),
      "utf8",
    ),
  ),
);

const autoStopGolden = StairReportSchema.parse(
  JSON.parse(
    readFileSync(
      nodePath.resolve(__dirname, "../../../../testdata/stair_autostop_report_golden.json"),
      "utf8",
    ),
  ),
);

const yaml =
  "version: 1\nname: x\nsteps:\n  - id: s0\n    name: a\n    type: http\n    method: GET\n    url: http://a/\n";
const run = {
  id: "01HZZZZZZZZZZZZZZZZZa91f3c",
  scenario_id: "s",
  status: "completed",
  started_at: 1,
  ended_at: 2,
  created_at: 1,
  label: null,
} as unknown as Run;

const mkReport = (stair?: StairReport): Report =>
  ({
    run: {
      id: run.id,
      scenario_id: "s",
      status: "completed",
      profile: {
        vus: 10,
        ramp_up_seconds: 0,
        duration_seconds: 60,
        loop_breakdown_cap: 256,
        http_timeout_seconds: 30,
      },
      env: null,
      started_at: 1,
      ended_at: 2,
      created_at: 1,
    },
    scenario_yaml: yaml,
    summary: {
      count: 10,
      errors: 0,
      rps: 1,
      duration_seconds: 60,
      mean_ms: 1,
      p50_ms: 1,
      p95_ms: 1,
      p99_ms: 1,
    },
    windows: [],
    steps: [
      {
        step_id: "s0",
        count: 10,
        error_count: 0,
        status_counts: { "200": 10 },
        p50_ms: 1,
        p95_ms: 1,
        p99_ms: 1,
      },
    ],
    status_distribution: { "200": 10 },
    verdict: null,
    dropped: 0,
    latency: null,
    ...(stair ? { stair } : {}),
  }) as unknown as Report;

const build = (stair?: StairReport): PrintDoc =>
  buildPrintDoc({ run, report: mkReport(stair), fallbackScenarioName: null, now: 0 });

function bigStair(n: number): StairReport {
  const st = structuredClone(golden);
  const proto = st.steps[0];
  st.steps = Array.from({ length: n }, (_, i) => ({
    ...proto,
    index: i,
    target: 1_000_000 - (n - 1 - i) * 1000,
    p99_us: 45_000_000 + i,
    p50_us: 30_000_000,
    p95_us: 40_000_000,
  }));
  return st;
}

const ids = (blocks: Block[]): string[] => blocks.map((b) => b.id);

describe("비계단 run 인쇄 블록 불변", () => {
  it("standardBlocks id 목록 == 변경 전 실측 리터럴", () => {
    expect(ids(standardBlocks(build(), new Map()))).toEqual([
      "header",
      "verdict:full",
      "kpis",
      "table",
      "legend:full",
      "chart",
      "conditions",
      "glossary",
      "signature",
    ]);
  });
  it("summaryBlocks(0) id 목록 == 변경 전 실측 리터럴", () => {
    expect(ids(summaryBlocks(build(), new Map(), 0))).toEqual([
      "header",
      "verdict:full",
      "kpis",
      "table",
      "legend:full",
    ]);
  });
});

describe("계단 인쇄 블록", () => {
  it("standard: kpis 다음 머리말 + 계단 표, 요약은 머리말 한 줄만", () => {
    const doc = build(golden);
    const std = ids(standardBlocks(doc, new Map()));
    expect(std.slice(0, 5)).toEqual(["header", "verdict:full", "kpis", "stair:headline", "stair"]);
    for (let l = 0; l <= 8; l++) {
      const sum = ids(summaryBlocks(doc, new Map(), l as LadderLevel));
      expect(sum).toContain("stair:headline:short");
      expect(sum).not.toContain("stair");
      expect(sum).not.toContain("stair:headline");
    }
  });

  it("stair_print_table_paginates_50_rows", () => {
    const doc = build(bigStair(50));
    const h: Heights = new Map();
    for (const id of [
      "header",
      "verdict:full",
      "kpis",
      "stair:headline",
      "stair:title",
      "stair:header",
      "legend:full",
      "chart",
      "conditions",
      "glossary",
      "signature",
      "table:title",
      "table:header",
    ])
      h.set(id, 10);
    for (let i = 0; i < 50; i++) h.set(`stair:row:${i}`, 7);
    const r = paginate(standardBlocks(doc, h), PAGE_BODY_MM);
    const parts = r.pages.flat().filter((it) => it.kind === "tableSlice" && it.id === "stair");
    expect(parts.length).toBeGreaterThan(1);
    const spans = parts.map((p) => (p.kind === "tableSlice" ? [p.from, p.to] : [0, 0]));
    expect(spans[0][0]).toBe(0);
    expect(spans[spans.length - 1][1]).toBe(50);
    for (let i = 1; i < spans.length; i++) expect(spans[i][0]).toBe(spans[i - 1][1]);
  });

  it("⚠ 버림 부족 계단이 있으면 표 뒤 stair:warnings 블록, 없으면 없음 — 단위 안내는 늘 표 뒤", () => {
    const st = structuredClone(golden);
    st.steps[1] = { ...st.steps[1], discard_warning: true, head_p99_ratio: 2.5 };
    expect(ids(standardBlocks(build(st), new Map())).slice(3, 7)).toEqual([
      "stair:headline",
      "stair",
      "stair:warnings",
      "stair:units",
    ]);
    for (const s of st.steps) s.discard_warning = false;
    const std = ids(standardBlocks(build(st), new Map()));
    expect(std).not.toContain("stair:warnings");
    expect(std.slice(3, 6)).toEqual(["stair:headline", "stair", "stair:units"]);
  });

  it("표 행 모델은 화면 표와 같은 열·형식", () => {
    const st = structuredClone(golden);
    st.steps[0] = { ...st.steps[0], error_rate: 0.0004 };
    const m = buildStairRows(st);
    expect(m.columns).toEqual(Object.values(ko.report.stair.cols));
    expect(m.rows).toHaveLength(st.steps.length);
    expect(m.rows[0].cells[7]).toBe("<0.1%");
    expect(m.rows[0].cells).toHaveLength(12);
  });

  it("「새 연결」 칸: 수, 키 없음 「—」, 숫자를 안 보이는 계단 「—」", () => {
    const st = structuredClone(golden);
    st.steps[0] = { ...st.steps[0], connections_opened: 42 };
    delete st.steps[1].connections_opened;
    st.steps[2] = { ...st.steps[2], state: "partial", connections_opened: 7 };
    const rows = buildStairRows(st).rows;
    expect([0, 1, 2].map((i) => rows[i].cells[10])).toEqual(["42", "—", "—"]);
  });

  it("통과한 요청이 없는 계단(p99_us 0)은 p50·p95·p99 세 칸 모두 「—」 — 0을 찍지 않는다", () => {
    const st = structuredClone(golden);
    expect(showsNumbers(st.steps[0].state)).toBe(true);
    st.steps[0] = { ...st.steps[0], p50_us: 0, p95_us: 0, p99_us: 0, error_rate: 1 };
    const cells = buildStairRows(st).rows[0].cells;
    expect(cells.slice(4, 7)).toEqual(["—", "—", "—"]);
    // 응답 시간 말고는 그대로 — 처리량·오류율 칸은 숫자.
    expect(cells[3]).not.toBe("—");
    expect(cells[7]).toBe("100.0%");
  });
});

describe("StairPrintTable 폭 다듬기", () => {
  const renderTable = (st: StairReport) =>
    render(<StairPrintTable stair={st} from={0} to={st.steps.length} />).container;

  it("머리글의 단위는 아래 줄 small, 단위 없는 머리글에는 small이 없다", () => {
    const heads = [...renderTable(golden).querySelectorAll("th")];
    expect(
      heads.map((th) => [
        th.firstChild?.textContent,
        th.querySelector("small")?.textContent ?? null,
      ]),
    ).toEqual([
      ["#", null],
      ["목표", "iter/s"],
      ["달성", "iter/s"],
      ["처리량", "req/s"],
      ["p50", null],
      ["p95", null],
      ["p99", null],
      ["오류율", null],
      ["dropped", null],
      ["측정 구간", null],
      ["새 연결", null],
      ["판정", null],
    ]);
  });

  it("측정 구간 칸은 두 줄(br 하나, 글자는 그대로), 「—」 칸에는 br이 없다", () => {
    const st = structuredClone(golden);
    st.steps[1] = { ...st.steps[1], state: "partial" };
    const rows = [...renderTable(st).querySelectorAll("tbody tr")];
    const cells = buildStairRows(st).rows;
    const measured = rows[0].querySelectorAll("td")[9];
    expect(measured.querySelectorAll("br")).toHaveLength(1);
    expect(measured.textContent).toBe(cells[0].cells[9]);
    expect(measured.firstChild?.textContent?.endsWith("–")).toBe(true);
    const unmeasured = rows[1].querySelectorAll("td")[9];
    expect(unmeasured.textContent).toBe("—");
    expect(unmeasured.querySelector("br")).toBeNull();
  });

  it("판정 칸은 마지막이고 색 클래스가 거기 있다", () => {
    const st = structuredClone(golden);
    st.steps[0] = { ...st.steps[0], state: "saturated" };
    const tds = renderTable(st).querySelector("tbody tr")!.querySelectorAll("td");
    expect(tds).toHaveLength(12);
    expect(tds[11]).toHaveClass("p-bad");
    expect(tds[11].querySelector(".p-status")?.textContent).toBe("포화");
    expect([...tds].slice(0, 11).some((td) => td.classList.contains("p-bad"))).toBe(false);
  });
});

describe("PrintDocument 계단", () => {
  async function renderKind(doc: PrintDoc, kind: "standard" | "summary") {
    const utils = render(
      <div className="p-root">
        <PrintDocument doc={doc} kind={kind} />
      </div>,
    );
    const root = utils.container.querySelector(".p-doc") as HTMLElement;
    await waitFor(() => expect(root).toHaveAttribute("data-layout-ready", "true"));
    return utils;
  }

  it("standard: 머리말 문장과 50행 표가 모두 그려진다", async () => {
    const st = bigStair(50);
    await renderKind(build(st), "standard");
    for (const line of headlineText(st))
      expect(screen.getAllByText(line).length).toBeGreaterThan(0);
    const table = screen.getByRole("table", { name: ko.report.stair.tableLabel });
    expect(within(table).getAllByRole("row")).toHaveLength(51);
  });

  it("standard: 계단 표 열 12개의 폭 합은 본문 폭 180mm", async () => {
    await renderKind(build(golden), "standard");
    const table = screen.getAllByRole("table", { name: ko.report.stair.tableLabel })[0];
    const widths = [...table.querySelectorAll("col")].map((c) => {
      expect(c.style.width).toMatch(/mm$/);
      return parseFloat(c.style.width);
    });
    expect(widths).toHaveLength(12);
    expect(widths.reduce((a, b) => a + b, 0)).toBeCloseTo(180, 6);
  });

  it("standard: 계단 표 제목은 1절 아래 소제목 「계단 부하 판정 결과」(h3, 「단계별 결과」와 헷갈리지 않게)", async () => {
    await renderKind(build(golden), "standard");
    const h = screen.getAllByRole("heading", { level: 3, name: "계단 부하 판정 결과" });
    expect(h.length).toBeGreaterThan(0);
    expect(screen.queryByRole("heading", { level: 2, name: /계단/ })).toBeNull();
    expect(document.body.textContent).not.toContain("계단별 결과");
  });

  it("standard: 화면처럼 안내 줄 둘(t0 추정·예전 부하기)과 표 아래 단위 안내", async () => {
    const st = structuredClone(golden);
    st.notes = { t0_estimated: true, open_loop_unknown: true };
    await renderKind(build(st), "standard");
    expect(screen.getAllByText(ko.report.stair.noteT0).length).toBeGreaterThan(0);
    expect(screen.getAllByText(ko.report.stair.noteOpenLoopUnknown).length).toBeGreaterThan(0);
    expect(screen.getAllByText(ko.report.stair.unitsNote).length).toBeGreaterThan(0);
  });

  it("standard: 안내 줄은 notes가 꺼져 있으면 없다", async () => {
    const st = structuredClone(golden);
    st.notes = { t0_estimated: false, open_loop_unknown: false };
    await renderKind(build(st), "standard");
    expect(screen.queryByText(ko.report.stair.noteT0)).toBeNull();
    expect(screen.queryByText(ko.report.stair.noteOpenLoopUnknown)).toBeNull();
  });

  it("summary: 머리말 한 줄 + 안내, 계단 표 없음", async () => {
    const st = structuredClone(golden);
    await renderKind(build(st), "summary");
    expect(screen.getAllByText(headlineText(st)[0]).length).toBeGreaterThan(0);
    expect(screen.getByText(ko.print.stair.summaryNote)).toBeInTheDocument();
    expect(screen.queryByRole("table", { name: ko.report.stair.tableLabel })).toBeNull();
  });

  it("standard: ⚠ 버림 부족 문구가 화면과 같은 형식으로 그려진다", async () => {
    const st = structuredClone(golden);
    st.steps[1] = { ...st.steps[1], discard_warning: true, head_p99_ratio: 2.5 };
    await renderKind(build(st), "standard");
    expect(
      screen.getByText(ko.report.stair.discardWarning(2, "2.5", st.config.discard_seconds)),
    ).toBeInTheDocument();
  });

  it("summary: 슬롯 부족 의심이면 머리말 첫 줄 + 슬롯 경고 줄, 아니면 첫 줄 + 안내만", async () => {
    const slotLine = (st: StairReport) =>
      headlineParts(st).lines.find((l) => l.kind === "slot")!.text;
    const st = structuredClone(golden);
    st.slot_limited_targets = [300];
    st.max_in_flight = 8;
    const first = await renderKind(build(st), "summary");
    expect(screen.getByText(slotLine(st))).toBeInTheDocument();
    first.unmount();
    const plain = structuredClone(golden);
    plain.slot_limited_targets = [];
    await renderKind(build(plain), "summary");
    expect(screen.queryByText(/동시 실행 한도/)).toBeNull();
  });
});

describe("자동 정지 인쇄 (stage-auto-stop)", () => {
  it("정지 기록 있는 계단: stair:stop이 머리말 앞 (standard·summary 전 단계)", () => {
    const doc = build(autoStopGolden);
    const std = ids(standardBlocks(doc, new Map()));
    expect(std.slice(0, 6)).toEqual([
      "header",
      "verdict:full",
      "kpis",
      "stair:stop",
      "stair:headline",
      "stair",
    ]);
    for (let l = 0; l <= 8; l++) {
      const sum = ids(summaryBlocks(doc, new Map(), l as LadderLevel));
      expect(sum.indexOf("stair:stop")).toBe(sum.indexOf("stair:headline:short") - 1);
      expect(sum.indexOf("stair:stop")).toBeGreaterThan(0);
    }
  });

  it("보류만 있는 기록도 stair:stop(회색 줄), 기록 없으면 블록 없음", () => {
    const st = structuredClone(autoStopGolden);
    st.auto_stop = { stop: null, suspended_seconds: 4 };
    expect(ids(standardBlocks(build(st), new Map()))).toContain("stair:stop");
    st.auto_stop = { stop: null, suspended_seconds: 0 };
    expect(ids(standardBlocks(build(st), new Map()))).not.toContain("stair:stop");
  });

  it("자동 정지 없는 계단 run 블록 id == 변경 전 실측 리터럴", () => {
    const doc = build(golden);
    expect(ids(standardBlocks(doc, new Map()))).toEqual([
      "header",
      "verdict:full",
      "kpis",
      "stair:headline",
      "stair",
      "stair:warnings",
      "stair:units",
      "table",
      "legend:full",
      "chart",
      "conditions",
      "glossary",
      "signature",
    ]);
    expect(ids(summaryBlocks(doc, new Map(), 0))).toEqual([
      "header",
      "verdict:full",
      "kpis",
      "stair:headline:short",
      "table",
      "legend:full",
    ]);
    expect(ids(summaryBlocks(doc, new Map(), 8))).toEqual([
      "header",
      "verdict:short",
      "kpis",
      "stair:headline:short",
      "table",
      "legend:short",
    ]);
  });

  it("행 상태: partial·skipped는 숫자 칸 「—」, 문구는 화면과 같다", () => {
    const m = buildStairRows(autoStopGolden);
    for (const r of m.rows.filter((x) => x.state === "partial" || x.state === "skipped")) {
      expect(r.cells.slice(2, 11)).toEqual(Array(9).fill("—"));
      expect(r.reasons).toEqual(reasonTexts(autoStopGolden, autoStopGolden.steps[r.index]));
    }
    expect(m.rows.map((r) => r.state)).toContain("partial");
    expect(m.rows.map((r) => r.state)).toContain("skipped");
    expect(m.rows[4].cells[11]).toBe(stateLabel("partial"));
    expect(m.rows[5].cells[11]).toBe(stateLabel("skipped"));
  });

  it("emergency_stopped 행도 숫자 칸 「—」", () => {
    const st = structuredClone(autoStopGolden);
    st.steps[2] = { ...st.steps[2], state: "emergency_stopped" };
    expect(buildStairRows(st).rows[2].cells.slice(2, 11)).toEqual(Array(9).fill("—"));
  });

  it("그려진 정지 줄 = stopLineText(clockText(stopped_at_ms)), 보류만이면 suspendedLineText", async () => {
    const stop = autoStopGolden.auto_stop!.stop!;
    const text = stopLineText(autoStopGolden, clockText(stop.stopped_at_ms))!;
    const a = render(
      <div className="p-root">
        <PrintDocument doc={build(autoStopGolden)} kind="standard" />
      </div>,
    );
    await waitFor(() =>
      expect(a.container.querySelector(".p-doc")).toHaveAttribute("data-layout-ready", "true"),
    );
    expect(screen.getAllByText(text).length).toBeGreaterThan(0);
    a.unmount();
    const st = structuredClone(autoStopGolden);
    st.auto_stop = { stop: null, suspended_seconds: 4 };
    const b = render(
      <div className="p-root">
        <PrintDocument doc={build(st)} kind="summary" />
      </div>,
    );
    await waitFor(() =>
      expect(b.container.querySelector(".p-doc")).toHaveAttribute("data-layout-ready", "true"),
    );
    const line = screen.getAllByText(suspendedLineText(st)!);
    expect(line.length).toBeGreaterThan(0);
    // 옅은 회색(p-muted, 대비 ~2.2:1)이 아니라 다른 인쇄 각주와 같은 p-note.
    expect(line[0]).toHaveClass("p-note");
    expect(line[0]).not.toHaveClass("p-muted");
  });
});

describe("즉시 정지의 한계 구간 인쇄 (field-report-1-4)", () => {
  const FIRST = "포화 의심 — 한계는 500~600 iter/s 사이 · 마지막 정상 500 iter/s";
  const SECOND =
    "600 iter/s 계단으로 올리는 중 무너져 자동 정지했습니다. 이 계단 하나만으로는 포화로 확정하지 않습니다.";

  /** (다): 600 계단으로 올리는 중 처음 무너짐. */
  function firstCollapse(): StairReport {
    const st = structuredClone(golden);
    st.headline = {
      kind: "unconfirmed",
      saturated_target: 600,
      last_ok_target: 500,
      through_target: null,
      first_fail_hint: false,
      limit: {
        above: 500,
        below: 600,
        stop_target: 600,
        stop_phase: "ramp",
        confirmed: false,
        next: false,
        slot_target: null,
      },
    };
    st.steps[5] = { ...st.steps[5], state: "emergency_stopped", reasons: [] };
    st.steps[6] = { ...st.steps[6], state: "skipped", reasons: [] };
    return st;
  }

  async function ready(st: StairReport, kind: "standard" | "summary") {
    const utils = render(
      <div className="p-root">
        <PrintDocument doc={build(st)} kind={kind} />
      </div>,
    );
    await waitFor(() =>
      expect(utils.container.querySelector(".p-doc")).toHaveAttribute("data-layout-ready", "true"),
    );
    return utils.container;
  }

  it("「▼ 포화 의심 시작」은 즉시 정지한 행에 붙는다", async () => {
    const m = buildStairRows(firstCollapse());
    expect(m.rows.map((r) => r.mark)).toEqual([
      null,
      null,
      null,
      null,
      "lastOk",
      "suspectStart",
      null,
    ]);
    const c = await ready(firstCollapse(), "standard");
    const marks = [...c.querySelectorAll(".p-doc .p-stair-mark")].filter(
      (e) => e.textContent === "▼ 포화 의심 시작",
    );
    expect(marks.length).toBeGreaterThan(0);
    for (const mark of marks) expect(mark.closest("tr")!.textContent).toContain("즉시 정지");
  });

  it("표준판은 첫 줄과 둘째 줄, 요약판은 구간이 든 첫 줄만", async () => {
    const std = await ready(firstCollapse(), "standard");
    expect(std.textContent).toContain(FIRST);
    expect(std.textContent).toContain(SECOND);
    const sum = await ready(firstCollapse(), "summary");
    expect(sum.textContent).toContain(FIRST);
    expect(sum.textContent).not.toContain(SECOND);
  });
});

describe("계단 사용 피드백 (stair-feedback §B101)", () => {
  async function renderReady() {
    const utils = render(
      <div className="p-root">
        <PrintDocument doc={build(golden)} kind="standard" />
      </div>,
    );
    const root = utils.container.querySelector(".p-doc") as HTMLElement;
    await waitFor(() => expect(root).toHaveAttribute("data-layout-ready", "true"));
  }
  it("첫 쪽 지표 칸은 전체 평균이 아니라 계단 값", () => {
    const doc = build(golden);
    expect(doc.kpis.map((k) => k.label)).toEqual([
      "마지막 정상 계단",
      "그 계단의 처리량",
      "그 계단의 95% 응답 시간",
      "포화 시작",
    ]);
    expect(build().kpis.map((k) => k.key)).toEqual(["rps", "mean", "p95", "errorRate"]);
  });

  it("요약 문장: 계단 문장이 run 전체 평균 문장을 대신하고 요약판에도 남는다", () => {
    const doc = build(golden);
    expect(doc.lines).toEqual([
      {
        kind: "stair",
        text: "목표 600 iter/s 계단부터 포화했고, 마지막 정상 계단은 500 iter/s입니다(처리량 500 req/s · 95% 응답 시간 8 ms).",
      },
    ]);
    expect(shortSummary(doc.lines)).toHaveLength(1);
    expect(build().lines.map((l) => l.kind)).toEqual(["fallback"]);
  });

  it("지표 칸이 계단 값이면 처리량·응답 시간 판정 기준은 「그 밖의 기준」 표로 간다", () => {
    const spec = { metric: "rps", op: "min" as const, threshold: 5, target: null };
    const row = { metric: "rps", threshold: 5, actual: 1, passed: false };
    const matched = [{ spec, row }] as unknown as Parameters<typeof otherCriteriaRows>[0];
    const box = { kind: "fail" } as unknown as Parameters<typeof otherCriteriaRows>[1];
    expect(otherCriteriaRows(matched, box, (x) => x)).toEqual([]);
    expect(otherCriteriaRows(matched, box, (x) => x, { cards: false })).toHaveLength(1);
  });

  it("표 행 표시: 마지막 정상 행과 포화 시작 행", () => {
    const rows = buildStairRows(golden).rows;
    expect(rows.map((r) => r.mark)).toEqual([null, null, null, null, "lastOk", "satStart", null]);
    const un = structuredClone(golden);
    un.headline = { ...un.headline, kind: "unconfirmed" };
    un.steps[5] = { ...un.steps[5], state: "unconfirmed" };
    expect(buildStairRows(un).rows[5].mark).toBe("suspectStart");
  });

  it("인쇄 표: 포화 시작 행에 경계 클래스·꼬리표, 포화 행에 바탕 클래스", async () => {
    await renderReady();
    const table = screen.getAllByRole("table", { name: "계단 표" })[0];
    const trs = within(table).getAllByRole("row").slice(1);
    expect(trs[5].className).toContain("p-stair-row--start");
    expect(trs[5].className).toContain("p-stair-row--bad");
    expect(trs[6].className).toContain("p-stair-row--bad");
    expect(trs[6].className).not.toContain("p-stair-row--start");
    expect(trs[4].className).toBe("p-stair-row--lastok");
    expect(trs[0].className).toBe("");
    expect(within(trs[5]).getByText("▼ 여기부터 포화")).toBeInTheDocument();
    expect(within(trs[4]).getByText("▲ 마지막 정상")).toBeInTheDocument();
  });

  it("머리말에 상승·유지·버림 시간과 가장 가파른 상승", async () => {
    await renderReady();
    expect(
      screen.getAllByText(
        "계단마다 상승 1초 · 유지 25초(앞 5초 버림) · 가장 가파른 상승 600 → 1,000 iter/s (초당 +400)",
      ).length,
    ).toBeGreaterThan(0);
  });
});
