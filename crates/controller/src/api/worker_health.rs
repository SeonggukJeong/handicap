//! 부하기 상태 초별 줄 조회 (worker-overload A2).

use axum::Json;
use std::collections::HashMap;

use axum::extract::{Path, Query, State};

use crate::api::runs::worker_health_bounds;
use crate::app::AppState;
use crate::error::ApiError;
use crate::store::runs;
use crate::store::worker_health as store_wh;
use crate::worker_health::{
    CPU_SATURATED_PERMILLE, LIVE_READ_SPAN_S, LiveInput, STALL_US, SecondsResponse,
    WorkerHealthLive, WorkerRows, add_sibling_cpu, build_live, build_worker_seconds,
    bundle_siblings,
};

#[derive(Debug, serde::Deserialize)]
pub struct SecondsParams {
    worker_id: Option<String>,
}

/// `GET /api/runs/{id}/worker-health/seconds?worker_id=` — 그 부하기 한 대의 판정받은 줄을 열 배열로.
pub async fn seconds(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(params): Query<SecondsParams>,
) -> Result<Json<SecondsResponse>, ApiError> {
    let db = &state.db;
    let run = runs::get(db, &id).await?.ok_or(ApiError::NotFound)?;
    let worker_id = params
        .worker_id
        .ok_or_else(|| ApiError::BadRequest("worker_id is required".into()))?;
    let members = store_wh::run_workers(db, &id).await?;
    let target = members
        .iter()
        .position(|m| m.worker_id == worker_id)
        .ok_or(ApiError::NotFound)?;
    let (origin, end_ts) = worker_health_bounds(db, &id, run.ended_at).await?;
    let member = members[target].clone();
    // 판정할 줄이 없으면(옛 부하기·기준점 없음) 묶음 합도 줄도 읽지 않는다.
    if !member.reports_health || origin.is_none() {
        let one = build_worker_seconds(
            WorkerRows {
                worker: member,
                rows: Vec::new(),
            },
            HashMap::new(),
            origin,
            end_ts,
        );
        return Ok(Json(SecondsResponse {
            origin_ts: origin,
            workers: vec![one],
        }));
    }
    let mut sibling_cpu = HashMap::new();
    for j in bundle_siblings(&members, target) {
        store_wh::for_each_proc_cpu(db, &id, &members[j].worker_id, end_ts, |ts, cpu| {
            add_sibling_cpu(&mut sibling_cpu, ts, cpu)
        })
        .await?;
    }
    let rows = store_wh::health_seconds_of(db, &id, &worker_id, end_ts).await?;
    let one = build_worker_seconds(
        WorkerRows {
            worker: member,
            rows,
        },
        sibling_cpu,
        origin,
        end_ts,
    );
    Ok(Json(SecondsResponse {
        origin_ts: origin,
        workers: vec![one],
    }))
}

/// 실행 중 run의 부하기 상태 값. 구성원 줄이 없으면 `None`. 읽기가 실패하면 로그만 남기고
/// `None` — 실행 중 run의 `GET /api/runs/{id}`가 상태 읽기 때문에 500이 되면 안 된다.
pub(crate) async fn live_for_run(state: &AppState, run_id: &str) -> Option<WorkerHealthLive> {
    match read_live(state, run_id).await {
        Ok(live) => live,
        Err(e) => {
            tracing::warn!(?run_id, error = %e, "worker health live read failed");
            None
        }
    }
}

async fn read_live(state: &AppState, run_id: &str) -> sqlx::Result<Option<WorkerHealthLive>> {
    let db = &state.db;
    let members = store_wh::run_workers(db, run_id).await?;
    if members.is_empty() {
        return Ok(None);
    }
    let origin = crate::store::metrics::first_metric_second(db, run_id).await?;
    let liveness = state
        .coord
        .health_liveness(run_id, tokio::time::Instant::now())
        .await;
    let mut inputs = Vec::with_capacity(members.len());
    for worker in members {
        let (recent, overloaded_seconds, first_swap_bytes) = if worker.reports_health {
            let recent =
                store_wh::recent_health_seconds(db, run_id, &worker.worker_id, LIVE_READ_SPAN_S)
                    .await?;
            match origin {
                Some(o) => {
                    let hot = store_wh::count_hot_seconds(
                        db,
                        run_id,
                        &worker.worker_id,
                        o,
                        CPU_SATURATED_PERMILLE,
                        STALL_US,
                    )
                    .await?;
                    let swap = store_wh::first_swap_since(db, run_id, &worker.worker_id, o).await?;
                    (recent, u64::try_from(hot).unwrap_or(0), swap)
                }
                None => (recent, 0, None),
            }
        } else {
            (Vec::new(), 0, None)
        };
        let live = liveness.as_ref().and_then(|m| m.get(&worker.worker_id));
        inputs.push(LiveInput {
            silent_for_ms: live
                .and_then(|l| l.silent_for)
                .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX)),
            finished: live.is_some_and(|l| l.finished),
            worker,
            recent,
            overloaded_seconds,
            first_swap_bytes,
        });
    }
    Ok(build_live(inputs))
}
