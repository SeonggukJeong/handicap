// 요청별 목표의 오류·경고·알림 상자.
import { useId, useMemo } from "react";
import type { MixPreviewState } from "../../../api/hooks";
import type { MixPreview } from "../../../api/schemas";
import { ko } from "../../../i18n/ko";
import { Button } from "../../Button";
import { Callout } from "../../ui/Callout";
import {
  applyFixed,
  mixErrorText,
  pointLabel,
  rowLabel,
  type MixDraft,
  type MixError,
} from "./mixDraft";
import { listedErrors } from "./mixErrorBox";
import { badCells, fixable, fixedValues, overshoot, reasonLines } from "./mixPlan";
import type { MixTable } from "./mixTable";
import type { MixForm } from "./useMixForm";
import { rateText } from "./mixView";

type Plan = NonNullable<MixPreview["plan"]>;

const T = ko.mixRun;
const SHOWN_NAMES = 3;
const SHOWN_LINES = 8;
/** 알림이 이보다 많으면 높이를 묶고 스크롤한다. */
const FREE_NOTICES = 8;

const BOX = "px-3 py-2.5";
/** 긴 이름과 주소도 상자 안에서 줄을 바꾼다. */
const WRAP = "[word-break:keep-all] [overflow-wrap:anywhere]";

/** 저장한 설정을 바뀐 시나리오에 맞춘 알림. */
export function MixNotices({ notices, className }: { notices: string[]; className?: string }) {
  if (notices.length === 0) return null;
  const many = notices.length > FREE_NOTICES;
  return (
    <Callout variant="warn" role="status" className={`${BOX} ${WRAP} ${className ?? ""}`}>
      <p className="font-semibold">{T.noticesTitle}</p>
      <ul
        aria-label={T.noticesTitle}
        tabIndex={many ? 0 : undefined}
        className={`mt-1 list-disc pl-[18px] ${many ? "max-h-48 overflow-y-auto" : ""}`}
      >
        {notices.map((text, i) => (
          <li key={i}>{text}</li>
        ))}
      </ul>
    </Callout>
  );
}

/** 표 아래의 상자 하나 — 오류 · 서버의 거절 · 확인 못 함 · 적은 대로 보낼 수 없음. */
export function MixWarning({
  form,
  preview,
  errorId,
  computingId,
  onButtonGone,
}: {
  form: MixForm;
  preview: MixPreviewState;
  errorId: string;
  /** 「계산 중…」 글의 id. */
  computingId: string;
  /** 누른 단추가 상자와 함께 사라진다 — 부르는 쪽이 초점을 옮긴다. */
  onButtonGone: () => void;
}) {
  const { draft, table, errors, edit } = form;
  if (draft === null || table === null) return null;
  if (errors.length > 0) {
    return <MixErrors id={errorId} errors={errors} draft={draft} table={table} />;
  }
  const { failure, plan } = preview;
  if (failure?.kind === "rejected") {
    return (
      <Callout variant="error" role="alert" className={`mt-3 ${BOX} ${WRAP}`}>
        {failure.text}
      </Callout>
    );
  }
  if (failure !== null) {
    return (
      <Callout variant="warn" role="status" className={`mt-3 ${BOX} ${WRAP}`}>
        {T.unchecked}{" "}
        <Button
          variant="secondary"
          size="sm"
          onClick={() => {
            preview.retry();
            onButtonGone();
          }}
        >
          {T.checkAgain}
        </Button>
      </Callout>
    );
  }
  if (plan === null || plan.points.every((p) => p.problem === undefined)) return null;
  return (
    <CannotSend
      plan={plan}
      draft={draft}
      table={table}
      fresh={preview.fresh}
      waitingId={preview.pending ? computingId : undefined}
      onFix={() => {
        edit((d) => applyFixed(d, fixedValues(plan)));
        onButtonGone();
      }}
    />
  );
}

export function MixErrors({
  id,
  errors,
  draft,
  table,
}: {
  id: string;
  errors: MixError[];
  draft: MixDraft | null;
  table: MixTable | null;
}) {
  const shown = listedErrors(errors);
  const rest = errors.length - shown.length;
  return (
    <div id={id} role="alert" className="mt-3">
      <Callout variant="error" className={`${BOX} ${WRAP} space-y-1`}>
        {shown.map((e, i) => (
          <p key={i}>
            {mixErrorText(e, draft, table)}
            {rest > 0 && i === shown.length - 1 && ` ${T.more(rest)}`}
          </p>
        ))}
      </Callout>
    </div>
  );
}

