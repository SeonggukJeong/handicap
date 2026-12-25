use handicap_verify::compare::{Item, Verdict};
use handicap_verify::exports::Compared;
use handicap_verify::exports::{
    BUNDLE_CONNECTION, BUNDLE_LATENCY_BASIS, BUNDLE_SETUP, BUNDLE_STEPS, CellCheck, ExportFile,
    MAX_CASE_CHECKS, MAX_CSV_CELLS, MAX_REPORT_STEPS, REASON_CSV_TOO_MANY_CELLS,
    REASON_CSV_UNREADABLE, ReadError, SECTION_EXPORTS, clip_text, compare_csv, export_items,
    exports_csv, parse_csv, unreadable_item,
};
use std::sync::Arc;

fn stats() -> serde_json::Value {
    serde_json::json!({
        "min_us": 1000, "mean_us": 2500, "p50_us": 2000, "p90_us": 4000,
        "p95_us": 5000, "p99_us": 6000, "max_us": 7001, "stdev_us": 1234, "capped": false
    })
}

fn report() -> serde_json::Value {
    serde_json::json!({
        "summary": { "count": 30, "errors": 13, "rps": 10.0, "duration_seconds": 3, "stats": stats() },
        "steps": [
            { "step_id": "01HX0000000000000000000011", "count": 20, "error_count": 3, "stats": stats() },
            { "step_id": "01HX0000000000000000000012", "count": 10, "error_count": 10, "stats": stats() }
        ],
        "sample": { "selected": "passed", "default": "passed", "split": true },
        "latency_basis": { "selected": "body" },
        "setup": {
            "ok": 5, "failed": 1, "interrupted": 0,
            "steps": [{
                "step_id": "01HX0000000000000000000021", "count": 6, "errors": 1,
                "p50_ms": 12, "p95_ms": 70000, "max_ms": 70000,
                "status_counts": {}, "failure_kinds": {}
            }]
        }
    })
}

const CSV: &str = "\
step_id,count,error_count,min_ms,mean_ms,p50_ms,p90_ms,p95_ms,p99_ms,max_ms,stdev_ms,capped
01HX0000000000000000000011,20,3,1.000,2.500,2.000,4.000,5.000,6.000,7.001,1.234,false
01HX0000000000000000000012,10,10,,,,,,,,,
*,30,13,1.000,2.500,2.000,4.000,5.000,6.000,7.001,1.234,false

setup_ok,setup_failed,setup_interrupted
5,1,0
setup_step_id,count,error_count,p50_ms,p95_ms,max_ms,capped
01HX0000000000000000000021,6,1,12,60000,60000,true

latency_basis,body
";

fn rows(s: &str) -> Vec<Vec<String>> {
    parse_csv(s.as_bytes()).unwrap()
}

#[test]
fn parse_csv_plain_rows_and_blank_line() {
    assert_eq!(
        rows("a,b\n1,2\n\nx,y\n"),
        vec![vec!["a", "b"], vec!["1", "2"], vec![], vec!["x", "y"]]
    );
}

#[test]
fn parse_csv_crlf_and_no_trailing_newline() {
    assert_eq!(rows("a,b\r\n1,2"), vec![vec!["a", "b"], vec!["1", "2"]]);
}

#[test]
fn parse_csv_empty_fields_are_kept() {
    assert_eq!(
        rows("a,,c\n,,\n"),
        vec![vec!["a", "", "c"], vec!["", "", ""]]
    );
}

#[test]
fn parse_csv_quotes() {
    assert_eq!(
        rows("\"a,b\",\"say \"\"hi\"\"\",\"line1\nline2\"\n"),
        vec![vec!["a,b", "say \"hi\"", "line1\nline2"]]
    );
}

#[test]
fn parse_csv_quoted_empty_is_a_field_not_a_blank_line() {
    assert_eq!(rows("\"\"\n"), vec![vec![""]]);
}

#[test]
fn parse_csv_bom_is_dropped() {
    assert_eq!(rows("\u{feff}a,b\n"), vec![vec!["a", "b"]]);
}

#[test]
fn parse_csv_empty_input_has_no_rows() {
    assert_eq!(rows(""), Vec::<Vec<String>>::new());
}

#[test]
fn parse_csv_unclosed_quote() {
    assert_eq!(parse_csv(b"a,\"b\n"), Err(ReadError::UnclosedQuote));
}

#[test]
fn parse_csv_not_utf8() {
    assert_eq!(parse_csv(&[0x61, 0xff, 0xfe]), Err(ReadError::NotUtf8));
}

#[test]
fn clip_text_cuts_at_64_chars() {
    let long: String = "가".repeat(100);
    assert_eq!(clip_text(&long), format!("{}…", "가".repeat(64)));
    assert_eq!(clip_text(&"가".repeat(64)), "가".repeat(64));
    assert_eq!(clip_text("짧은 글"), "짧은 글");
}

#[test]
fn clip_text_replaces_control_chars() {
    assert_eq!(clip_text("a\u{1b}[31mb\r\nc\u{0}"), "a?[31mb??c?");
}

#[test]
fn parse_csv_text_after_closing_quote_is_kept() {
    assert_eq!(rows("\"a\":1,b\n"), vec![vec!["a:1", "b"]]);
}

#[test]
fn parse_csv_lone_cr_is_text() {
    assert_eq!(rows("a\rb,c\n"), vec![vec!["a\rb", "c"]]);
}

#[test]
fn parse_csv_too_many_rows() {
    use handicap_verify::exports::MAX_CSV_ROWS;
    let ok = "x\n".repeat(MAX_CSV_ROWS);
    assert_eq!(parse_csv(ok.as_bytes()).unwrap().len(), MAX_CSV_ROWS);
    let over = "x\n".repeat(MAX_CSV_ROWS + 1);
    assert_eq!(parse_csv(over.as_bytes()), Err(ReadError::TooManyRows));
}

#[test]
fn parse_csv_quote_inside_a_field_is_text() {
    assert_eq!(rows("a\"b,c\n"), vec![vec!["a\"b", "c"]]);
}

fn run(csv: &str, report: &serde_json::Value) -> Vec<Item> {
    compare_csv(
        &parse_csv(csv.as_bytes()).unwrap(),
        report,
        "",
        false,
        false,
    )
    .items
}

fn bundle<'a>(items: &'a [Item], name: &str) -> &'a Item {
    let label = format!("CSV · {name}");
    items
        .iter()
        .find(|i| i.label == label)
        .unwrap_or_else(|| panic!("줄 없음: {label}"))
}

#[test]
fn matching_pair_is_all_match() {
    let items = run(CSV, &report());
    assert_eq!(items.len(), 3);
    for (name, cells) in [
        (BUNDLE_STEPS, 33),
        (BUNDLE_SETUP, 9),
        (BUNDLE_LATENCY_BASIS, 1),
    ] {
        let i = bundle(&items, name);
        assert_eq!(i.verdict, Verdict::Match, "{name}");
        assert_eq!(i.measured, 0.0, "{name}");
        assert_eq!(i.cells, Some(cells), "{name}");
        assert_eq!(i.note.as_deref(), Some(format!("맞댄 칸 {cells}").as_str()));
        assert!(i.details.is_empty(), "{name}");
        assert_eq!(i.section.as_deref(), Some(SECTION_EXPORTS));
        assert_eq!((i.lower, i.upper), (None, None));
    }
}

/// 맞는 CSV에서 한 곳을 바꾼다.
fn mutated(from: &str, to: &str) -> String {
    assert_eq!(CSV.matches(from).count(), 1, "한 번만 나와야 한다: {from}");
    CSV.replace(from, to)
}

#[test]
fn stat_cell_off_by_one_micro() {
    let items = run(&mutated("11,20,3,1.000", "11,20,3,1.001"), &report());
    let i = bundle(&items, BUNDLE_STEPS);
    assert_eq!(i.verdict, Verdict::Mismatch);
    assert_eq!(i.measured, 1.0);
    assert_eq!(
        i.details,
        ["01HX0000000000000000000011 · min_ms: 파일 1.001, 리포트 1.000"]
    );
    assert_eq!(bundle(&items, BUNDLE_SETUP).verdict, Verdict::Match);
}

#[test]
fn count_off_by_one() {
    let items = run(&mutated("*,30,13", "*,31,13"), &report());
    let i = bundle(&items, BUNDLE_STEPS);
    assert_eq!(i.measured, 1.0);
    assert_eq!(i.details, ["* · count: 파일 31, 리포트 30"]);
}

