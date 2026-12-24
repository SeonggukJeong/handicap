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
    async fn connect(env: &Env, worker_id: &str, applies_clock_offset: bool) -> HandWorker {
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
                applies_clock_offset,
                reports_through: false,
                accepts_setup_bundles: false,
                checks_body: false,
                decodes_charset: false,
                collects_failure_fields: false,
                runs_request_mix: false,
                applies_connection_mode: true,
                counts_connections: false,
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

    /// 다음 `Assignment`까지 읽는다(그 사이 Ping은 답하지 않고 버린다 — run을 알기 전 Ping은
    /// nonce 0 또는 유휴 사슬 1..=5뿐이다; run 사슬 6..=10은 run을 안 뒤에만).
    async fn next_assignment(&mut self) -> pb::RunAssignment {
        loop {
            match self.next(Duration::from_secs(5)).await {
                Some(ServerPayload::Assignment(a)) => return a,
                Some(ServerPayload::Ping(p)) => {
                    assert!(p.nonce <= 5, "run chain Ping before run {p:?}")
                }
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

    /// run 사슬 Ping에 답하는 손 부하기 시간 규칙: 20 ms 기다린 뒤 `recv = send = 답하는 순간 +
    /// shift_ms`(그래서 rtt는 늘 ≥ 20 — 즉시 답한 run 전 표본(rtt 0–1)보다 크다).
    async fn pong_run_chain(&self, nonce: u64, ping_sent_ms: i64, shift_ms: i64) {
        tokio::time::sleep(Duration::from_millis(20)).await;
        let now = store::now_ms() + shift_ms;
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

    /// `wait` 동안 사슬 Ping(nonce ≥ 1 — 유휴 1..=5·run 6..=10 모두)이 오지 않음을 확인한다.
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
    let mut w = HandWorker::connect(env, "clock-w1", false).await;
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
    // 옛 풀 부하기는 사슬마다 첫 Ping 하나씩(유휴 1·run 6)만 받는다.
    let mut w = HandWorker::connect(&env, "clock-w1", false).await;
    assert_eq!(w.next_ping().await.nonce, 0);
    w.old_pong(0).await;
    let p = w.next_ping().await;
    assert_eq!(p.nonce, 1);
    assert!(p.sent_ms > 0);
    w.old_pong(1).await;
    w.assert_no_chain_ping(Duration::from_millis(500)).await;
    let scenario_id = create_scenario(&env).await;
    let run_id = create_run(&env, &scenario_id).await;
    assert_eq!(w.next_assignment().await.run_id, run_id);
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

/// 유휴 풀 스트림은 수락 뒤 유휴 사슬(1..=5)을 한 번 돌리고 멈춘다 — run을 모르므로
/// `run_workers`에는 아무것도 쓰지 않는다.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn idle_pool_stream_runs_idle_chain_once() {
    let env = boot().await;
    let mut w = HandWorker::connect(&env, "clock-w1", true).await;
    let accept = w.next_ping().await;
    assert_eq!(accept.nonce, 0);
    w.pong(0, accept.sent_ms).await;
    for expected in 1..=5 {
        let p = w.next_ping().await;
        assert_eq!(p.nonce, expected);
        assert!(p.sent_ms > 0);
        w.pong(0, store::now_ms()).await;
        w.pong(p.nonce, p.sent_ms).await;
    }
    w.assert_no_chain_ping(Duration::from_secs(1)).await;
    drop(w);

    let mut w2 = HandWorker::connect(&env, "clock-w2", true).await;
    assert_eq!(w2.next_ping().await.nonce, 0);
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM run_workers")
        .fetch_one(&env.db)
        .await
        .unwrap();
    assert_eq!(n, 0);
}

/// 수락 뒤 유휴 사슬 1..=5에 모두 즉시 답하고(offset 0) run을 받는다.
async fn worker_with_idle_chain_and_run(
    env: &Env,
    applies_clock_offset: bool,
) -> (HandWorker, String, pb::RunAssignment) {
    let mut w = HandWorker::connect(env, "clock-w1", applies_clock_offset).await;
    let accept = w.next_ping().await;
    assert_eq!(accept.nonce, 0);
    w.pong(0, accept.sent_ms).await;
    for expected in 1..=5 {
        let p = w.next_ping().await;
        assert_eq!(p.nonce, expected);
        w.pong(p.nonce, p.sent_ms).await;
    }
    let scenario_id = create_scenario(env).await;
    let run_id = create_run(env, &scenario_id).await;
    let a = w.next_assignment().await;
    assert_eq!(a.run_id, run_id);
    (w, run_id, a)
}

/// run 사슬 6..=10에 손 부하기 시간 규칙(20 ms 기다림, 시계 +5000)으로 답한다.
async fn answer_run_chain(w: &mut HandWorker, shift_ms: i64) {
    for expected in 6..=10 {
        let p = w.next_ping().await;
        assert_eq!(p.nonce, expected);
        w.pong_run_chain(p.nonce, p.sent_ms, shift_ms).await;
    }
    w.assert_no_chain_ping(Duration::from_millis(500)).await;
}

async fn applied_col(env: &Env, run_id: &str) -> Option<i64> {
    sqlx::query_scalar(
        "SELECT clock_applied_ms FROM run_workers WHERE run_id = ? AND worker_id = 'clock-w1'",
    )
    .bind(run_id)
    .fetch_one(&env.db)
    .await
    .unwrap()
}

/// 유휴 사슬을 중간에 둔 채 run을 받으면 run 사슬 6..=10이 한 번씩 — 늦은 유휴 Pong은
/// run 사슬을 움직이지 않고, 사슬 Ping은 합계 10개를 넘지 않는다.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn idle_then_run_chain_total_at_most_ten() {
    let env = boot().await;
    let mut w = HandWorker::connect(&env, "clock-w1", true).await;
    let accept = w.next_ping().await;
    assert_eq!(accept.nonce, 0);
    w.pong(0, accept.sent_ms).await;
    let mut chain = Vec::new();
    let mut idle3 = None;
    for expected in 1..=3 {
        let p = w.next_ping().await;
        assert_eq!(p.nonce, expected);
        chain.push(p.nonce);
        if expected < 3 {
            w.pong(p.nonce, p.sent_ms).await;
        } else {
            idle3 = Some(p);
        }
    }
    let idle3 = idle3.unwrap();
    let scenario_id = create_scenario(&env).await;
    let run_id = create_run(&env, &scenario_id).await;
    assert_eq!(w.next_assignment().await.run_id, run_id);
    w.status(&run_id, Phase::Started).await;
    loop {
        let p = w.next_ping().await;
        if p.nonce == 0 {
            continue;
        }
        chain.push(p.nonce);
        w.pong(p.nonce, p.sent_ms).await;
        if p.nonce == 6 {
            // 아직 답하지 않았던 유휴 nonce 3의 늦은 Pong.
            w.pong(idle3.nonce, idle3.sent_ms).await;
        }
        if p.nonce == 10 {
            break;
        }
    }
    w.assert_no_chain_ping(Duration::from_secs(1)).await;
    let first_run = chain.iter().position(|n| *n == 6).expect("run chain");
    assert!(
        chain[first_run..].iter().all(|n| (6..=10).contains(n)),
        "{chain:?}"
    );
    for n in 6..=10 {
        assert_eq!(chain.iter().filter(|x| **x == n).count(), 1, "{chain:?}");
    }
    assert!(chain.len() <= 10, "{chain:?}");
    assert_eq!(chain, vec![1, 2, 3, 6, 7, 8, 9, 10]);
    w.status(&run_id, Phase::Completed).await;
    wait_completed(&env, &run_id).await;
}

/// 맞춘 스트림: 할당이 run 전 표본(offset 0)을 싣고 기록하며, 2a 열은 run을 안 뒤 표본
/// (run 사슬, 시계 +5000)만으로 써진다 — run 전 표본의 rtt가 더 작아도.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn corrected_stream_columns_use_post_run_samples_only() {
    let env = boot().await;
    let (mut w, run_id, a) = worker_with_idle_chain_and_run(&env, true).await;
    let sent = a.clock_offset_ms.expect("assignment carries clock offset");
    assert!((-50..=50).contains(&sent), "sent {sent}");
    w.status(&run_id, Phase::Started).await;
    answer_run_chain(&mut w, 5000).await;
    w.status(&run_id, Phase::Completed).await;
    wait_completed(&env, &run_id).await;
    let applied = applied_col(&env, &run_id).await.expect("clock_applied_ms");
    assert!((-50..=50).contains(&applied), "applied {applied}");
    let (offset, err) = clock_cols(&env, &run_id).await;
    let (offset, err) = (offset.expect("offset"), err.expect("err"));
    assert!((offset - 5000).abs() <= err, "offset {offset} err {err}");
}

/// 맞추지 않는 스트림(옛 부하기 능력): 할당에 값 없음·NULL, 2a 열은 2a 규칙(run을 안 순간
/// run 전 표본을 쓰고, rtt ≥ 20인 run 사슬 표본은 그것을 덮지 못함).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn uncorrected_stream_keeps_2a_columns() {
    let env = boot().await;
    let (mut w, run_id, a) = worker_with_idle_chain_and_run(&env, false).await;
    assert_eq!(a.clock_offset_ms, None);
    w.status(&run_id, Phase::Started).await;
    answer_run_chain(&mut w, 5000).await;
    w.status(&run_id, Phase::Completed).await;
    wait_completed(&env, &run_id).await;
    assert_eq!(applied_col(&env, &run_id).await, None);
    let (offset, _err) = clock_cols(&env, &run_id).await;
    let offset = offset.expect("offset");
    assert!((-50..=50).contains(&offset), "offset {offset}");
}
