//! 실패 응답 칸(body-check B1) 끝에서 끝: 실제 부하기 프로세스 + wiremock 대상.
//! 리포트의 코드별 건수 합이 스텝 실패 건수와 맞고, 설정 상한이 부하기에 닿고,
//! 고르지 않은 칸의 글자는 리포트·DB 어디에도 남지 않음을 본다.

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
use tokio::net::TcpListener;
use tokio_stream::wrappers::TcpListenerStream;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

const MARKER: &str = "SECRET-MARKER-7f3a";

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

/// 요청마다 차례로 네 가지 응답: 500 JSON(E1) · 200 JSON(E2, 메시지가 매번 다름) · 200 성공 · 503 HTML.
struct Cycle(AtomicU64);

impl Respond for Cycle {
    fn respond(&self, _: &Request) -> ResponseTemplate {
        let n = self.0.fetch_add(1, Ordering::SeqCst);
        match n % 4 {
            0 => ResponseTemplate::new(500).set_body_string(format!(
                r#"{{"code":"E1","message":"잠김","token":"{MARKER}"}}"#
            )),
            1 => ResponseTemplate::new(200).set_body_string(format!(
                r#"{{"code":"E2","message":"m-{n}","token":"{MARKER}"}}"#
            )),
            2 => ResponseTemplate::new(200)
                .set_body_string(format!(r#"{{"code":"0000","token":"{MARKER}"}}"#)),
            _ => ResponseTemplate::new(503).set_body_string("<html>unavailable</html>"),
        }
    }
}

struct Stack {
    http: reqwest::Client,
    base: String,
    db: store::Db,
    target: MockServer,
    handles: Vec<tokio::task::JoinHandle<()>>,
}

impl Drop for Stack {
    fn drop(&mut self) {
        for h in &self.handles {
            h.abort();
        }
    }
}

async fn stack() -> Stack {
    let worker_bin = worker_bin_path().await;
    assert!(worker_bin.exists(), "worker bin not at {worker_bin:?}");

    let target = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/ff"))
        .respond_with(Cycle(AtomicU64::new(0)))
        .mount(&target)
        .await;
    Mock::given(method("GET"))
        .and(path("/plain"))
        .respond_with(
            ResponseTemplate::new(500)
                .set_body_string(format!(r#"{{"code":"P","token":"{MARKER}"}}"#)),
        )
        .mount(&target)
        .await;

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
            &[],
        ),
        scheduler_tz: chrono_tz::UTC,
        monitor: handicap_controller::monitor::MonitorSupervisor::default(),
    });
    let rest = tokio::spawn(async move {
        axum::serve(rest_listener, app).await.unwrap();
    });
    let grpc = tokio::spawn(async move {
        tonic::transport::Server::builder()
            .add_service(CoordinatorServer::new(CoordinatorService { state: coord }))
            .serve_with_incoming(TcpListenerStream::new(grpc_listener))
            .await
            .unwrap();
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    Stack {
        http: reqwest::Client::new(),
        base: format!("http://{rest_addr}"),
        db,
        target,
        handles: vec![rest, grpc],
    }
}

const FF_STEP: &str = "01HX0000000000000000000A01";
const PLAIN_STEP: &str = "01HX0000000000000000000A02";

/// 칸을 고른 스텝(`/ff`)과 고르지 않은 스텝(`/plain`).
fn scenario_yaml(base: &str) -> String {
    format!(
        r#"version: 1
name: ffe2e
steps:
  - id: "{FF_STEP}"
    name: ff
    type: http
    request: {{ method: GET, url: "{base}/ff" }}
    assert: [{{ body: {{ path: $.code, op: one_of, value: ["0000"] }} }}]
    failure_fields: {{ code: $.code, message: $.message }}
  - id: "{PLAIN_STEP}"
    name: plain
    type: http
    request: {{ method: GET, url: "{base}/plain" }}
"#
    )
}

/// run을 만들어 끝까지 돌리고 (run_id, 리포트 JSON)을 돌려준다.
async fn run_and_report(s: &Stack) -> (String, Value) {
    let v: Value = s
        .http
        .post(format!("{}/api/scenarios", s.base))
        .json(&json!({ "yaml": scenario_yaml(&s.target.uri()) }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let scenario_id = v["id"]
        .as_str()
        .unwrap_or_else(|| panic!("{v}"))
        .to_string();
    let resp = s
        .http
        .post(format!("{}/api/runs", s.base))
        .json(&json!({
            "scenario_id": scenario_id,
            "profile": { "vus": 2, "duration_seconds": 3 },
            "env": {}
        }))
        .send()
        .await
        .unwrap();
    assert!(
        resp.status().is_success(),
        "run create: {:?}",
        resp.status()
    );
    let v: Value = resp.json().await.unwrap();
    let run_id = v["id"].as_str().unwrap().to_string();

    let deadline = std::time::Instant::now() + Duration::from_secs(60);
    let mut status = String::new();
    while std::time::Instant::now() < deadline {
        let v: Value = s
            .http
            .get(format!("{}/api/runs/{run_id}", s.base))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        status = v["status"].as_str().unwrap().to_string();
        if status == "completed" || status == "failed" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    assert_eq!(status, "completed");
    let report: Value = s
        .http
        .get(format!("{}/api/runs/{run_id}/report", s.base))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    (run_id, report)
}

fn step<'a>(report: &'a Value, id: &str) -> &'a Value {
    report["steps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["step_id"] == id)
        .unwrap_or_else(|| panic!("step {id} in {report}"))
}

fn code_row<'a>(counts: &'a Value, value: &str) -> &'a Value {
    counts["codes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["value"] == value)
        .unwrap_or_else(|| panic!("code {value} in {counts}"))
}

fn sum_counts(counts: &Value) -> u64 {
    let codes: u64 = counts["codes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["count"].as_u64().unwrap())
        .sum();
    codes
        + ["no_body", "not_json", "missing", "not_scalar", "other"]
            .iter()
            .map(|k| counts[k].as_u64().unwrap())
            .sum::<u64>()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn failure_fields_e2e_counts_match_errors() {
    let s = stack().await;
    let (_, report) = run_and_report(&s).await;

    let ff = step(&report, FF_STEP);
    let errors = ff["error_count"].as_u64().unwrap();
    assert!(errors > 0, "{ff}");
    let f = &ff["failure_fields"];
    assert_eq!(f["code_path"], "$.code");
    assert_eq!(f["message_path"], "$.message");
    let counts = &f["counts"];
    assert!(counts.is_object(), "counts는 Some이어야 한다: {f}");
    assert_eq!(sum_counts(counts), errors, "합 = 실패 건수: {f}");
    let e1 = code_row(counts, "E1");
    assert_eq!(e1["message"]["state"], "same", "{e1}");
    assert_eq!(e1["message"]["text"], "잠김", "{e1}");
    let e2 = code_row(counts, "E2");
    assert_eq!(e2["message"]["state"], "varies", "{e2}");
    assert!(counts["not_json"].as_u64().unwrap() > 0, "{counts}");
    // 성공한 "0000"은 실패가 아니라 코드 줄에 없다.
    assert!(
        counts["codes"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["value"] != "0000"),
        "{counts}"
    );

    // 칸 없는 스텝은 키 자체가 없다.
    let plain = step(&report, PLAIN_STEP);
    assert!(plain["error_count"].as_u64().unwrap() > 0);
    assert!(plain.get("failure_fields").is_none(), "{plain}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn settings_limits_reach_worker() {
    let s = stack().await;
    let resp = s
        .http
        .put(format!("{}/api/settings/failure_field_max_values", s.base))
        .json(&json!({ "value": 1 }))
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_success(), "{:?}", resp.status());
    let (_, report) = run_and_report(&s).await;

    let ff = step(&report, FF_STEP);
    let f = &ff["failure_fields"];
    assert_eq!(f["max_values"], 1, "{f}");
    let counts = &f["counts"];
    assert!(counts.is_object(), "{f}");
    assert_eq!(counts["codes"].as_array().unwrap().len(), 1, "{counts}");
    assert!(counts["other"].as_u64().unwrap() > 0, "{counts}");
    assert_eq!(sum_counts(counts), ff["error_count"].as_u64().unwrap());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn chosen_fields_only_are_stored() {
    let s = stack().await;
    let (run_id, report) = run_and_report(&s).await;

    // 대조: 칸은 실제로 모였다 — 아래 부재 확인이 빈 저장소에 대한 공허한 통과가 아니게.
    let f = &step(&report, FF_STEP)["failure_fields"];
    assert!(f["counts"].is_object(), "{f}");
    let value_rows: Vec<(String, i64)> =
        sqlx::query_as("SELECT text, slot FROM run_failure_field_values WHERE run_id = ?")
            .bind(&run_id)
            .fetch_all(&s.db)
            .await
            .unwrap();
    assert!(!value_rows.is_empty());
    assert!(
        value_rows.iter().any(|(t, slot)| t == "E1" && *slot == 0),
        "코드 칸(slot 0)에 E1이 저장돼야 한다: {} 행",
        value_rows.len()
    );
    let blobs: Vec<(Option<Vec<u8>>,)> =
        sqlx::query_as("SELECT failure_fields FROM run_metrics WHERE run_id = ?")
            .bind(&run_id)
            .fetch_all(&s.db)
            .await
            .unwrap();
    assert!(blobs.iter().any(|(b,)| b.is_some()));

    let report_text = serde_json::to_string(&report).unwrap();
    assert!(!report_text.contains(MARKER), "리포트에 표지 글자");
    assert!(
        value_rows.iter().all(|(t, _)| !t.contains(MARKER)),
        "값 표에 표지 글자"
    );
    let needle = MARKER.as_bytes();
    for (b,) in &blobs {
        if let Some(b) = b {
            assert!(
                !b.windows(needle.len()).any(|w| w == needle),
                "창 칸 바이트에 표지 글자"
            );
        }
    }
}
