import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { describe, expect, it, vi, beforeEach } from "vitest";
import { RunDetailPage } from "../RunDetailPage";
import { ko } from "../../i18n/ko";
import { queryKeys } from "../../api/hooks";
import { profileSummary } from "../../runs/profileSummary";

// jsdom does not implement URL.createObjectURL — the report's blob download path needs it.
if (typeof URL.createObjectURL === "undefined") {
  Object.defineProperty(URL, "createObjectURL", { value: () => "blob:noop", writable: true });
  Object.defineProperty(URL, "revokeObjectURL", { value: () => {}, writable: true });
}

function renderWithRouter(runId: string) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={qc}>
      <MemoryRouter initialEntries={[`/runs/${runId}`]}>
        <Routes>
          <Route path="/runs/:id" element={<RunDetailPage />} />
        </Routes>
      </MemoryRouter>
    </QueryClientProvider>,
  );
}

const fetchMock = vi.fn();
beforeEach(() => {
  window.localStorage.clear();
  fetchMock.mockReset();
  vi.stubGlobal("fetch", fetchMock);
});

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });
}

describe("RunDetailPage — abort", () => {
  it("shows Abort enabled only when status is running, and posts /abort", async () => {
    let phase = "running";
    fetchMock.mockImplementation((url: string, init?: RequestInit) => {
      if (url.endsWith("/api/runs/R1") && (!init || init.method !== "POST")) {
        return Promise.resolve(
          jsonResponse({
            id: "R1",
            scenario_id: "S1",
            scenario_yaml: "version: 1\nname: t\nsteps: []\n",
            status: phase,
            profile: { vus: 1, ramp_up_seconds: 0, duration_seconds: 5 },
            env: {},
            started_at: 1,
            ended_at: null,
            created_at: 1,
          }),
        );
      }
      if (url.endsWith("/api/runs/R1/metrics")) {
        return Promise.resolve(jsonResponse({ run_id: "R1", windows: [] }));
      }
      if (url.endsWith("/api/runs/R1/abort") && init?.method === "POST") {
        phase = "aborted";
        return Promise.resolve(jsonResponse({}));
      }
      return Promise.resolve(jsonResponse({}, 404));
    });

    const user = userEvent.setup();
    renderWithRouter("R1");

    const abortBtn = await screen.findByRole("button", { name: /중단/ });
    expect(abortBtn).toBeEnabled();

    await user.click(abortBtn);

    await waitFor(() => {
      const stillThere = screen.queryByRole("button", { name: /중단/ });
      expect(
        stillThere === null || (stillThere && (stillThere as HTMLButtonElement).disabled),
      ).toBe(true);
    });
    expect(
      fetchMock.mock.calls.some(
        (c) =>
          typeof c[0] === "string" &&
          c[0].endsWith("/api/runs/R1/abort") &&
          c[1]?.method === "POST",
      ),
    ).toBe(true);
  });

  it("hides Abort when status is completed", async () => {
    fetchMock.mockImplementation((url: string) => {
      if (url.endsWith("/api/runs/R2") || url.endsWith("/api/runs/R2/")) {
        return Promise.resolve(
          jsonResponse({
            id: "R2",
            scenario_id: "S1",
            scenario_yaml: "version: 1\nname: t\nsteps: []\n",
            status: "completed",
            profile: { vus: 1, ramp_up_seconds: 0, duration_seconds: 5 },
            env: {},
            started_at: 1,
            ended_at: 2,
            created_at: 1,
          }),
        );
      }
      if (url.endsWith("/api/runs/R2/metrics")) {
        return Promise.resolve(jsonResponse({ run_id: "R2", windows: [] }));
      }
      return Promise.resolve(jsonResponse({}, 404));
    });

    renderWithRouter("R2");

    await screen.findByText(/completed/i);
    expect(screen.queryByRole("button", { name: /중단/ })).toBeNull();
  });
});

describe("RunDetailPage — 메트릭 표 가로 스크롤 상자", () => {
  it("metric_tables_scroll_in_box", async () => {
    const stepId = "01KSP60QVSAZHCVQV6FNFYHJ22";
    const yaml = [
      "version: 1",
      "name: t",
      "cookie_jar: auto",
      "variables: {}",
      "steps:",
      `  - id: ${stepId}`,
      "    name: login",
      "    type: http",
      "    request:",
      "      method: GET",
      "      url: ${BASE_URL}/login",
      "    assert: []",
      "    extract: []",
      "",
    ].join("\n");
    fetchMock.mockImplementation((url: string) => {
      if (url.endsWith("/api/runs/RS1")) {
        return Promise.resolve(
          jsonResponse({
            id: "RS1",
            scenario_id: "S1",
            scenario_yaml: yaml,
            status: "running",
            profile: { vus: 1, ramp_up_seconds: 0, duration_seconds: 60 },
            env: {},
            started_at: Date.now(),
            ended_at: null,
            created_at: Date.now(),
          }),
        );
      }
      if (url.endsWith("/api/runs/RS1/metrics")) {
        return Promise.resolve(
          jsonResponse({
            run_id: "RS1",
            windows: [
              {
                ts_second: Math.floor(Date.now() / 1000),
                step_id: stepId,
                count: 5,
                error_count: 0,
                status_counts: { "200": 5 },
              },
            ],
          }),
        );
      }
      if (url.endsWith("/api/scenarios/S1")) {
        return Promise.resolve(
          jsonResponse({
            id: "S1",
            name: "t",
            yaml,
            version: 1,
            created_at: 1,
            updated_at: 1,
            group: null,
          }),
        );
      }
      return Promise.resolve(jsonResponse({}, 404));
    });
    renderWithRouter("RS1");
    const stepsRegion = await screen.findByRole("region", { name: /스텝/ });
    await within(stepsRegion).findByText("login");
    await waitFor(() => expect(screen.getAllByRole("table")).toHaveLength(2));
    for (const table of screen.getAllByRole("table")) {
      expect(table.parentElement).toHaveClass("overflow-x-auto");
    }
  });
});

describe("RunDetailPage — step metadata", () => {
  it("renders step name, method, URL, and per-step totals from scenario YAML", async () => {
    const stepId = "01KSP60QVSAZHCVQV6FNFYHJ11";
    const yaml = [
      "version: 1",
      "name: token-auth",
      "cookie_jar: auto",
      "variables: {}",
      "steps:",
      `  - id: ${stepId}`,
      "    name: login",
      "    type: http",
      "    request:",
      "      method: POST",
      "      url: ${BASE_URL}/login",
      "    assert: []",
      "    extract: []",
      "",
    ].join("\n");

    fetchMock.mockImplementation((url: string) => {
      if (url.endsWith("/api/runs/R3")) {
        return Promise.resolve(
          jsonResponse({
            id: "R3",
            scenario_id: "S1",
            scenario_yaml: yaml,
            status: "completed",
            profile: { vus: 1, ramp_up_seconds: 0, duration_seconds: 5 },
            env: {},
            started_at: 1,
            ended_at: 2,
            created_at: 1,
          }),
        );
      }
      if (url.endsWith("/api/runs/R3/metrics")) {
        return Promise.resolve(
          jsonResponse({
            run_id: "R3",
            windows: [
              {
                ts_second: 100,
                step_id: stepId,
                count: 10,
                error_count: 3,
                status_counts: { "200": 7, "500": 3 },
              },
              {
                ts_second: 101,
                step_id: stepId,
                count: 5,
                error_count: 1,
                status_counts: { "200": 4, "500": 1 },
              },
            ],
          }),
        );
      }
      if (url.endsWith("/api/scenarios/S1")) {
        return Promise.resolve(
          jsonResponse({
            id: "S1",
            name: "token-auth",
            yaml,
            version: 1,
            created_at: 1,
            updated_at: 1,
            group: null,
          }),
        );
      }
      return Promise.resolve(jsonResponse({}, 404));
    });

    renderWithRouter("R3");

    const stepsRegion = await screen.findByRole("region", { name: /스텝/ });
    expect(stepsRegion).toHaveTextContent("login");
    expect(stepsRegion).toHaveTextContent("POST");
    expect(stepsRegion).toHaveTextContent("${BASE_URL}/login");
    expect(stepsRegion).toHaveTextContent("15"); // total count
    expect(stepsRegion).toHaveTextContent("4"); // total errors
  });
});

