import { describe, expect, it } from "vitest";
import type { JenniferPod } from "../../../api/jennifer";
import {
  baselineRefs,
  cpuBaselineHidden,
  filterPods,
  nextSort,
  pctOfLimit,
  refLabelBelow,
  shownPods,
  sortPods,
  sparkTop,
  togglePick,
  type Picked,
} from "../podCalc";

function pod(name: string, cpu_max: number | null = null): JenniferPod {
  return {
    name,
    cpu_max,
    cpu_avg: null,
    heap_max: null,
    mem_max: null,
    tps_avg: null,
    first_ms: 0,
    last_ms: 0,
    appeared: false,
    gone: false,
    cpu_spark: [],
  };
}

const names = (ps: JenniferPod[]) => ps.map((p) => p.name);

describe("podCalc", () => {
  it("nextSort — 같은 칸은 뒤집고 다른 칸은 이름 오름·숫자 내림", () => {
    expect(nextSort({ key: "cpu_max", dir: -1 }, "cpu_max")).toEqual({ key: "cpu_max", dir: 1 });
    expect(nextSort({ key: "cpu_max", dir: 1 }, "cpu_max")).toEqual({ key: "cpu_max", dir: -1 });
    expect(nextSort({ key: "cpu_max", dir: -1 }, "name")).toEqual({ key: "name", dir: 1 });
    expect(nextSort({ key: "name", dir: 1 }, "heap_max")).toEqual({ key: "heap_max", dir: -1 });
  });

  it("sortPods — null은 오름·내림 모두 맨 아래, 같은 값은 이름 순", () => {
    const input = [pod("a", 0.2), pod("n", null), pod("b", 0.2), pod("c", 0.5)];
    expect(names(sortPods(input, { key: "cpu_max", dir: -1 }))).toEqual(["c", "a", "b", "n"]);
    expect(names(sortPods(input, { key: "cpu_max", dir: 1 }))).toEqual(["a", "b", "c", "n"]);
    expect(names(input)).toEqual(["a", "n", "b", "c"]);
  });

  it("sortPods — 이름은 글자 코드 순", () => {
    const ps = [pod("b"), pod("B"), pod("a")];
    expect(names(sortPods(ps, { key: "name", dir: 1 }))).toEqual(["B", "a", "b"]);
    expect(names(sortPods(ps, { key: "name", dir: -1 }))).toEqual(["b", "a", "B"]);
  });

  it("filterPods — 대소문자 구분 부분 일치", () => {
    const ps = [pod("web-1"), pod("Web-2"), pod("db")];
    expect(filterPods(ps, "")).toBe(ps);
    expect(names(filterPods(ps, "eb"))).toEqual(["web-1", "Web-2"]);
    expect(names(filterPods(ps, "web"))).toEqual(["web-1"]);
  });

  it("togglePick — 넷째를 고르면 첫째가 빠지고 그 색을 받는다", () => {
    const p: Picked[] = [
      { name: "a", slot: 0 },
      { name: "b", slot: 1 },
      { name: "c", slot: 2 },
    ];
    expect(togglePick(p, "d")).toEqual([
      { name: "b", slot: 1 },
      { name: "c", slot: 2 },
      { name: "d", slot: 0 },
    ]);
  });

  it("togglePick — 고른 것을 다시 누르면 빠지고 남은 것의 색은 그대로", () => {
    const p: Picked[] = [
      { name: "a", slot: 0 },
      { name: "b", slot: 1 },
    ];
    expect(togglePick(p, "a")).toEqual([{ name: "b", slot: 1 }]);
    expect(togglePick(togglePick(p, "a"), "c")).toEqual([
      { name: "b", slot: 1 },
      { name: "c", slot: 0 },
    ]);
  });

  it("shownPods — 직접 고른 것이 튀는 pod를 이긴다", () => {
    const picked: Picked[] = [{ name: "x", slot: 1 }];
    expect(shownPods(picked, "top3", ["a", "b"])).toBe(picked);
    expect(shownPods([], "top3", ["a", "b", "c"])).toEqual([
      { name: "a", slot: 0 },
      { name: "b", slot: 1 },
      { name: "c", slot: 2 },
    ]);
    expect(shownPods([], "off", ["a"])).toEqual([]);
  });

  it("pctOfLimit — 반올림, limit 없음·0·v null은 null", () => {
    expect(pctOfLimit(1681, 2000)).toBe(84);
    expect(pctOfLimit(1441, 2048)).toBe(70);
    expect(pctOfLimit(1, undefined)).toBeNull();
    expect(pctOfLimit(null, 5)).toBeNull();
    expect(pctOfLimit(1, 0)).toBeNull();
    expect(pctOfLimit(Number.NaN, 5)).toBeNull();
    expect(pctOfLimit(1, Number.POSITIVE_INFINITY)).toBeNull();
  });

  it("baselineRefs — CPU는 밀리코어일 때만", () => {
    const b = { cpu_request_m: 500, cpu_limit_m: 2000 };
    expect(baselineRefs(b, "cpu", false)).toEqual([]);
    expect(baselineRefs(b, "cpu", true)).toEqual([
      { kind: "rq", value: 500, label: "requests 500 m" },
      { kind: "lm", value: 2000, label: "limits 2,000 m" },
    ]);
    expect(baselineRefs({ mem_limit_mb: 4096 }, "mem", false)).toEqual([
      { kind: "lm", value: 4096, label: "limits 4,096 MB" },
    ]);
    expect(baselineRefs(undefined, "mem", true)).toEqual([]);
    expect(baselineRefs({ mem_request_mb: 1 }, "cpu", true)).toEqual([]);
  });

  it("cpuBaselineHidden — 코어 수가 없고 CPU 기준선이 적혀 있을 때만 true", () => {
    expect(cpuBaselineHidden({ cpu_request_m: 500 }, false)).toBe(true);
    expect(cpuBaselineHidden({ cpu_limit_m: 500 }, false)).toBe(true);
    expect(cpuBaselineHidden({ cpu_request_m: 500 }, true)).toBe(false);
    expect(cpuBaselineHidden({ mem_limit_mb: 500 }, false)).toBe(false);
    expect(cpuBaselineHidden(undefined, false)).toBe(false);
  });

  it("refLabelBelow — 12px 미만이면 아래쪽 선, 같으면 rq", () => {
    expect(
      refLabelBelow([
        { kind: "rq", y: 100 },
        { kind: "lm", y: 95 },
      ]),
    ).toBe("rq");
    expect(
      refLabelBelow([
        { kind: "rq", y: 90 },
        { kind: "lm", y: 95 },
      ]),
    ).toBe("lm");
    expect(
      refLabelBelow([
        { kind: "rq", y: 90 },
        { kind: "lm", y: 90 },
      ]),
    ).toBe("rq");
    expect(
      refLabelBelow([
        { kind: "rq", y: 90 },
        { kind: "lm", y: 102 },
      ]),
    ).toBeNull();
    expect(refLabelBelow([{ kind: "rq", y: 90 }])).toBeNull();
    expect(refLabelBelow([])).toBeNull();
  });

  it("sparkTop — 값이 없거나 0이면 1", () => {
    expect(sparkTop([])).toBe(1);
    expect(sparkTop([pod("a", null), pod("b", 0)])).toBe(1);
    expect(sparkTop([pod("a", 0.3), pod("b", 0.7), pod("c", null)])).toBe(0.7);
  });
});
