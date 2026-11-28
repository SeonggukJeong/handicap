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
    });
  });

  it("round-trips", () => {
    const p = {
      open: true,
      metrics: { tps: false, cpu: true, heap: false, mem: true, rt: true, users: true },
      hover: "line" as const,
    };
    savePrefs(p);
    expect(loadPrefs()).toEqual(p);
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
