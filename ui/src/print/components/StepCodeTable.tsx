import { Fragment, type ReactNode } from "react";
import { ko } from "../../i18n/ko";
import { fmtCount, fmtMs, fmtPct } from "../format";
import { middleEllipsis, requestLineBudget } from "../redact";
import type { RankedRow, StatusTag } from "../stepStatus";
import type { ReportSampleName } from "../../api/schemas";
import { hasLatency } from "../../report/hasLatency";
import type { Column } from "../stepTable";
import { MEASURE_IDS } from "../buildPrintDoc";
import {
  clipPrintValue,
  codesSummary,
  CODES_SUMMARY_TOP,
  visibleText,
  type StepCodesView,
} from "../../report/failureFields";

const C = ko.print.columns;
const S = ko.print.status;
const DASH = ko.print.fmt.noTarget;

/** 본문 폭 180mm 안의 열 폭(mm). 숫자 열은 고정, 이름 열이 나머지.
 *  p95 = 「60초 이상」(8.3pt = 2.928mm, 글자 1em 폭 + letter-spacing 0.12em 가정 ≈ 5.22em = 15.3mm)
 *  + 패딩 2.4mm + 테두리 0.26mm → 19mm(칸 안쪽 16.3mm). 이름 열 최악 = 전체 7열(`MAX_COLS`: 코드 6열 + 잔여 1열) → 180 − (15+19+6×12+16+20) = 38mm. */
const COL_MM = { count: 15, p95: 19, code: 12, residual: 16, status: 20 } as const;
const BODY_W_MM = 180;
/** 묶음 제목("응답 코드별 건수 …")이 걸치는 코드 열 폭 합의 하한. 코드 열이 1·2개뿐일 때
 *  12mm 칸에 제목이 갇혀 머리 줄이 7줄로 늘어나지 않도록, 모자란 폭을 코드 열에 고르게 나눈다
 *  (세 칸 = 흔한 2xx·4xx·5xx 표의 폭 = 제목 두 줄). */
const GROUP_MIN_MM = 36;

function columnWidths(columns: Column[]): { nameMm: number; widths: number[] } {
  const baseMm = columns.map((c) => (c.kind === "residual" ? COL_MM.residual : COL_MM.code));
  const groupMm = baseMm.reduce((a, b) => a + b, 0);
  const extra =
    columns.length > 0 && groupMm < GROUP_MIN_MM ? (GROUP_MIN_MM - groupMm) / columns.length : 0;
  const codeMm = baseMm.map((w) => w + extra);
  const fixed = COL_MM.count + COL_MM.p95 + COL_MM.status + codeMm.reduce((a, b) => a + b, 0);
  const nameMm = BODY_W_MM - fixed;
  return { nameMm, widths: [nameMm, COL_MM.count, COL_MM.p95, ...codeMm, COL_MM.status] };
}

export type TableItem =
  | { kind: "step"; row: RankedRow }
  | { kind: "remainder"; line: string; shown: number };

const TONE: Record<StatusTag, string> = {
  error: "p-bad",
  slow: "p-warn",
  hasErrors: "p-warn",
  uncounted: "p-warn",
  unknown: "p-warn",
  ok: "p-ok",
  notRun: "p-muted",
};

export function StepTableTitle({ continued, measure }: { continued: boolean; measure?: boolean }) {
  const title = continued
    ? `${ko.print.section.steps}${ko.print.section.continued}`
    : ko.print.section.steps;
  return (
    <div
      className="p-block p-block--title"
      data-measure={measure ? MEASURE_IDS.tableTitle : undefined}
    >
      <h2 className="p-h2">{title}</h2>
    </div>
  );
}

function CodeCell({ row, col }: { row: RankedRow; col: Column }) {
  if (col.kind === "residual") {
    if (!row.executed || row.residual <= 0) {
      return <td className="p-col-residual p-muted">{DASH}</td>;
    }
    return (
      <td className="p-col-residual">
        {fmtCount(row.residual)}
        {row.residualUncertain && <small>{C.residualUncertain}</small>}
      </td>
    );
  }
  const cell = row.cells[col.key];
  if (!row.executed || !cell || cell.count === 0) return <td className="p-muted">{DASH}</td>;
  const n = fmtCount(cell.count);
  if (cell.cls === "counted") {
    const cls = cell.strongest ? "p-cell--counted p-cell--strongest" : "p-cell--counted";
    return <td className={cls}>{n}</td>;
  }
  if (cell.cls === "uncounted") {
    return (
      <td className="p-cell--uncounted">
        {n}
        <small className="p-cell-tag">{C.cellUncounted}</small>
      </td>
    );
  }
  if (cell.cls === "unknown") {
    return (
      <td className="p-cell--unknown">
        {n}
        <small className="p-cell-tag">{C.cellUnknown}</small>
      </td>
    );
  }
  return <td>{n}</td>;
}

