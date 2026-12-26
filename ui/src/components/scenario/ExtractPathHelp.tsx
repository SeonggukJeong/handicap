import { useId, useState } from "react";
import { ko } from "../../i18n/ko";
import { CodeText } from "../ui/CodeText";

/** 「값 추출」 구획의 「JSON 경로 쓰는 법」. 접힌 채 시작하고 펼침은 저장하지 않는다. */
export function ExtractPathHelp() {
  const [open, setOpen] = useState(false);
  const panelId = useId();
  const help = ko.editor.extractPathHelp;
  return (
    <>
      <button
        type="button"
        className="self-start text-left text-xs text-accent-700"
        aria-expanded={open}
        aria-controls={open ? panelId : undefined}
        onClick={() => setOpen(!open)}
      >
        <span aria-hidden="true">{open ? "▾" : "▸"}</span> {help.title}
      </button>
      {open && (
        <div
          id={panelId}
          className="rounded-md border border-slate-200 bg-slate-50 px-2.5 py-2 text-xs text-slate-700 [overflow-wrap:anywhere] [word-break:keep-all]"
        >
          <p className="mb-1.5">{help.lead}</p>
          <div className="flex flex-col gap-[3px]">
            {help.rows.map((row) => (
              <div key={row.label} className="flex flex-wrap gap-x-2">
                <span className="flex-[0_0_128px] text-slate-500">
                  <CodeText text={row.label} />
                </span>
                <code className="font-mono text-slate-900">{row.examples.join(" · ")}</code>
              </div>
            ))}
          </div>
          <div className="mt-2 border-t border-slate-200 pt-1.5">
            <div className="font-semibold text-slate-600">{help.cannotTitle}</div>
            <ul className="mt-0.5 list-disc pl-4">
              {help.cannot.map((line) => (
                <li key={line}>
                  <CodeText text={line} />
                </li>
              ))}
            </ul>
          </div>
          <p className="mt-2 text-slate-500">{help.regex}</p>
        </div>
      )}
    </>
  );
}
