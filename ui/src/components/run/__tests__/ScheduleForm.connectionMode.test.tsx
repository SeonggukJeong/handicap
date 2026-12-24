import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { ScheduleForm } from "../ScheduleForm";
import * as schedApi from "../../../api/schedules";
import type { ScheduleInput } from "../../../api/schedules";
import type { PoolWorkerSummary, PoolWorkersResponse } from "../../../api/pool";
import { ProfileSchema } from "../../../api/schemas";
import { ko } from "../../../i18n/ko";

let pool: PoolWorkersResponse | undefined;
vi.mock("../../../api/hooks", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../../api/hooks")>();
  return { ...actual, usePoolWorkers: () => ({ data: pool }) };
});

const REUSE = ko.connectionMode.reuse.title;
const FRESH = ko.connectionMode.perIteration.title;

const yaml = (headers: string) =>
  `version: 1\nname: t\nsteps:\n  - { id: "01HX0000000000000000000003", name: "주문 생성", type: http, request: { method: GET, url: "http://h/x"${headers} }, assert: [] }\n`;
const SCENARIOS: Record<string, string> = {
  s1: yaml(""),
  s2: yaml(", headers: { Connection: close }"),
};

const json = (body: unknown, status = 200) =>
  Promise.resolve(
    new Response(JSON.stringify(body), {
      status,
      headers: { "content-type": "application/json" },
    }),
  );

beforeEach(() => {
  pool = undefined;
  vi.spyOn(schedApi, "previewNext").mockResolvedValue([1]);
  vi.stubGlobal(
    "fetch",
    vi.fn().mockImplementation((input: string) => {
      const url = String(input);
      const one = url.match(/\/api\/scenarios\/(s\d)$/);
      if (one) {
        return json({
          id: one[1],
          name: one[1],
          yaml: SCENARIOS[one[1]],
          version: 1,
          created_at: 1,
          updated_at: 1,
          group: null,
        });
      }
      if (url.endsWith("/api/datasets")) return json({ datasets: [] });
      return json({}, 404);
    }),
  );
});

function renderForm(savedProfile?: Record<string, unknown>) {
  const onSubmit = vi.fn<(input: ScheduleInput) => void>();
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={qc}>
      <ScheduleForm
        scenarioOptions={[
          { id: "s1", name: "하나" },
          { id: "s2", name: "둘" },
        ]}
        onSubmit={onSubmit}
        submitting={false}
        initial={
          savedProfile && {
            name: "nightly",
            scenario_id: "s1",
            profile: ProfileSchema.parse(savedProfile),
            env: {},
            trigger: { kind: "cron", cron_expr: "0 2 * * *" },
            enabled: true,
          }
        }
      />
    </QueryClientProvider>,
  );
  return { user: userEvent.setup(), onSubmit };
}

const radio = (name: string) => screen.getByRole("radio", { name });
const saveButton = () => screen.getByRole("button", { name: "저장" });
const closeAlert = () => screen.queryByText(ko.connectionMode.closeHeader);
const CLOSED = { vus: 2, duration_seconds: 5 };

async function save({ user, onSubmit }: ReturnType<typeof renderForm>) {
  await waitFor(() => expect(saveButton()).toBeEnabled());
  await user.click(saveButton());
  expect(onSubmit).toHaveBeenCalledTimes(1);
  return onSubmit.mock.calls[0][0];
}

describe("ScheduleForm — 연결 방식 절", () => {
  it("시나리오를 고르기 전에도 절이 있고 이어 쓰기를 고른다", () => {
    renderForm();
    const group = screen.getByRole("group", { name: ko.connectionMode.title });
    expect(group).toContainElement(radio(REUSE));
    expect(group).toContainElement(radio(FRESH));
    expect(radio(REUSE)).toBeChecked();
    expect(radio(FRESH)).not.toBeChecked();
    expect(closeAlert()).toBeNull();
  });

  it("둘째를 고르고 저장하면 per_iteration을 보낸다", async () => {
    const form = renderForm();
    await form.user.type(screen.getByLabelText("이름"), "nightly");
    await form.user.selectOptions(screen.getByLabelText("시나리오"), "s1");
    await form.user.click(radio(FRESH));
    expect((await save(form)).profile.connection_mode).toBe("per_iteration");
  });

  it("방식이 없는 저장된 스케줄은 그대로 저장하면 reuse를 보낸다", async () => {
    const form = renderForm(CLOSED);
    expect(radio(REUSE)).toBeChecked();
    expect((await save(form)).profile.connection_mode).toBe("reuse");
  });

  it("저장된 per_iteration은 둘째로 열리고 시나리오를 바꿔도 그대로다", async () => {
    const form = renderForm({ ...CLOSED, connection_mode: "per_iteration" });
    expect(radio(FRESH)).toBeChecked();
    await form.user.selectOptions(screen.getByLabelText("시나리오"), "s2");
    expect(radio(FRESH)).toBeChecked();
    expect((await save(form)).profile.connection_mode).toBe("per_iteration");
  });

  it("Connection: close 스텝이 있으면 알리고 저장은 막지 않는다", async () => {
    const { user } = renderForm();
    await user.type(screen.getByLabelText("이름"), "nightly");
    await user.selectOptions(screen.getByLabelText("시나리오"), "s2");
    expect(await screen.findByText(ko.connectionMode.closeHeader)).toBeInTheDocument();
    expect(screen.getByText(ko.connectionMode.closeStepsLabel).parentElement).toHaveTextContent(
      "주문 생성",
    );
    await waitFor(() => expect(saveButton()).toBeEnabled());
  });
});

const busyWorker = (n: number): PoolWorkerSummary => ({
  worker_id: `w${n}`,
  hostname: `host-${n}`,
  capacity_vus: 1000,
  busy: true,
  run_id: "R0",
  last_seen_secs_ago: 0,
  drained: false,
  capacity_override: null,
  label: null,
  stable: true,
});

describe("ScheduleForm — 포트 경고", () => {
  it("실행 중인 부하 PC도 나누는 수에 넣는다", async () => {
    pool = {
      pool_mode: true,
      workers: [busyWorker(1), busyWorker(2)],
      heartbeat_interval_seconds: 5,
      stale_timeout_seconds: 15,
    };
    const { user } = renderForm({
      vus: 0,
      duration_seconds: 3600,
      target_rps: 100,
      max_in_flight: 200,
      connection_mode: "per_iteration",
    });
    const warning = () => screen.queryByText(ko.connectionMode.portWarnTitle);
    expect(warning()).toBeNull();

    const target = screen.getByRole("spinbutton", { name: ko.loadModel.targetRps });
    await user.clear(target);
    await user.type(target, "200");
    expect(warning()?.parentElement).toHaveTextContent("부하 PC 2대 기준");
    expect(warning()?.parentElement).toHaveTextContent("최대 24,000개");
  });
});
