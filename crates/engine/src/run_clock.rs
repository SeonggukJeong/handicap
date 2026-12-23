//! run 시계 — 엔진이 기록하는 모든 시각(초 창·open-loop 시작 ms·준비 구간 완료 ms)의 단일 출처.
//!
//! `Wall`은 PC 벽시계(+ 시험용 밀기). `Aligned`는 컨트롤러 시계에 맞춘 값으로, 시작 때 한 번
//! `base`를 정하고 그 뒤로는 `Instant` 경과만 더한다 — 벽시계가 도중에 뛰어도 기록 시각은 안 튄다.
//! 시간 소스를 주입하는 `*_at` 함수는 순수라 단위 시험이 시각을 고정해 쓴다.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tracing::warn;

/// 맞춤 값으로 믿는 한도(ms). 이보다 크면 잘못 잰 값으로 보고 맞추지 않는다.
pub const MAX_ABS_OFFSET_MS: i64 = 86_400_000;

/// 요청받은 시작 시각을 기다리는 한도(ms).
const MAX_START_WAIT_MS: u128 = 2_000;

const NANOS_PER_MS: u128 = 1_000_000;
const NANOS_PER_SECOND: u128 = 1_000_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunClock {
    /// PC 벽시계 + `skew_ms`(시험용 밀기, 보통 0).
    Wall { skew_ms: i64 },
    /// 컨트롤러 시계에 맞춤: `base`(시작 시점의 컨트롤러 시각) + `origin`부터의 경과.
    Aligned { base: Duration, origin: Instant },
}

impl Default for RunClock {
    fn default() -> Self {
        RunClock::Wall { skew_ms: 0 }
    }
}

fn wall_since_epoch() -> Option<Duration> {
    SystemTime::now().duration_since(UNIX_EPOCH).ok()
}

fn wall_at(skew_ms: i64, wall: Option<Duration>) -> Duration {
    let w = wall.unwrap_or(Duration::ZERO);
    let ms = Duration::from_millis(skew_ms.unsigned_abs());
    if skew_ms >= 0 {
        w.saturating_add(ms)
    } else {
        w.saturating_sub(ms)
    }
}

fn aligned_at(base: Duration, origin: Instant, now: Instant) -> Duration {
    base.saturating_add(now.saturating_duration_since(origin))
}

impl RunClock {
    /// `offset_ms` = 「부하기 시계 − 컨트롤러 시계」. 없으면 `Wall`.
    pub fn new(skew_ms: i64, offset_ms: Option<i64>) -> Self {
        Self::new_at(skew_ms, offset_ms, wall_since_epoch(), Instant::now())
    }

    /// 순수 생성. `wall: None` = 벽시계가 기점 앞. 맞출 수 없으면 경고만 내고 `Wall{skew_ms}`.
    pub fn new_at(
        skew_ms: i64,
        offset_ms: Option<i64>,
        wall: Option<Duration>,
        origin: Instant,
    ) -> Self {
        let fallback = RunClock::Wall { skew_ms };
        let Some(o) = offset_ms else {
            return fallback;
        };
        if !(-MAX_ABS_OFFSET_MS..=MAX_ABS_OFFSET_MS).contains(&o) {
            warn!(offset_ms = o, "시계 차이가 한도를 넘어 맞추지 않음");
            return fallback;
        }
        // base = 벽시계 + skew − o (ms 단위 차이를 ns Duration에 더하고 뺀다).
        let delta = skew_ms.saturating_sub(o);
        let ms = Duration::from_millis(delta.unsigned_abs());
        let base = wall.and_then(|w| {
            if delta >= 0 {
                Some(w.saturating_add(ms))
            } else {
                w.checked_sub(ms)
            }
        });
        match base {
            Some(base) => RunClock::Aligned { base, origin },
            None => {
                warn!(offset_ms = o, "맞춘 시각이 기점 앞이라 맞추지 않음");
                fallback
            }
        }
    }

    /// 변형이 필요로 하는 시간 소스 하나만 읽는다(요청마다 불리는 경로).
    pub fn now(&self) -> Duration {
        match *self {
            RunClock::Wall { skew_ms } => wall_at(skew_ms, wall_since_epoch()),
            RunClock::Aligned { base, origin } => aligned_at(base, origin, Instant::now()),
        }
    }

    /// 순수. `Wall`: `(wall 또는 0) ± skew` 포화. `Aligned`: `base + (now − origin)` 포화.
    pub fn now_at(&self, wall: Option<Duration>, now: Instant) -> Duration {
        match *self {
            RunClock::Wall { skew_ms } => wall_at(skew_ms, wall),
            RunClock::Aligned { base, origin } => aligned_at(base, origin, now),
        }
    }

    pub fn now_ms_at(&self, wall: Option<Duration>, now: Instant) -> i64 {
        i64::try_from(self.now_at(wall, now).as_millis()).unwrap_or(i64::MAX)
    }

    pub fn now_s_at(&self, wall: Option<Duration>, now: Instant) -> i64 {
        i64::try_from(self.now_at(wall, now).as_secs()).unwrap_or(i64::MAX)
    }

