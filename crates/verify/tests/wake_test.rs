//! 깨어남 지연(시험이 도는 동안 PC가 바빴는지) 재기.

use std::time::Duration;

use handicap_verify::wake::{WakeDelay, WakeProbe, busy_p999_us, wake_delay};

#[test]
fn stats_use_nearest_rank() {
    let samples: Vec<u64> = (1..=2_000).rev().collect();
    assert_eq!(
        wake_delay(samples),
        Some(WakeDelay {
            n: 2_000,
            p50_us: 1_000,
            p99_us: 1_980,
            p999_us: 1_998,
            max_us: 2_000,
        })
    );
}

#[test]
fn no_samples_is_none() {
    assert_eq!(wake_delay(Vec::new()), None);
}

#[test]
fn busy_starts_at_the_threshold() {
    let at = |p999_us| WakeDelay {
        n: 1_000,
        p50_us: 0,
        p99_us: 0,
        p999_us,
        max_us: p999_us,
    };
    let limit = busy_p999_us("macos").expect("macOS는 실측이 있다");
    assert_eq!(at(limit - 1).busy("macos"), Some(false));
    assert_eq!(at(limit).busy("macos"), Some(true));
}

#[test]
fn os_without_measurement_has_no_busy_verdict() {
    let d = WakeDelay {
        n: 1_000,
        p50_us: 0,
        p99_us: 0,
        p999_us: 50_000,
        max_us: 50_000,
    };
    assert_eq!(busy_p999_us("linux"), None);
    assert_eq!(busy_p999_us("windows"), None);
    assert_eq!(d.busy("windows"), None);
}

#[test]
fn probe_collects_samples_until_finished() {
    let probe = WakeProbe::start();
    std::thread::sleep(Duration::from_millis(100));
    let d = probe.finish().expect("100ms 동안 표본이 하나는 있다");
    // 1ms 잠들기를 100ms 동안: 늦게 깨어나도 표본은 여럿이고 100개를 넘지 못한다.
    assert!(d.n >= 5 && d.n <= 100, "{d:?}");
    assert!(
        d.p50_us <= d.p99_us && d.p99_us <= d.p999_us && d.p999_us <= d.max_us,
        "{d:?}"
    );
}
