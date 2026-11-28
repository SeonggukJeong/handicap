import { describe, it, expect, beforeEach, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
  JenniferCollectFields,
  initialJenniferValue,
  jenniferConfigOf,
  jenniferErrors,
  type JenniferFieldsValue,
} from "../JenniferCollectFields";
import type { JenniferConnection } from "../../../api/jennifer";
import { ko } from "../../../i18n/ko";

type Registered = Extract<JenniferConnection, { registered: true }>;

const fetchMock = vi.fn();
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

const LONG_NAME = "긴이름서비스" + "가".repeat(57);
const NAMES = [
  "테스트서비스A",
  "테스트서비스B",
  "테스트서비스C",
  "테스트서비스D",
  "테스트서비스E",
  "테스트서비스F",
  "테스트서비스G",
  "테스트서비스H",
  "테스트서비스I",
  "테스트서비스J",
  "테스트서비스K",
  LONG_NAME,
];
const PODS = [24, 10, 10, 8, 5, 5, 5, 5, 5, 5, 5, 4];
const DOMAINS = NAMES.map((name, i) => ({
  domain_id: 101 + i,
  name,
  instances_total: PODS[i],
  instances_live: PODS[i],
}));

const CONN: Registered = {
  registered: true,
  id: 1,
  name: "Jennifer",
  base_url: "http://10.0.0.10:7900",
  node_cores: 8,
  poll_seconds: 5,
  baselines: {
    "101": { mem_request_mb: 2048, mem_limit_mb: 4096, cpu_request_m: 500, cpu_limit_m: 2000 },
    "102": { mem_request_mb: 1024, mem_limit_mb: 2048 },
  },
};

const NONE: JenniferFieldsValue = {
  kind: "selection",
  selection: { mode: "none" },
  baselineEdits: {},
};
const selected = (...ids: number[]): JenniferFieldsValue => ({
  kind: "selection",
  selection: { mode: "selected", domainIds: ids },
  baselineEdits: {},
});
const ALL: JenniferFieldsValue = {
  kind: "selection",
  selection: { mode: "all" },
  baselineEdits: {},
};

function domainCalls(): unknown[][] {
  return fetchMock.mock.calls.filter(([url]) => String(url) === "/api/jennifer/domains");
}

function routeDomains(failWith?: number) {
  fetchMock.mockImplementation((url: string) => {
    if (String(url) === "/api/jennifer/domains") {
      return Promise.resolve(
        failWith
          ? jsonResponse({ error: "Jennifer가 응답하지 않았습니다(10초)." }, failWith)
          : jsonResponse({ domains: DOMAINS }),
      );
    }
    return Promise.resolve(jsonResponse({}, 404));
  });
}

type Harness = {
  connection: Registered | null;
  initial: JenniferFieldsValue;
  onChange: (v: JenniferFieldsValue) => void;
};

function Wrapper({ connection, initial, onChange }: Harness) {
  const [value, setValue] = useState(initial);
  return (
    <JenniferCollectFields
      connection={connection}
      value={value}
      onChange={(v) => {
        setValue(v);
        onChange(v);
      }}
      saveNoteKey="run"
    />
  );
}

function renderFields(h: Partial<Harness> = {}) {
  const onChange = h.onChange ?? vi.fn();
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const utils = render(
    <QueryClientProvider client={qc}>
      <Wrapper
        connection={h.connection === undefined ? CONN : h.connection}
        initial={h.initial ?? NONE}
        onChange={onChange}
      />
    </QueryClientProvider>,
  );
  return { ...utils, onChange: onChange as ReturnType<typeof vi.fn> };
}

const lastValue = (fn: ReturnType<typeof vi.fn>) =>
  fn.mock.calls[fn.mock.calls.length - 1][0] as Extract<JenniferFieldsValue, { kind: "selection" }>;

const rowOf = (name: string) => screen.getByRole("checkbox", { name }).closest("li") as HTMLElement;

