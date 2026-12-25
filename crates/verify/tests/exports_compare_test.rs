//! 비교 내보내기의 지표 값·변화율 계산(`exports_compare`). 기대값은 손으로 계산한 값이다.

use handicap_verify::compare::{Item, Verdict};
use handicap_verify::exports::{Compared, parse_csv};
use handicap_verify::exports_compare::{
    BRANCH_LABEL, CAP_US, Change, CompareFile, Dir, MAX_STEP_ID_BYTES, STEP_METRICS,
    SUMMARY_METRICS, Seen, Val, branch_item, change, compare_compare_csv, compare_export_items,
    csv_change_text, csv_value_text, mask_ids, step_val, summary_val,
};
use serde_json::{Value, json};

fn report(count: u64, errors: u64, stats: Option<Value>, steps: Value) -> Value {
    let mut summary = json!({ "count": count, "errors": errors, "rps": 12.5 });
    if let Some(s) = stats {
        summary["stats"] = s;
    }
    json!({
        "sample": { "default": "passed" },
        "summary": summary,
        "steps": steps,
    })
}

fn stats_of(key: &str, us: u64) -> Value {
    json!({ key: us })
}

fn num(v: f64) -> Val {
    Val::Num {
        v,
        us: None,
        cut: false,
    }
}

fn p95(us: u64) -> Value {
    report(10, 0, Some(stats_of("p95_us", us)), json!([]))
}

fn max_report(us: u64) -> Value {
    report(10, 0, Some(stats_of("max_us", us)), json!([]))
}

fn pct_of(base: &Value, val: &Value, metric: &str) -> Change {
    change(summary_val(base, metric), summary_val(val, metric), true)
}

fn text_of(c: Change) -> String {
    csv_change_text(c).unwrap()
}

#[test]
fn pct_up() {
    let c = pct_of(&p95(100_000), &p95(150_000), "p95_ms");
    assert_eq!(c, Change::Pct(0.5));
    assert_eq!(text_of(c), "0.500000");
}

#[test]
fn pct_down() {
    let c = pct_of(&p95(150_000), &p95(100_000), "p95_ms");
    assert_eq!(text_of(c), "-0.333333");
}

#[test]
fn pct_same() {
    let c = pct_of(&p95(100_000), &p95(100_000), "p95_ms");
    assert_eq!(text_of(c), "0.000000");
}

#[test]
fn pct_tiny_negative() {
    let c = change(num(10_000_000.0), num(9_999_999.0), true);
    assert_eq!(text_of(c), "-0.000000");
}

#[test]
fn pct_tiny_positive() {
    let c = change(num(10_000.0), num(10_001.0), true);
    assert_eq!(text_of(c), "0.000100");
}

#[test]
fn no_base_grew() {
    let base = report(10, 0, None, json!([]));
    let val = report(10, 3, None, json!([]));
    let c = pct_of(&base, &val, "error_rate");
    assert_eq!(c, Change::NoBase { grew: true });
    assert_eq!(text_of(c), "");
}

#[test]
fn no_base_flat() {
    let base = report(10, 0, None, json!([]));
    let val = report(10, 0, None, json!([]));
    let c = pct_of(&base, &val, "error_rate");
    assert_eq!(c, Change::NoBase { grew: false });
    assert_eq!(text_of(c), "");
}

#[test]
fn capped_up() {
    let c = pct_of(&max_report(50_000), &max_report(CAP_US), "max_ms");
    assert_eq!(c, Change::Capped(Dir::Up));
    assert_eq!(text_of(c), "capped");
}

#[test]
fn capped_down() {
    let c = pct_of(&max_report(CAP_US), &max_report(50_000), "max_ms");
    assert_eq!(c, Change::Capped(Dir::Down));
}

#[test]
fn capped_both() {
    let c = pct_of(&max_report(CAP_US), &max_report(CAP_US), "max_ms");
    assert_eq!(c, Change::Capped(Dir::Flat));
}

#[test]
fn mean_cut_by_flag() {
    let base = report(
        10,
        0,
        Some(json!({ "mean_us": 20_000, "capped": false })),
        json!([]),
    );
    let val = report(
        10,
        0,
        Some(json!({ "mean_us": 30_000, "capped": true })),
        json!([]),
    );
    let c = pct_of(&base, &val, "mean_ms");
    assert_eq!(c, Change::Capped(Dir::Up));
}

#[test]
fn setup_rows_ignore_cut() {
    let base = Val::Num {
        v: 1.0,
        us: None,
        cut: true,
    };
    let c = change(base, num(2.0), false);
    assert_eq!(c, Change::Pct(1.0));
}

#[test]
fn missing_when_no_passed() {
    let r = report(5, 5, Some(stats_of("p95_us", 1000)), json!([]));
    let v = summary_val(&r, "p95_ms");
    assert_eq!(v, Val::Missing);
    assert_eq!(csv_value_text(v), Some(String::new()));
}

#[test]
fn missing_step_absent() {
    let r = report(10, 0, None, json!([]));
    assert_eq!(step_val(&r, "S1", "p95_ms"), Val::Missing);
}

#[test]
fn old_report_without_sample() {
    let mut r = report(5, 5, Some(stats_of("p95_us", 1000)), json!([]));
    r.as_object_mut().unwrap().remove("sample");
    let v = summary_val(&r, "p95_ms");
    assert!(matches!(v, Val::Num { .. }), "{v:?}");
}

#[test]
fn unreadable_counts_are_not_skipped_under_passed_sample() {
    let step = json!({
        "step_id": "S1", "count": "5", "error_count": "5",
        "stats": { "p95_us": 1000 },
    });
    let mut r = report(10, 0, Some(stats_of("p95_us", 1000)), json!([step]));
    assert_eq!(step_val(&r, "S1", "p95_ms"), Val::Unreadable);
    r["summary"]["count"] = json!("5");
    r["summary"]["errors"] = json!("5");
    assert_eq!(summary_val(&r, "p95_ms"), Val::Unreadable);
    // 표본 인자가 없는 옛 리포트는 건수를 보지 않는다.
    r.as_object_mut().unwrap().remove("sample");
    assert!(matches!(summary_val(&r, "p95_ms"), Val::Num { .. }));
    assert!(matches!(step_val(&r, "S1", "p95_ms"), Val::Num { .. }));
}

