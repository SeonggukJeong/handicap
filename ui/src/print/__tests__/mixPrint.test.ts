import { describe, expect, it } from "vitest";
import type { Report } from "../../api/schemas";
import { partsText } from "../../i18n/lineParts";
import { mixReportFixture, type MixFixture } from "../../report/__tests__/mixFixture";
import { stepNo } from "../format";
import { mixPrintModel, slowestText } from "../mixPrint";
import type { StepRow } from "../stepTable";

const stepRow = (stepId: string, requestLine: string | null, index: number) =>
  ({ stepId, requestLine, index, no: stepNo(index) }) as StepRow;
const STEPS = [stepRow("a", "GET /items", 0), stepRow("b", "POST /orders", 1)];

const modelOf = (f: MixFixture, steps = STEPS) => mixPrintModel(f as unknown as Report, steps)!;

/** 첫 요청과 같은 줄을 목표만 바꿔 늘어놓는다. */
function withTargets(targets: number[]): MixFixture {
  const f = mixReportFixture();
  const [row] = f.request_mix.rows;
  return {
    ...f,
    request_mix: {
      ...f.request_mix,
      rows: targets.map((target, i) => ({
        ...row,
        row: { steps: [{ id: `s${i}`, name: `요청 ${i}` }] },
        target,
      })),
      segments: f.request_mix.segments.map((g) => ({ ...g, rows: targets.map(() => g.rows[0]) })),
    },
  };
}

describe("mixPrintModel", () => {
  it("print_lead_uses_print_latency", () => {
    expect(partsText(modelOf(mixReportFixture()).lead)).toMatch(
      / 응답이 가장 느린 요청은 「구매하기」이고 p95는 0\.21초입니다\.$/,
    );
  });

  it("segment_row_names_the_slowest", () => {
    const { model } = modelOf(mixReportFixture());
    expect(slowestText(model, model.segments[1])).toBe("구매하기 · 0.21초");
    const none = {
      ...model.segments[1],
      cells: model.segments[1].cells.map((c) => ({ ...c, p95Us: null })),
    };
    expect(slowestText(model, none)).toBe("–");
  });

  it("chart_pairs", () => {
    // 목표가 가장 작은 2번만 빠진다
    expect(modelOf(withTargets([50, 60, 10, 70, 20, 30, 40])).charts).toEqual([
      [0, 1],
      [3, 4],
      [5, 6],
    ]);
    expect(modelOf(withTargets([1, 2, 3])).charts).toEqual([
      [0, 1],
      [2, null],
    ]);
  });

  it("주소는 단계별 표의 가린 주소이고, 못 찾으면 비운다", () => {
    const { model } = modelOf(mixReportFixture(), [STEPS[0]]);
    expect(model.requests.map((r) => r.address)).toEqual(["GET /items", null]);
  });

  it("same_names_get_the_step_number", () => {
    const f = mixReportFixture();
    const named = (steps: { id: string; name: string }[][]): MixFixture => ({
      ...f,
      request_mix: {
        ...f.request_mix,
        rows: f.request_mix.rows.map((r, i) => ({ ...r, row: { steps: steps[i] } })),
      },
    });
    const labels = (steps: { id: string; name: string }[][], rows = STEPS) =>
      modelOf(named(steps), rows).model.rows.map((r) => r.label);
    const [a, b] = [
      { id: "a", name: "조회" },
      { id: "b", name: "조회" },
    ];
    expect(labels([[a], [b]])).toEqual(["① 조회", "② 조회"]);
    expect(labels([[b], [a]])).toEqual(["② 조회", "① 조회"]);
    // 합친 줄은 첫 스텝의 번호
    const c = { id: "c", name: "조회" };
    const d = { id: "d", name: "조회" };
    const four = [...STEPS, stepRow("c", null, 2), stepRow("d", null, 24)];
    expect(
      labels(
        [
          [b, c],
          [d, a],
        ],
        four,
      ),
    ).toEqual(["② 조회 외 1개", "25. 조회 외 1개"]);
    // 겹치지 않거나 번호를 모르면 이름만
    expect(labels([[a], [b, c]])).toEqual(["조회", "조회 외 1개"]);
    expect(labels([[a], [b]], [])).toEqual(["조회", "조회"]);

    const m = modelOf(named([[a], [b]]));
    expect(partsText(m.lead)).toContain("응답이 가장 느린 요청은 「② 조회」이고");
    expect(slowestText(m.model, m.model.segments[1])).toBe("② 조회 · 0.21초");
  });

  it("request_mix가 없으면 null", () => {
    expect(
      mixPrintModel({ ...mixReportFixture(), request_mix: undefined } as never, []),
    ).toBeNull();
  });
});
