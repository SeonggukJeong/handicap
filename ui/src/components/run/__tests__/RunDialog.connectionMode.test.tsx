import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { RunDialog } from "../RunDialog";
import type { JenniferConnection } from "../../../api/jennifer";
import type { PoolWorkerSummary } from "../../../api/pool";
import { normalizeProfile, type RunPrefill } from "../../../api/runPrefill";
import { ko } from "../../../i18n/ko";
import type { Scenario } from "../../../scenario/model";
import { parseScenarioDoc } from "../../../scenario/yamlDoc";

vi.mock("../VuSizingHelper", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../VuSizingHelper")>()),
  VuSizingHelper: () => null,
}));
vi.mock("../SlotSizingHelper", () => ({ SlotSizingHelper: () => null }));
vi.mock("../WorkerSizingHelper", () => ({ WorkerSizingHelper: () => null }));

const REUSE = ko.connectionMode.reuse.title;
const FRESH = ko.connectionMode.perIteration.title;

const fetchMock = vi.fn();
let poolWorkers: PoolWorkerSummary[] | null = null;

const RUN = {
  id: "R1",
  scenario_id: "S1",
  scenario_yaml: "version: 1\nname: t\nsteps: []\n",
  status: "pending",
  profile: { vus: 2, ramp_up_seconds: 0, duration_seconds: 5 },
  env: {},
  started_at: null,
  ended_at: null,
  created_at: 1,
};

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });
}

beforeEach(() => {
  window.localStorage.clear();
  poolWorkers = null;
  fetchMock.mockReset();
  vi.stubGlobal("fetch", fetchMock);
  fetchMock.mockImplementation(async (url: string, init?: RequestInit) => {
    const u = String(url);
    if (u.endsWith("/api/runs") && init?.method === "POST") return jsonResponse(RUN);
    if (u.endsWith("/api/datasets")) return jsonResponse({ datasets: [] });
    if (u.endsWith("/api/scenarios/S1/presets")) return jsonResponse({ presets: [] });
    if (u.endsWith("/api/pool/workers") && poolWorkers) {
      return jsonResponse({
        pool_mode: true,
        workers: poolWorkers,
        heartbeat_interval_seconds: 5,
        stale_timeout_seconds: 15,
      });
    }
    return jsonResponse({}, 404);
  });
});

function step(n: number): string {
  return `  - { id: "01HX000000000000000000000${n}", name: s${n}, type: http, request: { method: GET, url: "http://h/x" }, assert: [] }`;
}

function parse(yaml: string): Scenario {
  const r = parseScenarioDoc(yaml);
  if (!("model" in r)) throw new Error(`parse failed: ${r.error}`);
  return r.model;
}

function model(withSetup: boolean): Scenario {
  const setup = withSetup ? `setup:\n  steps:\n${step(1)}\n` : "";
  return parse(`version: 1\nname: t\n${setup}steps:\n${step(2)}\n`);
}

const CLOSING = parse(
  `version: 1\nname: t\nsteps:\n  - { id: "01HX0000000000000000000003", name: "주문 생성", type: http, request: { method: GET, url: "http://h/x", headers: { Connection: close } }, assert: [] }\n`,
);

const CONN: JenniferConnection = {
  registered: true,
  id: 1,
  name: "Jennifer",
  base_url: "http://10.0.0.10:7900",
  node_cores: 8,
  poll_seconds: 5,
  baselines: {},
};

function renderDialog(
  opts: {
    initial?: RunPrefill;
    withSetup?: boolean;
    scenario?: Scenario;
    jennifer?: JenniferConnection;
  } = {},
) {
  const onCreated = vi.fn();
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const view = render(
    <QueryClientProvider client={qc}>
      <RunDialog
        scenarioId="S1"
        hasLoop={false}
        scenario={opts.scenario ?? model(opts.withSetup ?? false)}
        initial={opts.initial}
        jenniferConnection={opts.jennifer}
        onCreated={onCreated}
        onCancel={vi.fn()}
      />
    </QueryClientProvider>,
  );
  return { ...view, onCreated };
}

type User = ReturnType<typeof userEvent.setup>;

const radio = (name: string) => screen.getByRole("radio", { name });
const runButton = () => screen.getByRole("button", { name: "실행하기" });
const toMode = (user: User, name: "간단" | "상세") => user.click(radio(name));

async function setNum(user: User, el: HTMLElement, value: string) {
  await user.clear(el);
  await user.type(el, value);
}

const targetInput = () => screen.getByRole("spinbutton", { name: ko.loadModel.targetRps });
const durationInput = () => screen.getByLabelText("실행 시간(초)");

async function toOpenFresh(user: User, target: string, seconds: string) {
  await user.click(screen.getByRole("radio", { name: /도착률/ }));
  await setNum(user, targetInput(), target);
  await setNum(user, durationInput(), seconds);
  await user.click(radio(FRESH));
}

