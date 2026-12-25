//! 진단 내보내기 파일(진단 CSV·XLSX `Insights` 시트, run 하나짜리와 비교용)을 리포트의 `insights`와
//! 순서대로 맞댄다.

use serde_json::Value;

use crate::compare::{Item, SecondFrame};
use crate::exports::{
    BUNDLE_CONNECTION, BUNDLE_LATENCY_BASIS, Budget, Bundle, CONNECTION_ROWS, CellCheck, Compared,
    ExpCell, ExpRow, MAX_REPORT_STEPS, analyze_header, clip_text, compare_connection,
    compare_latency, connection_want, exp_cell, file_label, is_connection_block, lookup,
    no_rows_item,
};
use crate::exports_compare::{connection_cells, latency_text, masked, run_shape_item};
use crate::exports_compare_xlsx::{x_file_tag, xlsx_label};
use crate::exports_xlsx::{
    BLANK, add_stray, cell_text, float_text, guard_ranges, guard_ranges_of, headless_cells,
    hide_times, int_text, sheet_missing, sheet_rows, uint_text, xlsx_header_index,
};
use crate::xlsx_read::{XBook, XCell};

/// XLSX 글자 칸 하나가 담는 글자 수의 상한.
const XLSX_TEXT_CHARS: usize = 32_767;

/// 진단 칸 23개의 이름과 순서(검증 도구의 자기 상수).
pub const INSIGHT_COLUMNS: [&str; 23] = [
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
    "attempted_per_sec",
    "sent_ratio",
];

pub const BUNDLE_INSIGHT_ROWS: &str = "진단 줄";
pub const BUNDLE_X_INSIGHTS: &str = "진단 시트";
pub const INSIGHTS_CSV_TAG: &str = "insights-csv";
pub const COMPARE_INSIGHTS_TAG: &str = "비교 진단 CSV";

pub(crate) const REASON_NO_INSIGHTS: &str = "리포트에 진단 목록이 없음";
pub(crate) const REASON_TOO_MANY_INSIGHTS: &str = "리포트의 진단이 너무 많음";
pub(crate) const UNKNOWN_RUN_ROW: &str = "어느 run의 id와도 같지 않은 run_id";

const RUN_ID: &str = "run_id";
const LATENCY_BASIS: &str = "latency_basis";
const LATENCY_COLUMNS: [&str; 2] = [RUN_ID, LATENCY_BASIS];

#[derive(Clone, Copy)]
enum Kind {
    Text,
    GuardedText,
    Float,
    Uint,
    Int,
}

