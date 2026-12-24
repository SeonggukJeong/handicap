// 「요청별로 양을 다르게 보내기」 리포트 테스트가 함께 쓰는 run 하나.
// 시점: 평상시 0초 [10, 1] · 오픈 10초 [10, 5] · 마감 20초 [10, 21]. 반복 1, 20초.
import type { LatencyStats, Report, ReportRequestMix } from "../../api/schemas";

export type MixFixture = {
  run: Report["run"];
  dropped: number;
  request_mix: ReportRequestMix;
};

type Second = ReportRequestMix["rows"][number]["seconds"][number];

export const STARTED_AT_MS = 1_000_000;
const FIRST_SECOND = STARTED_AT_MS / 1000;

export const second = (at: number, sent: number, p95?: number, errors = 0): Second => ({
  ts_second: FIRST_SECOND + at,
  sent,
  errors,
  ...(p95 === undefined ? {} : { p95_us: p95 }),
});

const stats = (p95: number): LatencyStats => ({
  min_us: 1_000,
  mean_us: p95,
  max_us: p95,
  stdev_us: 0,
  p50_us: p95,
  p90_us: p95,
  p95_us: p95,
  p99_us: p95,
  capped: false,
});

const range = (from: number, to: number) => Array.from({ length: to - from }, (_, i) => from + i);

export function mixReportFixture(over: Partial<MixFixture> = {}): MixFixture {
  const point = (name: string, at_seconds: number, v: number[]) => ({
    name,
    at_seconds,
    targets: [...v],
    actual: [...v],
    starts: [...v],
  });
  return {
    run: {
      id: "01HXRUN000000000000000000A",
      scenario_id: "01HXSCENARIO00000000000000",
      status: "completed",
      profile: { max_in_flight: 60 },
      env: {},
      started_at: STARTED_AT_MS,
      ended_at: STARTED_AT_MS + 20_000,
      created_at: STARTED_AT_MS,
    },
    dropped: 0,
    request_mix: {
      flows: [null],
      points: [
        point("평상시", 0, [10, 1]),
        point("오픈", 10, [10, 5]),
        point("마감", 20, [10, 21]),
      ],
      length_seconds: 20,
      repeat: 1,
      started_at_ms: STARTED_AT_MS,
      rows: [
        {
          row: { steps: [{ id: "a", name: "목록 조회" }] },
          target: 200,
          planned: 200,
          started: 200,
          sent: 200,
          errors: 0,
          stats: stats(40_000),
          seconds: range(0, 20).map((t) => second(t, 10, 40_000)),
        },
        {
          row: { steps: [{ id: "b", name: "구매하기" }] },
          target: 160,
          planned: 160,
          started: 155,
          sent: 150,
          errors: 6,
          stats: stats(210_000),
          seconds: [
            ...range(1, 7).map((t) => second(t, 3, 90_000)),
            ...range(7, 10).map((t) => second(t, 4, 90_000)),
            ...range(10, 20).map((t) => second(t, 12, 210_000, t >= 14 ? 1 : 0)),
          ],
        },
      ],
      segments: [
        {
          from: 0,
          to: 1,
          start_seconds: 0,
          end_seconds: 10,
          rows: [
            { target: 100, planned: 100, sent: 100, errors: 0, p95_us: 40_000 },
            { target: 30, planned: 30, sent: 30, errors: 0, p95_us: 90_000 },
          ],
        },
        {
          from: 1,
          to: 2,
          start_seconds: 10,
          end_seconds: 20,
          rows: [
            { target: 100, planned: 100, sent: 100, errors: 0, p95_us: 40_000 },
            { target: 130, planned: 130, sent: 120, errors: 6, p95_us: 210_000 },
          ],
        },
      ],
    },
    ...over,
  };
}

/** 초별 줄을 `sec`초 앞까지만 남기고 실행이 `ranMs` 뒤에 끝난 것으로 바꾼다. 합은 건드리지 않는다. */
export function stoppedAt(f: MixFixture, sec: number, status: string, ranMs: number): MixFixture {
  return {
    ...f,
    run: { ...f.run, status, ended_at: STARTED_AT_MS + ranMs },
    request_mix: {
      ...f.request_mix,
      rows: f.request_mix.rows.map((r) => ({
        ...r,
        seconds: r.seconds.filter((s) => s.ts_second < FIRST_SECOND + sec),
      })),
    },
  };
}
