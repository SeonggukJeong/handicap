import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ApiError, api } from "../../api/client";
import { ko } from "../../i18n/ko";
import { useScenarioEditor } from "../../scenario/store";
import { ScenarioEditPage } from "../ScenarioEditPage";

// 저장 요청만 흉내 낸다(서버 400 글을 그대로 돌려주는지) — 나머지 api는 fetch 스텁으로.
vi.mock("../../api/client", async (importOriginal) => {
  const mod = await importOriginal<typeof import("../../api/client")>();
  return { ...mod, api: { ...mod.api, updateScenario: vi.fn() } };
});

const STEP_ID = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
const YAML = `version: 1
name: demo
steps:
  - id: ${STEP_ID}
    type: http
    name: ping
    request:
      method: GET
      url: http://localhost:1/x
    assert:
      - body: { path: $.message, op: not_matches, value: "fail" }
`;
const DEMO = {
  id: "S1",
  name: "demo",
  yaml: YAML,
  version: 1,
  created_at: 0,
  updated_at: 0,
  group: null,
};

const fetchMock = vi.fn();
beforeEach(() => {
  window.localStorage.clear();
  useScenarioEditor.setState(useScenarioEditor.getInitialState());
  fetchMock.mockReset();
  vi.stubGlobal("fetch", fetchMock);
  vi.mocked(api.updateScenario).mockReset();
});
afterEach(() => vi.unstubAllGlobals());

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });
}

function routeFetch(url: string): Response {
  if (url.endsWith("/api/scenarios/S1")) return jsonResponse(DEMO);
  if (url.endsWith("/api/scenarios")) return jsonResponse({ scenarios: [DEMO] });
  if (url.endsWith("/api/environments")) return jsonResponse({ environments: [] });
  return jsonResponse({ error: "unexpected" }, 500);
}

async function openBodyCheck() {
  fetchMock.mockImplementation((url: string | URL) => Promise.resolve(routeFetch(String(url))));
  const qc = new QueryClient({
    defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
  });
  const router = createMemoryRouter(
    [
      { path: "/scenarios/:id", element: <ScenarioEditPage /> },
      { path: "/scenarios/:id/runs", element: <div>RUNS</div> },
    ],
    { initialEntries: ["/scenarios/S1"] },
  );
  render(
    <QueryClientProvider client={qc}>
      <RouterProvider router={router} />
    </QueryClientProvider>,
  );
  await screen.findByRole("option", { name: ko.editor.outlineRowAria("ping") });
  act(() => useScenarioEditor.getState().select(STEP_ID));
  await userEvent.setup().click(screen.getByRole("button", { name: ko.editor.assertionsLegend }));
  return screen.getByRole("group", { name: "본문 검사 1" });
}

const valueOf = (row: HTMLElement) => within(row).getByRole("textbox", { name: "값" });
const saveBtn = () => screen.getByRole("button", { name: ko.common.save });
const runBtn = () => screen.getByRole("button", { name: ko.editor.testRunRun });
const BLOCKED = "본문 검사 줄에 고칠 곳이 있습니다 — 스텝 「ping」";

describe("ScenarioEditPage — 잘못된 본문 검사 초안은 저장·미리 실행을 막는다 (US5)", () => {
  it("앞뒤 살피기 → YAML 그대로·저장/미리 실행 비활성·안내, 고치면 활성", async () => {
    const row = await openBodyCheck();
    const writes = vi.fn(useScenarioEditor.getState().setStepBodyCheck);
    useScenarioEditor.setState({ setStepBodyCheck: writes });
    const yamlBefore = useScenarioEditor.getState().yamlText;

    fireEvent.change(valueOf(row), { target: { value: "(?=a)" } });
    expect(writes).not.toHaveBeenCalled();
    expect(useScenarioEditor.getState().yamlError).toBeNull();
    expect(useScenarioEditor.getState().yamlText).toBe(yamlBefore);
    expect(saveBtn()).toBeDisabled();
    expect(runBtn()).toBeDisabled();
    expect(screen.getAllByText(BLOCKED)).toHaveLength(2);

    fireEvent.change(valueOf(row), { target: { value: "ok" } });
    expect(writes).toHaveBeenCalledTimes(1);
    await waitFor(() => expect(saveBtn()).toBeEnabled());
    expect(runBtn()).toBeEnabled();
    expect(screen.queryByText(BLOCKED)).not.toBeInTheDocument();
  });

  it("고칠 곳이 있는 초안은 YAML이 그대로여도 떠남 가드가 막고, 다이얼로그 저장은 비활성", async () => {
    const user = userEvent.setup();
    const row = await openBodyCheck();
    fireEvent.change(valueOf(row), { target: { value: "(?=a)" } });
    await user.click(screen.getByRole("button", { name: ko.pages.runsBtn }));
    const dialog = await screen.findByRole("dialog", { name: ko.editor.unsavedTitle });
    expect(screen.getByRole("button", { name: ko.editor.leaveSave })).toBeDisabled();
    // 막힌 이유를 창 안에서도 보인다
    expect(within(dialog).getByText(BLOCKED)).toBeInTheDocument();
    expect(screen.queryByText("RUNS")).not.toBeInTheDocument();
  });

  it("고칠 곳이 있는 초안 + YAML 그대로에서 복제 → 바로 떠나지 않고 확인 창, 「저장 후 복제」 비활성", async () => {
    const user = userEvent.setup();
    const row = await openBodyCheck();
    fireEvent.change(valueOf(row), { target: { value: "(?=a)" } });
    await user.click(screen.getByRole("button", { name: ko.pages.duplicateBtn }));
    expect(await screen.findByRole("dialog", { name: "시나리오 복제" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "저장 후 복제" })).toBeDisabled();
    const posts = fetchMock.mock.calls.filter(([, i]) => (i as RequestInit)?.method === "POST");
    expect(posts).toHaveLength(0);
  });

  it("UI가 못 잡는 정규식 `(`는 써지고, 저장 때 서버 400 글이 저장 오류 자리에 그대로", async () => {
    const msg = 'steps[0] "ping": body check #1: regex parse error: unclosed group';
    vi.mocked(api.updateScenario).mockRejectedValue(new ApiError(400, msg));
    const user = userEvent.setup();
    const row = await openBodyCheck();
    fireEvent.change(valueOf(row), { target: { value: "(" } });
    expect(useScenarioEditor.getState().yamlText).toContain('value: "("');
    await waitFor(() => expect(saveBtn()).toBeEnabled());
    await user.click(saveBtn());
    expect(await screen.findByText(msg)).toBeInTheDocument();
    expect(vi.mocked(api.updateScenario).mock.calls[0][1]).toContain('value: "("');
  });
});