#[test]
fn value_texts() {
    let r = report(3, 1, Some(stats_of("p95_us", 1_234_567)), json!([]));
    assert_eq!(
        csv_value_text(summary_val(&r, "p95_ms")),
        Some("1234.567".to_string())
    );
    assert_eq!(
        csv_value_text(summary_val(&r, "rps")),
        Some("12.5".to_string())
    );
    assert_eq!(
        csv_value_text(summary_val(&r, "error_rate")),
        Some("0.3333333333333333".to_string())
    );
}

#[test]
fn unreadable_inputs() {
    let bad_stat = report(10, 0, Some(json!({ "p95_us": "abc" })), json!([]));
    assert_eq!(summary_val(&bad_stat, "p95_ms"), Val::Unreadable);
    assert_eq!(csv_value_text(Val::Unreadable), None);

    let bad_capped = report(
        10,
        0,
        Some(json!({ "mean_us": 1000, "capped": "yes" })),
        json!([]),
    );
    assert_eq!(summary_val(&bad_capped, "mean_ms"), Val::Unreadable);
    // 평균·표준편차 말고는 `capped`를 읽지 않는다.
    let bad_capped_p95 = report(
        10,
        0,
        Some(json!({ "p95_us": 1000, "capped": "yes" })),
        json!([]),
    );
    assert!(matches!(
        summary_val(&bad_capped_p95, "p95_ms"),
        Val::Num { .. }
    ));

    let mut bad_rps = report(10, 0, None, json!([]));
    bad_rps["summary"]["rps"] = json!("fast");
    assert_eq!(summary_val(&bad_rps, "rps"), Val::Unreadable);

    let dup = report(
        10,
        0,
        None,
        json!([
            { "step_id": "S1", "count": 5, "error_count": 0, "stats": { "p95_us": 1000 } },
            { "step_id": "S1", "count": 5, "error_count": 0, "stats": { "p95_us": 2000 } },
        ]),
    );
    let v = step_val(&dup, "S1", "p95_ms");
    assert_eq!(v, Val::Unreadable);
    assert_eq!(csv_value_text(v), None);
    assert_eq!(csv_change_text(Change::Unreadable), None);
}

#[test]
fn metric_orders() {
    assert_eq!(
        SUMMARY_METRICS,
        [
            "p50_ms",
            "p90_ms",
            "p95_ms",
            "p99_ms",
            "mean_ms",
            "min_ms",
            "max_ms",
            "stdev_ms",
            "rps",
            "error_rate",
        ]
    );
    assert_eq!(
        STEP_METRICS,
        [
            "p95_ms", "mean_ms", "min_ms", "max_ms", "stdev_ms", "p90_ms"
        ]
    );
}

// ---- compare.csv 맞대기 ----

const ID1: &str = "RUNID-ONE";
const ID2: &str = "RUNID-TWO";
const ID3: &str = "RUNID-THREE";

fn ids(n: usize) -> Vec<String> {
    [ID1, ID2, ID3][..n].iter().map(|s| s.to_string()).collect()
}

fn sum_stats(v: [u64; 8]) -> Value {
    json!({
        "min_us": v[0], "mean_us": v[1], "p50_us": v[2], "p90_us": v[3],
        "p95_us": v[4], "p99_us": v[5], "max_us": v[6], "stdev_us": v[7],
    })
}

/// 순서: p95, mean, min, max, stdev, p90.
fn step_json(id: &str, count: u64, errors: u64, v: [u64; 6]) -> Value {
    json!({
        "step_id": id, "count": count, "error_count": errors,
        "stats": {
            "p95_us": v[0], "mean_us": v[1], "min_us": v[2],
            "max_us": v[3], "stdev_us": v[4], "p90_us": v[5],
        },
    })
}

fn run_json(count: u64, errors: u64, rps: f64, stats: Value, steps: Vec<Value>) -> Value {
    json!({
        "sample": { "default": "passed" },
        "latency_basis": { "selected": "body" },
        "summary": { "count": count, "errors": errors, "rps": rps, "stats": stats },
        "steps": steps,
        "insights": [],
    })
}

fn fixture_reports(n: usize) -> Vec<Value> {
    let r1 = run_json(
        10,
        0,
        10.5,
        sum_stats([10000, 50000, 50000, 80000, 100000, 120000, 130000, 20000]),
        vec![
            step_json("a", 5, 0, [90000, 40000, 10000, 100000, 20000, 80000]),
            step_json("b", 5, 0, [110000, 60000, 20000, 120000, 30000, 100000]),
        ],
    );
    let r2 = run_json(
        10,
        3,
        21.0,
        sum_stats([20000, 100000, 100000, 160000, 150000, 240000, 260000, 40000]),
        vec![
            step_json("a", 5, 1, [180000, 80000, 20000, 200000, 40000, 160000]),
            step_json("b", 5, 2, [165000, 120000, 40000, 240000, 60000, 200000]),
        ],
    );
    let r3 = run_json(
        4,
        4,
        31.5,
        sum_stats([1000, 2000, 2000, 3000, 4000, 5000, 6000, 700]),
        vec![step_json("a", 4, 4, [1000, 2000, 3000, 4000, 5000, 6000])],
    );
    [r1, r2, r3][..n].to_vec()
}

fn capped_reports() -> Vec<Value> {
    let mut r = fixture_reports(2);
    r[1]["summary"]["stats"]["max_us"] = json!(60_000_000);
    r
}

const FILE2: &str = "metric,RUNID-ONE (base),RUNID-TWO,delta_pct RUNID-TWO
p50_ms,50.000,100.000,1.000000
p90_ms,80.000,160.000,1.000000
p95_ms,100.000,150.000,0.500000
p99_ms,120.000,240.000,1.000000
mean_ms,50.000,100.000,1.000000
min_ms,10.000,20.000,1.000000
max_ms,130.000,260.000,1.000000
stdev_ms,20.000,40.000,1.000000
rps,10.5,21,1.000000
error_rate,0,0.3,
step:a:p95_ms,90.000,180.000,1.000000
step:a:mean_ms,40.000,80.000,1.000000
step:a:min_ms,10.000,20.000,1.000000
step:a:max_ms,100.000,200.000,1.000000
step:a:stdev_ms,20.000,40.000,1.000000
step:a:p90_ms,80.000,160.000,1.000000
step:b:p95_ms,110.000,165.000,0.500000
step:b:mean_ms,60.000,120.000,1.000000
step:b:min_ms,20.000,40.000,1.000000
step:b:max_ms,120.000,240.000,1.000000
step:b:stdev_ms,30.000,60.000,1.000000
step:b:p90_ms,100.000,200.000,1.000000
latency_basis,body,body,
";

