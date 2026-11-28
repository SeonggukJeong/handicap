import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { ScheduleForm } from "../ScheduleForm";
import { ko } from "../../../i18n/ko";
import * as schedApi from "../../../api/schedules";
import type { JenniferConnection } from "../../../api/jennifer";
import type { JenniferRunConfig, Profile } from "../../../api/schemas";

const REMEMBER_KEY = "handicap:run:jennifer-selection:v1";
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
const OTHER_CONN: JenniferConnection = { ...CONN, id: 2 };
const DOMAINS = ["테스트서비스A", "테스트서비스B", "테스트서비스C"].map((name, i) => ({
  domain_id: 101 + i,
  name,
  instances_total: 3 + i,
  instances_live: 3 + i,
}));

const cfgSelected = (connectionId: number, ...ids: number[]): JenniferRunConfig => ({
  targets: [{ connection_id: connectionId, mode: "selected", domain_ids: ids }],
});

const BASE_PROFILE = {
  vus: 3,
  duration_seconds: 10,
  ramp_up_seconds: 0,
  loop_breakdown_cap: 256,
  http_timeout_seconds: 30,
};

function initialWith(jennifer?: JenniferRunConfig, extra: Record<string, unknown> = {}) {
  return {
    name: "nightly",
    scenario_id: "s1",
    profile: { ...BASE_PROFILE, ...(jennifer ? { jennifer } : {}), ...extra } as Profile,
    env: {},
    trigger: { kind: "cron" as const, cron_expr: "0 2 * * *" },
    enabled: true,
  };
}

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });
}

let fetchedUrls: string[] = [];

beforeEach(() => {
  window.localStorage.clear();
  fetchedUrls = [];
  vi.spyOn(schedApi, "previewNext").mockResolvedValue([1]);
  vi.stubGlobal(
    "fetch",
    vi.fn().mockImplementation((url: string) => {
      const u = String(url);
      fetchedUrls.push(u);
      if (u === "/api/jennifer/domains") return Promise.resolve(jsonResponse({ domains: DOMAINS }));
      return Promise.resolve(jsonResponse({ scenarios: [], datasets: [] }));
    }),
  );
});

function renderForm(
  opts: {
    connection?: JenniferConnection;
    initial?: ReturnType<typeof initialWith>;
    submitting?: boolean;
  } = {},
) {
  const onSubmit = vi.fn();
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const props = {
    scenarioOptions: [{ id: "s1", name: "scn" }],
    onSubmit,
    submitting: opts.submitting ?? false,
    initial: opts.initial ?? initialWith(),
    ...(opts.connection ? { jenniferConnection: opts.connection } : {}),
  };
  const utils = render(
    <QueryClientProvider client={qc}>
      <ScheduleForm {...props} />
    </QueryClientProvider>,
  );
  return { ...utils, onSubmit };
}

const sectionToggle = () =>
  screen.queryByRole("button", { name: new RegExp(ko.jennifer.sectionTitle) });
const saveButton = () => screen.getByRole("button", { name: "저장" });
const submitted = (onSubmit: ReturnType<typeof vi.fn>) => ({
  input: onSubmit.mock.calls[0][0] as { profile: Record<string, unknown> },
  extras: onSubmit.mock.calls[0][1] as { jenniferBaselines: Record<string, unknown> },
});

