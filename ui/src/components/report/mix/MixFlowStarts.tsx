// 흐름마다 몇 번 시작했는가 — 흐름 나누기가 있는 모든 run에 접힌 한 줄로.
import { useState } from "react";
import type { ReportFlowStart } from "../../../api/schemas";
import { ko } from "../../../i18n/ko";
import { shareText } from "../../../report/mixReport";
import { countText } from "../../run/mix/mixView";
import { BOX, CELL, FRAME, HEAD, PLAIN, TABLE } from "./mixGrid";

const T = ko.mixReport;
const NAME = "w-[var(--name)] min-w-[var(--name)] max-w-[var(--name)] !pl-0 !text-left";
const LINE = "border-slate-100 bg-white";

export function MixFlowStarts({ starts }: { starts: ReportFlowStart[] }) {
  const [open, setOpen] = useState(false);
  const total = starts.reduce((n, s) => n + s.count, 0);
  return (
    <div className={BOX}>
      <button
        type="button"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
        className="text-left text-slate-600"
      >
        <span aria-hidden="true">{open ? "▾" : "▸"} </span>
        {T.flowStartsTitle}
        {T.flowStartsSummary(starts.length, countText(total))}
      </button>
      {open && (
        <div className={FRAME}>
          <div className={PLAIN}>
            <table aria-label={T.flowStartsTitle} className={`${TABLE} mt-2`}>
              <thead>
                <tr>
                  <th scope="col" className={`${HEAD} ${NAME}`}>
                    {T.headFlow}
                  </th>
                  <th scope="col" className={`${HEAD} whitespace-nowrap`}>
                    {T.headStarted}
                  </th>
                  <th scope="col" className={`${HEAD} whitespace-nowrap`}>
                    {T.headShare}
                  </th>
                </tr>
              </thead>
              <tbody>
                {starts.map((s) => (
                  <tr key={s.flow}>
                    <th scope="row" className={`${CELL} ${LINE} ${NAME} font-normal`}>
                      {s.name}
                    </th>
                    <td className={`${CELL} ${LINE} whitespace-nowrap`}>
                      {T.times(countText(s.count))}
                    </td>
                    <td className={`${CELL} ${LINE} whitespace-nowrap`}>
                      {shareText(s.count, total)}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}
    </div>
  );
}