const FILE3: &str =
    "metric,RUNID-ONE (base),RUNID-TWO,RUNID-THREE,delta_pct RUNID-TWO,delta_pct RUNID-THREE
p50_ms,50.000,100.000,,1.000000,
p90_ms,80.000,160.000,,1.000000,
p95_ms,100.000,150.000,,0.500000,
p99_ms,120.000,240.000,,1.000000,
mean_ms,50.000,100.000,,1.000000,
min_ms,10.000,20.000,,1.000000,
max_ms,130.000,260.000,,1.000000,
stdev_ms,20.000,40.000,,1.000000,
rps,10.5,21,31.5,1.000000,2.000000
error_rate,0,0.3,1,,
step:a:p95_ms,90.000,180.000,,1.000000,
step:a:mean_ms,40.000,80.000,,1.000000,
step:a:min_ms,10.000,20.000,,1.000000,
step:a:max_ms,100.000,200.000,,1.000000,
step:a:stdev_ms,20.000,40.000,,1.000000,
step:a:p90_ms,80.000,160.000,,1.000000,
step:b:p95_ms,110.000,165.000,,0.500000,
step:b:mean_ms,60.000,120.000,,1.000000,
step:b:min_ms,20.000,40.000,,1.000000,
step:b:max_ms,120.000,240.000,,1.000000,
step:b:stdev_ms,30.000,60.000,,1.000000,
step:b:p90_ms,100.000,200.000,,1.000000,
latency_basis,body,body,body,,
";

const FILE3_BASE1: &str =
    "metric,RUNID-ONE,RUNID-TWO (base),RUNID-THREE,delta_pct RUNID-ONE,delta_pct RUNID-THREE
p50_ms,50.000,100.000,,-0.500000,
p90_ms,80.000,160.000,,-0.500000,
p95_ms,100.000,150.000,,-0.333333,
p99_ms,120.000,240.000,,-0.500000,
mean_ms,50.000,100.000,,-0.500000,
min_ms,10.000,20.000,,-0.500000,
max_ms,130.000,260.000,,-0.500000,
stdev_ms,20.000,40.000,,-0.500000,
rps,10.5,21,31.5,-0.500000,0.500000
error_rate,0,0.3,1,-1.000000,2.333333
step:a:p95_ms,90.000,180.000,,-0.500000,
step:a:mean_ms,40.000,80.000,,-0.500000,
step:a:min_ms,10.000,20.000,,-0.500000,
step:a:max_ms,100.000,200.000,,-0.500000,
step:a:stdev_ms,20.000,40.000,,-0.500000,
step:a:p90_ms,80.000,160.000,,-0.500000,
step:b:p95_ms,110.000,165.000,,-0.333333,
step:b:mean_ms,60.000,120.000,,-0.500000,
step:b:min_ms,20.000,40.000,,-0.500000,
step:b:max_ms,120.000,240.000,,-0.500000,
step:b:stdev_ms,30.000,60.000,,-0.500000,
step:b:p90_ms,100.000,200.000,,-0.500000,
latency_basis,body,body,body,,
";

fn run_file(text: &str, reports: &[Value], base: usize, keep: bool) -> (Compared, Seen) {
    let rows = parse_csv(text.as_bytes()).unwrap();
    compare_compare_csv(&rows, reports, &ids(reports.len()), base, keep)
}

fn run2(text: &str) -> Compared {
    run_file(text, &fixture_reports(2), 0, false).0
}

fn run3(text: &str) -> Compared {
    run_file(text, &fixture_reports(3), 0, false).0
}

fn tag(base: usize, name: &str) -> String {
    format!("비교 CSV(기준 run {}) · {name}", base + 1)
}

fn bad_counts(c: &Compared) -> Vec<f64> {
    c.items.iter().map(|i| i.measured).collect()
}

fn all_match(c: &Compared) -> bool {
    c.items.iter().all(|i| i.verdict == Verdict::Match)
}

fn mismatched(c: &Compared) -> Vec<&str> {
    c.items
        .iter()
        .filter(|i| i.verdict == Verdict::Mismatch)
        .map(|i| i.label.as_str())
        .collect()
}

#[test]
fn matching_file_all_match() {
    let c = run2(FILE2);
    let labels: Vec<&str> = c.items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            tag(0, "요약 지표의 run별 값"),
            tag(0, "요약 지표의 변화율"),
            tag(0, "스텝 통계의 run별 값"),
            tag(0, "스텝 통계의 변화율"),
            tag(0, "기준 줄"),
        ]
    );
    assert!(all_match(&c), "{:?}", c.items);
    let cells: Vec<Option<u64>> = c.items.iter().map(|i| i.cells).collect();
    assert_eq!(cells, [Some(20), Some(10), Some(24), Some(12), Some(3)]);
}

#[test]
fn base_in_middle_matches() {
    let (c, _) = run_file(FILE3_BASE1, &fixture_reports(3), 1, false);
    assert!(all_match(&c), "{:?}", c.items);
    assert_eq!(c.items.len(), 5);
    assert!(
        c.items
            .iter()
            .all(|i| i.label.starts_with("비교 CSV(기준 run 2) · "))
    );
}

#[test]
fn value_off_by_one_us() {
    let f = FILE2.replace("\np95_ms,100.000,150.000,", "\np95_ms,100.000,150.001,");
    let c = run2(&f);
    assert_eq!(mismatched(&c), [tag(0, "요약 지표의 run별 값")]);
    assert_eq!(bad_counts(&c)[0], 1.0);
}

#[test]
fn delta_last_digit() {
    let f = FILE2.replace(
        "p95_ms,100.000,150.000,0.500000",
        "p95_ms,100.000,150.000,0.500001",
    );
    assert_eq!(mismatched(&run2(&f)), [tag(0, "요약 지표의 변화율")]);
}

