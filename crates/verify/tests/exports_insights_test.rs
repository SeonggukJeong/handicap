use handicap_verify::compare::Verdict;
use handicap_verify::exports::{Compared, parse_csv};
use handicap_verify::exports_insights::compare_insights_csv;
use serde_json::{Value, json};

const HEAD: &str = "kind,severity,step_id,metric,value,pct,count,status_class,window_seconds,recommended,cause,recommended_workers,onset_second,achieved_per_sec,target_per_sec,runner_up_ms,error_kind,typical_in_flight,max_in_flight,drop_seconds,measured_seconds";

fn report(insights: Value) -> Value {
    json!({"insights": insights, "latency_basis": {"selected": "body"}})
}

fn csv(text: &str) -> Vec<Vec<String>> {
    parse_csv(text.as_bytes()).unwrap()
}

fn two() -> Value {
    json!([
        {"kind":"slowest_step","severity":"info","step_id":"s1","metric":"p95_ms","value":12.5,"runner_up_ms":3.0},
        {"kind":"status_class","severity":"warning","pct":0.25,"count":7,"status_class":"5xx"}
    ])
}

fn mk(pairs: &[(usize, &str)]) -> String {
    let mut cells = vec![""; 21];
    for (i, v) in pairs {
        cells[*i] = v;
    }
    cells.join(",")
}

fn r1() -> String {
    mk(&[
        (0, "slowest_step"),
        (1, "info"),
        (2, "s1"),
        (3, "p95_ms"),
        (4, "12.5"),
        (15, "3"),
    ])
}

fn r2() -> String {
    mk(&[
        (0, "status_class"),
        (1, "warning"),
        (5, "0.25"),
        (6, "7"),
        (7, "5xx"),
    ])
}

fn file(head: &str, rows: &[String], tail: Option<&str>) -> String {
    let mut s = format!("{head}\n");
    for r in rows {
        s.push_str(r);
        s.push('\n');
    }
    if let Some(t) = tail {
        s.push('\n');
        s.push_str(t);
        s.push('\n');
    }
    s
}

fn good() -> String {
    file(HEAD, &[r1(), r2()], Some("latency_basis,body"))
}

fn run(text: &str, rep: &Value) -> Compared {
    compare_insights_csv(&csv(text), rep, "", None, false)
}

fn drop_col(line: &str, idx: usize) -> String {
    line.split(',')
        .enumerate()
        .filter(|(i, _)| *i != idx)
        .map(|(_, c)| c)
        .collect::<Vec<_>>()
        .join(",")
}

#[test]
fn all_match_counts_cells() {
    let c = run(&good(), &report(two()));
    let labels: Vec<&str> = c.items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(
        labels,
        ["진단 CSV · 진단 줄", "진단 CSV · 응답 시간 기준 줄"]
    );
    assert_eq!(c.items[0].verdict, Verdict::Match);
    assert_eq!(c.items[1].verdict, Verdict::Match);
    assert_eq!(c.items[0].cells, Some(63));
    assert_eq!(c.items[1].cells, Some(1));
}

#[test]
fn basis_prefix_is_applied() {
    let c = compare_insights_csv(&csv(&good()), &report(two()), "steady", None, false);
    assert_eq!(c.items[0].label, "유지 구간 기준 진단 CSV · 진단 줄");
}

#[test]
fn no_insights_header_only() {
    let text = file(HEAD, &[], Some("latency_basis,body"));
    let c = run(&text, &report(json!([])));
    assert_eq!(c.items[0].verdict, Verdict::Match);
    assert_eq!(c.items[0].cells, Some(21));
}

#[test]
fn missing_list_is_mismatch_without_cells() {
    for rep in [
        json!({"latency_basis": {"selected": "body"}}),
        json!({"insights": 3, "latency_basis": {"selected": "body"}}),
    ] {
        let c = run(&good(), &rep);
        assert_eq!(c.items[0].verdict, Verdict::Mismatch);
        assert_eq!(c.items[0].cells, Some(0));
        assert_eq!(
            c.items[0].note.as_deref(),
            Some("리포트에 진단 목록이 없음")
        );
        assert_eq!(c.items[1].verdict, Verdict::Match);
    }
}

#[test]
fn too_many_insights_is_one_line() {
    let many: Vec<Value> = (0..10_001).map(|_| json!({})).collect();
    let c = run(&good(), &report(Value::Array(many)));
    assert_eq!(c.items[0].verdict, Verdict::Mismatch);
    assert_eq!(c.items[0].cells, Some(0));
    assert_eq!(
        c.items[0].note.as_deref(),
        Some("리포트의 진단이 너무 많음")
    );
}

#[test]
fn one_cell_differs() {
    let text = good().replace("12.5", "12.6");
    let c = run(&text, &report(two()));
    assert_eq!(c.items[0].verdict, Verdict::Mismatch);
    assert_eq!(c.items[0].measured, 1.0);
}

#[test]
fn last_row_missing() {
    let text = file(HEAD, &[r1()], Some("latency_basis,body"));
    let c = run(&text, &report(two()));
    assert_eq!(c.items[0].measured, 21.0);
}

