import { useMemo } from "react";
import { ko } from "../../i18n/ko";
import { collectProblems, type ScenarioProblem } from "../../scenario/problems";
import { useScenarioEditor } from "../../scenario/store";
import { Callout } from "../ui/Callout";
import { CodeText } from "../ui/CodeText";
import { useWhenReleased } from "./pressHold";

type StepProblem = Extract<ScenarioProblem, { kind: "step" }>;

/** 누른 줄이 가리키는 추출 칸의 지금 자리. 그 문제가 이제 없으면 undefined. */
function currentExtract(problems: ScenarioProblem[], pressed: StepProblem) {
  const at = pressed.extract;
  if (!at) return undefined;
  const inStep = problems.flatMap((p) =>
    p.kind === "step" && p.stepId === pressed.stepId && p.extract
      ? [{ ...p.extract, message: p.message }]
      : [],
  );
  const inPlace = inStep.filter((e) => e.index === at.index && e.field === at.field);
  return (
    inPlace.find((e) => e.message === pressed.message) ??
    inStep.find((e) => e.message === pressed.message) ??
    // 누르면서 까닭이 바뀐 칸. 변수 이름이 다르면 앞줄이 빠져 당겨진 다른 추출이다.
    inPlace.find((e) => e.var === at.var)
  );
}

function ProblemText({ problem: { message, reason } }: { problem: StepProblem }) {
  if (reason === undefined) return message;
  return (
    <>
      {message.slice(0, message.length - reason.length)}
      <CodeText text={reason} />
    </>
  );
}

/** 시나리오 문제 요약 배너 (U4, spec §5.4). 상단 상시 슬롯 —
 *  yamlError가 YAML 탭에서만 보이던 갭도 해소한다. 문제 0건이면 미렌더.
 *  스텝 항목 클릭 = 해당 스텝 선택(추출 항목은 그 칸으로 초점까지), 게이트 항목 = YAML 모달
 *  열기(onOpenYaml). */
export function ValidationBanner({
  onOpenYaml,
  onSelectStep,
}: {
  onOpenYaml?: () => void;
  /** 없으면 스토어의 `select`. */
  onSelectStep?: (stepId: string) => void;
} = {}) {
  const model = useScenarioEditor((s) => s.model);
  const yamlError = useScenarioEditor((s) => s.yamlError);
  const select = useScenarioEditor((s) => s.select);
  const requestFlowFocus = useScenarioEditor((s) => s.requestFlowFocus);

  const problems = useMemo(
    () => collectProblems(model?.steps ?? null, yamlError, model?.setup?.steps ?? []),
    [model, yamlError],
  );
  // 배너의 높이가 바뀌면 누르던 단추가 밀리고, 누르던 줄이 다른 줄이 된다.
  const shown = useWhenReleased(problems);
  if (shown.length === 0) return null;

  const hasGate = shown.some((p) => p.kind === "gate");
  const hasStep = shown.some((p) => p.kind === "step");

  const openProblem = (p: StepProblem) => {
    // 스텝을 고르는 쪽이 먼저다: 초점을 먼저 청하면 칸이 그려지기 전에 쓰인다.
    (onSelectStep ?? select)(p.stepId);
    const at = currentExtract(problems, p);
    if (at) {
      requestFlowFocus({ kind: "extract", stepId: p.stepId, index: at.index, field: at.field });
    }
  };

  return (
    <Callout variant="warn" role="status" aria-label={ko.editor.problemsBannerAria}>
      <div className="flex items-start justify-between gap-2">
        <div className="min-w-0">
          <p className="font-medium">{ko.editor.problemsBannerTitle(shown.length)}</p>
          {hasGate && (
            <>
              <p className="mt-1 text-xs">{ko.editor.problemGateIntro}</p>
              <p className="mt-1 text-xs font-medium">{ko.editor.editBlockedWhileInvalid}</p>
            </>
          )}
        </div>
        {hasGate && (
          <button
            type="button"
            className="shrink-0 self-start underline decoration-amber-400 hover:text-amber-900"
            onClick={() => onOpenYaml?.()}
          >
            {ko.editor.problemGateAction}
          </button>
        )}
      </div>
      <ul className={`mt-1 flex flex-col gap-1${hasStep ? " max-h-40 overflow-auto" : ""}`}>
        {shown.map((p, i) => (
          <li key={`${p.kind}-${i}`}>
            {p.kind === "step" ? (
              <button
                type="button"
                // 단추를 떼면 없어질 줄. 닫히는 창이 초점을 여기로 돌려주지 않게 한다.
                data-leaving={problems[i]?.kind === p.kind ? undefined : ""}
                className="text-left underline decoration-amber-400 [overflow-wrap:anywhere] hover:text-amber-900"
                onClick={() => openProblem(p)}
              >
                <ProblemText problem={p} />
              </button>
            ) : (
              <span className="whitespace-pre-wrap break-words">{p.message}</span>
            )}
          </li>
        ))}
      </ul>
    </Callout>
  );
}
