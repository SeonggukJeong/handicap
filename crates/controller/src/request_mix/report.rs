//! 리포트의 요청별 목표·흐름 나누기 숫자(순수 계산).

use std::collections::HashMap;

use handicap_engine::Scenario;
use handicap_engine::mix::{flow_label, main_mix};
use serde::{Deserialize, Serialize};

use super::{Snapshot, SnapshotPoint, SnapshotRow};
use crate::latency_stats::{LatencyStats, latency_stats, value_at_milli_capped};
use crate::report::parse_status_counts;
use crate::sample::{SampleBlock, SplitHist, decode_split};
use crate::store::metrics::{IfBranchRow, WindowWithHdr};
use crate::store::open_loop::OpenLoopTotal;

/// 요청별 목표의 목표·실제 숫자.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MixReport {
    /// 시나리오의 흐름 순서. 흐름 나누기가 없으면 `[null]`.
    pub flows: Vec<Option<String>>,
    pub points: Vec<SnapshotPoint>,
    /// 한 번의 길이.
    pub length_seconds: u32,
    pub repeat: u32,
    /// 초의 구간을 가르는 기준 시각.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at_ms: Option<i64>,
    pub rows: Vec<MixRow>,
    pub segments: Vec<MixSegment>,
}

/// 줄 하나의 run 전체 숫자. 흐름 줄·시작 줄의 `sent`는 시작한 수다.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MixRow {
    pub row: SnapshotRow,
    pub target: f64,
    pub planned: f64,
    pub started: u64,
    pub sent: u64,
    /// 보낸 것 가운데 오류.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub errors: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stats: Option<LatencyStats>,
    pub seconds: Vec<MixSecond>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MixSecond {
    pub ts_second: i64,
    pub sent: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub errors: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p95_us: Option<u64>,
    /// `p95_us`의 순위 표본이 60초 칸에 있다.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub capped: bool,
}

/// `from`·`to` = 시점 번호. 첫 시점 앞은 `from` 없음, 시점이 하나면 `to` 없음.
/// 구간의 목표와 보낸 수는 같은 초들(구간 안에서 시작한 초)을 센다.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MixSegment {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<u32>,
    /// 한 번 안의 `[start_seconds, end_seconds)`.
    pub start_seconds: u32,
    pub end_seconds: u32,
    /// `MixReport.rows`와 같은 순서·개수.
    pub rows: Vec<MixSegmentRow>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MixSegmentRow {
    /// `sent`가 세는 초들의 목표. 부하가 정각 초에 시작했으면 시점 사이의 넓이와 같다.
    pub target: f64,
    pub planned: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sent: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub errors: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p95_us: Option<u64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub capped: bool,
}

pub struct MixInput<'a> {
    pub windows: &'a [WindowWithHdr],
    /// `Snapshot.flows` 순서의 시작한 수.
    pub flow_starts: &'a [u64],
    /// 시작 줄의 초별 값에만 쓴다.
    pub launched: &'a [OpenLoopTotal],
    pub started_at_ms: Option<i64>,
    pub sample: SampleBlock,
}

/// run에 고정한 스냅샷과 창 행으로 줄마다 목표·실제를 셈한다. 목표는 다시 계산하지 않는다.
pub fn build(snapshot: &Snapshot, input: &MixInput<'_>) -> MixReport {
    let started_at_ms = input.started_at_ms.or_else(|| {
        let first = input.windows.iter().map(|w| w.ts_second).min()?;
        Some(first.saturating_mul(1_000))
    });
    let mut segments = empty_segments(snapshot);
    let clock = Clock {
        started_at_ms: started_at_ms.unwrap_or_default(),
        length_ms: i64::from(snapshot.length_seconds) * 1_000,
        repeat: i64::from(snapshot.repeat),
        ends_ms: segments
            .iter()
            .map(|s| i64::from(s.end_seconds) * 1_000)
            .collect(),
    };
    let windows_by_row = windows_by_row(snapshot, input.windows);

    let rows = snapshot
        .rows
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let started = snapshot.counts.get(i).map_or(0, |counts| {
                counts
                    .iter()
                    .zip(input.flow_starts)
                    .fold(0u64, |sum, (c, n)| {
                        sum.saturating_add(u64::from(*c).saturating_mul(*n))
                    })
            });
            let mut out = MixRow {
                row: row.clone(),
                target: segments.iter().map(|s| s.rows[i].target).sum(),
                planned: segments.iter().map(|s| s.rows[i].planned).sum(),
                started,
                sent: started,
                errors: None,
                stats: None,
                seconds: Vec::new(),
            };
            match row {
                SnapshotRow::Steps(_) => fill_steps(
                    &mut out,
                    &mut segments,
                    i,
                    &windows_by_row[i],
                    input,
                    &clock,
                ),
                SnapshotRow::Start(_) => {
                    let clock = started_at_ms.map(|_| &clock);
                    fill_start(&mut out, &mut segments, i, input, clock);
                }
                SnapshotRow::Flow(_) => {}
            }
            out.seconds.sort_by_key(|s| s.ts_second);
            out
        })
        .collect();
    // 줄의 값은 위에서 시점의 넓이로 이미 정했다. 여기서는 구간 값만 옮긴다.
    cover_held_seconds(&mut segments, snapshot, clock.lead_seconds());

    MixReport {
        flows: snapshot.flows.clone(),
        points: snapshot.points.clone(),
        length_seconds: snapshot.length_seconds,
        repeat: snapshot.repeat,
        started_at_ms,
        rows,
        segments,
    }
}

