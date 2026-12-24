import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { ScheduleForm } from "../ScheduleForm";
import * as schedApi from "../../../api/schedules";
import type { ScheduleInput } from "../../../api/schedules";
import { ProfileSchema, type DataBinding, type RequestMix } from "../../../api/schemas";
import { mixProfile } from "../../../api/__tests__/requestMixFixtures";
import { ko } from "../../../i18n/ko";

vi.mock("../../../api/hooks", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../../api/hooks")>();
  return { ...actual, usePoolWorkers: () => ({ data: undefined }) };
});

const T = ko.mixRun;

const LIST = "01HX0000000000000000000A01";
const ODDS = "01HX0000000000000000000A02";
const NOTICE = "01HX0000000000000000000A03";
const MIX = "01HX0000000000000000000A05";

const http = (pad: string, id: string, name: string, url: string) =>
  `${pad}- id: ${id}\n${pad}  name: ${name}\n${pad}  type: http\n` +
  `${pad}  request:\n${pad}    method: GET\n${pad}    url: "${url}"\n`;
const IN_FLOW = " ".repeat(10);
/** 흐름 둘, 요청 둘. */
const race = (listUrl = "http://x/races?u={{user}}&i={{item}}") =>
  `version: 1\nname: 경마\nsteps:\n  - id: ${MIX}\n    name: 흐름 나누기\n    type: mix\n    flows:\n` +
  `      - name: 목록 보기\n        steps:\n${http(IN_FLOW, LIST, "경주 목록", listUrl)}` +
  `      - name: 구매\n        steps:\n${http(IN_FLOW, ODDS, "배당률 조회", "http://x/odds")}`;
const ONE_FLOW = `version: 1\nname: 하나\nsteps:\n${http("  ", NOTICE, "공지", "http://x/notice")}`;

const ROWS = [
  { steps: [{ id: LIST, url: "GET http://x/races?u={{user}}&i={{item}}" }] },
  { steps: [{ id: ODDS, url: "GET http://x/odds" }] },
];
const SAVED: RequestMix = {
  entry: "rate",
  rows: ROWS,
  points: [
    { name: "발매 시작", at_seconds: 0, values: [40, 20.123456789] },
    { name: "마감", at_seconds: 60, values: [40, 100.5] },
  ],
  repeat: 2,
};
/** 시점 이름에 제어 문자가 든 설정 — 서버는 꺼진 예약만 받는다. */
const BROKEN: RequestMix = {
  ...SAVED,
  points: [{ ...SAVED.points[0], name: "발매\u0007시작" }, SAVED.points[1]],
};
const BROKEN_REASON = T.errorNameForbidden(1);

const json = (body: unknown, status = 200) =>
  Promise.resolve(
    new Response(JSON.stringify(body), {
      status,
      headers: { "content-type": "application/json" },
    }),
  );
const dataset = (id: string, name: string, column: string) => ({
  id,
  name,
  columns: [column],
  row_count: 100,
  byte_size: 1,
  created_at: 1,
});
/** `SAVED`에 대한 컨트롤러의 실제 답(시점 이름은 빈칸으로 보낸다). */
const SERVER_PREVIEW = {
  flows: [
    { name: "목록 보기", needs_flow_row: false },
    { name: "구매", needs_flow_row: false },
  ],
  needs_start_row: false,
  steps: [
    { id: LIST, name: "경주 목록", counts: [1, 0] },
    { id: ODDS, name: "배당률 조회", counts: [0, 1] },
  ],
  plan: {
    points: [
      {
        name: "",
        at_seconds: 0,
        targets: [40, 20.123456789],
        actual: [40, 20.123456789],
        starts: [40, 20.123456789],
      },
      {
        name: "",
        at_seconds: 60,
        targets: [40, 100.5],
        actual: [40.00000000000001, 100.5],
        starts: [40.00000000000001, 100.5],
      },
    ],
    peak_starts: 140.5,
    total_seconds: 120,
    expected_requests: [4800, 7237.40740734],
  },
};
const DATASETS = [dataset("D1", "계정", "user"), dataset("D2", "상품", "item")];

let previewReply: () => Promise<Response>;
let scenarios: Record<string, () => Promise<Response>>;
const scenario = (id: string, yaml: string) => () =>
  json({ id, name: id, yaml, version: 1, created_at: 1, updated_at: 1, group: null });
const fetchMock = vi.fn();

beforeEach(() => {
  vi.spyOn(schedApi, "previewNext").mockResolvedValue([1]);
  scenarios = { s1: scenario("s1", race()), s2: scenario("s2", ONE_FLOW) };
  previewReply = () => json({}, 404);
  fetchMock.mockReset();
  fetchMock.mockImplementation((input: string) => {
    const url = String(input);
    if (url.endsWith("/request-mix/preview")) return previewReply();
    const one = url.match(/\/api\/scenarios\/(s\d)$/);
    if (one) return scenarios[one[1]]();
    const set = url.match(/\/api\/datasets\/(D\d)$/);
    if (set) return json({ ...DATASETS.find((d) => d.id === set[1]), sample: [] });
    if (url.endsWith("/api/datasets")) return json({ datasets: DATASETS });
    return json({}, 404);
  });
  vi.stubGlobal("fetch", fetchMock);
});

