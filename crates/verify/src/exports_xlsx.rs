//! 내보낸 XLSX(칸으로 읽은 것)를 리포트 JSON과 맞댄다. 허용 폭이 없고 숫자는 비트까지 같아야 한다.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde_json::Value;

use crate::compare::{Item, STRAY_SECS, SecondFrame, Unit, Verdict};
use crate::exports::{
    Budget, Bundle, CellCheck, Compared, ExpCell, ExpRow, MAX_REPORT_STEPS, REPORT_STEPS_TOO_MANY,
    STAR, STAT_COLUMNS, STEP_COLUMNS, capped_flag, clip_text, dup_report_row_with, exp_cell,
    export_item, file_label, no_rows_item, push_exp_row, push_exp_row_id, report_missing,
    too_many_steps,
};
use crate::exports_compare::masked;
use crate::exports_insights::insights_sheet_bundle;
use crate::exports_kinds::{kinds_wanted, xlsx_kinds_bundle};
use crate::xlsx_read::{XBook, XCell, XSheet};

pub const BUNDLE_SHEETS: &str = "시트 구성";
pub const BUNDLE_X_SUMMARY: &str = "요약 시트";
pub const BUNDLE_X_STEPS: &str = "스텝 시트";
pub const BUNDLE_X_SETUP: &str = "준비 스텝 시트";
pub const BUNDLE_X_WINDOWS: &str = "초별 값 시트";
pub const BUNDLE_X_STATUS: &str = "상태 코드 시트";
pub const BUNDLE_X_BRANCHES: &str = "분기 시트";
pub const BUNDLE_X_OTHER: &str = "다른 기준 시트";

pub const KNOWN_SHEETS: [&str; 11] = [
    "Summary",
    "Steps",
    "FailureKinds",
    "FailureFields",
    "Setup",
    "Windows",
    "Status",
    "Branches",
    "Insights",
    "Stairs",
    "Other basis",
];

/// 리포트의 `windows` 길이 상한.
pub const MAX_REPORT_WINDOWS: usize = 100_000;

pub(crate) const BLANK: &str = "빈 칸";
const VALUE_COLUMN: &str = "값";
const MAX_EXACT: u64 = 1 << 53;
const MASKED_WINDOW: [&str; 2] = ["basis_window_start_ms", "basis_window_end_ms"];
const WINDOW_NEAR_MS: i128 = 60_000;

/// 칸을 글자로: 빈 칸·숫자·`true`/`false`·따옴표 글자.
pub fn cell_text(c: Option<&XCell>) -> String {
    match c {
        None => BLANK.to_string(),
        Some(XCell::Num(v)) => format!("{v}"),
        Some(XCell::Bool(b)) => b.to_string(),
        Some(XCell::Text(s)) => format!("\"{s}\""),
        Some(XCell::Other) => "읽지 못한 칸".to_string(),
    }
}

/// `sample.default`가 기다리는 글자(`cell_text` 꼴). `sample`이 없으면 `"all"`.
pub(crate) fn sample_default_text(report: &Value) -> Option<String> {
    match report.get("sample") {
        None => Some("\"all\"".to_string()),
        Some(s) => str_text(s.get("default")),
    }
}

pub(crate) fn float_text(v: f64) -> String {
    format!("{v}")
}

pub(crate) fn uint_text(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_u64)
        .filter(|&n| n <= MAX_EXACT)
        .map(|n| float_text(n as f64))
}

pub(crate) fn int_text(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_i64)
        .filter(|n| n.unsigned_abs() <= MAX_EXACT)
        .map(|n| float_text(n as f64))
}

fn rate_text(v: Option<&Value>) -> Option<String> {
    let v = v?;
    if v.is_f64() {
        v.as_f64().filter(|f| f.is_finite()).map(float_text)
    } else {
        uint_text(Some(v)).or_else(|| int_text(Some(v)))
    }
}

fn millis_text(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_u64)
        .filter(|&n| n <= MAX_EXACT)
        .map(|u| float_text(u as f64 / 1000.0))
}

pub(crate) fn str_text(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str).map(|s| format!("\"{s}\""))
}

fn blank() -> Option<String> {
    Some(BLANK.to_string())
}

/// 시트의 한 줄: 칸이 하나라도 있는 줄 번호와 그 칸들.
pub(crate) struct Row<'a> {
    pub(crate) n: u32,
    pub(crate) cells: BTreeMap<u32, &'a XCell>,
}

impl<'a> Row<'a> {
    pub(crate) fn get(&self, col: u32) -> Option<&'a XCell> {
        self.cells.get(&col).copied()
    }

    /// 열 `col` 이상에 칸이 있는가.
    pub(crate) fn has_from(&self, col: u32) -> bool {
        self.cells.range(col..).next().is_some()
    }

    fn text_at(&self, col: u32) -> Option<&'a str> {
        match self.get(col) {
            Some(XCell::Text(s)) => Some(s),
            _ => None,
        }
    }
}

/// 본문 줄에서 머리 줄의 같은 열에 글자 머리글이 없는 칸마다 「남는 칸」 하나.
pub(crate) fn headless_cells(
    b: &mut Bundle<'_>,
    row: &Row<'_>,
    header: Option<&Row<'_>>,
    name: &str,
) {
    for &col in row.cells.keys() {
        if !matches!(header.and_then(|h| h.get(col)), Some(XCell::Text(_))) {
            b.extra(name, || format!("{}: 남는 칸", clip_text(name)));
        }
    }
}

pub(crate) fn sheet_rows(sheet: &XSheet) -> Vec<Row<'_>> {
    let mut rows: Vec<Row<'_>> = Vec::new();
    for (&(r, c), cell) in &sheet.cells {
        match rows.last_mut() {
            Some(row) if row.n == r => {
                row.cells.insert(c, cell);
            }
            _ => rows.push(Row {
                n: r,
                cells: BTreeMap::from([(c, cell)]),
            }),
        }
    }
    rows
}

/// 파일에 시트가 통째로 없을 때: 기다린 칸이 모두 어긋난다.
pub(crate) fn sheet_missing(b: &mut Bundle<'_>, sheet: &str, expected: &[ExpRow]) {
    b.missing_rows(|| format!("{sheet} 시트: 파일에 없음"), expected);
}

/// 자리가 범위 밖이거나 겹쳐 담지 못한 칸.
pub(crate) fn add_stray(b: &mut Bundle<'_>, sheet: &XSheet) {
    if sheet.stray > 0 {
        b.bad_line(sheet.stray, || {
            format!("자리가 범위 밖이거나 겹친 칸 {}개", sheet.stray)
        });
    }
}

/// 파일의 한 줄이 리포트 줄과 맞댈 열쇠를 가졌는가. `id`가 None이면 열쇠가 되지 못한 줄이다.
struct Located {
    id: Option<String>,
    name: String,
}

