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

  it("여러 대는 아직 그리지 않는다", () => {
    const one = live();
    const two = WorkerHealthLiveSchema.parse({
      ...one,
      worker_count: 2,
      workers: [one.workers[0], { ...one.workers[0], worker_id: "b" }],
    });
    const { container } = render(<WorkerHealthStrip live={two} />);
    expect(container.firstChild).toBeNull();
  });
});
