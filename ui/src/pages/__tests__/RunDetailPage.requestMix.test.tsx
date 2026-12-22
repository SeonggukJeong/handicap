import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { RunDetailPage } from "../RunDetailPage";
import { ko } from "../../i18n/ko";
import { mixProfile, RATE_MIX } from "../../api/__tests__/requestMixFixtures";

const fetchMock = vi.fn();
beforeEach(() => {
  window.localStorage.clear();
  fetchMock.mockReset();
  vi.stubGlobal("fetch", fetchMock);
});

const json = (body: unknown, status = 200) =>
  Promise.resolve(
    new Response(JSON.stringify(body), {
      status,
      headers: { "content-type": "application/json" },
    }),
  );

const RUN = {
  id: "R1",
  scenario_id: "S1",
  scenario_yaml: "version: 1\nname: t\nsteps: []\n",
  status: "completed",
  profile: mixProfile(),
  env: {},
  started_at: 1,
  ended_at: 2,
  created_at: 1,
};

function renderPage() {
  fetchMock.mockImplementation((url: string, init?: RequestInit) => {
    if (url.endsWith("/api/runs") && init?.method === "POST") return json(RUN, 201);
    if (url.endsWith("/api/scenarios/S1/presets") && init?.method === "POST")
      return json(
        {
          id: "P",
          scenario_id: "S1",
          name: "n",
          profile: mixProfile(),
          env: {},
          created_at: 1,
          updated_at: 1,
        },
        201,
      );
    if (url.endsWith("/api/runs/R1")) return json(RUN);
    if (url.endsWith("/api/runs/R1/metrics")) return json({ run_id: "R1", windows: [] });
    return json({}, 404);
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={qc}>
      <MemoryRouter initialEntries={["/runs/R1"]}>
        <Routes>
          <Route path="/runs/:id" element={<RunDetailPage />} />
        </Routes>
      </MemoryRouter>
    </QueryClientProvider>,
  );
}

const posted = (suffix: string) => {
  const call = fetchMock.mock.calls.find(
    ([u, i]) => String(u).endsWith(suffix) && (i as RequestInit | undefined)?.method === "POST",
  );
  return call ? JSON.parse((call[1] as RequestInit).body as string) : undefined;
};

describe("RunDetailPage — 요청별 목표", () => {
  it("설정 줄과 VU 칸", async () => {
    renderPage();
    const profile = await screen.findByRole("region", { name: ko.runDetail.profileLabel });
    const lines = within(profile)
      .getAllByRole("listitem")
      .map((li) => li.textContent);
    expect(lines).toEqual([
      "요청별 · 최고 540 RPS · 22분",
      "duration = 1320s",
      "max_in_flight = 30",
    ]);
    const cards = screen.getByTestId("run-cards");
    expect(within(cards).getByLabelText(ko.report.vusOpenHint)).toHaveTextContent("—");
    expect(document.body.textContent).not.toMatch(/Infinity|vus = 0/);
  });

  it("profile_keeps_request_mix: 즉시 재실행 본문", async () => {
    const user = userEvent.setup();
    renderPage();
    await user.click(await screen.findByRole("button", { name: "동일 설정 즉시 재실행" }));
    await waitFor(() => expect(posted("/api/runs")).toBeDefined());
    expect(posted("/api/runs").profile.request_mix).toEqual(RATE_MIX);
  });

  it("profile_keeps_request_mix: 프리셋으로 저장 본문", async () => {
    const user = userEvent.setup();
    vi.spyOn(window, "prompt").mockReturnValue("n");
    renderPage();
    await user.click(await screen.findByRole("button", { name: "프리셋으로 저장" }));
    await waitFor(() => expect(posted("/api/scenarios/S1/presets")).toBeDefined());
    expect(posted("/api/scenarios/S1/presets").profile.request_mix).toEqual(RATE_MIX);
  });
});
