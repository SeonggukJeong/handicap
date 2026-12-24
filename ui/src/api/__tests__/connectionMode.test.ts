import { describe, expect, it } from "vitest";
import { effectiveConnectionMode } from "../connectionMode";
import { normalizeProfile } from "../runPrefill";
import { ProfileSchema } from "../schemas";

const BASE = { vus: 2, duration_seconds: 5 };
const STAGES = [{ target: 10, duration_seconds: 5 }];

describe("ProfileSchema connection_mode", () => {
  it.each(["reuse", "per_iteration"] as const)("%s를 보존한다", (mode) => {
    expect(ProfileSchema.parse({ ...BASE, connection_mode: mode }).connection_mode).toBe(mode);
    expect(normalizeProfile({ ...BASE, connection_mode: mode }).connection_mode).toBe(mode);
  });

  it("키가 없으면 결과에도 없다", () => {
    expect(ProfileSchema.parse(BASE)).not.toHaveProperty("connection_mode");
  });

  it("모르는 값은 거절한다", () => {
    expect(ProfileSchema.safeParse({ ...BASE, connection_mode: "fresh" }).success).toBe(false);
  });
});

describe("effectiveConnectionMode", () => {
  const eff = (extra: Record<string, unknown>) =>
    effectiveConnectionMode(ProfileSchema.parse({ ...BASE, ...extra }));

  it("저장된 값이 있으면 그 값이다", () => {
    expect(eff({ connection_mode: "per_iteration" })).toBe("per_iteration");
    expect(eff({ connection_mode: "reuse", target_rps: 10 })).toBe("reuse");
  });

  it("키 없는 고정 VU·VU 곡선은 reuse다", () => {
    expect(eff({})).toBe("reuse");
    expect(eff({ vu_stages: STAGES })).toBe("reuse");
  });

  it("키 없는 도착률 run은 null이다", () => {
    expect(eff({ target_rps: 10 })).toBeNull();
    expect(eff({ stages: STAGES })).toBeNull();
    const mix = { entry: "rate", rows: [], points: [], repeat: 1 };
    expect(eff({ request_mix: mix })).toBeNull();
  });
});
