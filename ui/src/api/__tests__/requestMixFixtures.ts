/** 서버가 보내는 요청별 목표 run 설정 모양(spec R2). 없는 선택 키는 생략한다. */
export const RATE_MIX = {
  entry: "rate",
  rows: [
    { steps: [{ id: "01A", url: "GET {{base}}/races" }] },
    {
      steps: [
        { id: "01B", url: "GET {{base}}/odds" },
        { id: "01C", url: "GET {{base}}/odds/" },
      ],
    },
    { flow: "대기열 확인" },
  ],
  points: [
    { name: "발매 시작", at_seconds: 0, values: [40, 40, 1] },
    { name: "마감", at_seconds: 660, values: [40, 500, 1] },
  ],
  repeat: 2,
};

export const SHARE_MIX = {
  entry: "share",
  rows: RATE_MIX.rows,
  points: [
    { name: "발매 시작", at_seconds: 0, total_rps: 100, values: [50, 50, 1] },
    { name: "마감", at_seconds: 660, total_rps: 540, values: [10, 90, 1] },
  ],
  repeat: 2,
};

export const START_MIX = {
  entry: "rate",
  rows: [{ start: true }],
  points: [{ name: "", at_seconds: 0, values: [20] }],
  repeat: 1,
  length_seconds: 1320,
};

/** 저장된 요청별 목표 run의 `profile`. */
export function mixProfile(mix: unknown = RATE_MIX) {
  return {
    vus: 0,
    ramp_up_seconds: 0,
    duration_seconds: 0,
    loop_breakdown_cap: 256,
    http_timeout_seconds: 30,
    data_binding: null,
    criteria: null,
    think_time: null,
    think_seed: null,
    target_rps: null,
    max_in_flight: 30,
    measure_phases: false,
    request_mix: mix,
  };
}
