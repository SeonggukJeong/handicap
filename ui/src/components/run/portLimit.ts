import type { PoolWorkersResponse } from "../../api/pool";
import { loadModelErrors, steadyPlan, type LoadModelState } from "./loadModel";
import { draftToStairConfig, expandStair } from "./stair";

/** 부하 PC 한 대가 TIME_WAIT 창 안에 새로 열 수 있는 연결 수의 어림 한도. */
export const PORT_LIMIT = 16_000;
/** 닫은 연결의 포트가 다시 쓸 수 있게 되기까지의 창(초). */
const WINDOW_SECONDS = 240;

export type NewConnectionLoad = { peak: number; pcs: number; perPc: number };

/** 쓸 수 있는 부하 PC 수. 풀 모드가 아니거나 아직 모르면 1. */
export function availablePcs(
  pool: PoolWorkersResponse | undefined,
  when: "now" | "later", // 실행 창 = now(실행 중 제외), 스케줄 = later(실행 중 포함)
): number {
  if (!pool?.pool_mode) return 1;
  const hosts = new Set<string>();
  let unnamed = 0; // 이름을 모르는 부하기는 저마다 다른 PC로 센다.
  for (const w of pool.workers) {
    if (w.drained || (when === "now" && w.busy)) continue;
    if (w.hostname === "") unnamed += 1;
    else hosts.add(w.hostname);
  }
  return Math.max(1, hosts.size + unnamed);
}

/** 초당 시작 수가 from에서 to까지 직선으로 바뀌는 구간. */
type Segment = { from: number; to: number; seconds: number };

function toSegments(points: { target: number; seconds: number }[]): Segment[] {
  return points.map((p, i) => ({
    from: i === 0 ? 0 : points[i - 1].target,
    to: p.target,
    seconds: p.seconds,
  }));
}

/** 가장 많이 시작되는 창 하나의 시작 수. */
function busiestWindowStarts(input: Segment[]): number {
  const segments = input.filter((g) => g.seconds > 0);
  const bounds = [0];
  for (const g of segments) bounds.push(bounds[bounds.length - 1] + g.seconds);
  const total = bounds[bounds.length - 1];

  const area = (t0: number, t1: number) =>
    segments.reduce((sum, g, i) => {
      const lo = Math.max(t0, bounds[i]) - bounds[i];
      const hi = Math.min(t1, bounds[i + 1]) - bounds[i];
      if (hi <= lo) return sum;
      const slope = (g.to - g.from) / g.seconds;
      return sum + (hi - lo) * (g.from + (slope * (lo + hi)) / 2);
    }, 0);
  if (total <= WINDOW_SECONDS) return area(0, total);

  const rate = (t: number) => {
    const i = segments.findIndex((_, k) => t <= bounds[k + 1]);
    const g = segments[i];
    return g.from + ((g.to - g.from) * (t - bounds[i])) / g.seconds;
  };
  const last = total - WINDOW_SECONDS;
  const edges = [...new Set([0, last, ...bounds, ...bounds.map((b) => b - WINDOW_SECONDS)])]
    .filter((t) => t >= 0 && t <= last)
    .sort((a, b) => a - b);
  const starts = [...edges];
  const gain = (t: number) => rate(t + WINDOW_SECONDS) - rate(t);
  for (let i = 1; i < edges.length; i++) {
    const [a, b] = [edges[i - 1], edges[i]];
    const [ga, gb] = [gain(a), gain(b)];
    // 창 넓이의 극값은 양 끝의 rate가 같아지는 자리에도 있다.
    if (ga * gb < 0) starts.push(a + ((b - a) * ga) / (ga - gb));
  }
  return Math.max(...starts.map((t) => area(t, t + WINDOW_SECONDS)));
}

function segmentsOf(s: LoadModelState): Segment[] | null {
  const errors = loadModelErrors(s);
  if (s.rateMode === "curve") {
    if (errors.stagesInvalid) return null;
    return toSegments(
      s.stages.map((x) => ({ target: Number(x.target), seconds: Number(x.duration_seconds) })),
    );
  }
  if (s.rateMode === "stair") {
    const stair = draftToStairConfig(s.stair);
    if (!stair) return null;
    return toSegments(
      expandStair(stair).map((x) => ({ target: x.target, seconds: x.duration_seconds })),
    );
  }
  if (errors.targetRpsInvalid || errors.durationInvalid || errors.steadyInvalid) return null;
  const plan = steadyPlan(s);
  const ramp = plan.kind === "send" ? plan.steady.ramp_seconds : 0;
  const target = Number(s.targetRps);
  return [
    { from: 0, to: target, seconds: ramp },
    { from: target, to: target, seconds: s.duration - ramp },
  ];
}

/** 「반복마다 새 연결」로 돌릴 때의 어림. VU run이거나 입력 오류·미리 계산 없음이면 null. */
export function newConnectionLoad(
  s: LoadModelState,
  mixPlan: { peak_starts: number; total_seconds: number } | null,
  availablePcs: number,
): NewConnectionLoad | null {
  if (s.loadModel === "closed") return null;
  let peak: number;
  let busiest: number;
  if (s.rateMode === "mix") {
    if (!mixPlan || loadModelErrors(s).mixInvalid) return null;
    peak = mixPlan.peak_starts;
    busiest = peak * Math.min(mixPlan.total_seconds, WINDOW_SECONDS);
  } else {
    const segments = segmentsOf(s);
    if (!segments) return null;
    peak = Math.max(...segments.map((g) => g.to));
    busiest = busiestWindowStarts(segments);
  }
  const inFlight = loadModelErrors(s).maxInFlightInvalid ? Infinity : Number(s.maxInFlight);
  const pcs = Math.max(1, Math.min(availablePcs, inFlight, Math.ceil(peak)));
  return { peak, pcs, perPc: Math.round(busiest / pcs) };
}
