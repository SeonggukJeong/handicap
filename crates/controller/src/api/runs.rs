use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use handicap_engine::request_mix::{MAX_TOTAL_SLOTS, MixPlan};
use handicap_engine::{Scenario, Step, ThinkTime};
use handicap_proto::v1 as pb;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use tokio_util::sync::CancellationToken;

use crate::api::scenarios::think_time_in_range;
use crate::app::AppState;
use crate::binding::{BindingPolicy, DataBinding, Mapping, collect_var_names};
use crate::error::ApiError;
use crate::grpc::coordinator::{AbortOutcome, SetupGuard, pool_clock_max_age_ms};
use crate::setup_run::{
    self, PrepSource, SetupEnd, SetupPlan, SetupSummary, save_stats, sqlx_error_kind,
};
use crate::setup_share::{SetupShare, prep_bindings, setup_run_count};
use crate::store::datasets;
use crate::store::runs::{self, Profile, RunStatus};
use crate::store::scenarios;

/// Query parameter for POST /api/runs. `?force=true` skips the capacity guard
/// (L3 R4) and routes to the legacy even-split path.
#[derive(Debug, Deserialize)]
pub struct ForceQuery {
    #[serde(default)]
    pub force: bool,
}

#[derive(Debug, Deserialize)]
pub struct CreateRunRequest {
    pub scenario_id: String,
    pub profile: Profile,
    #[serde(default)]
    pub env: std::collections::HashMap<String, String>,
    #[serde(default)]
    pub label: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct RunResponse {
    pub id: String,
    pub scenario_id: String,
    /// Immutable snapshot of the scenario YAML this run executed against. The UI
    /// compares it to the live scenario to warn when a retry would use drifted
    /// settings (spec §4). Present on every run response, incl. the list.
    pub scenario_yaml: String,
    pub status: RunStatus,
    pub profile: Profile,
    pub env: serde_json::Value,
    pub started_at: Option<i64>,
    pub ended_at: Option<i64>,
    pub created_at: i64,
    pub message: Option<String>,
    /// A4a SLO verdict(완료 run, criteria 있을 때만 non-null). 목록 배지용.
    pub verdict: Option<crate::report::Verdict>,
    /// 마지막 메트릭 윈도의 wall-clock unix초(running run 진행 stall 판정용, G1b 목록 배지).
    /// running이 아니거나 메트릭 0이면 None. advisory-only — list 경로만 채운다(FIX-3).
    pub last_metric_ts: Option<i64>,
    /// 사용자(또는 스케줄러 자동) run 라벨. 없으면 JSON `null`(run-identity spec §3/§5).
    pub label: Option<String>,
    /// 계단 자동 정지 기록 — status가 `completed`이고 값이 있을 때만(아니면 키 생략).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_stop: Option<crate::auto_stop::AutoStopRecord>,
    /// 계단 run 실행 중 요약 — `GET /api/runs/{id}`가 running 계단 run에만 싣는다(아니면 키 생략).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_stop_live: Option<crate::stair_live::LiveState>,
    /// `GET /api/runs/{id}`만 채운다: 부하 전에 준비 중인 pending run의 진행 수, 또는 running run의
    /// 준비 구간 결과 합(행이 있을 때만). 그 밖은 키 생략.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub setup_live: Option<SetupLive>,
    /// 실행 중 run의 부하기 상태 — `GET /api/runs/{id}`가 running이고 구성원 줄이 있을 때만(아니면 키 생략).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worker_health_live: Option<crate::worker_health::WorkerHealthLive>,
    /// 끝난(중단·실패) run에서 아직 마지막 보고를 안 보낸 부하기 — `GET /api/runs/{id}`만 채운다.
    /// 비면 키 생략.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reports_pending: Vec<super::worker_refs::WorkerRef>,
}

#[derive(Debug, Serialize)]
pub struct SetupLive {
    pub ok: u64,
    pub failed: u64,
    pub interrupted: u64,
    /// 부하 전에 준비 중일 때만: 준비를 실행할 횟수.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<u32>,
}

pub(crate) fn loop_cap_ok(cap: u32, max: u32) -> bool {
    cap <= max
}

/// run 라벨 정규화(spec §3): trim → 빈=None, 문자 수 200 초과=Err(400 메시지).
/// create·PUT 공유. 스케줄러는 이 함수 대신 truncate(자동 경로는 400 불가).
fn normalize_label(raw: Option<String>) -> Result<Option<String>, String> {
    let Some(s) = raw else { return Ok(None) };
    let t = s.trim();
    if t.is_empty() {
        return Ok(None);
    }
    if t.chars().count() > 200 {
        return Err("라벨은 200자 이하여야 합니다".into());
    }
    Ok(Some(t.to_string()))
}

/// run-level criteria 검증(spec §7). DB 불필요 — 순수. 위반은 BadRequest 메시지.
pub(crate) fn validate_criteria(c: &crate::store::runs::Criteria) -> Result<(), String> {
    if let Some(r) = c.max_error_rate {
        if !r.is_finite() || !(0.0..=1.0).contains(&r) {
            return Err("criteria.max_error_rate must be between 0.0 and 1.0".into());
        }
    }
    if let Some(r) = c.min_rps {
        if !r.is_finite() || r < 0.0 {
            return Err("criteria.min_rps must be >= 0".into());
        }
    }
    for (name, r) in [
        ("max_4xx_rate", c.max_4xx_rate),
        ("max_5xx_rate", c.max_5xx_rate),
    ] {
        if let Some(r) = r {
            if !r.is_finite() || !(0.0..=1.0).contains(&r) {
                return Err(format!("criteria.{name} must be between 0.0 and 1.0"));
            }
        }
    }
    if let Some(r) = c.min_window_rps {
        if !r.is_finite() || r < 0.0 {
            return Err("criteria.min_window_rps must be >= 0".into());
        }
    }
    // step-level criteria 범위 검증(spec §4.1). target 존재성(scenario step_id 대조)은
    // Task 4의 별도 cross-resource 관심사 — 여기선 vocabulary/op/threshold/비-빈 target만.
    const STEP_METRICS: [&str; 8] = [
        "p50_ms",
        "p95_ms",
        "p99_ms",
        "error_rate",
        "4xx_rate",
        "5xx_rate",
        "4xx_count",
        "5xx_count",
    ];
    // 새 시간 값(평균·최대·백분위 한계·스텝 새 항목): 유한·0..=60000·소수 셋째 자리까지.
    fn time_limit_ok(v: f64) -> bool {
        v.is_finite()
            && (0.0..=60000.0).contains(&v)
            && crate::percentile_name::is_three_decimals(v)
    }
    for (name, v) in [("max_mean_ms", c.max_mean_ms), ("max_max_ms", c.max_max_ms)] {
        if let Some(v) = v {
            if !time_limit_ok(v) {
                return Err(format!(
                    "criteria.{name}은 0 이상 60000 이하, 소수 셋째 자리까지여야 합니다"
                ));
            }
        }
    }
    if c.max_percentiles_ms.len() > 10 {
        return Err("criteria.max_percentiles_ms는 10개까지입니다".into());
    }
    let mut seen_milli: Vec<u32> = Vec::new();
    for (i, pl) in c.max_percentiles_ms.iter().enumerate() {
        let Some(milli) = crate::percentile_name::to_milli(pl.percentile) else {
            return Err(format!(
                "criteria.max_percentiles_ms[{i}].percentile은 0보다 크고 100보다 작은 수(소수 셋째 자리까지)여야 합니다"
            ));
        };
        if !time_limit_ok(pl.max_ms) {
            return Err(format!(
                "criteria.max_percentiles_ms[{i}].max_ms은 0 이상 60000 이하, 소수 셋째 자리까지여야 합니다"
            ));
        }
        let n = crate::percentile_name::percentile_metric_name(pl.percentile);
        let n = n
            .trim_start_matches('p')
            .trim_end_matches("_ms")
            .to_string();
        if seen_milli.contains(&milli) {
            return Err(format!(
                "criteria.max_percentiles_ms[{i}]: 같은 백분위(p{n})가 이미 있습니다"
            ));
        }
        seen_milli.push(milli);
        if matches!(milli, 50_000 | 95_000 | 99_000) {
            return Err(format!(
                "criteria.max_percentiles_ms[{i}]: p{n}은 위의 최대 p{n} 칸을 쓰세요"
            ));
        }
    }
    for (i, sc) in c.step_criteria.iter().enumerate() {
        // 기존 8개(p50/p95/p99 포함)는 옛 검증 그대로(면제) — 새 항목만 새 규칙.
        let new_time_metric = !STEP_METRICS.contains(&sc.metric.as_str())
            && (sc.metric == "mean_ms"
                || sc.metric == "max_ms"
                || crate::percentile_name::parse_percentile_metric(&sc.metric).is_some());
        if new_time_metric && !time_limit_ok(sc.threshold) {
            return Err(format!(
                "criteria.step_criteria[{i}].threshold는 0 이상 60000 이하, 소수 셋째 자리까지여야 합니다"
            ));
        }
        if !STEP_METRICS.contains(&sc.metric.as_str()) && !new_time_metric {
            return Err(format!(
                "criteria.step_criteria[{i}].metric '{}'은 지원하지 않습니다",
                sc.metric
            ));
        }
        if sc.op != "max" && sc.op != "min" {
            return Err(format!(
                "criteria.step_criteria[{i}].op은 'max' 또는 'min'이어야 합니다"
            ));
        }
        if !sc.threshold.is_finite() {
            return Err(format!(
                "criteria.step_criteria[{i}].threshold가 유효하지 않습니다"
            ));
        }
        let is_rate = matches!(sc.metric.as_str(), "error_rate" | "4xx_rate" | "5xx_rate");
        if is_rate && !(0.0..=1.0).contains(&sc.threshold) {
            return Err(format!(
                "criteria.step_criteria[{i}].threshold는 0.0..=1.0이어야 합니다 (rate)"
            ));
        } else if !is_rate && sc.threshold < 0.0 {
            return Err(format!(
                "criteria.step_criteria[{i}].threshold는 0 이상이어야 합니다"
            ));
        }
        if sc.target.trim().is_empty() {
            return Err(format!(
                "criteria.step_criteria[{i}].target(step_id)가 비어 있습니다"
            ));
        }
    }
    Ok(())
}

/// 시나리오 트리에서 http-leaf step_id를 수집(중첩 loop/if/parallel/mix 하강).
/// container 노드 id(loop/if/parallel/mix)는 제외 — ReportStep latency가 없어 target 불가.
fn collect_http_step_ids(steps: &[Step], out: &mut std::collections::HashSet<String>) {
    for step in steps {
        match step {
            Step::Http(h) => {
                out.insert(h.id.clone());
            }
            Step::Loop(l) => collect_http_step_ids(&l.do_, out),
            Step::If(i) => {
                collect_http_step_ids(&i.then_, out);
                for e in &i.elif {
                    collect_http_step_ids(&e.then_, out);
                }
                collect_http_step_ids(&i.else_, out);
            }
            Step::Parallel(p) => {
                for b in &p.branches {
                    collect_http_step_ids(&b.steps, out);
                }
            }
            Step::Mix(m) => {
                for f in &m.flows {
                    collect_http_step_ids(&f.steps, out);
                }
            }
        }
    }
}

/// step-level criteria의 target이 시나리오의 실제 http-leaf step_id인지 검증(spec §4.2).
/// `validate_criteria`(profile-only)가 못 보는 cross-resource(시나리오 YAML) 관심사라
/// 시나리오를 손에 든 호출부(run-create·preset·schedule·fire)가 별도로 호출한다.
pub(crate) fn validate_step_criteria_targets(
    profile: &crate::store::runs::Profile,
    scenario_yaml: &str,
) -> Result<(), String> {
    let Some(criteria) = &profile.criteria else {
        return Ok(());
    };
    if criteria.step_criteria.is_empty() {
        return Ok(());
    }
    let sc = Scenario::from_yaml(scenario_yaml).map_err(|e| format!("시나리오 파싱 실패: {e}"))?;
    let mut ids = std::collections::HashSet::new();
    collect_http_step_ids(&sc.steps, &mut ids);
    for criterion in &criteria.step_criteria {
        if !ids.contains(&criterion.target) {
            return Err(format!(
                "criteria target '{}'은 시나리오의 http 스텝이 아닙니다",
                criterion.target
            ));
        }
    }
    Ok(())
}

/// Non-pool fan-out worker count N, shared by validate_run_config (unique-floor, R4)
/// and spawn_run (dispatch) so they can never drift. A closed-loop VU curve fans out
/// on its peak VU exactly as a fixed-VU run fans out on `vus` (R1).
fn fanout_worker_count(profile: &Profile, capacity: u32) -> u32 {
    if profile.is_vu_curve() {
        crate::grpc::shard::worker_count(profile.vu_curve_max(), capacity)
    } else if profile.is_open_loop() {
        profile.worker_count.unwrap_or(1)
    } else {
        crate::grpc::shard::worker_count(profile.vus, capacity)
    }
}

/// 검사를 지난 run의 재료 — `spawn_run`이 다시 읽거나 계산하지 않고 그대로 쓴다.
pub(crate) struct ValidatedRun {
    /// `validate_run_config_with`가 돌려준 dataset meta(`profile.data_bindings()`와 같은 순서).
    pub(crate) metas: Vec<datasets::DatasetMeta>,
    /// `request_mix::validate`의 계산 결과. `request_mix`가 없는 run은 `None`.
    pub(crate) mix: Option<Arc<MixPlan>>,
}

/// `request_mix`와 함께 쓸 수 없는 칸 가운데 순서상 처음 것.
fn request_mix_conflict(p: &Profile) -> Option<&'static str> {
    [
        ("stair", p.stair.is_some()),
        ("steady", p.steady.is_some()),
        ("vu_stages", p.vu_stages.is_some()),
        ("stages", p.stages.is_some()),
        ("target_rps", p.target_rps.is_some()),
        ("vus", p.vus > 0),
        ("duration_seconds", p.duration_seconds > 0),
        ("ramp_up_seconds", p.ramp_up_seconds > 0),
        ("think_time", p.think_time.is_some()),
    ]
    .into_iter()
    .find_map(|(name, used)| used.then_some(name))
}

fn check_slot_range(max_in_flight: u32) -> Result<(), ApiError> {
    if max_in_flight == 0 || u64::from(max_in_flight) > MAX_TOTAL_SLOTS {
        return Err(ApiError::BadRequest(
            "max_in_flight must be between 1 and 10000".into(),
        ));
    }
    Ok(())
}

/// #3 워커당 ≥1 슬롯 (0-슬롯 워커는 자기 도착 전부 drop).
fn check_worker_slots(profile: &Profile) -> Result<(), ApiError> {
    if let Some(w) = profile.worker_count
        && w > 1
        && profile.max_in_flight.unwrap_or(0) < w
    {
        return Err(ApiError::BadRequest(format!(
            "worker_count={w}이면 max_in_flight >= {w} 필요 (워커당 ≥1 슬롯)"
        )));
    }
    Ok(())
}

/// Validate a run/preset config against the live datasets (spec §6). Returns one
/// validated dataset meta per binding, in `profile.data_bindings()` order (so the
/// caller resolves each binding from its meta without a second `get_meta` —
/// TOCTOU guard, controller `CLAUDE.md`); an empty vec when there is no binding.
/// `spawn_run` zips this vec back over `data_bindings()` in the same order — the
/// accessor is the single source of order, so the alignment holds. Shared by
/// `runs::create` (authoritative gate) and preset save (`api::presets`).
///
/// `setup`은 `setup_share::resolve_setup_share`의 결과다: 준비 바인딩(스트리밍되지 않음)과 꺼진
/// 스케줄의 바인딩은 `unique` 행 < 부하기 수 검사와 `per_iteration` 상한 검사만 건너뛴다.
pub(crate) async fn validate_run_config_with(
    state: &AppState,
    profile: &Profile,
    setup: &crate::setup_share::SetupBindings,
) -> Result<Vec<datasets::DatasetMeta>, ApiError> {
    if let Some(j) = &profile.jennifer {
        crate::jennifer::config::validate(j).map_err(ApiError::BadRequest)?;
    }
    if let Some(s) = &profile.latency_basis
        && crate::latency_basis::LatencyBasis::parse(s).is_none()
    {
        return Err(ApiError::BadRequest(
            "latency_basis must be \"header\" or \"body\"".into(),
        ));
    }
    if let Some(s) = &profile.connection_mode
        && crate::connection_mode::ConnectionMode::parse(s).is_none()
    {
        return Err(ApiError::BadRequest(
            "connection_mode must be \"reuse\" or \"per_iteration\"".into(),
        ));
    }
    // ── ramp_down은 VU 곡선 전용 노브 (spec §3.2 ⑨) ──
    if !profile.is_vu_curve() && profile.ramp_down.is_some() {
        return Err(ApiError::BadRequest(
            "ramp_down은 vu_stages(VU 곡선) 전용입니다".into(),
        ));
    }
    // ── graceful ramp-down 상한은 graceful VU 곡선 전용 (spec §7.2) ──
    if profile.graceful_ramp_down_seconds.is_some() {
        if !profile.is_vu_curve() {
            return Err(ApiError::BadRequest(
                "graceful_ramp_down_seconds는 vu_stages(VU 곡선) 전용입니다".into(),
            ));
        }
        if profile.ramp_down == Some(handicap_engine::RampDown::Immediate) {
            return Err(ApiError::BadRequest(
                "graceful_ramp_down_seconds는 graceful ramp-down에서만 유효합니다".into(),
            ));
        }
        if profile.graceful_ramp_down_seconds == Some(0) {
            return Err(ApiError::BadRequest(
                "graceful_ramp_down_seconds는 1 이상이어야 합니다".into(),
            ));
        }
    }
    // ── worker_count: open-loop 전용 멀티워커 fan-out 노브 (spec 2026-06-15) ──
    if let Some(w) = profile.worker_count {
        let cap = state.settings.max_open_loop_worker_count();
        if w == 0 || w > cap {
            return Err(ApiError::BadRequest(format!(
                "worker_count must be between 1 and {cap}"
            )));
        }
        if w > 1 && !profile.is_open_loop() {
            return Err(ApiError::BadRequest(
                "worker_count는 도착률 방식(고정·곡선·계단·요청별) 전용입니다 — \
                 closed-loop은 vus로 워커 수가 정해집니다"
                    .into(),
            ));
        }
    }
    if profile.request_mix.is_some() {
        if let Some(field) = request_mix_conflict(profile) {
            return Err(ApiError::BadRequest(format!(
                "요청별 목표(request_mix)에는 {field}을 함께 쓸 수 없습니다"
            )));
        }
        match profile.max_in_flight {
            None => {
                return Err(ApiError::BadRequest(
                    "요청별 목표(request_mix)는 max_in_flight가 필요합니다".into(),
                ));
            }
            Some(m) => check_slot_range(m)?,
        }
        check_worker_slots(profile)?;
    } else if profile.is_vu_curve() {
        // ── closed-loop VU curve (spec §3.2 ①–⑧): open-loop 분기보다 먼저 — curve
        //    규칙이 open-loop 필드 배제를 포함하므로 에러 메시지의 권위가 여기다 ──
        if profile.target_rps.is_some() {
            return Err(ApiError::BadRequest(
                "vu_stages와 target_rps는 함께 쓸 수 없습니다 (VU 곡선 vs RPS 지정 충돌)".into(),
            ));
        }
        if profile.max_in_flight.is_some() {
            return Err(ApiError::BadRequest(
                "vu_stages에선 max_in_flight를 쓸 수 없습니다 (open-loop 전용)".into(),
            ));
        }
        if profile.stages.as_ref().is_some_and(|s| !s.is_empty()) {
            return Err(ApiError::BadRequest(
                "vu_stages와 stages(RPS 곡선)는 함께 쓸 수 없습니다".into(),
            ));
        }
        if profile.ramp_up_seconds > 0 {
            return Err(ApiError::BadRequest(
                "vu_stages 사용 시 ramp_up_seconds를 비워야 합니다 (곡선이 ramp의 일반화)".into(),
            ));
        }
        if profile.duration_seconds > 0 {
            return Err(ApiError::BadRequest(
                "vu_stages 사용 시 duration_seconds를 비워야 합니다 (총 길이 = stage 합)".into(),
            ));
        }
        if profile.vus > 0 {
            return Err(ApiError::BadRequest(
                "vu_stages 사용 시 vus를 비워야 합니다 (곡선이 VU 수를 정의)".into(),
            ));
        }
        let stages = profile.vu_stages.as_deref().unwrap_or_default();
        for s in stages {
            if s.duration_seconds == 0 {
                return Err(ApiError::BadRequest(
                    "stage duration_seconds must be >= 1".into(),
                ));
            }
        }
        if !stages.iter().any(|s| s.target > 0) {
            return Err(ApiError::BadRequest(
                "최소 한 stage의 target은 0보다 커야 합니다".into(),
            ));
        }
    } else if profile.is_open_loop() {
        // max_in_flight required + range (both fixed & curve)
        match profile.max_in_flight {
            None => {
                return Err(ApiError::BadRequest(
                    if profile.stages.as_ref().is_some_and(|s| !s.is_empty()) {
                        "stages(레이트 곡선)은 max_in_flight가 필요합니다 (closed-loop stages는 아직 미지원)".into()
                    } else {
                        "open-loop(target_rps)은 max_in_flight가 필요합니다".into()
                    },
                ));
            }
            Some(m) => check_slot_range(m)?,
        }
        // knob conflicts shared by both open-loop sub-modes
        if profile.ramp_up_seconds > 0 {
            return Err(ApiError::BadRequest(
                "open-loop에선 ramp_up_seconds를 쓸 수 없습니다 (RPS 곡선은 S-D stages)".into(),
            ));
        }
        if profile.think_time.is_some() {
            return Err(ApiError::BadRequest(
                "open-loop에선 run-level think_time을 쓸 수 없습니다 (closed-loop 전용)".into(),
            ));
        }
        match &profile.stages {
            Some(stages) if !stages.is_empty() => {
                // ── curve mode (S-D) ──
                if profile.target_rps.is_some() {
                    return Err(ApiError::BadRequest(
                        "stages와 target_rps는 함께 쓸 수 없습니다 (레이트 지정 방식 충돌)".into(),
                    ));
                }
                if profile.duration_seconds > 0 {
                    return Err(ApiError::BadRequest(
                        "stages 사용 시 duration_seconds를 비워야 합니다 (총 길이 = stage 합)"
                            .into(),
                    ));
                }
                for s in stages {
                    if s.target > 1_000_000 {
                        return Err(ApiError::BadRequest(
                            "stage target must be between 0 and 1000000".into(),
                        ));
                    }
                    if s.duration_seconds == 0 {
                        return Err(ApiError::BadRequest(
                            "stage duration_seconds must be >= 1".into(),
                        ));
                    }
                }
                if !stages.iter().any(|s| s.target > 0) {
                    return Err(ApiError::BadRequest(
                        "최소 한 stage의 target은 0보다 커야 합니다".into(),
                    ));
                }
            }
            _ => {
                // ── fixed mode (S-C, unchanged) ──
                let rps = profile
                    .target_rps
                    .expect("is_open_loop && no stages ⟹ target_rps set");
                if rps == 0 || rps > 1_000_000 {
                    return Err(ApiError::BadRequest(
                        "target_rps must be between 1 and 1000000".into(),
                    ));
                }
                if profile.duration_seconds == 0 {
                    return Err(ApiError::BadRequest("duration_seconds must be > 0".into()));
                }
            }
        }
        // #5 open-loop에선 vus가 무시된다 → 비정합 신호, worker_count/closed-loop로 리다이렉트.
        if profile.vus > 0 {
            return Err(ApiError::BadRequest(
                "open-loop에선 vus가 무시됩니다 — 수평 확장은 worker_count, \
                 VU 기반 부하는 closed-loop(vus)을 쓰세요"
                    .into(),
            ));
        }
        // #3·#4 멀티워커 fan-out 분할 가능성 (worker_count > 1):
        check_worker_slots(profile)?;
        if let Some(w) = profile.worker_count {
            if w > 1 {
                // #4 고정모드: 워커당 ≥1 rps (엔진 .max(1)이 0-share를 왜곡). 곡선모드 면제.
                let is_curve = profile.stages.as_ref().is_some_and(|s| !s.is_empty());
                if !is_curve {
                    let rps = profile.target_rps.unwrap_or(0);
                    if rps < w {
                        return Err(ApiError::BadRequest(format!(
                            "worker_count={w}이면 target_rps >= {w} 필요 (워커당 ≥1 rps)"
                        )));
                    }
                }
            }
        }
    } else if profile.vus == 0 || profile.duration_seconds == 0 {
        return Err(ApiError::BadRequest(
            "vus and duration_seconds must be > 0".into(),
        ));
    }
    let loop_cap_max = state.settings.max_loop_breakdown_cap();
    if !loop_cap_ok(profile.loop_breakdown_cap, loop_cap_max) {
        return Err(ApiError::BadRequest(format!(
            "loop_breakdown_cap must be <= {loop_cap_max} (0 disables breakdown)"
        )));
    }
    if profile.http_timeout_seconds == 0 || profile.http_timeout_seconds > 600 {
        return Err(ApiError::BadRequest(
            "http_timeout_seconds must be between 1 and 600".into(),
        ));
    }
    if let Some(ct) = profile.connect_timeout_seconds {
        if !(1..=600).contains(&ct) {
            return Err(ApiError::BadRequest(
                "connect_timeout_seconds must be between 1 and 600".into(),
            ));
        }
        // http_timeout_seconds는 바로 위에서 1..=600으로 검증된 실값(serde default 30).
        // 같으면 어느 쪽이 먼저 발화할지 보장 못 하므로 < 를 강제한다.
        if ct >= profile.http_timeout_seconds {
            return Err(ApiError::BadRequest(
                "connect_timeout_seconds must be less than http_timeout_seconds".into(),
            ));
        }
    }
    if let Some(tt) = &profile.think_time {
        if !think_time_in_range(tt) {
            return Err(ApiError::BadRequest(
                "think_time: min_ms <= max_ms <= 600000 (10분) 이어야 합니다".into(),
            ));
        }
    }
    if let Some(c) = &profile.criteria {
        validate_criteria(c).map_err(ApiError::BadRequest)?;
    }
    // ── data bindings: N independent bindings (spec multi-dataset) ──
    // Effective list comes from the accessor (data_bindings vec, or the legacy
    // single binding folded to one element). Empty → no binding to validate.
    let bindings = profile.data_bindings();
    if bindings.is_empty() {
        return Ok(Vec::new());
    }
    let max_bindings = state.settings.max_data_bindings();
    if bindings.len() > max_bindings {
        return Err(ApiError::BadRequest(format!(
            "데이터셋 바인딩은 최대 {max_bindings}개입니다 ({}개)",
            bindings.len()
        )));
    }
    // Cross-binding variable-name uniqueness: the same var injected from two
    // datasets is ambiguous. (Same dataset_id bound twice is allowed — only var
    // names must be globally unique across all bindings.) Empty-mapping bindings
    // contribute no names (allowed; they inject nothing).
    let mut seen = std::collections::HashSet::new();
    for var in collect_var_names(&bindings) {
        if !seen.insert(var.clone()) {
            return Err(ApiError::BadRequest(format!(
                "변수 '{var}'이 여러 데이터셋에 중복 매핑됨"
            )));
        }
    }
    // Per-binding validation (independent): the worker count N is shared (it
    // derives from the profile, not the binding), but every other check is
    // per-binding. Collect validated meta in data_bindings() order.
    // Worker count — only consumed by the Unique row-count check below; hoisted so it's computed once.
    let n = fanout_worker_count(profile, state.settings.worker_capacity_vus());
    let mut metas = Vec::with_capacity(bindings.len());
    for (i, b) in bindings.iter().enumerate() {
        let checks_rows = setup.checks_rows(i);
        let meta = datasets::get_meta(&state.db, &b.dataset_id)
            .await?
            .ok_or_else(|| {
                ApiError::BadRequest(format!("데이터셋 '{}'이 존재하지 않습니다", b.dataset_id))
            })?;
        if meta.row_count == 0 {
            return Err(ApiError::BadRequest(
                "빈 데이터셋은 바인딩할 수 없습니다".into(),
            ));
        }
        for col in b.referenced_columns() {
            if !meta.columns.iter().any(|c| c == col) {
                return Err(ApiError::BadRequest(format!(
                    "매핑 컬럼 '{col}'이 데이터셋에 없습니다 (있는 컬럼: {:?})",
                    meta.columns
                )));
            }
        }
        if matches!(b.policy, BindingPolicy::Unique) {
            // shard_split is u32 (grpc/shard.rs) — refuse rows that would truncate.
            if meta.row_count > u32::MAX as i64 {
                return Err(ApiError::BadRequest(
                    "unique 정책은 데이터셋 행 수가 u32 범위를 넘을 수 없습니다".into(),
                ));
            }
            // Every worker must get at least one row, else a worker would generate
            // unbound load (dataset=None path). rows >= N ⟹ all shard counts >= 1.
            if checks_rows && (meta.row_count as u64) < n as u64 {
                return Err(ApiError::BadRequest(format!(
                    "unique 정책은 데이터셋 행 수가 워커 수 이상이어야 합니다: rows={} < workers={n}",
                    meta.row_count
                )));
            }
        }
        // per-iteration policies stream the whole dataset → cap.
        // unique also streams the whole dataset (split across workers) → cap.
        // per_vu is sliced to min(vus, rows) so it is never capped (spec §11).
        let per_iteration = matches!(
            b.policy,
            BindingPolicy::IterSequential | BindingPolicy::IterRandom | BindingPolicy::Unique
        );
        if checks_rows
            && per_iteration
            && (meta.row_count as u64) > state.settings.dataset_max_rows()
        {
            return Err(ApiError::BadRequest(format!(
                "per-iteration 바인딩 행 수 {}가 상한 {}을 초과합니다",
                meta.row_count,
                state.settings.dataset_max_rows()
            )));
        }
        metas.push(meta);
    }
    Ok(metas)
}

/// Pool 경로 두 분기 공통 unique floor 검사 — n_pool 직후, enqueue *전* 호출.
/// `policy == Unique && row_count < n_pool` 이면 `(row_count, n_pool)` 반환.
/// `PendingDataBinding.policy`는 Policy **enum**(coordinator.rs:47) — `as i32` 불필요.
fn pool_unique_floor_violation(
    assignment: &crate::grpc::coordinator::PendingAssignment,
    n_pool: u32,
) -> Option<(u64, u32)> {
    use handicap_proto::v1::data_binding::Policy;
    assignment.data_bindings.iter().find_map(|b| {
        if b.policy == Policy::Unique && b.row_count < n_pool as u64 {
            Some((b.row_count, n_pool))
        } else {
            None
        }
    })
}

/// 이 run이 부하기에게 바라는 능력 — `pool_old_worker_violation`이 본다.
struct RunNeeds {
    shares_setup: bool,
    checks_body: bool,
    decodes_charset: bool,
    failure_fields: bool,
    mix: bool,
}

/// Pool 경로 두 분기 공통 — 예약한 부하기 중 이 run을 할 수 없는 옛 부하기가 있으면 실패 글:
/// 「본문까지」 run인데 본문까지를 재지 못하거나, 준비 결과를 나눠 보내는 run(`shares_setup`)인데
/// 그것을 받지 못하거나, 부하기로 가는 스텝에 본문 검사 줄이 있는 run(`checks_body`)인데 그것을
/// 판정하지 못하거나, 응답 글자 인코딩이 걸린(본문 검사 줄 또는 `response_charset`) run
/// (`decodes_charset`)인데 자동 판단을 모르는 것, 부하기로 가는 본 스텝에 실패 응답 칸을 고른
/// run(`failure_fields`)인데 그것을 모으지 못하는 것, 흐름 나누기가 든 시나리오나 요청별 목표의
/// run(`mix`)인데 그것을 실행하지 못하는 것(글은 요청별 목표가 먼저다), 부하기로 가는 설정(`wire`)이
/// 연결 방식을 아는 부하기를 요구하는(`connection_mode::needs_capable_worker`) run인데 모르는 것.
/// 적은 순서가 겹칠 때의 우선순위다. unique floor 검사 뒤·enqueue *전* 호출.
/// 일곱 다 아닌 run은 풀을 보지 않는다.
async fn pool_old_worker_violation(
    coord: &crate::grpc::coordinator::CoordinatorState,
    profile: &Profile,
    wire: &pb::Profile,
    needs: RunNeeds,
    reserved: &[(String, crate::grpc::coordinator::WorkerTx)],
) -> Option<String> {
    use crate::latency_basis::LatencyBasis;
    let RunNeeds {
        shares_setup,
        checks_body,
        decodes_charset,
        failure_fields,
        mix,
    } = needs;
    let body = LatencyBasis::of(profile) == LatencyBasis::Body;
    let connection = crate::connection_mode::needs_capable_worker(wire);
    if !body
        && !shares_setup
        && !checks_body
        && !decodes_charset
        && !failure_fields
        && !mix
        && !connection
    {
        return None;
    }
    let ids: Vec<String> = reserved.iter().map(|(id, _)| id.clone()).collect();
    if body {
        let old = coord.pool_workers_without_body(&ids).await;
        if !old.is_empty() {
            return Some(crate::grpc::coordinator::old_worker_message(&old));
        }
    }
    if shares_setup {
        let old = coord.pool_workers_without_bundles(&ids).await;
        if !old.is_empty() {
            return Some(crate::grpc::coordinator::old_worker_setup_message(&old));
        }
    }
    if checks_body {
        let old = coord.pool_workers_without_body_checks(&ids).await;
        if !old.is_empty() {
            return Some(crate::grpc::coordinator::old_worker_body_check_message(
                &old,
            ));
        }
    }
    if decodes_charset {
        let old = coord.pool_workers_without_charset(&ids).await;
        if !old.is_empty() {
            return Some(crate::grpc::coordinator::old_worker_charset_message(&old));
        }
    }
    if failure_fields {
        let old = coord.pool_workers_without_failure_fields(&ids).await;
        if !old.is_empty() {
            return Some(crate::grpc::coordinator::old_worker_failure_fields_message(
                &old,
            ));
        }
    }
    if mix {
        let old = coord.pool_workers_without_request_mix(&ids).await;
        if !old.is_empty() {
            return Some(if profile.request_mix.is_some() {
                crate::grpc::coordinator::old_worker_request_targets_message(&old)
            } else {
                crate::grpc::coordinator::old_worker_request_mix_message(&old)
            });
        }
    }
    if connection {
        let old = coord.pool_workers_without_connection_mode(&ids).await;
        if !old.is_empty() {
            return Some(
                crate::grpc::coordinator::old_worker_connection_mode_message(
                    &old,
                    crate::connection_mode::ConnectionMode::from_wire(wire.connection_mode)
                        == crate::connection_mode::ConnectionMode::PerIteration,
                ),
            );
        }
    }
    None
}

const STARTUP_MARGIN: u64 = 15;

/// Leading consecutive zero-load stages (delayed start): open-loop `stages` or
/// closed-loop `vu_stages` whose `target == 0`. Normal runs → 0.
pub(crate) fn leading_idle_secs(p: &pb::Profile) -> u64 {
    let lead = if !p.vu_stages.is_empty() {
        &p.vu_stages
    } else {
        &p.stages
    };
    lead.iter()
        .take_while(|s| s.target == 0)
        .map(|s| u64::from(s.duration_seconds))
        .sum()
}