#[test]
fn extra_row() {
    let text = file(HEAD, &[r1(), r2(), r2()], Some("latency_basis,body"));
    let c = run(&text, &report(two()));
    assert_eq!(c.items[0].measured, 1.0);
}

#[test]
fn header_column_missing() {
    let text = file(
        &drop_col(HEAD, 5),
        &[drop_col(&r1(), 5), drop_col(&r2(), 5)],
        Some("latency_basis,body"),
    );
    let c = run(&text, &report(two()));
    assert_eq!(c.items[0].measured, 3.0);
}

#[test]
fn unknown_header() {
    let text = file(
        &format!("{HEAD},zzz"),
        &[format!("{},", r1()), format!("{},", r2())],
        Some("latency_basis,body"),
    );
    let c = run(&text, &report(two()));
    assert_eq!(c.items[0].measured, 1.0);
}

#[test]
fn row_longer_than_header() {
    let text = file(
        HEAD,
        &[format!("{},x", r1()), r2()],
        Some("latency_basis,body"),
    );
    let c = run(&text, &report(two()));
    assert_eq!(c.items[0].measured, 1.0);
}

#[test]
fn swapped_order_is_mismatch() {
    let text = file(HEAD, &[r2(), r1()], Some("latency_basis,body"));
    let c = run(&text, &report(two()));
    assert_eq!(c.items[0].verdict, Verdict::Mismatch);
    assert!(c.items[0].measured >= 2.0);
}

#[test]
fn guard_prefix_in_csv() {
    let rep = report(json!([
        {"kind":"k","severity":"info","step_id":"=1+1","error_kind":"-x"}
    ]));
    let ok = file(
        HEAD,
        &[mk(&[(0, "k"), (1, "info"), (2, "'=1+1"), (16, "'-x")])],
        Some("latency_basis,body"),
    );
    assert_eq!(run(&ok, &rep).items[0].verdict, Verdict::Match);
    let bad = file(
        HEAD,
        &[mk(&[(0, "k"), (1, "info"), (2, "=1+1"), (16, "'-x")])],
        Some("latency_basis,body"),
    );
    assert_eq!(run(&bad, &rep).items[0].verdict, Verdict::Mismatch);
}

#[test]
fn null_key_is_unreadable() {
    let rep = report(json!([{"kind":"k","severity":"info","pct":null}]));
    let text = file(
        HEAD,
        &[mk(&[(0, "k"), (1, "info")])],
        Some("latency_basis,body"),
    );
    let c = run(&text, &rep);
    assert_eq!(c.items[0].verdict, Verdict::Mismatch);
    assert_eq!(c.items[0].measured, 1.0);
}

#[test]
fn non_object_insight() {
    let text = file(HEAD, &[mk(&[])], Some("latency_basis,body"));
    let c = run(&text, &report(json!([5])));
    assert_eq!(c.items[0].measured, 21.0);
}

#[test]
fn latency_value_differs() {
    let text = file(HEAD, &[r1(), r2()], Some("latency_basis,header"));
    let c = run(&text, &report(two()));
    assert_eq!(c.items[0].verdict, Verdict::Match);
    assert_eq!(c.items[1].verdict, Verdict::Mismatch);
}

#[test]
fn latency_block_missing() {
    let text = file(HEAD, &[r1(), r2()], None);
    let c = run(&text, &report(two()));
    assert_eq!(c.items[1].verdict, Verdict::Mismatch);
}

#[test]
fn no_latency_in_report_makes_tail_extra() {
    let rep = json!({"insights": two()});
    let c = run(&good(), &rep);
    assert_eq!(c.items.len(), 1);
    assert_eq!(c.items[0].measured, 1.0);
}

#[test]
fn blank_line_inside_body_splits_block() {
    let text = format!("{HEAD}\n{}\n\n{}\n\nlatency_basis,body\n", r1(), r2());
    let c = run(&text, &report(two()));
    assert_eq!(c.items[0].measured, 22.0);
}

#[test]
fn many_extra_rows_are_capped() {
    let rows: Vec<String> = (0..30_000).map(|_| r1()).collect();
    let text = file(HEAD, &rows, Some("latency_basis,body"));
    let c = compare_insights_csv(&csv(&text), &report(json!([])), "", None, true);
    assert_eq!(c.items[0].measured, 30000.0);
    assert_eq!(c.items[0].details.len(), 21);
    let blank = c
        .checks
        .iter()
        .filter(|k| k.bundle == "진단 줄" && k.column.is_empty())
        .count();
    assert_eq!(blank, 21);
}

#[test]
fn empty_file() {
    let c = run("", &report(two()));
    assert_eq!(c.items[0].measured, 63.0);
    assert_eq!(c.items[1].verdict, Verdict::Mismatch);
}

#[test]
fn dump_file_tag() {
    let c = compare_insights_csv(&csv(&good()), &report(two()), "", None, true);
    assert!(!c.checks.is_empty());
    assert!(c.checks.iter().all(|k| k.file == "insights-csv"));
    let first = c
        .checks
        .iter()
        .find(|k| k.column == "kind" && k.row != "머리글")
        .unwrap();
    assert_eq!(first.row, "진단 1 · slowest_step");
}