describe("RunDetailPage — retry (A1)", () => {
  function mockTerminalRun(profileExtra: Record<string, unknown> = {}) {
    fetchMock.mockImplementation((url: string, init?: RequestInit) => {
      if (url.endsWith("/api/runs/R1") && (!init || init.method !== "POST")) {
        return Promise.resolve(
          jsonResponse({
            id: "R1",
            scenario_id: "S1",
            scenario_yaml: "version: 1\nname: x\nsteps: []\n",
            status: "completed",
            profile: {
              vus: 6,
              ramp_up_seconds: 0,
              duration_seconds: 5,
              loop_breakdown_cap: 256,
              ...profileExtra,
            },
            env: { TOKEN: "abc" },
            started_at: 1,
            ended_at: 2,
            created_at: 1,
            label: "이전 라벨",
          }),
        );
      }
      if (url.endsWith("/api/runs/R1/metrics")) {
        return Promise.resolve(jsonResponse({ run_id: "R1", windows: [] }));
      }
      if (url.endsWith("/api/runs/R1/report")) {
        return Promise.resolve(jsonResponse({}, 404));
      }
      if (url.endsWith("/api/scenarios/S1")) {
        return Promise.resolve(
          jsonResponse({
            id: "S1",
            name: "x",
            yaml: "version: 1\nname: x\nsteps: []\n",
            version: 1,
            created_at: 1,
            updated_at: 1,
            group: null,
          }),
        );
      }
      if (url.endsWith("/api/runs") && init?.method === "POST") {
        return Promise.resolve(
          jsonResponse(
            {
              id: "R2",
              scenario_id: "S1",
              scenario_yaml: "version: 1\nname: x\nsteps: []\n",
              status: "pending",
              profile: { vus: 6, ramp_up_seconds: 0, duration_seconds: 5, loop_breakdown_cap: 256 },
              env: { TOKEN: "abc" },
              started_at: null,
              ended_at: null,
              created_at: 3,
            },
            201,
          ),
        );
      }
      return Promise.resolve(jsonResponse({}, 404));
    });
  }

  it("'동일 설정 즉시 재실행' POSTs createRun with this run's profile + env", async () => {
    const user = userEvent.setup();
    mockTerminalRun();
    renderWithRouter("R1");
    await user.click(await screen.findByRole("button", { name: "동일 설정 즉시 재실행" }));
    await waitFor(() => {
      const posted = fetchMock.mock.calls.find(
        ([u, i]) => String(u).endsWith("/api/runs") && (i as RequestInit)?.method === "POST",
      );
      expect(posted).toBeTruthy();
      const body = JSON.parse((posted![1] as RequestInit).body as string);
      expect(body.profile.vus).toBe(6);
      expect(body.env).toEqual({ TOKEN: "abc" });
      // fold-in (Task 6 리뷰): 즉시재실행 승계 — 원본 run의 label이 페이로드에 실린다.
      expect(body.label).toBe("이전 라벨");
    });
  });

  it("immediate_rerun_keeps_setup_share", async () => {
    const user = userEvent.setup();
    mockTerminalRun({ setup_share: "once" });
    renderWithRouter("R1");
    await user.click(await screen.findByRole("button", { name: "동일 설정 즉시 재실행" }));
    await waitFor(() => {
      const posted = fetchMock.mock.calls.find(
        ([u, i]) => String(u).endsWith("/api/runs") && (i as RequestInit)?.method === "POST",
      );
      expect(posted).toBeTruthy();
      const body = JSON.parse((posted![1] as RequestInit).body as string);
      expect(body.profile.setup_share).toBe("once");
    });
  });

  it("'동일 설정 즉시 재실행'은 응답 시간 기준을 적어 보낸다 — 기준 없는 run은 header, body인 run은 body", async () => {
    for (const [basis, expected] of [
      [undefined, "header"],
      ["body", "body"],
    ] as const) {
      const user = userEvent.setup();
      fetchMock.mockReset();
      mockTerminalRun(basis ? { latency_basis: basis } : {});
      const { unmount } = renderWithRouter("R1");
      await user.click(await screen.findByRole("button", { name: "동일 설정 즉시 재실행" }));
      await waitFor(() => {
        const posted = fetchMock.mock.calls.find(
          ([u, i]) => String(u).endsWith("/api/runs") && (i as RequestInit)?.method === "POST",
        );
        expect(posted).toBeTruthy();
        const body = JSON.parse((posted![1] as RequestInit).body as string);
        expect(body.profile.latency_basis).toBe(expected);
      });
      unmount();
    }
  });

  it("좁은 화면에서 머리 줄이 줄바꿈된다 — 표지·버튼 묶음이 화면 밖으로 밀리지 않게", async () => {
    // jsdom은 레이아웃이 0이라 클래스만 본다. 실측(400px: 가로 넘침 0)은 라이브에서.
    mockTerminalRun();
    renderWithRouter("R1");
    const btn = await screen.findByRole("button", { name: "동일 설정 즉시 재실행" });
    const actions = btn.closest("div.flex") as HTMLElement;
    const header = actions.parentElement as HTMLElement;
    expect(header).toHaveClass("flex-wrap");
    const titleGroup = header.firstElementChild as HTMLElement;
    expect(titleGroup).not.toBe(actions);
    expect(titleGroup).toHaveClass("flex-wrap");
  });

  it("shows a '다시 실행' link to the run list with ?retry", async () => {
    mockTerminalRun();
    renderWithRouter("R1");
    const link = await screen.findByRole("link", { name: "다시 실행" });
    expect(link).toHaveAttribute("href", "/scenarios/S1/runs?retry=R1");
  });

  it("breadcrumb 에 실행 목록 링크가 있다", async () => {
    mockTerminalRun();
    renderWithRouter("R1");
    // wait for page to load
    await screen.findByRole("button", { name: "동일 설정 즉시 재실행" });
    const bc = screen.getByRole("navigation", { name: ko.breadcrumb.ariaLabel });
    expect(within(bc).getByRole("link", { name: "실행 목록" })).toHaveAttribute(
      "href",
      "/scenarios/S1/runs",
    );
  });
});

describe("RunDetailPage — save preset (A2)", () => {
  it("saves the run's profile+env as a preset via prompt", async () => {
    const user = userEvent.setup();
    const promptSpy = vi.spyOn(window, "prompt").mockReturnValue("from-run");
    fetchMock.mockImplementation((url: string, init?: RequestInit) => {
      if (url.endsWith("/api/scenarios/S1/presets") && init?.method === "POST") {
        return Promise.resolve(
          jsonResponse(
            {
              id: "P1",
              scenario_id: "S1",
              name: "from-run",
              profile: {
                vus: 6,
                duration_seconds: 12,
                ramp_up_seconds: 0,
                loop_breakdown_cap: 256,
              },
              env: { TOKEN: "abc" },
              created_at: 1,
              updated_at: 1,
            },
            201,
          ),
        );
      }
      if (url.endsWith("/api/runs/R1/metrics")) {
        return Promise.resolve(jsonResponse({ run_id: "R1", windows: [] }));
      }
      if (url.endsWith("/api/runs/R1/report")) {
        return Promise.resolve(jsonResponse({}, 404));
      }
      if (url.endsWith("/api/runs/R1")) {
        return Promise.resolve(
          jsonResponse({
            id: "R1",
            scenario_id: "S1",
            scenario_yaml: "version: 1\nname: x\nsteps: []\n",
            status: "completed",
            profile: { vus: 6, ramp_up_seconds: 0, duration_seconds: 12, loop_breakdown_cap: 256 },
            env: { TOKEN: "abc" },
            started_at: 1,
            ended_at: 2,
            created_at: 1,
          }),
        );
      }
      if (url.endsWith("/api/scenarios/S1")) {
        return Promise.resolve(
          jsonResponse({
            id: "S1",
            name: "x",
            yaml: "version: 1\nname: x\nsteps: []\n",
            version: 1,
            created_at: 1,
            updated_at: 1,
            group: null,
          }),
        );
      }
      return Promise.resolve(jsonResponse({}, 404));
    });
    renderWithRouter("R1");

    await user.click(await screen.findByRole("button", { name: "프리셋으로 저장" }));

    await waitFor(() => {
      const post = fetchMock.mock.calls.find(
        ([u, i]) =>
          String(u).endsWith("/api/scenarios/S1/presets") && (i as RequestInit)?.method === "POST",
      );
      expect(post).toBeTruthy();
      const body = JSON.parse((post![1] as RequestInit).body as string);
      expect(body.name).toBe("from-run");
      expect(body.profile.vus).toBe(6);
      expect(body.env).toEqual({ TOKEN: "abc" });
    });
    promptSpy.mockRestore();
  });

  it("prompt cancel (null) → no POST fired", async () => {
    const user = userEvent.setup();
    const promptSpy = vi.spyOn(window, "prompt").mockReturnValue(null);
    fetchMock.mockImplementation((url: string, init?: RequestInit) => {
      if (url.endsWith("/api/scenarios/S1/presets") && init?.method === "POST") {
        return Promise.resolve(jsonResponse({ id: "P1" }, 201));
      }
      if (url.endsWith("/api/runs/R1/metrics")) {
        return Promise.resolve(jsonResponse({ run_id: "R1", windows: [] }));
      }
      if (url.endsWith("/api/runs/R1/report")) {
        return Promise.resolve(jsonResponse({}, 404));
      }
      if (url.endsWith("/api/runs/R1")) {
        return Promise.resolve(
          jsonResponse({
            id: "R1",
            scenario_id: "S1",
            scenario_yaml: "version: 1\nname: x\nsteps: []\n",
            status: "completed",
            profile: { vus: 6, ramp_up_seconds: 0, duration_seconds: 12, loop_breakdown_cap: 256 },
            env: { TOKEN: "abc" },
            started_at: 1,
            ended_at: 2,
            created_at: 1,
          }),
        );
      }
      if (url.endsWith("/api/scenarios/S1")) {
        return Promise.resolve(
          jsonResponse({
            id: "S1",
            name: "x",
            yaml: "version: 1\nname: x\nsteps: []\n",
            version: 1,
            created_at: 1,
            updated_at: 1,
            group: null,
          }),
        );
      }
      return Promise.resolve(jsonResponse({}, 404));
    });
    renderWithRouter("R1");

    const btn = await screen.findByRole("button", { name: "프리셋으로 저장" });
    await user.click(btn);

    // Button remains present/enabled — use it as a settled signal.
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "프리셋으로 저장" })).toBeInTheDocument(),
    );

    const post = fetchMock.mock.calls.find(
      ([u, i]) =>
        String(u).endsWith("/api/scenarios/S1/presets") && (i as RequestInit)?.method === "POST",
    );
    expect(post).toBeFalsy();
    promptSpy.mockRestore();
  });

  it("server 409 → error banner shown", async () => {
    const user = userEvent.setup();
    const promptSpy = vi.spyOn(window, "prompt").mockReturnValue("dup");
    fetchMock.mockImplementation((url: string, init?: RequestInit) => {
      if (url.endsWith("/api/scenarios/S1/presets") && init?.method === "POST") {
        return Promise.resolve(jsonResponse({ error: "같은 이름의 프리셋이 이미 있습니다" }, 409));
      }
      if (url.endsWith("/api/runs/R1/metrics")) {
        return Promise.resolve(jsonResponse({ run_id: "R1", windows: [] }));
      }
      if (url.endsWith("/api/runs/R1/report")) {
        return Promise.resolve(jsonResponse({}, 404));
      }
      if (url.endsWith("/api/runs/R1")) {
        return Promise.resolve(
          jsonResponse({
            id: "R1",
            scenario_id: "S1",
            scenario_yaml: "version: 1\nname: x\nsteps: []\n",
            status: "completed",
            profile: { vus: 6, ramp_up_seconds: 0, duration_seconds: 12, loop_breakdown_cap: 256 },
            env: { TOKEN: "abc" },
            started_at: 1,
            ended_at: 2,
            created_at: 1,
          }),
        );
      }
      if (url.endsWith("/api/scenarios/S1")) {
        return Promise.resolve(
          jsonResponse({
            id: "S1",
            name: "x",
            yaml: "version: 1\nname: x\nsteps: []\n",
            version: 1,
            created_at: 1,
            updated_at: 1,
            group: null,
          }),
        );
      }
      return Promise.resolve(jsonResponse({}, 404));
    });
    renderWithRouter("R1");

    await user.click(await screen.findByRole("button", { name: "프리셋으로 저장" }));

    expect(await screen.findByText(/프리셋 저장 실패/)).toBeInTheDocument();
    // pin: preset-save error box is reachable via role="alert" (Callout role preservation)
    expect(
      screen.getAllByRole("alert").some((a) => a.textContent?.includes("프리셋 저장 실패")),
    ).toBe(true);
    promptSpy.mockRestore();
  });
});

// ---------------------------------------------------------------------------
// §7.4 stalled-running banner
// ---------------------------------------------------------------------------

function makeRunningRun(startedAt: number) {
  return {
    id: "SR1",
    scenario_id: "S1",
    scenario_yaml: "version: 1\nname: t\nsteps: []\n",
    status: "running",
    profile: { vus: 1, ramp_up_seconds: 0, duration_seconds: 30 },
    env: {},
    started_at: startedAt,
    ended_at: null,
    created_at: startedAt,
  };
}

