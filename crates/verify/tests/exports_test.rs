use handicap_verify::exports::{ReadError, clip_text, parse_csv};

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
