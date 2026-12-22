import { describe, it, expect, vi, beforeEach } from "vitest";
import { act, render, screen, waitFor, fireEvent, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { ScheduleForm } from "../ScheduleForm";
import type { Profile } from "../../../api/schemas";
import * as schedApi from "../../../api/schedules";
import { ko } from "../../../i18n/ko";
import { usePoolWorkers } from "../../../api/hooks";

const mockUsePoolWorkers = vi.fn();
vi.mock("../../../api/hooks", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../../api/hooks")>();
  return { ...actual, usePoolWorkers: () => mockUsePoolWorkers() };
});

function wrap(ui: React.ReactElement) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(<QueryClientProvider client={qc}>{ui}</QueryClientProvider>);
}

beforeEach(() => {
  mockUsePoolWorkers.mockReturnValue({ data: undefined } as unknown as ReturnType<
    typeof usePoolWorkers
  >);
  vi.spyOn(schedApi, "previewNext").mockResolvedValue([1]);
  vi.stubGlobal(
    "fetch",
    vi
      .fn()
      .mockResolvedValue({ ok: true, status: 200, json: () => Promise.resolve({ scenarios: [] }) }),
  );
});

function stubScenarioYaml(yaml: string) {
  vi.stubGlobal(
    "fetch",
    vi.fn().mockImplementation((url: string) => {
      const body = String(url).includes("/api/scenarios/s1")
        ? { id: "s1", name: "scn", yaml, version: 1, created_at: 1, updated_at: 1, group: null }
        : { datasets: [], scenarios: [] };
      return Promise.resolve(
        new Response(JSON.stringify(body), {
          status: 200,
          headers: { "content-type": "application/json" },
        }),
      );
    }),
  );
}

const SETUP_STEP_YAML = `  - id: 01ARZ3NDEKTSV4RRFFQ69G5FA1
    name: a
    type: http
    request:
      method: GET
      url: "http://x/a"
`;

describe("ScheduleForm — 준비 스텝 안내", () => {
  async function pick(yaml: string) {
    stubScenarioYaml(yaml);
    const user = userEvent.setup();
    wrap(
      <ScheduleForm
        scenarioOptions={[{ id: "s1", name: "scn" }]}
        onSubmit={vi.fn()}
        submitting={false}
      />,
    );
    await user.selectOptions(screen.getByLabelText(/시나리오/), "s1");
  }

  it("스케줄 폼에도 본 스텝 없음 경고가 뜬다", async () => {
    await pick(`version: 1\nname: s\nsetup:\n  steps:\n${SETUP_STEP_YAML}steps: []\n`);
    expect(
      await screen.findByText("본 스텝이 없습니다. 준비 스텝만 한 번 실행하고 run이 끝납니다."),
    ).toBeInTheDocument();
  });

  it("스케줄 폼에도 같은 안내가 뜬다", async () => {
    await pick(
      `version: 1\nname: s\nsetup:\n  steps:\n${SETUP_STEP_YAML}steps:\n${SETUP_STEP_YAML.replace("FA1", "FA2")}`,
    );
    await userEvent.click(await screen.findByRole("radio", { name: "VU마다 한 번씩" }));
    expect(
      await screen.findByText(
        "준비 스텝이 VU 수만큼 한꺼번에 나갑니다. 상승 시간을 두면 나눠서 나갑니다.",
      ),
    ).toBeInTheDocument();
  });
});