/// 파일의 줄에서 열쇠와 줄의 이름을 꺼내는 법.
pub(crate) enum KeyRule<'s> {
    /// 한 칸이 `Text`.
    Text(&'s str),
    /// `ts_second` 칸이 정수 `Num`이고 `step_id` 칸이 `Text`. 초는 번호로만 적는다.
    Second(Option<&'s SecondFrame>),
    /// 두 칸이 모두 `Text`. 셋째는 열쇠가 되지 못한 줄의 이름.
    Pair(&'s str, &'s str, &'s str),
}

const UNREAD_SECOND: &str = "초를 읽지 못한 줄";
const UNREAD_BRANCH: &str = "분기를 읽지 못한 줄";
const UNREAD_STEP: &str = "읽지 못한 스텝";

fn exact_i64(v: Option<&Value>) -> Option<i64> {
    v.and_then(Value::as_i64)
        .filter(|n| n.unsigned_abs() <= MAX_EXACT)
}

fn second_of(cell: &XCell) -> Option<i64> {
    match cell {
        XCell::Num(v) if v.fract() == 0.0 && v.abs() <= MAX_EXACT as f64 => Some(*v as i64),
        _ => None,
    }
}

fn second_id(ts: i64, step: &str) -> String {
    format!("{ts}|{step}")
}

fn second_name(ts: i64, step: &str, frame: Option<&SecondFrame>) -> String {
    match frame.filter(|f| f.span.contains(&ts)) {
        Some(f) => format!("{}초 · {step}", ts.saturating_sub(f.base)),
        None => format!("범위 밖의 초 · {step}"),
    }
}

pub(crate) fn pair_id(first: &str, second: &str) -> String {
    format!("{}:{first}{second}", first.len())
}

impl KeyRule<'_> {
    fn locate(&self, row: &Row<'_>, idx: &HashMap<&str, u32>) -> Located {
        let text_in = |name: &str| idx.get(name).and_then(|&c| row.text_at(c));
        match self {
            KeyRule::Text(key) => {
                let col = idx.get(key).copied();
                match col.and_then(|c| row.text_at(c)) {
                    Some(s) => Located {
                        id: Some(s.to_string()),
                        name: s.to_string(),
                    },
                    None => Located {
                        id: None,
                        name: cell_text(col.map_or_else(|| row.get(0), |c| row.get(c))),
                    },
                }
            }
            KeyRule::Second(frame) => {
                let second = idx
                    .get("ts_second")
                    .and_then(|&c| row.get(c))
                    .and_then(second_of);
                match (second, text_in("step_id")) {
                    (Some(ts), Some(step)) => Located {
                        id: Some(second_id(ts, step)),
                        name: second_name(ts, step, *frame),
                    },
                    _ => Located {
                        id: None,
                        name: UNREAD_SECOND.to_string(),
                    },
                }
            }
            KeyRule::Pair(first, second, unread) => match (text_in(first), text_in(second)) {
                (Some(a), Some(b)) => Located {
                    id: Some(pair_id(a, b)),
                    name: format!("{a} · {b}"),
                },
                _ => Located {
                    id: None,
                    name: unread.to_string(),
                },
            },
        }
    }
}

type FileText = fn(&str, Option<&XCell>, Option<&str>) -> String;

fn plain_text(_column: &str, cell: Option<&XCell>, _want: Option<&str>) -> String {
    cell_text(cell)
}

/// 표를 맞대는 법. `ids`가 비면 기다리는 줄의 이름이 곧 열쇠다.
pub(crate) struct TableSpec<'s> {
    known: &'s [&'s str],
    rule: KeyRule<'s>,
    ids: Vec<String>,
    file_text: FileText,
    /// 글자가 아닌 머리글 칸의 값을 적지 않는다.
    hide_non_text_header: bool,
}

const NON_TEXT_HEADER: &str = "글자가 아닌 머리글";

impl<'s> TableSpec<'s> {
    pub(crate) fn new(known: &'s [&'s str], rule: KeyRule<'s>, table: &ExpTable) -> Self {
        TableSpec {
            known,
            rule,
            ids: table.ids(),
            file_text: plain_text,
            hide_non_text_header: false,
        }
    }
}

/// 열쇠(`id`)가 겹치면 첫 줄만 두는, 기다리는 줄들.
#[derive(Default)]
pub(crate) struct ExpTable {
    pub(crate) rows: Vec<ExpRow>,
    index: HashMap<String, usize>,
}

impl ExpTable {
    pub(crate) fn push(&mut self, id: String, key: String, cells: Vec<ExpCell>) {
        push_exp_row_id(&mut self.rows, &mut self.index, id, key, cells);
    }

    fn ids(&self) -> Vec<String> {
        let mut ids = vec![String::new(); self.rows.len()];
        for (id, &i) in &self.index {
            if let Some(slot) = ids.get_mut(i) {
                slot.clone_from(id);
            }
        }
        ids
    }
}

/// 머리 줄이 있는 표의 본문 줄들을 맞댄다. `known`은 리포트가 아는 머리글, `key_column`은 열쇠 칸의 이름.
pub(crate) fn compare_table(
    b: &mut Bundle<'_>,
    header: Option<&Row<'_>>,
    body: &[Row<'_>],
    known: &[&str],
    key_column: &str,
    expected: &[ExpRow],
) {
    let spec = TableSpec {
        known,
        rule: KeyRule::Text(key_column),
        ids: Vec::new(),
        file_text: plain_text,
        hide_non_text_header: false,
    };
    compare_table_with(b, header, body, expected, &spec);
}

/// 표 시트의 머리글 줄에서 이름 → 칸 자리를 만든다. 같은 이름이 또 나오거나, 기다리는 이름(`known`)이 아니거나,
/// 글자가 아닌 머리글 칸은 하나씩 「남는 칸」으로 센다. `hide_non_text`면 글자가 아닌 칸의 값을 적지 않는다.
/// 보이는 이름은 `ids`의 run id를 가린다(한 run만 다루면 빈 목록).
pub(crate) fn xlsx_header_index<'a>(
    b: &mut Bundle<'_>,
    header: Option<&Row<'a>>,
    known: &[&str],
    hide_non_text: bool,
    ids: &[String],
) -> HashMap<&'a str, u32> {
    let mut idx: HashMap<&str, u32> = HashMap::new();
    for (&col, cell) in header.map_or(&BTreeMap::new(), |h| &h.cells) {
        match cell {
            XCell::Text(name) if idx.contains_key(name.as_str()) => {
                let shown = masked(name, ids);
                b.extra(&shown, || {
                    format!("머리글 {}: 같은 칸이 둘", clip_text(&shown))
                });
            }
            XCell::Text(name) => {
                idx.insert(name, col);
                if !known.contains(&name.as_str()) {
                    let shown = masked(name, ids);
                    b.extra(&shown, || {
                        format!("머리글 {}: 리포트에 없는 칸", clip_text(&shown))
                    });
                }
            }
            other => {
                let text = if hide_non_text {
                    NON_TEXT_HEADER.to_string()
                } else {
                    cell_text(Some(other))
                };
                b.extra(&text, || {
                    format!("머리글 {}: 리포트에 없는 칸", clip_text(&text))
                });
            }
        }
    }
    idx
}

