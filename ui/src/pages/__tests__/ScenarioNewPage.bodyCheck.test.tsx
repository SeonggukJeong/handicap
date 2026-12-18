import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ko } from "../../i18n/ko";
import { useScenarioEditor } from "../../scenario/store";
import { ScenarioNewPage } from "../ScenarioNewPage";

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
  it("앞뒤 살피기 → 만들기·미리 실행 비활성 + 안내, 떠남 가드, 고치면 활성", async () => {
    const user = userEvent.setup();
    renderPage();
    await user.click(await screen.findByRole("button", { name: new RegExp(ko.templates.getName) }));
    const create = await screen.findByRole("button", { name: ko.editor.create });
    await act(async () => {});
    const id = useScenarioEditor.getState().model!.steps[0].id;
    act(() => {
      useScenarioEditor
        .getState()
        .setStepBodyCheck(id, 0, { kind: "body", op: "matches", value: "ok" });
      useScenarioEditor.getState().select(id);
    });
    await user.click(screen.getByRole("button", { name: ko.editor.assertionsLegend }));
    const value = within(screen.getByRole("group", { name: "본문 검사 1" })).getByRole("textbox", {
      name: "값",
    });
    const yamlBefore = useScenarioEditor.getState().yamlText;

    fireEvent.change(value, { target: { value: "(?=a)" } });
    expect(useScenarioEditor.getState().yamlText).toBe(yamlBefore);
    expect(useScenarioEditor.getState().yamlError).toBeNull();
    expect(create).toBeDisabled();
    expect(screen.getByRole("button", { name: ko.editor.testRunRun })).toBeDisabled();
    expect(screen.getAllByText(ko.editor.bodyDraftBlocked)).toHaveLength(2);

    // 떠남 가드: 취소 → 다이얼로그
    await user.click(screen.getByRole("button", { name: ko.editor.cancel }));
    expect(await screen.findByRole("dialog", { name: ko.editor.unsavedTitle })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: ko.editor.stayEditing }));

    fireEvent.change(value, { target: { value: "ok2" } });
    await waitFor(() => expect(create).toBeEnabled());
    expect(screen.getByRole("button", { name: ko.editor.testRunRun })).toBeEnabled();
    expect(screen.queryByText(ko.editor.bodyDraftBlocked)).not.toBeInTheDocument();
  });
});
