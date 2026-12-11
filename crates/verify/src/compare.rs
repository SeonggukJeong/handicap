use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::cases::{
    CaseSpec, Fanout, LatencyMode, MARK_DONE, MARK_KIND_A, MARK_KIND_B, MARK_KIND_C, STEP_ID,
    Shape, Structure,
};
use crate::record::{CaseLog, Ending, Record};
use crate::report::{fmt_diff, fmt_value};
use crate::seconds::{
    ReportSecond, TruthSecond, base_second, off_zone, report_seconds, second_of, truth_seconds,
};
use crate::stats::{TruthStats, nearest_rank, stdev_us, truth_stats};
use crate::structure::{
    TAG_PROBLEM_REASON, by_range, distinct_vus, expected_order, iter_duplicates, iter_gap_vus,
    iter_holes_before_tail, loop_index_counts, order_violations, out_of_range, parallel_groups,
    setup_truth, shard_ranges, tag_problem, vu_overlaps,
};
use crate::tolerance::{Stat, Tolerances};
use crate::tools::{Lat, Values};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unit {
    Count,
    Micros,
    Millis,
    PerSec,
    /// 초의 수. 글자 모양은 `Count`와 같다.
    Seconds,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict {
    Match,
    Mismatch,
}

/// 기준값(`truth`)이 어디서 왔는가.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reference {
    /// 정답 서버 기록에서 계산한 값.
    TruthServer,
    /// Handicap 리포트의 요청 수(합계 항등식).
    HandicapTotal,
    /// 정해 둔 기대값.
    Expected,
}

/// 기준값과 맞대는 값(`measured`)을 누가 냈는가.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    Handicap,
    TruthServer,
}

#[derive(Clone, Debug)]
pub struct Item {
    pub label: String,
    pub unit: Unit,
    pub truth: f64,
    /// 리포트에 값이 없으면 NaN.
    pub measured: f64,
    pub lower: Option<f64>,
    pub upper: Option<f64>,
    pub verdict: Verdict,
    pub note: Option<String>,
    pub reference: Reference,
    pub measured_by: Source,
    /// 보고서의 소제목. None = 소제목 없음(기존 시험).
    pub section: Option<String>,
    /// 띠로 판정하는 항목의 (아래 한계, 위 한계). Some이면 truth = 아래 한계.
    pub band: Option<(f64, f64)>,
    /// 내보낸 파일의 묶음 줄에서 맞댄 칸 수. 그 밖의 줄은 None.
    pub cells: Option<u64>,
    /// 어긋난 칸의 목록(묶음 줄만). 그 밖의 줄은 비어 있다.
    pub details: Vec<String>,
}

pub enum CaseOutcome {
    Compared(Vec<Item>),
    ExecFailed(String),
    /// 시험 조건을 이 대상에서 만들 수 없어 돌리지 않았다. 판정이 아니다.
    Skipped(String),
}

const NO_UPPER_NOTE: &str = "위쪽은 판정하지 않음(새 연결 요청 포함)";
const TOO_FEW_FOR_RATE: &str = "처리량을 계산할 요청이 부족함";
const REDIRECT_NOTE: &str = "위쪽은 판정하지 않음(리다이렉트 응답을 받고 다시 보내는 시간 포함)";
pub const NO_TABLE_NOTE: &str = "위쪽은 판정하지 않음(이 판의 판정 대상이 아님)";
/// 초별 p99의 위쪽은 어느 판에서도 판정하지 않는다(전체 판 실측에서 한 초가 +5.535ms 벌어졌다).
pub const SECOND_P99_NOTE: &str = "위쪽은 판정하지 않음(한 초의 p99는 위쪽 표본 몇 개가 정함)";
pub const STDEV_NOT_JUDGED_NOTE: &str = "판정하지 않음(이 판의 판정 대상이 아님)";
/// 응답 시간 통계가 이 값(µs)으로 잘린다.
const CAP_US: u64 = 60_000_000;
/// 이 값(µs) 이상 `CAP_US` 미만인 응답은 잘림 여부를 가를 수 없다.
const NEAR_CAP_US: u64 = 59_000_000;
pub const NO_OVER60_REASON: &str = "60초를 넘는 응답이 기록되지 않음";
pub const NEAR_CAP_REASON: &str = "59초 이상 60초 미만인 응답이 있어 잘림을 판정할 수 없음";
const CAPPED_LABEL: &str = "잘림 표시";
const CAPPED_SECONDS_LABEL: &str = "잘림 표시가 붙은 초 수";

fn judge(
    label: String,
    unit: Unit,
    truth: f64,
    measured: f64,
    lower: Option<f64>,
    upper: Option<f64>,
    note: Option<String>,
) -> Item {
    let diff = measured - truth;
    let lower_ok = lower.is_none_or(|l| diff >= l);
    let upper_ok = upper.is_none_or(|u| diff <= u);
    Item {
        label,
        unit,
        truth,
        measured,
        lower,
        upper,
        verdict: if lower_ok && upper_ok {
            Verdict::Match
        } else {
            Verdict::Mismatch
        },
        note,
        reference: Reference::TruthServer,
        measured_by: Source::Handicap,
        section: None,
        band: None,
        cells: None,
        details: Vec::new(),
    }
}

fn sourced(mut item: Item, reference: Reference, measured_by: Source) -> Item {
    item.reference = reference;
    item.measured_by = measured_by;
    item
}

fn count_item(label: &str, truth: u64, measured: f64) -> Item {
    judge(
        label.to_string(),
        Unit::Count,
        truth as f64,
        measured,
        Some(0.0),
        Some(0.0),
        None,
    )
}

/// 줄들의 값을 더할 때 쓴다. 빈 줄의 합이 +0.0이 되도록 `fold(0.0, add)`로 부른다
/// (`Iterator::sum::<f64>()`은 빈 줄에서 -0.0을 돌려주고 그 값이 raw.json에 `-0.0`으로 찍힌다).
fn add(a: f64, b: f64) -> f64 {
    a + b
}

/// 줄들을 한 번 훑어 열쇠마다 `value` 칸의 합을 낸다. 열쇠가 없는 줄은 빠지고,
/// 값 칸이 없는 줄은 그 열쇠의 합에 NaN을 더한다. 합은 0.0에서 시작해 줄 순서대로 더한다.
fn sums_by_key<'a, K: Ord>(
    rows: impl IntoIterator<Item = &'a Value>,
    key: impl Fn(&'a Value) -> Option<K>,
    value: &str,
) -> BTreeMap<K, f64> {
    let mut m: BTreeMap<K, f64> = BTreeMap::new();
    for x in rows {
        if let Some(k) = key(x) {
            let e = m.entry(k).or_insert(0.0);
            *e = add(*e, x.get(value).map_or(f64::NAN, num));
        }
    }
    m
}

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}

fn non_null<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    v.get(key).filter(|x| !x.is_null())
}

fn status_label(code: u16) -> String {
    if code == 0 {
        "응답 없음(상태 0)".to_string()
    } else {
        format!("상태 코드 {code}")
    }
}

fn sample_prefix(name: &str, multiple: bool) -> &'static str {
    if !multiple {
        return "";
    }
    match name {
        "passed" => "통과한 요청 ",
        "failed" => "실패한 요청 ",
        _ => "모든 요청 ",
    }
}

/// 그 기록이 이름이 `name`인 표본에 드는가.
pub(crate) fn in_sample_record(r: &Record, name: &str) -> bool {
    r.head_us().is_some()
        && match name {
            "passed" => r.status < 400,
            "failed" => r.status >= 400,
            _ => true,
        }
}

fn subset_of<'a>(records: &[&'a Record], name: &str) -> Vec<&'a Record> {
    records
        .iter()
        .copied()
        .filter(|r| in_sample_record(r, name))
        .collect()
}

fn subset<'a>(log: &'a CaseLog, name: &str) -> Vec<&'a Record> {
    let all: Vec<&Record> = log.records.iter().collect();
    subset_of(&all, name)
}

const STATS: [Stat; 7] = [
    Stat::Min,
    Stat::Mean,
    Stat::P50,
    Stat::P90,
    Stat::P95,
    Stat::P99,
    Stat::Max,
];

/// 구조 시험이 맞대는 본문까지 통계(spec R10).
const STRUCTURE_STATS: [Stat; 5] = [Stat::Min, Stat::Mean, Stat::P50, Stat::P95, Stat::P99];

fn stat_label(s: Stat) -> &'static str {
    match s {
        Stat::Min => "최소",
        Stat::Mean => "평균",
        Stat::P50 => "p50",
        Stat::P90 => "p90",
        Stat::P95 => "p95",
        Stat::P99 => "p99",
        Stat::Max => "최대",
    }
}

fn stat_truth(t: &TruthStats, s: Stat) -> u64 {
    match s {
        Stat::Min => t.min_us,
        Stat::Mean => t.mean_us,
        Stat::P50 => t.p50_us,
        Stat::P90 => t.p90_us,
        Stat::P95 => t.p95_us,
        Stat::P99 => t.p99_us,
        Stat::Max => t.max_us,
    }
}

fn stat_key(s: Stat) -> &'static str {
    match s {
        Stat::Min => "min_us",
        Stat::Mean => "mean_us",
        Stat::P50 => "p50_us",
        Stat::P90 => "p90_us",
        Stat::P95 => "p95_us",
        Stat::P99 => "p99_us",
        Stat::Max => "max_us",
    }
}

/// 백분위 칸의 q(천분율). 최소·평균·최대는 이 규칙을 타지 않는다.
fn q_milli(s: Stat) -> Option<u64> {
    match s {
        Stat::P50 => Some(500),
        Stat::P90 => Some(900),
        Stat::P95 => Some(950),
        Stat::P99 => Some(990),
        Stat::Min | Stat::Mean | Stat::Max => None,
    }
}

/// 응답 시간 기준 하나(헤더까지 | 본문까지)의 맞대기 재료.
struct BasisSide<'a> {
    /// 「헤더까지」 | 「본문까지」.
    name: &'static str,
    /// 정답 서버 기록의 그 기준 값(µs). 값이 없는 기록은 빠진다.
    truth: Vec<u64>,
    /// 리포트의 그 기준 통계. None = 리포트에 없음.
    measured: Option<&'a Value>,
    /// 통계가 없을 때의 불일치 행 설명.
    missing_note: &'static str,
    a_us: &'a dyn Fn(&Tolerances, Stat) -> Option<u64>,
}

const NO_BASIS_STEPS: &str = "리포트에 스텝별 두 기준 응답 시간(latency_basis.steps)이 없음";
const NOT_BODY_BASIS: &str = "리포트의 응답 시간 기준이 본문까지가 아님";
const NO_SUMMARY_STATS: &str = "리포트에 응답 시간 통계가 없음(정답 서버 칸은 p50)";
const NO_STEP_BODY_STATS: &str = "리포트에 이 스텝의 본문까지 통계가 없음(정답 서버 칸은 p50)";
const NO_SAMPLE: &str = "리포트의 응답 시간 표본 표시가 없거나 알 수 없음";
const NO_UPPER_SETUP_NOTE: &str = "위쪽은 판정하지 않음(준비 스텝은 아래쪽만 본다)";

/// t_last − t_read (마이크로초).
pub(crate) fn last_us(r: &Record) -> Option<u64> {
    r.t_last
        .map(|l| u64::try_from(l.duration_since(r.t_read).as_micros()).unwrap_or(u64::MAX))
}

/// 리포트에 맞대는 응답 시간 표본은 `CAP_US`로 자른다.
pub(crate) fn capped(us: u64) -> u64 {
    us.min(CAP_US)
}

pub(crate) fn capped_last_us(r: &Record) -> Option<u64> {
    last_us(r).map(capped)
}

/// 리포트의 `latency_basis.steps` 배열. 블록이 없거나 기준이 본문까지가 아니면 Err.
fn basis_steps(report: &Value) -> Result<&Vec<Value>, String> {
    let block = non_null(report, "latency_basis").ok_or(NO_BASIS_STEPS)?;
    if block.get("selected").and_then(Value::as_str) != Some("body") {
        return Err(NOT_BODY_BASIS.to_string());
    }
    Ok(non_null(block, "steps")
        .and_then(Value::as_array)
        .ok_or(NO_BASIS_STEPS)?)
}

