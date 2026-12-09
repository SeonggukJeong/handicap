//! 깨어남 지연(시험이 도는 동안 PC가 바빴는지) 재기.

use std::time::Duration;

use handicap_verify::wake::{
    MAX_STALL_SECONDS, Numbered, StallLog, StallSecond, Stalls, WakeDelay, WakeProbe, busy_p999_us,
    is_stall, stall_limit_us, wake_delay,
};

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
    let probe = WakeProbe::start(None);
    std::thread::sleep(Duration::from_millis(100));
    let d = probe.finish().0.expect("100ms 동안 표본이 하나는 있다");
    // 1ms 잠들기를 100ms 동안: 늦게 깨어나도 표본은 여럿이고 100개를 넘지 못한다.
    assert!(d.n >= 5 && d.n <= 100, "{d:?}");
    assert!(
        d.p50_us <= d.p99_us && d.p99_us <= d.p999_us && d.p999_us <= d.max_us,
        "{d:?}"
    );
}

const S: u64 = 1_000_000;

#[test]
fn stall_limit_is_macos_only() {
    assert_eq!(stall_limit_us("macos"), Some(5_000));
    assert_eq!(stall_limit_us("linux"), None);
    assert_eq!(stall_limit_us("windows"), None);
}

#[test]
fn stall_starts_at_the_limit() {
    assert!(!is_stall(4_999, 5_000));
    assert!(is_stall(5_000, 5_000));
    assert!(is_stall(5_001, 5_000));
}

#[test]
fn stall_inside_one_second() {
    let mut log = StallLog::default();
    log.add(100 * S + 500_000, 7_000);
    assert_eq!((log.count, log.max_us), (1, 7_000));
    assert_eq!(
        log.by_second.iter().collect::<Vec<_>>(),
        vec![(&100, &(1, 7_000))]
    );
}

#[test]
fn stall_start_includes_the_sleep() {
    // 깨어난 시각 101.0085초, 늦은 시간 8ms → 걸린 시간 9ms → 시작 100.9995초: 두 초에 걸친다.
    // 「깨어난 시각 − 늦은 시간」(101.0005초)으로 잡으면 100초가 빠진다.
    let mut log = StallLog::default();
    log.add(101 * S + 8_500, 8_000);
    assert_eq!(log.count, 1);
    assert_eq!(
        log.by_second.iter().collect::<Vec<_>>(),
        vec![(&100, &(1, 8_000)), (&101, &(1, 8_000))]
    );
}

#[test]
fn long_stall_marks_every_second() {
    let mut log = StallLog::default();
    log.add(103 * S + 100_000, 2_500_000);
    assert_eq!(log.count, 1);
    assert_eq!(
        log.by_second.keys().copied().collect::<Vec<_>>(),
        vec![100, 101, 102, 103]
    );
}

#[test]
fn early_wake_does_not_underflow() {
    let mut log = StallLog::default();
    log.add(500, 9_000);
    assert_eq!(log.by_second.keys().copied().collect::<Vec<_>>(), vec![0]);
}

#[test]
fn many_stalls_keep_one_entry_per_second() {
    let mut log = StallLog::default();
    for i in 0..50_000u64 {
        log.add(100 * S + 10_000 + i * 10, 6_000);
    }
    assert_eq!(log.count, 50_000);
    assert_eq!(log.by_second.len(), 1);
    assert_eq!(log.by_second[&100], (50_000, 6_000));
}

#[test]
fn numbers_count_from_the_base_second() {
    let mut log = StallLog::default();
    log.add(103 * S + 500_000, 7_000);
    log.add(103 * S + 600_000, 9_000);
    log.add(110 * S + 500_000, 6_000);
    assert_eq!(
        log.numbered(5_000, Some((100, 110))),
        Stalls {
            limit_us: 5_000,
            count: 3,
            max_us: 9_000,
            numbered: Some(Numbered {
                seconds: vec![
                    StallSecond {
                        second: 3,
                        count: 2,
                        max_us: 9_000
                    },
                    StallSecond {
                        second: 10,
                        count: 1,
                        max_us: 6_000
                    },
                ],
                hidden_seconds: 0,
                outside_seconds: 0,
                outside_max_us: 0,
            }),
        }
    );
}

