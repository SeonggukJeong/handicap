//! CSV/XLSX serialization of reports (single-run + N-run comparison).
//! Pure functions over `ReportJson` (built via build_report_for_run).
use crate::connection_mode::ConnectionsReport;
use crate::latency_basis::LatencyBasis;
use crate::latency_stats::{CAP_US, LatencyStats};
use crate::report::{ReportJson, SetupReport};
use crate::request_mix::SnapshotRow;
use crate::request_mix::report::{MixReport, MixSegment};
use crate::sample::{Sample, SampleBlock};
use crate::steady::{Basis, BasisState};
use rust_xlsxwriter::{Color, Format, Workbook, Worksheet};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

mod failure_codes;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Polarity {
    Good,
    Bad,
    Neutral,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Delta {
    pub pct: Option<f64>,
    pub polarity: Polarity,
    /// 한쪽이라도 60초 칸이라 변화율을 낼 수 없다(`pct`는 None).
    pub capped: bool,
}

/// 비교 요약의 지표 순서(화면 `compareReports.ts`와 같은 순서). 시간 지표 여덟 + rps + error_rate.
const SUMMARY_METRICS: [&str; 10] = [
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

/// 스텝별 비교 지표 순서(비교 CSV·XLSX의 스텝 통계 행).
const STEP_METRICS: [&str; 6] = [
    "p95_ms", "mean_ms", "min_ms", "max_ms", "stdev_ms", "p90_ms",
];

/// 응답 시간 지표(낮을수록 좋음)인가.
fn is_time_metric(metric: &str) -> bool {
    matches!(
        metric,
        "p50_ms" | "p90_ms" | "p95_ms" | "p99_ms" | "mean_ms" | "min_ms" | "max_ms" | "stdev_ms"
    )
}

/// 비교에 쓰는 값 하나. `us`는 시간 지표일 때만(CSV 글자용), `cut`은 60초 칸에 걸린 값.
#[derive(Debug, Clone, Copy)]
struct MetricVal {
    v: f64,
    /// 시간 지표의 원래 µs — 비교 CSV 글자가 읽는다.
    us: Option<u64>,
    cut: bool,
}

/// `stats`에서 시간 지표 하나를 꺼낸다. 평균·표준편차는 `stats.capped`, 나머지는 µs ≥ `CAP_US`로 「잘림」.
fn stat_val(stats: &LatencyStats, metric: &str) -> Option<MetricVal> {
    let (us, cut) = match metric {
        "p50_ms" => (stats.p50_us, stats.p50_us >= CAP_US),
        "p90_ms" => (stats.p90_us, stats.p90_us >= CAP_US),
        "p95_ms" => (stats.p95_us, stats.p95_us >= CAP_US),
        "p99_ms" => (stats.p99_us, stats.p99_us >= CAP_US),
        "mean_ms" => (stats.mean_us, stats.capped),
        "min_ms" => (stats.min_us, stats.min_us >= CAP_US),
        "max_ms" => (stats.max_us, stats.max_us >= CAP_US),
        "stdev_ms" => (stats.stdev_us, stats.capped),
        _ => return None,
    };
    Some(MetricVal {
        v: us as f64 / 1000.0,
        us: Some(us),
        cut,
    })
}

/// lower_is_better metrics return true. count/duration are neutral (caller excludes them).
fn delta(metric: &str, base: f64, val: f64) -> Delta {
    let lower_is_better =
        is_time_metric(metric) || matches!(metric, "error_rate" | "setup_failed" | "setup_errors");
    let pct = if base == 0.0 {
        None
    } else {
        Some((val - base) / base)
    };
    let polarity = if val == base {
        Polarity::Neutral
    } else if (val < base) == lower_is_better {
        Polarity::Good
    } else {
        Polarity::Bad
    };
    Delta {
        pct,
        polarity,
        capped: false,
    }
}

/// 60초 칸 규칙을 얹은 변화율. 둘 다 안 잘렸으면 `delta`와 같다. 한쪽만 잘렸으면 `pct: None`·`capped`,
/// 방향은 비교 쪽이 잘렸고 값 ≥ 기준이면 bad, 기준 쪽이 잘렸고 값 ≥ 비교면 good, 아니면 neutral.
/// 둘 다 잘렸으면 neutral.
fn delta_of(metric: &str, base: MetricVal, val: MetricVal) -> Delta {
    let polarity = match (base.cut, val.cut) {
        (false, false) => return delta(metric, base.v, val.v),
        (true, true) => Polarity::Neutral,
        (false, true) if val.v >= base.v => Polarity::Bad,
        (true, false) if base.v >= val.v => Polarity::Good,
        _ => Polarity::Neutral,
    };
    Delta {
        pct: None,
        polarity,
        capped: true,
    }
}

/// pct 분수를 UI `formatPct`(`ui/src/components/compare/CompareMatrix.tsx`)와 동일하게: 부호 + 소수1자리 + '%'.
/// 음수 pct는 자체 '-'를 가지므로 양수/0에만 '+'를 붙인다.
fn format_pct(pct: f64) -> String {
    let sign = if pct >= 0.0 { "+" } else { "" };
    format!("{sign}{:.1}%", pct * 100.0)
}

/// 비교 Δ 셀 텍스트(글리프 + %)를 UI `DeltaChip`(`ui/src/components/compare/CompareMatrix.tsx`)과 1:1로 생성.
/// 글리프는 값이 움직인 방향(pct 부호: 양수=▲·음수=▼·0=없음, pct None은 value>0 ? ▲ 신규 : 동일) —
/// 좋고 나쁨은 색(극성)만 말한다. 60초 칸(capped)만 시간 지표(낮을수록 좋음)라 극성이 곧 방향:
/// Bad=▲, Good=▼, Neutral=없음.
fn delta_cell_text(d: &Delta, value: f64) -> String {
    if d.capped {
        return match d.polarity {
            Polarity::Bad => "▲ —".to_string(),
            Polarity::Good => "▼ —".to_string(),
            Polarity::Neutral => "—".to_string(),
        };
    }
    match d.pct {
        None if value > 0.0 => "▲ 신규".to_string(),
        None => "동일".to_string(),
        Some(p) if p > 0.0 => format!("▲ {}", format_pct(p)),
        Some(p) if p < 0.0 => format!("▼ {}", format_pct(p)),
        Some(p) => format_pct(p),
    }
}

/// 통과한 요청이 하나도 없어 응답 시간이 「값 없음」인가. 통과 = `count − errors`
/// (「보내지 않음」도 오류에 든다). 나눌 수 없는 옛 run은 `default == All`이라 늘 거짓.
fn latency_missing(sample: &SampleBlock, count: u64, errors: u64) -> bool {
    sample.default == Sample::Passed && count == errors
}

/// 비교용 요약 값. 시간 지표는 `summary.stats`에서(없거나 통과한 요청이 없으면 `None`),
/// `rps`·`error_rate`는 그대로(`cut: false`).
fn summary_value(r: &ReportJson, metric: &str) -> Option<MetricVal> {
    let plain = |v: f64| {
        Some(MetricVal {
            v,
            us: None,
            cut: false,
        })
    };
    match metric {
        "rps" => plain(r.summary.rps),
        "error_rate" => plain(if r.summary.count == 0 {
            0.0
        } else {
            r.summary.errors as f64 / r.summary.count as f64
        }),
        _ if is_time_metric(metric) => {
            if latency_missing(&r.sample, r.summary.count, r.summary.errors) {
                return None;
            }
            r.summary.stats.as_ref().and_then(|s| stat_val(s, metric))
        }
        _ => None,
    }
}

/// 비교용 스텝 값(시간 지표만). 스텝이 없거나 통과한 요청이 없거나 `stats`가 없으면 `None`.
fn step_value(r: &ReportJson, step_id: &str, metric: &str) -> Option<MetricVal> {
    let st = r.steps.iter().find(|s| s.step_id == step_id)?;
    if latency_missing(&r.sample, st.count, st.error_count) {
        return None;
    }
    st.stats.as_ref().and_then(|s| stat_val(s, metric))
}

fn sample_label(s: Sample) -> &'static str {
    match s {
        Sample::Passed => "passed",
        Sample::Failed => "failed",
        Sample::All => "all",
    }
}

/// µs 정수 → ms 소수 3자리 글자(부동소수 없이).
fn ms3(us: u64) -> String {
    format!("{}.{:03}", us / 1000, us % 1000)
}

/// 단일 run CSV·XLSX의 통계 칸 머리(스텝 표·`*` 행). 앞 여덟은 `stat_us`와 같은 순서.
const STAT_COLS: [&str; 9] = [
    "min_ms", "mean_ms", "p50_ms", "p90_ms", "p95_ms", "p99_ms", "max_ms", "stdev_ms", "capped",
];

/// `STAT_COLS` 앞 여덟 칸의 µs 값.
fn stat_us(s: &LatencyStats) -> [u64; 8] {
    [
        s.min_us, s.mean_us, s.p50_us, s.p90_us, s.p95_us, s.p99_us, s.max_us, s.stdev_us,
    ]
}

/// 정수 ms 칸(준비 스텝·창)의 60초 칸 처리: 60,000 이상이면 `(60_000, true)`.
fn cap_ms(ms: u64) -> (u64, bool) {
    if ms >= CAP_US / 1000 {
        (CAP_US / 1000, true)
    } else {
        (ms, false)
    }
}

/// CSV 통계 칸 아홉 개. `stats`가 없거나 통과한 요청이 없으면(`missing`) 전부 빈 칸.
fn stat_csv_cells(stats: Option<&LatencyStats>, missing: bool) -> Vec<String> {
    match stats {
        Some(s) if !missing => {
            let mut v: Vec<String> = stat_us(s).iter().map(|us| ms3(*us)).collect();
            v.push(s.capped.to_string());
            v
        }
        _ => vec![String::new(); STAT_COLS.len()],
    }
}

/// XLSX 통계 칸 아홉 개를 `first_col`부터 쓴다(시간은 숫자, `capped`는 불리언). 값 없음이면 비운다.
fn write_stat_cells(
    ws: &mut Worksheet,
    row: u32,
    first_col: u16,
    stats: Option<&LatencyStats>,
    missing: bool,
) {
    let Some(s) = stats.filter(|_| !missing) else {
        return;
    };
    for (i, us) in stat_us(s).iter().enumerate() {
        ws.write_number(row, first_col + i as u16, *us as f64 / 1000.0)
            .expect("w");
    }
    ws.write_boolean(row, first_col + 8, s.capped).expect("w");
}

/// 모든 CSV/XLSX 인사이트 표면이 공유하는 정규 컬럼 순서(단일 소스).
/// `Insight` 구조체(insights.rs) 필드 순서와 일치. 비교 표면은 `run_id` 열을
/// 앞에 붙이고, 이 23열은 모든 표면에서 동일하다.
const INSIGHT_COLUMNS: [&str; 23] = [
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

/// 사용자 글자 칸이 `=`·`+`·`-`·`@`·탭·CR로 시작하면 스프레드시트가 수식으로 읽으므로 `'`를 앞에 붙인다.
fn csv_text(s: &str) -> std::borrow::Cow<'_, str> {
    if s.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        std::borrow::Cow::Owned(format!("'{s}"))
    } else {
        std::borrow::Cow::Borrowed(s)
    }
}

/// 인사이트 하나를 23개 CSV 셀로(None → 빈 문자열), `INSIGHT_COLUMNS` 순서.
fn insight_csv_cells(ins: &crate::insights::Insight) -> Vec<String> {
    let f = |v: Option<f64>| v.map(|x| x.to_string()).unwrap_or_default();
    let i = |v: Option<i64>| v.map(|x| x.to_string()).unwrap_or_default();
    vec![
        ins.kind.clone(),
        ins.severity.clone(),
        ins.step_id
            .as_deref()
            .map(|v| csv_text(v).into_owned())
            .unwrap_or_default(),
        ins.metric.clone().unwrap_or_default(),
        f(ins.value),
        f(ins.pct),
        ins.count.map(|x| x.to_string()).unwrap_or_default(),
        ins.status_class.clone().unwrap_or_default(),
        i(ins.window_seconds),
        f(ins.recommended),
        ins.cause.clone().unwrap_or_default(),
        f(ins.recommended_workers),
        i(ins.onset_second),
        f(ins.achieved_per_sec),
        f(ins.target_per_sec),
        f(ins.runner_up_ms),
        ins.error_kind
            .as_deref()
            .map(|v| csv_text(v).into_owned())
            .unwrap_or_default(),
        ins.typical_in_flight
            .map(|x| x.to_string())
            .unwrap_or_default(),
        ins.max_in_flight.map(|x| x.to_string()).unwrap_or_default(),
        ins.drop_seconds.map(|x| x.to_string()).unwrap_or_default(),
        ins.measured_seconds
            .map(|x| x.to_string())
            .unwrap_or_default(),
        f(ins.attempted_per_sec),
        f(ins.sent_ratio),
    ]
}

/// 인사이트 하나의 23개 타입별 셀을 `ws`의 (row, col_offset + i)에 기록.
/// 숫자 필드는 number로, `None`은 빈 셀(미기록). col_offset = 0(단일) | 1(비교 run_id 뒤).
fn write_insight_xlsx_row(
    ws: &mut Worksheet,
    row: u32,
    col_offset: u16,
    ins: &crate::insights::Insight,
) {
    let c = |i: u16| col_offset + i;
    put_text(ws, row, c(0), &ins.kind);
    put_text(ws, row, c(1), &ins.severity);
    if let Some(v) = &ins.step_id {
        put_text(ws, row, c(2), v);
    }
    if let Some(v) = &ins.metric {
        put_text(ws, row, c(3), v);
    }
    if let Some(v) = ins.value {
        ws.write_number(row, c(4), v).expect("w");
    }
    if let Some(v) = ins.pct {
        ws.write_number(row, c(5), v).expect("w");
    }
    if let Some(v) = ins.count {
        ws.write_number(row, c(6), v as f64).expect("w");
    }
    if let Some(v) = &ins.status_class {
        put_text(ws, row, c(7), v);
    }
    if let Some(v) = ins.window_seconds {
        ws.write_number(row, c(8), v as f64).expect("w");
    }
    if let Some(v) = ins.recommended {
        ws.write_number(row, c(9), v).expect("w");
    }
    if let Some(v) = &ins.cause {
        put_text(ws, row, c(10), v);
    }
    if let Some(v) = ins.recommended_workers {
        ws.write_number(row, c(11), v).expect("w");
    }
    if let Some(v) = ins.onset_second {
        ws.write_number(row, c(12), v as f64).expect("w");
    }
    if let Some(v) = ins.achieved_per_sec {
        ws.write_number(row, c(13), v).expect("w");
    }
    if let Some(v) = ins.target_per_sec {
        ws.write_number(row, c(14), v).expect("w");
    }
    if let Some(v) = ins.runner_up_ms {
        ws.write_number(row, c(15), v).expect("w");
    }
    if let Some(v) = &ins.error_kind {
        put_text(ws, row, c(16), v);
    }
    if let Some(v) = ins.typical_in_flight {
        ws.write_number(row, c(17), v as f64).expect("w");
    }
    if let Some(v) = ins.max_in_flight {
        ws.write_number(row, c(18), f64::from(v)).expect("w");
    }
    if let Some(v) = ins.drop_seconds {
        ws.write_number(row, c(19), v as f64).expect("w");
    }
    if let Some(v) = ins.measured_seconds {
        ws.write_number(row, c(20), v as f64).expect("w");
    }
    if let Some(v) = ins.attempted_per_sec {
        ws.write_number(row, c(21), v).expect("w");
    }
    if let Some(v) = ins.sent_ratio {
        ws.write_number(row, c(22), v).expect("w");
    }
}

/// 단일-run 인사이트 CSV = 인사이트 1개당 1행(정규 컬럼). 인사이트가 없어도
/// 헤더는 항상 기록(0-byte 다운로드 방지, R11).
pub fn report_to_insights_csv(report: &ReportJson) -> Vec<u8> {
    let mut w = csv::Writer::from_writer(Vec::new());
    w.write_record(INSIGHT_COLUMNS).expect("csv header");
    for ins in &report.insights {
        w.write_record(insight_csv_cells(ins)).expect("csv row");
    }
    append_tail_blocks(w.into_inner().expect("csv flush"), report)
}

/// 비교 인사이트 CSV = long-format, (run, insight)당 1행, 선두 `run_id` 열.
/// 헤더는 항상 기록(R11). baseline 무관(인사이트엔 run간 delta 의미가 없음).
/// run 중 하나라도 응답 시간 기준 블록이 있으면 표 뒤에 빈 줄, `run_id,latency_basis` 머리글,
/// run마다(고른 순서) 한 행이 더 붙는다(블록 없는 run은 `header`). 모두 없으면 붙지 않는다.
/// 맨 끝에는 run 중 하나라도 `connections`가 있을 때 빈 줄, 연결 방식 머리글, run마다 한 행이
/// 붙는다(`connections` 없는 run은 두 칸 빈칸).
pub fn comparison_to_insights_csv(reports: &[ReportJson]) -> Vec<u8> {
    let mut w = csv::Writer::from_writer(Vec::new());
    let mut header = vec!["run_id"];
    header.extend(INSIGHT_COLUMNS);
    w.write_record(&header).expect("hdr");
    for r in reports {
        for ins in &r.insights {
            let mut rec = vec![r.run.id.clone()];
            rec.extend(insight_csv_cells(ins));
            w.write_record(&rec).expect("row");
        }
    }
    let mut out = w.into_inner().expect("flush");
    if reports.iter().any(|r| r.latency_basis.is_some()) {
        out.push(b'\n');
        let mut w = csv::Writer::from_writer(out);
        w.write_record(["run_id", "latency_basis"]).expect("hdr");
        for r in reports {
            w.write_record([r.run.id.as_str(), comparison_latency_basis_label(r)])
                .expect("row");
        }
        out = w.into_inner().expect("flush");
    }
    if reports.iter().any(|r| r.connections.is_some()) {
        out.push(b'\n');
        let mut w = csv::Writer::from_writer(out);
        w.write_record(["run_id", "connection_mode", "connections_opened_whole_run"])
            .expect("hdr");
        for r in reports {
            let [mode, opened] = comparison_connection_cells(r);
            w.write_record([&r.run.id, &mode, &opened]).expect("row");
        }
        out = w.into_inner().expect("flush");
    }
    out
}

/// 비교 CSV의 (방식, 새 연결 수) 칸. `connections`가 없는 run은 둘 다 빈칸.
fn comparison_connection_cells(r: &ReportJson) -> [String; 2] {
    r.connections.as_ref().map_or_else(Default::default, |c| {
        [csv_text(&c.mode).into_owned(), opened_text(c)]
    })
}

/// 비교·내보내기에 찍는 집계 기준 글자. `basis` 블록이 없는 run은 전체 구간이다.
fn basis_label(r: &ReportJson) -> &'static str {
    match r.basis.as_ref().map(|b| b.selected) {
        Some(Basis::Steady) => "steady",
        _ => "whole",
    }
}

/// 응답 시간 기준 글자. `latency_basis` 블록이 없는 run(옛 run)은 `None`.
fn latency_basis_label(r: &ReportJson) -> Option<&'static str> {
    r.latency_basis.as_ref().map(|b| match b.selected {
        LatencyBasis::Header => "header",
        LatencyBasis::Body => "body",
    })
}

/// 비교 내보내기의 응답 시간 기준 글자. `latency_basis` 블록이 없는 run은 `header`로 적는다.
fn comparison_latency_basis_label(r: &ReportJson) -> &'static str {
    latency_basis_label(r).unwrap_or("header")
}

/// 단일 run CSV 끝에 빈 줄과 `latency_basis,<값>` 줄을 붙인다. 블록이 없으면 그대로 돌려준다.
/// 위쪽 표와 칸 수가 달라 새 writer로 쓴다.
fn append_latency_basis_block(mut out: Vec<u8>, r: &ReportJson) -> Vec<u8> {
    let Some(label) = latency_basis_label(r) else {
        return out;
    };
    out.push(b'\n');
    let mut w = csv::Writer::from_writer(out);
    w.write_record(["latency_basis", label]).expect("csv row");
    w.into_inner().expect("csv flush")
}

/// `connections_opened_whole_run`의 글자. 모르면 빈 글자.
fn opened_text(c: &ConnectionsReport) -> String {
    c.opened.map(|n| n.to_string()).unwrap_or_default()
}

/// 단일 run CSV 끝의 블록들: 응답 시간 기준, 그다음 연결 방식. 각 블록은 그 값이 있는 run에만
/// 빈 줄과 함께 붙는다.
fn append_tail_blocks(out: Vec<u8>, r: &ReportJson) -> Vec<u8> {
    let mut out = append_latency_basis_block(out, r);
    let Some(c) = &r.connections else {
        return out;
    };
    out.push(b'\n');
    let mut w = csv::Writer::from_writer(out);
    w.write_record(["connection_mode", &csv_text(&c.mode)])
        .expect("csv row");
    w.write_record(["connections_opened_whole_run", &opened_text(c)])
        .expect("csv row");
    w.into_inner().expect("csv flush")
}

fn basis_state_label(s: BasisState) -> &'static str {
    match s {
        BasisState::Measured => "measured",
        BasisState::Partial => "partial",
        BasisState::NotReached => "not_reached",
        BasisState::NoCommonWindow => "no_common_window",
    }
}

/// Steps 표(머리 + 스텝 행 + 모든 스텝 합계 `*` 행)를 `first_row`부터 쓴다. `Steps`·`Other basis`
/// 시트가 같은 열을 쓴다. 다음 빈 행 번호를 돌려준다.
fn write_steps_table(
    ws: &mut Worksheet,
    first_row: u32,
    steps: &[crate::report::ReportStep],
    summary: &crate::report::ReportSummary,
    sample: &SampleBlock,
) -> u32 {
    for (c, h) in ["step_id", "count", "error_count"]
        .iter()
        .chain(STAT_COLS.iter())
        .enumerate()
    {
        put_text(ws, first_row, c as u16, h);
    }
    let mut r = first_row + 1;
    for st in steps {
        put_text(ws, r, 0, &st.step_id);
        ws.write_number(r, 1, st.count as f64).expect("w");
        ws.write_number(r, 2, st.error_count as f64).expect("w");
        let missing = latency_missing(sample, st.count, st.error_count);
        write_stat_cells(ws, r, 3, st.stats.as_ref(), missing);
        r += 1;
    }
    put_text(ws, r, 0, "*");
    ws.write_number(r, 1, summary.count as f64).expect("w");
    ws.write_number(r, 2, summary.errors as f64).expect("w");
    let missing = latency_missing(sample, summary.count, summary.errors);
    write_stat_cells(ws, r, 3, summary.stats.as_ref(), missing);
    r + 1
}

/// 요약 숫자 13행(count…capped)을 `first_row`부터 쓴다. 응답 시간이 값 없음(`stats` 없음 또는 통과한
/// 요청 없음)이면 라벨만 쓴다. 다음 빈 행 번호를 돌려준다.
fn write_summary_numbers(
    ws: &mut Worksheet,
    first_row: u32,
    s: &crate::report::ReportSummary,
    sample: &SampleBlock,
) -> u32 {
    let mut r = first_row;
    for (k, v) in [
        ("count", s.count as f64),
        ("errors", s.errors as f64),
        ("rps", s.rps),
        ("duration_seconds", s.duration_seconds as f64),
    ] {
        put_text(ws, r, 0, k);
        ws.write_number(r, 1, v).expect("w");
        r += 1;
    }
    let stats = s
        .stats
        .as_ref()
        .filter(|_| !latency_missing(sample, s.count, s.errors));
    // 시간 여덟 행은 요약 표 순서(p50·p90·p95·p99·mean·min·max·stdev) — `stat_us` 순서와 다르다.
    for (k, pick) in [
        (
            "p50_ms",
            (|x: &LatencyStats| x.p50_us) as fn(&LatencyStats) -> u64,
        ),
        ("p90_ms", |x| x.p90_us),
        ("p95_ms", |x| x.p95_us),
        ("p99_ms", |x| x.p99_us),
        ("mean_ms", |x| x.mean_us),
        ("min_ms", |x| x.min_us),
        ("max_ms", |x| x.max_us),
        ("stdev_ms", |x| x.stdev_us),
    ] {
        put_text(ws, r, 0, k);
        if let Some(x) = stats {
            ws.write_number(r, 1, pick(x) as f64 / 1000.0).expect("w");
        }
        r += 1;
    }
    put_text(ws, r, 0, "capped");
    if let Some(x) = stats {
        ws.write_boolean(r, 1, x.capped).expect("w");
    }
    r + 1
}

/// 「Step stats」 시트의 앞 두 칸(스텝 id·지표). 스텝 id는 사용자 글자라 Excel 칸 한도로 자른다.
fn write_step_stat_labels(ws: &mut Worksheet, row: u32, sid: &str, metric: &str) {
    put_text(ws, row, 0, sid);
    put_text(ws, row, 1, metric);
}

/// 비교 CSV 값 칸: 시간 지표는 µs 정수에서 ms 소수 3자리, 그 밖은 지금 글자.
fn val_text(m: MetricVal) -> String {
    m.us.map(ms3).unwrap_or_else(|| m.v.to_string())
}

/// 비교 CSV `delta_pct` 칸: 잘림이면 `capped`, 변화율이 있으면 `{:.6}`, 없으면 빈 칸.
fn delta_csv(base: Option<MetricVal>, val: Option<MetricVal>, metric: &str) -> String {
    match (base, val) {
        (Some(b), Some(v)) => {
            let d = delta_of(metric, b, v);
            if d.capped {
                "capped".to_string()
            } else {
                d.pct.map(|p| format!("{p:.6}")).unwrap_or_default()
            }
        }
        _ => String::new(),
    }
}

/// 모든 run의 스텝 id 합집합(정렬·중복 제거).
fn sorted_step_ids(reports: &[ReportJson]) -> Vec<String> {
    let mut ids: Vec<String> = reports
        .iter()
        .flat_map(|r| r.steps.iter().map(|s| s.step_id.clone()))
        .collect();
    ids.sort();
    ids.dedup();
    ids
}

/// Comparison CSV = summary matrix. Columns: metric, each run's value, each
/// non-baseline run's delta_pct. Rows in SUMMARY_METRICS order.
pub fn comparison_to_csv(reports: &[ReportJson], baseline_idx: usize) -> Vec<u8> {
    let mut w = csv::Writer::from_writer(Vec::new());
    let mut header = vec!["metric".to_string()];
    for (i, r) in reports.iter().enumerate() {
        header.push(if i == baseline_idx {
            format!("{} (base)", r.run.id)
        } else {
            r.run.id.clone()
        });
    }
    for (i, r) in reports.iter().enumerate() {
        if i != baseline_idx {
            header.push(format!("delta_pct {}", r.run.id));
        }
    }
    w.write_record(&header).expect("hdr");

    for metric in SUMMARY_METRICS {
        let base = summary_value(&reports[baseline_idx], metric);
        let mut rec = vec![metric.to_string()];
        for r in reports {
            rec.push(summary_value(r, metric).map(val_text).unwrap_or_default());
        }
        for (i, r) in reports.iter().enumerate() {
            if i != baseline_idx {
                rec.push(delta_csv(base, summary_value(r, metric), metric));
            }
        }
        w.write_record(&rec).expect("row");
    }
    // 스텝 통계 행: 스텝 id 정렬 × STEP_METRICS. 스텝이 없는 run·값 없음은 빈 칸.
    for sid in sorted_step_ids(reports) {
        for metric in STEP_METRICS {
            let base = step_value(&reports[baseline_idx], &sid, metric);
            let mut rec = vec![format!("step:{sid}:{metric}")];
            for r in reports {
                rec.push(
                    step_value(r, &sid, metric)
                        .map(val_text)
                        .unwrap_or_default(),
                );
            }
            for (i, r) in reports.iter().enumerate() {
                if i != baseline_idx {
                    rec.push(delta_csv(base, step_value(r, &sid, metric), metric));
                }
            }
            w.write_record(&rec).expect("step row");
        }
    }
    if reports.iter().any(|r| r.setup.is_some()) {
        for metric in ["setup_ok", "setup_failed"] {
            let vals: Vec<Option<f64>> = reports
                .iter()
                .map(|r| {
                    r.setup.as_ref().map(|s| {
                        if metric == "setup_ok" {
                            s.ok as f64
                        } else {
                            s.failed as f64
                        }
                    })
                })
                .collect();
            let mut rec = vec![metric.to_string()];
            rec.extend(
                vals.iter()
                    .map(|v| v.map(|x| x.to_string()).unwrap_or_default()),
            );
            for (i, v) in vals.iter().enumerate() {
                if i == baseline_idx {
                    continue;
                }
                let pct = match (vals[baseline_idx], *v) {
                    (Some(b), Some(x)) => delta(metric, b, x).pct,
                    _ => None,
                };
                rec.push(pct.map(|p| format!("{p:.6}")).unwrap_or_default());
            }
            w.write_record(&rec).expect("setup row");
        }
    }
    if reports.iter().any(|r| r.basis.is_some()) {
        let mut rec = vec!["basis".to_string()];
        rec.extend(reports.iter().map(|r| basis_label(r).to_string()));
        rec.extend((1..reports.len()).map(|_| String::new()));
        w.write_record(&rec).expect("basis row");
    }
    if reports.iter().any(|r| r.latency_basis.is_some()) {
        let mut rec = vec!["latency_basis".to_string()];
        rec.extend(
            reports
                .iter()
                .map(|r| comparison_latency_basis_label(r).to_string()),
        );
        rec.extend((1..reports.len()).map(|_| String::new()));
        w.write_record(&rec).expect("latency_basis row");
    }
    if reports.iter().any(|r| r.connections.is_some()) {
        let cells: Vec<[String; 2]> = reports.iter().map(comparison_connection_cells).collect();
        for (i, name) in ["connection_mode", "connections_opened_whole_run"]
            .into_iter()
            .enumerate()
        {
            let mut rec = vec![name.to_string()];
            rec.extend(cells.iter().map(|c| c[i].clone()));
            rec.extend((1..reports.len()).map(|_| String::new()));
            w.write_record(&rec).expect("connection row");
        }
    }
    w.into_inner().expect("flush")
}

/// 비교의 준비 스텝 id 순서: 기준 run의 순서, 그 뒤 다른 run에만 있는 id(첫 등장 순).
fn setup_step_order(reports: &[ReportJson], baseline_idx: usize) -> Vec<String> {
    let mut order: Vec<String> = Vec::new();
    let baseline = std::iter::once(&reports[baseline_idx]);
    let others = reports
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != baseline_idx)
        .map(|(_, r)| r);
    for r in baseline.chain(others) {
        if let Some(s) = &r.setup {
            for st in &s.steps {
                if !order.contains(&st.step_id) {
                    order.push(st.step_id.clone());
                }
            }
        }
    }
    order
}

/// 비교 XLSX의 Δ 셀 하나: 폴라리티별 색 서식.
fn write_delta_cell(
    ws: &mut Worksheet,
    row: u32,
    col: u16,
    d: &Delta,
    value: f64,
    fmt_bad: &Format,
    fmt_good: &Format,
) {
    let text = delta_cell_text(d, value);
    match d.polarity {
        Polarity::Bad => ws.write_string_with_format(row, col, &text, fmt_bad),
        Polarity::Good => ws.write_string_with_format(row, col, &text, fmt_good),
        Polarity::Neutral => ws.write_string(row, col, &text),
    }
    .expect("w");
}

/// 준비 스텝 `id → name`. 시나리오를 못 읽으면 빈 맵.
fn setup_step_names(scenario_yaml: &str) -> std::collections::HashMap<String, String> {
    match handicap_engine::Scenario::from_yaml(scenario_yaml) {
        Ok(sc) => sc
            .setup_steps()
            .iter()
            .map(|s| (s.id().to_string(), s.name().to_string()))
            .collect(),
        Err(_) => std::collections::HashMap::new(),
    }
}

