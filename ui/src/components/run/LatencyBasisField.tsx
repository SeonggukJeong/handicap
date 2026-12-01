import { useId, useState } from "react";
import type { LatencyBasis } from "../../api/latencyBasis";
import { ko } from "../../i18n/ko";
import { Segmented } from "../ui/Segmented";

/** 실행 창·스케줄 폼 공용 「응답 시간 기준」 접이식 절. 기본 접힘 — 머리에 현재 값이 보인다. */
export function LatencyBasisField({
  value,
  defaultBasis,
  onChange,
}: {
  value: LatencyBasis;
  defaultBasis: LatencyBasis;
  onChange: (v: LatencyBasis) => void;
}) {
  const [open, setOpen] = useState(false);
  const bodyId = useId();
  const valueId = useId();
  const T = ko.latencyBasis;
  const right = value !== defaultBasis ? `${T.name[value]} · ${T.changed}` : T.name[value];
  return (
    <div className="rounded-md border border-slate-200">
      <div className="flex items-center gap-2 px-3 py-2.5 text-[13px] font-medium text-slate-900">
        <button
          type="button"
          aria-expanded={open}
          aria-controls={open ? bodyId : undefined}
          aria-describedby={valueId}
          onClick={() => setOpen((o) => !o)}
          className="flex items-center gap-2"
        >
          <span aria-hidden="true">{open ? "▾" : "▸"}</span>
          {T.title}
        </button>
        <span id={valueId} className="ml-auto font-normal text-slate-500">
          {right}
        </span>
      </div>
      {open && (
        <div id={bodyId} className="flex flex-col items-start gap-2 border-t border-slate-200 p-3">
          <Segmented<LatencyBasis>
            ariaLabel={T.title}
            value={value}
            onChange={onChange}
            options={[
              { value: "body", label: T.name.body },
              { value: "header", label: T.name.header },
            ]}
          />
          <p className="text-xs text-slate-500">{T.fieldHint}</p>
        </div>
      )}
    </div>
  );
}
