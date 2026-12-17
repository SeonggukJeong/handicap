// 리포트 「초별 그림」 — 열면 부하기 한 대의 초별 줄을 받아 그림 셋을 세로로 그린다.
import { useId, useMemo, useState } from "react";
import {
  Line,
  LineChart,
  ReferenceArea,
  ReferenceLine,
  ResponsiveContainer,
  XAxis,
  YAxis,
} from "recharts";
import { useWorkerHealthSeconds } from "../../api/hooks";
import type { WorkerSeconds } from "../../api/schemas";
import { ko } from "../../i18n/ko";
import { Callout } from "../ui/Callout";
import { Select } from "../ui/Select";
import { CPU_SATURATED_PERMILLE, STALL_US, durationText } from "./format";
import type { ChartWorker } from "./reportView";
import {
  overloadedBands,
  secondTicks,
  secondsPoints,
  swapUnitOf,
  type Band,
  type SecondPoint,
} from "./secondsSeries";
import { DETAILS, SUMMARY, SUMMARY_SUB } from "./styles";

const t = ko.workerHealth;

const LINE = "#4f46e5";
const SYS_LINE = "#0f766e";
const BAND = "#fef3c7";
const GUIDE = "#f59e0b";
const AXIS_TICK = { fontSize: 11, fill: "#64748b" };

type ChartProps = {
  name: string;
  height: number;
  data: SecondPoint[];
  bands: Band[];
  ticks: number[];
  children: React.ReactNode;
  yAxis: React.ReactNode;
};

function SecondsChart({ name, height, data, bands, ticks, children, yAxis }: ChartProps) {
  return (
    <div>
      <p className="mb-0.5 text-xs text-slate-500">{name}</p>
      <div role="img" aria-label={t.chartAria(name)}>
        <ResponsiveContainer width="100%" height={height}>
          <LineChart data={data} margin={{ top: 6, right: 12, bottom: 0, left: 0 }}>
            <XAxis
              dataKey="x"
              type="number"
              domain={[-0.5, (max: number) => max + 0.5]}
              ticks={ticks}
              tickFormatter={t.tickSeconds}
              tick={AXIS_TICK}
              allowDecimals={false}
            />
            {yAxis}
            {bands.map((b) => (
              <ReferenceArea
                key={b.x1}
                x1={b.x1}
                x2={b.x2}
                fill={BAND}
                fillOpacity={1}
                stroke="none"
              />
            ))}
            {children}
          </LineChart>
        </ResponsiveContainer>
      </div>
    </div>
  );
}

function guideLabel(value: string) {
  return { value, position: "insideTopRight" as const, fontSize: 10, fill: "#92400e" };
}

