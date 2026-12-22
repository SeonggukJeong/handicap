import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { RunDialog } from "../RunDialog";
import { ko } from "../../../i18n/ko";
import { ProfileSchema } from "../../../api/schemas";
import type { RunPrefill } from "../../../api/runPrefill";
import { mixProfile } from "../../../api/__tests__/requestMixFixtures";

vi.mock("../VuSizingHelper", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../VuSizingHelper")>()),
  VuSizingHelper: () => null,
}));
vi.mock("../SlotSizingHelper", () => ({ SlotSizingHelper: () => null }));
vi.mock("../WorkerSizingHelper", () => ({ WorkerSizingHelper: () => null }));
vi.mock("../../../api/hooks", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../../api/hooks")>();
  return { ...actual, usePoolWorkers: () => ({ data: undefined }) };
});

const BLOCKED =
  "이 설정은 요청별 목표로 실행합니다. 이 화면에서는 아직 고칠 수 없어 저장과 실행을 막았습니다.";

const fetchMock = vi.fn();
const json = (body: unknown, status = 200) =>
  Promise.resolve(
    new Response(JSON.stringify(body), {
      status,
      headers: { "content-type": "application/json" },
    }),
  );

const FIXED = { vus: 0, duration_seconds: 10, target_rps: 7, max_in_flight: 20 };
const PRESETS: Record<string, { name: string; profile: unknown }> = {
  M: { name: "mix", profile: mixProfile() },
  F: { name: "fixed", profile: FIXED },
};
const preset = (id: string) => ({
  id,
  scenario_id: "S1",
  ...PRESETS[id],
  env: {},
  created_at: 1,
  updated_at: 1,
});

beforeEach(() => {
  fetchMock.mockReset();
  fetchMock.mockImplementation((url: string, init?: RequestInit) => {
    const method = init?.method ?? "GET";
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
    const one = url.match(/\/api\/presets\/([MF])$/);
    if (one && method === "GET") return json(preset(one[1]));
    if (url.endsWith("/api/runs") && method === "POST")
      return json(
        {
          id: "R9",
          scenario_id: "S1",
          scenario_yaml: "",
          status: "pending",
          profile: FIXED,
          env: {},
          started_at: null,
          ended_at: null,
          created_at: 1,
        },
        201,
      );
    return json({}, 404);
  });
  vi.stubGlobal("fetch", fetchMock);
});

function renderDialog(initial?: RunPrefill) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={qc}>
      <RunDialog
        scenarioId="S1"
        hasLoop={false}
        scenario={null}
        initial={initial}
        onCreated={vi.fn()}
        onCancel={vi.fn()}
      />
    </QueryClientProvider>,
  );
}

const writes = () =>
  fetchMock.mock.calls.filter(
    ([, i]) => ((i as RequestInit | undefined)?.method ?? "GET") !== "GET",
  );

const runButton = () => screen.getByRole("button", { name: ko.runDialog.run });
const saveButton = () => screen.getByRole("button", { name: "프리셋으로 저장" });

async function expectBlocked(user: ReturnType<typeof userEvent.setup>) {
  expect(await screen.findByRole("alert")).toHaveTextContent(BLOCKED);
  expect(runButton()).toBeDisabled();
  expect(screen.queryByText(ko.runDialog.recommendedNotice)).not.toBeInTheDocument();
  const name = screen.getByLabelText("프리셋 이름");
  await user.clear(name);
  await user.type(name, "brand-new");
  expect(saveButton()).toBeDisabled();
  await user.clear(name);
  await user.type(name, "fixed"); // 있는 이름 = 덮어쓰기
  expect(saveButton()).toBeDisabled();
}

describe("RunDialog — 요청별 목표", () => {
  it("request_mix_blocks_run_and_save: 다시 실행", async () => {
    const user = userEvent.setup();
    renderDialog({ profile: ProfileSchema.parse(mixProfile()), env: {} });
    await user.click(screen.getByRole("radio", { name: "상세" }));
    await expectBlocked(user);
    // 부하 방식을 바꿔도 풀리지 않는다
    await user.click(screen.getByRole("radio", { name: new RegExp("동시 사용자") }));
    expect(screen.getByRole("alert")).toHaveTextContent(BLOCKED);
    expect(runButton()).toBeDisabled();
    expect(saveButton()).toBeDisabled();
    expect(writes()).toEqual([]);
  });

  it("request_mix_blocks_run_and_save: 프리셋 불러오기", async () => {
    const user = userEvent.setup();
    renderDialog();
    await user.click(screen.getByRole("radio", { name: "상세" }));
    await user.selectOptions(await screen.findByLabelText("프리셋 불러오기"), "M");
    expect(await screen.findByRole("alert")).toHaveTextContent(BLOCKED);
    expect(screen.getByRole("button", { name: "이름 변경" })).toBeDisabled();
    await expectBlocked(user);
    expect(writes()).toEqual([]);
  });

  it("막힌 창은 실행 요약에 지어낸 부하를 적지 않는다", async () => {
    const user = userEvent.setup();
    renderDialog({ profile: ProfileSchema.parse(mixProfile()), env: {} });
    // 저장본의 시간이 0이라, 숨기지 않으면 요약은 입력을 고치라는 글이 된다
    expect(document.body.textContent).not.toContain(ko.runDialog.summaryInvalid);
    expect(document.body.textContent).not.toContain(ko.runDialog.summaryWarnOpenSub);
    await user.selectOptions(await screen.findByLabelText("프리셋 불러오기"), "F");
    await waitFor(() =>
      expect(document.body.textContent).toContain(ko.runDialog.summaryOpenSub("20")),
    );
  });

  it("loading_another_preset_lifts_the_block", async () => {
    const user = userEvent.setup();
    renderDialog({ profile: ProfileSchema.parse(mixProfile()), env: {} });
    expect(await screen.findByRole("alert")).toHaveTextContent(BLOCKED);
    expect(screen.queryByText(ko.runDialog.recommendedNotice)).not.toBeInTheDocument();
    await user.selectOptions(await screen.findByLabelText("프리셋 불러오기"), "F");
    await waitFor(() => expect(screen.queryByRole("alert")).not.toBeInTheDocument());
    await waitFor(() => expect(runButton()).toBeEnabled());
    expect(screen.getByText(ko.runDialog.recommendedNotice)).toBeInTheDocument();
    await user.click(runButton());
    await waitFor(() => expect(writes()).toHaveLength(1));
    const body = JSON.parse((writes()[0][1] as RequestInit).body as string);
    expect("request_mix" in body.profile).toBe(false);
    expect(body.profile.target_rps).toBe(7);
  });
});