describe("ScheduleForm", () => {
  it("HTTP 타임아웃이 invalid면 저장이 비활성이고 사유 블록이 보인다", async () => {
    const user = userEvent.setup();
    wrap(
      <ScheduleForm
        scenarioOptions={[{ id: "s1", name: "scn" }]}
        onSubmit={vi.fn()}
        submitting={false}
      />,
    );
    const timeout = screen.getByLabelText(/HTTP 타임아웃/);
    await user.clear(timeout);
    await user.type(timeout, "601");
    expect(screen.getByRole("button", { name: /저장/ })).toBeDisabled();
    const status = screen.getByRole("status");
    expect(status).toHaveTextContent(/HTTP 타임아웃은 1 ~ 600초 사이/);
  });

  it("submits a ScheduleInput with name + trigger + profile + enabled", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn();
    wrap(
      <ScheduleForm
        scenarioOptions={[{ id: "s1", name: "scn" }]}
        onSubmit={onSubmit}
        submitting={false}
      />,
    );

    await user.type(screen.getByLabelText(/이름/), "nightly");
    await user.selectOptions(screen.getByLabelText(/시나리오/), "s1");
    // 트리거: daily 02:00 (기본 모드 daily, 기본 time 02:00)
    await user.click(screen.getByRole("button", { name: /저장/ }));

    await waitFor(() => expect(onSubmit).toHaveBeenCalled());
    const input = onSubmit.mock.calls[0][0];
    expect(input.name).toBe("nightly");
    expect(input.scenario_id).toBe("s1");
    expect(input.trigger).toEqual({ kind: "cron", cron_expr: "0 2 * * *" });
    expect(input.enabled).toBe(true);
    expect(input.profile.vus).toBeGreaterThanOrEqual(1);
  });

  it("disables 저장 until name + scenario + valid trigger are set", () => {
    wrap(
      <ScheduleForm
        scenarioOptions={[{ id: "s1", name: "scn" }]}
        onSubmit={vi.fn()}
        submitting={false}
      />,
    );
    expect(screen.getByRole("button", { name: /저장/ })).toBeDisabled();
  });

  it("vu_stages 든 initial → closed+curve 역도출 + stage 행·rampDown 시드 (Task 8)", () => {
    wrap(
      <ScheduleForm
        scenarioOptions={[{ id: "s1", name: "scn" }]}
        onSubmit={vi.fn()}
        submitting={false}
        initial={{
          name: "nightly",
          scenario_id: "s1",
          profile: {
            vus: 0,
            duration_seconds: 0,
            ramp_up_seconds: 0,
            loop_breakdown_cap: 256,
            http_timeout_seconds: 30,
            vu_stages: [{ target: 7, duration_seconds: 11 }],
            ramp_down: "immediate",
          } as Profile,
          env: {},
          trigger: { kind: "cron", cron_expr: "0 2 * * *" },
          enabled: true,
        }}
      />,
    );
    expect(screen.getByRole("radio", { name: "곡선" })).toBeChecked();
    expect(screen.getByRole("radio", { name: /사용자 수 기준/ })).toBeChecked();
    expect(screen.getByLabelText("스테이지 0 목표")).toHaveValue(7);
    expect(screen.getByRole("radio", { name: /즉시 줄이기/ })).toBeChecked();
  });

  it("prefills fields in edit mode (name, enabled, cron trigger)", async () => {
    const onSubmit = vi.fn();
    wrap(
      <ScheduleForm
        scenarioOptions={[{ id: "s1", name: "scn" }]}
        onSubmit={onSubmit}
        submitting={false}
        initial={{
          name: "existing",
          scenario_id: "s1",
          profile: {
            vus: 3,
            duration_seconds: 10,
            ramp_up_seconds: 0,
            loop_breakdown_cap: 256,
            http_timeout_seconds: 30,
          } as Profile,
          env: { BASE_URL: "https://x" },
          trigger: { kind: "cron", cron_expr: "0 2 * * *" },
          enabled: false,
        }}
      />,
    );
    expect((screen.getByLabelText(/이름/) as HTMLInputElement).value).toBe("existing");
    expect((screen.getByLabelText(/시나리오/) as HTMLSelectElement).value).toBe("s1");
    // enabled=false → checkbox unchecked
    const enabledCheckbox = screen.getByRole("checkbox", { name: /활성화/ });
    expect(enabledCheckbox).not.toBeChecked();
  });

  it("SLO section toggles via aria-expanded (Section collapsible 전환 후도 보존)", async () => {
    wrap(
      <ScheduleForm
        scenarioOptions={[{ id: "s1", name: "scn" }]}
        onSubmit={vi.fn()}
        submitting={false}
      />,
    );
    const toggle = screen.getByRole("button", { name: /SLO 기준/ });
    expect(toggle).toHaveAttribute("aria-expanded");
  });

  // ── §B9 리뷰 Should-fix: gracefulCapInvalid 게이트 회귀 테스트 (RunDialog.test.tsx
  // 미러 — RunDialog는 동일 게이트에 전용 테스트가 있으나 ScheduleForm엔 없었다) ──────
  it("closed+curve: 저장 disabled when graceful cap is invalid (gracefulCapInvalid 게이트, §B9)", async () => {
    const user = userEvent.setup();
    wrap(
      <ScheduleForm
        scenarioOptions={[{ id: "s1", name: "scn" }]}
        onSubmit={vi.fn()}
        submitting={false}
      />,
    );
    // closed가 기본 — 곡선(rateMode)만 전환하면 closed+curve+graceful(rampDown 기본값)
    await user.click(screen.getByRole("radio", { name: "곡선" }));
    const capInput = screen.getByLabelText(/느슨한 감축 상한/);
    await user.type(capInput, "0");
    expect(screen.getByRole("button", { name: /저장/ })).toBeDisabled();
  });

  // ── B4: ScheduleForm은 추천/바로실행 프레이밍을 렌더하지 않는다 (R6/R10) ────────
  it("ScheduleForm은 추천/바로실행 프레이밍을 안 보인다", () => {
    wrap(
      <ScheduleForm
        scenarioOptions={[{ id: "s1", name: "scn" }]}
        onSubmit={vi.fn()}
        submitting={false}
      />,
    );
    expect(
      screen.queryByText("기본값이 채워져 있어 바로 실행할 수 있습니다 — 대상에 맞게 조정하세요."),
    ).not.toBeInTheDocument();
    expect(screen.queryByText("추천")).not.toBeInTheDocument();
  });

  it("저장된 connect_timeout_seconds가 편집 저장 라운드트립에서 보존된다", async () => {
    // 입력이 init에서 시드되므로 무수정 저장 시 값이 그대로 실린다(구 pass-through의 의미 계승).
    const user = userEvent.setup();
    const onSubmit = vi.fn();
    wrap(
      <ScheduleForm
        scenarioOptions={[{ id: "s1", name: "scn" }]}
        onSubmit={onSubmit}
        submitting={false}
        initial={{
          name: "nightly",
          scenario_id: "s1",
          profile: {
            vus: 1,
            duration_seconds: 5,
            ramp_up_seconds: 0,
            loop_breakdown_cap: 256,
            http_timeout_seconds: 30,
            connect_timeout_seconds: 3,
          } as Profile,
          env: {},
          trigger: { kind: "cron", cron_expr: "0 2 * * *" },
          enabled: true,
        }}
      />,
    );
    await user.click(screen.getByRole("button", { name: /저장/ }));
    expect(onSubmit.mock.calls[0][0].profile.connect_timeout_seconds).toBe(3);
  });

  it("connect_timeout이 http_timeout 이상이면 저장을 막고 일반 검증 문구를 보인다", async () => {
    const user = userEvent.setup();
    wrap(
      <ScheduleForm
        scenarioOptions={[{ id: "s1", name: "scn" }]}
        onSubmit={vi.fn()}
        submitting={false}
        initial={{
          name: "n",
          scenario_id: "s1",
          profile: {
            vus: 1,
            duration_seconds: 5,
            ramp_up_seconds: 0,
            loop_breakdown_cap: 256,
            http_timeout_seconds: 30,
            connect_timeout_seconds: 5,
          } as Profile,
          env: {},
          trigger: { kind: "cron", cron_expr: "0 2 * * *" },
          enabled: true,
        }}
      />,
    );
    await user.clear(screen.getByLabelText(ko.loadModel.httpTimeout));
    await user.type(screen.getByLabelText(ko.loadModel.httpTimeout), "3");
    expect(screen.getByText(ko.validation.connectTimeout)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /저장/ })).toBeDisabled();
  });

  it("US2: 시드된 connect_timeout을 비우고 저장하면 키 자체가 빠진다", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn();
    wrap(
      <ScheduleForm
        scenarioOptions={[{ id: "s1", name: "scn" }]}
        onSubmit={onSubmit}
        submitting={false}
        initial={{
          name: "n",
          scenario_id: "s1",
          profile: {
            vus: 1,
            duration_seconds: 5,
            ramp_up_seconds: 0,
            loop_breakdown_cap: 256,
            http_timeout_seconds: 30,
            connect_timeout_seconds: 3,
          } as Profile,
          env: {},
          trigger: { kind: "cron", cron_expr: "0 2 * * *" },
          enabled: true,
        }}
      />,
    );
    const input = screen.getByLabelText(ko.loadModel.connectTimeout);
    // 시드 실증 — 빈 칸이면 아래 not.toHaveProperty가 공허 통과한다(auto-seed 공허 클래스).
    expect(input).toHaveValue(3);
    await user.clear(input);
    await user.click(screen.getByRole("button", { name: /저장/ }));
    expect(onSubmit.mock.calls[0][0].profile).not.toHaveProperty("connect_timeout_seconds");
  });

  it("US1: connect_timeout을 입력해 저장하면 숫자로 실린다", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn();
    wrap(
      <ScheduleForm
        scenarioOptions={[{ id: "s1", name: "scn" }]}
        onSubmit={onSubmit}
        submitting={false}
      />,
    );
    await user.type(screen.getByLabelText(/이름/), "nightly");
    await user.selectOptions(screen.getByLabelText(/시나리오/), "s1");
    // 트리거: 기본 daily 02:00 → trigger != null (기존 :54-59 저장 케이스와 동일 전제)
    // 새 스케줄은 기본값 10이 이미 든 채로 열리므로 비우고 5를 입력한다.
    await user.clear(screen.getByLabelText(ko.loadModel.connectTimeout));
    await user.type(screen.getByLabelText(ko.loadModel.connectTimeout), "5");
    await user.click(screen.getByRole("button", { name: /저장/ }));
    await waitFor(() => expect(onSubmit).toHaveBeenCalled());
    expect(onSubmit.mock.calls[0][0].profile.connect_timeout_seconds).toBe(5);
  });

  it("비정수 connect_timeout은 저장을 막는다", () => {
    wrap(
      <ScheduleForm
        scenarioOptions={[{ id: "s1", name: "scn" }]}
        onSubmit={vi.fn()}
        submitting={false}
      />,
    );
    const input = screen.getByLabelText(ko.loadModel.connectTimeout);
    fireEvent.change(input, { target: { value: "1.5" } });
    expect(input).toHaveValue(1.5); // 착지 확인 — sanitize가 지웠으면 아래가 공허해진다
    expect(screen.getByText(ko.validation.connectTimeout)).toBeInTheDocument();
    expect(input).toHaveAttribute("aria-invalid", "true"); // 유일한 인라인 신호 가드(spec §3-1, 리뷰 M2)
    expect(screen.getByRole("button", { name: /저장/ })).toBeDisabled();
  });

  it("connect_timeout 입력에 hint가 aria-describedby로 연결된다", () => {
    wrap(
      <ScheduleForm
        scenarioOptions={[{ id: "s1", name: "scn" }]}
        onSubmit={vi.fn()}
        submitting={false}
      />,
    );
    expect(screen.getByLabelText(ko.loadModel.connectTimeout)).toHaveAccessibleDescription(
      ko.loadModel.connectTimeoutHint,
    );
  });

  it("open 모드 maxInFlight hint가 aria-describedby로 연결된다 (US2, ScheduleForm 통합)", async () => {
    const user = userEvent.setup();
    wrap(
      <ScheduleForm
        scenarioOptions={[{ id: "s1", name: "scn" }]}
        onSubmit={vi.fn()}
        submitting={false}
      />,
    );
    await user.click(screen.getByRole("radio", { name: /도착률 기준/ }));
    expect(screen.getByLabelText(ko.loadModel.maxInFlight)).toHaveAccessibleDescription(
      ko.loadModel.maxInFlightHint,
    );
  });

  it("루프 시나리오 선택 시 loopCap hint가 aria-describedby로 연결된다 (#4, US2)", async () => {
    const user = userEvent.setup();
    const LOOP_YAML = [
      "version: 1",
      "name: loop-scn",
      "steps:",
      '  - id: "01HX0000000000000000000001"',
      "    name: L",
      "    type: loop",
      "    repeat: 2",
      "    do:",
      '      - id: "01HX0000000000000000000002"',
      "        name: ping",
      "        type: http",
      "        request:",
      "          method: GET",
      '          url: "/ping"',
    ].join("\n");
    vi.stubGlobal(
      "fetch",
      vi.fn((url: RequestInfo | URL) =>
        Promise.resolve(
          String(url).includes("/scenarios/s1")
            ? new Response(
                JSON.stringify({
                  id: "s1",
                  name: "loop-scn",
                  yaml: LOOP_YAML,
                  version: 1,
                  created_at: 1754200000000,
                  updated_at: 1754200000000,
                  group: null,
                }),
                { status: 200, headers: { "content-type": "application/json" } },
              )
            : new Response(JSON.stringify({ scenarios: [] }), {
                status: 200,
                headers: { "content-type": "application/json" },
              }),
        ),
      ),
    );
    wrap(
      <ScheduleForm
        scenarioOptions={[{ id: "s1", name: "loop-scn" }]}
        onSubmit={vi.fn()}
        submitting={false}
      />,
    );
    await user.selectOptions(screen.getByLabelText(/시나리오/), "s1");
    const input = await screen.findByLabelText(ko.loadModel.loopCap);
    expect(input).toHaveAccessibleDescription(ko.loadModel.loopCapHint);
  });
});

