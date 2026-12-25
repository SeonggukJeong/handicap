import { describe, it, expect, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import { readFileSync } from "node:fs";
import nodePath from "node:path";
import { StairReportSchema, type StairReport, type StairStep } from "../../../../api/schemas";
import { StairResultSection } from "../StairResultSection";
import { headlineParts, saturationStartStep } from "../stairFormat";

// 곡선은 jsdom에서 크기가 0이라 그려지지 않는다 — 넘겨받은 startIndex만 본다.
const curveStart = vi.hoisted(() => vi.fn());
vi.mock("../StairCurveChart", () => ({
  StairCurveChart: (p: { startIndex?: number }) => {
    curveStart(p.startIndex);
    return null;
  },
}));

const golden = StairReportSchema.parse(
  JSON.parse(
    readFileSync(
      nodePath.resolve(__dirname, "../../../../../../testdata/stair_report_golden.json"),
      "utf8",
    ),
  ),
);

type Limit = NonNullable<StairReport["headline"]["limit"]>;
const BASE: Limit = {
  above: 500,
  below: 600,
  stop_target: 600,
  stop_phase: "ramp",
  confirmed: false,
  next: false,
  slot_target: null,
};

function mk(limit: Partial<Limit>, states: Record<number, StairStep["state"]> = {}): StairReport {
  const st = structuredClone(golden);
  const l = { ...BASE, ...limit };
  st.headline = {
    kind: l.confirmed ? "saturated" : "unconfirmed",
    saturated_target: l.below,
    last_ok_target: l.above,
    through_target: null,
    first_fail_hint: false,
    limit: l,
  };
  for (const [i, state] of Object.entries(states)) st.steps[Number(i)].state = state;
  return st;
}

// 행: 0=100 1=200 2=300 3=400 4=500 5=600 6=1000.
const confirmed = () =>
  mk({ confirmed: true, next: true, stop_target: 1000 }, { 6: "emergency_stopped" });
const slot = () =>
  mk(
    { below: 1000, stop_target: 1000, slot_target: 600 },
    { 5: "unconfirmed", 6: "emergency_stopped" },
  );
const first = () => mk({}, { 5: "emergency_stopped", 6: "skipped" });
const continued = () =>
  mk({ stop_target: 1000, next: true }, { 5: "unconfirmed", 6: "emergency_stopped" });

describe("saturationStartStep — 한계 구간", () => {
  it("(나)·(다)는 즉시 정지한 행", () => {
    expect(saturationStartStep(first())?.index).toBe(5);
    expect(saturationStartStep(slot())?.index).toBe(6);
  });
  it("(가)·(라)는 실패 계단 행", () => {
    expect(saturationStartStep(confirmed())?.index).toBe(5);
    expect(saturationStartStep(continued())?.index).toBe(5);
  });
});

describe("StairResultSection — 곡선 바탕 시작", () => {
  it("limit이 있으면 시작 행을 넘긴다", () => {
    curveStart.mockClear();
    render(<StairResultSection stair={slot()} />);
    expect(curveStart).toHaveBeenLastCalledWith(6);
  });
  it("limit이 없으면 넘기지 않는다", () => {
    curveStart.mockClear();
    render(<StairResultSection stair={golden} />);
    expect(curveStart).toHaveBeenLastCalledWith(undefined);
  });
});

describe("판정 상자", () => {
  it("(가) 빨강 상자, 둘째 줄은 첫 줄 바로 뒤이고 dropped 줄보다 앞", () => {
    render(<StairResultSection stair={confirmed()} />);
    const firstLine = screen.getByText(
      "포화 계단 600 iter/s · 마지막 정상 500 iter/s — 한계는 500~600 iter/s 사이",
    );
    const second = screen.getByText(
      "다음 계단(1000 iter/s)으로 올리는 중 정지 기준을 넘어 포화로 확정했습니다.",
    );
    expect(firstLine.nextElementSibling).toBe(second);
    expect(firstLine.parentElement).toHaveClass("bg-red-50");
    expect(headlineParts(confirmed()).lines.map((l) => l.kind)).toEqual([
      "limit",
      "knee",
      "spike",
      "dropped",
      "slot",
    ]);
  });

  it("(다) 주황 상자", () => {
    render(<StairResultSection stair={first()} />);
    const line = screen.getByText(
      "포화 의심 — 한계는 500~600 iter/s 사이 · 마지막 정상 500 iter/s",
    );
    expect(line.parentElement).toHaveClass("bg-amber-50");
    expect(
      screen.getByText(
        "600 iter/s 계단으로 올리는 중 무너져 자동 정지했습니다. 이 계단 하나만으로는 포화로 확정하지 않습니다.",
      ),
    ).toBeInTheDocument();
  });
});
