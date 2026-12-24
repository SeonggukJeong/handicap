//! 손으로 만든 부하기 스트림 시험의 공용 하니스(usage-fixes 2c). `live_edge_stream_test.rs`가
//! 만들었고, 같은 모양이 필요한 시험 파일은 `mod common;`으로 가져다 쓴다.
//! `clock_offset_stream_test.rs`의 `boot`/`HandWorker`와 같은 뼈대 — 다른 점은 Ping에 알아서
//! 답하는 읽기 태스크(할당·Ping 번호를 따로 보관)와 풀·로컬·일반 세 모드, `CoordinatorState` 반환.
#![allow(dead_code)]

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use handicap_controller::dispatcher::subprocess::SubprocessDispatcher;
use handicap_controller::dispatcher::{NoopDispatcher, SharedDispatcher};
use handicap_controller::grpc::coordinator::{CoordinatorService, CoordinatorState};
use handicap_controller::{app, store};
use handicap_proto::v1 as pb;
use handicap_proto::v1::WorkerMessage;
use handicap_proto::v1::coordinator_client::CoordinatorClient;
use handicap_proto::v1::coordinator_server::CoordinatorServer;
use handicap_proto::v1::server_message::Payload as ServerPayload;
use handicap_proto::v1::worker_message::Payload as WorkerPayload;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio_stream::wrappers::{ReceiverStream, TcpListenerStream};

pub const TOKEN: &str = "SECRET";

/// 컨트롤러가 부하기를 맞는 방식.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// 풀 모드 + `NoopDispatcher`.
    Pool,
    /// 풀 아님 + `workers_local() == true`인 dispatcher(`/usr/bin/true`를 띄우고 곧 끝남).
    Local,
    /// 풀 아님 + `NoopDispatcher`(`workers_local() == false`).
    Plain,
}

pub struct Env {
    pub db: store::Db,
    pub coord: CoordinatorState,
    pub rest_base: String,
    pub grpc_addr: SocketAddr,
    pub http: reqwest::Client,
    _dir: tempfile::TempDir,
}

async fn bind_local() -> (TcpListener, SocketAddr) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    (listener, addr)
}

