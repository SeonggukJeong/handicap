import type { ConnectionMode } from "../../api/connectionMode";
import type { ConnectionStats } from "../../api/schemas";
import { ko } from "../../i18n/ko";
import { HelpTip } from "../HelpTip";
import { WholeRunBadge } from "./WholeRunBadge";

type Props = {
  stats: ConnectionStats;
  /** 부하기가 센 새 연결 수. null·생략이면 연결 표본 수(`stats.connections_opened`)를 보인다. */
  opened?: number | null;
  wholeRunBadge?: boolean;
  mode?: ConnectionMode;
  /** run이 실패·중단돼 `opened`가 받은 보고까지의 합이다. */
  partial?: boolean;
};

export function ConnectionCostCard({ stats, opened, wholeRunBadge, mode, partial = false }: Props) {
  const reusePct = (stats.reuse_ratio * 100).toFixed(1);
  const perIteration = mode === "per_iteration";
  const shownOpened = opened ?? stats.connections_opened;
  return (
    <section
      aria-label={ko.report.connectionLabel}
      className="mb-6 rounded-xl border border-slate-200 bg-white p-5 shadow-sm"
    >
      {/* HelpTip is a sibling of <h3>, NOT a child — nesting pollutes the heading accname (ui/CLAUDE.md U3). */}
      <div className="mb-1 flex items-center">
        <h3 className="text-base font-semibold">{ko.report.connectionLabel}</h3>
        <HelpTip label={ko.report.connectionLabel}>
          {ko.report.connectionHelp}
          {typeof opened === "number" && ` ${ko.report.connectionOpenedHelp}`}
        </HelpTip>
        {wholeRunBadge && <WholeRunBadge className="ml-2" />}
      </div>
      <p className="mb-4 text-xs text-slate-500">
        {perIteration
          ? ko.report.connectionBeginnerPerIteration(opened ?? null, partial)
          : ko.report.connectionBeginner(shownOpened)}
      </p>
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
        <div className="rounded-lg border border-slate-200 bg-slate-50 p-3">
          <div className="flex items-center text-xs uppercase tracking-wide text-slate-500">
            {ko.report.connectionReuse}
            <HelpTip label={ko.report.connectionReuse}>
              {perIteration
                ? ko.report.connectionReuseHelpPerIteration
                : ko.report.connectionReuseHelp}
            </HelpTip>
          </div>
          <div className="mt-1 text-2xl font-bold">{reusePct}%</div>
          <div className="mt-2 h-2 overflow-hidden rounded bg-slate-200">
            <div
              className={`h-full ${perIteration ? "bg-slate-400" : "bg-green-500"}`}
              style={{ width: `${reusePct}%` }}
            />
          </div>
        </div>
        <div className="rounded-lg border border-slate-200 bg-slate-50 p-3">
          <div className="text-xs uppercase tracking-wide text-slate-500">
            {ko.report.connectionsOpened}
          </div>
          <div className="mt-1 text-2xl font-bold">
            {perIteration ? shownOpened.toLocaleString("ko-KR") : shownOpened}
            <span className="ml-1 text-sm font-medium text-slate-500">
              {ko.report.connectionUnitCount}
            </span>
          </div>
        </div>
        <div className="rounded-lg border border-slate-200 bg-slate-50 p-3">
          <div className="flex items-center text-sm">
            <span className="mr-2 inline-block h-2.5 w-2.5 rounded-full bg-indigo-500" />
            {ko.report.connectionDns}
            <HelpTip label={ko.report.connectionDns}>{ko.report.connectionDnsHelp}</HelpTip>
            <span className="ml-auto tabular-nums text-slate-500">
              {ko.report.connectionPercentiles(stats.dns.p50_ms, stats.dns.p95_ms)}
            </span>
          </div>
          <div className="mt-2 flex items-center text-sm">
            <span className="mr-2 inline-block h-2.5 w-2.5 rounded-full bg-teal-500" />
            {ko.report.connectionConnect}
            <span className="ml-auto tabular-nums text-slate-500">
              {ko.report.connectionPercentiles(stats.connect.p50_ms, stats.connect.p95_ms)}
            </span>
          </div>
        </div>
      </div>
    </section>
  );
}
