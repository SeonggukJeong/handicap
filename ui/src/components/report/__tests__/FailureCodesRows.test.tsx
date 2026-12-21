import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { FailureCodesRows } from "../FailureCodesRows";
import { stepCodesView, type StepCodesView } from "../../../report/failureFields";
import type { FailureFieldsReport } from "../../../api/schemas";
import { ko } from "../../../i18n/ko";

type Counts = NonNullable<FailureFieldsReport["counts"]>;
type Row = Counts["codes"][number];
const zero = { no_body: 0, not_json: 0, missing: 0, not_scalar: 0, other: 0 };
const row = (value: string, count: number, extra: Partial<Row> = {}): Row => ({
  value,
  truncated: false,
  count,
  ...extra,
});
function view(
  counts: Partial<Counts> | null,
  extra: Partial<FailureFieldsReport> = {},
): StepCodesView {
  const v = stepCodesView({
    error_count: 9,
    failure_fields: {
      code_path: "$.code",
      message_path: "$.message",
      max_values: 100,
      max_chars: 200,
      counts: counts === null ? null : ({ codes: [], ...zero, ...counts } as Counts),
      ...extra,
    } as FailureFieldsReport,
  });
  return v as StepCodesView;
}
function mount(v: StepCodesView, name = "주문 조회") {
  return render(
    <table>
      <tbody>
        <FailureCodesRows view={v} stepName={name} colSpan={8} />
      </tbody>
    </table>,
  );
}
const mockup = () =>
  view({
    codes: [
      row("E1001", 150, {
        message: { state: "same", text: "재고가 부족합니다", truncated: false },
      }),
      row("E2002", 40, {
        message: {
          state: "varies",
          first: {
            kind: "text",
            text: "주문 user_4821의 결제 수단이 만료되었습니다",
            truncated: false,
          },
        },
      }),
      row("E3003", 6, { message: { state: "no_message" } }),
    ],
    not_json: 8,
    missing: 4,
  });
const head3 = ko.report.failureFields.summaryHead(3);