#[test]
fn steps_row_missing() {
    let items = run(
        &mutated("01HX0000000000000000000012,10,10,,,,,,,,,\n", ""),
        &report(),
    );
    let i = bundle(&items, BUNDLE_STEPS);
    assert_eq!(i.measured, 11.0);
    assert_eq!(i.cells, Some(33));
    assert_eq!(i.details, ["01HX0000000000000000000012: 파일에 없는 줄"]);
}

#[test]
fn steps_row_extra() {
    let items = run(
        &mutated("*,30,13", "ghost,1,0,,,,,,,,,\n*,30,13"),
        &report(),
    );
    let i = bundle(&items, BUNDLE_STEPS);
    assert_eq!(i.measured, 1.0);
    assert_eq!(i.details, ["ghost: 리포트에 없는 줄"]);
}

#[test]
fn short_row_is_mismatch() {
    // 칸이 잘린 줄은 빈 칸을 기다리던 줄이어도 일치가 아니다.
    let items = run(
        &mutated(
            "01HX0000000000000000000012,10,10,,,,,,,,,\n",
            "01HX0000000000000000000012,10,10\n",
        ),
        &report(),
    );
    let i = bundle(&items, BUNDLE_STEPS);
    assert_eq!(i.measured, 9.0);
    assert_eq!(
        i.details[0],
        "01HX0000000000000000000012 · min_ms: 파일에 없는 칸"
    );
}

#[test]
fn long_row_is_mismatch() {
    let items = run(
        &mutated(
            "01HX0000000000000000000012,10,10,,,,,,,,,\n",
            "01HX0000000000000000000012,10,10,,,,,,,,,,x\n",
        ),
        &report(),
    );
    let i = bundle(&items, BUNDLE_STEPS);
    assert_eq!(i.measured, 1.0);
    assert_eq!(i.details, ["01HX0000000000000000000012: 남는 칸"]);
}

#[test]
fn latency_basis_extra_field() {
    let items = run(
        &mutated("latency_basis,body\n", "latency_basis,body,x\n"),
        &report(),
    );
    let i = bundle(&items, BUNDLE_LATENCY_BASIS);
    assert_eq!(i.measured, 1.0);
}

#[test]
fn same_looking_clipped_values_still_mismatch() {
    // 65자째에서만 다른 두 글자는 잘린 글자가 같아 보여도 어긋난 칸이다.
    let mut r = report();
    let long_a = format!("{}a", "s".repeat(64));
    let long_b = format!("{}b", "s".repeat(64));
    r["latency_basis"]["selected"] = serde_json::json!(long_a);
    let items = run(
        &mutated("latency_basis,body", &format!("latency_basis,{long_b}")),
        &r,
    );
    assert_eq!(bundle(&items, BUNDLE_LATENCY_BASIS).measured, 1.0);
}

#[test]
fn steps_row_twice() {
    let line = "01HX0000000000000000000012,10,10,,,,,,,,,\n";
    let items = run(&mutated(line, &format!("{line}{line}")), &report());
    let i = bundle(&items, BUNDLE_STEPS);
    assert_eq!(i.measured, 1.0);
    assert_eq!(i.details, ["01HX0000000000000000000012: 같은 줄이 둘"]);
}

#[test]
fn header_renamed() {
    let items = run(
        &mutated(
            "p95_ms,p99_ms,max_ms,stdev_ms",
            "p95,p99_ms,max_ms,stdev_ms",
        ),
        &report(),
    );
    let i = bundle(&items, BUNDLE_STEPS);
    // 모르는 머리글 1 + p95_ms를 기다리던 줄 셋.
    assert_eq!(i.measured, 4.0);
    assert_eq!(i.details[0], "머리글 p95: 리포트에 없는 칸");
}

#[test]
fn blank_stats_when_all_failed() {
    // 맞는 한 벌의 둘째 스텝(건수 = 오류 수)은 빈 칸이 옳다.
    assert_eq!(
        bundle(&run(CSV, &report()), BUNDLE_STEPS).verdict,
        Verdict::Match
    );
}

#[test]
fn filled_where_blank_expected() {
    let items = run(
        &mutated(
            "12,10,10,,,,,,,,,",
            "12,10,10,1.000,2.500,2.000,4.000,5.000,6.000,7.001,1.234,false",
        ),
        &report(),
    );
    assert_eq!(bundle(&items, BUNDLE_STEPS).measured, 9.0);
}

#[test]
fn blank_where_value_expected() {
    let items = run(
        &mutated(
            "11,20,3,1.000,2.500,2.000,4.000,5.000,6.000,7.001,1.234,false",
            "11,20,3,,,,,,,,,",
        ),
        &report(),
    );
    assert_eq!(bundle(&items, BUNDLE_STEPS).measured, 9.0);
}

#[test]
fn sample_all_never_blanks() {
    let mut r = report();
    r["sample"]["default"] = serde_json::json!("all");
    // 기본 표본이 all이면 건수 = 오류 수여도 칸이 차 있어야 한다 — 빈 칸 아홉이 어긋난다.
    assert_eq!(bundle(&run(CSV, &r), BUNDLE_STEPS).measured, 9.0);
    r.as_object_mut().unwrap().remove("sample");
    assert_eq!(bundle(&run(CSV, &r), BUNDLE_STEPS).measured, 9.0);
}

#[test]
fn capped_flipped() {
    let items = run(
        &mutated(
            "*,30,13,1.000,2.500,2.000,4.000,5.000,6.000,7.001,1.234,false",
            "*,30,13,1.000,2.500,2.000,4.000,5.000,6.000,7.001,1.234,true",
        ),
        &report(),
    );
    let i = bundle(&items, BUNDLE_STEPS);
    assert_eq!(i.details, ["* · capped: 파일 true, 리포트 false"]);
}

#[test]
fn capped_present_but_not_a_bool_never_equals_a_cell() {
    // 파일 칸은 `false`. 리포트의 `capped`가 참거짓이 아니면 거짓으로 읽지 않는다.
    for bad_value in [
        serde_json::json!("yes"),
        serde_json::json!("true"),
        serde_json::json!(1),
    ] {
        let mut r = report();
        r["steps"][0]["stats"]["capped"] = bad_value;
        let i = bundle(&run(CSV, &r), BUNDLE_STEPS).clone();
        assert_eq!((i.verdict, i.measured), (Verdict::Mismatch, 1.0));
        assert_eq!(
            i.details,
            ["01HX0000000000000000000011 · capped: 파일 false, 리포트 "]
        );
    }
    // 키가 없으면 거짓이다(spec R11).
    let mut r = report();
    r["steps"][0]["stats"]
        .as_object_mut()
        .unwrap()
        .remove("capped");
    assert_eq!(bundle(&run(CSV, &r), BUNDLE_STEPS).verdict, Verdict::Match);
}

#[test]
fn setup_ms_not_capped() {
    let items = run(
        &mutated("6,1,12,60000,60000,true", "6,1,12,70000,60000,true"),
        &report(),
    );
    let i = bundle(&items, BUNDLE_SETUP);
    assert_eq!(i.measured, 1.0);
    assert_eq!(
        i.details,
        ["01HX0000000000000000000021 · p95_ms: 파일 70000, 리포트 60000"]
    );
}

#[test]
fn setup_block_missing() {
    let cut = "setup_ok,setup_failed,setup_interrupted\n5,1,0\nsetup_step_id,count,error_count,p50_ms,p95_ms,max_ms,capped\n01HX0000000000000000000021,6,1,12,60000,60000,true\n\n";
    let items = run(&mutated(cut, ""), &report());
    let i = bundle(&items, BUNDLE_SETUP);
    assert_eq!(i.verdict, Verdict::Mismatch);
    assert_eq!((i.cells, i.measured), (Some(9), 9.0));
}

#[test]
fn setup_block_unexpected() {
    let mut r = report();
    r.as_object_mut().unwrap().remove("setup");
    let items = run(CSV, &r);
    assert!(
        items
            .iter()
            .all(|i| i.label != format!("CSV · {BUNDLE_SETUP}"))
    );
    let i = bundle(&items, BUNDLE_STEPS);
    // 준비 스텝 블록의 네 줄이 모르는 줄이다.
    assert_eq!(i.measured, 4.0);
    assert_eq!(i.details[0], "모르는 줄: setup_ok");
}

#[test]
fn latency_basis_wrong_value() {
    let items = run(
        &mutated("latency_basis,body", "latency_basis,header"),
        &report(),
    );
    let i = bundle(&items, BUNDLE_LATENCY_BASIS);
    assert_eq!(i.details, ["latency_basis · 값: 파일 header, 리포트 body"]);
}

const CONNECTION: &str = "\nconnection_mode,reuse\nconnections_opened_whole_run,312\n";

fn with_connections() -> serde_json::Value {
    let mut r = report();
    r["connections"] = serde_json::json!({ "mode": "reuse", "opened": 312 });
    r
}