    pub fn now_ms(&self) -> i64 {
        i64::try_from(self.now().as_millis()).unwrap_or(i64::MAX)
    }

    pub fn now_s(&self) -> i64 {
        i64::try_from(self.now().as_secs()).unwrap_or(i64::MAX)
    }

    /// 정각 초에 맞춘 부하 시작 `(Instant, 이 시계의 ms)`.
    /// 벽시계를 먼저 읽는다 — `Instant`를 먼저 읽으면 첫 도착이 앞 초에 들 수 있다.
    pub fn start_pair(&self, requested_ms: Option<i64>) -> (Instant, i64) {
        let wall = match self {
            RunClock::Wall { .. } => wall_since_epoch(),
            RunClock::Aligned { .. } => None,
        };
        self.start_pair_at(requested_ms, wall, Instant::now())
    }

    /// 순수. `requested_ms`가 정각 초이고 지금부터 `MAX_START_WAIT_MS` 안이면 그 시각,
    /// 아니면 지금 이상인 첫 정각 초.
    pub fn start_pair_at(
        &self,
        requested_ms: Option<i64>,
        wall: Option<Duration>,
        now: Instant,
    ) -> (Instant, i64) {
        let now_ns = self.now_at(wall, now).as_nanos();
        let target_ns = requested_ms
            .and_then(|ms| u128::try_from(ms).ok())
            .map(|ms| ms * NANOS_PER_MS)
            .filter(|&ns| {
                ns % NANOS_PER_SECOND == 0
                    && ns >= now_ns
                    && ns - now_ns <= MAX_START_WAIT_MS * NANOS_PER_MS
            })
            .unwrap_or_else(|| now_ns.div_ceil(NANOS_PER_SECOND) * NANOS_PER_SECOND);
        let wait = Duration::from_nanos(u64::try_from(target_ns - now_ns).unwrap_or(0));
        let target_ms = i64::try_from(target_ns / NANOS_PER_MS).unwrap_or(i64::MAX);
        (now.checked_add(wait).unwrap_or(now), target_ms)
    }

