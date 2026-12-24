// 「시간에 따른 목표와 실제」의 「모두 작게」 — 요청마다 작은 그림 하나.
import { useLayoutEffect, useMemo, useRef } from "react";
import type { ReportRequestMix } from "../../../api/schemas";
import { ko } from "../../../i18n/ko";
import type { MixReportModel } from "../../../report/mixReport";
import { BUTTON, HINT } from "./mixGrid";
import { MixRequestChart } from "./MixRequestChart";
import { largest } from "./mixRows";

const T = ko.mixReport;

const HEIGHTS: [number, number, number] = [92, 56, 34];
/** 처음에 그리는 그림의 수. */
const AT_ONCE = 12;

export function MixSmallCharts({
  mix,
  model,
  width,
  colorOf,
  all,
  onAll,
  onOpen,
}: {
  mix: ReportRequestMix;
  model: MixReportModel;
  width: number; // 그림 하나의 폭
  colorOf: (row: number) => string;
  all: boolean;
  onAll: () => void;
  onOpen: (row: number) => void;
}) {
  const { requests } = model;
  const first = useMemo(() => largest(requests, AT_ONCE), [requests]);
  const shown = all ? requests : first;

  // 「나머지 그리기」를 누르면 새 그림이 줄 순서대로 사이사이에 끼어든다. 단추 바로 위에 있던 그림이
  // 화면의 같은 자리에 남게 스크롤을 맞추고, 사라진 단추의 초점은 그 다음 그림(없으면 그 그림)의 이름으로 옮긴다.
  const grid = useRef<HTMLDivElement>(null);
  const grown = useRef<{ anchor: Element; top: number } | null>(null);
  useLayoutEffect(() => {
    if (grown.current === null) return;
    const { anchor, top } = grown.current;
    grown.current = null;
    (anchor.nextElementSibling ?? anchor)
      .querySelector<HTMLElement>("button")
      ?.focus({ preventScroll: true });
    window.scrollBy(0, anchor.getBoundingClientRect().top - top);
  }, [all]);
  const drawRest = () => {
    const anchor = grid.current?.lastElementChild;
    if (anchor) grown.current = { anchor, top: anchor.getBoundingClientRect().top };
    onAll();
  };

  return (
    <>
      <div className="[container-type:inline-size]">
        <div
          ref={grid}
          className="grid grid-cols-2 gap-x-[22px] gap-y-4 [@container_(max-width:760px)]:grid-cols-1"
        >
          {shown.map((r) => (
            <div
              key={r.index}
              data-row={r.index}
              className="min-w-0 [@container_(max-width:760px)]:max-w-[520px]"
            >
              <h5 className="mb-0.5 text-[13px] leading-[1.45]">
                <button
                  type="button"
                  title={T.openBig(r.label)}
                  onClick={() => onOpen(r.index)}
                  className="flex max-w-full items-center gap-1.5 font-semibold"
                >
                  <span
                    aria-hidden="true"
                    className="h-[11px] w-[11px] flex-none rounded-[3px]"
                    style={{ backgroundColor: colorOf(r.index) }}
                  />
                  <span className="truncate">{r.label}</span>
                </button>
              </h5>
              <MixRequestChart
                mix={mix}
                model={model}
                row={r.index}
                width={width}
                heights={HEIGHTS}
                small
                color={colorOf(r.index)}
              />
            </div>
          ))}
        </div>
      </div>
      <p className={HINT}>{T.smallHint}</p>
      {shown.length < requests.length && (
        <button type="button" onClick={drawRest} className={`mt-2 ${BUTTON}`}>
          {T.drawRest(requests.length - shown.length)}
        </button>
      )}
    </>
  );
}
