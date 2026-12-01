import { useId, useState } from "react";
import { reportLatencyBasis } from "../../api/latencyBasis";
import type { LatencyBasisBlock, ReportSampleName } from "../../api/schemas";
import { ko } from "../../i18n/ko";
import { sampleName } from "../../report/sampleView";
import { Segmented } from "../ui/Segmented";
import { barPct, basisRows, basisValueText, scaleMax, type Pct } from "./latencyBasisView";

type Meta = { name: string; method: string; url: string };

const PCTS: { value: Pct; label: string }[] = [
  { value: "p50", label: "p50" },
  { value: "p95", label: "p95" },
  { value: "p99", label: "p99" },
];

function fillClass(selected: boolean): string {
  return selected ? "bg-accent-600" : "bg-slate-400";
}

function Track({
  label,
  us,
  max,
  selected,
}: {
  label: string;
  us: number | null;
  max: number;
  selected: boolean;
}) {
  const fill = fillClass(selected);
  return (
    <div className="grid grid-cols-[64px_minmax(0,1fr)_84px] items-center gap-2 text-xs">
      <span className="text-slate-500">{label}</span>
      <div className="h-2.5 overflow-hidden rounded-[3px] bg-slate-100">
        {us !== null && (
          <i
            className={`block h-full rounded-[3px] ${fill}`}
            style={{ width: `${barPct(us, max)}%` }}
          />
        )}
      </div>
      <span className="text-right tabular-nums text-slate-900">
        {us === null ? ko.latencyBasis.noValue : basisValueText(us)}
      </span>
    </div>
  );
}

export function LatencyBasisCompare({
  block,
  reportSteps,
  stepMeta,
  sample,
}: {
  block: LatencyBasisBlock | undefined;
  reportSteps: { step_id: string }[];
  stepMeta: Map<string, Meta>;
  sample: ReportSampleName;
}) {
  const bodyId = useId();
  const [open, setOpen] = useState(false);
  const [pct, setPct] = useState<Pct>("p50");
  if (!block?.steps || block.steps.length === 0) return null;
  const t = ko.latencyBasis;
  const selected = reportLatencyBasis({ latency_basis: block });
  const rows = basisRows(block, reportSteps, pct);
  const max = scaleMax(rows);
  const hasNull = rows.some((r) => r.header === null || r.body === null);
  const legend = (side: "header" | "body") =>
    selected === side ? t.legendSelected(t.name[side]) : t.name[side];

  return (
    <section
      aria-label={t.compareTitle}
      className="mb-6 rounded-md border border-slate-200 bg-white"
    >
      <div className="flex items-center gap-2 px-3 py-2.5 text-[13px] font-medium text-slate-900">
        <button
          type="button"
          aria-expanded={open}
          aria-controls={open ? bodyId : undefined}
          onClick={() => setOpen((o) => !o)}
          className="flex items-center gap-2"
        >
          <span aria-hidden="true">{open ? "▾" : "▸"}</span>
          {t.compareTitle}
        </button>
        {open && (
          <span className="ml-auto font-normal text-slate-500">
            <Segmented
              size="sm"
              value={pct}
              onChange={setPct}
              options={PCTS}
              ariaLabel={t.percentileAria}
            />
          </span>
        )}
      </div>
      {open && (
        <div id={bodyId} className="flex flex-col gap-2 border-t border-slate-200 p-3">
          <div className="mb-2.5 flex gap-4 text-xs text-slate-500">
            {(["header", "body"] as const).map((side) => (
              <span key={side}>
                <span
                  aria-hidden="true"
                  className={`mr-[5px] inline-block h-2.5 w-2.5 rounded-sm align-[-1px] ${fillClass(selected === side)}`}
                />
                {legend(side)}
              </span>
            ))}
          </div>
          <div className="grid grid-cols-[minmax(120px,1.1fr)_minmax(0,3fr)] items-center gap-x-4 gap-y-1.5">
            {rows.map((r, i) => {
              const m = stepMeta.get(r.stepId);
              return (
                <div key={r.stepId} className="contents">
                  {i > 0 && <div className="col-span-full my-1 border-t border-slate-100" />}
                  <div className="min-w-0 text-sm font-medium text-slate-900 [overflow-wrap:anywhere]">
                    {m?.name ?? r.stepId}
                    {m && (m.method || m.url) && (
                      <small className="block font-mono text-[11.5px] font-normal text-slate-500 [overflow-wrap:anywhere]">
                        {`${m.method} ${m.url}`.trim()}
                      </small>
                    )}
                  </div>
                  <div className="flex min-w-0 flex-col gap-[3px]">
                    <Track
                      label={t.short.header}
                      us={r.header}
                      max={max}
                      selected={selected === "header"}
                    />
                    <Track
                      label={t.short.body}
                      us={r.body}
                      max={max}
                      selected={selected === "body"}
                    />
                  </div>
                </div>
              );
            })}
          </div>
          <p className="text-xs text-slate-500">{t.sameScope(sampleName(sample))}</p>
          {hasNull && <p className="text-xs text-slate-500">{t.noValueNote}</p>}
        </div>
      )}
    </section>
  );
}
