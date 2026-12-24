import { describe, it, expect, vi } from "vitest";
import { renderHook, act } from "@testing-library/react";
import { STAIR_DEFAULTS } from "../stair";
import { buildProfile, EMPTY_CRITERIA } from "../profileForm";
import type { LoadModelState } from "../loadModel";
import { scaleVuStages } from "../sizing";
import { PoolCapacityError } from "../../../api/client";
import type { Profile } from "../../../api/schemas";
import { capacityMode, reduceProfileToCapacity, useCapacityConflict } from "../capacityConflict";

const baseLoad: LoadModelState = {
  loadModel: "closed",
  rateMode: "fixed",
  vus: 40,
  duration: 30,
  rampUp: 0,
  rampOpen: 0,
  discard: 0,
  targetRps: "",
  maxInFlight: "",
  stages: [],
  thinkMin: "",
  thinkMax: "",
  thinkSeed: "",
  rampDown: "graceful",
  workerCount: "1",
  gracefulCap: "",
  stair: STAIR_DEFAULTS,
  requestMix: null,
};

function build(loadState: LoadModelState): Profile {
  return buildProfile({
    hasLoop: false,
    loopCap: 256,
    httpTimeout: 30,
    bindings: [],
    loadState,
    criteria: EMPTY_CRITERIA,
    measurePhases: false,
    connectionMode: "reuse",
  });
}

const p = (x: Record<string, unknown>) => x as unknown as Profile;

describe("capacityMode", () => {
  it("분류", () => {
    expect(capacityMode(p({ vus: 10 }))).toBe("fixed");
    expect(capacityMode(p({ vu_stages: [{ target: 5, duration_seconds: 10 }] }))).toBe("curve");
    expect(capacityMode(p({ vu_stages: [], vus: 10 }))).toBe("fixed");
    expect(capacityMode(p({ target_rps: 10, max_in_flight: 5 }))).toBe("open");
    expect(capacityMode(p({ stages: [{ target: 5, duration_seconds: 10 }] }))).toBe("open");
    expect(capacityMode(p({ stages: [], vus: 10 }))).toBe("fixed");
    expect(capacityMode(p({ stair: { targets: [1, 2] }, max_in_flight: 5 }))).toBe("open");
    expect(
      capacityMode(
        p({
          steady: { target: 50, ramp_seconds: 5, hold_seconds: 20, discard_seconds: 0 },
          max_in_flight: 5,
        }),
      ),
    ).toBe("open");
    expect(
      capacityMode(
        p({ steady: { ramp_seconds: 5, hold_seconds: 20, discard_seconds: 0 }, vus: 10 }),
      ),
    ).toBe("fixed");
  });
});

