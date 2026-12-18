// 리포트 「부하기 상태」 절 — 경고·구간 표. 판정은 서버 값만 쓴다(reportView).
import { useState } from "react";
import type { ReportBasis, WorkerHealthReport } from "../../api/schemas";
import { ko } from "../../i18n/ko";
import { PageSection } from "../ui/PageSection";
import { ClockOffsetBox } from "./ClockOffsetBox";
import { clockBoxView } from "./clockView";
import { INTERVAL_ROWS_SHOWN, sectionView, type IntervalRow } from "./reportView";
import { SecondsCharts } from "./SecondsCharts";
import { TD, TH, WARN_BASE, NOTE_TEXT } from "./styles";

const t = ko.workerHealth;

const TD_WRAP = TD.replace("whitespace-nowrap", "whitespace-normal");
const PLAIN = "rounded-md border border-slate-200 bg-white px-3 py-2 text-[13px] text-slate-500";
const OK = "rounded-md border border-green-200 bg-green-50 px-3 py-2 text-[13px] text-green-700";
const NOTE = `mt-2 ${NOTE_TEXT}`;
const MORE =
  "mt-2 rounded-md border border-slate-200 bg-white px-2.5 py-1 text-[13px] font-semibold text-accent-600";

function Plain({ title, body }: { title: string; body: string }) {
  return (
    <p className={PLAIN}>
      <b className="font-bold">{title}</b>
      {" — "}
      {body}
    </p>
  );
}

function IntervalTable({ rows, multi }: { rows: IntervalRow[]; multi: boolean }) {
  const [all, setAll] = useState(false);
  const shown = all ? rows : rows.slice(0, INTERVAL_ROWS_SHOWN);
  const rest = rows.length - shown.length;
  return (
    <>
      <div className="mt-2 overflow-x-auto">
        <table className="w-full border-collapse text-[13px]">
          <thead>
            <tr>
              {multi && <th className={TH}>{t.colWorker}</th>}
              <th className={TH}>{t.colInterval}</th>
              <th className={TH}>{t.colLength}</th>
              <th className={TH}>{t.colCause}</th>
              <th className={TH}>{t.colDelayMax}</th>
              <th className={TH}>{t.procCpu}</th>
              <th className={TH}>{t.sysCpu}</th>
              <th className={TH}>{t.colSwapGrowth}</th>
            </tr>
          </thead>
          <tbody>
            {shown.map((r) => (
              <tr key={r.key}>
                {multi && (
                  <td className={TD}>
                    <span className="block max-w-[220px] truncate" title={r.workerLabel}>
                      {r.workerLabel}
                    </span>
                  </td>
                )}
                <td className={TD}>{r.interval}</td>
                <td className={TD}>{r.length}</td>
                <td className={`${TD_WRAP} min-w-[170px]`}>{t.causeLong[r.cause]}</td>
                <td className={TD}>{r.delayMax}</td>
                <td className={TD}>{r.procCpuMax}</td>
                <td className={TD}>{r.sysCpuMax}</td>
                <td className={TD}>{r.swapGrowth}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {rest > 0 && (
        <button type="button" className={MORE} onClick={() => setAll(true)}>
          {t.moreIntervals(rest)}
        </button>
      )}
    </>
  );
}

export function WorkerHealthSection({
  runId,
  workerHealth,
  basis,
  reportsPending = false,
  notStarted = false,
}: {
  runId: string;
  workerHealth: WorkerHealthReport | undefined;
  basis: ReportBasis | undefined;
  reportsPending?: boolean;
  notStarted?: boolean;
}) {
  const view = sectionView(workerHealth, basis, notStarted);
  let body;
  if (view.kind === "none") {
    body = (
      <Plain
        title={t.reportNone}
        body={
          view.reason === "notStarted"
            ? t.reportNoneNotStarted
            : view.reason === "oldRun"
              ? t.reportNoneOldRun
              : t.reportNoneOldWorker
        }
      />
    );
  } else if (view.kind === "noSeconds") {
    body = (
      <Plain
        title={t.reportNoSeconds}
        body={view.reason === "noWindow" ? t.reportNoSecondsBody : t.reportNoSecondsInWindow}
      />
    );
  } else if (view.kind === "ok") {
    body = (
      <>
        <p className={OK}>
          <b className="font-bold">{t.reportOk}</b>
          {view.maxParts.length > 0 && <> — {t.reportOkMax(view.maxParts)}</>}
        </p>
        {view.partial && (
          <p className={NOTE}>{t.reportPartial(view.partial.total, view.partial.unmeasured)}</p>
        )}
      </>
    );
  } else {
    body = (
      <>
        <div className={WARN_BASE}>
          <span className="text-sm font-bold">{view.head}</span>
          <span>{t.reportWarnBody}</span>
          {view.inWindow !== null && <span className="text-amber-900">{view.inWindow}</span>}
        </div>
        {view.originNote !== null && <p className={NOTE}>{view.originNote}</p>}
        {view.partial && (
          <p className={NOTE}>{t.reportPartial(view.partial.total, view.partial.unmeasured)}</p>
        )}
        <IntervalTable rows={view.rows} multi={view.multi} />
      </>
    );
  }
  const chartWorkers = view.kind === "ok" || view.kind === "overloaded" ? view.chartWorkers : [];
  const box = clockBoxView(workerHealth);
  return (
    <PageSection ariaLabel={t.title} title={t.title}>
      {body}
      {/* 펼침과 고른 부하기는 SecondsCharts 안에 있다 — 상태가 바뀌어도 같은 자리에 그려야 남는다. */}
      {chartWorkers.length >= 1 && (
        <div className="mt-2">
          <SecondsCharts runId={runId} workers={chartWorkers} reportsPending={reportsPending} />
        </div>
      )}
      {box && <ClockOffsetBox box={box} />}
    </PageSection>
  );
}
