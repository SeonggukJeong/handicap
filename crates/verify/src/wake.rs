//! 시험이 도는 동안 이 PC가 바빴는지를 잰다.
//!
//! 스레드 하나가 1ms 잠들기를 되풀이하며 「깨어나야 할 시각보다 얼마나 늦게 깨어났는지」를
//! 적는다. CPU가 밀리면 이 값이 커진다. 판정에는 쓰지 않고 보고서에 함께 싣는다.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::stats::nearest_rank;

const SLEEP: Duration = Duration::from_millis(1);
const MICROS_PER_SEC: u64 = 1_000_000;

/// 멈춤이 있던 초를 보고서에 올리는 개수의 상한.
pub const MAX_STALL_SECONDS: usize = 20;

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

/// 1ms 잠들기가 이 값 이상 늦게 깨어나면 「멈춤」 하나로 센다. 실측이 없는 운영체제는 None.
/// 근거는 `docs/dev/measurement-verification.md` 「PC 상태」.
pub fn stall_limit_us(os: &str) -> Option<u64> {
    (os == "macos").then_some(5_000)
}

/// 멈춤인지의 판단은 스레드도 이 함수로만 한다.
pub fn is_stall(late_us: u64, limit_us: u64) -> bool {
    late_us >= limit_us
}

/// 멈춤을 벽시계 초마다 묶은 것. 열쇠는 UNIX 초, 값은 (그 초에 걸친 멈춤 수, 그 초의 가장 긴 길이 µs).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StallLog {
    pub count: u64,
    pub max_us: u64,
    pub by_second: BTreeMap<i64, (u64, u64)>,
}

impl StallLog {
    /// 멈춤 하나를 적는다. 걸린 시간 = 늦은 시간 + 잠든 1ms, 깨어난 시각에서 그만큼 앞이 시작이다.
    /// 시작 초부터 깨어난 초까지 모든 초에 한 번씩 센다. 기준은 부르는 쪽이 이미 봤다.
    pub fn add(&mut self, wake_wall_us: u64, late_us: u64) {
        let took = late_us.saturating_add(SLEEP.as_micros() as u64);
        let start = wake_wall_us.saturating_sub(took);
        for sec in (start / MICROS_PER_SEC)..=(wake_wall_us / MICROS_PER_SEC) {
            let e = self.by_second.entry(sec as i64).or_insert((0, 0));
            e.0 += 1;
            e.1 = e.1.max(late_us);
        }
        self.count += 1;
        self.max_us = self.max_us.max(late_us);
    }

    /// `span` = (기준 초, 마지막 응답 초), 둘 다 벽시계 초. 없으면 번호를 붙이지 않는다.
    pub fn numbered(&self, limit_us: u64, span: Option<(i64, i64)>) -> Stalls {
        let numbered = span.map(|(base, last)| {
            let mut inside: Vec<StallSecond> = Vec::new();
            let (mut outside_seconds, mut outside_max_us) = (0u64, 0u64);
            for (&sec, &(count, max_us)) in &self.by_second {
                if (base..=last).contains(&sec) {
                    inside.push(StallSecond {
                        second: sec - base,
                        count,
                        max_us,
                    });
                } else {
                    outside_seconds += 1;
                    outside_max_us = outside_max_us.max(max_us);
                }
            }
            let mut hidden_seconds = 0;
            if inside.len() > MAX_STALL_SECONDS {
                // 긴 쪽부터, 같으면 번호가 작은 쪽부터 고른다.
                inside.sort_by(|a, b| b.max_us.cmp(&a.max_us).then(a.second.cmp(&b.second)));
                hidden_seconds = (inside.len() - MAX_STALL_SECONDS) as u64;
                inside.truncate(MAX_STALL_SECONDS);
                inside.sort_by_key(|s| s.second);
            }
            Numbered {
                seconds: inside,
                hidden_seconds,
                outside_seconds,
                outside_max_us,
            }
        });
        Stalls {
            limit_us,
            count: self.count,
            max_us: self.max_us,
            numbered,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct StallSecond {
    /// 번호: 그 초 − 기준 초.
    pub second: i64,
    pub count: u64,
    pub max_us: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Numbered {
    pub seconds: Vec<StallSecond>,
    pub hidden_seconds: u64,
    pub outside_seconds: u64,
    pub outside_max_us: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stalls {
    pub limit_us: u64,
    pub count: u64,
    pub max_us: u64,
    pub numbered: Option<Numbered>,
}

type ProbeOut = (Vec<u64>, Option<StallLog>);

pub struct WakeProbe {
    stop: Arc<AtomicBool>,
    handle: JoinHandle<ProbeOut>,
}

impl WakeProbe {
    /// `stall_limit_us`가 있으면 그 이상 늦은 깨어남을 멈춤으로 적는다.
    pub fn start(stall_limit_us: Option<u64>) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            let mut late = Vec::new();
            let mut stalls = stall_limit_us.map(|_| StallLog::default());
            while !flag.load(Ordering::Relaxed) {
                let before = Instant::now();
                std::thread::sleep(SLEEP);
                let took = before.elapsed();
                let late_us = took.saturating_sub(SLEEP).as_micros() as u64;
                late.push(late_us);
                if let (Some(limit), Some(log)) = (stall_limit_us, stalls.as_mut())
                    && is_stall(late_us, limit)
                {
                    let wall = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map_or(0, |d| d.as_micros() as u64);
                    log.add(wall, late_us);
                }
            }
            (late, stalls)
        });
        Self { stop, handle }
    }

    /// 재기를 멈추고 통계를 낸다. 스레드가 죽었으면 `(None, None)`. 표본이 없으면 앞이 None.
    /// 뒤는 기준을 받았을 때만 Some(멈춤이 0번이면 빈 `StallLog`).
    pub fn finish(self) -> (Option<WakeDelay>, Option<StallLog>) {
        self.stop.store(true, Ordering::Relaxed);
        match self.handle.join() {
            Ok((late, stalls)) => (wake_delay(late), stalls),
            Err(_) => (None, None),
        }
    }
}