/** 실패 응답 코드 줄 — 조각을 ` · `로 잇고 코드·건수는 한 덩어리(.p-code-pair)로 묶는다. 메시지는 찍지 않는다. */
function CodesLine({ v }: { v: StepCodesView }) {
  const head = (
    <>
      {C.codesLead}
      <code>
        <bdi>{visibleText(v.codePath)}</bdi>
      </code>
      {C.codesTail}
    </>
  );
  if (v.kind === "unrecorded") {
    return (
      <div className="p-codes">
        {head}
        {C.codesUnrecorded}
      </div>
    );
  }
  const sum = codesSummary(v, CODES_SUMMARY_TOP);
  const pieces: ReactNode[] = sum.top.map((c, i) => (
    <Fragment key={`c${i}`}>
      <span className="p-code-pair">
        <code>
          <bdi>{clipPrintValue(visibleText(c.value))}</bdi>
        </code>{" "}
        <b>{fmtCount(c.count)}</b>
      </span>
      {i === sum.top.length - 1 && sum.more > 0 && C.codesMore(sum.more)}
    </Fragment>
  ));
  if (sum.unextracted > 0)
    pieces.push(
      <Fragment key="u">
        {C.codesUnextracted} <b>{fmtCount(sum.unextracted)}</b>
      </Fragment>,
    );
  if (sum.other > 0)
    pieces.push(
      <Fragment key="o">
        {C.codesOther} <b>{fmtCount(sum.other)}</b>
      </Fragment>,
    );
  return (
    <div className="p-codes">
      {head}
      {pieces.map((p, i) => (
        <Fragment key={i}>
          {i > 0 && C.kindsSep}
          {p}
        </Fragment>
      ))}
    </div>
  );
}

function StepRowView(props: {
  row: RankedRow;
  columns: Column[];
  budget: number;
  measure?: boolean;
  sample: ReportSampleName;
}) {
  const { row, columns, budget, measure, sample } = props;
  const hasTime = hasLatency(
    { count: row.count, errors: row.errorCount, notSent: row.notSent },
    sample,
  );
  const grade = row.status.grade;
  const rowCls = grade === 3 ? "p-row--bad" : grade === 2 ? "p-row--warn" : undefined;
  return (
    <tr className={rowCls} data-measure={measure ? MEASURE_IDS.rowId(row.stepId) : undefined}>
      <td className="p-l">
        <div className="p-name">{`${row.no} ${row.name}`}</div>
        {row.requestLine !== null && (
          <div className="p-req">{middleEllipsis(row.requestLine, budget)}</div>
        )}
        {row.kinds !== null && row.kinds.length > 0 && (
          <div className="p-kinds">
            {ko.print.columns.kindsLead}
            {row.kinds.map((k, i) => (
              <Fragment key={k.kind}>
                {i > 0 && ko.print.columns.kindsSep}
                {k.label} <b>{fmtCount(k.count)}</b>
              </Fragment>
            ))}
          </div>
        )}
        {row.codes !== null && <CodesLine v={row.codes} />}
      </td>
      <td>{fmtCount(row.count)}</td>
      <td className="p-nowrap">{row.executed && hasTime ? fmtMs(row.p95Ms) : DASH}</td>
      {columns.map((col) => (
        <CodeCell key={col.key} row={row} col={col} />
      ))}
      <td className="p-status">
        {row.status.tags.map((t) => (
          <div key={t} className={TONE[t]}>
            {S[t]}
          </div>
        ))}
        {row.executed && row.status.errorRate > 0 && (
          <small>{S.errorSmall(fmtPct(row.status.errorRate))}</small>
        )}
      </td>
    </tr>
  );
}

export function StepTable(props: {
  columns: Column[];
  items: TableItem[];
  measure?: boolean;
  sample?: ReportSampleName;
}) {
  const { columns, items, measure, sample = "all" } = props;
  const { nameMm, widths } = columnWidths(columns);
  const budget = requestLineBudget(nameMm);
  const total = widths.length;
  return (
    <table className="p-table p-steps">
      <colgroup>
        {widths.map((w, i) => (
          <col key={i} style={{ width: `${w}mm` }} />
        ))}
      </colgroup>
      <thead data-measure={measure ? MEASURE_IDS.tableHeader : undefined}>
        {columns.length > 0 ? (
          <>
            <tr>
              <th className="p-l" rowSpan={2}>
                {C.step}
              </th>
              <th rowSpan={2}>{C.count}</th>
              <th rowSpan={2}>{C.p95}</th>
              <th colSpan={columns.length}>{C.group}</th>
              <th rowSpan={2}>{C.status}</th>
            </tr>
            <tr>
              {columns.map((c) => (
                <th key={c.key} className={c.kind === "residual" ? "p-col-residual" : undefined}>
                  {c.label}
                  {c.sub && <small>{c.sub}</small>}
                </th>
              ))}
            </tr>
          </>
        ) : (
          <tr>
            <th className="p-l">{C.step}</th>
            <th>{C.count}</th>
            <th>{C.p95}</th>
            <th>{C.status}</th>
          </tr>
        )}
      </thead>
      <tbody>
        {items.map((it) =>
          it.kind === "step" ? (
            <StepRowView
              key={it.row.stepId}
              row={it.row}
              columns={columns}
              budget={budget}
              measure={measure}
              sample={sample}
            />
          ) : (
            <tr
              key={`remainder:${it.shown}`}
              className="p-remainder"
              data-measure={measure ? MEASURE_IDS.remainderId(it.shown) : undefined}
            >
              <td className="p-l" colSpan={total}>
                {it.line}
              </td>
            </tr>
          ),
        )}
      </tbody>
    </table>
  );
}
