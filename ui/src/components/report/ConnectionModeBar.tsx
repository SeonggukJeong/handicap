import type { ConnectionName } from "../../api/connectionMode";
import type { Report } from "../../api/schemas";
import { ko } from "../../i18n/ko";
import { isPartialRun } from "../../report/partialRun";
import { WholeRunBadge } from "./WholeRunBadge";

export function ConnectionModeBadge({ name }: { name: ConnectionName }) {
  const tone =
    name === "per_iteration" ? "bg-accent-50 text-accent-800" : "bg-slate-100 text-slate-600";
  return (
    <span
      className={`inline-block whitespace-nowrap rounded-full px-2.5 py-px text-xs font-medium ${tone}`}
    >
      {ko.connectionMode.name[name]}
    </span>
  );
}

/** 이 run의 연결 방식과 새 연결 수를 알리는 표지 줄. 저장된 값이 없는 run은 「기록 없음」이다. */
export function ConnectionModeBar({
  report,
  wholeRunBadge,
}: {
  report: Pick<Report, "connections" | "windows" | "run">;
  wholeRunBadge?: boolean;
}) {
  if (report.windows.length === 0) return null;
  const t = ko.connectionMode;
  const c = report.connections;
  const partial = isPartialRun(report.run.status);
  const desc =
    c === undefined ? t.noRecord : c.mode === "reuse" ? t.reportReuseDesc : t.perIteration.desc;
  return (
    <div className="mb-3 flex flex-wrap items-center gap-x-3 gap-y-1 rounded-md border border-slate-200 bg-slate-50 px-3 py-2">
      <span className="text-[13px] font-medium text-slate-600">{t.title}</span>
      <ConnectionModeBadge name={c?.mode ?? "none"} />
      {c && (
        <span className="text-[13px] font-semibold tabular-nums text-slate-700">
          {c.opened === null
            ? t.openedUnknown
            : partial
              ? `${t.opened(c.opened)} ${t.partial}`
              : t.opened(c.opened)}
        </span>
      )}
      {wholeRunBadge && c && c.opened !== null && <WholeRunBadge />}
      <span className="text-xs text-slate-500">{desc}</span>
    </div>
  );
}
