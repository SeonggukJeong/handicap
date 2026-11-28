import { memo, useMemo, useState, type CSSProperties, type KeyboardEvent } from "react";
import type { Baseline, JenniferPod } from "../../../api/jennifer";
import { ko } from "../../../i18n/ko";
import { linePath, loneDotsOf, type Pt } from "../../../jennifer/report/curve";
import { cpuScale } from "../../../jennifer/report/domainCalc";
import { fmtAuto, fmtClock, fmtValue } from "../../../jennifer/report/format";
import {
  DEFAULT_POD_SORT,
  filterPods,
  nextSort,
  pctOfLimit,
  POD_PAGE,
  sortPods,
  sparkTop,
  type Picked,
  type PodSort,
  type PodSortKey,
} from "../../../jennifer/report/podCalc";
import { Dots } from "./JenniferChart";
import { C, POD_COLORS } from "./tokens";

const T = ko.jennifer.report;

type Props = {
  pods: JenniferPod[];
  truncated: boolean;
  /** 지금 그래프에 선이 그려진 pod — 색 견본과 aria-selected. */
  shown: Picked[];
  onPick: (name: string) => void;
  nodeCores: number | null;
  baseline: Baseline | undefined;
};

const MONO = 'ui-monospace, "SF Mono", Menlo, Consolas, monospace';

// 목업 2026-11-28-jennifer-report-b2.html의 표 CSS. 호버·선택·포커스는 인라인으로 못 쓰는 의사 클래스라 클래스로 쓴다.
// 이 규칙은 `PodListStyle`이 낸다 — PodList는 내지 않으므로 표를 그리는 쪽(절)이 한 번 둔다.
const CSS = `
.jpl-tbl{overflow:auto;max-height:340px;border:1px solid ${C.line};border-radius:6px;margin-top:8px}
.jpl-tbl table{border-collapse:collapse;width:100%;color:${C.fg};font-size:12.5px;font-variant-numeric:tabular-nums}
.jpl-tbl th,.jpl-tbl td{padding:5px 10px;text-align:right;white-space:nowrap;border-bottom:1px solid ${C.grid}}
.jpl-tbl th:first-child,.jpl-tbl td:first-child{text-align:left}
.jpl-tbl th{position:sticky;top:0;background:${C.surface};font-weight:600;color:${C.muted};cursor:pointer;user-select:none}
.jpl-tbl th[aria-sort]{color:${C.fg}}
.jpl-tbl th.jpl-plain{cursor:default;text-align:left}
.jpl-tbl td.jpl-name{font-family:${MONO};font-size:11.5px}
.jpl-tbl td.jpl-note{color:${C.muted};text-align:left}
.jpl-tbl td.jpl-spark{text-align:left}
.jpl-tbl tbody tr{cursor:pointer}
.jpl-tbl tbody tr:hover,.jpl-tbl tbody tr[aria-selected="true"]{background:${C.accentSoft}}
.jpl-tbl tbody tr.jpl-empty{cursor:default}
.jpl-tbl tbody tr.jpl-empty:hover{background:transparent}
.jpl-tbl td.jpl-emptytd{text-align:left;color:${C.muted}}
.jpl-tbl:focus-visible,.jpl-tbl th:focus-visible,.jpl-tbl tr:focus-visible,.jpl-find:focus-visible,.jpl-more:focus-visible{outline:2px solid ${C.accent};outline-offset:2px}
`;

export function PodListStyle(): JSX.Element {
  return <style>{CSS}</style>;
}

const S = {
  row: { display: "flex", flexWrap: "wrap", gap: "8px 16px", alignItems: "center", marginTop: 8 },
  lbl: { fontSize: 13, color: C.muted, fontWeight: 400 },
  note: {
    margin: "8px 0 0",
    border: `1px solid ${C.line}`,
    borderLeft: `3px solid ${C.warnFg}`,
    background: C.warnBg,
    color: C.warnFg,
    borderRadius: 6,
    padding: "8px 12px",
    fontSize: 13,
  },
  hint: { fontSize: 12, color: C.muted, margin: "6px 0 0" },
  pct: { color: C.muted, fontWeight: 400 },
  sw: {
    display: "inline-block",
    width: 10,
    height: 10,
    borderRadius: 2,
    marginRight: 5,
    verticalAlign: -1,
  },
  moreP: { margin: "8px 0 0" },
} satisfies Record<string, CSSProperties>;

