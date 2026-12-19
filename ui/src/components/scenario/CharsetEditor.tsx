import { ko } from "../../i18n/ko";
import type { HttpStep, ResponseCharset } from "../../scenario/model";
import { useScenarioEditor } from "../../scenario/store";
import { Segmented } from "../ui/Segmented";

type CharsetKey = "auto" | ResponseCharset;

/** 「응답 검증」 구획 맨 아래: 응답 글자 인코딩 세 칸 단추(자동 = 칸 없음). */
export function CharsetEditor({ step }: { step: HttpStep }) {
  const setStepField = useScenarioEditor((s) => s.setStepField);
  const yamlError = useScenarioEditor((s) => s.yamlError);
  const locked = yamlError !== null;
  const current: CharsetKey = step.response_charset ?? "auto";

  const onChange = (next: CharsetKey) => {
    if (next === current) return;
    setStepField(step.id, ["response_charset"], next === "auto" ? undefined : next);
  };

  return (
    <div className="mt-1 flex min-w-0 flex-col gap-2 border-t border-slate-200 pt-2">
      <span className="text-xs text-slate-600">{ko.editor.charsetLabel}</span>
      <Segmented<CharsetKey>
        size="sm"
        className="w-full"
        ariaLabel={ko.editor.charsetLabel}
        value={current}
        onChange={onChange}
        options={[
          { value: "auto", label: ko.editor.charsetAuto, disabled: locked },
          { value: "utf-8", label: ko.editor.charsetUtf8, disabled: locked },
          { value: "euc-kr", label: ko.editor.charsetEucKr, disabled: locked },
        ]}
      />
      <p className="text-xs text-slate-500">
        {current === "auto" ? (
          <>
            {ko.editor.charsetHelpAutoBefore}
            <code>&lt;meta&gt;</code>
            {ko.editor.charsetHelpAutoAfter}
          </>
        ) : current === "utf-8" ? (
          ko.editor.charsetHelpUtf8
        ) : (
          ko.editor.charsetHelpEucKr
        )}
      </p>
      <p className="text-xs text-slate-500">{ko.editor.charsetHelpScope}</p>
    </div>
  );
}