#[test]
fn far_seconds_count_as_outside() {
    let mut log = StallLog::default();
    log.add(99 * S + 500_000, 7_000); // 기준 초보다 앞
    log.add(111 * S + 500_000, 12_000); // 마지막 응답 초보다 뒤
    log.add(5 * S + 500_000, 6_000); // 벽시계가 뒤로 뛴 것처럼 먼 초
    let n = log.numbered(5_000, Some((100, 110))).numbered.unwrap();
    assert!(n.seconds.is_empty());
    assert_eq!((n.outside_seconds, n.outside_max_us), (3, 12_000));
}

#[test]
fn stall_across_the_span_edge_is_in_both() {
    let mut log = StallLog::default();
    log.add(100 * S + 2_000, 8_000); // 99초에서 시작해 100초에 깬다
    let s = log.numbered(5_000, Some((100, 110)));
    let n = s.numbered.unwrap();
    assert_eq!(s.count, 1);
    assert_eq!(
        n.seconds,
        vec![StallSecond {
            second: 0,
            count: 1,
            max_us: 8_000
        }]
    );
    assert_eq!((n.outside_seconds, n.outside_max_us), (1, 8_000));
}

#[test]
fn more_than_twenty_seconds_hide_the_rest() {
    let mut log = StallLog::default();
    // 초 번호 0..=24, 길이는 번호가 클수록 길다. 번호 5와 6만 같은 길이.
    for k in 0..25u64 {
        let late = if k == 6 { 6_000 + 5 } else { 6_000 + k };
        log.add((100 + k) * S + 500_000, late);
    }
    let n = log.numbered(5_000, Some((100, 200))).numbered.unwrap();
    assert_eq!(n.seconds.len(), MAX_STALL_SECONDS);
    assert_eq!(n.hidden_seconds, 5);
    // 가장 짧은 다섯(번호 0–4)이 빠지고, 같은 길이인 5와 6은 둘 다 남는다. 번호 순.
    let shown: Vec<i64> = n.seconds.iter().map(|s| s.second).collect();
    assert_eq!(shown, (5..25).collect::<Vec<i64>>());
}

#[test]
fn equal_length_keeps_the_smaller_number() {
    let mut log = StallLog::default();
    for k in 0..21u64 {
        log.add((100 + k) * S + 500_000, 6_000);
    }
    let n = log.numbered(5_000, Some((100, 200))).numbered.unwrap();
    let shown: Vec<i64> = n.seconds.iter().map(|s| s.second).collect();
    assert_eq!(shown, (0..20).collect::<Vec<i64>>());
    assert_eq!(n.hidden_seconds, 1);
}

#[test]
fn no_frame_gives_no_numbers() {
    let mut log = StallLog::default();
    log.add(100 * S + 500_000, 7_000);
    let s = log.numbered(5_000, None);
    assert_eq!((s.count, s.max_us, s.numbered), (1, 7_000, None));
}

#[test]
fn no_stalls_with_a_frame_is_all_zero() {
    let s = StallLog::default().numbered(5_000, Some((100, 110)));
    assert_eq!(
        s,
        Stalls {
            limit_us: 5_000,
            count: 0,
            max_us: 0,
            numbered: Some(Numbered {
                seconds: vec![],
                hidden_seconds: 0,
                outside_seconds: 0,
                outside_max_us: 0
            }),
        }
    );
}

#[test]
fn probe_without_limit_returns_no_stall_log() {
    let probe = WakeProbe::start(None);
    std::thread::sleep(Duration::from_millis(30));
    let (d, stalls) = probe.finish();
    assert!(d.is_some());
    assert_eq!(stalls, None);
}

#[test]
fn probe_with_zero_limit_counts_every_wake() {
    // 기준 0이면 모든 깨어남이 멈춤이다 — 스레드가 실제로 add를 부르는지 본다.
    let probe = WakeProbe::start(Some(0));
    std::thread::sleep(Duration::from_millis(100));
    let (d, stalls) = probe.finish();
    let (d, stalls) = (d.unwrap(), stalls.unwrap());
    assert_eq!(stalls.count, d.n);
    assert_eq!(stalls.max_us, d.max_us);
    // 지금 시각 근처의 초에 적혔다(2000-01-01 이후).
    assert!(stalls.by_second.keys().all(|&k| k > 946_684_800));
}

#[test]
fn huge_late_time_does_not_overflow() {
    let mut log = StallLog::default();
    log.add(2_500_000, u64::MAX);
    assert_eq!(
        log.by_second.keys().copied().collect::<Vec<_>>(),
        vec![0, 1, 2]
    );
    assert_eq!(log.max_us, u64::MAX);
}