/// 파일의 표를 기다리는 줄들과 맞댄다. 기다리는 줄 하나하나가 파일에서 만났는지 센다.
pub(crate) fn compare_table_with(
    b: &mut Bundle<'_>,
    header: Option<&Row<'_>>,
    body: &[Row<'_>],
    expected: &[ExpRow],
    spec: &TableSpec<'_>,
) {
    let idx = xlsx_header_index(b, header, spec.known, spec.hide_non_text_header, &[]);
    let by_id: HashMap<&str, usize> = expected
        .iter()
        .enumerate()
        .map(|(i, e)| (spec.ids.get(i).unwrap_or(&e.key).as_str(), i))
        .collect();
    let mut seen = vec![false; expected.len()];
    let file_cell = |row: &Row<'_>, column: &str, want: Option<&str>| -> Option<String> {
        idx.get(column)
            .map(|&c| (spec.file_text)(column, row.get(c), want))
    };
    for row in body {
        let located = spec.rule.locate(row, &idx);
        let found = located.id.as_deref().and_then(|id| by_id.get(id).copied());
        let Some(i) = found else {
            let name = &located.name;
            b.extra(name, || format!("{}: 리포트에 없는 줄", clip_text(name)));
            continue;
        };
        let (Some(exp), Some(done)) = (expected.get(i), seen.get_mut(i)) else {
            continue;
        };
        if *done {
            let name = &located.name;
            b.extra(name, || format!("{}: 같은 줄이 둘", clip_text(name)));
            continue;
        }
        *done = true;
        if exp.dup {
            dup_report_row_with(b, exp, &|column| {
                let want = exp
                    .cells
                    .iter()
                    .find(|c| c.column == column)
                    .and_then(|c| c.want.as_deref());
                file_cell(row, column, want)
            });
            continue;
        }
        for c in &exp.cells {
            let got = file_cell(row, c.column, c.want.as_deref());
            b.cell(&exp.key, c.column, got.as_deref(), c.want.as_deref());
        }
        headless_cells(b, row, header, &exp.key);
    }
    report_missing(b, expected, &seen);
}

/// 기다리는 이름과 값(글자). `want` None = 리포트에서 값을 읽지 못함.
pub(crate) struct NvLine {
    pub(crate) name: &'static str,
    pub(crate) want: Option<String>,
}

fn nv(name: &'static str, want: Option<String>) -> NvLine {
    NvLine { name, want }
}

/// 가려 적는 줄은 값을 덤프에 싣지 않으므로 기다린 글자를 비워 둔다.
pub(crate) fn nv_exp_rows(lines: &[NvLine], masked: &[&str]) -> Vec<ExpRow> {
    lines
        .iter()
        .map(|l| ExpRow {
            key: l.name.to_string(),
            cells: vec![exp_cell(
                VALUE_COLUMN,
                if masked.contains(&l.name) {
                    Some(String::new())
                } else {
                    l.want.clone()
                },
            )],
            dup: false,
        })
        .collect()
}

/// 가려 적는 칸의 말: 같으면 `같음`, 정수끼리 60,000 이하로 어긋나면 차이, 아니면 `다름`.
pub(crate) fn masked_shown(file: Option<&XCell>, want: Option<&str>) -> (bool, String) {
    let Some(want) = want else {
        return (false, "다름".to_string());
    };
    if cell_text(file) == want {
        return (true, "같음".to_string());
    }
    let near = match (file, want.parse::<f64>()) {
        (Some(XCell::Num(f)), Ok(w))
            if f.fract() == 0.0 && w.fract() == 0.0 && f.abs() <= MAX_EXACT as f64 =>
        {
            let diff = *f as i128 - w as i128;
            (diff != 0 && diff.abs() <= WINDOW_NEAR_MS).then_some(diff)
        }
        _ => None,
    };
    let shown = match near {
        Some(diff) => format!("리포트 값과의 차이 {diff}ms"),
        None => "다름".to_string(),
    };
    (false, shown)
}

/// 이름·값 줄들을 맞댄다. `masked`에 든 이름은 값을 가려 적는다.
pub(crate) fn compare_name_value(
    b: &mut Bundle<'_>,
    rows: &[Row<'_>],
    expected: &[NvLine],
    masked: &[&str],
) {
    let exp_rows = nv_exp_rows(expected, masked);
    let by_name: HashMap<&str, usize> = expected
        .iter()
        .enumerate()
        .map(|(i, l)| (l.name, i))
        .collect();
    let mut seen = vec![false; expected.len()];
    for row in rows {
        let found = row.text_at(0).and_then(|n| by_name.get(n).copied());
        let (Some(i), Some(name)) = (found, row.text_at(0)) else {
            let name = row
                .text_at(0)
                .map_or_else(|| cell_text(row.get(0)), std::string::ToString::to_string);
            b.extra(&name, || format!("{}: 리포트에 없는 줄", clip_text(&name)));
            continue;
        };
        let (Some(line), Some(done)) = (expected.get(i), seen.get_mut(i)) else {
            continue;
        };
        if *done {
            b.extra(name, || format!("{}: 같은 줄이 둘", clip_text(name)));
            continue;
        }
        *done = true;
        let value = row.get(1);
        if masked.contains(&line.name) {
            let (same, shown) = masked_shown(value, line.want.as_deref());
            b.cell_masked(name, VALUE_COLUMN, same, &shown);
        } else {
            b.cell(
                name,
                VALUE_COLUMN,
                Some(&cell_text(value)),
                line.want.as_deref(),
            );
        }
        if row.has_from(2) {
            b.extra(name, || format!("{}: 남는 칸", clip_text(name)));
        }
    }
    report_missing(b, &exp_rows, &seen);
}

fn is_passed_default(sample: Option<&Value>) -> bool {
    sample
        .and_then(|s| s.get("default"))
        .and_then(Value::as_str)
        == Some("passed")
}

/// 스텝 표의 통계 아홉 칸(통계가 없거나 통과한 요청이 없으면 빈 칸).
fn step_cells(
    count: Option<&Value>,
    errors: Option<&Value>,
    stats: Option<&Value>,
    default_passed: bool,
) -> Vec<ExpCell> {
    let (n, e) = (
        count.and_then(Value::as_u64),
        errors.and_then(Value::as_u64),
    );
    let stats = stats.filter(|s| s.is_object());
    let hidden = stats.is_none() || (default_passed && n.is_some() && n == e);
    let mut cells = vec![
        exp_cell("count", uint_text(count)),
        exp_cell("error_count", uint_text(errors)),
    ];
    for (column, key) in STAT_COLUMNS {
        let want = match stats {
            Some(s) if !hidden => millis_text(s.get(key)),
            _ => blank(),
        };
        cells.push(exp_cell(column, want));
    }
    let capped = match stats {
        Some(s) if !hidden => capped_flag(s).map(|b| b.to_string()),
        _ => blank(),
    };
    cells.push(exp_cell("capped", capped));
    cells
}

/// 스텝 표가 기다리는 줄들. `summary`·`steps`가 없으면 None.
fn expected_steps(report: &Value) -> Option<Vec<ExpRow>> {
    let summary = report.get("summary").filter(|v| v.is_object())?;
    let steps = report.get("steps")?.as_array()?;
    let default_passed = is_passed_default(report.get("sample"));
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

/// 요약 숫자 13줄(`count` … `capped`).
fn summary_numbers(summary: &Value, sample: Option<&Value>) -> Vec<NvLine> {
    let cells = step_cells(
        summary.get("count"),
        summary.get("errors"),
        summary.get("stats"),
        is_passed_default(sample),
    );
    let stat = |column: &'static str| {
        let want = cells
            .iter()
            .find(|c| c.column == column)
            .and_then(|c| c.want.clone());
        nv(column, want)
    };
    let mut lines = vec![
        nv("count", uint_text(summary.get("count"))),
        nv("errors", uint_text(summary.get("errors"))),
        nv("rps", rate_text(summary.get("rps"))),
        nv(
            "duration_seconds",
            int_text(summary.get("duration_seconds")),
        ),
    ];
    for column in [
        "p50_ms", "p90_ms", "p95_ms", "p99_ms", "mean_ms", "min_ms", "max_ms", "stdev_ms", "capped",
    ] {
        lines.push(stat(column));
    }
    lines
}

fn non_null<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    v.get(key).filter(|x| !x.is_null())
}

