import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { RunDialog } from "../RunDialog";
import type { RunPrefill } from "../../../api/runPrefill";
import type { Profile } from "../../../api/schemas";
import { parseScenarioDoc } from "../../../scenario/yamlDoc";
import type { Scenario } from "../../../scenario/model";

vi.mock("../VuSizingHelper", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../VuSizingHelper")>()),
  VuSizingHelper: () => null,
}));
vi.mock("../SlotSizingHelper", () => ({ SlotSizingHelper: () => null }));
vi.mock("../WorkerSizingHelper", () => ({ WorkerSizingHelper: () => null }));
// eslint-disable-next-line @typescript-eslint/no-explicit-any
const mockUsePoolWorkers = vi.fn<() => { data: any }>(() => ({ data: undefined }));
vi.mock("../../../api/hooks", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../../api/hooks")>();
  return { ...actual, usePoolWorkers: () => mockUsePoolWorkers() };
});

const fetchMock = vi.fn();
const RUN_RESPONSE = {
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

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });
}

beforeEach(() => {
  fetchMock.mockReset();
  mockUsePoolWorkers.mockReturnValue({ data: undefined });
  vi.stubGlobal("fetch", fetchMock);
  fetchMock.mockImplementation((url: string, init?: RequestInit) => {
    if (init?.method === "POST") return jsonResponse(RUN_RESPONSE);
    if (typeof url === "string" && url.includes("/api/datasets"))
      return jsonResponse({ datasets: [] });
    if (typeof url === "string" && url.includes("/presets")) return jsonResponse({ presets: [] });
    return jsonResponse(RUN_RESPONSE);
  });
  Element.prototype.scrollIntoView = vi.fn();
});

const S1 = "01ARZ3NDEKTSV4RRFFQ69G5FA1";
const S2 = "01ARZ3NDEKTSV4RRFFQ69G5FA2";

function step(id: string, url: string): string {
  return `  - id: ${id}\n    name: n${id.slice(-1)}\n    type: http\n    request:\n      method: GET\n      url: "${url}"\n`;
}

function model(setupUrl: string | null): Scenario {
  const setup = setupUrl === null ? "" : `setup:\n  steps:\n${step(S1, setupUrl)}`;
  const parsed = parseScenarioDoc(
    `version: 1\nname: s\n${setup}steps:\n${step(S2, "http://x/main")}`,
  );
  if (!("model" in parsed)) throw new Error(`fixture must parse: ${parsed.error}`);
  return parsed.model;
}

const BASE_PROFILE: Profile = {
  vus: 2,
  duration_seconds: 5,
  ramp_up_seconds: 0,
  loop_breakdown_cap: 256,
  http_timeout_seconds: 30,
  measure_phases: false,
  data_binding: null,
} as Profile;

function renderDialog(scenario: Scenario, initial?: RunPrefill) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={qc}>
      <RunDialog
        scenarioId="S1"
        hasLoop={true}
        scenario={scenario}
        initial={initial}
        onCreated={vi.fn()}
        onCancel={vi.fn()}
      />
    </QueryClientProvider>,
  );
}

function postedProfile() {
  const call = fetchMock.mock.calls.find(
    ([url, init]) =>
      typeof url === "string" &&
      url.endsWith("/api/runs") &&
      (init as RequestInit | undefined)?.method === "POST",
  );
  expect(call).toBeDefined();
  return JSON.parse((call![1] as RequestInit).body as string).profile;
}

async function toDetailed(user: ReturnType<typeof userEvent.setup>) {
  await user.click(screen.getByRole("radio", { name: "상세" }));
}

function badgeOf(name: RegExp): string {
  const g = screen.getByRole("group", { name });
  return g.querySelector("legend")!.textContent ?? "";
}

