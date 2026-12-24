import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { RunDialog } from "../RunDialog";
import { ko } from "../../../i18n/ko";
import { ProfileSchema, type DataBinding, type RequestMix } from "../../../api/schemas";
import { normalizeProfile } from "../../../api/runPrefill";
import type { RunPrefill } from "../../../api/runPrefill";
import { mixProfile } from "../../../api/__tests__/requestMixFixtures";
import { parseScenarioDoc } from "../../../scenario/yamlDoc";
import type { Scenario } from "../../../scenario/model";

vi.mock("../VuSizingHelper", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../VuSizingHelper")>()),
  VuSizingHelper: () => null,
}));
vi.mock("../SlotSizingHelper", () => ({ SlotSizingHelper: () => null }));
vi.mock("../WorkerSizingHelper", () => ({
  WorkerSizingHelper: () => <div data-testid="worker-sizing-helper" />,
}));
vi.mock("../../../api/hooks", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../../api/hooks")>();
  return { ...actual, usePoolWorkers: () => ({ data: undefined }) };
});

const T = ko.mixRun;

const LIST = "01HX0000000000000000000A01";
const ODDS = "01HX0000000000000000000A02";
const BUY = "01HX0000000000000000000A03";
const MINE = "01HX0000000000000000000A04";
const MIX = "01HX0000000000000000000A05";

const step = (id: string, name: string, method: string, url: string, extra = "") =>
  `          - id: ${id}\n            name: ${name}\n            type: http\n${extra}` +
  `            request:\n              method: ${method}\n              url: "${url}"\n`;

function parse(yaml: string): Scenario {
  const r = parseScenarioDoc(yaml);
  if (!("model" in r)) throw new Error(`fixture must parse: ${r.error}`);
  return r.model;
}

const THINK = "            think_time: { min_ms: 100, max_ms: 200 }\n";
const HEAD = `version: 1\nname: 경마\nvariables:\n  base: "http://x"\nsteps:\n  - id: ${MIX}\n    name: 흐름 나누기\n    type: mix\n    flows:\n`;
/** 흐름 둘, 요청 넷. `userDefault` = 변수 `user`에 시나리오 기본값이 있다. */
const race = ({ think = false, list = "/races?u={{user}}", userDefault = false } = {}) =>
  parse(
    (userDefault ? HEAD.replace("variables:\n", 'variables:\n  user: "guest"\n') : HEAD) +
      `      - name: 목록 보기\n        steps:\n${step(LIST, "경주 목록", "GET", `{{base}}${list}`, think ? THINK : "")}` +
      `      - name: 구매\n        steps:\n${step(ODDS, "배당률 조회", "GET", "{{base}}/odds")}` +
      `${step(BUY, "구매하기", "POST", "{{base}}/bets")}${step(MINE, "구매 내역", "GET", "{{base}}/bets/mine")}`,
  );
const RACE = race();
const ONE_FLOW = parse(
  `version: 1\nname: 하나\nsteps:\n  - id: ${LIST}\n    name: 경주 목록\n    type: http\n    request:\n      method: GET\n      url: "http://x/races"\n`,
);

const ROWS = [
  { steps: [{ id: LIST, url: "GET {{base}}/races?u={{user}}" }] },
  { steps: [{ id: ODDS, url: "GET {{base}}/odds" }] },
  { steps: [{ id: BUY, url: "POST {{base}}/bets" }] },
  { steps: [{ id: MINE, url: "GET {{base}}/bets/mine" }] },
];
const SAVED: RequestMix = {
  entry: "rate",
  rows: ROWS,
  points: [
    { name: "발매 시작", at_seconds: 0, values: [40, 20, 20, 20] },
    { name: "마감", at_seconds: 60, values: [40, 100.5, 100.5, 100.5] },
  ],
  repeat: 2,
};
const FIXED = {
  vus: 0,
  duration_seconds: 10,
  target_rps: 7,
  max_in_flight: 20,
  connect_timeout_seconds: 10,
  latency_basis: "body",
};

const PRESETS: Record<string, { name: string; profile: object }> = {
  M: { name: "요청별 하나", profile: mixProfile(SAVED) },
  F: { name: "고정 하나", profile: FIXED },
  B: {
    name: "바인딩 하나",
    profile: {
      ...FIXED,
      data_bindings: [
        {
          dataset_id: "D2",
          policy: "unique",
          mappings: [{ kind: "column", var: "user", column: "item" }],
        },
      ],
    },
  },
};
const preset = (id: string) => ({
  id,
  scenario_id: "S1",
  ...PRESETS[id],
  env: {},
  created_at: 1,
  updated_at: 1,
});

const USERS = {
  id: "D1",
  name: "계정",
  columns: ["user"],
  row_count: 100,
  byte_size: 1,
  created_at: 1,
};
const ITEMS = { ...USERS, id: "D2", name: "상품", columns: ["item"] };

const fetchMock = vi.fn();
const json = (body: unknown, status = 200) =>
  Promise.resolve(
    new Response(JSON.stringify(body), {
      status,
      headers: { "content-type": "application/json" },
    }),
  );
const RUN = {
  id: "R9",
  scenario_id: "S1",
  scenario_yaml: "",
  status: "pending",
  profile: FIXED,
  env: {},
  started_at: null,
  ended_at: null,
  created_at: 1,
};