describe("ScheduleForm — 계단", () => {
  const stairProfile = {
    vus: 0,
    duration_seconds: 0,
    ramp_up_seconds: 0,
    loop_breakdown_cap: 256,
    http_timeout_seconds: 30,
    max_in_flight: 50,
    stair: {
      targets: [100, 200, 300],
      hold_seconds: 60,
      ramp_seconds: 5,
      discard_seconds: 15,
    },
    stages: [
      { target: 100, duration_seconds: 5 },
      { target: 100, duration_seconds: 60 },
    ],
  } as Profile;

  function renderStair(onSubmit = vi.fn()) {
    wrap(
      <ScheduleForm
        scenarioOptions={[{ id: "s1", name: "scn" }]}
        onSubmit={onSubmit}
        submitting={false}
        initial={{
          name: "nightly",
          scenario_id: "s1",
          profile: stairProfile,
          env: {},
          trigger: { kind: "cron", cron_expr: "0 2 * * *" },
          enabled: true,
        }}
      />,
    );
    return onSubmit;
  }

  it("schedule_edit_with_stair_opens_stair_tab: 저장 스케줄 편집 → 계단 선택·목록 채움", () => {
    renderStair();
    expect(screen.getByRole("radio", { name: "계단" })).toBeChecked();
    expect(screen.getByLabelText("목표 목록 (iter/s)")).toHaveValue("100, 200, 300");
  });

  it("저장하면 stair가 그대로 가고 stages는 가지 않는다", async () => {
    const user = userEvent.setup();
    const onSubmit = renderStair();
    await user.click(screen.getByRole("button", { name: /저장/ }));
    await waitFor(() => expect(onSubmit).toHaveBeenCalled());
    const p = onSubmit.mock.calls[0][0].profile;
    expect(p.stair.targets).toEqual([100, 200, 300]);
    expect(p.stages).toBeUndefined();
  });

  it("자동 정지가 있는 저장 스케줄: 상자 값 유지, 저장 payload 동일", async () => {
    const user = userEvent.setup();
    const autoStop = {
      saturation: "first_fail" as const,
      emergency: { error_rate_pct: 8, p99_ms: 1500, consecutive_seconds: 5, min_requests: 40 },
    };
    const onSubmit = vi.fn();
    wrap(
      <ScheduleForm
        scenarioOptions={[{ id: "s1", name: "scn" }]}
        onSubmit={onSubmit}
        submitting={false}
        initial={{
          name: "nightly",
          scenario_id: "s1",
          profile: { ...stairProfile, stair: { ...stairProfile.stair!, auto_stop: autoStop } },
          env: {},
          trigger: { kind: "cron", cron_expr: "0 2 * * *" },
          enabled: true,
        }}
      />,
    );
    expect(screen.getByRole("radio", { name: /첫 실패에서 바로 정지/ })).toBeChecked();
    expect(screen.getByLabelText("오류율 %")).toHaveValue(8);
    await user.click(screen.getByRole("button", { name: /저장/ }));
    await waitFor(() => expect(onSubmit).toHaveBeenCalled());
    expect(onSubmit.mock.calls[0][0].profile.stair.auto_stop).toEqual(autoStop);
  });

  it("a 시절 저장 스케줄(auto_stop 없음): 두 체크 꺼짐, payload에 키 없음", async () => {
    const user = userEvent.setup();
    const onSubmit = renderStair();
    expect(screen.getByRole("checkbox", { name: "즉시 정지" })).not.toBeChecked();
    await user.click(screen.getByRole("button", { name: /저장/ }));
    await waitFor(() => expect(onSubmit).toHaveBeenCalled());
    expect(onSubmit.mock.calls[0][0].profile.stair).not.toHaveProperty("auto_stop");
  });

  it("잘못된 목록이면 저장이 비활성", async () => {
    const user = userEvent.setup();
    renderStair();
    const input = screen.getByLabelText("목표 목록 (iter/s)");
    await user.clear(input);
    await user.type(input, "300, 200");
    expect(screen.getByRole("button", { name: /저장/ })).toBeDisabled();
  });
});