/// open-loop 곡선(`stages`)의 첫 도착 지연 상한(초). 엔진은 곡선 도착을 누적 역산
/// Λ⁻¹(k+½)로 쏘므로 0→s ramp(D초)의 첫 도착은 √(D/s)로 늦을 수 있고, open-loop
/// 엔진은 도착 0이면 MetricBatch(heartbeat)도 없어 startup 라이브니스 워치독이 먼저
/// 터질 수 있다. 첫 양 stage(선두 target==0 run 다음)의 목표 T·길이 D에 대해, 가장 바쁜
/// 워커의 정수 몫 s ≥ ceil(T/N) ≥ 1 이므로 √(D/s) ≤ √(N·D/T), 또한 ≤ D
/// (stage 누적 s·D/2 ≥ 0.5). 반환 = `min(D, ceil(√(N·D/T)))`. N은 곡선을 나눠 갖는
/// 워커 수의 **상한**(클수록 grace가 길어 안전). VU 곡선(active-VU 샘플 매초)·고정
/// `target_rps`·closed-loop·전부 0 stage → 0.
pub(crate) fn curve_first_arrival_secs(p: &pb::Profile, n_workers: u32) -> u64 {
    if !p.vu_stages.is_empty() {
        return 0;
    }
    let Some(s) = p.stages.iter().find(|s| s.target != 0) else {
        return 0;
    };
    let d = u64::from(s.duration_seconds);
    if d == 0 {
        return 0;
    }
    let n = f64::from(n_workers.max(1));
    let bound = (n * d as f64 / f64::from(s.target)).sqrt().ceil() as u64;
    bound.min(d)
}

/// Effective startup grace: at least the CLI floor, but never below the run's
/// HTTP timeout + margin (a black-hole SUT emits its first error-metric only
/// after the timeout), plus any leading idle stages + the first-arrival delay of
/// a slow open-loop curve ramp. A request-targets run (`mix`) adds the first arrival
/// its plan already knows instead. Mirrors worker's 0→30 fallback.
pub(crate) fn startup_grace_eff(
    p: &pb::Profile,
    startup_floor: std::time::Duration,
    n_workers: u32,
    mix: Option<&MixPlan>,
) -> std::time::Duration {
    let http_to = if p.http_timeout_seconds == 0 {
        30
    } else {
        p.http_timeout_seconds
    } as u64;
    let floor = startup_floor.max(std::time::Duration::from_secs(http_to + STARTUP_MARGIN));
    let first_load = match mix {
        Some(mix) => mix.first_arrival_seconds,
        None => leading_idle_secs(p) + curve_first_arrival_secs(p, n_workers),
    };
    floor + std::time::Duration::from_secs(first_load)
}

/// open-loop에서 시나리오 think를 무시할 때만, 워커-전송 YAML에서 think를 제거한다.
/// 무-think·apply·closed는 원본 clone(파싱조차 안 함). 라운드트립 속성
/// (`from_yaml(to_yaml(s)) == s`, engine `scenario.rs` 테스트)이 안전 담보 — 워커가
/// 어차피 재파싱하므로 리포맷/주석 손실은 실행에 무의미. 저장 스냅샷은 원본을 쓴다.
fn maybe_strip_think(yaml: &str, profile: &Profile) -> String {
    if !(profile.is_open_loop() && !profile.apply_scenario_think_time) {
        return yaml.to_string();
    }
    let mut sc = match Scenario::from_yaml(yaml) {
        Ok(s) => s,
        // 파싱 실패는 생성 시 검증에서 이미 걸렸을 것 — 방어적으로 원본 유지.
        Err(_) => return yaml.to_string(),
    };
    if strip_scenario_think(&mut sc) {
        sc.to_yaml().unwrap_or_else(|_| yaml.to_string())
    } else {
        yaml.to_string()
    }
}

/// 루트 default + 모든 스텝 think를 None으로. 하나라도 바꿨으면 true.
/// 단, 조건 반복(`while` + keep_think) 본문의 스텝은 think를 지우지 않고(루트 기본값으로 채워)
/// 남긴다 — 폴링 대기 간격이 사라지면 대기 서버를 두드리게 된다.
fn strip_scenario_think(sc: &mut Scenario) -> bool {
    let root_default = sc.default_think_time.take();
    let mut changed = root_default.is_some();
    if let Some(setup) = sc.setup.as_mut()
        && strip_steps_think(&mut setup.steps, root_default.as_ref(), false)
    {
        changed = true;
    }
    if strip_steps_think(&mut sc.steps, root_default.as_ref(), false) {
        changed = true;
    }
    changed
}

fn strip_steps_think(steps: &mut [Step], root_default: Option<&ThinkTime>, keep: bool) -> bool {
    let mut changed = false;
    for step in steps.iter_mut() {
        match step {
            Step::Http(h) => {
                if keep {
                    if h.think_time.is_none()
                        && let Some(d) = root_default
                    {
                        h.think_time = Some(*d);
                        changed = true;
                    }
                } else if h.think_time.take().is_some() {
                    changed = true;
                }
            }
            Step::Loop(l) => {
                let k = keep || l.keeps_think();
                if strip_steps_think(&mut l.do_, root_default, k) {
                    changed = true;
                }
            }
            Step::If(i) => {
                if strip_steps_think(&mut i.then_, root_default, keep) {
                    changed = true;
                }
                for e in &mut i.elif {
                    if strip_steps_think(&mut e.then_, root_default, keep) {
                        changed = true;
                    }
                }
                if strip_steps_think(&mut i.else_, root_default, keep) {
                    changed = true;
                }
            }
            Step::Parallel(p) => {
                // 엔진은 parallel 분기에 시나리오 기본 think를 적용하지 않는다 — 복사 금지.
                for b in &mut p.branches {
                    if strip_steps_think(&mut b.steps, None, keep) {
                        changed = true;
                    }
                }
            }
            Step::Mix(m) => {
                // 흐름은 차례로 도는 본 스텝이라 시나리오 기본 think가 그대로 적용된다.
                for f in &mut m.flows {
                    if strip_steps_think(&mut f.steps, root_default, keep) {
                        changed = true;
                    }
                }
            }
        }
    }
    changed
}

/// `build_launch`가 만든 배정과 시작 값. `begin_load`가 소비한다.
struct Launch {
    assignment: crate::grpc::coordinator::PendingAssignment,
    /// 풀이 아닐 때 fan-out 워커 수(풀이면 예약한 워커 수가 대신 쓰인다).
    n: u32,
    total_vus: u32,
    startup_grace: std::time::Duration,
    /// 부하가 걸리는 초(부하기에 보내는 profile에서 한 번 계산한다).
    run_seconds: u64,
    backstop_total: std::time::Duration,
    /// 준비를 부하 전에 컨트롤러가 실행하는 run이면 그 재료. `spawn_run`이 꺼내 쓴다.
    setup: Option<SetupInputs>,
}

/// 부하 전에 실행할 준비의 재료. 값을 담고 있어 `Debug`가 없다.
struct SetupInputs {
    share: SetupShare,
    /// `setup`이 그대로 있고 think는 부하기에 보내는 것과 같게 처리한 시나리오.
    scenario: Arc<Scenario>,
    /// 준비 스텝이 쓰는 데이터 — 부하기에는 보내지 않는다.
    prep: Vec<(DataBinding, datasets::DatasetMeta)>,
    /// 나머지 바인딩의 고정값.
    literals: BTreeMap<String, String>,
    /// 준비를 실행할 횟수(1 이상).
    count: u32,
}

type ReservedWorkers = Vec<(String, crate::grpc::coordinator::WorkerTx)>;

/// `reserve_workers`의 결과. 풀이면 예약한 워커와(용량 배분 경로만) 워커별 몫.
enum Reserved {
    NotPool,
    Pool {
        workers: ReservedWorkers,
        counts: Option<Vec<(u32, u32)>>,
    },
}

impl Reserved {
    /// 예약한 부하기(풀이 아니면 빈 목록).
    fn workers(&self) -> &[(String, crate::grpc::coordinator::WorkerTx)] {
        match self {
            Reserved::NotPool => &[],
            Reserved::Pool { workers, .. } => workers,
        }
    }
}

/// 검증된 run을 발사: insert → 배정 만들기 → 부하기 예약 → enqueue → dispatch.
/// `setup_share` run은 예약까지만 하고 `pending`인 행을 돌려준다 — 준비와 부하 시작은
/// 백그라운드(`spawn_prepare`)가 한다.
/// 배정 만들기·풀 사전 실패·배정 실패·dispatch 실패(생성 실패)는 `fail_run_start` 하나를 지난다: 코디네이터 항목을
/// 정리하고 활성 run만 failed로 마크한 뒤 Err, 행이 이미 aborted면 그 행을 Ok로 돌려준다. REST `create`(권위 게이트 통과 후 호출)와 스케줄러
/// 루프(34b)가 공유한다. `validated`는 부르는 쪽의 검사 결과(dataset meta — TOCTOU 회피
/// 재사용, 요청별 목표 계산 결과).
pub(crate) async fn spawn_run(
    state: &AppState,
    scenario: &scenarios::ScenarioRow,
    profile: &Profile,
    validated: ValidatedRun,
    env: &std::collections::HashMap<String, String>,
    force: bool,
    label: Option<&str>,
) -> Result<runs::RunRow, ApiError> {
    let ValidatedRun { metas, mix } = validated;
    if profile.request_mix.is_some() != mix.is_some() {
        return Err(ApiError::Internal(anyhow::anyhow!(
            "request_mix 검사 결과가 설정과 맞지 않습니다"
        )));
    }
    let mix = mix.as_deref();
    // L3/L4/L5: pool capacity precheck (before any DB insert → 409 leaves no run row, R3).
    // Covers closed-loop, open-loop (fixed+curve), AND closed-loop VU curve.
    // Empty pool (idle 0) is NOT a 409 — falls through to existing empty-pool 400 below.
    if state.coord.is_pool_mode() && !force {
        let cap = state
            .coord
            .pool_achievable_capacity(profile.pool_worker_cap(mix))
            .await;
        let demand = profile.concurrency_demand();
        if cap.idle > 0 && demand > cap.achievable {
            return Err(ApiError::ConflictJson(serde_json::json!({
                "achievable_vus": cap.achievable,
                "requested_vus": demand,
                "worker_count": cap.counted,
            })));
        }
    }

    // 시나리오를 한 번 읽는다(본문 검사 줄이 있으면 옛 부하기를 막는다 — `build_launch`). 저장 검증을
    // 지난 시나리오라 실패하지 않지만, 실패하면 run 행을 만들기 전에 400.
    let parsed = Scenario::from_yaml(&scenario.yaml).map_err(ApiError::Scenario)?;

    // env is already map<string,string> (rejected at the API boundary otherwise).
    // Serialize back to a JSON object for storage; clone the map for the proto.
    let env_value = serde_json::to_value(env).expect("env map serializes to a JSON object");
    // 실패 응답 칸: 지금의 상한 두 값과 칸을 고른 본 스텝을 run 행에 고정한다(바뀐 설정은 다음 run부터).
    let failure_fields = crate::failure_fields::snapshot_of(
        &parsed,
        state.settings.failure_field_max_values(),
        state.settings.failure_field_max_chars(),
    )
    .map(Arc::new);
    let snapshot_json = failure_fields.as_deref().map(|s| s.to_json());
    let mix_json = mix.map(crate::request_mix::snapshot_json);
    let row = runs::insert_run(
        &state.db,
        runs::NewRun {
            scenario_id: &scenario.id,
            scenario_yaml: &scenario.yaml,
            profile,
            env: &env_value,
            label,
            failure_fields_snapshot: snapshot_json.as_deref(),
            request_mix_snapshot: mix_json.as_deref(),
        },
    )
    .await?;
    let mut launch = match build_launch(
        state,
        &scenario.yaml,
        &parsed,
        profile,
        metas,
        mix,
        env,
        &row.id,
        failure_fields,
    ) {
        Ok(l) => l,
        Err(err) => {
            return fail_run_start(
                &state.coord,
                &state.db,
                &row.id,
                SETUP_INTERNAL_ERROR_MSG,
                err,
                StartFailedAt::BeforeEnqueue,
            )
            .await;
        }
    };
    if launch.setup.is_none() {
        start_jennifer(state, &row.id, profile, &launch);
    }
    let reserved = match reserve_workers(state, &row.id, profile, mix, &launch, force).await {
        Ok(r) => r,
        Err((msg, err)) => {
            return fail_run_start(
                &state.coord,
                &state.db,
                &row.id,
                &msg,
                err,
                StartFailedAt::BeforeEnqueue,
            )
            .await;
        }
    };
    let Some(setup) = launch.setup.take() else {
        return begin_load(state, row, launch, reserved, None).await;
    };
    let guard = Arc::new(state.coord.setup_begin(&row.id, setup.count));
    if let Some(done) = row_if_no_longer_pending(state, &row.id, reserved.workers()).await? {
        return Ok(done);
    }
    spawn_prepare(
        state.clone(),
        SetupJob {
            row: row.clone(),
            launch,
            reserved,
            profile: profile.clone(),
            setup,
            guard,
            enqueued: Arc::new(AtomicBool::new(false)),
            progress: Arc::default(),
        },
    );
    Ok(row)
}

/// 백그라운드 준비 하나.
struct SetupJob {
    row: runs::RunRow,
    launch: Launch,
    reserved: Reserved,
    profile: Profile,
    setup: SetupInputs,
    /// 바깥 태스크도 하나 쥔다 — 안쪽이 패닉해도 정리가 끝난 뒤에야 버려진다.
    guard: Arc<SetupGuard>,
    /// `begin_load`에 들어갔다: 이 뒤의 정리는 예약만 푸는 것으로 모자란다.
    enqueued: Arc<AtomicBool>,
    /// 안쪽이 패닉해도 바깥 태스크가 준비 결과 행을 쓸 수 있게 나눠 쥔다.
    progress: Arc<SetupProgress>,
}

/// 준비 작업과 그것을 지켜보는 바깥 태스크가 함께 쥐는 몫.
#[derive(Default)]
struct SetupProgress {
    /// 준비 실행 계획 — 그때까지의 스텝 통계를 쥔 실행기가 들어 있다.
    plan: std::sync::OnceLock<Arc<SetupPlan>>,
    /// 시작한 준비 실행 수.
    started: AtomicU32,
    /// 성공한 준비 실행 수.
    ok: AtomicU32,
    /// 준비 결과 행 쓰기를 마쳤다(쓰기 오류여도).
    saved: AtomicBool,
}

impl SetupProgress {
    /// 준비 결과 행을 쓰고 표시한다. 오류는 로그만 남긴다.
    async fn save(&self, db: &crate::store::Db, run_id: &str, summary: &SetupSummary) {
        if let Err(e) = save_stats(db, run_id, summary).await {
            tracing::warn!(%run_id, kind = sqlx_error_kind(&e), "setup stats write failed");
        }
        self.saved.store(true, Ordering::SeqCst);
    }

    /// 아직 결과 행을 쓰지 않았으면 그때까지 모은 것(성공 수·스텝 통계)으로 쓴다. 실패가 나면
    /// `execute`가 곧바로 끝나 `save`가 쓰므로 여기서 실패는 늘 0이고, 시작했지만 성공하지 못한
    /// 실행은 작업과 함께 버려졌으니 중단으로 센다.
    async fn save_collected(&self, db: &crate::store::Db, run_id: &str) {
        if self.saved.load(Ordering::SeqCst) {
            return;
        }
        let ok = self.ok.load(Ordering::SeqCst);
        let summary = SetupSummary {
            end: SetupEnd::Cancelled,
            ok,
            failed: 0,
            interrupted: self.started.load(Ordering::SeqCst).saturating_sub(ok),
            step_stats: self
                .plan
                .get()
                .map(|p| p.runner.take_step_stats())
                .unwrap_or_default(),
        };
        self.save(db, run_id, &summary).await;
    }
}

/// 준비 작업을 띄우고 지켜본다. 안쪽이 패닉하면 부하기를 풀고 run을 실패로 끝낸다.
fn spawn_prepare(state: AppState, job: SetupJob) {
    let run_id = job.row.id.clone();
    let guard = job.guard.clone();
    let enqueued = job.enqueued.clone();
    let progress = job.progress.clone();
    // 예약 목록 사본이 송신자를 쥐므로 부하기 스트림은 `begin_load`가 끝날 때까지 열려 있다.
    let held = job.reserved.workers().to_vec();
    tokio::spawn(async move {
        let work = tokio::spawn(prepare_then_load(state.clone(), job));
        watch_setup(&state, &run_id, work, &held, &enqueued, &progress).await;
        drop(guard);
    });
}

/// 준비 작업 `work`가 끝나기를 기다린다. 끝까지 못 갔으면 부하기를 풀고, 패닉이었으면 준비 결과
/// 행을 남기고 run을 실패로 끝낸다. 취소는 런타임이 내려갈 때만 생긴다 — 행은 건드리지 않는다.
async fn watch_setup(
    state: &AppState,
    run_id: &str,
    work: tokio::task::JoinHandle<()>,
    held: &[(String, crate::grpc::coordinator::WorkerTx)],
    enqueued: &AtomicBool,
    progress: &SetupProgress,
) {
    let Err(e) = work.await else {
        return;
    };
    let panicked = e.is_panic();
    if panicked {
        // JoinError에는 패닉 글이 들어 있을 수 있어 싣지 않는다.
        tracing::error!(%run_id, "setup task panicked");
        // 다른 실패 길처럼 통계 → 예약 풀기 → 행 순서.
        progress.save_collected(&state.db, run_id).await;
    }
    if enqueued.load(Ordering::SeqCst) {
        state.coord.cancel_dispatch_and_release(run_id, held).await;
    } else {
        state.coord.release_pool_reservation(run_id, held).await;
    }
    if !panicked {
        return;
    }
    if let Err(e) = runs::mark_failed_if_active(&state.db, run_id, SETUP_INTERNAL_ERROR_MSG).await {
        tracing::warn!(%run_id, kind = sqlx_error_kind(&e), "run could not be marked failed after setup panic");
    }
}

/// 준비를 실행하고, 성공하면 그 결과로 부하를 시작한다.
///
/// `begin_load`를 부르지 않고 끝나는 길은 모두 예약 풀기 → `mark_saved` → (이 코드가 정할
/// 때만) 행 상태 순서다. 중단 토큰이 켜져 끝날 때는 행을 건드리지 않는다.
async fn prepare_then_load(state: AppState, job: SetupJob) {
    let SetupJob {
        row,
        mut launch,
        reserved,
        profile,
        setup,
        guard,
        enqueued,
        progress,
    } = job;
    let run_id = row.id.clone();
    let token = guard.cancel_token();
    let plan = setup_plan(&state.db, &launch.assignment, setup);
    let (summary, left) = match plan {
        Ok(plan) => {
            let plan = Arc::new(plan);
            let _ = progress.plan.set(plan.clone());
            #[cfg(test)]
            state
                .coord
                .run_setup_test_hook(crate::grpc::coordinator::SetupHookAt::BeforeSetupRun)
                .await;
            let on_done = || {
                progress.ok.fetch_add(1, Ordering::SeqCst);
                #[cfg(test)]
                state
                    .coord
                    .run_setup_test_hook_sync(crate::grpc::coordinator::SetupHookAt::SetupRunDone);
            };
            let on_start = || {
                progress.started.fetch_add(1, Ordering::SeqCst);
            };
            let (summary, left) =
                run_setup(&plan, &guard, reserved.workers(), on_start, on_done).await;
            progress.save(&state.db, &run_id, &summary).await;
            (summary, left)
        }
        Err(_) => {
            // 오류 글에 시나리오 조각이 들어 있을 수 있어 싣지 않는다.
            tracing::error!(%run_id, "setup plan could not be built");
            // 준비를 시작하지 못했다: 성공·실패·중단 모두 0인 결과 행.
            progress.save_collected(&state.db, &run_id).await;
            state
                .coord
                .release_pool_reservation(&run_id, reserved.workers())
                .await;
            guard.mark_saved();
            if !token.is_cancelled() {
                fail_after_setup(&state, &run_id, SETUP_INTERNAL_ERROR_MSG).await;
            }
            return;
        }
    };
    let outcome = match (left, summary.end) {
        (Some(name), _) => Err(worker_left_message(&name)),
        (None, SetupEnd::Failed(text)) => Err(text),
        (None, SetupEnd::Ready(bundles)) if !bundles.is_empty() => {
            match state
                .coord
                .lost_reservation(&run_id, reserved.workers())
                .await
            {
                Some(name) => Err(worker_left_message(&name)),
                None => Ok(bundles),
            }
        }
        (None, SetupEnd::Ready(_) | SetupEnd::Cancelled) => {
            Err(SETUP_INTERNAL_ERROR_MSG.to_string())
        }
    };
    // 앱 종료는 부하기 채널도 닫는다 — 토큰을 맨 나중에 봐야 그것을 「빠짐」으로 적지 않는다.
    let cancelled = token.is_cancelled();
    let bundles = match outcome {
        Ok(bundles) if !cancelled => bundles,
        other => {
            state
                .coord
                .release_pool_reservation(&run_id, reserved.workers())
                .await;
            guard.mark_saved();
            if let (Err(reason), false) = (other, cancelled) {
                fail_after_setup(&state, &run_id, &reason).await;
            }
            return;
        }
    };
    start_jennifer(&state, &run_id, &profile, &launch);
    launch.assignment.setup_bundles = Some(bundles);
    #[cfg(test)]
    state
        .coord
        .run_setup_test_hook(crate::grpc::coordinator::SetupHookAt::BeforeEnqueue)
        .await;
    enqueued.store(true, Ordering::SeqCst);
    if begin_load(&state, row, launch, reserved, Some(&token))
        .await
        .is_err()
    {
        // 사유는 `begin_load`가 run의 message에 남겼다.
        tracing::warn!(%run_id, "load did not start after setup");
    }
    #[cfg(test)]
    state
        .coord
        .run_setup_test_hook(crate::grpc::coordinator::SetupHookAt::AfterBeginLoad)
        .await;
}

/// 준비 뒤의 실패로 run을 끝낸다. 응답할 곳이 없어 돌아오는 행·오류는 버린다.
async fn fail_after_setup(state: &AppState, run_id: &str, reason: &str) {
    let failed = fail_run_start(
        &state.coord,
        &state.db,
        run_id,
        reason,
        ApiError::Internal(anyhow::anyhow!("setup failed")),
        StartFailedAt::AfterSetup,
    )
    .await;
    if let Err(ApiError::Db(e)) = failed {
        tracing::warn!(%run_id, kind = sqlx_error_kind(&e), "run could not be marked failed after setup");
    }
}

fn worker_left_message(name: &str) -> String {
    let name = crate::grpc::coordinator::shortened_worker_id(name);
    format!("준비하는 동안 부하기 {name}이(가) 빠져 부하를 시작하지 않았습니다")
}

/// 준비를 실행하면서 예약한 부하기가 빠지는지 본다. 빠지면 준비를 끊고 그 이름을 함께 준다.
async fn run_setup(
    plan: &SetupPlan,
    guard: &SetupGuard,
    reserved: &[(String, crate::grpc::coordinator::WorkerTx)],
    on_start: impl Fn() + Send + Sync,
    on_done: impl Fn() + Send + Sync,
) -> (SetupSummary, Option<String>) {
    let cancel = guard.cancel_token().child_token();
    let running = setup_run::execute(plan, &cancel, on_start, || {
        guard.one_done();
        on_done();
    });
    tokio::pin!(running);
    tokio::select! {
        biased;
        summary = &mut running => (summary, None),
        name = first_closed(reserved) => {
            cancel.cancel();
            (running.await, Some(name))
        }
    }
}

/// 예약한 부하기 중 먼저 채널이 닫히는 것의 이름. 예약이 없으면 끝나지 않는다.
async fn first_closed(reserved: &[(String, crate::grpc::coordinator::WorkerTx)]) -> String {
    if reserved.is_empty() {
        return std::future::pending().await;
    }
    let waits = reserved.iter().map(|(id, tx)| {
        Box::pin(async move {
            tx.closed().await;
            id.clone()
        })
    });
    futures::future::select_all(waits).await.0
}

/// 준비 실행 계획. 요청 제한 시간·연결 제한 시간·응답 시간 기준은 부하기가 배정을 읽는 규칙과 같다.
fn setup_plan(
    db: &crate::store::Db,
    assignment: &crate::grpc::coordinator::PendingAssignment,
    setup: SetupInputs,
) -> Result<SetupPlan, serde_json::Error> {
    let SetupInputs {
        share,
        scenario,
        prep,
        literals,
        count,
    } = setup;
    let p = &assignment.profile;
    let http_timeout = std::time::Duration::from_secs(match p.http_timeout_seconds {
        0 => 30,
        s => u64::from(s),
    });
    let connect_timeout = p
        .connect_timeout_seconds
        .filter(|s| *s > 0)
        .map(|s| std::time::Duration::from_secs(u64::from(s)));
    let basis = match p.latency_basis {
        1 => handicap_engine::LatencyBasis::Body,
        _ => handicap_engine::LatencyBasis::Header,
    };
    let prep_vars: Vec<String> = prep
        .iter()
        .flat_map(|(b, _)| b.mappings.iter())
        .map(|m| match m {
            Mapping::Column { var, .. } | Mapping::Literal { var, .. } => var.clone(),
        })
        .collect();
    let keep = handicap_engine::names_kept_for_main(&scenario, &prep_vars)?;
    let step_names = scenario
        .setup_steps()
        .iter()
        .filter_map(|s| match s {
            Step::Http(h) => Some((h.id.clone(), h.name.clone())),
            _ => None,
        })
        .collect();
    let env = assignment
        .env
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    Ok(SetupPlan {
        runner: handicap_engine::SetupRunner::new(
            scenario,
            env,
            http_timeout,
            connect_timeout,
            basis,
        ),
        share,
        count,
        keep,
        literals,
        db: db.clone(),
        prep: prep
            .into_iter()
            .map(|(b, meta)| PrepSource {
                dataset_id: b.dataset_id,
                mappings: b.mappings,
                row_count: meta.row_count.max(0) as u64,
            })
            .collect(),
        step_names,
        cookies_max_count: setup_run::BUNDLE_COOKIES_MAX_COUNT,
        cookies_max: setup_run::BUNDLE_COOKIES_MAX_BYTES,
        bundle_max: setup_run::BUNDLE_MAX_BYTES,
        total_max: setup_run::BUNDLES_TOTAL_MAX_BYTES,
    })
}

/// 수집 작업의 수명 상한. 길이는 `Launch.run_seconds`다(요청별 목표는 `duration_seconds`가 0).
fn jennifer_lifetime_cap(
    launch: &Launch,
    profile: &Profile,
    startup_grace_s: u64,
    backstop_grace_s: u64,
) -> std::time::Duration {
    crate::jennifer::collector::lifetime_cap(
        launch.run_seconds,
        profile.http_timeout_seconds,
        startup_grace_s,
        backstop_grace_s,
    )
}

/// Jennifer 연결 설정이 있으면 수집 작업을 띄운다(없으면 아무 일 없음).
fn start_jennifer(state: &AppState, run_id: &str, profile: &Profile, launch: &Launch) {
    if let Some(cfg) = &profile.jennifer {
        crate::jennifer::collector::start(crate::jennifer::collector::StartArgs {
            db: state.db.clone(),
            run_id: run_id.to_string(),
            config: cfg.clone(),
            workers_local: state.dispatcher.workers_local() && !state.coord.is_pool_mode(),
            lifetime_cap: jennifer_lifetime_cap(
                launch,
                profile,
                state.settings.run_startup_grace_seconds(),
                state.settings.run_backstop_grace_seconds(),
            ),
        });
    }
}

/// 준비를 나눠 쓰는 run이면 (방식, 부하기에 보낼 것과 같은 think 처리를 한 시나리오).
/// 키가 없으면 시나리오를 읽지 않는다. 준비 스텝이 없으면 `None`.
fn shared_setup_of(
    worker_yaml: &str,
    profile: &Profile,
) -> Result<Option<(SetupShare, Scenario)>, ApiError> {
    let Some(share) = SetupShare::of(profile) else {
        return Ok(None);
    };
    let scenario = Scenario::from_yaml(worker_yaml).map_err(|_| setup_internal_error())?;
    Ok((!scenario.setup_steps().is_empty()).then_some((share, scenario)))
}

/// 시나리오 내용이 섞이지 않는 고정 글의 500.
fn setup_internal_error() -> ApiError {
    ApiError::Internal(anyhow::anyhow!(SETUP_INTERNAL_ERROR_MSG))
}

/// 배정과 그 시작 값(워커 수·총 VU·기한)을 한 번에 만든다. DB·잠금을 만지지 않는다.
/// 준비를 나눠 쓰는 run이면 준비 스텝과 그 데이터를 배정에서 빼 `Launch.setup`에 담는다 —
/// 시나리오를 읽거나 다시 쓰지 못하면 준비가 든 원본을 보내지 않고 오류다(그 밖의 run은 늘 `Ok`).
/// `parsed`는 `scenario_yaml`을 읽은 것 — 부하기로 가는 스텝에 본문 검사 줄이 있는지 정한다.
// 인자가 많은 까닭: run 행에 적는 실패 응답 칸 스냅샷과 배정에 싣는 것은 같은 값이어야 해서 호출처가
// 한 번 만들어 넘긴다 — 안에서 설정을 다시 읽으면 그 사이 설정 PUT과 어긋날 수 있다.
#[allow(clippy::too_many_arguments)]
fn build_launch(
    state: &AppState,
    scenario_yaml: &str,
    parsed: &Scenario,
    profile: &Profile,
    metas: Vec<datasets::DatasetMeta>,
    mix: Option<&MixPlan>,
    env: &std::collections::HashMap<String, String>,
    run_id: &str,
    failure_fields: Option<Arc<crate::failure_fields::FailureFieldsSnapshot>>,
) -> Result<Launch, ApiError> {
    // open-loop think 무시(§B21 ②): 워커-전송 복사본에서만 think strip. 스냅샷
    // (runs::insert(&scenario.yaml))은 원본 유지 — 리포트 스텝 라벨·retry drift 정본.
    let mut worker_yaml = maybe_strip_think(scenario_yaml, profile);
    let shared = shared_setup_of(&worker_yaml, profile)?;
    // 준비를 컨트롤러가 나눠 실행하면 준비 스텝은 부하기로 가지 않는다 — 그 본문 줄은 세지 않는다.
    let checks_body = handicap_engine::steps_have_body_checks(&parsed.steps)
        || (shared.is_none() && handicap_engine::steps_have_body_checks(parsed.setup_steps()));
    // 응답 글자 인코딩(본문 검사 줄 또는 `response_charset`)도 같은 규칙으로 준비 스텝을 센다.
    let decodes_charset = handicap_engine::steps_need_charset(&parsed.steps)
        || (shared.is_none() && handicap_engine::steps_need_charset(parsed.setup_steps()));
    let bindings = profile.data_bindings();
    let is_prep = match &shared {
        Some((_, scenario)) => prep_bindings(scenario, &bindings),
        None => vec![false; bindings.len()],
    };
    if let Some((_, scenario)) = &shared {
        let mut main_only = scenario.clone();
        main_only.setup = None;
        worker_yaml = main_only.to_yaml().map_err(|_| setup_internal_error())?;
    }
    // Resolve each binding for the workers (spec §4/§7): proto policy, a
    // deterministic seed folded from the run id, and the sliced row count.
    // Reuses the metas validate_run_config already fetched — no second DB call.
    // `data_bindings()` and `metas` are in lockstep order (the accessor
    // is the single source of order — validate iterated it identically), so the
    // zip aligns each binding with its own meta.
    let seed = fold_seed(run_id);
    let (prep, sent): (Vec<_>, Vec<_>) = bindings
        .iter()
        .zip(metas)
        .zip(is_prep)
        .partition(|(_, prep)| *prep);
    let data_bindings: Vec<crate::grpc::coordinator::PendingDataBinding> = sent
        .iter()
        .map(|((b, meta), _)| {
            let (policy, row_count) = match b.policy {
                BindingPolicy::PerVu => {
                    // closed-loop: one row per VU; open-loop: one row per slot
                    // (max_in_flight); vu-curve: one row per max(stage.target).
                    let slot_count = if profile.is_vu_curve() {
                        u64::from(profile.vu_curve_max())
                    } else if profile.is_open_loop() {
                        profile.max_in_flight.unwrap_or(0) as u64
                    } else {
                        profile.vus as u64
                    };
                    (
                        handicap_proto::v1::data_binding::Policy::PerVu,
                        slot_count.min(meta.row_count as u64),
                    )
                }
                BindingPolicy::IterSequential => (
                    handicap_proto::v1::data_binding::Policy::IterSequential,
                    meta.row_count as u64,
                ),
                BindingPolicy::IterRandom => (
                    handicap_proto::v1::data_binding::Policy::IterRandom,
                    meta.row_count as u64,
                ),
                // unique stores the TOTAL row count; assignment_for partitions it
                // into per-worker disjoint slices at register time (Task 5).
                BindingPolicy::Unique => (
                    handicap_proto::v1::data_binding::Policy::Unique,
                    meta.row_count as u64,
                ),
            };
            crate::grpc::coordinator::PendingDataBinding {
                dataset_id: b.dataset_id.clone(),
                policy,
                seed,
                mappings: b.mappings.clone(),
                row_count,
            }
        })
        .collect();

    // Enqueue the assignment so the coordinator can hand shards to N workers.
    let assignment = crate::grpc::coordinator::PendingAssignment {
        scenario_yaml: worker_yaml,
        profile: crate::grpc::profile::to_proto_profile(profile, mix),
        env: env.clone(),
        data_bindings,
        stair: profile.stair.clone(),
        setup_bundles: None,
        checks_body,
        decodes_charset,
        failure_fields,
        has_mix: handicap_engine::mix::main_mix(&parsed.steps).is_some(),
    };
    // Per-run liveness grace (G1a), computed from the proto Profile. startup-A =
    // floor (CLI ?? 90s) raised to HTTP-timeout + margin + leading idle;
    // backstop-B = engine run duration + CLI grace (?? 120s).
    let startup_floor = std::time::Duration::from_secs(state.settings.run_startup_grace_seconds());
    let backstop_grace =
        std::time::Duration::from_secs(state.settings.run_backstop_grace_seconds());
    // N = 곡선을 나눠 갖는 워커 수의 상한 (풀: 예약 ≤ pool_worker_cap, 비-풀: fan-out N).
    let n = if state.coord.is_pool_mode() {
        profile.pool_worker_cap(mix)
    } else {
        fanout_worker_count(profile, state.settings.worker_capacity_vus())
    };
    let startup_grace = startup_grace_eff(&assignment.profile, startup_floor, n, mix);
    let run_seconds = handicap_proto::run_duration_secs(&assignment.profile);
    let backstop_total = std::time::Duration::from_secs(run_seconds) + backstop_grace;
    // curve의 total_vus = max(stage.target); open-loop의 total_vus = max_in_flight(슬롯 풀).
    // profile.vus(=0)를 넘기면 register의 shard_split(0,…)이 vu_count=0을 만들어 §5 와이어
    // 약속과 모순 (spec §3.3). validate가 open-loop max_in_flight=Some 보장 → unwrap_or는 방어.
    let total_vus = if profile.is_vu_curve() {
        profile.vu_curve_max()
    } else if profile.is_open_loop() {
        profile.max_in_flight.unwrap_or(1)
    } else {
        profile.vus
    };
    let setup = shared.map(|(share, scenario)| {
        let rows: Vec<u64> = prep
            .iter()
            .map(|((_, meta), _)| meta.row_count.max(0) as u64)
            .collect();
        SetupInputs {
            share,
            scenario: Arc::new(scenario),
            count: setup_run_count(share, &rows, total_vus),
            literals: sent
                .iter()
                .flat_map(|((b, _), _)| b.mappings.iter())
                .filter_map(|m| match m {
                    Mapping::Literal { var, value } => Some((var.clone(), value.clone())),
                    Mapping::Column { .. } => None,
                })
                .collect(),
            prep: prep
                .into_iter()
                .map(|((b, meta), _)| ((*b).clone(), meta))
                .collect(),
        }
    });
    Ok(Launch {
        assignment,
        n,
        total_vus,
        startup_grace,
        run_seconds,
        backstop_total,
        setup,
    })
}

