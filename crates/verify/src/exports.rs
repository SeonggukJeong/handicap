//! 내려받은 내보내기 파일(CSV·XLSX)을 리포트 JSON과 맞대는 바탕 — CSV 줄·칸 나누기, 두 파일이
//! 같이 쓰는 묶음·검사 기록·`capped` 읽기, 덧말용 글자 자르기. XLSX 맞대기는 `exports_xlsx`.

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::Arc;

use serde_json::Value;

use crate::compare::{EXTRA_ROWS, Item, Reference, SecondFrame, Source, Unit, Verdict};
use crate::exports_insights::compare_insights_csv;
use crate::exports_xlsx::compare_xlsx;
use crate::xlsx_read::{XlsxError, read_xlsx};

/// 파일을 줄·칸으로 읽지 못한 까닭.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum ReadError {
    NotUtf8,
    UnclosedQuote,
    TooManyRows,
    TooManyCells,
}

/// 읽는 줄 수의 상한. 대상이 준 줄 수만큼 메모리를 잡지 않는다.
pub const MAX_CSV_ROWS: usize = 1_000_000;

/// 읽는 칸 수(모든 줄의 합)의 상한. 쉼표만 이어진 본문도 칸마다 `String`을 잡는다.
pub const MAX_CSV_CELLS: usize = 1_000_000;

/// 리포트의 `steps`·`setup.steps` 길이 상한. 기다리는 줄은 리포트에서 오므로
/// 넘으면 그 묶음은 줄을 만들지 않는다.
pub const MAX_REPORT_STEPS: usize = 10_000;

const CLIP_CHARS: usize = 64;

/// 제어 문자에 더해, 보이지 않게 글의 방향을 바꾸거나 폭이 없는 글자.
fn hidden_char(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{061C}'
                | '\u{200B}'..='\u{200F}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2060}'..='\u{2069}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{FEFF}'
        )
}

/// 덧말에 싣는 글자: 제어 문자·방향을 바꾸거나 폭이 없는 글자는 `?`,
/// 64자(글자 수)를 넘으면 잘라 `…`을 붙인다. 자르는 자리가 ASCII 숫자 무리의 가운데이면
/// 그 무리의 남은 앞 조각을 버린다 — 잘린 시각의 앞자리가 가리기(`hide_times`)를 비켜 가지 않게.
pub fn clip_text(s: &str) -> String {
    let mut out: String = s
        .chars()
        .take(CLIP_CHARS)
        .map(|c| if hidden_char(c) { '?' } else { c })
        .collect();
    if let Some(next) = s.chars().nth(CLIP_CHARS) {
        if next.is_ascii_digit() {
            let keep = out.trim_end_matches(|c: char| c.is_ascii_digit()).len();
            out.truncate(keep);
        }
        out.push('…');
    }
    out
}

/// CSV 바이트를 줄마다 칸의 목록으로 읽는다. 빈 줄은 빈 `Vec`.
pub fn parse_csv(bytes: &[u8]) -> Result<Vec<Vec<String>>, ReadError> {
    let text = std::str::from_utf8(bytes).map_err(|_| ReadError::NotUtf8)?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut fields: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut field_quoted = false;
    let mut in_quotes = false;
    // 마지막 줄 끝의 줄바꿈이 없어도 남은 글자가 있으면 한 줄이다.
    let mut pending = false;
    let mut cells = 0usize;
    let mut chars = text.chars().peekable();

    fn push_field(
        fields: &mut Vec<String>,
        field: &mut String,
        cells: &mut usize,
    ) -> Result<(), ReadError> {
        if *cells >= MAX_CSV_CELLS {
            return Err(ReadError::TooManyCells);
        }
        *cells += 1;
        fields.push(std::mem::take(field));
        Ok(())
    }

    fn end_row(
        rows: &mut Vec<Vec<String>>,
        fields: &mut Vec<String>,
        field: &mut String,
        quoted: &mut bool,
        cells: &mut usize,
    ) -> Result<(), ReadError> {
        if rows.len() >= MAX_CSV_ROWS {
            return Err(ReadError::TooManyRows);
        }
        if fields.is_empty() && field.is_empty() && !*quoted {
            rows.push(Vec::new());
        } else {
            push_field(fields, field, cells)?;
            rows.push(std::mem::take(fields));
        }
        *quoted = false;
        Ok(())
    }

    while let Some(c) = chars.next() {
        pending = true;
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(c);
            }
            continue;
        }
        match c {
            '"' if field.is_empty() && !field_quoted => {
                in_quotes = true;
                field_quoted = true;
            }
            ',' => {
                push_field(&mut fields, &mut field, &mut cells)?;
                field_quoted = false;
            }
            '\n' => {
                end_row(
                    &mut rows,
                    &mut fields,
                    &mut field,
                    &mut field_quoted,
                    &mut cells,
                )?;
                pending = false;
            }
            '\r' if chars.peek() == Some(&'\n') => {}
            _ => field.push(c),
        }
    }
    if in_quotes {
        return Err(ReadError::UnclosedQuote);
    }
    if pending {
        end_row(
            &mut rows,
            &mut fields,
            &mut field,
            &mut field_quoted,
            &mut cells,
        )?;
    }
    Ok(rows)
}

pub const SECTION_EXPORTS: &str = "내보낸 파일";
pub const BUNDLE_STEPS: &str = "스텝 표와 전체 줄";
pub const BUNDLE_SETUP: &str = "준비 스텝 블록";
pub const BUNDLE_LATENCY_BASIS: &str = "응답 시간 기준 줄";
pub const BUNDLE_CONNECTION: &str = "연결 방식 줄";

