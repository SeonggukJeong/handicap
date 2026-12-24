//! 비교 XLSX(`compare.xlsx`, 칸으로 읽은 것)를 run마다의 리포트 JSON과 맞댄다. 허용 폭이 없다 —
//! 값 칸은 비트까지, 변화 글자는 글자 하나까지 같아야 한다. 값과 변화율은 `exports_compare`가
//! 리포트에서 따로 계산한 것이고, 여기서는 그것을 XLSX 칸의 글자(`cell_text` 꼴)로 바꿔 맞댄다.

use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, HashSet};

use serde_json::Value;

use crate::compare::Item;
use crate::exports::{
    Budget, Bundle, CONNECTION_ROWS, CellCheck, Compared, ExpRow, REPORT_STEPS_TOO_MANY, clip_text,
    connection_want, exp_cell, no_rows_item, too_many_steps,
};
use crate::exports_compare::{
    Change, Dir, MAX_RUNS, REASON_NO_SUMMARY, REASON_STEP_ID_TOO_LONG, REASON_STEP_NO_ID, RUN_COLS,
    STEP_METRICS, SUMMARY_METRICS, Seen, Val, basis_text, change, count_of, has_long_step_id,
    has_setup, has_unnamed_step, id_index, indexed_step_val, is_object_in_all, latency_text,
    masked, run_shape_item, setup_val, step_ids, step_index, steps_reason, summary_val,
};
use crate::exports_insights::compare_insights_sheet_bundle;
use crate::exports_xlsx::{
    Row, add_stray, cell_text, guard_ranges_of, headless_cells, hide_times, int_text, masked_shown,
    sample_default_text, sheet_rows, str_text, uint_text,
};
use crate::xlsx_read::{XBook, XCell};

/// `CellCheck.file`에 싣는 글자(파일 종류 + 기준 run의 자리). 번호는 기준 run의 자리(0부터).
pub const X_FILE_TAGS: [&str; MAX_RUNS] = [
    "비교 XLSX(기준 run 1)",
    "비교 XLSX(기준 run 2)",
    "비교 XLSX(기준 run 3)",
];

pub const BUNDLE_X_SHEETS: &str = "시트 구성";
pub const BUNDLE_X_SUMMARY_VALUES: &str = "요약 시트의 run별 값";
pub const BUNDLE_X_SUMMARY_CHANGES: &str = "요약 시트의 변화 글자";
pub const BUNDLE_X_STEPS_VALUES: &str = "스텝 시트의 run별 값";
pub const BUNDLE_X_STEPS_CHANGES: &str = "스텝 시트의 변화 글자";
pub const BUNDLE_X_STATS_VALUES: &str = "스텝 통계 시트의 run별 값";
pub const BUNDLE_X_STATS_CHANGES: &str = "스텝 통계 시트의 변화 글자";
pub const BUNDLE_X_SETUP_VALUES: &str = "준비 스텝 시트의 run별 값";
pub const BUNDLE_X_SETUP_CHANGES: &str = "준비 스텝 시트의 변화 글자";
pub const BUNDLE_X_RUNS: &str = "run 목록 시트";

pub const COMPARE_KNOWN_SHEETS: [&str; 6] = [
    "Summary",
    "Steps",
    "Step stats",
    "Setup",
    "Runs",
    "Insights",
];

const SHEET_SUMMARY: &str = "Summary";
const SHEET_STEPS: &str = "Steps";
const SHEET_STATS: &str = "Step stats";
const SHEET_SETUP: &str = "Setup";
const SHEET_RUNS: &str = "Runs";
const SHEET_INSIGHTS: &str = "Insights";
const KEY_METRIC: &str = "metric";
const KEY_STEP: &str = "step_id";
const KEY_RUN: &str = "run_id";
const SUMMARY_KEYS: [&str; 1] = [KEY_METRIC];
const STEPS_KEYS: [&str; 1] = [KEY_STEP];
const STATS_KEYS: [&str; 2] = [KEY_STEP, KEY_METRIC];
const RUNS_KEYS: [&str; 1] = [KEY_RUN];
/// `Setup` 시트의 준비 수 줄: (줄 이름, `setup`의 칸).
const SETUP_COUNTS: [(&str, &str); 2] = [("setup_ok", "ok"), ("setup_failed", "failed")];
/// `Setup` 시트의 준비 스텝 줄: (줄 이름의 꼬리, 준비 스텝 줄의 칸).
const SETUP_STEP_FIELDS: [(&str, &str); 2] = [("p95_ms", "p95_ms"), ("error_count", "errors")];
/// 준비 스텝 `p95_ms`를 자르는 값(ms).
const SETUP_CAP_MS: u64 = 60_000;
const REASON_SETUP_NO_STEPS: &str = "리포트의 setup에 steps가 없음";
/// `Runs` 시트의 시각 칸 — 값을 적지 않고 「같음」 또는 차이만 적는다.
const RUNS_TIME_COLS: [&str; 2] = ["started_at", "ended_at"];
/// 시트 구성 묶음의 칸 이름.
const PRESENT_COLUMN: &str = "있음";
/// 스텝 시트의 값 칸이 싣는 지표.
const STEPS_METRIC: &str = "p95_ms";
/// 줄이 없는 시트에서 머리글 칸을 맞댈 때의 칸 이름.
const HEADER_COLUMN: &str = "머리글";
const DELTA_COLS: [&str; MAX_RUNS] = ["Δ% run 1", "Δ% run 2", "Δ% run 3"];

