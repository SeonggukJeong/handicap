//! 준비 스텝 공유를 진짜 부하기(`target/debug/worker`)로 끝까지 본다 (setup-share A, US1·US2·US4·US5).
//! 요청 수는 컨트롤러 상태가 아니라 응답기가 직접 센다 — 로그인마다 토큰·쿠키가 다르다
//! (`tok-<계정>-<n번째 로그인>`)라 본 요청이 어느 로그인의 것인지 응답기 기록만으로 가려진다.
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use handicap_controller::dispatcher::subprocess::SubprocessDispatcher;
use handicap_controller::grpc::coordinator::{CoordinatorService, CoordinatorState};
use handicap_controller::store::datasets;
use handicap_controller::{app, store};
use handicap_proto::v1::coordinator_server::CoordinatorServer;
use serde_json::{Value, json};
use sqlx::Row;
use tokio::net::TcpListener;
use tokio_stream::wrappers::TcpListenerStream;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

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
    db: store::Db,
    rest_base: String,
    http: reqwest::Client,
    _servers: [tokio::task::JoinHandle<()>; 2],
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
            db.clone(),
        )),
        ui_dir: None,
        settings: handicap_controller::settings::SettingsState::build(
            &std::collections::HashMap::new(),
            &[("worker_capacity_vus", 2000i64)],
        ),
        scheduler_tz: chrono_tz::UTC,
        monitor: handicap_controller::monitor::MonitorSupervisor::default(),
    });
    let rest_h = tokio::spawn(async move {
        axum::serve(rest, router).await.unwrap();
    });
    let grpc_h = tokio::spawn(async move {
        tonic::transport::Server::builder()
            .add_service(CoordinatorServer::new(CoordinatorService { state: coord }))
            .serve_with_incoming(TcpListenerStream::new(grpc))
            .await
            .unwrap();
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    Env {
        db,
        rest_base: format!("http://{rest_addr}"),
        http: reqwest::Client::new(),
        _servers: [rest_h, grpc_h],
    }
}

/// 본 요청 한 건의 기록.
#[derive(Debug, Clone)]
struct Main {
    auth: String,
    cookie: String,
    acct: String,
}

/// 로그인마다 다른 토큰·쿠키를 주는 응답기. `fail_user`로 온 로그인은 401.
struct Responder {
    server: MockServer,
    logins: Arc<AtomicUsize>,
    mains: Arc<Mutex<Vec<Main>>>,
}

impl Responder {
    async fn start(fail_user: Option<&'static str>) -> Responder {
        let server = MockServer::start().await;
        let logins = Arc::new(AtomicUsize::new(0));
        let mains = Arc::new(Mutex::new(Vec::new()));
        let counted = logins.clone();
        Mock::given(method("POST"))
            .and(path("/login"))
            .respond_with(move |req: &Request| {
                let n = counted.fetch_add(1, Ordering::SeqCst) + 1;
                let body: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
                let user = body["username"].as_str().unwrap_or("?").to_string();
                if Some(user.as_str()) == fail_user {
                    return ResponseTemplate::new(401);
                }
                let token = format!("tok-{user}-{n}");
                ResponseTemplate::new(200)
                    .insert_header("Set-Cookie", format!("sid={token}; Path=/"))
                    .set_body_json(json!({ "token": token }))
            })
            .mount(&server)
            .await;
        let seen = mains.clone();
        Mock::given(method("GET"))
            .and(path("/me"))
            .respond_with(move |req: &Request| {
                let h = |k: &str| {
                    req.headers
                        .get(k)
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("")
                        .to_string()
                };
                seen.lock().unwrap().push(Main {
                    auth: h("authorization"),
                    cookie: h("cookie"),
                    acct: h("x-acct"),
                });
                ResponseTemplate::new(200).set_delay(Duration::from_millis(100))
            })
            .mount(&server)
            .await;
        Responder {
            server,
            logins,
            mains,
        }
    }

    fn logins(&self) -> usize {
        self.logins.load(Ordering::SeqCst)
    }

    fn mains(&self) -> Vec<Main> {
        self.mains.lock().unwrap().clone()
    }

    /// 본 요청에 나온 서로 다른 토큰.
    fn distinct_tokens(&self) -> usize {
        let mut t: Vec<String> = self.mains().into_iter().map(|m| m.auth).collect();
        t.sort();
        t.dedup();
        t.len()
    }
}

/// `with_vars`면 계정 값을 시나리오 변수로 둔다(데이터셋 없는 `once` 시험용).
async fn create_scenario(env: &Env, r: &Responder, with_vars: bool) -> String {
    let base = r.server.uri();
    let vars = if with_vars {
        "variables:\n  username: \"u0\"\n  account_no: \"acct-0\"\n"
    } else {
        ""
    };
    let yaml = format!(
        r#"version: 1
name: shared-e2e
{vars}setup:
  steps:
    - {{ id: "01HX0000000000000000000001", name: login, type: http, request: {{ method: POST, url: "{base}/login", body: {{ json: {{ username: "{{{{username}}}}" }} }} }}, assert: [{{ status: 200 }}], extract: [{{ var: token, from: body, path: "$.token" }}] }}
steps:
  - {{ id: "01HX0000000000000000000002", name: me, type: http, request: {{ method: GET, url: "{base}/me", headers: {{ Authorization: "Bearer {{{{token}}}}", X-Acct: "{{{{account_no}}}}" }} }}, assert: [{{ status: 200 }}] }}
"#
    );
    let v: Value = env
        .http
        .post(format!("{}/api/scenarios", env.rest_base))
        .json(&json!({ "yaml": yaml }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    v["id"].as_str().expect("scenario id").to_string()
}

async fn accounts(env: &Env, n: usize) -> String {
    let rows: Vec<Vec<String>> = (0..n)
        .map(|i| vec![format!("u{i}"), format!("acct-{i}")])
        .collect();
    datasets::insert(
        &env.db,
        "accounts",
        &["username".to_string(), "account_no".to_string()],
        &rows,
        0,
    )
    .await
    .unwrap()
}

fn bindings(dataset: &str) -> Value {
    let col = |v: &str| json!({ "kind": "column", "var": v, "column": v });
    json!([{
        "dataset_id": dataset,
        "policy": "unique",
        "mappings": [col("username"), col("account_no")],
    }])
}

async fn create_run(env: &Env, sid: &str, profile: Value) -> String {
    let resp = env
        .http
        .post(format!("{}/api/runs", env.rest_base))
        .json(&json!({ "scenario_id": sid, "profile": profile, "env": {} }))
        .send()
        .await
        .unwrap();
    let status = resp.status();
    let body: Value = resp.json().await.unwrap();
    assert!(status.is_success(), "POST /api/runs {status}: {body}");
    body["id"].as_str().unwrap().to_string()
}

async fn run_json(env: &Env, run: &str) -> Value {
    env.http
        .get(format!("{}/api/runs/{run}", env.rest_base))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap()
}

/// 끝난 상태(completed·failed·aborted)가 될 때까지 기다려 그 run을 돌려준다.
async fn wait_terminal(env: &Env, run: &str) -> Value {
    let deadline = std::time::Instant::now() + Duration::from_secs(90);
    loop {
        let v = run_json(env, run).await;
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
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

/// 본 요청의 토큰(`tok-u<i>-<n>`)·쿠키가 한 로그인의 것인지 보고, `expect_acct`가 참이면 계정 칸
/// (`X-Acct`)도 토큰의 계정과 같은 행인지 본다.
fn assert_paired(m: &Main, expect_acct: bool) {
    let token = m
        .auth
        .strip_prefix("Bearer ")
        .unwrap_or_else(|| panic!("no bearer: {m:?}"));
    let user = token
        .strip_prefix("tok-u")
        .and_then(|r| r.split('-').next())
        .unwrap_or_else(|| panic!("bad token: {m:?}"));
    assert!(
        m.cookie.split("; ").any(|c| c == format!("sid={token}")),
        "cookie does not belong to the token: {m:?}"
    );
    if expect_acct {
        assert_eq!(m.acct, format!("acct-{user}"), "account mismatch: {m:?}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn us1_once_open_loop() {
    let env = boot().await;
    let r = Responder::start(None).await;
    let sid = create_scenario(&env, &r, true).await;
    let run = create_run(
        &env,
        &sid,
        json!({ "target_rps": 100, "max_in_flight": 50, "duration_seconds": 2, "setup_share": "once" }),
    )
    .await;
    let v = wait_terminal(&env, &run).await;
    assert_eq!(v["status"], "completed", "{v}");

    assert_eq!(r.logins(), 1, "로그인은 한 번만 나간다");
    let mains = r.mains();
    assert!(mains.len() >= 20, "본 요청이 너무 적다: {}", mains.len());
    for m in &mains {
        assert_paired(m, true);
        assert_eq!(m.auth, "Bearer tok-u0-1", "{m:?}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn us2_per_row_two_workers() {
    let env = boot().await;
    let r = Responder::start(None).await;
    let sid = create_scenario(&env, &r, false).await;
    let ds = accounts(&env, 5).await;
    let started = std::time::Instant::now();
    let run = create_run(
        &env,
        &sid,
        json!({
            "target_rps": 100, "max_in_flight": 20, "worker_count": 2, "duration_seconds": 4,
            "setup_share": "per_row", "data_bindings": bindings(&ds),
        }),
    )
    .await;
    let v = wait_terminal(&env, &run).await;
    assert_eq!(v["status"], "completed", "{v}");
    assert!(
        started.elapsed() >= Duration::from_secs(4),
        "run이 정한 시간보다 일찍 끝났다: {:?}",
        started.elapsed()
    );

    assert_eq!(r.logins(), 5, "행마다 한 번, 부하기 수와 무관");
    let mains = r.mains();
    assert!(mains.len() >= 20, "본 요청이 너무 적다: {}", mains.len());
    for m in &mains {
        assert_paired(m, true);
    }
    // 슬롯 20개가 모두 차례로 쓰이므로(빈 슬롯 큐는 먼저 반납된 것부터 내준다) 벌 다섯이 모두 쓰인다.
    let mut per_account = std::collections::BTreeMap::<String, usize>::new();
    for m in &mains {
        *per_account.entry(m.acct.clone()).or_default() += 1;
    }
    eprintln!("us2 main requests per account: {per_account:?}");
    let expected: Vec<String> = (0..5).map(|i| format!("acct-{i}")).collect();
    assert_eq!(
        per_account.keys().cloned().collect::<Vec<_>>(),
        expected,
        "본 요청에 나온 계정이 데이터셋의 다섯 계정과 다르다"
    );
    // 두 부하기가 모두 본 스텝 요청을 보냈다는 증거: 본 스텝의 지표 행이 부하기마다 있다.
    let per_worker: Vec<(String, i64)> = sqlx::query(
        "SELECT worker_id, SUM(count) AS n FROM run_metrics \
         WHERE run_id = ? AND step_id = '01HX0000000000000000000002' GROUP BY worker_id",
    )
    .bind(&run)
    .fetch_all(&env.db)
    .await
    .unwrap()
    .iter()
    .map(|row| (row.get("worker_id"), row.get("n")))
    .collect();
    eprintln!("us2 main requests per worker: {per_worker:?}");
    assert_eq!(
        per_worker.len(),
        2,
        "부하기마다 본 요청 지표가 있어야 한다: {per_worker:?}"
    );
    for (w, n) in &per_worker {
        assert!(*n > 0, "{w}가 본 요청을 보내지 않았다");
    }
    let workers: i64 = sqlx::query("SELECT COUNT(*) AS n FROM run_workers WHERE run_id = ?")
        .bind(&run)
        .fetch_one(&env.db)
        .await
        .unwrap()
        .get("n");
    assert_eq!(workers, 2, "부하기 두 대가 일했다");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn us4_failed_setup_sends_nothing() {
    let env = boot().await;
    let r = Responder::start(Some("u3")).await;
    let sid = create_scenario(&env, &r, false).await;
    let ds = accounts(&env, 5).await;
    let run = create_run(
        &env,
        &sid,
        json!({
            "target_rps": 20, "max_in_flight": 20, "duration_seconds": 3,
            "setup_share": "per_row", "data_bindings": bindings(&ds),
        }),
    )
    .await;
    let v = wait_terminal(&env, &run).await;
    assert_eq!(v["status"], "failed", "{v}");
    assert_eq!(
        v["message"],
        "준비 스텝에 실패해 부하를 시작하지 않았습니다. 5번 중 4번째 실행, 「login」 스텝: 상태 코드 검증 실패 (401)"
    );
    // 늦게 도착하는 요청이 없는지 잠깐 더 본다.
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(r.mains().len(), 0, "본 요청이 하나도 나가지 않는다");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn us5_default_is_unchanged() {
    let env = boot().await;
    let r = Responder::start(None).await;
    let sid = create_scenario(&env, &r, true).await;
    let run = create_run(
        &env,
        &sid,
        json!({ "target_rps": 100, "max_in_flight": 20, "duration_seconds": 3 }),
    )
    .await;
    let v = wait_terminal(&env, &run).await;
    assert_eq!(v["status"], "completed", "{v}");

    let tokens = r.distinct_tokens();
    assert!(tokens > 1, "슬롯이 하나뿐이면 시험이 못 가른다: {tokens}");
    assert_eq!(r.logins(), tokens, "로그인은 쓰인 슬롯마다 한 건");
    for m in r.mains() {
        assert_paired(&m, true);
    }

    let ids: Vec<String> = sqlx::query("SELECT DISTINCT worker_id FROM run_section_step_metrics WHERE run_id = ? AND section = 'setup'")
        .bind(&run)
        .fetch_all(&env.db)
        .await
        .unwrap()
        .iter()
        .map(|row| row.get("worker_id"))
        .collect();
    let members: Vec<String> = sqlx::query("SELECT worker_id FROM run_workers WHERE run_id = ?")
        .bind(&run)
        .fetch_all(&env.db)
        .await
        .unwrap()
        .iter()
        .map(|row| row.get("worker_id"))
        .collect();
    assert_eq!(ids.len(), 1, "준비 통계가 있다: {ids:?}");
    assert!(members.contains(&ids[0]), "{ids:?} vs {members:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn closed_and_curve_share_too() {
    let env = boot().await;
    let r = Responder::start(None).await;
    let sid = create_scenario(&env, &r, true).await;

    let run = create_run(
        &env,
        &sid,
        json!({ "vus": 10, "duration_seconds": 2, "setup_share": "once" }),
    )
    .await;
    let v = wait_terminal(&env, &run).await;
    assert_eq!(v["status"], "completed", "{v}");
    assert_eq!(r.logins(), 1, "고정 VU");
    assert!(r.mains().len() >= 10, "{}", r.mains().len());
    for m in r.mains() {
        assert_paired(&m, true);
    }

    let run = create_run(
        &env,
        &sid,
        json!({ "vu_stages": [{ "target": 10, "duration_seconds": 2 }], "setup_share": "once" }),
    )
    .await;
    let v = wait_terminal(&env, &run).await;
    assert_eq!(v["status"], "completed", "{v}");
    assert_eq!(r.logins(), 2, "VU 곡선도 한 번(앞 run의 1건 포함)");
    let all = r.mains();
    let curve = all.iter().filter(|m| m.auth == "Bearer tok-u0-2").count();
    assert!(curve >= 5, "곡선 run의 본 요청이 너무 적다: {curve}");
    for m in &all {
        assert_paired(m, true);
        assert!(
            m.auth == "Bearer tok-u0-1" || m.auth == "Bearer tok-u0-2",
            "{m:?}"
        );
    }
}