#[test]
fn delta_sign_flipped() {
    let f = FILE2.replace(
        "p95_ms,100.000,150.000,0.500000",
        "p95_ms,100.000,150.000,-0.500000",
    );
    assert_eq!(mismatched(&run2(&f)), [tag(0, "요약 지표의 변화율")]);
}

#[test]
fn delta_from_wrong_base_is_mismatch() {
    let f = FILE3.replace(
        "rps,10.5,21,31.5,1.000000,2.000000",
        "rps,10.5,21,31.5,1.000000,0.500000",
    );
    assert_eq!(mismatched(&run3(&f)), [tag(0, "요약 지표의 변화율")]);
}

#[test]
fn capped_expected_but_number() {
    let line = "max_ms,130.000,260.000,1.000000";
    let capped_file = FILE2.replace(line, "max_ms,130.000,60000.000,capped");
    let (c, seen) = run_file(&capped_file, &capped_reports(), 0, false);
    assert!(all_match(&c), "{:?}", c.items);
    assert!(seen.capped);
    let wrong = FILE2.replace(line, "max_ms,130.000,60000.000,0.100000");
    let (c, seen) = run_file(&wrong, &capped_reports(), 0, false);
    assert_eq!(mismatched(&c), [tag(0, "요약 지표의 변화율")]);
    assert!(!seen.capped);
}

#[test]
fn blank_expected_but_value() {
    let f = FILE3.replace(
        "p50_ms,50.000,100.000,,1.000000,",
        "p50_ms,50.000,100.000,,1.000000,0.000000",
    );
    assert_eq!(mismatched(&run3(&f)), [tag(0, "요약 지표의 변화율")]);
}

#[test]
fn one_sided_step_has_value() {
    let f = FILE3.replace(
        "step:b:p95_ms,110.000,165.000,,",
        "step:b:p95_ms,110.000,165.000,1.000,",
    );
    assert_eq!(mismatched(&run3(&f)), [tag(0, "스텝 통계의 run별 값")]);
}

#[test]
fn step_row_missing() {
    let c = run2(&FILE2.replace("step:a:min_ms,10.000,20.000,1.000000\n", ""));
    assert_eq!(
        mismatched(&c),
        [tag(0, "스텝 통계의 run별 값"), tag(0, "스텝 통계의 변화율")]
    );
    assert_eq!(bad_counts(&c), [0.0, 0.0, 2.0, 1.0, 0.0]);
}

#[test]
fn step_row_extra() {
    let c = run2(&format!("{FILE2}step:zz:p95_ms,1.000,2.000,1.000000\n"));
    assert_eq!(mismatched(&c), [tag(0, "스텝 통계의 run별 값")]);
    assert_eq!(bad_counts(&c), [0.0, 0.0, 1.0, 0.0, 0.0]);
}

#[test]
fn base_mark_on_wrong_run() {
    let f = FILE2.replace(
        "metric,RUNID-ONE (base),RUNID-TWO,delta_pct RUNID-TWO",
        "metric,RUNID-ONE,RUNID-TWO (base),delta_pct RUNID-TWO",
    );
    let c = run2(&f);
    assert_eq!(bad_counts(&c), [22.0, 0.0, 24.0, 0.0, 2.0]);
    for i in &c.items {
        for d in &i.details {
            assert!(!d.contains(ID1) && !d.contains(ID2), "{d}");
        }
    }
}

#[test]
fn notes_and_checks_have_no_run_id() {
    let f = FILE2
        .replace(
            "metric,RUNID-ONE (base),RUNID-TWO,delta_pct RUNID-TWO",
            "metric,RUNID-ONE (base),RUNID-TWO,delta_pct RUNID-TWO,RUNID-ONE",
        )
        .replace("p95_ms,100.000,150.000,", "p95_ms,100.000,151.000,");
    let (c, _) = run_file(&f, &fixture_reports(2), 0, true);
    assert!(!c.checks.is_empty());
    let mut saw_run2 = false;
    for i in &c.items {
        for d in i.details.iter().chain(i.note.iter()) {
            assert!(!d.contains(ID1) && !d.contains(ID2), "{d}");
            saw_run2 |= d.contains("run 2");
        }
    }
    assert!(saw_run2);
    for k in &c.checks {
        for s in [&k.row, &k.column] {
            assert!(!s.contains(ID1) && !s.contains(ID2), "{s}");
        }
    }
    assert!(c.checks.iter().any(|k| k.column.contains("run 2")));
}

#[test]
fn delta_header_for_base_is_extra() {
    let f = FILE2.replace(
        "delta_pct RUNID-TWO\np50",
        "delta_pct RUNID-TWO,delta_pct RUNID-ONE\np50",
    );
    let c = run2(&f);
    assert_eq!(mismatched(&c), [tag(0, "요약 지표의 run별 값")]);
    assert_eq!(bad_counts(&c)[0], 1.0);
}

#[test]
fn duplicate_header() {
    let f = FILE2.replace(
        "delta_pct RUNID-TWO\np50",
        "delta_pct RUNID-TWO,RUNID-TWO\np50",
    );
    let c = run2(&f);
    assert_eq!(mismatched(&c), [tag(0, "요약 지표의 run별 값")]);
}

fn item_named<'a>(c: &'a Compared, name: &str) -> &'a Item {
    let label = tag(0, name);
    c.items.iter().find(|i| i.label == label).unwrap()
}

#[test]
fn report_without_summary() {
    let mut reports = fixture_reports(2);
    reports[1].as_object_mut().unwrap().remove("summary");
    let (c, _) = run_file(FILE2, &reports, 0, false);
    assert_eq!(c.items.len(), 5);
    for name in ["요약 지표의 run별 값", "요약 지표의 변화율"] {
        let i = item_named(&c, name);
        assert_eq!(i.verdict, Verdict::Mismatch);
        assert!(i.measured.is_nan());
        assert_eq!(i.cells, Some(0));
        assert_eq!(i.note.as_deref(), Some("리포트에 summary가 없음"));
    }
    for name in ["스텝 통계의 run별 값", "스텝 통계의 변화율", "기준 줄"] {
        assert_eq!(item_named(&c, name).verdict, Verdict::Match, "{name}");
    }
}