#[test]
fn connection_block_matches() {
    let items = run(&format!("{CSV}{CONNECTION}"), &with_connections());
    let i = bundle(&items, BUNDLE_CONNECTION);
    assert_eq!(
        (i.verdict, i.cells, i.measured),
        (Verdict::Match, Some(2), 0.0)
    );
    assert_eq!(items.len(), 4);
}

#[test]
fn connection_block_extra_line_or_field() {
    for tail in [
        format!("{CONNECTION}connections_opened_whole_run,312\n"),
        CONNECTION.replace("connection_mode,reuse", "connection_mode,reuse,x"),
        CONNECTION.replace("whole_run,312", "whole_run,312,"),
    ] {
        let items = run(&format!("{CSV}{tail}"), &with_connections());
        let i = bundle(&items, BUNDLE_CONNECTION);
        assert_eq!(
            (i.verdict, i.measured),
            (Verdict::Mismatch, 1.0),
            "{tail:?}"
        );
    }
}

#[test]
fn connection_block_second_line_with_another_name() {
    let tail = CONNECTION.replace("connections_opened_whole_run,312", "opened,312");
    let items = run(&format!("{CSV}{tail}"), &with_connections());
    let i = bundle(&items, BUNDLE_CONNECTION);
    // 없는 줄 하나 + 모르는 줄 하나.
    assert_eq!((i.cells, i.measured), (Some(2), 2.0), "{:?}", i.details);
    assert_eq!(
        i.details,
        [
            "connections_opened_whole_run: 파일에 없는 줄",
            "연결 방식 줄: 모르는 줄 opened"
        ]
    );
}

#[test]
fn connection_block_unknown_line_between() {
    let tail = CONNECTION.replace("connection_mode,reuse\n", "connection_mode,reuse\nfoo,1\n");
    let items = run(&format!("{CSV}{tail}"), &with_connections());
    let i = bundle(&items, BUNDLE_CONNECTION);
    assert_eq!((i.cells, i.measured), (Some(2), 1.0), "{:?}", i.details);
    assert_eq!(i.details, ["연결 방식 줄: 모르는 줄 foo"]);
}

#[test]
fn connection_block_unreadable_report_value_is_mismatch() {
    let mut r = with_connections();
    r["connections"] = serde_json::json!({ "mode": "reuse" });
    let tail = CONNECTION.replace("whole_run,312", "whole_run,");
    let items = run(&format!("{CSV}{tail}"), &r);
    assert_eq!(bundle(&items, BUNDLE_CONNECTION).measured, 1.0);
}

#[test]
fn latency_basis_line_missing() {
    let items = run(&mutated("\nlatency_basis,body\n", ""), &report());
    let i = bundle(&items, BUNDLE_LATENCY_BASIS);
    assert_eq!(
        (i.verdict, i.cells, i.measured),
        (Verdict::Mismatch, Some(1), 1.0)
    );
}

#[test]
fn report_without_steps_is_mismatch_without_value() {
    let mut r = report();
    r.as_object_mut().unwrap().remove("steps");
    let i = bundle(&run(CSV, &r), BUNDLE_STEPS).clone();
    assert_eq!(i.verdict, Verdict::Mismatch);
    assert!(i.measured.is_nan());
    assert_eq!(i.cells, Some(0));
}

#[test]
fn report_duplicate_step_id() {
    let mut r = report();
    let first = r["steps"][0].clone();
    r["steps"].as_array_mut().unwrap().push(first);
    let i = bundle(&run(CSV, &r), BUNDLE_STEPS).clone();
    assert_eq!(i.verdict, Verdict::Mismatch);
    assert!(
        i.details
            .iter()
            .any(|d| d == "01HX0000000000000000000011: 리포트에 같은 줄이 둘")
    );
}

#[test]
fn report_without_summary_is_mismatch() {
    // summary가 없으면 줄을 만들지 못한다(R9). CSV에서는 summary가 있으면 `*` 줄 11칸이 늘 있어
    // 「기다린 칸 0」(R8)에 닿는 다른 길이 없다.
    let r = serde_json::json!({ "steps": [], "sample": { "default": "passed" } });
    let i = bundle(&run("step_id,count,error_count,min_ms,mean_ms,p50_ms,p90_ms,p95_ms,p99_ms,max_ms,stdev_ms,capped\n", &r), BUNDLE_STEPS).clone();
    assert_eq!(i.verdict, Verdict::Mismatch);
}

#[test]
fn json_text_is_all_mismatch() {
    let items = run("{\"id\":\"x\",\"status\":\"completed\"}\n", &report());
    assert!(items.iter().all(|i| i.verdict == Verdict::Mismatch));
    assert_eq!(items.len(), 3);
}

#[test]
fn empty_body_is_mismatch() {
    let items = run("", &report());
    assert_eq!(items.len(), 3);
    assert!(items.iter().all(|i| i.verdict == Verdict::Mismatch));
}

#[test]
fn details_are_capped() {
    let mut csv = String::from(
        "step_id,count,error_count,min_ms,mean_ms,p50_ms,p90_ms,p95_ms,p99_ms,max_ms,stdev_ms,capped\n",
    );
    for n in 0..5000 {
        csv.push_str(&format!("ghost{n},1,0,,,,,,,,,\n"));
    }
    let i = bundle(&run(&csv, &report()), BUNDLE_STEPS).clone();
    // 남는 줄 5,000 + 빠진 줄 셋(33칸).
    assert_eq!(i.measured, 5033.0);
    assert_eq!(i.details.len(), 21);
    // 적힌 20줄은 남는 줄 20개(1칸씩)다.
    assert_eq!(i.details[20], "보이지 않은 나머지 5013칸");
}

#[test]
fn long_and_control_text_is_clipped_in_details() {
    let evil = format!("<b>{}\u{1b}[31m", "x".repeat(200));
    let items = run(
        &mutated("*,30,13", &format!("{evil},1,0,,,,,,,,,\n*,30,13")),
        &report(),
    );
    let d = &bundle(&items, BUNDLE_STEPS).details[0];
    assert!(!d.contains('\u{1b}'));
    assert!(d.chars().count() <= 65 + ": 리포트에 없는 줄".chars().count());
    assert!(d.contains('…'));
}

#[test]
fn basis_prefix_in_labels() {
    let rows = parse_csv(CSV.as_bytes()).unwrap();
    let whole = compare_csv(&rows, &report(), "whole", false, false).items;
    assert_eq!(
        whole[0].label,
        format!("run 전체 기준 CSV · {BUNDLE_STEPS}")
    );
    let steady = compare_csv(&rows, &report(), "steady", false, false).items;
    assert_eq!(
        steady[0].label,
        format!("유지 구간 기준 CSV · {BUNDLE_STEPS}")
    );
}

#[test]
fn over60_rows() {
    let mut r = report();
    r["summary"]["stats"]["max_us"] = serde_json::json!(60_000_000);
    r["summary"]["stats"]["capped"] = serde_json::json!(true);
    let csv = mutated(
        "*,30,13,1.000,2.500,2.000,4.000,5.000,6.000,7.001,1.234,false",
        "*,30,13,1.000,2.500,2.000,4.000,5.000,6.000,60000.000,1.234,true",
    );
    let rows = parse_csv(csv.as_bytes()).unwrap();
    let items = compare_csv(&rows, &r, "", true, false).items;
    assert_eq!(items.len(), 5);
    let max = items
        .iter()
        .find(|i| i.label == "CSV · 전체 줄의 최대")
        .unwrap();
    assert_eq!(
        (max.truth, max.measured, max.verdict),
        (60000.0, 60000.0, Verdict::Match)
    );
    let cap = items
        .iter()
        .find(|i| i.label == "CSV · 전체 줄의 잘림 표시")
        .unwrap();
    assert_eq!(
        (cap.truth, cap.measured, cap.verdict),
        (1.0, 1.0, Verdict::Match)
    );

    // 잘림이 걸리지 않은 파일은 묶음 줄이 일치여도 이 두 줄이 불일치다.
    let plain = compare_csv(
        &parse_csv(CSV.as_bytes()).unwrap(),
        &report(),
        "",
        true,
        false,
    )
    .items;
    let max = plain
        .iter()
        .find(|i| i.label == "CSV · 전체 줄의 최대")
        .unwrap();
    assert_eq!((max.measured, max.verdict), (7.001, Verdict::Mismatch));
    let cap = plain
        .iter()
        .find(|i| i.label == "CSV · 전체 줄의 잘림 표시")
        .unwrap();
    assert_eq!((cap.measured, cap.verdict), (0.0, Verdict::Mismatch));

    // 두 줄 모두 위·아래 한계가 0이다.
    for i in plain
        .iter()
        .filter(|i| i.label.starts_with("CSV · 전체 줄의"))
    {
        assert_eq!((i.lower, i.upper), (Some(0.0), Some(0.0)), "{}", i.label);
    }
}

