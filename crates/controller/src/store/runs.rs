use handicap_engine::request_mix::MixPlan;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use ulid::Ulid;

use super::Db;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RunStatus {
    Pending,
    Running,
    Completed,
    Failed,
    Aborted,
}

impl RunStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            RunStatus::Pending => "pending",
            RunStatus::Running => "running",
            RunStatus::Completed => "completed",
            RunStatus::Failed => "failed",
            RunStatus::Aborted => "aborted",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "pending" => RunStatus::Pending,
            "running" => RunStatus::Running,
            "completed" => RunStatus::Completed,
            "failed" => RunStatus::Failed,
            "aborted" => RunStatus::Aborted,
            _ => return None,
        })
    }
}

fn default_loop_cap() -> u32 {
    256
}

fn default_http_timeout() -> u32 {
    30
}

fn apply_scenario_think_default() -> bool {
    true
}

fn apply_scenario_think_is_default(v: &bool) -> bool {
    *v // skip serializing when true (the default = apply)
}

/// step-level criterion (spec §2.1). metric×op(max/min)를 특정 http-leaf step에 적용.
/// target은 v1 필수(step-level 전용); 모델은 일반형 유지 → optional relax가 순수 가산.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Criterion {
    pub metric: String, // p50_ms|p95_ms|p99_ms|error_rate|4xx_rate|5xx_rate|4xx_count|5xx_count
    pub op: String,     // "max" | "min" (→ 출력 direction)
    pub threshold: f64, // rate 0.0..=1.0, ms/count >= 0
    pub target: String, // http-leaf step_id
}

/// run-level SLO 기준. 모든 필드 Option — Some이면 활성 기준 1개. 전부 None이면 기준 없음.
/// (A2 일반 연산자/step-level은 후속; 출력 `Verdict`만 미리 일반형 — spec §10.)
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Criteria {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_p50_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_p95_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_p99_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_error_rate: Option<f64>, // 분수 0.0..=1.0 (UI는 %로 입출력)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_rps: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_4xx_rate: Option<f64>, // 분수 0.0..=1.0 (UI %), 분모=HTTP 응답 수
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_5xx_rate: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_4xx_count: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_5xx_count: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_window_rps: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rps_warmup_seconds: Option<u32>, // min_window_rps 수식자 — None = 0. has_any에 미포함.
    /// step-level criteria (spec §2.1). 빈 리스트면 직렬화 생략 → migration-0·byte-identical.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub step_criteria: Vec<Criterion>,
    /// 평균·최대·임의 백분위 판정(소수 ms). 없으면 직렬화 생략 → 옛 run 바이트 동일.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_mean_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_max_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub max_percentiles_ms: Vec<PercentileLimit>,
}

/// 임의 백분위 기준 한 줄(p50·p95·p99는 전용 칸을 쓴다).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PercentileLimit {
    pub percentile: f64,
    pub max_ms: f64,
}

impl Criteria {
    /// 활성 기준이 하나라도 있는가. 전부 None이면 verdict를 만들지 않는다(spec §6).
    pub fn has_any(&self) -> bool {
        self.max_p50_ms.is_some()
            || self.max_p95_ms.is_some()
            || self.max_p99_ms.is_some()
            || self.max_error_rate.is_some()
            || self.min_rps.is_some()
            || self.max_4xx_rate.is_some()
            || self.max_5xx_rate.is_some()
            || self.max_4xx_count.is_some()
            || self.max_5xx_count.is_some()
            || self.min_window_rps.is_some()
            || !self.step_criteria.is_empty()
            || self.max_mean_ms.is_some()
            || self.max_max_ms.is_some()
            || !self.max_percentiles_ms.is_empty()
        // 주의: rps_warmup_seconds는 의도적으로 제외(수식자, spec §4 N-3).
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    /// closed-loop VU 수. open-loop(`target_rps`)·VU 곡선(`vu_stages`)은 이 값을 무시하므로
    /// `#[serde(default)]`(0) — 그 모드 페이로드는 vus 생략 가능. closed-loop만
    /// `validate_run_config`가 `vus > 0`을 강제한다(serde required 아님).
    #[serde(default)]
    pub vus: u32,
    #[serde(default)]
    pub ramp_up_seconds: u32,
    /// 곡선(`stages`·`vu_stages`)은 길이가 계단 합이라 이 값을 비워야 한다(0) — 생략도
    /// 받도록 `#[serde(default)]`(§B57 (1): 예전엔 생략하면 422, 넣으면 400이라 `0`만 통과).
    /// 고정 closed-loop·고정 `target_rps`는 `validate_run_config`가 `> 0`을 강제한다.
    #[serde(default)]
    pub duration_seconds: u32,
    #[serde(default = "default_loop_cap")]
    pub loop_breakdown_cap: u32,
    #[serde(default = "default_http_timeout")]
    pub http_timeout_seconds: u32,
    #[serde(default)]
    pub data_binding: Option<crate::binding::DataBinding>, // DEPRECATED: 레거시 단일(읽기 호환)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub data_bindings: Vec<crate::binding::DataBinding>, // 다중 — 신규 쓰기는 여기만 채움
    #[serde(default)]
    pub criteria: Option<Criteria>,
    #[serde(default)]
    pub think_time: Option<handicap_engine::ThinkTime>,
    #[serde(default)]
    pub think_seed: Option<u32>,
    #[serde(default)]
    pub target_rps: Option<u32>,
    #[serde(default)]
    pub max_in_flight: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stages: Option<Vec<handicap_engine::Stage>>,
    #[serde(default)]
    pub measure_phases: bool,
    /// Closed-loop VU 곡선 (spec §3.1). skip_serializing_if → UI Zod `.optional()`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vu_stages: Option<Vec<handicap_engine::Stage>>,
    /// VU 곡선 ramp-down 노브. absent = graceful (spec §2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ramp_down: Option<handicap_engine::RampDown>,
    /// Graceful ramp-down 상한(초). graceful VU 곡선 전용 — vu-curve 아니거나
    /// ramp_down=Immediate면 거부(spec §7.2, B9). absent = 무제한(오늘과
    /// byte-identical). proto/워커 배선은 Task 3.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graceful_ramp_down_seconds: Option<u32>,
    /// connect(TCP+TLS) 단계 전용 타임아웃(초) — E3, spec §3.4. absent = 미설정
    /// (오늘과 byte-identical). `validate_run_config`가 1..=600 이고
    /// `< http_timeout_seconds` 임을 강제한다. skip_serializing_if → UI Zod `.optional()`.
    ///
    /// 한계(spec §5.1 명시): per-step `HttpStep.timeout_seconds` 오버라이드가
    /// run-level `http_timeout_seconds`보다 짧으면 그 스텝에선 전체-요청 타임아웃이
    /// 먼저 발화해 kind가 `connect_timeout`이 아니라 `timeout`으로 남는다 —
    /// cross-field 검사는 run-level만 보증한다(스텝별 검사는 비목표).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connect_timeout_seconds: Option<u32>,
    /// 멀티워커 open-loop fan-out 수 (spec 2026-06-15). absent/Some(1) = 단일 워커
    /// (오늘과 byte-identical). open-loop 전용 — closed-loop은 vus/capacity로 N 유도.
    /// proto에는 없음(컨트롤러가 register 시 워커별 프로필을 분할).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker_count: Option<u32>,
    /// open-loop에서 시나리오 think time(default_think_time + 스텝 think) 적용 여부.
    /// 기본 true(적용) = 기존 저장 run·closed-loop byte-identical. open-loop 신규 run은
    /// UI가 think 있을 때만 명시 전송. closed-loop에선 무시됨(strip은 open-loop 경로만,
    /// `spawn_run`). proto에는 없음(워커는 strip된 YAML을 받는다 — 0-diff).
    #[serde(
        default = "apply_scenario_think_default",
        skip_serializing_if = "apply_scenario_think_is_default"
    )]
    pub apply_scenario_think_time: bool,
    /// 계단 시험 설정(controller-only). 있으면 `stages`는 `expand_stair` 결과와 같아야 한다.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stair: Option<crate::stair::StairConfig>,
    /// 유지 구간 설정(controller-only). 있으면 `normalize_steady`가 저장 모양을 맞춘다.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steady: Option<crate::steady::SteadyConfig>,
    /// Jennifer 지표 수집 설정(controller-only, proto로 나가지 않는다).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jennifer: Option<crate::jennifer::config::JenniferRunConfig>,
    /// 응답 시간 기준: `"header"`(헤더까지) | `"body"`(본문 다 받을 때까지). 없음 = 헤더까지.
    /// 글자 칸으로 받아 `validate_run_config`가 검사한다(serde enum이면 모르는 값이 422).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latency_basis: Option<String>,
    /// 준비 스텝 공유 방식: `"once"`(딱 한 번) | `"per_row"`(데이터 한 행에 한 번씩). 없음 = 슬롯·VU마다
    /// 한 번씩(지금 동작). 컨트롤러 전용 — proto로 나가지 않는다. 글자 칸이라 `setup_share::resolve_setup_share`가 검사한다.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup_share: Option<String>,
    /// 요청별 목표(ADR-0073). 있으면 도착률 방식이고 도착률은 계산 결과(`MixPlan`)가 정한다.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_mix: Option<handicap_engine::request_mix::RequestMix>,
    /// 연결 방식: `"reuse"`(연결 이어 쓰기) | `"per_iteration"`(반복마다 새 연결). run에는 늘 적는다
    /// (`connection_mode::fill_default`) — 없는 것은 이 설정 전의 run과 프리셋·스케줄이다.
    /// 글자 칸이라 `validate_run_config_with`가 검사한다.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connection_mode: Option<String>,
}