describe("JenniferCollectFields", () => {
  it("renders_nothing_without_connection_and_value", () => {
    routeDomains();
    const { container } = renderFields({ connection: null, initial: NONE });
    expect(container).toBeEmptyDOMElement();
    expect(domainCalls()).toHaveLength(0);
  });

  it("orphan_notice_and_remove", async () => {
    routeDomains();
    const user = userEvent.setup();
    const config = { targets: [{ connection_id: 9, mode: "all" as const }] };
    const { onChange } = renderFields({
      connection: null,
      initial: { kind: "orphan", config },
    });
    expect(screen.getByText(ko.jennifer.orphan)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "수집 설정 제거" }));
    expect(onChange).toHaveBeenLastCalledWith({
      kind: "selection",
      selection: { mode: "none" },
      baselineEdits: {},
    });
    expect(screen.queryByText(ko.jennifer.orphan)).toBeNull();
  });

  it("moves_focus_to_selected_radio_after_removing_orphan", async () => {
    routeDomains();
    const user = userEvent.setup();
    const config = { targets: [{ connection_id: 9, mode: "all" as const }] };
    renderFields({ connection: CONN, initial: { kind: "orphan", config } });
    await user.click(screen.getByRole("button", { name: ko.jennifer.orphanRemove }));
    const group = screen.getByRole("radiogroup", { name: ko.jennifer.modeLabel });
    const checked = within(group).getByRole("radio", { checked: true });
    expect(document.activeElement).toBe(checked);
  });

  it("three_modes_radiogroup", () => {
    routeDomains();
    renderFields();
    const group = screen.getByRole("radiogroup", { name: ko.jennifer.modeLabel });
    const radios = within(group).getAllByRole("radio");
    expect(radios.map((r) => r.textContent)).toEqual([
      ko.jennifer.modeNone,
      ko.jennifer.modeAll,
      ko.jennifer.modeSelected,
    ]);
    expect(within(group).getByRole("radio", { name: ko.jennifer.modeNone })).toBeChecked();
  });

  it("none_hides_list", () => {
    routeDomains();
    renderFields();
    expect(screen.getByText(ko.jennifer.noneNote)).toBeInTheDocument();
    expect(screen.queryAllByRole("checkbox")).toHaveLength(0);
    expect(domainCalls()).toHaveLength(0);
  });

  it("selected_lists_domains_with_pod_counts", async () => {
    routeDomains();
    renderFields({ initial: selected() });
    expect(await screen.findAllByRole("checkbox")).toHaveLength(12);
    for (const n of NAMES) expect(screen.getByRole("checkbox", { name: n })).toBeInTheDocument();
    expect(within(rowOf("테스트서비스A")).getByText(ko.jennifer.pods(24))).toBeInTheDocument();
  });

  it("picking_updates_count_line", async () => {
    routeDomains();
    const user = userEvent.setup();
    renderFields({ initial: selected() });
    await screen.findAllByRole("checkbox");
    await user.click(screen.getByRole("checkbox", { name: "테스트서비스A" }));
    await user.click(screen.getByRole("checkbox", { name: "테스트서비스B" }));
    await user.click(screen.getByRole("checkbox", { name: "테스트서비스C" }));
    expect(
      screen.getByText(`${ko.jennifer.pickedCount(3)} · ${ko.jennifer.missingBaselines(1)}`),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("checkbox", { name: "테스트서비스C" }));
    expect(screen.getByText(ko.jennifer.pickedCount(2))).toBeInTheDocument();
    expect(screen.queryByText(/기준선 없는 도메인/)).toBeNull();
  });

  it("unchecked_rows_hide_baseline", async () => {
    routeDomains();
    renderFields({ initial: selected(101) });
    await screen.findAllByRole("checkbox");
    const off = within(rowOf("테스트서비스B"));
    expect(off.queryByText(ko.jennifer.baselineNone)).toBeNull();
    expect(off.queryByRole("button", { name: /^수정/ })).toBeNull();
    expect(off.queryByText(/requests \/ limits/)).toBeNull();
    expect(
      within(rowOf("테스트서비스A")).getByRole("button", { name: "수정 — 테스트서비스A" }),
    ).toBeVisible();
  });

  it("checked_row_shows_summary_or_none", async () => {
    routeDomains();
    renderFields({ initial: selected(101, 103) });
    await screen.findAllByRole("checkbox");
    const withBaseline = within(rowOf("테스트서비스A"));
    expect(screen.getByTestId("baseline-summary-101")).toHaveTextContent(
      /^메모리 2,048 \/ 4,096 MB · CPU 500 \/ 2,000 m \(requests \/ limits\)$/,
    );
    expect(withBaseline.getByRole("button", { name: "수정 — 테스트서비스A" })).toBeVisible();
    const without = within(rowOf("테스트서비스C"));
    expect(without.getByText(ko.jennifer.baselineNone)).toBeInTheDocument();
    expect(without.getByRole("button", { name: "수정 — 테스트서비스C" })).toBeVisible();
  });

  it("edit_opens_four_inputs_and_reports_edit", async () => {
    routeDomains();
    const user = userEvent.setup();
    const { onChange } = renderFields({ initial: selected(101) });
    await screen.findAllByRole("checkbox");
    const row = within(rowOf("테스트서비스A"));
    const toggle = row.getByRole("button", { name: "수정 — 테스트서비스A" });
    expect(toggle).toHaveAttribute("aria-expanded", "false");
    expect(row.queryByLabelText(/requests|limits/)).toBeNull();
    await user.click(toggle);
    expect(toggle).toHaveAttribute("aria-expanded", "true");
    for (const label of [
      ko.jennifer.memRequest,
      ko.jennifer.memLimit,
      ko.jennifer.cpuRequest,
      ko.jennifer.cpuLimit,
    ]) {
      expect(row.getByLabelText(`${label} 테스트서비스A`)).toBeInTheDocument();
    }
    const mem = row.getByLabelText(`${ko.jennifer.memRequest} 테스트서비스A`);
    await user.clear(mem);
    await user.type(mem, "3000");
    const v = lastValue(onChange);
    expect(Object.keys(v.baselineEdits)).toEqual(["101"]);
    expect(v.baselineEdits["101"]).toEqual({
      mem_request_mb: 3000,
      mem_limit_mb: 4096,
      cpu_request_m: 500,
      cpu_limit_m: 2000,
    });
  });

  it("clearing_all_four_reports_empty_entry", async () => {
    routeDomains();
    const user = userEvent.setup();
    const { onChange } = renderFields({ initial: selected(102) });
    await screen.findAllByRole("checkbox");
    const row = within(rowOf("테스트서비스B"));
    await user.click(row.getByRole("button", { name: "수정 — 테스트서비스B" }));
    await user.clear(row.getByLabelText(`${ko.jennifer.memRequest} 테스트서비스B`));
    await user.clear(row.getByLabelText(`${ko.jennifer.memLimit} 테스트서비스B`));
    expect(lastValue(onChange).baselineEdits["102"]).toEqual({});
    expect(row.getByText(ko.jennifer.baselineNone)).toBeInTheDocument();
  });

  it("baseline_out_of_range_is_error", async () => {
    routeDomains();
    const user = userEvent.setup();
    const { onChange } = renderFields({ initial: selected(101) });
    await screen.findAllByRole("checkbox");
    const row = within(rowOf("테스트서비스A"));
    await user.click(row.getByRole("button", { name: "수정 — 테스트서비스A" }));
    const mem = row.getByLabelText(`${ko.jennifer.memRequest} 테스트서비스A`);
    for (const bad of ["0", "10000001", "1.5"]) {
      await user.clear(mem);
      await user.type(mem, bad);
      expect(row.getByRole("alert")).toHaveTextContent(ko.jennifer.baselineRange);
      expect(jenniferErrors(lastValue(onChange)).length).toBeGreaterThan(0);
    }
    await user.clear(mem);
    await user.type(mem, "10000000");
    expect(row.queryByRole("alert")).toBeNull();
    expect(jenniferErrors(lastValue(onChange))).toEqual([]);
  });

  it("all_mode_checks_everything_disabled", async () => {
    routeDomains();
    renderFields({ initial: ALL });
    const boxes = await screen.findAllByRole("checkbox");
    expect(boxes).toHaveLength(12);
    for (const b of boxes) {
      expect(b).toBeChecked();
      expect(b).toBeDisabled();
    }
    expect(screen.getAllByRole("button", { name: /^수정 — / })).toHaveLength(12);
    expect(screen.getByText(ko.jennifer.allNote(12, 91))).toBeInTheDocument();
  });

  it("list_failure_shows_reason_and_reload", async () => {
    routeDomains(502);
    const user = userEvent.setup();
    renderFields({ initial: ALL });
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(
      ko.jennifer.listFailed("Jennifer가 응답하지 않았습니다(10초)."),
    );
    expect(screen.getByText(ko.jennifer.allWithoutList)).toBeInTheDocument();
    expect(domainCalls()).toHaveLength(1);
    await user.click(within(alert).getByRole("button", { name: ko.jennifer.reloadShort }));
    await waitFor(() => expect(domainCalls()).toHaveLength(2));
  });

  it("selected_zero_is_error", () => {
    expect(jenniferErrors(selected())).toContain(ko.jennifer.selectedNeedsOne);
    expect(jenniferErrors(selected(101))).toEqual([]);
    expect(jenniferErrors(NONE)).toEqual([]);
    expect(jenniferErrors(ALL)).toEqual([]);
  });

  it("selected_65_is_error", () => {
    const ids = Array.from({ length: 65 }, (_, i) => i + 1);
    expect(jenniferErrors(selected(...ids))).toContain(ko.jennifer.selectedTooMany);
    expect(jenniferErrors(selected(...ids.slice(0, 64)))).toEqual([]);
  });

  it("long_name_has_title", async () => {
    routeDomains();
    renderFields({ initial: selected() });
    await screen.findAllByRole("checkbox");
    const name = screen.getByTitle(LONG_NAME);
    expect(name).toHaveClass("truncate");
    expect(name).toHaveTextContent(LONG_NAME);
  });

  it("unchecking_drops_that_domains_edit", async () => {
    routeDomains();
    const user = userEvent.setup();
    const { onChange } = renderFields({ initial: selected(101, 102) });
    await screen.findAllByRole("checkbox");
    const row = within(rowOf("테스트서비스A"));
    await user.click(row.getByRole("button", { name: "수정 — 테스트서비스A" }));
    const mem = row.getByLabelText(`${ko.jennifer.memRequest} 테스트서비스A`);
    await user.clear(mem);
    await user.type(mem, "3000");
    expect(Object.keys(lastValue(onChange).baselineEdits)).toEqual(["101"]);
    await user.click(screen.getByRole("checkbox", { name: "테스트서비스A" }));
    expect(lastValue(onChange).baselineEdits).toEqual({});
  });

  it("switching_to_none_drops_edits", async () => {
    routeDomains();
    const user = userEvent.setup();
    const { onChange } = renderFields({ initial: selected(101) });
    await screen.findAllByRole("checkbox");
    const row = within(rowOf("테스트서비스A"));
    await user.click(row.getByRole("button", { name: "수정 — 테스트서비스A" }));
    const mem = row.getByLabelText(`${ko.jennifer.memRequest} 테스트서비스A`);
    await user.clear(mem);
    await user.type(mem, "3000");
    await user.click(screen.getByRole("radio", { name: ko.jennifer.modeNone }));
    expect(lastValue(onChange)).toEqual({
      kind: "selection",
      selection: { mode: "none" },
      baselineEdits: {},
    });
  });
});

