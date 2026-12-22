import { describe, it, expect, beforeEach, afterEach, vi } from "vitest";
import { render, screen, waitFor, fireEvent, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { MemoryRouter, Route, Routes, useLocation } from "react-router-dom";
import { MonitorEditPage } from "../MonitorEditPage";
import { ko } from "../../i18n/ko";
import { downloadBoardFile } from "../../api/monitorTransfer";

vi.mock("../../api/monitorTransfer", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../api/monitorTransfer")>()),
  downloadBoardFile: vi.fn(),
}));

const SID = "01HZZZZZZZZZZZZZZZZZZZZZZ1";
const STEP_A = "01HZZZZZZZZZZZZZZZZZZZZZA1";
const STEP_B = "01HZZZZZZZZZZZZZZZZZZZZZB1";
const YAML = `version: 1
name: 점검
steps:
  - id: ${STEP_A}
    name: 로그인 호출
    type: http
    request:
      method: GET
      url: http://x/a
  - id: ${STEP_B}
    name: 조회 호출
    type: http
    request:
      method: GET
      url: http://x/b
`;
const LOOP_ID = "01HZZZZZZZZZZZZZZZZZZZZZK1";
const LOOP_YAML = `${YAML}  - id: ${LOOP_ID}
    name: 주문 재시도
    type: loop
    repeat: 3
    while: { left: "{{code}}", op: eq, right: WAIT }
    do:
      - id: 01HZZZZZZZZZZZZZZZZZZZZZH1
        name: 대기 조회
        type: http
        request:
          method: GET
          url: http://x/c
`;
const scenarios = {
  scenarios: [
    { id: SID, name: "점검", yaml: YAML, version: 1, created_at: 1, updated_at: 1, group: null },
  ],
};
const environments = {
  environments: [{ id: "E1", name: "staging", var_count: 0, created_at: 1, updated_at: 1 }],
};

function panel(over: Record<string, unknown> = {}) {
  return {
    id: "01HZZZZZZZZZZZZZZZZZZZZZP1",
    title: "결제",
    scenario_id: SID,
    environment_id: null,
    interval_seconds: 10,
    timeout_seconds: 5,
    latency_source: { kind: "total" },
    thresholds: [],
    bar_count: 60,
    graph_max_ms: 2000,
    conditions: [],
    display_items: [],
    ...over,
  };
}
function board(over: Record<string, unknown> = {}) {
  return {
    id: "B1",
    name: "운영실",
    config: {
      font_scale: "large",
      show_latency_stats: true,
      record_limit_kb: 128,
      display_style: "border",
      blink: "fail",
      panels: [panel()],
    },
    enabled: false,
    created_at: 1,
    updated_at: 1,
    ...over,
  };
}

const fetchMock = vi.fn();
const MS_LABEL = new RegExp(`${ko.monitor.thresholdMs}$`);
type Call = { method: string; path: string; body: unknown };
let calls: Call[] = [];
let handlers: Record<string, (body: unknown) => Response | Promise<Response>> = {};

function json(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });
}

beforeEach(() => {
  vi.mocked(downloadBoardFile).mockReset();
  calls = [];
  handlers = {
    "GET /api/scenarios": () => json(scenarios),
    "GET /api/environments": () => json(environments),
  };
  fetchMock.mockReset();
  fetchMock.mockImplementation((url: string, init?: RequestInit) => {
    const method = init?.method ?? "GET";
    const body = init?.body ? JSON.parse(String(init.body)) : undefined;
    calls.push({ method, path: String(url), body });
    const h = handlers[`${method} ${url}`];
    if (!h) return Promise.resolve(json({ error: `unmocked ${method} ${url}` }, 500));
    return Promise.resolve(h(body));
  });
  vi.stubGlobal("fetch", fetchMock);
});
afterEach(() => {
  cleanFullscreen();
  vi.unstubAllGlobals();
});

function LocationProbe() {
  const loc = useLocation();
  return (
    <>
      <span data-testid="loc">{loc.pathname}</span>
      <span data-testid="location-state">{JSON.stringify(loc.state)}</span>
    </>
  );
}

async function expandAll() {
  const user = userEvent.setup();
  await user.click(await screen.findByRole("button", { name: ko.monitor.expandAll }));
}
const toggles = () => screen.getAllByRole("button", { name: /^[▸▾] 칸 \d/ });

function renderAt(path: string) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={qc}>
      <MemoryRouter initialEntries={[path]}>
        <LocationProbe />
        <Routes>
          <Route path="/monitors" element={<div>LIST</div>} />
          <Route path="/monitors/new" element={<MonitorEditPage />} />
          <Route path="/monitors/:id" element={<MonitorEditPage />} />
          <Route path="/monitors/:id/display" element={<div>DISPLAY</div>} />
        </Routes>
      </MemoryRouter>
    </QueryClientProvider>,
  );
}
const sent = (method: string, path: string) =>
  calls.filter((c) => c.method === method && c.path === path);

function cleanFullscreen() {
  const d = document as unknown as Record<string, unknown>;
  delete (document.documentElement as unknown as Record<string, unknown>).requestFullscreen;
  delete d.fullscreenElement;
  delete d.exitFullscreen;
}

const COND_A = {
  step_id: STEP_A,
  source: "body",
  path: "$.resultCode",
  op: "eq",
  value: "0000",
  ignore_case: true,
  trim: false,
};
const COND_B = {
  step_id: STEP_B,
  source: "status",
  path: "",
  op: "eq",
  value: "200",
  ignore_case: false,
  trim: false,
};
const withConds = (conds: unknown[]) =>
  board({
    config: {
      font_scale: "large",
      show_latency_stats: true,
      record_limit_kb: 128,
      display_style: "border",
      blink: "fail",
      panels: [panel({ conditions: conds })],
    },
  });
const SUMMARY_A = "resultCode = 0000 · 로그인 호출 · 대소문자 무시";
const SUMMARY_B = "상태코드 = 200 · 조회 호출";
const putConds = () =>
  (
    sent("PUT", "/api/monitor-boards/B1")[0].body as {
      config: { panels: { conditions: Record<string, unknown>[] }[] };
    }
  ).config.panels[0].conditions;