fn summary_lines(report: &Value, summary: &Value) -> Vec<NvLine> {
    let mut lines = summary_numbers(summary, report.get("sample"));
    let validity = report.get("validity");
    lines.push(nv(
        "validity_level",
        validity.and_then(|v| str_text(v.get("level"))),
    ));
    let kinds = validity
        .and_then(|v| v.get("reasons"))
        .and_then(Value::as_array)
        .and_then(|reasons| {
            reasons
                .iter()
                .map(|r| r.get("kind").and_then(Value::as_str))
                .collect::<Option<Vec<_>>>()
        })
        .map(|kinds| kinds.join(","))
        .map(|joined| {
            if joined.is_empty() {
                BLANK.to_string()
            } else {
                format!("\"{joined}\"")
            }
        });
    lines.push(nv("validity_reason_kinds", kinds));
    if let Some(basis) = non_null(report, "basis") {
        let config = basis.get("config");
        lines.push(nv("basis", str_text(basis.get("selected"))));
        lines.push(nv("basis_default", str_text(basis.get("default"))));
        lines.push(nv("basis_state", str_text(basis.get("state"))));
        lines.push(nv(
            "basis_ramp_seconds",
            int_text(config.and_then(|c| c.get("ramp_seconds"))),
        ));
        lines.push(nv(
            "basis_discard_seconds",
            int_text(config.and_then(|c| c.get("discard_seconds"))),
        ));
        if let Some(w) = non_null(basis, "window") {
            lines.push(nv("basis_window_start_ms", int_text(w.get("start_ms"))));
            lines.push(nv("basis_window_end_ms", int_text(w.get("end_ms"))));
            lines.push(nv(
                "basis_measured_seconds",
                int_text(w.get("measured_seconds")),
            ));
        }
    }
    lines.push(nv("latency_sample", sample_default_text(report)));
    if let Some(l) = non_null(report, "latency_basis") {
        lines.push(nv("latency_basis", str_text(l.get("selected"))));
    }
    if let Some(c) = non_null(report, "connections") {
        lines.push(nv("connection_mode", str_text(c.get("mode"))));
        let opened = match c.get("opened") {
            Some(Value::Null) => blank(),
            v => int_text(v),
        };
        lines.push(nv("connections_opened_whole_run", opened));
    }
    lines
}

fn has_window(report: &Value) -> bool {
    report
        .get("basis")
        .is_some_and(|b| non_null(b, "window").is_some())
}

fn non_empty_array(report: &Value, key: &str) -> bool {
    report
        .get(key)
        .and_then(Value::as_array)
        .is_some_and(|a| !a.is_empty())
}

fn sheet_wanted(report: &Value, name: &str) -> bool {
    match name {
        "FailureKinds" => kinds_wanted(report),
        "FailureFields" => crate::exports_kinds::fields_wanted(report),
        "Setup" => non_null(report, "setup").is_some(),
        "Branches" => non_empty_array(report, "if_breakdown"),
        "Insights" => non_empty_array(report, "insights"),
        "Stairs" => non_null(report, "stair").is_some(),
        "Other basis" => has_window(report),
        _ => true,
    }
}

fn sheets_bundle(
    book: &XBook,
    report: &Value,
    basis: &'static str,
    keep: bool,
    budget: &Budget,
) -> (Item, Vec<CellCheck>) {
    let mut b = Bundle::new("xlsx", BUNDLE_SHEETS, basis, keep, budget);
    for name in KNOWN_SHEETS {
        let got = book.names.iter().any(|n| n == name).to_string();
        let want = sheet_wanted(report, name).to_string();
        b.cell(name, "있음", Some(&got), Some(&want));
    }
    let mut seen: HashSet<&str> = HashSet::new();
    for name in &book.names {
        let first = seen.insert(name.as_str());
        if !first {
            b.extra(name, || format!("{}: 같은 시트가 둘", clip_text(name)));
        } else if !KNOWN_SHEETS.contains(&name.as_str()) {
            b.extra(name, || format!("{}: 모르는 시트", clip_text(name)));
        }
    }
    b.finish()
}

fn summary_bundle(
    book: &XBook,
    report: &Value,
    basis: &'static str,
    keep: bool,
    budget: &Budget,
) -> (Item, Vec<CellCheck>) {
    let Some(summary) = report.get("summary").filter(|v| v.is_object()) else {
        let reason = "리포트에 summary가 없음";
        return (
            no_rows_item("XLSX", basis, BUNDLE_X_SUMMARY, reason),
            Vec::new(),
        );
    };
    let lines = summary_lines(report, summary);
    let mut b = Bundle::new("xlsx", BUNDLE_X_SUMMARY, basis, keep, budget);
    match book.sheets.get("Summary") {
        None => sheet_missing(&mut b, "Summary", &nv_exp_rows(&lines, &MASKED_WINDOW)),
        Some(sheet) => {
            compare_name_value(&mut b, &sheet_rows(sheet), &lines, &MASKED_WINDOW);
            add_stray(&mut b, sheet);
        }
    }
    b.finish()
}

fn steps_bundle(
    book: &XBook,
    report: &Value,
    basis: &'static str,
    keep: bool,
    budget: &Budget,
) -> (Item, Vec<CellCheck>) {
    let expected = if too_many_steps(report.get("steps")) {
        Err(REPORT_STEPS_TOO_MANY)
    } else {
        expected_steps(report).ok_or("리포트에 summary·steps가 없음")
    };
    let expected = match expected {
        Ok(rows) => rows,
        Err(reason) => {
            return (
                no_rows_item("XLSX", basis, BUNDLE_X_STEPS, reason),
                Vec::new(),
            );
        }
    };
    let mut b = Bundle::new("xlsx", BUNDLE_X_STEPS, basis, keep, budget);
    match book.sheets.get("Steps") {
        None => sheet_missing(&mut b, "Steps", &expected),
        Some(sheet) => {
            let rows = sheet_rows(sheet);
            let header = rows.first().filter(|r| r.n == 0);
            let body = &rows[usize::from(header.is_some())..];
            compare_table(&mut b, header, body, &STEP_COLUMNS, "step_id", &expected);
            add_stray(&mut b, sheet);
        }
    }
    b.finish()
}

