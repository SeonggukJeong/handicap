use std::sync::Arc;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use handicap_controller::dispatcher::NoopDispatcher;
use handicap_controller::grpc::coordinator::CoordinatorState;
use handicap_controller::store::metrics::{MetricRow, insert_batch};
use handicap_controller::store::runs::{Profile, RunStatus};
use handicap_controller::{app, store};
use hdrhistogram::Histogram;
use hdrhistogram::serialization::{Serializer, V2Serializer};
use tower::ServiceExt;

fn make_app(db: handicap_controller::store::Db) -> axum::Router {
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

fn make_hdr_bytes(samples_us: &[u64]) -> Vec<u8> {
    let mut h = Histogram::<u64>::new_with_bounds(1, 60_000_000, 3).unwrap();
    for &v in samples_us {
        h.record(v).unwrap();
    }
    let mut buf = Vec::new();
    V2Serializer::new().serialize(&h, &mut buf).unwrap();
    buf
}

async fn seed_run_with_metrics(db: &handicap_controller::store::Db) -> (String, String) {
    seed_run_with_stair(db, None).await
}

async fn seed_run_with_stair(
    db: &handicap_controller::store::Db,
    stair: Option<handicap_controller::stair::StairConfig>,
) -> (String, String) {
    let yaml = concat!(
        "version: 1\n",
        "name: export-test\n",
        "steps:\n",
        "  - id: stepA\n",
        "    name: ping\n",
        "    type: http\n",
        "    request:\n",
        "      method: GET\n",
        "      url: http://x/ping\n",
    );

    sqlx::query(
        "INSERT INTO scenarios(id, name, yaml, created_at, updated_at, version) \
         VALUES(?,?,?,?,?,?)",
    )
    .bind("S-export-test")
    .bind("export-test")
    .bind(yaml)
    .bind(1_i64)
    .bind(1_i64)
    .bind(1_i64)
    .execute(db)
    .await
    .unwrap();

    let env = serde_json::json!({});
    let profile = Profile {
        vus: 1,
        ramp_up_seconds: 0,
        duration_seconds: 2,
        loop_breakdown_cap: 256,
        http_timeout_seconds: 30,
        data_binding: None,
        data_bindings: vec![],
        criteria: None,
        think_time: None,
        think_seed: None,
        target_rps: None,
        max_in_flight: None,
        stages: None,
        measure_phases: false,
        vu_stages: None,
        ramp_down: None,
        graceful_ramp_down_seconds: None,
        connect_timeout_seconds: None,
        worker_count: None,
        apply_scenario_think_time: true,
        stair,
        steady: None,
        jennifer: None,
        latency_basis: None,
        setup_share: None,
        request_mix: None,
        connection_mode: None,
    };
    let row = store::runs::insert(db, "S-export-test", yaml, &profile, &env, None)
        .await
        .unwrap();
    store::runs::set_status(db, &row.id, RunStatus::Completed, Some(100), Some(102))
        .await
        .unwrap();

    let metric_rows = vec![
        MetricRow {
            failure_fields: None,
            failure_kinds: None,
            failed_hdr_histogram: None,
            run_id: row.id.clone(),
            ts_second: 100,
            step_id: "stepA".to_string(),
            worker_id: "".to_string(),
            count: 5,
            error_count: 0,
            hdr_histogram: make_hdr_bytes(&[10_000, 20_000, 30_000]),
            status_counts: r#"{"200":5}"#.to_string(),
        },
        MetricRow {
            failure_fields: None,
            failure_kinds: None,
            failed_hdr_histogram: None,
            run_id: row.id.clone(),
            ts_second: 101,
            step_id: "stepA".to_string(),
            worker_id: "".to_string(),
            count: 2,
            error_count: 1,
            hdr_histogram: make_hdr_bytes(&[15_000, 25_000]),
            status_counts: r#"{"200":1,"500":1}"#.to_string(),
        },
    ];
    insert_batch(db, &metric_rows).await.unwrap();

    (row.id, yaml.to_string())
}

#[tokio::test]
async fn single_run_csv_export_returns_csv() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let (run_id, _) = seed_run_with_metrics(&db).await;
    let app = make_app(db);

    let resp = app
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(format!("/api/runs/{run_id}/report.csv"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(resp.status(), StatusCode::OK);

    let content_type = resp
        .headers()
        .get("content-type")
        .expect("content-type header must be present")
        .to_str()
        .unwrap();
    assert!(
        content_type.starts_with("text/csv"),
        "expected text/csv, got: {content_type}"
    );

    let content_disposition = resp
        .headers()
        .get("content-disposition")
        .expect("content-disposition header must be present")
        .to_str()
        .unwrap();
    assert!(
        content_disposition.contains("attachment"),
        "expected attachment in content-disposition, got: {content_disposition}"
    );

    let body = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let text = String::from_utf8(body.to_vec()).unwrap();
    let first_line = text
        .lines()
        .next()
        .expect("CSV must have at least one line");
    assert_eq!(
        first_line,
        "step_id,count,error_count,min_ms,mean_ms,p50_ms,p90_ms,p95_ms,p99_ms,max_ms,stdev_ms,capped",
        "CSV header mismatch: {first_line}"
    );
}

#[tokio::test]
async fn export_of_nonterminal_run_is_rejected() {
    let db = store::connect("sqlite::memory:").await.unwrap();

    let yaml = concat!(
        "version: 1\n",
        "name: pending-test\n",
        "steps:\n",
        "  - id: stepB\n",
        "    name: nop\n",
        "    type: http\n",
        "    request:\n",
        "      method: GET\n",
        "      url: http://x/nop\n",
    );

    sqlx::query(
        "INSERT INTO scenarios(id, name, yaml, created_at, updated_at, version) \
         VALUES(?,?,?,?,?,?)",
    )
    .bind("S-pending-test")
    .bind("pending-test")
    .bind(yaml)
    .bind(1_i64)
    .bind(1_i64)
    .bind(1_i64)
    .execute(&db)
    .await
    .unwrap();

    let profile = Profile {
        vus: 1,
        ramp_up_seconds: 0,
        duration_seconds: 2,
        loop_breakdown_cap: 256,
        http_timeout_seconds: 30,
        data_binding: None,
        data_bindings: vec![],
        criteria: None,
        think_time: None,
        think_seed: None,
        target_rps: None,
        max_in_flight: None,
        stages: None,
        measure_phases: false,
        vu_stages: None,
        ramp_down: None,
        graceful_ramp_down_seconds: None,
        connect_timeout_seconds: None,
        worker_count: None,
        apply_scenario_think_time: true,
        stair: None,
        steady: None,
        jennifer: None,
        latency_basis: None,
        setup_share: None,
        request_mix: None,
        connection_mode: None,
    };
    let row = store::runs::insert(
        &db,
        "S-pending-test",
        yaml,
        &profile,
        &serde_json::json!({}),
        None,
    )
    .await
    .unwrap();
    // Do NOT call set_status — leave run in Pending (the default initial status).

    let app = make_app(db);

    let resp = app
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(format!("/api/runs/{}/report.csv", row.id))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(
        resp.status(),
        StatusCode::BAD_REQUEST,
        "non-terminal run export must return 400"
    );
}

/// Seed a scenario with two completed runs, each with metric rows.
/// Returns `(scenario_id, run_id_a, run_id_b)`.
async fn seed_two_runs(db: &handicap_controller::store::Db) -> (String, String, String) {
    let scenario_id = "S-compare-test";
    let yaml = concat!(
        "version: 1\n",
        "name: compare-test\n",
        "steps:\n",
        "  - id: stepC\n",
        "    name: check\n",
        "    type: http\n",
        "    request:\n",
        "      method: GET\n",
        "      url: http://x/check\n",
    );

    sqlx::query(
        "INSERT INTO scenarios(id, name, yaml, created_at, updated_at, version) \
         VALUES(?,?,?,?,?,?)",
    )
    .bind(scenario_id)
    .bind("compare-test")
    .bind(yaml)
    .bind(1_i64)
    .bind(1_i64)
    .bind(1_i64)
    .execute(db)
    .await
    .unwrap();

    let profile = Profile {
        vus: 1,
        ramp_up_seconds: 0,
        duration_seconds: 2,
        loop_breakdown_cap: 256,
        http_timeout_seconds: 30,
        data_binding: None,
        data_bindings: vec![],
        criteria: None,
        think_time: None,
        think_seed: None,
        target_rps: None,
        max_in_flight: None,
        stages: None,
        measure_phases: false,
        vu_stages: None,
        ramp_down: None,
        graceful_ramp_down_seconds: None,
        connect_timeout_seconds: None,
        worker_count: None,
        apply_scenario_think_time: true,
        stair: None,
        steady: None,
        jennifer: None,
        latency_basis: None,
        setup_share: None,
        request_mix: None,
        connection_mode: None,
    };

    // Run A
    let run_a = store::runs::insert(
        db,
        scenario_id,
        yaml,
        &profile,
        &serde_json::json!({}),
        None,
    )
    .await
    .unwrap();
    store::runs::set_status(db, &run_a.id, RunStatus::Completed, Some(100), Some(102))
        .await
        .unwrap();
    let metrics_a = vec![MetricRow {
        failure_fields: None,
        failure_kinds: None,
        failed_hdr_histogram: None,
        run_id: run_a.id.clone(),
        ts_second: 100,
        step_id: "stepC".to_string(),
        worker_id: "".to_string(),
        count: 10,
        error_count: 1,
        hdr_histogram: make_hdr_bytes(&[10_000, 20_000]),
        status_counts: r#"{"200":9,"500":1}"#.to_string(),
    }];
    insert_batch(db, &metrics_a).await.unwrap();

    // Run B
    let run_b = store::runs::insert(
        db,
        scenario_id,
        yaml,
        &profile,
        &serde_json::json!({}),
        None,
    )
    .await
    .unwrap();
    store::runs::set_status(db, &run_b.id, RunStatus::Completed, Some(200), Some(202))
        .await
        .unwrap();
    let metrics_b = vec![MetricRow {
        failure_fields: None,
        failure_kinds: None,
        failed_hdr_histogram: None,
        run_id: run_b.id.clone(),
        ts_second: 200,
        step_id: "stepC".to_string(),
        worker_id: "".to_string(),
        count: 15,
        error_count: 0,
        hdr_histogram: make_hdr_bytes(&[5_000, 8_000, 12_000]),
        status_counts: r#"{"200":15}"#.to_string(),
    }];
    insert_batch(db, &metrics_b).await.unwrap();

    (scenario_id.to_string(), run_a.id, run_b.id)
}

#[tokio::test]
async fn comparison_csv_validates_and_returns() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let (s, a, b) = seed_two_runs(&db).await;
    let app = make_app(db);

    // 1) 200 OK — valid 2-run comparison with A as baseline.
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(format!(
                    "/api/scenarios/{s}/runs/compare.csv?run_ids={a},{b}&baseline={a}"
                ))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(
        resp.status(),
        StatusCode::OK,
        "expected 200 for valid comparison"
    );

    let content_type = resp
        .headers()
        .get("content-type")
        .expect("content-type header present")
        .to_str()
        .unwrap();
    assert!(
        content_type.starts_with("text/csv"),
        "expected text/csv, got: {content_type}"
    );

    let content_disposition = resp
        .headers()
        .get("content-disposition")
        .expect("content-disposition header present")
        .to_str()
        .unwrap();
    assert!(
        content_disposition.contains("attachment"),
        "expected attachment in content-disposition, got: {content_disposition}"
    );

    let body = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let text = String::from_utf8(body.to_vec()).unwrap();
    let first_line = text
        .lines()
        .next()
        .expect("CSV must have at least one line");
    // Header must contain "metric", the baseline run id annotated with " (base)", and B's run id.
    assert!(
        first_line.contains("metric"),
        "CSV header missing 'metric': {first_line}"
    );
    assert!(
        first_line.contains(&format!("{a} (base)")),
        "CSV header missing baseline annotation '{a} (base)': {first_line}"
    );
    assert!(
        first_line.contains(b.as_str()),
        "CSV header missing run B id '{b}': {first_line}"
    );

    // 2) 400 — only 1 run_id provided (need >= 2).
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(format!(
                    "/api/scenarios/{s}/runs/compare.csv?run_ids={a}&baseline={a}"
                ))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        resp.status(),
        StatusCode::BAD_REQUEST,
        "single run_id must return 400"
    );

    // 3) 400 — baseline not in run_ids.
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(format!(
                    "/api/scenarios/{s}/runs/compare.csv?run_ids={a},{b}&baseline=ZZZZZ"
                ))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        resp.status(),
        StatusCode::BAD_REQUEST,
        "baseline not in run_ids must return 400"
    );

    // 4) 404 — a non-existent run id in run_ids.
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(format!(
                    "/api/scenarios/{s}/runs/compare.csv?run_ids={a},NONEXISTENT&baseline={a}"
                ))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        resp.status(),
        StatusCode::NOT_FOUND,
        "non-existent run id must return 404"
    );
}

