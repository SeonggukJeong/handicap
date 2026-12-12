// 실행 화면의 「부하기 상태」 띠 — 한 대. 판정은 서버 값만 쓴다(liveView).
import { useState } from "react";
import type { WorkerHealthLive } from "../../api/schemas";
import { ko } from "../../i18n/ko";
import { HelpTip } from "../HelpTip";
import { durationText } from "./format";
import { liveStripView, type ValueCell, type Values } from "./liveView";
import { WorkerHealthTable } from "./WorkerHealthTable";

const t = ko.workerHealth;

function Kv({
  name,
  cell,
  tone,
  help,
}: {
  name: string;
  cell: ValueCell;
  tone: "strip" | "warn";
  help?: { label: string; text: string };
}) {
  const boxCls =
    tone === "warn" ? "whitespace-nowrap text-amber-800" : "whitespace-nowrap text-slate-500";
  const bCls = tone === "warn" ? "text-amber-900" : "text-slate-800";
  return (
    <span className={boxCls}>
      {name}
      {help && <HelpTip label={help.label}>{help.text}</HelpTip>}{" "}
      <b className={`font-semibold tabular-nums ${cell.hot ? "text-red-700" : bCls}`}>
        {cell.text}
      </b>
      {cell.extra !== undefined && <> {cell.extra}</>}
    </span>
  );
}

function ValueCells({ values, tone }: { values: Values; tone: "strip" | "warn" }) {
  return (
    <>
      <Kv
        name={t.delay}
        cell={values.delay}
        tone={tone}
        help={{ label: t.delay, text: t.delayHelp }}
      />
      <Kv name={t.procCpu} cell={values.procCpu} tone={tone} />
      <Kv name={t.sysCpu} cell={values.sysCpu} tone={tone} />
      <Kv name={t.mem} cell={values.mem} tone={tone} />
      <Kv name={t.swap} cell={values.swap} tone={tone} help={{ label: t.swap, text: t.swapHelp }} />
    </>
  );
}

const STRIP_BASE =
  "flex flex-wrap items-baseline gap-x-[18px] gap-y-1 rounded-md border border-slate-200 bg-white px-3 py-2 text-[13px]";
const WARN_BASE =
  "flex flex-col gap-1.5 rounded-md border border-amber-300 bg-amber-50 px-3 py-2.5 text-[13px] text-amber-800";
const STRIP_CLS = `mb-6 ${STRIP_BASE}`;
const WARN_CLS = `mb-6 ${WARN_BASE}`;
const STRIP_MULTI_CLS = `mb-3 ${STRIP_BASE}`;
const WARN_MULTI_CLS = `mb-3 ${WARN_BASE}`;

type MultiView = Extract<NonNullable<ReturnType<typeof liveStripView>>, { kind: "multi" }>;

function MultiHead({ view }: { view: MultiView }) {
  const { head, total } = view;
  if (head === "overloaded") {
    const cause =
      view.headCause === "mixed" ? t.multiCauseMixed : t.multiCause[view.headCause ?? "unknown"];
    return (
      <div className={WARN_MULTI_CLS}>
        <span role="status" className="text-sm font-bold">
          {t.multiHead(total, view.overloaded, cause)}
        </span>
        <span>{t.multiEffect}</span>
        {view.headCause === "mixed" && <span className="text-amber-900">{t.multiActionMixed}</span>}
        {view.silent > 0 && <span>{t.multiSilentHead(total, view.silent)}</span>}
      </div>
    );
  }
  if (head === "silent") {
    return (
      <div className={WARN_MULTI_CLS}>
        <span role="status" className="text-sm font-bold">
          {t.multiSilentHead(total, view.silent)}
        </span>
        <span className="text-amber-900">{t.silentAction}</span>
      </div>
    );
  }
  const note =
    head === "allPending"
      ? t.pending
      : head === "allOld"
        ? t.oldOnly
        : head === "allFinished"
          ? t.multiAllFinished
          : null;
  return (
    <div className={STRIP_MULTI_CLS}>
      <span className="font-semibold text-slate-700">{t.title}</span>
      {note !== null && <span className="text-slate-500">{note}</span>}
      {head === "allNormal" && (
        <>
          <span className="font-semibold text-green-700">{t.normal}</span>
          <span className="whitespace-nowrap text-slate-500">
            {t.workerNoun}{" "}
            <b className="font-semibold tabular-nums text-slate-800">{t.workers(total)}</b>
          </span>
        </>
      )}
      {head === "mixed" && (
        <span className="text-slate-500">
          {view.normal > 0 ? t.multiSomeNormal(total, view.normal) : t.multiCountOnly(total)}
        </span>
      )}
    </div>
  );
}

export function WorkerHealthStrip({ live }: { live: WorkerHealthLive }) {
  const view = liveStripView(live);
  if (view === null) return null;

  if (view.kind === "multi") {
    return (
      <>
        <MultiHead view={view} />
        <WorkerHealthTable
          rows={view.rows}
          summary={view.tableSummary}
          openByDefault={view.tableOpenByDefault}
        />
      </>
    );
  }

  if (view.kind === "single-normal") {
    return (
      <div className={STRIP_CLS}>
        <span className="font-semibold text-slate-700">{t.title}</span>
        <span className="font-semibold text-green-700">{t.normal}</span>
        <ValueCells values={view.values} tone="strip" />
      </div>
    );
  }

  if (view.kind === "single-overloaded") {
    return (
      <div className={WARN_CLS}>
        <span role="status" className="text-sm font-bold">
          {t.head[view.cause]}
        </span>
        <span>{view.cause === "memory" ? t.effectMemory : t.effect}</span>
        <span className="text-amber-900">{t.action[view.cause]}</span>
        <span className="flex flex-wrap gap-x-[18px] gap-y-1 border-t border-amber-200 pt-1.5">
          <ValueCells values={view.values} tone="warn" />
          <span className="whitespace-nowrap text-amber-800">
            {t.overloadedFor}{" "}
            <b className="font-semibold tabular-nums text-amber-900">
              {durationText(view.overloadedSeconds)}
            </b>
          </span>
        </span>
      </div>
    );
  }

  if (view.tone === "warn") {
    return (
      <div className={WARN_CLS}>
        <span role="status" className="text-sm font-bold">
          {t.silentHead}
        </span>
        <span className="text-amber-900">{t.silentAction}</span>
      </div>
    );
  }
  return (
    <div className={STRIP_CLS}>
      <span className="font-semibold text-slate-700">{t.title}</span>
      <span className="text-slate-500">
        {t[view.text as "pending" | "oldOnly" | "finishedOnly"]}
      </span>
    </div>
  );
}

/**
 * 실행 중 응답에서 `worker_health_live` 키가 한 번 빠져도 띠가 깜박이지 않게
 * 같은 run에서 마지막으로 받은 값을 돌려준다. run이 바뀌거나 실행이 끝나면 지운다.
 */
// eslint-disable-next-line react-refresh/only-export-components
export function useStickyLive(
  runId: string,
  running: boolean,
  live: WorkerHealthLive | undefined,
): WorkerHealthLive | undefined {
  const [mem, setMem] = useState<{ runId: string; live: WorkerHealthLive } | null>(null);

  if (!running) {
    if (mem !== null) setMem(null);
    return undefined;
  }
  if (live !== undefined) {
    if (mem === null || mem.runId !== runId || mem.live !== live) setMem({ runId, live });
    return live;
  }
  if (mem !== null && mem.runId !== runId) {
    setMem(null);
    return undefined;
  }
  return mem?.live;
}