fn other_bundle(
    book: &XBook,
    report: &Value,
    other: Option<&Value>,
    basis: &'static str,
    keep: bool,
    budget: &Budget,
) -> (Item, Vec<CellCheck>) {
    let no_rows = |reason: &str| no_rows_bundle(basis, BUNDLE_X_OTHER, reason);
    let Some(other) = other else {
        return no_rows("반대 기준 리포트가 없음");
    };
    if too_many_steps(other.get("steps")) {
        return no_rows(REPORT_STEPS_TOO_MANY);
    }
    let (Some(summary), Some(steps)) = (
        other.get("summary").filter(|v| v.is_object()),
        expected_steps(other),
    ) else {
        return no_rows("반대 기준 리포트에 summary·steps가 없음");
    };
    let selected = report
        .get("basis")
        .and_then(|b| b.get("selected"))
        .and_then(Value::as_str);
    let opposite = if selected == Some("steady") {
        "whole"
    } else {
        "steady"
    };
    let mut lines = vec![nv("basis", Some(format!("\"{opposite}\"")))];
    lines.extend(summary_numbers(summary, other.get("sample")));
    let mut b = Bundle::new("xlsx", BUNDLE_X_OTHER, basis, keep, budget);
    match book.sheets.get("Other basis") {
        None => {
            let mut all = nv_exp_rows(&lines, &[]);
            all.extend(steps);
            sheet_missing(&mut b, "Other basis", &all);
        }
        Some(sheet) => {
            let rows = sheet_rows(sheet);
            let at = rows
                .iter()
                .position(|r| r.text_at(0) == Some("step_id"))
                .unwrap_or(rows.len());
            compare_name_value(&mut b, &rows[..at], &lines, &[]);
            compare_table(
                &mut b,
                rows.get(at),
                rows.get(at + 1..).unwrap_or(&[]),
                &STEP_COLUMNS,
                "step_id",
                &steps,
            );
            add_stray(&mut b, sheet);
        }
    }
    b.finish()
}

fn no_rows_bundle(basis: &str, name: &str, reason: &str) -> (Item, Vec<CellCheck>) {
    (no_rows_item("XLSX", basis, name, reason), Vec::new())
}

/// 머리 줄이 첫 줄인 시트 하나를 기다리는 줄들과 맞댄다. 시트가 없으면 기다린 칸이 모두 어긋난다.
fn table_sheet(
    b: &mut Bundle<'_>,
    book: &XBook,
    sheet_name: &str,
    expected: &[ExpRow],
    spec: &TableSpec<'_>,
) {
    match book.sheets.get(sheet_name) {
        None => sheet_missing(b, sheet_name, expected),
        Some(sheet) => {
            let rows = sheet_rows(sheet);
            let header = rows.first().filter(|r| r.n == 0);
            let body = &rows[usize::from(header.is_some())..];
            compare_table_with(b, header, body, expected, spec);
            add_stray(b, sheet);
        }
    }
}

const WINDOW_COLUMNS: [&str; 9] = [
    "ts_second",
    "step_id",
    "count",
    "error_count",
    "p50_ms",
    "p95_ms",
    "p99_ms",
    "mean_ms",
    "capped",
];
const SETUP_STEP_COLUMNS: [&str; 9] = [
    "step_id",
    "name",
    "count",
    "error_count",
    "p50_ms",
    "p95_ms",
    "max_ms",
    "status_counts",
    "capped",
];
const FAILURE_KIND_COLUMNS: [&str; 2] = ["failure_kind", "count"];
const CAP_MS: u64 = 60_000;
const UNREAD_KIND: &str = "읽지 못한 실패 종류";

fn capped_ms(v: Option<u64>) -> Option<String> {
    v.map(|v| float_text(v.min(CAP_MS) as f64))
}

/// 초별 값 시트의 줄 하나가 기다리는 일곱 칸.
fn window_cells(w: &Value, default_passed: bool) -> Vec<ExpCell> {
    let n = w.get("count").and_then(Value::as_u64);
    let e = w.get("error_count").and_then(Value::as_u64);
    let hidden = default_passed && n.is_some() && n == e;
    let ms = ["p50_ms", "p95_ms", "p99_ms"].map(|k| w.get(k).and_then(Value::as_u64));
    let shown = |want: Option<String>| if hidden { blank() } else { want };
    let mean = match w.get("mean_us") {
        None => blank(),
        Some(v) => millis_text(Some(v)),
    };
    let over = ms
        .iter()
        .copied()
        .collect::<Option<Vec<u64>>>()
        .map(|all| all.iter().any(|&v| v >= CAP_MS));
    let capped = capped_flag(w)
        .zip(over)
        .map(|(flag, over)| (flag || over).to_string());
    let [p50, p95, p99] = ms;
    vec![
        exp_cell("count", uint_text(w.get("count"))),
        exp_cell("error_count", uint_text(w.get("error_count"))),
        exp_cell("p50_ms", shown(capped_ms(p50))),
        exp_cell("p95_ms", shown(capped_ms(p95))),
        exp_cell("p99_ms", shown(capped_ms(p99))),
        exp_cell("mean_ms", shown(mean)),
        exp_cell("capped", shown(capped)),
    ]
}

fn expected_windows(report: &Value, frame: Option<&SecondFrame>) -> Result<ExpTable, &'static str> {
    let Some(windows) = report.get("windows").and_then(Value::as_array) else {
        return Err("리포트에 windows가 없음");
    };
    if windows.len() > MAX_REPORT_WINDOWS {
        return Err("리포트의 초별 줄이 너무 많음");
    }
    let default_passed = is_passed_default(report.get("sample"));
    let mut table = ExpTable::default();
    for w in windows {
        let cells = window_cells(w, default_passed);
        match (
            exact_i64(w.get("ts_second")),
            w.get("step_id").and_then(Value::as_str),
        ) {
            (Some(ts), Some(step)) => {
                table.push(second_id(ts, step), second_name(ts, step, frame), cells);
            }
            _ => {
                let id = format!("\0{}", table.rows.len());
                table.push(id, UNREAD_SECOND.to_string(), cells);
            }
        }
    }
    Ok(table)
}

fn windows_bundle(
    book: &XBook,
    report: &Value,
    frame: Option<&SecondFrame>,
    basis: &'static str,
    keep: bool,
    budget: &Budget,
) -> (Item, Vec<CellCheck>) {
    let table = match expected_windows(report, frame) {
        Ok(table) => table,
        Err(reason) => return no_rows_bundle(basis, BUNDLE_X_WINDOWS, reason),
    };
    let spec = TableSpec {
        hide_non_text_header: true,
        ..TableSpec::new(&WINDOW_COLUMNS, KeyRule::Second(frame), &table)
    };
    let mut b = Bundle::new("xlsx", BUNDLE_X_WINDOWS, basis, keep, budget);
    table_sheet(&mut b, book, "Windows", &table.rows, &spec);
    b.finish()
}

fn expected_status(report: &Value) -> Result<ExpTable, &'static str> {
    let Some(dist) = report.get("status_distribution").and_then(Value::as_object) else {
        return Err("리포트에 status_distribution이 없음");
    };
    if dist.len() > MAX_REPORT_STEPS {
        return Err("리포트의 상태 코드 줄이 너무 많음");
    }
    let mut table = ExpTable::default();
    for (code, count) in dist {
        let cells = vec![exp_cell("count", uint_text(Some(count)))];
        table.push(code.clone(), code.clone(), cells);
    }
    Ok(table)
}