impl Profile {
    /// 효과적 바인딩 목록: data_bindings가 비어있지 않으면 그것, 비었으면 레거시
    /// data_binding을 1-원소로 fold. 모든 읽기 사이트는 이 접근자를 경유한다.
    pub fn data_bindings(&self) -> Vec<&crate::binding::DataBinding> {
        if !self.data_bindings.is_empty() {
            self.data_bindings.iter().collect()
        } else {
            self.data_binding.iter().collect()
        }
    }

    /// S-D §3.5: open-loop when fixed rate, a non-empty stage curve, OR a request mix is set.
    /// Empty `stages` ≡ absent. Single source of truth for every open-loop
    /// discriminator (validate + slot_count + worker count).
    pub fn is_open_loop(&self) -> bool {
        self.target_rps.is_some()
            || self.stages.as_ref().is_some_and(|s| !s.is_empty())
            || self.request_mix.is_some()
    }

    /// 요청별 목표이거나, `target_rps` 없이 비어 있지 않은 `stages`가 있다.
    pub fn has_changing_target(&self) -> bool {
        self.request_mix.is_some()
            || (self.target_rps.is_none() && self.stages.as_ref().is_some_and(|s| !s.is_empty()))
    }

    /// Closed-loop VU curve (vu_stages 비어있지 않음). `Some(vec![])` ≡ absent.
    /// 판별은 반드시 이 헬퍼로 — `vu_stages.is_some()` 직접 분기 금지 (spec §3.3).
    pub fn is_vu_curve(&self) -> bool {
        self.vu_stages.as_ref().is_some_and(|s| !s.is_empty())
    }

    /// 곡선의 최대 목표 VU — park-gate 슬랩 크기 = per_vu row 요구치 = enqueue
    /// total_vus (spec §3.3). 비어있으면 0 (is_vu_curve가 false인 경우만).
    pub fn vu_curve_max(&self) -> u32 {
        self.vu_stages
            .as_deref()
            .unwrap_or_default()
            .iter()
            .map(|s| s.target)
            .max()
            .unwrap_or(0)
    }

    /// 풀 동시성 수요 = capacity_split 입력 + 사전검사 demand.
    /// closed: vus, open(고정+곡선): max_in_flight, vu-curve: vu_curve_max(가드 미호출·완전성).
    pub fn concurrency_demand(&self) -> u32 {
        if self.is_vu_curve() {
            self.vu_curve_max()
        } else if self.is_open_loop() {
            self.max_in_flight.unwrap_or(1)
        } else {
            self.vus
        }
    }

    /// 풀 N 상한(레이트-상한). 고정 모드서 0-share 워커(엔진 .max(1) 초과 발사)를
    /// 막으려면 N <= rate_peak이어야 한다. **풀 전용 — ADR-0038 `worker_count`
    /// (비-풀 fan-out) 노브와 무관.** closed: vus, open: min(max_in_flight, rate_peak).
    /// 요청별 목표 run은 `mix`(계산 결과)의 최고 시작 횟수가 rate_peak다.
    pub fn pool_worker_cap(&self, mix: Option<&MixPlan>) -> u32 {
        if let Some(mix) = mix {
            self.max_in_flight
                .unwrap_or(1)
                .min(mix.peak_starts_ceil())
                .max(1)
        } else if self.is_vu_curve() {
            self.vu_curve_max()
        } else if self.is_open_loop() {
            let rate_peak = self.target_rps.unwrap_or_else(|| {
                self.stages
                    .as_deref()
                    .unwrap_or_default()
                    .iter()
                    .map(|s| s.target)
                    .max()
                    .unwrap_or(1)
            });
            self.max_in_flight.unwrap_or(1).min(rate_peak)
        } else {
            self.vus
        }
    }
}

/// 옛 규칙: 검사 없는 스텝은 transport 실패만 오류로 센다. migration 0029 이전 행의 값.
pub const STATUS_RULE_LEGACY: u8 = 1;
/// 현재 규칙: 검사 없는 http 스텝의 400 이상도 오류로 센다. 새 run은 이 값으로 저장된다.
pub const STATUS_RULE_CURRENT: u8 = 2;

/// DB 정수를 규칙 값으로 좁힌다. 모르는 값은 옛 규칙으로 읽는다(잘라 내지 않는다).
fn narrow_status_rule(v: i64) -> u8 {
    u8::try_from(v)
        .ok()
        .filter(|r| matches!(*r, STATUS_RULE_LEGACY | STATUS_RULE_CURRENT))
        .unwrap_or(STATUS_RULE_LEGACY)
}

/// 옛 규칙: 응답 시간 판정이 ms로 내려서 비교한다. migration 0030 이전 행의 값.
pub const LATENCY_RULE_LEGACY: u8 = 1;
/// 현재 규칙: 응답 시간 판정을 µs로 비교한다. 새 run은 이 값으로 저장된다.
pub const LATENCY_RULE_CURRENT: u8 = 2;

/// DB 정수를 규칙 값으로 좁힌다. 모르는 값은 옛 규칙으로 읽는다(잘라 내지 않는다).
fn narrow_latency_rule(v: i64) -> u8 {
    u8::try_from(v)
        .ok()
        .filter(|r| matches!(*r, LATENCY_RULE_LEGACY | LATENCY_RULE_CURRENT))
        .unwrap_or(LATENCY_RULE_LEGACY)
}

#[derive(Clone)]
pub struct RunRow {
    pub id: String,
    pub scenario_id: String,
    pub scenario_yaml: String,
    pub profile: Profile,
    pub env: serde_json::Value,
    pub status: RunStatus,
    pub started_at: Option<i64>,
    pub ended_at: Option<i64>,
    pub created_at: i64,
    pub message: Option<String>,
    pub dropped: i64,
    /// A4a SLO verdict, 완료 시 영속(없으면/criteria 없으면 None). 손상 JSON도 None.
    pub verdict: Option<crate::report::Verdict>,
    /// 사용자(또는 스케줄러 자동) run 라벨. 정규화(trim·빈→None·200자 상한)는 API
    /// 계층(`normalize_label`)·스케줄러(`schedule_label`) 책임이며 스토어는 받은
    /// 값을 그대로 저장한다(run-identity spec §3). 유니크 강제 없음.
    pub label: Option<String>,
    /// 계단 자동 정지 기록. `completed` 행에만 존재한다: `complete_with_auto_stop`이
    /// `completed`와 한 UPDATE로 쓰고, API(`to_response`·`build_report_for_run`)도 completed가 아니면 싣지 않는다(이중 가드).
    /// 손상 JSON도 None.
    pub auto_stop: Option<crate::auto_stop::AutoStopRecord>,
    /// 오류를 센 상태 코드 규칙 번호(`STATUS_RULE_*`). 옛 행 = 1.
    pub status_rule: u8,
    /// 응답 시간 판정 비교 규칙 번호(`LATENCY_RULE_*`). 옛 행 = 1.
    pub latency_rule: u8,
    /// run 생성 때 고정한 실패 응답 칸 스냅샷 JSON(`failure_fields::FailureFieldsSnapshot`).
    /// NULL = 칸을 고른 본 스텝이 없는 run·옛 run.
    pub failure_fields_snapshot: Option<String>,
    /// 요청별 목표의 계산 결과 JSON(`request_mix::Snapshot`). NULL = 그 방식이 아닌 run.
    /// 커서 `get`만 읽는다(목록은 늘 `None`).
    pub request_mix_snapshot: Option<String>,
}

/// `insert_run`에 넘기는 새 run 한 줄.
pub struct NewRun<'a> {
    pub scenario_id: &'a str,
    pub scenario_yaml: &'a str,
    pub profile: &'a Profile,
    pub env: &'a serde_json::Value,
    pub label: Option<&'a str>,
    pub failure_fields_snapshot: Option<&'a str>,
    pub request_mix_snapshot: Option<&'a str>,
}

pub async fn insert(
    db: &Db,
    scenario_id: &str,
    scenario_yaml: &str,
    profile: &Profile,
    env: &serde_json::Value,
    label: Option<&str>,
) -> sqlx::Result<RunRow> {
    insert_run(
        db,
        NewRun {
            scenario_id,
            scenario_yaml,
            profile,
            env,
            label,
            failure_fields_snapshot: None,
            request_mix_snapshot: None,
        },
    )
    .await
}

/// `insert` + 생성 때 고정하는 스냅샷 둘(없으면 NULL).
pub async fn insert_run(db: &Db, new: NewRun<'_>) -> sqlx::Result<RunRow> {
    let NewRun {
        scenario_id,
        scenario_yaml,
        profile,
        env,
        label,
        failure_fields_snapshot,
        request_mix_snapshot,
    } = new;
    let id = Ulid::new().to_string();
    let now = super::now_ms();
    let profile_json = serde_json::to_string(profile).expect("serialize profile");
    let env_json = serde_json::to_string(env).expect("serialize env");
    sqlx::query(
        "INSERT INTO runs(id,scenario_id,scenario_yaml,profile_json,env_json,status,created_at,label,status_rule,latency_rule,failure_fields_snapshot,request_mix_snapshot) \
         VALUES(?,?,?,?,?,?,?,?,?,?,?,?)",
    )
    .bind(&id)
    .bind(scenario_id)
    .bind(scenario_yaml)
    .bind(&profile_json)
    .bind(&env_json)
    .bind(RunStatus::Pending.as_str())
    .bind(now)
    .bind(label)
    .bind(STATUS_RULE_CURRENT as i64)
    .bind(LATENCY_RULE_CURRENT as i64)
    .bind(failure_fields_snapshot)
    .bind(request_mix_snapshot)
    .execute(db)
    .await?;
    Ok(RunRow {
        id,
        scenario_id: scenario_id.to_string(),
        scenario_yaml: scenario_yaml.to_string(),
        profile: profile.clone(),
        env: env.clone(),
        status: RunStatus::Pending,
        started_at: None,
        ended_at: None,
        created_at: now,
        message: None,
        dropped: 0,
        verdict: None,
        label: label.map(str::to_string),
        auto_stop: None,
        status_rule: STATUS_RULE_CURRENT,
        latency_rule: LATENCY_RULE_CURRENT,
        failure_fields_snapshot: failure_fields_snapshot.map(str::to_string),
        request_mix_snapshot: request_mix_snapshot.map(str::to_string),
    })
}

