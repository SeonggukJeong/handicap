use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use handicap_verify::cases::{
    CaseSpec, LatencyMode, STEP_ID, SteadyDef, Suite, over60_case, scenario_yaml, spread_case,
    steady_case, suite,
};
use handicap_verify::compare::{
    CaseOutcome, Item, NEAR_CAP_REASON, NO_OVER60_REASON, NO_TABLE_NOTE, OFF_ZONE_REASON,
    Reference, SECOND_P99_NOTE, SECTION_SECONDS, SECTION_STEADY, STDEV_NOT_JUDGED_NOTE, Source,
    Unit, Verdict, compare_any, compare_case, compare_with_seconds, compare_with_seconds_at,
    second_rows, steady_info, steady_key,
};
use handicap_verify::record::{CaseLog, Ending, Record, Tags};
use handicap_verify::server::Req;
use handicap_verify::stats::{stdev_us, truth_stats};
use handicap_verify::tolerance::{Stat, Tolerances};
use serde_json::{Value, json};

fn spec(id: &str) -> CaseSpec {
    suite(Suite::Full)
        .into_iter()
        .find(|s| s.id == id)
        .unwrap_or_else(|| panic!("시험 {id} 없음"))
}

fn tol() -> Tolerances {
    Tolerances::uniform(2_000, 5, 0.02)
}

fn req(seq: u64) -> Req<'static> {
    Req {
        step: "",
        seq,
        step_seq: seq,
        v: None,
        i: None,
        l: None,
    }
}

fn rec(base: Instant, i: u64, head_us: u64, status: u16) -> Record {
    let t_read = base + Duration::from_millis(i);
    let t_head = t_read + Duration::from_micros(head_us);
    Record {
        seq: i,
        first_on_conn: false,
        t_read,
        wall_read_us: 0,
        wall_sent_us: None,
        wall_after_us: None,
        t_head: Some(t_head),
        t_last: Some(t_head),
        status,
        body_bytes: 0,
        ending: Ending::Responded,
        tags: Tags::default(),
        mark: 0,
    }
}

fn log_of(n: u64, head_us: u64, status: u16) -> CaseLog {
    let base = Instant::now();
    CaseLog {
        records: (0..n).map(|i| rec(base, i, head_us, status)).collect(),
        overflowed: false,
    }
}

fn closed_before(base: Instant, i: u64) -> Record {
    Record {
        seq: i,
        first_on_conn: false,
        t_read: base + Duration::from_millis(i),
        wall_read_us: 0,
        wall_sent_us: None,
        wall_after_us: None,
        t_head: None,
        t_last: None,
        status: 0,
        body_bytes: 0,
        ending: Ending::ClosedBeforeResponse,
        tags: Tags::default(),
        mark: 0,
    }
}

fn stats_all(v: u64) -> Value {
    json!({
        "min_us": v, "mean_us": v, "p50_us": v, "p90_us": v, "p95_us": v,
        "p99_us": v, "max_us": v, "stdev_us": 0, "capped": false
    })
}

/// 스텝별 두 기준 통계 한쪽(`latency_basis.steps[].header|body`). 통계가 없으면 null.
fn basis_side(stats: Option<&Value>, count: u64) -> Value {
    match stats {
        Some(s) => {
            let mut b = s.clone();
            b["count"] = json!(count);
            b
        }
        None => Value::Null,
    }
}

/// 요약·스텝별 두 기준이 모두 `stats`인 리포트(헤더까지 = 본문까지 = 요약).
fn report(count: u64, errors: u64, dist: Value, stats: Option<Value>) -> Value {
    let mut summary = json!({
        "count": count, "errors": errors, "rps": 100.0, "duration_seconds": 30,
        "mean_ms": 0, "p50_ms": 0, "p95_ms": 0, "p99_ms": 0
    });
    let n = if stats.is_some() { count } else { 0 };
    let side = basis_side(stats.as_ref(), n);
    if let Some(s) = stats {
        summary["stats"] = s;
    }
    json!({
        "summary": summary,
        "windows": [{ "count": count, "n": n }],
        "status_distribution": dist,
        "steps": [{ "download": null }],
        "dropped": 0,
        "sample": { "selected": "all", "default": "all", "split": false },
        "latency_basis": {
            "selected": "body",
            "steps": [{ "step_id": STEP_ID, "header": side, "body": side }]
        }
    })
}

/// 초별 창의 표본 수와 스텝별 두 기준의 표본 수를 함께 `n`으로.
fn set_n(r: &mut Value, n: u64) {
    r["windows"][0]["n"] = json!(n);
    for side in ["header", "body"] {
        let s = &mut r["latency_basis"]["steps"][0][side];
        if s.is_object() {
            s["count"] = json!(n);
        }
    }
}

fn one(r: Value) -> BTreeMap<String, Value> {
    BTreeMap::from([(String::new(), r)])
}

fn items(o: CaseOutcome) -> Vec<Item> {
    match o {
        CaseOutcome::Compared(v) => v,
        CaseOutcome::ExecFailed(m) => panic!("ExecFailed: {m}"),
        CaseOutcome::Skipped(m) => panic!("돌리지 않음 — {m}"),
    }
}

fn find<'a>(v: &'a [Item], label: &str) -> &'a Item {
    v.iter().find(|i| i.label == label).unwrap_or_else(|| {
        panic!(
            "항목 {label} 없음: {:?}",
            v.iter().map(|i| &i.label).collect::<Vec<_>>()
        )
    })
}

fn run_fixed(log: &CaseLog, count: u64, stats: Value) -> Vec<Item> {
    let r = report(count, 0, json!({ "200": count }), Some(stats));
    items(compare_case(&spec("fixed"), log, &one(r), &tol()))
}

#[test]
fn counts_match_and_mismatch() {
    let log = log_of(100, 20_000, 200);
    let v = run_fixed(&log, 100, stats_all(20_000));
    let it = find(&v, "요청 수");
    assert_eq!(it.unit, Unit::Count);
    assert_eq!(it.verdict, Verdict::Match);
    assert_eq!((it.lower, it.upper), (Some(0.0), Some(0.0)));

    let r = report(99, 0, json!({ "200": 99 }), Some(stats_all(20_000)));
    let v = items(compare_case(&spec("fixed"), &log, &one(r), &tol()));
    let it = find(&v, "요청 수");
    assert_eq!(it.verdict, Verdict::Mismatch);
    assert_eq!(it.measured - it.truth, -1.0);
    assert_eq!(find(&v, "상태 코드 합계 = 요청 수").verdict, Verdict::Match);
    assert_eq!(find(&v, "상태 코드 200").verdict, Verdict::Mismatch);
}

#[test]
fn errors_formula() {
    let base = Instant::now();
    let mut records = Vec::new();
    for i in 0..90 {
        records.push(rec(base, i, 30_000, 200));
    }
    for i in 90..95 {
        records.push(rec(base, i, 2_000, 500));
    }
    for i in 95..100 {
        records.push(closed_before(base, i));
    }
    let log = CaseLog {
        records,
        overflowed: false,
    };
    let mut reports = BTreeMap::new();
    for name in ["passed", "failed", "all"] {
        reports.insert(
            name.to_string(),
            report(100, 10, json!({ "200": 90, "500": 5, "0": 5 }), None),
        );
    }
    let v = items(compare_case(&spec("errors"), &log, &reports, &tol()));
    let e = find(&v, "오류 수");
    assert_eq!(
        (e.truth, e.measured, e.verdict),
        (10.0, 10.0, Verdict::Match)
    );
    let z = find(&v, "응답 없음(상태 0)");
    assert_eq!((z.truth, z.measured, z.verdict), (5.0, 5.0, Verdict::Match));
    assert_eq!(find(&v, "상태 코드 500").truth, 5.0);
    let labels: Vec<&str> = v.iter().map(|i| i.label.as_str()).collect();
    let pos = |l: &str| labels.iter().position(|x| *x == l).unwrap();
    assert!(pos("상태 코드 200") < pos("상태 코드 500"));
    assert!(pos("상태 코드 500") < pos("응답 없음(상태 0)"));
}

#[test]
fn lower_bound_catches_smaller_measured() {
    let log = log_of(100, 20_000, 200);
    let v = run_fixed(&log, 100, stats_all(2_000));
    let p50 = find(&v, "본문까지 p50");
    assert_eq!(p50.truth, 20_000.0);
    assert_eq!(p50.verdict, Verdict::Mismatch);
    let v = run_fixed(&log, 100, stats_all(19_990));
    let p50 = find(&v, "본문까지 p50");
    assert_eq!(p50.lower, Some(-21.0));
    assert_eq!(p50.verdict, Verdict::Match);
}

#[test]
fn upper_bound_catches_10x() {
    let log = log_of(100, 20_000, 200);
    let v = run_fixed(&log, 100, stats_all(200_000));
    assert_eq!(find(&v, "본문까지 p50").verdict, Verdict::Mismatch);
    let v = run_fixed(&log, 100, stats_all(21_000));
    let p50 = find(&v, "본문까지 p50");
    assert_eq!(p50.upper, Some(2_020.0));
    assert_eq!(p50.verdict, Verdict::Match);
}

#[test]
fn max_is_lower_only() {
    let log = log_of(100, 20_000, 200);
    let mut s = stats_all(20_000);
    s["max_us"] = json!(100_000);
    let v = run_fixed(&log, 100, s);
    let max = find(&v, "본문까지 최대");
    assert_eq!(max.verdict, Verdict::Match);
    assert_eq!(max.upper, None);
    assert_eq!(
        max.note.as_deref(),
        Some("위쪽은 판정하지 않음(새 연결 요청 포함)")
    );
    let mut s = stats_all(20_000);
    s["max_us"] = json!(10_000);
    let v = run_fixed(&log, 100, s);
    assert_eq!(find(&v, "본문까지 최대").verdict, Verdict::Mismatch);
}

#[test]
fn first_conn_share_gates_upper() {
    let base = Instant::now();
    let records: Vec<Record> = (0..1_000)
        .map(|i| {
            let mut r = rec(base, i, 20_000, 200);
            r.first_on_conn = i < 10;
            r
        })
        .collect();
    let log = CaseLog {
        records,
        overflowed: false,
    };
    let v = run_fixed(&log, 1_000, stats_all(20_000));
    assert_eq!(find(&v, "본문까지 p99").upper, None);
    assert!(find(&v, "본문까지 p95").upper.is_some());
    assert!(find(&v, "본문까지 p50").upper.is_some());
    assert!(find(&v, "본문까지 최소").upper.is_some());
    assert!(find(&v, "본문까지 평균").upper.is_some());
}

// 통과 표본: n = 30, 부분집합 안 새 연결 k = 0 -> 2·0·1000 = 0 < 30·(1000 − 500) = 15000 (판정함).
// 로그 전체 k = 8로 세면 2·8·1000 = 16000 >= 15000 (판정하지 않음).
// 실패 표본: n = 10, k = 8 -> 16000 >= 10·500 = 5000 (판정하지 않음).
#[test]
fn sample_subsets() {
    let base = Instant::now();
    let mut records = Vec::new();
    for i in 0..30 {
        records.push(rec(base, i, 30_000, 200));
    }
    for i in 30..40 {
        let mut r = rec(base, i, 2_000, 500);
        r.first_on_conn = i < 38;
        records.push(r);
    }
    let log = CaseLog {
        records,
        overflowed: false,
    };
    let mut reports = BTreeMap::new();
    for (name, v, n) in [
        ("passed", 30_000, 30),
        ("failed", 2_000, 10),
        ("all", 30_000, 40),
    ] {
        let mut r = report(40, 10, json!({ "200": 30, "500": 10 }), Some(stats_all(v)));
        set_n(&mut r, n);
        reports.insert(name.to_string(), r);
    }
    let v = items(compare_case(&spec("errors"), &log, &reports, &tol()));
    let passed = find(&v, "통과한 요청 본문까지 p50");
    let failed = find(&v, "실패한 요청 본문까지 p50");
    let all = find(&v, "모든 요청 본문까지 p50");
    assert_eq!(passed.truth, 30_000.0);
    assert_eq!(failed.truth, 2_000.0);
    assert_eq!(all.truth, 30_000.0);
    assert!(passed.upper.is_some());
    assert_eq!(failed.upper, None);
    assert!(all.upper.is_some());
    assert_eq!(passed.verdict, Verdict::Match);
    assert_eq!(failed.verdict, Verdict::Match);
    assert_eq!(all.verdict, Verdict::Match);
    for (label, truth) in [
        ("통과한 요청 응답 시간 표본 수", 30.0),
        ("실패한 요청 응답 시간 표본 수", 10.0),
        ("모든 요청 응답 시간 표본 수", 40.0),
    ] {
        let c = find(&v, label);
        assert_eq!(
            (c.truth, c.measured, c.verdict),
            (truth, truth, Verdict::Match)
        );
    }
}

#[test]
fn zero_requests_is_exec_failure() {
    let log = CaseLog::default();
    let r = report(0, 0, json!({}), None);
    match compare_case(&spec("fixed"), &log, &one(r), &tol()) {
        CaseOutcome::ExecFailed(m) => assert_eq!(m, "부하기가 정답 서버에 닿지 않음"),
        CaseOutcome::Compared(_) => panic!("실행 실패여야 함"),
        CaseOutcome::Skipped(m) => panic!("돌리지 않음 — {m}"),
    }
}

#[test]
fn overflow_is_exec_failure() {
    let mut log = log_of(10, 20_000, 200);
    log.overflowed = true;
    let r = report(10, 0, json!({ "200": 10 }), None);
    match compare_case(&spec("fixed"), &log, &one(r), &tol()) {
        CaseOutcome::ExecFailed(m) => assert_eq!(m, "정답 서버 기록 상한 초과"),
        CaseOutcome::Compared(_) => panic!("실행 실패여야 함"),
        CaseOutcome::Skipped(m) => panic!("돌리지 않음 — {m}"),
    }
}

#[test]
fn out_of_protocol_is_exec_failure() {
    let mut log = log_of(10, 20_000, 200);
    log.records[3].ending = Ending::OutOfProtocol;
    let r = report(10, 0, json!({ "200": 10 }), None);
    match compare_case(&spec("fixed"), &log, &one(r), &tol()) {
        CaseOutcome::ExecFailed(m) => {
            assert_eq!(m, "정답 서버가 다루지 않는 요청을 받음")
        }
        CaseOutcome::Compared(_) => panic!("실행 실패여야 함"),
        CaseOutcome::Skipped(m) => panic!("돌리지 않음 — {m}"),
    }
}

fn body_log(n: u64, body_us: u64) -> CaseLog {
    let base = Instant::now();
    let records = (0..n)
        .map(|i| {
            let mut r = rec(base, i, 10_000, 200);
            r.t_last = r.t_head.map(|h| h + Duration::from_micros(body_us));
            r.body_bytes = 1 << 20;
            r
        })
        .collect();
    CaseLog {
        records,
        overflowed: false,
    }
}

fn download_report(n: u64, p50_ms: u64) -> Value {
    let mut r = report(n, 0, json!({ "200": n }), Some(stats_all(10_000)));
    r["steps"] = json!([{ "download": {
        "count": n, "p50_ms": p50_ms, "p95_ms": 300, "p99_ms": 300, "max_ms": 300
    }}]);
    r
}

#[test]
fn download_two_sided() {
    let log = body_log(10, 300_000);
    let check = |measured: u64| {
        let r = download_report(10, measured);
        let v = items(compare_case(&spec("slow_body"), &log, &one(r), &tol()));
        let it = find(&v, "본문 p50").clone();
        assert_eq!(it.unit, Unit::Millis);
        assert_eq!(it.truth, 300.0);
        assert_eq!((it.lower, it.upper), (Some(-6.0), Some(6.0)));
        it.verdict
    };
    assert_eq!(check(294), Verdict::Match);
    assert_eq!(check(293), Verdict::Mismatch);
    assert_eq!(check(306), Verdict::Match);
    assert_eq!(check(307), Verdict::Mismatch);

    let r = download_report(10, 300);
    let v = items(compare_case(&spec("slow_body"), &log, &one(r), &tol()));
    assert_eq!(find(&v, "본문 p95").verdict, Verdict::Match);
    assert_eq!(find(&v, "본문 최대").verdict, Verdict::Match);
}

