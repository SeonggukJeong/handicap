import { describe, expect, it } from "vitest";
import { nextRefetch } from "../pendingReports";

const READY = {
  terminal: true,
  runPending: false,
  reportPending: true,
  fetching: false,
  failed: false,
  runReadAt: 20,
  reportReadAt: 10,
};

describe("nextRefetch", () => {
  it("run을 리포트보다 나중에 읽었으면 리포트를 읽는다", () => {
    expect(nextRefetch(READY)).toBe("report");
  });

  it("run을 먼저 읽었거나 같은 때 읽었으면 run부터 읽는다", () => {
    expect(nextRefetch({ ...READY, runReadAt: 10, reportReadAt: 20 })).toBe("run");
    expect(nextRefetch({ ...READY, runReadAt: 20, reportReadAt: 20 })).toBe("run");
  });

  it.each([
    ["끝나지 않은 run", { terminal: false }],
    ["run에 남은 보고가 있음", { runPending: true }],
    ["리포트에 키가 없음", { reportPending: false }],
    ["읽는 중", { fetching: true }],
    ["마지막 읽기가 실패", { failed: true }],
  ])("%s이면 읽지 않는다", (_name, over) => {
    expect(nextRefetch({ ...READY, ...over })).toBeNull();
    expect(nextRefetch({ ...READY, runReadAt: 10, reportReadAt: 20, ...over })).toBeNull();
  });
});