/// Pool mode: use the always-on worker pool instead of spawning new workers.
/// L3/L4/L5: fork by mode — closed-loop, open-loop (fixed+curve), AND vu-curve non-force use
/// capacity-aware path (R2/R13); ?force uses legacy even-split (byte-identical L1).
/// 풀이 아니면 `NotPool`. 실패하면 자기가 잡은 예약을 먼저 풀고 `(사유, 오류)`를 돌려준다 —
/// `fail_run_start(… BeforeEnqueue)`는 부르는 쪽이 한 번.
async fn reserve_workers(
    state: &AppState,
    run_id: &str,
    profile: &Profile,
    mix: Option<&MixPlan>,
    launch: &Launch,
    force: bool,
) -> Result<Reserved, (String, ApiError)> {
    if !state.coord.is_pool_mode() {
        return Ok(Reserved::NotPool);
    }
    let (workers, counts) = if !force {
        // Capacity-aware path (R2/R13): worker_cap limits worker count, slot_total is
        // the concurrency demand (max_in_flight for open-loop, vus for closed-loop).
        match state
            .coord
            .reserve_idle_pool_capacity(
                run_id,
                profile.pool_worker_cap(mix),
                profile.concurrency_demand(),
            )
            .await
        {
            crate::grpc::coordinator::PoolReservation::Reserved { workers, counts } => {
                (workers, Some(counts))
            }
            crate::grpc::coordinator::PoolReservation::Insufficient { achievable } => {
                // 사전 검사 뒤 풀이 줄어든 드문 경합.
                let msg = format!(
                    "풀 용량 부족 (가용 {achievable} VU < 요청 {} VU)",
                    profile.concurrency_demand()
                );
                return Err((msg.clone(), ApiError::Internal(anyhow::anyhow!(msg))));
            }
        }
    } else {
        // Legacy pool path: ?force (any mode) OR vu-curve (single-worker v1).
        // Even split via register's shard_split (precomputed None) = byte-identical L1.
        let n_cap: usize = if profile.is_vu_curve() {
            profile.vu_curve_max() as usize // R6: force curve fans out (even-split), was 1
        } else if profile.is_open_loop() {
            profile.pool_worker_cap(mix) as usize
        } else {
            profile.vus as usize
        };
        (state.coord.reserve_idle_pool(run_id, n_cap).await, None)
    };
    let n_pool = workers.len() as u32;
    if n_pool == 0 {
        // empty pool → existing 400 (idle 0).
        let msg = "연결된 LAN 워커가 없습니다 — 워커를 1대 이상 띄우세요".to_string();
        return Err((msg.clone(), ApiError::BadRequest(msg)));
    }
    // R14: unique floor — reject before enqueue. Release reservation first so workers return to idle without reconnecting.
    if let Some((rows, n)) = pool_unique_floor_violation(&launch.assignment, n_pool) {
        let msg =
            format!("unique 데이터셋 행 수가 풀 워커 수보다 적습니다: rows={rows} < workers={n}");
        state.coord.release_pool_reservation(run_id, &workers).await;
        return Err((msg.clone(), ApiError::BadRequest(msg)));
    }
    let needs = RunNeeds {
        shares_setup: launch.setup.is_some(),
        checks_body: launch.assignment.checks_body,
        decodes_charset: launch.assignment.decodes_charset,
        failure_fields: launch.assignment.failure_fields.is_some(),
        mix: launch.assignment.has_mix || profile.request_mix.is_some(),
    };
    let wire = &launch.assignment.profile;
    if let Some(msg) = pool_old_worker_violation(&state.coord, profile, wire, needs, &workers).await
    {
        state.coord.release_pool_reservation(run_id, &workers).await;
        return Err((msg.clone(), ApiError::BadRequest(msg)));
    }
    Ok(Reserved::Pool { workers, counts })
}

/// `enqueue` → 그 사이 중단 확인 → 풀 배정 또는 워커 dispatch. 풀이면 `enqueue`의 워커 수는
/// 예약한 워커 수, 아니면 fan-out 수 `launch.n`. `cancel`은 부하 전에 준비한 run의 중단 토큰이다.
async fn begin_load(
    state: &AppState,
    row: runs::RunRow,
    launch: Launch,
    reserved: Reserved,
    cancel: Option<&CancellationToken>,
) -> Result<runs::RunRow, ApiError> {
    let Launch {
        assignment,
        n,
        total_vus,
        startup_grace,
        run_seconds: _,
        backstop_total,
        setup: _,
    } = launch;
    match reserved {
        Reserved::Pool { workers, counts } => {
            state
                .coord
                .enqueue(
                    row.id.clone(),
                    assignment,
                    workers.len() as u32,
                    total_vus,
                    counts,
                    startup_grace,
                    backstop_total,
                )
                .await;
            if let Some(done) = stopped_before_work(state, &row, &workers, cancel).await? {
                return Ok(done);
            }
            if state
                .coord
                .assign_pool_workers(
                    &row.id,
                    workers,
                    pool_clock_max_age_ms(state.settings.pool_heartbeat_interval_seconds()),
                )
                .await
                .is_err()
            {
                return fail_pool_assignment(&state.coord, &state.db, &row.id).await;
            }
            return Ok(row);
        }
        Reserved::NotPool => {
            state
                .coord
                .enqueue(
                    row.id.clone(),
                    assignment,
                    n,
                    total_vus,
                    None,
                    startup_grace,
                    backstop_total,
                )
                .await;
            if let Some(done) = stopped_before_work(state, &row, &[], cancel).await? {
                return Ok(done);
            }
        }
    }

    // Dispatch N workers (subprocess: N children; K8s: 1 Job, Indexed in A3c).
    // Dispatch failure (missing worker binary, K8s Job creation denied, cluster
    // unreachable) is an authoritative run-start failure: tear down the enqueued
    // coordinator state, mark the run `failed` with the cause, and surface a 5xx
    // — instead of returning 201 and letting the 60s watchdog fail it anonymously
    // (codex eval, item 2). Failure goes through `fail_run_start`: an active run
    // becomes `failed` with the cause and the call returns 5xx; a run that was
    // already aborted is returned as it is.
    if let Err(e) = state.dispatcher.dispatch(&row.id, n).await {
        let message = format!("failed to dispatch workers: {e}");
        tracing::error!(run_id = %row.id, error = %e, "worker dispatch failed");
        return fail_run_start(
            &state.coord,
            &state.db,
            &row.id,
            &message,
            ApiError::Internal(anyhow::anyhow!(message.clone())),
            StartFailedAt::AfterEnqueue,
        )
        .await;
    }

    Ok(row)
}

pub async fn create(
    State(state): State<AppState>,
    // Query MUST precede Json (axum: body extractor must be last). (L3 R4.)
    axum::extract::Query(q): axum::extract::Query<ForceQuery>,
    Json(mut body): Json<CreateRunRequest>,
) -> Result<(StatusCode, Json<RunResponse>), ApiError> {
    let scenario = scenarios::get(&state.db, &body.scenario_id)
        .await?
        .ok_or(ApiError::NotFound)?;

    crate::stair::normalize_stair(&mut body.profile).map_err(ApiError::BadRequest)?;
    crate::steady::normalize_steady(&mut body.profile).map_err(ApiError::BadRequest)?;
    crate::connection_mode::fill_default(&mut body.profile);
    let setup = crate::setup_share::resolve_setup_share(
        &mut body.profile,
        &scenario.yaml,
        crate::setup_share::SetupGate::Enforce,
    )
    .map_err(ApiError::BadRequest)?;
    let validated_meta = validate_run_config_with(&state, &body.profile, &setup).await?;
    validate_step_criteria_targets(&body.profile, &scenario.yaml).map_err(ApiError::BadRequest)?;
    let validated = ValidatedRun {
        metas: validated_meta,
        mix: crate::request_mix::validate(&body.profile, &scenario.yaml).await?,
    };
    let label = normalize_label(body.label).map_err(ApiError::BadRequest)?;

    // 클라이언트가 끊으면 이 핸들러는 버려진다 — 따로 띄운 태스크라 run 시작은 끝까지 간다.
    let row = tokio::spawn(async move {
        spawn_run(
            &state,
            &scenario,
            &body.profile,
            validated,
            &body.env,
            q.force,
            label.as_deref(),
        )
        .await
    })
    .await
    .map_err(|_| ApiError::Internal(anyhow::anyhow!(RUN_START_INTERNAL_ERROR_MSG)))??;

    Ok((StatusCode::CREATED, Json(to_response(row, None))))
}

pub async fn get(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<RunResponse>, ApiError> {
    let row = runs::get(&state.db, &id).await?.ok_or(ApiError::NotFound)?;
    // 계단 아닌 run·끝난 run은 coordinator를 조회하지 않는다.
    let live = if row.status == RunStatus::Running && row.profile.stair.is_some() {
        state.coord.live_of(&id).await
    } else {
        None
    };
    let setup_live = if row.status == RunStatus::Running {
        crate::store::section::section_outcome_totals(
            &state.db,
            &id,
            handicap_engine::Section::Setup.as_str(),
        )
        .await?
        .map(|t| SetupLive {
            ok: t.ok.max(0) as u64,
            failed: t.failed.max(0) as u64,
            interrupted: t.interrupted.max(0) as u64,
            total: None,
        })
    } else if row.status == RunStatus::Pending {
        state
            .coord
            .setup_progress(&id)
            .map(|(done, total)| SetupLive {
                ok: u64::from(done),
                failed: 0,
                interrupted: 0,
                total: Some(total),
            })
    } else {
        None
    };
    let worker_health_live = if row.status == RunStatus::Running {
        crate::api::worker_health::live_for_run(&state, &id).await
    } else {
        None
    };
    let pending = reports_pending(
        &state,
        row.status,
        row.ended_at,
        &id,
        crate::store::now_ms(),
    )
    .await;
    let mut resp = to_response(row, None);
    resp.reports_pending = super::worker_refs::worker_refs(&state.db, &id, &pending).await;
    resp.worker_health_live = worker_health_live;
    resp.auto_stop_live = live;
    resp.setup_live = setup_live;
    Ok(Json(resp))
}

#[derive(Debug, serde::Deserialize)]
pub struct UpdateLabelRequest {
    #[serde(default)]
    pub label: Option<String>, // 키 부재·null 동일 = 라벨 제거 (spec §4.3)
}

/// 사후 편집(US4): `PUT /api/runs/{id}/label`. `normalize_label`을 create와
/// 공유(trim→빈=None, 200자 초과=400). 미존재 id는 404.
pub async fn update_label(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<UpdateLabelRequest>,
) -> Result<Json<RunResponse>, ApiError> {
    let label = normalize_label(body.label).map_err(ApiError::BadRequest)?;
    let row = runs::update_label(&state.db, &id, label.as_deref())
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(Json(to_response(row, None)))
}

/// `GET /api/runs/{id}/metrics` 응답 — 창 목록과, 실행 중이면 오른쪽 끝(`live_edge`).
#[derive(Debug, serde::Serialize)]
pub struct MetricsResponse {
    #[serde(flatten)]
    summary: crate::store::metrics::MetricSummary,
    #[serde(skip_serializing_if = "Option::is_none")]
    live_edge: Option<LiveEdgeJson>,
}

#[derive(Debug, serde::Serialize)]
struct LiveEdgeJson {
    complete_through: i64,
    shown_through: i64,
    caught_up: bool,
    late_workers: Vec<super::worker_refs::WorkerRef>,
}

pub async fn metrics(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<MetricsResponse>, ApiError> {
    // 404 if the run doesn't exist.
    let row = runs::get(&state.db, &id).await?.ok_or(ApiError::NotFound)?;
    // 끝을 먼저 찍고 그다음 행을 읽는다 — 그 사이 들어온 행이 진한 선에 덜 온 값으로 섞이지 않게.
    let edge = if row.status == RunStatus::Running {
        state
            .coord
            .live_edge(&id, crate::store::now_ms().div_euclid(1000))
            .await
    } else {
        None
    };
    let summary = crate::store::metrics::summary(&state.db, &id).await?;
    let live_edge = match edge {
        Some(e) => Some(LiveEdgeJson {
            late_workers: super::worker_refs::worker_refs(&state.db, &id, &e.late).await,
            complete_through: e.complete_through,
            shown_through: e.shown_through,
            caught_up: e.caught_up,
        }),
        None => None,
    };
    Ok(Json(MetricsResponse { summary, live_edge }))
}

/// Fetch a run's metrics and build its full report. Shared by the `report`
/// JSON handler, single-run export, and N-run comparison export. Returns
/// `NotFound` if the run id doesn't exist.
///
/// `basis: None` selects the default basis. For a run with `steady` whose steady
/// window exists the default is the steady report; otherwise (window empty) it is
/// the whole-run report. For a run without `steady` the argument is ignored and the
/// report has no `basis` block.
pub async fn build_report_for_run(
    db: &crate::store::Db,
    run_id: &str,
    basis: Option<crate::steady::Basis>,
    sample: Option<crate::sample::Sample>,
) -> Result<crate::report::ReportJson, ApiError> {
    build_report_for_run_with(db, run_id, basis, sample, BasisBlock::Attach).await
}

/// 리포트에 `latency_basis` 블록(스텝별 두 기준 통계를 위해 창 행을 한 번 더 읽는다)을 붙일지.
/// `Skip`이면 `latency_basis`가 `None`이다. `worker_health`는 `Attach`일 때만, `request_mix`는
/// `Attach`·`NameAndMix`일 때만 붙는다. 나머지 필드(판정 포함)는 네 값 모두 같다.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BasisBlock {
    Attach,
    /// 기준 이름만 붙인다 — 스텝별 통계를 위한 창 읽기는 하지 않는다.
    NameOnly,
    /// `NameOnly`에 `request_mix`를 더한다.
    NameAndMix,
    Skip,
}

/// `build_report_for_run`에 블록 붙임 여부를 고를 수 있게 한 것.
pub async fn build_report_for_run_with(
    db: &crate::store::Db,
    run_id: &str,
    basis: Option<crate::steady::Basis>,
    sample: Option<crate::sample::Sample>,
    block: BasisBlock,
) -> Result<crate::report::ReportJson, ApiError> {
    build_reports_for_run_with(db, run_id, basis, sample, block)
        .await
        .map(|(r, _)| r)
}

/// `build_report_for_run`과 같은 리포트(첫째)에 더해, `steady` 구간이 있는 run이면
/// 반대 기준의 리포트 전체(둘째)를 함께 돌려준다. 둘째는 반대 `?basis=`로 받은
/// 리포트와 JSON이 같다. `steady`가 없는 run은 둘째가 `None`이다.
pub async fn build_reports_for_run(
    db: &crate::store::Db,
    run_id: &str,
    basis: Option<crate::steady::Basis>,
    sample: Option<crate::sample::Sample>,
) -> Result<(crate::report::ReportJson, Option<crate::report::ReportJson>), ApiError> {
    build_reports_for_run_with(db, run_id, basis, sample, BasisBlock::Attach).await
}

/// `build_reports_for_run`에 블록 붙임 여부를 고를 수 있게 한 것.
pub async fn build_reports_for_run_with(
    db: &crate::store::Db,
    run_id: &str,
    basis: Option<crate::steady::Basis>,
    sample: Option<crate::sample::Sample>,
    block: BasisBlock,
) -> Result<(crate::report::ReportJson, Option<crate::report::ReportJson>), ApiError> {
    let row = runs::get(db, run_id).await?.ok_or(ApiError::NotFound)?;
    let (first, second, steady_range) =
        build_reports_from_row(db, &row, basis, sample, block).await?;
    match block {
        BasisBlock::Attach => {
            let (first, second) =
                attach_latency_basis(db, run_id, &row.profile, first, second, steady_range).await?;
            attach_worker_health(db, run_id, row.ended_at, steady_range, first, second).await
        }
        BasisBlock::NameOnly | BasisBlock::NameAndMix => {
            use crate::latency_basis::{LatencyBasis, LatencyBasisBlock};
            if !basis_block_wanted(db, run_id, &row.profile).await? {
                return Ok((first, second));
            }
            let named = |mut r: crate::report::ReportJson| {
                r.latency_basis = Some(LatencyBasisBlock {
                    selected: LatencyBasis::of(&row.profile),
                    steps: None,
                });
                r
            };
            Ok((named(first), second.map(named)))
        }
        BasisBlock::Skip => Ok((first, second)),
    }
}

/// 부하기 줄 판정의 기준점(가장 이른 메트릭 초)과 끝(run 끝 시각 ms → 초). 리포트와 초별 줄 조회가 같이 쓴다.
pub(crate) async fn worker_health_bounds(
    db: &crate::store::Db,
    run_id: &str,
    ended_at_ms: Option<i64>,
) -> Result<(Option<i64>, Option<i64>), ApiError> {
    let origin = crate::store::metrics::first_metric_second(db, run_id).await?;
    Ok((origin, ended_at_ms.map(|ms| ms.div_euclid(1000))))
}

/// 리포트(들)에 `worker_health`를 붙인다. 부하기 구성원 줄이 없는 옛 run은 아무것도 붙이지 않는다.
/// 한 번 판정해 두 리포트에 싣고, 유지 구간 기준 리포트(`basis.selected == Steady`)에만
/// `overloaded_seconds_in_window`를 싣는다(`steady_range`는 `run_metrics.ts_second`와 같은 unix 초 `[lo, hi)`).
/// 줄은 run 끝 시각(`ended_at` ms → 초) 뒤의 것을 읽지 않고, 기준점은 가장 이른 메트릭 초다.
async fn attach_worker_health(
    db: &crate::store::Db,
    run_id: &str,
    ended_at_ms: Option<i64>,
    steady_range: Option<(i64, i64)>,
    mut first: crate::report::ReportJson,
    mut second: Option<crate::report::ReportJson>,
) -> Result<(crate::report::ReportJson, Option<crate::report::ReportJson>), ApiError> {
    let workers = crate::store::worker_health::load_worker_rows(db, run_id).await?;
    if workers.is_empty() {
        return Ok((first, second));
    }
    let (origin, end_ts) = worker_health_bounds(db, run_id, ended_at_ms).await?;
    let Some(report) = crate::worker_health::build_report(workers, origin, end_ts, steady_range)
    else {
        return Ok((first, second));
    };
    // 창 안 과부하 초 수는 유지 구간 기준 리포트에만 싣는다.
    let for_report = |r: &crate::report::ReportJson,
                      mut report: crate::worker_health::WorkerHealthReport| {
        let steady = r
            .basis
            .as_ref()
            .is_some_and(|b| b.selected == crate::steady::Basis::Steady);
        if !steady {
            report.overloaded_seconds_in_window = None;
        }
        report
    };
    match second.as_mut() {
        Some(s) => {
            first.worker_health = Some(for_report(&first, report.clone()));
            s.worker_health = Some(for_report(s, report));
        }
        None => first.worker_health = Some(for_report(&first, report)),
    }
    Ok((first, second))
}

/// 리포트에 `latency_basis` 블록을 붙이는가 — 기준이 적히지 않았고 본문까지 행도 없으면(옛 run) 붙이지 않는다.
/// 기준이 적힌 run은 행을 읽지 않는다.
async fn basis_block_wanted(
    db: &crate::store::Db,
    run_id: &str,
    profile: &Profile,
) -> Result<bool, ApiError> {
    if profile.latency_basis.is_some() {
        return Ok(true);
    }
    Ok(crate::store::metrics::has_body_rows(db, run_id).await?)
}

/// 리포트(들)에 `latency_basis` 블록을 붙인다(R13·R14). 기준이 적히지 않았고 본문까지 행도 없으면
/// 아무것도 붙이지 않는다(옛 run). 스텝별 두 기준 통계는 모든 창 행에 본문까지 분포가 있을 때만,
/// 두 리포트의 구간(전체·유지)을 한 번의 읽기로 함께 낸다. 표본은 리포트가 고른 것(`sample.selected`) —
/// 두 리포트는 같은 행·같은 표본 인자로 만들어져 같은 값이다.
async fn attach_latency_basis(
    db: &crate::store::Db,
    run_id: &str,
    profile: &Profile,
    mut first: crate::report::ReportJson,
    mut second: Option<crate::report::ReportJson>,
    steady_range: Option<(i64, i64)>,
) -> Result<(crate::report::ReportJson, Option<crate::report::ReportJson>), ApiError> {
    use crate::latency_basis::{LatencyBasis, LatencyBasisBlock};
    use crate::store::metrics::BodyCoverage;
    if !basis_block_wanted(db, run_id, profile).await? {
        return Ok((first, second));
    }
    let coverage = crate::store::metrics::body_coverage(db, run_id).await?;
    let selected = LatencyBasis::of(profile);
    let mut per_scope: Vec<Option<_>> = if coverage == BodyCoverage::Full {
        let scopes = [None, steady_range];
        let n = if steady_range.is_some() { 2 } else { 1 };
        crate::latency_basis::basis_step_stats(db, run_id, &scopes[..n], first.sample.selected)
            .await?
            .into_iter()
            .map(Some)
            .collect()
    } else {
        Vec::new()
    };
    // 유지 구간 리포트(`basis.selected == Steady`)는 둘째 구간, 나머지는 전체 구간.
    let mut take = |r: &crate::report::ReportJson| {
        let steady = r
            .basis
            .as_ref()
            .is_some_and(|b| b.selected == crate::steady::Basis::Steady);
        let idx = usize::from(steady && steady_range.is_some());
        per_scope.get_mut(idx).and_then(Option::take)
    };
    first.latency_basis = Some(LatencyBasisBlock {
        selected,
        steps: take(&first),
    });
    if let Some(s) = second.as_mut() {
        s.latency_basis = Some(LatencyBasisBlock {
            selected,
            steps: take(s),
        });
    }
    Ok((first, second))
}

/// 요청별 목표 run의 리포트 블록. 스냅샷이 없거나 못 읽으면 `None`(조회도 없다).
async fn request_mix_report(
    db: &crate::store::Db,
    row: &runs::RunRow,
    windows: Vec<crate::store::metrics::WindowWithHdr>,
    launched: Vec<crate::store::open_loop::OpenLoopTotal>,
    whole: &crate::report::ReportJson,
) -> Result<Option<crate::request_mix::report::MixReport>, ApiError> {
    let Some(snapshot) = row
        .request_mix_snapshot
        .as_deref()
        .and_then(crate::request_mix::Snapshot::parse)
    else {
        return Ok(None);
    };
    // 흐름이 있는데 흐름별 시작 수를 모르면(시나리오를 못 읽음) 셀 수 없어 블록을 싣지 않는다.
    if whole.flow_starts.is_none() && snapshot.flows != [None] {
        return Ok(None);
    }
    // 흐름 나누기가 없으면 분기 통계가 없어, 시작 수는 초별 시작 수의 합이다.
    let launched = if whole.flow_starts.is_none() && launched.is_empty() {
        crate::store::open_loop::open_loop_totals(db, &row.id).await?
    } else {
        launched
    };
    let flow_starts: Vec<u64> = match &whole.flow_starts {
        Some(flows) => flows.iter().map(|f| f.count).collect(),
        None => vec![
            launched
                .iter()
                .fold(0u64, |sum, t| sum.saturating_add(t.launched.max(0) as u64)),
        ],
    };
    let started_at_ms = crate::store::open_loop::worker_starts(db, &row.id)
        .await?
        .iter()
        .map(|s| s.started_at_ms)
        .min();
    let sample = whole.sample;
    // 줄과 창이 많으면 수십 초가 걸리는 계산이라 비동기 실행기 밖에서 돌린다.
    crate::request_mix::compute(move || {
        Ok(crate::request_mix::report::build(
            &snapshot,
            &crate::request_mix::report::MixInput {
                windows: &windows,
                flow_starts: &flow_starts,
                launched: &launched,
                started_at_ms,
                sample,
            },
        ))
    })
    .await
    .map(Some)
}

/// 리포트(들)와 유지 구간 창(`[lo, hi)` 초 — 유지 구간 리포트가 있을 때만).
/// `block`이 `Attach`·`NameAndMix`면 `request_mix`를 붙인다. 나머지 블록은 호출자가 붙인다.
async fn build_reports_from_row(
    db: &crate::store::Db,
    row: &runs::RunRow,
    basis: Option<crate::steady::Basis>,
    sample: Option<crate::sample::Sample>,
    block: BasisBlock,
) -> Result<
    (
        crate::report::ReportJson,
        Option<crate::report::ReportJson>,
        Option<(i64, i64)>,
    ),
    ApiError,
> {
    let run_id = row.id.as_str();
    let rows = crate::store::metrics::windows_with_hdr(
        db,
        run_id,
        crate::latency_basis::LatencyBasis::of(&row.profile),
    )
    .await?;
    let loops = crate::store::metrics::loop_breakdown(db, run_id).await?;
    let branches = crate::store::metrics::if_breakdown(db, run_id).await?;
    let parsed = handicap_engine::Scenario::from_yaml(&row.scenario_yaml).ok();
    // 흐름 나누기의 흐름별 시작 수는 분기 표가 아니라 따로 난 키로 싣는다.
    let (branches, flow_starts) =
        crate::request_mix::report::split_flow_starts(parsed.as_ref(), branches);
    let groups = crate::store::metrics::group_breakdown(db, run_id).await?;
    let phases = crate::store::metrics::phase_breakdown(db, run_id).await?;
    let active_vu = crate::store::metrics::active_vu_series(db, run_id).await?;
    // Per-worker breakdown is curve-only — skip the query entirely for non-curve runs.
    let active_vu_by_worker = if row.profile.is_vu_curve() {
        crate::store::metrics::active_vu_by_worker(db, run_id).await?
    } else {
        Vec::new()
    };
    let error_kinds = crate::store::metrics::error_kind_breakdown(db, run_id).await?;
    let loop_exits = crate::store::metrics::loop_exit_breakdown(db, run_id).await?;
    // 연결 방식이 저장된 run만 새 연결 수를 읽는다. 전체·유지 리포트에 같은 값이 붙는다.
    let connections = match row.profile.connection_mode.as_ref() {
        Some(mode) => Some(crate::connection_mode::ConnectionsReport {
            mode: mode.clone(),
            opened: crate::store::connections::opened_total(db, run_id).await?,
        }),
        None => None,
    };
    // 계단 run만 초 단위 계수·워커 시작 시각을 읽는다(비계단 run은 조회 0회).
    let stair_inputs = if row.profile.stair.is_some() {
        crate::stair::StairInputs {
            open_loop: crate::store::open_loop::open_loop_seconds(db, run_id).await?,
            starts: crate::store::open_loop::worker_starts(db, run_id).await?,
            // 기록은 completed일 때만 의미 — aborted 행엔 경합으로 남은 기록이 있을 수 있다.
            auto_stop: row
                .auto_stop
                .clone()
                .filter(|_| row.status == RunStatus::Completed),
            connections: if connections.as_ref().is_some_and(|c| c.opened.is_some()) {
                Some(crate::store::connections::connection_seconds(db, run_id).await?)
            } else {
                None
            },
        }
    } else {
        crate::stair::StairInputs::default()
    };
    // 유지 구간 run만 워커 시작 시각을 읽고, open-loop이면 초 단위 계수도 읽는다(없는 run은 조회 0회).
    let steady_inputs = match row.profile.steady.clone() {
        Some(cfg) => {
            let starts = crate::store::open_loop::worker_starts(db, run_id).await?;
            let open_loop_rows = if row.profile.is_open_loop() {
                crate::store::open_loop::open_loop_seconds(db, run_id).await?
            } else {
                Vec::new()
            };
            Some((cfg, starts, open_loop_rows))
        }
        None => None,
    };
    // 초별 합계는 버림이 있는 open-loop run만(stall 진단 입력). 계단·유지 구간 run은 이미 읽은 행을 더한다.
    let open_loop_totals = if needs_open_loop_totals(&row.profile, row.dropped) {
        if row.profile.stair.is_some() {
            crate::store::open_loop::sum_by_second(&stair_inputs.open_loop)
        } else if let Some((_, _, open_loop_rows)) = &steady_inputs {
            crate::store::open_loop::sum_by_second(open_loop_rows)
        } else {
            crate::store::open_loop::open_loop_totals(db, run_id).await?
        }
    } else {
        Vec::new()
    };
    let scenario_yaml = row.scenario_yaml.clone();
    // 준비 스텝이 있는 시나리오만 구간 통계 두 표를 읽는다(없으면 조회 0회).
    let setup_steps = parsed.as_ref().map_or(&[][..], |sc| sc.setup_steps());
    let (section_steps, section_outcomes) = if setup_steps.is_empty() {
        (Vec::new(), Vec::new())
    } else {
        (
            crate::store::section::section_steps(db, run_id).await?,
            crate::store::section::section_outcomes(db, run_id).await?,
        )
    };
    let setup_report =
        crate::report::build_setup_report(setup_steps, &section_steps, &section_outcomes);
    // 목표가 변하는 run은 초별 기록이 빠진 부하기가 있으면 합계를 믿지 않는다(빈 합계를 넘긴다).
    let uncounted =
        if needs_open_loop_totals(&row.profile, row.dropped) && row.profile.has_changing_target() {
            let queried;
            let counted: std::collections::HashSet<&str> = if row.profile.stair.is_some() {
                stair_inputs
                    .open_loop
                    .iter()
                    .map(|r| r.worker_id.as_str())
                    .collect()
            } else if let Some((_, _, open_loop_rows)) = &steady_inputs {
                open_loop_rows
                    .iter()
                    .map(|r| r.worker_id.as_str())
                    .collect()
            } else {
                queried = crate::store::open_loop::open_loop_workers(db, run_id).await?;
                queried.iter().map(String::as_str).collect()
            };
            !crate::store::open_loop::all_workers_counted(
                crate::steady::worker_spans(&rows).keys().copied(),
                &counted,
            )
        } else {
            false
        };
    let report_totals: &[crate::store::open_loop::OpenLoopTotal] =
        if uncounted { &[] } else { &open_loop_totals };
    let build = |scope: Option<&crate::report::SteadyScope<'_>>| {
        let mut report = crate::report::build_report(
            row,
            &scenario_yaml,
            &rows,
            &loops,
            &branches,
            &groups,
            &phases,
            &active_vu,
            &active_vu_by_worker,
            &error_kinds,
            &loop_exits,
            &stair_inputs,
            report_totals,
            setup_report.as_ref(),
            scope,
            sample,
        );
        report.flow_starts = flow_starts.clone();
        report.connections = connections.clone();
        report
    };
    let mut whole = build(None);
    // 실패 응답 칸은 창 칸을 따로 흘려 읽는다(스냅샷이 NULL이면 읽지 않음) — 각 리포트의 범위로.
    crate::failure_fields::attach_failure_fields(db, row, None, &mut whole).await?;
    let Some((cfg, starts, open_loop_rows)) = steady_inputs else {
        // 요청별 목표 run은 유지 구간이 없어 리포트가 이것 하나다. 창 행은 여기서 다 쓴다.
        if matches!(
            block,
            self::BasisBlock::Attach | self::BasisBlock::NameAndMix
        ) {
            whole.request_mix = request_mix_report(db, row, rows, open_loop_totals, &whole).await?;
        }
        return Ok((whole, None, None));
    };

    use crate::steady::{Basis, BasisBlock, BasisOther, BasisWindow};
    let spans = crate::steady::worker_spans(&rows);
    // 준비 완료 시각은 VU 고정 부하에서만 유지 구간 시작을 민다(open-loop·VU 곡선은 그대로).
    let mut setup_done: std::collections::HashMap<&str, i64> = std::collections::HashMap::new();
    if !row.profile.is_open_loop() && !row.profile.is_vu_curve() {
        let setup = handicap_engine::Section::Setup.as_str();
        for o in section_outcomes
            .iter()
            .filter(|o| o.section == setup && o.last_done_ms > 0)
        {
            let e = setup_done.entry(o.worker_id.as_str()).or_insert(0);
            *e = (*e).max(o.last_done_ms);
        }
    }
    let w = crate::steady::steady_window_from_spans(
        &cfg,
        row.status == RunStatus::Completed,
        row.ended_at,
        &spans,
        &starts,
        &setup_done,
    );
    let mut dropped_whole_run = false;
    let mut steady_report = w.range.map(|(lo, hi)| {
        let warmup_seconds = row
            .profile
            .criteria
            .as_ref()
            .and_then(|c| c.rps_warmup_seconds)
            .unwrap_or(0)
            .saturating_sub(cfg.ramp_seconds + cfg.discard_seconds);
        let target = cfg.target.or(row.profile.target_rps);
        let in_window = || {
            open_loop_rows
                .iter()
                .filter(move |r| r.ts_second >= lo && r.ts_second < hi)
        };
        let counted_workers: std::collections::HashSet<&str> = open_loop_rows
            .iter()
            .map(|r| r.worker_id.as_str())
            .collect();
        let recountable =
            crate::store::open_loop::all_workers_counted(spans.keys().copied(), &counted_workers);
        dropped_whole_run = row.profile.is_open_loop() && !recountable;
        let totals = if recountable {
            crate::store::open_loop::sum_by_second(in_window())
        } else {
            Vec::new()
        };
        let open_loop = target.filter(|_| row.profile.is_open_loop()).map(|target| {
            crate::report::ScopedOpenLoop {
                target,
                dropped: recountable.then(|| in_window().map(|r| r.dropped.max(0) as u64).sum()),
                totals: &totals,
            }
        });
        let scope = crate::report::SteadyScope {
            lo,
            hi,
            warmup_seconds,
            open_loop,
            whole: &whole,
        };
        build(Some(&scope))
    });
    if let (Some(r), Some(range)) = (steady_report.as_mut(), w.range) {
        crate::failure_fields::attach_failure_fields(db, row, Some(range), r).await?;
    }

    let default = if steady_report.is_some() {
        Basis::Steady
    } else {
        Basis::Whole
    };
    let selected = match (basis.unwrap_or(default), steady_report.is_some()) {
        (Basis::Steady, false) => Basis::Whole,
        (b, _) => b,
    };
    let other_of = |s: &crate::report::ReportSummary| BasisOther {
        rps: s.rps,
        p50_ms: s.p50_ms,
        p95_ms: s.p95_ms,
        p99_ms: s.p99_ms,
        error_rate: if s.count == 0 {
            0.0
        } else {
            s.errors as f64 / s.count as f64
        },
        count: s.count,
        duration_seconds: s.duration_seconds,
        stats: s.stats,
    };
    let block = |selected: Basis, other: Option<BasisOther>| BasisBlock {
        selected,
        default,
        state: w.state,
        config: cfg.clone(),
        window: w.range.map(|(lo, hi)| BasisWindow {
            start_ms: lo * 1000,
            end_ms: hi * 1000,
            measured_seconds: hi - lo,
        }),
        t0_estimated: w.t0_estimated,
        dropped_whole_run,
        other,
    };
    let Some(mut steady) = steady_report else {
        whole.basis = Some(block(selected, None));
        return Ok((whole, None, None));
    };
    let steady_other = other_of(&steady.summary);
    let whole_other = other_of(&whole.summary);
    steady.basis = Some(block(Basis::Steady, Some(whole_other)));
    whole.basis = Some(block(Basis::Whole, Some(steady_other)));
    Ok(match selected {
        Basis::Steady => (steady, Some(whole), w.range),
        Basis::Whole => (whole, Some(steady), w.range),
    })
}