describe("reduceProfileToCapacity 동등성 (옛 인라인 계산 오라클)", () => {
  const ach = 7;
  const req = 40;
  const stages = [
    { target: "10", duration_seconds: "5" },
    { target: "40", duration_seconds: "10" },
    { target: "20", duration_seconds: "5" },
  ];
  function oracle(built: Profile, mode: "fixed" | "open" | "curve", st: typeof stages): Profile {
    if (mode === "curve") {
      return {
        ...built,
        vu_stages: scaleVuStages(st, ach, req).map((s) => ({
          target: Number(s.target),
          duration_seconds: Number(s.duration_seconds),
        })),
      };
    }
    if (mode === "open") return { ...built, max_in_flight: ach };
    return { ...built, vus: ach };
  }
  const cases: [string, LoadModelState, "fixed" | "open" | "curve"][] = [
    ["고정 VU", { ...baseLoad }, "fixed"],
    ["VU 곡선", { ...baseLoad, rateMode: "curve", stages }, "curve"],
    ["도착률 고정", { ...baseLoad, loadModel: "open", targetRps: "50", maxInFlight: "40" }, "open"],
    [
      "도착률 곡선",
      { ...baseLoad, loadModel: "open", rateMode: "curve", maxInFlight: "40", stages },
      "open",
    ],
    [
      "계단",
      {
        ...baseLoad,
        loadModel: "open",
        rateMode: "stair",
        maxInFlight: "40",
        stair: { ...STAIR_DEFAULTS, targets: "10,20,30" },
      },
      "open",
    ],
    [
      "유지 목표",
      {
        ...baseLoad,
        loadModel: "open",
        targetRps: "50",
        maxInFlight: "40",
        rampOpen: 5,
        duration: 30,
      },
      "open",
    ],
  ];
  for (const [name, load, mode] of cases) {
    it(name, () => {
      const built = build(load);
      expect(capacityMode(built)).toBe(mode);
      expect(reduceProfileToCapacity(built, ach, req)).toEqual(oracle(built, mode, stages));
    });
  }

  it("바닥 규칙: 최고점 단계만 1로", () => {
    const out = reduceProfileToCapacity(
      p({
        vu_stages: [
          { target: 1, duration_seconds: 5 },
          { target: 3, duration_seconds: 5 },
        ],
      }),
      0,
      3,
    );
    expect(out.vu_stages?.map((s) => s.target)).toEqual([0, 1]);
  });

  it("입력을 바꾸지 않는다", () => {
    const input = p({ vus: 40 });
    reduceProfileToCapacity(input, 7, 40);
    expect(input.vus).toBe(40);
  });
});

describe("useCapacityConflict", () => {
  const profile = p({ vus: 40 });
  function mk(over: Partial<Parameters<typeof useCapacityConflict>[0]>) {
    return {
      status: "idle",
      error: null as unknown,
      variables: undefined as { profile: Profile } | undefined,
      reset: vi.fn(),
      ...over,
    };
  }
  it("세우고, pending엔 유지, success/다른 오류엔 지운다, cancel은 reset", () => {
    const reset = vi.fn();
    const { result, rerender } = renderHook((m) => useCapacityConflict(m), {
      initialProps: mk({ reset }),
    });
    expect(result.current.conflict).toBeNull();

    rerender(
      mk({
        reset,
        status: "error",
        error: new PoolCapacityError(7, 40, 2),
        variables: { profile },
      }),
    );
    expect(result.current.conflict).toEqual({
      profile,
      achievable: 7,
      requested: 40,
      workerCount: 2,
    });

    rerender(mk({ reset, status: "pending", error: null, variables: { profile } }));
    expect(result.current.conflict).not.toBeNull();

    rerender(mk({ reset, status: "success", error: null, variables: { profile } }));
    expect(result.current.conflict).toBeNull();

    rerender(
      mk({
        reset,
        status: "error",
        error: new PoolCapacityError(7, 40, null),
        variables: { profile },
      }),
    );
    expect(result.current.conflict?.workerCount).toBeNull();
    rerender(mk({ reset, status: "error", error: new Error("500"), variables: { profile } }));
    expect(result.current.conflict).toBeNull();

    rerender(
      mk({
        reset,
        status: "error",
        error: new PoolCapacityError(7, 40, 1),
        variables: { profile },
      }),
    );
    expect(result.current.conflict).not.toBeNull();
    act(() => result.current.cancel());
    expect(result.current.conflict).toBeNull();
    expect(reset).toHaveBeenCalledTimes(1);
  });

  it("밖에서 mutation이 초기화돼(idle) 오면 cancel 없이도 지운다", () => {
    const reset = vi.fn();
    const { result, rerender } = renderHook((m) => useCapacityConflict(m), {
      initialProps: mk({ reset }),
    });
    rerender(
      mk({
        reset,
        status: "error",
        error: new PoolCapacityError(7, 40, 2),
        variables: { profile },
      }),
    );
    expect(result.current.conflict).not.toBeNull();
    rerender(mk({ reset, status: "idle", error: null, variables: undefined }));
    expect(result.current.conflict).toBeNull();
    expect(reset).not.toHaveBeenCalled();
  });
});
