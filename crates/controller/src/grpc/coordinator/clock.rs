//! 부하기 시계 차이 계산 — Ping/Pong 네 시각(NTP 방식)으로 부하기 PC 시계와
//! 컨트롤러 시계의 차이를 잰다. `ClockTracker`·`sample_from_pong`은 순수 계산이라
//! DB·잠금·스트림에 닿지 않는다. `StreamClock`은 스트림마다 하나씩 처리기가 지역으로
//! 들고 있는 접착 층으로, 그 계산 결과를 DB(`set_worker_clock`)에 쓰고 사슬 Ping을
//! 보낸다(`try_send`). 풀 스트림은 받아들인 표본을 풀 항목의 공유 고리에도 넣는다
//! (`pool_note_clock_sample` — 할당이 읽는다). ADR-0069.

use std::collections::VecDeque;
use std::ops::RangeInclusive;

use handicap_proto::v1 as pb;
use handicap_proto::v1::ServerMessage;
use handicap_proto::v1::server_message::Payload as ServerPayload;
use tracing::warn;

use super::{CoordinatorState, WorkerTx};
use crate::store::now_ms;
use crate::store::worker_health::set_worker_clock;

/// 스트림마다(그리고 풀 항목 공유 고리에) 두는 표본 수.
pub(crate) const RING: usize = 8;
/// 유휴 사슬(풀 수락 직후)의 nonce 범위.
pub(crate) const IDLE_CHAIN: RangeInclusive<u64> = 1..=5;
/// run 사슬(run을 안 때)의 nonce 범위.
pub(crate) const RUN_CHAIN: RangeInclusive<u64> = 6..=10;
/// 왕복 시간이 이보다 길면 버린다(ms).
pub(crate) const MAX_RTT_MS: i64 = 10_000;
/// 시계 차이의 절댓값이 이보다 크면 버린다(ms, 하루).
pub(crate) const MAX_ABS_OFFSET_MS: i64 = 86_400_000;
/// run을 안 순간 쓸 수 있는 표본의 나이(ms). 풀 할당 표본 나이 상한의 바닥이기도 하다.
pub(crate) const FRESH_MS: i64 = 600_000;

/// 풀 할당이 쓸 수 있는 표본의 나이 상한(ms) = `max(10분, 심장박동 간격 × 2)` — 간격이
/// 길면 유휴 부하기의 마지막 심장박동 표본이 10분보다 오래될 수 있다. 넘치면 포화.
pub(crate) fn pool_clock_max_age_ms(heartbeat_s: u64) -> i64 {
    let twice = i64::try_from(heartbeat_s.saturating_mul(2_000)).unwrap_or(i64::MAX);
    twice.max(FRESH_MS)
}

/// 표본 하나. `offset_ms` = 부하기 시계 − 컨트롤러 시계, `err_ms` = 오차 상한.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ClockSample {
    pub offset_ms: i64,
    pub err_ms: i64,
    pub rtt_ms: i64,
    /// 컨트롤러가 Pong을 받은 시각(t3).
    pub at_ms: i64,
}

/// 네 시각으로 표본을 만든다. 0 칸 검사는 호출자가 한다 — 이 함수는 산술과
/// 범위 버림만 한다. 와이어의 i64는 아무 값이나 올 수 있어 모든 연산이 checked다.
pub(crate) fn sample_from_pong(t0: i64, t1: i64, t2: i64, t3: i64) -> Option<ClockSample> {
    let held = t2.checked_sub(t1)?;
    if held < 0 {
        return None;
    }
    let rtt_ms = t3.checked_sub(t0)?.checked_sub(held)?;
    if !(0..=MAX_RTT_MS).contains(&rtt_ms) {
        return None;
    }
    let sum = t1.checked_sub(t0)?.checked_add(t2.checked_sub(t3)?)?;
    let offset_ms = sum / 2;
    if offset_ms.unsigned_abs() > MAX_ABS_OFFSET_MS.unsigned_abs() {
        return None;
    }
    let err_ms = rtt_ms.checked_add(1)? / 2 + 1;
    Some(ClockSample {
        offset_ms,
        err_ms,
        rtt_ms,
        at_ms: t3,
    })
}

