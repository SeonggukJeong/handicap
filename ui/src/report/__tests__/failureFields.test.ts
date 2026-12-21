import { describe, it, expect } from "vitest";
import {
  clipPrintValue,
  codesSummary,
  isLongValue,
  stepCodesView,
  visibleText,
  type StepCodesView,
} from "../failureFields";
import type { FailureFieldsReport } from "../../api/schemas";

type Counts = NonNullable<FailureFieldsReport["counts"]>;
const zero = { no_body: 0, not_json: 0, missing: 0, not_scalar: 0, other: 0 };
const row = (value: string, count: number) => ({ value, truncated: false, count });
function ff(counts: Partial<Counts> | null, extra: Partial<FailureFieldsReport> = {}) {
  return {
    code_path: "$.code",
    max_values: 100,
    max_chars: 200,
    counts: counts === null ? null : ({ codes: [], ...zero, ...counts } as Counts),
    ...extra,
  } as FailureFieldsReport;
}
type CountsView = Extract<StepCodesView, { kind: "counts" }>;
function counts(codes: number, unextracted = 0): CountsView {
  const v = stepCodesView({
    error_count: 1,
    failure_fields: ff({
      codes: Array.from({ length: codes }, (_, i) => row(`C${i}`, 10 - i)),
      not_json: unextracted,
    }),
  });
  return v as CountsView;
}

describe("stepCodesView", () => {
  it("view_null_and_unrecorded", () => {
    expect(stepCodesView({ error_count: 5 })).toBeNull();
    expect(stepCodesView({ error_count: 0, failure_fields: ff({}) })).toBeNull();
    const v = stepCodesView({ error_count: 5, failure_fields: ff(null) });
    expect(v).toEqual({ kind: "unrecorded", codePath: "$.code", maxValues: 100, maxChars: 200 });
    expect("messagePath" in (v as object)).toBe(false);
    const w = stepCodesView({
      error_count: 5,
      failure_fields: ff(null, { message_path: "$.msg" }),
    });
    expect(w).toMatchObject({ messagePath: "$.msg" });
  });
  it("view_counts", () => {
    const v = stepCodesView({
      error_count: 208,
      failure_fields: ff({
        codes: [row("E1001", 150), row("E2002", 40), row("E3003", 6)],
        not_json: 8,
        missing: 4,
      }),
    });
    expect(v?.kind).toBe("counts");
    const c = v as CountsView;
    expect(c.branches).toEqual([
      { branch: "not_json", count: 8 },
      { branch: "missing", count: 4 },
    ]);
    expect(c.unextracted).toBe(12);
    expect(c.other).toBe(0);
    expect(c.codes.map((r) => r.value)).toEqual(["E1001", "E2002", "E3003"]);
  });
});

describe("codesSummary", () => {
  it("summary_top_more", () => {
    const a = codesSummary(counts(5), 3);
    expect(a.top).toHaveLength(3);
    expect(a.more).toBe(2);
    expect(codesSummary(counts(2), 3).more).toBe(0);
    const z = codesSummary(counts(0, 12), 3);
    expect(z.top).toEqual([]);
    expect(z.unextracted).toBe(12);
  });
});

describe("visibleText", () => {
  it("visible_text_escapes", () => {
    expect(visibleText("E1\u202E00")).toBe("E1[U+202E]00");
    expect(visibleText("a\u200Bb")).toBe("a[U+200B]b");
    expect(visibleText("x\ny")).toBe("x[U+000A]y");
    expect(visibleText("\uFEFF")).toBe("[U+FEFF]");
    expect(visibleText("가나<b>")).toBe("가나<b>");
    expect(visibleText("😀")).toBe("😀");
    expect(visibleText("a\u0085b")).toBe("a[U+0085]b");
    expect(visibleText("\u{E0041}")).toBe("[U+E0041]");
    expect(visibleText("a\u2028b")).toBe("a[U+2028]b");
  });
});

describe("long and clip", () => {
  it("long_and_clip", () => {
    expect(isLongValue("a".repeat(120))).toBe(false);
    expect(isLongValue("a".repeat(121))).toBe(true);
    expect(isLongValue("가".repeat(121))).toBe(true);
    expect(clipPrintValue("A".repeat(24))).toBe("A".repeat(24));
    expect(clipPrintValue("A".repeat(25))).toBe("A".repeat(24) + "…");
    expect(clipPrintValue("😀".repeat(25))).toBe("😀".repeat(24) + "…");
  });
});