pub(crate) fn x_file_tag(base: usize) -> &'static str {
    X_FILE_TAGS.get(base).copied().unwrap_or("비교 XLSX")
}

/// 줄 이름: 「비교 XLSX(기준 run N) · <묶음>」. `base`는 0부터.
pub fn xlsx_label(base: usize, name: &str) -> String {
    format!("{} · {name}", x_file_tag(base))
}

fn quoted(s: &str) -> String {
    format!("\"{s}\"")
}

/// XLSX 값 칸이 기다리는 글자(`cell_text` 꼴). `Missing` → 「빈 칸」, `Num` → `format!("{v}")`, `Unreadable` → None.
pub fn xlsx_value_text(v: Val) -> Option<String> {
    match v {
        Val::Missing => Some(cell_text(None)),
        Val::Num { v, .. } => Some(format!("{v}")),
        Val::Unreadable => None,
    }
}

/// XLSX 변화 칸이 기다리는 글자(`cell_text` 꼴 — 글자 칸은 따옴표로 싼다). `Blank` → 「빈 칸」, `Unreadable` → None.
pub fn xlsx_change_text(c: Change) -> Option<String> {
    let text = match c {
        Change::Blank => return Some(cell_text(None)),
        Change::Unreadable => return None,
        Change::Capped(Dir::Up) => "▲ —".to_string(),
        Change::Capped(Dir::Down) => "▼ —".to_string(),
        Change::Capped(Dir::Flat) => "—".to_string(),
        Change::NoBase { grew: true } => "▲ 신규".to_string(),
        Change::NoBase { grew: false } => "동일".to_string(),
        Change::Pct(p) => {
            let pct = p * 100.0;
            if !pct.is_finite() {
                return None;
            }
            let sign = if p >= 0.0 { "+" } else { "" };
            let t = format!("{sign}{pct:.1}%");
            if p > 0.0 {
                format!("▲ {t}")
            } else if p < 0.0 {
                format!("▼ {t}")
            } else {
                t
            }
        }
    };
    Some(quoted(&text))
}

// ---- 기다리는 줄 ----

/// 시트에 있어야 하는 줄 하나.
struct XLine {
    /// 열쇠 칸마다의 글자(시트의 열쇠 칸 순서).
    keys: Vec<String>,
    /// run마다 값 칸이 기다리는 글자.
    values: Vec<Option<String>>,
    /// 기준이 아닌 run마다 (run 자리, 변화, 변화 칸이 기다리는 글자).
    deltas: Vec<(usize, Change, Option<String>)>,
}

impl XLine {
    fn new(keys: Vec<String>, vals: &[Val], base: usize) -> XLine {
        let base_val = vals.get(base).copied().unwrap_or(Val::Unreadable);
        let deltas = vals
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != base)
            .map(|(i, &v)| {
                let c = change(base_val, v, true);
                (i, c, xlsx_change_text(c))
            })
            .collect();
        XLine {
            keys,
            values: vals.iter().map(|&v| xlsx_value_text(v)).collect(),
            deltas,
        }
    }

    fn name(&self) -> String {
        self.keys.join(" · ")
    }
}

fn summary_lines(reports: &[Value], base: usize) -> Vec<XLine> {
    SUMMARY_METRICS
        .iter()
        .map(|&m| {
            let vals: Vec<Val> = reports.iter().map(|r| summary_val(r, m)).collect();
            XLine::new(vec![m.to_string()], &vals, base)
        })
        .collect()
}

type StepIndex<'r> = HashMap<&'r str, Option<&'r Value>>;

