import { render, screen, within } from "@testing-library/react";
import { describe, it, expect } from "vitest";
import { StepStatsTable } from "../StepStatsTable";
import type { ReportStep } from "../../../api/schemas";
import { ko } from "../../../i18n/ko";
import userEvent from "@testing-library/user-event";

const base = { loop_breakdown: [], p50_ms: 22, p95_ms: 58, p99_ms: 103 };
const meta = new Map([
  ["a", { id: "a", name: "로그인", method: "POST", url: "/login" }],
  ["b", { id: "b", name: "주문 조회", method: "GET", url: "/orders" }],
  ["c", { id: "c", name: "극단값", method: "GET", url: "/x" }],
]);
const steps: ReportStep[] = [
  { ...base, step_id: "a", count: 12000, error_count: 0, status_counts: {}, failure_kinds: {} },
  {
    ...base,
    step_id: "b",
    count: 588,
    error_count: 208,
    status_counts: {},
    failure_kinds: { http_status: 12, body_check: 196 },
  },
  {
    ...base,
    step_id: "c",
    count: 98765432,
    error_count: 12345678,
    status_counts: {},
    failure_kinds: { body_check: 12345678 },
  },
];

describe("StepStatsTable 실패 종류", () => {
  it("오류 있는 행에 건수 순 목록, 오류 0 행엔 없음, 쉼표", () => {
    render(<StepStatsTable steps={steps} meta={meta} />);
    const list = screen.getByRole("list", { name: ko.report.failureKinds.listLabel("주문 조회") });
    const items = within(list).getAllByRole("listitem");
    expect(items.map((li) => li.textContent)).toEqual([
      "본문 검사 실패 196",
      "상태 코드 400 이상 12",
    ]);
    expect(screen.queryByRole("list", { name: "로그인 실패 종류" })).toBeNull();
    expect(screen.getByRole("list", { name: "극단값 실패 종류" })).toHaveTextContent("12,345,678");
    expect(screen.queryByText(ko.report.failureKinds.unrecorded)).toBeNull();
  });

  it("키 없는 오류 스텝 → 표 아래 한 줄, 목록 없음", () => {
    const old = [{ ...steps[1], failure_kinds: undefined }];
    render(<StepStatsTable steps={old} meta={meta} />);
    expect(screen.getByText(ko.report.failureKinds.unrecorded)).toBeInTheDocument();
    expect(screen.queryByRole("list")).toBeNull();
  });

  it("접힌 상태 클래스: nowrap 칸·최소 폭·align-top", () => {
    const { container } = render(<StepStatsTable steps={[steps[1]]} meta={meta} />);
    const ths = [...container.querySelectorAll("thead th")];
    expect(ths[0]).toHaveClass("min-w-[8rem]");
    expect(ths[1]).toHaveClass("whitespace-nowrap");
    expect(ths[2]).toHaveClass("min-w-[12rem]");
    for (const i of [3, 4, 5, 6, 7]) expect(ths[i]).toHaveClass("whitespace-nowrap");
    const tr = container.querySelector("tbody tr")!;
    expect(tr).toHaveClass("align-top");
    const tds = [...tr.querySelectorAll(":scope > td")];
    expect(tds[0]).toHaveClass("min-w-[8rem]");
    expect(tds[1]).toHaveClass("whitespace-nowrap");
    expect(tds[2]).toHaveClass("min-w-[12rem]");
    for (const i of [3, 5, 6, 7]) expect(tds[i]).toHaveClass("whitespace-nowrap");
    expect(tds[4].querySelector(":scope > div")).toHaveClass("whitespace-nowrap");
    for (const li of tds[4].querySelectorAll("li")) expect(li).toHaveClass("whitespace-nowrap");
  });

  it("펼친 상태는 지금의 이름·URL 줄바꿈 칸 그대로", async () => {
    const user = userEvent.setup();
    const { container } = render(<StepStatsTable steps={[steps[1]]} meta={meta} />);
    await user.click(screen.getByRole("button", { name: /통계 더 보기/ }));
    const tr = container.querySelector("tbody tr")!;
    const tds = [...tr.querySelectorAll(":scope > td")];
    expect(tds[0]).toHaveClass("whitespace-normal", "min-w-[10rem]");
    expect(tds[2]).toHaveClass("whitespace-normal", "min-w-[16rem]");
    expect(tds[0]).not.toHaveClass("min-w-[8rem]");
  });
});
