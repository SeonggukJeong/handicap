import type { StairReport, StairState } from "../../api/schemas";
import { ko } from "../../i18n/ko";
import {
  clockText,
  configLineText,
  headlineParts,
  headlineText,
  noteTexts,
  stopLineText,
  suspendedLineText,
} from "../../components/report/stair/stairFormat";
import { MEASURE_IDS } from "../buildPrintDoc";
import { buildStairRows, discardWarningSteps, type StairPrintRow } from "../stairTable";

/** 본문 폭 180mm 안의 열 폭(mm): # · 목표 · 달성 · 처리량 · p50 · p95 · p99 · 오류율 · dropped · 측정 구간 · 새 연결 · 판정. */
const WIDTHS = [6.5, 15, 15.5, 16.5, 13.3, 13.3, 13.3, 13.5, 16.5, 17.6, 16.5, 22.5];

const TONE: Record<StairState, string> = {
  ok: "p-ok",
  spike: "p-warn",
  saturated: "p-bad",
  unconfirmed: "p-warn",
  after: "p-muted",
  not_measured: "p-muted",
  emergency_stopped: "p-bad",
  partial: "p-muted",
  skipped: "p-muted",
};

/** 머리글 「이름(단위)」의 단위는 아래 줄에 둔다. */
function headerContent(label: string) {
  const m = /^(.+)\((.+)\)$/.exec(label);
  if (!m) return label;
  return (
    <>
      {m[1]}
      <small>{m[2]}</small>
    </>
  );
}

/** 측정 구간 칸(「시작–끝」)은 두 줄로 나눈다. 값이 없는 칸(「—」)은 그대로. */
function windowContent(value: string) {
  const [from, to] = value.split("–");
  if (to === undefined) return value;
  return (
    <>
      {`${from}–`}
      <br />
      {to}
    </>
  );
}

const WINDOW_CELL = 9;

/** 자동 정지 줄(노랑 = 정지, 회색 = 보류만) — 화면 StairStopLine과 같은 글자, 시각은 인쇄 시점 지역 시각. */
export function StairStop({ stair }: { stair: StairReport }) {
  const stop = stair.auto_stop?.stop;
  const text = stop ? stopLineText(stair, clockText(stop.stopped_at_ms)) : suspendedLineText(stair);
  if (!text) return null;
  return (
    <section>
      <div className={stop ? "p-note p-bold p-warn" : "p-note"}>{text}</div>
    </section>
  );
}

export function StairHeadline({ stair, short }: { stair: StairReport; short?: boolean }) {
  const lines = headlineText(stair);
  if (short) {
    const slot = headlineParts(stair).lines.find((l) => l.kind === "slot");
    return (
      <section>
        <div className="p-note p-bold">{lines[0]}</div>
        {stair.slot_limited_targets.length > 0 && slot && (
          <div className="p-note p-warn">{slot.text}</div>
        )}
        <div className="p-note">{configLineText(stair)}</div>
        <div className="p-note">{ko.print.stair.summaryNote}</div>
      </section>
    );
  }
  return (
    <section>
      {lines.map((l, i) => (
        <div key={i} className={i === 0 ? "p-note p-bold" : "p-note"}>
          {l}
        </div>
      ))}
      <div className="p-note">{configLineText(stair)}</div>
      {noteTexts(stair).map((n) => (
        <div key={n} className="p-note">
          {n}
        </div>
      ))}
    </section>
  );
}

/** 계단 표 아래 단위·측정 구간 경계 안내(화면 표 아래 줄과 같은 문구). */
export function StairUnitsNote() {
  return (
    <section>
      <div className="p-note">{ko.report.stair.unitsNote}</div>
    </section>
  );
}

export function StairTableTitle({ continued, measure }: { continued: boolean; measure?: boolean }) {
  const s = ko.print.stair;
  return (
    <div
      className="p-block p-block--title"
      data-measure={measure ? MEASURE_IDS.stairTitle : undefined}
    >
      <h3 className="p-h3">{continued ? `${s.title}${s.continued}` : s.title}</h3>
    </div>
  );
}

const MARK_TEXT = {
  lastOk: ko.report.stair.markLastOk,
  satStart: ko.report.stair.markSatStart,
  suspectStart: ko.report.stair.markSuspectStart,
} as const;

/** 행 클래스 — 포화·즉시 정지 행은 바탕, 포화(의심) 시작 행은 위 굵은 선, 마지막 정상 행은 아래 선. */
function rowClass(r: StairPrintRow): string {
  const out: string[] = [];
  if (r.mark === "satStart" || r.mark === "suspectStart") out.push("p-stair-row--start");
  if (r.mark === "lastOk") out.push("p-stair-row--lastok");
  if (r.state === "saturated" || r.state === "emergency_stopped") out.push("p-stair-row--bad");
  else if (r.state === "unconfirmed") out.push("p-stair-row--warn");
  return out.join(" ");
}

/** [from, to) 행만 그린다(측정 id = 전체 인덱스). */
export function StairPrintTable(props: {
  stair: StairReport;
  from: number;
  to: number;
  measure?: boolean;
}) {
  const { stair, from, to, measure } = props;
  const model = buildStairRows(stair);
  return (
    <table className="p-table p-stair" aria-label={ko.report.stair.tableLabel}>
      <colgroup>
        {WIDTHS.map((w, i) => (
          <col key={i} style={{ width: `${w}mm` }} />
        ))}
      </colgroup>
      <thead data-measure={measure ? MEASURE_IDS.stairHeader : undefined}>
        <tr>
          {model.columns.map((c) => (
            <th key={c}>{headerContent(c)}</th>
          ))}
        </tr>
      </thead>
      <tbody>
        {model.rows.slice(from, to).map((r) => (
          <tr
            key={r.index}
            className={rowClass(r)}
            data-measure={measure ? MEASURE_IDS.stairRowId(r.index) : undefined}
          >
            {r.cells.slice(0, 11).map((v, i) => (
              <td key={i}>{i === WINDOW_CELL ? windowContent(v) : v}</td>
            ))}
            <td className={TONE[r.state]}>
              {r.mark && <div className="p-stair-mark">{MARK_TEXT[r.mark]}</div>}
              <div className="p-status">{r.cells[11]}</div>
              {r.reasons.length > 0 && <small>{r.reasons.join(" · ")}</small>}
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

export function StairWarnings({ stair }: { stair: StairReport }) {
  return (
    <section>
      {discardWarningSteps(stair).map((s) => (
        <div key={s.index} className="p-note p-warn">
          {ko.report.stair.discardWarning(
            s.index + 1,
            (s.head_p99_ratio as number).toFixed(1),
            stair.config.discard_seconds,
          )}
        </div>
      ))}
    </section>
  );
}