fn status_bundle(
    book: &XBook,
    report: &Value,
    basis: &'static str,
    keep: bool,
    budget: &Budget,
) -> (Item, Vec<CellCheck>) {
    let table = match expected_status(report) {
        Ok(table) => table,
        Err(reason) => return no_rows_bundle(basis, BUNDLE_X_STATUS, reason),
    };
    let spec = TableSpec::new(&["status", "count"], KeyRule::Text("status"), &table);
    let mut b = Bundle::new("xlsx", BUNDLE_X_STATUS, basis, keep, budget);
    table_sheet(&mut b, book, "Status", &table.rows, &spec);
    b.finish()
}

fn branches_of(entry: &Value) -> Option<&Vec<Value>> {
    entry.get("branches").and_then(Value::as_array)
}

/// 분기가 하나도 없으면 None.
fn expected_branches(report: &Value) -> Option<Result<ExpTable, &'static str>> {
    let entries = report.get("if_breakdown").and_then(Value::as_array)?;
    let total: usize = entries
        .iter()
        .map(|e| branches_of(e).map_or(1, Vec::len))
        .sum();
    if total == 0 {
        return None;
    }
    if total > MAX_REPORT_STEPS {
        return Some(Err("리포트의 분기 줄이 너무 많음"));
    }
    let mut table = ExpTable::default();
    for entry in entries {
        let step = entry.get("step_id").and_then(Value::as_str);
        let Some(branches) = branches_of(entry) else {
            let id = format!("\0{}", table.rows.len());
            table.push(id, UNREAD_BRANCH.to_string(), vec![exp_cell("count", None)]);
            continue;
        };
        for branch in branches {
            let cells = vec![exp_cell("count", uint_text(branch.get("count")))];
            match (step, branch.get("branch").and_then(Value::as_str)) {
                (Some(step), Some(name)) => {
                    table.push(pair_id(step, name), format!("{step} · {name}"), cells);
                }
                _ => {
                    let id = format!("\0{}", table.rows.len());
                    table.push(id, UNREAD_BRANCH.to_string(), cells);
                }
            }
        }
    }
    Some(Ok(table))
}

fn branches_bundle(
    book: &XBook,
    report: &Value,
    basis: &'static str,
    keep: bool,
    budget: &Budget,
) -> Option<(Item, Vec<CellCheck>)> {
    let table = match expected_branches(report)? {
        Ok(table) => table,
        Err(reason) => return Some(no_rows_bundle(basis, BUNDLE_X_BRANCHES, reason)),
    };
    let spec = TableSpec::new(
        &["step_id", "branch", "count"],
        KeyRule::Pair("step_id", "branch", UNREAD_BRANCH),
        &table,
    );
    let mut b = Bundle::new("xlsx", BUNDLE_X_BRANCHES, basis, keep, budget);
    table_sheet(&mut b, book, "Branches", &table.rows, &spec);
    Some(b.finish())
}

/// `"코드: 건수"`를 코드 글자순으로 `", "`로 이어 따옴표로 싼 글자. 칸이 없으면(코드가 없으면) 빈 칸.
fn status_counts_text(v: Option<&Value>) -> Option<String> {
    let map = v?.as_object()?;
    if map.is_empty() {
        return blank();
    }
    let mut sorted: BTreeMap<&str, u64> = BTreeMap::new();
    for (code, count) in map {
        if code.contains(", ") || code.contains(": ") {
            return None;
        }
        sorted.insert(code, count.as_u64()?);
    }
    Some(counts_text(&sorted))
}

fn counts_text(sorted: &BTreeMap<&str, u64>) -> String {
    let parts: Vec<String> = sorted.iter().map(|(c, n)| format!("{c}: {n}")).collect();
    format!("\"{}\"", parts.join(", "))
}

/// 파일의 `status_counts` 글자를 「코드 → 십진 정수」 맵으로 읽어 코드 글자순으로 다시 적는다.
fn canonical_counts(s: &str) -> Option<String> {
    let mut sorted: BTreeMap<&str, u64> = BTreeMap::new();
    for piece in s.split(", ") {
        let (code, count) = piece.split_once(": ")?;
        let n: u64 = count.parse().ok()?;
        if n.to_string() != count || sorted.insert(code, n).is_some() {
            return None;
        }
    }
    Some(counts_text(&sorted))
}

/// `status_counts` 칸은 순서를 보지 않는다: 같은 맵이면 기다린 글자 그대로를 파일 값으로 적는다.
fn setup_file_text(column: &str, cell: Option<&XCell>, want: Option<&str>) -> String {
    if column == "status_counts"
        && let (Some(XCell::Text(s)), Some(want)) = (cell, want)
        && canonical_counts(s).as_deref() == Some(want)
    {
        return want.to_string();
    }
    cell_text(cell)
}

fn setup_step_cells(s: &Value) -> Vec<ExpCell> {
    let [p50, p95, max] = ["p50_ms", "p95_ms", "max_ms"].map(|k| s.get(k).and_then(Value::as_u64));
    let capped = [p50, p95, max]
        .iter()
        .copied()
        .collect::<Option<Vec<u64>>>()
        .map(|all| all.iter().any(|&v| v >= CAP_MS).to_string());
    vec![
        exp_cell("count", uint_text(s.get("count"))),
        exp_cell("error_count", uint_text(s.get("errors"))),
        exp_cell("p50_ms", capped_ms(p50)),
        exp_cell("p95_ms", capped_ms(p95)),
        exp_cell("max_ms", capped_ms(max)),
        exp_cell("status_counts", status_counts_text(s.get("status_counts"))),
        exp_cell("capped", capped),
    ]
}

fn add_count(sum: Option<u64>, v: &Value) -> Option<u64> {
    sum.zip(v.as_u64())
        .and_then(|(a, b)| a.checked_add(b))
        .filter(|&s| s <= MAX_EXACT)
}

/// 준비 스텝들의 `failure_kinds`를 종류별로 더한다. 읽지 못한 값이 낀 종류는 None.
fn merged_failure_kinds(steps: &[Value]) -> Result<BTreeMap<String, Option<u64>>, &'static str> {
    let mut out: BTreeMap<String, Option<u64>> = BTreeMap::new();
    for s in steps {
        let Some(kinds) = s.get("failure_kinds").and_then(Value::as_object) else {
            out.insert(UNREAD_KIND.to_string(), None);
            continue;
        };
        for (kind, count) in kinds {
            let slot = out.entry(kind.clone()).or_insert(Some(0));
            *slot = add_count(*slot, count);
            if out.len() > MAX_REPORT_STEPS {
                return Err("리포트의 실패 종류가 너무 많음");
            }
        }
    }
    Ok(out)
}

