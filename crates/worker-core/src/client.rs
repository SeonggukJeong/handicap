use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use futures::StreamExt;
use handicap_proto::v1 as pb;
use pb::coordinator_client::CoordinatorClient;
use pb::server_message::Payload as ServerPayload;
use pb::worker_message::Payload as WorkerPayload;
use pb::{Register, RunAssignment, ServerMessage, WorkerMessage};
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;
use tokio_util::sync::CancellationToken;
use tonic::transport::Channel;
use tracing::{info, warn};

use crate::error::WorkerError;

/// Wraps the worker's side of the bidi stream. After `register`, the worker
/// receives a single `RunAssignment` from the server, then the same `tx` is
/// used for ongoing `MetricBatch` / `RunStatus` sends.
///
/// `inbound_rx` delivers all subsequent `ServerMessage`s that arrive after the
/// initial `RunAssignment`.  The caller is responsible for draining it (e.g.
/// to detect `AbortRun`).
pub struct WorkerLink {
    pub tx: mpsc::Sender<WorkerMessage>,
    pub assignment: RunAssignment,
    /// Receives post-assignment messages from the controller (AbortRun, Ping, …).
    pub inbound_rx: mpsc::Receiver<ServerMessage>,
    /// Completes when the controller closes the inbound stream (i.e. after the
    /// controller has processed the outbound EOF we sent by dropping `tx`).
    /// Awaiting this after `drop(tx)` ensures the tokio runtime does not shut
    /// down before tonic has flushed the final HTTP/2 DATA frame and
    /// END_STREAM to the wire. Dropping it aborts the forwarder, so a bounded
    /// wait that times out cannot leave it running on the old connection.
    pub inbound_fwd: ForwarderTask,
    /// Set by `main` just before it drops `tx` (after sending the terminal
    /// RunStatus). Lets the inbound forwarder distinguish the expected
    /// end-of-run stream close from an unexpected mid-run transport drop when
    /// choosing a log level. (codex eval item 4.)
    pub shutdown: Arc<AtomicBool>,
}

/// Owns the inbound forwarder task and **aborts it on drop**. A plain
/// `JoinHandle` drop only detaches the task, so a bounded `timeout(…, handle)`
/// that expires — or a caller future dropped mid-run — would leave the
/// forwarder alive on the old connection, answering controller Pings forever
/// (desktop-worker-mode 2b leak). Awaiting it yields the task's `JoinHandle`
/// output.
pub struct ForwarderTask(tokio::task::JoinHandle<()>);

impl std::future::Future for ForwarderTask {
    type Output = Result<(), tokio::task::JoinError>;

    fn poll(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Self::Output> {
        std::pin::Pin::new(&mut self.0).poll(cx)
    }
}

impl ForwarderTask {
    /// 손으로 만든 `WorkerLink`(테스트)가 쓴다.
    pub fn new(handle: tokio::task::JoinHandle<()>) -> Self {
        Self(handle)
    }
}

impl Drop for ForwarderTask {
    fn drop(&mut self) {
        // No-op if the task already finished.
        self.0.abort();
    }
}

/// Spawn `forward_inbound` over `inbound`. Returns the consumer receiver, the
/// abort-on-drop task handle, and the shutdown flag the forwarder reads.
fn spawn_forwarder<S>(
    inbound: S,
    out_tx: &mpsc::Sender<WorkerMessage>,
    cancel: CancellationToken,
) -> (
    mpsc::Receiver<ServerMessage>,
    ForwarderTask,
    Arc<AtomicBool>,
)
where
    S: futures::Stream<Item = Result<ServerMessage, tonic::Status>> + Unpin + Send + 'static,
{
    let (fwd_tx, fwd_rx) = mpsc::channel::<ServerMessage>(16);
    let shutdown = Arc::new(AtomicBool::new(false));
    // Weak, not `clone()`: a strong sender here would keep the outbound stream open
    // after main drops `tx`, so END_STREAM is never sent and the controller never
    // closes its side (desktop-worker-mode 2b leak).
    let handle = tokio::spawn(forward_inbound(
        inbound,
        fwd_tx,
        shutdown.clone(),
        out_tx.downgrade(),
        cancel,
    ));
    (fwd_rx, ForwarderTask(handle), shutdown)
}

/// Forward post-assignment inbound messages to `fwd_tx` until the stream ends.
///
/// gRPC surfaces the controller's normal end-of-run close as a stream *error*
/// (an h2 "error reading a body" `Status`), not a clean `None`. Logging that at
/// `warn` makes every successful run look like a transport failure. So the level
/// depends on `shutdown`: once `main` has sent its terminal RunStatus and
/// signalled shutdown, the close is expected (`debug`); before that it is an
/// unexpected drop worth a `warn`. (codex eval item 4.)
async fn forward_inbound<S>(
    mut inbound: S,
    fwd_tx: mpsc::Sender<ServerMessage>,
    shutdown: Arc<AtomicBool>,
    out_tx: mpsc::WeakSender<WorkerMessage>,
    cancel: CancellationToken,
) where
    S: futures::Stream<Item = Result<ServerMessage, tonic::Status>> + Unpin,
{
    while let Some(msg) = inbound.next().await {
        match msg {
            Ok(m) => {
                // Controller-requested clean exit: cancel the process token so
                // run_pool's loop breaks without reconnecting. (R5)
                if let Some(ServerPayload::Disconnect(d)) = &m.payload {
                    warn!(reason = %d.reason, "controller requested disconnect; exiting");
                    cancel.cancel();
                    break;
                }
                // Answer heartbeat pings here (the single always-running drainer)
                // so the controller's reaper sees liveness regardless of whether
                // load_datasets or abort_listener is the active consumer. Do NOT
                // forward Ping to fwd_tx. (R2, §4.3-(2)) `out_tx` is weak: once main
                // has dropped `tx` the upgrade fails and the Pong is skipped, so the
                // outbound stream can end.
                if let Some(ServerPayload::Ping(p)) = &m.payload {
                    let recv_ms = crate::clock::stamp_now();
                    if let Some(out_tx) = out_tx.upgrade() {
                        let _ = out_tx
                            .send(WorkerMessage {
                                payload: Some(WorkerPayload::Pong(crate::clock::pong_for(
                                    p, recv_ms,
                                ))),
                            })
                            .await;
                    }
                    continue;
                }
                // 종류 이름만: 메시지에는 환경 변수·데이터셋 값·준비 결과 값이 든다.
                tracing::debug!(payload = payload_name(&m.payload), "controller msg");
                if fwd_tx.send(m).await.is_err() {
                    // Receiver dropped — main is done; stop forwarding.
                    break;
                }
            }
            Err(e) => {
                if shutdown.load(Ordering::Relaxed) {
                    tracing::debug!(error = %e, "inbound stream closed after shutdown (expected)");
                } else {
                    warn!(error = %e, "inbound stream closed before terminal status");
                }
                break;
            }
        }
    }
}

/// `connect_and_register_opts`의 선택 옵션. 기본값 = 옛 동작(연결 상한 없음·콜백 없음).
#[derive(Default)]
pub struct RegisterOpts<'a> {
    /// `Some(d)`면 채널 연결(TCP+h2) + 스트림 개설 + Register 전송 전 구간을 `d` 하나의 타이머로 제한한다.
    /// 배정 대기(유휴)는 제한하지 않는다.
    pub connect_timeout: Option<Duration>,
    /// 배정 대기 중 첫 `Ping`(또는 Ping 없이 `Assignment`) 수신 때 정확히 한 번 호출.
    pub on_accepted: Option<&'a (dyn Fn() + Send + Sync)>,
}

