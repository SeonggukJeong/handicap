import { describe, it, expect, beforeEach, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { JenniferConnectionSection } from "../JenniferConnectionSection";
import { ko } from "../../../i18n/ko";

const fetchMock = vi.fn();
let qc: QueryClient;

beforeEach(() => {
  fetchMock.mockReset();
  vi.stubGlobal("fetch", fetchMock);
});

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });
}

const UNREGISTERED = { registered: false };
const REGISTERED = {
  registered: true,
  id: 1,
  name: "Jennifer",
  base_url: "http://10.0.0.10:7900",
  node_cores: 8,
  poll_seconds: 5,
  baselines: {},
};

type Calls = { method: string; url: string; body: unknown }[];

function route(initial: unknown, overrides: Record<string, () => Response> = {}): Calls {
  const calls: Calls = [];
  let current = initial;
  fetchMock.mockImplementation((url: string, init?: RequestInit) => {
    const method = init?.method ?? "GET";
    const body = init?.body ? JSON.parse(String(init.body)) : undefined;
    calls.push({ method, url: String(url), body });
    const key = `${method} ${String(url)}`;
    if (overrides[key]) return Promise.resolve(overrides[key]());
    if (key === "GET /api/jennifer/connection") return Promise.resolve(jsonResponse(current));
    if (key === "PUT /api/jennifer/connection") {
      const stored = { ...(body as Record<string, unknown>) };
      delete stored.token;
      current = { ...REGISTERED, ...stored, registered: true };
      return Promise.resolve(jsonResponse(current));
    }
    if (key === "DELETE /api/jennifer/connection") {
      current = UNREGISTERED;
      return Promise.resolve(new Response(null, { status: 204 }));
    }
    return Promise.resolve(jsonResponse({}, 404));
  });
  return calls;
}

function renderSection() {
  qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={qc}>
      <JenniferConnectionSection />
    </QueryClientProvider>,
  );
}

const toggle = () => screen.getByRole("button", { name: ko.jennifer.settingsTitle });
const puts = (calls: Calls) => calls.filter((c) => c.method === "PUT");

async function expand(user: ReturnType<typeof userEvent.setup>) {
  await user.click(await screen.findByRole("button", { name: ko.jennifer.settingsTitle }));
}