/// 요청별 목표 run의 `started_at`은 부하를 시작하는 정각 초라 배정 때는 앞날이다. 그보다 먼저
/// 끝난 run은 부하를 시작한 적이 없으므로 `None`으로 준다.
fn read_started_at(profile: &Profile, started: Option<i64>, ended: Option<i64>) -> Option<i64> {
    started.filter(|s| profile.request_mix.is_none() || ended.is_none_or(|e| e >= *s))
}

fn parse_auto_stop(raw: Option<String>) -> Option<crate::auto_stop::AutoStopRecord> {
    raw.and_then(|s| serde_json::from_str(&s).ok())
}

pub async fn get(db: &Db, id: &str) -> sqlx::Result<Option<RunRow>> {
    let row = sqlx::query(
        "SELECT id,scenario_id,scenario_yaml,profile_json,env_json,status,started_at,ended_at,created_at,message,dropped,verdict_json,label,auto_stop_json,status_rule,latency_rule,failure_fields_snapshot,request_mix_snapshot \
         FROM runs WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(db)
    .await?;
    let Some(r) = row else { return Ok(None) };
    let profile: Profile =
        serde_json::from_str(r.get::<String, _>("profile_json").as_str()).unwrap();
    let env: serde_json::Value =
        serde_json::from_str(r.get::<String, _>("env_json").as_str()).unwrap();
    let status =
        RunStatus::parse(r.get::<String, _>("status").as_str()).unwrap_or(RunStatus::Failed);
    let ended_at = r.get("ended_at");
    let started_at = read_started_at(&profile, r.get("started_at"), ended_at);
    Ok(Some(RunRow {
        id: r.get("id"),
        scenario_id: r.get("scenario_id"),
        scenario_yaml: r.get("scenario_yaml"),
        profile,
        env,
        status,
        started_at,
        ended_at,
        created_at: r.get("created_at"),
        message: r.get("message"),
        dropped: r.get("dropped"),
        verdict: r
            .get::<Option<String>, _>("verdict_json")
            .and_then(|s| serde_json::from_str(&s).ok()),
        label: r.get("label"),
        auto_stop: parse_auto_stop(r.get("auto_stop_json")),
        status_rule: narrow_status_rule(r.get::<i64, _>("status_rule")),
        latency_rule: narrow_latency_rule(r.get::<i64, _>("latency_rule")),
        failure_fields_snapshot: r.get("failure_fields_snapshot"),
        request_mix_snapshot: r.get("request_mix_snapshot"),
    }))
}

pub async fn list_by_scenario(db: &Db, scenario_id: &str) -> sqlx::Result<Vec<RunRow>> {
    let rows = sqlx::query(
        "SELECT id,scenario_id,scenario_yaml,profile_json,env_json,status,started_at,ended_at,created_at,message,dropped,verdict_json,label,auto_stop_json,status_rule,latency_rule,failure_fields_snapshot \
         FROM runs WHERE scenario_id = ? ORDER BY created_at DESC",
    )
    .bind(scenario_id)
    .fetch_all(db)
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let profile: Profile =
            serde_json::from_str(r.get::<String, _>("profile_json").as_str()).unwrap();
        let env: serde_json::Value =
            serde_json::from_str(r.get::<String, _>("env_json").as_str()).unwrap();
        let status =
            RunStatus::parse(r.get::<String, _>("status").as_str()).unwrap_or(RunStatus::Failed);
        let ended_at = r.get("ended_at");
        let started_at = read_started_at(&profile, r.get("started_at"), ended_at);
        out.push(RunRow {
            id: r.get("id"),
            scenario_id: r.get("scenario_id"),
            scenario_yaml: r.get("scenario_yaml"),
            profile,
            env,
            status,
            started_at,
            ended_at,
            created_at: r.get("created_at"),
            message: r.get("message"),
            dropped: r.get("dropped"),
            verdict: r
                .get::<Option<String>, _>("verdict_json")
                .and_then(|s| serde_json::from_str(&s).ok()),
            label: r.get("label"),
            auto_stop: parse_auto_stop(r.get("auto_stop_json")),
            status_rule: narrow_status_rule(r.get::<i64, _>("status_rule")),
            latency_rule: narrow_latency_rule(r.get::<i64, _>("latency_rule")),
            failure_fields_snapshot: r.get("failure_fields_snapshot"),
            request_mix_snapshot: None,
        });
    }
    Ok(out)
}

/// run 라벨 사후 편집(spec §4.3). None = 라벨 제거. 미존재 id → Ok(None) → 호출자 404.
pub async fn update_label(db: &Db, id: &str, label: Option<&str>) -> sqlx::Result<Option<RunRow>> {
    let n = sqlx::query("UPDATE runs SET label = ? WHERE id = ?")
        .bind(label)
        .bind(id)
        .execute(db)
        .await?
        .rows_affected();
    if n == 0 {
        return Ok(None);
    }
    get(db, id).await
}

pub async fn set_status(
    db: &Db,
    id: &str,
    status: RunStatus,
    started: Option<i64>,
    ended: Option<i64>,
) -> sqlx::Result<()> {
    let result = sqlx::query(
        "UPDATE runs SET status = ?, started_at = COALESCE(?, started_at), ended_at = COALESCE(?, ended_at) WHERE id = ? AND status != 'aborted'",
    )
    .bind(status.as_str())
    .bind(started)
    .bind(ended)
    .bind(id)
    .execute(db)
    .await?;
    let affected = result.rows_affected();
    if affected != 1 {
        tracing::warn!(
            run_id = %id, status = %status.as_str(), affected,
            "set_status updated {affected} rows (run already aborted, or unknown run_id)"
        );
    }
    Ok(())
}

/// 자동 정지 기록과 `completed`를 한 UPDATE로 쓴다(활성 run만). 바뀐 행이 1개면 `true` —
/// 호출자는 `true`일 때만 verdict 배지를 영속한다(경합한 중단 뒤 aborted run 보호).
pub async fn complete_with_auto_stop(
    db: &Db,
    id: &str,
    ended_ms: i64,
    rec: &crate::auto_stop::AutoStopRecord,
) -> sqlx::Result<bool> {
    let json = serde_json::to_string(rec).expect("serialize auto stop record");
    let res = sqlx::query(
        "UPDATE runs SET status = 'completed', ended_at = ?, auto_stop_json = ? \
         WHERE id = ? AND status IN ('pending', 'running')",
    )
    .bind(ended_ms)
    .bind(json)
    .bind(id)
    .execute(db)
    .await?;
    Ok(res.rows_affected() == 1)
}

/// 테스트 픽스처 전용: 현재 상태와 무관하게 `aborted`로 만들고 `auto_stop_json`을 지운다.
/// REST 중단 경로는 활성 run만 건드리는 [`abort_if_active`]를 쓴다.
pub async fn mark_aborted(db: &Db, id: &str) -> sqlx::Result<()> {
    let now = super::now_ms();
    sqlx::query(
        "UPDATE runs SET status = 'aborted', ended_at = ?, auto_stop_json = NULL WHERE id = ?",
    )
    .bind(now)
    .bind(id)
    .execute(db)
    .await?;
    Ok(())
}

/// 등록한 부하기가 하나도 없을 때 중단한 run의 사유.
pub const ABORT_MSG_NOT_STARTED: &str = "부하를 시작하기 전에 중단했습니다";

/// 일부 부하기만 접속한 상태에서 중단한 run의 사유.
pub fn abort_msg_partial(registered: u32, expected: u32) -> String {
    format!("부하기 {expected}대 중 {registered}대만 접속한 상태에서 중단했습니다")
}

/// 활성(`pending`/`running`) run만 `aborted`로 바꾼다(`ended_at` = 지금, message 그대로).
/// 가드 단일 UPDATE라 이미 끝난 run을 덮지 않는다. 행이 바뀌면 `true`.
pub async fn abort_if_active(db: &Db, id: &str) -> sqlx::Result<bool> {
    let now = super::now_ms();
    let res = sqlx::query(
        "UPDATE runs SET status = 'aborted', ended_at = ? \
         WHERE id = ? AND status IN ('pending', 'running')",
    )
    .bind(now)
    .bind(id)
    .execute(db)
    .await?;
    Ok(res.rows_affected() > 0)
}

/// 상태만 읽는다(기본 키 조회). 행이 없으면 `None`.
pub async fn status_of(db: &Db, id: &str) -> sqlx::Result<Option<RunStatus>> {
    let r = sqlx::query("SELECT status FROM runs WHERE id = ?")
        .bind(id)
        .fetch_optional(db)
        .await?;
    Ok(r.map(|r| {
        RunStatus::parse(r.get::<String, _>("status").as_str()).unwrap_or(RunStatus::Failed)
    }))
}

/// `aborted`이고 message가 비어 있는 행에만 사유를 쓴다. 썼으면 `true`.
pub async fn set_abort_reason_if_absent(db: &Db, id: &str, message: &str) -> sqlx::Result<bool> {
    let res = sqlx::query(
        "UPDATE runs SET message = ? WHERE id = ? AND status = 'aborted' AND message IS NULL",
    )
    .bind(message)
    .bind(id)
    .execute(db)
    .await?;
    Ok(res.rows_affected() > 0)
}

