import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { MixPreviewState } from "../../../../api/hooks";
import type { RequestMix } from "../../../../api/schemas";
import type { MixDraft } from "../mixDraft";
import { rateText } from "../mixView";
import { MixNotices, MixWarning } from "../MixWarning";
import { Holder } from "./DraftHolder";
import { stepInfo, tableOf } from "./mixDraftFixtures";
import {
  answer,
  exact,
  mixOf,
  planOf,
  RACE_TABLE,
  SHORT,
  SHORT_PLAN,
  SURGE,
  SURGE_PLAN,
  type Plan,
} from "./mixEditorFixtures";

vi.mock("../mixView", async (importOriginal) => {
  const real = await importOriginal<typeof import("../mixView")>();
  return { ...real, rateText: vi.fn(real.rateText) };
});

function show(mix: RequestMix, preview: MixPreviewState, table = RACE_TABLE) {
  let latest!: MixDraft;
  const onButtonGone = vi.fn();
  const view = (p: MixPreviewState) => (
    <Holder mix={mix} table={table} onDraft={(d) => (latest = d)}>
      {(form) => (
        <MixWarning
          form={form}
          preview={p}
          errorId="errors"
          computingId="computing"
          onButtonGone={onButtonGone}
        />
      )}
    </Holder>
  );
  const { rerender, container } = render(view(preview));
  return {
    user: userEvent.setup(),
    draft: () => latest,
    container,
    onButtonGone,
    answerWith: (p: MixPreviewState) => rerender(view(p)),
  };
}
const FIX = "「고치면」 값으로 바꾸기";
const fixButton = () => screen.getByRole("button", { name: FIX });
const texts = (d: MixDraft) => d.points.map((p) => p.cells.map((c) => c.text));

