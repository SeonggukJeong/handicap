//! 새 연결 수 end-to-end: 실제 워커 바이너리 둘이 센 수가 저장되고 리포트의
//! `connections.opened`가 시험 서버가 받아들인 연결 수와 같다.
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use handicap_controller::dispatcher::subprocess::SubprocessDispatcher;
use handicap_controller::grpc::coordinator::{CoordinatorService, CoordinatorState};
use handicap_controller::{app, store};
use handicap_proto::v1::coordinator_server::CoordinatorServer;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_stream::wrappers::TcpListenerStream;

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

/// 받아들인 연결을 세는 keep-alive HTTP/1.1 응답기. 요청마다 5ms 뒤 200.
/// 요청 본문은 읽지 않는다(본문 없는 요청 전용).
async fn spawn_responder() -> (SocketAddr, Arc<AtomicU64>) {
    let (listener, addr) = bind_local().await;
    let accepted = Arc::new(AtomicU64::new(0));
    let count = accepted.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                return;
            };
            count.fetch_add(1, Ordering::SeqCst);
            tokio::spawn(async move {
                let mut buf = Vec::new();
                loop {
                    while let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        buf.drain(..pos + 4);
                        tokio::time::sleep(Duration::from_millis(5)).await;
                        if sock
                            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok")
                            .await
                            .is_err()
                        {
                            return;
                        }
                    }
                    let mut chunk = [0u8; 1024];
                    match sock.read(&mut chunk).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => buf.extend_from_slice(&chunk[..n]),
                    }
                }
            });
        }
    });
    (addr, accepted)
}

/// 뒤에서 마저 받아들이는 연결을 기다린 뒤의 수.
async fn settled(accepted: &AtomicU64, want: u64) -> u64 {
    for _ in 0..200 {
        if accepted.load(Ordering::SeqCst) >= want {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    accepted.load(Ordering::SeqCst)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn report_count_matches_the_accepted_connections() {
    let _ = tracing_subscriber::fmt().with_test_writer().try_init();
    let worker_bin = worker_bin_path().await;
    assert!(worker_bin.exists(), "worker bin not at {:?}", worker_bin);
    let (target, accepted) = spawn_responder().await;

    let (rest_listener, rest_addr) = bind_local().await;
    let (grpc_listener, grpc_addr) = bind_local().await;
    let db = store::connect("sqlite::memory:").await.unwrap();
    let coord = CoordinatorState::new(db.clone());
    let app = app::router(app::AppState {
        db: db.clone(),
        coord: coord.clone(),
        dispatcher: Arc::new(SubprocessDispatcher::new(
            worker_bin.to_string_lossy().to_string(),
            grpc_addr,
            db.clone(),
        )),
        ui_dir: None,
        settings: handicap_controller::settings::SettingsState::build(
            &std::collections::HashMap::new(),
            // capacity 1 — VU 2명이 부하기 둘로 나뉜다.
            &[("worker_capacity_vus", 1)],
        ),
        scheduler_tz: chrono_tz::UTC,
        monitor: handicap_controller::monitor::MonitorSupervisor::default(),
    });
    tokio::spawn(async move {
        axum::serve(rest_listener, app).await.unwrap();
    });
    tokio::spawn(async move {
        tonic::transport::Server::builder()
            .add_service(CoordinatorServer::new(CoordinatorService { state: coord }))
            .serve_with_incoming(TcpListenerStream::new(grpc_listener))
            .await
            .unwrap();
    });

    let http = reqwest::Client::new();
    let rest_base = format!("http://{rest_addr}");
    let yaml = format!(
        "version: 1\nname: conn\nsteps:\n  - id: \"01HX0000000000000000000031\"\n    name: hit\n    type: http\n    request:\n      method: GET\n      url: \"http://{target}/hit\"\n    assert:\n      - status: 200\n"
    );
    let v: Value = http
        .post(format!("{rest_base}/api/scenarios"))
        .json(&json!({ "yaml": yaml }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let scenario_id = v["id"].as_str().unwrap().to_string();
    let v: Value = http
        .post(format!("{rest_base}/api/runs"))
        .json(&json!({
            "scenario_id": scenario_id,
            "profile": { "vus": 2, "duration_seconds": 3, "connection_mode": "per_iteration" },
            "env": {}
        }))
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
            .get(format!("{rest_base}/api/runs/{run_id}"))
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

    let workers = store::worker_health::run_workers(&db, &run_id)
        .await
        .unwrap();
    assert_eq!(workers.len(), 2, "{workers:?}");

    let report: Value = http
        .get(format!("{rest_base}/api/runs/{run_id}/report"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(report["connections"]["mode"], "per_iteration");
    let opened = report["connections"]["opened"]
        .as_u64()
        .unwrap_or_else(|| panic!("opened: {}", report["connections"]));
    assert!(opened > 2, "opened = {opened}");
    assert_eq!(settled(&accepted, opened).await, opened);
}
