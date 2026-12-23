import type { ReactNode } from "react";
import { onlineManager, QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useRequestMixPreview } from "../hooks";
import { MixPreviewSchema, type RequestMix } from "../schemas";

type Call = {
  url: string;
  body: { request_mix: RequestMix };
  signal: AbortSignal;
  answer: (body: unknown, status?: number) => void;
  fail: () => void;
};

let calls: Call[] = [];

beforeEach(() => {
  calls = [];
  vi.useFakeTimers();
  vi.stubGlobal(
    "fetch",
    vi.fn((url: string, init: RequestInit) => {
      if (!url.endsWith("/request-mix/preview")) throw new Error(`unexpected fetch ${url}`);
      return new Promise<Response>((resolve, reject) => {
        calls.push({
          url,
          body: JSON.parse(String(init.body)),
          signal: init.signal!,
          answer: (body, status = 200) =>
            resolve(
              new Response(JSON.stringify(body), {
                status,
                headers: { "content-type": "application/json" },
              }),
            ),
          fail: () => reject(new TypeError("Failed to fetch")),
        });
      });
    }),
  );
});

afterEach(() => {
  onlineManager.setOnline(true);
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

/** `values[i]`가 i번째 시점의 줄별 값이다. */
function mixOf(
  values: number[][],
  at: number[] = values.map((_, i) => i * 600),
  names: string[] = values.map(() => ""),
): RequestMix {
  return {
    entry: "rate",
    rows: values[0].map((_, k) => ({ steps: [{ id: `s${k}`, url: `GET /${k}` }] })),
    points: values.map((v, i) => ({ name: names[i], at_seconds: at[i], values: v })),
    repeat: 1,
    ...(values.length === 1 ? { length_seconds: 600 } : {}),
  };
}

/** 어느 요청의 답인지 `peak`로 가린다. */
function answerOf(peak: number) {
  return {
    flows: [{ name: null, needs_flow_row: false }],
    needs_start_row: false,
    steps: [],
    plan: { points: [], peak_starts: peak, total_seconds: 600, expected_requests: [] },
  };
}

type Props = { mix: RequestMix | null; shape: string; scenario: string; id?: string };

const BASE: Props = {
  mix: mixOf([
    [1, 2],
    [3, 4],
  ]),
  shape: "shape-a",
  scenario: "table-1",
  id: "S",
};

function setup(initial: Props = BASE, client = new QueryClient()) {
  const wrapper = ({ children }: { children: ReactNode }) => (
    <QueryClientProvider client={client}>{children}</QueryClientProvider>
  );
  return renderHook((p: Props) => useRequestMixPreview(p.id, p.mix, p.shape, p.scenario), {
    wrapper,
    initialProps: initial,
  });
}

const wait = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));
const settle = () => wait(400);
async function reply(call: Call, body: unknown, status?: number) {
  call.answer(body, status);
  await wait(10);
}
const peakOf = (h: ReturnType<typeof setup>) => h.result.current.plan?.peak_starts ?? null;

/** 처음 요청에 답 1을 받은 상태. */
async function answered(initial: Props = BASE) {
  const h = setup(initial);
  await settle();
  await reply(calls[0], answerOf(1));
  expect(peakOf(h)).toBe(1);
  return h;
}

