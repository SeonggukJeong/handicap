// 인쇄 「요청별 목표와 실제」 — 문장 · 요청별 표 · 구간별 합 · 작은 그림 · 까닭.
import { Fragment, type ReactNode } from "react";
import { MixRequestChart } from "../../components/report/mix/MixRequestChart";
import { binSeconds } from "../../components/report/mix/mixChartLayout";
import { rowColors } from "../../components/report/mix/mixRows";
import { signedText } from "../../components/report/mix/mixText";
import { countText } from "../../components/run/mix/mixView";
import { formatDurationKo } from "../../i18n/duration";
import { ko } from "../../i18n/ko";
import type { LinePart } from "../../i18n/lineParts";
import { difference, isFar, reasonNotes, shareText, sumCells } from "../../report/mixReport";
import { MEASURE_IDS } from "../buildPrintDoc";
import {
  CHARTS_SHOWN,
  mixLatency,
  slowestText,
  type MixPrintModel,
  type MixTableId,
} from "../mixPrint";
import { addressEllipsis, requestLineBudget } from "../redact";

const T = ko.mixReport;
const K = ko.print.mix;
const DASH = ko.print.fmt.noTarget;

/** 이름 칸 뒤 열들의 폭(mm). 이름 칸은 본문 180mm의 나머지. */
const REQUEST_MM = [20, 20, 18, 27, 20];
const SEGMENT_MM = [20, 20, 18, 27, 46];
const REASON_MM = [20, 27, 22, 22, 20];
const NAME_MM = 180 - REQUEST_MM.reduce((a, b) => a + b, 0);
/** 주소는 이름 칸의 두 줄 남짓까지만 — 아주 긴 주소가 줄 하나를 쪽만큼 키우지 않게 가운데를 줄인다. */
const ADDRESS_CHARS = requestLineBudget(NAME_MM) * 2;

/** 폭 470으로 그려 88mm 칸에 맞춘다. */
const CHART_WIDTH = 470;
const CHART_HEIGHTS: [number, number, number] = [84, 50, 30];

type SliceProps = { mix: MixPrintModel; from: number; to: number; measure?: boolean };

function MixLead({ parts }: { parts: LinePart[] }) {
  return (
    <p className="p-mix-lead">
      {parts.map((p, i) =>
        p.strong ? <b key={i}>{p.text}</b> : <Fragment key={i}>{p.text}</Fragment>,
      )}
    </p>
  );
}

/** 절 제목과 문장만 — 요청 줄이 없는 run. */
export function MixOnly({ title, mix }: { title: string; mix: MixPrintModel }) {
  return (
    <div className="p-block--title">
      <h2 className="p-h2">{title}</h2>
      <MixLead parts={mix.lead} />
    </div>
  );
}

/** 요약본에는 문장만. */
export function MixSummary({ parts }: { parts: LinePart[] }) {
  return (
    <div className="p-mix-summary">
      <MixLead parts={parts} />
    </div>
  );
}

export function MixWhyNotes({ mix }: { mix: MixPrintModel }) {
  return (
    <ul className="p-mix-notes">
      {reasonNotes(mix.model, mix.reasons).map((n) => (
        <li key={n.title}>
          <b>{n.title}</b> — {n.text}
        </li>
      ))}
    </ul>
  );
}

function titleOf(id: MixTableId, sectionTitle: string): string {
  switch (id) {
    case "mix":
      return sectionTitle;
    case "mixseg":
      return K.segmentsTitle;
    case "mixcharts":
      return T.pictureTitle;
    case "mixwhy":
      return T.reasonsTitle;
  }
}

/** 제목 밑의 글. 이어진 쪽에는 싣지 않는다. */
function underTitle(id: MixTableId, { lead, model }: MixPrintModel): ReactNode {
  switch (id) {
    case "mix":
      return <MixLead parts={lead} />;
    case "mixseg":
      return (
        <p className="p-mix-caption">
          {K.segmentsCaption}
          {model.repeat > 1 && K.segmentsRepeat(countText(model.repeat))}
        </p>
      );
    case "mixcharts": {
      const grouped = binSeconds(model, CHART_WIDTH, true);
      return (
        <p className="p-mix-caption p-mix-caption--charts">
          {K.chartsCaption(CHARTS_SHOWN)}
          {grouped > 1 && ` ${T.grouped(formatDurationKo(grouped))}`}
        </p>
      );
    }
    case "mixwhy":
      return null;
  }
}

/** 표 하나의 제목과 [from, to) 줄. 측정 시트와 쪽이 함께 쓴다. */
export function MixPrintTable({
  id,
  sectionTitle,
  continued,
  ...slice
}: SliceProps & { id: MixTableId; sectionTitle: string; continued: boolean }) {
  const { mix, measure } = slice;
  const title = titleOf(id, sectionTitle);
  const Heading = id === "mix" ? "h2" : "h3";
  return (
    <div>
      <div
        className="p-block p-block--title"
        data-measure={measure ? MEASURE_IDS.mixTitle(id) : undefined}
      >
        <Heading className="p-h2">
          {continued ? `${title}${ko.print.section.continued}` : title}
        </Heading>
        {!continued && underTitle(id, mix)}
      </div>
      {id === "mix" && <RequestTable title={title} {...slice} />}
      {id === "mixseg" && <SegmentTable title={title} {...slice} />}
      {id === "mixcharts" && <ChartRows {...slice} />}
      {id === "mixwhy" && <ReasonTable title={title} {...slice} />}
    </div>
  );
}

