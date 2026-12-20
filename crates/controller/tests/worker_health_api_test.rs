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
    seed_run_ended(db, 102_000).await
}

async fn seed_run_ended(db: &store::Db, ended_at_ms: i64) -> String {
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
        Some(ended_at_ms),
    )
    .await
    .unwrap();
    let rows: Vec<MetricRow> = [(100_i64, 5_i64), (101, 2)]
        .iter()
        .map(|&(ts, count)| MetricRow {
            failure_fields: None,
            failure_kinds: None,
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

fn second_cpu(ts: i64, proc_cpu: i64, sys: i64) -> HealthSecondValues {
    HealthSecondValues {
        proc_cpu_permille: Some(proc_cpu),
        ..second(ts, sys)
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
    assert!(
        !wh.as_object()
            .unwrap()
            .contains_key("overloaded_seconds_in_window"),
        "유지 구간이 없는 run은 창 안 과부하 초 수를 내지 않는다"
    );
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

/// 유지 구간 run: 시작 `base`(초), 워커 시작 기록 있음, 40초 길이, 메트릭 40초(`base`..`base+39`).
/// 설정 상승 10초·유지 30초·버림 5초 → 구간 `[base+15, base+40)`(lo = 시작 + 상승 + 버림,
/// hi = min(시작 + 상승 + 유지, 끝 시각 초)).
async fn seed_steady_run(db: &store::Db, base: i64) -> String {
    let yaml = "version: 1\nname: steady\nsteps:\n  - id: stepA\n    name: ping\n    type: http\n    request:\n      method: GET\n      url: http://x/ping\n";
    sqlx::query(
        "INSERT INTO scenarios(id, name, yaml, created_at, updated_at, version) \
         VALUES('S-steady','steady',?,1,1,1)",
    )
    .bind(yaml)
    .execute(db)
    .await
    .unwrap();
    let mut profile: Profile = serde_json::from_value(serde_json::json!({
        "vus": 2,
        "ramp_up_seconds": 10,
        "duration_seconds": 40,
        "steady": {"ramp_seconds": 10, "hold_seconds": 30, "discard_seconds": 5}
    }))
    .unwrap();
    handicap_controller::steady::normalize_steady(&mut profile).unwrap();
    let row = store::runs::insert(db, "S-steady", yaml, &profile, &serde_json::json!({}), None)
        .await
        .unwrap();
    store::runs::set_status(
        db,
        &row.id,
        RunStatus::Completed,
        Some(base * 1000),
        Some((base + 40) * 1000),
    )
    .await
    .unwrap();
    handicap_controller::store::open_loop::insert_worker_start(db, &row.id, "w1", base * 1000)
        .await
        .unwrap();
    let rows: Vec<MetricRow> = (0..40)
        .map(|o| MetricRow {
            failure_fields: None,
            failure_kinds: None,
            failed_hdr_histogram: None,
            run_id: row.id.clone(),
            ts_second: base + o,
            step_id: "stepA".to_string(),
            worker_id: "w1".to_string(),
            count: 10,
            error_count: 0,
            hdr_histogram: hdr_bytes(&[20_000; 10]),
            status_counts: r#"{"200":10}"#.to_string(),
        })
        .collect();
    insert_batch(db, &rows).await.unwrap();
    row.id
}

#[tokio::test]
async fn report_steady_basis_counts_overload_inside_the_steady_window() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let base = 1_700_000_000_i64;
    let run_id = seed_steady_run(&db, base).await;
    insert_run_worker(&db, &run_id, "w1", true).await.unwrap();
    // 과부하 초: base+3(구간 앞)·base+20(구간 안)·base+40(구간 `[base+15, base+40)`의 끝 — 반열린이라 밖,
    // 끝 시각 초와 같아 읽힘). 그러므로 run 전체 3초, 구간 안 1초.
    // 정상 초 base+10은 측정 초 수만 올린다(측정 4초).
    insert_health_seconds(
        &db,
        &run_id,
        "w1",
        &[
            second(base + 3, 950),
            second(base + 10, 100),
            second(base + 20, 950),
            second(base + 40, 950),
        ],
    )
    .await
    .unwrap();

    let steady = report_json(&db, &run_id).await;
    assert_eq!(steady["basis"]["selected"], "steady");
    let wh = &steady["worker_health"];
    assert_eq!(wh["overloaded_seconds"], 3);
    assert_eq!(wh["measured_seconds"], 4);
    assert_eq!(wh["overloaded_seconds_in_window"], 1);

    let bytes = get_bytes(
        make_app(db.clone()),
        format!("/api/runs/{run_id}/report?basis=whole"),
    )
    .await;
    let whole: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(whole["basis"]["selected"], "whole");
    let wh = whole["worker_health"].as_object().unwrap();
    assert_eq!(wh["overloaded_seconds"], 3);
    assert!(!wh.contains_key("overloaded_seconds_in_window"));
}

async fn status_of(db: store::Db, uri: String) -> StatusCode {
    make_app(db)
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(uri)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap()
        .status()
}

async fn seconds_json(db: &store::Db, run_id: &str, worker: &str) -> serde_json::Value {
    let bytes = get_bytes(
        make_app(db.clone()),
        format!("/api/runs/{run_id}/worker-health/seconds?worker_id={worker}"),
    )
    .await;
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn seconds_returns_judged_rows() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let run_id = seed_run(&db).await;
    seed_measured(&db, &run_id).await;
    let v = seconds_json(&db, &run_id, "w1").await;
    assert_eq!(v["origin_ts"], 100);
    assert_eq!(v["workers"][0]["worker_id"], "w1");
    assert_eq!(v["workers"][0]["t"], serde_json::json!([0, 1, 2]));
    assert_eq!(
        v["workers"][0]["cause"],
        serde_json::json!([null, "other_programs", null])
    );
}

#[tokio::test]
async fn seconds_unknown_run_is_404() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let status = status_of(
        db,
        "/api/runs/nope/worker-health/seconds?worker_id=w1".into(),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn seconds_without_worker_id_is_400() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let run_id = seed_run(&db).await;
    seed_measured(&db, &run_id).await;
    let status = status_of(db, format!("/api/runs/{run_id}/worker-health/seconds")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn seconds_non_member_worker_is_404() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let run_id = seed_run(&db).await;
    seed_measured(&db, &run_id).await;
    let status = status_of(
        db,
        format!("/api/runs/{run_id}/worker-health/seconds?worker_id=ghost"),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn seconds_lists_only_requested_worker() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let run_id = seed_run(&db).await;
    seed_measured(&db, &run_id).await;
    insert_run_worker(&db, &run_id, "w2", true).await.unwrap();
    set_worker_host(&db, &run_id, "w2", "host-b", 4, 8_000_000_000)
        .await
        .unwrap();
    insert_health_seconds(&db, &run_id, "w2", &[second(100, 100), second(101, 100)])
        .await
        .unwrap();
    let v = seconds_json(&db, &run_id, "w2").await;
    assert_eq!(v["workers"].as_array().unwrap().len(), 1);
    assert_eq!(v["workers"][0]["worker_id"], "w2");
    assert_eq!(v["workers"][0]["t"], serde_json::json!([0, 1]));
}

/// 101초: w1 부하기 CPU 100 · PC 전체 950, w2 부하기 CPU 400.
async fn seed_pair(db: &store::Db, ended_at_ms: i64, w2_host: &str, w2_ts: i64) -> String {
    let run_id = seed_run_ended(db, ended_at_ms).await;
    for (id, host) in [("w1", "host-a"), ("w2", w2_host)] {
        insert_run_worker(db, &run_id, id, true).await.unwrap();
        set_worker_host(db, &run_id, id, host, 4, 8_000_000_000)
            .await
            .unwrap();
    }
    insert_health_seconds(
        db,
        &run_id,
        "w1",
        &[second(100, 100), second_cpu(101, 100, 950)],
    )
    .await
    .unwrap();
    insert_health_seconds(db, &run_id, "w2", &[second_cpu(w2_ts, 400, 100)])
        .await
        .unwrap();
    run_id
}

#[tokio::test]
async fn seconds_same_host_sibling_changes_cause() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let run_id = seed_pair(&db, 102_000, "host-a", 101).await;
    let v = seconds_json(&db, &run_id, "w1").await;
    assert_eq!(v["workers"][0]["cause"], serde_json::json!([null, "load"]));

    let db = store::connect("sqlite::memory:").await.unwrap();
    let run_id = seed_pair(&db, 102_000, "host-b", 101).await;
    let v = seconds_json(&db, &run_id, "w1").await;
    assert_eq!(
        v["workers"][0]["cause"],
        serde_json::json!([null, "other_programs"])
    );
}

#[tokio::test]
async fn seconds_cut_at_run_end_and_same_second_sibling_counts() {
    // run의 끝 초 103. w1은 103초 부하기 CPU 100 · PC 전체 950 줄과 104초 줄이 있다.
    async fn run_with(db: &store::Db, w2_ts: i64) -> serde_json::Value {
        let run_id = seed_run_ended(db, 103_000).await;
        for id in ["w1", "w2"] {
            insert_run_worker(db, &run_id, id, true).await.unwrap();
            set_worker_host(db, &run_id, id, "host-a", 4, 8_000_000_000)
                .await
                .unwrap();
        }
        insert_health_seconds(
            db,
            &run_id,
            "w1",
            &[
                second(100, 100),
                second_cpu(103, 100, 950),
                second_cpu(104, 100, 100),
            ],
        )
        .await
        .unwrap();
        insert_health_seconds(db, &run_id, "w2", &[second_cpu(w2_ts, 400, 100)])
            .await
            .unwrap();
        seconds_json(db, &run_id, "w1").await
    }
    let db = store::connect("sqlite::memory:").await.unwrap();
    let v = run_with(&db, 104).await;
    assert_eq!(v["workers"][0]["t"], serde_json::json!([0, 3]));
    assert_eq!(
        v["workers"][0]["cause"],
        serde_json::json!([null, "other_programs"])
    );
    let db = store::connect("sqlite::memory:").await.unwrap();
    let v = run_with(&db, 103).await;
    assert_eq!(v["workers"][0]["cause"], serde_json::json!([null, "load"]));
}

fn assert_empty_columns(v: &serde_json::Value, worker: &str) {
    let w = &v["workers"][0];
    assert_eq!(w["worker_id"], worker);
    for key in [
        "t",
        "delay_max_us",
        "proc_cpu_permille",
        "sys_cpu_permille",
        "swap_used_bytes",
        "cause",
    ] {
        assert_eq!(w[key], serde_json::json!([]), "{key}");
    }
}

#[tokio::test]
async fn seconds_old_version_worker_target_has_empty_columns() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let run_id = seed_run(&db).await;
    insert_run_worker(&db, &run_id, "w1", false).await.unwrap();
    insert_run_worker(&db, &run_id, "w2", true).await.unwrap();
    insert_health_seconds(&db, &run_id, "w2", &[second(100, 100)])
        .await
        .unwrap();
    let v = seconds_json(&db, &run_id, "w1").await;
    assert_eq!(v["origin_ts"], 100);
    assert_empty_columns(&v, "w1");
}

#[tokio::test]
async fn seconds_run_without_metric_window_has_null_origin_and_empty_columns() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let run_id = seed_run(&db).await;
    sqlx::query("DELETE FROM run_metrics WHERE run_id = ?")
        .bind(&run_id)
        .execute(&db)
        .await
        .unwrap();
    seed_measured(&db, &run_id).await;
    let v = seconds_json(&db, &run_id, "w1").await;
    assert!(v["origin_ts"].is_null(), "{v}");
    assert_empty_columns(&v, "w1");
}

#[tokio::test]
async fn seconds_worker_id_is_percent_decoded() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let run_id = seed_run(&db).await;
    insert_run_worker(&db, &run_id, "w 1/\u{3b1}", true)
        .await
        .unwrap();
    insert_health_seconds(&db, &run_id, "w 1/\u{3b1}", &[second(100, 100)])
        .await
        .unwrap();
    let v = seconds_json(&db, &run_id, "w%201%2F%CE%B1").await;
    assert_eq!(v["workers"][0]["worker_id"], "w 1/\u{3b1}");
}

async fn run_json(db: &store::Db, run_id: &str) -> serde_json::Value {
    let bytes = get_bytes(make_app(db.clone()), format!("/api/runs/{run_id}")).await;
    serde_json::from_slice(&bytes).unwrap()
}

/// 실행 중 run: 상태 running, 끝 시각 없음, 줄 둘(100초 정상 · 101초 sys 950).
async fn seed_running_with_health(db: &store::Db) -> String {
    let run_id = seed_run(db).await;
    store::runs::set_status(db, &run_id, RunStatus::Running, Some(100_000), None)
        .await
        .unwrap();
    insert_run_worker(db, &run_id, "w1", true).await.unwrap();
    set_worker_host(db, &run_id, "w1", "host-a", 4, 8_000_000_000)
        .await
        .unwrap();
    insert_health_seconds(db, &run_id, "w1", &[second(100, 100), second(101, 950)])
        .await
        .unwrap();
    run_id
}

#[tokio::test]
async fn get_running_run_has_worker_health_live() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let run_id = seed_running_with_health(&db).await;
    let v = run_json(&db, &run_id).await;
    let live = &v["worker_health_live"];
    assert_eq!(live["worker_count"], 1);
    assert_eq!(live["workers"][0]["state"], "overloaded");
    assert_eq!(live["workers"][0]["cause"], "other_programs");
    assert_eq!(live["workers"][0]["latest"]["sys_cpu_permille"], 950);
}