/// 활성(`pending`/`running`) run만 `aborted`로 바꾸고 사유 message를 남긴다. 행이 바뀌면 `true`.
/// 가드 단일 UPDATE라 이미 terminal인 run을 클로버하지 않는다(`mark_failed_if_active`와 동형).
pub async fn mark_aborted_if_active(db: &Db, id: &str, message: &str) -> sqlx::Result<bool> {
    let now = super::now_ms();
    let res = sqlx::query(
        "UPDATE runs SET status = 'aborted', ended_at = ?, message = ? \
         WHERE id = ? AND status IN ('pending', 'running')",
    )
    .bind(now)
    .bind(message)
    .bind(id)
    .execute(db)
    .await?;
    Ok(res.rows_affected() == 1)
}

/// Mark a run `failed` with a message and stamp `ended_at`, but only if it is still active
/// (`pending`/`running`). Returns `true` if it changed the row. Used by the
/// subprocess reaper to fail a run whose worker process died without reporting
/// a terminal phase — WITHOUT clobbering a run already finalized by the gRPC
/// paths (`record_phase` Completed/Failed/Aborted, user abort). The single
/// guarded UPDATE avoids a check-then-write race with those concurrent paths.
pub async fn mark_failed_if_active(db: &Db, id: &str, message: &str) -> sqlx::Result<bool> {
    let now = super::now_ms();
    let res = sqlx::query(
        "UPDATE runs SET status = 'failed', ended_at = ?, message = ? \
         WHERE id = ? AND status IN ('pending', 'running')",
    )
    .bind(now)
    .bind(message)
    .bind(id)
    .execute(db)
    .await?;
    Ok(res.rows_affected() == 1)
}

