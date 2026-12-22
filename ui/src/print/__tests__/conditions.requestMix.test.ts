import { describe, expect, it } from "vitest";
import { conditionsBox, loadConditionLine } from "../conditions";
import { ProfileSchema } from "../../api/schemas";
import { mixProfile, RATE_MIX, START_MIX } from "../../api/__tests__/requestMixFixtures";

describe("인쇄 조건 — 요청별 목표", () => {
  it("조건 줄", () => {
    expect(loadConditionLine(ProfileSchema.parse(mixProfile(RATE_MIX)))).toBe(
      "요청별 · 최고 540 RPS · 22분",
    );
  });

  it("부하 방식·크기·길이", () => {
    const rows = (mix: unknown) => {
      const r = conditionsBox({ profileRaw: mixProfile(mix), workerBreakdownLen: 0, envCount: 0 });
      if (!r.ok) throw new Error("unreadable");
      return r.rows.slice(0, 3).map((x) => x.value);
    };
    expect(rows(RATE_MIX)).toEqual(["요청별", "최고 540 RPS", "22분"]);
    expect(rows(START_MIX)).toEqual(["요청별", "최고 초당 20번 시작", "22분"]);
  });
});