#[tokio::test]
async fn get_finished_run_has_no_live_key() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let run_id = seed_running_with_health(&db).await;
    store::runs::set_status(
        &db,
        &run_id,
        RunStatus::Completed,
        Some(100_000),
        Some(102_000),
    )
    .await
    .unwrap();
    let v = run_json(&db, &run_id).await;
    assert!(!v.as_object().unwrap().contains_key("worker_health_live"));
}

#[tokio::test]
async fn get_running_run_without_run_workers_has_no_live_key() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let run_id = seed_run(&db).await;
    store::runs::set_status(&db, &run_id, RunStatus::Running, Some(100_000), None)
        .await
        .unwrap();
    let v = run_json(&db, &run_id).await;
    assert!(!v.as_object().unwrap().contains_key("worker_health_live"));
}

#[tokio::test]
async fn live_counts_only_since_origin() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let run_id = seed_run(&db).await;
    store::runs::set_status(&db, &run_id, RunStatus::Running, Some(100_000), None)
        .await
        .unwrap();
    insert_run_worker(&db, &run_id, "w1", true).await.unwrap();
    // 지표 창은 100초부터 — 95초 줄은 기준점 앞이라 세지 않는다.
    insert_health_seconds(&db, &run_id, "w1", &[second(95, 950), second(101, 950)])
        .await
        .unwrap();
    let v = run_json(&db, &run_id).await;
    assert_eq!(
        v["worker_health_live"]["workers"][0]["overloaded_seconds"],
        1
    );
}

