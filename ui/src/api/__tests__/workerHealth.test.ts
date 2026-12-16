import { readFileSync } from "node:fs";
import nodePath from "node:path";
import {
  RunMeasuredSchema,
  WorkerHealthCauseSchema,
  WorkerHealthLiveSchema,
  WorkerLiveStateSchema,
  WorkerHealthReportSchema,
  WorkerHealthSecondsSchema,
  WorkerMeasuredSchema,
} from "../schemas";
import { api } from "../client";

// `import.meta.url`이 아니라 `__dirname` — ui/src/compare/CLAUDE.md의 fixture 읽기 함정.
const read = (name: string) =>
  JSON.parse(readFileSync(nodePath.resolve(__dirname, "../../../../testdata", name), "utf8"));
const fixture = read("worker_health_report.json");
const enums = read("worker_health_enums.json");
const live = read("worker_health_live.json");

describe("worker_health 와이어", () => {
  it("서버 고정 파일을 그대로 읽는다", () => {
    expect(WorkerHealthReportSchema.parse(fixture)).toEqual(fixture);
  });
  it("모르는 키를 거부한다", () => {
    expect(() => WorkerHealthReportSchema.parse({ ...fixture, extra: 1 })).toThrow();
  });
  it("in_window 키가 없어도 읽는다", () => {
    const rest = { ...fixture };
    delete rest.overloaded_seconds_in_window;
    expect(WorkerHealthReportSchema.parse(rest).overloaded_seconds_in_window).toBeUndefined();
  });
  it("부하기 시계 두 칸을 읽고, 없으면 거부한다(필수 키)", () => {
    const r = WorkerHealthReportSchema.parse(fixture);
    expect(r.workers[0].clock_offset_ms).toBe(2310);
    expect(r.workers[0].clock_error_ms).toBe(3);
    expect(r.workers[1].clock_offset_ms).toBeNull();
    expect(r.workers[1].clock_error_ms).toBeNull();
    for (const key of ["clock_offset_ms", "clock_error_ms"]) {
      const w = { ...fixture.workers[0] };
      delete w[key];
      expect(() =>
        WorkerHealthReportSchema.parse({ ...fixture, workers: [w, fixture.workers[1]] }),
      ).toThrow();
    }
  });
  it("적용한 시계 값 칸을 읽고(2000·null), 없거나 모르는 키는 거부한다", () => {
    const r = WorkerHealthReportSchema.parse(fixture);
    expect(r.workers[0].clock_applied_ms).toBe(2000);
    expect(r.workers[1].clock_applied_ms).toBeNull();
    const w = { ...fixture.workers[0] };
    delete w.clock_applied_ms;
    expect(() =>
      WorkerHealthReportSchema.parse({ ...fixture, workers: [w, fixture.workers[1]] }),
    ).toThrow();
    const x = { ...fixture.workers[0], extra_key: 1 };
    expect(() =>
      WorkerHealthReportSchema.parse({ ...fixture, workers: [x, fixture.workers[1]] }),
    ).toThrow();
  });
  it("낱말 목록이 서버와 같다", () => {
    expect(WorkerHealthCauseSchema.options).toEqual(enums.cause);
    expect(WorkerMeasuredSchema.options).toEqual(enums.worker_measured);
    expect(RunMeasuredSchema.options).toEqual(enums.run_measured);
  });
});

describe("worker_health_live 와이어", () => {
  it("서버 고정 파일을 그대로 읽는다", () => {
    expect(WorkerHealthLiveSchema.parse(live)).toEqual(live);
  });
  it("모르는 키를 거부한다(바깥·부하기·최신 값 모두)", () => {
    expect(() => WorkerHealthLiveSchema.parse({ ...live, extra: 1 })).toThrow();
    const w = [{ ...live.workers[0], extra: 1 }, live.workers[1]];
    expect(() => WorkerHealthLiveSchema.parse({ ...live, workers: w })).toThrow();
    const l = [
      { ...live.workers[0], latest: { ...live.workers[0].latest, extra: 1 } },
      live.workers[1],
    ];
    expect(() => WorkerHealthLiveSchema.parse({ ...live, workers: l })).toThrow();
  });
  it("낱말 목록이 서버와 같다", () => {
    expect(WorkerLiveStateSchema.options).toEqual(enums.live_state);
  });
});

const seconds = read("worker_health_seconds.json");

describe("worker_health 초별 줄 와이어", () => {
  it("초별 줄 고정 파일을 그대로 읽는다", () => {
    expect(WorkerHealthSecondsSchema.parse(seconds)).toEqual(seconds);
  });
  it("초별 줄의 모르는 키를 거부한다", () => {
    expect(() => WorkerHealthSecondsSchema.parse({ ...seconds, extra: 1 })).toThrow();
  });
  it("초별 줄 부하기 항목의 모르는 키를 거부한다", () => {
    const w = [{ ...seconds.workers[0], extra: 1 }];
    expect(() => WorkerHealthSecondsSchema.parse({ ...seconds, workers: w })).toThrow();
  });
  it("origin_ts가 null이어도 읽는다", () => {
    expect(WorkerHealthSecondsSchema.parse({ ...seconds, origin_ts: null }).origin_ts).toBeNull();
  });
  it("초별 줄 조회 주소는 run과 부하기 id를 인코딩한다", async () => {
    const fn = vi.fn().mockResolvedValue({
      ok: true,
      status: 200,
      text: () => Promise.resolve(JSON.stringify(seconds)),
    });
    vi.stubGlobal("fetch", fn);
    try {
      await api.getWorkerHealthSeconds("r/1", "w 1/α");
    } finally {
      vi.unstubAllGlobals();
    }
    expect(fn.mock.calls[0][0]).toBe(
      "/api/runs/r%2F1/worker-health/seconds?worker_id=w%201%2F%CE%B1",
    );
  });
});