#[test]
fn report_steps_not_array() {
    let mut reports = fixture_reports(2);
    reports[1]["steps"] = json!("none");
    let (c, _) = run_file(FILE2, &reports, 0, false);
    assert_eq!(c.items.len(), 5);
    for name in ["스텝 통계의 run별 값", "스텝 통계의 변화율"] {
        let i = item_named(&c, name);
        assert_eq!(i.verdict, Verdict::Mismatch);
        assert!(i.measured.is_nan());
        assert_eq!(i.cells, Some(0));
        assert_eq!(i.note.as_deref(), Some("리포트에 steps가 없음"));
    }
    for name in ["요약 지표의 run별 값", "요약 지표의 변화율", "기준 줄"] {
        assert_eq!(item_named(&c, name).verdict, Verdict::Match, "{name}");
    }
}

#[test]
fn step_without_text_id_kills_step_bundles() {
    let mut reports = fixture_reports(2);
    reports[1]["steps"][0]["step_id"] = Value::Null;
    let (c, _) = run_file(FILE2, &reports, 0, false);
    assert_eq!(c.items.len(), 5);
    for name in ["스텝 통계의 run별 값", "스텝 통계의 변화율"] {
        let i = item_named(&c, name);
        assert_eq!(i.verdict, Verdict::Mismatch);
        assert!(i.measured.is_nan());
        assert_eq!(i.cells, Some(0));
        assert_eq!(i.note.as_deref(), Some("리포트의 스텝 줄에 step_id가 없음"));
    }
    for name in ["요약 지표의 run별 값", "요약 지표의 변화율", "기준 줄"] {
        assert_eq!(item_named(&c, name).verdict, Verdict::Match, "{name}");
    }
}

#[test]
fn long_step_id_is_one_line() {
    let long = "x".repeat(MAX_STEP_ID_BYTES + 1);
    let mut reports = fixture_reports(2);
    reports[0]["steps"][0]["step_id"] = json!(long);
    let (c, _) = run_file(FILE2, &reports, 0, false);
    assert_eq!(c.items.len(), 5);
    for name in ["스텝 통계의 run별 값", "스텝 통계의 변화율"] {
        let i = item_named(&c, name);
        assert_eq!(i.verdict, Verdict::Mismatch);
        assert!(i.measured.is_nan());
        assert_eq!(i.cells, Some(0));
        assert_eq!(i.note.as_deref(), Some("리포트의 스텝 id가 너무 김"));
    }
    for name in ["요약 지표의 run별 값", "요약 지표의 변화율", "기준 줄"] {
        assert_eq!(item_named(&c, name).verdict, Verdict::Match, "{name}");
    }

    let fit = "x".repeat(MAX_STEP_ID_BYTES);
    let mut reports = fixture_reports(2);
    for r in &mut reports {
        r["steps"][0]["step_id"] = json!(fit);
    }
    let file = FILE2.replace("step:a:", &format!("step:{fit}:"));
    let (c, _) = run_file(&file, &reports, 0, false);
    assert!(all_match(&c));
}

#[test]
fn duplicate_step_row_counts_in_step_bundle() {
    let file = FILE2.replace(
        "step:a:p95_ms,90.000,180.000,1.000000\n",
        "step:a:p95_ms,90.000,180.000,1.000000\nstep:a:p95_ms,90.000,180.000,1.000000\n",
    );
    let c = run2(&file);
    let values = item_named(&c, "스텝 통계의 run별 값");
    assert_eq!(values.verdict, Verdict::Mismatch);
    assert_eq!(values.measured, 1.0);
    for name in ["요약 지표의 run별 값", "요약 지표의 변화율", "기준 줄"] {
        assert_eq!(item_named(&c, name).verdict, Verdict::Match, "{name}");
    }
}

#[test]
fn capped_flat_when_larger_side_is_uncut() {
    let cut = |v: f64, cut: bool| Val::Num {
        v,
        us: Some((v * 1000.0) as u64),
        cut,
    };
    assert_eq!(
        change(cut(70000.0, false), cut(60000.0, true), true),
        Change::Capped(Dir::Flat)
    );
    assert_eq!(
        change(cut(50.0, true), cut(60.0, false), true),
        Change::Capped(Dir::Flat)
    );
}

#[test]
fn raw_file_text_is_compared_not_masked_text() {
    let mut reports = fixture_reports(2);
    reports[0]["latency_basis"]["selected"] = json!("run 1");
    let f = FILE2.replace("latency_basis,body,body,", "latency_basis,RUNID-ONE,body,");
    let (c, _) = run_file(&f, &reports, 0, true);
    assert_eq!(mismatched(&c), [tag(0, "기준 줄")]);
    for i in &c.items {
        for d in &i.details {
            assert!(!d.contains(ID1) && !d.contains(ID2), "{d}");
        }
    }
    for k in &c.checks {
        for s in [&k.row, &k.column, &k.got, &k.want] {
            assert!(!s.contains(ID1) && !s.contains(ID2), "{s}");
        }
    }
}

#[test]
fn mask_ids_ignores_ascii_case() {
    let run_ids = ids(2);
    assert_eq!(
        mask_ids("é runid-one·RunId-Two ü", &run_ids),
        "é run 1·run 2 ü"
    );
    assert_eq!(mask_ids("가RUNID-ONE나", &run_ids), "가run 1나");
    assert_eq!(mask_ids("runid-on", &run_ids), "runid-on");
    let multi = vec!["ÉX-run".to_string()];
    assert_eq!(mask_ids("éx-RUN ÉX-RUN", &multi), "éx-RUN run 1");
}

#[test]
fn lower_case_id_in_file_is_masked_but_mismatch() {
    let reports = fixture_reports(2);
    let f = FILE2.replace(
        &format!("delta_pct {ID2}"),
        &format!("delta_pct {}", ID2.to_ascii_lowercase()),
    );
    assert_ne!(f, FILE2);
    let (c, _) = run_file(&f, &reports, 0, true);
    assert!(!all_match(&c));
    let mut saw = false;
    for i in &c.items {
        for d in &i.details {
            saw |= d.contains("run 2");
            let u = d.to_ascii_uppercase();
            assert!(!u.contains(ID1) && !u.contains(ID2), "{d}");
        }
    }
    for k in &c.checks {
        for s in [&k.row, &k.column, &k.got, &k.want] {
            let u = s.to_ascii_uppercase();
            assert!(!u.contains(ID1) && !u.contains(ID2), "{s}");
        }
    }
    assert!(saw);
}

