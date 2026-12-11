use std::time::{Duration, Instant};

use handicap_verify::compare::Unit;
use handicap_verify::record::{CaseLog, Ending, Record, Tags};
use handicap_verify::stats::truth_stats;
use handicap_verify::tools::{
    ALL_TOOLS, Cell, CellState, Lat, NO_ANSWER_REASON, RowGroup, Side, ToolKind, ToolRow, Truth,
    Values, build_rows, first_version, order_for, truth_of,
};

fn truth_with(requests: u64, p50: u64) -> Truth {
    let s = truth_stats(vec![p50]).unwrap();
    Truth {
        requests,
        codes: [requests, 0, 0, 0, 0],
        body: s.clone(),
        header: s,
        error_responses: 0,
        new_conn_requests: 0,
    }
}

fn lat_p50(p50: f64) -> Lat {
    Lat::Stats([p50; 7])
}

/// 나머지 통계는 p50과 같은 값으로 채운다.
fn side(
    tool: ToolKind,
    requests_truth: u64,
    requests_measured: u64,
    body_truth_p50: u64,
    body_measured_p50: f64,
    header: Lat,
) -> Side {
    Side {
        tool,
        truth: truth_with(requests_truth, body_truth_p50),
        values: Values {
            requests: requests_measured as f64,
            codes: [requests_measured as f64, 0.0, 0.0, 0.0, 0.0],
            body: lat_p50(body_measured_p50),
            header,
        },
    }
}

fn row<'a>(rows: &'a [ToolRow], label: &str) -> &'a ToolRow {
    rows.iter()
        .find(|r| r.label == label)
        .unwrap_or_else(|| panic!("줄 {label} 없음"))
}

fn count_pair(truth: u64, h: u64, k: u64) -> Vec<Side> {
    vec![
        side(
            ToolKind::Handicap,
            truth,
            h,
            20_000,
            20_000.0,
            lat_p50(20_000.0),
        ),
        side(ToolKind::K6, truth, k, 20_000, 20_000.0, lat_p50(20_000.0)),
    ]
}

#[test]
fn order_rotates_by_position() {
    use ToolKind::*;
    assert_eq!(order_for(0, &ALL_TOOLS), [Handicap, K6, JMeter]);
    assert_eq!(order_for(1, &ALL_TOOLS), [K6, JMeter, Handicap]);
    assert_eq!(order_for(2, &ALL_TOOLS), [JMeter, Handicap, K6]);
    assert_eq!(order_for(3, &ALL_TOOLS), [Handicap, K6, JMeter]);
    assert_eq!(order_for(4, &ALL_TOOLS), [K6, JMeter, Handicap]);
}

#[test]
fn tool_names_and_keys() {
    assert_eq!(ToolKind::Handicap.name(), "handicap");
    assert_eq!(ToolKind::K6.name(), "k6");
    assert_eq!(ToolKind::Handicap.title(), "Handicap");
    assert_eq!(ToolKind::K6.title(), "k6");
    assert_eq!(ToolKind::Handicap.resolution_us(), 0.0);
    assert_eq!(ToolKind::K6.resolution_us(), 0.0);
    assert_eq!(ToolKind::Handicap.case_key("fixed"), "fixed");
    assert_eq!(ToolKind::K6.case_key("fixed"), "fixed-k6");
}

#[test]
fn version_is_first_dotted_triple() {
    assert_eq!(
        first_version(b"k6 v2.4.0 (commit/devel, go1.27.4, darwin/arm64)").as_deref(),
        Some("2.4.0")
    );
    assert_eq!(first_version(b"no digits here"), None);
    assert_eq!(first_version(b"1.2 then 3.4.5"), Some("3.4.5".into()));
    let mut far = vec![b' '; 4096];
    far.extend_from_slice(b"9.9.9");
    assert_eq!(first_version(&far), None);
}

#[test]
fn version_longer_than_32_bytes_is_rejected() {
    // 16 + 1 + 15 = 32바이트는 통과, 33바이트는 None.
    let at_limit = format!("{}.1.{}", "1".repeat(16), "2".repeat(13));
    assert_eq!(at_limit.len(), 32);
    assert_eq!(
        first_version(at_limit.as_bytes()).as_deref(),
        Some(at_limit.as_str())
    );
    let over = format!("{}.1.{}", "1".repeat(16), "2".repeat(14));
    assert_eq!(over.len(), 33);
    assert_eq!(first_version(over.as_bytes()), None);
}