pub(crate) const STEP_COLUMNS: [&str; 12] = [
    "step_id",
    "count",
    "error_count",
    "min_ms",
    "mean_ms",
    "p50_ms",
    "p90_ms",
    "p95_ms",
    "p99_ms",
    "max_ms",
    "stdev_ms",
    "capped",
];
pub(crate) const STAT_COLUMNS: [(&str, &str); 8] = [
    ("min_ms", "min_us"),
    ("mean_ms", "mean_us"),
    ("p50_ms", "p50_us"),
    ("p90_ms", "p90_us"),
    ("p95_ms", "p95_us"),
    ("p99_ms", "p99_us"),
    ("max_ms", "max_us"),
    ("stdev_ms", "stdev_us"),
];
const SETUP_SUMMARY_COLUMNS: [&str; 3] = ["setup_ok", "setup_failed", "setup_interrupted"];
const SETUP_STEP_COLUMNS: [&str; 7] = [
    "setup_step_id",
    "count",
    "error_count",
    "p50_ms",
    "p95_ms",
    "max_ms",
    "capped",
];
const SETUP_CAP_MS: u64 = 60_000;
pub(crate) const STAR: &str = "*";
const SUMMARY_ROW: &str = "요약";
const LATENCY_ROW: &str = "latency_basis";
const LATENCY_COLUMN: &str = "값";
pub(crate) const CONNECTION_ROWS: [&str; 2] = ["connection_mode", "connections_opened_whole_run"];
pub(crate) const REST_ROW: &str = "보이지 않은 나머지";

/// 한 호출이 남기는 맞댄 칸(`CellCheck`)의 상한. 넘는 칸은 `Compared::dropped`에 수만 센다.
pub const MAX_CASE_CHECKS: usize = 50_000;

/// 기다린 칸 하나를 파일과 맞댄 결과. `CellCheck::new`로만 만든다.
#[non_exhaustive]
pub struct CellCheck {
    pub file: &'static str,
    pub basis: &'static str,
    pub bundle: &'static str,
    pub row: String,
    pub column: String,
    pub got: String,
    pub want: String,
    pub same: bool,
}

impl CellCheck {
    /// `row`·`got`·`want`는 `clip_text`를 거쳐 담는다.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        file: &'static str,
        basis: &'static str,
        bundle: &'static str,
        row: &str,
        column: &str,
        got: &str,
        want: &str,
        same: bool,
    ) -> CellCheck {
        CellCheck {
            file,
            basis,
            bundle,
            row: clip_text(row),
            column: column.to_string(),
            got: clip_text(got),
            want: clip_text(want),
            same,
        }
    }
}

pub struct Compared {
    pub items: Vec<Item>,
    pub checks: Vec<CellCheck>,
    /// 상한(`MAX_CASE_CHECKS`)을 넘어 남기지 않은 맞댄 칸의 수.
    pub dropped: u64,
}

/// 한 호출의 모든 묶음이 나눠 쓰는 `CellCheck` 자리.
pub(crate) struct Budget {
    left: Cell<usize>,
    dropped: Cell<u64>,
}

impl Budget {
    pub(crate) fn new() -> Budget {
        Budget {
            left: Cell::new(MAX_CASE_CHECKS),
            dropped: Cell::new(0),
        }
    }

    pub(crate) fn dropped(&self) -> u64 {
        self.dropped.get()
    }

    fn take(&self) -> bool {
        let left = self.left.get();
        if left == 0 {
            self.dropped.set(self.dropped.get() + 1);
            false
        } else {
            self.left.set(left - 1);
            true
        }
    }
}

pub(crate) struct ExpCell {
    pub(crate) column: &'static str,
    /// None = 리포트에서 값을 읽지 못함(어떤 칸과도 같지 않다).
    pub(crate) want: Option<String>,
}

pub(crate) struct ExpRow {
    pub(crate) key: String,
    pub(crate) cells: Vec<ExpCell>,
    /// 리포트에 같은 열쇠의 줄이 둘.
    pub(crate) dup: bool,
}

/// 한 묶음의 맞댄 결과를 모으는 그릇.
pub(crate) struct Bundle<'a> {
    /// "csv"·"xlsx".
    file: &'static str,
    name: &'static str,
    basis: &'static str,
    label: String,
    keep: bool,
    budget: &'a Budget,
    expected: u64,
    bad: u64,
    covered: u64,
    details: Vec<String>,
    extras: u64,
    checks: Vec<CellCheck>,
}

impl<'a> Bundle<'a> {
    /// `file`은 "csv"·"xlsx".
    pub(crate) fn new(
        file: &'static str,
        name: &'static str,
        basis: &'static str,
        keep: bool,
        budget: &'a Budget,
    ) -> Self {
        let label = match file {
            "xlsx" => file_label(basis, "XLSX", name),
            _ => file_label(basis, "CSV", name),
        };
        Self::with_label(file, name, basis, label, keep, budget)
    }

    /// 줄 이름(`label`)과 검사 기록의 파일 꼬리표(`file`)를 부르는 쪽이 정한다.
    pub(crate) fn with_label(
        file: &'static str,
        name: &'static str,
        basis: &'static str,
        label: String,
        keep: bool,
        budget: &'a Budget,
    ) -> Self {
        Bundle {
            file,
            name,
            basis,
            label,
            keep,
            budget,
            expected: 0,
            bad: 0,
            covered: 0,
            details: Vec::new(),
            extras: 0,
            checks: Vec::new(),
        }
    }

    /// 어긋난 칸 `cells`개를 한 줄로 적는다. 적는 줄은 `EXTRA_ROWS`개까지다.
    pub(crate) fn bad_line(&mut self, cells: u64, text: impl FnOnce() -> String) {
        if cells == 0 {
            return;
        }
        self.bad += cells;
        if self.details.len() < EXTRA_ROWS {
            self.details.push(text());
            self.covered += cells;
        }
    }

    fn push_check(
        &mut self,
        row: &str,
        column: &str,
        got: Option<&str>,
        want: Option<&str>,
        same: bool,
    ) {
        if !self.keep || !self.budget.take() {
            return;
        }
        self.checks.push(CellCheck::new(
            self.file,
            self.basis,
            self.name,
            row,
            column,
            got.unwrap_or(""),
            want.unwrap_or(""),
            same,
        ));
    }

    /// 기다린 칸 하나. 같은지는 자르기 전의 글자로 본다.
    pub(crate) fn cell(&mut self, row: &str, column: &str, got: Option<&str>, want: Option<&str>) {
        self.expected += 1;
        let same = matches!((got, want), (Some(g), Some(w)) if g == w);
        if !same {
            self.bad_line(1, || match got {
                Some(g) => format!(
                    "{} · {column}: 파일 {}, 리포트 {}",
                    clip_text(row),
                    clip_text(g),
                    clip_text(want.unwrap_or(""))
                ),
                None => format!("{} · {column}: 파일에 없는 칸", clip_text(row)),
            });
        }
        self.push_check(row, column, got, want, same);
    }

