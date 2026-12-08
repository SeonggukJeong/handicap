//! 비교 내보내기의 지표 값·변화율 계산(`exports_compare`). 기대값은 손으로 계산한 값이다.

use handicap_verify::exports_compare::{
    CAP_US, Change, Dir, STEP_METRICS, SUMMARY_METRICS, Val, change, csv_change_text,
    csv_value_text, step_val, summary_val,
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
