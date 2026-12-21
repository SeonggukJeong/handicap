import { describe, expect, it } from "vitest";
import { buildStepTable } from "../stepTable";
import type { ScenarioFacts } from "../scenarioFacts";
import type { Report } from "../../api/schemas";

type RS = Report["steps"][number];

const rs = (id: string, over: Partial<RS>): RS => ({
  step_id: id,
  count: 10,
  error_count: 0,
  status_counts: { "200": 10 },
  p50_ms: 1,
  p95_ms: 2,
  p99_ms: 3,
  ...over,
});

const noFacts: ScenarioFacts = { ok: false };

describe("buildStepTable 실패 종류", () => {
  it("오류 있는 스텝은 정렬된 목록, 오류 0은 빈 목록, 키 없는 스텝은 null", () => {
    const t = buildStepTable(
      [
        rs("a", {
          error_count: 208,
          failure_kinds: { status_unexpected: 12, body_assert_failed: 196 },
        }),
        rs("b", { error_count: 0, failure_kinds: {} }),
        rs("c", { error_count: 3 }),
      ],
      noFacts,
      1,
    );
    expect(t.rows[0].kinds?.map((k) => [k.kind, k.count])).toEqual([
      ["body_assert_failed", 196],
      ["status_unexpected", 12],
    ]);
    expect(t.rows[1].kinds).toEqual([]);
    expect(t.rows[2].kinds).toBeNull();
  });

  it("kindsUnrecorded: 오류가 있는데 키가 없는 스텝이 있을 때만", () => {
    const withKey = buildStepTable(
      [rs("a", { error_count: 1, failure_kinds: { timeout: 1 } })],
      noFacts,
      1,
    );
    expect(withKey.kindsUnrecorded).toBe(false);
    const keyless = buildStepTable([rs("a", { error_count: 1 })], noFacts, 1);
    expect(keyless.kindsUnrecorded).toBe(true);
    const keylessClean = buildStepTable([rs("a", { error_count: 0 })], noFacts, 1);
    expect(keylessClean.kindsUnrecorded).toBe(false);
  });

  it("print_unrecorded_and_zero", () => {
    const base = { code_path: "$.code", max_values: 10, max_chars: 20 };
    const counts = { codes: [], no_body: 0, not_json: 0, missing: 0, not_scalar: 0, other: 0 };
    const t = buildStepTable(
      [
        rs("a", { error_count: 3 }),
        rs("b", { error_count: 0, failure_fields: { ...base, counts } }),
        rs("c", { error_count: 2, failure_fields: { ...base, counts: null } }),
      ],
      noFacts,
      1,
    );
    expect(t.rows[0].codes).toBeNull();
    expect(t.rows[1].codes).toBeNull();
    expect(t.rows[2].codes?.kind).toBe("unrecorded");
  });
});
