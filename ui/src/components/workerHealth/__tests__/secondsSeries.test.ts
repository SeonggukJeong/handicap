import { describe, expect, it } from "vitest";
import type { WorkerSeconds } from "../../../api/schemas";
import { overloadedBands, secondTicks, secondsPoints, swapUnitOf } from "../secondsSeries";

function seconds(over: Partial<WorkerSeconds> & { t: number[] }): WorkerSeconds {
  const n = over.t.length;
  const nulls = Array.from({ length: n }, () => null);
  return {
    worker_id: "a",
    delay_max_us: Array.from({ length: n }, () => 0),
    proc_cpu_permille: nulls,
    sys_cpu_permille: nulls,
    proc_mem_bytes: nulls,
    used_mem_bytes: nulls,
    swap_used_bytes: nulls,
    cause: nulls,
    ...over,
  };
}

function causes(t: number[], on: (s: number) => boolean): WorkerSeconds["cause"] {
  return t.map((s) => (on(s) ? "load" : null));
}

function range(from: number, toIncl: number): number[] {
  return Array.from({ length: toIncl - from + 1 }, (_, i) => from + i);
}

describe("secondsPoints", () => {
  it("점: 단위 바꾸기와 null", () => {
    const w = seconds({
      t: [3],
      delay_max_us: [2_100],
      proc_cpu_permille: [250],
      sys_cpu_permille: [null],
      swap_used_bytes: [1_073_741_824],
    });
    expect(secondsPoints(w, "GB")).toEqual([
      { x: 3, delayMs: 2.1, procPct: 25, sysPct: null, swap: 1 },
    ]);
    expect(secondsPoints(w, "MB")[0].swap).toBe(1024);
  });

  it("null 스왑은 null로 남는다", () => {
    expect(secondsPoints(seconds({ t: [0] }), "MB")[0].swap).toBeNull();
  });
});

describe("swapUnitOf", () => {
  it("스왑 단위", () => {
    expect(swapUnitOf(seconds({ t: [0, 1], swap_used_bytes: [5, 1_073_741_824] }))).toBe("GB");
    expect(swapUnitOf(seconds({ t: [0, 1], swap_used_bytes: [5, 1_073_741_823] }))).toBe("MB");
    expect(swapUnitOf(seconds({ t: [0, 1] }))).toBe("MB");
  });
});

