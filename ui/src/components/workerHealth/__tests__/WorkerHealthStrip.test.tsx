import { render, screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { WorkerHealthLiveSchema, type WorkerHealthLive } from "../../../api/schemas";
import { ko } from "../../../i18n/ko";
import { WorkerHealthStrip } from "../WorkerHealthStrip";

type Json = Record<string, unknown>;

const LATEST = {
  ts_second: 101,
  delay_max_us: 2_100,
  proc_cpu_permille: 90,
  sys_cpu_permille: 210,
  proc_mem_bytes: 1_000_000_000,
  used_mem_bytes: 7_100_000_000,
  swap_used_bytes: 0,
};

function live(over: Json = {}, latest: Json | null = {}): WorkerHealthLive {
  return WorkerHealthLiveSchema.parse({
    worker_count: 1,
    measured: 1,
    pending: 0,
    old: 0,
    overloaded: 0,
    silent: 0,
    workers: [
      {
        worker_id: "a",
        hostname: null,
        cpu_count: 12,
        total_mem_bytes: 17_179_869_184,
        state: "normal",
        cause: null,
        latest: latest === null ? null : { ...LATEST, ...latest },
        swap_growth_bytes: null,
        overloaded_seconds: 0,
        ...over,
      },
    ],
  });
}

const over = (cause: string, latest: Json = {}, extra: Json = {}) =>
  live(
    { state: "overloaded", cause, overloaded_seconds: 12, ...extra },
    { sys_cpu_permille: 940, proc_cpu_permille: 270, delay_max_us: 18_000, ...latest },
  );

describe("WorkerHealthStrip", () => {
  it("정상: 값 다섯과 「정상」", () => {
    render(<WorkerHealthStrip live={live()} />);
    expect(screen.getByText("정상")).toBeInTheDocument();
    expect(screen.getByText("부하기 상태")).toBeInTheDocument();
    expect(screen.getByText("2.1ms")).toBeInTheDocument();
    expect(screen.getByText("9%")).toBeInTheDocument();
    expect(screen.getByText("21%")).toBeInTheDocument();
    expect(screen.getByText("6.6GB")).toBeInTheDocument();
    expect(screen.getByText(/\/ 16GB/)).toBeInTheDocument();
    expect(screen.getByText("0GB")).toBeInTheDocument();
    expect(screen.queryByRole("status")).toBeNull();
    expect(screen.getAllByRole("button").length).toBe(2);
    expect(screen.getByRole("button", { name: ko.workerHealth.delay })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: ko.workerHealth.swap })).toBeInTheDocument();
  });

  it("과부하: 원인 문장 셋과 과부하였던 시간", () => {
    render(<WorkerHealthStrip live={over("other_programs")} />);
    expect(screen.getByRole("status").textContent).toBe(ko.workerHealth.head.other_programs);
    expect(screen.getByText(ko.workerHealth.effect)).toBeInTheDocument();
    expect(screen.getByText(ko.workerHealth.action.other_programs)).toBeInTheDocument();
    expect(screen.getByText("12초")).toBeInTheDocument();
    expect(screen.getByText("18ms")).toBeInTheDocument();
  });

  it("메모리 원인: 다른 안내 문장과 스왑 뒷글", () => {
    render(
      <WorkerHealthStrip
        live={over(
          "memory",
          { swap_used_bytes: 6_000_000_000 },
          { swap_growth_bytes: 5_200_000_000 },
        )}
      />,
    );
    expect(screen.getByText(ko.workerHealth.effectMemory)).toBeInTheDocument();
    expect(screen.queryByText(ko.workerHealth.effect)).toBeNull();
    expect(screen.getByText(ko.workerHealth.action.memory)).toBeInTheDocument();
    expect(screen.getByText(/— 실행 중 4\.8GB 늘어남/)).toBeInTheDocument();
  });

  it("붉은 값은 hot인 칸만", () => {
    render(<WorkerHealthStrip live={over("other_programs", { delay_max_us: 60_000 })} />);
    expect(screen.getByText("94%")).toHaveClass("text-red-700");
    expect(screen.getByText("27%")).not.toHaveClass("text-red-700");
    expect(screen.getByText("60ms")).toHaveClass("text-red-700");
  });

  it.each([
    ["pending", ko.workerHealth.pending],
    ["old", ko.workerHealth.oldOnly],
    ["finished", ko.workerHealth.finishedOnly],
  ])("한 줄 상태 %s", (state, text) => {
    const { container } = render(<WorkerHealthStrip live={live({ state }, null)} />);
    expect(screen.getByText(text)).toBeInTheDocument();
    expect(screen.queryByRole("status")).toBeNull();
    expect(container.textContent).not.toContain("2.1ms");
  });

  it("값이 오지 않음은 경고", () => {
    render(<WorkerHealthStrip live={live({ state: "silent" }, null)} />);
    expect(screen.getByRole("status").textContent).toBe(ko.workerHealth.silentHead);
    expect(screen.getByText(ko.workerHealth.silentAction)).toBeInTheDocument();
  });

  it("null 값이 섞인 띠", () => {
    const { container } = render(
      <WorkerHealthStrip live={live({}, { sys_cpu_permille: null, swap_used_bytes: null })} />,
    );
    expect(screen.getAllByText("—").length).toBe(2);
    expect(screen.getByText("2.1ms")).toBeInTheDocument();
    for (const bad of ["NaN", "null", "undefined"]) {
      expect(container.textContent).not.toContain(bad);
    }
  });

  it("도움말 버튼이 스왑과 처리 지연 곁에 있다", () => {
    render(<WorkerHealthStrip live={over("load")} />);
    const warn = screen.getByRole("status").parentElement as HTMLElement;
    expect(within(warn).getAllByRole("button").length).toBe(2);
  });
});

