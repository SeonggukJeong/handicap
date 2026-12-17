import {
  CartesianGrid,
  Line,
  LineChart,
  ReferenceArea,
  ReferenceLine,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from "recharts";
import { ko } from "../../i18n/ko";
import type { SteadyMarks } from "./steadyMarks";
import { PageSection } from "../ui/PageSection";
import { SampleTag } from "./SampleTag";
import { formatAxisTick } from "./axisTick";

type Point = { ts_second: number; value: number | null };

type Props = {
  title: string;
  data: Point[];
  yLabel: string;
  width?: number;
  height?: number;
  marks?: SteadyMarks | null;
  /** 표본을 바꿔 보는 동안의 표본 이름 — 제목 곁에 단다. */
  sampleTag?: string | null;
  /** 아직 다 오지 않은 첫 초의 `ts_second` — 그 초부터는 옅은 선과 노란 바탕. 없으면 그리지 않는다. */
  partialFrom?: number | null;
};

export function TimeSeriesChart({
  title,
  data,
  yLabel,
  width,
  height,
  marks,
  sampleTag,
  partialFrom,
}: Props) {
  // ts_second is unix epoch. Subtract the first one so the X axis reads as elapsed seconds.
  const t0 = data.length > 0 ? data[0].ts_second : 0;
  // 옅은 구간은 마지막 진한 점에서 이어 그려 선이 끊기지 않는다(만나는 점은 y·p 둘 다 값을 가진다).
  const split = partialFrom != null ? data.findIndex((p) => p.ts_second >= partialFrom) : -1;
  const series =
    split < 0
      ? data.map((p) => ({ x: p.ts_second - t0, y: p.value }))
      : data.map((p, i) => ({
          x: p.ts_second - t0,
          y: i < split ? p.value : null,
          p: i >= split - 1 ? p.value : null,
        }));
  const bandFrom = split < 0 ? null : series[Math.max(split - 1, 0)].x;
  const bandTo = split < 0 ? null : series[series.length - 1].x;
  const xMax = marks
    ? Math.max(
        series.length > 0 ? series[series.length - 1].x : 0,
        ...marks.bands.map((b) => b.x2),
        ...marks.lines.map((l) => l.x),
      )
    : 0;
  const chart = (
    <LineChart width={width} height={height} data={series}>
      <CartesianGrid strokeDasharray="3 3" />
      {marks ? (
        <XAxis
          dataKey="x"
          type="number"
          domain={[0, xMax]}
          allowDecimals={false}
          label={{ value: "seconds", position: "insideBottom", offset: -4 }}
        />
      ) : (
        <XAxis dataKey="x" label={{ value: "seconds", position: "insideBottom", offset: -4 }} />
      )}
      <YAxis
        tickFormatter={formatAxisTick}
        label={{ value: yLabel, angle: -90, position: "insideLeft" }}
      />
      <Tooltip payloadUniqBy={(e) => e.name} />
      {marks?.bands.map((b) => (
        <ReferenceArea
          key={b.kind}
          x1={b.x1}
          x2={b.x2}
          fill={b.kind === "ramp" ? "#94a3b8" : "#f59e0b"}
          fillOpacity={b.kind === "ramp" ? 0.22 : 0.16}
          stroke="none"
        />
      ))}
      {marks?.lines.map((l) => (
        <ReferenceLine key={l.kind} x={l.x} stroke="#475569" strokeDasharray="4 3" />
      ))}
      {bandFrom !== null && bandTo !== null && (
        <ReferenceArea x1={bandFrom} x2={bandTo} fill="#f59e0b" fillOpacity={0.16} stroke="none" />
      )}
      {split >= 0 && (
        <Line
          type="monotone"
          dataKey="p"
          name="y"
          stroke="#2563eb"
          strokeOpacity={0.4}
          dot={false}
          isAnimationActive={false}
        />
      )}
      <Line type="monotone" dataKey="y" stroke="#2563eb" dot={false} isAnimationActive={false} />
    </LineChart>
  );
  return (
    <PageSection
      sub
      ariaLabel={ko.report.timeSeriesAria(title)}
      title={title}
      titleAside={sampleTag ? <SampleTag name={sampleTag} /> : undefined}
    >
      {width != null && height != null ? (
        chart
      ) : (
        <ResponsiveContainer width="100%" height={220}>
          {chart}
        </ResponsiveContainer>
      )}
    </PageSection>
  );
}
