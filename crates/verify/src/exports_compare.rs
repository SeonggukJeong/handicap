//! 비교 내보내기가 약속하는 지표 값과 변화율을 리포트 둘에서 따로 계산한다.
//! 컨트롤러의 계산을 부르지 않고 같은 약속을 다시 구현한다.

use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;

use serde_json::Value;

use crate::compare::{Item, Unit, Verdict};
use crate::exports::{
    Budget, Bundle, CONNECTION_ROWS, CellCheck, Compared, ExpRow, REPORT_STEPS_TOO_MANY, REST_ROW,
    STAT_COLUMNS, absorb, analyze_header, capped_flag, clip_text, connection_want, exp_cell,
    export_item, header_index, lookup, no_rows_item, read_csv_rows, too_many_steps, xlsx_reason,
};
use crate::exports_compare_xlsx::{compare_compare_xlsx, xlsx_label};
use crate::exports_insights::{COMPARE_INSIGHTS_TAG, compare_compare_insights_csv};
use crate::xlsx_read::{COMPARE_READ_SHEETS, read_xlsx_sheets};

pub const SUMMARY_METRICS: [&str; 10] = [
    "p50_ms",
    "p90_ms",
    "p95_ms",
    "p99_ms",
    "mean_ms",
    "min_ms",
    "max_ms",
    "stdev_ms",
    "rps",
    "error_rate",
];
pub const STEP_METRICS: [&str; 6] = [
    "p95_ms", "mean_ms", "min_ms", "max_ms", "stdev_ms", "p90_ms",
];
pub const CAP_US: u64 = 60_000_000;

const MAX_EXACT_INT: u64 = 1 << 53;

/// 리포트에서 읽은 지표 하나.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Val {
    /// 값 없음(통과한 요청 없음 · `stats` 없음 · 그 run에 스텝 없음).
    Missing,
    /// `us`는 시간 지표일 때만. `cut` = 60초로 잘린 값.
    Num { v: f64, us: Option<u64>, cut: bool },
    /// 리포트의 값을 읽지 못함 — 어떤 파일 값과도 같지 않다.
    Unreadable,
}

/// 변화율의 갈래.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    /// 한쪽이라도 값 없음.
    Blank,
    /// 한쪽이라도 잘림. `Up` = 비교 쪽만 잘렸고 값 ≥ 기준, `Down` = 기준 쪽만 잘렸고 기준 ≥ 값, `Flat` = 그 밖.
    Capped(Dir),
    /// 기준이 0. `grew` = 값 > 0.
    NoBase {
        grew: bool,
    },
    Pct(f64),
    /// 한쪽이 `Unreadable`이거나 `p`가 유한하지 않음.
    Unreadable,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dir {
    Up,
    Down,
    Flat,
}

pub(crate) fn count_of(v: Option<&Value>) -> Option<u64> {
    v.and_then(Value::as_u64).filter(|&n| n <= MAX_EXACT_INT)
}

fn default_passed(report: &Value) -> bool {
    report
        .get("sample")
        .and_then(|s| s.get("default"))
        .and_then(Value::as_str)
        == Some("passed")
}

/// 시간 지표 하나를 `stats`에서 읽는다. `count`·`errors`는 그 줄의 건수.
fn time_val(
    report: &Value,
    stats: Option<&Value>,
    count: Option<&Value>,
    errors: Option<&Value>,
    metric: &str,
) -> Val {
    let Some((_, key)) = STAT_COLUMNS.iter().find(|(column, _)| *column == metric) else {
        return Val::Unreadable;
    };
    let Some(stats) = stats.filter(|s| s.is_object()) else {
        return Val::Missing;
    };
    if default_passed(report) {
        match (
            count.and_then(Value::as_u64),
            errors.and_then(Value::as_u64),
        ) {
            (Some(c), Some(e)) if c == e => return Val::Missing,
            (Some(_), Some(_)) => {}
            _ => return Val::Unreadable,
        }
    }
    let Some(us) = stats.get(*key).and_then(Value::as_u64) else {
        return Val::Unreadable;
    };
    let cut = if metric == "mean_ms" || metric == "stdev_ms" {
        match capped_flag(stats) {
            Some(b) => b,
            None => return Val::Unreadable,
        }
    } else {
        us >= CAP_US
    };
    Val::Num {
        v: us as f64 / 1000.0,
        us: Some(us),
        cut,
    }
}

fn plain(v: f64) -> Val {
    Val::Num {
        v,
        us: None,
        cut: false,
    }
}

pub fn summary_val(report: &Value, metric: &str) -> Val {
    let Some(summary) = report.get("summary").filter(|s| s.is_object()) else {
        return Val::Unreadable;
    };
    match metric {
        "rps" => match summary.get("rps").and_then(Value::as_f64) {
            Some(v) if v.is_finite() => plain(v),
            _ => Val::Unreadable,
        },
        "error_rate" => {
            let (Some(count), Some(errors)) = (
                count_of(summary.get("count")),
                count_of(summary.get("errors")),
            ) else {
                return Val::Unreadable;
            };
            if count == 0 {
                plain(0.0)
            } else {
                plain(errors as f64 / count as f64)
            }
        }
        _ => time_val(
            report,
            summary.get("stats"),
            summary.get("count"),
            summary.get("errors"),
            metric,
        ),
    }
}