function mockRunningApi(startedAt: number, windowsCount = 0) {
  fetchMock.mockImplementation((url: string) => {
    if (url.endsWith("/api/runs/SR1")) {
      return Promise.resolve(jsonResponse(makeRunningRun(startedAt)));
    }
    if (url.endsWith("/api/runs/SR1/metrics")) {
      const windows =
        windowsCount > 0
          ? [
              {
                ts_second: Math.floor(Date.now() / 1000),
                step_id: "step1",
                count: 5,
                error_count: 0,
                status_counts: { "200": 5 },
              },
            ]
          : [];
      return Promise.resolve(jsonResponse({ run_id: "SR1", windows }));
    }
    return Promise.resolve(jsonResponse({}, 404));
  });
}

describe("RunDetailPage — stalled running banner (§7.4)", () => {
  it("running + 15초 경과 + 요청 0건이면 진단 배너가 뜬다", async () => {
    mockRunningApi(Date.now() - 20_000, 0);
    renderWithRouter("SR1");
    expect(await screen.findByText(/워커가 시작하지 못했을 수 있습니다/)).toBeInTheDocument();
    // pin: startup stall banner is role="status" (Callout role preservation)
    expect(screen.getByRole("status")).toHaveTextContent(/워커가 시작하지 못했을/);
  });

  it("요청이 있으면 진단 배너가 안 뜬다", async () => {
    mockRunningApi(Date.now() - 20_000, 1);
    renderWithRouter("SR1");
    // Wait for page render to settle (metrics windows section visible)
    await screen.findByRole("heading", { name: /메트릭 윈도우/ });
    expect(screen.queryByText(/워커가 시작하지 못했을/)).toBeNull();
    expect(screen.queryByText(/진행 없음/)).toBeNull();
  });

  it("15초 미만이면 진단 배너가 안 뜬다", async () => {
    mockRunningApi(Date.now() - 3_000, 0);
    renderWithRouter("SR1");
    // Wait for page render to settle
    await screen.findByRole("heading", { name: /메트릭 윈도우/ });
    expect(screen.queryByText(/워커가 시작하지 못했을/)).toBeNull();
  });

  it("metrics 응답 도착 전(로딩 중)엔 경과해도 배너가 안 뜬다", async () => {
    // "요청 0건" = 기록된 0건이지 미수신이 아님 — 응답 RTT 동안의 false-positive 플래시 방지
    fetchMock.mockImplementation((url: string) => {
      if (url.endsWith("/api/runs/SR1")) {
        return Promise.resolve(jsonResponse(makeRunningRun(Date.now() - 20_000)));
      }
      if (url.endsWith("/api/runs/SR1/metrics")) {
        return new Promise(() => {}); // 응답 미도착 상태 고정
      }
      return Promise.resolve(jsonResponse({}, 404));
    });
    renderWithRouter("SR1");
    await screen.findByRole("heading", { name: /메트릭 윈도우/ });
    expect(screen.queryByText(/워커가 시작하지 못했을/)).toBeNull();
  });
});

describe("RunDetailPage — report on terminal", () => {
  it("mounts ReportView when status is completed and report loaded; hides Metric windows", async () => {
    const reportBundle = {
      run: {
        id: "R9",
        scenario_id: "S9",
        status: "completed",
        profile: { vus: 1, ramp_up_seconds: 0, duration_seconds: 2 },
        env: {},
        started_at: 100,
        ended_at: 102,
        created_at: 99,
      },
      scenario_yaml: "version: 1\nname: x\ncookie_jar: auto\nvariables: {}\nsteps: []\n",
      summary: {
        count: 10,
        errors: 0,
        rps: 5.0,
        duration_seconds: 2,
        mean_ms: 15,
        p50_ms: 10,
        p95_ms: 20,
        p99_ms: 30,
      },
      windows: [],
      steps: [],
      status_distribution: { "200": 10 },
      dropped: 0,
    };
    fetchMock.mockImplementation((url: string) => {
      if (url.endsWith("/api/runs/R9")) {
        return Promise.resolve(
          jsonResponse({
            id: "R9",
            scenario_id: "S9",
            scenario_yaml: reportBundle.scenario_yaml,
            status: "completed",
            profile: { vus: 1, ramp_up_seconds: 0, duration_seconds: 2 },
            env: {},
            started_at: 100,
            ended_at: 102,
            created_at: 99,
          }),
        );
      }
      if (url.endsWith("/api/runs/R9/metrics")) {
        return Promise.resolve(jsonResponse({ run_id: "R9", windows: [] }));
      }
      if (url.endsWith("/api/runs/R9/report")) {
        return Promise.resolve(jsonResponse(reportBundle));
      }
      if (url.endsWith("/api/scenarios/S9")) {
        return Promise.resolve(
          jsonResponse({
            id: "S9",
            name: "x",
            yaml: reportBundle.scenario_yaml,
            version: 1,
            created_at: 1,
            updated_at: 1,
            group: null,
          }),
        );
      }
      return Promise.resolve(jsonResponse({}, 404));
    });
    renderWithRouter("R9");
    await screen.findByRole("region", { name: /리포트 요약/ });
    // The live "Metric windows" header should not be present in report mode.
    expect(screen.queryByText(/메트릭 윈도우/)).toBeNull();
    expect(JSON.parse(window.localStorage.getItem("handicap.onboarding.v1")!)).toMatchObject({
      reportViewed: true,
    });
  });

  it("does NOT fetch /report while status is running", async () => {
    fetchMock.mockImplementation((url: string) => {
      if (url.endsWith("/api/runs/R10")) {
        return Promise.resolve(
          jsonResponse({
            id: "R10",
            scenario_id: "S9",
            scenario_yaml: "version: 1\nname: t\nsteps: []\n",
            status: "running",
            profile: { vus: 1, ramp_up_seconds: 0, duration_seconds: 30 },
            env: {},
            started_at: 100,
            ended_at: null,
            created_at: 99,
          }),
        );
      }
      if (url.endsWith("/api/runs/R10/metrics")) {
        return Promise.resolve(jsonResponse({ run_id: "R10", windows: [] }));
      }
      return Promise.resolve(jsonResponse({}, 404));
    });
    renderWithRouter("R10");
    await screen.findByRole("heading", { name: /메트릭 윈도우/ });
    const reportCalls = fetchMock.mock.calls.filter(
      (c) => typeof c[0] === "string" && c[0].endsWith("/api/runs/R10/report"),
    );
    expect(reportCalls.length).toBe(0);
    expect(window.localStorage.getItem("handicap.onboarding.v1")).toBeNull();
  });

  it("surfaces report fetch error as an alert when terminal", async () => {
    fetchMock.mockImplementation((url: string) => {
      if (url.endsWith("/api/runs/R11")) {
        return Promise.resolve(
          jsonResponse({
            id: "R11",
            scenario_id: "S9",
            scenario_yaml: "version: 1\nname: t\nsteps: []\n",
            status: "completed",
            profile: { vus: 1, ramp_up_seconds: 0, duration_seconds: 2 },
            env: {},
            started_at: 100,
            ended_at: 102,
            created_at: 99,
          }),
        );
      }
      if (url.endsWith("/api/runs/R11/metrics")) {
        return Promise.resolve(jsonResponse({ run_id: "R11", windows: [] }));
      }
      if (url.endsWith("/api/runs/R11/report")) {
        return Promise.resolve(jsonResponse({ error: "boom" }, 500));
      }
      return Promise.resolve(jsonResponse({}, 404));
    });
    renderWithRouter("R11");
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(/리포트 로드 실패/);
    expect(alert).toHaveTextContent(/boom/);
    // Live sections still render as fallback so the page isn't blank.
    expect(screen.getByRole("heading", { name: /메트릭 윈도우/ })).toBeInTheDocument();
  });

  it("shows failed-run message as role=alert (Callout pin)", async () => {
    fetchMock.mockImplementation((url: string) => {
      if (url.endsWith("/api/runs/FI1")) {
        return Promise.resolve(
          jsonResponse({
            id: "FI1",
            scenario_id: "S9",
            scenario_yaml: "version: 1\nname: t\nsteps: []\n",
            status: "failed",
            profile: { vus: 1, ramp_up_seconds: 0, duration_seconds: 2 },
            env: {},
            started_at: 1,
            ended_at: 2,
            created_at: 1,
            message: "worker exited unexpectedly",
          }),
        );
      }
      if (url.endsWith("/api/runs/FI1/metrics")) {
        return Promise.resolve(jsonResponse({ run_id: "FI1", windows: [] }));
      }
      return Promise.resolve(jsonResponse({}, 404));
    });
    renderWithRouter("FI1");
    // pin: failed-run message box is reachable via role="alert" (Callout role preservation)
    // Note: report fetch 404 → second alert; use findAllByRole to handle both.
    const alerts = await screen.findAllByRole("alert");
    expect(alerts.some((a) => a.textContent?.includes("실패 사유"))).toBe(true);
  });

  function mockAborted(message: string | null) {
    fetchMock.mockImplementation((url: string) => {
      if (url.endsWith("/api/runs/AB1")) {
        return Promise.resolve(
          jsonResponse({
            id: "AB1",
            scenario_id: "S9",
            scenario_yaml: "version: 1\nname: t\nsteps: []\n",
            status: "aborted",
            profile: { vus: 1, ramp_up_seconds: 0, duration_seconds: 2 },
            env: {},
            started_at: 1,
            ended_at: 2,
            created_at: 1,
            message,
          }),
        );
      }
      if (url.endsWith("/api/runs/AB1/metrics")) {
        return Promise.resolve(jsonResponse({ run_id: "AB1", windows: [] }));
      }
      return Promise.resolve(jsonResponse({}, 404));
    });
  }

  it("shows aborted-run reason", async () => {
    const msg = "worker w0 stopped mid-run — run aborted (other workers stopped)";
    mockAborted(msg);
    renderWithRouter("AB1");
    expect(await screen.findByText(/중단 사유/)).toBeInTheDocument();
    expect(screen.getByText(new RegExp(msg.replace(/[()]/g, "\\$&")))).toBeInTheDocument();
  });

  it("hides aborted reason when message is null", async () => {
    mockAborted(null);
    renderWithRouter("AB1");
    await screen.findAllByRole("alert"); // report 404 settles
    expect(screen.queryByText(/중단 사유/)).toBeNull();
  });
});