    /// 기다린 칸 하나. 같은지는 부르는 쪽이 가리기 전의 글자로 보고(`same`),
    /// `row`·`got`·`want`는 이미 가린 보여 줄 글자다.
    pub(crate) fn cell_shown(
        &mut self,
        row: &str,
        column: &str,
        same: bool,
        got: Option<&str>,
        want: Option<&str>,
    ) {
        self.expected += 1;
        if !same {
            self.bad_line(1, || match got {
                Some(g) => format!(
                    "{} · {column}: 파일 {}, 리포트 {}",
                    clip_text(row),
                    clip_text(g),
                    clip_text(want.unwrap_or(""))
                ),
                None => format!("{} · {column}: 파일에 없는 칸", clip_text(row)),
            });
        }
        self.push_check(row, column, got, want, same);
    }

    /// 값을 덤프에 싣지 않는 칸 하나. 덧말·덤프에는 `shown`만 적는다.
    pub(crate) fn cell_masked(&mut self, row: &str, column: &str, same: bool, shown: &str) {
        self.expected += 1;
        if !same {
            self.bad_line(1, || format!("{} · {column}: {shown}", clip_text(row)));
        }
        self.push_check(row, column, Some(shown), None, same);
    }

    /// 리포트가 기다리지 않는 것 하나(1칸). 검사 기록은 `EXTRA_ROWS`개까지만 남는다.
    pub(crate) fn extra(&mut self, row: &str, text: impl FnOnce() -> String) {
        self.extras += 1;
        self.bad_line(1, text);
        if self.extras <= EXTRA_ROWS as u64 {
            self.push_check(row, "", None, None, false);
        }
    }

    /// 파일에 통째로 없는 줄들: 그 줄들이 기다리던 칸이 모두 어긋난다.
    pub(crate) fn missing_rows(&mut self, text: impl FnOnce() -> String, rows: &[ExpRow]) {
        let n: u64 = rows.iter().map(|r| r.cells.len() as u64).sum();
        self.expected += n;
        self.bad_line(n, text);
        for row in rows {
            for c in &row.cells {
                self.push_check(&row.key, c.column, None, c.want.as_deref(), false);
            }
        }
    }

    pub(crate) fn finish(mut self) -> (Item, Vec<CellCheck>) {
        if self.keep && self.extras > EXTRA_ROWS as u64 {
            let rest = self.extras - EXTRA_ROWS as u64;
            self.push_check(REST_ROW, "", Some(&rest.to_string()), None, false);
        }
        let mut details = self.details;
        if self.bad > self.covered {
            details.push(format!("보이지 않은 나머지 {}칸", self.bad - self.covered));
        }
        let verdict = if self.bad == 0 && self.expected >= 1 {
            Verdict::Match
        } else {
            Verdict::Mismatch
        };
        let mut item = export_item(
            self.label,
            Unit::Count,
            0.0,
            self.bad as f64,
            verdict,
            Some(format!("맞댄 칸 {}", self.expected)),
        );
        item.cells = Some(self.expected);
        item.details = details;
        (item, self.checks)
    }
}

fn basis_prefix(basis: &str) -> &'static str {
    match basis {
        "whole" => "run 전체 기준 ",
        "steady" => "유지 구간 기준 ",
        _ => "",
    }
}

pub(crate) fn file_label(basis: &str, file: &str, name: &str) -> String {
    format!("{}{file} · {name}", basis_prefix(basis))
}

pub(crate) fn export_item(
    label: String,
    unit: Unit,
    truth: f64,
    measured: f64,
    verdict: Verdict,
    note: Option<String>,
) -> Item {
    Item {
        label,
        unit,
        truth,
        measured,
        lower: None,
        upper: None,
        verdict,
        note,
        reference: Reference::Expected,
        measured_by: Source::Handicap,
        section: Some(SECTION_EXPORTS.to_string()),
        band: None,
        cells: None,
        details: Vec::new(),
    }
}

/// 파일을 읽지 못한 항목. `file`은 "CSV"·"XLSX".
pub fn unreadable_item(file: &str, basis: &'static str, reason: &str) -> Item {
    export_item(
        file_label(basis, file, "파일을 읽지 못함"),
        Unit::Count,
        0.0,
        f64::NAN,
        Verdict::Mismatch,
        Some(reason.to_string()),
    )
}

pub(crate) const REPORT_STEPS_TOO_MANY: &str = "리포트의 스텝 줄이 너무 많음";

pub(crate) fn too_many_steps(steps: Option<&Value>) -> bool {
    steps
        .and_then(Value::as_array)
        .is_some_and(|s| s.len() > MAX_REPORT_STEPS)
}

/// 기다리는 줄을 만들지 못한 묶음(불일치, 값 없음, 맞댄 칸 0). `file`은 "CSV"·"XLSX".
pub(crate) fn no_rows_item(file: &str, basis: &str, name: &str, reason: &str) -> Item {
    let mut item = export_item(
        file_label(basis, file, name),
        Unit::Count,
        0.0,
        f64::NAN,
        Verdict::Mismatch,
        Some(reason.to_string()),
    );
    item.cells = Some(0);
    item
}

fn int(v: Option<&Value>) -> Option<u64> {
    v.and_then(Value::as_u64)
}

pub(crate) fn exp_cell(column: &'static str, want: Option<String>) -> ExpCell {
    ExpCell { column, want }
}

/// 열쇠가 겹치면 첫 줄만 두고 `dup`을 켠다.
pub(crate) fn push_exp_row(
    rows: &mut Vec<ExpRow>,
    index: &mut HashMap<String, usize>,
    key: String,
    cells: Vec<ExpCell>,
) {
    push_exp_row_id(rows, index, key.clone(), key, cells);
}

