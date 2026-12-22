import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { MemoryRouter } from "react-router-dom";
import { describe, expect, it, vi } from "vitest";
import { SchedulesPage } from "../SchedulesPage";
import { ko } from "../../i18n/ko";
import { mixProfile, RATE_MIX } from "../../api/__tests__/requestMixFixtures";

describe("SchedulesPage — 요청별 목표", () => {
  it("profile_keeps_request_mix: 켜기/끄기 본문", async () => {
    const json = (b: unknown) =>
      Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve(b) });
    const summary = {
      id: "sch1",
      name: "nightly",
      scenario_id: "s1",
      trigger: { kind: "cron", cron_expr: "0 2 * * *" },
      enabled: true,
    };
    const fetchMock = vi.fn().mockImplementation((url: string, init?: RequestInit) => {
      if (init?.method === "PUT") return json({});
      if (url.endsWith("/api/schedules/sch1"))
        return json({
          ...summary,
          profile: mixProfile(),
          env: {},
          created_at: 1,
          updated_at: 2,
        });
      if (url.endsWith("/api/schedules")) return json({ schedules: [summary] });
      return json({ scenarios: [] });
    });
    vi.stubGlobal("fetch", fetchMock);
    const user = userEvent.setup();
    const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={qc}>
        <MemoryRouter>
          <SchedulesPage />
        </MemoryRouter>
      </QueryClientProvider>,
    );
    await user.click(
      await screen.findByRole("button", { name: ko.schedule.toggleEnabledAria("nightly") }),
    );
    await waitFor(() => {
      const put = fetchMock.mock.calls.find(
        (c) => (c[1] as RequestInit | undefined)?.method === "PUT",
      );
      expect(put).toBeDefined();
      expect(JSON.parse((put![1] as RequestInit).body as string).profile.request_mix).toEqual(
        RATE_MIX,
      );
    });
  });
});