fn step_vals(reports: &[Value], indexes: &[StepIndex<'_>], id: &str, metric: &str) -> Vec<Val> {
    reports
        .iter()
        .zip(indexes)
        .map(|(r, idx)| indexed_step_val(r, idx, id, metric).0)
        .collect()
}

/// `Steps` 시트: 스텝마다 한 줄, 값은 그 스텝의 `p95_ms`.
fn steps_lines(
    reports: &[Value],
    indexes: &[StepIndex<'_>],
    ids: &BTreeSet<String>,
    base: usize,
) -> Vec<XLine> {
    ids.iter()
        .map(|id| {
            let vals = step_vals(reports, indexes, id, STEPS_METRIC);
            XLine::new(vec![id.clone()], &vals, base)
        })
        .collect()
}

/// `Step stats` 시트: 스텝 × `STEP_METRICS`.
fn stats_lines(
    reports: &[Value],
    indexes: &[StepIndex<'_>],
    ids: &BTreeSet<String>,
    base: usize,
) -> Vec<XLine> {
    let mut out = Vec::with_capacity(ids.len() * STEP_METRICS.len());
    for id in ids {
        for metric in STEP_METRICS {
            let vals = step_vals(reports, indexes, id, metric);
            out.push(XLine::new(
                vec![id.clone(), metric.to_string()],
                &vals,
                base,
            ));
        }
    }
    out
}

/// 리포트의 `setup.steps`(준비가 없으면 None).
fn setup_steps(report: &Value) -> Option<&Value> {
    report
        .get("setup")
        .filter(|s| !s.is_null())
        .and_then(|s| s.get("steps"))
}

/// `Setup` 묶음을 만들 수 없는 사유: setup에 steps 없음 → 너무 많음 → id 없음 → id가 너무 김.
fn setup_reason(reports: &[Value]) -> Option<&'static str> {
    let steps = || reports.iter().map(setup_steps);
    if reports
        .iter()
        .filter(|r| has_setup(r))
        .any(|r| !setup_steps(r).is_some_and(Value::is_array))
    {
        Some(REASON_SETUP_NO_STEPS)
    } else if steps().any(too_many_steps) {
        Some(REPORT_STEPS_TOO_MANY)
    } else if steps().any(has_unnamed_step) {
        Some(REASON_STEP_NO_ID)
    } else if steps().any(has_long_step_id) {
        Some(REASON_STEP_ID_TOO_LONG)
    } else {
        None
    }
}

/// 준비 스텝 하나의 칸. 그 run에 그 스텝이 없으면 `Missing`, 같은 id가 둘이거나 정수가 아니면
/// `Unreadable`. `p95_ms`는 `SETUP_CAP_MS`에서 자르고 그 이상이면 잘림이다.
fn setup_step_val(index: &StepIndex<'_>, id: &str, field: &str) -> Val {
    let step = match index.get(id) {
        None => return Val::Missing,
        Some(None) => return Val::Unreadable,
        Some(Some(s)) => s,
    };
    let Some(n) = count_of(step.get(field)) else {
        return Val::Unreadable;
    };
    let cut = field == "p95_ms" && n >= SETUP_CAP_MS;
    let v = if field == "p95_ms" {
        n.min(SETUP_CAP_MS)
    } else {
        n
    };
    Val::Num {
        v: v as f64,
        us: None,
        cut,
    }
}

/// `Setup` 시트: `setup_ok`·`setup_failed`, 이어 준비 스텝 id마다 `<id> p95_ms`·`<id> error_count`.
fn setup_lines(reports: &[Value], base: usize) -> Vec<XLine> {
    let mut out: Vec<XLine> = SETUP_COUNTS
        .iter()
        .map(|&(key, field)| {
            let vals: Vec<Val> = reports.iter().map(|r| setup_val(r, field)).collect();
            XLine::new(vec![key.to_string()], &vals, base)
        })
        .collect();
    let indexes: Vec<StepIndex<'_>> = reports.iter().map(|r| id_index(setup_steps(r))).collect();
    for id in step_ids(&indexes) {
        for (suffix, field) in SETUP_STEP_FIELDS {
            let vals: Vec<Val> = indexes
                .iter()
                .map(|idx| setup_step_val(idx, &id, field))
                .collect();
            out.push(XLine::new(vec![format!("{id} {suffix}")], &vals, base));
        }
    }
    out
}

/// `Runs` 시트의 머리글(파일의 칸 순서). `basis`·`latency_basis`·연결 방식 두 칸은 그 블록이 있는
/// 리포트가 있을 때만.
fn runs_columns(reports: &[Value]) -> Vec<&'static str> {
    let any = |key: &str| {
        reports
            .iter()
            .any(|r| r.get(key).is_some_and(Value::is_object))
    };
    let mut cols = vec![
        KEY_RUN,
        "label",
        "status",
        "started_at",
        "ended_at",
        "count",
    ];
    if any("basis") {
        cols.push("basis");
    }
    cols.push("latency_sample");
    if any("latency_basis") {
        cols.push("latency_basis");
    }
    if reports.iter().any(|r| connection_want(r).is_some()) {
        cols.extend(CONNECTION_ROWS);
    }
    cols
}

/// 리포트의 `key` 블록. 없거나 null이면 None.
fn field_of<'a>(report: &'a Value, key: &str) -> Option<&'a Value> {
    report.get(key).filter(|v| !v.is_null())
}