describe("RunDialog — 연결 방식 절", () => {
  it("새로 연 창은 간단 모드이고 절이 있으며 이어 쓰기를 고른다", () => {
    renderDialog();
    expect(radio("간단")).toBeChecked();
    expect(screen.getByText(ko.connectionMode.title)).toBeInTheDocument();
    expect(radio(REUSE)).toBeChecked();
    expect(radio(FRESH)).not.toBeChecked();
  });

  it("Connection: close 스텝이 있으면 이름을 알리고 실행은 막지 않는다", () => {
    renderDialog({ scenario: CLOSING });
    expect(screen.getByText(ko.connectionMode.closeHeader)).toBeInTheDocument();
    expect(screen.getByText(ko.connectionMode.closeStepsLabel).parentElement).toHaveTextContent(
      "주문 생성",
    );
    expect(runButton()).toBeEnabled();
  });

  it("둘째를 고르고 실행하면 per_iteration을 보낸다", async () => {
    const user = userEvent.setup();
    const { onCreated } = renderDialog();
    await user.click(radio(FRESH));
    await user.click(runButton());
    await waitFor(() => expect(onCreated).toHaveBeenCalled());
    const call = fetchMock.mock.calls.find(
      ([u, i]) =>
        String(u).endsWith("/api/runs") && (i as RequestInit | undefined)?.method === "POST",
    );
    const sent = JSON.parse((call![1] as RequestInit).body as string).profile;
    expect(sent.connection_mode).toBe("per_iteration");
  });

  it("상세에 다녀와도 고른 값이 남는다", async () => {
    const user = userEvent.setup();
    renderDialog();
    await user.click(radio(FRESH));
    await toMode(user, "상세");
    expect(radio(FRESH)).toBeChecked();
    await toMode(user, "간단");
    expect(radio(FRESH)).toBeChecked();
  });

  it("둘째를 골라도 「상세 설정」 개수는 그대로다", async () => {
    const user = userEvent.setup();
    renderDialog();
    expect(screen.getByText(ko.runDialog.appliedDetail(0))).toBeInTheDocument();
    await user.click(radio(FRESH));
    expect(screen.getByText(ko.runDialog.appliedDetail(0))).toBeInTheDocument();
  });

  it("방식만 다른 다시 실행은 간단 모드로 열리고 둘째를 고른다", () => {
    renderDialog({
      initial: {
        profile: normalizeProfile({
          vus: 2,
          ramp_up_seconds: 0,
          duration_seconds: 5,
          loop_breakdown_cap: 256,
          http_timeout_seconds: 30,
          connect_timeout_seconds: 10,
          latency_basis: "body",
          connection_mode: "per_iteration",
        }),
        env: {},
      },
    });
    expect(radio("간단")).toBeChecked();
    expect(radio(FRESH)).toBeChecked();
  });
});

/** 절 번호 배지의 글자를 화면 순서로. */
function sectionNumbers(container: HTMLElement): number[] {
  return Array.from(container.querySelectorAll('legend span.rounded-full[aria-hidden="true"]')).map(
    (el) => Number(el.textContent),
  );
}

describe("RunDialog — 절 번호", () => {
  it.each<["간단" | "상세", boolean, boolean, number]>([
    ["간단", false, false, 3],
    ["간단", false, true, 3],
    ["간단", true, false, 4],
    ["간단", true, true, 4],
    ["상세", false, false, 7],
    ["상세", false, true, 8],
    ["상세", true, false, 8],
    ["상세", true, true, 9],
  ])("%s · 준비 스텝 %s · Jennifer %s", async (mode, withSetup, withJennifer, count) => {
    const user = userEvent.setup();
    const { container } = renderDialog({
      withSetup,
      jennifer: withJennifer ? CONN : undefined,
    });
    await toMode(user, mode);
    expect(sectionNumbers(container)).toEqual(Array.from({ length: count }, (_, i) => i + 1));
  });
});

const idleWorker = (n: number): PoolWorkerSummary => ({
  worker_id: `w${n}`,
  hostname: `host-${n}`,
  capacity_vus: 1000,
  busy: false,
  run_id: null,
  last_seen_secs_ago: 0,
  drained: false,
  capacity_override: null,
  label: null,
  stable: true,
});

describe("RunDialog — 포트 경고", () => {
  const warning = () => screen.queryByText(ko.connectionMode.portWarnTitle);

  it("부하 PC 1대 기준으로 알리고 실행은 막지 않는다", async () => {
    const user = userEvent.setup();
    renderDialog();
    await toOpenFresh(user, "100", "600");
    expect(warning()?.parentElement).toHaveTextContent("부하 PC 1대 기준");
    expect(warning()?.parentElement).toHaveTextContent("최대 24,000개");
    expect(runButton()).toBeEnabled();

    await toMode(user, "상세");
    await user.click(screen.getByRole("button", { name: /부하 생성기 워커 수/ }));
    await setNum(user, screen.getByRole("spinbutton", { name: ko.loadModel.workerCount }), "4");
    expect(warning()?.parentElement).toHaveTextContent("부하 PC 1대 기준");
    expect(warning()?.parentElement).toHaveTextContent("최대 24,000개");
    expect(runButton()).toBeEnabled();
  });

  it("풀 모드는 놀고 있는 부하 PC 수로 나눈다", async () => {
    const user = userEvent.setup();
    // 실행 중인 PC는 이 창의 나누는 수에 들지 않는다.
    poolWorkers = [1, 2, 3, 4, 5, 6, 7, 8]
      .map(idleWorker)
      .concat({ ...idleWorker(9), busy: true, run_id: "R0" });
    renderDialog();
    await screen.findByText(/유휴 워커 8대/);
    await toOpenFresh(user, "100", "3600");
    expect(warning()).toBeNull();

    await setNum(user, targetInput(), "1000");
    expect(warning()?.parentElement).toHaveTextContent("부하 PC 8대 기준");
    expect(warning()?.parentElement).toHaveTextContent("최대 30,000개");
  });
});