pub fn step_val(report: &Value, step_id: &str, metric: &str) -> Val {
    let Some(steps) = report.get("steps").and_then(Value::as_array) else {
        return Val::Unreadable;
    };
    let mut found = steps
        .iter()
        .filter(|s| s.get("step_id").and_then(Value::as_str) == Some(step_id));
    let Some(step) = found.next() else {
        return Val::Missing;
    };
    if found.next().is_some() {
        return Val::Unreadable;
    }
    step_in(report, step, metric)
}

/// `step_index`로 찾은 스텝의 지표 하나와, 그 run에 그 스텝이 없는지.
/// 없으면 `Missing`, 같은 id가 둘이면 `Unreadable`.
pub(crate) fn indexed_step_val(
    report: &Value,
    index: &HashMap<&str, Option<&Value>>,
    step_id: &str,
    metric: &str,
) -> (Val, bool) {
    match index.get(step_id) {
        None => (Val::Missing, true),
        Some(None) => (Val::Unreadable, false),
        Some(Some(s)) => (step_in(report, s, metric), false),
    }
}

/// 이미 찾은 스텝 줄에서 시간 지표 하나를 읽는다.
fn step_in(report: &Value, step: &Value, metric: &str) -> Val {
    time_val(
        report,
        step.get("stats"),
        step.get("count"),
        step.get("error_count"),
        metric,
    )
}

/// `check_cut`이 거짓이면 잘림을 보지 않는다(CSV 준비 줄).
pub fn change(base: Val, val: Val, check_cut: bool) -> Change {
    let (
        Val::Num {
            v: b,
            cut: base_cut,
            ..
        },
        Val::Num {
            v, cut: val_cut, ..
        },
    ) = (base, val)
    else {
        return if base == Val::Unreadable || val == Val::Unreadable {
            Change::Unreadable
        } else {
            Change::Blank
        };
    };
    if check_cut && (base_cut || val_cut) {
        return Change::Capped(match (base_cut, val_cut) {
            (false, true) if v >= b => Dir::Up,
            (true, false) if b >= v => Dir::Down,
            _ => Dir::Flat,
        });
    }
    if b == 0.0 {
        return Change::NoBase { grew: v > 0.0 };
    }
    let p = (v - b) / b;
    if p.is_finite() {
        Change::Pct(p)
    } else {
        Change::Unreadable
    }
}

/// CSV 값 칸이 기다리는 글자. `Unreadable`이면 None.
pub fn csv_value_text(v: Val) -> Option<String> {
    match v {
        Val::Missing => Some(String::new()),
        Val::Num { us: Some(us), .. } => Some(format!("{}.{:03}", us / 1000, us % 1000)),
        Val::Num { v, .. } => Some(v.to_string()),
        Val::Unreadable => None,
    }
}

/// CSV `delta_pct` 칸이 기다리는 글자. `Unreadable`이면 None.
pub fn csv_change_text(c: Change) -> Option<String> {
    match c {
        Change::Blank | Change::NoBase { .. } => Some(String::new()),
        Change::Capped(_) => Some("capped".to_string()),
        Change::Pct(p) => Some(format!("{p:.6}")),
        Change::Unreadable => None,
    }
}

// ---- compare.csv를 리포트와 맞댄다 ----

pub const MAX_RUNS: usize = 3;
/// `CellCheck.file`에 싣는 글자(파일 종류 + 기준 run의 자리). 번호는 기준 run의 자리(0부터).
pub const FILE_TAGS: [&str; MAX_RUNS] = [
    "비교 CSV(기준 run 1)",
    "비교 CSV(기준 run 2)",
    "비교 CSV(기준 run 3)",
];

pub const BUNDLE_SUMMARY_VALUES: &str = "요약 지표의 run별 값";
pub const BUNDLE_SUMMARY_CHANGES: &str = "요약 지표의 변화율";
pub const BUNDLE_STEP_VALUES: &str = "스텝 통계의 run별 값";
pub const BUNDLE_STEP_CHANGES: &str = "스텝 통계의 변화율";
pub const BUNDLE_SETUP_VALUES: &str = "준비 줄의 run별 값";
pub const BUNDLE_SETUP_CHANGES: &str = "준비 줄의 변화율";
pub const BUNDLE_BASIS: &str = "기준 줄";
pub const BRANCH_LABEL: &str = "기다린 갈래";

pub(crate) const RUN_COLS: [&str; MAX_RUNS] = ["run 1", "run 2", "run 3"];
const DELTA_COLS: [&str; MAX_RUNS] = ["delta_pct run 1", "delta_pct run 2", "delta_pct run 3"];
const KEY_METRIC: &str = "metric";
const KEYS_SETUP: [&str; 2] = ["setup_ok", "setup_failed"];
const KEY_BASIS: &str = "basis";
const KEY_LATENCY_BASIS: &str = "latency_basis";
const STEP_PREFIX: &str = "step:";
pub(crate) const REASON_NO_SUMMARY: &str = "리포트에 summary가 없음";
const REASON_NO_STEPS: &str = "리포트에 steps가 없음";
pub(crate) const REASON_STEP_NO_ID: &str = "리포트의 스텝 줄에 step_id가 없음";
/// 리포트의 스텝 id(`steps[].step_id`·`setup.steps[].step_id`) 한 개의 바이트 상한.
pub const MAX_STEP_ID_BYTES: usize = 256;
pub(crate) const REASON_STEP_ID_TOO_LONG: &str = "리포트의 스텝 id가 너무 김";

