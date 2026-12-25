//! 계단 시험 자동 정지의 순수 규칙(포화 정지·즉시 정지)과 정지 기록 타입 (spec §4.2·§4.6).
//! 기록 타입의 직렬화는 `runs.auto_stop_json`·`RunResponse.auto_stop`의 와이어 계약이다 —
//! `Option`은 키를 생략하지 않고 항상 `null`로 낸다(`StopInfo::first_bad_step`만 `None`이면 키 생략).

use serde::{Deserialize, Serialize};

use crate::stair::{BandKind, EmergencyStop, Judgement, SaturationStopMode, StepState};

/// 계단 `i`가 정지 판정상 실패인가 (완결 여부는 호출자가 `done`으로 따로 거른다).
pub fn step_failed(j: &Judgement, i: usize) -> bool {
    match j.states[i] {
        StepState::Saturated | StepState::Unconfirmed | StepState::Spike => true,
        StepState::After => !j.reasons[i].is_empty(),
        // 표시 상태 셋은 `judge`가 내지 않는다(리포트가 판정 뒤에 얹는다).
        StepState::Ok
        | StepState::NotMeasured
        | StepState::EmergencyStopped
        | StepState::Partial
        | StepState::Skipped => false,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaturationStop {
    pub failed_steps: Vec<usize>,
    pub decided_step: usize,
    pub slot_limited: bool,
}

/// 포화 정지. `done[i]` = 모든 워커에서 계단 i의 측정 구간이 끝났는가.
/// 마지막 계단까지 완결이면 항상 `None`(자연 종료와 같다).
pub fn saturation_stop(
    j: &Judgement,
    done: &[bool],
    mode: SaturationStopMode,
) -> Option<SaturationStop> {
    let n = done.len().min(j.states.len());
    if done.iter().all(|d| *d) {
        return None;
    }
    let fail = |i: usize| done[i] && step_failed(j, i);
    let failed_steps: Vec<usize> = match mode {
        SaturationStopMode::FirstFail => vec![(0..n).find(|&i| fail(i))?],
        SaturationStopMode::TwoFails => {
            let i = (0..n.saturating_sub(1)).find(|&i| fail(i) && fail(i + 1))?;
            vec![i, i + 1]
        }
    };
    let decided_step = *failed_steps.last()?;
    let slot_limited = failed_steps.iter().any(|&i| j.slot_limited[i]);
    Some(SaturationStop {
        failed_steps,
        decided_step,
        slot_limited,
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct EmergencyHit {
    /// 이 연속이 시작된 초 — 정상이 확인된 마지막 초의 바로 다음 초. 그런 초가 없었으면 `i64::MIN`
    /// (맨 처음부터).
    pub first_bad_ts: i64,
    pub last_bad_ts: i64,
    pub max_error_rate: f64,
    pub max_p99_us: u64,
    pub seconds: u32,
    pub error_hit: bool,
    pub p99_hit: bool,
}

/// 즉시 정지 연속 계수기. 보류 초(`count < min_requests`)는 계수를 끊지도 늘리지도 않는다.
///
/// 연속은 정상이 확인된 마지막 초의 바로 다음 초에 시작한 것으로 본다. 정상이 확인된 초 = 요청이 1건 이상이고
/// 두 기준 안인 초(보류 초 포함). 그래서 그 뒤의 기준을 넘은 보류 초·요청이 0건인 초(행이 없는 초 포함)·건너뛴
/// 초는 모두 연속에 든다. 이어지는 연속 중의 보류 초와, 건너뛴 뒤 판정한 정상 초를 보기 전의 보류 초는 정상으로
/// 치지 않는다.
#[derive(Debug)]
pub struct EmergencyTracker {
    error_rate_pct: f64,
    p99_us_limit: u64,
    need: u32,
    min_requests: u64,
    streak: u32,
    /// 정상이 확인된 마지막 초. 연속이 이어지는 동안에는 바뀌지 않는다.
    last_normal: Option<i64>,
    /// 건너뛴 뒤 판정한 정상 초를 아직 보지 못했다.
    skipped: bool,
    last_bad_ts: i64,
    max_error_rate: f64,
    max_p99_us: u64,
    error_hit: bool,
    p99_hit: bool,
}

impl EmergencyTracker {
    pub fn new(c: &EmergencyStop) -> Self {
        Self {
            error_rate_pct: c.error_rate_pct,
            p99_us_limit: u64::from(c.p99_ms) * 1000,
            need: c.consecutive_seconds.max(1),
            min_requests: u64::from(c.min_requests),
            streak: 0,
            last_normal: None,
            skipped: false,
            last_bad_ts: 0,
            max_error_rate: 0.0,
            max_p99_us: 0,
            error_hit: false,
            p99_hit: false,
        }
    }

    /// 지금까지 이어진 기준을 넘은 초 수. 보류 초는 늘리지도 끊지도 않는다.
    pub fn streak(&self) -> u32 {
        self.streak
    }

    /// 연속 계수·통계를 처음으로.
    fn reset(&mut self) {
        self.streak = 0;
        self.max_error_rate = 0.0;
        self.max_p99_us = 0;
        self.error_hit = false;
        self.p99_hit = false;
    }

    /// 판정하지 못하고 건너뛴 초가 있다. 연속 계수와 통계는 끊지만, 정상이 확인된 것은 아니다.
    pub fn skip(&mut self) {
        self.reset();
        self.skipped = true;
    }

    /// 표본이 적어(0건 포함) 이 초를 판정하지 않고 보류하는가.
    pub fn is_held(&self, count: u64) -> bool {
        count == 0 || count < self.min_requests
    }

    /// 한 절대 초의 합산값을 넣는다. 연속 N초가 채워지면 `Some`.
    pub fn observe(
        &mut self,
        ts: i64,
        count: u64,
        errors: u64,
        p99_us: u64,
    ) -> Option<EmergencyHit> {
        // 엄격한 초과 — 같으면 정상.
        let err_bad = (errors as f64) * 100.0 > self.error_rate_pct * (count as f64);
        let p99_bad = p99_us > self.p99_us_limit;
        let within = !(err_bad || p99_bad);
        if self.is_held(count) {
            if within && count > 0 && self.streak == 0 && !self.skipped {
                self.last_normal = Some(ts);
            }
            return None;
        }
        if within {
            self.reset();
            self.last_normal = Some(ts);
            self.skipped = false;
            return None;
        }
        self.streak += 1;
        self.last_bad_ts = ts;
        self.max_error_rate = self.max_error_rate.max(errors as f64 / count as f64);
        self.max_p99_us = self.max_p99_us.max(p99_us);
        self.error_hit |= err_bad;
        self.p99_hit |= p99_bad;
        (self.streak >= self.need).then_some(EmergencyHit {
            first_bad_ts: self.last_normal.map_or(i64::MIN, |t| t.saturating_add(1)),
            last_bad_ts: self.last_bad_ts,
            max_error_rate: self.max_error_rate,
            max_p99_us: self.max_p99_us,
            seconds: self.streak,
            error_hit: self.error_hit,
            p99_hit: self.p99_hit,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StopKind {
    Saturation,
    Emergency,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EmergencyStats {
    pub max_error_rate: f64,
    pub max_p99_us: u64,
    pub seconds: u32,
    pub error_hit: bool,
    pub p99_hit: bool,
}

impl From<&EmergencyHit> for EmergencyStats {
    fn from(h: &EmergencyHit) -> Self {
        Self {
            max_error_rate: h.max_error_rate,
            max_p99_us: h.max_p99_us,
            seconds: h.seconds,
            error_hit: h.error_hit,
            p99_hit: h.p99_hit,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StopInfo {
    pub kind: StopKind,
    pub mode: Option<SaturationStopMode>,
    pub failed_steps: Vec<u32>,
    pub decided_step: u32,
    pub judged_through: i64,
    pub phase: Option<BandKind>,
    pub decided_at_ms: i64,
    pub stopped_at_ms: i64,
    pub emergency: Option<EmergencyStats>,
    pub slot_limited: bool,
    /// 즉시 정지를 정한 연속이 시작된 계단(가장 늦게 시작한 부하기 기준). 포화 정지는 `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_bad_step: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AutoStopRecord {
    pub stop: Option<StopInfo>,
    pub suspended_seconds: u32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stair::{StairConfig, StepNumbers, judge};

    /// 'o' 정상 · 'f' 오류율 실패 · 'd' dropped만 실패 · 'n' 측정 미완결.
    fn steps(spec: &str, mode: SaturationStopMode) -> Option<SaturationStop> {
        let done: Vec<bool> = spec.chars().map(|c| c != 'n').collect();
        let nums: Vec<StepNumbers> = spec
            .chars()
            .enumerate()
            .map(|(i, c)| StepNumbers {
                target: 100 * (i as u32 + 1),
                achieved: None,
                dropped: Some(if c == 'd' { 5 } else { 0 }),
                error_rate: if c == 'f' { 0.5 } else { 0.0 },
                p99_us: 1_000,
                measured: done[i] && c != 'n',
            })
            .collect();
        let cfg = StairConfig {
            targets: nums.iter().map(|n| n.target).collect(),
            hold_seconds: 60,
            ramp_seconds: 5,
            discard_seconds: 10,
            p99_cap_ms: None,
            auto_stop: None,
        };
        let j = judge(&nums, &cfg);
        saturation_stop(&j, &done, mode)
    }

    use SaturationStopMode::{FirstFail, TwoFails};

    fn stop(failed: &[usize], decided: usize, slot: bool) -> Option<SaturationStop> {
        Some(SaturationStop {
            failed_steps: failed.to_vec(),
            decided_step: decided,
            slot_limited: slot,
        })
    }

    #[test]
    fn two_fails_consecutive() {
        assert_eq!(steps("ooffn", TwoFails), stop(&[2, 3], 3, false));
    }

    #[test]
    fn two_fails_spike_then_continue() {
        assert_eq!(steps("ofon", TwoFails), None);
        assert_eq!(steps("ofoffn", TwoFails), stop(&[3, 4], 4, false));
    }

    #[test]
    fn two_fails_first_step_fail_then_ok_continues() {
        assert_eq!(steps("fon", TwoFails), None);
    }

    #[test]
    fn two_fails_after_pair_stops() {
        assert_eq!(steps("fofffn", TwoFails), stop(&[2, 3], 3, false));
    }

    #[test]
    fn two_fails_last_step_done_no_stop() {
        assert_eq!(steps("ooff", TwoFails), None);
        assert_eq!(steps("ooff", FirstFail), None);
    }

    #[test]
    fn first_fail_stops_at_first() {
        assert_eq!(steps("ofn", FirstFail), stop(&[1], 1, false));
    }

    #[test]
    fn first_fail_first_step() {
        assert_eq!(steps("fn", FirstFail), stop(&[0], 0, false));
    }

    #[test]
    fn slot_limited_reason_counts_as_fail() {
        assert_eq!(steps("oddn", TwoFails), stop(&[1, 2], 2, true));
        assert_eq!(steps("odn", FirstFail), stop(&[1], 1, true));
    }

    fn emergency(n: u32, min: u32) -> EmergencyTracker {
        EmergencyTracker::new(&EmergencyStop {
            error_rate_pct: 5.0,
            p99_ms: 2000,
            consecutive_seconds: n,
            min_requests: min,
        })
    }

    const BAD_ERR: (u64, u64, u64) = (100, 50, 1000);

    fn obs(t: &mut EmergencyTracker, ts: i64, v: (u64, u64, u64)) -> Option<EmergencyHit> {
        t.observe(ts, v.0, v.1, v.2)
    }

    #[test]
    fn streak_counts_and_resets() {
        let mut t = emergency(5, 20);
        assert_eq!(t.streak(), 0);
        obs(&mut t, 1, BAD_ERR);
        obs(&mut t, 2, BAD_ERR);
        assert_eq!(t.streak(), 2);
        assert!(t.observe(3, 5, 0, 0).is_none());
        assert_eq!(t.streak(), 2);
        assert!(t.observe(4, 100, 0, 0).is_none());
        assert_eq!(t.streak(), 0);
    }

    #[test]
    fn streak_n_seconds_stops() {
        let mut t = emergency(3, 20);
        assert!(obs(&mut t, 10, BAD_ERR).is_none());
        assert!(obs(&mut t, 11, BAD_ERR).is_none());
        let h = obs(&mut t, 12, BAD_ERR).unwrap();
        assert_eq!(h.last_bad_ts, 12);
        assert_eq!(h.seconds, 3);
        assert!(h.error_hit && !h.p99_hit);
        assert_eq!(h.max_error_rate, 0.5);
    }

    #[test]
    fn held_seconds_skip_without_breaking_streak() {
        let mut t = emergency(3, 20);
        assert!(obs(&mut t, 1, BAD_ERR).is_none());
        assert!(t.observe(2, 5, 0, 0).is_none());
        assert!(obs(&mut t, 3, BAD_ERR).is_none());
        let h = obs(&mut t, 4, BAD_ERR).unwrap();
        assert_eq!(h.last_bad_ts, 4);
    }

    #[test]
    fn streak_remembers_its_first_second() {
        let mut t = emergency(3, 5);
        assert!(obs(&mut t, 10, BAD_ERR).is_none());
        assert!(t.observe(11, 100, 0, 1000).is_none());
        // 요청 2건 = 보류: 모두 오류여도 연속 초 수를 올리지 않지만, 정상도 아니므로 시작은 이 초다.
        assert!(t.observe(12, 2, 2, 1000).is_none());
        assert_eq!(t.streak(), 0);
        assert!(obs(&mut t, 13, BAD_ERR).is_none());
        // 연속 중의 보류 초는 연속을 끊지도 새로 시작하지도 않는다.
        assert!(t.observe(14, 2, 2, 1000).is_none());
        assert!(obs(&mut t, 15, BAD_ERR).is_none());
        let h = obs(&mut t, 16, BAD_ERR).unwrap();
        assert_eq!((h.first_bad_ts, h.last_bad_ts), (12, 16));
        assert!(t.observe(19, 100, 0, 1000).is_none());
        assert!(obs(&mut t, 20, BAD_ERR).is_none());
        assert!(obs(&mut t, 21, BAD_ERR).is_none());
        let h = obs(&mut t, 22, BAD_ERR).unwrap();
        assert_eq!((h.first_bad_ts, h.last_bad_ts), (20, 22));
    }

    /// 요청 2건 — 보류 초. `FEW`는 기준을 넘고 `FEW_OK`는 기준 안이다.
    const FEW: (u64, u64, u64) = (2, 2, 1000);
    const FEW_OK: (u64, u64, u64) = (2, 0, 1000);
    const GOOD: (u64, u64, u64) = (100, 0, 1000);

    #[test]
    fn streak_starts_right_after_the_last_confirmed_normal_second() {
        // (이름, 기준을 넘은 초 20–21 전에 본 초들, 연속이 시작된 초).
        type Case<'a> = (&'a str, &'a [(i64, (u64, u64, u64))], i64);
        let cases: [Case; 9] = [
            ("바로 앞이 정상", &[(19, GOOD)], 20),
            (
                "보류 초도 기준 안이면 정상",
                &[(18, GOOD), (19, FEW_OK)],
                20,
            ),
            (
                "보류 초가 오류율을 넘음",
                &[(17, GOOD), (18, FEW), (19, FEW)],
                18,
            ),
            (
                "보류 초가 p99를 넘음",
                &[(18, GOOD), (19, (2, 0, 2_000_001))],
                19,
            ),
            (
                "넘은 보류 초 뒤의 정상 보류 초",
                &[(17, FEW), (18, FEW_OK)],
                19,
            ),
            ("행이 없는 초", &[(16, GOOD)], 17),
            ("요청 0건인 행", &[(18, GOOD), (19, (0, 0, 0))], 19),
            ("정상인 초가 없음", &[(18, FEW), (19, (0, 0, 0))], i64::MIN),
            ("본 초가 없음", &[], i64::MIN),
        ];
        for (name, before, first) in cases {
            let mut t = emergency(2, 20);
            for &(ts, v) in before {
                assert!(obs(&mut t, ts, v).is_none(), "{name}");
            }
            assert!(obs(&mut t, 20, BAD_ERR).is_none(), "{name}");
            let h = obs(&mut t, 21, BAD_ERR).unwrap();
            assert_eq!((h.first_bad_ts, h.seconds), (first, 2), "{name}");
        }

        // 연속이 이어지는 중의 보류 초는 기준 안이어도 시작을 옮기지 않는다.
        let mut t = emergency(2, 20);
        assert!(obs(&mut t, 19, GOOD).is_none());
        assert!(obs(&mut t, 20, BAD_ERR).is_none());
        assert!(obs(&mut t, 21, FEW_OK).is_none());
        assert_eq!(obs(&mut t, 22, BAD_ERR).unwrap().first_bad_ts, 20);
    }

    #[test]
    fn streak_after_skipped_seconds_began_before_the_skip() {
        // (이름, 10초부터 본 초들, 건너뛴 초 수, 연속이 시작된 초). 그 뒤는 늘 보류 18·19 · 초과 20–22.
        type Case<'a> = (&'a str, &'a [(u64, u64, u64)], usize, i64);
        let cases: [Case; 6] = [
            ("건너뜀 → 초과", &[GOOD], 2, 11),
            (
                "이어지던 연속 → 건너뜀 → 초과",
                &[GOOD, BAD_ERR, BAD_ERR],
                1,
                11,
            ),
            (
                "정상 없이 연속 중 보류 → 건너뜀 → 초과",
                &[BAD_ERR, FEW],
                2,
                i64::MIN,
            ),
            ("끊긴 연속은 세지 않음", &[BAD_ERR, GOOD], 1, 12),
            ("맨 처음부터 건너뜀", &[], 2, i64::MIN),
            ("기준을 넘은 보류 초 뒤 건너뜀", &[GOOD, FEW], 1, 11),
        ];
        for (name, before, skipped, first) in cases {
            let mut t = emergency(3, 20);
            for (ts, &v) in (10..).zip(before) {
                assert!(obs(&mut t, ts, v).is_none(), "{name}");
            }
            for _ in 0..skipped {
                t.skip();
                assert_eq!(t.streak(), 0, "{name}");
            }
            // 건너뛴 뒤의 보류 초는 기준 안이어도 정상으로 치지 않는다.
            assert!(obs(&mut t, 18, FEW).is_none(), "{name}");
            assert!(obs(&mut t, 19, FEW_OK).is_none(), "{name}");
            assert!(obs(&mut t, 20, BAD_ERR).is_none(), "{name}");
            assert!(obs(&mut t, 21, BAD_ERR).is_none(), "{name}");
            let h = obs(&mut t, 22, BAD_ERR).unwrap();
            // 초 수와 통계는 건너뛴 뒤의 것만 센다.
            assert_eq!(
                (h.first_bad_ts, h.last_bad_ts, h.seconds),
                (first, 22, 3),
                "{name}"
            );
        }
    }

    #[test]
    fn skipped_seconds_twice_keep_the_earliest_start() {
        let mut t = emergency(2, 20);
        assert!(obs(&mut t, 9, GOOD).is_none());
        t.skip();
        assert!(obs(&mut t, 11, BAD_ERR).is_none());
        t.skip();
        assert!(obs(&mut t, 13, BAD_ERR).is_none());
        assert_eq!(obs(&mut t, 14, BAD_ERR).unwrap().first_bad_ts, 10);
    }

    #[test]
    fn good_second_after_a_skip_starts_a_new_streak() {
        let mut t = emergency(2, 20);
        assert!(obs(&mut t, 9, BAD_ERR).is_none());
        t.skip();
        assert!(obs(&mut t, 11, GOOD).is_none());
        assert!(obs(&mut t, 12, BAD_ERR).is_none());
        assert_eq!(obs(&mut t, 13, BAD_ERR).unwrap().first_bad_ts, 12);

        // 판정한 정상 초를 본 뒤로는 보류 초도 다시 정상으로 친다.
        let mut t = emergency(2, 20);
        t.skip();
        assert!(obs(&mut t, 11, GOOD).is_none());
        assert!(obs(&mut t, 12, FEW).is_none());
        assert!(obs(&mut t, 13, FEW_OK).is_none());
        assert!(obs(&mut t, 14, BAD_ERR).is_none());
        assert_eq!(obs(&mut t, 15, BAD_ERR).unwrap().first_bad_ts, 14);
    }

    #[test]
    fn skip_drops_the_statistics_before_it() {
        let mut t = emergency(2, 20);
        assert!(obs(&mut t, 10, (100, 90, 9_000_000)).is_none());
        t.skip();
        assert!(obs(&mut t, 12, BAD_ERR).is_none());
        let h = obs(&mut t, 13, BAD_ERR).unwrap();
        assert_eq!(
            (h.max_error_rate, h.max_p99_us, h.p99_hit),
            (0.5, 1000, false)
        );
    }

    #[test]
    fn first_bad_step_is_optional_on_the_wire() {
        let old = serde_json::json!({
            "kind": "emergency", "mode": null, "failed_steps": [], "decided_step": 3,
            "judged_through": 2, "phase": "ramp", "decided_at_ms": 1, "stopped_at_ms": 2,
            "emergency": null, "slot_limited": false
        });
        let mut info: StopInfo = serde_json::from_value(old).unwrap();
        assert_eq!(info.first_bad_step, None);
        let v = serde_json::to_value(&info).unwrap();
        assert!(!v.as_object().unwrap().contains_key("first_bad_step"));

        info.first_bad_step = Some(0);
        let v = serde_json::to_value(&info).unwrap();
        assert_eq!(v["first_bad_step"], 0);
        let back: StopInfo = serde_json::from_value(v).unwrap();
        assert_eq!(back, info);
    }

    #[test]
    fn good_second_resets_streak() {
        let mut t = emergency(3, 20);
        obs(&mut t, 1, BAD_ERR);
        obs(&mut t, 2, BAD_ERR);
        assert!(t.observe(3, 100, 0, 1000).is_none());
        assert!(obs(&mut t, 4, BAD_ERR).is_none());
        assert!(obs(&mut t, 5, BAD_ERR).is_none());
        assert!(obs(&mut t, 6, BAD_ERR).is_some());
    }

    #[test]
    fn is_held_boundary() {
        let t = emergency(1, 20);
        assert!(t.is_held(0));
        assert!(t.is_held(19));
        assert!(!t.is_held(20));
        assert!(emergency(1, 0).is_held(0));
        assert!(!emergency(1, 0).is_held(1));
    }

    #[test]
    fn min_requests_boundary() {
        let mut t = emergency(1, 20);
        assert!(t.observe(1, 19, 19, 0).is_none());
        assert!(t.observe(2, 20, 20, 0).is_some());
        // 0건 초도 보류
        let mut t = emergency(1, 0);
        assert!(t.observe(1, 0, 0, 9_000_000).is_none());
    }

    #[test]
    fn both_conditions_same_second() {
        let mut t = emergency(1, 20);
        let h = t.observe(1, 100, 50, 3_100_000).unwrap();
        assert!(h.error_hit && h.p99_hit);
        assert_eq!(h.max_p99_us, 3_100_000);
    }

    #[test]
    fn equal_to_threshold_is_ok() {
        let mut t = emergency(1, 20);
        assert!(t.observe(1, 20, 1, 2_000_000).is_none());
        assert!(t.observe(2, 20, 2, 2_000_000).is_some());
        assert!(t.observe(3, 20, 1, 2_000_001).is_some());
    }

    #[test]
    fn hit_stats_are_max_or_and_reset_by_good_second() {
        let mut t = emergency(3, 20);
        // p99만 기준을 넘은 초 → 정상 초로 끊김(통계도 같이 초기화돼야 한다)
        assert!(t.observe(1, 100, 0, 3_000_000).is_none());
        assert!(t.observe(2, 100, 0, 1_000).is_none());
        // 오류율만 기준을 넘은 3초: 0.2, 0.5, 0.3 / p99는 한도 안에서 가운데가 최대
        assert!(t.observe(3, 100, 20, 1_000).is_none());
        assert!(t.observe(4, 100, 50, 1_900_000).is_none());
        let h = t.observe(5, 100, 30, 500).unwrap();
        assert!(h.error_hit && !h.p99_hit);
        assert_eq!(h.max_error_rate, 0.5);
        assert_eq!(h.max_p99_us, 1_900_000);
        assert_eq!(h.seconds, 3);

        // 서로 다른 초에 걸린 두 조건은 OR로 합쳐진다.
        let mut t = emergency(3, 20);
        assert!(t.observe(1, 100, 0, 3_000_000).is_none());
        assert!(t.observe(2, 100, 50, 1_000).is_none());
        let h = t.observe(3, 100, 10, 1_000).unwrap();
        assert!(h.error_hit && h.p99_hit);
        assert_eq!(h.max_error_rate, 0.5);
        assert_eq!(h.max_p99_us, 3_000_000);
    }

    #[test]
    fn record_json_shape() {
        let r = AutoStopRecord {
            stop: None,
            suspended_seconds: 4,
        };
        let v = serde_json::to_value(&r).unwrap();
        assert_eq!(v, serde_json::json!({"stop": null, "suspended_seconds": 4}));

        let sat = StopInfo {
            kind: StopKind::Saturation,
            mode: Some(SaturationStopMode::TwoFails),
            failed_steps: vec![6, 7],
            decided_step: 7,
            judged_through: 7,
            phase: None,
            decided_at_ms: 1,
            stopped_at_ms: 2,
            emergency: None,
            slot_limited: false,
            first_bad_step: None,
        };
        let v = serde_json::to_value(&sat).unwrap();
        let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "decided_at_ms",
                "decided_step",
                "emergency",
                "failed_steps",
                "judged_through",
                "kind",
                "mode",
                "phase",
                "slot_limited",
                "stopped_at_ms"
            ]
        );
        assert_eq!(v["kind"], "saturation");
        assert_eq!(v["mode"], "two_fails");
        assert!(v["phase"].is_null() && v["emergency"].is_null());

        let em = StopInfo {
            kind: StopKind::Emergency,
            mode: None,
            failed_steps: vec![],
            decided_step: 3,
            judged_through: -1,
            phase: Some(BandKind::Discard),
            decided_at_ms: 1,
            stopped_at_ms: 2,
            emergency: Some(EmergencyStats {
                max_error_rate: 0.12,
                max_p99_us: 3_100_000,
                seconds: 3,
                error_hit: true,
                p99_hit: false,
            }),
            slot_limited: false,
            first_bad_step: None,
        };
        let rec = AutoStopRecord {
            stop: Some(em),
            suspended_seconds: 0,
        };
        let v = serde_json::to_value(&rec).unwrap();
        assert!(v["stop"]["mode"].is_null());
        assert_eq!(v["stop"]["phase"], "discard");
        assert_eq!(v["stop"]["kind"], "emergency");
        let back: AutoStopRecord = serde_json::from_value(v).unwrap();
        assert_eq!(back, rec);
        let back: StopInfo = serde_json::from_value(serde_json::to_value(&sat).unwrap()).unwrap();
        assert_eq!(back, sat);
    }
}
