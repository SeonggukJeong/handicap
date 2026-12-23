import { describe, expect, it } from "vitest";
import { ProfileSchema, RequestMixSchema } from "../../../api/schemas";
import {
  mixProfile,
  RATE_MIX,
  SHARE_MIX,
  START_MIX,
} from "../../../api/__tests__/requestMixFixtures";
import type { DataBinding } from "../../../api/schemas";
import type { Scenario } from "../../../scenario/model";
import {
  buildLoadProfile,
  deriveLoadMode,
  formLoadMode,
  loadModelErrors,
  profileVuDisplay,
  requestMixPeak,
  type LoadModelState,
} from "../loadModel";
import { capacityMode, reduceProfileToCapacity } from "../capacityConflict";
import { loadFieldsForNotices, setupNotices } from "../setupNoticeRules";
import { setupShareView } from "../setupShareView";
import { STAIR_DEFAULTS } from "../stair";

const parse = (m: unknown) => RequestMixSchema.parse(m);

describe("요청별 목표의 모드와 최고점", () => {
  it("deriveLoadMode는 {open, mix}, VU는 해당 없음", () => {
    const p = ProfileSchema.parse(mixProfile());
    expect(deriveLoadMode(p)).toEqual({ loadModel: "open", rateMode: "mix" });
    expect(profileVuDisplay(p)).toEqual({ kind: "open" });
  });

  it("formLoadMode는 mix를 그대로 준다", () => {
    expect(formLoadMode(ProfileSchema.parse(mixProfile()))).toEqual({
      loadModel: "open",
      rateMode: "mix",
      blocked: false,
    });
    expect(formLoadMode({ target_rps: 5 })).toEqual({
      loadModel: "open",
      rateMode: "fixed",
      blocked: false,
    });
    expect(formLoadMode({})).toEqual({ loadModel: "closed", rateMode: "fixed", blocked: false });
  });

  it("requestMixPeak: rate는 요청 줄 합(흐름 줄 제외), share는 total_rps", () => {
    expect(requestMixPeak(parse(RATE_MIX))).toEqual({ kind: "rps", value: 540 });
    expect(requestMixPeak(parse(SHARE_MIX))).toEqual({ kind: "rps", value: 540 });
    expect(requestMixPeak(parse(START_MIX))).toEqual({ kind: "starts", value: 20 });
    expect(requestMixPeak(parse({ ...START_MIX, entry: "share", rows: [{ flow: "a" }] }))).toEqual({
      kind: "starts",
      value: 20,
    });
  });

  it("용량 부족은 max_in_flight만 줄이고 request_mix는 그대로", () => {
    const p = ProfileSchema.parse(mixProfile());
    expect(capacityMode(p)).toBe("open");
    const r = reduceProfileToCapacity(p, 7, 30);
    expect(r).toEqual({ ...p, max_in_flight: 7 });
    expect(r.request_mix).toEqual(RATE_MIX);
  });
});

// 다른 방식의 칸은 모두 채워 둔다 — 요청별 본문에 새지 않는지 본다.
const state = (over: Partial<LoadModelState> = {}): LoadModelState => ({
  loadModel: "open",
  rateMode: "mix",
  requestMix: parse(RATE_MIX),
  vus: 5,
  duration: 30,
  rampUp: 3,
  rampOpen: 4,
  discard: 5,
  targetRps: "100",
  maxInFlight: "200",
  stages: [{ target: "100", duration_seconds: "30" }],
  thinkMin: "100",
  thinkMax: "200",
  thinkSeed: "7",
  rampDown: "immediate",
  workerCount: "1",
  gracefulCap: "9",
  stair: { ...STAIR_DEFAULTS, targets: "100,200" },
  ...over,
});

describe("buildLoadProfile — 요청별", () => {
  const shape = { vus: 0, duration_seconds: 0, ramp_up_seconds: 0, max_in_flight: 200 };

  it("요청별 칸만 싣는다", () => {
    const p = buildLoadProfile(state());
    expect(Object.keys(p).sort()).toEqual(
      ["duration_seconds", "max_in_flight", "ramp_up_seconds", "request_mix", "vus"].sort(),
    );
    expect(p).toEqual({ ...shape, request_mix: RATE_MIX });
  });

  it("워커 수가 2 이상이면 worker_count", () => {
    expect(buildLoadProfile(state({ workerCount: "3" }))).toEqual({
      ...shape,
      request_mix: RATE_MIX,
      worker_count: 3,
    });
  });

  it("보낼 수 없는 목표면 request_mix 키만 빠지고 mixInvalid", () => {
    const s = state({ requestMix: null });
    const p = buildLoadProfile(s);
    expect("request_mix" in p).toBe(false);
    expect(p).toEqual(shape);
    expect(loadModelErrors(s).mixInvalid).toBe(true);
    expect(loadModelErrors(state()).mixInvalid).toBe(false);
  });

  it.each([
    ["open", "fixed"],
    ["open", "curve"],
    ["open", "stair"],
    ["closed", "fixed"],
    ["closed", "curve"],
  ] as const)("%s/%s에는 초안이 있어도 request_mix가 없고 mixInvalid가 아니다", (m, r) => {
    const s = state({ loadModel: m, rateMode: r });
    expect("request_mix" in buildLoadProfile(s)).toBe(false);
    expect(buildLoadProfile({ ...s, requestMix: null })).toEqual(buildLoadProfile(s));
    expect(loadModelErrors({ ...s, requestMix: null }).mixInvalid).toBe(false);
  });
});

describe("준비 스텝 안내는 요청별에서 동시 요청 상한을 쓴다", () => {
  const scenario = {
    version: 1,
    name: "s",
    variables: {},
    setup: {
      steps: [
        {
          type: "http",
          id: "01S",
          name: "토큰",
          request: { method: "GET", url: "http://x/{{user}}", headers: {} },
          assert: [],
          extract: [],
        },
      ],
    },
    steps: [],
  } as unknown as Scenario;
  const fields = loadFieldsForNotices({
    loadModel: "open",
    rateMode: "mix",
    vus: 1,
    rampUp: 0,
    stages: [{ target: "9" }],
    maxInFlight: "40",
  });
  const bindings: DataBinding[] = [
    {
      dataset_id: "D",
      policy: "per_vu",
      mappings: [{ kind: "column", var: "user", column: "user" }],
    },
  ];

  it("loadFieldsForNotices → setupNotices", () => {
    expect(fields).toMatchObject({ loadModel: "open", rateMode: "mix", maxInFlight: 40 });
    expect(setupNotices({ scenario, ...fields, bindings, rowCounts: { D: 10 } })).toEqual([
      { kind: "shared_rows", rows: 10, units: 40, unit: "slot" },
    ]);
  });

  it("setupShareView", () => {
    const v = setupShareView({
      scenario,
      ...fields,
      bindings,
      datasets: null,
      simpleMode: false,
      poolMode: false,
      selected: null,
    });
    expect(v.unit).toBe("slot");
    expect(v.perUnit).toEqual({ count: 40, max: true });
  });
});
