use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::cases::{CaseSpec, LatencyMode, STEP_ID};
use crate::record::{CaseLog, Ending, Record};
use crate::stats::{TruthStats, truth_stats};
use crate::tolerance::{Stat, Tolerances};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unit {
    Count,
    Micros,
    Millis,
    PerSec,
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
}

pub enum CaseOutcome {
    Compared(Vec<Item>),
    ExecFailed(String),
}

const NO_UPPER_NOTE: &str = "위쪽은 판정하지 않음(새 연결 요청 포함)";
const NO_TABLE_NOTE: &str = "위쪽은 판정하지 않음(이 판의 판정 대상이 아님)";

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

fn subset<'a>(log: &'a CaseLog, name: &str) -> Vec<&'a Record> {
    log.records
        .iter()
        .filter(|r| r.head_us().is_some())
        .filter(|r| match name {
            "passed" => r.status < 400,
            "failed" => r.status >= 400,
            _ => true,
        })
        .collect()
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
    a_us: fn(&Tolerances, &str, Stat) -> Option<u64>,
}

const NO_BASIS_STEPS: &str = "리포트에 스텝별 두 기준 응답 시간(latency_basis.steps)이 없음";
const NOT_BODY_BASIS: &str = "리포트의 응답 시간 기준이 본문까지가 아님";

/// t_last − t_read (마이크로초).
fn last_us(r: &Record) -> Option<u64> {
    r.t_last
        .map(|l| u64::try_from(l.duration_since(r.t_read).as_micros()).unwrap_or(u64::MAX))
}

/// 리포트의 `latency_basis.steps`에서 이 시나리오 스텝의 줄. 블록이 없으면 Err.
fn basis_step(report: &Value) -> Result<Option<&Value>, String> {
    let block = non_null(report, "latency_basis").ok_or(NO_BASIS_STEPS)?;
    if block.get("selected").and_then(Value::as_str) != Some("body") {
        return Err(NOT_BODY_BASIS.to_string());
    }
    let steps = non_null(block, "steps")
        .and_then(Value::as_array)
        .ok_or(NO_BASIS_STEPS)?;
    Ok(steps
        .iter()
        .find(|s| s.get("step_id").and_then(Value::as_str) == Some(STEP_ID)))
}

/// 스텝 줄 한쪽의 표본 수. 스텝 줄이 없으면 NaN, 그쪽이 null(표본 없음)이면 0.
fn side_count(step: Option<&Value>, side: &str) -> f64 {
    match step.map(|s| s.get(side).unwrap_or(&Value::Null)) {
        None => f64::NAN,
        Some(Value::Null) => 0.0,
        Some(v) => v.get("count").map_or(f64::NAN, num),
    }
}

