//! 스트림 처리기의 부하기 시계 재기(usage-fixes 2a, ADR-0069): 손으로 만든 풀 부하기
//! 스트림에서 Pong을 답하고 `run_workers`의 두 열을 본다. 하니스는 `pool_e2e.rs`와 같다
//! (`NoopDispatcher` 풀 모드 컨트롤러 + 토큰).
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use handicap_controller::dispatcher::NoopDispatcher;
use handicap_controller::grpc::coordinator::{CoordinatorService, CoordinatorState};
use handicap_controller::{app, store};
use handicap_proto::v1 as pb;
use handicap_proto::v1::coordinator_client::CoordinatorClient;
use handicap_proto::v1::coordinator_server::CoordinatorServer;
use handicap_proto::v1::run_status::Phase;
use handicap_proto::v1::server_message::Payload as ServerPayload;
use handicap_proto::v1::worker_message::Payload as WorkerPayload;
use handicap_proto::v1::{ServerMessage, WorkerMessage};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio_stream::wrappers::{ReceiverStream, TcpListenerStream};

const TOKEN: &str = "SECRET";

async fn bind_local() -> (TcpListener, SocketAddr) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    (listener, addr)
}

struct Env {
    db: store::Db,
    rest_base: String,
    grpc_addr: SocketAddr,
    http: reqwest::Client,
    _dir: tempfile::TempDir,
}

