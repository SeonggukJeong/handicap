//! 시험이 도는 동안 이 PC가 바빴는지를 잰다.
//!
//! 스레드 하나가 1ms 잠들기를 되풀이하며 「깨어나야 할 시각보다 얼마나 늦게 깨어났는지」를
//! 적는다. CPU가 밀리면 이 값이 커진다. 판정에는 쓰지 않고 보고서에 함께 싣는다.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::stats::nearest_rank;

const SLEEP: Duration = Duration::from_millis(1);

/// 깨어남 지연 p99.9가 이 값 이상이면 「PC가 바빴다」고 적는다. 실측이 없는 운영체제는 None
/// (잠들기의 정밀도가 운영체제마다 달라 macOS 값을 그대로 쓸 수 없다).
/// 근거는 `docs/dev/measurement-verification.md` 「PC 상태」.
pub fn busy_p999_us(os: &str) -> Option<u64> {
    (os == "macos").then_some(1_700)
}

#[derive(Clone, Debug, PartialEq)]
pub struct WakeDelay {
    pub n: u64,
    pub p50_us: u64,
    pub p99_us: u64,
    pub p999_us: u64,
    pub max_us: u64,
}

impl WakeDelay {
    /// 기준이 없는 운영체제는 None.
    pub fn busy(&self, os: &str) -> Option<bool> {
        busy_p999_us(os).map(|limit| self.p999_us >= limit)
    }
}

/// 표본(늦은 시간, µs)에서 통계를 낸다. 비어 있으면 None.
pub fn wake_delay(mut samples_us: Vec<u64>) -> Option<WakeDelay> {
    if samples_us.is_empty() {
        return None;
    }
    samples_us.sort_unstable();
    Some(WakeDelay {
        n: samples_us.len() as u64,
        p50_us: nearest_rank(&samples_us, 500),
        p99_us: nearest_rank(&samples_us, 990),
        p999_us: nearest_rank(&samples_us, 999),
        max_us: samples_us[samples_us.len() - 1],
    })
}

pub struct WakeProbe {
    stop: Arc<AtomicBool>,
    handle: JoinHandle<Vec<u64>>,
}

impl WakeProbe {
    pub fn start() -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            let mut late = Vec::new();
            while !flag.load(Ordering::Relaxed) {
                let before = Instant::now();
                std::thread::sleep(SLEEP);
                let took = before.elapsed();
                late.push(took.saturating_sub(SLEEP).as_micros() as u64);
            }
            late
        });
        Self { stop, handle }
    }

    /// 재기를 멈추고 통계를 낸다. 스레드가 죽었거나 표본이 없으면 None.
    pub fn finish(self) -> Option<WakeDelay> {
        self.stop.store(true, Ordering::Relaxed);
        self.handle.join().ok().and_then(wake_delay)
    }
}
