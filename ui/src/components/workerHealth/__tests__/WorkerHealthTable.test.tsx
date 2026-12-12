import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { ko } from "../../../i18n/ko";
import type { Cause, ValueCell, WorkerRow } from "../liveView";
import { WorkerHealthTable } from "../WorkerHealthTable";

const t = ko.workerHealth;
const c = (text: string, extra?: string): ValueCell =>
  extra === undefined ? { text, hot: false } : { text, hot: false, extra };
const VALUES = {
  delay: c("2.3ms"),
  procCpu: c("31%"),
  sysCpu: c("38%"),
  mem: c("4.8GB", "/ 16GB"),
  swap: c("0GB"),
};

function row(
  i: number,
  state: WorkerRow["state"],
  over: Partial<WorkerRow> = {},
  cause: Cause | null = null,
): WorkerRow {
  return {
    workerId: `w${i}`,
    label: `부하기 ${i + 1} · host-${i}`,
    hostname: `host-${i}`,
    state,
    cause,
    values: state === "normal" || state === "overloaded" ? VALUES : null,
    overloadedSeconds: 0,
    ...over,
  };
}

const props = (rows: WorkerRow[], openByDefault = true) => ({
  rows,
  summary: "3대",
  openByDefault,
});

describe("WorkerHealthTable", () => {
  it("칸 일곱과 부하기마다 한 줄", () => {
    render(<WorkerHealthTable {...props([row(0, "normal"), row(1, "normal")])} />);
    const heads = screen.getAllByRole("columnheader").map((h) => h.textContent);
    expect(heads).toEqual([t.colWorker, t.colState, t.delay, t.procCpu, t.sysCpu, t.mem, t.swap]);
    const rows = screen.getAllByRole("row");
    expect(rows).toHaveLength(3);
    const cells = within(rows[1])
      .getAllByRole("cell")
      .map((x) => x.textContent);
    expect(cells).toEqual([
      "부하기 1 · host-0",
      "정상",
      "2.3ms",
      "31%",
      "38%",
      "4.8GB / 16GB",
      "0GB",
    ]);
  });

  it("상태 표지 여섯", () => {
    render(
      <WorkerHealthTable
        {...props([
          row(0, "normal"),
          row(1, "overloaded", {}, "other_programs"),
          row(2, "pending"),
          row(3, "old"),
          row(4, "silent"),
          row(5, "finished"),
        ])}
      />,
    );
    const tags = screen
      .getAllByRole("row")
      .slice(1)
      .map((r) => within(r).getAllByRole("cell")[1].textContent);
    expect(tags).toEqual([
      t.tag.normal,
      t.tag.overloaded(t.causeShort.other_programs),
      t.tag.pending,
      t.tag.old,
      t.tag.silent,
      t.tag.finished,
    ]);
    expect(tags[1]).toBe("과부하 · 다른 프로그램");
    expect(tags[3]).toBe("측정하지 않음(옛 버전 부하기)");
  });

  it("값이 없는 부하기는 다섯 칸 모두 —", () => {
    render(<WorkerHealthTable {...props([row(0, "silent")])} />);
    const cells = within(screen.getAllByRole("row")[1]).getAllByRole("cell");
    expect(cells.slice(2).map((x) => x.textContent)).toEqual(["—", "—", "—", "—", "—"]);
  });

  it("긴 호스트 이름", () => {
    const long = "H".repeat(255);
    const label = `부하기 1 · ${long}`;
    render(<WorkerHealthTable {...props([row(0, "normal", { label })])} />);
    const span = screen.getByTitle(label);
    expect(span.textContent).toBe(label);
    expect(span).toHaveClass("max-w-[220px]");
    expect(span).toHaveClass("truncate");
    expect(span.parentElement?.tagName).toBe("TD");
  });

  it("태그처럼 생긴 이름도 글자로만", () => {
    const evil = "<img src=x onerror=alert(1)>";
    const { container } = render(
      <WorkerHealthTable {...props([row(0, "normal", { label: `부하기 1 · ${evil}` })])} />,
    );
    expect(container.querySelector("img")).toBeNull();
    expect(within(screen.getAllByRole("row")[1]).getAllByRole("cell")[0].textContent).toContain(
      evil,
    );
  });

  it("openByDefault가 참이면 열려 있다", () => {
    const { container } = render(<WorkerHealthTable {...props([row(0, "normal")], true)} />);
    expect(container.querySelector("details")?.open).toBe(true);
    expect(screen.getByText(t.tableTitle)).toBeInTheDocument();
    expect(screen.getByText("3대")).toBeInTheDocument();
  });

  it("사용자가 닫으면 다시 그려도 닫혀 있다", async () => {
    const user = userEvent.setup();
    const p = props([row(0, "normal")], true);
    const { container, rerender } = render(<WorkerHealthTable {...p} />);
    await user.click(screen.getByText(t.tableTitle));
    expect(container.querySelector("details")?.open).toBe(false);
    rerender(<WorkerHealthTable {...p} />);
    expect(container.querySelector("details")?.open).toBe(false);
    rerender(<WorkerHealthTable {...p} openByDefault />);
    expect(container.querySelector("details")?.open).toBe(false);
  });

  it("사용자가 건드리지 않았으면 openByDefault를 따른다", () => {
    const rows = [row(0, "normal")];
    const { container, rerender } = render(<WorkerHealthTable {...props(rows, false)} />);
    expect(container.querySelector("details")?.open).toBe(false);
    rerender(<WorkerHealthTable {...props(rows, true)} />);
    expect(container.querySelector("details")?.open).toBe(true);
    rerender(<WorkerHealthTable {...props(rows, false)} />);
    expect(container.querySelector("details")?.open).toBe(false);
  });
});
