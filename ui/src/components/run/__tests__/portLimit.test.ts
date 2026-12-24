import { describe, expect, it } from "vitest";
import type { PoolWorkersResponse, PoolWorkerSummary } from "../../../api/pool";
import type { RequestMix } from "../../../api/schemas";
import type { LoadModelState } from "../loadModel";
import { availablePcs, newConnectionLoad, PORT_LIMIT } from "../portLimit";
import { STAIR_DEFAULTS } from "../stair";

const MIX: RequestMix = {
  entry: "rate",
  rows: [{ start: true }],
  points: [{ name: "", at_seconds: 0, values: [3] }],
  repeat: 1,
  length_seconds: 60,
};

function state(over: Partial<LoadModelState> = {}): LoadModelState {
  return {
    loadModel: "closed",
    rateMode: "fixed",
    vus: 5,
    duration: 30,
    rampUp: 0,
    rampOpen: 0,
    discard: 0,
    targetRps: "100",
    maxInFlight: "200",
    stages: [{ target: "100", duration_seconds: "30" }],
    thinkMin: "",
    thinkMax: "",
    thinkSeed: "",
    rampDown: "graceful",
    workerCount: "1",
    gracefulCap: "",
    stair: STAIR_DEFAULTS,
    requestMix: MIX,
    ...over,
  };
}

const fixed = (targetRps: string, duration: number, over: Partial<LoadModelState> = {}) =>
  state({ loadModel: "open", rateMode: "fixed", targetRps, duration, ...over });

const curve = (points: Array<[number | string, number]>, over: Partial<LoadModelState> = {}) =>
  state({
    loadModel: "open",
    rateMode: "curve",
    stages: points.map(([target, seconds]) => ({
      target: String(target),
      duration_seconds: String(seconds),
    })),
    ...over,
  });

const stair = (targets: string, over: Partial<LoadModelState> = {}) =>
  state({
    loadModel: "open",
    rateMode: "stair",
    stair: { ...STAIR_DEFAULTS, targets, hold: "60", ramp: "5" },
    ...over,
  });

const mix = (over: Partial<LoadModelState> = {}) =>
  state({ loadModel: "open", rateMode: "mix", ...over });

describe("newConnectionLoad", () => {
  it("포트 한도는 16,000", () => expect(PORT_LIMIT).toBe(16_000));

  it.each([
    ["고정, 짧은 run은 전체 시작 수", fixed("100", 60), { peak: 100, pcs: 1, perPc: 6000 }],
    ["고정, 긴 run은 240초 몫", fixed("100", 3600), { peak: 100, pcs: 1, perPc: 24000 }],
    ["고정, 상승 20초", fixed("100", 60, { rampOpen: 20 }), { peak: 100, pcs: 1, perPc: 5000 }],
    [
      "워커 수 4는 나누지 않는다",
      fixed("100", 3600, { workerCount: "4" }),
      { peak: 100, pcs: 1, perPc: 24000 },
    ],
    [
      "곡선",
      curve([
        [100, 10],
        [100, 20],
        [0, 10],
      ]),
      { peak: 100, pcs: 1, perPc: 3000 },
    ],
    ["계단", stair("10, 20"), { peak: 20, pcs: 1, perPc: 1900 }],
    [
      "짧은 최고점",
      curve([
        [10, 1],
        [10, 3600],
        [200, 1],
        [200, 10],
      ]),
      { peak: 200, pcs: 1, perPc: 4395 },
    ],
    [
      "창이 구간 가운데서 시작",
      curve([
        [100, 300],
        [0, 300],
      ]),
      { peak: 100, pcs: 1, perPc: 19200 },
    ],
  ])("%s", (_, s, want) => expect(newConnectionLoad(s, null, 1)).toEqual(want));

  it.each([
    ["PC 8대", fixed("100", 3600), { peak: 100, pcs: 8, perPc: 3000 }],
    [
      "동시 요청 상한보다 많이 나누지 않는다",
      fixed("100", 3600, { maxInFlight: "3" }),
      { peak: 100, pcs: 3, perPc: 8000 },
    ],
    ["최고 도착률보다 많이 나누지 않는다", fixed("2", 3600), { peak: 2, pcs: 2, perPc: 240 }],
    [
      "동시 요청 상한 칸이 비면 그 항을 뺀다",
      fixed("100", 3600, { maxInFlight: "" }),
      { peak: 100, pcs: 8, perPc: 3000 },
    ],
  ])("%s", (_, s, want) => expect(newConnectionLoad(s, null, 8)).toEqual(want));

  it.each([
    [60, 19800],
    [600, 79200],
  ])("요청별, 총 %i초", (total_seconds, perPc) => {
    expect(newConnectionLoad(mix(), { peak_starts: 330, total_seconds }, 1)).toEqual({
      peak: 330,
      pcs: 1,
      perPc,
    });
  });

  it.each([
    ["VU 고정", state()],
    ["VU 곡선", state({ rateMode: "curve" })],
    ["빈 목표", fixed("", 60)],
    ["실행 시간 NaN", fixed("100", NaN)],
    ["상승이 실행 시간과 같은 고정", fixed("100", 60, { rampOpen: 60 })],
    ["곡선의 빈 목표 칸", curve([["", 10]])],
    ["빈 계단 목표", stair("")],
    ["요청별인데 미리 계산 없음", mix()],
  ])("null: %s", (_, s) => expect(newConnectionLoad(s, null, 1)).toBeNull());

  it("null: 요청별인데 보낼 목표 없음", () => {
    const plan = { peak_starts: 330, total_seconds: 60 };
    expect(newConnectionLoad(mix({ requestMix: null }), plan, 1)).toBeNull();
  });
});

function worker(over: Partial<PoolWorkerSummary>): PoolWorkerSummary {
  return {
    worker_id: "w",
    hostname: "a",
    capacity_vus: 100,
    busy: false,
    run_id: null,
    last_seen_secs_ago: 0,
    drained: false,
    capacity_override: null,
    label: null,
    stable: true,
    ...over,
  };
}

function pool(workers: PoolWorkerSummary[], pool_mode = true): PoolWorkersResponse {
  return { pool_mode, workers, heartbeat_interval_seconds: 5, stale_timeout_seconds: 15 };
}

describe("availablePcs", () => {
  const mixed = pool([
    worker({ hostname: "a" }),
    worker({ hostname: "a" }),
    worker({ hostname: "b", busy: true }),
    worker({ hostname: "c", drained: true }),
  ]);

  it("풀 모드가 아니거나 아직 모르면 1", () => {
    expect(availablePcs(undefined, "now")).toBe(1);
    expect(availablePcs(pool([worker({}), worker({ hostname: "b" })], false), "now")).toBe(1);
  });

  it("지금 실행은 실행 중을 빼고, 나중 실행은 넣는다. 비우는 중은 늘 뺀다", () => {
    expect(availablePcs(mixed, "now")).toBe(1);
    expect(availablePcs(mixed, "later")).toBe(2);
  });

  it("풀에 아무도 없으면 1", () => expect(availablePcs(pool([]), "now")).toBe(1));

  it("hostname이 비면 부하기마다 다른 PC", () => {
    expect(availablePcs(pool([worker({ hostname: "" }), worker({ hostname: "" })]), "now")).toBe(2);
  });
});
