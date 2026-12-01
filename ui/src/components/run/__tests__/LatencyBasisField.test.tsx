import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { LatencyBasisField } from "../LatencyBasisField";
import { ko } from "../../../i18n/ko";

function setup(value: "header" | "body", defaultBasis: "header" | "body") {
  const onChange = vi.fn();
  render(<LatencyBasisField value={value} defaultBasis={defaultBasis} onChange={onChange} />);
  return onChange;
}

describe("LatencyBasisField", () => {
  it("기본 접힘 — 고르기가 없고 머리 단추 이름은 제목뿐", () => {
    setup("body", "body");
    expect(screen.queryByRole("radiogroup")).toBeNull();
    const head = screen.getByRole("button", { name: ko.latencyBasis.title });
    expect(head).toHaveAttribute("aria-expanded", "false");
  });

  it("값이 기본값이면 오른쪽에 기준 이름만", () => {
    setup("body", "body");
    expect(screen.getByText(ko.latencyBasis.name.body)).toBeInTheDocument();
    expect(screen.queryByText(new RegExp(ko.latencyBasis.changed))).toBeNull();
  });

  it("값이 기본값과 다르면 「기본값에서 바꿈」이 붙는다(접힌 채로)", () => {
    setup("header", "body");
    expect(
      screen.getByText(`${ko.latencyBasis.name.header} · ${ko.latencyBasis.changed}`),
    ).toBeInTheDocument();
    expect(screen.queryByRole("radiogroup")).toBeNull();
  });

  it("펼치면 고르기와 안내가 보이고, 고르면 onChange", async () => {
    const user = userEvent.setup();
    const onChange = setup("body", "body");
    await user.click(screen.getByRole("button", { name: ko.latencyBasis.title }));
    const group = screen.getByRole("radiogroup", { name: ko.latencyBasis.title });
    expect(group.parentElement).toHaveClass("items-start");
    expect(screen.getByText(/실행한 뒤에는 바꿀 수 없습니다/)).toBeInTheDocument();
    await user.click(screen.getByRole("radio", { name: ko.latencyBasis.name.header }));
    expect(onChange).toHaveBeenCalledWith("header");
  });
});
