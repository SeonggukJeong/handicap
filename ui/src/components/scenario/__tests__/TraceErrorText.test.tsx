import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { TraceErrorText } from "../TraceErrorText";

describe("TraceErrorText", () => {
  it("body check #N 앞머리는 굵은 한국어 머리 + 대시 + 나머지", () => {
    const { container } = render(
      <p>
        <TraceErrorText text={'body check #1: $.code "E1001" not in ["0000", "0001"]'} />
      </p>,
    );
    expect(screen.getByText("본문 검사 1번째 줄").tagName).toBe("SPAN");
    expect(container.textContent).toBe(
      '본문 검사 1번째 줄 — $.code "E1001" not in ["0000", "0001"]',
    );
  });

  it("invalid 꼴도 머리만 바꾸고 나머지는 그대로", () => {
    const { container } = render(
      <p>
        <TraceErrorText text="body check #12: invalid: regex" />
      </p>,
    );
    expect(container.textContent).toBe("본문 검사 12번째 줄 — invalid: regex");
  });

  it("그 밖의 오류 글은 그대로, 머리 없음", () => {
    const { container } = render(
      <p>
        <TraceErrorText text="status 500 != 200" />
      </p>,
    );
    expect(container.textContent).toBe("status 500 != 200");
    expect(container.querySelector("span")).toBeNull();
  });

  it("글 가운데 나온 body check #은 머리로 바꾸지 않는다", () => {
    const { container } = render(
      <p>
        <TraceErrorText text="x body check #1: y" />
      </p>,
    );
    expect(container.textContent).toBe("x body check #1: y");
  });
});