/// `"0: 1, 200: 47, 503: 2"` — 맵 순서대로.
fn status_counts_text(m: &std::collections::BTreeMap<String, u64>) -> String {
    m.iter()
        .map(|(k, v)| format!("{k}: {v}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// 준비 스텝들의 `failure_kinds` 합.
fn merged_failure_kinds(s: &SetupReport) -> std::collections::BTreeMap<String, u64> {
    let mut out = std::collections::BTreeMap::new();
    for st in &s.steps {
        for (k, v) in &st.failure_kinds {
            *out.entry(k.clone()).or_insert(0) += v;
        }
    }
    out
}

/// Excel 셀 한 칸은 32,767자까지다(그 위는 rust_xlsxwriter가 거절).
fn xlsx_text(s: &str) -> &str {
    match s.char_indices().nth(32_767) {
        Some((i, _)) => &s[..i],
        None => s,
    }
}

/// 글자 칸 쓰기 도우미: Excel 칸 한도로 자른 뒤 기록한다.
fn put_text(ws: &mut Worksheet, row: u32, col: u16, s: &str) {
    ws.write_string(row, col, xlsx_text(s)).expect("w");
}

/// 스텝 id 뒤에 지표 꼬리표를 붙인 칸 글자. 꼬리표는 남기고 id만 잘라 한 칸 한도(32,767자)에 맞춘다.
fn setup_label(sid: &str, suffix: &str) -> String {
    let keep = 32_767usize.saturating_sub(suffix.chars().count());
    let mut out: String = sid.chars().take(keep).collect();
    out.push_str(suffix);
    out
}

/// `Setup` 시트: 요약 3행 → 빈 행 → 스텝 표 → (실패 종류가 있으면) 빈 행 → 실패 종류 표.
fn write_setup_sheet(
    wb: &mut Workbook,
    s: &SetupReport,
    names: &std::collections::HashMap<String, String>,
) {
    let ws = wb.add_worksheet();
    ws.set_name("Setup").expect("sheet name");
    for (i, (k, v)) in [
        ("setup_ok", s.ok),
        ("setup_failed", s.failed),
        ("setup_interrupted", s.interrupted),
    ]
    .iter()
    .enumerate()
    {
        put_text(ws, i as u32, 0, k);
        ws.write_number(i as u32, 1, *v as f64).expect("w");
    }
    for (c, h) in [
        "step_id",
        "name",
        "count",
        "error_count",
        "p50_ms",
        "p95_ms",
        "max_ms",
        "status_counts",
        "capped",
    ]
    .iter()
    .enumerate()
    {
        put_text(ws, 4, c as u16, h);
    }
    let mut r = 5u32;
    for st in &s.steps {
        put_text(ws, r, 0, &st.step_id);
        if let Some(name) = names.get(&st.step_id) {
            put_text(ws, r, 1, name);
        }
        ws.write_number(r, 2, st.count as f64).expect("w");
        ws.write_number(r, 3, st.errors as f64).expect("w");
        let (p50, c50) = cap_ms(st.p50_ms);
        let (p95, c95) = cap_ms(st.p95_ms);
        let (max, cmax) = cap_ms(st.max_ms);
        ws.write_number(r, 4, p50 as f64).expect("w");
        ws.write_number(r, 5, p95 as f64).expect("w");
        ws.write_number(r, 6, max as f64).expect("w");
        put_text(ws, r, 7, &status_counts_text(&st.status_counts));
        ws.write_boolean(r, 8, c50 || c95 || cmax).expect("w");
        r += 1;
    }
    let kinds = merged_failure_kinds(s);
    if !kinds.is_empty() {
        r += 1;
        put_text(ws, r, 0, "failure_kind");
        put_text(ws, r, 1, "count");
        for (k, v) in &kinds {
            r += 1;
            put_text(ws, r, 0, k);
            ws.write_number(r, 1, *v as f64).expect("w");
        }
    }
}

/// 실패 종류를 기록하지 못한 스텝(옛 부하기·옛 run)의 줄 낱말.
const NOT_RECORDED: &str = "not_recorded";

/// 한 스텝의 실패 종류 — 건수 많은 것부터, 같으면 낱말 오름차순. CSV·XLSX가 같이 쓴다.
fn sorted_failure_kinds(m: &std::collections::BTreeMap<String, u64>) -> Vec<(&str, u64)> {
    let mut v: Vec<(&str, u64)> = m.iter().map(|(k, n)| (k.as_str(), *n)).collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    v
}

/// 실패 종류 묶음·시트의 줄 `(step_id, 낱말, 건수)` — 스텝 순서대로. 건수 None = 기록 없음
/// (`not_recorded`, 키가 없고 오류가 있는 스텝). 키를 가진 스텝이 하나도 없으면(옛 run) None.
fn failure_kind_rows(report: &ReportJson) -> Option<Vec<(&str, &str, Option<u64>)>> {
    if !report.steps.iter().any(|s| s.failure_kinds.is_some()) {
        return None;
    }
    let mut rows = Vec::new();
    for s in &report.steps {
        match &s.failure_kinds {
            Some(m) => rows.extend(
                sorted_failure_kinds(m)
                    .into_iter()
                    .map(|(k, n)| (s.step_id.as_str(), k, Some(n))),
            ),
            None if s.error_count > 0 => rows.push((s.step_id.as_str(), NOT_RECORDED, None)),
            None => {}
        }
    }
    Some(rows)
}

/// 본 스텝(http, loop·if·parallel 안 포함) `id → name`. 시나리오를 못 읽으면 빈 맵.
fn main_step_names(scenario_yaml: &str) -> std::collections::HashMap<String, String> {
    match handicap_engine::Scenario::from_yaml(scenario_yaml) {
        Ok(sc) => {
            let mut all = Vec::new();
            crate::monitor::check::collect_http_steps(&sc.steps, &mut all);
            all.iter().map(|h| (h.id.clone(), h.name.clone())).collect()
        }
        Err(_) => std::collections::HashMap::new(),
    }
}

/// XLSX 시트 한 장의 최대 줄 수(Excel 규격). 넘겨 쓰면 `write_*`가 오류를 내고 `expect`가 패닉한다.
const XLSX_MAX_ROWS: usize = 1_048_576;

/// 자료 `total`줄을 머리 줄 포함 `max_rows`줄 시트에 담는 계획: `(쓸 자료 줄 수, 잘린 줄 수)`.
/// 넘치면 자료 `max_rows - 2`줄 + 마지막 줄에 표지 한 줄.
fn failure_kinds_plan(total: usize, max_rows: usize) -> (usize, Option<usize>) {
    if total < max_rows {
        (total, None)
    } else {
        let keep = max_rows.saturating_sub(2);
        (keep, Some(total - keep))
    }
}

fn failure_kinds_truncated_text(dropped: usize) -> String {
    format!("… (잘림: 나머지 {dropped}줄)")
}

/// `FailureKinds` 시트: 머리 줄 → 스텝 순서대로 종류마다 한 줄.
fn write_failure_kinds_sheet(
    wb: &mut Workbook,
    rows: &[(&str, &str, Option<u64>)],
    names: &std::collections::HashMap<String, String>,
) {
    write_failure_kinds_sheet_limited(wb, rows, names, XLSX_MAX_ROWS);
}

fn write_failure_kinds_sheet_limited(
    wb: &mut Workbook,
    rows: &[(&str, &str, Option<u64>)],
    names: &std::collections::HashMap<String, String>,
    max_rows: usize,
) {
    let ws = wb.add_worksheet();
    ws.set_name("FailureKinds").expect("sheet name");
    for (c, h) in ["step_id", "name", "failure_kind", "label", "count"]
        .iter()
        .enumerate()
    {
        put_text(ws, 0, c as u16, h);
    }
    let (keep, dropped) = failure_kinds_plan(rows.len(), max_rows);
    for (i, (sid, kind, n)) in rows.iter().take(keep).enumerate() {
        let r = (i + 1) as u32;
        put_text(ws, r, 0, sid);
        if let Some(name) = names.get(*sid) {
            put_text(ws, r, 1, name);
        }
        put_text(ws, r, 2, kind);
        match n {
            Some(n) => {
                put_text(ws, r, 3, &crate::setup_run::failure_word(kind));
                ws.write_number(r, 4, *n as f64).expect("w");
            }
            None => put_text(ws, r, 3, "기록 없음"),
        }
    }
    if let Some(d) = dropped {
        put_text(ws, (keep + 1) as u32, 0, &failure_kinds_truncated_text(d));
    }
}

/// Single-run CSV = the per-step headline table (fixed columns) + 모든 스텝 합계 `*` 줄.
pub fn report_to_csv(report: &ReportJson) -> Vec<u8> {
    let mut w = csv::Writer::from_writer(Vec::new());
    let head: Vec<&str> = ["step_id", "count", "error_count"]
        .into_iter()
        .chain(STAT_COLS)
        .collect();
    w.write_record(&head).expect("csv header");
    for s in &report.steps {
        let missing = latency_missing(&report.sample, s.count, s.error_count);
        let mut rec = vec![
            csv_text(&s.step_id).into_owned(),
            s.count.to_string(),
            s.error_count.to_string(),
        ];
        rec.extend(stat_csv_cells(s.stats.as_ref(), missing));
        w.write_record(&rec).expect("csv row");
    }
    let sm = &report.summary;
    let missing = latency_missing(&report.sample, sm.count, sm.errors);
    let mut rec = vec!["*".to_string(), sm.count.to_string(), sm.errors.to_string()];
    rec.extend(stat_csv_cells(sm.stats.as_ref(), missing));
    w.write_record(&rec).expect("csv row");
    let mut out = w.into_inner().expect("csv flush");
    if let Some(rows) = failure_kind_rows(report) {
        out.push(b'\n');
        let mut w = csv::Writer::from_writer(out);
        w.write_record(["step_id", "failure_kind", "count"])
            .expect("csv header");
        for (sid, kind, n) in rows {
            w.write_record([
                csv_text(sid).into_owned(),
                csv_text(kind).into_owned(),
                n.map(|n| n.to_string()).unwrap_or_default(),
            ])
            .expect("csv row");
        }
        out = w.into_inner().expect("csv flush");
    }
    out = failure_codes::write_csv_block(out, report);
    let Some(s) = &report.setup else {
        return append_tail_blocks(out, report);
    };
    out.push(b'\n');
    let mut w = csv::Writer::from_writer(out);
    w.write_record(["setup_ok", "setup_failed", "setup_interrupted"])
        .expect("csv header");
    w.write_record([
        s.ok.to_string(),
        s.failed.to_string(),
        s.interrupted.to_string(),
    ])
    .expect("csv row");
    let out = w.into_inner().expect("csv flush");
    let mut w = csv::Writer::from_writer(out);
    w.write_record([
        "setup_step_id",
        "count",
        "error_count",
        "p50_ms",
        "p95_ms",
        "max_ms",
        "capped",
    ])
    .expect("csv header");
    for st in &s.steps {
        let (p50, c50) = cap_ms(st.p50_ms);
        let (p95, c95) = cap_ms(st.p95_ms);
        let (max, cmax) = cap_ms(st.max_ms);
        w.write_record([
            csv_text(&st.step_id).into_owned(),
            st.count.to_string(),
            st.errors.to_string(),
            p50.to_string(),
            p95.to_string(),
            max.to_string(),
            (c50 || c95 || cmax).to_string(),
        ])
        .expect("csv row");
    }
    append_tail_blocks(w.into_inner().expect("csv flush"), report)
}

/// Multi-run comparison XLSX: Summary + Steps + Runs sheets.
pub fn comparison_to_xlsx(reports: &[ReportJson], baseline_idx: usize) -> Vec<u8> {
    let mut wb = Workbook::new();
    // Δ 셀 polarity 색(Excel 옅은 fill). set_background_color만으로 solid(0.79.4 기본).
    // 1회 생성·재사용(루프마다 재생성 금지). neutral은 plain write_string(fill 없음).
    let fmt_bad = Format::new()
        .set_background_color(Color::RGB(0xFFC7CE))
        .set_font_color(Color::RGB(0x9C0006));
    let fmt_good = Format::new()
        .set_background_color(Color::RGB(0xC6EFCE))
        .set_font_color(Color::RGB(0x006100));

    // Summary: row0 = header(metric + run ids + delta cols), rows = metrics.
    let ws = wb.add_worksheet();
    ws.set_name("Summary").expect("name");
    put_text(ws, 0, 0, "metric");
    let mut col = 1u16;
    for (i, r) in reports.iter().enumerate() {
        let h = if i == baseline_idx {
            format!("{} (base)", r.run.id)
        } else {
            r.run.id.clone()
        };
        put_text(ws, 0, col, &h);
        col += 1;
    }
    let delta_start = col;
    for (i, r) in reports.iter().enumerate() {
        if i != baseline_idx {
            put_text(ws, 0, col, &format!("\u{0394}% {}", r.run.id));
            col += 1;
        }
    }
    for (ri, metric) in SUMMARY_METRICS.iter().enumerate() {
        let row = (ri + 1) as u32;
        put_text(ws, row, 0, metric);
        let base = summary_value(&reports[baseline_idx], metric);
        for (i, r) in reports.iter().enumerate() {
            if let Some(m) = summary_value(r, metric) {
                ws.write_number(row, (1 + i) as u16, m.v).expect("w");
            }
        }
        let mut dcol = delta_start;
        for (i, r) in reports.iter().enumerate() {
            if i != baseline_idx {
                if let (Some(b), Some(val)) = (base, summary_value(r, metric)) {
                    let d = delta_of(metric, b, val);
                    write_delta_cell(ws, row, dcol, &d, val.v, &fmt_bad, &fmt_good);
                }
                dcol += 1;
            }
        }
    }

    // Steps: union of step_ids (sorted), columns = run p95, then per-step p95 Δ.
    // Δ presence는 compareReports.ts step 행(62-75) 미러: baseline·candidate 둘 다
    // 그 스텝을 가질 때만 Δ 셀 기록(하나라도 없으면 블랭크). absent-baseline은
    // 화면이 블랭크라 export도 블랭크 — unwrap_or(0.0)로 "신규"를 내면 parity 깨짐.
    let ws = wb.add_worksheet();
    ws.set_name("Steps").expect("name");
    put_text(ws, 0, 0, "step_id");
    for (i, r) in reports.iter().enumerate() {
        put_text(ws, 0, (1 + i) as u16, &r.run.id);
    }
    let steps_delta_start = (1 + reports.len()) as u16;
    {
        let mut col = steps_delta_start;
        for (i, r) in reports.iter().enumerate() {
            if i != baseline_idx {
                put_text(ws, 0, col, &format!("\u{0394}% {}", r.run.id));
                col += 1;
            }
        }
    }
    let step_ids = sorted_step_ids(reports);
    for (ri, sid) in step_ids.iter().enumerate() {
        let row = (ri + 1) as u32;
        put_text(ws, row, 0, sid);
        // baseline p95 (그 스텝이 있을 때만 Some — absent면 None, unwrap_or 금지).
        // 값 없음(통과한 요청 없음)인 스텝도 None.
        let step_p95 = |r: &ReportJson| step_value(r, sid, "p95_ms");
        let base = step_p95(&reports[baseline_idx]);
        for (i, r) in reports.iter().enumerate() {
            if let Some(m) = step_p95(r) {
                ws.write_number(row, (1 + i) as u16, m.v).expect("w");
            }
        }
        // Δ 셀: 비-baseline run마다 dcol 무조건 전진, 기록은 base·val 둘 다 Some일 때만.
        let mut dcol = steps_delta_start;
        for (i, r) in reports.iter().enumerate() {
            if i != baseline_idx {
                let val = step_p95(r);
                if let (Some(b), Some(v)) = (base, val) {
                    let d = delta_of("p95_ms", b, v);
                    write_delta_cell(ws, row, dcol, &d, v.v, &fmt_bad, &fmt_good);
                }
                dcol += 1;
            }
        }
    }

    // Step stats: 스텝 id 정렬 × STEP_METRICS, 열 = run별 값 + 비-기준 run별 Δ.
    // 값 없음·그 스텝이 없는 run은 빈 칸. Δ 열 카운터는 비-기준 run마다 무조건 전진한다.
    let ws = wb.add_worksheet();
    ws.set_name("Step stats").expect("name");
    put_text(ws, 0, 0, "step_id");
    put_text(ws, 0, 1, "metric");
    for (i, r) in reports.iter().enumerate() {
        let h = if i == baseline_idx {
            format!("{} (base)", r.run.id)
        } else {
            r.run.id.clone()
        };
        put_text(ws, 0, (2 + i) as u16, &h);
    }
    let stat_delta_start = (2 + reports.len()) as u16;
    {
        let mut col = stat_delta_start;
        for (i, r) in reports.iter().enumerate() {
            if i != baseline_idx {
                put_text(ws, 0, col, &format!("\u{0394}% {}", r.run.id));
                col += 1;
            }
        }
    }
    let mut row = 1u32;
    for sid in &step_ids {
        for metric in STEP_METRICS {
            write_step_stat_labels(ws, row, sid, metric);
            let base = step_value(&reports[baseline_idx], sid, metric);
            for (i, r) in reports.iter().enumerate() {
                if let Some(m) = step_value(r, sid, metric) {
                    ws.write_number(row, (2 + i) as u16, m.v).expect("w");
                }
            }
            let mut dcol = stat_delta_start;
            for (i, r) in reports.iter().enumerate() {
                if i != baseline_idx {
                    if let (Some(b), Some(v)) = (base, step_value(r, sid, metric)) {
                        let d = delta_of(metric, b, v);
                        write_delta_cell(ws, row, dcol, &d, v.v, &fmt_bad, &fmt_good);
                    }
                    dcol += 1;
                }
            }
            row += 1;
        }
    }

    if reports.iter().any(|r| r.setup.is_some()) {
        let ws = wb.add_worksheet();
        ws.set_name("Setup").expect("name");
        put_text(ws, 0, 0, "metric");
        for (i, r) in reports.iter().enumerate() {
            let h = if i == baseline_idx {
                format!("{} (base)", r.run.id)
            } else {
                r.run.id.clone()
            };
            put_text(ws, 0, (1 + i) as u16, &h);
        }
        let setup_delta_start = (1 + reports.len()) as u16;
        {
            let mut col = setup_delta_start;
            for (i, r) in reports.iter().enumerate() {
                if i != baseline_idx {
                    put_text(ws, 0, col, &format!("\u{0394}% {}", r.run.id));
                    col += 1;
                }
            }
        }
        // (행 이름, delta에 넘기는 metric, run별 (값, 60초 칸에 걸렸는가) — 그 run에 없으면 None)
        type SetupRow<'a> = (String, &'a str, Vec<Option<(f64, bool)>>);
        let mut rows: Vec<SetupRow> = vec![
            (
                "setup_ok".to_string(),
                "setup_ok",
                reports
                    .iter()
                    .map(|r| r.setup.as_ref().map(|s| (s.ok as f64, false)))
                    .collect(),
            ),
            (
                "setup_failed".to_string(),
                "setup_failed",
                reports
                    .iter()
                    .map(|r| r.setup.as_ref().map(|s| (s.failed as f64, false)))
                    .collect(),
            ),
        ];
        for sid in setup_step_order(reports, baseline_idx) {
            let find = |r: &ReportJson| {
                r.setup
                    .as_ref()
                    .and_then(|s| s.steps.iter().find(|st| st.step_id == sid))
                    .map(|st| (cap_ms(st.p95_ms), st.errors as f64))
            };
            rows.push((
                setup_label(&sid, " p95_ms"),
                "p95_ms",
                reports
                    .iter()
                    .map(|r| find(r).map(|v| (v.0.0 as f64, v.0.1)))
                    .collect(),
            ));
            rows.push((
                setup_label(&sid, " error_count"),
                "setup_errors",
                reports
                    .iter()
                    .map(|r| find(r).map(|v| (v.1, false)))
                    .collect(),
            ));
        }
        for (ri, (label, metric, vals)) in rows.iter().enumerate() {
            let row = (ri + 1) as u32;
            put_text(ws, row, 0, label);
            for (i, v) in vals.iter().enumerate() {
                if let Some(x) = v {
                    ws.write_number(row, (1 + i) as u16, x.0).expect("w");
                }
            }
            let mut dcol = setup_delta_start;
            for (i, v) in vals.iter().enumerate() {
                if i != baseline_idx {
                    if let (Some(b), Some(x)) = (vals[baseline_idx], *v) {
                        let mv = |(v, cut): (f64, bool)| MetricVal { v, us: None, cut };
                        let d = delta_of(metric, mv(b), mv(x));
                        write_delta_cell(ws, row, dcol, &d, x.0, &fmt_bad, &fmt_good);
                    }
                    dcol += 1;
                }
            }
        }
    }

    // Runs meta: id, label, status, started_at, ended_at, count.
    let ws = wb.add_worksheet();
    ws.set_name("Runs").expect("name");
    for (c, h) in [
        "run_id",
        "label",
        "status",
        "started_at",
        "ended_at",
        "count",
    ]
    .iter()
    .enumerate()
    {
        put_text(ws, 0, c as u16, h);
    }
    let mark_basis = reports.iter().any(|r| r.basis.is_some());
    if mark_basis {
        put_text(ws, 0, 6, "basis");
    }
    let sample_col: u16 = if mark_basis { 7 } else { 6 };
    put_text(ws, 0, sample_col, "latency_sample");
    let mark_latency_basis = reports.iter().any(|r| r.latency_basis.is_some());
    if mark_latency_basis {
        put_text(ws, 0, sample_col + 1, "latency_basis");
    }
    let mark_connections = reports.iter().any(|r| r.connections.is_some());
    let connection_col = sample_col + 1 + u16::from(mark_latency_basis);
    if mark_connections {
        put_text(ws, 0, connection_col, "connection_mode");
        put_text(ws, 0, connection_col + 1, "connections_opened_whole_run");
    }
    for (i, r) in reports.iter().enumerate() {
        let row = (i + 1) as u32;
        if mark_latency_basis {
            put_text(ws, row, sample_col + 1, comparison_latency_basis_label(r));
        }
        if let Some(c) = &r.connections {
            put_text(ws, row, connection_col, &c.mode);
            if let Some(n) = c.opened {
                ws.write_number(row, connection_col + 1, n as f64)
                    .expect("w");
            }
        }
        if mark_basis {
            put_text(ws, row, 6, basis_label(r));
        }
        put_text(ws, row, sample_col, sample_label(r.sample.default));
        put_text(ws, row, 0, &r.run.id);
        put_text(ws, row, 1, r.run.label.as_deref().unwrap_or(""));
        put_text(ws, row, 2, &r.run.status);
        ws.write_number(row, 3, r.run.started_at.unwrap_or(0) as f64)
            .expect("w");
        ws.write_number(row, 4, r.run.ended_at.unwrap_or(0) as f64)
            .expect("w");
        ws.write_number(row, 5, r.summary.count as f64).expect("w");
    }

    // Insights: long-format, run_id prepend (어느 run이라도 인사이트 있을 때만).
    if reports.iter().any(|r| !r.insights.is_empty()) {
        let ws = wb.add_worksheet();
        ws.set_name("Insights").expect("name");
        put_text(ws, 0, 0, "run_id");
        for (c, h) in INSIGHT_COLUMNS.iter().enumerate() {
            put_text(ws, 0, (1 + c) as u16, h);
        }
        let mut row = 1u32;
        for r in reports {
            for ins in &r.insights {
                put_text(ws, row, 0, &r.run.id);
                write_insight_xlsx_row(ws, row, 1, ins);
                row += 1;
            }
        }
    }

    wb.save_to_buffer().expect("xlsx")
}

/// Single-run XLSX: Summary + Steps + Windows + Status (+ Branches if any).
pub fn report_to_xlsx(report: &ReportJson, other: Option<&ReportJson>) -> Vec<u8> {
    let mut wb = Workbook::new();

    // --- Summary sheet ---
    let ws = wb.add_worksheet();
    ws.set_name("Summary").expect("sheet name");
    let validity_row = write_summary_numbers(ws, 0, &report.summary, &report.sample);
    // H2: validity is not f64 — separate string writes (숫자 행 바로 다음 두 행).
    let validity_kinds = report
        .validity
        .reasons
        .iter()
        .map(|r| r.kind.as_str())
        .collect::<Vec<_>>()
        .join(",");
    put_text(ws, validity_row, 0, "validity_level");
    put_text(ws, validity_row, 1, &report.validity.level);
    put_text(ws, validity_row + 1, 0, "validity_reason_kinds");
    put_text(ws, validity_row + 1, 1, &validity_kinds);
    let mut next_row = validity_row + 2;
    if let Some(b) = &report.basis {
        let default = match b.default {
            Basis::Steady => "steady",
            Basis::Whole => "whole",
        };
        let texts = [
            ("basis", basis_label(report)),
            ("basis_default", default),
            ("basis_state", basis_state_label(b.state)),
        ];
        let mut nums = vec![
            ("basis_ramp_seconds", f64::from(b.config.ramp_seconds)),
            ("basis_discard_seconds", f64::from(b.config.discard_seconds)),
        ];
        if let Some(w) = &b.window {
            nums.push(("basis_window_start_ms", w.start_ms as f64));
            nums.push(("basis_window_end_ms", w.end_ms as f64));
            nums.push(("basis_measured_seconds", w.measured_seconds as f64));
        }
        for (k, v) in texts {
            put_text(ws, next_row, 0, k);
            put_text(ws, next_row, 1, v);
            next_row += 1;
        }
        for (k, v) in nums {
            put_text(ws, next_row, 0, k);
            ws.write_number(next_row, 1, v).expect("w");
            next_row += 1;
        }
    }
    put_text(ws, next_row, 0, "latency_sample");
    put_text(ws, next_row, 1, sample_label(report.sample.default));
    next_row += 1;
    if let Some(label) = latency_basis_label(report) {
        put_text(ws, next_row, 0, "latency_basis");
        put_text(ws, next_row, 1, label);
        next_row += 1;
    }
    if let Some(c) = &report.connections {
        put_text(ws, next_row, 0, "connection_mode");
        put_text(ws, next_row, 1, &c.mode);
        put_text(ws, next_row + 1, 0, "connections_opened_whole_run");
        if let Some(n) = c.opened {
            ws.write_number(next_row + 1, 1, n as f64).expect("w");
        }
    }

    // --- Steps sheet ---
    let ws = wb.add_worksheet();
    ws.set_name("Steps").expect("sheet name");
    write_steps_table(ws, 0, &report.steps, &report.summary, &report.sample);

    // 시나리오 YAML은 이름을 쓰는 두 시트 중 하나라도 쓸 때만, 한 번만 읽는다.
    let kind_rows = failure_kind_rows(report);
    if kind_rows.is_some() || failure_codes::has_fields(report) {
        let step_names = main_step_names(&report.scenario_yaml);
        if let Some(rows) = &kind_rows {
            write_failure_kinds_sheet(&mut wb, rows, &step_names);
        }
        failure_codes::write_sheet(&mut wb, report, &step_names);
    }

    if let Some(s) = &report.setup {
        write_setup_sheet(&mut wb, s, &setup_step_names(&report.scenario_yaml));
    }

    // --- Windows sheet ---
    let ws = wb.add_worksheet();
    ws.set_name("Windows").expect("sheet name");
    for (c, h) in [
        "ts_second",
        "step_id",
        "count",
        "error_count",
        "p50_ms",
        "p95_ms",
        "p99_ms",
        "mean_ms",
        "capped",
    ]
    .iter()
    .enumerate()
    {
        put_text(ws, 0, c as u16, h);
    }
    for (i, win) in report.windows.iter().enumerate() {
        let r = (i + 1) as u32;
        ws.write_number(r, 0, win.ts_second as f64).expect("w");
        put_text(ws, r, 1, &win.step_id);
        ws.write_number(r, 2, win.count as f64).expect("w");
        ws.write_number(r, 3, win.error_count as f64).expect("w");
        if !latency_missing(&report.sample, win.count, win.error_count) {
            let (p50, c50) = cap_ms(win.p50_ms);
            let (p95, c95) = cap_ms(win.p95_ms);
            let (p99, c99) = cap_ms(win.p99_ms);
            ws.write_number(r, 4, p50 as f64).expect("w");
            ws.write_number(r, 5, p95 as f64).expect("w");
            ws.write_number(r, 6, p99 as f64).expect("w");
            if let Some(us) = win.mean_us {
                ws.write_number(r, 7, us as f64 / 1000.0).expect("w");
            }
            ws.write_boolean(r, 8, win.capped || c50 || c95 || c99)
                .expect("w");
        }
    }

    // --- Status sheet ---
    let ws = wb.add_worksheet();
    ws.set_name("Status").expect("sheet name");
    put_text(ws, 0, 0, "status");
    put_text(ws, 0, 1, "count");
    for (i, (k, v)) in report.status_distribution.iter().enumerate() {
        let r = (i + 1) as u32;
        put_text(ws, r, 0, k);
        ws.write_number(r, 1, *v as f64).expect("w");
    }

    // --- Branches sheet (only if present) ---
    if !report.if_breakdown.is_empty() {
        let ws = wb.add_worksheet();
        ws.set_name("Branches").expect("sheet name");
        for (c, h) in ["step_id", "branch", "count"].iter().enumerate() {
            put_text(ws, 0, c as u16, h);
        }
        let mut r = 1u32;
        for ib in &report.if_breakdown {
            for b in &ib.branches {
                put_text(ws, r, 0, &ib.step_id);
                put_text(ws, r, 1, &b.branch);
                ws.write_number(r, 2, b.count as f64).expect("w");
                r += 1;
            }
        }
    }

    // --- Insights sheet (only if present) ---
    if !report.insights.is_empty() {
        let ws = wb.add_worksheet();
        ws.set_name("Insights").expect("sheet name");
        for (c, h) in INSIGHT_COLUMNS.iter().enumerate() {
            put_text(ws, 0, c as u16, h);
        }
        for (i, ins) in report.insights.iter().enumerate() {
            write_insight_xlsx_row(ws, (i + 1) as u32, 0, ins);
        }
    }

    if let Some(st) = &report.stair {
        write_stairs_sheet(&mut wb, st, report.connections.is_some());
    }

    if let Some(mix) = &report.request_mix {
        write_request_mix_sheets(&mut wb, report, mix);
    }

    if let Some(o) = other {
        let ws = wb.add_worksheet();
        ws.set_name("Other basis").expect("sheet name");
        put_text(ws, 0, 0, "basis");
        put_text(ws, 0, 1, basis_label(o));
        let next = write_summary_numbers(ws, 1, &o.summary, &o.sample);
        write_steps_table(ws, next + 1, &o.steps, &o.summary, &o.sample);
    }

    wb.save_to_buffer().expect("xlsx buffer")
}

/// JS `Number.prototype.toFixed(d)`와 같은 결과(정확히 반 남으면 올림). Rust `{:.d$}`는
/// 반 남으면 짝수로 맞춰(2.25 → "2.2") 화면(`toFixed`, 2.25 → "2.3")과 글자가 달라진다.
fn js_to_fixed(x: f64, d: usize) -> String {
    if !x.is_finite() || x.abs() >= 1e15 {
        return format!("{x:.d$}");
    }
    if x < 0.0 {
        let s = js_to_fixed(-x, d);
        return if s.bytes().all(|b| b == b'0' || b == b'.') {
            s
        } else {
            format!("-{s}")
        };
    }
    // f64는 소수 1074자리 안에서 정확히 끝난다 — 이 자릿수의 문자열은 값 그대로다.
    let exact = format!("{x:.1100}");
    let (int, frac) = exact.split_once('.').unwrap_or((exact.as_str(), ""));
    let mut n: u128 = format!("{int}{}", &frac[..d]).parse().unwrap_or(0);
    if frac.as_bytes().get(d).is_some_and(|&b| b >= b'5') {
        n += 1;
    }
    if d == 0 {
        return n.to_string();
    }
    let p = 10u128.pow(d as u32);
    format!("{}.{:0d$}", n / p, n % p)
}

/// UI `floorPct1`: 비율을 % 소수 첫째로 *내림*(94.96% → "94.9%").
fn floor_pct1(ratio: f64) -> String {
    format!(
        "{}%",
        js_to_fixed((ratio * 1000.0 + 1e-9).floor() / 10.0, 1)
    )
}

/// 머리말 첫 줄. UI 짝 = `ui/src/components/report/stair/stairFormat.ts` `headlineParts().first`.
fn stair_headline_first(st: &crate::stair::StairReport) -> String {
    use crate::stair::HeadlineKind::*;
    let h = &st.headline;
    let n = |v: Option<u32>| v.map_or("—".to_string(), |v| v.to_string());
    let last_or_through = h.last_ok_target.or(h.through_target);
    if let Some(l) = &h.limit {
        return stair_limit_first(l);
    }
    match h.kind {
        Saturated => match h.last_ok_target {
            Some(l) => format!(
                "포화 계단 {} iter/s · 마지막 정상 {l} iter/s",
                n(h.saturated_target)
            ),
            None => format!(
                "포화 계단 {} iter/s · 정상 계단 없음 — 첫 계단부터 실패",
                n(h.saturated_target)
            ),
        },
        Unconfirmed => match h.last_ok_target {
            Some(l) => format!(
                "포화 의심 {} iter/s — 확인할 다음 계단 전에 run이 끝남 · 마지막 정상 {l} iter/s",
                n(h.saturated_target)
            ),
            None => format!(
                "포화 의심 {} iter/s — 확인할 다음 계단 전에 run이 끝남 · 정상 계단 없음",
                n(h.saturated_target)
            ),
        },
        AllOk => format!(
            "{} iter/s까지 정상 (포화 못 찾음 — 더 높은 목표로 다시)",
            n(last_or_through)
        ),
        OkThenUnmeasured => format!(
            "{} iter/s까지 정상 · 이후 계단은 측정 안 됨",
            n(last_or_through)
        ),
        NoData => "판정할 수 없음 — 측정이 끝난 계단이 없습니다".to_string(),
    }
}

/// 즉시 정지로 좁힌 한계 구간의 첫 줄. UI 짝 = `stairFormat.ts` `limitFirst`.
fn stair_limit_first(l: &crate::stair::StairLimit) -> String {
    let u = l.below;
    match (l.confirmed, l.above) {
        (true, Some(a)) => {
            format!("포화 계단 {u} iter/s · 마지막 정상 {a} iter/s — 한계는 {a}~{u} iter/s 사이")
        }
        (true, None) => {
            format!("포화 계단 {u} iter/s · 정상 계단 없음 — 한계는 {u} iter/s보다 아래")
        }
        (false, Some(a)) => {
            format!("포화 의심 — 한계는 {a}~{u} iter/s 사이 · 마지막 정상 {a} iter/s")
        }
        (false, None) => {
            format!("포화 의심 — 한계는 {u} iter/s보다 아래 · 정상으로 확인된 계단 없음")
        }
    }
}

/// 한계 구간의 둘째 줄 — 확정 / 앞 계단이 슬롯 부족 / 앞 계단 실패 뒤 정지 / 처음 무너짐.
/// UI 짝 = `stairFormat.ts` `limitSecond`.
fn stair_limit_second(l: &crate::stair::StairLimit) -> String {
    let d = l.stop_target;
    let during = if l.stop_phase == crate::stair::BandKind::Ramp {
        "으로 올리는 중"
    } else {
        "에서"
    };
    if l.confirmed {
        return format!("다음 계단({d} iter/s){during} 정지 기준을 넘어 포화로 확정했습니다.");
    }
    if l.slot_target.is_none() && l.below != d {
        let why = if l.next {
            "두 번 따로 무너진 것인지 알 수 없어"
        } else {
            "사이의 계단을 재지 못해"
        };
        return format!(
            "{} iter/s 계단이 실패한 뒤 {d} iter/s 계단{during} 자동 정지했습니다. {why} 포화로 확정하지 않았습니다.",
            l.below
        );
    }
    let collapsed = format!("{d} iter/s 계단{during} 무너져 자동 정지했습니다.");
    match l.slot_target {
        Some(k) => format!(
            "{collapsed} 앞의 {k} iter/s 계단은 지연·오류가 정상인데 다 보내지 못해, 포화로 확정하는 근거로 쓰지 않았습니다."
        ),
        None => format!("{collapsed} 이 계단 하나만으로는 포화로 확정하지 않습니다."),
    }
}

/// 이 계단 앞에서 가장 가까운 `ok` 계단(판정 기준 계단). UI `refStep`과 같다.
fn stair_ref_step(st: &crate::stair::StairReport, idx: usize) -> Option<&crate::stair::StairStep> {
    st.steps[..idx.min(st.steps.len())]
        .iter()
        .rev()
        .find(|s| s.state == crate::stair::StepState::Ok)
}

/// UI `errorRateText`: 0.1% 내림, 0이 아닌데 0.0%면 「<0.1%」.
fn stair_error_rate_text(r: f64) -> String {
    let txt = floor_pct1(r);
    if r > 0.0 && txt == "0.0%" {
        "<0.1%".to_string()
    } else {
        txt
    }
}

/// UI `formatMs`: 1 ms 미만은 소수 둘째, 이상은 정수(반 올림).
fn stair_ms_text(us: u64) -> String {
    let ms = us as f64 / 1000.0;
    js_to_fixed(ms, if us < 1000 { 2 } else { 0 })
}

/// 일부 실행 구간별 문구 조각(「N계단」 뒤에 붙는다). 상승은 「상승 S초 진입 후」, 버림·측정은
/// 계단 시작부터 센 초라 「시작 S초 뒤(…중)」로 적는다.
fn stair_partial_where(p: &crate::stair::PartialRun) -> String {
    use crate::stair::BandKind::*;
    match p.phase {
        Ramp => format!("상승 {}초 진입 후", p.seconds),
        Discard => format!("시작 {}초 뒤(버림 중)", p.seconds),
        Measure => format!("시작 {}초 뒤(측정 중)", p.seconds),
    }
}

/// 자동 정지 정지 줄(spec §5.3). 기록된 정지가 없으면 `None`. `time_text` = 정지 시각 글자.
pub(crate) fn stair_stop_line(st: &crate::stair::StairReport, time_text: &str) -> Option<String> {
    use crate::auto_stop::StopKind;
    use crate::stair::{BandKind, SaturationStopMode, StepState};
    let stop = st.auto_stop.as_ref()?.stop.as_ref()?;
    let label = |i: usize| match st.steps.get(i) {
        Some(s) => format!("{}계단({} iter/s)", i + 1, s.target),
        None => format!("{}계단", i + 1),
    };
    let d = stop.decided_step as usize;
    let mut parts: Vec<String> = Vec::new();
    let head = match stop.kind {
        StopKind::Saturation => {
            let list: Vec<String> = stop
                .failed_steps
                .iter()
                .map(|i| (i + 1).to_string())
                .collect();
            let mut reason = match stop.mode {
                Some(SaturationStopMode::FirstFail) => format!(
                    "{}계단 실패, 첫 실패에서 정지(포화 확인 못 함)",
                    list.join("·")
                ),
                _ => format!("{}계단 연속 실패", list.join("·")),
            };
            if stop.slot_limited {
                reason.push_str(" (슬롯 부족 의심 — 부하기 한계일 수 있음)");
            }
            parts.push(reason);
            format!("{} 판정 뒤 자동 정지", label(d))
        }
        StopKind::Emergency => {
            let phase = match stop.phase {
                Some(BandKind::Ramp) => "상승",
                Some(BandKind::Discard) => "버림",
                _ => "측정",
            };
            if let Some(e) = &stop.emergency {
                let secs = format!("{}초 연속", e.seconds);
                let err = format!("오류율 {}", stair_error_rate_text(e.max_error_rate));
                let p99 = format!("p99 {} ms", stair_ms_text(e.max_p99_us));
                match (e.error_hit, e.p99_hit) {
                    (true, true) => {
                        parts.push(err);
                        parts.push(format!("{p99} {secs}"));
                    }
                    (true, false) => parts.push(format!("{err} {secs}")),
                    // (false, false)는 기록상 불가능한 조합 — 화면과 같은 p99 꼴.
                    (false, true) | (false, false) => parts.push(format!("{p99} {secs}")),
                }
            }
            parts.push(match st.headline.last_ok_target {
                Some(t) => match st.steps.iter().position(|s| s.target == t) {
                    Some(i) => format!("마지막 정상 {}", label(i)),
                    None => format!("마지막 정상 {t} iter/s"),
                },
                None => "정상 계단 없음".to_string(),
            });
            format!("{} {phase} 중 즉시 정지", label(d))
        }
    };
    for (i, s) in st.steps.iter().enumerate() {
        if let Some(p) = &s.partial {
            parts.push(format!("{}계단 {} 멈춤", i + 1, stair_partial_where(p)));
        }
    }
    let skipped: Vec<usize> = st
        .steps
        .iter()
        .enumerate()
        .filter(|(_, s)| s.state == StepState::Skipped)
        .map(|(i, _)| i + 1)
        .collect();
    if let (Some(a), Some(b)) = (skipped.first(), skipped.last()) {
        parts.push(if a == b {
            format!("{a}계단 실행 안 함")
        } else {
            format!("{a}–{b}계단 실행 안 함")
        });
    }
    parts.push(time_text.to_string());
    Some(format!("{head} — {}", parts.join(" · ")))
}

/// 정지는 없고 감시 보류만 있었을 때의 줄.
pub(crate) fn stair_suspended_line(st: &crate::stair::StairReport) -> Option<String> {
    let rec = st.auto_stop.as_ref()?;
    if rec.stop.is_some() || rec.suspended_seconds == 0 {
        return None;
    }
    Some(format!(
        "자동 정지 감시가 {}초 보류됐습니다(부하기 등록·데이터 지연) — 그동안 즉시 정지는 동작하지 않았습니다",
        rec.suspended_seconds
    ))
}

/// 계단 머리말 줄들 — 화면 판정 상자(`headlineParts`: 첫 줄 → 한계 구간 둘째 줄 → 힌트 → 지연 상승 시작 →
/// 튄 계단 → dropped 설명 → 슬롯 부족)와 같은 순서·글자, 그 뒤 안내 줄(`t0_estimated`,
/// `open_loop_unknown`). CSV·XLSX 시트 첫 줄들에 그대로 쓴다.
pub fn stair_headline_lines(st: &crate::stair::StairReport) -> Vec<String> {
    use crate::stair::HeadlineKind;
    let h = &st.headline;
    let mut out = Vec::new();
    let stop_line = st
        .auto_stop
        .as_ref()
        .and_then(|r| r.stop.as_ref())
        .and_then(|stop| stair_stop_line(st, &stair_iso(stop.stopped_at_ms)));
    out.extend(stop_line.or_else(|| stair_suspended_line(st)));
    out.push(stair_headline_first(st));
    out.extend(h.limit.as_ref().map(stair_limit_second));
    if h.kind == HeadlineKind::Saturated && h.last_ok_target.is_none() && h.first_fail_hint {
        out.push(
            "첫 계단만 일시적으로 튀었을 수 있습니다 — 앞부분 버림을 늘려 다시 실행해 보세요"
                .to_string(),
        );
    }
    if let Some(k) = st.knee_target {
        let ki = st.steps.iter().position(|s| s.target == k);
        let ratio = ki.filter(|&i| i > 0).and_then(|i| {
            stair_ref_step(st, i)
                .filter(|r| r.p99_us > 0)
                .map(|r| st.steps[i].p99_us as f64 / r.p99_us as f64)
        });
        out.push(match ratio {
            Some(x) => format!(
                "지연 상승 시작 ≈ {k} iter/s (p99가 아래 계단의 {}배 — 판정 기준 안이지만 참고)",
                js_to_fixed(x, 1)
            ),
            None => format!("지연 상승 시작 ≈ {k} iter/s (판정 기준 안이지만 참고)"),
        });
    }
    if !st.spike_targets.is_empty() {
        let list: Vec<String> = st.spike_targets.iter().map(u32::to_string).collect();
        out.push(format!(
            "튄 계단 {}개({} iter/s) 넘김",
            st.spike_targets.len(),
            list.join(", ")
        ));
    }
    let dropped_total = st.dropped_total.unwrap_or(0);
    if st.dropped_explained && dropped_total > 0 {
        out.push(format!(
            "부하기가 못 보낸 요청 {}개는 모두 지연·오류로 무너진 계단에서 발생 — 시스템 포화로 판정에 반영됨",
            group_thousands(dropped_total)
        ));
    }
    if !st.slot_limited_targets.is_empty() {
        let list: Vec<String> = st.slot_limited_targets.iter().map(u32::to_string).collect();
        let cap = match st.max_in_flight {
            Some(m) => format!("max_in_flight = {m}"),
            None => "max_in_flight".to_string(),
        };
        out.push(format!(
            "계단 {} iter/s은(는) 지연·오류는 정상인데 요청을 다 못 보냄 — 동시 실행 한도({cap})가 부족할 수 있어 시스템 한계로 단정할 수 없음. 한도를 늘려 다시 실행하세요",
            list.join(", ")
        ));
    }
    if st.notes.t0_estimated {
        out.push("ⓘ 부하기 일부가 예전 버전이라 계단 시작 시각을 첫 데이터로 추정했습니다(±1초). 측정 구간 경계가 조금 어긋날 수 있습니다.".to_string());
    }
    if st.notes.open_loop_unknown {
        out.push(
            "ⓘ 예전 버전 부하기라 계단별 달성·dropped를 모릅니다 — 판정은 지연·오류로만 했습니다."
                .to_string(),
        );
    }
    out
}

fn group_thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// 계단 행의 실패 사유 — 화면 표(`reasonTexts`)와 같은 글자. `p99_relative`의 기준(앞 정상)
/// 계단이 1 ms 미만이면 배수 대신 절대 기준(5 ms 이상)으로 적는다(판정 규칙 5와 같음).
pub(crate) fn stair_reason_texts(st: &crate::stair::StairReport, idx: usize) -> Vec<String> {
    use crate::stair::ReasonKind;
    let step = &st.steps[idx];
    match step.state {
        crate::stair::StepState::EmergencyStopped => return vec!["즉시 정지".to_string()],
        crate::stair::StepState::Skipped => return vec!["실행 안 함".to_string()],
        crate::stair::StepState::Partial => {
            return vec![match &step.partial {
                Some(p) => {
                    let lead = if p.phase == crate::stair::BandKind::Ramp {
                        ""
                    } else {
                        "계단 "
                    };
                    format!("일부 실행 — {lead}{} 정지", stair_partial_where(p))
                }
                None => "일부 실행".to_string(),
            }];
        }
        _ => {}
    }
    let ref_p99 = stair_ref_step(st, step.index as usize).map(|s| s.p99_us);
    let mut out: Vec<String> = step
        .reasons
        .iter()
        .map(|r| match r.kind {
            ReasonKind::Achieved => format!("달성 {}", floor_pct1(r.value)),
            ReasonKind::Dropped => format!("dropped {}", group_thousands(r.value.round() as u64)),
            ReasonKind::Errors => format!("오류 {}", floor_pct1(r.value)),
            ReasonKind::P99Cap => "p99 상한 초과".to_string(),
            ReasonKind::P99Relative => match ref_p99 {
                Some(p) if p < 1000 => "p99 5 ms 이상".to_string(),
                _ => format!("p99 {}×", js_to_fixed(r.value, 1)),
            },
        })
        .collect();
    if step.slot_limited {
        out.push("슬롯 부족 의심".to_string());
    }
    out
}

/// 사유 칸 한 줄(화면 표와 같은 ` · ` 구분).
pub(crate) fn stair_reasons_text(st: &crate::stair::StairReport, idx: usize) -> String {
    stair_reason_texts(st, idx).join(" · ")
}

fn stair_iso(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|d| d.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
        .unwrap_or_default()
}

fn stair_ms(us: u64) -> String {
    format!("{:.3}", us as f64 / 1000.0)
}

const STAIR_CSV_COLUMNS: [&str; 13] = [
    "index",
    "target_per_s",
    "achieved_per_s",
    "throughput_rps",
    "p50_ms",
    "p95_ms",
    "p99_ms",
    "error_rate",
    "dropped",
    "measure_start",
    "measure_end",
    "state",
    "reasons",
];

fn stair_state_name(s: crate::stair::StepState) -> &'static str {
    use crate::stair::StepState::*;
    match s {
        Ok => "ok",
        Spike => "spike",
        Saturated => "saturated",
        Unconfirmed => "unconfirmed",
        After => "after",
        NotMeasured => "not_measured",
        EmergencyStopped => "emergency_stopped",
        Partial => "partial",
        Skipped => "skipped",
    }
}

/// 오류율(비율) 칸: 소수 여섯째 자리 고정. 0이 아닌데 그 자리에서 0으로 보일 값은 반올림하지
/// 않고 전체 자릿수로 적는다 — 오류가 있었는데 없던 것처럼 읽히지 않게(화면 「<0.1%」와 같은 뜻).
fn stair_rate(r: f64) -> String {
    let fixed = format!("{r:.6}");
    if r > 0.0 && fixed == "0.000000" {
        r.to_string()
    } else {
        fixed
    }
}

/// 계단 표 CSV: 머리말 줄마다 한 행(칸 하나, `stair_headline_lines` — 화면 판정 상자와 같은
/// 줄·순서 + 안내 줄), 빈 줄 하나, 그다음 머리글+표. 머리말 줄 수는 run마다 다르니 읽는 쪽은
/// 첫 빈 줄까지 건너뛴다. 측정 안 된 계단의 숫자 칸은 빈 칸. 연결 방식이 있는 run은 표에
/// `connections_opened` 칸이 더 붙는다. 표 뒤에는 `append_tail_blocks`의 블록이 온다.
/// 계단 run이 아니면 `None`.
pub fn report_to_stairs_csv(report: &ReportJson) -> Option<Vec<u8>> {
    let st = report.stair.as_ref()?;
    let mut head = csv::Writer::from_writer(Vec::new());
    for line in stair_headline_lines(st) {
        head.write_record([line]).expect("csv headline");
    }
    let mut out = head.into_inner().expect("csv flush");
    out.push(b'\n');
    let mut w = csv::Writer::from_writer(out);
    let with_connections = report.connections.is_some();
    let extra = with_connections.then_some("connections_opened");
    w.write_record(STAIR_CSV_COLUMNS.iter().copied().chain(extra))
        .expect("csv header");
    for (i, s) in st.steps.iter().enumerate() {
        let measured = s.state.shows_numbers();
        let num = |v: String| if measured { v } else { String::new() };
        // 분포의 바닥이 1µs라 p99 0은 표본 없음뿐이다 — 화면 계단 표와 같은 규칙.
        let timed = measured && s.p99_us > 0;
        let ms = |us: u64| if timed { stair_ms(us) } else { String::new() };
        let mut record = vec![
            s.index.to_string(),
            s.target.to_string(),
            num(s.achieved.map(|a| format!("{a:.2}")).unwrap_or_default()),
            num(format!("{:.2}", s.throughput_rps)),
            ms(s.p50_us),
            ms(s.p95_us),
            ms(s.p99_us),
            num(stair_rate(s.error_rate)),
            num(s.dropped.map(|d| d.to_string()).unwrap_or_default()),
            num(stair_iso(s.measure_start_ms)),
            num(stair_iso(s.measure_end_ms)),
            stair_state_name(s.state).to_string(),
            stair_reasons_text(st, i),
        ];
        if with_connections {
            record.push(num(s
                .connections_opened
                .map(|n| n.to_string())
                .unwrap_or_default()));
        }
        w.write_record(&record).expect("csv row");
    }
    Some(append_tail_blocks(
        w.into_inner().expect("csv flush"),
        report,
    ))
}

/// `Stairs` 시트: 머리말 줄들(CSV와 같은 `stair_headline_lines`) → 빈 행 → 머리글 → 표.
fn write_stairs_sheet(wb: &mut Workbook, st: &crate::stair::StairReport, connections: bool) {
    let ws = wb.add_worksheet();
    ws.set_name("Stairs").expect("sheet name");
    let lines = stair_headline_lines(st);
    for (r, line) in lines.iter().enumerate() {
        put_text(ws, r as u32, 0, line);
    }
    let header_row = lines.len() as u32 + 1;
    let cols = [
        "index",
        "target_per_s",
        "achieved_per_s",
        "launched_per_s",
        "throughput_rps",
        "p50_ms",
        "p95_ms",
        "p99_ms",
        "error_rate",
        "dropped",
        "measured_seconds",
        "measure_start",
        "measure_end",
        "state",
        "reasons",
    ];
    let extra = connections.then_some("connections_opened");
    for (c, h) in cols.iter().copied().chain(extra).enumerate() {
        put_text(ws, header_row, c as u16, h);
    }
    for (i, s) in st.steps.iter().enumerate() {
        let r = header_row + 1 + i as u32;
        let measured = s.state.shows_numbers();
        ws.write_number(r, 0, f64::from(s.index)).expect("w");
        ws.write_number(r, 1, f64::from(s.target)).expect("w");
        if measured {
            if let Some(a) = s.achieved {
                ws.write_number(r, 2, a).expect("w");
            }
            if let Some(l) = s.launched_rate {
                ws.write_number(r, 3, l).expect("w");
            }
            ws.write_number(r, 4, s.throughput_rps).expect("w");
            // p99 0 = 표본 없음(CSV와 같은 규칙) — 세 칸을 비운다.
            if s.p99_us > 0 {
                ws.write_number(r, 5, s.p50_us as f64 / 1000.0).expect("w");
                ws.write_number(r, 6, s.p95_us as f64 / 1000.0).expect("w");
                ws.write_number(r, 7, s.p99_us as f64 / 1000.0).expect("w");
            }
            ws.write_number(r, 8, s.error_rate).expect("w");
            if let Some(d) = s.dropped {
                ws.write_number(r, 9, d as f64).expect("w");
            }
        }
        ws.write_number(r, 10, f64::from(s.measured_seconds))
            .expect("w");
        if measured {
            put_text(ws, r, 11, &stair_iso(s.measure_start_ms));
            put_text(ws, r, 12, &stair_iso(s.measure_end_ms));
        }
        put_text(ws, r, 13, stair_state_name(s.state));
        put_text(ws, r, 14, &stair_reasons_text(st, i));
        if connections
            && measured
            && let Some(n) = s.connections_opened
        {
            ws.write_number(r, 15, n as f64).expect("w");
        }
    }
}

const REQUEST_MIX_COLUMNS: [&str; 12] = [
    "request", "url", "target", "planned", "started", "sent", "errors", "mean_ms", "p50_ms",
    "p95_ms", "p99_ms", "capped",
];

const REQUEST_MIX_SEGMENT_COLUMNS: [&str; 10] = [
    "request", "segment", "start_s", "end_s", "target", "planned", "sent", "errors", "p95_ms",
    "capped",
];

/// 요청별 목표 표의 칸. `Number`는 CSV에 적는 글자이고 XLSX에는 그 값을 숫자로 쓴다.
enum MixCell {
    Text(String),
    Number(String),
    Bool(bool),
    Empty,
}

fn mix_count(v: Option<u64>) -> MixCell {
    v.map_or(MixCell::Empty, |v| MixCell::Number(v.to_string()))
}

fn mix_ms(us: Option<u64>) -> MixCell {
    us.map_or(MixCell::Empty, |us| MixCell::Number(ms3(us)))
}

/// 목표·나갈 수: 소수 셋째 자리로 반올림하고 뒤 0은 적지 않는다.
fn mix_amount(v: f64) -> MixCell {
    let fixed = format!("{v:.3}");
    let trimmed = fixed.trim_end_matches('0').trim_end_matches('.');
    // 0보다 아주 조금 작은 계산 끝자리는 「-0」이 된다.
    MixCell::Number(if trimmed == "-0" { "0" } else { trimmed }.to_string())
}

/// 표의 줄 하나의 이름. `tail`은 번호가 붙어도 맨 끝에 온다.
struct MixName {
    row: usize,
    name: String,
    /// 가린 주소. 요청 줄에만 있다.
    address: Option<String>,
    tail: &'static str,
}

/// 표에 싣는 순서(요청 줄, 그 뒤에 흐름 줄·시작 줄)의 (줄 번호, 요청 이름). 이름은 줄마다 다르다.
fn mix_row_order(report: &ReportJson, mix: &MixReport) -> Vec<(usize, String)> {
    const STARTS: &str = " (시작 횟수)";
    let mut requests = Vec::new();
    let mut counts_only = Vec::new();
    for (row, line) in mix.rows.iter().enumerate() {
        let starts = |name: &str| MixName {
            row,
            name: name.to_string(),
            address: None,
            tail: STARTS,
        };
        match &line.row {
            SnapshotRow::Steps(steps) => {
                let first = steps.first().map_or("", |s| s.name.as_str());
                requests.push(MixName {
                    row,
                    name: if steps.len() > 1 {
                        format!("{first} 외 {}개", steps.len() - 1)
                    } else {
                        first.to_string()
                    },
                    address: mix_address(report, row),
                    tail: "",
                });
            }
            SnapshotRow::Flow(f) => counts_only.push(starts(
                mix.flows.get(*f).and_then(|n| n.as_deref()).unwrap_or(""),
            )),
            SnapshotRow::Start(_) => counts_only.push(starts("시나리오 시작")),
        }
    }
    requests.append(&mut counts_only);
    distinct_mix_names(requests)
}

/// 요청 줄의 가린 주소. 스냅샷의 줄은 실행 설정의 줄과 순서가 같다.
fn mix_address(report: &ReportJson, row: usize) -> Option<String> {
    report.run.profile["request_mix"]["rows"][row]["steps"][0]["url"]
        .as_str()
        .and_then(crate::redact::stored_request_line)
}

/// 다른 줄과 겹치는 이름에만 주소를, 그래도 같으면 「 2번째」부터를 붙인다. 겹치지 않는 이름은 그대로
/// 두고, 붙인 결과가 그 이름과 같아지면 다음 번호로 간다.
fn distinct_mix_names(lines: Vec<MixName>) -> Vec<(usize, String)> {
    // 파일에 적힌 뒤에도 달라야 한다: 칸 한도에서 잘리고 CSV에서는 `'`가 붙는다.
    let written = |name: &str| csv_text(xlsx_text(name)).into_owned();
    let with_tail = |name: &str, tail: &str| match tail {
        "" => xlsx_text(name).to_string(),
        _ => setup_label(name, tail),
    };
    let mut uses: HashMap<String, usize> = HashMap::new();
    for l in &lines {
        *uses
            .entry(written(&with_tail(&l.name, l.tail)))
            .or_default() += 1;
    }
    let mut taken: HashSet<String> = uses
        .iter()
        .filter(|&(_, &n)| n == 1)
        .map(|(name, _)| name.clone())
        .collect();
    // 같은 이름의 다음 번호. 줄마다 2부터 다시 세지 않는다.
    let mut next: HashMap<String, usize> = HashMap::new();
    lines
        .into_iter()
        .map(|l| {
            let plain = with_tail(&l.name, l.tail);
            if uses[&written(&plain)] == 1 {
                return (l.row, plain);
            }
            let address = l.address.map_or(String::new(), |a| format!(" ({a})"));
            let whole = with_tail(&l.name, &format!("{address}{}", l.tail));
            let key = written(&whole);
            if taken.insert(key.clone()) {
                return (l.row, whole);
            }
            let number = next.entry(key).or_insert(2);
            loop {
                let numbered = setup_label(&l.name, &format!("{address} {number}번째{}", l.tail));
                *number += 1;
                if taken.insert(written(&numbered)) {
                    return (l.row, numbered);
                }
            }
        })
        .collect()
}

/// run 전체의 줄마다 한 줄(`REQUEST_MIX_COLUMNS` 순서).
fn request_mix_lines(report: &ReportJson, mix: &MixReport) -> Vec<Vec<MixCell>> {
    mix_row_order(report, mix)
        .into_iter()
        .map(|(i, name)| {
            let line = &mix.rows[i];
            let address = match line.row {
                SnapshotRow::Steps(_) => mix_address(report, i),
                SnapshotRow::Flow(_) | SnapshotRow::Start(_) => None,
            };
            let stats = line.stats.as_ref();
            vec![
                MixCell::Text(name),
                address.map_or(MixCell::Empty, MixCell::Text),
                mix_amount(line.target),
                mix_amount(line.planned),
                mix_count(Some(line.started)),
                mix_count(Some(line.sent)),
                mix_count(line.errors),
                mix_ms(stats.map(|s| s.mean_us)),
                mix_ms(stats.map(|s| s.p50_us)),
                mix_ms(stats.map(|s| s.p95_us)),
                mix_ms(stats.map(|s| s.p99_us)),
                stats.map_or(MixCell::Empty, |s| MixCell::Bool(s.capped)),
            ]
        })
        .collect()
}

/// 구간 이름. 이름 없는 시점은 「시점 N」.
fn mix_segment_name(mix: &MixReport, segment: &MixSegment) -> String {
    let point = |i: u32| match mix.points.get(i as usize) {
        Some(p) if !p.name.is_empty() => p.name.clone(),
        _ => format!("시점 {}", u64::from(i) + 1),
    };
    match (segment.from, segment.to) {
        (Some(from), Some(to)) => format!("{} → {}", point(from), point(to)),
        (None, Some(to)) => format!("시작 → {}", point(to)),
        _ => "처음부터 끝까지".to_string(),
    }
}

/// 줄마다 구간마다 한 줄(`REQUEST_MIX_SEGMENT_COLUMNS` 순서). CSV와 XLSX 둘째 시트가 함께 쓴다.
fn request_mix_segment_lines(report: &ReportJson, mix: &MixReport) -> Vec<Vec<MixCell>> {
    let mut lines = Vec::new();
    for (i, name) in mix_row_order(report, mix) {
        for segment in &mix.segments {
            let Some(cell) = segment.rows.get(i) else {
                continue;
            };
            lines.push(vec![
                MixCell::Text(name.clone()),
                MixCell::Text(mix_segment_name(mix, segment)),
                mix_count(Some(u64::from(segment.start_seconds))),
                mix_count(Some(u64::from(segment.end_seconds))),
                mix_amount(cell.target),
                mix_amount(cell.planned),
                mix_count(cell.sent),
                mix_count(cell.errors),
                mix_ms(cell.p95_us),
                cell.p95_us
                    .map_or(MixCell::Empty, |_| MixCell::Bool(cell.capped)),
            ]);
        }
    }
    lines
}

/// 요청별 목표의 구간 표 CSV. 표 뒤에는 `append_tail_blocks`의 블록이 온다. 요청별 목표 숫자가
/// 없는 run이면 `None`.
pub fn report_to_request_mix_csv(report: &ReportJson) -> Option<Vec<u8>> {
    let mix = report.request_mix.as_ref()?;
    let mut w = csv::Writer::from_writer(Vec::new());
    w.write_record(REQUEST_MIX_SEGMENT_COLUMNS)
        .expect("csv header");
    for line in request_mix_segment_lines(report, mix) {
        let record: Vec<std::borrow::Cow<'_, str>> = line
            .iter()
            .map(|cell| match cell {
                MixCell::Text(s) => csv_text(s),
                MixCell::Number(n) => n.as_str().into(),
                MixCell::Bool(b) => b.to_string().into(),
                MixCell::Empty => "".into(),
            })
            .collect();
        w.write_record(record.iter().map(|c| c.as_bytes()))
            .expect("csv row");
    }
    Some(append_tail_blocks(
        w.into_inner().expect("csv flush"),
        report,
    ))
}

/// `Request mix`(줄마다 run 전체)·`Request mix segments`(줄마다 구간마다) 시트.
fn write_request_mix_sheets(wb: &mut Workbook, report: &ReportJson, mix: &MixReport) {
    write_mix_sheet(
        wb,
        "Request mix",
        &REQUEST_MIX_COLUMNS,
        &request_mix_lines(report, mix),
    );
    write_mix_sheet(
        wb,
        "Request mix segments",
        &REQUEST_MIX_SEGMENT_COLUMNS,
        &request_mix_segment_lines(report, mix),
    );
}

fn write_mix_sheet(wb: &mut Workbook, name: &str, columns: &[&str], lines: &[Vec<MixCell>]) {
    let ws = wb.add_worksheet();
    ws.set_name(name).expect("sheet name");
    for (c, h) in columns.iter().enumerate() {
        put_text(ws, 0, c as u16, h);
    }
    for (r, line) in lines.iter().enumerate() {
        let r = r as u32 + 1;
        for (c, cell) in line.iter().enumerate() {
            match cell {
                MixCell::Text(s) => put_text(ws, r, c as u16, s),
                MixCell::Number(n) => {
                    ws.write_number(r, c as u16, n.parse::<f64>().expect("number cell"))
                        .expect("w");
                }
                MixCell::Bool(b) => {
                    ws.write_boolean(r, c as u16, *b).expect("w");
                }
                MixCell::Empty => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn failure_kinds_plan_caps_rows_with_marker() {
        // 한도 5줄 = 머리 1 + 자료 4. 자료 4줄까지는 그대로.
        assert_eq!(failure_kinds_plan(0, 5), (0, None));
        assert_eq!(failure_kinds_plan(4, 5), (4, None));
        // 5줄이면 자료 3줄 + 표지 1줄(나머지 2줄).
        assert_eq!(failure_kinds_plan(5, 5), (3, Some(2)));
        assert_eq!(failure_kinds_plan(100, 5), (3, Some(97)));
        assert_eq!(failure_kinds_truncated_text(97), "… (잘림: 나머지 97줄)");
    }

    #[test]
    fn xlsx_failure_kinds_sheet_respects_row_limit() {
        use calamine::{Data, Reader};
        let rows: Vec<(&str, &str, Option<u64>)> = (0..10)
            .map(|_| ("01JA", "http_status", Some(1u64)))
            .collect();
        let names = std::collections::HashMap::new();
        let mut wb = Workbook::new();
        write_failure_kinds_sheet_limited(&mut wb, &rows, &names, 6);
        let bytes = wb.save_to_buffer().unwrap();
        let mut x: calamine::Xlsx<std::io::Cursor<Vec<u8>>> =
            calamine::open_workbook_from_rs(std::io::Cursor::new(bytes)).unwrap();
        let ws = x.worksheet_range("FailureKinds").unwrap();
        assert_eq!(ws.height(), 6);
        assert_eq!(
            ws.get_value((5, 0)),
            Some(&Data::String("… (잘림: 나머지 6줄)".to_string()))
        );
        assert_eq!(
            ws.get_value((3, 0)),
            Some(&Data::String("01JA".to_string()))
        );
    }

    use super::*;
    use crate::report::*;
    use std::collections::BTreeMap;

    /// 정수 ms 칸과 같은 값의 µs 통계(새 칸은 정상 범위의 임의 값: 최소 = p50/2, 평균 = p50,
    /// 최대 = p99, 표준편차 = p95/10, p90 = p95).
    fn lat_stats(p50: u64, p95: u64, p99: u64) -> crate::latency_stats::LatencyStats {
        crate::latency_stats::LatencyStats {
            min_us: p50 * 500,
            mean_us: p50 * 1000,
            max_us: p99 * 1000,
            stdev_us: p95 * 100,
            p50_us: p50 * 1000,
            p90_us: p95 * 1000,
            p95_us: p95 * 1000,
            p99_us: p99 * 1000,
            capped: false,
        }
    }

    /// 요약의 정수 칸과 `stats`를 같은 값으로 맞춘다.
    fn set_lat(r: &mut ReportJson, p50: u64, p95: u64, p99: u64) {
        r.summary.p50_ms = p50;
        r.summary.p95_ms = p95;
        r.summary.p99_ms = p99;
        r.summary.stats = Some(lat_stats(p50, p95, p99));
    }

    pub(super) fn step(id: &str, count: u64, p95: u64) -> ReportStep {
        ReportStep {
            stats: Some(lat_stats(1, p95, p95)),
            step_id: id.into(),
            count,
            error_count: 0,
            status_counts: BTreeMap::new(),
            p50_ms: 1,
            p95_ms: p95,
            p99_ms: p95,
            loop_breakdown: vec![],
            download: None,
            wait: None,
            loop_split: None,
            not_sent: None,
            failure_kinds: None,
            failure_fields: None,
        }
    }

    pub fn report_with_steps(steps: Vec<ReportStep>) -> ReportJson {
        ReportJson {
            latency_by_second: Vec::new(),
            run: ReportRun {
                id: "r1".into(),
                scenario_id: "s1".into(),
                status: "completed".into(),
                profile: serde_json::Value::Null,
                env: serde_json::Value::Null,
                started_at: Some(0),
                ended_at: Some(1000),
                created_at: 0,
                label: None,
                status_rule: crate::store::runs::STATUS_RULE_LEGACY,
                latency_rule: crate::store::runs::LATENCY_RULE_LEGACY,
            },
            scenario_yaml: String::new(),
            summary: ReportSummary {
                stats: None,
                count: 0,
                errors: 0,
                rps: 0.0,
                duration_seconds: 1,
                mean_ms: 0,
                p50_ms: 0,
                p95_ms: 0,
                p99_ms: 0,
            },
            windows: vec![],
            steps,
            status_distribution: BTreeMap::new(),
            if_breakdown: vec![],
            flow_starts: None,
            request_mix: None,
            error_kinds: vec![],
            loop_exits: vec![],
            verdict: None,
            insights: vec![],
            dropped: 0,
            latency: None,
            group_latency: vec![],
            active_vu_series: vec![],
            active_vu_by_worker: vec![],
            worker_breakdown: vec![],
            connection: None,
            connections: None,
            validity: Default::default(),
            narrative: Default::default(),
            stair: None,
            speed_bands: None,
            basis: None,
            setup: None,
            sample: Default::default(),
            latency_basis: None,
            worker_health: None,
            reports_pending: false,
        }
    }

    #[test]
    fn csv_has_header_and_one_row_per_step() {
        let r = report_with_steps(vec![step("a", 10, 50), step("b", 20, 99)]);
        let csv = String::from_utf8(report_to_csv(&r)).unwrap();
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(
            lines[0],
            "step_id,count,error_count,min_ms,mean_ms,p50_ms,p90_ms,p95_ms,p99_ms,max_ms,stdev_ms,capped"
        );
        assert_eq!(lines.len(), 4); // header + 2 steps + `*` 줄
        assert_eq!(
            lines[1],
            "a,10,0,0.500,1.000,1.000,50.000,50.000,50.000,50.000,5.000,false"
        );
    }

    const GOLDEN: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../testdata/compare_golden.json"
    ));

    fn pol_name(p: Polarity) -> String {
        format!("{p:?}").to_lowercase()
    }

    fn assert_delta(label: &str, d: &Delta, exp: &serde_json::Value) {
        match exp["pct"].as_f64() {
            None => assert!(d.pct.is_none(), "{label}: pct null"),
            Some(p) => assert!(
                (d.pct.expect("pct") - p).abs() < 1e-9,
                "{label}: pct {:?} vs {p}",
                d.pct
            ),
        }
        assert_eq!(
            pol_name(d.polarity),
            exp["polarity"].as_str().unwrap(),
            "{label}: polarity"
        );
        assert_eq!(
            d.capped,
            exp["capped"].as_bool().unwrap(),
            "{label}: capped"
        );
    }

    /// 골든 행(`values`·`deltas`) 하나를 리포트 목록에 대어 본다. `get`은 리포트·행에서 값을 꺼낸다.
    fn assert_rows(
        label: &str,
        reports: &[ReportJson],
        baseline_id: &str,
        rows: &[&serde_json::Value],
        get: impl Fn(&ReportJson, &serde_json::Value) -> Option<MetricVal>,
    ) {
        let base_idx = reports
            .iter()
            .position(|r| r.run.id == baseline_id)
            .unwrap();
        for row in rows {
            let metric = row["metric"].as_str().unwrap();
            let vals: Vec<Option<MetricVal>> = reports.iter().map(|r| get(r, row)).collect();
            for (i, v) in vals.iter().enumerate() {
                let tag = format!("{label}: {metric} #{i}");
                match row["values"][i].as_f64() {
                    None => assert!(v.is_none(), "{tag}: value null"),
                    Some(e) => assert!(
                        (v.expect("value").v - e).abs() < 1e-9,
                        "{tag}: value {:?} vs {e}",
                        v.map(|m| m.v)
                    ),
                }
                let exp = &row["deltas"][i];
                if exp.is_null() {
                    assert!(
                        i == base_idx || v.is_none() || vals[base_idx].is_none(),
                        "{tag}: delta null only for baseline/missing"
                    );
                } else {
                    let d = delta_of(metric, vals[base_idx].expect("base"), v.expect("val"));
                    assert_delta(&tag, &d, exp);
                }
            }
        }
    }

    #[test]
    fn golden_summary_deltas_match() {
        #[derive(serde::Deserialize)]
        struct Golden {
            reports: Vec<ReportJson>,
            baseline_id: String,
            expected: serde_json::Value,
        }
        let g: Golden = serde_json::from_str(GOLDEN).expect("golden parse");
        let rows: Vec<&serde_json::Value> =
            g.expected["summary"].as_array().unwrap().iter().collect();
        let names: Vec<&str> = rows.iter().map(|r| r["metric"].as_str().unwrap()).collect();
        assert_eq!(names, SUMMARY_METRICS.to_vec());
        assert_rows("summary", &g.reports, &g.baseline_id, &rows, |r, row| {
            summary_value(r, row["metric"].as_str().unwrap())
        });
    }

    #[test]
    fn golden_step_deltas_match() {
        #[derive(serde::Deserialize)]
        struct Golden {
            reports: Vec<ReportJson>,
            baseline_id: String,
            expected: serde_json::Value,
        }
        let g: Golden = serde_json::from_str(GOLDEN).expect("golden parse");
        let rows: Vec<&serde_json::Value> = g.expected["step_deltas"]
            .as_array()
            .unwrap()
            .iter()
            .collect();
        let mut ids: Vec<String> = g
            .reports
            .iter()
            .flat_map(|r| r.steps.iter().map(|s| s.step_id.clone()))
            .collect();
        ids.sort();
        ids.dedup();
        let want: Vec<(String, String)> = ids
            .iter()
            .flat_map(|id| {
                STEP_METRICS
                    .iter()
                    .map(move |m| (id.clone(), m.to_string()))
            })
            .collect();
        let got: Vec<(String, String)> = rows
            .iter()
            .map(|r| {
                (
                    r["step_id"].as_str().unwrap().to_string(),
                    r["metric"].as_str().unwrap().to_string(),
                )
            })
            .collect();
        assert_eq!(got, want);
        assert_rows("steps", &g.reports, &g.baseline_id, &rows, |r, row| {
            step_value(
                r,
                row["step_id"].as_str().unwrap(),
                row["metric"].as_str().unwrap(),
            )
        });
    }

    #[test]
    fn golden_capped_table_matches() {
        let g: serde_json::Value = serde_json::from_str(GOLDEN).expect("golden parse");
        let rows = g["expected"]["capped"].as_array().unwrap();
        assert_eq!(rows.len(), 7);
        for row in rows {
            let metric = row["metric"].as_str().unwrap();
            let mv = |v: &str, cut: &str| MetricVal {
                v: row[v].as_f64().unwrap(),
                us: None,
                cut: row[cut].as_bool().unwrap(),
            };
            let d = delta_of(metric, mv("base", "base_cut"), mv("val", "val_cut"));
            assert_delta(&format!("capped {metric}"), &d, row);
        }
    }

    #[test]
    fn golden_polarity_matches() {
        let g: serde_json::Value = serde_json::from_str(GOLDEN).expect("golden parse");
        let rows = g["expected"]["polarity"].as_array().unwrap();
        assert_eq!(rows.len(), 12);
        for row in rows {
            let metric = row["metric"].as_str().unwrap();
            let base = row["base"].as_f64().unwrap();
            let val = row["val"].as_f64().unwrap();
            let d = delta(metric, base, val);
            assert!(!d.capped, "{metric}: delta() never capped");
            match row["pct"].as_f64() {
                None => assert!(d.pct.is_none(), "{metric} {base}->{val}: pct null"),
                Some(p) => assert!(
                    (d.pct.unwrap() - p).abs() < 1e-12,
                    "{metric} {base}->{val}: pct"
                ),
            }
            assert_eq!(
                pol_name(d.polarity),
                row["polarity"].as_str().unwrap(),
                "{metric} {base}->{val}"
            );
        }
    }

    #[test]
    fn golden_missing_cases_match() {
        #[derive(serde::Deserialize)]
        struct Case {
            name: String,
            reports: Vec<ReportJson>,
            baseline_id: String,
            expected: serde_json::Value,
        }
        #[derive(serde::Deserialize)]
        struct Golden {
            missing_cases: Vec<Case>,
        }
        let g: Golden = serde_json::from_str(GOLDEN).expect("golden parse");
        assert_eq!(g.missing_cases.len(), 2);
        for case in &g.missing_cases {
            let rows: Vec<&serde_json::Value> = case.expected["summary"]
                .as_array()
                .unwrap()
                .iter()
                .collect();
            assert_eq!(rows.len(), SUMMARY_METRICS.len(), "{}", case.name);
            assert_rows(
                &case.name,
                &case.reports,
                &case.baseline_id,
                &rows,
                |r, row| summary_value(r, row["metric"].as_str().unwrap()),
            );
        }
    }

    #[test]
    fn golden_stats_cases_match() {
        #[derive(serde::Deserialize)]
        struct Case {
            name: String,
            reports: Vec<ReportJson>,
            baseline_id: String,
            expected: serde_json::Value,
        }
        #[derive(serde::Deserialize)]
        struct Golden {
            stats_cases: Vec<Case>,
        }
        let g: Golden = serde_json::from_str(GOLDEN).expect("golden parse");
        assert_eq!(g.stats_cases.len(), 3);
        for case in &g.stats_cases {
            let rows: Vec<&serde_json::Value> = case.expected["summary"]
                .as_array()
                .unwrap()
                .iter()
                .collect();
            assert_rows(
                &case.name,
                &case.reports,
                &case.baseline_id,
                &rows,
                |r, row| summary_value(r, row["metric"].as_str().unwrap()),
            );
        }
    }

    #[test]
    fn xlsx_roundtrips_summary_and_steps() {
        use calamine::{Data, Reader, Xlsx, open_workbook_from_rs};
        use std::io::Cursor;

        let mut r = report_with_steps(vec![step("a", 10, 50)]);
        r.summary.count = 123;
        let bytes = report_to_xlsx(&r, None);

        let mut wb: Xlsx<Cursor<Vec<u8>>> =
            open_workbook_from_rs(Cursor::new(bytes)).expect("read xlsx");
        let summary = wb.worksheet_range("Summary").expect("Summary sheet");
        assert_eq!(summary.get_value((0, 1)), Some(&Data::Float(123.0)));
        let steps = wb.worksheet_range("Steps").expect("Steps sheet");
        assert_eq!(steps.get_value((1, 0)), Some(&Data::String("a".into())));
        assert_eq!(steps.get_value((1, 7)), Some(&Data::Float(50.0)));
    }

    #[test]
    fn xlsx_summary_includes_validity_rows() {
        // H2: 행 0–12 숫자·불리언; 13–14 Data::String.
        use crate::validity::{Validity, ValidityReason};
        use calamine::{Data, Reader, Xlsx, open_workbook_from_rs};
        use std::io::Cursor;

        let mut r = report_with_steps(vec![step("a", 10, 50)]);
        r.summary.count = 123;
        r.validity = Validity {
            level: "suspect".into(),
            reasons: vec![
                ValidityReason {
                    kind: "transport_heavy".into(),
                    severity: "critical".into(),
                    pct: Some(0.8),
                    count: Some(80),
                    step_id: None,
                    metric: None,
                    value: None,
                },
                ValidityReason {
                    kind: "load_not_delivered".into(),
                    severity: "warning".into(),
                    pct: None,
                    count: Some(7),
                    step_id: None,
                    metric: None,
                    value: None,
                },
            ],
        };
        let bytes = report_to_xlsx(&r, None);
        let mut wb: Xlsx<Cursor<Vec<u8>>> =
            open_workbook_from_rs(Cursor::new(bytes)).expect("read xlsx");
        let summary = wb.worksheet_range("Summary").expect("Summary sheet");
        // 숫자 행은 그대로
        assert_eq!(summary.get_value((0, 1)), Some(&Data::Float(123.0)));
        assert_eq!(
            summary.get_value((13, 0)),
            Some(&Data::String("validity_level".into()))
        );
        assert_eq!(
            summary.get_value((13, 1)),
            Some(&Data::String("suspect".into()))
        );
        assert_eq!(
            summary.get_value((14, 0)),
            Some(&Data::String("validity_reason_kinds".into()))
        );
        assert_eq!(
            summary.get_value((14, 1)),
            Some(&Data::String("transport_heavy,load_not_delivered".into()))
        );
        // 이 테스트의 워크시트 바인딩명은 `summary`다(위 `let summary = ...`) —
        // 옆 테스트(`xlsx_roundtrips_summary_and_steps`)의 `ws`가 아니다.
        // narrative_events_count 행은 제거됨: 15행은 맨 끝 latency_sample이고 그 뒤는 비어 있다.
        assert_eq!(
            summary.get_value((15, 0)),
            Some(&Data::String("latency_sample".into()))
        );
        assert_eq!(
            summary.get_value((15, 1)),
            Some(&Data::String("all".into()))
        );
        assert!(
            matches!(summary.get_value((16, 0)), None | Some(Data::Empty)),
            "narrative_events_count 행 제거됨"
        );
    }

    #[test]
    fn xlsx_has_insights_sheet() {
        use calamine::{Data, Reader, Xlsx, open_workbook_from_rs};
        use std::io::Cursor;
        let mut r = report_with_steps(vec![step("a", 10, 50)]);
        r.insights = vec![
            crate::insights::Insight {
                kind: "slowest_step".into(),
                severity: "info".into(),
                step_id: Some("a".into()),
                metric: Some("p95_ms".into()),
                value: Some(50.0),
                pct: None,
                count: None,
                status_class: None,
                window_seconds: None,
                recommended: None,
                cause: None,
                recommended_workers: None,
                onset_second: None,
                achieved_per_sec: None,
                target_per_sec: None,
                runner_up_ms: Some(90.0),
                error_kind: None,
                typical_in_flight: None,
                max_in_flight: None,
                drop_seconds: None,
                measured_seconds: None,
                attempted_per_sec: None,
                sent_ratio: None,
            },
            // 사이징 3필드 + achieved/target_per_sec를 모두 채운 합성 행: 다섯 새 열
            // writer를 모두 운동시킨다. (실제 인사이트는 원인별로 이 필드 중 일부만
            // 채우지만, 그 배타성은 insights.rs의 불변식이지 export writer의 관심사가
            // 아니다.)
            crate::insights::Insight {
                kind: "load_gen_saturated".into(),
                severity: "warning".into(),
                step_id: None,
                metric: None,
                value: Some(1200.0),
                pct: None,
                count: Some(8181),
                status_class: None,
                window_seconds: None,
                recommended: Some(106.0),
                cause: Some("slots".into()),
                recommended_workers: Some(6.0),
                onset_second: Some(14),
                achieved_per_sec: Some(2.5),
                target_per_sec: Some(20.0),
                runner_up_ms: None,
                error_kind: Some("connection_reset".into()),
                typical_in_flight: None,
                max_in_flight: None,
                drop_seconds: None,
                measured_seconds: None,
                attempted_per_sec: None,
                sent_ratio: None,
            },
        ];
        let bytes = report_to_xlsx(&r, None);
        let mut wb: Xlsx<Cursor<Vec<u8>>> = open_workbook_from_rs(Cursor::new(bytes)).unwrap();
        let ws = wb.worksheet_range("Insights").expect("Insights sheet");
        // 기존 헤더/데이터 단언 (유지)
        assert_eq!(ws.get_value((0, 0)), Some(&Data::String("kind".into())));
        assert_eq!(
            ws.get_value((1, 0)),
            Some(&Data::String("slowest_step".into()))
        );
        assert_eq!(ws.get_value((1, 4)), Some(&Data::Float(50.0)));
        // 새 헤더 3열 (col 9/10/11 = J/K/L)
        assert_eq!(
            ws.get_value((0, 9)),
            Some(&Data::String("recommended".into()))
        );
        assert_eq!(ws.get_value((0, 10)), Some(&Data::String("cause".into())));
        assert_eq!(
            ws.get_value((0, 11)),
            Some(&Data::String("recommended_workers".into()))
        );
        // 사이징 행(벡터 인덱스 1 → 시트 row 2)의 새 3열 값
        assert_eq!(ws.get_value((2, 9)), Some(&Data::Float(106.0)));
        assert_eq!(ws.get_value((2, 10)), Some(&Data::String("slots".into())));
        assert_eq!(ws.get_value((2, 11)), Some(&Data::Float(6.0)));
        // 빈-셀 불변식: slowest_step 행(row 1)은 사이징 필드 None → 미기록.
        // calamine은 used-range 안의 미기록 셀을 None 또는 Data::Empty로 돌려준다(둘 다 허용).
        assert!(matches!(ws.get_value((1, 9)), None | Some(Data::Empty)));
        assert!(matches!(ws.get_value((1, 10)), None | Some(Data::Empty)));
        assert!(matches!(ws.get_value((1, 11)), None | Some(Data::Empty)));
        // 새 13번째 열 onset_second (col 12 = M)
        assert_eq!(
            ws.get_value((0, 12)),
            Some(&Data::String("onset_second".into()))
        );
        // 사이징 행(벡터 인덱스 1 → 시트 row 2)의 onset_second = 14
        assert_eq!(ws.get_value((2, 12)), Some(&Data::Float(14.0)));
        // slowest_step 행(row 1)은 onset None → 미기록(None 또는 Empty)
        assert!(matches!(ws.get_value((1, 12)), None | Some(Data::Empty)));
        // 새 14/15번째 열 achieved_per_sec/target_per_sec (col 13/14 = N/O)
        assert_eq!(
            ws.get_value((0, 13)),
            Some(&Data::String("achieved_per_sec".into()))
        );
        assert_eq!(
            ws.get_value((0, 14)),
            Some(&Data::String("target_per_sec".into()))
        );
        // 사이징 행(벡터 인덱스 1 → 시트 row 2)의 achieved/target_per_sec = 2.5/20.0
        assert_eq!(ws.get_value((2, 13)), Some(&Data::Float(2.5)));
        assert_eq!(ws.get_value((2, 14)), Some(&Data::Float(20.0)));
        // slowest_step 행(row 1)은 achieved/target None → 미기록(None 또는 Empty)
        assert!(matches!(ws.get_value((1, 13)), None | Some(Data::Empty)));
        assert!(matches!(ws.get_value((1, 14)), None | Some(Data::Empty)));
        // 16번째 열 runner_up_ms (col 15 = P)
        assert_eq!(
            ws.get_value((0, 15)),
            Some(&Data::String("runner_up_ms".into()))
        );
        // slowest_step 행은 runner_up_ms 보유
        assert_eq!(ws.get_value((1, 15)), Some(&Data::Float(90.0)));
        // 사이징 행은 None → 미기록(None 또는 Empty 양쪽 허용)
        assert!(matches!(ws.get_value((2, 15)), None | Some(Data::Empty)));
        // 17번째 열 error_kind (col 16 = Q, F2 — 이전엔 두 픽스처 모두 None이라
        // if let Some 분기가 어떤 테스트에서도 실행되지 않았다).
        assert_eq!(
            ws.get_value((0, 16)),
            Some(&Data::String("error_kind".into()))
        );
        // 사이징 행(벡터 인덱스 1 → 시트 row 2)의 error_kind = "connection_reset"
        assert_eq!(
            ws.get_value((2, 16)),
            Some(&Data::String("connection_reset".into()))
        );
        // slowest_step 행(row 1)은 error_kind None → 미기록(None 또는 Empty)
        assert!(matches!(ws.get_value((1, 16)), None | Some(Data::Empty)));
    }

    #[test]
    fn comparison_xlsx_roundtrips() {
        use calamine::{Data, Reader, Xlsx, open_workbook_from_rs};
        use std::io::Cursor;
        let mut a = report_with_steps(vec![step("s", 1, 100)]);
        a.run.id = "A".into();
        set_lat(&mut a, 50, 100, 100);
        let mut b = report_with_steps(vec![step("s", 1, 150)]);
        b.run.id = "B".into();
        set_lat(&mut b, 75, 150, 150);
        let bytes = comparison_to_xlsx(&[a, b], 0);
        let mut wb: Xlsx<Cursor<Vec<u8>>> = open_workbook_from_rs(Cursor::new(bytes)).unwrap();
        let sum = wb.worksheet_range("Summary").unwrap();
        // SUMMARY_METRICS = [p50_ms, p90_ms, p95_ms, ..]; p95_ms is index 2 → row 3.
        // col 0 = metric label, col 1 = base run value, col 2 = candidate value.
        assert_eq!(sum.get_value((3, 1)), Some(&Data::Float(100.0)));
        assert_eq!(sum.get_value((3, 2)), Some(&Data::Float(150.0)));
        // Δ 열(col 3 = delta_start = 1 metric + 2 run 값 뒤). p95 100→150:
        // lower_is_better, val>base → Bad, pct=+50.0% → "▲ +50.0%".
        assert_eq!(
            sum.get_value((3, 3)),
            Some(&calamine::Data::String("▲ +50.0%".into()))
        );

        // Steps 시트: A·B 둘 다 step "s"를 가짐. row1 = "s",
        // col1 = A p95 = 100, col2 = B p95 = 150, Δ start = 1+N = 3 → Δ%B col3.
        let st = wb.worksheet_range("Steps").unwrap();
        assert_eq!(st.get_value((1, 1)), Some(&Data::Float(100.0)));
        assert_eq!(st.get_value((1, 2)), Some(&Data::Float(150.0)));
        assert_eq!(st.get_value((1, 3)), Some(&Data::String("▲ +50.0%".into())));
    }

    #[test]
    fn comparison_xlsx_runs_sheet_has_label_column() {
        use calamine::{Data, Reader, Xlsx, open_workbook_from_rs};
        use std::io::Cursor;
        let mut a = report_with_steps(vec![step("s", 1, 100)]);
        a.run.id = "A".into();
        a.run.label = Some("기준 라벨".into());
        let mut b = report_with_steps(vec![step("s", 1, 150)]);
        b.run.id = "B".into();
        // b.run.label 은 무라벨(None) 그대로 — 빈 셀 기대.
        let bytes = comparison_to_xlsx(&[a, b], 0);
        let mut wb: Xlsx<Cursor<Vec<u8>>> = open_workbook_from_rs(Cursor::new(bytes)).unwrap();
        let runs = wb.worksheet_range("Runs").unwrap();

        // 헤더 6열 정확일치, label이 2번째.
        assert_eq!(runs.get_value((0, 0)), Some(&Data::String("run_id".into())));
        assert_eq!(runs.get_value((0, 1)), Some(&Data::String("label".into())));
        assert_eq!(runs.get_value((0, 2)), Some(&Data::String("status".into())));
        assert_eq!(
            runs.get_value((0, 3)),
            Some(&Data::String("started_at".into()))
        );
        assert_eq!(
            runs.get_value((0, 4)),
            Some(&Data::String("ended_at".into()))
        );
        assert_eq!(runs.get_value((0, 5)), Some(&Data::String("count".into())));

        // row1 = A(유라벨): label 셀에 문자열.
        assert_eq!(runs.get_value((1, 0)), Some(&Data::String("A".into())));
        assert_eq!(
            runs.get_value((1, 1)),
            Some(&Data::String("기준 라벨".into()))
        );
        // M5 fix: status/count 열도 단언(이전엔 col 0·1만 확인) — report_with_steps 픽스처는
        // status="completed"·summary.count=0 고정(둘 다 오버라이드 안 됨, 위에서 확인).
        assert_eq!(
            runs.get_value((1, 2)),
            Some(&Data::String("completed".into()))
        );
        assert_eq!(runs.get_value((1, 5)), Some(&Data::Float(0.0)));

        // row2 = B(무라벨): label 셀 빈 문자열(`write_string("")`)
        // — calamine은 이를 `Data::Empty`로 읽는다(빈 셀과 구별 불가, export.rs 기존 blank 관례).
        assert_eq!(runs.get_value((2, 0)), Some(&Data::String("B".into())));
        assert!(matches!(runs.get_value((2, 1)), None | Some(Data::Empty)));
    }

    #[test]
    fn comparison_xlsx_steps_delta() {
        use calamine::{Data, Reader, Xlsx, open_workbook_from_rs};
        use std::io::Cursor;
        // A = baseline(idx0), B(idx1), C(idx2).
        // 스텝 이름을 알파벳순으로 둬 union sort 후 행 인덱스를 고정한다.
        let mut a = report_with_steps(vec![
            step("b_align", 1, 100),      // A·C에 있고 B엔 없음 → 정렬 테스트
            step("c_candabsent", 1, 100), // A·B에 있고 C엔 없음 → candidate-absent
            step("d_newbase0", 1, 0),     // A에 p95=0(present-but-zero), C는 >0
        ]);
        a.run.id = "A".into();
        let mut b = report_with_steps(vec![step("c_candabsent", 1, 100)]);
        b.run.id = "B".into();
        let mut c = report_with_steps(vec![
            step("a_absentbase", 1, 80), // C에만 있음(A 없음) → absent-baseline
            step("b_align", 1, 200),
            step("d_newbase0", 1, 50),
        ]);
        c.run.id = "C".into();
        let bytes = comparison_to_xlsx(&[a, b, c], 0);
        let mut wb: Xlsx<Cursor<Vec<u8>>> = open_workbook_from_rs(Cursor::new(bytes)).unwrap();
        let st = wb.worksheet_range("Steps").unwrap();
        // 열: step_id=0, A=1, B=2, C=3; delta_start = 1+3 = 4 → Δ%B=4, Δ%C=5.
        // 행(union sort): a_absentbase=1, b_align=2, c_candabsent=3, d_newbase0=4.
        let blank = |v: Option<&Data>| matches!(v, None | Some(Data::Empty));

        // row1 a_absentbase: A 없음·C=80, base=None → Δ 둘 다 블랭크
        // (unwrap_or(0.0)였다면 Δ%C가 "▲ 신규" → 이 단언이 회귀 가드).
        assert!(blank(st.get_value((1, 1))));
        assert_eq!(st.get_value((1, 3)), Some(&Data::Float(80.0)));
        assert!(blank(st.get_value((1, 4))));
        assert!(blank(st.get_value((1, 5))));

        // row2 b_align: A=100·B 없음·C=200 → 정렬: Δ%B(4) 블랭크, Δ%C(5)="▲ +100.0%"
        // (B의 블랭크가 C의 Δ를 col4로 당기지 않음 = Finding 2 가드).
        assert_eq!(st.get_value((2, 1)), Some(&Data::Float(100.0)));
        assert!(blank(st.get_value((2, 2))));
        assert_eq!(st.get_value((2, 3)), Some(&Data::Float(200.0)));
        assert!(blank(st.get_value((2, 4))));
        assert_eq!(
            st.get_value((2, 5)),
            Some(&Data::String("▲ +100.0%".into()))
        );

        // row3 c_candabsent: A=100·B=100·C 없음 → C 값 셀·Δ%C 블랭크.
        assert!(blank(st.get_value((3, 3))));
        assert!(blank(st.get_value((3, 5))));

        // row4 d_newbase0: A=0(present)·C=50 → present-but-zero → Δ%C="▲ 신규"
        // (row1 absent=블랭크와 대조: present-but-zero만 "신규").
        assert_eq!(st.get_value((4, 1)), Some(&Data::Float(0.0)));
        assert_eq!(st.get_value((4, 5)), Some(&Data::String("▲ 신규".into())));
    }

    fn basis_block(
        selected: crate::steady::Basis,
        state: crate::steady::BasisState,
        window: Option<crate::steady::BasisWindow>,
    ) -> crate::steady::BasisBlock {
        crate::steady::BasisBlock {
            selected,
            default: crate::steady::Basis::Steady,
            state,
            config: crate::steady::SteadyConfig {
                ramp_seconds: 30,
                hold_seconds: 270,
                discard_seconds: 5,
                target: None,
            },
            window,
            t0_estimated: false,
            dropped_whole_run: false,
            other: None,
        }
    }

    /// 시작 줄 · 흐름 줄 · 요청 줄(스텝 둘을 합침) 순서의 세 줄, 구간 둘(`from` 없음 → 「마감」,
    /// 「마감」 → 이름 없음).
    fn mix_report_sample() -> ReportJson {
        use crate::request_mix::report::{MixReport, MixRow, MixSegment, MixSegmentRow};
        use crate::request_mix::{SnapshotPoint, SnapshotRow, SnapshotStep};
        let step_ref = |id: &str, name: &str| SnapshotStep {
            id: id.into(),
            name: name.into(),
        };
        let point = |name: &str, at_seconds: u32| SnapshotPoint {
            name: name.into(),
            at_seconds,
            targets: vec![1.0, 1.0, 10.0],
            actual: vec![1.0, 1.0, 10.0],
            starts: vec![1.0, 1.0, 10.0],
        };
        let row =
            |row: SnapshotRow, sent: u64, errors: Option<u64>, stats: Option<(u64, u64, u64)>| {
                MixRow {
                    row,
                    target: 200.0004,
                    planned: 199.0,
                    started: sent,
                    sent,
                    errors,
                    stats: stats.map(|(a, b, c)| lat_stats(a, b, c)),
                    seconds: Vec::new(),
                }
            };
        let cell = |target: f64,
                    planned: f64,
                    sent: Option<u64>,
                    errors: Option<u64>,
                    p95_us: Option<u64>| MixSegmentRow {
            target,
            planned,
            sent,
            errors,
            p95_us,
            // 60초 칸의 값만 걸린 것으로 표시한다.
            capped: p95_us == Some(60_000_000),
        };
        let segment =
            |from: Option<u32>, to: u32, start: u32, rows: Vec<MixSegmentRow>| MixSegment {
                from,
                to: Some(to),
                start_seconds: start,
                end_seconds: start + 10,
                rows,
            };
        let mut r = report_with_steps(vec![step("a", 10, 50)]);
        r.run.profile = serde_json::json!({"request_mix": {"rows": [
            {"start": true},
            {"flow": "보기만"},
            {"steps": [
                {"id": "a", "url": "GET http://x/odds?v=${V}"},
                {"id": "b", "url": "GET http://x/other"}
            ]}
        ]}});
        r.request_mix = Some(MixReport {
            flows: vec![Some("보기만".into())],
            points: vec![point("마감", 10), point("", 20)],
            length_seconds: 20,
            repeat: 1,
            started_at_ms: Some(0),
            rows: vec![
                row(SnapshotRow::Start(true), 8, None, None),
                row(SnapshotRow::Flow(0), 12, None, None),
                row(
                    SnapshotRow::Steps(vec![step_ref("a", "=odds"), step_ref("b", "둘째")]),
                    97,
                    Some(3),
                    Some((1, 2, 3)),
                ),
            ],
            segments: vec![
                segment(
                    None,
                    0,
                    0,
                    vec![
                        cell(4.0, 4.0, Some(4), None, None),
                        cell(5.0, 5.0, None, None, None),
                        cell(100.12345, 99.5, Some(97), Some(3), Some(1_500)),
                    ],
                ),
                segment(
                    Some(0),
                    1,
                    10,
                    vec![
                        cell(6.0, 6.0, Some(4), None, None),
                        cell(7.0, 7.0, None, None, None),
                        cell(0.0, 0.0, Some(7), Some(3), Some(60_000_000)),
                    ],
                ),
            ],
        });
        r
    }

    #[test]
    fn request_mix_csv_rows() {
        assert!(report_to_request_mix_csv(&report_with_steps(vec![])).is_none());
        let r = mix_report_sample();
        let csv = String::from_utf8(report_to_request_mix_csv(&r).unwrap()).unwrap();
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(
            lines,
            vec![
                "request,segment,start_s,end_s,target,planned,sent,errors,p95_ms,capped",
                "'=odds 외 1개,시작 → 마감,0,10,100.123,99.5,97,3,1.500,false",
                "'=odds 외 1개,마감 → 시점 2,10,20,0,0,7,3,60000.000,true",
                "시나리오 시작 (시작 횟수),시작 → 마감,0,10,4,4,4,,,",
                "시나리오 시작 (시작 횟수),마감 → 시점 2,10,20,6,6,4,,,",
                "보기만 (시작 횟수),시작 → 마감,0,10,5,5,,,,",
                "보기만 (시작 횟수),마감 → 시점 2,10,20,7,7,,,,",
            ]
        );
        let with = with_basis(r, crate::latency_basis::LatencyBasis::Body);
        let csv = String::from_utf8(report_to_request_mix_csv(&with).unwrap()).unwrap();
        assert!(csv.ends_with("\n\nlatency_basis,body\n"), "{csv}");
    }

    #[test]
    fn request_mix_sheets() {
        use calamine::{Data, Reader};
        let text = |s: &str| Data::String(s.into());
        let mut r = mix_report_sample();
        r.stair = Some(saturated_sample());
        let other = report_with_steps(vec![]);
        let mut wb = read_xlsx(report_to_xlsx(&r, Some(&other)));
        assert_eq!(
            wb.sheet_names(),
            vec![
                "Summary",
                "Steps",
                "Windows",
                "Status",
                "Stairs",
                "Request mix",
                "Request mix segments",
                "Other basis"
            ]
        );
        let ws = wb.worksheet_range("Request mix").unwrap();
        let head = [
            "request", "url", "target", "planned", "started", "sent", "errors", "mean_ms",
            "p50_ms", "p95_ms", "p99_ms", "capped",
        ];
        for (c, h) in head.iter().enumerate() {
            assert_eq!(cell(&ws, 0, c as u32), Some(&text(h)));
        }
        // 글자 칸은 수식으로 읽히지 않으므로 `'`를 붙이지 않는다.
        assert_eq!(cell(&ws, 1, 0), Some(&text("=odds 외 1개")));
        assert_eq!(cell(&ws, 1, 1), Some(&text("GET /odds?…")));
        let numbers = [200.0, 199.0, 97.0, 97.0, 3.0, 1.0, 1.0, 2.0, 3.0];
        for (i, v) in numbers.iter().enumerate() {
            assert_eq!(cell(&ws, 1, 2 + i as u32), Some(&Data::Float(*v)), "{i}");
        }
        assert_eq!(cell(&ws, 1, 11), Some(&Data::Bool(false)));
        for (r, name, started) in [
            (2, "시나리오 시작 (시작 횟수)", 8.0),
            (3, "보기만 (시작 횟수)", 12.0),
        ] {
            assert_eq!(cell(&ws, r, 0), Some(&text(name)));
            assert!(is_blank(cell(&ws, r, 1)));
            assert_eq!(cell(&ws, r, 4), Some(&Data::Float(started)));
            assert_eq!(cell(&ws, r, 5), Some(&Data::Float(started)));
            for c in 6..12 {
                assert!(is_blank(cell(&ws, r, c)), "{r},{c}");
            }
        }

        let ws = wb.worksheet_range("Request mix segments").unwrap();
        assert_eq!(cell(&ws, 0, 8), Some(&text("p95_ms")));
        assert_eq!(cell(&ws, 0, 9), Some(&text("capped")));
        assert_eq!(cell(&ws, 1, 1), Some(&text("시작 → 마감")));
        assert_eq!(cell(&ws, 1, 4), Some(&Data::Float(100.123)));
        assert_eq!(cell(&ws, 1, 8), Some(&Data::Float(1.5)));
        assert_eq!(cell(&ws, 1, 9), Some(&Data::Bool(false)));
        assert_eq!(cell(&ws, 2, 9), Some(&Data::Bool(true)));
        assert_eq!(cell(&ws, 3, 6), Some(&Data::Float(4.0)));
        assert!(is_blank(cell(&ws, 3, 9)));
        assert_eq!(ws.height(), 7);

        let mix = r.request_mix.as_mut().unwrap();
        mix.rows[2].stats.as_mut().unwrap().capped = true;
        let mut wb = read_xlsx(report_to_xlsx(&r, None));
        let ws = wb.worksheet_range("Request mix").unwrap();
        assert_eq!(cell(&ws, 1, 11), Some(&Data::Bool(true)));

        r.request_mix = None;
        r.stair = None;
        let wb = read_xlsx(report_to_xlsx(&r, None));
        assert_eq!(
            wb.sheet_names(),
            vec!["Summary", "Steps", "Windows", "Status"]
        );
    }

    /// `mix_report_sample`의 줄을 바꾼다. 이름과 저장된 주소(빈 글자 = 설정에 주소가 없음)로 요청 줄을
    /// 만들고, 그 뒤에 `flows`의 흐름 줄을 둔다.
    fn mix_report_named(requests: &[(&str, &str)], flows: &[&str]) -> ReportJson {
        use crate::request_mix::SnapshotStep;
        let mut r = mix_report_sample();
        let mix = r.request_mix.as_mut().unwrap();
        let line = |row: SnapshotRow, like: &crate::request_mix::report::MixRow| {
            crate::request_mix::report::MixRow {
                row,
                ..like.clone()
            }
        };
        let (flow_line, request_line) = (mix.rows[1].clone(), mix.rows[2].clone());
        mix.rows = requests
            .iter()
            .map(|(name, _)| {
                let step = SnapshotStep {
                    id: "a".into(),
                    name: (*name).into(),
                };
                line(SnapshotRow::Steps(vec![step]), &request_line)
            })
            .chain((0..flows.len()).map(|f| line(SnapshotRow::Flow(f), &flow_line)))
            .collect();
        mix.flows = flows.iter().map(|f| Some((*f).to_string())).collect();
        mix.segments.truncate(1);
        let cell = mix.segments[0].rows[2].clone();
        mix.segments[0].rows = vec![cell; mix.rows.len()];
        let rows: Vec<serde_json::Value> = requests
            .iter()
            .map(|(_, url)| {
                let mut step = serde_json::json!({ "id": "a" });
                if !url.is_empty() {
                    step["url"] = (*url).into();
                }
                serde_json::json!({ "steps": [step] })
            })
            .chain(flows.iter().map(|f| serde_json::json!({ "flow": f })))
            .collect();
        r.run.profile = serde_json::json!({ "request_mix": { "rows": rows } });
        r
    }

    /// 두 시트와 CSV의 `request` 칸. 셋이 같고 줄마다 다른지도 본다(CSV의 수식 막기 `'`는 뗀다).
    fn mix_request_cells(r: &ReportJson) -> Vec<String> {
        use calamine::Reader;
        let mut wb = read_xlsx(report_to_xlsx(r, None));
        let mut sheet = |name: &str| -> Vec<String> {
            let ws = wb.worksheet_range(name).unwrap();
            ws.rows().skip(1).map(|row| row[0].to_string()).collect()
        };
        let whole = sheet("Request mix");
        assert_eq!(sheet("Request mix segments"), whole);
        let csv = report_to_request_mix_csv(r).unwrap();
        let csv: Vec<String> = csv::Reader::from_reader(csv.as_slice())
            .records()
            .map(|line| line.unwrap()[0].to_string())
            .collect();
        for cells in [&whole, &csv] {
            let distinct: std::collections::HashSet<&String> = cells.iter().collect();
            assert_eq!(distinct.len(), cells.len(), "{cells:?}");
        }
        let guarded: Vec<String> = whole.iter().map(|s| csv_text(s).into_owned()).collect();
        assert_eq!(csv, guarded);
        whole
    }

    #[test]
    fn requests_with_the_same_name_carry_their_address() {
        let r = mix_report_named(
            &[
                ("조회", "GET https://h/a"),
                ("상세", "GET https://h/c"),
                ("조회", "GET https://h/b"),
            ],
            &[],
        );
        assert_eq!(
            mix_request_cells(&r),
            ["조회 (GET /a)", "상세", "조회 (GET /b)"]
        );
    }

    #[test]
    fn requests_still_alike_are_numbered() {
        // 가린 주소가 같다.
        let r = mix_report_named(
            &[
                ("조회", "GET https://h/a?type=a"),
                ("조회", "GET https://h/a?type=b"),
                ("조회", "GET https://h/a?type=c"),
            ],
            &[],
        );
        assert_eq!(
            mix_request_cells(&r),
            [
                "조회 (GET /a?…)",
                "조회 (GET /a?…) 2번째",
                "조회 (GET /a?…) 3번째"
            ]
        );
        // 주소가 없다. 이름이 같은 흐름은 「 (시작 횟수)」 앞에 번호가 온다.
        let r = mix_report_named(&[("조회", ""), ("조회", "")], &["보기만", "보기만"]);
        assert_eq!(
            mix_request_cells(&r),
            [
                "조회",
                "조회 2번째",
                "보기만 (시작 횟수)",
                "보기만 2번째 (시작 횟수)"
            ]
        );
    }

    #[test]
    fn two_hundred_alike_requests_are_numbered_in_order() {
        let r = mix_report_named(&[("새 요청", "GET /a"); 200], &[]);
        let cells = mix_request_cells(&r);
        assert_eq!(cells[0], "새 요청 (GET /a)");
        for (i, cell) in cells.iter().enumerate().skip(1) {
            assert_eq!(*cell, format!("새 요청 (GET /a) {}번째", i + 1));
        }
    }

    #[test]
    fn a_name_of_its_own_is_never_changed() {
        // 겹친 줄에 붙인 결과가 다른 줄의 이름과 같아지면 겹친 줄이 비켜 간다.
        let r = mix_report_named(
            &[
                ("조회", "GET https://h/a"),
                ("조회", "GET https://h/b"),
                ("조회 (GET /a)", "GET https://h/c"),
                ("목록", ""),
                ("목록", ""),
                ("목록 2번째", ""),
                ("보기만 (시작 횟수)", "GET https://h/d"),
            ],
            &["보기만"],
        );
        assert_eq!(
            mix_request_cells(&r),
            [
                "조회 (GET /a) 2번째",
                "조회 (GET /b)",
                "조회 (GET /a)",
                "목록",
                "목록 3번째",
                "목록 2번째",
                "보기만 (시작 횟수) (GET /d)",
                "보기만 (시작 횟수)",
            ]
        );
    }

    #[test]
    fn request_cells_differ_after_the_cell_limit_and_the_formula_guard() {
        // CSV에서는 `=a`도 `'=a`로 적힌다.
        let r = mix_report_named(&[("=a", ""), ("'=a", "")], &[]);
        assert_eq!(mix_request_cells(&r), ["=a", "'=a 2번째"]);

        // 칸 한도를 꽉 채운 `=…`와, 거기에 `'`를 붙여 한도를 한 글자 넘긴 이름.
        let full = format!("={}", "a".repeat(32_766));
        let over = format!("'{full}");
        let r = mix_report_named(&[(&full, ""), (&over, "")], &[]);
        assert_eq!(mix_request_cells(&r), [full.as_str(), xlsx_text(&over)]);

        // 한 칸에 들어가는 글자까지 같은 긴 이름.
        let long = "가".repeat(32_767);
        let r = mix_report_named(
            &[(&long, "GET /a"), (&long, "GET /b"), (&long, "GET /b")],
            &[],
        );
        let cells = mix_request_cells(&r);
        for (cell, tail) in cells
            .iter()
            .zip([" (GET /a)", " (GET /b)", " (GET /b) 2번째"])
        {
            assert_eq!(cell.chars().count(), 32_767);
            assert!(cell.ends_with(tail), "{tail}");
        }
    }

    /// XLSX를 이루는 모든 파일(`sharedStrings.xml` 포함)의 풀린 글자.
    fn xlsx_text_of_every_part(bytes: &[u8]) -> String {
        use std::io::Read;
        let u16_at = |at: usize| usize::from(u16::from_le_bytes([bytes[at], bytes[at + 1]]));
        let mut text = String::new();
        for at in 0..bytes.len() - 30 {
            if !bytes[at..].starts_with(b"PK\x03\x04") {
                continue;
            }
            let name = at + 30;
            let data = name + u16_at(at + 26) + u16_at(at + 28);
            text.push_str(std::str::from_utf8(&bytes[name..name + u16_at(at + 26)]).unwrap());
            assert_eq!(u16_at(at + 8), 8, "deflate");
            flate2::read::DeflateDecoder::new(&bytes[data..])
                .read_to_string(&mut text)
                .unwrap();
        }
        text
    }

    #[test]
    fn exported_files_hold_no_secret_from_the_address() {
        let address = "GET https://user:SECRET@h/a/${T:-SECRET3}/b?token=SECRET2";
        let mut r = mix_report_named(&[("조회", address), ("조회", address)], &[]);
        r.stair = Some(saturated_sample());
        let other = report_with_steps(vec![]);
        let xlsx = xlsx_text_of_every_part(&report_to_xlsx(&r, Some(&other)));
        let csv = String::from_utf8(report_to_request_mix_csv(&r).unwrap()).unwrap();
        assert!(xlsx.contains("xl/sharedStrings.xml"));
        for (file, text) in [("xlsx", &xlsx), ("csv", &csv)] {
            let leak: Option<String> = text
                .find("SECRET")
                .map(|at| text[at..].chars().take(30).collect());
            assert_eq!(leak, None, "{file}");
            assert!(text.contains("조회 (GET /a/${T}/b?…) 2번째"), "{file}");
        }
    }

    fn read_xlsx(bytes: Vec<u8>) -> calamine::Xlsx<std::io::Cursor<Vec<u8>>> {
        use calamine::open_workbook_from_rs;
        open_workbook_from_rs(std::io::Cursor::new(bytes)).unwrap()
    }

    fn is_blank(v: Option<&calamine::Data>) -> bool {
        matches!(v, None | Some(calamine::Data::Empty))
    }

    #[test]
    fn xlsx_summary_has_basis_rows() {
        use crate::steady::{Basis, BasisState, BasisWindow};
        use calamine::{Data, Reader};
        let mut r = report_with_steps(vec![step("a", 10, 50)]);
        r.basis = Some(basis_block(
            Basis::Steady,
            BasisState::Measured,
            Some(BasisWindow {
                start_ms: 1_000_000,
                end_ms: 1_265_000,
                measured_seconds: 265,
            }),
        ));
        let mut wb = read_xlsx(report_to_xlsx(&r, None));
        let ws = wb.worksheet_range("Summary").unwrap();
        assert_eq!(ws.get_value((15, 0)), Some(&Data::String("basis".into())));
        assert_eq!(ws.get_value((15, 1)), Some(&Data::String("steady".into())));
        assert_eq!(
            ws.get_value((16, 0)),
            Some(&Data::String("basis_default".into()))
        );
        assert_eq!(ws.get_value((16, 1)), Some(&Data::String("steady".into())));
        assert_eq!(
            ws.get_value((17, 0)),
            Some(&Data::String("basis_state".into()))
        );
        assert_eq!(
            ws.get_value((17, 1)),
            Some(&Data::String("measured".into()))
        );
        let keys = [
            (18, "basis_ramp_seconds", 30.0),
            (19, "basis_discard_seconds", 5.0),
            (20, "basis_window_start_ms", 1_000_000.0),
            (21, "basis_window_end_ms", 1_265_000.0),
            (22, "basis_measured_seconds", 265.0),
        ];
        for (row, key, v) in keys {
            assert_eq!(ws.get_value((row, 0)), Some(&Data::String(key.into())));
            assert_eq!(ws.get_value((row, 1)), Some(&Data::Float(v)), "{key}");
        }
        assert_eq!(
            ws.get_value((23, 0)),
            Some(&Data::String("latency_sample".into()))
        );
        assert_eq!(ws.get_value((23, 1)), Some(&Data::String("all".into())));
        assert!(is_blank(ws.get_value((24, 0))));
    }

    #[test]
    fn xlsx_other_basis_sheet_holds_other_summary_and_steps() {
        use crate::steady::{Basis, BasisState};
        use calamine::{Data, Reader};
        let mut first = report_with_steps(vec![step("a", 10, 50)]);
        first.summary.count = 100;
        first.basis = Some(basis_block(Basis::Steady, BasisState::Measured, None));
        let mut other = report_with_steps(vec![step("a", 77, 90)]);
        other.summary.count = 300;
        other.summary.stats = Some(lat_stats(45, 90, 90));
        other.basis = Some(basis_block(Basis::Whole, BasisState::Measured, None));
        let mut wb = read_xlsx(report_to_xlsx(&first, Some(&other)));
        let ob = wb.worksheet_range("Other basis").unwrap();
        assert_eq!(ob.get_value((0, 0)), Some(&Data::String("basis".into())));
        assert_eq!(ob.get_value((0, 1)), Some(&Data::String("whole".into())));
        assert_eq!(ob.get_value((1, 0)), Some(&Data::String("count".into())));
        assert_eq!(ob.get_value((1, 1)), Some(&Data::Float(300.0)));
        assert_eq!(ob.get_value((7, 0)), Some(&Data::String("p95_ms".into())));
        assert_eq!(ob.get_value((7, 1)), Some(&Data::Float(90.0)));
        assert_eq!(ob.get_value((15, 0)), Some(&Data::String("step_id".into())));
        assert_eq!(ob.get_value((16, 0)), Some(&Data::String("a".into())));
        assert_eq!(ob.get_value((16, 1)), Some(&Data::Float(77.0)));
        let steps = wb.worksheet_range("Steps").unwrap();
        assert_eq!(steps.get_value((1, 1)), Some(&Data::Float(10.0)));
        assert_ne!(steps.get_value((1, 1)), ob.get_value((16, 1)));
        let summary = wb.worksheet_range("Summary").unwrap();
        assert_eq!(summary.get_value((0, 1)), Some(&Data::Float(100.0)));
        assert_ne!(summary.get_value((0, 1)), ob.get_value((1, 1)));
    }

    #[test]
    fn xlsx_without_other_basis_has_no_other_sheet() {
        use crate::steady::{Basis, BasisState};
        use calamine::{Data, Reader};
        let mut r = report_with_steps(vec![step("a", 10, 50)]);
        r.basis = Some(basis_block(Basis::Whole, BasisState::NotReached, None));
        let mut wb = read_xlsx(report_to_xlsx(&r, None));
        assert!(!wb.sheet_names().iter().any(|n| n == "Other basis"));
        let ws = wb.worksheet_range("Summary").unwrap();
        assert_eq!(ws.get_value((15, 1)), Some(&Data::String("whole".into())));
        assert_eq!(
            ws.get_value((17, 1)),
            Some(&Data::String("not_reached".into()))
        );
        assert_eq!(
            ws.get_value((20, 0)),
            Some(&Data::String("latency_sample".into()))
        );
        assert_eq!(ws.get_value((20, 1)), Some(&Data::String("all".into())));
        assert!(is_blank(ws.get_value((21, 0))));
    }

    #[test]
    fn xlsx_without_basis_is_unchanged() {
        use calamine::{Data, Reader};
        let r = report_with_steps(vec![step("a", 10, 50)]);
        let mut wb = read_xlsx(report_to_xlsx(&r, None));
        assert_eq!(
            wb.sheet_names(),
            vec!["Summary", "Steps", "Windows", "Status"]
        );
        let ws = wb.worksheet_range("Summary").unwrap();
        assert_eq!(
            ws.get_value((15, 0)),
            Some(&Data::String("latency_sample".into()))
        );
        assert_eq!(ws.get_value((15, 1)), Some(&Data::String("all".into())));
        assert!(is_blank(ws.get_value((16, 0))));
    }

    #[test]
    fn comparison_exports_mark_basis_per_run() {
        use crate::steady::{Basis, BasisState};
        use calamine::{Data, Reader};
        let mut a = report_with_steps(vec![step("a", 1, 10)]);
        a.run.id = "A".into();
        a.basis = Some(basis_block(Basis::Steady, BasisState::Measured, None));
        let mut b = report_with_steps(vec![step("a", 1, 10)]);
        b.run.id = "B".into();
        let reports = [a, b];
        let csv = String::from_utf8(comparison_to_csv(&reports, 0)).unwrap();
        assert_eq!(csv.lines().last().unwrap(), "basis,steady,whole,");
        assert_eq!(
            csv.lines().count(),
            2 + SUMMARY_METRICS.len() + STEP_METRICS.len()
        );
        let mut wb = read_xlsx(comparison_to_xlsx(&reports, 0));
        let runs = wb.worksheet_range("Runs").unwrap();
        assert_eq!(runs.get_value((0, 6)), Some(&Data::String("basis".into())));
        assert_eq!(runs.get_value((1, 6)), Some(&Data::String("steady".into())));
        assert_eq!(runs.get_value((2, 6)), Some(&Data::String("whole".into())));
    }

    #[test]
    fn comparison_exports_unchanged_without_basis() {
        use calamine::{Data, Reader};
        let mut a = report_with_steps(vec![step("a", 1, 10)]);
        a.run.id = "A".into();
        let mut b = report_with_steps(vec![step("a", 1, 10)]);
        b.run.id = "B".into();
        let reports = [a, b];
        let csv = String::from_utf8(comparison_to_csv(&reports, 0)).unwrap();
        assert_eq!(
            csv.lines().count(),
            1 + SUMMARY_METRICS.len() + STEP_METRICS.len()
        );
        let mut wb = read_xlsx(comparison_to_xlsx(&reports, 0));
        let runs = wb.worksheet_range("Runs").unwrap();
        assert_eq!(
            runs.get_value((0, 6)),
            Some(&Data::String("latency_sample".into()))
        );
        assert!(is_blank(runs.get_value((0, 7))));
    }

    #[test]
    fn format_pct_mirrors_ui() {
        assert_eq!(format_pct(0.5), "+50.0%");
        assert_eq!(format_pct(-0.029), "-2.9%");
        assert_eq!(format_pct(0.0), "+0.0%");
        assert_eq!(format_pct(1.0), "+100.0%");
    }

    #[test]
    fn delta_cell_text_mirrors_deltachip() {
        use Polarity::*;
        // 일반 pct + 글리프
        assert_eq!(
            delta_cell_text(
                &Delta {
                    pct: Some(0.5),
                    polarity: Bad,
                    capped: false,
                },
                150.0
            ),
            "▲ +50.0%"
        );
        assert_eq!(
            delta_cell_text(
                &Delta {
                    pct: Some(-0.182),
                    polarity: Good,
                    capped: false,
                },
                9.0
            ),
            "▼ -18.2%"
        );
        // 글리프는 값이 움직인 방향(pct 부호) — 색(극성)과 무관. rps-like: 떨어졌는데 나쁨 → ▼.
        assert_eq!(
            delta_cell_text(
                &Delta {
                    pct: Some(-0.238),
                    polarity: Bad,
                    capped: false,
                },
                27.1
            ),
            "▼ -23.8%"
        );
        assert_eq!(
            delta_cell_text(
                &Delta {
                    pct: Some(0.1),
                    polarity: Good,
                    capped: false,
                },
                39.0
            ),
            "▲ +10.0%"
        );
        // 동률(val==base) → Neutral, 글리프 없음
        assert_eq!(
            delta_cell_text(
                &Delta {
                    pct: Some(0.0),
                    polarity: Neutral,
                    capped: false,
                },
                100.0
            ),
            "+0.0%"
        );
        // base=0 → "신규"/"동일" (골든 fixture 미커버 분기 — spec §5.1 nit)
        assert_eq!(
            delta_cell_text(
                &Delta {
                    pct: None,
                    polarity: Good,
                    capped: false,
                },
                9.0
            ),
            "▲ 신규"
        );
        assert_eq!(
            delta_cell_text(
                &Delta {
                    pct: None,
                    polarity: Bad,
                    capped: false,
                },
                5.0
            ),
            "▲ 신규"
        );
        assert_eq!(
            delta_cell_text(
                &Delta {
                    pct: None,
                    polarity: Neutral,
                    capped: false,
                },
                0.0
            ),
            "동일"
        );
    }

    #[test]
    fn delta_cell_text_capped() {
        use Polarity::*;
        let d = |polarity| Delta {
            pct: None,
            polarity,
            capped: true,
        };
        // 60초 칸 변화율: 「신규」·「동일」이 아니라 「—」(값은 보지 않는다).
        assert_eq!(delta_cell_text(&d(Bad), 60000.0), "▲ —");
        assert_eq!(delta_cell_text(&d(Good), 0.0), "▼ —");
        assert_eq!(delta_cell_text(&d(Neutral), 60000.0), "—");
        // 잘림이 pct 갈래보다 먼저다.
        let with_pct = Delta {
            pct: Some(0.5),
            polarity: Bad,
            capped: true,
        };
        assert_eq!(delta_cell_text(&with_pct, 1.0), "▲ —");
    }

    fn insight(kind: &str, severity: &str) -> crate::insights::Insight {
        crate::insights::Insight {
            kind: kind.into(),
            severity: severity.into(),
            step_id: None,
            metric: None,
            value: None,
            pct: None,
            count: None,
            status_class: None,
            window_seconds: None,
            recommended: None,
            cause: None,
            recommended_workers: None,
            onset_second: None,
            achieved_per_sec: None,
            target_per_sec: None,
            runner_up_ms: None,
            error_kind: None,
            typical_in_flight: None,
            max_in_flight: None,
            drop_seconds: None,
            measured_seconds: None,
            attempted_per_sec: None,
            sent_ratio: None,
        }
    }

    #[test]
    fn report_insights_csv_header_and_rows() {
        let mut r = report_with_steps(vec![step("a", 10, 50)]);
        r.insights = vec![crate::insights::Insight {
            step_id: Some("a".into()),
            metric: Some("p95_ms".into()),
            value: Some(50.0),
            ..insight("slowest_step", "info")
        }];
        let csv = String::from_utf8(report_to_insights_csv(&r)).unwrap();
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(
            lines[0],
            "kind,severity,step_id,metric,value,pct,count,status_class,window_seconds,recommended,cause,recommended_workers,onset_second,achieved_per_sec,target_per_sec,runner_up_ms,error_kind,typical_in_flight,max_in_flight,drop_seconds,measured_seconds,attempted_per_sec,sent_ratio"
        );
        assert_eq!(lines.len(), 2); // header + 1 insight
        assert!(lines[1].starts_with("slowest_step,info,a,p95_ms,50,,,,,,,,"));
    }

    #[test]
    fn report_insights_csv_empty_is_header_only() {
        let r = report_with_steps(vec![step("a", 1, 1)]); // insights: vec![]
        let csv = String::from_utf8(report_to_insights_csv(&r)).unwrap();
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines.len(), 1); // header only, never 0-byte
        assert!(lines[0].starts_with("kind,severity,"));
    }

    #[test]
    fn insight_columns_are_single_source() {
        // 단일 CSV 헤더 ≡ INSIGHT_COLUMNS (parity, R5).
        let r = {
            let mut r = report_with_steps(vec![step("a", 1, 1)]);
            r.insights = vec![insight("slo_pass", "info")];
            r
        };
        let csv = String::from_utf8(report_to_insights_csv(&r)).unwrap();
        let csv_header: Vec<&str> = csv.lines().next().unwrap().split(',').collect();
        assert_eq!(csv_header, INSIGHT_COLUMNS.to_vec());
    }

    #[test]
    fn insight_error_kind_column_round_trips() {
        // E2: 17번째 열 `error_kind`. Some이면 셀에 kind 문자열, None이면 빈 셀.
        // error_kind는 17번째 열(인덱스 16)이고, 이제 마지막 열은 `sent_ratio`다.
        assert_eq!(
            INSIGHT_COLUMNS.len(),
            23,
            "도착률 2열을 더해 21→23이어야 한다"
        );
        assert_eq!(INSIGHT_COLUMNS[16], "error_kind");
        assert_eq!(*INSIGHT_COLUMNS.last().expect("non-empty"), "sent_ratio");

        let mut ins = insight("midrun_error_onset", "critical");
        ins.error_kind = Some("connection_reset".to_string());
        let cells = insight_csv_cells(&ins);
        assert_eq!(cells.len(), 23);
        assert_eq!(cells[16], "connection_reset");

        let bare = insight("slo_pass", "info");
        let bare_cells = insight_csv_cells(&bare);
        assert_eq!(bare_cells.len(), 23);
        assert_eq!(bare_cells[16], "", "None → 빈 문자열");
    }

    #[test]
    fn insight_error_kind_cell_is_guarded() {
        // 지금 이 칸에는 `insights.rs`가 고른 고정 글자만 온다. 다른 글자가 오더라도
        // 수식으로 시작하면 `'`를 붙인다(옆 `step_id` 칸과 같은 규칙).
        let mut ins = insight("midrun_error_onset", "critical");
        ins.error_kind = Some("=HYPERLINK(\"http://x\")".to_string());
        assert_eq!(insight_csv_cells(&ins)[16], "'=HYPERLINK(\"http://x\")");

        let mut r = report_with_steps(vec![]);
        r.insights = vec![ins];
        let single = String::from_utf8(report_to_insights_csv(&r)).unwrap();
        assert!(
            single.contains(",\"'=HYPERLINK(\"\"http://x\"\")\","),
            "{single}"
        );
        let compare = String::from_utf8(comparison_to_insights_csv(&[r])).unwrap();
        assert!(
            compare.contains(",\"'=HYPERLINK(\"\"http://x\"\")\","),
            "{compare}"
        );
    }

    fn stall_insight() -> crate::insights::Insight {
        crate::insights::Insight {
            cause: Some("stall".into()),
            typical_in_flight: Some(14),
            max_in_flight: Some(2500),
            drop_seconds: Some(18),
            measured_seconds: Some(60),
            ..insight("load_gen_saturated", "warning")
        }
    }

    #[test]
    fn insight_stall_columns_round_trip() {
        use calamine::{Data, Reader, Xlsx, open_workbook_from_rs};
        use std::io::Cursor;
        let stall = stall_insight();
        let slots = insight("load_gen_saturated", "warning");
        let cells = insight_csv_cells(&stall);
        assert_eq!(cells.len(), 23);
        assert_eq!(&cells[17..=20], ["14", "2500", "18", "60"]);
        let bare = insight_csv_cells(&slots);
        assert_eq!(&bare[17..=20], ["", "", "", ""]);

        let names = [
            "typical_in_flight",
            "max_in_flight",
            "drop_seconds",
            "measured_seconds",
        ];
        let vals = [14.0, 2500.0, 18.0, 60.0];

        // 단일 XLSX
        let mut r = report_with_steps(vec![step("a", 10, 50)]);
        r.insights = vec![stall.clone(), slots.clone()];
        let mut wb: Xlsx<Cursor<Vec<u8>>> =
            open_workbook_from_rs(Cursor::new(report_to_xlsx(&r, None))).unwrap();
        let ws = wb.worksheet_range("Insights").expect("Insights sheet");
        for i in 0..4u32 {
            let c = 17 + i;
            assert_eq!(
                ws.get_value((0, c)),
                Some(&Data::String(names[i as usize].into()))
            );
            assert_eq!(ws.get_value((1, c)), Some(&Data::Float(vals[i as usize])));
            assert!(matches!(ws.get_value((2, c)), None | Some(Data::Empty)));
        }

        // 비교 XLSX (run_id 열 뒤로 한 칸)
        let mut a = report_with_steps(vec![step("s", 1, 100)]);
        a.run.id = "A".into();
        a.insights = vec![stall.clone(), slots.clone()];
        let mut b = report_with_steps(vec![step("s", 1, 50)]);
        b.run.id = "B".into();
        let pair = [a, b];
        let mut wb: Xlsx<Cursor<Vec<u8>>> =
            open_workbook_from_rs(Cursor::new(comparison_to_xlsx(&pair, 0))).unwrap();
        let ws = wb.worksheet_range("Insights").expect("Insights sheet");
        for i in 0..4u32 {
            let c = 18 + i;
            assert_eq!(
                ws.get_value((0, c)),
                Some(&Data::String(names[i as usize].into()))
            );
            assert_eq!(ws.get_value((1, c)), Some(&Data::Float(vals[i as usize])));
            assert!(matches!(ws.get_value((2, c)), None | Some(Data::Empty)));
        }

        // 비교 CSV
        let csv = String::from_utf8(comparison_to_insights_csv(&pair)).unwrap();
        let lines: Vec<&str> = csv.lines().collect();
        assert!(lines[1].ends_with(",14,2500,18,60,,"), "{}", lines[1]);
        assert!(
            lines[2].ends_with("warning,,,,,,,,,,,,,,,,,,,,,"),
            "{}",
            lines[2]
        );
    }

    #[test]
    fn insight_rate_columns_round_trip() {
        use calamine::{Data, Reader, Xlsx, open_workbook_from_rs};
        use std::io::Cursor;
        let filled = crate::insights::Insight {
            attempted_per_sec: Some(287.25),
            sent_ratio: Some(0.75),
            ..insight("load_gen_saturated", "warning")
        };
        let blank = insight("load_gen_saturated", "warning");
        assert_eq!(&insight_csv_cells(&filled)[21..], ["287.25", "0.75"]);
        assert_eq!(&insight_csv_cells(&blank)[21..], ["", ""]);

        let mut a = report_with_steps(vec![step("a", 10, 50)]);
        a.run.id = "A".into();
        a.insights = vec![filled, blank];
        let mut b = report_with_steps(vec![step("a", 1, 50)]);
        b.run.id = "B".into();
        let single_xlsx = report_to_xlsx(&a, None);
        let single_csv = String::from_utf8(report_to_insights_csv(&a)).unwrap();
        let pair = [a, b];
        let compare_xlsx = comparison_to_xlsx(&pair, 0);
        let compare_csv = String::from_utf8(comparison_to_insights_csv(&pair)).unwrap();

        // (바이트, 22번째 칸의 열 번호): 비교 표면은 run_id 열만큼 밀린다.
        for (bytes, first) in [(single_xlsx, 21u32), (compare_xlsx, 22u32)] {
            let mut wb: Xlsx<Cursor<Vec<u8>>> = open_workbook_from_rs(Cursor::new(bytes)).unwrap();
            let ws = wb.worksheet_range("Insights").expect("Insights sheet");
            for (c, name, value) in [
                (first, "attempted_per_sec", 287.25),
                (first + 1, "sent_ratio", 0.75),
            ] {
                assert_eq!(ws.get_value((0, c)), Some(&Data::String(name.into())));
                assert_eq!(ws.get_value((1, c)), Some(&Data::Float(value)));
                assert!(matches!(ws.get_value((2, c)), None | Some(Data::Empty)));
            }
        }

        for (csv, first) in [(single_csv, 21), (compare_csv, 22)] {
            let rows: Vec<Vec<&str>> = csv.lines().map(|l| l.split(',').collect()).collect();
            assert_eq!(rows[0][first..], ["attempted_per_sec", "sent_ratio"]);
            assert_eq!(rows[1][first..], ["287.25", "0.75"]);
            assert_eq!(rows[2][first..], ["", ""]);
        }
    }

    #[test]
    fn comparison_insights_csv_long_format() {
        let mut a = report_with_steps(vec![step("s", 1, 100)]);
        a.run.id = "A".into();
        a.insights = vec![
            crate::insights::Insight {
                step_id: Some("s".into()),
                value: Some(100.0),
                ..insight("slowest_step", "info")
            },
            crate::insights::Insight {
                status_class: Some("5xx".into()),
                pct: Some(0.1),
                count: Some(3),
                ..insight("status_class", "warning")
            },
        ];
        let mut b = report_with_steps(vec![step("s", 1, 50)]);
        b.run.id = "B".into();
        b.insights = vec![]; // B has no insights → contributes no rows

        let csv = String::from_utf8(comparison_to_insights_csv(&[a, b])).unwrap();
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(
            lines[0],
            "run_id,kind,severity,step_id,metric,value,pct,count,status_class,window_seconds,recommended,cause,recommended_workers,onset_second,achieved_per_sec,target_per_sec,runner_up_ms,error_kind,typical_in_flight,max_in_flight,drop_seconds,measured_seconds,attempted_per_sec,sent_ratio"
        );
        assert_eq!(lines.len(), 3); // header + 2 rows (both from A)
        assert!(lines[1].starts_with("A,slowest_step,info,s,"));
        assert!(lines[2].starts_with("A,status_class,warning,,"));
    }

    #[test]
    fn comparison_insights_csv_empty_is_header_only() {
        let mut a = report_with_steps(vec![step("s", 1, 1)]);
        a.run.id = "A".into();
        let mut b = report_with_steps(vec![step("s", 1, 1)]);
        b.run.id = "B".into();
        let csv = String::from_utf8(comparison_to_insights_csv(&[a, b])).unwrap();
        assert_eq!(csv.lines().count(), 1); // header only
    }

    #[test]
    fn comparison_xlsx_has_insights_sheet() {
        use calamine::{Data, Reader, Xlsx, open_workbook_from_rs};
        use std::io::Cursor;
        let mut a = report_with_steps(vec![step("s", 1, 100)]);
        a.run.id = "A".into();
        a.insights = vec![crate::insights::Insight {
            step_id: Some("s".into()),
            value: Some(100.0),
            ..insight("slowest_step", "info")
        }];
        let mut b = report_with_steps(vec![step("s", 1, 50)]);
        b.run.id = "B".into();
        let bytes = comparison_to_xlsx(&[a, b], 0);
        let mut wb: Xlsx<Cursor<Vec<u8>>> = open_workbook_from_rs(Cursor::new(bytes)).unwrap();
        let ws = wb.worksheet_range("Insights").expect("Insights sheet");
        assert_eq!(ws.get_value((0, 0)), Some(&Data::String("run_id".into())));
        assert_eq!(ws.get_value((0, 1)), Some(&Data::String("kind".into())));
        assert_eq!(ws.get_value((1, 0)), Some(&Data::String("A".into())));
        assert_eq!(
            ws.get_value((1, 1)),
            Some(&Data::String("slowest_step".into()))
        );
        // value는 col_offset 1 + value 인덱스 4 = 5
        assert_eq!(ws.get_value((1, 5)), Some(&Data::Float(100.0)));
    }

    fn stair_step(
        index: u32,
        target: u32,
        state: crate::stair::StepState,
        p99_us: u64,
        reasons: Vec<crate::stair::Reason>,
    ) -> crate::stair::StairStep {
        crate::stair::StairStep {
            index,
            target,
            achieved: Some(target as f64),
            launched_rate: Some(target as f64),
            throughput_rps: target as f64,
            p50_us: 4001,
            p95_us: 5000,
            p99_us,
            error_rate: 0.0,
            dropped: Some(0),
            connections_opened: None,
            measured_seconds: 20,
            measure_start_ms: 1_700_000_000_000 + i64::from(index) * 1000,
            measure_end_ms: 1_700_000_020_000 + i64::from(index) * 1000,
            state,
            reasons,
            knee: false,
            slot_limited: false,
            head_p99_ratio: None,
            discard_warning: false,
            partial: None,
        }
    }

    fn stair_report(
        kind: crate::stair::HeadlineKind,
        sat: Option<u32>,
        last: Option<u32>,
        through: Option<u32>,
        hint: bool,
        steps: Vec<crate::stair::StairStep>,
    ) -> crate::stair::StairReport {
        crate::stair::StairReport {
            config: crate::stair::StairConfig {
                targets: steps.iter().map(|s| s.target).collect(),
                hold_seconds: 25,
                ramp_seconds: 1,
                discard_seconds: 5,
                p99_cap_ms: None,
                auto_stop: None,
            },
            steps,
            headline: crate::stair::StairHeadline {
                kind,
                saturated_target: sat,
                last_ok_target: last,
                through_target: through,
                first_fail_hint: hint,
                limit: None,
            },
            knee_target: None,
            spike_targets: vec![],
            max_in_flight: None,
            dropped_total: None,
            dropped_explained: false,
            slot_limited_targets: vec![],
            notes: Default::default(),
            seconds: vec![],
            bands: vec![],
            target_line: vec![],
            auto_stop: None,
        }
    }

    fn saturated_sample() -> crate::stair::StairReport {
        use crate::stair::{HeadlineKind, Reason, ReasonKind, StepState};
        let mut bad = stair_step(
            1,
            200,
            StepState::Saturated,
            1_234_000,
            vec![
                Reason {
                    kind: ReasonKind::Achieved,
                    value: 0.93,
                },
                Reason {
                    kind: ReasonKind::Dropped,
                    value: 12.0,
                },
                Reason {
                    kind: ReasonKind::Errors,
                    value: 0.02,
                },
                Reason {
                    kind: ReasonKind::P99Relative,
                    value: 3.4,
                },
            ],
        );
        bad.achieved = Some(186.0);
        bad.dropped = Some(12);
        bad.error_rate = 0.02;
        // 측정 안 된 계단도 숫자 필드가 채워져 있을 수 있다 — 내보내기는 화면처럼 빈 칸으로.
        let miss = stair_step(2, 300, StepState::NotMeasured, 0, vec![]);
        stair_report(
            HeadlineKind::Saturated,
            Some(200),
            Some(100),
            None,
            false,
            vec![stair_step(0, 100, StepState::Ok, 40_010, vec![]), bad, miss],
        )
    }

    #[test]
    fn stairs_csv_none_for_non_stair() {
        let r = report_with_steps(vec![step("a", 1, 1)]);
        assert!(report_to_stairs_csv(&r).is_none());
    }

    #[test]
    fn stairs_csv_header_and_rows() {
        let mut r = report_with_steps(vec![step("a", 1, 1)]);
        r.stair = Some(saturated_sample());
        let csv = String::from_utf8(report_to_stairs_csv(&r).unwrap()).unwrap();
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines[0], "포화 계단 200 iter/s · 마지막 정상 100 iter/s");
        assert_eq!(lines[1], "");
        assert_eq!(
            lines[2],
            "index,target_per_s,achieved_per_s,throughput_rps,p50_ms,p95_ms,p99_ms,error_rate,dropped,measure_start,measure_end,state,reasons"
        );
        assert_eq!(
            lines[3],
            "0,100,100.00,100.00,4.001,5.000,40.010,0.000000,0,2023-11-14T22:13:20Z,2023-11-14T22:13:40Z,ok,"
        );
        assert_eq!(
            lines[4],
            "1,200,186.00,200.00,4.001,5.000,1234.000,0.020000,12,2023-11-14T22:13:21Z,2023-11-14T22:13:41Z,saturated,달성 93.0% · dropped 12 · 오류 2.0% · p99 3.4×"
        );
        assert_eq!(lines[5], "2,300,,,,,,,,,,not_measured,");
    }

    /// 측정된 계단인데 통과한 요청이 없다(`p99_us == 0`) — 응답 시간 세 칸은 0.000이 아니라 빈 칸.
    /// 나머지 숫자 칸은 그대로 쓴다. 화면 `StairTable`과 같은 규칙(`p99_us > 0` = 표본 있음).
    fn no_sample_stair_report() -> crate::stair::StairReport {
        use crate::stair::{HeadlineKind, StepState};
        let mut empty = stair_step(1, 200, StepState::Ok, 0, vec![]);
        empty.p50_us = 0;
        empty.p95_us = 0;
        empty.error_rate = 1.0;
        stair_report(
            HeadlineKind::Saturated,
            Some(200),
            Some(100),
            None,
            false,
            vec![stair_step(0, 100, StepState::Ok, 40_010, vec![]), empty],
        )
    }

    #[test]
    fn stairs_csv_blank_latency_when_no_passed_sample() {
        let mut r = report_with_steps(vec![step("a", 1, 1)]);
        r.stair = Some(no_sample_stair_report());
        let csv = String::from_utf8(report_to_stairs_csv(&r).unwrap()).unwrap();
        let rows: Vec<&str> = csv.lines().skip_while(|l| !l.is_empty()).skip(2).collect();
        assert!(rows[0].contains(",4.001,5.000,40.010,"), "{}", rows[0]);
        let cells: Vec<&str> = rows[1].split(',').collect();
        assert_eq!(&cells[4..7], &["", "", ""], "{}", rows[1]);
        assert_eq!(cells[3], "200.00", "처리량은 그대로");
        assert_eq!(cells[7], "1.000000", "오류율은 그대로");
    }

    #[test]
    fn xlsx_stairs_blank_latency_when_no_passed_sample() {
        use calamine::{Data, Reader, Xlsx, open_workbook_from_rs};
        use std::io::Cursor;
        let mut r = report_with_steps(vec![step("a", 10, 50)]);
        r.stair = Some(no_sample_stair_report());
        let mut wb: Xlsx<Cursor<Vec<u8>>> =
            open_workbook_from_rs(Cursor::new(report_to_xlsx(&r, None))).unwrap();
        let ws = wb.worksheet_range("Stairs").unwrap();
        // 머리말 1줄 + 빈 행 + 머리글 → 계단 0은 3행, 계단 1은 4행.
        assert_eq!(ws.get_value((2, 0)), Some(&Data::String("index".into())));
        assert_eq!(ws.get_value((3, 7)), Some(&Data::Float(40.01)));
        for c in [5u32, 6, 7] {
            assert!(
                matches!(ws.get_value((4, c)), None | Some(Data::Empty)),
                "col {c}: {:?}",
                ws.get_value((4, c))
            );
        }
        assert_eq!(ws.get_value((4, 4)), Some(&Data::Float(200.0)));
        assert_eq!(ws.get_value((4, 8)), Some(&Data::Float(1.0)));
    }

    #[test]
    fn stairs_csv_error_rate_fixed_and_never_rounds_errors_away() {
        assert_eq!(stair_rate(0.0), "0.000000");
        assert_eq!(stair_rate(1.0 / 3.0), "0.333333");
        assert_eq!(stair_rate(0.02), "0.020000");
        // 0이 아닌 미세값은 0.000000으로 적지 않는다.
        assert_eq!(stair_rate(2.5e-10), "0.00000000025");
    }

    #[test]
    fn js_to_fixed_rounds_ties_up_like_the_ui() {
        // Rust `{:.1}`은 2.25 → "2.2"(짝수), JS toFixed(1)은 "2.3".
        assert_eq!(format!("{:.1}", 2.25), "2.2");
        assert_eq!(js_to_fixed(2.25, 1), "2.3");
        assert_eq!(js_to_fixed(0.25, 1), "0.3");
        assert_eq!(js_to_fixed(2.5, 0), "3");
        // 정확히 반이 아닌 값(0.15 = 0.1499…)은 내림 — JS와 같다.
        assert_eq!(js_to_fixed(0.15, 1), "0.1");
        assert_eq!(js_to_fixed(1.05, 1), "1.1");
        assert_eq!(js_to_fixed(94.9, 1), "94.9");
        assert_eq!(js_to_fixed(3.0, 1), "3.0");
        assert_eq!(floor_pct1(0.9496), "94.9%");
        assert_eq!(floor_pct1(0.95), "95.0%");
    }

    #[test]
    fn stairs_reasons_match_screen_wording() {
        use crate::stair::{HeadlineKind, Reason, ReasonKind, StepState};
        let reason = |kind, value| Reason { kind, value };
        let mut bad = stair_step(
            1,
            200,
            StepState::Saturated,
            9000,
            vec![
                reason(ReasonKind::Achieved, 0.9496),
                reason(ReasonKind::Dropped, 1234.0),
                reason(ReasonKind::Errors, 0.0234),
                reason(ReasonKind::P99Cap, 25.0),
                reason(ReasonKind::P99Relative, 2.25),
            ],
        );
        bad.slot_limited = true;
        let st = stair_report(
            HeadlineKind::Saturated,
            Some(200),
            Some(100),
            None,
            false,
            vec![stair_step(0, 100, StepState::Ok, 4000, vec![]), bad],
        );
        assert_eq!(
            stair_reason_texts(&st, 1),
            vec![
                "달성 94.9%",
                "dropped 1,234",
                "오류 2.3%",
                "p99 상한 초과",
                "p99 2.3×",
                "슬롯 부족 의심"
            ]
        );
        assert_eq!(
            stair_reasons_text(&st, 1),
            "달성 94.9% · dropped 1,234 · 오류 2.3% · p99 상한 초과 · p99 2.3× · 슬롯 부족 의심"
        );
    }

    #[test]
    fn stairs_reason_p99_relative_uses_absolute_rule_when_ref_under_1ms() {
        use crate::stair::{HeadlineKind, Reason, ReasonKind, StepState};
        let mut r = report_with_steps(vec![step("a", 1, 1)]);
        r.stair = Some(stair_report(
            HeadlineKind::Saturated,
            Some(200),
            Some(100),
            None,
            false,
            vec![
                stair_step(0, 100, StepState::Ok, 800, vec![]),
                stair_step(
                    1,
                    200,
                    StepState::Saturated,
                    6000,
                    vec![Reason {
                        kind: ReasonKind::P99Relative,
                        value: 7.5,
                    }],
                ),
            ],
        ));
        let csv = String::from_utf8(report_to_stairs_csv(&r).unwrap()).unwrap();
        assert!(
            csv.lines()
                .nth(4)
                .unwrap()
                .ends_with("saturated,p99 5 ms 이상")
        );
    }

    #[test]
    fn stair_headline_first_line_seven_variants() {
        use crate::stair::HeadlineKind::*;
        let h = |k, sat, last, thr, hint| {
            stair_headline_lines(&stair_report(k, sat, last, thr, hint, vec![]))
        };
        assert_eq!(
            h(Saturated, Some(200), Some(100), None, false),
            vec!["포화 계단 200 iter/s · 마지막 정상 100 iter/s"]
        );
        assert_eq!(
            h(Saturated, Some(200), None, None, false),
            vec!["포화 계단 200 iter/s · 정상 계단 없음 — 첫 계단부터 실패"]
        );
        // 힌트는 화면처럼 따로 한 줄.
        assert_eq!(
            h(Saturated, Some(200), None, None, true),
            vec![
                "포화 계단 200 iter/s · 정상 계단 없음 — 첫 계단부터 실패",
                "첫 계단만 일시적으로 튀었을 수 있습니다 — 앞부분 버림을 늘려 다시 실행해 보세요"
            ]
        );
        assert_eq!(
            h(Unconfirmed, Some(200), Some(100), None, false),
            vec![
                "포화 의심 200 iter/s — 확인할 다음 계단 전에 run이 끝남 · 마지막 정상 100 iter/s"
            ]
        );
        assert_eq!(
            h(Unconfirmed, Some(200), None, None, false),
            vec!["포화 의심 200 iter/s — 확인할 다음 계단 전에 run이 끝남 · 정상 계단 없음"]
        );
        assert_eq!(
            h(AllOk, None, Some(300), Some(300), false),
            vec!["300 iter/s까지 정상 (포화 못 찾음 — 더 높은 목표로 다시)"]
        );
        assert_eq!(
            h(OkThenUnmeasured, None, Some(300), Some(300), false),
            vec!["300 iter/s까지 정상 · 이후 계단은 측정 안 됨"]
        );
        assert_eq!(
            h(NoData, None, None, None, false),
            vec!["판정할 수 없음 — 측정이 끝난 계단이 없습니다"]
        );
    }

    #[test]
    fn stairs_csv_writes_every_headline_line_then_blank_then_table() {
        use crate::stair::{HeadlineKind, Reason, ReasonKind, StepState};
        let mut slot = stair_step(
            1,
            200,
            StepState::Saturated,
            4100,
            vec![Reason {
                kind: ReasonKind::Achieved,
                value: 0.9,
            }],
        );
        slot.slot_limited = true;
        let mut st = stair_report(
            HeadlineKind::Saturated,
            Some(200),
            Some(100),
            None,
            false,
            vec![stair_step(0, 100, StepState::Ok, 4000, vec![]), slot],
        );
        st.slot_limited_targets = vec![200];
        st.max_in_flight = Some(8);
        st.notes.t0_estimated = true;
        let mut r = report_with_steps(vec![step("a", 1, 1)]);
        r.stair = Some(st.clone());
        let lines = stair_headline_lines(&st);
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert!(lines[1].contains("max_in_flight = 8"), "{lines:?}");
        assert!(
            lines[2].starts_with("ⓘ 부하기 일부가 예전 버전"),
            "{lines:?}"
        );

        let csv = String::from_utf8(report_to_stairs_csv(&r).unwrap()).unwrap();
        let mut rd = csv::ReaderBuilder::new()
            .has_headers(false)
            .flexible(true)
            .from_reader(csv.as_bytes());
        let recs: Vec<Vec<String>> = rd
            .records()
            .map(|r| r.unwrap().iter().map(str::to_string).collect())
            .collect();
        // csv 리더는 빈 줄을 건너뛴다 — 머리말 3줄 바로 뒤가 머리글.
        for (i, l) in lines.iter().enumerate() {
            assert_eq!(recs[i], vec![l.clone()]);
        }
        assert_eq!(recs[3][0], "index");
        assert_eq!(csv.lines().nth(3), Some(""), "머리말 뒤 빈 줄 하나");
    }

    #[test]
    fn xlsx_has_stairs_sheet_only_for_stair_run() {
        use calamine::{Data, Reader, Xlsx, open_workbook_from_rs};
        use std::io::Cursor;
        let plain = report_with_steps(vec![step("a", 10, 50)]);
        let wb: Xlsx<Cursor<Vec<u8>>> =
            open_workbook_from_rs(Cursor::new(report_to_xlsx(&plain, None))).unwrap();
        assert_eq!(
            wb.sheet_names(),
            vec!["Summary", "Steps", "Windows", "Status"]
        );

        let mut r = report_with_steps(vec![step("a", 10, 50)]);
        r.stair = Some(saturated_sample());
        let mut wb: Xlsx<Cursor<Vec<u8>>> =
            open_workbook_from_rs(Cursor::new(report_to_xlsx(&r, None))).unwrap();
        assert_eq!(
            wb.sheet_names(),
            vec!["Summary", "Steps", "Windows", "Status", "Stairs"]
        );
        let ws = wb.worksheet_range("Stairs").unwrap();
        assert_eq!(
            ws.get_value((0, 0)),
            Some(&Data::String(
                "포화 계단 200 iter/s · 마지막 정상 100 iter/s".into()
            ))
        );
        assert_eq!(ws.get_value((2, 0)), Some(&Data::String("index".into())));
        assert_eq!(ws.get_value((4, 1)), Some(&Data::Float(200.0)));
        let last_col = ws.width() as u32 - 1;
        assert_eq!(
            ws.get_value((4, last_col)),
            Some(&Data::String(
                "달성 93.0% · dropped 12 · 오류 2.0% · p99 3.4×".into()
            ))
        );
        // 측정 안 된 계단: 달성·launched·dropped도 빈 칸.
        for c in [2u32, 3, 9] {
            assert!(
                matches!(ws.get_value((5, c)), None | Some(Data::Empty)),
                "col {c}: {:?}",
                ws.get_value((5, c))
            );
        }

        // 머리말이 여러 줄이면 머리글이 그만큼 내려간다.
        let mut st = saturated_sample();
        st.notes.open_loop_unknown = true;
        st.spike_targets = vec![150];
        let mut r2 = report_with_steps(vec![step("a", 10, 50)]);
        r2.stair = Some(st.clone());
        let mut wb: Xlsx<Cursor<Vec<u8>>> =
            open_workbook_from_rs(Cursor::new(report_to_xlsx(&r2, None))).unwrap();
        let ws = wb.worksheet_range("Stairs").unwrap();
        let lines = stair_headline_lines(&st);
        assert_eq!(lines.len(), 3);
        for (i, l) in lines.iter().enumerate() {
            assert_eq!(ws.get_value((i as u32, 0)), Some(&Data::String(l.clone())));
        }
        assert_eq!(ws.get_value((4, 0)), Some(&Data::String("index".into())));
    }

    // ---- 자동 정지 줄·행 상태 (stage-auto-stop Task 11) ----

    use crate::auto_stop::{AutoStopRecord, EmergencyStats, StopInfo, StopKind};
    use crate::stair::{BandKind, HeadlineKind, PartialRun, SaturationStopMode, StepState};

    /// 10계단(100..1000 iter/s) 리포트. `states`는 계단별 상태, 정지 기록 = `rec`.
    fn auto_report(
        states: [StepState; 10],
        last_ok: Option<u32>,
        rec: Option<AutoStopRecord>,
    ) -> crate::stair::StairReport {
        let steps = states
            .iter()
            .enumerate()
            .map(|(i, s)| stair_step(i as u32, 100 * (i as u32 + 1), *s, 4000, vec![]))
            .collect();
        let mut st = stair_report(
            HeadlineKind::Saturated,
            Some(300),
            last_ok,
            None,
            false,
            steps,
        );
        st.auto_stop = rec;
        st
    }

    fn sat_info(mode: SaturationStopMode, failed: &[u32], slot: bool) -> StopInfo {
        StopInfo {
            kind: StopKind::Saturation,
            mode: Some(mode),
            failed_steps: failed.to_vec(),
            decided_step: *failed.last().unwrap(),
            judged_through: i64::from(*failed.last().unwrap()),
            phase: None,
            decided_at_ms: 1_700_000_000_000,
            stopped_at_ms: 1_700_000_001_000,
            emergency: None,
            slot_limited: slot,
            first_bad_step: None,
        }
    }

    fn emg_info(
        decided: u32,
        phase: BandKind,
        err: f64,
        p99_us: u64,
        hits: (bool, bool),
    ) -> StopInfo {
        StopInfo {
            kind: StopKind::Emergency,
            mode: None,
            failed_steps: vec![],
            decided_step: decided,
            judged_through: i64::from(decided) - 1,
            phase: Some(phase),
            decided_at_ms: 1_700_000_000_000,
            stopped_at_ms: 1_700_000_001_000,
            emergency: Some(EmergencyStats {
                max_error_rate: err,
                max_p99_us: p99_us,
                seconds: 3,
                error_hit: hits.0,
                p99_hit: hits.1,
            }),
            slot_limited: false,
            first_bad_step: None,
        }
    }

    fn rec(stop: StopInfo) -> Option<AutoStopRecord> {
        Some(AutoStopRecord {
            stop: Some(stop),
            suspended_seconds: 0,
        })
    }

    fn with_partial(
        mut st: crate::stair::StairReport,
        idx: usize,
        s: u32,
        phase: BandKind,
    ) -> crate::stair::StairReport {
        st.steps[idx].partial = Some(PartialRun { seconds: s, phase });
        st
    }

    fn two_fails_report() -> crate::stair::StairReport {
        use StepState::*;
        let mut s = [Ok; 10];
        s[6] = Saturated;
        s[7] = Saturated;
        s[8] = Partial;
        s[9] = Skipped;
        with_partial(
            auto_report(
                s,
                Some(600),
                rec(sat_info(SaturationStopMode::TwoFails, &[6, 7], false)),
            ),
            8,
            2,
            BandKind::Ramp,
        )
    }

    fn first_fail_report() -> crate::stair::StairReport {
        use StepState::*;
        let mut s = [Ok; 10];
        s[6] = Saturated;
        s[7] = Partial;
        s[8] = Skipped;
        s[9] = Skipped;
        with_partial(
            auto_report(
                s,
                Some(600),
                rec(sat_info(SaturationStopMode::FirstFail, &[6], false)),
            ),
            7,
            1,
            BandKind::Ramp,
        )
    }

    fn emergency_report() -> crate::stair::StairReport {
        use StepState::*;
        let mut s = [Skipped; 10];
        for st in s.iter_mut().take(4) {
            *st = Ok;
        }
        s[4] = EmergencyStopped;
        auto_report(
            s,
            Some(400),
            rec(emg_info(4, BandKind::Ramp, 0.12, 100_000, (true, false))),
        )
    }

    #[test]
    fn stop_line_two_fails() {
        assert_eq!(
            stair_stop_line(&two_fails_report(), "TIME").unwrap(),
            "8계단(800 iter/s) 판정 뒤 자동 정지 — 7·8계단 연속 실패 · 9계단 상승 2초 진입 후 멈춤 · 10계단 실행 안 함 · TIME"
        );
    }

    #[test]
    fn stop_line_first_fail() {
        assert_eq!(
            stair_stop_line(&first_fail_report(), "TIME").unwrap(),
            "7계단(700 iter/s) 판정 뒤 자동 정지 — 7계단 실패, 첫 실패에서 정지(포화 확인 못 함) · 8계단 상승 1초 진입 후 멈춤 · 9–10계단 실행 안 함 · TIME"
        );
    }

    #[test]
    fn stop_line_emergency() {
        assert_eq!(
            stair_stop_line(&emergency_report(), "TIME").unwrap(),
            "5계단(500 iter/s) 상승 중 즉시 정지 — 오류율 12.0% 3초 연속 · 마지막 정상 4계단(400 iter/s) · 6–10계단 실행 안 함 · TIME"
        );
    }

    #[test]
    fn stop_line_golden() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../testdata/stair_stop_line_golden.json"
        );
        let want: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let got = serde_json::json!({
            "two_fails": stair_stop_line(&two_fails_report(), "TIME").unwrap(),
            "first_fail": stair_stop_line(&first_fail_report(), "TIME").unwrap(),
            "emergency": stair_stop_line(&emergency_report(), "TIME").unwrap(),
        });
        assert_eq!(got, want);
    }

    #[test]
    fn stop_line_from_task10_golden_report_discard_phase() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../testdata/stair_autostop_report_golden.json"
        );
        let st: crate::stair::StairReport =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(
            stair_stop_line(&st, "TIME").unwrap(),
            "4계단(400 iter/s) 판정 뒤 자동 정지 — 3·4계단 연속 실패 · 5계단 시작 4초 뒤(버림 중) 멈춤 · 6계단 실행 안 함 · TIME"
        );
    }

    #[test]
    fn partial_wording_by_phase() {
        let st = with_partial(two_fails_report(), 8, 7, BandKind::Discard);
        let line = stair_stop_line(&st, "T").unwrap();
        assert!(
            line.contains(" · 9계단 시작 7초 뒤(버림 중) 멈춤 · "),
            "{line}"
        );
        assert_eq!(
            stair_reason_texts(&st, 8),
            vec!["일부 실행 — 계단 시작 7초 뒤(버림 중) 정지"]
        );
        let st = with_partial(two_fails_report(), 8, 12, BandKind::Measure);
        let line = stair_stop_line(&st, "T").unwrap();
        assert!(
            line.contains(" · 9계단 시작 12초 뒤(측정 중) 멈춤 · "),
            "{line}"
        );
        assert_eq!(
            stair_reason_texts(&st, 8),
            vec!["일부 실행 — 계단 시작 12초 뒤(측정 중) 정지"]
        );
        let st = two_fails_report();
        assert_eq!(
            stair_reason_texts(&st, 8),
            vec!["일부 실행 — 상승 2초 진입 후 정지"]
        );
    }

    #[test]
    fn multiple_partial_rows_each_get_a_clause() {
        let mut st = two_fails_report();
        st.steps[9].state = StepState::Partial;
        st.steps[9].partial = Some(PartialRun {
            seconds: 1,
            phase: BandKind::Ramp,
        });
        let line = stair_stop_line(&st, "T").unwrap();
        assert!(
            line.contains(" · 9계단 상승 2초 진입 후 멈춤 · 10계단 상승 1초 진입 후 멈춤 · T"),
            "{line}"
        );
        assert!(!line.contains("실행 안 함"), "{line}");
    }

    #[test]
    fn stop_line_p99_only() {
        let mut st = emergency_report();
        st.auto_stop = rec(emg_info(
            4,
            BandKind::Measure,
            0.0,
            2_500_000,
            (false, true),
        ));
        st.steps[4].state = StepState::EmergencyStopped;
        let line = stair_stop_line(&st, "T").unwrap();
        assert!(
            line.starts_with(
                "5계단(500 iter/s) 측정 중 즉시 정지 — p99 2500 ms 3초 연속 · 마지막 정상"
            ),
            "{line}"
        );
    }

    #[test]
    fn stop_line_neither_hit_reads_like_p99() {
        let mut st = emergency_report();
        st.auto_stop = rec(emg_info(
            4,
            BandKind::Measure,
            0.0,
            2_500_000,
            (false, false),
        ));
        st.steps[4].state = StepState::EmergencyStopped;
        let line = stair_stop_line(&st, "T").unwrap();
        assert!(
            line.starts_with(
                "5계단(500 iter/s) 측정 중 즉시 정지 — p99 2500 ms 3초 연속 · 마지막 정상"
            ),
            "{line}"
        );
    }

    #[test]
    fn stop_line_both_conditions() {
        let mut st = emergency_report();
        st.auto_stop = rec(emg_info(4, BandKind::Discard, 0.5, 2_500_000, (true, true)));
        let line = stair_stop_line(&st, "T").unwrap();
        assert!(
            line.starts_with("5계단(500 iter/s) 버림 중 즉시 정지 — 오류율 50.0% · p99 2500 ms 3초 연속 · 마지막 정상"),
            "{line}"
        );
    }

    #[test]
    fn emergency_without_ok_step() {
        let mut st = emergency_report();
        st.headline.last_ok_target = None;
        let line = stair_stop_line(&st, "T").unwrap();
        assert!(line.contains(" · 정상 계단 없음 · "), "{line}");
    }

    #[test]
    fn stop_line_slot_limited_suffix() {
        let mut st = two_fails_report();
        st.auto_stop = rec(sat_info(SaturationStopMode::TwoFails, &[6, 7], true));
        let line = stair_stop_line(&st, "T").unwrap();
        assert!(
            line.contains("7·8계단 연속 실패 (슬롯 부족 의심 — 부하기 한계일 수 있음) · 9계단"),
            "{line}"
        );
    }

    #[test]
    fn skipped_single_and_range() {
        assert!(
            stair_stop_line(&two_fails_report(), "T")
                .unwrap()
                .contains(" · 10계단 실행 안 함 · ")
        );
        assert!(
            stair_stop_line(&first_fail_report(), "T")
                .unwrap()
                .contains(" · 9–10계단 실행 안 함 · ")
        );
    }

    #[test]
    fn no_partial_omits_clause() {
        let mut st = two_fails_report();
        st.steps[8].state = StepState::Skipped;
        st.steps[8].partial = None;
        assert_eq!(
            stair_stop_line(&st, "T").unwrap(),
            "8계단(800 iter/s) 판정 뒤 자동 정지 — 7·8계단 연속 실패 · 9–10계단 실행 안 함 · T"
        );
    }

    #[test]
    fn tiny_error_rate_text() {
        assert_eq!(stair_error_rate_text(0.0004), "<0.1%");
        assert_eq!(stair_error_rate_text(0.0), "0.0%");
        assert_eq!(stair_error_rate_text(0.12), "12.0%");
        assert_eq!(stair_error_rate_text(0.0129), "1.2%");
        assert_eq!(stair_ms_text(500), "0.50");
        assert_eq!(stair_ms_text(999), "1.00");
        assert_eq!(stair_ms_text(1000), "1");
        assert_eq!(stair_ms_text(2_500_000), "2500");
        assert_eq!(stair_ms_text(2500), "3");
    }

    #[test]
    fn suspended_line_only() {
        let mut st = two_fails_report();
        st.auto_stop = Some(AutoStopRecord {
            stop: None,
            suspended_seconds: 4,
        });
        assert_eq!(stair_stop_line(&st, "T"), None);
        assert_eq!(
            stair_suspended_line(&st).unwrap(),
            "자동 정지 감시가 4초 보류됐습니다(부하기 등록·데이터 지연) — 그동안 즉시 정지는 동작하지 않았습니다"
        );
        assert_eq!(
            stair_headline_lines(&st)[0],
            stair_suspended_line(&st).unwrap()
        );
        st.auto_stop = Some(AutoStopRecord {
            stop: None,
            suspended_seconds: 0,
        });
        assert_eq!(stair_suspended_line(&st), None);
        assert!(!stair_headline_lines(&st)[0].contains("자동 정지"));
    }

    #[test]
    fn stairs_csv_starts_with_stop_line_and_blank_numbers() {
        let st = two_fails_report();
        let mut r = report_with_steps(vec![step("a", 10, 50)]);
        r.stair = Some(st.clone());
        let csv = String::from_utf8(report_to_stairs_csv(&r).unwrap()).unwrap();
        let first = csv.lines().next().unwrap();
        let want = stair_stop_line(&st, "2023-11-14T22:13:21Z").unwrap();
        assert!(
            first.contains(&want) || first.trim_matches('"') == want,
            "{first}"
        );
        let mut rd = csv::ReaderBuilder::new()
            .has_headers(false)
            .flexible(true)
            .from_reader(csv.as_bytes());
        let recs: Vec<csv::StringRecord> = rd.records().map(|x| x.unwrap()).collect();
        assert_eq!(recs[0][0], want);
        let hdr = recs.iter().position(|r| &r[0] == "index").unwrap();
        for (i, (state, reason)) in [
            (8, ("partial", "일부 실행 — 상승 2초 진입 후 정지")),
            (9, ("skipped", "실행 안 함")),
        ] {
            let row = &recs[hdr + 1 + i];
            assert_eq!(&row[11], state);
            assert_eq!(&row[12], reason);
            for c in 2..11 {
                assert_eq!(&row[c], "", "row {i} col {c}");
            }
        }
        // 판정 계단 행은 숫자가 있다.
        assert_ne!(&recs[hdr + 1 + 6][2], "");
        // 즉시 정지 행.
        let mut r2 = report_with_steps(vec![step("a", 10, 50)]);
        r2.stair = Some(emergency_report());
        let csv = String::from_utf8(report_to_stairs_csv(&r2).unwrap()).unwrap();
        let mut rd = csv::ReaderBuilder::new()
            .has_headers(false)
            .flexible(true)
            .from_reader(csv.as_bytes());
        let recs: Vec<csv::StringRecord> = rd.records().map(|x| x.unwrap()).collect();
        let hdr = recs.iter().position(|r| &r[0] == "index").unwrap();
        let row = &recs[hdr + 1 + 4];
        assert_eq!((&row[11], &row[12]), ("emergency_stopped", "즉시 정지"));
        assert_eq!(&row[2], "");
        assert_eq!(&row[9], "");
    }

    #[test]
    fn xlsx_stairs_sheet_has_stop_line() {
        use calamine::{Data, Reader, Xlsx, open_workbook_from_rs};
        use std::io::Cursor;
        let st = two_fails_report();
        let mut r = report_with_steps(vec![step("a", 10, 50)]);
        r.stair = Some(st.clone());
        let mut wb: Xlsx<Cursor<Vec<u8>>> =
            open_workbook_from_rs(Cursor::new(report_to_xlsx(&r, None))).unwrap();
        let ws = wb.worksheet_range("Stairs").unwrap();
        let want = stair_stop_line(&st, "2023-11-14T22:13:21Z").unwrap();
        assert_eq!(ws.get_value((0, 0)), Some(&Data::String(want)));
        let lines = stair_headline_lines(&st).len() as u32;
        let first = lines + 2;
        let last_col = ws.width() as u32 - 1;
        assert_eq!(
            ws.get_value((first + 8, last_col - 1)),
            Some(&Data::String("partial".into()))
        );
        assert_eq!(
            ws.get_value((first + 9, last_col - 1)),
            Some(&Data::String("skipped".into()))
        );
        for c in [2u32, 3, 4, 5, 8, 9, 11, 12] {
            assert!(
                matches!(ws.get_value((first + 8, c)), None | Some(Data::Empty)),
                "partial col {c}: {:?}",
                ws.get_value((first + 8, c))
            );
        }
    }

    #[test]
    fn non_autostop_csv_unchanged() {
        let st = saturated_sample();
        assert!(stair_stop_line(&st, "T").is_none());
        assert!(stair_suspended_line(&st).is_none());
        let lines = stair_headline_lines(&st);
        assert_eq!(
            lines,
            vec!["포화 계단 200 iter/s · 마지막 정상 100 iter/s".to_string()]
        );
    }

    const SETUP_ID_A: &str = "01HZZZZZZZZZZZZZZZZZZZZZA1";
    const SETUP_ID_B: &str = "01HZZZZZZZZZZZZZZZZZZZZZB2";

    fn setup_yaml() -> String {
        format!(
            "version: 1
name: s
setup:
  steps:
    - type: http
      id: {SETUP_ID_A}
      name: sign-in
      request: {{ method: POST, url: \"http://x/login\" }}
    - type: http
      id: {SETUP_ID_B}
      name: roles
      request: {{ method: GET, url: \"http://x/roles\" }}
steps:
  - type: http
    id: 01HZZZZZZZZZZZZZZZZZZZZZC3
    name: main
    request: {{ method: GET, url: \"http://x/\" }}
"
        )
    }

    fn setup_step_report(
        id: &str,
        count: u64,
        errors: u64,
        ms: (u64, u64, u64),
        status: &[(&str, u64)],
        kinds: &[(&str, u64)],
    ) -> SetupStepReport {
        SetupStepReport {
            step_id: id.into(),
            count,
            errors,
            p50_ms: ms.0,
            p95_ms: ms.1,
            max_ms: ms.2,
            status_counts: status.iter().map(|(k, v)| (k.to_string(), *v)).collect(),
            failure_kinds: kinds.iter().map(|(k, v)| (k.to_string(), *v)).collect(),
        }
    }

    pub fn report_with_setup() -> ReportJson {
        let mut r = report_with_steps(vec![step("a", 10, 50), step("b", 20, 99)]);
        r.scenario_yaml = setup_yaml();
        r.setup = Some(SetupReport {
            ok: 47,
            failed: 3,
            interrupted: 0,
            steps: vec![
                setup_step_report(
                    SETUP_ID_A,
                    50,
                    3,
                    (92, 410, 5004),
                    &[("0", 1), ("200", 47), ("503", 2)],
                    &[("status_assert", 2), ("connect_timeout", 1)],
                ),
                setup_step_report(SETUP_ID_B, 47, 0, (33, 51, 70), &[("200", 47)], &[]),
            ],
        });
        r
    }

    fn cell(ws: &calamine::Range<calamine::Data>, r: u32, c: u32) -> Option<&calamine::Data> {
        ws.get_value((r, c))
    }

    #[test]
    fn xlsx_setup_sheet_follows_steps_and_holds_setup_numbers() {
        use calamine::{Data, Reader};
        let mut wb = read_xlsx(report_to_xlsx(&report_with_setup(), None));
        assert_eq!(
            wb.sheet_names(),
            vec!["Summary", "Steps", "Setup", "Windows", "Status"]
        );
        let ws = wb.worksheet_range("Setup").unwrap();
        for (row, key, v) in [
            (0, "setup_ok", 47.0),
            (1, "setup_failed", 3.0),
            (2, "setup_interrupted", 0.0),
        ] {
            assert_eq!(cell(&ws, row, 0), Some(&Data::String(key.into())));
            assert_eq!(cell(&ws, row, 1), Some(&Data::Float(v)), "{key}");
        }
        assert!(is_blank(cell(&ws, 3, 0)));
        let head = [
            "step_id",
            "name",
            "count",
            "error_count",
            "p50_ms",
            "p95_ms",
            "max_ms",
            "status_counts",
        ];
        for (c, h) in head.iter().enumerate() {
            assert_eq!(cell(&ws, 4, c as u32), Some(&Data::String((*h).into())));
        }
        let rows: [(&str, &str, [f64; 5], &str); 2] = [
            (
                SETUP_ID_A,
                "sign-in",
                [50.0, 3.0, 92.0, 410.0, 5004.0],
                "0: 1, 200: 47, 503: 2",
            ),
            (
                SETUP_ID_B,
                "roles",
                [47.0, 0.0, 33.0, 51.0, 70.0],
                "200: 47",
            ),
        ];
        for (i, (id, name, nums, status)) in rows.iter().enumerate() {
            let r = 5 + i as u32;
            assert_eq!(cell(&ws, r, 0), Some(&Data::String((*id).into())));
            assert_eq!(cell(&ws, r, 1), Some(&Data::String((*name).into())));
            for (j, n) in nums.iter().enumerate() {
                assert_eq!(cell(&ws, r, 2 + j as u32), Some(&Data::Float(*n)));
            }
            assert_eq!(cell(&ws, r, 7), Some(&Data::String((*status).into())));
        }
        assert!(is_blank(cell(&ws, 7, 0)));
        assert_eq!(cell(&ws, 8, 0), Some(&Data::String("failure_kind".into())));
        assert_eq!(cell(&ws, 8, 1), Some(&Data::String("count".into())));
        assert_eq!(
            cell(&ws, 9, 0),
            Some(&Data::String("connect_timeout".into()))
        );
        assert_eq!(cell(&ws, 9, 1), Some(&Data::Float(1.0)));
        assert_eq!(
            cell(&ws, 10, 0),
            Some(&Data::String("status_assert".into()))
        );
        assert_eq!(cell(&ws, 10, 1), Some(&Data::Float(2.0)));
        assert!(is_blank(cell(&ws, 11, 0)));
    }

    #[test]
    fn xlsx_setup_sheet_truncates_overlong_step_name() {
        use calamine::{Data, Reader};
        for ch in ['a', '가'] {
            let mut r = report_with_setup();
            let long: String = std::iter::repeat_n(ch, 40_000).collect();
            r.scenario_yaml = r.scenario_yaml.replace("sign-in", &long);
            let mut wb = read_xlsx(report_to_xlsx(&r, None));
            let ws = wb.worksheet_range("Setup").unwrap();
            let want: String = std::iter::repeat_n(ch, 32_767).collect();
            assert_eq!(cell(&ws, 5, 1), Some(&Data::String(want)));
            assert_eq!(cell(&ws, 5, 2), Some(&Data::Float(50.0)));
            assert_eq!(cell(&ws, 5, 6), Some(&Data::Float(5004.0)));
        }
    }

    #[test]
    fn xlsx_setup_sheet_omits_failure_kind_table_when_no_kinds() {
        use calamine::Reader;
        let mut r = report_with_setup();
        for s in &mut r.setup.as_mut().unwrap().steps {
            s.failure_kinds.clear();
        }
        let mut wb = read_xlsx(report_to_xlsx(&r, None));
        let ws = wb.worksheet_range("Setup").unwrap();
        for row in 7..12 {
            for c in 0..2 {
                assert!(is_blank(cell(&ws, row, c)), "row {row} col {c}");
            }
        }
    }

    #[test]
    fn xlsx_setup_sheet_name_blank_when_scenario_unreadable() {
        use calamine::{Data, Reader};
        let mut r = report_with_setup();
        r.scenario_yaml = "{{{ not yaml".into();
        let mut wb = read_xlsx(report_to_xlsx(&r, None));
        let ws = wb.worksheet_range("Setup").unwrap();
        assert_eq!(cell(&ws, 5, 0), Some(&Data::String(SETUP_ID_A.into())));
        assert!(is_blank(cell(&ws, 5, 1)));
        assert_eq!(cell(&ws, 5, 2), Some(&Data::Float(50.0)));
        assert_eq!(cell(&ws, 6, 3), Some(&Data::Float(0.0)));
    }

    #[test]
    fn xlsx_without_setup_has_no_setup_sheet() {
        use calamine::Reader;
        let r = report_with_steps(vec![step("a", 10, 50)]);
        let wb = read_xlsx(report_to_xlsx(&r, None));
        assert!(!wb.sheet_names().iter().any(|n| n == "Setup"));
        assert_eq!(
            wb.sheet_names(),
            vec!["Summary", "Steps", "Windows", "Status"]
        );
    }

    #[test]
    fn csv_text_guards_formula_leads() {
        for (input, want) in [
            ("=1+1", "'=1+1"),
            ("+1", "'+1"),
            ("-5", "'-5"),
            ("@SUM(A1)", "'@SUM(A1)"),
            ("\tx", "'\tx"),
            ("\rx", "'\rx"),
            ("login", "login"),
            ("a=b", "a=b"),
            ("", ""),
        ] {
            assert_eq!(csv_text(input), want, "{input:?}");
        }
    }

    #[test]
    fn csv_step_id_cells_are_guarded() {
        let mut r = report_with_setup();
        r.steps[0].step_id = "=1+1".into();
        r.setup.as_mut().unwrap().steps[0].step_id = "-5".into();
        let csv = String::from_utf8(report_to_csv(&r)).unwrap();
        let lines: Vec<&str> = csv.lines().collect();
        assert!(lines[1].starts_with("'=1+1,"), "{}", lines[1]);
        // 숫자 칸은 그대로: 같은 리포트를 id만 "a"로 둔 것과 첫 칸 뒤가 같다
        let plain = String::from_utf8(report_to_csv(&report_with_setup())).unwrap();
        assert_eq!(
            &lines[1]["'=1+1".len()..],
            &plain.lines().nth(1).unwrap()["a".len()..]
        );
        let h = lines
            .iter()
            .position(|l| l.starts_with("setup_step_id"))
            .unwrap();
        assert!(lines[h + 1].starts_with("'-5,"), "{}", lines[h + 1]);
        // 둘째 스텝·둘째 준비 스텝 행은 바이트 그대로
        assert!(lines[2].starts_with("b,"));
    }

    #[test]
    fn insight_csv_step_id_is_guarded() {
        let mut r = report_with_steps(vec![step("a", 1, 1)]);
        let mut ins = insight("slowest_step", "info");
        ins.step_id = Some("@x".into());
        r.insights = vec![ins];
        let single = String::from_utf8(report_to_insights_csv(&r)).unwrap();
        assert!(single.lines().nth(1).unwrap().contains(",'@x,"), "{single}");
        let multi = String::from_utf8(comparison_to_insights_csv(&[r])).unwrap();
        assert!(multi.lines().nth(1).unwrap().contains(",'@x,"), "{multi}");
    }

    #[test]
    fn csv_setup_section_follows_steps_after_blank_line() {
        let csv = String::from_utf8(report_to_csv(&report_with_setup())).unwrap();
        let expected = format!(
            "step_id,count,error_count,min_ms,mean_ms,p50_ms,p90_ms,p95_ms,p99_ms,max_ms,stdev_ms,capped\n\
             a,10,0,0.500,1.000,1.000,50.000,50.000,50.000,50.000,5.000,false\n\
             b,20,0,0.500,1.000,1.000,99.000,99.000,99.000,99.000,9.900,false\n\
             *,0,0,,,,,,,,,\n\
             \n\
             setup_ok,setup_failed,setup_interrupted\n\
             47,3,0\n\
             setup_step_id,count,error_count,p50_ms,p95_ms,max_ms,capped\n\
             {SETUP_ID_A},50,3,92,410,5004,false\n\
             {SETUP_ID_B},47,0,33,51,70,false\n"
        );
        assert_eq!(csv, expected);
    }

    #[test]
    fn csv_without_setup_is_unchanged() {
        let r = report_with_steps(vec![step("a", 10, 50), step("b", 20, 99)]);
        let csv = String::from_utf8(report_to_csv(&r)).unwrap();
        assert_eq!(
            csv,
            "step_id,count,error_count,min_ms,mean_ms,p50_ms,p90_ms,p95_ms,p99_ms,max_ms,stdev_ms,capped\n\
             a,10,0,0.500,1.000,1.000,50.000,50.000,50.000,50.000,5.000,false\n\
             b,20,0,0.500,1.000,1.000,99.000,99.000,99.000,99.000,9.900,false\n\
             *,0,0,,,,,,,,,\n"
        );
    }

    fn named_run(id: &str, steps: Vec<ReportStep>) -> ReportJson {
        let mut r = report_with_steps(steps);
        r.run.id = id.into();
        r
    }

    fn setup_of(
        ok: u64,
        failed: u64,
        steps: Vec<(&str, u64, u64, u64)>, // (id, p95, errors, count)
    ) -> Option<SetupReport> {
        Some(SetupReport {
            ok,
            failed,
            interrupted: 0,
            steps: steps
                .into_iter()
                .map(|(id, p95, errors, count)| {
                    setup_step_report(id, count, errors, (1, p95, p95), &[], &[])
                })
                .collect(),
        })
    }

    #[test]
    fn comparison_xlsx_setup_p95_caps_60s() {
        use calamine::{Data, Reader};
        let cases: [(u64, u64, f64, f64, &str); 5] = [
            (200, 60030, 200.0, 60000.0, "▲ —"),
            (60030, 200, 60000.0, 200.0, "▼ —"),
            (60030, 60100, 60000.0, 60000.0, "—"),
            (200, 60000, 200.0, 60000.0, "▲ —"),
            (200, 59999, 200.0, 59999.0, "▲ +29899.5%"),
        ];
        for (base_p95, val_p95, want_base, want_val, want_delta) in cases {
            let mut a = named_run("A", vec![]);
            a.setup = setup_of(1, 0, vec![("s1", base_p95, 0, 5)]);
            let mut b = named_run("B", vec![]);
            b.setup = setup_of(1, 0, vec![("s1", val_p95, 0, 5)]);
            let mut wb = read_xlsx(comparison_to_xlsx(&[a, b], 0));
            let ws = wb.worksheet_range("Setup").unwrap();
            assert_eq!(
                cell(&ws, 3, 0),
                Some(&Data::String("s1 p95_ms".into())),
                "{base_p95}->{val_p95} label"
            );
            assert_eq!(
                cell(&ws, 3, 1),
                Some(&Data::Float(want_base)),
                "{base_p95}->{val_p95} base"
            );
            assert_eq!(
                cell(&ws, 3, 2),
                Some(&Data::Float(want_val)),
                "{base_p95}->{val_p95} val"
            );
            assert_eq!(
                cell(&ws, 3, 3),
                Some(&Data::String(want_delta.into())),
                "{base_p95}->{val_p95} delta"
            );
        }
    }

    #[test]
    fn comparison_csv_without_setup_is_unchanged() {
        let mut a = named_run("A", vec![step("a", 10, 50)]);
        set_lat(&mut a, 50, 100, 100);
        let mut b = named_run("B", vec![step("a", 10, 60)]);
        set_lat(&mut b, 60, 120, 120);
        let csv = String::from_utf8(comparison_to_csv(&[a, b], 0)).unwrap();
        assert_eq!(
            csv,
            "metric,A (base),B,delta_pct B\n\
             p50_ms,50.000,60.000,0.200000\n\
             p90_ms,100.000,120.000,0.200000\n\
             p95_ms,100.000,120.000,0.200000\n\
             p99_ms,100.000,120.000,0.200000\n\
             mean_ms,50.000,60.000,0.200000\n\
             min_ms,25.000,30.000,0.200000\n\
             max_ms,100.000,120.000,0.200000\n\
             stdev_ms,10.000,12.000,0.200000\n\
             rps,0,0,\n\
             error_rate,0,0,\n\
             step:a:p95_ms,50.000,60.000,0.200000\n\
             step:a:mean_ms,1.000,1.000,0.000000\n\
             step:a:min_ms,0.500,0.500,0.000000\n\
             step:a:max_ms,50.000,60.000,0.200000\n\
             step:a:stdev_ms,5.000,6.000,0.200000\n\
             step:a:p90_ms,50.000,60.000,0.200000\n"
        );
    }

    #[test]
    fn comparison_without_stats_is_blank_not_zero() {
        // `stats`가 없는 리포트(옛 run·요청 0건)는 정수 칸이 0이어도 0을 찍지 않는다 — 시간 여덟 행이 빈 칸.
        use calamine::Reader;
        let a = named_run("A", vec![step("a", 10, 50)]);
        let b = named_run("B", vec![step("a", 10, 60)]);
        assert!(a.summary.stats.is_none() && b.summary.stats.is_none());
        let csv = String::from_utf8(comparison_to_csv(&[a, b], 0)).unwrap();
        let lines: Vec<&str> = csv.lines().collect();
        // 요약 열 10줄 + 머리 + 스텝(통계가 있다) 6줄.
        assert_eq!(lines.len(), 17);
        for line in &lines[1..=8] {
            assert!(line.ends_with(",,,"), "{line}");
        }
        assert_eq!(lines[9], "rps,0,0,");
        let a = named_run("A", vec![step("a", 10, 50)]);
        let b = named_run("B", vec![step("a", 10, 60)]);
        let mut wb = read_xlsx(comparison_to_xlsx(&[a, b], 0));
        let ws = wb.worksheet_range("Summary").unwrap();
        for row in 1..=8u32 {
            for col in [1u32, 2, 3] {
                assert!(is_blank(ws.get_value((row, col))), "row {row} col {col}");
            }
        }
    }

    #[test]
    fn comparison_xlsx_without_setup_has_no_setup_sheet() {
        use calamine::Reader;
        let a = named_run("A", vec![step("a", 10, 50)]);
        let b = named_run("B", vec![step("a", 10, 60)]);
        let wb = read_xlsx(comparison_to_xlsx(&[a, b], 0));
        assert_eq!(
            wb.sheet_names(),
            vec!["Summary", "Steps", "Step stats", "Runs"]
        );
    }

    #[test]
    fn merged_failure_kinds_sums_across_steps() {
        let s = SetupReport {
            ok: 0,
            failed: 3,
            interrupted: 0,
            steps: vec![
                setup_step_report("A", 3, 2, (1, 1, 1), &[], &[("status_assert", 2)]),
                setup_step_report(
                    "B",
                    2,
                    2,
                    (1, 1, 1),
                    &[],
                    &[("connect_timeout", 1), ("status_assert", 1)],
                ),
            ],
        };
        let want: std::collections::BTreeMap<String, u64> = [
            ("connect_timeout".to_string(), 1),
            ("status_assert".to_string(), 3),
        ]
        .into();
        assert_eq!(merged_failure_kinds(&s), want);
    }

    #[test]
    fn setup_step_order_is_baseline_then_first_seen() {
        let mut a = named_run("A", vec![]);
        a.setup = setup_of(1, 0, vec![("s1", 1, 0, 1), ("s2", 1, 0, 1)]);
        let mut b = named_run("B", vec![]);
        b.setup = setup_of(1, 0, vec![("s3", 1, 0, 1), ("s1", 1, 0, 1)]);
        let c = named_run("C", vec![]);
        let reports = [a, b, c];
        assert_eq!(setup_step_order(&reports, 0), vec!["s1", "s2", "s3"]);
        assert_eq!(setup_step_order(&reports, 1), vec!["s3", "s1", "s2"]);
    }

    #[test]
    fn comparison_csv_setup_rows_before_basis() {
        use crate::steady::{Basis, BasisState};
        let mut a = named_run("A", vec![]);
        a.setup = setup_of(50, 0, vec![]);
        a.basis = Some(basis_block(Basis::Steady, BasisState::Measured, None));
        let mut b = named_run("B", vec![]);
        b.basis = Some(basis_block(Basis::Steady, BasisState::Measured, None));
        let mut c = named_run("C", vec![]);
        c.setup = setup_of(47, 3, vec![]);
        c.basis = Some(basis_block(Basis::Steady, BasisState::Measured, None));
        let csv = String::from_utf8(comparison_to_csv(&[a, b, c], 0)).unwrap();
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines[0], "metric,A (base),B,C,delta_pct B,delta_pct C");
        assert_eq!(lines[10], "error_rate,0,0,0,,");
        assert_eq!(lines[11], "setup_ok,50,,47,,-0.060000");
        assert_eq!(lines[12], "setup_failed,0,,3,,");
        assert_eq!(lines[13], "basis,steady,steady,steady,,");
        assert_eq!(lines.len(), 14);
    }

    #[test]
    fn comparison_xlsx_setup_sheet() {
        use calamine::{Data, Reader};
        let mut a = named_run("A", vec![]);
        a.setup = setup_of(50, 0, vec![("s1", 120, 1, 5), ("s2", 47, 0, 5)]);
        let b = named_run("B", vec![]);
        let mut c = named_run("C", vec![]);
        c.setup = setup_of(47, 3, vec![("s3", 30, 0, 5), ("s1", 410, 3, 5)]);
        let mut wb = read_xlsx(comparison_to_xlsx(&[a, b, c], 0));
        assert_eq!(
            wb.sheet_names(),
            vec!["Summary", "Steps", "Step stats", "Setup", "Runs"]
        );
        let ws = wb.worksheet_range("Setup").unwrap();
        let s = |t: &str| Some(Data::String(t.into()));
        for (c, h) in ["metric", "A (base)", "B", "C", "Δ% B", "Δ% C"]
            .iter()
            .enumerate()
        {
            assert_eq!(cell(&ws, 0, c as u32).cloned(), s(h), "header {c}");
        }
        let names = [
            "setup_ok",
            "setup_failed",
            "s1 p95_ms",
            "s1 error_count",
            "s2 p95_ms",
            "s2 error_count",
            "s3 p95_ms",
            "s3 error_count",
        ];
        for (i, n) in names.iter().enumerate() {
            assert_eq!(cell(&ws, 1 + i as u32, 0).cloned(), s(n), "row {i}");
        }
        for row in 1..=8u32 {
            assert!(is_blank(cell(&ws, row, 2)), "B value row {row}");
            assert!(is_blank(cell(&ws, row, 4)), "Δ% B row {row}");
        }
        assert_eq!(cell(&ws, 1, 1), Some(&Data::Float(50.0)));
        assert_eq!(cell(&ws, 1, 3), Some(&Data::Float(47.0)));
        assert_eq!(cell(&ws, 1, 5).cloned(), s("▼ -6.0%"));
        assert_eq!(cell(&ws, 2, 5).cloned(), s("▲ 신규"));
        assert_eq!(cell(&ws, 3, 5).cloned(), s("▲ +241.7%"));
        assert_eq!(cell(&ws, 4, 5).cloned(), s("▲ +200.0%"));
        assert!(is_blank(cell(&ws, 5, 3)));
        assert!(is_blank(cell(&ws, 5, 5)));
        assert_eq!(cell(&ws, 7, 3), Some(&Data::Float(30.0)));
        assert!(is_blank(cell(&ws, 7, 5)));
    }

    fn abc_setup_reports() -> [ReportJson; 3] {
        let mut a = named_run("A", vec![]);
        a.setup = setup_of(50, 0, vec![("s1", 120, 1, 5), ("s2", 47, 0, 5)]);
        let b = named_run("B", vec![]);
        let mut c = named_run("C", vec![]);
        c.setup = setup_of(47, 3, vec![("s3", 30, 0, 5), ("s1", 410, 3, 5)]);
        [a, b, c]
    }

    #[test]
    fn comparison_xlsx_setup_sheet_with_non_first_baseline() {
        use calamine::{Data, Reader};
        let mut wb = read_xlsx(comparison_to_xlsx(&abc_setup_reports(), 2));
        let ws = wb.worksheet_range("Setup").unwrap();
        let s = |t: &str| Some(Data::String(t.into()));
        for (c, h) in ["metric", "A", "B", "C (base)", "Δ% A", "Δ% B"]
            .iter()
            .enumerate()
        {
            assert_eq!(cell(&ws, 0, c as u32).cloned(), s(h), "header {c}");
        }
        let names = [
            "setup_ok",
            "setup_failed",
            "s3 p95_ms",
            "s3 error_count",
            "s1 p95_ms",
            "s1 error_count",
            "s2 p95_ms",
            "s2 error_count",
        ];
        for (i, n) in names.iter().enumerate() {
            assert_eq!(cell(&ws, 1 + i as u32, 0).cloned(), s(n), "row {i}");
        }
        assert_eq!(cell(&ws, 1, 4).cloned(), s("▲ +6.4%"));
        assert_eq!(cell(&ws, 2, 4).cloned(), s("▼ -100.0%"));
        assert_eq!(cell(&ws, 5, 4).cloned(), s("▼ -70.7%"));
        assert_eq!(cell(&ws, 6, 4).cloned(), s("▼ -66.7%"));
        for row in [3u32, 4, 7, 8] {
            assert!(is_blank(cell(&ws, row, 4)), "A absent or base absent {row}");
        }
        for row in 1..=8u32 {
            assert!(is_blank(cell(&ws, row, 5)), "Δ% B row {row}");
        }
    }

    #[test]
    fn comparison_setup_exports_blank_deltas_when_baseline_has_no_setup() {
        use calamine::{Data, Reader};
        let reports = abc_setup_reports();
        let mut wb = read_xlsx(comparison_to_xlsx(&reports, 1));
        let ws = wb.worksheet_range("Setup").unwrap();
        assert_eq!(cell(&ws, 0, 2), Some(&Data::String("B (base)".into())));
        for row in 1..=8u32 {
            assert!(is_blank(cell(&ws, row, 2)), "B value row {row}");
            assert!(is_blank(cell(&ws, row, 4)), "Δ% A row {row}");
            assert!(is_blank(cell(&ws, row, 5)), "Δ% C row {row}");
        }
        assert_eq!(cell(&ws, 1, 1), Some(&Data::Float(50.0)));
        assert_eq!(cell(&ws, 1, 3), Some(&Data::Float(47.0)));
        let csv = String::from_utf8(comparison_to_csv(&reports, 1)).unwrap();
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines[0], "metric,A,B (base),C,delta_pct A,delta_pct C");
        assert_eq!(lines[11], "setup_ok,50,,47,,");
        assert_eq!(lines[12], "setup_failed,0,,3,,");
        assert_eq!(lines.len(), 13);
    }

    fn passed_split() -> crate::sample::SampleBlock {
        crate::sample::SampleBlock {
            selected: crate::sample::Sample::Passed,
            default: crate::sample::Sample::Passed,
            split: true,
        }
    }

    /// 나눌 수 있는 run. `all_failed`면 모든 요청이 실패해 통과한 요청이 없다.
    fn split_run(id: &str, all_failed: bool, p95: u64) -> ReportJson {
        let mut st = step("s", 5, p95);
        st.stats = Some(lat_stats(p95 / 2, p95, p95));
        let mut r = report_with_steps(vec![]);
        r.run.id = id.into();
        r.sample = passed_split();
        r.summary.count = 10;
        r.summary.p50_ms = p95 / 2;
        r.summary.p95_ms = p95;
        r.summary.p99_ms = p95;
        r.summary.stats = Some(lat_stats(p95 / 2, p95, p95));
        if all_failed {
            r.summary.errors = 10;
            r.summary.p50_ms = 0;
            r.summary.p95_ms = 0;
            r.summary.p99_ms = 0;
            r.summary.stats = None;
            st.stats = None;
            st.error_count = 5;
            st.p50_ms = 0;
            st.p95_ms = 0;
            st.p99_ms = 0;
        }
        r.steps = vec![st];
        r.windows = vec![
            ReportWindow {
                n: 0,
                mean_us: None,
                capped: false,
                ts_second: 1,
                step_id: "s".into(),
                count: 3,
                error_count: if all_failed { 3 } else { 0 },
                status_counts: BTreeMap::new(),
                p50_ms: if all_failed { 0 } else { 7 },
                p95_ms: if all_failed { 0 } else { 8 },
                p99_ms: if all_failed { 0 } else { 9 },
            },
            ReportWindow {
                n: 0,
                mean_us: None,
                capped: false,
                ts_second: 2,
                step_id: "s".into(),
                count: 3,
                error_count: 1,
                status_counts: BTreeMap::new(),
                p50_ms: 7,
                p95_ms: 8,
                p99_ms: 9,
            },
        ];
        r
    }

    #[test]
    fn xlsx_summary_has_latency_sample_last_row() {
        use calamine::{Data, Reader};
        let mut wb = read_xlsx(report_to_xlsx(&split_run("a", false, 40), None));
        let ws = wb.worksheet_range("Summary").unwrap();
        let (last, _) = ws.end().unwrap();
        assert_eq!(
            ws.get_value((last, 0)),
            Some(&Data::String("latency_sample".into()))
        );
        assert_eq!(
            ws.get_value((last, 1)),
            Some(&Data::String("passed".into()))
        );
        let mut wb = read_xlsx(report_to_xlsx(&report_with_steps(vec![]), None));
        let ws = wb.worksheet_range("Summary").unwrap();
        let (last, _) = ws.end().unwrap();
        assert_eq!(
            ws.get_value((last, 0)),
            Some(&Data::String("latency_sample".into()))
        );
        assert_eq!(ws.get_value((last, 1)), Some(&Data::String("all".into())));
        // 내보내기는 기본 표본만 쓴다: 표시 표본이 달라도 적는 값은 default다.
        let mut shown = split_run("s", false, 40);
        shown.sample.selected = crate::sample::Sample::Failed;
        let mut wb = read_xlsx(report_to_xlsx(&shown, None));
        let ws = wb.worksheet_range("Summary").unwrap();
        let (last, _) = ws.end().unwrap();
        assert_eq!(
            ws.get_value((last, 1)),
            Some(&Data::String("passed".into()))
        );
        let mut wb = read_xlsx(comparison_to_xlsx(&[shown], 0));
        let runs = wb.worksheet_range("Runs").unwrap();
        assert_eq!(runs.get_value((1, 6)), Some(&Data::String("passed".into())));
    }

    #[test]
    fn compare_xlsx_runs_has_latency_sample_last_column() {
        use calamine::{Data, Reader};
        let plain_b = || {
            let mut b = report_with_steps(vec![]);
            b.run.id = "B".into();
            b
        };
        let a = split_run("A", false, 40);
        let b = plain_b();
        let mut wb = read_xlsx(comparison_to_xlsx(&[a, b], 0));
        let runs = wb.worksheet_range("Runs").unwrap();
        assert_eq!(
            runs.get_value((0, 6)),
            Some(&Data::String("latency_sample".into()))
        );
        assert_eq!(runs.get_value((1, 6)), Some(&Data::String("passed".into())));
        assert_eq!(runs.get_value((2, 6)), Some(&Data::String("all".into())));
        assert!(is_blank(runs.get_value((0, 7))));

        let mut a = split_run("A", false, 40);
        let b = plain_b();
        a.basis = Some(basis_block(
            crate::steady::Basis::Steady,
            crate::steady::BasisState::Measured,
            None,
        ));
        let mut wb = read_xlsx(comparison_to_xlsx(&[a, b], 0));
        let runs = wb.worksheet_range("Runs").unwrap();
        assert_eq!(runs.get_value((0, 6)), Some(&Data::String("basis".into())));
        assert_eq!(
            runs.get_value((0, 7)),
            Some(&Data::String("latency_sample".into()))
        );
        assert_eq!(runs.get_value((1, 7)), Some(&Data::String("passed".into())));
        assert_eq!(runs.get_value((2, 7)), Some(&Data::String("all".into())));
        assert!(is_blank(runs.get_value((0, 8))));
    }

    #[test]
    fn missing_latency_is_blank_not_zero() {
        use calamine::{Data, Reader};
        let r = split_run("a", true, 40);
        // 단일 CSV: 전부 실패한 스텝의 시간 여덟 칸·capped 칸은 빈 문자열.
        let csv = String::from_utf8(report_to_csv(&r)).unwrap();
        assert_eq!(csv.lines().nth(1).unwrap(), "s,5,5,,,,,,,,,");
        // 단일 XLSX Summary: 라벨은 있고 시간 여덟 행·capped 행(4..=12)의 값 칸은 빈 칸.
        let mut wb = read_xlsx(report_to_xlsx(&r, None));
        let ws = wb.worksheet_range("Summary").unwrap();
        for row in 4..=12u32 {
            assert!(matches!(ws.get_value((row, 0)), Some(Data::String(_))));
            assert!(is_blank(ws.get_value((row, 1))), "summary row {row}");
        }
        assert_eq!(ws.get_value((1, 1)), Some(&Data::Float(10.0)));
        // Steps 시트
        let steps = wb.worksheet_range("Steps").unwrap();
        for col in 3..=11u32 {
            assert!(is_blank(steps.get_value((1, col))), "steps col {col}");
        }
        assert_eq!(steps.get_value((1, 2)), Some(&Data::Float(5.0)));
        // Windows 시트: 통과한 요청이 없는 초(1행)는 p50·p95·p99·mean_ms·capped(4..=8)가 빈 칸, 통과한 요청이 있는 초(2행)는 값.
        let win = wb.worksheet_range("Windows").unwrap();
        for col in 4..=8u32 {
            assert!(is_blank(win.get_value((1, col))), "window col {col}");
        }
        assert_eq!(win.get_value((2, 4)), Some(&Data::Float(7.0)));
        // Other basis 시트: 그 리포트 자신의 sample 블록으로 판정한다. 본 리포트(옛 run)는
        // `stats`가 없어 0이 아니라 빈 칸이고, 다른 기준(나눌 수 있는 run)도 빈 칸이다.
        let mut main = split_run("m", true, 40);
        main.sample = Default::default();
        let mut wb = read_xlsx(report_to_xlsx(&main, Some(&r)));
        let ws = wb.worksheet_range("Summary").unwrap();
        for row in 4..=12u32 {
            assert!(is_blank(ws.get_value((row, 1))), "main {row}");
        }
        let steps = wb.worksheet_range("Steps").unwrap();
        for col in 3..=11u32 {
            assert!(is_blank(steps.get_value((1, col))), "main {col}");
        }
        let other = wb.worksheet_range("Other basis").unwrap();
        for row in 5..=13u32 {
            assert!(is_blank(other.get_value((row, 1))), "other row {row}");
        }
        for col in 3..=11u32 {
            assert!(is_blank(other.get_value((16, col))), "other steps {col}");
        }
        assert_eq!(other.get_value((16, 2)), Some(&Data::Float(5.0)));
        // 요청이 0건인 요약·스텝·초도 통과한 요청이 없다: 0이 아니라 빈 칸.
        let mut z = split_run("z", false, 40);
        z.summary.count = 0;
        z.steps = vec![step("z", 0, 40)];
        z.windows.truncate(1);
        z.windows[0].count = 0;
        z.windows[0].error_count = 0;
        let csv = String::from_utf8(report_to_csv(&z)).unwrap();
        assert_eq!(csv.lines().nth(1).unwrap(), "z,0,0,,,,,,,,,");
        let mut wb = read_xlsx(report_to_xlsx(&z, None));
        let ws = wb.worksheet_range("Summary").unwrap();
        for row in 4..=12u32 {
            assert!(is_blank(ws.get_value((row, 1))), "zero summary row {row}");
        }
        let steps = wb.worksheet_range("Steps").unwrap();
        for col in 3..=11u32 {
            assert!(is_blank(steps.get_value((1, col))), "zero step col {col}");
        }
        let win = wb.worksheet_range("Windows").unwrap();
        for col in 4..=8u32 {
            assert!(is_blank(win.get_value((1, col))), "zero window col {col}");
        }
        // 옛 run(default == all)도 `stats`가 없으면 0이 아니라 빈 칸이다.
        let mut old = split_run("o", true, 40);
        old.sample = Default::default();
        let csv = String::from_utf8(report_to_csv(&old)).unwrap();
        assert_eq!(csv.lines().nth(1).unwrap(), "s,5,5,,,,,,,,,");
    }

    /// 여덟 µs 값(순서: min, mean, p50, p90, p95, p99, max, stdev) + capped.
    fn fs(v: [u64; 8], capped: bool) -> crate::latency_stats::LatencyStats {
        crate::latency_stats::LatencyStats {
            min_us: v[0],
            mean_us: v[1],
            p50_us: v[2],
            p90_us: v[3],
            p95_us: v[4],
            p99_us: v[5],
            max_us: v[6],
            stdev_us: v[7],
            capped,
        }
    }

    fn stat_step(
        id: &str,
        count: u64,
        errors: u64,
        stats: Option<crate::latency_stats::LatencyStats>,
    ) -> ReportStep {
        let mut s = step(id, count, 1);
        s.error_count = errors;
        s.stats = stats;
        s
    }

    #[test]
    fn ms3_table() {
        for (us, want) in [
            (0, "0.000"),
            (1, "0.001"),
            (350, "0.350"),
            (999, "0.999"),
            (1000, "1.000"),
            (52118, "52.118"),
            (60_000_000, "60000.000"),
        ] {
            assert_eq!(ms3(us), want, "{us}");
        }
    }

    #[test]
    fn csv_stats_columns() {
        let mut r = report_with_steps(vec![
            stat_step(
                "a",
                10,
                0,
                Some(fs([350, 4021, 3001, 7003, 9007, 21007, 88063, 3110], false)),
            ),
            stat_step(
                "b",
                20,
                0,
                Some(fs(
                    [1000, 2000, 2000, 3000, 4000, 5000, 60_000_000, 100],
                    true,
                )),
            ),
            stat_step("c", 7, 7, None),
            stat_step("d", 4, 4, Some(fs([1, 2, 3, 4, 5, 6, 7, 8], false))),
            stat_step("e", 9, 0, None),
        ]);
        r.sample = passed_split();
        r.summary.count = 37;
        r.summary.errors = 7;
        r.summary.stats = Some(fs([100, 2000, 1500, 2500, 3000, 4000, 9000, 500], false));
        let csv = String::from_utf8(report_to_csv(&r)).unwrap();
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(
            lines[0],
            "step_id,count,error_count,min_ms,mean_ms,p50_ms,p90_ms,p95_ms,p99_ms,max_ms,stdev_ms,capped"
        );
        assert_eq!(
            lines[1],
            "a,10,0,0.350,4.021,3.001,7.003,9.007,21.007,88.063,3.110,false"
        );
        assert_eq!(
            lines[2],
            "b,20,0,1.000,2.000,2.000,3.000,4.000,5.000,60000.000,0.100,true"
        );
        // 통과한 요청이 없는 스텝은 stats가 없어도 있어도 시간 칸·capped가 빈 칸.
        assert_eq!(lines[3], "c,7,7,,,,,,,,,");
        assert_eq!(lines[4], "d,4,4,,,,,,,,,");
        // 통과한 요청이 있어도 stats가 없으면 빈 칸.
        assert_eq!(lines[5], "e,9,0,,,,,,,,,");
        assert_eq!(
            lines[6],
            "*,37,7,0.100,2.000,1.500,2.500,3.000,4.000,9.000,0.500,false"
        );
        assert_eq!(lines.len(), 7);
        // summary.stats가 없으면 `*` 줄의 시간 칸·capped도 빈 칸.
        r.summary.stats = None;
        let csv = String::from_utf8(report_to_csv(&r)).unwrap();
        assert_eq!(csv.lines().nth(6).unwrap(), "*,37,7,,,,,,,,,");
    }

    #[test]
    fn csv_setup_caps_60s() {
        let mut r = report_with_setup();
        let s = r.setup.as_mut().unwrap();
        s.steps[0] = setup_step_report(SETUP_ID_A, 50, 3, (12, 60030, 60030), &[], &[]);
        let csv = String::from_utf8(report_to_csv(&r)).unwrap();
        let lines: Vec<&str> = csv.lines().collect();
        let h = lines
            .iter()
            .position(|l| l.starts_with("setup_step_id"))
            .unwrap();
        assert_eq!(
            lines[h],
            "setup_step_id,count,error_count,p50_ms,p95_ms,max_ms,capped"
        );
        assert_eq!(
            lines[h + 1],
            format!("{SETUP_ID_A},50,3,12,60000,60000,true")
        );
        assert_eq!(lines[h + 2], format!("{SETUP_ID_B},47,0,33,51,70,false"));
    }

    #[test]
    fn xlsx_summary_rows_follow_stats() {
        use calamine::{Data, Reader};
        let mut r = report_with_steps(vec![step("a", 10, 50)]);
        r.summary.count = 123;
        r.summary.stats = Some(fs([350, 4021, 3001, 7003, 9007, 21007, 88063, 3110], false));
        r.basis = Some(basis_block(
            crate::steady::Basis::Steady,
            crate::steady::BasisState::Measured,
            None,
        ));
        let mut wb = read_xlsx(report_to_xlsx(&r, None));
        let ws = wb.worksheet_range("Summary").unwrap();
        let want = [
            "count",
            "errors",
            "rps",
            "duration_seconds",
            "p50_ms",
            "p90_ms",
            "p95_ms",
            "p99_ms",
            "mean_ms",
            "min_ms",
            "max_ms",
            "stdev_ms",
            "capped",
            "validity_level",
            "validity_reason_kinds",
            "basis",
        ];
        for (i, k) in want.iter().enumerate() {
            assert_eq!(
                ws.get_value((i as u32, 0)),
                Some(&Data::String((*k).into())),
                "row {i}"
            );
        }
        assert_eq!(ws.get_value((5, 1)), Some(&Data::Float(7.003)));
        assert_eq!(ws.get_value((9, 1)), Some(&Data::Float(0.35)));
        assert_eq!(ws.get_value((12, 1)), Some(&Data::Bool(false)));
        let (last, _) = ws.end().unwrap();
        assert_eq!(
            ws.get_value((last, 0)),
            Some(&Data::String("latency_sample".into()))
        );
        // 값 없음(stats 없음): 시간 여덟 행·capped 행의 B열이 빈 칸.
        let mut r = report_with_steps(vec![]);
        r.summary.stats = None;
        let mut wb = read_xlsx(report_to_xlsx(&r, None));
        let ws = wb.worksheet_range("Summary").unwrap();
        for row in 4..=12u32 {
            assert!(matches!(ws.get_value((row, 0)), Some(Data::String(_))));
            assert!(is_blank(ws.get_value((row, 1))), "row {row}");
        }
    }

    #[test]
    fn xlsx_steps_sheet_stats() {
        use calamine::{Data, Reader};
        let mut r = report_with_steps(vec![stat_step(
            "a",
            10,
            0,
            Some(fs([350, 4021, 3001, 7003, 9007, 21007, 88063, 3110], false)),
        )]);
        r.summary.count = 10;
        r.summary.stats = Some(fs([100, 2000, 1500, 2500, 3000, 4000, 9000, 500], true));
        let mut wb = read_xlsx(report_to_xlsx(&r, None));
        let ws = wb.worksheet_range("Steps").unwrap();
        let head = [
            "step_id",
            "count",
            "error_count",
            "min_ms",
            "mean_ms",
            "p50_ms",
            "p90_ms",
            "p95_ms",
            "p99_ms",
            "max_ms",
            "stdev_ms",
            "capped",
        ];
        for (c, h) in head.iter().enumerate() {
            assert_eq!(
                ws.get_value((0, c as u32)),
                Some(&Data::String((*h).into()))
            );
        }
        assert!(is_blank(ws.get_value((0, 12))));
        assert_eq!(ws.get_value((1, 3)), Some(&Data::Float(0.35)));
        assert_eq!(ws.get_value((1, 11)), Some(&Data::Bool(false)));
        assert_eq!(ws.get_value((2, 0)), Some(&Data::String("*".into())));
        assert_eq!(ws.get_value((2, 1)), Some(&Data::Float(10.0)));
        assert_eq!(ws.get_value((2, 3)), Some(&Data::Float(0.1)));
        assert_eq!(ws.get_value((2, 11)), Some(&Data::Bool(true)));
    }

    #[test]
    fn xlsx_other_basis_same_shape() {
        use calamine::{Data, Reader};
        let first = report_with_steps(vec![step("a", 10, 50)]);
        let mut other = report_with_steps(vec![step("a", 77, 90)]);
        other.summary.stats = Some(fs([100, 2000, 1500, 2500, 3000, 4000, 9000, 500], false));
        other.basis = Some(basis_block(
            crate::steady::Basis::Whole,
            crate::steady::BasisState::Measured,
            None,
        ));
        let mut wb = read_xlsx(report_to_xlsx(&first, Some(&other)));
        let ob = wb.worksheet_range("Other basis").unwrap();
        assert_eq!(ob.get_value((0, 0)), Some(&Data::String("basis".into())));
        let want = [
            "count",
            "errors",
            "rps",
            "duration_seconds",
            "p50_ms",
            "p90_ms",
            "p95_ms",
            "p99_ms",
            "mean_ms",
            "min_ms",
            "max_ms",
            "stdev_ms",
            "capped",
        ];
        for (i, k) in want.iter().enumerate() {
            assert_eq!(
                ob.get_value((1 + i as u32, 0)),
                Some(&Data::String((*k).into())),
                "row {}",
                1 + i
            );
        }
        assert!(is_blank(ob.get_value((14, 0))));
        assert_eq!(ob.get_value((15, 0)), Some(&Data::String("step_id".into())));
        assert_eq!(ob.get_value((15, 11)), Some(&Data::String("capped".into())));
        assert_eq!(ob.get_value((16, 0)), Some(&Data::String("a".into())));
        assert_eq!(ob.get_value((16, 1)), Some(&Data::Float(77.0)));
    }

    #[test]
    fn xlsx_windows_mean_and_cap() {
        use calamine::{Data, Reader};
        let win =
            |ts: i64, count: u64, errors: u64, p: [u64; 3], mean: Option<u64>, capped: bool| {
                ReportWindow {
                    n: 0,
                    mean_us: mean,
                    capped,
                    ts_second: ts,
                    step_id: "s".into(),
                    count,
                    error_count: errors,
                    status_counts: BTreeMap::new(),
                    p50_ms: p[0],
                    p95_ms: p[1],
                    p99_ms: p[2],
                }
            };
        let mut r = report_with_steps(vec![]);
        r.sample = passed_split();
        r.windows = vec![
            win(1, 10, 0, [1, 60030, 60030], Some(30_007_796), true),
            win(2, 200, 0, [5, 6, 7], Some(1_234_567), true),
            win(3, 10, 0, [5, 6, 7], None, false),
            win(4, 3, 3, [0, 0, 0], None, false),
            win(5, 10, 0, [5, 6, 7], Some(2_000), false),
        ];
        let mut wb = read_xlsx(report_to_xlsx(&r, None));
        let ws = wb.worksheet_range("Windows").unwrap();
        let head = [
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
        for (c, h) in head.iter().enumerate() {
            assert_eq!(
                ws.get_value((0, c as u32)),
                Some(&Data::String((*h).into()))
            );
        }
        assert_eq!(ws.get_value((1, 4)), Some(&Data::Float(1.0)));
        assert_eq!(ws.get_value((1, 5)), Some(&Data::Float(60000.0)));
        assert_eq!(ws.get_value((1, 6)), Some(&Data::Float(60000.0)));
        assert_eq!(ws.get_value((1, 7)), Some(&Data::Float(30007.796)));
        assert_eq!(ws.get_value((1, 8)), Some(&Data::Bool(true)));
        // p 칸은 모두 60,000 미만이지만 창이 capped(평균만 하한) → 표지는 true.
        assert_eq!(ws.get_value((2, 5)), Some(&Data::Float(6.0)));
        assert_eq!(ws.get_value((2, 8)), Some(&Data::Bool(true)));
        // 평균 없음
        assert!(is_blank(ws.get_value((3, 7))));
        assert_eq!(ws.get_value((3, 8)), Some(&Data::Bool(false)));
        // 값 없음 창
        for c in 4..=8u32 {
            assert!(is_blank(ws.get_value((4, c))), "missing col {c}");
        }
        assert_eq!(ws.get_value((5, 7)), Some(&Data::Float(2.0)));
        assert_eq!(ws.get_value((5, 8)), Some(&Data::Bool(false)));
    }

    #[test]
    fn xlsx_setup_sheet_caps_60s() {
        use calamine::{Data, Reader};
        let mut r = report_with_setup();
        r.setup.as_mut().unwrap().steps[0] =
            setup_step_report(SETUP_ID_A, 50, 3, (12, 60030, 60030), &[], &[]);
        let mut wb = read_xlsx(report_to_xlsx(&r, None));
        let ws = wb.worksheet_range("Setup").unwrap();
        assert_eq!(cell(&ws, 4, 8), Some(&Data::String("capped".into())));
        assert_eq!(cell(&ws, 5, 4), Some(&Data::Float(12.0)));
        assert_eq!(cell(&ws, 5, 5), Some(&Data::Float(60000.0)));
        assert_eq!(cell(&ws, 5, 6), Some(&Data::Float(60000.0)));
        assert_eq!(cell(&ws, 5, 8), Some(&Data::Bool(true)));
        assert_eq!(cell(&ws, 6, 8), Some(&Data::Bool(false)));
    }

    fn golden_pair() -> [ReportJson; 2] {
        let mut a = named_run(
            "A",
            vec![stat_step(
                "s1",
                100,
                0,
                Some(fs(
                    [1000, 20000, 8000, 50000, 80000, 200000, 300000, 10000],
                    false,
                )),
            )],
        );
        a.summary.stats = Some(fs(
            [2000, 25000, 9000, 100000, 152000, 240000, 400000, 30000],
            false,
        ));
        let mut b = named_run(
            "B",
            vec![stat_step(
                "s1",
                100,
                0,
                Some(fs(
                    [1000, 25000, 9000, 60000, 100000, 210000, 240000, 15000],
                    false,
                )),
            )],
        );
        b.summary.stats = Some(fs(
            [3000, 32000, 11000, 120000, 184000, 251000, 500000, 36000],
            false,
        ));
        [a, b]
    }

    #[test]
    fn comparison_csv_time_text_and_step_rows() {
        let with_s2 = || {
            let [mut a, b] = golden_pair();
            // 기준에만 있는 스텝
            a.steps.push(step("s2", 5, 40));
            [a, b]
        };
        let csv = String::from_utf8(comparison_to_csv(&with_s2(), 0)).unwrap();
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines[0], "metric,A (base),B,delta_pct B");
        assert_eq!(lines[1], "p50_ms,9.000,11.000,0.222222");
        assert_eq!(lines[9], "rps,0,0,");
        assert_eq!(lines[11], "step:s1:p95_ms,80.000,100.000,0.250000");
        assert_eq!(lines[12], "step:s1:mean_ms,20.000,25.000,0.250000");
        assert_eq!(lines[13], "step:s1:min_ms,1.000,1.000,0.000000");
        assert_eq!(lines[14], "step:s1:max_ms,300.000,240.000,-0.200000");
        assert_eq!(lines[15], "step:s1:stdev_ms,10.000,15.000,0.500000");
        assert_eq!(lines[16], "step:s1:p90_ms,50.000,60.000,0.200000");
        // 기준 run에만 있는 스텝: 비교 쪽 값·delta_pct 빈 칸.
        assert_eq!(lines[17], "step:s2:p95_ms,40.000,,");
        assert_eq!(lines.len(), 23);
        // 준비 스텝·basis 줄은 스텝 통계 행 뒤에 온다.
        let [mut a, b] = with_s2();
        a.setup = setup_of(1, 0, vec![("p1", 10, 0, 1)]);
        let csv = String::from_utf8(comparison_to_csv(&[a, b], 0)).unwrap();
        let lines: Vec<&str> = csv.lines().collect();
        let last_step = lines.iter().rposition(|l| l.starts_with("step:")).unwrap();
        let first_setup = lines.iter().position(|l| l.starts_with("setup_")).unwrap();
        assert_eq!(first_setup, last_step + 1);
        assert_eq!(last_step, 22);
        // 비교 쪽 max가 60초 칸 → delta_pct = capped.
        let [a, mut b] = with_s2();
        b.summary.stats.as_mut().unwrap().max_us = 60_000_000;
        let csv = String::from_utf8(comparison_to_csv(&[a, b], 0)).unwrap();
        assert_eq!(
            csv.lines().nth(7).unwrap(),
            "max_ms,400.000,60000.000,capped"
        );
    }

    #[test]
    fn comparison_xlsx_step_stats_sheet() {
        use calamine::{Data, Reader};
        let [mut a, mut b] = golden_pair();
        a.steps.push(stat_step(
            "s2",
            5,
            0,
            Some(fs(
                [500, 1000, 1000, 40000, 40000, 40000, 40000, 4000],
                false,
            )),
        ));
        b.run.id = "B".into();
        let mut c = named_run(
            "C",
            vec![
                stat_step(
                    "s1",
                    100,
                    0,
                    Some(fs(
                        [1000, 25000, 9000, 60000, 100000, 210000, 240000, 15000],
                        false,
                    )),
                ),
                stat_step(
                    "s2",
                    5,
                    0,
                    Some(fs(
                        [500, 1000, 1000, 60000, 60000, 60000, 60_000_000, 4000],
                        true,
                    )),
                ),
            ],
        );
        c.summary.stats = b.summary.stats;
        let mut wb = read_xlsx(comparison_to_xlsx(&[a, b, c], 0));
        assert_eq!(
            wb.sheet_names(),
            vec!["Summary", "Steps", "Step stats", "Runs"]
        );
        let ws = wb.worksheet_range("Step stats").unwrap();
        let head = [
            "step_id",
            "metric",
            "A (base)",
            "B",
            "C",
            "\u{0394}% B",
            "\u{0394}% C",
        ];
        for (c, h) in head.iter().enumerate() {
            assert_eq!(
                ws.get_value((0, c as u32)),
                Some(&Data::String((*h).into()))
            );
        }
        // s1 행 1..=6, s2 행 7..=12 — 지표는 STEP_METRICS 순서.
        assert_eq!(ws.get_value((1, 0)), Some(&Data::String("s1".into())));
        assert_eq!(ws.get_value((1, 1)), Some(&Data::String("p95_ms".into())));
        assert_eq!(ws.get_value((1, 2)), Some(&Data::Float(80.0)));
        assert_eq!(ws.get_value((1, 5)), Some(&Data::String("▲ +25.0%".into())));
        assert_eq!(ws.get_value((7, 0)), Some(&Data::String("s2".into())));
        assert_eq!(ws.get_value((7, 1)), Some(&Data::String("p95_ms".into())));
        assert_eq!(ws.get_value((7, 2)), Some(&Data::Float(40.0)));
        // B에는 s2가 없다: 값·Δ B 빈 칸, Δ C는 제 열(6)에.
        assert!(is_blank(ws.get_value((7, 3))));
        assert!(is_blank(ws.get_value((7, 5))));
        assert_eq!(ws.get_value((7, 4)), Some(&Data::Float(60.0)));
        assert_eq!(ws.get_value((7, 6)), Some(&Data::String("▲ +50.0%".into())));
        // max_ms 행(10): C가 60초 칸 → 잘림.
        assert_eq!(ws.get_value((10, 1)), Some(&Data::String("max_ms".into())));
        assert_eq!(ws.get_value((10, 4)), Some(&Data::Float(60000.0)));
        assert_eq!(ws.get_value((10, 6)), Some(&Data::String("▲ —".into())));
    }

    #[test]
    fn missing_latency_hides_time_metrics_even_with_stats() {
        let mut r = report_with_steps(vec![stat_step(
            "a",
            5,
            5,
            Some(fs([1, 2, 3, 4, 5, 6, 7, 8], false)),
        )]);
        r.sample = passed_split();
        r.summary.count = 5;
        r.summary.errors = 5;
        r.summary.rps = 2.0;
        r.summary.stats = Some(fs([1, 2, 3, 4, 5, 6, 7, 8], false));
        for m in [
            "p50_ms", "p90_ms", "p95_ms", "p99_ms", "mean_ms", "min_ms", "max_ms", "stdev_ms",
        ] {
            assert!(summary_value(&r, m).is_none(), "summary {m}");
            assert!(step_value(&r, "a", m).is_none(), "step {m}");
        }
        assert_eq!(summary_value(&r, "rps").unwrap().v, 2.0);
        assert_eq!(summary_value(&r, "error_rate").unwrap().v, 1.0);
    }

    #[test]
    fn xlsx_single_export_survives_overlong_ids() {
        use calamine::{Data, Reader};
        let long: String = std::iter::repeat_n('가', 40_000).collect();
        let cut: String = long.chars().take(32_767).collect();
        let mut r = report_with_setup();
        r.steps[0].step_id = long.clone();
        r.steps[0].failure_kinds = Some(BTreeMap::from([("timeout".to_string(), 1)]));
        r.setup.as_mut().unwrap().steps[0].step_id = long.clone();
        r.windows = vec![ReportWindow {
            n: 0,
            mean_us: None,
            capped: false,
            ts_second: 1,
            step_id: long.clone(),
            count: 3,
            error_count: 0,
            status_counts: BTreeMap::new(),
            p50_ms: 7,
            p95_ms: 8,
            p99_ms: 9,
        }];
        r.if_breakdown = vec![IfBreakdown {
            step_id: long.clone(),
            branches: vec![IfBranchBucket {
                branch: "then".into(),
                count: 1,
            }],
        }];
        let mut ins = insight("slowest_step", "info");
        ins.step_id = Some(long.clone());
        r.insights = vec![ins];
        let mut rd = read_xlsx(report_to_xlsx(&r, None));
        for sheet in [
            "Steps",
            "FailureKinds",
            "Windows",
            "Branches",
            "Insights",
            "Setup",
        ] {
            let ws = rd.worksheet_range(sheet).unwrap();
            assert!(
                ws.cells().any(|(_, _, v)| v == &Data::String(cut.clone())),
                "{sheet}에 32,767자로 잘린 id 칸이 있어야 한다"
            );
            assert!(
                !ws.cells()
                    .any(|(_, _, v)| matches!(v, Data::String(s) if s.chars().count() > 32_767)),
                "{sheet}"
            );
        }
    }

    #[test]
    fn xlsx_comparison_export_survives_overlong_ids() {
        use calamine::{Data, Reader};
        let long: String = std::iter::repeat_n('가', 40_000).collect();
        let cut: String = long.chars().take(32_767).collect();
        let mk = |id: &str| {
            let mut r = report_with_setup();
            r.run.id = id.into();
            r.steps[0].step_id = long.clone();
            r.setup.as_mut().unwrap().steps[0].step_id = long.clone();
            r
        };
        let mut rd = read_xlsx(comparison_to_xlsx(&[mk("r1"), mk("r2")], 0));
        for sheet in ["Steps", "Step stats"] {
            let ws = rd.worksheet_range(sheet).unwrap();
            assert!(
                ws.cells().any(|(_, _, v)| v == &Data::String(cut.clone())),
                "{sheet}에 32,767자로 잘린 id 칸이 있어야 한다"
            );
        }
        let ws = rd.worksheet_range("Setup").unwrap();
        let first: Vec<String> = ws
            .rows()
            .filter_map(|row| match row.first() {
                Some(Data::String(s)) => Some(s.clone()),
                _ => None,
            })
            .collect();
        let p95: Vec<&String> = first
            .iter()
            .filter(|s| s.ends_with(" p95_ms") && s.chars().count() > 1_000)
            .collect();
        let err: Vec<&String> = first
            .iter()
            .filter(|s| s.ends_with(" error_count") && s.chars().count() > 1_000)
            .collect();
        assert_eq!(p95.len(), 1);
        assert_eq!(err.len(), 1);
        assert_eq!(p95[0].chars().count(), 32_767);
        assert_eq!(err[0].chars().count(), 32_767);
        assert_ne!(p95[0], err[0]);
    }

    #[test]
    fn xlsx_text_keeps_exact_limit_untouched() {
        let exact: String = std::iter::repeat_n('a', 32_767).collect();
        assert_eq!(xlsx_text(&exact), exact);
        let over: String = std::iter::repeat_n('a', 32_768).collect();
        assert_eq!(xlsx_text(&over).chars().count(), 32_767);
    }

    #[test]
    fn setup_label_keeps_suffix() {
        assert_eq!(setup_label("abc", " p95_ms"), "abc p95_ms");
        let long: String = std::iter::repeat_n('가', 40_000).collect();
        let l = setup_label(&long, " error_count");
        assert_eq!(l.chars().count(), 32_767);
        assert!(l.ends_with(" error_count"));
        assert_eq!(
            l.chars().take(32_755).collect::<String>(),
            long.chars().take(32_755).collect::<String>()
        );
    }

    #[test]
    fn step_stats_labels_truncate_overlong_step_id() {
        use calamine::{Data, Reader};
        let long: String = std::iter::repeat_n('가', 40_000).collect();
        let mut wb = Workbook::new();
        let ws = wb.add_worksheet();
        ws.set_name("Step stats").unwrap();
        write_step_stat_labels(ws, 1, &long, "p95_ms");
        let mut rd = read_xlsx(wb.save_to_buffer().unwrap());
        let r = rd.worksheet_range("Step stats").unwrap();
        assert_eq!(
            r.get_value((1, 0)),
            Some(&Data::String(xlsx_text(&long).to_string()))
        );
        assert_eq!(xlsx_text(&long).chars().count(), 32_767);
        assert_eq!(r.get_value((1, 1)), Some(&Data::String("p95_ms".into())));
    }

    fn compare_trio(missing_idx: usize) -> [ReportJson; 3] {
        let mut v = [
            split_run("A", false, 100),
            split_run("B", false, 100),
            split_run("C", false, 150),
        ];
        v[missing_idx] = split_run(["A", "B", "C"][missing_idx], true, 100);
        v
    }

    #[test]
    fn compare_skips_value_and_delta_when_either_side_missing() {
        use calamine::{Data, Reader};
        let blank = |v: Option<&Data>| matches!(v, None | Some(Data::Empty));
        // 가운데(B)가 값 없음. 열: A=1, B=2, C=3, Δ B=4, Δ C=5.
        let reports = compare_trio(1);
        let csv = String::from_utf8(comparison_to_csv(&reports, 0)).unwrap();
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines[0], "metric,A (base),B,C,delta_pct B,delta_pct C");
        assert_eq!(lines[1], "p50_ms,50.000,,75.000,,0.500000");
        assert_eq!(lines[2], "p90_ms,100.000,,150.000,,0.500000");
        assert_eq!(lines[3], "p95_ms,100.000,,150.000,,0.500000");
        assert!(lines[9].starts_with("rps,"));
        let mut wb = read_xlsx(comparison_to_xlsx(&reports, 0));
        let ws = wb.worksheet_range("Summary").unwrap();
        for row in 1..=8u32 {
            assert!(!blank(ws.get_value((row, 1))), "base row {row}");
            assert!(blank(ws.get_value((row, 2))), "B value row {row}");
            assert!(blank(ws.get_value((row, 4))), "Δ B row {row}");
            assert_eq!(
                ws.get_value((row, 5)),
                Some(&Data::String("▲ +50.0%".into())),
                "Δ C is in its own column, row {row}"
            );
        }
        let st = wb.worksheet_range("Steps").unwrap();
        assert!(blank(st.get_value((1, 2))));
        assert!(blank(st.get_value((1, 4))));
        assert_eq!(st.get_value((1, 5)), Some(&Data::String("▲ +50.0%".into())));
        // 기준(A)이 값 없음: 값 칸과 모든 Δ 칸이 빈 칸.
        let reports = compare_trio(0);
        let csv = String::from_utf8(comparison_to_csv(&reports, 0)).unwrap();
        assert_eq!(csv.lines().nth(1).unwrap(), "p50_ms,,50.000,75.000,,");
        let mut wb = read_xlsx(comparison_to_xlsx(&reports, 0));
        let ws = wb.worksheet_range("Summary").unwrap();
        assert!(blank(ws.get_value((1, 1))));
        assert!(blank(ws.get_value((1, 4))));
        assert!(blank(ws.get_value((1, 5))));
        let st = wb.worksheet_range("Steps").unwrap();
        assert!(blank(st.get_value((1, 1))));
        assert!(blank(st.get_value((1, 4))));
        assert!(blank(st.get_value((1, 5))));
        // 비교 run(C)이 값 없음: 그 값 칸과 Δ 칸만 빈 칸.
        let reports = compare_trio(2);
        let csv = String::from_utf8(comparison_to_csv(&reports, 0)).unwrap();
        assert_eq!(
            csv.lines().nth(1).unwrap(),
            "p50_ms,50.000,50.000,,0.000000,"
        );
        let mut wb = read_xlsx(comparison_to_xlsx(&reports, 0));
        let ws = wb.worksheet_range("Summary").unwrap();
        assert!(blank(ws.get_value((1, 3))));
        assert!(blank(ws.get_value((1, 5))));
        assert!(!blank(ws.get_value((1, 4))));
    }

    fn with_basis(mut r: ReportJson, b: crate::latency_basis::LatencyBasis) -> ReportJson {
        r.latency_basis = Some(crate::latency_basis::LatencyBasisBlock {
            selected: b,
            steps: None,
        });
        r
    }

    #[test]
    fn latency_basis_csv_block_is_last() {
        use crate::latency_basis::LatencyBasis;
        let plain = report_with_steps(vec![]);
        let base = String::from_utf8(report_to_csv(&plain)).unwrap();
        let got = String::from_utf8(report_to_csv(&with_basis(plain, LatencyBasis::Body))).unwrap();
        assert_eq!(got, format!("{base}\nlatency_basis,body\n"));
    }

    #[test]
    fn latency_basis_csv_block_follows_setup_block() {
        use crate::latency_basis::LatencyBasis;
        let plain = report_with_setup();
        let base = String::from_utf8(report_to_csv(&plain)).unwrap();
        let got =
            String::from_utf8(report_to_csv(&with_basis(plain, LatencyBasis::Header))).unwrap();
        assert_eq!(got, format!("{base}\nlatency_basis,header\n"));
    }

    fn with_connections(mut r: ReportJson, mode: &str, opened: Option<u64>) -> ReportJson {
        r.connections = Some(crate::connection_mode::ConnectionsReport {
            mode: mode.into(),
            opened,
        });
        r
    }

    #[test]
    fn connection_csv_block_is_last() {
        use crate::latency_basis::LatencyBasis;
        let plain = || report_with_steps(vec![]);
        let base = String::from_utf8(report_to_csv(&plain())).unwrap();
        let csv = |r: &ReportJson| String::from_utf8(report_to_csv(r)).unwrap();

        assert_eq!(
            csv(&with_connections(plain(), "reuse", Some(312))),
            format!("{base}\nconnection_mode,reuse\nconnections_opened_whole_run,312\n")
        );
        assert_eq!(
            csv(&with_connections(
                with_basis(plain(), LatencyBasis::Body),
                "per_iteration",
                None
            )),
            format!(
                "{base}\nlatency_basis,body\n\nconnection_mode,per_iteration\nconnections_opened_whole_run,\n"
            )
        );
        assert_eq!(
            csv(&with_connections(plain(), "reuse", Some(0))),
            format!("{base}\nconnection_mode,reuse\nconnections_opened_whole_run,0\n")
        );
    }

    #[test]
    fn connection_csv_block_in_setup_insights_stairs_and_request_mix() {
        let tail = "\n\nconnection_mode,reuse\nconnections_opened_whole_run,312\n";
        let with = |r: ReportJson| with_connections(r, "reuse", Some(312));
        let mut stairs = report_with_steps(vec![step("a", 10, 50)]);
        stairs.stair = Some(saturated_sample());
        for (name, csv) in [
            ("setup", report_to_csv(&with(report_with_setup()))),
            (
                "insights",
                report_to_insights_csv(&with(report_with_steps(vec![]))),
            ),
            ("stairs", report_to_stairs_csv(&with(stairs)).unwrap()),
            (
                "request mix",
                report_to_request_mix_csv(&with(mix_report_sample())).unwrap(),
            ),
        ] {
            let csv = String::from_utf8(csv).unwrap();
            assert!(csv.ends_with(tail), "{name}: {csv}");
        }
    }

    #[test]
    fn stairs_csv_connections_column() {
        let mut st = saturated_sample();
        st.steps[0].connections_opened = Some(42);
        st.steps[1].connections_opened = None;
        st.steps[2].connections_opened = Some(9);
        let mut r = report_with_steps(vec![step("a", 1, 1)]);
        r.stair = Some(st);
        let r = with_connections(r, "reuse", Some(312));
        let csv = String::from_utf8(report_to_stairs_csv(&r).unwrap()).unwrap();
        let lines: Vec<&str> = csv.lines().collect();
        assert!(
            lines[2].ends_with(",state,reasons,connections_opened"),
            "{}",
            lines[2]
        );
        assert!(lines[3].ends_with(",ok,,42"), "{}", lines[3]);
        assert!(lines[4].ends_with("p99 3.4×,"), "{}", lines[4]);
        assert_eq!(lines[5], "2,300,,,,,,,,,,not_measured,,");
    }

    #[test]
    fn latency_basis_stairs_and_insights_csv_blocks_are_last() {
        use crate::latency_basis::LatencyBasis;
        let mut plain = report_with_steps(vec![step("a", 10, 50)]);
        plain.stair = Some(saturated_sample());
        let base = String::from_utf8(report_to_stairs_csv(&plain).unwrap()).unwrap();
        let got = String::from_utf8(
            report_to_stairs_csv(&with_basis(plain, LatencyBasis::Body)).unwrap(),
        )
        .unwrap();
        assert_eq!(got, format!("{base}\nlatency_basis,body\n"));
        assert!(
            report_to_stairs_csv(&with_basis(report_with_steps(vec![]), LatencyBasis::Body))
                .is_none()
        );

        let mut with_ins = report_with_steps(vec![step("a", 10, 50)]);
        with_ins.insights = vec![crate::insights::Insight {
            step_id: Some("a".into()),
            metric: Some("p95_ms".into()),
            value: Some(50.0),
            ..insight("slowest_step", "info")
        }];
        for r in [with_ins, report_with_steps(vec![])] {
            let base = String::from_utf8(report_to_insights_csv(&r)).unwrap();
            let got = String::from_utf8(report_to_insights_csv(&with_basis(r, LatencyBasis::Body)))
                .unwrap();
            assert_eq!(got, format!("{base}\nlatency_basis,body\n"));
        }
    }

    #[test]
    fn latency_basis_xlsx_summary_row_follows_latency_sample() {
        use crate::latency_basis::LatencyBasis;
        use calamine::{Data, Reader};
        let plain = report_with_steps(vec![]);
        let mut wb = read_xlsx(report_to_xlsx(&plain, None));
        let ws = wb.worksheet_range("Summary").unwrap();
        let r = (0..=ws.end().unwrap().0)
            .find(|&r| ws.get_value((r, 0)) == Some(&Data::String("latency_sample".into())))
            .unwrap();
        assert!(is_blank(ws.get_value((r + 1, 0))));

        let mut wb = read_xlsx(report_to_xlsx(&with_basis(plain, LatencyBasis::Body), None));
        let ws = wb.worksheet_range("Summary").unwrap();
        let r = (0..=ws.end().unwrap().0)
            .find(|&r| ws.get_value((r, 0)) == Some(&Data::String("latency_sample".into())))
            .unwrap();
        assert_eq!(
            ws.get_value((r + 1, 0)),
            Some(&Data::String("latency_basis".into()))
        );
        assert_eq!(ws.get_value((r + 1, 1)), Some(&Data::String("body".into())));
        assert!(is_blank(ws.get_value((r + 2, 0))));
    }

    #[test]
    fn connection_xlsx_summary_rows() {
        use crate::latency_basis::LatencyBasis;
        use calamine::{Data, Reader};
        let summary = |r: &ReportJson| {
            read_xlsx(report_to_xlsx(r, None))
                .worksheet_range("Summary")
                .unwrap()
        };
        let row_of = |ws: &calamine::Range<Data>, name: &str| {
            (0..=ws.end().unwrap().0)
                .find(|&r| ws.get_value((r, 0)) == Some(&Data::String(name.into())))
        };
        let plain = || report_with_steps(vec![]);
        for (basis, opened, want) in [
            (
                Some(LatencyBasis::Body),
                Some(312),
                Some(Data::Float(312.0)),
            ),
            (None, Some(312), Some(Data::Float(312.0))),
            (None, None, None),
            (None, Some(0), Some(Data::Float(0.0))),
        ] {
            let mut r = with_connections(plain(), "reuse", opened);
            if let Some(b) = basis {
                r = with_basis(r, b);
            }
            let ws = summary(&r);
            let before = if basis.is_some() {
                "latency_basis"
            } else {
                "latency_sample"
            };
            let at = row_of(&ws, before).unwrap() + 1;
            assert_eq!(
                ws.get_value((at, 0)),
                Some(&Data::String("connection_mode".into()))
            );
            assert_eq!(ws.get_value((at, 1)), Some(&Data::String("reuse".into())));
            assert_eq!(
                ws.get_value((at + 1, 0)),
                Some(&Data::String("connections_opened_whole_run".into()))
            );
            match &want {
                Some(v) => assert_eq!(ws.get_value((at + 1, 1)), Some(v)),
                None => assert!(is_blank(ws.get_value((at + 1, 1)))),
            }
            assert!(is_blank(ws.get_value((at + 2, 0))));
        }

        for r in [plain(), with_basis(plain(), LatencyBasis::Body)] {
            let ws = summary(&r);
            assert_eq!(row_of(&ws, "connection_mode"), None);
            assert_eq!(row_of(&ws, "connections_opened_whole_run"), None);
        }
    }

    #[test]
    fn connection_xlsx_stairs_column() {
        use calamine::{Data, Reader};
        let plain = || {
            let mut st = saturated_sample();
            st.steps[0].connections_opened = Some(42);
            st.steps[1].connections_opened = None;
            st.steps[2].connections_opened = Some(9);
            let mut r = report_with_steps(vec![step("a", 1, 1)]);
            r.stair = Some(st);
            r
        };
        let stairs = |r: &ReportJson| {
            read_xlsx(report_to_xlsx(r, None))
                .worksheet_range("Stairs")
                .unwrap()
        };
        let reasons = |ws: &calamine::Range<Data>| {
            assert_eq!(ws.get_value((2, 14)), Some(&Data::String("reasons".into())));
            assert_eq!(
                ws.get_value((4, 14)),
                Some(&Data::String(
                    "달성 93.0% · dropped 12 · 오류 2.0% · p99 3.4×".into()
                ))
            );
        };

        let ws = stairs(&with_connections(plain(), "reuse", Some(312)));
        reasons(&ws);
        assert_eq!(
            ws.get_value((2, 15)),
            Some(&Data::String("connections_opened".into()))
        );
        assert_eq!(ws.get_value((3, 15)), Some(&Data::Float(42.0)));
        assert!(is_blank(ws.get_value((4, 15))), "값 없음");
        assert!(is_blank(ws.get_value((5, 15))), "측정 안 된 계단");

        let ws = stairs(&plain());
        reasons(&ws);
        for r in 2..=5 {
            assert!(is_blank(ws.get_value((r, 15))), "row {r}");
        }
    }

    fn lb_trio() -> Vec<ReportJson> {
        use crate::latency_basis::LatencyBasis;
        let mut a = report_with_steps(vec![]);
        a.run.id = "A".into();
        let mut b = report_with_steps(vec![]);
        b.run.id = "B".into();
        let mut c = report_with_steps(vec![]);
        c.run.id = "C".into();
        vec![
            a,
            with_basis(b, LatencyBasis::Body),
            with_basis(c, LatencyBasis::Header),
        ]
    }

    #[test]
    fn latency_basis_comparison_exports() {
        use calamine::{Data, Reader};
        let reports = lb_trio();
        let csv = String::from_utf8(comparison_to_csv(&reports, 0)).unwrap();
        assert_eq!(
            csv.lines().last(),
            Some("latency_basis,header,body,header,,")
        );
        let mut wb = read_xlsx(comparison_to_xlsx(&reports, 0));
        let runs = wb.worksheet_range("Runs").unwrap();
        let c = (0..20u32)
            .find(|&c| runs.get_value((0, c)) == Some(&Data::String("latency_sample".into())))
            .unwrap();
        assert_eq!(
            runs.get_value((0, c + 1)),
            Some(&Data::String("latency_basis".into()))
        );
        for (row, want) in [(1, "header"), (2, "body"), (3, "header")] {
            assert_eq!(
                runs.get_value((row, c + 1)),
                Some(&Data::String(want.into()))
            );
        }
        let ins = String::from_utf8(comparison_to_insights_csv(&reports)).unwrap();
        assert!(ins.ends_with("\nrun_id,latency_basis\nA,header\nB,body\nC,header\n"));

        let plain: Vec<ReportJson> = reports
            .into_iter()
            .map(|mut r| {
                r.latency_basis = None;
                r
            })
            .collect();
        assert!(
            !String::from_utf8(comparison_to_csv(&plain, 0))
                .unwrap()
                .contains("latency_basis")
        );
        assert!(
            !String::from_utf8(comparison_to_insights_csv(&plain))
                .unwrap()
                .contains("latency_basis")
        );
        let mut wb = read_xlsx(comparison_to_xlsx(&plain, 0));
        let runs = wb.worksheet_range("Runs").unwrap();
        assert!(is_blank(runs.get_value((0, c + 1))));
    }

    #[test]
    fn latency_basis_comparison_row_follows_steady_basis_row() {
        use calamine::{Data, Reader};
        let mut reports = lb_trio();
        reports[0].basis = Some(basis_block(
            crate::steady::Basis::Steady,
            crate::steady::BasisState::Measured,
            None,
        ));
        let csv = String::from_utf8(comparison_to_csv(&reports, 0)).unwrap();
        let lines: Vec<&str> = csv.lines().collect();
        assert!(lines[lines.len() - 2].starts_with("basis,"));
        assert!(lines[lines.len() - 1].starts_with("latency_basis,"));
        let mut wb = read_xlsx(comparison_to_xlsx(&reports, 0));
        let runs = wb.worksheet_range("Runs").unwrap();
        for (c, h) in [(6, "basis"), (7, "latency_sample"), (8, "latency_basis")] {
            assert_eq!(runs.get_value((0, c)), Some(&Data::String(h.into())));
        }
    }

    /// A = 방식 없는 옛 run, B = 이어 쓰기 312개, C = 반복마다 새 연결(수 모름).
    fn connection_trio() -> Vec<ReportJson> {
        let mut trio: Vec<ReportJson> = lb_trio()
            .into_iter()
            .zip([
                None,
                Some(("reuse", Some(312))),
                Some(("per_iteration", None)),
            ])
            .map(|(r, c)| match c {
                Some((mode, opened)) => with_connections(r, mode, opened),
                None => r,
            })
            .collect();
        // `lb_trio`의 A만 기준 블록이 없다.
        trio[0].latency_basis = trio[2].latency_basis.clone();
        trio
    }

    /// `Runs` 시트에서 머리글 `name`의 열.
    fn runs_col(runs: &calamine::Range<calamine::Data>, name: &str) -> Option<u32> {
        (0..20u32).find(|&c| runs.get_value((0, c)) == Some(&calamine::Data::String(name.into())))
    }

    fn assert_connection_exports(reports: &[ReportJson], after: &str) {
        use calamine::{Data, Reader};
        let csv = String::from_utf8(comparison_to_csv(reports, 0)).unwrap();
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(
            lines[lines.len() - 2..],
            [
                "connection_mode,,reuse,per_iteration,,",
                "connections_opened_whole_run,,312,,,",
            ]
        );
        let ins = String::from_utf8(comparison_to_insights_csv(reports)).unwrap();
        assert!(
            ins.ends_with(
                "\n\nrun_id,connection_mode,connections_opened_whole_run\nA,,\nB,reuse,312\nC,per_iteration,\n"
            ),
            "{ins}"
        );
        let mut wb = read_xlsx(comparison_to_xlsx(reports, 0));
        let runs = wb.worksheet_range("Runs").unwrap();
        let c = runs_col(&runs, after).expect(after);
        let text = |s: &str| Some(Data::String(s.into()));
        assert_eq!(runs.get_value((0, c + 1)).cloned(), text("connection_mode"));
        assert_eq!(
            runs.get_value((0, c + 2)).cloned(),
            text("connections_opened_whole_run")
        );
        assert!(is_blank(runs.get_value((1, c + 1))));
        assert!(is_blank(runs.get_value((1, c + 2))));
        assert_eq!(runs.get_value((2, c + 1)).cloned(), text("reuse"));
        assert_eq!(runs.get_value((2, c + 2)), Some(&Data::Float(312.0)));
        assert_eq!(runs.get_value((3, c + 1)).cloned(), text("per_iteration"));
        assert!(is_blank(runs.get_value((3, c + 2))));
    }

    #[test]
    fn connection_comparison_exports() {
        assert_connection_exports(&connection_trio(), "latency_basis");
    }

    #[test]
    fn connection_comparison_follows_steady_basis_column() {
        let mut reports = connection_trio();
        reports[0].basis = Some(basis_block(
            crate::steady::Basis::Steady,
            crate::steady::BasisState::Measured,
            None,
        ));
        assert_connection_exports(&reports, "latency_basis");
    }

    #[test]
    fn connection_comparison_without_latency_basis() {
        let mut reports = connection_trio();
        for r in &mut reports {
            r.latency_basis = None;
        }
        assert_connection_exports(&reports, "latency_sample");
    }

    #[test]
    fn connection_comparison_zero_opened_is_a_number() {
        use calamine::{Data, Reader};
        let mut reports = connection_trio();
        reports[1].connections.as_mut().expect("B").opened = Some(0);
        let csv = String::from_utf8(comparison_to_csv(&reports, 0)).unwrap();
        assert_eq!(
            csv.lines().last(),
            Some("connections_opened_whole_run,,0,,,")
        );
        let ins = String::from_utf8(comparison_to_insights_csv(&reports)).unwrap();
        assert!(ins.ends_with("\nB,reuse,0\nC,per_iteration,\n"), "{ins}");
        let mut wb = read_xlsx(comparison_to_xlsx(&reports, 0));
        let runs = wb.worksheet_range("Runs").unwrap();
        let c = runs_col(&runs, "connections_opened_whole_run").expect("머리글");
        assert_eq!(runs.get_value((2, c)), Some(&Data::Float(0.0)));
    }

    #[test]
    fn connection_comparison_old_runs_have_nothing_new() {
        use calamine::Reader;
        let reports = lb_trio();
        for bytes in [
            comparison_to_csv(&reports, 0),
            comparison_to_insights_csv(&reports),
        ] {
            let text = String::from_utf8(bytes).unwrap();
            assert!(!text.contains("connection"), "{text}");
        }
        let mut wb = read_xlsx(comparison_to_xlsx(&reports, 0));
        let runs = wb.worksheet_range("Runs").unwrap();
        assert_eq!(runs_col(&runs, "connection_mode"), None);
        assert_eq!(runs_col(&runs, "connections_opened_whole_run"), None);
    }

    // ---- 스텝별 실패 종류 묶음(CSV)·시트(XLSX) — A2 ----

    fn kinds_of(pairs: &[(&str, u64)]) -> Option<BTreeMap<String, u64>> {
        Some(pairs.iter().map(|(k, v)| (k.to_string(), *v)).collect())
    }

    fn kind_step(id: &str, errors: u64, kinds: Option<BTreeMap<String, u64>>) -> ReportStep {
        let mut s = step(id, 1000, 50);
        s.error_count = errors;
        s.failure_kinds = kinds;
        s
    }

    /// 스텝 표(`*` 줄까지) 뒤의 글자 — 스텝 표 안에는 빈 줄이 없다.
    fn after_steps_table(csv: &str) -> &str {
        csv.split_once("\n\n").map_or("", |(_, rest)| rest)
    }

    #[test]
    fn csv_appends_failure_kind_block_sorted() {
        let r = report_with_steps(vec![
            kind_step("01JLOGIN", 0, kinds_of(&[])),
            kind_step(
                "01JORDERS",
                208,
                kinds_of(&[("body_check", 196), ("http_status", 12)]),
            ),
            kind_step(
                "01JPAY",
                57,
                kinds_of(&[
                    ("timeout", 20),
                    ("status_assert", 14),
                    ("connect_refused", 11),
                    ("extract", 9),
                    ("blank_var", 3),
                ]),
            ),
        ]);
        let csv = String::from_utf8(report_to_csv(&r)).unwrap();
        assert_eq!(
            after_steps_table(&csv),
            "step_id,failure_kind,count\n\
             01JORDERS,body_check,196\n\
             01JORDERS,http_status,12\n\
             01JPAY,timeout,20\n\
             01JPAY,status_assert,14\n\
             01JPAY,connect_refused,11\n\
             01JPAY,extract,9\n\
             01JPAY,blank_var,3\n"
        );
    }

    #[test]
    fn csv_kinds_same_count_sorted_by_word() {
        let r = report_with_steps(vec![kind_step(
            "a",
            17,
            kinds_of(&[("timeout", 5), ("dns", 5), ("tls", 7)]),
        )]);
        let csv = String::from_utf8(report_to_csv(&r)).unwrap();
        assert_eq!(
            after_steps_table(&csv),
            "step_id,failure_kind,count\na,tls,7\na,dns,5\na,timeout,5\n"
        );
    }

    #[test]
    fn csv_not_recorded_rows_only_for_steps_with_errors() {
        let r = report_with_steps(vec![
            kind_step("a", 2, kinds_of(&[("body_check", 2)])),
            kind_step("b", 3, None),
            kind_step("c", 0, None),
        ]);
        let csv = String::from_utf8(report_to_csv(&r)).unwrap();
        assert_eq!(
            after_steps_table(&csv),
            "step_id,failure_kind,count\na,body_check,2\nb,not_recorded,\n"
        );
    }

    #[test]
    fn csv_kinds_block_header_only_when_no_errors() {
        let r = report_with_steps(vec![
            kind_step("a", 0, kinds_of(&[])),
            kind_step("b", 0, kinds_of(&[])),
        ]);
        let csv = String::from_utf8(report_to_csv(&r)).unwrap();
        assert_eq!(after_steps_table(&csv), "step_id,failure_kind,count\n");
    }

    #[test]
    fn csv_no_kinds_block_without_any_key() {
        let r = report_with_steps(vec![kind_step("a", 3, None), kind_step("b", 0, None)]);
        let csv = String::from_utf8(report_to_csv(&r)).unwrap();
        assert!(!csv.contains("failure_kind"), "{csv}");
        assert!(!csv.contains("\n\n"), "{csv}");
    }

    #[test]
    fn csv_kinds_block_before_setup_block() {
        let mut r = report_with_setup();
        r.steps[0].failure_kinds = kinds_of(&[]);
        r.steps[1].error_count = 4;
        let r = with_basis(r, LatencyBasis::Body);
        let csv = String::from_utf8(report_to_csv(&r)).unwrap();
        let expected = format!(
            "step_id,count,error_count,min_ms,mean_ms,p50_ms,p90_ms,p95_ms,p99_ms,max_ms,stdev_ms,capped\n\
             a,10,0,0.500,1.000,1.000,50.000,50.000,50.000,50.000,5.000,false\n\
             b,20,4,0.500,1.000,1.000,99.000,99.000,99.000,99.000,9.900,false\n\
             *,0,0,,,,,,,,,\n\
             \n\
             step_id,failure_kind,count\n\
             b,not_recorded,\n\
             \n\
             setup_ok,setup_failed,setup_interrupted\n\
             47,3,0\n\
             setup_step_id,count,error_count,p50_ms,p95_ms,max_ms,capped\n\
             {SETUP_ID_A},50,3,92,410,5004,false\n\
             {SETUP_ID_B},47,0,33,51,70,false\n\
             \n\
             latency_basis,body\n"
        );
        assert_eq!(csv, expected);
    }

    #[test]
    fn csv_kinds_step_id_guarded() {
        let r = report_with_steps(vec![kind_step("=cmd", 1, kinds_of(&[("timeout", 1)]))]);
        let csv = String::from_utf8(report_to_csv(&r)).unwrap();
        assert_eq!(
            after_steps_table(&csv),
            "step_id,failure_kind,count\n'=cmd,timeout,1\n"
        );
    }

    fn kinds_yaml() -> String {
        "version: 1
name: s
steps:
  - type: loop
    id: 01JLOOP
    name: 반복
    repeat: 2
    do:
      - type: http
        id: 01JORDERS
        name: 주문 조회
        request: { method: GET, url: \"http://x/orders\" }
  - type: http
    id: 01JPAY
    name: 결제
    request: { method: POST, url: \"http://x/pay\" }
"
        .to_string()
    }

    #[test]
    fn xlsx_failure_kinds_sheet_after_steps() {
        use calamine::{Data, Reader};
        let mut r = report_with_steps(vec![
            kind_step("01JLOGIN", 0, kinds_of(&[])),
            kind_step(
                "01JORDERS",
                208,
                kinds_of(&[("http_status", 12), ("body_check", 196)]),
            ),
            kind_step("01JPAY", 5, None),
            kind_step("01JGONE", 1, kinds_of(&[("timeout", 1)])),
        ]);
        r.scenario_yaml = kinds_yaml();
        let mut wb = read_xlsx(report_to_xlsx(&r, None));
        assert_eq!(
            wb.sheet_names(),
            vec!["Summary", "Steps", "FailureKinds", "Windows", "Status"]
        );
        let ws = wb.worksheet_range("FailureKinds").unwrap();
        for (c, h) in ["step_id", "name", "failure_kind", "label", "count"]
            .iter()
            .enumerate()
        {
            assert_eq!(cell(&ws, 0, c as u32), Some(&Data::String((*h).into())));
        }
        let s = |v: &str| Some(Data::String(v.into()));
        let rows: [[Option<Data>; 5]; 4] = [
            [
                s("01JORDERS"),
                s("주문 조회"),
                s("body_check"),
                s("본문 검사 실패"),
                Some(Data::Float(196.0)),
            ],
            [
                s("01JORDERS"),
                s("주문 조회"),
                s("http_status"),
                s("상태 코드 400 이상"),
                Some(Data::Float(12.0)),
            ],
            [
                s("01JPAY"),
                s("결제"),
                s("not_recorded"),
                s("기록 없음"),
                None,
            ],
            [
                s("01JGONE"),
                None,
                s("timeout"),
                s("요청 타임아웃"),
                Some(Data::Float(1.0)),
            ],
        ];
        for (i, row) in rows.iter().enumerate() {
            let r = 1 + i as u32;
            for (c, want) in row.iter().enumerate() {
                match want {
                    Some(w) => assert_eq!(cell(&ws, r, c as u32), Some(w), "({r}, {c})"),
                    None => assert!(is_blank(cell(&ws, r, c as u32)), "({r}, {c})"),
                }
            }
        }
        assert!(is_blank(cell(&ws, 5, 0)));
    }

    #[test]
    fn xlsx_failure_kinds_sheet_header_only_and_unreadable_yaml() {
        use calamine::{Data, Reader};
        // 오류 0인 run: 머리 줄만.
        let r = report_with_steps(vec![kind_step("a", 0, kinds_of(&[]))]);
        let mut wb = read_xlsx(report_to_xlsx(&r, None));
        let ws = wb.worksheet_range("FailureKinds").unwrap();
        assert_eq!(cell(&ws, 0, 4), Some(&Data::String("count".into())));
        assert!(is_blank(cell(&ws, 1, 0)));
        // 시나리오를 못 읽으면 이름 칸만 비고 나머지 칸은 찬다.
        let mut r = report_with_steps(vec![
            kind_step("a", 0, kinds_of(&[])),
            kind_step("b", 2, kinds_of(&[("timeout", 2)])),
        ]);
        r.scenario_yaml = "steps: [".into();
        assert!(handicap_engine::Scenario::from_yaml(&r.scenario_yaml).is_err());
        let mut wb = read_xlsx(report_to_xlsx(&r, None));
        let ws = wb.worksheet_range("FailureKinds").unwrap();
        assert_eq!(cell(&ws, 1, 0), Some(&Data::String("b".into())));
        assert!(is_blank(cell(&ws, 1, 1)));
        assert_eq!(cell(&ws, 1, 2), Some(&Data::String("timeout".into())));
        assert_eq!(cell(&ws, 1, 3), Some(&Data::String("요청 타임아웃".into())));
        assert_eq!(cell(&ws, 1, 4), Some(&Data::Float(2.0)));
        assert!(is_blank(cell(&ws, 2, 0)));
    }

    #[test]
    fn xlsx_no_failure_kinds_sheet_without_any_key() {
        use calamine::Reader;
        let r = report_with_steps(vec![kind_step("a", 3, None)]);
        let wb = read_xlsx(report_to_xlsx(&r, None));
        assert_eq!(
            wb.sheet_names(),
            vec!["Summary", "Steps", "Windows", "Status"]
        );
    }

    #[test]
    fn failure_kinds_not_in_comparison_or_other_basis() {
        use calamine::Reader;
        let keyed = |id: &str| {
            let mut r = report_with_steps(vec![kind_step("a", 3, kinds_of(&[("timeout", 3)]))]);
            r.run.id = id.into();
            r
        };
        let pair = [keyed("r1"), keyed("r2")];
        let csv = String::from_utf8(comparison_to_csv(&pair, 0)).unwrap();
        assert!(!csv.contains("failure_kind"), "{csv}");
        let wb = read_xlsx(comparison_to_xlsx(&pair, 0));
        assert!(!wb.sheet_names().iter().any(|n| n == "FailureKinds"));
        // 「다른 기준」 시트에도 넣지 않는다.
        let plain = report_with_steps(vec![kind_step("a", 3, None)]);
        let mut wb = read_xlsx(report_to_xlsx(&plain, Some(&keyed("r1"))));
        assert!(!wb.sheet_names().iter().any(|n| n == "FailureKinds"));
        let other = wb.worksheet_range("Other basis").unwrap();
        assert!(
            other
                .cells()
                .all(|(_, _, v)| v != &calamine::Data::String("failure_kind".into()))
        );
    }
}