describe("ScheduleForm — steady (상승·버림)", () => {
  it("steady 저장본으로 열면 칸이 채워지고 그대로 저장하면 같은 steady가 나간다", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn();
    wrap(
      <ScheduleForm
        scenarioOptions={[{ id: "s1", name: "scn" }]}
        onSubmit={onSubmit}
        submitting={false}
        initial={{
          name: "nightly",
          scenario_id: "s1",
          profile: {
            vus: 0,
            duration_seconds: 0,
            ramp_up_seconds: 0,
            target_rps: null,
            max_in_flight: 200,
            stages: [
              { target: 40, duration_seconds: 20 },
              { target: 40, duration_seconds: 40 },
            ],
            steady: { ramp_seconds: 20, hold_seconds: 40, discard_seconds: 5, target: 40 },
            loop_breakdown_cap: 256,
            http_timeout_seconds: 30,
          } as Profile,
          env: {},
          trigger: { kind: "cron", cron_expr: "0 2 * * *" },
          enabled: true,
        }}
      />,
    );
    expect(screen.getByRole("radio", { name: /도착률/ })).toBeChecked();
    expect(screen.getByRole("spinbutton", { name: /도착률/ })).toHaveValue(40);
    expect(screen.getByLabelText("실행 시간(초)")).toHaveValue(60);
    expect(screen.getByRole("spinbutton", { name: "상승 시간(초)" })).toHaveValue(20);
    expect(screen.getByRole("spinbutton", { name: "앞부분 버림(초)" })).toHaveValue(5);
    await user.click(screen.getByRole("button", { name: /저장/ }));
    await waitFor(() => expect(onSubmit).toHaveBeenCalled());
    const p = onSubmit.mock.calls[0][0].profile;
    expect(p.steady).toEqual({
      ramp_seconds: 20,
      hold_seconds: 40,
      discard_seconds: 5,
      target: 40,
    });
    expect(p).not.toHaveProperty("target_rps");
  });
});