const KINDS: [Kind; 23] = [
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
    Kind::Float,
    Kind::Float,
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

fn xlsx_text(kind: Kind, v: &Value) -> Option<String> {
    match kind {
        Kind::Text | Kind::GuardedText => v.as_str().map(|s| {
            if s.is_empty() {
                BLANK.to_string()
            } else {
                let cut: String = s.chars().take(XLSX_TEXT_CHARS).collect();
                format!("\"{cut}\"")
            }
        }),
        Kind::Float => v.as_f64().filter(|x| x.is_finite()).map(float_text),
        Kind::Uint => uint_text(Some(v)),
        Kind::Int => int_text(Some(v)),
    }
}

/// 기대 글자를 만드는 법: 칸 값 → 글자, 키가 없을 때의 글자.
struct Form {
    text: fn(Kind, &Value) -> Option<String>,
    absent: &'static str,
}

const CSV_FORM: Form = Form {
    text: csv_text,
    absent: "",
};

const XLSX_FORM: Form = Form {
    text: xlsx_text,
    absent: BLANK,
};

/// 진단 하나의 기대 글자 23칸.
fn insight_cells(insight: &Value, form: &Form) -> Vec<ExpCell> {
    INSIGHT_COLUMNS
        .iter()
        .zip(KINDS)
        .map(|(&column, kind)| {
            let want = match insight.as_object() {
                None => None,
                Some(obj) => match obj.get(column) {
                    None => Some(form.absent.to_string()),
                    Some(v) => (form.text)(kind, v),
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

/// 여러 run(`ids`)을 다룰 때 줄 이름 앞에 붙는 `run N · `. 한 run만 다루면(`ids`가 빔) 붙이지 않는다.
fn run_prefix(ids: &[String], k: usize) -> String {
    if ids.is_empty() {
        String::new()
    } else {
        format!("run {} · ", k + 1)
    }
}

/// run 하나의 기대 줄들. `run` = (run 자리, run id)면 줄 이름 앞에 `run N · `, 맨 앞 칸에 `run_id`를 둔다.
fn expected_rows(list: &[Value], form: &Form, run: Option<(usize, &str)>) -> Vec<ExpRow> {
    list.iter()
        .enumerate()
        .map(|(i, ins)| {
            let mut cells = insight_cells(ins, form);
            let mut key = insight_row_name(i + 1, ins);
            if let Some((k, id)) = run {
                key = format!("run {} · {key}", k + 1);
                let id_cell = (form.text)(Kind::Text, &Value::String(id.to_string()));
                cells.insert(0, exp_cell(RUN_ID, id_cell));
            }
            ExpRow {
                key,
                cells,
                dup: false,
            }
        })
        .collect()
}

/// 비교에서 run마다 읽은 진단 목록. 목록이 없는 run이 하나라도 있으면 그 사유가 먼저, 아니면 너무 긴 목록의 사유.
fn compare_lists(reports: &[Value]) -> Result<Vec<&[Value]>, &'static str> {
    let lists: Vec<_> = reports.iter().map(insight_list).collect();
    if lists.contains(&Err(REASON_NO_INSIGHTS)) {
        return Err(REASON_NO_INSIGHTS);
    }
    lists.into_iter().collect()
}

fn compare_exps(lists: &[&[Value]], ids: &[String], form: &Form) -> Vec<Vec<ExpRow>> {
    lists
        .iter()
        .zip(ids)
        .enumerate()
        .map(|(k, (list, id))| expected_rows(list, form, Some((k, id))))
        .collect()
}

fn compare_columns() -> Vec<&'static str> {
    std::iter::once(RUN_ID).chain(INSIGHT_COLUMNS).collect()
}

/// 보이는 글자(run id를 가린)로 바꾼 기대 줄.
fn shown_row(row: &ExpRow, ids: &[String]) -> ExpRow {
    ExpRow {
        key: masked(&row.key, ids).into_owned(),
        cells: row
            .cells
            .iter()
            .map(|c| {
                let want = c.want.as_deref().map(|w| masked(w, ids).into_owned());
                exp_cell(c.column, want)
            })
            .collect(),
        dup: false,
    }
}

/// 비교 진단 CSV의 연결 방식 블록 머리글.
fn connection_columns() -> [&'static str; 3] {
    let [mode, opened] = CONNECTION_ROWS;
    [RUN_ID, mode, opened]
}

/// 파일에 통째로 없는 기대 줄 하나.
fn missing_row(b: &mut Bundle<'_>, ids: &[String], row: &ExpRow) {
    let shown = shown_row(row, ids);
    b.missing_rows(
        || format!("{}: 파일에 없는 줄", clip_text(&shown.key)),
        std::slice::from_ref(&shown),
    );
}

/// 기대 줄의 칸을 맞댄다. `got_of`가 칸 이름으로 파일의 글자를 찾는다.
/// 같은지는 가리기 전 글자로 보고 보이는 글자만 `ids`로 가린다.
fn put_cells<G: AsRef<str>>(
    b: &mut Bundle<'_>,
    ids: &[String],
    exp: &ExpRow,
    got_of: impl Fn(&str) -> Option<G>,
) {
    let key = masked(&exp.key, ids);
    for c in &exp.cells {
        let got = got_of(c.column);
        let got = got.as_ref().map(AsRef::as_ref);
        let want = c.want.as_deref();
        let same = matches!((got, want), (Some(g), Some(w)) if g == w);
        let shown_got = got.map(|g| masked(g, ids));
        let shown_want = want.map(|w| masked(w, ids));
        b.cell_shown(
            &key,
            c.column,
            same,
            shown_got.as_deref(),
            shown_want.as_deref(),
        );
    }
}

/// 머리글 이름마다 「있음」을 기다리는 `머리글` 줄.
fn header_exp(columns: &[&'static str]) -> ExpRow {
    ExpRow {
        key: "머리글".to_string(),
        cells: columns
            .iter()
            .map(|&n| exp_cell(n, Some("있음".to_string())))
            .collect(),
        dup: false,
    }
}

/// 머리글 이름마다 「있음」·「없음」 한 칸.
fn header_cells(b: &mut Bundle<'_>, columns: &[&str], has: impl Fn(&str) -> bool) {
    for &name in columns {
        let present = if has(name) { "있음" } else { "없음" };
        b.cell("머리글", name, Some(present), Some("있음"));
    }
}

/// 본문 줄을 run마다 나눈다: `run_of`가 읽은 `run_id`가 글자까지 같은 run의 줄이다. 어느 run도 아닌 줄은 개수만 센다.
/// `ids`가 비면(한 run만 다룸) 모든 줄이 한 모음이다.
fn split_rows<'r, R>(
    body: &'r [R],
    ids: &[String],
    run_of: impl Fn(&R) -> Option<&str>,
) -> (Vec<Vec<&'r R>>, u64) {
    if ids.is_empty() {
        return (vec![body.iter().collect()], 0);
    }
    let mut groups: Vec<Vec<&R>> = vec![Vec::new(); ids.len()];
    let mut unknown = 0;
    for row in body {
        let slot = run_of(row).and_then(|v| ids.iter().position(|id| id == v));
        match slot.and_then(|k| groups.get_mut(k)) {
            Some(g) => g.push(row),
            None => unknown += 1,
        }
    }
    (groups, unknown)
}

/// run마다 기대 줄과 파일의 줄을 순서대로 짝짓는다. 모자라면 없는 줄, 남으면 남는 줄,
/// 어느 run의 줄도 아닌 줄은 고정 글자의 남는 줄이다.
fn pair_runs<R>(
    b: &mut Bundle<'_>,
    ids: &[String],
    exps: &[Vec<ExpRow>],
    (groups, unknown): (Vec<Vec<&R>>, u64),
    mut put: impl FnMut(&mut Bundle<'_>, &ExpRow, &R),
) {
    for (k, (exp, rows)) in exps.iter().zip(&groups).enumerate() {
        for (i, row_exp) in exp.iter().enumerate() {
            match rows.get(i) {
                Some(row) => put(b, row_exp, row),
                None => missing_row(b, ids, row_exp),
            }
        }
        let prefix = run_prefix(ids, k);
        for n in exp.len()..rows.len() {
            let name = format!("{prefix}진단 {}", n + 1);
            b.extra(&name, || format!("{name}: 리포트에 없는 줄"));
        }
    }
    for _ in 0..unknown {
        b.extra(UNKNOWN_RUN_ROW, || UNKNOWN_RUN_ROW.to_string());
    }
}

/// CSV를 빈 줄로 나눈 블록들: 첫 블록의 머리글·본문, 뒤 블록들.
type CsvBlocks<'a> = (&'a [String], &'a [Vec<String>], TailBlocks<'a>);

/// 첫 블록 뒤의 블록들.
type TailBlocks<'a> = Vec<&'a [Vec<String>]>;

fn csv_blocks(rows: &[Vec<String>]) -> CsvBlocks<'_> {
    let mut blocks = rows.split(|r| r.is_empty()).filter(|b| !b.is_empty());
    let (head, body) = blocks
        .next()
        .and_then(|b| b.split_first())
        .map_or((&[][..], &[][..]), |(h, rest)| (h.as_slice(), rest));
    (head, body, blocks.collect())
}

/// 뒤 블록 가운데 `wanted`일 때 `is_wanted`인 첫 블록과, 나머지 블록들.
fn split_tail<'a>(
    later: &[&'a [Vec<String>]],
    wanted: bool,
    is_wanted: impl Fn(&[Vec<String>]) -> bool,
) -> (Option<&'a [Vec<String>]>, TailBlocks<'a>) {
    let mut found = None;
    let mut rest = Vec::new();
    for &blk in later {
        if wanted && found.is_none() && is_wanted(blk) {
            found = Some(blk);
        } else {
            rest.push(blk);
        }
    }
    (found, rest)
}

fn block_rows<'a>(blocks: &[&'a [Vec<String>]]) -> Vec<&'a [String]> {
    blocks
        .iter()
        .flat_map(|blk| blk.iter().map(Vec::as_slice))
        .collect()
}

