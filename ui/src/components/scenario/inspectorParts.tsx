import { useEffect, useState, type ReactNode } from "react";
import { ko } from "../../i18n/ko";
import { useScenarioEditor } from "../../scenario/store";
import { Input } from "../ui/Input";

export function Field({ label, children }: { label: string; children: ReactNode }) {
  return (
    <label className="flex flex-col gap-1">
      <span className="text-xs font-semibold text-slate-600">{label}</span>
      {children}
    </label>
  );
}

/** 이름 draft + 하이브리드 커밋(R12): 비-빈은 onChange 즉시 커밋(라이브 갱신),
 *  빈 값은 미커밋(draft 유지), blur 시 trim-빈이면 "Untitled" 폴백. store엔 빈
 *  이름이 절대 안 들어가 model min(1)/reparse 실패 경로 없음(R13). name dep
 *  재시드는 YAML 모달 등 외부 편집이 같은 스텝 이름을 바꿔도 draft가 따라가게 한다. */
export function StepNameField({
  stepId,
  name,
  disabled,
}: {
  stepId: string;
  name: string;
  disabled?: boolean;
}) {
  const setStepField = useScenarioEditor((s) => s.setStepField);
  const [draft, setDraft] = useState(name);
  useEffect(() => {
    setDraft(name);
  }, [stepId, name]);
  return (
    <Field label={ko.editor.fieldName}>
      <Input
        data-step-name=""
        value={draft}
        disabled={disabled}
        onChange={(e) => {
          const v = e.target.value;
          setDraft(v);
          if (v !== "") setStepField(stepId, ["name"], v); // raw 검사 — trim은 blur만 (R12)
        }}
        onBlur={() => {
          if (draft.trim() === "") {
            setStepField(stepId, ["name"], "Untitled");
            setDraft("Untitled");
          }
        }}
      />
    </Field>
  );
}

export function SmallButton({
  onClick,
  label,
  title,
  disabled,
  danger,
}: {
  onClick: () => void;
  label: string;
  title: string;
  disabled?: boolean;
  danger?: boolean;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      title={title}
      disabled={disabled}
      className={
        "px-2 py-1 text-xs border rounded disabled:opacity-40 " +
        (danger
          ? "border-red-300 text-red-700 hover:bg-red-50"
          : "border-slate-300 text-slate-700 hover:bg-slate-100")
      }
    >
      {label}
    </button>
  );
}