describe("적은 대로 보낼 수 없을 때", () => {
  it("shows nothing when the plan can be sent as written", () => {
    const { container } = show(mixOf(SURGE), answer(SURGE_PLAN));
    expect(container).toBeEmptyDOMElement();
  });

  it("says which points, why, and what would go out — as in the mockup", () => {
    show(mixOf(SHORT), answer(SHORT_PLAN));
    const box = screen.getByRole("status");
    expect([...box.querySelectorAll("p")].map((p) => p.textContent)).toEqual([
      "「마감 1분 전」, 「마감」 시점은 적은 대로 보낼 수 없습니다.",
      "구매하기를 1번 보낼 때마다 배당률 조회가 적어도 1번 나갑니다.",
      "고치지 않아도 실행할 수 있습니다. 그때는 적은 값에 가장 가깝게 보냅니다.",
    ]);
    const rows = within(box)
      .getAllByRole("row")
      .map((r) => [...r.children].map((c) => c.textContent));
    expect(rows).toEqual([
      ["시점", "요청", "적은 값", "그대로 실행하면", "고치면"],
      ["마감 1분 전", "배당률 조회", "100", "125", "150"],
      ["마감 1분 전", "구매하기", "150", "125", "150"],
      ["마감", "배당률 조회", "120", "210", "300"],
      ["마감", "구매하기", "300", "210", "300"],
    ]);
    expect(
      within(box)
        .getAllByText("300")
        .map((e) => e.className.includes("font-bold")),
    ).toEqual([true, false, false]);
    expect(fixButton()).toBeEnabled();
  });

  it("says one or more of several rows must go out more", () => {
    const [first, ...rest] = exact(SHORT);
    const reasons = [{ kind: "tied" as const, short: [0], more: [2, 3] }];
    const plan = planOf(
      [
        {
          ...first,
          actual: [39, 40, 6, 6],
          problem: { reasons, fixed: { values: [40, 40, 6, 6] } },
        },
        ...rest,
      ],
      [],
    );
    show(mixOf(SHORT), answer(plan));
    expect(
      screen.getByText(
        "「경주 목록」을 적은 만큼 보내려면 「구매하기」와 「구매 내역 조회」 가운데 하나 이상이 적은 것보다 더 나가야 합니다.",
      ),
    ).toBeInTheDocument();
  });

  it("stops at eight lines and counts the rest", () => {
    const steps = Array.from({ length: 10 }, (_, k) => stepInfo(`s${k}`, `/r${k}`, [1], `r${k}`));
    const tens = [steps.map(() => 10)];
    const mix = mixOf(tens, {
      rows: steps.map((s) => ({ steps: [{ id: s.id, url: `GET ${s.url}` }] })),
      length_seconds: 600,
    });
    const plan = planOf(
      exact(tens).map((p) => ({
        ...p,
        actual: p.actual.map(() => 5),
        problem: { reasons: [], fixed: { values: p.targets.map(() => 20) } },
      })),
      [],
    );
    show(mix, answer(plan), tableOf(steps));
    expect(screen.getAllByRole("row")).toHaveLength(9);
    expect(screen.getByText("외 2줄")).toBeInTheDocument();
    // 시점이 하나면 부를 이름이 없다.
    expect(screen.getByText("적은 대로 보낼 수 없습니다.")).toBeInTheDocument();
  });

  describe("줄과 시점이 많을 때", () => {
    const ROWS = 40;
    const steps = Array.from({ length: ROWS }, (_, k) => stepInfo(`s${k}`, `/r${k}`, [1], `r${k}`));
    const written = Array.from({ length: 20 }, (_, i) => steps.map((_, k) => 10 + i + k / 7));
    const mix: RequestMix = {
      entry: "rate",
      rows: steps.map((s) => ({ steps: [{ id: s.id, url: `GET ${s.url}` }] })),
      points: written.map((values, i) => ({ name: `p${i}`, at_seconds: i * 10, values })),
      repeat: 1,
    };
    const planWith = (fixed: (v: number, n: number) => number): Plan =>
      planOf(
        written.map((targets, i) => ({
          name: "",
          at_seconds: i * 10,
          targets,
          actual: targets,
          starts: [],
          problem: {
            reasons: [],
            fixed: { values: targets.map((v, k) => fixed(v, i * ROWS + k)) },
          },
        })),
        [],
      );

    it("does not write out values that are the same", () => {
      vi.mocked(rateText).mockClear();
      show(mix, answer(planWith((v) => v)), tableOf(steps));
      expect(screen.getByRole("status")).toBeInTheDocument();
      expect(screen.queryByRole("table")).toBeNull();
      expect(rateText).not.toHaveBeenCalled();
    });

    it("still leaves out values that differ but read the same", () => {
      // 일곱에 하나는 글자까지 다르고, 나머지는 글자가 같을 만큼만 다르다
      const plan = planWith((v, n) => (n % 7 === 3 ? v + 5 : v + 1e-9));
      show(mix, answer(plan), tableOf(steps));
      const want = plan.points.flatMap((p, i) =>
        p.targets.flatMap((v, k) => {
          const fixed = p.problem!.fixed.values[k];
          return rateText(fixed) === rateText(v)
            ? []
            : [[`p${i}`, `r${k}`, rateText(v), rateText(v), rateText(fixed)]];
        }),
      );
      expect(want.length).toBeGreaterThan(100);
      const rows = screen.getAllByRole("row").slice(1);
      expect(rows.map((r) => [...r.children].map((c) => c.textContent))).toEqual(want.slice(0, 8));
      expect(screen.getByText(`외 ${want.length - 8}줄`)).toBeInTheDocument();
    });
  });

  it("names three points and counts the rest", () => {
    const plan = planOf(
      exact(SHORT).map((p) => ({
        ...p,
        problem: { reasons: [], fixed: { values: p.targets } },
      })),
      [],
    );
    show(mixOf(SHORT), answer(plan));
    expect(
      screen.getByText(
        "「발매 시작」, 「마감 5분 전」, 「마감 1분 전」 외 2개 시점은 적은 대로 보낼 수 없습니다.",
      ),
    ).toBeInTheDocument();
  });

  it("fix_waits_for_a_fresh_answer", async () => {
    const { user, draft, answerWith, onButtonGone } = show(
      mixOf(SHORT),
      answer(SHORT_PLAN, { fresh: false, pending: true }),
    );
    expect(fixButton()).toBeDisabled();
    await user.click(fixButton());
    expect(texts(draft())[3]).toEqual(["40", "120", "300", "80"]);

    answerWith(answer(SHORT_PLAN));
    expect(fixButton()).toBeEnabled();
    await user.click(fixButton());
    expect(texts(draft())).toEqual([
      ["40", "40", "5", "5"],
      ["40", "60", "20", "10"],
      ["40", "150", "150", "40"],
      ["40", "300", "300", "80"],
      ["40", "30", "0", "60"],
    ]);
    expect(onButtonGone).toHaveBeenCalledTimes(1);
  });

  it("does not offer a fix that goes over the limit", () => {
    const values = [[600_000, 0, 300_000, 0]];
    const plan = planOf(
      exact(values).map((p) => ({
        ...p,
        actual: [600_000, 150_000, 150_000, 0],
        problem: { reasons: [], fixed: { values: [600_000, 300_000, 300_000, 0] } },
      })),
      [],
    );
    show(mixOf(values, { length_seconds: 600 }), answer(plan));
    expect(fixButton()).toBeDisabled();
    expect(fixButton()).toHaveAccessibleDescription(
      "고친 값의 합이 1,000,000을 넘어 넣을 수 없습니다. 적은 값을 줄이세요.",
    );
  });

  const heavy = (written: number[], actual: number[]): Plan =>
    planOf(
      exact(SHORT).map((p, i) =>
        i === 3
          ? {
              ...p,
              targets: written,
              actual,
              problem: { reasons: [], fixed: { values: actual } },
            }
          : p,
      ),
      [],
    );

  it("says first how much more than written goes out", () => {
    show(mixOf(SHORT), answer(heavy([100, 0, 0, 0], [100, 650, 0, 0])));
    expect(screen.getByRole("status").querySelector("p")).toHaveTextContent(
      "「마감」 시점은 적은 합 100 RPS보다 많은 750 RPS가 나갑니다(7.5배).",
    );
  });

  it("leaves out the ratio when nothing was written", () => {
    show(mixOf(SHORT), answer(heavy([0, 0, 0, 0], [0, 50, 0, 0])));
    expect(
      screen.getByText("「마감」 시점은 적은 합 0 RPS보다 많은 50 RPS가 나갑니다."),
    ).toBeInTheDocument();
  });
});

