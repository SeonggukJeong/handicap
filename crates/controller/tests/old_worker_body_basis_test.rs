//! 「본문까지」 run에 본문까지를 재지 못하는 옛 부하기가 끼면 풀 배정이 부하 전에 실패한다
//! (Task 8 (a)·(a2)·(b)). 「헤더까지」 run은 옛 부하기로도 그대로 배정된다.

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use handicap_controller::dispatcher::NoopDispatcher;
use handicap_controller::grpc::coordinator::{CoordinatorState, WorkerCaps, old_worker_message};
use handicap_controller::{app, store};
use handicap_proto::v1::ServerMessage;
use handicap_proto::v1::server_message::Payload as ServerPayload;
use serde_json::{Value, json};
use tokio::sync::mpsc::Receiver;
use tonic::Status;
use tower::ServiceExt;

const YAML: &str = "version: 1\nname: ow\nsteps:\n  - id: a\n    name: a\n    type: http\n    request:\n      method: GET\n      url: http://x\n";

type Rx = Receiver<Result<ServerMessage, Status>>;

async fn send(
    app: &axum::Router,
    method: Method,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let builder = Request::builder().method(method).uri(uri);
    let req = match body {
        Some(b) => builder
            .header("content-type", "application/json")
            .body(Body::from(b.to_string()))
            .unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    };
    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

/// 풀 모드 앱 + 시나리오 하나 + 유휴 부하기 둘(`w-new` 지금 버전, `w-old` 옛 버전).
async fn setup() -> (axum::Router, CoordinatorState, String, Rx, Rx) {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let coord = CoordinatorState::new(db.clone());
    coord.set_pool_mode(true);
    let app = app::router(app::AppState {
        db,
        coord: coord.clone(),
        dispatcher: Arc::new(NoopDispatcher),
        ui_dir: None,
        settings: handicap_controller::settings::SettingsState::build(
            &std::collections::HashMap::new(),
            &[],
        ),
        scheduler_tz: chrono_tz::UTC,
        monitor: handicap_controller::monitor::MonitorSupervisor::default(),
    });
    let (st, v) = send(
        &app,
        Method::POST,
        "/api/scenarios",
        Some(json!({ "yaml": YAML })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let sid = v["id"].as_str().unwrap().to_string();

    let (tx_new, rx_new) = tokio::sync::mpsc::channel(8);
    let (tx_old, rx_old) = tokio::sync::mpsc::channel(8);
    coord
        .pool_register_idle_with(
            "w-new",
            tx_new,
            10,
            "h-new".into(),
            false,
            WorkerCaps::CURRENT,
        )
        .await;
    coord
        .pool_register_idle_with(
            "w-old",
            tx_old,
            10,
            "h-old".into(),
            false,
            WorkerCaps {
                records_body: false,
                ..WorkerCaps::CURRENT
            },
        )
        .await;
    assert_eq!(coord.pool_idle_count().await, 2);
    (app, coord, sid, rx_new, rx_old)
}

/// vus 2 = 두 부하기 모두 예약된다(용량 10씩).
async fn create_run(
    app: &axum::Router,
    sid: &str,
    basis: &str,
    force: bool,
) -> (StatusCode, Value) {
    let uri = if force {
        "/api/runs?force=true"
    } else {
        "/api/runs"
    };
    send(
        app,
        Method::POST,
        uri,
        Some(json!({
            "scenario_id": sid,
            "profile": { "vus": 2, "duration_seconds": 30, "latency_basis": basis },
            "env": {}
        })),
    )
    .await
}

fn assignments(rx: &mut Rx) -> usize {
    let mut n = 0;
    while let Ok(m) = rx.try_recv() {
        if matches!(m.unwrap().payload, Some(ServerPayload::Assignment(_))) {
            n += 1;
        }
    }
    n
}

async fn assert_body_run_rejected(force: bool) {
    let (app, coord, sid, mut rx_new, mut rx_old) = setup().await;
    let (st, v) = create_run(&app, &sid, "body", force).await;
    let want = old_worker_message(&["w-old".to_string()]);
    assert_eq!(st, StatusCode::BAD_REQUEST, "{v}");
    assert_eq!(v["error"], want);

    let (st, list) = send(
        &app,
        Method::GET,
        &format!("/api/scenarios/{sid}/runs"),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let list = list["runs"].as_array().unwrap();
    assert_eq!(list.len(), 1, "{list:?}");
    assert_eq!(list[0]["status"], "failed");
    assert_eq!(list[0]["message"], want);

    assert_eq!(assignments(&mut rx_new), 0, "w-new got a RunAssignment");
    assert_eq!(assignments(&mut rx_old), 0, "w-old got a RunAssignment");
    assert_eq!(
        coord.pool_idle_count().await,
        2,
        "reservation was not released"
    );
}

/// (a) 용량을 보는 가지.
#[tokio::test]
async fn body_run_with_old_pool_worker_fails_before_load() {
    assert_body_run_rejected(false).await;
}

/// (a2) `?force` 가지(용량 검사를 건너뛰는 옛 가지).
#[tokio::test]
async fn body_run_with_old_pool_worker_fails_before_load_force() {
    assert_body_run_rejected(true).await;
}

/// (b) 「헤더까지」 run은 옛 부하기가 끼어도 정상 배정된다.
#[tokio::test]
async fn header_run_with_old_pool_worker_is_assigned() {
    let (app, coord, sid, mut rx_new, mut rx_old) = setup().await;
    let (st, v) = create_run(&app, &sid, "header", false).await;
    assert_eq!(st, StatusCode::CREATED, "{v}");
    assert_eq!(assignments(&mut rx_new), 1);
    assert_eq!(assignments(&mut rx_old), 1);
    assert_eq!(coord.pool_idle_count().await, 0);
}
