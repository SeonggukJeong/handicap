import { describe, expect, it } from "vitest";
import { checkExtractPath } from "../extractPath";
import { pathReason, pathWarnings } from "../extractPathText";

const warn = (o: {
  path?: string;
  claim?: string;
  hasDefault?: boolean;
  inSetup?: boolean;
}): { path: string | null; claim: string | null } =>
  pathWarnings({
    path: o.path === undefined ? null : checkExtractPath(o.path),
    claim: o.claim === undefined ? null : checkExtractPath(o.claim),
    hasDefault: o.hasDefault ?? false,
    inSetup: o.inSetup ?? false,
  });

describe("pathWarnings", () => {
  it.each([
    [
      { path: "$..a..b" },
      "추출 경로에는 `..`를 한 번만 쓸 수 있습니다. 실행하면 이 스텝이 실패합니다.",
    ],
    [
      { path: "$..a..b", hasDefault: true },
      "추출 경로에는 `..`를 한 번만 쓸 수 있습니다. 기본값이 있어도 실행하면 이 스텝이 실패합니다.",
    ],
    [
      { path: "data.id" },
      "추출 경로를 읽을 수 없습니다. `$.data.token`처럼 `$`로 시작해 적으세요. 실행하면 값을 뽑지 못합니다.",
    ],
    [
      { path: "data.id", hasDefault: true },
      "추출 경로를 읽을 수 없습니다. `$.data.token`처럼 `$`로 시작해 적으세요. 실행하면 늘 기본값이 들어갑니다.",
    ],
    [
      { path: "data.id", hasDefault: true, inSetup: true },
      "추출 경로를 읽을 수 없습니다. `$.data.token`처럼 `$`로 시작해 적으세요. 실행하면 값을 뽑지 못합니다.",
    ],
    [
      { path: "$.a " },
      "추출 경로를 읽을 수 없습니다. 끝에 있는 빈칸을 지우세요. 실행하면 값을 뽑지 못합니다.",
    ],
  ])("%j", (o, text) => {
    expect(warn(o)).toEqual({ path: text, claim: null });
  });

  it("하나가 막힘이고 하나가 읽을 수 없음이면 결과는 막힘 쪽에만 적는다", () => {
    expect(warn({ path: "data.id", claim: "$..a..b", hasDefault: true })).toEqual({
      path: "추출 경로를 읽을 수 없습니다. `$.data.token`처럼 `$`로 시작해 적으세요.",
      claim:
        "claim 경로에는 `..`를 한 번만 쓸 수 있습니다. 기본값이 있어도 실행하면 이 스텝이 실패합니다.",
    });
    expect(warn({ path: "$..a..b", claim: "sub", hasDefault: true })).toEqual({
      path: "추출 경로에는 `..`를 한 번만 쓸 수 있습니다. 기본값이 있어도 실행하면 이 스텝이 실패합니다.",
      claim: "claim 경로를 읽을 수 없습니다. `$.data.token`처럼 `$`로 시작해 적으세요.",
    });
  });

  it("되는 경로와 보이지 않을 칸은 글이 없다", () => {
    expect(warn({ path: "$.a" })).toEqual({ path: null, claim: null });
    expect(warn({})).toEqual({ path: null, claim: null });
  });
});

describe("pathReason", () => {
  it("결과와 힌트와 마침표 없이 까닭만 준다", () => {
    expect(pathReason("claim", checkExtractPath("sub"))).toBe("claim 경로를 읽을 수 없습니다");
    expect(pathReason("path", checkExtractPath("$..a..b"))).toBe(
      "추출 경로에는 `..`를 한 번만 쓸 수 있습니다",
    );
    expect(pathReason("path", checkExtractPath("$.a"))).toBeNull();
  });
});
