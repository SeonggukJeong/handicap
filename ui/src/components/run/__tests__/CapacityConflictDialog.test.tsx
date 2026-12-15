import { render, screen, within, waitFor, act } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { CapacityConflictDialog } from "../CapacityConflictDialog";
import { reduceProfileToCapacity, type CapacityConflict } from "../capacityConflict";
import { queryKeys } from "../../../api/hooks";
import type { Profile } from "../../../api/schemas";
import type { PoolWorkerSummary } from "../../../api/pool";

const fetchMock = vi.fn();

function w(over: Partial<PoolWorkerSummary> & { worker_id: string }): PoolWorkerSummary {
  return {
    hostname: "PC",
    capacity_vus: 400,
    busy: false,
    run_id: null,
    last_seen_secs_ago: 1,
    drained: false,
    capacity_override: null,
    label: null,
    stable: true,
    ...over,
  };
}

let workers: PoolWorkerSummary[] = [];
let listStatus = 200;
let patchStatus: Record<string, number> = {};
let patchGate: Promise<void> | null = null;

function json(body: unknown, status = 200) {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json" },
  });
}

function installFetch() {
  fetchMock.mockImplementation(async (url: string, init?: RequestInit) => {
    if (init?.method === "PATCH") {
      const id = decodeURIComponent(url.replace("/api/pool/workers/", ""));
      if (patchGate) await patchGate;
      const st = patchStatus[id] ?? 200;
      if (st !== 200) return json({ error: "boom" }, st);
      const body = JSON.parse(String(init.body)) as { capacity_override: number };
      workers = workers.map((x) =>
        x.worker_id === id ? { ...x, capacity_override: body.capacity_override } : x,
      );
      return json(workers.find((x) => x.worker_id === id));
    }
    if (listStatus !== 200) return new Response(null, { status: listStatus });
    return json({
      pool_mode: false,
      workers,
      heartbeat_interval_seconds: 5,
      stale_timeout_seconds: 15,
    });
  });
}

const fixed = { vus: 1200, duration_seconds: 30 } as unknown as Profile;
const open = { target_rps: 50, max_in_flight: 1200, duration_seconds: 30 } as unknown as Profile;
const curve = {
  vu_stages: [
    { target: 1200, duration_seconds: 10 },
    { target: 600, duration_seconds: 10 },
  ],
  duration_seconds: 20,
} as unknown as Profile;

function conflict(profile: Profile = fixed, workerCount: number | null = 2): CapacityConflict {
  return { profile, achievable: 800, requested: 1200, workerCount };
}

type Handlers = {
  onReduce: (p: Profile) => void;
  onForce: (p: Profile) => void;
  onRetry: (p: Profile) => void;
  onCancel: () => void;
};

function setup(
  c: CapacityConflict | null,
  over: Partial<Handlers> & { pending?: boolean; restoreFocusTo?: () => HTMLElement | null } = {},
) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const h = {
    onReduce: vi.fn(),
    onForce: vi.fn(),
    onRetry: vi.fn(),
    onCancel: vi.fn(),
    ...over,
  };
  const ui = (cc: CapacityConflict | null) => (
    <QueryClientProvider client={qc}>
      <CapacityConflictDialog
        conflict={cc}
        pending={over.pending ?? false}
        onReduce={h.onReduce}
        onForce={h.onForce}
        onRetry={h.onRetry}
        onCancel={h.onCancel}
        restoreFocusTo={over.restoreFocusTo}
      />
    </QueryClientProvider>
  );
  const r = render(ui(c));
  return { qc, h, ...r };
}

// `<` 순서: "W-z" < "w-a" (localeCompare면 반대) — 서버 바이트 순서와 같아야 한다.
const std = () => [
  w({ worker_id: "w-a", hostname: "PC-B" }),
  w({ worker_id: "W-z", hostname: "PC-A", label: "3층 회의실" }),
  w({ worker_id: "w-c", hostname: "PC-C", busy: true }),
  w({ worker_id: "w-d", hostname: "PC-D", drained: true }),
];

