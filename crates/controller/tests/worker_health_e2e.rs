//! 부하기 상태 보내기 end-to-end: 실제 워커 바이너리가 run 동안 초마다 상태를 재서
//! 보내고, 컨트롤러가 `run_worker_health_seconds`·`run_workers`에 저장한다.
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use handicap_controller::dispatcher::subprocess::SubprocessDispatcher;
use handicap_controller::grpc::coordinator::{CoordinatorService, CoordinatorState};
use handicap_controller::{app, store};
use handicap_proto::v1::coordinator_server::CoordinatorServer;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio_stream::wrappers::TcpListenerStream;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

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

async fn boot(
    coord: CoordinatorState,
    db: store::Db,
    grpc_listener: TcpListener,
    rest_listener: TcpListener,
    grpc_addr: SocketAddr,
    worker_bin: &Path,
    capacity: u32,
) -> (tokio::task::JoinHandle<()>, tokio::task::JoinHandle<()>) {
    let app = app::router(app::AppState {
        db: db.clone(),
        coord: coord.clone(),
        dispatcher: Arc::new(SubprocessDispatcher::new(
            worker_bin.to_string_lossy().to_string(),
            grpc_addr,
            db,
        )),
        ui_dir: None,
        settings: handicap_controller::settings::SettingsState::build(
            &std::collections::HashMap::new(),
            &[("worker_capacity_vus", capacity as i64)],
        ),
        scheduler_tz: chrono_tz::UTC,
        monitor: handicap_controller::monitor::MonitorSupervisor::default(),
    });
    let rest_handle = tokio::spawn(async move {
        axum::serve(rest_listener, app).await.unwrap();
    });
    let grpc_handle = tokio::spawn(async move {
        tonic::transport::Server::builder()
            .add_service(CoordinatorServer::new(CoordinatorService { state: coord }))
            .serve_with_incoming(TcpListenerStream::new(grpc_listener))
            .await
            .unwrap();
    });
    (rest_handle, grpc_handle)
}

/// 6초짜리 run을 돌려 끝난 run id와 DB를 돌려준다. `vus`는 capacity 1이라 부하기 수와 같다.
async fn run_six_seconds(
    vus: u32,
) -> (
    store::Db,
    String,
    Vec<tokio::task::JoinHandle<()>>,
    MockServer,
) {
    let _ = tracing_subscriber::fmt().with_test_writer().try_init();
    let worker_bin = worker_bin_path().await;
    assert!(worker_bin.exists(), "worker bin not at {:?}", worker_bin);

    let target = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/hit"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_string("ok")
                .set_delay(Duration::from_millis(5)),
        )
        .mount(&target)
        .await;

    let (rest_listener, rest_addr) = bind_local().await;
    let (grpc_listener, grpc_addr) = bind_local().await;
    let db = store::connect("sqlite::memory:").await.unwrap();
    let coord = CoordinatorState::new(db.clone());
    let (rest_handle, grpc_handle) = boot(
        coord,
        db.clone(),
        grpc_listener,
        rest_listener,
        grpc_addr,
        &worker_bin,
        1,
    )
    .await;
    tokio::time::sleep(Duration::from_millis(100)).await;

    let http = reqwest::Client::new();
    let rest_base = format!("http://{}", rest_addr);
    let scenario_yaml = format!(
        "version: 1\nname: health\nvariables:\n  base: \"{}\"\nsteps:\n  - id: \"01HX0000000000000000000030\"\n    name: hit\n    type: http\n    request:\n      method: GET\n      url: \"{{{{base}}}}/hit?vu=${{vu_id}}\"\n    assert:\n      - status: 200\n",
        target.uri()
    );
    let v: Value = http
        .post(format!("{}/api/scenarios", rest_base))
        .json(&json!({ "yaml": scenario_yaml }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let scenario_id = v["id"].as_str().unwrap().to_string();
    let v: Value = http
        .post(format!("{}/api/runs", rest_base))
        .json(&json!({ "scenario_id": scenario_id, "profile": { "vus": vus, "duration_seconds": 6 }, "env": {} }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let run_id = v["id"].as_str().unwrap().to_string();

    let deadline = std::time::Instant::now() + Duration::from_secs(60);
    let mut last = String::new();
    while std::time::Instant::now() < deadline {
        let v: Value = http
            .get(format!("{}/api/runs/{}", rest_base, run_id))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        last = v["status"].as_str().unwrap().to_string();
        if last == "completed" || last == "failed" || last == "aborted" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    assert_eq!(last, "completed", "run should complete; got {last}");
    (db, run_id, vec![rest_handle, grpc_handle], target)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn single_worker_run_stores_health_rows() {
    let (db, run_id, handles, _target) = run_six_seconds(1).await;

    let rows = store::worker_health::health_seconds(&db, &run_id)
        .await
        .unwrap();
    assert!(
        rows.len() >= 4,
        "6초 run은 줄이 4개 이상이어야 한다: {rows:?}"
    );
    assert!(
        rows.windows(2).all(|w| w[0].ts_second < w[1].ts_second),
        "ts_second는 엄격히 늘어야 한다: {rows:?}"
    );
    assert!(
        rows.iter().any(|r| r.sys_cpu_permille.is_some()),
        "CPU 값이 있는 줄이 하나 이상: {rows:?}"
    );
    assert!(rows.iter().all(|r| r.delay_max_us >= 0));

    let workers = store::worker_health::run_workers(&db, &run_id)
        .await
        .unwrap();
    assert_eq!(workers.len(), 1, "{workers:?}");
    let w = &workers[0];
    assert!(w.reports_health);
    assert!(w.hostname.is_some());
    assert!(w.cpu_count >= Some(1));
    assert!(w.total_mem_bytes > Some(0));

    for h in handles {
        h.abort();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_worker_run_stores_rows_for_both() {
    let (db, run_id, handles, _target) = run_six_seconds(2).await;

    let rows = store::worker_health::health_seconds(&db, &run_id)
        .await
        .unwrap();
    let workers = store::worker_health::run_workers(&db, &run_id)
        .await
        .unwrap();
    assert_eq!(workers.len(), 2, "{workers:?}");
    for w in &workers {
        assert!(w.reports_health, "{w:?}");
        let n = rows.iter().filter(|r| r.worker_id == w.worker_id).count();
        assert!(n >= 4, "{} 줄 {n}개: {rows:?}", w.worker_id);
    }

    for h in handles {
        h.abort();
    }
}