describe("MonitorEditPage", () => {
  it("panel_header_label_never_shrinks_or_wraps", async () => {
    // jsdom has no layout: this is a class-level guard only. The real one-line
    // collapsed card height is verified live (long scenario name wrapped "칸 N" to 2 lines).
    renderAt("/monitors/new");
    const toggle = (await screen.findAllByRole("button", { expanded: true }))
      .concat(screen.queryAllByRole("button", { expanded: false }))
      .find((b) => b.textContent?.includes(`${ko.monitor.panels} 1`));
    const label = toggle!.querySelector("span")!;
    expect(label.textContent).toContain(`${ko.monitor.panels} 1`);
    expect(label).toHaveClass("shrink-0", "whitespace-nowrap");
  });

  it("renders_board_fields_and_default_panel", async () => {
    renderAt("/monitors/new");
    expect(await screen.findByLabelText(ko.monitor.boardName)).toBeInTheDocument();
    expect(screen.getAllByLabelText(ko.monitor.interval)).toHaveLength(1);
    expect(screen.getByLabelText(ko.monitor.interval)).toHaveValue(10);
    expect(screen.getByLabelText(ko.monitor.fontScale)).toHaveDisplayValue(
      ko.monitor.fontScaleOptions.large,
    );
    expect(screen.getByLabelText(ko.monitor.blink)).toHaveDisplayValue(
      ko.monitor.blinkOptions.fail,
    );
    expect(screen.queryByLabelText(MS_LABEL)).not.toBeInTheDocument();
  });

  it("mix_scenario_panel_shows_note_and_still_saves", async () => {
    const user = userEvent.setup();
    const mixYaml = `version: 1
name: m
steps:
  - id: 01HZZZZZZZZZZZZZZZZZZZZZM1
    name: mix
    type: mix
    flows:
      - name: a
        steps:
          - { id: ${STEP_A}, name: s, type: http, request: { method: GET, url: /s } }
`;
    handlers["GET /api/scenarios"] = () =>
      json({ scenarios: [{ ...scenarios.scenarios[0], yaml: mixYaml }] });
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    handlers["PUT /api/monitor-boards/B1"] = (b) =>
      json(board({ config: (b as { config: unknown }).config }));
    renderAt("/monitors/B1");
    await expandAll();
    expect(await screen.findByText(ko.monitor.mixScenarioNote)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: ko.monitor.save }));
    await waitFor(() => expect(sent("PUT", "/api/monitor-boards/B1")).toHaveLength(1));
  });

  it("record_limit_field_shows_hint_and_range_error", async () => {
    renderAt("/monitors/new");
    const input = await screen.findByLabelText(ko.monitor.recordLimit);
    expect(input).toHaveValue(128);
    expect(screen.getByText(ko.monitor.recordLimitHint("7.5"))).toBeInTheDocument();
    expect(screen.queryByText(ko.monitor.recordLimitRange)).not.toBeInTheDocument();
    expect(input).toHaveAttribute("aria-invalid", "false");
    expect(input).toHaveAccessibleDescription(ko.monitor.recordLimitHint("7.5"));
    for (const bad of ["2000", "16.5"]) {
      fireEvent.change(input, { target: { value: bad } });
      expect(screen.getByText(ko.monitor.recordLimitRange)).toBeInTheDocument();
      expect(screen.queryByText(/이 보드 최대 약/)).not.toBeInTheDocument();
      expect(input).toHaveAttribute("aria-invalid", "true");
      expect(input).toHaveAccessibleDescription(ko.monitor.recordLimitRange);
    }
    fireEvent.change(input, { target: { value: "512" } });
    expect(screen.queryByText(ko.monitor.recordLimitRange)).not.toBeInTheDocument();
    expect(screen.getByText(ko.monitor.recordLimitHint("30"))).toBeInTheDocument();
  });

  it("record_limit_saved_in_put", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    handlers["PUT /api/monitor-boards/B1"] = (b) =>
      json(board({ config: (b as { config: unknown }).config }));
    renderAt("/monitors/B1");
    const input = await screen.findByLabelText(ko.monitor.recordLimit);
    expect(input).toHaveValue(128);
    fireEvent.change(input, { target: { value: "512" } });
    await user.click(screen.getByRole("button", { name: ko.monitor.save }));
    await waitFor(() => expect(sent("PUT", "/api/monitor-boards/B1")).toHaveLength(1));
    const body = sent("PUT", "/api/monitor-boards/B1")[0].body as {
      config: { record_limit_kb: number };
    };
    expect(body.config.record_limit_kb).toBe(512);
  });

  it("display_style_select_saves", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    handlers["PUT /api/monitor-boards/B1"] = (b) =>
      json(board({ config: (b as { config: unknown }).config }));
    renderAt("/monitors/B1");
    await expandAll();
    const sel = await screen.findByLabelText(ko.monitor.displayStyle);
    expect(sel).toHaveDisplayValue(ko.monitor.displayStyleOptions.border);
    await user.selectOptions(sel, ko.monitor.displayStyleOptions.fill);
    await user.click(screen.getByRole("button", { name: ko.monitor.save }));
    await waitFor(() => expect(sent("PUT", "/api/monitor-boards/B1")).toHaveLength(1));
    const body = sent("PUT", "/api/monitor-boards/B1")[0].body as {
      config: { display_style: string };
    };
    expect(body.config.display_style).toBe("fill");
  });

  it("resave_keeps_conditions_and_display_style", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () =>
      json(
        board({
          config: {
            font_scale: "large",
            show_latency_stats: true,
            record_limit_kb: 128,
            display_style: "focus",
            blink: "fail",
            panels: [panel({ conditions: [COND_A] })],
          },
        }),
      );
    handlers["PUT /api/monitor-boards/B1"] = (b) =>
      json(board({ config: (b as { config: unknown }).config }));
    renderAt("/monitors/B1");
    await expandAll();
    await screen.findByLabelText(ko.monitor.displayStyle);
    await user.click(screen.getByRole("button", { name: ko.monitor.save }));
    await waitFor(() => expect(sent("PUT", "/api/monitor-boards/B1")).toHaveLength(1));
    const body = sent("PUT", "/api/monitor-boards/B1")[0].body as {
      config: { display_style: string; panels: { conditions: unknown[] }[] };
    };
    expect(body.config.display_style).toBe("focus");
    expect(body.config.panels[0].conditions).toEqual([COND_A]);
  });

  it("interval_is_editable", async () => {
    const user = userEvent.setup();
    handlers["POST /api/monitor-boards"] = () => json(board());
    renderAt("/monitors/new");
    await user.type(await screen.findByLabelText(ko.monitor.boardName), "운영실");
    await user.type(screen.getByLabelText(ko.monitor.panelTitle), "결제");
    await user.selectOptions(await screen.findByLabelText(ko.monitor.scenario), SID);
    const iv = screen.getByLabelText(ko.monitor.interval);
    await user.clear(iv);
    await user.type(iv, "30");
    await user.click(screen.getByRole("button", { name: ko.monitor.save }));
    await waitFor(() => expect(sent("POST", "/api/monitor-boards")).toHaveLength(1));
    const payload = sent("POST", "/api/monitor-boards")[0].body as {
      name: string;
      config: { panels: { interval_seconds: number }[] };
    };
    expect(payload.name).toBe("운영실");
    expect(payload.config.panels[0].interval_seconds).toBe(30);
  });

  it("thresholds_add_remove_max5", async () => {
    const user = userEvent.setup();
    renderAt("/monitors/new");
    const add = await screen.findByRole("button", { name: ko.monitor.addThreshold });
    for (let i = 0; i < 5; i++) await user.click(add);
    expect(screen.getAllByLabelText(MS_LABEL)).toHaveLength(5);
    expect(add).toBeDisabled();
    await user.click(
      screen.getByRole("button", {
        name: `${ko.monitor.thresholds} 1 ${ko.monitor.removeThreshold}`,
      }),
    );
    expect(screen.getAllByLabelText(MS_LABEL)).toHaveLength(4);
    expect(add).toBeEnabled();
  });

  it("advanced_collapsed_with_count_hint", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () =>
      json(
        board({
          config: {
            font_scale: "large",
            show_latency_stats: true,
            record_limit_kb: 128,
            display_style: "border",
            blink: "fail",
            panels: [panel({ timeout_seconds: 9, bar_count: 100 })],
          },
        }),
      );
    renderAt("/monitors/B1");
    await expandAll();
    const toggle = await screen.findByRole("button", { name: new RegExp(ko.monitor.advanced) });
    expect(toggle).toHaveAttribute("aria-expanded", "false");
    expect(screen.getByText(ko.monitor.advancedSet(2))).toBeInTheDocument();
    expect(screen.queryByLabelText(ko.monitor.timeout)).not.toBeInTheDocument();
    await user.click(toggle);
    expect(screen.getByLabelText(ko.monitor.timeout)).toHaveValue(9);
    expect(screen.getByLabelText(ko.monitor.barCount)).toHaveValue(100);
  });

  it("timeout_input_max_is_30", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    renderAt("/monitors/B1");
    await expandAll();
    await user.click(await screen.findByRole("button", { name: new RegExp(ko.monitor.advanced) }));
    expect(screen.getByLabelText(ko.monitor.timeout)).toHaveAttribute("max", "30");
  });

  it("advanced_hint_absent_at_defaults", async () => {
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    renderAt("/monitors/B1");
    await expandAll();
    await screen.findByRole("button", { name: new RegExp(ko.monitor.advanced) });
    expect(screen.queryByText(/개 설정됨/)).not.toBeInTheDocument();
  });

  it("latency_step_options_from_scenario_yaml", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    handlers["PUT /api/monitor-boards/B1"] = (b) =>
      json(board({ config: (b as { config: unknown }).config }));
    renderAt("/monitors/B1");
    await expandAll();
    await user.click(await screen.findByRole("button", { name: new RegExp(ko.monitor.advanced) }));
    const sel = await screen.findByLabelText(ko.monitor.latencySource);
    await waitFor(() =>
      expect(within(sel).getByRole("option", { name: "조회 호출" })).toBeInTheDocument(),
    );
    expect(within(sel).getByRole("option", { name: ko.monitor.latencyTotal })).toBeInTheDocument();
    expect(within(sel).getByRole("option", { name: "로그인 호출" })).toBeInTheDocument();
    await user.selectOptions(sel, "조회 호출");
    await user.click(screen.getByRole("button", { name: ko.monitor.save }));
    await waitFor(() => expect(sent("PUT", "/api/monitor-boards/B1")).toHaveLength(1));
    const p = sent("PUT", "/api/monitor-boards/B1")[0].body as {
      config: { panels: { latency_source: unknown }[] };
    };
    expect(p.config.panels[0].latency_source).toEqual({ kind: "step", step_id: STEP_B });
  });

  it("scenario_required_blocks_save", async () => {
    const user = userEvent.setup();
    renderAt("/monitors/new");
    await user.type(await screen.findByLabelText(ko.monitor.boardName), "운영실");
    await user.click(screen.getByRole("button", { name: ko.monitor.save }));
    expect(await screen.findByText(ko.monitor.scenarioRequired)).toBeInTheDocument();
    expect(sent("POST", "/api/monitor-boards")).toHaveLength(0);
  });

  it("preview_shows_verdict_and_raw_error", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    handlers["POST /api/monitor-boards/preview-check"] = () =>
      json({
        trace: {
          ok: false,
          total_ms: 1350,
          steps: [
            {
              step_id: STEP_A,
              kind: "http",
              loop_index: null,
              branch: null,
              request: null,
              response: {
                status: 503,
                latency_ms: 1350,
                download_ms: null,
                headers: {},
                set_cookies: [],
                body: '{"msg":"down"}',
                body_truncated: false,
              },
              extracted: {},
              unbound_vars: [],
              error: "connection reset by peer",
            },
          ],
          final_vars: {},
          truncated: false,
          error: null,
        },
        result: {
          at_ms: 1,
          verdict: "fail",
          latency_ms: null,
          reason: "HTTP 503",
          detail: null,
          display: [],
        },
      });
    renderAt("/monitors/B1");
    await expandAll();
    await user.click(await screen.findByRole("button", { name: ko.monitor.preview }));
    expect(await screen.findByText("connection reset by peer")).toBeInTheDocument();
    expect(screen.getByText("503")).toBeInTheDocument();
    expect(screen.getByText("1,350 ms")).toBeInTheDocument();
    expect(screen.getByText("로그인 호출")).toBeInTheDocument();
    expect(screen.getByText('msg: "down"')).toBeInTheDocument();
    expect(screen.getByText(ko.monitor.stateFail)).toBeInTheDocument();
    expect(screen.getByText("HTTP 503")).toBeInTheDocument();
  });

  it("preview_with_blank_title_sends_placeholder_title_without_changing_form", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () =>
      json(
        board({
          config: {
            font_scale: "large",
            show_latency_stats: true,
            record_limit_kb: 128,
            display_style: "border",
            blink: "fail",
            panels: [panel({ title: "  " })],
          },
        }),
      );
    handlers["POST /api/monitor-boards/preview-check"] = () =>
      json({
        trace: null,
        result: { at_ms: 1, verdict: "ok", latency_ms: 5, reason: null, detail: null, display: [] },
      });
    renderAt("/monitors/B1");
    await expandAll();
    await user.click(await screen.findByRole("button", { name: ko.monitor.preview }));
    await waitFor(() => expect(sent("POST", "/api/monitor-boards/preview-check")).toHaveLength(1));
    const body = sent("POST", "/api/monitor-boards/preview-check")[0].body as { title: string };
    expect(body.title).toBe(ko.monitor.preview);
    expect(screen.getByLabelText(ko.monitor.panelTitle)).toHaveValue("  ");
  });

  it("preview_without_trace_shows_notice", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    handlers["POST /api/monitor-boards/preview-check"] = () =>
      json({
        trace: null,
        result: {
          at_ms: 1,
          verdict: "fail",
          latency_ms: null,
          reason: "시간 초과(5초)",
          detail: null,
          display: [],
        },
      });
    renderAt("/monitors/B1");
    await expandAll();
    await user.click(await screen.findByRole("button", { name: ko.monitor.preview }));
    expect(await screen.findByText(ko.monitor.previewNoTrace)).toBeInTheDocument();
    expect(screen.getByText("시간 초과(5초)")).toBeInTheDocument();
  });

  it("start_requests_fullscreen_synchronously", async () => {
    const spy = vi.fn(() => Promise.resolve());
    Object.defineProperty(document.documentElement, "requestFullscreen", {
      configurable: true,
      value: spy,
    });
    Object.defineProperty(document, "fullscreenElement", { configurable: true, value: null });
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    handlers["PUT /api/monitor-boards/B1"] = async (b) => {
      await new Promise((r) => setTimeout(r, 20));
      return json(board({ name: (b as { name: string }).name }));
    };
    handlers["POST /api/monitor-boards/B1/start"] = () => json(board({ enabled: true }));
    const user = userEvent.setup();
    renderAt("/monitors/B1");
    await expandAll();
    await user.type(await screen.findByLabelText(ko.monitor.boardName), "2");
    fireEvent.click(screen.getByRole("button", { name: ko.monitor.start }));
    // No await / waitFor: the gesture-bound call must already have happened.
    expect(spy).toHaveBeenCalledTimes(1);
    expect(await screen.findByText("DISPLAY")).toBeInTheDocument();
    expect(sent("PUT", "/api/monitor-boards/B1")).toHaveLength(1);
  });

  it("start_failure_exits_fullscreen_and_shows_error", async () => {
    const exit = vi.fn(() => Promise.resolve());
    Object.defineProperty(document.documentElement, "requestFullscreen", {
      configurable: true,
      value: vi.fn(() => Promise.resolve()),
    });
    Object.defineProperty(document, "fullscreenElement", {
      configurable: true,
      value: document.documentElement,
    });
    Object.defineProperty(document, "exitFullscreen", { configurable: true, value: exit });
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    handlers["POST /api/monitor-boards/B1/start"] = () => json({ error: "시작 실패 사유" }, 400);
    const user = userEvent.setup();
    renderAt("/monitors/B1");
    await expandAll();
    await user.click(await screen.findByRole("button", { name: ko.monitor.start }));
    expect(await screen.findByText("시작 실패 사유")).toBeInTheDocument();
    expect(exit).toHaveBeenCalledTimes(1);
    expect(screen.queryByText("DISPLAY")).not.toBeInTheDocument();
  });

  it("resave_keeps_panel_ids", async () => {
    const user = userEvent.setup();
    const serverId = "01HZZZZZZZZZZZZZZZZZZZZZP9";
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    handlers["PUT /api/monitor-boards/B1"] = (b) => {
      const cfg = (b as { config: { panels: Record<string, unknown>[] } }).config;
      return json(
        board({ config: { ...cfg, panels: cfg.panels.map((p) => ({ ...p, id: serverId })) } }),
      );
    };
    renderAt("/monitors/B1");
    await expandAll();
    const save = await screen.findByRole("button", { name: ko.monitor.save });
    await user.click(save);
    await waitFor(() => expect(sent("PUT", "/api/monitor-boards/B1")).toHaveLength(1));
    await screen.findByText(ko.monitor.saved);
    await user.click(save);
    await waitFor(() => expect(sent("PUT", "/api/monitor-boards/B1")).toHaveLength(2));
    const ids = sent("PUT", "/api/monitor-boards/B1").map(
      (c) => (c.body as { config: { panels: { id: string }[] } }).config.panels[0].id,
    );
    expect(ids[0]).toBe("01HZZZZZZZZZZZZZZZZZZZZZP1");
    expect(ids[1]).toBe(serverId);
  });

  it("new_board_start_creates_then_starts", async () => {
    const user = userEvent.setup();
    handlers["POST /api/monitor-boards"] = () => json(board());
    handlers["POST /api/monitor-boards/B1/start"] = () => json(board({ enabled: true }));
    renderAt("/monitors/new");
    await user.type(await screen.findByLabelText(ko.monitor.boardName), "운영실");
    await user.type(screen.getByLabelText(ko.monitor.panelTitle), "결제");
    await user.selectOptions(await screen.findByLabelText(ko.monitor.scenario), SID);
    await user.click(screen.getByRole("button", { name: ko.monitor.start }));
    expect(await screen.findByText("DISPLAY")).toBeInTheDocument();
    const order = calls.filter((c) => c.method === "POST").map((c) => c.path);
    expect(order).toEqual(["/api/monitor-boards", "/api/monitor-boards/B1/start"]);
  });

  it("server_400_message_shown", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    handlers["PUT /api/monitor-boards/B1"] = () =>
      json({ error: "칸 제목은 1~40자여야 합니다" }, 400);
    renderAt("/monitors/B1");
    await expandAll();
    await user.click(await screen.findByRole("button", { name: ko.monitor.save }));
    expect(await screen.findByText("칸 제목은 1~40자여야 합니다")).toBeInTheDocument();
  });

  it("stop_button_shown_when_enabled", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(board({ enabled: true }));
    handlers["POST /api/monitor-boards/B1/stop"] = () => json(board({ enabled: false }));
    renderAt("/monitors/B1");
    await expandAll();
    await user.click(await screen.findByRole("button", { name: ko.monitor.stop }));
    await waitFor(() => expect(sent("POST", "/api/monitor-boards/B1/stop")).toHaveLength(1));
    await waitFor(() =>
      expect(screen.queryByRole("button", { name: ko.monitor.stop })).not.toBeInTheDocument(),
    );
  });

  it("delete_board_with_confirm", async () => {
    const user = userEvent.setup();
    const confirmSpy = vi.spyOn(window, "confirm");
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    handlers["DELETE /api/monitor-boards/B1"] = () => new Response(null, { status: 204 });
    renderAt("/monitors/B1");
    await expandAll();
    await user.click(await screen.findByRole("button", { name: ko.monitor.deleteBoard }));
    expect(screen.getByText(ko.monitor.deleteConfirm("운영실"))).toBeInTheDocument();
    expect(sent("DELETE", "/api/monitor-boards/B1")).toHaveLength(0);
    await user.click(screen.getByRole("button", { name: ko.monitor.cancel }));
    expect(screen.queryByText(ko.monitor.deleteConfirm("운영실"))).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: ko.monitor.deleteBoard }));
    await user.click(screen.getByRole("button", { name: ko.monitor.deleteConfirmOk }));
    await waitFor(() => expect(sent("DELETE", "/api/monitor-boards/B1")).toHaveLength(1));
    expect(await screen.findByText("LIST")).toBeInTheDocument();
    expect(confirmSpy).not.toHaveBeenCalled();
  });
  it("validation_failure_never_requests_fullscreen", async () => {
    const spy = vi.fn(() => Promise.resolve());
    Object.defineProperty(document.documentElement, "requestFullscreen", {
      configurable: true,
      value: spy,
    });
    const user = userEvent.setup();
    renderAt("/monitors/new");
    await user.type(await screen.findByLabelText(ko.monitor.boardName), "운영실");
    await user.click(screen.getByRole("button", { name: ko.monitor.start }));
    expect(await screen.findByText(ko.monitor.scenarioRequired)).toBeInTheDocument();
    expect(spy).not.toHaveBeenCalled();
    expect(calls.filter((c) => c.method !== "GET")).toHaveLength(0);
  });

  it("invalid_record_limit_blocks_start_and_save_without_fullscreen", async () => {
    const spy = vi.fn(() => Promise.resolve());
    Object.defineProperty(document.documentElement, "requestFullscreen", {
      configurable: true,
      value: spy,
    });
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    handlers["PUT /api/monitor-boards/B1"] = () => json(board());
    handlers["POST /api/monitor-boards/B1/start"] = () => json(board({ enabled: true }));
    const user = userEvent.setup();
    renderAt("/monitors/B1");
    const input = await screen.findByLabelText(ko.monitor.recordLimit);
    for (const bad of ["0", "2000"]) {
      fireEvent.change(input, { target: { value: bad } });
      await user.click(screen.getByRole("button", { name: ko.monitor.start }));
      await user.click(screen.getByRole("button", { name: ko.monitor.save }));
      expect(screen.getByText(ko.monitor.recordLimitRange)).toBeInTheDocument();
      expect(spy).not.toHaveBeenCalled();
      expect(calls.filter((c) => c.method !== "GET")).toHaveLength(0);
      expect(screen.queryByText("DISPLAY")).not.toBeInTheDocument();
    }
  });

  it("server_failure_exits_fullscreen_after_pending_request_settles", async () => {
    let resolveReq!: () => void;
    const req = new Promise<void>((r) => {
      resolveReq = r;
    });
    let fs: Element | null = null;
    const exit = vi.fn(() => Promise.resolve());
    Object.defineProperty(document.documentElement, "requestFullscreen", {
      configurable: true,
      value: vi.fn(() => req),
    });
    Object.defineProperty(document, "fullscreenElement", { configurable: true, get: () => fs });
    Object.defineProperty(document, "exitFullscreen", { configurable: true, value: exit });
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    handlers["POST /api/monitor-boards/B1/start"] = () => json({ error: "빠른 실패" }, 400);
    const user = userEvent.setup();
    renderAt("/monitors/B1");
    await expandAll();
    await user.click(await screen.findByRole("button", { name: ko.monitor.start }));
    expect(await screen.findByText("빠른 실패")).toBeInTheDocument();
    // fullscreenElement is still null here: the exit must wait for the request.
    expect(exit).not.toHaveBeenCalled();
    fs = document.documentElement;
    resolveReq();
    await waitFor(() => expect(exit).toHaveBeenCalledTimes(1));
  });

  it("start_failure_after_create_keeps_board_url_and_error", async () => {
    const user = userEvent.setup();
    handlers["POST /api/monitor-boards"] = () => json(board());
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    handlers["POST /api/monitor-boards/B1/start"] = () => json({ error: "시작 불가" }, 400);
    renderAt("/monitors/new");
    await user.type(await screen.findByLabelText(ko.monitor.boardName), "운영실");
    await user.type(screen.getByLabelText(ko.monitor.panelTitle), "결제");
    await user.selectOptions(await screen.findByLabelText(ko.monitor.scenario), SID);
    await user.click(screen.getByRole("button", { name: ko.monitor.start }));
    expect(await screen.findByText("시작 불가")).toBeInTheDocument();
    expect(screen.getByTestId("loc")).toHaveTextContent("/monitors/B1");
    // A retry must update the created board, not create a duplicate.
    handlers["PUT /api/monitor-boards/B1"] = () => json(board());
    handlers["POST /api/monitor-boards/B1/start"] = () => json(board({ enabled: true }));
    await user.click(screen.getByRole("button", { name: ko.monitor.start }));
    expect(await screen.findByText("DISPLAY")).toBeInTheDocument();
    expect(sent("POST", "/api/monitor-boards")).toHaveLength(1);
  });

  it("start_success_replaces_new_url_before_display", async () => {
    const user = userEvent.setup();
    handlers["POST /api/monitor-boards"] = () => json(board());
    handlers["POST /api/monitor-boards/B1/start"] = () => json(board({ enabled: true }));
    renderAt("/monitors/new");
    await user.type(await screen.findByLabelText(ko.monitor.boardName), "운영실");
    await user.type(screen.getByLabelText(ko.monitor.panelTitle), "결제");
    await user.selectOptions(await screen.findByLabelText(ko.monitor.scenario), SID);
    await user.click(screen.getByRole("button", { name: ko.monitor.start }));
    expect(await screen.findByText("DISPLAY")).toBeInTheDocument();
    expect(screen.getByTestId("loc")).toHaveTextContent("/monitors/B1/display");
  });

  it("missing_board_shows_not_found", async () => {
    handlers["GET /api/monitor-boards/NOPE"] = () => json({ error: "없음" }, 404);
    renderAt("/monitors/NOPE");
    expect(await screen.findByText(ko.monitor.notFound)).toBeInTheDocument();
  });

  it("threshold_rows_have_distinct_accessible_names", async () => {
    const user = userEvent.setup();
    renderAt("/monitors/new");
    const add = await screen.findByRole("button", { name: ko.monitor.addThreshold });
    await user.click(add);
    await user.click(add);
    for (const n of [1, 2]) {
      expect(
        screen.getByLabelText(`${ko.monitor.thresholds} ${n} ${ko.monitor.thresholdMs}`),
      ).toBeInTheDocument();
      expect(
        screen.getByRole("button", {
          name: `${ko.monitor.thresholds} ${n} ${ko.monitor.removeThreshold}`,
        }),
      ).toBeInTheDocument();
    }
  });

  it("delete_button_disabled_while_busy", async () => {
    const user = userEvent.setup();
    let release!: () => void;
    const gate = new Promise<void>((r) => {
      release = r;
    });
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    handlers["PUT /api/monitor-boards/B1"] = async () => {
      await gate;
      return json(board());
    };
    renderAt("/monitors/B1");
    await expandAll();
    const del = await screen.findByRole("button", { name: ko.monitor.deleteBoard });
    await user.click(screen.getByRole("button", { name: ko.monitor.save }));
    await waitFor(() => expect(del).toBeDisabled());
    release();
    await waitFor(() => expect(del).toBeEnabled());
  });

  it("conditions_section_collapsed_with_count_when_none_open", async () => {
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    renderAt("/monitors/B1");
    await expandAll();
    const toggle = await screen.findByRole("button", { name: new RegExp(ko.monitor.conditions) });
    expect(toggle).toHaveAttribute("aria-expanded", "false");
    expect(screen.queryByText(ko.monitor.conditionsIntro)).not.toBeInTheDocument();
    expect(screen.queryByText(/개 설정됨/)).not.toBeInTheDocument();
  });

  it("conditions_section_auto_open_when_present", async () => {
    handlers["GET /api/monitor-boards/B1"] = () => json(withConds([COND_A, COND_B]));
    renderAt("/monitors/B1");
    await expandAll();
    expect(await screen.findByText(SUMMARY_A)).toBeInTheDocument();
    expect(screen.getByText(SUMMARY_B)).toBeInTheDocument();
    expect(screen.getByText(ko.monitor.conditionsIntro)).toBeInTheDocument();
  });

  it("conditions_section_collapsed_hint", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(withConds([COND_A, COND_B]));
    renderAt("/monitors/B1");
    await expandAll();
    await screen.findByText(SUMMARY_A);
    await user.click(screen.getByRole("button", { name: new RegExp(ko.monitor.conditions) }));
    expect(screen.queryByText(SUMMARY_A)).not.toBeInTheDocument();
    expect(screen.getByText(ko.monitor.advancedSet(2))).toBeInTheDocument();
  });

  it("conditions_empty_message_when_opened_with_none", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    renderAt("/monitors/B1");
    await expandAll();
    await user.click(
      await screen.findByRole("button", { name: new RegExp(ko.monitor.conditions) }),
    );
    expect(screen.getByText(ko.monitor.conditionsEmpty)).toBeInTheDocument();
  });

  it("condition_row_edit_changes_op_and_clears_value", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(withConds([COND_A, COND_B]));
    handlers["PUT /api/monitor-boards/B1"] = () => json(withConds([COND_A, COND_B]));
    renderAt("/monitors/B1");
    await expandAll();
    await screen.findByText(SUMMARY_A);
    await user.click(screen.getByRole("button", { name: ko.monitor.condEdit(1) }));
    expect(screen.getByLabelText(ko.monitor.condValue)).toHaveValue("0000");
    await user.selectOptions(screen.getByLabelText(ko.monitor.condOp), "exists");
    expect(screen.getByLabelText(ko.monitor.condValue)).toBeDisabled();
    expect(screen.queryByLabelText(ko.monitor.condIgnoreCase)).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: ko.monitor.condSaveAria(1) }));
    expect(screen.getByText("resultCode 키 있음 · 로그인 호출")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: ko.monitor.save }));
    await waitFor(() => expect(sent("PUT", "/api/monitor-boards/B1")).toHaveLength(1));
    const conds = putConds();
    expect(conds[0]).toMatchObject({ op: "exists", value: "", ignore_case: false, trim: false });
    expect(conds[1]).toEqual(COND_B);
  });

  it("condition_row_edit_blocks_invalid_and_cancel_keeps", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(withConds([COND_B]));
    renderAt("/monitors/B1");
    await expandAll();
    await screen.findByText(SUMMARY_B);
    await user.click(screen.getByRole("button", { name: ko.monitor.condEdit(1) }));
    await user.selectOptions(screen.getByLabelText(ko.monitor.condOp), "gt");
    const v = screen.getByLabelText(ko.monitor.condValue);
    await user.clear(v);
    await user.type(v, "abc");
    expect(screen.getByText(ko.monitor.condErrNumber)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: ko.monitor.condSaveAria(1) })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: ko.monitor.condCancel }));
    expect(screen.getByText(SUMMARY_B)).toBeInTheDocument();
  });

  it("condition_row_delete", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(withConds([COND_A, COND_B]));
    handlers["PUT /api/monitor-boards/B1"] = () => json(withConds([COND_B]));
    renderAt("/monitors/B1");
    await expandAll();
    await screen.findByText(SUMMARY_A);
    await user.click(screen.getByRole("button", { name: ko.monitor.condRemove(1) }));
    expect(screen.queryByText(SUMMARY_A)).not.toBeInTheDocument();
    expect(screen.getByText(SUMMARY_B)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: ko.monitor.save }));
    await waitFor(() => expect(sent("PUT", "/api/monitor-boards/B1")).toHaveLength(1));
    expect(putConds()).toEqual([COND_B]);
  });

  it("condition_row_does_not_accept_loop_id_as_step", async () => {
    handlers["GET /api/scenarios"] = () =>
      json({
        scenarios: [
          {
            id: SID,
            name: "점검",
            yaml: LOOP_YAML,
            version: 1,
            created_at: 1,
            updated_at: 1,
            group: null,
          },
        ],
      });
    handlers["GET /api/monitor-boards/B1"] = () =>
      json(withConds([{ ...COND_B, step_id: LOOP_ID }]));
    renderAt("/monitors/B1");
    await expandAll();
    expect(await screen.findByText(ko.monitor.condStepGone)).toBeInTheDocument();
    expect(screen.getByText(new RegExp(`상태코드 = 200 · ${LOOP_ID}`))).toBeInTheDocument();
  });

  it("condition_row_marks_missing_step", async () => {
    const GONE = "01HZZZZZZZZZZZZZZZZZZZZZG1";
    handlers["GET /api/monitor-boards/B1"] = () => json(withConds([{ ...COND_B, step_id: GONE }]));
    handlers["PUT /api/monitor-boards/B1"] = () => json(board());
    const user = userEvent.setup();
    renderAt("/monitors/B1");
    await expandAll();
    expect(await screen.findByText(ko.monitor.condStepGone)).toBeInTheDocument();
    expect(screen.getByText(new RegExp(`상태코드 = 200 · ${GONE}`))).toBeInTheDocument();
    expect(screen.getByRole("button", { name: ko.monitor.save })).toBeEnabled();
    await user.click(screen.getByRole("button", { name: ko.monitor.save }));
    await waitFor(() => expect(sent("PUT", "/api/monitor-boards/B1")).toHaveLength(1));
  });

  it("resave_keeps_conditions", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(withConds([COND_A, COND_B]));
    handlers["PUT /api/monitor-boards/B1"] = () => json(withConds([COND_A, COND_B]));
    renderAt("/monitors/B1");
    await expandAll();
    await screen.findByText(SUMMARY_A);
    await user.click(screen.getByRole("button", { name: ko.monitor.save }));
    await waitFor(() => expect(sent("PUT", "/api/monitor-boards/B1")).toHaveLength(1));
    expect(putConds()).toEqual([COND_A, COND_B]);
  });
});