/** 적은 대로 나간다고 답하는 서버. */
function previewOf(mix: RequestMix) {
  const rates = mix.points.map((p) => {
    if (mix.entry === "rate") return p.values;
    const sum = p.values.reduce((a, b) => a + b, 0);
    return p.values.map((v) => ((p.total_rps ?? 0) * v) / sum);
  });
  return {
    flows: [],
    needs_start_row: false,
    steps: [],
    plan: {
      points: mix.points.map((p, i) => ({
        name: "",
        at_seconds: p.at_seconds,
        targets: rates[i],
        actual: rates[i],
        starts: [rates[i][0], rates[i][1]],
      })),
      peak_starts: 1,
      total_seconds: 1,
      expected_requests: rates[0].map(() => 1000),
    },
  };
}

let previewReply: (mix: RequestMix) => Promise<Response>;
let runReplies: (() => Promise<Response>)[];

beforeEach(() => {
  previewReply = (mix) => json(previewOf(mix));
  runReplies = [];
  Element.prototype.scrollIntoView = vi.fn();
  fetchMock.mockReset();
  fetchMock.mockImplementation((input: string, init?: RequestInit) => {
    const url = String(input);
    const method = init?.method ?? "GET";
    if (url.endsWith("/request-mix/preview")) {
      return previewReply(JSON.parse(init!.body as string).request_mix);
    }
    if (url.endsWith("/api/scenarios/S1/presets") && method === "GET")
      return json({
        presets: Object.entries(PRESETS).map(([id, p]) => ({
          id,
          name: p.name,
          vus: 0,
          duration_seconds: 0,
          created_at: 1,
          updated_at: 1,
        })),
      });
    const one = url.match(/\/api\/presets\/([MFB])$/);
    if (one) {
      if (method === "GET") return json(preset(one[1]));
      return json({ ...preset(one[1]), ...JSON.parse(init!.body as string) });
    }
    if (url.endsWith("/api/scenarios/S1/runs")) return json({ runs: [] });
    if (url.endsWith("/api/datasets")) return json({ datasets: [USERS, ITEMS] });
    if (url.endsWith("/api/datasets/D1")) return json({ ...USERS, sample: [{ user: "a" }] });
    if (url.endsWith("/api/datasets/D2")) return json({ ...ITEMS, sample: [{ item: "a" }] });
    if (url.includes("/api/runs") && method === "POST")
      return (runReplies.shift() ?? (() => json(RUN, 201)))();
    return json({}, 404);
  });
  vi.stubGlobal("fetch", fetchMock);
});

const renderDialog = (scenario: Scenario | null = RACE, initial?: RunPrefill) =>
  openDialog(scenario, initial).user;

/** `refetched` = 창이 열린 채로 시나리오를 다시 받았다. */
function openDialog(scenario: Scenario | null, initial?: RunPrefill) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const ui = (s: Scenario | null) => (
    <QueryClientProvider client={qc}>
      <RunDialog
        scenarioId="S1"
        hasLoop={false}
        scenario={s}
        initial={initial}
        onCreated={vi.fn()}
        onCancel={vi.fn()}
      />
    </QueryClientProvider>
  );
  const { rerender } = render(ui(scenario));
  return { user: userEvent.setup(), refetched: (s: Scenario) => rerender(ui(s)) };
}

const prefill = (mix: unknown = SAVED, extra: object = {}): RunPrefill => ({
  // 새 run의 기본값과 같은 칸 — 「상세 설정 N개」가 목표만 세게
  profile: normalizeProfile(
    ProfileSchema.parse({
      connect_timeout_seconds: 10,
      latency_basis: "body",
      ...mixProfile(mix),
      ...extra,
    }),
  ),
  env: {},
});

const callsTo = (end: string, method = "POST") =>
  fetchMock.mock.calls.filter(
    ([u, i]) =>
      String(u).endsWith(end) && ((i as RequestInit | undefined)?.method ?? "GET") === method,
  );
const bodyOf = (call: unknown[]) => JSON.parse((call[1] as RequestInit).body as string);
const previews = () => callsTo("/request-mix/preview").map((c) => bodyOf(c).request_mix);
const mixGroup = () => screen.getByRole("radiogroup", { name: "프로파일" });
const pick = (name: string) => screen.getByRole("radio", { name });
const runButton = () => screen.getByRole("button", { name: ko.runDialog.run });
const saveButton = () => screen.getByRole("button", { name: "프리셋으로 저장" });
const mainText = () => document.body.textContent ?? "";

type User = ReturnType<typeof userEvent.setup>;

/** 「상세」 → 도착률 → 「요청별」. */
async function chooseMix(user: User) {
  await user.click(pick("상세"));
  await user.click(pick("도착률 (iter/s)"));
  await user.click(pick("요청별"));
}

async function submit(user: User): Promise<{ profile: Record<string, unknown> }> {
  const before = callsTo("/api/runs").length;
  await waitFor(() => expect(runButton()).toBeEnabled());
  await user.click(runButton());
  await waitFor(() => expect(callsTo("/api/runs")).toHaveLength(before + 1));
  return bodyOf(callsTo("/api/runs")[before]);
}

const loadPreset = async (user: User, id: string) =>
  user.selectOptions(await screen.findByLabelText("프리셋 불러오기"), id);

const COMMON = {
  loop_breakdown_cap: 0,
  http_timeout_seconds: 30,
  measure_phases: false,
  vus: 0,
  duration_seconds: 0,
  ramp_up_seconds: 0,
  max_in_flight: 200,
  connect_timeout_seconds: 10,
  latency_basis: "body",
  connection_mode: "reuse",
};
const INITIAL: RequestMix = {
  entry: "share",
  rows: ROWS,
  points: [{ name: "", at_seconds: 0, total_rps: 100, values: [25, 25, 25, 25] }],
  repeat: 1,
  length_seconds: 600,
};