describe("RunDetailPage — mid-run stall banner (G1b)", () => {
  // 요청이 흘렀는데 마지막 메트릭이 오래된(ts_second stale) running run을 mock.
  function mockMidRunApi(lastTsSecond: number) {
    let phase = "running";
    fetchMock.mockImplementation((url: string, init?: RequestInit) => {
      if (url.endsWith("/api/runs/MR1") && (!init || init.method !== "POST")) {
        return Promise.resolve(
          jsonResponse({
            id: "MR1",
            scenario_id: "S1",
            scenario_yaml: "version: 1\nname: t\nsteps: []\n",
            status: phase,
            profile: { vus: 1, ramp_up_seconds: 0, duration_seconds: 600 },
            env: {},
            started_at: Date.now() - 300_000,
            ended_at: null,
            created_at: Date.now() - 300_000,
          }),
        );
      }
      if (url.endsWith("/api/runs/MR1/metrics")) {
        return Promise.resolve(
          jsonResponse({
            run_id: "MR1",
            windows: [
              {
                ts_second: lastTsSecond,
                step_id: "step1",
                count: 5,
                error_count: 0,
                status_counts: { "200": 5 },
              },
            ],
          }),
        );
      }
      if (url.endsWith("/api/runs/MR1/abort") && init?.method === "POST") {
        phase = "aborted";
        return Promise.resolve(jsonResponse({}));
      }
      return Promise.resolve(jsonResponse({}, 404));
    });
  }

  it("마지막 메트릭이 임계 초과로 오래되면 정지-의심 배너가 뜬다", async () => {
    mockMidRunApi(Math.floor(Date.now() / 1000) - 130); // 침묵 ~130초 > 120
    renderWithRouter("MR1");
    expect(await screen.findByText(/진행 없음/)).toBeInTheDocument();
  });

  it("최근 메트릭이면 정지-의심 배너가 안 뜬다", async () => {
    mockMidRunApi(Math.floor(Date.now() / 1000) - 2); // 침묵 ~2초 < 120
    renderWithRouter("MR1");
    await screen.findByRole("heading", { name: /메트릭 윈도우/ });
    expect(screen.queryByText(/진행 없음/)).toBeNull();
  });

  it("배너의 [중단] 버튼이 abort를 호출한다", async () => {
    const user = userEvent.setup();
    mockMidRunApi(Math.floor(Date.now() / 1000) - 130);
    renderWithRouter("MR1");
    const text = await screen.findByText(/진행 없음/);
    // 헤더에도 "중단" 버튼이 있으므로 배너 영역 안에서만 스코프(R1).
    const banner = text.closest('[role="status"]') as HTMLElement;
    const stopBtn = within(banner).getByRole("button", { name: ko.common.abort });
    await user.click(stopBtn);
    await waitFor(() => {
      expect(
        fetchMock.mock.calls.some(
          ([url, init]) =>
            typeof url === "string" &&
            url.endsWith("/api/runs/MR1/abort") &&
            (init as RequestInit | undefined)?.method === "POST",
        ),
      ).toBe(true);
    });
  });
});

// ---------------------------------------------------------------------------
// 곡선 run VU 표시 (R1/R7) — raw 섹션은 running(non-terminal)에서만 렌더
// ---------------------------------------------------------------------------

function makeCurveRunningRun() {
  return {
    id: "CR1",
    scenario_id: "S1",
    scenario_yaml: "version: 1\nname: t\nsteps: []\n",
    status: "running",
    profile: {
      vus: 0,
      ramp_up_seconds: 0,
      duration_seconds: 0,
      vu_stages: [
        { target: 5, duration_seconds: 10 },
        { target: 50, duration_seconds: 20 },
        { target: 2, duration_seconds: 5 },
      ],
    },
    env: {},
    started_at: Date.now(),
    ended_at: null,
    created_at: Date.now(),
  };
}

describe("RunDetailPage — 곡선 run VU 표시 (R1/R7)", () => {
  it("닫힌 곡선 running run: VUs 카드 '최대 50 (곡선)' + raw vu_stages 줄", async () => {
    fetchMock.mockImplementation((url: string) => {
      if (url.endsWith("/api/runs/CR1"))
        return Promise.resolve(jsonResponse(makeCurveRunningRun()));
      if (url.endsWith("/api/runs/CR1/metrics"))
        return Promise.resolve(jsonResponse({ run_id: "CR1", windows: [] }));
      return Promise.resolve(jsonResponse({}, 404));
    });
    renderWithRouter("CR1");
    // 주의: 카드 단언은 정확매치 "최대 50 (곡선)" 유지 — `/최대 50/`로 느슨하게 하면 raw
    // 줄("최대 50 · 3단계")까지 다중매치돼 throw(ui/CLAUDE.md "같은 라벨 여럿" 함정).
    expect(await screen.findByText("최대 50 (곡선)")).toBeInTheDocument();
    expect(screen.getByText(/vu_stages = 최대 50 · 3단계/)).toBeInTheDocument();
  });

  it("고정 VU running run: raw vu_stages 줄 없음", async () => {
    mockRunningApi(Date.now() - 1_000, 1);
    renderWithRouter("SR1");
    await screen.findByRole("heading", { name: /메트릭 윈도우/ });
    expect(screen.queryByText(/vu_stages =/)).toBeNull();
    // 타임아웃 노브 미설정 run: http_timeout/connect_timeout li 둘 다 부재(줄별 게이트 0-diff).
    expect(screen.queryByText(/_timeout = /)).toBeNull();
  });
});

// ---------------------------------------------------------------------------
// 적용 타임아웃 줄별 게이트 — running run raw profile 목록 (US3 보조 관찰)
// ---------------------------------------------------------------------------

describe("RunDetailPage — 적용 타임아웃 줄별 게이트 (US3 보조 관찰)", () => {
  it("실행 중 run의 raw profile 목록: 설정된 타임아웃 노브만 li로 (줄별 게이트)", async () => {
    fetchMock.mockImplementation((url: string) => {
      if (url.endsWith("/api/runs/TOR1"))
        return Promise.resolve(
          jsonResponse({
            id: "TOR1",
            scenario_id: "S1",
            scenario_yaml: "version: 1\nname: t\nsteps: []\n",
            status: "running",
            profile: {
              vus: 1,
              ramp_up_seconds: 0,
              duration_seconds: 30,
              connect_timeout_seconds: 5,
            },
            env: {},
            started_at: Date.now(),
            ended_at: null,
            created_at: Date.now(),
          }),
        );
      if (url.endsWith("/api/runs/TOR1/metrics"))
        return Promise.resolve(jsonResponse({ run_id: "TOR1", windows: [] }));
      return Promise.resolve(jsonResponse({}, 404));
    });
    renderWithRouter("TOR1");
    // http_timeout_seconds: 30 = 기본 → http 줄은 부재해야 한다(줄별 게이트 회귀 가드).
    expect(await screen.findByText("connect_timeout = 5s")).toBeInTheDocument();
    expect(screen.queryByText(/http_timeout =/)).not.toBeInTheDocument();
  });
});

// ---------------------------------------------------------------------------
// PageSection lockstep 단언 (design-system-deep Task 5)
// ---------------------------------------------------------------------------

describe("RunDetailPage — PageSection lockstep", () => {
  it("프로파일 섹션 클래스 통째-교체 lockstep (mb-6 text-sm)", async () => {
    mockRunningApi(Date.now() - 1_000, 1);
    renderWithRouter("SR1");
    expect((await screen.findByRole("region", { name: ko.runDetail.profileLabel })).className).toBe(
      "mb-6 text-sm",
    );
    expect(
      screen.getByRole("heading", { level: 3, name: ko.runDetail.profileTitle }).className,
    ).toBe("text-lg font-semibold mb-2");
  });
});

// A11: ValidityBadge beside Status/Verdict after report loads (US1)
describe("RunDetailPage — ValidityBadge (A11)", () => {
  it("shows ValidityBadge next to Status/Verdict when report carries validity", async () => {
    const reportBundle = {
      run: {
        id: "RV1",
        scenario_id: "SV1",
        status: "completed",
        profile: { vus: 1, ramp_up_seconds: 0, duration_seconds: 2 },
        env: {},
        started_at: 100,
        ended_at: 102,
        created_at: 99,
      },
      scenario_yaml: "version: 1\nname: x\ncookie_jar: auto\nvariables: {}\nsteps: []\n",
      summary: {
        count: 10,
        errors: 0,
        rps: 5.0,
        duration_seconds: 2,
        mean_ms: 15,
        p50_ms: 10,
        p95_ms: 20,
        p99_ms: 30,
      },
      windows: [],
      steps: [],
      status_distribution: { "200": 10 },
      dropped: 0,
      validity: {
        level: "limited",
        reasons: [{ kind: "no_response_validation", severity: "warning" }],
      },
      narrative: {
        can_claim: ["throughput_measured"],
        cannot_claim: ["functional_correctness", "production_identity"],
      },
    };
    fetchMock.mockImplementation((url: string) => {
      if (url.endsWith("/api/runs/RV1")) {
        return Promise.resolve(
          jsonResponse({
            id: "RV1",
            scenario_id: "SV1",
            scenario_yaml: reportBundle.scenario_yaml,
            status: "completed",
            profile: { vus: 1, ramp_up_seconds: 0, duration_seconds: 2 },
            env: {},
            started_at: 100,
            ended_at: 102,
            created_at: 99,
          }),
        );
      }
      if (url.endsWith("/api/runs/RV1/metrics")) {
        return Promise.resolve(jsonResponse({ run_id: "RV1", windows: [] }));
      }
      if (url.endsWith("/api/runs/RV1/report")) {
        return Promise.resolve(jsonResponse(reportBundle));
      }
      if (url.endsWith("/api/scenarios/SV1")) {
        return Promise.resolve(
          jsonResponse({
            id: "SV1",
            name: "x",
            yaml: reportBundle.scenario_yaml,
            version: 1,
            created_at: 1,
            updated_at: 1,
            group: null,
          }),
        );
      }
      return Promise.resolve(jsonResponse({}, 404));
    });
    renderWithRouter("RV1");
    // completed emerald StatusBadge stays; ValidityBadge appears beside it
    expect(await screen.findByText("completed")).toBeInTheDocument();
    expect(await screen.findByText(ko.validity.level.limited)).toBeInTheDocument();
    expect(screen.getByRole("region", { name: ko.validity.bannerAria })).toBeInTheDocument();
  });

  it("does not show ValidityBadge when report omits validity (old report)", async () => {
    const reportBundle = {
      run: {
        id: "RV0",
        scenario_id: "SV0",
        status: "completed",
        profile: { vus: 1, ramp_up_seconds: 0, duration_seconds: 2 },
        env: {},
        started_at: 100,
        ended_at: 102,
        created_at: 99,
      },
      scenario_yaml: "version: 1\nname: x\ncookie_jar: auto\nvariables: {}\nsteps: []\n",
      summary: {
        count: 10,
        errors: 0,
        rps: 5.0,
        duration_seconds: 2,
        mean_ms: 15,
        p50_ms: 10,
        p95_ms: 20,
        p99_ms: 30,
      },
      windows: [],
      steps: [],
      status_distribution: { "200": 10 },
      dropped: 0,
    };
    fetchMock.mockImplementation((url: string) => {
      if (url.endsWith("/api/runs/RV0")) {
        return Promise.resolve(
          jsonResponse({
            id: "RV0",
            scenario_id: "SV0",
            scenario_yaml: reportBundle.scenario_yaml,
            status: "completed",
            profile: { vus: 1, ramp_up_seconds: 0, duration_seconds: 2 },
            env: {},
            started_at: 100,
            ended_at: 102,
            created_at: 99,
          }),
        );
      }
      if (url.endsWith("/api/runs/RV0/metrics")) {
        return Promise.resolve(jsonResponse({ run_id: "RV0", windows: [] }));
      }
      if (url.endsWith("/api/runs/RV0/report")) {
        return Promise.resolve(jsonResponse(reportBundle));
      }
      if (url.endsWith("/api/scenarios/SV0")) {
        return Promise.resolve(
          jsonResponse({
            id: "SV0",
            name: "x",
            yaml: reportBundle.scenario_yaml,
            version: 1,
            created_at: 1,
            updated_at: 1,
            group: null,
          }),
        );
      }
      return Promise.resolve(jsonResponse({}, 404));
    });
    renderWithRouter("RV0");
    await screen.findByRole("region", { name: /리포트 요약/ });
    expect(screen.queryByText(ko.validity.level.ok)).toBeNull();
    expect(screen.queryByText(ko.validity.level.limited)).toBeNull();
    expect(screen.queryByText(ko.validity.level.suspect)).toBeNull();
  });
});

