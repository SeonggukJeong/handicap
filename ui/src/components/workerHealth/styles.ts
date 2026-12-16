// 실행 화면(띠·표)과 리포트 절이 함께 쓰는 클래스 문자열.
export const WARN_BASE =
  "flex flex-col gap-1.5 rounded-md border border-amber-300 bg-amber-50 px-3 py-2.5 text-[13px] text-amber-800";
export const DETAILS = "mb-6 rounded-md border border-slate-200 bg-white";
export const SUMMARY = "cursor-pointer px-3 py-2 text-[13px] font-semibold text-slate-700";
export const SUMMARY_SUB = "ml-1.5 font-normal text-slate-500";
export const TH =
  "whitespace-nowrap border-b border-slate-200 py-1.5 pl-0 pr-3 text-left font-medium text-slate-500";
export const TD = "whitespace-nowrap border-b border-slate-100 py-1.5 pl-0 pr-3 tabular-nums";
// 360 px 아래에서는 값과 (±…) 사이에서 줄을 바꿀 수 있게 한다.
export const CLOCK_TD = `${TD.replace("whitespace-nowrap", "whitespace-normal sm:whitespace-nowrap")} break-keep`;
// 셋째(기록) 칸은 오른쪽 여백 0 — 360 px에서 표 폭이 상자 폭과 같아 pr-3이면 넘친다.
export const CLOCK_REC_TH = TH.replace("pr-3", "pr-0");
export const CLOCK_REC_TD = TD.replace("pr-3", "pr-0");
export const CLOCK_REC_ON = "text-slate-700";
export const CLOCK_REC_OFF = "text-slate-400";
export const NOTE_TEXT = "text-[13px] text-slate-600";
export const SUMMARY_SUB_WARN = "ml-1.5 font-normal text-amber-700";
export const CLOCK_HINT =
  "rounded-md border border-amber-200 bg-amber-50 px-2.5 py-1.5 text-[13px] text-amber-800";
export const CLOCK_ERR = "text-slate-500";
export const CLOCK_UNKNOWN = "text-slate-400";
