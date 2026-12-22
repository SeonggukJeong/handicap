/**
 * SaveTemplateDialog — "템플릿으로 저장" 다이얼로그.
 * 부모가 `{open && <SaveTemplateDialog onClose={...} />}` 로 조건부 마운트
 * (열 때마다 fresh state — open prop 없음).
 */
import { useState } from "react";
import { useCreateStepTemplate, useUpdateStepTemplate } from "../../api/hooks";
import { StepTemplateConflictError } from "../../api/stepTemplates";
import { Button } from "../Button";
import { Modal } from "../Modal";
import { Input } from "../ui/Input";
import { Callout } from "../ui/Callout";
import { ko } from "../../i18n/ko";
import { useScenarioEditor } from "../../scenario/store";
import { findStepById, isMixStep, topAncestorIndex } from "../../scenario/model";
import { extractStepsYaml } from "../../scenario/yamlDoc";

interface Props {
  onClose: () => void;
}

export function SaveTemplateDialog({ onClose }: Props) {
  const doc = useScenarioEditor((s) => s.doc);
  const model = useScenarioEditor((s) => s.model);
  const selectedStepId = useScenarioEditor((s) => s.selectedStepId);

  const steps = model?.steps ?? [];

  // 기본 체크: 선택 스텝의 최상위 조상만, 없으면 전체
  const defaultCheckedIndex = topAncestorIndex(steps, selectedStepId);
  // 흐름 나누기는 템플릿에 담지 않는다.
  const initialChecked = steps.map(
    (s, i) => !isMixStep(s) && (defaultCheckedIndex === null || i === defaultCheckedIndex),
  );

  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [checked, setChecked] = useState<boolean[]>(() => initialChecked);

  // 409 conflict 상태: null = 없음, string = conflictId (덮어쓰기 가능)
  const [conflictId, setConflictId] = useState<string | null>(null);
  // conflict 감지 당시의 이름 — 이름이 바뀌면 conflict 무효화
  const [conflictName, setConflictName] = useState<string | null>(null);
  // 비-conflict 에러 메시지 (네트워크 실패, conflictId null인 409 등)
  const [error, setError] = useState<string | null>(null);

  const createMutation = useCreateStepTemplate();
  const updateMutation = useUpdateStepTemplate();
  const isPending = createMutation.isPending || updateMutation.isPending;

  const checkedCount = checked.filter(Boolean).length;
  // 고칠 곳이 있는 본문 검사·실패 응답 칸 초안이 체크한 스텝(안쪽 스텝 포함)에 있으면 저장하지 않는다 —
  // 저장하는 YAML에는 그 줄이 빠져 있다. 글자 하나로 구독해 셀렉터가 새 배열을 만들지 않게 한다.
  // (준비 스텝 칸 규칙은 쓰지 않는다 — 템플릿은 본 스텝만 담는다.)
  const issueKey = useScenarioEditor(
    (s) =>
      `${s.bodyDraftIssueStepIds().join("\n")}\u0000${s.failureFieldDraftIssueStepIds().join("\n")}`,
  );
  const [bodyKey, fieldKey] = issueKey.split("\u0000");
  const checkedNames = (key: string) =>
    (key === "" ? [] : key.split("\n")).flatMap((id) => {
      const i = steps.findIndex((top) => findStepById([top], id) !== null);
      const step = i >= 0 && checked[i] ? findStepById(steps, id) : null;
      return step ? [step.name] : [];
    });
  const bodyNames = checkedNames(bodyKey);
  const fieldNames = checkedNames(fieldKey);
  const draftBlocked =
    bodyNames.length + fieldNames.length > 0
      ? [
          bodyNames.length > 0 ? ko.editor.bodyDraftBlocked(bodyNames) : null,
          fieldNames.length > 0 ? ko.editor.failureFieldsBlocked(fieldNames) : null,
        ]
          .filter((r): r is string => r !== null)
          .join(" · ")
      : null;
  const canSave = name.trim().length > 0 && checkedCount > 0 && draftBlocked === null;

  // 이름 변경 시 conflict 무효화 + 비-conflict 에러 클리어
  const handleNameChange = (next: string) => {
    setName(next);
    setError(null);
    if (conflictId !== null && next.trim() !== conflictName) {
      setConflictId(null);
      setConflictName(null);
    }
  };

  const buildStepsYaml = (): string => {
    if (!doc) return "";
    const indices: number[] = [];
    checked.forEach((c, i) => {
      if (c) indices.push(i);
    });
    return extractStepsYaml(doc, indices);
  };

  const handleSave = async () => {
    const trimmedName = name.trim();
    const stepsYaml = buildStepsYaml();
    const input = { name: trimmedName, description: description.trim(), steps_yaml: stepsYaml };

    setError(null);
    try {
      if (conflictId !== null) {
        // 덮어쓰기 경로
        await updateMutation.mutateAsync({ id: conflictId, input });
      } else {
        await createMutation.mutateAsync(input);
      }
      onClose();
    } catch (e) {
      if (e instanceof StepTemplateConflictError && e.conflictId !== null) {
        setConflictId(e.conflictId);
        setConflictName(trimmedName);
        return;
      }
      setConflictId(null);
      setError((e as Error).message);
    }
  };

  const showOverwriteConfirm = conflictId !== null && name.trim() === conflictName;

  const stepLabel = (i: number): string => {
    const s = steps[i];
    if (!s) return ko.stepTemplates.unnamedStep(i + 1);
    return `${s.name} (${ko.stepTemplates.typeLabel[s.type] ?? s.type})`;
  };

  return (
    <Modal open title={ko.stepTemplates.saveTitle} onClose={onClose}>
      <div className="flex flex-col gap-4">
        {/* 이름 */}
        <div className="flex flex-col gap-1">
          <label htmlFor="tpl-name" className="text-sm font-medium">
            {ko.stepTemplates.nameLabel}
          </label>
          <Input
            id="tpl-name"
            type="text"
            value={name}
            onChange={(e) => handleNameChange(e.target.value)}
            placeholder={ko.stepTemplates.namePlaceholder}
          />
        </div>

        {/* 설명 */}
        <div className="flex flex-col gap-1">
          <label htmlFor="tpl-desc" className="text-sm font-medium">
            {ko.stepTemplates.descriptionLabel}
          </label>
          <Input
            id="tpl-desc"
            type="text"
            value={description}
            onChange={(e) => setDescription(e.target.value)}
          />
        </div>

        {/* 스텝 체크박스 목록 */}
        <fieldset className="min-w-0">
          <legend className="mb-2 text-sm font-medium">{ko.stepTemplates.stepsLegend}</legend>
          <div className="flex flex-col gap-1">
            {steps.map((s, i) => (
              <label key={s.id} className="flex items-center gap-2 text-sm">
                <input
                  type="checkbox"
                  checked={checked[i] ?? false}
                  disabled={isMixStep(s)}
                  onChange={(e) => {
                    const next = [...checked];
                    next[i] = e.target.checked;
                    setChecked(next);
                  }}
                />
                <span className="min-w-0 [overflow-wrap:anywhere]">
                  {stepLabel(i)}
                  {isMixStep(s) && (
                    <span className="block text-xs text-slate-500">
                      {ko.stepTemplates.mixExcluded}
                    </span>
                  )}
                </span>
              </label>
            ))}
          </div>
        </fieldset>

        {draftBlocked !== null && <Callout variant="warn">{draftBlocked}</Callout>}

        {/* 409 덮어쓰기 확인 */}
        {showOverwriteConfirm && (
          <Callout variant="warn">
            {ko.stepTemplates.overwriteConfirm(conflictName ?? name.trim())}
          </Callout>
        )}

        {/* 비-conflict 에러 배너 */}
        {error && (
          <Callout variant="error" role="alert">
            {error}
          </Callout>
        )}

        {/* 액션 버튼 */}
        <div className="flex justify-end gap-2">
          <Button variant="secondary" onClick={onClose} disabled={isPending}>
            {ko.stepTemplates.cancel}
          </Button>
          {showOverwriteConfirm ? (
            <Button onClick={() => void handleSave()} disabled={!canSave || isPending}>
              {isPending ? ko.stepTemplates.saving : ko.stepTemplates.overwriteAction}
            </Button>
          ) : (
            <Button onClick={() => void handleSave()} disabled={!canSave || isPending}>
              {isPending ? ko.stepTemplates.saving : ko.stepTemplates.saveAction}
            </Button>
          )}
        </div>
      </div>
    </Modal>
  );
}
