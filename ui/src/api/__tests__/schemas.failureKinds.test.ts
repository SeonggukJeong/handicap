import { describe, expect, it } from "vitest";
import { ReportStepSchema } from "../schemas";

describe("ReportStep failure_kinds wire", () => {
  const base = {
    step_id: "s1",
    count: 200,
    error_count: 196,
    status_counts: { "200": 200 },
    p50_ms: 48,
    p95_ms: 60,
    p99_ms: 70,
  };

  it("accepts a failure_kinds record", () => {
    const s = ReportStepSchema.parse({ ...base, failure_kinds: { body_check: 196 } });
    expect(s.failure_kinds).toEqual({ body_check: 196 });
  });

  it("accepts a step without the key", () => {
    expect(ReportStepSchema.parse(base).failure_kinds).toBeUndefined();
  });

  it("rejects null (server never sends null)", () => {
    expect(() => ReportStepSchema.parse({ ...base, failure_kinds: null })).toThrow();
  });
});