type Saved = { profile: unknown; enabled?: boolean };

function renderForm(saved?: Saved) {
  const onSubmit = vi.fn<(input: ScheduleInput) => void>();
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={qc}>
      <ScheduleForm
        scenarioOptions={[
          { id: "s1", name: "경마" },
          { id: "s2", name: "하나" },
        ]}
        onSubmit={onSubmit}
        submitting={false}
        initial={
          saved && {
            name: "nightly",
            scenario_id: "s1",
            profile: ProfileSchema.parse(saved.profile),
            env: {},
            trigger: { kind: "cron", cron_expr: "0 2 * * *" },
            enabled: saved.enabled ?? true,
          }
        }
      />
    </QueryClientProvider>,
  );
  return { user: userEvent.setup(), onSubmit, qc };
}

type User = ReturnType<typeof userEvent.setup>;
const pick = (name: string) => screen.getByRole("radio", { name });
const saveButton = () => screen.getByRole("button", { name: "저장" });
const enabledBox = () => screen.getByRole("checkbox", { name: /^활성화/ });
const cell = (name: string) => screen.findByRole("textbox", { name });
const blockedList = () =>
  screen
    .queryAllByRole("status")
    .find((s) => s.textContent?.includes("저장하려면 다음을 해결하세요:"));
const KEPT_NOTE =
  "예약이 꺼져 있어 이 오류가 있어도 저장을 막지 않습니다. 요청별 목표는 고치기 전까지 저장된 값 그대로 둡니다.";
const durationBox = () => screen.getByRole("spinbutton", { name: /^실행 시간/ });
const previews = () =>
  fetchMock.mock.calls.filter(([u]) => String(u).endsWith("/request-mix/preview"));

async function save(user: User, onSubmit: ReturnType<typeof renderForm>["onSubmit"]) {
  const before = onSubmit.mock.calls.length;
  await waitFor(() => expect(saveButton()).toBeEnabled());
  await user.click(saveButton());
  expect(onSubmit).toHaveBeenCalledTimes(before + 1);
  return onSubmit.mock.calls[before][0];
}
const sameBytes = (got: ScheduleInput, want: RequestMix) =>
  expect(JSON.stringify(got.profile.request_mix)).toBe(JSON.stringify(want));

/** 새 예약: 이름과 시나리오를 고르고 도착률 → 「요청별」. */
async function newMixSchedule(user: User, id = "s1") {
  await user.type(screen.getByLabelText("이름"), "nightly");
  await user.selectOptions(screen.getByLabelText("시나리오"), id);
  await user.click(pick(ko.loadModel.openLoop));
  await user.click(pick("요청별"));
}

const INITIAL: RequestMix = {
  entry: "share",
  rows: ROWS,
  points: [{ name: "", at_seconds: 0, total_rps: 100, values: [50, 50] }],
  repeat: 1,
  length_seconds: 600,
};