#[test]
fn report_derived_text_is_masked_when_shown() {
    let mut reports = fixture_reports(2);
    for r in reports.iter_mut() {
        r["steps"][1]["step_id"] = json!("s-RUNID-TWO");
    }
    reports[1]["latency_basis"]["selected"] = json!("RUNID-TWO");
    let f = FILE2
        .replace("step:b:", "step:s-RUNID-TWO:")
        .replace("step:s-RUNID-TWO:min_ms,20.000,40.000,1.000000\n", "")
        .replace(
            "step:s-RUNID-TWO:p95_ms,110.000,165.000,",
            "step:s-RUNID-TWO:p95_ms,111.000,165.000,",
        );
    let (c, _) = run_file(&f, &reports, 0, true);
    assert!(!all_match(&c));
    assert!(!c.checks.is_empty());
    let mut saw_row = false;
    for i in &c.items {
        for d in &i.details {
            assert!(!d.contains(ID1) && !d.contains(ID2), "{d}");
        }
    }
    for k in &c.checks {
        saw_row |= k.row.contains("s-run 2");
        for s in [&k.row, &k.column, &k.got, &k.want] {
            assert!(!s.contains(ID1) && !s.contains(ID2), "{s}");
        }
    }
    assert!(saw_row);
}

#[test]
fn header_column_order_is_free() {
    let reports = fixture_reports(3);
    let rows = parse_csv(FILE3_BASE1.as_bytes()).unwrap();
    let (plain, _) = compare_compare_csv(&rows, &reports, &ids(3), 1, false);
    assert!(all_match(&plain), "{:?}", plain.items);
    let order = [4usize, 2, 5, 1, 3];
    let shuffled: Vec<Vec<String>> = rows
        .iter()
        .map(|row| {
            let mut out = vec![row[0].clone()];
            out.extend(order.iter().map(|&i| row[i].clone()));
            out
        })
        .collect();
    let (c, _) = compare_compare_csv(&shuffled, &reports, &ids(3), 1, false);
    assert!(all_match(&c), "{:?}", c.items);
    let cells = |c: &Compared| c.items.iter().map(|i| i.cells).collect::<Vec<_>>();
    assert_eq!(cells(&c), cells(&plain));
}

const INSIGHTS_OK: &str = "run_id,kind,severity,step_id,metric,value,pct,count,status_class,window_seconds,recommended,cause,recommended_workers,onset_second,achieved_per_sec,target_per_sec,runner_up_ms,error_kind,typical_in_flight,max_in_flight,drop_seconds,measured_seconds,attempted_per_sec,sent_ratio\n\nrun_id,latency_basis\nRUNID-ONE,body\nRUNID-TWO,body\n";

/// 비교 진단 CSV를 받지 못한 채 `compare_export_items`를 부르고 그 줄을 뺀다.
fn items_without_insights(
    files: &[CompareFile],
    reports: &[Value],
    run_ids: &[String],
    case_id: &str,
) -> Compared {
    let mut c = compare_export_items(
        files,
        &Err("HTTP 404".to_string()),
        reports,
        run_ids,
        case_id,
        false,
    );
    c.items.retain(|i| !i.label.starts_with("비교 진단 CSV"));
    c
}

fn export_of(body: &[u8]) -> Compared {
    let files = [CompareFile {
        base: 0,
        csv: Ok(body.to_vec()),
        xlsx: Err("HTTP 404".to_string()),
    }];
    items_without_insights(&files, &fixture_reports(2), &ids(2), "other")
}

fn xtag(base: usize, name: &str) -> String {
    format!("비교 XLSX(기준 run {}) · {name}", base + 1)
}

/// 「파일을 읽지 못함」 XLSX 줄 하나: 불일치, 값 NaN, 덧말 = 사유.
fn assert_unreadable_xlsx(i: &Item, base: usize, reason: &str) {
    assert_eq!(i.label, xtag(base, "파일을 읽지 못함"));
    assert_eq!(i.verdict, Verdict::Mismatch);
    assert!(i.measured.is_nan());
    assert_eq!(i.note.as_deref(), Some(reason));
}

