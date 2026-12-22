//! 요청별 목표 run을 진짜 부하기(`target/debug/worker`)로 끝까지 돌려, 응답기가 센 건수를 계획과
//! 견준다. (request-mix A2)

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use handicap_controller::dispatcher::subprocess::SubprocessDispatcher;
use handicap_controller::grpc::coordinator::{CoordinatorService, CoordinatorState};
use handicap_controller::{app, store};
use handicap_proto::v1::coordinator_server::CoordinatorServer;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio_stream::wrappers::TcpListenerStream;
use wiremock::matchers::any;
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
    .expect("worker build task");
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

struct Env {
    rest_base: String,
    http: reqwest::Client,
}

async fn boot() -> Env {
    let worker_bin = worker_bin_path().await;
    assert!(worker_bin.exists(), "worker bin not at {worker_bin:?}");
    let rest = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let grpc = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let rest_addr = rest.local_addr().unwrap();
    let grpc_addr = grpc.local_addr().unwrap();
    let db = store::connect("sqlite::memory:").await.unwrap();
    let coord = CoordinatorState::new(db.clone());
    let router = app::router(app::AppState {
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
            &[],
        ),
        scheduler_tz: chrono_tz::UTC,
        monitor: handicap_controller::monitor::MonitorSupervisor::default(),
    });
    tokio::spawn(async move {
        axum::serve(rest, router).await.unwrap();
    });
    tokio::spawn(async move {
        tonic::transport::Server::builder()
            .add_service(CoordinatorServer::new(CoordinatorService { state: coord }))
            .serve_with_incoming(TcpListenerStream::new(grpc))
            .await
            .unwrap();
    });
    Env {
        rest_base: format!("http://{rest_addr}"),
        http: reqwest::Client::new(),
    }
}

async fn post(env: &Env, path: &str, body: Value) -> String {
    let resp = env
        .http
        .post(format!("{}{path}", env.rest_base))
        .json(&body)
        .send()
        .await
        .unwrap();
    let status = resp.status();
    let v: Value = resp.json().await.unwrap();
    assert!(status.is_success(), "POST {path} {status}: {v}");
    v["id"].as_str().unwrap().to_string()
}

async fn get(env: &Env, path: &str) -> Value {
    env.http
        .get(format!("{}{path}", env.rest_base))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap()
}

async fn wait_terminal(env: &Env, run: &str) -> Value {
    let deadline = std::time::Instant::now() + Duration::from_secs(60);
    loop {
        let v = get(env, &format!("/api/runs/{run}")).await;
        if matches!(
            v["status"].as_str(),
            Some("completed" | "failed" | "aborted")
        ) {
            return v;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "run not finished: {v}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// 흐름마다 http 스텝 하나. `think`는 그 스텝의 think time 글자(없으면 빈 글자).
fn yaml(base: &str, think: &str) -> String {
    let flow = |name: &str, id: &str| {
        format!(
            "{{ name: {name}, steps: [{{ id: \"{id}\", name: {name}, type: http, request: {{ method: GET, url: \"{base}/{name}\" }}, assert: [{{ status: 200 }}]{think} }}] }}"
        )
    };
    format!(
        "version: 1\nname: mix\nsteps:\n  - {{ id: \"01HX0000000000000000000009\", name: m, type: mix, flows: [{}, {}, {}] }}\n",
        flow("list", "01HX0000000000000000000001"),
        flow("odds", "01HX0000000000000000000002"),
        flow("buy", "01HX0000000000000000000003"),
    )
}

/// 0·2·4초에 초당 `[30,10,5]`·`[30,10,5]`·`[0,0,0]` = 90·30·15번. 마지막 도착은 끝에서 211 ms 앞이다.
fn profile() -> Value {
    let row =
        |id: &str, name: &str| json!({ "steps": [{ "id": id, "url": format!("GET /{name}") }] });
    let point =
        |at: u32, values: [f64; 3]| json!({ "name": "", "at_seconds": at, "values": values });
    json!({
        "max_in_flight": 60,
        "request_mix": {
            "entry": "rate",
            "rows": [
                row("01HX0000000000000000000001", "list"),
                row("01HX0000000000000000000002", "odds"),
                row("01HX0000000000000000000003", "buy"),
            ],
            "points": [
                point(0, [30.0, 10.0, 5.0]),
                point(2, [30.0, 10.0, 5.0]),
                point(4, [0.0, 0.0, 0.0]),
            ],
            "repeat": 1
        }
    })
}

/// run 하나를 끝까지 돌려 응답기가 센 건수와 부하가 걸린 시간을 확인한다.
async fn assert_run_sends_the_plan(profile: Value, think: &str, workers: usize) {
    let server = MockServer::start().await;
    Mock::given(any())
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    let env = boot().await;
    let sid = post(
        &env,
        "/api/scenarios",
        json!({ "yaml": yaml(&server.uri(), think) }),
    )
    .await;
    let run = post(
        &env,
        "/api/runs",
        json!({ "scenario_id": sid, "profile": profile, "env": {} }),
    )
    .await;
    let v = wait_terminal(&env, &run).await;
    assert_eq!(v["status"], "completed", "{v}");

    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for r in server.received_requests().await.unwrap() {
        *seen.entry(r.url.path().to_string()).or_default() += 1;
    }
    let want: BTreeMap<String, usize> = [("/list", 90), ("/odds", 30), ("/buy", 15)]
        .into_iter()
        .map(|(p, n)| (p.to_string(), n))
        .collect();
    assert_eq!(seen, want);

    let report = get(&env, &format!("/api/runs/{run}/report")).await;
    assert_eq!(report["summary"]["count"], 135, "{}", report["summary"]);
    assert_eq!(report["dropped"], 0);
    assert_eq!(
        report["worker_breakdown"].as_array().map_or(1, Vec::len),
        workers
    );
    let ms = v["ended_at"].as_i64().unwrap() - v["started_at"].as_i64().unwrap();
    assert!((4_000..8_000).contains(&ms), "run took {ms} ms");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn one_worker_sends_exactly_the_plan() {
    assert_run_sends_the_plan(profile(), "", 1).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn three_workers_together_send_the_same_plan() {
    let mut p = profile();
    p["worker_count"] = json!(3);
    assert_run_sends_the_plan(p, "", 3).await;
}

/// think time을 쓰지 않는 run은 5초짜리 think가 있어도 제시간에 끝나고 건수가 같다.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn ignored_think_time_changes_nothing() {
    let mut p = profile();
    p["apply_scenario_think_time"] = json!(false);
    assert_run_sends_the_plan(p, ", think_time: { min_ms: 5000, max_ms: 5000 }", 1).await;
}