const SETUP_ID = "01HZZZZZZZZZZZZZZZZZZZZZS1";
const SETUP_YAML = `version: 1
name: 점검
setup:
  steps:
    - id: ${SETUP_ID}
      name: 준비 요청
      type: http
      request:
        method: POST
        url: http://x/auth
${YAML.slice(YAML.indexOf("steps:"))}`;
const withSetupScenario = () => {
  handlers["GET /api/scenarios"] = () =>
    json({ scenarios: [{ ...scenarios.scenarios[0], yaml: SETUP_YAML }] });
};

describe("MonitorEditPage 준비 스텝", () => {
  it("응답 시간 기준 스텝 선택지에 준비 스텝이 없다", async () => {
    const user = userEvent.setup();
    withSetupScenario();
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    renderAt("/monitors/B1");
    await expandAll();
    await user.click(await screen.findByRole("button", { name: new RegExp(ko.monitor.advanced) }));
    const sel = await screen.findByLabelText(ko.monitor.latencySource);
    await waitFor(() =>
      expect(within(sel).getByRole("option", { name: "조회 호출" })).toBeInTheDocument(),
    );
    expect(within(sel).queryByRole("option", { name: "준비 요청" })).not.toBeInTheDocument();
  });

  it("준비 스텝을 기준으로 걸어 둔 칸은 그 값이 이름으로 남는다", async () => {
    const user = userEvent.setup();
    withSetupScenario();
    handlers["GET /api/monitor-boards/B1"] = () =>
      json(
        board({
          config: {
            ...board().config,
            panels: [panel({ latency_source: { kind: "step", step_id: SETUP_ID } })],
          },
        }),
      );
    renderAt("/monitors/B1");
    await expandAll();
    await user.click(await screen.findByRole("button", { name: new RegExp(ko.monitor.advanced) }));
    const sel = (await screen.findByLabelText(ko.monitor.latencySource)) as HTMLSelectElement;
    await waitFor(() => expect(sel.value).toBe(`step:${SETUP_ID}`));
    const chosen = sel.selectedOptions[0];
    expect(chosen.textContent).toContain("준비 요청");
    expect(chosen.textContent).not.toContain(SETUP_ID);
  });

  it("준비 스텝을 가리키는 조건·표시 항목은 「스텝 없음」 경고가 없다", async () => {
    withSetupScenario();
    const GONE = "01HZZZZZZZZZZZZZZZZZZZZZG1";
    handlers["GET /api/monitor-boards/B1"] = () =>
      json(
        board({
          config: {
            ...board().config,
            panels: [
              panel({
                conditions: [{ ...COND_B, step_id: SETUP_ID }],
                display_items: [{ step_id: SETUP_ID, source: "status", path: "" }],
              }),
            ],
          },
        }),
      );
    const { unmount } = renderAt("/monitors/B1");
    await expandAll();
    await screen.findByText(/상태코드 = 200 · 준비 요청/);
    expect(screen.getAllByText(/ · 준비 요청$/)).toHaveLength(2);
    expect(screen.queryByText(ko.monitor.condStepGone)).not.toBeInTheDocument();
    unmount();
    handlers["GET /api/monitor-boards/B1"] = () => json(withConds([{ ...COND_B, step_id: GONE }]));
    renderAt("/monitors/B1");
    await expandAll();
    expect(await screen.findByText(ko.monitor.condStepGone)).toBeInTheDocument();
  });

  it("준비 스텝을 가리키는 조건·표시 항목 줄에 「준비」 표지가 붙고 본 스텝 줄엔 없다", async () => {
    withSetupScenario();
    handlers["GET /api/monitor-boards/B1"] = () =>
      json(
        board({
          config: {
            ...board().config,
            panels: [
              panel({
                conditions: [{ ...COND_B, step_id: SETUP_ID }, COND_B],
                display_items: [
                  { step_id: SETUP_ID, source: "status", path: "" },
                  { step_id: STEP_B, source: "status", path: "" },
                ],
              }),
            ],
          },
        }),
      );
    renderAt("/monitors/B1");
    await expandAll();
    const setupCond = (await screen.findByText(/상태코드 = 200 · 준비 요청$/)).closest("li")!;
    expect(within(setupCond).getByText("준비")).toBeInTheDocument();
    const mainCond = screen.getByText(/상태코드 = 200 · 조회 호출$/).closest("li")!;
    expect(within(mainCond).queryByText("준비")).not.toBeInTheDocument();
    const dispRows = screen
      .getAllByText(/ · (준비 요청|조회 호출)$/)
      .map((el) => el.closest("li")!)
      .filter((li) => !li.textContent!.includes("상태코드 ="));
    expect(dispRows).toHaveLength(2);
    const setupDisp = dispRows.find((li) => li.textContent!.includes("준비 요청"))!;
    const mainDisp = dispRows.find((li) => li.textContent!.includes("조회 호출"))!;
    expect(within(setupDisp).getByText("준비")).toBeInTheDocument();
    expect(within(mainDisp).queryByText("준비")).not.toBeInTheDocument();
  });
});

