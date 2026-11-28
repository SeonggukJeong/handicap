use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::json;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ApiError {
    #[error("not found")]
    NotFound,
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("bad request: {0}")]
    BadRequest(String),
    #[error("unprocessable: {0}")]
    Unprocessable(String),
    /// 415 — body-taking routes that read raw bytes must still require `application/json`.
    #[error("unsupported media type: {0}")]
    UnsupportedMediaType(String),
    /// A 409 carrying a structured JSON body (returned verbatim, not wrapped in
    /// {error}). Used by the dataset-delete soft guard to list referencing presets.
    #[error("conflict")]
    ConflictJson(serde_json::Value),
    /// 502 — 외부 서비스 실패. 문구는 호출자가 비밀 없이 만든다.
    #[error("bad gateway: {0}")]
    BadGateway(String),
    #[error("db: {0}")]
    Db(#[from] sqlx::Error),
    #[error("scenario: {0}")]
    Scenario(#[from] handicap_engine::EngineError),
    #[error("internal: {0}")]
    Internal(#[from] anyhow::Error),
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        // ConflictJson carries a ready-made body — return it as-is.
        if let ApiError::ConflictJson(body) = self {
            return (StatusCode::CONFLICT, Json(body)).into_response();
        }
        let (status, msg) = match &self {
            ApiError::NotFound => (StatusCode::NOT_FOUND, "not found".to_string()),
            ApiError::Conflict(m) => (StatusCode::CONFLICT, m.clone()),
            ApiError::BadRequest(m) => (StatusCode::BAD_REQUEST, m.clone()),
            ApiError::Unprocessable(m) => (StatusCode::UNPROCESSABLE_ENTITY, m.clone()),
            ApiError::UnsupportedMediaType(m) => (StatusCode::UNSUPPORTED_MEDIA_TYPE, m.clone()),
            ApiError::BadGateway(m) => (StatusCode::BAD_GATEWAY, m.clone()),
            ApiError::Scenario(e) => (StatusCode::BAD_REQUEST, e.to_string()),
            ApiError::Db(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
            ApiError::Internal(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
            ApiError::ConflictJson(_) => unreachable!("handled above"),
        };
        (status, Json(json!({ "error": msg }))).into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::StatusCode;
    use axum::response::IntoResponse;

    #[test]
    fn unprocessable_maps_to_422() {
        let resp = ApiError::Unprocessable("bad scenario".into()).into_response();
        assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[test]
    fn bad_request_still_maps_to_400() {
        let resp = ApiError::BadRequest("x".into()).into_response();
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    }
}
