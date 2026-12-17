import { describe, it, expect } from "vitest";
import { readFileSync } from "node:fs";
import nodePath from "node:path";
import { ko } from "../ko";

// 컨트롤러(`setup_run.rs`)가 준비 실패 글에 쓰는 낱말 표 — Rust 테스트가 같은 파일을 읽는다.
const words = JSON.parse(
  readFileSync(
    nodePath.resolve(__dirname, "../../../../testdata/setup_failure_words.json"),
    "utf8",
  ),
) as { labels: Record<string, string>; other_os: { n: string; text: string } };

describe("준비 실패 낱말 표 (setup-share A)", () => {
  it("리포트의 실패 종류 라벨과 한 글자도 다르지 않다", () => {
    expect(ko.report.errorKinds.labels).toEqual(words.labels);
  });

  it("이름 없는 운영체제 오류 문구가 같다", () => {
    expect(ko.report.errorKinds.otherOs(words.other_os.n)).toBe(words.other_os.text);
  });
});
