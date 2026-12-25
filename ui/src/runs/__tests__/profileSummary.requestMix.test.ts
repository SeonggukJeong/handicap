import { describe, expect, it } from "vitest";
import { ProfileSchema, type Run } from "../../api/schemas";
import { mixProfile, RATE_MIX, START_MIX } from "../../api/__tests__/requestMixFixtures";
import { profileSummary } from "../profileSummary";
import { filterRuns, modeKey, parseRunControls, sortRuns, EMPTY_FILTER } from "../runFilterSort";

const prof = (m: unknown = RATE_MIX) => ProfileSchema.parse(mixProfile(m));

const run = (id: string, profile: unknown): Run =>
  ({ id, profile, status: "completed", created_at: 1, label: null }) as unknown as Run;

describe("요청별 목표의 목록 표시", () => {
  it("요약 글", () => {
    expect(profileSummary(prof())).toBe("요청별 · 최고 540 RPS · 22분");
    expect(profileSummary(prof(START_MIX))).toBe("요청별 · 최고 초당 20번 시작 · 22분");
    expect(
      profileSummary(prof({ ...START_MIX, points: [{ name: "", at_seconds: 0, values: [0.55] }] })),
    ).toBe("요청별 · 최고 초당 0.6번 시작 · 22분");
  });

  it("거르기 「요청별」은 그 run만 남기고 URL에도 남는다", () => {
    const runs = [run("m", prof()), run("o", { vus: 0, target_rps: 5, duration_seconds: 10 })];
    expect(modeKey(prof())).toBe("open_mix");
    const out = filterRuns(runs, { ...EMPTY_FILTER, modes: ["open_mix"] }, 1);
    expect(out.map((r) => r.id)).toEqual(["m"]);
    expect(parseRunControls(new URLSearchParams("mode=open_mix")).filter.modes).toEqual([
      "open_mix",
    ]);
  });

  it("길이 정렬은 요청별 run의 계산한 길이를 쓴다", () => {
    // 끝나지 않은 run은 계획 길이가 보이는 초다. id 순서와 반대라 동률이면 실패한다.
    const runs = [run("a-short", { vus: 1, duration_seconds: 60 }), run("m", prof())].map(
      (r): Run => ({ ...r, status: "pending" }),
    );
    expect(sortRuns(runs, [{ field: "duration", dir: "desc" }])[0].id).toBe("m");
  });
});
