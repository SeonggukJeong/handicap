use handicap_verify::stats::{nearest_rank, stdev_us, truth_stats};

#[test]
fn stdev_hand_computed() {
    // 평균 5, 제곱 차이 합 32, ÷ 8 = 4, 제곱근 2
    assert_eq!(stdev_us(&[2, 4, 4, 4, 5, 5, 7, 9]), Some(2));
    // 평균 2.5, 제곱 차이 합 5, ÷ 4 = 1.25, 제곱근 1.118… → 1
    assert_eq!(stdev_us(&[1, 2, 3, 4]), Some(1));
    // 평균 20,000, 제곱 차이 합 2 × 10,000² ÷ 2 → 10,000
    assert_eq!(stdev_us(&[10_000, 30_000]), Some(10_000));
}

#[test]
fn stdev_one_sample() {
    assert_eq!(stdev_us(&[123_456]), Some(0));
}

#[test]
fn stdev_empty() {
    assert_eq!(stdev_us(&[]), None);
}

#[test]
fn stdev_large_values() {
    // 절반 0, 절반 60,000,000 → 평균 30,000,000, 표준편차 30,000,000
    let mut v = vec![0u64; 50_000];
    v.extend(std::iter::repeat_n(60_000_000u64, 50_000));
    assert_eq!(stdev_us(&v), Some(30_000_000));
}

#[test]
fn rank_single() {
    assert_eq!(nearest_rank(&[7], 500), 7);
    assert_eq!(nearest_rank(&[7], 990), 7);
}

#[test]
fn rank_ten() {
    let s: Vec<u64> = (1..=10).collect();
    assert_eq!(nearest_rank(&s, 500), 5); // ceil(5.0) = 5번째
    assert_eq!(nearest_rank(&s, 900), 9);
    assert_eq!(nearest_rank(&s, 950), 10); // ceil(9.5) = 10번째
    assert_eq!(nearest_rank(&s, 990), 10);
}

#[test]
fn rank_odd() {
    assert_eq!(nearest_rank(&[1, 2, 3], 500), 2); // ceil(1.5) = 2번째
}

#[test]
fn stats_unsorted_and_ties() {
    let t = truth_stats(vec![30, 10, 10, 20]).unwrap();
    assert_eq!(
        (t.n, t.min_us, t.max_us, t.mean_us, t.p50_us),
        (4, 10, 30, 18, 10)
    ); // 70/4 = 17.5 → 18
}

#[test]
fn stats_empty() {
    assert!(truth_stats(vec![]).is_none());
}
