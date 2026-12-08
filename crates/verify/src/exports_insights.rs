//! 진단 내보내기 파일(run 하나의 CSV)을 리포트의 `insights`와 순서대로 맞댄다.

use serde_json::Value;

use crate::compare::SecondFrame;
use crate::exports::{
    BUNDLE_LATENCY_BASIS, Budget, Bundle, CellCheck, Compared, ExpCell, ExpRow, MAX_REPORT_STEPS,
    analyze_header, clip_text, compare_latency, exp_cell, file_label, lookup, no_rows_item,
};
use crate::exports_xlsx::{guard_ranges, hide_times};

/// 진단 칸 21개의 이름과 순서(검증 도구의 자기 상수).
pub const INSIGHT_COLUMNS: [&str; 21] = [
    "kind",
    "severity",
    "step_id",
    "metric",
    "value",
    "pct",
    "count",
    "status_class",
    "window_seconds",
    "recommended",
    "cause",
    "recommended_workers",
    "onset_second",
    "achieved_per_sec",
    "target_per_sec",
    "runner_up_ms",
    "error_kind",
    "typical_in_flight",
    "max_in_flight",
    "drop_seconds",
    "measured_seconds",
];

pub const BUNDLE_INSIGHT_ROWS: &str = "진단 줄";
pub const BUNDLE_X_INSIGHTS: &str = "진단 시트";
pub const INSIGHTS_CSV_TAG: &str = "insights-csv";

pub(crate) const REASON_NO_INSIGHTS: &str = "리포트에 진단 목록이 없음";
pub(crate) const REASON_TOO_MANY_INSIGHTS: &str = "리포트의 진단이 너무 많음";

#[derive(Clone, Copy)]
enum Kind {
    Text,
    GuardedText,
    Float,
    Uint,
    Int,
}

const KINDS: [Kind; 21] = [
    Kind::Text,
    Kind::Text,
    Kind::GuardedText,
    Kind::Text,
    Kind::Float,
    Kind::Float,
    Kind::Uint,
    Kind::Text,
    Kind::Int,
    Kind::Float,
    Kind::Text,
    Kind::Float,
    Kind::Int,
    Kind::Float,
    Kind::Float,
    Kind::Float,
    Kind::GuardedText,
    Kind::Uint,
    Kind::Uint,
    Kind::Uint,
    Kind::Uint,
];

/// 리포트의 진단 목록. 배열이 아니거나 너무 길면 사유를 돌려준다.
pub(crate) fn insight_list(report: &Value) -> Result<&[Value], &'static str> {
    let list = report
        .get("insights")
        .and_then(Value::as_array)
        .ok_or(REASON_NO_INSIGHTS)?;
    if list.len() > MAX_REPORT_STEPS {
        return Err(REASON_TOO_MANY_INSIGHTS);
    }
    Ok(list)
}

fn csv_guarded(s: &str) -> String {
    if s.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{s}")
    } else {
        s.to_string()
    }
}

fn csv_text(kind: Kind, v: &Value) -> Option<String> {
    match kind {
        Kind::Text => v.as_str().map(str::to_string),
        Kind::GuardedText => v.as_str().map(csv_guarded),
        Kind::Float => v.as_f64().filter(|x| x.is_finite()).map(|x| format!("{x}")),
        Kind::Uint => v.as_u64().map(|n| n.to_string()),
        Kind::Int => v.as_i64().map(|n| n.to_string()),
    }
}

/// 진단 하나의 CSV 기대 글자 21칸.
pub(crate) fn insight_csv_cells(insight: &Value) -> Vec<ExpCell> {
    INSIGHT_COLUMNS
        .iter()
        .zip(KINDS)
        .map(|(&column, kind)| {
            let want = match insight.as_object() {
                None => None,
                Some(obj) => match obj.get(column) {
                    None => Some(String::new()),
                    Some(v) => csv_text(kind, v),
                },
            };
            exp_cell(column, want)
        })
        .collect()
}

/// `진단 N · <kind>`, kind를 글자로 읽지 못하면 `진단 N`.
pub(crate) fn insight_row_name(n: usize, insight: &Value) -> String {
    match insight.get("kind").and_then(Value::as_str) {
        Some(kind) => format!("진단 {n} · {kind}"),
        None => format!("진단 {n}"),
    }
}