    pub fn is_aligned(&self) -> bool {
        matches!(self, RunClock::Aligned { .. })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wall0() -> RunClock {
        RunClock::Wall { skew_ms: 0 }
    }

    #[test]
    fn wall_zero_matches_old_functions() {
        let i = Instant::now();
        let old_s = |w: Duration| w.as_secs() as i64;
        let old_ms = |w: Duration| w.as_millis() as i64;
        for w in [
            Duration::new(1_765_000_000, 999_999_999),
            Duration::new(1_765_000_000, 500_000),
            Duration::ZERO,
            Duration::from_millis(1_500),
        ] {
            assert_eq!(wall0().now_s_at(Some(w), i), old_s(w), "{w:?}");
            assert_eq!(wall0().now_ms_at(Some(w), i), old_ms(w), "{w:?}");
        }
        assert_eq!(wall0().now_s_at(None, i), 0);
        assert_eq!(wall0().now_ms_at(None, i), 0);
        assert_eq!(
            wall0().now_ms_at(Some(Duration::new(1_765_000_000, 999_999_999)), i),
            1_765_000_000_999
        );
    }

    #[test]
    fn wall_skew_adds_and_saturates() {
        let i = Instant::now();
        let s10 = Some(Duration::from_secs(10));
        assert_eq!(
            RunClock::Wall { skew_ms: 2000 }.now_at(s10, i),
            Duration::from_secs(12)
        );
        assert_eq!(
            RunClock::Wall { skew_ms: -2000 }.now_at(Some(Duration::from_secs(1)), i),
            Duration::ZERO
        );
        let _ = RunClock::Wall { skew_ms: i64::MAX }.now_at(s10, i);
        let _ = RunClock::Wall { skew_ms: i64::MIN }.now_at(s10, i);
        let _ = RunClock::Wall { skew_ms: i64::MAX }.now_ms_at(s10, i);
    }

    #[test]
    fn aligned_base_subtracts_offset() {
        let o = Instant::now();
        let w = Some(Duration::from_secs(100));
        assert_eq!(
            RunClock::new_at(0, Some(2000), w, o).now_at(None, o),
            Duration::from_secs(98)
        );
        assert_eq!(
            RunClock::new_at(0, Some(-2000), w, o).now_at(None, o),
            Duration::from_secs(102)
        );
        assert_eq!(
            RunClock::new_at(2000, Some(2000), w, o).now_at(None, o),
            Duration::from_secs(100)
        );
    }

    #[test]
    fn aligned_advances_by_elapsed_and_ignores_wall() {
        let o = Instant::now();
        let c = RunClock::new_at(0, Some(0), Some(Duration::from_secs(100)), o);
        let later = o + Duration::from_millis(1500);
        let want = Duration::from_millis(101_500);
        assert_eq!(c.now_at(Some(Duration::from_secs(5)), later), want);
        assert_eq!(c.now_at(Some(Duration::from_secs(9_999)), later), want);
        assert_eq!(c.now_at(None, later), want);
    }

    #[test]
    fn aligned_out_of_range_falls_back_to_wall() {
        let o = Instant::now();
        let w = Some(Duration::from_secs(100));
        for off in [86_400_001, -86_400_001, i64::MAX, i64::MIN] {
            assert_eq!(
                RunClock::new_at(7, Some(off), w, o),
                RunClock::Wall { skew_ms: 7 },
                "{off}"
            );
        }
        // 경계(±86_400_000 ms)는 포함 — 벽시계가 충분히 커서 base가 기점 뒤.
        let big = Some(Duration::from_secs(1_765_000_000));
        assert!(RunClock::new_at(0, Some(86_400_000), big, o).is_aligned());
        assert!(RunClock::new_at(0, Some(-86_400_000), big, o).is_aligned());
        assert!(!RunClock::new_at(0, None, big, o).is_aligned());
    }

    #[test]
    fn aligned_base_before_epoch_falls_back() {
        let o = Instant::now();
        assert_eq!(
            RunClock::new_at(0, Some(5000), Some(Duration::from_secs(1)), o),
            wall0()
        );
        assert_eq!(RunClock::new_at(0, Some(0), None, o), wall0());
    }

    #[test]
    fn wall_now_reads_wall_clock() {
        let before = wall_since_epoch().unwrap().as_secs() as i64;
        let got = wall0().now_s();
        let after = wall_since_epoch().unwrap().as_secs() as i64;
        assert!(
            (before..=after).contains(&got),
            "{got} not in [{before}, {after}]"
        );
        let ms = wall0().now_ms();
        assert!(ms >= before * 1000);
    }

    #[test]
    fn start_pair_takes_a_near_whole_second_or_the_next_one() {
        const S: i64 = 1_765_000_000;
        const WHOLE: i64 = S * 1_000;
        let o = Instant::now();
        let part = Duration::new(S as u64, 300_000_000);
        let exact = Duration::from_secs(S as u64);
        let ms = Duration::from_millis;
        // (지금, 요청, 기대 시작 ms, 기대 기다림)
        let cases = [
            (part, None, WHOLE + 1_000, ms(700)),
            (part, Some(WHOLE + 1_000), WHOLE + 1_000, ms(700)),
            (part, Some(WHOLE + 2_000), WHOLE + 2_000, ms(1_700)),
            // 지남
            (part, Some(WHOLE), WHOLE + 1_000, ms(700)),
            // 2,000 ms 뒤까지만
            (exact, Some(WHOLE + 2_000), WHOLE + 2_000, ms(2_000)),
            (exact - ms(1), Some(WHOLE + 2_000), WHOLE, ms(1)),
            // 정각이 아님
            (part, Some(WHOLE + 1_500), WHOLE + 1_000, ms(700)),
            // 지금이 정각
            (exact, None, WHOLE, Duration::ZERO),
            (exact, Some(WHOLE), WHOLE, Duration::ZERO),
            // 나노초 하나 모자람·넘침
            (
                exact - Duration::from_nanos(1),
                None,
                WHOLE,
                Duration::from_nanos(1),
            ),
            (
                exact + Duration::from_nanos(1),
                Some(WHOLE),
                WHOLE + 1_000,
                Duration::from_nanos(999_999_999),
            ),
            (part, Some(i64::MAX), WHOLE + 1_000, ms(700)),
            (part, Some(i64::MIN), WHOLE + 1_000, ms(700)),
        ];
        for (now, requested, want_ms, wait) in cases {
            // 같은 「지금」을 두 변형으로 만든다.
            let wall = (wall0(), Some(now));
            let aligned = (
                RunClock::Aligned {
                    base: now,
                    origin: o,
                },
                None,
            );
            for (clock, w) in [wall, aligned] {
                assert_eq!(
                    clock.start_pair_at(requested, w, o),
                    (o + wait, want_ms),
                    "{now:?} {requested:?} {clock:?}"
                );
            }
        }
    }

    #[test]
    fn start_pair_saturates() {
        let o = Instant::now();
        let c = RunClock::Aligned {
            base: Duration::MAX,
            origin: o,
        };
        assert_eq!(c.start_pair_at(None, None, o).1, i64::MAX);
        assert_eq!(c.start_pair_at(Some(i64::MAX), None, o).1, i64::MAX);
    }

    #[test]
    fn start_pair_reads_the_wall_clock() {
        let before = wall0().now_ms();
        let (at, ms) = wall0().start_pair(None);
        let after = wall0().now_ms();
        assert_eq!(ms % 1_000, 0);
        assert!(
            (before..=after + 1_000).contains(&ms),
            "{before} {ms} {after}"
        );
        assert!(at.saturating_duration_since(Instant::now()) <= Duration::from_secs(1));
    }

    #[test]
    fn now_ms_now_s_saturate() {
        let o = Instant::now();
        let c = RunClock::Aligned {
            base: Duration::MAX,
            origin: o,
        };
        assert_eq!(c.now_ms(), i64::MAX);
        assert_eq!(c.now_s(), i64::MAX);
    }
}
