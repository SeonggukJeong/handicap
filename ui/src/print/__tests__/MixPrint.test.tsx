import { describe, expect, it, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import type { Report, Run } from "../../api/schemas";
import { MIX_COLORS } from "../../components/run/mix/mixPlan";
import { mixReportFixture, type MixFixture } from "../../report/__tests__/mixFixture";
import { PrintDocument } from "../PrintDocument";
import {
  buildPrintDoc,
  standardBlocks,
  summaryBlocks,
  type PrintDoc,
  type PrintKind,
} from "../buildPrintDoc";
import { PX_PER_MM } from "../paginate";

const T0 = 1_000_000;
const profile = {
  vus: 10,
  ramp_up_seconds: 0,
  duration_seconds: 20,
  loop_breakdown_cap: 256,
  http_timeout_seconds: 30,
};
const URLS = ["https://api.example.com/items", "https://api.example.com/orders"];

function docOf(f: MixFixture = mixReportFixture(), urls = URLS): PrintDoc {
  const yaml =
    "version: 1\nname: 주문\nsteps:\n" +
    ["a", "b"]
      .map(
        (id, i) =>
          `  - id: ${id}\n    name: ${JSON.stringify(["목록 조회", "구매하기"][i])}\n    request:\n      method: GET\n      url: ${JSON.stringify(urls[i])}\n`,
      )
      .join("");
  const step = (step_id: string, count: number, errors: number) => ({
    step_id,
    count,
    error_count: errors,
    status_counts: { "200": count },
    p50_ms: 10,
    p95_ms: 50,
    p99_ms: 90,
  });
  const report: Report = {
    scenario_yaml: yaml,
    summary: {
      count: 350,
      errors: 6,
      rps: 17.5,
      duration_seconds: 20,
      mean_ms: 20,
      p50_ms: 15,
      p95_ms: 80,
      p99_ms: 120,
    },
    windows: [],
    steps: [step("a", 200, 0), step("b", 150, 6)],
    status_distribution: {},
    verdict: null,
    latency: null,
    ...f,
  };
  const run: Run = {
    id: f.run.id,
    scenario_id: f.run.scenario_id,
    scenario_yaml: yaml,
    status: "completed",
    profile: profile as Run["profile"],
    env: null,
    started_at: T0,
    ended_at: T0 + 20_000,
    created_at: T0,
    message: null,
    verdict: null,
    last_metric_ts: null,
    label: null,
  };
  return buildPrintDoc({ run, report, fallbackScenarioName: null, now: T0 });
}

function renderDoc(doc: PrintDoc, kind: PrintKind = "standard") {
  const { container } = render(
    <div className="p-root">
      <PrintDocument doc={doc} kind={kind} />
    </div>,
  );
  const root = container.querySelector(".p-doc") as HTMLElement;
  const ready = () => waitFor(() => expect(root).toHaveAttribute("data-layout-ready", "true"));
  return { container, ready };
}

/** jsdom에는 배치가 없다 — data-measure가 붙은 요소의 높이(mm)를 정해 준다. */
function spyHeights(mmFor: (id: string) => number) {
  return vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (
    this: HTMLElement,
  ) {
    const height = mmFor(this.getAttribute("data-measure") ?? "") * PX_PER_MM;
    return { height, width: 0, top: 0, left: 0, right: 0, bottom: height } as DOMRect;
  });
}

/** 블록을 만들 때 읽는 높이의 id. */
class ReadHeights extends Map<string, number> {
  readonly ids = new Set<string>();
  override get(id: string): number | undefined {
    this.ids.add(id);
    return super.get(id);
  }
}

const isMix = (id: string): boolean => id.startsWith("mix");

const headingsOf = (el: ParentNode): string[] =>
  [...el.querySelectorAll(".p-h2")].map((h) => h.textContent ?? "");

