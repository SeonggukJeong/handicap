import { describe, expect, it } from "vitest";
import type { Report } from "../../api/schemas";
import { setupShareNotice } from "../setupShareNotice";

const SETUP = { ok: 3, failed: 0, interrupted: 0, steps: [] };
function rep(id: string, profile: Record<string, unknown>, withSetup = true) {
  return {
    run: { id, profile },
    ...(withSetup ? { setup: SETUP } : {}),
  } as unknown as Pick<Report, "run" | "setup">;
}
const closed = { vus: 3, ramp_up_seconds: 0, duration_seconds: 5 };

describe("setupShareNotice", () => {
  it("키 없음 vs once 두 run이면 비교 화면 둘 글을 만든다", () => {
    const n = setupShareNotice(
      [rep("a", closed), rep("b", { ...closed, setup_share: "once" })],
      "a",
    );
    expect(n?.text).toBe(
      "기준 run은 준비 스텝을 「VU마다 한 번씩」, 비교 run은 「딱 한 번만」 실행했습니다. 「준비 성공」·「준비 실패」는 방식에 따라 슬롯·VU 수이거나 실행 횟수라 그대로 비교할 수 없습니다.",
    );
  });
  it("열린 부하의 키 없음은 슬롯 단위 이름이다", () => {
    const open = { ...closed, target_rps: 10 };
    const n = setupShareNotice([rep("a", open), rep("b", { ...open, setup_share: "once" })], "a");
    expect(n?.text).toContain("「슬롯마다 한 번씩」");
  });
  it("키 없는 열린 부하 vs 키 없는 닫힌 부하는 같은 방식이라 null", () => {
    const open = { ...closed, target_rps: 10 };
    expect(setupShareNotice([rep("a", open), rep("b", closed)], "a")).toBeNull();
  });
  it("기준 run이 뒤에 있어도 기준 쪽이 {a}다", () => {
    const n = setupShareNotice(
      [rep("a", closed), rep("b", { ...closed, setup_share: "once" })],
      "b",
    );
    expect(n?.text).toContain(
      "기준 run은 준비 스텝을 「딱 한 번만」, 비교 run은 「VU마다 한 번씩」",
    );
  });
  it("같은 방식이면 null", () => {
    expect(setupShareNotice([rep("a", closed), rep("b", closed)], "a")).toBeNull();
    const o = { ...closed, setup_share: "per_row" };
    expect(setupShareNotice([rep("a", o), rep("b", o)], "a")).toBeNull();
  });
  it("한쪽 setup이 없으면 대상이 하나라 null", () => {
    const n = setupShareNotice(
      [rep("a", closed, false), rep("b", { ...closed, setup_share: "once" })],
      "a",
    );
    expect(n).toBeNull();
  });
  it("셋 이상이면 셋 이상 글", () => {
    const n = setupShareNotice(
      [
        rep("a", closed),
        rep("b", { ...closed, setup_share: "once" }),
        rep("c", { ...closed, setup_share: "per_row" }),
      ],
      "a",
    );
    expect(n?.text).toBe(
      "run마다 준비 스텝 실행 방식이 다릅니다. 「준비 성공」·「준비 실패」는 방식에 따라 슬롯·VU 수이거나 실행 횟수라 그대로 비교할 수 없습니다.",
    );
  });
});
