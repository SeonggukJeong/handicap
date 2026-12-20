import { describe, expect, it } from "vitest";
import { ReportStepSchema } from "../schemas";

// body-check B1 R5: 리포트 스텝의 실패 응답 칸 집계(서버 `FailureFieldsReport`).
describe("ReportStep failure_fields wire", () => {
  const base = {
    step_id: "s1",
    count: 200,
    error_count: 10,
    status_counts: { "200": 200 },
    p50_ms: 48,
    p95_ms: 60,
    p99_ms: 70,
  };
  const counts = (codes: unknown[]) => ({
    codes,
    no_body: 1,
    not_json: 0,
    missing: 2,
    not_scalar: 0,
    other: 3,
  });
  const ff = (extra: Record<string, unknown>) => ({
    code_path: "$.code",
    message_path: "$.message",
    max_values: 100,
    max_chars: 200,
    ...extra,
  });

  it("네 메시지 상태와 처음 받은 것 세 갈래를 받는다", () => {
    const codes = [
      {
        value: "E1",
        truncated: false,
        count: 1,
        message: { state: "same", text: "M", truncated: true },
      },
      { value: "E2", truncated: true, count: 1, message: { state: "no_message" } },
      {
        value: "E3",
        truncated: false,
        count: 1,
        message: { state: "varies", first: { kind: "text", text: "X", truncated: false } },
      },
      {
        value: "E4",
        truncated: false,
        count: 1,
        message: { state: "varies", first: { kind: "no_message" } },
      },
      {
        value: "E5",
        truncated: false,
        count: 1,
        message: { state: "varies", first: { kind: "unrecorded" } },
      },
      { value: "E6", truncated: false, count: 1, message: { state: "unknown" } },
    ];
    const s = ReportStepSchema.parse({ ...base, failure_fields: ff({ counts: counts(codes) }) });
    expect(s.failure_fields?.counts?.codes).toHaveLength(6);
    expect(s.failure_fields?.counts?.codes[2].message).toEqual({
      state: "varies",
      first: { kind: "text", text: "X", truncated: false },
    });
  });

  it("메시지 칸을 고르지 않은 스텝 — message_path·message 키 없음", () => {
    const s = ReportStepSchema.parse({
      ...base,
      failure_fields: {
        code_path: "$.err",
        max_values: 100,
        max_chars: 200,
        counts: counts([{ value: "E", truncated: false, count: 4 }]),
      },
    });
    expect(s.failure_fields?.message_path).toBeUndefined();
    expect(s.failure_fields?.counts?.codes[0].message).toBeUndefined();
  });

  it("기록 없음은 counts: null", () => {
    const s = ReportStepSchema.parse({ ...base, failure_fields: ff({ counts: null }) });
    expect(s.failure_fields?.counts).toBeNull();
  });

  it("키 없는 스텝(옛 run·칸 안 고른 스텝)", () => {
    expect(ReportStepSchema.parse(base).failure_fields).toBeUndefined();
  });

  it("counts 키가 빠지면 거부(서버는 늘 싣는다)", () => {
    const { code_path, message_path, max_values, max_chars } = ff({});
    expect(() =>
      ReportStepSchema.parse({
        ...base,
        failure_fields: { code_path, message_path, max_values, max_chars },
      }),
    ).toThrow();
  });

  it("모르는 키 거부", () => {
    for (const bad of [
      ff({ counts: null, extra: 1 }),
      ff({ counts: { ...counts([]), extra: 1 } }),
      ff({ counts: counts([{ value: "E", truncated: false, count: 1, extra: 1 }]) }),
      ff({
        counts: counts([{ value: "E", truncated: false, count: 1, message: { state: "bogus" } }]),
      }),
      ff({
        counts: counts([
          {
            value: "E",
            truncated: false,
            count: 1,
            message: { state: "same", text: "M", truncated: false, x: 1 },
          },
        ]),
      }),
      ff({
        counts: counts([
          {
            value: "E",
            truncated: false,
            count: 1,
            message: { state: "varies", first: { kind: "other" } },
          },
        ]),
      }),
    ]) {
      expect(
        () => ReportStepSchema.parse({ ...base, failure_fields: bad }),
        JSON.stringify(bad),
      ).toThrow();
    }
  });

  it("음수·소수 건수 거부, null 칸 거부", () => {
    expect(() =>
      ReportStepSchema.parse({
        ...base,
        failure_fields: ff({ counts: { ...counts([]), other: -1 } }),
      }),
    ).toThrow();
    expect(() =>
      ReportStepSchema.parse({
        ...base,
        failure_fields: ff({ counts: counts([{ value: "E", truncated: false, count: 1.5 }]) }),
      }),
    ).toThrow();
    expect(() => ReportStepSchema.parse({ ...base, failure_fields: null })).toThrow();
  });
});