#[test]
fn count_mark_is_strict() {
    // 정답 100 / H 103(차이 3) / k6 102(차이 2) → true
    let rows = build_rows(&count_pair(100, 103, 102), true);
    assert_eq!(row(&rows, "요청 수").handicap_largest, Some(true));
    // H 102 / k6 102 → false(같으면 표시하지 않는다)
    let rows = build_rows(&count_pair(100, 102, 102), true);
    assert_eq!(row(&rows, "요청 수").handicap_largest, Some(false));
    // H 100 / k6 100 → false
    let rows = build_rows(&count_pair(100, 100, 100), true);
    assert_eq!(row(&rows, "요청 수").handicap_largest, Some(false));
}

fn latency_pair(h_diff: f64) -> Vec<Side> {
    vec![
        side(
            ToolKind::Handicap,
            100,
            100,
            20_000,
            20_000.0 + h_diff,
            lat_p50(20_000.0),
        ),
        side(ToolKind::K6, 100, 100, 20_000, 20_100.0, lat_p50(20_000.0)),
    ]
}

#[test]
fn latency_mark_has_margin() {
    // 정답 p50 20,000µs → 여유 = 20 + 1 = 21. k6 차이 +100.
    let rows = build_rows(&latency_pair(121.0), true);
    assert_eq!(row(&rows, "본문까지 p50").handicap_largest, Some(false));
    let rows = build_rows(&latency_pair(122.0), true);
    assert_eq!(row(&rows, "본문까지 p50").handicap_largest, Some(true));
    let rows = build_rows(&latency_pair(-122.0), true);
    assert_eq!(row(&rows, "본문까지 p50").handicap_largest, Some(true));
}

#[test]
fn mark_is_none_when_it_cannot_be_compared() {
    // complete=false → 모든 줄 None
    let rows = build_rows(&latency_pair(500.0), false);
    assert!(rows.iter().all(|r| r.handicap_largest.is_none()));
    // sides가 Handicap뿐 → None
    let only_h = vec![side(
        ToolKind::Handicap,
        100,
        103,
        20_000,
        20_500.0,
        lat_p50(20_000.0),
    )];
    let rows = build_rows(&only_h, true);
    assert!(rows.iter().all(|r| r.handicap_largest.is_none()));
    // Handicap body = NotApplicable → 본문까지 줄 None, 요청 수 줄은 Some
    let mut sides = count_pair(100, 103, 102);
    sides[0].values.body = Lat::NotApplicable;
    let rows = build_rows(&sides, true);
    assert_eq!(row(&rows, "본문까지 p50").handicap_largest, None);
    assert_eq!(row(&rows, "요청 수").handicap_largest, Some(true));
    // k6 body·header = NotApplicable → 응답 시간 줄 None
    let mut sides = count_pair(100, 103, 102);
    sides[1].values.body = Lat::NotApplicable;
    sides[1].values.header = Lat::NotApplicable;
    let rows = build_rows(&sides, true);
    assert_eq!(row(&rows, "본문까지 p50").handicap_largest, None);
    assert_eq!(row(&rows, "헤더까지 p50").handicap_largest, None);
    assert_eq!(row(&rows, "요청 수").handicap_largest, Some(true));
}

#[test]
fn status_rows_only_when_something_is_nonzero() {
    // 정답·값 모두 200만 있는 두 side → 「상태 코드 200」 줄만
    let rows = build_rows(&count_pair(100, 100, 100), true);
    let labels: Vec<&str> = rows.iter().map(|r| r.label.as_str()).collect();
    assert!(labels.contains(&"상태 코드 200"));
    for gone in [
        "상태 코드 404",
        "상태 코드 500",
        "응답 없음(상태 0)",
        "그 밖의 상태 코드",
    ] {
        assert!(!labels.contains(&gone), "{gone}");
    }
    // k6 값에만 그 밖 1 → 「그 밖의 상태 코드」 줄이 생기고 Handicap 칸은 Value{0,0}
    let mut sides = count_pair(100, 100, 100);
    sides[1].values.codes[4] = 1.0;
    let rows = build_rows(&sides, true);
    let r = row(&rows, "그 밖의 상태 코드");
    assert_eq!(r.unit, Unit::Count);
    assert_eq!(
        r.cells[0],
        Cell {
            tool: ToolKind::Handicap,
            state: CellState::Value {
                truth: 0.0,
                measured: 0.0
            }
        }
    );
    assert_eq!(
        r.cells[1],
        Cell {
            tool: ToolKind::K6,
            state: CellState::Value {
                truth: 0.0,
                measured: 1.0
            }
        }
    );
}