/// `step_id`가 id인 줄.
fn row_by_id<'a>(rows: Option<&'a Vec<Value>>, id: &str) -> Option<&'a Value> {
    rows?
        .iter()
        .find(|s| s.get("step_id").and_then(Value::as_str) == Some(id))
}

/// 리포트의 `latency_basis.steps`에서 스텝 id의 줄. 블록이 없으면 Err.
fn basis_step_of<'a>(report: &'a Value, step_id: &str) -> Result<Option<&'a Value>, String> {
    Ok(row_by_id(Some(basis_steps(report)?), step_id))
}

/// 리포트의 `latency_basis.steps`에서 이 시나리오 스텝의 줄. 블록이 없으면 Err.
fn basis_step(report: &Value) -> Result<Option<&Value>, String> {
    basis_step_of(report, STEP_ID)
}

pub const NO_REPORT_VALUE: &str = "리포트에 값이 없음";

/// 통계 블록의 `STATS` 순서 일곱 값(µs). 하나라도 없거나 수가 아니거나 유한하지 않거나 음수면 None.
fn read_stat_block(block: Option<&Value>) -> Option<[f64; 7]> {
    let block = block.filter(|b| b.is_object())?;
    let mut out = [0.0; 7];
    for (slot, s) in out.iter_mut().zip(STATS) {
        let v = block.get(stat_key(s)).and_then(Value::as_f64)?;
        if !v.is_finite() || v < 0.0 {
            return None;
        }
        *slot = v;
    }
    Some(out)
}

/// 도구 견주기의 Handicap 열. 리포트에 있어야 할 값이 없으면 Err(NO_REPORT_VALUE).
/// 요청 수·상태 코드는 기존 요청 수 줄(`compare_case`)과 같은 리포트(표본 목록의 첫째)에서, 응답 시간은
/// 「모든 요청」 표본의 리포트에서 읽는다(R9).
pub fn handicap_tool_values(
    spec: &CaseSpec,
    reports: &BTreeMap<String, Value>,
    truth_error_responses: u64,
) -> Result<Values, &'static str> {
    let has_all = spec.samples.contains(&"all");
    let report = spec
        .samples
        .first()
        .and_then(|n| reports.get(*n))
        .ok_or(NO_REPORT_VALUE)?;
    let requests = report
        .get("summary")
        .and_then(|s| s.get("count"))
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite() && *v >= 0.0)
        .ok_or(NO_REPORT_VALUE)?;
    let dist = report
        .get("status_distribution")
        .and_then(Value::as_object)
        .ok_or(NO_REPORT_VALUE)?;
    let mut codes = [0.0; 5];
    for (key, n) in dist {
        let slot = match key.parse::<u16>() {
            Ok(200) => 0,
            Ok(404) => 1,
            Ok(500) => 2,
            Ok(0) => 3,
            Ok(_) => 4,
            Err(_) if key.parse::<i64>().is_ok() => 4,
            Err(_) => continue,
        };
        codes[slot] = add(codes[slot], num(n));
    }
    if codes.iter().any(|c| !c.is_finite() || *c < 0.0) {
        return Err(NO_REPORT_VALUE);
    }
    if !has_all && truth_error_responses > 0 {
        return Ok(Values {
            requests,
            codes,
            body: Lat::NotApplicable,
            header: Lat::NotApplicable,
        });
    }
    let report = reports
        .get(if has_all { "all" } else { "" })
        .ok_or(NO_REPORT_VALUE)?;
    let step = basis_step(report)
        .map_err(|_| NO_REPORT_VALUE)?
        .ok_or(NO_REPORT_VALUE)?;
    let body = read_stat_block(report.get("summary").and_then(|s| non_null(s, "stats")))
        .ok_or(NO_REPORT_VALUE)?;
    let header = read_stat_block(non_null(step, "header")).ok_or(NO_REPORT_VALUE)?;
    Ok(Values {
        requests,
        codes,
        body: Lat::Stats(body),
        header: Lat::Stats(header),
    })
}

