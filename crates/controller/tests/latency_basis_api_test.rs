//! `Profile.latency_basis`: 저장·검사. 없는 값은 채우지 않고, 모르는 값은 422가 아니라 400.

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use handicap_controller::dispatcher::NoopDispatcher;
use handicap_controller::grpc::coordinator::CoordinatorState;
use handicap_controller::{app, store};
use serde_json::{Value, json};
use tower::ServiceExt;

const YAML: &str = "version: 1\nname: lb\nsteps:\n  - id: a\n    name: a\n    type: http\n    request:\n      method: GET\n      url: http://x\n";

fn make_app(db: store::Db) -> axum::Router {
    let coord = CoordinatorState::new(db.clone());
    app::router(app::AppState {
        db,
        coord,
        dispatcher: Arc::new(NoopDispatcher),
        ui_dir: None,
        settings: handicap_controller::settings::SettingsState::build(
            &std::collections::HashMap::new(),
            &[],
        ),
        scheduler_tz: chrono_tz::UTC,
        monitor: handicap_controller::monitor::MonitorSupervisor::default(),
    })
}

async fn send(
    app: &axum::Router,
    method: Method,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut b = Request::builder().method(method).uri(uri);
    let body = match body {
        Some(v) => {
            b = b.header("content-type", "application/json");
            Body::from(v.to_string())
        }
        None => Body::empty(),
    };
    let resp = app.clone().oneshot(b.body(body).unwrap()).await.unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn setup() -> (axum::Router, store::Db, String) {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let app = make_app(db.clone());
    let (st, v) = send(
        &app,
        Method::POST,
        "/api/scenarios",
        Some(json!({ "yaml": YAML })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let sid = v["id"].as_str().unwrap().to_string();
    (app, db, sid)
}

fn profile(basis: Option<&str>) -> Value {
    let mut p = json!({ "vus": 1, "duration_seconds": 30 });
    if let Some(b) = basis {
        p["latency_basis"] = json!(b);
    }
    p
}

async fn create_run(app: &axum::Router, sid: &str, basis: Option<&str>) -> (StatusCode, Value) {
    send(
        app,
        Method::POST,
        "/api/runs",
        Some(json!({ "scenario_id": sid, "profile": profile(basis), "env": {} })),
    )
    .await
}

async fn stored_profile_json(db: &store::Db, run_id: &str) -> String {
    sqlx::query_scalar::<_, String>("SELECT profile_json FROM runs WHERE id = ?")
        .bind(run_id)
        .fetch_one(db)
        .await
        .unwrap()
}

#[tokio::test]
async fn run_with_body_basis_is_stored_and_returned() {
    let (app, db, sid) = setup().await;
    let (st, v) = create_run(&app, &sid, Some("body")).await;
    assert_eq!(st, StatusCode::CREATED);
    let id = v["id"].as_str().unwrap();
    let (st, got) = send(&app, Method::GET, &format!("/api/runs/{id}"), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(got["profile"]["latency_basis"], "body");
    let stored: Value = serde_json::from_str(&stored_profile_json(&db, id).await).unwrap();
    assert_eq!(stored["latency_basis"], "body");
}

#[tokio::test]
async fn run_with_header_basis_is_stored_as_given() {
    let (app, db, sid) = setup().await;
    let (st, v) = create_run(&app, &sid, Some("header")).await;
    assert_eq!(st, StatusCode::CREATED);
    let id = v["id"].as_str().unwrap();
    let stored: Value = serde_json::from_str(&stored_profile_json(&db, id).await).unwrap();
    assert_eq!(stored["latency_basis"], "header");
}

#[tokio::test]
async fn run_without_basis_stores_no_key() {
    let (app, db, sid) = setup().await;
    let (st, v) = create_run(&app, &sid, None).await;
    assert_eq!(st, StatusCode::CREATED);
    let id = v["id"].as_str().unwrap();
    let raw = stored_profile_json(&db, id).await;
    let stored: Value = serde_json::from_str(&raw).unwrap();
    assert!(
        !stored.as_object().unwrap().contains_key("latency_basis"),
        "{raw}"
    );
    let (_, got) = send(&app, Method::GET, &format!("/api/runs/{id}"), None).await;
    assert!(
        !got["profile"]
            .as_object()
            .unwrap()
            .contains_key("latency_basis"),
        "{got}"
    );
    let (st, rep) = send(&app, Method::GET, &format!("/api/runs/{id}/report"), None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(
        !rep["run"]["profile"]
            .as_object()
            .unwrap()
            .contains_key("latency_basis"),
        "{rep}"
    );
}

#[tokio::test]
async fn unknown_basis_is_400_not_422() {
    let (app, _db, sid) = setup().await;
    let (st, v) = create_run(&app, &sid, Some("ttfb")).await;
    assert_eq!(st, StatusCode::BAD_REQUEST, "{v}");
    assert!(v.to_string().contains("latency_basis"), "{v}");
}

#[tokio::test]
async fn preset_save_rejects_unknown_basis_with_400() {
    let (app, _db, sid) = setup().await;
    let uri = format!("/api/scenarios/{sid}/presets");
    let (st, v) = send(
        &app,
        Method::POST,
        &uri,
        Some(json!({ "name": "p", "profile": profile(Some("ttfb")), "env": {} })),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST, "{v}");
    let (st, v) = send(
        &app,
        Method::POST,
        &uri,
        Some(json!({ "name": "p", "profile": profile(Some("body")), "env": {} })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "{v}");
    assert_eq!(v["profile"]["latency_basis"], "body");
}

#[tokio::test]
async fn schedule_save_rejects_unknown_basis_with_400() {
    let (app, _db, sid) = setup().await;
    let body = |basis: &str| {
        json!({
            "name": format!("s-{basis}"),
            "scenario_id": sid,
            "profile": profile(Some(basis)),
            "env": {},
            "trigger": { "kind": "cron", "cron_expr": "0 3 * * *" }
        })
    };
    let (st, v) = send(&app, Method::POST, "/api/schedules", Some(body("ttfb"))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST, "{v}");
    let (st, v) = send(&app, Method::POST, "/api/schedules", Some(body("body"))).await;
    assert_eq!(st, StatusCode::CREATED, "{v}");
    assert_eq!(v["profile"]["latency_basis"], "body");
}

#[tokio::test]
async fn default_latency_basis_not_applied_by_server() {
    let (app, db, sid) = setup().await;
    for value in [0, 1] {
        let (st, _) = send(
            &app,
            Method::PUT,
            "/api/settings/default_latency_basis",
            Some(json!({ "value": value })),
        )
        .await;
        assert_eq!(st, StatusCode::OK);
        let (st, v) = create_run(&app, &sid, None).await;
        assert_eq!(st, StatusCode::CREATED);
        let raw = stored_profile_json(&db, v["id"].as_str().unwrap()).await;
        let stored: Value = serde_json::from_str(&raw).unwrap();
        assert!(
            !stored.as_object().unwrap().contains_key("latency_basis"),
            "{raw}"
        );
    }
}