fn setup_bundle(
    book: &XBook,
    setup: &Value,
    basis: &'static str,
    keep: bool,
    budget: &Budget,
) -> (Item, Vec<CellCheck>) {
    if too_many_steps(setup.get("steps")) {
        return no_rows_bundle(basis, BUNDLE_X_SETUP, REPORT_STEPS_TOO_MANY);
    }
    let Some(steps) = setup.get("steps").and_then(Value::as_array) else {
        return no_rows_bundle(basis, BUNDLE_X_SETUP, "리포트의 setup에 steps가 없음");
    };
    let kinds = match merged_failure_kinds(steps) {
        Ok(kinds) => kinds,
        Err(reason) => return no_rows_bundle(basis, BUNDLE_X_SETUP, reason),
    };
    let lines = [
        nv("setup_ok", uint_text(setup.get("ok"))),
        nv("setup_failed", uint_text(setup.get("failed"))),
        nv("setup_interrupted", uint_text(setup.get("interrupted"))),
    ];
    let mut step_table = ExpTable::default();
    for s in steps {
        let cells = setup_step_cells(s);
        match s.get("step_id").and_then(Value::as_str) {
            Some(id) => step_table.push(id.to_string(), id.to_string(), cells),
            None => {
                let id = format!("\0{}", step_table.rows.len());
                step_table.push(id, UNREAD_STEP.to_string(), cells);
            }
        }
    }
    let kind_rows: Vec<ExpRow> = kinds
        .into_iter()
        .map(|(kind, n)| ExpRow {
            key: kind,
            cells: vec![exp_cell("count", n.map(|n| float_text(n as f64)))],
            dup: false,
        })
        .collect();
    let mut b = Bundle::new("xlsx", BUNDLE_X_SETUP, basis, keep, budget);
    let Some(sheet) = book.sheets.get("Setup") else {
        let mut all = nv_exp_rows(&lines, &[]);
        all.extend(step_table.rows);
        all.extend(kind_rows);
        sheet_missing(&mut b, "Setup", &all);
        return b.finish();
    };
    let rows = sheet_rows(sheet);
    let step_at = rows.iter().position(|r| r.text_at(0) == Some("step_id"));
    let kind_at = rows
        .iter()
        .enumerate()
        .skip(step_at.map_or(0, |s| s + 1))
        .find(|(_, r)| r.text_at(0) == Some("failure_kind"))
        .map(|(i, _)| i);
    let values_end = step_at.or(kind_at).unwrap_or(rows.len());
    let steps_end = kind_at.unwrap_or(rows.len());
    compare_name_value(&mut b, &rows[..values_end], &lines, &[]);
    let (head, body) = match step_at {
        Some(s) => (rows.get(s), rows.get(s + 1..steps_end).unwrap_or(&[])),
        None => (None, &[][..]),
    };
    let spec = TableSpec {
        file_text: setup_file_text,
        ..TableSpec::new(&SETUP_STEP_COLUMNS, KeyRule::Text("step_id"), &step_table)
    };
    compare_table_with(&mut b, head, body, &step_table.rows, &spec);
    let kind_part = kind_at.map_or(&[][..], |k| &rows[k..]);
    if kind_rows.is_empty() {
        for row in kind_part {
            let name = cell_text(row.get(0));
            b.extra(&name, || format!("모르는 줄: {}", clip_text(&name)));
        }
    } else {
        compare_table(
            &mut b,
            kind_part.first(),
            kind_part.get(1..).unwrap_or(&[]),
            &FAILURE_KIND_COLUMNS,
            "failure_kind",
            &kind_rows,
        );
    }
    add_stray(&mut b, sheet);
    b.finish()
}

/// `Steps` 시트 `*` 줄의 `max_ms`·`capped` 칸.
fn star_cells(sheet: Option<&XSheet>) -> (Option<&XCell>, Option<&XCell>) {
    let Some(sheet) = sheet else {
        return (None, None);
    };
    let rows = sheet_rows(sheet);
    let Some(header) = rows.first().filter(|r| r.n == 0) else {
        return (None, None);
    };
    let col = |name: &str| {
        header
            .cells
            .iter()
            .find(|(_, c)| matches!(c, XCell::Text(s) if s == name))
            .map(|(&i, _)| i)
    };
    let Some(key) = col("step_id") else {
        return (None, None);
    };
    let star = rows.iter().skip(1).find(|r| r.text_at(key) == Some(STAR));
    let at = |name: &str| star.zip(col(name)).and_then(|(r, c)| r.get(c));
    (at("max_ms"), at("capped"))
}