describe("ScheduleForm — Jennifer 지표 수집 칸", () => {
  it("no_section_when_unregistered_and_no_value", () => {
    renderForm();
    expect(screen.queryByText(ko.jennifer.sectionTitle)).toBeNull();
    expect(screen.queryByRole("radiogroup", { name: ko.jennifer.modeLabel })).toBeNull();
    expect(document.body.textContent).not.toContain("Jennifer");
  });

  it("section_collapsed_by_default_with_hint", async () => {
    const user = userEvent.setup();
    renderForm({ connection: CONN });
    const toggle = sectionToggle();
    expect(toggle).not.toBeNull();
    expect(toggle).toHaveAttribute("aria-expanded", "false");
    expect(screen.queryByRole("radiogroup", { name: ko.jennifer.modeLabel })).toBeNull();
    expect(screen.queryByText(ko.jennifer.hintAll)).toBeNull();
    // 기존 접힘 칸과 같은 모양: 같은 부모 안에서 나란히 접혀 있다
    const slo = screen.getByRole("button", { name: /SLO 기준/ });
    expect(slo).toHaveAttribute("aria-expanded", "false");
    expect(toggle!.className).toBe(slo.className);
    await user.click(toggle!);
    expect(toggle).toHaveAttribute("aria-expanded", "true");
    await user.click(screen.getByRole("radio", { name: ko.jennifer.modeAll }));
    await user.click(toggle!);
    expect(screen.getByText(ko.jennifer.hintAll)).toBeInTheDocument();
  });

  it("seeded_value_opens_section", () => {
    renderForm({ connection: CONN, initial: initialWith(cfgSelected(1, 101, 102)) });
    expect(sectionToggle()).toHaveAttribute("aria-expanded", "true");
    expect(screen.getByRole("radiogroup", { name: ko.jennifer.modeLabel })).toBeInTheDocument();
  });

  it("save_sends_profile_jennifer", async () => {
    const user = userEvent.setup();
    const { onSubmit } = renderForm({ connection: CONN });
    await user.click(sectionToggle()!);
    await user.click(screen.getByRole("radio", { name: ko.jennifer.modeAll }));
    await user.click(saveButton());
    await waitFor(() => expect(onSubmit).toHaveBeenCalled());
    expect(submitted(onSubmit).input.profile.jennifer).toEqual({
      targets: [{ connection_id: 1, mode: "all" }],
    });
  });

  it("none_mode_sends_no_jennifer_key", async () => {
    const user = userEvent.setup();
    const { onSubmit } = renderForm({ connection: CONN });
    await user.click(saveButton());
    await waitFor(() => expect(onSubmit).toHaveBeenCalled());
    expect(submitted(onSubmit).input.profile).not.toHaveProperty("jennifer");
    expect(submitted(onSubmit).extras).toEqual({ jenniferBaselines: {} });
  });

  it("edit_existing_schedule_keeps_jennifer_untouched", async () => {
    const user = userEvent.setup();
    const cfg = cfgSelected(1, 101, 102);
    const { onSubmit } = renderForm({
      connection: CONN,
      initial: initialWith(cfg, { vus: 5 }),
    });
    await user.click(saveButton());
    await waitFor(() => expect(onSubmit).toHaveBeenCalled());
    expect(submitted(onSubmit).input.profile.jennifer).toEqual(cfg);
    expect(submitted(onSubmit).input.profile.vus).toBe(5);
  });

  it("edit_keeps_jennifer_when_connection_unregistered", async () => {
    const user = userEvent.setup();
    const cfg = cfgSelected(9, 101);
    const { onSubmit } = renderForm({ initial: initialWith(cfg) });
    await user.click(saveButton());
    await waitFor(() => expect(onSubmit).toHaveBeenCalled());
    expect(submitted(onSubmit).input.profile.jennifer).toEqual(cfg);
  });

  it("submit_passes_baseline_edits", async () => {
    const user = userEvent.setup();
    const { onSubmit } = renderForm({
      connection: CONN,
      initial: initialWith(cfgSelected(1, 101, 102)),
    });
    const row = within(
      (await screen.findByRole("checkbox", { name: "테스트서비스B" })).closest("li") as HTMLElement,
    );
    await user.click(row.getByRole("button", { name: /^수정 — / }));
    await user.type(row.getByLabelText(`${ko.jennifer.memRequest} 테스트서비스B`), "512");
    await user.click(saveButton());
    await waitFor(() => expect(onSubmit).toHaveBeenCalled());
    expect(submitted(onSubmit).extras).toEqual({
      jenniferBaselines: { "102": { mem_request_mb: 512 } },
    });
  });

  it("note_says_save_not_run", async () => {
    renderForm({ connection: CONN, initial: initialWith(cfgSelected(1, 101)) });
    await screen.findByRole("checkbox", { name: "테스트서비스A" });
    expect(screen.getByText(new RegExp(ko.jennifer.baselineSaveOnSchedule))).toBeInTheDocument();
    expect(screen.queryByText(new RegExp(ko.jennifer.baselineSaveOnRun))).toBeNull();
  });

  it("does_not_read_or_write_remembered_selection", async () => {
    const user = userEvent.setup();
    window.localStorage.setItem(REMEMBER_KEY, JSON.stringify(cfgSelected(1, 101)));
    const getItem = vi.spyOn(Storage.prototype, "getItem");
    const setItem = vi.spyOn(Storage.prototype, "setItem");
    const { onSubmit } = renderForm({ connection: CONN });
    expect(sectionToggle()).toHaveAttribute("aria-expanded", "false");
    await user.click(sectionToggle()!);
    expect(screen.getByRole("radio", { name: ko.jennifer.modeNone })).toBeChecked();
    await user.click(screen.getByRole("radio", { name: ko.jennifer.modeAll }));
    await user.click(saveButton());
    await waitFor(() => expect(onSubmit).toHaveBeenCalled());
    expect(getItem.mock.calls.map((c) => c[0])).not.toContain(REMEMBER_KEY);
    expect(setItem.mock.calls.map((c) => c[0])).not.toContain(REMEMBER_KEY);
    expect(window.localStorage.getItem(REMEMBER_KEY)).toBe(JSON.stringify(cfgSelected(1, 101)));
  });

  it("orphan_notice_and_remove", async () => {
    const user = userEvent.setup();
    const { onSubmit } = renderForm({ initial: initialWith(cfgSelected(9, 101)) });
    expect(sectionToggle()).toHaveAttribute("aria-expanded", "true");
    expect(screen.getByText(ko.jennifer.orphan)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: ko.jennifer.orphanRemove }));
    await user.click(saveButton());
    await waitFor(() => expect(onSubmit).toHaveBeenCalled());
    expect(submitted(onSubmit).input.profile).not.toHaveProperty("jennifer");
  });

  it("changed_connection_keeps_original_id_until_user_acts", async () => {
    const user = userEvent.setup();
    const cfg = cfgSelected(1, 101);
    const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const onSubmit = vi.fn();
    const mk = (connection: JenniferConnection) => (
      <QueryClientProvider client={qc}>
        <ScheduleForm
          scenarioOptions={[{ id: "s1", name: "scn" }]}
          onSubmit={onSubmit}
          submitting={false}
          initial={initialWith(cfg)}
          jenniferConnection={connection}
        />
      </QueryClientProvider>
    );
    const { rerender } = render(mk(CONN));
    rerender(mk(OTHER_CONN));
    expect(screen.getByText(ko.jennifer.orphan)).toBeInTheDocument();
    await user.click(saveButton());
    await waitFor(() => expect(onSubmit).toHaveBeenCalled());
    expect(submitted(onSubmit).input.profile.jennifer).toEqual(cfg);
  });

  it("empty_selected_value_with_unregistered_connection_is_none_and_does_not_block_save", async () => {
    const user = userEvent.setup();
    const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const onSubmit = vi.fn();
    const mk = (connection: JenniferConnection) => (
      <QueryClientProvider client={qc}>
        <ScheduleForm
          scenarioOptions={[{ id: "s1", name: "scn" }]}
          onSubmit={onSubmit}
          submitting={false}
          initial={initialWith()}
          jenniferConnection={connection}
        />
      </QueryClientProvider>
    );
    const { rerender } = render(mk(CONN));
    await user.click(sectionToggle()!);
    await user.click(screen.getByRole("radio", { name: ko.jennifer.modeSelected }));
    await screen.findByRole("checkbox", { name: "테스트서비스A" });
    rerender(mk({ registered: false }));
    expect(screen.queryByText(ko.jennifer.sectionTitle)).toBeNull();
    expect(screen.queryByRole("radiogroup", { name: ko.jennifer.modeLabel })).toBeNull();
    expect(screen.queryByText(ko.jennifer.selectedNeedsOne)).toBeNull();
    expect(saveButton()).toBeEnabled();
    await user.click(saveButton());
    await waitFor(() => expect(onSubmit).toHaveBeenCalled());
    expect(submitted(onSubmit).input.profile).not.toHaveProperty("jennifer");
    expect(submitted(onSubmit).extras).toEqual({ jenniferBaselines: {} });
  });

  it("removing_the_orphan_moves_focus_to_the_none_radio", async () => {
    const user = userEvent.setup();
    const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const mk = (connection: JenniferConnection) => (
      <QueryClientProvider client={qc}>
        <ScheduleForm
          scenarioOptions={[{ id: "s1", name: "scn" }]}
          onSubmit={vi.fn()}
          submitting={false}
          initial={initialWith(cfgSelected(1, 101))}
          jenniferConnection={connection}
        />
      </QueryClientProvider>
    );
    const { rerender } = render(mk(CONN));
    await screen.findByRole("checkbox", { name: "테스트서비스A" });
    rerender(mk(OTHER_CONN));
    await user.click(screen.getByRole("button", { name: ko.jennifer.orphanRemove }));
    const none = screen.getByRole("radio", { name: ko.jennifer.modeNone });
    expect(none).toHaveAttribute("aria-checked", "true");
    expect(document.activeElement).toBe(none);
  });

  it("does_not_fetch_domains_while_collapsed_unregistered", () => {
    renderForm();
    expect(fetchedUrls).not.toContain("/api/jennifer/domains");
  });
});