describe("RunDialog — 요청별 목표를 적고 실행", () => {
  it("처음 값 그대로 눌러도 된다 — 본문이 정확히 같다", async () => {
    const user = renderDialog();
    await chooseMix(user);
    const { profile } = await submit(user);
    expect(profile).toEqual({ ...COMMON, request_mix: INITIAL });
  });

  it("값을 적고 실행", async () => {
    const user = renderDialog();
    await chooseMix(user);
    const total = screen.getByRole("textbox", { name: /^전체 RPS/ });
    await user.clear(total);
    await user.type(total, "400");
    const list = screen.getByRole("textbox", { name: /^경주 목록/ });
    await user.clear(list);
    await user.type(list, "5");
    const { profile } = await submit(user);
    expect(profile).toEqual({
      ...COMMON,
      request_mix: {
        ...INITIAL,
        points: [{ name: "", at_seconds: 0, total_rps: 400, values: [5, 25, 25, 25] }],
      },
    });
  });

  it("시각 칸을 떠나지 않고 눌러도 화면에 적은 것이 시각 순으로 나간다", async () => {
    const user = renderDialog(RACE, prefill());
    const first = screen.getByRole("textbox", { name: "1번째 시점 분" });
    await user.clear(first);
    await user.type(first, "5"); // 발매 시작 → 5분, 마감(1분) 뒤
    expect(first).toHaveFocus();
    fireEvent.click(runButton()); // 초점을 옮기지 않는 누름
    await waitFor(() => expect(callsTo("/api/runs")).toHaveLength(1));
    const sent = bodyOf(callsTo("/api/runs")[0]).profile.request_mix as RequestMix;
    expect(sent.points).toEqual([{ ...SAVED.points[1] }, { ...SAVED.points[0], at_seconds: 300 }]);
  });

  it("시나리오에 think가 있으면 체크박스와 apply_scenario_think_time", async () => {
    const user = renderDialog(race({ think: true }));
    await chooseMix(user);
    const box = screen.getByRole("checkbox", { name: ko.loadModel.applyScenarioThinkLabel });
    expect(box).not.toBeChecked();
    expect((await submit(user)).profile.apply_scenario_think_time).toBe(false);
    await user.click(box);
    expect((await submit(user)).profile.apply_scenario_think_time).toBe(true);
  });

  it("think가 없으면 키도 없다", async () => {
    const user = renderDialog();
    await chooseMix(user);
    expect("apply_scenario_think_time" in (await submit(user)).profile).toBe(false);
  });

  it("미리보기는 요청별을 고른 동안에만 부른다", async () => {
    const user = renderDialog(RACE, undefined);
    await user.click(pick("상세"));
    for (const name of ["곡선", "고정"]) await user.click(pick(name));
    await user.click(pick("도착률 (iter/s)"));
    for (const name of ["곡선", "계단", "고정"]) await user.click(pick(name));
    await new Promise((r) => setTimeout(r, 600));
    expect(previews()).toEqual([]);
    await user.click(pick("요청별"));
    await waitFor(() => expect(previews()).toHaveLength(1));
    const total = screen.getByRole("textbox", { name: /^전체 RPS/ });
    await user.clear(total);
    await user.type(total, "300");
    await user.click(pick("고정"));
    await new Promise((r) => setTimeout(r, 600));
    expect(previews()).toHaveLength(1);
  });

  it("시점이 시각 순이 아닌 동안에는 미리보기를 부르지 않는다", async () => {
    const user = renderDialog(RACE, prefill());
    await waitFor(() => expect(previews()).toHaveLength(1));
    const first = screen.getByRole("textbox", { name: "1번째 시점 분" });
    await user.clear(first);
    await user.type(first, "5");
    await new Promise((r) => setTimeout(r, 600));
    expect(previews()).toHaveLength(1);
    await user.tab(); // 분 → 초: 아직 같은 시점
    await user.tab();
    await waitFor(() => expect(previews()).toHaveLength(2));
    expect(previews()[1].points.map((p: { at_seconds: number }) => p.at_seconds)).toEqual([
      60, 300,
    ]);
  });

  it("오류가 있으면 실행·프리셋 저장·이름 변경이 막히고 이유가 보인다", async () => {
    const user = renderDialog();
    await user.click(pick("상세"));
    await loadPreset(user, "M");
    const cell = await screen.findByRole("textbox", { name: "구매하기 발매 시작" });
    await waitFor(() => expect(screen.getByRole("button", { name: "이름 변경" })).toBeEnabled());
    await waitFor(() => expect(previews()).toHaveLength(1));
    await user.clear(cell);
    await user.type(cell, "x");
    const reason = T.errorCell("발매 시작", "구매하기");
    const list = screen
      .getAllByRole("status")
      .find((s) => s.textContent?.includes(ko.runDialog.blockedReasonsIntro))!;
    expect(list).toHaveTextContent(reason);
    expect(mainText()).toContain("요청별 목표를 확인하세요");
    expect(mainText()).not.toContain(ko.runDialog.recommendedNotice);
    expect(runButton()).toBeDisabled();
    expect(saveButton()).toBeDisabled();
    expect(screen.getByRole("button", { name: "이름 변경" })).toBeDisabled();
    await new Promise((r) => setTimeout(r, 600));
    expect(previews()).toHaveLength(1);
    // 「간단」에서도 이유가 보이고 막혀 있다
    await user.click(pick("간단"));
    expect(mainText()).toContain(reason);
    expect(runButton()).toBeDisabled();
    // 다른 방식의 실행은 막지 않는다
    await user.click(pick("동시 사용자 (VU)"));
    expect(mainText()).not.toContain(reason);
    await user.type(screen.getByRole("spinbutton", { name: /^동시 사용자/ }), "3");
    await user.type(screen.getByRole("spinbutton", { name: /^실행 시간/ }), "5");
    expect(runButton()).toBeEnabled();
    expect(callsTo("/api/runs")).toEqual([]);
    expect(callsTo("/api/presets/M", "PUT")).toEqual([]);
  });

  it("상한 칸이 틀리면 실행이 막힌다", async () => {
    const user = renderDialog(RACE, prefill());
    const cap = screen.getByLabelText(ko.loadModel.maxInFlight);
    await user.clear(cap);
    expect(runButton()).toBeDisabled();
    await user.type(cap, "20");
    expect(runButton()).toBeEnabled();
  });

  it("미리보기가 실패(500)해도 실행할 수 있다", async () => {
    previewReply = () => json({ error: "x" }, 500);
    const user = renderDialog(RACE, prefill());
    await screen.findByText(new RegExp(T.unchecked));
    expect((await submit(user)).profile.request_mix).toEqual(SAVED);
  });

  it("「반복마다 새 연결」의 포트 경고는 지금 값의 미리보기로만 낸다", async () => {
    previewReply = (mix) => {
      const body = previewOf(mix);
      return json({ ...body, plan: { ...body.plan, peak_starts: 330, total_seconds: 600 } });
    };
    const user = renderDialog();
    await chooseMix(user);
    await user.click(pick(ko.connectionMode.perIteration.title));
    const warning = await screen.findByText(ko.connectionMode.portWarnTitle);
    expect(warning.parentElement).toHaveTextContent("최고 초당 330번");
    expect(warning.parentElement).toHaveTextContent("최대 79,200개");

    previewReply = () => new Promise<Response>(() => {}); // 새 답이 오지 않는 동안
    const total = screen.getByRole("textbox", { name: /^전체 RPS/ });
    await user.clear(total);
    await user.type(total, "400");
    expect(screen.queryByText(ko.connectionMode.portWarnTitle)).toBeNull();
  });

  it("워커 수를 펼쳐도 「워커 수 도우미」가 없다 — 곡선 칸에 값을 적어 둔 뒤에도", async () => {
    const user = renderDialog();
    await user.click(pick("상세"));
    await user.click(pick("도착률 (iter/s)"));
    await user.click(pick("곡선"));
    const target = screen.getByLabelText(ko.loadModelFields.stageTargetAria(0));
    await user.clear(target);
    await user.type(target, "50");
    await user.click(pick("요청별"));
    await user.click(screen.getByRole("button", { name: /부하 생성기 워커 수/ }));
    const workers = screen.getByLabelText(ko.loadModel.workerCount);
    expect(screen.queryByTestId("worker-sizing-helper")).toBeNull();
    await user.clear(workers);
    await user.type(workers, "3");
    expect((await submit(user)).profile).toEqual({
      ...COMMON,
      worker_count: 3,
      request_mix: INITIAL,
    });
    await user.click(pick("고정"));
    expect(screen.getByTestId("worker-sizing-helper")).toBeInTheDocument();
  });

  it("풀 용량 부족 → 「줄여 진행」은 max_in_flight만 다르다", async () => {
    runReplies = [
      () => json({ error: "capacity", achievable_vus: 7, requested_vus: 30 }, 409),
      () => json(RUN, 201),
    ];
    const user = renderDialog(RACE, prefill());
    const first = await submit(user);
    const dialog = await screen.findByRole("dialog", { name: /풀 용량 부족/ });
    await user.click(within(dialog).getByRole("button", { name: /줄여 진행/ }));
    await waitFor(() => expect(callsTo("/api/runs")).toHaveLength(2));
    const second = bodyOf(callsTo("/api/runs")[1]);
    expect(first.profile.max_in_flight).toBe(30);
    expect(second).toEqual({ ...first, profile: { ...first.profile, max_in_flight: 7 } });
    expect(second.profile.request_mix).toEqual(SAVED);
  });
});

