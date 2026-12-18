import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { DataBinding, SetupShare } from "../../../api/schemas";
import { parseScenarioDoc } from "../../../scenario/yamlDoc";
import { SetupRunsLine, SetupShareField } from "../SetupShareField";
import { setupShareView, type SetupShareInput } from "../setupShareView";

function scenarioOf(yaml: string) {
  const r = parseScenarioDoc(yaml);
  if (!("model" in r)) throw new Error(`parse failed: ${r.error}`);
  return r.model;
}

const LOGIN = `version: 1
name: t
setup:
  steps:
    - { id: "01HX0000000000000000000001", name: login, type: http, request: { method: POST, url: "http://h/login", body: { form: { u: "{{username}}", p: "{{password}}", c: "{{clientId}}" } } }, assert: [] }
steps: []
`;
const NO_VARS = `version: 1
name: t
setup:
  steps:
    - { id: "01HX0000000000000000000001", name: login, type: http, request: { method: GET, url: "http://h/ping" }, assert: [] }
steps: []
`;

const acct: DataBinding = {
  dataset_id: "d1",
  policy: "per_vu",
  mappings: [
    { kind: "column", var: "username", column: "u" },
    { kind: "column", var: "password", column: "p" },
  ],
};
const acctExtra: DataBinding = {
  ...acct,
  mappings: [...acct.mappings, { kind: "column", var: "orderNo", column: "o" }],
};

function input(over: Partial<SetupShareInput> = {}): SetupShareInput {
  return {
    scenario: scenarioOf(LOGIN),
    loadModel: "open",
    rateMode: "fixed",
    vus: null,
    vuPeak: null,
    maxInFlight: 200,
    bindings: [],
    datasets: [{ id: "d1", name: "accounts.csv", row_count: 5 }],
    simpleMode: false,
    poolMode: false,
    selected: null,
    ...over,
  };
}

function setup(over: Partial<SetupShareInput> = {}, extra: { notices?: React.ReactNode } = {}) {
  const i = input(over);
  const onSelect = vi.fn();
  const onSwitchToDetailed = vi.fn();
  const view = setupShareView(i);
  const utils = render(
    <SetupShareField
      view={view}
      selected={i.selected}
      onSelect={onSelect}
      onSwitchToDetailed={onSwitchToDetailed}
      notices={extra.notices}
      radioName="setup-share"
    />,
  );
  return { ...utils, onSelect, onSwitchToDetailed, view };
}

const ROW1 = { name: "슬롯마다 한 번씩" };
const ROW2 = { name: "딱 한 번만" };
const ROW3 = { name: "데이터 한 행에 한 번씩" };