/// 표본 이름. 빈 글자면 리포트의 `sample.selected`를 따른다.
fn resolve_sample(name: &'static str, report: &Value) -> Result<&'static str, String> {
    if !name.is_empty() {
        return Ok(name);
    }
    match report
        .get("sample")
        .and_then(|s| s.get("selected"))
        .and_then(Value::as_str)
    {
        Some("passed") => Ok("passed"),
        Some("failed") => Ok("failed"),
        Some("all") => Ok("all"),
        _ => Err(NO_SAMPLE.to_string()),
    }
}

/// 스텝 줄 한쪽의 표본 수. 스텝 줄이 없으면 NaN, 그쪽이 null(표본 없음)이면 0.
fn side_count(step: Option<&Value>, side: &str) -> f64 {
    match step.map(|s| s.get(side).unwrap_or(&Value::Null)) {
        None => f64::NAN,
        Some(Value::Null) => 0.0,
        Some(v) => v.get("count").map_or(f64::NAN, num),
    }
}

/// stats의 통계 행(또는 통계가 없다는 불일치 한 줄).
fn stat_items(
    spec: &CaseSpec,
    prefix: &str,
    side: &BasisSide,
    k: u64,
    tol: &Tolerances,
    stats: &[Stat],
    out: &mut Vec<Item>,
) {
    let n = side.truth.len() as u64;
    let Some(truth) = truth_stats(side.truth.clone()) else {
        return;
    };
    let Some(measured) = side.measured else {
        out.push(Item {
            label: format!("{prefix}{} 응답 시간 통계", side.name),
            unit: Unit::Micros,
            truth: truth.p50_us as f64,
            measured: f64::NAN,
            lower: None,
            upper: None,
            verdict: Verdict::Mismatch,
            note: Some(side.missing_note.to_string()),
            reference: Reference::TruthServer,
            measured_by: Source::Handicap,
            section: None,
            band: None,
            cells: None,
            details: Vec::new(),
        });
        return;
    };
    for &stat in stats {
        let t = stat_truth(&truth, stat) as f64;
        let m = measured.get(stat_key(stat)).map_or(f64::NAN, num);
        let lower = -(t * 0.001 + 1.0);
        let gated = q_milli(stat).is_some_and(|q| 2 * k * 1000 >= n * (1000 - q));
        let skipped = spec.latency == LatencyMode::LowerOnly || stat == Stat::Max || gated;
        let a = if skipped {
            None
        } else {
            (side.a_us)(tol, stat)
        };
        let upper = a.map(|a| a as f64 + t * 0.001);
        let note = if skipped {
            Some(NO_UPPER_NOTE.to_string())
        } else if upper.is_none() {
            Some(NO_TABLE_NOTE.to_string())
        } else {
            None
        };
        let label = format!("{prefix}{} {}", side.name, stat_label(stat));
        if spec.over60 && stat == Stat::Max {
            out.push(sourced(
                judge(
                    label,
                    Unit::Micros,
                    CAP_US as f64,
                    m,
                    Some(0.0),
                    Some(0.0),
                    None,
                ),
                Reference::Expected,
                Source::Handicap,
            ));
            continue;
        }
        out.push(judge(label, Unit::Micros, t, m, Some(lower), upper, note));
    }
}

/// 본문까지 표준편차 한 줄. 정답 = 표본 기록의 본문까지 시간을 60초로 자른 표준편차.
fn stdev_item(
    spec: &CaseSpec,
    prefix: &str,
    records: &[&Record],
    summary: Option<&Value>,
    tol: &Tolerances,
) -> Option<Item> {
    let capped: Vec<u64> = records.iter().filter_map(|r| capped_last_us(r)).collect();
    let truth = stdev_us(&capped)?;
    let measured = summary
        .and_then(|s| s.get("stdev_us"))
        .map_or(f64::NAN, num);
    let limits = tol.stdev_a_us(spec.tol_id());
    let mut item = judge(
        format!("{prefix}본문까지 표준편차"),
        Unit::Micros,
        truth as f64,
        measured,
        limits.map(|(l, _)| -(l as f64)),
        limits.map(|(_, u)| u as f64),
        limits.is_none().then(|| STDEV_NOT_JUDGED_NOTE.to_string()),
    );
    if measured.is_nan() {
        item.verdict = Verdict::Mismatch;
    }
    Some(item)
}

/// 요약 통계의 `capped`가 참이면 1, 거짓이면 0, 없거나 불리언이 아니면 값 없음. 기대값 1.
fn capped_item(prefix: &str, summary: Option<&Value>) -> Item {
    let measured = summary
        .and_then(|s| s.get("capped"))
        .and_then(Value::as_bool)
        .map_or(f64::NAN, |b| if b { 1.0 } else { 0.0 });
    sourced(
        judge(
            format!("{prefix}{CAPPED_LABEL}"),
            Unit::Count,
            1.0,
            measured,
            Some(0.0),
            Some(0.0),
            None,
        ),
        Reference::Expected,
        Source::Handicap,
    )
}

/// 스텝별 본문까지 통계와 요약 통계의 일곱 칸 가운데 다른 칸 수(기대값 0).
/// 한쪽만 없으면 값 없음, 둘 다 없으면 0.
fn same_as_summary_item(prefix: &str, step_body: Option<&Value>, summary: Option<&Value>) -> Item {
    let (measured, note) = match (step_body, summary) {
        (None, None) => (0.0, None),
        (Some(b), Some(s)) => {
            let differ: Vec<&str> = STATS
                .iter()
                .filter(|&&st| {
                    let key = stat_key(st);
                    // 값이 없으면 NaN이라 다른 칸으로 센다.
                    b.get(key).map_or(f64::NAN, num) != s.get(key).map_or(f64::NAN, num)
                })
                .map(|&st| stat_label(st))
                .collect();
            let note = (!differ.is_empty()).then(|| format!("다른 칸: {}", differ.join(", ")));
            (differ.len() as f64, note)
        }
        _ => (f64::NAN, None),
    };
    sourced(
        judge(
            format!("{prefix}본문까지 스텝 통계 = 요약 통계"),
            Unit::Count,
            0.0,
            measured,
            Some(0.0),
            Some(0.0),
            note,
        ),
        Reference::Expected,
        Source::Handicap,
    )
}

/// 표본마다: 응답 시간 표본 수, 두 기준 표본 수(본문까지·헤더까지), 본문까지 일곱 통계
/// (값 = 리포트 요약, 정답 = t_last − t_read), 헤더까지 일곱 통계(값 = 스텝별 헤더까지,
/// 정답 = t_head − t_read), 스텝별 본문까지 = 요약.
fn latency_items(
    spec: &CaseSpec,
    log: &CaseLog,
    reports: &BTreeMap<String, Value>,
    tol: &Tolerances,
    out: &mut Vec<Item>,
) -> Result<(), String> {
    let multiple = spec.samples.len() > 1;
    for &name in spec.samples {
        let report = reports.get(name).unwrap_or(&Value::Null);
        let resolved = resolve_sample(name, report)?;
        let step = basis_step(report)?;
        let prefix = sample_prefix(name, multiple);
        let records = subset(log, resolved);
        let n = records.len() as u64;
        let k = records.iter().filter(|r| r.first_on_conn).count() as u64;
        let measured_n = report
            .get("windows")
            .and_then(Value::as_array)
            .map_or(f64::NAN, |w| {
                w.iter()
                    .map(|x| {
                        x.get("n")
                            .and_then(Value::as_u64)
                            .map_or(f64::NAN, |n| n as f64)
                    })
                    .fold(0.0, add)
            });
        out.push(count_item(
            &format!("{prefix}응답 시간 표본 수"),
            n,
            measured_n,
        ));

        let summary = report
            .get("summary")
            .and_then(|s| non_null(s, "stats"))
            .filter(|s| s.is_object());
        let step_side = |side: &str| {
            step.and_then(|s| non_null(s, side))
                .filter(|s| s.is_object())
        };
        let body = BasisSide {
            name: "본문까지",
            truth: records.iter().filter_map(|r| capped_last_us(r)).collect(),
            measured: summary,
            missing_note: NO_SUMMARY_STATS,
            a_us: &|t, st| t.body_a_us(spec.tol_id(), st),
        };
        let header = BasisSide {
            name: "헤더까지",
            truth: records
                .iter()
                .filter_map(|r| r.head_us())
                .map(capped)
                .collect(),
            measured: step_side("header"),
            missing_note: "리포트에 스텝별 헤더까지 통계가 없음(정답 서버 칸은 p50)",
            a_us: &|t, st| t.a_us(spec.tol_id(), st),
        };
        for (side, key) in [(&body, "body"), (&header, "header")] {
            out.push(count_item(
                &format!("{prefix}{} 표본 수", side.name),
                side.truth.len() as u64,
                side_count(step, key),
            ));
        }
        stat_items(spec, prefix, &body, k, tol, &STATS, out);
        if spec.stdev {
            out.extend(stdev_item(spec, prefix, &records, summary, tol));
        }
        if spec.over60 {
            out.push(capped_item(prefix, summary));
        }
        stat_items(spec, prefix, &header, k, tol, &STATS, out);
        out.push(same_as_summary_item(prefix, step_side("body"), summary));
    }
    Ok(())
}

/// (본문 구간 요청 수 항목, 본문 p50·p95·최대 항목).
fn download_items(log: &CaseLog, report: &Value, tol: &Tolerances) -> (Item, Vec<Item>) {
    let mut out = Vec::new();
    let responded_200: Vec<&Record> = log
        .records
        .iter()
        .filter(|r| r.ending == Ending::Responded && r.status == 200)
        .collect();
    let download = report
        .get("steps")
        .and_then(|s| s.get(0))
        .and_then(|s| non_null(s, "download"));
    let measured_count = download.and_then(|d| d.get("count")).map_or(f64::NAN, num);
    let count = count_item(
        "본문 구간 요청 수",
        responded_200.len() as u64,
        measured_count,
    );
    let truth = truth_stats(
        responded_200
            .iter()
            .filter_map(|r| r.body_us())
            .map(capped)
            .collect(),
    );
    let band = (tol.b_ms() + 1) as f64;
    let pairs: [(&str, &str, Option<u64>); 3] = [
        ("본문 p50", "p50_ms", truth.as_ref().map(|t| t.p50_us)),
        ("본문 p95", "p95_ms", truth.as_ref().map(|t| t.p95_us)),
        ("본문 최대", "max_ms", truth.as_ref().map(|t| t.max_us)),
    ];
    for (label, key, t_us) in pairs {
        let Some(t_us) = t_us else { continue };
        let m = download.and_then(|d| d.get(key)).map_or(f64::NAN, num);
        out.push(judge(
            label.to_string(),
            Unit::Millis,
            t_us as f64 / 1000.0,
            m,
            Some(-band),
            Some(band),
            None,
        ));
    }
    (count, out)
}

/// 비교할 수 없는 기록이면 그 사유.
fn log_failure(log: &CaseLog) -> Option<String> {
    if log.overflowed {
        return Some("정답 서버 기록 상한 초과".to_string());
    }
    if log.records.is_empty() {
        return Some(UNREACHABLE_REASON.to_string());
    }
    if log
        .records
        .iter()
        .any(|r| r.ending == Ending::OutOfProtocol)
    {
        return Some("정답 서버가 다루지 않는 요청을 받음".to_string());
    }
    None
}

/// 응답을 끝낸 상태 코드별 수. 응답 전에 끊긴 요청은 0.
pub(crate) fn truth_codes(records: &[&Record]) -> BTreeMap<u16, u64> {
    let mut m: BTreeMap<u16, u64> = BTreeMap::new();
    for r in records {
        match r.ending {
            Ending::Responded => *m.entry(r.status).or_default() += 1,
            Ending::ClosedBeforeResponse => *m.entry(0).or_default() += 1,
            Ending::ClosedDuringBody | Ending::OutOfProtocol => {}
        }
    }
    m
}

/// 400 이상으로 응답했거나 응답 전에 끊긴 기록인가.
fn is_error_record(r: &Record) -> bool {
    match r.ending {
        Ending::Responded => r.status >= 400,
        Ending::ClosedBeforeResponse => true,
        Ending::ClosedDuringBody | Ending::OutOfProtocol => false,
    }
}

/// 400 이상으로 응답한 수 + 응답 전에 끊긴 수.
fn error_count(records: &[&Record]) -> u64 {
    records.iter().filter(|r| is_error_record(r)).count() as u64
}

/// 상태 코드별 행. 코드 = 정답과 리포트에 나온 코드의 합집합(0은 맨 뒤), 이어서 숫자가 아닌 리포트 키.
/// 리포트 맵이 없으면 값은 NaN, 맵에 코드가 없으면 0.
fn status_items(
    prefix: &str,
    truth: &BTreeMap<u16, u64>,
    dist: Option<&serde_json::Map<String, Value>>,
    out: &mut Vec<Item>,
) {
    // 리포트에만 있는 숫자 코드는 EXTRA_ROWS개까지만 행으로 만든다(정답에 있는 코드는 모두).
    let order = |c: &u16| if *c == 0 { u32::MAX } else { u32::from(*c) };
    let mut report_codes: BTreeSet<u16> = BTreeSet::new();
    if let Some(d) = dist {
        report_codes.extend(d.keys().filter_map(|k| k.parse::<u16>().ok()));
    }
    let mut extra: Vec<u16> = report_codes
        .into_iter()
        .filter(|c| !truth.contains_key(c))
        .collect();
    extra.sort_by_key(order);
    let hidden_codes = extra.len().saturating_sub(EXTRA_ROWS);
    extra.truncate(EXTRA_ROWS);
    let mut codes: Vec<u16> = truth.keys().copied().chain(extra.iter().copied()).collect();
    codes.sort_by_key(order);
    for code in codes {
        let measured = dist.map_or(f64::NAN, |d| d.get(&code.to_string()).map_or(0.0, num));
        let t = truth.get(&code).copied().unwrap_or(0);
        out.push(count_item(
            &format!("{prefix}{}", status_label(code)),
            t,
            measured,
        ));
    }
    // 숫자가 아닌 키: 남은 자리만큼만 담고 나머지는 센다.
    let room = EXTRA_ROWS - extra.len();
    let mut odd_keys: Vec<&String> = Vec::new();
    let mut hidden_odd = 0usize;
    if let Some(d) = dist {
        for k in d.keys().filter(|k| k.parse::<u16>().is_err()) {
            if odd_keys.len() < room {
                odd_keys.push(k);
            } else {
                hidden_odd += 1;
            }
        }
    }
    for key in odd_keys {
        let measured = dist.and_then(|d| d.get(key)).map_or(f64::NAN, num);
        out.push(count_item(
            &format!("{prefix}상태 코드 {}", report_text_label(key)),
            0,
            measured,
        ));
    }
    out.extend(rest_item(
        &format!("{prefix}보이지 않은 나머지 상태 코드"),
        hidden_codes + hidden_odd,
    ));
}

/// 리포트가 준 글을 라벨에 넣을 때: 앞 16글자만 남기고 제어 글자는 `?`로 바꾼다.
fn report_text_label(text: &str) -> String {
    text.chars()
        .take(16)
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

/// 기준값이 리포트의 요청 수인 항등식 행.
fn identity_item(label: &str, summary_count: f64, measured: f64) -> Item {
    sourced(
        judge(
            label.to_string(),
            Unit::Count,
            summary_count,
            measured,
            Some(0.0),
            Some(0.0),
            None,
        ),
        Reference::HandicapTotal,
        Source::Handicap,
    )
}

/// run 전체 건수 묶음: 요청 수, 상태 코드별, 오류 수, 본문 도중 끊김, 상태 코드 합계, 초별 합계.
/// 요청 수는 `counted`(Handicap이 요청으로 세는 기록)에서, 상태 코드·오류 수·본문 도중 끊김은
/// `answered`(마지막 응답의 기록)에서 센다.
fn run_count_items(counted: &[&Record], answered: &[&Record], report: &Value, out: &mut Vec<Item>) {
    let summary = report.get("summary").unwrap_or(&Value::Null);
    let summary_count = summary.get("count").map_or(f64::NAN, num);
    out.push(count_item("요청 수", counted.len() as u64, summary_count));

    let dist = report.get("status_distribution").and_then(Value::as_object);
    status_items("", &truth_codes(answered), dist, out);

    out.push(count_item(
        "오류 수",
        error_count(answered),
        summary.get("errors").map_or(f64::NAN, num),
    ));

    let mid_body = answered
        .iter()
        .filter(|r| r.ending == Ending::ClosedDuringBody)
        .count() as u64;
    out.push(sourced(
        count_item("본문 도중 끊김", 0, mid_body as f64),
        Reference::Expected,
        Source::TruthServer,
    ));

    let dist_sum = dist.map_or(f64::NAN, |d| d.values().map(num).fold(0.0, add));
    out.push(identity_item(
        "상태 코드 합계 = 요청 수",
        summary_count,
        dist_sum,
    ));
    let windows_sum = report
        .get("windows")
        .and_then(Value::as_array)
        .map_or(f64::NAN, |w| {
            w.iter()
                .map(|x| x.get("count").map_or(f64::NAN, num))
                .fold(0.0, add)
        });
    out.push(identity_item(
        "초별 합계 = 요청 수",
        summary_count,
        windows_sum,
    ));
}

/// 「보내지 못한 도착」: 기대값 0, 값은 리포트의 `dropped`.
fn dropped_item(report: &Value) -> Item {
    sourced(
        count_item(
            "보내지 못한 도착",
            0,
            report.get("dropped").map_or(f64::NAN, num),
        ),
        Reference::Expected,
        Source::Handicap,
    )
}

/// 「초당 요청 수」: 정답 = 요청 수 ÷ 첫 요청부터 마지막 요청까지의 초, 허용 폭은 정답 × 상대 폭 양쪽.
fn rate_item(count: usize, span_secs: f64, summary: &Value, tol: &Tolerances) -> Item {
    let measured = summary.get("rps").map_or(f64::NAN, num);
    let truth = count as f64 / span_secs;
    let band = truth * tol.rate_rel();
    judge(
        "초당 요청 수".to_string(),
        Unit::PerSec,
        truth,
        measured,
        Some(-band),
        Some(band),
        None,
    )
}

/// 기록의 가장 이른 `t_read`부터 가장 늦은 `t_read`까지의 초. 기록이 없으면 0.
fn read_span_secs(records: &[&Record]) -> f64 {
    let first = records.iter().map(|r| r.t_read).min();
    let last = records.iter().map(|r| r.t_read).max();
    first
        .zip(last)
        .map_or(0.0, |(f, l)| l.duration_since(f).as_secs_f64())
}

pub const UNREACHABLE_REASON: &str = "부하기가 정답 서버에 닿지 않음";

/// 항목 순서: 건수(요청 수, 상태 코드별, 오류 수, 본문 도중 끊김, 상태 코드 합계, 초별 합계,
/// 보내지 못한 도착, 본문 구간 요청 수), 응답 시간(표본 순서대로: 표본 수, 본문까지·헤더까지 표본 수,
/// 본문까지 통계, 헤더까지 통계 — 기준마다 통계가 양쪽에 있으면 최소·평균·p50·p90·p95·p99·최대,
/// 정답 쪽에만 있으면 「<기준> 응답 시간 통계」 불일치 한 줄 — 이어서 「본문까지 스텝 통계 = 요약 통계」),
/// 본문(p50·p95·최대), 처리량. 리포트에 스텝별 두 기준 통계 블록이 없거나 기준이 본문까지가 아니면 실행 실패.
pub fn compare_case(
    spec: &CaseSpec,
    log: &CaseLog,
    reports: &BTreeMap<String, Value>,
    tol: &Tolerances,
) -> CaseOutcome {
    compare_case_with_seconds(spec, log, reports, tol, None).0
}

/// `compare_case`의 본문. 둘째 값은 초별 값(`second_rows`와 같은 것)으로, 초별을 맞댄 비교가
/// `Compared`로 끝났을 때만 `Some`이다. 리포트의 초 줄은 한 번만 읽는다.
fn compare_case_with_seconds(
    spec: &CaseSpec,
    log: &CaseLog,
    reports: &BTreeMap<String, Value>,
    tol: &Tolerances,
    posted_wall_ms: Option<u64>,
) -> (CaseOutcome, Option<Value>) {
    if let Some(m) = log_failure(log) {
        return (CaseOutcome::ExecFailed(m), None);
    }

    let all: Vec<&Record> = log.records.iter().collect();
    if spec.seconds && off_zone(&all, tol.edge_margin_ms()) > 0 {
        return (CaseOutcome::ExecFailed(OFF_ZONE_REASON.to_string()), None);
    }
    if spec.over60 {
        let longs: Vec<u64> = all.iter().filter_map(|r| last_us(r)).collect();
        if longs.iter().any(|v| (NEAR_CAP_US..CAP_US).contains(v)) {
            return (CaseOutcome::ExecFailed(NEAR_CAP_REASON.to_string()), None);
        }
        if !longs.iter().any(|&v| v >= CAP_US) {
            return (CaseOutcome::ExecFailed(NO_OVER60_REASON.to_string()), None);
        }
    }
    let rate_span = spec.check_rate.then(|| read_span_secs(&all));
    if rate_span.is_some_and(|s| s <= 0.0) {
        return (CaseOutcome::ExecFailed(TOO_FEW_FOR_RATE.to_string()), None);
    }

    let report = spec
        .samples
        .first()
        .and_then(|n| reports.get(*n))
        .unwrap_or(&Value::Null);
    let summary = report.get("summary").unwrap_or(&Value::Null);
    let mut out = Vec::new();

    run_count_items(&all, &all, report, &mut out);

    if spec.check_dropped {
        out.push(dropped_item(report));
    }
    let download = spec
        .check_download
        .then(|| download_items(log, report, tol));
    if let Some((count, _)) = &download {
        out.push(count.clone());
    }
    if let Err(m) = latency_items(spec, log, reports, tol, &mut out) {
        return (CaseOutcome::ExecFailed(m), None);
    }
    if let Some((_, bands)) = download {
        out.extend(bands);
    }

    if let Some(span) = rate_span {
        out.push(rate_item(all.len(), span, summary, tol));
    }

    let mut seconds = None;
    if spec.seconds {
        let Some(sd) = second_data(spec, log, reports) else {
            return (CaseOutcome::ExecFailed(NO_SECOND_INPUT.to_string()), None);
        };
        with_section(SECTION_SECONDS, second_items(spec, tol, &sd), &mut out);
        seconds = Some(second_rows_from(&sd));
    }

    if spec.steady.is_some() {
        match steady_items(spec, log, reports, tol, posted_wall_ms) {
            Ok(rows) => with_section(SECTION_STEADY, rows, &mut out),
            Err(m) => return (CaseOutcome::ExecFailed(m), None),
        }
    }

    (CaseOutcome::Compared(out), seconds)
}

pub const SECTION_SECONDS: &str = "초별";
pub const OFF_ZONE_REASON: &str = "응답을 초 가운데 구간에 내보내지 못함";
/// 위쪽까지 판정한 초가 이 수 미만이면 초별 응답 시간 항목은 불일치다.
pub const MIN_UPPER_SECONDS: usize = 10;
/// 위쪽을 판정하는 초의 최소 표본 수.
pub const MIN_SECOND_SAMPLES: usize = 100;
pub const NO_WINDOWS_NOTE: &str = "리포트에 초별 창(windows)이 없음";
const FEW_UPPER_NOTE: &str = "위쪽까지 판정한 초가 10개 미만";
const SECOND_STATS: [Stat; 4] = [Stat::Mean, Stat::P50, Stat::P95, Stat::P99];
const SECOND_PRESENT_LABEL: &str = "요청이 있는 초 수";
const SECOND_COUNT_LABELS: [&str; 4] = [
    "요청 수가 다른 초",
    "오류 수가 다른 초",
    "상태 코드별 수가 다른 초",
    "응답 시간 표본 수가 다른 초",
];
const NO_SECOND_INPUT: &str = "초별 비교에 쓸 정답 서버 기록이나 응답 시간 표본 표시가 없음";

fn second_stat_label(stat: Stat) -> String {
    format!("초별 {}: 한계를 넘은 초", stat_label(stat))
}

/// 멈춤 덧말을 붙여도 되는 초별 줄인지: 덧말이 초마다의 수로 만들어진 줄만 참이다.
pub fn second_row_has_numbers(label: &str) -> bool {
    SECOND_COUNT_LABELS.contains(&label)
        || SECOND_STATS
            .into_iter()
            .any(|stat| second_stat_label(stat) == label)
}

/// 초별 맞대기의 두 쪽. 표본 이름은 첫 표본(빈 글자면 리포트가 고른 것)이다.
struct SecondData {
    base: i64,
    truth: BTreeMap<i64, TruthSecond>,
    /// 정답 기록의 첫 초 − `STRAY_SECS`부터 끝 초 + `STRAY_SECS`까지의 리포트 초.
    report: Option<BTreeMap<i64, ReportSecond>>,
    /// 그 범위 밖이라 뺀 리포트 초 **줄**의 수.
    stray: usize,
}

/// 리포트의 초가 정답 기록의 첫 초·끝 초에서 이만큼 넘게 떨어져 있으면 번호를 싣지 않고 개수만 센다.
/// 리포트는 대상이 준 값이라 초 값이 아무 숫자일 수 있다(번호 계산이 넘치거나 절대 시각이 드러난다).
pub(crate) const STRAY_SECS: i64 = 60;

/// 시험의 초 번호 틀: 기준 초와, 리포트 초를 받아들이는 범위.
#[derive(Debug, Clone, PartialEq)]
pub struct SecondFrame {
    pub base: i64,
    pub span: std::ops::RangeInclusive<i64>,
}

/// 기록이 없으면 None. 범위는 응답을 내보낸 초의 가장 이른 것 − `STRAY_SECS`부터 가장 늦은 것 + `STRAY_SECS`까지다.
pub fn second_frame(log: &CaseLog) -> Option<SecondFrame> {
    let base = base_second(log)?;
    let sent = log
        .records
        .iter()
        .filter_map(|r| r.wall_sent_us)
        .map(second_of);
    let first = sent.clone().min().unwrap_or(base);
    let last = sent.max().unwrap_or(base);
    Some(SecondFrame {
        base,
        span: first.saturating_sub(STRAY_SECS)..=last.saturating_add(STRAY_SECS),
    })
}

/// 기록이 없거나 표본 이름을 정할 수 없으면 None.
fn second_data(
    spec: &CaseSpec,
    log: &CaseLog,
    reports: &BTreeMap<String, Value>,
) -> Option<SecondData> {
    let name = spec.samples.first().copied().unwrap_or("");
    let report = reports.get(name).unwrap_or(&Value::Null);
    let sample = resolve_sample(name, report).ok()?;
    let SecondFrame { base, span } = second_frame(log)?;
    let all: Vec<&Record> = log.records.iter().collect();
    let truth = truth_seconds(&all, &is_error_record, &|r: &Record| {
        in_sample_record(r, sample)
    });
    let (report, stray) = match report_seconds(report, &span) {
        Some((m, stray)) => (Some(m), stray),
        None => (None, 0),
    };
    Some(SecondData {
        base,
        truth,
        report,
        stray,
    })
}

/// 값이 없는 칸(NaN)은 「없음」으로 적는다.
fn plain_num(v: f64) -> String {
    if v.is_nan() {
        "없음".to_string()
    } else {
        v.to_string()
    }
}

fn second_pair(sec: i64, truth: Option<String>, handicap: Option<String>) -> String {
    format!(
        "{sec}({}/{})",
        truth.unwrap_or_else(|| "없음".to_string()),
        handicap.unwrap_or_else(|| "없음".to_string())
    )
}

fn second_diff_note(total: usize, diffs: &[String]) -> String {
    let mut note = format!("초 {total}개");
    if !diffs.is_empty() {
        let shown: Vec<&str> = diffs.iter().take(10).map(String::as_str).collect();
        note.push_str(" · 다른 초: ");
        note.push_str(&shown.join(", "));
    }
    note
}

/// 기대값 0, 값은 리포트에서 센 수. 단위를 고른다.
fn expected_zero(label: &str, unit: Unit, measured: f64, note: Option<String>) -> Item {
    sourced(
        judge(
            label.to_string(),
            unit,
            0.0,
            measured,
            Some(0.0),
            Some(0.0),
            note,
        ),
        Reference::Expected,
        Source::Handicap,
    )
}

/// 그 초 상태 코드별 수의 첫 다른 코드 `코드:정답/Handicap`. 다르지 않으면 None.
fn first_status_diff(t: &TruthSecond, r: &ReportSecond) -> Option<String> {
    let codes: BTreeSet<u16> = t.status.keys().chain(r.status.keys()).copied().collect();
    codes.into_iter().find_map(|c| {
        let tv = t.status.get(&c).copied().unwrap_or(0) as f64;
        let rv = r.status.get(&c).copied().unwrap_or(0.0);
        (tv != rv).then(|| format!("{c}:{tv}/{}", plain_num(rv)))
    })
}

fn second_count_items(sd: &SecondData, rep: &BTreeMap<i64, ReportSecond>, out: &mut Vec<Item>) {
    let keys: BTreeSet<i64> = sd.truth.keys().chain(rep.keys()).copied().collect();
    let mut diffs: [Vec<String>; 4] = Default::default();
    for &k in &keys {
        let sec = k - sd.base;
        match (sd.truth.get(&k), rep.get(&k)) {
            (Some(t), Some(r)) => {
                if t.count as f64 != r.count {
                    diffs[0].push(second_pair(
                        sec,
                        Some(t.count.to_string()),
                        Some(plain_num(r.count)),
                    ));
                }
                if t.errors as f64 != r.errors {
                    diffs[1].push(second_pair(
                        sec,
                        Some(t.errors.to_string()),
                        Some(plain_num(r.errors)),
                    ));
                }
                if r.status_unreadable {
                    diffs[2].push(format!("{sec}(상태 코드를 읽을 수 없음)"));
                } else if let Some(d) = first_status_diff(t, r) {
                    diffs[2].push(format!("{sec}({d})"));
                }
                if t.samples.len() as f64 != r.n {
                    diffs[3].push(second_pair(
                        sec,
                        Some(t.samples.len().to_string()),
                        Some(plain_num(r.n)),
                    ));
                }
            }
            (t, r) => {
                diffs[0].push(second_pair(
                    sec,
                    t.map(|t| t.count.to_string()),
                    r.map(|r| plain_num(r.count)),
                ));
                diffs[1].push(second_pair(
                    sec,
                    t.map(|t| t.errors.to_string()),
                    r.map(|r| plain_num(r.errors)),
                ));
                diffs[2].push(second_pair(
                    sec,
                    t.map(|t| t.status.values().sum::<u64>().to_string()),
                    r.map(|r| plain_num(r.status.values().fold(0.0, |a, b| add(a, *b)))),
                ));
                diffs[3].push(second_pair(
                    sec,
                    t.map(|t| t.samples.len().to_string()),
                    r.map(|r| plain_num(r.n)),
                ));
            }
        }
    }
    for (label, d) in SECOND_COUNT_LABELS.into_iter().zip(&diffs) {
        out.push(expected_zero(
            label,
            Unit::Count,
            d.len() as f64,
            Some(second_diff_note(keys.len(), d)),
        ));
    }
}

fn second_latency_item(
    spec: &CaseSpec,
    tol: &Tolerances,
    sd: &SecondData,
    rep: &BTreeMap<i64, ReportSecond>,
    stat: Stat,
) -> Item {
    let table_a = if stat == Stat::Mean {
        tol.second_mean_a_us(spec.tol_id())
    } else {
        tol.second_pct_a_ms(spec.tol_id(), stat)
    };
    let a = table_a.filter(|_| spec.latency != LatencyMode::LowerOnly);
    let (unit, divisor) = if stat == Stat::Mean {
        (Unit::Micros, 1.0)
    } else {
        (Unit::Millis, 1000.0)
    };
    let (mut over, mut upper_n, mut lower_n) = (0u64, 0u64, 0u64);
    let mut worst: Option<(f64, i64)> = None;
    for (&k, t) in &sd.truth {
        let Some(ts) = truth_stats(t.samples.iter().copied().map(capped).collect()) else {
            continue;
        };
        let n = t.samples.len();
        let tv = stat_truth(&ts, stat) as f64 / divisor;
        let lower = -(tv * 0.001 + 1.0);
        let eligible = a.is_some()
            && n >= MIN_SECOND_SAMPLES
            && match q_milli(stat) {
                Some(q) => 2 * t.new_conn * 1000 < n as u64 * (1000 - q),
                None => t.new_conn == 0,
            };
        let upper = a.filter(|_| eligible).map(|a| tv * 0.001 + a as f64);
        if eligible {
            upper_n += 1;
        } else {
            lower_n += 1;
        }
        let measured = rep.get(&k).and_then(|r| match stat {
            Stat::Mean => r.mean_us,
            Stat::P50 => r.p50_ms,
            Stat::P95 => r.p95_ms,
            Stat::P99 => r.p99_ms,
            _ => None,
        });
        match measured {
            Some(m) => {
                let d = m - tv;
                if !(d >= lower && upper.is_none_or(|u| d <= u)) {
                    over += 1;
                }
                if worst.is_none_or(|(w, _)| d.abs() > w.abs()) {
                    worst = Some((d, k - sd.base));
                }
            }
            None => over += 1,
        }
    }
    let worst_text = worst.map_or("가장 큰 차이 없음".to_string(), |(d, sec)| {
        format!("가장 큰 차이 {}(초 {sec})", fmt_diff(d, unit))
    });
    let mut note =
        format!("위쪽까지 판정한 초 {upper_n}개 · 아래쪽만 판정한 초 {lower_n}개 · {worst_text}");
    if table_a.is_none() {
        note.push_str(" · ");
        note.push_str(if stat == Stat::P99 {
            SECOND_P99_NOTE
        } else {
            NO_TABLE_NOTE
        });
    }
    let forced =
        a.is_some() && spec.latency == LatencyMode::Judged && upper_n < MIN_UPPER_SECONDS as u64;
    if forced {
        note.push_str(" · ");
        note.push_str(FEW_UPPER_NOTE);
    }
    let mut item = expected_zero(
        &second_stat_label(stat),
        Unit::Seconds,
        over as f64,
        Some(note),
    );
    if forced {
        item.verdict = Verdict::Mismatch;
    }
    item
}

/// 초별 줄(소제목 「초별」): 요청이 있는 초 수, 건수 넷, 응답 시간 넷. 리포트에 `windows`가 없으면
/// 모두 값 없음의 불일치.
fn second_items(spec: &CaseSpec, tol: &Tolerances, sd: &SecondData) -> Vec<Item> {
    let mut out = Vec::new();
    let Some(rep) = &sd.report else {
        out.push(count_item(
            SECOND_PRESENT_LABEL,
            sd.truth.len() as u64,
            f64::NAN,
        ));
        let counts = SECOND_COUNT_LABELS
            .into_iter()
            .map(|l| (l.to_string(), Unit::Count));
        let stats = SECOND_STATS
            .into_iter()
            .filter(|_| !spec.over60)
            .map(|s| (second_stat_label(s), Unit::Seconds));
        for (label, unit) in counts.chain(stats) {
            out.push(expected_zero(
                &label,
                unit,
                f64::NAN,
                Some(NO_WINDOWS_NOTE.to_string()),
            ));
        }
        if spec.over60 {
            let mut item = capped_seconds_item(sd, f64::NAN);
            item.note = item
                .note
                .take()
                .map(|max| format!("{NO_WINDOWS_NOTE} · {max}"));
            out.push(item);
        }
        return out;
    };
    let mut present = count_item(
        SECOND_PRESENT_LABEL,
        sd.truth.len() as u64,
        rep.len() as f64,
    );
    if sd.stray > 0 {
        present.verdict = Verdict::Mismatch;
        present.note = Some(format!(
            "정답 기록의 앞뒤 {STRAY_SECS}초 밖인 리포트 초 줄 {}개(초 번호는 싣지 않음)",
            sd.stray
        ));
    }
    out.push(present);
    second_count_items(sd, rep, &mut out);
    if spec.over60 {
        let measured = rep.values().filter(|r| r.capped).count();
        out.push(capped_seconds_item(sd, measured as f64));
    } else {
        for stat in SECOND_STATS {
            out.push(second_latency_item(spec, tol, sd, rep, stat));
        }
    }
    out
}

/// 정답 = 60초 이상인 표본이 든 정답 초의 수, 값 = `capped`가 붙은 리포트 초의 수.
fn capped_seconds_item(sd: &SecondData, measured: f64) -> Item {
    let truth = sd
        .truth
        .values()
        .filter(|t| t.samples.iter().any(|&v| v >= CAP_US))
        .count();
    let max = sd
        .truth
        .values()
        .flat_map(|t| t.samples.iter().copied())
        .max()
        .map_or(f64::NAN, |v| v as f64);
    let mut item = count_item(CAPPED_SECONDS_LABEL, truth as u64, measured);
    item.note = Some(format!(
        "정답 서버의 실제 최대 {}",
        fmt_value(max, Unit::Micros)
    ));
    item
}

/// `raw.json`에 싣는 초마다의 두 쪽 값. `sec`은 정답 서버가 첫 요청을 읽은 초부터 센 번호다(절대 시각을 싣지 않는다).
/// 한쪽에만 있는 초는 다른 쪽이 null. `spec.seconds`가 거짓이면 None.
pub fn second_rows(
    spec: &CaseSpec,
    log: &CaseLog,
    reports: &BTreeMap<String, Value>,
) -> Option<Value> {
    if !spec.seconds {
        return None;
    }
    second_data(spec, log, reports).map(|sd| second_rows_from(&sd))
}

fn second_rows_from(sd: &SecondData) -> Value {
    let empty = BTreeMap::new();
    let rep = sd.report.as_ref().unwrap_or(&empty);
    let keys: BTreeSet<i64> = sd.truth.keys().chain(rep.keys()).copied().collect();
    let rows: Vec<Value> = keys
        .into_iter()
        .map(|k| {
            let truth = sd.truth.get(&k).map(|t| {
                let ts = truth_stats(t.samples.clone());
                let status: BTreeMap<String, u64> =
                    t.status.iter().map(|(c, n)| (c.to_string(), *n)).collect();
                json!({
                    "count": t.count,
                    "errors": t.errors,
                    "status": status,
                    "n": t.samples.len(),
                    "mean_us": ts.as_ref().map(|s| s.mean_us),
                    "p50_us": ts.as_ref().map(|s| s.p50_us),
                    "p95_us": ts.as_ref().map(|s| s.p95_us),
                    "p99_us": ts.as_ref().map(|s| s.p99_us),
                    "new_conn": t.new_conn,
                })
            });
            let handicap = rep.get(&k).map(|r| {
                let status: BTreeMap<String, f64> =
                    r.status.iter().map(|(c, n)| (c.to_string(), *n)).collect();
                json!({
                    "rows": r.rows,
                    "count": r.count,
                    "errors": r.errors,
                    "status": status,
                    "n": r.n,
                    "mean_us": r.mean_us,
                    "p50_ms": r.p50_ms,
                    "p95_ms": r.p95_ms,
                    "p99_ms": r.p99_ms,
                    "capped": r.capped,
                })
            });
            json!({ "sec": k - sd.base, "truth": truth, "handicap": handicap })
        })
        .collect();
    Value::Array(rows)
}

/// 줄의 칸 값. 줄이 없거나 칸이 없으면 NaN.
fn field(row: Option<&Value>, key: &str) -> f64 {
    row.map_or(f64::NAN, |r| r.get(key).map_or(f64::NAN, num))
}

/// 리포트 최상위 배열 key에서 노드 id의 줄.
fn node_block<'a>(report: &'a Value, key: &str, node: Option<&str>) -> Option<&'a Value> {
    row_by_id(report.get(key).and_then(Value::as_array), node?)
}

