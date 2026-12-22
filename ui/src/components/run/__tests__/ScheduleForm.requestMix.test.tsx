import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { ScheduleForm } from "../ScheduleForm";
import * as schedApi from "../../../api/schedules";
import { ProfileSchema } from "../../../api/schemas";
import { mixProfile } from "../../../api/__tests__/requestMixFixtures";

vi.mock("../../../api/hooks", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../../api/hooks")>();
  return { ...actual, usePoolWorkers: () => ({ data: undefined }) };
});

const BLOCKED =
  "이 설정은 요청별 목표로 실행합니다. 이 화면에서는 아직 고칠 수 없어 저장과 실행을 막았습니다.";

beforeEach(() => {
  vi.spyOn(schedApi, "previewNext").mockResolvedValue([1]);
  vi.stubGlobal(
    "fetch",
    vi
      .fn()
      .mockResolvedValue({ ok: true, status: 200, json: () => Promise.resolve({ scenarios: [] }) }),
  );
});

function renderForm(profile: unknown) {
  const onSubmit = vi.fn();
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={qc}>
      <ScheduleForm
        scenarioOptions={[{ id: "s1", name: "scn" }]}
        onSubmit={onSubmit}
        submitting={false}
        initial={{
          name: "nightly",
          scenario_id: "s1",
          profile: ProfileSchema.parse(profile),
          env: {},
          trigger: { kind: "cron", cron_expr: "0 2 * * *" },
          enabled: true,
        }}
      />
    </QueryClientProvider>,
  );
  return onSubmit;
}

describe("ScheduleForm — 요청별 목표", () => {
  it("request_mix_blocks_schedule_save", async () => {
    const user = userEvent.setup();
    const onSubmit = renderForm(mixProfile());
    expect(screen.getByRole("alert")).toHaveTextContent(BLOCKED);
    expect(screen.getByRole("button", { name: "저장" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "저장" }));
    expect(onSubmit).not.toHaveBeenCalled();
  });

  it("대조: 같은 예약이 고정 RPS면 저장할 수 있다", () => {
    renderForm({ vus: 0, duration_seconds: 10, target_rps: 7, max_in_flight: 20 });
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "저장" })).toBeEnabled();
  });
});