describe("JenniferConnectionSection", () => {
  it("collapsed_by_default_unregistered", async () => {
    route(UNREGISTERED);
    const { container } = renderSection();
    expect(await screen.findByText(ko.jennifer.notRegistered)).toBeInTheDocument();
    expect(toggle()).toHaveAttribute("aria-expanded", "false");
    expect(container.querySelector("input")).toBeNull();
  });

  it("shows_registered_badge", async () => {
    route(REGISTERED);
    const { container } = renderSection();
    expect(await screen.findByText(ko.jennifer.registered)).toBeInTheDocument();
    expect(toggle()).toHaveAttribute("aria-expanded", "false");
    expect(container.querySelector("input")).toBeNull();
  });

  it("expand_shows_four_fields", async () => {
    route(UNREGISTERED);
    const user = userEvent.setup();
    renderSection();
    await expand(user);
    expect(toggle()).toHaveAttribute("aria-expanded", "true");
    expect(screen.getByLabelText(ko.jennifer.urlLabel)).toBeInTheDocument();
    expect(screen.getByLabelText(ko.jennifer.tokenLabel)).toBeInTheDocument();
    expect(screen.getByLabelText(new RegExp(ko.jennifer.coresLabel))).toBeInTheDocument();
    expect(screen.getByLabelText(ko.jennifer.pollLabel)).toHaveValue(5);
  });

  it("token_input_is_password_when_unregistered", async () => {
    route(UNREGISTERED);
    const user = userEvent.setup();
    renderSection();
    await expand(user);
    expect(screen.getByLabelText(ko.jennifer.tokenLabel)).toHaveAttribute("type", "password");
  });

  it("token_input_is_not_autofilled", async () => {
    route(UNREGISTERED);
    const user = userEvent.setup();
    renderSection();
    await expand(user);
    expect(screen.getByLabelText(ko.jennifer.tokenLabel)).toHaveAttribute(
      "autocomplete",
      "new-password",
    );
  });

  it("token_hidden_after_save", async () => {
    route(REGISTERED);
    const user = userEvent.setup();
    const { container } = renderSection();
    await expand(user);
    expect(screen.getByText(ko.jennifer.tokenSaved)).toBeInTheDocument();
    expect(container.querySelector("input[type=password]")).toBeNull();
    await user.click(screen.getByRole("button", { name: ko.jennifer.tokenChange }));
    expect(container.querySelector("input[type=password]")).not.toBeNull();
  });

  it("save_sends_body_without_token_when_unchanged", async () => {
    const calls = route(REGISTERED);
    const user = userEvent.setup();
    renderSection();
    await expand(user);
    const cores = screen.getByLabelText(new RegExp(ko.jennifer.coresLabel));
    await user.clear(cores);
    await user.type(cores, "16");
    await user.click(screen.getByRole("button", { name: ko.jennifer.save }));
    await waitFor(() => expect(puts(calls)).toHaveLength(1));
    const body = puts(calls)[0].body as Record<string, unknown>;
    expect(body).not.toHaveProperty("token");
    expect(body.node_cores).toBe(16);
    expect(body.base_url).toBe("http://10.0.0.10:7900");
    expect(body.poll_seconds).toBe(5);
  });

  it("save_sends_token_and_forgets_it_after_success", async () => {
    const calls = route(UNREGISTERED);
    const user = userEvent.setup();
    const { container } = renderSection();
    await expand(user);
    await user.type(screen.getByLabelText(ko.jennifer.urlLabel), "http://10.0.0.10:7900");
    await user.type(screen.getByLabelText(ko.jennifer.tokenLabel), "tok-test-1");
    await user.click(screen.getByRole("button", { name: ko.jennifer.save }));
    await waitFor(() => expect(puts(calls)).toHaveLength(1));
    expect((puts(calls)[0].body as Record<string, unknown>).token).toBe("tok-test-1");
    expect(await screen.findByText(ko.jennifer.tokenSaved)).toBeInTheDocument();
    expect(container.querySelector("input[type=password]")).toBeNull();
    expect(container.innerHTML).not.toContain("tok-test-1");
  });

  it("token_not_kept_in_mutation_cache", async () => {
    const calls = route(UNREGISTERED);
    const user = userEvent.setup();
    renderSection();
    await expand(user);
    await user.type(screen.getByLabelText(ko.jennifer.urlLabel), "http://10.0.0.10:7900");
    await user.type(screen.getByLabelText(ko.jennifer.tokenLabel), "tok-test-1");
    await user.click(screen.getByRole("button", { name: ko.jennifer.save }));
    await waitFor(() => expect(puts(calls)).toHaveLength(1));
    await screen.findByText(ko.jennifer.tokenSaved);
    await waitFor(() => expect(qc.getMutationCache().getAll()).toHaveLength(0));
  });

  it("save_sends_null_cores_when_blank", async () => {
    const calls = route(REGISTERED);
    const user = userEvent.setup();
    renderSection();
    await expand(user);
    await user.clear(screen.getByLabelText(new RegExp(ko.jennifer.coresLabel)));
    await user.click(screen.getByRole("button", { name: ko.jennifer.save }));
    await waitFor(() => expect(puts(calls)).toHaveLength(1));
    expect((puts(calls)[0].body as Record<string, unknown>).node_cores).toBeNull();
  });

  it("url_change_requires_token", async () => {
    const calls = route(REGISTERED);
    const user = userEvent.setup();
    renderSection();
    await expand(user);
    expect(screen.queryByLabelText(ko.jennifer.tokenLabel)).toBeNull();
    const url = screen.getByLabelText(ko.jennifer.urlLabel);
    await user.clear(url);
    await user.type(url, "http://10.0.0.11:7900");
    const token = screen.getByLabelText(ko.jennifer.tokenLabel);
    expect(token).toHaveAttribute("type", "password");
    await user.click(screen.getByRole("button", { name: ko.jennifer.save }));
    expect(puts(calls)).toHaveLength(0);
    expect(await screen.findByRole("alert")).toHaveTextContent(ko.jennifer.tokenRequired);
    expect(token).toHaveAttribute("aria-invalid", "true");
  });

  it.each([
    ["poll", ko.jennifer.pollLabel, "4"],
    ["poll", ko.jennifer.pollLabel, "61"],
    ["cores", ko.jennifer.coresLabel, "0"],
    ["cores", ko.jennifer.coresLabel, "1025"],
  ])("range_errors_block_save %s %s", async (_k, label, value) => {
    const calls = route(REGISTERED);
    const user = userEvent.setup();
    renderSection();
    await expand(user);
    const input = screen.getByLabelText(new RegExp(label));
    await user.clear(input);
    await user.type(input, value);
    expect(await screen.findByRole("alert")).toHaveTextContent(ko.opsSettings.outOfRange);
    await user.click(screen.getByRole("button", { name: ko.jennifer.save }));
    expect(puts(calls)).toHaveLength(0);
  });

  it("check_calls_domains_and_shows_count", async () => {
    const domains = Array.from({ length: 12 }, (_, i) => ({
      domain_id: i + 1,
      name: `테스트서비스${i}`,
      instances_total: 2,
      instances_live: 2,
    }));
    const calls = route(REGISTERED, {
      "GET /api/jennifer/domains": () => jsonResponse({ domains }),
    });
    const user = userEvent.setup();
    renderSection();
    await expand(user);
    await user.click(screen.getByRole("button", { name: ko.jennifer.check }));
    expect(await screen.findByText(ko.jennifer.checkOk(12))).toBeInTheDocument();
    expect(calls.some((c) => c.url === "/api/jennifer/domains")).toBe(true);
  });

  it("check_failure_shows_server_reason", async () => {
    route(REGISTERED, {
      "GET /api/jennifer/domains": () =>
        jsonResponse({ error: "Jennifer가 오류 응답을 보냈습니다(상태 코드 401)" }, 502),
    });
    const user = userEvent.setup();
    renderSection();
    await expand(user);
    await user.click(screen.getByRole("button", { name: ko.jennifer.check }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      ko.jennifer.checkFailed("Jennifer가 오류 응답을 보냈습니다(상태 코드 401)"),
    );
  });

  it("check_disabled_when_dirty", async () => {
    route(REGISTERED);
    const user = userEvent.setup();
    renderSection();
    await expand(user);
    expect(screen.getByRole("button", { name: ko.jennifer.check })).toBeInTheDocument();
    await user.type(screen.getByLabelText(new RegExp(ko.jennifer.coresLabel)), "1");
    expect(screen.queryByRole("button", { name: ko.jennifer.check })).toBeNull();
    expect(screen.getByText(ko.jennifer.checkNeedsSave)).toBeInTheDocument();
  });

  it("remove_asks_then_deletes", async () => {
    const calls = route(REGISTERED);
    const user = userEvent.setup();
    renderSection();
    await expand(user);
    await user.click(screen.getByRole("button", { name: ko.jennifer.remove }));
    const group = screen.getByRole("group", { name: ko.jennifer.remove });
    expect(within(group).getByText(ko.jennifer.removeConfirm)).toBeInTheDocument();
    expect(calls.some((c) => c.method === "DELETE")).toBe(false);
    await user.click(within(group).getByRole("button", { name: ko.jennifer.removeYes }));
    await waitFor(() => expect(calls.some((c) => c.method === "DELETE")).toBe(true));
    expect(await screen.findByText(ko.jennifer.notRegistered)).toBeInTheDocument();
  });

  it("remove_can_be_cancelled", async () => {
    const calls = route(REGISTERED);
    const user = userEvent.setup();
    renderSection();
    await expand(user);
    await user.click(screen.getByRole("button", { name: ko.jennifer.remove }));
    await user.click(screen.getByRole("button", { name: ko.common.cancel }));
    expect(screen.queryByRole("group", { name: ko.jennifer.remove })).toBeNull();
    expect(calls.some((c) => c.method === "DELETE")).toBe(false);
  });

  it("server_error_on_save_is_shown", async () => {
    route(REGISTERED, {
      "PUT /api/jennifer/connection": () =>
        jsonResponse({ error: "주소가 올바르지 않습니다" }, 400),
    });
    const user = userEvent.setup();
    renderSection();
    await expand(user);
    const cores = screen.getByLabelText(new RegExp(ko.jennifer.coresLabel));
    await user.clear(cores);
    await user.type(cores, "4");
    await user.click(screen.getByRole("button", { name: ko.jennifer.save }));
    expect(await screen.findByRole("alert")).toHaveTextContent("주소가 올바르지 않습니다");
  });
  it("token_cleared_when_its_field_hides_again", async () => {
    route(REGISTERED);
    const user = userEvent.setup();
    renderSection();
    await expand(user);
    const url = screen.getByLabelText(ko.jennifer.urlLabel);
    await user.clear(url);
    await user.type(url, "http://10.0.0.11:7900");
    await user.type(screen.getByLabelText(ko.jennifer.tokenLabel), "tok-test-2");
    await user.clear(url);
    await user.type(url, "http://10.0.0.10:7900");
    expect(screen.queryByLabelText(ko.jennifer.tokenLabel)).toBeNull();
    expect(screen.queryByText(ko.jennifer.checkNeedsSave)).toBeNull();
    expect(screen.getByRole("button", { name: ko.jennifer.check })).toBeInTheDocument();
    await user.clear(url);
    await user.type(url, "http://10.0.0.11:7900");
    expect(screen.getByLabelText(ko.jennifer.tokenLabel)).toHaveValue("");
  });

  it("focus_moves_into_confirm_and_back_on_cancel", async () => {
    route(REGISTERED);
    const user = userEvent.setup();
    renderSection();
    await expand(user);
    await user.click(screen.getByRole("button", { name: ko.jennifer.remove }));
    const group = screen.getByRole("group", { name: ko.jennifer.remove });
    expect(within(group).getByRole("button", { name: ko.jennifer.removeYes })).toHaveFocus();
    await user.click(within(group).getByRole("button", { name: ko.common.cancel }));
    expect(screen.getByRole("button", { name: ko.jennifer.remove })).toHaveFocus();
  });

  it("whole_header_row_toggles_with_one_tab_stop", async () => {
    route(REGISTERED);
    const user = userEvent.setup();
    renderSection();
    await screen.findByText(ko.jennifer.registered);
    await user.click(screen.getByText(ko.jennifer.registered));
    expect(toggle()).toHaveAttribute("aria-expanded", "true");
    await user.click(screen.getByText(ko.jennifer.settingsHint));
    expect(toggle()).toHaveAttribute("aria-expanded", "false");
    const row = toggle().parentElement as HTMLElement;
    expect(row).toHaveClass("cursor-pointer");
    expect(row.querySelectorAll("button")).toHaveLength(1);
    await user.click(toggle());
    expect(toggle()).toHaveAttribute("aria-expanded", "true");
  });

  it("aria_controls_only_when_body_rendered", async () => {
    let release: (r: Response) => void = () => {};
    fetchMock.mockImplementation(() => new Promise<Response>((resolve) => (release = resolve)));
    const user = userEvent.setup();
    renderSection();
    await user.click(await screen.findByRole("button", { name: ko.jennifer.settingsTitle }));
    expect(toggle()).not.toHaveAttribute("aria-controls");
    release(jsonResponse(REGISTERED));
    await screen.findByLabelText(ko.jennifer.urlLabel);
    const id = toggle().getAttribute("aria-controls");
    expect(id).toBeTruthy();
    expect(document.getElementById(id as string)).not.toBeNull();
  });

  it("url_input_is_full_width_and_caret_inherits_the_header_size", async () => {
    route(REGISTERED);
    const user = userEvent.setup();
    renderSection();
    await expand(user);
    expect(screen.getByLabelText(ko.jennifer.urlLabel).parentElement).not.toHaveClass("max-w-md");
    const caret = toggle().querySelector("[aria-hidden=true]") as HTMLElement;
    expect(caret.className).not.toMatch(/(^|\s)text-(xs|sm|base|lg|xl|\d?xl|\[)/);
  });

  it("check_failure_with_empty_server_message_falls_back_to_the_status", async () => {
    route(REGISTERED, {
      "GET /api/jennifer/domains": () => jsonResponse({ error: "" }, 502),
    });
    const user = userEvent.setup();
    renderSection();
    await expand(user);
    await user.click(screen.getByRole("button", { name: ko.jennifer.check }));
    expect(await screen.findByRole("alert")).toHaveTextContent(ko.jennifer.checkFailed("HTTP 502"));
  });

  it("failed_delete_returns_focus_to_the_remove_button", async () => {
    route(REGISTERED, {
      "DELETE /api/jennifer/connection": () => jsonResponse({ error: "지우지 못했습니다" }, 500),
    });
    const user = userEvent.setup();
    renderSection();
    await expand(user);
    await user.click(screen.getByRole("button", { name: ko.jennifer.remove }));
    const group = screen.getByRole("group", { name: ko.jennifer.remove });
    await user.click(within(group).getByRole("button", { name: ko.jennifer.removeYes }));
    expect(await screen.findByText("지우지 못했습니다")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: ko.jennifer.remove })).toHaveFocus();
  });
});
