//! 비교 내보내기가 약속하는 지표 값과 변화율을 리포트 둘에서 따로 계산한다.
//! 컨트롤러의 계산을 부르지 않고 같은 약속을 다시 구현한다.

use serde_json::Value;

use crate::exports::{STAT_COLUMNS, capped_flag};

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

fn count_of(v: Option<&Value>) -> Option<u64> {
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
    let (count, errors) = (
        count.and_then(Value::as_u64),
        errors.and_then(Value::as_u64),
    );
    if default_passed(report) && count.is_some() && count == errors {
        return Val::Missing;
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
