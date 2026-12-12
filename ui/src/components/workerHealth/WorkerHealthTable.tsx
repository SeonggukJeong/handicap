// 「부하기별 상태」 표. 부하기 이름은 글자 노드와 title로만 그린다.
import { useState } from "react";
import { ko } from "../../i18n/ko";
import type { ValueCell, WorkerRow } from "./liveView";

const t = ko.workerHealth;

const TH =
  "whitespace-nowrap border-b border-slate-200 py-1.5 pr-3 text-left font-medium text-slate-500";
const TD = "whitespace-nowrap border-b border-slate-100 py-1.5 pr-3 tabular-nums";
const TAG = "inline-block rounded-full px-2 text-xs font-semibold leading-5";

function tagOf(r: WorkerRow): { text: string; cls: string } {
  switch (r.state) {
    case "normal":
      return { text: t.tag.normal, cls: "bg-green-100 text-green-800" };
    case "overloaded":
      return {
        text: t.tag.overloaded(t.causeShort[r.cause ?? "unknown"]),
        cls: "bg-amber-100 text-amber-800",
      };
    case "silent":
      return { text: t.tag.silent, cls: "bg-amber-100 text-amber-800" };
    case "pending":
      return { text: t.tag.pending, cls: "bg-slate-100 text-slate-500" };
    case "old":
      return { text: t.tag.old, cls: "bg-slate-100 text-slate-500" };
    case "finished":
      return { text: t.tag.finished, cls: "bg-slate-100 text-slate-500" };
  }
}

function cellText(c: ValueCell | undefined): string {
  if (c === undefined) return "—";
  return c.extra !== undefined ? `${c.text} ${c.extra}` : c.text;
}

export function WorkerHealthTable({
  rows,
  summary,
  openByDefault,
}: {
  rows: WorkerRow[];
  summary: string;
  openByDefault: boolean;
}) {
  const [chosen, setChosen] = useState<boolean | null>(null);
  const open = chosen ?? openByDefault;

  return (
    <details open={open} className="mb-6 rounded-md border border-slate-200 bg-white">
      <summary
        className="cursor-pointer px-3 py-2 text-[13px] font-semibold text-slate-700"
        onClick={(e) => {
          e.preventDefault();
          setChosen(!open);
        }}
      >
        {t.tableTitle}
        <span className="ml-1.5 font-normal text-slate-500">{summary}</span>
      </summary>
      <div className="overflow-x-auto px-3 pb-3">
        <table className="w-full border-collapse text-[13px]">
          <thead>
            <tr>
              <th className={TH}>{t.colWorker}</th>
              <th className={TH}>{t.colState}</th>
              <th className={TH}>{t.delay}</th>
              <th className={TH}>{t.procCpu}</th>
              <th className={TH}>{t.sysCpu}</th>
              <th className={TH}>{t.mem}</th>
              <th className={TH}>{t.swap}</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((r) => {
              const tag = tagOf(r);
              return (
                <tr key={r.workerId}>
                  <td className={TD}>
                    <span className="block max-w-[220px] truncate" title={r.label}>
                      {r.label}
                    </span>
                  </td>
                  <td className={TD}>
                    <span className={`${TAG} ${tag.cls}`}>{tag.text}</span>
                  </td>
                  <td className={TD}>{cellText(r.values?.delay)}</td>
                  <td className={TD}>{cellText(r.values?.procCpu)}</td>
                  <td className={TD}>{cellText(r.values?.sysCpu)}</td>
                  <td className={TD}>{cellText(r.values?.mem)}</td>
                  <td className={TD}>{cellText(r.values?.swap)}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
    </details>
  );
}
