// 시나리오의 흐름 목록 — 접어 두고, 펴면 흐름마다의 요청과 보고 있는 시각의 시작 횟수를 보인다.
import { useId, useMemo, useState } from "react";
import type { MixPreviewState } from "../../../api/hooks";
import { ko } from "../../../i18n/ko";
import { flattenHttpSteps, type Scenario } from "../../../scenario/model";
import { flowPasses } from "../sizing";
import { visibleText, type MixDraft } from "./mixDraft";
import { mixSeries, valuesAt } from "./mixPlan";
import type { MixTable } from "./mixTable";
import { rateText } from "./mixView";
import { useMixTime, type MixCursor } from "./useMixCursor";

const T = ko.mixRun;

type Props = {
  scenario: Scenario;
  draft: MixDraft;
  table: MixTable;
  preview: MixPreviewState;
  cursor: MixCursor;
};

export function MixFlows(props: Props) {
  const [open, setOpen] = useState(false);
  const listId = useId();
  return (
    <div className="mb-3 [overflow-wrap:anywhere] [word-break:keep-all]">
      <button
        type="button"
        aria-expanded={open}
        aria-controls={open ? listId : undefined}
        onClick={() => setOpen(!open)}
        className="text-left text-sm text-slate-600"
      >
        <span aria-hidden="true">{open ? "▾" : "▸"} </span>
        {T.flowsToggle(props.table.flows.length)}
      </button>
      {open && <Cards {...props} id={listId} />}
    </div>
  );
}

function Cards({ scenario, draft, table, preview, cursor, id }: Props & { id: string }) {
  const flows = useMemo(() => flowRequests(scenario, table), [scenario, table]);
  const series = useMemo(
    () =>
      preview.plan === null
        ? null
        : mixSeries(
            draft,
            preview.plan.points.map((p) => p.starts),
          ),
    [draft, preview.plan],
  );
  const { inside } = useMixTime(cursor, draft);
  const starts = series === null ? [] : valuesAt(series, inside);
  return (
    <ul id={id} className="mt-2 grid grid-cols-4 gap-2.5 max-[760px]:grid-cols-2">
      {table.flows.map((flow, f) => (
        <li key={f} data-flow className="min-w-0 rounded-md border border-slate-200 px-2.5 py-2">
          <b data-part className="block text-sm font-semibold">
            {flow.name === null ? T.wholeScenario : visibleText(flow.name)}
          </b>
          <small data-part className="text-xs text-slate-600 tabular-nums">
            {T.startsNow(starts[f] === undefined ? T.unknown : rateText(starts[f]))}
          </small>
          {flows[f].map((r) => (
            <div
              key={r.id}
              data-part
              className="mt-1 rounded-[5px] border border-slate-200 px-2 py-[3px] text-[13px]"
            >
              {r.text}
            </div>
          ))}
        </li>
      ))}
    </ul>
  );
}

/** 흐름마다 나가는 요청 — 시나리오 순서. 나가지 않는 것은 뺀다. */
function flowRequests(scenario: Scenario, table: MixTable): { id: string; text: string }[][] {
  const infos = new Map(table.steps.map((s) => [s.id, s]));
  return flowPasses(scenario.steps).map((pass, f) =>
    [...new Set(flattenHttpSteps(pass).map((s) => s.id))].flatMap((id) => {
      const info = infos.get(id);
      if (info === undefined || info.uncounted === "never") return [];
      if (info.counts === null) return [{ id, text: T.variesPerFlow(visibleText(info.name)) }];
      return info.counts[f] > 0
        ? [{ id, text: T.timesPerFlow(visibleText(info.name), info.counts[f]) }]
        : [];
    }),
  );
}
