import { describe, expect, it } from "vitest";
import { comparedConnections, effectiveConnectionMode } from "../connectionMode";
import { normalizeProfile } from "../runPrefill";
import { ProfileSchema, type Report } from "../schemas";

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

describe("comparedConnections", () => {
  const report = (profile: unknown, mode?: "reuse" | "per_iteration") =>
    ({
      run: { id: "r", profile },
      connections: mode ? { mode, opened: 1 } : undefined,
    }) as unknown as Report;
  const oldVu = report(BASE);
  const oldRate = report({ ...BASE, target_rps: 10 });
  const newReuse = report({ ...BASE, connection_mode: "reuse" }, "reuse");

  it("저장된 방식이 하나도 없으면 null이다", () => {
    expect(comparedConnections([oldVu, oldRate])).toBeNull();
  });

  it("옛 run은 실효 방식으로 순서대로 센다", () => {
    expect(comparedConnections([oldVu, newReuse])).toEqual(["reuse", "reuse"]);
    expect(comparedConnections([oldRate, newReuse])).toEqual(["none", "reuse"]);
  });

  it("프로필에만 저장된 값이 있어도 견준다", () => {
    expect(comparedConnections([report({ ...BASE, connection_mode: "reuse" }), oldRate])).toEqual([
      "reuse",
      "none",
    ]);
  });

  it("프로필을 읽지 못하고 connections도 없으면 그 칸만 null이다", () => {
    expect(comparedConnections([report({ vus: "x" }), newReuse])).toEqual([null, "reuse"]);
  });

  it("프로필이 깨져도 connections가 있으면 그 mode다", () => {
    expect(comparedConnections([report({ vus: "x" }, "per_iteration"), oldVu])).toEqual([
      "per_iteration",
      "reuse",
    ]);
  });
});