#[test]
fn download_truth_is_capped_at_60_seconds() {
    let mut log = body_log(10, 300_000);
    let long = &mut log.records[3];
    long.t_last = long.t_head.map(|h| h + Duration::from_micros(61_000_000));
    let mut r = download_report(10, 300);
    r["steps"][0]["download"]["max_ms"] = json!(60_000);
    let v = items(compare_case(&spec("slow_body"), &log, &one(r), &tol()));
    let max = find(&v, "본문 최대");
    assert_eq!(max.truth, 60_000.0);
    assert_eq!(max.verdict, Verdict::Match);
}

#[test]
fn default_sample_follows_selected() {
    let base = Instant::now();
    let mut records = Vec::new();
    for i in 0..9 {
        records.push(rec(base, i, 20_000, 200));
    }
    records.push(rec(base, 9, 900_000, 500));
    let log = CaseLog {
        records,
        overflowed: false,
    };
    let mut r = report(
        10,
        1,
        json!({ "200": 9, "500": 1 }),
        Some(stats_all(20_000)),
    );
    r["sample"]["selected"] = json!("passed");
    let v = items(compare_case(&spec("fixed"), &log, &one(r), &tol()));
    assert_eq!(find(&v, "본문까지 최대").truth, 20_000.0);
    assert_eq!(find(&v, "본문까지 최대").verdict, Verdict::Match);

    let mut r = report(
        10,
        1,
        json!({ "200": 9, "500": 1 }),
        Some(stats_all(20_000)),
    );
    r["sample"]["selected"] = json!("all");
    let v = items(compare_case(&spec("fixed"), &log, &one(r), &tol()));
    assert_eq!(find(&v, "본문까지 최대").truth, 900_000.0);
    assert_eq!(find(&v, "본문까지 최대").verdict, Verdict::Mismatch);
}

#[test]
fn none_a_means_upper_unjudged() {
    let log = log_of(100, 20_000, 200);
    let t = Tolerances::for_os("macos", Suite::Short);
    assert_eq!(t.a_us("fixed", Stat::P90), None);
    let r = report(100, 0, json!({ "200": 100 }), Some(stats_all(2_000_000)));
    let v = items(compare_case(&spec("fixed"), &log, &one(r), &t));
    let p90 = find(&v, "본문까지 p90");
    assert_eq!(p90.verdict, Verdict::Match);
    assert_eq!(p90.upper, None);
    assert_eq!(
        p90.note.as_deref(),
        Some("위쪽은 판정하지 않음(이 판의 판정 대상이 아님)")
    );
}

#[test]
fn gate_reason_wins_over_table_reason() {
    let base = Instant::now();
    let records: Vec<Record> = (0..100)
        .map(|i| {
            let mut r = rec(base, i, 20_000, 200);
            r.first_on_conn = true;
            r
        })
        .collect();
    let log = CaseLog {
        records,
        overflowed: false,
    };
    let t = Tolerances::for_os("macos", Suite::Short);
    let r = report(100, 0, json!({ "200": 100 }), Some(stats_all(20_000)));
    let v = items(compare_case(&spec("fixed"), &log, &one(r), &t));
    assert_eq!(
        find(&v, "본문까지 p90").note.as_deref(),
        Some("위쪽은 판정하지 않음(새 연결 요청 포함)")
    );
}

#[test]
fn lower_only_case_keeps_first_connection_note() {
    let log = log_of(100, 20_000, 200);
    let r = report(100, 0, json!({ "200": 100 }), Some(stats_all(2_000_000)));
    let v = items(compare_case(&spec("timeout"), &log, &one(r), &tol()));
    let p50 = find(&v, "본문까지 p50");
    assert_eq!(p50.upper, None);
    assert_eq!(
        p50.note.as_deref(),
        Some("위쪽은 판정하지 않음(새 연결 요청 포함)")
    );
}

fn closed_log(n: u64) -> CaseLog {
    let base = Instant::now();
    CaseLog {
        records: (0..n).map(|i| closed_before(base, i)).collect(),
        overflowed: false,
    }
}

#[test]
fn sample_count_item_always_present() {
    let log = log_of(100, 20_000, 200);
    let v = run_fixed(&log, 100, stats_all(20_000));
    let c = find(&v, "응답 시간 표본 수");
    assert_eq!(c.unit, Unit::Count);
    assert_eq!(
        (c.truth, c.measured, c.verdict),
        (100.0, 100.0, Verdict::Match)
    );
    assert_eq!((c.lower, c.upper), (Some(0.0), Some(0.0)));
    let pos = |l: &str| v.iter().position(|i| i.label == l).unwrap();
    assert!(pos("응답 시간 표본 수") < pos("본문까지 최소"));

    let mut r = report(100, 0, json!({ "200": 100 }), Some(stats_all(20_000)));
    set_n(&mut r, 99);
    let v = items(compare_case(&spec("fixed"), &log, &one(r), &tol()));
    let c = find(&v, "응답 시간 표본 수");
    assert_eq!(c.verdict, Verdict::Mismatch);
    assert_eq!(c.measured - c.truth, -1.0);
}

#[test]
fn stats_absent_and_truth_empty_is_match() {
    let log = closed_log(10);
    let r = report(10, 10, json!({ "0": 10 }), None);
    let v = items(compare_case(&spec("fixed"), &log, &one(r), &tol()));
    let c = find(&v, "응답 시간 표본 수");
    assert_eq!((c.truth, c.measured, c.verdict), (0.0, 0.0, Verdict::Match));
    assert!(v.iter().all(|i| i.label != "본문까지 최소"));
}

/// 표본 수가 맞아도 통계가 없으면 응답 시간을 하나도 판정하지 않은 것이므로 불일치다.
#[test]
fn stats_absent_but_truth_has_samples_is_mismatch() {
    let log = log_of(100, 20_000, 200);
    let absent = report(100, 0, json!({ "200": 100 }), None);
    let mut null = report(100, 0, json!({ "200": 100 }), None);
    null["summary"]["stats"] = Value::Null;
    for mut r in [absent, null] {
        set_n(&mut r, 100);
        let v = items(compare_case(&spec("fixed"), &log, &one(r), &tol()));
        let c = find(&v, "응답 시간 표본 수");
        assert_eq!(
            (c.truth, c.measured, c.verdict),
            (100.0, 100.0, Verdict::Match)
        );
        let s = find(&v, "본문까지 응답 시간 통계");
        assert_eq!(s.unit, Unit::Micros);
        assert_eq!(s.truth, 20_000.0);
        assert!(s.measured.is_nan());
        assert_eq!(s.verdict, Verdict::Mismatch);
        assert_eq!(
            s.note.as_deref(),
            Some("리포트에 응답 시간 통계가 없음(정답 서버 칸은 p50)")
        );
        assert!(v.iter().all(|i| i.label != "본문까지 최소"));
    }
}

#[test]
fn stats_absent_in_one_sample_names_that_sample() {
    let base = Instant::now();
    let records: Vec<Record> = (0..10).map(|i| rec(base, i, 30_000, 200)).collect();
    let log = CaseLog {
        records,
        overflowed: false,
    };
    let mut reports = BTreeMap::new();
    for name in ["passed", "failed", "all"] {
        let stats = (name != "passed").then(|| stats_all(30_000));
        let mut r = report(10, 0, json!({ "200": 10 }), stats);
        set_n(&mut r, if name == "failed" { 0 } else { 10 });
        reports.insert(name.to_string(), r);
    }
    let v = items(compare_case(&spec("errors"), &log, &reports, &tol()));
    assert_eq!(
        find(&v, "통과한 요청 본문까지 응답 시간 통계").verdict,
        Verdict::Mismatch
    );
    assert!(
        v.iter()
            .all(|i| i.label != "실패한 요청 본문까지 응답 시간 통계")
    );
    assert!(
        v.iter()
            .all(|i| i.label != "모든 요청 본문까지 응답 시간 통계")
    );
    assert_eq!(find(&v, "모든 요청 본문까지 p50").verdict, Verdict::Match);
}

#[test]
fn stats_present_but_truth_empty_is_mismatch() {
    let log = closed_log(10);
    let mut r = report(10, 10, json!({ "0": 10 }), Some(stats_all(1_000)));
    set_n(&mut r, 5);
    let v = items(compare_case(&spec("fixed"), &log, &one(r), &tol()));
    let c = find(&v, "응답 시간 표본 수");
    assert_eq!(
        (c.truth, c.measured, c.verdict),
        (0.0, 5.0, Verdict::Mismatch)
    );
    assert!(v.iter().all(|i| i.label != "본문까지 최소"));
}

#[test]
fn missing_sample_selected_is_exec_failure() {
    let log = log_of(10, 20_000, 200);
    for bad in [None, Some(json!("weird")), Some(json!(3))] {
        let mut r = report(10, 0, json!({ "200": 10 }), Some(stats_all(20_000)));
        match bad {
            None => {
                r["sample"].as_object_mut().unwrap().remove("selected");
            }
            Some(v) => r["sample"]["selected"] = v,
        }
        match compare_case(&spec("fixed"), &log, &one(r), &tol()) {
            CaseOutcome::ExecFailed(m) => {
                assert_eq!(m, "리포트의 응답 시간 표본 표시가 없거나 알 수 없음")
            }
            CaseOutcome::Compared(_) => panic!("실행 실패여야 함"),
            CaseOutcome::Skipped(m) => panic!("돌리지 않음 — {m}"),
        }
    }
}

#[test]
fn window_without_n_is_mismatch_not_zero() {
    let log = log_of(100, 20_000, 200);
    let mut r = report(100, 0, json!({ "200": 100 }), Some(stats_all(20_000)));
    r["windows"][0].as_object_mut().unwrap().remove("n");
    let v = items(compare_case(&spec("fixed"), &log, &one(r), &tol()));
    let c = find(&v, "응답 시간 표본 수");
    assert_eq!(c.verdict, Verdict::Mismatch);
    assert!(c.measured.is_nan());
}

#[test]
fn non_numeric_status_key_is_mismatch() {
    let log = log_of(10, 20_000, 200);
    let r = report(
        10,
        0,
        json!({ "200": 10, "abc": 3 }),
        Some(stats_all(20_000)),
    );
    let v = items(compare_case(&spec("fixed"), &log, &one(r), &tol()));
    let c = find(&v, "상태 코드 abc");
    assert_eq!(c.unit, Unit::Count);
    assert_eq!(
        (c.truth, c.measured, c.verdict),
        (0.0, 3.0, Verdict::Mismatch)
    );
    assert_eq!((c.lower, c.upper), (Some(0.0), Some(0.0)));
}

#[test]
fn download_key_absent_or_null_reads_as_missing() {
    let log = body_log(10, 300_000);
    let mut absent = download_report(10, 300);
    absent["steps"] = json!([{}]);
    let mut null = download_report(10, 300);
    null["steps"] = json!([{ "download": null }]);
    for r in [absent, null] {
        let v = items(compare_case(&spec("slow_body"), &log, &one(r), &tol()));
        let c = find(&v, "본문 구간 요청 수");
        assert!(c.measured.is_nan());
        assert_eq!(c.verdict, Verdict::Mismatch);
        let p50 = find(&v, "본문 p50");
        assert!(p50.measured.is_nan());
        assert_eq!(p50.verdict, Verdict::Mismatch);
    }
}

#[test]
fn tables() {
    let short = Tolerances::for_os("macos", Suite::Short);
    for id in ["fixed", "errors", "timeout"] {
        for st in [
            Stat::Min,
            Stat::Mean,
            Stat::P50,
            Stat::P90,
            Stat::P95,
            Stat::P99,
            Stat::Max,
        ] {
            let want = (st == Stat::P50 && id != "timeout").then_some(());
            assert_eq!(short.a_us(id, st).is_some(), want.is_some(), "{id} {st:?}");
        }
    }
    assert!(short.a_us("fixed", Stat::P50).unwrap() < 160_000);

    let full = Tolerances::for_os("macos", Suite::Full);
    assert!(full.measured_here());
    for s in suite(Suite::Full)
        .into_iter()
        .filter(|s| s.structure.is_none() && s.compare.is_none())
    {
        for st in [
            Stat::Min,
            Stat::Mean,
            Stat::P50,
            Stat::P90,
            Stat::P95,
            Stat::P99,
            Stat::Max,
        ] {
            let none = st == Stat::Max || s.id == "timeout" || s.id == "conn_close";
            match full.a_us(s.id, st) {
                None => assert!(none, "{} {st:?}", s.id),
                Some(a) => {
                    assert!(!none, "{} {st:?}", s.id);
                    assert!((300..=100_000).contains(&a), "{} {st:?}", s.id);
                }
            }
        }
    }
    assert_eq!(full.b_ms(), 20);
    assert_eq!(full.rate_rel(), 0.005);
    assert!(!Tolerances::for_os("windows", Suite::Full).measured_here());
}

/// 본문까지 표는 헤더까지 표와 같은 칸에 값이 있다(최대·timeout·conn_close는 없음, 짧은 판은 fixed·errors의 p50만).
#[test]
fn body_tables() {
    let all_stats = [
        Stat::Min,
        Stat::Mean,
        Stat::P50,
        Stat::P90,
        Stat::P95,
        Stat::P99,
        Stat::Max,
    ];
    let full = Tolerances::for_os("macos", Suite::Full);
    for s in suite(Suite::Full) {
        for st in all_stats {
            assert_eq!(
                full.body_a_us(s.id, st).is_some(),
                full.a_us(s.id, st).is_some(),
                "{} {st:?}",
                s.id
            );
            if let Some(a) = full.body_a_us(s.id, st) {
                assert!((300..=100_000).contains(&a), "{} {st:?}", s.id);
            }
        }
    }
    let short = Tolerances::for_os("macos", Suite::Short);
    for id in ["fixed", "errors", "timeout"] {
        for st in all_stats {
            let want = st == Stat::P50 && id != "timeout";
            assert_eq!(short.body_a_us(id, st).is_some(), want, "{id} {st:?}");
        }
    }
    assert!(short.body_a_us("fixed", Stat::P50).unwrap() < 160_000);
    let uniform = Tolerances::uniform(2_000, 5, 0.02);
    assert_eq!(uniform.body_a_us("fixed", Stat::Max), Some(2_000));
}

#[test]
fn suite_shapes() {
    let ids: Vec<&str> = suite(Suite::Full).iter().map(|s| s.id).collect();
    assert_eq!(
        ids,
        [
            "fixed",
            "mixed",
            "errors",
            "slow_body",
            "arrival",
            "submilli",
            "timeout",
            "conn_close",
            "steps",
            "loop",
            "loop_while",
            "branch",
            "parallel",
            "setup",
            "spread",
            "steady",
            "over60",
            "cmp_change",
            "cmp_steps",
            "cmp_setup",
            "cmp_over60",
            "redirect",
            "fanout_rate",
            "fanout_vu"
        ]
    );
    let short: Vec<CaseSpec> = suite(Suite::Short);
    assert_eq!(
        short.iter().map(|s| s.id).collect::<Vec<_>>(),
        [
            "fixed",
            "errors",
            "timeout",
            "steps",
            "steady",
            "cmp_change",
            "fanout_vu"
        ]
    );
    for s in &short {
        let secs = if s.id == "steady" { 6 } else { 3 };
        assert_eq!(s.duration_secs, secs, "{}", s.id);
        assert_eq!(s.profile["vus"], 5);
        assert_eq!(s.profile["duration_seconds"], secs, "{}", s.id);
    }
    for s in suite(Suite::Full).iter().chain(&short) {
        assert_eq!(s.profile["latency_basis"], "body", "{}", s.id);
    }

    let mixed = spec("mixed");
    for seq in [0u64, 8, 16] {
        assert_eq!(
            (mixed.behavior)(&req(seq)).head_delay,
            Duration::from_millis(200)
        );
    }
    for seq in 1..8u64 {
        assert_eq!(
            (mixed.behavior)(&req(seq)).head_delay,
            Duration::from_millis(5)
        );
    }
    let timeout = spec("timeout");
    assert_eq!(
        (timeout.behavior)(&req(0)).head_delay,
        Duration::from_secs(3)
    );
    assert_eq!(
        (timeout.behavior)(&req(1)).head_delay,
        Duration::from_millis(5)
    );
    assert_eq!(timeout.step_timeout_secs, Some(1));

    let slow = spec("slow_body");
    assert_eq!(slow.profile["measure_phases"], true);
    let b = (slow.behavior)(&req(0));
    assert_eq!(b.body_bytes, 1 << 20);
    assert_eq!(b.body_spread, Duration::from_millis(300));
    let arrival = spec("arrival");
    assert_eq!(arrival.profile["target_rps"], 200);
    assert_eq!(arrival.profile["max_in_flight"], 20);
    assert!(arrival.check_dropped && arrival.check_rate);
    assert!(spec("conn_close").latency == handicap_verify::cases::LatencyMode::LowerOnly);
    assert!((spec("conn_close").behavior)(&req(0)).close);
    let errors = spec("errors");
    assert_eq!(errors.samples, ["passed", "failed", "all"]);
    assert_eq!((errors.behavior)(&req(0)).status, 500);
    assert_eq!((errors.behavior)(&req(1)).status, 404);
    assert_eq!((errors.behavior)(&req(2)).status, 200);
    assert_eq!((errors.behavior)(&req(20)).status, 500);
}

