//! 부하기 과부하 한 초 판정 (순수) — spec §4.1–§4.2.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use crate::store::worker_health::{HealthSecondRow, RunWorkerRow};

pub const CPU_SATURATED_PERMILLE: i64 = 900;
pub const STALL_US: i64 = 50_000;
pub const SWAP_GROWTH_BYTES: i64 = 67_108_864;
pub const SWAP_WINDOW_S: i64 = 10;
pub const MERGE_GAP_S: i64 = 4;
pub const LIVE_WINDOW_S: i64 = 5;
pub const LIVE_SILENT_MS: u64 = 5_000;

/// 선언 순서 = 동률일 때의 순서.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cause {
    Memory,
    Load,
    OtherPrograms,
    Unknown,
}

/// 0..=1000으로 자른다. `None`은 `None`.
pub fn clamp_permille(v: Option<i64>) -> Option<i64> {
    v.map(|x| x.clamp(0, 1000))
}

/// 부하기마다 묶음 번호. 호스트 이름이 같고 비어 있지 않으면 같은 번호, `None`·빈 글자는 혼자.
pub fn bundle_index(hostnames: &[Option<&str>]) -> Vec<usize> {
    let mut seen: HashMap<&str, usize> = HashMap::new();
    let mut next = 0;
    hostnames
        .iter()
        .map(|h| match h {
            Some(name) if !name.is_empty() => *seen.entry(name).or_insert_with(|| {
                let n = next;
                next += 1;
                n
            }),
            _ => {
                let n = next;
                next += 1;
                n
            }
        })
        .collect()
}

/// 묶음마다 `ts_second → 그 초의 부하기 CPU 합`(자른 값, `saturating_add`, 값·줄 없으면 0).
/// `rows[i]`는 i번째 부하기의 줄.
pub fn bundle_cpu(rows: &[&[HealthSecondRow]], bundle_of: &[usize]) -> Vec<HashMap<i64, i64>> {
    debug_assert_eq!(rows.len(), bundle_of.len());
    let n = bundle_of.iter().copied().max().map_or(0, |m| m + 1);
    let mut out = vec![HashMap::new(); n];
    for (worker_rows, &b) in rows.iter().zip(bundle_of) {
        for r in worker_rows.iter() {
            if let Some(cpu) = clamp_permille(r.proc_cpu_permille) {
                let e: &mut i64 = out[b].entry(r.ts_second).or_insert(0);
                *e = e.saturating_add(cpu);
            }
        }
    }
    out
}

/// 한 부하기의 줄(`ts_second` 오름차순)마다 원인. 과부하가 아니면 `None`.
pub fn judge_seconds(
    rows: &[HealthSecondRow],
    bundle_cpu: &HashMap<i64, i64>,
) -> Vec<Option<Cause>> {
    rows.iter()
        .map(|r| {
            let t = r.ts_second;
            let sys = clamp_permille(r.sys_cpu_permille);
            let c = sys.is_some_and(|s| s >= CPU_SATURATED_PERMILLE);
            let s = r.delay_max_us >= STALL_US;
            if s && swap_grew(rows, t) {
                return Some(Cause::Memory);
            }
            if c {
                let sys = sys.unwrap_or(0);
                let group = bundle_cpu.get(&t).copied().unwrap_or(0);
                return Some(if group.saturating_mul(2) >= sys {
                    Cause::Load
                } else {
                    Cause::OtherPrograms
                });
            }
            s.then_some(Cause::Unknown)
        })
        .collect()
}

/// `ts_second`가 `[lo, hi]`인 줄 (`rows`는 `ts_second` 오름차순).
fn rows_in(rows: &[HealthSecondRow], lo: i64, hi: i64) -> &[HealthSecondRow] {
    let a = rows.partition_point(|r| r.ts_second < lo);
    let b = rows.partition_point(|r| r.ts_second <= hi);
    &rows[a..b]
}