/// `Runs` 시트에서 run 하나의 칸 하나가 기다리는 글자(`cell_text` 꼴). None = 리포트에서 읽지 못함.
fn run_want(report: &Value, id: &str, column: &str) -> Option<String> {
    let run = report.get("run");
    let field = |key: &str| run.and_then(|r| r.get(key)).filter(|v| !v.is_null());
    match column {
        KEY_RUN => Some(quoted(id)),
        "label" => match field("label") {
            None => Some(cell_text(None)),
            Some(Value::String(s)) if s.is_empty() => Some(cell_text(None)),
            other => str_text(other),
        },
        "status" => str_text(field("status")),
        "started_at" | "ended_at" => match field(column) {
            None => int_text(Some(&Value::from(0))),
            some => int_text(some),
        },
        "count" => uint_text(report.get("summary").and_then(|s| s.get("count"))),
        "basis" => basis_text(report).map(|s| quoted(&s)),
        "latency_sample" => sample_default_text(report),
        "latency_basis" => latency_text(report).map(|s| quoted(&s)),
        "connection_mode" => match field_of(report, "connections") {
            None => Some(cell_text(None)),
            Some(c) => str_text(c.get("mode")),
        },
        "connections_opened_whole_run" => {
            match field_of(report, "connections").map(|c| c.get("opened")) {
                None | Some(Some(Value::Null)) => Some(cell_text(None)),
                Some(n) => uint_text(n),
            }
        }
        _ => None,
    }
}

/// `Runs` 시트: run마다 한 줄(열쇠 = run id), 값은 `columns`의 칸마다.
fn runs_lines(reports: &[Value], run_ids: &[String], columns: &[&str]) -> Vec<XLine> {
    reports
        .iter()
        .zip(run_ids)
        .map(|(r, id)| XLine {
            keys: vec![id.clone()],
            values: columns.iter().map(|c| run_want(r, id, c)).collect(),
            deltas: Vec::new(),
        })
        .collect()
}

// ---- 시트 하나를 맞댄다 ----

/// 시트 하나를 맞대는 법.
struct SheetSpec<'a> {
    sheet: &'static str,
    /// (값 묶음, 변화 묶음)의 이름. 변화 칸이 없는 시트(`Runs`)는 변화 묶음이 없다.
    bundles: (&'static str, Option<&'static str>),
    key_cols: &'static [&'static str],
    /// 값 칸마다의 머리글(지표 시트는 run마다, `Runs`는 칸마다).
    value_names: &'a [String],
    /// 값 칸마다 보고서에 적는 칸 이름.
    value_cols: &'a [&'static str],
    /// 값을 적지 않고 「같음」 또는 차이만 적는 값 칸(`value_cols`의 이름).
    masked_cols: &'a [&'static str],
    /// run마다 변화 칸의 머리글(기준 run의 것은 쓰지 않는다).
    delta_names: &'a [String],
}

impl SheetSpec<'_> {
    fn value_col(&self, i: usize) -> &'static str {
        self.value_cols.get(i).copied().unwrap_or("run")
    }

    fn is_masked(&self, column: &str) -> bool {
        self.masked_cols.contains(&column)
    }

    /// 기준이 아닌 run마다 (run 자리, 변화 칸의 머리글).
    fn delta_heads(&self, base: usize) -> impl Iterator<Item = (usize, &str)> {
        self.delta_names
            .iter()
            .enumerate()
            .filter(move |(i, _)| *i != base)
            .map(|(i, n)| (i, n.as_str()))
    }

    /// 값 묶음이 맡는 머리글: 열쇠 칸과 run마다의 값 칸.
    fn value_heads(&self) -> impl Iterator<Item = &str> {
        self.key_cols
            .iter()
            .copied()
            .chain(self.value_names.iter().map(String::as_str))
    }
}

/// run id를 가리는 데 쓰는 것과 기준 run의 자리.
struct Env<'a> {
    ids: &'a [String],
    base: usize,
}

impl Env<'_> {
    fn shown<'t>(&self, text: &'t str) -> Cow<'t, str> {
        masked(text, self.ids)
    }
}

/// 한 시트의 두 묶음: run별 값과 변화 글자(변화 칸이 없는 시트는 None).
struct Pair<'b> {
    values: Bundle<'b>,
    changes: Option<Bundle<'b>>,
}

/// 파일의 머리 줄: 글자 머리글 → 칸 번호, 머리 줄 자체.
struct Head<'r> {
    idx: HashMap<&'r str, u32>,
    row: Option<&'r Row<'r>>,
}

/// 시트 하나를 맞대는 동안 함께 쓰는 것.
struct Ctx<'c> {
    spec: &'c SheetSpec<'c>,
    env: &'c Env<'c>,
    head: Head<'c>,
}

