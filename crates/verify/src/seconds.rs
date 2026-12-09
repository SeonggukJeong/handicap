use std::collections::BTreeMap;

use serde_json::Value;

use crate::compare::last_us;
use crate::record::{CaseLog, Ending, Record};

const MICROS_PER_SEC: u64 = 1_000_000;

pub(crate) fn second_of(us: u64) -> i64 {
    (us / MICROS_PER_SEC) as i64
}

/// 그 로그의 기준 초(UNIX 초): `wall_read_us`가 가장 작은 기록의 초. 기록이 없으면 None.
pub fn base_second(log: &CaseLog) -> Option<i64> {
    log.records
        .iter()
        .map(|r| r.wall_read_us)
        .min()
        .map(second_of)
}

/// (기준 초, 마지막 응답 초): 기준 초는 `base_second`, 끝은 내보낸 시각이 있는 기록의 가장 늦은 초.
/// 내보낸 기록이 하나도 없으면 끝도 기준 초. 기록이 없으면 None.
pub fn request_span(log: &CaseLog) -> Option<(i64, i64)> {
    let base = base_second(log)?;
    let last = log
        .records
        .iter()
        .filter_map(|r| r.wall_sent_us)
        .max()
        .map_or(base, second_of);
    Some((base, last))
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TruthSecond {
    pub count: u64,
    pub errors: u64,
    pub status: BTreeMap<u16, u64>,
    /// 그 초의 표본(µs) — `in_sample`이 고른 기록의 `last_us`.
    pub samples: Vec<u64>,
    /// 표본 가운데 새 연결 요청 수.
    pub new_conn: u64,
}

/// 응답을 내보낸 벽시계 초(`wall_sent_us ÷ 1,000,000`)로 묶는다. `wall_sent_us`가 없는 기록은 뺀다.
/// `is_error`: 그 기록이 오류인가. `in_sample`: 그 기록이 보는 표본에 드는가.
pub fn truth_seconds(
    records: &[&Record],
    is_error: &dyn Fn(&Record) -> bool,
    in_sample: &dyn Fn(&Record) -> bool,
) -> BTreeMap<i64, TruthSecond> {
    let mut m: BTreeMap<i64, TruthSecond> = BTreeMap::new();
    for r in records {
        let Some(sent) = r.wall_sent_us else { continue };
        let s = m.entry(second_of(sent)).or_default();
        s.count += 1;
        if is_error(r) {
            s.errors += 1;
        }
        if r.ending == Ending::Responded {
            *s.status.entry(r.status).or_default() += 1;
        }
        if in_sample(r)
            && let Some(us) = last_us(r)
        {
            s.samples.push(us);
            if r.first_on_conn {
                s.new_conn += 1;
            }
        }
    }
    m
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReportSecond {
    /// 그 초의 `windows` 줄 수.
    pub rows: u64,
    pub count: f64,
    pub errors: f64,
    pub status: BTreeMap<u16, f64>,
    /// `status_counts`가 없거나 키가 숫자가 아닌 줄이 있다.
    pub status_unreadable: bool,
    pub n: f64,
    /// 줄이 하나일 때만 Some. `mean_us`는 키가 없으면 None.
    pub mean_us: Option<f64>,
    pub p50_ms: Option<f64>,
    pub p95_ms: Option<f64>,
    pub p99_ms: Option<f64>,
    /// 그 초의 `windows` 줄 가운데 `capped`가 참인 줄이 있다.
    pub capped: bool,
}

fn num(row: &Value, key: &str) -> f64 {
    row.get(key).and_then(Value::as_f64).unwrap_or(f64::NAN)
}

fn only_row(row: &Value, key: &str) -> Option<f64> {
    row.get(key).and_then(Value::as_f64)
}

/// 리포트의 `windows`를 `ts_second`로 묶는다. `windows`가 없거나 배열이 아니면 None.
/// 숫자 칸이 없는 줄은 그 칸을 NaN으로 더한다. `ts_second`가 없는 줄은 묶을 수 없어 뺀다.
/// `ts_second`가 `span` 밖인 줄은 맵에 넣지 않고 줄 수만 센다(둘째 값).
pub fn report_seconds(
    report: &Value,
    span: &std::ops::RangeInclusive<i64>,
) -> Option<(BTreeMap<i64, ReportSecond>, usize)> {
    let windows = report.get("windows")?.as_array()?;
    let mut m: BTreeMap<i64, ReportSecond> = BTreeMap::new();
    let mut stray = 0usize;
    for w in windows {
        let Some(ts) = w.get("ts_second").and_then(Value::as_i64) else {
            continue;
        };
        if !span.contains(&ts) {
            stray += 1;
            continue;
        }
        let s = m.entry(ts).or_default();
        s.rows += 1;
        s.count += num(w, "count");
        s.errors += num(w, "error_count");
        s.n += num(w, "n");
        s.capped |= w.get("capped").and_then(Value::as_bool) == Some(true);
        match w.get("status_counts").and_then(Value::as_object) {
            Some(codes) => {
                for (k, v) in codes {
                    match k.parse::<u16>() {
                        Ok(c) => {
                            *s.status.entry(c).or_insert(0.0) += v.as_f64().unwrap_or(f64::NAN);
                        }
                        Err(_) => s.status_unreadable = true,
                    }
                }
            }
            None => s.status_unreadable = true,
        }
        let single = s.rows == 1;
        s.mean_us = only_row(w, "mean_us").filter(|_| single);
        s.p50_ms = only_row(w, "p50_ms").filter(|_| single);
        s.p95_ms = only_row(w, "p95_ms").filter(|_| single);
        s.p99_ms = only_row(w, "p99_ms").filter(|_| single);
    }
    Some((m, stray))
}

/// 경계 피하기 시험의 기록 가운데, 쓰기 전 시각의 초 안 위치가 `[margin, 1000 − margin)` 밖이거나
/// 쓴 뒤 시각이 다른 초인 기록 수. `wall_sent_us`가 없는 기록은 세지 않는다.
pub fn off_zone(records: &[&Record], margin_ms: u32) -> u64 {
    debug_assert!((1..=250).contains(&margin_ms), "{margin_ms}");
    let lo = u64::from(margin_ms) * 1_000;
    let hi = MICROS_PER_SEC - lo;
    records
        .iter()
        .filter(|r| {
            let Some(sent) = r.wall_sent_us else {
                return false;
            };
            let pos = sent % MICROS_PER_SEC;
            let crossed = r
                .wall_after_us
                .is_some_and(|a| second_of(a) != second_of(sent));
            pos < lo || pos >= hi || crossed
        })
        .count() as u64
}