#[test]
fn setup_value_line_missing() {
    // 값 줄 `5,1,0`이 없다: 요약 3칸이 빠지고 일곱 칸 머리는 제 머리로 읽힌다(스텝 줄 6칸은 맞음).
    let items = run(&mutated("5,1,0\n", ""), &report());
    let i = bundle(&items, BUNDLE_SETUP);
    assert_eq!((i.measured, i.cells), (3.0, Some(9)));
    assert_eq!(i.details, ["요약: 파일에 없는 줄"]);
    assert_eq!(bundle(&items, BUNDLE_STEPS).verdict, Verdict::Match);
}

#[test]
fn setup_seven_column_header_missing() {
    // 머리가 없으면 스텝 줄 6칸이 빠지고, 남은 줄 하나는 모르는 줄 1칸(스텝 표와 전체 줄 묶음)이다.
    let items = run(
        &mutated(
            "setup_step_id,count,error_count,p50_ms,p95_ms,max_ms,capped\n",
            "",
        ),
        &report(),
    );
    let i = bundle(&items, BUNDLE_SETUP);
    assert_eq!((i.measured, i.cells), (6.0, Some(9)));
    assert_eq!(i.details, ["01HX0000000000000000000021: 파일에 없는 줄"]);
    let s = bundle(&items, BUNDLE_STEPS);
    assert_eq!(s.measured, 1.0);
    assert_eq!(s.details, ["모르는 줄: 01HX0000000000000000000021"]);
}

#[test]
fn second_setup_block_is_unknown_lines() {
    // 둘째 블록의 네 줄이 모르는 줄 4칸이고 첫 블록은 그대로 일치다.
    let block = "setup_ok,setup_failed,setup_interrupted\n5,1,0\nsetup_step_id,count,error_count,p50_ms,p95_ms,max_ms,capped\n01HX0000000000000000000021,6,1,12,60000,60000,true\n";
    let csv = format!("{CSV}\n{block}");
    let items = run(&csv, &report());
    let s = bundle(&items, BUNDLE_STEPS);
    assert_eq!(s.measured, 4.0);
    assert_eq!(s.details[0], "모르는 줄: setup_ok");
    assert_eq!(bundle(&items, BUNDLE_SETUP).verdict, Verdict::Match);
}

#[test]
fn second_latency_block_is_unknown_line() {
    let csv = format!("{CSV}\nlatency_basis,body\n");
    let items = run(&csv, &report());
    let s = bundle(&items, BUNDLE_STEPS);
    assert_eq!(s.measured, 1.0);
    assert_eq!(s.details, ["모르는 줄: latency_basis"]);
    assert_eq!(bundle(&items, BUNDLE_LATENCY_BASIS).verdict, Verdict::Match);
}

#[test]
fn junk_line_inside_setup_block_is_unknown_line() {
    let items = run(&mutated("5,1,0\n", "5,1,0\njunk,1\n"), &report());
    let s = bundle(&items, BUNDLE_STEPS);
    assert_eq!(s.measured, 1.0);
    assert_eq!(s.details, ["모르는 줄: junk"]);
    assert_eq!(bundle(&items, BUNDLE_SETUP).verdict, Verdict::Match);
}

#[test]
fn duplicate_header_in_steps_table() {
    // 머리글 열셋 + `count`(둘째), 줄마다 값 하나를 더해 열셋 칸을 맞춘다. 첫째 `count`를 쓴다.
    let mut csv = String::new();
    for (n, l) in CSV.lines().enumerate() {
        csv.push_str(l);
        match n {
            0 => csv.push_str(",count"),
            1..=3 => csv.push_str(",9"),
            _ => {}
        }
        csv.push('\n');
    }
    let items = run(&csv, &report());
    let s = bundle(&items, BUNDLE_STEPS);
    assert_eq!(s.measured, 1.0);
    assert_eq!(s.details, ["머리글 count: 같은 칸이 둘"]);
}

#[test]
fn clipping_applies_inside_checks() {
    let evil = format!("<b>{}\u{1b}[31m", "x".repeat(200));
    let rows =
        parse_csv(mutated("*,30,13", &format!("{evil},1,0,,,,,,,,,\n*,30,13")).as_bytes()).unwrap();
    let checks = compare_csv(&rows, &report(), "", false, true).checks;
    let c = checks.iter().find(|c| c.row.contains('…')).unwrap();
    assert!(!c.row.contains('\u{1b}'));
    assert!(c.row.chars().count() <= 65);
    assert!(
        checks
            .iter()
            .all(|c| !c.row.contains('\u{1b}') && !c.got.contains('\u{1b}'))
    );
}

#[test]
fn checks_are_kept_only_when_asked() {
    let rows = parse_csv(CSV.as_bytes()).unwrap();
    assert!(
        compare_csv(&rows, &report(), "", false, false)
            .checks
            .is_empty()
    );
    let checks = compare_csv(&rows, &report(), "whole", false, true).checks;
    assert_eq!(checks.len(), 33 + 9 + 1);
    assert!(
        checks
            .iter()
            .all(|c| c.same && c.file == "csv" && c.basis == "whole")
    );
    let c = checks
        .iter()
        .find(|c| c.row == "*" && c.column == "max_ms")
        .unwrap();
    assert_eq!(
        (c.bundle, c.got.as_str(), c.want.as_str()),
        (BUNDLE_STEPS, "7.001", "7.001")
    );
}

#[test]
fn checks_for_unexpected_rows_are_capped() {
    let mut csv = String::from(
        "step_id,count,error_count,min_ms,mean_ms,p50_ms,p90_ms,p95_ms,p99_ms,max_ms,stdev_ms,capped\n",
    );
    for n in 0..5000 {
        csv.push_str(&format!("ghost{n},1,0,,,,,,,,,\n"));
    }
    let rows = parse_csv(csv.as_bytes()).unwrap();
    let r = serde_json::json!({
        "summary": { "count": 1, "errors": 0 }, "steps": [], "sample": { "default": "all" }
    });
    let checks = compare_csv(&rows, &r, "", false, true).checks;
    // 기다린 칸 11(`*` 줄) + 기다리지 않는 줄 20 + 나머지 한 줄.
    assert_eq!(checks.len(), 11 + 20 + 1);
    let rest = checks
        .iter()
        .find(|c| c.row == "보이지 않은 나머지")
        .unwrap();
    assert_eq!(rest.got, "4980");
    assert_eq!(
        checks.iter().filter(|c| c.row.starts_with("ghost")).count(),
        20
    );
}

#[test]
fn unreadable_item_shape() {
    let i = unreadable_item("CSV", "steady", "CSV를 읽지 못함");
    assert_eq!(i.label, "유지 구간 기준 CSV · 파일을 읽지 못함");
    assert_eq!(i.verdict, Verdict::Mismatch);
    assert!(i.measured.is_nan());
    assert_eq!(i.note.as_deref(), Some("CSV를 읽지 못함"));
    assert_eq!(i.section.as_deref(), Some(SECTION_EXPORTS));
}

fn file(basis: &'static str, csv: Result<&str, &str>) -> ExportFile {
    ExportFile {
        basis,
        csv: csv.map(|s| s.as_bytes().to_vec()).map_err(str::to_string),
        insights_csv: Err("HTTP 404".to_string()),
        xlsx: Err("HTTP 404".to_string()),
        report: Arc::new(report()),
        other: None,
    }
}

/// CSV 쪽만 남긴다.
fn csv_only(mut c: Compared) -> Compared {
    c.items
        .retain(|i| !i.label.contains("XLSX · ") && !i.label.contains("진단 CSV · "));
    c.checks.retain(|k| k.file != "xlsx");
    c
}

#[test]
fn export_items_two_bases_in_order() {
    let out = csv_only(export_items(
        &[file("whole", Ok(CSV)), file("steady", Ok(CSV))],
        None,
        false,
        true,
    ));
    let labels: Vec<&str> = out.items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "run 전체 기준 CSV · 스텝 표와 전체 줄",
            "run 전체 기준 CSV · 준비 스텝 블록",
            "run 전체 기준 CSV · 응답 시간 기준 줄",
            "유지 구간 기준 CSV · 스텝 표와 전체 줄",
            "유지 구간 기준 CSV · 준비 스텝 블록",
            "유지 구간 기준 CSV · 응답 시간 기준 줄",
        ]
    );
    assert!(out.items.iter().all(|i| i.verdict == Verdict::Match));
    assert_eq!(out.checks.len(), 2 * 43);
}

