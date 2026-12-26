import { describe, expect, it } from "vitest";
import { readFileSync } from "node:fs";
import nodePath from "node:path";
import { ko } from "../../i18n/ko";
import { checkExtractPath, type PathVerdict } from "../extractPath";

interface Shared {
  reasons: Record<string, string>;
  cases: [string, string][];
}

const shared: Shared = JSON.parse(
  readFileSync(nodePath.resolve(__dirname, "../../../../testdata/extract_path_cases.json"), "utf8"),
);

const answer = (v: PathVerdict) =>
  v.kind === "refused" ? v.why : v.kind === "ok" ? "ok" : "Unreadable";

describe("checkExtractPath (엔진 extract_path 이식, 공용 목록)", () => {
  it("목록의 모든 경로에서 엔진과 답이 같다 (잘못된 정규식만 됨으로 본다)", () => {
    expect(shared.cases.length).toBe(163);
    const wrong = shared.cases.filter(
      ([p, a]) => answer(checkExtractPath(p)) !== (a === "BadRegex" ? "ok" : a),
    );
    expect(wrong).toEqual([]);
  });

  it("까닭 문장이 엔진과 같다", () => {
    const reasons = { ...shared.reasons };
    delete reasons.BadRegex;
    const mine = Object.fromEntries(
      Object.entries(ko.editor.extractPathRefused).map(([k, f]) => [k, f("{무엇}")]),
    );
    expect(mine).toEqual(reasons);
  });

  it.each([
    ["data.token", "noDollar"],
    [" $.a", "noDollar"],
    ["", "noDollar"],
    ["$.items[?@.tags[*]=='x'].id", "manyCompared"],
    ["$.items[?'x'==@.tags[*]].id", "manyCompared"],
    ["$.items[?@.tags[*]=='x'].id ", "manyCompared"],
    ["$.items[?@.tags[*]=='x'", "manyCompared"],
    ["$.a ", "trailingBlank"],
    ["$.a\n", "trailingBlank"],
    ["$.a\t", "trailingBlank"],
    ["$.a\r", "trailingBlank"],
    ["$.a-b ", "other"],
    ["$.items[", "other"],
    ["$[?length(@.*)>1]", "other"],
    ["$[01]", "other"],
  ])("%j의 갈래는 %s", (p, hint) => {
    expect(checkExtractPath(p)).toEqual({ kind: "unreadable", hint });
  });

  it("겹치지 않은 괄호는 몇 개든 된다", () => {
    const path = `$[?${Array(33).fill("(@.a)").join(" || ")}]`;
    expect(checkExtractPath(path)).toEqual({ kind: "ok" });
  });

  it.each([`$[${"0,".repeat(16)}]`, "$['a','b']['c',]"])(
    "%j의 끝 쉼표는 개수를 세기 전에 읽을 수 없음이다",
    (path) => {
      expect(checkExtractPath(path)).toEqual({ kind: "unreadable", hint: "other" });
    },
  );

  it("되는 경로를 앞에서부터 잘라도 막힘은 나오지 않는다", () => {
    for (const [p, a] of shared.cases) {
      if (a !== "ok") continue;
      for (let i = 0; i <= p.length; i++) {
        expect(checkExtractPath(p.slice(0, i)).kind, p.slice(0, i)).not.toBe("refused");
      }
    }
  });
});