fn needs_open_loop_totals(profile: &Profile, dropped: i64) -> bool {
    profile.is_open_loop() && dropped > 0
}

#[derive(Deserialize)]
pub struct ReportParams {
    basis: Option<String>,
    sample: Option<String>,
}

fn parse_sample(raw: Option<&str>) -> Result<Option<crate::sample::Sample>, ApiError> {
    use crate::sample::Sample;
    match raw {
        None => Ok(None),
        Some("passed") => Ok(Some(Sample::Passed)),
        Some("failed") => Ok(Some(Sample::Failed)),
        Some("all") => Ok(Some(Sample::All)),
        Some(_) => Err(ApiError::BadRequest(
            "sample은 passed, failed, all 중 하나여야 합니다".into(),
        )),
    }
}

fn parse_basis(raw: Option<&str>) -> Result<Option<crate::steady::Basis>, ApiError> {
    match raw {
        None => Ok(None),
        Some("steady") => Ok(Some(crate::steady::Basis::Steady)),
        Some("whole") => Ok(Some(crate::steady::Basis::Whole)),
        Some(_) => Err(ApiError::BadRequest(
            "basis는 steady 또는 whole이어야 합니다".into(),
        )),
    }
}

pub async fn report(
    State(state): State<AppState>,
    Path(id): Path<String>,
    axum::extract::Query(params): axum::extract::Query<ReportParams>,
) -> Result<Json<crate::report::ReportJson>, ApiError> {
    let basis = parse_basis(params.basis.as_deref())?;
    let sample = parse_sample(params.sample.as_deref())?;
    let row = runs::get(&state.db, &id).await?.ok_or(ApiError::NotFound)?;
    // 판단은 리포트 행을 읽기 *전*에: 그 사이 마지막 묶음이 들어오면 「받는 중」이라고 한 번 더
    // 말할 뿐이지만(UI가 다시 읽는다), 읽은 *뒤*에 판단하면 덜 찬 리포트를 「다 받음」으로 내보낸다.
    let pending = reports_pending(
        &state,
        row.status,
        row.ended_at,
        &id,
        crate::store::now_ms(),
    )
    .await;
    let mut report = build_report_for_run(&state.db, &id, basis, sample).await?;
    report.reports_pending = !pending.is_empty();
    Ok(Json(report))
}

fn file_response(content_type: &str, filename: &str, bytes: Vec<u8>) -> axum::response::Response {
    use axum::http::header;
    axum::response::Response::builder()
        .header(header::CONTENT_TYPE, content_type)
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{filename}\""),
        )
        .body(axum::body::Body::from(bytes))
        .expect("valid file response")
}

fn ensure_terminal(row: &runs::RunRow) -> Result<(), ApiError> {
    match row.status {
        RunStatus::Completed | RunStatus::Failed | RunStatus::Aborted => Ok(()),
        _ => Err(ApiError::BadRequest(
            "run is not finished; export is available after a run completes".into(),
        )),
    }
}

/// 내보내기 파일 이름 뼈대. `basis` 블록이 있는 리포트(= `steady` run)에만
/// 고른 기준(`steady`/`whole`)을 붙인다.
fn export_stem(id: &str, kind: &str, report: &crate::report::ReportJson) -> String {
    match &report.basis {
        None => format!("run-{id}-{kind}"),
        Some(b) => {
            let tag = match b.selected {
                crate::steady::Basis::Steady => "steady",
                crate::steady::Basis::Whole => "whole",
            };
            format!("run-{id}-{kind}-{tag}")
        }
    }
}

pub async fn report_csv(
    State(state): State<AppState>,
    Path(id): Path<String>,
    axum::extract::Query(params): axum::extract::Query<ReportParams>,
) -> Result<axum::response::Response, ApiError> {
    let basis = parse_basis(params.basis.as_deref())?;
    let row = runs::get(&state.db, &id).await?.ok_or(ApiError::NotFound)?;
    ensure_terminal(&row)?;
    let report =
        build_report_for_run_with(&state.db, &id, basis, None, BasisBlock::NameOnly).await?;
    let bytes = crate::export::report_to_csv(&report);
    Ok(file_response(
        "text/csv; charset=utf-8",
        &format!("{}.csv", export_stem(&id, "report", &report)),
        bytes,
    ))
}

pub async fn report_xlsx(
    State(state): State<AppState>,
    Path(id): Path<String>,
    axum::extract::Query(params): axum::extract::Query<ReportParams>,
) -> Result<axum::response::Response, ApiError> {
    let basis = parse_basis(params.basis.as_deref())?;
    let row = runs::get(&state.db, &id).await?.ok_or(ApiError::NotFound)?;
    ensure_terminal(&row)?;
    let (report, other) =
        build_reports_for_run_with(&state.db, &id, basis, None, BasisBlock::NameAndMix).await?;
    let bytes = crate::export::report_to_xlsx(&report, other.as_ref());
    Ok(file_response(
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        &format!("{}.xlsx", export_stem(&id, "report", &report)),
        bytes,
    ))
}

pub async fn report_insights_csv(
    State(state): State<AppState>,
    Path(id): Path<String>,
    axum::extract::Query(params): axum::extract::Query<ReportParams>,
) -> Result<axum::response::Response, ApiError> {
    let basis = parse_basis(params.basis.as_deref())?;
    let row = runs::get(&state.db, &id).await?.ok_or(ApiError::NotFound)?;
    ensure_terminal(&row)?;
    let report =
        build_report_for_run_with(&state.db, &id, basis, None, BasisBlock::NameOnly).await?;
    let bytes = crate::export::report_to_insights_csv(&report);
    Ok(file_response(
        "text/csv; charset=utf-8",
        &format!("{}.csv", export_stem(&id, "insights", &report)),
        bytes,
    ))
}