#[test]
fn condition_texts() {
    let full: Vec<(&str, String)> = suite(Suite::Full)
        .into_iter()
        .map(|s| (s.id, s.condition))
        .collect();
    let want = [
        ("fixed", "20ms 고정 · VU 20 · 30초"),
        ("mixed", "8건 중 7건 5ms, 1건 200ms · VU 20 · 30초"),
        (
            "errors",
            "20건 중 1건 500, 1건 404, 나머지 200(30ms) · VU 20 · 30초",
        ),
        (
            "slow_body",
            "헤더 10ms, 본문 1MiB를 300ms에 걸쳐 전송 · VU 10 · 30초 · 단계별 시간 측정 켬",
        ),
        ("arrival", "10ms 고정 · 초당 200회 · 슬롯 20 · 30초"),
        ("submilli", "지연 없음 · 초당 500회 · 슬롯 20 · 20초"),
        (
            "timeout",
            "10건 중 1건은 3초 붙잡아 응답 없음(스텝 타임아웃 1초), 나머지 5ms · VU 10 · 30초",
        ),
        ("conn_close", "5ms 고정 · 요청마다 새 연결 · VU 2 · 10초"),
        (
            "steps",
            "스텝 a 5ms → b 20ms → c 40ms(10건 중 1건 500) · VU 10 · 20초",
        ),
        ("loop", "반복 3회(l 10ms) 뒤 t 5ms · VU 10 · 20초"),
        (
            "loop_while",
            "응답이 끝내라고 할 때까지 반복(w 10ms, 1–3회) 뒤 t 5ms · VU 10 · 20초",
        ),
        (
            "branch",
            "스텝 d의 응답이 정하는 세 갈래(a 2 : b 1 : c 1) · VU 10 · 20초",
        ),
        (
            "parallel",
            "두 갈래 동시(p1 20ms / p2 30ms → p3 5ms) 뒤 z 20ms · VU 10 · 20초",
        ),
        (
            "setup",
            "준비 s 20ms(VU 10 중 2는 500) 뒤 본 스텝 m 10ms · VU 10 · 20초",
        ),
        (
            "spread",
            "지연 5–45ms에 고르게(µs 단위), 3건 중 1건 500 · 응답은 초 가운데 구간에만 · VU 20 · 20초",
        ),
        (
            "steady",
            "지연 5–45ms에 고르게(µs 단위), 3건 중 1건 500 · 응답은 초 가운데 구간에만 · VU 20 · 상승 5초 · 유지 20초(앞 5초 버림)",
        ),
        (
            "over60",
            "첫 요청은 61초, 나머지는 10ms · 응답은 초 가운데 구간에만 · VU 3 · 10초 · HTTP 타임아웃 90초",
        ),
        (
            "cmp_change",
            "run 1: a 5ms → b 20ms · run 2: a 15ms → b 40ms(10건 중 1건 500) · run 3: 모두 500(2ms) · VU 5 · 5초",
        ),
        (
            "cmp_steps",
            "run 1: a 5ms → b 20ms · run 2: a 5ms → c 40ms · VU 5 · 5초",
        ),
        (
            "cmp_setup",
            "run 1: 준비 s 20ms(VU 10 중 2는 500) 뒤 m 10ms · VU 10 · 유지 6초(앞 1초 버림) · run 2: 같은 시나리오 · VU 5 · 5초 · run 3: 준비 없이 m 10ms · VU 5 · 5초",
        ),
        (
            "cmp_over60",
            "run 1: 모두 10ms · run 2: 첫 요청은 61초, 나머지는 10ms · VU 3 · 10초 · HTTP 타임아웃 90초",
        ),
        (
            "redirect",
            "302로 다른 주소를 알려 주고(hop) 그 주소가 10ms 뒤 200(land) · VU 5 · 10초",
        ),
        (
            "fanout_rate",
            "10ms 고정 · 초당 200회 · 슬롯 20 · 부하기 2대 · 20초",
        ),
        (
            "fanout_vu",
            "스텝 a 5ms → b 20ms → c 40ms · VU 10 · 부하기당 VU 4 · 20초",
        ),
    ];
    assert_eq!(full.len(), want.len());
    for ((id, got), (wid, text)) in full.iter().zip(want) {
        assert_eq!(*id, wid);
        assert_eq!(got, text, "{id}");
    }
    let short: Vec<(&str, String)> = suite(Suite::Short)
        .into_iter()
        .map(|s| (s.id, s.condition))
        .collect();
    assert_eq!(short[0].1, "20ms 고정 · VU 5 · 3초");
    assert_eq!(
        short[1].1,
        "20건 중 1건 500, 1건 404, 나머지 200(30ms) · VU 5 · 3초"
    );
    assert_eq!(
        short[2].1,
        "10건 중 1건은 3초 붙잡아 응답 없음(스텝 타임아웃 1초), 나머지 5ms · VU 5 · 3초"
    );
    assert_eq!(
        short[4].1,
        "지연 5–45ms에 고르게(µs 단위), 3건 중 1건 500 · 응답은 초 가운데 구간에만 · VU 5 · 상승 0초 · 유지 6초(앞 1초 버림)"
    );
    let by_id = |id: &str| short.iter().find(|(i, _)| *i == id).unwrap().1.clone();
    assert_eq!(
        by_id("cmp_change"),
        "run 1: a 5ms → b 20ms · run 2: a 15ms → b 40ms(10건 중 1건 500) · run 3: 모두 500(2ms) · VU 5 · 3초"
    );
    assert_eq!(
        by_id("fanout_vu"),
        "스텝 a 5ms → b 20ms → c 40ms · VU 5 · 부하기당 VU 2 · 3초"
    );
}

#[test]
fn scenario_yaml_shape() {
    let addr: std::net::SocketAddr = "127.0.0.1:4567".parse().unwrap();
    let y = scenario_yaml(&spec("fixed"), addr, "2026-11-30T00:00:00Z");
    assert!(y.contains("version: 1"));
    assert!(y.contains("http://127.0.0.1:4567/t/fixed"));
    assert!(
        y.lines()
            .any(|l| l.trim_end().ends_with("/t/fixed\"") || l.trim_end().ends_with("/t/fixed"))
    );
    assert!(y.contains("측정 검증 · 고정 지연 · 2026-11-30T00:00:00Z"));
    assert!(!y.contains("timeout_seconds"));
    assert!(!y.contains("assert:") || y.contains("assert: []"));
    let t = scenario_yaml(&spec("timeout"), addr, "x");
    assert!(t.contains("timeout_seconds: 1"));
    assert!(t.contains("/t/timeout"));
}

#[test]
fn rate_uses_read_span() {
    let base = Instant::now();
    let records: Vec<Record> = (0..201).map(|i| rec(base, i * 5, 10_000, 200)).collect();
    let log = CaseLog {
        records,
        overflowed: false,
    };
    let mut r = report(201, 0, json!({ "200": 201 }), Some(stats_all(10_000)));
    r["summary"]["rps"] = json!(200.0);
    let v = items(compare_case(&spec("arrival"), &log, &one(r), &tol()));
    let rate = find(&v, "초당 요청 수");
    assert_eq!(rate.unit, Unit::PerSec);
    assert_eq!(rate.truth, 201.0);
    assert_eq!(rate.verdict, Verdict::Match);
    assert_eq!(find(&v, "보내지 못한 도착").verdict, Verdict::Match);
}

#[test]
fn zero_span_rate_is_exec_failure() {
    let log1 = log_of(1, 10_000, 200);
    let r = report(1, 0, json!({ "200": 1 }), Some(stats_all(10_000)));
    match compare_case(&spec("arrival"), &log1, &one(r), &tol()) {
        CaseOutcome::ExecFailed(m) => assert_eq!(m, "처리량을 계산할 요청이 부족함"),
        CaseOutcome::Compared(_) => panic!("실행 실패여야 함"),
        CaseOutcome::Skipped(m) => panic!("돌리지 않음 — {m}"),
    }
}

/// Task 6 실측(docs/dev/measurement-verification.md)에서 정한 값. 표가 조용히 바뀌지 않게 못박는다.
#[test]
fn measured_constants_are_pinned() {
    let full = Tolerances::for_os("macos", Suite::Full);
    let stats = [
        Stat::Min,
        Stat::Mean,
        Stat::P50,
        Stat::P90,
        Stat::P95,
        Stat::P99,
    ];
    let rows: [(&str, [u64; 6]); 6] = [
        ("fixed", [1000, 2900, 2700, 4200, 5300, 8900]),
        ("mixed", [600, 1300, 1400, 1300, 1300, 1700]),
        ("errors", [800, 2300, 2000, 3300, 4100, 7900]),
        ("slow_body", [1400, 2900, 2700, 4800, 5800, 10000]),
        ("arrival", [800, 1400, 1300, 1700, 1800, 4500]),
        ("submilli", [300, 1000, 800, 1500, 2000, 4600]),
    ];
    for (id, want) in rows {
        for (st, w) in stats.iter().zip(want) {
            assert_eq!(full.a_us(id, *st), Some(w), "{id} {st:?}");
        }
        assert_eq!(full.a_us(id, Stat::Max), None, "{id} Max");
    }
    for id in ["timeout", "conn_close"] {
        for st in stats {
            assert_eq!(full.a_us(id, st), None, "{id} {st:?}");
        }
    }
    assert_eq!(full.b_ms(), 20);
    assert_eq!(full.rate_rel(), 0.005);

    // 본문까지 표(body-timing 실측, 같은 문서의 「본문까지 기준의 허용 폭」).
    let body_rows: [(&str, [u64; 6]); 6] = [
        ("fixed", [1200, 3100, 2900, 4700, 5900, 8700]),
        ("mixed", [600, 1200, 1500, 1300, 1400, 1800]),
        ("errors", [800, 2400, 2200, 3500, 4500, 8000]),
        ("slow_body", [3900, 6300, 6500, 9000, 10600, 14400]),
        ("arrival", [900, 1400, 1300, 1500, 1600, 4200]),
        ("submilli", [300, 900, 800, 1300, 1800, 4300]),
    ];
    for (id, want) in body_rows {
        for (st, w) in stats.iter().zip(want) {
            assert_eq!(full.body_a_us(id, *st), Some(w), "body {id} {st:?}");
        }
        assert_eq!(full.body_a_us(id, Stat::Max), None, "body {id} Max");
    }
    for id in ["timeout", "conn_close"] {
        for st in stats {
            assert_eq!(full.body_a_us(id, st), None, "body {id} {st:?}");
        }
    }

    let short = Tolerances::for_os("macos", Suite::Short);
    assert_eq!(short.a_us("fixed", Stat::P50), Some(16_000));
    assert_eq!(short.a_us("errors", Stat::P50), Some(14_000));
    assert_eq!(short.body_a_us("fixed", Stat::P50), Some(17_000));
    assert_eq!(short.body_a_us("errors", Stat::P50), Some(14_000));
    assert_eq!(short.b_ms(), 20);
    assert_eq!(short.rate_rel(), 0.005);
}

fn arrival_log(total: u64) -> CaseLog {
    let base = Instant::now();
    CaseLog {
        records: (0..total).map(|i| rec(base, i * 5, 10_000, 200)).collect(),
        overflowed: false,
    }
}

#[test]
fn special_rows_carry_reference_and_source() {
    let log = arrival_log(201);
    let mut r = report(201, 0, json!({ "200": 201 }), Some(stats_all(10_000)));
    r["summary"]["rps"] = json!(201.0);
    let v = items(compare_case(&spec("arrival"), &log, &one(r), &tol()));
    for label in ["상태 코드 합계 = 요청 수", "초별 합계 = 요청 수"] {
        let it = find(&v, label);
        assert_eq!(
            (it.reference, it.measured_by),
            (Reference::HandicapTotal, Source::Handicap),
            "{label}"
        );
    }
    let mid = find(&v, "본문 도중 끊김");
    assert_eq!(
        (mid.reference, mid.measured_by),
        (Reference::Expected, Source::TruthServer)
    );
    assert_eq!(
        (mid.truth, mid.measured, mid.verdict),
        (0.0, 0.0, Verdict::Match)
    );
    let dropped = find(&v, "보내지 못한 도착");
    assert_eq!(
        (dropped.reference, dropped.measured_by),
        (Reference::Expected, Source::Handicap)
    );
    assert_eq!((dropped.truth, dropped.measured), (0.0, 0.0));
    for label in [
        "요청 수",
        "상태 코드 200",
        "오류 수",
        "응답 시간 표본 수",
        "본문까지 표본 수",
        "헤더까지 표본 수",
        "본문까지 p50",
        "헤더까지 p50",
        "초당 요청 수",
    ] {
        let it = find(&v, label);
        assert_eq!(
            (it.reference, it.measured_by),
            (Reference::TruthServer, Source::Handicap),
            "{label}"
        );
    }
    let same = find(&v, "본문까지 스텝 통계 = 요약 통계");
    assert_eq!(
        (same.reference, same.measured_by),
        (Reference::Expected, Source::Handicap)
    );
    assert_eq!(same.unit, Unit::Count);
    assert_eq!(
        (same.truth, same.measured, same.verdict),
        (0.0, 0.0, Verdict::Match)
    );
}

#[test]
fn mid_body_close_count_is_mismatch() {
    let mut log = log_of(10, 20_000, 200);
    log.records[4].ending = Ending::ClosedDuringBody;
    let r = report(10, 0, json!({ "200": 9 }), Some(stats_all(20_000)));
    let v = items(compare_case(&spec("fixed"), &log, &one(r), &tol()));
    let mid = find(&v, "본문 도중 끊김");
    assert_eq!(
        (mid.truth, mid.measured, mid.verdict),
        (0.0, 1.0, Verdict::Mismatch)
    );
    assert_eq!(mid.measured_by, Source::TruthServer);
}

#[test]
fn empty_sums_are_positive_zero() {
    let log = log_of(10, 20_000, 200);
    let mut r = report(10, 0, json!({}), Some(stats_all(20_000)));
    r["windows"] = json!([]);
    let v = items(compare_case(&spec("fixed"), &log, &one(r), &tol()));
    for label in [
        "상태 코드 합계 = 요청 수",
        "초별 합계 = 요청 수",
        "응답 시간 표본 수",
    ] {
        let it = find(&v, label);
        assert_eq!(it.measured.to_bits(), 0.0_f64.to_bits(), "{label}");
        assert_eq!(it.verdict, Verdict::Mismatch, "{label}");
    }
}

#[test]
fn long_non_numeric_status_key_label_is_cut_and_cleaned() {
    let log = log_of(10, 20_000, 200);
    let long = format!("{}{}\n", "가".repeat(20), "x".repeat(20));
    let mut dist = serde_json::Map::new();
    dist.insert("200".to_string(), json!(10));
    dist.insert(long, json!(3));
    dist.insert("ab\ncd\te".to_string(), json!(1));
    let r = report(10, 0, Value::Object(dist), Some(stats_all(20_000)));
    let v = items(compare_case(&spec("fixed"), &log, &one(r), &tol()));
    let it = find(&v, &format!("상태 코드 {}", "가".repeat(16)));
    assert_eq!(
        (it.truth, it.measured, it.verdict),
        (0.0, 3.0, Verdict::Mismatch)
    );
    let it = find(&v, "상태 코드 ab?cd?e");
    assert_eq!(
        (it.truth, it.measured, it.verdict),
        (0.0, 1.0, Verdict::Mismatch)
    );
    assert!(v.iter().all(|i| !i.label.chars().any(char::is_control)));
    assert_eq!(find(&v, "상태 코드 200").verdict, Verdict::Match);
}