describe("RunDialog — 준비 스텝 칸 (setup-share B)", () => {
  it("section_numbers_with_setup", async () => {
    const user = userEvent.setup();
    renderDialog(model("http://x/login"));
    expect(badgeOf(/준비 스텝/)).toMatch(/^3/);
    await toDetailed(user);
    expect(badgeOf(/준비 스텝/)).toMatch(/^4/);
    expect(badgeOf(/^측정/)).toMatch(/^6/);
  });

  it("no_setup_steps_hides_section_and_drops_key", async () => {
    const user = userEvent.setup();
    renderDialog(model(null), { profile: { ...BASE_PROFILE, setup_share: "once" }, env: {} });
    await toDetailed(user);
    expect(screen.queryByRole("group", { name: /준비 스텝/ })).not.toBeInTheDocument();
    expect(badgeOf(/^측정/)).toMatch(/^5/);
    await user.click(screen.getByRole("button", { name: "실행하기" }));
    await waitFor(() => expect(fetchMock).toHaveBeenCalled());
    await waitFor(() => expect(postedProfile()).not.toHaveProperty("setup_share"));
  });

  it("choose_once_submits_once", async () => {
    const user = userEvent.setup();
    renderDialog(model("http://x/login"));
    await user.click(screen.getByRole("radio", { name: "딱 한 번만" }));
    await user.click(screen.getByRole("button", { name: "실행하기" }));
    await waitFor(() => expect(postedProfile().setup_share).toBe("once"));
    fetchMock.mockClear();
    await user.click(screen.getByRole("radio", { name: /마다 한 번씩/ }));
    await user.click(screen.getByRole("button", { name: "실행하기" }));
    await waitFor(() =>
      expect(fetchMock.mock.calls.some(([, i]) => i?.method === "POST")).toBe(true),
    );
    expect(postedProfile()).not.toHaveProperty("setup_share");
  });

  it("per_row_without_binding_blocks_until_changed", async () => {
    const user = userEvent.setup();
    renderDialog(model("http://x/login?u={{user}}"), {
      profile: { ...BASE_PROFILE, setup_share: "per_row" },
      env: {},
    });
    await toDetailed(user);
    const third = screen.getByRole("radio", { name: "데이터 한 행에 한 번씩" });
    expect(third).toBeChecked();
    expect(screen.getByRole("button", { name: "실행하기" })).toBeDisabled();
    expect(
      screen.getByText(/준비 스텝: '데이터 한 행에 한 번씩'을 지금은 쓸 수 없습니다/),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("radio", { name: "딱 한 번만" }));
    expect(screen.getByRole("button", { name: "실행하기" })).toBeEnabled();
  });

  it("preset_save_disabled_while_per_row_blocked", async () => {
    const user = userEvent.setup();
    const { unmount } = renderDialog(model("http://x/login?u={{user}}"), {
      profile: { ...BASE_PROFILE, setup_share: "per_row" },
      env: {},
    });
    await toDetailed(user);
    expect(screen.getByRole("button", { name: "프리셋으로 저장" })).toBeDisabled();
    unmount();
    renderDialog(model("http://x/login?u={{user}}"), {
      profile: {
        ...BASE_PROFILE,
        setup_share: "per_row",
        data_bindings: [
          {
            dataset_id: "DS1",
            policy: "per_vu",
            mappings: [{ kind: "column", var: "user", column: "user" }],
          },
        ],
      },
      env: {},
    });
    await toDetailed(user);
    expect(screen.getByRole("button", { name: "프리셋으로 저장" })).toBeEnabled();
  });

  it("preset_rename_disabled_while_per_row_blocked", async () => {
    const user = userEvent.setup();
    const presetProfile = { ...BASE_PROFILE, setup_share: "per_row" };
    fetchMock.mockImplementation((url: string, init?: RequestInit) => {
      if (init?.method === "POST") return jsonResponse(RUN_RESPONSE);
      if (typeof url === "string" && url.endsWith("/api/scenarios/S1/presets"))
        return jsonResponse({
          presets: [
            { id: "P1", name: "loadme", vus: 2, duration_seconds: 5, created_at: 1, updated_at: 1 },
          ],
        });
      if (typeof url === "string" && url.endsWith("/api/presets/P1"))
        return jsonResponse({
          id: "P1",
          scenario_id: "S1",
          name: "loadme",
          profile: presetProfile,
          env: {},
          created_at: 1,
          updated_at: 1,
        });
      if (typeof url === "string" && url.includes("/api/datasets"))
        return jsonResponse({ datasets: [] });
      return jsonResponse(RUN_RESPONSE);
    });
    renderDialog(model("http://x/login?u={{user}}"));
    await toDetailed(user);
    await user.selectOptions(await screen.findByLabelText("프리셋 불러오기"), "P1");
    const rename = await screen.findByRole("button", { name: "이름 변경" });
    expect(screen.getByRole("radio", { name: "데이터 한 행에 한 번씩" })).toBeChecked();
    expect(rename).toBeDisabled();
    await user.click(screen.getByRole("radio", { name: "딱 한 번만" }));
    expect(screen.getByRole("button", { name: "이름 변경" })).toBeEnabled();
  });

  it("load_line_follows_model_change", async () => {
    const user = userEvent.setup();
    renderDialog(model("http://x/login"));
    await toDetailed(user);
    const line = () => screen.getByText(/준비 스텝 .*실행 ·/);
    await user.click(screen.getByRole("radio", { name: "VU마다 한 번씩" }));
    expect(line()).toHaveTextContent("준비 스텝 2번 실행");
    expect(screen.getByRole("radio", { name: "VU마다 한 번씩" })).toBeChecked();
    const vus = screen.getByRole("spinbutton", { name: /동시 사용자/ });
    await user.clear(vus);
    await user.type(vus, "50");
    expect(line()).toHaveTextContent("준비 스텝 50번 실행");
    await user.click(screen.getByRole("radio", { name: /도착률/ }));
    const mif = screen.getByLabelText(/동시 요청 상한/);
    await user.clear(mif);
    await user.type(mif, "200");
    expect(line()).toHaveTextContent("준비 스텝 최대 200번 실행");
    expect(screen.getByRole("radio", { name: "슬롯마다 한 번씩" })).toBeChecked();
  });

  it("change_link_focuses_selected_radio", async () => {
    const user = userEvent.setup();
    renderDialog(model("http://x/login"));
    await user.click(screen.getByRole("radio", { name: "딱 한 번만" }));
    await user.click(screen.getByRole("button", { name: "바꾸기" }));
    expect(document.activeElement).toBe(screen.getByRole("radio", { name: "딱 한 번만" }));
    expect(Element.prototype.scrollIntoView).toHaveBeenCalled();
  });

  it("change_link_focuses_enabled_radio_when_selected_is_disabled", async () => {
    const user = userEvent.setup();
    renderDialog(model("http://x/login?u={{user}}"), {
      profile: { ...BASE_PROFILE, setup_share: "per_row" },
      env: {},
    });
    await toDetailed(user);
    expect(screen.getByRole("radio", { name: "데이터 한 행에 한 번씩" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "바꾸기" }));
    expect(document.activeElement).toBe(screen.getAllByRole("radio", { name: /마다 한 번씩$/ })[0]);
  });

  it("simple_mode_switch_link", async () => {
    const user = userEvent.setup();
    renderDialog(model("http://x/login?u={{user}}"));
    await user.click(screen.getByRole("button", { name: "상세 모드로 바꾸기" }));
    expect(screen.getByRole("group", { name: /데이터셋 바인딩/ })).toBeInTheDocument();
  });

  it("simple_mode_switch_moves_focus_into_setup_radios", async () => {
    const user = userEvent.setup();
    renderDialog(model("http://x/login?u={{user}}"));
    await user.click(screen.getByRole("button", { name: "상세 모드로 바꾸기" }));
    const field = screen.getByRole("group", { name: /준비 스텝/ });
    const active = document.activeElement as HTMLElement;
    expect(active.tagName).toBe("INPUT");
    expect(active.getAttribute("type")).toBe("radio");
    expect(field.contains(active)).toBe(true);
  });

  it("notices_moved_into_section", async () => {
    const user = userEvent.setup();
    renderDialog(model("http://x/login"));
    await toDetailed(user);
    const burst = "준비 스텝이 VU 수만큼 한꺼번에 나갑니다";
    const sec = () => screen.getByRole("group", { name: /준비 스텝/ });
    await user.click(screen.getByRole("radio", { name: "VU마다 한 번씩" }));
    expect(within(sec()).getByText(new RegExp(burst))).toBeInTheDocument();
    await user.click(screen.getByRole("radio", { name: "딱 한 번만" }));
    expect(screen.queryByText(new RegExp(burst))).not.toBeInTheDocument();
  });
});

