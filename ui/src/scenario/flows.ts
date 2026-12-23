import { ko } from "../i18n/ko";
import { isForbiddenTextChar } from "./jsonPath";
import type { Step } from "./model";

// 흐름 이름 규칙·이름 짓기·손대지 않은 요청 판정(request-mix B).
// model.ts가 이 파일을 값으로 가져오므로 여기서는 model의 값을 가져오지 않는다(순환 방지).

/** 엔진 `mix::MAX_FLOWS`·`MAX_FLOW_NAME_CHARS`와 같은 값. */
export const MAX_FLOWS = 50;
export const MAX_FLOW_NAME_CHARS = 100;

/** `other` = 이름이 같은 흐름의 번호(0부터). */
export type FlowNameIssue =
  | { kind: "empty" }
  | { kind: "long" }
  | { kind: "forbidden" }
  | { kind: "dup"; other: number };

/** 엔진 `mix::validate_flows`와 같은 이름 규칙·같은 순서. `others` = 견줄 이름과 그 번호 —
 *  파서는 앞 흐름만, 입력칸은 자기를 뺀 전부를 넘긴다. */
export function flowNameIssue(
  others: ReadonlyArray<{ index: number; name: string }>,
  value: string,
): FlowNameIssue | null {
  if (/^\p{White_Space}*$/u.test(value)) return { kind: "empty" };
  const chars = [...value];
  if (chars.length > MAX_FLOW_NAME_CHARS) return { kind: "long" };
  if (chars.some(isForbiddenTextChar)) return { kind: "forbidden" };
  const same = others.find((o) => o.name === value);
  return same ? { kind: "dup", other: same.index } : null;
}

/** 바라는 이름(`wanted`) 가운데 한꺼번에 바꿔 규칙에 맞는 것만 넣은 이름 목록. 맞바꾸기도 된다.
 *  빠진 것은 그 이름을 다른 흐름이 갖고 있거나(둘이 같은 이름을 바라면 앞 흐름이 갖는다) 이름 자체가
 *  잘못된 것뿐이다. */
export function settleFlowNames(
  saved: ReadonlyArray<string>,
  wanted: ReadonlyArray<{ index: number; name: string }>,
): string[] {
  let left = wanted.filter((w) => w.index in saved && flowNameIssue([], w.name) === null);
  for (;;) {
    const moving = new Map(left.map((w) => [w.index, w.name]));
    const next = saved.map((name, i) => moving.get(i) ?? name);
    const fits = left.filter(
      (w) =>
        !next.some(
          (name, i) => i !== w.index && name === w.name && (i < w.index || !moving.has(i)),
        ),
    );
    if (fits.length === left.length) return next;
    left = fits;
  }
}

/** 쓰지 않는 이름 — `base`가 있으면 「base 2」부터. */
export function uniqueFlowName(taken: ReadonlyArray<string>, base: string): string {
  let name = base;
  for (let n = 2; taken.includes(name); n++) name = `${base} ${n}`;
  return name;
}

/** 「이 요청만 보내는 흐름」의 이름. 금지 글자를 빼고, 꼬리(「만」·「만 2」)까지 상한에 들게 앞을 줄인다. */
export function onlyFlowName(taken: ReadonlyArray<string>, stepName: string): string {
  const base = [...stepName]
    .filter((c) => !isForbiddenTextChar(c))
    .join("")
    .trim();
  if (base === "") return uniqueFlowName(taken, ko.editor.flowDefaultName(taken.length + 1));
  for (let n = 1; ; n++) {
    const tail = n === 1 ? ko.editor.onlyFlowSuffix : `${ko.editor.onlyFlowSuffix} ${n}`;
    const name = [...base].slice(0, MAX_FLOW_NAME_CHARS - [...tail].length).join("") + tail;
    if (!taken.includes(name)) return name;
  }
}

/** 흐름 화면이 만드는 빈 요청(YAML에 쓰는 모양). 아래 `isUntouchedRequest`와 짝이다. */
export function newRequest(id: string): object {
  return {
    id,
    name: ko.editor.newRequestName,
    type: "http",
    request: { method: "GET", url: "" },
  };
}

/** `newRequest` 그대로인가. 고치던 초안은 보지 않는다(store의 `isUntouched`가 본다). */
export function isUntouchedRequest(step: Step): boolean {
  if (step.type !== "http" || step.name !== ko.editor.newRequestName) return false;
  const r = step.request;
  const none = (m: Record<string, string> | undefined) => Object.keys(m ?? {}).length === 0;
  return (
    r.method === "GET" &&
    r.url === "" &&
    none(r.headers) &&
    r.body === undefined &&
    none(r.disabled?.headers) &&
    none(r.disabled?.form) &&
    step.assert.length === 0 &&
    step.extract.length === 0 &&
    step.think_time === undefined &&
    step.timeout_seconds === undefined &&
    step.response_charset === undefined &&
    step.failure_fields === undefined
  );
}
