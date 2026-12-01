import { describe, expect, it } from "vitest";
import { SettingSchema } from "../settings";

describe("SettingSchema", () => {
  it("accepts a run_defaults group row", () => {
    const row = SettingSchema.parse({
      key: "default_latency_basis",
      label: "새 run의 기본 응답 시간 기준",
      group: "run_defaults",
      value: 1,
      default: 1,
      min: 0,
      max: 1,
      unit: "",
      mutable: true,
      source: "default",
    });
    expect(row.group).toBe("run_defaults");
  });
});
