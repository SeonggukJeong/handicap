//! Jennifer 연결·기준선·도메인 목록 REST. 토큰은 어떤 응답에도 싣지 않는다.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use futures::StreamExt;
use serde::{Deserialize, Serialize};

use crate::app::AppState;
use crate::error::ApiError;
use crate::jennifer::client::{
    DOMAIN_LIST_TIMEOUT, DomainInfo, FetchError, FetchErrorKind, JenniferClient, validate_base_url,
    validate_token,
};
use crate::jennifer::config::{Baseline, Baselines, POLL_SECONDS_RANGE};
use crate::jennifer::read::{
    self, DomainBuilder, DomainMetrics, Elapsed, StoredSnapshot, collecting, lag_seconds, tps_sum,
};
use crate::store::jennifer::SampleRow;
use crate::store::jennifer::{
    self as store_jennifer, ConnectionRow, TokenRequired, TooManyBaselines,
};
use crate::store::runs::{self, RunStatus};
use crate::store::{metrics as store_metrics, now_ms, open_loop};

const NODE_CORES_RANGE: std::ops::RangeInclusive<u32> = 1..=1024;
const TOKEN_REQUIRED_MESSAGE: &str = "처음 등록하거나 주소를 바꿀 때는 토큰을 함께 보내야 합니다";
/// 숫자는 `MAX_BASELINE_DOMAINS`(1024).
const TOO_MANY_BASELINES_MESSAGE: &str = "기준선은 도메인 1,024개까지 저장할 수 있습니다";
const BASELINE_RANGE: std::ops::RangeInclusive<u32> = 1..=10_000_000;

#[derive(Serialize)]
#[serde(untagged)]
pub enum ConnectionResponse {
    Registered(Registered),
    Unregistered { registered: bool },
}

#[derive(Serialize)]
pub struct Registered {
    registered: bool,
    id: i64,
    name: String,
    base_url: String,
    node_cores: Option<u32>,
    poll_seconds: u32,
    baselines: Baselines,
}

