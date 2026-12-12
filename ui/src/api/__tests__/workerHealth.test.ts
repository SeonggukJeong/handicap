import { readFileSync } from "node:fs";
import nodePath from "node:path";
import {
  RunMeasuredSchema,
  WorkerHealthCauseSchema,
  WorkerHealthLiveSchema,
  WorkerLiveStateSchema,
  WorkerHealthReportSchema,
  WorkerMeasuredSchema,
} from "../schemas";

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
    const l = [{ ...live.workers[0], latest: { ...live.workers[0].latest, extra: 1 } }, live.workers[1]];
    expect(() => WorkerHealthLiveSchema.parse({ ...live, workers: l })).toThrow();
  });
  it("낱말 목록이 서버와 같다", () => {
    expect(WorkerLiveStateSchema.options).toEqual(enums.live_state);
  });
});