fn file_tag(base: usize) -> &'static str {
    FILE_TAGS.get(base).copied().unwrap_or("비교 CSV")
}

/// 줄 이름: 「비교 CSV(기준 run N) · <묶음>」. `base`는 0부터.
pub fn csv_label(base: usize, name: &str) -> String {
    format!("{} · {name}", file_tag(base))
}

/// `text`가 `id`로 시작하는가(ASCII 대소문자 무시, 끝이 글자 경계일 때만).
fn starts_with_id(text: &str, id: &str) -> bool {
    !id.is_empty()
        && text.is_char_boundary(id.len())
        && text
            .as_bytes()
            .get(..id.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(id.as_bytes()))
}

/// 글 안의 run id(ASCII 대소문자 무시)를 그 run의 「run N」(만든 순서, 1부터)으로 바꾼다.
pub fn mask_ids(text: &str, run_ids: &[String]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let hit = run_ids
            .iter()
            .enumerate()
            .filter(|(_, id)| starts_with_id(rest, id))
            .max_by_key(|(_, id)| id.len());
        match hit {
            Some((n, id)) => {
                let _ = write!(out, "run {}", n + 1);
                rest = rest.get(id.len()..).unwrap_or("");
            }
            None => {
                out.push(c);
                rest = rest.get(c.len_utf8()..).unwrap_or("");
            }
        }
    }
    out
}

pub(crate) fn masked<'a>(text: &'a str, run_ids: &[String]) -> Cow<'a, str> {
    let has_id = |id: &String| {
        !id.is_empty()
            && text
                .as_bytes()
                .windows(id.len())
                .any(|w| w.eq_ignore_ascii_case(id.as_bytes()))
    };
    if run_ids.iter().any(has_id) {
        Cow::Owned(mask_ids(text, run_ids))
    } else {
        Cow::Borrowed(text)
    }
}

/// 받은 파일들에 한 번이라도 나온 갈래. 파일의 그 칸이 기다린 글자와 같을 때만 켠다.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Seen {
    /// 값이 든 변화율 칸 가운데 `0.000000`·`-0.000000`·`capped`가 아닌 것.
    pub nonzero_pct: bool,
    /// 리포트로 값 없음이고 그 run에 그 줄이 있는 시간 칸이 비어 있음.
    pub missing_time: bool,
    /// `error_rate`의 기준이 0인 변화율 칸이 비어 있음.
    pub zero_base_rate: bool,
    /// 리포트 가운데 일부에만 있는 스텝 id의 줄이 파일에 있음.
    pub one_sided_step: bool,
    /// `basis` 줄에 `steady`와 `whole`이 함께 있음.
    pub mixed_basis: bool,
    /// 리포트에 `setup`이 없는 run의 준비 칸이 비어 있음.
    pub no_setup_blank: bool,
    /// `capped` 칸.
    pub capped: bool,
    /// XLSX 「▲ 신규」 칸.
    pub new_text: bool,
    /// XLSX 「동일」 칸.
    pub same_text: bool,
    /// 기다린 XLSX `Setup` 시트가 파일에 있음.
    pub setup_sheet: bool,
    /// XLSX 「▲ —」 칸.
    pub capped_up: bool,
    /// XLSX 「▼ —」 칸.
    pub capped_down: bool,
}