describe("ScheduleForm — 새 판정 항목 다시 열기", () => {
  const criteria = {
    max_mean_ms: 3000,
    max_max_ms: 10000.5,
    max_percentiles_ms: [
      { percentile: 90, max_ms: 2500 },
      { percentile: 99.9, max_ms: 8000 },
    ],
    step_criteria: [
      { target: "A", metric: "mean_ms", op: "max" as const, threshold: 500 },
      { target: "A", metric: "p99.9_ms", op: "max" as const, threshold: 900 },
    ],
  };
  const initial = {
    name: "nightly",
    scenario_id: "s1",
    profile: {
      vus: 1,
      duration_seconds: 5,
      ramp_up_seconds: 0,
      loop_breakdown_cap: 256,
      http_timeout_seconds: 30,
      criteria,
    } as Profile,
    env: {},
    trigger: { kind: "cron" as const, cron_expr: "0 2 * * *" },
    enabled: true,
  };

  it("수정 열기 → 그대로 저장하면 같은 criteria, SLO 기준 섹션이 펼쳐져 있다", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn();
    wrap(
      <ScheduleForm
        scenarioOptions={[{ id: "s1", name: "scn" }]}
        onSubmit={onSubmit}
        submitting={false}
        initial={initial}
      />,
    );
    expect(screen.getByRole("button", { name: /SLO 기준/ })).toHaveAttribute(
      "aria-expanded",
      "true",
    );
    expect(screen.getByLabelText("평균 응답 시간(ms)")).toHaveValue(3000);
    expect(screen.getByLabelText("최대 응답 시간(ms)")).toHaveValue(10000.5);
    expect(screen.getByLabelText("백분위 1")).toHaveValue(90);
    expect(screen.getByLabelText("기준 1")).toHaveValue(2500);
    expect(screen.getByLabelText("백분위 2")).toHaveValue(99.9);
    expect(screen.getByLabelText("기준 2")).toHaveValue(8000);
    await user.click(screen.getByRole("button", { name: /저장/ }));
    expect(onSubmit.mock.calls[0][0].profile.criteria).toEqual(criteria);
  });

  it("schedule_edit_keeps_setup_share", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn();
    wrap(
      <ScheduleForm
        scenarioOptions={[{ id: "s1", name: "scn" }]}
        onSubmit={onSubmit}
        submitting={false}
        initial={{ ...initial, profile: { ...initial.profile, setup_share: "once" } }}
      />,
    );
    await user.click(screen.getByRole("button", { name: /저장/ }));
    expect(onSubmit.mock.calls[0][0].profile.setup_share).toBe("once");
  });

  describe("준비 방식을 미리 골라 둔다", () => {
    const WITH_SETUP = `version: 1\nname: s\nsetup:\n  steps:\n${SETUP_STEP_YAML}steps:\n${SETUP_STEP_YAML.replace("FA1", "FA2")}`;

    it("새 스케줄은 모두 같은 값이면 「딱 한 번만」으로 저장된다", async () => {
      stubScenarioYaml(WITH_SETUP);
      const user = userEvent.setup();
      const onSubmit = vi.fn();
      wrap(
        <ScheduleForm
          scenarioOptions={[{ id: "s1", name: "scn" }]}
          onSubmit={onSubmit}
          submitting={false}
        />,
      );
      await user.type(screen.getByLabelText(/이름/), "nightly");
      await user.selectOptions(screen.getByLabelText(/시나리오/), "s1");
      expect(await screen.findByRole("radio", { name: "딱 한 번만" })).toBeChecked();
      await user.click(screen.getByRole("button", { name: /저장/ }));
      expect(onSubmit.mock.calls[0][0].profile.setup_share).toBe("once");
    });

    it("저장된 스케줄에 키가 없으면 그대로 VU마다 한 번씩이다", async () => {
      stubScenarioYaml(WITH_SETUP);
      const user = userEvent.setup();
      const onSubmit = vi.fn();
      wrap(
        <ScheduleForm
          scenarioOptions={[{ id: "s1", name: "scn" }]}
          onSubmit={onSubmit}
          submitting={false}
          initial={{ ...initial, profile: { ...initial.profile, vus: 2 } }}
        />,
      );
      expect(await screen.findByRole("radio", { name: /마다 한 번씩$/ })).toBeChecked();
      await user.click(screen.getByRole("button", { name: /저장/ }));
      expect(onSubmit.mock.calls[0][0].profile).not.toHaveProperty("setup_share");
    });
  });

  describe("setup_share와 파싱된 시나리오", () => {
    const withShare = { ...initial, profile: { ...initial.profile, setup_share: "once" as const } };
    async function saveWith(yaml: string) {
      stubScenarioYaml(yaml);
      const user = userEvent.setup();
      const onSubmit = vi.fn();
      wrap(
        <ScheduleForm
          scenarioOptions={[{ id: "s1", name: "scn" }]}
          onSubmit={onSubmit}
          submitting={false}
          initial={withShare}
        />,
      );
      // 시나리오 읽기가 끝날 때까지(파싱된 시나리오 경로) 기다린다.
      await waitFor(() =>
        expect(
          (globalThis.fetch as ReturnType<typeof vi.fn>).mock.calls.some((c) =>
            String(c[0]).includes("/api/scenarios/s1"),
          ),
        ).toBe(true),
      );
      await act(async () => {
        await new Promise((r) => setTimeout(r, 50));
      });
      await user.click(screen.getByRole("button", { name: /저장/ }));
      return onSubmit.mock.calls[0][0].profile;
    }

    it("setup_steps_keep_setup_share — 준비 스텝 있는 시나리오는 once를 유지한다", async () => {
      const profile = await saveWith(
        `version: 1\nname: s\nsetup:\n  steps:\n${SETUP_STEP_YAML}steps:\n${SETUP_STEP_YAML.replace("FA1", "FA2")}`,
      );
      expect(profile.setup_share).toBe("once");
    });

    it("no_setup_steps_drops_setup_share — 준비 스텝 없는 시나리오는 키를 뺀다", async () => {
      const profile = await saveWith(
        `version: 1\nname: s\nsteps:\n${SETUP_STEP_YAML.replace("FA1", "FA2")}`,
      );
      expect(profile).not.toHaveProperty("setup_share");
    });
  });

  it("새 스케줄: SLO 기준에 최대·백분위를 적어 저장한다", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn();
    wrap(
      <ScheduleForm
        scenarioOptions={[{ id: "s1", name: "scn" }]}
        onSubmit={onSubmit}
        submitting={false}
      />,
    );
    await user.type(screen.getByLabelText(/이름/), "nightly");
    await user.selectOptions(screen.getByLabelText(/시나리오/), "s1");
    await user.click(screen.getByRole("button", { name: /SLO 기준/ }));
    await user.type(screen.getByLabelText("최대 응답 시간(ms)"), "10000");
    await user.click(screen.getByRole("button", { name: "+ 백분위 기준 추가" }));
    const p = screen.getByLabelText("백분위 1");
    await user.clear(p);
    await user.type(p, "99.9");
    await user.type(screen.getByLabelText("기준 1"), "8000");
    await user.click(screen.getByRole("button", { name: /저장/ }));
    await waitFor(() => expect(onSubmit).toHaveBeenCalled());
    expect(onSubmit.mock.calls[0][0].profile.criteria).toEqual({
      max_max_ms: 10000,
      max_percentiles_ms: [{ percentile: 99.9, max_ms: 8000 }],
    });
  });

  it("시나리오를 바꾸면 step_criteria만 빠진다", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn();
    wrap(
      <ScheduleForm
        scenarioOptions={[
          { id: "s1", name: "scn" },
          { id: "s2", name: "scn2" },
        ]}
        onSubmit={onSubmit}
        submitting={false}
        initial={initial}
      />,
    );
    await user.selectOptions(screen.getByLabelText(/시나리오/), "s2");
    await user.click(screen.getByRole("button", { name: /저장/ }));
    const c = onSubmit.mock.calls[0][0].profile.criteria;
    expect(c.max_mean_ms).toBe(3000);
    expect(c.max_percentiles_ms).toEqual(criteria.max_percentiles_ms);
    expect("step_criteria" in c).toBe(false);
  });
});