/// 구간과 줄마다의 목표·나갈 횟수(구간의 넓이 × 반복). 실제 숫자는 비어 있다.
fn empty_segments(snapshot: &Snapshot) -> Vec<MixSegment> {
    // (시점 번호, 시점)의 짝. 값이 없는 쪽은 다른 쪽 시점의 값을 그대로 쓴다.
    let mut ends: Vec<(Option<usize>, Option<usize>, u32, u32)> = Vec::new();
    let points = &snapshot.points;
    if let Some(first) = points.first()
        && first.at_seconds > 0
    {
        ends.push((None, Some(0), 0, first.at_seconds));
    }
    for (i, pair) in points.windows(2).enumerate() {
        ends.push((Some(i), Some(i + 1), pair[0].at_seconds, pair[1].at_seconds));
    }
    if points.len() == 1 {
        ends.push((Some(0), None, 0, snapshot.length_seconds));
    }
    ends.into_iter()
        .filter(|(_, _, start, end)| end > start)
        .filter_map(|(from, to, start, end)| {
            let a = &points[from.or(to)?];
            let b = &points[to.or(from)?];
            let scale = f64::from(end - start) * f64::from(snapshot.repeat) / 2.0;
            let area = |a: &[f64], b: &[f64], i: usize| {
                (a.get(i).copied().unwrap_or(0.0) + b.get(i).copied().unwrap_or(0.0)) * scale
            };
            Some(MixSegment {
                from: from.map(|i| i as u32),
                to: to.map(|i| i as u32),
                start_seconds: start,
                end_seconds: end,
                rows: (0..snapshot.rows.len())
                    .map(|i| MixSegmentRow {
                        target: area(&a.targets, &b.targets, i),
                        planned: area(&a.actual, &b.actual, i),
                        sent: None,
                        errors: None,
                        p95_us: None,
                        capped: false,
                    })
                    .collect(),
            })
        })
        .collect()
}

/// 구간의 목표·나갈 횟수를 시점 사이의 넓이에서 그 구간에 든 초들의 넓이로 옮긴다. 초는 시작
/// `lead`초(1초 미만) 뒤부터 1초씩이라, 경계마다 뒤 구간의 앞머리가 앞 구간에 든다.
fn cover_held_seconds(segments: &mut [MixSegment], snapshot: &Snapshot, lead: f64) {
    // 구간 앞 `lead`초의 (목표, 나갈 횟수).
    let head = |segment: &MixSegment, row: usize| -> (f64, f64) {
        let from = segment.from.or(segment.to);
        let to = segment.to.or(segment.from);
        let length = f64::from(segment.end_seconds - segment.start_seconds);
        let area = |pick: fn(&SnapshotPoint) -> &[f64]| {
            let value = |i: Option<u32>| {
                i.and_then(|i| snapshot.points.get(i as usize))
                    .and_then(|p| pick(p).get(row))
                    .copied()
                    .unwrap_or(0.0)
            };
            let (a, b) = (value(from), value(to));
            lead * (a + (b - a) * lead / (2.0 * length))
        };
        (area(|p| &p.targets), area(|p| &p.actual))
    };
    let repeat = f64::from(snapshot.repeat);
    let last = segments.len().saturating_sub(1);
    for row in 0..snapshot.rows.len() {
        let Some(first) = segments.first().map(|s| head(s, row)) else {
            return;
        };
        let mut own = first;
        for s in 0..segments.len() {
            let next = segments.get(s + 1).map_or(first, |n| head(n, row));
            let cell = &mut segments[s].rows[row];
            cell.target += repeat * (next.0 - own.0);
            cell.planned += repeat * (next.1 - own.1);
            // 첫 구간은 시작보다 앞선 초를 품고, run 끝 뒤에는 도착이 없다.
            if s == 0 {
                cell.target += first.0;
                cell.planned += first.1;
            }
            if s == last {
                cell.target -= first.0;
                cell.planned -= first.1;
            }
            own = next;
        }
    }
}

/// 초가 어느 구간에서 시작했는지.
struct Clock {
    started_at_ms: i64,
    length_ms: i64,
    repeat: i64,
    /// 구간마다 한 번 안의 끝(ms), 오름차순.
    ends_ms: Vec<i64>,
}

impl Clock {
    /// 시작에서 그 뒤 첫 초의 시작까지(초, 1 미만). 시작 시각을 모르면 0.
    fn lead_seconds(&self) -> f64 {
        // 부호를 바꾸기 전에 나머지를 내야 `i64::MIN`에서 넘치지 않는다.
        let ms = (1_000 - self.started_at_ms.rem_euclid(1_000)) % 1_000;
        ms as f64 / 1_000.0
    }

    /// 시작보다 앞선 초는 첫 구간, run 끝 뒤는 마지막 구간.
    fn segment(&self, ts_second: i64) -> usize {
        let last = self.ends_ms.len().saturating_sub(1);
        let elapsed = ts_second
            .saturating_mul(1_000)
            .saturating_sub(self.started_at_ms);
        if elapsed < 0 {
            return 0;
        }
        if elapsed >= self.length_ms.saturating_mul(self.repeat) {
            return last;
        }
        let at = elapsed.checked_rem(self.length_ms).unwrap_or(0);
        self.ends_ms.partition_point(|end| *end <= at).min(last)
    }
}

/// 줄마다 그 줄의 스텝에 든 창 번호. 어느 줄에도 없는 스텝의 창은 뺀다.
fn windows_by_row(snapshot: &Snapshot, windows: &[WindowWithHdr]) -> Vec<Vec<usize>> {
    let mut row_of: HashMap<&str, usize> = HashMap::new();
    for (i, row) in snapshot.rows.iter().enumerate() {
        if let SnapshotRow::Steps(steps) = row {
            row_of.extend(steps.iter().map(|s| (s.id.as_str(), i)));
        }
    }
    let mut out = vec![Vec::new(); snapshot.rows.len()];
    for (i, w) in windows.iter().enumerate() {
        if let Some(&row) = row_of.get(w.step_id.as_str()) {
            out[row].push(i);
        }
    }
    out
}

