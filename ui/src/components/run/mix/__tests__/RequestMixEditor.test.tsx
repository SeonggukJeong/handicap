import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { useRequestMixPreview, type MixPreviewState } from "../../../../api/hooks";
import type { RequestMix } from "../../../../api/schemas";
import { draftShapeKey, type MixDraft } from "../mixDraft";
import { useMixErrorBoxId } from "../mixErrorBox";
import type { MixTable } from "../mixTable";
import { RequestMixEditor } from "../RequestMixEditor";
import type { MixForm } from "../useMixForm";
import { Holder } from "./DraftHolder";
import { flowOf, stepInfo, tableOf } from "./mixDraftFixtures";
import {
  answer,
  mixOf,
  RACE_TABLE,
  SHORT,
  SHORT_PLAN,
  SURGE,
  SURGE_PLAN,
} from "./mixEditorFixtures";

function show(
  mix: RequestMix,
  preview: MixPreviewState = answer(null),
  table: MixTable = RACE_TABLE,
  extra: Partial<MixForm> = {},
) {
  let latest!: MixDraft;
  let config: MixForm["config"] = null;
  render(
    <Holder mix={mix} table={table} extra={extra} onDraft={(d) => (latest = d)}>
      {(form) => {
        config = form.config;
        return (
          <RequestMixEditor form={form} preview={preview} chart={<div>그림 자리</div>}>
            <div>흐름 자리</div>
          </RequestMixEditor>
        );
      }}
    </Holder>,
  );
  return { user: userEvent.setup(), draft: () => latest, config: () => config };
}
const entry = () => screen.getByRole("radiogroup", { name: "적는 방식" });
const byShare = () => within(entry()).getByRole("radio", { name: "전체 RPS와 비율로" });
const byRate = () => within(entry()).getByRole("radio", { name: "요청별 횟수로" });

