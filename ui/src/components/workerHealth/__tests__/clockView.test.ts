import { describe, expect, it } from "vitest";
import type { WorkerHealthReport } from "../../../api/schemas";
import { ko } from "../../../i18n/ko";
import { CLOCK_WARN_MS, clockBoxView, clockOffsetText, clockSpreadText } from "../clockView";

type W = WorkerHealthReport["workers"][number];

function w(
  off: number | null,
  err: number | null,
  hostname: string | null = "h",
  id = "w",
  state: W["state"] = "measured",
  applied: number | null = null,
): W {
  return {
    worker_id: id,
    hostname,
    state,
    cpu_count: null,
    total_mem_bytes: null,
    clock_offset_ms: off,
    clock_error_ms: err,
    clock_applied_ms: applied,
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
    expect(b.rows[0]).toEqual({
      label: "부하기 1 · pc",
      offset: "+3 ms",
      err: "(±2 ms)",
      unknown: null,
      recorded: false,
    });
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
  it("all unknown, all old", () => {
    const b = clockBoxView(wh([w(null, null, "h", "a", "old"), w(null, null, "h", "b", "old")]))!;
    expect(b.summary).toBe("모두 모름 — 옛 버전 부하기");
    expect(b.warn).toBe(false);
  });
  it("all unknown, mixed old and measured", () => {
    const b = clockBoxView(wh([w(null, null, "h", "a", "old"), w(null, null)]))!;
    expect(b.summary).toBe("모두 모름 — 재지 못함");
  });
  it("unknown reason follows state", () => {
    const b = clockBoxView(
      wh([
        w(null, null, "h", "a", "old"),
        w(null, null, "h", "b", "measured"),
        w(null, null, "h", "c", "pending"),
        w(1, 1),
      ]),
    )!;
    expect(b.rows.map((r) => r.unknown)).toEqual(["old", "unmeasured", "unmeasured", null]);
  });
  it("spread_all_equal_uses_two_distinct_workers", () => {
    const b = clockBoxView(wh([w(5, 1), w(5, 2), w(5, 4)]))!;
    expect(b.summary).toBe("부하기 사이 최대 0 ms (±6 ms)");
    expect(b.warn).toBe(false);
  });
  it("spread tie-break does not depend on input order", () => {
    const b = clockBoxView(wh([w(5, 4), w(5, 1), w(5, 2)]))!;
    expect(b.summary).toBe("부하기 사이 최대 0 ms (±6 ms)");
  });
  it("spread tie among min and max offsets takes the largest err", () => {
    const b = clockBoxView(wh([w(0, 1), w(0, 3), w(10, 2), w(10, 5)]))!;
    expect(b.summary).toBe("부하기 사이 최대 10 ms (±8 ms)");
  });
  it("warn text matches CLOCK_WARN_MS", () => {
    expect(ko.workerHealth.clockWarn).toContain(`${CLOCK_WARN_MS / 1000}초`);
  });
  it("label without hostname", () => {
    const b = clockBoxView(wh([w(1, 1), w(2, 1, null)]))!;
    expect(b.rows[1].label).toBe("부하기 2");
  });

  it("no_corrected_worker_matches_2a_output", () => {
    const b = clockBoxView(wh([w(3, 2, "pc"), w(2000, 3), w(-1, 2), w(null, null)]))!;
    expect(b.summary).toBe("부하기 사이 최대 2.00초 (±5 ms) · 잴 수 없는 부하기 1대는 빠짐");
    expect(b.warn).toBe(true);
    expect(b.corrected).toBe(false);
    expect(b.rows.every((r) => !r.recorded)).toBe(true);
  });
  it("recorded_column_follows_applied", () => {
    const b = clockBoxView(wh([w(3, 2, "h", "a", "measured", 0), w(5, 1)]))!;
    expect(b.rows.map((r) => r.recorded)).toEqual([true, false]);
    expect(b.corrected).toBe(true);
  });
  it("applied_only_row_shows_value_without_err", () => {
    const b = clockBoxView(wh([w(1, 1), w(null, null, "h", "b", "measured", 86400000)]))!;
    expect(b.rows[1].offset).toBe("+86400.00초");
    expect(b.rows[1].err).toBeNull();
    expect(b.rows[1].unknown).toBeNull();
    expect(b.rows[1].recorded).toBe(true);
    expect(b.summary).toContain(" · 잴 수 없는 부하기 1대는 빠짐");
  });
  it("residual_summary_appended_when_two_known", () => {
    const b = clockBoxView(
      wh([
        w(3, 2, "pc", "a", "measured", 0),
        w(2000, 3, "h", "b", "measured", 1997),
        w(-1, 2, "h", "c", "measured", 0),
      ]),
    )!;
    expect(b.summary).toBe("부하기 사이 최대 2.00초 (±5 ms) · 맞춘 뒤 남은 차이 4 ms");
    expect(b.warn).toBe(false);
  });
  it("residual_warn_boundary_499_500", () => {
    const at = (applied: number) =>
      clockBoxView(
        wh([w(0, 1, "h", "a", "measured", 0), w(1000, 1, "h", "b", "measured", applied)]),
      )!;
    expect(at(501).warn).toBe(false);
    expect(at(500).warn).toBe(true);
  });
  it("residual_needs_two_known", () => {
    const b = clockBoxView(
      wh([w(5, 1, "h", "a", "measured", 5), w(null, null, "h", "b", "measured", 86400000)]),
    )!;
    expect(b.summary).toBe("부하기 1대 · +5 ms (±1 ms) · 잴 수 없는 부하기 1대는 빠짐");
    expect(b.warn).toBe(false);
  });
  it("residual_mixed_uncorrected", () => {
    const b = clockBoxView(
      wh([w(3, 2, "h", "a", "measured", 0), w(2000, 3, "h", "b", "measured", 2000), w(1200, 1)]),
    )!;
    expect(b.summary).toBe("부하기 사이 최대 2.00초 (±5 ms) · 맞춘 뒤 남은 차이 1.20초");
    expect(b.warn).toBe(true);
  });
  it("summary_tail_order", () => {
    const b = clockBoxView(
      wh([
        w(3, 2, "h", "a", "measured", 0),
        w(2000, 3, "h", "b", "measured", 1990),
        w(null, null, "h", "c", "measured", 86400000),
      ]),
    )!;
    expect(b.summary).toBe(
      "부하기 사이 최대 2.00초 (±5 ms) · 맞춘 뒤 남은 차이 7 ms · 잴 수 없는 부하기 1대는 빠짐",
    );
  });
  it("applied_only_all_summary", () => {
    const b = clockBoxView(
      wh([w(null, null, "h", "a", "measured", 86400000), w(null, null, "h", "b", "measured", 0)]),
    )!;
    expect(b.summary).toBe(ko.workerHealth.clockAppliedOnly);
    expect(b.warn).toBe(false);
  });
});