fn records_of<'a>(records: &[&'a Record], step: &str) -> Vec<&'a Record> {
    records
        .iter()
        .copied()
        .filter(|r| r.tags.step == step)
        .collect()
}

fn first_conn(records: &[&Record]) -> u64 {
    records.iter().filter(|r| r.first_on_conn).count() as u64
}

fn with_section(section: &str, items: Vec<Item>, out: &mut Vec<Item>) {
    out.extend(items.into_iter().map(|mut i| {
        i.section = Some(section.to_string());
        i
    }));
}

/// 기대값 0, 값은 정답 서버 기록에서 센 수.
fn truth_server_zero(label: &str, measured: u64) -> Item {
    sourced(
        count_item(label, 0, measured as f64),
        Reference::Expected,
        Source::TruthServer,
    )
}

/// 그 자리가 기다리는 것 밖의 줄·키를 몇 개까지 행으로 보여 주나. 기다리는 것(시험이 정한 부하기 수·
/// 회차 범위, 정답 서버가 내보낸 상태 코드)은 수와 무관하게 모두 행이 된다.
pub const EXTRA_ROWS: usize = 20;

/// 넘친 줄·키 수를 값으로 하는 「보이지 않은 나머지」 행. 넘치지 않았으면 만들지 않는다.
fn rest_item(label: &str, hidden: usize) -> Option<Item> {
    (hidden > 0).then(|| handicap_zero(label, hidden as f64))
}

