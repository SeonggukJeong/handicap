import { useId, useState } from "react";
import type { latencyBasisNotice } from "../../compare/latencyBasisNotice";
import { ko } from "../../i18n/ko";
import { LatencyBasisBadge } from "../report/LatencyBasisBar";
import { Callout } from "../ui/Callout";

/** 비교 화면의 응답 시간 기준 안내: 경고 글 + run마다 이름·기준 배지 줄. */
export function LatencyBasisNote({
  notice,
  labels,
}: {
  notice: NonNullable<ReturnType<typeof latencyBasisNotice>>;
  labels: Record<string, string>;
}) {
  const t = ko.compare;
  const [open, setOpen] = useState(false);
  const listId = useId();
  const many = notice.runs.length >= 3;
  const row = (
    <div
      id={many ? listId : undefined}
      className="mt-2.5 flex flex-wrap gap-x-5 gap-y-1 text-[13px]"
    >
      {notice.runs.map((r) => (
        <span key={r.id} className="min-w-0 [overflow-wrap:anywhere]">
          {r.baseline ? t.latencyBasisBaseRun : t.latencyBasisOtherRun}{" "}
          <b className="font-semibold text-slate-900">{labels[r.id] ?? r.id}</b>
          {" · "}
          <LatencyBasisBadge basis={r.basis} />
        </span>
      ))}
    </div>
  );
  const bodyCount = notice.runs.filter((r) => r.basis === "body").length;
  return (
    <div className="mb-4">
      <Callout variant="warn" role="status">
        {notice.text}
      </Callout>
      {many ? (
        <div className="mt-2.5">
          <button
            type="button"
            aria-expanded={open}
            aria-controls={open ? listId : undefined}
            className="text-left text-[13px] text-slate-600 hover:text-slate-900"
            onClick={() => setOpen((v) => !v)}
          >
            <span aria-hidden="true">{open ? "▾" : "▸"}</span>{" "}
            {t.latencyBasisListToggle(notice.runs.length - bodyCount, bodyCount)}
          </button>
          {open && row}
        </div>
      ) : (
        row
      )}
    </div>
  );
}
