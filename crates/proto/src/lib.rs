#![allow(clippy::all)]

pub mod coordinator {
    pub mod v1 {
        tonic::include_proto!("handicap.coordinator.v1");
    }
}

pub use coordinator::v1;

use coordinator::v1::Profile;

/// `AbortRun.reason` the controller sends when a worker's `Register.token` does not match.
/// Shared so the worker side can recognise an authentication failure without string drift.
pub const AUTH_FAILED_REASON: &str = "authentication failed";

/// 부하기 상태 메시지(`WorkerHealth`) 하나가 실을 수 있는 `seconds` 줄 수의 상한.
/// 부하기는 이 크기로 나눠 보내고, 컨트롤러는 앞의 이만큼만 읽는다.
pub const WORKER_HEALTH_MAX_SECONDS: usize = 600;

/// Total run duration the engine will run for: VU-curve stage sum > rate-curve
/// stage sum > flat `duration_seconds`. **Invariant: engine deadline = this value.**
/// Single source shared by the worker (builds `RunPlan.duration`) and the
/// controller's run-progress watchdog (B backstop). Mirrors the formula formerly
/// private in `crates/worker/src/lib.rs`.
pub fn run_duration_secs(p: &Profile) -> u64 {
    if !p.vu_stages.is_empty() {
        p.vu_stages
            .iter()
            .map(|s| u64::from(s.duration_seconds))
            .sum()
    } else if p.stages.is_empty() {
        u64::from(p.duration_seconds)
    } else {
        p.stages.iter().map(|s| u64::from(s.duration_seconds)).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::v1::{Profile, Stage};

    fn stage(dur: u32) -> Stage {
        Stage {
            target: 0,
            duration_seconds: dur,
        }
    }

    #[test]
    fn flat_duration_when_no_stages() {
        let p = Profile {
            duration_seconds: 30,
            ..Default::default()
        };
        assert_eq!(super::run_duration_secs(&p), 30);
    }

    #[test]
    fn rate_curve_sums_stages() {
        let p = Profile {
            duration_seconds: 999,
            stages: vec![stage(5), stage(3)],
            ..Default::default()
        };
        assert_eq!(super::run_duration_secs(&p), 8);
    }

    #[test]
    fn vu_curve_takes_precedence_over_rate_and_flat() {
        let p = Profile {
            duration_seconds: 999,
            stages: vec![stage(100)],
            vu_stages: vec![stage(4), stage(6)],
            ..Default::default()
        };
        assert_eq!(super::run_duration_secs(&p), 10);
    }
}