describe("인쇄 「요청별 목표와 실제」", () => {
  it("every_new_table_is_measured_and_paged", async () => {
    const doc = docOf();
    for (const kind of ["standard", "summary"] as const) {
      const read = new ReadHeights();
      if (kind === "standard") standardBlocks(doc, read);
      else for (const level of [0, 8] as const) summaryBlocks(doc, read, level);
      const wanted = [...read.ids].filter(isMix).sort();
      expect(wanted.length).toBeGreaterThan(0);

      const { container, ready } = renderDoc(doc, kind);
      const measured = [...container.querySelectorAll("[data-measure]")]
        .map((e) => e.getAttribute("data-measure") ?? "")
        .filter(isMix)
        .sort();
      expect(measured).toEqual(wanted);
      await ready();
      const titles = headingsOf(container);
      const mixTitles = [
        "3. 요청별 목표와 실제",
        "구간별 결과",
        "시간에 따른 목표와 실제",
        "목표와 다른 까닭",
      ];
      expect(titles.filter((t) => mixTitles.includes(t))).toEqual(
        kind === "standard" ? mixTitles : [],
      );
      expect(container.querySelectorAll(".p-steps")).toHaveLength(1);
    }
  });

  it("상세본의 표 셋과 그림, 설명", async () => {
    const { container, ready } = renderDoc(docOf());
    await ready();
    const cells = (name: string) =>
      within(screen.getByRole("table", { name }))
        .getAllByRole("row")
        .map((r) => [...r.children].map((c) => c.textContent));
    expect(cells("3. 요청별 목표와 실제")).toEqual([
      ["요청", "목표", "보냄", "차이", "오류", "p95"],
      ["목록 조회GET /items", "200", "200", "0", "0", "0.04초"],
      ["구매하기GET /orders", "160", "150", "−10", "6 (4%)", "0.21초"],
    ]);
    expect(cells("구간별 결과")).toEqual([
      ["구간", "목표", "보냄", "차이", "오류", "가장 느린 요청 · p95"],
      ["평상시 → 오픈0초 – 10초", "130", "130", "0", "0", "구매하기 · 0.09초"],
      ["오픈 → 마감10초 – 20초", "230", "220", "−10", "6 (2.7%)", "구매하기 · 0.21초"],
    ]);
    expect(cells("목표와 다른 까닭")).toEqual([
      ["요청", "목표", "숫자를 함께\n맞출 수 없음", "시작하지 못함", "흐름이 끊김", "보냄"],
      ["구매하기", "160", "–", "−5", "−5", "150"],
    ]);
    expect(container).toHaveTextContent("모든 요청을 합친 수입니다.");
    expect(container).not.toHaveTextContent("반복을 합쳤습니다");
    expect(container).toHaveTextContent(
      "점선은 목표, 실선은 실제입니다. 목표 건수가 많은 요청부터 6개까지 싣습니다. 세로 눈금은 요청마다 다릅니다.",
    );
    expect(container).toHaveTextContent(
      "시작하지 못함 — 시작할 차례에 흐름을 시작하지 못했습니다.",
    );
    const charts = screen.getAllByRole("img", { name: /목표와 실제$/ });
    expect(charts).toHaveLength(2);
    charts.forEach((c, i) => {
      expect(c.querySelector(`path[stroke="${MIX_COLORS[i]}"]`)).not.toBeNull();
    });
  });

  it("그림이 여러 초를 묶었으면 그림 안내에 적는다", async () => {
    const caption = async (seconds: number) => {
      const f = mixReportFixture();
      f.request_mix.length_seconds = seconds;
      f.request_mix.points[2].at_seconds = seconds;
      f.run.ended_at = f.run.started_at! + seconds * 1000;
      const { container, ready } = renderDoc(docOf(f));
      await ready();
      return [...container.querySelectorAll(".p-mix-caption--charts")].map((p) => p.textContent);
    };
    const always =
      "점선은 목표, 실선은 실제입니다. 목표 건수가 많은 요청부터 6개까지 싣습니다. 세로 눈금은 요청마다 다릅니다.";
    // 그림 안이 416칸이라 416초까지는 한 칸이 1초다.
    expect(await caption(416)).toEqual([always]);
    expect(await caption(417)).toEqual([
      `${always} 실행이 길어 2초씩 묶어 그렸습니다. 요청 수와 오류 수는 초당 평균, 응답 시간은 그 사이 가장 느린 초의 p95입니다.`,
    ]);
  });

  it("반복한 run은 구간별 결과에 합친 횟수를 적는다", async () => {
    const f = mixReportFixture();
    const { container, ready } = renderDoc(
      docOf({ ...f, request_mix: { ...f.request_mix, repeat: 3 } }),
    );
    await ready();
    expect(container).toHaveTextContent("모든 요청을 합친 수입니다. 3번 반복을 합쳤습니다.");
  });

  it("합친 줄은 이름 뒤에 「외 N개」", async () => {
    const f = mixReportFixture();
    const [a, b] = f.request_mix.rows;
    const merged = {
      ...a,
      row: {
        steps: [
          { id: "a", name: "목록 조회" },
          { id: "c", name: "목록 더 보기" },
        ],
      },
    };
    const { ready } = renderDoc(
      docOf({ ...f, request_mix: { ...f.request_mix, rows: [merged, b] } }),
    );
    await ready();
    const table = screen.getByRole("table", { name: "3. 요청별 목표와 실제" });
    expect(within(table).getByText("목록 조회 외 1개")).toBeInTheDocument();
  });

  it("표가 쪽을 넘으면 이어진 쪽에 제목을 다시 적고 문장은 한 번만 적는다", async () => {
    const f = mixReportFixture();
    const [row] = f.request_mix.rows;
    const n = 60;
    const doc = docOf({
      ...f,
      request_mix: {
        ...f.request_mix,
        rows: Array.from({ length: n }, (_, i) => ({
          ...row,
          row: { steps: [{ id: `x${i}`, name: `요청 ${i}` }] },
        })),
        segments: f.request_mix.segments.map((g) => ({
          ...g,
          rows: Array.from({ length: n }, () => g.rows[0]),
        })),
      },
    });
    const spy = spyHeights((id) => (id.startsWith("mix:row:") ? 10 : 5));
    try {
      const { container, ready } = renderDoc(doc);
      await ready();
      const titles = headingsOf(container).filter((t) => t.startsWith("3. "));
      expect(titles.length).toBeGreaterThan(2);
      expect(titles[0]).toBe("3. 요청별 목표와 실제");
      expect(new Set(titles.slice(1))).toEqual(new Set(["3. 요청별 목표와 실제 (이어짐)"]));
      const names = screen
        .getAllByRole("table", { name: "3. 요청별 목표와 실제" })
        .flatMap((t) => [...t.querySelectorAll("tbody tr")].map((r) => r.textContent));
      expect(names).toHaveLength(n);
      expect(screen.getAllByText(/^요청이 가장 몰린 구간은/)).toHaveLength(1);
    } finally {
      spy.mockRestore();
    }
  });

  it("print_address_is_redacted", async () => {
    const f = mixReportFixture();
    const [a, b] = f.request_mix.rows;
    const same = { ...b, row: { steps: [{ id: "b", name: "목록 조회" }] } };
    const doc = docOf({ ...f, request_mix: { ...f.request_mix, rows: [a, same] } }, [
      URLS[0],
      "https://user:SECRET@h/a?token=SECRET2",
    ]);
    for (const kind of ["standard", "summary"] as const) {
      const { container, ready } = renderDoc(doc, kind);
      await ready();
      expect(container).toHaveTextContent("「② 목록 조회」");
      if (kind === "standard") expect(container).toHaveTextContent("② 목록 조회GET /a?…");
      expect(container.innerHTML).not.toContain("SECRET");
    }
  });

  it("same_names_are_told_apart_by_number_everywhere", async () => {
    const f = mixReportFixture();
    const [a, b] = f.request_mix.rows;
    const rows = [a, b].map((r, i) => ({
      ...r,
      row: { steps: [{ id: ["a", "b"][i], name: "조회" }] },
    }));
    // 1,900자 주소이고 물음표 뒤만 다르다
    const path = "abcdefghi/".repeat(189);
    const doc = docOf({ ...f, request_mix: { ...f.request_mix, rows } }, [
      `https://h/${path}x?type=a`,
      `https://h/${path}x?type=b`,
    ]);
    const { container, ready } = renderDoc(doc);
    await ready();
    const names = (table: string) =>
      [...screen.getByRole("table", { name: table }).querySelectorAll("tbody b")].map(
        (n) => n.textContent,
      );
    expect(names("3. 요청별 목표와 실제")).toEqual(["① 조회", "② 조회"]);
    expect(names("목표와 다른 까닭")).toEqual(["② 조회"]);
    expect([...container.querySelectorAll(".p-mix-charts b")].map((n) => n.textContent)).toEqual([
      "① 조회",
      "② 조회",
    ]);
    const slowestCells = [
      ...screen.getByRole("table", { name: "구간별 결과" }).querySelectorAll("tbody tr"),
    ].map((r) => r.lastElementChild?.textContent);
    expect(slowestCells).toEqual(["② 조회 · 0.09초", "② 조회 · 0.21초"]);
    const lead = container.querySelector(".p-doc .p-mix-lead");
    expect(lead).toHaveTextContent("응답이 가장 느린 요청은 「② 조회」이고 p95는 0.21초입니다.");
    expect(lead).not.toHaveTextContent("abcdefghi");
    for (const small of container.querySelectorAll(".p-mix-address")) {
      expect(small.textContent!.length).toBe(114);
    }
  });

  it("address_never_cuts_a_placeholder", async () => {
    // 앞 67자 · 뒤 46자에서 자르면 {{userId}}와 {{orderId}}가 잘린다
    const url = `https://h/${"p".repeat(56)}/{{userId}}/${"m".repeat(40)}/{{orderId}}/${"q".repeat(38)}`;
    const { container, ready } = renderDoc(docOf(mixReportFixture(), [url, URLS[1]]));
    await ready();
    expect(container.querySelector(".p-doc .p-mix-address")).toHaveTextContent(
      `GET /${"p".repeat(56)}/…/${"q".repeat(38)}`,
    );
  });

  it("mixed_rows_say_what_they_count", async () => {
    const f = mixReportFixture();
    const [a, b] = f.request_mix.rows;
    const flow = { ...b, row: { flow: 1 }, started: 100, sent: 100, errors: undefined };
    const { container, ready } = renderDoc(
      docOf({
        ...f,
        request_mix: {
          ...f.request_mix,
          flows: [null, "구매 내역 보기"],
          rows: [{ ...a, started: 150, sent: 150 }, flow],
        },
      }),
    );
    await ready();
    const rows = screen
      .getByRole("table", { name: "목표와 다른 까닭" })
      .querySelectorAll("tbody tr");
    expect([...rows].map((r) => [...r.children].map((c) => c.textContent))).toEqual([
      ["목록 조회", "200", "–", "−50", "–", "150"],
      ["구매 내역 보기 (시작 횟수)", "160", "–", "−60", "–", "100"],
    ]);
    const requests = screen.getByRole("table", { name: "3. 요청별 목표와 실제" });
    expect(requests).not.toHaveTextContent("구매 내역 보기");
    expect(container).not.toHaveTextContent("목록 조회 (시작 횟수)");
  });

  it("요약본이 넘치면 짧은 문장을 싣는다", async () => {
    const spy = spyHeights((id) =>
      id === "kpis" ? 200 : id === "mix:summary" ? 60 : id === "mix:summary:short" ? 20 : 0,
    );
    try {
      const { container, ready } = renderDoc(docOf(), "summary");
      await ready();
      expect(container.querySelector(".p-doc .p-mix-lead")).toHaveTextContent(
        /^요청이 가장 몰린 구간은 「오픈 → 마감」입니다\. 이 구간에서 목표 230번 가운데 220번을 보냈고 오류는 6번\(2\.7%\)입니다\.$/,
      );
    } finally {
      spy.mockRestore();
    }
  });

  it("시작 횟수로 적은 run은 제목과 문장만 있다", async () => {
    const f = mixReportFixture();
    const [a, b] = f.request_mix.rows;
    const rows = [
      { ...a, row: { flow: 0 } },
      { ...b, row: { flow: 1 } },
    ];
    const { container, ready } = renderDoc(
      docOf({ ...f, request_mix: { ...f.request_mix, flows: ["둘러보기", "구매"], rows } }),
    );
    await ready();
    expect(headingsOf(container)).toContain("3. 요청별 목표와 실제");
    expect(container).toHaveTextContent(
      "목표를 요청이 아니라 시작 횟수로 적은 실행입니다. 목표 360번 가운데 355번 시작했습니다.",
    );
    expect(container.querySelectorAll(".p-mix")).toHaveLength(0);
  });

  it("요약본에는 문장만 있다", async () => {
    const { container, ready } = renderDoc(docOf(), "summary");
    await ready();
    expect(container).toHaveTextContent("요청이 가장 몰린 구간은 「오픈 → 마감」입니다.");
    expect(container.querySelectorAll(".p-mix")).toHaveLength(0);
    expect(screen.queryAllByRole("img", { name: /목표와 실제$/ })).toHaveLength(0);
  });
});
