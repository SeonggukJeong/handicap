//! 부하기 상태 초별 줄 조회 (worker-overload A2).

use axum::Json;
use axum::extract::{Path, State};

use crate::api::runs::worker_health_bounds;
use crate::app::AppState;
use crate::error::ApiError;
use crate::store::runs;
use crate::worker_health::{SecondsResponse, build_seconds};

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
