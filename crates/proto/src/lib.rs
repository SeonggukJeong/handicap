#![allow(clippy::all)]

pub mod coordinator {
    pub mod v1 {
        tonic::include_proto!("handicap.coordinator.v1");
    }
}

pub use coordinator::v1;

use coordinator::v1::Profile;

/// 준비 결과의 값·쿠키는 로그에 나오면 안 된다 — 생성된 `Debug`는 `build.rs`가 빼고 이름·개수만 낸다.
impl std::fmt::Debug for v1::SetupBundle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut names: Vec<&String> = self.values.keys().collect();
        names.sort();
        f.debug_struct("SetupBundle")
            .field("values", &names)
            .field("cookies", &self.cookies.len())
            .finish()
    }
}

impl std::fmt::Debug for v1::SetCookie {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SetCookie")
            .field("header_len", &self.header.len())
            .finish()
    }
}

/// 실패 응답 칸 값은 서버가 돌려준 글자라 로그에 나오면 안 된다 — 번호와 글자 수만.
impl std::fmt::Debug for v1::FailureFieldValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FailureFieldValue")
            .field("step_id", &self.step_id)
            .field("slot", &self.slot)
            .field("id", &self.id)
            .field("chars", &self.text.chars().count())
            .field("truncated", &self.truncated)
            .finish()
    }
}

/// `AbortRun.reason` the controller sends when a worker's `Register.token` does not match.
/// Shared so the worker side can recognise an authentication failure without string drift.
pub const AUTH_FAILED_REASON: &str = "authentication failed";

/// 부하기 상태 메시지(`WorkerHealth`) 하나가 실을 수 있는 `seconds` 줄 수의 상한.
/// 부하기는 이 크기로 나눠 보내고, 컨트롤러는 앞의 이만큼만 읽는다.
pub const WORKER_HEALTH_MAX_SECONDS: usize = 600;

/// 새 연결 수 메시지(`ConnectionSeconds`) 하나가 실을 수 있는 `seconds` 줄 수의 상한.
/// 부하기는 이 크기로 나눠 보내고, 컨트롤러는 앞의 이만큼만 읽는다.
pub const CONNECTION_SECONDS_MAX: usize = 600;

/// Total run duration the engine will run for: request-mix segment sum × repeat >
/// VU-curve stage sum > rate-curve stage sum > flat `duration_seconds`.
/// **Invariant: engine deadline = this value.**
/// Single source shared by the worker (builds `RunPlan.duration`) and the
/// controller's run-progress watchdog (B backstop). Mirrors the formula formerly
/// private in `crates/worker/src/lib.rs`.
pub fn run_duration_secs(p: &Profile) -> u64 {
    if let Some(mix) = &p.request_mix {
        let once: u64 = mix
            .segments
            .iter()
            .map(|s| u64::from(s.duration_seconds))
            .sum();
        once.saturating_mul(u64::from(mix.repeat))
    } else if !p.vu_stages.is_empty() {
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
    use super::v1::{FlowSegment, Profile, RequestMix, Stage};

    #[test]
    fn setup_bundle_debug_hides_values_headers_and_urls() {
        use super::v1::{ServerMessage, SetCookie, SetupBundle, SetupBundleBatch, server_message};
        let bundle = SetupBundle {
            values: [("token".to_string(), "SECRET_V".to_string())].into(),
            cookies: vec![SetCookie {
                url: "http://h/SECRET_P".to_string(),
                header: b"sid=SECRET_C".to_vec(),
            }],
        };
        let batch = SetupBundleBatch {
            run_id: "r".to_string(),
            bundles: vec![bundle.clone()],
        };
        let msg = ServerMessage {
            payload: Some(server_message::Payload::SetupBundleBatch(batch.clone())),
        };
        for text in [
            format!("{bundle:?}"),
            format!("{:?}", bundle.cookies[0]),
            format!("{batch:?}"),
            format!("{msg:?}"),
            format!("{bundle:#?}"),
        ] {
            for secret in ["SECRET_V", "SECRET_C", "SECRET_P"] {
                assert!(!text.contains(secret), "{text}");
            }
        }
        assert_eq!(
            format!("{bundle:?}"),
            r#"SetupBundle { values: ["token"], cookies: 1 }"#
        );
        assert_eq!(
            format!("{:?}", bundle.cookies[0]),
            "SetCookie { header_len: 12 }"
        );
    }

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

    #[test]
    fn run_duration_covers_request_mix() {
        let segments = [27, 21, 6, 6].map(|duration_seconds| FlowSegment {
            duration_seconds,
            ..Default::default()
        });
        let mut p = Profile {
            request_mix: Some(RequestMix {
                segments: segments.to_vec(),
                repeat: 3,
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(super::run_duration_secs(&p), 180);
        p.stages = vec![stage(100)];
        assert_eq!(super::run_duration_secs(&p), 180);
    }
}
