//! 리포트의 새 연결 수(connection-mode A2): 최상위 `connections`와 계단별 `connections_opened`.
mod common;

use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use common::*;
use handicap_controller::app;
use handicap_controller::dispatcher::subprocess::SubprocessDispatcher;
use handicap_controller::grpc::coordinator::CoordinatorState;
use handicap_controller::report::ReportJson;
use handicap_controller::store::connections::insert_connection_seconds;
use handicap_controller::store::metrics::{MetricRow, insert_batch};
use handicap_controller::store::open_loop::{insert_open_loop_seconds, insert_worker_start};
use handicap_controller::store::runs::{self, Profile, RunStatus};
use handicap_controller::store::worker_health::insert_run_member;
use handicap_controller::store::{self, Db};
use handicap_proto::v1 as pb;
use hdrhistogram::Histogram;
use hdrhistogram::serialization::{Serializer, V2Serializer};
use serde_json::{Value, json};
use tower::ServiceExt;

/// 풀 부하기 둘(a·b)이 run 하나를 받고 `running`이 된 상태.
async fn pool_run(b_caps: Caps) -> (Env, HandWorker, HandWorker, String) {
    let env = boot(Mode::Pool).await;
    let mut a = HandWorker::connect(&env, "a", "", "h", Caps::CURRENT, true).await;
    let mut b = HandWorker::connect(&env, "b", "", "h", b_caps, true).await;
    wait_pool(&env, 2).await;
    a.wait_idle_chain().await;
    b.wait_idle_chain().await;
    let sid = create_scenario(&env).await;
    let run_id = create_run(&env, &sid, 2).await;
    let _ = a.next_assignment().await;
    let _ = b.next_assignment().await;
    wait_status(&env, &run_id, "running").await;
    (env, a, b, run_id)
}

async fn report_of_env(env: &Env, run_id: &str) -> Value {
    get_json(env, &format!("/api/runs/{run_id}/report")).await
}