describe("RunDialog — 저장한 요청별 목표", () => {
  it("다시 실행: 「상세」로 열리고 손대지 않으면 저장된 값 그대로", async () => {
    const user = renderDialog(RACE, prefill(SAVED, { worker_count: 2 }));
    expect(pick("상세")).toBeChecked();
    expect(within(mixGroup()).getByRole("radio", { name: "요청별" })).toBeChecked();
    const { profile } = await submit(user);
    expect(profile.request_mix).toEqual(SAVED);
    expect(profile.max_in_flight).toBe(30);
    expect(profile.worker_count).toBe(2);
    expect("target_rps" in profile || "stages" in profile).toBe(false);
  });

  it("프리셋: 「상세」로 열리고 손대지 않으면 저장된 값 그대로, 이름도 그대로", async () => {
    const user = renderDialog();
    expect(pick("간단")).toBeChecked();
    await loadPreset(user, "M");
    await waitFor(() => expect(pick("상세")).toBeChecked());
    await waitFor(() => expect(screen.getByLabelText("프리셋 불러오기")).toHaveValue("M"));
    expect((await submit(user)).profile.request_mix).toEqual(SAVED);
  });

  it("이름만 바꿔도, 덮어써도 request_mix가 남는다", async () => {
    vi.spyOn(window, "prompt").mockReturnValue("새 이름");
    vi.spyOn(window, "confirm").mockReturnValue(true);
    const user = renderDialog();
    await loadPreset(user, "M");
    await user.click(await screen.findByRole("button", { name: "이름 변경" }));
    await waitFor(() => expect(callsTo("/api/presets/M", "PUT")).toHaveLength(1));
    const renamed = bodyOf(callsTo("/api/presets/M", "PUT")[0]);
    expect(renamed.name).toBe("새 이름");
    expect(renamed.profile.request_mix).toEqual(SAVED);
    const name = screen.getByLabelText(ko.runDialog.presetNameAria);
    await user.clear(name);
    await user.type(name, "요청별 하나");
    await user.click(saveButton());
    await waitFor(() => expect(callsTo("/api/presets/M", "PUT")).toHaveLength(2));
    expect(bodyOf(callsTo("/api/presets/M", "PUT")[1]).profile.request_mix).toEqual(SAVED);
  });

  it("바뀐 시나리오: 알림이 보이고 이름은 그대로, 고치면 풀린다", async () => {
    const user = renderDialog(race({ list: "/races/today" }));
    await loadPreset(user, "M");
    await screen.findByText(T.noticesTitle);
    const select = screen.getByLabelText("프리셋 불러오기");
    await waitFor(() => expect(select).toHaveValue("M"));
    // 시나리오를 바꾼 것은 알림이 말한다 — 「간단」에서도
    await user.click(pick("간단"));
    expect(screen.getByText(T.noticesTitle)).toBeInTheDocument();
    await user.click(pick("상세"));
    expect(select).toHaveValue("M");
    const cell = screen.getByRole("textbox", { name: "구매하기 마감" });
    await user.type(cell, "1");
    expect(select).toHaveValue("");
    expect(screen.getByText(T.noticesTitle)).toBeInTheDocument();
  });

  it("창이 열린 동안 시나리오가 바뀌어도, 손대지 않았으면 프리셋 이름이 남는다", async () => {
    const { user, refetched } = openDialog(RACE);
    await loadPreset(user, "M");
    const select = screen.getByLabelText("프리셋 불러오기");
    await waitFor(() => expect(select).toHaveValue("M"));
    refetched(race({ list: "/races/today" }));
    await screen.findByText(T.noticesTitle);
    expect(select).toHaveValue("M");
    // 그 뒤에 고치면 풀린다
    await user.type(screen.getByRole("textbox", { name: "구매하기 마감" }), "1");
    expect(select).toHaveValue("");
  });

  it("줄과 주소가 같고 반복 횟수만 바뀐 시나리오에서도 미리보기를 다시 부른다", async () => {
    const looped = (repeat: number) =>
      parse(
        `version: 1\nname: 반복\nsteps:\n  - id: ${MIX}\n    name: 세 번\n    type: loop\n    repeat: ${repeat}\n    do:\n` +
          `      - id: ${LIST}\n        name: 경주 목록\n        type: http\n        request:\n          method: GET\n          url: "http://x/races"\n`,
      );
    const { user, refetched } = openDialog(looped(3));
    await chooseMix(user);
    await waitFor(() => expect(previews()).toHaveLength(1));
    // 같은 내용을 다시 받은 것만으로는 부르지 않는다
    refetched(looped(3));
    await act(async () => new Promise((r) => setTimeout(r, 700)));
    expect(previews()).toHaveLength(1);
    refetched(looped(5));
    await waitFor(() => expect(previews()).toHaveLength(2), { timeout: 3000 });
    const [before, after] = previews();
    expect(after).toEqual(before);
    expect(screen.queryByText(T.noticesTitle)).toBeNull();
  });

  it("시나리오에서 변수가 빠져 매핑이 함께 빠져도 프리셋 이름이 남는다", async () => {
    const { user, refetched } = openDialog(RACE);
    await loadPreset(user, "B");
    const select = screen.getByLabelText("프리셋 불러오기");
    await waitFor(() => expect(select).toHaveValue("B"));
    await screen.findByLabelText(ko.binding.sourceForAria("user"));
    refetched(race({ list: "/races/today" }));
    await waitFor(() =>
      expect(screen.queryByLabelText(ko.binding.sourceForAria("user"))).toBeNull(),
    );
    await waitFor(() => expect(select).toHaveValue("B"));
    await user.selectOptions(screen.getByLabelText(ko.binding.policyLabel), "per_vu");
    expect(select).toHaveValue("");
  });

  it("고친 뒤에 시나리오가 바뀌면 프리셋 이름은 풀린 채다", async () => {
    const { user, refetched } = openDialog(RACE);
    await loadPreset(user, "M");
    const select = screen.getByLabelText("프리셋 불러오기");
    await waitFor(() => expect(select).toHaveValue("M"));
    const cap = screen.getByLabelText(ko.loadModel.maxInFlight);
    await user.type(cap, "1");
    expect(select).toHaveValue("");
    refetched(race({ list: "/races/today" }));
    await screen.findByText(T.noticesTitle);
    expect(select).toHaveValue("");
  });

  it("고정 프리셋을 불러오면 초안이 비고, 다시 「요청별」을 고르면 처음 값", async () => {
    const user = renderDialog();
    await loadPreset(user, "M");
    await waitFor(() => expect(within(mixGroup()).getByText("요청별")).toBeInTheDocument());
    await screen.findByRole("textbox", { name: "구매하기 마감" });
    await loadPreset(user, "F");
    await waitFor(() => expect(screen.queryByText(T.editorTitle)).toBeNull());
    const fixed = await submit(user);
    expect("request_mix" in fixed.profile).toBe(false);
    expect(fixed.profile.target_rps).toBe(7);
    await user.click(pick("요청별"));
    expect((await submit(user)).profile.request_mix).toEqual(INITIAL);
  });

  it("「동시 사용자」를 고르면 「고정」이 되고, 다시 「요청별」이면 적던 값", async () => {
    const user = renderDialog();
    await chooseMix(user);
    const total = screen.getByRole("textbox", { name: /^전체 RPS/ });
    await user.clear(total);
    await user.type(total, "432");
    await user.click(pick("동시 사용자 (VU)"));
    expect(pick("고정")).toBeChecked();
    const closed = await submit(user);
    expect("request_mix" in closed.profile).toBe(false);
    await user.click(pick("도착률 (iter/s)"));
    await user.click(pick("요청별"));
    expect(screen.getByRole("textbox", { name: /^전체 RPS/ })).toHaveValue("432");
  });

  it("「간단」: 카드와 한 줄, 실행 본문은 그대로", async () => {
    const user = renderDialog(RACE, prefill());
    const detailed = (await submit(user)).profile;
    await user.click(pick("간단"));
    expect(screen.getByText("요청별 목표가 설정되어 있습니다")).toBeInTheDocument();
    expect(
      screen.getByText("바꾸려면 「상세」로 여세요. 지금 실행하면 이 설정대로 나갑니다."),
    ).toBeInTheDocument();
    // 한 줄은 카드와 바닥에 하나씩
    expect(screen.getAllByText("요청별 · 최고 341.5 RPS · 2분")).toHaveLength(2);
    expect(
      screen.getByRole("button", { name: new RegExp(ko.runDialog.appliedDetail(1)) }),
    ).toBeInTheDocument();
    expect((await submit(user)).profile).toEqual(detailed);
  });

  it("시나리오를 읽지 못하면 저장된 설정 그대로 실행한다", async () => {
    const user = renderDialog(null, prefill());
    expect(screen.getByText(T.noScenarioKept)).toBeInTheDocument();
    expect((await submit(user)).profile.request_mix).toEqual(SAVED);
    expect(previews()).toEqual([]);
  });

  it("시나리오를 읽지 못하고 저장된 것도 없으면 막고 이유를 말한다", async () => {
    const user = renderDialog(null);
    await chooseMix(user);
    expect(screen.getAllByText(T.noScenario)).toHaveLength(2); // 편집기 자리와 막힘 목록
    expect(runButton()).toBeDisabled();
    expect(saveButton()).toBeDisabled();
  });
});

