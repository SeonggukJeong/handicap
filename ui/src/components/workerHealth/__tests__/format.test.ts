import { readFileSync } from "node:fs";
import nodePath from "node:path";
import {
  STALL_US,
  CPU_SATURATED_PERMILLE,
  delayText,
  cpuPctText,
  bytesText,
  durationText,
  pctText,
  intervalText,
  workerLabel,
  workerNames,
} from "../format";

describe("delayText", () => {
  it.each([
    [0, "0.0ms"],
    [2_100, "2.1ms"],
    [9_999, "9.9ms"],
    [10_000, "10ms"],
    [18_000, "18ms"],
    [230_000, "230ms"],
    [999_999, "999ms"],
    [1_000_000, "1.0초"],
    [8_010_519, "8.0초"],
    [9_999_999, "9.9초"],
  ])("%i -> %s", (input, expected) => {
    expect(delayText(input)).toBe(expected);
  });
});

describe("cpuPctText", () => {
  it.each([
    [null, "—"],
    [0, "0%"],
    [899, "89%"],
    [900, "90%"],
    [1000, "100%"],
  ])("%s -> %s", (input, expected) => {
    expect(cpuPctText(input)).toBe(expected);
  });
});

describe("bytesText", () => {
  it.each([
    [null, "—"],
    [0, "0GB"],
    [1, "1MB 미만"],
    [1_048_576, "1MB"],
    [67_108_864, "64MB"],
    [107_374_182, "102MB"],
    [107_374_183, "0.1GB"],
    [7_100_000_000, "6.6GB"],
    [17_179_869_184, "16GB"],
  ])("%s -> %s", (input, expected) => {
    expect(bytesText(input)).toBe(expected);
  });
});

describe("durationText", () => {
  it.each([
    [0, "0초"],
    [12, "12초"],
    [64, "1분 4초"],
    [120, "2분"],
    [3_723, "1시간 2분"],
  ])("%i -> %s", (input, expected) => {
    expect(durationText(input)).toBe(expected);
  });
});

describe("pctText", () => {
  it.each([
    [34, 300, "11%"],
    [1, 600, "1% 미만"],
    [300, 300, "100%"],
    [0, 300, "0%"],
    [0, 0, "—"],
    [29, 100, "29%"],
    [57, 100, "57%"],
    [29, 50, "58%"],
  ])("(%i, %i) -> %s", (part, whole, expected) => {
    expect(pctText(part, whole)).toBe(expected);
  });
});

describe("intervalText", () => {
  it.each([
    [42, 61, "42초 – 61초"],
    [42, 42, "42초"],
  ])("(%i, %i) -> %s", (s, e, expected) => {
    expect(intervalText(s, e)).toBe(expected);
  });
});

describe("workerLabel", () => {
  it.each([
    [0, "qa-pc-07", "부하기 1 · qa-pc-07"],
    [1, null, "부하기 2"],
    [2, "", "부하기 3"],
  ])("(%i, %s) -> %s", (i, host, expected) => {
    expect(workerLabel(i, host)).toBe(expected);
  });
});

it("기준값이 서버 고정 파일과 같다", () => {
  const f = JSON.parse(
    readFileSync(
      nodePath.resolve(__dirname, "../../../../../testdata/worker_health_constants.json"),
      "utf8",
    ),
  );
  expect(STALL_US).toBe(f.stall_us);
  expect(CPU_SATURATED_PERMILLE).toBe(f.cpu_saturated_permille);
});

describe("workerNames", () => {
  it("하나", () => {
    expect(workerNames([{ worker_id: "x", number: 3, hostname: "QA-PC-07" }])).toBe(
      "부하기 3 · QA-PC-07",
    );
  });
  it("셋이면 둘까지 쓰고 외 1대", () => {
    expect(
      workerNames([
        { worker_id: "a", number: 1, hostname: "A" },
        { worker_id: "b", number: 2, hostname: null },
        { worker_id: "c", number: 3, hostname: "C" },
      ]),
    ).toBe("부하기 1 · A, 부하기 2 외 1대");
  });
  it("number가 null이면 worker_id", () => {
    expect(workerNames([{ worker_id: "w-9", number: null, hostname: null }])).toBe("w-9");
  });
});