/// `id`가 겹치면 첫 줄만 두고 `dup`을 켠다. `key`는 줄의 이름이다.
pub(crate) fn push_exp_row_id(
    rows: &mut Vec<ExpRow>,
    index: &mut HashMap<String, usize>,
    id: String,
    key: String,
    cells: Vec<ExpCell>,
) {
    if let Some(&i) = index.get(&id) {
        if let Some(row) = rows.get_mut(i) {
            row.dup = true;
        }
    } else {
        index.insert(id, rows.len());
        rows.push(ExpRow {
            key,
            cells,
            dup: false,
        });
    }
}

/// 리포트 통계의 `capped`: 키가 없으면 거짓(spec R11), 있는데 참거짓이 아니면 None(읽지 못함 —
/// 어떤 칸과도 같지 않다). CSV·XLSX가 같이 쓴다.
pub(crate) fn capped_flag(obj: &Value) -> Option<bool> {
    match obj.get("capped") {
        None => Some(false),
        Some(v) => v.as_bool(),
    }
}

fn step_cells(
    count: Option<&Value>,
    errors: Option<&Value>,
    stats: Option<&Value>,
    default_passed: bool,
) -> Vec<ExpCell> {
    let (count, errors) = (int(count), int(errors));
    let stats = stats.filter(|s| s.is_object());
    let blank = stats.is_none() || (default_passed && count.is_some() && count == errors);
    let mut cells = vec![
        exp_cell("count", count.map(|n| n.to_string())),
        exp_cell("error_count", errors.map(|n| n.to_string())),
    ];
    for (column, key) in STAT_COLUMNS {
        let want = match stats {
            Some(s) if !blank => int(s.get(key)).map(|u| format!("{}.{:03}", u / 1000, u % 1000)),
            _ => Some(String::new()),
        };
        cells.push(exp_cell(column, want));
    }
    let capped = match stats {
        Some(s) if !blank => capped_flag(s).map(|b| b.to_string()),
        _ => Some(String::new()),
    };
    cells.push(exp_cell("capped", capped));
    cells
}

/// 스텝 표와 전체 줄이 기다리는 줄들. 리포트에 `summary`·`steps`가 없으면 None.
fn expected_steps(report: &Value) -> Option<Vec<ExpRow>> {
    let summary = report.get("summary").filter(|v| v.is_object())?;
    let steps = report.get("steps")?.as_array()?;
    let default_passed = report
        .get("sample")
        .and_then(|s| s.get("default"))
        .and_then(Value::as_str)
        == Some("passed");
    let mut rows = Vec::new();
    let mut index = HashMap::new();
    for s in steps {
        let key = s.get("step_id").and_then(Value::as_str).unwrap_or("");
        let cells = step_cells(
            s.get("count"),
            s.get("error_count"),
            s.get("stats"),
            default_passed,
        );
        push_exp_row(&mut rows, &mut index, key.to_string(), cells);
    }
    let cells = step_cells(
        summary.get("count"),
        summary.get("errors"),
        summary.get("stats"),
        default_passed,
    );
    push_exp_row(&mut rows, &mut index, STAR.to_string(), cells);
    Some(rows)
}

/// 준비 스텝 블록이 기다리는 줄들(첫 줄이 요약). 리포트에 `setup`이 없으면 None.
fn expected_setup(report: &Value) -> Option<Vec<ExpRow>> {
    let setup = report.get("setup").filter(|v| !v.is_null())?;
    let summary: Vec<ExpCell> = [
        ("setup_ok", "ok"),
        ("setup_failed", "failed"),
        ("setup_interrupted", "interrupted"),
    ]
    .into_iter()
    .map(|(column, key)| exp_cell(column, int(setup.get(key)).map(|n| n.to_string())))
    .collect();
    let mut rows = vec![ExpRow {
        key: SUMMARY_ROW.to_string(),
        cells: summary,
        dup: false,
    }];
    let mut index = HashMap::new();
    let steps = setup.get("steps").and_then(Value::as_array);
    for s in steps.into_iter().flatten() {
        let key = s.get("step_id").and_then(Value::as_str).unwrap_or("");
        let ms = [
            int(s.get("p50_ms")),
            int(s.get("p95_ms")),
            int(s.get("max_ms")),
        ];
        let capped = ms
            .iter()
            .all(Option::is_some)
            .then(|| ms.iter().flatten().any(|&v| v >= SETUP_CAP_MS).to_string());
        let clamp = |v: Option<u64>| v.map(|v| v.min(SETUP_CAP_MS).to_string());
        let cells = vec![
            exp_cell("count", int(s.get("count")).map(|n| n.to_string())),
            exp_cell("error_count", int(s.get("errors")).map(|n| n.to_string())),
            exp_cell("p50_ms", clamp(ms[0])),
            exp_cell("p95_ms", clamp(ms[1])),
            exp_cell("max_ms", clamp(ms[2])),
            exp_cell("capped", capped),
        ];
        push_exp_row(&mut rows, &mut index, key.to_string(), cells);
    }
    Some(rows)
}

pub(crate) fn header_index(header: &[String]) -> HashMap<&str, usize> {
    let mut idx = HashMap::new();
    for (i, h) in header.iter().enumerate() {
        idx.entry(h.as_str()).or_insert(i);
    }
    idx
}

/// 머리글의 같은 이름·모르는 이름을 1칸씩 센다. 같은 이름은 첫째 것을 쓴다.
/// 같은지는 가리기 전 글자로 보고, 보이는 글자만 `ids`(run id)로 가린다.
pub(crate) fn analyze_header<'a>(
    b: &mut Bundle<'_>,
    header: &'a [String],
    known: &[&str],
    ids: &[String],
) -> HashMap<&'a str, usize> {
    let idx = header_index(header);
    for (i, h) in header.iter().enumerate() {
        let note = if idx.get(h.as_str()) != Some(&i) {
            "같은 칸이 둘"
        } else if !known.contains(&h.as_str()) {
            "리포트에 없는 칸"
        } else {
            continue;
        };
        let shown = crate::exports_compare::masked(h, ids);
        b.extra(&shown, || format!("머리글 {}: {note}", clip_text(&shown)));
    }
    idx
}

pub(crate) fn lookup<'a>(
    idx: &HashMap<&str, usize>,
    row: &'a [String],
    column: &str,
) -> Option<&'a str> {
    idx.get(column)
        .and_then(|&i| row.get(i))
        .map(String::as_str)
}