describe("ScheduleForm — 저장한 요청별 목표", () => {
  it("untouched_schedule_keeps_its_request_mix", async () => {
    const { user, onSubmit } = renderForm({ profile: mixProfile(SAVED) });
    await cell("배당률 조회 마감");
    expect(pick("요청별")).toBeChecked();
    await user.type(screen.getByLabelText("이름"), "2");
    const input = await save(user, onSubmit);
    expect(input.name).toBe("nightly2");
    sameBytes(input, SAVED);
    expect(input.profile.max_in_flight).toBe(30);
    expect("target_rps" in input.profile || "stages" in input.profile).toBe(false);
  });

  it("시나리오가 도착하기 전에 저장해도 저장된 값 그대로", async () => {
    let arrive!: (r: Response) => void;
    scenarios.s1 = () => new Promise((resolve) => (arrive = resolve));
    const { user, onSubmit } = renderForm({ profile: mixProfile(SAVED) });
    expect(screen.getByText(T.loadingScenario)).toBeInTheDocument();
    expect(screen.queryByText(T.noScenarioKept)).toBeNull();
    sameBytes(await save(user, onSubmit), SAVED);
    const late = await scenario("s1", race())();
    await act(async () => arrive(late));
    await cell("배당률 조회 마감");
    sameBytes(await save(user, onSubmit), SAVED);
  });

  it("시나리오를 읽지 못해도 저장된 값 그대로", async () => {
    scenarios.s1 = () => json({ error: "x" }, 500);
    const { user, onSubmit } = renderForm({ profile: mixProfile(SAVED) });
    expect(await screen.findByText(T.noScenarioKept)).toBeInTheDocument();
    sameBytes(await save(user, onSubmit), SAVED);
  });

  it("값을 고치면 고친 값이 저장된다", async () => {
    const { user, onSubmit } = renderForm({ profile: mixProfile(SAVED) });
    const target = await cell("배당률 조회 마감");
    await user.clear(target);
    await user.type(target, "250");
    sameBytes(await save(user, onSubmit), {
      ...SAVED,
      points: [SAVED.points[0], { ...SAVED.points[1], values: [40, 250] }],
    });
  });

  it("고정으로 바꾸면 request_mix가 없다", async () => {
    const { user, onSubmit } = renderForm({ profile: mixProfile(SAVED) });
    await cell("배당률 조회 마감");
    await user.click(pick("고정"));
    const { profile } = await save(user, onSubmit);
    expect("request_mix" in profile).toBe(false);
    expect(profile.target_rps).toBe(100);
    expect(profile.duration_seconds).toBe(5);
  });

  it("「실행 전체」는 서버가 계산한 값이다", async () => {
    previewReply = () => json(SERVER_PREVIEW);
    renderForm({ profile: mixProfile(SAVED) });
    await cell("배당률 조회 마감");
    expect(await screen.findByRole("cell", { name: "4,800건" })).toBeInTheDocument();
    expect(screen.getByRole("columnheader", { name: "실행 전체" })).toBeInTheDocument();
    const row = screen.getByRole("textbox", { name: "배당률 조회 마감" }).closest("tr")!;
    expect(within(row).getByRole("cell", { name: "7,237건" })).toBeInTheDocument();
  });

  const POINT = { name: "", at_seconds: 0, values: [40, 20] };
  it.each<[string, RequestMix]>([
    ["시점이 시각 순이 아님", { ...SAVED, points: [SAVED.points[1], SAVED.points[0]] }],
    ["시점 하나가 60초", { ...SAVED, points: [{ ...POINT, at_seconds: 60 }], length_seconds: 600 }],
    ["시점 둘에 length_seconds", { ...SAVED, length_seconds: 60 }],
    [
      "요청별 횟수에 total_rps",
      { ...SAVED, points: [{ ...POINT, total_rps: 60, values: [40, 20] }] },
    ],
  ])("꺼진 예약의 이름만 바꾸면 저장된 값 그대로: %s", async (_n, stored) => {
    // ProfileSchema를 지난 값의 글자와 견준다 — 키 순서는 스키마가 정한다
    const want = ProfileSchema.parse(mixProfile(stored)).request_mix!;
    const { user, onSubmit } = renderForm({ profile: mixProfile(stored), enabled: false });
    await screen.findByRole("heading", { name: "얼마나 보낼지 적기" });
    await user.type(screen.getByLabelText("이름"), "2");
    const off = await save(user, onSubmit);
    expect(off.name).toBe("nightly2");
    sameBytes(off, want);
  });

  it("켜진 예약은 화면에 보이는 값을 저장한다", async () => {
    const swapped = { ...SAVED, points: [SAVED.points[1], SAVED.points[0]] };
    const { user, onSubmit } = renderForm({ profile: mixProfile(swapped), enabled: false });
    await cell("배당률 조회 마감");
    await user.click(enabledBox());
    sameBytes(await save(user, onSubmit), SAVED);
  });

  it("고친 뒤 시나리오를 읽지 못하면 저장된 값으로 돌아가지 않고 막는다", async () => {
    const { user, qc } = renderForm({ profile: mixProfile(SAVED), enabled: false });
    const target = await cell("배당률 조회 마감");
    await user.clear(target);
    await user.type(target, "250");
    expect(saveButton()).toBeEnabled();
    scenarios.s1 = scenario("s1", "steps: [");
    await act(async () => qc.invalidateQueries());
    const reason = "시나리오를 읽지 못해 고친 요청별 목표를 쓸 수 없습니다.";
    await waitFor(() => expect(blockedList()).toHaveTextContent(reason));
    expect(screen.getAllByText(reason)).toHaveLength(2); // 편집기 자리와 막힘 목록
    expect(saveButton()).toBeDisabled();
    // 다시 읽히면 고친 값이 살아 있다
    scenarios.s1 = scenario("s1", race());
    await act(async () => qc.invalidateQueries());
    expect(await cell("배당률 조회 마감")).toHaveValue("250");
    expect(saveButton()).toBeEnabled();
  });

  it("대조: 고정 RPS 예약은 막히지 않고 request_mix가 없다", async () => {
    const { user, onSubmit } = renderForm({
      profile: { vus: 0, duration_seconds: 10, target_rps: 7, max_in_flight: 20 },
    });
    const { profile } = await save(user, onSubmit);
    expect("request_mix" in profile).toBe(false);
    expect(profile.target_rps).toBe(7);
  });
});