/// 키 집합에서 행으로 만들 키(오름차순)와 숨긴 수. 범위 안 키는 모두, 범위 밖 키는 작은 값부터
/// `EXTRA_ROWS`개까지.
fn capped_keys(ks: BTreeSet<u64>, in_range: impl Fn(u64) -> bool) -> (Vec<u64>, usize) {
    let mut shown = Vec::new();
    let mut outside = 0usize;
    for k in ks {
        if in_range(k) {
            shown.push(k);
        } else if outside < EXTRA_ROWS {
            outside += 1;
            shown.push(k);
        } else {
            outside += 1;
        }
    }
    (shown, outside.saturating_sub(EXTRA_ROWS))
}

/// 기대값 0, 값은 리포트의 수.
fn handicap_zero(label: &str, measured: f64) -> Item {
    sourced(
        count_item(label, 0, measured),
        Reference::Expected,
        Source::Handicap,
    )
}

/// 기대값(없으면 NaN), 값은 정답 서버 기록에서 센 수.
fn expected_vs_truth_server(label: &str, expected: Option<u64>, measured: u64) -> Item {
    sourced(
        judge(
            label.to_string(),
            Unit::Count,
            expected.map_or(f64::NAN, |e| e as f64),
            measured as f64,
            Some(0.0),
            Some(0.0),
            None,
        ),
        Reference::Expected,
        Source::TruthServer,
    )
}

/// 기준값과 값 모두 정답 서버 기록에서 센 수.
fn truth_server_vs_truth_server(label: &str, truth: u64, measured: u64) -> Item {
    sourced(
        count_item(label, truth, measured as f64),
        Reference::TruthServer,
        Source::TruthServer,
    )
}

/// 아래 한계 ≤ 값 ≤ 위 한계면 「일치」(spec R14). 값이 NaN이거나 lo > hi면 「불일치」.
fn band_item(label: &str, lo: u64, hi: u64, measured: f64) -> Item {
    band_item_in(label, Unit::Count, lo as f64, hi as f64, measured)
}

/// `band_item`의 단위·소수 한계를 받는 꼴. 한계가 NaN이면 「불일치」.
fn band_item_in(label: &str, unit: Unit, lo: f64, hi: f64, measured: f64) -> Item {
    let ok = measured >= lo && measured <= hi;
    Item {
        label: label.to_string(),
        unit,
        truth: lo,
        measured,
        lower: Some(0.0),
        upper: Some(hi - lo),
        verdict: if ok {
            Verdict::Match
        } else {
            Verdict::Mismatch
        },
        note: None,
        reference: Reference::TruthServer,
        measured_by: Source::Handicap,
        section: None,
        band: Some((lo, hi)),
        cells: None,
        details: Vec::new(),
    }
}

