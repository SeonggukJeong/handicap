import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, renderHook } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useRunJennifer } from "../hooks";

const fetchMock = vi.fn();
let qc: QueryClient;

function body(collecting: boolean) {
  return {
    collecting,
    note: null,
    snapshot: null,
    timing: null,
    t0_ms: null,
    end_ms: null,
    load: null,
    stair_bounds_ms: [],
    clock_note: false,
    domains: [],
  };
}

function jsonResponse(b: unknown): Response {
  return new Response(JSON.stringify(b), {
    status: 200,
    headers: { "content-type": "application/json" },
  });
}

function wrapper({ children }: { children: ReactNode }) {
  return <QueryClientProvider client={qc}>{children}</QueryClientProvider>;
}

beforeEach(() => {
  qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  vi.useFakeTimers();
  fetchMock.mockReset();
  vi.stubGlobal("fetch", fetchMock);
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe("useRunJennifer", () => {
  it("refetches only while collecting", async () => {
    fetchMock
      .mockImplementationOnce(() => Promise.resolve(jsonResponse(body(true))))
      .mockImplementation(() => Promise.resolve(jsonResponse(body(false))));
    const { result } = renderHook(() => useRunJennifer("r1"), { wrapper });

    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });
    expect(fetchMock).toHaveBeenCalledTimes(1);
    expect(result.current.data?.collecting).toBe(true);

    await act(async () => {
      await vi.advanceTimersByTimeAsync(4999);
    });
    expect(fetchMock).toHaveBeenCalledTimes(1);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(1);
      await vi.advanceTimersByTimeAsync(0);
    });
    expect(fetchMock).toHaveBeenCalledTimes(2);
    await vi.waitFor(() => expect(result.current.data?.collecting).toBe(false));

    await act(async () => {
      await vi.advanceTimersByTimeAsync(10000);
    });
    expect(fetchMock).toHaveBeenCalledTimes(2);
  });

  it("passes React Query's abort signal to fetch", async () => {
    fetchMock.mockImplementation(() => Promise.resolve(jsonResponse(body(false))));
    renderHook(() => useRunJennifer("sig"), { wrapper });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });
    expect(fetchMock).toHaveBeenCalledTimes(1);
    const init = fetchMock.mock.calls[0][1] as RequestInit | undefined;
    expect(init?.signal).toBeInstanceOf(AbortSignal);
  });

  it("finished run is never stale", async () => {
    fetchMock.mockImplementation(() => Promise.resolve(jsonResponse(body(false))));
    const { result } = renderHook(() => useRunJennifer("done"), { wrapper });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });
    expect(result.current.data?.collecting).toBe(false);
    expect(
      qc
        .getQueryCache()
        .find({ queryKey: ["run-jennifer", "done"] })
        ?.isStale(),
    ).toBe(false);
  });

  it("collecting run is stale", async () => {
    fetchMock.mockImplementation(() => Promise.resolve(jsonResponse(body(true))));
    const { result } = renderHook(() => useRunJennifer("live"), { wrapper });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });
    expect(result.current.data?.collecting).toBe(true);
    expect(
      qc
        .getQueryCache()
        .find({ queryKey: ["run-jennifer", "live"] })
        ?.isStale(),
    ).toBe(true);
  });
});
