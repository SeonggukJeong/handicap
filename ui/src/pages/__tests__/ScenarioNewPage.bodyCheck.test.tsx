import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ko } from "../../i18n/ko";
import { useScenarioEditor } from "../../scenario/store";
import { ScenarioNewPage } from "../ScenarioNewPage";

const BLOCKED = "본문 검사 줄에 고칠 곳이 있습니다 — 스텝 「헬스체크」";

const fetchMock = vi.fn();
beforeEach(() => {
  window.localStorage.clear();
  useScenarioEditor.setState(useScenarioEditor.getInitialState());
  fetchMock.mockReset();
  vi.stubGlobal("fetch", fetchMock);
});
afterEach(() => vi.unstubAllGlobals());

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });
}

function routeFetch(url: string): Response {
  if (url.endsWith("/api/scenarios")) return jsonResponse({ scenarios: [] });
  if (url.endsWith("/api/environments")) return jsonResponse({ environments: [] });
  return jsonResponse({ error: "unexpected" }, 500);
}

function renderPage() {
  fetchMock.mockImplementation((url: string | URL) => Promise.resolve(routeFetch(String(url))));
  const qc = new QueryClient({
    defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
  });
  const router = createMemoryRouter(
    [
      { path: "/scenarios/new", element: <ScenarioNewPage /> },
      { path: "/", element: <div>HOME</div> },
    ],
    { initialEntries: ["/scenarios/new"] },
  );
  render(
    <QueryClientProvider client={qc}>
      <RouterProvider router={router} />
    </QueryClientProvider>,
  );
}

describe("ScenarioNewPage — 잘못된 본문 검사 초안은 만들기·미리 실행을 막는다 (US5)", () => {
  it("YAML이 그대로(dirty 아님)여도 고칠 곳이 있는 초안이면 만들기·미리 실행 비활성 + 안내 + 떠남 가드", async () => {
    const user = userEvent.setup();
    renderPage();
    await user.click(await screen.findByRole("button", { name: new RegExp(ko.templates.getName) }));
    const create = await screen.findByRole("button", { name: ko.editor.create });
    await act(async () => {});
    const id = useScenarioEditor.getState().model!.steps[0].id;
    act(() => useScenarioEditor.getState().select(id));
    await user.click(screen.getByRole("button", { name: ko.editor.assertionsLegend }));
    const yamlBefore = useScenarioEditor.getState().yamlText;

    // 새 초안(경로 빈 글자)을 건드려 고칠 곳이 생기게 — YAML에는 쓰이지 않는다
    await user.click(screen.getByRole("button", { name: "+ 본문 검사 추가" }));
    const row = screen.getByRole("group", { name: "본문 검사 1" });
    fireEvent.change(within(row).getByRole("combobox", { name: "비교" }), {
      target: { value: "ne" },
    });
    expect(useScenarioEditor.getState().yamlText).toBe(yamlBefore); // dirty 아님
    expect(useScenarioEditor.getState().bodyDraftIssues()).toBe(1);
    expect(create).toBeDisabled();
    expect(screen.getByRole("button", { name: ko.editor.testRunRun })).toBeDisabled();
    expect(screen.getAllByText(BLOCKED)).toHaveLength(2);

    // 떠남 가드: dirty가 아니어도 초안 때문에 창이 뜬다
    await user.click(screen.getByRole("button", { name: ko.editor.cancel }));
    expect(await screen.findByRole("dialog", { name: ko.editor.unsavedTitle })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: ko.editor.stayEditing }));
    expect(screen.queryByText("HOME")).not.toBeInTheDocument();

    fireEvent.change(within(row).getByRole("textbox", { name: "JSON 경로" }), {
      target: { value: "$.ok" },
    });
    await waitFor(() => expect(create).toBeEnabled());
    expect(screen.getByRole("button", { name: ko.editor.testRunRun })).toBeEnabled();
    expect(screen.queryByText(BLOCKED)).not.toBeInTheDocument();
  });
});