describe("ScheduleForm — 어긋난 요청별 목표", () => {
  it("broken_schedule_can_be_turned_off", async () => {
    // 꺼진 예약: 손대지 않으면 저장된 값 그대로
    const { user, onSubmit } = renderForm({ profile: mixProfile(BROKEN), enabled: false });
    await cell("배당률 조회 마감");
    expect(blockedList()).toBeUndefined();
    expect(screen.getByText(BROKEN_REASON)).toBeInTheDocument();
    expect(screen.getByText(KEPT_NOTE)).toBeInTheDocument();
    const off = await save(user, onSubmit);
    expect(off.enabled).toBe(false);
    sameBytes(off, BROKEN);
    // 켜면 막히고 이유가 보인다
    await user.click(enabledBox());
    expect(saveButton()).toBeDisabled();
    expect(blockedList()).toHaveTextContent(BROKEN_REASON);
    expect(screen.queryByText(KEPT_NOTE)).toBeNull();
    // 다시 끄면 저장된다
    await user.click(enabledBox());
    expect(screen.getByText(KEPT_NOTE)).toBeInTheDocument();
    sameBytes(await save(user, onSubmit), BROKEN);
  });

  it("한도를 넘는 저장된 목표: 초안을 만들지 않고, 꺼져 있으면 이름만 바꿔 저장되고 켜면 막힌다", async () => {
    const HUGE: RequestMix = {
      entry: "rate",
      rows: Array.from({ length: 5000 }, () => ({ start: true as const })),
      points: Array.from({ length: 5000 }, (_, i) => ({ name: "", at_seconds: i, values: [] })),
      repeat: 1,
    };
    const { user, onSubmit } = renderForm({ profile: mixProfile(HUGE), enabled: false });
    const rows = "요청이 200가지를 넘어 이 방식으로 실행할 수 없습니다.";
    const points = "시점이 100개를 넘어 이 방식으로 실행할 수 없습니다.";
    const box = await screen.findByText(rows);
    expect(screen.getByText(points)).toBeInTheDocument();
    expect(box.closest("[role=alert]")).not.toBeNull();
    expect(screen.getByText(KEPT_NOTE)).toBeInTheDocument();
    expect(screen.queryByRole("table")).toBeNull();
    expect(blockedList()).toBeUndefined();
    const name = screen.getByLabelText("이름");
    await user.clear(name);
    await user.type(name, "n2");
    const off = await save(user, onSubmit);
    expect(off.name).toBe("n2");
    sameBytes(off, HUGE);
    await user.click(enabledBox());
    expect(saveButton()).toBeDisabled();
    expect(blockedList()).toHaveTextContent(rows);
    expect(screen.queryByText(KEPT_NOTE)).toBeNull();
  });

  it("오류가 없는 꺼진 예약에는 저장된 값을 둔다는 말이 없다", async () => {
    renderForm({ profile: mixProfile(SAVED), enabled: false });
    await cell("배당률 조회 마감");
    expect(screen.queryByText(KEPT_NOTE)).toBeNull();
  });

  it("켜진 예약을 끌 수 있다", async () => {
    const { user, onSubmit } = renderForm({ profile: mixProfile(BROKEN) });
    await cell("배당률 조회 마감");
    expect(saveButton()).toBeDisabled();
    expect(blockedList()).toHaveTextContent(BROKEN_REASON);
    await user.click(enabledBox());
    const input = await save(user, onSubmit);
    expect(input.enabled).toBe(false);
    sameBytes(input, BROKEN);
  });

  it("꺼진 예약이라도 고친 뒤 오류가 있으면 막고, 다 고치면 고친 값을 저장한다", async () => {
    const { user, onSubmit } = renderForm({ profile: mixProfile(BROKEN), enabled: false });
    const target = await cell("배당률 조회 마감");
    await user.clear(target);
    await user.type(target, "7");
    expect(screen.queryByText(KEPT_NOTE)).toBeNull();
    expect(saveButton()).toBeDisabled();
    expect(blockedList()).toHaveTextContent(BROKEN_REASON);
    const name = screen.getByRole("textbox", { name: T.pointNameLabel(1) });
    await user.clear(name);
    await user.type(name, "시작");
    sameBytes(await save(user, onSubmit), {
      ...SAVED,
      points: [
        { ...SAVED.points[0], name: "시작" },
        { ...SAVED.points[1], values: [40, 7] },
      ],
    });
  });

  it("시나리오가 바뀐 예약: 알림이 보이고, 오류가 없으면 켜졌든 꺼졌든 맞춘 값을 저장한다", async () => {
    const moved = "http://x/races/today?u={{user}}&i={{item}}";
    scenarios.s1 = scenario("s1", race(moved));
    const { user, onSubmit } = renderForm({ profile: mixProfile(SAVED), enabled: false });
    await screen.findByText(T.noticesTitle);
    const fitted: RequestMix = {
      ...SAVED,
      rows: [{ steps: [{ id: LIST, url: `GET ${moved}` }] }, ROWS[1]],
    };
    sameBytes(await save(user, onSubmit), fitted);
    await user.click(enabledBox());
    sameBytes(await save(user, onSubmit), fitted);
  });

  it("시나리오가 바뀌고 오류도 있는 꺼진 예약은 저장된 값 그대로", async () => {
    scenarios.s1 = scenario("s1", race("http://x/races/today?u={{user}}&i={{item}}"));
    const { user, onSubmit } = renderForm({ profile: mixProfile(BROKEN), enabled: false });
    await screen.findByText(T.noticesTitle);
    expect(screen.getByText(KEPT_NOTE)).toBeInTheDocument();
    sameBytes(await save(user, onSubmit), BROKEN);
  });

  it("오류가 있는 예약의 시나리오를 바꾸면 옛 설정이 새 시나리오로 저장되지 않는다", async () => {
    scenarios.s2 = () => new Promise(() => {});
    const { user } = renderForm({ profile: mixProfile(BROKEN), enabled: false });
    await cell("배당률 조회 마감");
    await user.selectOptions(screen.getByLabelText("시나리오"), "s2");
    expect(saveButton()).toBeDisabled();
  });
});