const PREVIEW_URL = "/api/monitor-boards/preview-check";
function previewWith(
  resp: { status?: number; headers?: Record<string, string>; body: string; truncated?: boolean },
  result: Record<string, unknown> = {},
) {
  handlers["POST " + PREVIEW_URL] = () =>
    json({
      trace: {
        ok: true,
        total_ms: 10,
        steps: [
          {
            step_id: STEP_A,
            kind: "http",
            loop_index: null,
            branch: null,
            request: null,
            response: {
              status: resp.status ?? 200,
              latency_ms: 10,
              download_ms: null,
              headers: resp.headers ?? {},
              set_cookies: [],
              body: resp.body,
              body_truncated: resp.truncated ?? false,
            },
            extracted: {},
            unbound_vars: [],
            error: null,
          },
        ],
        final_vars: {},
        truncated: false,
        error: null,
      },
      result: {
        at_ms: 1,
        verdict: "ok",
        latency_ms: 10,
        reason: null,
        detail: null,
        display: [],
        ...result,
      },
    });
}
async function runPreviewUi(user: ReturnType<typeof userEvent.setup>) {
  await user.click(await screen.findByRole("button", { name: ko.monitor.preview }));
}
const addBtn = (target: string) =>
  screen.findByRole("button", { name: ko.monitor.condAddAria(target) });
const confirmedConds = (n: number) =>
  (sent("POST", PREVIEW_URL)[n].body as { conditions: unknown[] }).conditions;

const P1 = "01HZZZZZZZZZZZZZZZZZZZZZP1";
const P2 = "01HZZZZZZZZZZZZZZZZZZZZZP2";
const P3 = "01HZZZZZZZZZZZZZZZZZZZZZP3";
const threePanels = (over: Record<string, Record<string, unknown>> = {}) =>
  board({
    config: {
      font_scale: "large",
      show_latency_stats: true,
      record_limit_kb: 128,
      display_style: "border",
      blink: "fail",
      panels: [
        panel({ id: P1, title: "하나", ...over[P1] }),
        panel({ id: P2, title: "둘", ...over[P2] }),
        panel({ id: P3, title: "셋", ...over[P3] }),
      ],
    },
  });
const toggleOf = (n: number) =>
  screen.getByRole("button", { name: new RegExp(`^[▸▾] 칸 ${n}\\b`) });
const regionOf = (n: number) => screen.getByRole("region", { name: `칸 ${n}` });

describe("MonitorEditPage panel errors", () => {
  it("server_panel_error_expands_and_marks_panel", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(threePanels());
    handlers["PUT /api/monitor-boards/B1"] = () => json({ error: "칸 3: X" }, 400);
    renderAt("/monitors/B1");
    await screen.findByRole("button", { name: ko.monitor.save });
    await waitFor(() => expect(toggleOf(3)).toHaveAttribute("aria-expanded", "false"));
    await user.click(screen.getByRole("button", { name: ko.monitor.save }));
    await waitFor(() => expect(toggleOf(3)).toHaveAttribute("aria-expanded", "true"));
    expect(toggleOf(1)).toHaveAttribute("aria-expanded", "false");
    expect(within(regionOf(3)).getByText("⚠ X")).toBeInTheDocument();
    expect(screen.getByRole("alert")).toHaveTextContent("칸 3: X");
  });

  it("missing_scenario_marks_every_such_panel", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () =>
      json(threePanels({ [P1]: { scenario_id: "" }, [P3]: { scenario_id: "" } }));
    renderAt("/monitors/B1");
    await screen.findByRole("button", { name: ko.monitor.save });
    await user.click(screen.getByRole("button", { name: ko.monitor.save }));
    await waitFor(() => expect(toggleOf(1)).toHaveAttribute("aria-expanded", "true"));
    expect(toggleOf(3)).toHaveAttribute("aria-expanded", "true");
    expect(toggleOf(2)).toHaveAttribute("aria-expanded", "false");
    const msg = `⚠ ${ko.monitor.scenarioRequired}`;
    expect(within(regionOf(1)).getByText(msg)).toBeInTheDocument();
    expect(within(regionOf(3)).getByText(msg)).toBeInTheDocument();
    expect(sent("PUT", "/api/monitor-boards/B1")).toHaveLength(0);
  });

  it("editing_panel_clears_only_its_error", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () =>
      json(threePanels({ [P1]: { scenario_id: "" }, [P3]: { scenario_id: "" } }));
    renderAt("/monitors/B1");
    await screen.findByRole("button", { name: ko.monitor.save });
    await user.click(screen.getByRole("button", { name: ko.monitor.save }));
    const msg = `⚠ ${ko.monitor.scenarioRequired}`;
    await waitFor(() => expect(within(regionOf(1)).getByText(msg)).toBeInTheDocument());
    await user.type(within(regionOf(1)).getByLabelText(ko.monitor.panelTitle), "x");
    expect(within(regionOf(1)).queryByText(msg)).not.toBeInTheDocument();
    expect(within(regionOf(3)).getByText(msg)).toBeInTheDocument();
  });

  it("start_failure_error_survives_remount", async () => {
    const user = userEvent.setup();
    handlers["POST /api/monitor-boards"] = () => json(board());
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    handlers["POST /api/monitor-boards/B1/start"] = () => json({ error: "칸 1: X" }, 400);
    renderAt("/monitors/new");
    await user.type(await screen.findByLabelText(ko.monitor.boardName), "운영실");
    await user.selectOptions(await screen.findByLabelText(ko.monitor.scenario), SID);
    await user.click(screen.getByRole("button", { name: ko.monitor.start }));
    await waitFor(() => expect(screen.getByTestId("loc")).toHaveTextContent("/monitors/B1"));
    await waitFor(() => expect(within(regionOf(1)).getByText("⚠ X")).toBeInTheDocument());
    expect(toggleOf(1)).toHaveAttribute("aria-expanded", "true");
  });
});

