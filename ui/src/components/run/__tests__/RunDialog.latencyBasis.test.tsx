import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { RunDialog } from "../RunDialog";
import { ko } from "../../../i18n/ko";
import type { RunPrefill } from "../../../api/runPrefill";

vi.mock("../VuSizingHelper", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../VuSizingHelper")>()),
  VuSizingHelper: () => null,
}));
vi.mock("../SlotSizingHelper", () => ({ SlotSizingHelper: () => null }));
vi.mock("../WorkerSizingHelper", () => ({ WorkerSizingHelper: () => null }));

const fetchMock = vi.fn();

beforeEach(() => {
  fetchMock.mockReset();
  vi.stubGlobal("fetch", fetchMock);
});

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });
}

const RUN = {
  id: "R1",
  scenario_id: "S1",
  scenario_yaml: "version: 1\nname: t\nsteps: []\n",
  status: "pending",
  profile: { vus: 2, ramp_up_seconds: 0, duration_seconds: 5 },
  env: {},
  started_at: null,
  ended_at: null,
  created_at: 1,
};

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

type SettingsMode = 0 | 1 | "fail" | "hold";

function mockBackend(settings: SettingsMode, presetProfile?: Record<string, unknown>) {
  let release: (v: 0 | 1) => void = () => {};
  const held = new Promise<0 | 1>((res) => {
    release = res;
  });
  fetchMock.mockImplementation(async (url: string, init?: RequestInit) => {
    const u = String(url);
    if (u.endsWith("/api/settings")) {
      if (settings === "fail") return jsonResponse({ error: "x" }, 500);
      if (settings === "hold") return jsonResponse({ settings: [settingRow(await held)] });
      return jsonResponse({ settings: [settingRow(settings)] });
    }
    if (u.endsWith("/api/scenarios/S1/presets") && (!init || init.method === "GET")) {
      return jsonResponse({
        presets: presetProfile
          ? [
              {
                id: "PX",
                name: "px",
                vus: 2,
                duration_seconds: 5,
                created_at: 1,
                updated_at: 1,
              },
            ]
          : [],
      });
    }
    if (u.endsWith("/api/scenarios/S1/presets") && init?.method === "POST") {
      return jsonResponse(
        {
          id: "NEW",
          scenario_id: "S1",
          name: "saved",
          profile: { vus: 2, duration_seconds: 5, ramp_up_seconds: 0, loop_breakdown_cap: 0 },
          env: {},
          created_at: 1,
          updated_at: 1,
        },
        201,
      );
    }
    if (u.endsWith("/api/presets/PX")) {
      return jsonResponse({
        id: "PX",
        scenario_id: "S1",
        name: "px",
        profile: presetProfile,
        env: {},
        created_at: 1,
        updated_at: 1,
      });
    }
    if (u.endsWith("/api/runs") && init?.method === "POST") return jsonResponse(RUN);
    return jsonResponse({}, 404);
  });
  return { release: (v: 0 | 1) => release(v) };
}

function renderDialog(initial?: RunPrefill) {
  const onCreated = vi.fn();
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={qc}>
      <RunDialog
        scenarioId="S1"
        hasLoop={false}
        scenario={null}
        initial={initial}
        onCreated={onCreated}
        onCancel={vi.fn()}
      />
    </QueryClientProvider>,
  );
  return { onCreated };
}

async function flush() {
  await act(async () => {
    await new Promise((r) => setTimeout(r, 20));
  });
}

async function runAndGetProfile(user: ReturnType<typeof userEvent.setup>, onCreated: () => void) {
  await user.click(screen.getByRole("button", { name: "실행하기" }));
  await waitFor(() => expect(onCreated).toHaveBeenCalled());
  const call = fetchMock.mock.calls.find(
    ([u, i]) =>
      String(u).endsWith("/api/runs") && (i as RequestInit | undefined)?.method === "POST",
  );
  return JSON.parse((call![1] as RequestInit).body as string).profile;
}

const baseProfile = {
  vus: 2,
  duration_seconds: 5,
  ramp_up_seconds: 0,
  loop_breakdown_cap: 256,
  http_timeout_seconds: 30,
  connect_timeout_seconds: 10,
  measure_phases: false,
};