/// `compare_any`와 같은 비교에 더해 초별 값(`second_rows`와 같은 것)을 함께 낸다. 둘째 값은 비교가
/// `Compared`이고 `spec.seconds`일 때만 `Some`이다. 구조 시험은 초별 행을 만들지 않으므로 리포트의 초 줄을
/// 읽는 것은 초별 값을 만드는 이 한 번뿐이고, 구조가 아닌 시험은 비교와 초별 값이 한 번의 읽기를 나눈다.
pub fn compare_with_seconds(
    spec: &CaseSpec,
    log: &CaseLog,
    reports: &BTreeMap<String, Value>,
    tol: &Tolerances,
) -> (CaseOutcome, Option<Value>) {
    compare_with_seconds_at(spec, log, reports, tol, None)
}

/// 유지 구간 기준 리포트를 `reports` 맵에 넣는 열쇠.
pub fn steady_key(sample: &str) -> String {
    format!("steady:{sample}")
}

pub const SECTION_STEADY: &str = "유지 구간";
const NO_STEADY_WINDOW_NOTE: &str =
    "리포트의 유지 구간(basis.window)이 없거나 정답 기록의 앞뒤 60초 밖임(값은 싣지 않음)";

/// 유지 구간 리포트가 준 구간. 두 끝은 정답 기록의 첫 초·끝 초에서 `STRAY_SECS` 안에 든 것만 담는다.
struct SteadyWindow {
    start_ms: i64,
    end_ms: i64,
    measured_seconds: f64,
    /// 기준 초(`base_second`).
    base: i64,
    /// 정답 서버가 첫 요청을 다 읽은 때(UNIX ms, 내림).
    read_ms: i64,
}

/// 쓸 수 없는 구간이면 None: 두 끝이 정수가 아니거나, 정답 기록의 앞뒤 `STRAY_SECS` 밖이거나,
/// 시작이 끝보다 늦거나 같다.
fn steady_window(log: &CaseLog, report: &Value) -> Option<SteadyWindow> {
    let w = report.get("basis")?.get("window")?;
    let start_ms = w.get("start_ms")?.as_i64()?;
    let end_ms = w.get("end_ms")?.as_i64()?;
    if start_ms >= end_ms {
        return None;
    }
    let base = base_second(log)?;
    let sent = log
        .records
        .iter()
        .filter_map(|r| r.wall_sent_us)
        .map(second_of);
    let first = sent.clone().min().unwrap_or(base);
    let last = sent.max().unwrap_or(base);
    let span = first.saturating_sub(STRAY_SECS)..=last.saturating_add(STRAY_SECS);
    if !span.contains(&start_ms.div_euclid(1000)) || !span.contains(&end_ms.div_euclid(1000)) {
        return None;
    }
    let read_ms = log.records.iter().map(|r| r.wall_read_us).min()? / 1000;
    let read_ms = i64::try_from(read_ms).unwrap_or(i64::MAX);
    Some(SteadyWindow {
        start_ms,
        end_ms,
        measured_seconds: w.get("measured_seconds").map_or(f64::NAN, num),
        base,
        read_ms,
    })
}

/// `raw.json`에 싣는 유지 구간. 시작·끝은 기준 초부터 센 초 번호다. 유지 구간을 주지 않은 시험이거나
/// 구간을 쓸 수 없으면 None.
pub fn steady_info(
    spec: &CaseSpec,
    log: &CaseLog,
    reports: &BTreeMap<String, Value>,
) -> Option<Value> {
    let def = spec.steady?;
    let first = spec.samples.first().copied().unwrap_or("");
    let w = steady_window(log, reports.get(&steady_key(first))?)?;
    let longest = f64::from(def.ramp_secs) + f64::from(def.hold_secs);
    let measured_seconds = (0.0..=longest)
        .contains(&w.measured_seconds)
        .then_some(w.measured_seconds);
    Some(json!({
        "start_sec": w.start_ms.div_euclid(1000) - w.base,
        "end_sec": w.end_ms.div_euclid(1000) - w.base,
        "measured_seconds": measured_seconds,
    }))
}

/// `windows` 가운데 `ts_second`가 `[lo, hi)`인 줄의 `key` 칸의 합. `windows`가 배열이 아니면 NaN,
/// 칸이 없는 줄은 NaN을 더한다.
fn window_sum_in(report: &Value, lo: i64, hi: i64, key: &str) -> f64 {
    let Some(rows) = report.get("windows").and_then(Value::as_array) else {
        return f64::NAN;
    };
    rows.iter()
        .filter(|x| {
            x.get("ts_second")
                .and_then(Value::as_i64)
                .is_some_and(|s| (lo..hi).contains(&s))
        })
        .map(|x| x.get(key).map_or(f64::NAN, num))
        .fold(0.0, add)
}

/// 「기준 블록: 기대와 다른 칸」(기대값 0). 두 리포트 어느 쪽이든 `basis`가 객체가 아니면 값 없음.
fn steady_basis_item(part: &Value, whole: &Value) -> Item {
    let label = "기준 블록: 기대와 다른 칸";
    let (Some(p), Some(w)) = (
        part.get("basis").filter(|b| b.is_object()),
        whole.get("basis").filter(|b| b.is_object()),
    ) else {
        return expected_zero(label, Unit::Count, f64::NAN, None);
    };
    fn text<'a>(b: &'a Value, key: &str) -> Option<&'a str> {
        b.get(key).and_then(Value::as_str)
    }
    let mut differ: Vec<&str> = Vec::new();
    if text(p, "selected") != Some("steady") {
        differ.push("유지 selected");
    }
    if text(p, "state") != Some("measured") {
        differ.push("유지 state");
    }
    if p.get("t0_estimated").and_then(Value::as_bool) != Some(false) {
        differ.push("유지 t0_estimated");
    }
    if text(w, "selected") != Some("whole") {
        differ.push("전체 selected");
    }
    let note = (!differ.is_empty()).then(|| differ.join(", "));
    expected_zero(label, Unit::Count, differ.len() as f64, note)
}

/// 「유지 구간」 줄(소제목은 부른 쪽이 붙인다). 구간을 쓸 수 없으면 「유지 구간의 두 끝」 한 줄뿐이다.
fn steady_items(
    spec: &CaseSpec,
    log: &CaseLog,
    reports: &BTreeMap<String, Value>,
    tol: &Tolerances,
    posted_wall_ms: Option<u64>,
) -> Result<Vec<Item>, String> {
    let Some(def) = spec.steady else {
        return Ok(Vec::new());
    };
    let first = spec.samples.first().copied().unwrap_or("");
    let whole = reports.get(first).unwrap_or(&Value::Null);
    let part = reports.get(&steady_key(first)).unwrap_or(&Value::Null);
    let mut out = vec![steady_basis_item(part, whole)];
    let Some(win) = steady_window(log, part) else {
        out.push(expected_zero(
            "유지 구간의 두 끝",
            Unit::Count,
            f64::NAN,
            Some(NO_STEADY_WINDOW_NOTE.to_string()),
        ));
        return Ok(out);
    };

    let hold_left = u64::from(def.hold_secs.saturating_sub(def.discard_secs));
    out.push(band_item(
        "측정 초 수",
        hold_left.saturating_sub(1),
        hold_left,
        win.measured_seconds,
    ));
    let lead_ms = f64::from(def.ramp_secs + def.discard_secs) * 1000.0;
    let from_base = win.base as f64 * 1000.0;
    out.push(band_item_in(
        "구간 시작",
        Unit::Millis,
        posted_wall_ms.map_or(f64::NAN, |p| p as f64 + lead_ms - from_base),
        win.read_ms as f64 + lead_ms + 1000.0 - from_base,
        win.start_ms as f64 - from_base,
    ));

    let (lo, hi) = (win.start_ms.div_euclid(1000), win.end_ms.div_euclid(1000));
    let inside: Vec<&Record> = log
        .records
        .iter()
        .filter(|r| {
            r.wall_sent_us
                .is_some_and(|s| (lo..hi).contains(&second_of(s)))
        })
        .collect();
    let summary = part.get("summary").unwrap_or(&Value::Null);
    let summary_count = summary.get("count").map_or(f64::NAN, num);
    out.push(count_item("요청 수", inside.len() as u64, summary_count));
    let dist = part.get("status_distribution").and_then(Value::as_object);
    status_items("", &truth_codes(&inside), dist, &mut out);
    out.push(count_item(
        "오류 수",
        error_count(&inside),
        summary.get("errors").map_or(f64::NAN, num),
    ));
    let dist_sum = dist.map_or(f64::NAN, |d| d.values().map(num).fold(0.0, add));
    out.push(identity_item(
        "상태 코드 합계 = 요청 수",
        summary_count,
        dist_sum,
    ));
    out.push(identity_item(
        "구간 안 초별 합계 = 요청 수",
        summary_count,
        window_sum_in(part, lo, hi, "count"),
    ));

    let multiple = spec.samples.len() > 1;
    for &name in spec.samples {
        let sample_part = reports.get(&steady_key(name)).unwrap_or(&Value::Null);
        let resolved = resolve_sample(name, sample_part)?;
        let prefix = sample_prefix(name, multiple);
        let records: Vec<&Record> = inside
            .iter()
            .copied()
            .filter(|r| in_sample_record(r, resolved) && last_us(r).is_some())
            .collect();
        out.push(count_item(
            &format!("{prefix}응답 시간 표본 수"),
            records.len() as u64,
            window_sum_in(sample_part, lo, hi, "n"),
        ));
        let stats = sample_part
            .get("summary")
            .and_then(|s| non_null(s, "stats"))
            .filter(|s| s.is_object());
        let body = BasisSide {
            name: "본문까지",
            truth: records.iter().filter_map(|r| capped_last_us(r)).collect(),
            measured: stats,
            missing_note: NO_SUMMARY_STATS,
            a_us: &|t, st| t.body_a_us(spec.tol_id(), st),
        };
        stat_items(
            spec,
            prefix,
            &body,
            first_conn(&records),
            tol,
            &STATS,
            &mut out,
        );
        if spec.stdev {
            out.extend(stdev_item(spec, prefix, &records, stats, tol));
        }
    }

    let measured = summary.get("rps").map_or(f64::NAN, num);
    let seconds = win.measured_seconds;
    let truth = inside.len() as f64 / seconds;
    out.push(
        if seconds.is_finite() && seconds > 0.0 && truth.is_finite() {
            let band = truth * tol.rate_rel();
            judge(
                "초당 요청 수".to_string(),
                Unit::PerSec,
                truth,
                measured,
                Some(-band),
                Some(band),
                None,
            )
        } else {
            judge(
                "초당 요청 수".to_string(),
                Unit::PerSec,
                f64::NAN,
                f64::NAN,
                Some(0.0),
                Some(0.0),
                None,
            )
        },
    );
    Ok(out)
}

/// `compare_with_seconds`에 run 생성 직전의 벽시계(UNIX ms)를 더한 입구.
pub fn compare_with_seconds_at(
    spec: &CaseSpec,
    log: &CaseLog,
    reports: &BTreeMap<String, Value>,
    tol: &Tolerances,
    posted_wall_ms: Option<u64>,
) -> (CaseOutcome, Option<Value>) {
    if spec.structure.is_some() {
        let o = compare_structured(spec, log, reports, tol);
        let secs = if matches!(o, CaseOutcome::Compared(_)) {
            second_rows(spec, log, reports)
        } else {
            None
        };
        (o, secs)
    } else {
        compare_case_with_seconds(spec, log, reports, tol, posted_wall_ms)
    }
}

/// spec.structure가 있으면 compare_structured, 없으면 compare_case.
pub fn compare_any(
    spec: &CaseSpec,
    log: &CaseLog,
    reports: &BTreeMap<String, Value>,
    tol: &Tolerances,
) -> CaseOutcome {
    if spec.structure.is_some() {
        compare_structured(spec, log, reports, tol)
    } else {
        compare_case(spec, log, reports, tol)
    }
}