describe("MonitorEditPage preview conditions", () => {
  beforeEach(() => {
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
  });

  it("preview_tree_click_creates_eq_condition", async () => {
    const user = userEvent.setup();
    previewWith({ body: '{"resultCode":"0000"}' });
    renderAt("/monitors/B1");
    await expandAll();
    await runPreviewUi(user);
    await user.click(await addBtn("resultCode"));
    await user.click(screen.getByRole("button", { name: ko.monitor.condChooseCondition }));
    expect(screen.getByLabelText(ko.monitor.condOp)).toHaveValue("eq");
    expect(screen.getByLabelText(ko.monitor.condValue)).toHaveValue("0000");
    expect(screen.getByLabelText(ko.monitor.condIgnoreCase)).not.toBeChecked();
    expect(screen.getByLabelText(ko.monitor.condTrim)).not.toBeChecked();
    await user.click(screen.getByRole("button", { name: ko.monitor.condConfirm }));
    expect(screen.getByText("resultCode = 0000 · 로그인 호출")).toBeInTheDocument();
    expect(screen.getByText(ko.monitor.conditionsIntro)).toBeInTheDocument();
  });

  it("preview_long_string_defaults_not_empty_with_hint", async () => {
    const user = userEvent.setup();
    previewWith({ body: JSON.stringify({ trace_id: "x".repeat(41) }) });
    renderAt("/monitors/B1");
    await expandAll();
    await runPreviewUi(user);
    await user.click(await addBtn("trace_id"));
    await user.click(screen.getByRole("button", { name: ko.monitor.condChooseCondition }));
    expect(screen.getByLabelText(ko.monitor.condOp)).toHaveValue("not_empty");
    expect(screen.getByLabelText(ko.monitor.condValue)).toBeDisabled();
    expect(screen.getByText(ko.monitor.condVolatileHint)).toBeInTheDocument();
  });

  it("preview_null_defaults_exists", async () => {
    const user = userEvent.setup();
    previewWith({ body: '{"err":null}' });
    renderAt("/monitors/B1");
    await expandAll();
    await runPreviewUi(user);
    await user.click(await addBtn("err"));
    await user.click(screen.getByRole("button", { name: ko.monitor.condChooseCondition }));
    expect(screen.getByLabelText(ko.monitor.condOp)).toHaveValue("exists");
  });

  it("preview_status_click_eq_200", async () => {
    const user = userEvent.setup();
    previewWith({ body: "" });
    renderAt("/monitors/B1");
    await expandAll();
    await runPreviewUi(user);
    await user.click(await addBtn(ko.monitor.condTargetStatus));
    await user.click(screen.getByRole("button", { name: ko.monitor.condChooseCondition }));
    expect(screen.getByLabelText(ko.monitor.condOp)).toHaveValue("eq");
    expect(screen.getByLabelText(ko.monitor.condValue)).toHaveValue("200");
    await user.click(screen.getByRole("button", { name: ko.monitor.condConfirm }));
    expect(screen.getByText("상태코드 = 200 · 로그인 호출")).toBeInTheDocument();
  });

  it("preview_header_click", async () => {
    const user = userEvent.setup();
    previewWith({ body: "", headers: { "x-trace": "abc" } });
    renderAt("/monitors/B1");
    await expandAll();
    await runPreviewUi(user);
    expect(await screen.findByText(ko.monitor.previewHeaders)).toBeInTheDocument();
    await user.click(await addBtn("헤더 x-trace"));
    await user.click(screen.getByRole("button", { name: ko.monitor.condChooseCondition }));
    await user.click(screen.getByRole("button", { name: ko.monitor.condConfirm }));
    expect(screen.getByText("헤더 x-trace = abc · 로그인 호출")).toBeInTheDocument();
  });

  it("preview_non_json_body_offers_body_text_contains", async () => {
    const user = userEvent.setup();
    previewWith({ body: "pong" });
    renderAt("/monitors/B1");
    await expandAll();
    await runPreviewUi(user);
    await user.click(await screen.findByRole("button", { name: ko.monitor.condAddBodyText }));
    const add = screen.getByRole("button", { name: ko.monitor.condConfirm });
    expect(add).toBeDisabled();
    await user.type(screen.getByLabelText(ko.monitor.condValue), "OK");
    expect(add).toBeEnabled();
  });

  it("preview_gt_non_number_disables_add", async () => {
    const user = userEvent.setup();
    previewWith({ body: '{"n":5}' });
    renderAt("/monitors/B1");
    await expandAll();
    await runPreviewUi(user);
    await user.click(await addBtn("n"));
    await user.click(screen.getByRole("button", { name: ko.monitor.condChooseCondition }));
    await user.selectOptions(screen.getByLabelText(ko.monitor.condOp), "gt");
    const v = screen.getByLabelText(ko.monitor.condValue);
    await user.clear(v);
    await user.type(v, "abc");
    expect(screen.getByRole("button", { name: ko.monitor.condConfirm })).toBeDisabled();
    expect(screen.getByText(ko.monitor.condErrNumber)).toBeInTheDocument();
  });

  it("preview_verdict_shows_detail", async () => {
    const user = userEvent.setup();
    previewWith(
      { body: "{}" },
      { verdict: "fail", reason: "E1023", detail: "resultCode = 0000", display: [] },
    );
    renderAt("/monitors/B1");
    await expandAll();
    await runPreviewUi(user);
    expect(await screen.findByText("E1023")).toBeInTheDocument();
    expect(screen.getByText("resultCode = 0000")).toBeInTheDocument();
  });

  it("preview_add_blocked_at_10_conditions", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(withConds(Array(10).fill(COND_B)));
    previewWith({ body: '{"a":1}' });
    renderAt("/monitors/B1");
    await expandAll();
    await runPreviewUi(user);
    await user.click(await addBtn("a"));
    await user.click(screen.getByRole("button", { name: ko.monitor.condChooseCondition }));
    expect(screen.getByRole("button", { name: ko.monitor.condConfirm })).toBeDisabled();
    expect(screen.getByText(ko.monitor.condMax)).toBeInTheDocument();
  });

  it("preview_cleared_when_scenario_changes", async () => {
    const user = userEvent.setup();
    const SID2 = "01HZZZZZZZZZZZZZZZZZZZZZZ2";
    handlers["GET /api/scenarios"] = () =>
      json({
        scenarios: [
          ...scenarios.scenarios,
          {
            id: SID2,
            name: "다른 점검",
            yaml: YAML,
            version: 1,
            created_at: 1,
            updated_at: 1,
            group: null,
          },
        ],
      });
    previewWith({ body: "" });
    renderAt("/monitors/B1");
    await expandAll();
    await runPreviewUi(user);
    expect(await addBtn(ko.monitor.condTargetStatus)).toBeInTheDocument();
    await user.click(await addBtn(ko.monitor.condTargetStatus));
    await user.click(screen.getByRole("button", { name: ko.monitor.condChooseCondition }));
    await user.selectOptions(screen.getByLabelText(ko.monitor.scenario), SID2);
    expect(
      screen.queryByRole("button", { name: ko.monitor.condAddAria(ko.monitor.condTargetStatus) }),
    ).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: ko.monitor.condConfirm })).not.toBeInTheDocument();
  });

  it("in_flight_preview_dropped_when_scenario_changes", async () => {
    const user = userEvent.setup();
    const SID2 = "01HZZZZZZZZZZZZZZZZZZZZZZ2";
    handlers["GET /api/scenarios"] = () =>
      json({
        scenarios: [
          ...scenarios.scenarios,
          {
            id: SID2,
            name: "다른 점검",
            yaml: YAML,
            version: 1,
            created_at: 1,
            updated_at: 1,
            group: null,
          },
        ],
      });
    previewWith({ body: "" });
    const respond = handlers["POST " + PREVIEW_URL];
    let release: () => void = () => {};
    const gate = new Promise<void>((r) => (release = r));
    handlers["POST " + PREVIEW_URL] = async (b) => {
      await gate;
      return respond(b);
    };
    renderAt("/monitors/B1");
    await expandAll();
    await screen.findByRole("option", { name: "다른 점검" });
    await runPreviewUi(user);
    await waitFor(() => expect(sent("POST", PREVIEW_URL)).toHaveLength(1));
    await user.selectOptions(screen.getByLabelText(ko.monitor.scenario), SID2);
    release();
    await waitFor(() =>
      expect(screen.getByRole("button", { name: ko.monitor.preview })).toBeEnabled(),
    );
    expect(
      screen.queryByRole("button", { name: ko.monitor.condAddAria(ko.monitor.condTargetStatus) }),
    ).not.toBeInTheDocument();
  });

  it("preview_cleared_when_environment_changes", async () => {
    const user = userEvent.setup();
    previewWith({ body: "" });
    renderAt("/monitors/B1");
    await expandAll();
    await runPreviewUi(user);
    expect(await addBtn(ko.monitor.condTargetStatus)).toBeInTheDocument();
    await screen.findByRole("option", { name: "staging" });
    await user.selectOptions(screen.getByLabelText(ko.monitor.environment), "E1");
    expect(
      screen.queryByRole("button", { name: ko.monitor.condAddAria(ko.monitor.condTargetStatus) }),
    ).not.toBeInTheDocument();
  });

  it("preview_rerun_sends_conditions", async () => {
    const user = userEvent.setup();
    previewWith({ body: '{"resultCode":"0000"}' });
    renderAt("/monitors/B1");
    await expandAll();
    await runPreviewUi(user);
    await user.click(await addBtn("resultCode"));
    await user.click(screen.getByRole("button", { name: ko.monitor.condChooseCondition }));
    // Unfinished confirm row: a re-run must not send anything from it.
    await runPreviewUi(user);
    await waitFor(() => expect(sent("POST", PREVIEW_URL)).toHaveLength(2));
    expect(confirmedConds(1)).toHaveLength(0);
    await user.click(await addBtn("resultCode"));
    await user.click(screen.getByRole("button", { name: ko.monitor.condChooseCondition }));
    await user.click(screen.getByRole("button", { name: ko.monitor.condConfirm }));
    await runPreviewUi(user);
    await waitFor(() => expect(sent("POST", PREVIEW_URL)).toHaveLength(3));
    expect(confirmedConds(2)).toHaveLength(1);
  });
});

const DISP_STATUS = { step_id: STEP_A, source: "status", path: "" };
const DISP_BODY = { step_id: STEP_B, source: "body", path: "$.code" };
const withDisplay = (items: unknown[]) =>
  board({
    config: {
      font_scale: "large",
      show_latency_stats: true,
      record_limit_kb: 128,
      display_style: "border",
      blink: "fail",
      panels: [panel({ display_items: items })],
    },
  });
const putDisplay = () =>
  (
    sent("PUT", "/api/monitor-boards/B1")[0].body as {
      config: { panels: { display_items: Record<string, unknown>[] }[] };
    }
  ).config.panels[0].display_items;
const displayToggle = () =>
  screen.findByRole("button", { name: new RegExp(`^[▸▾] ${ko.monitor.displayTitle}$`) });
const ROW0_STATUS = `${ko.monitor.displayRank[0]} 상태코드 · 로그인 호출`;
const ROW0_BODY = `${ko.monitor.displayRank[0]} code · 조회 호출`;