/// `[t, t+10]` 줄의 스왑 최대 − `[t−10, t]` 줄의 스왑 최소 ≥ 64MiB (값 있는 줄만).
fn swap_grew(rows: &[HealthSecondRow], t: i64) -> bool {
    let range = |lo: i64, hi: i64| {
        rows_in(rows, lo, hi)
            .iter()
            .filter_map(|r| r.swap_used_bytes)
    };
    let after = range(t, t.saturating_add(SWAP_WINDOW_S)).max();
    let before = range(t.saturating_sub(SWAP_WINDOW_S), t).min();
    match (after, before) {
        (Some(a), Some(b)) => a.saturating_sub(b) >= SWAP_GROWTH_BYTES,
        _ => false,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkerMeasured {
    Old,
    Pending,
    Measured,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunMeasured {
    Measured,
    Partial,
    None,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Interval {
    /// 기준점부터의 초.
    pub start_s: i64,
    pub end_s: i64,
    /// `end_s − start_s + 1`.
    pub length_s: i64,
    pub overloaded_seconds: u64,
    pub cause: Cause,
    pub delay_max_us: i64,
    pub proc_cpu_max_permille: Option<i64>,
    pub sys_cpu_max_permille: Option<i64>,
    pub swap_growth_bytes: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkerHealthWorker {
    pub worker_id: String,
    pub hostname: Option<String>,
    pub state: WorkerMeasured,
    pub cpu_count: Option<i64>,
    pub total_mem_bytes: Option<i64>,
    /// 컨트롤러 시계 대비 이 부하기 시계 차이(ms, 부하기가 빠르면 +). 못 쟀으면 `None`(JSON `null`).
    pub clock_offset_ms: Option<i64>,
    /// offset 오차 상한(ms, ≥1). 못 쟀으면 `None`(JSON `null`).
    pub clock_error_ms: Option<i64>,
    /// 컨트롤러가 이 부하기 run에 적용하라고 준 시계 값(ms). 맞추지 않았으면 `None`(JSON `null`).
    pub clock_applied_ms: Option<i64>,
    pub overloaded_seconds: u64,
    /// 판정받은 줄이 없으면 `None`.
    pub delay_max_us: Option<i64>,
    pub proc_cpu_max_permille: Option<i64>,
    pub sys_cpu_max_permille: Option<i64>,
    pub intervals: Vec<Interval>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkerHealthReport {
    pub state: RunMeasured,
    pub origin_ts: Option<i64>,
    /// 한 대라도 과부하인 초.
    pub overloaded_seconds: u64,
    /// 기준점 이후 줄이 한 대라도 있는 초.
    pub measured_seconds: u64,
    /// 「한 대라도 과부하인 초」를 이은 구간 수.
    pub interval_count: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overloaded_seconds_in_window: Option<u64>,
    pub workers: Vec<WorkerHealthWorker>,
}

/// 한 부하기의 구성원 줄과 초별 줄 (`rows`는 `ts_second` 오름차순).
#[derive(Debug, Clone, PartialEq)]
pub struct WorkerRows {
    pub worker: RunWorkerRow,
    pub rows: Vec<HealthSecondRow>,
}

/// 부하기별 판정받은 초. `per_worker[i]` = i번째 부하기의 `(ts_second, 줄 위치, 원인)` — 기준점 이후 줄만.
pub struct Judged {
    pub per_worker: Vec<Vec<(i64, usize, Option<Cause>)>>,
}

/// 판정 준비 한 곳: 부하 상태를 보내지 않는 부하기(`reports_health` 거짓)의 줄은 비우고(읽지 않는다),
/// 같은 호스트의 부하기끼리 묶음 CPU를 만들어 부하기마다 줄별 원인을 낸다.
/// `parts` = (구성원 줄, 그 부하기의 줄 — `ts_second` 오름차순).
fn judge_all<'a>(
    parts: impl Iterator<Item = (&'a RunWorkerRow, &'a mut Vec<HealthSecondRow>)>,
) -> Vec<Vec<Option<Cause>>> {
    let mut parts: Vec<(&RunWorkerRow, &mut Vec<HealthSecondRow>)> = parts.collect();
    for (worker, rows) in parts.iter_mut() {
        if !worker.reports_health {
            rows.clear();
        }
        debug_assert!(rows.windows(2).all(|p| p[0].ts_second <= p[1].ts_second));
    }
    let hosts: Vec<Option<&str>> = parts.iter().map(|(w, _)| w.hostname.as_deref()).collect();
    let bundle_of = bundle_index(&hosts);
    let rows: Vec<&[HealthSecondRow]> = parts.iter().map(|(_, r)| r.as_slice()).collect();
    let sums = bundle_cpu(&rows, &bundle_of);
    rows.iter()
        .zip(&bundle_of)
        .map(|(r, &b)| judge_seconds(r, &sums[b]))
        .collect()
}

/// 부하 상태를 보내지 않는 부하기(`reports_health` 거짓)의 줄은 읽지 않고, `end_ts`가 있으면 그보다 뒤의 줄을 버린다.
/// `origin_ts`가 없으면 모든 목록이 빈다.
pub fn judge_run(
    workers: &mut [WorkerRows],
    origin_ts: Option<i64>,
    end_ts: Option<i64>,
) -> Judged {
    if let Some(end) = end_ts {
        for w in workers.iter_mut() {
            w.rows.retain(|r| r.ts_second <= end);
        }
    }
    let all_causes = judge_all(workers.iter_mut().map(|w| (&w.worker, &mut w.rows)));
    let Some(origin) = origin_ts else {
        return Judged {
            per_worker: vec![Vec::new(); workers.len()],
        };
    };
    let per_worker = workers
        .iter()
        .zip(all_causes)
        .map(|(w, causes)| {
            w.rows
                .iter()
                .zip(causes)
                .enumerate()
                .filter(|(_, (r, _))| r.ts_second >= origin)
                .map(|(i, (r, c))| (r.ts_second, i, c))
                .collect()
        })
        .collect();
    Judged { per_worker }
}

/// 오름차순 초를 잇는다: `다음 − 앞 − 1 ≤ MERGE_GAP_S`면 한 구간. 반환 = `(처음, 끝)`.
fn merge(ts: &[i64]) -> Vec<(i64, i64)> {
    let mut out: Vec<(i64, i64)> = Vec::new();
    for &t in ts {
        match out.last_mut() {
            Some((_, end)) if t.saturating_sub(*end).saturating_sub(1) <= MERGE_GAP_S => *end = t,
            _ => out.push((t, t)),
        }
    }
    out
}

fn build_interval(
    rows: &[HealthSecondRow],
    hot: &[(i64, Cause)],
    (s, e): (i64, i64),
    origin: i64,
) -> Interval {
    let mut counts: BTreeMap<Cause, u64> = BTreeMap::new();
    let mut overloaded_seconds = 0;
    let lo = hot.partition_point(|&(t, _)| t < s);
    let hi = hot.partition_point(|&(t, _)| t <= e);
    for &(_, c) in &hot[lo..hi] {
        *counts.entry(c).or_insert(0) += 1;
        overloaded_seconds += 1;
    }
    let mut best: Option<(Cause, u64)> = None;
    for (c, n) in counts {
        if best.is_none_or(|(_, bn)| n > bn) {
            best = Some((c, n));
        }
    }
    let inside = rows_in(rows, s, e);
    let before = rows_in(rows, s.saturating_sub(SWAP_WINDOW_S), s);
    let swap_growth_bytes = match (
        inside.iter().filter_map(|r| r.swap_used_bytes).max(),
        before.iter().filter_map(|r| r.swap_used_bytes).min(),
    ) {
        (Some(a), Some(b)) => Some(a.saturating_sub(b).max(0)),
        _ => None,
    };
    let start_s = s.saturating_sub(origin);
    let end_s = e.saturating_sub(origin);
    Interval {
        start_s,
        end_s,
        length_s: end_s.saturating_sub(start_s).saturating_add(1),
        overloaded_seconds,
        cause: best.map_or(Cause::Unknown, |(c, _)| c),
        delay_max_us: inside.iter().map(|r| r.delay_max_us).max().unwrap_or(0),
        proc_cpu_max_permille: inside
            .iter()
            .filter_map(|r| clamp_permille(r.proc_cpu_permille))
            .max(),
        sys_cpu_max_permille: inside
            .iter()
            .filter_map(|r| clamp_permille(r.sys_cpu_permille))
            .max(),
        swap_growth_bytes,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkerSeconds {
    pub worker_id: String,
    /// 기준점부터의 초.
    pub t: Vec<i64>,
    pub delay_max_us: Vec<i64>,
    /// 0..=1000으로 자른 값.
    pub proc_cpu_permille: Vec<Option<i64>>,
    pub sys_cpu_permille: Vec<Option<i64>>,
    pub proc_mem_bytes: Vec<Option<i64>>,
    pub used_mem_bytes: Vec<Option<i64>>,
    pub swap_used_bytes: Vec<Option<i64>>,
    /// `None` = 과부하 아님.
    pub cause: Vec<Option<Cause>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SecondsResponse {
    pub origin_ts: Option<i64>,
    pub workers: Vec<WorkerSeconds>,
}

/// 판정받은 줄(`picks` = `(줄 위치, 원인)`, 위치 오름차순)을 열 배열로 옮긴다.
fn seconds_columns(
    worker_id: String,
    rows: Vec<HealthSecondRow>,
    picks: &[(usize, Option<Cause>)],
    origin: i64,
) -> WorkerSeconds {
    let n = picks.len();
    let mut s = WorkerSeconds {
        worker_id,
        t: Vec::with_capacity(n),
        delay_max_us: Vec::with_capacity(n),
        proc_cpu_permille: Vec::with_capacity(n),
        sys_cpu_permille: Vec::with_capacity(n),
        proc_mem_bytes: Vec::with_capacity(n),
        used_mem_bytes: Vec::with_capacity(n),
        swap_used_bytes: Vec::with_capacity(n),
        cause: Vec::with_capacity(n),
    };
    let mut picks = picks.iter().peekable();
    for (i, r) in rows.into_iter().enumerate() {
        match picks.peek() {
            Some(&&(idx, cause)) if idx == i => {
                picks.next();
                s.t.push(r.ts_second.saturating_sub(origin));
                s.delay_max_us.push(r.delay_max_us);
                s.proc_cpu_permille
                    .push(clamp_permille(r.proc_cpu_permille));
                s.sys_cpu_permille.push(clamp_permille(r.sys_cpu_permille));
                s.proc_mem_bytes.push(r.proc_mem_bytes);
                s.used_mem_bytes.push(r.used_mem_bytes);
                s.swap_used_bytes.push(r.swap_used_bytes);
                s.cause.push(cause);
            }
            Some(_) => {}
            None => break,
        }
    }
    s
}

/// 묶음 CPU 합에 한 줄을 더한다: 0..=1000으로 자른 뒤 `saturating_add`.
pub fn add_sibling_cpu(sum: &mut HashMap<i64, i64>, ts_second: i64, proc_cpu_permille: i64) {
    let e = sum.entry(ts_second).or_insert(0);
    *e = e.saturating_add(proc_cpu_permille.clamp(0, 1000));
}

/// `target`과 같은 묶음이고 부하 상태를 보내는 다른 부하기의 자리(오름차순).
pub fn bundle_siblings(workers: &[RunWorkerRow], target: usize) -> Vec<usize> {
    let hosts: Vec<Option<&str>> = workers.iter().map(|w| w.hostname.as_deref()).collect();
    let bundle_of = bundle_index(&hosts);
    (0..workers.len())
        .filter(|&j| j != target && bundle_of[j] == bundle_of[target] && workers[j].reports_health)
        .collect()
}

/// 한 부하기의 판정받은 줄(기준점 이후·`end_ts` 이전)을 열 배열로 낸다.
/// `bundle` = 같은 묶음의 다른 부하기가 낸 초별 부하기 CPU 합(`add_sibling_cpu`로 만든다) — 이 부하기의 값을 더해 판정한다.
/// 부하 상태를 보내지 않는 부하기(`reports_health` 거짓)는 줄이 비고, `origin_ts`가 없으면 열이 모두 빈다.
pub fn build_worker_seconds(
    mut target: WorkerRows,
    mut bundle: HashMap<i64, i64>,
    origin_ts: Option<i64>,
    end_ts: Option<i64>,
) -> WorkerSeconds {
    if !target.worker.reports_health {
        target.rows.clear();
    }
    if let Some(end) = end_ts {
        target.rows.retain(|r| r.ts_second <= end);
    }
    debug_assert!(
        target
            .rows
            .windows(2)
            .all(|p| p[0].ts_second <= p[1].ts_second)
    );
    for r in &target.rows {
        if let Some(cpu) = r.proc_cpu_permille {
            add_sibling_cpu(&mut bundle, r.ts_second, cpu);
        }
    }
    let causes = judge_seconds(&target.rows, &bundle);
    let Some(origin) = origin_ts else {
        return seconds_columns(target.worker.worker_id, Vec::new(), &[], 0);
    };
    let picks: Vec<(usize, Option<Cause>)> = target
        .rows
        .iter()
        .zip(causes)
        .enumerate()
        .filter(|(_, (r, _))| r.ts_second >= origin)
        .map(|(i, (_, c))| (i, c))
        .collect();
    seconds_columns(target.worker.worker_id, target.rows, &picks, origin)
}

/// 부하기가 하나도 없으면 `None`. `window` = 유지 구간 `[lo, hi)`(unix 초) — 있으면 `overloaded_seconds_in_window`.
pub fn build_report(
    mut workers: Vec<WorkerRows>,
    origin_ts: Option<i64>,
    end_ts: Option<i64>,
    window: Option<(i64, i64)>,
) -> Option<WorkerHealthReport> {
    if workers.is_empty() {
        return None;
    }
    let judged = judge_run(&mut workers, origin_ts, end_ts);
    let mut all_hot: Vec<i64> = Vec::new();
    let mut all_seen: Vec<i64> = Vec::new();
    let mut out = Vec::with_capacity(workers.len());
    for (w, j) in workers.iter().zip(&judged.per_worker) {
        let state = if !w.worker.reports_health {
            WorkerMeasured::Old
        } else if w.rows.is_empty() {
            WorkerMeasured::Pending
        } else {
            WorkerMeasured::Measured
        };
        let hot: Vec<(i64, Cause)> = j
            .iter()
            .filter_map(|&(t, _, c)| c.map(|c| (t, c)))
            .collect();
        let hot_ts: Vec<i64> = hot.iter().map(|&(t, _)| t).collect();
        all_seen.extend(j.iter().map(|&(t, _, _)| t));
        all_hot.extend_from_slice(&hot_ts);
        let intervals = match origin_ts {
            Some(origin) => merge(&hot_ts)
                .into_iter()
                .map(|span| build_interval(&w.rows, &hot, span, origin))
                .collect(),
            None => Vec::new(),
        };
        let judged_rows = || j.iter().map(|&(_, i, _)| &w.rows[i]);
        out.push(WorkerHealthWorker {
            worker_id: w.worker.worker_id.clone(),
            hostname: w.worker.hostname.clone(),
            state,
            cpu_count: w.worker.cpu_count,
            total_mem_bytes: w.worker.total_mem_bytes,
            clock_offset_ms: w.worker.clock_offset_ms,
            clock_error_ms: w.worker.clock_error_ms,
            clock_applied_ms: w.worker.clock_applied_ms,
            overloaded_seconds: hot.len() as u64,
            delay_max_us: judged_rows().map(|r| r.delay_max_us).max(),
            proc_cpu_max_permille: judged_rows()
                .filter_map(|r| clamp_permille(r.proc_cpu_permille))
                .max(),
            sys_cpu_max_permille: judged_rows()
                .filter_map(|r| clamp_permille(r.sys_cpu_permille))
                .max(),
            intervals,
        });
    }
    all_hot.sort_unstable();
    all_hot.dedup();
    all_seen.sort_unstable();
    all_seen.dedup();
    let measured = out
        .iter()
        .filter(|w| w.state == WorkerMeasured::Measured)
        .count();
    let state = if measured == out.len() {
        RunMeasured::Measured
    } else if measured > 0 {
        RunMeasured::Partial
    } else {
        RunMeasured::None
    };
    Some(WorkerHealthReport {
        state,
        origin_ts,
        overloaded_seconds: all_hot.len() as u64,
        measured_seconds: all_seen.len() as u64,
        interval_count: merge(&all_hot).len() as u64,
        overloaded_seconds_in_window: window
            .map(|(lo, hi)| all_hot.iter().filter(|&&t| t >= lo && t < hi).count() as u64),
        workers: out,
    })
}

/// 실행 중 화면이 읽는 줄 길이(초) — spec R22의 25초 (`LIVE_WINDOW_S + 2 * SWAP_WINDOW_S`).
pub const LIVE_READ_SPAN_S: i64 = LIVE_WINDOW_S + 2 * SWAP_WINDOW_S;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LiveState {
    Old,
    Pending,
    Normal,
    Overloaded,
    Silent,
    Finished,
}

/// 가장 새 줄.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveValues {
    pub ts_second: i64,
    pub delay_max_us: i64,
    /// 0..=1000으로 자른 값.
    pub proc_cpu_permille: Option<i64>,
    pub sys_cpu_permille: Option<i64>,
    pub proc_mem_bytes: Option<i64>,
    pub used_mem_bytes: Option<i64>,
    pub swap_used_bytes: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveWorker {
    pub worker_id: String,
    pub hostname: Option<String>,
    pub cpu_count: Option<i64>,
    pub total_mem_bytes: Option<i64>,
    pub state: LiveState,
    pub cause: Option<Cause>,
    pub latest: Option<LiveValues>,
    pub swap_growth_bytes: Option<i64>,
    pub overloaded_seconds: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkerHealthLive {
    pub worker_count: u32,
    pub measured: u32,
    pub pending: u32,
    pub old: u32,
    pub overloaded: u32,
    pub silent: u32,
    pub workers: Vec<LiveWorker>,
}

#[derive(Debug, Clone)]
pub struct LiveInput {
    pub worker: RunWorkerRow,
    /// 가장 새 `LIVE_READ_SPAN_S`초, 오름차순.
    pub recent: Vec<HealthSecondRow>,
    /// 기준점 이후 과부하인 줄 수(기준점 없으면 0).
    pub overloaded_seconds: u64,
    /// 기준점 이후 첫 줄의 스왑(기준점 없으면 `None`).
    pub first_swap_bytes: Option<i64>,
    /// 마지막 상태 메시지 뒤 지난 시간. `None` = 아직 한 번도 못 받았거나 컨트롤러가 모름.
    pub silent_for_ms: Option<u64>,
    /// 그 부하기가 끝 단계를 보고했다.
    pub finished: bool,
}

/// 부하기가 하나도 없으면 `None`.
pub fn build_live(mut workers: Vec<LiveInput>) -> Option<WorkerHealthLive> {
    if workers.is_empty() {
        return None;
    }
    let all_causes = judge_all(workers.iter_mut().map(|w| (&w.worker, &mut w.recent)));
    let (mut measured, mut pending, mut old, mut overloaded, mut silent) = (0, 0, 0, 0, 0);
    let mut out = Vec::with_capacity(workers.len());
    for (w, causes) in workers.iter().zip(all_causes) {
        if !w.worker.reports_health {
            old += 1;
        } else if w.recent.is_empty() {
            pending += 1;
        } else {
            measured += 1;
        }
        let newest_hot = w.recent.last().and_then(|last| {
            let lo = last.ts_second.saturating_sub(LIVE_WINDOW_S - 1);
            w.recent
                .iter()
                .zip(&causes)
                .rev()
                .take_while(|(r, _)| r.ts_second >= lo)
                .find_map(|(_, c)| *c)
        });
        let state = if !w.worker.reports_health {
            LiveState::Old
        } else if w.finished {
            LiveState::Finished
        } else if w.silent_for_ms.is_some_and(|ms| ms > LIVE_SILENT_MS) {
            LiveState::Silent
        } else if w.recent.is_empty() {
            LiveState::Pending
        } else if newest_hot.is_some() {
            LiveState::Overloaded
        } else {
            LiveState::Normal
        };
        match state {
            LiveState::Overloaded => overloaded += 1,
            LiveState::Silent => silent += 1,
            _ => {}
        }
        let latest = w.recent.last().map(|r| LiveValues {
            ts_second: r.ts_second,
            delay_max_us: r.delay_max_us,
            proc_cpu_permille: clamp_permille(r.proc_cpu_permille),
            sys_cpu_permille: clamp_permille(r.sys_cpu_permille),
            proc_mem_bytes: r.proc_mem_bytes,
            used_mem_bytes: r.used_mem_bytes,
            swap_used_bytes: r.swap_used_bytes,
        });
        let swap_growth_bytes = match (
            latest.as_ref().and_then(|l| l.swap_used_bytes),
            w.first_swap_bytes,
        ) {
            (Some(now), Some(first)) => Some(now.saturating_sub(first).max(0)),
            _ => None,
        };
        out.push(LiveWorker {
            worker_id: w.worker.worker_id.clone(),
            hostname: w.worker.hostname.clone(),
            cpu_count: w.worker.cpu_count,
            total_mem_bytes: w.worker.total_mem_bytes,
            state,
            cause: if state == LiveState::Overloaded {
                newest_hot
            } else {
                None
            },
            latest,
            swap_growth_bytes,
            // 옛 부하기는 줄을 읽지 않으므로 입력의 값이 있어도 0 (`latest`가 없어 swap_growth_bytes도 `None`).
            overloaded_seconds: if w.worker.reports_health {
                w.overloaded_seconds
            } else {
                0
            },
        });
    }
    Some(WorkerHealthLive {
        worker_count: out.len() as u32,
        measured,
        pending,
        old,
        overloaded,
        silent,
        workers: out,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::worker_health::HealthSecondRow;
    use std::collections::{BTreeMap, HashMap};

    fn row(
        ts: i64,
        delay: i64,
        proc_: Option<i64>,
        sys: Option<i64>,
        swap: Option<i64>,
    ) -> HealthSecondRow {
        HealthSecondRow {
            worker_id: "w".into(),
            ts_second: ts,
            delay_max_us: delay,
            proc_cpu_permille: proc_,
            sys_cpu_permille: sys,
            proc_mem_bytes: None,
            used_mem_bytes: None,
            swap_used_bytes: swap,
        }
    }

    const MIB64: i64 = 67_108_864;

    fn member(id: &str, reports_health: bool, host: Option<&str>) -> RunWorkerRow {
        RunWorkerRow {
            worker_id: id.into(),
            reports_health,
            hostname: host.map(str::to_string),
            cpu_count: Some(4),
            total_mem_bytes: Some(8_000_000_000),
            clock_offset_ms: None,
            clock_error_ms: None,
            clock_applied_ms: None,
        }
    }

    /// 여섯 대: a·b = pc1, c = pc2, old = 상태를 보내지 않는 pc1, n1 = 호스트 없음, n2 = 빈 이름.
    fn equivalence_input() -> Vec<WorkerRows> {
        vec![
            WorkerRows {
                worker: member("a", true, Some("pc1")),
                rows: vec![
                    row(99, 0, Some(100), Some(100), None),
                    row(100, 0, None, Some(100), Some(0)),
                    row(101, 0, Some(100), Some(950), None),
                    row(102, 0, Some(100), Some(950), None),
                    row(103, 60_000, Some(5_000), Some(950), Some(MIB64 + 1)),
                    row(104, 0, Some(100), Some(950), None),
                    row(105, 60_000, Some(100), Some(950), Some(0)),
                ],
            },
            WorkerRows {
                worker: member("b", true, Some("pc1")),
                rows: vec![
                    row(99, 0, Some(5_000), Some(100), None),
                    row(101, 0, Some(400), Some(100), None),
                    row(103, 0, Some(5_000), Some(100), None),
                    row(105, 0, Some(900), Some(100), None),
                ],
            },
            WorkerRows {
                worker: member("c", true, Some("pc2")),
                rows: vec![
                    row(100, 0, Some(50), Some(950), None),
                    row(103, 60_000, Some(50), Some(100), None),
                ],
            },
            WorkerRows {
                worker: member("old", false, Some("pc1")),
                rows: vec![row(102, 0, Some(400), Some(950), None)],
            },
            WorkerRows {
                worker: member("n1", true, None),
                rows: vec![row(101, 0, Some(100), Some(950), None)],
            },
            WorkerRows {
                worker: member("n2", true, Some("")),
                rows: vec![row(101, 0, Some(400), Some(950), None)],
            },
        ]
    }

    /// 모든 부하기를 한꺼번에 판정하는 정답.
    fn build_seconds(
        mut workers: Vec<WorkerRows>,
        origin_ts: Option<i64>,
        end_ts: Option<i64>,
    ) -> SecondsResponse {
        let judged = judge_run(&mut workers, origin_ts, end_ts);
        let origin = origin_ts.unwrap_or(0);
        let out = workers
            .into_iter()
            .zip(judged.per_worker)
            .map(|(w, picks)| {
                let picked: Vec<(usize, Option<Cause>)> =
                    picks.into_iter().map(|(_, i, c)| (i, c)).collect();
                seconds_columns(w.worker.worker_id, w.rows, &picked, origin)
            })
            .collect();
        SecondsResponse {
            origin_ts,
            workers: out,
        }
    }

    #[test]
    fn worker_seconds_equal_all_workers_judgment() {
        let input = equivalence_input();
        let members: Vec<RunWorkerRow> = input.iter().map(|w| w.worker.clone()).collect();
        let all = build_seconds(input.clone(), Some(100), Some(104));
        for (i, w) in input.iter().enumerate() {
            let mut sibling = HashMap::new();
            for j in bundle_siblings(&members, i) {
                for r in input[j].rows.iter().filter(|r| r.ts_second <= 104) {
                    if let Some(cpu) = r.proc_cpu_permille {
                        add_sibling_cpu(&mut sibling, r.ts_second, cpu);
                    }
                }
            }
            let one = build_worker_seconds(w.clone(), sibling, Some(100), Some(104));
            assert_eq!(one, all.workers[i], "worker {}", w.worker.worker_id);
        }
        // 묶음이 판정을 바꾸는 초가 실제로 있다 — 없으면 이 테스트는 묶음을 보지 않는다.
        assert!(all.workers[0].cause.contains(&Some(Cause::Load)));
        assert!(all.workers[0].cause.contains(&Some(Cause::OtherPrograms)));
        assert!(all.workers[0].cause.contains(&Some(Cause::Memory)));
        assert_eq!(all.workers[4].cause, vec![Some(Cause::OtherPrograms)]);
        assert_eq!(all.workers[5].cause, vec![Some(Cause::OtherPrograms)]);
        assert!(all.workers[3].t.is_empty());
    }

    #[test]
    fn bundle_siblings_skip_self_old_and_unnamed() {
        let input = equivalence_input();
        let members: Vec<RunWorkerRow> = input.iter().map(|w| w.worker.clone()).collect();
        assert_eq!(bundle_siblings(&members, 0), vec![1]);
        assert_eq!(bundle_siblings(&members, 1), vec![0]);
        assert_eq!(bundle_siblings(&members, 2), Vec::<usize>::new());
        assert_eq!(bundle_siblings(&members, 3), vec![0, 1]);
        assert_eq!(bundle_siblings(&members, 4), Vec::<usize>::new());
        assert_eq!(bundle_siblings(&members, 5), Vec::<usize>::new());
    }

    #[test]
    fn add_sibling_cpu_clamps_and_saturates() {
        let mut m = HashMap::new();
        add_sibling_cpu(&mut m, 7, 5_000);
        add_sibling_cpu(&mut m, 7, -3);
        add_sibling_cpu(&mut m, 7, 400);
        assert_eq!(m[&7], 1_400);
    }

    #[test]
    fn constants_match_fixture() {
        let f: serde_json::Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../testdata/worker_health_constants.json"
        )))
        .unwrap();
        assert_eq!(f["cpu_saturated_permille"], CPU_SATURATED_PERMILLE);
        assert_eq!(f["stall_us"], STALL_US);
    }

    #[test]
    fn c_threshold_is_900() {
        let b = HashMap::new();
        assert_eq!(
            judge_seconds(&[row(0, 0, None, Some(900), None)], &b),
            vec![Some(Cause::OtherPrograms)]
        );
        assert_eq!(
            judge_seconds(&[row(0, 0, None, Some(899), None)], &b),
            vec![None]
        );
        assert_eq!(
            judge_seconds(&[row(0, 0, None, None, None)], &b),
            vec![None]
        );
    }

    #[test]
    fn s_threshold_is_50ms() {
        let b = HashMap::new();
        assert_eq!(
            judge_seconds(&[row(0, 50_000, None, None, None)], &b),
            vec![Some(Cause::Unknown)]
        );
        assert_eq!(
            judge_seconds(&[row(0, 49_999, None, None, None)], &b),
            vec![None]
        );
    }

    #[test]
    fn cpu_values_are_clamped() {
        assert_eq!(clamp_permille(Some(4_294_967_295)), Some(1000));
        assert_eq!(clamp_permille(Some(-5)), Some(0));
        assert_eq!(clamp_permille(None), None);
        // 묶음 CPU 500, sys 4,294,967,295 → 1000으로 잘려 500 × 2 ≥ 1000 → load
        let b = HashMap::from([(0_i64, 500_i64)]);
        assert_eq!(
            judge_seconds(&[row(0, 0, Some(500), Some(4_294_967_295), None)], &b),
            vec![Some(Cause::Load)]
        );
    }

    #[test]
    fn load_share_boundary() {
        // sys 900: 묶음 450 → load, 449 → other_programs
        assert_eq!(
            judge_seconds(
                &[row(0, 0, None, Some(900), None)],
                &HashMap::from([(0, 450)])
            ),
            vec![Some(Cause::Load)]
        );
        assert_eq!(
            judge_seconds(
                &[row(0, 0, None, Some(900), None)],
                &HashMap::from([(0, 449)])
            ),
            vec![Some(Cause::OtherPrograms)]
        );
    }

    #[test]
    fn memory_needs_stall_and_swap_growth() {
        // 0..=30초, 스왑은 15초부터 64MiB. 큰 멈춤은 5초·4초·26초.
        let mk = |stalls: &[i64]| -> Vec<HealthSecondRow> {
            (0..=30)
                .map(|t| {
                    row(
                        t,
                        if stalls.contains(&t) { 60_000 } else { 0 },
                        None,
                        None,
                        Some(if t >= 15 { MIB64 } else { 0 }),
                    )
                })
                .collect()
        };
        let b = HashMap::new();
        let v = judge_seconds(&mk(&[5]), &b); // [5,15] 최대 64MiB − [-5,5] 최소 0
        assert_eq!(v[5], Some(Cause::Memory));
        let v = judge_seconds(&mk(&[4]), &b); // [4,14] 최대 0
        assert_eq!(v[4], Some(Cause::Unknown));
        let v = judge_seconds(&mk(&[26]), &b); // [16,26] 최소 64MiB
        assert_eq!(v[26], Some(Cause::Unknown));
        assert_eq!(v.iter().filter(|c| c.is_some()).count(), 1);
    }

    #[test]
    fn swap_growth_one_byte_short_is_not_memory() {
        let rows = vec![
            row(0, 60_000, None, None, Some(0)),
            row(1, 0, None, None, Some(MIB64 - 1)),
        ];
        assert_eq!(
            judge_seconds(&rows, &HashMap::new())[0],
            Some(Cause::Unknown)
        );
    }

    #[test]
    fn swap_missing_is_not_memory() {
        let rows = vec![
            row(0, 60_000, None, None, None),
            row(1, 0, None, None, Some(MIB64)),
        ];
        assert_eq!(
            judge_seconds(&rows, &HashMap::new())[0],
            Some(Cause::Unknown)
        ); // [−10,0]에 값 없음
    }

    #[test]
    fn memory_wins_over_cpu() {
        let rows = vec![
            row(0, 60_000, Some(900), Some(1000), Some(0)),
            row(1, 0, None, None, Some(MIB64)),
        ];
        assert_eq!(
            judge_seconds(&rows, &HashMap::from([(0, 900)]))[0],
            Some(Cause::Memory)
        );
    }

    #[test]
    fn bundles_by_hostname() {
        assert_eq!(
            bundle_index(&[Some("a"), Some("b"), Some("a"), None, Some(""), None]),
            vec![0, 1, 0, 2, 3, 4]
        );
        // 빈 이름끼리는 묶지 않는다
        assert_eq!(bundle_index(&[Some(""), Some("")]), vec![0, 1]);
    }

    #[test]
    fn bundle_cpu_sums_same_second() {
        let w0 = vec![
            row(10, 0, Some(300), None, None),
            row(11, 0, None, None, None),
        ];
        let w1 = vec![
            row(10, 0, Some(200), None, None),
            row(12, 0, Some(5_000), None, None),
        ];
        let sums = bundle_cpu(&[&w0, &w1], &[0, 0]);
        assert_eq!(sums.len(), 1);
        assert_eq!(sums[0].get(&10), Some(&500));
        assert_eq!(sums[0].get(&11).copied().unwrap_or(0), 0);
        assert_eq!(sums[0].get(&12), Some(&1000)); // 5,000 → 1000으로 자름
    }

    #[test]
    fn extreme_ts_second_does_not_overflow() {
        let rows = vec![
            row(i64::MIN, 60_000, None, None, Some(0)),
            row(i64::MAX, 60_000, None, None, Some(MIB64)),
        ];
        // 각 줄의 구간에는 자기 자신뿐이라 스왑 증가가 0 → memory 아님
        assert_eq!(
            judge_seconds(&rows, &HashMap::new()),
            vec![Some(Cause::Unknown), Some(Cause::Unknown)]
        );
    }

    fn opt(s: &str) -> Option<i64> {
        if s.is_empty() {
            None
        } else {
            Some(s.parse().unwrap())
        }
    }

    fn load_real(name: &str) -> BTreeMap<String, Vec<HealthSecondRow>> {
        let path = format!(
            "{}/../../docs/superpowers/specs/2026-12-12-worker-overload-probe/real/{name}.csv",
            env!("CARGO_MANIFEST_DIR")
        );
        let text = std::fs::read_to_string(path).unwrap();
        let mut per: BTreeMap<String, Vec<HealthSecondRow>> = BTreeMap::new();
        for line in text.lines().skip(1).filter(|l| !l.is_empty()) {
            let c: Vec<&str> = line.split(',').collect();
            let r = HealthSecondRow {
                worker_id: c[0].to_string(),
                ts_second: c[1].parse().unwrap(),
                delay_max_us: c[2].parse().unwrap(),
                proc_cpu_permille: opt(c[3]),
                sys_cpu_permille: opt(c[4]),
                proc_mem_bytes: opt(c[5]),
                used_mem_bytes: opt(c[6]),
                swap_used_bytes: opt(c[7]),
            };
            per.entry(c[0].to_string()).or_default().push(r);
        }
        per
    }

    fn real_counts(name: &str) -> BTreeMap<Cause, usize> {
        let per = load_real(name);
        let mut all: Vec<Vec<HealthSecondRow>> = per.into_values().collect();
        for v in &mut all {
            v.sort_by_key(|r| r.ts_second);
        }
        let refs: Vec<&[HealthSecondRow]> = all.iter().map(|v| v.as_slice()).collect();
        let bundle_of = vec![0; all.len()];
        let sums = bundle_cpu(&refs, &bundle_of);
        let mut counts = BTreeMap::new();
        for v in &all {
            for cause in judge_seconds(v, &sums[0]).into_iter().flatten() {
                *counts.entry(cause).or_insert(0) += 1;
            }
        }
        counts
    }

    #[test]
    fn real_probe_counts() {
        assert_eq!(real_counts("idle"), BTreeMap::new());
        assert_eq!(real_counts("half"), BTreeMap::new());
        assert_eq!(real_counts("quiet300"), BTreeMap::new());
        assert_eq!(
            real_counts("ext"),
            BTreeMap::from([(Cause::OtherPrograms, 60)])
        );
        assert_eq!(real_counts("self"), BTreeMap::from([(Cause::Load, 236)]));
        assert_eq!(real_counts("mem"), BTreeMap::from([(Cause::Memory, 1)]));
    }

    fn wr(id: &str, host: Option<&str>, reports: bool, rows: Vec<HealthSecondRow>) -> WorkerRows {
        WorkerRows {
            worker: RunWorkerRow {
                worker_id: id.to_string(),
                reports_health: reports,
                hostname: host.map(str::to_string),
                cpu_count: Some(12),
                total_mem_bytes: Some(1_000),
                clock_offset_ms: None,
                clock_error_ms: None,
                clock_applied_ms: None,
            },
            rows,
        }
    }

    fn hot(ts: i64) -> HealthSecondRow {
        row(ts, 0, Some(0), Some(950), None)
    }

    fn calm(ts: i64) -> HealthSecondRow {
        row(ts, 100, Some(10), Some(100), None)
    }

    #[test]
    fn no_workers_is_none() {
        assert_eq!(build_report(vec![], Some(0), None, None), None);
    }

    #[test]
    fn gap_of_four_merges_gap_of_five_splits() {
        let rows = |hots: &[i64]| {
            (100..=120)
                .map(|t| if hots.contains(&t) { hot(t) } else { calm(t) })
                .collect::<Vec<_>>()
        };
        let r = build_report(
            vec![wr("w", Some("h"), true, rows(&[100, 105]))],
            Some(100),
            None,
            None,
        )
        .unwrap();
        let iv = &r.workers[0].intervals;
        assert_eq!(iv.len(), 1);
        assert_eq!(
            (
                iv[0].start_s,
                iv[0].end_s,
                iv[0].length_s,
                iv[0].overloaded_seconds
            ),
            (0, 5, 6, 2)
        );
        let r = build_report(
            vec![wr("w", Some("h"), true, rows(&[100, 106]))],
            Some(100),
            None,
            None,
        )
        .unwrap();
        assert_eq!(r.workers[0].intervals.len(), 2);
        assert_eq!(r.interval_count, 2);
        assert_eq!(r.overloaded_seconds, 2);
        assert_eq!(r.measured_seconds, 21);
    }

    #[test]
    fn interval_cause_majority_then_declaration_order() {
        // 100: other_programs(묶음 0), 101·102: load(묶음 500) → load
        let rows = vec![
            hot(100),
            row(101, 0, Some(500), Some(950), None),
            row(102, 0, Some(500), Some(950), None),
        ];
        let r = build_report(vec![wr("w", None, true, rows)], Some(100), None, None).unwrap();
        assert_eq!(r.workers[0].intervals[0].cause, Cause::Load);
        // 100·101: other_programs, 102: load → 선언 순서가 뒤여도 많은 쪽(other_programs)
        let rows = vec![hot(100), hot(101), row(102, 0, Some(500), Some(950), None)];
        let r = build_report(vec![wr("w", None, true, rows)], Some(100), None, None).unwrap();
        assert_eq!(r.workers[0].intervals[0].cause, Cause::OtherPrograms);
        // 1 : 1 → 선언 순서(load가 other_programs보다 앞)
        let rows = vec![hot(100), row(101, 0, Some(500), Some(950), None)];
        let r = build_report(vec![wr("w", None, true, rows)], Some(100), None, None).unwrap();
        assert_eq!(r.workers[0].intervals[0].cause, Cause::Load);
    }

    #[test]
    fn interval_maxima_cover_every_row_in_range() {
        let rows = vec![
            hot(100),
            row(101, 7_000, Some(30), Some(100), None),
            hot(102),
        ];
        let r = build_report(vec![wr("w", None, true, rows)], Some(100), None, None).unwrap();
        let iv = &r.workers[0].intervals[0];
        assert_eq!(
            (
                iv.delay_max_us,
                iv.proc_cpu_max_permille,
                iv.sys_cpu_max_permille
            ),
            (7_000, Some(30), Some(950))
        );
        assert_eq!(iv.swap_growth_bytes, None);
    }

    #[test]
    fn interval_swap_growth() {
        // 기준점 100. 95초 스왑 10, 100초(과부하) 50, 101초(과부하) 40 → 최대 50 − [90,100] 최소 10 = 40
        let rows = vec![
            row(95, 0, None, None, Some(10)),
            row(100, 0, None, Some(950), Some(50)),
            row(101, 0, None, Some(950), Some(40)),
        ];
        let r = build_report(vec![wr("w", None, true, rows)], Some(100), None, None).unwrap();
        assert_eq!(r.workers[0].intervals[0].swap_growth_bytes, Some(40));
        // 줄어든 쪽이면 0 — 구간 첫 줄에 스왑 값이 없어 [90,100]의 최소는 95초의 90, 구간 안 최대는 101초의 50
        let rows = vec![
            row(95, 0, None, None, Some(90)),
            row(100, 0, None, Some(950), None),
            row(101, 0, None, Some(950), Some(50)),
        ];
        let r = build_report(vec![wr("w", None, true, rows)], Some(100), None, None).unwrap();
        assert_eq!(r.workers[0].intervals[0].swap_growth_bytes, Some(0));
    }

    #[test]
    fn rows_before_origin_are_not_judged() {
        let r = build_report(
            vec![wr("w", None, true, vec![hot(90), hot(91)])],
            Some(100),
            None,
            None,
        )
        .unwrap();
        assert_eq!(r.state, RunMeasured::Measured);
        assert_eq!(r.workers[0].state, WorkerMeasured::Measured);
        assert_eq!(
            (r.overloaded_seconds, r.measured_seconds, r.interval_count),
            (0, 0, 0)
        );
        assert!(r.workers[0].intervals.is_empty());
        assert_eq!(r.workers[0].delay_max_us, None);
    }

    #[test]
    fn rows_after_end_are_ignored() {
        let r = build_report(
            vec![wr("w", None, true, vec![calm(100), hot(103)])],
            Some(100),
            Some(102),
            None,
        )
        .unwrap();
        assert_eq!((r.overloaded_seconds, r.measured_seconds), (0, 1));
        // 끝 뒤의 줄만 있으면 pending
        let r = build_report(
            vec![wr("w", None, true, vec![hot(103)])],
            Some(100),
            Some(102),
            None,
        )
        .unwrap();
        assert_eq!(r.workers[0].state, WorkerMeasured::Pending);
    }

    #[test]
    fn no_origin_reports_measurement_only() {
        let r = build_report(vec![wr("w", None, true, vec![hot(100)])], None, None, None).unwrap();
        assert_eq!(r.origin_ts, None);
        assert_eq!(r.state, RunMeasured::Measured);
        assert_eq!(
            (r.overloaded_seconds, r.measured_seconds, r.interval_count),
            (0, 0, 0)
        );
    }

    #[test]
    fn run_state_measured_partial_none() {
        let m = || wr("a", None, true, vec![calm(100)]);
        let old = || wr("b", None, false, vec![]);
        let pend = || wr("c", None, true, vec![]);
        assert_eq!(
            build_report(vec![m()], Some(100), None, None)
                .unwrap()
                .state,
            RunMeasured::Measured
        );
        let r = build_report(vec![m(), old(), pend()], Some(100), None, None).unwrap();
        assert_eq!(r.state, RunMeasured::Partial);
        assert_eq!(
            r.workers.iter().map(|w| w.state).collect::<Vec<_>>(),
            vec![
                WorkerMeasured::Measured,
                WorkerMeasured::Old,
                WorkerMeasured::Pending
            ]
        );
        assert_eq!(
            build_report(vec![old(), pend()], Some(100), None, None)
                .unwrap()
                .state,
            RunMeasured::None
        );
    }

    #[test]
    fn run_totals_are_union_across_workers() {
        // a: 100·101 과부하, b: 101·102 과부하(다른 PC) → 한 대라도 과부하 3초, 구간 1
        let a = wr("a", Some("pc1"), true, vec![hot(100), hot(101), calm(102)]);
        let b = wr("b", Some("pc2"), true, vec![calm(100), hot(101), hot(102)]);
        let r = build_report(vec![a, b], Some(100), None, Some((101, 103))).unwrap();
        assert_eq!(
            (r.overloaded_seconds, r.measured_seconds, r.interval_count),
            (3, 3, 1)
        );
        assert_eq!(r.overloaded_seconds_in_window, Some(2)); // 101·102
        assert_eq!(r.workers[0].overloaded_seconds, 2);
    }

    #[test]
    fn window_absent_omits_key() {
        let r = build_report(
            vec![wr("w", None, true, vec![hot(100)])],
            Some(100),
            None,
            None,
        )
        .unwrap();
        let v = serde_json::to_value(&r).unwrap();
        assert!(
            !v.as_object()
                .unwrap()
                .contains_key("overloaded_seconds_in_window")
        );
        assert!(
            v["workers"][0]
                .as_object()
                .unwrap()
                .contains_key("hostname")
        );
        assert!(v["workers"][0]["hostname"].is_null());
    }

    #[test]
    fn extreme_seconds_do_not_overflow() {
        let rows = vec![hot(i64::MIN), hot(i64::MAX)];
        let r = build_report(
            vec![wr("w", None, true, rows)],
            Some(i64::MIN),
            None,
            Some((i64::MIN, i64::MAX)),
        )
        .unwrap();
        let iv = &r.workers[0].intervals;
        assert_eq!(iv.len(), 2);
        assert_eq!(
            (
                iv[0].start_s,
                iv[0].end_s,
                iv[0].length_s,
                iv[0].overloaded_seconds
            ),
            (0, 0, 1, 1)
        );
        assert_eq!(
            (
                iv[1].start_s,
                iv[1].end_s,
                iv[1].length_s,
                iv[1].overloaded_seconds
            ),
            (i64::MAX, i64::MAX, 1, 1)
        );
        assert_eq!(iv[1].swap_growth_bytes, None);
        assert_eq!(
            (r.overloaded_seconds, r.measured_seconds, r.interval_count),
            (2, 2, 2)
        );
        // 창 [MIN, MAX)는 MAX초를 포함하지 않는다
        assert_eq!(r.overloaded_seconds_in_window, Some(1));
    }

    #[test]
    fn old_worker_rows_are_not_read() {
        let a = wr("a", Some("pc"), true, vec![calm(100)]);
        let b = wr("b", Some("pc"), false, vec![hot(100), hot(101)]);
        let r = build_report(vec![a, b], Some(100), None, None).unwrap();
        let b = &r.workers[1];
        assert_eq!(b.state, WorkerMeasured::Old);
        assert!(b.intervals.is_empty());
        assert_eq!(b.overloaded_seconds, 0);
        assert_eq!(b.delay_max_us, None);
        assert_eq!(
            (r.overloaded_seconds, r.measured_seconds, r.interval_count),
            (0, 1, 0)
        );
        assert_eq!(r.state, RunMeasured::Partial);
    }

    #[test]
    fn pre_origin_rows_feed_the_judgment() {
        // 100초: 큰 멈춤 + [100,110] 스왑 최대 64MiB. [90,100] 최소가 95초의 0이면 증가 64MiB → memory
        let with_95 = vec![
            row(95, 0, None, None, Some(0)),
            row(100, 60_000, None, None, Some(MIB64)),
        ];
        let r = build_report(vec![wr("w", None, true, with_95)], Some(100), None, None).unwrap();
        assert_eq!(r.workers[0].intervals[0].cause, Cause::Memory);
        // 95초 줄이 없으면 [90,100] 최소가 64MiB라 증가 0 → unknown
        let without = vec![row(100, 60_000, None, None, Some(MIB64))];
        let r = build_report(vec![wr("w", None, true, without)], Some(100), None, None).unwrap();
        assert_eq!(r.workers[0].intervals[0].cause, Cause::Unknown);
    }

    fn real_report(name: &str) -> WorkerHealthReport {
        let per = load_real(name);
        let origin = per
            .values()
            .flat_map(|v| v.iter().map(|r| r.ts_second))
            .min()
            .unwrap();
        let workers = per
            .into_iter()
            .map(|(id, mut rows)| {
                rows.sort_by_key(|r| r.ts_second);
                wr(&id, Some("pc"), true, rows)
            })
            .collect();
        build_report(workers, Some(origin), None, None).unwrap()
    }

    fn spans(r: &WorkerHealthReport) -> Vec<Vec<(i64, i64, u64)>> {
        r.workers
            .iter()
            .map(|w| {
                w.intervals
                    .iter()
                    .map(|i| (i.start_s, i.end_s, i.overloaded_seconds))
                    .collect()
            })
            .collect()
    }

    #[test]
    fn real_probe_intervals() {
        // 기준점 = 그 CSV의 가장 이른 초. (파일) → 부하기별 (start_s, end_s, 과부하 초 수), run의 (과부하 초, 구간 수)
        let r = real_report("ext");
        assert_eq!(spans(&r), vec![vec![(0, 59, 60)]]);
        let r = real_report("self");
        assert_eq!(spans(&r), vec![vec![(1, 59, 59)]; 4]);
        assert_eq!((r.overloaded_seconds, r.interval_count), (59, 1));
        assert!(
            r.workers
                .iter()
                .all(|w| w.intervals[0].cause == Cause::Load)
        );
        let r = real_report("mem");
        assert_eq!(spans(&r), vec![vec![(51, 51, 1)]]);
        assert_eq!(r.workers[0].intervals[0].cause, Cause::Memory);
        assert_eq!(real_report("half").overloaded_seconds, 0);
    }

    fn next_cause(c: Cause) -> Option<Cause> {
        match c {
            Cause::Memory => Some(Cause::Load),
            Cause::Load => Some(Cause::OtherPrograms),
            Cause::OtherPrograms => Some(Cause::Unknown),
            Cause::Unknown => None,
        }
    }

    fn next_worker_measured(c: WorkerMeasured) -> Option<WorkerMeasured> {
        match c {
            WorkerMeasured::Old => Some(WorkerMeasured::Pending),
            WorkerMeasured::Pending => Some(WorkerMeasured::Measured),
            WorkerMeasured::Measured => None,
        }
    }

    fn next_run_measured(c: RunMeasured) -> Option<RunMeasured> {
        match c {
            RunMeasured::Measured => Some(RunMeasured::Partial),
            RunMeasured::Partial => Some(RunMeasured::None),
            RunMeasured::None => None,
        }
    }

    /// 첫 변형부터 `next`를 따라 가며 직렬화한 낱말 목록.
    fn words<T: Serialize + Copy>(
        first: T,
        next: impl Fn(T) -> Option<T>,
    ) -> Vec<serde_json::Value> {
        let mut out = vec![serde_json::to_value(first).unwrap()];
        let mut cur = first;
        while let Some(n) = next(cur) {
            out.push(serde_json::to_value(n).unwrap());
            cur = n;
        }
        out
    }

    #[test]
    fn enum_words_match_fixture() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../testdata/worker_health_enums.json"
        )))
        .unwrap();
        assert_eq!(
            serde_json::Value::Array(words(Cause::Memory, next_cause)),
            fixture["cause"]
        );
        assert_eq!(
            serde_json::Value::Array(words(WorkerMeasured::Old, next_worker_measured)),
            fixture["worker_measured"]
        );
        assert_eq!(
            serde_json::Value::Array(words(RunMeasured::Measured, next_run_measured)),
            fixture["run_measured"]
        );
    }

    #[test]
    fn wire_fixture_matches() {
        let mut a = wr("a", Some("pc1"), true, vec![hot(100), hot(101), calm(102)]);
        a.worker.clock_offset_ms = Some(2310);
        a.worker.clock_error_ms = Some(3);
        a.worker.clock_applied_ms = Some(2000);
        let mut b = wr("b", None, false, vec![]);
        b.worker.cpu_count = None;
        b.worker.total_mem_bytes = None;
        let r = build_report(vec![a, b], Some(100), None, Some((101, 103))).unwrap();
        let fixture: serde_json::Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../testdata/worker_health_report.json"
        )))
        .unwrap();
        assert_eq!(serde_json::to_value(&r).unwrap(), fixture);
    }

    fn seconds_input() -> Vec<WorkerRows> {
        vec![wr(
            "a",
            None,
            true,
            vec![
                row(99, 0, None, None, None),
                hot(100),
                row(101, 100, Some(5_000), Some(100), Some(7)),
            ],
        )]
    }

    #[test]
    fn seconds_wire_fixture_matches() {
        let r = build_seconds(seconds_input(), Some(100), None);
        let fixture: serde_json::Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../testdata/worker_health_seconds.json"
        )))
        .unwrap();
        assert_eq!(serde_json::to_value(&r).unwrap(), fixture);
    }

    #[test]
    fn seconds_arrays_have_equal_length() {
        let mut input = seconds_input();
        input.push(wr("old", None, false, vec![hot(100)]));
        input.push(wr("empty", None, true, vec![]));
        let r = build_seconds(input, Some(100), Some(100));
        assert_eq!(r.workers.len(), 3);
        for w in &r.workers {
            let n = w.t.len();
            assert_eq!(w.delay_max_us.len(), n);
            assert_eq!(w.proc_cpu_permille.len(), n);
            assert_eq!(w.sys_cpu_permille.len(), n);
            assert_eq!(w.proc_mem_bytes.len(), n);
            assert_eq!(w.used_mem_bytes.len(), n);
            assert_eq!(w.swap_used_bytes.len(), n);
            assert_eq!(w.cause.len(), n);
        }
        // end_ts 100 → 101초 줄은 버린다
        assert_eq!(r.workers[0].t, vec![0]);
        assert!(r.workers[1].t.is_empty());
        assert!(r.workers[2].t.is_empty());
    }

    #[test]
    fn seconds_without_origin_lists_workers_with_empty_arrays() {
        let r = build_seconds(seconds_input(), None, None);
        assert_eq!(r.origin_ts, None);
        assert_eq!(r.workers.len(), 1);
        assert!(r.workers[0].t.is_empty());
        assert!(build_seconds(vec![], Some(100), None).workers.is_empty());
    }

    #[test]
    fn seconds_t_saturates_on_extreme_ts() {
        let r = build_seconds(
            vec![wr("a", None, true, vec![hot(i64::MIN), hot(i64::MAX)])],
            Some(i64::MIN),
            None,
        );
        assert_eq!(r.workers[0].t, vec![0, i64::MAX]);
        let r = build_seconds(
            vec![wr("a", None, true, vec![hot(i64::MAX)])],
            Some(-1),
            None,
        );
        assert_eq!(r.workers[0].t, vec![i64::MAX]);
    }

    fn li(id: &str, host: Option<&str>, rows: Vec<HealthSecondRow>) -> LiveInput {
        LiveInput {
            worker: RunWorkerRow {
                worker_id: id.to_string(),
                reports_health: true,
                hostname: host.map(str::to_string),
                cpu_count: Some(12),
                total_mem_bytes: Some(1_000),
                clock_offset_ms: None,
                clock_error_ms: None,
                clock_applied_ms: None,
            },
            recent: rows,
            overloaded_seconds: 0,
            first_swap_bytes: None,
            silent_for_ms: Some(0),
            finished: false,
        }
    }

    /// 100..=110초 calm, `hots`의 초만 `hot`.
    fn eleven(hots: &[i64]) -> Vec<HealthSecondRow> {
        (100..=110)
            .map(|t| if hots.contains(&t) { hot(t) } else { calm(t) })
            .collect()
    }

    fn one(input: LiveInput) -> LiveWorker {
        build_live(vec![input]).unwrap().workers.remove(0)
    }

    #[test]
    fn live_read_span_is_25() {
        assert_eq!(LIVE_READ_SPAN_S, 25);
    }

    #[test]
    fn live_no_workers_is_none() {
        assert_eq!(build_live(vec![]), None);
    }

    #[test]
    fn live_normal_then_overloaded_within_five_seconds() {
        let w = one(li("a", Some("pc"), eleven(&[106])));
        assert_eq!(w.state, LiveState::Overloaded);
        assert_eq!(w.cause, Some(Cause::OtherPrograms));
        let w = one(li("a", Some("pc"), eleven(&[105])));
        assert_eq!(w.state, LiveState::Normal);
        assert_eq!(w.cause, None);
        assert_eq!(w.latest.unwrap().ts_second, 110);
    }

    #[test]
    fn live_cause_is_newest_overloaded_second() {
        let mut rows = eleven(&[107]);
        rows[9] = row(109, 0, Some(500), Some(950), None);
        let w = one(li("a", Some("pc"), rows));
        assert_eq!(w.state, LiveState::Overloaded);
        assert_eq!(w.cause, Some(Cause::Load));
        // 반대: 107초 load, 109초 other_programs → 가장 새 109초의 원인
        let mut rows = eleven(&[109]);
        rows[7] = row(107, 0, Some(500), Some(950), None);
        let w = one(li("a", Some("pc"), rows));
        assert_eq!(w.state, LiveState::Overloaded);
        assert_eq!(w.cause, Some(Cause::OtherPrograms));
    }

    #[test]
    fn live_silent_after_5000ms() {
        let state = |silent: Option<u64>, rows: Vec<HealthSecondRow>| {
            let mut i = li("a", Some("pc"), rows);
            i.silent_for_ms = silent;
            one(i).state
        };
        assert_eq!(state(Some(5_000), eleven(&[])), LiveState::Normal);
        assert_eq!(state(Some(5_001), eleven(&[])), LiveState::Silent);
        assert_eq!(state(None, eleven(&[])), LiveState::Normal);
        assert_eq!(state(Some(5_001), vec![]), LiveState::Silent);
        assert_eq!(state(Some(0), vec![]), LiveState::Pending);
        assert_eq!(state(None, vec![]), LiveState::Pending);
    }

    #[test]
    fn finished_worker_is_neither_silent_nor_overloaded() {
        let mut i = li("a", Some("pc"), eleven(&[110]));
        i.finished = true;
        i.silent_for_ms = Some(60_000);
        let l = build_live(vec![i]).unwrap();
        let w = &l.workers[0];
        assert_eq!(w.state, LiveState::Finished);
        assert_eq!(w.cause, None);
        assert_eq!(w.latest.as_ref().unwrap().ts_second, 110);
        assert_eq!((l.overloaded, l.silent, l.measured), (0, 0, 1));
    }

    #[test]
    fn live_old_worker() {
        let mut i = li("a", Some("pc"), vec![hot(100)]);
        i.worker.reports_health = false;
        i.overloaded_seconds = 7;
        i.first_swap_bytes = Some(1);
        let l = build_live(vec![i]).unwrap();
        let w = &l.workers[0];
        assert_eq!(w.state, LiveState::Old);
        assert_eq!(w.cause, None);
        assert_eq!(w.latest, None);
        assert_eq!(w.overloaded_seconds, 0);
        assert_eq!(w.swap_growth_bytes, None);
        assert_eq!(
            (l.old, l.measured, l.pending, l.overloaded, l.silent),
            (1, 0, 0, 0, 0)
        );
    }

    #[test]
    fn no_origin_still_reports_state() {
        let w = one(li("a", Some("pc"), eleven(&[110])));
        assert_eq!(w.state, LiveState::Overloaded);
        assert_eq!(w.overloaded_seconds, 0);
        assert_eq!(w.swap_growth_bytes, None);
    }

    #[test]
    fn live_swap_growth() {
        let rows = |swap: Option<i64>| vec![row(100, 0, Some(10), Some(100), swap)];
        let growth = |latest: Option<i64>, first: Option<i64>| {
            let mut i = li("a", Some("pc"), rows(latest));
            i.first_swap_bytes = first;
            one(i).swap_growth_bytes
        };
        assert_eq!(growth(Some(90), Some(40)), Some(50));
        assert_eq!(growth(Some(90), Some(95)), Some(0));
        assert_eq!(growth(None, Some(40)), None);
        assert_eq!(growth(Some(90), None), None);
    }

    #[test]
    fn live_memory_cause_appears_when_later_rows_arrive() {
        let swap_rows = |stall: i64, swaps: &[(i64, i64)]| -> Vec<HealthSecondRow> {
            swaps
                .iter()
                .map(|&(t, s)| row(t, if t == stall { 60_000 } else { 0 }, None, None, Some(s)))
                .collect()
        };
        let zeros: Vec<(i64, i64)> = (100..=104).map(|t| (t, 0)).collect();
        // 100초 큰 멈춤, 스왑 모두 0 → 100초는 unknown
        let w = one(li("a", Some("pc"), swap_rows(100, &zeros)));
        assert_eq!(
            (w.state, w.cause),
            (LiveState::Overloaded, Some(Cause::Unknown))
        );
        // 105..=108초 스왑 64MiB — n=108, [104,108]에 과부하 초 없음
        let mut later = zeros.clone();
        later.extend((105..=108).map(|t| (t, MIB64)));
        let w = one(li("a", Some("pc"), swap_rows(100, &later)));
        assert_eq!((w.state, w.cause), (LiveState::Normal, None));
        // 104초 큰 멈춤 + 105·106초 스왑 64MiB — n=106, 104초는 memory
        let mut later = zeros.clone();
        later.extend((105..=106).map(|t| (t, MIB64)));
        let w = one(li("a", Some("pc"), swap_rows(104, &later)));
        assert_eq!(
            (w.state, w.cause),
            (LiveState::Overloaded, Some(Cause::Memory))
        );
    }

    #[test]
    fn live_extreme_ts_second_does_not_overflow() {
        let w = one(li("a", Some("pc"), vec![hot(i64::MIN)]));
        assert_eq!(
            (w.state, w.cause),
            (LiveState::Overloaded, Some(Cause::OtherPrograms))
        );
        let w = one(li("a", Some("pc"), vec![hot(i64::MAX)]));
        assert_eq!(
            (w.state, w.cause),
            (LiveState::Overloaded, Some(Cause::OtherPrograms))
        );
        let mut i = li("a", Some("pc"), vec![row(0, 0, None, None, Some(i64::MIN))]);
        i.first_swap_bytes = Some(i64::MAX);
        assert_eq!(one(i).swap_growth_bytes, Some(0));
    }

    #[test]
    fn live_summary_counts() {
        let a = li("a", Some("pc1"), eleven(&[110]));
        let mut b = li("b", Some("pc2"), vec![]);
        b.silent_for_ms = Some(6_000);
        let mut c = li("c", Some("pc3"), vec![]);
        c.worker.reports_health = false;
        let l = build_live(vec![a, b, c]).unwrap();
        assert_eq!(
            (
                l.worker_count,
                l.measured,
                l.pending,
                l.old,
                l.overloaded,
                l.silent
            ),
            (3, 1, 1, 1, 1, 1)
        );
        assert_eq!(
            l.workers.iter().map(|w| w.state).collect::<Vec<_>>(),
            vec![LiveState::Overloaded, LiveState::Silent, LiveState::Old]
        );
    }

    #[test]
    fn live_wire_fixture_matches() {
        let mut a = li("a", Some("pc1"), vec![calm(100), hot(101)]);
        a.overloaded_seconds = 1;
        let mut b = li("b", None, vec![]);
        b.worker.reports_health = false;
        b.worker.cpu_count = None;
        b.worker.total_mem_bytes = None;
        let l = build_live(vec![a, b]).unwrap();
        let fixture: serde_json::Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../testdata/worker_health_live.json"
        )))
        .unwrap();
        assert_eq!(serde_json::to_value(&l).unwrap(), fixture);
    }

    fn next_live_state(c: LiveState) -> Option<LiveState> {
        match c {
            LiveState::Old => Some(LiveState::Pending),
            LiveState::Pending => Some(LiveState::Normal),
            LiveState::Normal => Some(LiveState::Overloaded),
            LiveState::Overloaded => Some(LiveState::Silent),
            LiveState::Silent => Some(LiveState::Finished),
            LiveState::Finished => None,
        }
    }

    #[test]
    fn live_state_words_match_fixture() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../testdata/worker_health_enums.json"
        )))
        .unwrap();
        assert_eq!(
            serde_json::Value::Array(words(LiveState::Old, next_live_state)),
            fixture["live_state"]
        );
    }
}
