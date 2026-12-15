import { Bar, BarChart, CartesianGrid, ResponsiveContainer, Tooltip, XAxis, YAxis } from "recharts";
import type { HistogramBucket } from "../../api/schemas";
import { ko } from "../../i18n/ko";
import { PageSection } from "../ui/PageSection";
import { formatLatency } from "./format";
import { formatAxisTick } from "./axisTick";

type Props = {
  buckets: HistogramBucket[];
  width?: number;
  height?: number;
};

export function LatencyHistogramChart({ buckets, width, height }: Props) {
  // Buckets are already log-spaced from the backend; render as a categorical bar
  // chart (equal-width bars) labelled by the bucket's lower edge. The log scale
  // is baked into the boundaries — do NOT use a Recharts log axis (finicky for bars).
  type Datum = { label: string; range: string; count: number };
  const data: Datum[] = buckets.map((b) => ({
    label: formatLatency(b.lower_us),
    range: `${formatLatency(b.lower_us)} – ${formatLatency(b.upper_us)}`,
    count: b.count,
  }));
  const isEmpty = data.length === 0;
  const chart = (
    <BarChart width={width} height={height} data={data}>
      <CartesianGrid strokeDasharray="3 3" />
      <XAxis dataKey="label" interval="preserveStartEnd" />
      <YAxis
        tickFormatter={formatAxisTick}
        label={{ value: "count", angle: -90, position: "insideLeft" }}
      />
      <Tooltip
        labelFormatter={(_label, payload) => {
          const datum = payload?.[0]?.payload as Datum | undefined;
          return datum?.range ?? "";
        }}
      />
      <Bar dataKey="count" fill="#16a34a" isAnimationActive={false} />
    </BarChart>
  );
  return (
    <PageSection sub ariaLabel={ko.report.latencyHistogramLabel} title={ko.report.latencyDistTitle}>
      {isEmpty ? (
        <p className="text-slate-500 text-sm italic">{ko.report.noLatencyData}</p>
      ) : width != null && height != null ? (
        chart
      ) : (
        <ResponsiveContainer width="100%" height={240}>
          {chart}
        </ResponsiveContainer>
      )}
    </PageSection>
  );
}
