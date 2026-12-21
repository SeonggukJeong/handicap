//! 스텝별 실패 종류: CSV의 「실패 종류 묶음」·XLSX `FailureKinds` 시트를 리포트의 `steps[].failure_kinds`와
//! 맞댄다. 열쇠는 (`step_id`, 실패 종류) 쌍이고 맞대는 칸은 건수뿐이다 — XLSX의 `name`·`label`은 맞대지
//! 않는다(`Setup` 시트의 `name`과 같다). 머리글 칸도 맞댄 칸으로 센다(오류가 없는 run도 맞댄 칸이 0이 아니게).

use std::collections::HashMap;

use serde_json::Value;

use crate::compare::Item;
use crate::exports::{
    Budget, Bundle, CellCheck, ExpRow, MAX_REPORT_STEPS, REPORT_STEPS_TOO_MANY, analyze_header,
    clip_text, dup_report_row_with, exp_cell, lookup, no_rows_item, push_exp_row_id,
    report_missing,
};
use crate::exports_xlsx::{
    BLANK, ExpTable, KeyRule, MAX_REPORT_WINDOWS, TableSpec, add_stray, cell_text,
    compare_table_with, pair_id, sheet_missing, sheet_rows, uint_text,
};
use crate::xlsx_read::XBook;

pub const BUNDLE_FAILURE_KINDS: &str = "실패 종류 묶음";
pub const BUNDLE_FAILURE_FIELDS: &str = "실패 응답 코드 묶음";
pub const BUNDLE_X_FAILURE_KINDS: &str = "실패 종류 시트";
pub(crate) const KINDS_SHEET: &str = "FailureKinds";

const CSV_COLUMNS: [&str; 3] = ["step_id", "failure_kind", "count"];
const XLSX_COLUMNS: [&str; 5] = ["step_id", "name", "failure_kind", "label", "count"];
const COUNT: &str = "count";
/// 실패 종류를 기록하지 못한 스텝(키가 없고 오류가 있는 스텝)의 줄 낱말.
const NOT_RECORDED: &str = "not_recorded";
const HEADER_ROW: &str = "머리글";
const UNREAD_STEP: &str = "읽지 못한 스텝";
const UNREAD_ROW: &str = "실패 종류를 읽지 못한 줄";
const REASON_UNREADABLE: &str = "리포트의 failure_kinds를 읽지 못함";
const REASON_TOO_MANY: &str = "리포트의 실패 종류 줄이 너무 많음";
/// 기다리는 줄 수의 상한(초별 줄의 상한과 같다).
const MAX_KIND_ROWS: usize = MAX_REPORT_WINDOWS;

/// 리포트에 `failure_kinds` 키를 가진 스텝이 하나라도 있는가 — 묶음·시트를 기다리는가.
/// 키가 하나도 없으면(옛 run) 묶음·시트가 없어야 한다.
pub(crate) fn kinds_wanted(report: &Value) -> bool {
    report
        .get("steps")
        .and_then(Value::as_array)
        .is_some_and(|steps| steps.iter().any(|s| s.get("failure_kinds").is_some()))
}

/// 리포트에 `failure_fields` 키를 가진 스텝이 하나라도 있는가 — 실패 응답 코드 묶음·시트를 기다리는가.
/// 내용은 맞대지 않고 있고 없음만 본다(검증 도구의 시험 시나리오는 칸을 고르지 않는다).
pub(crate) fn fields_wanted(report: &Value) -> bool {
    report
        .get("steps")
        .and_then(Value::as_array)
        .is_some_and(|steps| steps.iter().any(|s| s.get("failure_fields").is_some()))
}

/// 기다리는 건수 칸.
enum Want<'a> {
    /// 리포트의 건수 값(정수가 아니면 어떤 칸과도 같지 않다).
    Count(&'a Value),
    /// `not_recorded` 줄 — 건수 칸이 비어야 한다.
    NotRecorded,
    /// 리포트의 `error_count`를 읽지 못해 `not_recorded` 줄인지 모른다 — 어떤 칸과도 같지 않다.
    Unreadable,
}

struct KindExp<'a> {
    id: String,
    key: String,
    want: Want<'a>,
}

