//! 리포트 JSON의 `worker_health` (worker-overload A2, R7·R14).

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use handicap_controller::dispatcher::subprocess::SubprocessDispatcher;
use handicap_controller::grpc::coordinator::CoordinatorState;
use handicap_controller::store::metrics::{MetricRow, insert_batch};
use handicap_controller::store::runs::{Profile, RunStatus};
use handicap_controller::store::worker_health::{
    HealthSecondValues, insert_health_seconds, insert_run_worker, set_worker_host,
};
use handicap_controller::{app, store};
use hdrhistogram::Histogram;
use hdrhistogram::serialization::{Serializer, V2Serializer};
use tower::ServiceExt;

fn make_app(db: store::Db) -> axum::Router {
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

fn hdr_bytes(samples_us: &[u64]) -> Vec<u8> {
    let mut h = Histogram::<u64>::new_with_bounds(1, 60_000_000, 3).unwrap();
    for &v in samples_us {
        h.record(v).unwrap();
    }
    let mut buf = Vec::new();
    V2Serializer::new().serialize(&h, &mut buf).unwrap();
    buf
}

async fn seed_run(db: &store::Db) -> String {
    let yaml = "version: 1\nname: t\nsteps:\n  - id: stepA\n    name: ping\n    type: http\n    request:\n      method: GET\n      url: http://x/ping\n";
    sqlx::query(
        "INSERT INTO scenarios(id, name, yaml, created_at, updated_at, version) \
         VALUES('S-h','t',?,1,1,1)",
    )
    .bind(yaml)
    .execute(db)
    .await
    .unwrap();
    let profile: Profile =
        serde_json::from_value(serde_json::json!({"vus": 1, "duration_seconds": 2})).unwrap();
    let row = store::runs::insert(db, "S-h", yaml, &profile, &serde_json::json!({}), None)
        .await
        .unwrap();
    store::runs::set_status(
        db,
        &row.id,
        RunStatus::Completed,
        Some(100_000),
        Some(102_000),
    )
    .await
    .unwrap();
    let rows: Vec<MetricRow> = [(100_i64, 5_i64), (101, 2)]
        .iter()
        .map(|&(ts, count)| MetricRow {
            failed_hdr_histogram: None,
            run_id: row.id.clone(),
            ts_second: ts,
            step_id: "stepA".to_string(),
            worker_id: "w1".to_string(),
            count,
            error_count: 0,
            hdr_histogram: hdr_bytes(&[10_000, 20_000]),
            status_counts: format!(r#"{{"200":{count}}}"#),
        })
        .collect();
    insert_batch(db, &rows).await.unwrap();
    row.id
}

async fn get_bytes(app: axum::Router, uri: String) -> Vec<u8> {
    let resp = app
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
    axum::body::to_bytes(resp.into_body(), 4 * 1024 * 1024)
        .await
        .unwrap()
        .to_vec()
}

async fn report_json(db: &store::Db, run_id: &str) -> serde_json::Value {
    let bytes = get_bytes(make_app(db.clone()), format!("/api/runs/{run_id}/report")).await;
    serde_json::from_slice(&bytes).unwrap()
}

fn second(ts: i64, sys: i64) -> HealthSecondValues {
    HealthSecondValues {
        ts_second: ts,
        delay_max_us: 100,
        proc_cpu_permille: Some(10),
        sys_cpu_permille: Some(sys),
        proc_mem_bytes: None,
        used_mem_bytes: None,
        swap_used_bytes: None,
    }
}

async fn seed_measured(db: &store::Db, run_id: &str) {
    insert_run_worker(db, run_id, "w1", true).await.unwrap();
    set_worker_host(db, run_id, "w1", "host-a", 4, 8_000_000_000)
        .await
        .unwrap();
    insert_health_seconds(
        db,
        run_id,
        "w1",
        &[second(100, 100), second(101, 950), second(102, 100)],
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn report_has_worker_health_for_measured_run() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let run_id = seed_run(&db).await;
    seed_measured(&db, &run_id).await;
    let v = report_json(&db, &run_id).await;
    let wh = &v["worker_health"];
    assert_eq!(wh["state"], "measured");
    assert_eq!(wh["origin_ts"], 100);
    assert_eq!(wh["overloaded_seconds"], 1);
    assert_eq!(wh["measured_seconds"], 3);
    let iv = wh["workers"][0]["intervals"].as_array().unwrap();
    assert_eq!(iv.len(), 1);
    assert_eq!(iv[0]["start_s"], 1);
}

#[tokio::test]
async fn report_omits_key_for_run_without_run_workers() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let run_id = seed_run(&db).await;
    let v = report_json(&db, &run_id).await;
    assert!(!v.as_object().unwrap().contains_key("worker_health"));
}

#[tokio::test]
async fn report_old_worker_only_is_state_none() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let run_id = seed_run(&db).await;
    insert_run_worker(&db, &run_id, "w1", false).await.unwrap();
    let v = report_json(&db, &run_id).await;
    let wh = &v["worker_health"];
    assert_eq!(wh["state"], "none");
    assert_eq!(wh["workers"][0]["state"], "old");
}

#[tokio::test]
async fn report_ignores_rows_after_run_end() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let run_id = seed_run(&db).await;
    seed_measured(&db, &run_id).await;
    // 끝 시각(102,000ms) 뒤인 103초 줄
    insert_health_seconds(&db, &run_id, "w1", &[second(103, 950)])
        .await
        .unwrap();
    let v = report_json(&db, &run_id).await;
    assert_eq!(v["worker_health"]["overloaded_seconds"], 1);
    assert_eq!(v["worker_health"]["measured_seconds"], 3);
}

#[tokio::test]
async fn csv_export_does_not_change() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let run_id = seed_run(&db).await;
    let uri = format!("/api/runs/{run_id}/report.csv");
    let before = get_bytes(make_app(db.clone()), uri.clone()).await;
    seed_measured(&db, &run_id).await;
    let after = get_bytes(make_app(db), uri).await;
    assert_eq!(before, after);
}