const T = ko.latencyBasis;

describe("RunDialog — 응답 시간 기준 절", () => {
  it("1. 새 실행·기본 0 → 간단 보기로 열리고 header를 보낸다", async () => {
    mockBackend(0);
    const user = userEvent.setup();
    const { onCreated } = renderDialog();
    await flush();
    expect(screen.getByRole("radio", { name: "간단" })).toHaveAttribute("aria-checked", "true");
    expect((await runAndGetProfile(user, onCreated)).latency_basis).toBe("header");
  });

  it("2. 새 실행·설정 읽기 실패 → body", async () => {
    mockBackend("fail");
    const user = userEvent.setup();
    const { onCreated } = renderDialog();
    await flush();
    expect((await runAndGetProfile(user, onCreated)).latency_basis).toBe("body");
  });

  it("3. 설정 응답이 늦게 오면 손대지 않은 새 실행은 그 값을 따른다", async () => {
    const be = mockBackend("hold");
    const user = userEvent.setup();
    const { onCreated } = renderDialog();
    await user.click(screen.getByRole("radio", { name: "상세" }));
    expect(screen.getByText(T.name.body)).toBeInTheDocument();
    await act(async () => {
      be.release(0);
    });
    expect(await screen.findByText(T.name.header)).toBeInTheDocument();
    expect(screen.queryByText(new RegExp(T.changed))).toBeNull();
    expect((await runAndGetProfile(user, onCreated)).latency_basis).toBe("header");
  });

  it("4. 고른 기준이 머리·적용 요약·payload에 반영된다", async () => {
    mockBackend(1);
    const user = userEvent.setup();
    const { onCreated } = renderDialog();
    await flush();
    await user.click(screen.getByRole("radio", { name: "상세" }));
    await user.click(screen.getByRole("button", { name: T.title }));
    await user.click(screen.getByRole("radio", { name: T.name.header }));
    expect(screen.getByText(`${T.name.header} · ${T.changed}`)).toBeInTheDocument();
    await user.click(screen.getByRole("radio", { name: "간단" }));
    expect(screen.getByText(ko.runDialog.appliedDetail(1))).toBeInTheDocument();
    expect((await runAndGetProfile(user, onCreated)).latency_basis).toBe("header");
  });

  it("5. 기준 없는 옛 run prefill·기본 1 → 설정이 오기 전에도 상세로 열리고 header", async () => {
    const be = mockBackend("hold");
    const user = userEvent.setup();
    const { onCreated } = renderDialog({ profile: baseProfile, env: {} });
    expect(screen.getByRole("radio", { name: "상세" })).toHaveAttribute("aria-checked", "true");
    await act(async () => {
      be.release(1);
    });
    await flush();
    expect(screen.getByRole("radio", { name: "상세" })).toHaveAttribute("aria-checked", "true");
    expect(screen.getByText(`${T.name.header} · ${T.changed}`)).toBeInTheDocument();
    expect((await runAndGetProfile(user, onCreated)).latency_basis).toBe("header");
  });

  it("6. body prefill·다른 상세 설정 없음·기본 1 → 간단, 칩 0개", async () => {
    mockBackend(1);
    const user = userEvent.setup();
    const { onCreated } = renderDialog({
      profile: { ...baseProfile, latency_basis: "body" },
      env: {},
    });
    await flush();
    expect(screen.getByRole("radio", { name: "간단" })).toHaveAttribute("aria-checked", "true");
    expect(screen.getByText(ko.runDialog.appliedDetail(0))).toBeInTheDocument();
    expect((await runAndGetProfile(user, onCreated)).latency_basis).toBe("body");
  });

  it("7. 간단 보기에서 기준 없는 프리셋을 불러오면 상세로 바뀐다", async () => {
    mockBackend(1, baseProfile);
    const user = userEvent.setup();
    const { onCreated } = renderDialog();
    await flush();
    expect(screen.getByRole("radio", { name: "간단" })).toHaveAttribute("aria-checked", "true");
    await user.selectOptions(await screen.findByLabelText("프리셋 불러오기"), "PX");
    await waitFor(() =>
      expect(screen.getByRole("radio", { name: "상세" })).toHaveAttribute("aria-checked", "true"),
    );
    expect(screen.getByText(`${T.name.header} · ${T.changed}`)).toBeInTheDocument();
    expect((await runAndGetProfile(user, onCreated)).latency_basis).toBe("header");
  });

  it("8. 간단 보기에는 「응답 시간 기준」 단추가 없다", async () => {
    mockBackend(1);
    renderDialog();
    await flush();
    expect(screen.queryByRole("button", { name: T.title })).toBeNull();
  });

  it("9. 프리셋 저장 본문에 지금 기준이 실린다", async () => {
    mockBackend(0);
    const user = userEvent.setup();
    renderDialog();
    await flush();
    await user.click(screen.getByRole("radio", { name: "상세" }));
    await user.type(screen.getByLabelText("프리셋 이름"), "saved");
    await user.click(screen.getByRole("button", { name: "프리셋으로 저장" }));
    await waitFor(() => {
      const call = fetchMock.mock.calls.find(
        ([u, i]) =>
          String(u).endsWith("/api/scenarios/S1/presets") && (i as RequestInit)?.method === "POST",
      );
      expect(call).toBeTruthy();
      expect(JSON.parse((call![1] as RequestInit).body as string).profile.latency_basis).toBe(
        "header",
      );
    });
  });

  it("10. body prefill·설정 응답이 늦게 와 기본이 header면 상세로 바뀐다", async () => {
    const be = mockBackend("hold");
    const user = userEvent.setup();
    const { onCreated } = renderDialog({
      profile: { ...baseProfile, latency_basis: "body" },
      env: {},
    });
    expect(screen.getByRole("radio", { name: "간단" })).toHaveAttribute("aria-checked", "true");
    await act(async () => {
      be.release(0);
    });
    await waitFor(() =>
      expect(screen.getByRole("radio", { name: "상세" })).toHaveAttribute("aria-checked", "true"),
    );
    expect(screen.getByText(`${T.name.body} · ${T.changed}`)).toBeInTheDocument();
    expect((await runAndGetProfile(user, onCreated)).latency_basis).toBe("body");
  });

  it("11. 설정이 오기 전에 값을 기본값과 같게 바꿔 간단으로 돌아가면 그대로 간단", async () => {
    const be = mockBackend("hold");
    const user = userEvent.setup();
    const { onCreated } = renderDialog({ profile: baseProfile, env: {} });
    expect(screen.getByRole("radio", { name: "상세" })).toHaveAttribute("aria-checked", "true");
    await user.click(screen.getByRole("button", { name: T.title }));
    await user.click(screen.getByRole("radio", { name: T.name.body }));
    await user.click(screen.getByRole("radio", { name: "간단" }));
    await act(async () => {
      be.release(1);
    });
    await flush();
    expect(screen.getByRole("radio", { name: "간단" })).toHaveAttribute("aria-checked", "true");
    expect(screen.getByText(ko.runDialog.appliedDetail(0))).toBeInTheDocument();
    expect((await runAndGetProfile(user, onCreated)).latency_basis).toBe("body");
  });

  it("12. 새 창에서 설정이 오기 전에 body 프리셋을 불러오고 기본이 header로 오면 상세로 바뀐다", async () => {
    const be = mockBackend("hold", { ...baseProfile, latency_basis: "body" });
    const user = userEvent.setup();
    const { onCreated } = renderDialog();
    expect(screen.getByRole("radio", { name: "간단" })).toHaveAttribute("aria-checked", "true");
    await user.selectOptions(await screen.findByLabelText("프리셋 불러오기"), "PX");
    await flush();
    expect(screen.getByRole("radio", { name: "간단" })).toHaveAttribute("aria-checked", "true");
    await act(async () => {
      be.release(0);
    });
    await waitFor(() =>
      expect(screen.getByRole("radio", { name: "상세" })).toHaveAttribute("aria-checked", "true"),
    );
    expect(screen.getByText(`${T.name.body} · ${T.changed}`)).toBeInTheDocument();
    expect((await runAndGetProfile(user, onCreated)).latency_basis).toBe("body");
  });
});