describe("ScheduleForm — 새 판정 항목 막기", () => {
  async function fill(user: ReturnType<typeof userEvent.setup>) {
    wrap(
      <ScheduleForm
        scenarioOptions={[{ id: "s1", name: "scn" }]}
        onSubmit={vi.fn()}
        submitting={false}
      />,
    );
    await user.type(screen.getByLabelText(/이름/), "nightly");
    await user.selectOptions(screen.getByLabelText(/시나리오/), "s1");
    expect(screen.getByRole("button", { name: /저장/ })).toBeEnabled();
    await user.click(screen.getByRole("button", { name: /SLO 기준/ }));
    await user.click(screen.getByRole("button", { name: "+ 백분위 기준 추가" }));
    const p = screen.getByLabelText("백분위 1");
    await user.clear(p);
    await user.type(p, "95");
    await user.type(screen.getByLabelText("기준 1"), "1");
    return p;
  }
  const reasonsBox = () => screen.queryByText(ko.runDialog.blockedReasonsIntro)?.closest("div");

  it("p=95·ms 1이면 저장이 막히고 이유가 보이며, p를 90으로 고치면 풀린다", async () => {
    const user = userEvent.setup();
    const p = await fill(user);
    expect(screen.getByRole("button", { name: /저장/ })).toBeDisabled();
    expect(screen.getByText(ko.criteria.errPercentileFixed("95"))).toBeInTheDocument();
    await user.clear(p);
    await user.type(p, "90");
    expect(screen.getByRole("button", { name: /저장/ })).toBeEnabled();
  });

  it("오류 상태로 섹션을 접으면 이유 상자에 한 줄, 펼치면 없다", async () => {
    const user = userEvent.setup();
    await fill(user);
    expect(screen.queryByText(ko.validation.criteria)).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /SLO 기준/ })); // 접기
    expect(reasonsBox()).toHaveTextContent(ko.validation.criteria);
    await user.click(screen.getByRole("button", { name: /SLO 기준/ })); // 펼치기
    expect(screen.queryByText(ko.validation.criteria)).not.toBeInTheDocument();
  });
});

