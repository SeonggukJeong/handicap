import { describe, it, expect } from "vitest";
import { kindsUnrecorded, stepFailureKinds } from "../failureKinds";

describe("stepFailureKinds", () => {
  it("건수 내림차순, 같으면 낱말 오름차순", () => {
    const r = stepFailureKinds({
      failure_kinds: { timeout: 5, extract: 5, body_check: 9, dns: 1 },
    });
    expect(r?.map((p) => p.kind)).toEqual(["body_check", "extract", "timeout", "dns"]);
    expect(r?.map((p) => p.count)).toEqual([9, 5, 5, 1]);
  });
  it("0건은 뺀다", () => {
    expect(stepFailureKinds({ failure_kinds: { timeout: 0, dns: 2 } })).toEqual([
      { kind: "dns", label: "DNS 실패", count: 2 },
    ]);
  });
  it("키 없음은 null, 빈 맵은 빈 목록", () => {
    expect(stepFailureKinds({})).toBeNull();
    expect(stepFailureKinds({ failure_kinds: {} })).toEqual([]);
  });
  it("other_os_10054 라벨", () => {
    expect(stepFailureKinds({ failure_kinds: { other_os_10054: 3 } })?.[0].label).toBe(
      "기타 (운영체제 오류 10054)",
    );
  });
});

describe("kindsUnrecorded", () => {
  it("오류 있고 키 없는 스텝이 있으면 참", () => {
    expect(kindsUnrecorded([{ error_count: 3 }])).toBe(true);
  });
  it("오류 0인 스텝의 키 없음은 거짓", () => {
    expect(kindsUnrecorded([{ error_count: 0 }])).toBe(false);
  });
  it("키가 있으면 거짓", () => {
    expect(kindsUnrecorded([{ error_count: 3, failure_kinds: { dns: 3 } }])).toBe(false);
  });
});
