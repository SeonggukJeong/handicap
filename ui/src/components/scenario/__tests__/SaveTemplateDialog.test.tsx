/**
 * SaveTemplateDialog — unit tests
 * TDD: 이 파일을 먼저 작성(RED), 컴포넌트 구현 후 GREEN.
 */
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ko } from "../../../i18n/ko";
import { useScenarioEditor } from "../../../scenario/store";
import { StepTemplateConflictError } from "../../../api/stepTemplates";

// ── 의존성 모킹 ────────────────────────────────────────────────────
const mutateAsyncCreate = vi.fn();
const mutateAsyncUpdate = vi.fn();

vi.mock("../../../api/hooks", () => ({
  useCreateStepTemplate: () => ({
    mutateAsync: mutateAsyncCreate,
    isPending: false,
  }),
  useUpdateStepTemplate: () => ({
    mutateAsync: mutateAsyncUpdate,
    isPending: false,
  }),
}));

// SaveTemplateDialog를 각 테스트가 동적 import하기 전에 mock이 먼저 등록돼야 함.
// 컴포넌트는 describe 블록 내에서 lazy import 대신 직접 import (hoisting 문제 없음).
import { SaveTemplateDialog } from "../SaveTemplateDialog";

// ── 공통 YAML ────────────────────────────────────────────────────
const TWO_STEP_YAML = `version: 1
name: "s"
steps:
  - type: http
    id: 01ARZ3NDEKTSV4RRFFQ69G5FA1
    name: ping
    request:
      method: GET
      url: http://x/ping
  - type: http
    id: 01ARZ3NDEKTSV4RRFFQ69G5FA2
    name: login
    request:
      method: POST
      url: http://x/login
`;

const NESTED_STEP_YAML = `version: 1
name: "s"
steps:
  - type: http
    id: 01ARZ3NDEKTSV4RRFFQ69G5FA1
    name: outer
    request:
      method: GET
      url: http://x/a
  - type: loop
    id: 01ARZ3NDEKTSV4RRFFQ69G5FA3
    name: loop
    repeat: 3
    do:
      - type: http
        id: 01ARZ3NDEKTSV4RRFFQ69G5FA4
        name: inner
        request:
          method: GET
          url: http://x/inner
`;

beforeEach(() => {
  useScenarioEditor.setState(useScenarioEditor.getInitialState());
  mutateAsyncCreate.mockReset();
  mutateAsyncUpdate.mockReset();
});

afterEach(() => {
  vi.clearAllMocks();
});