describe("SetupShareField", () => {
  it("renders_three_rows_with_counts", () => {
    setup({ bindings: [acct] });
    expect(screen.getByText("준비 스텝을 몇 번 실행할까요?")).toBeInTheDocument();
    const r1 = screen.getByRole("radio", ROW1);
    const r2 = screen.getByRole("radio", ROW2);
    const r3 = screen.getByRole("radio", ROW3);
    for (const r of [r1, r2, r3]) expect(r).toHaveAttribute("name", "setup-share");
    expect(screen.getByText("최대 200번 실행")).toBeInTheDocument();
    expect(screen.getByText("1번 실행")).toBeInTheDocument();
    expect(screen.getByText("5번 실행")).toBeInTheDocument();
    expect(r3).toBeEnabled();
    expect(screen.getByText(/^행마다 바뀌는 값:/).textContent).toBe(
      "행마다 바뀌는 값: username, password · 고정된 값: clientId",
    );
    expect(
      screen.getByText("예: 로그인이라면 슬롯(동시 요청 상한) 200개가 각자 로그인합니다."),
    ).toBeInTheDocument();
    expect(
      screen.getByText("예: 한 번 로그인해서 받은 토큰을 모두가 함께 씁니다."),
    ).toBeInTheDocument();
    expect(
      screen.getByText("예: 계정 5개로 한 번씩 로그인하고, 토큰 5개를 나눠 씁니다."),
    ).toBeInTheDocument();
    // 라디오 접근명은 제목뿐 — 횟수·예시는 aria-describedby
    expect(r1).toHaveAccessibleDescription(
      "최대 200번 실행 예: 로그인이라면 슬롯(동시 요청 상한) 200개가 각자 로그인합니다.",
    );
  });

  it("vu_unit_titles_and_examples", () => {
    setup({ loadModel: "closed", vus: 50, maxInFlight: null, selected: "once" });
    expect(screen.getByRole("radio", { name: "VU마다 한 번씩" })).toBeInTheDocument();
    expect(screen.getByText("50번 실행")).toBeInTheDocument();
    expect(screen.getByText("예: 로그인이라면 VU 50개가 각자 로그인합니다.")).toBeInTheDocument();
    expect(screen.getByRole("radio", ROW2)).toBeChecked();
  });

  it("unknown_count_leaves_count_blank_and_uses_new_examples", () => {
    setup({ maxInFlight: null, bindings: [acct], datasets: null });
    expect(screen.getByText("예: 로그인이라면 슬롯마다 각자 로그인합니다.")).toBeInTheDocument();
    expect(
      screen.getByText("예: 계정마다 한 번씩 로그인하고, 받은 토큰을 나눠 씁니다."),
    ).toBeInTheDocument();
    expect(screen.getAllByText(/번 실행$/)).toHaveLength(1);
  });

  it("selecting_calls_onSelect", async () => {
    const user = userEvent.setup();
    const { onSelect } = setup({ bindings: [acct], selected: "per_row" });
    await user.click(screen.getByRole("radio", ROW2));
    expect(onSelect).toHaveBeenLastCalledWith("once");
    await user.click(screen.getByRole("radio", ROW1));
    expect(onSelect).toHaveBeenLastCalledWith(null);
    // 줄 제목 글자를 눌러도 같은 라디오가 골라진다(줄 전체를 덮는 label)
    await user.click(screen.getByText("딱 한 번만"));
    expect(onSelect).toHaveBeenLastCalledWith("once");
  });

  it("stretched_label_has_content_overlay_class", () => {
    setup();
    const label = screen.getByText("딱 한 번만");
    expect(label.tagName).toBe("LABEL");
    for (const c of ["after:absolute", "after:inset-0", "after:content-['']"])
      expect(label).toHaveClass(c);
  });

  it("unconnected_row_is_disabled_with_guidance", () => {
    setup();
    expect(screen.getByRole("radio", ROW3)).toBeDisabled();
    expect(screen.getAllByText(/번 실행$/)).toHaveLength(2); // 셋째 줄엔 횟수가 없다
    const guide = screen.getByText(/^준비 스텝에서 쓰는 값\(/);
    expect(guide.textContent).toBe(
      "준비 스텝에서 쓰는 값(username, password, clientId) 중 행마다 달라질 값을 위에서 데이터셋에 연결하세요.",
    );
    expect(within(guide).getByText("username, password, clientId")).toHaveClass("font-mono");
  });

  it("simple_mode_offers_switch", async () => {
    const user = userEvent.setup();
    const { onSwitchToDetailed } = setup({ simpleMode: true });
    expect(screen.getByRole("radio", ROW3)).toBeDisabled();
    expect(
      screen.getByText(/^상세 모드에서 데이터셋을 연결하면 고를 수 있습니다\./),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "상세 모드로 바꾸기" }));
    expect(onSwitchToDetailed).toHaveBeenCalledTimes(1);
  });

  it("selected_but_unusable_stays_checked", () => {
    setup({ selected: "per_row" });
    const r3 = screen.getByRole("radio", ROW3);
    expect(r3).toBeChecked();
    expect(r3).toBeDisabled();
    expect(screen.getByText(/^준비 스텝에서 쓰는 값\(/)).toBeInTheDocument();
  });

  it("no_vars_selected_shows_guidance", () => {
    setup({ scenario: scenarioOf(NO_VARS), selected: "per_row" });
    const r3 = screen.getByRole("radio", ROW3);
    expect(r3).toBeChecked();
    expect(r3).toBeDisabled();
    expect(
      screen.getByText("준비 스텝에 데이터로 바꿀 값이 없습니다. 다른 방식을 고르세요."),
    ).toBeInTheDocument();
  });

  it("hidden_third_row_when_no_vars_and_not_selected", () => {
    setup({ scenario: scenarioOf(NO_VARS) });
    expect(screen.getAllByRole("radio")).toHaveLength(2);
  });

  it("notices_only_under_first_row", () => {
    const notices = <div data-testid="n">안내</div>;
    const first = setup({}, { notices });
    expect(screen.getByTestId("n")).toBeInTheDocument();
    first.unmount();
    setup({ selected: "once" }, { notices });
    expect(screen.queryByTestId("n")).not.toBeInTheDocument();
  });

  it("same_values_hint_box", () => {
    setup();
    expect(
      screen.getByText(
        "모두 같은 값으로 최대 200번 실행됩니다. 한 번 실행한 결과를 함께 써도 된다면 「딱 한 번만」을 고르세요.",
      ),
    ).toBeInTheDocument();
  });

  it("same_values_hint_absent_when_view_says_no", () => {
    setup({ selected: "once" });
    expect(screen.queryByText(/모두 같은 값으로/)).not.toBeInTheDocument();
  });

  it("pool_and_binding_notes", () => {
    setup({ bindings: [acctExtra], selected: "once", poolMode: true });
    expect(screen.getByText(/^accounts\.csv/).textContent).toBe(
      "accounts.csv(은)는 첫 행만 씁니다. 데이터셋 칸에서 고른 방식은 쓰지 않습니다. 계속 바꿀 열이 있으면 그 파일을 데이터셋에 한 번 더 연결하세요.",
    );
    expect(
      screen.getByText(
        "준비 요청은 컨트롤러가 켜진 PC에서 보냅니다. 받은 값을 요청한 PC에서만 쓸 수 있는 서버라면 「슬롯마다 한 번씩」을 고르세요.",
      ),
    ).toBeInTheDocument();
  });

  it("binding_note_per_row_uses_josa_and_unit_without_extra_clause", () => {
    const view = setupShareView(
      input({
        bindings: [acct],
        selected: "per_row",
        loadModel: "closed",
        vus: 50,
        maxInFlight: null,
        datasets: [{ id: "d1", name: "계정목록", row_count: 5 }],
      }),
    );
    render(<SetupShareField view={view} selected="per_row" onSelect={vi.fn()} radioName="x" />);
    expect(
      screen.getByText(
        "계정목록은 VU마다 한 행을 끝까지 씁니다. 데이터셋 칸에서 고른 방식은 쓰지 않습니다.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByText(/계속 바꿀 열/)).not.toBeInTheDocument();
  });

  it("notes_absent_when_first_row_selected", () => {
    setup({ bindings: [acctExtra], poolMode: true });
    expect(screen.queryByText(/첫 행만 씁니다/)).not.toBeInTheDocument();
    expect(screen.queryByText(/컨트롤러가 켜진 PC/)).not.toBeInTheDocument();
  });

  it("truncated_rows_note", () => {
    setup({
      bindings: [acct],
      selected: "per_row",
      maxInFlight: 10000,
      datasets: [{ id: "d1", name: "accounts.csv", row_count: 250000 }],
    });
    expect(
      screen.getByText(
        "데이터 250,000행 중 앞의 10,000행만 씁니다. 슬롯 하나가 한 행을 쓰기 때문입니다.",
      ),
    ).toBeInTheDocument();
    expect(screen.getAllByText("최대 10,000번 실행")).toHaveLength(1);
    expect(screen.getByText("10,000번 실행")).toBeInTheDocument();
  });

  it("long_names_use_break_all", () => {
    setup({ bindings: [acct] });
    const mono = within(screen.getByText(/^행마다 바뀌는 값:/)).getByText("username, password");
    expect(mono).toHaveClass("font-mono", "break-all");
  });

  it("selected_row_has_accent_classes", () => {
    setup({ selected: "once" });
    const row = screen.getByRole("radio", ROW2).closest("div.relative");
    expect(row).toHaveClass("border-accent-500", "bg-accent-50");
    const other = screen.getByRole("radio", ROW1).closest("div.relative");
    expect(other).toHaveClass("border-slate-200");
    expect(other).not.toHaveClass("bg-accent-50");
  });
});

describe("SetupRunsLine", () => {
  it("runs_line_shows_selected_count", async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    const view = setupShareView(input({ bindings: [acct], selected: "per_row" as SetupShare }));
    render(<SetupRunsLine view={view} selected="per_row" onChange={onChange} />);
    const p = screen.getByText(/^준비 스텝/);
    expect((p.textContent ?? "").replace(/\s+/g, "")).toBe("준비스텝5번실행·바꾸기");
    expect(within(p).getByText("5번").tagName).toBe("B");
    await user.click(screen.getByRole("button", { name: "바꾸기" }));
    expect(onChange).toHaveBeenCalledTimes(1);
  });

  it("runs_line_open_loop_unselected_says_max", () => {
    const view = setupShareView(input());
    render(<SetupRunsLine view={view} selected={null} onChange={vi.fn()} />);
    expect(screen.getByText("최대 200번").tagName).toBe("B");
  });

  it("runs_line_unknown_count_names_the_row", () => {
    const view = setupShareView(
      input({ bindings: [acct], datasets: null, selected: "per_row" as SetupShare }),
    );
    render(<SetupRunsLine view={view} selected="per_row" onChange={vi.fn()} />);
    const p = screen.getByText(/^준비 스텝 실행 방식:/);
    expect(p.textContent).toBe("준비 스텝 실행 방식: 데이터 한 행에 한 번씩 · 바꾸기");
  });
});