describe("ScheduleForm — 새 예약에서 「요청별」", () => {
  it("처음 값 그대로 저장한다 — 본문이 정확히 같다", async () => {
    const { user, onSubmit } = renderForm();
    await newMixSchedule(user);
    await cell("전체 RPS 처음부터 끝까지");
    const { profile } = await save(user, onSubmit);
    expect(profile).toEqual({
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
      request_mix: INITIAL,
    });
  });

  it("「반복마다 새 연결」의 포트 경고는 지금 값의 미리보기로만 낸다", async () => {
    previewReply = () =>
      json({
        ...SERVER_PREVIEW,
        plan: { ...SERVER_PREVIEW.plan, peak_starts: 330, total_seconds: 600 },
      });
    const { user } = renderForm({ profile: mixProfile(SAVED) });
    const target = await cell("배당률 조회 마감");
    await user.click(pick(ko.connectionMode.perIteration.title));
    const warning = await screen.findByText(ko.connectionMode.portWarnTitle);
    expect(warning.parentElement).toHaveTextContent("최고 초당 330번");
    expect(warning.parentElement).toHaveTextContent("최대 79,200개");

    previewReply = () => new Promise<Response>(() => {}); // 새 답이 오지 않는 동안
    await user.clear(target);
    await user.type(target, "250");
    expect(screen.queryByText(ko.connectionMode.portWarnTitle)).toBeNull();
  });

  it("시나리오를 고르기 전에는 고르라고 말하고, 읽는 동안에는 읽는 중이라고 말한다", async () => {
    let arrive!: (r: Response) => void;
    scenarios.s1 = () => new Promise((resolve) => (arrive = resolve));
    const { user } = renderForm();
    await user.click(pick(ko.loadModel.openLoop));
    await user.click(pick("요청별"));
    const PICK = "시나리오를 먼저 고르세요.";
    expect(screen.getAllByText(PICK)).toHaveLength(2); // 편집기 자리와 막힘 목록
    await user.type(screen.getByLabelText("이름"), "nightly");
    await user.selectOptions(screen.getByLabelText("시나리오"), "s1");
    expect(screen.queryByText(PICK)).toBeNull();
    expect(screen.getAllByText(T.loadingScenario)).toHaveLength(2);
    expect(screen.queryByText(T.noScenario)).toBeNull();
    expect(saveButton()).toBeDisabled();
    const late = await scenario("s1", race())();
    await act(async () => arrive(late));
    await cell("전체 RPS 처음부터 끝까지");
    expect(screen.queryByText(T.loadingScenario)).toBeNull();
    expect(saveButton()).toBeEnabled();
  });

  it("시나리오를 바꾸면 새 시나리오의 처음 값이 되고 알림이 없다", async () => {
    const { user, onSubmit } = renderForm();
    await newMixSchedule(user);
    const total = await cell("전체 RPS 처음부터 끝까지");
    await user.clear(total);
    await user.type(total, "432");
    await user.selectOptions(screen.getByLabelText("시나리오"), "s2");
    await cell("공지 처음부터 끝까지");
    expect(pick("요청별")).toBeChecked();
    expect(screen.queryByText(T.noticesTitle)).toBeNull();
    sameBytes(await save(user, onSubmit), {
      entry: "share",
      rows: [{ steps: [{ id: NOTICE, url: "GET http://x/notice" }] }],
      points: [{ name: "", at_seconds: 0, total_rps: 100, values: [100] }],
      repeat: 1,
      length_seconds: 600,
    });
  });

  it("저장한 예약에서 시나리오를 바꿔도 알림이 없다", async () => {
    const { user } = renderForm({ profile: mixProfile(SAVED) });
    await cell("배당률 조회 마감");
    await user.selectOptions(screen.getByLabelText("시나리오"), "s2");
    await cell("공지 처음부터 끝까지");
    expect(screen.queryByText(T.noticesTitle)).toBeNull();
  });

  it("저장한 예약에서 시나리오를 바꿨다가 되돌리면 저장된 목표가 돌아온다", async () => {
    const { user, onSubmit } = renderForm({ profile: mixProfile(SAVED) });
    const target = await cell("배당률 조회 마감");
    await user.clear(target);
    await user.type(target, "7");
    const choose = (id: string) => user.selectOptions(screen.getByLabelText("시나리오"), id);
    await choose("s2");
    await cell("공지 처음부터 끝까지");
    const other = await save(user, onSubmit);
    expect(other.scenario_id).toBe("s2");
    sameBytes(other, {
      entry: "share",
      rows: [{ steps: [{ id: NOTICE, url: "GET http://x/notice" }] }],
      points: [{ name: "", at_seconds: 0, total_rps: 100, values: [100] }],
      repeat: 1,
      length_seconds: 600,
    });
    await choose("s1");
    await cell("배당률 조회 마감");
    expect(screen.queryByText(T.noticesTitle)).toBeNull();
    const back = await save(user, onSubmit);
    expect(back.scenario_id).toBe("s1");
    sameBytes(back, SAVED);
  });

  it("시나리오를 바꿨다가 되돌리면 데이터 바인딩·스텝 기준도 돌아와 본문이 처음과 같다", async () => {
    const column = (id: string, name: string, policy: DataBinding["policy"]): DataBinding => ({
      dataset_id: id,
      policy,
      mappings: [{ kind: "column", var: name, column: name }],
    });
    const { user, onSubmit } = renderForm({
      profile: {
        ...mixProfile(SAVED),
        data_bindings: [column("D1", "user", "iter_random"), column("D2", "item", "unique")],
        criteria: {
          max_p95_ms: 300,
          step_criteria: [
            { target: ODDS, metric: "p95_ms", op: "max", threshold: 200 },
            { target: LIST, metric: "error_rate", op: "max", threshold: 0.01 },
          ],
        },
      },
    });
    await cell("배당률 조회 마감");
    const policies = () => screen.findAllByLabelText(ko.binding.policyLabel);
    expect(await policies()).toHaveLength(2);
    const first = await save(user, onSubmit);
    expect(first.profile.data_bindings).toHaveLength(2);
    expect(first.profile.criteria?.step_criteria).toHaveLength(2);

    // 고친 바인딩도 함께 저장된 값으로 돌아간다
    await user.selectOptions((await policies())[0], "per_vu");
    const choose = (id: string) => user.selectOptions(screen.getByLabelText("시나리오"), id);
    await choose("s2");
    await cell("공지 처음부터 끝까지");
    const other = await save(user, onSubmit);
    expect(other.profile.data_bindings).toBeUndefined();
    expect(other.profile.criteria).toEqual({ max_p95_ms: 300 });

    await choose("s1");
    await cell("배당률 조회 마감");
    expect(await policies()).toHaveLength(2);
    expect(JSON.stringify(await save(user, onSubmit))).toBe(JSON.stringify(first));
  });

  it("상한 칸은 있고 슬롯 도우미는 없다", async () => {
    const { user } = renderForm();
    await newMixSchedule(user);
    await cell("전체 RPS 처음부터 끝까지");
    expect(screen.getByLabelText(ko.loadModel.maxInFlight)).toHaveValue(200);
    expect(screen.queryByText(T.slotTimes, { exact: false })).toBeNull();
    expect(screen.queryByText(T.slotsBefore, { exact: false })).toBeNull();
    // 상한이 틀리면 막힌다
    await user.clear(screen.getByLabelText(ko.loadModel.maxInFlight));
    expect(saveButton()).toBeDisabled();
  });

  it("미리보기는 요청별을 고른 뒤에만 부른다", async () => {
    const { user } = renderForm({
      profile: { vus: 0, duration_seconds: 10, target_rps: 7, max_in_flight: 20 },
    });
    await screen.findByText(T.flowNotice(2));
    await act(async () => {
      await new Promise((r) => setTimeout(r, 600));
    });
    expect(previews()).toHaveLength(0);
    await user.click(pick("요청별"));
    await waitFor(() => expect(previews()).toHaveLength(1));
    expect(String(previews()[0][0])).toContain("/api/scenarios/s1/");
  });
});