describe("서버가 거절했거나 답이 없을 때", () => {
  it("shows the server's own words in red", () => {
    show(mixOf(SHORT), answer(null, { failure: { kind: "rejected", text: "서버 글 그대로" } }));
    const box = screen.getByRole("alert");
    expect(box).toHaveTextContent(/^서버 글 그대로$/);
    expect(box).toHaveClass("bg-red-50");
  });

  it("says it could not check and lets the person ask again", async () => {
    const retry = vi.fn();
    const { user, onButtonGone } = show(
      mixOf(SHORT),
      answer(null, { failure: { kind: "unknown" }, retry }),
    );
    expect(screen.getByRole("status")).toHaveTextContent(
      "적은 대로 보낼 수 있는지 확인하지 못했습니다. 실행은 할 수 있습니다.",
    );
    await user.click(screen.getByRole("button", { name: "다시 확인" }));
    expect(retry).toHaveBeenCalledTimes(1);
    expect(onButtonGone).toHaveBeenCalledTimes(1);
  });
});

describe("오류", () => {
  it("lists three with the request names and counts the rest", () => {
    const mix = mixOf(SURGE.slice(0, 2));
    mix.points[0].values = [-1, -1, -1, -1];
    mix.points[1].values = [40, -1, 20, 10];
    show(mix, answer(null));
    const box = screen.getByRole("alert");
    expect(box).toHaveAttribute("id", "errors");
    expect([...box.querySelectorAll("p")].map((p) => p.textContent)).toEqual([
      "「발매 시작」 시점의 「경주 목록」 값을 0에서 1,000,000 사이의 수로 적으세요.",
      "「발매 시작」 시점의 「배당률 조회」 값을 0에서 1,000,000 사이의 수로 적으세요.",
      "「발매 시작」 시점의 「구매하기」 값을 0에서 1,000,000 사이의 수로 적으세요. 외 2개",
    ]);
  });
});

describe("MixNotices", () => {
  it("shows nothing without notices", () => {
    const { container } = render(<MixNotices notices={[]} />);
    expect(container).toBeEmptyDOMElement();
  });

  it("lists every notice, the same words twice included", () => {
    render(<MixNotices notices={["가", "나", "나"]} />);
    expect(screen.getByRole("status")).toHaveTextContent(
      "저장한 뒤 시나리오가 바뀌어 목표를 맞췄습니다.",
    );
    expect(screen.getAllByRole("listitem").map((e) => e.textContent)).toEqual(["가", "나", "나"]);
    expect(screen.getByRole("list")).not.toHaveAttribute("tabindex");
  });

  it("scrolls by keyboard past eight notices", () => {
    render(<MixNotices notices={Array.from({ length: 9 }, (_, i) => `알림 ${i}`)} />);
    const list = screen.getByRole("list");
    expect(list).toHaveAttribute("tabindex", "0");
    expect(list).toHaveClass("max-h-48", "overflow-y-auto");
    expect(screen.getAllByRole("listitem")).toHaveLength(9);
  });
});
