//! `request_mix` 설정의 검사와 계획 조립.

use std::collections::HashMap;

use super::counts::{Counts, StepCounts, step_counts};
use super::explain::{self, Fixed, Problem};
use super::schedule::ramp_tau;
use super::solve::{Solver, Table};
use super::{
    Entry, MAX_POINTS, MAX_RATE, MAX_REPEAT, MAX_ROW_URL_CHARS, MAX_ROWS, MAX_TOTAL_SECONDS, Point,
    RequestMix, Row, StepRef,
};
use crate::mix::MAX_FLOW_NAME_CHARS;
use crate::scenario::Scenario;
use crate::text_guard::is_forbidden_text_char;

/// 오류 글에 싣는 모르는 스텝 id의 길이.
const MAX_ID_CHARS_IN_ERROR: usize = 100;

#[derive(Debug, Clone, PartialEq)]
pub struct MixPlan {
    /// 시나리오의 흐름 순서. 흐름 나누기가 없으면 `[None]`.
    pub flows: Vec<Option<String>>,
    pub rows: Vec<PlanRow>,
    pub points: Vec<PointPlan>,
    /// 한 번의 구간.
    pub segments: Vec<FlowSegment>,
    /// `[줄][흐름]` — 흐름을 한 번 돌 때 그 줄의 횟수.
    pub counts: Vec<Vec<u32>>,
    /// 한 번의 길이.
    pub length_seconds: u32,
    pub repeat: u32,
    /// 모든 흐름을 더한 초당 시작 횟수의 최댓값.
    pub peak_starts: f64,
    pub total_seconds: u64,
    /// 첫 도착까지의 초(올림).
    pub first_arrival_seconds: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanRow {
    Steps(Vec<PlanStep>),
    /// 흐름 번호.
    Flow(usize),
    Start,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanStep {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PointPlan {
    pub name: String,
    pub at_seconds: u32,
    /// 줄마다 적은 초당 횟수.
    pub targets: Vec<f64>,
    /// 줄마다 나갈 초당 횟수.
    pub actual: Vec<f64>,
    /// 흐름마다 초당 시작 횟수.
    pub starts: Vec<f64>,
    pub problem: Option<Problem>,
}

/// 흐름마다 초당 시작 횟수가 `start`에서 `end`로 곧게 변하는 구간.
#[derive(Debug, Clone, PartialEq)]
pub struct FlowSegment {
    pub duration_seconds: u32,
    pub start: Vec<f64>,
    pub end: Vec<f64>,
}

impl FlowSegment {
    /// 모든 흐름을 더한 처음 값·초당 변화·길이·넓이.
    pub(super) fn sum(&self) -> SumSegment {
        let seconds = f64::from(self.duration_seconds);
        let start: f64 = self.start.iter().sum();
        let end: f64 = self.end.iter().sum();
        SumSegment {
            seconds,
            start,
            slope: (end - start) / seconds,
            area: (start + end) / 2.0 * seconds,
        }
    }
}

pub(super) struct SumSegment {
    pub(super) seconds: f64,
    pub(super) start: f64,
    pub(super) slope: f64,
    pub(super) area: f64,
}

impl MixPlan {
    /// `peak_starts`를 `starts_ceil`로 올린 값.
    pub fn peak_starts_ceil(&self) -> u32 {
        starts_ceil(self.peak_starts)
    }

    /// 줄마다 run 전체에서 나갈 횟수.
    pub fn expected_requests(&self) -> Vec<f64> {
        let points: Vec<(u32, &[f64])> = self
            .points
            .iter()
            .map(|p| (p.at_seconds, p.actual.as_slice()))
            .collect();
        let mut total = vec![0.0; self.rows.len()];
        for s in segments_of(&points, self.length_seconds) {
            let half = f64::from(s.duration_seconds) / 2.0;
            for (total, (a, b)) in total.iter_mut().zip(s.start.iter().zip(&s.end)) {
                *total += (a + b) * half;
            }
        }
        for t in &mut total {
            *t *= f64::from(self.repeat);
        }
        total
    }
}

/// 초당 시작 횟수를 정수로 올린 값(최소 1). 계산 끝자리 때문에 하나 커지지 않게 한다.
pub fn starts_ceil(per_second: f64) -> u32 {
    (per_second * (1.0 - 1e-9)).ceil().max(1.0) as u32
}

/// 시점 사이를 곧게 잇는다. 첫 시점 앞과 마지막 시점 뒤(`length_seconds`까지)는 그 값 그대로다.
pub fn segments_of(points: &[(u32, &[f64])], length_seconds: u32) -> Vec<FlowSegment> {
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return Vec::new();
    };
    let mut ends = vec![(0, first.1)];
    ends.extend_from_slice(points);
    ends.push((length_seconds, last.1));
    ends.windows(2)
        .filter(|w| w[1].0 > w[0].0)
        .map(|w| FlowSegment {
            duration_seconds: w[1].0 - w[0].0,
            start: w[0].1.to_vec(),
            end: w[1].1.to_vec(),
        })
        .collect()
}

/// 시작부터 `seconds`까지의 시작 횟수(모든 흐름). 끝난 뒤는 run 전체의 횟수다.
pub fn arrivals_until(segments: &[FlowSegment], repeat: u32, seconds: f64) -> f64 {
    let sums: Vec<SumSegment> = segments.iter().map(FlowSegment::sum).collect();
    let length: f64 = sums.iter().map(|s| s.seconds).sum();
    let area: f64 = sums.iter().map(|s| s.area).sum();
    // `NaN`도 0이다.
    if length <= 0.0 || seconds.is_nan() || seconds <= 0.0 {
        return 0.0;
    }
    let cycle = (seconds / length).floor();
    if cycle >= f64::from(repeat) {
        return area * f64::from(repeat);
    }
    let mut left = seconds - cycle * length;
    let mut total = cycle * area;
    for s in &sums {
        if left < s.seconds {
            return total + (s.start + 0.5 * s.slope * left) * left;
        }
        total += s.area;
        left -= s.seconds;
    }
    total
}

/// 시작 횟수의 합이 ½이 되는 시각(초). 도착 k는 합이 `k + ½`인 때다.
fn first_arrival(segments: &[FlowSegment], repeat: u32) -> Option<f64> {
    let sums: Vec<SumSegment> = segments.iter().map(FlowSegment::sum).collect();
    let mut before = 0.0;
    let mut at = 0.0;
    for _ in 0..repeat {
        for s in &sums {
            if s.area > 0.0 && 0.5 <= before + s.area {
                return Some(at + ramp_tau(s.start, s.slope, 0.5 - before, s.seconds));
            }
            before += s.area;
            at += s.seconds;
        }
    }
    None
}

/// 천 단위 쉼표.
fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// 설정을 검사하고 흐름별 시작 횟수를 구한다. `Err`는 사용자에게 보일 글이다.
/// 검사는 글마다 모든 줄(시점)을 훑은 뒤 다음 글로 넘어간다.
pub fn plan(scenario: &Scenario, mix: &RequestMix) -> Result<MixPlan, String> {
    if scenario.steps.is_empty() {
        return Err("본 스텝이 없는 시나리오는 요청별 목표로 실행할 수 없습니다".into());
    }
    let step_counts = step_counts(scenario);
    let (rows, counts) = plan_rows(&step_counts, &mix.rows)?;
    let length_seconds = check_times(mix)?;
    let targets = plan_targets(mix, &rows)?;

    let table = Table::new(&counts, step_counts.flows.len());
    let solver = Solver::new(&table);
    let mut pairs = None;
    let points: Vec<PointPlan> = mix
        .points
        .iter()
        .zip(targets)
        .map(|(point, targets)| {
            let starts = solver.solve(&targets);
            let actual = table.times(&starts);
            let problem = explain::cannot_make(&targets, &actual).then(|| {
                let pairs = pairs.get_or_insert_with(|| explain::pairs(&counts));
                let values = explain::raise(&table, &counts, &targets, &starts, &actual);
                let total_rps = (mix.entry == Entry::Share).then(|| request_sum(&rows, &values));
                Problem {
                    reasons: explain::reasons(pairs, &targets, &actual),
                    fixed: Fixed { values, total_rps },
                }
            });
            PointPlan {
                name: point.name.clone(),
                at_seconds: point.at_seconds,
                targets,
                actual,
                starts,
                problem,
            }
        })
        .collect();

    let ends: Vec<(u32, &[f64])> = points
        .iter()
        .map(|p| (p.at_seconds, p.starts.as_slice()))
        .collect();
    let segments = segments_of(&ends, length_seconds);
    let total_seconds = u64::from(length_seconds) * u64::from(mix.repeat);
    let arrivals = arrivals_until(&segments, mix.repeat, total_seconds as f64);
    let first = first_arrival(&segments, mix.repeat);
    let (true, Some(first)) = (arrivals > 0.5, first) else {
        return Err("보낼 요청이 없습니다".into());
    };
    let peak_starts = points
        .iter()
        .map(|p| p.starts.iter().sum())
        .fold(0.0, f64::max);
    Ok(MixPlan {
        flows: step_counts.flows.into_iter().map(|f| f.name).collect(),
        rows,
        points,
        segments,
        counts,
        length_seconds,
        repeat: mix.repeat,
        peak_starts,
        total_seconds,
        first_arrival_seconds: first.ceil() as u64,
    })
}

/// 요청 줄의 합(흐름·시작 줄은 요청 수가 아니다).
fn request_sum(rows: &[PlanRow], values: &[f64]) -> f64 {
    rows.iter()
        .zip(values)
        .filter(|(row, _)| matches!(row, PlanRow::Steps(_)))
        .map(|(_, v)| v)
        .sum()
}

/// 셋 가운데 하나만 적힌 줄.
enum RowKind<'a> {
    Steps(&'a [StepRef]),
    Flow(&'a str),
    Start,
}

fn row_kind(row: &Row) -> Option<RowKind<'_>> {
    match (&row.steps, &row.flow, row.start) {
        (Some(steps), None, None) => Some(RowKind::Steps(steps)),
        (None, Some(flow), None) => Some(RowKind::Flow(flow)),
        (None, None, Some(true)) => Some(RowKind::Start),
        _ => None,
    }
}

/// 줄 ↔ 스텝 검사. 줄마다 흐름별 횟수(`[줄][흐름]`)를 함께 낸다.
fn plan_rows(
    step_counts: &StepCounts,
    rows: &[Row],
) -> Result<(Vec<PlanRow>, Vec<Vec<u32>>), String> {
    if rows.is_empty() {
        return Err("줄이 하나 이상 필요합니다".into());
    }
    if rows.len() > MAX_ROWS {
        return Err(format!(
            "요청이 {MAX_ROWS}가지를 넘어 이 방식으로 실행할 수 없습니다"
        ));
    }
    let mut kinds = Vec::with_capacity(rows.len());
    for (i, row) in rows.iter().enumerate() {
        kinds.push(row_kind(row).ok_or_else(|| {
            format!(
                "{}번째 줄에는 steps·flow·start 가운데 하나만 적습니다",
                i + 1
            )
        })?);
    }
    let step_rows = || {
        kinds.iter().enumerate().filter_map(|(i, k)| match k {
            RowKind::Steps(steps) => Some((i + 1, *steps)),
            _ => None,
        })
    };
    if let Some((n, _)) = step_rows().find(|(_, steps)| steps.is_empty()) {
        return Err(format!("{n}번째 줄에 스텝이 없습니다"));
    }
    let too_long = |s: &StepRef| s.url.chars().count() > MAX_ROW_URL_CHARS;
    if let Some((n, _)) = step_rows().find(|(_, steps)| steps.iter().any(too_long)) {
        return Err(format!(
            "{n}번째 줄의 주소가 {}자를 넘습니다",
            grouped(MAX_ROW_URL_CHARS as u64)
        ));
    }

    let steps = &step_counts.steps;
    let index: HashMap<&str, usize> = steps
        .iter()
        .enumerate()
        .map(|(i, s)| (s.id.as_str(), i))
        .collect();
    // 줄에 적힌 차례대로 스텝 번호.
    let mut used = Vec::new();
    for (n, refs) in step_rows() {
        for r in refs {
            used.push(*index.get(r.id.as_str()).ok_or_else(|| {
                format!(
                    "{n}번째 줄의 스텝을 시나리오에서 찾을 수 없습니다: {}",
                    safe_id(&r.id)
                )
            })?);
        }
    }
    if let Some(&s) = used
        .iter()
        .find(|&&s| steps[s].counts == Counts::Conditional)
    {
        return Err(format!(
            "스텝 「{}」은 조건에 따라 달라 목표를 적을 수 없습니다",
            steps[s].name
        ));
    }
    if let Some(&s) = used.iter().find(|&&s| steps[s].counts == Counts::Never) {
        return Err(format!(
            "스텝 「{}」은 나가지 않는 요청이라 목표를 적을 수 없습니다",
            steps[s].name
        ));
    }
    let mut seen = vec![false; steps.len()];
    for &s in &used {
        if std::mem::replace(&mut seen[s], true) {
            return Err(format!("스텝 「{}」이 두 번 들어 있습니다", steps[s].name));
        }
    }

    let flows = &step_counts.flows;
    let mut flow_rows = Vec::new();
    for (i, kind) in kinds.iter().enumerate() {
        if let RowKind::Flow(name) = kind {
            let at = flows.iter().position(|f| f.name.as_deref() == Some(*name));
            flow_rows.push(at.ok_or_else(|| {
                format!("{}번째 줄의 흐름을 시나리오에서 찾을 수 없습니다", i + 1)
            })?);
        }
    }
    if let Some(f) = flow_rows.iter().find(|&&f| !flows[f].needs_flow_row) {
        return Err(format!(
            "{}번째 흐름에는 목표를 적을 수 있는 요청이 있어 흐름 줄을 쓸 수 없습니다",
            f + 1
        ));
    }
    let mut flow_seen = vec![false; flows.len()];
    for &f in &flow_rows {
        if std::mem::replace(&mut flow_seen[f], true) {
            return Err(format!("{}번째 흐름의 줄이 두 번 들어 있습니다", f + 1));
        }
    }
    let start_rows = kinds.iter().filter(|k| matches!(k, RowKind::Start)).count();
    if start_rows > 0 && !step_counts.needs_start_row {
        return Err(
            "시작 줄은 흐름 나누기가 없고 목표를 적을 수 있는 요청도 없는 시나리오에만 쓸 수 있습니다"
                .into(),
        );
    }
    let missing = steps
        .iter()
        .zip(&seen)
        .find(|(s, seen)| !**seen && matches!(s.counts, Counts::PerFlow(_)));
    if let Some((s, _)) = missing {
        return Err(format!("스텝 「{}」의 목표가 없습니다", s.name));
    }
    let missing = flows
        .iter()
        .zip(&flow_seen)
        .position(|(f, s)| f.needs_flow_row && !s);
    if let Some(f) = missing {
        return Err(format!(
            "{}번째 흐름에는 목표를 적을 수 있는 요청이 없어 흐름 줄이 필요합니다",
            f + 1
        ));
    }
    if start_rows > 1 {
        return Err("시작 줄은 하나만 쓸 수 있습니다".into());
    }

    let (mut used, mut flow_rows) = (used.into_iter(), flow_rows.into_iter());
    let mut plan_rows = Vec::with_capacity(kinds.len());
    let mut table = Vec::with_capacity(kinds.len());
    for kind in &kinds {
        let mut row = vec![0u32; flows.len()];
        plan_rows.push(match kind {
            RowKind::Steps(refs) => PlanRow::Steps(
                used.by_ref()
                    .take(refs.len())
                    .map(|s| {
                        if let Counts::PerFlow(counts) = &steps[s].counts {
                            for (row, c) in row.iter_mut().zip(counts) {
                                *row = row.saturating_add(*c);
                            }
                        }
                        PlanStep {
                            id: steps[s].id.clone(),
                            name: steps[s].name.clone(),
                        }
                    })
                    .collect(),
            ),
            RowKind::Flow(_) => {
                let f = flow_rows.next().unwrap_or_default();
                row[f] = 1;
                PlanRow::Flow(f)
            }
            RowKind::Start => {
                row[0] = 1;
                PlanRow::Start
            }
        });
        table.push(row);
    }
    Ok((plan_rows, table))
}

fn safe_id(id: &str) -> String {
    id.chars()
        .take(MAX_ID_CHARS_IN_ERROR)
        .map(|c| if is_forbidden_text_char(c) { '?' } else { c })
        .collect()
}

/// 시점 수·이름·시각과 반복. 한 번의 길이를 낸다.
fn check_times(mix: &RequestMix) -> Result<u32, String> {
    let points = &mix.points;
    if !(1..=MAX_POINTS).contains(&points.len()) {
        return Err(format!("시점은 1개 이상 {MAX_POINTS}개 이하여야 합니다"));
    }
    for (i, point) in points.iter().enumerate() {
        let n = i + 1;
        if point.name.chars().count() > MAX_FLOW_NAME_CHARS {
            return Err(format!(
                "{n}번째 시점의 이름은 {MAX_FLOW_NAME_CHARS}자 이하여야 합니다"
            ));
        }
    }
    for (i, point) in points.iter().enumerate() {
        let n = i + 1;
        if point.name.chars().any(is_forbidden_text_char) {
            return Err(format!(
                "{n}번째 시점의 이름에 쓸 수 없는 글자(제어·방향 제어·줄 구분 문자)가 있습니다"
            ));
        }
    }
    let length = if let [only] = points.as_slice() {
        if only.at_seconds != 0 {
            return Err("시점이 하나면 at_seconds는 0이어야 합니다".into());
        }
        mix.length_seconds
            .filter(|l| *l >= 1)
            .ok_or("시점이 하나면 length_seconds(1 이상)가 필요합니다")?
    } else {
        let late = points
            .windows(2)
            .position(|w| w[1].at_seconds <= w[0].at_seconds);
        if let Some(i) = late {
            return Err(format!(
                "{}번째 시점의 시각은 앞 시점보다 뒤여야 합니다",
                i + 2
            ));
        }
        if mix.length_seconds.is_some() {
            return Err("시점이 둘 이상이면 length_seconds를 쓸 수 없습니다".into());
        }
        points[points.len() - 1].at_seconds
    };
    if !(1..=MAX_REPEAT).contains(&mix.repeat) {
        return Err(format!(
            "반복은 1 이상 {} 이하여야 합니다",
            grouped(u64::from(MAX_REPEAT))
        ));
    }
    if u64::from(length) * u64::from(mix.repeat) > MAX_TOTAL_SECONDS {
        return Err(format!(
            "전체 길이는 {}초({}일) 이하여야 합니다",
            grouped(MAX_TOTAL_SECONDS),
            MAX_TOTAL_SECONDS / 86_400
        ));
    }
    Ok(length)
}

/// 값 검사와 시점마다 줄별 초당 목표.
fn plan_targets(mix: &RequestMix, rows: &[PlanRow]) -> Result<Vec<Vec<f64>>, String> {
    let points = &mix.points;
    let share = mix.entry == Entry::Share;
    let max = grouped(MAX_RATE as u64);
    let nth = |bad: &dyn Fn(&Point) -> bool| points.iter().position(bad).map(|i| i + 1);
    if let Some(n) = nth(&|p| p.values.len() != rows.len()) {
        return Err(format!("{n}번째 시점의 값 개수가 줄 개수와 다릅니다"));
    }
    let in_range = |v: &f64| (0.0..=MAX_RATE).contains(v);
    if let Some(n) = nth(&|p| !p.values.iter().chain(&p.total_rps).all(in_range)) {
        return Err(format!("{n}번째 시점의 값은 0 이상 {max} 이하여야 합니다"));
    }
    if share {
        if let Some(n) = nth(&|p| p.total_rps.is_none()) {
            return Err(format!("{n}번째 시점에 total_rps가 필요합니다"));
        }
    } else if nth(&|p| p.total_rps.is_some()).is_some() {
        return Err("횟수로 적을 때는 total_rps를 쓸 수 없습니다".into());
    }
    let total = |p: &Point| p.total_rps.unwrap_or_default();
    if let Some(n) = nth(&|p| total(p) > 0.0 && request_sum(rows, &p.values) <= 0.0) {
        return Err(format!("{n}번째 시점의 비율 합이 0입니다"));
    }
    // 비율로 나눈 값을 다시 더하면 끝자리가 커질 수 있어 요청 줄의 합은 적은 전체로 센다.
    let point_sum = |p: &Point| {
        if !share {
            return p.values.iter().sum::<f64>();
        }
        let others = rows.iter().zip(&p.values);
        let starts = others.filter(|(row, _)| !matches!(row, PlanRow::Steps(_)));
        total(p) + starts.map(|(_, v)| v).sum::<f64>()
    };
    if let Some(n) = nth(&|p| point_sum(p) > MAX_RATE) {
        return Err(format!("{n}번째 시점의 합이 {max}을 넘습니다"));
    }
    if points.iter().all(|p| p.values.iter().all(|v| *v <= 0.0)) {
        return Err("적어도 한 시점에 0보다 큰 값이 있어야 합니다".into());
    }
    Ok(points
        .iter()
        .map(|p| {
            if !share {
                return p.values.clone();
            }
            let (total, sum) = (total(p), request_sum(rows, &p.values));
            rows.iter()
                .zip(&p.values)
                .map(|(row, v)| match row {
                    PlanRow::Steps(_) if sum > 0.0 => total * v / sum,
                    PlanRow::Steps(_) => 0.0,
                    PlanRow::Flow(_) | PlanRow::Start => *v,
                })
                .collect()
        })
        .collect())
}
