// 목표와 다른 까닭 — 숫자를 함께 맞출 수 없음 · 시작하지 못함 · 흐름이 끊김.
import { useMemo, useState } from "react";
import { ko } from "../../../i18n/ko";
import {
  anyFar,
  difference,
  mixReasons,
  reasonNotes,
  type MixReason,
  type MixReportModel,
} from "../../../report/mixReport";
import { countText } from "../../run/mix/mixView";
import { BOX, BOX_HEAD, BUTTON, CELL, FRAME, HEAD, NAME, SCROLL, TABLE } from "./mixGrid";
import { signedText } from "./mixText";

const T = ko.mixReport;

/** 줄이 `FOLD_OVER`개를 넘으면 차이가 큰 `FOLDED`개만 먼저 보인다. */
const FOLD_OVER = 6;
const FOLDED = 5;

const TITLE = "text-sm font-semibold leading-[1.45]";
const LINE = "whitespace-nowrap border-slate-100 bg-white";

const byDistance = (reasons: MixReason[]): MixReason[] =>
  [...reasons].sort((a, b) => Math.abs(difference(b.row)) - Math.abs(difference(a.row)));

const partText = (v: number | null): string => (v === null || v === 0 ? "–" : signedText(v));

export function MixReasons({ model }: { model: MixReportModel }) {
  const reasons = useMemo(() => mixReasons(model), [model]);
  const [open, setOpen] = useState(() => anyFar(reasons));
  const [all, setAll] = useState(false);

  if (reasons.length === 0) {
    // 시작 횟수로 적은 run에는 요청의 목표가 없다.
    if (model.requests.length === 0) return null;
    return (
      <div className={BOX}>
        <h4 className={TITLE}>{T.reasonsTitle}</h4>
        <p className="mt-1.5">{T.reasonsNone}</p>
      </div>
    );
  }

  const sorted = byDistance(reasons);
  const worst = sorted[0].row;
  const diff = difference(worst);
  const many = reasons.length > FOLD_OVER;
  const shown = many && !all ? sorted.slice(0, FOLDED) : reasons;
  return (
    <div className={BOX}>
      <div className={open ? BOX_HEAD : undefined}>
        <h4 className={open ? TITLE : undefined}>
          <button
            type="button"
            aria-expanded={open}
            onClick={() => setOpen(!open)}
            className={open ? undefined : "text-left text-slate-600"}
          >
            <span aria-hidden="true">{open ? "▾" : "▸"} </span>
            {T.reasonsTitle}
            {!open && diff !== 0 && T.reasonsWorst(worst.label, signedText(diff))}
          </button>
        </h4>
        {open && many && (
          <button type="button" aria-expanded={all} onClick={() => setAll(!all)} className={BUTTON}>
            {all ? T.reasonsShowFewer(FOLDED) : T.reasonsShowAll(reasons.length)}
          </button>
        )}
      </div>
      {open && <ReasonTable model={model} reasons={reasons} shown={shown} />}
    </div>
  );
}

function ReasonTable({
  model,
  reasons,
  shown,
}: {
  model: MixReportModel;
  reasons: MixReason[];
  shown: MixReason[];
}) {
  const head = `${HEAD} sticky top-0 z-[2] whitespace-pre bg-white`;
  const notes = reasonNotes(model, reasons);
  return (
    <>
      <div className={FRAME}>
        <div tabIndex={0} role="group" aria-label={T.reasonsTitle} className={SCROLL}>
          <table aria-label={T.reasonsTitle} className={TABLE}>
            <thead>
              <tr>
                <th scope="col" className={`${HEAD} ${NAME} top-0 !z-[3] bg-white`}>
                  {T.headRequest}
                </th>
                <th scope="col" className={head}>
                  {T.headTarget}
                </th>
                <th scope="col" className={head}>
                  {T.headUnmatched}
                </th>
                <th scope="col" className={head}>
                  {T.notStartedTitle}
                </th>
                <th scope="col" className={head}>
                  {T.cutTitle}
                </th>
                <th scope="col" className={head}>
                  {T.headSent}
                </th>
              </tr>
            </thead>
            <tbody>
              {shown.map((r) => (
                <tr key={r.row.index}>
                  <th
                    scope="row"
                    className={`${CELL} ${NAME} border-slate-100 bg-white font-semibold`}
                  >
                    {r.row.label}
                  </th>
                  <td className={`${CELL} ${LINE}`}>{countText(r.target)}</td>
                  <td className={`${CELL} ${LINE}`}>{partText(r.unmatched)}</td>
                  <td className={`${CELL} ${LINE}`}>{partText(r.notStarted)}</td>
                  <td className={`${CELL} ${LINE}`}>{partText(r.cut)}</td>
                  <td className={`${CELL} ${LINE} font-semibold`}>{countText(r.row.sent)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </div>
      {notes.length > 0 && (
        <ul className="mt-2.5 text-slate-700">
          {notes.map((n) => (
            <li key={n.title} className="py-0.5">
              <b className="font-semibold">{n.title}</b> — {n.text}
            </li>
          ))}
        </ul>
      )}
    </>
  );
}