impl Seen {
    pub fn merge(&mut self, o: Seen) {
        self.nonzero_pct |= o.nonzero_pct;
        self.missing_time |= o.missing_time;
        self.zero_base_rate |= o.zero_base_rate;
        self.one_sided_step |= o.one_sided_step;
        self.mixed_basis |= o.mixed_basis;
        self.no_setup_blank |= o.no_setup_blank;
        self.capped |= o.capped;
        self.new_text |= o.new_text;
        self.same_text |= o.same_text;
        self.setup_sheet |= o.setup_sheet;
        self.capped_up |= o.capped_up;
        self.capped_down |= o.capped_down;
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Summary,
    Step,
    Setup,
    Basis,
}

/// 파일에 있어야 하는 줄 하나: run마다의 값 글자와 기준이 아닌 run마다의 변화율 글자.
struct Line {
    key: String,
    kind: Kind,
    time: bool,
    error_rate: bool,
    vals: Vec<Val>,
    /// 그 run의 리포트에 이 스텝이 없음.
    absent: Vec<bool>,
    value_want: Vec<Option<String>>,
    /// run마다. 기준 run의 자리는 쓰지 않는다.
    delta: Vec<(Change, Option<String>)>,
}

fn num_line(
    key: String,
    kind: Kind,
    time: bool,
    vals: Vec<Val>,
    absent: Vec<bool>,
    base: usize,
    check_cut: bool,
) -> Line {
    let base_val = vals.get(base).copied().unwrap_or(Val::Unreadable);
    let value_want = vals.iter().map(|&v| csv_value_text(v)).collect();
    let delta = vals
        .iter()
        .enumerate()
        .map(|(i, &v)| {
            if i == base {
                (Change::Blank, Some(String::new()))
            } else {
                let c = change(base_val, v, check_cut);
                (c, csv_change_text(c))
            }
        })
        .collect();
    Line {
        error_rate: kind == Kind::Summary && key == "error_rate",
        key,
        kind,
        time,
        vals,
        absent,
        value_want,
        delta,
    }
}

fn text_line(key: &str, texts: Vec<Option<String>>) -> Line {
    let n = texts.len();
    Line {
        key: key.to_string(),
        kind: Kind::Basis,
        time: false,
        error_rate: false,
        vals: vec![Val::Missing; n],
        absent: vec![false; n],
        value_want: texts,
        delta: vec![(Change::Blank, Some(String::new())); n],
    }
}

pub(crate) fn has_setup(report: &Value) -> bool {
    report.get("setup").is_some_and(|v| !v.is_null())
}

pub(crate) fn setup_val(report: &Value, field: &str) -> Val {
    let Some(setup) = report.get("setup").filter(|v| !v.is_null()) else {
        return Val::Missing;
    };
    match count_of(setup.get(field)) {
        Some(n) => plain(n as f64),
        None => Val::Unreadable,
    }
}

pub(crate) fn basis_text(report: &Value) -> Option<String> {
    let steady = report
        .get("basis")
        .and_then(|b| b.get("selected"))
        .and_then(Value::as_str)
        == Some("steady");
    Some(if steady { "steady" } else { "whole" }.to_string())
}

pub(crate) fn latency_text(report: &Value) -> Option<String> {
    match report.get("latency_basis").filter(|b| b.is_object()) {
        Some(b) => b
            .get("selected")
            .and_then(Value::as_str)
            .map(str::to_string),
        None => Some("header".to_string()),
    }
}

/// 비교 파일의 (방식, 새 연결 수) 글자. `connections`가 없는 run은 둘 다 빈 글자,
/// 안쪽 None = 리포트에서 읽지 못함.
pub(crate) fn connection_cells(report: &Value) -> [Option<String>; 2] {
    connection_want(report).unwrap_or_else(|| [Some(String::new()), Some(String::new())])
}

/// `steps`에 글자 `step_id`가 없는 줄이 있음.
pub(crate) fn has_unnamed_step(steps: Option<&Value>) -> bool {
    steps.and_then(Value::as_array).is_some_and(|steps| {
        steps
            .iter()
            .any(|s| s.get("step_id").and_then(Value::as_str).is_none())
    })
}

/// `steps`에 `MAX_STEP_ID_BYTES`를 넘는 `step_id`가 있음.
pub(crate) fn has_long_step_id(steps: Option<&Value>) -> bool {
    steps.and_then(Value::as_array).is_some_and(|steps| {
        steps.iter().any(|s| {
            s.get("step_id")
                .and_then(Value::as_str)
                .is_some_and(|id| id.len() > MAX_STEP_ID_BYTES)
        })
    })
}

/// 스텝 묶음을 만들 수 없는 사유: steps 없음 → 너무 많음 → id 없음 → id가 너무 김.
pub(crate) fn steps_reason(reports: &[Value]) -> Option<&'static str> {
    if reports
        .iter()
        .any(|r| !r.get("steps").is_some_and(Value::is_array))
    {
        Some(REASON_NO_STEPS)
    } else if reports.iter().any(|r| too_many_steps(r.get("steps"))) {
        Some(REPORT_STEPS_TOO_MANY)
    } else if reports.iter().any(|r| has_unnamed_step(r.get("steps"))) {
        Some(REASON_STEP_NO_ID)
    } else if reports.iter().any(|r| has_long_step_id(r.get("steps"))) {
        Some(REASON_STEP_ID_TOO_LONG)
    } else {
        None
    }
}

/// 리포트가 2..=`MAX_RUNS`개가 아니거나 run id 수가 다르거나 기준이 범위 밖이면 불일치 한 줄.
pub(crate) fn run_shape_item(
    reports: &[Value],
    run_ids: &[String],
    base: usize,
    label: impl FnOnce() -> String,
) -> Option<Item> {
    let n = reports.len();
    if (2..=MAX_RUNS).contains(&n) && run_ids.len() == n && base < n {
        return None;
    }
    Some(export_item(
        label(),
        Unit::Count,
        0.0,
        f64::NAN,
        Verdict::Mismatch,
        Some("run이 2~3개가 아니거나 리포트·run id 수가 다름".to_string()),
    ))
}

/// 한 리포트의 스텝 id → 그 줄. 같은 id가 둘이면 None.
pub(crate) fn step_index(report: &Value) -> HashMap<&str, Option<&Value>> {
    id_index(report.get("steps"))
}

/// 스텝 줄 배열의 `step_id` → 그 줄. 같은 id가 둘이면 None.
pub(crate) fn id_index(steps: Option<&Value>) -> HashMap<&str, Option<&Value>> {
    let mut map = HashMap::new();
    let named = steps
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|s| Some((s.get("step_id").and_then(Value::as_str)?, s)));
    for (id, s) in named {
        map.entry(id).and_modify(|e| *e = None).or_insert(Some(s));
    }
    map
}

fn summary_lines(reports: &[Value], base: usize) -> Vec<Line> {
    SUMMARY_METRICS
        .iter()
        .map(|&m| {
            let vals = reports.iter().map(|r| summary_val(r, m)).collect();
            let time = m != "rps" && m != "error_rate";
            let absent = vec![false; reports.len()];
            num_line(m.to_string(), Kind::Summary, time, vals, absent, base, true)
        })
        .collect()
}

pub(crate) fn step_ids(indexes: &[HashMap<&str, Option<&Value>>]) -> BTreeSet<String> {
    indexes
        .iter()
        .flat_map(|m| m.keys().map(|k| k.to_string()))
        .collect()
}