/// 구조 시험(spec.structure가 Some)의 비교. structure가 없으면 compare_case.
///
/// 소제목 순서: `run 전체`(본 스텝 기록의 건수 묶음, 스텝 합계, 리포트에만 있는 스텝, 본문까지 통계),
/// `스텝 <이름>`(본 스텝 정의 순서로 요청 수, 상태 코드별, 오류 수, 본문까지 통계), `구조`(모양별).
/// 실행 실패 순서: 기록 상한 초과·기록 0건·다루지 않는 요청 → 꼬리표 문제 → 응답 시간 기준 블록 →
/// 응답 시간 표본 표시.
pub fn compare_structured(
    spec: &CaseSpec,
    log: &CaseLog,
    reports: &BTreeMap<String, Value>,
    tol: &Tolerances,
) -> CaseOutcome {
    let Some(s) = &spec.structure else {
        return compare_case(spec, log, reports, tol);
    };
    if let Some(m) = log_failure(log) {
        return CaseOutcome::ExecFailed(m);
    }
    if tag_problem(s, log) {
        return CaseOutcome::ExecFailed(TAG_PROBLEM_REASON.to_string());
    }
    let setup_names: Vec<&str> = s.steps.iter().filter(|d| d.setup).map(|d| d.name).collect();
    let followed_names: Vec<&str> = s
        .steps
        .iter()
        .filter(|d| d.followed)
        .map(|d| d.name)
        .collect();
    let main: Vec<&Record> = log
        .records
        .iter()
        .filter(|r| !setup_names.contains(&r.tags.step.as_str()))
        .collect();
    let counted: Vec<&Record> = main
        .iter()
        .copied()
        .filter(|r| !followed_names.contains(&r.tags.step.as_str()))
        .collect();
    let answered: Vec<&Record> = if s.shape == Shape::Redirect {
        main.iter()
            .copied()
            .filter(|r| {
                followed_names.contains(&r.tags.step.as_str())
                    || !(r.status == 302 && r.ending == Ending::Responded)
            })
            .collect()
    } else {
        counted.clone()
    };
    let rate_span = spec.check_rate.then(|| read_span_secs(&counted));
    if rate_span.is_some_and(|x| x <= 0.0) {
        return CaseOutcome::ExecFailed(TOO_FEW_FOR_RATE.to_string());
    }
    let name = spec.samples.first().copied().unwrap_or("");
    let report = spec
        .samples
        .first()
        .and_then(|n| reports.get(*n))
        .unwrap_or(&Value::Null);
    let basis_rows = match basis_steps(report) {
        Ok(b) => b,
        Err(m) => return CaseOutcome::ExecFailed(m),
    };
    let sample = match resolve_sample(name, report) {
        Ok(x) => x,
        Err(m) => return CaseOutcome::ExecFailed(m),
    };

    let steps = report.get("steps").and_then(Value::as_array);
    let summary = report.get("summary").unwrap_or(&Value::Null);
    let mut out = Vec::new();

    let mut part = Vec::new();
    run_count_items(&counted, &answered, report, &mut part);
    let step_sum = steps.map_or(f64::NAN, |a| {
        a.iter()
            .map(|x| x.get("count").map_or(f64::NAN, num))
            .fold(0.0, add)
    });
    part.push(identity_item(
        "스텝 합계 = 요청 수",
        summary.get("count").map_or(f64::NAN, num),
        step_sum,
    ));
    let unknown = steps.map_or(f64::NAN, |a| {
        a.iter()
            .filter(|x| {
                let id = x.get("step_id").and_then(Value::as_str);
                !s.steps.iter().any(|d| Some(d.id) == id)
            })
            .count() as f64
    });
    part.push(handicap_zero("리포트에만 있는 스텝 수", unknown));
    if spec.check_dropped {
        part.push(dropped_item(report));
    }
    let sub = subset_of(&answered, sample);
    let body = BasisSide {
        name: "본문까지",
        truth: sub.iter().filter_map(|r| capped_last_us(r)).collect(),
        measured: non_null(summary, "stats").filter(|x| x.is_object()),
        missing_note: NO_SUMMARY_STATS,
        a_us: &|t, st| t.step_a_us(spec.tol_id(), "", st),
    };
    stat_items(
        spec,
        "",
        &body,
        first_conn(&sub),
        tol,
        &STRUCTURE_STATS,
        &mut part,
    );
    if let Some(span) = rate_span {
        part.push(rate_item(counted.len(), span, summary, tol));
    }
    with_section("run 전체", part, &mut out);

    for d in s.steps.iter().filter(|d| !d.setup && !d.followed) {
        let recs = records_of(&counted, d.name);
        let last_response: &[&Record] = if s.shape == Shape::Redirect {
            &answered
        } else {
            &recs
        };
        let row = row_by_id(steps, d.id);
        let mut part = Vec::new();
        part.push(count_item(
            "요청 수",
            recs.len() as u64,
            field(row, "count"),
        ));
        let dist = row
            .and_then(|r| r.get("status_counts"))
            .and_then(Value::as_object);
        status_items("", &truth_codes(last_response), dist, &mut part);
        part.push(count_item(
            "오류 수",
            error_count(last_response),
            field(row, "error_count"),
        ));
        let sub = subset_of(last_response, sample);
        let side = BasisSide {
            name: "본문까지",
            truth: sub.iter().filter_map(|r| capped_last_us(r)).collect(),
            measured: row_by_id(Some(basis_rows), d.id)
                .and_then(|b| non_null(b, "body"))
                .filter(|b| b.is_object()),
            missing_note: NO_STEP_BODY_STATS,
            a_us: &|t, st| t.step_a_us(spec.tol_id(), d.name, st),
        };
        stat_items(
            spec,
            "",
            &side,
            first_conn(&sub),
            tol,
            &STRUCTURE_STATS,
            &mut part,
        );
        with_section(&format!("스텝 {}", d.name), part, &mut out);
    }

    let mut part = Vec::new();
    structure_items(spec, s, log, &main, &counted, report, tol, &mut part);
    with_section("구조", part, &mut out);
    if s.shape == Shape::Redirect {
        for item in out
            .iter_mut()
            .filter(|i| i.unit == Unit::Micros && i.note.as_deref() == Some(NO_UPPER_NOTE))
        {
            item.note = Some(REDIRECT_NOTE.to_string());
        }
    }
    CaseOutcome::Compared(out)
}

/// 소제목 `구조`의 행. 모양마다 다르다.
#[allow(clippy::too_many_arguments)]
fn structure_items(
    spec: &CaseSpec,
    s: &Structure,
    log: &CaseLog,
    main: &[&Record],
    counted: &[&Record],
    report: &Value,
    tol: &Tolerances,
    out: &mut Vec<Item>,
) {
    if s.shape != Shape::Parallel {
        out.push(truth_server_zero("VU 번호 겹침", vu_overlaps(main)));
        out.push(truth_server_zero(
            "스텝 순서가 어긋난 반복",
            order_violations(main, &*expected_order(s)),
        ));
    }
    if !s.fanout.is_some_and(|f| f.by_rate) {
        out.push(truth_server_zero("반복 번호가 빠진 VU", iter_gap_vus(main)));
    }
    let steps = report.get("steps").and_then(Value::as_array);
    match s.shape {
        Shape::Steps => {}
        Shape::Redirect => {
            let hops = counted.len() as u64;
            let landings = (main.len() - counted.len()) as u64;
            out.push(expected_vs_truth_server(
                "정답 서버가 받은 요청 수(리다이렉트 포함)",
                Some(2 * hops),
                hops + landings,
            ));
        }
        Shape::Loop { repeat } => loop_items(s, main, steps, Some(repeat), repeat, out),
        Shape::LoopWhile { max } => {
            loop_items(s, main, steps, None, max, out);
            while_items(s, main, report, max, out);
        }
        Shape::Branch => branch_items(s, main, report, out),
        Shape::Parallel => parallel_items(spec, s, log, report, tol, out),
        Shape::Setup => setup_items(spec, s, log, report, out),
    }
    if let Some(f) = &s.fanout {
        fanout_items(f, main, report, out);
    }
}

/// 번호 글자: 0부터 ①…⑳, 그 뒤는 `(21)`부터.
fn ordinal_label(k: usize) -> String {
    match u32::try_from(k)
        .ok()
        .filter(|k| *k < 20)
        .and_then(|k| char::from_u32(0x2460 + k))
    {
        Some(c) => c.to_string(),
        None => format!("({})", k + 1),
    }
}

/// 요청 수가 큰 것부터, 같으면 오류 수가 큰 것부터. 요청 수가 NaN인 쌍은 맨 뒤.
fn worker_pair_order(a: &(f64, f64), b: &(f64, f64)) -> std::cmp::Ordering {
    match (a.0.is_nan(), b.0.is_nan()) {
        (true, true) => b.1.total_cmp(&a.1),
        (true, false) => std::cmp::Ordering::Greater,
        (false, true) => std::cmp::Ordering::Less,
        (false, false) => b.0.total_cmp(&a.0).then(b.1.total_cmp(&a.1)),
    }
}

/// 부하기 여러 대 시험의 행(spec R18). 리포트 `worker_breakdown`이 없거나 배열이 아니면 값은 NaN.
fn fanout_items(f: &Fanout, main: &[&Record], report: &Value, out: &mut Vec<Item>) {
    let ranges = shard_ranges(f.total, f.workers);
    let groups = by_range(main, &ranges);
    let rows = report.get("worker_breakdown").and_then(Value::as_array);

    out.push(sourced(
        count_item(
            "부하기 수",
            u64::from(f.workers),
            rows.map_or(f64::NAN, |r| r.len() as f64),
        ),
        Reference::Expected,
        Source::Handicap,
    ));
    if !f.by_rate {
        out.push(expected_vs_truth_server(
            "VU 번호 수",
            Some(u64::from(f.total)),
            distinct_vus(main),
        ));
    }
    out.push(truth_server_zero(
        "범위 밖 VU 번호의 요청",
        out_of_range(main, f.total),
    ));

    let mut truth_pairs: Vec<(u64, u64)> = groups
        .iter()
        .map(|g| (g.len() as u64, error_count(g)))
        .collect();
    truth_pairs.sort_by(|a, b| b.cmp(a));
    let mut measured_pairs: Option<Vec<(f64, f64)>> = rows.map(|rows| {
        rows.iter()
            .map(|x| {
                (
                    x.get("count").map_or(f64::NAN, num),
                    x.get("errors").map_or(f64::NAN, num),
                )
            })
            .collect()
    });
    if let Some(pairs) = &mut measured_pairs {
        pairs.sort_by(worker_pair_order);
    }
    let n = (f.workers as usize).max(rows.map_or(0, Vec::len));
    let shown = n.min(f.workers as usize + EXTRA_ROWS);
    let at = |k: usize| {
        let truth = truth_pairs.get(k).copied().unwrap_or((0, 0));
        let measured = measured_pairs
            .as_ref()
            .and_then(|p| p.get(k).copied())
            .unwrap_or((f64::NAN, f64::NAN));
        (truth, measured)
    };
    for k in 0..shown {
        let ((truth, _), (measured, _)) = at(k);
        out.push(count_item(
            &format!("부하기별 요청 수 {}", ordinal_label(k)),
            truth,
            measured,
        ));
    }
    for k in 0..shown {
        let ((_, truth), (_, measured)) = at(k);
        out.push(count_item(
            &format!("부하기별 오류 수 {}", ordinal_label(k)),
            truth,
            measured,
        ));
    }
    out.extend(rest_item("보이지 않은 나머지 부하기 줄", n - shown));
    let summary_count = report
        .get("summary")
        .and_then(|s| s.get("count"))
        .map_or(f64::NAN, num);
    let sum = rows.map_or(f64::NAN, |rows| {
        rows.iter()
            .map(|x| x.get("count").map_or(f64::NAN, num))
            .fold(0.0, add)
    });
    out.push(identity_item("부하기별 합계 = 요청 수", summary_count, sum));

    if f.by_rate {
        let duplicates: u64 = groups.iter().map(|g| iter_duplicates(g)).sum();
        let holes: u64 = groups
            .iter()
            .zip(&ranges)
            .map(|(g, (_, slots))| iter_holes_before_tail(g, *slots))
            .sum();
        out.push(truth_server_zero("반복 번호 겹침", duplicates));
        out.push(truth_server_zero(
            "run 끝이 아닌 자리의 빠진 반복 번호",
            holes,
        ));
    }
}

