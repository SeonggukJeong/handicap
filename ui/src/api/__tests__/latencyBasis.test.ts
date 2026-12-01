import { describe, it, expect } from "vitest";
import {
  FALLBACK_LATENCY_BASIS,
  basisFromSettingValue,
  profileBasis,
  reportLatencyBasis,
  settingValueOf,
  withExplicitBasis,
} from "../latencyBasis";
import { PresetSchema } from "../presets";
import { normalizeProfile } from "../runPrefill";
import { ProfileSchema, RunSchema, ScheduleSchema } from "../schemas";

describe("latencyBasis helpers", () => {
  it("설정 값 0/1은 헤더/본문, 그 밖·없음은 폴백", () => {
    expect(basisFromSettingValue(0)).toBe("header");
    expect(basisFromSettingValue(1)).toBe("body");
    expect(basisFromSettingValue(2)).toBe(FALLBACK_LATENCY_BASIS);
    expect(basisFromSettingValue(undefined)).toBe(FALLBACK_LATENCY_BASIS);
  });
  it("폴백은 등록부 기본값(1)과 같은 본문", () => {
    expect(FALLBACK_LATENCY_BASIS).toBe("body");
    expect(settingValueOf("body")).toBe(1);
    expect(settingValueOf("header")).toBe(0);
  });
  it("저장된 설정에 기준이 없으면 헤더까지", () => {
    expect(profileBasis({})).toBe("header");
    expect(profileBasis({ latency_basis: "body" })).toBe("body");
    expect(reportLatencyBasis({})).toBe("header");
    expect(reportLatencyBasis({ latency_basis: { selected: "body" } })).toBe("body");
  });
  it("withExplicitBasis는 없을 때만 헤더까지를 적는다", () => {
    const noBasis: { vus: number; latency_basis?: "header" | "body" } = { vus: 1 };
    expect(withExplicitBasis(noBasis).latency_basis).toBe("header");
    expect(withExplicitBasis({ latency_basis: "body" as const }).latency_basis).toBe("body");
  });
});

describe("Profile 스키마가 latency_basis를 지킨다", () => {
  const raw = { vus: 1, duration_seconds: 1 };
  it("값이 있으면 보존하고, 없으면 키를 채우지 않는다", () => {
    expect(ProfileSchema.parse({ ...raw, latency_basis: "body" }).latency_basis).toBe("body");
    expect("latency_basis" in ProfileSchema.parse(raw)).toBe(false);
  });
  it("Run·Schedule·Preset·normalizeProfile도 보존한다", () => {
    const profile = { ...raw, latency_basis: "body" };
    const run = RunSchema.parse({
      id: "r",
      scenario_id: "s",
      status: "completed",
      profile,
      scenario_yaml: "",
      env: {},
      started_at: 1,
      ended_at: 2,
      created_at: 1,
    });
    expect(run.profile.latency_basis).toBe("body");
    const sch = ScheduleSchema.parse({
      id: "x",
      name: "n",
      scenario_id: "s",
      profile,
      env: {},
      trigger: { kind: "cron", cron_expr: "0 2 * * *" },
      enabled: true,
      created_at: 1,
      updated_at: 2,
    });
    expect(sch.profile.latency_basis).toBe("body");
    const preset = PresetSchema.parse({
      id: "p",
      scenario_id: "s",
      name: "n",
      profile,
      env: {},
      created_at: 1,
      updated_at: 2,
    });
    expect(preset.profile.latency_basis).toBe("body");
    expect(normalizeProfile(profile).latency_basis).toBe("body");
  });
});