type Line = { point: number; row: number; written: number; actual: number; fixed: number };

/** 적은 대로 나가지 않거나 고치면 늘어나는 칸. */
function changedLines(plan: Plan): Line[] {
  return plan.points.flatMap((p, point) => {
    if (p.problem === undefined) return [];
    const bad = badCells(p);
    const { values } = p.problem.fixed;
    return p.targets.flatMap((written, row) =>
      bad[row] || raised({ written, fixed: values[row] })
        ? [{ point, row, written, actual: p.actual[row], fixed: values[row] }]
        : [],
    );
  });
}

const raised = (l: Pick<Line, "written" | "fixed">) =>
  l.fixed !== l.written && rateText(l.fixed) !== rateText(l.written);

function CannotSend({
  plan,
  draft,
  table,
  fresh,
  waitingId,
  onFix,
}: {
  plan: Plan;
  draft: MixDraft;
  table: MixTable;
  fresh: boolean;
  waitingId: string | undefined;
  onFix: () => void;
}) {
  const reasonId = useId();
  const one = draft.points.length === 1;
  const short = plan.points.flatMap((p, i) => (p.problem === undefined ? [] : [i]));
  const names = short.slice(0, SHOWN_NAMES).map((i) => T.quotedName(pointLabel(draft, i)));
  const rest = short.length - names.length;
  const more = overshoot(plan, draft);
  const reasons = reasonLines(plan, draft, table);
  const lines = useMemo(() => changedLines(plan), [plan]);
  const possible = fixable(plan, draft);
  const number = "whitespace-nowrap pl-[18px] text-right tabular-nums max-[760px]:pl-2.5";
  return (
    <Callout variant="warn" role="status" className={`mt-3 ${BOX} ${WRAP}`}>
      {more !== null && (
        <p className="mb-1.5 font-semibold">
          {T.overshoot(
            one ? null : pointLabel(draft, more.point),
            rateText(more.written),
            rateText(more.actual),
            more.written > 0 ? rateText(more.actual / more.written) : null,
          )}
        </p>
      )}
      <p className="mb-1.5 font-semibold">
        {T.cannotSend(one ? null : names.join(", ") + (rest > 0 ? ` ${T.more(rest)}` : ""))}
      </p>
      {reasons.slice(0, SHOWN_LINES).map((text) => (
        <p key={text} className="mb-1.5">
          {text}
        </p>
      ))}
      {reasons.length > SHOWN_LINES && (
        <p className="mb-1.5">{T.more(reasons.length - SHOWN_LINES)}</p>
      )}
      {lines.length > 0 && (
        <div className="mb-2.5 mt-1.5 overflow-x-auto">
          <table className="border-collapse text-left">
            <thead className="align-bottom text-xs [overflow-wrap:normal]">
              <tr>
                <th className="py-[3px] font-normal">{T.fixPoint}</th>
                <th className="py-[3px] pl-[18px] font-normal max-[760px]:pl-2.5">
                  {T.headRequest}
                </th>
                {[T.fixWritten, T.fixActual, T.fixValue].map((h) => (
                  <th
                    key={h}
                    className="py-[3px] pl-[18px] text-right font-normal max-[760px]:pl-2.5"
                  >
                    {h}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {lines.slice(0, SHOWN_LINES).map((l) => (
                <tr key={`${l.point}-${l.row}`}>
                  <td className="py-[3px]">{one ? T.wholeRun : pointLabel(draft, l.point)}</td>
                  <td className="py-[3px] pl-[18px] max-[760px]:pl-2.5">
                    {rowLabel(draft.rows[l.row], table).name}
                  </td>
                  <td className={`py-[3px] ${number}`}>{rateText(l.written)}</td>
                  <td className={`py-[3px] ${number}`}>{rateText(l.actual)}</td>
                  <td className={`py-[3px] ${number} ${raised(l) ? "font-bold" : ""}`}>
                    {rateText(l.fixed)}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
      {lines.length > SHOWN_LINES && (
        <p className="mb-2.5 text-xs">{T.moreLines(lines.length - SHOWN_LINES)}</p>
      )}
      <div className="mb-1.5 flex flex-wrap items-center gap-x-3 gap-y-1">
        <Button
          variant="secondary"
          size="sm"
          disabled={!fresh || !possible}
          aria-describedby={!possible ? reasonId : fresh ? undefined : waitingId}
          onClick={onFix}
        >
          {T.fix}
        </Button>
        {!possible && <span id={reasonId}>{T.fixOverLimit}</span>}
      </div>
      <p>{T.keepNote}</p>
    </Callout>
  );
}