const CURVE = [
  { target: 10, duration_seconds: 30 },
  { target: 50, duration_seconds: 60 },
];
const STAIR = {
  targets: [10, 20],
  hold_seconds: 60,
  ramp_seconds: 5,
  discard_seconds: 10,
};
const OPEN = { vus: 0, duration_seconds: 0, max_in_flight: 20 };

describe("ScheduleForm — 「고정」으로 바꾸기", () => {
  const LENGTH = "실행 시간을 1초 이상으로 적으세요.";
  const VUS = "동시 사용자(VU)는 1명 이상이어야 합니다.";

  it.each<[string, object, object]>([
    ["요청별", mixProfile(SAVED), { vus: 0, duration_seconds: 5, target_rps: 100 }],
    ["도착률 곡선", { ...OPEN, stages: CURVE }, { vus: 0, duration_seconds: 5, target_rps: 100 }],
    [
      "계단",
      { ...OPEN, stages: CURVE, stair: STAIR },
      { vus: 0, duration_seconds: 5, target_rps: 100 },
    ],
    ["VU 곡선", { vus: 0, duration_seconds: 0, vu_stages: CURVE }, { vus: 2, duration_seconds: 5 }],
  ])("%s 예약 → 새 폼의 기본값으로 저장할 수 있다", async (_n, profile, want) => {
    const { user, onSubmit } = renderForm({ profile });
    await user.click(pick("고정"));
    expect((await save(user, onSubmit)).profile).toMatchObject(want);
  });

  it("요청별 예약을 사용자 수 기준으로 바꿔도 저장할 수 있다", async () => {
    const { user, onSubmit } = renderForm({ profile: mixProfile(SAVED) });
    await user.click(pick(ko.loadModel.closedLoop));
    await user.click(pick("고정"));
    const { profile } = await save(user, onSubmit);
    expect(profile).toMatchObject({ vus: 2, duration_seconds: 5 });
  });

  it.each<[string, object]>([
    ["도착률 곡선", { ...OPEN, stages: CURVE }],
    ["VU 곡선", { vus: 0, duration_seconds: 0, vu_stages: CURVE }],
  ])("바꾸지 않은 %s 예약은 vus·실행 시간이 0인 채다", async (_n, profile) => {
    const { user, onSubmit } = renderForm({ profile });
    expect((await save(user, onSubmit)).profile).toMatchObject({ vus: 0, duration_seconds: 0 });
  });

  it.each(["", "0"])("실행 시간을 「%s」로 두면 이유가 보이고 칸이 붉다", async (text) => {
    const { user } = renderForm({ profile: { ...OPEN, duration_seconds: 10, target_rps: 7 } });
    expect(durationBox()).not.toHaveAttribute("aria-invalid", "true");
    await user.clear(durationBox());
    if (text !== "") await user.type(durationBox(), text);
    expect(saveButton()).toBeDisabled();
    expect(blockedList()).toHaveTextContent(LENGTH);
    expect(durationBox()).toHaveAttribute("aria-invalid", "true");
    // 곡선은 이 칸을 쓰지 않는다
    await user.click(pick("곡선"));
    expect(screen.queryByText(LENGTH)).toBeNull();
  });

  it("동시 사용자를 비우면 이유가 보이고 칸이 붉다", async () => {
    const { user } = renderForm({ profile: { vus: 3, duration_seconds: 10 } });
    const vus = screen.getByRole("spinbutton", { name: /^동시 사용자/ });
    await user.clear(vus);
    expect(saveButton()).toBeDisabled();
    expect(blockedList()).toHaveTextContent(VUS);
    expect(vus).toHaveAttribute("aria-invalid", "true");
  });
});

