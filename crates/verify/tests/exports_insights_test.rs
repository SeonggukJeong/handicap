use handicap_verify::compare::{Item, Verdict};
use handicap_verify::exports::{Compared, parse_csv};
use handicap_verify::exports_compare_xlsx::compare_compare_xlsx;
use handicap_verify::exports_insights::{compare_compare_insights_csv, compare_insights_csv};
use handicap_verify::exports_xlsx::compare_xlsx;
use handicap_verify::xlsx_read::{XBook, XCell, XSheet};
use serde_json::{Value, json};

const HEAD: &str = "kind,severity,step_id,metric,value,pct,count,status_class,window_seconds,recommended,cause,recommended_workers,onset_second,achieved_per_sec,target_per_sec,runner_up_ms,error_kind,typical_in_flight,max_in_flight,drop_seconds,measured_seconds,attempted_per_sec,sent_ratio";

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
    let mut cells = vec![""; 23];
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
    assert_eq!(c.items[0].cells, Some(69));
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
    assert_eq!(c.items[0].cells, Some(23));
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
    assert_eq!(c.items[0].measured, 23.0);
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
    // 첫 진단과 둘째 진단이 다른 칸 9개(kind·severity·step_id·metric·value·pct·count·status_class·runner_up_ms) × 두 줄
    assert_eq!(c.items[0].measured, 18.0);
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
    assert_eq!(c.items[0].measured, 23.0);
}

#[test]
fn rate_cells_differing_from_report_are_counted() {
    let rep = report(json!([
        {"kind":"k","severity":"info","attempted_per_sec":287.25,"sent_ratio":0.75}
    ]));
    let row =
        |attempted: &str, ratio: &str| mk(&[(0, "k"), (1, "info"), (21, attempted), (22, ratio)]);
    for (attempted, ratio, wrong) in [
        ("287.25", "0.75", 0.0),
        ("287.5", "0.75", 1.0),
        ("287.25", "0.5", 1.0),
        ("", "", 2.0),
    ] {
        let text = file(HEAD, &[row(attempted, ratio)], Some("latency_basis,body"));
        let c = run(&text, &rep);
        assert_eq!(c.items[0].measured, wrong, "{attempted} {ratio}");
    }
    for (attempted, ratio, wrong) in [(287.25, 0.75, 0.0), (287.5, 0.5, 2.0)] {
        let body = xrow(&[
            (0, xt("k")),
            (1, xt("info")),
            (21, XCell::Num(attempted)),
            (22, XCell::Num(ratio)),
        ]);
        let item = x_one(&sheet(&[&xhead(), &body]), &rep);
        assert_eq!(item.measured, wrong, "{attempted} {ratio}");
    }
}

#[test]
fn latency_value_differs() {
    let text = file(HEAD, &[r1(), r2()], Some("latency_basis,header"));
    let c = run(&text, &report(two()));
    assert_eq!(c.items[0].verdict, Verdict::Match);
    assert_eq!(c.items[1].verdict, Verdict::Mismatch);
}

#[test]
fn connection_block_exactness() {
    let mut rep = report(two());
    rep["connections"] = json!({"mode": "per_iteration", "opened": null});
    let block = "connection_mode,per_iteration\nconnections_opened_whole_run,";
    let tail = format!("latency_basis,body\n\n{block}");
    let c = run(&file(HEAD, &[r1(), r2()], Some(&tail)), &rep);
    let labels: Vec<&str> = c.items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "진단 CSV · 진단 줄",
            "진단 CSV · 응답 시간 기준 줄",
            "진단 CSV · 연결 방식 줄"
        ]
    );
    assert_eq!(c.items[2].verdict, Verdict::Match);
    assert_eq!(c.items[2].cells, Some(2));

    for bad in [
        format!("{tail}\nconnections_opened_whole_run,"),
        tail.replace("per_iteration", "per_iteration,x"),
    ] {
        let c = run(&file(HEAD, &[r1(), r2()], Some(&bad)), &rep);
        assert_eq!(c.items[0].verdict, Verdict::Match, "{bad:?}");
        assert_eq!(c.items[2].verdict, Verdict::Mismatch, "{bad:?}");
        assert_eq!(c.items[2].measured, 1.0, "{bad:?}");
    }
}