pub async fn report_stairs_csv(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<axum::response::Response, ApiError> {
    let row = runs::get(&state.db, &id).await?.ok_or(ApiError::NotFound)?;
    ensure_terminal(&row)?;
    let report =
        build_report_for_run_with(&state.db, &id, None, None, BasisBlock::NameOnly).await?;
    let bytes = crate::export::report_to_stairs_csv(&report).ok_or(ApiError::NotFound)?;
    Ok(file_response(
        "text/csv; charset=utf-8",
        &format!("run-{id}-stairs.csv"),
        bytes,
    ))
}

pub async fn report_request_mix_csv(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<axum::response::Response, ApiError> {
    let row = runs::get(&state.db, &id).await?.ok_or(ApiError::NotFound)?;
    ensure_terminal(&row)?;
    let report =
        build_report_for_run_with(&state.db, &id, None, None, BasisBlock::NameAndMix).await?;
    let bytes = crate::export::report_to_request_mix_csv(&report).ok_or(ApiError::NotFound)?;
    Ok(file_response(
        "text/csv; charset=utf-8",
        &format!("run-{id}-request-mix.csv"),
        bytes,
    ))
}

#[derive(serde::Deserialize)]
pub struct CompareParams {
    pub run_ids: String,
    pub baseline: String,
}

const MAX_COMPARE_RUNS: usize = 50;

/// Validate and load the comparison set. `run_ids` is comma-separated, order
/// preserved. Returns `(reports, baseline_idx)` where `baseline_idx` is the
/// position of `params.baseline` in the ordered list.
async fn resolve_comparison(
    state: &AppState,
    scenario_id: &str,
    params: &CompareParams,
) -> Result<(Vec<crate::report::ReportJson>, usize), ApiError> {
    let _ = scenarios::get(&state.db, scenario_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    let ids: Vec<String> = params
        .run_ids
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if ids.len() < 2 {
        return Err(ApiError::BadRequest(
            "comparison needs at least 2 runs".into(),
        ));
    }
    if ids.len() > MAX_COMPARE_RUNS {
        return Err(ApiError::BadRequest(format!(
            "at most {MAX_COMPARE_RUNS} runs"
        )));
    }
    let baseline_idx = ids
        .iter()
        .position(|id| id == &params.baseline)
        .ok_or_else(|| ApiError::BadRequest("baseline must be one of run_ids".into()))?;
    let mut reports = Vec::with_capacity(ids.len());
    for id in &ids {
        let row = runs::get(&state.db, id).await?.ok_or(ApiError::NotFound)?;
        if row.scenario_id != scenario_id {
            return Err(ApiError::BadRequest(format!(
                "run {id} is not in this scenario"
            )));
        }
        ensure_terminal(&row)?;
        reports.push(
            build_report_for_run_with(&state.db, id, None, None, BasisBlock::NameOnly).await?,
        );
    }
    Ok((reports, baseline_idx))
}

pub async fn compare_csv(
    State(state): State<AppState>,
    Path(scenario_id): Path<String>,
    axum::extract::Query(params): axum::extract::Query<CompareParams>,
) -> Result<axum::response::Response, ApiError> {
    let (reports, base) = resolve_comparison(&state, &scenario_id, &params).await?;
    let bytes = crate::export::comparison_to_csv(&reports, base);
    Ok(file_response(
        "text/csv; charset=utf-8",
        "comparison.csv",
        bytes,
    ))
}

pub async fn compare_xlsx(
    State(state): State<AppState>,
    Path(scenario_id): Path<String>,
    axum::extract::Query(params): axum::extract::Query<CompareParams>,
) -> Result<axum::response::Response, ApiError> {
    let (reports, base) = resolve_comparison(&state, &scenario_id, &params).await?;
    let bytes = crate::export::comparison_to_xlsx(&reports, base);
    Ok(file_response(
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "comparison.xlsx",
        bytes,
    ))
}

pub async fn compare_insights_csv(
    State(state): State<AppState>,
    Path(scenario_id): Path<String>,
    axum::extract::Query(params): axum::extract::Query<CompareParams>,
) -> Result<axum::response::Response, ApiError> {
    // 인사이트는 run간 delta 의미가 없어 baseline 인덱스를 쓰지 않는다(long-format).
    // resolve_comparison의 baseline ∈ run_ids 게이트는 그대로 재사용.
    let (reports, _base) = resolve_comparison(&state, &scenario_id, &params).await?;
    let bytes = crate::export::comparison_to_insights_csv(&reports);
    Ok(file_response(
        "text/csv; charset=utf-8",
        "comparison-insights.csv",
        bytes,
    ))
}

#[derive(Debug, Serialize)]
pub struct RunListResponse {
    pub runs: Vec<RunResponse>,
}

pub async fn list_for_scenario(
    State(state): State<AppState>,
    Path(scenario_id): Path<String>,
) -> Result<Json<RunListResponse>, ApiError> {
    // 404 if scenario doesn't exist (so the UI distinguishes empty from missing).
    let _ = scenarios::get(&state.db, &scenario_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    let rows = runs::list_by_scenario(&state.db, &scenario_id).await?;
    let last_ts =
        crate::store::metrics::last_metric_ts_by_scenario(&state.db, &scenario_id).await?;
    Ok(Json(RunListResponse {
        runs: rows
            .into_iter()
            .map(|r| {
                let lt = if matches!(r.status, RunStatus::Running) {
                    last_ts.get(&r.id).copied()
                } else {
                    None
                };
                to_response(r, lt)
            })
            .collect(),
    }))
}

const POOL_ASSIGN_FAILED_MSG: &str = "풀 워커 배정 실패(워커 이탈) — 재시도하세요";
const RUN_START_READ_FAILED_MSG: &str = "실행 시작 확인 중 저장소 읽기에 실패했습니다";
const RUN_START_INTERNAL_ERROR_MSG: &str = "실행을 시작하다 내부 오류가 발생했습니다";
const RUN_ABORT_INTERNAL_ERROR_MSG: &str = "실행을 중단하다 내부 오류가 발생했습니다";
const SETUP_INTERNAL_ERROR_MSG: &str =
    "준비 스텝을 실행하다 내부 오류가 발생하여 부하를 시작하지 못했습니다";
/// 준비 중인 run을 중단할 때 정리가 끝나기를 기다리는 최대 시간.
const ABORT_SETUP_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

/// 생성 실패가 `enqueue` 전인지 후인지.
#[derive(Clone, Copy, PartialEq, Eq)]
enum StartFailedAt {
    BeforeEnqueue,
    /// `enqueue` 전, 준비 스텝을 실행한 뒤. 사유에 스텝 이름·상태 코드·변수 이름이 있어 로그에
    /// 싣지 않는다.
    AfterSetup,
    AfterEnqueue,
}

/// 생성 실패 처리. 활성 행이면 `failed` + `reason` 뒤 `err`. 이미 `aborted`면 그 행
/// (`enqueue` 전이면 빈 사유에 `ABORT_MSG_NOT_STARTED`를 채운 뒤). 그 밖은 `err`.
async fn fail_run_start(
    coord: &crate::grpc::coordinator::CoordinatorState,
    db: &crate::store::Db,
    run_id: &str,
    reason: &str,
    err: ApiError,
    at: StartFailedAt,
) -> Result<runs::RunRow, ApiError> {
    coord.cancel_dispatch_failed(run_id).await;
    if runs::mark_failed_if_active(db, run_id, reason).await? {
        return Err(err);
    }
    if at != StartFailedAt::AfterEnqueue {
        runs::set_abort_reason_if_absent(db, run_id, runs::ABORT_MSG_NOT_STARTED).await?;
    }
    match runs::get(db, run_id).await? {
        Some(row) if row.status == runs::RunStatus::Aborted => {
            if at == StartFailedAt::AfterSetup {
                tracing::info!(run_id, "생성 실패 도중 중단된 run — 중단된 행을 돌려준다");
            } else {
                tracing::info!(
                    run_id,
                    reason,
                    "생성 실패 도중 중단된 run — 중단된 행을 돌려준다"
                );
            }
            Ok(row)
        }
        _ => Err(err),
    }
}

/// 풀 배정 실패 처리(`enqueue` 뒤). 행이 `aborted`면 그 행, 아니면 오류. 이미 끝난 run은 덮어쓰지 않는다.
async fn fail_pool_assignment(
    coord: &crate::grpc::coordinator::CoordinatorState,
    db: &crate::store::Db,
    run_id: &str,
) -> Result<runs::RunRow, ApiError> {
    fail_run_start(
        coord,
        db,
        run_id,
        POOL_ASSIGN_FAILED_MSG,
        ApiError::Internal(anyhow::anyhow!(POOL_ASSIGN_FAILED_MSG)),
        StartFailedAt::AfterEnqueue,
    )
    .await
}

/// `enqueue` 뒤·디스패치 앞에서 부른다. 행이 더는 `pending`이 아니면 풀 예약을 풀고(`reserved`가
/// 비어 있지 않으면) 코디네이터 항목을 정리하고(`aborted`면 시작 전 사유를 남기고) 다시 읽은 행을
/// 돌려준다. `pending`이면 None. 행 읽기가 실패해도 같은 정리를 하고, 가드 UPDATE로 `failed` 표시를
/// 시도한 뒤(결과 무시) 오류를 돌려준다.
async fn row_if_no_longer_pending(
    state: &AppState,
    run_id: &str,
    reserved: &[(String, crate::grpc::coordinator::WorkerTx)],
) -> Result<Option<runs::RunRow>, ApiError> {
    let status = runs::status_of(&state.db, run_id).await;
    if let Ok(Some(RunStatus::Pending)) = &status {
        return Ok(None);
    }
    if !reserved.is_empty() {
        state.coord.release_pool_reservation(run_id, reserved).await;
    }
    state.coord.cancel_dispatch_failed(run_id).await;
    if status.is_err() {
        // 행이 pending으로 남으면 감시견도 없다 — 가드 UPDATE로 실패 처리한다.
        let _ = runs::mark_failed_if_active(&state.db, run_id, RUN_START_READ_FAILED_MSG).await;
    }
    if let Ok(Some(RunStatus::Aborted)) = &status {
        runs::set_abort_reason_if_absent(&state.db, run_id, runs::ABORT_MSG_NOT_STARTED).await?;
    }
    status?;
    Ok(Some(
        runs::get(&state.db, run_id)
            .await?
            .ok_or(ApiError::NotFound)?,
    ))
}

/// `enqueue` 뒤, 부하기나 dispatcher에 일을 주기 전의 확인. 행이 더는 `pending`이 아니거나
/// `cancel`이 켜졌으면 정리하고 그 행을 준다. 앱 종료는 행을 `pending`으로 둔 채 토큰만 켜므로
/// 행만 봐서는 알 수 없다 — 그때 행은 건드리지 않는다.
async fn stopped_before_work(
    state: &AppState,
    row: &runs::RunRow,
    reserved: &[(String, crate::grpc::coordinator::WorkerTx)],
    cancel: Option<&CancellationToken>,
) -> Result<Option<runs::RunRow>, ApiError> {
    if let Some(done) = row_if_no_longer_pending(state, &row.id, reserved).await? {
        return Ok(Some(done));
    }
    if !cancel.is_some_and(CancellationToken::is_cancelled) {
        return Ok(None);
    }
    state
        .coord
        .release_pool_reservation(&row.id, reserved)
        .await;
    state.coord.cancel_dispatch_failed(&row.id).await;
    Ok(Some(row.clone()))
}

pub async fn abort_run(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<axum::http::StatusCode, ApiError> {
    // 클라이언트가 끊기면 이 future는 버려진다 — 행만 `aborted`가 되고 부하기가 `Abort`를 못
    // 받는 일이 없게 따로 띄운다.
    tokio::spawn(async move { abort_now(&state, &id).await })
        .await
        .map_err(|_| ApiError::Internal(anyhow::anyhow!(RUN_ABORT_INTERNAL_ERROR_MSG)))??;
    Ok(axum::http::StatusCode::OK)
}

/// 중단 요청의 본문.
async fn abort_now(state: &AppState, id: &str) -> Result<(), ApiError> {
    // 가드 UPDATE가 먼저다: 끝난 run의 상태는 덮지 않는다.
    if !runs::abort_if_active(&state.db, id).await? {
        let row = runs::get(&state.db, id).await?.ok_or(ApiError::NotFound)?;
        return Err(ApiError::Conflict(format!(
            "run is {} and cannot be aborted",
            row.status.as_str()
        )));
    }
    // 준비 중이면 통계가 저장되고 부하기가 풀린 뒤에 답한다. `abort`가 준비를 끝내면 표에서
    // 빠지므로 먼저 받아 둔다.
    let saved = state.coord.setup_saved(id);
    let outcome = state.coord.abort(id).await;
    // `Marked`면 부하를 건네는 중이거나 건넨 뒤다: 통계는 이미 저장됐고 `Abort`도 나갔다.
    let handed_out = matches!(outcome, AbortOutcome::Marked { .. });
    let reason = match outcome {
        AbortOutcome::NotStarted => Some(runs::ABORT_MSG_NOT_STARTED.to_string()),
        AbortOutcome::Marked {
            registered,
            expected,
        } if registered < expected => Some(runs::abort_msg_partial(registered, expected)),
        _ => None,
    };
    if let Some(saved) = saved.filter(|_| !handed_out) {
        let _ = tokio::time::timeout(ABORT_SETUP_WAIT, saved.cancelled()).await;
    }
    if let Some(reason) = reason {
        if let Err(e) = runs::set_abort_reason_if_absent(&state.db, id, &reason).await {
            tracing::warn!(run_id = %id, error = %e, "abort reason write failed; run is already aborted");
        }
    }
    Ok(())
}

/// Fold a run id (ULID, 26 Crockford chars) into a u32 PRNG seed. Determinism
/// is all we need (spec §4) — collisions are harmless since the seed only
/// drives `iter_random` reproducibility within a single run.
fn fold_seed(run_id: &str) -> u32 {
    // FNV-1a over the id bytes.
    let mut h: u32 = 0x811C_9DC5;
    for byte in run_id.as_bytes() {
        h ^= *byte as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

/// 끝난(중단·실패) run이 끝난 뒤 마지막 보고를 기다려 주는 최대 시간(ms).
const PENDING_REPORT_MAX_MS: i64 = 60_000;

/// 끝난 run에서 아직 마지막 보고를 안 보낸 부하기(worker_id 오름차순). `Aborted`·`Failed`이고
/// `ended_at`이 있고 끝난 지 60초가 안 됐을 때만 코디네이터에 묻는다 — 그 밖은 빈 목록.
/// run 응답과 리포트 응답이 이 하나를 쓴다.
pub(crate) async fn reports_pending(
    state: &AppState,
    status: RunStatus,
    ended_at: Option<i64>,
    run_id: &str,
    now_ms: i64,
) -> Vec<String> {
    let in_window = ended_at.is_some_and(|e| now_ms.saturating_sub(e) < PENDING_REPORT_MAX_MS);
    if !matches!(status, RunStatus::Aborted | RunStatus::Failed) || !in_window {
        return Vec::new();
    }
    state.coord.pending_reports(run_id).await
}

fn to_response(r: runs::RunRow, last_metric_ts: Option<i64>) -> RunResponse {
    let auto_stop = if r.status == RunStatus::Completed {
        r.auto_stop
    } else {
        None
    };
    RunResponse {
        id: r.id,
        scenario_id: r.scenario_id,
        scenario_yaml: r.scenario_yaml,
        status: r.status,
        profile: r.profile,
        env: r.env,
        started_at: r.started_at,
        ended_at: r.ended_at,
        created_at: r.created_at,
        message: r.message,
        verdict: r.verdict,
        last_metric_ts,
        label: r.label,
        auto_stop,
        auto_stop_live: None,
        setup_live: None,
        worker_health_live: None,
        reports_pending: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::AppState;
    use crate::binding::{BindingPolicy, DataBinding};
    use crate::grpc::coordinator::CoordinatorState;
    use crate::settings::SettingsState;
    use crate::store::runs::Profile;
    use std::sync::Arc;

    #[test]
    fn worker_left_message_cuts_long_names_like_old_worker_message() {
        let long = "가".repeat(500);
        let m = worker_left_message(&long);
        let cut = format!("{}…", "가".repeat(64));
        assert_eq!(
            m,
            format!("준비하는 동안 부하기 {cut}이(가) 빠져 부하를 시작하지 않았습니다")
        );
        assert_eq!(
            worker_left_message("w-1"),
            "준비하는 동안 부하기 w-1이(가) 빠져 부하를 시작하지 않았습니다"
        );
    }

    /// 준비 공유가 없는 run의 검사(기존 테스트의 두 인자 호출).
    async fn validate_run_config(
        state: &AppState,
        profile: &Profile,
    ) -> Result<Vec<datasets::DatasetMeta>, ApiError> {
        validate_run_config_with(state, profile, &crate::setup_share::SetupBindings::none()).await
    }

    #[test]
    fn validates_loop_breakdown_cap_bounds() {
        let max = 10_000;
        assert!(super::loop_cap_ok(0, max)); // off allowed
        assert!(super::loop_cap_ok(256, max));
        assert!(super::loop_cap_ok(10_000, max));
        assert!(!super::loop_cap_ok(10_001, max)); // over cap rejected
    }

    #[test]
    fn normalize_label_table() {
        assert_eq!(normalize_label(None), Ok(None));
        assert_eq!(normalize_label(Some("".into())), Ok(None));
        assert_eq!(normalize_label(Some("  ".into())), Ok(None));
        assert_eq!(normalize_label(Some("  x  ".into())), Ok(Some("x".into())));
        let two_hundred: String = "가".repeat(200);
        assert_eq!(
            normalize_label(Some(two_hundred.clone())),
            Ok(Some(two_hundred))
        );
        assert!(normalize_label(Some("가".repeat(201))).is_err());
    }

    #[test]
    fn fold_seed_is_deterministic_and_varies() {
        assert_eq!(
            super::fold_seed("01HX0000000000000000000001"),
            super::fold_seed("01HX0000000000000000000001")
        );
        assert_ne!(
            super::fold_seed("01HX0000000000000000000001"),
            super::fold_seed("01HX0000000000000000000002")
        );
    }

    #[test]
    fn leading_idle_only_counts_leading_zeros() {
        let z = |t: u32, d: u32| pb::Stage {
            target: t,
            duration_seconds: d,
        };
        let p = pb::Profile {
            stages: vec![z(0, 5), z(0, 3), z(100, 10), z(0, 2)],
            ..Default::default()
        };
        assert_eq!(super::leading_idle_secs(&p), 8); // 선두 0,0 만, 중간 0은 제외
    }

    #[test]
    fn startup_grace_floor_respects_http_timeout_and_idle() {
        // floor 90s vs http_timeout 600 + margin 15 = 615 → 615 채택, + leading idle 0
        let p = pb::Profile {
            http_timeout_seconds: 600,
            ..Default::default()
        };
        assert_eq!(
            super::startup_grace_eff(&p, std::time::Duration::from_secs(90), 1, None),
            std::time::Duration::from_secs(615)
        );
        // http_timeout 작으면(30) floor 90 채택 + leading idle 20
        let p2 = pb::Profile {
            http_timeout_seconds: 30,
            stages: vec![
                pb::Stage {
                    target: 0,
                    duration_seconds: 20,
                },
                pb::Stage {
                    target: 50,
                    duration_seconds: 10,
                },
            ],
            ..Default::default()
        };
        assert_eq!(
            super::startup_grace_eff(&p2, std::time::Duration::from_secs(90), 1, None),
            // + 첫 양 stage(T=50,D=10,N=1)의 첫 도착 지연 ceil(sqrt(10/50))=1
            std::time::Duration::from_secs(90 + 20 + 1)
        );
    }

    #[test]
    fn curve_first_arrival_bounds_slow_ramps() {
        let st = |t: u32, d: u32| pb::Stage {
            target: t,
            duration_seconds: d,
        };
        // (open-loop stages, vu_stages, target_rps, N) -> expected secs
        type Case = (Vec<pb::Stage>, Vec<pb::Stage>, Option<u32>, u32, u64);
        let cases: Vec<Case> = vec![
            (vec![st(2, 21600)], vec![], None, 1, 104), // §B34 회귀 케이스
            (vec![st(8, 21600)], vec![], None, 4, 104), // fan-out: 워커당 2 rps
            (vec![st(0, 30), st(2, 21600)], vec![], None, 1, 104), // 선두 idle 제외
            (vec![st(1, 5)], vec![], None, 3, 4),       // min(5, ceil(sqrt(15)))
            (vec![st(1, 2)], vec![], None, 10, 2),      // D로 cap
            (vec![st(100, 10)], vec![], None, 1, 1),    // ceil(sqrt(0.1))
            (vec![st(0, 10)], vec![], None, 1, 0),      // 전부 0
            (vec![], vec![], None, 1, 0),               // fixed/closed
            (vec![], vec![st(2, 21600)], None, 1, 0),   // VU 곡선
        ];
        for (stages, vu_stages, rps, n, want) in cases {
            let p = pb::Profile {
                stages: stages.clone(),
                vu_stages: vu_stages.clone(),
                target_rps: rps,
                ..Default::default()
            };
            assert_eq!(
                super::curve_first_arrival_secs(&p, n),
                want,
                "stages={stages:?} vu_stages={vu_stages:?} n={n}"
            );
        }
        let p = pb::Profile {
            http_timeout_seconds: 30,
            stages: vec![st(2, 21600)],
            ..Default::default()
        };
        assert_eq!(
            super::startup_grace_eff(&p, std::time::Duration::from_secs(90), 1, None),
            std::time::Duration::from_secs(90 + 104)
        );
    }

    async fn state_with(db: crate::store::Db, capacity: u32) -> AppState {
        AppState {
            db: db.clone(),
            coord: CoordinatorState::new(db.clone()),
            dispatcher: Arc::new(crate::dispatcher::subprocess::SubprocessDispatcher::new(
                "worker".to_string(),
                "127.0.0.1:1".parse().unwrap(),
                db,
            )),
            ui_dir: None,
            settings: SettingsState::seeded_for_test_with(&[(
                "worker_capacity_vus",
                capacity as i64,
            )]),
            scheduler_tz: chrono_tz::UTC,
            monitor: crate::monitor::MonitorSupervisor::default(),
        }
    }

    fn unique_profile(dataset_id: String, vus: u32) -> Profile {
        Profile {
            vus,
            ramp_up_seconds: 0,
            duration_seconds: 1,
            loop_breakdown_cap: 256,
            http_timeout_seconds: 30,
            data_binding: Some(DataBinding {
                dataset_id,
                policy: BindingPolicy::Unique,
                mappings: vec![],
            }),
            data_bindings: vec![],
            criteria: None,
            think_time: None,
            think_seed: None,
            target_rps: None,
            max_in_flight: None,
            stages: None,
            measure_phases: false,
            vu_stages: None,
            ramp_down: None,
            graceful_ramp_down_seconds: None,
            connect_timeout_seconds: None,
            worker_count: None,
            apply_scenario_think_time: true,
            stair: None,
            steady: None,
            jennifer: None,
            latency_basis: None,
            setup_share: None,
            request_mix: None,
            connection_mode: None,
        }
    }

    #[tokio::test]
    async fn unique_rejected_when_rows_below_worker_count() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        // 1 row; capacity 1 + vus 2 → N = 2; rows 1 < 2 → reject.
        let dataset_id = crate::store::datasets::insert(
            &db,
            "d",
            &["c".to_string()],
            &[vec!["a".to_string()]],
            0,
        )
        .await
        .unwrap();
        let state = state_with(db, 1).await;
        let err = validate_run_config(&state, &unique_profile(dataset_id, 2))
            .await
            .unwrap_err();
        assert!(
            matches!(err, ApiError::BadRequest(_)),
            "rows < N must reject"
        );
    }

    #[test]
    fn validate_criteria_accepts_valid_and_empty() {
        use crate::store::runs::Criteria;
        assert!(validate_criteria(&Criteria::default()).is_ok());
        assert!(
            validate_criteria(&Criteria {
                max_p95_ms: Some(500),
                max_error_rate: Some(0.01),
                min_rps: Some(100.0),
                ..Default::default()
            })
            .is_ok()
        );
    }

    #[test]
    fn validate_criteria_new_time_fields() {
        use crate::store::runs::{Criteria, Criterion, PercentileLimit};
        let pl = |p: f64, m: f64| PercentileLimit {
            percentile: p,
            max_ms: m,
        };
        let step = |metric: &str, th: f64| Criteria {
            step_criteria: vec![Criterion {
                metric: metric.into(),
                op: "max".into(),
                threshold: th,
                target: "a".into(),
            }],
            ..Default::default()
        };
        let ok: Vec<Criteria> = vec![
            Criteria {
                max_mean_ms: Some(3000.0),
                ..Default::default()
            },
            Criteria {
                max_max_ms: Some(60000.0),
                ..Default::default()
            },
            Criteria {
                max_percentiles_ms: vec![pl(90.0, 2500.0), pl(99.9, 8000.0)],
                ..Default::default()
            },
            step("mean_ms", 1200.5),
            step("max_ms", 1200.5),
            step("p90_ms", 1200.5),
            step("p99.9_ms", 1200.5),
            step("p95_ms", 70000.0), // 기존 항목은 면제
        ];
        for (i, c) in ok.iter().enumerate() {
            assert!(
                validate_criteria(c).is_ok(),
                "ok[{i}]: {:?}",
                validate_criteria(c)
            );
        }
        let mean = |v: f64| Criteria {
            max_mean_ms: Some(v),
            ..Default::default()
        };
        let list = |v: Vec<PercentileLimit>| Criteria {
            max_percentiles_ms: v,
            ..Default::default()
        };
        let bad: Vec<(Criteria, &str)> = vec![
            (mean(60000.5), "60000"),
            (mean(-1.0), "60000"),
            (mean(f64::NAN), "60000"),
            (mean(1.0005), "소수 셋째 자리"),
            (
                list((0..11).map(|i| pl(10.0 + i as f64, 1.0)).collect()),
                "10개까지",
            ),
            (list(vec![pl(90.0, 1.0), pl(90.0, 2.0)]), "같은 백분위"),
            (list(vec![pl(95.0, 1.0)]), "위의 최대 p95 칸을 쓰세요"),
            (list(vec![pl(100.0, 1.0)]), "percentile"),
            (list(vec![pl(0.0, 1.0)]), "percentile"),
            (step("p90.0_ms", 1.0), "metric"),
            (step("p100_ms", 1.0), "metric"),
            (step("median_ms", 1.0), "metric"),
            (step("mean_ms", 60001.0), "60000"),
        ];
        for (i, (c, want)) in bad.iter().enumerate() {
            let e = validate_criteria(c).expect_err(&format!("bad[{i}] should fail"));
            assert!(e.contains(want), "bad[{i}]: {e}");
        }
    }

    #[test]
    fn validate_criteria_rejects_bad_error_rate() {
        use crate::store::runs::Criteria;
        assert!(
            validate_criteria(&Criteria {
                max_error_rate: Some(1.5),
                ..Default::default()
            })
            .is_err()
        );
        assert!(
            validate_criteria(&Criteria {
                max_error_rate: Some(f64::NAN),
                ..Default::default()
            })
            .is_err()
        );
    }

    #[test]
    fn validate_criteria_rejects_negative_rps() {
        use crate::store::runs::Criteria;
        assert!(
            validate_criteria(&Criteria {
                min_rps: Some(-1.0),
                ..Default::default()
            })
            .is_err()
        );
    }

    #[test]
    fn validate_criteria_rejects_bad_status_rate_and_window_rps() {
        use crate::store::runs::Criteria;
        // 4xx/5xx rate 범위 밖
        assert!(
            validate_criteria(&Criteria {
                max_5xx_rate: Some(1.5),
                ..Default::default()
            })
            .is_err()
        );
        assert!(
            validate_criteria(&Criteria {
                max_4xx_rate: Some(-0.1),
                ..Default::default()
            })
            .is_err()
        );
        assert!(
            validate_criteria(&Criteria {
                max_5xx_rate: Some(f64::NAN),
                ..Default::default()
            })
            .is_err()
        );
        // min_window_rps 음수/비유한
        assert!(
            validate_criteria(&Criteria {
                min_window_rps: Some(-1.0),
                ..Default::default()
            })
            .is_err()
        );
        assert!(
            validate_criteria(&Criteria {
                min_window_rps: Some(f64::INFINITY),
                ..Default::default()
            })
            .is_err()
        );
        // 정상값 통과(rate 0..1, count 임의 u64, warmup 임의 u32)
        assert!(
            validate_criteria(&Criteria {
                max_4xx_rate: Some(0.0),
                max_5xx_rate: Some(0.05),
                max_4xx_count: Some(0),
                max_5xx_count: Some(100),
                min_window_rps: Some(50.0),
                rps_warmup_seconds: Some(5),
                ..Default::default()
            })
            .is_ok()
        );
    }

    #[test]
    fn validate_criteria_step_ranges() {
        use crate::store::runs::{Criteria, Criterion};
        let mk = |metric: &str, op: &str, threshold: f64| Criteria {
            step_criteria: vec![Criterion {
                metric: metric.into(),
                op: op.into(),
                threshold,
                target: "A".into(),
            }],
            ..Default::default()
        };
        // 정상
        assert!(validate_criteria(&mk("p95_ms", "max", 300.0)).is_ok());
        assert!(validate_criteria(&mk("error_rate", "min", 0.0)).is_ok());
        // 미지원 metric
        assert!(validate_criteria(&mk("rps", "max", 1.0)).is_err());
        // 미지원 op
        assert!(validate_criteria(&mk("p95_ms", "lt", 1.0)).is_err());
        // rate > 1
        assert!(validate_criteria(&mk("4xx_rate", "max", 1.5)).is_err());
        // 음수 ms
        assert!(validate_criteria(&mk("p95_ms", "max", -1.0)).is_err());
        // NaN
        assert!(validate_criteria(&mk("p95_ms", "max", f64::NAN)).is_err());
        // 빈 target
        assert!(
            validate_criteria(&Criteria {
                step_criteria: vec![Criterion {
                    metric: "p95_ms".into(),
                    op: "max".into(),
                    threshold: 1.0,
                    target: "  ".into()
                }],
                ..Default::default()
            })
            .is_err()
        );
    }

    #[test]
    fn validate_step_criteria_targets_checks_http_leaf_existence() {
        use crate::store::runs::{Criteria, Criterion, Profile};
        // 중첩(loop do:) http leaf까지 잡혀야 한다.
        let yaml = r#"
version: 1
name: t
steps:
  - id: 0AAAAAAAAAAAAAAAAAAAAAAAA1
    type: http
    name: top
    request: { method: GET, url: "http://x/a" }
  - id: 0AAAAAAAAAAAAAAAAAAAAAAAA2
    type: loop
    name: lp
    repeat: 2
    do:
      - id: 0AAAAAAAAAAAAAAAAAAAAAAAA3
        type: http
        name: inner
        request: { method: GET, url: "http://x/b" }
"#;
        fn profile_with(criteria: Option<Criteria>) -> Profile {
            Profile {
                vus: 1,
                ramp_up_seconds: 0,
                duration_seconds: 1,
                loop_breakdown_cap: 256,
                http_timeout_seconds: 30,
                data_binding: None,
                data_bindings: vec![],
                criteria,
                think_time: None,
                think_seed: None,
                target_rps: None,
                max_in_flight: None,
                stages: None,
                measure_phases: false,
                vu_stages: None,
                ramp_down: None,
                graceful_ramp_down_seconds: None,
                connect_timeout_seconds: None,
                worker_count: None,
                apply_scenario_think_time: true,
                stair: None,
                steady: None,
                jennifer: None,
                latency_basis: None,
                setup_share: None,
                request_mix: None,
                connection_mode: None,
            }
        }
        let mk = |target: &str| {
            profile_with(Some(Criteria {
                step_criteria: vec![Criterion {
                    metric: "p95_ms".into(),
                    op: "max".into(),
                    threshold: 1.0,
                    target: target.into(),
                }],
                ..Default::default()
            }))
        };
        // 최상위 http leaf OK
        assert!(validate_step_criteria_targets(&mk("0AAAAAAAAAAAAAAAAAAAAAAAA1"), yaml).is_ok());
        // 중첩 http leaf OK
        assert!(validate_step_criteria_targets(&mk("0AAAAAAAAAAAAAAAAAAAAAAAA3"), yaml).is_ok());
        // loop 컨테이너 id는 http leaf 아님 → 거부
        assert!(validate_step_criteria_targets(&mk("0AAAAAAAAAAAAAAAAAAAAAAAA2"), yaml).is_err());
        // 없는 id → 거부
        assert!(validate_step_criteria_targets(&mk("NOPE"), yaml).is_err());
        // step_criteria 비면 시나리오 파싱 없이 Ok(빈 yaml이어도)
        assert!(validate_step_criteria_targets(&profile_with(None), "").is_ok());
        // 흐름 안 http leaf도 대상이 된다.
        let in_flow = r#"
version: 1
name: t
steps:
  - id: 0AAAAAAAAAAAAAAAAAAAAAAAB1
    type: mix
    name: m
    flows:
      - name: one
        steps:
          - { id: 0AAAAAAAAAAAAAAAAAAAAAAAB2, type: http, name: inner, request: { method: GET, url: "http://x/" } }
"#;
        assert!(validate_step_criteria_targets(&mk("0AAAAAAAAAAAAAAAAAAAAAAAB2"), in_flow).is_ok());
        assert!(
            validate_step_criteria_targets(&mk("0AAAAAAAAAAAAAAAAAAAAAAAB1"), in_flow).is_err()
        );
    }

    #[tokio::test]
    async fn unique_accepted_when_rows_meet_worker_count() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        // 2 rows; capacity 1 + vus 2 → N = 2; rows 2 >= 2 → Ok(Some(meta)).
        let dataset_id = crate::store::datasets::insert(
            &db,
            "d",
            &["c".to_string()],
            &[vec!["a".to_string()], vec!["b".to_string()]],
            0,
        )
        .await
        .unwrap();
        let state = state_with(db, 1).await;
        let metas = validate_run_config(&state, &unique_profile(dataset_id, 2))
            .await
            .unwrap();
        assert!(
            !metas.is_empty(),
            "valid unique binding returns the dataset meta"
        );
    }

    #[tokio::test]
    async fn rejects_out_of_range_http_timeout() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let state = state_with(db, 1).await;
        let mut p = Profile {
            vus: 2,
            ramp_up_seconds: 0,
            duration_seconds: 5,
            loop_breakdown_cap: 256,
            data_binding: None,
            data_bindings: vec![],
            criteria: None,
            http_timeout_seconds: 0,
            think_time: None,
            think_seed: None,
            target_rps: None,
            max_in_flight: None,
            stages: None,
            measure_phases: false,
            vu_stages: None,
            ramp_down: None,
            graceful_ramp_down_seconds: None,
            connect_timeout_seconds: None,
            worker_count: None,
            apply_scenario_think_time: true,
            stair: None,
            steady: None,
            jennifer: None,
            latency_basis: None,
            setup_share: None,
            request_mix: None,
            connection_mode: None,
        };
        let err = validate_run_config(&state, &p).await.unwrap_err();
        assert!(matches!(err, ApiError::BadRequest(_)), "0 must be rejected");
        p.http_timeout_seconds = 601;
        let err = validate_run_config(&state, &p).await.unwrap_err();
        assert!(
            matches!(err, ApiError::BadRequest(_)),
            ">600 must be rejected"
        );
        // Inclusive boundaries must be accepted (guards against an off-by-one flip).
        p.http_timeout_seconds = 1;
        assert!(
            validate_run_config(&state, &p).await.is_ok(),
            "1 must be accepted"
        );
        p.http_timeout_seconds = 600;
        assert!(
            validate_run_config(&state, &p).await.is_ok(),
            "600 must be accepted"
        );
    }

    #[test]
    fn old_profile_json_without_http_timeout_defaults_to_30() {
        // profile_json rows persisted before S-A have no http_timeout_seconds key.
        let json = serde_json::json!({ "vus": 2, "duration_seconds": 5 });
        let p: Profile = serde_json::from_value(json).expect("deserializes with serde default");
        assert_eq!(p.http_timeout_seconds, 30);
    }

    fn think_profile(think_time: Option<handicap_engine::ThinkTime>) -> Profile {
        Profile {
            vus: 2,
            ramp_up_seconds: 0,
            duration_seconds: 5,
            loop_breakdown_cap: 256,
            http_timeout_seconds: 30,
            data_binding: None,
            data_bindings: vec![],
            criteria: None,
            think_time,
            think_seed: None,
            target_rps: None,
            max_in_flight: None,
            stages: None,
            measure_phases: false,
            vu_stages: None,
            ramp_down: None,
            graceful_ramp_down_seconds: None,
            connect_timeout_seconds: None,
            worker_count: None,
            apply_scenario_think_time: true,
            stair: None,
            steady: None,
            jennifer: None,
            latency_basis: None,
            setup_share: None,
            request_mix: None,
            connection_mode: None,
        }
    }

    #[tokio::test]
    async fn validate_rejects_think_time_min_gt_max() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let state = state_with(db, 1).await;
        let p = think_profile(Some(handicap_engine::ThinkTime {
            min_ms: 500,
            max_ms: 100,
        }));
        let err = validate_run_config(&state, &p).await.unwrap_err();
        assert!(
            matches!(err, ApiError::BadRequest(_)),
            "min > max must be rejected"
        );
    }

    #[tokio::test]
    async fn validate_rejects_think_time_max_over_600000() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let state = state_with(db, 1).await;
        let p = think_profile(Some(handicap_engine::ThinkTime {
            min_ms: 0,
            max_ms: 600_001,
        }));
        let err = validate_run_config(&state, &p).await.unwrap_err();
        assert!(
            matches!(err, ApiError::BadRequest(_)),
            "max > 600000 must be rejected"
        );
    }

    fn ol_profile() -> Profile {
        Profile {
            vus: 0,
            ramp_up_seconds: 0,
            duration_seconds: 10,
            loop_breakdown_cap: 256,
            http_timeout_seconds: 30,
            data_binding: None,
            data_bindings: vec![],
            criteria: None,
            think_time: None,
            think_seed: None,
            target_rps: Some(100),
            max_in_flight: Some(16),
            stages: None,
            measure_phases: false,
            vu_stages: None,
            ramp_down: None,
            graceful_ramp_down_seconds: None,
            connect_timeout_seconds: None,
            worker_count: None,
            apply_scenario_think_time: true,
            stair: None,
            steady: None,
            jennifer: None,
            latency_basis: None,
            setup_share: None,
            request_mix: None,
            connection_mode: None,
        }
    }

    #[tokio::test]
    async fn validate_open_loop_requires_max_in_flight_and_rejects_conflicts() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let state = state_with(db, 2000).await;
        assert!(validate_run_config(&state, &ol_profile()).await.is_ok());

        let no_cap = Profile {
            max_in_flight: None,
            ..ol_profile()
        };
        assert!(validate_run_config(&state, &no_cap).await.is_err());

        let ramp = Profile {
            ramp_up_seconds: 5,
            ..ol_profile()
        };
        assert!(validate_run_config(&state, &ramp).await.is_err());

        let tt = Profile {
            think_time: Some(handicap_engine::ThinkTime {
                min_ms: 100,
                max_ms: 100,
            }),
            ..ol_profile()
        };
        assert!(validate_run_config(&state, &tt).await.is_err());

        let huge = Profile {
            max_in_flight: Some(10_001),
            ..ol_profile()
        };
        assert!(validate_run_config(&state, &huge).await.is_err());

        let bad_rps = Profile {
            target_rps: Some(0),
            ..ol_profile()
        };
        assert!(validate_run_config(&state, &bad_rps).await.is_err());

        let zero_dur = Profile {
            duration_seconds: 0,
            ..ol_profile()
        };
        assert!(validate_run_config(&state, &zero_dur).await.is_err());

        let rps_over = Profile {
            target_rps: Some(1_000_001),
            ..ol_profile()
        };
        assert!(validate_run_config(&state, &rps_over).await.is_err());

        let rps_max = Profile {
            target_rps: Some(1_000_000),
            ..ol_profile()
        };
        assert!(validate_run_config(&state, &rps_max).await.is_ok());
    }

    #[tokio::test]
    async fn worker_count_validation() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let state = state_with(db, 2000).await; // capacity는 worker_count 검증과 무관(직접 임계)

        // #1 worker_count는 open-loop 전용: closed-loop에 w>1 → Err
        let mut closed = ol_profile();
        closed.target_rps = None; // closed-loop
        closed.vus = 2;
        closed.max_in_flight = None;
        closed.worker_count = Some(2);
        let Err(ApiError::BadRequest(text)) = validate_run_config(&state, &closed).await else {
            panic!("closed-loop worker_count=2는 400이어야 한다");
        };
        assert_eq!(
            text,
            "worker_count는 도착률 방식(고정·곡선·계단·요청별) 전용입니다 — \
             closed-loop은 vus로 워커 수가 정해집니다"
        );

        // #2 범위: 0·65 → Err
        let mut w0 = ol_profile();
        w0.worker_count = Some(0);
        assert!(validate_run_config(&state, &w0).await.is_err());
        let mut w65 = ol_profile();
        w65.worker_count = Some(65);
        w65.max_in_flight = Some(65);
        w65.target_rps = Some(1000);
        assert!(validate_run_config(&state, &w65).await.is_err());

        // #3 슬롯 충분: max_in_flight < w → Err (w=3, mif=2)
        let mut slots = ol_profile(); // ol_profile: target_rps=Some, max_in_flight=Some
        slots.worker_count = Some(3);
        slots.max_in_flight = Some(2);
        slots.target_rps = Some(1000);
        assert!(validate_run_config(&state, &slots).await.is_err());

        // #4 레이트 충분(고정): target_rps < w → Err (w=3, rps=2)
        let mut rate = ol_profile();
        rate.worker_count = Some(3);
        rate.max_in_flight = Some(10);
        rate.target_rps = Some(2);
        assert!(validate_run_config(&state, &rate).await.is_err());

        // #5 open-loop + vus>0 → Err (리다이렉트)
        let mut volu = ol_profile();
        volu.vus = 1;
        assert!(validate_run_config(&state, &volu).await.is_err());

        // OK: open-loop + vus=0 + worker_count=2 + 충분한 slots/rate
        let mut ok = ol_profile();
        ok.worker_count = Some(2);
        ok.max_in_flight = Some(10);
        ok.target_rps = Some(1000);
        ok.vus = 0;
        assert!(validate_run_config(&state, &ok).await.is_ok());

        // OK: 곡선모드 stage.target < w 면제 (w=3, stages target 2)
        let mut curve = ol_profile();
        curve.target_rps = None;
        curve.duration_seconds = 0;
        curve.stages = Some(vec![handicap_engine::Stage {
            target: 2,
            duration_seconds: 5,
        }]);
        curve.max_in_flight = Some(10);
        curve.worker_count = Some(3);
        assert!(validate_run_config(&state, &curve).await.is_ok());

        // OK: closed-loop w=None·vus>0 무영향
        let mut closed_ok = ol_profile();
        closed_ok.target_rps = None;
        closed_ok.max_in_flight = None;
        closed_ok.vus = 2;
        closed_ok.worker_count = None;
        assert!(validate_run_config(&state, &closed_ok).await.is_ok());
    }

    #[tokio::test]
    async fn validate_accepts_think_time_in_range_and_none() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let state = state_with(db, 1).await;
        // In-range range accepted.
        let p = think_profile(Some(handicap_engine::ThinkTime {
            min_ms: 100,
            max_ms: 500,
        }));
        assert!(
            validate_run_config(&state, &p).await.is_ok(),
            "{{100,500}} must be accepted"
        );
        // Absent think_time accepted.
        let p = think_profile(None);
        assert!(
            validate_run_config(&state, &p).await.is_ok(),
            "None think_time must be accepted"
        );
        // Inclusive upper boundary accepted (guards off-by-one).
        let p = think_profile(Some(handicap_engine::ThinkTime {
            min_ms: 0,
            max_ms: 600_000,
        }));
        assert!(
            validate_run_config(&state, &p).await.is_ok(),
            "max == 600000 must be accepted"
        );
    }

    #[test]
    fn needs_open_loop_totals_gate() {
        let closed = Profile {
            target_rps: None,
            stages: None,
            ..ol_profile()
        };
        assert!(!needs_open_loop_totals(&closed, 5));
        let open = ol_profile();
        assert!(!needs_open_loop_totals(&open, 0));
        assert!(needs_open_loop_totals(&open, 1));
        let stages_only = Profile {
            target_rps: None,
            stages: Some(vec![handicap_engine::Stage {
                target: 100,
                duration_seconds: 5,
            }]),
            ..ol_profile()
        };
        assert!(needs_open_loop_totals(&stages_only, 1));
    }

    #[test]
    fn is_open_loop_predicate() {
        let mut p = Profile {
            target_rps: None,
            stages: None,
            ..ol_profile()
        };
        assert!(!p.is_open_loop());
        p.target_rps = Some(100);
        assert!(p.is_open_loop());
        p.target_rps = None;
        p.stages = Some(vec![]); // empty == absent
        assert!(!p.is_open_loop());
        p.stages = Some(vec![handicap_engine::Stage {
            target: 100,
            duration_seconds: 5,
        }]);
        assert!(p.is_open_loop());
    }

    #[tokio::test]
    async fn validate_stages_curve_rejects_conflicts_and_bounds() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let state = state_with(db, 2000).await;
        let curve = || Profile {
            target_rps: None,
            vus: 0,
            duration_seconds: 0,
            max_in_flight: Some(50),
            stages: Some(vec![handicap_engine::Stage {
                target: 200,
                duration_seconds: 30,
            }]),
            ..ol_profile()
        };
        // valid: stages + max_in_flight only
        assert!(validate_run_config(&state, &curve()).await.is_ok());
        // stages + target_rps → conflict
        assert!(
            validate_run_config(
                &state,
                &Profile {
                    target_rps: Some(100),
                    ..curve()
                }
            )
            .await
            .is_err()
        );
        // stages + duration_seconds>0
        assert!(
            validate_run_config(
                &state,
                &Profile {
                    duration_seconds: 10,
                    ..curve()
                }
            )
            .await
            .is_err()
        );
        // stages + ramp_up_seconds>0
        assert!(
            validate_run_config(
                &state,
                &Profile {
                    ramp_up_seconds: 5,
                    ..curve()
                }
            )
            .await
            .is_err()
        );
        // stages + run-level think_time
        assert!(
            validate_run_config(
                &state,
                &Profile {
                    think_time: Some(handicap_engine::ThinkTime {
                        min_ms: 100,
                        max_ms: 100,
                    }),
                    ..curve()
                }
            )
            .await
            .is_err()
        );
        // stages + no max_in_flight
        assert!(
            validate_run_config(
                &state,
                &Profile {
                    max_in_flight: None,
                    ..curve()
                }
            )
            .await
            .is_err()
        );
        // all stage targets 0 → no load
        assert!(
            validate_run_config(
                &state,
                &Profile {
                    stages: Some(vec![handicap_engine::Stage {
                        target: 0,
                        duration_seconds: 30,
                    }]),
                    ..curve()
                }
            )
            .await
            .is_err()
        );
        // stage duration_seconds == 0
        assert!(
            validate_run_config(
                &state,
                &Profile {
                    stages: Some(vec![handicap_engine::Stage {
                        target: 200,
                        duration_seconds: 0,
                    }]),
                    ..curve()
                }
            )
            .await
            .is_err()
        );
    }

    // ── VU curve helpers ──────────────────────────────────────────────────────

    /// VU curve 검증용 base: ol_profile()에서 open-loop/closed-fixed 필드를 무효화.
    fn curve_profile(stages: Vec<handicap_engine::Stage>) -> Profile {
        Profile {
            vus: 0,
            duration_seconds: 0,
            ramp_up_seconds: 0,
            target_rps: None,
            max_in_flight: None,
            vu_stages: Some(stages),
            ..ol_profile()
        }
    }

    #[test]
    fn fanout_worker_count_vu_curve_uses_peak() {
        // vu_curve N = ceil(peak / capacity), peak = max(vu_stages.target).
        let p = curve_profile(vec![
            handicap_engine::Stage {
                target: 10,
                duration_seconds: 5,
            },
            handicap_engine::Stage {
                target: 50,
                duration_seconds: 5,
            },
        ]);
        assert_eq!(fanout_worker_count(&p, 50), 1, "peak <= capacity → N=1");
        assert_eq!(fanout_worker_count(&p, 25), 2, "ceil(50/25)");
        assert_eq!(fanout_worker_count(&p, 20), 3, "ceil(50/20)");
    }

    #[test]
    fn is_vu_curve_predicate() {
        let mut p = curve_profile(vec![handicap_engine::Stage {
            target: 5,
            duration_seconds: 10,
        }]);
        assert!(p.is_vu_curve());
        assert!(!p.is_open_loop()); // vu_stages는 is_open_loop에 영향 없음
        assert_eq!(p.vu_curve_max(), 5);
        p.vu_stages = Some(vec![]); // Some(vec![]) ≡ absent (S-D 미러)
        assert!(!p.is_vu_curve());
        p.vu_stages = None;
        assert!(!p.is_vu_curve());
    }

    #[tokio::test]
    async fn validate_vu_curve_rejects_conflicts_and_bounds() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let state = state_with(db, 2000).await;
        let one_stage = vec![handicap_engine::Stage {
            target: 5,
            duration_seconds: 10,
        }];

        // ① vu_stages + target_rps → conflict
        let err = validate_run_config(
            &state,
            &Profile {
                target_rps: Some(10),
                ..curve_profile(one_stage.clone())
            },
        )
        .await
        .unwrap_err();
        assert!(
            matches!(&err, ApiError::BadRequest(m) if m.contains("vu_stages와 target_rps")),
            "① expected vu_stages와 target_rps conflict, got {err:?}"
        );

        // ② vu_stages + max_in_flight → conflict
        let err = validate_run_config(
            &state,
            &Profile {
                max_in_flight: Some(10),
                ..curve_profile(one_stage.clone())
            },
        )
        .await
        .unwrap_err();
        assert!(
            matches!(&err, ApiError::BadRequest(m) if m.contains("max_in_flight")),
            "② expected max_in_flight conflict, got {err:?}"
        );

        // ③ vu_stages + stages (RPS curve) → conflict
        let err = validate_run_config(
            &state,
            &Profile {
                stages: Some(vec![handicap_engine::Stage {
                    target: 10,
                    duration_seconds: 10,
                }]),
                ..curve_profile(one_stage.clone())
            },
        )
        .await
        .unwrap_err();
        assert!(
            matches!(&err, ApiError::BadRequest(m) if m.contains("stages(RPS 곡선)")),
            "③ expected stages conflict, got {err:?}"
        );

        // ④ vu_stages + ramp_up_seconds → conflict
        let err = validate_run_config(
            &state,
            &Profile {
                ramp_up_seconds: 5,
                ..curve_profile(one_stage.clone())
            },
        )
        .await
        .unwrap_err();
        assert!(
            matches!(&err, ApiError::BadRequest(m) if m.contains("ramp_up_seconds")),
            "④ expected ramp_up_seconds conflict, got {err:?}"
        );

        // ⑤ vu_stages + duration_seconds → conflict
        let err = validate_run_config(
            &state,
            &Profile {
                duration_seconds: 10,
                ..curve_profile(one_stage.clone())
            },
        )
        .await
        .unwrap_err();
        assert!(
            matches!(&err, ApiError::BadRequest(m) if m.contains("duration_seconds")),
            "⑤ expected duration_seconds conflict, got {err:?}"
        );

        // ⑥ vu_stages + vus → conflict
        let err = validate_run_config(
            &state,
            &Profile {
                vus: 5,
                ..curve_profile(one_stage.clone())
            },
        )
        .await
        .unwrap_err();
        assert!(
            matches!(&err, ApiError::BadRequest(m) if m.contains("vus를 비워야")),
            "⑥ expected vus conflict, got {err:?}"
        );

        // ⑦a stage duration_seconds == 0
        let err = validate_run_config(
            &state,
            &curve_profile(vec![handicap_engine::Stage {
                target: 5,
                duration_seconds: 0,
            }]),
        )
        .await
        .unwrap_err();
        assert!(
            matches!(&err, ApiError::BadRequest(m) if m.contains("duration_seconds must be >= 1")),
            "⑦a expected duration_seconds>=1, got {err:?}"
        );

        // ⑦b stage target > capacity(2000) now validate-passes (fans out non-pool, not rejected); N arithmetic is covered by fanout_worker_count_vu_curve_uses_peak.
        assert!(
            validate_run_config(
                &state,
                &curve_profile(vec![handicap_engine::Stage {
                    target: 2001,
                    duration_seconds: 10,
                }]),
            )
            .await
            .is_ok(),
            "⑦b B9: peak>capacity fans out non-pool, not rejected"
        );

        // ⑧ all stage targets == 0
        let err = validate_run_config(
            &state,
            &curve_profile(vec![handicap_engine::Stage {
                target: 0,
                duration_seconds: 10,
            }]),
        )
        .await
        .unwrap_err();
        assert!(
            matches!(&err, ApiError::BadRequest(m) if m.contains("0보다 커야")),
            "⑧ expected target>0, got {err:?}"
        );

        // ⑨ ramp_down without vu_stages → rejected (vu-curve 전용 노브)
        let err = validate_run_config(
            &state,
            &Profile {
                // closed-loop fixed: vus/duration set, no vu_stages
                vus: 5,
                duration_seconds: 10,
                ramp_down: Some(handicap_engine::RampDown::Graceful),
                vu_stages: None,
                ..ol_profile()
            },
        )
        .await
        .unwrap_err();
        assert!(
            matches!(&err, ApiError::BadRequest(m) if m.contains("VU 곡선") && m.contains("전용")),
            "⑨ expected ramp_down VU-curve-only, got {err:?}"
        );

        // 유효 통과: vus=0, duration=0, ramp_up=0 + vu_stages + ramp_down Immediate
        assert!(
            validate_run_config(
                &state,
                &Profile {
                    ramp_down: Some(handicap_engine::RampDown::Immediate),
                    ..curve_profile(vec![
                        handicap_engine::Stage {
                            target: 5,
                            duration_seconds: 10,
                        },
                        handicap_engine::Stage {
                            target: 1,
                            duration_seconds: 10,
                        },
                    ])
                }
            )
            .await
            .is_ok(),
            "valid vu_stages+ramp_down must be accepted"
        );
    }

    /// B9 + capacity-from-settings: worker capacity flows from SettingsState (not
    /// coord) into validate, where it drives the fan-out worker count N. A curve
    /// whose peak exceeds a lowered capacity now FANS OUT (N=ceil(peak/cap)) instead
    /// of rejecting; with a Unique binding, that capacity-driven N gates the
    /// row-count floor. (was lowered_capacity_settings_enforced_at_validation — B9
    /// removed the single-worker rejection this used to assert.)
    #[tokio::test]
    async fn lowered_capacity_settings_drives_fanout_not_rejection() {
        // cap=2 seeded in SettingsState. Hold the Unique dataset at 1 row so the
        // same lowered capacity gates differently purely via N: peak 3 → N=ceil(3/2)=2,
        // rows 1 < 2 → reject; peak 2 → N=1, rows 1 >= 1 → ok. Would FAIL if
        // fanout_worker_count ignored capacity (peak 3 would then be N=1 → pass).
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let dataset_id = crate::store::datasets::insert(
            &db,
            "d",
            &["c".to_string()],
            &[vec!["a".to_string()]],
            0,
        )
        .await
        .unwrap();
        let state = state_with(db, 2).await;
        assert!(
            matches!(
                validate_run_config(&state, &unique_curve_profile(dataset_id.clone(), 3)).await,
                Err(ApiError::BadRequest(_))
            ),
            "peak 3 @ cap 2 → N=2; unique rows 1 < 2 must reject (capacity drove N)"
        );
        assert!(
            validate_run_config(&state, &unique_curve_profile(dataset_id, 2))
                .await
                .is_ok(),
            "peak 2 @ cap 2 → N=1; unique rows 1 >= 1 must pass"
        );
    }

    /// R7: pool mode defers the capacity check to spawn_run (409), so validate
    /// must NOT reject a curve whose peak exceeds the single-worker capacity.
    #[tokio::test]
    async fn validate_vu_curve_pool_defers_to_guard() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        // capacity=2000 via state_with; curve peak=5000 > 2000.
        let state = state_with(db, 2000).await;
        state.coord.set_pool_mode(true);
        let p = curve_profile(vec![handicap_engine::Stage {
            target: 5000,
            duration_seconds: 10,
        }]);
        assert!(
            validate_run_config(&state, &p).await.is_ok(),
            "pool mode: peak>capacity must pass validate (409 deferred to spawn_run)"
        );
    }

    /// B9: non-pool mode now FANS OUT a curve whose peak exceeds single-worker
    /// capacity (N = ceil(peak/cap)) instead of rejecting. (was validate_vu_curve_nonpool_rejects)
    #[tokio::test]
    async fn validate_vu_curve_nonpool_fans_out() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let state = state_with(db, 2000).await; // pool_mode false; peak 5000 > 2000 → N=3
        let p = curve_profile(vec![handicap_engine::Stage {
            target: 5000,
            duration_seconds: 10,
        }]);
        assert!(
            validate_run_config(&state, &p).await.is_ok(),
            "non-pool: peak>capacity now fans out (N=ceil(peak/cap)), not rejected"
        );
    }

    fn unique_curve_profile(dataset_id: String, peak: u32) -> Profile {
        Profile {
            data_binding: Some(DataBinding {
                dataset_id,
                policy: BindingPolicy::Unique,
                mappings: vec![],
            }),
            ..curve_profile(vec![handicap_engine::Stage {
                target: peak,
                duration_seconds: 5,
            }])
        }
    }

    #[tokio::test]
    async fn nonpool_vu_curve_unique_rows_lt_workers_rejected() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        // 1 row; cap 25, peak 50 → N = ceil(50/25) = 2; rows 1 < 2 → reject (R4).
        let dataset_id = crate::store::datasets::insert(
            &db,
            "d",
            &["c".to_string()],
            &[vec!["a".to_string()]],
            0,
        )
        .await
        .unwrap();
        let state = state_with(db, 25).await;
        assert!(
            matches!(
                validate_run_config(&state, &unique_curve_profile(dataset_id, 50)).await,
                Err(ApiError::BadRequest(_))
            ),
            "curve peak 50 @ cap 25 → N=2; unique rows 1 < 2 must reject"
        );
    }

    #[tokio::test]
    async fn nonpool_vu_curve_unique_rows_ge_workers_ok() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        // 2 rows; cap 25, peak 50 → N=2; rows 2 >= 2 → ok.
        let dataset_id = crate::store::datasets::insert(
            &db,
            "d",
            &["c".to_string()],
            &[vec!["a".to_string()], vec!["b".to_string()]],
            0,
        )
        .await
        .unwrap();
        let state = state_with(db, 25).await;
        assert!(
            validate_run_config(&state, &unique_curve_profile(dataset_id, 50))
                .await
                .is_ok(),
            "curve peak 50 @ cap 25 → N=2; unique rows 2 >= 2 must pass"
        );
    }

    // ── graceful ramp-down cap (spec §7.2, B9) ──────────────────────────────

    #[tokio::test]
    async fn graceful_cap_rejected_when_not_vu_curve() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let state = state_with(db, 0).await;
        let mut p = ol_profile(); // fixed (not vu-curve)
        p.graceful_ramp_down_seconds = Some(5);
        let err = validate_run_config(&state, &p).await.unwrap_err();
        assert!(
            matches!(err, ApiError::BadRequest(ref m) if m.contains("vu_stages")),
            "reject cap outside vu-curve: {err:?}"
        );
    }

    #[tokio::test]
    async fn graceful_cap_rejected_with_immediate() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let state = state_with(db, 0).await;
        let mut p = curve_profile(vec![
            handicap_engine::Stage {
                target: 3,
                duration_seconds: 2,
            },
            handicap_engine::Stage {
                target: 0,
                duration_seconds: 2,
            },
        ]);
        p.ramp_down = Some(handicap_engine::RampDown::Immediate);
        p.graceful_ramp_down_seconds = Some(5);
        let err = validate_run_config(&state, &p).await.unwrap_err();
        assert!(
            matches!(err, ApiError::BadRequest(ref m) if m.contains("graceful")),
            "reject cap with immediate: {err:?}"
        );
    }

    #[tokio::test]
    async fn graceful_cap_rejected_when_zero() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let state = state_with(db, 0).await;
        let mut p = curve_profile(vec![
            handicap_engine::Stage {
                target: 3,
                duration_seconds: 2,
            },
            handicap_engine::Stage {
                target: 0,
                duration_seconds: 2,
            },
        ]);
        p.graceful_ramp_down_seconds = Some(0);
        let err = validate_run_config(&state, &p).await.unwrap_err();
        assert!(
            matches!(err, ApiError::BadRequest(ref m) if m.contains("1 이상")),
            "reject cap=0: {err:?}"
        );
    }

    #[tokio::test]
    async fn graceful_cap_accepted_on_graceful_vu_curve() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let state = state_with(db, 0).await;
        let mut p = curve_profile(vec![
            handicap_engine::Stage {
                target: 3,
                duration_seconds: 2,
            },
            handicap_engine::Stage {
                target: 0,
                duration_seconds: 2,
            },
        ]); // ramp_down None(=graceful)
        p.graceful_ramp_down_seconds = Some(10);
        assert!(validate_run_config(&state, &p).await.is_ok());
    }

    // ── connect_timeout_seconds (E3 Task 3, spec §3.4) ──────────────────────

    // Minimal closed profile literal helper (fill remaining required fields).
    fn closed_min() -> Profile {
        Profile {
            vus: 1,
            ramp_up_seconds: 0,
            duration_seconds: 10,
            loop_breakdown_cap: 256,
            http_timeout_seconds: 30,
            data_binding: None,
            data_bindings: vec![],
            criteria: None,
            think_time: None,
            think_seed: None,
            target_rps: None,
            max_in_flight: None,
            stages: None,
            measure_phases: false,
            vu_stages: None,
            ramp_down: None,
            graceful_ramp_down_seconds: None,
            connect_timeout_seconds: None,
            worker_count: None,
            apply_scenario_think_time: true,
            stair: None,
            steady: None,
            jennifer: None,
            latency_basis: None,
            setup_share: None,
            request_mix: None,
            connection_mode: None,
        }
    }

    #[tokio::test]
    async fn connect_timeout_zero_is_rejected() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let state = state_with(db, 0).await;
        let mut p = closed_min();
        p.http_timeout_seconds = 30;
        p.connect_timeout_seconds = Some(0);
        let err = validate_run_config(&state, &p).await.unwrap_err();
        assert!(
            matches!(&err, ApiError::BadRequest(m) if m.contains("between 1 and 600")),
            "got {err:?}"
        );
    }

    #[tokio::test]
    async fn connect_timeout_over_600_is_rejected() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let state = state_with(db, 0).await;
        let mut p = closed_min();
        p.http_timeout_seconds = 600;
        p.connect_timeout_seconds = Some(601);
        let err = validate_run_config(&state, &p).await.unwrap_err();
        assert!(
            matches!(&err, ApiError::BadRequest(m) if m.contains("between 1 and 600")),
            "got {err:?}"
        );
    }

    #[tokio::test]
    async fn connect_timeout_equal_to_http_timeout_is_rejected() {
        // 경계: 같아도 거부(< 강제). 어느 쪽이 먼저 발화할지 보장 못 하면 분류가 무의미.
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let state = state_with(db, 0).await;
        let mut p = closed_min();
        p.http_timeout_seconds = 5;
        p.connect_timeout_seconds = Some(5);
        let err = validate_run_config(&state, &p).await.unwrap_err();
        assert!(
            matches!(&err, ApiError::BadRequest(m) if m.contains("less than http_timeout_seconds")),
            "got {err:?}"
        );
    }

    #[tokio::test]
    async fn connect_timeout_below_http_timeout_is_accepted() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let state = state_with(db, 0).await;
        let mut p = closed_min();
        p.http_timeout_seconds = 5;
        p.connect_timeout_seconds = Some(4);
        assert!(validate_run_config(&state, &p).await.is_ok());
    }

    #[tokio::test]
    async fn connect_timeout_absent_is_accepted() {
        // 미설정 = 오늘과 동일 경로(하위호환 — 기존 프리셋/스케줄이 400을 맞지 않는다).
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let state = state_with(db, 0).await;
        let mut p = closed_min();
        p.connect_timeout_seconds = None;
        assert!(validate_run_config(&state, &p).await.is_ok());
    }

    async fn seed_plain_run(db: &crate::store::Db) -> String {
        let yaml = "version: 1\nname: t\nsteps: []\n";
        let sc: handicap_engine::Scenario = serde_yaml::from_str(yaml).unwrap();
        let scenario = crate::store::scenarios::insert(db, &sc, yaml)
            .await
            .unwrap();
        let mut profile = unique_profile("unused".into(), 1);
        profile.data_binding = None;
        runs::insert(
            db,
            &scenario.id,
            yaml,
            &profile,
            &serde_json::json!({}),
            None,
        )
        .await
        .unwrap()
        .id
    }

    fn pending_assignment() -> crate::grpc::coordinator::PendingAssignment {
        let mut profile = unique_profile("unused".into(), 1);
        profile.data_binding = None;
        crate::grpc::coordinator::PendingAssignment {
            scenario_yaml: "version: 1\nname: t\nsteps: []\n".to_string(),
            profile: crate::grpc::profile::to_proto_profile(&profile, None),
            env: std::collections::HashMap::new(),
            data_bindings: vec![],
            stair: None,
            setup_bundles: None,
            checks_body: false,
            decodes_charset: false,
            failure_fields: None,
            has_mix: false,
        }
    }

    async fn enqueue_expecting(state: &AppState, id: &str, expected: u32) {
        let long = std::time::Duration::from_secs(3600);
        state
            .coord
            .enqueue(
                id.to_string(),
                pending_assignment(),
                expected,
                4,
                None,
                long,
                long,
            )
            .await;
    }

    async fn register_worker(state: &AppState, id: &str, worker: &str) {
        let (tx, _rx) = tokio::sync::mpsc::channel(8);
        state.coord.register(id, worker, tx).await;
    }

    async fn abort_msg(state: &AppState, id: &str) -> (runs::RunStatus, Option<String>) {
        let row = runs::get(&state.db, id).await.unwrap().unwrap();
        (row.status, row.message)
    }

    #[tokio::test]
    async fn abort_run_before_any_worker_leaves_not_started_reason() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let id = seed_plain_run(&db).await;
        let state = state_with(db, 0).await;
        enqueue_expecting(&state, &id, 1).await;
        let code = super::abort_run(State(state.clone()), Path(id.clone()))
            .await
            .unwrap();
        assert_eq!(code, StatusCode::OK);
        let (status, message) = abort_msg(&state, &id).await;
        assert_eq!(status, runs::RunStatus::Aborted);
        assert_eq!(message.as_deref(), Some(runs::ABORT_MSG_NOT_STARTED));
        let (tx, _rx) = tokio::sync::mpsc::channel(8);
        assert!(matches!(
            state.coord.register(&id, "w0", tx).await,
            crate::grpc::coordinator::RegisterOutcome::NoRun
        ));
    }

    #[tokio::test]
    async fn abort_run_with_partial_registration_leaves_partial_reason() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let id = seed_plain_run(&db).await;
        let state = state_with(db, 0).await;
        enqueue_expecting(&state, &id, 2).await;
        register_worker(&state, &id, "w0").await;
        super::abort_run(State(state.clone()), Path(id.clone()))
            .await
            .unwrap();
        let (status, message) = abort_msg(&state, &id).await;
        assert_eq!(status, runs::RunStatus::Aborted);
        assert_eq!(
            message.as_deref(),
            Some("부하기 2대 중 1대만 접속한 상태에서 중단했습니다")
        );
    }

    #[tokio::test]
    async fn abort_run_fully_registered_leaves_no_reason() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let id = seed_plain_run(&db).await;
        let state = state_with(db, 0).await;
        enqueue_expecting(&state, &id, 1).await;
        register_worker(&state, &id, "w0").await;
        super::abort_run(State(state.clone()), Path(id.clone()))
            .await
            .unwrap();
        let (status, message) = abort_msg(&state, &id).await;
        assert_eq!(status, runs::RunStatus::Aborted);
        assert_eq!(message, None);
    }

    #[tokio::test]
    async fn abort_run_does_not_overwrite_finished_run() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let id = seed_plain_run(&db).await;
        runs::set_status(&db, &id, runs::RunStatus::Completed, Some(1), Some(5))
            .await
            .unwrap();
        let state = state_with(db, 0).await;
        let err = super::abort_run(State(state.clone()), Path(id.clone()))
            .await
            .unwrap_err();
        assert!(matches!(err, ApiError::Conflict(_)));
        let (status, _) = abort_msg(&state, &id).await;
        assert_eq!(status, runs::RunStatus::Completed);
    }

    #[tokio::test]
    async fn abort_run_on_already_aborted_run_conflicts() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let id = seed_plain_run(&db).await;
        assert!(
            runs::mark_aborted_if_active(&db, &id, "앱 종료로 중단")
                .await
                .unwrap()
        );
        let state = state_with(db, 0).await;
        let err = super::abort_run(State(state.clone()), Path(id.clone()))
            .await
            .unwrap_err();
        match err {
            ApiError::Conflict(m) => assert!(m.contains("aborted"), "{m}"),
            other => panic!("expected Conflict, got {other:?}"),
        }
        let (_, message) = abort_msg(&state, &id).await;
        assert_eq!(message.as_deref(), Some("앱 종료로 중단"));
    }

    #[tokio::test]
    async fn abort_run_unknown_id_is_not_found() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let state = state_with(db, 0).await;
        let err = super::abort_run(State(state), Path("nope".to_string()))
            .await
            .unwrap_err();
        assert!(matches!(err, ApiError::NotFound));
    }

    #[tokio::test]
    async fn fail_pool_assignment_keeps_finished_run() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let id = seed_plain_run(&db).await;
        runs::set_status(&db, &id, runs::RunStatus::Completed, None, Some(5))
            .await
            .unwrap();
        let coord = CoordinatorState::new(db.clone());
        let err = super::fail_pool_assignment(&coord, &db, &id)
            .await
            .err()
            .expect("오류를 돌려준다");
        assert!(matches!(err, ApiError::Internal(_)));
        let row = runs::get(&db, &id).await.unwrap().unwrap();
        assert_eq!(row.status, runs::RunStatus::Completed);
        assert_eq!(row.message.as_deref(), None);
    }

    #[tokio::test]
    async fn fail_pool_assignment_fails_active_run() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let id = seed_plain_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        let err = super::fail_pool_assignment(&coord, &db, &id)
            .await
            .err()
            .expect("오류를 돌려준다");
        assert!(matches!(err, ApiError::Internal(_)));
        let row = runs::get(&db, &id).await.unwrap().unwrap();
        assert_eq!(row.status, runs::RunStatus::Failed);
        assert_eq!(row.message.as_deref(), Some(super::POOL_ASSIGN_FAILED_MSG));
    }

    #[tokio::test]
    async fn fail_pool_assignment_returns_row_when_aborted() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let id = seed_plain_run(&db).await;
        assert!(runs::abort_if_active(&db, &id).await.unwrap());
        let coord = CoordinatorState::new(db.clone());
        let row = super::fail_pool_assignment(&coord, &db, &id).await.unwrap();
        assert_eq!(row.id, id);
        assert_eq!(row.status, runs::RunStatus::Aborted);
        let after = runs::get(&db, &id).await.unwrap().unwrap();
        assert_eq!(after.status, runs::RunStatus::Aborted);
        assert_eq!(after.message, None);
    }

    // ---- run 생성 도중의 중단: enqueue 뒤 상태 다시 읽기 ----

    #[tokio::test]
    async fn row_if_no_longer_pending_returns_none_for_pending() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let id = seed_plain_run(&db).await;
        let state = state_with(db, 0).await;
        enqueue_expecting(&state, &id, 1).await;
        let got = super::row_if_no_longer_pending(&state, &id, &[])
            .await
            .unwrap();
        assert!(got.is_none());
        let (tx, _rx) = tokio::sync::mpsc::channel(8);
        assert!(matches!(
            state.coord.register(&id, "w0", tx).await,
            crate::grpc::coordinator::RegisterOutcome::Assigned { .. }
        ));
    }

    #[tokio::test]
    async fn row_if_no_longer_pending_tears_down_aborted_run() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let id = seed_plain_run(&db).await;
        let state = state_with(db.clone(), 0).await;
        assert!(runs::abort_if_active(&db, &id).await.unwrap());
        enqueue_expecting(&state, &id, 1).await;
        let row = super::row_if_no_longer_pending(&state, &id, &[])
            .await
            .unwrap()
            .expect("aborted row");
        assert_eq!(row.status, runs::RunStatus::Aborted);
        assert_eq!(row.message.as_deref(), Some(runs::ABORT_MSG_NOT_STARTED));
        let (tx, _rx) = tokio::sync::mpsc::channel(8);
        assert!(matches!(
            state.coord.register(&id, "w0", tx).await,
            crate::grpc::coordinator::RegisterOutcome::NoRun
        ));
    }

    #[tokio::test]
    async fn row_if_no_longer_pending_keeps_existing_reason() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let id = seed_plain_run(&db).await;
        let state = state_with(db.clone(), 0).await;
        assert!(
            runs::mark_aborted_if_active(&db, &id, "앱 종료로 중단")
                .await
                .unwrap()
        );
        enqueue_expecting(&state, &id, 1).await;
        let row = super::row_if_no_longer_pending(&state, &id, &[])
            .await
            .unwrap()
            .expect("aborted row");
        assert_eq!(row.status, runs::RunStatus::Aborted);
        assert_eq!(row.message.as_deref(), Some("앱 종료로 중단"));
    }

    struct CountingDispatcher {
        dispatches: Arc<std::sync::atomic::AtomicUsize>,
        cleanups: Arc<std::sync::atomic::AtomicUsize>,
    }
    #[async_trait::async_trait]
    impl crate::dispatcher::WorkerDispatcher for CountingDispatcher {
        async fn dispatch(&self, _run_id: &str, _worker_count: u32) -> anyhow::Result<()> {
            self.dispatches
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        }
        async fn cleanup(&self, _run_id: &str) -> anyhow::Result<()> {
            self.cleanups
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        }
    }

    async fn state_with_counting(
        db: crate::store::Db,
        capacity: u32,
    ) -> (AppState, Arc<std::sync::atomic::AtomicUsize>) {
        let dispatches = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut state = state_with(db, capacity).await;
        state.dispatcher = Arc::new(CountingDispatcher {
            dispatches: dispatches.clone(),
            cleanups: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
        });
        (state, dispatches)
    }

    /// `runs::insert` 직후 행이 `aborted`가 되게 하는 시험용 트리거(= 생성 도중의 중단).
    async fn abort_on_insert_trigger(db: &crate::store::Db) {
        sqlx::query(
            "CREATE TRIGGER abort_on_insert AFTER INSERT ON runs BEGIN \
             UPDATE runs SET status = 'aborted' WHERE id = NEW.id; END",
        )
        .execute(db)
        .await
        .unwrap();
    }

    async fn plain_scenario(db: &crate::store::Db) -> crate::store::scenarios::ScenarioRow {
        let yaml = "version: 1\nname: t\nsteps: []\n";
        let sc: handicap_engine::Scenario = serde_yaml::from_str(yaml).unwrap();
        crate::store::scenarios::insert(db, &sc, yaml)
            .await
            .unwrap()
    }

    fn plain_profile(vus: u32) -> Profile {
        let mut p = unique_profile("unused".into(), vus);
        p.data_binding = None;
        p
    }

    async fn call_spawn_run(
        state: &AppState,
        scenario: &crate::store::scenarios::ScenarioRow,
        vus: u32,
        force: bool,
    ) -> Result<runs::RunRow, ApiError> {
        super::spawn_run(
            state,
            scenario,
            &plain_profile(vus),
            ValidatedRun {
                metas: vec![],
                mix: None,
            },
            &std::collections::HashMap::new(),
            force,
            None,
        )
        .await
    }

    fn jennifer_profile() -> Profile {
        let mut p = plain_profile(1);
        p.jennifer = Some(crate::jennifer::config::JenniferRunConfig {
            targets: vec![crate::jennifer::config::JenniferTarget {
                connection_id: 1,
                mode: crate::jennifer::config::TargetMode::All,
                domain_ids: vec![],
            }],
        });
        p
    }

    #[tokio::test]
    async fn spawn_run_starts_collector_when_profile_has_jennifer() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let scenario = plain_scenario(&db).await;
        let (state, _) = state_with_counting(db.clone(), 100).await;
        let row = super::spawn_run(
            &state,
            &scenario,
            &jennifer_profile(),
            ValidatedRun {
                metas: vec![],
                mix: None,
            },
            &std::collections::HashMap::new(),
            false,
            None,
        )
        .await
        .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(200);
        let got = loop {
            if let Some(r) = crate::store::jennifer::get_run(&db, &row.id).await.unwrap() {
                break r;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "200ms 안에 run_jennifer 행이 없다"
            );
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        };
        assert_eq!(
            got.note.as_deref(),
            Some(crate::jennifer::NOTE_NO_CONNECTION)
        );
    }

    #[tokio::test]
    async fn spawn_run_without_jennifer_writes_no_row() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let scenario = plain_scenario(&db).await;
        let (state, _) = state_with_counting(db.clone(), 100).await;
        let row = call_spawn_run(&state, &scenario, 1, false).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        assert!(
            crate::store::jennifer::get_run(&db, &row.id)
                .await
                .unwrap()
                .is_none()
        );
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM run_jennifer")
            .fetch_one(&db)
            .await
            .unwrap();
        assert_eq!(n, 0);
    }

    /// 저장 검증을 지나지 않고 DB에 들어간 잘못된 시나리오(본문 검사 줄의 `contains` 빈 값):
    /// run 생성이 한 번 읽어 400으로 막고 run 행을 남기지 않는다.
    #[tokio::test]
    async fn spawn_run_unparsable_scenario_is_400() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let row = plain_scenario(&db).await;
        let bad = "version: 1\nname: t\nsteps:\n  - id: \"01HX0000000000000000000001\"\n    name: s\n    type: http\n    request: { method: GET, url: \"http://x/\" }\n    assert:\n      - body: { op: contains, value: \"\" }\n";
        assert!(handicap_engine::Scenario::from_yaml(bad).is_err());
        sqlx::query("UPDATE scenarios SET yaml = ? WHERE id = ?")
            .bind(bad)
            .bind(&row.id)
            .execute(&db)
            .await
            .unwrap();
        let scenario = scenarios::get(&db, &row.id).await.unwrap().unwrap();
        assert_eq!(scenario.yaml, bad);
        let (state, _) = state_with_counting(db.clone(), 100).await;
        let Err(err) = call_spawn_run(&state, &scenario, 1, false).await else {
            panic!("unparsable scenario must not start");
        };
        assert!(matches!(err, ApiError::Scenario(_)), "{err:?}");
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM runs")
            .fetch_one(&db)
            .await
            .unwrap();
        assert_eq!(n, 0);
    }

    #[tokio::test]
    async fn spawn_run_skips_dispatch_when_aborted_during_create() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let scenario = plain_scenario(&db).await;
        abort_on_insert_trigger(&db).await;
        let (state, dispatches) = state_with_counting(db, 100).await;
        let row = call_spawn_run(&state, &scenario, 1, false).await.unwrap();
        assert_eq!(dispatches.load(std::sync::atomic::Ordering::SeqCst), 0);
        assert_eq!(row.status, runs::RunStatus::Aborted);
        assert_eq!(row.message.as_deref(), Some(runs::ABORT_MSG_NOT_STARTED));
        let (tx, _rx) = tokio::sync::mpsc::channel(8);
        assert!(matches!(
            state.coord.register(&row.id, "w0", tx).await,
            crate::grpc::coordinator::RegisterOutcome::NoRun
        ));
    }

    async fn abort_with_reason_on_insert_trigger(db: &crate::store::Db) {
        sqlx::query(
            "CREATE TRIGGER abort_with_reason_on_insert AFTER INSERT ON runs BEGIN \
             UPDATE runs SET status = 'aborted', message = '앱 종료로 중단' WHERE id = NEW.id; END",
        )
        .execute(db)
        .await
        .unwrap();
    }

    async fn only_run(state: &AppState) -> runs::RunRow {
        let id: String = sqlx::query_scalar("SELECT id FROM runs")
            .fetch_one(&state.db)
            .await
            .unwrap();
        runs::get(&state.db, &id).await.unwrap().unwrap()
    }

    enum BeforeFail {
        Nothing,
        AbortInDb(crate::store::Db),
        AbortViaApi(AppState),
    }

    struct FailingDispatcher {
        before_fail: BeforeFail,
    }
    #[async_trait::async_trait]
    impl crate::dispatcher::WorkerDispatcher for FailingDispatcher {
        async fn dispatch(&self, run_id: &str, _worker_count: u32) -> anyhow::Result<()> {
            match &self.before_fail {
                BeforeFail::Nothing => {}
                BeforeFail::AbortInDb(db) => {
                    assert!(runs::abort_if_active(db, run_id).await.unwrap());
                }
                BeforeFail::AbortViaApi(state) => {
                    super::abort_run(State(state.clone()), Path(run_id.to_string()))
                        .await
                        .unwrap();
                }
            }
            Err(anyhow::anyhow!("simulated dispatch failure"))
        }
        async fn cleanup(&self, _run_id: &str) -> anyhow::Result<()> {
            Ok(())
        }
    }

    async fn state_with_failing_dispatcher(
        db: crate::store::Db,
        make: impl FnOnce(AppState) -> BeforeFail,
    ) -> AppState {
        let mut state = state_with(db, 100).await;
        let before_fail = make(state.clone());
        state.dispatcher = Arc::new(FailingDispatcher { before_fail });
        state
    }

    #[tokio::test]
    async fn dispatch_failure_returns_aborted_row() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let scenario = plain_scenario(&db).await;
        let state = state_with_failing_dispatcher(db.clone(), |_| BeforeFail::AbortInDb(db)).await;
        let row = call_spawn_run(&state, &scenario, 1, false).await.unwrap();
        assert_eq!(row.status, runs::RunStatus::Aborted);
        assert_eq!(row.message, None);
        assert_eq!(only_run(&state).await.message, None);
    }

    #[tokio::test]
    async fn dispatch_failure_after_abort_api_keeps_api_reason() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let scenario = plain_scenario(&db).await;
        let state = state_with_failing_dispatcher(db, BeforeFail::AbortViaApi).await;
        let row = call_spawn_run(&state, &scenario, 1, false).await.unwrap();
        assert_eq!(row.status, runs::RunStatus::Aborted);
        assert_eq!(
            only_run(&state).await.message.as_deref(),
            Some(runs::ABORT_MSG_NOT_STARTED)
        );
    }

    #[tokio::test]
    async fn dispatch_failure_without_abort_fails_run() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let scenario = plain_scenario(&db).await;
        let state = state_with_failing_dispatcher(db, |_| BeforeFail::Nothing).await;
        let msg = "failed to dispatch workers: simulated dispatch failure";
        match call_spawn_run(&state, &scenario, 1, false).await {
            Err(ApiError::Internal(e)) => assert_eq!(e.to_string(), msg),
            _ => panic!("expected Internal error"),
        }
        let row = only_run(&state).await;
        assert_eq!(row.status, runs::RunStatus::Failed);
        assert_eq!(row.message.as_deref(), Some(msg));
    }

    async fn call_spawn_run_unique(
        state: &AppState,
        scenario: &crate::store::scenarios::ScenarioRow,
        vus: u32,
        rows: i64,
        force: bool,
    ) -> Result<runs::RunRow, ApiError> {
        super::spawn_run(
            state,
            scenario,
            &unique_profile("ds".into(), vus),
            ValidatedRun {
                metas: vec![crate::store::datasets::DatasetMeta {
                    id: "ds".into(),
                    name: "d".into(),
                    columns: vec![],
                    row_count: rows,
                    byte_size: 0,
                    created_at: 0,
                }],
                mix: None,
            },
            &std::collections::HashMap::new(),
            force,
            None,
        )
        .await
    }

    /// 중단이 낀 사전 실패의 공통 단언: Ok(중단된 행), 시작 전 사유, DB도 같다.
    async fn assert_prefail_aborted(
        state: &AppState,
        got: Result<runs::RunRow, ApiError>,
    ) -> runs::RunRow {
        let row = got.expect("중단된 행을 돌려준다");
        assert_eq!(row.status, runs::RunStatus::Aborted);
        assert_eq!(row.message.as_deref(), Some(runs::ABORT_MSG_NOT_STARTED));
        let db_row = only_run(state).await;
        assert_eq!(db_row.id, row.id);
        assert_eq!(db_row.status, runs::RunStatus::Aborted);
        assert_eq!(db_row.message.as_deref(), Some(runs::ABORT_MSG_NOT_STARTED));
        row
    }

    #[tokio::test]
    async fn prefail_empty_pool_force_returns_aborted_row() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let scenario = plain_scenario(&db).await;
        abort_on_insert_trigger(&db).await;
        let state = state_with(db, 100).await;
        state.coord.set_pool_mode(true);
        let got = call_spawn_run(&state, &scenario, 1, true).await;
        assert_prefail_aborted(&state, got).await;
    }

    #[tokio::test]
    async fn prefail_empty_pool_returns_aborted_row() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let scenario = plain_scenario(&db).await;
        abort_on_insert_trigger(&db).await;
        let state = state_with(db, 100).await;
        state.coord.set_pool_mode(true);
        let got = call_spawn_run(&state, &scenario, 1, false).await;
        assert_prefail_aborted(&state, got).await;
    }

    #[tokio::test]
    async fn prefail_unique_floor_returns_aborted_row() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let scenario = plain_scenario(&db).await;
        abort_on_insert_trigger(&db).await;
        let (state, mut rxs) = pool_state_with_two_workers(db).await;
        let got = call_spawn_run_unique(&state, &scenario, 2, 1, false).await;
        let row = assert_prefail_aborted(&state, got).await;
        assert_pool_released(&state, &mut rxs, &row).await;
    }

    #[tokio::test]
    async fn prefail_unique_floor_force_returns_aborted_row() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let scenario = plain_scenario(&db).await;
        abort_on_insert_trigger(&db).await;
        let (state, mut rxs) = pool_state_with_two_workers(db).await;
        let got = call_spawn_run_unique(&state, &scenario, 2, 1, true).await;
        let row = assert_prefail_aborted(&state, got).await;
        assert_pool_released(&state, &mut rxs, &row).await;
    }

    #[tokio::test]
    async fn prefail_keeps_existing_abort_reason() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let scenario = plain_scenario(&db).await;
        abort_with_reason_on_insert_trigger(&db).await;
        let state = state_with(db, 100).await;
        state.coord.set_pool_mode(true);
        let row = call_spawn_run(&state, &scenario, 1, false)
            .await
            .expect("중단된 행을 돌려준다");
        assert_eq!(row.status, runs::RunStatus::Aborted);
        assert_eq!(row.message.as_deref(), Some("앱 종료로 중단"));
    }

    #[tokio::test]
    async fn prefail_empty_pool_without_abort_fails_run() {
        for force in [false, true] {
            let db = crate::store::connect("sqlite::memory:").await.unwrap();
            let scenario = plain_scenario(&db).await;
            let state = state_with(db, 100).await;
            state.coord.set_pool_mode(true);
            let Err(ApiError::BadRequest(m)) = call_spawn_run(&state, &scenario, 1, force).await
            else {
                panic!("BadRequest여야 한다 (force={force})");
            };
            assert_eq!(m, "연결된 LAN 워커가 없습니다 — 워커를 1대 이상 띄우세요");
            let row = only_run(&state).await;
            assert_eq!(row.status, runs::RunStatus::Failed);
            assert_eq!(row.message.as_deref(), Some(m.as_str()));
        }
    }

    #[tokio::test]
    async fn prefail_unique_floor_without_abort_fails_run() {
        for force in [false, true] {
            let db = crate::store::connect("sqlite::memory:").await.unwrap();
            let scenario = plain_scenario(&db).await;
            let (state, _rxs) = pool_state_with_two_workers(db).await;
            let Err(ApiError::BadRequest(m)) =
                call_spawn_run_unique(&state, &scenario, 2, 1, force).await
            else {
                panic!("BadRequest여야 한다 (force={force})");
            };
            assert_eq!(
                m,
                "unique 데이터셋 행 수가 풀 워커 수보다 적습니다: rows=1 < workers=2"
            );
            let row = only_run(&state).await;
            assert_eq!(row.status, runs::RunStatus::Failed);
            assert_eq!(row.message.as_deref(), Some(m.as_str()));
            let snap = state.coord.pool_snapshot(tokio::time::Instant::now()).await;
            assert_eq!(snap.len(), 2);
            assert!(snap.iter().all(|w| w.assigned_run.is_none()));
        }
    }

    #[tokio::test]
    async fn fail_run_start_keeps_finished_run_before_enqueue() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let id = seed_plain_run(&db).await;
        runs::set_status(&db, &id, runs::RunStatus::Completed, None, Some(5))
            .await
            .unwrap();
        let coord = CoordinatorState::new(db.clone());
        let got = super::fail_run_start(
            &coord,
            &db,
            &id,
            "x",
            ApiError::BadRequest("x".into()),
            super::StartFailedAt::BeforeEnqueue,
        )
        .await;
        assert!(matches!(got, Err(ApiError::BadRequest(_))));
        let row = runs::get(&db, &id).await.unwrap().unwrap();
        assert_eq!(row.status, runs::RunStatus::Completed);
        assert_eq!(row.message.as_deref(), None);
    }

    #[tokio::test]
    async fn spawn_run_dispatches_normally_without_abort() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let scenario = plain_scenario(&db).await;
        let (state, dispatches) = state_with_counting(db, 100).await;
        let row = call_spawn_run(&state, &scenario, 1, false).await.unwrap();
        assert_eq!(dispatches.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(row.status, runs::RunStatus::Pending);
    }

    type WorkerRx =
        tokio::sync::mpsc::Receiver<Result<handicap_proto::v1::ServerMessage, tonic::Status>>;

    /// 풀 모드 상태: 유휴 워커 2대(capacity 100)와 그 수신 큐.
    async fn pool_state_with_two_workers(db: crate::store::Db) -> (AppState, Vec<WorkerRx>) {
        let state = state_with(db, 100).await;
        state.coord.set_pool_mode(true);
        let mut rxs = Vec::new();
        for w in ["w0", "w1"] {
            let (tx, rx) = tokio::sync::mpsc::channel(8);
            state
                .coord
                .pool_register_idle(w, tx, 100, "host".into(), false)
                .await;
            rxs.push(rx);
        }
        (state, rxs)
    }

    /// 사전 검사(부하기 2대·각 100 VU, 요청 150 VU)를 통과한 뒤 예약 전에 w1이 빠지게 한다.
    /// 다른 연결이 쓰기 잠금을 쥐는 동안 `spawn_run`이 사전 검사에서 `runs::insert`로 넘어가
    /// 잠금에서 대기하고, 그 사이 `pool_exclude`로 풀을 줄인다. current-thread 런타임 전제.
    async fn spawn_run_with_pool_shrunk_before_reserve(
        state: &AppState,
        scenario: crate::store::scenarios::ScenarioRow,
    ) -> Result<runs::RunRow, ApiError> {
        let mut holder = state.db.acquire().await.unwrap();
        sqlx::query("BEGIN IMMEDIATE")
            .execute(&mut *holder)
            .await
            .unwrap();
        let task_state = state.clone();
        let task =
            tokio::spawn(async move { call_spawn_run(&task_state, &scenario, 150, false).await });
        tokio::task::yield_now().await;
        state.coord.pool_exclude("w1", "test").await;
        sqlx::query("ROLLBACK").execute(&mut *holder).await.unwrap();
        drop(holder);
        task.await.unwrap()
    }

    #[tokio::test]
    async fn prefail_insufficient_without_abort_fails_run() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let scenario = plain_scenario(&db).await;
        let (state, _rxs) = pool_state_with_two_workers(db).await;
        let Err(ApiError::Internal(e)) =
            spawn_run_with_pool_shrunk_before_reserve(&state, scenario).await
        else {
            panic!("Internal이어야 한다");
        };
        let msg = "풀 용량 부족 (가용 100 VU < 요청 150 VU)";
        assert_eq!(e.to_string(), msg);
        let row = only_run(&state).await;
        assert_eq!(row.status, runs::RunStatus::Failed);
        assert_eq!(row.message.as_deref(), Some(msg));
        let snap = state.coord.pool_snapshot(tokio::time::Instant::now()).await;
        let w0 = snap.iter().find(|w| w.worker_id == "w0").unwrap();
        assert!(w0.assigned_run.is_none());
    }

    #[tokio::test]
    async fn prefail_insufficient_returns_aborted_row() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let scenario = plain_scenario(&db).await;
        abort_on_insert_trigger(&db).await;
        let (state, _rxs) = pool_state_with_two_workers(db).await;
        let cleanups = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        state.coord.set_dispatcher(Arc::new(CountingDispatcher {
            dispatches: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            cleanups: cleanups.clone(),
        }));
        let got = spawn_run_with_pool_shrunk_before_reserve(&state, scenario).await;
        assert_prefail_aborted(&state, got).await;
        assert_eq!(cleanups.load(std::sync::atomic::Ordering::SeqCst), 0);
    }

    async fn assert_pool_released(state: &AppState, rxs: &mut [WorkerRx], row: &runs::RunRow) {
        assert_eq!(row.status, runs::RunStatus::Aborted);
        let snap = state.coord.pool_snapshot(tokio::time::Instant::now()).await;
        assert_eq!(snap.len(), 2);
        assert!(snap.iter().all(|w| w.assigned_run.is_none()));
        for rx in rxs.iter_mut() {
            assert!(rx.try_recv().is_err(), "배정이 가면 안 된다");
        }
    }

    #[tokio::test]
    async fn spawn_recheck_releases_pool_reservation() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let scenario = plain_scenario(&db).await;
        abort_on_insert_trigger(&db).await;
        let (state, mut rxs) = pool_state_with_two_workers(db).await;
        let row = call_spawn_run(&state, &scenario, 2, false).await.unwrap();
        assert_pool_released(&state, &mut rxs, &row).await;
    }

    #[tokio::test]
    async fn spawn_recheck_releases_pool_reservation_force() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let scenario = plain_scenario(&db).await;
        abort_on_insert_trigger(&db).await;
        let (state, mut rxs) = pool_state_with_two_workers(db).await;
        let row = call_spawn_run(&state, &scenario, 2, true).await.unwrap();
        assert_pool_released(&state, &mut rxs, &row).await;
    }

    // ---- 요청별 목표 run 만들기 (request-mix A2) ----

    const TARGETS_YAML: &str = "version: 1\nname: t\nsteps:\n  - { id: a, name: 목록, type: http, request: { method: GET, url: \"http://127.0.0.1:1/\" } }\n";

    /// 스텝 `a`의 초당 횟수를 시점(초, 값)마다 적은 profile. 시점이 하나면 10초 동안 그대로다.
    fn request_targets_profile(points: &[(u32, f64)], repeat: u32, slots: u32) -> Profile {
        let mut p = plain_profile(0);
        p.duration_seconds = 0;
        p.max_in_flight = Some(slots);
        let points: Vec<_> = points
            .iter()
            .map(|(at, value)| serde_json::json!({ "name": "", "at_seconds": at, "values": [value] }))
            .collect();
        let mut mix = serde_json::json!({
            "entry": "rate",
            "rows": [{ "steps": [{ "id": "a", "url": "GET http://127.0.0.1:1/" }] }],
            "points": points,
            "repeat": repeat
        });
        if points.len() == 1 {
            mix["length_seconds"] = serde_json::json!(10);
        }
        p.request_mix = Some(serde_json::from_value(mix).unwrap());
        p
    }

    #[tokio::test]
    async fn startup_grace_covers_a_late_first_arrival() {
        // 600초까지 0, 그 뒤 600초 동안 0 → 초당 10번: 첫 도착 = 600 + √60 = 607.7초.
        let profile = request_targets_profile(&[(600, 0.0), (1200, 10.0)], 3, 5);
        let mix = crate::request_mix::validate(&profile, TARGETS_YAML)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(mix.first_arrival_seconds, 608);

        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let state = state_with(db, 100).await;
        let launch = build_launch(
            &state,
            TARGETS_YAML,
            &Scenario::from_yaml(TARGETS_YAML).unwrap(),
            &profile,
            vec![],
            Some(&mix),
            &std::collections::HashMap::new(),
            "01HX0000000000000000000001",
            None,
        )
        .unwrap();
        let secs = std::time::Duration::from_secs;
        assert_eq!(launch.startup_grace, secs(90 + 608));
        assert_eq!(launch.run_seconds, 3_600);
        assert_eq!(launch.backstop_total, secs(3_600 + 120));
        assert_eq!(launch.total_vus, 5);
    }

    /// 요청별 목표 run의 수집 수명은 반복 전체(구간 60초 × 3)를 덮는다.
    #[tokio::test]
    async fn jennifer_lifetime_cap_covers_every_repeat_of_a_request_mix() {
        let profile = request_targets_profile(&[(0, 1.0), (60, 1.0)], 3, 5);
        let mix = crate::request_mix::validate(&profile, TARGETS_YAML)
            .await
            .unwrap()
            .unwrap();
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let state = state_with(db, 100).await;
        let launch = build_launch(
            &state,
            TARGETS_YAML,
            &Scenario::from_yaml(TARGETS_YAML).unwrap(),
            &profile,
            vec![],
            Some(&mix),
            &std::collections::HashMap::new(),
            "01HX0000000000000000000001",
            None,
        )
        .unwrap();
        // 180 + max(90, 30 + 15) + 120 + 180 = 570
        assert_eq!(
            jennifer_lifetime_cap(&launch, &profile, 90, 120),
            std::time::Duration::from_secs(570)
        );
    }

    /// 유휴 부하기 4대, 최고 초당 2번, 슬롯 100.
    #[tokio::test]
    async fn pool_precheck_and_force_use_the_same_cap() {
        let profile = request_targets_profile(&[(0, 2.0)], 1, 100);
        for (capacity, force) in [(100, false), (100, true), (40, false)] {
            let db = crate::store::connect("sqlite::memory:").await.unwrap();
            let sc = Scenario::from_yaml(TARGETS_YAML).unwrap();
            let scenario = crate::store::scenarios::insert(&db, &sc, TARGETS_YAML)
                .await
                .unwrap();
            let state = state_with(db, 100).await;
            state.coord.set_pool_mode(true);
            let mut rxs = Vec::new();
            for w in ["w0", "w1", "w2", "w3"] {
                let (tx, rx) = tokio::sync::mpsc::channel(8);
                state
                    .coord
                    .pool_register_idle(w, tx, capacity, "host".into(), false)
                    .await;
                rxs.push(rx);
            }
            let got = super::spawn_run(
                &state,
                &scenario,
                &profile,
                ValidatedRun {
                    metas: vec![],
                    mix: crate::request_mix::validate(&profile, TARGETS_YAML)
                        .await
                        .unwrap(),
                },
                &std::collections::HashMap::new(),
                force,
                None,
            )
            .await;
            let used = state
                .coord
                .pool_snapshot(tokio::time::Instant::now())
                .await
                .iter()
                .filter(|w| w.assigned_run.is_some())
                .count();
            if capacity == 100 {
                got.unwrap();
                assert_eq!(used, 2, "force={force}");
            } else {
                // 두 대만 쓰므로 80 < 100이다(네 대면 160).
                let Err(ApiError::ConflictJson(v)) = got else {
                    panic!("409여야 한다");
                };
                assert_eq!(v["worker_count"], 2);
                assert_eq!(v["achievable_vus"], 80);
                assert_eq!(used, 0);
            }
        }
    }

    // ---- 계단 실행 중 요약 (`auto_stop_live`) ----

    const LONG: std::time::Duration = std::time::Duration::from_secs(3600);

    fn stair_profile() -> Profile {
        let mut p = unique_profile("unused".into(), 0);
        p.data_binding = None;
        p.max_in_flight = Some(100);
        p.stair = Some(crate::stair::StairConfig {
            targets: vec![10, 20, 30],
            hold_seconds: 20,
            ramp_seconds: 1,
            discard_seconds: 5,
            p99_cap_ms: None,
            auto_stop: None,
        });
        p
    }

    /// run 행을 만들고 status를 `status`로 둔다. `enqueue`면 coordinator에도 등록.
    async fn seed_run_with(
        state: &AppState,
        profile: Profile,
        status: RunStatus,
        enqueue: bool,
    ) -> String {
        let yaml = "version: 1\nname: t\nsteps: []\n";
        let sc: handicap_engine::Scenario = serde_yaml::from_str(yaml).unwrap();
        let scenario = crate::store::scenarios::insert(&state.db, &sc, yaml)
            .await
            .unwrap();
        let id = runs::insert(
            &state.db,
            &scenario.id,
            yaml,
            &profile,
            &serde_json::json!({}),
            None,
        )
        .await
        .unwrap()
        .id;
        if enqueue {
            let assignment = crate::grpc::coordinator::PendingAssignment {
                scenario_yaml: yaml.to_string(),
                profile: crate::grpc::profile::to_proto_profile(&profile, None),
                env: std::collections::HashMap::new(),
                data_bindings: vec![],
                stair: profile.stair.clone(),
                setup_bundles: None,
                checks_body: false,
                decodes_charset: false,
                failure_fields: None,
                has_mix: false,
            };
            state
                .coord
                .enqueue(id.clone(), assignment, 1, 1, None, LONG, LONG)
                .await;
        }
        runs::set_status(&state.db, &id, RunStatus::Running, Some(1), None)
            .await
            .unwrap();
        if status != RunStatus::Running {
            runs::set_status(&state.db, &id, status, None, Some(2))
                .await
                .unwrap();
        }
        id
    }

    async fn get_json(state: &AppState, id: &str) -> serde_json::Value {
        let Json(r) = super::get(State(state.clone()), Path(id.to_string()))
            .await
            .expect("200");
        serde_json::to_value(&r).unwrap()
    }

    #[tokio::test]
    async fn get_running_stair_run_includes_live() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let state = state_with(db, 2000).await;
        let id = seed_run_with(&state, stair_profile(), RunStatus::Running, true).await;
        let v = get_json(&state, &id).await;
        let live = v.as_object().unwrap()["auto_stop_live"]
            .as_object()
            .expect("auto_stop_live 객체");
        assert_eq!(live["step_states"].as_array().unwrap().len(), 3);
        assert!(live.contains_key("current_step"));
        assert!(live["current_step"].is_null());
    }

    #[tokio::test]
    async fn get_non_stair_run_has_no_live_key() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let state = state_with(db, 2000).await;
        let mut p = unique_profile("unused".into(), 1);
        p.data_binding = None;
        let id = seed_run_with(&state, p, RunStatus::Running, true).await;
        let v = get_json(&state, &id).await;
        assert!(!v.as_object().unwrap().contains_key("auto_stop_live"));
    }

    #[tokio::test]
    async fn get_completed_stair_run_has_no_live_key() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let state = state_with(db, 2000).await;
        let id = seed_run_with(&state, stair_profile(), RunStatus::Completed, true).await;
        assert!(
            state.coord.live_of(&id).await.is_some(),
            "coordinator엔 아직 요약이 있다"
        );
        let v = get_json(&state, &id).await;
        assert!(!v.as_object().unwrap().contains_key("auto_stop_live"));
    }

    async fn seed_setup_rows(state: &AppState, id: &str) {
        let row = |worker: &str, ok: i64, failed: i64| crate::store::section::SectionOutcomeRow {
            run_id: id.to_string(),
            worker_id: worker.to_string(),
            section: "setup".to_string(),
            ok,
            failed,
            interrupted: 0,
            last_done_ms: 1,
        };
        crate::store::section::insert_section_outcome_batch(
            &state.db,
            &[row("w0", 10, 0), row("w0", 20, 1), row("w1", 7, 1)],
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn get_running_run_with_setup_rows_includes_setup_live() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let state = state_with(db, 2000).await;
        let mut p = unique_profile("unused".into(), 1);
        p.data_binding = None;
        let id = seed_run_with(&state, p, RunStatus::Running, false).await;
        seed_setup_rows(&state, &id).await;
        let v = get_json(&state, &id).await;
        assert_eq!(
            v["setup_live"],
            serde_json::json!({"ok":37,"failed":2,"interrupted":0})
        );
    }

    #[tokio::test]
    async fn get_running_run_without_setup_rows_has_no_setup_live_key() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let state = state_with(db, 2000).await;
        let mut p = unique_profile("unused".into(), 1);
        p.data_binding = None;
        let id = seed_run_with(&state, p, RunStatus::Running, false).await;
        let v = get_json(&state, &id).await;
        assert!(!v.as_object().unwrap().contains_key("setup_live"));
    }

    #[tokio::test]
    async fn get_completed_run_with_setup_rows_has_no_setup_live_key() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let state = state_with(db, 2000).await;
        let mut p = unique_profile("unused".into(), 1);
        p.data_binding = None;
        let id = seed_run_with(&state, p, RunStatus::Completed, false).await;
        seed_setup_rows(&state, &id).await;
        let v = get_json(&state, &id).await;
        assert!(!v.as_object().unwrap().contains_key("setup_live"));
    }

    #[tokio::test]
    async fn get_pending_run_has_no_setup_live_key() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let state = state_with(db, 2000).await;
        let yaml = "version: 1\nname: t\nsteps: []\n";
        let sc: handicap_engine::Scenario = serde_yaml::from_str(yaml).unwrap();
        let scenario = crate::store::scenarios::insert(&state.db, &sc, yaml)
            .await
            .unwrap();
        let mut p = unique_profile("unused".into(), 1);
        p.data_binding = None;
        let id = runs::insert(
            &state.db,
            &scenario.id,
            yaml,
            &p,
            &serde_json::json!({}),
            None,
        )
        .await
        .unwrap()
        .id;
        seed_setup_rows(&state, &id).await;
        let v = get_json(&state, &id).await;
        assert_eq!(v["status"], "pending");
        assert!(!v.as_object().unwrap().contains_key("setup_live"));
    }

    /// 부하기 a·b가 등록한 2대 run(DB 행은 running).
    async fn two_worker_run(state: &AppState) -> String {
        let id = seed_run_with(state, plain_profile(2), RunStatus::Running, false).await;
        enqueue_expecting(state, &id, 2).await;
        register_worker(state, &id, "a").await;
        register_worker(state, &id, "b").await;
        id
    }

    #[tokio::test]
    async fn pending_expires_60s_after_end() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let state = state_with(db, 2000).await;
        let ended = 1_700_000_000_000_i64;
        let both = vec!["a".to_string(), "b".to_string()];
        let aborted = RunStatus::Aborted;

        // 표에 남은 중단 run(아직 아무 부하기도 끝 보고를 안 했다).
        let in_table = two_worker_run(&state).await;
        state.coord.abort(&in_table).await;
        // 옮긴 run(a가 끝 보고를 해서 run이 표를 떠났다) — b만 남는다.
        let moved = two_worker_run(&state).await;
        state.coord.abort(&moved).await;
        state
            .coord
            .record_phase(
                &moved,
                "a",
                handicap_proto::v1::run_status::Phase::Aborted as i32,
                "",
            )
            .await;

        for (id, want) in [(&in_table, both.clone()), (&moved, vec!["b".to_string()])] {
            let now = ended + 59_999;
            assert_eq!(
                reports_pending(&state, aborted, Some(ended), id, now).await,
                want,
                "{id}: 끝난 지 59_999 ms"
            );
            let now = ended + 60_000;
            assert!(
                reports_pending(&state, aborted, Some(ended), id, now)
                    .await
                    .is_empty(),
                "{id}: 끝난 지 60_000 ms"
            );
        }
    }

    #[tokio::test]
    async fn pending_only_for_aborted_or_failed_with_end_time() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let state = state_with(db, 2000).await;
        let id = two_worker_run(&state).await;
        state.coord.abort(&id).await;
        let ended = 1_700_000_000_000_i64;
        let now = ended + 1;
        for status in [RunStatus::Pending, RunStatus::Running, RunStatus::Completed] {
            assert!(
                reports_pending(&state, status, Some(ended), &id, now)
                    .await
                    .is_empty(),
                "{status:?}"
            );
        }
        assert!(
            reports_pending(&state, RunStatus::Aborted, None, &id, now)
                .await
                .is_empty(),
            "ended_at 없음"
        );
        assert_eq!(
            reports_pending(&state, RunStatus::Failed, Some(ended), &id, now)
                .await
                .len(),
            2
        );
    }

    #[tokio::test]
    async fn get_running_run_missing_from_coordinator() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let state = state_with(db, 2000).await;
        let id = seed_run_with(&state, stair_profile(), RunStatus::Running, false).await;
        let v = get_json(&state, &id).await;
        assert!(!v.as_object().unwrap().contains_key("auto_stop_live"));
    }

    // ---- 준비를 부하 전에 실행하는 run (`setup_share`) ----
    mod setup_share {
        use super::*;
        use crate::binding::Mapping;
        use crate::grpc::coordinator::{SetupHookAction, SetupHookAt, SetupTestHook};
        use handicap_proto::v1::server_message::Payload;
        use std::collections::HashMap;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::time::{Duration, Instant};
        use tokio::sync::Notify;
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        const INTERNAL_TEXT: &str =
            "준비 스텝을 실행하다 내부 오류가 발생하여 부하를 시작하지 못했습니다";
        const ROW_READ_TEXT: &str = "데이터셋 행을 읽지 못해 부하를 시작하지 않았습니다";

        fn token_ok() -> ResponseTemplate {
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"token": "tok"}))
        }

        async fn login_server(reply: ResponseTemplate) -> MockServer {
            let server = MockServer::start().await;
            Mock::given(method("POST"))
                .and(path("/login"))
                .respond_with(reply)
                .mount(&server)
                .await;
            server
        }

        async fn logins(server: &MockServer) -> usize {
            server.received_requests().await.unwrap().len()
        }

        /// 로그인 하나(본문에 `{{username}}`을 쓸지 고른다) + 토큰을 쓰는 본 스텝.
        fn yaml(base: &str, login_extra: &str) -> String {
            format!(
                r#"version: 1
name: t
setup:
  steps:
    - {{ id: "01HX0000000000000000000001", name: login, type: http, request: {{ method: POST, url: "{base}/login"{login_extra} }}, assert: [{{ status: 200 }}], extract: [{{ var: token, from: body, path: "$.token" }}] }}
steps:
  - {{ id: "01HX0000000000000000000002", name: me, type: http, request: {{ method: GET, url: "{base}/me", headers: {{ Authorization: "Bearer {{{{token}}}}", X-Acct: "{{{{username}}}}" }} }}, assert: [] }}
"#
            )
        }

        fn plain_yaml(base: &str) -> String {
            yaml(base, "")
        }

        fn row_yaml(base: &str) -> String {
            yaml(base, r#", body: { json: { username: "{{username}}" } }"#)
        }

        /// 저장할 때의 파싱을 거치지 않고 글자 그대로 시나리오 행을 만든다.
        async fn scenario_row(db: &crate::store::Db, yaml: &str) -> scenarios::ScenarioRow {
            let mut row = plain_scenario(db).await;
            row.yaml = yaml.to_string();
            row
        }

        fn share_profile(share: &str, vus: u32) -> Profile {
            let mut p = plain_profile(vus);
            p.setup_share = Some(share.to_string());
            p
        }

        async fn spawn(
            state: &AppState,
            scenario: &scenarios::ScenarioRow,
            profile: &Profile,
            metas: Vec<datasets::DatasetMeta>,
        ) -> Result<runs::RunRow, ApiError> {
            spawn_run(
                state,
                scenario,
                profile,
                ValidatedRun { metas, mix: None },
                &HashMap::new(),
                false,
                None,
            )
            .await
        }

        /// `cond`가 참이 될 때까지 5 ms마다 본다(최대 10초).
        async fn eventually(what: &str, cond: impl AsyncFn() -> bool) {
            let deadline = Instant::now() + Duration::from_secs(10);
            while !cond().await {
                assert!(Instant::now() < deadline, "10초 안에 안 됨: {what}");
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        }

        async fn row_of(state: &AppState, id: &str) -> runs::RunRow {
            runs::get(&state.db, id).await.unwrap().unwrap()
        }

        async fn wait_status(state: &AppState, id: &str, want: RunStatus) -> runs::RunRow {
            eventually(want.as_str(), async || {
                row_of(state, id).await.status == want
            })
            .await;
            row_of(state, id).await
        }

        /// 준비 작업이 끝나 준비 중 표에서 빠질 때까지.
        async fn wait_prepared(state: &AppState, id: &str) {
            eventually("준비 작업 끝", async || {
                state.coord.setup_progress(id).is_none()
            })
            .await;
        }

        async fn setup_totals(
            state: &AppState,
            id: &str,
        ) -> Option<crate::store::section::SectionTotals> {
            crate::store::section::section_outcome_totals(&state.db, id, "setup")
                .await
                .unwrap()
        }

        async fn assigned(state: &AppState) -> Vec<Option<String>> {
            let snap = state.coord.pool_snapshot(tokio::time::Instant::now()).await;
            assert_eq!(snap.len(), 2);
            snap.into_iter().map(|w| w.assigned_run).collect()
        }

        async fn assert_idle_and_untouched(state: &AppState, rxs: &mut [WorkerRx]) {
            assert_eq!(assigned(state).await, [None, None], "두 대 모두 유휴");
            for rx in rxs.iter_mut() {
                assert!(rx.try_recv().is_err(), "부하기에 보낸 것이 없어야 한다");
            }
        }

        async fn next_assignment(rx: &mut WorkerRx) -> pb::RunAssignment {
            let msg = tokio::time::timeout(Duration::from_secs(10), rx.recv())
                .await
                .expect("10초 안에 배정이 없다")
                .expect("채널 닫힘")
                .expect("메시지");
            match msg.payload {
                Some(Payload::Assignment(a)) => a,
                _ => panic!("첫 메시지가 배정이 아니다"),
            }
        }

        fn install_hook(state: &AppState, at: SetupHookAt, action: SetupHookAction) -> Arc<Notify> {
            let reached = Arc::new(Notify::new());
            *state.coord.setup_test_hook.lock().unwrap() = Some(SetupTestHook {
                at,
                action,
                reached: reached.clone(),
            });
            reached
        }

        async fn reached(n: &Notify) {
            tokio::time::timeout(Duration::from_secs(10), n.notified())
                .await
                .expect("10초 안에 그 자리에 닿지 않았다");
        }

        fn col(var: &str) -> Mapping {
            Mapping::Column {
                var: var.to_string(),
                column: var.to_string(),
            }
        }

        async fn users(db: &crate::store::Db, n: usize) -> datasets::DatasetMeta {
            let rows: Vec<Vec<String>> = (0..n).map(|i| vec![format!("u{i}")]).collect();
            let id = datasets::insert(db, "users", &["username".to_string()], &rows, 0)
                .await
                .unwrap();
            datasets::get_meta(db, &id).await.unwrap().unwrap()
        }

        fn users_binding(meta: &datasets::DatasetMeta, policy: BindingPolicy) -> DataBinding {
            DataBinding {
                dataset_id: meta.id.clone(),
                policy,
                mappings: vec![col("username")],
            }
        }

        fn per_row_profile(meta: &datasets::DatasetMeta, vus: u32) -> Profile {
            let mut p = share_profile("per_row", vus);
            p.data_bindings = vec![users_binding(meta, BindingPolicy::Unique)];
            p
        }

        /// `setup_progress`가 준 값.
        type Progress = Option<(u32, u32)>;

        /// dispatch되는 순간 준비 중 표에 있었는지를 적는다.
        struct ProbeDispatcher {
            coord: CoordinatorState,
            seen: Arc<std::sync::Mutex<Vec<Progress>>>,
        }
        #[async_trait::async_trait]
        impl crate::dispatcher::WorkerDispatcher for ProbeDispatcher {
            async fn dispatch(&self, run_id: &str, _worker_count: u32) -> anyhow::Result<()> {
                self.seen
                    .lock()
                    .unwrap()
                    .push(self.coord.setup_progress(run_id));
                Ok(())
            }
            async fn cleanup(&self, _run_id: &str) -> anyhow::Result<()> {
                Ok(())
            }
        }

        #[tokio::test]
        async fn without_share_never_registers_as_preparing() {
            let db = crate::store::connect("sqlite::memory:").await.unwrap();
            let server = login_server(token_ok()).await;
            let scenario = scenario_row(&db, &plain_yaml(&server.uri())).await;
            let mut state = state_with(db, 100).await;
            let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
            state.dispatcher = Arc::new(ProbeDispatcher {
                coord: state.coord.clone(),
                seen: seen.clone(),
            });
            let row = spawn(&state, &scenario, &plain_profile(1), vec![])
                .await
                .unwrap();
            assert_eq!(*seen.lock().unwrap(), [None], "dispatch 한 번, 표에 없음");
            assert_eq!(state.coord.setup_progress(&row.id), None);
            assert_eq!(logins(&server).await, 0);
        }

        #[tokio::test]
        async fn shared_run_returns_pending_then_dispatches_once() {
            let db = crate::store::connect("sqlite::memory:").await.unwrap();
            let server = login_server(token_ok()).await;
            let scenario = scenario_row(&db, &plain_yaml(&server.uri())).await;
            let (state, dispatches) = state_with_counting(db, 100).await;
            let row = spawn(&state, &scenario, &share_profile("once", 3), vec![])
                .await
                .unwrap();
            assert_eq!(row.status, RunStatus::Pending);
            assert_eq!(dispatches.load(Ordering::SeqCst), 0);
            assert_eq!(state.coord.setup_progress(&row.id), Some((0, 1)));
            wait_prepared(&state, &row.id).await;
            assert_eq!(dispatches.load(Ordering::SeqCst), 1);
            assert_eq!(logins(&server).await, 1);
            let t = setup_totals(&state, &row.id).await.unwrap();
            assert_eq!((t.ok, t.failed, t.interrupted), (1, 0, 0));
        }

        #[tokio::test]
        async fn setup_failure_never_dispatches() {
            let want = "준비 스텝에 실패해 부하를 시작하지 않았습니다. 「login」 스텝: 상태 코드 검증 실패 (401)";
            for pool in [false, true] {
                let db = crate::store::connect("sqlite::memory:").await.unwrap();
                let server = login_server(ResponseTemplate::new(401)).await;
                let scenario = scenario_row(&db, &plain_yaml(&server.uri())).await;
                let (mut state, mut rxs) = if pool {
                    pool_state_with_two_workers(db).await
                } else {
                    (state_with(db, 100).await, vec![])
                };
                let dispatches = Arc::new(AtomicUsize::new(0));
                state.dispatcher = Arc::new(CountingDispatcher {
                    dispatches: dispatches.clone(),
                    cleanups: Arc::new(AtomicUsize::new(0)),
                });
                let row = spawn(&state, &scenario, &share_profile("once", 2), vec![])
                    .await
                    .unwrap();
                let done = wait_status(&state, &row.id, RunStatus::Failed).await;
                assert_eq!(done.message.as_deref(), Some(want), "pool={pool}");
                assert_eq!(done.started_at, None);
                assert_eq!(dispatches.load(Ordering::SeqCst), 0);
                let t = setup_totals(&state, &row.id).await.unwrap();
                assert_eq!((t.ok, t.failed, t.interrupted), (0, 1, 0));
                if pool {
                    assert_idle_and_untouched(&state, &mut rxs).await;
                }
            }
        }

        #[tokio::test]
        async fn worker_yaml_has_no_setup_and_snapshot_keeps_it() {
            let db = crate::store::connect("sqlite::memory:").await.unwrap();
            let server = login_server(token_ok()).await;
            let text = plain_yaml(&server.uri()).replace(
                "name: login,",
                "name: login, think_time: { min_ms: 60000, max_ms: 60000 },",
            );
            assert!(text.contains("60000"));
            let scenario = scenario_row(&db, &text).await;
            let (state, mut rxs) = pool_state_with_two_workers(db).await;
            let mut p = share_profile("once", 0);
            p.target_rps = Some(4);
            p.max_in_flight = Some(4);
            p.apply_scenario_think_time = false;
            let row = spawn(&state, &scenario, &p, vec![]).await.unwrap();
            let a = tokio::time::timeout(Duration::from_secs(5), next_assignment(&mut rxs[0]))
                .await
                .expect("준비가 think time을 기다렸다");
            let sent = Scenario::from_yaml(&a.scenario_yaml).unwrap();
            assert!(sent.setup_steps().is_empty());
            assert_eq!(sent.steps.len(), 1);
            assert_eq!(a.setup_bundle_count, 1);
            assert_eq!(row_of(&state, &row.id).await.scenario_yaml, text);
        }

        #[tokio::test]
        async fn prep_binding_is_not_sent() {
            let db = crate::store::connect("sqlite::memory:").await.unwrap();
            let server = login_server(token_ok()).await;
            let scenario = scenario_row(&db, &row_yaml(&server.uri())).await;
            let accounts = users(&db, 5).await;
            let items_id = datasets::insert(
                &db,
                "items",
                &["item".to_string()],
                &[vec!["i0".to_string()], vec!["i1".to_string()]],
                0,
            )
            .await
            .unwrap();
            let items = datasets::get_meta(&db, &items_id).await.unwrap().unwrap();
            let mut p = per_row_profile(&accounts, 8);
            p.data_bindings.insert(
                0,
                DataBinding {
                    dataset_id: items_id,
                    policy: BindingPolicy::IterSequential,
                    mappings: vec![col("item")],
                },
            );
            let (state, mut rxs) = pool_state_with_two_workers(db).await;
            spawn(&state, &scenario, &p, vec![items, accounts])
                .await
                .unwrap();
            let a = next_assignment(&mut rxs[0]).await;
            assert_eq!(a.data_bindings.len(), 1);
            assert_eq!(
                a.data_bindings[0].policy,
                pb::data_binding::Policy::IterSequential as i32
            );
            assert_eq!(a.data_bindings[0].row_count, 2);
            assert_eq!(logins(&server).await, 5);
        }

        #[tokio::test]
        async fn panic_before_enqueue_releases_and_fails() {
            let db = crate::store::connect("sqlite::memory:").await.unwrap();
            let server = login_server(token_ok()).await;
            let scenario = scenario_row(&db, &plain_yaml(&server.uri())).await;
            let (state, mut rxs) = pool_state_with_two_workers(db).await;
            install_hook(&state, SetupHookAt::BeforeEnqueue, SetupHookAction::Panic);
            let row = spawn(&state, &scenario, &share_profile("once", 2), vec![])
                .await
                .unwrap();
            let done = wait_status(&state, &row.id, RunStatus::Failed).await;
            assert_eq!(done.message.as_deref(), Some(INTERNAL_TEXT));
            assert_idle_and_untouched(&state, &mut rxs).await;
            wait_prepared(&state, &row.id).await;
        }

        /// 준비를 시작하기 전에 패닉해도 준비 결과 행(모두 0)이 남는다 — 리포트의 준비 칸이 빠지지 않게.
        #[tokio::test]
        async fn panic_before_setup_run_still_writes_zero_outcome_row() {
            let db = crate::store::connect("sqlite::memory:").await.unwrap();
            let server = login_server(token_ok()).await;
            let scenario = scenario_row(&db, &plain_yaml(&server.uri())).await;
            let (state, _rxs) = pool_state_with_two_workers(db).await;
            install_hook(&state, SetupHookAt::BeforeSetupRun, SetupHookAction::Panic);
            let row = spawn(&state, &scenario, &share_profile("once", 2), vec![])
                .await
                .unwrap();
            let done = wait_status(&state, &row.id, RunStatus::Failed).await;
            assert_eq!(done.message.as_deref(), Some(INTERNAL_TEXT));
            wait_prepared(&state, &row.id).await;
            assert_eq!(logins(&server).await, 0);
            let t = setup_totals(&state, &row.id)
                .await
                .expect("준비 결과 행이 있어야 한다");
            assert_eq!((t.ok, t.failed, t.interrupted), (0, 0, 0));
        }

        /// 준비 한 번이 성공한 뒤 패닉하면 그때까지의 성공 수와 스텝 통계를 남긴다.
        #[tokio::test]
        async fn panic_during_setup_run_keeps_collected_stats() {
            let db = crate::store::connect("sqlite::memory:").await.unwrap();
            let server = login_server(token_ok()).await;
            let scenario = scenario_row(&db, &plain_yaml(&server.uri())).await;
            let (state, _rxs) = pool_state_with_two_workers(db).await;
            install_hook(&state, SetupHookAt::SetupRunDone, SetupHookAction::Panic);
            let row = spawn(&state, &scenario, &share_profile("once", 2), vec![])
                .await
                .unwrap();
            let done = wait_status(&state, &row.id, RunStatus::Failed).await;
            assert_eq!(done.message.as_deref(), Some(INTERNAL_TEXT));
            wait_prepared(&state, &row.id).await;
            assert_eq!(logins(&server).await, 1);
            let t = setup_totals(&state, &row.id)
                .await
                .expect("준비 결과 행이 있어야 한다");
            assert_eq!((t.ok, t.failed, t.interrupted), (1, 0, 0));
            let steps = crate::store::section::section_steps(&state.db, &row.id)
                .await
                .unwrap();
            assert_eq!(steps.len(), 1, "준비 스텝 통계 한 줄");
            assert_eq!((steps[0].section.as_str(), steps[0].count), ("setup", 1));
        }

        /// 행마다 세 번 — 첫 로그인만 바로 답하고 나머지 둘은 늦게 답한다. 첫 성공 뒤 패닉하면
        /// 나가 있던 둘은 끊긴 것으로 센다. 셋은 첫 poll에서 모두 시작한다(동시 상한 10).
        #[tokio::test]
        async fn panic_with_setups_in_flight_counts_them_interrupted() {
            use wiremock::matchers::body_string_contains;
            let db = crate::store::connect("sqlite::memory:").await.unwrap();
            let server = MockServer::start().await;
            Mock::given(method("POST"))
                .and(path("/login"))
                .and(body_string_contains("u0"))
                .respond_with(token_ok())
                .with_priority(1)
                .mount(&server)
                .await;
            Mock::given(method("POST"))
                .and(path("/login"))
                .respond_with(token_ok().set_delay(Duration::from_secs(5)))
                .with_priority(2)
                .mount(&server)
                .await;
            let scenario = scenario_row(&db, &row_yaml(&server.uri())).await;
            let meta = users(&db, 3).await;
            let p = per_row_profile(&meta, 3);
            let (state, _rxs) = pool_state_with_two_workers(db).await;
            install_hook(&state, SetupHookAt::SetupRunDone, SetupHookAction::Panic);
            let row = spawn(&state, &scenario, &p, vec![meta]).await.unwrap();
            let done = wait_status(&state, &row.id, RunStatus::Failed).await;
            assert_eq!(done.message.as_deref(), Some(INTERNAL_TEXT));
            wait_prepared(&state, &row.id).await;
            let t = setup_totals(&state, &row.id)
                .await
                .expect("준비 결과 행이 있어야 한다");
            assert_eq!((t.ok, t.failed, t.interrupted), (1, 0, 2));
        }

        #[tokio::test]
        async fn panic_after_enqueue_keeps_assigned_worker() {
            let db = crate::store::connect("sqlite::memory:").await.unwrap();
            let server = login_server(token_ok()).await;
            let scenario = scenario_row(&db, &plain_yaml(&server.uri())).await;
            let (state, mut rxs) = pool_state_with_two_workers(db).await;
            install_hook(&state, SetupHookAt::AfterBeginLoad, SetupHookAction::Panic);
            let row = spawn(&state, &scenario, &share_profile("once", 2), vec![])
                .await
                .unwrap();
            let done = wait_status(&state, &row.id, RunStatus::Failed).await;
            assert_eq!(done.message.as_deref(), Some(INTERNAL_TEXT));
            let mine = Some(row.id.clone());
            assert_eq!(assigned(&state).await, [mine.clone(), mine]);
            for rx in rxs.iter_mut() {
                next_assignment(rx).await;
                let mut aborted = false;
                while let Ok(Ok(m)) = rx.try_recv() {
                    aborted |= matches!(m.payload, Some(Payload::Abort(_)));
                }
                assert!(aborted, "배정받은 부하기는 Abort를 받는다");
            }
        }

        /// 패닉해도 `saved`는 정리(부하기·행)가 끝난 뒤에 켜진다.
        #[tokio::test]
        async fn panic_marks_saved_after_cleanup() {
            for at in [SetupHookAt::BeforeEnqueue, SetupHookAt::AfterBeginLoad] {
                let db = crate::store::connect("sqlite::memory:").await.unwrap();
                let server = login_server(token_ok()).await;
                let scenario = scenario_row(&db, &plain_yaml(&server.uri())).await;
                let (state, _rxs) = pool_state_with_two_workers(db).await;
                install_hook(&state, at, SetupHookAction::Panic);
                let row = spawn(&state, &scenario, &share_profile("once", 2), vec![])
                    .await
                    .unwrap();
                let saved = state.coord.setup_saved(&row.id).expect("준비 중");
                // 띄운 태스크에서, 메모리만 읽어 본다: 시험 본문은 다른 태스크가 모두 돈 뒤에야
                // 깨고 DB를 읽으면 차례를 넘기므로, 그 사이에 정리가 끝나 순서를 가르지 못한다.
                let watched = state.clone();
                let id = row.id.clone();
                let held = tokio::spawn(async move {
                    saved.cancelled().await;
                    assert_run_forgotten(&watched, &id).await;
                    assigned(&watched).await
                });
                let held = tokio::time::timeout(Duration::from_secs(10), held)
                    .await
                    .expect("10초 안에 켜지지 않았다")
                    .unwrap();
                assert_eq!(
                    held.iter().all(Option::is_none),
                    at == SetupHookAt::BeforeEnqueue,
                    "{at:?}"
                );
                assert_eq!(
                    row_of(&state, &row.id).await.status,
                    RunStatus::Failed,
                    "{at:?}"
                );
            }
        }

        /// 런타임이 내려가며 취소된 준비 작업은 패닉이 아니다 — 부하기만 풀고 행은 그대로 둔다.
        #[tokio::test]
        async fn cancelled_setup_task_leaves_the_row() {
            let db = crate::store::connect("sqlite::memory:").await.unwrap();
            let scenario = scenario_row(&db, &plain_yaml("http://x")).await;
            let (state, mut rxs) = pool_state_with_two_workers(db).await;
            let id = runs::insert(
                &state.db,
                &scenario.id,
                &scenario.yaml,
                &share_profile("once", 2),
                &serde_json::json!({}),
                None,
            )
            .await
            .unwrap()
            .id;
            let held = state.coord.reserve_idle_pool(&id, 2).await;
            assert_eq!(held.len(), 2);
            let work = tokio::spawn(std::future::pending::<()>());
            work.abort();
            let logs = Logs::default();
            let guard = logs.capture();
            watch_setup(
                &state,
                &id,
                work,
                &held,
                &AtomicBool::new(false),
                &SetupProgress::default(),
            )
            .await;
            drop(guard);
            assert!(!logs.text().contains("panicked"), "{}", logs.text());
            let row = row_of(&state, &id).await;
            assert_eq!(row.status, RunStatus::Pending);
            assert_eq!(row.message, None);
            assert_idle_and_untouched(&state, &mut rxs).await;
        }

        /// 이 스레드의 로그를 모은다.
        #[derive(Clone, Default)]
        struct Logs(Arc<std::sync::Mutex<Vec<u8>>>);

        impl std::io::Write for Logs {
            fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(b);
                Ok(b.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }

        impl Logs {
            fn capture(&self) -> tracing::subscriber::DefaultGuard {
                let sink = self.clone();
                tracing::subscriber::set_default(
                    tracing_subscriber::fmt()
                        .with_max_level(tracing::Level::TRACE)
                        .with_ansi(false)
                        .with_writer(move || sink.clone())
                        .finish(),
                )
            }

            fn text(&self) -> String {
                String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
            }
        }

        /// 준비 실패 글에는 스텝 이름·상태 코드·변수 이름이 있다 — 로그로 나가지 않는다.
        #[tokio::test]
        async fn setup_failure_reason_is_not_logged() {
            const REASON: &str = "준비 스텝 STEP_NAME이 실패했습니다";
            const ABORTED_LINE: &str = "생성 실패 도중 중단된 run";
            let db = crate::store::connect("sqlite::memory:").await.unwrap();
            let state = state_with(db, 100).await;
            let aborted_run = async || {
                let id = seed_plain_run(&state.db).await;
                assert!(runs::abort_if_active(&state.db, &id).await.unwrap());
                id
            };

            let id = aborted_run().await;
            let logs = Logs::default();
            let guard = logs.capture();
            fail_after_setup(&state, &id, REASON).await;
            drop(guard);
            let text = logs.text();
            assert!(text.contains(ABORTED_LINE) && text.contains(&id), "{text}");
            assert!(!text.contains("STEP_NAME"), "{text}");
            let row = row_of(&state, &id).await;
            assert_eq!(row.message.as_deref(), Some(runs::ABORT_MSG_NOT_STARTED));

            // 고정 글만 넘기는 다른 호출자의 줄에는 사유가 남는다.
            let id = aborted_run().await;
            let logs = Logs::default();
            let guard = logs.capture();
            let got = fail_run_start(
                &state.coord,
                &state.db,
                &id,
                "FIXED_TEXT",
                ApiError::BadRequest("x".into()),
                StartFailedAt::BeforeEnqueue,
            )
            .await;
            drop(guard);
            assert!(got.is_ok());
            let text = logs.text();
            assert!(
                text.contains(ABORTED_LINE) && text.contains("FIXED_TEXT"),
                "{text}"
            );
        }

        /// 읽지 못하는 시나리오는 run 생성이 행을 만들기 전에 읽어 400으로 막는다(body-check A1 R9 —
        /// 전에는 준비를 나누는 run만 읽어 500·failed 행이었다). 부하기는 예약되지 않는다.
        #[tokio::test]
        async fn unreadable_scenario_is_rejected_before_run_row() {
            let db = crate::store::connect("sqlite::memory:").await.unwrap();
            let scenario = scenario_row(&db, "version: 1\nname: t\nsteps: {SECRET").await;
            let (state, mut rxs) = pool_state_with_two_workers(db).await;
            match spawn(&state, &scenario, &share_profile("once", 2), vec![]).await {
                Err(ApiError::Scenario(_)) => {}
                Err(e) => panic!("Scenario(400)이어야 한다: {e:?}"),
                Ok(_) => panic!("Scenario(400)이어야 한다: Ok"),
            }
            let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM runs")
                .fetch_one(&state.db)
                .await
                .unwrap();
            assert_eq!(n, 0);
            assert_idle_and_untouched(&state, &mut rxs).await;
        }

        #[tokio::test]
        async fn missing_row_releases_workers() {
            let db = crate::store::connect("sqlite::memory:").await.unwrap();
            let server = login_server(token_ok()).await;
            let scenario = scenario_row(&db, &row_yaml(&server.uri())).await;
            let mut meta = users(&db, 2).await;
            meta.row_count = 5;
            let p = per_row_profile(&meta, 5);
            let (state, mut rxs) = pool_state_with_two_workers(db).await;
            let row = spawn(&state, &scenario, &p, vec![meta]).await.unwrap();
            let done = wait_status(&state, &row.id, RunStatus::Failed).await;
            assert_eq!(done.message.as_deref(), Some(ROW_READ_TEXT));
            assert_idle_and_untouched(&state, &mut rxs).await;
        }

        /// 검사를 거치지 않은 0행 바인딩: 빈 벌 목록으로 부하를 시작하지 않는다.
        #[tokio::test]
        async fn zero_row_binding_never_starts_load() {
            let db = crate::store::connect("sqlite::memory:").await.unwrap();
            let server = login_server(token_ok()).await;
            let scenario = scenario_row(&db, &row_yaml(&server.uri())).await;
            let meta = users(&db, 0).await;
            assert_eq!(meta.row_count, 0);
            let p = per_row_profile(&meta, 5);
            let (state, mut rxs) = pool_state_with_two_workers(db).await;
            let row = spawn(&state, &scenario, &p, vec![meta]).await.unwrap();
            let done = wait_status(&state, &row.id, RunStatus::Failed).await;
            assert_eq!(done.message.as_deref(), Some(ROW_READ_TEXT));
            assert_eq!(logins(&server).await, 0);
            assert_idle_and_untouched(&state, &mut rxs).await;
        }

        #[tokio::test]
        async fn jennifer_starts_after_setup() {
            let db = crate::store::connect("sqlite::memory:").await.unwrap();
            let server = login_server(token_ok().set_delay(Duration::from_secs(1))).await;
            let scenario = scenario_row(&db, &plain_yaml(&server.uri())).await;
            let (state, _) = state_with_counting(db.clone(), 100).await;
            let mut p = jennifer_profile();
            p.setup_share = Some("once".to_string());
            let row = spawn(&state, &scenario, &p, vec![]).await.unwrap();
            let rows = async || {
                sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM run_jennifer WHERE run_id = ?")
                    .bind(&row.id)
                    .fetch_one(&db)
                    .await
                    .unwrap()
            };
            eventually("로그인 도착", async || logins(&server).await == 1).await;
            tokio::time::sleep(Duration::from_millis(200)).await;
            assert_eq!(state.coord.setup_progress(&row.id), Some((0, 1)));
            assert_eq!(rows().await, 0, "준비 중에는 수집하지 않는다");
            eventually("수집 시작", async || rows().await == 1).await;
        }

        // ---- 중단과 앱 종료 ----

        async fn abort_api(state: &AppState, id: &str) {
            let code = abort_run(State(state.clone()), Path(id.to_string()))
                .await
                .expect("200");
            assert_eq!(code, StatusCode::OK);
        }

        #[tokio::test]
        async fn abort_while_preparing() {
            let db = crate::store::connect("sqlite::memory:").await.unwrap();
            let server = login_server(token_ok().set_delay(Duration::from_secs(30))).await;
            let scenario = scenario_row(&db, &plain_yaml(&server.uri())).await;
            let (state, mut rxs) = pool_state_with_two_workers(db).await;
            let row = spawn(&state, &scenario, &share_profile("once", 2), vec![])
                .await
                .unwrap();
            eventually("로그인 도착", async || logins(&server).await == 1).await;
            let started = Instant::now();
            abort_api(&state, &row.id).await;
            assert!(started.elapsed() < Duration::from_secs(2));
            // 중단 API가 답한 시점에 통계가 있고 부하기가 유휴다 — 기다리지 않고 본다.
            let t = setup_totals(&state, &row.id).await.expect("통계 행");
            assert!(t.interrupted >= 1, "{t:?}");
            assert_idle_and_untouched(&state, &mut rxs).await;
            let done = row_of(&state, &row.id).await;
            assert_eq!(done.status, RunStatus::Aborted);
            assert_eq!(done.message.as_deref(), Some(runs::ABORT_MSG_NOT_STARTED));
        }

        #[tokio::test]
        async fn abort_before_preparing_is_registered() {
            let db = crate::store::connect("sqlite::memory:").await.unwrap();
            let server = login_server(token_ok()).await;
            let scenario = scenario_row(&db, &plain_yaml(&server.uri())).await;
            abort_on_insert_trigger(&db).await;
            let (state, mut rxs) = pool_state_with_two_workers(db).await;
            let got = spawn(&state, &scenario, &share_profile("once", 2), vec![]).await;
            let row = assert_prefail_aborted(&state, got).await;
            assert_eq!(state.coord.setup_progress(&row.id), None);
            assert_idle_and_untouched(&state, &mut rxs).await;
            tokio::time::sleep(Duration::from_millis(100)).await;
            assert_eq!(logins(&server).await, 0);
        }

        /// `enqueue` 바로 앞에 세워 두고 `stop`을 한 뒤 놓아준다. 준비 작업이 끝난 뒤의 행과
        /// (dispatch 수, 풀이면 수신 큐)를 준다.
        async fn stop_before_enqueue(
            pool: bool,
            stop: impl AsyncFn(&AppState, &str),
        ) -> (AppState, runs::RunRow, usize, Vec<WorkerRx>) {
            let db = crate::store::connect("sqlite::memory:").await.unwrap();
            let server = login_server(token_ok()).await;
            let scenario = scenario_row(&db, &plain_yaml(&server.uri())).await;
            let (mut state, rxs) = if pool {
                pool_state_with_two_workers(db).await
            } else {
                (state_with(db, 100).await, vec![])
            };
            let dispatches = Arc::new(AtomicUsize::new(0));
            state.dispatcher = Arc::new(CountingDispatcher {
                dispatches: dispatches.clone(),
                cleanups: Arc::new(AtomicUsize::new(0)),
            });
            let go = Arc::new(Notify::new());
            let at = install_hook(
                &state,
                SetupHookAt::BeforeEnqueue,
                SetupHookAction::Wait(go.clone()),
            );
            let row = spawn(&state, &scenario, &share_profile("once", 2), vec![])
                .await
                .unwrap();
            reached(&at).await;
            stop(&state, &row.id).await;
            go.notify_one();
            wait_prepared(&state, &row.id).await;
            let row = row_of(&state, &row.id).await;
            (state, row, dispatches.load(Ordering::SeqCst), rxs)
        }

        async fn assert_run_forgotten(state: &AppState, id: &str) {
            let (tx, _rx) = tokio::sync::mpsc::channel(8);
            assert!(matches!(
                state.coord.register(id, "late", tx).await,
                crate::grpc::coordinator::RegisterOutcome::NoRun
            ));
        }

        #[tokio::test]
        async fn abort_between_setup_and_enqueue() {
            for pool in [false, true] {
                let (state, row, dispatches, mut rxs) =
                    stop_before_enqueue(pool, async |s: &AppState, id: &str| {
                        abort_api(s, id).await;
                    })
                    .await;
                assert_eq!(row.status, RunStatus::Aborted, "pool={pool}");
                assert_eq!(row.message.as_deref(), Some(runs::ABORT_MSG_NOT_STARTED));
                assert_eq!(dispatches, 0);
                assert_run_forgotten(&state, &row.id).await;
                if pool {
                    assert_idle_and_untouched(&state, &mut rxs).await;
                }
            }
        }

        /// `begin_load` 안에서 예약을 푸는 길: 중단 API는 푼 뒤에 답하고, 2초 상한까지 가지 않는다.
        #[tokio::test]
        async fn abort_waits_for_release_inside_begin_load() {
            let db = crate::store::connect("sqlite::memory:").await.unwrap();
            let server = login_server(token_ok()).await;
            let scenario = scenario_row(&db, &plain_yaml(&server.uri())).await;
            let (state, mut rxs) = pool_state_with_two_workers(db).await;
            let go = Arc::new(Notify::new());
            let at = install_hook(
                &state,
                SetupHookAt::BeforeEnqueue,
                SetupHookAction::Wait(go.clone()),
            );
            let row = spawn(&state, &scenario, &share_profile("once", 2), vec![])
                .await
                .unwrap();
            reached(&at).await;
            let started = Instant::now();
            let (s, id) = (state.clone(), row.id.clone());
            let abort = tokio::spawn(async move { abort_api(&s, &id).await });
            wait_status(&state, &row.id, RunStatus::Aborted).await;
            go.notify_one();
            abort.await.unwrap();
            assert!(started.elapsed() < Duration::from_millis(1500));
            assert_idle_and_untouched(&state, &mut rxs).await;
            let done = row_of(&state, &row.id).await;
            assert_eq!(done.message.as_deref(), Some(runs::ABORT_MSG_NOT_STARTED));
        }

        /// 부하를 건네는 동안의 중단은 `saved`를 기다리지 않는다 — `Abort`는 이미 나갔다.
        #[tokio::test]
        async fn abort_while_load_is_handed_out_does_not_wait() {
            let db = crate::store::connect("sqlite::memory:").await.unwrap();
            let server = login_server(token_ok()).await;
            let scenario = scenario_row(&db, &plain_yaml(&server.uri())).await;
            let (state, mut rxs) = pool_state_with_two_workers(db).await;
            let go = Arc::new(Notify::new());
            let at = install_hook(
                &state,
                SetupHookAt::AfterBeginLoad,
                SetupHookAction::Wait(go.clone()),
            );
            let row = spawn(&state, &scenario, &share_profile("once", 2), vec![])
                .await
                .unwrap();
            reached(&at).await;
            let saved = state.coord.setup_saved(&row.id).expect("아직 건네는 중");
            let started = Instant::now();
            abort_api(&state, &row.id).await;
            let took = started.elapsed();
            assert!(took < Duration::from_secs(1), "{took:?}");
            assert!(!saved.is_cancelled());
            assert!(setup_totals(&state, &row.id).await.is_some(), "통계 행");
            for rx in rxs.iter_mut() {
                next_assignment(rx).await;
                let mut aborted = false;
                while let Ok(Ok(m)) = rx.try_recv() {
                    aborted |= matches!(m.payload, Some(Payload::Abort(_)));
                }
                assert!(aborted, "답하기 전에 Abort가 나갔다");
            }
            go.notify_one();
            wait_prepared(&state, &row.id).await;
            let done = row_of(&state, &row.id).await;
            assert_eq!(done.status, RunStatus::Aborted);
            assert_eq!(done.message, None);
        }

        #[tokio::test]
        async fn shutdown_between_setup_and_enqueue() {
            for pool in [false, true] {
                let (state, row, dispatches, mut rxs) =
                    stop_before_enqueue(pool, async |s: &AppState, id: &str| {
                        s.coord.abort(id).await;
                    })
                    .await;
                assert_eq!(row.status, RunStatus::Pending, "pool={pool}");
                assert_eq!(row.message, None);
                assert_eq!(dispatches, 0);
                assert_run_forgotten(&state, &row.id).await;
                if pool {
                    assert_idle_and_untouched(&state, &mut rxs).await;
                }
            }
        }

        #[tokio::test]
        async fn abort_all_leaves_row_pending_but_stops_setup() {
            let db = crate::store::connect("sqlite::memory:").await.unwrap();
            let server = login_server(token_ok().set_delay(Duration::from_millis(100))).await;
            let scenario = scenario_row(&db, &row_yaml(&server.uri())).await;
            let meta = users(&db, 100).await;
            let p = per_row_profile(&meta, 100);
            let (state, mut rxs) = pool_state_with_two_workers(db).await;
            let row = spawn(&state, &scenario, &p, vec![meta]).await.unwrap();
            eventually("로그인 도착", async || logins(&server).await >= 1).await;
            state.coord.abort(&row.id).await;
            wait_prepared(&state, &row.id).await;
            // 이미 보낸 요청이 응답기에 닿을 틈을 준 뒤, 더 늘지 않는지 본다.
            tokio::time::sleep(Duration::from_millis(200)).await;
            let n = logins(&server).await;
            assert!(n < 100, "{n}");
            tokio::time::sleep(Duration::from_millis(400)).await;
            assert_eq!(logins(&server).await, n);
            let after = row_of(&state, &row.id).await;
            assert_eq!(after.status, RunStatus::Pending);
            assert_eq!(after.message, None);
            assert_idle_and_untouched(&state, &mut rxs).await;
        }

        /// 앱 종료는 부하기 채널도 닫는다 — 「부하기가 빠졌다」로 적지 않는다.
        #[tokio::test]
        async fn shutdown_closing_channels_is_not_a_lost_worker() {
            let db = crate::store::connect("sqlite::memory:").await.unwrap();
            let server = login_server(token_ok().set_delay(Duration::from_secs(30))).await;
            let scenario = scenario_row(&db, &plain_yaml(&server.uri())).await;
            let (state, rxs) = pool_state_with_two_workers(db).await;
            let row = spawn(&state, &scenario, &share_profile("once", 2), vec![])
                .await
                .unwrap();
            eventually("로그인 도착", async || logins(&server).await == 1).await;
            state.coord.shutdown_worker_streams();
            drop(rxs);
            wait_prepared(&state, &row.id).await;
            let after = row_of(&state, &row.id).await;
            assert_eq!(after.status, RunStatus::Pending);
            assert_eq!(after.message, None);
        }
    }
    // ---- 응답 글자 인코딩(A3): 부하기로 가는 스텝에 칸이 있는지 ----

    fn charset_yaml(setup_charset: bool, main_charset: bool) -> String {
        let cs = |on: bool| if on { ", response_charset: euc-kr" } else { "" };
        format!(
            "version: 1\nname: s\nsetup:\n  steps:\n    - {{ id: \"01HX0000000000000000000001\", name: login, type: http, request: {{ method: POST, url: \"http://127.0.0.1:1/l\" }}{} }}\nsteps:\n  - {{ id: \"01HX0000000000000000000002\", name: me, type: http, request: {{ method: GET, url: \"http://127.0.0.1:1/me\" }}{} }}\n",
            cs(setup_charset),
            cs(main_charset)
        )
    }

    async fn launch_flags(yaml: &str, setup_share: Option<&str>) -> (bool, bool) {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let state = state_with(db, 100).await;
        let parsed = Scenario::from_yaml(yaml).unwrap();
        let mut profile = plain_profile(2);
        profile.setup_share = setup_share.map(str::to_string);
        let l = build_launch(
            &state,
            yaml,
            &parsed,
            &profile,
            vec![],
            None,
            &std::collections::HashMap::new(),
            "01HX00000000000000000000RR",
            None,
        )
        .map_err(|_| ())
        .unwrap();
        (l.assignment.decodes_charset, l.assignment.checks_body)
    }

    // ---- 실패 응답 칸(B1): 스냅샷이 배정에 실리는지 ----

    const FIELDS_YAML: &str = "version: 1\nname: s\nsteps:\n  - { id: \"01HX0000000000000000000002\", name: me, type: http, request: { method: GET, url: \"http://127.0.0.1:1/me\" }, failure_fields: { code: $.code } }\n";

    #[tokio::test]
    async fn build_launch_carries_failure_fields() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let state = state_with(db, 100).await;
        let parsed = Scenario::from_yaml(FIELDS_YAML).unwrap();
        let snap = Arc::new(crate::failure_fields::snapshot_of(&parsed, 7, 9).unwrap());
        let l = build_launch(
            &state,
            FIELDS_YAML,
            &parsed,
            &plain_profile(2),
            vec![],
            None,
            &std::collections::HashMap::new(),
            "01HX00000000000000000000RR",
            Some(snap.clone()),
        )
        .map_err(|_| ())
        .unwrap();
        assert_eq!(l.assignment.failure_fields.as_deref(), Some(&*snap));
        // 칸 없는 시나리오는 스냅샷이 없어 배정에도 없다.
        let plain = charset_yaml(false, false);
        let parsed = Scenario::from_yaml(&plain).unwrap();
        assert!(crate::failure_fields::snapshot_of(&parsed, 7, 9).is_none());
        let l = build_launch(
            &state,
            &plain,
            &parsed,
            &plain_profile(2),
            vec![],
            None,
            &std::collections::HashMap::new(),
            "01HX00000000000000000000RR",
            None,
        )
        .map_err(|_| ())
        .unwrap();
        assert!(l.assignment.failure_fields.is_none());
    }

    #[tokio::test]
    async fn spawn_run_snapshots_current_limits() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (state, _) = state_with_counting(db.clone(), 100).await;
        let mut first_scenario = plain_scenario(&db).await;
        first_scenario.yaml = FIELDS_YAML.to_string();
        state.settings.apply_override("failure_field_max_values", 7);
        state.settings.apply_override("failure_field_max_chars", 9);
        let spawn = |state: AppState, scenario: scenarios::ScenarioRow| async move {
            super::spawn_run(
                &state,
                &scenario,
                &plain_profile(1),
                ValidatedRun {
                    metas: vec![],
                    mix: None,
                },
                &std::collections::HashMap::new(),
                false,
                None,
            )
            .await
            .unwrap()
        };
        let first = spawn(state.clone(), first_scenario).await;
        let want = r#"{"max_values":7,"max_chars":9,"steps":[{"step_id":"01HX0000000000000000000002","code":"$.code","message":null}]}"#;
        assert_eq!(first.failure_fields_snapshot.as_deref(), Some(want));
        // 설정을 다시 바꿔도 그 행은 그대로, 다음 run부터 새 상한.
        state
            .settings
            .apply_override("failure_field_max_values", 11);
        let stored = runs::get(&db, &first.id).await.unwrap().unwrap();
        assert_eq!(stored.failure_fields_snapshot.as_deref(), Some(want));
        let mut second_scenario = plain_scenario(&db).await;
        second_scenario.yaml = FIELDS_YAML.to_string();
        let second = spawn(state.clone(), second_scenario).await;
        let snap = crate::failure_fields::FailureFieldsSnapshot::from_json(
            second.failure_fields_snapshot.as_deref().unwrap(),
        )
        .unwrap();
        assert_eq!((snap.max_values, snap.max_chars), (11, 9));
        // 칸 없는 시나리오는 NULL.
        let plain = plain_scenario(&db).await;
        let third = spawn(state, plain).await;
        assert_eq!(third.failure_fields_snapshot, None);
    }

    #[tokio::test]
    async fn build_launch_charset_only_scenario_sets_decodes_charset() {
        let (cs, body) = launch_flags(&charset_yaml(false, true), None).await;
        assert!(cs);
        assert!(!body);
        let (cs, _) = launch_flags(&charset_yaml(false, false), None).await;
        assert!(!cs);
    }

    #[tokio::test]
    async fn build_launch_charset_in_setup_only_counts_when_setup_goes_to_workers() {
        let yaml = charset_yaml(true, false);
        assert!(launch_flags(&yaml, None).await.0);
        assert!(!launch_flags(&yaml, Some("once")).await.0);
    }
}

