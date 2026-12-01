import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useDefaultLatencyBasis } from "../hooks";

const fetchMock = vi.fn();

function wrapper({ children }: { children: ReactNode }) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return <QueryClientProvider client={qc}>{children}</QueryClientProvider>;
}

function row(key: string, value: number) {
  return {
    key,
    label: "l",
    group: "run_defaults",
    value,
    default: 1,
    min: 0,
    max: 1,
    unit: "",
    mutable: true,
    source: "default",
  };
}

function ok(settings: unknown[]): Response {
  return new Response(JSON.stringify({ settings }), {
    status: 200,
    headers: { "content-type": "application/json" },
  });
}

beforeEach(() => {
  fetchMock.mockReset();
  vi.stubGlobal("fetch", fetchMock);
});
afterEach(() => vi.unstubAllGlobals());

describe("useDefaultLatencyBasis", () => {
  it("설정 값 0이면 헤더까지", async () => {
    fetchMock.mockResolvedValue(ok([row("default_latency_basis", 0)]));
    const { result } = renderHook(() => useDefaultLatencyBasis(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    expect(result.current).toEqual({ basis: "header", ready: true });
  });
  it("설정 값 1이면 본문까지", async () => {
    fetchMock.mockResolvedValue(ok([row("default_latency_basis", 1)]));
    const { result } = renderHook(() => useDefaultLatencyBasis(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    expect(result.current).toEqual({ basis: "body", ready: true });
  });
  it("500 응답이면 폴백이고 ready", async () => {
    fetchMock.mockResolvedValue(
      new Response(JSON.stringify({ error: "x" }), {
        status: 500,
        headers: { "content-type": "application/json" },
      }),
    );
    const { result } = renderHook(() => useDefaultLatencyBasis(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    expect(result.current).toEqual({ basis: "body", ready: true });
  });
  it("행이 없으면 폴백", async () => {
    fetchMock.mockResolvedValue(ok([row("other", 0)]));
    const { result } = renderHook(() => useDefaultLatencyBasis(), { wrapper });
    await waitFor(() => expect(result.current.ready).toBe(true));
    expect(result.current).toEqual({ basis: "body", ready: true });
  });
  it("응답 전 첫 렌더는 폴백이고 ready가 아니다", () => {
    fetchMock.mockReturnValue(new Promise(() => {}));
    const { result } = renderHook(() => useDefaultLatencyBasis(), { wrapper });
    expect(result.current).toEqual({ basis: "body", ready: false });
  });
});