#[tokio::test]
async fn single_run_insights_csv_export_returns_csv() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let (run_id, _) = seed_run_with_metrics(&db).await;
    let app = make_app(db);

    let resp = app
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(format!("/api/runs/{run_id}/report-insights.csv"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(resp.status(), StatusCode::OK);
    let cd = resp
        .headers()
        .get("content-disposition")
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(
        cd.contains(&format!("run-{run_id}-insights.csv")),
        "filename: {cd}"
    );

    let body = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let text = String::from_utf8(body.to_vec()).unwrap();
    let first = text.lines().next().unwrap();
    assert_eq!(
        first,
        "kind,severity,step_id,metric,value,pct,count,status_class,window_seconds,recommended,cause,recommended_workers,onset_second,achieved_per_sec,target_per_sec,runner_up_ms,error_kind,typical_in_flight,max_in_flight,drop_seconds,measured_seconds,attempted_per_sec,sent_ratio"
    );
}

#[tokio::test]
async fn comparison_insights_csv_returns_long_format() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let (s, a, b) = seed_two_runs(&db).await;
    let app = make_app(db);

    let resp = app
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(format!(
                    "/api/scenarios/{s}/runs/compare-insights.csv?run_ids={a},{b}&baseline={a}"
                ))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(resp.status(), StatusCode::OK);
    let cd = resp
        .headers()
        .get("content-disposition")
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(cd.contains("comparison-insights.csv"), "filename: {cd}");

    let body = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let text = String::from_utf8(body.to_vec()).unwrap();
    assert!(
        text.lines()
            .next()
            .unwrap()
            .starts_with("run_id,kind,severity,"),
        "header: {}",
        text.lines().next().unwrap()
    );
}