/// 누적 자리 하나(초·구간·줄 전체)의 보낸 수·오류·분포.
#[derive(Default)]
struct Acc<'r> {
    sent: u64,
    errors: u64,
    hist: SplitHist<'r>,
}

impl Acc<'_> {
    fn count(&mut self, sent: u64, errors: u64) {
        self.sent = self.sent.saturating_add(sent);
        self.errors = self.errors.saturating_add(errors);
    }

    /// 통과 표본이 없는 자리는 p95가 없다. 반환은 (p95, 60초 칸).
    fn p95(self, input: &MixInput<'_>) -> (Option<u64>, bool) {
        self.hist
            .into_hist(input.sample.selected)
            .and_then(|h| value_at_milli_capped(&h, 95_000))
            .map_or((None, false), |(v, capped)| (Some(v), capped))
    }
}

/// 스텝 줄 하나. 창을 (구간, 초) 순서로 한 번 훑어, 살아 있는 누적 분포는 늘 셋이다.
fn fill_steps(
    out: &mut MixRow,
    segments: &mut [MixSegment],
    row: usize,
    windows: &[usize],
    input: &MixInput<'_>,
    clock: &Clock,
) {
    let mut order: Vec<(usize, i64, usize)> = windows
        .iter()
        .map(|&i| {
            let ts = input.windows[i].ts_second;
            (clock.segment(ts), ts, i)
        })
        .collect();
    order.sort_by_key(|&(segment, ts, _)| (segment, ts));
    for segment in segments.iter_mut() {
        segment.rows[row].sent = Some(0);
        segment.rows[row].errors = Some(0);
    }

    let mut whole = Acc::default();
    for in_segment in order.chunk_by(|a, b| a.0 == b.0) {
        let mut segment = Acc::default();
        for in_second in in_segment.chunk_by(|a, b| a.1 == b.1) {
            let mut second = Acc::default();
            for &(_, _, i) in in_second {
                let w = &input.windows[i];
                let count = w.count.max(0) as u64;
                // 상태 칸에 없는 몫은 보내지 않은 요청이다(건수·오류에만 든다).
                let sent = parse_status_counts(&w.status_counts)
                    .values()
                    .fold(0u64, |sum, n| sum.saturating_add(*n))
                    .min(count);
                let errors = (w.error_count.max(0) as u64).saturating_sub(count - sent);
                for acc in [&mut second, &mut segment, &mut whole] {
                    acc.count(sent, errors);
                }
                // 창은 한 번만 풀어 세 자리가 같이 쓴다. 못 푼 창은 분포에서만 빠진다.
                if let Some((d, raw)) = decode_split(
                    &w.hdr_histogram,
                    w.failed_hdr_histogram.as_deref(),
                    input.sample.split,
                ) {
                    second.hist.add(&d, raw);
                    segment.hist.add(&d, raw);
                    whole.hist.add(&d, raw);
                }
            }
            let (sent, errors) = (second.sent, second.errors);
            let (p95_us, capped) = second.p95(input);
            out.seconds.push(MixSecond {
                ts_second: in_second[0].1,
                sent,
                errors: Some(errors),
                p95_us,
                capped,
            });
        }
        if let Some(s) = segments.get_mut(in_segment[0].0) {
            let cell = &mut s.rows[row];
            cell.sent = Some(segment.sent);
            cell.errors = Some(segment.errors);
            (cell.p95_us, cell.capped) = segment.p95(input);
        }
    }
    out.sent = whole.sent;
    out.errors = Some(whole.errors);
    out.stats = whole
        .hist
        .into_hist(input.sample.selected)
        .and_then(|h| latency_stats(&h));
}

/// 시작 줄의 초별·구간별 값은 초별 시작 수다. 시작 시각을 모르면(`clock` 없음) 구간별 값은 없다.
fn fill_start(
    out: &mut MixRow,
    segments: &mut [MixSegment],
    row: usize,
    input: &MixInput<'_>,
    clock: Option<&Clock>,
) {
    if clock.is_some() {
        for segment in segments.iter_mut() {
            segment.rows[row].sent = Some(0);
        }
    }
    for total in input.launched {
        let launched = total.launched.max(0) as u64;
        out.seconds.push(MixSecond {
            ts_second: total.ts_second,
            sent: launched,
            errors: None,
            p95_us: None,
            capped: false,
        });
        if let Some(clock) = clock
            && let Some(s) = segments.get_mut(clock.segment(total.ts_second))
            && let Some(sent) = &mut s.rows[row].sent
        {
            *sent = sent.saturating_add(launched);
        }
    }
}

/// 흐름 하나의 시작 수(run 전체).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlowStart {
    pub flow: u32,
    pub name: String,
    pub count: u64,
}

/// 분기 행에서 흐름 나누기 스텝의 것을 떼어 흐름 순서의 목록으로 만든다(고르지 않은 흐름은 0).
/// 시나리오를 못 읽거나 `mix`가 없으면 행을 그대로 돌려주고 `None`.
pub fn split_flow_starts(
    scenario: Option<&Scenario>,
    mut branches: Vec<IfBranchRow>,
) -> (Vec<IfBranchRow>, Option<Vec<FlowStart>>) {
    let Some((_, mix)) = scenario.and_then(|sc| main_mix(&sc.steps)) else {
        return (branches, None);
    };
    let starts = mix
        .flows
        .iter()
        .enumerate()
        .map(|(i, flow)| {
            let label = flow_label(i);
            FlowStart {
                flow: i as u32,
                name: flow.name.clone(),
                count: branches
                    .iter()
                    .filter(|r| r.step_id == mix.id && r.branch == label)
                    .fold(0u64, |sum, r| sum.saturating_add(r.count.max(0) as u64)),
            }
        })
        .collect();
    branches.retain(|r| r.step_id != mix.id);
    (branches, Some(starts))
}