fn dup_report_row(
    b: &mut Bundle<'_>,
    exp: &ExpRow,
    file: Option<(&[String], &HashMap<&str, usize>)>,
) {
    dup_report_row_with(b, exp, &|column| {
        file.and_then(|(row, idx)| lookup(idx, row, column))
            .map(str::to_string)
    });
}

/// 리포트에 같은 열쇠의 줄이 둘인 줄. `got`은 칸 이름으로 파일 값을 찾는다.
pub(crate) fn dup_report_row_with(
    b: &mut Bundle<'_>,
    exp: &ExpRow,
    got: &dyn Fn(&str) -> Option<String>,
) {
    let n = exp.cells.len() as u64;
    b.expected += n;
    b.bad_line(n, || {
        format!("{}: 리포트에 같은 줄이 둘", clip_text(&exp.key))
    });
    for c in &exp.cells {
        let file = got(c.column);
        b.push_check(
            &exp.key,
            c.column,
            file.as_deref(),
            c.want.as_deref(),
            false,
        );
    }
}

/// 파일의 한 줄을 그 줄이 기다리던 칸들과 맞댄다. `width`는 머리글의 칸 수.
fn compare_row(
    b: &mut Bundle<'_>,
    exp: &ExpRow,
    row: &[String],
    idx: &HashMap<&str, usize>,
    width: usize,
) {
    if exp.dup {
        dup_report_row(b, exp, Some((row, idx)));
        return;
    }
    for c in &exp.cells {
        b.cell(
            &exp.key,
            c.column,
            lookup(idx, row, c.column),
            c.want.as_deref(),
        );
    }
    if row.len() > width {
        b.extra(&exp.key, || format!("{}: 남는 칸", clip_text(&exp.key)));
    }
}

/// 열쇠가 있는 표의 본문 줄들을 맞댄다. 기다린 줄마다 파일에서 만났는지를 돌려준다.
fn run_table(
    b: &mut Bundle<'_>,
    width: usize,
    idx: &HashMap<&str, usize>,
    key_column: &str,
    body: &[Vec<String>],
    expected: &[ExpRow],
) -> Vec<bool> {
    let mut by_key: HashMap<&str, usize> = HashMap::new();
    for (i, e) in expected.iter().enumerate() {
        by_key.insert(e.key.as_str(), i);
    }
    let mut seen = vec![false; expected.len()];
    let key_idx = idx.get(key_column).copied();
    for row in body {
        let key = key_idx.and_then(|k| row.get(k)).map(String::as_str);
        let found = key.and_then(|k| by_key.get(k).copied());
        match (key, found) {
            (Some(k), Some(i)) => match (seen.get_mut(i), expected.get(i)) {
                (Some(s), Some(exp)) if !*s => {
                    *s = true;
                    compare_row(b, exp, row, idx, width);
                }
                _ => b.extra(k, || format!("{}: 같은 줄이 둘", clip_text(k))),
            },
            _ => {
                let first = row.first().map_or("", String::as_str);
                b.extra(first, || format!("{}: 리포트에 없는 줄", clip_text(first)));
            }
        }
    }
    seen
}

/// 파일에서 만나지 못한 줄들을 리포트의 순서대로 센다.
pub(crate) fn report_missing(b: &mut Bundle<'_>, expected: &[ExpRow], seen: &[bool]) {
    for (exp, &s) in expected.iter().zip(seen) {
        if s {
            continue;
        }
        if exp.dup {
            dup_report_row(b, exp, None);
        } else {
            b.missing_rows(
                || format!("{}: 파일에 없는 줄", clip_text(&exp.key)),
                std::slice::from_ref(exp),
            );
        }
    }
}

fn unknown_line(b: &mut Bundle<'_>, row: &[String]) {
    let first = row.first().map_or("", String::as_str);
    b.extra(first, || format!("모르는 줄: {}", clip_text(first)));
}

/// 준비 스텝 블록 하나를 맞댄다. `rows[0]`이 요약, 나머지가 스텝 줄이다.
/// 블록 안의 모르는 줄(값 줄과 일곱 칸 머리 사이, 머리가 없을 때 남은 줄)은 돌려준다 —
/// 「스텝 표와 전체 줄」 묶음이 센다.
fn compare_setup<'a>(
    b: &mut Bundle<'_>,
    block: Option<&'a [Vec<String>]>,
    rows: &[ExpRow],
) -> Vec<&'a [String]> {
    let Some(block) = block else {
        b.missing_rows(|| "준비 스텝 블록: 파일에 없는 줄".to_string(), rows);
        return Vec::new();
    };
    let (summary, steps) = rows.split_at(rows.len().min(1));
    let head = block.first().map_or(&[][..], Vec::as_slice);
    let idx = analyze_header(b, head, &SETUP_SUMMARY_COLUMNS, &[]);
    let header_at = block
        .iter()
        .enumerate()
        .skip(1)
        .find(|(_, r)| r.first().map(String::as_str) == Some("setup_step_id"))
        .map(|(i, _)| i);
    let value = block.get(1).filter(|_| header_at != Some(1));
    match (value, summary.first()) {
        (Some(value), Some(exp)) => compare_row(b, exp, value, &idx, head.len()),
        (None, _) => b.missing_rows(|| format!("{SUMMARY_ROW}: 파일에 없는 줄"), summary),
        (Some(_), None) => {}
    }
    let start = if value.is_some() { 2 } else { 1 };
    let end = header_at.unwrap_or(block.len());
    let unknown: Vec<&[String]> = block
        .get(start..end)
        .unwrap_or(&[])
        .iter()
        .map(Vec::as_slice)
        .collect();
    match header_at {
        Some(p) => {
            let header = block.get(p).map_or(&[][..], Vec::as_slice);
            let body = block.get(p + 1..).unwrap_or(&[]);
            let idx = analyze_header(b, header, &SETUP_STEP_COLUMNS, &[]);
            let seen = run_table(b, header.len(), &idx, "setup_step_id", body, steps);
            report_missing(b, steps, &seen);
        }
        None => report_missing(b, steps, &vec![false; steps.len()]),
    }
    unknown
}

