use std::time::{Duration, Instant};

use handicap_verify::record::{CaseLog, Ending, Record, Tags};
use handicap_verify::seconds::{
    base_second, off_zone, report_seconds, request_span, truth_seconds,
};
use serde_json::json;

const ALL: std::ops::RangeInclusive<i64> = i64::MIN..=i64::MAX;

fn rec(base: Instant, read_us: u64, sent_us: Option<u64>, status: u16) -> Record {
    let t_read = base + Duration::from_micros(read_us % 10_000_000);
    let t_head = t_read + Duration::from_micros(10_000);
    Record {
        seq: 0,
        first_on_conn: false,
        t_read,
        wall_read_us: read_us,
        wall_sent_us: sent_us,
        wall_after_us: sent_us.map(|s| s + 100),
        t_head: sent_us.map(|_| t_head),
        t_last: sent_us.map(|_| t_head),
        status,
        body_bytes: 0,
        ending: if sent_us.is_some() {
            Ending::Responded
        } else {
            Ending::ClosedBeforeResponse
        },
        tags: Tags::default(),
        mark: 0,
    }
}

const T0: u64 = 1_700_000_000_000_000;

fn is_err(r: &Record) -> bool {
    r.status >= 400
}

fn any(_: &Record) -> bool {
    true
}

#[test]
fn base_second_is_earliest_read() {
    let now = Instant::now();
    let log = CaseLog {
        records: vec![
            rec(now, T0 + 5_300_000, Some(T0 + 5_310_000), 200),
            rec(now, T0 + 2_999_999, Some(T0 + 3_100_000), 200),
            rec(now, T0 + 4_000_000, Some(T0 + 4_010_000), 200),
        ],
        overflowed: false,
    };
    assert_eq!(base_second(&log), Some(1_700_000_002));
    assert_eq!(base_second(&CaseLog::default()), None);
}

#[test]
fn truth_seconds_buckets_by_sent_time() {
    let now = Instant::now();
    let a = rec(now, T0, Some(T0 + 999_999), 200);
    let b = rec(now, T0, Some(T0 + 1_000_000), 500);
    let refs = vec![&a, &b];
    let m = truth_seconds(&refs, &is_err, &any);
    assert_eq!(m.len(), 2);
    let s0 = &m[&1_700_000_000];
    let s1 = &m[&1_700_000_001];
    assert_eq!((s0.count, s0.errors), (1, 0));
    assert_eq!((s1.count, s1.errors), (1, 1));
    assert_eq!(s0.status.get(&200), Some(&1));
    assert_eq!(s1.status.get(&500), Some(&1));
    assert_eq!(s0.samples, vec![10_000]);
}

#[test]
fn unanswered_record_has_no_second() {
    let now = Instant::now();
    let a = rec(now, T0, Some(T0 + 10_000), 200);
    let b = rec(now, T0, None, 0);
    let refs = vec![&a, &b];
    let m = truth_seconds(&refs, &is_err, &any);
    assert_eq!(m.len(), 1);
    assert_eq!(m[&1_700_000_000].count, 1);
}

#[test]
fn truth_seconds_sample_and_new_conn() {
    let now = Instant::now();
    let mut a = rec(now, T0, Some(T0 + 10_000), 200);
    a.first_on_conn = true;
    let b = rec(now, T0, Some(T0 + 20_000), 500);
    let refs = vec![&a, &b];
    let m = truth_seconds(&refs, &is_err, &|r: &Record| r.status < 400);
    let s = &m[&1_700_000_000];
    assert_eq!(s.count, 2);
    assert_eq!(s.samples, vec![10_000]);
    assert_eq!(s.new_conn, 1);
}

#[test]
fn report_seconds_sums_rows() {
    let r = json!({"windows": [
        {"ts_second": 10, "count": 60, "error_count": 3, "status_counts": {"200": 57, "500": 3},
         "n": 57, "mean_us": 100, "p50_ms": 1, "p95_ms": 2, "p99_ms": 3},
        {"ts_second": 10, "count": 40, "error_count": 1, "status_counts": {"200": 39, "500": 1},
         "n": 39, "mean_us": 200, "p50_ms": 1, "p95_ms": 2, "p99_ms": 3},
        {"ts_second": 11, "count": 5, "error_count": 0, "status_counts": {"200": 5},
         "n": 5, "mean_us": 300, "p50_ms": 4, "p95_ms": 5, "p99_ms": 6},
    ]});
    let (m, _) = report_seconds(&r, &ALL).expect("windows");
    let s10 = &m[&10];
    assert_eq!(s10.rows, 2);
    assert_eq!((s10.count, s10.errors, s10.n), (100.0, 4.0, 96.0));
    assert_eq!(s10.status.get(&200), Some(&96.0));
    assert_eq!(s10.status.get(&500), Some(&4.0));
    assert_eq!(s10.mean_us, None);
    assert_eq!((s10.p50_ms, s10.p95_ms, s10.p99_ms), (None, None, None));
    let s11 = &m[&11];
    assert_eq!(s11.rows, 1);
    assert_eq!(s11.mean_us, Some(300.0));
    assert_eq!(s11.p95_ms, Some(5.0));
}