async fn complete(env: &Env, a: &HandWorker, b: &HandWorker, run_id: &str) {
    a.status(run_id, pb::run_status::Phase::Completed).await;
    b.status(run_id, pb::run_status::Phase::Completed).await;
    wait_status(env, run_id, "completed").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn opened_is_the_sum_of_every_worker() {
    let (env, a, b, run_id) = pool_run(Caps::CURRENT).await;
    let t = now_s() - 5;
    a.connections(&run_id, &[(t, 3), (t + 1, 2)]).await;
    b.connections(&run_id, &[(t, 4)]).await;
    a.batch(&run_id, t, 1).await;
    b.batch(&run_id, t, 1).await;
    complete(&env, &a, &b, &run_id).await;

    let report = report_of_env(&env, &run_id).await;
    assert_eq!(report["connections"], json!({"mode": "reuse", "opened": 9}));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn opened_is_null_when_one_worker_cannot_count() {
    let caps = Caps {
        counts_connections: false,
        ..Caps::CURRENT
    };
    let (env, a, b, run_id) = pool_run(caps).await;
    let t = now_s() - 5;
    a.connections(&run_id, &[(t, 3)]).await;
    a.batch(&run_id, t, 1).await;
    b.batch(&run_id, t, 1).await;
    complete(&env, &a, &b, &run_id).await;

    let report = report_of_env(&env, &run_id).await;
    let connections = report["connections"].as_object().expect("connections");
    assert!(connections.contains_key("opened"), "{connections:?}");
    assert_eq!(connections["opened"], Value::Null);
    assert_eq!(connections["mode"], json!("reuse"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn late_seconds_after_abort_are_in_the_total() {
    let (env, a, b, run_id) = pool_run(Caps::CURRENT).await;
    let t = now_s() - 5;
    a.batch(&run_id, t, 1).await;
    let resp = env
        .http
        .post(format!("{}/api/runs/{run_id}/abort", env.rest_base))
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_success(), "{}", resp.status());
    wait_status(&env, &run_id, "aborted").await;
    a.status(&run_id, pb::run_status::Phase::Aborted).await;
    b.connections(&run_id, &[(t, 5)]).await;
    b.status(&run_id, pb::run_status::Phase::Aborted).await;

    poll(Duration::from_secs(5), || async {
        (report_of_env(&env, &run_id).await["connections"]["opened"] == json!(5)).then_some(())
    })
    .await;
}

fn make_app(db: Db) -> axum::Router {
    let coord = CoordinatorState::new(db.clone());
    app::router(app::AppState {
        db: db.clone(),
        coord,
        dispatcher: Arc::new(SubprocessDispatcher::new(
            "/nonexistent".to_string(),
            "127.0.0.1:0".parse().unwrap(),
            db,
        )),
        ui_dir: None,
        settings: handicap_controller::settings::SettingsState::build(
            &std::collections::HashMap::new(),
            &[],
        ),
        scheduler_tz: chrono_tz::UTC,
        monitor: handicap_controller::monitor::MonitorSupervisor::default(),
    })
}

async fn report_of_db(db: &Db, uri: String) -> Value {
    let resp = make_app(db.clone())
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(uri)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = axum::body::to_bytes(resp.into_body(), 4 * 1024 * 1024)
        .await
        .unwrap();
    let json: Value = serde_json::from_slice(&body).unwrap();
    let _typed: ReportJson = serde_json::from_value(json.clone()).unwrap();
    json
}

fn hdr_bytes(us: u64) -> Vec<u8> {
    let mut h = Histogram::<u64>::new_with_bounds(1, 60_000_000, 3).unwrap();
    h.record(us).unwrap();
    let mut buf = Vec::new();
    V2Serializer::new().serialize(&h, &mut buf).unwrap();
    buf
}

fn metric_row(run_id: &str, ts: i64, count: i64) -> MetricRow {
    MetricRow {
        failure_fields: None,
        failure_kinds: None,
        failed_hdr_histogram: None,
        run_id: run_id.to_string(),
        ts_second: ts,
        step_id: "s".to_string(),
        worker_id: "w0".to_string(),
        count,
        error_count: 0,
        hdr_histogram: hdr_bytes(2_000),
        status_counts: format!(r#"{{"200":{count}}}"#),
    }
}

/// 끝난 run 줄 하나(시나리오는 스텝 없음).
async fn completed_run(db: &Db, profile: &Profile, started_ms: i64, ended_ms: i64) -> String {
    let yaml = "version: 1\nname: conn\nsteps: []\n";
    sqlx::query(
        "INSERT INTO scenarios(id, name, yaml, created_at, updated_at, version) \
         VALUES('S-conn','conn',?,1,1,1)",
    )
    .bind(yaml)
    .execute(db)
    .await
    .unwrap();
    let row = runs::insert(db, "S-conn", yaml, profile, &json!({}), None)
        .await
        .unwrap();
    runs::set_status(
        db,
        &row.id,
        RunStatus::Completed,
        Some(started_ms),
        Some(ended_ms),
    )
    .await
    .unwrap();
    row.id
}

const T0_MS: i64 = 1_700_000_000_000;

/// 유지 구간 run(40초)과 유지 구간 안팎의 초에 있는 새 연결 수 1·10·100.
async fn steady_run(db: &Db, mode: Option<&str>) -> String {
    let mut p = json!({
        "vus": 2, "ramp_up_seconds": 10, "duration_seconds": 40,
        "steady": {"ramp_seconds": 10, "hold_seconds": 30, "discard_seconds": 5},
    });
    if let Some(m) = mode {
        p["connection_mode"] = json!(m);
    }
    let mut profile: Profile = serde_json::from_value(p).unwrap();
    handicap_controller::steady::normalize_steady(&mut profile).unwrap();
    let run_id = completed_run(db, &profile, T0_MS, T0_MS + 40_000).await;
    insert_worker_start(db, &run_id, "w0", T0_MS).await.unwrap();
    let base = T0_MS / 1000;
    let rows: Vec<MetricRow> = (0..40).map(|o| metric_row(&run_id, base + o, 5)).collect();
    insert_batch(db, &rows).await.unwrap();
    insert_run_member(db, &run_id, "w0", true, true, None)
        .await
        .unwrap();
    insert_connection_seconds(
        db,
        &run_id,
        "w0",
        &[(base + 2, 1), (base + 20, 10), (base + 40, 100)],
    )
    .await
    .unwrap();
    run_id
}

#[tokio::test]
async fn both_bases_carry_the_whole_run_value() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let id = steady_run(&db, Some("per_iteration")).await;
    let whole = report_of_db(&db, format!("/api/runs/{id}/report?basis=whole")).await;
    let steady = report_of_db(&db, format!("/api/runs/{id}/report?basis=steady")).await;
    assert_eq!(steady["basis"]["selected"], "steady");
    let window = &steady["basis"]["window"];
    let base = T0_MS / 1000;
    let lo = window["start_ms"].as_i64().unwrap() / 1000;
    let hi = window["end_ms"].as_i64().unwrap() / 1000;
    assert!(
        base + 2 < lo && lo <= base + 20 && base + 20 < hi && hi <= base + 40,
        "window {lo}..{hi}"
    );
    let want = json!({"mode": "per_iteration", "opened": 111});
    assert_eq!(whole["connections"], want);
    assert_eq!(steady["connections"], want);
}

#[tokio::test]
async fn run_without_a_stored_mode_has_no_key() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let id = steady_run(&db, None).await;
    for basis in ["whole", "steady"] {
        let report = report_of_db(&db, format!("/api/runs/{id}/report?basis={basis}")).await;
        assert!(!report.as_object().unwrap().contains_key("connections"));
    }
}

/// 계단 둘(측정 초 [1006, 1021)·[1027, 1042))과 새 연결 수. `blind`면 못 세는 구성원 `w9`가 있다.
async fn stair_report(mode: Option<&str>, blind: bool) -> Value {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let mut p = json!({
        "duration_seconds": 0,
        "max_in_flight": 50,
        "stair": {"targets": [100, 200], "hold_seconds": 20, "ramp_seconds": 1, "discard_seconds": 5}
    });
    if let Some(m) = mode {
        p["connection_mode"] = json!(m);
    }
    let mut profile: Profile = serde_json::from_value(p).unwrap();
    handicap_controller::stair::normalize_stair(&mut profile).unwrap();
    let run_id = completed_run(&db, &profile, 1, 2).await;
    insert_worker_start(&db, &run_id, "w0", 1_000_000)
        .await
        .unwrap();
    let ol: Vec<(i64, i64, i64, i64)> = (0..42)
        .map(|o| {
            let t = if o < 21 { 100 } else { 200 };
            (1000 + o, t, t, 0)
        })
        .collect();
    insert_open_loop_seconds(&db, &run_id, "w0", &ol)
        .await
        .unwrap();
    let rows: Vec<MetricRow> = ol
        .iter()
        .map(|&(ts, _, c, _)| metric_row(&run_id, ts, c))
        .collect();
    insert_batch(&db, &rows).await.unwrap();
    insert_run_member(&db, &run_id, "w0", true, true, None)
        .await
        .unwrap();
    if blind {
        insert_run_member(&db, &run_id, "w9", true, false, None)
            .await
            .unwrap();
    }
    insert_connection_seconds(
        &db,
        &run_id,
        "w0",
        &[
            (1006, 1),
            (1020, 10),
            (1021, 100),
            (1027, 2),
            (1041, 20),
            (1042, 200),
        ],
    )
    .await
    .unwrap();
    report_of_db(&db, format!("/api/runs/{run_id}/report")).await
}

#[tokio::test]
async fn stair_run_carries_step_counts_through_the_endpoint() {
    let has_key = |step: &Value| step.as_object().unwrap().contains_key("connections_opened");

    let report = stair_report(Some("reuse"), false).await;
    assert_eq!(report["connections"]["opened"], json!(333));
    let steps = &report["stair"]["steps"];
    assert_eq!(steps[0]["connections_opened"], json!(11));
    assert_eq!(steps[1]["connections_opened"], json!(22));

    let report = stair_report(Some("reuse"), true).await;
    assert_eq!(
        report["connections"],
        json!({"mode": "reuse", "opened": null})
    );
    let steps = report["stair"]["steps"].as_array().unwrap();
    assert_eq!(steps.len(), 2);
    assert!(!steps.iter().any(has_key), "{steps:?}");

    let report = stair_report(None, false).await;
    assert!(!report.as_object().unwrap().contains_key("connections"));
    let steps = report["stair"]["steps"].as_array().unwrap();
    assert_eq!(steps.len(), 2);
    assert!(!steps.iter().any(has_key), "{steps:?}");
}
