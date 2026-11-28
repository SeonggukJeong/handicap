import { afterEach, describe, expect, it, vi } from "vitest";
import {
  baselineSummary,
  readRememberedSelection,
  selectionFromConfig,
  selectionHint,
  selectionToConfig,
  writeRememberedSelection,
} from "../selection";

const KEY = "handicap:run:jennifer-selection:v1";

describe("selectionToConfig", () => {
  it("none은 undefined", () => {
    expect(selectionToConfig({ mode: "none" }, 3)).toBeUndefined();
  });
  it("all은 domain_ids 키 없이", () => {
    const cfg = selectionToConfig({ mode: "all" }, 3);
    expect(cfg).toEqual({ targets: [{ connection_id: 3, mode: "all" }] });
    expect(Object.keys(cfg!.targets[0])).not.toContain("domain_ids");
  });
  it("selected는 순서 그대로 domain_ids", () => {
    expect(selectionToConfig({ mode: "selected", domainIds: [2, 1] }, 3)).toEqual({
      targets: [{ connection_id: 3, mode: "selected", domain_ids: [2, 1] }],
    });
  });
});

describe("selectionFromConfig", () => {
  it("cfg 없음은 none", () => {
    expect(selectionFromConfig(undefined, 3)).toEqual({
      kind: "selection",
      selection: { mode: "none" },
    });
    expect(selectionFromConfig(undefined, undefined)).toEqual({
      kind: "selection",
      selection: { mode: "none" },
    });
  });
  it("연결 일치 all", () => {
    expect(selectionFromConfig({ targets: [{ connection_id: 3, mode: "all" }] }, 3)).toEqual({
      kind: "selection",
      selection: { mode: "all" },
    });
  });
  it("연결 일치 selected", () => {
    expect(
      selectionFromConfig(
        { targets: [{ connection_id: 3, mode: "selected", domain_ids: [5, 4] }] },
        3,
      ),
    ).toEqual({ kind: "selection", selection: { mode: "selected", domainIds: [5, 4] } });
  });
  it("연결 불일치는 orphan", () => {
    expect(selectionFromConfig({ targets: [{ connection_id: 2, mode: "all" }] }, 3)).toEqual({
      kind: "orphan",
    });
  });
  it("연결 없음 + cfg 있음은 orphan", () => {
    expect(
      selectionFromConfig({ targets: [{ connection_id: 3, mode: "all" }] }, undefined),
    ).toEqual({ kind: "orphan" });
  });
  it("targets 0개·2개는 orphan", () => {
    expect(selectionFromConfig({ targets: [] }, 3)).toEqual({ kind: "orphan" });
    expect(
      selectionFromConfig(
        {
          targets: [
            { connection_id: 3, mode: "all" },
            { connection_id: 3, mode: "all" },
          ],
        },
        3,
      ),
    ).toEqual({ kind: "orphan" });
  });
});

describe("selectionHint", () => {
  it("none은 undefined", () => {
    expect(selectionHint({ mode: "none" })).toBeUndefined();
  });
  it("all", () => {
    expect(selectionHint({ mode: "all" })).toBe("전체 도메인");
  });
  it("selected 3개", () => {
    expect(selectionHint({ mode: "selected", domainIds: [1, 2, 3] })).toBe("도메인 3개");
  });
});

describe("baselineSummary", () => {
  it("없거나 비면 null", () => {
    expect(baselineSummary(undefined)).toBeNull();
    expect(baselineSummary({})).toBeNull();
  });
  it("네 값", () => {
    expect(
      baselineSummary({
        mem_request_mb: 2048,
        mem_limit_mb: 4096,
        cpu_request_m: 500,
        cpu_limit_m: 2000,
      }),
    ).toBe("메모리 2,048 / 4,096 MB · CPU 500 / 2,000 m (requests / limits)");
  });
  it("메모리 requests만", () => {
    expect(baselineSummary({ mem_request_mb: 1024 })).toBe(
      "메모리 1,024 / – MB (requests / limits)",
    );
  });
  it("CPU limits만", () => {
    expect(baselineSummary({ cpu_limit_m: 2000 })).toBe("CPU – / 2,000 m (requests / limits)");
  });
});

describe("remembered selection", () => {
  afterEach(() => {
    vi.restoreAllMocks();
    window.localStorage.clear();
  });
  it("write → read 같은 값", () => {
    const v = { targets: [{ connection_id: 1, mode: "selected" as const, domain_ids: [10000] }] };
    writeRememberedSelection(v);
    expect(readRememberedSelection()).toEqual(v);
  });
  it("none 왕복", () => {
    writeRememberedSelection("none");
    expect(readRememberedSelection()).toBe("none");
  });
  it("저장된 게 없으면 null", () => {
    expect(readRememberedSelection()).toBeNull();
  });
  it("깨진 JSON이면 null", () => {
    window.localStorage.setItem(KEY, "{not json");
    expect(readRememberedSelection()).toBeNull();
  });
  it("스키마를 못 통과하면 null", () => {
    window.localStorage.setItem(KEY, JSON.stringify({ targets: [{ connection_id: "x" }] }));
    expect(readRememberedSelection()).toBeNull();
  });
  it("localStorage가 던져도 던지지 않는다", () => {
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("blocked");
    });
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("blocked");
    });
    expect(readRememberedSelection()).toBeNull();
    expect(() => writeRememberedSelection("none")).not.toThrow();
  });
});