#[test]
fn export_items_unreadable() {
    for (csv, reason) in [
        (Err("HTTP 404"), "HTTP 404"),
        (Ok("a,\"b\n"), REASON_CSV_UNREADABLE),
    ] {
        let out = csv_only(export_items(&[file("", csv)], None, true, true));
        assert_eq!(out.items.len(), 1, "{reason}");
        assert_eq!(out.items[0].label, "CSV · 파일을 읽지 못함");
        assert_eq!(out.items[0].note.as_deref(), Some(reason));
        assert!(out.checks.is_empty());
    }
}

#[test]
fn exports_csv_text() {
    let out = csv_only(export_items(&[file("", Ok(CSV))], None, false, true));
    let text = exports_csv(&out.checks);
    let mut lines = text.lines();
    assert_eq!(
        lines.next(),
        Some("file,basis,bundle,row,column,file_value,report_value,same")
    );
    assert_eq!(text.lines().count(), 1 + 43);
    assert!(text.contains("csv,,스텝 표와 전체 줄,*,max_ms,7.001,7.001,true\n"));
}

#[test]
fn exports_csv_guards_formula_cells() {
    let csv = CSV.replace("*,30,13", "=HYPERLINK(1),1,0,,,,,,,,,\n*,30,13");
    let out = csv_only(export_items(&[file("", Ok(&csv))], None, false, true));
    let text = exports_csv(&out.checks);
    assert!(text.contains(",'=HYPERLINK(1),"), "{text}");
    assert!(!text.contains(",=HYPERLINK"), "{text}");
}

#[test]
fn export_items_too_many_rows() {
    use handicap_verify::exports::{MAX_CSV_ROWS, REASON_CSV_TOO_MANY_ROWS};
    let big = "x\n".repeat(MAX_CSV_ROWS + 1);
    let out = csv_only(export_items(&[file("", Ok(&big))], None, false, true));
    assert_eq!(out.items.len(), 1);
    assert_eq!(out.items[0].note.as_deref(), Some(REASON_CSV_TOO_MANY_ROWS));
}

#[test]
fn exports_csv_quotes_fields() {
    let evil = "a,b\"c";
    let csv = CSV.replace("*,30,13", "\"a,b\"\"c\",1,0,,,,,,,,,\n*,30,13");
    let out = csv_only(export_items(&[file("", Ok(&csv))], None, false, true));
    let text = exports_csv(&out.checks);
    assert!(text.contains("\"a,b\"\"c\""), "{text}");
    let rows = parse_csv(text.as_bytes()).unwrap();
    let n = rows
        .iter()
        .filter(|r| r.first().is_some_and(|c| c == "csv") && r[3] == evil)
        .count();
    assert_eq!(n, 1);
}

const STEP_HEADER: &str =
    "step_id,count,error_count,min_ms,mean_ms,p50_ms,p90_ms,p95_ms,p99_ms,max_ms,stdev_ms,capped\n";
const STAR_ROW: &str = "*,30,13,1.000,2.500,2.000,4.000,5.000,6.000,7.001,1.234,false\n";

/// 스텝 `n`개짜리 리포트(준비 스텝·응답 시간 기준 없음)와 그와 맞는 CSV.
fn many_steps(n: usize) -> (serde_json::Value, String) {
    let mut r = report();
    let o = r.as_object_mut().unwrap();
    o.remove("setup");
    o.remove("latency_basis");
    let steps: Vec<serde_json::Value> = (0..n)
        .map(|i| serde_json::json!({ "step_id": format!("s{i}"), "count": 1, "error_count": 0 }))
        .collect();
    r["steps"] = serde_json::json!(steps);
    let mut csv = String::from(STEP_HEADER);
    for i in 0..n {
        csv.push_str(&format!("s{i},1,0,,,,,,,,,\n"));
    }
    csv.push_str(STAR_ROW);
    (r, csv)
}

#[test]
fn report_steps_at_the_cap_are_compared() {
    let (r, csv) = many_steps(MAX_REPORT_STEPS);
    let out = compare_csv(&rows(&csv), &r, "", false, true);
    assert_eq!(out.items.len(), 1);
    let i = &out.items[0];
    let cells = (MAX_REPORT_STEPS as u64 + 1) * 11;
    assert_eq!(
        (i.verdict, i.measured, i.cells),
        (Verdict::Match, 0.0, Some(cells))
    );
    assert_eq!((out.checks.len(), out.dropped), (MAX_CASE_CHECKS, 60_011));
}

#[test]
fn report_steps_over_the_cap_are_one_line() {
    let (r, csv) = many_steps(MAX_REPORT_STEPS + 1);
    let out = compare_csv(&rows(&csv), &r, "", false, true);
    assert_eq!(out.items.len(), 1);
    let i = &out.items[0];
    assert_eq!(i.label, format!("CSV · {BUNDLE_STEPS}"));
    assert_eq!(i.verdict, Verdict::Mismatch);
    assert!(i.measured.is_nan());
    assert_eq!(i.note.as_deref(), Some("리포트의 스텝 줄이 너무 많음"));
    assert_eq!(i.cells, Some(0));
    assert!(i.details.is_empty());
    assert!(out.checks.is_empty());
}

#[test]
fn report_setup_steps_over_the_cap_are_one_line() {
    let mut r = report();
    let step = r["setup"]["steps"][0].clone();
    let steps: Vec<serde_json::Value> = (0..=MAX_REPORT_STEPS)
        .map(|i| {
            let mut s = step.clone();
            s["step_id"] = serde_json::json!(format!("u{i}"));
            s
        })
        .collect();
    r["setup"]["steps"] = serde_json::json!(steps);
    let out = compare_csv(&rows(CSV), &r, "", false, true);
    let i = bundle(&out.items, BUNDLE_SETUP);
    assert_eq!(i.verdict, Verdict::Mismatch);
    assert!(i.measured.is_nan());
    assert_eq!(i.note.as_deref(), Some("리포트의 스텝 줄이 너무 많음"));
    assert_eq!(i.cells, Some(0));
    assert!(out.checks.iter().all(|c| c.bundle != BUNDLE_SETUP));
    // 다른 묶음은 그대로 맞댄다 — 파일의 준비 스텝 블록은 모르는 줄로 세지 않는다.
    assert_eq!(bundle(&out.items, BUNDLE_STEPS).verdict, Verdict::Match);
    assert_eq!(
        bundle(&out.items, BUNDLE_LATENCY_BASIS).verdict,
        Verdict::Match
    );
    assert_eq!(out.checks.len(), 33 + 1);
}

#[test]
fn parse_csv_too_many_cells() {
    let ok = "x,x\n".repeat(MAX_CSV_CELLS / 2);
    let parsed = parse_csv(ok.as_bytes()).unwrap();
    assert_eq!(parsed.iter().map(Vec::len).sum::<usize>(), MAX_CSV_CELLS);
    let over = format!("{ok}x\n");
    assert_eq!(parse_csv(over.as_bytes()), Err(ReadError::TooManyCells));
}

#[test]
fn parse_csv_commas_only_is_too_many_cells() {
    // 줄 하나에 쉼표만 — 줄 수 상한에는 닿지 않는다.
    let body = format!("{}\n", ",".repeat(2 * MAX_CSV_CELLS));
    assert_eq!(parse_csv(body.as_bytes()), Err(ReadError::TooManyCells));
}

#[test]
fn export_items_too_many_cells() {
    let big = ",".repeat(MAX_CSV_CELLS);
    let out = csv_only(export_items(&[file("", Ok(&big))], None, false, true));
    assert_eq!(out.items.len(), 1);
    assert_eq!(
        out.items[0].note.as_deref(),
        Some(REASON_CSV_TOO_MANY_CELLS)
    );
    assert_eq!(REASON_CSV_TOO_MANY_CELLS, "CSV 칸이 너무 많음");
}

#[test]
fn clip_text_replaces_bidi_and_zero_width() {
    assert_eq!(
        clip_text(
            "a\u{200B}b\u{200F}c\u{202A}d\u{202E}e\u{2060}f\u{2069}g\u{2028}h\u{2029}i\u{FEFF}j한글 Latin"
        ),
        "a?b?c?d?e?f?g?h?i?j한글 Latin"
    );
    assert_eq!(clip_text("\u{200C}\u{202C}\u{2066}"), "???");
    // 아랍 글자 표시(ALM)도 방향을 바꾼다.
    assert_eq!(clip_text("a\u{061C}b"), "a?b");
}

