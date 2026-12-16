import { render } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { ko } from "../../../i18n/ko";
import { ClockOffsetBox } from "../ClockOffsetBox";
import type { ClockBox } from "../clockView";
import { CLOCK_REC_OFF, CLOCK_REC_ON, SUMMARY_SUB, SUMMARY_SUB_WARN } from "../styles";

const t = ko.workerHealth;

function box(over: Partial<ClockBox> = {}): ClockBox {
  return {
    rows: [
      { label: "부하기 1 · a", offset: "+3 ms", err: "(±2 ms)", unknown: null, recorded: true },
      { label: "부하기 2", offset: null, err: null, unknown: "old", recorded: false },
      { label: "부하기 3", offset: null, err: null, unknown: "unmeasured", recorded: false },
    ],
    summary: "부하기 사이 최대 3 ms (±4 ms)",
    warn: false,
    corrected: false,
    ...over,
  };
}

describe("ClockOffsetBox", () => {
  it("기본 접힘, 제목과 덧말, summary 안에 버튼 없음", () => {
    const { container } = render(<ClockOffsetBox box={box()} />);
    const details = container.querySelector("details")!;
    expect(details.open).toBe(false);
    const summary = details.querySelector("summary")!;
    expect(summary.querySelectorAll("button")).toHaveLength(0);
    expect(summary.firstChild).toHaveTextContent(t.clockTitle);
    expect(summary.querySelector("span")).toHaveTextContent("부하기 사이 최대 3 ms (±4 ms)");
  });

  it("뜻 안내 글, 모름 줄 글", () => {
    const { container } = render(<ClockOffsetBox box={box()} />);
    expect(container).toHaveTextContent(t.clockNote);
    expect(container).toHaveTextContent("모름 — 옛 버전 부하기");
    expect(container).toHaveTextContent("모름 — 재지 못함");
    expect(container).toHaveTextContent("+3 ms (±2 ms)");
  });

  it("499 ms면 평소 덧말·안내 없음, 500 ms면 경고 덧말·안내", () => {
    const a = render(<ClockOffsetBox box={box({ warn: false })} />);
    expect(a.container.querySelector("summary span")!.className).toBe(SUMMARY_SUB);
    expect(a.container).not.toHaveTextContent(t.clockWarn);
    a.unmount();
    const b = render(<ClockOffsetBox box={box({ warn: true })} />);
    expect(b.container.querySelector("summary span")!.className).toBe(SUMMARY_SUB_WARN);
    expect(b.container).toHaveTextContent(t.clockWarn);
  });

  it("긴 이름 칸은 잘리고 title은 전체 라벨", () => {
    const label = `부하기 1 · ${"h".repeat(255)}`;
    const { getByTitle } = render(
      <ClockOffsetBox
        box={box({
          rows: [{ label, offset: "+1 ms", err: "(±1 ms)", unknown: null, recorded: false }],
        })}
      />,
    );
    const span = getByTitle(label);
    expect(span).toHaveTextContent(label);
    expect(span.className).toContain("truncate");
    expect(span.className).toContain("max-w-[120px]");
    expect(span.className).toContain("sm:max-w-[220px]");
  });

  it("360 px: 값과 오차는 따로 줄바꿈될 수 있는 nowrap 조각", () => {
    const { getByText } = render(<ClockOffsetBox box={box()} />);
    const value = getByText("+3 ms");
    const err = getByText("(±2 ms)");
    expect(value.className).toContain("whitespace-nowrap");
    expect(err.className).toContain("whitespace-nowrap");
    expect(value.closest("td")!.className).toContain("sm:whitespace-nowrap");
    expect(value.closest("td")!.className).toContain("whitespace-normal");
  });

  it("헤더 셋과 줄마다 기록 칸, 맞춤/안 맞춤 클래스", () => {
    const { container, getAllByText, getByText } = render(
      <ClockOffsetBox
        box={box({
          rows: [
            { label: "부하기 1", offset: "+3 ms", err: "(±2 ms)", unknown: null, recorded: true },
            { label: "부하기 2", offset: "+9 ms", err: "(±2 ms)", unknown: null, recorded: false },
          ],
        })}
      />,
    );
    const heads = [...container.querySelectorAll("th")].map((h) => h.textContent);
    expect(heads).toEqual([t.colWorker, t.clockColValue, t.clockColRecord]);
    expect(getAllByText(t.clockRecorded)[0].className).toContain(CLOCK_REC_ON);
    expect(getByText(t.clockNotRecorded).className).toContain(CLOCK_REC_OFF);
  });

  it("corrected면 둘째 문단과 기록 맞춤 주황 안내, 아니면 2a 문단만", () => {
    const a = render(<ClockOffsetBox box={box({ corrected: true, warn: true })} />);
    expect(a.container).toHaveTextContent(t.clockNote);
    expect(a.container).toHaveTextContent(t.clockNoteRecorded);
    expect(a.container).toHaveTextContent(t.clockWarnRecorded);
    expect(a.container).not.toHaveTextContent(t.clockWarn);
    a.unmount();
    const b = render(<ClockOffsetBox box={box({ corrected: false, warn: true })} />);
    expect(b.container).not.toHaveTextContent(t.clockNoteRecorded);
    expect(b.container).toHaveTextContent(t.clockWarn);
    expect(b.container).not.toHaveTextContent(t.clockWarnRecorded);
  });

  it("값 칸 break-keep, 셋째 th·td는 pr-0", () => {
    const { container, getByText } = render(<ClockOffsetBox box={box()} />);
    expect(getByText("+3 ms").closest("td")!.className).toContain("break-keep");
    const ths = container.querySelectorAll("th");
    expect(ths[2].className).toContain("pr-0");
    expect(ths[2].className).not.toContain("pr-3");
    const tds = container.querySelector("tbody tr")!.querySelectorAll("td");
    expect(tds[2].className).toContain("pr-0");
    expect(tds[2].className).not.toContain("pr-3");
  });
});
