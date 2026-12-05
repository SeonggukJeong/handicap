import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { RunDialog } from "../RunDialog";
import { ko } from "../../../i18n/ko";
import { normalizeProfile, type RunPrefill } from "../../../api/runPrefill";
import type { JenniferConnection } from "../../../api/jennifer";
import type { JenniferRunConfig } from "../../../api/schemas";

vi.mock("../VuSizingHelper", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../VuSizingHelper")>()),
  VuSizingHelper: () => null,
}));
vi.mock("../DataBindingPanel", () => ({ DataBindingPanel: () => null }));

const REMEMBER_KEY = "handicap:run:jennifer-selection:v1";
const UNREGISTERED: JenniferConnection = { registered: false };
const CONN: JenniferConnection = {
  registered: true,
  id: 1,
  name: "Jennifer",
  base_url: "http://10.0.0.10:7900",
  node_cores: 8,
  poll_seconds: 5,
  baselines: {
    "101": { mem_request_mb: 2048, mem_limit_mb: 4096, cpu_request_m: 500, cpu_limit_m: 2000 },
  },
};
const DOMAINS = ["테스트서비스A", "테스트서비스B", "테스트서비스C", "테스트서비스D"].map(
  (name, i) => ({
    domain_id: 101 + i,
    name,
    instances_total: 3 + i,
    instances_live: 3 + i,
  }),
);

const cfgSelected = (...ids: number[]): JenniferRunConfig => ({
  targets: [{ connection_id: 1, mode: "selected", domain_ids: ids }],
});

type Call = { method: string; url: string; body: unknown };

const fetchMock = vi.fn();
let calls: Call[] = [];
let runPosts = 0;
let runConflictFirst = false;
let baselinesStatus = 200;
let baselinesGate: Promise<void> | null = null;
let presetProfile: unknown = { vus: 2, duration_seconds: 5, ramp_up_seconds: 0 };

const RUN_ROW = {
  id: "R-NEW",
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
  window.localStorage.clear();
  fetchMock.mockReset();
  calls = [];
  runPosts = 0;
  runConflictFirst = false;
  baselinesStatus = 200;
  baselinesGate = null;
  presetProfile = { vus: 2, duration_seconds: 5, ramp_up_seconds: 0 };
  vi.stubGlobal("fetch", fetchMock);
  fetchMock.mockImplementation((url: string, init?: RequestInit) => {
    const method = init?.method ?? "GET";
    const body = init?.body ? JSON.parse(String(init.body)) : undefined;
    const u = String(url);
    calls.push({ method, url: u, body });
    if (method === "GET" && u === "/api/jennifer/domains") {
      return Promise.resolve(jsonResponse({ domains: DOMAINS }));
    }
    if (method === "GET" && u === "/api/jennifer/connection") {
      return Promise.resolve(jsonResponse(CONN));
    }
    if (method === "PUT" && u === "/api/jennifer/baselines") {
      return (baselinesGate ?? Promise.resolve()).then(() =>
        baselinesStatus === 200
          ? jsonResponse({ baselines: {} })
          : jsonResponse({ error: "boom" }, baselinesStatus),
      );
    }
    if (method === "POST" && (u === "/api/runs" || u === "/api/runs?force=true")) {
      runPosts += 1;
      if (runConflictFirst && runPosts === 1) {
        return Promise.resolve(
          jsonResponse({ error: "capacity exceeded", achievable_vus: 1, requested_vus: 2 }, 409),
        );
      }
      return Promise.resolve(jsonResponse(RUN_ROW, 201));
    }
    if (method === "GET" && u.endsWith("/api/scenarios/S1/presets")) {
      return Promise.resolve(
        jsonResponse({
          presets: [
            { id: "P1", name: "loadme", vus: 1, duration_seconds: 1, created_at: 1, updated_at: 1 },
          ],
        }),
      );
    }
    if (method === "POST" && u.endsWith("/api/scenarios/S1/presets")) {
      const b = body as { name: string; profile: unknown };
      presetProfile = b.profile;
      return Promise.resolve(
        jsonResponse(
          {
            id: "P1",
            scenario_id: "S1",
            name: b.name,
            profile: b.profile,
            env: {},
            created_at: 1,
            updated_at: 1,
          },
          201,
        ),
      );
    }
    if (method === "GET" && u.endsWith("/api/presets/P1")) {
      return Promise.resolve(
        jsonResponse({
          id: "P1",
          scenario_id: "S1",
          name: "loadme",
          profile: presetProfile,
          env: {},
          created_at: 1,
          updated_at: 1,
        }),
      );
    }
    return Promise.resolve(jsonResponse({}, 404));
  });
});

