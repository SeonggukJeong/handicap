import { act, render, screen, waitFor, within } from "@testing-library/react";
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
const DATASETS = [dataset("D1", "계정", "user"), dataset("D2", "상품", "item")];

let scenarios: Record<string, () => Promise<Response>>;
const scenario = (id: string, yaml: string) => () =>
  json({ id, name: id, yaml, version: 1, created_at: 1, updated_at: 1, group: null });
const fetchMock = vi.fn();

beforeEach(() => {
  vi.spyOn(schedApi, "previewNext").mockResolvedValue([1]);
  scenarios = { s1: scenario("s1", race()), s2: scenario("s2", ONE_FLOW) };
  fetchMock.mockReset();
  fetchMock.mockImplementation((input: string) => {
    const url = String(input);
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
  return { user: userEvent.setup(), onSubmit };
}

type User = ReturnType<typeof userEvent.setup>;
const pick = (name: string) => screen.getByRole("radio", { name });
const saveButton = () => screen.getByRole("button", { name: "저장" });
const enabledBox = () => screen.getByRole("checkbox", { name: /^활성화/ });
const cell = (name: string) => screen.findByRole("textbox", { name });
const blockedList = () =>
  screen
    .queryAllByRole("status")
    .find((s) => s.textContent?.includes(ko.runDialog.blockedReasonsIntro));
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
    await user.type(screen.getByRole("spinbutton", { name: /^실행 시간/ }), "5"); // 요청별 예약의 고정 칸은 0초
    const { profile } = await save(user, onSubmit);
    expect("request_mix" in profile).toBe(false);
    expect(profile.target_rps).toBe(100);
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
    const off = await save(user, onSubmit);
    expect(off.enabled).toBe(false);
    sameBytes(off, BROKEN);
    // 켜면 막히고 이유가 보인다
    await user.click(enabledBox());
    expect(saveButton()).toBeDisabled();
    expect(blockedList()).toHaveTextContent(BROKEN_REASON);
    // 다시 끄면 저장된다
    await user.click(enabledBox());
    sameBytes(await save(user, onSubmit), BROKEN);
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
      request_mix: INITIAL,
    });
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