impl KindExp<'_> {
    fn csv_want(&self) -> Option<String> {
        match self.want {
            Want::Count(v) => v.as_u64().map(|n| n.to_string()),
            Want::NotRecorded => Some(String::new()),
            Want::Unreadable => None,
        }
    }

    fn xlsx_want(&self) -> Option<String> {
        match self.want {
            Want::Count(v) => uint_text(Some(v)),
            Want::NotRecorded => Some(BLANK.to_string()),
            Want::Unreadable => None,
        }
    }
}

/// 기다리는 줄 하나를 더한다. 줄이 상한(`MAX_KIND_ROWS`)에 닿았으면 사유를 돌려준다.
fn push_row<'a>(
    rows: &mut Vec<KindExp<'a>>,
    step: Option<&str>,
    kind: &str,
    want: Want<'a>,
) -> Result<(), &'static str> {
    if rows.len() >= MAX_KIND_ROWS {
        return Err(REASON_TOO_MANY);
    }
    let (id, key) = match step {
        Some(s) => (pair_id(s, kind), format!("{s} · {kind}")),
        None => (
            format!("\0{}", rows.len()),
            format!("{UNREAD_STEP} · {kind}"),
        ),
    };
    rows.push(KindExp { id, key, want });
    Ok(())
}

/// 리포트가 기다리는 줄들(스텝 순서대로). 키를 가진 스텝이 없으면 None.
fn expected_rows(report: &Value) -> Result<Option<Vec<KindExp<'_>>>, &'static str> {
    if !kinds_wanted(report) {
        return Ok(None);
    }
    let steps = report
        .get("steps")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    if steps.len() > MAX_REPORT_STEPS {
        return Err(REPORT_STEPS_TOO_MANY);
    }
    let mut rows: Vec<KindExp<'_>> = Vec::new();
    for s in steps {
        let step = s.get("step_id").and_then(Value::as_str);
        match s.get("failure_kinds") {
            None => match s.get("error_count").and_then(Value::as_u64) {
                Some(0) => {}
                Some(_) => push_row(&mut rows, step, NOT_RECORDED, Want::NotRecorded)?,
                None => push_row(&mut rows, step, NOT_RECORDED, Want::Unreadable)?,
            },
            Some(Value::Object(kinds)) => {
                for (kind, count) in kinds {
                    push_row(&mut rows, step, kind, Want::Count(count))?;
                }
            }
            Some(_) => return Err(REASON_UNREADABLE),
        }
    }
    Ok(Some(rows))
}

/// 머리 줄이 기다리는 칸들(칸 이름 = 기다리는 글자).
fn header_exp(columns: &'static [&'static str], text: fn(&str) -> String) -> ExpRow {
    ExpRow {
        key: HEADER_ROW.to_string(),
        cells: columns.iter().map(|c| exp_cell(c, Some(text(c)))).collect(),
        dup: false,
    }
}