async fn get(db: &handicap_controller::store::Db, uri: String) -> (StatusCode, String, Vec<u8>) {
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
    let status = resp.status();
    let disposition = resp
        .headers()
        .get("content-disposition")
        .map(|v| v.to_str().unwrap().to_string())
        .unwrap_or_default();
    let body = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .unwrap();
    (status, disposition, body.to_vec())
}

#[tokio::test]
async fn request_mix_csv_route() {
    use calamine::Reader;

    let db = store::connect("sqlite::memory:").await.unwrap();
    let (run_id, _) = seed_run_with_metrics(&db).await;
    let csv_url = format!("/api/runs/{run_id}/report-request-mix.csv");
    assert_eq!(get(&db, csv_url.clone()).await.0, StatusCode::NOT_FOUND);

    let snapshot = serde_json::json!({
        "flows": [null],
        "rows": [{ "steps": [{ "id": "stepA", "name": "ping" }] }],
        "points": [
            { "name": "", "at_seconds": 0, "targets": [5.0], "actual": [5.0], "starts": [5.0] }
        ],
        "length_seconds": 2,
        "repeat": 1,
        "counts": [[1]]
    });
    sqlx::query("UPDATE runs SET request_mix_snapshot = ? WHERE id = ?")
        .bind(snapshot.to_string())
        .bind(&run_id)
        .execute(&db)
        .await
        .unwrap();

    let (status, disposition, body) = get(&db, csv_url.clone()).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        disposition.contains(&format!("run-{run_id}-request-mix.csv")),
        "{disposition}"
    );
    let text = String::from_utf8(body).unwrap();
    assert_eq!(
        text.lines().next(),
        Some("request,segment,start_s,end_s,target,planned,sent,errors,p95_ms,capped"),
        "{text}"
    );

    let (status, _, body) = get(&db, format!("/api/runs/{run_id}/report.xlsx")).await;
    assert_eq!(status, StatusCode::OK);
    let wb: calamine::Xlsx<std::io::Cursor<Vec<u8>>> =
        calamine::open_workbook_from_rs(std::io::Cursor::new(body)).unwrap();
    for name in ["Request mix", "Request mix segments"] {
        assert!(wb.sheet_names().iter().any(|n| n == name), "{name}");
    }

    sqlx::query("UPDATE runs SET status = 'running' WHERE id = ?")
        .bind(&run_id)
        .execute(&db)
        .await
        .unwrap();
    let mix = get(&db, csv_url).await.0;
    let stairs = get(&db, format!("/api/runs/{run_id}/report-stairs.csv"))
        .await
        .0;
    assert_eq!(mix, stairs);
    assert_eq!(mix, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn report_stairs_csv_404_for_non_stair() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let (run_id, _) = seed_run_with_metrics(&db).await;
    let app = make_app(db);
    let resp = app
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(format!("/api/runs/{run_id}/report-stairs.csv"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn report_stairs_csv_200_for_stair() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let cfg = handicap_controller::stair::StairConfig {
        targets: vec![100, 200],
        hold_seconds: 1,
        ramp_seconds: 0,
        discard_seconds: 0,
        p99_cap_ms: None,
        auto_stop: None,
    };
    let (run_id, _) = seed_run_with_stair(&db, Some(cfg)).await;
    let app = make_app(db);
    let resp = app
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(format!("/api/runs/{run_id}/report-stairs.csv"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let cd = resp
        .headers()
        .get("content-disposition")
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(cd.contains(&format!("run-{run_id}-stairs.csv")), "{cd}");
    let body = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let text = String::from_utf8(body.to_vec()).unwrap();
    // 머리말 줄 수는 run마다 다르다 — 첫 빈 줄 다음이 표 머리글.
    let lines: Vec<&str> = text.lines().collect();
    let blank = lines
        .iter()
        .position(|l| l.is_empty())
        .expect("머리말 뒤 빈 줄");
    assert!(blank >= 1, "{text}");
    assert!(lines[blank + 1].starts_with("index,target_per_s"), "{text}");
}

#[tokio::test]
async fn report_stairs_csv_autostop_run() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let cfg = handicap_controller::stair::StairConfig {
        targets: vec![100, 200, 300],
        hold_seconds: 1,
        ramp_seconds: 0,
        discard_seconds: 0,
        p99_cap_ms: None,
        auto_stop: None,
    };
    let (run_id, _) = seed_run_with_stair(&db, Some(cfg)).await;
    let rec = serde_json::json!({
        "stop": {
            "kind": "saturation", "mode": "two_fails", "failed_steps": [0, 1],
            "decided_step": 1, "judged_through": 1, "phase": null,
            "decided_at_ms": 1_700_000_000_000_i64, "stopped_at_ms": 1_700_000_001_000_i64,
            "emergency": null, "slot_limited": false
        },
        "suspended_seconds": 0
    });
    sqlx::query("UPDATE runs SET auto_stop_json = ? WHERE id = ?")
        .bind(rec.to_string())
        .bind(&run_id)
        .execute(&db)
        .await
        .unwrap();
    let app = make_app(db);
    let resp = app
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(format!("/api/runs/{run_id}/report-stairs.csv"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let text = String::from_utf8(body.to_vec()).unwrap();
    let first = text.lines().next().unwrap();
    assert!(
        first.starts_with("2계단(200 iter/s) 판정 뒤 자동 정지 — 1·2계단 연속 실패"),
        "{text}"
    );
    assert!(first.contains("2023-11-14T22:13:21Z"), "{text}");
}
