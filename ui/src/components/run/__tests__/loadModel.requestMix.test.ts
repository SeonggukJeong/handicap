import { describe, expect, it } from "vitest";
import { ProfileSchema, RequestMixSchema } from "../../../api/schemas";
import {
  mixProfile,
  RATE_MIX,
  SHARE_MIX,
  START_MIX,
} from "../../../api/__tests__/requestMixFixtures";
import { deriveLoadMode, formLoadMode, profileVuDisplay, requestMixPeak } from "../loadModel";
import { capacityMode, reduceProfileToCapacity } from "../capacityConflict";

const parse = (m: unknown) => RequestMixSchema.parse(m);

describe("요청별 목표의 모드와 최고점", () => {
  it("deriveLoadMode는 {open, mix}, VU는 해당 없음", () => {
    const p = ProfileSchema.parse(mixProfile());
    expect(deriveLoadMode(p)).toEqual({ loadModel: "open", rateMode: "mix" });
    expect(profileVuDisplay(p)).toEqual({ kind: "open" });
  });

  it("formLoadMode는 mix를 막고 폼에는 {open, fixed}를 준다", () => {
    expect(formLoadMode(ProfileSchema.parse(mixProfile()))).toEqual({
      loadModel: "open",
      rateMode: "fixed",
      blocked: true,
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
