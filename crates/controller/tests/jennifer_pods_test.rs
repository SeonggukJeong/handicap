use handicap_controller::jennifer::client::gzip;
use handicap_controller::jennifer::pods::{
    MAX_POD_NAME_BYTES, MAX_PODS, PodSeries, PodSeriesBuilder, PodStat, PodSummary,
    PodSummaryBuilder, spark_bucket_of, spark_buckets,
};
use handicap_controller::store::jennifer::SampleRow;

fn body(items: &[(&str, &str)]) -> Vec<u8> {
    let parts: Vec<String> = items
        .iter()
        .map(|(name, rest)| {
            if rest.is_empty() {
                format!(r#"{{"instanceName":"{name}"}}"#)
            } else {
                format!(r#"{{"instanceName":"{name}",{rest}}}"#)
            }
        })
        .collect();
    gzip(format!(r#"{{"result":[{}]}}"#, parts.join(",")).as_bytes())
}

fn row(seq: i64, recv_ms: i64, ok: bool, body_gz: Option<Vec<u8>>) -> SampleRow {
    SampleRow {
        seq,
        sent_ms: recv_ms - 100,
        recv_ms,
        ok,
        body_gz,
    }
}

fn run(t0: i64, end_ms: i64, poll: u32, rows: Vec<SampleRow>) -> PodSummary {
    let mut b = PodSummaryBuilder::new(t0, end_ms, poll);
    for r in rows {
        b.push(r);
    }
    b.finish()
}

fn fixture_rows() -> Vec<SampleRow> {
    vec![
        row(0, 2_000, false, None),
        row(
            1,
            7_000,
            true,
            Some(body(&[
                (
                    "a",
                    r#""procCPU":0.10,"heapUsed":100,"procMemory":200,"tps":2"#,
                ),
                (
                    "b",
                    r#""procCPU":0.30,"heapUsed":90,"procMemory":210,"tps":4"#,
                ),
            ])),
        ),
        row(
            2,
            12_000,
            true,
            Some(body(&[
                (
                    "a",
                    r#""procCPU":0.20,"heapUsed":110,"procMemory":220,"tps":4"#,
                ),
                ("b", r#""procCPU":0.10,"heapUsed":95,"procMemory":205"#),
                ("a", r#""procCPU":9.9"#),
            ])),
        ),
        row(
            3,
            17_000,
            true,
            Some(body(&[
                (
                    "a",
                    r#""procCPU":0.40,"heapUsed":105,"procMemory":230,"tps":6"#,
                ),
                (
                    "c",
                    r#""procCPU":0.05,"heapUsed":200,"procMemory":60,"tps":1"#,
                ),
            ])),
        ),
        row(
            4,
            22_000,
            true,
            Some(body(&[
                ("a", r#""procCPU":5.0"#),
                ("d", r#""procCPU":7.0"#),
            ])),
        ),
    ]
}

fn build_f() -> PodSummary {
    run(0, 20_000, 5, fixture_rows())
}

fn names(s: &PodSummary) -> Vec<&str> {
    s.pods.iter().map(|p| p.name.as_str()).collect()
}

fn pod<'a>(s: &'a PodSummary, name: &str) -> &'a PodStat {
    s.pods.iter().find(|p| p.name == name).unwrap()
}

#[test]
fn summary_exact_values() {
    let s = build_f();
    assert_eq!(s.slots, 5);
    assert!(!s.truncated);
    assert_eq!(names(&s), ["a", "b", "c"]);
    let a = pod(&s, "a");
    assert_eq!(
        (a.cpu_max, a.heap_max, a.mem_max),
        (Some(0.40), Some(110.0), Some(230.0))
    );
    assert_eq!(a.cpu_avg, Some((0.10 + 0.20 + 0.40) / 3.0));
    assert_eq!(a.tps_avg, Some(4.0));
    assert_eq!(
        (a.first_ms, a.last_ms, a.appeared, a.gone),
        (7_000, 17_000, false, false)
    );
    assert_eq!(a.cpu_spark, vec![None, Some(0.10), Some(0.20), Some(0.40)]);
    let b = pod(&s, "b");
    assert_eq!(b.tps_avg, Some(4.0));
    assert_eq!(
        (b.first_ms, b.last_ms, b.appeared, b.gone),
        (7_000, 12_000, false, true)
    );
    assert_eq!(b.cpu_spark, vec![None, Some(0.30), Some(0.10), None]);
    let c = pod(&s, "c");
    assert_eq!(
        (c.first_ms, c.last_ms, c.appeared, c.gone),
        (17_000, 17_000, true, false)
    );
    assert_eq!(s.top.proc_cpu, ["a", "b", "c"]);
    assert_eq!(s.top.heap_used, ["c", "a", "b"]);
    assert_eq!(s.top.proc_memory, ["a", "b", "c"]);
}

#[test]
fn appeared_uses_first_ok_slot() {
    let s = build_f();
    assert!(!pod(&s, "a").appeared);
    assert!(!pod(&s, "b").appeared);
    assert!(pod(&s, "c").appeared);
}

#[test]
fn top_ties_by_name_and_skips_none() {
    let s = run(
        0,
        10_000,
        5,
        vec![row(
            0,
            1_000,
            true,
            Some(body(&[
                ("a", r#""procCPU":0.1"#),
                ("w", r#""procCPU":0.9"#),
                ("x", r#""procCPU":0.5"#),
                ("y", r#""procCPU":0.5"#),
                ("q", r#""heapUsed":1"#),
            ])),
        )],
    );
    assert_eq!(s.top.proc_cpu, ["w", "x", "y"]);
    assert_eq!(s.top.heap_used, ["q"]);
}

#[test]
fn spark_bucket_math() {
    assert_eq!(spark_buckets(20_000, 5), 4);
    assert_eq!(spark_buckets(0, 5), 1);
    assert_eq!(spark_buckets(3_600_000, 5), 40);
    assert_eq!(spark_buckets(20_000, 60), 1);
    assert_eq!(spark_bucket_of(0, 20_000, 4), 0);
    assert_eq!(spark_bucket_of(20_000, 20_000, 4), 3);
    assert_eq!(spark_bucket_of(5_000, 20_000, 4), 0);
    assert_eq!(spark_bucket_of(5_001, 20_000, 4), 1);
}

#[test]
fn cap_sets_truncated() {
    let owned: Vec<String> = (0..=MAX_PODS).map(|i| format!("p{i:05}")).collect();
    let items: Vec<(&str, &str)> = owned
        .iter()
        .map(|n| (n.as_str(), r#""procCPU":0.5"#))
        .collect();
    let s = run(0, 10_000, 5, vec![row(0, 1_000, true, Some(body(&items)))]);
    assert_eq!(s.pods.len(), MAX_PODS);
    assert!(s.truncated);
}

#[test]
fn long_name_sets_truncated() {
    let long = "x".repeat(MAX_POD_NAME_BYTES + 1);
    let ok = "y".repeat(MAX_POD_NAME_BYTES);
    let s = run(
        0,
        10_000,
        5,
        vec![row(
            0,
            1_000,
            true,
            Some(body(&[
                (&long, r#""procCPU":0.5"#),
                (&ok, r#""procCPU":0.5"#),
            ])),
        )],
    );
    assert_eq!(s.pods.len(), 1);
    assert_eq!(s.pods[0].name, ok);
    assert!(s.truncated);
}

#[test]
fn name_with_escape_is_decoded() {
    let s = run(
        0,
        10_000,
        5,
        vec![row(
            0,
            1_000,
            true,
            Some(gzip(
                br#"{"result":[{"instanceName":"a\"b","procCPU":0.5}]}"#,
            )),
        )],
    );
    assert_eq!(names(&s), ["a\"b"]);
}

/// JSON 이스케이프 `A`(글자 `A`) — 6바이트.
fn esc_a() -> String {
    format!("{}u0041", '\\')
}

#[test]
fn name_over_the_raw_bound_is_truncated_not_kept() {
    let over = esc_a().repeat(MAX_POD_NAME_BYTES) + "z";
    assert_eq!(over.len(), 6 * MAX_POD_NAME_BYTES + 1);
    let json = format!(r#"{{"result":[{{"instanceName":"{over}","procCPU":0.5}}]}}"#);
    let s = run(
        0,
        10_000,
        5,
        vec![row(0, 1_000, true, Some(gzip(json.as_bytes())))],
    );
    assert!(s.pods.is_empty());
    assert!(s.truncated);
}

#[test]
fn name_exactly_at_the_raw_bound_is_kept() {
    let at = esc_a().repeat(MAX_POD_NAME_BYTES);
    assert_eq!(at.len(), 6 * MAX_POD_NAME_BYTES);
    let json = format!(r#"{{"result":[{{"instanceName":"{at}","procCPU":0.5}}]}}"#);
    let s = run(
        0,
        10_000,
        5,
        vec![row(0, 1_000, true, Some(gzip(json.as_bytes())))],
    );
    assert_eq!(s.pods.len(), 1);
    assert_eq!(s.pods[0].name, "A".repeat(MAX_POD_NAME_BYTES));
    assert!(!s.truncated);
}

#[test]
fn escaped_names_are_measured_after_decoding() {
    let fits = format!("{}z", r"\n".repeat(MAX_POD_NAME_BYTES - 1));
    let decoded_too_long = r"\n".repeat(MAX_POD_NAME_BYTES + 1);
    let raw_too_long = esc_a().repeat(MAX_POD_NAME_BYTES + 1);
    let json = format!(
        r#"{{"result":[{{"instanceName":"{fits}","procCPU":0.5}},{{"instanceName":"{decoded_too_long}","procCPU":0.5}},{{"instanceName":"{raw_too_long}","procCPU":0.5}}]}}"#
    );
    let s = run(
        0,
        10_000,
        5,
        vec![row(0, 1_000, true, Some(gzip(json.as_bytes())))],
    );
    assert_eq!(s.pods.len(), 1);
    assert_eq!(s.pods[0].name.len(), MAX_POD_NAME_BYTES);
    assert!(s.truncated);
}

#[test]
fn broken_row_is_failed_slot() {
    let s = run(
        0,
        20_000,
        5,
        vec![
            row(0, 2_000, true, Some(b"not gzip".to_vec())),
            row(
                1,
                7_000,
                true,
                Some(gzip(
                    br#"{"result":[{"instanceName":"z","procCPU":0.9}]} x"#,
                )),
            ),
            row(2, 12_000, true, Some(body(&[("a", r#""procCPU":0.5"#)]))),
            row(
                3,
                17_000,
                true,
                Some(body(&[
                    ("a", r#""procCPU":0.5"#),
                    ("b", r#""procCPU":0.5"#),
                ])),
            ),
        ],
    );
    assert_eq!(s.slots, 4);
    assert_eq!(names(&s), ["a", "b"]);
    assert!(!pod(&s, "a").appeared);
    assert!(pod(&s, "b").appeared);
}

#[test]
fn out_of_range_only_pod_does_not_take_a_place() {
    let owned: Vec<String> = (0..MAX_PODS).map(|i| format!("p{i:05}")).collect();
    let items: Vec<(&str, &str)> = owned
        .iter()
        .map(|n| (n.as_str(), r#""procCPU":0.5"#))
        .collect();
    let s = run(
        0,
        10_000,
        5,
        vec![
            row(0, 20_000, true, Some(body(&items))),
            row(1, 1_000, true, Some(body(&[("only", r#""procCPU":0.5"#)]))),
        ],
    );
    assert_eq!(names(&s), ["only"]);
    assert!(!s.truncated);
}

#[test]
fn empty_rows() {
    let s = run(0, 10_000, 5, vec![]);
    assert_eq!(s.slots, 0);
    assert!(s.pods.is_empty());
    assert!(s.top.proc_cpu.is_empty());
    assert!(s.top.heap_used.is_empty());
    assert!(s.top.proc_memory.is_empty());
    assert!(!s.truncated);
}

#[test]
fn failed_last_slot_does_not_make_earlier_pods_gone() {
    let s = run(
        0,
        20_000,
        5,
        vec![
            row(
                0,
                2_000,
                true,
                Some(body(&[
                    ("a", r#""procCPU":0.5"#),
                    ("b", r#""procCPU":0.5"#),
                ])),
            ),
            row(1, 7_000, true, Some(body(&[("a", r#""procCPU":0.5"#)]))),
            row(2, 12_000, true, Some(b"not gzip".to_vec())),
        ],
    );
    assert!(!pod(&s, "a").gone);
    assert!(pod(&s, "b").gone);
}

#[test]
fn body_failing_after_a_valid_item_contributes_nothing() {
    let s = run(
        0,
        20_000,
        5,
        vec![
            row(
                0,
                2_000,
                true,
                Some(body(&[
                    ("a", r#""procCPU":0.5"#),
                    ("b", r#""procCPU":0.5"#),
                ])),
            ),
            row(
                1,
                7_000,
                true,
                Some(gzip(
                    br#"{"result":[{"instanceName":"a","procCPU":9.9},{"instanceName":"x","procCPU":1e400}]}"#,
                )),
            ),
        ],
    );
    assert_eq!(names(&s), ["a", "b"]);
    assert_eq!(pod(&s, "a").cpu_max, Some(0.5));
    assert_eq!(pod(&s, "a").last_ms, 2_000);
    assert!(!pod(&s, "b").gone);
}

#[test]
fn new_pod_repeated_in_first_slot_keeps_first_occurrence() {
    let s = run(
        0,
        10_000,
        5,
        vec![row(
            0,
            1_000,
            true,
            Some(body(&[
                ("a", r#""procCPU":0.1"#),
                ("a", r#""procCPU":0.9,"tps":5"#),
            ])),
        )],
    );
    let a = pod(&s, "a");
    assert_eq!(
        (a.cpu_max, a.cpu_avg, a.tps_avg),
        (Some(0.1), Some(0.1), None)
    );
}

/// 이름으로 찾는 선 목록. 응답은 준 이름 순서의 배열이다.
struct Lines(Vec<PodSeries>);

impl std::ops::Index<&str> for Lines {
    type Output = PodSeries;
    fn index(&self, name: &str) -> &PodSeries {
        let found: Vec<&PodSeries> = self.0.iter().filter(|s| s.name == name).collect();
        assert_eq!(found.len(), 1, "{name}은 정확히 한 번 들어 있어야 한다");
        found[0]
    }
}

fn series(rows: Vec<SampleRow>, names: &[&str]) -> (usize, Lines) {
    let owned: Vec<String> = names.iter().map(|n| (*n).to_owned()).collect();
    let mut b = PodSeriesBuilder::new(&owned);
    for r in rows {
        b.push(r);
    }
    let (slots, lines) = b.finish();
    (slots, Lines(lines))
}

fn order(m: &Lines) -> Vec<&str> {
    m.0.iter().map(|s| s.name.as_str()).collect()
}

#[test]
fn series_exact_values() {
    let (slots, m) = series(fixture_rows(), &["a", "nope"]);
    assert_eq!(slots, 5);
    assert_eq!(
        m["a"].proc_cpu,
        vec![None, Some(0.10), Some(0.20), Some(0.40), Some(5.0)]
    );
    assert_eq!(
        m["a"].heap_used,
        vec![None, Some(100.0), Some(110.0), Some(105.0), None]
    );
    assert_eq!(
        m["a"].proc_memory,
        vec![None, Some(200.0), Some(220.0), Some(230.0), None]
    );
    assert_eq!(m["a"].response_time, vec![None; 5]);
    assert_eq!(m["nope"].proc_cpu, vec![None; 5]);
    assert_eq!(m["nope"].response_time, vec![None; 5]);
    assert_eq!(order(&m), ["a", "nope"]);
}

#[test]
fn series_follows_request_order() {
    let (_, m) = series(fixture_rows(), &["nope", "b", "a"]);
    assert_eq!(order(&m), ["nope", "b", "a"]);
    assert_eq!(m["b"].proc_cpu[1], Some(0.30));
}

#[test]
fn series_response_time_needs_tps() {
    let (_, m) = series(
        vec![
            row(
                0,
                1_000,
                true,
                Some(body(&[("a", r#""tps":0,"responseTime":9"#)])),
            ),
            row(
                1,
                6_000,
                true,
                Some(body(&[("a", r#""tps":2,"responseTime":9"#)])),
            ),
            row(2, 11_000, true, Some(body(&[("a", r#""responseTime":9"#)]))),
        ],
        &["a"],
    );
    assert_eq!(m["a"].response_time, vec![None, Some(9.0), None]);
}

#[test]
fn series_body_failing_after_a_valid_item_leaves_slot_empty() {
    let (slots, m) = series(
        vec![
            row(
                0,
                1_000,
                true,
                Some(body(&[(
                    "a",
                    r#""procCPU":0.5,"tps":1,"responseTime":3"#,
                )])),
            ),
            row(
                1,
                6_000,
                true,
                Some(gzip(
                    br#"{"result":[{"instanceName":"a","procCPU":9.9,"heapUsed":8,"procMemory":7,"tps":1,"responseTime":6},{"instanceName":"b","procCPU":1e400}]}"#,
                )),
            ),
            row(2, 11_000, true, Some(body(&[("b", r#""procCPU":0.2"#)]))),
        ],
        &["a", "b"],
    );
    assert_eq!(slots, 3);
    assert_eq!(m["a"].proc_cpu, vec![Some(0.5), None, None]);
    assert_eq!(m["a"].heap_used, vec![None, None, None]);
    assert_eq!(m["a"].proc_memory, vec![None, None, None]);
    assert_eq!(m["a"].response_time, vec![Some(3.0), None, None]);
    assert_eq!(m["b"].proc_cpu, vec![None, None, Some(0.2)]);
}

#[test]
fn series_failed_and_non_gzip_rows_are_empty_slots() {
    let (slots, m) = series(
        vec![
            row(0, 1_000, false, Some(body(&[("a", r#""procCPU":0.5"#)]))),
            row(1, 6_000, true, None),
            row(2, 11_000, true, Some(b"not gzip".to_vec())),
            row(3, 16_000, true, Some(body(&[("a", r#""procCPU":0.7"#)]))),
        ],
        &["a"],
    );
    assert_eq!(slots, 4);
    assert_eq!(m["a"].proc_cpu, vec![None, None, None, Some(0.7)]);
}
