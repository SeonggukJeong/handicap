//! `Profile.setup_share`: 다섯 자리(run 생성, 프리셋 생성·수정, 스케줄 저장)의 시나리오 대조 검사.
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use handicap_controller::dispatcher::NoopDispatcher;
use handicap_controller::grpc::coordinator::CoordinatorState;
use handicap_controller::{app, store};
use serde_json::{Value, json};
use tower::ServiceExt;

const NO_CONNECT: &str = "준비 스텝에서 쓰는 값이 데이터셋 열에 연결돼 있지 않아 '데이터 한 행에 한 번씩'을 쓸 수 없습니다";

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

fn yaml_with_setup(url: &str) -> String {
    format!(
        "version: 1\nname: s\nsetup:\n  steps:\n    - id: \"01HX0000000000000000000001\"\n      type: http\n      name: login\n      request: {{ method: POST, url: \"{url}\" }}\nsteps:\n  - id: \"01HX0000000000000000000002\"\n    type: http\n    name: main\n    request: {{ method: GET, url: \"http://x/\" }}\n"
    )
}

const YAML_NO_SETUP: &str = "version: 1\nname: s\nsteps:\n  - id: \"01HX0000000000000000000002\"\n    type: http\n    name: main\n    request: { method: GET, url: \"http://x/\" }\n";

async fn seed_scenario(app: &axum::Router, yaml: &str) -> (String, i64) {
    let (st, v) = send(
        app,
        Method::POST,
        "/api/scenarios",
        Some(json!({ "yaml": yaml })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "{v:?}");
    (
        v["id"].as_str().unwrap().into(),
        v["version"].as_i64().unwrap(),
    )
}

async fn update_scenario(app: &axum::Router, id: &str, version: i64, yaml: &str) -> i64 {
    let (st, v) = send(
        app,
        Method::PUT,
        &format!("/api/scenarios/{id}"),
        Some(json!({ "yaml": yaml, "version": version })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{v:?}");
    v["version"].as_i64().unwrap()
}

async fn upload_dataset(app: &axum::Router, csv: &str) -> String {
    let boundary = "X-HANDICAP-BOUNDARY-8c";
    let body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.csv\"\r\nContent-Type: application/octet-stream\r\n\r\n{csv}\r\n--{boundary}--\r\n"
    );
    let req = Request::builder()
        .method(Method::POST)
        .uri("/api/datasets")
        .header(
            "content-type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(Body::from(body))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(status, StatusCode::OK, "{v:?}");
    v["id"].as_str().unwrap().into()
}

const FIVE_ROWS: &str = "account\nu1\nu2\nu3\nu4\nu5\n";

fn binding(ds: &str, var: &str, policy: &str) -> Value {
    json!({ "dataset_id": ds, "policy": policy,
        "mappings": [{ "kind": "column", "var": var, "column": "account" }] })
}

/// open-loop 10대 분산 프로필 — 계정 5행 unique 바인딩 하나.
fn ten_worker_profile(bindings: Vec<Value>, share: Option<&str>) -> Value {
    let mut p = json!({
        "vus": 0, "duration_seconds": 5, "target_rps": 10, "max_in_flight": 20,
        "worker_count": 10, "data_bindings": bindings,
    });
    if let Some(s) = share {
        p["setup_share"] = json!(s);
    }
    p
}

async fn run_count(db: &store::Db) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM runs")
        .fetch_one(db)
        .await
        .unwrap()
}

#[tokio::test]
async fn run_create_rejects_unknown_and_unconnected() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let app = make_app(db.clone());
    let (sid, _) = seed_scenario(&app, &yaml_with_setup("http://x/login/{{user}}")).await;

    let mut p = json!({ "vus": 1, "duration_seconds": 1, "setup_share": "twice" });
    let (st, v) = send(
        &app,
        Method::POST,
        "/api/runs",
        Some(json!({ "scenario_id": sid, "profile": p, "env": {} })),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST, "{v:?}");
    assert!(
        v["error"]
            .as_str()
            .unwrap()
            .contains("setup_share must be \"once\" or \"per_row\""),
        "{v:?}"
    );

    p["setup_share"] = json!("per_row");
    let (st, v) = send(
        &app,
        Method::POST,
        "/api/runs",
        Some(json!({ "scenario_id": sid, "profile": p, "env": {} })),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST, "{v:?}");
    assert!(v["error"].as_str().unwrap().contains(NO_CONNECT), "{v:?}");
    assert_eq!(run_count(&db).await, 0);
}

#[tokio::test]
async fn prep_unique_rows_below_workers_is_allowed() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let app = make_app(db.clone());
    let (sid, _) = seed_scenario(&app, &yaml_with_setup("http://x/login/{{user}}")).await;
    let ds = upload_dataset(&app, FIVE_ROWS).await;
    let post = |p: Value| {
        let app = app.clone();
        let sid = sid.clone();
        async move {
            send(
                &app,
                Method::POST,
                "/api/runs",
                Some(json!({ "scenario_id": sid, "profile": p, "env": {} })),
            )
            .await
        }
    };

    let (st, v) = post(ten_worker_profile(
        vec![binding(&ds, "user", "unique")],
        Some("per_row"),
    ))
    .await;
    assert_eq!(st, StatusCode::CREATED, "{v:?}");

    // 키만 빼면 지금의 400.
    let (st, v) = post(ten_worker_profile(
        vec![binding(&ds, "user", "unique")],
        None,
    ))
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST, "{v:?}");
    assert!(v["error"].as_str().unwrap().contains("unique"), "{v:?}");

    // 준비와 무관한 unique 5행 바인딩을 더하면 per_row여도 400.
    let (st, v) = post(ten_worker_profile(
        vec![
            binding(&ds, "user", "unique"),
            binding(&ds, "other", "unique"),
        ],
        Some("per_row"),
    ))
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST, "{v:?}");
    assert!(v["error"].as_str().unwrap().contains("unique"), "{v:?}");
}

