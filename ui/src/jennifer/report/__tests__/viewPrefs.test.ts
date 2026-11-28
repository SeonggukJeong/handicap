import { beforeEach, describe, expect, it, vi } from "vitest";
import { DEFAULT_PREFS, loadPrefs, savePrefs } from "../viewPrefs";

const KEY = "handicap:report:jennifer-view:v1";

describe("viewPrefs", () => {
  beforeEach(() => {
    window.localStorage.clear();
  });

  it("nothing stored gives defaults", () => {
    expect(loadPrefs()).toEqual(DEFAULT_PREFS);
    expect(DEFAULT_PREFS).toEqual({
      open: false,
      metrics: { tps: true, cpu: true, heap: true, mem: true, rt: false, users: false },
      hover: "one",
      hot: "top3",
      by: "cpu",
    });
  });

  it("round-trips", () => {
    const p = {
      open: true,
      metrics: { tps: false, cpu: true, heap: false, mem: true, rt: true, users: true },
      hover: "line" as const,
      hot: "off" as const,
      by: "mem" as const,
    };
    savePrefs(p);
    expect(loadPrefs()).toEqual(p);
  });

  it("옛 저장값에는 hot·by 처음 값을 채운다", () => {
    window.localStorage.setItem(KEY, '{"open":true,"hover":"box"}');
    const p = loadPrefs();
    expect(p.hot).toBe("top3");
    expect(p.by).toBe("cpu");
    expect(p.open).toBe(true);
    expect(p.hover).toBe("box");
  });

  it("by가 heap으로 저장돼 있으면 heap", () => {
    window.localStorage.setItem(KEY, '{"by":"heap"}');
    const p = loadPrefs();
    expect(p.by).toBe("heap");
    expect(p.hot).toBe("top3");
  });

  it("hot·by가 이상한 값이면 처음 값", () => {
    window.localStorage.setItem(KEY, '{"hot":"x","by":1}');
    const p = loadPrefs();
    expect(p.hot).toBe("top3");
    expect(p.by).toBe("cpu");
  });

  it("broken JSON gives defaults", () => {
    window.localStorage.setItem(KEY, "{broken");
    expect(loadPrefs()).toEqual(DEFAULT_PREFS);
  });

  it("wrong types fall back per field", () => {
    window.localStorage.setItem(KEY, '{"open":"yes","hover":"zzz","metrics":{"tps":false}}');
    const p = loadPrefs();
    expect(p.open).toBe(false);
    expect(p.hover).toBe("one");
    expect(p.metrics).toEqual({ ...DEFAULT_PREFS.metrics, tps: false });
  });

  it("non-object JSON gives defaults", () => {
    window.localStorage.setItem(KEY, "null");
    expect(loadPrefs()).toEqual(DEFAULT_PREFS);
  });

  it("savePrefs does not throw when setItem throws", () => {
    const spy = vi.spyOn(window.localStorage, "setItem").mockImplementation(() => {
      throw new Error("quota");
    });
    try {
      expect(() => savePrefs({ ...DEFAULT_PREFS, open: true })).not.toThrow();
      expect(spy).toHaveBeenCalledTimes(1);
    } finally {
      spy.mockRestore();
    }
  });

  it("loadPrefs gives defaults when getItem throws", () => {
    const spy = vi.spyOn(window.localStorage, "getItem").mockImplementation(() => {
      throw new Error("denied");
    });
    try {
      expect(loadPrefs()).toEqual(DEFAULT_PREFS);
      expect(spy).toHaveBeenCalledTimes(1);
    } finally {
      spy.mockRestore();
    }
  });
});