// a11y-bundle C2: FAIL popover가 열려도 h2 접근명은 오염되지 않는다 (US4)
describe("RunDetailPage — heading과 배지 분리 (a11y-bundle C2)", () => {
  it("FAIL popover 열림 상태에서 h2 접근명 = '실행 RV2' (배지·미달 기준 미합류)", async () => {
    const reportBundle = {
      run: {
        id: "RV2",
        scenario_id: "SV2",
        status: "completed",
        profile: { vus: 1, ramp_up_seconds: 0, duration_seconds: 2 },
        env: {},
        started_at: 100,
        ended_at: 102,
        created_at: 99,
      },
      scenario_yaml: "version: 1\nname: x\ncookie_jar: auto\nvariables: {}\nsteps: []\n",
      summary: {
        count: 10,
        errors: 0,
        rps: 5.0,
        duration_seconds: 2,
        mean_ms: 15,
        p50_ms: 10,
        p95_ms: 250,
        p99_ms: 300,
      },
      windows: [],
      steps: [],
      status_distribution: { "200": 10 },
      dropped: 0,
      verdict: {
        passed: false,
        criteria: [
          { metric: "p95_ms", direction: "max", threshold: 100, actual: 250, passed: false },
        ],
      },
    };
    fetchMock.mockImplementation((url: string) => {
      if (url.endsWith("/api/runs/RV2")) {
        return Promise.resolve(
          jsonResponse({
            id: "RV2",
            scenario_id: "SV2",
            scenario_yaml: reportBundle.scenario_yaml,
            status: "completed",
            profile: { vus: 1, ramp_up_seconds: 0, duration_seconds: 2 },
            env: {},
            started_at: 100,
            ended_at: 102,
            created_at: 99,
          }),
        );
      }
      if (url.endsWith("/api/runs/RV2/metrics")) {
        return Promise.resolve(jsonResponse({ run_id: "RV2", windows: [] }));
      }
      if (url.endsWith("/api/runs/RV2/report")) {
        return Promise.resolve(jsonResponse(reportBundle));
      }
      if (url.endsWith("/api/scenarios/SV2")) {
        return Promise.resolve(
          jsonResponse({
            id: "SV2",
            name: "x",
            yaml: reportBundle.scenario_yaml,
            version: 1,
            created_at: 1,
            updated_at: 1,
            group: null,
          }),
        );
      }
      return Promise.resolve(jsonResponse({}, 404));
    });
    const user = userEvent.setup();
    renderWithRouter("RV2");

    const failBtn = await screen.findByRole("button", { name: ko.report.verdictFail });
    await user.click(failBtn);
    // popover가 실제로 열렸음을 먼저 양성 단언 — 닫힌 상태의 accname 검사는 공허(spec §4)
    expect(screen.getByText(ko.report.failReasonTitle)).toBeInTheDocument();

    const h2 = screen.getByRole("heading", { level: 2, name: new RegExp(ko.runDetail.heading) });
    // run-identity: h2 스팬이 raw id 앞8자(#RV2 였던 예전 `r.id.slice(0,8)`)가 아니라
    // runShortLabel(=#끝6자, "RV2"는 6자 미만이라 전체가 그대로 꼬리)로 축약 통일됐다.
    expect(h2).toHaveAccessibleName(`${ko.runDetail.heading} #RV2`);
  });
});

describe("RunDetailPage — 라이브 궤적 섹션", () => {
  const liveWindows = [
    { ts_second: 100, step_id: "s1", count: 3, error_count: 0, status_counts: {} },
    { ts_second: 100, step_id: "s2", count: 2, error_count: 1, status_counts: {} },
    { ts_second: 101, step_id: "s1", count: 4, error_count: 0, status_counts: {} },
  ];

  function mockRun(status: string, windows: unknown[], report?: { body: unknown; status: number }) {
    fetchMock.mockImplementation((url: string, init?: RequestInit) => {
      if (url.endsWith("/api/runs/R7") && (!init || init.method !== "POST")) {
        return Promise.resolve(
          jsonResponse({
            id: "R7",
            scenario_id: "S7",
            scenario_yaml: "version: 1\nname: t\nsteps: []\n",
            status,
            profile: { vus: 1, ramp_up_seconds: 0, duration_seconds: 5 },
            env: {},
            started_at: 1,
            ended_at: null,
            created_at: 1,
          }),
        );
      }
      if (url.endsWith("/api/runs/R7/metrics")) {
        return Promise.resolve(jsonResponse({ run_id: "R7", windows }));
      }
      if (url.endsWith("/api/runs/R7/report") && report) {
        return Promise.resolve(jsonResponse(report.body, report.status));
      }
      return Promise.resolve(jsonResponse({}, 404));
    });
  }

  it("① running + windows(2초 이상) → 섹션과 차트 region 2개가 보인다", async () => {
    mockRun("running", liveWindows);
    renderWithRouter("R7");
    const section = await screen.findByRole("region", { name: ko.runDetail.liveSectionTitle });
    expect(
      within(section).getByRole("region", {
        name: ko.report.timeSeriesAria(ko.report.timeSeriesRequests),
      }),
    ).toBeInTheDocument();
    expect(
      within(section).getByRole("region", {
        name: ko.report.timeSeriesAria(ko.report.timeSeriesErrors),
      }),
    ).toBeInTheDocument();
  });

  it("④ running + windows 없음 → 섹션 미렌더", async () => {
    mockRun("running", []);
    renderWithRouter("R7");
    await screen.findByText(ko.runDetail.waitingFirstBatch);
    expect(
      screen.queryByRole("region", { name: ko.runDetail.liveSectionTitle }),
    ).not.toBeInTheDocument();
  });

  it("③ terminal + report 에러 + windows → 섹션이 남는다 (N4 수명 핀)", async () => {
    mockRun("failed", liveWindows, { body: { error: "boom" }, status: 500 });
    renderWithRouter("R7");
    await screen.findByRole("region", { name: ko.runDetail.liveSectionTitle });
  });

  it("② terminal + report 적재 → 섹션 미렌더 (삼항 밖 호이스팅을 잡는 배치 이빨)", async () => {
    // 기존 :585-611 reportBundle 리터럴 기반 (id만 R7/S7).
    const reportBundle = {
      run: {
        id: "R7",
        scenario_id: "S7",
        status: "completed",
        profile: { vus: 1, ramp_up_seconds: 0, duration_seconds: 2 },
        env: {},
        started_at: 100,
        ended_at: 102,
        created_at: 99,
      },
      scenario_yaml: "version: 1\nname: x\ncookie_jar: auto\nvariables: {}\nsteps: []\n",
      summary: {
        count: 10,
        errors: 0,
        rps: 5.0,
        duration_seconds: 2,
        mean_ms: 15,
        p50_ms: 10,
        p95_ms: 20,
        p99_ms: 30,
      },
      windows: [],
      steps: [],
      status_distribution: { "200": 10 },
      dropped: 0,
    };
    fetchMock.mockImplementation((url: string) => {
      if (url.endsWith("/api/runs/R7")) {
        return Promise.resolve(
          jsonResponse({
            id: "R7",
            scenario_id: "S7",
            scenario_yaml: reportBundle.scenario_yaml,
            status: "completed",
            profile: { vus: 1, ramp_up_seconds: 0, duration_seconds: 2 },
            env: {},
            started_at: 100,
            ended_at: 102,
            created_at: 99,
          }),
        );
      }
      if (url.endsWith("/api/runs/R7/metrics")) {
        return Promise.resolve(jsonResponse({ run_id: "R7", windows: liveWindows }));
      }
      if (url.endsWith("/api/runs/R7/report")) {
        return Promise.resolve(jsonResponse(reportBundle));
      }
      return Promise.resolve(jsonResponse({}, 404));
    });
    renderWithRouter("R7");
    await screen.findByRole("region", { name: /리포트 요약/ });
    expect(
      screen.queryByRole("region", { name: ko.runDetail.liveSectionTitle }),
    ).not.toBeInTheDocument();
  });
});

// ---------------------------------------------------------------------------
// run-identity Task 7: 라벨 표시·편집(US4 사후 편집) + 축약 통일(#끝6자) + 설정 요약
// 줄(US6). `renderWithRouter`는 내부 QueryClient를 노출하지 않으므로, invalidate
// 스파이가 필요한 이 블록만 별도 헬퍼로 qc를 함께 반환한다.
// ---------------------------------------------------------------------------

function renderRunDetailWithClient(runId: string) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const utils = render(
    <QueryClientProvider client={qc}>
      <MemoryRouter initialEntries={[`/runs/${runId}`]}>
        <Routes>
          <Route path="/runs/:id" element={<RunDetailPage />} />
        </Routes>
      </MemoryRouter>
    </QueryClientProvider>,
  );
  return { ...utils, qc };
}

