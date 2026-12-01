import { render, screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { LatencyBasisNote } from "../LatencyBasisNote";

const text =
  "응답 시간 기준이 다릅니다 — 기준 run은 「헤더까지」, 비교 run은 「본문 다 받을 때까지」입니다. 응답 시간 차이에는 본문을 받는 시간이 들어 있습니다.";
const notice = {
  text,
  runs: [
    { id: "a", basis: "header" as const, baseline: true },
    { id: "b", basis: "body" as const, baseline: false },
  ],
};

describe("LatencyBasisNote", () => {
  it("amber 안내 글과 run마다 이름·기준 배지 줄", () => {
    render(<LatencyBasisNote notice={notice} labels={{ a: "#AAAAAA" }} />);
    const status = screen.getAllByRole("status");
    expect(status).toHaveLength(1);
    expect(status[0]).toHaveTextContent(text);
    expect(status[0].className).toContain("border-amber-300");

    const baseRow = screen.getByText("#AAAAAA").parentElement as HTMLElement;
    expect(baseRow.textContent).toContain("기준 run");
    const headerBadge = within(baseRow).getByText("헤더까지");
    expect(headerBadge.className).toContain("bg-slate-100");

    const otherRow = screen.getByText("b").parentElement as HTMLElement;
    expect(otherRow.textContent).toContain("비교 run");
    const bodyBadge = within(otherRow).getByText("본문 다 받을 때까지");
    expect(bodyBadge.className).toContain("bg-accent-50");
  });
});