async fn boot() -> Env {
    let dir = tempfile::tempdir().unwrap();
    let url = format!("sqlite://{}", dir.path().join("c.db").display());
    let db = store::connect(&url).await.unwrap();
    let coord = CoordinatorState::new(db.clone());
    coord.set_pool_mode(true);
    coord.set_worker_token(Some(TOKEN.into()));

    let (rest_listener, rest_addr) = bind_local().await;
    let (grpc_listener, grpc_addr) = bind_local().await;
    let app = app::router(app::AppState {
        db: db.clone(),
        coord: coord.clone(),
        dispatcher: Arc::new(NoopDispatcher),
        ui_dir: None,
        settings: handicap_controller::settings::SettingsState::build(
            &std::collections::HashMap::new(),
            &[("worker_capacity_vus", 2000i64)],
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
    Env {
        db,
        rest_base: format!("http://{rest_addr}"),
        grpc_addr,
        http: reqwest::Client::new(),
        _dir: dir,
    }
}

/// 손 부하기: Register 뒤 받은 메시지를 하나씩 꺼내고 Pong·RunStatus를 보낸다.
struct HandWorker {
    tx: tokio::sync::mpsc::Sender<WorkerMessage>,
    inbound: tonic::Streaming<ServerMessage>,
}

impl HandWorker {
    async fn connect(env: &Env, worker_id: &str) -> HandWorker {
        let mut client = CoordinatorClient::connect(format!("http://{}", env.grpc_addr))
            .await
            .expect("connect");
        let (tx, rx) = tokio::sync::mpsc::channel(16);
        tx.send(WorkerMessage {
            payload: Some(WorkerPayload::Register(pb::Register {
                worker_id: worker_id.into(),
                run_id: String::new(),
                capacity_vus: 10,
                hostname: "h".into(),
                stable_id: false,
                token: TOKEN.into(),
                records_body: false,
                reports_health: false,
                applies_clock_offset: false,
            })),
        })
        .await
        .unwrap();
        let inbound = client
            .channel(ReceiverStream::new(rx))
            .await
            .expect("channel")
            .into_inner();
        HandWorker { tx, inbound }
    }

    /// 다음 서버 메시지. `wait` 안에 오지 않으면 `None`.
    async fn next(&mut self, wait: Duration) -> Option<ServerPayload> {
        match tokio::time::timeout(wait, self.inbound.message()).await {
            Ok(r) => r.expect("stream error").and_then(|m| m.payload),
            Err(_) => None,
        }
    }

    async fn next_ping(&mut self) -> pb::Ping {
        loop {
            match self.next(Duration::from_secs(5)).await {
                Some(ServerPayload::Ping(p)) => return p,
                Some(_) => continue,
                None => panic!("no Ping within 5s"),
            }
        }
    }

    /// 다음 `Assignment`까지 읽는다(그 사이 Ping은 버린다 — 이 테스트는 사슬이 run을 안 뒤에만
    /// 시작하므로(run 사슬 nonce 6..=10) Assignment 전 Ping은 nonce 0뿐이다).
    async fn next_assignment(&mut self) -> pb::RunAssignment {
        loop {
            match self.next(Duration::from_secs(5)).await {
                Some(ServerPayload::Assignment(a)) => return a,
                Some(ServerPayload::Ping(p)) => assert_eq!(p.nonce, 0, "chain Ping before run"),
                Some(other) => panic!("unexpected before Assignment: {other:?}"),
                None => panic!("no Assignment within 5s"),
            }
        }
    }

    async fn send(&self, payload: WorkerPayload) {
        self.tx
            .send(WorkerMessage {
                payload: Some(payload),
            })
            .await
            .unwrap();
    }

    /// 시각 있는 Pong(이 테스트 프로세스의 벽시계).
    async fn pong(&self, nonce: u64, ping_sent_ms: i64) {
        let now = store::now_ms();
        self.send(WorkerPayload::Pong(pb::Pong {
            nonce,
            ping_sent_ms,
            recv_ms: now,
            send_ms: now,
        }))
        .await;
    }

    /// 옛 부하기의 Pong(시각 칸 0).
    async fn old_pong(&self, nonce: u64) {
        self.send(WorkerPayload::Pong(pb::Pong {
            nonce,
            ping_sent_ms: 0,
            recv_ms: 0,
            send_ms: 0,
        }))
        .await;
    }

    async fn status(&self, run_id: &str, phase: Phase) {
        self.send(WorkerPayload::RunStatus(pb::RunStatus {
            run_id: run_id.into(),
            phase: phase as i32,
            message: String::new(),
        }))
        .await;
    }

    /// `wait` 동안 사슬 Ping(nonce ≥ 1, run 사슬은 6..=10)이 오지 않음을 확인한다.
    async fn assert_no_chain_ping(&mut self, wait: Duration) {
        let deadline = tokio::time::Instant::now() + wait;
        loop {
            let left = deadline.saturating_duration_since(tokio::time::Instant::now());
            if left.is_zero() {
                return;
            }
            match self.next(left).await {
                Some(ServerPayload::Ping(p)) => {
                    assert_eq!(p.nonce, 0, "unexpected chain Ping {p:?}")
                }
                Some(other) => panic!("unexpected message {other:?}"),
                None => return,
            }
        }
    }
}

async fn create_scenario(env: &Env) -> String {
    let yaml = "version: 1\nname: clock\nsteps:\n  - id: \"01HX0000000000000000000031\"\n    \
                name: hit\n    type: http\n    request:\n      method: GET\n      \
                url: \"http://127.0.0.1:1/hit\"\n";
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
    v["id"].as_str().unwrap().to_string()
}

async fn create_run(env: &Env, scenario_id: &str) -> String {
    let resp = env
        .http
        .post(format!("{}/api/runs", env.rest_base))
        .json(&json!({
            "scenario_id": scenario_id,
            "profile": { "vus": 1, "duration_seconds": 1 },
            "env": {}
        }))
        .send()
        .await
        .unwrap();
    let status = resp.status();
    let body: Value = resp.json().await.unwrap();
    assert!(
        status.is_success(),
        "POST /api/runs failed {status}: {body}"
    );
    body["id"].as_str().unwrap().to_string()
}

/// 손 부하기를 풀에 넣고(수락 Ping에 `accept`로 답함) run을 만들어 Assignment까지 받는다.
async fn worker_with_run(env: &Env, accept_timed: bool) -> (HandWorker, String /* run_id */) {
    let mut w = HandWorker::connect(env, "clock-w1").await;
    let accept = w.next_ping().await;
    assert_eq!(accept.nonce, 0);
    if accept_timed {
        w.pong(0, accept.sent_ms).await;
    } else {
        w.old_pong(0).await;
    }
    let scenario_id = create_scenario(env).await;
    let run_id = create_run(env, &scenario_id).await;
    let a = w.next_assignment().await;
    assert_eq!(a.run_id, run_id);
    (w, run_id)
}

async fn wait_completed(env: &Env, run_id: &str) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let status: Option<String> = sqlx::query_scalar("SELECT status FROM runs WHERE id = ?")
            .bind(run_id)
            .fetch_optional(&env.db)
            .await
            .unwrap();
        if status.as_deref() == Some("completed") {
            return;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "run {run_id} not completed within 5s (status {status:?})"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

async fn clock_cols(env: &Env, run_id: &str) -> (Option<i64>, Option<i64>) {
    sqlx::query_as(
        "SELECT clock_offset_ms, clock_error_ms FROM run_workers \
         WHERE run_id = ? AND worker_id = 'clock-w1'",
    )
    .bind(run_id)
    .fetch_one(&env.db)
    .await
    .unwrap()
}

/// `run_known`이 `record_phase` 앞에서 써야 run이 `completed`로 바뀌는 순간 값이 이미 있다.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn runstatus_writes_clock_before_completed() {
    let env = boot().await;
    let (w, run_id) = worker_with_run(&env, true).await;
    sqlx::query("CREATE TABLE probe(v INTEGER)")
        .execute(&env.db)
        .await
        .unwrap();
    sqlx::query(
        "CREATE TRIGGER probe_t AFTER UPDATE OF status ON runs \
         WHEN NEW.status='completed' BEGIN \
         INSERT INTO probe SELECT clock_offset_ms FROM run_workers WHERE run_id=NEW.id; END",
    )
    .execute(&env.db)
    .await
    .unwrap();

    w.status(&run_id, Phase::Completed).await;
    wait_completed(&env, &run_id).await;

    let rows: Vec<(Option<i64>,)> = sqlx::query_as("SELECT v FROM probe")
        .fetch_all(&env.db)
        .await
        .unwrap();
    assert_eq!(rows.len(), 1, "probe rows {rows:?}");
    assert!(rows[0].0.is_some(), "clock not written before completed");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn old_pong_leaves_null_and_stops_chain() {
    let env = boot().await;
    let (mut w, run_id) = worker_with_run(&env, false).await;
    w.status(&run_id, Phase::Started).await;
    let p = w.next_ping().await;
    assert_eq!(p.nonce, 6);
    assert!(p.sent_ms > 0);
    w.old_pong(6).await;
    w.assert_no_chain_ping(Duration::from_secs(1)).await;
    w.status(&run_id, Phase::Completed).await;
    wait_completed(&env, &run_id).await;
    assert_eq!(clock_cols(&env, &run_id).await, (None, None));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn chain_sends_exactly_five_with_heartbeat_pongs_mixed() {
    let env = boot().await;
    let (mut w, run_id) = worker_with_run(&env, true).await;
    w.status(&run_id, Phase::Started).await;
    let mut nonces = Vec::new();
    for _ in 0..5 {
        let p = w.next_ping().await;
        assert!(p.sent_ms > 0);
        // 요청 없는 심장박동 Pong을 하나 끼운다 — 사슬을 움직이면 안 된다.
        w.pong(0, store::now_ms()).await;
        w.pong(p.nonce, p.sent_ms).await;
        nonces.push(p.nonce);
    }
    assert_eq!(nonces, vec![6, 7, 8, 9, 10]);
    w.assert_no_chain_ping(Duration::from_secs(1)).await;
    w.status(&run_id, Phase::Completed).await;
    wait_completed(&env, &run_id).await;
    let (offset, err) = clock_cols(&env, &run_id).await;
    let (offset, err) = (offset.expect("offset"), err.expect("err"));
    assert!(offset.abs() <= err, "offset {offset} err {err}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn empty_run_id_does_not_lock_measurement() {
    let env = boot().await;
    let (w, run_id) = worker_with_run(&env, true).await;
    w.status("", Phase::Started).await;
    w.status(&run_id, Phase::Completed).await;
    wait_completed(&env, &run_id).await;
    let (offset, err) = clock_cols(&env, &run_id).await;
    assert!(offset.is_some() && err.is_some(), "{offset:?} {err:?}");
}

/// run을 모르는 유휴 풀 스트림에서는 사슬 Ping(nonce ≥ 1)이 시작되지 않는다.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn idle_pool_stream_with_pongs_starts_no_chain() {
    let env = boot().await;
    let mut w = HandWorker::connect(&env, "clock-w1").await;
    let accept = w.next_ping().await;
    assert_eq!(accept.nonce, 0);
    w.pong(0, accept.sent_ms).await;
    for _ in 0..3 {
        w.pong(0, store::now_ms()).await;
    }
    w.assert_no_chain_ping(Duration::from_secs(1)).await;
    drop(w);

    let mut w2 = HandWorker::connect(&env, "clock-w2").await;
    assert_eq!(w2.next_ping().await.nonce, 0);
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM run_workers")
        .fetch_one(&env.db)
        .await
        .unwrap();
    assert_eq!(n, 0);
}
