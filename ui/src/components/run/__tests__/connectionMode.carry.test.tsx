import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { RunDialog } from "../RunDialog";
import { ScheduleForm } from "../ScheduleForm";
import { ko } from "../../../i18n/ko";
import { normalizeProfile, type RunPrefill } from "../../../api/runPrefill";
import * as schedApi from "../../../api/schedules";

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
  vi.spyOn(schedApi, "previewNext").mockResolvedValue([1]);
});

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });
}

const BASE = {
  vus: 2,
  ramp_up_seconds: 0,
  duration_seconds: 5,
  loop_breakdown_cap: 256,
  http_timeout_seconds: 30,
};
const OPEN = { ...BASE, vus: 0, target_rps: 10, max_in_flight: 5 };

const RUN = {
  id: "R1",
  scenario_id: "S1",
  scenario_yaml: "version: 1\nname: t\nsteps: []\n",
  status: "pending",
  profile: BASE,
  env: {},
  started_at: null,
  ended_at: null,
  created_at: 1,
};

/** 프리셋 이름 → 저장된 설정. */
function mockBackend(presets: Record<string, Record<string, unknown>> = {}) {
  fetchMock.mockImplementation(async (url: string, init?: RequestInit) => {
    const u = String(url);
    if (u.endsWith("/api/scenarios/S1/presets")) {
      return jsonResponse({
        presets: Object.keys(presets).map((name) => ({
          id: name,
          name,
          vus: 2,
          duration_seconds: 5,
          created_at: 1,
          updated_at: 1,
        })),
      });
    }
    const name = Object.keys(presets).find((n) => u.endsWith(`/api/presets/${n}`));
    if (name) {
      return jsonResponse({
        id: name,
        scenario_id: "S1",
        name,
        profile: presets[name],
        env: {},
        created_at: 1,
        updated_at: 1,
      });
    }
    if (u.endsWith("/api/runs") && init?.method === "POST") return jsonResponse(RUN);
    return jsonResponse({}, 404);
  });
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
  return onCreated;
}

async function runAndGetProfile(
  user: ReturnType<typeof userEvent.setup>,
  onCreated: ReturnType<typeof vi.fn>,
) {
  await user.click(screen.getByRole("button", { name: "실행하기" }));
  await waitFor(() => expect(onCreated).toHaveBeenCalled());
  const call = fetchMock.mock.calls.find(
    ([u, i]) =>
      String(u).endsWith("/api/runs") && (i as RequestInit | undefined)?.method === "POST",
  );
  return JSON.parse((call![1] as RequestInit).body as string).profile as Record<string, unknown>;
}

async function loadPreset(user: ReturnType<typeof userEvent.setup>, name: string) {
  const select = await screen.findByLabelText(ko.runDialog.loadPresetAria);
  await screen.findByRole("option", { name });
  await user.selectOptions(select, name);
  await waitFor(() => expect(select).toHaveValue(name));
}

describe("RunDialog — 저장된 연결 방식", () => {
  it.each([
    ["고정 VU", BASE],
    ["도착률", OPEN],
  ])("다시 실행(%s)은 저장된 값을 보낸다", async (_, profile) => {
    const user = userEvent.setup();
    mockBackend();
    const onCreated = renderDialog({
      profile: normalizeProfile({ ...profile, connection_mode: "per_iteration" }),
      env: {},
    });
    const sent = await runAndGetProfile(user, onCreated);
    expect(sent.connection_mode).toBe("per_iteration");
  });

  it("불러온 프리셋의 값을 보낸다", async () => {
    const user = userEvent.setup();
    mockBackend({ fresh: { ...OPEN, connection_mode: "per_iteration" } });
    const onCreated = renderDialog();
    await loadPreset(user, "fresh");
    const sent = await runAndGetProfile(user, onCreated);
    expect(sent.connection_mode).toBe("per_iteration");
  });

  it("새로 연 창은 이어 쓰기를 보낸다", async () => {
    const user = userEvent.setup();
    mockBackend();
    const onCreated = renderDialog();
    const sent = await runAndGetProfile(user, onCreated);
    expect(sent.connection_mode).toBe("reuse");
  });

  it("값 있는 프리셋 다음에 키 없는 프리셋을 불러오면 이어 쓰기가 된다", async () => {
    const user = userEvent.setup();
    mockBackend({ fresh: { ...BASE, connection_mode: "per_iteration" }, legacy: BASE });
    const onCreated = renderDialog();
    await loadPreset(user, "fresh");
    await loadPreset(user, "legacy");
    expect(screen.getByRole("radio", { name: ko.connectionMode.reuse.title })).toBeChecked();
    const sent = await runAndGetProfile(user, onCreated);
    expect(sent.connection_mode).toBe("reuse");
  });
});

describe("ScheduleForm — 저장된 연결 방식", () => {
  it.each([
    ["고정 VU", BASE],
    ["도착률", OPEN],
  ])("고쳐 저장(%s)은 저장된 값을 보낸다", async (_, profile) => {
    const user = userEvent.setup();
    fetchMock.mockImplementation(async () => jsonResponse({ scenarios: [], datasets: [] }));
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
            profile: normalizeProfile({ ...profile, connection_mode: "per_iteration" }),
            env: {},
            trigger: { kind: "cron", cron_expr: "0 2 * * *" },
            enabled: true,
          }}
        />
      </QueryClientProvider>,
    );
    await user.click(screen.getByRole("button", { name: "저장" }));
    await waitFor(() => expect(onSubmit).toHaveBeenCalled());
    expect(onSubmit.mock.calls[0][0].profile.connection_mode).toBe("per_iteration");
  });
});