function renderDialog(opts: { connection?: JenniferConnection; initial?: RunPrefill } = {}) {
  const onCreated = vi.fn();
  const onCancel = vi.fn();
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const utils = render(
    <QueryClientProvider client={qc}>
      <RunDialog
        scenarioId="S1"
        hasLoop={false}
        scenario={null}
        initial={opts.initial}
        jenniferConnection={opts.connection ?? CONN}
        onCreated={onCreated}
        onCancel={onCancel}
      />
    </QueryClientProvider>,
  );
  return { ...utils, onCreated, onCancel };
}

const prefillWith = (jennifer: JenniferRunConfig): RunPrefill => ({
  profile: normalizeProfile({
    vus: 2,
    duration_seconds: 5,
    jennifer,
    latency_basis: "body",
    connect_timeout_seconds: 10,
  }),
  env: {},
});

const toDetailed = (user: ReturnType<typeof userEvent.setup>) =>
  user.click(screen.getByRole("radio", { name: ko.runDialog.modeDetail }));
const sectionToggle = () =>
  screen.getByRole("button", { name: new RegExp(ko.jennifer.sectionTitle) });
const sectionBox = () => screen.getByText(ko.jennifer.sectionTitle).closest("fieldset")!;
const saveBox = () => screen.getByText(ko.runDialog.sectionSaveTitle).closest("fieldset")!;
const runButton = () => screen.getByRole("button", { name: ko.runDialog.run });
const runPostCalls = () =>
  calls.filter((c) => c.method === "POST" && c.url.startsWith("/api/runs"));
const baselinePuts = () => calls.filter((c) => c.method === "PUT" && c.url.endsWith("/baselines"));
const lastRunProfile = () =>
  (runPostCalls()[runPostCalls().length - 1].body as { profile: Record<string, unknown> }).profile;
const box = (name: string) => screen.findByRole("checkbox", { name });

async function openSection(user: ReturnType<typeof userEvent.setup>) {
  await toDetailed(user);
  await user.click(sectionToggle());
}

async function editMem(user: ReturnType<typeof userEvent.setup>, name: string, value: string) {
  const row = within((await box(name)).closest("li") as HTMLElement);
  await user.click(row.getByRole("button", { name: /^수정 — / }));
  const input = row.getByLabelText(`${ko.jennifer.memRequest} ${name}`);
  await user.clear(input);
  await user.type(input, value);
}

