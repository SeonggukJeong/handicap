//! 계단 시험(stage-saturation-table) — profile.stair 설정·stages 펼침·정규화.
//! 와이어(proto)엔 없다: 워커는 펼쳐진 `stages`만 받는다.

use std::collections::{BTreeMap, BTreeSet};

use handicap_engine::Stage;
use handicap_engine::percentiles::merge_into;
use hdrhistogram::Histogram;
use serde::{Deserialize, Serialize};

use crate::auto_stop::{AutoStopRecord, EmergencyStats, EmergencyTracker, StopInfo, StopKind};
use crate::sample::window_hist_per_window;
use crate::store::connections::ConnectionSecondRow;
use crate::store::metrics::WindowWithHdr;
use crate::store::open_loop::{OpenLoopSecondRow, WorkerStartRow};
use crate::store::runs::Profile;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StairConfig {
    pub targets: Vec<u32>,
    pub hold_seconds: u32,
    pub ramp_seconds: u32,
    pub discard_seconds: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p99_cap_ms: Option<u32>,
    /// 자동 정지 설정. 없으면 둘 다 끔(a 저장본과 바이트 동일).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_stop: Option<AutoStopConfig>,
}

/// 안쪽 키는 직렬화 때 항상 나온다(끄면 `null`). 입력은 키 생략 허용.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AutoStopConfig {
    #[serde(default)]
    pub saturation: Option<SaturationStopMode>,
    #[serde(default)]
    pub emergency: Option<EmergencyStop>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SaturationStopMode {
    TwoFails,
    FirstFail,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EmergencyStop {
    pub error_rate_pct: f64,
    pub p99_ms: u32,
    pub consecutive_seconds: u32,
    pub min_requests: u32,
}

/// 계단 i마다 `[상승 t_i, 유지 t_i]`. 엔진 stage는 앞 목표→이 목표 선형 보간이라
/// 상승 stage가 경사, 유지 stage가 평평한 구간이 된다.
pub fn expand_stair(c: &StairConfig) -> Vec<Stage> {
    c.targets
        .iter()
        .flat_map(|&t| {
            [
                Stage {
                    target: t,
                    duration_seconds: c.ramp_seconds,
                },
                Stage {
                    target: t,
                    duration_seconds: c.hold_seconds,
                },
            ]
        })
        .collect()
}

pub fn validate_stair(c: &StairConfig) -> Result<(), String> {
    if !(2..=50).contains(&c.targets.len()) {
        return Err("계단 목표는 2개 이상 50개 이하여야 합니다".into());
    }
    if let Some(t) = c.targets.iter().find(|t| !(1..=1_000_000).contains(*t)) {
        return Err(format!(
            "계단 목표 {t}은(는) 1 이상 1,000,000 이하여야 합니다"
        ));
    }
    if c.targets.windows(2).any(|w| w[1] <= w[0]) {
        return Err("계단 목표는 앞보다 커지는 순서(중복 불가)여야 합니다".into());
    }
    if !(20..=3600).contains(&c.hold_seconds) {
        return Err("계단 유지 시간은 20초 이상 3600초 이하여야 합니다".into());
    }
    if !(1..=600).contains(&c.ramp_seconds) {
        return Err("계단 상승 시간은 1초 이상 600초 이하여야 합니다".into());
    }
    if c.discard_seconds > c.hold_seconds - 10 {
        return Err(format!(
            "앞부분 버림은 {}초 이하여야 합니다 (측정 구간이 10초 이상 남아야 함)",
            c.hold_seconds - 10
        ));
    }
    if let Some(cap) = c.p99_cap_ms
        && !(1..=600_000).contains(&cap)
    {
        return Err("p99 상한은 1ms 이상 600,000ms 이하여야 합니다".into());
    }
    if let Some(e) = c.auto_stop.as_ref().and_then(|a| a.emergency.as_ref()) {
        if !(e.error_rate_pct.is_finite() && e.error_rate_pct > 0.0 && e.error_rate_pct <= 100.0) {
            return Err("즉시 정지 오류율은 0 초과 100 이하여야 합니다".into());
        }
        if !(1..=600_000).contains(&e.p99_ms) {
            return Err("즉시 정지 p99는 1ms 이상 600,000ms 이하여야 합니다".into());
        }
        if !(1..=60).contains(&e.consecutive_seconds) {
            return Err("즉시 정지 연속 초는 1초 이상 60초 이하여야 합니다".into());
        }
        if !(1..=100_000).contains(&e.min_requests) {
            return Err("즉시 정지 최소 요청 수는 1 이상 100,000 이하여야 합니다".into());
        }
    }
    Ok(())
}

/// `stair`가 있으면 stages를 펼쳐 채운다(없으면 no-op). 이미 stages가 있으면
/// 펼친 결과와 같을 때만 통과(저장본 재제출 round-trip). 반드시 `validate_run_config` 앞에서.
pub fn normalize_stair(p: &mut Profile) -> Result<(), String> {
    let Some(stair) = p.stair.as_ref() else {
        return Ok(());
    };
    validate_stair(stair)?;
    if p.target_rps.is_some() {
        return Err("계단 시험(stair)과 target_rps는 함께 쓸 수 없습니다".into());
    }
    if p.vu_stages.is_some() {
        return Err("계단 시험(stair)과 vu_stages는 함께 쓸 수 없습니다".into());
    }
    if p.duration_seconds > 0 {
        return Err(
            "계단 시험(stair)에선 duration_seconds를 비워야 합니다 (총 길이 = 계단 합)".into(),
        );
    }
    let expanded = expand_stair(stair);
    match p.stages.as_deref() {
        None | Some([]) => p.stages = Some(expanded),
        Some(existing) if existing == expanded.as_slice() => {}
        Some(_) => {
            return Err("계단 시험(stair)과 stages가 일치하지 않습니다 — stages를 비우세요".into());
        }
    }
    Ok(())
}

// ── 판정 (spec §5.3, bench `saturation.py` 이식) ──────────────────────────
// 모든 p99 비교는 정수 µs.

const ACHIEVED_MIN: f64 = 0.95;
const ERROR_MAX: f64 = 0.01;
const P99_MULT: u64 = 3;
pub(crate) const P99_FAST_US: u64 = 1000;
const P99_FAST_CAP_US: u64 = 5000;
/// knee: 바로 앞 정상 계단 대비 p99 ≥ 1.5× (정수로 `2·cur ≥ 3·prev`) ∧ p99 ≥ 1 ms.
const KNEE_MIN_US: u64 = 1000;

/// 판정에 쓰는 계단 하나의 숫자. `measured`는 누적기가 `complete ∧ 2·measured_seconds ≥ hold − discard`로 채운다.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StepNumbers {
    pub target: u32,
    /// 달성한 초당 반복 수. 없으면 달성 조건을 보지 않는다.
    pub achieved: Option<f64>,
    /// 그 계단에서 생긴 dropped. 없으면 dropped 조건을 보지 않는다.
    pub dropped: Option<u64>,
    pub error_rate: f64,
    pub p99_us: u64,
    pub measured: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepState {
    Ok,
    Spike,
    Saturated,
    Unconfirmed,
    After,
    NotMeasured,
    /// 즉시 정지가 일어난 계단(측정 완결 전) — 자동 정지 기록이 있을 때만.
    EmergencyStopped,
    /// 판정 계단 뒤, 정지 시각 전에 시작한 계단 — 자동 정지 기록이 있을 때만.
    Partial,
    /// 정지 시각 전에 시작하지 않은 계단 — 자동 정지 기록이 있을 때만.
    Skipped,
}

impl StepState {
    /// 행에 측정 숫자(달성·시작율·dropped)를 보이나 — 리포트·내보내기·화면의 단일 기준.
    pub fn shows_numbers(self) -> bool {
        match self {
            Self::Ok | Self::Spike | Self::Saturated | Self::Unconfirmed | Self::After => true,
            Self::NotMeasured | Self::EmergencyStopped | Self::Partial | Self::Skipped => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReasonKind {
    Achieved,
    Dropped,
    Errors,
    P99Cap,
    P99Relative,
}

/// 실패 사유. `value`: achieved = 달성 비율(0..1), dropped = 개수, errors = 오류 비율,
/// p99_cap = p99 ms, p99_relative = 기준 계단 대비 배수.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reason {
    pub kind: ReasonKind,
    pub value: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeadlineKind {
    Saturated,
    Unconfirmed,
    AllOk,
    OkThenUnmeasured,
    NoData,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Judgement {
    pub states: Vec<StepState>,
    pub reasons: Vec<Vec<Reason>>,
    pub slot_limited: Vec<bool>,
    pub last_ok: Option<usize>,
    pub spikes: Vec<usize>,
    pub saturation: Option<usize>,
    pub knee: Option<usize>,
    pub headline: HeadlineKind,
    pub later_ok_after_first_fail: bool,
}

/// bench `step_ok`와 같은 조건·순서. 실패 사유는 해당하는 것을 모두 담는다.
/// `p99_cap_ms`가 있으면 배수 규칙 대신 `p99 < cap`만 보고, 첫 계단에도 적용한다.
pub fn step_ok(
    cur: &StepNumbers,
    prev_ok: Option<&StepNumbers>,
    p99_cap_ms: Option<u32>,
) -> (bool, Vec<Reason>) {
    let mut reasons = Vec::new();
    if let Some(a) = cur.achieved
        && a < ACHIEVED_MIN * f64::from(cur.target)
    {
        reasons.push(Reason {
            kind: ReasonKind::Achieved,
            value: a / f64::from(cur.target),
        });
    }
    if let Some(d) = cur.dropped
        && d != 0
    {
        reasons.push(Reason {
            kind: ReasonKind::Dropped,
            value: d as f64,
        });
    }
    if cur.error_rate >= ERROR_MAX {
        reasons.push(Reason {
            kind: ReasonKind::Errors,
            value: cur.error_rate,
        });
    }
    if let Some(cap) = p99_cap_ms {
        if cur.p99_us >= u64::from(cap) * 1000 {
            reasons.push(Reason {
                kind: ReasonKind::P99Cap,
                value: cur.p99_us as f64 / 1000.0,
            });
        }
    } else if let Some(prev) = prev_ok {
        let limit = if prev.p99_us < P99_FAST_US {
            P99_FAST_CAP_US
        } else {
            P99_MULT.saturating_mul(prev.p99_us)
        };
        if cur.p99_us >= limit {
            reasons.push(Reason {
                kind: ReasonKind::P99Relative,
                value: cur.p99_us as f64 / prev.p99_us.max(1) as f64,
            });
        }
    }
    (reasons.is_empty(), reasons)
}

fn is_slot_limited(reasons: &[Reason]) -> bool {
    !reasons.is_empty()
        && reasons
            .iter()
            .all(|r| matches!(r.kind, ReasonKind::Achieved | ReasonKind::Dropped))
}

/// 계단 표 판정. 걷기는 bench `_walk`와 같고, `unconfirmed`·`after`·`not_measured`는 표시 전용.
pub fn judge(steps: &[StepNumbers], cfg: &StairConfig) -> Judgement {
    let cap = cfg.p99_cap_ms;
    let n = steps.len();
    let mut states = vec![StepState::NotMeasured; n];
    let mut reasons: Vec<Vec<Reason>> = vec![Vec::new(); n];
    let mut slot_limited = vec![false; n];
    let mut last: Option<usize> = None;
    let mut spikes = Vec::new();
    let mut saturation = None;
    let mut stopped_unmeasured = false;

    let mut i = 0;
    while i < n {
        if !steps[i].measured {
            stopped_unmeasured = true;
            break;
        }
        let prev = last.map(|l| &steps[l]);
        let (ok, r) = step_ok(&steps[i], prev, cap);
        if ok {
            states[i] = StepState::Ok;
            last = Some(i);
            i += 1;
            continue;
        }
        slot_limited[i] = is_slot_limited(&r);
        reasons[i] = r;
        if last.is_some()
            && i + 1 < n
            && steps[i + 1].measured
            && step_ok(&steps[i + 1], prev, cap).0
        {
            states[i] = StepState::Spike;
            spikes.push(i);
            i += 1;
            continue;
        }
        saturation = Some(i);
        break;
    }

    let mut headline = match (saturation, last) {
        (None, None) => HeadlineKind::NoData,
        (None, Some(_)) if stopped_unmeasured => HeadlineKind::OkThenUnmeasured,
        (None, Some(_)) => HeadlineKind::AllOk,
        (Some(_), _) => HeadlineKind::Saturated,
    };

    let mut later_ok_after_first_fail = false;
    if let Some(k) = saturation {
        let ref_ok = last.map(|l| &steps[l]);
        // 확정 계단 뒤로 판정에 쓰이지 않은 계단: 측정됐으면 after(사유는 고정 ref로 표시), 아니면 not_measured.
        let mut rest = k + 1;
        if k + 1 < n && !steps[k + 1].measured {
            states[k] = StepState::Unconfirmed;
            headline = HeadlineKind::Unconfirmed;
            rest = n;
        } else {
            states[k] = StepState::Saturated;
            if k + 1 < n {
                let (ok, r) = step_ok(&steps[k + 1], ref_ok, cap);
                if !ok {
                    states[k + 1] = StepState::Saturated;
                    slot_limited[k + 1] = is_slot_limited(&r);
                    reasons[k + 1] = r;
                    rest = k + 2;
                }
            }
        }
        for j in rest..n {
            if steps[j].measured {
                states[j] = StepState::After;
                reasons[j] = step_ok(&steps[j], ref_ok, cap).1;
            }
        }
        later_ok_after_first_fail = last.is_none()
            && k == 0
            && steps[1..]
                .iter()
                .any(|st| st.measured && step_ok(st, None, cap).0);
    }

    let mut knee = None;
    let mut prev_ok: Option<u64> = None;
    for (idx, st) in states.iter().enumerate() {
        if *st != StepState::Ok {
            continue;
        }
        let p = steps[idx].p99_us;
        if let Some(pp) = prev_ok
            && p >= KNEE_MIN_US
            && p.saturating_mul(2) >= pp.saturating_mul(3)
        {
            knee = Some(idx);
            break;
        }
        prev_ok = Some(p);
    }

    Judgement {
        states,
        reasons,
        slot_limited,
        last_ok: last,
        spikes,
        saturation,
        knee,
        headline,
        later_ok_after_first_fail,
    }
}

// ── 리포트 계단 집계 (spec §5.1–§5.7) ─────────────────────────────────────

/// 계단 run만 읽는 입력. 비계단 run은 `Default`(빈 값)로 넘긴다.
#[derive(Debug, Default)]
pub struct StairInputs {
    pub open_loop: Vec<OpenLoopSecondRow>,
    pub starts: Vec<WorkerStartRow>,
    /// 자동 정지 기록(status `completed` run만 — 호출자가 거른다).
    pub auto_stop: Option<AutoStopRecord>,
    /// 초별 새 연결 수. `None` = 합계를 낼 수 없는 run.
    pub connections: Option<Vec<ConnectionSecondRow>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StairReport {
    pub config: StairConfig,
    pub steps: Vec<StairStep>,
    pub headline: StairHeadline,
    pub knee_target: Option<u32>,
    pub spike_targets: Vec<u32>,
    pub max_in_flight: Option<u32>,
    pub dropped_total: Option<u64>,
    pub dropped_explained: bool,
    pub slot_limited_targets: Vec<u32>,
    pub notes: StairNotes,
    pub seconds: Vec<StairSecond>,
    pub bands: Vec<StairBand>,
    pub target_line: Vec<TargetPoint>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_stop: Option<AutoStopRecord>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StairStep {
    pub index: u32,
    pub target: u32,
    /// 완료 반복/초(전 워커 합). 초 단위 계수가 없으면(예전 부하기) null.
    pub achieved: Option<f64>,
    pub launched_rate: Option<f64>,
    /// 요청/초(전 step 합).
    pub throughput_rps: f64,
    pub p50_us: u64,
    pub p95_us: u64,
    pub p99_us: u64,
    pub error_rate: f64,
    pub dropped: Option<u64>,
    /// 워커별 측정 구간에서 새로 맺은 연결 수의 합. run 합계를 낼 수 없거나 숫자를 가리는
    /// 계단은 키를 내지 않는다.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connections_opened: Option<u64>,
    /// 워커별 측정 초의 최솟값.
    pub measured_seconds: u32,
    /// 가장 이른 t0 워커 기준 실제 포함한 첫 초 시작·마지막 초 끝(wall-clock ms).
    pub measure_start_ms: i64,
    pub measure_end_ms: i64,
    pub state: StepState,
    pub reasons: Vec<Reason>,
    pub knee: bool,
    pub slot_limited: bool,
    pub head_p99_ratio: Option<f64>,
    pub discard_warning: bool,
    /// `partial` 행만: 가장 이른 t0 기준 계단 시작 → 정지 시각까지 초와 그때의 구간.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub partial: Option<PartialRun>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartialRun {
    pub seconds: u32,
    pub phase: BandKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StairHeadline {
    pub kind: HeadlineKind,
    pub saturated_target: Option<u32>,
    pub last_ok_target: Option<u32>,
    /// 「N iter/s까지 정상」의 N (`all_ok`·`ok_then_unmeasured`만).
    pub through_target: Option<u32>,
    pub first_fail_hint: bool,
    /// 즉시 정지로 좁힌 한계 구간. 해당 없는 run은 키를 내지 않는다.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<StairLimit>,
}

/// 한계가 있는 구간 `above`~`below` iter/s. `above`·`slot_target`은 없으면 `null`로 낸다.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StairLimit {
    /// 마지막 정상 계단의 목표.
    pub above: Option<u32>,
    pub below: u32,
    /// 정지를 정한 계단의 목표와 그때의 구간.
    pub stop_target: u32,
    pub stop_phase: BandKind,
    /// 두 계단에서 따로 무너져 포화로 확정했나.
    pub confirmed: bool,
    /// 실패 계단이 있고, 정지한 계단이 그 바로 다음인가. 거짓이면 사이에 재지 못한 계단이 있거나 실패 계단을
    /// 근거로 쓰지 않은 갈래다.
    pub next: bool,
    /// 슬롯 부족 의심으로 실패해 근거로 쓰지 않은 계단의 목표.
    pub slot_target: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct StairNotes {
    pub t0_estimated: bool,
    pub open_loop_unknown: bool,
}

/// 1초 띠 데이터. `offset_s` = 워커별 t0 초로 맞춘 오프셋(전 워커 합산).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StairSecond {
    pub offset_s: i64,
    pub launched: Option<u64>,
    pub completed: Option<u64>,
    pub dropped: Option<u64>,
    pub count: u64,
    pub p99_us: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BandKind {
    Ramp,
    Discard,
    Measure,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StairBand {
    pub index: u32,
    pub kind: BandKind,
    pub start_s: u64,
    pub end_s: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TargetPoint {
    pub offset_s: u64,
    pub target: u32,
}

/// ⚠ 계산: 측정 초 20초 이상, 앞부분 = 측정 구간 첫 10초.
const HEAD_MIN_MEASURED: u32 = 20;
const HEAD_SECONDS: i64 = 10;
const HEAD_RATIO_WARN: u64 = 2;
const HEAD_MIN_US: u64 = 1000;

struct WorkerView<'a> {
    id: &'a str,
    t0_ms: i64,
    metrics: Vec<&'a WindowWithHdr>,
    open_loop: Vec<&'a OpenLoopSecondRow>,
}

/// 스케줄러가 그 초에 도착을 만들었나(시작했거나 슬롯이 없어 버렸나).
fn schedules(r: &OpenLoopSecondRow) -> bool {
    r.launched > 0 || r.dropped > 0
}

fn nonneg(v: i64) -> u64 {
    v.max(0) as u64
}

/// 저장된 계수(음수는 0)를 포화 덧셈으로 더한다.
fn add(acc: &mut u64, v: i64) {
    *acc = acc.saturating_add(nonneg(v));
}

fn clamp_u32(v: i64) -> u32 {
    u32::try_from(v.max(0)).unwrap_or(u32::MAX)
}

/// 워커 t0에서 계단 i의 측정 초 `[lo, hi)`: `[ts·1000, ts·1000+1000)`이 측정 구간에
/// 완전히 들어가고 `ts ≤ last`인 정수 초.
/// 시각은 부하기가 보낸 값이라 포화 산술로 계산한다(터무니없는 값에도 패닉 없음).
fn measure_window(cfg: &StairConfig, t0_ms: i64, bound: Bound, i: usize) -> (i64, i64) {
    let step_ms = i64::from(cfg.ramp_seconds + cfg.hold_seconds) * 1000;
    let start = t0_ms.saturating_add((i as i64).saturating_mul(step_ms));
    let ms = start.saturating_add(i64::from(cfg.ramp_seconds + cfg.discard_seconds) * 1000);
    let me = start.saturating_add(step_ms);
    let lo = ms.div_euclid(1000) + i64::from(ms.rem_euclid(1000) != 0);
    let hi = match bound {
        Bound::Upto(l) => me.div_euclid(1000).min(l.saturating_add(1)),
        Bound::Open => me.div_euclid(1000),
    };
    (lo, hi.max(lo))
}

/// 계단 측정 구간의 끝을 어디서 자르나.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bound {
    /// 리포트: 스케줄러가 도착을 만든 마지막 초(`last`)까지만.
    Upto(i64),
    /// 감시: 측정 구간 끝까지(판정엔 완결 계단만 쓰므로 자를 필요 없음).
    Open,
}

/// 표(리포트)에 찍는 계단별 보조 숫자.
#[derive(Clone, Debug, PartialEq)]
pub struct StepDetail {
    pub throughput: f64,
    pub launched_rate: f64,
    pub p50_us: u64,
    pub p95_us: u64,
    pub head_p99_us: u64,
    pub rest_p99_us: u64,
    pub measured_seconds: u32,
}

/// 워커 하나의 정수 계수. f64 나눗셈·합은 `StairAccumulator`가 worker_id 순서로만 한다.
struct WorkerAcc {
    /// 계단 i의 측정 초 `[lo, hi)` (ts_second).
    windows: Vec<(i64, i64)>,
    completed: Vec<u64>,
    launched: Vec<u64>,
    count: Vec<u64>,
}

impl WorkerAcc {
    /// 계단 배정은 여기 한 곳뿐.
    fn step_of(&self, ts: i64) -> Option<usize> {
        self.windows
            .iter()
            .position(|&(lo, hi)| (lo..hi).contains(&ts))
    }
}

/// 워커 합산 계수(정수·HDR는 합산 순서와 무관).
#[derive(Default)]
struct StepAgg {
    dropped: u64,
    count: u64,
    errors: u64,
    hist: Option<Histogram<u64>>,
    head: Option<Histogram<u64>>,
    rest: Option<Histogram<u64>>,
}

/// 계단 집계 — 리포트(DB 행)와 감시(받은 배치)가 같이 쓴다.
pub struct StairAccumulator {
    cfg: StairConfig,
    /// true면 앞부분/나머지 HDR(⚠ 계산)도 모은다 — 리포트용.
    detail: bool,
    /// worker_id 정렬 — f64 합 순서의 단일 기준.
    workers: BTreeMap<String, WorkerAcc>,
    steps: Vec<StepAgg>,
    /// 감시가 판정을 끝내고 계수를 해제한 계단의 숫자.
    released: Vec<Option<StepNumbers>>,
}

impl StairAccumulator {
    pub fn new(cfg: &StairConfig, detail: bool) -> Self {
        let n = cfg.targets.len();
        Self {
            cfg: cfg.clone(),
            detail,
            workers: BTreeMap::new(),
            steps: (0..n).map(|_| StepAgg::default()).collect(),
            released: vec![None; n],
        }
    }

    /// 워커를 등록한다(워커당 한 번, 행을 밀어 넣기 전).
    pub fn set_worker(&mut self, w: &str, t0_ms: i64, bound: Bound) {
        let n = self.cfg.targets.len();
        let windows = (0..n)
            .map(|i| measure_window(&self.cfg, t0_ms, bound, i))
            .collect();
        // 첫 등록 유지 — 다시 불러도 쌓은 계수를 지우지 않는다.
        self.workers
            .entry(w.to_string())
            .or_insert_with(|| WorkerAcc {
                windows,
                completed: vec![0; n],
                launched: vec![0; n],
                count: vec![0; n],
            });
    }

    /// `push_metric`이 이 행을 쌓는가 — 등록된 워커 ∧ 측정 초 ∧ 해제 안 된 계단.
    pub fn accepts(&self, w: &str, ts: i64) -> bool {
        self.workers
            .get(w)
            .and_then(|wa| wa.step_of(ts))
            .is_some_and(|i| self.released[i].is_none())
    }

    /// 등록 안 된 워커·해제된 계단의 행은 무시한다.
    pub fn push_open_loop(
        &mut self,
        w: &str,
        ts: i64,
        launched: i64,
        completed: i64,
        dropped: i64,
    ) {
        let Some(wa) = self.workers.get_mut(w) else {
            return;
        };
        let Some(i) = wa.step_of(ts) else {
            return;
        };
        if self.released[i].is_some() {
            return;
        }
        add(&mut wa.completed[i], completed);
        add(&mut wa.launched[i], launched);
        add(&mut self.steps[i].dropped, dropped);
    }

    pub fn push_metric(
        &mut self,
        w: &str,
        ts: i64,
        count: i64,
        errors: i64,
        h: Option<&Histogram<u64>>,
    ) {
        let Some(wa) = self.workers.get_mut(w) else {
            return;
        };
        let Some(i) = wa.step_of(ts) else {
            return;
        };
        if self.released[i].is_some() {
            return;
        }
        add(&mut wa.count[i], count);
        let acc = &mut self.steps[i];
        add(&mut acc.count, count);
        add(&mut acc.errors, errors);
        if let Some(h) = h {
            merge_opt(&mut acc.hist, h);
            if self.detail {
                let part = if ts < wa.windows[i].0.saturating_add(HEAD_SECONDS) {
                    &mut acc.head
                } else {
                    &mut acc.rest
                };
                merge_opt(part, h);
            }
        }
    }

    /// 워커 `w`의 계단 `i` 측정 초 `[lo, hi)`.
    pub fn window(&self, w: &str, i: usize) -> Option<(i64, i64)> {
        self.workers.get(w)?.windows.get(i).copied()
    }

    fn min_secs(&self, i: usize) -> Option<i64> {
        self.workers
            .values()
            .map(|w| w.windows[i].1.saturating_sub(w.windows[i].0))
            .min()
    }

    /// (달성, 시작율, 처리율) — 워커별 계수 ÷ 측정 초를 worker_id 순서로 더한다.
    fn rates(&self, i: usize) -> (f64, f64, f64) {
        let (mut achieved, mut launched, mut throughput) = (0.0, 0.0, 0.0);
        for w in self.workers.values() {
            let (lo, hi) = w.windows[i];
            let secs_w = hi.saturating_sub(lo);
            if secs_w > 0 {
                let d = secs_w as f64;
                achieved += w.completed[i] as f64 / d;
                launched += w.launched[i] as f64 / d;
                throughput += w.count[i] as f64 / d;
            }
        }
        (achieved, launched, throughput)
    }

    fn step_numbers(&self, i: usize, complete: bool, unknown: bool) -> StepNumbers {
        let acc = &self.steps[i];
        let measure_len = self
            .cfg
            .hold_seconds
            .saturating_sub(self.cfg.discard_seconds);
        let measured_seconds = clamp_u32(self.min_secs(i).unwrap_or(0));
        // 예전 부하기라 달성을 모르고 측정 구간 요청도 0이면 판정할 근거가 없다.
        let measured = complete
            && measured_seconds.saturating_mul(2) >= measure_len
            && !(unknown && acc.count == 0);
        StepNumbers {
            target: self.cfg.targets[i],
            achieved: (!unknown).then_some(self.rates(i).0),
            dropped: (!unknown).then_some(acc.dropped),
            error_rate: if acc.count == 0 {
                0.0
            } else {
                acc.errors as f64 / acc.count as f64
            },
            p99_us: q(&acc.hist, 0.99),
            measured,
        }
    }

    /// 계단별 판정 입력. `complete[i]` = 계단 i의 데이터가 다 왔나(리포트는 전부 true).
    pub fn numbers(&self, complete: &[bool], open_loop_unknown: bool) -> Vec<StepNumbers> {
        (0..self.cfg.targets.len())
            .map(|i| match &self.released[i] {
                Some(n) => n.clone(),
                None => self.step_numbers(
                    i,
                    complete.get(i).copied().unwrap_or(false),
                    open_loop_unknown,
                ),
            })
            .collect()
    }

    pub fn details(&self) -> Vec<StepDetail> {
        (0..self.cfg.targets.len())
            .map(|i| {
                let acc = &self.steps[i];
                let (_, launched_rate, throughput) = self.rates(i);
                StepDetail {
                    throughput,
                    launched_rate,
                    p50_us: q(&acc.hist, 0.50),
                    p95_us: q(&acc.hist, 0.95),
                    head_p99_us: q(&acc.head, 0.99),
                    rest_p99_us: q(&acc.rest, 0.99),
                    measured_seconds: clamp_u32(self.min_secs(i).unwrap_or(0)),
                }
            })
            .collect()
    }

    /// 감시: 판정 끝난 계단 `i`의 숫자(완결)를 캐시하고 그 계단 HDR·계수를 해제한다.
    /// 이후 `numbers()`는 `i`에 캐시값을 돌려준다(`judge`가 앞 계단 p99를 읽는다).
    pub fn release_step(&mut self, i: usize, open_loop_unknown: bool) {
        if i >= self.steps.len() || self.released[i].is_some() {
            return;
        }
        let n = self.step_numbers(i, true, open_loop_unknown);
        self.released[i] = Some(n);
        self.steps[i] = StepAgg::default();
        for w in self.workers.values_mut() {
            w.completed[i] = 0;
            w.launched[i] = 0;
            w.count[i] = 0;
        }
    }

    /// 계단 `i`의 HDR이 아직 살아 있나(해제 확인용).
    #[cfg(test)]
    pub(crate) fn step_hist_held(&self, i: usize) -> bool {
        self.steps[i].hist.is_some()
    }
}

#[derive(Default)]
struct SecAcc {
    launched: u64,
    completed: u64,
    dropped: u64,
    count: u64,
    p99_us: u64,
}

fn merge_opt(acc: &mut Option<Histogram<u64>>, h: &Histogram<u64>) {
    merge_into(acc.get_or_insert_with(crate::report::fresh_hist), h);
}

fn q(h: &Option<Histogram<u64>>, quantile: f64) -> u64 {
    h.as_ref().map_or(0, |h| h.value_at_quantile(quantile))
}

/// 전체 계단 길이(ms).
pub(crate) fn total_ms(cfg: &StairConfig) -> i64 {
    (i64::from(cfg.ramp_seconds + cfg.hold_seconds) * 1000).saturating_mul(cfg.targets.len() as i64)
}

/// 즉시 정지가 세는 초인가: 가장 이른 시작 시각 ~ 가장 늦은 시작 시각 + 전체 계단 길이.
pub(crate) fn in_monitored_range(ts: i64, earliest_t0: i64, latest_t0: i64, total_ms: i64) -> bool {
    let start = ts.saturating_mul(1000);
    start.saturating_add(1000) > earliest_t0 && start < latest_t0.saturating_add(total_ms)
}

/// 저장된 초별 행을 감시와 같은 계수기로 다시 세어, 즉시 정지를 정한 연속이 시작된 계단(가장 늦게
/// 시작한 부하기 기준)을 구한다. 다시 센 결과가 기록과 하나라도 다르면 None.
/// `rows`는 계단 집계에서 빠지는 일 없는 부하기의 행까지 모두 받는다 — 감시가 그렇게 센다.
pub(crate) fn recount_first_bad_step(
    cfg: &StairConfig,
    stop: &StopInfo,
    rows: &[WindowWithHdr],
    starts: &[WorkerStartRow],
) -> Option<u32> {
    let limits = cfg.auto_stop.as_ref()?.emergency.as_ref()?;
    let recorded = stop.emergency.as_ref()?;
    let earliest = starts.iter().map(|s| s.started_at_ms).min()?;
    let latest = starts.iter().map(|s| s.started_at_ms).max()?;
    let started: BTreeSet<&str> = starts.iter().map(|s| s.worker_id.as_str()).collect();
    if rows.iter().any(|r| !started.contains(r.worker_id.as_str())) {
        return None;
    }

    let total = total_ms(cfg);
    let mut order: Vec<&WindowWithHdr> = rows
        .iter()
        .filter(|r| in_monitored_range(r.ts_second, earliest, latest, total))
        .collect();
    order.sort_by_key(|r| r.ts_second);
    let mut tracker = EmergencyTracker::new(limits);
    // 한 초씩 — 초의 분포는 다음 초로 넘어가기 전에 버린다.
    let hit = order
        .chunk_by(|a, b| a.ts_second == b.ts_second)
        .find_map(|sec| {
            let (mut count, mut errors, mut hist) = (0u64, 0u64, None);
            for r in sec {
                add(&mut count, r.count);
                add(&mut errors, r.error_count);
                if let Some(h) =
                    window_hist_per_window(&r.hdr_histogram, r.failed_hdr_histogram.as_deref())
                {
                    merge_opt(&mut hist, &h);
                }
            }
            tracker.observe(sec[0].ts_second, count, errors, q(&hist, 0.99))
        })?;

    // 최대 오류율은 같은 정수의 나눗셈이고 JSON을 오가도 비트가 같아(`float_roundtrip`) 그대로 견준다.
    let same = band_at(cfg, earliest, hit.last_bad_ts).0 == stop.decided_step
        && EmergencyStats::from(&hit) == *recorded;
    same.then(|| band_at(cfg, latest, hit.first_bad_ts).0)
}

/// 즉시 정지를 판정에 반영하고 한계 구간을 낸다. 해당 없으면 None이고 `j`는 그대로다.
///
/// - 실패를 확인하지 못한 계단 `k`의 바로 다음 계단에서 정지: 기준을 넘은 초의 연속이 `k` 뒤에서 시작했으면
///   두 번 따로 무너진 것이라 `k` 행과 머리글을 포화로 확정한다. `k`에서 이어졌거나 모르면 의심으로 둔다.
/// - `k`와 정지한 계단 사이에 재지 못한 계단이 있으면 그 계단의 결과를 모르므로 의심으로 둔다.
/// - `k`가 슬롯 부족 의심이거나 실패 계단이 없으면 정지한 계단까지를 구간으로 하고 의심으로 둔다.
///
/// `j.saturation`은 바꾸지 않는다. `recount`는 연속이 시작된 계단이 기록에 없을 때만 부른다.
pub(crate) fn apply_emergency_stop(
    j: &mut Judgement,
    targets: &[u32],
    stop: &StopInfo,
    recount: impl FnOnce() -> Option<u32>,
) -> Option<StairLimit> {
    if stop.kind != StopKind::Emergency {
        return None;
    }
    let stop_phase = stop.phase?;
    let d = stop.decided_step as usize;
    let stop_target = *targets.get(d)?;
    let suspect = StairLimit {
        above: j.last_ok.map(|l| targets[l]),
        below: stop_target,
        stop_target,
        stop_phase,
        confirmed: false,
        next: false,
        slot_target: None,
    };
    match j.headline {
        HeadlineKind::Unconfirmed => {
            let k = j.saturation.filter(|&k| d > k)?;
            if j.slot_limited[k] {
                return Some(StairLimit {
                    slot_target: Some(targets[k]),
                    ..suspect
                });
            }
            let next = d == k + 1;
            let confirmed = next
                && stop
                    .first_bad_step
                    .or_else(recount)
                    .is_some_and(|b| b as usize > k);
            if confirmed {
                j.states[k] = StepState::Saturated;
                j.headline = HeadlineKind::Saturated;
            }
            Some(StairLimit {
                below: targets[k],
                confirmed,
                next,
                ..suspect
            })
        }
        HeadlineKind::OkThenUnmeasured | HeadlineKind::NoData => {
            if j.last_ok.is_some_and(|l| d <= l) {
                return None;
            }
            j.headline = HeadlineKind::Unconfirmed;
            Some(suspect)
        }
        HeadlineKind::Saturated | HeadlineKind::AllOk => None,
    }
}

/// 머리말 숫자. 「첫 계단만 튀었을 수 있음」 힌트는 포화 머리말(정상 계단 없음)에만 둔다(§5.3).
fn stair_headline(j: &Judgement, targets: &[u32], limit: Option<StairLimit>) -> StairHeadline {
    let t = |i: usize| targets[i];
    if let Some(limit) = limit {
        return StairHeadline {
            kind: j.headline,
            saturated_target: Some(limit.below),
            last_ok_target: j.last_ok.map(t),
            through_target: None,
            first_fail_hint: false,
            limit: Some(limit),
        };
    }
    StairHeadline {
        limit: None,
        kind: j.headline,
        saturated_target: j.saturation.map(t),
        last_ok_target: j.last_ok.map(t),
        through_target: match j.headline {
            HeadlineKind::AllOk | HeadlineKind::OkThenUnmeasured => j.last_ok.map(t),
            _ => None,
        },
        first_fail_hint: j.later_ok_after_first_fail && j.headline == HeadlineKind::Saturated,
    }
}

/// 계단 run 리포트(spec §5). `profile.stair`가 없으면 None.
pub fn build_stair_report(
    profile: &Profile,
    run_dropped: u64,
    rows: &[WindowWithHdr],
    inp: &StairInputs,
) -> Option<StairReport> {
    let cfg = profile.stair.as_ref()?;
    let n = cfg.targets.len();
    let step_s = i64::from(cfg.ramp_seconds + cfg.hold_seconds);

    // 워커별로 모은다.
    type Rows<'a> = (Vec<&'a WindowWithHdr>, Vec<&'a OpenLoopSecondRow>);
    let mut by: BTreeMap<&str, Rows> = BTreeMap::new();
    for r in rows {
        by.entry(r.worker_id.as_str()).or_default().0.push(r);
    }
    for r in &inp.open_loop {
        by.entry(r.worker_id.as_str()).or_default().1.push(r);
    }
    let starts: BTreeMap<&str, i64> = inp
        .starts
        .iter()
        .map(|s| (s.worker_id.as_str(), s.started_at_ms))
        .collect();

    let mut notes = StairNotes::default();
    let mut acc = StairAccumulator::new(cfg, true);
    let mut workers: Vec<WorkerView> = Vec::new();
    for (w, (metrics, open_loop)) in by {
        // 일 없는 워커(도착을 한 번도 안 만든 워커)는 계단 집계에서 뺀다.
        let active = if open_loop.is_empty() {
            !metrics.is_empty()
        } else {
            open_loop.iter().any(|r| schedules(r))
        };
        if !active {
            continue;
        }
        if open_loop.is_empty() {
            notes.open_loop_unknown = true;
        }
        let t0_ms = match starts.get(w) {
            Some(&ms) => ms,
            None => {
                notes.t0_estimated = true;
                let min_ts = metrics
                    .iter()
                    .map(|r| r.ts_second)
                    .min()
                    .or_else(|| open_loop.iter().map(|r| r.ts_second).min())
                    .unwrap_or(0);
                min_ts.saturating_mul(1000)
            }
        };
        // run 끝 = 스케줄러가 도착을 만든 마지막 초(completed-only 꼬리 제외).
        let last = if open_loop.is_empty() {
            metrics.iter().map(|r| r.ts_second).max()
        } else {
            open_loop
                .iter()
                .filter(|r| schedules(r))
                .map(|r| r.ts_second)
                .max()
        };
        // last가 없는 워커는 위 `active` 검사로 이미 빠졌다.
        acc.set_worker(w, t0_ms, Bound::Upto(last.unwrap_or(i64::MIN)));
        workers.push(WorkerView {
            id: w,
            t0_ms,
            metrics,
            open_loop,
        });
    }
    let unknown = notes.open_loop_unknown;

    let mut secs: BTreeMap<i64, SecAcc> = BTreeMap::new();
    for w in &workers {
        let t0_s = w.t0_ms.div_euclid(1000);
        for r in &w.open_loop {
            let s = secs.entry(r.ts_second.saturating_sub(t0_s)).or_default();
            add(&mut s.launched, r.launched);
            add(&mut s.completed, r.completed);
            add(&mut s.dropped, r.dropped);
            acc.push_open_loop(w.id, r.ts_second, r.launched, r.completed, r.dropped);
        }
    }
    // 메트릭 행: (offset, worker) 순으로 안정 정렬해 한 offset씩 마무리 — 초별 분포를 끝까지 들지 않고
    // p99만 남긴다. 정렬 대상은 활동 워커의 메트릭뿐(입력 rows 전체 아님).
    let mut order: Vec<(i64, &str, &WindowWithHdr)> = Vec::new();
    for w in &workers {
        let t0_s = w.t0_ms.div_euclid(1000);
        for r in &w.metrics {
            order.push((r.ts_second.saturating_sub(t0_s), w.id, *r));
        }
    }
    order.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));
    let mut cur: Option<(i64, Option<Histogram<u64>>)> = None;
    for (offset, wid, r) in order {
        if let Some((o, hist)) = cur.take_if(|c| c.0 != offset) {
            secs.entry(o).or_default().p99_us = q(&hist, 0.99);
        }
        let h = window_hist_per_window(&r.hdr_histogram, r.failed_hdr_histogram.as_deref());
        add(&mut secs.entry(offset).or_default().count, r.count);
        let c = cur.get_or_insert((offset, None));
        if let Some(h) = &h {
            merge_opt(&mut c.1, h);
        }
        acc.push_metric(wid, r.ts_second, r.count, r.error_count, h.as_ref());
    }
    if let Some((o, hist)) = cur.take() {
        secs.entry(o).or_default().p99_us = q(&hist, 0.99);
    }

    let mut numbers = acc.numbers(&vec![true; n], unknown);
    let details = acc.details();
    // 자동 정지 run: 감시가 결정 순간 판정에 쓴 경계(`judged_through`) 뒤 계단은 판정 밖(§5.1).
    let stop = inp.auto_stop.as_ref().and_then(|r| r.stop.as_ref());
    if let Some(s) = stop {
        for (i, st) in numbers.iter_mut().enumerate() {
            if i as i64 > s.judged_through {
                st.measured = false;
            }
        }
    }
    let mut j = judge(&numbers, cfg);
    let limit = stop.and_then(|s| {
        apply_emergency_stop(&mut j, &cfg.targets, s, || {
            recount_first_bad_step(cfg, s, rows, &inp.starts)
        })
    });

    // 계단별 새 연결 수: 줄마다 보낸 부하기 자신의 측정 창으로 배정한다. 판정은 이 값을 읽지 않는다.
    let connections_opened: Option<Vec<u64>> = inp.connections.as_ref().map(|lines| {
        let mut sums = vec![0u64; n];
        for line in lines {
            for (i, sum) in sums.iter_mut().enumerate() {
                if acc
                    .window(&line.worker_id, i)
                    .is_some_and(|(lo, hi)| (lo..hi).contains(&line.ts_second))
                {
                    add(sum, line.opened);
                }
            }
        }
        sums
    });

    // 측정 시각 = 가장 이른 t0 워커의 실제 포함 초.
    let earliest = workers.iter().min_by_key(|w| w.t0_ms);
    // 행 상태: 판정 상태 위에 자동 정지 표시 상태를 얹는다(§5.2). 계단 시작 시각은 감시의 구간
    // 귀속과 같이 시작 시각을 보낸 워커 중 가장 이른 t0 기준.
    let stop_t0 = inp
        .starts
        .iter()
        .map(|s| s.started_at_ms)
        .min()
        .or(earliest.map(|w| w.t0_ms));
    let shown_states: Vec<(StepState, Option<PartialRun>)> = (0..n)
        .map(|i| match stop {
            Some(s) if i as i64 > s.judged_through => stop_row_state(cfg, s, stop_t0, i),
            _ => (j.states[i], None),
        })
        .collect();
    let steps: Vec<StairStep> = (0..n)
        .map(|i| {
            let d = &details[i];
            let measured_seconds = d.measured_seconds;
            // 측정 안 됨으로 보이는 계단(화면·인쇄는 숫자 「—」)은 달성·시작·dropped도 비운다 —
            // 내보내기가 부분 구간 숫자나 0을 측정값처럼 적지 않게.
            let (state, partial) = shown_states[i];
            let shown = state.shows_numbers();
            let (lo, hi) = earliest.and_then(|w| acc.window(w.id, i)).unwrap_or((0, 0));
            let head_p99 = d.head_p99_us;
            let rest_p99 = d.rest_p99_us;
            let head_p99_ratio = (shown && measured_seconds >= HEAD_MIN_MEASURED && rest_p99 > 0)
                .then(|| head_p99 as f64 / rest_p99 as f64);
            StairStep {
                index: i as u32,
                target: cfg.targets[i],
                achieved: numbers[i].achieved.filter(|_| shown),
                launched_rate: (!unknown && shown).then_some(d.launched_rate),
                throughput_rps: d.throughput,
                p50_us: d.p50_us,
                p95_us: d.p95_us,
                p99_us: numbers[i].p99_us,
                error_rate: numbers[i].error_rate,
                dropped: numbers[i].dropped.filter(|_| shown),
                connections_opened: connections_opened
                    .as_ref()
                    .map(|sums| sums[i])
                    .filter(|_| shown),
                measured_seconds,
                measure_start_ms: lo.saturating_mul(1000),
                measure_end_ms: hi.saturating_mul(1000),
                state,
                reasons: j.reasons[i].clone(),
                knee: j.knee == Some(i),
                slot_limited: j.slot_limited[i],
                head_p99_ratio,
                discard_warning: head_p99_ratio.is_some()
                    && head_p99 >= HEAD_MIN_US
                    && head_p99 >= HEAD_RATIO_WARN.saturating_mul(rest_p99),
                partial,
            }
        })
        .collect();

    // dropped가 생긴 모든 초가 "지연·오류로도 무너진 계단" 또는 포화 이후 계단 구간에 있을 때만 설명됨.
    // 초가 계단 경계에 걸치면 걸친 계단 모두가 설명돼야 한다. t0 이전 초는 설명 안 됨.
    let explains = |i: usize| match shown_states[i].0 {
        StepState::After => true,
        // 자동 정지로 판정 밖이 된 계단은 「포화 뒤」와 같다.
        StepState::EmergencyStopped | StepState::Partial | StepState::Skipped => true,
        StepState::Saturated | StepState::Unconfirmed | StepState::Spike => !j.slot_limited[i],
        // 포화 지점 뒤 측정 부족 계단(포화를 보고 run을 멈춘 경우)은 판정 밖이라 설명된다.
        StepState::NotMeasured => j.saturation.is_some_and(|k| i > k),
        StepState::Ok => false,
    };
    let step_ms = (step_s * 1000).max(1);
    let mut any_dropped = false;
    let mut all_explained = true;
    for w in &workers {
        for r in w.open_loop.iter().filter(|r| r.dropped > 0) {
            any_dropped = true;
            let a = r.ts_second.saturating_mul(1000).saturating_sub(w.t0_ms);
            if a < 0 {
                all_explained = false;
                continue;
            }
            let first = usize::try_from(a / step_ms)
                .unwrap_or(usize::MAX)
                .min(n.saturating_sub(1));
            let last = usize::try_from(a.saturating_add(999) / step_ms)
                .unwrap_or(usize::MAX)
                .min(n.saturating_sub(1));
            if !(first..=last).all(&explains) {
                all_explained = false;
            }
        }
    }
    let dropped_explained = !unknown && any_dropped && all_explained;

    let t = |i: usize| cfg.targets[i];
    let headline = stair_headline(&j, &cfg.targets, limit);

    let seconds = secs
        .into_iter()
        .map(|(offset_s, s)| StairSecond {
            offset_s,
            launched: (!unknown).then_some(s.launched),
            completed: (!unknown).then_some(s.completed),
            dropped: (!unknown).then_some(s.dropped),
            count: s.count,
            p99_us: s.p99_us,
        })
        .collect();

    let mut bands = Vec::new();
    for i in 0..n {
        let base = i as u64 * step_s as u64;
        let ramp_end = base + u64::from(cfg.ramp_seconds);
        let discard_end = ramp_end + u64::from(cfg.discard_seconds);
        let end = base + step_s as u64;
        for (kind, start_s, end_s) in [
            (BandKind::Ramp, base, ramp_end),
            (BandKind::Discard, ramp_end, discard_end),
            (BandKind::Measure, discard_end, end),
        ] {
            if end_s > start_s {
                bands.push(StairBand {
                    index: i as u32,
                    kind,
                    start_s,
                    end_s,
                });
            }
        }
    }

    let mut target_line = vec![TargetPoint {
        offset_s: 0,
        target: 0,
    }];
    let mut at = 0u64;
    for st in expand_stair(cfg) {
        at += u64::from(st.duration_seconds);
        target_line.push(TargetPoint {
            offset_s: at,
            target: st.target,
        });
    }

    Some(StairReport {
        config: cfg.clone(),
        knee_target: j.knee.map(t),
        spike_targets: j.spikes.iter().map(|&i| t(i)).collect(),
        max_in_flight: profile.max_in_flight,
        dropped_total: Some(run_dropped),
        dropped_explained,
        slot_limited_targets: (0..n).filter(|&i| j.slot_limited[i]).map(t).collect(),
        notes,
        headline,
        steps,
        seconds,
        bands,
        target_line,
        auto_stop: inp.auto_stop.clone(),
    })
}

/// 초 `ts`의 시작(`ts·1000`)이 `t0_ms` 기준 어느 계단·구간인가. t0 이전이면 계단 0 상승,
/// 끝을 넘으면 마지막 계단(측정).
pub(crate) fn band_at(cfg: &StairConfig, t0_ms: i64, ts: i64) -> (u32, BandKind) {
    let elapsed = ts.saturating_mul(1000).saturating_sub(t0_ms);
    if elapsed < 0 {
        return (0, BandKind::Ramp);
    }
    let n = cfg.targets.len().max(1) as i64;
    let step_ms = (i64::from(cfg.ramp_seconds + cfg.hold_seconds) * 1000).max(1);
    let i = (elapsed / step_ms).min(n - 1);
    let within = elapsed - i * step_ms;
    let ramp_ms = i64::from(cfg.ramp_seconds) * 1000;
    let discard_end_ms = ramp_ms + i64::from(cfg.discard_seconds) * 1000;
    let kind = if within < ramp_ms {
        BandKind::Ramp
    } else if within < discard_end_ms {
        BandKind::Discard
    } else {
        BandKind::Measure
    };
    (i as u32, kind)
}

/// `judged_through` 뒤 계단 `i`의 표시 상태. 계단 시작 = `t0 + i·계단 ms`.
pub(crate) fn stop_row_state(
    cfg: &StairConfig,
    s: &StopInfo,
    t0_ms: Option<i64>,
    i: usize,
) -> (StepState, Option<PartialRun>) {
    let decided = s.decided_step as usize;
    if s.kind == StopKind::Emergency && i == decided {
        return (StepState::EmergencyStopped, None);
    }
    if i <= decided {
        // 즉시 정지 순간 아직 완결 안 된 앞 계단.
        return (StepState::NotMeasured, None);
    }
    let Some(t0) = t0_ms else {
        return (StepState::Skipped, None);
    };
    let step_ms = i64::from(cfg.ramp_seconds + cfg.hold_seconds) * 1000;
    let start = t0.saturating_add((i as i64).saturating_mul(step_ms));
    let elapsed = s.stopped_at_ms.saturating_sub(start);
    if elapsed <= 0 {
        return (StepState::Skipped, None);
    }
    let ramp_ms = i64::from(cfg.ramp_seconds) * 1000;
    let discard_end_ms = ramp_ms + i64::from(cfg.discard_seconds) * 1000;
    let phase = if elapsed < ramp_ms {
        BandKind::Ramp
    } else if elapsed < discard_end_ms {
        BandKind::Discard
    } else {
        BandKind::Measure
    };
    let seconds =
        u32::try_from(elapsed.div_euclid(1000) + i64::from(elapsed.rem_euclid(1000) != 0))
            .unwrap_or(u32::MAX);
    (StepState::Partial, Some(PartialRun { seconds, phase }))
}

#[cfg(test)]
mod tests {
    #[test]
    fn auto_stop_config_rejects_unknown_keys() {
        let bad = r#"{"targets":[1],"hold_seconds":1,"ramp_seconds":1,"discard_seconds":1,
            "auto_stop":{"emergancy":{"error_rate_pct":5,"p99_ms":1,"consecutive_seconds":1,"min_requests":1}}}"#;
        assert!(serde_json::from_str::<StairConfig>(bad).is_err());
        let bad2 = r#"{"emergency":{"error_rate_pct":5,"p99_ms":1,"consecutive_seconds":1,"min_requests":1,"extra":1}}"#;
        assert!(serde_json::from_str::<AutoStopConfig>(bad2).is_err());
        assert!(serde_json::from_str::<AutoStopConfig>("{}").is_ok());
    }

    use super::*;

    fn cfg() -> StairConfig {
        StairConfig {
            targets: vec![100, 200],
            hold_seconds: 60,
            ramp_seconds: 5,
            discard_seconds: 10,
            p99_cap_ms: None,
            auto_stop: None,
        }
    }

    fn profile(stair: Option<StairConfig>) -> Profile {
        serde_json::from_value(serde_json::json!({
            "duration_seconds": 0,
            "max_in_flight": 50,
        }))
        .map(|mut p: Profile| {
            p.stair = stair;
            p
        })
        .unwrap()
    }

    fn st(target: u32, d: u32) -> Stage {
        Stage {
            target,
            duration_seconds: d,
        }
    }

    #[test]
    fn expand_two_targets() {
        assert_eq!(
            expand_stair(&cfg()),
            vec![st(100, 5), st(100, 60), st(200, 5), st(200, 60)]
        );
    }

    #[test]
    fn validate_accepts_valid() {
        assert!(validate_stair(&cfg()).is_ok());
    }

    #[test]
    fn validate_rejects_bad_configs() {
        let bad: Vec<(&str, StairConfig)> = vec![
            (
                "one target",
                StairConfig {
                    targets: vec![100],
                    ..cfg()
                },
            ),
            (
                "51 targets",
                StairConfig {
                    targets: (1..=51).collect(),
                    ..cfg()
                },
            ),
            (
                "decreasing",
                StairConfig {
                    targets: vec![200, 100],
                    ..cfg()
                },
            ),
            (
                "duplicate",
                StairConfig {
                    targets: vec![100, 100],
                    ..cfg()
                },
            ),
            (
                "zero target",
                StairConfig {
                    targets: vec![0, 100],
                    ..cfg()
                },
            ),
            (
                "huge target",
                StairConfig {
                    targets: vec![100, 1_000_001],
                    ..cfg()
                },
            ),
            (
                "hold 19",
                StairConfig {
                    hold_seconds: 19,
                    discard_seconds: 0,
                    ..cfg()
                },
            ),
            (
                "hold 3601",
                StairConfig {
                    hold_seconds: 3601,
                    ..cfg()
                },
            ),
            (
                "ramp 0",
                StairConfig {
                    ramp_seconds: 0,
                    ..cfg()
                },
            ),
            (
                "ramp 601",
                StairConfig {
                    ramp_seconds: 601,
                    ..cfg()
                },
            ),
            (
                "discard too big",
                StairConfig {
                    discard_seconds: 51,
                    ..cfg()
                },
            ),
            (
                "cap 0",
                StairConfig {
                    p99_cap_ms: Some(0),
                    ..cfg()
                },
            ),
            (
                "cap huge",
                StairConfig {
                    p99_cap_ms: Some(600_001),
                    ..cfg()
                },
            ),
        ];
        for (name, c) in bad {
            assert!(validate_stair(&c).is_err(), "{name} should be rejected");
        }
    }

    #[test]
    fn validate_target_range_error_names_the_value() {
        let e = validate_stair(&StairConfig {
            targets: vec![0, 100],
            ..cfg()
        })
        .unwrap_err();
        assert_eq!(e, "계단 목표 0은(는) 1 이상 1,000,000 이하여야 합니다");
        let e = validate_stair(&StairConfig {
            targets: vec![100, 1_000_001],
            ..cfg()
        })
        .unwrap_err();
        assert_eq!(
            e,
            "계단 목표 1000001은(는) 1 이상 1,000,000 이하여야 합니다"
        );
    }

    #[test]
    fn validate_accepts_boundaries() {
        let c = StairConfig {
            targets: vec![1, 1_000_000],
            hold_seconds: 20,
            ramp_seconds: 1,
            discard_seconds: 10,
            p99_cap_ms: Some(600_000),
            auto_stop: None,
        };
        assert!(validate_stair(&c).is_ok());
        let c50 = StairConfig {
            targets: (1..=50).collect(),
            discard_seconds: 0,
            ..cfg()
        };
        assert!(validate_stair(&c50).is_ok());
    }

    fn em() -> EmergencyStop {
        EmergencyStop {
            error_rate_pct: 5.0,
            p99_ms: 2000,
            consecutive_seconds: 3,
            min_requests: 20,
        }
    }

    fn with_em(e: EmergencyStop) -> StairConfig {
        StairConfig {
            auto_stop: Some(AutoStopConfig {
                saturation: None,
                emergency: Some(e),
            }),
            ..cfg()
        }
    }

    #[test]
    fn validate_rejects_bad_auto_stop() {
        for v in [0.0, -1.0, 100.01, f64::NAN, f64::INFINITY] {
            let c = with_em(EmergencyStop {
                error_rate_pct: v,
                ..em()
            });
            assert!(validate_stair(&c).is_err(), "error_rate_pct {v}");
        }
        for v in [0, 600_001] {
            let c = with_em(EmergencyStop { p99_ms: v, ..em() });
            assert!(validate_stair(&c).is_err(), "p99_ms {v}");
        }
        for v in [0, 61] {
            let c = with_em(EmergencyStop {
                consecutive_seconds: v,
                ..em()
            });
            assert!(validate_stair(&c).is_err(), "consecutive {v}");
        }
        for v in [0, 100_001] {
            let c = with_em(EmergencyStop {
                min_requests: v,
                ..em()
            });
            assert!(validate_stair(&c).is_err(), "min_requests {v}");
        }
    }

    #[test]
    fn validate_accepts_auto_stop_boundaries() {
        let lo = EmergencyStop {
            error_rate_pct: 0.01,
            p99_ms: 1,
            consecutive_seconds: 1,
            min_requests: 1,
        };
        let hi = EmergencyStop {
            error_rate_pct: 100.0,
            p99_ms: 600_000,
            consecutive_seconds: 60,
            min_requests: 100_000,
        };
        assert!(validate_stair(&with_em(lo)).is_ok());
        assert!(validate_stair(&with_em(hi)).is_ok());
    }

    #[test]
    fn auto_stop_absent_bytes_unchanged() {
        let s = r#"{"targets":[100,200],"hold_seconds":60,"ramp_seconds":5,"discard_seconds":10}"#;
        let c: StairConfig = serde_json::from_str(s).unwrap();
        assert!(c.auto_stop.is_none());
        let out = serde_json::to_string(&c).unwrap();
        assert_eq!(out, s);
        assert!(!out.contains("auto_stop"));
    }

    #[test]
    fn auto_stop_inner_keys_always_present() {
        let c = with_em(em());
        let v = serde_json::to_value(&c).unwrap();
        let inner = v["auto_stop"].as_object().unwrap();
        assert!(inner.contains_key("saturation"));
        assert!(inner["saturation"].is_null());
        assert!(inner["emergency"].is_object());
        let c2 = StairConfig {
            auto_stop: Some(AutoStopConfig {
                saturation: Some(SaturationStopMode::FirstFail),
                emergency: None,
            }),
            ..cfg()
        };
        let v2 = serde_json::to_value(&c2).unwrap();
        let inner2 = v2["auto_stop"].as_object().unwrap();
        assert_eq!(inner2["saturation"], "first_fail");
        assert!(inner2.contains_key("emergency"));
        assert!(inner2["emergency"].is_null());
    }

    #[test]
    fn auto_stop_input_keys_may_be_omitted() {
        let s = r#"{"targets":[100,200],"hold_seconds":60,"ramp_seconds":5,"discard_seconds":10,"auto_stop":{}}"#;
        let c: StairConfig = serde_json::from_str(s).unwrap();
        let a = c.auto_stop.unwrap();
        assert!(a.saturation.is_none() && a.emergency.is_none());
    }

    #[test]
    fn normalize_fills_stages() {
        let mut p = profile(Some(cfg()));
        normalize_stair(&mut p).unwrap();
        assert_eq!(p.stages.unwrap(), expand_stair(&cfg()));
    }

    #[test]
    fn normalize_accepts_identical_stages_roundtrip() {
        let mut p = profile(Some(cfg()));
        p.stages = Some(expand_stair(&cfg()));
        assert!(normalize_stair(&mut p).is_ok());
        assert_eq!(p.stages.unwrap(), expand_stair(&cfg()));
    }

    #[test]
    fn normalize_rejects_different_stages() {
        let mut p = profile(Some(cfg()));
        p.stages = Some(vec![st(100, 5)]);
        assert!(normalize_stair(&mut p).is_err());
    }

    #[test]
    fn normalize_rejects_target_rps_vu_stages_and_duration() {
        let mut p = profile(Some(cfg()));
        p.target_rps = Some(10);
        assert!(normalize_stair(&mut p).is_err());
        let mut p = profile(Some(cfg()));
        p.vu_stages = Some(vec![st(1, 1)]);
        assert!(normalize_stair(&mut p).is_err());
        let mut p = profile(Some(cfg()));
        p.duration_seconds = 30;
        assert!(normalize_stair(&mut p).is_err());
    }

    #[test]
    fn normalize_rejects_invalid_config() {
        let mut p = profile(Some(StairConfig {
            targets: vec![100],
            ..cfg()
        }));
        assert!(normalize_stair(&mut p).is_err());
    }

    #[test]
    fn normalize_noop_without_stair() {
        let mut p = profile(None);
        p.target_rps = Some(10);
        normalize_stair(&mut p).unwrap();
        assert!(p.stages.is_none());
        assert_eq!(p.target_rps, Some(10));
    }

    #[test]
    fn profile_without_stair_serializes_without_key() {
        let p = profile(None);
        let v = serde_json::to_value(&p).unwrap();
        assert!(v.get("stair").is_none());
        let p = profile(Some(cfg()));
        let v = serde_json::to_value(&p).unwrap();
        assert!(v.get("stair").is_some());
        assert!(v["stair"].get("p99_cap_ms").is_none());
    }
}

/// 표 테스트 — bench `rllb/saturation.py`의 `_walk`(redis-large-list-bench, 읽기 전용 참조)를
/// 같은 입력으로 손으로 따라가 `(마지막 정상 index, blips, 걷기가 멈춘 index)`를 주석에 적었다.
/// bench는 포화 index를 반환하지 않고 걷기를 `break`한 i가 곧 포화 지점이다(끝까지 걸으면 없음).
#[cfg(test)]
mod judge_tests {
    use super::*;

    fn s(target: u32, achieved: f64, p99_us: u64, err: f64, dropped: u64) -> StepNumbers {
        StepNumbers {
            target,
            achieved: Some(achieved),
            dropped: Some(dropped),
            error_rate: err,
            p99_us,
            measured: true,
        }
    }

    fn nm(target: u32) -> StepNumbers {
        StepNumbers {
            target,
            achieved: None,
            dropped: None,
            error_rate: 0.0,
            p99_us: 0,
            measured: false,
        }
    }

    /// 목표 100,200,…에 달성 = 목표, 오류·dropped 0, p99만 다른 계단들.
    fn p99s(us: &[u64]) -> Vec<StepNumbers> {
        us.iter()
            .enumerate()
            .map(|(i, &p)| {
                let t = 100 * (i as u32 + 1);
                s(t, f64::from(t), p, 0.0, 0)
            })
            .collect()
    }

    fn cfg(cap: Option<u32>) -> StairConfig {
        StairConfig {
            targets: vec![100, 200],
            hold_seconds: 60,
            ramp_seconds: 5,
            discard_seconds: 10,
            p99_cap_ms: cap,
            auto_stop: None,
        }
    }

    fn walk(j: &Judgement) -> (Option<usize>, Vec<usize>, Option<usize>) {
        (j.last_ok, j.spikes.clone(), j.saturation)
    }

    use StepState::*;

    #[test]
    fn all_ok() {
        let j = judge(&p99s(&[10000, 12000, 15000]), &cfg(None));
        // bench _walk: last=2, blips=[], 끝까지 걸음(포화 없음)
        assert_eq!(walk(&j), (Some(2), vec![], None));
        assert_eq!(j.headline, HeadlineKind::AllOk);
        assert_eq!(j.states, vec![Ok, Ok, Ok]);
    }

    #[test]
    fn one_spike() {
        let j = judge(&p99s(&[10000, 12000, 40000, 15000, 18000]), &cfg(None));
        // bench _walk: 2(40000 ≥ 3×12000) 실패, 3(15000 < 36000) 정상 → blip 2; last=4, blips=[2], 포화 없음
        assert_eq!(walk(&j), (Some(4), vec![2], None));
        assert_eq!(j.states[2], Spike);
        assert_eq!(j.headline, HeadlineKind::AllOk);
    }

    #[test]
    fn consecutive_fail() {
        let j = judge(&p99s(&[10000, 12000, 40000, 50000, 60000]), &cfg(None));
        // bench _walk: 2 실패, 3(50000 vs ref 12000) 실패 → break i=2; last=1, blips=[]
        assert_eq!(walk(&j), (Some(1), vec![], Some(2)));
        assert_eq!(j.states, vec![Ok, Ok, Saturated, Saturated, After]);
        assert_eq!(j.headline, HeadlineKind::Saturated);
    }

    #[test]
    fn spike_then_consecutive_fail() {
        let j = judge(
            &p99s(&[10000, 12000, 40000, 15000, 50000, 60000]),
            &cfg(None),
        );
        // bench _walk: blip 2, last=3(15000); 4(50000 ≥ 45000) 실패, 5(60000) 실패 → break i=4
        assert_eq!(walk(&j), (Some(3), vec![2], Some(4)));
        assert_eq!(j.states, vec![Ok, Ok, Spike, Ok, Saturated, Saturated]);
    }

    #[test]
    fn first_fail_then_ok_is_not_spike() {
        let steps = vec![s(100, 100.0, 10000, 0.0, 5), s(200, 200.0, 12000, 0.0, 0)];
        let j = judge(&steps, &cfg(None));
        // bench _walk: 0 실패(dropped), last=None이라 blip 아님 → break i=0; last=None, blips=[]
        assert_eq!(walk(&j), (None, vec![], Some(0)));
        assert_eq!(j.states, vec![Saturated, After]);
        assert!(j.later_ok_after_first_fail);
        assert_eq!(j.headline, HeadlineKind::Saturated);
    }

    #[test]
    fn later_ok_flag_false_when_later_also_fails() {
        let steps = vec![s(100, 100.0, 10000, 0.0, 5), s(200, 200.0, 12000, 0.0, 3)];
        let j = judge(&steps, &cfg(None));
        assert_eq!(walk(&j), (None, vec![], Some(0)));
        assert!(!j.later_ok_after_first_fail);
    }

    #[test]
    fn last_step_fails() {
        let j = judge(&p99s(&[10000, 12000, 40000]), &cfg(None));
        // bench _walk: 2 실패, 다음 계단 없음 → break i=2; last=1, blips=[]
        assert_eq!(walk(&j), (Some(1), vec![], Some(2)));
        assert_eq!(j.states[2], Saturated);
        assert_eq!(j.headline, HeadlineKind::Saturated);
    }

    #[test]
    fn sub_ms_ref_cap_5ms() {
        let j = judge(&p99s(&[500, 4999]), &cfg(None));
        // bench _walk: ref 500 < 1000 → 4999 < 5000 정상; last=1, blips=[], 포화 없음
        assert_eq!(walk(&j), (Some(1), vec![], None));
        let j = judge(&p99s(&[500, 5000]), &cfg(None));
        // bench _walk: 5000 < 5000 거짓 → 실패, 다음 없음 → break i=1; last=0
        assert_eq!(walk(&j), (Some(0), vec![], Some(1)));
        assert_eq!(
            j.reasons[1],
            vec![Reason {
                kind: ReasonKind::P99Relative,
                value: 10.0
            }]
        );
    }

    #[test]
    fn abs_cap_applies_to_first_step() {
        let j = judge(&p99s(&[25000, 25000]), &cfg(Some(20)));
        // bench _walk(p99_abs_us=20000): 0 실패(첫 계단에도 적용), last=None → break i=0
        assert_eq!(walk(&j), (None, vec![], Some(0)));
        assert_eq!(
            j.reasons[0],
            vec![Reason {
                kind: ReasonKind::P99Cap,
                value: 25.0
            }]
        );
    }

    #[test]
    fn abs_cap_replaces_multiple_rule() {
        let j = judge(&p99s(&[10000, 90000]), &cfg(Some(100)));
        // bench _walk(p99_abs_us=100000): 90000 < 100000 정상(배수 9× 무시); last=1, 포화 없음
        assert_eq!(walk(&j), (Some(1), vec![], None));
        assert_eq!(j.headline, HeadlineKind::AllOk);
    }

    #[test]
    fn abs_cap_boundary_is_strict() {
        let j = judge(&p99s(&[10000, 100_000]), &cfg(Some(100)));
        assert_eq!(walk(&j), (Some(0), vec![], Some(1)));
    }

    #[test]
    fn not_measured_stops_walk() {
        let mut steps = p99s(&[10000, 12000]);
        steps.push(nm(300));
        steps.push(nm(400));
        let j = judge(&steps, &cfg(None));
        // bench엔 미측정 계단 개념이 없다(valid=False면 ValueError) — 걷기를 2에서 멈춘 것 = bench에 0..=1만 넘긴 결과: last=1, 포화 없음
        assert_eq!(walk(&j), (Some(1), vec![], None));
        assert_eq!(j.headline, HeadlineKind::OkThenUnmeasured);
        assert_eq!(&j.states[2..], &[NotMeasured, NotMeasured]);
        assert!(j.reasons[2].is_empty());
    }

    #[test]
    fn unconfirmed_when_next_not_measured() {
        let mut steps = p99s(&[10000, 40000]);
        steps.push(nm(300));
        let j = judge(&steps, &cfg(None));
        // bench에 0..=1만 넘긴 결과: 1 실패, 다음 없음 → break i=1; last=0, blips=[]
        assert_eq!(walk(&j), (Some(0), vec![], Some(1)));
        assert_eq!(j.states, vec![Ok, Unconfirmed, NotMeasured]);
        assert_eq!(j.headline, HeadlineKind::Unconfirmed);
    }

    #[test]
    fn no_data() {
        let j = judge(&[nm(100), nm(200)], &cfg(None));
        assert_eq!(walk(&j), (None, vec![], None));
        assert_eq!(j.headline, HeadlineKind::NoData);
        assert_eq!(j.states, vec![NotMeasured, NotMeasured]);
    }

    #[test]
    fn achieved_boundary() {
        let (ok, r) = step_ok(&s(100, 94.9, 10000, 0.0, 0), None, None);
        assert!(!ok);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].kind, ReasonKind::Achieved);
        assert!((r[0].value - 0.949).abs() < 1e-9);
        assert_eq!(
            step_ok(&s(100, 95.0, 10000, 0.0, 0), None, None),
            (true, vec![])
        );
    }

    #[test]
    fn achieved_none_is_not_judged() {
        let mut cur = s(100, 0.0, 10000, 0.0, 0);
        cur.achieved = None;
        cur.dropped = None;
        assert_eq!(step_ok(&cur, None, None), (true, vec![]));
    }

    #[test]
    fn error_rate_boundary() {
        assert_eq!(
            step_ok(&s(100, 100.0, 10000, 0.0099, 0), None, None),
            (true, vec![])
        );
        let (ok, r) = step_ok(&s(100, 100.0, 10000, 0.01, 0), None, None);
        assert!(!ok);
        assert_eq!(
            r,
            vec![Reason {
                kind: ReasonKind::Errors,
                value: 0.01
            }]
        );
    }

    #[test]
    fn all_failing_reasons_are_recorded() {
        let prev = s(100, 100.0, 10000, 0.0, 0);
        let (ok, r) = step_ok(&s(200, 100.0, 40000, 0.5, 7), Some(&prev), None);
        assert!(!ok);
        let kinds: Vec<ReasonKind> = r.iter().map(|x| x.kind).collect();
        assert_eq!(
            kinds,
            vec![
                ReasonKind::Achieved,
                ReasonKind::Dropped,
                ReasonKind::Errors,
                ReasonKind::P99Relative
            ]
        );
    }

    #[test]
    fn slot_limited_only_drop() {
        let mut steps = p99s(&[10000, 12000]);
        steps[1].dropped = Some(4);
        let j = judge(&steps, &cfg(None));
        assert_eq!(j.saturation, Some(1));
        assert_eq!(j.slot_limited, vec![false, true]);

        let mut steps = p99s(&[10000, 40000]);
        steps[1].dropped = Some(4);
        let j = judge(&steps, &cfg(None));
        assert_eq!(j.saturation, Some(1));
        assert_eq!(j.slot_limited, vec![false, false]);
    }

    #[test]
    fn after_steps_are_not_slot_limited() {
        let mut steps = p99s(&[10000, 12000, 40000, 50000, 60000]);
        steps[4].dropped = Some(9);
        let j = judge(&steps, &cfg(None));
        assert_eq!(j.states[4], After);
        assert!(!j.slot_limited[4]);
        assert!(j.reasons[4].iter().any(|r| r.kind == ReasonKind::Dropped));
    }

    #[test]
    fn knee_at_1_5x() {
        let j = judge(&p99s(&[10000, 12000, 18000]), &cfg(None));
        assert_eq!(walk(&j), (Some(2), vec![], None));
        assert_eq!(j.knee, Some(2));
        let j = judge(&p99s(&[10000, 12000, 17999]), &cfg(None));
        assert_eq!(j.knee, None);
    }

    #[test]
    fn knee_ignores_sub_ms() {
        let j = judge(&p99s(&[400, 700]), &cfg(None));
        assert_eq!(j.knee, None);
    }

    #[test]
    fn enums_serialize_snake_case() {
        assert_eq!(
            serde_json::to_value(NotMeasured).unwrap(),
            serde_json::json!("not_measured")
        );
        assert_eq!(
            serde_json::to_value(ReasonKind::P99Relative).unwrap(),
            serde_json::json!("p99_relative")
        );
        assert_eq!(
            serde_json::to_value(HeadlineKind::OkThenUnmeasured).unwrap(),
            serde_json::json!("ok_then_unmeasured")
        );
    }

    #[test]
    fn first_fail_hint_only_on_saturated_headline() {
        // 첫 계단 실패 → 다음 계단 미측정(unconfirmed). 뒤 계단이 정상 조건을 만족해도
        // 힌트는 「정상 계단 없음」 포화 머리말 전용이라 false.
        let steps = vec![
            s(100, 100.0, 1000, 0.5, 0),
            nm(200),
            s(300, 300.0, 1000, 0.0, 0),
        ];
        let targets = [100, 200, 300];
        let j = judge(&steps, &cfg(None));
        assert_eq!(j.headline, HeadlineKind::Unconfirmed);
        assert!(j.later_ok_after_first_fail);
        assert!(!stair_headline(&j, &targets, None).first_fail_hint);
        // 대조: 포화 머리말 + 뒤 정상이면 true.
        let steps = vec![
            s(100, 100.0, 1000, 0.5, 0),
            s(200, 50.0, 1000, 0.0, 0),
            s(300, 300.0, 1000, 0.0, 0),
        ];
        let j = judge(&steps, &cfg(None));
        assert_eq!(j.headline, HeadlineKind::Saturated);
        let h = stair_headline(&j, &targets, None);
        assert!(h.first_fail_hint);
        assert_eq!(
            (h.saturated_target, h.last_ok_target, h.through_target),
            (Some(100), None, None)
        );
    }

    #[test]
    fn fast_ref_boundary_uses_multiple_at_1000us() {
        // 기준 p99 = 정확히 1000µs는 "1 ms 미만"이 아니므로 배수 규칙(3×): 2999 정상, 3000 실패.
        let ok = judge(&p99s(&[1000, 2999]), &cfg(None));
        assert_eq!(ok.states, vec![Ok, Ok]);
        let bad = judge(&p99s(&[1000, 3000]), &cfg(None));
        assert_eq!(bad.states, vec![Ok, Saturated]);
        assert_eq!(bad.reasons[1][0].kind, ReasonKind::P99Relative);
    }
}

#[cfg(test)]
mod emergency_stop_tests {
    use super::*;
    use crate::report::fresh_hist;
    use crate::stair_monitor::{MonitorMsg, StairMonitor};
    use handicap_proto::v1 as pb;
    use hdrhistogram::serialization::{Serializer, V2Serializer};

    const T0: i64 = 1_000_000; // 초

    fn stop(decided: u32, phase: Option<BandKind>, first_bad_step: Option<u32>) -> StopInfo {
        StopInfo {
            kind: StopKind::Emergency,
            mode: None,
            failed_steps: vec![],
            decided_step: decided,
            judged_through: i64::from(decided) - 1,
            phase,
            decided_at_ms: 1,
            stopped_at_ms: 2,
            emergency: None,
            slot_limited: false,
            first_bad_step,
        }
    }

    /// 'o' 정상 · 'f' 오류율 실패 · 'd' dropped만 실패 · 'n' 측정 안 됨. 목표는 100·200·….
    fn jud(spec: &str) -> (Judgement, Vec<u32>) {
        let nums: Vec<StepNumbers> = spec
            .chars()
            .zip(1u32..)
            .map(|(c, i)| StepNumbers {
                target: 100 * i,
                achieved: None,
                dropped: Some(if c == 'd' { 5 } else { 0 }),
                error_rate: if c == 'f' { 0.5 } else { 0.0 },
                p99_us: 1_000,
                measured: c != 'n',
            })
            .collect();
        let targets: Vec<u32> = nums.iter().map(|n| n.target).collect();
        let cfg = StairConfig {
            targets: targets.clone(),
            hold_seconds: 60,
            ramp_seconds: 5,
            discard_seconds: 10,
            p99_cap_ms: None,
            auto_stop: None,
        };
        (judge(&nums, &cfg), targets)
    }

    fn never() -> Option<u32> {
        panic!("다시 세지 않아야 한다")
    }

    #[test]
    fn confirming_changes_only_the_failed_row_and_headline() {
        let (before, targets) = jud("ofn");
        let mut j = before.clone();
        let limit = apply_emergency_stop(
            &mut j,
            &targets,
            &stop(2, Some(BandKind::Ramp), Some(2)),
            never,
        )
        .unwrap();
        assert!(limit.confirmed && limit.next);
        let want = Judgement {
            states: vec![StepState::Ok, StepState::Saturated, StepState::NotMeasured],
            headline: HeadlineKind::Saturated,
            ..before
        };
        assert_eq!(j, want);
    }

    #[test]
    fn suspect_rows_keep_the_judgement_and_saturation() {
        // (나)와 (다): 머리글만 바뀐다.
        for (spec, d) in [("odn", 2), ("oon", 2), ("n", 0)] {
            let (before, targets) = jud(spec);
            let mut j = before.clone();
            let limit = apply_emergency_stop(
                &mut j,
                &targets,
                &stop(d, Some(BandKind::Ramp), Some(d)),
                never,
            )
            .unwrap();
            assert!(!limit.confirmed && !limit.next, "{spec}");
            assert_eq!(limit.below, targets[d as usize], "{spec}");
            let want = Judgement {
                headline: HeadlineKind::Unconfirmed,
                ..before
            };
            assert_eq!(j, want, "{spec}");
        }
    }

    #[test]
    fn recount_runs_only_for_an_old_record_after_a_failed_step() {
        // 슬롯 부족 의심·실패 계단 없음·d ≤ k는 옛 기록이어도 다시 세지 않는다.
        // 사이에 재지 못한 계단이 있으면(d > k + 1) 어차피 확정하지 않으므로 세지 않는다.
        for (spec, d) in [("odn", 2), ("oon", 2), ("ofn", 1), ("ofnn", 3)] {
            let (mut j, targets) = jud(spec);
            apply_emergency_stop(
                &mut j,
                &targets,
                &stop(d, Some(BandKind::Ramp), None),
                never,
            );
        }
        for (b, confirmed) in [(Some(2), true), (Some(1), false), (None, false)] {
            let (mut j, targets) = jud("ofn");
            let l =
                apply_emergency_stop(&mut j, &targets, &stop(2, Some(BandKind::Ramp), None), || b)
                    .unwrap();
            assert_eq!(l.confirmed, confirmed, "{b:?}");
        }
    }

    #[test]
    fn unusable_record_changes_nothing() {
        // 구간이 없는 기록, 계단 수를 넘는 정지 계단.
        for s in [
            stop(2, None, Some(2)),
            stop(3, Some(BandKind::Ramp), Some(3)),
            stop(u32::MAX, Some(BandKind::Ramp), Some(u32::MAX)),
        ] {
            for spec in ["ofn", "oon", "nnn"] {
                let (before, targets) = jud(spec);
                let mut j = before.clone();
                assert_eq!(apply_emergency_stop(&mut j, &targets, &s, never), None);
                assert_eq!(j, before);
            }
        }
    }

    #[test]
    fn settled_headline_changes_nothing() {
        // 정지한 계단까지 판정이 끝나 이미 포화이거나 모두 정상.
        for (spec, headline) in [
            ("off", HeadlineKind::Saturated),
            ("ooo", HeadlineKind::AllOk),
        ] {
            let (before, targets) = jud(spec);
            assert_eq!(before.headline, headline, "전제");
            let mut j = before.clone();
            let s = StopInfo {
                judged_through: 2,
                ..stop(2, Some(BandKind::Ramp), Some(2))
            };
            assert_eq!(apply_emergency_stop(&mut j, &targets, &s, never), None);
            assert_eq!(j, before, "{spec}");
        }
    }

    /// 상승 5 · 유지 20 · 버림 5 → 계단 25초. 기준: 오류율 5 % · p99 2000 ms · 3초 연속 · 최소 20건.
    fn cfg25() -> StairConfig {
        StairConfig {
            targets: vec![10, 20, 30, 40, 50],
            hold_seconds: 20,
            ramp_seconds: 5,
            discard_seconds: 5,
            p99_cap_ms: None,
            auto_stop: Some(AutoStopConfig {
                saturation: None,
                emergency: Some(EmergencyStop {
                    error_rate_pct: 5.0,
                    p99_ms: 2000,
                    consecutive_seconds: 3,
                    min_requests: 20,
                }),
            }),
        }
    }

    fn row(w: &str, ts: i64, count: i64, errors: i64, p99_us: u64) -> WindowWithHdr {
        let mut h = fresh_hist();
        h.record_n(p99_us, count as u64).unwrap();
        let mut hdr = Vec::new();
        V2Serializer::new().serialize(&h, &mut hdr).unwrap();
        WindowWithHdr {
            ts_second: ts,
            step_id: "s".into(),
            worker_id: w.into(),
            count,
            error_count: errors,
            status_counts: "{}".into(),
            hdr_histogram: hdr,
            failed_hdr_histogram: None,
            failure_kinds: None,
        }
    }

    /// 부하기마다 (id, 시작 지연 ms) — `bad_from`(T0 기준 초)부터 3초가 기준을 넘는다.
    /// 앞서 한 초(T0+30)도 넘지만 정상 초로 끊긴다. 부하기마다 오류 수가 달라 합쳐야만 기록과 같다.
    fn fixture(ws: &[(&str, i64)], bad_from: i64) -> (Vec<WindowWithHdr>, Vec<WorkerStartRow>) {
        let mut rows = Vec::new();
        for (k, &(w, delay)) in ws.iter().enumerate() {
            for o in delay / 1000..=bad_from + 2 {
                let errors = match o {
                    30 => 40,
                    o if o >= bad_from => 17 + 6 * k as i64,
                    _ => 0,
                };
                rows.push(row(w, T0 + o, 60, errors, 2000 + 100 * k as u64));
            }
        }
        let starts = ws
            .iter()
            .map(|&(w, delay)| WorkerStartRow {
                worker_id: w.into(),
                started_at_ms: T0 * 1000 + delay,
            })
            .collect();
        (rows, starts)
    }

    /// 같은 초를 감시에 보내 얻은 정지 기록(10초씩 번갈아).
    fn monitor_stop(
        cfg: &StairConfig,
        rows: &[WindowWithHdr],
        starts: &[WorkerStartRow],
    ) -> StopInfo {
        let mut m = StairMonitor::new(cfg, starts.len() as u32);
        let mut stops = Vec::new();
        let last = rows.iter().map(|r| r.ts_second).max().unwrap();
        for from in (T0..=last).step_by(10) {
            for s in starts {
                let mine: Vec<_> = rows
                    .iter()
                    .filter(|r| r.worker_id == s.worker_id)
                    .filter(|r| (from..from + 10).contains(&r.ts_second))
                    .collect();
                let b = pb::MetricBatch {
                    run_id: "R".into(),
                    worker_id: s.worker_id.clone(),
                    windows: mine
                        .iter()
                        .map(|r| pb::MetricWindow {
                            ts_second: r.ts_second,
                            step_id: r.step_id.clone(),
                            count: r.count as u64,
                            error_count: r.error_count as u64,
                            hdr_histogram: r.hdr_histogram.clone(),
                            ..Default::default()
                        })
                        .collect(),
                    open_loop_seconds: mine
                        .iter()
                        .map(|r| pb::OpenLoopSecond {
                            ts_second: r.ts_second,
                            launched: 60,
                            completed: 60,
                            dropped: 0,
                        })
                        .collect(),
                    open_loop_started_at_ms: s.started_at_ms,
                    ..Default::default()
                };
                stops.extend(m.on_msg(MonitorMsg::Batch(b), (T0 + 300) * 1000).stop);
            }
        }
        assert_eq!(stops.len(), 1);
        stops.remove(0)
    }

    #[test]
    fn recount_first_bad_step_matches_the_monitor() {
        let c = cfg25();
        // 앞 계단 끝 2초 + 다음 계단 첫 초 / 셋 모두 다음 계단 / 2초 늦게 시작한 부하기.
        let one = [("w0", 0)];
        let two = [("w0", 0), ("w1", 2000)];
        for (ws, bad_from, want) in [(&one[..], 48, 1), (&one[..], 50, 2), (&two[..], 50, 1)] {
            let (mut rows, starts) = fixture(ws, bad_from);
            let rec = monitor_stop(&c, &rows, &starts);
            assert_eq!((rec.decided_step, rec.first_bad_step), (2, Some(want)));
            // DB에 글자로 저장된 뒤에도 같은 값이어야 한다(최대 오류율은 끝없는 소수).
            let text = serde_json::to_string(&rec).unwrap();
            let rec: StopInfo = serde_json::from_str(&text).unwrap();
            assert_eq!(recount_first_bad_step(&c, &rec, &rows, &starts), Some(want));
            rows.reverse();
            assert_eq!(recount_first_bad_step(&c, &rec, &rows, &starts), Some(want));
        }
    }

    #[test]
    fn recount_matches_the_monitor_when_the_outage_began_in_held_seconds() {
        // 계단 1의 끝 2초(48·49)는 10건씩이라 보류, 계단 2의 첫 3초(50–52)에서 정지. 첫 사례는 보류 초부터
        // 실패, 둘째는 보류 초가 정상.
        let c = cfg25();
        let starts = [WorkerStartRow {
            worker_id: "w0".into(),
            started_at_ms: T0 * 1000,
        }];
        for (held_errors, want) in [(10, 1), (0, 2)] {
            let rows: Vec<WindowWithHdr> = (0..=52)
                .map(|o| match o {
                    ..48 => row("w0", T0 + o, 60, 0, 2000),
                    48 | 49 => row("w0", T0 + o, 10, held_errors, 2000),
                    _ => row("w0", T0 + o, 60, 60, 2000),
                })
                .collect();
            let rec = monitor_stop(&c, &rows, &starts);
            assert_eq!((rec.decided_step, rec.first_bad_step), (2, Some(want)));
            let old = StopInfo {
                first_bad_step: None,
                ..rec
            };
            assert_eq!(recount_first_bad_step(&c, &old, &rows, &starts), Some(want));
        }
    }

    #[test]
    fn recount_ignores_seconds_outside_the_monitored_range() {
        // 부하 시작 전과 마지막 계단 끝 뒤의 초는 감시가 세지 않는다.
        let c = cfg25();
        let (mut rows, starts) = fixture(&[("w0", 0)], 50);
        let rec = monitor_stop(&c, &rows, &starts);
        for ts in [T0 - 3, T0 - 2, T0 - 1] {
            rows.push(row("w0", ts, 60, 60, 2000));
        }
        assert_eq!(recount_first_bad_step(&c, &rec, &rows, &starts), Some(2));

        // 전체 125초: 마지막 3초(122..=124)는 세고, 끝난 뒤 3초(125..=127)는 세지 않는다.
        let last_step = StopInfo {
            decided_step: 4,
            ..rec
        };
        for (bad_from, want) in [(122, Some(4)), (125, None)] {
            let (rows, starts) = fixture(&[("w0", 0)], bad_from);
            let got = recount_first_bad_step(&c, &last_step, &rows, &starts);
            assert_eq!(got, want, "{bad_from}");
        }
    }

    #[test]
    fn recount_is_unknown_when_anything_differs() {
        let c = cfg25();
        let (rows, starts) = fixture(&[("w0", 0), ("w1", 0)], 50);
        let rec = monitor_stop(&c, &rows, &starts);
        assert_eq!(
            recount_first_bad_step(&c, &rec, &rows, &starts),
            Some(2),
            "대조"
        );

        let em = |f: fn(&mut EmergencyStats)| {
            let mut s = rec.clone();
            f(s.emergency.as_mut().unwrap());
            s
        };
        let changed = [
            em(|e| e.seconds += 1),
            em(|e| e.max_p99_us += 1),
            em(|e| e.max_error_rate = e.max_error_rate.next_up()),
            em(|e| e.error_hit = !e.error_hit),
            em(|e| e.p99_hit = !e.p99_hit),
            StopInfo {
                decided_step: 3,
                ..rec.clone()
            },
            StopInfo {
                emergency: None,
                ..rec.clone()
            },
        ];
        for (i, s) in changed.iter().enumerate() {
            assert_eq!(recount_first_bad_step(&c, s, &rows, &starts), None, "{i}");
        }
        assert_eq!(recount_first_bad_step(&c, &rec, &rows, &[]), None);
        assert_eq!(recount_first_bad_step(&c, &rec, &[], &starts), None);
        // 행을 보낸 부하기의 시작 시각을 모르면 가장 늦은 시작도 모른다.
        assert_eq!(recount_first_bad_step(&c, &rec, &rows, &starts[..1]), None);
        for auto_stop in [
            None,
            Some(AutoStopConfig {
                saturation: Some(SaturationStopMode::TwoFails),
                emergency: None,
            }),
        ] {
            let c = StairConfig {
                auto_stop,
                ..c.clone()
            };
            assert_eq!(recount_first_bad_step(&c, &rec, &rows, &starts), None);
        }
    }
}