fn step_lines(
    reports: &[Value],
    indexes: &[HashMap<&str, Option<&Value>>],
    base: usize,
) -> Vec<Line> {
    let mut out = Vec::new();
    for id in step_ids(indexes) {
        for metric in STEP_METRICS {
            let (vals, absent): (Vec<Val>, Vec<bool>) = reports
                .iter()
                .zip(indexes)
                .map(|(r, idx)| indexed_step_val(r, idx, &id, metric))
                .unzip();
            let key = format!("{STEP_PREFIX}{id}:{metric}");
            out.push(num_line(key, Kind::Step, true, vals, absent, base, true));
        }
    }
    out
}

fn setup_lines(reports: &[Value], base: usize) -> Vec<Line> {
    KEYS_SETUP
        .iter()
        .zip(["ok", "failed"])
        .map(|(key, field)| {
            let vals = reports.iter().map(|r| setup_val(r, field)).collect();
            let absent = vec![false; reports.len()];
            num_line(
                key.to_string(),
                Kind::Setup,
                false,
                vals,
                absent,
                base,
                false,
            )
        })
        .collect()
}

enum Slot<'a> {
    /// 이 파일에 있을 까닭이 없는 묶음(spec R10).
    Absent,
    /// 리포트를 읽지 못해 줄을 만들 수 없는 묶음: 사유가 붙은 한 줄.
    Dead(&'static str),
    Live(Bundle<'a>),
}

impl<'a> Slot<'a> {
    fn live(&mut self) -> Option<&mut Bundle<'a>> {
        match self {
            Slot::Live(b) => Some(b),
            _ => None,
        }
    }

    fn is_dead(&self) -> bool {
        matches!(self, Slot::Dead(_))
    }
}

struct Slots<'a> {
    sv: Slot<'a>,
    sc: Slot<'a>,
    tv: Slot<'a>,
    tc: Slot<'a>,
    uv: Slot<'a>,
    uc: Slot<'a>,
    bs: Slot<'a>,
}

impl<'a> Slots<'a> {
    /// 줄이 속한 (값 묶음, 변화율 묶음). 기준 줄은 한 묶음이 둘을 다 맡는다.
    fn pair(&mut self, kind: Kind) -> (Option<&mut Bundle<'a>>, Option<&mut Bundle<'a>>) {
        match kind {
            Kind::Summary => (self.sv.live(), self.sc.live()),
            Kind::Step => (self.tv.live(), self.tc.live()),
            Kind::Setup => (self.uv.live(), self.uc.live()),
            Kind::Basis => (self.bs.live(), None),
        }
    }

    /// 머리글 이상·모르는 줄을 담는 묶음: 요약 값, 그것이 죽었으면 살아 있는 첫 묶음.
    fn home(&mut self) -> Option<&mut Bundle<'a>> {
        for slot in [&mut self.sv, &mut self.tv, &mut self.uv, &mut self.bs] {
            if let Slot::Live(b) = slot {
                return Some(b);
            }
        }
        None
    }
}

struct Env<'a> {
    ids: &'a [String],
    /// run마다 값 칸의 머리글 글자.
    names: &'a [String],
    /// run마다 변화율 칸의 머리글 글자(기준 run의 것은 쓰지 않는다).
    delta_names: &'a [String],
    base: usize,
}

fn put_values(
    b: &mut Bundle<'_>,
    line: &Line,
    row: &[String],
    idx: &HashMap<&str, usize>,
    env: &Env<'_>,
    seen: &mut Seen,
) {
    let (mut steady, mut whole) = (false, false);
    let shown_key = masked(&line.key, env.ids);
    for (i, name) in env.names.iter().enumerate() {
        let got = lookup(idx, row, name);
        let want = line.value_want.get(i).and_then(Option::as_deref);
        let same = matches!((got, want), (Some(g), Some(w)) if g == w);
        let shown_got = got.map(|g| masked(g, env.ids));
        let shown_want = want.map(|w| masked(w, env.ids));
        b.cell_shown(
            &shown_key,
            RUN_COLS.get(i).copied().unwrap_or("run"),
            same,
            shown_got.as_deref(),
            shown_want.as_deref(),
        );
        if !same {
            continue;
        }
        let blank = line.vals.get(i) == Some(&Val::Missing);
        let gone = line.absent.get(i).copied().unwrap_or(false);
        match line.kind {
            Kind::Summary | Kind::Step if line.time && blank && !gone => seen.missing_time = true,
            _ => {}
        }
        if line.kind == Kind::Step && gone {
            seen.one_sided_step = true;
        }
        if line.kind == Kind::Setup && blank {
            seen.no_setup_blank = true;
        }
        if line.kind == Kind::Basis && line.key == KEY_BASIS {
            steady |= got == Some("steady");
            whole |= got == Some("whole");
        }
    }
    if steady && whole {
        seen.mixed_basis = true;
    }
}

