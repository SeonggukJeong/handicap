import { describe, it, expect, beforeEach, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { MemoryRouter } from "react-router-dom";
import { SettingsPage } from "../SettingsPage";
import { ko } from "../../i18n/ko";
import { usePoolWorkers } from "../../api/hooks";

vi.mock("../../api/hooks", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../api/hooks")>()),
  usePoolWorkers: vi.fn(),
  useJenniferConnection: () => ({ data: { registered: false }, isSuccess: true }),
}));

const fetchMock = vi.fn();
beforeEach(() => {
  fetchMock.mockReset();
  vi.stubGlobal("fetch", fetchMock);
  vi.mocked(usePoolWorkers).mockReturnValue({
    isSuccess: false,
    data: undefined,
  } as unknown as ReturnType<typeof usePoolWorkers>);
});

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });
}

function renderPage() {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={qc}>
      <MemoryRouter>
        <SettingsPage />
      </MemoryRouter>
    </QueryClientProvider>,
  );
}

const BASIS_ROW = {
  key: "default_latency_basis",
  label: "새 run의 기본 응답 시간 기준",
  group: "run_defaults",
  value: 1,
  default: 1,
  min: 0,
  max: 1,
  unit: "",
  mutable: true,
  source: "default",
};

const OTHER_ROW = {
  key: "worker_capacity_vus",
  label: "워커당 VU 수용량",
  group: "limits",
  value: 2000,
  default: 2000,
  min: 1,
  max: 1000000,
  unit: "VU",
  mutable: true,
  source: "default",
};

function serve(rows: unknown[], put?: (init: RequestInit) => Response) {
  fetchMock.mockImplementation((url: string, init?: RequestInit) => {
    if (String(url).includes("/api/settings/default_latency_basis") && init?.method === "PUT") {
      return Promise.resolve(put ? put(init) : jsonResponse(BASIS_ROW));
    }
    return Promise.resolve(jsonResponse({ settings: rows }));
  });
}

describe("SettingsPage 응답 시간 기준 칸", () => {
  it("행 값 1이면 절·라벨·안내가 보이고 「본문 다 받을 때까지」가 선택돼 있다", async () => {
    serve([OTHER_ROW, BASIS_ROW]);
    renderPage();
    const section = await screen.findByRole("region", { name: ko.latencyBasis.settingSection });
    expect(within(section).getByText(ko.latencyBasis.settingHint)).toBeInTheDocument();
    const group = within(section).getByRole("radiogroup", {
      name: ko.latencyBasis.settingLabel,
    });
    expect(within(group).getByRole("radio", { name: ko.latencyBasis.name.body })).toHaveAttribute(
      "aria-checked",
      "true",
    );
    expect(within(group).getByRole("radio", { name: ko.latencyBasis.name.header })).toHaveAttribute(
      "aria-checked",
      "false",
    );
  });

  it("고르기가 칸 폭 전체로 늘어나지 않도록 칸 컨테이너가 items-start다", async () => {
    serve([OTHER_ROW, BASIS_ROW]);
    renderPage();
    const group = await screen.findByRole("radiogroup", { name: ko.latencyBasis.settingLabel });
    expect(group.parentElement).toHaveClass("flex", "flex-col", "items-start");
  });

  it("숫자 칸 목록에는 이 키가 없다", async () => {
    serve([OTHER_ROW, BASIS_ROW]);
    const { container } = renderPage();
    await screen.findByRole("region", { name: ko.latencyBasis.settingSection });
    expect(container.querySelector("#setting-worker_capacity_vus")).not.toBeNull();
    expect(container.querySelector("#setting-default_latency_basis")).toBeNull();
  });

  it("「헤더까지」를 누르면 값 0을 PUT한다", async () => {
    const user = userEvent.setup();
    let body: unknown = null;
    serve([OTHER_ROW, BASIS_ROW], (init) => {
      body = JSON.parse(String(init.body));
      return jsonResponse({ ...BASIS_ROW, value: 0, source: "override" });
    });
    renderPage();
    await user.click(await screen.findByRole("radio", { name: ko.latencyBasis.name.header }));
    await waitFor(() => expect(body).toEqual({ value: 0 }));
  });

  it("PUT이 400이면 서버 글을 alert로 보여 준다", async () => {
    const user = userEvent.setup();
    serve([OTHER_ROW, BASIS_ROW], () => jsonResponse({ error: "값이 범위 밖입니다" }, 400));
    renderPage();
    await user.click(await screen.findByRole("radio", { name: ko.latencyBasis.name.header }));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("값이 범위 밖입니다");
  });

  it("행이 없는 목록(옛 컨트롤러)이면 절을 그리지 않는다", async () => {
    serve([OTHER_ROW]);
    renderPage();
    await screen.findByText(ko.opsSettings.groupCommon);
    expect(screen.queryByRole("region", { name: ko.latencyBasis.settingSection })).toBeNull();
  });
});
