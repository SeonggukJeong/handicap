import { beforeEach, describe, expect, it, vi } from "vitest";
import { bodyDraftBlockedText } from "../bodyDraftBlocked";
import { useScenarioEditor } from "../store";
import { isSetupStep, type Scenario } from "../model";

// 칸이 든 스텝 / 칸 없는 스텝 / 다른 스텝 — ULID(I·L·O·U 없음).
const A = "01HX00000000000000000000A1";
const B = "01HX00000000000000000000B1";
const C = "01HX00000000000000000000C1";

const http = (id: string, name: string, extra = "") => `  - id: ${id}
    name: ${name}
    type: http
    request:
      method: GET
      url: /x
${extra}`;
const FF = `    failure_fields:
      code: $.code
`;
const YAML = `version: 1
name: demo
steps:
${http(A, "a", FF)}${http(B, "b")}${http(C, "c")}`;

const st = () => useScenarioEditor.getState();
const fieldsOf = (id: string) => {
  const s = (st().model as Scenario).steps.find((x) => x.id === id);
  return s && s.type === "http" ? s.failure_fields : undefined;
};
const BAD = { code: "$..a..b", message: "" };

describe("editFailureFields — 판정·초안 (body-check B2)", () => {
  let spy: ReturnType<typeof vi.fn>;
  beforeEach(() => {
    useScenarioEditor.setState(useScenarioEditor.getInitialState());
    st().loadFromString(YAML);
    expect(st().model).not.toBeNull();
    // editFailureFields·clearFailureFields는 get().setStepFailureFields를 거치므로 이 spy가 가로챈다.
    const real = st().setStepFailureFields;
    spy = vi.fn(real);
    useScenarioEditor.setState({ setStepFailureFields: spy as typeof real });
  });

  it("write → YAML 반영·초안 없음", () => {
    st().editFailureFields(B, { code: "$.c", message: "$.m" });
    expect(fieldsOf(B)).toEqual({ code: "$.c", message: "$.m" });
    expect(st().failureFieldDrafts).toEqual({});
  });

  it("invalid → YAML 그대로·초안 있음·issue id", () => {
    st().editFailureFields(A, BAD);
    expect(fieldsOf(A)).toEqual({ code: "$.code" });
    expect(st().failureFieldDrafts[A]).toEqual(BAD);
    expect(st().failureFieldDraftIssueStepIds()).toEqual([A]);
    expect(spy).not.toHaveBeenCalled();
  });

  it("code_empty(칸 있던 스텝) → 키 지워짐·초안 남음·issue 아님", () => {
    const next = { code: "", message: "$.m" };
    st().editFailureFields(A, next);
    expect(fieldsOf(A)).toBeUndefined();
    expect(st().failureFieldDrafts[A]).toEqual(next);
    expect(st().failureFieldDraftIssueStepIds()).toEqual([]);
  });

  it("code_empty(칸 없던 스텝) → 쓰지 않고 초안만", () => {
    const next = { code: "", message: "$.m" };
    st().editFailureFields(B, next);
    expect(spy).not.toHaveBeenCalled();
    expect(st().failureFieldDrafts[B]).toEqual(next);
  });

  it("clear(칸 없던 스텝) → setStepFailureFields 호출 0", () => {
    st().editFailureFields(B, { code: "", message: "" });
    expect(spy).not.toHaveBeenCalled();
  });

  it("clear(칸 있던 스텝) → 칸 지움", () => {
    st().editFailureFields(A, { code: "", message: "" });
    expect(spy).toHaveBeenCalledWith(A, null);
    expect(fieldsOf(A)).toBeUndefined();
  });

  it("clear_drops_invalid_draft: 칸 없는 스텝의 잘못된 초안 → 비우면 초안 없음", () => {
    st().editFailureFields(B, BAD);
    expect(st().failureFieldDraftIssueStepIds()).toEqual([B]);
    st().editFailureFields(B, { code: "", message: "" });
    expect(st().failureFieldDrafts).toEqual({});
    expect(st().failureFieldDraftIssueStepIds()).toEqual([]);
    expect(spy).not.toHaveBeenCalled();
  });

  it("clear_action_drops_draft_without_fields: clearFailureFields는 초안을 늘 지운다", () => {
    st().editFailureFields(B, BAD);
    st().clearFailureFields(B);
    expect(st().failureFieldDrafts).toEqual({});
    expect(spy).not.toHaveBeenCalled();
  });

  it("clearFailureFields: 칸이 있으면 지운다", () => {
    st().clearFailureFields(A);
    expect(spy).toHaveBeenCalledWith(A, null);
    expect(fieldsOf(A)).toBeUndefined();
  });

  it("잠금(yamlError) → spy 0·초안 그대로", () => {
    st().editFailureFields(B, BAD);
    useScenarioEditor.setState({ yamlError: "boom" });
    st().editFailureFields(B, { code: "$.ok", message: "" });
    st().editFailureFields(A, { code: "", message: "" });
    st().clearFailureFields(B);
    expect(spy).not.toHaveBeenCalled();
    expect(st().failureFieldDrafts).toEqual({ [B]: BAD });
  });

  it("invalid_draft_survives_step_switch_and_blocks", () => {
    st().select(B);
    st().editFailureFields(B, BAD);
    st().select(C);
    expect(st().failureFieldDrafts[B]).toEqual(BAD);
    expect(bodyDraftBlockedText(st())).toBe("실패 응답 칸에 고칠 곳이 있습니다 — 스텝 「b」");
  });

  it("스텝을 지우면 그 초안이 버려진다", () => {
    st().editFailureFields(B, BAD);
    st().editFailureFields(C, BAD);
    st().removeStep(B);
    expect(Object.keys(st().failureFieldDrafts)).toEqual([C]);
  });

  it("YAML 창에서 그 스텝의 failure_fields를 바꾸면 초안이 버려지고 다른 스텝 초안은 남는다", () => {
    st().editFailureFields(A, BAD);
    st().editFailureFields(C, BAD);
    st().setPendingYamlText(st().yamlText.replace("code: $.code", "code: $.other"));
    st().commitPendingYaml();
    expect(fieldsOf(A)).toEqual({ code: "$.other" });
    expect(Object.keys(st().failureFieldDrafts)).toEqual([C]);
  });

  it("setup_step_with_fields_moves_and_blocks", () => {
    st().moveStepToSection(A, "setup");
    const m = st().model as Scenario;
    expect(isSetupStep(m, A)).toBe(true);
    expect(m.setup?.steps.map((s) => s.id)).toContain(A);
    expect(bodyDraftBlockedText(st())).toBe(
      "준비 스텝에서는 실패 응답 칸을 모을 수 없습니다 — 스텝 「a」",
    );
    st().clearFailureFields(A);
    expect(bodyDraftBlockedText(st())).toBeNull();
  });

  it("drag_into_setup_drops_draft: 칸 없고 잘못된 초안만 있는 스텝을 준비 구간으로 끌면 초안을 버린다", () => {
    st().editFailureFields(B, BAD);
    expect(bodyDraftBlockedText(st())).not.toBeNull();
    st().reparentStep(B, { parentId: null, band: "setup", index: 0 });
    expect(isSetupStep(st().model as Scenario, B)).toBe(true);
    expect(st().failureFieldDrafts).toEqual({});
    expect(bodyDraftBlockedText(st())).toBeNull();
  });

  it("loadFromString 뒤 초안 {}", () => {
    st().editFailureFields(B, BAD);
    st().loadFromString(YAML);
    expect(st().failureFieldDrafts).toEqual({});
  });
});