describe("RunDialog — Jennifer 지표 수집 칸", () => {
  it("no_section_when_unregistered", async () => {
    const user = userEvent.setup();
    const { container } = renderDialog({ connection: UNREGISTERED });
    expect(screen.queryByText(ko.jennifer.sectionTitle)).toBeNull();
    await toDetailed(user);
    expect(screen.queryByText(ko.jennifer.sectionTitle)).toBeNull();
    expect(container.textContent).not.toContain("Jennifer");
  });

  it("section_in_detailed_when_registered", async () => {
    const user = userEvent.setup();
    renderDialog();
    expect(screen.queryByText(ko.jennifer.sectionTitle)).toBeNull();
    await toDetailed(user);
    expect(sectionToggle()).toHaveAttribute("aria-expanded", "false");
    const section = within(sectionBox());
    expect(section.getByText("6")).toBeInTheDocument();
    expect(section.getByText(ko.common.optional)).toBeInTheDocument();
    expect(within(saveBox()).getByText("7")).toBeInTheDocument();
  });

  it("numbering_unchanged_when_unregistered", async () => {
    const user = userEvent.setup();
    renderDialog({ connection: UNREGISTERED });
    await toDetailed(user);
    expect(within(saveBox()).getByText("6")).toBeInTheDocument();
  });

  it("hidden_selection_counts_in_simple_mode", async () => {
    const user = userEvent.setup();
    renderDialog({ initial: prefillWith(cfgSelected(101)) });
    await user.click(screen.getByRole("radio", { name: ko.runDialog.modeSimple }));
    expect(screen.getByRole("button", { name: "상세 설정 1개 적용됨" })).toBeInTheDocument();
  });

  it("collapsed_hint_shows_selection", async () => {
    const user = userEvent.setup();
    renderDialog({ initial: prefillWith(cfgSelected(101, 102, 103)) });
    await user.click(sectionToggle());
    expect(sectionToggle()).toHaveAttribute("aria-expanded", "false");
    expect(screen.getByText("도메인 3개")).toBeInTheDocument();
  });

  it("collapsed_hint_shows_all", async () => {
    const user = userEvent.setup();
    renderDialog({ initial: prefillWith({ targets: [{ connection_id: 1, mode: "all" }] }) });
    await user.click(sectionToggle());
    expect(within(sectionBox()).getByText("전체 도메인")).toBeInTheDocument();
  });

  it("submit_sends_profile_jennifer", async () => {
    const user = userEvent.setup();
    renderDialog();
    await openSection(user);
    await user.click(screen.getByRole("radio", { name: ko.jennifer.modeSelected }));
    await user.click(await box("테스트서비스A"));
    await user.click(await box("테스트서비스B"));
    await user.click(runButton());
    await waitFor(() => expect(runPostCalls()).toHaveLength(1));
    expect(lastRunProfile().jennifer).toEqual({
      targets: [{ connection_id: 1, mode: "selected", domain_ids: [101, 102] }],
    });
  });

  it("submit_none_omits_key", async () => {
    const user = userEvent.setup();
    renderDialog();
    await user.click(runButton());
    await waitFor(() => expect(runPostCalls()).toHaveLength(1));
    expect(lastRunProfile()).not.toHaveProperty("jennifer");
  });

  it("baselines_saved_before_run_create", async () => {
    const user = userEvent.setup();
    renderDialog({ initial: prefillWith(cfgSelected(101, 102)) });
    await editMem(user, "테스트서비스A", "3000");
    await user.click(runButton());
    await waitFor(() => expect(runPostCalls()).toHaveLength(1));
    expect(baselinePuts()).toHaveLength(1);
    expect(baselinePuts()[0].body).toEqual({
      "101": { mem_request_mb: 3000, mem_limit_mb: 4096, cpu_request_m: 500, cpu_limit_m: 2000 },
    });
    expect(calls.indexOf(baselinePuts()[0])).toBeLessThan(calls.indexOf(runPostCalls()[0]));
  });

  it("run_create_waits_for_baseline_save", async () => {
    let release: () => void = () => {};
    baselinesGate = new Promise<void>((resolve) => {
      release = resolve;
    });
    const user = userEvent.setup();
    renderDialog({ initial: prefillWith(cfgSelected(101)) });
    await editMem(user, "테스트서비스A", "3000");
    await user.click(runButton());
    await waitFor(() => expect(baselinePuts()).toHaveLength(1));
    await new Promise((r) => setTimeout(r, 50));
    expect(runPostCalls()).toHaveLength(0);
    release();
    await waitFor(() => expect(runPostCalls()).toHaveLength(1));
  });

  it("load_preset_with_jennifer_switches_simple_to_detailed", async () => {
    presetProfile = {
      vus: 2,
      duration_seconds: 5,
      ramp_up_seconds: 0,
      jennifer: cfgSelected(102),
      latency_basis: "body",
    };
    const user = userEvent.setup();
    renderDialog();
    expect(screen.getByRole("radio", { name: ko.runDialog.modeSimple })).toBeChecked();
    const select = await screen.findByLabelText(ko.runDialog.loadPresetAria);
    await screen.findByRole("option", { name: "loadme" });
    await user.selectOptions(select, "P1");
    await waitFor(() =>
      expect(screen.getByRole("radio", { name: ko.runDialog.modeDetail })).toBeChecked(),
    );
    expect(sectionToggle()).toHaveAttribute("aria-expanded", "true");
    expect(await box("테스트서비스B")).toBeChecked();
  });

  it("no_baseline_put_without_edits", async () => {
    const user = userEvent.setup();
    renderDialog({ initial: prefillWith(cfgSelected(101)) });
    await box("테스트서비스A");
    await user.click(runButton());
    await waitFor(() => expect(runPostCalls()).toHaveLength(1));
    expect(baselinePuts()).toHaveLength(0);
  });

  it("baseline_save_failure_blocks_run", async () => {
    baselinesStatus = 500;
    const user = userEvent.setup();
    renderDialog({ initial: prefillWith(cfgSelected(101)) });
    await editMem(user, "테스트서비스A", "3000");
    await user.click(runButton());
    expect(await screen.findByText(ko.jennifer.baselineSaveFailed("boom"))).toBeInTheDocument();
    expect(runPostCalls()).toHaveLength(0);
  });

  it("cancel_does_not_save_baselines", async () => {
    const user = userEvent.setup();
    const { onCancel } = renderDialog({ initial: prefillWith(cfgSelected(101)) });
    await editMem(user, "테스트서비스A", "3000");
    await user.click(screen.getByRole("button", { name: ko.runDialog.cancel }));
    expect(onCancel).toHaveBeenCalled();
    expect(baselinePuts()).toHaveLength(0);
  });

  it("prefill_from_retry_opens_detailed_and_expanded", async () => {
    renderDialog({ initial: prefillWith(cfgSelected(101, 102)) });
    expect(screen.getByRole("radio", { name: ko.runDialog.modeDetail })).toBeChecked();
    expect(sectionToggle()).toHaveAttribute("aria-expanded", "true");
    expect(await box("테스트서비스A")).toBeChecked();
    expect(await box("테스트서비스B")).toBeChecked();
    expect(await box("테스트서비스C")).not.toBeChecked();
  });

  it("preset_roundtrip_keeps_jennifer", async () => {
    const user = userEvent.setup();
    renderDialog();
    await openSection(user);
    await user.click(screen.getByRole("radio", { name: ko.jennifer.modeSelected }));
    await user.click(await box("테스트서비스A"));
    await user.type(screen.getByLabelText(ko.runDialog.presetNameAria), "내 설정");
    await user.click(screen.getByRole("button", { name: "프리셋으로 저장" }));
    await waitFor(() =>
      expect(
        calls.some((c) => c.method === "POST" && c.url.endsWith("/api/scenarios/S1/presets")),
      ).toBe(true),
    );
    const saved = calls.find(
      (c) => c.method === "POST" && c.url.endsWith("/api/scenarios/S1/presets"),
    )!.body as { profile: { jennifer: unknown } };
    expect(saved.profile.jennifer).toEqual(cfgSelected(101));
    await user.click(await box("테스트서비스A"));
    await user.click(await box("테스트서비스C"));
    const select = await screen.findByLabelText(ko.runDialog.loadPresetAria);
    await screen.findByRole("option", { name: "loadme" });
    await user.selectOptions(select, "P1");
    await waitFor(async () => expect(await box("테스트서비스A")).toBeChecked());
    expect(await box("테스트서비스C")).not.toBeChecked();
  });

  it("remembered_selection_prefills_blank_dialog", async () => {
    window.localStorage.setItem(REMEMBER_KEY, JSON.stringify(cfgSelected(101, 102)));
    renderDialog();
    expect(screen.getByRole("radio", { name: ko.runDialog.modeDetail })).toBeChecked();
    expect(sectionToggle()).toHaveAttribute("aria-expanded", "true");
    expect(await box("테스트서비스A")).toBeChecked();
    expect(await box("테스트서비스B")).toBeChecked();
  });

  it("remembered_none_does_not_open_detailed", () => {
    window.localStorage.setItem(REMEMBER_KEY, JSON.stringify("none"));
    renderDialog();
    expect(screen.getByRole("radio", { name: ko.runDialog.modeSimple })).toBeChecked();
    expect(screen.queryByText(ko.jennifer.sectionTitle)).toBeNull();
  });

  it("remembered_other_connection_is_ignored", () => {
    window.localStorage.setItem(
      REMEMBER_KEY,
      JSON.stringify({ targets: [{ connection_id: 7, mode: "all" }] }),
    );
    renderDialog();
    expect(screen.getByRole("radio", { name: ko.runDialog.modeSimple })).toBeChecked();
    expect(screen.queryByText(ko.jennifer.sectionTitle)).toBeNull();
  });

  it("retry_wins_over_remembered", async () => {
    window.localStorage.setItem(REMEMBER_KEY, JSON.stringify(cfgSelected(101)));
    renderDialog({ initial: prefillWith(cfgSelected(102)) });
    expect(await box("테스트서비스B")).toBeChecked();
    expect(await box("테스트서비스A")).not.toBeChecked();
  });

  it("submit_writes_remembered", async () => {
    const user = userEvent.setup();
    const { onCreated } = renderDialog({ initial: prefillWith(cfgSelected(101)) });
    await box("테스트서비스A");
    await user.click(runButton());
    await waitFor(() => expect(onCreated).toHaveBeenCalled());
    expect(JSON.parse(window.localStorage.getItem(REMEMBER_KEY)!)).toEqual(cfgSelected(101));
  });

  it("submit_none_writes_remembered_none", async () => {
    const user = userEvent.setup();
    const { onCreated } = renderDialog();
    await user.click(runButton());
    await waitFor(() => expect(onCreated).toHaveBeenCalled());
    expect(JSON.parse(window.localStorage.getItem(REMEMBER_KEY)!)).toBe("none");
  });

  it("pool_conflict_resubmit_saves_baselines_once", async () => {
    runConflictFirst = true;
    const user = userEvent.setup();
    const { onCreated } = renderDialog({ initial: prefillWith(cfgSelected(101)) });
    await editMem(user, "테스트서비스A", "3000");
    await user.click(runButton());
    await screen.findByRole("alertdialog", { name: ko.capacityGuard.dialogTitle });
    expect(baselinePuts()).toHaveLength(1);
    expect(window.localStorage.getItem(REMEMBER_KEY)).toBeNull();
    await user.click(screen.getByRole("button", { name: /1 VU로 줄여 진행/ }));
    await waitFor(() => expect(onCreated).toHaveBeenCalled());
    expect(runPostCalls()).toHaveLength(2);
    expect(baselinePuts()).toHaveLength(1);
    expect(runPostCalls()[1].body).toMatchObject({ profile: { jennifer: cfgSelected(101) } });
    expect(JSON.parse(window.localStorage.getItem(REMEMBER_KEY)!)).toEqual(cfgSelected(101));
  });

  it("pool_conflict_force_resubmit_carries_jennifer_without_second_save", async () => {
    runConflictFirst = true;
    const user = userEvent.setup();
    const { onCreated } = renderDialog({ initial: prefillWith(cfgSelected(101)) });
    await editMem(user, "테스트서비스A", "3000");
    await user.click(runButton());
    await screen.findByRole("alertdialog", { name: ko.capacityGuard.dialogTitle });
    await user.click(screen.getByRole("button", { name: ko.capacityGuard.force }));
    await waitFor(() => expect(onCreated).toHaveBeenCalled());
    expect(runPostCalls()).toHaveLength(2);
    expect(runPostCalls()[1].url).toBe("/api/runs?force=true");
    expect(runPostCalls()[1].body).toMatchObject({ profile: { jennifer: cfgSelected(101) } });
    expect(baselinePuts()).toHaveLength(1);
  });

  it("none_then_selected_does_not_resurrect_discarded_edit", async () => {
    const user = userEvent.setup();
    renderDialog({ initial: prefillWith(cfgSelected(101)) });
    await editMem(user, "테스트서비스A", "3000");
    await user.click(screen.getByRole("radio", { name: ko.jennifer.modeNone }));
    await user.click(screen.getByRole("radio", { name: ko.jennifer.modeSelected }));
    const row = within((await box("테스트서비스A")).closest("li") as HTMLElement);
    expect(row.queryByLabelText(`${ko.jennifer.memRequest} 테스트서비스A`)).toBeNull();
    await user.click(runButton());
    await waitFor(() => expect(runPostCalls()).toHaveLength(1));
    expect(baselinePuts()).toHaveLength(0);
  });

  it("orphan_collapsed_hint_comes_from_its_config", async () => {
    const user = userEvent.setup();
    renderDialog({
      connection: UNREGISTERED,
      initial: prefillWith({
        targets: [{ connection_id: 9, mode: "selected", domain_ids: [1, 2] }],
      }),
    });
    await user.click(sectionToggle());
    expect(sectionToggle()).toHaveAttribute("aria-expanded", "false");
    expect(screen.getByText("도메인 2개")).toBeInTheDocument();
  });

  it("registered_connection_with_other_config_connection_shows_orphan", () => {
    renderDialog({ initial: prefillWith({ targets: [{ connection_id: 9, mode: "all" }] }) });
    expect(screen.getByText(ko.jennifer.orphan)).toBeInTheDocument();
  });

  it("remembered_selection_with_unregistered_connection_stays_simple", () => {
    window.localStorage.setItem(REMEMBER_KEY, JSON.stringify(cfgSelected(101)));
    const { container } = renderDialog({ connection: UNREGISTERED });
    expect(screen.getByRole("radio", { name: ko.runDialog.modeSimple })).toBeChecked();
    expect(container.textContent).not.toContain("Jennifer");
  });

  it("saving_preset_after_baseline_edit_sends_no_baseline_put", async () => {
    const user = userEvent.setup();
    renderDialog({ initial: prefillWith(cfgSelected(101)) });
    await editMem(user, "테스트서비스A", "3000");
    await user.type(screen.getByLabelText(ko.runDialog.presetNameAria), "내 설정");
    await user.click(screen.getByRole("button", { name: "프리셋으로 저장" }));
    await waitFor(() =>
      expect(
        calls.some((c) => c.method === "POST" && c.url.endsWith("/api/scenarios/S1/presets")),
      ).toBe(true),
    );
    expect(baselinePuts()).toHaveLength(0);
  });

  describe("connection changes while the dialog is open", () => {
    function renderRerenderable(
      opts: { initial?: RunPrefill | null; connection?: JenniferConnection } = {},
    ) {
      const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
      const initial = opts.initial === undefined ? prefillWith(cfgSelected(101)) : opts.initial;
      const ui = (conn: JenniferConnection) => (
        <QueryClientProvider client={qc}>
          <RunDialog
            scenarioId="S1"
            hasLoop={false}
            scenario={null}
            initial={initial ?? undefined}
            jenniferConnection={conn}
            onCreated={vi.fn()}
            onCancel={vi.fn()}
          />
        </QueryClientProvider>
      );
      const utils = render(ui(opts.connection ?? CONN));
      return { ...utils, again: (conn: JenniferConnection) => utils.rerender(ui(conn)) };
    }

    it("new_connection_id_turns_selection_into_orphan_and_keeps_original_id", async () => {
      const user = userEvent.setup();
      const { again } = renderRerenderable();
      await box("테스트서비스A");
      again({ ...(CONN as Extract<JenniferConnection, { registered: true }>), id: 2 });
      expect(await screen.findByText(ko.jennifer.orphan)).toBeInTheDocument();
      expect(screen.queryByRole("checkbox", { name: "테스트서비스A" })).toBeNull();
      await user.click(runButton());
      await waitFor(() => expect(runPostCalls()).toHaveLength(1));
      expect(lastRunProfile().jennifer).toEqual(cfgSelected(101));
      expect(baselinePuts()).toHaveLength(0);
    });

    it("unregistered_connection_turns_selection_into_orphan", async () => {
      const user = userEvent.setup();
      const { again } = renderRerenderable();
      await box("테스트서비스A");
      again(UNREGISTERED);
      expect(await screen.findByText(ko.jennifer.orphan)).toBeInTheDocument();
      await user.click(runButton());
      await waitFor(() => expect(runPostCalls()).toHaveLength(1));
      expect(lastRunProfile().jennifer).toEqual(cfgSelected(101));
    });

    const CONN_2 = { ...(CONN as Extract<JenniferConnection, { registered: true }>), id: 2 };

    it("removing_the_orphan_rebinds_the_next_choice_to_the_live_connection", async () => {
      const user = userEvent.setup();
      const { again } = renderRerenderable();
      await box("테스트서비스A");
      again(CONN_2);
      expect(await screen.findByText(ko.jennifer.orphan)).toBeInTheDocument();
      await user.click(screen.getByRole("button", { name: ko.jennifer.orphanRemove }));
      await user.click(screen.getByRole("radio", { name: ko.jennifer.modeAll }));
      expect(screen.queryByText(ko.jennifer.orphan)).toBeNull();
      await user.click(runButton());
      await waitFor(() => expect(runPostCalls()).toHaveLength(1));
      expect(lastRunProfile().jennifer).toEqual({
        targets: [{ connection_id: 2, mode: "all" }],
      });
    });

    it("removing_the_orphan_moves_focus_to_the_none_radio", async () => {
      const user = userEvent.setup();
      const { again } = renderRerenderable();
      await box("테스트서비스A");
      again(CONN_2);
      expect(await screen.findByText(ko.jennifer.orphan)).toBeInTheDocument();
      await user.click(screen.getByRole("button", { name: ko.jennifer.orphanRemove }));
      const none = screen.getByRole("radio", { name: ko.jennifer.modeNone });
      expect(none).toHaveAttribute("aria-checked", "true");
      expect(document.activeElement).toBe(none);
    });

    it("empty_selected_value_rebinds_instead_of_becoming_orphan", async () => {
      const user = userEvent.setup();
      const { again } = renderRerenderable({ initial: null });
      await openSection(user);
      await user.click(screen.getByRole("radio", { name: ko.jennifer.modeSelected }));
      await box("테스트서비스A");
      again(CONN_2);
      expect(screen.queryByText(ko.jennifer.orphan)).toBeNull();
      expect(screen.getByRole("radio", { name: ko.jennifer.modeSelected })).toHaveAttribute(
        "aria-checked",
        "true",
      );
      expect(screen.getByText(ko.jennifer.selectedNeedsOne)).toBeInTheDocument();
      await user.click(runButton());
      expect(runPostCalls()).toHaveLength(0);
      await user.click(await box("테스트서비스A"));
      await user.click(runButton());
      await waitFor(() => expect(runPostCalls()).toHaveLength(1));
      expect(lastRunProfile().jennifer).toEqual({
        targets: [{ connection_id: 2, mode: "selected", domain_ids: [101] }],
      });
    });

    it("empty_selected_value_with_unregistered_connection_is_none_and_does_not_block_submit", async () => {
      const user = userEvent.setup();
      const { again } = renderRerenderable({ initial: null });
      await openSection(user);
      await user.click(screen.getByRole("radio", { name: ko.jennifer.modeSelected }));
      await box("테스트서비스A");
      again(UNREGISTERED);
      expect(screen.queryByText(ko.jennifer.sectionTitle)).toBeNull();
      expect(screen.queryByRole("radiogroup", { name: ko.jennifer.modeLabel })).toBeNull();
      expect(screen.queryByText(ko.jennifer.selectedNeedsOne)).toBeNull();
      expect(runButton()).toBeEnabled();
      await user.click(runButton());
      await waitFor(() => expect(runPostCalls()).toHaveLength(1));
      expect(lastRunProfile()).not.toHaveProperty("jennifer");
      expect(baselinePuts()).toHaveLength(0);
    });

    it("picked_domains_are_restored_after_none_under_the_same_connection", async () => {
      const user = userEvent.setup();
      renderRerenderable({ initial: null });
      await openSection(user);
      await user.click(screen.getByRole("radio", { name: ko.jennifer.modeSelected }));
      await user.click(await box("테스트서비스A"));
      await user.click(await box("테스트서비스B"));
      await user.click(screen.getByRole("radio", { name: ko.jennifer.modeNone }));
      await user.click(screen.getByRole("radio", { name: ko.jennifer.modeSelected }));
      expect(await box("테스트서비스A")).toBeChecked();
      expect(await box("테스트서비스B")).toBeChecked();
    });

    it("picked_domains_are_not_restored_under_a_different_connection", async () => {
      const user = userEvent.setup();
      const { again } = renderRerenderable({ initial: null });
      await openSection(user);
      await user.click(screen.getByRole("radio", { name: ko.jennifer.modeSelected }));
      await user.click(await box("테스트서비스A"));
      await user.click(await box("테스트서비스B"));
      await user.click(screen.getByRole("radio", { name: ko.jennifer.modeNone }));
      again(CONN_2);
      await user.click(screen.getByRole("radio", { name: ko.jennifer.modeSelected }));
      expect(await box("테스트서비스A")).not.toBeChecked();
      expect(await box("테스트서비스B")).not.toBeChecked();
    });

    it("none_chosen_under_the_old_connection_binds_the_next_choice_to_the_new_one", async () => {
      const user = userEvent.setup();
      const { again } = renderRerenderable({ initial: null });
      await openSection(user);
      again(CONN_2);
      await user.click(screen.getByRole("radio", { name: ko.jennifer.modeAll }));
      expect(screen.queryByText(ko.jennifer.orphan)).toBeNull();
      await user.click(runButton());
      await waitFor(() => expect(runPostCalls()).toHaveLength(1));
      expect(lastRunProfile().jennifer).toEqual({
        targets: [{ connection_id: 2, mode: "all" }],
      });
    });

    it("mounted_unregistered_then_registered_binds_the_choice_to_that_id", async () => {
      const user = userEvent.setup();
      const { again } = renderRerenderable({ initial: null, connection: UNREGISTERED });
      again(CONN);
      await openSection(user);
      await user.click(screen.getByRole("radio", { name: ko.jennifer.modeAll }));
      again(CONN_2);
      expect(await screen.findByText(ko.jennifer.orphan)).toBeInTheDocument();
      await user.click(runButton());
      await waitFor(() => expect(runPostCalls()).toHaveLength(1));
      expect(lastRunProfile().jennifer).toEqual({
        targets: [{ connection_id: 1, mode: "all" }],
      });
    });

    it("same_connection_id_keeps_selection_and_unsaved_edit", async () => {
      const user = userEvent.setup();
      const { again } = renderRerenderable();
      await editMem(user, "테스트서비스A", "3000");
      again({ ...(CONN as Extract<JenniferConnection, { registered: true }>) });
      expect(screen.queryByText(ko.jennifer.orphan)).toBeNull();
      expect(
        (screen.getByLabelText(`${ko.jennifer.memRequest} 테스트서비스A`) as HTMLInputElement)
          .value,
      ).toBe("3000");
    });
  });

  it("load_preset_opens_section_and_drops_edits", async () => {
    presetProfile = { vus: 2, duration_seconds: 5, ramp_up_seconds: 0, jennifer: cfgSelected(102) };
    const user = userEvent.setup();
    renderDialog();
    await openSection(user);
    await user.click(screen.getByRole("radio", { name: ko.jennifer.modeSelected }));
    await user.click(await box("테스트서비스A"));
    await editMem(user, "테스트서비스A", "3000");
    await user.click(sectionToggle());
    expect(sectionToggle()).toHaveAttribute("aria-expanded", "false");
    const select = await screen.findByLabelText(ko.runDialog.loadPresetAria);
    await screen.findByRole("option", { name: "loadme" });
    await user.selectOptions(select, "P1");
    await waitFor(() => expect(sectionToggle()).toHaveAttribute("aria-expanded", "true"));
    expect(await box("테스트서비스B")).toBeChecked();
    await user.click(runButton());
    await waitFor(() => expect(runPostCalls()).toHaveLength(1));
    expect(baselinePuts()).toHaveLength(0);
  });

  it("orphan_profile_shows_notice_and_still_submits", async () => {
    const orphan: JenniferRunConfig = { targets: [{ connection_id: 9, mode: "all" }] };
    const user = userEvent.setup();
    renderDialog({ connection: UNREGISTERED, initial: prefillWith(orphan) });
    expect(screen.getByText(ko.jennifer.orphan)).toBeInTheDocument();
    await user.click(runButton());
    await waitFor(() => expect(runPostCalls()).toHaveLength(1));
    expect(lastRunProfile().jennifer).toEqual(orphan);
  });

  it("orphan_remove_then_submit_omits_key", async () => {
    const orphan: JenniferRunConfig = { targets: [{ connection_id: 9, mode: "all" }] };
    const user = userEvent.setup();
    renderDialog({ connection: UNREGISTERED, initial: prefillWith(orphan) });
    await user.click(screen.getByRole("button", { name: ko.jennifer.orphanRemove }));
    expect(screen.queryByText(ko.jennifer.orphan)).toBeNull();
    await user.click(runButton());
    await waitFor(() => expect(runPostCalls()).toHaveLength(1));
    expect(lastRunProfile()).not.toHaveProperty("jennifer");
  });

  it("errors_block_submit", async () => {
    const user = userEvent.setup();
    renderDialog();
    await openSection(user);
    await user.click(screen.getByRole("radio", { name: ko.jennifer.modeSelected }));
    await box("테스트서비스A");
    expect(screen.getByText(ko.jennifer.selectedNeedsOne)).toBeInTheDocument();
    await user.click(runButton());
    expect(runPostCalls()).toHaveLength(0);
  });

  it("invalid_baseline_text_survives_collapse_and_mode_switch", async () => {
    const user = userEvent.setup();
    renderDialog();
    await openSection(user);
    await user.click(screen.getByRole("radio", { name: ko.jennifer.modeSelected }));
    await user.click(await box("테스트서비스A"));
    await editMem(user, "테스트서비스A", "12a");
    expect(within(sectionBox()).getByText(ko.jennifer.baselineRange)).toBeInTheDocument();

    const reopenInput = async () => {
      const row = within((await box("테스트서비스A")).closest("li") as HTMLElement);
      await user.click(row.getByRole("button", { name: /^수정 — / }));
      return row.getByLabelText(`${ko.jennifer.memRequest} 테스트서비스A`) as HTMLInputElement;
    };

    await user.click(sectionToggle());
    await user.click(sectionToggle());
    expect((await reopenInput()).value).toBe("12a");
    expect(within(sectionBox()).getByText(ko.jennifer.baselineRange)).toBeInTheDocument();

    await user.click(screen.getByRole("radio", { name: ko.runDialog.modeSimple }));
    await toDetailed(user);
    expect((await reopenInput()).value).toBe("12a");
    expect(within(sectionBox()).getByText(ko.jennifer.baselineRange)).toBeInTheDocument();
    expect(screen.queryByDisplayValue("NaN")).toBeNull();

    await user.click(runButton());
    expect(runPostCalls()).toHaveLength(0);
    expect(baselinePuts()).toHaveLength(0);
  });

  it("invalid_hidden_selection_is_listed_in_simple_mode", async () => {
    const user = userEvent.setup();
    renderDialog();
    await openSection(user);
    await user.click(screen.getByRole("radio", { name: ko.jennifer.modeSelected }));
    await user.click(screen.getByRole("radio", { name: ko.runDialog.modeSimple }));
    expect(screen.getByText(ko.jennifer.selectedNeedsOne)).toBeInTheDocument();
    expect(runButton()).toBeDisabled();
  });
});