#[test]
fn absent_status_distribution_reads_as_missing() {
    let log = log_of(10, 20_000, 200);
    let mut absent = report(10, 0, json!({ "200": 10 }), Some(stats_all(20_000)));
    absent
        .as_object_mut()
        .unwrap()
        .remove("status_distribution");
    let null = report(10, 0, Value::Null, Some(stats_all(20_000)));
    for r in [absent, null] {
        let v = items(compare_case(&spec("fixed"), &log, &one(r), &tol()));
        let c = find(&v, "상태 코드 200");
        assert!(c.measured.is_nan());
        assert_eq!(c.verdict, Verdict::Mismatch);
    }

    // 있는 분포에 없는 코드는 0건으로 센다.
    let mut log = log_of(10, 20_000, 200);
    log.records[0].status = 500;
    let r = report(10, 1, json!({ "200": 10 }), Some(stats_all(20_000)));
    let v = items(compare_case(&spec("fixed"), &log, &one(r), &tol()));
    let c = find(&v, "상태 코드 500");
    assert_eq!(
        (c.truth, c.measured, c.verdict),
        (1.0, 0.0, Verdict::Mismatch)
    );
}

const STAT_LABELS: [&str; 7] = ["최소", "평균", "p50", "p90", "p95", "p99", "최대"];

/// 헤더까지 `head_us`, 본문 마지막 조각까지 `head_us + body_us`인 요청 `n`개.
fn two_basis_log(n: u64, head_us: u64, body_us: u64) -> CaseLog {
    let base = Instant::now();
    let records = (0..n)
        .map(|i| {
            let mut r = rec(base, i, head_us, 200);
            r.t_last = r.t_head.map(|h| h + Duration::from_micros(body_us));
            r
        })
        .collect();
    CaseLog {
        records,
        overflowed: false,
    }
}

/// 요약 통계 = `summary`, 스텝별 헤더까지 = `header`, 스텝별 본문까지 = `body_step`.
fn two_basis_report(n: u64, header: Value, summary: Value, body_step: Value) -> Value {
    let mut r = report(n, 0, json!({ "200": n }), Some(summary));
    r["latency_basis"]["steps"][0]["header"] = basis_side(Some(&header), n);
    r["latency_basis"]["steps"][0]["body"] = basis_side(Some(&body_step), n);
    r
}

#[test]
fn body_rows_read_summary_and_header_rows_read_steps() {
    let log = two_basis_log(100, 10_000, 300_000);
    let r = two_basis_report(
        100,
        stats_all(10_000),
        stats_all(310_000),
        stats_all(310_000),
    );
    let v = items(compare_case(&spec("fixed"), &log, &one(r), &tol()));
    for st in STAT_LABELS {
        let b = find(&v, &format!("본문까지 {st}"));
        assert_eq!(
            (b.truth, b.measured, b.verdict),
            (310_000.0, 310_000.0, Verdict::Match),
            "본문까지 {st}"
        );
        assert_eq!(b.unit, Unit::Micros);
        assert_eq!(
            (b.reference, b.measured_by),
            (Reference::TruthServer, Source::Handicap)
        );
        let h = find(&v, &format!("헤더까지 {st}"));
        assert_eq!(
            (h.truth, h.measured, h.verdict),
            (10_000.0, 10_000.0, Verdict::Match),
            "헤더까지 {st}"
        );
        assert_eq!(
            (h.reference, h.measured_by),
            (Reference::TruthServer, Source::Handicap)
        );
    }
    let b = find(&v, "본문까지 p50");
    assert_eq!(b.lower, Some(-311.0));
    assert_eq!(b.upper, Some(2_310.0));
    let h = find(&v, "헤더까지 p50");
    assert_eq!(h.lower, Some(-11.0));
    assert_eq!(h.upper, Some(2_010.0));

    // 요약이 헤더까지 값이면 본문까지 행이 아래 한계에 걸리고, 스텝 본문까지와 요약이 일곱 칸 모두 다르다.
    let r = two_basis_report(
        100,
        stats_all(10_000),
        stats_all(10_000),
        stats_all(310_000),
    );
    let v = items(compare_case(&spec("fixed"), &log, &one(r), &tol()));
    assert_eq!(find(&v, "본문까지 p50").verdict, Verdict::Mismatch);
    assert_eq!(find(&v, "본문까지 p50").measured, 10_000.0);
    assert_eq!(find(&v, "헤더까지 p50").verdict, Verdict::Match);
    let same = find(&v, "본문까지 스텝 통계 = 요약 통계");
    assert_eq!(
        (same.truth, same.measured, same.verdict),
        (0.0, 7.0, Verdict::Mismatch)
    );

    // 스텝별 헤더까지가 본문까지 값이면 헤더까지 행이 위 한계에 걸린다.
    let r = two_basis_report(
        100,
        stats_all(310_000),
        stats_all(310_000),
        stats_all(310_000),
    );
    let v = items(compare_case(&spec("fixed"), &log, &one(r), &tol()));
    assert_eq!(find(&v, "헤더까지 p50").verdict, Verdict::Mismatch);
    assert_eq!(find(&v, "헤더까지 p50").measured, 310_000.0);
    assert_eq!(find(&v, "본문까지 p50").verdict, Verdict::Match);
}

#[test]
fn basis_rows_order() {
    let log = two_basis_log(100, 10_000, 300_000);
    let r = two_basis_report(
        100,
        stats_all(10_000),
        stats_all(310_000),
        stats_all(310_000),
    );
    let v = items(compare_case(&spec("fixed"), &log, &one(r), &tol()));
    let pos = |l: &str| v.iter().position(|i| i.label == l).unwrap();
    let order = [
        "응답 시간 표본 수",
        "본문까지 표본 수",
        "헤더까지 표본 수",
        "본문까지 최소",
        "본문까지 최대",
        "헤더까지 최소",
        "헤더까지 최대",
        "본문까지 스텝 통계 = 요약 통계",
    ];
    for w in order.windows(2) {
        assert!(pos(w[0]) < pos(w[1]), "{} < {}", w[0], w[1]);
    }
}

#[test]
fn basis_counts_each_match_truth() {
    let log = two_basis_log(100, 10_000, 300_000);
    let base = two_basis_report(
        100,
        stats_all(10_000),
        stats_all(310_000),
        stats_all(310_000),
    );
    let v = items(compare_case(
        &spec("fixed"),
        &log,
        &one(base.clone()),
        &tol(),
    ));
    for label in ["본문까지 표본 수", "헤더까지 표본 수"] {
        let c = find(&v, label);
        assert_eq!(c.unit, Unit::Count);
        assert_eq!((c.lower, c.upper), (Some(0.0), Some(0.0)));
        assert_eq!(
            (c.truth, c.measured, c.verdict),
            (100.0, 100.0, Verdict::Match),
            "{label}"
        );
    }

    let mut r = base.clone();
    r["latency_basis"]["steps"][0]["body"]["count"] = json!(99);
    let v = items(compare_case(&spec("fixed"), &log, &one(r), &tol()));
    let c = find(&v, "본문까지 표본 수");
    assert_eq!(
        (c.truth, c.measured, c.verdict),
        (100.0, 99.0, Verdict::Mismatch)
    );
    assert_eq!(find(&v, "헤더까지 표본 수").verdict, Verdict::Match);

    let mut r = base;
    r["latency_basis"]["steps"][0]["header"]["count"] = json!(101);
    let v = items(compare_case(&spec("fixed"), &log, &one(r), &tol()));
    let c = find(&v, "헤더까지 표본 수");
    assert_eq!(
        (c.truth, c.measured, c.verdict),
        (100.0, 101.0, Verdict::Mismatch)
    );
    assert_eq!(find(&v, "본문까지 표본 수").verdict, Verdict::Match);
}

/// 정답 본문까지 표본은 `t_last`가 있는 기록만.
#[test]
fn body_truth_needs_t_last() {
    let mut log = two_basis_log(100, 10_000, 300_000);
    log.records[0].t_last = None;
    let r = two_basis_report(
        100,
        stats_all(10_000),
        stats_all(310_000),
        stats_all(310_000),
    );
    let v = items(compare_case(&spec("fixed"), &log, &one(r), &tol()));
    let c = find(&v, "본문까지 표본 수");
    assert_eq!(
        (c.truth, c.measured, c.verdict),
        (99.0, 100.0, Verdict::Mismatch)
    );
    assert_eq!(find(&v, "헤더까지 표본 수").truth, 100.0);
}

#[test]
fn missing_basis_steps_is_exec_failure() {
    let log = log_of(10, 20_000, 200);
    let base = report(10, 0, json!({ "200": 10 }), Some(stats_all(20_000)));
    let mut no_block = base.clone();
    no_block.as_object_mut().unwrap().remove("latency_basis");
    let mut null_block = base.clone();
    null_block["latency_basis"] = Value::Null;
    let mut no_steps = base.clone();
    no_steps["latency_basis"]
        .as_object_mut()
        .unwrap()
        .remove("steps");
    let mut null_steps = base.clone();
    null_steps["latency_basis"]["steps"] = Value::Null;
    for r in [no_block, null_block, no_steps, null_steps] {
        match compare_case(&spec("fixed"), &log, &one(r), &tol()) {
            CaseOutcome::ExecFailed(m) => {
                assert_eq!(
                    m,
                    "리포트에 스텝별 두 기준 응답 시간(latency_basis.steps)이 없음"
                )
            }
            CaseOutcome::Compared(_) => panic!("실행 실패여야 함"),
            CaseOutcome::Skipped(m) => panic!("돌리지 않음 — {m}"),
        }
    }

    let mut header_run = base;
    header_run["latency_basis"]["selected"] = json!("header");
    match compare_case(&spec("fixed"), &log, &one(header_run), &tol()) {
        CaseOutcome::ExecFailed(m) => assert_eq!(m, "리포트의 응답 시간 기준이 본문까지가 아님"),
        CaseOutcome::Compared(_) => panic!("실행 실패여야 함"),
        CaseOutcome::Skipped(m) => panic!("돌리지 않음 — {m}"),
    }
}

/// 한 표본에만 블록이 없어도 실행 실패다.
#[test]
fn missing_basis_steps_in_one_sample_is_exec_failure() {
    let log = log_of(10, 30_000, 200);
    let mut reports = BTreeMap::new();
    for name in ["passed", "failed", "all"] {
        let mut r = report(10, 0, json!({ "200": 10 }), Some(stats_all(30_000)));
        if name == "failed" {
            set_n(&mut r, 0);
            r.as_object_mut().unwrap().remove("latency_basis");
        }
        reports.insert(name.to_string(), r);
    }
    match compare_case(&spec("errors"), &log, &reports, &tol()) {
        CaseOutcome::ExecFailed(m) => {
            assert_eq!(
                m,
                "리포트에 스텝별 두 기준 응답 시간(latency_basis.steps)이 없음"
            )
        }
        CaseOutcome::Compared(_) => panic!("실행 실패여야 함"),
        CaseOutcome::Skipped(m) => panic!("돌리지 않음 — {m}"),
    }
}

/// 스텝 줄이 없으면 두 기준 행이 값 없음(NaN)으로 불일치다.
#[test]
fn basis_step_absent_reads_as_missing() {
    let log = log_of(10, 20_000, 200);
    let mut empty = report(10, 0, json!({ "200": 10 }), Some(stats_all(20_000)));
    empty["latency_basis"]["steps"] = json!([]);
    let mut other_step = report(10, 0, json!({ "200": 10 }), Some(stats_all(20_000)));
    other_step["latency_basis"]["steps"][0]["step_id"] = json!("01HX0000000000000000000002");
    for r in [empty, other_step] {
        let v = items(compare_case(&spec("fixed"), &log, &one(r), &tol()));
        for label in ["본문까지 표본 수", "헤더까지 표본 수"] {
            let c = find(&v, label);
            assert!(c.measured.is_nan(), "{label}");
            assert_eq!(c.verdict, Verdict::Mismatch, "{label}");
        }
        let h = find(&v, "헤더까지 응답 시간 통계");
        assert!(h.measured.is_nan());
        assert_eq!(h.verdict, Verdict::Mismatch);
        assert_eq!(
            h.note.as_deref(),
            Some("리포트에 스텝별 헤더까지 통계가 없음(정답 서버 칸은 p50)")
        );
        assert!(v.iter().all(|i| i.label != "헤더까지 최소"));
        assert_eq!(find(&v, "본문까지 p50").verdict, Verdict::Match);
        let same = find(&v, "본문까지 스텝 통계 = 요약 통계");
        assert!(same.measured.is_nan());
        assert_eq!(same.verdict, Verdict::Mismatch);
    }
}

/// 한쪽이 null(표본 없음)이면 그쪽 표본 수는 0으로 읽는다.
#[test]
fn null_basis_side_counts_zero() {
    let log = log_of(10, 20_000, 200);
    let mut r = report(10, 0, json!({ "200": 10 }), Some(stats_all(20_000)));
    r["latency_basis"]["steps"][0]["header"] = Value::Null;
    let v = items(compare_case(&spec("fixed"), &log, &one(r), &tol()));
    let c = find(&v, "헤더까지 표본 수");
    assert_eq!(
        (c.truth, c.measured, c.verdict),
        (10.0, 0.0, Verdict::Mismatch)
    );
    assert_eq!(
        find(&v, "헤더까지 응답 시간 통계").verdict,
        Verdict::Mismatch
    );

    // 정답 표본도 없으면 일치이고 통계 행은 없다.
    let log = closed_log(10);
    let r = report(10, 10, json!({ "0": 10 }), None);
    let v = items(compare_case(&spec("fixed"), &log, &one(r), &tol()));
    for label in ["본문까지 표본 수", "헤더까지 표본 수"] {
        let c = find(&v, label);
        assert_eq!((c.truth, c.measured, c.verdict), (0.0, 0.0, Verdict::Match));
    }
    assert!(
        v.iter()
            .all(|i| i.label != "헤더까지 응답 시간 통계" && i.label != "헤더까지 최소")
    );
    let same = find(&v, "본문까지 스텝 통계 = 요약 통계");
    assert_eq!((same.measured, same.verdict), (0.0, Verdict::Match));
}

#[test]
fn body_step_must_equal_summary() {
    let log = log_of(10, 20_000, 200);
    let mut r = report(10, 0, json!({ "200": 10 }), Some(stats_all(20_000)));
    r["latency_basis"]["steps"][0]["body"]["p99_us"] = json!(20_001);
    let v = items(compare_case(&spec("fixed"), &log, &one(r), &tol()));
    let same = find(&v, "본문까지 스텝 통계 = 요약 통계");
    assert_eq!(
        (same.truth, same.measured, same.verdict),
        (0.0, 1.0, Verdict::Mismatch)
    );
    assert_eq!(same.note.as_deref(), Some("다른 칸: p99"));

    // 한쪽에 칸이 없으면 다른 칸으로 센다.
    let mut r = report(10, 0, json!({ "200": 10 }), Some(stats_all(20_000)));
    r["latency_basis"]["steps"][0]["body"]
        .as_object_mut()
        .unwrap()
        .remove("max_us");
    r["summary"]["stats"]["min_us"] = json!(19_000);
    let v = items(compare_case(&spec("fixed"), &log, &one(r), &tol()));
    let same = find(&v, "본문까지 스텝 통계 = 요약 통계");
    assert_eq!((same.measured, same.verdict), (2.0, Verdict::Mismatch));
    assert_eq!(same.note.as_deref(), Some("다른 칸: 최소, 최대"));

    // 스텝 본문까지만 null이면 값 없음.
    let mut r = report(10, 0, json!({ "200": 10 }), Some(stats_all(20_000)));
    r["latency_basis"]["steps"][0]["body"] = Value::Null;
    let v = items(compare_case(&spec("fixed"), &log, &one(r), &tol()));
    let same = find(&v, "본문까지 스텝 통계 = 요약 통계");
    assert!(same.measured.is_nan());
    assert_eq!(same.verdict, Verdict::Mismatch);
}