pub async fn boot(mode: Mode) -> Env {
    let dir = tempfile::tempdir().unwrap();
    let url = format!("sqlite://{}", dir.path().join("c.db").display());
    let db = store::connect(&url).await.unwrap();
    let coord = CoordinatorState::new(db.clone());
    coord.set_pool_mode(mode == Mode::Pool);
    coord.set_worker_token(Some(TOKEN.into()));

    let (rest_listener, rest_addr) = bind_local().await;
    let (grpc_listener, grpc_addr) = bind_local().await;
    let dispatcher: SharedDispatcher = match mode {
        Mode::Local => Arc::new(SubprocessDispatcher::new(
            "/usr/bin/true".into(),
            grpc_addr,
            db.clone(),
        )),
        Mode::Pool | Mode::Plain => Arc::new(NoopDispatcher),
    };
    coord.set_dispatcher(dispatcher.clone());
    let app = app::router(app::AppState {
        db: db.clone(),
        coord: coord.clone(),
        dispatcher,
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
    let service_state = coord.clone();
    tokio::spawn(async move {
        tonic::transport::Server::builder()
            .add_service(CoordinatorServer::new(CoordinatorService {
                state: service_state,
            }))
            .serve_with_incoming(TcpListenerStream::new(grpc_listener))
            .await
            .unwrap();
    });
    Env {
        db,
        coord,
        rest_base: format!("http://{rest_addr}"),
        grpc_addr,
        http: reqwest::Client::new(),
        _dir: dir,
    }
}

/// `Register`에 실을 능력(나머지는 지금 버전 부하기와 같다).
#[derive(Clone, Copy, Debug)]
pub struct Caps {
    pub applies_clock_offset: bool,
    pub reports_through: bool,
    pub accepts_setup_bundles: bool,
    pub checks_body: bool,
    pub decodes_charset: bool,
    pub collects_failure_fields: bool,
    pub runs_request_mix: bool,
    pub applies_connection_mode: bool,
    pub counts_connections: bool,
}

impl Caps {
    pub const CURRENT: Caps = Caps {
        applies_clock_offset: true,
        reports_through: true,
        accepts_setup_bundles: true,
        checks_body: true,
        decodes_charset: true,
        collects_failure_fields: true,
        runs_request_mix: true,
        applies_connection_mode: true,
        counts_connections: true,
    };
}

/// 손 부하기. 읽기 태스크가 서버 메시지를 읽으며 `answer_pings`면 모든 Ping에 바로 답하고
/// (`recv = send = 답하는 순간`), `Assignment`는 `assignments`로 넘긴다.
pub struct HandWorker {
    pub worker_id: String,
    tx: mpsc::Sender<WorkerMessage>,
    pub assignments: mpsc::UnboundedReceiver<pb::RunAssignment>,
    /// 받은 준비 결과 벌(받은 순서). 값이 든 prost 타입이라 `Debug`로 찍지 말 것.
    pub bundles: mpsc::UnboundedReceiver<pb::SetupBundle>,
    /// 받은 `Abort`의 run id.
    pub aborts: mpsc::UnboundedReceiver<String>,
    /// 받은 `Abort`의 사유.
    pub abort_reasons: mpsc::UnboundedReceiver<String>,
    max_nonce: Arc<AtomicU64>,
    reader: tokio::task::JoinHandle<()>,
}

impl Drop for HandWorker {
    fn drop(&mut self) {
        self.reader.abort();
    }
}

impl HandWorker {
    /// `run_id`가 빈 글자면 풀 부하기, 아니면 그 run에 등록하는 run마다 띄운 부하기.
    pub async fn connect(
        env: &Env,
        worker_id: &str,
        run_id: &str,
        hostname: &str,
        caps: Caps,
        answer_pings: bool,
    ) -> HandWorker {
        let mut client = CoordinatorClient::connect(format!("http://{}", env.grpc_addr))
            .await
            .expect("connect");
        let (tx, rx) = mpsc::channel(64);
        tx.send(WorkerMessage {
            payload: Some(WorkerPayload::Register(pb::Register {
                worker_id: worker_id.into(),
                run_id: run_id.into(),
                capacity_vus: 10,
                hostname: hostname.into(),
                stable_id: false,
                token: TOKEN.into(),
                records_body: true,
                reports_health: true,
                applies_clock_offset: caps.applies_clock_offset,
                reports_through: caps.reports_through,
                accepts_setup_bundles: caps.accepts_setup_bundles,
                checks_body: caps.checks_body,
                decodes_charset: caps.decodes_charset,
                collects_failure_fields: caps.collects_failure_fields,
                runs_request_mix: caps.runs_request_mix,
                applies_connection_mode: caps.applies_connection_mode,
                counts_connections: caps.counts_connections,
            })),
        })
        .await
        .unwrap();
        let mut inbound = client
            .channel(ReceiverStream::new(rx))
            .await
            .expect("channel")
            .into_inner();
        let (a_tx, assignments) = mpsc::unbounded_channel();
        let (b_tx, bundles) = mpsc::unbounded_channel();
        let (abort_tx, aborts) = mpsc::unbounded_channel();
        let (reason_tx, abort_reasons) = mpsc::unbounded_channel();
        let max_nonce = Arc::new(AtomicU64::new(0));
        let reader = {
            let tx = tx.clone();
            let max_nonce = max_nonce.clone();
            tokio::spawn(async move {
                while let Ok(Some(m)) = inbound.message().await {
                    match m.payload {
                        Some(ServerPayload::Ping(p)) => {
                            max_nonce.fetch_max(p.nonce, Ordering::SeqCst);
                            if answer_pings {
                                let now = store::now_ms();
                                let _ = tx
                                    .send(WorkerMessage {
                                        payload: Some(WorkerPayload::Pong(pb::Pong {
                                            nonce: p.nonce,
                                            ping_sent_ms: p.sent_ms,
                                            recv_ms: now,
                                            send_ms: now,
                                        })),
                                    })
                                    .await;
                            }
                        }
                        Some(ServerPayload::Assignment(a)) => {
                            let _ = a_tx.send(a);
                        }
                        Some(ServerPayload::SetupBundleBatch(batch)) => {
                            for b in batch.bundles {
                                let _ = b_tx.send(b);
                            }
                        }
                        Some(ServerPayload::Abort(a)) => {
                            let _ = reason_tx.send(a.reason);
                            let _ = abort_tx.send(a.run_id);
                        }
                        _ => {}
                    }
                }
            })
        };
        HandWorker {
            worker_id: worker_id.into(),
            tx,
            assignments,
            bundles,
            aborts,
            abort_reasons,
            max_nonce,
            reader,
        }
    }

    /// 가장 큰 Ping 번호(수락 0, 유휴 사슬 1..=5, run 사슬 6..=10).
    pub fn max_nonce(&self) -> u64 {
        self.max_nonce.load(Ordering::SeqCst)
    }

    /// 유휴 사슬(번호 5까지)이 끝나고 마지막 Pong이 처리될 때까지 기다린다.
    pub async fn wait_idle_chain(&self) {
        poll(Duration::from_secs(5), || async {
            (self.max_nonce() >= 5).then_some(())
        })
        .await;
        tokio::time::sleep(Duration::from_millis(150)).await;
    }

    /// 다음 `Assignment`(최대 5초).
    pub async fn next_assignment(&mut self) -> pb::RunAssignment {
        tokio::time::timeout(Duration::from_secs(5), self.assignments.recv())
            .await
            .expect("no Assignment within 5s")
            .expect("stream closed")
    }

    pub async fn send(&self, payload: WorkerPayload) {
        self.tx
            .send(WorkerMessage {
                payload: Some(payload),
            })
            .await
            .unwrap();
    }

    /// 이 부하기의 이름으로 「`second`까지 보냈음」.
    pub async fn through(&self, run_id: &str, second: i64) {
        self.through_as(&self.worker_id, run_id, second).await;
    }

    /// 다른 이름·다른 run을 달아 보낸다(거절돼야 하는 신호를 만들 때).
    pub async fn through_as(&self, worker_id: &str, run_id: &str, second: i64) {
        self.send(WorkerPayload::ReportedThrough(pb::ReportedThrough {
            run_id: run_id.into(),
            worker_id: worker_id.into(),
            through_second: second,
        }))
        .await;
    }

    /// 이 부하기의 이름으로 초별 새 연결 수 `(ts_second, opened)`.
    pub async fn connections(&self, run_id: &str, seconds: &[(i64, u64)]) {
        self.send(WorkerPayload::ConnectionSeconds(pb::ConnectionSeconds {
            run_id: run_id.into(),
            worker_id: self.worker_id.clone(),
            seconds: seconds
                .iter()
                .map(|&(ts_second, opened)| pb::ConnectionSecond { ts_second, opened })
                .collect(),
        }))
        .await;
    }

    /// 첫 상태 메시지 — 호스트 이름이 `run_workers`에 적힌다.
    pub async fn health(&self, run_id: &str, hostname: &str) {
        self.send(WorkerPayload::Health(pb::WorkerHealth {
            run_id: run_id.into(),
            worker_id: self.worker_id.clone(),
            hostname: hostname.into(),
            cpu_count: 4,
            total_mem_bytes: 1 << 30,
            seconds: vec![],
        }))
        .await;
    }

    /// 이 부하기의 이름으로 `ts_second` 초에 `count`건(전부 200)을 센 지표 묶음 하나.
    pub async fn batch(&self, run_id: &str, ts_second: i64, count: u64) {
        use hdrhistogram::Histogram;
        use hdrhistogram::serialization::{Serializer, V2Serializer};
        let mut h = Histogram::<u64>::new_with_bounds(1, 60_000_000, 3).unwrap();
        for _ in 0..count {
            h.record(10_000).unwrap();
        }
        let mut bytes = Vec::new();
        V2Serializer::new().serialize(&h, &mut bytes).unwrap();
        self.send(WorkerPayload::MetricBatch(pb::MetricBatch {
            run_id: run_id.into(),
            worker_id: self.worker_id.clone(),
            windows: vec![pb::MetricWindow {
                failure_kinds: Some(pb::FailureKinds::default()),
                ts_second,
                step_id: "01HX0000000000000000000041".into(),
                count,
                error_count: 0,
                hdr_histogram: bytes.clone(),
                status_counts: [("200".to_string(), count)].into_iter().collect(),
                failed_hdr_histogram: Some(Vec::new()),
                body_hdr_histogram: Some(bytes),
                body_failed_hdr_histogram: Some(Vec::new()),
                failure_fields: None,
            }],
            ..Default::default()
        }))
        .await;
    }

    pub async fn status(&self, run_id: &str, phase: pb::run_status::Phase) {
        self.send(WorkerPayload::RunStatus(pb::RunStatus {
            run_id: run_id.into(),
            phase: phase as i32,
            message: String::new(),
        }))
        .await;
    }
}

/// `f`가 `Some`을 줄 때까지 200 ms마다 부른다. `max`를 넘기면 패닉.
pub async fn poll<T, F, Fut>(max: Duration, mut f: F) -> T
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Option<T>>,
{
    let deadline = tokio::time::Instant::now() + max;
    loop {
        if let Some(v) = f().await {
            return v;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "condition not met within {max:?}"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// 컨트롤러 시각의 초.
pub fn now_s() -> i64 {
    store::now_ms().div_euclid(1000)
}

pub async fn create_scenario(env: &Env) -> String {
    let yaml = "version: 1\nname: edge\nsteps:\n  - id: \"01HX0000000000000000000041\"\n    \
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

/// REST로 run을 만든다(60초 길이 — 시험 동안 끝나지 않는다).
pub async fn create_run(env: &Env, scenario_id: &str, vus: u32) -> String {
    let resp = env
        .http
        .post(format!("{}/api/runs", env.rest_base))
        .json(&json!({
            "scenario_id": scenario_id,
            "profile": { "vus": vus, "duration_seconds": 60 },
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

pub async fn get_json(env: &Env, path: &str) -> Value {
    env.http
        .get(format!("{}{path}", env.rest_base))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap()
}

pub async fn run_status(env: &Env, run_id: &str) -> String {
    get_json(env, &format!("/api/runs/{run_id}")).await["status"]
        .as_str()
        .unwrap()
        .to_string()
}

pub async fn wait_status(env: &Env, run_id: &str, want: &str) {
    poll(Duration::from_secs(10), || async {
        (run_status(env, run_id).await == want).then_some(())
    })
    .await;
}

pub async fn metrics(env: &Env, run_id: &str) -> Value {
    get_json(env, &format!("/api/runs/{run_id}/metrics")).await
}

/// 풀에 `n`대가 들어올 때까지 기다린다.
pub async fn wait_pool(env: &Env, n: usize) {
    poll(Duration::from_secs(5), || async {
        (env.coord.pool_idle_count().await >= n).then_some(())
    })
    .await;
}