const card = (title: string) => {
  const b = screen.getByText(title).closest("button");
  if (!b) throw new Error(`no card ${title}`);
  return b;
};
const input = (name: string) => screen.findByRole("spinbutton", { name: `${name} 용량 (VU)` });
const raiseBtn = () => screen.getByRole("button", { name: "용량 바꾸고 다시 실행" });

beforeEach(() => {
  fetchMock.mockReset();
  workers = std();
  listStatus = 200;
  patchStatus = {};
  patchGate = null;
  installFetch();
  vi.stubGlobal("fetch", fetchMock);
});
afterEach(() => vi.unstubAllGlobals());

describe("CapacityConflictDialog 문구", () => {
  it("고정 VU", async () => {
    setup(conflict());
    const d = screen.getByRole("dialog", { name: "풀 용량 부족" });
    expect(
      within(d).getByText("요청한 1,200 VU가 부하기 2대의 용량 합계 800 VU보다 많습니다."),
    ).toBeInTheDocument();
    expect(within(d).getByText(/기본 1000 VU/)).toBeInTheDocument();
    const reduce = card("800 VU로 줄여 진행");
    expect(reduce).toHaveTextContent("권장");
    // 제목과 「권장」이 글자로 붙지 않는다(브라우저의 접근 가능한 이름은 이 글자에서 나온다).
    expect(reduce.textContent).toContain("800 VU로 줄여 진행 권장");
    expect(screen.getByRole("button", { name: /^800 VU로 줄여 진행 권장 / })).toBe(reduce);
    expect(card("1,200 VU 그대로 실행")).toBeInTheDocument();
    expect(d.textContent ?? "").not.toContain("강행");
    await input("PC-B");
  });

  it("도착률", async () => {
    setup(conflict(open));
    const d = screen.getByRole("dialog");
    expect(
      within(d).getByText("동시 요청 수 1,200개가 부하기 2대의 용량 합계 800 VU보다 많습니다."),
    ).toBeInTheDocument();
    expect(card("동시 요청 800개로 줄여 진행")).toBeVisible();
    expect(card("동시 요청 1,200개 그대로 실행")).toBeVisible();
    await input("PC-B");
  });

  it("곡선", async () => {
    setup(conflict(curve));
    const d = screen.getByRole("dialog");
    expect(
      within(d).getByText("곡선 최고점 1,200 VU가 부하기 2대의 용량 합계 800 VU보다 많습니다."),
    ).toBeInTheDocument();
    expect(card("최고점 800 VU로 줄여 진행")).toBeVisible();
    expect(card("최고점 1,200 VU 곡선 그대로 실행")).toBeVisible();
    await input("PC-B");
  });

  it("workerCount null이면 「부하기 n대의」 생략", async () => {
    setup(conflict(fixed, null));
    expect(
      screen.getByText("요청한 1,200 VU가 용량 합계 800 VU보다 많습니다."),
    ).toBeInTheDocument();
    await input("PC-B");
  });

  it("[target] 속성 요소 없음", async () => {
    setup(conflict());
    await input("PC-B");
    expect(document.querySelector("[target]")).toBeNull();
  });
});

describe("CapacityConflictDialog 카드·취소", () => {
  it("줄여 진행 → onReduce(줄인 프로필)", async () => {
    const user = userEvent.setup();
    const { h } = setup(conflict(curve));
    await input("PC-B");
    await user.click(card("최고점 800 VU로 줄여 진행"));
    expect(h.onReduce).toHaveBeenCalledTimes(1);
    expect(h.onReduce).toHaveBeenCalledWith(reduceProfileToCapacity(curve, 800, 1200));
    expect(h.onForce).not.toHaveBeenCalled();
  });

  it("그대로 실행 → onForce(원 프로필)", async () => {
    const user = userEvent.setup();
    const { h } = setup(conflict());
    await input("PC-B");
    await user.click(card("1,200 VU 그대로 실행"));
    expect(h.onForce).toHaveBeenCalledWith(fixed);
    expect(h.onReduce).not.toHaveBeenCalled();
  });

  it("취소·Esc → onCancel", async () => {
    const user = userEvent.setup();
    const { h } = setup(conflict());
    await input("PC-B");
    await user.click(screen.getByRole("button", { name: "취소" }));
    expect(h.onCancel).toHaveBeenCalledTimes(1);
    await user.keyboard("{Escape}");
    expect(h.onCancel).toHaveBeenCalledTimes(2);
  });

  it("pending → 카드·버튼 막힘, Esc 무시", async () => {
    const user = userEvent.setup();
    const { h } = setup(conflict(), { pending: true });
    await input("PC-B");
    expect(card("800 VU로 줄여 진행")).toBeDisabled();
    expect(card("1,200 VU 그대로 실행")).toBeDisabled();
    expect(raiseBtn()).toBeDisabled();
    await user.keyboard("{Escape}");
    expect(h.onCancel).not.toHaveBeenCalled();
  });

  it("conflict null → 그리지 않고 요청 0회", () => {
    setup(null);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(fetchMock).not.toHaveBeenCalled();
  });
});