#[test]
fn body_rows_follow_gating_and_lower_only() {
    let base = Instant::now();
    let records: Vec<Record> = (0..100)
        .map(|i| {
            let mut r = rec(base, i, 20_000, 200);
            r.first_on_conn = true;
            r
        })
        .collect();
    let log = CaseLog {
        records,
        overflowed: false,
    };
    let r = report(100, 0, json!({ "200": 100 }), Some(stats_all(20_000)));
    let v = items(compare_case(&spec("fixed"), &log, &one(r), &tol()));
    for basis in ["본문까지", "헤더까지"] {
        let p90 = find(&v, &format!("{basis} p90"));
        assert_eq!(p90.upper, None, "{basis}");
        assert_eq!(
            p90.note.as_deref(),
            Some("위쪽은 판정하지 않음(새 연결 요청 포함)")
        );
        assert_eq!(find(&v, &format!("{basis} 최대")).upper, None);
    }

    let log = log_of(100, 20_000, 200);
    let r = report(100, 0, json!({ "200": 100 }), Some(stats_all(2_000_000)));
    let v = items(compare_case(&spec("timeout"), &log, &one(r), &tol()));
    for basis in ["본문까지", "헤더까지"] {
        let p50 = find(&v, &format!("{basis} p50"));
        assert_eq!(p50.upper, None, "{basis}");
        assert_eq!(p50.verdict, Verdict::Match, "{basis}");
    }
    let r = report(100, 0, json!({ "200": 100 }), Some(stats_all(19_000)));
    let v = items(compare_case(&spec("timeout"), &log, &one(r), &tol()));
    for basis in ["본문까지", "헤더까지"] {
        assert_eq!(
            find(&v, &format!("{basis} p50")).verdict,
            Verdict::Mismatch,
            "{basis}"
        );
    }
}

/// 본문까지 행의 위쪽은 본문까지 표(`body_a_us`)를 쓴다.
#[test]
fn body_rows_use_body_table() {
    let log = log_of(100, 20_000, 200);
    let short = Tolerances::for_os("macos", Suite::Short);
    let r = report(100, 0, json!({ "200": 100 }), Some(stats_all(20_000)));
    let v = items(compare_case(&spec("fixed"), &log, &one(r), &short));
    let b = find(&v, "본문까지 p50");
    let h = find(&v, "헤더까지 p50");
    assert_eq!(
        b.upper,
        Some(short.body_a_us("fixed", Stat::P50).unwrap() as f64 + 20.0)
    );
    assert_eq!(
        h.upper,
        Some(short.a_us("fixed", Stat::P50).unwrap() as f64 + 20.0)
    );
}

#[test]
fn sample_prefixes_apply_to_basis_rows() {
    let base = Instant::now();
    let mut records = Vec::new();
    for i in 0..30 {
        records.push(rec(base, i, 30_000, 200));
    }
    for i in 30..40 {
        records.push(rec(base, i, 2_000, 500));
    }
    let log = CaseLog {
        records,
        overflowed: false,
    };
    let mut reports = BTreeMap::new();
    for (name, v, n) in [
        ("passed", 30_000, 30),
        ("failed", 2_000, 10),
        ("all", 30_000, 40),
    ] {
        let mut r = report(40, 10, json!({ "200": 30, "500": 10 }), Some(stats_all(v)));
        set_n(&mut r, n);
        reports.insert(name.to_string(), r);
    }
    let v = items(compare_case(&spec("errors"), &log, &reports, &tol()));
    for (prefix, truth, n) in [
        ("통과한 요청 ", 30_000.0, 30.0),
        ("실패한 요청 ", 2_000.0, 10.0),
        ("모든 요청 ", 30_000.0, 40.0),
    ] {
        for basis in ["본문까지", "헤더까지"] {
            let p = find(&v, &format!("{prefix}{basis} p50"));
            assert_eq!((p.truth, p.verdict), (truth, Verdict::Match));
            let c = find(&v, &format!("{prefix}{basis} 표본 수"));
            assert_eq!((c.truth, c.measured, c.verdict), (n, n, Verdict::Match));
        }
        let same = find(&v, &format!("{prefix}본문까지 스텝 통계 = 요약 통계"));
        assert_eq!(same.verdict, Verdict::Match);
    }
}

const T0: u64 = 1_700_000_000_000_000;

fn seconds_spec(latency: LatencyMode) -> CaseSpec {
    let mut s = spec("fixed");
    s.seconds = true;
    s.latency = latency;
    s
}

fn sec_tol() -> Tolerances {
    Tolerances::uniform(2_000, 20, 0.005)
}

fn default_status(_sec: usize, k: usize) -> u16 {
    if k % 20 == 0 { 500 } else { 200 }
}

/// 초마다 `counts[s]`건(초 안 200ms부터 5ms 간격, 지연 `head_us`)의 정답 서버 기록과 그에 꼭 맞는 리포트.
fn build_seconds(
    head_us: u64,
    counts: &[usize],
    sample: &str,
    status: &dyn Fn(usize, usize) -> u16,
) -> (CaseLog, Value) {
    let base = Instant::now();
    let mut records = Vec::new();
    let mut windows = Vec::new();
    let (mut total, mut total_errors) = (0u64, 0u64);
    let mut dist: BTreeMap<String, u64> = BTreeMap::new();
    for (s, &c) in counts.iter().enumerate() {
        let mut codes: BTreeMap<String, u64> = BTreeMap::new();
        let (mut errors, mut n) = (0u64, 0u64);
        for k in 0..c {
            let st = status(s, k);
            let read = T0 + s as u64 * 1_000_000 + 200_000 + k as u64 * 5_000;
            let sent = read + head_us;
            let mut r = rec(base, records.len() as u64, head_us, st);
            r.wall_read_us = read;
            r.wall_sent_us = Some(sent);
            r.wall_after_us = Some(sent + 100);
            records.push(r);
            *codes.entry(st.to_string()).or_default() += 1;
            *dist.entry(st.to_string()).or_default() += 1;
            if st >= 400 {
                errors += 1;
            }
            if sample == "all" || st < 400 {
                n += 1;
            }
        }
        total += c as u64;
        total_errors += errors;
        let mut w = json!({
            "ts_second": T0 / 1_000_000 + s as u64, "step_id": STEP_ID,
            "count": c, "error_count": errors, "status_counts": codes,
            "p50_ms": head_us / 1000, "p95_ms": head_us / 1000, "p99_ms": head_us / 1000, "n": n
        });
        if n > 0 {
            w["mean_us"] = json!(head_us);
        }
        windows.push(w);
    }
    let mut r = report(total, total_errors, json!(dist), Some(stats_all(head_us)));
    r["windows"] = Value::Array(windows);
    r["sample"]["selected"] = json!(sample);
    (
        CaseLog {
            records,
            overflowed: false,
        },
        r,
    )
}

fn standard() -> (CaseLog, Value) {
    build_seconds(10_000, &[120; 12], "all", &default_status)
}

fn sec_items(o: CaseOutcome) -> Vec<Item> {
    items(o)
        .into_iter()
        .filter(|i| i.section.as_deref() == Some(SECTION_SECONDS))
        .collect()
}

fn run_sec(s: &CaseSpec, log: &CaseLog, r: Value) -> Vec<Item> {
    sec_items(compare_case(s, log, &one(r), &sec_tol()))
}

const SEC_LABELS: [&str; 9] = [
    "요청이 있는 초 수",
    "요청 수가 다른 초",
    "오류 수가 다른 초",
    "상태 코드별 수가 다른 초",
    "응답 시간 표본 수가 다른 초",
    "초별 평균: 한계를 넘은 초",
    "초별 p50: 한계를 넘은 초",
    "초별 p95: 한계를 넘은 초",
    "초별 p99: 한계를 넘은 초",
];

#[test]
fn seconds_all_match() {
    let (log, r) = standard();
    let v = run_sec(&seconds_spec(LatencyMode::Judged), &log, r);
    assert_eq!(
        v.iter().map(|i| i.label.as_str()).collect::<Vec<_>>(),
        SEC_LABELS
    );
    for i in &v {
        assert_eq!(i.verdict, Verdict::Match, "{}: {:?}", i.label, i.note);
    }
    assert_eq!((v[0].truth, v[0].measured), (12.0, 12.0));
    for i in &v[1..5] {
        assert!(
            i.note.as_deref().is_some_and(|n| n.starts_with("초 12개")),
            "{:?}",
            i.note
        );
    }
}

#[test]
fn seconds_off_adds_no_rows() {
    let (log, r) = standard();
    let mut s = seconds_spec(LatencyMode::Judged);
    s.seconds = false;
    assert!(run_sec(&s, &log, r.clone()).is_empty());
    assert!(second_rows(&s, &log, &one(r)).is_none());
}

#[test]
fn second_shifted_record_is_mismatch() {
    let (mut log, r) = standard();
    let rec = &mut log.records[3 * 120 + 7];
    rec.wall_sent_us = rec.wall_sent_us.map(|v| v + 1_000_000);
    rec.wall_after_us = rec.wall_after_us.map(|v| v + 1_000_000);
    let v = run_sec(&seconds_spec(LatencyMode::Judged), &log, r);
    let row = find(&v, "요청 수가 다른 초");
    assert_eq!(row.verdict, Verdict::Mismatch);
    assert_eq!(row.measured, 2.0);
}

#[test]
fn second_mean_times_ten_is_mismatch() {
    let (log, mut r) = standard();
    r["windows"][4]["mean_us"] = json!(100_000);
    let v = run_sec(&seconds_spec(LatencyMode::Judged), &log, r);
    let row = find(&v, "초별 평균: 한계를 넘은 초");
    assert_eq!(row.verdict, Verdict::Mismatch);
    assert_eq!(row.measured, 1.0);
    assert_eq!(find(&v, "초별 p50: 한계를 넘은 초").verdict, Verdict::Match);
}

#[test]
fn second_mean_truth_is_capped_at_60_seconds() {
    let (mut log, mut r) = standard();
    let long = &mut log.records[4 * 120 + 1];
    let at = long.t_read + Duration::from_micros(61_000_000);
    long.t_head = Some(at);
    long.t_last = Some(at);
    r["windows"][4]["mean_us"] = json!(509_917);
    let v = run_sec(&seconds_spec(LatencyMode::Judged), &log, r);
    let row = find(&v, "초별 평균: 한계를 넘은 초");
    assert_eq!(row.verdict, Verdict::Match, "{:?}", row.note);
}

#[test]
fn second_p95_floor_is_within_lower() {
    let (log, r) = build_seconds(10_900, &[120; 12], "all", &default_status);
    let v = run_sec(&seconds_spec(LatencyMode::Judged), &log, r);
    for i in &v {
        assert_eq!(i.verdict, Verdict::Match, "{}: {:?}", i.label, i.note);
    }
    let note = find(&v, "초별 p50: 한계를 넘은 초").note.clone().unwrap();
    assert!(note.contains("가장 큰 차이 −0.900ms(초 0)"), "{note}");
}

#[test]
fn lower_only_under_no_table_still_notes_no_table() {
    let (log, r) = standard();
    let t = Tolerances::for_os("macos", Suite::Full);
    for mode in [LatencyMode::Judged, LatencyMode::LowerOnly] {
        let v = sec_items(compare_case(&seconds_spec(mode), &log, &one(r.clone()), &t));
        for i in &v[5..] {
            let note = i.note.as_deref().unwrap();
            let want = if i.label.starts_with("초별 p99") {
                SECOND_P99_NOTE
            } else {
                NO_TABLE_NOTE
            };
            assert!(note.ends_with(want), "{}: {note}", i.label);
        }
    }
}

#[test]
fn second_rows_empty_log_is_none() {
    let (_, r) = standard();
    let empty = CaseLog::default();
    assert!(second_rows(&seconds_spec(LatencyMode::Judged), &empty, &one(r.clone())).is_none());
    let (log, mut r) = standard();
    r.as_object_mut().unwrap().remove("sample");
    assert!(second_rows(&seconds_spec(LatencyMode::Judged), &log, &one(r)).is_none());
}

#[test]
fn edge_margin_accepts_range_ends() {
    assert_eq!(sec_tol().with_edge_margin_ms(1).edge_margin_ms(), 1);
    assert_eq!(sec_tol().with_edge_margin_ms(250).edge_margin_ms(), 250);
}

#[test]
#[should_panic]
fn edge_margin_rejects_zero() {
    let _ = sec_tol().with_edge_margin_ms(0);
}

#[test]
#[should_panic]
fn edge_margin_rejects_251() {
    let _ = sec_tol().with_edge_margin_ms(251);
}

#[test]
fn windows_missing_is_mismatch() {
    let (log, mut r) = standard();
    r.as_object_mut().unwrap().remove("windows");
    let v = run_sec(&seconds_spec(LatencyMode::Judged), &log, r);
    assert_eq!(
        v.iter().map(|i| i.label.as_str()).collect::<Vec<_>>(),
        SEC_LABELS
    );
    for i in &v {
        assert_eq!(i.verdict, Verdict::Mismatch, "{}", i.label);
        assert!(i.measured.is_nan(), "{}", i.label);
    }
}

#[test]
fn two_rows_in_a_second() {
    let (log, mut r) = standard();
    let half = json!({
        "ts_second": T0 / 1_000_000 + 3, "step_id": STEP_ID, "count": 60, "error_count": 3,
        "status_counts": {"200": 57, "500": 3}, "p50_ms": 10, "p95_ms": 10, "p99_ms": 10,
        "n": 60, "mean_us": 10_000
    });
    r["windows"][3] = half.clone();
    r["windows"].as_array_mut().unwrap().push(half);
    let v = run_sec(&seconds_spec(LatencyMode::Judged), &log, r);
    for label in &SEC_LABELS[..5] {
        assert_eq!(find(&v, label).verdict, Verdict::Match, "{label}");
    }
    for label in &SEC_LABELS[5..] {
        let i = find(&v, label);
        assert_eq!((i.verdict, i.measured), (Verdict::Mismatch, 1.0), "{label}");
    }
}

#[test]
fn second_with_no_passed_sample() {
    let all_500 = |s: usize, k: usize| if s == 5 { 500 } else { default_status(s, k) };
    let (log, r) = build_seconds(10_000, &[120; 12], "passed", &all_500);
    assert!(r["windows"][5].get("mean_us").is_none());
    assert_eq!(r["windows"][5]["n"], json!(0));
    let v = run_sec(&seconds_spec(LatencyMode::Judged), &log, r);
    for i in &v {
        assert_eq!(i.verdict, Verdict::Match, "{}: {:?}", i.label, i.note);
    }
}

#[test]
fn few_upper_seconds_is_mismatch() {
    let mut counts = [120usize; 12];
    counts[..3].fill(50);
    let (log, r) = build_seconds(10_000, &counts, "all", &default_status);
    let v = run_sec(&seconds_spec(LatencyMode::Judged), &log, r.clone());
    let mean = find(&v, "초별 평균: 한계를 넘은 초");
    assert_eq!(mean.verdict, Verdict::Mismatch);
    assert_eq!(mean.measured, 0.0);
    assert!(
        mean.note
            .as_deref()
            .is_some_and(|n| n.ends_with("위쪽까지 판정한 초가 10개 미만")),
        "{:?}",
        mean.note
    );
    let v = run_sec(&seconds_spec(LatencyMode::LowerOnly), &log, r);
    for i in &v {
        assert_eq!(i.verdict, Verdict::Match, "{}: {:?}", i.label, i.note);
    }
}

#[test]
fn new_conn_second_upper_not_judged() {
    let (mut log, mut r) = standard();
    log.records[5 * 120 + 3].first_on_conn = true;
    r["windows"][5]["mean_us"] = json!(60_000);
    let v = run_sec(&seconds_spec(LatencyMode::Judged), &log, r);
    let mean = find(&v, "초별 평균: 한계를 넘은 초");
    assert_eq!(mean.verdict, Verdict::Match, "{:?}", mean.note);
}

#[test]
fn off_zone_is_exec_failed() {
    let (mut log, r) = standard();
    let rec = &mut log.records[2 * 120 + 1];
    rec.wall_sent_us = Some(T0 + 2_000_000 + 950_000);
    rec.wall_after_us = Some(T0 + 2_000_000 + 950_100);
    match compare_case(
        &seconds_spec(LatencyMode::Judged),
        &log,
        &one(r),
        &sec_tol().with_edge_margin_ms(100),
    ) {
        CaseOutcome::ExecFailed(m) => assert_eq!(m, OFF_ZONE_REASON),
        _ => panic!("실행 실패가 아님"),
    }
}