pub(crate) fn compare_latency(b: &mut Bundle<'_>, row: Option<&[String]>, want: Option<&str>) {
    let Some(row) = row else {
        let exp = ExpRow {
            key: LATENCY_ROW.to_string(),
            cells: vec![exp_cell(LATENCY_COLUMN, want.map(str::to_string))],
            dup: false,
        };
        b.missing_rows(
            || format!("{LATENCY_ROW}: 파일에 없는 줄"),
            std::slice::from_ref(&exp),
        );
        return;
    };
    b.cell(
        LATENCY_ROW,
        LATENCY_COLUMN,
        row.get(1).map(String::as_str),
        want,
    );
    if row.len() > 2 {
        b.extra(LATENCY_ROW, || format!("{LATENCY_ROW}: 남는 칸"));
    }
}

/// 리포트가 기다리는 (방식, 수) 글자. `connections`가 없거나 null이면 None. 안쪽 None = 리포트에서
/// 읽지 못함. 새 연결 수의 null(모름)은 빈 글자다.
pub(crate) fn connection_want(report: &Value) -> Option<[Option<String>; 2]> {
    let c = report.get("connections").filter(|v| !v.is_null())?;
    let mode = c.get("mode").and_then(Value::as_str).map(str::to_string);
    let opened = match c.get("opened") {
        Some(Value::Null) => Some(String::new()),
        v => v.and_then(Value::as_u64).map(|n| n.to_string()),
    };
    Some([mode, opened])
}

/// 연결 방식 블록의 첫 줄인가(첫 칸이 `connection_mode`).
pub(crate) fn is_connection_block(blk: &[Vec<String>]) -> bool {
    blk.first().and_then(|r| r.first()).map(String::as_str) == Some(CONNECTION_ROWS[0])
}

/// 연결 방식 블록의 두 줄을 이름으로 찾아 맞댄다. 쓰지 않은 줄과 셋째 칸부터는 남는 것이다.
pub(crate) fn compare_connection(
    b: &mut Bundle<'_>,
    blk: Option<&[Vec<String>]>,
    want: &[Option<String>; 2],
) {
    let rows = blk.unwrap_or(&[]);
    let mut used = vec![false; rows.len()];
    for (name, want) in CONNECTION_ROWS.into_iter().zip(want) {
        let at = rows
            .iter()
            .position(|r| r.first().map(String::as_str) == Some(name));
        if let Some(seen) = at.and_then(|i| used.get_mut(i)) {
            *seen = true;
        }
        let Some(row) = at.and_then(|i| rows.get(i)) else {
            let exp = ExpRow {
                key: name.to_string(),
                cells: vec![exp_cell(LATENCY_COLUMN, want.clone())],
                dup: false,
            };
            b.missing_rows(
                || format!("{name}: 파일에 없는 줄"),
                std::slice::from_ref(&exp),
            );
            continue;
        };
        b.cell(
            name,
            LATENCY_COLUMN,
            row.get(1).map(String::as_str),
            want.as_deref(),
        );
        if row.len() > 2 {
            b.extra(name, || format!("{name}: 남는 칸"));
        }
    }
    for (row, _) in rows.iter().zip(&used).filter(|(_, used)| !**used) {
        let got = row.first().map_or("", String::as_str);
        b.extra(CONNECTION_ROWS[0], || {
            if CONNECTION_ROWS.contains(&got) {
                format!("{BUNDLE_CONNECTION}: 남는 줄 {got}")
            } else {
                format!("{BUNDLE_CONNECTION}: 모르는 줄 {}", clip_text(got))
            }
        });
    }
}

/// `*` 줄의 `max_ms`·`capped` 칸.
fn star_cells<'a>(
    idx: &HashMap<&str, usize>,
    body: &'a [Vec<String>],
) -> (Option<&'a str>, Option<&'a str>) {
    let Some(&k) = idx.get("step_id") else {
        return (None, None);
    };
    let row = body
        .iter()
        .find(|r| r.get(k).map(String::as_str) == Some(STAR));
    match row {
        Some(r) => (lookup(idx, r, "max_ms"), lookup(idx, r, "capped")),
        None => (None, None),
    }
}