/// Returns `true` if any non-terminal run (status `pending` or `running`)
/// references `dataset_id` in any of its `profile_json` data bindings (the
/// `data_bindings` accessor folds the legacy single field, so both shapes count).
/// Used by the dataset DELETE guard (spec §10, Slice 8c Task 13).
pub async fn dataset_in_use(db: &Db, dataset_id: &str) -> sqlx::Result<bool> {
    let rows = sqlx::query("SELECT profile_json FROM runs WHERE status IN ('pending','running')")
        .fetch_all(db)
        .await?;
    for r in rows {
        let pj: String = r.get("profile_json");
        if let Ok(profile) = serde_json::from_str::<Profile>(&pj) {
            if profile
                .data_bindings()
                .iter()
                .any(|b| b.dataset_id == dataset_id)
            {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// 완료 run의 SLO verdict를 영속(목록/타임라인 배지용 forward-only 캐시).
/// finalization에서 1회 호출. 사라진 run이면 rows_affected==0 무해.
pub async fn set_verdict(db: &Db, id: &str, verdict: &crate::report::Verdict) -> sqlx::Result<()> {
    let json = serde_json::to_string(verdict).expect("serialize verdict");
    sqlx::query("UPDATE runs SET verdict_json = ? WHERE id = ?")
        .bind(json)
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

/// Mark any run currently in `pending` or `running` as `failed` with a
/// message. Called on controller startup to recover from crash.
pub async fn mark_orphans_failed(db: &Db, message: &str) -> sqlx::Result<u64> {
    let now = super::now_ms();
    let res = sqlx::query(
        "UPDATE runs
            SET status = 'failed', ended_at = ?, message = ?
            WHERE status IN ('pending', 'running')",
    )
    .bind(now)
    .bind(message)
    .execute(db)
    .await?;
    Ok(res.rows_affected())
}

/// (전체 run 수, 활성[pending/running] run 수) — 시나리오 삭제의 soft 409
/// 카운트·advisory hard fast-fail 판정용 (권위 판정은 delete_cascade in-tx).
pub async fn count_by_scenario(db: &Db, scenario_id: &str) -> sqlx::Result<(i64, i64)> {
    let row = sqlx::query(
        "SELECT COUNT(*) AS total, \
                COALESCE(SUM(CASE WHEN status IN ('pending','running') THEN 1 ELSE 0 END), 0) AS active \
         FROM runs WHERE scenario_id = ?",
    )
    .bind(scenario_id)
    .fetch_one(db)
    .await?;
    Ok((row.get("total"), row.get("active")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store;

    #[test]
    fn narrow_status_rule_maps_unknown_to_legacy() {
        assert_eq!(narrow_status_rule(1), STATUS_RULE_LEGACY);
        assert_eq!(narrow_status_rule(2), STATUS_RULE_CURRENT);
        assert_eq!(narrow_status_rule(0), STATUS_RULE_LEGACY);
        assert_eq!(narrow_status_rule(3), STATUS_RULE_LEGACY);
        // 256 would wrap to 0 under `as u8`; 258 would wrap to 2.
        assert_eq!(narrow_status_rule(258), STATUS_RULE_LEGACY);
        assert_eq!(narrow_status_rule(-1), STATUS_RULE_LEGACY);
    }

    async fn test_db() -> Db {
        store::connect("sqlite::memory:")
            .await
            .expect("in-memory db")
    }

    fn profile_fixture(f: impl FnOnce(&mut Profile)) -> Profile {
        let mut p = Profile {
            vus: 1,
            ramp_up_seconds: 0,
            duration_seconds: 1,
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
        };
        f(&mut p);
        p
    }

    fn stage(target: u32, dur: u32) -> handicap_engine::Stage {
        handicap_engine::Stage {
            target,
            duration_seconds: dur,
        }
    }

    #[test]
    fn concurrency_demand_by_mode() {
        // closed: vus
        let p = profile_fixture(|p| {
            p.vus = 50;
        });
        assert_eq!(p.concurrency_demand(), 50);
        // open fixed: max_in_flight
        let p = profile_fixture(|p| {
            p.vus = 0;
            p.target_rps = Some(100);
            p.max_in_flight = Some(20);
        });
        assert_eq!(p.concurrency_demand(), 20);
    }

    #[test]
    fn pool_worker_cap_by_mode() {
        // closed: vus
        let p = profile_fixture(|p| {
            p.vus = 50;
        });
        assert_eq!(p.pool_worker_cap(None), 50);
        // open fixed: min(max_in_flight, target_rps)
        let p = profile_fixture(|p| {
            p.vus = 0;
            p.target_rps = Some(3);
            p.max_in_flight = Some(30);
        });
        assert_eq!(p.pool_worker_cap(None), 3);
        let p = profile_fixture(|p| {
            p.vus = 0;
            p.target_rps = Some(100);
            p.max_in_flight = Some(20);
        });
        assert_eq!(p.pool_worker_cap(None), 20);
        // open curve: min(max_in_flight, max(stage.target))
        let p = profile_fixture(|p| {
            p.vus = 0;
            p.max_in_flight = Some(30);
            p.stages = Some(vec![stage(10, 5), stage(40, 5)]);
        });
        assert_eq!(p.pool_worker_cap(None), 30); // min(30, 40)
    }

    #[test]
    fn profile_deserializes_without_vus_defaulting_to_zero() {
        // open-loop 페이로드는 vus를 안 보내도 된다 — serde default(0)로 채워지고
        // open-loop은 vus 값을 무시(부하=target_rps+max_in_flight). closed-loop만
        // validate_run_config가 vus>0를 강제한다.
        let p: Profile =
            serde_json::from_str(r#"{"target_rps":2000,"max_in_flight":20,"duration_seconds":5}"#)
                .expect("open-loop profile without vus must deserialize");
        assert_eq!(p.vus, 0);
        assert!(p.is_open_loop());
    }

    #[test]
    fn criterion_serde_round_trip_and_skip_when_empty() {
        // 빈 step_criteria는 직렬화에서 생략(byte-identical) — 키가 없어야 한다.
        let c = Criteria::default();
        let v = serde_json::to_value(&c).unwrap();
        assert!(
            v.get("step_criteria").is_none(),
            "빈 step_criteria는 생략되어야 한다"
        );

        // 비어있지 않으면 round-trip.
        let c2 = Criteria {
            step_criteria: vec![Criterion {
                metric: "p95_ms".into(),
                op: "max".into(),
                threshold: 300.0,
                target: "STEP01".into(),
            }],
            ..Default::default()
        };
        let json = serde_json::to_string(&c2).unwrap();
        let back: Criteria = serde_json::from_str(&json).unwrap();
        assert_eq!(c2, back);
        assert!(c2.has_any(), "step_criteria만 있어도 has_any는 true");
    }

    #[tokio::test]
    async fn insert_run_failure_fields_round_trip() {
        use crate::store::scenarios;
        use handicap_engine::Scenario;

        let db = test_db().await;
        let yaml = "version: 1\nname: ff-sc\nsteps: []";
        let scenario: Scenario = serde_yaml::from_str(yaml).unwrap();
        let sc = scenarios::insert(&db, &scenario, yaml).await.unwrap();
        let profile = profile_fixture(|_| {});
        let snap = r#"{"max_values":7,"max_chars":9,"steps":[{"step_id":"S","code":"$.c","message":null}]}"#;

        let with = insert_run(
            &db,
            NewRun {
                scenario_id: &sc.id,
                scenario_yaml: "y",
                profile: &profile,
                env: &serde_json::json!({}),
                label: None,
                failure_fields_snapshot: Some(snap),
                request_mix_snapshot: None,
            },
        )
        .await
        .unwrap();
        assert_eq!(with.failure_fields_snapshot.as_deref(), Some(snap));
        let got = get(&db, &with.id).await.unwrap().unwrap();
        assert_eq!(got.failure_fields_snapshot.as_deref(), Some(snap));

        let bare = insert(&db, &sc.id, "y", &profile, &serde_json::json!({}), None)
            .await
            .unwrap();
        assert_eq!(bare.failure_fields_snapshot, None);

        let listed = list_by_scenario(&db, &sc.id).await.unwrap();
        assert_eq!(listed.len(), 2);
        for r in &listed {
            let want = if r.id == with.id { Some(snap) } else { None };
            assert_eq!(r.failure_fields_snapshot.as_deref(), want);
        }
    }

    fn request_mix() -> handicap_engine::request_mix::RequestMix {
        serde_json::from_value(serde_json::json!({
            "entry": "rate",
            "rows": [{ "start": true }],
            "points": [{ "name": "", "at_seconds": 0, "values": [1.0] }],
            "repeat": 1,
            "length_seconds": 10
        }))
        .unwrap()
    }

    #[test]
    fn has_changing_target_is_request_mix_or_stages_without_target_rps() {
        let parse = |v: serde_json::Value| serde_json::from_value::<Profile>(v).unwrap();
        let stages = serde_json::json!([{"target": 100, "duration_seconds": 5}]);
        let closed = parse(serde_json::json!({"vus": 1, "duration_seconds": 5}));
        assert!(!closed.has_changing_target());
        let mut fixed = parse(serde_json::json!({"target_rps": 100, "duration_seconds": 5}));
        assert!(!fixed.has_changing_target());
        fixed.stages = Some(serde_json::from_value(stages.clone()).unwrap());
        assert!(!fixed.has_changing_target());
        let curve = parse(serde_json::json!({"stages": stages, "duration_seconds": 0}));
        assert!(curve.has_changing_target());
        let empty = parse(serde_json::json!({"stages": [], "duration_seconds": 5}));
        assert!(!empty.has_changing_target());
        let mut mix = parse(serde_json::json!({"duration_seconds": 0}));
        mix.request_mix = Some(request_mix());
        assert!(mix.has_changing_target());
    }

    fn mix_plan(peak_starts: f64) -> handicap_engine::request_mix::MixPlan {
        handicap_engine::request_mix::MixPlan {
            flows: vec![None],
            rows: vec![],
            points: vec![],
            segments: vec![],
            counts: vec![],
            length_seconds: 1,
            repeat: 1,
            peak_starts,
            total_seconds: 1,
            first_arrival_seconds: 1,
        }
    }

    #[test]
    fn profile_without_request_mix_has_no_key() {
        let p = profile_fixture(|_| {});
        let v = serde_json::to_value(&p).unwrap();
        assert!(!v.as_object().unwrap().contains_key("request_mix"));
    }

    #[test]
    fn request_mix_profile_is_open_loop_and_caps_pool_by_peak() {
        for (peak, slots, want) in [(540.000_000_000_1, 1_000, 540), (0.3, 10, 1), (540.0, 3, 3)] {
            let p = profile_fixture(|p| {
                p.vus = 0;
                p.duration_seconds = 0;
                p.max_in_flight = Some(slots);
                p.request_mix = Some(request_mix());
            });
            assert!(p.is_open_loop());
            assert_eq!(p.concurrency_demand(), slots);
            assert_eq!(p.pool_worker_cap(Some(&mix_plan(peak))), want, "{peak}");
        }
    }

    #[tokio::test]
    async fn get_reads_request_mix_snapshot_and_list_does_not() {
        use crate::store::scenarios;
        use handicap_engine::Scenario;

        let db = test_db().await;
        let yaml = "version: 1\nname: mix-sc\nsteps: []";
        let scenario: Scenario = serde_yaml::from_str(yaml).unwrap();
        let sc = scenarios::insert(&db, &scenario, yaml).await.unwrap();
        let row = insert_run(
            &db,
            NewRun {
                scenario_id: &sc.id,
                scenario_yaml: yaml,
                profile: &profile_fixture(|_| {}),
                env: &serde_json::json!({}),
                label: None,
                failure_fields_snapshot: None,
                request_mix_snapshot: Some("{}"),
            },
        )
        .await
        .unwrap();
        assert_eq!(row.request_mix_snapshot.as_deref(), Some("{}"));
        let got = get(&db, &row.id).await.unwrap().unwrap();
        assert_eq!(got.request_mix_snapshot.as_deref(), Some("{}"));
        let listed = list_by_scenario(&db, &sc.id).await.unwrap();
        assert_eq!(listed[0].request_mix_snapshot, None);
    }

    #[tokio::test]
    async fn insert_and_update_label_round_trip() {
        use crate::store::scenarios;
        use handicap_engine::Scenario;

        let db = test_db().await;

        let yaml = "version: 1\nname: label-sc\nsteps: []";
        let scenario: Scenario = serde_yaml::from_str(yaml).unwrap();
        let sc = scenarios::insert(&db, &scenario, yaml).await.unwrap();

        let profile = Profile {
            vus: 1,
            ramp_up_seconds: 0,
            duration_seconds: 1,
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
        };

        // Labeled insert -> get round-trip.
        let run = insert(
            &db,
            &sc.id,
            "y",
            &profile,
            &serde_json::json!({}),
            Some("커넥션 풀 2배 후"),
        )
        .await
        .unwrap();
        assert_eq!(run.label.as_deref(), Some("커넥션 풀 2배 후"));
        let got = get(&db, &run.id).await.unwrap().unwrap();
        assert_eq!(got.label.as_deref(), Some("커넥션 풀 2배 후"));

        // Unlabeled insert -> None.
        let bare = insert(&db, &sc.id, "y", &profile, &serde_json::json!({}), None)
            .await
            .unwrap();
        assert!(get(&db, &bare.id).await.unwrap().unwrap().label.is_none());

        // update_label: set -> replace -> clear (None) -> unknown id => Ok(None).
        let up = update_label(&db, &bare.id, Some("사후 라벨"))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(up.label.as_deref(), Some("사후 라벨"));
        let cleared = update_label(&db, &bare.id, None).await.unwrap().unwrap();
        assert!(cleared.label.is_none());
        assert!(
            update_label(&db, "01NOPE", Some("x"))
                .await
                .unwrap()
                .is_none()
        );
    }

    #[tokio::test]
    async fn set_status_missing_run_is_ok_noop() {
        let db = test_db().await;
        // No scenario/run inserted. Updating a non-existent run must NOT error (warn-only).
        let r = set_status(&db, "does-not-exist", RunStatus::Completed, None, None).await;
        assert!(
            r.is_ok(),
            "set_status on missing run should be a warn-only no-op, not an error"
        );
    }

    /// 부하 시작을 기다리는 중에 끝난 요청별 목표 run은 시작 시각이 없는 것으로 읽힌다.
    /// 다른 방식의 run은 저장한 값 그대로다.
    #[tokio::test]
    async fn request_mix_run_ended_before_its_start_reads_as_not_started() {
        use crate::store::scenarios;

        let db = test_db().await;
        let yaml = "version: 1\nname: test\nsteps: []";
        let scenario: handicap_engine::Scenario = serde_yaml::from_str(yaml).unwrap();
        let sc = scenarios::insert(&db, &scenario, yaml).await.unwrap();
        for request_mix in [true, false] {
            let mut body = serde_json::json!({
                "vus": 0, "ramp_up_seconds": 0, "duration_seconds": 0
            });
            if request_mix {
                body["request_mix"] = serde_json::json!({
                    "entry": "rate",
                    "rows": [{ "steps": [{ "id": "a", "url": "GET /a" }] }],
                    "points": [{ "name": "", "at_seconds": 0, "values": [1.0] }],
                    "repeat": 1, "length_seconds": 10
                });
            }
            let profile: Profile = serde_json::from_value(body).unwrap();
            let run = insert(&db, &sc.id, yaml, &profile, &serde_json::json!({}), None)
                .await
                .unwrap();
            let start = super::super::now_ms() + 60_000;
            set_status(&db, &run.id, RunStatus::Running, Some(start), None)
                .await
                .unwrap();
            // 실행 중(끝 시각 없음)에는 앞날의 시작 시각도 그대로 읽힌다.
            let running = get(&db, &run.id).await.unwrap().unwrap();
            assert_eq!(running.started_at, Some(start));
            assert!(abort_if_active(&db, &run.id).await.unwrap());

            let want = (!request_mix).then_some(start);
            let row = get(&db, &run.id).await.unwrap().unwrap();
            assert_eq!(row.started_at, want, "request_mix={request_mix}");
            assert!(row.ended_at.unwrap() < start);
            let listed = list_by_scenario(&db, &sc.id).await.unwrap();
            let listed = listed.iter().find(|r| r.id == run.id).unwrap();
            assert_eq!(listed.started_at, want, "request_mix={request_mix}");
        }
    }

    #[tokio::test]
    async fn set_status_happy_path_and_aborted_guard() {
        use crate::store::scenarios;
        use handicap_engine::Scenario;

        let db = test_db().await;

        // Insert a minimal scenario so the FK constraint is satisfied.
        let yaml = "version: 1\nname: test\nsteps: []";
        let scenario: Scenario = serde_yaml::from_str(yaml).unwrap();
        let sc = scenarios::insert(&db, &scenario, yaml).await.unwrap();

        // Insert a run in pending state.
        let profile = Profile {
            vus: 1,
            ramp_up_seconds: 0,
            duration_seconds: 1,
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
        };
        let run = insert(&db, &sc.id, yaml, &profile, &serde_json::json!({}), None)
            .await
            .unwrap();
        assert_eq!(run.status, RunStatus::Pending);

        // Normal transition: pending → running is Ok and reflected in DB.
        set_status(&db, &run.id, RunStatus::Running, Some(1000), None)
            .await
            .unwrap();
        let updated = get(&db, &run.id).await.unwrap().unwrap();
        assert_eq!(updated.status, RunStatus::Running);

        // REST 중단 경로(활성 run만 aborted로).
        assert!(abort_if_active(&db, &run.id).await.unwrap());
        let aborted = get(&db, &run.id).await.unwrap().unwrap();
        assert_eq!(aborted.status, RunStatus::Aborted);

        // set_status on already-aborted run must still return Ok (the guard keeps
        // rows_affected == 0 — belt-and-suspenders contract must not be broken).
        let r = set_status(&db, &run.id, RunStatus::Completed, None, Some(2000)).await;
        assert!(r.is_ok(), "set_status on aborted run must return Ok");
        // Status must remain aborted — the guard held.
        let still_aborted = get(&db, &run.id).await.unwrap().unwrap();
        assert_eq!(still_aborted.status, RunStatus::Aborted);
    }

    /// Seed one `pending` run (scenario FK satisfied) and return its id.
    async fn seed_pending(db: &Db) -> String {
        use crate::store::scenarios;
        use handicap_engine::Scenario;
        let yaml = "version: 1\nname: test\nsteps: []";
        let scenario: Scenario = serde_yaml::from_str(yaml).unwrap();
        let sc = scenarios::insert(db, &scenario, yaml).await.unwrap();
        let profile = Profile {
            vus: 1,
            ramp_up_seconds: 0,
            duration_seconds: 1,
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
        };
        insert(db, &sc.id, yaml, &profile, &serde_json::json!({}), None)
            .await
            .unwrap()
            .id
    }

    #[tokio::test]
    async fn mark_failed_if_active_transitions_active_runs_with_message() {
        let db = test_db().await;

        // pending → failed (true) + message recorded.
        let pending = seed_pending(&db).await;
        let changed = mark_failed_if_active(&db, &pending, "worker died")
            .await
            .unwrap();
        assert!(changed, "pending run must transition to failed");
        let row = get(&db, &pending).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Failed);
        assert_eq!(row.message.as_deref(), Some("worker died"));
        assert!(row.ended_at.is_some(), "failure stamps ended_at");

        // running → failed (true).
        let running = seed_pending(&db).await;
        set_status(&db, &running, RunStatus::Running, Some(1), None)
            .await
            .unwrap();
        assert!(
            mark_failed_if_active(&db, &running, "x").await.unwrap(),
            "running run must transition to failed"
        );
    }

    #[tokio::test]
    async fn mark_failed_if_active_is_noop_on_terminal_runs() {
        let db = test_db().await;

        // completed → unchanged (gRPC path already finalized it; reaper must not clobber).
        let completed = seed_pending(&db).await;
        set_status(&db, &completed, RunStatus::Completed, None, Some(2))
            .await
            .unwrap();
        assert!(
            !mark_failed_if_active(&db, &completed, "late")
                .await
                .unwrap(),
            "completed run must NOT be clobbered to failed"
        );
        assert_eq!(
            get(&db, &completed).await.unwrap().unwrap().status,
            RunStatus::Completed
        );

        // aborted → unchanged.
        let aborted = seed_pending(&db).await;
        mark_aborted(&db, &aborted).await.unwrap();
        assert!(
            !mark_failed_if_active(&db, &aborted, "late").await.unwrap(),
            "aborted run must NOT be clobbered to failed"
        );
        assert_eq!(
            get(&db, &aborted).await.unwrap().unwrap().status,
            RunStatus::Aborted
        );

        // unknown run id → no-op false (no panic).
        assert!(
            !mark_failed_if_active(&db, "does-not-exist", "x")
                .await
                .unwrap()
        );
    }

    #[test]
    fn has_any_reflects_new_status_and_window_fields() {
        // 신규 status-class / per-window 기준이 has_any를 켠다.
        assert!(
            Criteria {
                max_5xx_rate: Some(0.01),
                ..Default::default()
            }
            .has_any()
        );
        assert!(
            Criteria {
                max_4xx_count: Some(0),
                ..Default::default()
            }
            .has_any()
        );
        assert!(
            Criteria {
                min_window_rps: Some(1.0),
                ..Default::default()
            }
            .has_any()
        );
        // rps_warmup_seconds는 수식자 — 그것만으론 verdict를 만들지 않는다(N-3).
        assert!(
            !Criteria {
                rps_warmup_seconds: Some(5),
                ..Default::default()
            }
            .has_any()
        );
        assert!(!Criteria::default().has_any());
    }

    #[test]
    fn criteria_new_fields_serde_round_trip() {
        let c = Criteria {
            max_4xx_rate: Some(0.1),
            max_5xx_rate: Some(0.0),
            max_4xx_count: Some(3),
            max_5xx_count: Some(0),
            min_window_rps: Some(50.0),
            rps_warmup_seconds: Some(5),
            ..Default::default()
        };
        let j = serde_json::to_string(&c).unwrap();
        let back: Criteria = serde_json::from_str(&j).unwrap();
        assert_eq!(c, back);
        // None 필드는 직렬화에서 생략(skip_serializing_if).
        let empty = serde_json::to_string(&Criteria::default()).unwrap();
        assert_eq!(empty, "{}");
    }

    #[test]
    fn criteria_new_fields_skip_when_empty() {
        let c = Criteria {
            max_p95_ms: Some(500),
            max_error_rate: Some(0.01),
            step_criteria: vec![Criterion {
                metric: "p95_ms".into(),
                op: "max".into(),
                threshold: 300.0,
                target: "a".into(),
            }],
            ..Default::default()
        };
        // 이 변경 전 코드로 만든 문자열을 그대로 고정.
        assert_eq!(
            serde_json::to_string(&c).unwrap(),
            r#"{"max_p95_ms":500,"max_error_rate":0.01,"step_criteria":[{"metric":"p95_ms","op":"max","threshold":300.0,"target":"a"}]}"#
        );
        // 새 칸을 넣은 값은 왕복 동일.
        let full = Criteria {
            max_mean_ms: Some(3000.0),
            max_max_ms: Some(60000.0),
            max_percentiles_ms: vec![PercentileLimit {
                percentile: 99.9,
                max_ms: 8000.5,
            }],
            ..c.clone()
        };
        let back: Criteria = serde_json::from_str(&serde_json::to_string(&full).unwrap()).unwrap();
        assert_eq!(full, back);
        // has_any는 세 칸 각각만 있을 때 참.
        assert!(
            Criteria {
                max_mean_ms: Some(1.0),
                ..Default::default()
            }
            .has_any()
        );
        assert!(
            Criteria {
                max_max_ms: Some(1.0),
                ..Default::default()
            }
            .has_any()
        );
        assert!(
            Criteria {
                max_percentiles_ms: vec![PercentileLimit {
                    percentile: 90.0,
                    max_ms: 1.0
                }],
                ..Default::default()
            }
            .has_any()
        );
    }

    #[test]
    fn criteria_has_any_reflects_fields() {
        assert!(!Criteria::default().has_any());
        assert!(
            Criteria {
                max_p95_ms: Some(500),
                ..Default::default()
            }
            .has_any()
        );
        assert!(
            Criteria {
                min_rps: Some(100.0),
                ..Default::default()
            }
            .has_any()
        );
    }

    #[test]
    fn profile_open_loop_fields_roundtrip_and_default_absent() {
        // absent → None (back-compat with old profile_json rows)
        let p: Profile = serde_json::from_str(r#"{"vus":1,"duration_seconds":1}"#).unwrap();
        assert_eq!(p.target_rps, None);
        assert_eq!(p.max_in_flight, None);
        // present → round-trips
        let p2: Profile = serde_json::from_str(
            r#"{"vus":0,"duration_seconds":10,"target_rps":500,"max_in_flight":64}"#,
        )
        .unwrap();
        assert_eq!(p2.target_rps, Some(500));
        assert_eq!(p2.max_in_flight, Some(64));
    }

    #[test]
    fn profile_json_think_time_round_trip_and_old_row_defaults_none() {
        let json = r#"{"vus":1,"duration_seconds":2,"think_time":{"min_ms":100,"max_ms":500},"think_seed":7}"#;
        let p: Profile = serde_json::from_str(json).unwrap();
        assert_eq!(
            p.think_time,
            Some(handicap_engine::ThinkTime {
                min_ms: 100,
                max_ms: 500
            })
        );
        assert_eq!(p.think_seed, Some(7));
        // old row without the keys → None
        let old = r#"{"vus":1,"duration_seconds":2}"#;
        let p2: Profile = serde_json::from_str(old).unwrap();
        assert_eq!(p2.think_time, None);
        assert_eq!(p2.think_seed, None);
    }

    #[test]
    fn profile_without_criteria_field_deserializes_to_none() {
        // pre-A4a profile_json 행에는 criteria 키가 없다 — 하위 호환.
        let json = r#"{"vus":1,"ramp_up_seconds":0,"duration_seconds":2,"loop_breakdown_cap":256,"data_binding":null}"#;
        let p: Profile = serde_json::from_str(json).unwrap();
        assert!(p.criteria.is_none());
    }

    #[test]
    fn profile_with_criteria_round_trips() {
        let p = Profile {
            vus: 1,
            ramp_up_seconds: 0,
            duration_seconds: 2,
            loop_breakdown_cap: 256,
            http_timeout_seconds: 30,
            data_binding: None,
            data_bindings: vec![],
            criteria: Some(Criteria {
                max_p95_ms: Some(500),
                max_error_rate: Some(0.01),
                ..Default::default()
            }),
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
        let s = serde_json::to_string(&p).unwrap();
        let back: Profile = serde_json::from_str(&s).unwrap();
        assert_eq!(p.criteria, back.criteria);
    }

    #[tokio::test]
    async fn get_and_list_carry_verdict_json() {
        let db = test_db().await;
        let id = seed_pending(&db).await;
        // 기본은 verdict 없음.
        assert!(get(&db, &id).await.unwrap().unwrap().verdict.is_none());

        // finalize 훅이 쓸 것과 동일한 JSON을 직접 주입(Task 3의 set_verdict 의존 회피).
        let vjson = r#"{"passed":false,"criteria":[{"metric":"p95_ms","direction":"max","threshold":300.0,"actual":420.0,"passed":false}]}"#;
        sqlx::query("UPDATE runs SET verdict_json = ? WHERE id = ?")
            .bind(vjson)
            .bind(&id)
            .execute(&db)
            .await
            .unwrap();

        let got = get(&db, &id).await.unwrap().unwrap();
        let v = got.verdict.as_ref().expect("verdict parsed");
        assert!(!v.passed);
        assert_eq!(v.criteria[0].metric, "p95_ms");
        assert_eq!(v.criteria[0].actual, 420.0);

        // list 경로도 동일하게 싣는다.
        let listed = list_by_scenario(&db, &got.scenario_id).await.unwrap();
        assert!(!listed[0].verdict.as_ref().unwrap().passed);

        // 손상 JSON → None(관대, 목록 안 깨짐).
        sqlx::query("UPDATE runs SET verdict_json = 'not json' WHERE id = ?")
            .bind(&id)
            .execute(&db)
            .await
            .unwrap();
        assert!(get(&db, &id).await.unwrap().unwrap().verdict.is_none());
    }

    #[test]
    fn legacy_single_binding_folds_into_data_bindings_accessor() {
        // 옛 profile_json: data_binding(단일) only, data_bindings 없음
        let json = r#"{"vus":1,"ramp_up_seconds":0,"duration_seconds":2,
            "data_binding":{"dataset_id":"01J","policy":"per_vu","mappings":[]}}"#;
        let p: Profile = serde_json::from_str(json).unwrap();
        let eff = p.data_bindings();
        assert_eq!(eff.len(), 1);
        assert_eq!(eff[0].dataset_id, "01J");
    }

    #[test]
    fn data_bindings_vec_takes_precedence_over_legacy() {
        let json = r#"{"vus":1,"ramp_up_seconds":0,"duration_seconds":2,
            "data_bindings":[
                {"dataset_id":"A","policy":"per_vu","mappings":[]},
                {"dataset_id":"B","policy":"unique","mappings":[]}]}"#;
        let p: Profile = serde_json::from_str(json).unwrap();
        assert_eq!(p.data_bindings().len(), 2);
    }

    #[test]
    fn no_binding_yields_empty_accessor() {
        let json = r#"{"vus":1,"ramp_up_seconds":0,"duration_seconds":2}"#;
        let p: Profile = serde_json::from_str(json).unwrap();
        assert!(p.data_bindings().is_empty());
    }

    #[test]
    fn profile_stages_serde_roundtrip_and_default_absent() {
        // present → parses
        let j = serde_json::json!({
            "vus": 0, "duration_seconds": 60, "max_in_flight": 50,
            "stages": [{"target": 200, "duration_seconds": 30}, {"target": 0, "duration_seconds": 30}]
        });
        let p: Profile = serde_json::from_value(j).unwrap();
        assert_eq!(p.stages.as_ref().unwrap().len(), 2);
        assert_eq!(p.stages.as_ref().unwrap()[0].target, 200);
        // absent → None (old rows, no migration)
        let j2 = serde_json::json!({ "vus": 1, "duration_seconds": 10 });
        let p2: Profile = serde_json::from_value(j2).unwrap();
        assert!(p2.stages.is_none());
        // None → omitted from output (skip_serializing_if)
        let out = serde_json::to_value(&p2).unwrap();
        assert!(out.get("stages").is_none());
    }

    #[test]
    fn none_graceful_cap_omitted_from_json() {
        let p = profile_fixture(|_| {}); // graceful_ramp_down_seconds: None
        let j = serde_json::to_value(&p).unwrap();
        assert!(
            j.get("graceful_ramp_down_seconds").is_none(),
            "None must be omitted (byte-identical)"
        );
    }

    #[test]
    fn none_connect_timeout_omitted_from_json() {
        // skip_serializing_if → 키 부재(null 아님). UI Zod `.optional()`의 근거.
        let p = profile_fixture(|_| {}); // connect_timeout_seconds: None
        let j = serde_json::to_value(&p).unwrap();
        assert!(
            j.get("connect_timeout_seconds").is_none(),
            "None must be omitted (byte-identical)"
        );
    }

    #[test]
    fn profile_json_without_connect_timeout_deserializes() {
        // 하위호환: E3 이전에 저장된 profile_json엔 키가 없다.
        let p: Profile = serde_json::from_str(r#"{"duration_seconds":10}"#).unwrap();
        assert_eq!(p.connect_timeout_seconds, None);
    }

    #[test]
    fn apply_scenario_think_time_defaults_true_and_skips_when_true() {
        // Old profile_json (no field) → deserializes to true (apply = byte-identical history).
        let old = r#"{"vus":1,"duration_seconds":10}"#;
        let p: Profile = serde_json::from_str(old).unwrap();
        assert!(
            p.apply_scenario_think_time,
            "absent field must default to apply=true"
        );

        // true → omitted from JSON (byte-identical storage).
        let json = serde_json::to_string(&p).unwrap();
        assert!(
            !json.contains("apply_scenario_think_time"),
            "apply=true must be skipped in serialization: {json}"
        );

        // false → serialized, and round-trips.
        let mut p2 = p.clone();
        p2.apply_scenario_think_time = false;
        let json2 = serde_json::to_string(&p2).unwrap();
        assert!(json2.contains("\"apply_scenario_think_time\":false"));
        let back: Profile = serde_json::from_str(&json2).unwrap();
        assert!(!back.apply_scenario_think_time);
    }

    async fn auto_stop_run(db: &Db) -> String {
        use crate::store::scenarios;
        use handicap_engine::Scenario;
        let yaml = "version: 1\nname: as-sc\nsteps: []";
        let scenario: Scenario = serde_yaml::from_str(yaml).unwrap();
        let sc = scenarios::insert(db, &scenario, yaml).await.unwrap();
        let p = profile_fixture(|_| {});
        insert(db, &sc.id, yaml, &p, &serde_json::json!({}), None)
            .await
            .unwrap()
            .id
    }

    fn auto_stop_rec() -> crate::auto_stop::AutoStopRecord {
        crate::auto_stop::AutoStopRecord {
            stop: None,
            suspended_seconds: 7,
        }
    }

    #[tokio::test]
    async fn complete_with_auto_stop_guarded() {
        let db = test_db().await;
        let rec = auto_stop_rec();

        let id = auto_stop_run(&db).await;
        set_status(&db, &id, RunStatus::Running, Some(1), None)
            .await
            .unwrap();
        assert!(complete_with_auto_stop(&db, &id, 99, &rec).await.unwrap());
        let got = get(&db, &id).await.unwrap().unwrap();
        assert_eq!(got.status, RunStatus::Completed);
        assert_eq!(got.ended_at, Some(99));
        assert_eq!(got.auto_stop, Some(rec.clone()));

        // aborted row: guarded -> false, status/record untouched.
        let id2 = auto_stop_run(&db).await;
        mark_aborted(&db, &id2).await.unwrap();
        let before = get(&db, &id2).await.unwrap().unwrap();
        assert!(!complete_with_auto_stop(&db, &id2, 99, &rec).await.unwrap());
        let after = get(&db, &id2).await.unwrap().unwrap();
        assert_eq!(after.status, RunStatus::Aborted);
        assert_eq!(after.ended_at, before.ended_at);
        assert!(after.auto_stop.is_none());
    }

    #[tokio::test]
    async fn mark_aborted_clears_auto_stop_record() {
        let db = test_db().await;
        let id = auto_stop_run(&db).await;
        assert!(
            complete_with_auto_stop(&db, &id, 5, &auto_stop_rec())
                .await
                .unwrap()
        );
        assert!(get(&db, &id).await.unwrap().unwrap().auto_stop.is_some());
        mark_aborted(&db, &id).await.unwrap();
        let got = get(&db, &id).await.unwrap().unwrap();
        assert_eq!(got.status, RunStatus::Aborted);
        assert!(got.auto_stop.is_none());
    }

    #[tokio::test]
    async fn abort_if_active_marks_pending_and_running() {
        let db = test_db().await;
        let pending = auto_stop_run(&db).await;
        let running = auto_stop_run(&db).await;
        set_status(&db, &running, RunStatus::Running, Some(1), None)
            .await
            .unwrap();
        sqlx::query("UPDATE runs SET message = '기존 사유' WHERE id = ?")
            .bind(&running)
            .execute(&db)
            .await
            .unwrap();
        for id in [&pending, &running] {
            assert!(abort_if_active(&db, id).await.unwrap());
            let got = get(&db, id).await.unwrap().unwrap();
            assert_eq!(got.status, RunStatus::Aborted);
            assert!(got.ended_at.is_some());
            let want = (id == &running).then(|| "기존 사유".to_string());
            assert_eq!(got.message, want);
        }
    }

    #[tokio::test]
    async fn status_of_reads_status_or_none() {
        let db = test_db().await;
        let id = auto_stop_run(&db).await;
        assert_eq!(status_of(&db, &id).await.unwrap(), Some(RunStatus::Pending));
        set_status(&db, &id, RunStatus::Running, Some(1), None)
            .await
            .unwrap();
        assert_eq!(status_of(&db, &id).await.unwrap(), Some(RunStatus::Running));
        assert_eq!(status_of(&db, "missing").await.unwrap(), None);
    }

    #[tokio::test]
    async fn abort_if_active_skips_finished() {
        let db = test_db().await;
        let id = auto_stop_run(&db).await;
        set_status(&db, &id, RunStatus::Completed, Some(1), Some(5))
            .await
            .unwrap();
        assert!(!abort_if_active(&db, &id).await.unwrap());
        let got = get(&db, &id).await.unwrap().unwrap();
        assert_eq!(got.status, RunStatus::Completed);
        assert_eq!(got.ended_at, Some(5));
    }

    #[tokio::test]
    async fn set_abort_reason_writes_only_when_absent() {
        let db = test_db().await;
        let id = auto_stop_run(&db).await;
        assert!(abort_if_active(&db, &id).await.unwrap());
        assert!(set_abort_reason_if_absent(&db, &id, "첫째").await.unwrap());
        assert!(!set_abort_reason_if_absent(&db, &id, "둘째").await.unwrap());
        let got = get(&db, &id).await.unwrap().unwrap();
        assert_eq!(got.message.as_deref(), Some("첫째"));
    }

    #[tokio::test]
    async fn set_abort_reason_skips_non_aborted() {
        let db = test_db().await;
        let id = auto_stop_run(&db).await;
        set_status(&db, &id, RunStatus::Running, Some(1), None)
            .await
            .unwrap();
        assert!(!set_abort_reason_if_absent(&db, &id, "사유").await.unwrap());
        assert_eq!(get(&db, &id).await.unwrap().unwrap().message, None);
    }

    #[test]
    fn abort_msg_partial_text() {
        assert_eq!(
            abort_msg_partial(1, 2),
            "부하기 2대 중 1대만 접속한 상태에서 중단했습니다"
        );
    }

    #[tokio::test]
    async fn get_and_list_carry_auto_stop() {
        let db = test_db().await;
        let id = auto_stop_run(&db).await;
        assert!(get(&db, &id).await.unwrap().unwrap().auto_stop.is_none());
        assert!(
            complete_with_auto_stop(&db, &id, 5, &auto_stop_rec())
                .await
                .unwrap()
        );
        let got = get(&db, &id).await.unwrap().unwrap();
        assert_eq!(got.auto_stop, Some(auto_stop_rec()));
        let listed = list_by_scenario(&db, &got.scenario_id).await.unwrap();
        assert_eq!(listed[0].auto_stop, Some(auto_stop_rec()));

        // corrupt JSON -> None, row still readable.
        sqlx::query("UPDATE runs SET auto_stop_json = '{not json' WHERE id = ?")
            .bind(&id)
            .execute(&db)
            .await
            .unwrap();
        assert!(get(&db, &id).await.unwrap().unwrap().auto_stop.is_none());
        let listed = list_by_scenario(&db, &got.scenario_id).await.unwrap();
        assert!(listed[0].auto_stop.is_none());
    }

    #[tokio::test]
    async fn insert_writes_current_rule() {
        use crate::store::scenarios;
        use handicap_engine::Scenario;
        let db = test_db().await;
        let yaml = "version: 1\nname: rule-sc\nsteps: []";
        let scenario: Scenario = serde_yaml::from_str(yaml).unwrap();
        let sc = scenarios::insert(&db, &scenario, yaml).await.unwrap();
        let run = insert(
            &db,
            &sc.id,
            yaml,
            &profile_fixture(|_| {}),
            &serde_json::json!({}),
            None,
        )
        .await
        .unwrap();
        assert_eq!(run.status_rule, STATUS_RULE_CURRENT);
        assert_eq!(STATUS_RULE_CURRENT, 2);
        let got = get(&db, &run.id).await.unwrap().unwrap();
        assert_eq!(got.status_rule, 2);
        let listed = list_by_scenario(&db, &sc.id).await.unwrap();
        assert_eq!(listed[0].status_rule, 2);
    }

    #[tokio::test]
    async fn migration_0029_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let url = format!("sqlite://{}", dir.path().join("a.db").display());
        let db = store::connect(&url).await.unwrap();
        db.close().await;
        let db = store::connect(&url).await.expect("second connect");
        let n: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM pragma_table_info('runs') WHERE name = 'status_rule'",
        )
        .fetch_one(&db)
        .await
        .unwrap();
        assert_eq!(n, 1);
    }

    #[tokio::test]
    async fn legacy_row_reads_status_rule_1() {
        use crate::store::scenarios;
        use handicap_engine::Scenario;
        use sqlx::Connection;
        let dir = tempfile::tempdir().unwrap();
        let url = format!("sqlite://{}", dir.path().join("b.db").display());
        let db = store::connect(&url).await.unwrap();
        let yaml = "version: 1\nname: legacy\nsteps: []";
        let scenario: Scenario = serde_yaml::from_str(yaml).unwrap();
        let sc = scenarios::insert(&db, &scenario, yaml).await.unwrap();
        // 칸이 생기기 전의 옛 스키마를 흉내낸다: 풀을 닫고 새 단일 연결로 칸을 지우고
        // 옛 모양으로 행을 넣는다(풀 연결마다 스키마 캐시가 달라 DROP이 간헐 실패했다).
        db.close().await;
        let mut c = sqlx::SqliteConnection::connect(&url).await.unwrap();
        sqlx::query("ALTER TABLE runs DROP COLUMN status_rule")
            .execute(&mut c)
            .await
            .unwrap();
        let pj = serde_json::to_string(&profile_fixture(|_| {})).unwrap();
        sqlx::query(
            "INSERT INTO runs(id,scenario_id,scenario_yaml,profile_json,env_json,status,created_at) \
             VALUES('OLD1',?,?,?,'{}','completed',1)",
        )
        .bind(&sc.id)
        .bind(yaml)
        .bind(&pj)
        .execute(&mut c)
        .await
        .unwrap();
        c.close().await.unwrap();
        let db = store::connect(&url).await.unwrap();
        let got = get(&db, "OLD1").await.unwrap().unwrap();
        assert_eq!(got.status_rule, STATUS_RULE_LEGACY);
        assert_eq!(got.status_rule, 1);
    }

    #[test]
    fn narrow_latency_rule_maps_unknown_to_legacy() {
        assert_eq!(narrow_latency_rule(1), LATENCY_RULE_LEGACY);
        assert_eq!(narrow_latency_rule(2), LATENCY_RULE_CURRENT);
        assert_eq!(narrow_latency_rule(0), LATENCY_RULE_LEGACY);
        assert_eq!(narrow_latency_rule(3), LATENCY_RULE_LEGACY);
        assert_eq!(narrow_latency_rule(258), LATENCY_RULE_LEGACY);
        assert_eq!(narrow_latency_rule(-1), LATENCY_RULE_LEGACY);
    }

    #[tokio::test]
    async fn insert_stamps_latency_rule_current() {
        use crate::store::scenarios;
        use handicap_engine::Scenario;
        let db = test_db().await;
        let yaml = "version: 1\nname: lat-rule-sc\nsteps: []";
        let scenario: Scenario = serde_yaml::from_str(yaml).unwrap();
        let sc = scenarios::insert(&db, &scenario, yaml).await.unwrap();
        let run = insert(
            &db,
            &sc.id,
            yaml,
            &profile_fixture(|_| {}),
            &serde_json::json!({}),
            None,
        )
        .await
        .unwrap();
        assert_eq!(run.latency_rule, LATENCY_RULE_CURRENT);
        assert_eq!(LATENCY_RULE_CURRENT, 2);
        let got = get(&db, &run.id).await.unwrap().unwrap();
        assert_eq!(got.latency_rule, LATENCY_RULE_CURRENT);
        let listed = list_by_scenario(&db, &sc.id).await.unwrap();
        assert_eq!(listed[0].latency_rule, LATENCY_RULE_CURRENT);
    }

    #[tokio::test]
    async fn migration_0030_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let url = format!("sqlite://{}", dir.path().join("c.db").display());
        let db = store::connect(&url).await.unwrap();
        db.close().await;
        let db = store::connect(&url).await.expect("second connect");
        let n: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM pragma_table_info('runs') WHERE name = 'latency_rule'",
        )
        .fetch_one(&db)
        .await
        .unwrap();
        assert_eq!(n, 1);
    }

    #[tokio::test]
    async fn legacy_row_reads_latency_rule_1() {
        use crate::store::scenarios;
        use handicap_engine::Scenario;
        use sqlx::Connection;
        let dir = tempfile::tempdir().unwrap();
        let url = format!("sqlite://{}", dir.path().join("d.db").display());
        let db = store::connect(&url).await.unwrap();
        let yaml = "version: 1\nname: legacy-lat\nsteps: []";
        let scenario: Scenario = serde_yaml::from_str(yaml).unwrap();
        let sc = scenarios::insert(&db, &scenario, yaml).await.unwrap();
        db.close().await;
        let mut c = sqlx::SqliteConnection::connect(&url).await.unwrap();
        sqlx::query("ALTER TABLE runs DROP COLUMN latency_rule")
            .execute(&mut c)
            .await
            .unwrap();
        let pj = serde_json::to_string(&profile_fixture(|_| {})).unwrap();
        sqlx::query(
            "INSERT INTO runs(id,scenario_id,scenario_yaml,profile_json,env_json,status,created_at) \
             VALUES('OLD2',?,?,?,'{}','completed',1)",
        )
        .bind(&sc.id)
        .bind(yaml)
        .bind(&pj)
        .execute(&mut c)
        .await
        .unwrap();
        c.close().await.unwrap();
        let db = store::connect(&url).await.unwrap();
        let got = get(&db, "OLD2").await.unwrap().unwrap();
        assert_eq!(got.latency_rule, LATENCY_RULE_LEGACY);
        assert_eq!(got.latency_rule, 1);
    }
}
