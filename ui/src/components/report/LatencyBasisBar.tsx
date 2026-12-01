import { reportLatencyBasis } from "../../api/latencyBasis";
import type { Report } from "../../api/schemas";
import { ko } from "../../i18n/ko";

/** 이 run의 응답 시간 기준을 알리는 표지 줄. 끝난 run의 기준은 바꿀 수 없어 이름 칸은 단추가 아니다. */
export function LatencyBasisBar({ report }: { report: Pick<Report, "latency_basis" | "windows"> }) {
  if (report.windows.length === 0) return null;
  const t = ko.latencyBasis;
  const basis = reportLatencyBasis(report);
  const tone = basis === "body" ? "bg-accent-50 text-accent-800" : "bg-slate-100 text-slate-600";
  return (
    <div className="mb-3 flex flex-wrap items-center gap-x-3 gap-y-1 rounded-md border border-slate-200 bg-slate-50 px-3 py-2">
      <span className="text-[13px] font-medium text-slate-600">{t.title}</span>
      <span className={`inline-block rounded-full px-2.5 py-px text-xs font-medium ${tone}`}>
        {t.name[basis]}
      </span>
      <span className="text-xs text-slate-500">{t.reportHint[basis]}</span>
    </div>
  );
}
