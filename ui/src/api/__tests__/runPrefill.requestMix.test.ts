import { describe, expect, it } from "vitest";
import { normalizeProfile, profileDurationSeconds } from "../runPrefill";
import { ProfileSchema } from "../schemas";
import { mixProfile, RATE_MIX, SHARE_MIX, START_MIX } from "./requestMixFixtures";

describe("request_mix 저장본", () => {
  it("profile_keeps_request_mix", () => {
    for (const mix of [RATE_MIX, SHARE_MIX, START_MIX]) {
      expect(normalizeProfile(mixProfile(mix)).request_mix).toEqual(mix);
    }
  });

  it("request_mix가 없는 설정에는 키가 생기지 않는다", () => {
    expect("request_mix" in normalizeProfile({ vus: 1, duration_seconds: 5 })).toBe(false);
  });

  it("길이 = 마지막 시점 × 반복, 시점 하나면 length_seconds × 반복", () => {
    const two = {
      ...RATE_MIX,
      points: [
        { name: "", at_seconds: 0, values: [1, 1, 1] },
        { name: "", at_seconds: 600, values: [1, 1, 1] },
      ],
    };
    expect(profileDurationSeconds(ProfileSchema.parse(mixProfile(two)))).toBe(1200);
    expect(
      profileDurationSeconds(ProfileSchema.parse(mixProfile({ ...START_MIX, length_seconds: 60 }))),
    ).toBe(60);
  });
});