fn note_seen(seen: &mut Seen, c: Change) {
    match c {
        Change::NoBase { grew: true } => seen.new_text = true,
        Change::NoBase { grew: false } => seen.same_text = true,
        Change::Capped(Dir::Up) => seen.capped_up = true,
        Change::Capped(Dir::Down) => seen.capped_down = true,
        _ => {}
    }
}

/// 칸 하나. 같은지는 가리기 전 글자로 보고, 보이는 글자만 가린다.
fn put_cell(
    b: &mut Bundle<'_>,
    row: &str,
    column: &str,
    got: Option<&str>,
    want: Option<&str>,
    env: &Env<'_>,
) -> bool {
    let same = matches!((got, want), (Some(g), Some(w)) if g == w);
    let shown_got = got.map(|g| env.shown(g));
    let shown_want = want.map(|w| env.shown(w));
    b.cell_shown(
        row,
        column,
        same,
        shown_got.as_deref(),
        shown_want.as_deref(),
    );
    same
}

/// 머리 줄을 읽는다. 기다리는 것 밖의 머리글·같은 머리글 둘·글자가 아닌 머리글은 값 묶음의 어긋난 칸이다.
fn read_header<'r>(
    b: &mut Bundle<'_>,
    header: Option<&'r Row<'r>>,
    spec: &SheetSpec<'_>,
    env: &Env<'_>,
) -> Head<'r> {
    let known: HashSet<&str> = spec
        .value_heads()
        .chain(spec.delta_heads(env.base).map(|(_, n)| n))
        .collect();
    let mut head = Head {
        idx: HashMap::new(),
        row: header,
    };
    let Some(header) = header else {
        return head;
    };
    for (&col, &cell) in &header.cells {
        match cell {
            XCell::Text(name) => {
                let shown = env.shown(name);
                if head.idx.contains_key(name.as_str()) {
                    b.extra(&shown, || {
                        format!("머리글 {}: 같은 칸이 둘", clip_text(&shown))
                    });
                    continue;
                }
                head.idx.insert(name.as_str(), col);
                if !known.contains(name.as_str()) {
                    b.extra(&shown, || {
                        format!("머리글 {}: 리포트에 없는 칸", clip_text(&shown))
                    });
                }
            }
            other => {
                let text = cell_text(Some(other));
                b.extra(&text, || {
                    format!("머리글 {}: 글자가 아닌 칸", clip_text(&text))
                });
            }
        }
    }
    head
}

/// 머리글 하나를 맞댄 칸으로 센다(줄이 없는 시트).
fn header_cell(b: &mut Bundle<'_>, head: &Head<'_>, name: &str, env: &Env<'_>) {
    let shown = env.shown(name);
    let want = quoted(&shown);
    let present = head.idx.contains_key(name);
    b.cell_shown(
        &shown,
        HEADER_COLUMN,
        present,
        present.then_some(want.as_str()),
        Some(&want),
    );
}

/// 기다리는 줄이 없을 때(스텝이 하나도 없음): 머리글을 맞댄 칸으로 센다.
fn header_cells(p: &mut Pair<'_>, ctx: &Ctx<'_>) {
    for name in ctx.spec.value_heads() {
        header_cell(&mut p.values, &ctx.head, name, ctx.env);
    }
    if let Some(changes) = p.changes.as_mut() {
        for (_, name) in ctx.spec.delta_heads(ctx.env.base) {
            header_cell(changes, &ctx.head, name, ctx.env);
        }
    }
}

/// 시트가 통째로 없고 기다리는 줄도 없을 때 기다리던 머리글 칸들 (값 묶음, 변화 묶음).
fn header_exp_rows(spec: &SheetSpec<'_>, env: &Env<'_>) -> (Vec<ExpRow>, Vec<ExpRow>) {
    let row = |name: &str| {
        let shown = env.shown(name).into_owned();
        ExpRow {
            cells: vec![exp_cell(HEADER_COLUMN, Some(quoted(&shown)))],
            key: shown,
            dup: false,
        }
    };
    (
        spec.value_heads().map(row).collect(),
        spec.delta_heads(env.base).map(|(_, n)| row(n)).collect(),
    )
}