/// 등록 메시지. 이 워커는 본문까지 응답 시간 분포를 보내므로 `records_body`는 늘 true.
fn register_message(
    worker_id: &str,
    run_id: &str,
    capacity_vus: u32,
    token: &str,
    hostname: &str,
    stable: bool,
) -> Register {
    Register {
        worker_id: worker_id.to_string(),
        run_id: run_id.to_string(),
        capacity_vus,
        token: token.to_string(),
        hostname: hostname.to_string(),
        stable_id: stable,
        records_body: true,
        reports_health: true,
        applies_clock_offset: true,
        reports_through: true,
        accepts_setup_bundles: true,
        checks_body: true,
        decodes_charset: true,
        collects_failure_fields: true,
        runs_request_mix: true,
        applies_connection_mode: true,
        counts_connections: true,
    }
}

/// 로그에 찍을 메시지 종류 이름. prost 타입의 `Debug`는 값을 다 찍으므로 payload를 `?`로 찍지 않는다.
fn payload_name(p: &Option<ServerPayload>) -> &'static str {
    match p {
        Some(ServerPayload::Assignment(_)) => "assignment",
        Some(ServerPayload::Abort(_)) => "abort",
        Some(ServerPayload::Ping(_)) => "ping",
        Some(ServerPayload::DatasetBatch(_)) => "dataset_batch",
        Some(ServerPayload::Disconnect(_)) => "disconnect",
        Some(ServerPayload::SetupBundleBatch(_)) => "setup_bundle_batch",
        None => "none",
    }
}