/// CSV의 실패 종류 묶음(머리 첫 두 칸이 `step_id`·`failure_kind`인 블록)을 맞댄다.
/// 리포트에 키를 가진 스텝이 없으면 None — 그때 파일의 블록은 스텝 표 묶음이 모르는 줄로 센다.
pub(crate) fn csv_kinds_bundle(
    block: Option<&[Vec<String>]>,
    report: &Value,
    basis: &'static str,
    keep: bool,
    budget: &Budget,
) -> Option<(Item, Vec<CellCheck>)> {
    let exp = match expected_rows(report) {
        Ok(None) => return None,
        Ok(Some(exp)) => exp,
        Err(reason) => {
            let item = no_rows_item("CSV", basis, BUNDLE_FAILURE_KINDS, reason);
            return Some((item, Vec::new()));
        }
    };
    let mut rows = Vec::new();
    let mut index = HashMap::new();
    for e in &exp {
        let cells = vec![exp_cell(COUNT, e.csv_want())];
        push_exp_row_id(&mut rows, &mut index, e.id.clone(), e.key.clone(), cells);
    }
    let mut b = Bundle::new("csv", BUNDLE_FAILURE_KINDS, basis, keep, budget);
    let Some((head, body)) = block.and_then(<[Vec<String>]>::split_first) else {
        let mut all = vec![header_exp(&CSV_COLUMNS, str::to_string)];
        all.extend(rows);
        b.missing_rows(|| format!("{BUNDLE_FAILURE_KINDS}: 파일에 없음"), &all);
        return Some(b.finish());
    };
    for (i, column) in CSV_COLUMNS.iter().enumerate() {
        b.cell(
            HEADER_ROW,
            column,
            head.get(i).map(String::as_str),
            Some(column),
        );
    }
    let idx = analyze_header(&mut b, head, &CSV_COLUMNS, &[]);
    let mut seen = vec![false; rows.len()];
    for row in body {
        let pair = lookup(&idx, row, "step_id").zip(lookup(&idx, row, "failure_kind"));
        let found = pair.and_then(|(s, k)| index.get(&pair_id(s, k)).copied());
        let name = match pair {
            Some((s, k)) => format!("{s} · {k}"),
            None => UNREAD_ROW.to_string(),
        };
        let Some(i) = found else {
            b.extra(&name, || format!("{}: 리포트에 없는 줄", clip_text(&name)));
            continue;
        };
        let (Some(exp), Some(done)) = (rows.get(i), seen.get_mut(i)) else {
            continue;
        };
        if *done {
            b.extra(&name, || format!("{}: 같은 줄이 둘", clip_text(&name)));
            continue;
        }
        *done = true;
        if exp.dup {
            dup_report_row_with(&mut b, exp, &|column| {
                lookup(&idx, row, column).map(str::to_string)
            });
            continue;
        }
        for c in &exp.cells {
            b.cell(
                &exp.key,
                c.column,
                lookup(&idx, row, c.column),
                c.want.as_deref(),
            );
        }
        if row.len() > head.len() {
            b.extra(&exp.key, || format!("{}: 남는 칸", clip_text(&exp.key)));
        }
    }
    report_missing(&mut b, &rows, &seen);
    Some(b.finish())
}

/// XLSX `FailureKinds` 시트를 맞댄다. 리포트에 키를 가진 스텝이 없으면 None
/// — 그때 시트의 있고 없음은 「시트 구성」이 본다.
pub(crate) fn xlsx_kinds_bundle(
    book: &XBook,
    report: &Value,
    basis: &'static str,
    keep: bool,
    budget: &Budget,
) -> Option<(Item, Vec<CellCheck>)> {
    let exp = match expected_rows(report) {
        Ok(None) => return None,
        Ok(Some(exp)) => exp,
        Err(reason) => {
            let item = no_rows_item("XLSX", basis, BUNDLE_X_FAILURE_KINDS, reason);
            return Some((item, Vec::new()));
        }
    };
    let mut table = ExpTable::default();
    for e in &exp {
        table.push(
            e.id.clone(),
            e.key.clone(),
            vec![exp_cell(COUNT, e.xlsx_want())],
        );
    }
    let quoted = |c: &str| format!("\"{c}\"");
    let mut b = Bundle::new("xlsx", BUNDLE_X_FAILURE_KINDS, basis, keep, budget);
    match book.sheets.get(KINDS_SHEET) {
        None => {
            let mut all = vec![header_exp(&XLSX_COLUMNS, |c| format!("\"{c}\""))];
            all.extend(table.rows);
            sheet_missing(&mut b, KINDS_SHEET, &all);
        }
        Some(sheet) => {
            let rows = sheet_rows(sheet);
            let header = rows.first().filter(|r| r.n == 0);
            for (i, column) in XLSX_COLUMNS.iter().enumerate() {
                let got = cell_text(header.and_then(|h| h.get(i as u32)));
                b.cell(HEADER_ROW, column, Some(&got), Some(&quoted(column)));
            }
            let body = &rows[usize::from(header.is_some())..];
            let spec = TableSpec::new(
                &XLSX_COLUMNS,
                KeyRule::Pair("step_id", "failure_kind", UNREAD_ROW),
                &table,
            );
            compare_table_with(&mut b, header, body, &table.rows, &spec);
            add_stray(&mut b, sheet);
        }
    }
    Some(b.finish())
}