#[test]
fn clip_text_never_cuts_inside_a_digit_run() {
    // 64자 경계가 10자리 시각의 가운데: 그 수의 앞 조각을 남기지 않는다.
    let s = format!("{}1733650000", "a".repeat(60));
    assert_eq!(clip_text(&s), format!("{}…", "a".repeat(60)));
    // 소수 자리 가운데서 잘려도 잘린 숫자 조각은 버린다.
    let s = format!("{}1.25", "a".repeat(61));
    assert_eq!(clip_text(&s), format!("{}1.…", "a".repeat(61)));
    // 숫자만 이어진 글.
    assert_eq!(clip_text(&"7".repeat(100)), "…");
    // 숫자 무리 밖에서 잘리면 전과 같다.
    let s = format!("{}12bbb", "a".repeat(62));
    assert_eq!(clip_text(&s), format!("{}12…", "a".repeat(62)));
    let s = format!("{}1b2", "a".repeat(63));
    assert_eq!(clip_text(&s), format!("{}1…", "a".repeat(63)));
}

/// 덤프 CSV에 적힌 파일 값 칸.
fn dumped_file_value(got: &str) -> String {
    let c = CellCheck::new("csv", "", "b", "r", "c", got, "", false);
    let text = exports_csv(&[c]);
    let line = text.lines().nth(1).unwrap();
    line.split(',').nth(5).unwrap().to_string()
}

#[test]
fn exports_csv_formula_guard_variants() {
    assert_eq!(dumped_file_value(" =1+1"), "' =1+1");
    assert_eq!(dumped_file_value("＝1"), "'＝1");
    assert_eq!(dumped_file_value("＋1"), "'＋1");
    assert_eq!(dumped_file_value("－1"), "'－1");
    assert_eq!(dumped_file_value("＠1"), "'＠1");
    assert_eq!(dumped_file_value("-1"), "'-1");
    assert_eq!(dumped_file_value("12.5"), "12.5");
}

#[test]
fn over60_max_text_differs_in_details() {
    let mut r = report();
    r["summary"]["stats"]["max_us"] = serde_json::json!(60_000_000);
    r["summary"]["stats"]["capped"] = serde_json::json!(true);
    let star = |max: &str| {
        mutated(
            "*,30,13,1.000,2.500,2.000,4.000,5.000,6.000,7.001,1.234,false",
            &format!("*,30,13,1.000,2.500,2.000,4.000,5.000,6.000,{max},1.234,true"),
        )
    };
    let max_item = |csv: &str| {
        compare_csv(&rows(csv), &r, "", true, false)
            .items
            .into_iter()
            .find(|i| i.label == "CSV · 전체 줄의 최대")
            .unwrap()
    };
    let i = max_item(&star("60000.0"));
    assert_eq!((i.measured, i.verdict), (60000.0, Verdict::Mismatch));
    assert_eq!(i.details, ["파일 60000.0, 기대 60000.000"]);
    let i = max_item(&star("60000.000"));
    assert_eq!(i.verdict, Verdict::Match);
    assert!(i.details.is_empty());
}

#[test]
fn one_compare_call_never_builds_more_than_the_cap() {
    // 스텝 5,000개: 기다리는 칸이 5,001 × 11 = 55,011개다.
    let mut csv = String::from(
        "step_id,count,error_count,min_ms,mean_ms,p50_ms,p90_ms,p95_ms,p99_ms,max_ms,stdev_ms,capped\n",
    );
    let mut steps = Vec::new();
    for i in 0..5000 {
        csv.push_str(&format!("s{i},1,0,,,,,,,,,\n"));
        steps.push(serde_json::json!({ "step_id": format!("s{i}"), "count": 1, "error_count": 0 }));
    }
    csv.push_str("*,5000,0,,,,,,,,,\n");
    let r = serde_json::json!({ "summary": { "count": 5000, "errors": 0 }, "steps": steps, "sample": { "default": "all" } });
    let c = compare_csv(&parse_csv(csv.as_bytes()).unwrap(), &r, "", false, true);
    assert_eq!(c.items[0].cells, Some(55_011));
    assert_eq!(c.items[0].verdict, Verdict::Match);
    assert_eq!((c.checks.len(), c.dropped), (MAX_CASE_CHECKS, 5_011));
}

fn tiny_xlsx() -> Vec<u8> {
    let mut wb = rust_xlsxwriter::Workbook::new();
    for name in ["Summary", "Steps", "Windows", "Status"] {
        let ws = wb.add_worksheet();
        ws.set_name(name).unwrap();
        ws.write_string(0, 0, "x").unwrap();
    }
    wb.save_to_buffer().unwrap()
}

#[test]
fn xlsx_rows_follow_csv_rows_per_basis() {
    let mut whole = file("whole", Ok(CSV));
    whole.xlsx = Ok(tiny_xlsx());
    let mut steady = file("steady", Ok(CSV));
    steady.xlsx = Ok(tiny_xlsx());
    let out = export_items(&[whole, steady], None, false, false);
    let labels: Vec<&str> = out.items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "run 전체 기준 CSV · 스텝 표와 전체 줄",
            "run 전체 기준 CSV · 준비 스텝 블록",
            "run 전체 기준 CSV · 응답 시간 기준 줄",
            "run 전체 기준 진단 CSV · 파일을 읽지 못함",
            "run 전체 기준 XLSX · 시트 구성",
            "run 전체 기준 XLSX · 요약 시트",
            "run 전체 기준 XLSX · 스텝 시트",
            "run 전체 기준 XLSX · 준비 스텝 시트",
            "run 전체 기준 XLSX · 초별 값 시트",
            "run 전체 기준 XLSX · 상태 코드 시트",
            "run 전체 기준 XLSX · 진단 시트",
            "유지 구간 기준 CSV · 스텝 표와 전체 줄",
            "유지 구간 기준 CSV · 준비 스텝 블록",
            "유지 구간 기준 CSV · 응답 시간 기준 줄",
            "유지 구간 기준 진단 CSV · 파일을 읽지 못함",
            "유지 구간 기준 XLSX · 시트 구성",
            "유지 구간 기준 XLSX · 요약 시트",
            "유지 구간 기준 XLSX · 스텝 시트",
            "유지 구간 기준 XLSX · 준비 스텝 시트",
            "유지 구간 기준 XLSX · 초별 값 시트",
            "유지 구간 기준 XLSX · 상태 코드 시트",
            "유지 구간 기준 XLSX · 진단 시트",
        ]
    );
}

#[test]
fn xlsx_unreadable_keeps_csv_rows() {
    use handicap_verify::exports::{
        REASON_XLSX_TOO_BIG, REASON_XLSX_TOO_MANY_CELLS, REASON_XLSX_TOO_MUCH_TEXT,
        REASON_XLSX_UNREADABLE,
    };
    assert_eq!(
        [
            REASON_XLSX_UNREADABLE,
            REASON_XLSX_TOO_BIG,
            REASON_XLSX_TOO_MANY_CELLS,
            REASON_XLSX_TOO_MUCH_TEXT
        ],
        [
            "XLSX를 열지 못함",
            "풀린 크기가 상한을 넘음",
            "XLSX 칸이 너무 많음",
            "XLSX 글자가 너무 많음"
        ]
    );
    for (xlsx, reason) in [
        (Err("HTTP 500".to_string()), "HTTP 500"),
        (Ok(b"{\"error\":\"x\"}".to_vec()), REASON_XLSX_UNREADABLE),
        (Ok(Vec::new()), REASON_XLSX_UNREADABLE),
    ] {
        let mut f = file("", Ok(CSV));
        f.xlsx = xlsx;
        let out = export_items(&[f], None, true, true);
        let labels: Vec<&str> = out.items.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "CSV · 스텝 표와 전체 줄",
                "CSV · 준비 스텝 블록",
                "CSV · 응답 시간 기준 줄",
                "CSV · 전체 줄의 최대",
                "CSV · 전체 줄의 잘림 표시",
                "진단 CSV · 파일을 읽지 못함",
                "XLSX · 파일을 읽지 못함",
            ],
            "{reason}"
        );
        let x = out.items.last().unwrap();
        assert_eq!(
            (x.verdict, x.note.as_deref()),
            (Verdict::Mismatch, Some(reason))
        );
        assert!(x.measured.is_nan());
        assert!(out.items[..3].iter().all(|i| i.verdict == Verdict::Match));
    }
}