const FIND_STYLE: CSSProperties = {
  font: "inherit",
  fontSize: 13,
  padding: "4px 8px",
  border: `1px solid ${C.line}`,
  borderRadius: 6,
  background: C.surface,
  color: C.fg,
  width: 220,
  maxWidth: "100%",
};
const MORE_STYLE: CSSProperties = {
  font: "inherit",
  fontSize: 13,
  background: C.surface,
  color: C.accent,
  border: `1px solid ${C.line}`,
  borderRadius: 6,
  padding: "5px 12px",
  cursor: "pointer",
};

const COLS: { key: PodSortKey; label: string }[] = [
  { key: "name", label: T.podCol.name },
  { key: "cpu_max", label: T.podCol.cpuMax },
  { key: "cpu_avg", label: T.podCol.cpuAvg },
  { key: "heap_max", label: T.podCol.heapMax },
  { key: "mem_max", label: T.podCol.memMax },
  { key: "tps_avg", label: T.podCol.tpsAvg },
];

const N = (n: number) => n.toLocaleString("ko-KR");

function clock(ms: number): string {
  const { m, s } = fmtClock(ms);
  return T.time(m, s);
}

function noteOf(p: JenniferPod): string {
  const parts: string[] = [];
  if (p.appeared) parts.push(T.podAppeared(clock(p.first_ms)));
  if (p.gone) parts.push(T.podGone(clock(p.last_ms)));
  return parts.join(", ");
}

function Spark(p: { values: (number | null)[]; top: number }): JSX.Element {
  const n = p.values.length;
  const pts: (Pt | null)[] = p.values.map((v, i) =>
    v === null ? null : [n > 1 ? (i / (n - 1)) * 80 : 0, 17 - Math.min(1, v / p.top) * 16],
  );
  return (
    <svg width={80} height={18} viewBox="0 0 80 18" aria-hidden="true">
      <path d={linePath(pts)} fill="none" stroke={C.mean} strokeWidth={1.2} />
      <Dots
        pts={loneDotsOf(pts)}
        color={C.mean}
        keyPrefix="sp"
        mark="data-spark-lone-point"
        r={1.5}
      />
    </svg>
  );
}

type RowProps = {
  pod: JenniferPod;
  slot: number | undefined;
  factor: number;
  milli: boolean;
  cpuLimit: number | undefined;
  memLimit: number | undefined;
  top: number;
  onPick: (name: string) => void;
};

function Pct(p: { n: number | null }): JSX.Element | null {
  if (p.n === null) return null;
  return (
    <>
      {" "}
      <span style={S.pct}>{T.pctCell(p.n)}</span>
    </>
  );
}

const PodRow = memo(function PodRow(p: RowProps): JSX.Element {
  const { pod, slot, factor, milli } = p;
  const cpuMax = pod.cpu_max === null ? null : pod.cpu_max * factor;
  const cpuText = (v: number | null): string =>
    v === null ? T.none : milli ? T.kpiCpuMilli(fmtValue(v, 0)) : T.kpiCpuPct(fmtAuto(v));
  const go = () => p.onPick(pod.name);
  const onKey = (e: KeyboardEvent<HTMLTableRowElement>) => {
    if (e.target !== e.currentTarget) return;
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      go();
    }
  };
  return (
    <tr tabIndex={0} aria-selected={slot !== undefined} onClick={go} onKeyDown={onKey}>
      <td className="jpl-name">
        {slot !== undefined && <span style={{ ...S.sw, background: POD_COLORS[slot] }} />}
        {pod.name}
      </td>
      <td>
        {cpuText(cpuMax)}
        {milli && <Pct n={pctOfLimit(cpuMax, p.cpuLimit)} />}
      </td>
      <td>{cpuText(pod.cpu_avg === null ? null : pod.cpu_avg * factor)}</td>
      <td>{pod.heap_max === null ? T.none : T.kpiMb(fmtValue(pod.heap_max, 0))}</td>
      <td>
        {pod.mem_max === null ? T.none : T.kpiMb(fmtValue(pod.mem_max, 0))}
        <Pct n={pctOfLimit(pod.mem_max, p.memLimit)} />
      </td>
      <td>{pod.tps_avg === null ? T.none : fmtValue(pod.tps_avg, 1)}</td>
      <td className="jpl-spark">
        <Spark values={pod.cpu_spark} top={p.top} />
      </td>
      <td className="jpl-note">{noteOf(pod)}</td>
    </tr>
  );
});

