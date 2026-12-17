import { renderHook } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { useStickyLate } from "../useStickyLate";
import type { LiveEdge, WorkerRef } from "../../api/schemas";

const A: WorkerRef = { worker_id: "a", number: 1, hostname: "H" };
const edge = (late: WorkerRef[], caught_up: boolean): LiveEdge => ({
  complete_through: 1,
  shown_through: 2,
  caught_up,
  late_workers: late,
});

describe("useStickyLate", () => {
  type P = { id: string; running: boolean; e: LiveEdge | undefined };
  const setup = (init: P) =>
    renderHook((p: P) => useStickyLate(p.id, p.running, p.e), { initialProps: init });

  it("늦음이 비고 아직 못 따라잡았으면 마지막 목록을 유지한다", () => {
    const h = setup({ id: "R", running: true, e: edge([A], false) });
    expect(h.result.current).toEqual([A]);
    h.rerender({ id: "R", running: true, e: edge([], false) });
    expect(h.result.current).toEqual([A]);
  });
  it("caught_up이면 빈 목록", () => {
    const h = setup({ id: "R", running: true, e: edge([A], false) });
    h.rerender({ id: "R", running: true, e: edge([], true) });
    expect(h.result.current).toEqual([]);
  });
  it("running false면 빈 목록", () => {
    const h = setup({ id: "R", running: true, e: edge([A], false) });
    h.rerender({ id: "R", running: false, e: edge([A], false) });
    expect(h.result.current).toEqual([]);
  });
  it("runId가 바뀌면 빈 목록", () => {
    const h = setup({ id: "R", running: true, e: edge([A], false) });
    h.rerender({ id: "R2", running: true, e: edge([], false) });
    expect(h.result.current).toEqual([]);
  });
  it("edge가 없어지면 빈 목록", () => {
    const h = setup({ id: "R", running: true, e: edge([A], false) });
    h.rerender({ id: "R", running: true, e: undefined });
    expect(h.result.current).toEqual([]);
  });
});