/** 첫 열은 왼쪽 맞춤, 나머지는 `leftLast`인 마지막 열만 왼쪽. */
function MixTable({
  id,
  title,
  widths,
  heads,
  leftLast = false,
  measure,
  children,
}: {
  id: MixTableId;
  title: string;
  widths: number[];
  heads: string[];
  leftLast?: boolean;
  measure?: boolean;
  children: ReactNode;
}) {
  return (
    <table className="p-table p-mix" aria-label={title}>
      <colgroup>
        <col />
        {widths.map((w, i) => (
          <col key={i} style={{ width: `${w}mm` }} />
        ))}
      </colgroup>
      <thead data-measure={measure ? MEASURE_IDS.mixHeader(id) : undefined}>
        <tr>
          {heads.map((h, i) => (
            <th
              key={h}
              scope="col"
              className={i === 0 || (leftLast && i === heads.length - 1) ? "p-l" : undefined}
            >
              {h}
            </th>
          ))}
        </tr>
      </thead>
      <tbody>{children}</tbody>
    </table>
  );
}

/** 목표 · 보냄 · 차이 · 오류 네 칸. */
function CountCells(n: { target: number; sent: number; errors: number }) {
  const diff = difference(n);
  return (
    <>
      <td>{countText(n.target)}</td>
      <td>{countText(n.sent)}</td>
      <td className={isFar(diff, n.target) ? "p-warn" : undefined}>{signedText(diff)}</td>
      <td className={n.errors > 0 ? "p-bad" : undefined}>
        {n.errors > 0
          ? K.errorCell(countText(n.errors), shareText(n.errors, n.sent))
          : countText(0)}
      </td>
    </>
  );
}

function RequestTable({ title, mix, from, to, measure }: SliceProps & { title: string }) {
  return (
    <MixTable
      id="mix"
      title={title}
      widths={REQUEST_MM}
      heads={[T.headRequest, T.headTarget, T.headSent, K.headDifference, K.headErrors, K.headP95]}
      measure={measure}
    >
      {mix.model.requests.slice(from, to).map((r, i) => (
        <tr
          key={r.index}
          data-measure={measure ? MEASURE_IDS.mixRowId("mix", from + i) : undefined}
        >
          <td className="p-l">
            <b>{r.label}</b>
            {r.address !== null && (
              <small className="p-mix-address">{addressEllipsis(r.address, ADDRESS_CHARS)}</small>
            )}
          </td>
          <CountCells target={r.target} sent={r.sent} errors={r.errors ?? 0} />
          <td>{mixLatency(r.p95Us)}</td>
        </tr>
      ))}
    </MixTable>
  );
}

function SegmentTable({ title, mix, from, to, measure }: SliceProps & { title: string }) {
  const { model } = mix;
  return (
    <MixTable
      id="mixseg"
      title={title}
      widths={SEGMENT_MM}
      heads={[
        K.headSegment,
        T.headTarget,
        T.headSent,
        K.headDifference,
        K.headErrors,
        K.headSlowest,
      ]}
      leftLast
      measure={measure}
    >
      {model.segments.slice(from, to).map((g, i) => (
        <tr
          key={g.index}
          data-measure={measure ? MEASURE_IDS.mixRowId("mixseg", from + i) : undefined}
        >
          <td className="p-l">
            {g.name}
            <small>{T.timeRange(formatDurationKo(g.start), formatDurationKo(g.end))}</small>
          </td>
          <CountCells {...sumCells(model.requests.map((r) => g.cells[r.index]))} />
          <td className="p-l">{slowestText(model, g)}</td>
        </tr>
      ))}
    </MixTable>
  );
}

function ChartRows({ mix, from, to, measure }: SliceProps) {
  const { model } = mix;
  const colorOf = rowColors(model);
  return (
    <div>
      {mix.charts.slice(from, to).map((pair, i) => (
        <div
          key={from + i}
          className="p-mix-charts"
          data-measure={measure ? MEASURE_IDS.mixRowId("mixcharts", from + i) : undefined}
        >
          {pair.map(
            (row) =>
              row !== null && (
                <div key={row}>
                  <b>{model.rows[row].label}</b>
                  <MixRequestChart
                    mix={mix.mix}
                    model={model}
                    row={row}
                    width={CHART_WIDTH}
                    heights={CHART_HEIGHTS}
                    small
                    color={colorOf(row)}
                  />
                </div>
              ),
          )}
        </div>
      ))}
    </div>
  );
}

const partText = (v: number | null): string => (v === null || v === 0 ? DASH : signedText(v));

function ReasonTable({ title, mix, from, to, measure }: SliceProps & { title: string }) {
  return (
    <MixTable
      id="mixwhy"
      title={title}
      widths={REASON_MM}
      heads={[
        T.headRequest,
        T.headTarget,
        T.headUnmatched,
        T.notStartedTitle,
        T.cutTitle,
        T.headSent,
      ]}
      measure={measure}
    >
      {mix.reasons.slice(from, to).map((r, i) => (
        <tr
          key={r.row.index}
          data-measure={measure ? MEASURE_IDS.mixRowId("mixwhy", from + i) : undefined}
        >
          <td className="p-l">
            <b>{r.row.label}</b>
            {r.row.kind !== "request" && ` (${T.startCount})`}
          </td>
          <td>{countText(r.target)}</td>
          <td>{partText(r.unmatched)}</td>
          <td>{partText(r.notStarted)}</td>
          <td>{partText(r.cut)}</td>
          <td>{countText(r.row.sent)}</td>
        </tr>
      ))}
    </MixTable>
  );
}