#[test]
fn json_text_is_all_mismatch() {
    let c = export_of(br#"{"error":"x"}"#);
    assert_eq!(c.items.len(), 6);
    let csv: Vec<&Item> = c
        .items
        .iter()
        .filter(|i| i.label.starts_with("비교 CSV"))
        .collect();
    assert_eq!(csv.len(), 5);
    assert!(csv.iter().all(|i| i.verdict == Verdict::Mismatch));
    assert!(csv.iter().all(|i| !i.label.contains("파일을 읽지 못함")));
}

#[test]
fn empty_body_is_mismatch() {
    let c = export_of(b"");
    assert_eq!(c.items.len(), 6);
    assert!(c.items.iter().all(|i| i.verdict == Verdict::Mismatch));
    assert_unreadable_xlsx(&c.items[5], 0, "HTTP 404");
}

#[test]
fn unreadable_file_one_line() {
    let files = [
        CompareFile {
            base: 0,
            csv: Err("HTTP 404".to_string()),
            xlsx: Err("HTTP 404".to_string()),
        },
        CompareFile {
            base: 1,
            csv: Ok(FILE3_BASE1.as_bytes().to_vec()),
            xlsx: Err("HTTP 404".to_string()),
        },
    ];
    let c = items_without_insights(&files, &fixture_reports(3), &ids(3), "other");
    assert_eq!(c.items.len(), 8);
    assert_eq!(c.items[0].label, tag(0, "파일을 읽지 못함"));
    assert_eq!(c.items[0].verdict, Verdict::Mismatch);
    assert!(c.items[0].measured.is_nan());
    assert_eq!(c.items[0].note.as_deref(), Some("HTTP 404"));
    assert_unreadable_xlsx(&c.items[1], 0, "HTTP 404");
    for i in &c.items[2..7] {
        assert_eq!(i.verdict, Verdict::Match, "{}", i.label);
        assert!(i.label.starts_with("비교 CSV(기준 run 2) · "));
    }
    assert_unreadable_xlsx(&c.items[7], 1, "HTTP 404");
}

#[test]
fn unreadable_xlsx_one_line() {
    let files = [CompareFile {
        base: 0,
        csv: Ok(FILE2.as_bytes().to_vec()),
        xlsx: Ok(b"{\"error\":\"x\"}".to_vec()),
    }];
    let c = items_without_insights(&files, &fixture_reports(2), &ids(2), "other");
    assert_eq!(c.items.len(), 6);
    for i in &c.items[..5] {
        assert_eq!(i.verdict, Verdict::Match, "{}", i.label);
        assert!(i.label.starts_with("비교 CSV(기준 run 1) · "));
    }
    assert_unreadable_xlsx(&c.items[5], 0, "XLSX를 열지 못함");
}

/// run 둘 픽스처(`fixture_reports(2)`, 기준 run 1)와 일치하는 비교 XLSX — 값은 손으로 옮겼다.
fn matching_xlsx() -> Vec<u8> {
    use rust_xlsxwriter::{Workbook, Worksheet};
    enum C<'a> {
        N(f64),
        T(&'a str),
        E,
    }
    fn put(ws: &mut Worksheet, rows: &[Vec<C<'_>>]) {
        for (r, row) in rows.iter().enumerate() {
            for (c, cell) in row.iter().enumerate() {
                let (r, c) = (r as u32, c as u16);
                match cell {
                    C::N(v) => {
                        ws.write_number(r, c, *v).unwrap();
                    }
                    C::T(s) => {
                        ws.write_string(r, c, *s).unwrap();
                    }
                    C::E => {}
                }
            }
        }
    }
    use C::{E, N, T};
    let up100 = "▲ +100.0%";
    let up50 = "▲ +50.0%";
    let summary = vec![
        vec![
            T("metric"),
            T("RUNID-ONE (base)"),
            T("RUNID-TWO"),
            T("Δ% RUNID-TWO"),
        ],
        vec![T("p50_ms"), N(50.0), N(100.0), T(up100)],
        vec![T("p90_ms"), N(80.0), N(160.0), T(up100)],
        vec![T("p95_ms"), N(100.0), N(150.0), T(up50)],
        vec![T("p99_ms"), N(120.0), N(240.0), T(up100)],
        vec![T("mean_ms"), N(50.0), N(100.0), T(up100)],
        vec![T("min_ms"), N(10.0), N(20.0), T(up100)],
        vec![T("max_ms"), N(130.0), N(260.0), T(up100)],
        vec![T("stdev_ms"), N(20.0), N(40.0), T(up100)],
        vec![T("rps"), N(10.5), N(21.0), T(up100)],
        vec![T("error_rate"), N(0.0), N(0.3), T("▲ 신규")],
    ];
    let steps = vec![
        vec![
            T("step_id"),
            T("RUNID-ONE"),
            T("RUNID-TWO"),
            T("Δ% RUNID-TWO"),
        ],
        vec![T("a"), N(90.0), N(180.0), T(up100)],
        vec![T("b"), N(110.0), N(165.0), T(up50)],
    ];
    let a1 = [90.0, 40.0, 10.0, 100.0, 20.0, 80.0];
    let a2 = [180.0, 80.0, 20.0, 200.0, 40.0, 160.0];
    let b1 = [110.0, 60.0, 20.0, 120.0, 30.0, 100.0];
    let b2 = [165.0, 120.0, 40.0, 240.0, 60.0, 200.0];
    let mut stats = vec![vec![
        T("step_id"),
        T("metric"),
        T("RUNID-ONE (base)"),
        T("RUNID-TWO"),
        T("Δ% RUNID-TWO"),
    ]];
    for (step, one, two) in [("a", a1, a2), ("b", b1, b2)] {
        for (m, metric) in STEP_METRICS.iter().enumerate() {
            let d = if step == "b" && m == 0 { up50 } else { up100 };
            stats.push(vec![T(step), T(metric), N(one[m]), N(two[m]), T(d)]);
        }
    }
    let mut runs = vec![
        [
            "run_id",
            "label",
            "status",
            "started_at",
            "ended_at",
            "count",
            "latency_sample",
            "latency_basis",
        ]
        .iter()
        .map(|h| T(h))
        .collect::<Vec<_>>(),
    ];
    for id in [ID1, ID2] {
        runs.push(vec![
            T(id),
            E,
            T("completed"),
            N(1_700_000_000_000.0),
            N(1_700_000_005_000.0),
            N(10.0),
            T("passed"),
            T("body"),
        ]);
    }
    let mut wb = Workbook::new();
    for (name, rows) in [
        ("Summary", &summary),
        ("Steps", &steps),
        ("Step stats", &stats),
        ("Runs", &runs),
    ] {
        let ws = wb.add_worksheet();
        ws.set_name(name).unwrap();
        put(ws, rows);
    }
    wb.save_to_buffer().unwrap()
}

/// `fixture_reports(2)`에 `Runs` 시트가 읽는 `run` 블록을 더한다.
fn reports_with_run() -> Vec<Value> {
    let mut reports = fixture_reports(2);
    for r in &mut reports {
        r["run"] = json!({
            "status": "completed",
            "started_at": 1_700_000_000_000_u64,
            "ended_at": 1_700_000_005_000_u64,
        });
    }
    reports
}

#[test]
fn xlsx_rows_follow_csv_rows() {
    let files = [CompareFile {
        base: 0,
        csv: Ok(FILE2.as_bytes().to_vec()),
        xlsx: Ok(matching_xlsx()),
    }];
    let c = items_without_insights(&files, &reports_with_run(), &ids(2), "cmp_change");
    let labels: Vec<&str> = c.items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            tag(0, "요약 지표의 run별 값"),
            tag(0, "요약 지표의 변화율"),
            tag(0, "스텝 통계의 run별 값"),
            tag(0, "스텝 통계의 변화율"),
            tag(0, "기준 줄"),
            xtag(0, "시트 구성"),
            xtag(0, "요약 시트의 run별 값"),
            xtag(0, "요약 시트의 변화 글자"),
            xtag(0, "스텝 시트의 run별 값"),
            xtag(0, "스텝 시트의 변화 글자"),
            xtag(0, "스텝 통계 시트의 run별 값"),
            xtag(0, "스텝 통계 시트의 변화 글자"),
            xtag(0, "run 목록 시트"),
            BRANCH_LABEL.to_string(),
        ]
    );
    for i in &c.items[..13] {
        assert_eq!(
            i.verdict,
            Verdict::Match,
            "{} {:?} {:?}",
            i.label,
            i.note,
            i.details
        );
    }
    let branch = &c.items[13];
    assert!(
        !branch.details.iter().any(|d| d.contains("▲ 신규 칸")),
        "{:?}",
        branch.details
    );
}