describe("FailureCodesRows", () => {
  it("summary_row_collapsed", () => {
    mount(mockup());
    const btn = screen.getByRole("button", { name: head3 });
    expect(btn).toHaveAttribute("aria-expanded", "false");
    for (const t of ["E1001", "150", "E2002", "40", "E3003", "6", "값을 뽑지 못함", "12"]) {
      expect(within(btn).getByText(t)).toBeInTheDocument();
    }
    expect(screen.queryByRole("table", { name: "주문 조회 실패 응답 코드" })).toBeNull();
    expect(btn.textContent?.replace(/\s+/g, " ")).toContain(
      "E1001 150 · E2002 40 · E3003 6 · 값을 뽑지 못함 12",
    );
    const units = [...btn.querySelectorAll(".whitespace-nowrap")].map((e) => e.textContent);
    expect(units).toEqual(["E1001 150", "E2002 40", "E3003 6", "값을 뽑지 못함 12"]);
  });

  it("summary_more_and_other", () => {
    mount(
      view({
        codes: [1, 2, 3, 4, 5].map((i) => row(`C${i}`, 10 - i)),
        other: 7,
      }),
    );
    const btn = screen.getByRole("button", { name: ko.report.failureFields.summaryHead(5) });
    expect(btn).toHaveTextContent("외 2가지");
    expect(btn).toHaveTextContent("그 밖의 값 7");
  });

  it("expand_shows_table_and_branches", async () => {
    const user = userEvent.setup();
    mount(mockup());
    await user.click(screen.getByRole("button", { name: head3 }));
    const table = screen.getByRole("table", { name: "주문 조회 실패 응답 코드" });
    const rows = within(table).getAllByRole("row");
    // 머리 1 + 코드 3 + 갈래 2
    expect(rows).toHaveLength(6);
    expect(within(table).getByText("모두 같음")).toBeInTheDocument();
    expect(within(table).getByText("재고가 부족합니다")).toBeInTheDocument();
    expect(within(table).getByText("여러 가지")).toBeInTheDocument();
    expect(within(table).getByText("처음 받은 것:")).toBeInTheDocument();
    expect(within(table).getByText("메시지 없음")).toBeInTheDocument();
    expect(within(table).getByText("값을 뽑지 못함 — JSON 아님").closest("tr")).toHaveTextContent(
      "8",
    );
    expect(within(table).getByText("값을 뽑지 못함 — 칸 없음").closest("tr")).toHaveTextContent(
      "4",
    );
    expect(within(table).queryByText(/본문 없음/)).toBeNull();
    expect(within(table).queryByText(/그 밖의 값/)).toBeNull();
    expect(
      screen.getByText(/이 run의 상한: 값 100가지 · 값 길이 200자/, { exact: false }),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: head3 })).toHaveAttribute("aria-expanded", "true");
  });

  it("message_states_all", async () => {
    const user = userEvent.setup();
    mount(
      view({
        codes: [
          row("A", 5, {
            message: { state: "varies", first: { kind: "no_message" } },
          }),
          row("B", 4, { message: { state: "varies", first: { kind: "unrecorded" } } }),
          row("C", 3, { message: { state: "unknown" } }),
          row("D", 2, { message: { state: "same", text: "x", truncated: true } }),
        ],
      }),
    );
    await user.click(screen.getByRole("button", { name: ko.report.failureFields.summaryHead(4) }));
    const table = screen.getByRole("table", { name: "주문 조회 실패 응답 코드" });
    expect(within(table).getByText("처음 받은 것: 메시지 없음")).toBeInTheDocument();
    expect(within(table).getByText("처음 받은 것: 기록 못 함(메시지 상한)")).toBeInTheDocument();
    expect(within(table).getByText("알 수 없음(메시지 상한)")).toBeInTheDocument();
    expect(within(table).getByRole("button", { name: /메시지 상한|기억/ })).toBeInTheDocument();
    expect(within(table).getByText("앞 200자")).toBeInTheDocument();
  });

  it("truncated_chip_short_limit", async () => {
    const user = userEvent.setup();
    mount(view({ codes: [row("x".repeat(50), 3, { truncated: true })] }, { max_chars: 50 }));
    await user.click(screen.getByRole("button", { name: ko.report.failureFields.summaryHead(1) }));
    expect(screen.getByText("앞 50자")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "전체 보기" })).toBeNull();
  });

  it("summary_zero_codes", () => {
    mount(view({ not_json: 12 }));
    const btn = screen.getByRole("button", { name: "실패 응답 코드 0가지" });
    const frag = btn.querySelector(".truncate") as HTMLElement;
    expect(frag.textContent?.startsWith("값을 뽑지 못함")).toBe(true);
  });

  it("summary_accessible_name", () => {
    mount(
      view({
        codes: [row("E".repeat(1000), 5), row("B", 4), row("C", 3)],
      }),
    );
    expect(screen.getByRole("button", { name: head3 })).toBeInTheDocument();
  });

  it("no_message_column_without_message_path", async () => {
    const user = userEvent.setup();
    mount(view({ codes: [row("A", 1)] }, { message_path: undefined }));
    await user.click(screen.getByRole("button", { name: ko.report.failureFields.summaryHead(1) }));
    expect(screen.queryByRole("columnheader", { name: "메시지" })).toBeNull();
    expect(screen.queryByText(/메시지 칸/)).toBeNull();
  });

  it("first_ten_then_show_all", async () => {
    const user = userEvent.setup();
    const codes = Array.from({ length: 12 }, (_, i) => row(`C${i}`, 100 - i));
    mount(view({ codes }));
    await user.click(screen.getByRole("button", { name: ko.report.failureFields.summaryHead(12) }));
    const codeRows = () =>
      (screen.getByRole("table", { name: "주문 조회 실패 응답 코드" }) as HTMLTableElement)
        .tBodies[0].rows.length;
    expect(codeRows()).toBe(10);
    expect(screen.getByRole("button", { name: "모두 보기 (12가지)" })).toHaveAttribute(
      "aria-expanded",
      "false",
    );
    await user.click(screen.getByRole("button", { name: "모두 보기 (12가지)" }));
    expect(codeRows()).toBe(12);
    expect(screen.getByRole("button", { name: "처음 10줄만 보기" })).toHaveAttribute(
      "aria-expanded",
      "true",
    );
    await user.click(screen.getByRole("button", { name: "처음 10줄만 보기" }));
    expect(codeRows()).toBe(10);
  });

  it("first_ten_no_button_for_ten", async () => {
    const user = userEvent.setup();
    mount(view({ codes: Array.from({ length: 10 }, (_, i) => row(`C${i}`, 100 - i)) }));
    await user.click(screen.getByRole("button", { name: ko.report.failureFields.summaryHead(10) }));
    expect(screen.queryByRole("button", { name: /모두 보기/ })).toBeNull();
  });

  it("count_header_nowrap", async () => {
    const user = userEvent.setup();
    mount(mockup());
    await user.click(screen.getByRole("button", { name: head3 }));
    expect(screen.getByRole("columnheader", { name: "건수" })).toHaveClass("whitespace-nowrap");
  });

  it("long_value_clamped", async () => {
    const user = userEvent.setup();
    mount(view({ codes: [row("a".repeat(121), 3), row("b".repeat(120), 2)] }));
    await user.click(screen.getByRole("button", { name: ko.report.failureFields.summaryHead(2) }));
    const long = screen.getByText("a".repeat(121)).closest(".line-clamp-3");
    expect(long).not.toBeNull();
    const buttons = screen.getAllByRole("button", { name: "전체 보기" });
    expect(buttons).toHaveLength(1);
    expect(buttons[0]).toHaveAttribute("aria-expanded", "false");
    await user.click(buttons[0]);
    expect(screen.getByRole("button", { name: "줄이기" })).toHaveAttribute("aria-expanded", "true");
    expect(screen.getByText("a".repeat(121)).closest(".line-clamp-3")).toBeNull();
    expect(screen.getByRole("button", { name: "줄이기" })).toBeInTheDocument();
    expect(screen.getByText("b".repeat(120)).closest(".line-clamp-3")).toBeNull();
  });

  it("other_hint_and_help", async () => {
    const user = userEvent.setup();
    const { unmount } = mount(view({ codes: [row("A", 1)], other: 1234567 }));
    await user.click(screen.getByRole("button", { name: ko.report.failureFields.summaryHead(1) }));
    expect(screen.getByRole("note")).toHaveTextContent(
      "그 밖의 값이 1,234,567건입니다. 코드 칸이 시각·ID처럼 매번 다른 값을 가리키고 있지 않은지 확인하세요.",
    );
    expect(screen.getByText("(종류 상한 100가지를 넘음)")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: ko.report.failureFields.otherShort }));
    expect(screen.getByText(ko.report.failureFields.otherHelp(100))).toBeInTheDocument();
    unmount();
    mount(view({ codes: [row("A", 1)], other: 0 }));
    await user.click(screen.getByRole("button", { name: ko.report.failureFields.summaryHead(1) }));
    expect(screen.queryByRole("note")).toBeNull();
  });

  it("unrecorded_text", () => {
    mount(view(null));
    expect(screen.getByText(ko.report.failureFields.unrecorded)).toBeInTheDocument();
    expect(screen.queryByRole("button")).toBeNull();
  });

  it("hidden_chars_visible", async () => {
    const user = userEvent.setup();
    mount(view({ codes: [row("E1\u202E00", 2), row("<b>x</b>", 1)] }));
    await user.click(screen.getByRole("button", { name: ko.report.failureFields.summaryHead(2) }));
    const table = screen.getByRole("table", { name: "주문 조회 실패 응답 코드" });
    expect(within(table).getByText("E1[U+202E]00").tagName).toBe("BDI");
    const tag = within(table).getByText("<b>x</b>");
    expect(tag.tagName).toBe("BDI");
    expect(tag.textContent).toBe("<b>x</b>");
    expect(tag.children.length).toBe(0);
  });

  it("path_header_hidden_chars_bdi", async () => {
    const user = userEvent.setup();
    mount(
      view({ codes: [row("A", 1)] }, { code_path: "$['a\u202E']", message_path: "$.m\u200Bx" }),
    );
    await user.click(screen.getByRole("button", { name: ko.report.failureFields.summaryHead(1) }));
    expect(screen.getByText("$['a[U+202E]']").tagName).toBe("BDI");
    expect(screen.getByText("$.m[U+200B]x").tagName).toBe("BDI");
  });

  it("value_cells_clip_overflow", async () => {
    const user = userEvent.setup();
    const stacked = "E" + "\u0301".repeat(100);
    mount(
      view({
        codes: [
          row(stacked, 1, { message: { state: "same", text: "m", truncated: true } }),
          row("a".repeat(121), 1),
        ],
      }),
    );
    await user.click(screen.getByRole("button", { name: ko.report.failureFields.summaryHead(2) }));
    const table = screen.getByRole("table", { name: "주문 조회 실패 응답 코드" });
    // 글자만 자른다 — 단추·칩이 든 칸 div는 자르지 않아야 포커스 테두리가 안 잘린다.
    const codeText = within(table).getByText(/^E\u0301/).parentElement as HTMLElement;
    expect(codeText).toHaveClass("overflow-hidden");
    expect(codeText.closest("div")).not.toHaveClass("overflow-hidden");
    const msgText = within(table).getByText("m").parentElement as HTMLElement;
    expect(msgText).toHaveClass("overflow-hidden");
    expect(msgText.closest("div")).not.toHaveClass("overflow-hidden");
    const btn = within(table).getByRole("button", { name: "전체 보기" });
    for (let el: HTMLElement | null = btn; el && el !== table; el = el.parentElement)
      expect(el).not.toHaveClass("overflow-hidden");
  });

  it("full_expansion_follows_value_not_index", async () => {
    const user = userEvent.setup();
    const a = "a".repeat(121);
    const b = "b".repeat(121);
    const v1 = view({ codes: [row(a, 3), row(b, 2)] });
    const v2 = view({ codes: [row(b, 2), row(a, 3)] });
    const wrap = (v: StepCodesView) => (
      <table>
        <tbody>
          <FailureCodesRows view={v} stepName="주문 조회" colSpan={8} />
        </tbody>
      </table>
    );
    const { rerender } = render(wrap(v1));
    await user.click(screen.getByRole("button", { name: ko.report.failureFields.summaryHead(2) }));
    await user.click(screen.getAllByRole("button", { name: "전체 보기" })[0]);
    expect(screen.getByText(a).closest(".line-clamp-3")).toBeNull();
    expect(screen.getByText(b).closest(".line-clamp-3")).not.toBeNull();
    rerender(wrap(v2));
    expect(screen.getByText(a).closest(".line-clamp-3")).toBeNull();
    expect(screen.getByText(b).closest(".line-clamp-3")).not.toBeNull();
  });
});