describe("useRequestMixPreview", () => {
  it("asks once after the typing stops", async () => {
    const h = setup({ ...BASE, mix: mixOf([[1]]) });
    expect(h.result.current.pending).toBe(true);
    await wait(100);
    h.rerender({ ...BASE, mix: mixOf([[2]]) });
    await wait(100);
    h.rerender({ ...BASE, mix: mixOf([[3]]) });
    await wait(399);
    expect(calls).toHaveLength(0);
    await wait(1);
    expect(calls).toHaveLength(1);
    expect(calls[0].url).toBe("/api/scenarios/S/request-mix/preview");
    expect(calls[0].body).toEqual({ request_mix: mixOf([[3]]) });
    await reply(calls[0], answerOf(3));
    expect(h.result.current).toMatchObject({ fresh: true, pending: false, failure: null });
    await wait(5_000);
    expect(calls).toHaveLength(1);
  });

  it("does not ask without a mix or a scenario", async () => {
    const h = setup({ ...BASE, mix: null });
    await wait(1_000);
    h.rerender({ ...BASE, id: undefined });
    await wait(1_000);
    expect(calls).toHaveLength(0);
    expect(h.result.current).toMatchObject({
      plan: null,
      fresh: false,
      pending: false,
      failure: null,
    });
  });

  it("late_answer_never_lands_on_new_rows", async () => {
    const h = setup();
    await settle();
    h.rerender({ ...BASE, mix: mixOf([[1], [3]]), shape: "shape-less" });
    await reply(calls[0], answerOf(1));
    expect(peakOf(h)).toBeNull();
    expect(h.result.current.pending).toBe(true);
    await settle();
    expect(calls).toHaveLength(2);
    expect(calls[0].signal.aborted).toBe(true);
    expect(peakOf(h)).toBeNull();
    await reply(calls[1], answerOf(2));
    expect(peakOf(h)).toBe(2);
  });

  it("drops the answer when two points swap places", async () => {
    const h = await answered();
    // 시각을 맞바꾼 뒤 정렬하면 시각의 열은 그대로고 열의 차례만 바뀐다.
    h.rerender({
      ...BASE,
      mix: mixOf([
        [3, 4],
        [1, 2],
      ]),
      shape: "shape-swapped",
    });
    expect(peakOf(h)).toBeNull();
  });

  it("drops the answer when a point is removed and another added", async () => {
    const h = await answered();
    h.rerender({
      ...BASE,
      mix: mixOf(
        [
          [1, 2],
          [3, 4],
        ],
        [0, 900],
      ),
      shape: "shape-replaced",
    });
    expect(peakOf(h)).toBeNull();
  });

  it("drops the answer when only one time changes, and does not bring it back", async () => {
    const h = await answered();
    h.rerender({
      ...BASE,
      mix: mixOf(
        [
          [1, 2],
          [3, 4],
        ],
        [0, 601],
      ),
    });
    expect(peakOf(h)).toBeNull();
    await wait(100);
    h.rerender(BASE);
    expect(peakOf(h)).toBeNull();
    expect(h.result.current.pending).toBe(true);
    await settle();
    expect(calls).toHaveLength(2);
    expect(peakOf(h)).toBeNull();
    await reply(calls[1], answerOf(2));
    expect(peakOf(h)).toBe(2);
  });

  it("keeps the earlier plan, not fresh, while only values differ", async () => {
    const h = await answered();
    const next = {
      ...BASE,
      mix: mixOf([
        [1, 2],
        [3, 9],
      ]),
    };
    h.rerender(next);
    expect(h.result.current).toMatchObject({ fresh: false, pending: true });
    expect(peakOf(h)).toBe(1);
    await settle();
    expect(peakOf(h)).toBe(1);
    expect(h.result.current.fresh).toBe(false);
    await reply(calls[1], answerOf(2));
    expect(peakOf(h)).toBe(2);
    expect(h.result.current).toMatchObject({ fresh: true, pending: false });
  });

  it("shows the latest answer with the same structure while a newer value waits", async () => {
    const h = setup();
    await settle();
    h.rerender({
      ...BASE,
      mix: mixOf([
        [1, 2],
        [3, 9],
      ]),
    });
    await reply(calls[0], answerOf(1));
    expect(peakOf(h)).toBe(1);
    expect(h.result.current).toMatchObject({ fresh: false, pending: true });
  });

  it("does not ask again when only names change", async () => {
    const h = await answered();
    h.rerender({
      ...BASE,
      mix: mixOf(
        [
          [1, 2],
          [3, 4],
        ],
        [0, 600],
        ["시작", "마감"],
      ),
    });
    expect(h.result.current).toMatchObject({ fresh: true, pending: false });
    await wait(1_000);
    expect(calls).toHaveLength(1);
    expect(calls[0].body.request_mix.points.map((p) => p.name)).toEqual(["", ""]);
  });

  it("shows the server's words for a 400", async () => {
    const h = setup();
    await settle();
    await reply(calls[0], { error: "보낼 요청이 없습니다" }, 400);
    expect(h.result.current.failure).toEqual({ kind: "rejected", text: "보낼 요청이 없습니다" });
    expect(h.result.current.pending).toBe(false);
  });

  it("calls a 500 or a network error unknown, and retry asks again", async () => {
    const h = setup();
    await settle();
    await reply(calls[0], { error: "boom" }, 500);
    expect(h.result.current.failure).toEqual({ kind: "unknown" });
    act(() => h.result.current.retry());
    await wait(10);
    expect(calls).toHaveLength(2);
    expect(h.result.current).toMatchObject({ pending: true, failure: null });
    calls[1].fail();
    await wait(10);
    expect(h.result.current.failure).toEqual({ kind: "unknown" });
    act(() => h.result.current.retry());
    await wait(10);
    await reply(calls[2], answerOf(3));
    expect(peakOf(h)).toBe(3);
    expect(h.result.current.failure).toBeNull();
  });

  it("drops the earlier plan when the current value fails", async () => {
    const h = await answered();
    h.rerender({
      ...BASE,
      mix: mixOf([
        [1, 2],
        [3, 9],
      ]),
    });
    await settle();
    await reply(calls[1], { error: "boom" }, 500);
    expect(h.result.current).toMatchObject({ plan: null, fresh: false, pending: false });
    // 값을 더 고쳐도 지운 답은 돌아오지 않는다.
    h.rerender({
      ...BASE,
      mix: mixOf([
        [1, 2],
        [3, 8],
      ]),
    });
    expect(peakOf(h)).toBeNull();
  });

  it("hides a failure as soon as the value changes", async () => {
    const h = setup();
    await settle();
    await reply(calls[0], { error: "거절" }, 400);
    h.rerender({
      ...BASE,
      mix: mixOf([
        [1, 2],
        [3, 9],
      ]),
    });
    expect(h.result.current.failure).toBeNull();
    expect(h.result.current.pending).toBe(true);
  });

  it("asks again and drops the plan when the scenario table changes", async () => {
    const h = await answered();
    h.rerender({ ...BASE, scenario: "table-2" });
    expect(peakOf(h)).toBeNull();
    expect(h.result.current.pending).toBe(true);
    await settle();
    expect(calls).toHaveLength(2);
    expect(calls[1].body).toEqual(calls[0].body);
  });

  it("is silent while mix is null and compares the structure when it returns", async () => {
    const h = await answered();
    h.rerender({ ...BASE, mix: null });
    expect(h.result.current).toMatchObject({
      plan: null,
      fresh: false,
      pending: false,
      failure: null,
    });
    await wait(1_000);
    expect(calls).toHaveLength(1);
    // 같은 값으로 돌아오면 가진 답이 그대로 맞다.
    h.rerender(BASE);
    expect(peakOf(h)).toBe(1);
    expect(h.result.current).toMatchObject({ fresh: true, pending: false });
    // 열 차례가 바뀌어 돌아오면 지운 채다.
    h.rerender({ ...BASE, mix: null });
    h.rerender({ ...BASE, shape: "shape-swapped" });
    expect(peakOf(h)).toBeNull();
    expect(h.result.current.pending).toBe(true);
    await settle();
    expect(calls).toHaveLength(2);
  });

  it("still asks while the browser says it is offline", async () => {
    onlineManager.setOnline(false);
    const h = setup();
    await settle();
    expect(calls).toHaveLength(1);
    calls[0].fail();
    await wait(10);
    expect(h.result.current).toMatchObject({ failure: { kind: "unknown" }, pending: false });
    act(() => h.result.current.retry());
    await wait(10);
    await reply(calls[1], answerOf(2));
    expect(peakOf(h)).toBe(2);
  });

  it("retry does nothing unless the current value failed", async () => {
    const h = await answered();
    act(() => h.result.current.retry());
    await wait(10);
    expect(calls).toHaveLength(1);
    h.rerender({ ...BASE, mix: null });
    act(() => h.result.current.retry());
    await wait(10);
    expect(calls).toHaveLength(1);
  });

  it("does not bring back the plan a failed refetch erased", async () => {
    const client = new QueryClient();
    const h = setup(BASE, client);
    await settle();
    await reply(calls[0], answerOf(1));
    act(() => void client.invalidateQueries());
    await wait(10);
    calls[1].fail();
    await wait(10);
    expect(h.result.current).toMatchObject({ plan: null, failure: { kind: "unknown" } });
    h.rerender({
      ...BASE,
      mix: mixOf([
        [1, 2],
        [3, 9],
      ]),
    });
    expect(peakOf(h)).toBeNull();
    await settle();
    expect(peakOf(h)).toBeNull();
    await reply(calls[2], answerOf(3));
    expect(peakOf(h)).toBe(3);
  });

  it("does not use an answer from an earlier open dialog", async () => {
    const client = new QueryClient();
    const first = setup(BASE, client);
    await settle();
    await reply(calls[0], answerOf(1));
    first.unmount();
    await wait(10);
    const second = setup(BASE, client);
    expect(peakOf(second)).toBeNull();
    await settle();
    expect(calls).toHaveLength(2);
    expect(peakOf(second)).toBeNull();
  });
});

