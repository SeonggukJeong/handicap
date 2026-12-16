//! 부하기 벽시계 찍기 — Pong에 싣는 시각과 시험용 시계 밀기.

use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use handicap_proto::v1 as pb;
use tracing::warn;

pub const SKEW_ENV: &str = "HANDICAP_DEBUG_CLOCK_SKEW_MS";

pub fn parse_skew(raw: Option<&str>) -> i64 {
    raw.and_then(|r| r.trim().parse::<i64>().ok()).unwrap_or(0)
}

pub fn pong_stamp(now_ms: i64, skew_ms: i64) -> i64 {
    now_ms.saturating_add(skew_ms)
}

/// 시험용 시계 밀기(ms). 프로세스당 한 번 읽는다 — Pong 시각·엔진 기록 시각·부하기 상태 시각이 같은 값을 쓴다.
pub fn skew_ms() -> i64 {
    static SKEW: OnceLock<i64> = OnceLock::new();
    *SKEW.get_or_init(|| {
        let n = parse_skew(std::env::var(SKEW_ENV).ok().as_deref());
        if n != 0 {
            warn!("시험용 시계 밀기 {n} ms가 켜져 있음 — 이 부하기의 시각이 실제와 다름");
        }
        n
    })
}

pub fn stamp_now() -> i64 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    pong_stamp(now, skew_ms())
}

pub fn pong_for(ping: &pb::Ping, recv_ms: i64) -> pb::Pong {
    pb::Pong {
        nonce: ping.nonce,
        ping_sent_ms: ping.sent_ms,
        recv_ms,
        send_ms: stamp_now(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skew_ms_is_public_and_zero_without_env() {
        assert_eq!(skew_ms(), 0);
    }

    #[test]
    fn parse_skew_cases() {
        assert_eq!(parse_skew(None), 0);
        assert_eq!(parse_skew(Some("2000")), 2000);
        assert_eq!(parse_skew(Some("-2000")), -2000);
        assert_eq!(parse_skew(Some(" 5 ")), 5);
        assert_eq!(parse_skew(Some("abc")), 0);
        assert_eq!(parse_skew(Some("")), 0);
    }

    #[test]
    fn pong_stamp_adds_saturating() {
        assert_eq!(pong_stamp(1_000, 2_000), 3_000);
        assert_eq!(pong_stamp(1_000, -2_000), -1_000);
        assert_eq!(pong_stamp(i64::MAX, 1), i64::MAX);
    }

    #[test]
    fn pong_for_copies_ping_and_stamps() {
        let p = pong_for(
            &pb::Ping {
                nonce: 3,
                sent_ms: 123,
            },
            456,
        );
        assert_eq!(p.nonce, 3);
        assert_eq!(p.ping_sent_ms, 123);
        assert_eq!(p.recv_ms, 456);
        assert!(p.send_ms >= 456);
    }
}