/// 일곱 통계 행(또는 통계가 없다는 불일치 한 줄).
fn stat_items(
    spec: &CaseSpec,
    prefix: &str,
    side: &BasisSide,
    k: u64,
    tol: &Tolerances,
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
        });
        return;
    };
    for stat in STATS {
        let t = stat_truth(&truth, stat) as f64;
        let m = measured.get(stat_key(stat)).map_or(f64::NAN, num);
        let lower = -(t * 0.001 + 1.0);
        let gated = q_milli(stat).is_some_and(|q| 2 * k * 1000 >= n * (1000 - q));
        let skipped = spec.latency == LatencyMode::LowerOnly || stat == Stat::Max || gated;
        let a = if skipped {
            None
        } else {
            (side.a_us)(tol, spec.id, stat)
        };
        let upper = a.map(|a| a as f64 + t * 0.001);
        let note = if skipped {
            Some(NO_UPPER_NOTE.to_string())
        } else if upper.is_none() {
            Some(NO_TABLE_NOTE.to_string())
        } else {
            None
        };
        out.push(judge(
            format!("{prefix}{} {}", side.name, stat_label(stat)),
            Unit::Micros,
            t,
            m,
            Some(lower),
            upper,
            note,
        ));
    }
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
        let resolved = if name.is_empty() {
            match report
                .get("sample")
                .and_then(|s| s.get("selected"))
                .and_then(Value::as_str)
            {
                Some(s @ ("passed" | "failed" | "all")) => s,
                _ => return Err("리포트의 응답 시간 표본 표시가 없거나 알 수 없음".to_string()),
            }
        } else {
            name
        };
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
                    .sum::<f64>()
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
            truth: records.iter().filter_map(|r| last_us(r)).collect(),
            measured: summary,
            missing_note: "리포트에 응답 시간 통계가 없음(정답 서버 칸은 p50)",
            a_us: Tolerances::body_a_us,
        };
        let header = BasisSide {
            name: "헤더까지",
            truth: records.iter().filter_map(|r| r.head_us()).collect(),
            measured: step_side("header"),
            missing_note: "리포트에 스텝별 헤더까지 통계가 없음(정답 서버 칸은 p50)",
            a_us: Tolerances::a_us,
        };
        for (side, key) in [(&body, "body"), (&header, "header")] {
            out.push(count_item(
                &format!("{prefix}{} 표본 수", side.name),
                side.truth.len() as u64,
                side_count(step, key),
            ));
        }
        stat_items(spec, prefix, &body, k, tol, out);
        stat_items(spec, prefix, &header, k, tol, out);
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
    let truth = truth_stats(responded_200.iter().filter_map(|r| r.body_us()).collect());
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
    if log.overflowed {
        return CaseOutcome::ExecFailed("정답 서버 기록 상한 초과".to_string());
    }
    if log.records.is_empty() {
        return CaseOutcome::ExecFailed(UNREACHABLE_REASON.to_string());
    }
    if log
        .records
        .iter()
        .any(|r| r.ending == Ending::OutOfProtocol)
    {
        return CaseOutcome::ExecFailed("정답 서버가 다루지 않는 요청을 받음".to_string());
    }

    let rate_span = spec.check_rate.then(|| {
        let first = log.records.iter().map(|r| r.t_read).min();
        let last = log.records.iter().map(|r| r.t_read).max();
        first
            .zip(last)
            .map_or(0.0, |(f, l)| l.duration_since(f).as_secs_f64())
    });
    if rate_span.is_some_and(|s| s <= 0.0) {
        return CaseOutcome::ExecFailed("처리량을 계산할 요청이 부족함".to_string());
    }

    let report = spec
        .samples
        .first()
        .and_then(|n| reports.get(*n))
        .unwrap_or(&Value::Null);
    let summary = report.get("summary").unwrap_or(&Value::Null);
    let mut out = Vec::new();

    let total = log.records.len() as u64;
    let summary_count = summary.get("count").map_or(f64::NAN, num);
    out.push(count_item("요청 수", total, summary_count));

    let mut truth_codes: BTreeMap<u16, u64> = BTreeMap::new();
    for r in &log.records {
        match r.ending {
            Ending::Responded => *truth_codes.entry(r.status).or_default() += 1,
            Ending::ClosedBeforeResponse => *truth_codes.entry(0).or_default() += 1,
            Ending::ClosedDuringBody | Ending::OutOfProtocol => {}
        }
    }
    let dist = report.get("status_distribution").and_then(Value::as_object);
    let mut codes: BTreeSet<u16> = truth_codes.keys().copied().collect();
    let mut odd_keys: Vec<&String> = Vec::new();
    if let Some(d) = dist {
        for k in d.keys() {
            match k.parse::<u16>() {
                Ok(c) => {
                    codes.insert(c);
                }
                Err(_) => odd_keys.push(k),
            }
        }
    }
    let mut codes: Vec<u16> = codes.into_iter().collect();
    codes.sort_by_key(|&c| if c == 0 { u32::MAX } else { u32::from(c) });
    for code in codes {
        let measured = dist.map_or(f64::NAN, |d| d.get(&code.to_string()).map_or(0.0, num));
        let truth = truth_codes.get(&code).copied().unwrap_or(0);
        out.push(count_item(&status_label(code), truth, measured));
    }
    for key in odd_keys {
        let measured = dist.and_then(|d| d.get(key)).map_or(f64::NAN, num);
        out.push(count_item(&format!("상태 코드 {key}"), 0, measured));
    }

    let truth_errors = log
        .records
        .iter()
        .filter(|r| match r.ending {
            Ending::Responded => r.status >= 400,
            Ending::ClosedBeforeResponse => true,
            Ending::ClosedDuringBody | Ending::OutOfProtocol => false,
        })
        .count() as u64;
    out.push(count_item(
        "오류 수",
        truth_errors,
        summary.get("errors").map_or(f64::NAN, num),
    ));

    let mid_body = log
        .records
        .iter()
        .filter(|r| r.ending == Ending::ClosedDuringBody)
        .count() as u64;
    out.push(sourced(
        count_item("본문 도중 끊김", 0, mid_body as f64),
        Reference::Expected,
        Source::TruthServer,
    ));

    let dist_sum = dist.map_or(f64::NAN, |d| d.values().map(num).sum::<f64>());
    let identity = |label: &str, measured: f64| {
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
    };
    out.push(identity("상태 코드 합계 = 요청 수", dist_sum));
    let windows_sum = report
        .get("windows")
        .and_then(Value::as_array)
        .map_or(f64::NAN, |w| {
            w.iter()
                .map(|x| x.get("count").map_or(f64::NAN, num))
                .sum::<f64>()
        });
    out.push(identity("초별 합계 = 요청 수", windows_sum));

    if spec.check_dropped {
        out.push(sourced(
            count_item(
                "보내지 못한 도착",
                0,
                report.get("dropped").map_or(f64::NAN, num),
            ),
            Reference::Expected,
            Source::Handicap,
        ));
    }
    let download = spec
        .check_download
        .then(|| download_items(log, report, tol));
    if let Some((count, _)) = &download {
        out.push(count.clone());
    }
    if let Err(m) = latency_items(spec, log, reports, tol, &mut out) {
        return CaseOutcome::ExecFailed(m);
    }
    if let Some((_, bands)) = download {
        out.extend(bands);
    }

    if let Some(span) = rate_span {
        let measured = summary.get("rps").map_or(f64::NAN, num);
        let truth = total as f64 / span;
        let band = truth * tol.rate_rel();
        out.push(judge(
            "초당 요청 수".to_string(),
            Unit::PerSec,
            truth,
            measured,
            Some(-band),
            Some(band),
            None,
        ));
    }

    CaseOutcome::Compared(out)
}