#[cfg(test)]
mod strip_think_tests {
    use super::*;

    const YAML_THINK: &str = r#"
version: 1
name: t
default_think_time: { min_ms: 500, max_ms: 500 }
steps:
  - id: 01HX0000000000000000000AAA
    type: http
    name: s1
    request: { method: GET, url: http://x/ }
    think_time: { min_ms: 300, max_ms: 300 }
"#;

    const YAML_THINK_REFRESH: &str = r#"
version: 1
name: t
default_think_time: { min_ms: 500, max_ms: 500 }
variables:
  f: { gen: uuid, refresh: request }
steps:
  - id: 01HX0000000000000000000AAA
    type: http
    name: s1
    request: { method: GET, url: "http://x/?f={{f}}" }
"#;

    const YAML_SETUP_THINK: &str = r#"
version: 1
name: t
setup:
  steps:
    - id: 01HX0000000000000000000SSS
      type: http
      name: login
      request: { method: POST, url: http://x/login }
      think_time: { min_ms: 200, max_ms: 200 }
steps:
  - id: 01HX0000000000000000000AAA
    type: http
    name: s1
    request: { method: GET, url: http://x/ }
    think_time: { min_ms: 300, max_ms: 300 }
"#;

    #[test]
    fn strip_think_strips_setup_steps() {
        let out = maybe_strip_think(YAML_SETUP_THINK, &open_profile(false));
        let sc = Scenario::from_yaml(&out).unwrap();
        assert_eq!(sc.setup_steps().len(), 1, "setup 구조는 남는다: {out}");
        for s in sc.all_steps() {
            let Step::Http(h) = s else {
                panic!("http only")
            };
            assert!(h.think_time.is_none(), "{} think 남음: {out}", h.name);
        }
    }

    #[test]
    fn strip_think_without_setup_is_unchanged() {
        const EXPECTED: &str = "version: 1\nname: t\nvariables: {}\ncookie_jar: auto\nsteps:\n- type: http\n  id: 01HX0000000000000000000AAA\n  name: s1\n  request:\n    method: GET\n    url: http://x/\n    headers: {}\n    body: null\n  assert: []\n  extract: []\n";
        let out = maybe_strip_think(YAML_THINK, &open_profile(false));
        assert_eq!(out, EXPECTED);
    }

    #[test]
    fn open_ignore_strip_keeps_refresh_request() {
        // maybe_strip_think는 엔진 Serialize로 재직렬화하는 유일한 소비처(spec §4.1) —
        // refresh가 빠지면 이 run만 조용히 반복 단위로 돌아간다.
        let out = maybe_strip_think(YAML_THINK_REFRESH, &open_profile(false));
        assert_ne!(out, YAML_THINK_REFRESH, "strip 경로를 실제로 탔어야 한다");
        assert!(out.contains("refresh: request"), "{out}");
        let sc = Scenario::from_yaml(&out).unwrap();
        assert!(matches!(
            sc.variables["f"],
            handicap_engine::VarDecl::Gen {
                refresh: handicap_engine::Refresh::Request,
                ..
            }
        ));
    }

    const YAML_NOTHINK: &str = r#"
version: 1
name: t
steps:
  - id: 01HX0000000000000000000AAA
    type: http
    name: s1
    request: { method: GET, url: http://x/ }
"#;

    fn open_profile(apply: bool) -> Profile {
        // open-loop fixed: target_rps set (is_open_loop() == true).
        let mut p = Profile {
            duration_seconds: 10,
            target_rps: Some(100),
            max_in_flight: Some(50),
            apply_scenario_think_time: apply,
            stair: None,
            steady: None,
            ..closed_min()
        };
        p.vus = 0;
        p
    }

    // Minimal closed profile literal helper (fill remaining required fields).
    fn closed_min() -> Profile {
        Profile {
            vus: 1,
            ramp_up_seconds: 0,
            duration_seconds: 10,
            loop_breakdown_cap: 256,
            http_timeout_seconds: 30,
            data_binding: None,
            data_bindings: vec![],
            criteria: None,
            think_time: None,
            think_seed: None,
            target_rps: None,
            max_in_flight: None,
            stages: None,
            measure_phases: false,
            vu_stages: None,
            ramp_down: None,
            graceful_ramp_down_seconds: None,
            connect_timeout_seconds: None,
            worker_count: None,
            apply_scenario_think_time: true,
            stair: None,
            steady: None,
            jennifer: None,
            latency_basis: None,
            setup_share: None,
            request_mix: None,
            connection_mode: None,
        }
    }

    #[test]
    fn open_ignore_strips_think() {
        let out = maybe_strip_think(YAML_THINK, &open_profile(false));
        let sc = Scenario::from_yaml(&out).unwrap();
        assert!(
            sc.default_think_time.is_none(),
            "default_think_time removed"
        );
        if let Step::Http(h) = &sc.steps[0] {
            assert!(h.think_time.is_none(), "step think removed");
        } else {
            panic!("expected http step");
        }
    }

    #[test]
    fn open_apply_keeps_original() {
        let out = maybe_strip_think(YAML_THINK, &open_profile(true));
        assert_eq!(out, YAML_THINK, "apply=true → original clone");
    }

    #[test]
    fn closed_never_strips() {
        let mut p = closed_min();
        p.apply_scenario_think_time = false; // closed + false: still no strip (open-loop only)
        let out = maybe_strip_think(YAML_THINK, &p);
        assert_eq!(out, YAML_THINK);
    }

    #[test]
    fn open_ignore_no_think_keeps_original() {
        // gate passes but nothing to strip → original (changed==false).
        let out = maybe_strip_think(YAML_NOTHINK, &open_profile(false));
        assert_eq!(out, YAML_NOTHINK);
    }

    // Nested http steps (inside a loop body AND a parallel branch) must also have
    // think stripped — a future edit turning a recursion arm (Step::Loop /
    // Step::Parallel) into a no-op would otherwise silently let think survive the
    // open-loop "ignore" toggle (§B21 ②).
    const YAML_NESTED_THINK: &str = r#"
version: 1
name: t
default_think_time: { min_ms: 500, max_ms: 500 }
steps:
  - id: 01HX0000000000000000000BBB
    type: loop
    name: loopstep
    repeat: 1
    do:
      - id: 01HX0000000000000000000CCC
        type: http
        name: inner
        request: { method: GET, url: http://x/ }
        think_time: { min_ms: 300, max_ms: 300 }
  - id: 01HX0000000000000000000DDD
    type: parallel
    name: parstep
    branches:
      - name: branchA
        steps:
          - id: 01HX0000000000000000000EEE
            type: http
            name: pinner
            request: { method: GET, url: http://x/ }
            think_time: { min_ms: 300, max_ms: 300 }
"#;

    #[test]
    fn open_ignore_strips_nested_think() {
        let out = maybe_strip_think(YAML_NESTED_THINK, &open_profile(false));
        let sc = Scenario::from_yaml(&out).unwrap();
        assert!(
            sc.default_think_time.is_none(),
            "default_think_time removed"
        );
        let Step::Loop(l) = &sc.steps[0] else {
            panic!("expected loop step");
        };
        if let Step::Http(h) = &l.do_[0] {
            assert!(h.think_time.is_none(), "loop-body http think removed");
        } else {
            panic!("expected http step inside loop body");
        }
        let Step::Parallel(p) = &sc.steps[1] else {
            panic!("expected parallel step");
        };
        if let Step::Http(h) = &p.branches[0].steps[0] {
            assert!(h.think_time.is_none(), "parallel-branch http think removed");
        } else {
            panic!("expected http step inside parallel branch");
        }
    }

    #[test]
    fn strip_think_walks_flows() {
        let yaml = r#"
version: 1
name: t
default_think_time: { min_ms: 100, max_ms: 100 }
steps:
  - id: 01HX0000000000000000000BBB
    type: mix
    name: mixstep
    flows:
      - name: one
        steps:
          - { id: 01HX0000000000000000000CCC, type: http, name: inner, request: { method: GET, url: "http://x/" }, think_time: { min_ms: 300, max_ms: 300 } }
          - id: 01HX0000000000000000000DDD
            type: loop
            name: keep
            while: { left: "{{code}}", op: eq, right: WAIT }
            do:
              - { id: 01HX0000000000000000000EEE, type: http, name: poll, request: { method: GET, url: "http://x/" } }
"#;
        let out = maybe_strip_think(yaml, &open_profile(false));
        let sc = Scenario::from_yaml(&out).unwrap();
        let Step::Mix(m) = &sc.steps[0] else {
            panic!("expected mix step");
        };
        assert_eq!(http_think(&m.flows[0].steps[0]), None);
        let Step::Loop(l) = &m.flows[0].steps[1] else {
            panic!("expected loop step");
        };
        assert_eq!(http_think(&l.do_[0]), Some((100, 100)), "root default copy");
    }

    fn http_think(st: &Step) -> Option<(u32, u32)> {
        let Step::Http(h) = st else {
            panic!("expected http step");
        };
        h.think_time.as_ref().map(|t| (t.min_ms, t.max_ms))
    }

    const YAML_KEEP: &str = r#"
version: 1
name: t
default_think_time: { min_ms: 100, max_ms: 100 }
steps:
  - id: 01HX0000000000000000000AAA
    type: http
    name: a
    request: { method: GET, url: http://x/ }
  - id: 01HX0000000000000000000BBB
    type: loop
    name: keep
    while: { left: "{{code}}", op: eq, right: WAIT }
    do:
      - id: 01HX0000000000000000000CCC
        type: http
        name: b
        request: { method: GET, url: http://x/ }
        think_time: { min_ms: 50, max_ms: 50 }
      - id: 01HX0000000000000000000DDD
        type: http
        name: c
        request: { method: GET, url: http://x/ }
  - id: 01HX0000000000000000000EEE
    type: loop
    name: nokeep
    while: { left: "{{code}}", op: eq, right: WAIT }
    keep_think: false
    do:
      - id: 01HX0000000000000000000FFF
        type: http
        name: d
        request: { method: GET, url: http://x/ }
        think_time: { min_ms: 50, max_ms: 50 }
"#;

    #[test]
    fn strip_keeps_think_inside_keep_think_loop() {
        let out = maybe_strip_think(YAML_KEEP, &open_profile(false));
        let sc = Scenario::from_yaml(&out).unwrap();
        assert!(sc.default_think_time.is_none());
        assert_eq!(http_think(&sc.steps[0]), None, "A");
        let Step::Loop(l1) = &sc.steps[1] else {
            panic!("loop")
        };
        assert_eq!(http_think(&l1.do_[0]), Some((50, 50)), "B");
        assert_eq!(http_think(&l1.do_[1]), Some((100, 100)), "C root copy");
        let Step::Loop(l2) = &sc.steps[2] else {
            panic!("loop")
        };
        assert_eq!(http_think(&l2.do_[0]), None, "D");
    }

    #[test]
    fn strip_output_unchanged_without_cond_loops() {
        // R0 회귀 가드: while 없는 loop은 keep 대상이 아니다 — 전부 제거.
        let y = YAML_NESTED_THINK;
        let out = maybe_strip_think(y, &open_profile(false));
        let sc = Scenario::from_yaml(&out).unwrap();
        assert!(sc.default_think_time.is_none());
        let Step::Loop(l) = &sc.steps[0] else {
            panic!("loop")
        };
        assert_eq!(http_think(&l.do_[0]), None);
        let Step::Parallel(p) = &sc.steps[1] else {
            panic!("par")
        };
        assert_eq!(http_think(&p.branches[0].steps[0]), None);
    }

    #[test]
    fn strip_if_inside_keep_loop_keeps_think() {
        let y = r#"
version: 1
name: t
default_think_time: { min_ms: 100, max_ms: 100 }
steps:
  - id: 01HX0000000000000000000BBB
    type: loop
    name: keep
    while: { left: "{{code}}", op: eq, right: WAIT }
    do:
      - id: 01HX0000000000000000000GGG
        type: if
        name: iff
        cond: { left: "1", op: eq, right: "1" }
        then:
          - id: 01HX0000000000000000000CCC
            type: http
            name: b
            request: { method: GET, url: http://x/ }
            think_time: { min_ms: 50, max_ms: 50 }
          - id: 01HX0000000000000000000HHH
            type: http
            name: nothink
            request: { method: GET, url: http://x/ }
"#;
        let out = maybe_strip_think(y, &open_profile(false));
        let sc = Scenario::from_yaml(&out).unwrap();
        let Step::Loop(l) = &sc.steps[0] else {
            panic!("loop")
        };
        let Step::If(i) = &l.do_[0] else { panic!("if") };
        assert_eq!(http_think(&i.then_[0]), Some((50, 50)));
        assert_eq!(http_think(&i.then_[1]), Some((100, 100)), "root default");
    }

    #[test]
    fn strip_nested_loops_inside_keep_loop_keep_think() {
        let y = r#"
version: 1
name: t
default_think_time: { min_ms: 100, max_ms: 100 }
steps:
  - id: 01HX0000000000000000000BBB
    type: loop
    name: keep
    while: { left: "{{code}}", op: eq, right: WAIT }
    do:
      - id: 01HX0000000000000000000III
        type: loop
        name: inner-nokeep
        while: { left: "{{code}}", op: eq, right: WAIT }
        keep_think: false
        do:
          - id: 01HX0000000000000000000CCC
            type: http
            name: b
            request: { method: GET, url: http://x/ }
            think_time: { min_ms: 50, max_ms: 50 }
      - id: 01HX0000000000000000000JJJ
        type: loop
        name: inner-plain
        repeat: 2
        do:
          - id: 01HX0000000000000000000DDD
            type: http
            name: c
            request: { method: GET, url: http://x/ }
            think_time: { min_ms: 60, max_ms: 60 }
"#;
        let out = maybe_strip_think(y, &open_profile(false));
        let sc = Scenario::from_yaml(&out).unwrap();
        let Step::Loop(l) = &sc.steps[0] else {
            panic!("loop")
        };
        let Step::Loop(a) = &l.do_[0] else {
            panic!("loop")
        };
        let Step::Loop(b) = &l.do_[1] else {
            panic!("loop")
        };
        assert_eq!(http_think(&a.do_[0]), Some((50, 50)));
        assert_eq!(http_think(&b.do_[0]), Some((60, 60)));
    }

    #[test]
    fn strip_parallel_inside_keep_loop_does_not_copy_root_default() {
        let y = r#"
version: 1
name: t
default_think_time: { min_ms: 100, max_ms: 100 }
steps:
  - id: 01HX0000000000000000000BBB
    type: loop
    name: keep
    while: { left: "{{code}}", op: eq, right: WAIT }
    do:
      - id: 01HX0000000000000000000DDD
        type: parallel
        name: par
        branches:
          - name: br
            steps:
              - id: 01HX0000000000000000000CCC
                type: http
                name: own
                request: { method: GET, url: http://x/ }
                think_time: { min_ms: 50, max_ms: 50 }
              - id: 01HX0000000000000000000EEE
                type: http
                name: none
                request: { method: GET, url: http://x/ }
"#;
        let out = maybe_strip_think(y, &open_profile(false));
        let sc = Scenario::from_yaml(&out).unwrap();
        let Step::Loop(l) = &sc.steps[0] else {
            panic!("loop")
        };
        let Step::Parallel(p) = &l.do_[0] else {
            panic!("par")
        };
        assert_eq!(http_think(&p.branches[0].steps[0]), Some((50, 50)));
        assert_eq!(http_think(&p.branches[0].steps[1]), None);
    }
}
