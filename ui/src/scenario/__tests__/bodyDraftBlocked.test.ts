import { beforeEach, describe, expect, it } from "vitest";
import { bodyDraftBlockedText } from "../bodyDraftBlocked";
import { useScenarioEditor } from "../store";

const ids = [
  "01HX0000000000000000000001",
  "01HX0000000000000000000002",
  "01HX0000000000000000000003",
];
const step = (id: string, name: string) => `  - id: "${id}"
    name: "${name}"
    type: http
    request:
      method: GET
      url: "http://h/x"
`;
const YAML = `version: 1
name: demo
steps:
${step(ids[0], "로그인")}${step(ids[1], "주문")}${step(ids[2], "아주아주아주아주아주아주아주 긴 스텝 이름입니다")}`;

const bad = { kind: "body" as const, op: "matches" as const, value: "(?=a)" };
const st = () => useScenarioEditor.getState();

describe("bodyDraftBlockedText — 고칠 곳이 있는 스텝 이름을 넣은 안내", () => {
  beforeEach(() => {
    useScenarioEditor.setState(useScenarioEditor.getInitialState());
    st().loadFromString(YAML);
    expect(st().model).not.toBeNull();
  });

  it("문제 초안이 없으면 null", () => {
    expect(bodyDraftBlockedText(st())).toBeNull();
    st().setBodyDraft(ids[0], 0, bad, false); // 건드리지 않은 초안
    expect(bodyDraftBlockedText(st())).toBeNull();
  });

  it("한 스텝 → 그 이름", () => {
    st().setBodyDraft(ids[0], 0, bad);
    st().setBodyDraft(ids[0], 1, bad);
    expect(bodyDraftBlockedText(st())).toBe("본문 검사 줄에 고칠 곳이 있습니다 — 스텝 「로그인」");
  });

  it("두 스텝 → 둘 다, 세 스텝 → 둘과 「외 N개」, 긴 이름은 20자에서 줄인다", () => {
    st().setBodyDraft(ids[0], 0, bad);
    st().setBodyDraft(ids[1], 0, bad);
    expect(bodyDraftBlockedText(st())).toBe(
      "본문 검사 줄에 고칠 곳이 있습니다 — 스텝 「로그인」·「주문」",
    );
    st().setBodyDraft(ids[2], 0, bad);
    expect(bodyDraftBlockedText(st())).toBe(
      "본문 검사 줄에 고칠 곳이 있습니다 — 스텝 「로그인」·「주문」 외 1개",
    );
    st().setBodyDraft(ids[0], 0, null);
    st().setBodyDraft(ids[1], 0, null);
    expect(bodyDraftBlockedText(st())).toBe(
      "본문 검사 줄에 고칠 곳이 있습니다 — 스텝 「아주아주아주아주아주아주아주 긴 스텝…」",
    );
  });

  it("긴 이름은 코드 포인트로 줄인다 — 이모지(서로게이트 쌍) 가운데를 자르지 않는다", () => {
    const name = `${"가".repeat(19)}😀나나나`; // 코드 포인트 22개, UTF-16 단위 23개
    st().loadFromString(YAML.replace("아주아주아주아주아주아주아주 긴 스텝 이름입니다", name));
    st().setBodyDraft(ids[2], 0, bad);
    const text = bodyDraftBlockedText(st()) ?? "";
    expect(text).toBe(`본문 검사 줄에 고칠 곳이 있습니다 — 스텝 「${"가".repeat(19)}😀…」`);
    expect(text).not.toMatch(/[\ud800-\udbff](?![\udc00-\udfff])/);
  });

  it("세 이유(본문 → 실패 칸 초안 → 준비 스텝 칸)를 ` · `로 잇는다", () => {
    const SETUP_ID = "01HX0000000000000000000009";
    st().loadFromString(`version: 1
name: demo
setup:
  steps:
    - id: "${SETUP_ID}"
      name: "준비"
      type: http
      request:
        method: GET
        url: "http://h/s"
      failure_fields:
        code: $.c
steps:
${step(ids[0], "로그인")}${step(ids[1], "주문")}`);
    st().setBodyDraft(ids[0], 0, bad);
    st().editFailureFields(ids[1], { code: "$..a..b", message: "" });
    expect(bodyDraftBlockedText(st())).toBe(
      "본문 검사 줄에 고칠 곳이 있습니다 — 스텝 「로그인」" +
        " · 실패 응답 칸에 고칠 곳이 있습니다 — 스텝 「주문」" +
        " · 준비 스텝에서는 실패 응답 칸을 모을 수 없습니다 — 스텝 「준비」",
    );
  });

  it("실패 칸 이유만 있어도 막는다(둘째·셋째 이유 이름은 ` 외 N개`)", () => {
    st().editFailureFields(ids[0], { code: "$..a..b", message: "" });
    st().editFailureFields(ids[1], { code: "$..a..b", message: "" });
    st().editFailureFields(ids[2], { code: "$..a..b", message: "" });
    expect(bodyDraftBlockedText(st())).toBe(
      "실패 응답 칸에 고칠 곳이 있습니다 — 스텝 「로그인」·「주문」 외 1개",
    );
  });
});
