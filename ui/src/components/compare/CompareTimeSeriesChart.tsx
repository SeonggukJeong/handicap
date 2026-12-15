import { CartesianGrid, Legend, Line, LineChart, Tooltip, XAxis, YAxis } from "recharts";
import { ko } from "../../i18n/ko";
import type { OverlayRow, OverlayRun } from "../../compare/overlaySeries";
import { PageSection } from "../ui/PageSection";
import { formatAxisTick } from "../report/axisTick";

type Props = {
  title: string;
  yLabel: string;
  rows: OverlayRow[];
  runs: OverlayRun[];
  width?: number;
  height?: number;
  /** 건수·초당 값 지표만 true — y축 눈금을 K·M으로 줄인다(ms 축은 그대로). */
  compactY?: boolean;
};

// Multi-run per-second overlay. Mirrors report/TimeSeriesChart (fixed-default
// width/height, NO ResponsiveContainer → avoids the jsdom size-0 trap).
export function CompareTimeSeriesChart({
  title,
  yLabel,
  rows,
  runs,
  width = 720,
  height = 220,
  compactY = false,
}: Props) {
  return (
    <PageSection sub ariaLabel={ko.report.timeSeriesAria(title)} title={title}>
      <LineChart width={width} height={height} data={rows}>
        <CartesianGrid strokeDasharray="3 3" />
        <XAxis
          dataKey="elapsed"
          label={{ value: "seconds", position: "insideBottom", offset: -4 }}
        />
        <YAxis
          tickFormatter={compactY ? formatAxisTick : undefined}
          width={compactY ? 76 : undefined}
          label={{ value: yLabel, angle: -90, position: "insideLeft" }}
        />
        <Tooltip />
        <Legend />
        {runs.map((run) => (
          <Line
            key={run.key}
            type="monotone"
            dataKey={run.key}
            name={run.baseline ? ko.compare.overlayBaselineLabel(run.label) : run.label}
            stroke={run.color}
            connectNulls={false}
            dot={false}
            isAnimationActive={false}
          />
        ))}
      </LineChart>
    </PageSection>
  );
}