/// 내보낸 CSV(줄·칸으로 읽은 것)를 리포트와 묶음마다 맞댄다.
pub fn compare_csv(
    rows: &[Vec<String>],
    report: &Value,
    basis: &'static str,
    over60: bool,
    keep_checks: bool,
) -> Compared {
    let blocks: Vec<&[Vec<String>]> = rows
        .split(|r| r.is_empty())
        .filter(|b| !b.is_empty())
        .collect();
    let (head, body): (&[String], &[Vec<String>]) = blocks
        .first()
        .and_then(|b| b.split_first())
        .map_or((&[], &[]), |(h, rest)| (h.as_slice(), rest));

    let steps_over = too_many_steps(report.get("steps"));
    let setup_over = too_many_steps(report.get("setup").and_then(|s| s.get("steps")));
    let steps_exp = if steps_over {
        None
    } else {
        expected_steps(report)
    };
    let setup_exp = if setup_over {
        None
    } else {
        expected_setup(report)
    };
    let setup_wanted = setup_exp.is_some() || setup_over;
    let latency_want = report
        .get("latency_basis")
        .filter(|v| !v.is_null())
        .map(|l| l.get("selected").and_then(Value::as_str));

    let kinds_wanted = crate::exports_kinds::kinds_wanted(report);
    let fields_wanted = crate::exports_kinds::fields_wanted(report);
    let mut fields_seen = false;
    let mut kinds_block: Option<&[Vec<String>]> = None;
    let mut setup_block: Option<(usize, &[Vec<String>])> = None;
    let mut latency_row: Option<&[String]> = None;
    let connection = connection_want(report);
    let mut connection_block: Option<&[Vec<String>]> = None;
    // 파일의 블록 순서(`n`)와 함께 모르는 줄들을 모은다.
    let mut unknown: Vec<(usize, &[String])> = Vec::new();
    for (n, blk) in blocks.iter().copied().enumerate().skip(1) {
        let first = blk.first().and_then(|r| r.first()).map(String::as_str);
        let kinds_head = blk.first().is_some_and(|h| {
            h.first().map(String::as_str) == Some("step_id")
                && h.get(1).map(String::as_str) == Some("failure_kind")
        });
        let fields_head = blk.first().is_some_and(|h| {
            h.first().map(String::as_str) == Some("step_id")
                && h.get(1).map(String::as_str) == Some("kind")
        });
        if first == Some("setup_ok") && setup_wanted && setup_block.is_none() {
            setup_block = Some((n, blk));
        } else if fields_head && fields_wanted && !fields_seen {
            // 실패 응답 코드 묶음(body-check B3): 알려진 묶음으로 건너뛴다 — 내용은 맞대지 않는다.
            fields_seen = true;
        } else if kinds_head && kinds_wanted && kinds_block.is_none() {
            kinds_block = Some(blk);
        } else if blk.len() == 1
            && first == Some("latency_basis")
            && latency_want.is_some()
            && latency_row.is_none()
        {
            latency_row = blk.first().map(Vec::as_slice);
        } else if connection.is_some() && connection_block.is_none() && is_connection_block(blk) {
            connection_block = Some(blk);
        } else {
            unknown.extend(blk.iter().map(|r| (n, r.as_slice())));
        }
    }

    let budget = Budget::new();
    let mut items = Vec::new();
    let mut checks = Vec::new();
    let mut take = |(item, c): (Item, Vec<CellCheck>)| {
        items.push(item);
        checks.extend(c);
    };

    let setup_bundle = setup_exp.as_ref().map(|rows| {
        let mut b = Bundle::new("csv", BUNDLE_SETUP, basis, keep_checks, &budget);
        let lines = compare_setup(&mut b, setup_block.map(|(_, blk)| blk), rows);
        let at = setup_block.map_or(0, |(n, _)| n);
        unknown.extend(lines.into_iter().map(|r| (at, r)));
        b
    });
    unknown.sort_by_key(|(n, _)| *n);

    let steps_idx = match &steps_exp {
        Some(exp) => {
            let mut b = Bundle::new("csv", BUNDLE_STEPS, basis, keep_checks, &budget);
            let idx = analyze_header(&mut b, head, &STEP_COLUMNS, &[]);
            let seen = run_table(&mut b, head.len(), &idx, "step_id", body, exp);
            for (_, row) in &unknown {
                unknown_line(&mut b, row);
            }
            report_missing(&mut b, exp, &seen);
            take(b.finish());
            idx
        }
        None => {
            let reason = if steps_over {
                REPORT_STEPS_TOO_MANY
            } else {
                "리포트에 summary·steps가 없음"
            };
            take((no_rows_item("CSV", basis, BUNDLE_STEPS, reason), Vec::new()));
            header_index(head)
        }
    };
    if let Some(bundle) =
        crate::exports_kinds::csv_kinds_bundle(kinds_block, report, basis, keep_checks, &budget)
    {
        take(bundle);
    }
    if fields_wanted && !fields_seen {
        // 리포트에 키가 있는데 파일에 묶음이 없다 — XLSX의 시트 「있음」 칸과 같은 뜻의 불일치.
        take((
            no_rows_item(
                "CSV",
                basis,
                crate::exports_kinds::BUNDLE_FAILURE_FIELDS,
                "파일에 묶음이 없음",
            ),
            Vec::new(),
        ));
    }
    if setup_over {
        take((
            no_rows_item("CSV", basis, BUNDLE_SETUP, REPORT_STEPS_TOO_MANY),
            Vec::new(),
        ));
    } else if let Some(b) = setup_bundle {
        take(b.finish());
    }
    if let Some(want) = latency_want {
        let mut b = Bundle::new("csv", BUNDLE_LATENCY_BASIS, basis, keep_checks, &budget);
        compare_latency(&mut b, latency_row, want);
        take(b.finish());
    }
    if let Some(want) = &connection {
        let mut b = Bundle::new("csv", BUNDLE_CONNECTION, basis, keep_checks, &budget);
        compare_connection(&mut b, connection_block, want);
        take(b.finish());
    }
    if over60 {
        let (max, capped) = star_cells(&steps_idx, body);
        for item in over60_items(basis, max, capped) {
            take((item, Vec::new()));
        }
    }
    Compared {
        items,
        checks,
        dropped: budget.dropped(),
    }
}

const OVER60_MAX_TEXT: &str = "60000.000";

fn over60_items(basis: &str, max: Option<&str>, capped: Option<&str>) -> [Item; 2] {
    let value = max
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|v| v.is_finite())
        .unwrap_or(f64::NAN);
    let mut max_item = export_item(
        file_label(basis, "CSV", "전체 줄의 최대"),
        Unit::Millis,
        60000.0,
        value,
        if max == Some(OVER60_MAX_TEXT) {
            Verdict::Match
        } else {
            Verdict::Mismatch
        },
        None,
    );
    max_item.lower = Some(0.0);
    max_item.upper = Some(0.0);
    // 판정은 글자로 하므로 값이 같아 보여도(`60000.0`) 글자가 다르면 그 글자를 보인다.
    if let Some(s) = max.filter(|s| *s != OVER60_MAX_TEXT) {
        max_item.details = vec![format!("파일 {}, 기대 {OVER60_MAX_TEXT}", clip_text(s))];
    }
    let flag = match capped {
        Some("true") => 1.0,
        Some("false") => 0.0,
        _ => f64::NAN,
    };
    let mut cap_item = export_item(
        file_label(basis, "CSV", "전체 줄의 잘림 표시"),
        Unit::Count,
        1.0,
        flag,
        if flag == 1.0 {
            Verdict::Match
        } else {
            Verdict::Mismatch
        },
        None,
    );
    cap_item.lower = Some(0.0);
    cap_item.upper = Some(0.0);
    [max_item, cap_item]
}

pub const REASON_CSV_UNREADABLE: &str = "CSV를 읽지 못함";
pub const REASON_CSV_TOO_MANY_ROWS: &str = "CSV 줄이 너무 많음";
pub const REASON_CSV_TOO_MANY_CELLS: &str = "CSV 칸이 너무 많음";

pub const REASON_XLSX_UNREADABLE: &str = "XLSX를 열지 못함";
pub const REASON_XLSX_TOO_BIG: &str = "풀린 크기가 상한을 넘음";
pub const REASON_XLSX_TOO_MANY_CELLS: &str = "XLSX 칸이 너무 많음";
pub const REASON_XLSX_TOO_MUCH_TEXT: &str = "XLSX 글자가 너무 많음";