/// `at_ms >= min_at_ms`인 표본 중 rtt가 가장 작은 것(같으면 나중 것).
pub(crate) fn best_since<'a>(
    samples: impl IntoIterator<Item = &'a ClockSample>,
    min_at_ms: i64,
) -> Option<ClockSample> {
    samples.into_iter().filter(|s| s.at_ms >= min_at_ms).fold(
        None,
        |best: Option<ClockSample>, s| match best {
            Some(b) if b.rtt_ms < s.rtt_ms => Some(b),
            _ => Some(*s),
        },
    )
}

/// `on_pong`이 처리기에 돌려주는 일: 이 Pong에서 받아들인 표본(run을 알기 전에도),
/// 저장할 표본과 보낼 다음 사슬 Ping의 nonce.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct PongStep {
    pub sample: Option<ClockSample>,
    pub write: Option<ClockSample>,
    pub next_ping: Option<u64>,
}

/// 스트림 하나의 시계 상태.
#[derive(Debug, Default)]
pub(crate) struct ClockTracker {
    samples: VecDeque<ClockSample>,
    /// run을 안 뒤인가 — 그 전에는 아무것도 쓰지 않는다.
    run_known: bool,
    /// 마지막으로 쓰라고 돌려준 표본의 rtt.
    written_rtt: Option<i64>,
    /// 유휴 사슬(1..=5)을 시작했나 — 스트림에서 한 번.
    idle_chain_started: bool,
    /// run 사슬(6..=10)을 시작했나 — 스트림에서 한 번.
    chain_started: bool,
    awaiting: Option<u64>,
}

impl ClockTracker {
    /// `at_ms >= min_at_ms`인 표본 중 rtt가 가장 작은 것(같으면 나중 것).
    pub(crate) fn best_since(&self, min_at_ms: i64) -> Option<ClockSample> {
        best_since(&self.samples, min_at_ms)
    }

    #[cfg(test)]
    fn best(&self) -> Option<ClockSample> {
        self.best_since(i64::MIN)
    }

    /// 이 스트림의 run을 안 순간. 이후 쓰기를 허용한다. `after_run_only`면 그 전 표본은
    /// 쓰지 않고(「쓴 rtt」도 남기지 않음) `None`; 아니면 최근 `FRESH_MS` 안 표본의 최선을
    /// 돌려주며 그 rtt를 「쓴 값」으로 기억한다.
    pub(crate) fn note_run(&mut self, now_ms: i64, after_run_only: bool) -> Option<ClockSample> {
        self.run_known = true;
        if after_run_only {
            return None;
        }
        let best = self.best_since(now_ms.saturating_sub(FRESH_MS));
        if let Some(b) = best {
            self.written_rtt = Some(b.rtt_ms);
        }
        best
    }

    /// 유휴 사슬을 시작한다 — 스트림에서 처음 한 번, run 사슬을 시작하기 전에만 첫
    /// nonce(1)를 돌려준다.
    pub(crate) fn start_idle_chain(&mut self) -> Option<u64> {
        if self.idle_chain_started || self.chain_started {
            return None;
        }
        self.idle_chain_started = true;
        let first = *IDLE_CHAIN.start();
        self.awaiting = Some(first);
        Some(first)
    }

    /// run 사슬을 시작한다 — 스트림에서 처음 한 번만 첫 nonce(6)를 돌려준다. 유휴 사슬의
    /// 기다림은 버린다(늦은 유휴 Pong은 run 사슬을 움직이지 않는다).
    pub(crate) fn start_chain(&mut self) -> Option<u64> {
        if self.chain_started {
            return None;
        }
        self.chain_started = true;
        let first = *RUN_CHAIN.start();
        self.awaiting = Some(first);
        Some(first)
    }

    /// 사슬 Ping을 보내지 못했다 — 사슬을 끝낸다.
    pub(crate) fn chain_send_failed(&mut self) {
        self.awaiting = None;
    }

