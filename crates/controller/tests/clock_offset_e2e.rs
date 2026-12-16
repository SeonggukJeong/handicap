//! 부하기 시계 차이 end-to-end(usage-fixes 2a, ADR-0069): 실제 워커 바이너리가 Ping에 Pong을
//! 답하고, 컨트롤러가 `run_workers.clock_offset_ms`·`clock_error_ms`에 저장한다.
//! 시험용 환경 변수 `HANDICAP_DEBUG_CLOCK_SKEW_MS`는 부하기 시계 전체를 민다(Pong 시각과 기록 시각 둘 다).
//! 풀 부하기는 컨트롤러가 보낸 시계 값으로 초를 맞춰 기록하고 `clock_applied_ms`에 같은 값이 남는다.
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use handicap_controller::dispatcher::NoopDispatcher;
use handicap_controller::dispatcher::subprocess::SubprocessDispatcher;
use handicap_controller::grpc::coordinator::{CoordinatorService, CoordinatorState};
use handicap_controller::{app, store};
use handicap_proto::v1::coordinator_server::CoordinatorServer;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio_stream::wrappers::TcpListenerStream;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const SKEW_ENV: &str = "HANDICAP_DEBUG_CLOCK_SKEW_MS";

async fn worker_bin_path() -> PathBuf {
    let cargo = env!("CARGO");
    let manifest_dir = env!("CARGO_MANIFEST_DIR");
    tokio::task::spawn_blocking(move || {
        let status = std::process::Command::new(cargo)
            .args(["build", "-p", "handicap-worker"])
            .status()
            .expect("cargo build -p handicap-worker");
        assert!(status.success(), "worker build failed");
    })
    .await
    .expect("spawn_blocking for worker build panicked");
    if let Ok(p) = std::env::var("CARGO_BIN_EXE_worker") {
        return PathBuf::from(p);
    }
    PathBuf::from(manifest_dir)
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("target/debug/worker")
}

async fn bind_local() -> (TcpListener, SocketAddr) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    (listener, addr)
}

