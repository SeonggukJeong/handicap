//! 실행 중 run 응답의 `worker_health_live` 계산 시간 (worker-overload A2, R23).
//! 부하기 9대 x 8시간(28,800초)을 가진 실행 중 run 하나에서 `GET /api/runs/{id}`가 걸리는 시간을 잰다.
//! `#[ignore]` — 일반 게이트는 돌리지 않는다. 실행:
//! `cargo nextest run -p handicap-controller --release --run-ignored only live_cost_nine_workers_eight_hours --no-capture`

use std::sync::Arc;
use std::time::Instant;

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

const WORKERS: usize = 9;
const SECONDS: i64 = 28_800;
const BASE: i64 = 1_700_000_000;
const CHUNK: usize = 600;
const GETS: usize = 20;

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

fn sys_permille(ts: i64) -> i64 {
    100 + (ts % 900)
}

async fn get_body(db: &store::Db, run_id: &str) -> Vec<u8> {
    let resp = make_app(db.clone())
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(format!("/api/runs/{run_id}"))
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
#[ignore = "성능 측정 — release로 따로 돌린다"]
async fn live_cost_nine_workers_eight_hours() {
    let dir = tempfile::tempdir().unwrap();
    let url = format!("sqlite://{}", dir.path().join("cost.db").display());
    let db = store::connect(&url).await.unwrap();

    let yaml = "version: 1\nname: t\nsteps:\n  - id: stepA\n    name: ping\n    type: http\n    request:\n      method: GET\n      url: http://x/ping\n";
    sqlx::query(
        "INSERT INTO scenarios(id, name, yaml, created_at, updated_at, version) \
         VALUES('S-cost','t',?,1,1,1)",
    )
    .bind(yaml)
    .execute(&db)
    .await
    .unwrap();
    let profile: Profile =
        serde_json::from_value(serde_json::json!({"vus": 1, "duration_seconds": SECONDS})).unwrap();
    let row = store::runs::insert(&db, "S-cost", yaml, &profile, &serde_json::json!({}), None)
        .await
        .unwrap();
    let run_id = row.id;
    store::runs::set_status(&db, &run_id, RunStatus::Running, Some(BASE * 1000), None)
        .await
        .unwrap();
    // 지표 창 한 줄: 기준점(origin) = 첫 초 = 첫 상태 줄의 초.
    let metric = MetricRow {
        failure_fields: None,
        failure_kinds: None,
        failed_hdr_histogram: None,
        run_id: run_id.clone(),
        ts_second: BASE,
        step_id: "stepA".to_string(),
        worker_id: "w0".to_string(),
        count: 5,
        error_count: 0,
        hdr_histogram: hdr_bytes(&[10_000, 20_000]),
        status_counts: r#"{"200":5}"#.to_string(),
    };
    insert_batch(&db, &[metric]).await.unwrap();

    let seed_start = Instant::now();
    for w in 0..WORKERS {
        let wid = format!("w{w}");
        insert_run_worker(&db, &run_id, &wid, true).await.unwrap();
        // 호스트 세 개에 세 대씩 — 묶음 CPU 경로를 탄다.
        set_worker_host(
            &db,
            &run_id,
            &wid,
            &format!("host-{}", w / 3),
            4,
            8_000_000_000,
        )
        .await
        .unwrap();
        let mut start = 0_i64;
        while start < SECONDS {
            let end = (start + CHUNK as i64).min(SECONDS);
            let rows: Vec<HealthSecondValues> = (start..end)
                .map(|o| {
                    let ts = BASE + o;
                    HealthSecondValues {
                        ts_second: ts,
                        delay_max_us: 100,
                        proc_cpu_permille: Some(10),
                        sys_cpu_permille: Some(sys_permille(ts)),
                        proc_mem_bytes: None,
                        used_mem_bytes: None,
                        swap_used_bytes: Some(o * 1024),
                    }
                })
                .collect();
            insert_health_seconds(&db, &run_id, &wid, &rows)
                .await
                .unwrap();
            start = end;
        }
    }
    eprintln!("seed_ms={:.3}", seed_start.elapsed().as_secs_f64() * 1000.0);

    // 손으로 센 과부하 초: 같은 식(100 + ts % 900 >= 900)을 순수 Rust로.
    let expected_hot = (BASE..BASE + SECONDS)
        .filter(|&ts| sys_permille(ts) >= 900)
        .count() as i64;

    // 준비용 한 번은 버린다.
    let warm = get_body(&db, &run_id).await;
    let v: serde_json::Value = serde_json::from_slice(&warm).unwrap();
    assert_eq!(v["worker_health_live"]["worker_count"], WORKERS);

    let mut ms: Vec<f64> = Vec::with_capacity(GETS);
    let mut last_body = Vec::new();
    for _ in 0..GETS {
        let t = Instant::now();
        last_body = get_body(&db, &run_id).await;
        ms.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
    // 20개의 중앙값 = 정렬한 10번째와 11번째(0부터 9·10번 자리)의 평균.
    let median = (ms[GETS / 2 - 1] + ms[GETS / 2]) / 2.0;
    eprintln!(
        "min={:.3} median={:.3} max={:.3} (ms, {GETS} GETs)",
        ms[0],
        median,
        ms[GETS - 1]
    );

    let v: serde_json::Value = serde_json::from_slice(&last_body).unwrap();
    let live = &v["worker_health_live"];
    let hot = live["workers"][0]["overloaded_seconds"].as_i64().unwrap();
    eprintln!(
        "body_bytes={} overloaded_seconds[0]={hot} expected_hot={expected_hot}",
        last_body.len()
    );
    assert_eq!(live["worker_count"], WORKERS);
    assert_eq!(hot, expected_hot);
    assert!(median < 50.0, "중앙값 {median:.3}ms >= 50ms");
}
