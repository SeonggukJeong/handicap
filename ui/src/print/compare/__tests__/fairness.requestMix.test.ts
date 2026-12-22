import { describe, expect, it } from "vitest";
import { ReportSchema } from "../../../api/schemas";
import { mixProfile, RATE_MIX } from "../../../api/__tests__/requestMixFixtures";
import { buildRunModel } from "../runModel";
import { buildFairness } from "../fairness";
import { mkMeta, mkReport, scenarioYaml } from "./fixtures";

const STEPS = [{ id: "s1", name: "조회" }];

function model(id: string, mix: unknown) {
  const report = mkReport({
    id,
    steps: [{ id: "s1", counts: { "200": 10 }, errors: 0 }],
    yaml: scenarioYaml(STEPS),
    profile: mixProfile(mix),
  });
  expect(ReportSchema.safeParse(report).success).toBe(true);
  return buildRunModel(mkMeta(id, { status: "completed" }), report);
}

const load = (a: unknown, b: unknown) => {
  const f = buildFairness(model("b", a), model("a", b));
  return { card: f.cards.find((c) => c.key === "load")!, rows: f.condRows };
};

describe("비교 공정성 — 요청별 목표", () => {
  it("같으면 「같음」", () => {
    const { card, rows } = load(RATE_MIX, RATE_MIX);
    expect(card.same).toBe(true);
    expect(card.line).toContain("최고 540 RPS");
    expect(rows.filter((r) => r.differs && r.label === "초당 목표")).toEqual([]);
  });

  it("최고점이 같아도 줄의 값이 다르면 크기가 「다름」", () => {
    const other = {
      ...RATE_MIX,
      points: [{ ...RATE_MIX.points[0], values: [30, 50, 1] }, RATE_MIX.points[1]],
    };
    const { card, rows } = load(RATE_MIX, other);
    expect(card.same).toBe(false);
    const size = rows.find((r) => r.label === "초당 목표")!;
    expect(size.differs).toBe(true);
    expect(size.after).not.toBe(size.before);
    expect(rows.find((r) => r.label === "그 밖의 설정")).toBeUndefined();
  });
});