describe("RunDialog — 저장된 설정을 연 뒤 「고정」으로 바꾸기", () => {
  it("다시 실행한 요청별 → 고정: 새 창의 기본값으로 실행할 수 있다", async () => {
    const user = renderDialog(RACE, prefill());
    await user.click(pick("고정"));
    expect(runButton()).toBeEnabled();
    expect((await submit(user)).profile).toMatchObject({ vus: 0, duration_seconds: 5 });
    await user.click(pick("동시 사용자 (VU)"));
    expect(runButton()).toBeEnabled();
    expect((await submit(user)).profile).toMatchObject({ vus: 2, duration_seconds: 5 });
  });

  it("불러온 요청별 프리셋 → 고정·동시 사용자도 같다", async () => {
    const user = renderDialog();
    await loadPreset(user, "M");
    await screen.findByRole("textbox", { name: "구매하기 마감" });
    await user.click(pick("고정"));
    expect((await submit(user)).profile).toMatchObject({ vus: 0, duration_seconds: 5 });
    await user.click(pick("동시 사용자 (VU)"));
    expect((await submit(user)).profile).toMatchObject({ vus: 2, duration_seconds: 5 });
  });

  it("실행 시간을 비우거나 0으로 두면 이유가 보이고 칸이 붉다", async () => {
    const user = renderDialog(RACE, prefill());
    await user.click(pick("고정"));
    const box = screen.getByRole("spinbutton", { name: /^실행 시간/ });
    for (const text of ["", "0"]) {
      await user.clear(box);
      if (text !== "") await user.type(box, text);
      expect(runButton()).toBeDisabled();
      expect(screen.getByText("실행 시간을 1초 이상으로 적으세요.")).toBeInTheDocument();
      expect(box).toHaveAttribute("aria-invalid", "true");
    }
  });
});