#[test]
fn case_checks_are_capped_across_files() {
    let head = "step_id,count,error_count,min_ms,mean_ms,p50_ms,p90_ms,p95_ms,p99_ms,max_ms,stdev_ms,capped\n";
    let mut csv = String::from(head);
    let mut steps = Vec::new();
    for i in 0..5000 {
        csv.push_str(&format!("s{i},1,0,,,,,,,,,\n"));
        steps.push(serde_json::json!({ "step_id": format!("s{i}"), "count": 1, "error_count": 0 }));
    }
    csv.push_str("*,5000,0,,,,,,,,,\n");
    let r = Arc::new(
        serde_json::json!({ "summary": { "count": 5000, "errors": 0 }, "steps": steps, "sample": { "default": "all" } }),
    );
    let mk = |basis: &'static str| ExportFile {
        basis,
        csv: Ok(csv.clone().into_bytes()),
        insights_csv: Err("HTTP 404".to_string()),
        xlsx: Err("HTTP 404".to_string()),
        report: r.clone(),
        other: None,
    };
    let out = export_items(&[mk("whole"), mk("steady")], None, false, true);
    assert_eq!(out.checks.len(), MAX_CASE_CHECKS + 1);
    let rest = out.checks.last().unwrap();
    assert_eq!(
        (rest.row.as_str(), rest.got.as_str(), rest.same),
        ("보이지 않은 나머지", "60022", false)
    );
}

#[test]
fn case_checks_are_capped() {
    // 스텝 5,000개: CSV가 기다리는 칸이 5,001 × 11 = 55,011개다.
    let head = "step_id,count,error_count,min_ms,mean_ms,p50_ms,p90_ms,p95_ms,p99_ms,max_ms,stdev_ms,capped\n";
    let mut csv = String::from(head);
    let mut steps = Vec::new();
    for i in 0..5000 {
        csv.push_str(&format!("s{i},1,0,,,,,,,,,\n"));
        steps.push(serde_json::json!({ "step_id": format!("s{i}"), "count": 1, "error_count": 0 }));
    }
    csv.push_str("*,5000,0,,,,,,,,,\n");
    let r = serde_json::json!({ "summary": { "count": 5000, "errors": 0 }, "steps": steps, "sample": { "default": "all" } });
    let f = ExportFile {
        basis: "",
        csv: Ok(csv.into_bytes()),
        insights_csv: Err("HTTP 404".to_string()),
        xlsx: Err("HTTP 404".to_string()),
        report: Arc::new(r),
        other: None,
    };
    let out = export_items(&[f], None, false, true);
    assert_eq!(out.items[0].cells, Some(55_011));
    assert_eq!(out.items[0].verdict, Verdict::Match);
    assert_eq!(out.checks.len(), MAX_CASE_CHECKS + 1);
    let rest = out.checks.last().unwrap();
    assert_eq!(
        (rest.row.as_str(), rest.got.as_str(), rest.same),
        ("보이지 않은 나머지", "5011", false)
    );
}

const INSIGHTS_HEAD: &str = "kind,severity,step_id,metric,value,pct,count,status_class,window_seconds,recommended,cause,recommended_workers,onset_second,achieved_per_sec,target_per_sec,runner_up_ms,error_kind,typical_in_flight,max_in_flight,drop_seconds,measured_seconds,attempted_per_sec,sent_ratio";

fn insights_file(insights_csv: Result<Vec<u8>, String>) -> ExportFile {
    let mut r = report();
    r["insights"] = serde_json::json!([]);
    ExportFile {
        basis: "",
        csv: Ok(CSV.as_bytes().to_vec()),
        insights_csv,
        xlsx: Err("HTTP 404".to_string()),
        report: Arc::new(r),
        other: None,
    }
}

fn empty_insights_csv() -> Vec<u8> {
    format!("{INSIGHTS_HEAD}\n\nlatency_basis,body\n").into_bytes()
}

#[test]
fn insights_lines_sit_between_csv_and_xlsx() {
    let out = export_items(
        &[insights_file(Ok(empty_insights_csv()))],
        None,
        false,
        false,
    );
    let labels: Vec<&str> = out.items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "CSV · 스텝 표와 전체 줄",
            "CSV · 준비 스텝 블록",
            "CSV · 응답 시간 기준 줄",
            "진단 CSV · 진단 줄",
            "진단 CSV · 응답 시간 기준 줄",
            "XLSX · 파일을 읽지 못함",
        ]
    );
    assert!(out.items[..5].iter().all(|i| i.verdict == Verdict::Match));
}

#[test]
fn insights_csv_unreadable() {
    let out = export_items(
        &[insights_file(Err("HTTP 500".to_string()))],
        None,
        false,
        false,
    );
    let item = out
        .items
        .iter()
        .find(|i| i.label.starts_with("진단 CSV · "))
        .unwrap();
    assert_eq!(item.label, "진단 CSV · 파일을 읽지 못함");
    assert_eq!(item.verdict, Verdict::Mismatch);
    assert_eq!(item.note.as_deref(), Some("HTTP 500"));
    let out = export_items(
        &[insights_file(Ok(vec![0xff, 0xfe, 0x41]))],
        None,
        false,
        false,
    );
    let item = out
        .items
        .iter()
        .find(|i| i.label.starts_with("진단 CSV · "))
        .unwrap();
    assert_eq!(item.label, "진단 CSV · 파일을 읽지 못함");
    assert_eq!(item.note.as_deref(), Some(REASON_CSV_UNREADABLE));
}

fn insights_note(body: String) -> (String, Option<String>) {
    let out = export_items(&[insights_file(Ok(body.into_bytes()))], None, false, false);
    let item = out
        .items
        .iter()
        .find(|i| i.label.starts_with("진단 CSV · "))
        .unwrap();
    (item.label.clone(), item.note.clone())
}

#[test]
fn insights_csv_too_many_rows() {
    use handicap_verify::exports::{MAX_CSV_ROWS, REASON_CSV_TOO_MANY_ROWS};
    let (label, note) = insights_note("x\n".repeat(MAX_CSV_ROWS + 1));
    assert_eq!(label, "진단 CSV · 파일을 읽지 못함");
    assert_eq!(note.as_deref(), Some(REASON_CSV_TOO_MANY_ROWS));
    assert_eq!(REASON_CSV_TOO_MANY_ROWS, "CSV 줄이 너무 많음");
}

#[test]
fn insights_csv_too_many_cells() {
    let (label, note) = insights_note(",".repeat(MAX_CSV_CELLS));
    assert_eq!(label, "진단 CSV · 파일을 읽지 못함");
    assert_eq!(note.as_deref(), Some(REASON_CSV_TOO_MANY_CELLS));
    assert_eq!(REASON_CSV_TOO_MANY_CELLS, "CSV 칸이 너무 많음");
}

// ---- 실패 종류 묶음 (A2) ----

use handicap_verify::exports_kinds::BUNDLE_FAILURE_KINDS;

/// 첫 스텝에 실패 종류 키가 있고 둘째 스텝(오류 10)은 키가 없는 리포트.
fn kinds_report() -> serde_json::Value {
    let mut r = report();
    r["steps"][0]["failure_kinds"] = serde_json::json!({ "body_check": 2, "timeout": 1 });
    r
}

const KINDS_BLOCK: &str = "\
step_id,failure_kind,count
01HX0000000000000000000011,body_check,2
01HX0000000000000000000011,timeout,1
01HX0000000000000000000012,not_recorded,
";

/// `CSV`의 스텝 표 뒤에 실패 종류 묶음 `block`을 끼운 파일.
fn with_kinds(block: &str) -> String {
    CSV.replacen(STAR_ROW, &format!("{STAR_ROW}\n{block}"), 1)
}

#[test]
fn kinds_matching_pair_is_all_match() {
    let items = run(&with_kinds(KINDS_BLOCK), &kinds_report());
    let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "CSV · 스텝 표와 전체 줄",
            "CSV · 실패 종류 묶음",
            "CSV · 준비 스텝 블록",
            "CSV · 응답 시간 기준 줄",
        ]
    );
    for i in &items {
        assert_eq!(i.verdict, Verdict::Match, "{} {:?}", i.label, i.details);
    }
    // 머리글 3칸 + 줄 셋의 건수 칸.
    assert_eq!(bundle(&items, BUNDLE_FAILURE_KINDS).cells, Some(6));
}

#[test]
fn kinds_count_changed_is_mismatch() {
    let csv = with_kinds(&KINDS_BLOCK.replace("body_check,2", "body_check,3"));
    let items = run(&csv, &kinds_report());
    let i = bundle(&items, BUNDLE_FAILURE_KINDS);
    assert_eq!((i.verdict, i.measured), (Verdict::Mismatch, 1.0));
    assert_eq!(
        i.details,
        ["01HX0000000000000000000011 · body_check · count: 파일 3, 리포트 2"]
    );
    assert_eq!(bundle(&items, BUNDLE_STEPS).verdict, Verdict::Match);
}

#[test]
fn kinds_block_missing_is_mismatch() {
    let items = run(CSV, &kinds_report());
    let i = bundle(&items, BUNDLE_FAILURE_KINDS);
    assert_eq!(i.verdict, Verdict::Mismatch);
    assert_eq!((i.cells, i.measured), (Some(6), 6.0));
}