/// 서버 둘(REST·gRPC)을 띄운다. `dispatcher`가 `None`이면 풀 모드(`NoopDispatcher` + 토큰 `SECRET`).
async fn boot(
    dispatcher: Option<&Path>,
    capacity: i64,
) -> (
    CoordinatorState,
    store::Db,
    SocketAddr,
    SocketAddr,
    Vec<tokio::task::JoinHandle<()>>,
) {
    let _ = tracing_subscriber::fmt().with_test_writer().try_init();
    let (rest_listener, rest_addr) = bind_local().await;
    let (grpc_listener, grpc_addr) = bind_local().await;
    let db = store::connect("sqlite::memory:").await.unwrap();
    let coord = CoordinatorState::new(db.clone());
    let disp: handicap_controller::dispatcher::SharedDispatcher = match dispatcher {
        Some(bin) => Arc::new(SubprocessDispatcher::new(
            bin.to_string_lossy().to_string(),
            grpc_addr,
            db.clone(),
        )),
        None => {
            coord.set_pool_mode(true);
            coord.set_worker_token(Some("SECRET".into()));
            Arc::new(NoopDispatcher)
        }
    };
    let app = app::router(app::AppState {
        db: db.clone(),
        coord: coord.clone(),
        dispatcher: disp,
        ui_dir: None,
        settings: handicap_controller::settings::SettingsState::build(
            &std::collections::HashMap::new(),
            &[("worker_capacity_vus", capacity)],
        ),
        scheduler_tz: chrono_tz::UTC,
        monitor: handicap_controller::monitor::MonitorSupervisor::default(),
    });
    let coord2 = coord.clone();
    let rest = tokio::spawn(async move {
        axum::serve(rest_listener, app).await.unwrap();
    });
    let grpc = tokio::spawn(async move {
        tonic::transport::Server::builder()
            .add_service(CoordinatorServer::new(CoordinatorService { state: coord2 }))
            .serve_with_incoming(TcpListenerStream::new(grpc_listener))
            .await
            .unwrap();
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    (coord, db, rest_addr, grpc_addr, vec![rest, grpc])
}

/// 풀 부하기 한 대. `skew`가 있으면 시험용 밀기 환경 변수를 그 프로세스에만 준다.
fn spawn_pool_worker(
    worker_bin: &Path,
    grpc_addr: SocketAddr,
    skew: Option<&str>,
) -> std::process::Child {
    let mut cmd = std::process::Command::new(worker_bin);
    cmd.args([
        "--controller",
        &format!("http://{grpc_addr}"),
        "--token",
        "SECRET",
    ]);
    match skew {
        Some(v) => cmd.env(SKEW_ENV, v),
        None => cmd.env_remove(SKEW_ENV),
    };
    cmd.spawn().expect("worker spawn failed")
}

fn kill_all(children: &mut [std::process::Child]) {
    for c in children {
        c.kill().ok();
        let _ = c.wait();
    }
}

async fn wait_idle(coord: &CoordinatorState, expected: usize) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    while coord.pool_idle_count().await < expected {
        assert!(
            tokio::time::Instant::now() < deadline,
            "pool_idle_count < {expected}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// 풀 부하기마다 시계 표본이 들어올 때까지 기다린다(없으면 `clock_applied_ms`가 NULL로 흔들린다).
async fn wait_clock_samples(coord: &CoordinatorState) {
    let now = tokio::time::Instant::now();
    let ids: Vec<String> = coord
        .pool_snapshot(now)
        .await
        .into_iter()
        .map(|w| w.worker_id)
        .collect();
    for id in ids {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
        while coord.pool_clock_sample_count(&id).await < 1 {
            assert!(
                tokio::time::Instant::now() < deadline,
                "표본이 2초 안에 들어오지 않음: {id}"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}

async fn metric_bounds(db: &sqlx::SqlitePool, run_id: &str) -> Vec<(String, i64, i64)> {
    sqlx::query_as(
        "SELECT worker_id, MIN(ts_second), MAX(ts_second) FROM run_metrics WHERE run_id = ? GROUP BY worker_id",
    )
    .bind(run_id)
    .fetch_all(db)
    .await
    .unwrap()
}

async fn hit_target(delay: Duration) -> MockServer {
    let target = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/hit"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_string("ok")
                .set_delay(delay),
        )
        .mount(&target)
        .await;
    target
}

async fn create_scenario(http: &reqwest::Client, rest_base: &str, yaml: &str) -> String {
    let v: Value = http
        .post(format!("{rest_base}/api/scenarios"))
        .json(&json!({ "yaml": yaml }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    v["id"].as_str().unwrap().to_string()
}

async fn create_run(http: &reqwest::Client, rest_base: &str, body: Value) -> String {
    let resp = http
        .post(format!("{rest_base}/api/runs"))
        .json(&body)
        .send()
        .await
        .unwrap();
    let status = resp.status();
    let v: Value = resp.json().await.unwrap();
    assert!(status.is_success(), "POST /api/runs failed {status}: {v}");
    v["id"].as_str().unwrap().to_string()
}

async fn wait_terminal(http: &reqwest::Client, rest_base: &str, run_id: &str) -> String {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    let mut last = String::new();
    while tokio::time::Instant::now() < deadline {
        let v: Value = http
            .get(format!("{rest_base}/api/runs/{run_id}"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        last = v["status"].as_str().unwrap_or("").to_string();
        if matches!(last.as_str(), "completed" | "failed" | "aborted") {
            return last;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    panic!("run {run_id} did not finish within 60s; last={last}");
}

fn hit_scenario(base: &str) -> String {
    format!(
        "version: 1\nname: clock\nvariables:\n  base: \"{base}\"\nsteps:\n  - id: \"01HX0000000000000000000030\"\n    name: hit\n    type: http\n    request:\n      method: GET\n      url: \"{{{{base}}}}/hit?vu=${{vu_id}}\"\n"
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn subprocess_run_with_dataset_records_clock() {
    assert!(
        std::env::var(SKEW_ENV).is_err(),
        "{SKEW_ENV} must not be set in the test shell"
    );
    let worker_bin = worker_bin_path().await;
    let target = hit_target(Duration::from_millis(5)).await;
    let (_coord, db, rest_addr, _grpc, handles) = boot(Some(&worker_bin), 2000).await;
    let rest_base = format!("http://{rest_addr}");
    let http = reqwest::Client::new();
    let wall = || {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64
    };
    let start_wall = wall();

    let dataset_id = store::datasets::insert(
        &db,
        "users",
        &["user".to_string()],
        &[vec!["alice".to_string()], vec!["bob".to_string()]],
        0,
    )
    .await
    .unwrap();
    let yaml = format!(
        "version: 1\nname: clock-ds\nsteps:\n  - id: \"01HX0000000000000000000099\"\n    name: hit\n    type: http\n    request:\n      method: GET\n      url: \"{}/hit?u={{{{user}}}}\"\n",
        target.uri()
    );
    let scenario_id = create_scenario(&http, &rest_base, &yaml).await;
    let run_id = create_run(
        &http,
        &rest_base,
        json!({
            "scenario_id": scenario_id,
            "profile": {
                "vus": 2,
                "duration_seconds": 3,
                "ramp_up_seconds": 0,
                "data_binding": {
                    "dataset_id": dataset_id,
                    "policy": "per_vu",
                    "mappings": [{"kind": "column", "var": "user", "column": "user"}]
                }
            },
            "env": {}
        }),
    )
    .await;
    assert_eq!(wait_terminal(&http, &rest_base, &run_id).await, "completed");

    let workers = store::worker_health::run_workers(&db, &run_id)
        .await
        .unwrap();
    assert!(!workers.is_empty());
    for w in &workers {
        let (off, err) = (
            w.clock_offset_ms.expect("clock_offset_ms must be set"),
            w.clock_error_ms.expect("clock_error_ms must be set"),
        );
        assert!(off.abs() <= err, "{w:?}");
        assert_eq!(w.clock_applied_ms, None, "subprocess must not be corrected");
    }
    let end_wall = wall();
    let bounds = metric_bounds(&db, &run_id).await;
    assert!(!bounds.is_empty());
    for (id, lo, hi) in &bounds {
        assert!(
            *lo >= start_wall - 1 && *hi <= end_wall + 1,
            "{id}: {lo}..{hi} outside wall {start_wall}..{end_wall}"
        );
    }
    for h in handles {
        h.abort();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pool_worker_with_skew_records_offset() {
    assert!(
        std::env::var(SKEW_ENV).is_err(),
        "{SKEW_ENV} must not be set in the test shell"
    );
    let worker_bin = worker_bin_path().await;
    let target = hit_target(Duration::from_millis(5)).await;
    // 용량 1 -> vus 2 = 부하기 둘.
    let (coord, db, rest_addr, grpc_addr, handles) = boot(None, 1).await;
    let rest_base = format!("http://{rest_addr}");
    let http = reqwest::Client::new();
    let mut children = vec![
        spawn_pool_worker(&worker_bin, grpc_addr, Some("2000")),
        spawn_pool_worker(&worker_bin, grpc_addr, None),
    ];
    wait_idle(&coord, 2).await;
    wait_clock_samples(&coord).await;

    let scenario_id = create_scenario(&http, &rest_base, &hit_scenario(&target.uri())).await;
    let run_id = create_run(
        &http,
        &rest_base,
        json!({
            "scenario_id": scenario_id,
            "profile": { "vus": 2, "duration_seconds": 3 },
            "env": {}
        }),
    )
    .await;
    let status = wait_terminal(&http, &rest_base, &run_id).await;
    assert_eq!(status, "completed");

    let workers = store::worker_health::run_workers(&db, &run_id)
        .await
        .unwrap();
    assert_eq!(workers.len(), 2, "{workers:?}");
    let mut shifted = 0;
    let mut plain = 0;
    for w in &workers {
        let off = w.clock_offset_ms.expect("offset set");
        let err = w.clock_error_ms.expect("error set");
        if (off - 2000).abs() <= err {
            shifted += 1;
        } else if off.abs() <= err {
            plain += 1;
        } else {
            panic!("offset {off} err {err} matches neither 0 nor 2000: {w:?}");
        }
    }
    assert_eq!((shifted, plain), (1, 1), "{workers:?}");

    // 맞춘 값: 밀린 부하기 2000, 안 밀린 부하기 0 (오차, 최소 20 ms 허용).
    for w in &workers {
        let applied = w.clock_applied_ms.expect("clock_applied_ms set");
        let err = w.clock_error_ms.unwrap().max(20);
        let off = w.clock_offset_ms.unwrap();
        let expect = if (off - 2000).abs() <= w.clock_error_ms.unwrap() {
            2000
        } else {
            0
        };
        assert!((applied - expect).abs() <= err, "{w:?}");
    }
    // 같은 시각축: 두 부하기의 기록 초 MIN끼리·MAX끼리 차이 <= 1.
    let bounds = metric_bounds(&db, &run_id).await;
    assert_eq!(bounds.len(), 2, "{bounds:?}");
    assert!((bounds[0].1 - bounds[1].1).abs() <= 1, "MIN {bounds:?}");
    assert!((bounds[0].2 - bounds[1].2).abs() <= 1, "MAX {bounds:?}");

    let report: Value = http
        .get(format!("{rest_base}/api/runs/{run_id}/report"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let rep_workers = report["worker_health"]["workers"].as_array().unwrap();
    assert_eq!(rep_workers.len(), 2, "{report}");
    for w in rep_workers {
        let id = w["worker_id"].as_str().unwrap();
        let stored = workers.iter().find(|s| s.worker_id == id).unwrap();
        assert_eq!(w["clock_offset_ms"].as_i64(), stored.clock_offset_ms);
        assert_eq!(w["clock_error_ms"].as_i64(), stored.clock_error_ms);
        assert_eq!(w["clock_applied_ms"].as_i64(), stored.clock_applied_ms);
    }

    kill_all(&mut children);
    for h in handles {
        h.abort();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pool_worker_without_requests_learns_run_from_health() {
    assert!(
        std::env::var(SKEW_ENV).is_err(),
        "{SKEW_ENV} must not be set in the test shell"
    );
    let worker_bin = worker_bin_path().await;
    // 응답이 8초 걸려 run(3초) 동안 끝나는 요청이 없다 -> 지표 줄이 없다.
    let target = hit_target(Duration::from_secs(8)).await;
    let (coord, db, rest_addr, grpc_addr, handles) = boot(None, 2000).await;
    let rest_base = format!("http://{rest_addr}");
    let http = reqwest::Client::new();
    let mut children = vec![spawn_pool_worker(&worker_bin, grpc_addr, None)];
    wait_idle(&coord, 1).await;

    let scenario_id = create_scenario(&http, &rest_base, &hit_scenario(&target.uri())).await;
    let run_id = create_run(
        &http,
        &rest_base,
        json!({
            "scenario_id": scenario_id,
            "profile": { "vus": 1, "duration_seconds": 3 },
            "env": {}
        }),
    )
    .await;

    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    let offset = loop {
        let workers = store::worker_health::run_workers(&db, &run_id)
            .await
            .unwrap();
        if let Some(o) = workers.first().and_then(|w| w.clock_offset_ms) {
            break o;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "clock_offset_ms still NULL 5s after run creation: {workers:?}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    let metric_rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM run_metrics WHERE run_id = ?")
        .bind(&run_id)
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(
        metric_rows, 0,
        "no metrics yet, so the run must have been learned from WorkerHealth (offset {offset})"
    );

    kill_all(&mut children);
    for h in handles {
        h.abort();
    }
}
