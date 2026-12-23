import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router-dom";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { SchedulesPage } from "../SchedulesPage";
import { ko } from "../../i18n/ko";

vi.mock("../../api/hooks", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../api/hooks")>()),
  useJenniferConnection: () => ({ data: { registered: false }, isLoading: false }),
}));

function wrap(ui: React.ReactElement) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={qc}>
      <MemoryRouter>{ui}</MemoryRouter>
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  vi.stubGlobal(
    "fetch",
    vi.fn().mockImplementation((url: string) => {
      if (url.endsWith("/api/schedules")) {
        return Promise.resolve({
          ok: true,
          status: 200,
          json: () =>
            Promise.resolve({
              schedules: [
                {
                  id: "sch1",
                  name: "nightly",
                  scenario_id: "s1",
                  trigger: { kind: "cron", cron_expr: "0 2 * * *" },
                  enabled: true,
                  next_run_at: 1_700_000_000_000,
                  last_status: "fired",
                  last_fired_at: 1,
                },
              ],
            }),
        });
      }
      if (url.endsWith("/api/scenarios")) {
        return Promise.resolve({
          ok: true,
          status: 200,
          json: () => Promise.resolve({ scenarios: [] }),
        });
      }
      return Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve({}) });
    }),
  );
});
afterEach(() => vi.unstubAllGlobals());