describe("overloadedBands", () => {
  it("띠: 이어진 과부하 초는 하나", () => {
    const t = [0, 1, 2, 3, 4];
    const w = seconds({ t, cause: [null, "load", "load", null, "load"] });
    expect(overloadedBands(w)).toEqual([
      { x1: 0.5, x2: 2.5 },
      { x1: 3.5, x2: 4.5 },
    ]);
  });

  it("띠: 초가 건너뛰면 끊는다", () => {
    const w = seconds({ t: [10, 11, 15], cause: ["load", "load", "load"] });
    expect(overloadedBands(w)).toEqual([
      { x1: 9.5, x2: 11.5 },
      { x1: 14.5, x2: 15.5 },
    ]);
  });

  it("띠: 과부하가 없으면 빈 배열", () => {
    expect(overloadedBands(seconds({ t: [0, 1, 2] }))).toEqual([]);
  });

  it("띠: 첫 초와 마지막 초의 과부하", () => {
    const w = seconds({ t: [0, 1, 2], cause: ["load", null, "load"] });
    expect(overloadedBands(w)).toEqual([
      { x1: -0.5, x2: 0.5 },
      { x1: 1.5, x2: 2.5 },
    ]);
  });

  it("띠: 600초 이하는 합치지 않는다", () => {
    const t = range(0, 599);
    const w = seconds({ t, cause: causes(t, (s) => s % 2 === 0) });
    expect(overloadedBands(w)).toHaveLength(300);
  });

  it("띠: 긴 run은 붙어 보이는 띠를 합친다", () => {
    const t = range(0, 1199);
    const alt = seconds({ t, cause: causes(t, (s) => s % 2 === 0) });
    expect(overloadedBands(alt)).toEqual([{ x1: -0.5, x2: 1198.5 }]);

    const gap2 = seconds({ t, cause: causes(t, (s) => [0, 1, 4, 5].includes(s)) });
    expect(overloadedBands(gap2)).toEqual([
      { x1: -0.5, x2: 1.5 },
      { x1: 3.5, x2: 5.5 },
    ]);

    const longT = range(0, 28_799);
    const long = seconds({ t: longT, cause: causes(longT, (s) => s % 2 === 0) });
    expect(overloadedBands(long)).toEqual([{ x1: -0.5, x2: 28_798.5 }]);
  });

  it("띠: 긴 run의 1초 과부하도 step초 너비로 그린다", () => {
    const t = range(0, 28_799); // step = ceil(28800 / 600) = 48
    const at = (...secs: number[]) => seconds({ t, cause: causes(t, (s) => secs.includes(s)) });
    expect(overloadedBands(at(14_400))).toEqual([{ x1: 14_376, x2: 14_424 }]);
    expect(overloadedBands(at(0))).toEqual([{ x1: -0.5, x2: 47.5 }]);
    expect(overloadedBands(at(28_799))).toEqual([{ x1: 28_751.5, x2: 28_799.5 }]);
  });

  it("띠: 600초 run의 1초 과부하는 그대로", () => {
    const t = range(0, 599);
    const w = seconds({ t, cause: causes(t, (s) => s === 300) });
    expect(overloadedBands(w)).toEqual([{ x1: 299.5, x2: 300.5 }]);
  });

  it("띠: 49초마다 한 초 — 가장자리가 아니면 588개 모두 48초 너비", () => {
    const t = range(0, 28_799);
    // 중심 24 + 49k — 앞뒤 띠가 가장자리에 걸리지 않는 가장 많은 개수는 587
    const w = seconds({
      t,
      cause: causes(t, (s) => s >= 24 && (s - 24) % 49 === 0 && s <= 28_738),
    });
    const bands = overloadedBands(w);
    expect(bands).toHaveLength(587);
    for (const b of bands) expect(b.x2 - b.x1).toBe(48);
    for (let i = 1; i < bands.length; i++) expect(bands[i].x1).toBeGreaterThan(bands[i - 1].x2);
    expect(bands[0].x1).toBe(0);
    expect(bands[bands.length - 1].x2).toBeLessThanOrEqual(28_799.5);
  });

  it("띠: 49초마다 한 초가 0초부터면 첫 두 띠가 하나로 이어진다", () => {
    const t = range(0, 28_799);
    const w = seconds({ t, cause: causes(t, (s) => s % 49 === 0) });
    const bands = overloadedBands(w);
    expect(bands).toHaveLength(587);
    expect(bands[0]).toEqual({ x1: -0.5, x2: 73 });
    for (const b of bands.slice(1)) expect(b.x2 - b.x1).toBe(48);
    for (let i = 1; i < bands.length; i++) expect(bands[i].x1).toBeGreaterThan(bands[i - 1].x2);
    expect(bands.every((b) => b.x1 >= -0.5 && b.x2 <= 28_799.5)).toBe(true);
  });

  it("띠: 줄이 없는 초도 사이 초로 센다", () => {
    // t 0..1199 중 줄이 있는 초만 — 0, 1, 5, 6: 사이는 2 3 4 = 3초
    const w = seconds({ t: [0, 1, 5, 6, 1199], cause: ["load", "load", "load", "load", null] });
    expect(overloadedBands(w)).toEqual([
      { x1: -0.5, x2: 1.5 },
      { x1: 4.5, x2: 6.5 },
    ]);
  });
});

describe("secondTicks", () => {
  it("눈금: 정수 초", () => {
    expect(secondTicks(0, 59)).toEqual([0, 10, 20, 30, 40, 50]);
    expect(secondTicks(0, 599)).toEqual([0, 120, 240, 360, 480]);
    expect(secondTicks(0, 28_799)).toEqual([0, 7200, 14_400, 21_600]);
    expect(secondTicks(0, 0)).toEqual([0]);
    expect(secondTicks(3, 9)).toEqual([3, 4, 5, 6, 7, 8, 9]);
    expect(secondTicks(3, 20)).toEqual([5, 10, 15, 20]);
  });
});
