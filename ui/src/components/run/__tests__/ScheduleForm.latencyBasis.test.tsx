import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { ScheduleForm } from "../ScheduleForm";
import type { Profile } from "../../../api/schemas";
import * as schedApi from "../../../api/schedules";
import { ko } from "../../../i18n/ko";

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });
}

function settingRow(value: number) {
  return {
    key: "default_latency_basis",
    label: "새 run의 기본 응답 시간 기준",
    group: "run_defaults",
    value,
    default: 1,
    min: 0,
    max: 1,
    unit: "",
    mutable: true,
    source: value === 1 ? "default" : "override",
  };
}

function stubBackend(basisSetting: number | "fail") {
  vi.stubGlobal(
    "fetch",
    vi.fn().mockImplementation((url: string) => {
      if (String(url).endsWith("/api/settings")) {
        if (basisSetting === "fail") return Promise.resolve(jsonResponse({ error: "x" }, 500));
        return Promise.resolve(jsonResponse({ settings: [settingRow(basisSetting)] }));
      }
      return Promise.resolve(jsonResponse({ scenarios: [], datasets: [] }));
    }),
  );
}

beforeEach(() => {
  vi.spyOn(schedApi, "previewNext").mockResolvedValue([1]);
});

const BASE_PROFILE = {
  vus: 3,
  duration_seconds: 10,
  ramp_up_seconds: 0,
  loop_breakdown_cap: 256,
  http_timeout_seconds: 30,
};

function editInitial(extra: Record<string, unknown> = {}) {
  return {
    name: "nightly",
    scenario_id: "s1",
    profile: { ...BASE_PROFILE, ...extra } as Profile,
    env: {},
    trigger: { kind: "cron" as const, cron_expr: "0 2 * * *" },
    enabled: true,
  };
}

function renderForm(initial?: ReturnType<typeof editInitial>) {
  const onSubmit = vi.fn();
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={qc}>
      <ScheduleForm
        scenarioOptions={[{ id: "s1", name: "scn" }]}
        onSubmit={onSubmit}
        submitting={false}
        {...(initial ? { initial } : {})}
      />
    </QueryClientProvider>,
  );
  return onSubmit;
}

async function fillAndSave(onSubmit: ReturnType<typeof vi.fn>, isNew: boolean) {
  const user = userEvent.setup();
  if (isNew) {
    await user.type(screen.getByLabelText(/이름/), "nightly");
    await user.selectOptions(screen.getByLabelText(/시나리오/), "s1");
  }
  await user.click(screen.getByRole("button", { name: "저장" }));
  await waitFor(() => expect(onSubmit).toHaveBeenCalled());
  return onSubmit.mock.calls[0][0].profile as Record<string, unknown>;
}

describe("ScheduleForm — 응답 시간 기준 절", () => {
  it("새 스케줄은 설정 기본값 0이면 header를 보낸다", async () => {
    stubBackend(0);
    const onSubmit = renderForm();
    await screen.findByText(ko.latencyBasis.name.header);
    const profile = await fillAndSave(onSubmit, true);
    expect(profile.latency_basis).toBe("header");
  });

  it("새 스케줄은 설정 읽기가 실패하면 body를 보낸다", async () => {
    stubBackend("fail");
    const onSubmit = renderForm();
    await screen.findByText(ko.latencyBasis.name.body);
    const profile = await fillAndSave(onSubmit, true);
    expect(profile.latency_basis).toBe("body");
  });

  it("기준 없는 편집 스케줄은 헤더까지 · 기본값에서 바꿈으로 열리고 header를 보낸다", async () => {
    stubBackend(1);
    const onSubmit = renderForm(editInitial());
    expect(
      await screen.findByText(`${ko.latencyBasis.name.header} · ${ko.latencyBasis.changed}`),
    ).toBeInTheDocument();
    const profile = await fillAndSave(onSubmit, false);
    expect(profile.latency_basis).toBe("header");
  });

  it("latency_basis body인 편집 스케줄은 body를 보낸다", async () => {
    stubBackend(0);
    const onSubmit = renderForm(editInitial({ latency_basis: "body" }));
    expect(
      await screen.findByText(`${ko.latencyBasis.name.body} · ${ko.latencyBasis.changed}`),
    ).toBeInTheDocument();
    const profile = await fillAndSave(onSubmit, false);
    expect(profile.latency_basis).toBe("body");
  });

  it("절은 기본 접힘이다", async () => {
    stubBackend(1);
    renderForm();
    const toggle = await screen.findByRole("button", { name: ko.latencyBasis.title });
    expect(toggle).toHaveAttribute("aria-expanded", "false");
  });
});