fn put_deltas(
    b: &mut Bundle<'_>,
    line: &Line,
    row: &[String],
    idx: &HashMap<&str, usize>,
    env: &Env<'_>,
    seen: &mut Seen,
) {
    let shown_key = masked(&line.key, env.ids);
    for (i, name) in env.delta_names.iter().enumerate() {
        if i == env.base {
            continue;
        }
        let got = lookup(idx, row, name);
        let (c, want) = match line.delta.get(i) {
            Some((c, w)) => (*c, w.as_deref()),
            None => (Change::Unreadable, None),
        };
        let same = matches!((got, want), (Some(g), Some(w)) if g == w);
        let shown_got = got.map(|g| masked(g, env.ids));
        let shown_want = want.map(|w| masked(w, env.ids));
        b.cell_shown(
            &shown_key,
            DELTA_COLS.get(i).copied().unwrap_or("delta_pct run"),
            same,
            shown_got.as_deref(),
            shown_want.as_deref(),
        );
        let Some(g) = got.filter(|_| same) else {
            continue;
        };
        match g {
            "" => {
                if line.error_rate && matches!(c, Change::NoBase { .. }) {
                    seen.zero_base_rate = true;
                }
            }
            "capped" => seen.capped = true,
            "0.000000" | "-0.000000" => {}
            _ => seen.nonzero_pct = true,
        }
    }
}

fn compare_line(
    slots: &mut Slots<'_>,
    line: &Line,
    row: &[String],
    idx: &HashMap<&str, usize>,
    width: usize,
    env: &Env<'_>,
    seen: &mut Seen,
) {
    let (vb, cb) = slots.pair(line.kind);
    let Some(vb) = vb else { return };
    put_values(vb, line, row, idx, env, seen);
    if row.len() > width {
        let shown = masked(&line.key, env.ids);
        vb.extra(&shown, || format!("{}: 남는 칸", clip_text(&shown)));
    }
    match cb {
        Some(cb) => put_deltas(cb, line, row, idx, env, seen),
        None => put_deltas(vb, line, row, idx, env, seen),
    }
}

/// 파일에 통째로 없는 줄: 그 줄이 기다리던 칸이 모두 어긋난다.
fn missing_line(slots: &mut Slots<'_>, line: &Line, env: &Env<'_>) {
    let shown_key = masked(&line.key, env.ids).into_owned();
    let shown = |want: &Option<String>| want.as_deref().map(|w| masked(w, env.ids).into_owned());
    let mut values = ExpRow {
        key: shown_key.clone(),
        cells: Vec::new(),
        dup: false,
    };
    for (i, want) in line.value_want.iter().enumerate() {
        values.cells.push(exp_cell(
            RUN_COLS.get(i).copied().unwrap_or("run"),
            shown(want),
        ));
    }
    let mut deltas = ExpRow {
        key: shown_key.clone(),
        cells: Vec::new(),
        dup: false,
    };
    for (i, (_, want)) in line.delta.iter().enumerate() {
        if i != env.base {
            deltas.cells.push(exp_cell(
                DELTA_COLS.get(i).copied().unwrap_or("delta_pct run"),
                shown(want),
            ));
        }
    }
    let text = || format!("{}: 파일에 없는 줄", clip_text(&shown_key));
    let (vb, cb) = slots.pair(line.kind);
    match (vb, cb) {
        (Some(vb), Some(cb)) => {
            vb.missing_rows(text, std::slice::from_ref(&values));
            cb.missing_rows(text, std::slice::from_ref(&deltas));
        }
        (Some(vb), None) => {
            values.cells.extend(deltas.cells);
            vb.missing_rows(text, std::slice::from_ref(&values));
        }
        _ => {}
    }
}

/// 어느 줄에도 맞지 않는 파일의 줄(빈 줄 포함)을 담을 자리로 보낸다.
fn route_unknown(slots: &mut Slots<'_>, key: Option<&str>, ids: &[String]) {
    let Some(k) = key else {
        if let Some(b) = slots.home() {
            b.extra("", || "빈 줄".to_string());
        }
        return;
    };
    if slots.sv.is_dead() && SUMMARY_METRICS.contains(&k) {
        return;
    }
    let shown = masked(k, ids);
    let text = || format!("모르는 줄: {}", clip_text(&shown));
    if k.starts_with(STEP_PREFIX) {
        if slots.tv.is_dead() {
            return;
        }
        if let Some(b) = slots.tv.live() {
            b.extra(&shown, text);
            return;
        }
    } else if KEYS_SETUP.contains(&k) {
        if let Some(b) = slots.uv.live() {
            b.extra(&shown, text);
            return;
        }
    }
    if let Some(b) = slots.home() {
        b.extra(&shown, text);
    }
}

pub(crate) fn is_object_in_all(reports: &[Value], key: &str) -> bool {
    reports
        .iter()
        .all(|r| r.get(key).is_some_and(Value::is_object))
}

