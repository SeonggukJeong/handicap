import { describe, expect, it } from "vitest";
import { errorKindLabel } from "../errorKindLabel";

describe("errorKindLabel", () => {
  it.each([
    ["connection_aborted", "연결 중단(abort)"],
    ["network_unreachable", "네트워크 도달 불가"],
    ["permission_denied", "연결 차단됨(권한)"],
    ["too_many_open_files", "테스터 파일 핸들 부족"],
    ["canceled", "요청 취소됨(연결 닫힘)"],
    ["other_os_10055", "기타 (운영체제 오류 10055)"],
    ["connect_timeout", "연결 수립 타임아웃"],
    ["other", "기타"],
  ])("%s -> %s", (kind, label) => {
    expect(errorKindLabel(kind)).toBe(label);
  });

  it.each([
    "mystery_kind",
    "__proto__",
    "constructor",
    "other_os_0",
    "other_os_1x",
    "other_os_100000",
  ])("알 수 없는 종류 %s 는 글자 그대로", (kind) => {
    expect(errorKindLabel(kind)).toBe(kind);
  });
});
