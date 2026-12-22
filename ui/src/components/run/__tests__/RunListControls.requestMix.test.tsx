import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { RunListControls } from "../RunListControls";
import { DEFAULT_SORT, EMPTY_FILTER } from "../../../runs/runFilterSort";

describe("RunListControls — 요청별", () => {
  it("부하모드 거르기에 「요청별」이 있다", () => {
    render(
      <RunListControls
        filter={EMPTY_FILTER}
        sort={DEFAULT_SORT}
        total={0}
        shown={0}
        onChange={() => {}}
      />,
    );
    expect(screen.getByRole("button", { name: "요청별" })).toBeInTheDocument();
  });
});
