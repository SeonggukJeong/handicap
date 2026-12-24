import { allSteps, flattenHttpSteps, type HttpStep, type Scenario } from "./model";

/** 켜진 `Connection` 헤더에 `close` 토큰이 있는 http 스텝(준비 스텝부터 순서대로). */
export function connectionCloseSteps(s: Scenario): HttpStep[] {
  return flattenHttpSteps(allSteps(s)).filter((step) =>
    Object.entries(step.request.headers ?? {}).some(
      ([name, value]) =>
        name.trim().toLowerCase() === "connection" &&
        value.split(",").some((token) => token.trim().toLowerCase() === "close"),
    ),
  );
}
