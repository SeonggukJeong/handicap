//! 부하기 상태 표 두 개의 줄은 리포트를 바꾸지 않는다(worker-overload A1, R14).
//! A2가 이 표들을 읽기 시작하면 이 단언을 A2가 의도해서 바꾼다.

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use handicap_controller::dispatcher::subprocess::SubprocessDispatcher;
use handicap_controller::grpc::coordinator::CoordinatorState;
use handicap_controller::store::metrics::{MetricRow, insert_batch};
use handicap_controller::store::runs::{Profile, RunStatus};
use handicap_controller::store::worker_health::{
    HealthSecondRow, insert_health_seconds, insert_run_worker, set_worker_host,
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

async fn report_bytes(app: axum::Router, run_id: &str) -> Vec<u8> {
    let resp = app
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(format!("/api/runs/{run_id}/report"))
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

#[tokio::test]
async fn health_rows_do_not_change_the_report() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let run_id = seed_run(&db).await;
    let before = report_bytes(make_app(db.clone()), &run_id).await;

    insert_run_worker(&db, &run_id, "w1", true).await.unwrap();
    set_worker_host(&db, &run_id, "w1", "host-a", 4, 8_000_000_000)
        .await
        .unwrap();
    let rows: Vec<HealthSecondRow> = (100..103)
        .map(|ts| HealthSecondRow {
            worker_id: "w1".into(),
            ts_second: ts,
            // 큰 멈춤(처리 지연)·CPU·메모리에 해당할 큰 값
            delay_max_us: 5_000_000,
            proc_cpu_permille: Some(1000),
            sys_cpu_permille: Some(990),
            proc_mem_bytes: Some(i64::MAX),
            used_mem_bytes: Some(i64::MAX),
            swap_used_bytes: Some(i64::MAX),
        })
        .collect();
    insert_health_seconds(&db, &run_id, "w1", &rows)
        .await
        .unwrap();

    let after = report_bytes(make_app(db), &run_id).await;
    assert_eq!(before, after);
}