describe("SchedulesPage", () => {
  it("로딩 중 한국어 배너 표시 (R4)", async () => {
    // fetch never resolves → loading state
    vi.stubGlobal("fetch", vi.fn().mockReturnValue(new Promise(() => {})));
    wrap(<SchedulesPage />);
    expect(await screen.findByText(ko.common.loading)).toBeInTheDocument();
  });

  it("에러 시 한국어 배너 표시 (R4)", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue({
        ok: false,
        status: 500,
        json: () => Promise.resolve({ error: "서버 오류" }),
      }),
    );
    wrap(<SchedulesPage />);
    expect(await screen.findByText(ko.common.failedToLoad("서버 오류"))).toBeInTheDocument();
  });

  it("renders schedule list with trigger summary + last_status badge", async () => {
    wrap(<SchedulesPage />);
    expect(await screen.findByText("nightly")).toBeInTheDocument();
    expect(screen.getByText("매일 02:00")).toBeInTheDocument(); // describeTrigger
    expect(screen.getByText("fired")).toBeInTheDocument();
  });

  it("켜기/끄기 재저장이 본문까지 기준을 지킨다", async () => {
    const json = (b: unknown) =>
      Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve(b) });
    const fetchMock = vi.fn().mockImplementation((url: string, init?: RequestInit) => {
      if (init?.method === "PUT") return json({});
      if (url.endsWith("/api/schedules/sch1")) {
        return json({
          id: "sch1",
          name: "nightly",
          scenario_id: "s1",
          profile: { vus: 2, duration_seconds: 10, latency_basis: "body" },
          env: {},
          trigger: { kind: "cron", cron_expr: "0 2 * * *" },
          enabled: true,
          created_at: 1,
          updated_at: 2,
        });
      }
      if (url.endsWith("/api/schedules")) {
        return json({
          schedules: [
            {
              id: "sch1",
              name: "nightly",
              scenario_id: "s1",
              trigger: { kind: "cron", cron_expr: "0 2 * * *" },
              enabled: true,
            },
          ],
        });
      }
      return json({ scenarios: [] });
    });
    vi.stubGlobal("fetch", fetchMock);
    const user = userEvent.setup();
    wrap(<SchedulesPage />);
    await user.click(
      await screen.findByRole("button", { name: ko.schedule.toggleEnabledAria("nightly") }),
    );
    await waitFor(() => {
      const put = fetchMock.mock.calls.find(
        (c) => (c[1] as RequestInit | undefined)?.method === "PUT",
      );
      expect(put).toBeDefined();
      expect(String(put![0])).toContain("/api/schedules/sch1");
      const body = JSON.parse((put![1] as RequestInit).body as string);
      expect(body.profile.latency_basis).toBe("body");
    });
  });

  it("schedule_toggle_keeps_setup_share", async () => {
    const json = (b: unknown) =>
      Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve(b) });
    const fetchMock = vi.fn().mockImplementation((url: string, init?: RequestInit) => {
      if (init?.method === "PUT") return json({});
      if (url.endsWith("/api/schedules/sch1")) {
        return json({
          id: "sch1",
          name: "nightly",
          scenario_id: "s1",
          profile: { vus: 2, duration_seconds: 10, setup_share: "per_row" },
          env: {},
          trigger: { kind: "cron", cron_expr: "0 2 * * *" },
          enabled: true,
          created_at: 1,
          updated_at: 2,
        });
      }
      if (url.endsWith("/api/schedules")) {
        return json({
          schedules: [
            {
              id: "sch1",
              name: "nightly",
              scenario_id: "s1",
              trigger: { kind: "cron", cron_expr: "0 2 * * *" },
              enabled: true,
            },
          ],
        });
      }
      return json({ scenarios: [] });
    });
    vi.stubGlobal("fetch", fetchMock);
    const user = userEvent.setup();
    wrap(<SchedulesPage />);
    await user.click(
      await screen.findByRole("button", { name: ko.schedule.toggleEnabledAria("nightly") }),
    );
    await waitFor(() => {
      const put = fetchMock.mock.calls.find(
        (c) => (c[1] as RequestInit | undefined)?.method === "PUT",
      );
      expect(put).toBeDefined();
      const body = JSON.parse((put![1] as RequestInit).body as string);
      expect(body.profile.setup_share).toBe("per_row");
    });
  });

  describe("목록에서 하다 실패한 일은 무엇이 실패했는지 말한다", () => {
    const json = (b: unknown, status = 200) =>
      Promise.resolve({ ok: status < 400, status, json: () => Promise.resolve(b) });
    const row = {
      id: "sch1",
      name: "nightly",
      scenario_id: "s1",
      trigger: { kind: "cron", cron_expr: "0 2 * * *" },
      enabled: false,
    };
    /** `fail`인 요청만 400 「안 됨」. */
    const serve = (fail: (method: string) => boolean) =>
      vi.stubGlobal(
        "fetch",
        vi.fn().mockImplementation((url: string, init?: RequestInit) => {
          if (url.endsWith("/api/schedules/sch1")) {
            if (fail(init?.method ?? "GET")) return json({ error: "안 됨" }, 400);
            const profile = { vus: 2, duration_seconds: 10 };
            return json({ ...row, profile, env: {}, created_at: 1, updated_at: 2 });
          }
          return json(url.endsWith("/api/schedules") ? { schedules: [row] } : { scenarios: [] });
        }),
      );
    const toggle = () =>
      screen.findByRole("button", { name: ko.schedule.toggleEnabledAria("nightly") });

    it.each([
      ["저장", "PUT"],
      ["읽기", "GET"],
    ])("켜고 끄기 — %s 실패", async (_n, method) => {
      serve((m) => m === method);
      const user = userEvent.setup();
      wrap(<SchedulesPage />);
      await user.click(await toggle());
      expect(await screen.findByRole("alert")).toHaveTextContent(
        /^활성 상태를 바꾸지 못했습니다: .*안 됨$/,
      );
    });

    it("삭제", async () => {
      serve((m) => m === "DELETE");
      vi.spyOn(window, "confirm").mockReturnValue(true);
      const user = userEvent.setup();
      wrap(<SchedulesPage />);
      await toggle();
      await user.click(screen.getByRole("button", { name: ko.schedule.deleteBtn }));
      expect(await screen.findByRole("alert")).toHaveTextContent(/^삭제 실패: .*안 됨$/);
    });
  });

  it("새 스케줄 버튼 클릭 시 폼 카드(region) 노출 — Callout 변환 가드 (ds-spread)", async () => {
    const user = userEvent.setup();
    wrap(<SchedulesPage />);
    await screen.findByText("nightly"); // initial schedule list loaded
    await user.click(screen.getByRole("button", { name: ko.pages.newSchedule }));
    expect(screen.getByRole("region", { name: ko.schedule.formAria })).toBeInTheDocument();
  });

  it("목록 로드 오류 텍스트가 노출된다 — list-load error Callout 가드 (ds-spread R7)", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue({
        ok: false,
        status: 500,
        json: () => Promise.resolve({ error: "목록 로드 실패" }),
      }),
    );
    wrap(<SchedulesPage />);
    expect(await screen.findByText(ko.common.failedToLoad("목록 로드 실패"))).toBeInTheDocument();
  });

  it("빈 상태: 3요소 문구 + 스케줄 만들기 CTA", async () => {
    // 기존 beforeEach stub을 빈 목록 응답으로 덮어쓴다
    vi.stubGlobal(
      "fetch",
      vi.fn().mockImplementation((url: string) => {
        if (url.endsWith("/api/schedules")) {
          return Promise.resolve({
            ok: true,
            status: 200,
            json: () => Promise.resolve({ schedules: [] }),
          });
        }
        if (url.endsWith("/api/scenarios")) {
          return Promise.resolve({
            ok: true,
            status: 200,
            json: () => Promise.resolve({ scenarios: [] }),
          });
        }
        return Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve({}) });
      }),
    );
    wrap(<SchedulesPage />);
    expect(await screen.findByText(ko.empty.schedules)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: `${ko.empty.schedulesCta} →` })).toBeInTheDocument();
  });

  it("목록 응답에 그룹이 있으면 폼의 시나리오 select에 optgroup이 있다", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockImplementation((url: string) => {
        const body = url.endsWith("/api/schedules")
          ? { schedules: [] }
          : url.endsWith("/api/scenarios")
            ? {
                scenarios: [
                  {
                    id: "s1",
                    name: "로그인",
                    yaml: "",
                    version: 1,
                    created_at: 1,
                    updated_at: 1,
                    group: "서비스A",
                  },
                  {
                    id: "s2",
                    name: "단독",
                    yaml: "",
                    version: 1,
                    created_at: 1,
                    updated_at: 1,
                    group: null,
                  },
                ],
              }
            : {};
        return Promise.resolve({
          ok: true,
          status: 200,
          json: () => Promise.resolve(body),
          text: () => Promise.resolve(JSON.stringify(body)),
        });
      }),
    );
    const user = userEvent.setup();
    wrap(<SchedulesPage />);
    await user.click(await screen.findByRole("button", { name: ko.pages.newSchedule }));
    const sel = await screen.findByRole("combobox", { name: "시나리오" });
    await screen.findByRole("option", { name: "단독" });
    expect(sel.querySelector('optgroup[label="서비스A"]')).not.toBeNull();
  });
});