    pub(crate) fn on_pong(&mut self, pong: &pb::Pong, t3_ms: i64) -> PongStep {
        let old_pong = pong.recv_ms == 0 || pong.send_ms == 0;
        let sample = if old_pong || pong.ping_sent_ms == 0 {
            None
        } else {
            sample_from_pong(pong.ping_sent_ms, pong.recv_ms, pong.send_ms, t3_ms)
        };
        if let Some(s) = sample {
            if self.samples.len() == RING {
                self.samples.pop_front();
            }
            self.samples.push_back(s);
        }
        let write =
            sample.filter(|s| self.run_known && self.written_rtt.is_none_or(|w| s.rtt_ms < w));
        if let Some(w) = write {
            self.written_rtt = Some(w.rtt_ms);
        }

        let mut next_ping = None;
        if pong.nonce != 0 && self.awaiting == Some(pong.nonce) {
            if old_pong || pong.nonce == *IDLE_CHAIN.end() || pong.nonce == *RUN_CHAIN.end() {
                self.awaiting = None;
            } else {
                self.awaiting = Some(pong.nonce + 1);
                next_ping = self.awaiting;
            }
        }
        PongStep {
            sample,
            write,
            next_ping,
        }
    }
}

/// 스트림 처리기 하나가 들고 있는 시계 상태 — 표본과 측정 run. 처리기의 `run_id`
/// (run마다 띄운 스트림만 `Some`)와 따로, 이 스트림에서 처음 안 run id를 `run`에 둔다.
/// `runs`/`pool` 잠금을 쥐지 않고 부른다(DB를 부른다).
#[derive(Default)]
pub(crate) struct StreamClock {
    tracker: ClockTracker,
    run: Option<String>,
    /// 풀 유휴 등록의 등록 세대 — 있으면 받아들인 표본을 풀 항목 고리에도 넣는다.
    pool_gen: Option<u64>,
    /// 부하기가 할당의 시계 값을 쓸 줄 안다(`Register.applies_clock_offset`).
    applies: bool,
}

impl StreamClock {
    /// 풀 유휴 등록이 받아들여진 순간(수락 Ping 뒤). 세대와 능력을 기억하고 유휴 사슬
    /// Ping(nonce 1)을 보낸다.
    pub(crate) fn pool_registered(&mut self, tx: &WorkerTx, generation: u64, applies: bool) {
        self.pool_gen = Some(generation);
        self.applies = applies;
        if let Some(nonce) = self.tracker.start_idle_chain() {
            self.send_chain_ping(tx, nonce);
        }
    }

    /// 이 스트림의 run을 안 순간. 첫 비어 있지 않은 run id만 받는다 — 최근 표본의 최선을 쓰고
    /// 사슬 Ping(nonce 6)을 보낸다. 할당의 시계 값을 쓰는 풀 스트림은 run 전 표본을 쓰지
    /// 않는다 — 2a 열이 보정에 쓴 표본과 겹치지 않는 「할당 뒤 다시 잰 값」이 되게.
    pub(crate) async fn run_known(
        &mut self,
        state: &CoordinatorState,
        tx: &WorkerTx,
        worker_id: &str,
        run_id: &str,
    ) {
        if run_id.is_empty() || self.run.is_some() {
            return;
        }
        self.run = Some(run_id.to_string());
        let after_run_only = self.applies && self.pool_gen.is_some();
        if let Some(s) = self.tracker.note_run(now_ms(), after_run_only) {
            write_clock(state, run_id, worker_id, s).await;
        }
        if let Some(nonce) = self.tracker.start_chain() {
            self.send_chain_ping(tx, nonce);
        }
    }

    /// Pong 하나. 다음 사슬 Ping을 먼저 보내고(쓰기를 기다리지 않게), 풀 스트림이면 받아들인
    /// 표본을 풀 항목 고리에 넣고(`pool` 잠금만 잠깐), 쓸 표본이 있으면 쓴다.
    pub(crate) async fn on_pong(
        &mut self,
        state: &CoordinatorState,
        tx: &WorkerTx,
        worker_id: Option<&str>,
        pong: &pb::Pong,
    ) {
        let Some(worker_id) = worker_id else {
            return;
        };
        let step = self.tracker.on_pong(pong, now_ms());
        if let Some(nonce) = step.next_ping {
            self.send_chain_ping(tx, nonce);
        }
        if let (Some(s), Some(generation)) = (step.sample, self.pool_gen) {
            state.pool_note_clock_sample(worker_id, generation, s).await;
        }
        if let (Some(s), Some(run_id)) = (step.write, self.run.as_deref()) {
            write_clock(state, run_id, worker_id, s).await;
        }
    }

