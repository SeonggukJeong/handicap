// 「시간에 따른 목표와 실제」의 「모두 작게」 — 요청마다 작은 그림 하나.
import { useLayoutEffect, useMemo, useRef } from "react";
import type { ReportRequestMix } from "../../../api/schemas";
import { ko } from "../../../i18n/ko";
import type { MixReportModel, MixRowView } from "../../../report/mixReport";
import { BUTTON, HINT } from "./mixGrid";
import { MixRequestChart } from "./MixRequestChart";

const T = ko.mixReport;

const HEIGHTS: [number, number, number] = [92, 56, 34];
const MIN_WIDTH = 300;
const MAX_WIDTH = 520;
/** 처음에 그리는 그림의 수. */
const AT_ONCE = 12;
/** 상자가 이 폭 이하면 한 줄에 하나(아래 격자의 클래스와 같은 값). */
const ONE_COLUMN = 760;
const COLUMN_GAP = 22;

/** 목표가 큰 요청 `AT_ONCE`개를 줄 순서대로. */
function largest(requests: MixRowView[]): MixRowView[] {
  return [...requests]
    .sort((a, b) => b.target - a.target || a.index - b.index)
    .slice(0, AT_ONCE)
    .sort((a, b) => a.index - b.index);
}

export function MixSmallCharts({
  mix,
  model,
  boxWidth,
  colorOf,
  all,
  onAll,
  onOpen,
}: {
  mix: ReportRequestMix;
  model: MixReportModel;
  boxWidth: number;
  colorOf: (row: number) => string;
  all: boolean;
  onAll: () => void;
  onOpen: (row: number) => void;
}) {
  const { requests } = model;
  const first = useMemo(() => largest(requests), [requests]);
  const shown = all ? requests : first;
  const column = boxWidth > ONE_COLUMN ? (boxWidth - COLUMN_GAP) / 2 : boxWidth;
  const width = Math.floor(Math.max(MIN_WIDTH, Math.min(MAX_WIDTH, column)));

  // 「나머지 그리기」 단추는 눌리면 사라지므로, 초점은 새로 그린 첫 그림의 이름으로 옮긴다.
  const grid = useRef<HTMLDivElement>(null);
  const grown = useRef<number | null>(null);
  useLayoutEffect(() => {
    if (grown.current === null) return;
    grid.current?.querySelector<HTMLElement>(`[data-row="${grown.current}"] button`)?.focus();
    grown.current = null;
  }, [all]);
  const drawRest = () => {
    grown.current = requests.find((r) => !first.includes(r))?.index ?? null;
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
            <div key={r.index} data-row={r.index} className="min-w-0">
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