describe("MixPreviewSchema", () => {
  const point = (extra: object) => ({
    name: "",
    at_seconds: 600,
    targets: [40, 120, 300, 80],
    actual: [40, 210, 210, 80],
    starts: [40, 0, 210, 80],
    ...extra,
  });
  const PAIR = { kind: "pair", row: 2, needs: 1, per: [1, 1], short: 180 };
  const TIED = { kind: "tied", short: [0], more: [1, 2] };

  it("reads what the server sends without losing a key", () => {
    const body = {
      flows: [
        { name: "구매", needs_flow_row: false },
        { name: null, needs_flow_row: true },
      ],
      needs_start_row: false,
      steps: [
        { id: "01A", name: "구매하기", counts: [1, 0] },
        { id: "01B", name: "재확인", uncounted: "conditional" },
        { id: "01C", name: "안 씀", uncounted: "never" },
      ],
      plan: {
        points: [
          point({}),
          point({ problem: { reasons: [PAIR], fixed: { values: [40, 300, 300, 80] } } }),
          point({
            problem: { reasons: [TIED], fixed: { values: [40, 300, 300, 80], total_rps: 720 } },
          }),
        ],
        peak_starts: 330,
        total_seconds: 660,
        expected_requests: [26400, 54450, 37500, 16050],
      },
    };
    expect(MixPreviewSchema.parse(body)).toEqual(body);
    const countsOnly = { flows: body.flows, needs_start_row: false, steps: body.steps };
    expect(MixPreviewSchema.parse(countsOnly)).toEqual(countsOnly);
  });
});