fn expected_rows(list: &[Value]) -> Vec<ExpRow> {
    list.iter()
        .enumerate()
        .map(|(i, ins)| ExpRow {
            key: insight_row_name(i + 1, ins),
            cells: insight_csv_cells(ins),
            dup: false,
        })
        .collect()
}

fn insight_rows_bundle(
    budget: &Budget,
    basis: &'static str,
    keep_checks: bool,
    exp: &[ExpRow],
    head: &[String],
    body: &[Vec<String>],
    tail_rows: &[&[String]],
) -> (crate::compare::Item, Vec<CellCheck>) {
    let mut b = Bundle::with_label(
        INSIGHTS_CSV_TAG,
        BUNDLE_INSIGHT_ROWS,
        basis,
        file_label(basis, "진단 CSV", BUNDLE_INSIGHT_ROWS),
        keep_checks,
        budget,
    );
    let idx = analyze_header(&mut b, head, &INSIGHT_COLUMNS);
    for name in INSIGHT_COLUMNS {
        let present = if idx.contains_key(name) {
            "있음"
        } else {
            "없음"
        };
        b.cell("머리글", name, Some(present), Some("있음"));
    }
    for (i, row_exp) in exp.iter().enumerate() {
        match body.get(i) {
            Some(row) => {
                for c in &row_exp.cells {
                    b.cell(
                        &row_exp.key,
                        c.column,
                        lookup(&idx, row, c.column),
                        c.want.as_deref(),
                    );
                }
                if row.len() > head.len() {
                    b.extra(&row_exp.key, || {
                        format!("{}: 남는 칸", clip_text(&row_exp.key))
                    });
                }
            }
            None => b.missing_rows(
                || format!("{}: 파일에 없는 줄", clip_text(&row_exp.key)),
                std::slice::from_ref(row_exp),
            ),
        }
    }
    for n in exp.len()..body.len() {
        let name = format!("진단 {}", n + 1);
        b.extra(&name, || format!("{}: 리포트에 없는 줄", name));
    }
    for row in tail_rows {
        let first = row.first().map_or("", String::as_str);
        b.extra(first, || format!("모르는 줄: {}", clip_text(first)));
    }
    b.finish()
}

/// 내보낸 진단 CSV(줄·칸으로 읽은 것)를 리포트의 진단과 순서대로 맞댄다.
pub fn compare_insights_csv(
    rows: &[Vec<String>],
    report: &Value,
    basis: &'static str,
    frame: Option<&SecondFrame>,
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

    let latency_want = report
        .get("latency_basis")
        .filter(|v| v.is_object())
        .map(|l| l.get("selected").and_then(Value::as_str));

    let mut latency_row: Option<&[String]> = None;
    let mut tail_rows: Vec<&[String]> = Vec::new();
    for blk in blocks.iter().copied().skip(1) {
        let first = blk.first().and_then(|r| r.first()).map(String::as_str);
        if blk.len() == 1
            && first == Some("latency_basis")
            && latency_want.is_some()
            && latency_row.is_none()
        {
            latency_row = blk.first().map(Vec::as_slice);
        } else {
            tail_rows.extend(blk.iter().map(Vec::as_slice));
        }
    }

    let budget = Budget::new();
    let mut items = Vec::new();
    let mut checks = Vec::new();
    match insight_list(report) {
        Ok(list) => {
            let exp = expected_rows(list);
            let (item, c) =
                insight_rows_bundle(&budget, basis, keep_checks, &exp, head, body, &tail_rows);
            items.push(item);
            checks.extend(c);
        }
        Err(reason) => items.push(no_rows_item("진단 CSV", basis, BUNDLE_INSIGHT_ROWS, reason)),
    }
    if let Some(want) = latency_want {
        let mut b = Bundle::with_label(
            INSIGHTS_CSV_TAG,
            BUNDLE_LATENCY_BASIS,
            basis,
            file_label(basis, "진단 CSV", BUNDLE_LATENCY_BASIS),
            keep_checks,
            &budget,
        );
        compare_latency(&mut b, latency_row, want);
        let (item, c) = b.finish();
        items.push(item);
        checks.extend(c);
    }
    hide_times(&mut items, &mut checks, &guard_ranges(report, frame));
    Compared {
        items,
        checks,
        dropped: budget.dropped(),
    }
}
