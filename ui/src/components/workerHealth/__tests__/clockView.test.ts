import { describe, expect, it } from "vitest";
import type { WorkerHealthReport } from "../../../api/schemas";
import { clockBoxView, clockOffsetText, clockSpreadText } from "../clockView";

type W = WorkerHealthReport["workers"][number];

function w(off: number | null, err: number | null, hostname: string | null = "h", id = "w"): W {
  return {
    worker_id: id,
    hostname,
    state: "measured",
    cpu_count: null,
    total_mem_bytes: null,
    clock_offset_ms: off,
    clock_error_ms: err,
    overloaded_seconds: 0,
    delay_max_us: null,
    proc_cpu_max_permille: null,
    sys_cpu_max_permille: null,
    intervals: [],
  };
}
function wh(workers: W[]): WorkerHealthReport {
  return { workers } as unknown as WorkerHealthReport;
}

describe("clockOffsetText / clockSpreadText", () => {
  it.each([
    [2310, "+2.31초"],
    [2305, "+2.31초"],
    [-1050, "−1.05초"],
    [-1000, "−1.00초"],
    [1000, "+1.00초"],
    [999, "+999 ms"],
    [-999, "−999 ms"],
    [4, "+4 ms"],
    [-12, "−12 ms"],
    [0, "0 ms"],
  ])("offset %i", (ms, text) => {
    expect(clockOffsetText(ms)).toBe(text);
  });
  it("spread", () => {
    expect(clockSpreadText(2000)).toBe("2.00초");
    expect(clockSpreadText(6)).toBe("6 ms");
    expect(clockSpreadText(0)).toBe("0 ms");
  });
});

describe("clockBoxView", () => {
  it("none", () => {
    expect(clockBoxView(undefined)).toBeNull();
    expect(clockBoxView(wh([]))).toBeNull();
  });
  it("three workers", () => {
    const b = clockBoxView(wh([w(3, 2, "pc"), w(2000, 3), w(-1, 2)]))!;
    expect(b.summary).toBe("부하기 사이 최대 2.00초 (±5 ms)");
    expect(b.warn).toBe(true);
    expect(b.rows[0]).toEqual({ label: "부하기 1 · pc", offset: "+3 ms", err: "(±2 ms)" });
  });
  it("warn boundary 499/500", () => {
    expect(clockBoxView(wh([w(0, 1), w(499, 1)]))!.warn).toBe(false);
    expect(clockBoxView(wh([w(0, 1), w(500, 1)]))!.warn).toBe(true);
  });
  it("one known, one unknown", () => {
    const b = clockBoxView(wh([w(0, 1), w(null, null)]))!;
    expect(b.summary).toBe("부하기 1대 · 0 ms (±1 ms) · 잴 수 없는 부하기 1대는 빠짐");
    expect(b.warn).toBe(false);
  });
  it("two known, one unknown", () => {
    const b = clockBoxView(wh([w(0, 1), w(null, null), w(10, 2)]))!;
    expect(b.summary).toBe("부하기 사이 최대 10 ms (±3 ms) · 잴 수 없는 부하기 1대는 빠짐");
    expect(b.rows[1].offset).toBeNull();
    expect(b.rows[1].err).toBeNull();
  });
  it("all unknown", () => {
    const b = clockBoxView(wh([w(null, null), w(null, null)]))!;
    expect(b.summary).toBe("모두 모름 — 옛 버전 부하기");
    expect(b.warn).toBe(false);
  });
  it("spread_all_equal_uses_two_distinct_workers", () => {
    const b = clockBoxView(wh([w(5, 1), w(5, 2), w(5, 4)]))!;
    expect(b.summary).toBe("부하기 사이 최대 0 ms (±5 ms)");
    expect(b.warn).toBe(false);
  });
  it("label without hostname", () => {
    const b = clockBoxView(wh([w(1, 1), w(2, 1, null)]))!;
    expect(b.rows[1].label).toBe("부하기 2");
  });
});
