import { useEffect } from "react";
import { ko } from "../../i18n/ko";
import { useScenarioEditor, type FlowNotice as Notice } from "../../scenario/store";

const SHOWN_MS = 4200;

function noticeText(n: Notice): string {
  switch (n.kind) {
    case "flowGone":
      return ko.editor.noticeFlowGone(n.name);
    case "mixGone":
      return ko.editor.noticeMixGone;
    case "onlyFlowAdded":
      return ko.editor.noticeOnlyFlowAdded(n.name);
  }
}

/** 흐름에 저절로 일어난 일을 잠깐 알린다. 같은 일이 다시 나면 새 객체라 시간을 새로 센다. */
export function FlowNotice() {
  const notice = useScenarioEditor((s) => s.flowNotice);
  const clear = useScenarioEditor((s) => s.clearFlowNotice);
  useEffect(() => {
    if (notice === null) return;
    const timer = setTimeout(clear, SHOWN_MS);
    return () => clearTimeout(timer);
  }, [notice, clear]);

  if (notice === null) return null;
  return (
    <div
      role="status"
      className="fixed bottom-5 left-1/2 z-[60] w-max max-w-[calc(100vw-32px)] -translate-x-1/2 break-keep rounded-md bg-slate-900 px-4 py-[9px] text-sm text-white [overflow-wrap:anywhere]"
    >
      {noticeText(notice)}
    </div>
  );
}
