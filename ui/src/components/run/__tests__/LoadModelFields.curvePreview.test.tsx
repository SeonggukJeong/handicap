import { cloneElement, isValidElement, type ReactElement } from "react";
import { render } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { LoadModelFields } from "../LoadModelFields";
import type { LoadModelErrors } from "../loadModel";

// jsdom has no layout → real ResponsiveContainer renders nothing. Give the chart a fixed size.
vi.mock("recharts", async (orig) => {
  const mod = await orig<typeof import("recharts")>();
  return {
    ...mod,
    ResponsiveContainer: ({ children }: { children: ReactElement }) =>
      isValidElement(children)
        ? cloneElement(children as ReactElement<{ width: number; height: number }>, {
            width: 300,
            height: 120,
          })
        : null,
  };
});

const noErrs: LoadModelErrors = {
  rampInvalid: false,
  targetRpsInvalid: false,
  maxInFlightInvalid: false,
  stagesInvalid: false,
  workerCountInvalid: false,
  gracefulCapInvalid: false,
  stairInvalid: false,
  steadyInvalid: false,
  mixInvalid: false,
  durationInvalid: false,
  vusInvalid: false,
};

function renderCurve(loadModel: "closed" | "open") {
  return render(
    <LoadModelFields
      loadModel={loadModel}
      setLoadModel={vi.fn()}
      rateMode="curve"
      setRateMode={vi.fn()}
      vus={5}
      setVus={vi.fn()}
      duration={30}
      setDuration={vi.fn()}
      rampUp={0}
      setRampUp={vi.fn()}
      rampOpen={0}
      setRampOpen={vi.fn()}
      discard={0}
      setDiscard={vi.fn()}
      targetRps="100"
      setTargetRps={vi.fn()}
      maxInFlight="200"
      setMaxInFlight={vi.fn()}
      stages={[{ target: "100", duration_seconds: "30" }]}
      setStages={vi.fn()}
      rampDown="graceful"
      setRampDown={vi.fn()}
      gracefulCap=""
      setGracefulCap={vi.fn()}
      errs={noErrs}
    />,
  );
}

describe("LoadModelFields curve preview unit", () => {
  it("closed curve preview ticks say VU, not rps", () => {
    const { container } = renderCurve("closed");
    const text = container.querySelector(".recharts-yAxis")?.textContent ?? "";
    expect(text).toContain("VU");
    expect(text).not.toContain("rps");
  });
  it("open curve preview ticks say rps", () => {
    const { container } = renderCurve("open");
    const text = container.querySelector(".recharts-yAxis")?.textContent ?? "";
    expect(text).toContain("rps");
    expect(text).not.toContain("VU");
  });
});