/// CSV 한 파일을 맞댄다. `rows` = `parse_csv`의 출력, `reports`·`run_ids`는 만든 순서(길이 2..=`MAX_RUNS`, 같아야 한다).
/// 안에서 `Budget` 하나를 만들어 그 파일의 묶음들이 함께 쓴다.
pub fn compare_compare_csv(
    rows: &[Vec<String>],
    reports: &[Value],
    run_ids: &[String],
    base: usize,
    keep_checks: bool,
) -> (Compared, Seen) {
    let mut seen = Seen::default();
    if let Some(item) = run_shape_item(reports, run_ids, base, || {
        csv_label(base, "run 구성이 맞지 않음")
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
            file_tag(base),
            name,
            "",
            csv_label(base, name),
            keep_checks,
            &budget,
        )
    };

    let summary_dead = !is_object_in_all(reports, "summary");
    let steps_reason = steps_reason(reports);
    let step_rows = match steps_reason {
        Some(_) => Vec::new(),
        None => {
            let indexes: Vec<_> = reports.iter().map(step_index).collect();
            step_lines(reports, &indexes, base)
        }
    };
    let steps_live = !step_rows.is_empty();
    let setup_any = reports.iter().any(has_setup);
    let basis_any = reports
        .iter()
        .any(|r| r.get("basis").is_some_and(Value::is_object));
    let latency_any = reports
        .iter()
        .any(|r| r.get("latency_basis").is_some_and(Value::is_object));
    let connection_any = reports.iter().any(|r| connection_want(r).is_some());

    let mut lines: Vec<Line> = Vec::new();
    if !summary_dead {
        lines.extend(summary_lines(reports, base));
    }
    lines.extend(step_rows);
    if setup_any {
        lines.extend(setup_lines(reports, base));
    }
    if basis_any {
        let texts = reports.iter().map(basis_text).collect();
        lines.push(text_line(KEY_BASIS, texts));
    }
    if latency_any {
        let texts = reports.iter().map(latency_text).collect();
        lines.push(text_line(KEY_LATENCY_BASIS, texts));
    }
    if connection_any {
        let cells: Vec<_> = reports.iter().map(connection_cells).collect();
        for (i, key) in CONNECTION_ROWS.into_iter().enumerate() {
            let texts = cells.iter().map(|c| c[i].clone()).collect();
            lines.push(text_line(key, texts));
        }
    }

    let pair = |name_v: &'static str, name_c: &'static str, live: bool| {
        if live {
            (Slot::Live(make(name_v)), Slot::Live(make(name_c)))
        } else {
            (Slot::Absent, Slot::Absent)
        }
    };
    let (sv, sc) = if summary_dead {
        (Slot::Dead(REASON_NO_SUMMARY), Slot::Dead(REASON_NO_SUMMARY))
    } else {
        pair(BUNDLE_SUMMARY_VALUES, BUNDLE_SUMMARY_CHANGES, true)
    };
    let (tv, tc) = match steps_reason {
        Some(reason) => (Slot::Dead(reason), Slot::Dead(reason)),
        None => pair(BUNDLE_STEP_VALUES, BUNDLE_STEP_CHANGES, steps_live),
    };
    let (uv, uc) = pair(BUNDLE_SETUP_VALUES, BUNDLE_SETUP_CHANGES, setup_any);
    let bs = if basis_any || latency_any || connection_any {
        Slot::Live(make(BUNDLE_BASIS))
    } else {
        Slot::Absent
    };
    let mut slots = Slots {
        sv,
        sc,
        tv,
        tc,
        uv,
        uc,
        bs,
    };

    let names: Vec<String> = run_ids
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
    let delta_names: Vec<String> = run_ids.iter().map(|id| format!("delta_pct {id}")).collect();
    let mut known: Vec<&str> = vec![KEY_METRIC];
    known.extend(names.iter().map(String::as_str));
    known.extend(
        delta_names
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != base)
            .map(|(_, d)| d.as_str()),
    );
    let env = Env {
        ids: run_ids,
        names: &names,
        delta_names: &delta_names,
        base,
    };

    let head: &[String] = rows.first().map_or(&[], Vec::as_slice);
    let body: &[Vec<String>] = rows.get(1..).unwrap_or(&[]);
    let idx = match slots.home() {
        Some(b) => analyze_header(b, head, &known, run_ids),
        None => header_index(head),
    };

    let mut by_key: HashMap<&str, usize> = HashMap::new();
    for (i, l) in lines.iter().enumerate() {
        by_key.entry(l.key.as_str()).or_insert(i);
    }
    let mut line_seen = vec![false; lines.len()];
    for row in body {
        let key = row.first().map(String::as_str);
        let Some(i) = key.and_then(|k| by_key.get(k).copied()) else {
            route_unknown(&mut slots, key, run_ids);
            continue;
        };
        match (line_seen.get_mut(i), lines.get(i)) {
            (Some(done), Some(line)) if !*done => {
                *done = true;
                compare_line(&mut slots, line, row, &idx, head.len(), &env, &mut seen);
            }
            _ => {
                let shown = masked(key.unwrap_or(""), run_ids);
                let own = lines.get(i).and_then(|l| slots.pair(l.kind).0);
                let bundle = match own {
                    Some(b) => Some(b),
                    None => slots.home(),
                };
                if let Some(b) = bundle {
                    b.extra(&shown, || {
                        format!("같은 열쇠의 줄이 둘: {}", clip_text(&shown))
                    });
                }
            }
        }
    }
    for (line, done) in lines.iter().zip(&line_seen) {
        if !done {
            missing_line(&mut slots, line, &env);
        }
    }

    let mut items = Vec::new();
    let mut checks = Vec::new();
    let Slots {
        sv,
        sc,
        tv,
        tc,
        uv,
        uc,
        bs,
    } = slots;
    let ordered = [
        (BUNDLE_SUMMARY_VALUES, sv),
        (BUNDLE_SUMMARY_CHANGES, sc),
        (BUNDLE_STEP_VALUES, tv),
        (BUNDLE_STEP_CHANGES, tc),
        (BUNDLE_SETUP_VALUES, uv),
        (BUNDLE_SETUP_CHANGES, uc),
        (BUNDLE_BASIS, bs),
    ];
    for (name, slot) in ordered {
        match slot {
            Slot::Live(b) => {
                let (item, c) = b.finish();
                items.push(item);
                checks.extend(c);
            }
            Slot::Dead(reason) => items.push(no_rows_item(file_tag(base), "", name, reason)),
            Slot::Absent => {}
        }
    }
    let out = Compared {
        items,
        checks,
        dropped: budget.dropped(),
    };
    (out, seen)
}