describe("CapacityConflictDialog 용량 표", () => {
  it("행 순서·이름·값·합계, busy·drained 제외", async () => {
    setup(conflict());
    const a = await input("PC-A · 3층 회의실");
    const b = await input("PC-B");
    expect(a).toHaveValue(400);
    expect(b).toHaveValue(400);
    expect(screen.queryByRole("spinbutton", { name: /PC-C|PC-D/ })).toBeNull();
    const all = screen.getAllByRole("spinbutton");
    expect(all[0]).toBe(a);
    expect(all[1]).toBe(b);
    expect(screen.getByText("바꾼 뒤 합계 800 VU")).toBeInTheDocument();
    expect(raiseBtn()).toBeDisabled();
  });

  it("capacity_vus 0 → 처음 값 1, override 우선", async () => {
    workers = [
      w({ worker_id: "w-a", hostname: "PC-A", capacity_vus: 0 }),
      w({ worker_id: "w-b", hostname: "PC-B", capacity_override: 250 }),
    ];
    setup(conflict());
    expect(await input("PC-A")).toHaveValue(1);
    expect(await input("PC-B")).toHaveValue(250);
  });

  it("같은 호스트 이름이면 worker_id를 붙인다", async () => {
    workers = [
      w({ worker_id: "w-1", hostname: "PC" }),
      w({ worker_id: "w-2", hostname: "PC", label: "메모" }),
    ];
    setup(conflict());
    expect(await input("PC (w-1)")).toBeInTheDocument();
    expect(await input("PC · 메모 (w-2)")).toBeInTheDocument();
  });

  it("긴 id·라벨은 이름 칸에서 줄바꿈, 용량 칸은 줄어들지 않는다", async () => {
    // jsdom은 레이아웃이 없어 클래스 가드일 뿐 — 가로 넘침은 라이브(1440·360px) 실측이 권위.
    const longId = `lv-long-${"a".repeat(92)}`;
    const longLabel = "L".repeat(100);
    workers = [
      w({ worker_id: longId, hostname: "PC", label: longLabel }),
      w({ worker_id: "w-2", hostname: "PC" }),
    ];
    setup(conflict());
    const [first] = await screen.findAllByRole("spinbutton");
    const tr = first.closest("tr");
    if (!tr) throw new Error("no row");
    const [nameTd, capTd] = Array.from(tr.querySelectorAll("td"));
    expect(nameTd.textContent).toContain(longId);
    expect(nameTd.textContent).toContain(longLabel);
    expect(nameTd).toHaveClass("[overflow-wrap:anywhere]");
    expect(capTd).toHaveClass("whitespace-nowrap");
  });

  it("칸 검사", async () => {
    const user = userEvent.setup();
    setup(conflict());
    const a = await input("PC-A · 3층 회의실");
    for (const bad of ["0", "1000001", "1.5"]) {
      await user.clear(a);
      await user.type(a, bad);
      expect(screen.getByText("1 이상 1,000,000 이하의 정수")).toBeInTheDocument();
      expect(screen.getByText("바꾼 뒤 합계 —")).toBeInTheDocument();
      expect(raiseBtn()).toBeDisabled();
    }
    await user.clear(a);
    expect(screen.getByText("1 이상 1,000,000 이하의 정수")).toBeInTheDocument();
    expect(raiseBtn()).toBeDisabled();
    // 오류 문구는 칸과 연결된다(aria-invalid + aria-describedby).
    const msg = screen.getByText("1 이상 1,000,000 이하의 정수");
    expect(a).toHaveAttribute("aria-invalid", "true");
    expect(msg.id).not.toBe("");
    expect(a).toHaveAttribute("aria-describedby", msg.id);
    await user.type(a, "1");
    expect(screen.queryByText("1 이상 1,000,000 이하의 정수")).toBeNull();
    expect(a).not.toHaveAttribute("aria-invalid");
    expect(a).not.toHaveAttribute("aria-describedby");
    expect(raiseBtn()).toBeEnabled();
    await user.clear(a);
    await user.type(a, "1000000");
    expect(screen.queryByText("1 이상 1,000,000 이하의 정수")).toBeNull();
    expect(raiseBtn()).toBeEnabled();
  });

  it("재조회에도 입력 유지, 행 빠짐·생김", async () => {
    const user = userEvent.setup();
    const { qc } = setup(conflict());
    const b = await input("PC-B");
    await user.clear(b);
    await user.type(b, "800");
    workers = [
      w({ worker_id: "w-a", hostname: "PC-B" }),
      w({ worker_id: "W-z", hostname: "PC-A", label: "3층 회의실", busy: true }),
      w({ worker_id: "w-e", hostname: "PC-E" }),
    ];
    await act(async () => {
      await qc.refetchQueries({ queryKey: queryKeys.poolWorkers() });
    });
    await waitFor(() => expect(screen.queryByRole("spinbutton", { name: /PC-A/ })).toBeNull());
    expect(await input("PC-E")).toHaveValue(400);
    expect(screen.getByRole("spinbutton", { name: "PC-B 용량 (VU)" })).toHaveValue(800);
  });

  it("재조회 실패해도 표 그대로", async () => {
    const { qc } = setup(conflict());
    await input("PC-B");
    listStatus = 500;
    await act(async () => {
      await qc.refetchQueries({ queryKey: queryKeys.poolWorkers() });
    });
    expect(screen.getByRole("spinbutton", { name: "PC-B 용량 (VU)" })).toBeInTheDocument();
    expect(screen.queryByText(/불러오지 못했습니다/)).toBeNull();
  });

  it("첫 조회 실패 → listError", async () => {
    listStatus = 500;
    setup(conflict());
    expect(
      await screen.findByText(
        "부하기 목록을 불러오지 못했습니다. 「연결된 워커」 화면의 「용량 조정」으로도 바꿀 수 있습니다.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "용량 바꾸고 다시 실행" })).toBeNull();
  });

  it("유휴 0 → noIdle", async () => {
    workers = [w({ worker_id: "w-c", busy: true })];
    setup(conflict());
    expect(
      await screen.findByText("지금 용량을 바꿀 수 있는 유휴 부하기가 없습니다."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("table")).toBeNull();
    expect(screen.queryByRole("button", { name: "용량 바꾸고 다시 실행" })).toBeNull();
  });

  it("stable false → ephemeralHint", async () => {
    workers = [w({ worker_id: "w-a", hostname: "PC-A", stable: false })];
    setup(conflict());
    await input("PC-A");
    expect(screen.getByText(/안정 id가 없어/)).toBeInTheDocument();
  });
});

describe("CapacityConflictDialog 용량 바꾸고 다시 실행", () => {
  it("바뀐 칸만 PATCH → onRetry", async () => {
    const user = userEvent.setup();
    const { h } = setup(conflict());
    await input("PC-A · 3층 회의실");
    const b = await input("PC-B");
    await user.clear(b);
    await user.type(b, "800");
    expect(screen.getByText("바꾼 뒤 합계 1,200 VU")).toBeInTheDocument();
    await user.click(raiseBtn());
    await waitFor(() => expect(h.onRetry).toHaveBeenCalledTimes(1));
    expect(h.onRetry).toHaveBeenCalledWith(fixed);
    const patches = fetchMock.mock.calls.filter((c) => (c[1] as RequestInit)?.method === "PATCH");
    expect(patches).toHaveLength(1);
    expect(patches[0][0]).toBe("/api/pool/workers/w-a");
    expect(JSON.parse(String((patches[0][1] as RequestInit).body))).toEqual({
      capacity_override: 800,
    });
  });

  it("PATCH 진행 중엔 카드·버튼 막힘, Esc 무시", async () => {
    const user = userEvent.setup();
    let release: () => void = () => {};
    patchGate = new Promise<void>((r) => {
      release = r;
    });
    const { h } = setup(conflict());
    const b = await input("PC-B");
    await user.clear(b);
    await user.type(b, "800");
    await user.click(raiseBtn());
    await waitFor(() => expect(card("800 VU로 줄여 진행")).toBeDisabled());
    expect(card("1,200 VU 그대로 실행")).toBeDisabled();
    expect(raiseBtn()).toBeDisabled();
    await user.keyboard("{Escape}");
    expect(h.onCancel).not.toHaveBeenCalled();
    release();
    await waitFor(() => expect(h.onRetry).toHaveBeenCalledTimes(1));
  });

  it("일부 실패: 순서 a→b, onRetry 없음, 오류 문구, 성공한 칸은 바뀐 칸에서 빠짐", async () => {
    const user = userEvent.setup();
    patchStatus = { "w-a": 500 };
    const { h, qc } = setup(conflict());
    const a = await input("PC-A · 3층 회의실");
    const b = await input("PC-B");
    await user.clear(a);
    await user.type(a, "500");
    await user.clear(b);
    await user.type(b, "800");
    await user.click(raiseBtn());
    expect(await screen.findByText(/작업 실패: /)).toBeInTheDocument();
    const patches = fetchMock.mock.calls.filter((c) => (c[1] as RequestInit)?.method === "PATCH");
    expect(patches.map((c) => c[0])).toEqual(["/api/pool/workers/W-z", "/api/pool/workers/w-a"]);
    expect(h.onRetry).not.toHaveBeenCalled();
    await act(async () => {
      await qc.refetchQueries({ queryKey: queryKeys.poolWorkers() });
    });
    // W-z 서버값 = 500 → 더는 바뀐 칸 아님. w-a(PC-B)만 남아 다시 누르면 PATCH 1회 더.
    patchStatus = {};
    fetchMock.mockClear();
    await user.click(raiseBtn());
    await waitFor(() => expect(h.onRetry).toHaveBeenCalledTimes(1));
    const again = fetchMock.mock.calls.filter((c) => (c[1] as RequestInit)?.method === "PATCH");
    expect(again.map((c) => c[0])).toEqual(["/api/pool/workers/w-a"]);
  });

  it("첫 PATCH가 실패하면 거기서 멈춘다(PATCH 1회, W-z)", async () => {
    const user = userEvent.setup();
    patchStatus = { "W-z": 500 };
    const { h } = setup(conflict());
    const a = await input("PC-A · 3층 회의실");
    const b = await input("PC-B");
    await user.clear(a);
    await user.type(a, "500");
    await user.clear(b);
    await user.type(b, "800");
    await user.click(raiseBtn());
    expect(await screen.findByText(/작업 실패: /)).toBeInTheDocument();
    const patches = fetchMock.mock.calls.filter((c) => (c[1] as RequestInit)?.method === "PATCH");
    expect(patches.map((c) => c[0])).toEqual(["/api/pool/workers/W-z"]);
    expect(h.onRetry).not.toHaveBeenCalled();
  });

  it("손대지 않은 칸은 재조회로 서버 값이 바뀌어도 처음 값 유지(한 번만 채움)", async () => {
    const { qc } = setup(conflict());
    const a = await input("PC-A · 3층 회의실");
    expect(a).toHaveValue(400);
    workers = workers.map((x) => (x.worker_id === "W-z" ? { ...x, capacity_override: 600 } : x));
    await act(async () => {
      await qc.refetchQueries({ queryKey: queryKeys.poolWorkers() });
    });
    expect(screen.getByRole("spinbutton", { name: "PC-A · 3층 회의실 용량 (VU)" })).toHaveValue(
      400,
    );
  });
});