/// 진단 줄 묶음: 머리글을 세고, 본문을 run마다 짝짓고, 뒤 블록의 줄은 모르는 줄로 센다.
fn csv_rows_bundle(
    mut b: Bundle<'_>,
    ids: &[String],
    columns: &[&str],
    exps: &[Vec<ExpRow>],
    (head, body): (&[String], &[Vec<String>]),
    tail_rows: &[&[String]],
) -> (Item, Vec<CellCheck>) {
    let idx = analyze_header(&mut b, head, columns, ids);
    header_cells(&mut b, columns, |n| idx.contains_key(n));
    let groups = split_rows(body, ids, |r| lookup(&idx, r, RUN_ID));
    pair_runs(&mut b, ids, exps, groups, |b, exp, row| {
        put_cells(b, ids, exp, |c| lookup(&idx, row, c));
        if row.len() > head.len() {
            let key = masked(&exp.key, ids);
            b.extra(&key, || format!("{}: 남는 칸", clip_text(&key)));
        }
    });
    for row in tail_rows {
        let raw = row.first().map_or("", String::as_str);
        let shown = masked(raw, ids);
        let first = if shown != raw && !ids.iter().any(|id| id == raw) {
            std::borrow::Cow::Borrowed(UNKNOWN_RUN_ROW)
        } else {
            shown
        };
        b.extra(&first, || format!("모르는 줄: {}", clip_text(&first)));
    }
    b.finish()
}

