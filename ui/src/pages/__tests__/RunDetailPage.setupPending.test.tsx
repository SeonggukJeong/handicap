import React from "react";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { RunDetailPage } from "../RunDetailPage";
import { RunSchema } from "../../api/schemas";

const WITH_SETUP = `version: 1
name: x
cookie_jar: auto
variables: {}
setup:
  steps:
    - id: 01HX0000000000000000000S01
      name: s1
      type: http
      request:
        method: GET
        url: http://t/s
steps:
  - id: 01HX0000000000000000000B01
    name: b1
    type: http
    request:
      method: GET
      url: http://t/b
`;

let status = "pending";
let setupLive: unknown = undefined;
let profileExtra: Record<string, unknown> = {};
let message: string | null = null;

const fetchMock = vi.fn();
const json = (body: unknown, code = 200) =>
  new Response(JSON.stringify(body), {
    status: code,
    headers: { "content-type": "application/json" },
  });

function runBody() {
  return {
    id: "R",
    scenario_id: "S",
    scenario_yaml: WITH_SETUP,
    status,
    profile: { vus: 50, ramp_up_seconds: 0, duration_seconds: 60, ...profileExtra },
    env: {},
    started_at: null,
    created_at: 99,
    ended_at: status === "failed" ? 400 : null,
    message,
    ...(setupLive === undefined ? {} : { setup_live: setupLive }),
  };
}

function renderPage() {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <React.StrictMode>
      <QueryClientProvider client={qc}>
        <MemoryRouter initialEntries={["/runs/R"]}>
          <Routes>
            <Route path="/runs/:id" element={<RunDetailPage />} />
          </Routes>
        </MemoryRouter>
      </QueryClientProvider>
    </React.StrictMode>,
  );
}

beforeEach(() => {
  status = "pending";
  setupLive = undefined;
  profileExtra = {};
  message = null;
  fetchMock.mockReset();
  vi.stubGlobal("fetch", fetchMock);
  fetchMock.mockImplementation((url: string, init?: RequestInit) => {
    if (url.endsWith("/api/runs/R/abort") && init?.method === "POST")
      return Promise.resolve(json({}, 202));
    if (url.endsWith("/api/runs/R")) return Promise.resolve(json(runBody()));
    if (url.endsWith("/api/runs/R/metrics"))
      return Promise.resolve(json({ run_id: "R", windows: [] }));
    if (url.endsWith("/api/scenarios/S"))
      return Promise.resolve(
        json({
          id: "S",
          name: "x",
          yaml: WITH_SETUP,
          version: 1,
          created_at: 1,
          updated_at: 1,
          group: null,
        }),
      );
    return Promise.resolve(json({}, 404));
  });
});

describe("RunDetailPage — 부하 전 준비 중", () => {
  it("pending_setup_shows_progress_and_abort", async () => {
    setupLive = { ok: 3, failed: 0, interrupted: 0, total: 5 };
    profileExtra = { setup_share: "per_row" };
    const user = userEvent.setup();
    renderPage();
    const bar = await screen.findByRole("progressbar", { name: "준비 스텝 진행" });
    expect(bar).toHaveAttribute("aria-valuenow", "3");
    expect(bar).toHaveAttribute("aria-valuemax", "5");
    expect(screen.getByText("3").tagName).toBe("B");
    expect(screen.getByText(/\/ 5번 완료/)).toBeInTheDocument();
    expect(screen.getByText("모두 끝나면 부하를 시작합니다")).toBeInTheDocument();
    const btn = screen.getByRole("button", { name: "중단" });
    await user.click(btn);
    await waitFor(() =>
      expect(
        fetchMock.mock.calls.some(
          ([u, i]) => String(u).endsWith("/api/runs/R/abort") && i?.method === "POST",
        ),
      ).toBe(true),
    );
  });

  it("pending_without_setup_live_has_no_abort", async () => {
    renderPage();
    await screen.findByTestId("run-cards");
    expect(screen.queryByRole("button", { name: "중단" })).toBeNull();
    expect(screen.queryByRole("progressbar")).toBeNull();
  });

  it("running_with_setup_share_hides_setup_line", async () => {
    status = "running";
    setupLive = { ok: 3, failed: 0, interrupted: 0 };
    profileExtra = { setup_share: "once" };
    renderPage();
    await screen.findByTestId("run-cards");
    expect(screen.queryByTestId("setup-live-num")).toBeNull();
  });

  it("running_without_setup_share_keeps_setup_line", async () => {
    status = "running";
    setupLive = { ok: 3, failed: 0, interrupted: 0 };
    renderPage();
    expect(await screen.findByTestId("setup-live-num")).toBeInTheDocument();
  });

  it("failed_setup_reason_is_shown", async () => {
    status = "failed";
    message =
      "준비 스텝에 실패해 부하를 시작하지 않았습니다. 5번 중 4번째 실행, 「login」 스텝: 상태 코드 검증 실패 (401)";
    renderPage();
    expect(await screen.findByText(new RegExp("5번 중 4번째 실행"))).toBeInTheDocument();
  });

  it("run_schema_accepts_setup_live_total", () => {
    const base = { ...runBody(), status: "pending" };
    const withTotal = RunSchema.parse({
      ...base,
      setup_live: { ok: 1, failed: 0, interrupted: 0, total: 5 },
    });
    expect(withTotal.setup_live?.total).toBe(5);
    const old = RunSchema.parse({ ...base, setup_live: { ok: 1, failed: 0, interrupted: 0 } });
    expect(old.setup_live?.total).toBeUndefined();
  });
});