describe("RunDetailPage — 라벨 표시·편집 + 축약 통일 + 설정 요약 (Task 7)", () => {
  // 26자 ULID형 id — 앞8자(#01HXXXXX, 구 breadcrumb 축약)와 끝6자(#ABCDEF, 신규
  // runShortLabel)가 서로 달라야 회귀가 판정 가능하다.
  const LONG_ID = "01HXXXXXXXXXXABCDEF";

  function mockRun(id: string, opts: { label?: string | null; profile?: unknown } = {}) {
    let currentLabel = opts.label ?? null;
    fetchMock.mockImplementation((url: string, init?: RequestInit) => {
      if (url.endsWith(`/api/runs/${id}/label`) && init?.method === "PUT") {
        currentLabel = (JSON.parse(init.body as string) as { label: string | null }).label;
        return Promise.resolve(
          jsonResponse({
            id,
            scenario_id: "S1",
            scenario_yaml: "version: 1\nname: t\nsteps: []\n",
            status: "completed",
            profile: opts.profile ?? { vus: 1, ramp_up_seconds: 0, duration_seconds: 5 },
            env: {},
            started_at: 1,
            ended_at: 2,
            created_at: 1,
            label: currentLabel,
          }),
        );
      }
      if (url.endsWith(`/api/runs/${id}`) && (!init || !init.method || init.method === "GET")) {
        return Promise.resolve(
          jsonResponse({
            id,
            scenario_id: "S1",
            scenario_yaml: "version: 1\nname: t\nsteps: []\n",
            status: "completed",
            profile: opts.profile ?? { vus: 1, ramp_up_seconds: 0, duration_seconds: 5 },
            env: {},
            started_at: 1,
            ended_at: 2,
            created_at: 1,
            label: currentLabel,
          }),
        );
      }
      if (url.endsWith(`/api/runs/${id}/metrics`)) {
        return Promise.resolve(jsonResponse({ run_id: id, windows: [] }));
      }
      if (url.endsWith(`/api/runs/${id}/report`)) {
        return Promise.resolve(jsonResponse({}, 404));
      }
      return Promise.resolve(jsonResponse({}, 404));
    });
  }

  it("① breadcrumb: 라벨 있는 run → runDisplayLabel 값(라벨 텍스트)", async () => {
    mockRun(LONG_ID, { label: "커넥션 풀 2배 후" });
    renderRunDetailWithClient(LONG_ID);
    const bc = await screen.findByRole("navigation", { name: ko.breadcrumb.ariaLabel });
    expect(within(bc).getByText("커넥션 풀 2배 후")).toBeInTheDocument();
  });

  it("① breadcrumb: 무라벨 run → #끝6자 (앞8자 `#`+8hex 아님 — 기존 단언 갱신)", async () => {
    mockRun(LONG_ID, { label: null });
    renderRunDetailWithClient(LONG_ID);
    const bc = await screen.findByRole("navigation", { name: ko.breadcrumb.ariaLabel });
    expect(within(bc).getByText("#ABCDEF")).toBeInTheDocument();
    expect(within(bc).queryByText(`#${LONG_ID.slice(0, 8)}`)).toBeNull();
  });

  it("② h2 스팬: #끝6자 (라벨 유무와 무관하게 항상 축약)", async () => {
    mockRun(LONG_ID, { label: "커넥션 풀 2배 후" });
    renderRunDetailWithClient(LONG_ID);
    const h2 = await screen.findByRole("heading", {
      level: 2,
      name: new RegExp(ko.runDetail.heading),
    });
    expect(h2).toHaveTextContent("#ABCDEF");
    expect(h2).not.toHaveTextContent(LONG_ID.slice(0, 8));
  });

  it("③ 라벨 행: 표시 → 연필 클릭 → input → 타이핑+Enter → PUT + invalidate 2키", async () => {
    mockRun("RL1", { label: null });
    const user = userEvent.setup();
    const { qc } = renderRunDetailWithClient("RL1");
    const invalidateSpy = vi.spyOn(qc, "invalidateQueries");

    const editBtn = await screen.findByRole("button", { name: "#RL1 편집" });
    await user.click(editBtn);
    const input = screen.getByRole("textbox", { name: ko.runDetail.labelInputAria });
    await user.type(input, "새 라벨");
    await user.keyboard("{Enter}");

    await waitFor(() => {
      const put = fetchMock.mock.calls.find(
        ([u, i]) =>
          typeof u === "string" &&
          u.endsWith("/api/runs/RL1/label") &&
          (i as RequestInit | undefined)?.method === "PUT",
      );
      expect(put).toBeTruthy();
      expect(JSON.parse((put![1] as RequestInit).body as string)).toEqual({ label: "새 라벨" });
    });

    // invalidate prefix가 runReport까지 도달(spec C24) — 여기선 두 키의 정확한 도달을 핀.
    // M3 fix: 이 두 단언은 PUT 확인(위 waitFor) 후에도 여전히 비동기(mutate의 onSuccess가
    // 별도 마이크로태스크에서 invalidateQueries를 호출)이므로 waitFor 밖의 동기 단언은
    // CI-only flake 클래스(ui/CLAUDE.md "CI-only 간헐 실패" 참고)다.
    await waitFor(() => {
      expect(invalidateSpy).toHaveBeenCalledWith({ queryKey: queryKeys.run("RL1") });
      expect(invalidateSpy).toHaveBeenCalledWith({ queryKey: queryKeys.scenarioRuns("S1") });
    });
  });

  it("③ ESC 취소 — 편집 input이 사라지고 PUT은 호출되지 않는다", async () => {
    mockRun("RL2", { label: null });
    const user = userEvent.setup();
    renderRunDetailWithClient("RL2");

    const editBtn = await screen.findByRole("button", { name: "#RL2 편집" });
    await user.click(editBtn);
    const input = screen.getByRole("textbox", { name: ko.runDetail.labelInputAria });
    await user.type(input, "취소될 라벨");
    await user.keyboard("{Escape}");

    expect(
      screen.queryByRole("textbox", { name: ko.runDetail.labelInputAria }),
    ).not.toBeInTheDocument();
    // 편집이 아니라 표시 상태로 복귀했음을 편집 버튼 재등장으로 확인(다른 값 아님 = 취소 성공).
    expect(await screen.findByRole("button", { name: "#RL2 편집" })).toBeInTheDocument();

    const put = fetchMock.mock.calls.find(
      ([u, i]) =>
        typeof u === "string" &&
        u.endsWith("/api/runs/RL2/label") &&
        (i as RequestInit | undefined)?.method === "PUT",
    );
    expect(put).toBeUndefined();
  });

  it("④ 요약 줄: profileSummary 값 + 렌더 숫자 (US6)", async () => {
    const profile = { vus: 3, ramp_up_seconds: 0, duration_seconds: 45 };
    mockRun("SUM1", { profile });
    renderRunDetailWithClient("SUM1");
    const expected = profileSummary(profile);
    const p = await screen.findByText(expected);
    expect(p.textContent).toContain("3");
    expect(p.textContent).toContain("45");
  });
});

describe("RunDetailPage — 자동 정지 표지", () => {
  const stop = {
    kind: "saturation",
    mode: "two_fails",
    failed_steps: [1, 2],
    decided_step: 2,
    judged_through: 2,
    phase: null,
    decided_at_ms: 1,
    stopped_at_ms: 2,
    emergency: null,
    slot_limited: false,
  };
  function mockRun(over: Record<string, unknown>) {
    fetchMock.mockImplementation((url: string) => {
      if (url.endsWith("/api/runs/R2") || url.endsWith("/api/runs/R2/")) {
        return Promise.resolve(
          jsonResponse({
            id: "R2",
            scenario_id: "S1",
            scenario_yaml: "version: 1\nname: t\nsteps: []\n",
            status: "completed",
            profile: {
              vus: 1,
              ramp_up_seconds: 0,
              duration_seconds: 5,
              stair: {
                targets: [100, 200, 300],
                hold_seconds: 10,
                ramp_seconds: 1,
                discard_seconds: 1,
              },
            },
            env: {},
            started_at: 1,
            ended_at: 2,
            created_at: 1,
            ...over,
          }),
        );
      }
      if (url.endsWith("/api/runs/R2/metrics")) {
        return Promise.resolve(jsonResponse({ run_id: "R2", windows: [] }));
      }
      return Promise.resolve(jsonResponse({}, 404));
    });
  }

  it("shows the badge (sibling of the heading) when completed with a stop record", async () => {
    mockRun({ auto_stop: { stop, suspended_seconds: 0 } });
    renderWithRouter("R2");
    const badge = await screen.findByText(ko.runDetail.autoStopBadge);
    expect(badge).toHaveAttribute("title", "3계단(300 iter/s) 판정 뒤 자동 정지");
    expect(badge.closest("h2")).toBeNull();
  });

  it("hides the badge when only suspended (stop null)", async () => {
    mockRun({ auto_stop: { stop: null, suspended_seconds: 3 } });
    renderWithRouter("R2");
    await screen.findByText(/completed/i);
    expect(screen.queryByText(ko.runDetail.autoStopBadge)).toBeNull();
  });

  it("hides the badge when aborted even with a record", async () => {
    mockRun({ status: "aborted", auto_stop: { stop, suspended_seconds: 0 } });
    renderWithRouter("R2");
    await screen.findByText(/aborted/i);
    expect(screen.queryByText(ko.runDetail.autoStopBadge)).toBeNull();
  });

  it("hides the badge without a record", async () => {
    mockRun({});
    renderWithRouter("R2");
    await screen.findByText(/completed/i);
    expect(screen.queryByText(ko.runDetail.autoStopBadge)).toBeNull();
  });
});

