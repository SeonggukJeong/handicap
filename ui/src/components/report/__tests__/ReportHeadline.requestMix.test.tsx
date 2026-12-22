import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { ReportHeadline } from "../ReportHeadline";
import { ProfileSchema, type ReportSummary } from "../../../api/schemas";
import { mixProfile } from "../../../api/__tests__/requestMixFixtures";

const SUMMARY: ReportSummary = {
  count: 12345,
  errors: 37,
  rps: 9.4,
  duration_seconds: 1320,
  mean_ms: 150,
  p50_ms: 80,
  p95_ms: 210,
  p99_ms: 450,
};

describe("ReportHeadline — 요청별 목표", () => {
  it("VU도 곡선도 말하지 않는다", () => {
    render(
      <ReportHeadline
        summary={SUMMARY}
        profile={ProfileSchema.parse(mixProfile())}
        verdict={null}
      />,
    );
    const region = screen.getByRole("region", { name: "쉬운 요약" });
    expect(region).toHaveTextContent(
      "22분 동안 요청별 목표로 12,345회 요청 — 95%가 0.21초 안에 응답, 에러 0.3%",
    );
    expect(region).not.toHaveTextContent("VU");
    expect(region).not.toHaveTextContent("곡선");
    expect(region).not.toHaveTextContent("동시 사용자");
  });
});
