import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router-dom";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { SchedulesPage } from "../SchedulesPage";
import * as schedApi from "../../api/schedules";
import { ko } from "../../i18n/ko";

const CONN = {
  registered: true,
  id: 1,
  name: "Jennifer",
  base_url: "http://10.0.0.10:7900",
  node_cores: 8,
  poll_seconds: 5,
  baselines: {},
};
let connState: { data?: unknown; isLoading: boolean } = { data: CONN, isLoading: false };

vi.mock("../../api/hooks", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../api/hooks")>()),
  useJenniferConnection: () => connState,
}));

const DOMAINS = ["테스트서비스A", "테스트서비스B"].map((name, i) => ({
  domain_id: 101 + i,
  name,
  instances_total: 3,
  instances_live: 3,
}));

const FULL = {
  id: "sch1",
  name: "nightly",
  scenario_id: "s1",
  profile: {
    vus: 3,
    duration_seconds: 10,
    ramp_up_seconds: 0,
    jennifer: { targets: [{ connection_id: 1, mode: "selected", domain_ids: [101] }] },
  },
  env: {},
  trigger: { kind: "cron", cron_expr: "0 2 * * *" },
  enabled: true,
  created_at: 1,
  updated_at: 1,
};

type Call = { method: string; url: string; body: unknown };
let calls: Call[] = [];
let baselinesGate: Promise<void> | null = null;
let baselinesStatus = 200;

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });
}

beforeEach(() => {
  calls = [];
  baselinesGate = null;
  baselinesStatus = 200;
  connState = { data: CONN, isLoading: false };
  vi.spyOn(schedApi, "previewNext").mockResolvedValue([1]);
  vi.stubGlobal(
    "fetch",
    vi.fn().mockImplementation((url: string, init?: RequestInit) => {
      const method = init?.method ?? "GET";
      const u = String(url);
      calls.push({ method, url: u, body: init?.body ? JSON.parse(String(init.body)) : undefined });
      if (method === "GET" && u === "/api/schedules") {
        return Promise.resolve(
          jsonResponse({
            schedules: [
              {
                id: "sch1",
                name: "nightly",
                scenario_id: "s1",
                trigger: FULL.trigger,
                enabled: true,
                next_run_at: 1,
                last_status: null,
                last_fired_at: null,
              },
            ],
          }),
        );
      }
      if (method === "GET" && u === "/api/schedules/sch1") {
        return Promise.resolve(jsonResponse(FULL));
      }
      if (method === "GET" && u === "/api/jennifer/domains") {
        return Promise.resolve(jsonResponse({ domains: DOMAINS }));
      }
      if (method === "PUT" && u === "/api/jennifer/baselines") {
        return (baselinesGate ?? Promise.resolve()).then(() =>
          baselinesStatus === 200
            ? jsonResponse({ baselines: {} })
            : jsonResponse({ error: "boom" }, baselinesStatus),
        );
      }
      if (method === "PUT" && u === "/api/schedules/sch1") {
        return Promise.resolve(jsonResponse(FULL));
      }
      if (u.startsWith("/api/schedules/sch1/events")) {
        return Promise.resolve(jsonResponse({ events: [] }));
      }
      return Promise.resolve(jsonResponse({ scenarios: [], datasets: [] }));
    }),
  );
});
afterEach(() => vi.unstubAllGlobals());

function renderPage() {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={qc}>
      <MemoryRouter>
        <SchedulesPage />
      </MemoryRouter>
    </QueryClientProvider>,
  );
}

const baselinePuts = () => calls.filter((c) => c.method === "PUT" && c.url.endsWith("/baselines"));
const schedulePuts = () =>
  calls.filter((c) => c.method === "PUT" && c.url === "/api/schedules/sch1");

async function openEditWithBaselineEdit(user: ReturnType<typeof userEvent.setup>) {
  await screen.findByText("nightly");
  await user.click(screen.getByRole("button", { name: ko.schedule.editBtn }));
  const row = within(
    (await screen.findByRole("checkbox", { name: "테스트서비스A" })).closest("li") as HTMLElement,
  );
  await user.click(row.getByRole("button", { name: /^수정 — / }));
  await user.type(row.getByLabelText(`${ko.jennifer.memRequest} 테스트서비스A`), "512");
}

describe("SchedulesPage — Jennifer 기준선", () => {
  it("page_saves_baselines_before_schedule", async () => {
    const user = userEvent.setup();
    let release: () => void = () => {};
    baselinesGate = new Promise<void>((r) => {
      release = r;
    });
    renderPage();
    await openEditWithBaselineEdit(user);
    await user.click(screen.getByRole("button", { name: "저장" }));
    await waitFor(() => expect(baselinePuts()).toHaveLength(1));
    expect(baselinePuts()[0].body).toEqual({ "101": { mem_request_mb: 512 } });
    expect(schedulePuts()).toHaveLength(0);
    release();
    await waitFor(() => expect(schedulePuts()).toHaveLength(1));
    const order = calls
      .filter((c) => c.method === "PUT")
      .map((c) => (c.url.endsWith("/baselines") ? "baselines" : "schedule"));
    expect(order).toEqual(["baselines", "schedule"]);
  });

  it("baseline_put_failure_blocks_schedule_save_and_shows_reason", async () => {
    const user = userEvent.setup();
    baselinesStatus = 500;
    renderPage();
    await openEditWithBaselineEdit(user);
    await user.click(screen.getByRole("button", { name: "저장" }));
    expect(
      await screen.findByText(ko.jennifer.baselineSaveFailedSchedule("boom")),
    ).toBeInTheDocument();
    expect(schedulePuts()).toHaveLength(0);
    expect(screen.getByRole("button", { name: "저장" })).toBeEnabled();
  });

  it("double_click_sends_one_baseline_put", async () => {
    const user = userEvent.setup();
    let release: () => void = () => {};
    baselinesGate = new Promise<void>((r) => {
      release = r;
    });
    renderPage();
    await openEditWithBaselineEdit(user);
    const save = screen.getByRole("button", { name: "저장" });
    await user.click(save);
    await user.click(save);
    await waitFor(() => expect(baselinePuts()).toHaveLength(1));
    expect(screen.getByRole("button", { name: "저장 중…" })).toBeDisabled();
    release();
    await waitFor(() => expect(schedulePuts()).toHaveLength(1));
    expect(baselinePuts()).toHaveLength(1);
  });

  it("no_baseline_put_when_no_edits_and_jennifer_unchanged", async () => {
    const user = userEvent.setup();
    renderPage();
    await screen.findByText("nightly");
    await user.click(screen.getByRole("button", { name: ko.schedule.editBtn }));
    await screen.findByRole("checkbox", { name: "테스트서비스A" });
    await user.click(screen.getByRole("button", { name: "저장" }));
    await waitFor(() => expect(schedulePuts()).toHaveLength(1));
    expect(baselinePuts()).toHaveLength(0);
    const body = schedulePuts()[0].body as { profile: { jennifer: unknown } };
    expect(body.profile.jennifer).toEqual(FULL.profile.jennifer);
  });

  it("form_waits_for_connection_query", async () => {
    const user = userEvent.setup();
    connState = { data: undefined, isLoading: true };
    renderPage();
    await screen.findByText("nightly");
    await user.click(screen.getByRole("button", { name: ko.pages.newSchedule }));
    expect(screen.getByRole("region", { name: ko.schedule.formAria })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "저장" })).toBeNull();
  });
});