function Charts({ w }: { w: WorkerSeconds }) {
  const unit = useMemo(() => swapUnitOf(w), [w]);
  const data = useMemo(() => secondsPoints(w, unit), [w, unit]);
  const bands = useMemo(() => overloadedBands(w), [w]);
  const ticks = useMemo(() => secondTicks(w.t[0], w.t[w.t.length - 1]), [w]);
  const common = { data, bands, ticks };
  return (
    <div className="flex flex-col gap-2.5">
      <SecondsChart
        {...common}
        name={t.chartDelay}
        height={160}
        yAxis={<YAxis tick={AXIS_TICK} width={44} allowDecimals={false} />}
      >
        <ReferenceLine
          y={STALL_US / 1000}
          ifOverflow="extendDomain"
          stroke={GUIDE}
          strokeDasharray="4 3"
          label={guideLabel(t.guideDelay(STALL_US / 1000))}
        />
        <Line
          dataKey="delayMs"
          stroke={LINE}
          strokeWidth={1.5}
          dot={false}
          isAnimationActive={false}
        />
      </SecondsChart>
      <SecondsChart
        {...common}
        name={t.chartCpu}
        height={160}
        yAxis={<YAxis domain={[0, 100]} tick={AXIS_TICK} width={44} />}
      >
        <ReferenceLine
          y={CPU_SATURATED_PERMILLE / 10}
          stroke={GUIDE}
          strokeDasharray="4 3"
          label={guideLabel(t.guideCpu(CPU_SATURATED_PERMILLE / 10))}
        />
        <Line
          dataKey="sysPct"
          stroke={SYS_LINE}
          strokeWidth={1.5}
          dot={false}
          isAnimationActive={false}
        />
        <Line
          dataKey="procPct"
          stroke={LINE}
          strokeWidth={1.5}
          dot={false}
          isAnimationActive={false}
        />
      </SecondsChart>
      <div className="flex flex-wrap gap-x-3.5 gap-y-1 text-xs text-slate-500">
        <span>
          <i
            className="mr-1 inline-block w-3.5 align-middle"
            style={{ borderTop: `2px solid ${LINE}` }}
          />
          {t.procCpu}
        </span>
        <span>
          <i
            className="mr-1 inline-block w-3.5 align-middle"
            style={{ borderTop: `2px solid ${SYS_LINE}` }}
          />
          {t.sysCpu}
        </span>
        <span>
          <i className="mr-1 inline-block h-2.5 w-3 align-middle" style={{ background: BAND }} />
          {t.legendOverloaded}
        </span>
      </div>
      <SecondsChart
        {...common}
        name={t.chartSwap(unit)}
        height={130}
        yAxis={<YAxis tick={AXIS_TICK} width={44} allowDecimals={unit === "GB"} interval={0} />}
      >
        <Line
          dataKey="swap"
          stroke={LINE}
          strokeWidth={1.5}
          dot={false}
          isAnimationActive={false}
        />
      </SecondsChart>
    </div>
  );
}

export function SecondsCharts({
  runId,
  workers,
  reportsPending = false,
}: {
  runId: string;
  workers: ChartWorker[];
  /** 아직 마지막 보고를 받는 중인 run — 다 받으면(false) 초별 값을 다시 읽는다. */
  reportsPending?: boolean;
}) {
  const pickId = useId();
  const [opened, setOpened] = useState(false);
  const [workerId, setWorkerId] = useState(workers[0]?.workerId ?? null);
  const q = useWorkerHealthSeconds(runId, workerId, opened, reportsPending);
  const w = q.data?.workers.find((x) => x.worker_id === workerId);

  let body;
  if (q.isError) {
    body = <Callout variant="error">{t.secondsFailed}</Callout>;
  } else if (q.data === undefined) {
    body = <p className="text-[13px] text-slate-500">{t.secondsLoading}</p>;
  } else if (w === undefined || w.t.length === 0) {
    body = <p className="text-[13px] text-slate-500">{t.secondsEmpty}</p>;
  } else {
    body = <Charts w={w} />;
  }

  return (
    <details
      className={DETAILS}
      onToggle={(e) => {
        if (e.currentTarget.open) setOpened(true);
      }}
    >
      <summary className={SUMMARY}>
        {t.secondsTitle}
        <span className={SUMMARY_SUB}>{t.secondsSub}</span>
      </summary>
      <div className="flex flex-col gap-2.5 px-3 pb-3">
        {workers.length >= 2 && (
          <div className="flex flex-wrap items-center gap-2 text-[13px] text-slate-500">
            <label htmlFor={pickId}>{t.pickWorker}</label>
            <Select
              id={pickId}
              compact
              className="!w-auto max-w-full !py-[3px] text-[13px]"
              value={workerId ?? ""}
              onChange={(e) => setWorkerId(e.target.value)}
            >
              {workers.map((c) => (
                <option key={c.workerId} value={c.workerId}>
                  {t.pickOption(
                    c.label,
                    c.overloadedSeconds > 0 ? durationText(c.overloadedSeconds) : null,
                  )}
                </option>
              ))}
            </Select>
          </div>
        )}
        {opened && body}
      </div>
    </details>
  );
}