#[test]
fn report_seconds_missing_keys() {
    let r = json!({"windows": [
        {"ts_second": 10, "count": 7, "error_count": 0, "status_counts": {"200": 7},
         "n": 0, "p50_ms": 0, "p95_ms": 0, "p99_ms": 0},
    ]});
    let (m, _) = report_seconds(&r, &ALL).expect("windows");
    assert_eq!(m[&10].mean_us, None);
    assert_eq!(m[&10].p50_ms, Some(0.0));
    assert_eq!(m[&10].n, 0.0);

    let r = json!({"windows": [{"ts_second": 10}]});
    let (m, _) = report_seconds(&r, &ALL).expect("windows");
    assert!(m[&10].count.is_nan() && m[&10].errors.is_nan() && m[&10].n.is_nan());
}

#[test]
fn report_seconds_without_windows() {
    assert!(report_seconds(&json!({}), &ALL).is_none());
    assert!(report_seconds(&json!({"windows": 3}), &ALL).is_none());
}

#[test]
fn off_zone_counts() {
    let now = Instant::now();
    let at = |pos_us: u64| rec(now, T0, Some(T0 + 4_000_000 + pos_us), 200);
    let early = at(99_000);
    let late = at(900_000);
    let mut crossed = at(500_000);
    crossed.wall_after_us = Some(T0 + 5_000_000 + 1);
    let refs = vec![&early, &late, &crossed];
    assert_eq!(off_zone(&refs, 100), 3);

    let low = at(100_000);
    let high = at(899_999);
    let unanswered = rec(now, T0, None, 0);
    let refs = vec![&low, &high, &unanswered];
    assert_eq!(off_zone(&refs, 100), 0);
}

#[test]
fn off_zone_cut_off_body_is_judged_on_send_position() {
    let now = Instant::now();
    let mut cut = rec(now, T0, Some(T0 + 500_000), 200);
    cut.wall_after_us = None;
    cut.ending = Ending::ClosedDuringBody;
    assert_eq!(off_zone(&[&cut], 100), 0);
    cut.wall_sent_us = Some(T0 + 950_000);
    assert_eq!(off_zone(&[&cut], 100), 1);
}

/// spec T4. 범위 밖 줄은 맵에 넣지 않고 줄 수만 센다.
#[test]
fn report_seconds_filters_while_reading() {
    let mut windows = vec![
        json!({"ts_second": 100, "count": 1, "error_count": 0, "status_counts": {"200": 1}, "n": 1}),
        json!({"ts_second": 110, "count": 2, "error_count": 0, "status_counts": {"200": 2}, "n": 2}),
        // 양 끝 값은 안, 하나 밖은 밖.
        json!({"ts_second": 99, "count": 1}),
        json!({"ts_second": 111, "count": 1}),
        // 같은 범위 밖 초 두 줄 → 줄 수로 2.
        json!({"ts_second": 5, "count": 1}),
        json!({"ts_second": 5, "count": 1}),
        json!({"ts_second": i64::MIN, "count": 1}),
        json!({"ts_second": i64::MAX, "count": 1}),
        // ts_second가 없는 줄은 세지 않는다.
        json!({"count": 1}),
    ];
    for k in 0..10_000i64 {
        windows.push(json!({"ts_second": 1_000_000 + k, "count": 1}));
    }
    let r = json!({ "windows": windows });
    let (m, stray) = report_seconds(&r, &(100..=110)).expect("windows");
    assert_eq!(m.keys().copied().collect::<Vec<_>>(), vec![100, 110]);
    assert_eq!(stray, 10_006);
    assert_eq!(m[&110].count, 2.0);

    // windows는 있지만 모두 범위 밖: Some(빈 맵, 줄 수). windows가 없으면 None. (Review Focus 5)
    let (m, stray) = report_seconds(&r, &(0..=1)).expect("windows");
    assert!(m.is_empty());
    assert_eq!(stray, 10_008);
    assert!(report_seconds(&json!({}), &(0..=1)).is_none());
}

#[test]
fn report_seconds_reads_capped() {
    let r = json!({ "windows": [
        {"ts_second": 100, "count": 1, "capped": false},
        {"ts_second": 100, "count": 1, "capped": true},
        {"ts_second": 101, "count": 1},
        {"ts_second": 102, "count": 1, "capped": false},
    ]});
    let (m, _) = report_seconds(&r, &ALL).expect("windows");
    assert!(m[&100].capped);
    assert!(!m[&101].capped);
    assert!(!m[&102].capped);
}

fn log_of(records: Vec<Record>) -> CaseLog {
    CaseLog {
        records,
        overflowed: false,
    }
}

#[test]
fn request_span_is_first_read_to_last_sent() {
    let b = Instant::now();
    let log = log_of(vec![
        rec(b, 101_500_000, Some(101_600_000), 200),
        rec(b, 100_200_000, Some(100_300_000), 200),
        rec(b, 103_900_000, None, 0),
    ]);
    // 기준 초 = 가장 이른 읽은 시각의 초(100), 끝 = 가장 늦은 내보낸 시각의 초(101).
    // 읽기만 하고 내보내지 못한 103초는 끝을 늘리지 않는다.
    assert_eq!(request_span(&log), Some((100, 101)));
}

#[test]
fn request_span_without_any_sent_record_ends_at_base() {
    let b = Instant::now();
    let log = log_of(vec![rec(b, 100_200_000, None, 0)]);
    assert_eq!(request_span(&log), Some((100, 100)));
}

#[test]
fn request_span_of_empty_log_is_none() {
    assert_eq!(request_span(&CaseLog::default()), None);
}
