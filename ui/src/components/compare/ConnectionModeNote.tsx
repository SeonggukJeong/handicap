import { useId, useState } from "react";
import type { connectionModeNotice } from "../../compare/connectionModeNotice";
import { ko } from "../../i18n/ko";
import { Callout } from "../ui/Callout";

/** 비교 화면의 연결 방식 안내. run이 셋 이상이면 상자 안에 접힌 run별 목록이 있다. */
export function ConnectionModeNote({
  notice,
  labels,
}: {
  notice: NonNullable<ReturnType<typeof connectionModeNotice>>;
  labels: Record<string, string>;
}) {
  const t = ko.compare;
  const name = ko.connectionMode.name;
  const [open, setOpen] = useState(false);
  const listId = useId();
  const counts = (["reuse", "per_iteration", "none"] as const)
    .map((k) => ({ name: name[k], n: notice.runs.filter((r) => r.name === k).length }))
    .filter((c) => c.n > 0);
  return (
    <div className="mb-4">
      <Callout variant="warn" role="status" className="px-3 leading-normal text-amber-900">
        <b>{notice.lead}</b> {notice.rest}
        {notice.many && (
          <>
            <div className="mt-1.5">
              <button
                type="button"
                aria-expanded={open}
                aria-controls={open ? listId : undefined}
                className="text-left text-[13px] font-semibold"
                onClick={() => setOpen((v) => !v)}
              >
                <span aria-hidden="true">{open ? "▾" : "▸"}</span>{" "}
                {t.connectionModeListToggle(counts)}
              </button>
            </div>
            {open && (
              <ul id={listId} className="mt-1 list-disc pl-5 text-[13px]">
                {notice.runs.map((r) => (
                  <li key={r.id} className="[overflow-wrap:anywhere]">
                    {r.baseline ? <b>{t.latencyBasisBaseRun}</b> : t.latencyBasisOtherRun}{" "}
                    {labels[r.id] ?? r.id} — {name[r.name]}
                  </li>
                ))}
              </ul>
            )}
          </>
        )}
      </Callout>
    </div>
  );
}