#[test]
fn setup_and_basis_rows() {
    let mut reports = fixture_reports(3);
    reports[0]["setup"] = json!({ "ok": 8, "failed": 2 });
    reports[0]["basis"] = json!({ "selected": "steady" });
    reports[1]["setup"] = json!({ "ok": 4, "failed": 1 });
    let f = format!(
        "{FILE3}setup_ok,8,4,,-0.500000,\nsetup_failed,2,1,,-0.500000,\nbasis,steady,whole,whole,,\n"
    );
    let (c, seen) = run_file(&f, &reports, 0, false);
    assert_eq!(c.items.len(), 7);
    assert!(all_match(&c), "{:?}", c.items);
    assert_eq!(c.items[4].label, tag(0, "준비 줄의 run별 값"));
    assert_eq!(c.items[5].label, tag(0, "준비 줄의 변화율"));
    assert_eq!(c.items[6].label, tag(0, "기준 줄"));
    assert!(seen.mixed_basis && seen.no_setup_blank);
}

#[test]
fn seen_branches() {
    let (c, seen) = run_file(FILE3, &fixture_reports(3), 0, false);
    assert!(all_match(&c));
    assert!(seen.nonzero_pct && seen.missing_time && seen.zero_base_rate && seen.one_sided_step);
    assert!(!seen.capped && !seen.mixed_basis && !seen.no_setup_blank);
}

#[test]
fn seen_not_set_on_mismatch() {
    let f = FILE2.replace("error_rate,0,0.3,\n", "error_rate,0,0.3,1.000000\n");
    let (c, seen) = run_file(&f, &fixture_reports(2), 0, false);
    assert!(!all_match(&c));
    assert!(!seen.zero_base_rate);
}

#[test]
fn branch_item_counts_missing() {
    let item = branch_item("cmp_change", &Seen::default()).unwrap();
    assert_eq!(item.measured, 4.0);
    assert_eq!(item.verdict, Verdict::Mismatch);
    assert_eq!(item.details.len(), 4);
    assert_eq!(item.label, BRANCH_LABEL);
    let csv_only = Seen {
        nonzero_pct: true,
        missing_time: true,
        zero_base_rate: true,
        ..Seen::default()
    };
    let item = branch_item("cmp_change", &csv_only).unwrap();
    assert_eq!(item.measured, 1.0);
    assert_eq!(item.details, ["나오지 않음: ▲ 신규 칸"]);
    let all = Seen {
        new_text: true,
        ..csv_only
    };
    let item = branch_item("cmp_change", &all).unwrap();
    assert_eq!(item.measured, 0.0);
    assert_eq!(item.verdict, Verdict::Match);
    assert!(branch_item("fixed", &Seen::default()).is_none());
    for (id, n, name) in [
        ("cmp_change", 4, "▲ 신규 칸"),
        ("cmp_steps", 2, "동일 칸"),
        ("cmp_setup", 3, "Setup 시트"),
        ("cmp_over60", 3, "▲ — 칸"),
        ("cmp_over60", 3, "▼ — 칸"),
    ] {
        let item = branch_item(id, &Seen::default()).unwrap();
        assert_eq!(item.cells, Some(n), "{id}");
        assert!(
            item.details.contains(&format!("나오지 않음: {name}")),
            "{id}: {:?}",
            item.details
        );
    }
}

#[test]
fn checks_carry_base_tag() {
    let (c, _) = run_file(FILE3_BASE1, &fixture_reports(3), 1, true);
    assert!(!c.checks.is_empty());
    for k in &c.checks {
        assert_eq!(k.file, "비교 CSV(기준 run 2)");
        assert_eq!(k.basis, "");
    }
}

fn insights_files() -> [CompareFile; 1] {
    [CompareFile {
        base: 0,
        csv: Ok(FILE2.as_bytes().to_vec()),
        xlsx: Ok(matching_xlsx()),
    }]
}

#[test]
fn compare_insights_lines_before_branch_item() {
    let c = compare_export_items(
        &insights_files(),
        &Ok(INSIGHTS_OK.as_bytes().to_vec()),
        &reports_with_run(),
        &ids(2),
        "cmp_change",
        false,
    );
    let labels: Vec<&str> = c.items.iter().map(|i| i.label.as_str()).collect();
    let n = labels.len();
    assert_eq!(
        labels[n - 3..],
        [
            "비교 진단 CSV · 진단 줄",
            "비교 진단 CSV · 응답 시간 기준 줄",
            BRANCH_LABEL
        ]
    );
    assert_eq!(c.items[n - 3].verdict, Verdict::Match);
    assert_eq!(c.items[n - 2].verdict, Verdict::Match);
}

#[test]
fn compare_insights_unreadable() {
    let read = |insights: Result<Vec<u8>, String>| {
        compare_export_items(
            &insights_files(),
            &insights,
            &reports_with_run(),
            &ids(2),
            "cmp_change",
            false,
        )
    };
    for (insights, reason) in [
        (Err("HTTP 500".to_string()), "HTTP 500"),
        (Ok(vec![0xff, 0xfe, 0x41]), "CSV를 읽지 못함"),
    ] {
        let c = read(insights);
        let n = c.items.len();
        let item = &c.items[n - 2];
        assert_eq!(item.label, "비교 진단 CSV · 파일을 읽지 못함");
        assert_eq!(item.verdict, Verdict::Mismatch);
        assert!(item.measured.is_nan());
        assert_eq!(item.note.as_deref(), Some(reason));
        assert_eq!(c.items[n - 1].label, BRANCH_LABEL);
    }
}