/// 파일에 없는 줄 하나가 기다리던 칸들 (값 묶음, 변화 묶음). 가려 적는 칸은 기다린 글자를 비워 둔다.
fn line_exp_rows(line: &XLine, spec: &SheetSpec<'_>, env: &Env<'_>) -> (ExpRow, ExpRow) {
    let key = env.shown(&line.name()).into_owned();
    let shown = |want: &Option<String>| want.as_deref().map(|w| env.shown(w).into_owned());
    let values = line
        .values
        .iter()
        .enumerate()
        .map(|(i, w)| {
            let column = spec.value_col(i);
            let want = if spec.is_masked(column) {
                Some(String::new())
            } else {
                shown(w)
            };
            exp_cell(column, want)
        })
        .collect();
    let changes = line
        .deltas
        .iter()
        .map(|(i, _, w)| exp_cell(DELTA_COLS.get(*i).copied().unwrap_or("Δ% run"), shown(w)))
        .collect();
    (
        ExpRow {
            key: key.clone(),
            cells: values,
            dup: false,
        },
        ExpRow {
            key,
            cells: changes,
            dup: false,
        },
    )
}

/// 파일의 줄에서 열쇠(열쇠 칸이 모두 글자일 때만)와 보일 이름을 꺼낸다.
fn locate<'r>(row: &Row<'r>, ctx: &Ctx<'_>) -> (Option<Vec<&'r str>>, String) {
    let key_cols = ctx.spec.key_cols;
    let mut keys = Some(Vec::with_capacity(key_cols.len()));
    let mut names = Vec::with_capacity(key_cols.len());
    for (pos, key) in key_cols.iter().enumerate() {
        let col = ctx.head.idx.get(key).copied();
        let cell = col.and_then(|c| row.get(c));
        match cell {
            Some(XCell::Text(s)) => {
                if let Some(k) = keys.as_mut() {
                    k.push(s.as_str());
                }
                names.push(s.clone());
            }
            _ => {
                keys = None;
                let at = col.unwrap_or(pos as u32);
                names.push(cell_text(row.get(at)));
            }
        }
    }
    (keys, names.join(" · "))
}

/// 열쇠로 찾은 줄 하나의 값 칸과 변화 칸을 맞댄다.
fn compare_row(
    p: &mut Pair<'_>,
    row: &Row<'_>,
    ctx: &Ctx<'_>,
    line: &XLine,
    shown: &str,
    seen: &mut Seen,
) {
    let (spec, env, head) = (ctx.spec, ctx.env, &ctx.head);
    let cell_at = |name: &str| head.idx.get(name).map(|&c| row.get(c));
    let got_at = |name: &str| cell_at(name).map(cell_text);
    for (i, name) in spec.value_names.iter().enumerate() {
        let want = line.values.get(i).and_then(Option::as_deref);
        let column = spec.value_col(i);
        if spec.is_masked(column) {
            let (same, text) = masked_shown(cell_at(name).flatten(), want);
            p.values.cell_masked(shown, column, same, &text);
        } else {
            let got = got_at(name);
            put_cell(&mut p.values, shown, column, got.as_deref(), want, env);
        }
    }
    headless_cells(&mut p.values, row, head.row, shown);
    let Some(changes) = p.changes.as_mut() else {
        return;
    };
    for (i, c, want) in &line.deltas {
        let got = spec.delta_names.get(*i).and_then(|n| got_at(n));
        let column = DELTA_COLS.get(*i).copied().unwrap_or("Δ% run");
        if put_cell(changes, shown, column, got.as_deref(), want.as_deref(), env) {
            note_seen(seen, *c);
        }
    }
}