#[test]
fn second_rows_have_no_absolute_time() {
    let (log, r) = standard();
    let v = second_rows(&seconds_spec(LatencyMode::Judged), &log, &one(r)).expect("rows");
    let text = v.to_string();
    assert!(!text.contains("1700000000"), "{text}");
    assert_eq!(v[0]["sec"], json!(0));
    assert_eq!(v.as_array().unwrap().len(), 12);
    assert_eq!(v[0]["truth"]["count"], json!(120));
    assert_eq!(v[0]["handicap"]["rows"], json!(1));
}

#[test]
fn second_latency_rows_use_seconds_unit() {
    let (log, r) = standard();
    let v = run_sec(&seconds_spec(LatencyMode::Judged), &log, r);
    for i in &v[..5] {
        assert_eq!(i.unit, Unit::Count, "{}", i.label);
    }
    for i in &v[5..] {
        assert_eq!(i.unit, Unit::Seconds, "{}", i.label);
    }
}

fn spread_reports(stdev: Option<u64>) -> (CaseLog, BTreeMap<String, Value>) {
    let mut log = None;
    let mut reports = BTreeMap::new();
    for name in ["passed", "failed", "all"] {
        let (l, mut r) = build_seconds(10_000, &[120; 12], name, &default_status);
        match stdev {
            Some(v) => r["summary"]["stats"]["stdev_us"] = json!(v),
            None => {
                r["summary"]["stats"]
                    .as_object_mut()
                    .unwrap()
                    .remove("stdev_us");
            }
        }
        log.get_or_insert(l);
        reports.insert(name.to_string(), r);
    }
    (log.unwrap(), reports)
}

fn halves(log: &mut CaseLog) {
    for (i, r) in log.records.iter_mut().enumerate() {
        let us = if i % 2 == 0 { 10_000 } else { 30_000 };
        let t = r.t_read + Duration::from_micros(us);
        r.t_head = Some(t);
        r.t_last = Some(t);
    }
}

fn spread_items(
    spec: &CaseSpec,
    log: &CaseLog,
    reports: &BTreeMap<String, Value>,
    t: &Tolerances,
) -> Vec<Item> {
    items(compare_case(spec, log, reports, t))
}

const STDEV_ALL: &str = "모든 요청 본문까지 표준편차";

#[test]
fn stdev_matches() {
    let (log, reports) = spread_reports(Some(0));
    let v = spread_items(&spread_case(20, 20), &log, &reports, &sec_tol());
    let i = find(&v, "통과한 요청 본문까지 표준편차");
    assert_eq!(i.verdict, Verdict::Match);
    assert_eq!((i.truth, i.measured, i.unit), (0.0, 0.0, Unit::Micros));
    assert_eq!((i.lower, i.upper), (Some(-2_000.0), Some(2_000.0)));
    assert_eq!(i.reference, Reference::TruthServer);
    assert_eq!(i.measured_by, Source::Handicap);
    let pos = v.iter().position(|x| x.label == i.label).unwrap();
    assert_eq!(v[pos - 1].label, "통과한 요청 본문까지 최대");
    assert_eq!(
        find(&v, "실패한 요청 본문까지 표준편차").verdict,
        Verdict::Match
    );
    assert_eq!(find(&v, STDEV_ALL).verdict, Verdict::Match);
}

#[test]
fn stdev_doubled_or_halved_is_mismatch() {
    let (mut log, reports) = spread_reports(Some(10_000));
    halves(&mut log);
    let v = spread_items(&spread_case(20, 20), &log, &reports, &sec_tol());
    let i = find(&v, STDEV_ALL);
    assert_eq!((i.truth, i.verdict), (10_000.0, Verdict::Match));
    for wrong in [20_000u64, 5_000] {
        let (_, reports) = spread_reports(Some(wrong));
        let v = spread_items(&spread_case(20, 20), &log, &reports, &sec_tol());
        let i = find(&v, STDEV_ALL);
        assert_eq!(i.truth, 10_000.0);
        assert_eq!(i.measured, wrong as f64);
        assert_eq!(i.verdict, Verdict::Mismatch, "{wrong}");
    }
}

#[test]
fn stdev_missing_is_mismatch() {
    let (log, reports) = spread_reports(None);
    let v = spread_items(&spread_case(20, 20), &log, &reports, &sec_tol());
    let i = find(&v, STDEV_ALL);
    assert!(i.measured.is_nan());
    assert_eq!(i.verdict, Verdict::Mismatch);
}

#[test]
fn stdev_without_table_is_not_judged() {
    let (log, reports) = spread_reports(Some(12_345));
    let t = Tolerances::for_os("macos", Suite::Short);
    let v = spread_items(&spread_case(20, 20), &log, &reports, &t);
    let i = find(&v, STDEV_ALL);
    assert_eq!((i.lower, i.upper), (None, None));
    assert_eq!(i.note.as_deref(), Some(STDEV_NOT_JUDGED_NOTE));
    assert_eq!(i.verdict, Verdict::Match);
}

#[test]
fn stdev_missing_without_table_is_mismatch() {
    let (log, reports) = spread_reports(None);
    let t = Tolerances::for_os("macos", Suite::Short);
    let v = spread_items(&spread_case(20, 20), &log, &reports, &t);
    let i = find(&v, STDEV_ALL);
    assert!(i.measured.is_nan());
    assert_eq!(i.verdict, Verdict::Mismatch);
}

#[test]
fn stdev_off_adds_no_row() {
    let (log, reports) = spread_reports(Some(0));
    let mut s = spread_case(20, 20);
    s.stdev = false;
    let v = spread_items(&s, &log, &reports, &sec_tol());
    assert!(v.iter().all(|i| !i.label.contains("표준편차")));
}

#[test]
fn timeaxis_constants_are_pinned() {
    use handicap_verify::tolerance::default_edge_margin_ms;
    assert_eq!(default_edge_margin_ms(Suite::Full), 10);
    assert_eq!(default_edge_margin_ms(Suite::Short), 10);
    let full = Tolerances::for_os("macos", Suite::Full);
    let short = Tolerances::for_os("macos", Suite::Short);
    assert_eq!(full.edge_margin_ms(), 10);
    assert_eq!(short.edge_margin_ms(), 10);
    let stats = [
        Stat::Min,
        Stat::Mean,
        Stat::P50,
        Stat::P90,
        Stat::P95,
        Stat::P99,
    ];
    let header = [600, 600, 600, 600, 700, 700];
    let body = [600, 600, 600, 600, 700, 700];
    for (at, st) in stats.into_iter().enumerate() {
        assert_eq!(full.a_us("spread", st), Some(header[at]), "{st:?}");
        assert_eq!(full.body_a_us("spread", st), Some(body[at]), "{st:?}");
        let short_want = (st == Stat::P50).then_some(13_000);
        assert_eq!(short.a_us("spread", st), short_want, "{st:?}");
        assert_eq!(short.body_a_us("spread", st), short_want, "{st:?}");
    }
    assert_eq!(full.a_us("spread", Stat::Max), None);
    assert_eq!(full.body_a_us("spread", Stat::Max), None);
    assert_eq!(full.stdev_a_us("spread"), Some((300, 300)));
    assert_eq!(short.stdev_a_us("spread"), None);
    assert_eq!(full.second_mean_a_us("spread"), Some(700));
    assert_eq!(full.second_pct_a_ms("spread", Stat::P50), Some(1));
    assert_eq!(full.second_pct_a_ms("spread", Stat::P95), Some(1));
    // 초별 p99의 위쪽은 어느 표에서도 판정하지 않는다.
    assert_eq!(full.second_pct_a_ms("spread", Stat::P99), None);
    assert_eq!(sec_tol().second_pct_a_ms("spread", Stat::P99), None);
    assert_eq!(sec_tol().second_pct_a_ms("spread", Stat::P95), Some(2));
    assert_eq!(full.second_pct_a_ms("spread", Stat::Mean), None);
    assert_eq!(short.second_mean_a_us("spread"), None);
    for st in [Stat::P50, Stat::P95, Stat::P99] {
        assert_eq!(short.second_pct_a_ms("spread", st), None, "{st:?}");
    }
    // 초별 값·표준편차를 보지 않는 시험에는 상수가 없다.
    assert_eq!(full.stdev_a_us("fixed"), None);
    assert_eq!(full.second_mean_a_us("fixed"), None);
    assert_eq!(full.second_pct_a_ms("fixed", Stat::P50), None);
}

/// 초별 p99는 아래쪽만 판정한다: 한 초의 p99는 위쪽 표본 몇 개가 정하고, 부하기 쪽의 짧은 멈춤 한 번이
/// 진행 중인 요청 모두에 들어가 그 값만 움직인다(전체 판 실측에서 +5.535ms).
#[test]
fn second_p99_judges_lower_only() {
    let s = seconds_spec(LatencyMode::Judged);
    let (log, mut r) = standard();
    r["windows"][3]["p99_ms"] = json!(60);
    let v = run_sec(&s, &log, r);
    let i = find(&v, "초별 p99: 한계를 넘은 초");
    assert_eq!((i.measured, i.verdict), (0.0, Verdict::Match));
    let note = i.note.as_deref().unwrap();
    assert!(
        note.starts_with(
            "위쪽까지 판정한 초 0개 · 아래쪽만 판정한 초 12개 · 가장 큰 차이 +50.000ms(초 3)"
        ),
        "{note}"
    );
    assert!(note.ends_with(SECOND_P99_NOTE), "{note}");
    assert!(!note.contains(NO_TABLE_NOTE), "{note}");
    assert!(!note.contains("10개 미만"), "{note}");

    // 아래쪽은 그대로 본다.
    let (log, mut r) = standard();
    r["windows"][3]["p99_ms"] = json!(5);
    let v = run_sec(&s, &log, r);
    let i = find(&v, "초별 p99: 한계를 넘은 초");
    assert_eq!((i.measured, i.verdict), (1.0, Verdict::Mismatch));

    // p95는 위쪽도 본다.
    let (log, mut r) = standard();
    r["windows"][3]["p95_ms"] = json!(60);
    let v = run_sec(&s, &log, r);
    let i = find(&v, "초별 p95: 한계를 넘은 초");
    assert_eq!((i.measured, i.verdict), (1.0, Verdict::Mismatch));
}

/// 붙은 대상이 정답 기록의 앞뒤 60초 밖인 초를 리포트에 넣어도 초 번호 계산이 넘치지 않고,
/// 그 초의 번호(절대 시각에서 나온 값)를 싣지 않는다. 개수만 세어 「요청이 있는 초 수」를 불일치로 낸다.
#[test]
fn stray_report_seconds_are_counted_not_numbered() {
    let (log, mut r) = standard();
    let t0s = (T0 / 1_000_000) as i64;
    let w = r["windows"].as_array_mut().unwrap();
    for ts in [i64::MIN, i64::MAX, 0, t0s + 11 + 61, t0s - 61] {
        w.push(json!({"ts_second": ts, "count": 1, "error_count": 0, "n": 1}));
    }
    // 60초 안의 초는 지금처럼 번호와 함께 적는다.
    w.push(json!({"ts_second": t0s + 11 + 60, "count": 1, "error_count": 0, "n": 1}));
    let s = seconds_spec(LatencyMode::Judged);
    let v = run_sec(&s, &log, r.clone());
    let present = find(&v, "요청이 있는 초 수");
    assert_eq!((present.truth, present.measured), (12.0, 13.0));
    assert_eq!(present.verdict, Verdict::Mismatch);
    assert_eq!(
        present.note.as_deref(),
        Some("정답 기록의 앞뒤 60초 밖인 리포트 초 줄 5개(초 번호는 싣지 않음)")
    );
    let counts = find(&v, "요청 수가 다른 초");
    assert_eq!(counts.measured, 1.0);
    assert_eq!(
        counts.note.as_deref(),
        Some("초 13개 · 다른 초: 71(없음/1)")
    );
    for i in &v {
        let note = i.note.as_deref().unwrap_or("");
        for bad in ["17000", "9223", "-"] {
            assert!(!note.contains(bad), "{}: {note}", i.label);
        }
    }
    let rows = second_rows(&s, &log, &one(r)).expect("rows");
    assert_eq!(rows.as_array().unwrap().len(), 13);
    assert!(!rows.to_string().contains("9223"));

    // 범위 밖 초가 없으면 덧말이 없다.
    let (log, r) = standard();
    let v = run_sec(&s, &log, r);
    assert_eq!(find(&v, "요청이 있는 초 수").note, None);
}

/// 리포트가 진짜 초 하나를 빼고 범위 밖 초 하나를 넣으면 「요청이 있는 초 수」는 범위 안 초 수(11)로 불일치다.
#[test]
fn stray_second_swapped_for_a_real_one_is_mismatch() {
    let (log, mut r) = standard();
    let w = r["windows"].as_array_mut().unwrap();
    let n = w.len();
    w[n - 1]["ts_second"] = json!(i64::MAX);
    let v = run_sec(&seconds_spec(LatencyMode::Judged), &log, r);
    let present = find(&v, "요청이 있는 초 수");
    assert_eq!((present.truth, present.measured), (12.0, 11.0));
    assert_eq!(present.verdict, Verdict::Mismatch);
}

/// spec T4: 리포트가 진짜 초를 모두 싣고 범위 밖 줄 하나를 더하면 두 값이 같아도(12 대 12) 불일치다.
#[test]
fn stray_row_with_all_real_seconds_is_mismatch() {
    let (log, mut r) = standard();
    r["windows"]
        .as_array_mut()
        .unwrap()
        .push(json!({"ts_second": i64::MAX, "count": 1, "error_count": 0, "n": 1}));
    let v = run_sec(&seconds_spec(LatencyMode::Judged), &log, r);
    let present = find(&v, "요청이 있는 초 수");
    assert_eq!((present.truth, present.measured), (12.0, 12.0));
    assert_eq!(present.verdict, Verdict::Mismatch);
    assert_eq!(
        present.note.as_deref(),
        Some("정답 기록의 앞뒤 60초 밖인 리포트 초 줄 1개(초 번호는 싣지 않음)")
    );
}

/// 범위 밖 초 10,000줄(서로 다른 초)이어도 raw.json의 초별 값은 범위 안 초만 싣는다.
#[test]
fn ten_thousand_stray_rows_do_not_reach_second_rows() {
    let (log, mut r) = standard();
    let w = r["windows"].as_array_mut().unwrap();
    for k in 0..10_000i64 {
        w.push(json!({"ts_second": 4_000_000_000i64 + k, "count": 1, "error_count": 0, "n": 1}));
    }
    let s = seconds_spec(LatencyMode::Judged);
    let rows = second_rows(&s, &log, &one(r.clone())).expect("rows");
    assert_eq!(rows.as_array().unwrap().len(), 12);
    let v = run_sec(&s, &log, r);
    assert_eq!(
        find(&v, "요청이 있는 초 수").note.as_deref(),
        Some("정답 기록의 앞뒤 60초 밖인 리포트 초 줄 10000개(초 번호는 싣지 않음)")
    );
}

/// spec T5 ②: 새 입구의 초별 값 = second_rows, 행 = compare_any.
#[test]
fn compare_with_seconds_matches_the_two_old_paths() {
    let (log, r) = standard();
    let s = seconds_spec(LatencyMode::Judged);
    let reports = one(r);
    let (outcome, seconds) = compare_with_seconds(&s, &log, &reports, &sec_tol());
    assert_eq!(seconds, second_rows(&s, &log, &reports));
    assert!(seconds.is_some());
    assert_eq!(
        format!("{:?}", items(outcome)),
        format!("{:?}", items(compare_any(&s, &log, &reports, &sec_tol())))
    );
}

/// 초별을 맞대지 않는 시험과 「실행 실패」로 끝난 비교에는 초별 값이 없다.
#[test]
fn compare_with_seconds_gives_none_when_not_compared() {
    let (log, r) = standard();
    let mut s = seconds_spec(LatencyMode::Judged);
    s.seconds = false;
    let (_, seconds) = compare_with_seconds(&s, &log, &one(r.clone()), &sec_tol());
    assert!(seconds.is_none());

    let s = seconds_spec(LatencyMode::Judged);
    let empty = CaseLog::default();
    let (outcome, seconds) = compare_with_seconds(&s, &empty, &one(r), &sec_tol());
    assert!(matches!(outcome, CaseOutcome::ExecFailed(_)));
    assert!(seconds.is_none());
}

