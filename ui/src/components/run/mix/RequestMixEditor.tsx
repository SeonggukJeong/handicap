// 요청별 목표 편집기 — 실행 창과 예약 폼이 함께 쓴다.
import { useId, useRef, type ReactNode } from "react";
import type { MixPreviewState } from "../../../api/hooks";
import { ko } from "../../../i18n/ko";
import { Callout } from "../../ui/Callout";
import { Segmented } from "../../ui/Segmented";
import { canSwitchEntry, setEntry, stepUrl, type MixDraft } from "./mixDraft";
import { MixErrorBoxContext } from "./mixErrorBox";
import { MixTargetTable } from "./MixTargetTable";
import { MixErrors, MixNotices, MixWarning } from "./MixWarning";
import type { MixStepInfo, MixTable } from "./mixTable";
import type { MixForm } from "./useMixForm";

const T = ko.mixRun;

export function RequestMixEditor({
  form,
  preview,
  chart,
  errorNote,
  children,
}: {
  form: MixForm;
  preview: MixPreviewState;
  /** 「초당 요청 수」 상자. */
  chart: ReactNode;
  /** 오류 상자 바로 아래의 한 줄. */
  errorNote?: string;
  /** 표 상자 아래. */
  children?: ReactNode;
}) {
  const errorId = useId();
  const { draft, table, errors } = form;
  const note = errorNote !== undefined && errors.length > 0 && (
    <p className="mt-2 text-sm text-slate-700">{errorNote}</p>
  );
  if (form.state === "loading" || form.state === "unpicked") {
    return (
      <p className="mb-3 text-sm text-slate-500">
        {form.state === "loading" ? T.loadingScenario : T.pickScenario}
      </p>
    );
  }
  if (draft === null && errors.length > 0) {
    return (
      <div className="mb-3">
        <MixErrors id={errorId} errors={errors} draft={draft} table={table} />
        {note}
      </div>
    );
  }
  if (draft === null || table === null) {
    const missing = form.touched ? T.noScenarioEdited : T.noScenario;
    return (
      <Callout variant="warn" role="status" className="mb-3 px-3 py-2.5">
        {form.config === null ? missing : T.noScenarioKept}
      </Callout>
    );
  }
  return (
    <MixErrorBoxContext.Provider value={errorId}>
      <div className="[overflow-wrap:anywhere] [word-break:keep-all]">
        <MixNotices notices={form.notices} className="mb-3" />
        {chart}
        <Targets
          form={form}
          draft={draft}
          table={table}
          preview={preview}
          errorId={errorId}
          note={note}
        />
        {children}
      </div>
    </MixErrorBoxContext.Provider>
  );
}

function Targets({
  form,
  draft,
  table,
  preview,
  errorId,
  note,
}: {
  form: MixForm;
  draft: MixDraft;
  table: MixTable;
  preview: MixPreviewState;
  errorId: string;
  /** 오류 상자 바로 아래. */
  note: ReactNode;
}) {
  const lockedId = useId();
  const computingId = useId();
  const title = useRef<HTMLHeadingElement>(null);
  const requests = draft.rows.some((r) => r.kind === "steps");
  const locked = requests && !canSwitchEntry(draft);
  const share = draft.entry === "share";
  const hint = !requests ? T.hintStarts : share ? T.hintShare : T.hintRate;
  const uncounted = table.steps.filter((s) => s.counts === null);
  return (
    <section className="mb-3 rounded-lg border border-slate-200 bg-white p-3.5">
      <div className="mb-2 flex flex-wrap items-center justify-between gap-x-3.5 gap-y-2">
        <div className="flex flex-wrap items-baseline gap-x-2">
          <h3 ref={title} tabIndex={-1} className="text-sm font-semibold outline-none">
            {T.editorTitle}
          </h3>
          {preview.pending && (
            <span id={computingId} className="text-xs text-slate-500">
              {T.computing}
            </span>
          )}
        </div>
        {requests && (
          <Segmented
            value={draft.entry}
            onChange={(entry) => form.edit((d) => setEntry(d, entry))}
            ariaLabel={T.entryLabel}
            ariaDescribedBy={locked ? lockedId : undefined}
            options={[
              { value: "share", label: T.entryShare, disabled: locked && !share },
              { value: "rate", label: T.entryRate, disabled: locked && share },
            ]}
          />
        )}
      </div>
      {locked && (
        <p id={lockedId} className="mb-1 text-xs text-red-700">
          {T.entryLocked}
        </p>
      )}
      {draft.rows.length > 0 && !form.errors.some((e) => e.kind === "too_many_rows") && (
        <>
          <p className="mb-2 text-xs text-slate-500">
            {hint} {draft.points.length > 1 ? T.hintManyPoints : T.hintOnePoint}
          </p>
          <MixTargetTable form={form} preview={preview} errorId={errorId} />
        </>
      )}
      <MixWarning
        form={form}
        preview={preview}
        errorId={errorId}
        computingId={computingId}
        onButtonGone={() => title.current?.focus({ preventScroll: true })}
      />
      {note}
      {uncounted.length > 0 && <Uncounted steps={uncounted} />}
      <p className="mt-3 text-xs text-slate-500">{T.flowNote}</p>
    </section>
  );
}

const SHOWN_ADDRESS = 200;
const WHY = { if: T.uncountedIf, while: T.uncountedWhile, never: T.uncountedNever } as const;
/** 이보다 많으면 높이를 묶고 스크롤한다. */
const FREE_UNCOUNTED = 8;

function Uncounted({ steps }: { steps: MixStepInfo[] }) {
  const id = useId();
  const many = steps.length > FREE_UNCOUNTED;
  return (
    <>
      <p id={id} className="mt-3 text-sm font-semibold">
        {T.uncountedTitle(steps.length)}
      </p>
      <ul
        aria-labelledby={id}
        tabIndex={many ? 0 : undefined}
        className={`mt-2 text-sm text-slate-600 ${many ? "max-h-60 overflow-y-auto" : ""}`}
      >
        {steps.map((s) => {
          const url = [...stepUrl(s)];
          const cut = url.length > SHOWN_ADDRESS;
          return (
            <li key={s.id} className="py-0.5">
              <b className="font-semibold">{s.name}</b>{" "}
              <code className="font-mono text-xs" title={cut ? stepUrl(s) : undefined}>
                {cut ? `${url.slice(0, SHOWN_ADDRESS).join("")}…` : url.join("")}
              </code>{" "}
              — {WHY[s.uncounted ?? "never"]}
            </li>
          );
        })}
      </ul>
    </>
  );
}