describe("ScheduleForm — 연결 수립 타임아웃 기본값 (error-kind-detail)", () => {
  const baseInit = (extra: Record<string, unknown>) => ({
    name: "n",
    scenario_id: "s1",
    profile: {
      vus: 1,
      duration_seconds: 5,
      ramp_up_seconds: 0,
      loop_breakdown_cap: 256,
      http_timeout_seconds: 30,
      ...extra,
    } as Profile,
    env: {},
    trigger: { kind: "cron" as const, cron_expr: "0 2 * * *" },
    enabled: true,
  });

  async function fillNew(user: ReturnType<typeof userEvent.setup>) {
    await user.type(screen.getByLabelText(/이름/), "nightly");
    await user.selectOptions(screen.getByLabelText(/시나리오/), "s1");
  }

  function renderNew() {
    const onSubmit = vi.fn();
    wrap(
      <ScheduleForm
        scenarioOptions={[{ id: "s1", name: "scn" }]}
        onSubmit={onSubmit}
        submitting={false}
      />,
    );
    return onSubmit;
  }

  it("새 스케줄은 연결 제한 시간 10을 싣는다", async () => {
    const user = userEvent.setup();
    const onSubmit = renderNew();
    await fillNew(user);
    expect(screen.getByLabelText(ko.loadModel.connectTimeout)).toHaveValue(10);
    await user.click(screen.getByRole("button", { name: /저장/ }));
    await waitFor(() => expect(onSubmit).toHaveBeenCalled());
    expect(onSubmit.mock.calls[0][0].profile.connect_timeout_seconds).toBe(10);
  });

  it("기존 스케줄(키 없음)을 편집해도 키가 없는 채", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn();
    wrap(
      <ScheduleForm
        scenarioOptions={[{ id: "s1", name: "scn" }]}
        onSubmit={onSubmit}
        submitting={false}
        initial={baseInit({})}
      />,
    );
    expect(screen.getByLabelText(ko.loadModel.connectTimeout)).toHaveValue(null);
    await user.click(screen.getByRole("button", { name: /저장/ }));
    expect(onSubmit.mock.calls[0][0].profile).not.toHaveProperty("connect_timeout_seconds");
  });

  it("기존 스케줄(3)은 3을 유지한다", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn();
    wrap(
      <ScheduleForm
        scenarioOptions={[{ id: "s1", name: "scn" }]}
        onSubmit={onSubmit}
        submitting={false}
        initial={baseInit({ connect_timeout_seconds: 3 })}
      />,
    );
    expect(screen.getByLabelText(ko.loadModel.connectTimeout)).toHaveValue(3);
    await user.click(screen.getByRole("button", { name: /저장/ }));
    expect(onSubmit.mock.calls[0][0].profile.connect_timeout_seconds).toBe(3);
  });

  it("새 스케줄에서 HTTP 타임아웃 5 → 칸 4, 본문 4", async () => {
    const user = userEvent.setup();
    const onSubmit = renderNew();
    await fillNew(user);
    const http = screen.getByLabelText(ko.loadModel.httpTimeout);
    await user.clear(http);
    await user.type(http, "5");
    expect(screen.getByLabelText(ko.loadModel.connectTimeout)).toHaveValue(4);
    await user.click(screen.getByRole("button", { name: /저장/ }));
    await waitFor(() => expect(onSubmit).toHaveBeenCalled());
    expect(onSubmit.mock.calls[0][0].profile.connect_timeout_seconds).toBe(4);
  });

  it("새 스케줄에서 칸을 비우면 키가 없다", async () => {
    const user = userEvent.setup();
    const onSubmit = renderNew();
    await fillNew(user);
    await user.clear(screen.getByLabelText(ko.loadModel.connectTimeout));
    await user.click(screen.getByRole("button", { name: /저장/ }));
    await waitFor(() => expect(onSubmit).toHaveBeenCalled());
    expect(onSubmit.mock.calls[0][0].profile).not.toHaveProperty("connect_timeout_seconds");
  });
});