describe("RunDetailPage — 실행 중 계단 패널", () => {
  const liveBody = {
    current_step: 0,
    phase: "measure",
    step_states: ["measuring", "pending"],
    step_reasons: [
      { reasons: [], slot_limited: false, ref_fast: false },
      { reasons: [], slot_limited: false, ref_fast: false },
    ],
    last_ok_step: null,
    next_fail_stops: false,
    emergency_now: null,
    suspended_seconds: 0,
    frozen: false,
    stop: null,
  };
  const stairProfile = {
    vus: 0,
    ramp_up_seconds: 0,
    duration_seconds: 0,
    stair: { targets: [100, 200], hold_seconds: 10, ramp_seconds: 1, discard_seconds: 1 },
  };
  function mockRun(over: Record<string, unknown>) {
    fetchMock.mockImplementation((url: string) => {
      if (url.endsWith("/api/runs/R3")) {
        return Promise.resolve(
          jsonResponse({
            id: "R3",
            scenario_id: "S1",
            scenario_yaml: "version: 1\nname: t\nsteps: []\n",
            status: "running",
            profile: stairProfile,
            env: {},
            started_at: 1,
            ended_at: null,
            created_at: 1,
            ...over,
          }),
        );
      }
      if (url.endsWith("/api/runs/R3/metrics")) {
        return Promise.resolve(jsonResponse({ run_id: "R3", windows: [] }));
      }
      return Promise.resolve(jsonResponse({}, 404));
    });
  }

  it("stair_live_panel_only_while_running", async () => {
    mockRun({ auto_stop_live: liveBody });
    const first = renderWithRouter("R3");
    expect(await screen.findByRole("region", { name: "계단 진행" })).toBeInTheDocument();
    first.unmount();

    mockRun({ status: "completed", ended_at: 2, auto_stop_live: liveBody });
    const second = renderWithRouter("R3");
    await screen.findByText(/completed/i);
    expect(screen.queryByRole("region", { name: "계단 진행" })).toBeNull();
    second.unmount();

    mockRun({ status: "completed", ended_at: 2 });
    const third = renderWithRouter("R3");
    await screen.findByText(/completed/i);
    expect(screen.queryByRole("region", { name: "계단 진행" })).toBeNull();
    third.unmount();

    mockRun({
      profile: { vus: 1, ramp_up_seconds: 0, duration_seconds: 5 },
      auto_stop_live: liveBody,
    });
    const fourth = renderWithRouter("R3");
    await screen.findByText(/running/i);
    expect(screen.queryByRole("region", { name: "계단 진행" })).toBeNull();
    fourth.unmount();

    mockRun({});
    renderWithRouter("R3");
    await screen.findByText(/running/i);
    expect(screen.queryByRole("region", { name: "계단 진행" })).toBeNull();
  });
});

// ---------------------------------------------------------------------------
// 좁은 화면 정리 (run-detail-narrow) — 계단 run 프로필 줄 + 카드 격자
// ---------------------------------------------------------------------------
function makeStairRunningRun() {
  return {
    id: "ST1",
    scenario_id: "S1",
    scenario_yaml: "version: 1\nname: t\nsteps: []\n",
    status: "running",
    profile: {
      vus: 0,
      ramp_up_seconds: 0,
      duration_seconds: 0,
      target_rps: null,
      max_in_flight: 50,
      stages: [
        { target: 10, duration_seconds: 2 },
        { target: 10, duration_seconds: 20 },
        { target: 20, duration_seconds: 2 },
        { target: 20, duration_seconds: 20 },
        { target: 30, duration_seconds: 2 },
        { target: 30, duration_seconds: 20 },
      ],
      stair: { targets: [10, 20, 30], hold_seconds: 20, ramp_seconds: 2, discard_seconds: 1 },
    },
    env: {},
    started_at: Date.now(),
    ended_at: null,
    created_at: Date.now(),
  };
}

function mockOneRun(id: string, run: unknown) {
  fetchMock.mockImplementation((url: string) => {
    if (url.endsWith(`/api/runs/${id}`)) return Promise.resolve(jsonResponse(run));
    if (url.endsWith(`/api/runs/${id}/metrics`))
      return Promise.resolve(jsonResponse({ run_id: id, windows: [] }));
    return Promise.resolve(jsonResponse({}, 404));
  });
}

describe("RunDetailPage — 프로필 줄은 부하 모드에 맞는 값만 (run-detail-narrow)", () => {
  it("계단 run: vus = 0 · duration = 0s 대신 계단 요약과 실제 길이", async () => {
    mockOneRun("ST1", makeStairRunningRun());
    renderWithRouter("ST1");
    const profile = await screen.findByRole("region", { name: "프로필" });
    const lines = within(profile)
      .getAllByRole("listitem")
      .map((li) => li.textContent);
    expect(lines).toEqual([
      "stair = 계단 3개 · 최대 30/s · 유지 20s · 상승 2s",
      "duration = 66s",
      "max_in_flight = 50",
    ]);
  });

  it("닫힌 곡선 run: vus = 0 없음, duration은 단계 합", async () => {
    mockOneRun("CR1", makeCurveRunningRun());
    renderWithRouter("CR1");
    const profile = await screen.findByRole("region", { name: "프로필" });
    const lines = within(profile)
      .getAllByRole("listitem")
      .map((li) => li.textContent);
    expect(lines).toEqual(["vu_stages = 최대 50 · 3단계", "duration = 35s"]);
  });

  it("열린 고정 run: target_rps · duration · max_in_flight", async () => {
    const run = makeStairRunningRun();
    mockOneRun("OF1", {
      ...run,
      id: "OF1",
      profile: {
        vus: 0,
        ramp_up_seconds: 0,
        duration_seconds: 40,
        target_rps: 25,
        max_in_flight: 80,
      },
    });
    renderWithRouter("OF1");
    const profile = await screen.findByRole("region", { name: "프로필" });
    const lines = within(profile)
      .getAllByRole("listitem")
      .map((li) => li.textContent);
    expect(lines).toEqual(["target_rps = 25/s", "duration = 40s", "max_in_flight = 80"]);
  });

  it("steady_run_reads_as_fixed_everywhere: 도착률 고정 + 상승 run은 target_rps 줄과 상승·버림 줄", async () => {
    const run = makeStairRunningRun();
    mockOneRun("SO1", {
      ...run,
      id: "SO1",
      profile: {
        vus: 0,
        ramp_up_seconds: 0,
        duration_seconds: 0,
        target_rps: null,
        max_in_flight: 50,
        stages: [
          { target: 80, duration_seconds: 30 },
          { target: 80, duration_seconds: 270 },
        ],
        steady: { target: 80, ramp_seconds: 30, hold_seconds: 270, discard_seconds: 5 },
      },
    });
    renderWithRouter("SO1");
    const profile = await screen.findByRole("region", { name: "프로필" });
    const lines = within(profile)
      .getAllByRole("listitem")
      .map((li) => li.textContent);
    expect(lines).toContain("target_rps = 80/s");
    expect(lines).toContain("상승 30초 · 앞부분 버림 5초");
    expect(lines.some((l) => l?.startsWith("stages ="))).toBe(false);
  });

  it("닫힌 고정 run: 기존 세 줄 그대로", async () => {
    mockRunningApi(Date.now() - 1_000, 1);
    renderWithRouter("SR1");
    const profile = await screen.findByRole("region", { name: "프로필" });
    const lines = within(profile)
      .getAllByRole("listitem")
      .map((li) => li.textContent);
    expect(lines).toEqual(["vus = 1", "duration = 30s", "ramp_up = 0s"]);
  });
});

describe("RunDetailPage — 요약 카드 격자 (run-detail-narrow)", () => {
  it("좁은 화면에선 두 칸, sm부터 네 칸", async () => {
    mockOneRun("ST1", makeStairRunningRun());
    renderWithRouter("ST1");
    const value = await screen.findByText("66s");
    const grid = value.parentElement!.parentElement!;
    expect(grid).toHaveClass("grid-cols-2", "sm:grid-cols-4");
    expect(grid).not.toHaveClass("grid-cols-4");
  });
});

describe("RunDetailPage — 환경 변수 줄 (run-detail-narrow)", () => {
  it("긴 이름·값은 줄 안에서 끊긴다 (페이지를 밀어내지 않는다)", async () => {
    const run = makeStairRunningRun();
    mockOneRun("ST1", { ...run, env: { LONG_NAME: "long-value" } });
    renderWithRouter("ST1");
    const env = await screen.findByRole("region", { name: "환경 변수" });
    expect(within(env).getByRole("listitem")).toHaveClass("break-all");
    expect(within(env).getByRole("listitem")).toHaveTextContent("LONG_NAME = long-value");
  });
});