describe("ScheduleForm — 시나리오 think time 적용 여부", () => {
  const FORMS: [string, object][] = [
    ["고정", { ...OPEN, duration_seconds: 10, target_rps: 7 }],
    ["요청별", mixProfile(SAVED)],
    ["곡선", { ...OPEN, stages: CURVE }],
    ["계단", { ...OPEN, stages: CURVE, stair: STAIR }],
  ];
  it.each(FORMS.flatMap(([n, p]) => [false, true, undefined].map((v) => [n, v, p] as const)))(
    "%s: 저장된 값 %s 그대로",
    async (_n, stored, base) => {
      const { user, onSubmit } = renderForm({
        profile: stored === undefined ? base : { ...base, apply_scenario_think_time: stored },
      });
      const { profile } = await save(user, onSubmit);
      expect("apply_scenario_think_time" in profile).toBe(stored !== undefined);
      expect(profile.apply_scenario_think_time).toBe(stored);
    },
  );

  it.each(FORMS)(
    "%s: 다른 시나리오로 바꾸면 싣지 않고, 돌아오면 그대로 싣는다",
    async (_n, base) => {
      for (const stored of [false, true]) {
        const { user, onSubmit } = renderForm({
          profile: { ...base, apply_scenario_think_time: stored },
        });
        const choose = (id: string) => user.selectOptions(screen.getByLabelText("시나리오"), id);
        await choose("s2");
        await waitFor(() => expect(saveButton()).toBeEnabled());
        const moved = await save(user, onSubmit);
        expect(moved.scenario_id).toBe("s2");
        expect("apply_scenario_think_time" in moved.profile).toBe(false);
        await choose("s1");
        await waitFor(() => expect(saveButton()).toBeEnabled());
        const back = await save(user, onSubmit);
        expect(back.scenario_id).toBe("s1");
        expect(back.profile.apply_scenario_think_time).toBe(stored);
        cleanup();
      }
    },
  );

  it("사용자 수 기준으로 바꾸면 싣지 않는다", async () => {
    const { user, onSubmit } = renderForm({
      profile: { ...OPEN, duration_seconds: 10, target_rps: 7, apply_scenario_think_time: false },
    });
    await user.click(pick(ko.loadModel.closedLoop));
    const { profile } = await save(user, onSubmit);
    expect("apply_scenario_think_time" in profile).toBe(false);
  });
});

