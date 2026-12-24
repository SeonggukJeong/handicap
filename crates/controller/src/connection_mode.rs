//! 연결 방식(`Profile.connection_mode`): 「연결 이어 쓰기」 | 「반복마다 새 연결」.
//! run에는 늘 값을 적고(`fill_default`), 프리셋·스케줄은 받은 그대로 둔다.
//! 와이어는 `pb::Profile.connection_mode`(0 = 이어 쓰기, 1 = 반복마다 새 연결, 그 밖 = 이어 쓰기).

use handicap_proto::v1 as pb;
use serde::{Deserialize, Serialize};

use crate::store::runs::Profile;

/// 리포트의 `connections` 칸: 저장된 방식과 그 run이 새로 맺은 연결 수(run 전체).
/// `opened`는 합계를 낼 수 없으면 `null`이다(키는 늘 있다).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConnectionsReport {
    pub mode: String,
    pub opened: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionMode {
    Reuse,
    PerIteration,
}

impl ConnectionMode {
    pub fn parse(s: &str) -> Option<ConnectionMode> {
        match s {
            "reuse" => Some(ConnectionMode::Reuse),
            "per_iteration" => Some(ConnectionMode::PerIteration),
            _ => None,
        }
    }

    /// 와이어 값의 방식. 1만 새 연결이고 그 밖은 이어 쓰기.
    pub fn from_wire(v: u32) -> ConnectionMode {
        if v == 1 {
            ConnectionMode::PerIteration
        } else {
            ConnectionMode::Reuse
        }
    }

    pub fn to_wire(self) -> u32 {
        match self {
            ConnectionMode::Reuse => 0,
            ConnectionMode::PerIteration => 1,
        }
    }

    /// 프로필의 방식. 없음·알 수 없는 값은 이어 쓰기.
    pub fn of(profile: &Profile) -> ConnectionMode {
        profile
            .connection_mode
            .as_deref()
            .and_then(ConnectionMode::parse)
            .unwrap_or(ConnectionMode::Reuse)
    }
}

/// 새 run의 설정에 방식이 없으면 「이어 쓰기」를 적는다.
pub fn fill_default(p: &mut Profile) {
    p.connection_mode.get_or_insert_with(|| "reuse".into());
}

/// 연결 방식을 모르는 옛 부하기(`Register.applies_connection_mode` 거짓)로는 결과가 달라지는 run:
/// 「반복마다 새 연결」 run 모두, 그리고 도착률 run.
pub fn needs_capable_worker(p: &pb::Profile) -> bool {
    ConnectionMode::from_wire(p.connection_mode) == ConnectionMode::PerIteration
        || crate::grpc::profile::is_open_loop(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn needs_capable_worker_table() {
        let stage = pb::Stage {
            target: 3,
            duration_seconds: 5,
        };
        let fixed = pb::Profile {
            vus: 3,
            duration_seconds: 5,
            ..Default::default()
        };
        let curve = pb::Profile {
            vu_stages: vec![stage],
            ..Default::default()
        };
        let rate = pb::Profile {
            target_rps: Some(3),
            ..Default::default()
        };
        let stages = pb::Profile {
            stages: vec![stage],
            ..Default::default()
        };
        let mix = pb::Profile {
            request_mix: Some(pb::RequestMix::default()),
            ..Default::default()
        };
        for (name, profile, mode, want) in [
            ("fixed", &fixed, 0, false),
            ("curve", &curve, 0, false),
            ("fixed", &fixed, 1, true),
            ("curve", &curve, 1, true),
            ("target_rps", &rate, 0, true),
            ("stages", &stages, 0, true),
            ("request_mix", &mix, 0, true),
            ("unknown wire value", &fixed, 2, false),
        ] {
            let mut p = profile.clone();
            p.connection_mode = mode;
            assert_eq!(needs_capable_worker(&p), want, "{name} mode={mode}");
        }
    }

    #[test]
    fn parse_and_wire() {
        assert_eq!(ConnectionMode::parse("reuse"), Some(ConnectionMode::Reuse));
        assert_eq!(
            ConnectionMode::parse("per_iteration"),
            Some(ConnectionMode::PerIteration)
        );
        assert_eq!(ConnectionMode::parse("keep"), None);
        assert_eq!(ConnectionMode::Reuse.to_wire(), 0);
        assert_eq!(ConnectionMode::PerIteration.to_wire(), 1);
        assert_eq!(ConnectionMode::from_wire(0), ConnectionMode::Reuse);
        assert_eq!(ConnectionMode::from_wire(1), ConnectionMode::PerIteration);
        assert_eq!(ConnectionMode::from_wire(2), ConnectionMode::Reuse);
    }
}
