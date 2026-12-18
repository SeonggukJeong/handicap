import { readFileSync } from "node:fs";
import nodePath from "node:path";
import { describe, expect, it } from "vitest";
import {
  WorkerHealthReportSchema,
  type ReportBasis,
  type WorkerHealthReport,
} from "../../../api/schemas";
import { INTERVAL_ROWS_SHOWN, sectionView } from "../reportView";

const BASE: unknown = JSON.parse(
  readFileSync(
    nodePath.resolve(__dirname, "../../../../../testdata/worker_health_report.json"),
    "utf8",
  ),
);

type Raw = Record<string, unknown> & { workers: Record<string, unknown>[] };

function make(over: Record<string, unknown> = {}): WorkerHealthReport {
  const raw = { ...(structuredClone(BASE) as Raw), ...over };
  return WorkerHealthReportSchema.parse(raw);
}

function worker(
  id: string,
  state: "old" | "pending" | "measured",
  over: Record<string, unknown> = {},
) {
  return {
    worker_id: id,
    hostname: null,
    state,
    cpu_count: null,
    total_mem_bytes: null,
    clock_offset_ms: null,
    clock_error_ms: null,
    clock_applied_ms: null,
    overloaded_seconds: 0,
    delay_max_us: null,
    proc_cpu_max_permille: null,
    sys_cpu_max_permille: null,
    intervals: [],
    ...over,
  };
}

function interval(start: number, end: number, length: number, over: Record<string, unknown> = {}) {
  return {
    start_s: start,
    end_s: end,
    length_s: length,
    overloaded_seconds: length,
    cause: "load",
    delay_max_us: 0,
    proc_cpu_max_permille: null,
    sys_cpu_max_permille: null,
    swap_growth_bytes: null,
    ...over,
  };
}

function overloadedReport(workers: unknown[], over: Record<string, unknown> = {}) {
  return make({
    state: "measured",
    overloaded_seconds: 34,
    measured_seconds: 300,
    interval_count: 2,
    overloaded_seconds_in_window: undefined,
    workers,
    ...over,
  });
}