describe("RunDialog — 준비 방식을 미리 골라 둔다", () => {
  const ONCE = { name: "딱 한 번만" };
  const PER_VU = { name: "VU마다 한 번씩" };
  const PER_ROW = { name: "데이터 한 행에 한 번씩" };
  const onceReason = /모두 같은 값을 쓰기 때문에 한 번만 실행하도록 골라 두었습니다/;
  const rowReason = /같은 행으로 여러 번 실행하지 않도록 골라 두었습니다/;

  function withDataset(rowCount: number) {
    const meta = {
      id: "D1",
      name: "accounts.csv",
      columns: ["user"],
      row_count: rowCount,
      byte_size: 10,
      created_at: 1,
    };
    fetchMock.mockImplementation((url: string, init?: RequestInit) => {
      if (init?.method === "POST") return jsonResponse(RUN_RESPONSE);
      if (url.includes("/api/datasets/"))
        return jsonResponse({ ...meta, sample: [{ user: "u1" }] });
      if (url.includes("/api/datasets")) return jsonResponse({ datasets: [meta] });
      if (url.includes("/presets")) return jsonResponse({ presets: [] });
      return jsonResponse(RUN_RESPONSE);
    });
  }

  it("new_run_with_same_values_submits_once_untouched", async () => {
    const user = userEvent.setup();
    renderDialog(model("http://x/login"));
    expect(screen.getByRole("radio", ONCE)).toBeChecked();
    expect(screen.getByText(onceReason)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "실행하기" }));
    await waitFor(() => expect(postedProfile().setup_share).toBe("once"));
  });

  it("rerun_and_preset_without_the_key_stay_per_unit", async () => {
    const user = userEvent.setup();
    renderDialog(model("http://x/login"), { profile: BASE_PROFILE, env: {} });
    expect(screen.getByRole("radio", PER_VU)).toBeChecked();
    expect(screen.queryByText(onceReason)).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "실행하기" }));
    await waitFor(() => expect(postedProfile()).not.toHaveProperty("setup_share"));
  });

  it("loading_a_preset_without_the_key_replaces_the_auto_choice", async () => {
    const user = userEvent.setup();
    const preset = { id: "P1", name: "p", created_at: 1, updated_at: 1 };
    fetchMock.mockImplementation((url: string, init?: RequestInit) => {
      if (init?.method === "POST") return jsonResponse(RUN_RESPONSE);
      if (url.includes("/api/presets/P1"))
        return jsonResponse({ ...preset, scenario_id: "S1", profile: BASE_PROFILE, env: {} });
      if (url.includes("/presets"))
        return jsonResponse({ presets: [{ ...preset, vus: 2, duration_seconds: 5 }] });
      if (url.includes("/api/datasets")) return jsonResponse({ datasets: [] });
      return jsonResponse(RUN_RESPONSE);
    });
    renderDialog(model("http://x/login"));
    expect(screen.getByRole("radio", ONCE)).toBeChecked();
    await screen.findByRole("option", { name: "p" });
    await user.selectOptions(screen.getByLabelText("프리셋 불러오기"), "P1");
    await waitFor(() => expect(screen.getByRole("radio", PER_VU)).toBeChecked());
  });

  it("connecting_fewer_accounts_switches_to_per_row", async () => {
    withDataset(1);
    const user = userEvent.setup();
    renderDialog(model("http://x/login?u={{user}}"));
    await toDetailed(user);
    expect(screen.getByRole("radio", ONCE)).toBeChecked();
    await screen.findByRole("option", { name: /accounts\.csv/ });
    await user.selectOptions(screen.getByLabelText("데이터셋"), "D1");
    await waitFor(() => expect(screen.getByRole("radio", PER_ROW)).toBeChecked());
    expect(screen.getByText(rowReason)).toHaveTextContent("데이터가 1행이라 VU 2개보다 적습니다");
    await user.click(screen.getByRole("button", { name: "실행하기" }));
    await waitFor(() => expect(postedProfile().setup_share).toBe("per_row"));
  });

  it("a_manual_choice_survives_later_edits", async () => {
    withDataset(1);
    const user = userEvent.setup();
    renderDialog(model("http://x/login?u={{user}}"));
    await toDetailed(user);
    await user.click(screen.getByRole("radio", PER_VU));
    expect(screen.queryByText(onceReason)).not.toBeInTheDocument();
    await screen.findByRole("option", { name: /accounts\.csv/ });
    await user.selectOptions(screen.getByLabelText("데이터셋"), "D1");
    await waitFor(() => expect(screen.getByRole("radio", PER_ROW)).toBeEnabled());
    expect(screen.getByRole("radio", PER_VU)).toBeChecked();
  });

  it("clicking_the_preselected_row_counts_as_a_manual_choice", async () => {
    withDataset(1);
    const user = userEvent.setup();
    renderDialog(model("http://x/login?u={{user}}"));
    await toDetailed(user);
    await user.click(screen.getByRole("radio", ONCE));
    expect(screen.queryByText(onceReason)).not.toBeInTheDocument();
    await screen.findByRole("option", { name: /accounts\.csv/ });
    await user.selectOptions(screen.getByLabelText("데이터셋"), "D1");
    await waitFor(() => expect(screen.getByRole("radio", PER_ROW)).toBeEnabled());
    expect(screen.getByRole("radio", ONCE)).toBeChecked();
  });
});