describe("MonitorEditPage display items", () => {
  it("display_section_collapsed_when_empty_and_expands_with_empty_hint", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    renderAt("/monitors/B1");
    await expandAll();
    const toggle = await displayToggle();
    expect(toggle).toHaveAttribute("aria-expanded", "false");
    expect(screen.queryByText(ko.monitor.displayIntro)).not.toBeInTheDocument();
    await user.click(toggle);
    expect(screen.getByText(ko.monitor.displayIntro)).toBeInTheDocument();
    expect(screen.getByText(ko.monitor.displayEmpty)).toBeInTheDocument();
  });

  it("display_section_open_with_ranks_and_collapsed_hint", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(withDisplay([DISP_STATUS, DISP_BODY]));
    renderAt("/monitors/B1");
    await expandAll();
    const toggle = await displayToggle();
    expect(toggle).toHaveAttribute("aria-expanded", "true");
    expect(await screen.findByText(ROW0_STATUS)).toBeInTheDocument();
    expect(screen.getByText(`${ko.monitor.displayRank[1]} code · 조회 호출`)).toBeInTheDocument();
    await user.click(toggle);
    expect(screen.queryByText(ko.monitor.displayIntro)).not.toBeInTheDocument();
    expect(screen.getByText(ko.monitor.advancedSet(2))).toBeInTheDocument();
  });

  it("preview_display_choice_adds_item_and_opens_section", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    handlers["PUT /api/monitor-boards/B1"] = () => json(board());
    previewWith({ body: '{"code":1}' });
    renderAt("/monitors/B1");
    await expandAll();
    expect(await displayToggle()).toHaveAttribute("aria-expanded", "false");
    await runPreviewUi(user);
    await user.click(await addBtn("code"));
    await user.click(screen.getByRole("button", { name: ko.monitor.condChooseDisplay }));
    expect(await displayToggle()).toHaveAttribute("aria-expanded", "true");
    expect(screen.getByText(`${ko.monitor.displayRank[0]} code · 로그인 호출`)).toBeInTheDocument();
    expect(screen.queryByText(ko.monitor.displayEmpty)).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: ko.monitor.save }));
    await waitFor(() => expect(sent("PUT", "/api/monitor-boards/B1")).toHaveLength(1));
    expect(putDisplay()).toEqual([{ step_id: STEP_A, source: "body", path: "$.code" }]);
  });

  it("preview_rerun_sends_display_items", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(withDisplay([DISP_STATUS]));
    previewWith({ body: "" });
    renderAt("/monitors/B1");
    await expandAll();
    await runPreviewUi(user);
    await waitFor(() => expect(sent("POST", PREVIEW_URL)).toHaveLength(1));
    const sentBody = sent("POST", PREVIEW_URL)[0].body as { display_items: unknown[] };
    expect(sentBody.display_items).toEqual([DISP_STATUS]);
  });

  it("display_swap_reverses_order_in_saved_body", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(withDisplay([DISP_STATUS, DISP_BODY]));
    handlers["PUT /api/monitor-boards/B1"] = () => json(withDisplay([DISP_BODY, DISP_STATUS]));
    renderAt("/monitors/B1");
    await expandAll();
    await screen.findByText(ROW0_STATUS);
    await user.click(screen.getByRole("button", { name: ko.monitor.displaySwap }));
    expect(screen.getByText(ROW0_BODY)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: ko.monitor.save }));
    await waitFor(() => expect(sent("PUT", "/api/monitor-boards/B1")).toHaveLength(1));
    expect(putDisplay()).toEqual([DISP_BODY, DISP_STATUS]);
  });

  it("display_swap_button_only_with_two_items", async () => {
    handlers["GET /api/monitor-boards/B1"] = () => json(withDisplay([DISP_STATUS]));
    renderAt("/monitors/B1");
    await expandAll();
    await screen.findByText(ROW0_STATUS);
    expect(screen.queryByRole("button", { name: ko.monitor.displaySwap })).not.toBeInTheDocument();
  });

  it("display_item_delete", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(withDisplay([DISP_STATUS, DISP_BODY]));
    handlers["PUT /api/monitor-boards/B1"] = () => json(withDisplay([DISP_BODY]));
    renderAt("/monitors/B1");
    await expandAll();
    await screen.findByText(ROW0_STATUS);
    await user.click(screen.getByRole("button", { name: ko.monitor.displayRemove(1) }));
    expect(screen.getByText(ROW0_BODY)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: ko.monitor.save }));
    await waitFor(() => expect(sent("PUT", "/api/monitor-boards/B1")).toHaveLength(1));
    expect(putDisplay()).toEqual([DISP_BODY]);
  });

  it("display_item_marks_missing_step", async () => {
    const GONE = "01HZZZZZZZZZZZZZZZZZZZZZG1";
    handlers["GET /api/monitor-boards/B1"] = () =>
      json(withDisplay([{ ...DISP_BODY, step_id: GONE }]));
    renderAt("/monitors/B1");
    await expandAll();
    expect(await screen.findByText(ko.monitor.condStepGone)).toBeInTheDocument();
    expect(screen.getByText(new RegExp(`code · ${GONE}`))).toBeInTheDocument();
  });

  it("condition_list_heading_says_and", async () => {
    handlers["GET /api/monitor-boards/B1"] = () => json(withConds([COND_A]));
    renderAt("/monitors/B1");
    await expandAll();
    expect(await screen.findByText(/^아래 조건을 모두 만족하면 정상 \(AND\)/)).toBeInTheDocument();
  });

  it("existing_board_opens_all_collapsed", async () => {
    handlers["GET /api/monitor-boards/B1"] = () =>
      json(
        board({
          config: {
            ...board().config,
            panels: [panel(), panel({ id: "01HZZZZZZZZZZZZZZZZZZZZZP2", title: "조회" })],
          },
        }),
      );
    renderAt("/monitors/B1");
    await screen.findByRole("button", { name: ko.monitor.expandAll });
    expect(toggles()).toHaveLength(2);
    for (const t of toggles()) expect(t).toHaveAttribute("aria-expanded", "false");
    expect(screen.queryByRole("textbox", { name: ko.monitor.panelTitle })).not.toBeInTheDocument();
  });

  it("collapsed_header_shows_summary", async () => {
    handlers["GET /api/monitor-boards/B1"] = () =>
      json(
        board({
          config: {
            ...board().config,
            panels: [
              panel(),
              panel({ id: "01HZZZZZZZZZZZZZZZZZZZZZP2", title: "" }),
              panel({ id: "01HZZZZZZZZZZZZZZZZZZZZZP3", title: "고아", scenario_id: "" }),
            ],
          },
        }),
      );
    renderAt("/monitors/B1");
    await screen.findByRole("button", { name: ko.monitor.expandAll });
    const t = toggles();
    expect(t[0]).toHaveTextContent("칸 1");
    expect(t[0]).toHaveTextContent("결제");
    await waitFor(() => expect(t[0]).toHaveTextContent("점검 · 10초 · 조건 0 · 표시 0"));
    expect(t[1]).toHaveTextContent("(제목 없음)");
    expect(t[2]).toHaveTextContent("시나리오 — · 10초 · 조건 0 · 표시 0");
  });

  it("new_board_opens_default_panel_expanded", async () => {
    renderAt("/monitors/new");
    await screen.findByLabelText(ko.monitor.boardName);
    expect(toggles()).toHaveLength(1);
    expect(toggles()[0]).toHaveAttribute("aria-expanded", "true");
    expect(screen.getByRole("textbox", { name: ko.monitor.panelTitle })).toBeInTheDocument();
  });

  it("added_panel_is_expanded", async () => {
    const user = userEvent.setup();
    renderAt("/monitors/new");
    await screen.findByLabelText(ko.monitor.boardName);
    await user.click(screen.getByRole("button", { name: ko.monitor.collapseAll }));
    expect(toggles()[0]).toHaveAttribute("aria-expanded", "false");
    await user.click(screen.getByRole("button", { name: ko.monitor.addSoloPanel }));
    expect(toggles()).toHaveLength(2);
    expect(toggles()[0]).toHaveAttribute("aria-expanded", "false");
    expect(toggles()[1]).toHaveAttribute("aria-expanded", "true");
  });

  it("expanded_header_keeps_summary", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    renderAt("/monitors/B1");
    await screen.findByRole("button", { name: ko.monitor.expandAll });
    await user.click(toggles()[0]);
    expect(toggles()[0]).toHaveAttribute("aria-expanded", "true");
    expect(toggles()[0]).toHaveTextContent("· 조건 0 · 표시 0");
  });

  it("expand_all_and_collapse_all", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () =>
      json(
        board({
          config: {
            ...board().config,
            panels: [panel(), panel({ id: "01HZZZZZZZZZZZZZZZZZZZZZP2", title: "조회" })],
          },
        }),
      );
    renderAt("/monitors/B1");
    await user.click(await screen.findByRole("button", { name: ko.monitor.expandAll }));
    for (const t of toggles()) expect(t).toHaveAttribute("aria-expanded", "true");
    expect(screen.getAllByRole("textbox", { name: ko.monitor.panelTitle })).toHaveLength(2);
    await user.click(screen.getByRole("button", { name: ko.monitor.collapseAll }));
    for (const t of toggles()) expect(t).toHaveAttribute("aria-expanded", "false");
    expect(screen.queryByRole("textbox", { name: ko.monitor.panelTitle })).not.toBeInTheDocument();
  });

  it("collapse_keeps_body_state", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(withConds([COND_A]));
    renderAt("/monitors/B1");
    await screen.findByRole("button", { name: ko.monitor.expandAll });
    await user.click(toggles()[0]);
    await user.click(screen.getByRole("button", { name: ko.monitor.condEdit(1) }));
    const val = screen.getByRole("textbox", { name: ko.monitor.condValue });
    await user.clear(val);
    await user.type(val, "XYZ");
    await user.click(toggles()[0]);
    expect(toggles()[0]).toHaveAttribute("aria-expanded", "false");
    await user.click(toggles()[0]);
    expect(screen.getByRole("textbox", { name: ko.monitor.condValue })).toHaveValue("XYZ");
  });

  async function firstSaveWithThreePanels() {
    const user = userEvent.setup();
    handlers["POST /api/monitor-boards"] = (b) => {
      const cfg = (b as { config: { panels: unknown[] } }).config;
      return json(board({ config: { ...board().config, panels: cfg.panels } }));
    };
    renderAt("/monitors/new");
    await user.type(await screen.findByLabelText(ko.monitor.boardName), "운영실");
    await user.click(screen.getByRole("button", { name: ko.monitor.addSoloPanel }));
    await user.click(screen.getByRole("button", { name: ko.monitor.addSoloPanel }));
    await waitFor(() => expect(toggles()).toHaveLength(3));
    for (const t of toggles()) expect(t).toHaveAttribute("aria-expanded", "true");
    for (const s of screen.getAllByLabelText(ko.monitor.scenario)) {
      await user.selectOptions(s, SID);
    }
    for (const t of screen.getAllByLabelText(ko.monitor.panelTitle)) {
      await user.type(t, "x");
    }
    await user.click(screen.getByRole("button", { name: ko.monitor.save }));
    await waitFor(() => expect(sent("POST", "/api/monitor-boards")).toHaveLength(1));
    await waitFor(() => expect(screen.getByTestId("loc")).toHaveTextContent("/monitors/B1"));
  }

  it("first_save_of_new_board_keeps_expanded", async () => {
    await firstSaveWithThreePanels();
    await waitFor(() => expect(toggles()).toHaveLength(3));
    for (const t of toggles()) expect(t).toHaveAttribute("aria-expanded", "true");
  });

  it("reload_after_first_save_collapses_all", async () => {
    await firstSaveWithThreePanels();
    await waitFor(() => expect(screen.getByTestId("location-state")).toHaveTextContent(/^null$/));
  });
});

describe("MonitorEditPage panel nav", () => {
  const original = Element.prototype.scrollIntoView;
  afterEach(() => {
    Element.prototype.scrollIntoView = original;
  });

  it("nav_jump_expands_scrolls_and_focuses", async () => {
    const user = userEvent.setup();
    const scroll = vi.fn();
    Element.prototype.scrollIntoView = scroll;
    handlers["GET /api/monitor-boards/B1"] = () => json(threePanels());
    renderAt("/monitors/B1");
    await screen.findByRole("button", { name: ko.monitor.expandAll });
    expect(toggleOf(3)).toHaveAttribute("aria-expanded", "false");
    await user.click(screen.getByRole("button", { name: "3 셋" }));
    expect(toggleOf(3)).toHaveAttribute("aria-expanded", "true");
    await waitFor(() => expect(toggleOf(3)).toHaveFocus());
    expect(scroll).toHaveBeenCalledWith({ block: "start" });
    expect(scroll.mock.contexts[0]).toBe(document.getElementById(`panel-${P3}`));
  });

  it("nav_jump_on_already_expanded_panel_still_scrolls_and_focuses", async () => {
    const user = userEvent.setup();
    const scroll = vi.fn();
    Element.prototype.scrollIntoView = scroll;
    handlers["GET /api/monitor-boards/B1"] = () => json(threePanels());
    renderAt("/monitors/B1");
    await screen.findByRole("button", { name: ko.monitor.expandAll });
    await user.click(toggleOf(3));
    expect(toggleOf(3)).toHaveAttribute("aria-expanded", "true");
    await user.click(toggleOf(1)); // move focus elsewhere
    expect(toggleOf(3)).not.toHaveFocus();
    scroll.mockClear();
    await user.click(screen.getByRole("button", { name: "3 셋" }));
    expect(toggleOf(3)).toHaveAttribute("aria-expanded", "true");
    await waitFor(() => expect(toggleOf(3)).toHaveFocus());
    expect(scroll).toHaveBeenCalledTimes(1);
    expect(scroll.mock.contexts[0]).toBe(document.getElementById(`panel-${P3}`));
  });

  it("nav_jump_actions_scrolls_to_buttons", async () => {
    const user = userEvent.setup();
    const scroll = vi.fn();
    Element.prototype.scrollIntoView = scroll;
    handlers["GET /api/monitor-boards/B1"] = () => json(threePanels());
    renderAt("/monitors/B1");
    await user.click(await screen.findByRole("button", { name: ko.monitor.navJumpActions }));
    expect(scroll).toHaveBeenCalledTimes(1);
    expect(scroll.mock.contexts[0]).toBe(document.getElementById("monitor-actions"));
  });
});