#[cfg(test)]
mod tests {
    use hdrhistogram::Histogram;
    use hdrhistogram::serialization::{Serializer, V2Serializer};

    use super::*;
    use crate::latency_stats::{latency_stats, value_at_milli_capped};
    use crate::request_mix::{Snapshot, SnapshotPoint, SnapshotRow, SnapshotStep};
    use crate::sample::{Sample, SampleBlock};
    use crate::store::metrics::WindowWithHdr;
    use crate::store::open_loop::OpenLoopTotal;

    fn hist(samples: &[u64]) -> Histogram<u64> {
        let mut h = Histogram::<u64>::new_with_bounds(1, 60_000_000, 3).unwrap();
        for &v in samples {
            h.record(v).unwrap();
        }
        h
    }

    fn blob(samples: &[u64]) -> Vec<u8> {
        let mut buf = Vec::new();
        V2Serializer::new()
            .serialize(&hist(samples), &mut buf)
            .unwrap();
        buf
    }

    /// `v`가 든 칸의 p95 값.
    fn cell(v: u64) -> u64 {
        value_at_milli_capped(&hist(&[v]), 95_000).unwrap().0
    }

    fn window(ts: i64, step: &str, passed: &[u64], failed: &[u64]) -> WindowWithHdr {
        let all: Vec<u64> = passed.iter().chain(failed).copied().collect();
        let count = all.len() as i64;
        WindowWithHdr {
            ts_second: ts,
            step_id: step.into(),
            worker_id: "w-0".into(),
            count,
            error_count: failed.len() as i64,
            status_counts: format!(r#"{{"200":{count}}}"#),
            hdr_histogram: blob(&all),
            failed_hdr_histogram: Some(blob(failed)),
            failure_kinds: None,
        }
    }

    fn step_row(ids: &[&str]) -> SnapshotRow {
        SnapshotRow::Steps(
            ids.iter()
                .map(|id| SnapshotStep {
                    id: (*id).into(),
                    name: (*id).into(),
                })
                .collect(),
        )
    }

    fn point(at_seconds: u32, targets: &[f64], actual: &[f64]) -> SnapshotPoint {
        SnapshotPoint {
            name: String::new(),
            at_seconds,
            targets: targets.to_vec(),
            actual: actual.to_vec(),
            starts: vec![],
        }
    }

    /// 흐름 둘, 줄 셋(`a` / `b`·`c` / 둘째 흐름), 시점 2·6초, 길이 6초를 두 번.
    fn snapshot() -> Snapshot {
        Snapshot {
            flows: vec![Some("가".into()), Some("나".into())],
            rows: vec![
                step_row(&["a"]),
                step_row(&["b", "c"]),
                SnapshotRow::Flow(1),
            ],
            points: vec![
                point(2, &[10.0, 20.0, 4.0], &[10.0, 16.0, 4.0]),
                point(6, &[30.0, 40.0, 8.0], &[30.0, 32.0, 8.0]),
            ],
            length_seconds: 6,
            repeat: 2,
            counts: vec![vec![1, 1], vec![1, 2], vec![0, 1]],
        }
    }

    const FLOW_STARTS: [u64; 2] = [90, 60];
    const STARTED_AT: i64 = 100_400;

    fn sample(selected: Sample, split: bool) -> SampleBlock {
        SampleBlock {
            selected,
            default: selected,
            split,
        }
    }

    fn run(snapshot: &Snapshot, windows: &[WindowWithHdr]) -> MixReport {
        build(
            snapshot,
            &MixInput {
                windows,
                flow_starts: &FLOW_STARTS,
                launched: &[],
                started_at_ms: Some(STARTED_AT),
                sample: sample(Sample::Passed, true),
            },
        )
    }

    fn keys<T: Serialize>(v: &T) -> Vec<String> {
        serde_json::to_value(v)
            .unwrap()
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect()
    }

    #[test]
    fn four_counts_per_row() {
        let got = run(&snapshot(), &[]);
        let numbers: Vec<(f64, f64, u64)> = got
            .rows
            .iter()
            .map(|r| (r.target, r.planned, r.started))
            .collect();
        assert_eq!(
            numbers,
            [(200.0, 200.0, 150), (320.0, 256.0, 210), (64.0, 64.0, 60)]
        );
        let ends: Vec<_> = got
            .segments
            .iter()
            .map(|s| (s.from, s.to, s.start_seconds, s.end_seconds))
            .collect();
        assert_eq!(ends, [(None, Some(0), 0, 2), (Some(0), Some(1), 2, 6)]);
        // 정각에 시작하면 구간 목표는 시점의 넓이 그대로다.
        let on_the_second = build(
            &snapshot(),
            &MixInput {
                windows: &[],
                flow_starts: &FLOW_STARTS,
                launched: &[],
                started_at_ms: Some(100_000),
                sample: sample(Sample::Passed, true),
            },
        );
        assert_segment_targets(&on_the_second, &[[40.0, 80.0, 16.0], [160.0, 240.0, 48.0]]);
        // 0.6초 뒤부터 센 초들의 넓이.
        assert_segment_targets(&got, &[[47.8, 93.8, 18.76], [152.2, 226.2, 45.24]]);
        assert_eq!(got.started_at_ms, Some(STARTED_AT));
        assert_eq!(got.points, snapshot().points);
    }

    fn assert_segment_targets<const N: usize>(got: &MixReport, want: &[[f64; N]]) {
        assert_eq!(got.segments.len(), want.len());
        for (s, (segment, want)) in got.segments.iter().zip(want).enumerate() {
            assert_eq!(segment.rows.len(), N);
            for (i, (row, want)) in segment.rows.iter().zip(want).enumerate() {
                assert!(
                    (row.target - want).abs() <= 1e-9 * want,
                    "segment {s} row {i}: {} != {want}",
                    row.target
                );
            }
        }
    }

    #[test]
    fn segment_targets_match_the_live_run() {
        let values = [(0, 5.0), (27, 20.0), (48, 150.0), (54, 300.0), (60, 0.0)];
        let snapshot = Snapshot {
            flows: vec![None],
            rows: vec![step_row(&["a"])],
            points: values
                .iter()
                .map(|&(at, v)| point(at, &[v], &[v]))
                .collect(),
            length_seconds: 60,
            repeat: 1,
            counts: vec![vec![1]],
        };
        // 초는 시작 0.51초 뒤부터 1초씩이다.
        let got = build(
            &snapshot,
            &MixInput {
                windows: &[],
                flow_starts: &[0],
                launched: &[],
                started_at_ms: Some(100_490),
                sample: sample(Sample::Passed, true),
            },
        );
        assert_segment_targets(
            &got,
            &[
                [4_879_071.0 / 14_000.0],
                [51_904_893.0 / 28_000.0],
                [1_133_397.0 / 800.0],
                [301_401.0 / 400.0],
            ],
        );
        assert_eq!(got.rows[0].target, 4_372.5);
    }

    /// 비교하는 쪽은 초마다 `Clock`으로 구간을 고르고 그 초 동안의 초당 값을 직접 적분해 더한다.
    #[test]
    fn segment_targets_cover_the_seconds_they_hold() {
        // 한 번 안의 `x`초에서의 초당 값.
        fn rate(points: &[(u32, Vec<f64>)], row: usize, x: f64) -> f64 {
            if x <= f64::from(points[0].0) {
                return points[0].1[row];
            }
            for pair in points.windows(2) {
                let (start, end) = (f64::from(pair[0].0), f64::from(pair[1].0));
                if x <= end {
                    let (a, b) = (pair[0].1[row], pair[1].1[row]);
                    return a + (b - a) * (x - start) / (end - start);
                }
            }
            points[points.len() - 1].1[row]
        }

        let mut state = 11u64;
        let mut below = move |n: u64| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (state >> 33) % n
        };
        for case in 0..200 {
            let n_rows = 1 + below(3) as usize;
            let n_points = 1 + below(5) as usize;
            let mut at = if n_points == 1 { 0 } else { below(4) as u32 };
            let mut targets = Vec::new();
            let mut actual = Vec::new();
            for i in 0..n_points {
                if i > 0 {
                    at += 1 + below(7) as u32;
                }
                for list in [&mut targets, &mut actual] {
                    let values: Vec<f64> =
                        (0..n_rows).map(|_| below(5_000) as f64 / 97.0).collect();
                    list.push((at, values));
                }
            }
            let length_seconds = if n_points == 1 {
                1 + below(20) as u32
            } else {
                at
            };
            let repeat = 1 + below(4) as u32;
            let started_at_ms = if case % 10 == 0 {
                99_000
            } else {
                99_000 + below(4_000) as i64
            };
            let snapshot = Snapshot {
                flows: vec![None],
                rows: (0..n_rows).map(|i| step_row(&[&format!("s{i}")])).collect(),
                points: targets
                    .iter()
                    .zip(&actual)
                    .map(|((at, t), (_, a))| point(*at, t, a))
                    .collect(),
                length_seconds,
                repeat,
                counts: vec![vec![1]; n_rows],
            };
            let got = build(
                &snapshot,
                &MixInput {
                    windows: &[],
                    flow_starts: &[0],
                    launched: &[],
                    started_at_ms: Some(started_at_ms),
                    sample: sample(Sample::Passed, true),
                },
            );
            let length = f64::from(length_seconds);
            let total = length_seconds * repeat;
            let clock = Clock {
                started_at_ms,
                length_ms: i64::from(length_seconds) * 1_000,
                repeat: i64::from(repeat),
                ends_ms: got
                    .segments
                    .iter()
                    .map(|s| i64::from(s.end_seconds) * 1_000)
                    .collect(),
            };
            let mut want = vec![vec![(0.0, 0.0); n_rows]; got.segments.len()];
            let first = started_at_ms / 1_000 - 1;
            for ts in first..=first + i64::from(total) + 3 {
                let begin = (ts * 1_000 - started_at_ms) as f64 / 1_000.0;
                // 시작 전과 run 끝 뒤에는 도착이 없다.
                let lo = begin.max(0.0);
                let hi = (begin + 1.0).min(f64::from(total));
                if hi <= lo {
                    continue;
                }
                // 시점과 반복 경계는 정수 초라 한 초에 많아야 하나다. 나눈 조각 안은 일직선이다.
                let cut = lo.floor() + 1.0;
                let pieces = if cut < hi {
                    vec![(lo, cut), (cut, hi)]
                } else {
                    vec![(lo, hi)]
                };
                let segment = &mut want[clock.segment(ts)];
                for (from, to) in pieces {
                    let x = ((from + to) / 2.0) % length;
                    for (row, cell) in segment.iter_mut().enumerate() {
                        cell.0 += rate(&targets, row, x) * (to - from);
                        cell.1 += rate(&actual, row, x) * (to - from);
                    }
                }
            }
            for (s, (segment, want)) in got.segments.iter().zip(&want).enumerate() {
                for (i, (row, want)) in segment.rows.iter().zip(want).enumerate() {
                    for (got, want) in [(row.target, want.0), (row.planned, want.1)] {
                        assert!(
                            (got - want).abs() <= (1e-9 * want.abs()).max(1e-6),
                            "case {case} segment {s} row {i}: {got} != {want}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn second_belongs_to_the_segment_of_its_start() {
        let windows: Vec<WindowWithHdr> = [100, 101, 102, 103, 106, 107, 108, 109, 112, 113]
            .into_iter()
            .map(|ts| window(ts, "a", &[1_000], &[]))
            .collect();
        let got = run(&snapshot(), &windows);
        let sent = |r: &MixReport| -> Vec<Option<u64>> {
            r.segments.iter().map(|s| s.rows[0].sent).collect()
        };
        assert_eq!(sent(&got), [Some(5), Some(5)]);
        assert_eq!(got.rows[0].sent, 10);
        let early = |ts: i64| {
            let got = build(
                &snapshot(),
                &MixInput {
                    windows: &[window(ts, "a", &[1_000], &[])],
                    flow_starts: &FLOW_STARTS,
                    launched: &[],
                    started_at_ms: Some(100_000),
                    sample: sample(Sample::Passed, true),
                },
            );
            sent(&got)
        };
        assert_eq!(early(101), [Some(1), Some(0)]);
        assert_eq!(early(102), [Some(0), Some(1)], "그 순간이 구간의 시작");
        assert_eq!(early(i64::MIN), [Some(1), Some(0)]);
        assert_eq!(early(i64::MAX), [Some(0), Some(1)]);
    }

    #[test]
    fn rows_merge_their_steps_not_average() {
        let windows = [
            window(103, "b", &[1_000; 90], &[]),
            window(
                103,
                "c",
                &[[50_000; 8].as_slice(), &[100_000; 2]].concat(),
                &[],
            ),
        ];
        let mut merged = hist(&[1_000; 90]);
        merged.record_n(50_000, 8).unwrap();
        merged.record_n(100_000, 2).unwrap();
        let want = value_at_milli_capped(&merged, 95_000).unwrap().0;
        assert_eq!(want, cell(50_000));
        let got = run(&snapshot(), &windows);
        let row = &got.rows[1];
        assert_eq!(row.seconds.len(), 1);
        assert_eq!(row.seconds[0].p95_us, Some(want));
        assert_eq!(row.seconds[0].sent, 100);
        assert_eq!(got.segments[1].rows[1].p95_us, Some(want));
        assert_eq!(row.stats, latency_stats(&merged));
    }

    #[test]
    fn each_place_merges_only_its_own_windows() {
        // 101초는 앞 구간, 103·104초는 둘째 구간.
        let mut windows = vec![
            window(101, "b", &[1_000; 2_000], &[]),
            window(103, "b", &[50_000; 97], &[]),
            window(104, "c", &[100_000; 3], &[]),
        ];
        let merged = |parts: &[(u64, u64)]| {
            let mut h = hist(&[]);
            for &(value, count) in parts {
                h.record_n(value, count).unwrap();
            }
            h
        };
        let p95 = |parts: &[(u64, u64)]| value_at_milli_capped(&merged(parts), 95_000).unwrap().0;
        let second_segment = p95(&[(50_000, 97), (100_000, 3)]);
        let whole = [(1_000, 2_000), (50_000, 97), (100_000, 3)];
        // 초(104)·구간(둘째)·줄의 p95가 서로 다르다.
        assert_eq!(
            (p95(&[(100_000, 3)]), second_segment, p95(&whole)),
            (cell(100_000), cell(50_000), cell(1_000))
        );
        let got = run(&snapshot(), &windows);
        let row = &got.rows[1];
        let seconds: Vec<_> = row
            .seconds
            .iter()
            .map(|s| (s.ts_second, s.sent, s.p95_us))
            .collect();
        assert_eq!(
            seconds,
            [
                (101, 2_000, Some(cell(1_000))),
                (103, 97, Some(cell(50_000))),
                (104, 3, Some(cell(100_000))),
            ]
        );
        let segments: Vec<_> = got
            .segments
            .iter()
            .map(|s| (s.rows[1].sent, s.rows[1].p95_us))
            .collect();
        assert_eq!(
            segments,
            [
                (Some(2_000), Some(cell(1_000))),
                (Some(100), Some(second_segment)),
            ]
        );
        assert_eq!(row.sent, 2_100);
        assert_eq!(row.stats, latency_stats(&merged(&whole)));

        windows.push(window(103, "x", &[10_000_000; 5_000], &[]));
        assert_eq!(run(&snapshot(), &windows), got);
    }

    #[test]
    fn unknown_start_leaves_the_start_row_unsplit() {
        let snapshot = Snapshot {
            flows: vec![None],
            rows: vec![SnapshotRow::Start(true)],
            points: vec![point(0, &[1.0], &[1.0])],
            length_seconds: 30,
            repeat: 1,
            counts: vec![vec![1]],
        };
        let launched = |ts_second, launched| OpenLoopTotal {
            ts_second,
            launched,
            completed: 0,
            dropped: 0,
        };
        let got = build(
            &snapshot,
            &MixInput {
                windows: &[],
                flow_starts: &[8],
                launched: &[launched(100, 3), launched(101, 5)],
                started_at_ms: None,
                sample: sample(Sample::Passed, true),
            },
        );
        assert_eq!((got.rows[0].sent, got.rows[0].seconds.len()), (8, 2));
        assert_eq!(got.segments[0].rows[0].sent, None);
        assert!(!keys(&got.segments[0].rows[0]).contains(&"sent".to_string()));
    }

    #[test]
    fn sent_leaves_out_what_was_not_sent() {
        let mut w = window(103, "a", &[1_000; 6], &[2_000; 4]);
        w.status_counts = r#"{"200":6,"500":1,"0":1}"#.into();
        let got = run(&snapshot(), &[w]);
        assert_eq!((got.rows[0].sent, got.rows[0].errors), (8, Some(2)));
        assert_eq!(got.rows[0].seconds[0].sent, 8);
        assert_eq!(got.rows[0].seconds[0].errors, Some(2));
        assert_eq!(got.segments[1].rows[0].sent, Some(8));
        assert_eq!(got.segments[1].rows[0].errors, Some(2));
    }

    #[test]
    fn sample_follows_the_report() {
        let windows = [window(103, "a", &[1_000; 18], &[30_000, 50_000])];
        let p95 = |sample: SampleBlock, windows: &[WindowWithHdr]| {
            let got = build(
                &snapshot(),
                &MixInput {
                    windows,
                    flow_starts: &FLOW_STARTS,
                    launched: &[],
                    started_at_ms: Some(STARTED_AT),
                    sample,
                },
            );
            let row = &got.rows[0];
            let p95 = row.seconds[0].p95_us;
            assert_eq!(got.segments[1].rows[0].p95_us, p95);
            assert_eq!(row.stats.map(|s| s.p95_us), p95);
            p95
        };
        for (selected, want) in [
            (Sample::Passed, 1_000),
            (Sample::Failed, 50_000),
            (Sample::All, 30_000),
        ] {
            assert_eq!(
                p95(sample(selected, true), &windows),
                Some(cell(want)),
                "{selected:?}"
            );
        }
        // 나눌 수 없는 run은 실패 칸을 읽지 않는다(읽으면 깨진 칸 때문에 창이 빠진다).
        let mut broken = [window(103, "a", &[1_000; 18], &[30_000, 50_000])];
        broken[0].failed_hdr_histogram = Some(vec![1, 2, 3]);
        assert_eq!(p95(sample(Sample::All, false), &broken), Some(cell(30_000)));
    }

    #[test]
    fn no_sample_leaves_the_latency_out() {
        let got = run(&snapshot(), &[window(103, "a", &[], &[2_000; 3])]);
        let second = &got.rows[0].seconds[0];
        assert_eq!((second.sent, second.errors), (3, Some(3)));
        assert_eq!(second.p95_us, None);
        assert_eq!(keys(second), ["errors", "sent", "ts_second"]);
        assert_eq!(got.rows[0].stats, None);
        let empty = &got.rows[1];
        assert_eq!((empty.sent, empty.errors), (0, Some(0)));
        assert!(!keys(empty).contains(&"stats".to_string()));
        assert_eq!(empty.seconds, []);
        let segment = &got.segments[0].rows[1];
        assert_eq!((segment.sent, segment.errors), (Some(0), Some(0)));
        assert_eq!(keys(segment), ["errors", "planned", "sent", "target"]);
    }

    #[test]
    fn capped_second_is_marked() {
        let got = run(&snapshot(), &[window(103, "a", &[60_000_000], &[])]);
        assert!(got.rows[0].seconds[0].capped);
        assert!(got.segments[1].rows[0].capped);
        assert!(keys(&got.rows[0].seconds[0]).contains(&"capped".to_string()));
    }

    #[test]
    fn broken_blob_counts_but_has_no_latency() {
        let mut w = window(103, "a", &[1_000; 2], &[]);
        w.hdr_histogram = vec![1, 2, 3];
        let got = run(&snapshot(), &[w]);
        assert_eq!(got.rows[0].sent, 2);
        assert_eq!(got.rows[0].seconds[0].p95_us, None);
        assert_eq!(got.rows[0].stats, None);
    }

    #[test]
    fn flow_and_start_rows_count_starts() {
        let got = run(&snapshot(), &[window(103, "a", &[1_000], &[])]);
        let flow = &got.rows[2];
        assert_eq!((flow.sent, flow.started), (60, 60));
        assert_eq!((flow.errors, flow.stats), (None, None));
        assert_eq!(flow.seconds, []);
        assert!(got.segments.iter().all(|s| s.rows[2].sent.is_none()));
        assert!(!keys(flow).contains(&"errors".to_string()));
        assert!(!keys(&got.segments[0].rows[2]).contains(&"sent".to_string()));

        let snapshot = Snapshot {
            flows: vec![None],
            rows: vec![SnapshotRow::Start(true)],
            points: vec![point(0, &[1.0], &[1.0])],
            length_seconds: 30,
            repeat: 1,
            counts: vec![vec![1]],
        };
        let launched = |ts_second, launched| OpenLoopTotal {
            ts_second,
            launched,
            completed: 0,
            dropped: 0,
        };
        let got = build(
            &snapshot,
            &MixInput {
                windows: &[],
                flow_starts: &[8],
                launched: &[launched(100, 3), launched(101, 5)],
                started_at_ms: Some(100_000),
                sample: sample(Sample::Passed, true),
            },
        );
        let row = &got.rows[0];
        assert_eq!((row.started, row.sent), (8, 8));
        assert_eq!((row.errors, row.stats), (None, None));
        let seconds: Vec<_> = row
            .seconds
            .iter()
            .map(|s| (s.ts_second, s.sent, s.errors, s.p95_us))
            .collect();
        assert_eq!(seconds, [(100, 3, None, None), (101, 5, None, None)]);
        assert_eq!(got.segments[0].rows[0].sent, Some(8));
        assert_eq!(got.segments[0].rows[0].errors, None);
    }

    #[test]
    fn one_point_is_one_segment() {
        let snapshot = Snapshot {
            flows: vec![None],
            rows: vec![step_row(&["a"])],
            points: vec![point(0, &[2.0], &[1.5])],
            length_seconds: 30,
            repeat: 1,
            counts: vec![vec![1]],
        };
        let got = run(&snapshot, &[]);
        assert_eq!(got.segments.len(), 1);
        let s = &got.segments[0];
        assert_eq!((s.from, s.to), (Some(0), None));
        assert_eq!((s.start_seconds, s.end_seconds), (0, 30));
        assert_eq!((s.rows[0].target, s.rows[0].planned), (60.0, 45.0));
        assert!(!keys(s).contains(&"to".to_string()));
    }

    #[test]
    fn segment_sums_equal_the_row() {
        // 씨앗을 고정한 선형 합동 난수. `below(n)`은 0 이상 n 미만.
        let mut state = 7u64;
        let mut below = move |n: u64| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (state >> 33) % n
        };
        for case in 0..100 {
            let n_rows = 1 + below(4) as usize;
            let n_points = 1 + below(5) as usize;
            let mut at = if n_points == 1 { 0 } else { below(4) as u32 };
            let mut points = Vec::new();
            for i in 0..n_points {
                if i > 0 {
                    at += 1 + below(7) as u32;
                }
                let values: Vec<f64> = (0..n_rows).map(|_| below(5_000) as f64 / 97.0).collect();
                points.push(point(at, &values, &values));
            }
            let length_seconds = if n_points == 1 {
                1 + below(20) as u32
            } else {
                at
            };
            let ids: Vec<String> = (0..n_rows).map(|i| format!("s{i}")).collect();
            let snapshot = Snapshot {
                flows: vec![None],
                rows: ids.iter().map(|id| step_row(&[id])).collect(),
                points,
                length_seconds,
                repeat: 1 + below(4) as u32,
                counts: vec![vec![1]; n_rows],
            };
            let windows: Vec<WindowWithHdr> = (0..below(40))
                .map(|_| {
                    let id = &ids[below(n_rows as u64) as usize];
                    let passed = vec![1_000; below(4) as usize];
                    let failed = vec![2_000; below(3) as usize];
                    window(95 + below(105) as i64, id, &passed, &failed)
                })
                .collect();
            let got = build(
                &snapshot,
                &MixInput {
                    windows: &windows,
                    flow_starts: &[5],
                    launched: &[],
                    started_at_ms: Some(99_000 + below(4_000) as i64),
                    sample: sample(Sample::Passed, true),
                },
            );
            for (i, row) in got.rows.iter().enumerate() {
                let by_segment = |f: fn(&MixSegmentRow) -> Option<u64>| -> u64 {
                    got.segments.iter().map(|s| f(&s.rows[i]).unwrap()).sum()
                };
                let sent: u64 = windows
                    .iter()
                    .filter(|w| w.step_id == ids[i])
                    .map(|w| w.count as u64)
                    .sum();
                assert_eq!(row.sent, sent, "case {case}");
                assert_eq!(row.seconds.iter().map(|s| s.sent).sum::<u64>(), sent);
                assert_eq!(by_segment(|r| r.sent), sent, "case {case}");
                let errors = row.errors.unwrap();
                let second_errors: u64 = row.seconds.iter().map(|s| s.errors.unwrap()).sum();
                assert_eq!(second_errors, errors, "case {case}");
                assert_eq!(by_segment(|r| r.errors), errors, "case {case}");
                let target: f64 = got.segments.iter().map(|s| s.rows[i].target).sum();
                assert!((target - row.target).abs() <= 1e-9 * row.target.max(1.0));
                assert!(
                    row.seconds
                        .windows(2)
                        .all(|w| w[0].ts_second < w[1].ts_second),
                    "case {case}"
                );
            }
        }
    }

    #[test]
    fn flow_start_counts_saturate() {
        let scenario = Scenario::from_yaml(
            "version: 1\nname: s\nsteps:\n  - { id: \"01HX0000000000000000000009\", name: m, type: mix, flows: [{ name: a, steps: [{ id: \"01HX0000000000000000000001\", name: a, type: http, request: { method: GET, url: \"http://h/a\" } }] }] }\n",
        )
        .unwrap();
        let branches = (0..3)
            .map(|_| IfBranchRow {
                run_id: "r".into(),
                step_id: "01HX0000000000000000000009".into(),
                branch: flow_label(0),
                count: i64::MAX,
            })
            .collect();
        let (rest, starts) = split_flow_starts(Some(&scenario), branches);
        assert!(rest.is_empty());
        assert_eq!(
            starts.unwrap().iter().map(|f| f.count).collect::<Vec<_>>(),
            [u64::MAX]
        );
    }

    #[test]
    fn start_falls_back_to_the_first_window() {
        let report = |windows: &[WindowWithHdr]| {
            build(
                &snapshot(),
                &MixInput {
                    windows,
                    flow_starts: &[],
                    launched: &[],
                    started_at_ms: None,
                    sample: sample(Sample::Passed, true),
                },
            )
        };
        let windows = [
            window(205, "a", &[1_000], &[]),
            window(203, "a", &[1_000], &[]),
        ];
        let got = report(&windows);
        assert_eq!(got.started_at_ms, Some(203_000));
        // 203초 = 경과 0초, 205초 = 경과 2초.
        let sent: Vec<_> = got.segments.iter().map(|s| s.rows[0].sent).collect();
        assert_eq!(sent, [Some(1), Some(1)]);
        assert_eq!(got.rows[0].started, 0);
        let got = report(&[]);
        assert_eq!(got.started_at_ms, None);
        assert!(!keys(&got).contains(&"started_at_ms".to_string()));
    }
}