describe("RunDialog — 흐름 안내", () => {
  const LINE = "이 방식에서는 흐름 2개를 차례로 똑같이 실행합니다. 흐름마다 같은 횟수로 나갑니다.";

  it("요청별이 아닌 모든 방식과 「간단」에서 보인다", async () => {
    const user = renderDialog();
    expect(pick("간단")).toBeChecked();
    expect(screen.getByText(LINE)).toBeInTheDocument();
    await user.click(pick("상세"));
    expect(screen.getByText(LINE)).toBeInTheDocument(); // 동시 사용자 고정
    await user.click(pick("곡선"));
    expect(screen.getByText(LINE)).toBeInTheDocument(); // 동시 사용자 곡선
    await user.click(pick("도착률 (iter/s)"));
    for (const name of ["고정", "곡선", "계단"]) {
      await user.click(pick(name));
      expect(screen.getByText(LINE)).toBeInTheDocument();
    }
    await user.click(pick("요청별"));
    expect(screen.queryByText(LINE)).toBeNull();
  });

  it("흐름이 하나면 없다", async () => {
    const user = renderDialog(ONE_FLOW);
    await user.click(pick("상세"));
    expect(screen.queryByText(/차례로 똑같이 실행합니다/)).toBeNull();
    expect(screen.queryByRole("button", { name: "요청별로 바꾸기" })).toBeNull();
  });

  it("「요청별로 바꾸기」 → 상세·도착률·요청별, 초점은 「요청별」", async () => {
    const user = renderDialog();
    await user.click(screen.getByRole("button", { name: "요청별로 바꾸기" }));
    expect(pick("상세")).toBeChecked();
    expect(pick("도착률 (iter/s)")).toBeChecked();
    expect(pick("요청별")).toBeChecked();
    expect(pick("요청별")).toHaveFocus();
    // 한 번만 옮긴다
    await user.click(screen.getByLabelText(ko.loadModel.maxInFlight));
    await user.keyboard("1");
    expect(screen.getByLabelText(ko.loadModel.maxInFlight)).toHaveFocus();
  });
});