/// `Insights` 시트를 맞댄다. 시트가 통째로 없으면 기다린 칸이 모두 어긋난다.
fn xlsx_insights_bundle(
    mut b: Bundle<'_>,
    book: &XBook,
    ids: &[String],
    columns: &[&'static str],
    exps: &[Vec<ExpRow>],
) -> (Item, Vec<CellCheck>) {
    match book.sheets.get("Insights") {
        None => {
            let mut all = vec![header_exp(columns)];
            all.extend(exps.iter().flatten().map(|r| shown_row(r, ids)));
            sheet_missing(&mut b, "Insights", &all);
        }
        Some(sheet) => {
            let rows = sheet_rows(sheet);
            let header = rows.first().filter(|r| r.n == 0);
            let body = &rows[usize::from(header.is_some())..];
            let idx = xlsx_header_index(&mut b, header, columns, false, ids);
            header_cells(&mut b, columns, |n| idx.contains_key(n));
            let groups = split_rows(body, ids, |row| {
                match idx.get(RUN_ID).and_then(|&c| row.get(c)) {
                    Some(XCell::Text(s)) => Some(s.as_str()),
                    _ => None,
                }
            });
            pair_runs(&mut b, ids, exps, groups, |b, exp, row| {
                put_cells(b, ids, exp, |c| {
                    idx.get(c).map(|&col| cell_text(row.get(col)))
                });
                headless_cells(b, row, header, &masked(&exp.key, ids));
            });
            add_stray(&mut b, sheet);
        }
    }
    b.finish()
}

/// XLSX `Insights` 시트를 리포트의 진단과 순서대로 맞댄다. 진단이 없으면 줄을 만들지 않는다.
pub(crate) fn insights_sheet_bundle(
    book: &XBook,
    report: &Value,
    basis: &'static str,
    keep: bool,
    budget: &Budget,
) -> Option<(Item, Vec<CellCheck>)> {
    let list = match insight_list(report) {
        Ok(list) => list,
        Err(reason) => {
            return Some((
                no_rows_item("XLSX", basis, BUNDLE_X_INSIGHTS, reason),
                Vec::new(),
            ));
        }
    };
    if list.is_empty() {
        return None;
    }
    let b = Bundle::new("xlsx", BUNDLE_X_INSIGHTS, basis, keep, budget);
    let exps = [expected_rows(list, &XLSX_FORM, None)];
    Some(xlsx_insights_bundle(b, book, &[], &INSIGHT_COLUMNS, &exps))
}

/// 비교 XLSX의 `Insights` 시트를 run마다의 리포트 진단과 맞댄다. run 가운데 하나라도 목록을 읽지 못하면
/// 사유가 붙은 한 줄이고, 모든 run의 진단이 비면 줄을 만들지 않는다.
pub(crate) fn compare_insights_sheet_bundle(
    book: &XBook,
    reports: &[Value],
    run_ids: &[String],
    base: usize,
    keep: bool,
    budget: &Budget,
) -> Option<(Item, Vec<CellCheck>)> {
    let lists = match compare_lists(reports) {
        Ok(lists) => lists,
        Err(reason) => {
            let item = no_rows_item(x_file_tag(base), "", BUNDLE_X_INSIGHTS, reason);
            return Some((item, Vec::new()));
        }
    };
    if lists.iter().all(|l| l.is_empty()) {
        return None;
    }
    let b = Bundle::with_label(
        x_file_tag(base),
        BUNDLE_X_INSIGHTS,
        "",
        xlsx_label(base, BUNDLE_X_INSIGHTS),
        keep,
        budget,
    );
    let exps = compare_exps(&lists, run_ids, &XLSX_FORM);
    Some(xlsx_insights_bundle(
        b,
        book,
        run_ids,
        &compare_columns(),
        &exps,
    ))
}

/// 내보낸 진단 CSV(줄·칸으로 읽은 것)를 리포트의 진단과 순서대로 맞댄다.
pub fn compare_insights_csv(
    rows: &[Vec<String>],
    report: &Value,
    basis: &'static str,
    frame: Option<&SecondFrame>,
    keep_checks: bool,
) -> Compared {
    let (head, body, later) = csv_blocks(rows);
    let latency_want = report
        .get("latency_basis")
        .filter(|v| !v.is_null())
        .map(|l| l.get("selected").and_then(Value::as_str));
    let is_latency = |blk: &[Vec<String>]| {
        blk.len() == 1
            && blk.first().and_then(|r| r.first()).map(String::as_str) == Some(LATENCY_BASIS)
    };
    let (latency_block, rest) = split_tail(&later, latency_want.is_some(), is_latency);
    let latency_row = latency_block.and_then(|blk| blk.first()).map(Vec::as_slice);
    let connection = connection_want(report);
    let (connection_block, rest) = split_tail(&rest, connection.is_some(), is_connection_block);
    let tail_rows = block_rows(&rest);

    let budget = Budget::new();
    let mut items = Vec::new();
    let mut checks = Vec::new();
    match insight_list(report) {
        Ok(list) => {
            let b = Bundle::with_label(
                INSIGHTS_CSV_TAG,
                BUNDLE_INSIGHT_ROWS,
                basis,
                file_label(basis, "진단 CSV", BUNDLE_INSIGHT_ROWS),
                keep_checks,
                &budget,
            );
            let exps = [expected_rows(list, &CSV_FORM, None)];
            let (item, c) =
                csv_rows_bundle(b, &[], &INSIGHT_COLUMNS, &exps, (head, body), &tail_rows);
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
    if let Some(want) = &connection {
        let mut b = Bundle::with_label(
            INSIGHTS_CSV_TAG,
            BUNDLE_CONNECTION,
            basis,
            file_label(basis, "진단 CSV", BUNDLE_CONNECTION),
            keep_checks,
            &budget,
        );
        compare_connection(&mut b, connection_block, want);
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

/// run마다 한 줄인 뒤 블록: 머리글 칸과 run마다의 줄을 `run_id`로 짝지어 맞댄다.
/// `columns`의 첫 칸은 `run_id`이고, `values`는 run마다 나머지 칸의 기대 글자다.
fn compare_run_block(
    b: &mut Bundle<'_>,
    ids: &[String],
    columns: &[&'static str],
    values: Vec<Vec<Option<String>>>,
    block: Option<&[Vec<String>]>,
) {
    let run_exps: Vec<ExpRow> = ids
        .iter()
        .zip(values)
        .enumerate()
        .map(|(k, (id, values))| ExpRow {
            key: format!("run {}", k + 1),
            cells: std::iter::once(Some(id.clone()))
                .chain(values)
                .zip(columns)
                .map(|(want, &column)| exp_cell(column, want))
                .collect(),
            dup: false,
        })
        .collect();
    let Some(block) = block else {
        missing_row(b, ids, &header_exp(columns));
        for exp in &run_exps {
            missing_row(b, ids, exp);
        }
        return;
    };
    header_cells(b, columns, |_| true);
    let mut found = vec![false; ids.len()];
    for row in block.iter().skip(1) {
        let slot = row
            .first()
            .and_then(|v| ids.iter().position(|id| id == v))
            .and_then(|k| Some((k, run_exps.get(k)?)));
        let Some((k, exp)) = slot else {
            b.extra(UNKNOWN_RUN_ROW, || UNKNOWN_RUN_ROW.to_string());
            continue;
        };
        if std::mem::replace(&mut found[k], true) {
            b.extra(&exp.key, || format!("{}: 같은 run의 줄이 둘", exp.key));
            continue;
        }
        put_cells(b, ids, exp, |c| {
            let at = columns.iter().position(|&name| name == c)?;
            row.get(at).map(String::as_str)
        });
        if row.len() > columns.len() {
            b.extra(&exp.key, || format!("{}: 남는 칸", exp.key));
        }
    }
    for (exp, _) in run_exps.iter().zip(&found).filter(|(_, done)| !**done) {
        missing_row(b, ids, exp);
    }
}

/// 내보낸 비교 진단 CSV(줄·칸으로 읽은 것)를 run마다의 리포트 진단과 맞댄다.
/// `reports`·`run_ids`는 만든 순서(길이 2..=`MAX_RUNS`, 같아야 한다).
pub fn compare_compare_insights_csv(
    rows: &[Vec<String>],
    reports: &[Value],
    run_ids: &[String],
    keep_checks: bool,
) -> Compared {
    if let Some(item) = run_shape_item(reports, run_ids, 0, || {
        format!("{COMPARE_INSIGHTS_TAG} · run 구성이 맞지 않음")
    }) {
        return Compared {
            items: vec![item],
            checks: Vec::new(),
            dropped: 0,
        };
    }
    let (head, body, later) = csv_blocks(rows);
    let wanted = reports
        .iter()
        .any(|r| r.get("latency_basis").is_some_and(Value::is_object));
    let is_latency = |blk: &[Vec<String>]| {
        blk.first()
            .is_some_and(|r| r.iter().map(String::as_str).eq(LATENCY_COLUMNS))
    };
    let (latency_block, rest) = split_tail(&later, wanted, is_latency);
    let connection_wanted = reports.iter().any(|r| connection_want(r).is_some());
    let is_connections = |blk: &[Vec<String>]| {
        blk.first()
            .is_some_and(|r| r.iter().map(String::as_str).eq(connection_columns()))
    };
    let (connection_block, rest) = split_tail(&rest, connection_wanted, is_connections);
    let tail_rows = block_rows(&rest);

    let budget = Budget::new();
    let make = |name: &'static str| {
        Bundle::with_label(
            COMPARE_INSIGHTS_TAG,
            name,
            "",
            format!("{COMPARE_INSIGHTS_TAG} · {name}"),
            keep_checks,
            &budget,
        )
    };
    let mut items = Vec::new();
    let mut checks = Vec::new();
    match compare_lists(reports) {
        Ok(lists) => {
            let exps = compare_exps(&lists, run_ids, &CSV_FORM);
            let (item, c) = csv_rows_bundle(
                make(BUNDLE_INSIGHT_ROWS),
                run_ids,
                &compare_columns(),
                &exps,
                (head, body),
                &tail_rows,
            );
            items.push(item);
            checks.extend(c);
        }
        Err(reason) => items.push(no_rows_item(
            COMPARE_INSIGHTS_TAG,
            "",
            BUNDLE_INSIGHT_ROWS,
            reason,
        )),
    }
    if wanted {
        let mut b = make(BUNDLE_LATENCY_BASIS);
        let values = reports.iter().map(|r| vec![latency_text(r)]).collect();
        compare_run_block(&mut b, run_ids, &LATENCY_COLUMNS, values, latency_block);
        let (item, c) = b.finish();
        items.push(item);
        checks.extend(c);
    }
    if connection_wanted {
        let mut b = make(BUNDLE_CONNECTION);
        let values = reports
            .iter()
            .map(|r| connection_cells(r).to_vec())
            .collect();
        compare_run_block(
            &mut b,
            run_ids,
            &connection_columns(),
            values,
            connection_block,
        );
        let (item, c) = b.finish();
        items.push(item);
        checks.extend(c);
    }
    hide_times(&mut items, &mut checks, &guard_ranges_of(reports));
    Compared {
        items,
        checks,
        dropped: budget.dropped(),
    }
}