describe("export from settings", () => {
  const T = ko.monitor.transfer;
  const exportBtn = () => screen.findByRole("button", { name: T.exportFromSettings });
  const exportText = () => new Response('{"file":1}', { status: 200 });

  it("export_without_changes_downloads_immediately", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    handlers["POST /api/monitor-boards/export"] = exportText;
    renderAt("/monitors/B1");
    await user.click(await exportBtn());
    await waitFor(() => expect(downloadBoardFile).toHaveBeenCalledTimes(1));
    expect(downloadBoardFile).toHaveBeenCalledWith("운영실.handicap-board.json", '{"file":1}');
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(sent("POST", "/api/monitor-boards/export")[0].body).toEqual({ board_ids: ["B1"] });
    expect(screen.getByText(T.plaintextNotice)).toBeInTheDocument();
  });

  it("export_with_changes_opens_dialog", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    renderAt("/monitors/B1");
    await user.type(await screen.findByLabelText(ko.monitor.boardName), "x");
    await user.click(await exportBtn());
    const dlg = await screen.findByRole("dialog", { name: T.unsavedTitle });
    expect(within(dlg).getByText(T.unsavedBody)).toBeInTheDocument();
    expect(within(dlg).getByRole("button", { name: T.cancel })).toBeInTheDocument();
    expect(within(dlg).getByRole("button", { name: T.saveAndExport })).toBeInTheDocument();
    expect(downloadBoardFile).not.toHaveBeenCalled();
  });

  it("dialog_cancel_does_nothing", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    renderAt("/monitors/B1");
    await user.type(await screen.findByLabelText(ko.monitor.boardName), "x");
    await user.click(await exportBtn());
    const dlg = await screen.findByRole("dialog", { name: T.unsavedTitle });
    await user.click(within(dlg).getByRole("button", { name: T.cancel }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(calls.filter((c) => c.method !== "GET")).toHaveLength(0);
    expect(downloadBoardFile).not.toHaveBeenCalled();
  });

  it("save_then_export_saves_and_downloads", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    handlers["PUT /api/monitor-boards/B1"] = (b) =>
      json(board({ name: (b as { name: string }).name }));
    handlers["POST /api/monitor-boards/export"] = exportText;
    renderAt("/monitors/B1");
    await user.type(await screen.findByLabelText(ko.monitor.boardName), "x");
    await user.click(await exportBtn());
    const dlg = await screen.findByRole("dialog", { name: T.unsavedTitle });
    await user.click(within(dlg).getByRole("button", { name: T.saveAndExport }));
    await waitFor(() => expect(downloadBoardFile).toHaveBeenCalledTimes(1));
    expect(sent("PUT", "/api/monitor-boards/B1")).toHaveLength(1);
    expect(sent("POST", "/api/monitor-boards/export")[0].body).toEqual({ board_ids: ["B1"] });
    // Save first, then export: file name carries the edited (saved) name; PUT precedes export.
    expect(downloadBoardFile).toHaveBeenCalledWith("운영실x.handicap-board.json", '{"file":1}');
    const iPut = calls.findIndex((c) => c.method === "PUT");
    const iExp = calls.findIndex((c) => c.path === "/api/monitor-boards/export");
    expect(iPut).toBeGreaterThanOrEqual(0);
    expect(iPut).toBeLessThan(iExp);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("save_failure_closes_dialog_and_no_download", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    handlers["PUT /api/monitor-boards/B1"] = () =>
      json({ error: "칸 1: 본문 경로가 올바르지 않습니다" }, 400);
    handlers["POST /api/monitor-boards/export"] = exportText;
    renderAt("/monitors/B1");
    await user.type(await screen.findByLabelText(ko.monitor.boardName), "x");
    await user.click(await exportBtn());
    const dlg = await screen.findByRole("dialog", { name: T.unsavedTitle });
    await user.click(within(dlg).getByRole("button", { name: T.saveAndExport }));
    expect(await screen.findByText("칸 1: 본문 경로가 올바르지 않습니다")).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(sent("POST", "/api/monitor-boards/export")).toHaveLength(0);
    expect(downloadBoardFile).not.toHaveBeenCalled();
  });

  it("new_board_save_then_export_uses_created_id", async () => {
    const user = userEvent.setup();
    handlers["POST /api/monitor-boards"] = () => json(board({ id: "NEW1" }));
    handlers["GET /api/monitor-boards/NEW1"] = () => json(board({ id: "NEW1" }));
    handlers["POST /api/monitor-boards/export"] = exportText;
    renderAt("/monitors/new");
    await user.type(await screen.findByLabelText(ko.monitor.boardName), "운영실");
    await user.type(screen.getByLabelText(ko.monitor.panelTitle), "결제");
    await user.selectOptions(await screen.findByLabelText(ko.monitor.scenario), SID);
    await user.click(await exportBtn());
    const dlg = await screen.findByRole("dialog", { name: T.unsavedTitle });
    await user.click(within(dlg).getByRole("button", { name: T.saveAndExport }));
    await waitFor(() => expect(downloadBoardFile).toHaveBeenCalledTimes(1));
    expect(sent("POST", "/api/monitor-boards/export")[0].body).toEqual({ board_ids: ["NEW1"] });
    expect(screen.getByTestId("loc")).toHaveTextContent("/monitors/NEW1");
  });

  it("new_board_save_then_export_failure_is_shown", async () => {
    const user = userEvent.setup();
    handlers["POST /api/monitor-boards"] = () => json(board({ id: "NEW1" }));
    handlers["GET /api/monitor-boards/NEW1"] = () => json(board({ id: "NEW1" }));
    handlers["POST /api/monitor-boards/export"] = () =>
      json({ error: "보드 '운영실' 칸 1: 시나리오가 없습니다" }, 400);
    renderAt("/monitors/new");
    await user.type(await screen.findByLabelText(ko.monitor.boardName), "운영실");
    await user.type(screen.getByLabelText(ko.monitor.panelTitle), "결제");
    await user.selectOptions(await screen.findByLabelText(ko.monitor.scenario), SID);
    await user.click(await exportBtn());
    const dlg = await screen.findByRole("dialog", { name: T.unsavedTitle });
    await user.click(within(dlg).getByRole("button", { name: T.saveAndExport }));
    expect(await screen.findByText("보드 '운영실' 칸 1: 시나리오가 없습니다")).toBeInTheDocument();
    expect(screen.getByTestId("loc")).toHaveTextContent("/monitors/NEW1");
    expect(downloadBoardFile).not.toHaveBeenCalled();
  });

  it("export_error_is_shown_and_no_download", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    handlers["POST /api/monitor-boards/export"] = () =>
      json({ error: "보드 '운영실' 칸 1: 시나리오가 없습니다" }, 400);
    renderAt("/monitors/B1");
    await user.click(await exportBtn());
    expect(await screen.findByText("보드 '운영실' 칸 1: 시나리오가 없습니다")).toBeInTheDocument();
    expect(downloadBoardFile).not.toHaveBeenCalled();
  });
});

const FLOW_SID = "S2";
const STEP_C = "01HZZZZZZZZZZZZZZZZZZZZZC1";
const IF_ID = "01HZZZZZZZZZZZZZZZZZZZZZD1";
const GID = "01HZZZZZZZZZZZZZZZZZZZZZG1";
const FLOW_YAML = `version: 1
name: 더비온 흐름
steps:
  - id: ${STEP_A}
    name: 로그인 호출
    type: http
    request:
      method: GET
      url: http://x/a
  - id: ${IF_ID}
    name: 경마일
    type: if
    cond:
      left: "flag"
      op: eq
      right: "true"
    then:
      - id: ${STEP_C}
        name: 경주 헤더
        type: http
        request:
          method: GET
          url: http://x/c
`;
const flowScenarios = {
  scenarios: [
    scenarios.scenarios[0],
    {
      id: FLOW_SID,
      name: "더비온 흐름",
      yaml: FLOW_YAML,
      version: 1,
      created_at: 1,
      updated_at: 1,
      group: null,
    },
  ],
};
const GROUP = { id: GID, scenario_id: FLOW_SID, environment_id: null, interval_seconds: 10 };
const groupPanel = (id: string, title: string) =>
  panel({
    id,
    title,
    scenario_id: FLOW_SID,
    group_id: GID,
    step_id: STEP_C,
    latency_source: { kind: "step", step_id: STEP_C },
  });
function groupedBoard(panels: unknown[]) {
  return board({
    config: {
      font_scale: "large",
      show_latency_stats: true,
      record_limit_kb: 128,
      display_style: "border",
      blink: "fail",
      groups: [GROUP],
      panels,
    },
  });
}
const groupRegion = (n: number) => screen.getByRole("region", { name: ko.monitor.groupTitle(n) });
const groupToggle = (n: number) =>
  screen.getByRole("button", { name: new RegExp(`^[▸▾] ${ko.monitor.groupTitle(n)}(\\s|$)`) });
type PutBody = {
  config: {
    groups?: Record<string, unknown>[];
    panels: (Record<string, unknown> & { conditions: Record<string, unknown>[] })[];
  };
};
const putBody = () => sent("PUT", "/api/monitor-boards/B1")[0].body as PutBody;

