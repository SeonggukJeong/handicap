import { describe, expect, it } from "vitest";
import { latencyBasisNotice } from "../latencyBasisNotice";

const rep = (id: string, selected?: "header" | "body") =>
  ({ run: { id }, latency_basis: selected ? { selected } : undefined }) as never;

const TAIL = "응답 시간 차이에는 본문을 받는 시간이 들어 있습니다.";

describe("latencyBasisNotice", () => {
  it("모두 같으면(헤더까지 둘, 하나는 블록 없음) null", () => {
    expect(latencyBasisNotice([rep("a"), rep("b", "header")], "a")).toBeNull();
  });
  it("모두 본문까지여도 null", () => {
    expect(latencyBasisNotice([rep("a", "body"), rep("b", "body")], "a")).toBeNull();
  });
  it("둘이 다르면 기준 run과 비교 run의 기준 이름을 적는다", () => {
    expect(latencyBasisNotice([rep("a"), rep("b", "body")], "a")).toEqual({
      text: `응답 시간 기준이 다릅니다 — 기준 run은 「헤더까지」, 비교 run은 「본문 다 받을 때까지」입니다. ${TAIL}`,
      runs: [
        { id: "a", basis: "header", baseline: true },
        { id: "b", basis: "body", baseline: false },
      ],
    });
  });
  it("기준 run이 바뀌면 글의 두 이름과 baseline이 바뀐다", () => {
    expect(latencyBasisNotice([rep("a"), rep("b", "body")], "b")).toEqual({
      text: `응답 시간 기준이 다릅니다 — 기준 run은 「본문 다 받을 때까지」, 비교 run은 「헤더까지」입니다. ${TAIL}`,
      runs: [
        { id: "a", basis: "header", baseline: false },
        { id: "b", basis: "body", baseline: true },
      ],
    });
  });
  it("셋 이상이면 run마다 적힌 기준을 확인하라는 글", () => {
    expect(
      latencyBasisNotice([rep("b", "body"), rep("c", "body"), rep("d", "header")], "c"),
    ).toEqual({
      text: `응답 시간 기준이 다릅니다 — 아래에서 run마다 적힌 기준을 펼쳐 확인하세요. ${TAIL}`,
      runs: [
        { id: "b", basis: "body", baseline: false },
        { id: "c", basis: "body", baseline: true },
        { id: "d", basis: "header", baseline: false },
      ],
    });
  });
  it("baselineId가 목록에 없으면 첫 run이 기준 run", () => {
    const n = latencyBasisNotice([rep("a"), rep("b", "body")], "zzz");
    expect(n?.runs.map((r) => r.baseline)).toEqual([true, false]);
    expect(n?.text).toContain("기준 run은 「헤더까지」");
  });
});