const SB: i64 = 1_700_000_000;
const STEADY_NAMES: [&str; 3] = ["passed", "failed", "all"];

fn steady_def() -> SteadyDef {
    SteadyDef {
        ramp_secs: 5,
        hold_secs: 20,
        discard_secs: 5,
    }
}

fn steady_tol() -> Tolerances {
    Tolerances::uniform(2_000, 20, 0.005).with_edge_margin_ms(100)
}

fn steady_posted() -> Option<u64> {
    Some(SB as u64 * 1000 + 100)
}

/// 초 0–25에 초마다 120건(순번이 3의 배수면 500). 읽은 때는 그 초의 `read_ms`, 내보낸 때는 500ms.
fn steady_log(read_ms: u64) -> CaseLog {
    let base = Instant::now();
    let mut records = Vec::new();
    for s in 0..26u64 {
        for k in 0..120u64 {
            let status = if k % 3 == 0 { 500 } else { 200 };
            let mut r = rec(base, records.len() as u64, 10_000, status);
            let sec_us = (SB as u64 + s) * 1_000_000;
            r.wall_read_us = sec_us + read_ms * 1_000;
            r.wall_sent_us = Some(sec_us + 500_000);
            r.wall_after_us = Some(sec_us + 500_100);
            records.push(r);
        }
    }
    CaseLog {
        records,
        overflowed: false,
    }
}

fn steady_windows(n: u64) -> Value {
    Value::Array(
        (0..26)
            .map(|s| {
                json!({
                    "ts_second": SB + s, "step_id": STEP_ID, "count": 120, "error_count": 40,
                    "status_counts": {"200": 80, "500": 40},
                    "p50_ms": 10, "p95_ms": 10, "p99_ms": 10, "mean_us": 10_000, "n": n
                })
            })
            .collect(),
    )
}

/// 표본마다 `(이름, 초마다의 표본 수, run 전체의 표본 수)`.
fn steady_sizes(name: &str) -> (u64, u64) {
    match name {
        "passed" => (80, 2_080),
        "failed" => (40, 1_040),
        _ => (120, 3_120),
    }
}

fn steady_whole(name: &str) -> Value {
    let (per_sec, total) = steady_sizes(name);
    let mut r = report(
        3_120,
        1_040,
        json!({ "200": 2_080, "500": 1_040 }),
        Some(stats_all(10_000)),
    );
    r["windows"] = steady_windows(per_sec);
    r["sample"]["selected"] = json!(name);
    for side in ["header", "body"] {
        r["latency_basis"]["steps"][0][side]["count"] = json!(total);
    }
    r["basis"] = json!({ "selected": "whole", "state": "measured", "t0_estimated": false });
    r
}

fn steady_part(name: &str) -> Value {
    let (per_sec, _) = steady_sizes(name);
    json!({
        "summary": {
            "count": 1_680, "errors": 560, "rps": 120.0, "duration_seconds": 14,
            "stats": stats_all(10_000)
        },
        "windows": steady_windows(per_sec),
        "status_distribution": { "200": 1_120, "500": 560 },
        "sample": { "selected": name, "default": "all", "split": false },
        "basis": {
            "selected": "steady", "state": "measured", "t0_estimated": false,
            "window": {
                "start_ms": (SB + 11) * 1000, "end_ms": (SB + 25) * 1000,
                "measured_seconds": 14
            }
        }
    })
}

fn steady_reports() -> BTreeMap<String, Value> {
    let mut m = BTreeMap::new();
    for name in STEADY_NAMES {
        m.insert(name.to_string(), steady_whole(name));
        m.insert(steady_key(name), steady_part(name));
    }
    m
}

fn each_steady(reports: &mut BTreeMap<String, Value>, f: impl Fn(&mut Value)) {
    for name in STEADY_NAMES {
        f(reports.get_mut(&steady_key(name)).unwrap());
    }
}

fn steady_spec() -> CaseSpec {
    steady_case(20, steady_def())
}

fn steady_outcome(
    log: &CaseLog,
    reports: &BTreeMap<String, Value>,
    posted: Option<u64>,
) -> CaseOutcome {
    compare_with_seconds_at(&steady_spec(), log, reports, &steady_tol(), posted).0
}

fn steady_all(reports: &BTreeMap<String, Value>) -> Vec<Item> {
    items(steady_outcome(&steady_log(400), reports, steady_posted()))
}

fn in_steady(v: &[Item]) -> Vec<&Item> {
    v.iter()
        .filter(|i| i.section.as_deref() == Some(SECTION_STEADY))
        .collect()
}

fn steady_find<'a>(v: &'a [Item], label: &str) -> &'a Item {
    in_steady(v)
        .into_iter()
        .find(|i| i.label == label)
        .unwrap_or_else(|| panic!("유지 구간에 {label} 없음"))
}

fn steady_has(v: &[Item], label: &str) -> bool {
    in_steady(v).iter().any(|i| i.label == label)
}

#[test]
fn steady_all_match() {
    let v = steady_all(&steady_reports());
    let mut excepted = Vec::new();
    for i in &v {
        if i.section.as_deref() == Some(SECTION_SECONDS)
            && i.note
                .as_deref()
                .is_some_and(|n| n.contains("위쪽까지 판정한 초가 10개 미만"))
        {
            excepted.push(i.label.as_str());
            continue;
        }
        assert_eq!(i.verdict, Verdict::Match, "{}: {:?}", i.label, i.note);
    }
    assert!(!excepted.is_empty());
    assert!(
        excepted.iter().all(|l| l.starts_with("초별 ")),
        "{excepted:?}"
    );
    let rows = in_steady(&v);
    assert_eq!(rows[0].label, "기준 블록: 기대와 다른 칸");
    assert_eq!(rows[1].label, "측정 초 수");
    assert_eq!(rows[2].label, "구간 시작");
    let secs = steady_find(&v, "측정 초 수");
    assert_eq!(secs.band, Some((14.0, 15.0)));
    assert_eq!(secs.measured, 14.0);
    let start = steady_find(&v, "구간 시작");
    assert_eq!(start.unit, Unit::Millis);
    assert_eq!(start.band, Some((10_100.0, 11_400.0)));
    assert_eq!(start.measured, 11_000.0);
    let count = steady_find(&v, "요청 수");
    assert_eq!((count.truth, count.measured), (1_680.0, 1_680.0));
    let last_seconds = v
        .iter()
        .rposition(|i| i.section.as_deref() == Some(SECTION_SECONDS))
        .unwrap();
    let first_steady = v
        .iter()
        .position(|i| i.section.as_deref() == Some(SECTION_STEADY))
        .unwrap();
    assert!(last_seconds < first_steady);
    assert!(!steady_has(&v, "초별 합계 = 요청 수"));
    assert!(rows.iter().all(|i| !i.label.contains("헤더까지")));
    assert!(steady_has(&v, "통과한 요청 본문까지 p50"));
}

#[test]
fn steady_start_one_second_early_is_count_mismatch() {
    let mut reports = steady_reports();
    each_steady(&mut reports, |r| {
        r["basis"]["window"]["start_ms"] = json!((SB + 10) * 1000)
    });
    let v = steady_all(&reports);
    let count = steady_find(&v, "요청 수");
    assert_eq!(count.truth, 1_800.0);
    assert_eq!(count.verdict, Verdict::Mismatch);
    let start = steady_find(&v, "구간 시작");
    assert_eq!(start.measured, 10_000.0);
    assert_eq!(start.verdict, Verdict::Mismatch);
}

#[test]
fn steady_start_five_seconds_early_is_band_mismatch() {
    let mut reports = steady_reports();
    each_steady(&mut reports, |r| {
        r["basis"]["window"]["start_ms"] = json!((SB + 6) * 1000)
    });
    let v = steady_all(&reports);
    assert_eq!(steady_find(&v, "구간 시작").verdict, Verdict::Mismatch);
}

#[test]
fn steady_start_band_limits() {
    let log = steady_log(100);
    let posted = Some((SB as u64 - 1) * 1000 + 950);
    let verdict_at = |value: i64| {
        let mut reports = steady_reports();
        each_steady(&mut reports, |r| {
            r["basis"]["window"]["start_ms"] = json!(SB * 1000 + value)
        });
        let v = items(steady_outcome(&log, &reports, posted));
        let start = steady_find(&v, "구간 시작");
        assert_eq!(start.band, Some((9_950.0, 11_100.0)));
        start.verdict
    };
    assert_eq!(verdict_at(9_950), Verdict::Match);
    assert_eq!(verdict_at(9_949), Verdict::Mismatch);
    assert_eq!(verdict_at(11_100), Verdict::Match);
    assert_eq!(verdict_at(11_101), Verdict::Mismatch);

    let (outcome, _) = compare_with_seconds(
        &steady_spec(),
        &steady_log(400),
        &steady_reports(),
        &steady_tol(),
    );
    let v = items(outcome);
    assert_eq!(steady_find(&v, "구간 시작").verdict, Verdict::Mismatch);
    for i in in_steady(&v) {
        if i.label != "구간 시작" {
            assert_eq!(i.verdict, Verdict::Match, "{}: {:?}", i.label, i.note);
        }
    }
}

#[test]
fn steady_measured_seconds_band() {
    for (secs, want) in [
        (13, Verdict::Mismatch),
        (15, Verdict::Match),
        (16, Verdict::Mismatch),
    ] {
        let mut reports = steady_reports();
        each_steady(&mut reports, |r| {
            r["basis"]["window"]["measured_seconds"] = json!(secs)
        });
        let v = steady_all(&reports);
        assert_eq!(steady_find(&v, "측정 초 수").verdict, want, "{secs}");
    }
}

#[test]
fn steady_basis_fields() {
    let label = "기준 블록: 기대와 다른 칸";
    let mut reports = steady_reports();
    each_steady(&mut reports, |r| r["basis"]["state"] = json!("estimated"));
    let v = steady_all(&reports);
    let it = steady_find(&v, label);
    assert_eq!(it.measured, 1.0);
    assert_eq!(it.note.as_deref(), Some("유지 state"));

    let mut reports = steady_reports();
    reports.get_mut("passed").unwrap()["basis"]["selected"] = json!("steady");
    let v = steady_all(&reports);
    let it = steady_find(&v, label);
    assert_eq!(it.measured, 1.0);
    assert_eq!(it.note.as_deref(), Some("전체 selected"));

    let mut reports = steady_reports();
    each_steady(&mut reports, |r| r["basis"]["t0_estimated"] = json!(true));
    let v = steady_all(&reports);
    let it = steady_find(&v, label);
    assert_eq!(it.measured, 1.0);
    assert_eq!(it.note.as_deref(), Some("유지 t0_estimated"));
}

#[test]
fn steady_window_unusable() {
    type Cut = fn(&mut Value);
    let cuts: [(&str, Cut); 5] = [
        ("지움", |r| {
            r["basis"].as_object_mut().unwrap().remove("window");
        }),
        ("너무 큼", |r| {
            r["basis"]["window"]["start_ms"] = json!(9_000_000_000_000_000_i64)
        }),
        ("음수", |r| r["basis"]["window"]["start_ms"] = json!(-5)),
        ("맞바꿈", |r| {
            r["basis"]["window"]["start_ms"] = json!((SB + 25) * 1000);
            r["basis"]["window"]["end_ms"] = json!((SB + 11) * 1000);
        }),
        ("끝이 위쪽 한계 밖", |r| {
            r["basis"]["window"]["end_ms"] = json!((SB + 25 + 61) * 1000)
        }),
    ];
    for (name, cut) in cuts {
        let mut reports = steady_reports();
        each_steady(&mut reports, cut);
        let v = steady_all(&reports);
        let ends = steady_find(&v, "유지 구간의 두 끝");
        assert!(ends.measured.is_nan(), "{name}");
        assert_eq!(ends.verdict, Verdict::Mismatch, "{name}");
        for label in ["측정 초 수", "구간 시작", "요청 수"] {
            assert!(!steady_has(&v, label), "{name}: {label}");
        }
        assert!(
            steady_info(&steady_spec(), &steady_log(400), &reports).is_none(),
            "{name}"
        );
        for i in &v {
            let text = format!("{} {}", i.label, i.note.as_deref().unwrap_or(""));
            assert!(!text.contains("9000000000"), "{name}: {text}");
            assert!(!text.contains("1700000"), "{name}: {text}");
        }
    }
}

#[test]
fn steady_report_parts_missing() {
    let remove = |reports: &mut BTreeMap<String, Value>, key: &'static str| {
        each_steady(reports, |r| {
            r.as_object_mut().unwrap().remove(key);
        })
    };

    let mut reports = steady_reports();
    remove(&mut reports, "windows");
    let v = steady_all(&reports);
    for label in [
        "구간 안 초별 합계 = 요청 수",
        "통과한 요청 응답 시간 표본 수",
        "실패한 요청 응답 시간 표본 수",
        "모든 요청 응답 시간 표본 수",
    ] {
        let it = steady_find(&v, label);
        assert!(it.measured.is_nan(), "{label}");
        assert_eq!(it.verdict, Verdict::Mismatch, "{label}");
    }

    let mut reports = steady_reports();
    remove(&mut reports, "summary");
    let v = steady_all(&reports);
    for label in ["요청 수", "오류 수", "초당 요청 수"] {
        let it = steady_find(&v, label);
        assert!(it.measured.is_nan(), "{label}");
        assert_eq!(it.verdict, Verdict::Mismatch, "{label}");
    }
    for prefix in ["통과한 요청 ", "실패한 요청 ", "모든 요청 "] {
        let it = steady_find(&v, &format!("{prefix}본문까지 응답 시간 통계"));
        assert_eq!(it.verdict, Verdict::Mismatch, "{prefix}");
    }

    let mut reports = steady_reports();
    remove(&mut reports, "basis");
    let v = steady_all(&reports);
    let it = steady_find(&v, "기준 블록: 기대와 다른 칸");
    assert!(it.measured.is_nan());
    assert_eq!(it.verdict, Verdict::Mismatch);
    assert!(steady_has(&v, "유지 구간의 두 끝"));

    let mut reports = steady_reports();
    for name in STEADY_NAMES {
        reports.remove(&steady_key(name));
    }
    let v = steady_all(&reports);
    assert!(in_steady(&v).iter().any(|i| i.verdict == Verdict::Mismatch));
}

#[test]
fn steady_window_without_records() {
    let mut reports = steady_reports();
    each_steady(&mut reports, |r| {
        r["basis"]["window"]["start_ms"] = json!((SB + 26) * 1000);
        r["basis"]["window"]["end_ms"] = json!((SB + 40) * 1000);
    });
    let v = steady_all(&reports);
    assert_eq!(steady_find(&v, "요청 수").truth, 0.0);
    assert!(!steady_has(&v, "통과한 요청 본문까지 p50"));

    let mut reports = steady_reports();
    each_steady(&mut reports, |r| {
        r["basis"]["window"]["measured_seconds"] = json!(0)
    });
    let v = steady_all(&reports);
    let rate = steady_find(&v, "초당 요청 수");
    assert!(rate.truth.is_nan() && rate.measured.is_nan());
    assert_eq!(rate.verdict, Verdict::Mismatch);

    for tiny in [5e-324_f64, 1e-306] {
        let mut reports = steady_reports();
        each_steady(&mut reports, |r| {
            r["basis"]["window"]["measured_seconds"] = json!(tiny)
        });
        let v = steady_all(&reports);
        let rate = steady_find(&v, "초당 요청 수");
        assert!(rate.truth.is_nan() && rate.measured.is_nan(), "{tiny}");
        assert_eq!(rate.verdict, Verdict::Mismatch, "{tiny}");
    }
}

#[test]
fn steady_body_truth_is_capped_at_60_seconds() {
    let mut log = steady_log(400);
    let long = &mut log.records[15 * 120 + 1];
    let at = long.t_read + Duration::from_micros(61_000_000);
    long.t_head = Some(at);
    long.t_last = Some(at);
    let mut reports = steady_reports();
    reports.get_mut(&steady_key("passed")).unwrap()["summary"]["stats"]["max_us"] =
        json!(60_000_000);
    let v = items(steady_outcome(&log, &reports, steady_posted()));
    assert_eq!(
        steady_find(&v, "통과한 요청 본문까지 최대").truth,
        60_000_000.0
    );
}