    fn send_chain_ping(&mut self, tx: &WorkerTx, nonce: u64) {
        let ping = ServerMessage {
            payload: Some(ServerPayload::Ping(pb::Ping {
                nonce,
                sent_ms: now_ms(),
            })),
        };
        if tx.try_send(Ok(ping)).is_err() {
            self.tracker.chain_send_failed();
        }
    }
}

async fn write_clock(state: &CoordinatorState, run_id: &str, worker_id: &str, s: ClockSample) {
    if let Err(e) = set_worker_clock(&state.db, run_id, worker_id, s.offset_ms, s.err_ms).await {
        warn!(%run_id, %worker_id, error = %e, "failed to store worker clock offset");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pong(nonce: u64, t0: i64, t1: i64, t2: i64) -> pb::Pong {
        pb::Pong {
            nonce,
            ping_sent_ms: t0,
            recv_ms: t1,
            send_ms: t2,
        }
    }

    /// rtt가 `rtt`인 깨끗한 Pong(부하기 처리 시간 0)과 그 t3.
    fn pong_rtt(nonce: u64, rtt: i64) -> (pb::Pong, i64) {
        (pong(nonce, 1000, 3000, 3000), 1000 + rtt)
    }

    fn s(offset_ms: i64, err_ms: i64, rtt_ms: i64, at_ms: i64) -> ClockSample {
        ClockSample {
            offset_ms,
            err_ms,
            rtt_ms,
            at_ms,
        }
    }

    #[test]
    fn symmetric_delay_exact() {
        assert_eq!(
            sample_from_pong(1000, 3010, 3012, 1022),
            Some(s(2000, 11, 20, 1022))
        );
    }

    #[test]
    fn asymmetric_delay_truth_within_err() {
        let got = sample_from_pong(1000, 3030, 3031, 1033).unwrap();
        assert_eq!((got.offset_ms, got.rtt_ms, got.err_ms), (2014, 32, 17));
        assert!((got.offset_ms - 2000).abs() <= got.err_ms);
    }

    #[test]
    fn sub_ms_truth_within_err() {
        let got = sample_from_pong(1000, 3005, 3006, 1010).unwrap();
        assert_eq!((got.rtt_ms, got.offset_ms, got.err_ms), (9, 2000, 6));
        let (lo, hi) = (
            (got.offset_ms - got.err_ms) as f64,
            (got.offset_ms + got.err_ms) as f64,
        );
        assert!(lo <= 2000.7 && 2000.7 <= hi);
    }

    #[test]
    fn plus_one_needed_at_zero_rtt() {
        let got = sample_from_pong(1000, 3000, 3000, 1000).unwrap();
        assert_eq!((got.rtt_ms, got.offset_ms, got.err_ms), (0, 2000, 1));
        let (lo, hi) = (
            (got.offset_ms - got.err_ms) as f64,
            (got.offset_ms + got.err_ms) as f64,
        );
        assert!(lo <= 2000.7 && 2000.7 <= hi);
    }

    #[test]
    fn negative_odd_sum_truncates_toward_zero() {
        let got = sample_from_pong(3000, 1000, 1001, 3002).unwrap();
        assert_eq!((got.rtt_ms, got.offset_ms, got.err_ms), (1, -2000, 2));
    }

    #[test]
    fn discards() {
        assert_eq!(sample_from_pong(1000, 3006, 3005, 1010), None, "t2 < t1");
        assert_eq!(sample_from_pong(1000, 3005, 3006, 999), None, "rtt < 0");
        assert_eq!(sample_from_pong(0, 5, 5, 10_001), None, "rtt 10_001");
        assert!(sample_from_pong(0, 5, 5, 10_000).is_some(), "rtt 10_000");
        assert_eq!(sample_from_pong(0, 86_400_001, 86_400_001, 0), None);
        assert!(sample_from_pong(0, 86_400_000, 86_400_000, 0).is_some());
        assert_eq!(
            sample_from_pong(i64::MIN, i64::MAX, i64::MAX, i64::MIN),
            None
        );
        assert_eq!(sample_from_pong(0, i64::MAX, 0, i64::MIN), None);
    }

    #[test]
    fn on_pong_zero_field_no_sample() {
        for p in [
            pong(0, 0, 3000, 3000),
            pong(0, 1000, 0, 3000),
            pong(0, 1000, 3000, 0),
        ] {
            let mut t = ClockTracker::default();
            t.on_pong(&p, 1000);
            assert_eq!(t.best(), None, "{p:?}");
        }
    }

    #[test]
    fn best_min_rtt_ties_later() {
        let mut t = ClockTracker::default();
        for (rtt, at) in [(10, 100), (4, 200), (4, 300), (9, 400)] {
            t.on_pong(&pong(0, at - rtt, 3000, 3000), at);
        }
        let b = t.best().unwrap();
        assert_eq!((b.rtt_ms, b.at_ms), (4, 300));
    }

    #[test]
    fn ring_drops_oldest_after_8() {
        let mut t = ClockTracker::default();
        let (p, t3) = pong_rtt(0, 1);
        t.on_pong(&p, t3);
        for _ in 0..8 {
            let (p, t3) = pong_rtt(0, 5);
            t.on_pong(&p, t3);
        }
        assert_eq!(t.best().unwrap().rtt_ms, 5);
    }

    #[test]
    fn first_sample_after_note_run_is_written() {
        let mut t = ClockTracker::default();
        assert_eq!(t.note_run(5000, false), None);
        let (p, t3) = pong_rtt(0, 7);
        let step = t.on_pong(&p, t3);
        assert_eq!(step.write.map(|w| w.rtt_ms), Some(7));
    }

    #[test]
    fn smaller_rtt_written_equal_or_larger_not() {
        let mut t = ClockTracker::default();
        t.note_run(5000, false);
        let w = |t: &mut ClockTracker, rtt| {
            let (p, t3) = pong_rtt(0, rtt);
            t.on_pong(&p, t3).write.map(|w| w.rtt_ms)
        };
        assert_eq!(w(&mut t, 8), Some(8));
        assert_eq!(w(&mut t, 8), None, "같은 rtt");
        assert_eq!(w(&mut t, 9), None, "더 큰 rtt");
        assert_eq!(w(&mut t, 3), Some(3), "더 작은 rtt");
        assert_eq!(w(&mut t, 4), None, "쓴 값(3)보다 큼");
    }

    #[test]
    fn note_run_returns_best_fresh_and_remembers_its_rtt() {
        let mut t = ClockTracker::default();
        let (p, t3) = pong_rtt(0, 6);
        t.on_pong(&p, t3);
        assert_eq!(t.note_run(t3, false).map(|w| w.rtt_ms), Some(6));
        let (p, t3b) = pong_rtt(0, 6);
        assert_eq!(t.on_pong(&p, t3b).write, None, "쓴 rtt 6과 같음");
    }

    #[test]
    fn note_run_ignores_stale_samples() {
        let mut t = ClockTracker::default();
        let now = 2_000_000;
        t.on_pong(&pong(0, now - 600_001 - 5, 3000, 3000), now - 600_001);
        assert_eq!(t.note_run(now, false), None);
        let (p, _) = pong_rtt(0, 5);
        assert!(t.on_pong(&p, 1005).write.is_some());
    }

    #[test]
    fn note_run_keeps_sample_exactly_at_fresh_edge() {
        let mut t = ClockTracker::default();
        let now = 2_000_000;
        t.on_pong(&pong(0, now - 600_000 - 5, 3000, 3000), now - 600_000);
        assert!(t.note_run(now, false).is_some());
    }

    #[test]
    fn no_write_before_note_run() {
        let mut t = ClockTracker::default();
        for _ in 0..3 {
            let (p, t3) = pong_rtt(0, 5);
            assert_eq!(t.on_pong(&p, t3).write, None);
        }
    }

    fn next(t: &mut ClockTracker, nonce: u64) -> Option<u64> {
        let (p, t3) = pong_rtt(nonce, 5);
        t.on_pong(&p, t3).next_ping
    }

    #[test]
    fn run_chain_starts_at_six_and_ends_at_ten() {
        let mut t = ClockTracker::default();
        assert_eq!(t.start_chain(), Some(6));
        for n in 6..=9 {
            assert_eq!(next(&mut t, n), Some(n + 1));
        }
        assert_eq!(next(&mut t, 10), None);
        assert_eq!(next(&mut t, 10), None);
    }

    #[test]
    fn chain_ignores_heartbeat_pong() {
        let mut t = ClockTracker::default();
        t.start_chain();
        assert_eq!(next(&mut t, 0), None);
        assert_eq!(next(&mut t, 6), Some(7), "기다림 유지");
    }

    #[test]
    fn chain_ignores_duplicate_and_unexpected_nonce() {
        let mut t = ClockTracker::default();
        t.start_chain();
        assert_eq!(next(&mut t, 6), Some(7));
        assert_eq!(next(&mut t, 6), None, "중복");
        assert_eq!(next(&mut t, 9), None, "기다림 7에 9");
        assert_eq!(next(&mut t, 7), Some(8), "기다림 유지");
    }

    #[test]
    fn old_pong_stops_chain() {
        let mut t = ClockTracker::default();
        t.start_chain();
        assert_eq!(t.on_pong(&pong(6, 0, 0, 0), 1000).next_ping, None);
        assert_eq!(next(&mut t, 7), None);
    }

    #[test]
    fn old_pong_stops_run_chain() {
        let mut t = ClockTracker::default();
        assert_eq!(t.start_chain(), Some(6));
        assert_eq!(t.on_pong(&pong(6, 0, 0, 0), 1000).next_ping, None);
        assert_eq!(next(&mut t, 7), None);
    }

    #[test]
    fn stray_low_nonce_does_not_move_run_chain() {
        let mut t = ClockTracker::default();
        t.start_chain();
        assert_eq!(next(&mut t, 3), None);
        assert_eq!(next(&mut t, 6), Some(7));
    }

    #[test]
    fn discarded_sample_still_advances() {
        let mut t = ClockTracker::default();
        t.start_chain();
        let (p, t3) = pong_rtt(6, 10_001);
        let step = t.on_pong(&p, t3);
        assert_eq!(step.next_ping, Some(7));
        assert_eq!(t.best(), None);
    }

    #[test]
    fn send_failed_stops_chain() {
        let mut t = ClockTracker::default();
        t.start_chain();
        assert_eq!(next(&mut t, 6), Some(7));
        t.chain_send_failed();
        assert_eq!(next(&mut t, 7), None);
    }

    #[test]
    fn start_chain_only_once() {
        let mut t = ClockTracker::default();
        assert_eq!(t.start_chain(), Some(6));
        assert_eq!(t.start_chain(), None);
        t.chain_send_failed();
        assert_eq!(t.start_chain(), None);
    }

    #[test]
    fn after_run_only_ignores_pre_run_samples() {
        let mut t = ClockTracker::default();
        let (p, t3) = pong_rtt(0, 2);
        t.on_pong(&p, t3);
        assert_eq!(t.note_run(t3, true), None);
        let (p, t3) = pong_rtt(0, 9);
        assert_eq!(t.on_pong(&p, t3).write.map(|w| w.rtt_ms), Some(9));
        let (p, t3) = pong_rtt(0, 12);
        assert_eq!(t.on_pong(&p, t3).write, None, "나아질 때만");

        let mut c = ClockTracker::default();
        let (p, t3) = pong_rtt(0, 2);
        c.on_pong(&p, t3);
        assert_eq!(c.note_run(t3, false).map(|w| w.rtt_ms), Some(2));
    }

    #[test]
    fn idle_chain_runs_one_to_five_then_stops() {
        let mut t = ClockTracker::default();
        assert_eq!(t.start_idle_chain(), Some(1));
        assert_eq!(t.start_idle_chain(), None, "스트림에서 한 번");
        for n in 1..=4 {
            assert_eq!(next(&mut t, n), Some(n + 1));
        }
        assert_eq!(next(&mut t, 5), None);
        assert_eq!(next(&mut t, 5), None);
    }

    #[test]
    fn start_idle_chain_after_run_chain_is_none() {
        let mut t = ClockTracker::default();
        assert_eq!(t.start_chain(), Some(6));
        assert_eq!(t.start_idle_chain(), None);
        assert_eq!(next(&mut t, 6), Some(7), "run 사슬 그대로");
    }

    #[test]
    fn late_idle_pong_does_not_move_run_chain() {
        let mut t = ClockTracker::default();
        assert_eq!(t.start_idle_chain(), Some(1));
        assert_eq!(next(&mut t, 1), Some(2));
        assert_eq!(next(&mut t, 2), Some(3));
        assert_eq!(t.start_chain(), Some(6), "유휴 기다림을 버리고 run 사슬");
        assert_eq!(next(&mut t, 3), None, "늦은 유휴 Pong");
        assert_eq!(next(&mut t, 6), Some(7));
    }

    #[test]
    fn total_chain_pings_at_most_ten() {
        // 유휴 사슬을 어디서 끊고 run 사슬을 시작하든, 돌려받은 nonce는 10개 이하·각 한 번.
        for idle_answered in 0..=5u64 {
            let mut t = ClockTracker::default();
            let mut sent = vec![t.start_idle_chain().unwrap()];
            for n in 1..=idle_answered {
                if let Some(p) = next(&mut t, n) {
                    sent.push(p);
                }
            }
            sent.push(t.start_chain().unwrap());
            // 늦은 유휴 Pong을 전부 섞는다.
            for n in 1..=5 {
                assert_eq!(next(&mut t, n), None, "idle {n} after run chain");
            }
            for n in 6..=10 {
                if let Some(p) = next(&mut t, n) {
                    sent.push(p);
                }
                for late in 1..=5 {
                    assert_eq!(next(&mut t, late), None);
                }
            }
            assert_eq!(t.start_idle_chain(), None);
            assert_eq!(t.start_chain(), None);
            let mut uniq = sent.clone();
            uniq.sort_unstable();
            uniq.dedup();
            assert_eq!(uniq.len(), sent.len(), "{sent:?}");
            assert!(sent.len() <= 10, "{sent:?}");
            assert!(sent.iter().filter(|n| RUN_CHAIN.contains(n)).count() == 5);
        }
    }

    #[test]
    fn old_pong_stops_idle_chain() {
        let mut t = ClockTracker::default();
        assert_eq!(t.start_idle_chain(), Some(1));
        assert_eq!(t.on_pong(&pong(1, 0, 0, 0), 1000).next_ping, None);
        assert_eq!(next(&mut t, 2), None);
        assert_eq!(t.start_chain(), Some(6), "run 사슬은 따로 시작");
    }

    #[test]
    fn pong_step_reports_accepted_sample() {
        let mut t = ClockTracker::default();
        let (p, t3) = pong_rtt(0, 4);
        let step = t.on_pong(&p, t3);
        assert_eq!(step.sample.map(|s| s.rtt_ms), Some(4), "run 전에도");
        assert_eq!(step.write, None);
        let (p, t3) = pong_rtt(0, 10_001);
        assert_eq!(t.on_pong(&p, t3).sample, None, "버린 표본");
        assert_eq!(t.on_pong(&pong(0, 0, 0, 0), 1000).sample, None, "옛 Pong");
        t.note_run(t3, false);
        let (p, t3) = pong_rtt(0, 9);
        assert_eq!(t.on_pong(&p, t3).sample.map(|s| s.rtt_ms), Some(9));
    }

    #[test]
    fn pool_clock_max_age_ms_values() {
        assert_eq!(pool_clock_max_age_ms(10), 600_000);
        assert_eq!(pool_clock_max_age_ms(300), 600_000);
        assert_eq!(pool_clock_max_age_ms(301), 602_000);
        assert_eq!(pool_clock_max_age_ms(900), 1_800_000);
        assert_eq!(pool_clock_max_age_ms(u64::MAX), i64::MAX);
    }

    #[test]
    fn best_since_free_fn_ties_take_later() {
        let v = [s(1, 3, 4, 100), s(2, 3, 4, 200), s(3, 3, 9, 300)];
        assert_eq!(best_since(&v, 0), Some(v[1]));
        assert_eq!(best_since(&v, 201), Some(v[2]));
        assert_eq!(best_since(&v, 301), None);
    }
}