/// 반복 본문 스텝의 회차별 요청 수(spec R11). 스텝 줄이 없으면 값은 NaN,
/// `loop_breakdown`이 없거나 비면 회차 줄 값은 0.
fn loop_items(
    s: &Structure,
    main: &[&Record],
    steps: Option<&Vec<Value>>,
    repeat: Option<u32>,
    bound: u32,
    out: &mut Vec<Item>,
) {
    let Some(body) = s.steps.iter().find(|d| d.in_loop) else {
        return;
    };
    let truth: BTreeMap<u64, u64> = loop_index_counts(&records_of(main, body.name))
        .into_iter()
        .map(|(k, c)| (u64::from(k), c))
        .collect();
    let rows: Option<Vec<&Value>> = row_by_id(steps, body.id).map(|r| {
        r.get("loop_breakdown")
            .and_then(Value::as_array)
            .map(|a| a.iter().collect())
            .unwrap_or_default()
    });
    let index = |x: &Value| x.get("loop_index").and_then(Value::as_u64);
    let sums = rows
        .as_ref()
        .map(|rows| sums_by_key(rows.iter().copied(), index, "count"));
    let mut ks: BTreeSet<u64> = truth.keys().copied().collect();
    if let Some(sums) = &sums {
        ks.extend(sums.keys().copied());
    }
    let (shown, hidden) = capped_keys(ks, |k| k < u64::from(bound));
    for k in shown {
        let measured = sums
            .as_ref()
            .map_or(f64::NAN, |m| m.get(&k).copied().unwrap_or(0.0));
        out.push(count_item(
            &format!("회차 {} 요청 수", k.saturating_add(1)),
            truth.get(&k).copied().unwrap_or(0),
            measured,
        ));
    }
    out.extend(rest_item("보이지 않은 나머지 회차", hidden));
    let overflow = rows.as_ref().map_or(f64::NAN, |rows| {
        rows.iter().filter(|x| index(x).is_none()).count() as f64
    });
    out.push(handicap_zero("상한을 넘은 회차 줄", overflow));
    if let Some(repeat) = repeat {
        let n = rows.as_ref().map_or(f64::NAN, |r| r.len() as f64);
        out.push(sourced(
            count_item("회차 줄 수", u64::from(repeat), n),
            Reference::Expected,
            Source::Handicap,
        ));
    }
}

/// 조건 반복의 회차별 종료 수와 진입·회차 띠(spec R12).
fn while_items(s: &Structure, main: &[&Record], report: &Value, max: u32, out: &mut Vec<Item>) {
    let Some(body) = s.steps.iter().find(|d| d.in_loop) else {
        return;
    };
    let w = records_of(main, body.name);
    let total = w.len() as u64;
    let first = w.iter().filter(|r| r.tags.l == Some(0)).count() as u64;
    let vus = distinct_vus(&w);
    let mut done: BTreeMap<u64, u64> = BTreeMap::new();
    for r in &w {
        if r.mark == MARK_DONE && r.ending == Ending::Responded {
            if let Some(l) = r.tags.l {
                *done.entry(u64::from(l) + 1).or_default() += 1;
            }
        }
    }
    let exits = node_block(report, "loop_exits", s.node_id);
    let buckets = exits
        .and_then(|b| b.get("buckets"))
        .and_then(Value::as_array);
    let pass = |x: &Value| x.get("pass").and_then(Value::as_u64);
    let sums = buckets.map(|b| sums_by_key(b, pass, "completed"));
    let mut ks: BTreeSet<u64> = BTreeSet::from([1, 2, 3]);
    ks.extend(done.keys().copied());
    if let Some(sums) = &sums {
        ks.extend(sums.keys().copied());
    }
    // 지금의 고정 {1,2,3}은 늘 행이고, 1…max도 범위 안이다(0은 범위 밖).
    let (shown, hidden) = capped_keys(ks, |k| {
        (1..=3).contains(&k) || (1..=u64::from(max)).contains(&k)
    });
    for k in shown {
        let measured = sums
            .as_ref()
            .map_or(f64::NAN, |m| m.get(&k).copied().unwrap_or(0.0));
        out.push(count_item(
            &format!("{k}회차에서 끝난 반복 수"),
            done.get(&k).copied().unwrap_or(0),
            measured,
        ));
    }
    out.extend(rest_item("보이지 않은 나머지 종료 회차", hidden));
    let overflow = buckets.map_or(f64::NAN, |b| {
        b.iter().filter(|x| pass(x).is_none()).count() as f64
    });
    out.push(handicap_zero("회차 칸을 넘은 종료 줄", overflow));
    out.push(band_item(
        "시작한 회차 수",
        total,
        total + vus,
        field(exits, "passes"),
    ));
    out.push(band_item(
        "반복 진입 수",
        first,
        first + vus,
        field(exits, "entered"),
    ));
    out.push(handicap_zero(
        "최대 횟수에 닿은 반복 수",
        field(exits, "exhausted"),
    ));
    out.push(band_item(
        "마치지 못한 반복 수",
        0,
        vus,
        field(exits, "truncated"),
    ));
}

/// (리포트 분기 이름, kind, 분기 스텝, d의 응답 종류 표시).
const BRANCHES: [(&str, &str, &str, u8); 3] = [
    ("then", "a", "ta", MARK_KIND_A),
    ("elif_0", "b", "tb", MARK_KIND_B),
    ("else", "c", "tc", MARK_KIND_C),
];

/// 분기 결정 수(spec R13). 결정 블록이 없으면 값은 NaN, 블록 안에 그 분기 줄이 없으면 0.
fn branch_items(s: &Structure, main: &[&Record], report: &Value, out: &mut Vec<Item>) {
    let branches = node_block(report, "if_breakdown", s.node_id)
        .and_then(|b| b.get("branches"))
        .and_then(Value::as_array);
    fn name_of(x: &Value) -> Option<&str> {
        x.get("branch").and_then(Value::as_str)
    }
    let sums = branches.map(|a| sums_by_key(a, name_of, "count"));
    let count_of = |name: &str| {
        sums.as_ref()
            .map_or(f64::NAN, |m| m.get(name).copied().unwrap_or(0.0))
    };
    for (branch, kind, step, mark) in BRANCHES {
        let lo = records_of(main, step).len() as u64;
        let hi = main
            .iter()
            .filter(|r| r.tags.step == "d" && r.mark == mark && r.ending == Ending::Responded)
            .count() as u64;
        out.push(band_item(
            &format!("분기 결정 수 {branch} (kind = {kind})"),
            lo,
            hi,
            count_of(branch),
        ));
    }
    out.push(handicap_zero("분기 결정 수 none", count_of("none")));
    let unknown = branches.map_or(f64::NAN, |a| {
        a.iter()
            .filter(|x| {
                !name_of(x).is_some_and(|n| matches!(n, "then" | "elif_0" | "else" | "none"))
            })
            .map(|x| x.get("count").map_or(f64::NAN, num))
            .fold(0.0, add)
    });
    out.push(handicap_zero("모르는 분기 이름의 결정 수", unknown));
}

/// 동시 분기 묶음(spec R15).
fn parallel_items(
    spec: &CaseSpec,
    s: &Structure,
    log: &CaseLog,
    report: &Value,
    tol: &Tolerances,
    out: &mut Vec<Item>,
) {
    let g = parallel_groups(log);
    let lat = node_block(report, "group_latency", s.node_id);
    out.push(count_item(
        "동시 분기 묶음 수",
        g.complete,
        field(lat, "count"),
    ));
    out.push(truth_server_zero(
        "p1·p2가 겹치지 않은 묶음",
        g.not_concurrent,
    ));
    out.push(truth_server_zero(
        "p3이 p2보다 먼저 나간 묶음",
        g.p3_before_p2,
    ));
    out.push(truth_server_zero(
        "z가 묶음보다 먼저 나간 반복",
        g.z_before_group,
    ));
    out.push(truth_server_zero(
        "같은 스텝이 두 번 온 반복",
        g.duplicate_step,
    ));
    let mut d = g.durations_us;
    if d.is_empty() {
        return;
    }
    d.sort_unstable();
    for (stat, label, key, q) in [
        (Stat::P50, "묶음 시간 p50", "p50_ms", 500),
        (Stat::P95, "묶음 시간 p95", "p95_ms", 950),
    ] {
        let t = nearest_rank(&d, q) as f64 / 1000.0;
        let upper = tol.group_a_ms(spec.tol_id(), stat).map(|a| a as f64);
        out.push(judge(
            label.to_string(),
            Unit::Millis,
            t,
            field(lat, key),
            Some(-(t * 0.001 + 1.0)),
            upper,
            upper.is_none().then(|| NO_TABLE_NOTE.to_string()),
        ));
    }
}

/// 준비 스텝(spec R16). `setup` 블록이나 그 스텝 줄이 없으면 그 값은 NaN.
fn setup_items(spec: &CaseSpec, s: &Structure, log: &CaseLog, report: &Value, out: &mut Vec<Item>) {
    let Some(sd) = s.steps.iter().find(|d| d.setup) else {
        return;
    };
    let t = setup_truth(log);
    let all: Vec<&Record> = log.records.iter().collect();
    let s_recs = records_of(&all, sd.name);
    let block = non_null(report, "setup");
    let row = row_by_id(
        block.and_then(|b| b.get("steps")).and_then(Value::as_array),
        sd.id,
    );
    out.push(count_item("준비 요청 수", t.s_total, field(row, "count")));
    out.push(count_item("준비 오류 수", t.s_failed, field(row, "errors")));
    let dist = row
        .and_then(|r| r.get("status_counts"))
        .and_then(Value::as_object);
    status_items("준비 ", &truth_codes(&s_recs), dist, out);
    let kinds = row
        .and_then(|r| r.get("failure_kinds"))
        .and_then(Value::as_object);
    out.push(count_item(
        "준비 실패 종류 http_status",
        t.s_failed,
        kinds.map_or(f64::NAN, |k| k.get("http_status").map_or(0.0, num)),
    ));
    out.push(count_item("준비 성공 VU", t.s_ok, field(block, "ok")));
    out.push(count_item(
        "준비 실패 VU",
        t.s_failed,
        field(block, "failed"),
    ));
    out.push(handicap_zero("준비 중단 VU", field(block, "interrupted")));
    let vus = spec.profile.get("vus").and_then(Value::as_u64);
    out.push(expected_vs_truth_server(
        "준비 요청을 보낸 VU 수",
        vus,
        t.s_vus,
    ));
    let mixed = report
        .get("steps")
        .and_then(Value::as_array)
        .map_or(f64::NAN, |a| {
            a.iter()
                .filter(|x| {
                    let id = x.get("step_id").and_then(Value::as_str);
                    s.steps.iter().any(|d| d.setup && Some(d.id) == id)
                })
                .count() as f64
        });
    out.push(handicap_zero("본 스텝 줄에 섞인 준비 스텝", mixed));
    out.push(truth_server_zero(
        "준비에 실패한 VU가 보낸 본 요청",
        t.m_from_failed_vu,
    ));
    out.push(truth_server_vs_truth_server(
        "본 요청을 보낸 VU 수",
        t.s_ok_vus,
        t.m_vus,
    ));
    out.push(truth_server_zero("넘겨받은 값이 다른 요청", t.wrong_k));
    out.push(truth_server_zero(
        "준비보다 먼저 나간 본 요청의 VU",
        t.m_before_s,
    ));
    if let Some(ts) = truth_stats(s_recs.iter().filter_map(|r| capped_last_us(r)).collect()) {
        let tv = ts.p50_us as f64 / 1000.0;
        out.push(judge(
            "준비 응답 시간 p50".to_string(),
            Unit::Millis,
            tv,
            field(row, "p50_ms"),
            Some(-(tv * 0.001 + 1.0)),
            None,
            Some(NO_UPPER_SETUP_NOTE.to_string()),
        ));
    }
}