#[tokio::test]
async fn live_without_metrics_reports_zero_seconds() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let run_id = seed_running_with_health(&db).await;
    sqlx::query("DELETE FROM run_metrics WHERE run_id = ?")
        .bind(&run_id)
        .execute(&db)
        .await
        .unwrap();
    let v = run_json(&db, &run_id).await;
    let w = &v["worker_health_live"]["workers"][0];
    assert_eq!(w["overloaded_seconds"], 0);
    assert!(w.as_object().unwrap()["swap_growth_bytes"].is_null());
    assert_eq!(w["state"], "overloaded");
}

#[tokio::test]
async fn live_swap_growth_counts_from_first_row_since_origin() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let run_id = seed_run(&db).await;
    store::runs::set_status(&db, &run_id, RunStatus::Running, Some(100_000), None)
        .await
        .unwrap();
    insert_run_worker(&db, &run_id, "w1", true).await.unwrap();
    let with_swap = |ts: i64, swap: i64| HealthSecondValues {
        swap_used_bytes: Some(swap),
        ..second(ts, 100)
    };
    // 지표 창은 100초부터: 기준점 앞의 95초 줄(10)은 기준이 아니고, 100초 줄(40)이 기준, 가장 새 101초 줄이 90.
    insert_health_seconds(
        &db,
        &run_id,
        "w1",
        &[with_swap(95, 10), with_swap(100, 40), with_swap(101, 90)],
    )
    .await
    .unwrap();
    let v = run_json(&db, &run_id).await;
    let w = &v["worker_health_live"]["workers"][0];
    assert_eq!(w["latest"]["swap_used_bytes"], 90);
    assert_eq!(w["swap_growth_bytes"], 50);
}

#[tokio::test]
async fn get_running_run_stays_200_when_health_read_fails() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let run_id = seed_running_with_health(&db).await;
    sqlx::query("DROP TABLE run_worker_health_seconds")
        .execute(&db)
        .await
        .unwrap();
    let v = run_json(&db, &run_id).await;
    assert_eq!(v["id"], run_id);
    assert!(!v.as_object().unwrap().contains_key("worker_health_live"));
}