describe("SaveTemplateDialog", () => {
  it("선택 없음 = 전체 체크, 이름 비어있으면 저장 비활성", () => {
    useScenarioEditor.getState().loadFromString(TWO_STEP_YAML);
    const onClose = vi.fn();
    render(<SaveTemplateDialog onClose={onClose} />);

    // 두 스텝이 모두 체크박스로 나열돼야 함
    const checkboxes = screen.getAllByRole("checkbox");
    expect(checkboxes).toHaveLength(2);
    checkboxes.forEach((cb) => expect(cb).toBeChecked());

    // 이름 비어있으면 저장 버튼 비활성
    expect(screen.getByRole("button", { name: ko.stepTemplates.saveAction })).toBeDisabled();
  });

  it("중첩 스텝 선택 시 최상위 조상만 체크", () => {
    useScenarioEditor.getState().loadFromString(NESTED_STEP_YAML);
    // 내부 스텝 선택
    useScenarioEditor.getState().select("01ARZ3NDEKTSV4RRFFQ69G5FA4");
    render(<SaveTemplateDialog onClose={vi.fn()} />);

    const checkboxes = screen.getAllByRole("checkbox");
    // loop(인덱스 1)만 체크, outer(인덱스 0)는 미체크
    const loopCheckbox = checkboxes[1];
    const outerCheckbox = checkboxes[0];
    expect(loopCheckbox).toBeChecked();
    expect(outerCheckbox).not.toBeChecked();
  });

  it("체크 0개이면 저장 비활성", async () => {
    const user = userEvent.setup();
    useScenarioEditor.getState().loadFromString(TWO_STEP_YAML);
    render(<SaveTemplateDialog onClose={vi.fn()} />);

    // 이름 입력
    await user.type(screen.getByLabelText(ko.stepTemplates.nameLabel), "my-template");

    // 모든 체크박스 해제
    const checkboxes = screen.getAllByRole("checkbox");
    for (const cb of checkboxes) {
      if ((cb as HTMLInputElement).checked) {
        await user.click(cb);
      }
    }

    expect(screen.getByRole("button", { name: ko.stepTemplates.saveAction })).toBeDisabled();
  });

  it("저장 성공 — 체크된 스텝만 steps_yaml에 + onClose 호출", async () => {
    const user = userEvent.setup();
    useScenarioEditor.getState().loadFromString(TWO_STEP_YAML);
    // 첫 스텝(ping)만 선택
    useScenarioEditor.getState().select("01ARZ3NDEKTSV4RRFFQ69G5FA1");
    const onClose = vi.fn();
    mutateAsyncCreate.mockResolvedValueOnce({ id: "tpl-1", name: "my-template" });

    render(<SaveTemplateDialog onClose={onClose} />);

    // 선택 스텝(index 0)만 체크 — index 1 해제
    const checkboxes = screen.getAllByRole("checkbox");
    if ((checkboxes[1] as HTMLInputElement).checked) {
      await user.click(checkboxes[1]);
    }

    await user.type(screen.getByLabelText(ko.stepTemplates.nameLabel), "my-template");
    await user.click(screen.getByRole("button", { name: ko.stepTemplates.saveAction }));

    expect(mutateAsyncCreate).toHaveBeenCalledTimes(1);
    const arg = mutateAsyncCreate.mock.calls[0][0] as {
      name: string;
      description: string;
      steps_yaml: string;
    };
    expect(arg.name).toBe("my-template");
    // steps_yaml은 ping 스텝만 포함해야 함
    expect(arg.steps_yaml).toContain("ping");
    expect(arg.steps_yaml).not.toContain("login");
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("409 conflict → 덮어쓰기 확인 단계 → PUT with conflictId", async () => {
    const user = userEvent.setup();
    useScenarioEditor.getState().loadFromString(TWO_STEP_YAML);
    const onClose = vi.fn();
    const conflictId = "existing-id-123";
    mutateAsyncCreate.mockRejectedValueOnce(new StepTemplateConflictError(conflictId, "이미 있음"));
    mutateAsyncUpdate.mockResolvedValueOnce({ id: conflictId, name: "my-template" });

    render(<SaveTemplateDialog onClose={onClose} />);

    await user.type(screen.getByLabelText(ko.stepTemplates.nameLabel), "my-template");
    await user.click(screen.getByRole("button", { name: ko.stepTemplates.saveAction }));

    // 덮어쓰기 확인 메시지 노출
    const overwriteText = screen.getByText(ko.stepTemplates.overwriteConfirm("my-template"));
    expect(overwriteText).toBeInTheDocument();

    // overwrite 확인은 roleless warn Callout 박스여야 함(구별 단언: raw는 px-3 py-2, Callout 캐넌은 p-2)
    const overwriteBox = overwriteText.closest("div");
    expect(overwriteBox).toHaveClass("rounded-md");
    expect(overwriteBox).toHaveClass("bg-amber-50");
    expect(overwriteBox).toHaveClass("p-2");
    expect(overwriteBox).not.toHaveAttribute("role");

    // 덮어쓰기 클릭
    await user.click(screen.getByRole("button", { name: ko.stepTemplates.overwriteAction }));

    expect(mutateAsyncUpdate).toHaveBeenCalledTimes(1);
    const updateArg = mutateAsyncUpdate.mock.calls[0][0] as { id: string; input: unknown };
    expect(updateArg.id).toBe(conflictId);
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("비-conflict 에러 → 에러 배너 표시, onClose 미호출", async () => {
    const user = userEvent.setup();
    useScenarioEditor.getState().loadFromString(TWO_STEP_YAML);
    const onClose = vi.fn();
    mutateAsyncCreate.mockRejectedValueOnce(new Error("steps parse: bad"));

    render(<SaveTemplateDialog onClose={onClose} />);

    await user.type(screen.getByLabelText(ko.stepTemplates.nameLabel), "my-template");
    await user.click(screen.getByRole("button", { name: ko.stepTemplates.saveAction }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("steps parse: bad");
    // 에러는 error Callout 박스여야 함
    expect(alert).toHaveClass("rounded-md");
    expect(alert).toHaveClass("bg-red-50");
    expect(onClose).not.toHaveBeenCalled();
  });

  it("이름 변경 시 conflict 무효화 (overwrite confirm 사라짐)", async () => {
    const user = userEvent.setup();
    useScenarioEditor.getState().loadFromString(TWO_STEP_YAML);
    mutateAsyncCreate.mockRejectedValueOnce(
      new StepTemplateConflictError("existing-id-123", "이미 있음"),
    );

    render(<SaveTemplateDialog onClose={vi.fn()} />);

    await user.type(screen.getByLabelText(ko.stepTemplates.nameLabel), "my-template");
    await user.click(screen.getByRole("button", { name: ko.stepTemplates.saveAction }));

    // 덮어쓰기 확인이 떴다
    expect(screen.getByText(ko.stepTemplates.overwriteConfirm("my-template"))).toBeInTheDocument();

    // 이름 변경 → conflict 무효화
    const nameInput = screen.getByLabelText(ko.stepTemplates.nameLabel);
    await user.clear(nameInput);
    await user.type(nameInput, "other-name");

    // 덮어쓰기 확인이 사라져야 함
    expect(
      screen.queryByText(ko.stepTemplates.overwriteConfirm("my-template")),
    ).not.toBeInTheDocument();
  });

  describe("실패 응답 칸 — 초안만 막고 준비 스텝 규칙은 쓰지 않는다", () => {
    const A1 = "01ARZ3NDEKTSV4RRFFQ69G5FA1";
    const badFields = { code: "$..a..b", message: "" };
    const saveBtn = () => screen.getByRole("button", { name: ko.stepTemplates.saveAction });

    it("체크한 스텝에 잘못된 실패 칸 초안 → 저장 비활성 + 경고", async () => {
      const user = userEvent.setup();
      useScenarioEditor.getState().loadFromString(TWO_STEP_YAML);
      useScenarioEditor.getState().editFailureFields(A1, badFields);
      render(<SaveTemplateDialog onClose={vi.fn()} />);
      await user.type(screen.getByLabelText(ko.stepTemplates.nameLabel), "t");
      expect(saveBtn()).toBeDisabled();
      expect(
        screen.getByText("실패 응답 칸에 고칠 곳이 있습니다 — 스텝 「ping」"),
      ).toBeInTheDocument();
    });

    it("체크하지 않은 스텝의 초안은 막지 않는다", async () => {
      const user = userEvent.setup();
      useScenarioEditor.getState().loadFromString(TWO_STEP_YAML);
      useScenarioEditor.getState().editFailureFields(A1, badFields);
      render(<SaveTemplateDialog onClose={vi.fn()} />);
      await user.type(screen.getByLabelText(ko.stepTemplates.nameLabel), "t");
      await user.click(screen.getAllByRole("checkbox")[0]); // ping 해제
      expect(saveBtn()).toBeEnabled();
    });

    it("준비 스텝에 칸이 있어도 본 스텝 템플릿 저장은 막지 않는다", async () => {
      const user = userEvent.setup();
      useScenarioEditor.getState().loadFromString(`version: 1
name: "s"
setup:
  steps:
    - type: http
      id: 01ARZ3NDEKTSV4RRFFQ69G5FA9
      name: prep
      request:
        method: GET
        url: http://x/prep
      failure_fields:
        code: $.c
steps:
  - type: http
    id: 01ARZ3NDEKTSV4RRFFQ69G5FA1
    name: ping
    request:
      method: GET
      url: http://x/ping
`);
      render(<SaveTemplateDialog onClose={vi.fn()} />);
      await user.type(screen.getByLabelText(ko.stepTemplates.nameLabel), "t");
      expect(saveBtn()).toBeEnabled();
    });
  });

  describe("본문 검사 초안 — 고칠 곳이 있으면 저장하지 않는다", () => {
    const bad = { kind: "body" as const, op: "matches" as const, value: "(?=a)" };
    const A1 = "01ARZ3NDEKTSV4RRFFQ69G5FA1";
    const A2 = "01ARZ3NDEKTSV4RRFFQ69G5FA2";
    const saveBtn = () => screen.getByRole("button", { name: ko.stepTemplates.saveAction });

    it("체크한 스텝에 건드린 문제 초안이 있으면 저장 비활성 + 이유 표시", async () => {
      const user = userEvent.setup();
      useScenarioEditor.getState().loadFromString(TWO_STEP_YAML);
      useScenarioEditor.getState().setBodyDraft(A1, 0, bad);
      render(<SaveTemplateDialog onClose={vi.fn()} />);
      await user.type(screen.getByLabelText(ko.stepTemplates.nameLabel), "t");
      expect(saveBtn()).toBeDisabled();
      expect(screen.getByText(ko.editor.bodyDraftBlocked(["ping"]))).toBeInTheDocument();
    });

    it("문제 초안이 체크 안 한 다른 스텝에 있으면 저장 가능", async () => {
      const user = userEvent.setup();
      useScenarioEditor.getState().loadFromString(TWO_STEP_YAML);
      useScenarioEditor.getState().setBodyDraft(A1, 0, bad);
      render(<SaveTemplateDialog onClose={vi.fn()} />);
      await user.type(screen.getByLabelText(ko.stepTemplates.nameLabel), "t");
      await user.click(screen.getAllByRole("checkbox")[0]); // ping 해제
      expect(saveBtn()).toBeEnabled();
      expect(screen.queryByText(ko.editor.bodyDraftBlocked(["ping"]))).toBeNull();
      await user.click(screen.getAllByRole("checkbox")[0]); // 다시 체크
      expect(saveBtn()).toBeDisabled();
    });

    it("초안이 없거나 건드리지 않은 초안뿐이면 저장 가능", async () => {
      const user = userEvent.setup();
      useScenarioEditor.getState().loadFromString(TWO_STEP_YAML);
      useScenarioEditor.getState().setBodyDraft(A2, 0, bad, false);
      render(<SaveTemplateDialog onClose={vi.fn()} />);
      await user.type(screen.getByLabelText(ko.stepTemplates.nameLabel), "t");
      expect(saveBtn()).toBeEnabled();
    });

    it("loop 안쪽 스텝의 문제 초안도 그 loop를 체크하면 막는다", async () => {
      const user = userEvent.setup();
      useScenarioEditor.getState().loadFromString(NESTED_STEP_YAML);
      useScenarioEditor.getState().setBodyDraft("01ARZ3NDEKTSV4RRFFQ69G5FA4", 0, bad);
      render(<SaveTemplateDialog onClose={vi.fn()} />);
      await user.type(screen.getByLabelText(ko.stepTemplates.nameLabel), "t");
      expect(saveBtn()).toBeDisabled();
    });
  });
});

describe("SaveTemplateDialog 흐름 나누기", () => {
  const MIX_YAML = `version: 1
name: "s"
steps:
  - { id: 01ARZ3NDEKTSV4RRFFQ69G5FA1, name: before, type: http, request: { method: GET, url: /b } }
  - id: 01ARZ3NDEKTSV4RRFFQ69G5FA2
    name: split
    type: mix
    flows:
      - name: one
        steps:
          - { id: 01ARZ3NDEKTSV4RRFFQ69G5FA3, name: inner, type: http, request: { method: GET, url: /i } }
  - { id: 01ARZ3NDEKTSV4RRFFQ69G5FA4, name: after, type: http, request: { method: GET, url: /after } }
`;
  const boxes = () => screen.getAllByRole("checkbox") as HTMLInputElement[];
  const open = (selected?: string) => {
    useScenarioEditor.getState().loadFromString(MIX_YAML);
    expect(useScenarioEditor.getState().yamlError).toBeNull();
    if (selected) useScenarioEditor.getState().select(selected);
    render(<SaveTemplateDialog onClose={vi.fn()} />);
  };

  it("mix 줄은 꺼진 칸과 이유, 전체 체크에서도 체크되지 않는다", () => {
    open();
    expect(boxes().map((b) => [b.checked, b.disabled])).toEqual([
      [true, false],
      [false, true],
      [true, false],
    ]);
    expect(screen.getByText(ko.stepTemplates.mixExcluded)).toBeInTheDocument();
  });

  it("mix 안 스텝을 골라 둔 채 열어도 mix는 체크되지 않는다", () => {
    open("01ARZ3NDEKTSV4RRFFQ69G5FA3");
    expect(boxes().map((b) => b.checked)).toEqual([false, false, false]);
  });

  it("mix 뒤 스텝만 저장하면 그 스텝이 담긴다", async () => {
    const user = userEvent.setup();
    mutateAsyncCreate.mockResolvedValueOnce({ id: "t", name: "n" });
    open("01ARZ3NDEKTSV4RRFFQ69G5FA4");
    await user.type(screen.getByLabelText(ko.stepTemplates.nameLabel), "n");
    await user.click(screen.getByRole("button", { name: ko.stepTemplates.saveAction }));
    const arg = mutateAsyncCreate.mock.calls[0][0] as { steps_yaml: string };
    expect(arg.steps_yaml).toContain("/after");
    expect(arg.steps_yaml).not.toContain("split");
    expect(arg.steps_yaml).not.toContain("/b");
  });
});