export const PodList = memo(function PodList(p: Props): JSX.Element {
  const { pods, nodeCores, baseline, onPick } = p;
  const [sort, setSort] = useState<PodSort>(DEFAULT_POD_SORT);
  const [query, setQuery] = useState("");
  const [count, setCount] = useState(POD_PAGE);
  const { factor, milli } = cpuScale(nodeCores);

  // 칸에는 친 글자 그대로 두고, 거르고 「찾는 중인가」를 정할 때만 앞뒤 빈칸을 뺀다.
  const needle = query.trim();
  const rows = useMemo(() => filterPods(sortPods(pods, sort), needle), [pods, sort, needle]);
  const top = useMemo(() => sparkTop(pods), [pods]);
  const slots = useMemo(() => new Map(p.shown.map((s) => [s.name, s.slot])), [p.shown]);

  const paged = pods.length > POD_PAGE;
  const view = rows.slice(0, count);
  const left = rows.length - view.length;

  const sortBy = (key: PodSortKey) => {
    setSort((prev) => nextSort(prev, key));
    setCount(POD_PAGE);
  };

  return (
    <div>
      {p.truncated && (
        <p role="note" style={S.note}>
          {T.podsTruncated}
        </p>
      )}
      {paged && (
        <div style={S.row}>
          <input
            className="jpl-find"
            type="search"
            style={FIND_STYLE}
            placeholder={T.podFind}
            aria-label={T.podFind}
            value={query}
            onChange={(e) => {
              setQuery(e.target.value);
              setCount(POD_PAGE);
            }}
          />
          <span style={S.lbl}>
            {needle !== "" && T.podFound(N(rows.length))}
            {T.podShowing(N(rows.length), N(view.length))}
          </span>
        </div>
      )}
      <div className="jpl-tbl" tabIndex={0} aria-label={T.podList}>
        <table>
          <thead>
            <tr>
              {COLS.map((c) => {
                const on = sort.key === c.key;
                const go = () => sortBy(c.key);
                return (
                  <th
                    key={c.key}
                    tabIndex={0}
                    aria-sort={on ? (sort.dir < 0 ? "descending" : "ascending") : undefined}
                    onClick={go}
                    onKeyDown={(e) => {
                      if (e.key === "Enter" || e.key === " ") {
                        e.preventDefault();
                        go();
                      }
                    }}
                  >
                    {c.label}
                    {on ? (sort.dir < 0 ? " ▼" : " ▲") : ""}
                  </th>
                );
              })}
              <th className="jpl-plain">{T.podCol.spark}</th>
              <th className="jpl-plain">{T.podCol.note}</th>
            </tr>
          </thead>
          <tbody>
            {view.map((pod) => (
              <PodRow
                key={pod.name}
                pod={pod}
                slot={slots.get(pod.name)}
                factor={factor}
                milli={milli}
                cpuLimit={baseline?.cpu_limit_m}
                memLimit={baseline?.mem_limit_mb}
                top={top}
                onPick={onPick}
              />
            ))}
            {view.length === 0 && (
              <tr className="jpl-empty">
                <td className="jpl-emptytd" colSpan={8}>
                  {T.podNotFound}
                </td>
              </tr>
            )}
          </tbody>
        </table>
      </div>
      {paged && left > 0 && (
        <p style={S.moreP}>
          <button
            type="button"
            className="jpl-more"
            style={MORE_STYLE}
            onClick={() => setCount((n) => n + POD_PAGE)}
          >
            {T.podMore(N(Math.min(POD_PAGE, left)))}
          </button>
        </p>
      )}
      <p style={S.hint}>{T.podListHint}</p>
    </div>
  );
});