describe("ScheduleForm — 준비 스텝 실행 방식 (setup-share B)", () => {
  const SETUP_VAR_YAML = `version: 1\nname: s\nsetup:\n  steps:\n  - id: 01ARZ3NDEKTSV4RRFFQ69G5FA1\n    name: a\n    type: http\n    request:\n      method: GET\n      url: "http://x/{{u}}"\nsteps:\n  - id: 01ARZ3NDEKTSV4RRFFQ69G5FA2\n    name: b\n    type: http\n    request:\n      method: GET\n      url: "http://x/b"\n`;
  const initialProfile = {
    vus: 3,
    duration_seconds: 10,
    ramp_up_seconds: 0,
    loop_breakdown_cap: 256,
    http_timeout_seconds: 30,
  } as Profile;

  it("schedule_shows_setup_field_and_submits", async () => {
    stubScenarioYaml(SETUP_VAR_YAML);
    const user = userEvent.setup();
    const onSubmit = vi.fn();
    wrap(
      <ScheduleForm
        scenarioOptions={[{ id: "s1", name: "scn" }]}
        onSubmit={onSubmit}
        submitting={false}
      />,
    );
    await user.type(screen.getByLabelText(/이름/), "n");
    await user.selectOptions(screen.getByLabelText(/시나리오/), "s1");
    const group = await screen.findByRole("group", { name: /준비 스텝/ });
    await user.click(within(group).getByRole("radio", { name: "딱 한 번만" }));
    await user.click(screen.getByRole("button", { name: /저장/ }));
    await waitFor(() => expect(onSubmit).toHaveBeenCalled());
    expect(onSubmit.mock.calls[0][0].profile.setup_share).toBe("once");
  });

  it("disabled_schedule_can_save_unusable_per_row", async () => {
    stubScenarioYaml(SETUP_VAR_YAML);
    const user = userEvent.setup();
    const onSubmit = vi.fn();
    wrap(
      <ScheduleForm
        scenarioOptions={[{ id: "s1", name: "scn" }]}
        onSubmit={onSubmit}
        submitting={false}
        initial={{
          name: "x",
          scenario_id: "s1",
          profile: { ...initialProfile, setup_share: "per_row" } as Profile,
          env: {},
          trigger: { kind: "cron", cron_expr: "0 2 * * *" },
          enabled: true,
        }}
      />,
    );
    const group = await screen.findByRole("group", { name: /준비 스텝/ });
    expect(within(group).getByRole("radio", { name: "데이터 한 행에 한 번씩" })).toBeChecked();
    expect(screen.getByRole("button", { name: /저장/ })).toBeDisabled();
    expect(screen.getByText(ko.runDialog.setupShare.blockedReason)).toBeInTheDocument();
    await user.click(screen.getByRole("checkbox", { name: /활성화/ }));
    expect(screen.getByRole("button", { name: /저장/ })).toBeEnabled();
    await user.click(screen.getByRole("button", { name: /저장/ }));
    await waitFor(() => expect(onSubmit).toHaveBeenCalled());
    expect(onSubmit.mock.calls[0][0].profile.setup_share).toBe("per_row");
    expect(onSubmit.mock.calls[0][0].enabled).toBe(false);
  });

  it("schedule_pool_note", async () => {
    mockUsePoolWorkers.mockReturnValue({
      data: { pool_mode: true },
    } as unknown as ReturnType<typeof usePoolWorkers>);
    stubScenarioYaml(SETUP_VAR_YAML);
    const user = userEvent.setup();
    wrap(
      <ScheduleForm
        scenarioOptions={[{ id: "s1", name: "scn" }]}
        onSubmit={vi.fn()}
        submitting={false}
      />,
    );
    await user.selectOptions(screen.getByLabelText(/시나리오/), "s1");
    const group = await screen.findByRole("group", { name: /준비 스텝/ });
    await user.click(within(group).getByRole("radio", { name: "딱 한 번만" }));
    expect(
      within(group).getByText(/준비 요청은 컨트롤러가 켜진 PC에서 보냅니다/),
    ).toBeInTheDocument();
  });
});

describe("ScheduleForm — 흐름·조건 안에만 있는 loop", () => {
  const leaf =
    '{ id: 01ARZ3NDEKTSV4RRFFQ69G5FA5, name: a, type: http, request: { method: GET, url: "http://x" } }';
  const loop = `{ id: 01ARZ3NDEKTSV4RRFFQ69G5FA4, name: l, type: loop, repeat: 2, do: [${leaf}] }`;
  const head = "version: 1\nname: s\nsteps:\n  - id: 01ARZ3NDEKTSV4RRFFQ69G5FA3\n    name: n\n";

  it.each([
    ["흐름", `${head}    type: mix\n    flows:\n      - { name: x, steps: [${loop}] }\n`],
    ["조건", `${head}    type: if\n    cond: { left: a, op: eq, right: a }\n    then: [${loop}]\n`],
  ])("%s 안 loop도 집계 상한 칸이 보이고 256을 보낸다", async (_, yaml) => {
    stubScenarioYaml(yaml);
    const user = userEvent.setup();
    const onSubmit = vi.fn();
    wrap(
      <ScheduleForm
        scenarioOptions={[{ id: "s1", name: "scn" }]}
        onSubmit={onSubmit}
        submitting={false}
        initial={{
          name: "n",
          scenario_id: "s1",
          profile: {
            vus: 1,
            duration_seconds: 5,
            ramp_up_seconds: 0,
            loop_breakdown_cap: 256,
            http_timeout_seconds: 30,
          } as Profile,
          env: {},
          trigger: { kind: "cron", cron_expr: "0 2 * * *" },
          enabled: true,
        }}
      />,
    );
    expect(await screen.findByLabelText(ko.loadModel.loopCap)).toHaveValue(256);
    await user.click(screen.getByRole("button", { name: /저장/ }));
    await waitFor(() => expect(onSubmit).toHaveBeenCalled());
    expect(onSubmit.mock.calls[0][0].profile.loop_breakdown_cap).toBe(256);
  });
});