#[test]
fn steady_sample_rows() {
    let v = steady_all(&steady_reports());
    for (label, n) in [
        ("통과한 요청 응답 시간 표본 수", 1_120.0),
        ("실패한 요청 응답 시간 표본 수", 560.0),
        ("모든 요청 응답 시간 표본 수", 1_680.0),
    ] {
        assert_eq!(steady_find(&v, label).truth, n, "{label}");
    }
    let stdev = "통과한 요청 본문까지 표준편차";
    assert!(steady_has(&v, stdev));

    let mut reports = steady_reports();
    reports.get_mut(&steady_key("passed")).unwrap()["summary"]["stats"]["stdev_us"] = json!(3_000);
    let v = steady_all(&reports);
    for i in in_steady(&v) {
        let want = if i.label == stdev {
            Verdict::Mismatch
        } else {
            Verdict::Match
        };
        assert_eq!(i.verdict, want, "{}", i.label);
    }
}

#[test]
fn steady_rate() {
    for (rps, want) in [(120.0, Verdict::Match), (130.0, Verdict::Mismatch)] {
        let mut reports = steady_reports();
        each_steady(&mut reports, |r| r["summary"]["rps"] = json!(rps));
        let v = steady_all(&reports);
        assert_eq!(steady_find(&v, "초당 요청 수").verdict, want, "{rps}");
    }
}

#[test]
fn steady_off_adds_no_rows() {
    let spread = spread_case(20, 20);
    let reports = steady_reports();
    let log = steady_log(400);
    let (outcome, _) =
        compare_with_seconds_at(&spread, &log, &reports, &steady_tol(), steady_posted());
    assert!(in_steady(&items(outcome)).is_empty());
    assert!(steady_info(&spread, &log, &reports).is_none());
}

#[test]
fn steady_info_is_relative() {
    let info = steady_info(&steady_spec(), &steady_log(400), &steady_reports());
    assert_eq!(
        info,
        Some(json!({ "start_sec": 11, "end_sec": 25, "measured_seconds": 14.0 }))
    );

    for (given, want) in [
        (Some(json!(1e300)), Value::Null),
        (Some(json!(-1.0)), Value::Null),
        (None, Value::Null),
    ] {
        let mut reports = steady_reports();
        let w = &mut reports.get_mut(&steady_key("passed")).unwrap()["basis"]["window"];
        match given {
            Some(v) => w["measured_seconds"] = v,
            None => {
                w.as_object_mut().unwrap().remove("measured_seconds");
            }
        }
        let info = steady_info(&steady_spec(), &steady_log(400), &reports).unwrap();
        assert_eq!(info["measured_seconds"], want);
    }
}
const O60_SECOND: u64 = T0 / 1_000_000;

/// 초 0–10에 초마다 100건(10ms, 200), 초 61에 61초짜리 1건(순번 0)과 그에 꼭 맞는 리포트.
fn over60_fixture() -> (CaseLog, BTreeMap<String, Value>) {
    let base = Instant::now();
    let mut records = Vec::new();
    let mut long = rec(base, 0, 61_000_000, 200);
    long.wall_read_us = T0 + 500_000;
    long.wall_sent_us = Some(T0 + 61_500_000);
    long.wall_after_us = Some(T0 + 61_500_100);
    records.push(long);
    for s in 0..=10u64 {
        for k in 0..100u64 {
            let sent = T0 + s * 1_000_000 + 500_000 + k * 1_000;
            let mut r = rec(base, records.len() as u64, 10_000, 200);
            r.wall_read_us = sent - 10_000;
            r.wall_sent_us = Some(sent);
            r.wall_after_us = Some(sent + 100);
            records.push(r);
        }
    }
    let mut capped: Vec<u64> = vec![10_000; 1_100];
    capped.push(60_000_000);
    let t = truth_stats(capped.clone()).unwrap();
    let stats = json!({
        "min_us": t.min_us, "mean_us": t.mean_us, "p50_us": t.p50_us, "p90_us": t.p90_us,
        "p95_us": t.p95_us, "p99_us": t.p99_us, "max_us": t.max_us,
        "stdev_us": stdev_us(&capped).unwrap(), "capped": true
    });
    let mut r = report(1_101, 0, json!({ "200": 1_101 }), Some(stats));
    let mut windows: Vec<Value> = (0..=10u64)
        .map(|s| {
            json!({
                "ts_second": O60_SECOND + s, "step_id": STEP_ID, "count": 100, "error_count": 0,
                "status_counts": {"200": 100}, "p50_ms": 10, "p95_ms": 10, "p99_ms": 10,
                "mean_us": 10_000, "n": 100
            })
        })
        .collect();
    windows.push(json!({
        "ts_second": O60_SECOND + 61, "step_id": STEP_ID, "count": 1, "error_count": 0,
        "status_counts": {"200": 1}, "p50_ms": 60_000, "p95_ms": 60_000, "p99_ms": 60_000,
        "mean_us": 60_000_000, "n": 1, "capped": true
    }));
    r["windows"] = Value::Array(windows);
    (
        CaseLog {
            records,
            overflowed: false,
        },
        one(r),
    )
}

fn over60_tol() -> Tolerances {
    Tolerances::uniform(2_000, 20, 0.005).with_edge_margin_ms(100)
}

fn over60_outcome(log: &CaseLog, reports: &BTreeMap<String, Value>) -> CaseOutcome {
    compare_case(&over60_case(), log, reports, &over60_tol())
}

fn over60_items(log: &CaseLog, reports: &BTreeMap<String, Value>) -> Vec<Item> {
    items(over60_outcome(log, reports))
}

#[test]
fn over60_all_match() {
    let (log, reports) = over60_fixture();
    let v = over60_items(&log, &reports);
    for i in &v {
        assert_eq!(i.verdict, Verdict::Match, "{}: {:?}", i.label, i.note);
    }
    let max = find(&v, "본문까지 최대");
    assert_eq!(max.reference, Reference::Expected);
    assert_eq!((max.truth, max.measured), (60_000_000.0, 60_000_000.0));
    assert_eq!((max.lower, max.upper), (Some(0.0), Some(0.0)));
    assert_eq!(max.measured_by, Source::Handicap);
    let head = find(&v, "헤더까지 최대");
    assert_eq!(head.reference, Reference::Expected);
    assert_eq!(head.truth, 60_000_000.0);
    let mark = find(&v, "잘림 표시");
    assert_eq!((mark.truth, mark.measured), (1.0, 1.0));
    assert_eq!(mark.unit, Unit::Count);
    assert_eq!(mark.reference, Reference::Expected);
    let pos = v.iter().position(|x| x.label == mark.label).unwrap();
    assert_eq!(v[pos - 1].label, "본문까지 표준편차");
    let secs = find(&v, "잘림 표시가 붙은 초 수");
    assert_eq!((secs.truth, secs.measured), (1.0, 1.0));
    assert_eq!(secs.section.as_deref(), Some(SECTION_SECONDS));
    assert!(
        secs.note
            .as_deref()
            .is_some_and(|n| n.starts_with("정답 서버의 실제 최대 ")),
        "{:?}",
        secs.note
    );
    for stat in ["평균", "p50", "p95", "p99"] {
        let label = format!("초별 {stat}: 한계를 넘은 초");
        assert!(v.iter().all(|i| i.label != label), "{label}");
    }
    assert!(v.iter().any(|i| i.label == "요청이 있는 초 수"));
}

#[test]
fn over60_capped_false_is_mismatch() {
    let (log, mut reports) = over60_fixture();
    reports.get_mut("").unwrap()["summary"]["stats"]["capped"] = json!(false);
    let v = over60_items(&log, &reports);
    let i = find(&v, "잘림 표시");
    assert_eq!(i.verdict, Verdict::Mismatch);
    assert_eq!(i.measured, 0.0);

    reports.get_mut("").unwrap()["summary"]["stats"]
        .as_object_mut()
        .unwrap()
        .remove("capped");
    let v = over60_items(&log, &reports);
    let i = find(&v, "잘림 표시");
    assert_eq!(i.verdict, Verdict::Mismatch);
    assert!(i.measured.is_nan());
}

#[test]
fn over60_max_61s_is_mismatch() {
    let (log, mut reports) = over60_fixture();
    reports.get_mut("").unwrap()["summary"]["stats"]["max_us"] = json!(61_000_000);
    let v = over60_items(&log, &reports);
    assert_eq!(find(&v, "본문까지 최대").verdict, Verdict::Mismatch);
    assert_eq!(find(&v, "헤더까지 최대").verdict, Verdict::Match);

    let (log, mut reports) = over60_fixture();
    reports.get_mut("").unwrap()["latency_basis"]["steps"][0]["header"]["max_us"] =
        json!(61_000_000);
    let v = over60_items(&log, &reports);
    assert_eq!(find(&v, "헤더까지 최대").verdict, Verdict::Mismatch);
    assert_eq!(find(&v, "본문까지 최대").verdict, Verdict::Match);
}

#[test]
fn over60_truth_is_capped() {
    let (log, mut reports) = over60_fixture();
    let mut uncapped: Vec<u64> = vec![10_000; 1_100];
    uncapped.push(61_000_000);
    reports.get_mut("").unwrap()["summary"]["stats"]["stdev_us"] =
        json!(stdev_us(&uncapped).unwrap());
    let v = over60_items(&log, &reports);
    assert_eq!(find(&v, "본문까지 표준편차").verdict, Verdict::Mismatch);
}

#[test]
fn over60_capped_second_count() {
    let (log, mut reports) = over60_fixture();
    reports.get_mut("").unwrap()["windows"][11]
        .as_object_mut()
        .unwrap()
        .remove("capped");
    let v = over60_items(&log, &reports);
    let i = find(&v, "잘림 표시가 붙은 초 수");
    assert_eq!(i.verdict, Verdict::Mismatch);
    assert_eq!(i.measured, 0.0);

    let (log, mut reports) = over60_fixture();
    reports.get_mut("").unwrap()["windows"][3]["capped"] = json!(true);
    let v = over60_items(&log, &reports);
    let i = find(&v, "잘림 표시가 붙은 초 수");
    assert_eq!(i.verdict, Verdict::Mismatch);
    assert_eq!(i.measured, 2.0);
}

#[test]
fn over60_without_windows_is_mismatch() {
    let (log, mut reports) = over60_fixture();
    reports
        .get_mut("")
        .unwrap()
        .as_object_mut()
        .unwrap()
        .remove("windows");
    let v = over60_items(&log, &reports);
    let i = find(&v, "잘림 표시가 붙은 초 수");
    assert_eq!(i.verdict, Verdict::Mismatch);
    assert!(i.measured.is_nan());
    let note = i.note.as_deref().unwrap();
    assert!(note.contains("정답 서버의 실제 최대 "), "{note}");
}

#[test]
fn over60_without_long_sample_is_exec_failed() {
    let (mut log, reports) = over60_fixture();
    log.records.remove(0);
    assert!(matches!(
        over60_outcome(&log, &reports),
        CaseOutcome::ExecFailed(m) if m == NO_OVER60_REASON
    ));
}

#[test]
fn over60_near_cap_is_exec_failed() {
    let (mut log, reports) = over60_fixture();
    let mut near = rec(Instant::now(), 5_000, 59_500_000, 200);
    near.wall_read_us = T0 + 400_000;
    near.wall_sent_us = Some(T0 + 3_500_000);
    near.wall_after_us = Some(T0 + 3_500_100);
    log.records.push(near);
    assert!(matches!(
        over60_outcome(&log, &reports),
        CaseOutcome::ExecFailed(m) if m == NEAR_CAP_REASON
    ));
}

fn set_long_latency(log: &mut CaseLog, us: u64) {
    let r = &mut log.records[0];
    let at = r.t_read + Duration::from_micros(us);
    r.t_head = Some(at);
    r.t_last = Some(at);
}

#[test]
fn over60_cap_boundaries() {
    let (mut log, reports) = over60_fixture();
    let mut at_59 = rec(Instant::now(), 5_000, 59_000_000, 200);
    at_59.wall_read_us = T0 + 400_000;
    at_59.wall_sent_us = Some(T0 + 3_500_000);
    at_59.wall_after_us = Some(T0 + 3_500_100);
    log.records.push(at_59);
    assert!(matches!(
        over60_outcome(&log, &reports),
        CaseOutcome::ExecFailed(m) if m == NEAR_CAP_REASON
    ));

    let (mut log, reports) = over60_fixture();
    set_long_latency(&mut log, 60_000_000);
    assert!(!matches!(
        over60_outcome(&log, &reports),
        CaseOutcome::ExecFailed(m) if m == NO_OVER60_REASON || m == NEAR_CAP_REASON
    ));

    let (mut log, reports) = over60_fixture();
    set_long_latency(&mut log, 59_999_999);
    assert!(matches!(
        over60_outcome(&log, &reports),
        CaseOutcome::ExecFailed(m) if m == NEAR_CAP_REASON
    ));
}

#[test]
fn over60_second_rows_carry_capped() {
    let (log, reports) = over60_fixture();
    let rows = second_rows(&over60_case(), &log, &reports).unwrap();
    let rows = rows.as_array().unwrap();
    let last = rows.iter().find(|r| r["sec"] == 61).unwrap();
    assert_eq!(last["handicap"]["capped"], json!(true));
    assert_eq!(rows[0]["handicap"]["capped"], json!(false));
}

#[test]
fn timeaxis_b_constants_are_pinned() {
    let full = Tolerances::for_os("macos", Suite::Full);
    let short = Tolerances::for_os("macos", Suite::Short);
    let stats = [
        Stat::Min,
        Stat::Mean,
        Stat::P50,
        Stat::P90,
        Stat::P95,
        Stat::P99,
    ];
    let steady_header = [900, 600, 700, 700, 800, 1_000];
    let steady_body = [900, 800, 800, 800, 900, 1_000];
    let over60_header = [700, 1_000, 600, 1_400, 1_500, 1_400];
    let over60_body = [700, 1_000, 700, 1_400, 1_600, 1_400];
    for (at, st) in stats.into_iter().enumerate() {
        assert_eq!(full.a_us("steady", st), Some(steady_header[at]), "{st:?}");
        assert_eq!(
            full.body_a_us("steady", st),
            Some(steady_body[at]),
            "{st:?}"
        );
        assert_eq!(full.a_us("over60", st), Some(over60_header[at]), "{st:?}");
        assert_eq!(
            full.body_a_us("over60", st),
            Some(over60_body[at]),
            "{st:?}"
        );
        let short_want = (st == Stat::P50).then_some(10_000);
        assert_eq!(short.a_us("steady", st), short_want, "{st:?}");
        assert_eq!(short.body_a_us("steady", st), short_want, "{st:?}");
    }
    for id in ["steady", "over60"] {
        assert_eq!(full.a_us(id, Stat::Max), None, "{id}");
        assert_eq!(full.body_a_us(id, Stat::Max), None, "{id}");
    }
    assert_eq!(full.stdev_a_us("steady"), Some((300, 300)));
    assert_eq!(full.stdev_a_us("over60"), Some((300, 1_100)));
    assert_eq!(short.stdev_a_us("steady"), None);
    assert_eq!(full.second_mean_a_us("steady"), Some(1_000));
    assert_eq!(full.second_pct_a_ms("steady", Stat::P50), Some(1));
    assert_eq!(full.second_pct_a_ms("steady", Stat::P95), Some(1));
    assert_eq!(full.second_pct_a_ms("steady", Stat::P99), None);
    assert_eq!(full.second_mean_a_us("over60"), None);
    assert_eq!(short.second_mean_a_us("steady"), None);
}

#[test]
fn second_frame_spans_sent_seconds_plus_stray() {
    use handicap_verify::compare::second_frame;
    // 기록 둘: 읽은 초 100·보낸 초 101, 읽은 초 105·보낸 초 107. 기준 초 = 가장 이른 읽은 초.
    let base = Instant::now();
    let first = Record {
        wall_read_us: 100_000_000,
        wall_sent_us: Some(101_500_000),
        ..rec(base, 0, 100, 200)
    };
    let second = Record {
        wall_read_us: 105_000_000,
        wall_sent_us: Some(107_000_000),
        ..rec(base, 1, 100, 200)
    };
    let log = CaseLog {
        records: vec![first, second],
        overflowed: false,
    };
    let f = second_frame(&log).unwrap();
    assert_eq!((f.base, f.span), (100, 41..=167));
    assert_eq!(second_frame(&CaseLog::default()), None);
}