#[test]
fn kinds_not_recorded_row_missing_is_mismatch() {
    let csv = with_kinds(&KINDS_BLOCK.replace("01HX0000000000000000000012,not_recorded,\n", ""));
    let items = run(&csv, &kinds_report());
    let i = bundle(&items, BUNDLE_FAILURE_KINDS);
    assert_eq!((i.verdict, i.measured), (Verdict::Mismatch, 1.0));
    assert_eq!(
        i.details,
        ["01HX0000000000000000000012 · not_recorded: 파일에 없는 줄"]
    );
}

#[test]
fn kinds_not_recorded_with_count_is_mismatch() {
    let csv = with_kinds(&KINDS_BLOCK.replace("not_recorded,", "not_recorded,0"));
    let i = bundle(&run(&csv, &kinds_report()), BUNDLE_FAILURE_KINDS).clone();
    assert_eq!((i.verdict, i.measured), (Verdict::Mismatch, 1.0));
}

#[test]
fn kinds_row_not_in_report_is_mismatch() {
    let csv = with_kinds(&format!("{KINDS_BLOCK}01HX0000000000000000000011,dns,1\n"));
    let items = run(&csv, &kinds_report());
    let i = bundle(&items, BUNDLE_FAILURE_KINDS);
    assert_eq!((i.verdict, i.measured), (Verdict::Mismatch, 1.0));
    assert_eq!(
        i.details,
        ["01HX0000000000000000000011 · dns: 리포트에 없는 줄"]
    );
}

#[test]
fn kinds_row_twice_is_mismatch() {
    let csv = with_kinds(&format!(
        "{KINDS_BLOCK}01HX0000000000000000000011,timeout,1\n"
    ));
    let i = bundle(&run(&csv, &kinds_report()), BUNDLE_FAILURE_KINDS).clone();
    assert_eq!((i.verdict, i.measured), (Verdict::Mismatch, 1.0));
}

#[test]
fn kinds_header_renamed_is_mismatch() {
    let csv = with_kinds(&KINDS_BLOCK.replace("failure_kind,count", "failure_kind,n"));
    let i = bundle(&run(&csv, &kinds_report()), BUNDLE_FAILURE_KINDS).clone();
    assert_eq!(i.verdict, Verdict::Mismatch);
}

#[test]
fn kinds_header_only_when_no_errors_is_match() {
    let mut r = report();
    r["steps"][0]["failure_kinds"] = serde_json::json!({});
    r["steps"][1]["failure_kinds"] = serde_json::json!({});
    let items = run(&with_kinds("step_id,failure_kind,count\n"), &r);
    let i = bundle(&items, BUNDLE_FAILURE_KINDS);
    assert_eq!((i.verdict, i.cells), (Verdict::Match, Some(3)));
}

#[test]
fn old_report_without_kinds_has_no_kinds_line() {
    let items = run(CSV, &report());
    assert!(
        items
            .iter()
            .all(|i| i.label != format!("CSV · {BUNDLE_FAILURE_KINDS}"))
    );
    // 옛 run 리포트에 묶음이 붙은 파일: 묶음 네 줄이 스텝 표의 모르는 줄이다.
    let items = run(&with_kinds(KINDS_BLOCK), &report());
    let i = bundle(&items, BUNDLE_STEPS);
    assert_eq!((i.verdict, i.measured), (Verdict::Mismatch, 4.0));
}

#[test]
fn kinds_not_an_object_is_one_line() {
    for bad in [
        serde_json::json!(null),
        serde_json::json!("x"),
        serde_json::json!([1]),
    ] {
        let mut r = kinds_report();
        r["steps"][1]["failure_kinds"] = bad.clone();
        let items = run(&with_kinds(KINDS_BLOCK), &r);
        let i = bundle(&items, BUNDLE_FAILURE_KINDS);
        assert_eq!(i.verdict, Verdict::Mismatch, "{bad}");
        assert!(i.measured.is_nan(), "{bad}");
        assert_eq!(i.cells, Some(0), "{bad}");
        assert_eq!(
            i.note.as_deref(),
            Some("리포트의 failure_kinds를 읽지 못함")
        );
    }
}

#[test]
fn kinds_count_not_an_integer_never_matches() {
    let mut r = kinds_report();
    r["steps"][0]["failure_kinds"]["timeout"] = serde_json::json!("1");
    let i = bundle(&run(&with_kinds(KINDS_BLOCK), &r), BUNDLE_FAILURE_KINDS).clone();
    assert_eq!((i.verdict, i.measured), (Verdict::Mismatch, 1.0));
}

#[test]
fn kinds_report_steps_over_the_cap_are_one_line() {
    let (mut r, csv) = many_steps(MAX_REPORT_STEPS + 1);
    r["steps"][0]["failure_kinds"] = serde_json::json!({});
    let out = compare_csv(&rows(&csv), &r, "", false, true);
    let i = bundle(&out.items, BUNDLE_FAILURE_KINDS);
    assert_eq!(i.verdict, Verdict::Mismatch);
    assert!(i.measured.is_nan());
    assert_eq!(i.note.as_deref(), Some("리포트의 스텝 줄이 너무 많음"));
    assert_eq!(i.cells, Some(0));
}

#[test]
fn kinds_rows_over_the_cap_are_one_line() {
    use handicap_verify::exports_xlsx::MAX_REPORT_WINDOWS;
    let mut r = kinds_report();
    let many: serde_json::Map<String, serde_json::Value> = (0..=MAX_REPORT_WINDOWS)
        .map(|i| (format!("k{i}"), serde_json::json!(1)))
        .collect();
    r["steps"][0]["failure_kinds"] = serde_json::Value::Object(many);
    let out = compare_csv(&rows(&with_kinds(KINDS_BLOCK)), &r, "", false, true);
    let i = bundle(&out.items, BUNDLE_FAILURE_KINDS);
    assert_eq!(i.verdict, Verdict::Mismatch);
    assert!(i.measured.is_nan());
    assert_eq!(i.cells, Some(0));
    assert_eq!(i.note.as_deref(), Some("리포트의 실패 종류 줄이 너무 많음"));
    assert!(out.checks.iter().all(|c| c.bundle != BUNDLE_FAILURE_KINDS));
}

// ---- 실패 응답 코드 묶음 (body-check B3) ----

const FIELDS_BLOCK: &str = "\
step_id,kind,code,code_truncated,count,message_state,message,message_truncated
01HX0000000000000000000011,code,E1001,false,3,same,재고,false
01HX0000000000000000000011,no_body,,,0,,,
";

/// 리포트에 `failure_fields` 키가 있으면 이 묶음은 알려진 묶음이라 「모르는 줄」이 없다 — 내용은
/// 맞대지 않는다. 키가 없으면(옛 run) 스텝 표 묶음에 모르는 줄로 잡힌다.
#[test]
fn csv_failure_fields_block_known() {
    let csv = with_kinds(FIELDS_BLOCK);
    let mut r = report();
    r["steps"][0]["failure_fields"] = serde_json::json!({ "code_path": "$.code", "counts": null });
    let items = run(&csv, &r);
    let i = bundle(&items, BUNDLE_STEPS);
    assert_eq!(
        (i.verdict, i.measured),
        (Verdict::Match, 0.0),
        "{:?}",
        i.details
    );

    let items = run(&csv, &report());
    let i = bundle(&items, BUNDLE_STEPS);
    assert_eq!(i.verdict, Verdict::Mismatch);
    assert!(i.measured >= 1.0);
    assert!(
        i.details.iter().any(|d| d.contains("모르는 줄")),
        "{:?}",
        i.details
    );
}

/// 리포트에 `failure_fields` 키가 있는데 파일에 그 묶음이 없으면 불일치다(XLSX의 시트 있음 칸과 짝).
#[test]
fn csv_failure_fields_block_missing_is_mismatch() {
    let mut r = report();
    r["steps"][0]["failure_fields"] = serde_json::json!({ "code_path": "$.code", "counts": null });
    let items = run(CSV, &r);
    let i = bundle(&items, "실패 응답 코드 묶음");
    assert_eq!(i.verdict, Verdict::Mismatch);
    assert_eq!(i.cells, Some(0));
    // 묶음이 있으면 이 줄은 나오지 않는다.
    let items = run(&with_kinds(FIELDS_BLOCK), &r);
    assert!(items.iter().all(|i| i.label != "CSV · 실패 응답 코드 묶음"));
    // 키가 없는 리포트에도 나오지 않는다.
    let items = run(CSV, &report());
    assert!(items.iter().all(|i| i.label != "CSV · 실패 응답 코드 묶음"));
}
