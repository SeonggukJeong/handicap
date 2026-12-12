//! 부하기 상태 초별 줄 조회 (worker-overload A2).

use axum::Json;
use axum::extract::{Path, State};

use crate::api::runs::worker_health_bounds;
use crate::app::AppState;
use crate::error::ApiError;
use crate::store::runs;
use crate::store::worker_health as store_wh;
use crate::worker_health::{
    CPU_SATURATED_PERMILLE, LIVE_READ_SPAN_S, LiveInput, STALL_US, SecondsResponse,
    WorkerHealthLive, build_live, build_seconds,
};

/// `GET /api/runs/{id}/worker-health/seconds` — 부하기마다 판정받은 줄을 열 배열로.
pub async fn seconds(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<SecondsResponse>, ApiError> {
    let db = &state.db;
    let run = runs::get(db, &id).await?.ok_or(ApiError::NotFound)?;
    let workers = crate::store::worker_health::load_worker_rows(db, &id).await?;
    let (origin, end_ts) = worker_health_bounds(db, &id, run.ended_at).await?;
    Ok(Json(build_seconds(workers, origin, end_ts)))
}

/// 실행 중 run의 부하기 상태 값. 구성원 줄이 없으면 `None`. 읽기가 실패하면 로그만 남기고
/// `None` — 실행 중 run의 `GET /api/runs/{id}`가 상태 읽기 때문에 500이 되면 안 된다.
pub(crate) async fn live_for_run(
    state: &AppState,
    run_id: &str,
) -> Result<Option<WorkerHealthLive>, ApiError> {
    match read_live(state, run_id).await {
        Ok(live) => Ok(live),
        Err(e) => {
            tracing::warn!(?run_id, error = %e, "worker health live read failed");
            Ok(None)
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