fn over60_items(basis: &str, max: Option<&XCell>, capped: Option<&XCell>) -> [Item; 2] {
    let value = match max {
        Some(XCell::Num(v)) => *v,
        _ => f64::NAN,
    };
    let exact = max == Some(&XCell::Num(60000.0));
    let mut max_item = export_item(
        file_label(basis, "XLSX", "전체 줄의 최대"),
        Unit::Millis,
        60000.0,
        value,
        if exact {
            Verdict::Match
        } else {
            Verdict::Mismatch
        },
        None,
    );
    max_item.lower = Some(0.0);
    max_item.upper = Some(0.0);
    if !exact {
        max_item.details = vec![format!("파일 {}, 기대 60000", clip_text(&cell_text(max)))];
    }
    let flag = match capped {
        Some(XCell::Bool(true)) => 1.0,
        Some(XCell::Bool(false)) => 0.0,
        _ => f64::NAN,
    };
    let mut cap_item = export_item(
        file_label(basis, "XLSX", "전체 줄의 잘림 표시"),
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

/// 내보낸 XLSX를 리포트와 묶음마다 맞댄다. `other`는 반대 기준의 리포트다.
pub fn compare_xlsx(
    book: &XBook,
    report: &Value,
    other: Option<&Value>,
    frame: Option<&SecondFrame>,
    basis: &'static str,
    over60: bool,
    keep_checks: bool,
) -> Compared {
    let budget = Budget::new();
    let mut items = Vec::new();
    let mut checks = Vec::new();
    let mut take = |(item, c): (Item, Vec<CellCheck>)| {
        items.push(item);
        checks.extend(c);
    };
    take(sheets_bundle(book, report, basis, keep_checks, &budget));
    take(summary_bundle(book, report, basis, keep_checks, &budget));
    take(steps_bundle(book, report, basis, keep_checks, &budget));
    if let Some(bundle) = xlsx_kinds_bundle(book, report, basis, keep_checks, &budget) {
        take(bundle);
    }
    if let Some(setup) = non_null(report, "setup") {
        take(setup_bundle(book, setup, basis, keep_checks, &budget));
    }
    take(windows_bundle(
        book,
        report,
        frame,
        basis,
        keep_checks,
        &budget,
    ));
    take(status_bundle(book, report, basis, keep_checks, &budget));
    if let Some(bundle) = branches_bundle(book, report, basis, keep_checks, &budget) {
        take(bundle);
    }
    if let Some(bundle) = insights_sheet_bundle(book, report, basis, keep_checks, &budget) {
        take(bundle);
    }
    if has_window(report) {
        take(other_bundle(
            book,
            report,
            other,
            basis,
            keep_checks,
            &budget,
        ));
    }
    let guard = guard_ranges(report, frame);
    if over60 {
        let (max, capped) = star_cells(book.sheets.get("Steps"));
        let [mut max_item, cap_item] = over60_items(basis, max, capped);
        if max_item.measured.is_finite() && guard.looks_like_time(max_item.measured) {
            max_item.measured = f64::NAN;
        }
        take((max_item, Vec::new()));
        take((cap_item, Vec::new()));
    }
    hide_times(&mut items, &mut checks, &guard);
    Compared {
        items,
        checks,
        dropped: budget.dropped(),
    }
}

/// 시각으로 보이는 값을 가릴 범위들: 틀의 범위와, 리포트가 준 시각 값(`windows[].ts_second`,
/// `basis.window`의 두 끝 ÷ 1000) 가운데 `PLAUSIBLE_TIME_SECS` 이상인 것 하나하나의 앞뒤
/// `STRAY_SECS`초. 겹치는 것은 합쳐 정렬해 둔다.
pub(crate) struct GuardRanges(Vec<(i64, i64)>);

impl GuardRanges {
    fn looks_like_time(&self, v: f64) -> bool {
        self.contains(v) || self.contains(v / 1000.0)
    }

    fn contains(&self, v: f64) -> bool {
        if !v.is_finite() {
            return false;
        }
        let at = self.0.partition_point(|&(lo, _)| (lo as f64) <= v);
        at.checked_sub(1)
            .and_then(|i| self.0.get(i))
            .is_some_and(|&(_, hi)| v <= hi as f64)
    }
}

/// 리포트가 준 시각 값으로 가릴 범위를 만드는 아래 한계: 2000-01-01T00:00:00Z의 UNIX 초
/// (ms로는 946,684,800,000). Handicap의 run 시각은 이보다 앞일 수 없으니, 이보다 작은 값은
/// 시각이 아니라 망가진 값이다 — 그 앞뒤를 가리면 덧말의 평범한 작은 수(초로 0..60, ms로
/// 0..60,000)까지 가려진다.
const PLAUSIBLE_TIME_SECS: i64 = 946_684_800;

fn time_seconds(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| {
        v.as_f64()
            .filter(|f| f.is_finite() && f.abs() < 9.0e18)
            .map(|f| f.floor() as i64)
    })
}

/// 리포트가 준 시각 `t`(초)가 `PLAUSIBLE_TIME_SECS` 이상이면 그 앞뒤 `STRAY_SECS`초를 더한다.
/// 리포트가 준 값만 거른다. 틀(정답 기록)의 범위는 거르지 않고 그대로 둔다.
fn push_near(ranges: &mut Vec<(i64, i64)>, t: i64) {
    if t >= PLAUSIBLE_TIME_SECS {
        ranges.push((t.saturating_sub(STRAY_SECS), t.saturating_add(STRAY_SECS)));
    }
}

/// 리포트 하나가 준 시각 값의 범위들과 틀의 범위(합치기 전).
fn report_ranges(report: &Value, frame: Option<&SecondFrame>) -> Vec<(i64, i64)> {
    let mut ranges: Vec<(i64, i64)> = frame
        .map(|f| (*f.span.start(), *f.span.end()))
        .into_iter()
        .collect();
    for w in report
        .get("windows")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if let Some(t) = w.get("ts_second").and_then(time_seconds) {
            push_near(&mut ranges, t);
        }
    }
    if let Some(w) = report.get("basis").and_then(|b| b.get("window")) {
        for key in ["start_ms", "end_ms"] {
            if let Some(ms) = w.get(key).and_then(time_seconds) {
                push_near(&mut ranges, ms.div_euclid(1000));
            }
        }
    }
    ranges
}

pub(crate) fn guard_ranges(report: &Value, frame: Option<&SecondFrame>) -> GuardRanges {
    merged_ranges(report_ranges(report, frame))
}

/// 리포트 여럿의 시각 값으로 가릴 범위를 만든다: 리포트마다 `guard_ranges(report, None)`의
/// 범위에 `run.started_at`·`run.ended_at`·`run.created_at`(ms)을 1000으로 나눈 초의 앞뒤를 더한다.
pub(crate) fn guard_ranges_of(reports: &[Value]) -> GuardRanges {
    let mut ranges = Vec::new();
    for report in reports {
        ranges.extend(report_ranges(report, None));
        let run = report.get("run");
        for key in ["started_at", "ended_at", "created_at"] {
            if let Some(ms) = run.and_then(|r| r.get(key)).and_then(time_seconds) {
                push_near(&mut ranges, ms.div_euclid(1000));
            }
        }
    }
    merged_ranges(ranges)
}

fn merged_ranges(mut ranges: Vec<(i64, i64)>) -> GuardRanges {
    ranges.sort_unstable();
    let mut merged: Vec<(i64, i64)> = Vec::with_capacity(ranges.len());
    for (lo, hi) in ranges {
        match merged.last_mut() {
            Some(last) if lo <= last.1.saturating_add(1) => last.1 = last.1.max(hi),
            _ => merged.push((lo, hi)),
        }
    }
    GuardRanges(merged)
}

const TIME_LOOKING: &str = "시각으로 보이는 값";

/// 글자 속의 수 가운데 초(또는 ms)로 읽으면 가릴 범위 안인 것을 고정 글자로 바꾼다.
/// 앞뒤가 글자·`_`여도 ASCII 숫자 무리는 모두 본다. 바로 뒤의 `.숫자`는 그 수의 소수 자리로
/// 함께 바꾸고, 수 전체·정수 무리·소수 무리 가운데 하나라도 범위 안이면 가린다.
fn hide_times_in(s: &str, guard: &GuardRanges) -> String {
    let bytes = s.as_bytes();
    let run_end = |mut j: usize| {
        while bytes.get(j).is_some_and(u8::is_ascii_digit) {
            j += 1;
        }
        j
    };
    let time = |t: &str| t.parse::<f64>().is_ok_and(|v| guard.looks_like_time(v));
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < bytes.len() {
        if !bytes.get(i).is_some_and(u8::is_ascii_digit) {
            let Some(c) = s.get(i..).and_then(|r| r.chars().next()) else {
                break;
            };
            out.push(c);
            i += c.len_utf8();
            continue;
        }
        let int_end = run_end(i);
        let mut j = int_end;
        let mut frac = "";
        if bytes.get(j) == Some(&b'.') && bytes.get(j + 1).is_some_and(u8::is_ascii_digit) {
            j = run_end(j + 1);
            frac = s.get(int_end + 1..j).unwrap_or("");
        }
        let token = s.get(i..j).unwrap_or("");
        let hide = time(token)
            || time(s.get(i..int_end).unwrap_or(""))
            || (!frac.is_empty() && time(frac));
        out.push_str(if hide { TIME_LOOKING } else { token });
        i = j;
    }
    out
}

/// 보고서에 나가는 모든 글자에서 시각으로 보이는 값을 가린다. 같은지의 판정은 이미 끝났다.
pub(crate) fn hide_times(items: &mut [Item], checks: &mut [CellCheck], guard: &GuardRanges) {
    for item in items {
        for d in &mut item.details {
            *d = hide_times_in(d, guard);
        }
    }
    for c in checks {
        c.row = hide_times_in(&c.row, guard);
        c.got = hide_times_in(&c.got, guard);
        c.want = hide_times_in(&c.want, guard);
    }
}
