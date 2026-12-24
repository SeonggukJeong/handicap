import { describe, expect, it } from "vitest";
import { connectionCloseSteps } from "../connectionClose";
import { ScenarioModel } from "../model";

const id = (n: number) => `01HX${String(n).padStart(22, "0")}`;

const http = (n: number, headers: Record<string, string>, disabled?: Record<string, string>) => ({
  id: id(n),
  name: `s${n}`,
  type: "http",
  request: {
    method: "GET",
    url: "/a",
    headers,
    ...(disabled ? { disabled: { headers: disabled } } : {}),
  },
});

const ids = (steps: unknown[], setup?: unknown[]) =>
  connectionCloseSteps(
    ScenarioModel.parse({
      version: 1,
      name: "demo",
      steps,
      ...(setup ? { setup: { steps: setup } } : {}),
    }),
  ).map((s) => s.id);

describe("connectionCloseSteps", () => {
  it.each([
    ["Connection", "close"],
    ["connection", "CLOSE"],
    ["Connection", "keep-alive, Close"],
    ["Connection", "{{x}}, close"],
  ])("해당: %s: %s", (name, value) => {
    expect(ids([http(1, { [name]: value })])).toEqual([id(1)]);
  });

  it.each([
    ["Connection", "keep-alive"],
    ["Connection", "{{mode}}"],
    ["Connection", "closed"],
    ["X-Connection", "close"],
  ])("해당 아님: %s: %s", (name, value) => {
    expect(ids([http(1, { [name]: value })])).toEqual([]);
  });

  it("끈 헤더는 해당하지 않는다", () => {
    expect(ids([http(1, {}, { Connection: "close" })])).toEqual([]);
  });

  it("모든 자리의 스텝을 준비 스텝부터 순서대로 찾는다", () => {
    const close = (n: number) => http(n, { Connection: "close" });
    const cond = { left: "a", op: "exists" };
    const steps = [
      { id: id(20), name: "loop", type: "loop", repeat: 2, do: [close(2)] },
      {
        id: id(21),
        name: "if",
        type: "if",
        cond,
        then: [close(3)],
        elif: [{ cond, then: [close(4)] }],
        else: [close(5)],
      },
      {
        id: id(22),
        name: "par",
        type: "parallel",
        branches: [{ name: "b", steps: [close(6)] }],
      },
      { id: id(23), name: "mix", type: "mix", flows: [{ name: "f", steps: [close(7)] }] },
    ];
    expect(ids(steps, [close(1)])).toEqual([1, 2, 3, 4, 5, 6, 7].map(id));
  });
});