describe("ScheduleForm — 흐름·데이터셋 안내", () => {
  const FLOWS = "이 방식에서는 흐름 2개를 차례로 똑같이 실행합니다. 흐름마다 같은 횟수로 나갑니다.";
  const SEQUENTIAL =
    "흐름이 둘 이상이면 「순서대로」는 흐름마다 데이터 일부만 되풀이할 수 있습니다. 모든 행을 고르게 쓰려면 「무작위」를 고르세요.";
  const byColumn = (id: string, column: string, policy: DataBinding["policy"]): DataBinding => ({
    dataset_id: id,
    policy,
    mappings: [{ kind: "column", var: column, column }],
  });
  const FIXED = { vus: 0, duration_seconds: 10, target_rps: 7, max_in_flight: 20 };
  const BOUND = [byColumn("D1", "user", "iter_sequential"), byColumn("D2", "item", "per_vu")];

  it("「요청별로 바꾸기」 → 도착률·요청별, 초점은 「요청별」", async () => {
    const { user, onSubmit } = renderForm();
    await user.type(screen.getByLabelText("이름"), "nightly");
    await user.selectOptions(screen.getByLabelText("시나리오"), "s1");
    expect(await screen.findByText(FLOWS)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "요청별로 바꾸기" }));
    expect(screen.queryByText(FLOWS)).toBeNull();
    expect(pick(ko.loadModel.openLoop)).toBeChecked();
    expect(pick("요청별")).toBeChecked();
    expect(pick("요청별")).toHaveFocus();
    sameBytes(await save(user, onSubmit), INITIAL);
  });

  it("흐름이 하나면 두 안내가 없다", async () => {
    scenarios.s1 = scenario("s1", ONE_FLOW);
    const { user, onSubmit } = renderForm({
      profile: { ...FIXED, data_bindings: [BOUND[0]] },
    });
    await screen.findByLabelText(ko.binding.policyLabel);
    expect((await save(user, onSubmit)).profile.data_bindings).toEqual([BOUND[0]]);
    expect(screen.queryByText(/차례로 똑같이 실행합니다/)).toBeNull();
    expect(screen.queryByText(SEQUENTIAL)).toBeNull();
  });

  it.each([
    ["고정", FIXED],
    ["요청별", mixProfile(SAVED)],
  ])("%s: 「무작위로 바꾸기」는 순서대로인 것만 바꾸고 화면도 바뀐다", async (_n, base) => {
    const { user, onSubmit } = renderForm({ profile: { ...base, data_bindings: BOUND } });
    const policies = async () =>
      (await screen.findAllByLabelText(ko.binding.policyLabel)).map(
        (s) => (s as HTMLSelectElement).value,
      );
    expect(await policies()).toEqual(["iter_sequential", "per_vu"]);
    // 데이터셋 칸은 처음 그려질 때 빈 목록을 한 번 알린 뒤 저장된 바인딩을 알린다.
    expect(await screen.findByText(SEQUENTIAL)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "무작위로 바꾸기" }));
    expect(screen.queryByText(SEQUENTIAL)).toBeNull();
    expect(await policies()).toEqual(["iter_random", "per_vu"]);
    const section = screen.getByRole("region", { name: ko.binding.sectionTitle });
    expect(within(section).getAllByRole("button")[0]).toHaveFocus();
    expect((await save(user, onSubmit)).profile.data_bindings).toEqual([
      { ...BOUND[0], policy: "iter_random" },
      BOUND[1],
    ]);
  });

  it("「무작위로 바꾸기」는 정책만 바꾼다 — 「없음」으로 둔 변수와 덜 채운 칸이 그대로다", async () => {
    // user·item에는 시나리오 기본값이 있어 매핑하지 않아도 된다
    scenarios.s1 = scenario(
      "s1",
      race().replace("steps:\n", 'variables:\n  user: "guest"\n  item: "1"\nsteps:\n'),
    );
    const { user, onSubmit } = renderForm({
      profile: { ...mixProfile(SAVED), data_bindings: [BOUND[0]] },
    });
    const source = () => screen.findByLabelText(ko.binding.sourceForAria("user"));
    await user.selectOptions(await source(), "none");
    await user.click(screen.getByRole("button", { name: /데이터셋 추가/ }));
    await user.click(await screen.findByRole("button", { name: "무작위로 바꾸기" }));
    expect(screen.queryByText(SEQUENTIAL)).toBeNull();
    expect(await source()).toHaveValue("none");
    expect(screen.getByRole("button", { name: /바인딩 2.*미설정/ })).toBeInTheDocument();
    expect((await save(user, onSubmit)).profile.data_bindings).toEqual([
      { dataset_id: "D1", policy: "iter_random", mappings: [] },
    ]);
  });
});