describe("MonitorEditPage check groups", () => {
  beforeEach(() => {
    handlers["GET /api/scenarios"] = () => json(flowScenarios);
    handlers["PUT /api/monitor-boards/B1"] = (b) =>
      json(board({ config: (b as { config: unknown }).config }));
  });

  it("add_then_remove_group_not_dirty", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    handlers["POST /api/monitor-boards/export"] = () => new Response('{"file":1}', { status: 200 });
    renderAt("/monitors/B1");
    await user.click(await screen.findByRole("button", { name: ko.monitor.addGroup }));
    await user.click(within(groupRegion(1)).getByRole("button", { name: ko.monitor.removeGroup }));
    expect(
      screen.queryByRole("region", { name: ko.monitor.groupTitle(1) }),
    ).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: ko.monitor.transfer.exportFromSettings }));
    await waitFor(() => expect(downloadBoardFile).toHaveBeenCalledTimes(1));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("add_group_shows_box_and_buttons", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    renderAt("/monitors/B1");
    await user.click(await screen.findByRole("button", { name: ko.monitor.addGroup }));
    const g = groupRegion(1);
    expect(groupToggle(1)).toHaveAttribute("aria-expanded", "true");
    expect(groupToggle(1)).toHaveTextContent(ko.monitor.groupRunsEvery(10));
    expect(groupToggle(1)).toHaveTextContent(ko.monitor.groupPanelCount(1));
    expect(within(g).getByLabelText(ko.monitor.scenario).tagName).toBe("SELECT");
    expect(within(g).getByLabelText(ko.monitor.environment)).toBeInTheDocument();
    expect(within(g).getByLabelText(ko.monitor.interval)).toBeInTheDocument();
    expect(within(g).getByRole("button", { name: ko.monitor.groupAddPanel })).toBeEnabled();
    expect(within(g).getByRole("button", { name: ko.monitor.removeGroup })).toBeEnabled();
    const p2 = within(g).getByRole("region", { name: "칸 2" });
    expect(toggleOf(2)).toHaveAttribute("aria-expanded", "true");
    expect(within(p2).queryByLabelText(ko.monitor.interval)).not.toBeInTheDocument();
    expect(within(p2).queryByLabelText(ko.monitor.scenario)).not.toBeInTheDocument();
    expect(within(p2).queryByLabelText(ko.monitor.environment)).not.toBeInTheDocument();
    expect(within(p2).getByLabelText(ko.monitor.stepPick)).toBeInTheDocument();
    // The solo panel stays outside the box.
    expect(within(g).queryByRole("region", { name: "칸 1" })).not.toBeInTheDocument();
  });

  it("group_add_panel_appends_inside_box", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    renderAt("/monitors/B1");
    await user.click(await screen.findByRole("button", { name: ko.monitor.addGroup }));
    await user.click(
      within(groupRegion(1)).getByRole("button", { name: ko.monitor.groupAddPanel }),
    );
    expect(within(groupRegion(1)).getByRole("region", { name: "칸 3" })).toBeInTheDocument();
    expect(groupToggle(1)).toHaveTextContent(ko.monitor.groupPanelCount(2));
  });

  it("step_select_marks_branch_steps", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    renderAt("/monitors/B1");
    await screen.findAllByRole("option", { name: "더비온 흐름", hidden: true });
    await user.click(screen.getByRole("button", { name: ko.monitor.addGroup }));
    await user.selectOptions(within(groupRegion(1)).getByLabelText(ko.monitor.scenario), FLOW_SID);
    const sel = within(regionOf(2)).getByLabelText(ko.monitor.stepPick);
    expect(
      within(sel).getByRole("option", { name: "경주 헤더 (경마일 분기 안)" }),
    ).toBeInTheDocument();
    expect(within(sel).getByRole("option", { name: "로그인 호출" })).toBeInTheDocument();
  });

  it("save_group_board_payload", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    renderAt("/monitors/B1");
    await screen.findAllByRole("option", { name: "더비온 흐름", hidden: true });
    await user.click(screen.getByRole("button", { name: ko.monitor.addGroup }));
    await user.selectOptions(within(groupRegion(1)).getByLabelText(ko.monitor.scenario), FLOW_SID);
    await user.selectOptions(within(regionOf(2)).getByLabelText(ko.monitor.stepPick), STEP_C);
    await user.type(within(regionOf(2)).getByLabelText(ko.monitor.panelTitle), "헤더");
    await user.click(screen.getByRole("button", { name: ko.monitor.save }));
    await waitFor(() => expect(sent("PUT", "/api/monitor-boards/B1")).toHaveLength(1));
    expect(screen.queryByText(ko.monitor.scenarioRequired)).not.toBeInTheDocument();
    const cfg = putBody().config;
    expect(cfg.groups).toHaveLength(1);
    const gid = cfg.groups![0].id;
    expect(cfg.groups![0].scenario_id).toBe(FLOW_SID);
    expect(cfg.panels[1].group_id).toBe(gid);
    expect(cfg.panels[1].step_id).toBe(STEP_C);
    expect(cfg.panels[1].scenario_id).toBe(FLOW_SID);
    expect(cfg.panels[1].latency_source).toEqual({ kind: "step", step_id: STEP_C });
    expect("group_id" in cfg.panels[0]).toBe(false);
    expect("step_id" in cfg.panels[0]).toBe(false);
  });

  it("group_without_scenario_blocks_save", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    renderAt("/monitors/B1");
    await user.click(await screen.findByRole("button", { name: ko.monitor.addGroup }));
    await user.click(groupToggle(1));
    expect(groupToggle(1)).toHaveAttribute("aria-expanded", "false");
    await user.click(screen.getByRole("button", { name: ko.monitor.save }));
    await waitFor(() => expect(groupToggle(1)).toHaveAttribute("aria-expanded", "true"));
    const g = groupRegion(1);
    expect(within(g).getByText(`⚠ ${ko.monitor.scenarioRequired}`)).toBeInTheDocument();
    expect(within(g).getByText(ko.monitor.scenarioRequired)).toBeInTheDocument();
    expect(within(regionOf(1)).queryByText(`⚠ ${ko.monitor.scenarioRequired}`)).toBeNull();
    expect(sent("PUT", "/api/monitor-boards/B1")).toHaveLength(0);
  });

  it("group_panel_without_step_blocks_save_and_start", async () => {
    const spy = vi.fn(() => Promise.resolve());
    Object.defineProperty(document.documentElement, "requestFullscreen", {
      configurable: true,
      value: spy,
    });
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    renderAt("/monitors/B1");
    await screen.findAllByRole("option", { name: "더비온 흐름", hidden: true });
    await user.click(screen.getByRole("button", { name: ko.monitor.addGroup }));
    await user.selectOptions(within(groupRegion(1)).getByLabelText(ko.monitor.scenario), FLOW_SID);
    if (toggleOf(2).getAttribute("aria-expanded") === "true") await user.click(toggleOf(2));
    expect(toggleOf(2)).toHaveAttribute("aria-expanded", "false");
    const msg = `⚠ ${ko.monitor.stepRequired}`;
    for (const name of [ko.monitor.start, ko.monitor.save]) {
      await user.click(screen.getByRole("button", { name }));
      await waitFor(() => expect(toggleOf(2)).toHaveAttribute("aria-expanded", "true"));
      expect(within(regionOf(2)).getByText(msg)).toBeInTheDocument();
      expect(within(regionOf(1)).queryByText(msg)).toBeNull();
      expect(spy).not.toHaveBeenCalled();
      expect(calls.filter((c) => c.method !== "GET")).toHaveLength(0);
      await user.click(toggleOf(2));
    }
  });

  it("group_error_expands_box", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () =>
      json(groupedBoard([panel(), groupPanel(P2, "헤더")]));
    handlers["PUT /api/monitor-boards/B1"] = () =>
      json({ error: "점검 묶음 1: 칸이 없는 점검 묶음입니다" }, 400);
    renderAt("/monitors/B1");
    await screen.findByRole("button", { name: ko.monitor.save });
    await waitFor(() => expect(groupToggle(1)).toHaveAttribute("aria-expanded", "false"));
    // A board with a group marks its solo panels.
    expect(toggleOf(1)).toHaveTextContent(`${ko.monitor.soloPrefix} ·`);
    await user.click(screen.getByRole("button", { name: ko.monitor.save }));
    await waitFor(() => expect(groupToggle(1)).toHaveAttribute("aria-expanded", "true"));
    expect(within(groupRegion(1)).getByText("⚠ 칸이 없는 점검 묶음입니다")).toBeInTheDocument();
  });

  it("remove_group_disabled_when_last", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () =>
      json(groupedBoard([groupPanel(P2, "하나"), groupPanel(P3, "둘")]));
    renderAt("/monitors/B1");
    await screen.findByRole("button", { name: ko.monitor.save });
    await user.click(groupToggle(1));
    expect(
      within(groupRegion(1)).getByRole("button", { name: ko.monitor.removeGroup }),
    ).toBeDisabled();
  });

  it("condition_added_on_step_panel_uses_panel_step", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () =>
      json(groupedBoard([panel(), groupPanel(P2, "헤더")]));
    const step = (id: string) => ({
      step_id: id,
      kind: "http",
      loop_index: null,
      branch: null,
      request: null,
      response: {
        status: 200,
        latency_ms: 10,
        download_ms: null,
        headers: {},
        set_cookies: [],
        body: "",
        body_truncated: false,
      },
      extracted: {},
      unbound_vars: [],
      error: null,
    });
    handlers["POST " + PREVIEW_URL] = () =>
      json({
        trace: {
          ok: true,
          total_ms: 10,
          steps: [step(STEP_A), step(STEP_C)],
          final_vars: {},
          truncated: false,
          error: null,
        },
        result: {
          at_ms: 1,
          verdict: "ok",
          latency_ms: 10,
          reason: null,
          detail: null,
          display: [],
        },
      });
    renderAt("/monitors/B1");
    await screen.findAllByRole("option", { name: "더비온 흐름", hidden: true });
    await expandAll();
    const p2 = regionOf(2);
    await user.click(within(p2).getByRole("button", { name: ko.monitor.preview }));
    const statusAdd = ko.monitor.condAddAria(ko.monitor.condTargetStatus);
    expect(await within(p2).findAllByRole("button", { name: statusAdd })).toHaveLength(1);
    const req = sent("POST", PREVIEW_URL)[0].body as Record<string, unknown>;
    expect(req.step_id).toBe(STEP_C);
    expect(req.scenario_id).toBe(FLOW_SID);
    expect(req.interval_seconds).toBe(10);
    expect("group_id" in req).toBe(false);
    await user.click(within(p2).getByRole("button", { name: statusAdd }));
    await user.click(within(p2).getByRole("button", { name: ko.monitor.condChooseCondition }));
    await user.click(within(p2).getByRole("button", { name: ko.monitor.condConfirm }));
    handlers["PUT /api/monitor-boards/B1"] = (b) =>
      json(board({ config: (b as { config: unknown }).config }));
    await user.click(screen.getByRole("button", { name: ko.monitor.save }));
    await waitFor(() => expect(sent("PUT", "/api/monitor-boards/B1")).toHaveLength(1));
    expect(putBody().config.panels[1].conditions[0].step_id).toBe(STEP_C);
  });

  it("step_missing_after_group_scenario_change_warns", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () =>
      json(groupedBoard([panel(), groupPanel(P2, "헤더")]));
    renderAt("/monitors/B1");
    await screen.findAllByRole("option", { name: "더비온 흐름", hidden: true });
    await user.click(groupToggle(1));
    await waitFor(() =>
      expect(toggleOf(2)).toHaveTextContent(
        `${ko.monitor.summaryStep("경주 헤더")} ${ko.monitor.stepBranchHint("경마일")} · ${ko.monitor.summaryLimit(5)}`,
      ),
    );
    expect(screen.queryByText(ko.monitor.stepMissingInScenario)).not.toBeInTheDocument();
    await user.selectOptions(within(groupRegion(1)).getByLabelText(ko.monitor.scenario), SID);
    expect(within(regionOf(2)).getByText(ko.monitor.stepMissingInScenario)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: ko.monitor.save }));
    await waitFor(() => expect(sent("PUT", "/api/monitor-boards/B1")).toHaveLength(1));
    expect(putBody().config.panels[1].step_id).toBe(STEP_C);
  });

  it("step_panel_preview_cleared_when_group_scenario_changes", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () =>
      json(groupedBoard([panel(), groupPanel(P2, "헤더")]));
    previewWith({ body: "" });
    renderAt("/monitors/B1");
    await screen.findAllByRole("option", { name: "더비온 흐름", hidden: true });
    await expandAll();
    await user.click(within(regionOf(2)).getByRole("button", { name: ko.monitor.preview }));
    expect(await within(regionOf(2)).findByText(ko.monitor.previewVerdict)).toBeInTheDocument();
    await user.selectOptions(within(groupRegion(1)).getByLabelText(ko.monitor.scenario), SID);
    expect(within(regionOf(2)).queryByText(ko.monitor.previewVerdict)).not.toBeInTheDocument();
  });

  it("step_panel_preview_without_step_explains", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    renderAt("/monitors/B1");
    await screen.findAllByRole("option", { name: "더비온 흐름", hidden: true });
    await user.click(screen.getByRole("button", { name: ko.monitor.addGroup }));
    await user.selectOptions(within(groupRegion(1)).getByLabelText(ko.monitor.scenario), FLOW_SID);
    await user.click(within(regionOf(2)).getByRole("button", { name: ko.monitor.preview }));
    expect(within(regionOf(2)).getByRole("alert")).toHaveTextContent(ko.monitor.stepRequired);
    expect(sent("POST", PREVIEW_URL)).toHaveLength(0);
  });

  it("deleting_a_panel_keeps_later_panels_state", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(threePanels());
    previewWith({ body: "" });
    renderAt("/monitors/B1");
    await expandAll();
    const adv = (n: number) =>
      within(regionOf(n)).getByRole("button", { name: new RegExp(ko.monitor.advanced) });
    await user.click(adv(3));
    await user.click(within(regionOf(3)).getByRole("button", { name: ko.monitor.preview }));
    expect(await within(regionOf(3)).findByText(ko.monitor.previewVerdict)).toBeInTheDocument();
    await user.click(within(regionOf(1)).getByRole("button", { name: ko.monitor.removePanel }));
    // Old panel 3 is now panel 2: its open advanced section and preview result survive.
    expect(within(regionOf(2)).getByLabelText(ko.monitor.panelTitle)).toHaveValue("셋");
    expect(adv(2)).toHaveAttribute("aria-expanded", "true");
    expect(within(regionOf(2)).getByText(ko.monitor.previewVerdict)).toBeInTheDocument();
  });

  it("nine_panels_disable_every_add_button", async () => {
    const user = userEvent.setup();
    const ids = ["P4", "P5", "P6", "P7", "P8", "P9", "PA", "PB"];
    handlers["GET /api/monitor-boards/B1"] = () =>
      json(groupedBoard([panel(), ...ids.map((id) => groupPanel(id, id))]));
    renderAt("/monitors/B1");
    await screen.findByRole("button", { name: ko.monitor.save });
    await user.click(groupToggle(1));
    expect(screen.getByRole("button", { name: ko.monitor.addSoloPanel })).toBeDisabled();
    expect(screen.getByRole("button", { name: ko.monitor.addGroup })).toBeDisabled();
    expect(
      within(groupRegion(1)).getByRole("button", { name: ko.monitor.groupAddPanel }),
    ).toBeDisabled();
  });

  it("missing_step_header_shows_readable_label_and_mark", async () => {
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () =>
      json(groupedBoard([panel(), groupPanel(P2, "헤더")]));
    renderAt("/monitors/B1");
    await screen.findAllByRole("option", { name: "더비온 흐름", hidden: true });
    await user.click(groupToggle(1));
    await user.selectOptions(within(groupRegion(1)).getByLabelText(ko.monitor.scenario), SID);
    expect(toggleOf(2)).not.toHaveTextContent(STEP_C);
    expect(toggleOf(2)).toHaveTextContent(ko.monitor.summaryStep(ko.monitor.noValue));
    expect(within(toggleOf(2)).getByText(ko.monitor.condStepGone)).toHaveClass("text-amber-700");
  });

  it("help_line_for_branch_steps", async () => {
    expect(ko.monitor.branchStepsHelp).toBe("분기에 따라 달라지는 스텝은 점검 묶음 칸으로 보세요");
    const user = userEvent.setup();
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
    renderAt("/monitors/B1");
    await expandAll();
    await user.click(
      await screen.findByRole("button", { name: new RegExp(ko.monitor.conditions) }),
    );
    expect(within(regionOf(1)).getByText(ko.monitor.branchStepsHelp)).toBeInTheDocument();
  });
});

describe("MonitorEditPage scenario select grouping", () => {
  beforeEach(() => {
    handlers["GET /api/scenarios"] = () =>
      json({
        scenarios: [
          { ...flowScenarios.scenarios[0], group: "서비스A" },
          { ...flowScenarios.scenarios[1], group: null },
        ],
      });
    handlers["GET /api/monitor-boards/B1"] = () => json(board());
  });

  it("panel_editor_scenario_select_has_optgroup", async () => {
    renderAt("/monitors/B1");
    await screen.findAllByRole("option", { name: "더비온 흐름", hidden: true });
    const sel = within(regionOf(1)).getByLabelText(ko.monitor.scenario);
    expect(sel.querySelector('optgroup[label="서비스A"]')).not.toBeNull();
  });

  it("group_box_scenario_select_has_optgroup", async () => {
    const user = userEvent.setup();
    renderAt("/monitors/B1");
    await user.click(await screen.findByRole("button", { name: ko.monitor.addGroup }));
    const sel = within(groupRegion(1)).getByLabelText(ko.monitor.scenario);
    await waitFor(() => expect(sel.querySelector('optgroup[label="서비스A"]')).not.toBeNull());
  });
});