type W = { state: string; cause?: string | null };
function multi(ws: W[]): WorkerHealthLive {
  return WorkerHealthLiveSchema.parse({
    worker_count: ws.length,
    measured: 0,
    pending: 0,
    old: 0,
    overloaded: 0,
    silent: 0,
    workers: ws.map((w, i) => {
      const hasValues = w.state === "normal" || w.state === "overloaded";
      return {
        worker_id: `w${i}`,
        hostname: `host-${i}`,
        cpu_count: 8,
        total_mem_bytes: 17_179_869_184,
        state: w.state,
        cause: w.cause ?? null,
        latest: hasValues ? { ...LATEST } : null,
        swap_growth_bytes: null,
        overloaded_seconds: w.state === "overloaded" ? 5 : 0,
      };
    }),
  });
}
const OP: W = { state: "overloaded", cause: "other_programs" };
const N: W = { state: "normal" };
const tt = ko.workerHealth;

describe("WorkerHealthStrip 여러 대", () => {
  it("여러 대 · 평소: 정상 + N대 + 접힌 표", () => {
    const { container } = render(<WorkerHealthStrip live={multi([N, N, N])} />);
    expect(screen.getByText("부하기 상태")).toBeInTheDocument();
    expect(screen.getByText(tt.normal, { selector: "span.text-green-700" })).toBeInTheDocument();
    expect(screen.getByText("3대").tagName).toBe("B");
    expect(container.querySelector("details")?.open).toBe(false);
    expect(screen.getByText(tt.tableAllNormal(3))).toBeInTheDocument();
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("여러 대 · 과부하: 「부하기 3대 가운데 1대 과부하 — 그 PC의 다른 프로그램이 자원을 사용 중입니다」", () => {
    const { container } = render(<WorkerHealthStrip live={multi([N, OP, N])} />);
    expect(screen.getByRole("status").textContent).toBe(
      "부하기 3대 가운데 1대 과부하 — 그 PC의 다른 프로그램이 자원을 사용 중입니다",
    );
    expect(screen.getByText(tt.multiEffect)).toBeInTheDocument();
    expect(screen.queryByText(tt.multiActionMixed)).toBeNull();
    expect(container.querySelector("details")?.open).toBe(true);
  });

  it("여러 대 · 원인이 다르다: multiCauseMixed + multiActionMixed", () => {
    render(<WorkerHealthStrip live={multi([OP, { state: "overloaded", cause: "load" }, N])} />);
    expect(screen.getByRole("status").textContent).toBe(tt.multiHead(3, 2, tt.multiCauseMixed));
    expect(screen.getByText(tt.multiActionMixed)).toBeInTheDocument();
  });

  it("여러 대 · 값이 오지 않음: multiSilentHead + silentAction", () => {
    render(<WorkerHealthStrip live={multi([N, { state: "silent" }, N])} />);
    expect(screen.getByRole("status").textContent).toBe(tt.multiSilentHead(3, 1));
    expect(screen.getByText(tt.silentAction)).toBeInTheDocument();
  });

  it("여러 대 · 과부하와 값이 오지 않음이 함께", () => {
    render(<WorkerHealthStrip live={multi([OP, { state: "silent" }, N])} />);
    expect(screen.getByRole("status").textContent).toContain("3대 가운데 1대 과부하");
    expect(screen.getByText(tt.multiSilentHead(3, 1))).toBeInTheDocument();
  });

  it("여러 대 · 모두 기다리는 중 / 모두 옛 버전 / 모두 실행을 마침", () => {
    const { unmount } = render(
      <WorkerHealthStrip live={multi([{ state: "pending" }, { state: "pending" }])} />,
    );
    expect(screen.getByText(tt.pending)).toBeInTheDocument();
    unmount();
    const r2 = render(<WorkerHealthStrip live={multi([{ state: "old" }, { state: "old" }])} />);
    expect(screen.getByText(tt.oldOnly)).toBeInTheDocument();
    r2.unmount();
    render(<WorkerHealthStrip live={multi([{ state: "finished" }, { state: "finished" }])} />);
    expect(screen.getByText(tt.multiAllFinished)).toBeInTheDocument();
  });

  it("여러 대 · 정상과 끝난 부하기가 섞이면 초록 「정상」 표지가 없다", () => {
    const { container } = render(
      <WorkerHealthStrip live={multi([N, { state: "finished" }, { state: "finished" }])} />,
    );
    expect(screen.getByText("부하기 3대 가운데 1대 정상")).toBeInTheDocument();
    expect(container.querySelector(".text-green-700")).toBeNull();
    const exact = screen.getAllByText(
      (_, el) => el?.children.length === 0 && el.textContent === "정상",
    );
    expect(exact).toHaveLength(1);
    expect(exact[0].closest("table")).not.toBeNull();
  });

  it("여러 대 · 정상이 하나도 없으면 「부하기 3대」만", () => {
    render(
      <WorkerHealthStrip
        live={multi([{ state: "old" }, { state: "finished" }, { state: "pending" }])}
      />,
    );
    expect(screen.getByText("부하기 3대")).toBeInTheDocument();
    expect(screen.queryByText(/가운데/)).toBeNull();
  });

  it("role=status는 첫 머리 문장에만", () => {
    render(<WorkerHealthStrip live={multi([OP, { state: "silent" }, N])} />);
    expect(screen.getAllByRole("status")).toHaveLength(1);
  });
});