describe("sectionView", () => {
  it("키가 없으면 옛 run", () => {
    expect(sectionView(undefined, undefined)).toEqual({ kind: "none", reason: "oldRun" });
    expect(sectionView(undefined, undefined, false)).toEqual({ kind: "none", reason: "oldRun" });
  });

  it("부하를 시작하지 않은 run은 키가 없어도 notStarted", () => {
    expect(sectionView(undefined, undefined, true)).toEqual({
      kind: "none",
      reason: "notStarted",
    });
  });

  it("모든 부하기가 old일 때만 옛 부하기", () => {
    const wh = make({
      state: "none",
      overloaded_seconds: 0,
      workers: [worker("a", "old"), worker("b", "old")],
    });
    expect(sectionView(wh, undefined)).toEqual({ kind: "none", reason: "oldWorker" });
  });

  it("값을 못 보낸 새 부하기만 있는 run", () => {
    const wh = make({
      state: "none",
      origin_ts: 100,
      overloaded_seconds: 0,
      workers: [worker("a", "pending")],
    });
    expect(sectionView(wh, undefined)).toEqual({ kind: "noSeconds", reason: "inWindow" });
  });

  it("origin_ts가 null이면 기록되지 않은 run", () => {
    const wh = make({
      state: "none",
      origin_ts: null,
      overloaded_seconds: 0,
      workers: [worker("a", "pending")],
    });
    expect(sectionView(wh, undefined)).toEqual({ kind: "noSeconds", reason: "noWindow" });
  });

  it("measured_seconds 0", () => {
    const wh = make({ measured_seconds: 0, overloaded_seconds: 0 });
    expect(sectionView(wh, undefined)).toEqual({ kind: "noSeconds", reason: "inWindow" });
  });

  it("과부하 없음: 최대 값 셋", () => {
    const wh = make({
      state: "measured",
      overloaded_seconds: 0,
      interval_count: 0,
      workers: [
        worker("a", "measured", {
          delay_max_us: 6_200,
          proc_cpu_max_permille: 140,
          sys_cpu_max_permille: 330,
        }),
      ],
    });
    const v = sectionView(wh, undefined);
    expect(v).toMatchObject({
      kind: "ok",
      maxParts: ["부하기 처리 지연 최대 6.2ms", "부하기 CPU 최대 14%", "PC 전체 CPU 최대 33%"],
      partial: null,
    });
  });

  it("과부하 없음: 값이 없는 최대는 뺀다", () => {
    const wh = make({
      state: "measured",
      overloaded_seconds: 0,
      interval_count: 0,
      workers: [
        worker("a", "measured", { delay_max_us: 6_200 }),
        worker("b", "measured", { delay_max_us: 9_000, sys_cpu_max_permille: 400 }),
      ],
    });
    const v = sectionView(wh, undefined);
    expect(v).toMatchObject({
      kind: "ok",
      maxParts: ["부하기 처리 지연 최대 9.0ms", "PC 전체 CPU 최대 40%"],
    });
    const none = make({
      state: "measured",
      overloaded_seconds: 0,
      interval_count: 0,
      workers: [worker("a", "measured")],
    });
    expect(sectionView(none, undefined)).toMatchObject({ kind: "ok", maxParts: [] });
  });

  it("과부하: 머리 문장", () => {
    const v = sectionView(overloadedReport([worker("a", "measured")]), undefined);
    expect(v).toMatchObject({
      kind: "overloaded",
      head: "부하기 과부하 구간 2곳 · 모두 34초 (측정한 5분의 11%)",
      inWindow: null,
      originNote: null,
    });
  });

  it("유지 구간 기준: 측정 구간 안 + 0초 안내", () => {
    const wh = overloadedReport([worker("a", "measured")], {
      overloaded_seconds_in_window: 52,
      origin_ts: 100,
    });
    const basis = {
      selected: "steady",
      window: { start_ms: 160_000, end_ms: 200_000, measured_seconds: 40 },
    } as unknown as ReportBasis;
    expect(sectionView(wh, basis)).toMatchObject({
      kind: "overloaded",
      inWindow: "이 가운데 측정 구간 안: 52초",
      originNote: "구간의 초는 실행 시작부터 셉니다. 측정 구간은 60초부터입니다.",
    });
  });

  it("전체 기준이면 안내가 없다", () => {
    const wh = overloadedReport([worker("a", "measured")], { origin_ts: 100 });
    const basis = {
      selected: "whole",
      window: { start_ms: 160_000, end_ms: 200_000, measured_seconds: 40 },
    } as unknown as ReportBasis;
    expect(sectionView(wh, basis)).toMatchObject({ kind: "overloaded", originNote: null });
  });

  it("구간은 긴 순 · 같으면 이른 순", () => {
    const wh = overloadedReport([
      worker("a", "measured", {
        intervals: [interval(50, 63, 14), interval(10, 29, 20), interval(5, 18, 14)],
      }),
    ]);
    const v = sectionView(wh, undefined);
    if (v.kind !== "overloaded") throw new Error("overloaded가 아니다");
    expect(v.rows.map((r) => [r.interval, r.length])).toEqual([
      ["10초 – 29초", "20초"],
      ["5초 – 18초", "14초"],
      ["50초 – 63초", "14초"],
    ]);
    expect(INTERVAL_ROWS_SHOWN).toBe(10);
  });

  it("길이와 시작이 같으면 부하기 자리 순", () => {
    const wh = overloadedReport([
      worker("a", "measured", { intervals: [interval(5, 9, 5)] }),
      worker("b", "measured", { intervals: [interval(5, 9, 5)] }),
    ]);
    const v = sectionView(wh, undefined);
    if (v.kind !== "overloaded") throw new Error("overloaded가 아니다");
    expect(v.rows.map((r) => r.workerId)).toEqual(["a", "b"]);
    expect(v.rows.map((r) => r.key)).toEqual(["a:5", "b:5"]);
    expect(v.multi).toBe(true);
  });

  it("1초짜리 구간", () => {
    const wh = overloadedReport([
      worker("a", "measured", { intervals: [interval(42, 42, 1, { swap_growth_bytes: null })] }),
    ]);
    const v = sectionView(wh, undefined);
    if (v.kind !== "overloaded") throw new Error("overloaded가 아니다");
    expect(v.rows[0]).toMatchObject({ interval: "42초", length: "1초", swapGrowth: "—" });
  });

  it("일부만 측정", () => {
    const wh = overloadedReport(
      [worker("a", "measured"), worker("b", "pending"), worker("c", "measured")],
      { state: "partial" },
    );
    const v = sectionView(wh, undefined);
    expect(v).toMatchObject({ kind: "overloaded", partial: { total: 3, unmeasured: 1 } });
  });

  it("그림을 고를 부하기는 과부하 초 많은 순, measured만", () => {
    const wh = overloadedReport([
      worker("a", "measured", { overloaded_seconds: 3 }),
      worker("b", "pending"),
      worker("c", "measured", { overloaded_seconds: 20 }),
      worker("d", "measured", { overloaded_seconds: 3 }),
    ]);
    const v = sectionView(wh, undefined);
    if (v.kind !== "overloaded") throw new Error("overloaded가 아니다");
    expect(v.chartWorkers.map((w) => [w.workerId, w.label, w.overloadedSeconds])).toEqual([
      ["c", "부하기 3", 20],
      ["a", "부하기 1", 3],
      ["d", "부하기 4", 3],
    ]);
  });
});
