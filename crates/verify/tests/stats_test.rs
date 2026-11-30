use handicap_verify::stats::{nearest_rank, truth_stats};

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
