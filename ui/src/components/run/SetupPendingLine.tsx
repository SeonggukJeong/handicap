import { ko } from "../../i18n/ko";

const fmt = (n: number) => n.toLocaleString("en-US");

// 부하를 시작하기 전, 컨트롤러가 준비 스텝을 실행하는 동안의 진행 줄 (목업 5).
export function SetupPendingLine({ ok, total }: { ok: number; total: number }) {
  const t = ko.runDetail.setupPending;
  const pct = total > 0 ? Math.min(100, Math.max(0, (ok / total) * 100)) : 0;
  return (
    <div className="flex items-center gap-3 rounded-md border border-slate-200 bg-white px-3 py-2 text-sm mb-6">
      <span className="font-semibold text-slate-700">{t.label}</span>
      <span className="tabular-nums">
        <b>{fmt(ok)}</b>
        {t.ofTotal(fmt(total))}
      </span>
      <span
        role="progressbar"
        aria-label={t.barAria}
        aria-valuemin={0}
        aria-valuenow={ok}
        aria-valuemax={total}
        className="flex h-1.5 flex-1 overflow-hidden rounded-full bg-slate-100"
      >
        <i className="block h-full bg-accent-500" style={{ width: `${pct}%` }} />
      </span>
      <span className="text-xs text-slate-500">{t.tail}</span>
    </div>
  );
}