describe("RequestMixEditor", () => {
  it("puts notices, the chart, the table and the rest in the mockup's order", () => {
    show(mixOf(SURGE), answer(SURGE_PLAN), RACE_TABLE, { notices: ["바뀐 것"] });
    const order = [
      screen.getByText("바뀐 것"),
      screen.getByText("그림 자리"),
      screen.getByRole("heading", { name: "얼마나 보낼지 적기" }),
      screen.getByRole("table"),
      screen.getByText(/^흐름에서 뒤에 있는 요청은/),
      screen.getByText("흐름 자리"),
    ];
    order.slice(1).forEach((el, i) => {
      expect(order[i].compareDocumentPosition(el) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    });
  });

  it("shows only the errors when the stored settings are too big to open", () => {
    const over = (extra: Partial<MixForm>) => {
      const { container, unmount } = render(
        <Holder
          mix={mixOf(SURGE)}
          extra={{
            draft: null,
            errors: [{ kind: "too_many_rows" }, { kind: "too_many_points" }],
            config: null,
            ...extra,
          }}
        >
          {(form) => (
            <RequestMixEditor
              form={form}
              preview={answer(null)}
              chart={<div>그림 자리</div>}
              errorNote="저장된 값은 그대로입니다."
            >
              <div>흐름 자리</div>
            </RequestMixEditor>
          )}
        </Holder>,
      );
      const box = screen.getByRole("alert");
      expect(box).toHaveTextContent("요청이 200가지를 넘어 이 방식으로 실행할 수 없습니다.");
      expect(box).toHaveTextContent("시점이 100개를 넘어 이 방식으로 실행할 수 없습니다.");
      expect(screen.getByText("저장된 값은 그대로입니다.")).toBeInTheDocument();
      expect(container.querySelector("table")).toBeNull();
      expect(screen.queryByText("그림 자리")).toBeNull();
      expect(screen.queryByRole("status")).toBeNull();
      unmount();
    };
    over({});
    over({ state: "no_scenario", table: null });
  });

  describe("around 200 rows", () => {
    const TOO_MANY = "요청이 200가지를 넘어 이 방식으로 실행할 수 없습니다.";
    /** 앞의 둘은 쿼리만 다른 주소라 합칠 수 있다. */
    const steps = Array.from({ length: 201 }, (_, i) =>
      stepInfo(`S${i}`, i < 2 ? `/same?p=${i}` : `/${i}`, [1]),
    );
    const saved = (s: { id: string; url: string }) => ({ id: s.id, url: `GET ${s.url}` });
    const open = (rows: RequestMix["rows"]) =>
      show(mixOf([rows.map(() => 1)], { rows, length_seconds: 60 }), answer(null), tableOf(steps));

    it("201 rows can be brought back to 200 by merging two of them", async () => {
      const { user, draft, config } = open(steps.map((s) => ({ steps: [saved(s)] })));
      expect(screen.getByRole("alert")).toHaveTextContent(TOO_MANY);
      expect(config()).toBeNull();
      await user.click(screen.getByRole("button", { name: "「S1」과 하나로 합치기" }));
      expect(draft().rows).toHaveLength(200);
      expect(screen.queryByRole("alert")).toBeNull();
      expect(config()?.rows).toHaveLength(200);
    });

    it("splitting a merged row at 200 rows keeps the table so it can be merged again", async () => {
      const [a, b, ...rest] = steps;
      const { user, draft, config } = open([
        { steps: [saved(a), saved(b)] },
        ...rest.map((s) => ({ steps: [saved(s)] })),
      ]);
      expect(screen.queryByRole("alert")).toBeNull();
      await user.click(screen.getByRole("button", { name: "S0 나누기" }));
      expect(draft().rows).toHaveLength(201);
      expect(screen.getByRole("alert")).toHaveTextContent(TOO_MANY);
      expect(screen.getByRole("table")).toBeInTheDocument();
      await user.click(screen.getByRole("button", { name: "「S1」과 하나로 합치기" }));
      expect(draft().rows).toHaveLength(200);
      expect(screen.queryByRole("alert")).toBeNull();
      expect(config()?.rows).toHaveLength(200);
    });
  });

  it("switches how the numbers are written without changing the amounts", async () => {
    const { user, draft } = show(mixOf([[40, 40, 5, 5]], { length_seconds: 600 }));
    expect(
      screen.getByText(
        "요청별로 초당 몇 번 보낼지 적습니다. 시간에 따라 바꾸려면 시점을 추가하세요.",
      ),
    ).toBeInTheDocument();
    await user.click(byShare());
    expect(draft().entry).toBe("share");
    expect(draft().points[0].total.text).toBe("90");
    expect(
      screen.getByText(
        "전체 RPS를 적고 요청별로 비율을 나눕니다. 비율 칸에는 %나 건수 중 편한 것을 적으세요. 시간에 따라 바꾸려면 시점을 추가하세요.",
      ),
    ).toBeInTheDocument();
  });

  it("says the points are joined when there are several", () => {
    show(mixOf(SURGE));
    expect(
      screen.getByText(
        "요청별로 초당 몇 번 보낼지 적습니다. 시점과 시점 사이는 조금씩 늘거나 줄어듭니다.",
      ),
    ).toBeInTheDocument();
  });

  it("locks the other way of writing until the red cells are fixed", async () => {
    const { user } = show(mixOf(SURGE));
    const reason = "빨간 칸을 먼저 고치면 바꿀 수 있습니다.";
    expect(screen.queryByText(reason)).toBeNull();
    expect(entry()).not.toHaveAttribute("aria-describedby");
    const cell = screen.getByRole("textbox", { name: "구매하기 마감" });
    await user.type(cell, "x");
    expect(byShare()).toBeDisabled();
    expect(byRate()).toBeEnabled();
    expect(screen.getByText(reason)).toBeVisible();
    expect(entry()).toHaveAccessibleDescription(reason);
    await user.type(cell, "{Backspace}");
    expect(byShare()).toBeEnabled();
  });

  it("has no choice of writing when nothing can be counted", () => {
    const table: MixTable = {
      ...tableOf([{ ...stepInfo("a", "/a", []), counts: null, uncounted: "if" }]),
      flows: [flowOf("대기", true)],
    };
    show(mixOf([[5]], { rows: [{ flow: "대기" }], length_seconds: 60 }), answer(null), table);
    expect(screen.queryByRole("radiogroup")).toBeNull();
    expect(screen.queryByText("합계")).toBeNull();
    expect(
      screen.getByText(
        "흐름을 초당 몇 번 시작할지 적습니다. 시간에 따라 바꾸려면 시점을 추가하세요.",
      ),
    ).toBeInTheDocument();
  });

  it("says it is working next to the title", () => {
    show(mixOf(SHORT), answer(SHORT_PLAN, { fresh: false, pending: true }));
    expect(
      screen.getByRole("heading", { name: "얼마나 보낼지 적기" }).parentElement,
    ).toHaveTextContent("얼마나 보낼지 적기계산 중…");
    const fix = screen.getByRole("button", { name: "「고치면」 값으로 바꾸기" });
    expect(fix).toBeDisabled();
    expect(fix).toHaveAccessibleDescription("계산 중…");
  });

  it("lets a field in the chart box point at the error box", () => {
    const Field = () => <input aria-label="반복" aria-describedby={useMixErrorBoxId()} />;
    render(
      <Holder mix={mixOf(SURGE, { repeat: 0 })}>
        {(form) => <RequestMixEditor form={form} preview={answer(null)} chart={<Field />} />}
      </Holder>,
    );
    expect(screen.getByRole("textbox", { name: "반복" })).toHaveAccessibleDescription(
      "반복은 1에서 1,000 사이의 정수로 적으세요.",
    );
  });

  describe("when the check got no answer", () => {
    afterEach(() => vi.unstubAllGlobals());

    function Asking({ form }: { form: MixForm }) {
      const preview = useRequestMixPreview("S", form.config, draftShapeKey(form.draft!), "t");
      return <RequestMixEditor form={form} preview={preview} chart={null} />;
    }

    it("keeps the focus in the editor after asking again", async () => {
      const fetch = vi
        .fn()
        .mockRejectedValueOnce(new TypeError("Failed to fetch"))
        .mockReturnValue(new Promise(() => {}));
      vi.stubGlobal("fetch", fetch);
      const user = userEvent.setup();
      render(
        <QueryClientProvider client={new QueryClient()}>
          <Holder mix={mixOf(SURGE)}>{(form) => <Asking form={form} />}</Holder>
        </QueryClientProvider>,
      );
      await user.click(await screen.findByRole("button", { name: "다시 확인" }));
      await waitFor(() => expect(screen.queryByRole("button", { name: "다시 확인" })).toBeNull());
      expect(fetch).toHaveBeenCalledTimes(2);
      expect(screen.getByRole("heading", { name: "얼마나 보낼지 적기" })).toHaveFocus();
    });
  });

  it("puts the fixed values in the cells and keeps the focus in the editor", async () => {
    const { user } = show(mixOf(SHORT), answer(SHORT_PLAN));
    await user.click(screen.getByRole("button", { name: "「고치면」 값으로 바꾸기" }));
    expect(screen.getByRole("textbox", { name: "배당률 조회 마감" })).toHaveValue("300");
    expect(screen.getByRole("textbox", { name: "배당률 조회 마감 5분 전" })).toHaveValue("60");
    expect(screen.getByRole("heading", { name: "얼마나 보낼지 적기" })).toHaveFocus();
  });

  it("lists the requests that cannot have a target, with the reason", () => {
    const uncounted = (id: string, name: string, why: "if" | "while" | "never") => ({
      ...stepInfo(id, `{{base}}/${id}`, [], name),
      counts: null,
      uncounted: why,
    });
    const table: MixTable = {
      ...RACE_TABLE,
      steps: [
        ...RACE_TABLE.steps,
        uncounted("stock", "재고 확인", "if"),
        uncounted("queue", "대기 순번 조회", "while"),
        uncounted("banner", "옛 배너", "never"),
      ],
    };
    show(mixOf(SURGE), answer(null), table);
    const list = screen.getByRole("list", { name: "목표를 적을 수 없는 요청 3개" });
    expect(
      within(list)
        .getAllByRole("listitem")
        .map((e) => e.textContent),
    ).toEqual([
      "재고 확인 GET {{base}}/stock — 조건(if) 안에 있어 나가는 횟수가 그때마다 달라집니다.",
      "대기 순번 조회 GET {{base}}/queue — 조건 반복 안에 있어 나가는 횟수가 그때마다 달라집니다.",
      "옛 배너 GET {{base}}/banner — 반복 횟수가 0이라 나가지 않습니다.",
    ]);
  });

  it("leaves out direction characters so the reason after a name reads as written", () => {
    const step = { ...stepInfo("q", "/q\u202E1", [1], "대기\u202E 12"), counts: null };
    show(mixOf(SURGE), answer(null), {
      ...RACE_TABLE,
      steps: [...RACE_TABLE.steps, { ...step, uncounted: "never" }],
    });
    expect(
      within(screen.getByRole("list", { name: "목표를 적을 수 없는 요청 1개" })).getByRole(
        "listitem",
      ).textContent,
    ).toBe("대기 12 GET /q1 — 반복 횟수가 0이라 나가지 않습니다.");
  });

  it("shows only the reason when the scenario has no step to send", () => {
    const table = tableOf([], [flowOf(null, true)]);
    show(mixOf([[]], { rows: [], length_seconds: 60 }), answer(null), table);
    expect(screen.queryByRole("table")).toBeNull();
    expect(screen.getByRole("alert")).toHaveTextContent(
      "본 스텝이 없는 시나리오는 요청별 목표로 실행할 수 없습니다.",
    );
  });

  describe("without a readable scenario", () => {
    const none = { draft: null, table: null, errors: [] };
    const KEPT =
      "시나리오를 읽지 못해 요청별 목표를 고칠 수 없습니다. 저장된 설정 그대로 실행합니다.";

    it("says the saved plan runs as it is", () => {
      show(mixOf(SURGE), answer(null), RACE_TABLE, { ...none, state: "no_scenario" });
      expect(screen.getByRole("status")).toHaveTextContent(KEPT);
      expect(screen.queryByRole("table")).toBeNull();
      expect(screen.queryByText("그림 자리")).toBeNull();
    });

    it("does not promise a run when nothing is saved", () => {
      show(mixOf(SURGE), answer(null), RACE_TABLE, { ...none, state: "no_scenario", config: null });
      expect(screen.getByRole("status")).toHaveTextContent(
        /^시나리오를 읽지 못해 요청별 목표를 적을 수 없습니다\.$/,
      );
    });

    it("asks for a scenario when none is picked", () => {
      show(mixOf(SURGE), answer(null), RACE_TABLE, { ...none, state: "unpicked", config: null });
      expect(screen.getByText("시나리오를 먼저 고르세요.")).toBeInTheDocument();
      expect(screen.queryByRole("status")).toBeNull();
    });

    it("says it is reading", () => {
      show(mixOf(SURGE), answer(null), RACE_TABLE, { ...none, state: "loading" });
      expect(screen.getByText("시나리오를 읽는 중…")).toBeInTheDocument();
      expect(screen.queryByText(KEPT)).toBeNull();
    });
  });
});