/// 본문 줄들을 기다리는 줄들과 양쪽 방향으로 맞댄다.
fn compare_body(
    p: &mut Pair<'_>,
    body: &[Row<'_>],
    ctx: &Ctx<'_>,
    lines: &[XLine],
    seen: &mut Seen,
) {
    let env = ctx.env;
    let mut by_key: HashMap<Vec<&str>, usize> = HashMap::with_capacity(lines.len());
    for (i, l) in lines.iter().enumerate() {
        by_key
            .entry(l.keys.iter().map(String::as_str).collect())
            .or_insert(i);
    }
    let mut found = vec![false; lines.len()];
    for row in body {
        let (key, name) = locate(row, ctx);
        let shown = env.shown(&name);
        let hit = key.and_then(|k| by_key.get(k.as_slice()).copied());
        let Some(i) = hit else {
            p.values.extra(&shown, || {
                format!("{}: 리포트에 없는 줄", clip_text(&shown))
            });
            continue;
        };
        let (Some(line), Some(done)) = (lines.get(i), found.get_mut(i)) else {
            continue;
        };
        if *done {
            p.values
                .extra(&shown, || format!("{}: 같은 줄이 둘", clip_text(&shown)));
            continue;
        }
        *done = true;
        compare_row(p, row, ctx, line, &shown, seen);
    }
    for (line, done) in lines.iter().zip(&found) {
        if !done {
            let (values, changes) = line_exp_rows(line, ctx.spec, env);
            let text = || format!("{}: 파일에 없는 줄", clip_text(&values.key));
            p.values.missing_rows(text, std::slice::from_ref(&values));
            if let Some(b) = p.changes.as_mut() {
                b.missing_rows(text, std::slice::from_ref(&changes));
            }
        }
    }
}

/// 시트 하나를 기다리는 줄들과 맞댄다. 시트가 통째로 없으면 기다린 칸이 모두 어긋난다.
fn compare_sheet(
    p: &mut Pair<'_>,
    book: &XBook,
    spec: &SheetSpec<'_>,
    lines: &[XLine],
    env: &Env<'_>,
    seen: &mut Seen,
) {
    let Some(sheet) = book.sheets.get(spec.sheet) else {
        let text = || format!("{} 시트: 파일에 없음", spec.sheet);
        let (values, changes) = if lines.is_empty() {
            header_exp_rows(spec, env)
        } else {
            lines.iter().map(|l| line_exp_rows(l, spec, env)).unzip()
        };
        p.values.missing_rows(text, &values);
        if let Some(b) = p.changes.as_mut() {
            b.missing_rows(text, &changes);
        }
        return;
    };
    let rows = sheet_rows(sheet);
    let header = rows.first().filter(|r| r.n == 0);
    let body = rows.get(usize::from(header.is_some())..).unwrap_or(&[]);
    let ctx = Ctx {
        spec,
        env,
        head: read_header(&mut p.values, header, spec, env),
    };
    if lines.is_empty() {
        header_cells(p, &ctx);
    }
    compare_body(p, body, &ctx, lines, seen);
    add_stray(&mut p.values, sheet);
}

// ---- 통합 문서 ----

/// 묶음 줄과 남긴 맞댄 칸을 모은다.
struct Out {
    items: Vec<Item>,
    checks: Vec<CellCheck>,
}

impl Out {
    fn take(&mut self, b: Bundle<'_>) {
        let (item, checks) = b.finish();
        self.items.push(item);
        self.checks.extend(checks);
    }
}

/// 한 시트의 두 묶음을 만든다. `lines`가 `Err`면 리포트를 못 써 두 묶음이 사유가 붙은 한 줄씩이다.
fn sheet_pair<'b>(
    out: &mut Out,
    make: &impl Fn(&'static str) -> Bundle<'b>,
    book: &XBook,
    spec: &SheetSpec<'_>,
    lines: Result<&[XLine], &'static str>,
    env: &Env<'_>,
    seen: &mut Seen,
) {
    let names = spec.bundles;
    match lines {
        Ok(lines) => {
            let mut p = Pair {
                values: make(names.0),
                changes: names.1.map(make),
            };
            compare_sheet(&mut p, book, spec, lines, env, seen);
            out.take(p.values);
            if let Some(b) = p.changes {
                out.take(b);
            }
        }
        Err(reason) => {
            let tag = x_file_tag(env.base);
            for name in [Some(names.0), names.1].into_iter().flatten() {
                out.items.push(no_rows_item(tag, "", name, reason));
            }
        }
    }
}

/// 시트 구성: 아는 시트마다 있고 없음 한 칸, 모르는 시트·같은 이름 둘은 어긋난 칸.
fn sheets_bundle(
    b: &mut Bundle<'_>,
    book: &XBook,
    reports: &[Value],
    env: &Env<'_>,
    seen: &mut Seen,
) {
    let insights = |r: &Value| {
        r.get("insights")
            .and_then(Value::as_array)
            .is_some_and(|a| !a.is_empty())
    };
    for name in COMPARE_KNOWN_SHEETS {
        let want = match name {
            SHEET_SETUP => reports.iter().any(has_setup),
            SHEET_INSIGHTS => reports.iter().any(insights),
            _ => true,
        };
        let got = book.names.iter().any(|n| n == name);
        let (got_text, want_text) = (got.to_string(), want.to_string());
        let same = put_cell(
            b,
            name,
            PRESENT_COLUMN,
            Some(&got_text),
            Some(&want_text),
            env,
        );
        if name == SHEET_SETUP && want && same {
            seen.setup_sheet = true;
        }
    }
    let mut first: HashSet<&str> = HashSet::new();
    for name in &book.names {
        let shown = env.shown(name);
        if !first.insert(name.as_str()) {
            b.extra(&shown, || format!("{}: 같은 시트가 둘", clip_text(&shown)));
        } else if !COMPARE_KNOWN_SHEETS.contains(&name.as_str()) {
            b.extra(&shown, || format!("{}: 모르는 시트", clip_text(&shown)));
        }
    }
}

/// 통합 문서 하나를 맞댄다. `reports`·`run_ids`는 만든 순서(길이 2..=MAX_RUNS, 같아야 한다).
/// 안에서 `Budget` 하나를 만들어 그 파일의 묶음들이 함께 쓴다.
pub fn compare_compare_xlsx(
    book: &XBook,
    reports: &[Value],
    run_ids: &[String],
    base: usize,
    keep_checks: bool,
) -> (Compared, Seen) {
    let mut seen = Seen::default();
    if let Some(item) = run_shape_item(reports, run_ids, base, || {
        xlsx_label(base, "run 구성이 맞지 않음")
    }) {
        let out = Compared {
            items: vec![item],
            checks: Vec::new(),
            dropped: 0,
        };
        return (out, seen);
    }
    let budget = Budget::new();
    let make = |name: &'static str| {
        Bundle::with_label(
            x_file_tag(base),
            name,
            "",
            xlsx_label(base, name),
            keep_checks,
            &budget,
        )
    };
    let env = Env { ids: run_ids, base };
    let marked: Vec<String> = run_ids
        .iter()
        .enumerate()
        .map(|(i, id)| {
            if i == base {
                format!("{id} (base)")
            } else {
                id.clone()
            }
        })
        .collect();
    let delta_names: Vec<String> = run_ids.iter().map(|id| format!("Δ% {id}")).collect();

    let summary = if is_object_in_all(reports, "summary") {
        Ok(summary_lines(reports, base))
    } else {
        Err(REASON_NO_SUMMARY)
    };
    let (steps, stats) = match steps_reason(reports) {
        Some(reason) => (Err(reason), Err(reason)),
        None => {
            let indexes: Vec<StepIndex<'_>> = reports.iter().map(step_index).collect();
            let ids = step_ids(&indexes);
            (
                Ok(steps_lines(reports, &indexes, &ids, base)),
                Ok(stats_lines(reports, &indexes, &ids, base)),
            )
        }
    };

    let setup = reports
        .iter()
        .any(has_setup)
        .then(|| match setup_reason(reports) {
            Some(reason) => Err(reason),
            None => Ok(setup_lines(reports, base)),
        });
    let runs_cols = runs_columns(reports);
    let runs_names: Vec<String> = runs_cols.iter().map(|c| c.to_string()).collect();
    let runs = Ok(runs_lines(reports, run_ids, &runs_cols));

    let run_cols = RUN_COLS.get(..run_ids.len()).unwrap_or(&RUN_COLS);
    let metric_sheet =
        |sheet, bundles: (&'static str, &'static str), key_cols, value_names| SheetSpec {
            sheet,
            bundles: (bundles.0, Some(bundles.1)),
            key_cols,
            value_names,
            value_cols: run_cols,
            masked_cols: &[],
            delta_names: &delta_names,
        };
    let mut sheets = vec![
        (
            metric_sheet(
                SHEET_SUMMARY,
                (BUNDLE_X_SUMMARY_VALUES, BUNDLE_X_SUMMARY_CHANGES),
                &SUMMARY_KEYS,
                &marked,
            ),
            summary,
        ),
        (
            metric_sheet(
                SHEET_STEPS,
                (BUNDLE_X_STEPS_VALUES, BUNDLE_X_STEPS_CHANGES),
                &STEPS_KEYS,
                run_ids,
            ),
            steps,
        ),
        (
            metric_sheet(
                SHEET_STATS,
                (BUNDLE_X_STATS_VALUES, BUNDLE_X_STATS_CHANGES),
                &STATS_KEYS,
                &marked,
            ),
            stats,
        ),
    ];
    if let Some(setup) = setup {
        let spec = metric_sheet(
            SHEET_SETUP,
            (BUNDLE_X_SETUP_VALUES, BUNDLE_X_SETUP_CHANGES),
            &SUMMARY_KEYS,
            &marked,
        );
        sheets.push((spec, setup));
    }
    sheets.push((
        SheetSpec {
            sheet: SHEET_RUNS,
            bundles: (BUNDLE_X_RUNS, None),
            key_cols: &RUNS_KEYS,
            value_names: &runs_names,
            value_cols: &runs_cols,
            masked_cols: &RUNS_TIME_COLS,
            delta_names: &[],
        },
        runs,
    ));

    let mut out = Out {
        items: Vec::new(),
        checks: Vec::new(),
    };
    let mut composition = make(BUNDLE_X_SHEETS);
    sheets_bundle(&mut composition, book, reports, &env, &mut seen);
    out.take(composition);
    for (spec, lines) in &sheets {
        let lines = lines.as_ref().map(Vec::as_slice).map_err(|r| *r);
        sheet_pair(&mut out, &make, book, spec, lines, &env, &mut seen);
    }
    if let Some((item, checks)) =
        compare_insights_sheet_bundle(book, reports, run_ids, base, keep_checks, &budget)
    {
        out.items.push(item);
        out.checks.extend(checks);
    }
    hide_times(&mut out.items, &mut out.checks, &guard_ranges_of(reports));
    let compared = Compared {
        items: out.items,
        checks: out.checks,
        dropped: budget.dropped(),
    };
    (compared, seen)
}