/// XLSX 읽기 실패를 보고서에 적을 사유 글로.
pub(crate) fn xlsx_reason(e: XlsxError) -> &'static str {
    match e {
        XlsxError::Unreadable => REASON_XLSX_UNREADABLE,
        XlsxError::TooBig => REASON_XLSX_TOO_BIG,
        XlsxError::TooManyCells => REASON_XLSX_TOO_MANY_CELLS,
        XlsxError::TooMuchText => REASON_XLSX_TOO_MUCH_TEXT,
    }
}

/// `c`의 줄과 맞댄 칸을 `out`에 잇는다. 맞댄 칸은 모두 합쳐 `MAX_CASE_CHECKS`개까지, 넘친 수는 `dropped`에.
pub(crate) fn absorb(out: &mut Compared, c: Compared) {
    let room = MAX_CASE_CHECKS.saturating_sub(out.checks.len());
    let kept = c.checks.len().min(room);
    out.dropped += c.dropped + (c.checks.len() - kept) as u64;
    out.items.extend(c.items);
    out.checks.extend(c.checks.into_iter().take(kept));
}

/// 받은 내보내기 파일(CSV·진단 CSV·XLSX)과 그 기준의 리포트. `Err`는 보고서에 적을 사유 글.
/// `other`는 반대 기준의 리포트(유지 구간 시험만).
pub struct ExportFile {
    pub basis: &'static str,
    pub csv: Result<Vec<u8>, String>,
    pub insights_csv: Result<Vec<u8>, String>,
    pub xlsx: Result<Vec<u8>, String>,
    pub report: Arc<Value>,
    pub other: Option<Arc<Value>>,
}

pub(crate) fn read_csv_rows(bytes: &[u8]) -> Result<Vec<Vec<String>>, &'static str> {
    parse_csv(bytes).map_err(|e| match e {
        ReadError::TooManyRows => REASON_CSV_TOO_MANY_ROWS,
        ReadError::TooManyCells => REASON_CSV_TOO_MANY_CELLS,
        ReadError::NotUtf8 | ReadError::UnclosedQuote => REASON_CSV_UNREADABLE,
    })
}

fn csv_compared(f: &ExportFile, over60: bool, keep_checks: bool) -> Result<Compared, String> {
    let bytes = f.csv.as_ref().map_err(String::clone)?;
    let rows = read_csv_rows(bytes).map_err(str::to_string)?;
    Ok(compare_csv(&rows, &f.report, f.basis, over60, keep_checks))
}

fn insights_compared(
    f: &ExportFile,
    frame: Option<&SecondFrame>,
    keep_checks: bool,
) -> Result<Compared, String> {
    let bytes = f.insights_csv.as_ref().map_err(String::clone)?;
    let rows = read_csv_rows(bytes).map_err(str::to_string)?;
    Ok(compare_insights_csv(
        &rows,
        &f.report,
        f.basis,
        frame,
        keep_checks,
    ))
}

fn xlsx_compared(
    f: &ExportFile,
    frame: Option<&SecondFrame>,
    over60: bool,
    keep_checks: bool,
) -> Result<Compared, String> {
    let bytes = f.xlsx.as_ref().map_err(String::clone)?;
    let book = read_xlsx(bytes).map_err(|e| xlsx_reason(e).to_string())?;
    Ok(compare_xlsx(
        &book,
        &f.report,
        f.other.as_deref(),
        frame,
        f.basis,
        over60,
        keep_checks,
    ))
}

/// 파일마다 CSV 줄, 진단 CSV 줄, 이어서 XLSX 줄을 기준 순서대로 잇는다. 읽지 못한 파일은 「파일을 읽지 못함」 한 줄.
/// 남기는 맞댄 칸은 시험 하나에 `MAX_CASE_CHECKS`개까지다.
pub fn export_items(
    files: &[ExportFile],
    frame: Option<&SecondFrame>,
    over60: bool,
    keep_checks: bool,
) -> Compared {
    let mut out = Compared {
        items: Vec::new(),
        checks: Vec::new(),
        dropped: 0,
    };
    for f in files {
        match csv_compared(f, over60, keep_checks) {
            Ok(c) => absorb(&mut out, c),
            Err(reason) => out.items.push(unreadable_item("CSV", f.basis, &reason)),
        }
        match insights_compared(f, frame, keep_checks) {
            Ok(c) => absorb(&mut out, c),
            Err(reason) => out
                .items
                .push(unreadable_item("진단 CSV", f.basis, &reason)),
        }
        match xlsx_compared(f, frame, over60, keep_checks) {
            Ok(c) => absorb(&mut out, c),
            Err(reason) => out.items.push(unreadable_item("XLSX", f.basis, &reason)),
        }
    }
    if out.dropped > 0 {
        out.checks.push(CellCheck::new(
            "",
            "",
            "",
            REST_ROW,
            "",
            &out.dropped.to_string(),
            "",
            false,
        ));
    }
    out
}

const FORMULA_START: [char; 8] = ['=', '+', '-', '@', '＝', '＋', '－', '＠'];

fn csv_field(s: &str) -> String {
    let guarded = if s.trim_start().starts_with(FORMULA_START) {
        format!("'{s}")
    } else {
        s.to_string()
    };
    if guarded.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", guarded.replace('"', "\"\""))
    } else {
        guarded
    }
}

/// 맞댄 칸을 CSV 글로. 대상이 준 글자가 스프레드시트에서 수식으로 읽히지 않게 앞에 `'`를 붙인다.
pub fn exports_csv(checks: &[CellCheck]) -> String {
    let mut out = String::from("file,basis,bundle,row,column,file_value,report_value,same\n");
    for c in checks {
        let fields = [
            c.file,
            c.basis,
            c.bundle,
            &c.row,
            &c.column,
            &c.got,
            &c.want,
            if c.same { "true" } else { "false" },
        ];
        let line: Vec<String> = fields.iter().map(|f| csv_field(f)).collect();
        out.push_str(&line.join(","));
        out.push('\n');
    }
    out
}
