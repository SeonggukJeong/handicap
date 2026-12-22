import { render } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { TestRunSection } from "../TestRunSection";

vi.mock("../../../api/hooks", () => {
  const idle = () => ({
    mutate: vi.fn(),
    isPending: false,
    error: null,
    data: undefined,
    reset: vi.fn(),
  });
  return {
    useTestRun: idle,
    useTestRunSequential: idle,
    useEnvironment: () => ({ data: undefined }),
    useEnvironments: () => ({ data: [] }),
  };
});

// 데이터셋 칸이 받는 「행마다 도는 요청 수」를 잡는다.
const leafCounts: number[] = [];
vi.mock("../TestRunDatasetSection", () => ({
  TestRunDatasetSection: (props: { expectedLeafCount: number }) => {
    leafCounts.push(props.expectedLeafCount);
    return null;
  },
}));

describe("TestRunSection 흐름 나누기", () => {
  it("행마다 도는 요청 수는 앞뒤 스텝 × 흐름 수 + 흐름 안 스텝", () => {
    const http = (n: number) =>
      `{ id: "01HX00000000000000000000${n}", name: s${n}, type: http, request: { method: GET, url: /s } }`;
    render(
      <TestRunSection
        yamlText={`version: 1
name: m
steps:
  - ${http(10)}
  - id: "01HX0000000000000000000090"
    name: mix
    type: mix
    flows:
      - { name: a, steps: [${http(11)}] }
      - { name: b, steps: [${http(12)}, ${http(13)}, ${http(14)}] }
  - ${http(15)}
`}
      />,
    );
    expect(leafCounts.at(-1)).toBe(8);
  });
});