describe("RunDetailPage — 재실행 풀 용량 팝업 (usage-fixes 1)", () => {
  const conflictBody = (ach: number, req: number) => ({
    error: "capacity exceeded",
    achievable_vus: ach,
    requested_vus: req,
  });
  const run1 = {
    id: "R1",
    scenario_id: "S1",
    scenario_yaml: "version: 1\nname: x\nsteps: []\n",
    status: "completed",
    profile: { vus: 20, ramp_up_seconds: 0, duration_seconds: 5, loop_breakdown_cap: 256 },
    env: { TOKEN: "abc" },
    started_at: 1,
    ended_at: 2,
    created_at: 1,
    label: "이전 라벨",
  };
  /** run POST 응답을 차례로 돌려주는 목 — 마지막 응답은 반복한다. */
  function sequencePosts(responses: Array<() => Promise<Response>>) {
    let n = 0;
    fetchMock.mockImplementation((url: string, init?: RequestInit) => {
      const u = String(url);
      if (u.includes("/api/runs") && init?.method === "POST") {
        const r = responses[Math.min(n, responses.length - 1)]!;
        n++;
        return r();
      }
      if (u.endsWith("/api/runs/R1")) return Promise.resolve(jsonResponse(run1));
      if (u.endsWith("/api/runs/R2"))
        return Promise.resolve(jsonResponse({ ...run1, id: "R2", status: "pending" }));
      if (u.endsWith("/metrics"))
        return Promise.resolve(jsonResponse({ run_id: "R1", windows: [] }));
      if (u.endsWith("/api/scenarios/S1"))
        return Promise.resolve(
          jsonResponse({
            id: "S1",
            name: "x",
            yaml: "version: 1\nname: x\nsteps: []\n",
            version: 1,
            created_at: 1,
            updated_at: 1,
            group: null,
          }),
        );
      return Promise.resolve(jsonResponse({}, 404));
    });
  }
  const created = () =>
    Promise.resolve(jsonResponse({ ...run1, id: "R2", status: "pending" }, 201));
  const conflict = (a: number, r: number) => () =>
    Promise.resolve(jsonResponse(conflictBody(a, r), 409));
  const runPosts = () =>
    fetchMock.mock.calls.filter(
      ([url, init]) =>
        typeof url === "string" &&
        url.includes("/api/runs") &&
        (init as RequestInit | undefined)?.method === "POST",
    );
  const popup = () => screen.findByRole("dialog", { name: /풀 용량 부족/ });
  const noPopup = () =>
    waitFor(() => expect(screen.queryByRole("dialog", { name: /풀 용량 부족/ })).toBeNull());
  const rerun = () => screen.findByRole("button", { name: "동일 설정 즉시 재실행" });

  it("409 → 팝업(배너 없음) → 그대로 실행: ?force=true·같은 env·label·원래 profile → 새 run으로 이동하고 팝업은 닫힌다", async () => {
    sequencePosts([conflict(10, 20), created]);
    const user = userEvent.setup();
    renderWithRouter("R1");
    await user.click(await rerun());
    const dialog = await popup();
    expect(screen.queryByText(/재실행 실패/)).toBeNull();
    await user.click(within(dialog).getByRole("button", { name: /20 VU 그대로 실행/ }));
    await waitFor(() => expect(runPosts()).toHaveLength(2));
    const second = runPosts()[1]!;
    expect(String(second[0])).toContain("?force=true");
    const body = JSON.parse((second[1] as RequestInit).body as string);
    expect(body.profile.vus).toBe(20);
    expect(body.env).toEqual({ TOKEN: "abc" });
    expect(body.label).toBe("이전 라벨");
    await waitFor(() =>
      expect(fetchMock.mock.calls.some(([u]) => String(u).endsWith("/api/runs/R2"))).toBe(true),
    );
    await noPopup();
  });

  it("409 → 줄여 진행: profile.vus 가 achievable", async () => {
    sequencePosts([conflict(10, 20), created]);
    const user = userEvent.setup();
    renderWithRouter("R1");
    await user.click(await rerun());
    const dialog = await popup();
    await user.click(within(dialog).getByRole("button", { name: /10 VU로 줄여 진행/ }));
    await waitFor(() => expect(runPosts()).toHaveLength(2));
    const second = runPosts()[1]!;
    expect(String(second[0])).not.toContain("force");
    expect(JSON.parse((second[1] as RequestInit).body as string).profile.vus).toBe(10);
  });

  it("409 → 줄여 진행 → 2차 409(새 숫자) → 그대로 실행은 줄인 프로필로 force", async () => {
    sequencePosts([conflict(10, 20), conflict(6, 10), created]);
    const user = userEvent.setup();
    renderWithRouter("R1");
    await user.click(await rerun());
    let dialog = await popup();
    await user.click(within(dialog).getByRole("button", { name: /10 VU로 줄여 진행/ }));
    await waitFor(() =>
      expect(screen.getByRole("dialog", { name: /풀 용량 부족/ })).toHaveTextContent(
        /용량 합계 6 VU/,
      ),
    );
    dialog = screen.getByRole("dialog", { name: /풀 용량 부족/ });
    await user.click(within(dialog).getByRole("button", { name: /10 VU 그대로 실행/ }));
    await waitFor(() => expect(runPosts()).toHaveLength(3));
    const third = runPosts()[2]!;
    expect(String(third[0])).toContain("?force=true");
    expect(JSON.parse((third[1] as RequestInit).body as string).profile.vus).toBe(10);
  });

  /** sequencePosts 위에 풀 목록(GET)·용량 PATCH를 얹는다. PATCH 호출은 patches에 쌓인다. */
  function withPool() {
    const base = fetchMock.getMockImplementation()!;
    const patches: Array<{ url: string; body: unknown }> = [];
    fetchMock.mockImplementation((url: string, init?: RequestInit) => {
      const u = String(url);
      const w = {
        worker_id: "w-a",
        hostname: "host-a",
        capacity_vus: 5,
        busy: false,
        run_id: null,
        last_seen_secs_ago: 1,
        drained: false,
        capacity_override: null,
        label: null,
        stable: true,
      };
      if (init?.method === "PATCH") {
        patches.push({ url: u, body: JSON.parse(String(init.body)) });
        return Promise.resolve(jsonResponse({ ...w, capacity_override: 12 }));
      }
      if (u.includes("/api/pool/workers"))
        return Promise.resolve(
          jsonResponse({
            pool_mode: true,
            workers: [w],
            heartbeat_interval_seconds: 5,
            stale_timeout_seconds: 15,
          }),
        );
      return base(url, init);
    });
    return patches;
  }

  it("409 → 용량 바꾸고 다시 실행: PATCH 1회 뒤 force 없는 POST, 요청 중 Esc는 팝업을 닫지 않는다", async () => {
    let release: () => void = () => {};
    const held = new Promise<void>((r) => {
      release = r;
    });
    sequencePosts([conflict(10, 20), () => held.then(created)]);
    const patches = withPool();
    const user = userEvent.setup();
    renderWithRouter("R1");
    await user.click(await rerun());
    const dialog = await popup();
    const cell = await within(dialog).findByRole("spinbutton", { name: "host-a 용량 (VU)" });
    await user.clear(cell);
    await user.type(cell, "12");
    await user.click(within(dialog).getByRole("button", { name: "용량 바꾸고 다시 실행" }));
    await waitFor(() => expect(runPosts()).toHaveLength(2));
    expect(patches).toEqual([{ url: "/api/pool/workers/w-a", body: { capacity_override: 12 } }]);
    expect(String(runPosts()[1]![0])).not.toContain("force");
    await user.keyboard("{Escape}");
    expect(screen.getByRole("dialog", { name: /풀 용량 부족/ })).toBeInTheDocument();
    release();
    await noPopup();
  });

  it("409 → 줄여 진행이 500이면 팝업은 닫히고 「재실행 실패」 배너", async () => {
    sequencePosts([
      conflict(10, 20),
      () => Promise.resolve(jsonResponse({ error: "서버가 터졌습니다" }, 500)),
    ]);
    const user = userEvent.setup();
    renderWithRouter("R1");
    await user.click(await rerun());
    const dialog = await popup();
    await user.click(within(dialog).getByRole("button", { name: /10 VU로 줄여 진행/ }));
    await noPopup();
    expect(await screen.findByText(/재실행 실패: .*서버가 터졌습니다/)).toBeInTheDocument();
  });

  it("취소: POST 1회뿐·배너 없음·초점은 재실행 버튼", async () => {
    // 첫 POST 응답을 붙잡고 초점을 다른 곳으로 옮긴다 — 처리 중 disabled가 된 버튼이 초점을 잃은 상태(jsdom은 disabled 초점을 유지하므로 이렇게 안 하면 공허).
    let release: () => void = () => {};
    const held = new Promise<void>((r) => {
      release = r;
    });
    sequencePosts([() => held.then(() => jsonResponse(conflictBody(10, 20), 409))]);
    const user = userEvent.setup();
    renderWithRouter("R1");
    const btn = await rerun();
    await user.click(btn);
    act(() => screen.getByRole("link", { name: "다시 실행" }).focus());
    expect(btn).not.toHaveFocus();
    release();
    const dialog = await popup();
    await user.click(within(dialog).getByRole("button", { name: "취소" }));
    await noPopup();
    expect(runPosts()).toHaveLength(1);
    expect(screen.queryByText(/재실행 실패/)).toBeNull();
    expect(btn).toHaveFocus();
  });

  it("409 아닌 첫 실패(500)는 지금처럼 배너만", async () => {
    sequencePosts([() => Promise.resolve(jsonResponse({ error: "서버가 터졌습니다" }, 500))]);
    const user = userEvent.setup();
    renderWithRouter("R1");
    await user.click(await rerun());
    expect(await screen.findByText(/재실행 실패: .*서버가 터졌습니다/)).toBeInTheDocument();
    expect(screen.queryByRole("dialog", { name: /풀 용량 부족/ })).toBeNull();
  });

  it("팝업이 없으면 /api/pool/workers 요청 0회", async () => {
    sequencePosts([created]);
    renderWithRouter("R1");
    await rerun();
    expect(fetchMock.mock.calls.some(([u]) => String(u).includes("/api/pool/workers"))).toBe(false);
  });
});

// ---------------------------------------------------------------------------
// 실행 시간·평균 RPS는 실제로 돈 시간 (field-report-1-4 R15–R16)
// ---------------------------------------------------------------------------
describe("RunDetailPage — 실행 시간과 평균 RPS", () => {
  function mockEndedRun(over: Record<string, unknown>, requests: number) {
    fetchMock.mockImplementation((url: string) => {
      if (url.endsWith("/api/runs/D1")) {
        return Promise.resolve(
          jsonResponse({
            id: "D1",
            scenario_id: "S1",
            scenario_yaml: "version: 1\nname: t\nsteps: []\n",
            status: "aborted",
            profile: { vus: 1, ramp_up_seconds: 0, duration_seconds: 100 },
            env: {},
            started_at: 1_000,
            ended_at: 83_508,
            created_at: 1_000,
            ...over,
          }),
        );
      }
      if (url.endsWith("/api/runs/D1/metrics")) {
        return Promise.resolve(
          jsonResponse({
            run_id: "D1",
            windows: [
              {
                ts_second: 2,
                step_id: "a",
                count: requests,
                error_count: 0,
                status_counts: { "200": requests },
              },
            ],
          }),
        );
      }
      return Promise.resolve(jsonResponse({}, 404));
    });
  }
  async function cards() {
    const box = await screen.findByTestId("run-cards");
    await within(box).findByText("2371");
    const card = (label: string) => within(box).getByText(label).closest("[data-card]")!;
    return { box, card };
  }

  it("자동 정지 run: 실제로 돈 시간 82s와 설정 100s, 평균 RPS 28.7", async () => {
    mockEndedRun({}, 2371);
    renderWithRouter("D1");
    const { card } = await cards();
    expect(within(card("실행 시간") as HTMLElement).getByText("82s")).toBeInTheDocument();
    expect(within(card("실행 시간") as HTMLElement).getByText("설정 100s")).toBeInTheDocument();
    expect(within(card("평균 RPS") as HTMLElement).getByText("28.7")).toBeInTheDocument();
    const profile = screen.getByRole("region", { name: "프로필" });
    expect(within(profile).getByText("duration = 100s")).toBeInTheDocument();
  });

  it("끝까지 돈 run에는 「설정」 글이 없다", async () => {
    mockEndedRun({ status: "completed", ended_at: 101_000 }, 2371);
    renderWithRouter("D1");
    const { box, card } = await cards();
    expect(within(card("실행 시간") as HTMLElement).getByText("100s")).toBeInTheDocument();
    expect(within(box).queryByText(/^설정/)).toBeNull();
  });

  it("부하 시작 전에 중단된 run: 0s · 설정 100s · 0.0", async () => {
    mockEndedRun({ started_at: null }, 2371);
    renderWithRouter("D1");
    const { card } = await cards();
    expect(within(card("실행 시간") as HTMLElement).getByText("0s")).toBeInTheDocument();
    expect(within(card("실행 시간") as HTMLElement).getByText("설정 100s")).toBeInTheDocument();
    expect(within(card("평균 RPS") as HTMLElement).getByText("0.0")).toBeInTheDocument();
  });

  it("상승·버림이 있는 run의 「전체 구간」 표지는 그대로 있다", async () => {
    mockEndedRun(
      {
        profile: {
          vus: 1,
          ramp_up_seconds: 10,
          duration_seconds: 100,
          steady: { target: 1, ramp_seconds: 10, hold_seconds: 90, discard_seconds: 5 },
        },
      },
      2371,
    );
    renderWithRouter("D1");
    const { card } = await cards();
    expect(within(card("실행 시간") as HTMLElement).getByText("전체 구간")).toBeInTheDocument();
    expect(within(card("평균 RPS") as HTMLElement).getByText("전체 구간")).toBeInTheDocument();
  });
});