#[test]
fn latency_block_missing() {
    let text = file(HEAD, &[r1(), r2()], None);
    let c = run(&text, &report(two()));
    assert_eq!(c.items[1].verdict, Verdict::Mismatch);
}

#[test]
fn malformed_latency_in_report_still_expects_tail_line() {
    let rep = json!({"insights": two(), "latency_basis": "body"});
    let c = run(&good(), &rep);
    assert_eq!(c.items.len(), 2);
    assert_eq!(c.items[0].verdict, Verdict::Match);
    assert_eq!(c.items[1].label, "진단 CSV · 응답 시간 기준 줄");
    assert_eq!(c.items[1].verdict, Verdict::Mismatch);
    assert_eq!(c.items[1].measured, 1.0);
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
    assert_eq!(c.items[0].measured, 24.0);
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
    assert_eq!(c.items[0].measured, 69.0);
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

// ---- XLSX `Insights` 시트 ----

type XRow = Vec<Option<XCell>>;

fn xt(s: &str) -> XCell {
    XCell::Text(s.to_string())
}

fn sheet(rows: &[&[Option<XCell>]]) -> XBook {
    let rows: Vec<XRow> = rows.iter().map(|r| r.to_vec()).collect();
    XBook {
        names: vec!["Insights".to_string()],
        sheets: [("Insights".to_string(), XSheet::from_rows(rows))].into(),
    }
}

fn no_sheet() -> XBook {
    XBook {
        names: vec![],
        sheets: Default::default(),
    }
}

fn xhead() -> XRow {
    HEAD.split(',').map(|n| Some(xt(n))).collect()
}

fn xrow(pairs: &[(usize, XCell)]) -> XRow {
    let mut cells: XRow = vec![None; 23];
    for (i, c) in pairs {
        cells[*i] = Some(c.clone());
    }
    cells
}

fn xr1() -> XRow {
    xrow(&[
        (0, xt("slowest_step")),
        (1, xt("info")),
        (2, xt("s1")),
        (3, xt("p95_ms")),
        (4, XCell::Num(12.5)),
        (15, XCell::Num(3.0)),
    ])
}

fn xr2() -> XRow {
    xrow(&[
        (0, xt("status_class")),
        (1, xt("warning")),
        (5, XCell::Num(0.25)),
        (6, XCell::Num(7.0)),
        (7, xt("5xx")),
    ])
}

fn xgood() -> XBook {
    sheet(&[&xhead(), &xr1(), &xr2()])
}

fn x_items(book: &XBook, rep: &Value) -> Vec<Item> {
    compare_xlsx(book, rep, None, None, "", false, false)
        .items
        .into_iter()
        .filter(|i| i.label == "XLSX · 진단 시트")
        .collect()
}

fn x_one(book: &XBook, rep: &Value) -> Item {
    let mut items = x_items(book, rep);
    assert_eq!(items.len(), 1);
    items.remove(0)
}

#[test]
fn xlsx_all_match() {
    let item = x_one(&xgood(), &report(two()));
    assert_eq!(item.verdict, Verdict::Match);
    assert_eq!(item.cells, Some(69));
}

#[test]
fn xlsx_empty_list_has_no_line() {
    assert!(x_items(&xgood(), &report(json!([]))).is_empty());
    assert!(x_items(&no_sheet(), &report(json!([]))).is_empty());
}

#[test]
fn xlsx_missing_list_is_mismatch() {
    for rep in [
        json!({"latency_basis": {"selected": "body"}}),
        json!({"insights": 3, "latency_basis": {"selected": "body"}}),
    ] {
        let item = x_one(&xgood(), &rep);
        assert_eq!(item.verdict, Verdict::Mismatch);
        assert_eq!(item.cells, Some(0));
        assert_eq!(item.note.as_deref(), Some("리포트에 진단 목록이 없음"));
    }
}

#[test]
fn xlsx_sheet_missing() {
    let item = x_one(&no_sheet(), &report(two()));
    assert_eq!(item.verdict, Verdict::Mismatch);
    assert_eq!(item.measured, 69.0);
}

#[test]
fn xlsx_number_cell_holds_text() {
    let mut r1 = xr1();
    r1[4] = Some(xt("12.5"));
    let item = x_one(&sheet(&[&xhead(), &r1, &xr2()]), &report(two()));
    assert_eq!(item.verdict, Verdict::Mismatch);
    assert_eq!(item.measured, 1.0);
}

#[test]
fn xlsx_text_cell_holds_number() {
    let mut r1 = xr1();
    r1[0] = Some(XCell::Num(1.0));
    let item = x_one(&sheet(&[&xhead(), &r1, &xr2()]), &report(two()));
    assert_eq!(item.verdict, Verdict::Mismatch);
    assert_eq!(item.measured, 1.0);
}

#[test]
fn xlsx_no_guard_prefix() {
    let rep = report(json!([{"kind":"k","severity":"info","step_id":"=1+1"}]));
    let row = |s: &str| xrow(&[(0, xt("k")), (1, xt("info")), (2, xt(s))]);
    let ok = x_one(&sheet(&[&xhead(), &row("=1+1")]), &rep);
    assert_eq!(ok.verdict, Verdict::Match);
    let bad = x_one(&sheet(&[&xhead(), &row("'=1+1")]), &rep);
    assert_eq!(bad.verdict, Verdict::Mismatch);
}

#[test]
fn long_step_id_is_cut_in_xlsx_only() {
    let long = "가".repeat(40_000);
    let rep = report(json!([{"kind":"k","severity":"info","step_id": long}]));
    let row = |s: &str| xrow(&[(0, xt("k")), (1, xt("info")), (2, xt(s))]);
    let cut: String = long.chars().take(32_767).collect();
    let ok = x_one(&sheet(&[&xhead(), &row(&cut)]), &rep);
    assert_eq!(ok.verdict, Verdict::Match);
    let whole = x_one(&sheet(&[&xhead(), &row(&long)]), &rep);
    assert_eq!(whole.verdict, Verdict::Mismatch);
    let text = file(
        HEAD,
        &[mk(&[(0, "k"), (1, "info"), (2, &long)])],
        Some("latency_basis,body"),
    );
    assert_eq!(run(&text, &rep).items[0].verdict, Verdict::Match);
}

#[test]
fn xlsx_empty_string_is_blank_cell() {
    let rep = report(json!([{"kind":"k","severity":"info","metric":""}]));
    let blank = xrow(&[(0, xt("k")), (1, xt("info"))]);
    assert_eq!(
        x_one(&sheet(&[&xhead(), &blank]), &rep).verdict,
        Verdict::Match
    );
    let text = xrow(&[(0, xt("k")), (1, xt("info")), (3, xt(""))]);
    assert_eq!(
        x_one(&sheet(&[&xhead(), &text]), &rep).verdict,
        Verdict::Mismatch
    );
}

#[test]
fn xlsx_count_over_2_53_is_unreadable() {
    let rep = report(json!([{"kind":"k","severity":"info","count": 9007199254740993_u64}]));
    let row = xrow(&[
        (0, xt("k")),
        (1, xt("info")),
        (6, XCell::Num(9007199254740992.0)),
    ]);
    let item = x_one(&sheet(&[&xhead(), &row]), &rep);
    assert_eq!(item.verdict, Verdict::Mismatch);
    assert_eq!(item.measured, 1.0);
}

#[test]
fn xlsx_headless_cell_is_extra() {
    let mut r1 = xr1();
    r1.push(Some(xt("x")));
    let item = x_one(&sheet(&[&xhead(), &r1, &xr2()]), &report(two()));
    assert_eq!(item.verdict, Verdict::Mismatch);
    assert_eq!(item.measured, 1.0);
}

#[test]
fn xlsx_swapped_rows() {
    let item = x_one(&sheet(&[&xhead(), &xr2(), &xr1()]), &report(two()));
    assert_eq!(item.verdict, Verdict::Mismatch);
    // 첫 진단과 둘째 진단이 다른 칸 9개(kind·severity·step_id·metric·value·pct·count·status_class·runner_up_ms) × 두 줄
    assert_eq!(item.measured, 18.0);
}

fn head_with_extra(cell: XCell) -> XRow {
    let mut head = xhead();
    head.push(Some(cell));
    head
}

#[test]
fn xlsx_no_header_row_makes_every_row_body() {
    let book = sheet(&[&[], &xr1(), &xr2()]);
    let item = x_one(&book, &report(two()));
    assert_eq!(item.verdict, Verdict::Mismatch);
    // 머리글 23칸이 모두 「없음」 23 + 본문 두 줄의 기대 칸 23 × 2 = 46(읽을 머리글이 없어 모두 어긋남)
    // + 머리글 없이 놓인 칸 xr1 6개 + xr2 5개 = 11
    assert_eq!(item.measured, 80.0);
}

#[test]
fn xlsx_duplicate_header_name_is_one_extra() {
    let head = head_with_extra(xt("kind"));
    let item = x_one(&sheet(&[&head, &xr1(), &xr2()]), &report(two()));
    assert_eq!(item.verdict, Verdict::Mismatch);
    // 같은 이름의 둘째 머리글 1칸. 나머지 칸은 모두 맞다
    assert_eq!(item.measured, 1.0);
}

#[test]
fn xlsx_unknown_header_name_is_one_extra() {
    let head = head_with_extra(xt("bogus"));
    let item = x_one(&sheet(&[&head, &xr1(), &xr2()]), &report(two()));
    assert_eq!(item.verdict, Verdict::Mismatch);
    // 리포트에 없는 이름의 머리글 1칸
    assert_eq!(item.measured, 1.0);
}

#[test]
fn xlsx_non_text_header_cell_is_one_extra() {
    let head = head_with_extra(XCell::Num(7.0));
    let item = x_one(&sheet(&[&head, &xr1(), &xr2()]), &report(two()));
    assert_eq!(item.verdict, Verdict::Mismatch);
    // 글자가 아닌 머리글 1칸
    assert_eq!(item.measured, 1.0);
}

#[test]
fn xlsx_missing_header_column_is_mismatch() {
    let mut head = xhead();
    head[5] = None;
    let item = x_one(&sheet(&[&head, &xr1(), &xr2()]), &report(two()));
    assert_eq!(item.verdict, Verdict::Mismatch);
    // pct 머리글 「없음」 1 + 본문 두 줄의 pct 칸 2(머리글 자리가 없어 읽지 못함)
    // + xr2의 pct 자리 값이 머리글 없이 놓인 칸 1 = 4
    assert_eq!(item.measured, 4.0);
}

#[test]
fn xlsx_extra_row() {
    let item = x_one(&sheet(&[&xhead(), &xr1(), &xr2(), &xr2()]), &report(two()));
    assert_eq!(item.measured, 1.0);
}

#[test]
fn xlsx_last_row_missing() {
    let item = x_one(&sheet(&[&xhead(), &xr1()]), &report(two()));
    assert_eq!(item.measured, 23.0);
}

// ---- 비교 진단 CSV · 비교 XLSX의 `Insights` 시트 ----

const CHEAD: &str = "run_id,kind,severity,step_id,metric,value,pct,count,status_class,window_seconds,recommended,cause,recommended_workers,onset_second,achieved_per_sec,target_per_sec,runner_up_ms,error_kind,typical_in_flight,max_in_flight,drop_seconds,measured_seconds,attempted_per_sec,sent_ratio";
const UNKNOWN: &str = "어느 run의 id와도 같지 않은 run_id";
const CMP_CSV_LABEL: &str = "비교 진단 CSV · 진단 줄";
const CMP_LATENCY_LABEL: &str = "비교 진단 CSV · 응답 시간 기준 줄";
const CMP_X_LABEL: &str = "비교 XLSX(기준 run 1) · 진단 시트";

fn ids(n: usize) -> Vec<String> {
    ["A", "B", "C"]
        .iter()
        .take(n)
        .map(|c| format!("01HX{}", c.repeat(22)))
        .collect()
}

fn insight3() -> Value {
    json!({"kind":"error_hotspot","severity":"critical","step_id":"s2","pct":0.5,"count":3})
}

fn reports3() -> Vec<Value> {
    vec![
        report(two()),
        report(json!([])),
        report(json!([insight3()])),
    ]
}

fn r3() -> String {
    mk(&[
        (0, "error_hotspot"),
        (1, "critical"),
        (2, "s2"),
        (5, "0.5"),
        (6, "3"),
    ])
}

fn with_id(id: &str, row: &str) -> String {
    format!("{id},{row}")
}

fn cfile(head: &str, rows: &[String], tail: &[String]) -> String {
    let mut s = format!("{head}\n");
    for r in rows {
        s.push_str(r);
        s.push('\n');
    }
    if !tail.is_empty() {
        s.push('\n');
        for t in tail {
            s.push_str(t);
            s.push('\n');
        }
    }
    s
}

fn latency_tail() -> Vec<String> {
    let mut t = vec!["run_id,latency_basis".to_string()];
    t.extend(ids(3).iter().map(|id| format!("{id},body")));
    t
}

fn good_rows() -> Vec<String> {
    let id = ids(3);
    vec![
        with_id(&id[0], &r1()),
        with_id(&id[0], &r2()),
        with_id(&id[2], &r3()),
    ]
}

fn cgood() -> String {
    cfile(CHEAD, &good_rows(), &latency_tail())
}

fn crun(text: &str, reports: &[Value]) -> Compared {
    compare_compare_insights_csv(&csv(text), reports, &ids(reports.len()), false)
}

fn crun_keep(text: &str, reports: &[Value]) -> Compared {
    compare_compare_insights_csv(&csv(text), reports, &ids(reports.len()), true)
}

fn mentions_id(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    ids(3)
        .iter()
        .any(|id| lower.contains(&id.to_ascii_lowercase()))
}

fn no_id_in_dump(c: &Compared) {
    for k in &c.checks {
        for text in [&k.row, &k.got, &k.want] {
            assert!(!mentions_id(text), "{text}");
        }
    }
    for item in &c.items {
        for d in &item.details {
            assert!(!mentions_id(d), "{d}");
        }
    }
}

#[test]
fn compare_all_match() {
    let c = crun(&cgood(), &reports3());
    let labels: Vec<&str> = c.items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(labels, [CMP_CSV_LABEL, CMP_LATENCY_LABEL]);
    assert_eq!(c.items[0].verdict, Verdict::Match);
    assert_eq!(c.items[1].verdict, Verdict::Match);
    assert_eq!(c.items[0].cells, Some(96));
    assert_eq!(c.items[1].cells, Some(8));
}

#[test]
fn middle_run_without_insights() {
    let id = ids(3);
    let rows = vec![
        with_id(&id[2], &r3()),
        with_id(&id[0], &r1()),
        with_id(&id[0], &r2()),
    ];
    let c = crun(&cfile(CHEAD, &rows, &latency_tail()), &reports3());
    assert_eq!(c.items[0].verdict, Verdict::Match);
    let mut rows = good_rows();
    rows.push(with_id(&id[1], &r1()));
    let c = crun(&cfile(CHEAD, &rows, &latency_tail()), &reports3());
    assert_eq!(c.items[0].measured, 1.0);
}

#[test]
fn row_moved_to_other_run() {
    let id = ids(3);
    let rows = vec![
        with_id(&id[0], &r1()),
        with_id(&id[2], &r2()),
        with_id(&id[2], &r3()),
    ];
    let c = crun(&cfile(CHEAD, &rows, &latency_tail()), &reports3());
    assert_eq!(c.items[0].verdict, Verdict::Mismatch);
    // run 1의 둘째 진단이 파일에 없음 24칸
    // + run 3의 첫 진단 자리에 옮겨 온 줄이 놓여 kind·severity·step_id·pct·count·status_class 6칸이 다름
    // + run 3의 진짜 줄이 남음 1칸 = 31
    assert_eq!(c.items[0].measured, 31.0);
}

#[test]
fn unknown_run_id_row() {
    let mut rows = good_rows();
    rows.push(with_id("zzz", &r1()));
    let text = cfile(CHEAD, &rows, &latency_tail());
    let c = crun(&text, &reports3());
    assert_eq!(c.items[0].measured, 1.0);
    assert_eq!(c.items[0].details, [UNKNOWN]);
    let c = crun_keep(&text, &reports3());
    let blank: Vec<_> = c
        .checks
        .iter()
        .filter(|k| k.bundle == "진단 줄" && k.column.is_empty())
        .collect();
    assert_eq!(blank.len(), 1);
    assert_eq!(blank[0].row, UNKNOWN);
    assert!(c.checks.iter().all(|k| !k.row.contains("zzz")));
}

#[test]
fn run_id_case_differs_is_unknown() {
    let id = ids(3);
    let rows = vec![
        with_id(&id[0].to_lowercase(), &r1()),
        with_id(&id[0].to_lowercase(), &r2()),
        with_id(&id[2], &r3()),
    ];
    let c = crun_keep(&cfile(CHEAD, &rows, &latency_tail()), &reports3());
    // 남는 줄 2칸 + run 1의 진단 둘이 파일에 없음 24 × 2칸
    assert_eq!(c.items[0].measured, 50.0);
    let details = &c.items[0].details;
    assert_eq!(details.iter().filter(|d| *d == UNKNOWN).count(), 2);
    assert!(
        details
            .iter()
            .any(|d| d == "run 1 · 진단 1 · slowest_step: 파일에 없는 줄")
    );
    no_id_in_dump(&c);
}

#[test]
fn tail_row_first_cell_naming() {
    let id = ids(3);
    let tail_detail = |first: &str| {
        let text = format!("{}\n{first},x\n", cgood());
        let c = crun_keep(&text, &reports3());
        assert_eq!(c.items[0].measured, 1.0, "{first}");
        no_id_in_dump(&c);
        c.items[0].details.clone()
    };
    assert_eq!(
        tail_detail(&id[0].to_lowercase()),
        [format!("모르는 줄: {UNKNOWN}")]
    );
    assert_eq!(tail_detail(&id[1]), ["모르는 줄: run 2"]);
    assert_eq!(tail_detail("zzz"), ["모르는 줄: zzz"]);
}

#[test]
fn no_run_id_header() {
    let id = ids(3);
    let head = CHEAD.replacen("run_id,", "", 1);
    let rows = vec![r1(), r2(), r3()];
    let tail = vec![
        "run_id,latency_basis".to_string(),
        format!("{},body", id[0]),
    ];
    let c = crun(&cfile(&head, &rows, &tail), &reports3());
    // 머리글 run_id 「없음」 1칸 + 모든 본문 줄이 남는 줄 3칸 + 기다린 줄 셋이 파일에 없음 24 × 3칸
    assert_eq!(c.items[0].measured, 76.0);
    assert!(
        c.items[0]
            .details
            .iter()
            .any(|d| d == "머리글 · run_id: 파일 없음, 리포트 있음")
    );
}

#[test]
fn run_ids_are_masked_in_dump() {
    let id = ids(3);
    let mut rows = good_rows();
    rows.push(with_id(&id[1].to_lowercase(), &r1()));
    rows.push(with_id(&id[2], &r1()));
    let head = format!("{CHEAD},{}", id[0]);
    let mut tail = latency_tail();
    tail.push(format!("{},body,{}", id[1], id[0]));
    tail.push(format!("{},body", id[0].to_lowercase()));
    let c = crun_keep(&cfile(&head, &rows, &tail), &reports3());
    assert!(!c.checks.is_empty());
    no_id_in_dump(&c);
    let first = c
        .checks
        .iter()
        .find(|k| k.column == "run_id" && k.row == "run 1 · 진단 1 · slowest_step")
        .unwrap();
    assert_eq!(
        (first.got.as_str(), first.want.as_str()),
        ("run 1", "run 1")
    );
    assert!(c.checks.iter().all(|k| k.file == "비교 진단 CSV"));
}

#[test]
fn compare_missing_list() {
    let mut reports = reports3();
    reports[1].as_object_mut().unwrap().remove("insights");
    let c = crun(&cgood(), &reports);
    assert_eq!(c.items[0].verdict, Verdict::Mismatch);
    assert_eq!(c.items[0].cells, Some(0));
    assert_eq!(
        c.items[0].note.as_deref(),
        Some("리포트에 진단 목록이 없음")
    );
}

#[test]
fn compare_too_many_insights_in_one_run_is_one_line() {
    let mut reports = reports3();
    reports[1]["insights"] = Value::Array((0..10_001).map(|_| json!({})).collect());
    let c = crun(&cgood(), &reports);
    assert_eq!(c.items[0].label, CMP_CSV_LABEL);
    assert_eq!(c.items[0].verdict, Verdict::Mismatch);
    assert_eq!(c.items[0].cells, Some(0));
    assert_eq!(
        c.items[0].note.as_deref(),
        Some("리포트의 진단이 너무 많음")
    );
}

#[test]
fn compare_latency_value_differs() {
    let id = ids(3);
    let mut tail = latency_tail();
    tail[1] = format!("{},header", id[0]);
    let c = crun(&cfile(CHEAD, &good_rows(), &tail), &reports3());
    assert_eq!(c.items[0].verdict, Verdict::Match);
    assert_eq!(c.items[1].measured, 1.0);
}

#[test]
fn compare_latency_block_missing() {
    let c = crun(&cfile(CHEAD, &good_rows(), &[]), &reports3());
    assert_eq!(c.items[1].measured, 8.0);
}

#[test]
fn compare_latency_unknown_run() {
    let mut tail = latency_tail();
    tail.push("zzz,body".to_string());
    let c = crun_keep(&cfile(CHEAD, &good_rows(), &tail), &reports3());
    assert_eq!(c.items[1].measured, 1.0);
    assert_eq!(c.items[1].details, [UNKNOWN]);
}

#[test]
fn compare_latency_header_for_run_without_block() {
    let id = ids(3);
    let mut reports = reports3();
    reports[1].as_object_mut().unwrap().remove("latency_basis");
    let mut tail = latency_tail();
    tail[2] = format!("{},header", id[1]);
    let c = crun(&cfile(CHEAD, &good_rows(), &tail), &reports);
    assert_eq!(c.items[1].verdict, Verdict::Match);
    let c = crun(&cgood(), &reports);
    assert_eq!(c.items[1].measured, 1.0);
}

#[test]
fn bad_run_shape() {
    let c = compare_compare_insights_csv(&csv(&cgood()), &reports3()[..2], &ids(3), false);
    assert_eq!(c.items.len(), 1);
    assert_eq!(c.items[0].label, "비교 진단 CSV · run 구성이 맞지 않음");
}

#[test]
fn compare_csv_header_named_like_run_id_is_masked() {
    let id = ids(3);
    let head = format!("{CHEAD},{}", id[1]);
    let rows: Vec<String> = good_rows().iter().map(|r| format!("{r},")).collect();
    let c = crun_keep(&cfile(&head, &rows, &latency_tail()), &reports3());
    assert_eq!(c.items[0].measured, 1.0);
    no_id_in_dump(&c);
}

#[test]
fn compare_csv_headers_differing_only_in_case_of_run_id_are_two_unknown_columns() {
    let id = ids(3);
    let head = format!("{CHEAD},{},{}", id[0], id[0].to_lowercase());
    let rows: Vec<String> = good_rows().iter().map(|r| format!("{r},,")).collect();
    let c = crun_keep(&cfile(&head, &rows, &latency_tail()), &reports3());
    assert_eq!(c.items[0].measured, 2.0);
    assert!(
        c.items[0]
            .details
            .iter()
            .all(|d| !d.contains("같은 칸이 둘"))
    );
    assert_eq!(
        c.items[0]
            .details
            .iter()
            .filter(|d| d.ends_with("리포트에 없는 칸"))
            .count(),
        2
    );
    no_id_in_dump(&c);
    for text in c.items.iter().flat_map(|i| i.details.iter().chain(&i.note)) {
        assert!(!mentions_id(text), "{text}");
    }
}

#[test]
fn compare_latency_second_row_for_same_run_is_one_extra() {
    let mut tail = latency_tail();
    tail.push(format!("{},body", ids(3)[0]));
    let c = crun(&cfile(CHEAD, &good_rows(), &tail), &reports3());
    // 같은 run의 둘째 줄 1칸. 나머지 8칸은 모두 일치
    assert_eq!(c.items[1].measured, 1.0);
}

#[test]
fn compare_latency_row_with_third_cell_is_one_extra() {
    let mut tail = latency_tail();
    tail[1] = format!("{},body,x", ids(3)[0]);
    let c = crun(&cfile(CHEAD, &good_rows(), &tail), &reports3());
    // 남는 칸 1칸. 나머지 8칸은 모두 일치
    assert_eq!(c.items[1].measured, 1.0);
}

#[test]
fn compare_latency_block_without_any_object_basis_is_extra_rows() {
    let mut reports = reports3();
    for r in &mut reports {
        r.as_object_mut().unwrap().remove("latency_basis");
    }
    let c = crun(&cgood(), &reports);
    assert_eq!(c.items.len(), 1);
    assert_eq!(c.items[0].label, CMP_CSV_LABEL);
    // 응답 시간 기준 블록은 머리글 줄 1 + run 줄 3 = 4줄이 모두 모르는 줄 1칸씩 = 4
    assert_eq!(c.items[0].measured, 4.0);
}

// ---- 비교 XLSX ----

fn xcr(id: &str, row: XRow) -> XRow {
    let mut v = vec![Some(xt(id))];
    v.extend(row);
    v
}

fn xchead() -> XRow {
    CHEAD.split(',').map(|n| Some(xt(n))).collect()
}

fn xr3() -> XRow {
    xrow(&[
        (0, xt("error_hotspot")),
        (1, xt("critical")),
        (2, xt("s2")),
        (5, XCell::Num(0.5)),
        (6, XCell::Num(3.0)),
    ])
}

fn xcgood_rows() -> Vec<XRow> {
    let id = ids(3);
    vec![
        xchead(),
        xcr(&id[0], xr1()),
        xcr(&id[0], xr2()),
        xcr(&id[2], xr3()),
    ]
}

fn xc_book(rows: &[XRow]) -> XBook {
    let refs: Vec<&[Option<XCell>]> = rows.iter().map(Vec::as_slice).collect();
    sheet(&refs)
}

fn xc_items(book: &XBook, reports: &[Value], keep: bool) -> (Vec<Item>, Compared) {
    let (c, _) = compare_compare_xlsx(book, reports, &ids(reports.len()), 0, keep);
    let lines = c
        .items
        .iter()
        .filter(|i| i.label == CMP_X_LABEL)
        .cloned()
        .collect();
    (lines, c)
}

fn xc_one(book: &XBook, reports: &[Value]) -> Item {
    let (mut items, _) = xc_items(book, reports, false);
    assert_eq!(items.len(), 1);
    items.remove(0)
}

#[test]
fn compare_xlsx_all_match() {
    let item = xc_one(&xc_book(&xcgood_rows()), &reports3());
    assert_eq!(item.verdict, Verdict::Match);
    assert_eq!(item.cells, Some(96));
}

#[test]
fn compare_xlsx_all_empty_has_no_line() {
    let reports = vec![report(json!([])), report(json!([])), report(json!([]))];
    let (items, _) = xc_items(&xc_book(&xcgood_rows()), &reports, false);
    assert!(items.is_empty());
}

#[test]
fn compare_xlsx_sheet_missing() {
    let item = xc_one(&no_sheet(), &reports3());
    assert_eq!(item.verdict, Verdict::Mismatch);
    assert_eq!(item.measured, 96.0);
}

#[test]
fn compare_xlsx_missing_list() {
    let mut reports = reports3();
    reports[1].as_object_mut().unwrap().remove("insights");
    let item = xc_one(&xc_book(&xcgood_rows()), &reports);
    assert_eq!(item.verdict, Verdict::Mismatch);
    assert_eq!(item.cells, Some(0));
    assert_eq!(item.note.as_deref(), Some("리포트에 진단 목록이 없음"));
}

#[test]
fn compare_xlsx_too_many_insights_in_one_run_is_one_line() {
    let mut reports = reports3();
    reports[1]["insights"] = Value::Array((0..10_001).map(|_| json!({})).collect());
    let item = xc_one(&xc_book(&xcgood_rows()), &reports);
    assert_eq!(item.verdict, Verdict::Mismatch);
    assert_eq!(item.cells, Some(0));
    assert_eq!(item.note.as_deref(), Some("리포트의 진단이 너무 많음"));
}

#[test]
fn compare_xlsx_run_id_cell_is_text() {
    let mut rows = xcgood_rows();
    rows[1][0] = Some(XCell::Num(1.0));
    let item = xc_one(&xc_book(&rows), &reports3());
    assert_eq!(item.verdict, Verdict::Mismatch);
    // run_id가 글자가 아닌 줄은 남는 줄 1칸
    // + run 1의 첫 진단 자리에 둘째 줄이 놓여 다른 칸 9개(xlsx_swapped_rows와 같은 9칸)
    // + run 1의 둘째 진단이 파일에 없음 24칸 = 34
    assert_eq!(item.measured, 34.0);
}

#[test]
fn compare_xlsx_header_named_like_run_id_is_masked() {
    let id = ids(3);
    let mut rows = xcgood_rows();
    rows[0].push(Some(xt(&id[1].to_lowercase())));
    let (items, c) = xc_items(&xc_book(&rows), &reports3(), true);
    assert_eq!(items[0].measured, 1.0);
    no_id_in_dump(&c);
}