const memInput = (name: string) =>
  within(rowOf(name)).getByLabelText(`${ko.jennifer.memRequest} ${name}`) as HTMLInputElement;
const openEdit = async (user: ReturnType<typeof userEvent.setup>, name: string) =>
  user.click(within(rowOf(name)).getByRole("button", { name: `수정 — ${name}` }));

describe("JenniferCollectFields — 버려진 편집·목록 실패·입력 검증", () => {
  it("none_then_selected_forgets_open_form_and_draft", async () => {
    routeDomains();
    const user = userEvent.setup();
    const { onChange } = renderFields({ initial: selected(101) });
    await screen.findAllByRole("checkbox");
    await openEdit(user, "테스트서비스A");
    await user.clear(memInput("테스트서비스A"));
    await user.type(memInput("테스트서비스A"), "3000");
    await user.click(screen.getByRole("radio", { name: ko.jennifer.modeNone }));
    await user.click(screen.getByRole("radio", { name: ko.jennifer.modeSelected }));
    await screen.findAllByRole("checkbox");
    expect(lastValue(onChange).baselineEdits).toEqual({});
    expect(within(rowOf("테스트서비스A")).queryByLabelText(/requests/)).toBeNull();
    await openEdit(user, "테스트서비스A");
    expect(memInput("테스트서비스A").value).toBe("2048");
  });

  it("all_then_selected_forgets_pruned_rows", async () => {
    routeDomains();
    const user = userEvent.setup();
    renderFields({ initial: selected(101) });
    await screen.findAllByRole("checkbox");
    await user.click(screen.getByRole("radio", { name: ko.jennifer.modeAll }));
    await openEdit(user, "테스트서비스E");
    await user.type(memInput("테스트서비스E"), "3000");
    await user.click(screen.getByRole("radio", { name: ko.jennifer.modeSelected }));
    await user.click(screen.getByRole("checkbox", { name: "테스트서비스E" }));
    expect(within(rowOf("테스트서비스E")).queryByLabelText(/requests/)).toBeNull();
    await openEdit(user, "테스트서비스E");
    expect(memInput("테스트서비스E").value).toBe("");
  });

  it("list_failure_shows_picked_rows", async () => {
    routeDomains(502);
    const user = userEvent.setup();
    const { onChange } = renderFields({ initial: selected(101, 102) });
    await screen.findByRole("alert");
    expect(screen.getByText(ko.jennifer.pickedCount(2))).toBeInTheDocument();
    const a = screen.getByRole("checkbox", { name: ko.jennifer.domainIdOnly(101) });
    expect(a).toBeChecked();
    expect(screen.getByTitle("도메인 102")).toBeInTheDocument();
    expect(screen.queryByText(/지금 목록에 없음/)).toBeNull();
    await user.click(a);
    expect(lastValue(onChange).selection).toEqual({ mode: "selected", domainIds: [102] });
    expect(screen.getByText(ko.jennifer.pickedCount(1))).toBeInTheDocument();
  });

  it("unlisted_id_shows_name_and_missing_count_matches_rows", async () => {
    routeDomains();
    renderFields({ initial: selected(101, 999) });
    await screen.findAllByRole("checkbox");
    const row = within(
      screen
        .getByRole("checkbox", { name: ko.jennifer.unlistedDomain(999) })
        .closest("li") as HTMLElement,
    );
    expect(screen.getByTitle(ko.jennifer.unlistedDomain(999))).toBeInTheDocument();
    expect(screen.getByTitle("도메인 999 (지금 목록에 없음)")).toBeInTheDocument();
    expect(row.getByText(ko.jennifer.baselineNone)).toBeInTheDocument();
    expect(
      row.getByRole("button", { name: `수정 — ${ko.jennifer.unlistedDomain(999)}` }),
    ).toBeVisible();
    expect(
      screen.getByText(`${ko.jennifer.pickedCount(2)} · ${ko.jennifer.missingBaselines(1)}`),
    ).toBeInTheDocument();
    expect(screen.getAllByText(ko.jennifer.baselineNone)).toHaveLength(1);
  });

  it.each(["1e", "1.5", "-1", " 5", "0", "10000001"])("invalid_text_%s_is_error", async (bad) => {
    routeDomains();
    const user = userEvent.setup();
    const { onChange } = renderFields({ initial: selected(101) });
    await screen.findAllByRole("checkbox");
    await openEdit(user, "테스트서비스A");
    const mem = memInput("테스트서비스A");
    expect(mem).toHaveAttribute("type", "text");
    expect(mem).toHaveAttribute("inputmode", "numeric");
    await user.clear(mem);
    await user.type(mem, bad);
    expect(within(rowOf("테스트서비스A")).getByRole("alert")).toHaveTextContent(
      ko.jennifer.baselineRange,
    );
    expect(jenniferErrors(lastValue(onChange))).toContain(ko.jennifer.baselineRange);
  });

  it("blank_field_means_no_value_not_error", async () => {
    routeDomains();
    const user = userEvent.setup();
    const { onChange } = renderFields({ initial: selected(101) });
    await screen.findAllByRole("checkbox");
    await openEdit(user, "테스트서비스A");
    await user.clear(memInput("테스트서비스A"));
    expect(within(rowOf("테스트서비스A")).queryByRole("alert")).toBeNull();
    expect(jenniferErrors(lastValue(onChange))).toEqual([]);
    expect(lastValue(onChange).baselineEdits["101"]).toEqual({
      mem_limit_mb: 4096,
      cpu_request_m: 500,
      cpu_limit_m: 2000,
    });
  });

  it("aria_controls_only_while_form_rendered", async () => {
    routeDomains();
    const user = userEvent.setup();
    renderFields({ initial: selected(101) });
    await screen.findAllByRole("checkbox");
    const btn = within(rowOf("테스트서비스A")).getByRole("button", {
      name: "수정 — 테스트서비스A",
    });
    expect(btn).not.toHaveAttribute("aria-controls");
    await user.click(btn);
    const id = btn.getAttribute("aria-controls");
    expect(id).toBeTruthy();
    expect(document.getElementById(id as string)).not.toBeNull();
  });

  it("inputs_have_blank_placeholder_and_summary_is_styled", async () => {
    routeDomains();
    const user = userEvent.setup();
    renderFields({ initial: selected(101) });
    await screen.findAllByRole("checkbox");
    await openEdit(user, "테스트서비스A");
    for (const label of [
      ko.jennifer.memRequest,
      ko.jennifer.memLimit,
      ko.jennifer.cpuRequest,
      ko.jennifer.cpuLimit,
    ]) {
      expect(screen.getByLabelText(`${label} 테스트서비스A`)).toHaveAttribute(
        "placeholder",
        ko.jennifer.baselineBlank,
      );
    }
    const summary = screen.getByTestId("baseline-summary-101");
    expect(summary).toHaveClass("leading-[18px]");
    expect(within(summary).getByText("메모리")).toHaveClass("text-slate-500");
    expect(within(summary).getByText("CPU")).toHaveClass("text-slate-500");
    expect(within(summary).getByText(ko.jennifer.summarySuffix)).toHaveClass("text-slate-500");
    expect(summary.textContent).toMatch(/\d/);
    expect(summary).not.toHaveClass("text-slate-500");
    expect(summary.closest(".text-slate-500")).toBeNull();
    const muted = summary.querySelectorAll(".text-slate-500");
    expect(muted.length).toBeGreaterThan(0);
    for (const el of Array.from(muted)) expect(el.textContent).not.toMatch(/\d/);
  });
});

describe("initialJenniferValue / jenniferConfigOf", () => {
  const cfg = { targets: [{ connection_id: 1, mode: "selected" as const, domain_ids: [101] }] };

  it("wraps selectionFromConfig", () => {
    expect(initialJenniferValue(undefined, { id: 1 })).toEqual(NONE);
    expect(initialJenniferValue(cfg, { id: 1 })).toEqual(selected(101));
    expect(initialJenniferValue(cfg, { id: 2 })).toEqual({ kind: "orphan", config: cfg });
    expect(initialJenniferValue(cfg, null)).toEqual({ kind: "orphan", config: cfg });
  });

  it("config round trip", () => {
    expect(jenniferConfigOf(selected(101), 1)).toEqual(cfg);
    expect(jenniferConfigOf(NONE, 1)).toBeUndefined();
    expect(jenniferConfigOf(NONE, undefined)).toBeUndefined();
    expect(jenniferConfigOf({ kind: "orphan", config: cfg }, undefined)).toBe(cfg);
  });
});
