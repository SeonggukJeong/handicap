import { act, renderHook } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { RequestMix } from "../../../../api/schemas";
import type { Scenario, Step } from "../../../../scenario/model";
import { setCell, sortPoints } from "../mixDraft";
import { useMixForm } from "../useMixForm";

const http = (id: string, url: string) => ({
  id,
  name: id,
  type: "http" as const,
  request: { method: "GET" as const, url, headers: {} },
  assert: [],
  extract: [],
});
const scenarioOf = (...steps: unknown[]): Scenario =>
  ({
    version: 1,
    name: "t",
    cookie_jar: "auto",
    variables: {},
    steps: steps as Step[],
  }) as Scenario;

const ONE = scenarioOf(http("A", "/a"));
const TWO = scenarioOf(http("A", "/a"), http("B", "/b"));
const SAVED: RequestMix = {
  entry: "rate",
  rows: [{ steps: [{ id: "A", url: "GET /a" }] }, { steps: [{ id: "B", url: "GET /b" }] }],
  points: [{ name: "", at_seconds: 0, values: [3, 4] }],
  repeat: 1,
  length_seconds: 60,
};

type Props = { scenario: Scenario | null; loading?: boolean };

const render = (scenario: Scenario | null, saved: RequestMix | null, loading?: boolean) =>
  renderHook((p: Props) => useMixForm(p.scenario, saved, p.loading), {
    initialProps: { scenario, loading } as Props,
  });

describe("useMixForm", () => {
  it("fits_the_saved_mix_once_the_scenario_arrives", () => {
    const { result, rerender } = render(null, SAVED, true);
    expect(result.current.state).toBe("loading");
    expect(result.current.draft).toBeNull();
    expect(result.current.config).toBe(SAVED);
    rerender({ scenario: ONE, loading: false });
    expect(result.current.state).toBe("ready");
    expect(result.current.draft?.rows).toHaveLength(1);
    expect(result.current.notices).toHaveLength(1);
    expect(result.current.config?.points[0].values).toEqual([3]);
    expect(result.current.touched).toBe(false);
    const draft = result.current.draft;
    rerender({ scenario: ONE, loading: false });
    expect(result.current.draft).toBe(draft);
    expect(result.current.notices).toHaveLength(1);
  });

  it("unreadable_scenario_keeps_the_stored_value_only_while_untouched", () => {
    const { result, rerender } = render(ONE, null);
    act(() => result.current.reset(result.current.config));
    const stored = result.current.saved;
    rerender({ scenario: null, loading: false });
    expect(result.current.config).toBe(stored);
    rerender({ scenario: ONE, loading: false });
    act(() => result.current.edit((d) => ({ ...d, repeat: "3" })));
    expect(result.current.config?.repeat).toBe(3);
    rerender({ scenario: null, loading: false });
    expect(result.current.touched).toBe(true);
    expect(result.current.config).toBeNull();
    rerender({ scenario: ONE, loading: false });
    expect(result.current.config?.repeat).toBe(3);
  });

  it("without_scenario", () => {
    const { result } = render(null, null);
    expect(result.current.state).toBe("no_scenario");
    expect(result.current.config).toBeNull();
    act(() => result.current.edit((d) => d));
    expect(result.current.touched).toBe(false);
  });

  it("untouched_new_form_starts_from_the_first_values", () => {
    const { result, rerender } = render(ONE, null);
    expect(result.current.config?.points[0].values).toEqual([100]);
    act(() => result.current.edit((d) => sortPoints(d)));
    expect(result.current.touched).toBe(false);
    rerender({ scenario: TWO });
    expect(result.current.config?.points[0].values).toEqual([50, 50]);
    expect(result.current.notices).toEqual([]);
  });

  it("edited_draft_is_fitted_to_a_changed_scenario", () => {
    const { result, rerender } = render(ONE, null);
    act(() => result.current.edit((d) => setCell(d, 0, 0, "abc")));
    expect(result.current.touched).toBe(true);
    expect(result.current.errors).toContainEqual({ kind: "cell", point: 0, row: 0 });
    expect(result.current.config).toBeNull();
    rerender({ scenario: TWO });
    expect(result.current.draft?.points[0].cells[0].text).toBe("abc");
    expect(result.current.draft?.rows).toHaveLength(2);
    expect(result.current.notices).toHaveLength(1);
    act(() => result.current.edit((d) => setCell(d, 0, 0, "5")));
    expect(result.current.notices).toHaveLength(1);
    act(() => result.current.reset(null));
    expect(result.current.notices).toEqual([]);
    expect(result.current.touched).toBe(false);
    expect(result.current.config?.points[0].values).toEqual([50, 50]);
  });

  it("same_text_for_two_steps_stays_twice", () => {
    const named = (id: string, url: string) => ({ ...http(id, url), name: "조회" });
    const both = scenarioOf(http("A", "/a"), named("B", "/b"), named("C", "/c"));
    const { result, rerender } = render(ONE, null);
    act(() => result.current.edit((d) => setCell(d, 0, 0, "5")));
    rerender({ scenario: both });
    expect(result.current.notices).toHaveLength(2);
  });

  it("a_second_removal_is_told_again", () => {
    // 횟수 방식으로 — 초당 횟수가 그대로 알림에 나온다
    const { result, rerender } = render(TWO, {
      ...SAVED,
      points: [{ name: "", at_seconds: 0, values: [3, 1] }],
    });
    const typeTarget = () => act(() => result.current.edit((d) => setCell(d, 0, 1, "4")));
    typeTarget();
    rerender({ scenario: ONE });
    act(() => result.current.edit((d) => setCell(d, 0, 0, "7")));
    rerender({ scenario: TWO });
    typeTarget();
    rerender({ scenario: ONE });
    const gone = "「GET /b」(이)가 시나리오에서 없어져 뺐습니다. 목표는 초당 4번이었습니다.";
    expect(result.current.notices).toEqual([
      gone.replace("(이)가", "가"),
      "「B」(이)가 새로 생겼습니다. 목표 0으로 넣었습니다.",
      gone.replace("(이)가", "가"),
    ]);
  });

  it("notices_stay_after_an_edit_and_reset_takes_the_given_config", () => {
    const { result } = render(ONE, SAVED);
    act(() => result.current.edit((d) => setCell(d, 0, 0, "9")));
    expect(result.current.notices).toHaveLength(1);
    expect(result.current.config?.points[0].values).toEqual([9]);
    act(() =>
      result.current.reset({
        ...SAVED,
        rows: [SAVED.rows[0]],
        points: [{ name: "", at_seconds: 0, values: [8] }],
      }),
    );
    expect(result.current.notices).toEqual([]);
    expect(result.current.config?.points[0].values).toEqual([8]);
  });
});