#[allow(clippy::too_many_arguments)]
pub async fn connect_and_register(
    controller_url: &str,
    worker_id: &str,
    run_id: &str,
    capacity_vus: u32,
    token: &str,
    hostname: &str,
    stable: bool,
    cancel: &CancellationToken,
) -> Result<WorkerLink, WorkerError> {
    connect_and_register_opts(
        controller_url,
        worker_id,
        run_id,
        capacity_vus,
        token,
        hostname,
        stable,
        cancel,
        RegisterOpts::default(),
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn connect_and_register_opts(
    controller_url: &str,
    worker_id: &str,
    run_id: &str,
    capacity_vus: u32,
    token: &str,
    hostname: &str,
    stable: bool,
    cancel: &CancellationToken,
    opts: RegisterOpts<'_>,
) -> Result<WorkerLink, WorkerError> {
    let endpoint = Channel::from_shared(controller_url.to_string())?
        .keep_alive_while_idle(true)
        .http2_keep_alive_interval(Duration::from_secs(20))
        .keep_alive_timeout(Duration::from_secs(20));
    let setup = async {
        let channel = endpoint.connect().await?;
        let mut client = CoordinatorClient::new(channel);

        let (tx, rx) = mpsc::channel::<WorkerMessage>(64);
        let outbound = ReceiverStream::new(rx);
        let response = client.channel(outbound).await?;
        let inbound = response.into_inner();

        // Send Register.
        tx.send(WorkerMessage {
            payload: Some(WorkerPayload::Register(register_message(
                worker_id,
                run_id,
                capacity_vus,
                token,
                hostname,
                stable,
            ))),
        })
        .await
        .map_err(|_| WorkerError::SendFailed)?;
        Ok::<_, WorkerError>((tx, inbound))
    };
    let (tx, mut inbound) = match opts.connect_timeout {
        Some(d) => tokio::time::timeout(d, setup)
            .await
            .map_err(|_| WorkerError::ConnectTimeout)??,
        None => setup.await?,
    };
    info!(%worker_id, %run_id, "registered with controller");
    let assignment = wait_for_assignment(&mut inbound, &tx, cancel, opts.on_accepted).await?;

    // Forward all remaining inbound messages through a channel so that
    // `main` can listen for AbortRun without blocking on the raw gRPC stream.
    let (fwd_rx, fwd_handle, shutdown) = spawn_forwarder(inbound, &tx, cancel.clone());

    Ok(WorkerLink {
        tx,
        assignment,
        inbound_rx: fwd_rx,
        inbound_fwd: fwd_handle,
        shutdown,
    })
}

/// Wait for the first RunAssignment, answering heartbeat Pings while we wait.
/// Pool idle workers block here until the controller pushes an assignment; the
/// reaper pings them periodically, so a single-shot wait would error on the
/// first Ping. Legacy (run_id present) gets the assignment as the first message
/// → returns immediately → byte-identical. (R2/R2b)
///
/// `on_accepted` fires exactly once, on the first `Ping` or the `Assignment`.
/// 배정 아닌 메시지는 종류 이름만 로그에 남긴다(값이 든 메시지가 올 수 있다).
async fn wait_for_assignment<S>(
    inbound: &mut S,
    tx: &mpsc::Sender<WorkerMessage>,
    cancel: &CancellationToken,
    on_accepted: Option<&(dyn Fn() + Send + Sync)>,
) -> Result<RunAssignment, WorkerError>
where
    S: futures::Stream<Item = Result<ServerMessage, tonic::Status>> + Unpin,
{
    let mut accepted = false;
    let mut fire_accepted = || {
        if !accepted {
            accepted = true;
            if let Some(cb) = on_accepted {
                cb();
            }
        }
    };
    loop {
        let next = tokio::select! {
            _ = cancel.cancelled() => return Err(WorkerError::Cancelled),
            m = inbound.next() => m,
        };
        match next {
            Some(Ok(msg)) => match msg.payload {
                Some(ServerPayload::Assignment(a)) => {
                    fire_accepted();
                    return Ok(a);
                }
                Some(ServerPayload::Ping(p)) => {
                    let recv_ms = crate::clock::stamp_now();
                    fire_accepted();
                    tx.send(WorkerMessage {
                        payload: Some(WorkerPayload::Pong(crate::clock::pong_for(&p, recv_ms))),
                    })
                    .await
                    .map_err(|_| WorkerError::SendFailed)?;
                    // keep waiting for the assignment
                }
                Some(ServerPayload::Disconnect(d)) => {
                    warn!(reason = %d.reason, "controller requested disconnect while idle; exiting");
                    cancel.cancel();
                    return Err(WorkerError::Cancelled);
                }
                // 거절 사유(고정 문구 + 부하기 이름)는 명령줄 부하기가 사유를 볼 유일한 곳이라 로그에 남긴다.
                // 다듬은 글자 하나를 로그와 오류가 같이 쓴다.
                Some(ServerPayload::Abort(a)) => {
                    let reason = crate::pool_status::sanitize_clip(
                        &a.reason,
                        crate::pool_status::ABORT_REASON_MAX_CHARS,
                    );
                    warn!(
                        payload = "abort",
                        reason = %reason,
                        "expected RunAssignment, got something else"
                    );
                    return Err(WorkerError::AbortedBeforeAssignment { reason });
                }
                other => {
                    warn!(
                        payload = payload_name(&other),
                        "expected RunAssignment, got something else"
                    );
                    return Err(WorkerError::NoAssignment);
                }
            },
            Some(Err(e)) => return Err(WorkerError::from(e)),
            None => return Err(WorkerError::NoAssignment),
        }
    }
}

/// 받을 개수를 믿고 한 번에 잡는 칸 수의 상한. 약속한 개수가 이보다 커도 받는 수는 줄이지 않고
/// 모자라면 `Vec`이 늘어난다.
const PREALLOC_MAX: usize = 10_000;

fn prealloc<T>(promised: u64) -> Vec<T> {
    Vec::with_capacity(usize::try_from(promised).map_or(PREALLOC_MAX, |n| n.min(PREALLOC_MAX)))
}

/// 컨트롤러가 약속한 준비 결과 벌 `expected`개를 받은 순서대로 모은다. 데이터셋 행을 다 받은 뒤,
/// 엔진 시작 전에 부른다. 이 run의 `Abort`나 `cancel`은 `Cancelled`, 약속보다 적게 받고 스트림이
/// 닫히면 `SetupBundlesIncomplete`. 다른 run의 묶음·약속을 넘는 벌·Ping 등은 버린다.
/// `expected == 0`이면 채널을 읽지 않고 바로 돌려준다. 받은 값은 복제하지 않고 옮겨 담는다.
pub async fn load_setup_bundles(
    inbound_rx: &mut mpsc::Receiver<ServerMessage>,
    expected: u32,
    run_id: &str,
    cancel: &CancellationToken,
) -> Result<Vec<Arc<handicap_engine::SetupBundle>>, WorkerError> {
    let mut out: Vec<Arc<handicap_engine::SetupBundle>> = prealloc(u64::from(expected));
    while (out.len() as u32) < expected {
        tokio::select! {
            _ = cancel.cancelled() => return Err(WorkerError::Cancelled),
            msg = inbound_rx.recv() => match msg {
                Some(sm) => match sm.payload {
                    Some(ServerPayload::SetupBundleBatch(b)) if b.run_id == run_id => {
                        for bundle in b.bundles {
                            if out.len() as u32 >= expected {
                                break;
                            }
                            out.push(Arc::new(handicap_engine::SetupBundle {
                                values: Arc::new(bundle.values.into_iter().collect()),
                                cookies: bundle
                                    .cookies
                                    .into_iter()
                                    .map(|c| handicap_engine::SetCookie {
                                        url: c.url,
                                        header: c.header,
                                    })
                                    .collect(),
                            }));
                        }
                    }
                    Some(ServerPayload::Abort(a)) if a.run_id == run_id => {
                        return Err(WorkerError::Cancelled);
                    }
                    _ => {} // Ping / 다른 run / 관계없는 메시지
                },
                None => {
                    return Err(WorkerError::SetupBundlesIncomplete {
                        got: out.len() as u32,
                        expected,
                    });
                }
            }
        }
    }
    Ok(out)
}

/// Accumulate `DatasetBatch` rows from the inbound stream into per-binding
/// buckets, one bucket per entry of `expected` (index = `binding_index`), until
/// every bucket has its promised row count, then return them. Batches are routed
/// by `binding_index`, so they may arrive in any stream order. During loading,
/// an `AbortRun` for our run (or `cancel`) returns `WorkerError::Cancelled`; a
/// closed stream with any bucket still short returns `DatasetIncomplete` with
/// the received/promised totals. Ping/other messages are ignored. (Spec §7.3.)
pub async fn load_datasets(
    inbound_rx: &mut mpsc::Receiver<ServerMessage>,
    expected: &[u64],
    run_id: &str,
    cancel: &CancellationToken,
) -> Result<Vec<Vec<BTreeMap<String, String>>>, WorkerError> {
    let mut buckets: Vec<Vec<BTreeMap<String, String>>> =
        expected.iter().map(|&n| prealloc(n)).collect();
    let total_expected: u64 = expected.iter().sum();
    let mut total_got: u64 = 0;
    while total_got < total_expected {
        tokio::select! {
            _ = cancel.cancelled() => return Err(WorkerError::Cancelled),
            msg = inbound_rx.recv() => match msg {
                Some(sm) => match sm.payload {
                    Some(ServerPayload::DatasetBatch(b)) => {
                        if let Some(bucket) = buckets.get_mut(b.binding_index as usize) {
                            for r in b.rows {
                                bucket.push(r.values.into_iter().collect());
                                total_got += 1;
                            }
                        }
                        // An unknown binding_index is defensively ignored: its rows
                        // don't count toward total_got, so the stream-close path
                        // still reports DatasetIncomplete for any short bucket.
                    }
                    Some(ServerPayload::Abort(a)) if a.run_id == run_id => {
                        return Err(WorkerError::Cancelled);
                    }
                    _ => {} // Ping / unrelated — ignore during loading
                },
                None => {
                    return Err(WorkerError::DatasetIncomplete {
                        got: total_got,
                        expected: total_expected,
                    });
                }
            }
        }
    }
    Ok(buckets)
}

#[cfg(test)]
mod forward_tests {
    use super::*;
    use std::sync::Mutex;

    /// Minimal subscriber that records the level of every event, so a test can
    /// assert the inbound-close log level without pulling in tracing-subscriber.
    struct LevelCapture(Arc<Mutex<Vec<tracing::Level>>>);
    impl tracing::Subscriber for LevelCapture {
        fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
            true
        }
        fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
            tracing::span::Id::from_u64(1)
        }
        fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
        fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
        fn event(&self, event: &tracing::Event<'_>) {
            self.0.lock().unwrap().push(*event.metadata().level());
        }
        fn enter(&self, _: &tracing::span::Id) {}
        fn exit(&self, _: &tracing::span::Id) {}
    }

    fn capture_close(shutting_down: bool) -> Vec<tracing::Level> {
        let levels = Arc::new(Mutex::new(Vec::new()));
        let guard = tracing::subscriber::set_default(LevelCapture(levels.clone()));
        // current_thread runtime → forward_inbound runs on this thread, under the
        // default subscriber set above.
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        rt.block_on(async move {
            let (fwd_tx, _fwd_rx) = mpsc::channel::<ServerMessage>(8);
            let shutdown = Arc::new(AtomicBool::new(shutting_down));
            // A single inbound error models the controller closing the stream.
            let stream = tokio_stream::iter(vec![Err::<ServerMessage, _>(tonic::Status::unknown(
                "h2 protocol error: error reading a body",
            ))]);
            let (out_tx, _out_rx) = mpsc::channel::<WorkerMessage>(8);
            forward_inbound(
                stream,
                fwd_tx,
                shutdown,
                out_tx.downgrade(),
                CancellationToken::new(),
            )
            .await;
        });
        drop(guard);
        levels.lock().unwrap().clone()
    }

    fn ping(nonce: u64) -> ServerMessage {
        ServerMessage {
            payload: Some(ServerPayload::Ping(pb::Ping { nonce, sent_ms: 0 })),
        }
    }

    // desktop-worker-mode 2b leak: the forwarder answers Pings while main holds `tx`,
    // but once main drops the only strong `tx` the outbound channel must close even
    // though the inbound stream is still open and still sending Pings — otherwise the
    // worker never sends END_STREAM and the controller never closes its side.
    #[tokio::test]
    async fn forwarder_does_not_keep_outbound_open_after_tx_dropped() {
        let (in_tx, in_rx) = mpsc::channel::<Result<ServerMessage, tonic::Status>>(8);
        let (tx, mut out_rx) = mpsc::channel::<WorkerMessage>(8);
        let (_fwd_rx, _task, _shutdown) =
            spawn_forwarder(ReceiverStream::new(in_rx), &tx, CancellationToken::new());
        in_tx.send(Ok(ping(1))).await.unwrap();
        let pong = tokio::time::timeout(Duration::from_secs(1), out_rx.recv())
            .await
            .expect("pong while tx alive")
            .expect("channel open");
        assert!(matches!(pong.payload, Some(WorkerPayload::Pong(ref p)) if p.nonce == 1));
        drop(tx);
        in_tx.send(Ok(ping(2))).await.unwrap();
        let mut after_drop = Vec::new();
        let closed = tokio::time::timeout(Duration::from_secs(1), async {
            while let Some(m) = out_rx.recv().await {
                after_drop.push(m);
            }
        })
        .await;
        assert!(
            closed.is_ok(),
            "outbound channel must close once main drops tx (forwarder must not hold a strong sender)"
        );
        assert!(
            !after_drop
                .iter()
                .any(|m| matches!(m.payload, Some(WorkerPayload::Pong(ref p)) if p.nonce == 2)),
            "no Pong may be sent after main dropped tx, got {after_drop:?}"
        );
        drop(in_tx);
    }

    // Dropping the forwarder handle aborts the task (a plain JoinHandle drop detaches it).
    #[tokio::test]
    async fn forwarder_task_drop_aborts_task() {
        let (in_tx, in_rx) = mpsc::channel::<Result<ServerMessage, tonic::Status>>(8);
        let (tx, _out_rx) = mpsc::channel::<WorkerMessage>(8);
        let (mut fwd_rx, task, _shutdown) =
            spawn_forwarder(ReceiverStream::new(in_rx), &tx, CancellationToken::new());
        drop(task);
        // The aborted task drops its `fwd_tx`, so the consumer side sees the close.
        let closed = tokio::time::timeout(Duration::from_secs(1), fwd_rx.recv()).await;
        assert!(
            matches!(closed, Ok(None)),
            "dropping ForwarderTask must abort the forwarder, got {closed:?}"
        );
        drop((in_tx, tx));
    }

    #[test]
    fn inbound_close_after_shutdown_logs_debug_not_warn() {
        let levels = capture_close(true);
        assert!(
            levels.contains(&tracing::Level::DEBUG),
            "expected DEBUG for an expected end-of-run close, got {levels:?}"
        );
        assert!(
            !levels.contains(&tracing::Level::WARN),
            "a successful close must NOT warn, got {levels:?}"
        );
    }

    #[test]
    fn inbound_close_before_shutdown_logs_warn() {
        let levels = capture_close(false);
        assert!(
            levels.contains(&tracing::Level::WARN),
            "an unexpected mid-run drop must warn, got {levels:?}"
        );
    }

    // forward_inbound: a Ping is answered with Pong via out_tx and is NOT forwarded
    // to fwd_tx (consumer never sees it); a non-Ping (AbortRun) IS forwarded. (R2)
    #[tokio::test]
    async fn pump_answers_ping_and_forwards_others() {
        let (fwd_tx, mut fwd_rx) = tokio::sync::mpsc::channel::<ServerMessage>(8);
        let (out_tx, mut out_rx) = tokio::sync::mpsc::channel::<WorkerMessage>(8);
        let inbound = tokio_stream::iter(vec![
            Ok(ServerMessage {
                payload: Some(ServerPayload::Ping(pb::Ping {
                    nonce: 7,
                    sent_ms: 123,
                })),
            }),
            Ok(ServerMessage {
                payload: Some(ServerPayload::Abort(pb::AbortRun {
                    run_id: "r".into(),
                    reason: String::new(),
                })),
            }),
        ]);
        forward_inbound(
            inbound,
            fwd_tx,
            std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            out_tx.downgrade(),
            CancellationToken::new(),
        )
        .await;
        // Pong(7) went out; Ping was NOT forwarded; Abort WAS forwarded.
        let pong = out_rx.try_recv().expect("pong");
        let Some(WorkerPayload::Pong(ref p)) = pong.payload else {
            panic!("expected Pong");
        };
        assert_eq!(p.nonce, 7);
        assert_eq!(p.ping_sent_ms, 123);
        assert!(p.recv_ms > 1_700_000_000_000);
        assert!(p.send_ms >= p.recv_ms);
        let fwd = fwd_rx.try_recv().expect("abort forwarded");
        assert!(matches!(fwd.payload, Some(ServerPayload::Abort(_))));
        assert!(fwd_rx.try_recv().is_err()); // Ping was NOT forwarded
    }

    // R7 (a): forward_inbound site — Disconnect cancels the process token. (R5, R7)
    #[tokio::test]
    async fn forward_inbound_disconnect_cancels_process_token() {
        use tokio_util::sync::CancellationToken;
        let (in_tx, in_rx) = mpsc::channel::<Result<ServerMessage, tonic::Status>>(4);
        let (fwd_tx, _fwd_rx) = mpsc::channel::<ServerMessage>(4);
        let (out_tx, _out_rx) = mpsc::channel::<WorkerMessage>(4);
        let cancel = CancellationToken::new();
        let stream = tokio_stream::wrappers::ReceiverStream::new(in_rx);
        in_tx
            .send(Ok(ServerMessage {
                payload: Some(ServerPayload::Disconnect(pb::Disconnect {
                    reason: "test".into(),
                })),
            }))
            .await
            .unwrap();
        drop(in_tx);
        forward_inbound(
            stream,
            fwd_tx,
            Arc::new(AtomicBool::new(false)),
            out_tx.downgrade(),
            cancel.clone(),
        )
        .await;
        assert!(
            cancel.is_cancelled(),
            "Disconnect must cancel the process token"
        );
    }
}