#[test]
fn rows_are_in_the_fixed_order_with_fixed_labels() {
    let mut sides = count_pair(100, 100, 100);
    for s in &mut sides {
        s.truth.codes = [10, 20, 30, 40, 50];
        s.values.codes = [10.0, 20.0, 30.0, 40.0, 50.0];
    }
    let rows = build_rows(&sides, true);
    let mut want: Vec<String> = [
        "요청 수",
        "상태 코드 200",
        "상태 코드 404",
        "상태 코드 500",
        "응답 없음(상태 0)",
        "그 밖의 상태 코드",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    for basis in ["본문까지", "헤더까지"] {
        for stat in ["최소", "평균", "p50", "p90", "p95", "p99", "최대"] {
            want.push(format!("{basis} {stat}"));
        }
    }
    let got: Vec<String> = rows.iter().map(|r| r.label.clone()).collect();
    assert_eq!(got, want);
    assert_eq!(got.len(), 20);
    for r in &rows {
        let tools: Vec<ToolKind> = r.cells.iter().map(|c| c.tool).collect();
        assert_eq!(tools, [ToolKind::Handicap, ToolKind::K6]);
    }
    assert_eq!(rows[0].unit, Unit::Count);
    assert_eq!(rows[6].unit, Unit::Micros);
}

fn at(base: Instant, i: u64, head_us: u64, last_us: u64, status: u16, first: bool) -> Record {
    let t_read = base + Duration::from_millis(i);
    Record {
        seq: i,
        first_on_conn: first,
        t_read,
        wall_read_us: 0,
        wall_sent_us: None,
        wall_after_us: None,
        t_head: Some(t_read + Duration::from_micros(head_us)),
        t_last: Some(t_read + Duration::from_micros(last_us)),
        status,
        body_bytes: 0,
        ending: Ending::Responded,
        tags: Tags::default(),
        mark: 0,
    }
}

fn closed_before(base: Instant, i: u64) -> Record {
    Record {
        t_head: None,
        t_last: None,
        status: 0,
        ending: Ending::ClosedBeforeResponse,
        ..at(base, i, 0, 0, 0, false)
    }
}

#[test]
fn truth_of_counts_from_the_log() {
    let base = Instant::now();
    let log = CaseLog {
        records: vec![
            at(base, 0, 100, 200, 200, true),
            at(base, 1, 100, 200, 200, false),
            at(base, 2, 100, 200, 200, false),
            at(base, 3, 100, 200, 200, false),
            at(base, 4, 100, 200, 500, false),
            closed_before(base, 5),
            at(base, 6, 100, 200, 418, false),
            closed_during_body(base, 7),
        ],
        overflowed: false,
    };
    let t = truth_of(&log).unwrap();
    assert_eq!(t.requests, 8);
    assert_eq!(t.codes, [4, 0, 1, 1, 1]);
    assert_eq!(t.error_responses, 3);
    assert_eq!(t.new_conn_requests, 1);
    assert_eq!(t.body.n, 7);
    assert_eq!(t.header.n, 7);
    assert_eq!((t.body.min_us, t.body.max_us), (150, 200));
    assert_eq!((t.header.min_us, t.header.max_us), (60, 100));
}

/// 머리는 보냈고 본문 도중에 끊긴 기록 — 정답 서버는 본문 조각을 쓰기 전에 `t_last`를 적는다.
fn closed_during_body(base: Instant, i: u64) -> Record {
    Record {
        ending: Ending::ClosedDuringBody,
        ..at(base, i, 60, 150, 200, false)
    }
}

#[test]
fn truth_of_without_any_head_is_an_error() {
    let base = Instant::now();
    let log = CaseLog {
        records: vec![closed_before(base, 0), closed_before(base, 1)],
        overflowed: false,
    };
    assert_eq!(truth_of(&log).unwrap_err(), NO_ANSWER_REASON);
}

mod handicap_values {
    use std::collections::BTreeMap;

    use handicap_verify::cases::{CaseSpec, STEP_ID, Suite, suite};
    use handicap_verify::compare::{NO_REPORT_VALUE, handicap_tool_values};
    use handicap_verify::tools::Lat;
    use serde_json::{Value, json};

    fn case(id: &str) -> CaseSpec {
        suite(Suite::Full)
            .into_iter()
            .find(|s| s.id == id)
            .unwrap_or_else(|| panic!("시험 {id} 없음"))
    }

    /// 일곱 통계가 `base + 0..6`인 통계 블록.
    fn stats(base: u64) -> Value {
        json!({
            "min_us": base, "mean_us": base + 1, "p50_us": base + 2, "p90_us": base + 3,
            "p95_us": base + 4, "p99_us": base + 5, "max_us": base + 6, "stdev_us": 0,
            "capped": false
        })
    }

    fn report(count: u64, dist: Value, body: u64, header: u64) -> Value {
        json!({
            "summary": { "count": count, "stats": stats(body) },
            "status_distribution": dist,
            "latency_basis": {
                "selected": "body",
                "steps": [{ "step_id": STEP_ID, "header": stats(header), "body": stats(body) }]
            }
        })
    }

    fn seven(base: f64) -> [f64; 7] {
        [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0].map(|d| base + d)
    }

    /// 요청 수·상태 코드는 기존 요청 수 줄이 읽는 리포트(표본 목록의 첫째, `errors`는 `passed`)에서,
    /// 응답 시간은 「모든 요청」 표본(`all`)에서 읽는다(R9).
    #[test]
    fn handicap_values_read_all_sample_when_case_has_it() {
        let errors = case("errors");
        assert_eq!(errors.samples.first(), Some(&"passed"));
        let mut reports = BTreeMap::from([
            (
                "passed".to_string(),
                report(8, json!({"200": 5, "500": 3}), 500, 50),
            ),
            (
                "all".to_string(),
                report(9, json!({"200": 6, "500": 3}), 1000, 100),
            ),
        ]);
        let v = handicap_tool_values(&errors, &reports, 3).unwrap();
        assert_eq!(v.requests, 8.0);
        assert_eq!(v.codes, [5.0, 0.0, 3.0, 0.0, 0.0]);
        assert_eq!(v.body, Lat::Stats(seven(1000.0)));
        assert_eq!(v.header, Lat::Stats(seven(100.0)));

        reports.remove("all");
        assert_eq!(
            handicap_tool_values(&errors, &reports, 3),
            Err(NO_REPORT_VALUE)
        );
    }

    #[test]
    fn handicap_values_fold_other_codes() {
        let dist = json!({"200": 7, "404": 1, "418": 2, "503": 3, "abc": 9});
        let reports = BTreeMap::from([(String::new(), report(22, dist, 10, 5))]);
        let v = handicap_tool_values(&case("fixed"), &reports, 0).unwrap();
        assert_eq!(v.codes, [7.0, 1.0, 0.0, 0.0, 5.0]);
        assert_eq!(v.requests, 22.0);
    }

    #[test]
    fn handicap_values_zero_code_is_no_response_slot() {
        let reports = BTreeMap::from([(String::new(), report(3, json!({"0": 3}), 10, 5))]);
        let v = handicap_tool_values(&case("fixed"), &reports, 3).unwrap();
        assert_eq!(v.codes, [0.0, 0.0, 0.0, 3.0, 0.0]);
    }

    #[test]
    fn handicap_latency_is_not_applicable_when_default_sample_case_saw_errors() {
        let reports =
            BTreeMap::from([(String::new(), report(4, json!({"200": 3, "500": 1}), 10, 5))]);
        let v = handicap_tool_values(&case("fixed"), &reports, 1).unwrap();
        assert_eq!(v.requests, 4.0);
        assert_eq!(v.body, Lat::NotApplicable);
        assert_eq!(v.header, Lat::NotApplicable);
    }

    #[test]
    fn handicap_values_missing_stat_is_err() {
        let one = |r: Value| BTreeMap::from([(String::new(), r)]);
        let fixed = case("fixed");

        let mut r = report(4, json!({"200": 4}), 10, 5);
        r["summary"]["stats"]
            .as_object_mut()
            .unwrap()
            .remove("p99_us");
        assert_eq!(
            handicap_tool_values(&fixed, &one(r), 0),
            Err(NO_REPORT_VALUE)
        );

        let mut r = report(4, json!({"200": 4}), 10, 5);
        r["latency_basis"]["steps"][0]["header"] = Value::Null;
        assert_eq!(
            handicap_tool_values(&fixed, &one(r), 0),
            Err(NO_REPORT_VALUE)
        );

        let mut r = report(4, json!({"200": 4}), 10, 5);
        r["summary"]["stats"]["p50_us"] = json!(-1);
        assert_eq!(
            handicap_tool_values(&fixed, &one(r), 0),
            Err(NO_REPORT_VALUE)
        );

        let mut r = report(4, json!({"200": 4}), 10, 5);
        r["status_distribution"] = json!([1]);
        assert_eq!(
            handicap_tool_values(&fixed, &one(r), 0),
            Err(NO_REPORT_VALUE)
        );

        assert_eq!(
            handicap_tool_values(&fixed, &BTreeMap::new(), 0),
            Err(NO_REPORT_VALUE)
        );
    }
}

#[test]
fn jmeter_names_and_key() {
    assert_eq!(ToolKind::JMeter.name(), "jmeter");
    assert_eq!(ToolKind::JMeter.title(), "JMeter");
    assert_eq!(ToolKind::JMeter.resolution_us(), 1000.0);
    assert_eq!(ToolKind::JMeter.case_key("fixed"), "fixed-jmeter");
}

fn three_tools(h_diff: f64) -> Vec<Side> {
    vec![
        side(
            ToolKind::Handicap,
            100,
            100,
            20_000,
            20_000.0 + h_diff,
            lat_p50(20_000.0),
        ),
        side(ToolKind::K6, 100, 100, 20_000, 20_100.0, lat_p50(20_000.0)),
        side(
            ToolKind::JMeter,
            100,
            100,
            20_000,
            20_100.0,
            Lat::NotApplicable,
        ),
    ]
}

#[test]
fn jmeter_resolution_widens_the_latency_margin() {
    // 문턱 = 차이 100 + 20 + 1 + 1000 = 1121
    let rows = build_rows(&three_tools(1121.0), true);
    assert_eq!(row(&rows, "본문까지 p50").handicap_largest, Some(false));
    let rows = build_rows(&three_tools(1122.0), true);
    assert_eq!(row(&rows, "본문까지 p50").handicap_largest, Some(true));
    // JMeter 없이 k6만: 문턱 121
    let mut sides = three_tools(122.0);
    sides.pop();
    let rows = build_rows(&sides, true);
    assert_eq!(row(&rows, "본문까지 p50").handicap_largest, Some(true));
    let mut sides = three_tools(121.0);
    sides.pop();
    let rows = build_rows(&sides, true);
    assert_eq!(row(&rows, "본문까지 p50").handicap_largest, Some(false));
}

#[test]
fn header_rows_are_compared_with_k6_only() {
    let mut sides = three_tools(0.0);
    sides[0].values.header = lat_p50(20_122.0);
    sides[1].values.header = lat_p50(20_100.0);
    let rows = build_rows(&sides, true);
    let r = row(&rows, "헤더까지 p50");
    assert_eq!(r.handicap_largest, Some(true));
    let j = r.cells.iter().find(|c| c.tool == ToolKind::JMeter).unwrap();
    assert_eq!(j.state, CellState::NotApplicable);

    // Handicap·JMeter 둘뿐이면 헤더까지 줄은 모두 None, 본문까지 줄은 Some
    let mut sides = three_tools(5_000.0);
    sides.remove(1);
    let rows = build_rows(&sides, true);
    for stat in ["최소", "평균", "p50", "p90", "p95", "p99", "최대"] {
        assert_eq!(
            row(&rows, &format!("헤더까지 {stat}")).handicap_largest,
            None,
            "{stat}"
        );
        assert!(
            row(&rows, &format!("본문까지 {stat}"))
                .handicap_largest
                .is_some(),
            "{stat}"
        );
    }
}

#[test]
fn count_mark_needs_to_beat_every_tool() {
    let sides = |j: u64| {
        let mut v = count_pair(100, 103, 101);
        v.push(side(
            ToolKind::JMeter,
            100,
            j,
            20_000,
            20_000.0,
            Lat::NotApplicable,
        ));
        v
    };
    let rows = build_rows(&sides(103), true);
    assert_eq!(row(&rows, "요청 수").handicap_largest, Some(false));
    let rows = build_rows(&sides(102), true);
    assert_eq!(row(&rows, "요청 수").handicap_largest, Some(true));
}

#[test]
fn rows_carry_their_group_and_short_label() {
    let rows = build_rows(&count_pair(10, 10, 10), true);
    let groups: Vec<RowGroup> = rows.iter().map(|r| r.group).collect();
    assert_eq!(groups.iter().filter(|g| **g == RowGroup::Body).count(), 7);
    assert_eq!(groups.iter().filter(|g| **g == RowGroup::Header).count(), 7);
    assert!(
        groups.windows(2).all(|w| (w[0] as u8) <= (w[1] as u8)),
        "무리는 건수 → 본문까지 → 헤더까지 차례"
    );
    let body_min = rows.iter().find(|r| r.label == "본문까지 최소").unwrap();
    assert_eq!(
        (body_min.group, body_min.short_label()),
        (RowGroup::Body, "최소")
    );
    let count = &rows[0];
    assert_eq!(
        (count.group, count.short_label()),
        (RowGroup::Count, "요청 수")
    );
}