describe("RunDialog — 데이터셋 안내", () => {
  const user1: DataBinding = {
    dataset_id: "D1",
    policy: "iter_sequential",
    mappings: [{ kind: "column", var: "user", column: "user" }],
  };
  const item: DataBinding = {
    dataset_id: "D2",
    policy: "per_vu",
    mappings: [{ kind: "column", var: "item", column: "item" }],
  };
  const LINE =
    "흐름이 둘 이상이면 「순서대로」는 흐름마다 데이터 일부만 되풀이할 수 있습니다. 모든 행을 고르게 쓰려면 「무작위」를 고르세요.";
  const NAME = "무작위로 바꾸기";
  const withBindings = (bindings: DataBinding[], base: object = FIXED): RunPrefill => ({
    profile: normalizeProfile(ProfileSchema.parse({ ...base, data_bindings: bindings })),
    env: {},
  });
  const policies = async () =>
    (await screen.findAllByLabelText(ko.binding.policyLabel)).map(
      (s) => (s as HTMLSelectElement).value,
    );
  const RANDOM = [{ ...user1, policy: "iter_random" }, item];

  it.each([
    ["고정", FIXED],
    ["요청별", mixProfile(SAVED)],
  ])("%s: 순서대로인 것만 무작위로, 초점은 데이터셋 절의 첫 단추", async (_n, base) => {
    const user = renderDialog(RACE, withBindings([user1, item], base));
    expect(screen.getByText(LINE)).toBeInTheDocument();
    expect(await policies()).toEqual(["iter_sequential", "per_vu"]);
    await user.click(screen.getByRole("button", { name: NAME }));
    expect(screen.queryByText(LINE)).toBeNull();
    const section = screen.getByRole("region", { name: ko.binding.sectionTitle });
    expect(within(section).getAllByRole("button")[0]).toHaveFocus();
    expect(await policies()).toEqual(["iter_random", "per_vu"]);
    expect((await submit(user)).profile.data_bindings).toEqual(RANDOM);
  });

  it("「간단」에서 누른 뒤 「상세」로 바꿔도 무작위 그대로", async () => {
    const user = renderDialog(RACE, withBindings([user1, item]));
    await policies();
    await user.click(pick("간단"));
    expect(screen.getByText(LINE)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: NAME }));
    expect(screen.queryByText(LINE)).toBeNull();
    // 데이터셋 절이 없는 화면 — 그 설정이 들어 있는 상세를 여는 단추로
    expect(screen.getByRole("button", { name: /상세 설정 1개 적용됨/ })).toHaveFocus();
    await user.click(pick("상세"));
    expect(await policies()).toEqual(["iter_random", "per_vu"]);
    expect((await submit(user)).profile.data_bindings).toEqual(RANDOM);
  });

  const source = (name = "user") => screen.findByLabelText(ko.binding.sourceForAria(name));
  const policy = () => screen.findByLabelText(ko.binding.policyLabel);

  it("「무작위로 바꾸기」는 정책만 바꾼다 — 「없음」으로 둔 변수와 덜 채운 칸이 그대로다", async () => {
    // user에는 시나리오 기본값이 있어 매핑하지 않아도 된다
    const user = renderDialog(race({ userDefault: true }), withBindings([user1]));
    await user.selectOptions(await source(), "none");
    await user.click(screen.getByRole("button", { name: /데이터셋 추가/ }));
    await user.click(screen.getByRole("button", { name: NAME }));
    expect(screen.queryByText(LINE)).toBeNull();
    expect(await source()).toHaveValue("none");
    expect(await policy()).toHaveValue("iter_random");
    expect(screen.getByRole("button", { name: /바인딩 2.*미설정/ })).toBeInTheDocument();
    expect((await submit(user)).profile.data_bindings).toEqual([
      { dataset_id: "D1", policy: "iter_random", mappings: [] },
    ]);
  });

  it("흐름이 하나이거나 순서대로인 것이 없으면 안내가 없다", async () => {
    renderDialog(ONE_FLOW, withBindings([user1]));
    expect(screen.queryByText(LINE)).toBeNull();
    renderDialog(RACE, withBindings([{ ...user1, policy: "iter_random" }, item]));
    expect(screen.queryByText(LINE)).toBeNull();
  });

  describe("「상세」를 떠났다 돌아와도 고른 데이터셋이 남는다", () => {
    const chooseUsers = async (user: User) => {
      await user.click(pick("상세"));
      await screen.findByRole("option", { name: /계정/ });
      await user.selectOptions(screen.getByLabelText(ko.binding.datasetLabel), "D1");
      await waitFor(async () => expect(await source()).toHaveValue("user"));
    };

    it("새 run: 고르고 「간단」 → 「요청별로 바꾸기」 → 실행", async () => {
      const user = renderDialog();
      await chooseUsers(user);
      await user.click(pick("간단"));
      await user.click(screen.getByRole("button", { name: "요청별로 바꾸기" }));
      expect(await source()).toHaveValue("user");
      const { profile } = await submit(user);
      expect(profile.request_mix).toEqual(INITIAL);
      expect(profile.data_bindings).toEqual([{ ...user1, policy: "per_vu" }]);
    });

    it("상세 → 간단 → 상세: 고친 매핑과 정책 그대로", async () => {
      const user = renderDialog(RACE, withBindings([user1]));
      await user.selectOptions(await source(), "__literal__");
      await user.type(screen.getByLabelText(ko.binding.literalForAria("user")), "kim");
      await user.selectOptions(await policy(), "unique");
      await user.click(pick("간단"));
      await user.click(pick("상세"));
      expect(await source()).toHaveValue("__literal__");
      expect(await policy()).toHaveValue("unique");
      expect((await submit(user)).profile.data_bindings).toEqual([
        {
          dataset_id: "D1",
          policy: "unique",
          mappings: [{ kind: "literal", var: "user", value: "kim" }],
        },
      ]);
    });

    it("「없음」으로 둔 변수가 다시 연결되지 않고, 데이터셋을 다시 고르면 연결된다", async () => {
      const user = renderDialog(race({ userDefault: true }), withBindings([user1]));
      await user.selectOptions(await source(), "none");
      await user.click(pick("간단"));
      await user.click(screen.getByRole("button", { name: NAME }));
      await user.click(pick("상세"));
      expect(await source()).toHaveValue("none");
      await within(await source()).findByRole("option", { name: /^user/ });
      expect(await source()).toHaveValue("none");
      expect((await submit(user)).profile.data_bindings).toEqual([
        { dataset_id: "D1", policy: "iter_random", mappings: [] },
      ]);
      const dataset = screen.getByLabelText(ko.binding.datasetLabel);
      await user.selectOptions(dataset, "");
      await user.selectOptions(dataset, "D1");
      await waitFor(async () => expect(await source()).toHaveValue("user"));
    });

    /** 데이터셋 `id`의 열 정보를 붙잡아 둔다. 돌려준 함수를 부르면 도착한다. */
    const holdColumns = (id: string) => {
      const answer = fetchMock.getMockImplementation()!;
      let arrive!: () => void;
      const held = new Promise<void>((resolve) => (arrive = resolve));
      fetchMock.mockImplementation((input: string, init?: RequestInit) =>
        String(input).endsWith(`/api/datasets/${id}`)
          ? held.then(() => answer(input, init))
          : answer(input, init),
      );
      return () => act(async () => arrive());
    };
    const choose = async (user: User, card: number, id: string) => {
      await screen.findAllByRole("option", { name: /계정/ });
      await user.selectOptions(screen.getAllByLabelText(ko.binding.datasetLabel)[card], id);
    };
    const bound = (id: string, column: string, policy = "per_vu") => ({
      dataset_id: id,
      policy,
      mappings: [{ kind: "column", var: column, column }],
    });

    it("열 정보가 오기 전에 떠났다 돌아와도 자동으로 연결된다", async () => {
      // user에 기본값이 있어 연결되지 않아도 실행이 막히지 않는다
      const user = renderDialog(race({ userDefault: true }));
      const arrive = holdColumns("D1");
      await user.click(pick("상세"));
      await choose(user, 0, "D1");
      await user.click(pick("간단"));
      await user.click(pick("상세"));
      expect(await source()).toHaveValue("none");
      await arrive();
      await waitFor(async () => expect(await source()).toHaveValue("user"));
      expect((await submit(user)).profile.data_bindings).toEqual([bound("D1", "user")]);
    });

    it("떠나 있는 동안 열 정보가 와도, 두 번 떠났다 와도 연결된다", async () => {
      const user = renderDialog(race({ userDefault: true }));
      const arrive = holdColumns("D1");
      await user.click(pick("상세"));
      await choose(user, 0, "D1");
      for (let i = 0; i < 2; i++) {
        await user.click(pick("간단"));
        await user.click(pick("상세"));
      }
      await user.click(pick("간단"));
      await arrive();
      await user.click(pick("상세"));
      await waitFor(async () => expect(await source()).toHaveValue("user"));
      expect((await submit(user)).profile.data_bindings).toEqual([bound("D1", "user")]);
    });

    it("연결이 끝난 칸의 「없음」은 그대로고, 열 정보를 기다리던 칸만 연결된다", async () => {
      const user = renderDialog(
        race({ userDefault: true, list: "/races?u={{user}}&i={{item}}" }),
        withBindings([user1]),
      );
      await within(await source()).findByRole("option", { name: /^user/ });
      await user.selectOptions(await source(), "none");
      const arrive = holdColumns("D2");
      await user.click(screen.getByRole("button", { name: /데이터셋 추가/ }));
      await choose(user, 1, "D2");
      await user.click(pick("간단"));
      await user.click(pick("상세"));
      await arrive();
      const sources = (name: string) =>
        screen
          .getAllByLabelText(ko.binding.sourceForAria(name))
          .map((s) => (s as HTMLSelectElement).value);
      await waitFor(() => expect(sources("item")).toEqual(["none", "item"]));
      expect(sources("user")).toEqual(["none", "none"]);
      expect((await submit(user)).profile.data_bindings).toEqual([
        { dataset_id: "D1", policy: "iter_sequential", mappings: [] },
        bound("D2", "item"),
      ]);
    });

    it("「간단」에서 불러온 프리셋이 앞서 고치던 것을 이긴다", async () => {
      const user = renderDialog(RACE, withBindings([user1]));
      await user.selectOptions(await policy(), "iter_random");
      await user.click(pick("간단"));
      await loadPreset(user, "B");
      await waitFor(() => expect(pick("상세")).toBeChecked());
      expect(await policy()).toHaveValue("unique");
      const preset = PRESETS.B.profile as { data_bindings: unknown };
      expect((await submit(user)).profile.data_bindings).toEqual(preset.data_bindings);
      // 바인딩이 없는 프리셋도
      await user.click(pick("간단"));
      await loadPreset(user, "F");
      await waitFor(() => expect(screen.getByLabelText("프리셋 불러오기")).toHaveValue("F"));
      await user.click(pick("상세"));
      expect("data_bindings" in (await submit(user)).profile).toBe(false);
    });
  });
});