#[cfg(test)]
mod register_tests {
    use super::*;

    #[test]
    fn register_says_it_records_body() {
        let r = register_message("w", "r", 7, "tok", "host", true);
        assert!(r.records_body);
        assert_eq!(r.worker_id, "w");
        assert_eq!(r.run_id, "r");
        assert_eq!(r.capacity_vus, 7);
        assert_eq!(r.token, "tok");
        assert_eq!(r.hostname, "host");
        assert!(r.stable_id);
    }

    #[test]
    fn register_says_it_reports_health() {
        let r = register_message("w", "r", 7, "tok", "host", true);
        assert!(r.reports_health);
    }
}

#[cfg(test)]
mod load_tests {
    use super::*;
    use handicap_proto::v1 as pb;

    /// Send a `DatasetBatch` for binding `binding_index` carrying one `user`
    /// column per value. Mirrors the controller's per-binding batch shape.
    async fn send_batch(
        tx: &mpsc::Sender<ServerMessage>,
        binding_index: u32,
        run_id: &str,
        users: &[&str],
    ) {
        tx.send(ServerMessage {
            payload: Some(ServerPayload::DatasetBatch(pb::DatasetBatch {
                run_id: run_id.to_string(),
                rows: users
                    .iter()
                    .map(|u| {
                        let mut v = std::collections::HashMap::new();
                        v.insert("user".to_string(), u.to_string());
                        pb::DatasetRow { values: v }
                    })
                    .collect(),
                binding_index,
            })),
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn accumulates_until_expected() {
        let (tx, mut rx) = mpsc::channel::<ServerMessage>(8);
        send_batch(&tx, 0, "r", &["a", "b"]).await;
        send_batch(&tx, 0, "r", &["c"]).await;
        let out = load_datasets(&mut rx, &[3], "r", &CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(out[0].len(), 3);
        assert_eq!(out[0][0].get("user").map(String::as_str), Some("a"));
        assert_eq!(out[0][2].get("user").map(String::as_str), Some("c"));
    }

    #[tokio::test]
    async fn load_datasets_buckets_by_binding_index() {
        // Two bindings: index 0 expects 2, index 1 expects 3. Even with batches
        // arriving interleaved (and out of binding order), each bucket fills to
        // its own count before returning — routing is stream-order-independent.
        let (tx, mut rx) = mpsc::channel::<ServerMessage>(16);
        send_batch(&tx, 1, "run", &["b0"]).await; // index 1, partial
        send_batch(&tx, 0, "run", &["a0", "a1"]).await; // index 0, all
        send_batch(&tx, 1, "run", &["b1", "b2"]).await; // index 1, rest
        drop(tx);
        let cancel = CancellationToken::new();
        let out = load_datasets(&mut rx, &[2, 3], "run", &cancel)
            .await
            .unwrap();
        assert_eq!(out[0].len(), 2);
        assert_eq!(out[1].len(), 3);
        assert_eq!(out[0][0].get("user").map(String::as_str), Some("a0"));
        assert_eq!(out[1][0].get("user").map(String::as_str), Some("b0"));
        assert_eq!(out[1][2].get("user").map(String::as_str), Some("b2"));
    }

    #[tokio::test]
    async fn load_datasets_early_close_is_incomplete() {
        // Promised 5 rows but only 3 sent before the stream closes →
        // DatasetIncomplete{got:3, expected:5} (totals across all buckets).
        let (tx, mut rx) = mpsc::channel::<ServerMessage>(16);
        send_batch(&tx, 0, "run", &["a0", "a1", "a2"]).await;
        drop(tx);
        let cancel = CancellationToken::new();
        let err = load_datasets(&mut rx, &[5], "run", &cancel)
            .await
            .unwrap_err();
        assert!(matches!(
            err,
            WorkerError::DatasetIncomplete {
                got: 3,
                expected: 5
            }
        ));
    }

    #[tokio::test]
    async fn abort_during_loading_returns_cancelled() {
        let (tx, mut rx) = mpsc::channel::<ServerMessage>(8);
        send_batch(&tx, 0, "r", &["a"]).await;
        tx.send(ServerMessage {
            payload: Some(ServerPayload::Abort(pb::AbortRun {
                run_id: "r".into(),
                reason: "x".into(),
            })),
        })
        .await
        .unwrap();
        let err = load_datasets(&mut rx, &[5], "r", &CancellationToken::new())
            .await
            .unwrap_err();
        assert!(matches!(err, WorkerError::Cancelled));
    }

    #[tokio::test]
    async fn closed_stream_is_incomplete() {
        let (tx, mut rx) = mpsc::channel::<ServerMessage>(8);
        send_batch(&tx, 0, "r", &["a"]).await;
        drop(tx);
        let err = load_datasets(&mut rx, &[5], "r", &CancellationToken::new())
            .await
            .unwrap_err();
        assert!(matches!(
            err,
            WorkerError::DatasetIncomplete {
                got: 1,
                expected: 5
            }
        ));
    }

    #[tokio::test]
    async fn abort_for_other_run_is_ignored() {
        let (tx, mut rx) = mpsc::channel::<ServerMessage>(8);
        // Abort addressed to a DIFFERENT run — must be ignored.
        tx.send(ServerMessage {
            payload: Some(ServerPayload::Abort(pb::AbortRun {
                run_id: "other".into(),
                reason: "x".into(),
            })),
        })
        .await
        .unwrap();
        // Then the real batch arrives and loading completes.
        send_batch(&tx, 0, "r", &["a"]).await;
        let out = load_datasets(&mut rx, &[1], "r", &CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(out[0].len(), 1);
        assert_eq!(out[0][0].get("user").map(String::as_str), Some("a"));
    }
}

#[cfg(test)]
mod register_message_tests {
    use super::register_message;

    #[test]
    fn register_message_applies_clock_offset() {
        let r = register_message("w", "", 1, "", "h", false);
        assert!(r.applies_clock_offset);
        assert!(r.records_body && r.reports_health);
    }

    #[test]
    fn register_message_reports_through() {
        let r = register_message("w", "", 1, "", "h", false);
        assert!(r.reports_through);
    }
}

#[cfg(test)]
mod setup_bundle_tests {
    use super::*;

    /// 미리 잡는 칸은 `PREALLOC_MAX`에서 멈추지만, 그보다 많이 약속하고 보내면 벌도 데이터셋 행도
    /// 약속한 개수를 모두 받는다.
    #[tokio::test]
    async fn preallocation_is_capped_but_receiving_is_not() {
        let v: Vec<u8> = prealloc(1_000_000_000);
        assert!(v.capacity() <= PREALLOC_MAX, "{}", v.capacity());
        let v: Vec<u8> = prealloc(u64::MAX);
        assert!(v.capacity() <= PREALLOC_MAX);
        let v: Vec<u8> = prealloc(3);
        assert!(v.capacity() >= 3);

        const N: usize = PREALLOC_MAX + 5;
        const CHUNK: usize = 1_000;
        let tags: Vec<String> = (0..N).map(|i| i.to_string()).collect();

        // 준비 결과 벌.
        let (tx, mut rx) = mpsc::channel::<ServerMessage>(4);
        let chunks: Vec<Vec<String>> = tags.chunks(CHUNK).map(<[String]>::to_vec).collect();
        let sender = tokio::spawn(async move {
            for c in chunks {
                let refs: Vec<&str> = c.iter().map(String::as_str).collect();
                tx.send(batch("r", &refs)).await.unwrap();
            }
        });
        let out = load_setup_bundles(&mut rx, N as u32, "r", &CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(out.len(), N);
        assert_eq!(tag(&out[N - 1]), tags[N - 1]);
        drop(rx);
        sender.await.unwrap();

        // 데이터셋 행.
        let (tx, mut rx) = mpsc::channel::<ServerMessage>(4);
        let chunks: Vec<Vec<String>> = tags.chunks(CHUNK).map(<[String]>::to_vec).collect();
        let sender = tokio::spawn(async move {
            for c in chunks {
                let rows = c
                    .into_iter()
                    .map(|u| pb::DatasetRow {
                        values: HashMap::from([("user".to_string(), u)]),
                    })
                    .collect();
                tx.send(ServerMessage {
                    payload: Some(ServerPayload::DatasetBatch(pb::DatasetBatch {
                        run_id: "r".to_string(),
                        rows,
                        binding_index: 0,
                    })),
                })
                .await
                .unwrap();
            }
        });
        let out = load_datasets(&mut rx, &[N as u64], "r", &CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(out[0].len(), N);
        assert_eq!(
            out[0][N - 1].get("user").map(String::as_str),
            Some(tags[N - 1].as_str())
        );
        drop(rx);
        sender.await.unwrap();
    }
    use std::collections::HashMap;
    use std::sync::Mutex;

    fn batch(run_id: &str, tags: &[&str]) -> ServerMessage {
        ServerMessage {
            payload: Some(ServerPayload::SetupBundleBatch(pb::SetupBundleBatch {
                run_id: run_id.to_string(),
                bundles: tags
                    .iter()
                    .map(|t| pb::SetupBundle {
                        values: HashMap::from([("tag".to_string(), t.to_string())]),
                        cookies: vec![pb::SetCookie {
                            url: "http://h/".into(),
                            header: format!("sid={t}").into_bytes(),
                        }],
                    })
                    .collect(),
            })),
        }
    }

    fn tag(b: &handicap_engine::SetupBundle) -> &str {
        b.values.get("tag").map(String::as_str).unwrap()
    }

    #[tokio::test]
    async fn bundles_arrive_in_order_across_batches() {
        let (tx, mut rx) = mpsc::channel::<ServerMessage>(16);
        tx.send(batch("r", &["a", "b"])).await.unwrap();
        tx.send(ServerMessage {
            payload: Some(ServerPayload::Ping(pb::Ping {
                nonce: 1,
                sent_ms: 0,
            })),
        })
        .await
        .unwrap();
        tx.send(batch("other", &["x"])).await.unwrap();
        tx.send(batch("r", &["c"])).await.unwrap();
        let out = load_setup_bundles(&mut rx, 3, "r", &CancellationToken::new())
            .await
            .unwrap();
        let tags: Vec<&str> = out.iter().map(|b| tag(b)).collect();
        assert_eq!(tags, ["a", "b", "c"]);
        assert_eq!(out[0].cookies.len(), 1);
        assert_eq!(out[0].cookies[0].header, b"sid=a");
        assert_eq!(out[0].cookies[0].url, "http://h/");
    }

    #[tokio::test]
    async fn bundles_beyond_the_promise_are_dropped() {
        let (tx, mut rx) = mpsc::channel::<ServerMessage>(16);
        tx.send(batch("r", &["a", "b", "c"])).await.unwrap();
        let out = load_setup_bundles(&mut rx, 2, "r", &CancellationToken::new())
            .await
            .unwrap();
        let tags: Vec<&str> = out.iter().map(|b| tag(b)).collect();
        assert_eq!(tags, ["a", "b"]);
    }

    #[tokio::test]
    async fn bundles_abort_is_cancelled() {
        let (tx, mut rx) = mpsc::channel::<ServerMessage>(16);
        tx.send(batch("r", &["a"])).await.unwrap();
        tx.send(ServerMessage {
            payload: Some(ServerPayload::Abort(pb::AbortRun {
                run_id: "r".into(),
                reason: String::new(),
            })),
        })
        .await
        .unwrap();
        let err = load_setup_bundles(&mut rx, 3, "r", &CancellationToken::new())
            .await
            .unwrap_err();
        assert!(matches!(err, WorkerError::Cancelled), "{err:?}");

        // 취소 토큰도 같다.
        let (_tx2, mut rx2) = mpsc::channel::<ServerMessage>(1);
        let cancel = CancellationToken::new();
        cancel.cancel();
        let err = load_setup_bundles(&mut rx2, 1, "r", &cancel)
            .await
            .unwrap_err();
        assert!(matches!(err, WorkerError::Cancelled), "{err:?}");
    }

    #[tokio::test]
    async fn bundles_stream_close_reports_counts() {
        let (tx, mut rx) = mpsc::channel::<ServerMessage>(16);
        tx.send(batch("r", &["a"])).await.unwrap();
        drop(tx);
        let err = load_setup_bundles(&mut rx, 3, "r", &CancellationToken::new())
            .await
            .unwrap_err();
        assert!(
            matches!(
                err,
                WorkerError::SetupBundlesIncomplete {
                    got: 1,
                    expected: 3
                }
            ),
            "{err:?}"
        );
        assert_eq!(err.to_string(), "setup bundles incomplete: got 1 of 3");
    }

    #[tokio::test]
    async fn zero_bundles_do_not_wait() {
        // 채널은 열린 채 비어 있다 — 기다리면 이 테스트는 멈춘다.
        let (_tx, mut rx) = mpsc::channel::<ServerMessage>(1);
        let out = tokio::time::timeout(
            Duration::from_secs(1),
            load_setup_bundles(&mut rx, 0, "r", &CancellationToken::new()),
        )
        .await
        .expect("0 bundles must not wait")
        .unwrap();
        assert!(out.is_empty());
    }

    #[test]
    fn register_message_accepts_bundles() {
        let r = register_message("w", "r", 1, "", "h", false);
        assert!(r.accepts_setup_bundles);
    }

    #[test]
    fn register_announces_checks_body() {
        let r = register_message("w", "r", 1, "", "h", false);
        assert!(r.checks_body);
        let idle = register_message("w", "", 1, "", "h", true);
        assert!(idle.checks_body);
    }

    #[test]
    fn register_announces_decodes_charset() {
        let r = register_message("w", "r", 1, "", "h", false);
        assert!(r.decodes_charset);
        let idle = register_message("w", "", 1, "", "h", true);
        assert!(idle.decodes_charset);
    }

    #[test]
    fn register_announces_collects_failure_fields() {
        let r = register_message("w", "r", 1, "", "h", false);
        assert!(r.collects_failure_fields);
        let idle = register_message("w", "", 1, "", "h", true);
        assert!(idle.collects_failure_fields);
    }

    #[test]
    fn register_announces_runs_request_mix() {
        let r = register_message("w", "r", 1, "", "h", false);
        assert!(r.runs_request_mix);
        let idle = register_message("w", "", 1, "", "h", true);
        assert!(idle.runs_request_mix);
    }

    #[test]
    fn register_announces_applies_connection_mode() {
        let r = register_message("w", "r", 1, "", "h", false);
        assert!(r.applies_connection_mode);
        let idle = register_message("w", "", 1, "", "h", true);
        assert!(idle.applies_connection_mode);
    }

    #[test]
    fn register_announces_counts_connections() {
        let r = register_message("w", "r", 1, "", "h", false);
        assert!(r.counts_connections);
        let idle = register_message("w", "", 1, "", "h", true);
        assert!(idle.counts_connections);
    }

    /// 이벤트의 이름·필드를 모두 글자로 모으는 subscriber.
    struct FieldCapture(Arc<Mutex<String>>);
    struct Collect<'a>(&'a mut String);
    impl tracing::field::Visit for Collect<'_> {
        fn record_debug(&mut self, f: &tracing::field::Field, v: &dyn std::fmt::Debug) {
            self.0.push_str(&format!("{}={:?} ", f.name(), v));
        }
    }
    impl tracing::Subscriber for FieldCapture {
        fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
            true
        }
        fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
            tracing::span::Id::from_u64(1)
        }
        fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
        fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
        fn event(&self, event: &tracing::Event<'_>) {
            let mut s = self.0.lock().unwrap();
            event.record(&mut Collect(&mut s));
            s.push('\n');
        }
        fn enter(&self, _: &tracing::span::Id) {}
        fn exit(&self, _: &tracing::span::Id) {}
    }

    fn secret_batch() -> ServerMessage {
        ServerMessage {
            payload: Some(ServerPayload::SetupBundleBatch(pb::SetupBundleBatch {
                run_id: "r".into(),
                bundles: vec![pb::SetupBundle {
                    values: HashMap::from([("k".to_string(), "SECRET_V".to_string())]),
                    cookies: vec![pb::SetCookie {
                        url: "http://SECRET_V/".into(),
                        header: b"sid=SECRET_V".to_vec(),
                    }],
                }],
            })),
        }
    }

    fn secret_dataset() -> ServerMessage {
        ServerMessage {
            payload: Some(ServerPayload::DatasetBatch(pb::DatasetBatch {
                run_id: "r".into(),
                rows: vec![pb::DatasetRow {
                    values: HashMap::from([("k".to_string(), "SECRET_V".to_string())]),
                }],
                binding_index: 0,
            })),
        }
    }

    #[test]
    fn inbound_logs_never_contain_payload_values() {
        let text = Arc::new(Mutex::new(String::new()));
        let guard = tracing::subscriber::set_default(FieldCapture(text.clone()));
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        rt.block_on(async {
            // 전달 펌프: 값이 든 두 종류.
            let (fwd_tx, _fwd_rx) = mpsc::channel::<ServerMessage>(8);
            let (out_tx, _out_rx) = mpsc::channel::<WorkerMessage>(8);
            forward_inbound(
                tokio_stream::iter(vec![Ok(secret_batch()), Ok(secret_dataset())]),
                fwd_tx,
                Arc::new(AtomicBool::new(false)),
                out_tx.downgrade(),
                CancellationToken::new(),
            )
            .await;
            // 배정 기다리기: 배정 아닌 메시지가 먼저 온다.
            let mut stream = tokio_stream::iter(vec![Ok::<_, tonic::Status>(secret_batch())]);
            let (tx, _rx) = mpsc::channel::<WorkerMessage>(8);
            let err = wait_for_assignment(&mut stream, &tx, &CancellationToken::new(), None)
                .await
                .unwrap_err();
            assert!(matches!(err, WorkerError::NoAssignment), "{err:?}");
        });
        drop(guard);
        let text = text.lock().unwrap().clone();
        assert!(!text.contains("SECRET_V"), "값이 로그에 나왔다: {text}");
        assert!(text.contains("setup_bundle_batch"), "{text}");
        assert!(text.contains("dataset_batch"), "{text}");
        // `header`는 `Vec<u8>`라 Debug가 숫자로 찍힌다 — 글자 검사로는 안 보이니 숫자 꼴도 본다.
        let header_debug = format!("{:?}", b"sid=SECRET_V".to_vec());
        assert!(
            !text.contains(&header_debug),
            "쿠키 헤더가 로그에 나왔다: {text}"
        );
        assert!(
            !text.contains("115, 105, 100"),
            "쿠키 헤더가 로그에 나왔다: {text}"
        );
    }

    /// 배정 전에 거절당하면 사유가 부하기 로그에 남는다(제어 글자는 바꿔서).
    #[test]
    fn abort_reason_is_logged_sanitized_while_waiting_for_assignment() {
        let text = Arc::new(Mutex::new(String::new()));
        let guard = tracing::subscriber::set_default(FieldCapture(text.clone()));
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let err = rt.block_on(async {
            let abort = ServerMessage {
                payload: Some(ServerPayload::Abort(pb::AbortRun {
                    run_id: String::new(),
                    reason: "authentication failed\u{1b}[31m for w1".into(),
                })),
            };
            let mut stream = tokio_stream::iter(vec![Ok::<_, tonic::Status>(abort)]);
            let (tx, _rx) = mpsc::channel::<WorkerMessage>(8);
            wait_for_assignment(&mut stream, &tx, &CancellationToken::new(), None)
                .await
                .unwrap_err()
        });
        drop(guard);
        assert_eq!(
            err.abort_reason(),
            Some("authentication failed\u{FFFD}[31m for w1")
        );
        let text = text.lock().unwrap().clone();
        assert!(
            text.contains("authentication failed\u{FFFD}[31m for w1"),
            "{text}"
        );
        assert!(
            !text.contains('\u{1b}'),
            "제어 글자가 그대로 찍혔다: {text:?}"
        );
        assert!(text.contains("abort"), "{text}");
    }

    #[test]
    fn payload_name_covers_every_kind() {
        assert_eq!(payload_name(&None), "none");
        assert_eq!(payload_name(&secret_batch().payload), "setup_bundle_batch");
        assert_eq!(payload_name(&secret_dataset().payload), "dataset_batch");
    }
}