fn registered(row: ConnectionRow) -> Registered {
    Registered {
        registered: true,
        id: row.id,
        name: row.name,
        base_url: row.base_url,
        node_cores: row.node_cores,
        poll_seconds: row.poll_seconds,
        baselines: row.baselines,
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PutConnection {
    base_url: String,
    token: Option<String>,
    node_cores: Option<u32>,
    poll_seconds: u32,
}

#[derive(Serialize)]
pub struct BaselinesResponse {
    baselines: Baselines,
}

#[derive(Serialize)]
pub struct DomainsResponse {
    domains: Vec<DomainInfo>,
}

pub async fn get_connection(
    State(state): State<AppState>,
) -> Result<Json<ConnectionResponse>, ApiError> {
    let row = store_jennifer::get_connection(&state.db).await?;
    Ok(Json(match row {
        Some(row) => ConnectionResponse::Registered(registered(row)),
        None => ConnectionResponse::Unregistered { registered: false },
    }))
}

pub async fn put_connection(
    State(state): State<AppState>,
    Json(req): Json<PutConnection>,
) -> Result<Json<Registered>, ApiError> {
    let base_url = validate_base_url(&req.base_url).map_err(ApiError::BadRequest)?;
    if !POLL_SECONDS_RANGE.contains(&req.poll_seconds) {
        return Err(ApiError::BadRequest("수집 간격은 5–60초여야 합니다".into()));
    }
    if req
        .node_cores
        .is_some_and(|n| !NODE_CORES_RANGE.contains(&n))
    {
        return Err(ApiError::BadRequest(
            "노드 코어 수는 1–1024여야 합니다".into(),
        ));
    }
    if let Some(token) = &req.token {
        validate_token(token).map_err(ApiError::BadRequest)?;
    }
    let existing = store_jennifer::get_connection(&state.db).await?;
    let token_required = existing.as_ref().is_none_or(|row| row.base_url != base_url);
    if token_required && req.token.is_none() {
        return Err(ApiError::BadRequest(TOKEN_REQUIRED_MESSAGE.into()));
    }
    let row = store_jennifer::upsert_connection(
        &state.db,
        &base_url,
        req.token.as_deref(),
        req.node_cores,
        req.poll_seconds,
        now_ms(),
    )
    .await?
    .map_err(|TokenRequired| ApiError::BadRequest(TOKEN_REQUIRED_MESSAGE.into()))?;
    Ok(Json(registered(row)))
}

pub async fn put_baselines(
    State(state): State<AppState>,
    Json(raw): Json<std::collections::BTreeMap<String, Baseline>>,
) -> Result<Json<BaselinesResponse>, ApiError> {
    let mut patch = Baselines::new();
    for (key, b) in raw {
        let domain_id: i64 = key
            .parse()
            .ok()
            .filter(|n: &i64| *n > 0 && n.to_string() == key)
            .ok_or_else(|| ApiError::Unprocessable("도메인 번호는 양의 정수여야 합니다".into()))?;
        validate_baseline(&b)?;
        patch.insert(domain_id, b);
    }
    let merged = store_jennifer::patch_baselines(&state.db, &patch, now_ms())
        .await?
        .ok_or(ApiError::NotFound)?
        .map_err(|TooManyBaselines| ApiError::BadRequest(TOO_MANY_BASELINES_MESSAGE.into()))?;
    Ok(Json(BaselinesResponse { baselines: merged }))
}

fn validate_baseline(b: &Baseline) -> Result<(), ApiError> {
    let values = [
        b.mem_request_mb,
        b.mem_limit_mb,
        b.cpu_request_m,
        b.cpu_limit_m,
    ];
    if values.iter().flatten().any(|v| !BASELINE_RANGE.contains(v)) {
        return Err(ApiError::BadRequest(
            "기준선 값은 1–10,000,000이어야 합니다".into(),
        ));
    }
    Ok(())
}

pub async fn delete_connection(State(state): State<AppState>) -> Result<StatusCode, ApiError> {
    store_jennifer::delete_connection(&state.db).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn list_domains(
    State(state): State<AppState>,
) -> Result<Json<DomainsResponse>, ApiError> {
    let row = store_jennifer::get_connection(&state.db)
        .await?
        .ok_or(ApiError::NotFound)?;
    let client = JenniferClient::new(&row.base_url, &row.token).map_err(|_| {
        ApiError::Internal(anyhow::anyhow!("저장된 Jennifer 연결을 쓸 수 없습니다"))
    })?;
    let domains = client
        .list_domains(DOMAIN_LIST_TIMEOUT)
        .await
        .map_err(|e| ApiError::BadGateway(upstream_message(&e)))?;
    Ok(Json(DomainsResponse { domains }))
}

fn upstream_message(e: &FetchError) -> String {
    match e.kind {
        FetchErrorKind::Timeout => "Jennifer가 응답하지 않았습니다(10초)".to_string(),
        FetchErrorKind::Connect => "Jennifer에 연결하지 못했습니다".to_string(),
        FetchErrorKind::HttpStatus(status) => {
            format!("Jennifer가 오류 응답을 보냈습니다(상태 코드 {status})")
        }
        FetchErrorKind::BadBody => "Jennifer 응답을 읽지 못했습니다".to_string(),
    }
}

#[derive(Serialize)]
pub struct RunJennifer {
    collecting: bool,
    note: Option<String>,
    snapshot: Option<StoredSnapshot>,
    timing: Option<TimingOut>,
    t0_ms: Option<i64>,
    end_ms: Option<i64>,
    load: Option<LoadOut>,
    stair_bounds_ms: Vec<i64>,
    clock_note: bool,
    domains: Vec<DomainOut>,
}

#[derive(Serialize)]
pub struct TimingOut {
    polls: usize,
    failed: usize,
    skipped: i64,
    elapsed_ms: Option<Elapsed>,
}

#[derive(Serialize)]
pub struct LoadOut {
    t_ms: Vec<i64>,
    rps: Vec<i64>,
}

#[derive(Serialize)]
pub struct DomainOut {
    connection_id: i64,
    domain_id: i64,
    name: Option<String>,
    t_ms: Vec<i64>,
    ok: Vec<bool>,
    lag_seconds: Option<u32>,
    pod_count: usize,
    metrics: DomainMetrics,
}

#[derive(Deserialize)]
struct StoredDomain {
    domain_id: i64,
    name: Option<String>,
}

const CHANNEL_ROWS: usize = 8;

fn internal(msg: &str) -> ApiError {
    ApiError::Internal(anyhow::anyhow!("{msg}"))
}

pub async fn run_metrics(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<RunJennifer>, ApiError> {
    let db = &state.db;
    let run = runs::get(db, &id).await?.ok_or(ApiError::NotFound)?;
    let rec = store_jennifer::get_run(db, &id)
        .await?
        .ok_or(ApiError::NotFound)?;
    let Some(snapshot_json) = rec.snapshot_json.as_deref() else {
        return Ok(Json(RunJennifer {
            collecting: false,
            note: rec.note,
            snapshot: None,
            timing: None,
            t0_ms: None,
            end_ms: None,
            load: None,
            stair_bounds_ms: Vec::new(),
            clock_note: false,
            domains: Vec::new(),
        }));
    };
    let snapshot: StoredSnapshot = serde_json::from_str(snapshot_json).map_err(|e| {
        tracing::warn!(run_id = %id, error = %e, "stored jennifer snapshot unreadable");
        internal("저장된 Jennifer 수집 설정을 읽지 못했습니다")
    })?;
    let terminal = matches!(
        run.status,
        RunStatus::Completed | RunStatus::Failed | RunStatus::Aborted
    );
    let collecting = collecting(
        rec.ended_ms,
        terminal,
        run.ended_at,
        snapshot.poll_seconds,
        now_ms(),
    );
    let clock_note = !snapshot.workers_local;
    let Some(t0) = run.started_at else {
        return Ok(Json(RunJennifer {
            collecting,
            note: rec.note,
            snapshot: Some(snapshot),
            timing: Some(TimingOut {
                polls: 0,
                failed: 0,
                skipped: rec.skipped,
                elapsed_ms: None,
            }),
            t0_ms: None,
            end_ms: None,
            load: None,
            stair_bounds_ms: Vec::new(),
            clock_note,
            domains: Vec::new(),
        }));
    };

    let names: std::collections::HashMap<i64, Option<String>> = rec
        .domains_json
        .as_deref()
        .and_then(|j| serde_json::from_str::<Vec<StoredDomain>>(j).ok())
        .map(|v| v.into_iter().map(|d| (d.domain_id, d.name)).collect())
        .unwrap_or_default();

    let load_rows = store_metrics::requests_by_second(db, &id).await?;
    let load = LoadOut {
        t_ms: load_rows
            .iter()
            .map(|(ts, _)| ts.saturating_mul(1000).saturating_sub(t0))
            .collect(),
        rps: load_rows.iter().map(|(_, n)| *n).collect(),
    };
    let load_secs: Vec<(i64, i64)> = load_rows
        .iter()
        .map(|(ts, n)| {
            (
                ts.saturating_mul(1000).saturating_sub(t0).div_euclid(1000),
                *n,
            )
        })
        .collect();

    let mut stair_bounds_ms = Vec::new();
    if let Some(stair) = &run.profile.stair {
        let starts = open_loop::worker_starts(db, &id).await?;
        if let Some(first) = starts.iter().map(|s| s.started_at_ms).min() {
            let step_ms = i64::from(stair.ramp_seconds + stair.hold_seconds) * 1000;
            stair_bounds_ms = (0..stair.targets.len())
                .map(|i| {
                    first
                        .saturating_sub(t0)
                        .saturating_add((i as i64).saturating_mul(step_ms))
                })
                .collect();
        }
    }

    let mut domains = Vec::new();
    let mut polls = 0;
    let mut failed = 0;
    let mut sent_recv_ok = Vec::new();
    let mut latest_t_ms: i64 = 0;
    for (connection_id, domain_id) in store_jennifer::sample_domains(db, &id).await? {
        let (tx, mut rx) = tokio::sync::mpsc::channel::<SampleRow>(CHANNEL_ROWS);
        let handle = tokio::task::spawn_blocking(move || {
            let mut builder = DomainBuilder::new(t0);
            while let Some(row) = rx.blocking_recv() {
                builder.push(row);
            }
            builder.finish()
        });
        let mut stream = std::pin::pin!(store_jennifer::samples_stream(
            db,
            &id,
            connection_id,
            domain_id
        ));
        let mut read_failed = false;
        while let Some(item) = stream.next().await {
            match item {
                Ok(row) => {
                    if tx.send(row).await.is_err() {
                        break;
                    }
                }
                Err(e) => {
                    tracing::warn!(run_id = %id, error = %e, "jennifer sample stream failed");
                    read_failed = true;
                    break;
                }
            }
        }
        // 수신 쪽 `blocking_recv`는 송신자가 모두 drop돼야 끝난다.
        drop(tx);
        if read_failed {
            return Err(internal("Jennifer 표본을 읽지 못했습니다"));
        }
        let series = handle.await.map_err(|e| {
            tracing::warn!(run_id = %id, error = %e, "jennifer sample task failed");
            internal("Jennifer 표본 계산이 중단되었습니다")
        })?;

        polls += series.ok.len();
        failed += series.ok.iter().filter(|ok| !**ok).count();
        latest_t_ms = latest_t_ms.max(series.t_ms.iter().copied().max().unwrap_or(0));
        let jennifer: Vec<(i64, f64)> = tps_sum(&series)
            .into_iter()
            .map(|(i, v)| (series.t_ms[i].div_euclid(1000), v))
            .collect();
        let lag = lag_seconds(&load_secs, &jennifer);
        sent_recv_ok.extend_from_slice(&series.sent_recv_ok);
        domains.push(DomainOut {
            connection_id,
            domain_id,
            name: names.get(&domain_id).cloned().flatten(),
            t_ms: series.t_ms,
            ok: series.ok,
            lag_seconds: lag,
            pod_count: series.pod_count,
            metrics: series.metrics,
        });
    }

    let end_ms = match run.ended_at {
        Some(ended) => ended.saturating_sub(t0),
        None => latest_t_ms.max(0),
    };
    Ok(Json(RunJennifer {
        collecting,
        note: rec.note,
        snapshot: Some(snapshot),
        timing: Some(TimingOut {
            polls,
            failed,
            skipped: rec.skipped,
            elapsed_ms: read::elapsed(&sent_recv_ok),
        }),
        t0_ms: Some(t0),
        end_ms: Some(end_ms),
        load: Some(load),
        stair_bounds_ms,
        clock_note,
        domains,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn err(kind: FetchErrorKind) -> FetchError {
        FetchError { kind }
    }

    #[test]
    fn too_many_baselines_message_matches_cap() {
        assert_eq!(crate::jennifer::config::MAX_BASELINE_DOMAINS, 1024);
        assert!(TOO_MANY_BASELINES_MESSAGE.contains("1,024개"));
    }

    #[test]
    fn upstream_message_four_kinds_verbatim() {
        assert_eq!(
            upstream_message(&err(FetchErrorKind::Timeout)),
            "Jennifer가 응답하지 않았습니다(10초)"
        );
        assert_eq!(
            upstream_message(&err(FetchErrorKind::Connect)),
            "Jennifer에 연결하지 못했습니다"
        );
        assert_eq!(
            upstream_message(&err(FetchErrorKind::HttpStatus(503))),
            "Jennifer가 오류 응답을 보냈습니다(상태 코드 503)"
        );
        assert_eq!(
            upstream_message(&err(FetchErrorKind::BadBody)),
            "Jennifer 응답을 읽지 못했습니다"
        );
    }
}
