import { describe, expect, it } from "vitest";
import { readFileSync } from "node:fs";
import nodePath from "node:path";
import { jsonPathIsSimple } from "../jsonPathSimple";

interface Cases {
  simple: string[];
  not_simple: string[];
}

const cases: Cases = JSON.parse(
  readFileSync(
    nodePath.resolve(__dirname, "../../../../testdata/jsonpath_simple_cases.json"),
    "utf8",
  ),
);

describe("jsonPathIsSimple (엔진 jsonpath_is_simple 이식, 공용 픽스처)", () => {
  it("픽스처가 비어 있지 않다", () => {
    expect(cases.simple.length).toBeGreaterThan(0);
    expect(cases.not_simple.length).toBeGreaterThan(0);
  });

  it("simple 전부 참", () => {
    for (const p of cases.simple) expect(jsonPathIsSimple(p), p).toBe(true);
  });

  it("not_simple 전부 거짓", () => {
    for (const p of cases.not_simple) expect(jsonPathIsSimple(p), p).toBe(false);
  });

  it("코드포인트 단위로 훑는다 — BMP 밖 이름 글자도 이름이다", () => {
    expect(jsonPathIsSimple("$.😀a")).toBe(true);
    expect(jsonPathIsSimple("$['😀']")).toBe(true);
  });
});