/// 기준 run 하나의 받은 파일(`compare.csv`·`compare.xlsx`). `Err`는 보고서에 적을 사유 글.
pub struct CompareFile {
    pub base: usize,
    pub csv: Result<Vec<u8>, String>,
    pub xlsx: Result<Vec<u8>, String>,
}

fn unreadable_item(label: String, reason: &str) -> Item {
    export_item(
        label,
        Unit::Count,
        0.0,
        f64::NAN,
        Verdict::Mismatch,
        Some(reason.to_string()),
    )
}

/// 기준 순서대로 기준마다 CSV 줄, 이어서 XLSX 줄을 잇고, 이어서 비교 진단 CSV 줄, 끝에 「기다린 갈래」 줄을 붙인다(`case_id`가 아는 넷일 때).
/// 읽지 못한 파일은 「파일을 읽지 못함」 한 줄.
/// 남기는 맞댄 칸은 시험 하나에 `MAX_CASE_CHECKS`개까지다.
pub fn compare_export_items(
    files: &[CompareFile],
    insights_csv: &Result<Vec<u8>, String>,
    reports: &[Value],
    run_ids: &[String],
    case_id: &str,
    keep_checks: bool,
) -> Compared {
    let mut out = Compared {
        items: Vec::new(),
        checks: Vec::new(),
        dropped: 0,
    };
    let mut seen = Seen::default();
    for f in files {
        let rows = match &f.csv {
            Ok(bytes) => read_csv_rows(bytes).map_err(str::to_string),
            Err(reason) => Err(reason.clone()),
        };
        match rows {
            Ok(rows) => {
                let (c, s) = compare_compare_csv(&rows, reports, run_ids, f.base, keep_checks);
                seen.merge(s);
                absorb(&mut out, c);
            }
            Err(reason) => out.items.push(unreadable_item(
                csv_label(f.base, "파일을 읽지 못함"),
                &reason,
            )),
        }
        let book = match &f.xlsx {
            Ok(bytes) => read_xlsx_sheets(bytes, &COMPARE_READ_SHEETS)
                .map_err(|e| xlsx_reason(e).to_string()),
            Err(reason) => Err(reason.clone()),
        };
        match book {
            Ok(book) => {
                let (c, s) = compare_compare_xlsx(&book, reports, run_ids, f.base, keep_checks);
                seen.merge(s);
                absorb(&mut out, c);
            }
            Err(reason) => out.items.push(unreadable_item(
                xlsx_label(f.base, "파일을 읽지 못함"),
                &reason,
            )),
        }
    }
    let insights = match insights_csv {
        Ok(bytes) => read_csv_rows(bytes).map_err(str::to_string),
        Err(reason) => Err(reason.clone()),
    };
    match insights {
        Ok(rows) => absorb(
            &mut out,
            compare_compare_insights_csv(&rows, reports, run_ids, keep_checks),
        ),
        Err(reason) => out.items.push(unreadable_item(
            format!("{COMPARE_INSIGHTS_TAG} · 파일을 읽지 못함"),
            &reason,
        )),
    }
    if let Some(item) = branch_item(case_id, &seen) {
        out.items.push(item);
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

/// 시험 id가 기다리는 갈래 가운데 `seen`에 없는 것으로 줄을 만든다. 아는 id가 아니면 None.
pub fn branch_item(case_id: &str, seen: &Seen) -> Option<Item> {
    let branches: Vec<(bool, &str)> = match case_id {
        "cmp_change" => vec![
            (seen.nonzero_pct, "0이 아닌 변화율"),
            (seen.missing_time, "값 없음으로 빈 시간 칸"),
            (seen.zero_base_rate, "기준이 0이라 빈 오류율 변화율"),
            (seen.new_text, "▲ 신규 칸"),
        ],
        "cmp_steps" => vec![
            (seen.one_sided_step, "한쪽 run에만 있는 스텝 줄"),
            (seen.same_text, "동일 칸"),
        ],
        "cmp_setup" => vec![
            (seen.mixed_basis, "steady와 whole이 함께 든 기준 줄"),
            (seen.no_setup_blank, "준비 없는 run의 빈 준비 칸"),
            (seen.setup_sheet, "Setup 시트"),
        ],
        "cmp_over60" => vec![
            (seen.capped, "capped 칸"),
            (seen.capped_up, "▲ — 칸"),
            (seen.capped_down, "▼ — 칸"),
        ],
        _ => return None,
    };
    let details: Vec<String> = branches
        .iter()
        .filter(|(seen, _)| !seen)
        .map(|(_, name)| format!("나오지 않음: {name}"))
        .collect();
    let verdict = if details.is_empty() {
        Verdict::Match
    } else {
        Verdict::Mismatch
    };
    let mut item = export_item(
        BRANCH_LABEL.to_string(),
        Unit::Count,
        0.0,
        details.len() as f64,
        verdict,
        Some(format!("기다린 갈래 {}", branches.len())),
    );
    item.cells = Some(branches.len() as u64);
    item.details = details;
    Some(item)
}