#[tokio::test]
async fn preset_save_applies_the_same_checks() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let app = make_app(db.clone());
    let (sid, _) = seed_scenario(&app, &yaml_with_setup("http://x/login/{{user}}")).await;
    let (plain_sid, _) = seed_scenario(&app, YAML_NO_SETUP).await;
    let bad = json!({ "vus": 1, "duration_seconds": 1, "setup_share": "per_row" });

    let (st, v) = send(
        &app,
        Method::POST,
        &format!("/api/scenarios/{sid}/presets"),
        Some(json!({ "name": "p", "profile": bad, "env": {} })),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST, "{v:?}");
    assert!(v["error"].as_str().unwrap().contains(NO_CONNECT), "{v:?}");

    // 수정 경로: 키 없는 프리셋을 만든 뒤 per_row로 고치면 400.
    let ok = json!({ "vus": 1, "duration_seconds": 1 });
    let (st, v) = send(
        &app,
        Method::POST,
        &format!("/api/scenarios/{sid}/presets"),
        Some(json!({ "name": "p", "profile": ok, "env": {} })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "{v:?}");
    let pid = v["id"].as_str().unwrap().to_string();
    let (st, v) = send(
        &app,
        Method::PUT,
        &format!("/api/presets/{pid}"),
        Some(json!({ "name": "p", "profile": bad, "env": {} })),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST, "{v:?}");
    assert!(v["error"].as_str().unwrap().contains(NO_CONNECT), "{v:?}");

    // 준비 스텝 없는 시나리오면 저장된 프로필에 키가 없다(생성·수정 둘 다).
    let once = json!({ "vus": 1, "duration_seconds": 1, "setup_share": "once" });
    let (st, v) = send(
        &app,
        Method::POST,
        &format!("/api/scenarios/{plain_sid}/presets"),
        Some(json!({ "name": "q", "profile": once, "env": {} })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "{v:?}");
    assert!(
        !v["profile"]
            .as_object()
            .unwrap()
            .contains_key("setup_share")
    );
    let qid = v["id"].as_str().unwrap().to_string();
    let (st, v) = send(
        &app,
        Method::PUT,
        &format!("/api/presets/{qid}"),
        Some(json!({ "name": "q", "profile": once, "env": {} })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{v:?}");
    assert!(
        !v["profile"]
            .as_object()
            .unwrap()
            .contains_key("setup_share")
    );
    let stored: String = sqlx::query_scalar("SELECT profile_json FROM run_presets WHERE id = ?")
        .bind(&qid)
        .fetch_one(&db)
        .await
        .unwrap();
    assert!(!stored.contains("setup_share"), "{stored}");
}

#[tokio::test]
async fn run_create_drops_the_key_when_scenario_has_no_setup() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let app = make_app(db.clone());
    let (sid, _) = seed_scenario(&app, YAML_NO_SETUP).await;
    let p = json!({ "vus": 1, "duration_seconds": 1, "setup_share": "once" });
    let (st, v) = send(
        &app,
        Method::POST,
        "/api/runs",
        Some(json!({ "scenario_id": sid, "profile": p, "env": {} })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "{v:?}");
    let id = v["id"].as_str().unwrap().to_string();

    let (st, v) = send(&app, Method::GET, &format!("/api/runs/{id}"), None).await;
    assert_eq!(st, StatusCode::OK, "{v:?}");
    assert!(
        !v["profile"]
            .as_object()
            .unwrap()
            .contains_key("setup_share"),
        "{v:?}"
    );
    let stored: String = sqlx::query_scalar("SELECT profile_json FROM runs WHERE id = ?")
        .bind(&id)
        .fetch_one(&db)
        .await
        .unwrap();
    assert!(!stored.contains("setup_share"), "{stored}");
}

#[tokio::test]
async fn schedule_save_drops_the_key_when_scenario_has_no_setup() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let app = make_app(db.clone());
    let (sid, _) = seed_scenario(&app, YAML_NO_SETUP).await;
    let p = json!({ "vus": 1, "duration_seconds": 1, "setup_share": "once" });
    let (st, v) = send(
        &app,
        Method::POST,
        "/api/schedules",
        Some(json!({
            "name": "sch", "scenario_id": sid, "profile": p, "env": {},
            "trigger": { "kind": "cron", "cron_expr": "0 2 * * *" },
            "enabled": true,
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "{v:?}");
    let id = v["id"].as_str().unwrap().to_string();
    assert!(
        !v["profile"]
            .as_object()
            .unwrap()
            .contains_key("setup_share"),
        "{v:?}"
    );
    let stored: String = sqlx::query_scalar("SELECT profile_json FROM schedules WHERE id = ?")
        .bind(&id)
        .fetch_one(&db)
        .await
        .unwrap();
    assert!(!stored.contains("setup_share"), "{stored}");
}

#[tokio::test]
async fn disabled_schedule_can_always_be_saved() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let app = make_app(db.clone());
    let (sid, ver) = seed_scenario(&app, &yaml_with_setup("http://x/login/{{user}}")).await;
    let ds = upload_dataset(&app, FIVE_ROWS).await;
    let body = |enabled: bool| {
        json!({
            "name": "sch", "scenario_id": sid,
            "profile": ten_worker_profile(vec![binding(&ds, "user", "unique")], Some("per_row")),
            "env": {}, "trigger": { "kind": "cron", "cron_expr": "0 2 * * *" },
            "enabled": enabled,
        })
    };
    let (st, v) = send(&app, Method::POST, "/api/schedules", Some(body(true))).await;
    assert_eq!(st, StatusCode::CREATED, "{v:?}");
    let id = v["id"].as_str().unwrap().to_string();
    let put = |enabled: bool| {
        let app = app.clone();
        let uri = format!("/api/schedules/{id}");
        let b = body(enabled);
        async move { send(&app, Method::PUT, &uri, Some(b)).await }
    };

    // 시나리오에서 변수를 뺀다 → 켠 채로는 400, 꺼서는 200.
    let ver = update_scenario(&app, &sid, ver, &yaml_with_setup("http://x/login")).await;
    let (st, v) = put(true).await;
    assert_eq!(st, StatusCode::BAD_REQUEST, "{v:?}");
    let (st, v) = put(false).await;
    assert_eq!(st, StatusCode::OK, "{v:?}");

    // 준비 구간을 통째로 지운다 → 켜면 unique 5행 < 10대로 400, 꺼서는 200.
    update_scenario(&app, &sid, ver, YAML_NO_SETUP).await;
    let (st, v) = put(true).await;
    assert_eq!(st, StatusCode::BAD_REQUEST, "{v:?}");
    let (st, v) = put(false).await;
    assert_eq!(st, StatusCode::OK, "{v:?}");
}
