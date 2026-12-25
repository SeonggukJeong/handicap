mod health;

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use anyhow::Context;
use clap::Args as ClapArgs;
use handicap_engine::{
    BindingPolicy, ConnectionMode, DataSet, EngineError, MetricFlush, RampDown, RunClock, RunPlan,
    Scenario, SetupBundle, mix, request_mix, run_scenario, run_scenario_open_loop,
    run_scenario_request_mix, run_scenario_vu_curve,
};
use handicap_proto::run_duration_secs;
use handicap_proto::v1 as pb;
pub use handicap_worker_core::pool_status;
use handicap_worker_core::pool_status::{
    FailReason, PROBE_TIMEOUT, PoolEvent, RUN_ID_MAX_CHARS, SCENARIO_NAME_MAX_CHARS, classify,
    desktop_retry_delay, probe_first, sanitize_clip, tcp_reachable,
};
use handicap_worker_core::{
    RegisterOpts, RetryPolicy, WorkerError, WorkerLink, connect_and_register_opts,
    connect_with_backoff, load_datasets, load_setup_bundles,
};
use pb::server_message::Payload as ServerPayload;
use pb::worker_message::Payload as WorkerPayload;
use pb::{
    ActiveVuSample, BranchStat, ErrorKindStat, FailureKinds, GroupStat, LoopExitStat, LoopStat,
    MetricBatch, MetricWindow, PhaseStat, RunStatus, WorkerMessage,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use tracing::{debug, info, warn};
use tracing_subscriber::EnvFilter;

/// Worker CLI 인자 — lib이 단일 소스. worker 바이너리(`main.rs`)는 `#[command(flatten)]`로,
/// 컨트롤러 멀티콜(`controller worker …`)은 `Cmd::Worker(WorkerArgs)`로 같은 구조체를 재사용한다.
#[derive(Debug, ClapArgs)]
pub struct WorkerArgs {
    #[arg(long)]
    pub controller: String,
    /// Run id to execute (legacy single-run mode). Omit to run in pool mode.
    #[arg(long)]
    pub run_id: Option<String>,
    /// Explicit worker id. If omitted (K8s Indexed Job), derived from
    /// JOB_COMPLETION_INDEX as "{run_id}-w{index}". (A3a spec §7.2.)
    /// In pool mode: derived as a random ULID if omitted (R12).
    #[arg(long)]
    pub worker_id: Option<String>,
    #[arg(long, default_value = "1000")]
    pub capacity_vus: u32,
    // SECURITY: never `?args`-debug-dump this struct — the token would leak in logs. Log explicit fields + token_set.
    /// Shared preshared key for the controller (LAN). Omit if controller has no --worker-token.
    #[arg(long)]
    pub token: Option<String>,
}

/// Install the worker's tracing subscriber (fmt + EnvFilter, default "info").
/// Called once by the worker bin OR the controller's `worker` subcommand arm —
/// NOT by `run()` (avoids a double global-subscriber set panic when the same
/// process also booted the controller; in practice the worker subcommand is a
/// fresh process, but keeping init out of `run()` makes that structural).
pub fn init_worker_tracing() {
    tracing_subscriber::fmt()
        .with_env_filter(quiet_cookie_log(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        ))
        .init();
}

/// 필터에 쿠키 라이브러리 로그를 `info`로 묶는 지시문을 더한다 — 쿠키 값이 `debug`에 남지 않게.
pub fn quiet_cookie_log(base: EnvFilter) -> EnvFilter {
    handicap_engine::QUIET_COOKIE_LOG.iter().fold(base, |f, d| {
        f.add_directive(d.parse().expect("valid directive"))
    })
}

/// 부하를 시작하기 전에 끝내는 길(맞지 않는 요청별 목표, 데이터셋·준비 결과 적재 중 중단/실패): 마지막
/// `RunStatus`를 보내고 스트림을 정리한다. `Aborted`는 정상 종료라 `shutdown`을 세운다(끊김이 debug로
/// 찍힌다). 적재 중 `Failed`는 이미 끊긴 진짜 비정상이라 세우지 않는다(warn 유지, worker-core CLAUDE.md).
/// 연결이 살아 있는 `Failed`는 호출자가 먼저 세운다.
/// `signal_task`는 호출자 소유라 여기서 건드리지 않는다.
async fn finish_before_load(
    tx: mpsc::Sender<WorkerMessage>,
    shutdown: &std::sync::atomic::AtomicBool,
    inbound_fwd: handicap_worker_core::client::ForwarderTask,
    run_id: &str,
    status: pb::run_status::Phase,
    message: String,
) -> anyhow::Result<()> {
    if status == pb::run_status::Phase::Aborted {
        shutdown.store(true, Ordering::Relaxed);
    }
    let msg = WorkerMessage {
        payload: Some(WorkerPayload::RunStatus(RunStatus {
            run_id: run_id.to_string(),
            phase: status as i32,
            message,
        })),
    };
    let _ = tx.send(msg).await;
    drop(tx);
    let _ = tokio::time::timeout(Duration::from_secs(2), inbound_fwd).await;
    Ok(())
}

/// Spawn the SIGTERM handler task. Installs the signal handler BEFORE
/// connect_with_backoff so a K8s pod-termination signal during the initial
/// backoff sleep is caught and cancels the token instead of killing the process.
fn spawn_sigterm(cancel: CancellationToken) -> tokio::task::JoinHandle<()> {
    let cancel_for_signal = cancel;
    tokio::spawn(async move {
        #[cfg(unix)]
        {
            use tokio::signal::unix::{SignalKind, signal};
            let mut sigterm = match signal(SignalKind::terminate()) {
                Ok(s) => s,
                Err(e) => {
                    tracing::warn!(error = %e, "failed to install SIGTERM handler");
                    return;
                }
            };
            if sigterm.recv().await.is_some() {
                tracing::info!("SIGTERM received, cancelling run");
                cancel_for_signal.cancel();
            }
        }
        #[cfg(windows)]
        {
            match tokio::signal::ctrl_c().await {
                Ok(()) => {
                    tracing::info!("Ctrl-C received, cancelling run");
                    cancel_for_signal.cancel();
                }
                Err(e) => tracing::warn!(error = %e, "failed to install Ctrl-C handler"),
            }
        }
    })
}

/// Pool worker id: explicit --worker-id wins, else a fresh random ULID (R12).
/// run_pool calls this once outside its loop so the same id is reused for
/// every reconnect within the process lifetime.
fn resolve_pool_worker_id(explicit: Option<String>) -> String {
    explicit.unwrap_or_else(|| ulid::Ulid::new().to_string())
}

/// A pool worker's control state is persisted only when it has a stable,
/// operator-assigned id (`--worker-id`); an auto-generated random ULID is
/// ephemeral (LAN ops persistence). Mirrors `resolve_pool_worker_id`'s
/// explicit-wins rule.
fn worker_id_is_stable(explicit: &Option<String>) -> bool {
    explicit.is_some()
}

/// Best-effort machine hostname for pool dashboard display. Empty on
/// failure / non-UTF8 (display-only; never load-bearing).
pub fn resolve_hostname() -> String {
    gethostname::gethostname()
        .to_str()
        .map(str::to_owned)
        .unwrap_or_default()
}

/// 할당의 시계 값으로 기록 시계를 만든다. 값 없음 = 옛 컨트롤러 → 벽시계 + 밀기.
fn run_clock_for(a: &pb::RunAssignment, skew_ms: i64) -> RunClock {
    RunClock::new(skew_ms, a.clock_offset_ms)
}

/// 「맞췄다」고 알릴 값 — 시계가 실제로 맞춰졌을 때만(범위 밖 값은 벽시계로 되돌아간다).
fn aligned_offset(a: &pb::RunAssignment, clock: &RunClock) -> Option<i64> {
    a.clock_offset_ms.filter(|_| clock.is_aligned())
}

/// Execute a single run assignment: parse scenario, load datasets, run engine,
/// send terminal RunStatus. Ownership: the caller (run/run_pool) owns
/// signal_task — execute_assignment does NOT hold or abort it.
///
/// `worker_id` is the resolved id for this process (used in MetricBatch).
/// `run_cancel` is the token the engine and abort_listener watch. For
/// run_pool, pass cancel.child_token() so per-run abort doesn't kill the
/// process-level SIGTERM token. For legacy run(), pass cancel.clone().
async fn execute_assignment(
    link: WorkerLink,
    worker_id: String,
    run_cancel: CancellationToken,
) -> anyhow::Result<()> {
    let assignment = link.assignment;
    let run_id = assignment.run_id.clone();
    let wants_health = assignment.wants_health;
    let wants_reported_through = assignment.wants_reported_through;
    let wants_connection_seconds = assignment.wants_connection_seconds;
    // 한 번만 만들어 엔진 계획과 부하기 상태에 같이 넘긴다 — 두 번 만들면 기준이 달라진다.
    let run_clock = run_clock_for(&assignment, handicap_worker_core::clock::skew_ms());
    if let Some(o) = aligned_offset(&assignment, &run_clock) {
        info!(clock_offset_ms = o, "기록 시계를 컨트롤러에 맞춤");
    }
    let tx = link.tx;
    let mut inbound_rx = link.inbound_rx;
    let inbound_fwd = link.inbound_fwd;
    // Lets the inbound forwarder log the end-of-run stream close at debug rather
    // than warn once we begin shutting down (set before each terminal drop(tx)).
    let shutdown = link.shutdown;

    let scenario: Scenario =
        Scenario::from_yaml(&assignment.scenario_yaml).context("parse scenario YAML")?;
    let scenario = Arc::new(scenario);
    let profile = assignment.profile.expect("assignment must include profile");

    // 데이터셋·준비 결과를 받기 전에 본다 — 맞지 않으면 기다릴 것이 없다.
    let own_arrivals = match own_arrivals(&profile, &scenario) {
        Ok(own) => own,
        Err(e) => {
            let emsg = handicap_engine::log_safe_text(&e);
            warn!(run_id = %run_id, error = %emsg, "request mix rejected before load");
            shutdown.store(true, Ordering::Relaxed);
            return finish_before_load(
                tx,
                &shutdown,
                inbound_fwd,
                &run_id,
                pb::run_status::Phase::Failed,
                emsg,
            )
            .await;
        }
    };

    // Wire env and ramp_up from the assignment into RunPlan.
    let env: BTreeMap<String, String> = assignment.env.clone().into_iter().collect();

    // Data-binding loading stage (spec §7.3): if the assignment carries a binding,
    // drain DatasetBatch messages until we have row_count rows, THEN start the
    // engine. An abort/cancel during loading exits cleanly; an early stream close
    // is a failure.
    //
    // This block MUST come before spawning `abort_listener` (which moves
    // `inbound_rx`) and before spawning `forwarder` (so early-return arms don't
    // need to clean up either task).
    // Prefer the new repeated field 10 (data_bindings); fall back to the legacy
    // single field 5 (data_binding) wrapped as a 1-element list. Old controllers
    // send field 5 only — this fallback keeps that path byte-identical until the
    // controller writes field 10 (Task 5).
    let bindings: Vec<&pb::DataBinding> = if !assignment.data_bindings.is_empty() {
        assignment.data_bindings.iter().collect()
    } else {
        assignment.data_binding.iter().collect()
    };
    // A binding with row_count == 0 carries no data; the whole-empty case yields an
    // empty datasets Vec (no stream to drain), matching the legacy `None` path
    // byte-for-byte. Do NOT relax this to `!bindings.is_empty()` — that would promise
    // the engine more buckets than load_datasets drains (length mismatch).
    let datasets: Vec<Arc<DataSet>> = if bindings.iter().any(|b| b.row_count > 0) {
        let expected: Vec<u64> = bindings.iter().map(|b| b.row_count).collect();
        let total: u64 = expected.iter().sum();
        info!(bindings = bindings.len(), rows = total, run_id = %run_id, "loading datasets before run");
        match load_datasets(&mut inbound_rx, &expected, &run_id, &run_cancel).await {
            Ok(all_rows) => bindings
                .iter()
                .zip(all_rows)
                .map(|(b, rows)| {
                    Arc::new(DataSet {
                        policy: map_policy(b.policy),
                        seed: b.seed,
                        rows,
                    })
                })
                .collect(),
            Err(WorkerError::Cancelled) => {
                info!(run_id = %run_id, "aborted during dataset load");
                return finish_before_load(
                    tx,
                    &shutdown,
                    inbound_fwd,
                    &run_id,
                    pb::run_status::Phase::Aborted,
                    String::new(),
                )
                .await;
            }
            Err(e) => {
                // Stream closed early (e.g. controller crash mid-stream).
                let emsg = e.to_string();
                tracing::warn!(run_id = %run_id, error = %emsg, "dataset load failed");
                return finish_before_load(
                    tx,
                    &shutdown,
                    inbound_fwd,
                    &run_id,
                    pb::run_status::Phase::Failed,
                    emsg,
                )
                .await;
            }
        }
    } else {
        Vec::new()
    };

    // 준비 결과 벌(setup-share): 데이터셋 행 뒤, `abort_listener`가 `inbound_rx`를 가져가기 전.
    // 0이면 기다리지 않는다(옛 컨트롤러·키 없는 run).
    let setup_bundles = if assignment.setup_bundle_count > 0 {
        info!(
            bundles = assignment.setup_bundle_count,
            run_id = %run_id,
            "receiving setup bundles before run"
        );
        match load_setup_bundles(
            &mut inbound_rx,
            assignment.setup_bundle_count,
            &run_id,
            &run_cancel,
        )
        .await
        {
            Ok(b) => b,
            Err(WorkerError::Cancelled) => {
                info!(run_id = %run_id, "aborted during setup bundle load");
                return finish_before_load(
                    tx,
                    &shutdown,
                    inbound_fwd,
                    &run_id,
                    pb::run_status::Phase::Aborted,
                    String::new(),
                )
                .await;
            }
            Err(e) => {
                let emsg = e.to_string();
                tracing::warn!(run_id = %run_id, error = %emsg, "setup bundle load failed");
                return finish_before_load(
                    tx,
                    &shutdown,
                    inbound_fwd,
                    &run_id,
                    pb::run_status::Phase::Failed,
                    emsg,
                )
                .await;
            }
        }
    } else {
        Vec::new()
    };

    let is_open_loop = proto_is_open_loop(&profile);
    let is_vu_curve = proto_is_vu_curve(&profile);

    let plan = to_run_plan(
        &profile,
        assignment.vu_count,
        assignment.vu_offset,
        assignment.shard_index,
        env,
        datasets,
        run_clock,
        setup_bundles,
        assignment.failure_field_limits.as_ref(),
    );
    info!(
        vus = plan.vus,
        duration_s = plan.duration.as_secs(),
        ramp_up_s = profile.ramp_up_seconds,
        "starting engine run"
    );

    // 엔진 시작 전에 띄운다 — 부하가 시작되는 순간부터 재야 한다.
    let health = wants_health
        .then(|| health::start(tx.clone(), run_id.clone(), worker_id.clone(), run_clock));

    let (win_tx, mut win_rx) = mpsc::channel::<MetricFlush>(32);

    let run_id_for_forwarder = run_id.clone();
    let worker_id_for_forwarder = worker_id.clone();
    let tx_metric = tx.clone();
    let forwarder = tokio::spawn(async move {
        'forward: while let Some(flush) = win_rx.recv().await {
            for msg in flush_to_messages(
                flush,
                &run_id_for_forwarder,
                &worker_id_for_forwarder,
                wants_reported_through,
                wants_connection_seconds,
            ) {
                if tx_metric.send(msg).await.is_err() {
                    debug!("controller stream closed mid-run, dropping batch");
                    break 'forward;
                }
            }
        }
    });

    // Abort listener: watch inbound messages for AbortRun addressed to our run.
    // Reuses run_cancel — SIGTERM and an inbound AbortRun both cancel the
    // in-flight scenario via the same token, which the engine watches for
    // `EngineError::Aborted` → Phase::Aborted.
    let abort_listener = tokio::spawn(abort_listener_loop(
        inbound_rx,
        run_id.clone(),
        run_cancel.clone(),
    ));

    // `run_duration_secs`가 길이를 고르는 순서와 같다.
    let run_res = if let Some(own) = own_arrivals {
        let start_at_ms = profile.request_mix.as_ref().and_then(|m| m.start_at_ms);
        run_scenario_request_mix(scenario, plan, own, start_at_ms, win_tx, run_cancel).await
    } else if is_vu_curve {
        run_scenario_vu_curve(scenario, plan, win_tx, run_cancel).await
    } else if is_open_loop {
        run_scenario_open_loop(scenario, plan, win_tx, run_cancel).await
    } else {
        run_scenario(scenario, plan, win_tx, run_cancel).await
    };

    // Clean up the abort listener — it may still be blocked on recv().
    abort_listener.abort();
    abort_listener.await.ok();
    // signal_task is NOT aborted here — caller owns it.

    forwarder.await.ok();

    // 마지막 상태 줄까지 보낸 뒤 RunStatus를 보낸다.
    if let Some(h) = health {
        h.finish().await;
    }

    // Phase::Aborted signals the controller to mark the run as aborted (matching
    // the REST abort path). The store's set_status has a guard against overwriting
    // an already-aborted row, so this is idempotent.
    if matches!(&run_res, Err(EngineError::Aborted)) {
        info!(run_id = %run_id, "run aborted");
    } else if let Err(e) = &run_res {
        tracing::warn!(run_id = %run_id, error = %handicap_engine::log_safe_text(e), "run failed");
    }
    let (phase, message) = phase_for_result(&run_res);
    let msg = WorkerMessage {
        payload: Some(WorkerPayload::RunStatus(RunStatus {
            run_id: run_id.clone(),
            phase,
            message,
        })),
    };
    let _ = tx.send(msg).await;

    // Drop the sender explicitly: the gRPC client's ReceiverStream drains the
    // buffered message first, then signals HTTP/2 END_STREAM. HTTP/2 guarantees
    // the DATA frame (final RunStatus) arrives before END_STREAM on the same
    // stream. We then wait, capped at 2s, for `inbound_fwd` (the controller
    // closing its leg). The controller releases its copy of our stream's sender
    // once we report our end phase and removes the run entry at finalization. A
    // worker whose report is not the last closes at once; the last reporter's leg
    // closes only after the controller finishes finalization (status write and
    // report build). 2s is the upper bound. `inbound_fwd` is a `ForwarderTask`
    // moved into the timeout: when the wait expires (or this future is dropped)
    // the forwarder is aborted, not detached.
    shutdown.store(true, Ordering::Relaxed);
    drop(tx);
    let _ = tokio::time::timeout(Duration::from_secs(2), inbound_fwd).await;
    info!("worker done");
    Ok(())
}

/// Legacy single-run (non-pool): controller spawns with --run-id.
pub async fn run(args: WorkerArgs) -> anyhow::Result<()> {
    let run_id = args.run_id.clone().expect("legacy run() requires --run-id");
    let worker_id = resolve_worker_id(
        args.worker_id.clone(),
        &run_id,
        std::env::var("JOB_COMPLETION_INDEX").ok(),
    );
    info!(
        version = env!("CARGO_PKG_VERSION"),
        controller = %args.controller,
        run_id = ?args.run_id,
        capacity_vus = args.capacity_vus,
        token_set = args.token.is_some(),
        %worker_id,
        "worker starting"
    );

    let cancel = CancellationToken::new();
    let signal_task = spawn_sigterm(cancel.clone());
    let hostname = resolve_hostname();

    let link = match connect_with_backoff(
        &args.controller,
        &worker_id,
        &run_id,
        args.capacity_vus,
        args.token.as_deref().unwrap_or(""),
        &hostname,
        false,
        cancel.clone(),
        RetryPolicy::StopOnAbort,
    )
    .await
    {
        Ok(link) => link,
        Err(WorkerError::Cancelled) => {
            // SIGTERM during connect: exit cleanly (no run was ever started,
            // so there's nothing to report back to the controller).
            info!("SIGTERM during connect, exiting cleanly");
            signal_task.abort();
            return Ok(());
        }
        Err(e) => return Err(anyhow::Error::from(e).context("connect_with_backoff")),
    };

    let res = execute_assignment(link, worker_id, cancel.clone()).await;
    signal_task.abort();
    // 이 오류는 `main`(`Error: {:?}`)과 in-process 부하기(`error = ?e`)가 그대로 찍는다 — 엔진
    // 오류의 값이 실리지 않게 로그 글로 바꿔 돌려준다.
    res.map_err(|e| anyhow::Error::msg(assignment_error_log_text(&e)))
}

/// Pool mode: register idle (empty run_id), wait for assignment, execute,
/// then reconnect to become idle again (reconnect-per-run, R1).
pub async fn run_pool(args: WorkerArgs) -> anyhow::Result<()> {
    let cancel = CancellationToken::new(); // process-level (SIGTERM)
    let signal_task = spawn_sigterm(cancel.clone());
    let res = run_pool_until(args, cancel).await;
    signal_task.abort();
    res
}

/// Pool loop with an externally owned cancel token (no signal handler
/// installed) — used by `run_pool` (SIGTERM) and the desktop shell.
pub async fn run_pool_until(args: WorkerArgs, cancel: CancellationToken) -> anyhow::Result<()> {
    let worker_id = resolve_pool_worker_id(args.worker_id.clone());
    let stable = worker_id_is_stable(&args.worker_id);
    let token = args.token.as_deref().unwrap_or("");
    let hostname = resolve_hostname();
    info!(version = env!("CARGO_PKG_VERSION"), %worker_id, "pool worker starting (idle)");
    loop {
        if cancel.is_cancelled() {
            break;
        }
        match connect_with_backoff(
            &args.controller,
            &worker_id,
            "",
            args.capacity_vus,
            token,
            &hostname,
            stable,
            cancel.clone(),
            RetryPolicy::RetryAll,
        )
        .await
        {
            Ok(link) => {
                let run_cancel = cancel.child_token(); // per-run (abort cancels only this)
                if let Err(e) = execute_assignment(link, worker_id.clone(), run_cancel).await {
                    warn!(
                        error = %assignment_error_log_text(&e),
                        "pool assignment ended with error; back to idle"
                    );
                }
                // After assignment ends, loop back to reconnect and idle-register again
                // (reconnect-per-run).
            }
            Err(WorkerError::Cancelled) => break,
            Err(e) => {
                warn!(error = %e, "pool connect failed; retrying");
            }
        }
    }
    info!("pool worker exiting");
    Ok(())
}

/// 데스크톱 부하기가 접속할 풀 컨트롤러. 후보 IP마다 같은 포트를 시도한다.
pub struct PoolTarget {
    pub ips: Vec<std::net::Ipv4Addr>,
    pub port: u16,
    pub token: String,
    pub worker_id: String,
    pub capacity_vus: u32,
}

impl std::fmt::Debug for PoolTarget {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PoolTarget")
            .field("ips", &self.ips)
            .field("port", &self.port)
            .field("token", &"[REDACTED]")
            .field("worker_id", &self.worker_id)
            .field("capacity_vus", &self.capacity_vus)
            .finish()
    }
}

/// 취소 토큰이 울리면 `true`, `dur`이 먼저 지나면 `false`.
async fn sleep_or_cancel(dur: Duration, cancel: &CancellationToken) -> bool {
    tokio::select! {
        _ = cancel.cancelled() => true,
        _ = tokio::time::sleep(dur) => false,
    }
}

/// 이유가 직전과 달라졌을 때만 warn, 같으면 debug(영영 재시도하는 루프가 같은 경고를 반복하지 않게).
fn log_failure(last: &mut Option<FailReason>, reason: &FailReason, msg: &str) {
    if last.as_ref() == Some(reason) {
        debug!(?reason, "{msg}");
    } else {
        warn!(?reason, "{msg}");
        *last = Some(reason.clone());
    }
}

/// 배정 하나의 `RunStarted` 사건.
fn run_started_event(a: &pb::RunAssignment) -> PoolEvent {
    PoolEvent::RunStarted {
        run_id: sanitize_clip(&a.run_id, RUN_ID_MAX_CHARS),
        scenario_name: Scenario::from_yaml(&a.scenario_yaml)
            .ok()
            .map(|s| sanitize_clip(&s.name, SCENARIO_NAME_MAX_CHARS)),
    }
}

/// 수락 전에 이 이유로 실패한 후보는 다음 탐침에서 뺀다(닿지 않은 후보는 빼지 않는다).
fn excludes_candidate(reason: &FailReason) -> bool {
    !matches!(reason, FailReason::Unreachable)
}

/// 데스크톱 전용 풀 루프: 사이클마다 IP 탐침 → 접속 → 배정 실행, 실패해도 포기하지 않고
/// 1·2·4·8s 간격으로 다시 시도하며 상태 사건을 `events`로 알린다. `cancel`이 울리면 반환한다.
/// 서버의 `Disconnect`(제외)는 호출자 토큰의 자식 토큰만 취소되는 것으로 알아본다.
pub async fn run_pool_desktop(
    target: PoolTarget,
    cancel: CancellationToken,
    events: pool_status::EventSink,
) -> anyhow::Result<()> {
    run_pool_desktop_with(target, cancel, events, tcp_reachable).await
}

/// `run_pool_desktop`과 같고, 탐침의 연결 함수만 주입받는다(테스트용).
#[doc(hidden)]
pub async fn run_pool_desktop_with<F, Fut>(
    target: PoolTarget,
    cancel: CancellationToken,
    events: pool_status::EventSink,
    reachable: F,
) -> anyhow::Result<()>
where
    F: Fn(std::net::SocketAddr) -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    let PoolTarget {
        ips,
        port,
        token,
        worker_id,
        capacity_vus,
    } = target;
    let hostname = resolve_hostname();
    let addrs: Vec<std::net::SocketAddr> = ips
        .iter()
        .map(|ip| std::net::SocketAddr::from((*ip, port)))
        .collect();
    let mut attempt = 0usize;
    let mut last_reason: Option<FailReason> = None;
    // 수락 전에 틀린 상대로 판명된 후보. 전부 빠졌거나, 남은 후보 중 아무도 응답하지 않으면 비운다.
    let mut excluded: std::collections::HashSet<std::net::SocketAddr> =
        std::collections::HashSet::new();
    info!(version = env!("CARGO_PKG_VERSION"), %worker_id, "desktop pool worker starting");
    loop {
        if cancel.is_cancelled() {
            break;
        }
        events(PoolEvent::Probing {
            candidates: addrs.len(),
        });
        let mut round: Vec<std::net::SocketAddr> = addrs
            .iter()
            .copied()
            .filter(|a| !excluded.contains(a))
            .collect();
        if round.is_empty() {
            excluded.clear();
            round = addrs.clone();
        }
        let probed = tokio::select! {
            _ = cancel.cancelled() => break,
            p = probe_first(&round, PROBE_TIMEOUT, &reachable) => p,
        };
        let Some(addr) = probed else {
            if round.len() < addrs.len() {
                excluded.clear();
            }
            let d = desktop_retry_delay(attempt);
            log_failure(
                &mut last_reason,
                &FailReason::Unreachable,
                "desktop pool unreachable",
            );
            events(PoolEvent::AttemptFailed {
                reason: FailReason::Unreachable,
                retry_in: d,
            });
            if sleep_or_cancel(d, &cancel).await {
                break;
            }
            attempt += 1;
            continue;
        };

        let child = cancel.child_token();
        let accepted = std::sync::atomic::AtomicBool::new(false);
        let on_accepted = || {
            accepted.store(true, Ordering::SeqCst);
            events(PoolEvent::Accepted { addr });
        };
        let url = format!("http://{addr}");
        let register = connect_and_register_opts(
            &url,
            &worker_id,
            "",
            capacity_vus,
            &token,
            &hostname,
            true,
            &child,
            RegisterOpts {
                connect_timeout: Some(PROBE_TIMEOUT),
                on_accepted: Some(&on_accepted),
            },
        );
        let res = tokio::select! {
            biased;
            r = register => r,
            _ = cancel.cancelled() => break,
        };
        match res {
            Ok(link) => {
                attempt = 0;
                last_reason = None;
                excluded.clear();
                events(run_started_event(&link.assignment));
                if let Err(e) =
                    execute_assignment(link, worker_id.clone(), child.child_token()).await
                {
                    warn!(
                        error = %assignment_error_log_text(&e),
                        "desktop pool assignment ended with error; back to idle"
                    );
                }
                if cancel.is_cancelled() {
                    break;
                }
                if child.is_cancelled() {
                    events(PoolEvent::Excluded);
                    break;
                }
                events(PoolEvent::RunEnded);
            }
            Err(e) => {
                if cancel.is_cancelled() {
                    break;
                }
                if child.is_cancelled() {
                    events(PoolEvent::Excluded);
                    break;
                }
                let reason = classify(&e);
                let d = if accepted.load(Ordering::SeqCst) {
                    attempt = 0;
                    last_reason = None;
                    excluded.clear();
                    log_failure(&mut last_reason, &reason, "desktop pool session lost");
                    let d = desktop_retry_delay(0);
                    events(PoolEvent::SessionLost { reason });
                    d
                } else {
                    if excludes_candidate(&reason) {
                        excluded.insert(addr);
                    }
                    log_failure(&mut last_reason, &reason, "desktop pool attempt failed");
                    let d = desktop_retry_delay(attempt);
                    events(PoolEvent::AttemptFailed {
                        reason,
                        retry_in: d,
                    });
                    d
                };
                if sleep_or_cancel(d, &cancel).await {
                    break;
                }
                attempt += 1;
            }
        }
    }
    info!("desktop pool worker exiting");
    Ok(())
}

/// Routing: run_id present → legacy single-run, absent → pool mode (R1).
pub async fn run_dispatch(args: WorkerArgs) -> anyhow::Result<()> {
    if should_run_pool(&args) {
        run_pool(args).await
    } else {
        run(args).await
    }
}

/// Pure predicate: true when args indicate pool mode (no --run-id).
fn should_run_pool(args: &WorkerArgs) -> bool {
    args.run_id.is_none()
}

/// Map a proto `DataBinding.policy` discriminant to the engine `BindingPolicy`.
/// An unknown value means a controller/worker version mismatch. Controller and
/// worker are co-deployed from one build, so an unknown discriminant is a mis-deploy
/// rather than a data error — panicking surfaces it loudly (a graceful fallback would
/// silently apply the wrong policy).
fn map_policy(policy: i32) -> BindingPolicy {
    match pb::data_binding::Policy::try_from(policy) {
        Ok(pb::data_binding::Policy::PerVu) => BindingPolicy::PerVu,
        Ok(pb::data_binding::Policy::IterSequential) => BindingPolicy::IterSequential,
        Ok(pb::data_binding::Policy::IterRandom) => BindingPolicy::IterRandom,
        Ok(pb::data_binding::Policy::Unique) => BindingPolicy::Unique,
        _ => unreachable!(
            "proto DataBinding.policy {policy} not mapped — controller/worker version mismatch"
        ),
    }
}

/// Open-loop when fixed rate OR a non-empty stage curve OR a request mix is set (S-D §3.5
/// predicate, proto side). Empty `stages` ≡ absent.
fn proto_is_open_loop(p: &pb::Profile) -> bool {
    p.target_rps.is_some() || !p.stages.is_empty() || p.request_mix.is_some()
}

/// 요청별 목표 run에서 이 부하기가 보낼 도착. 다른 부하 방식이면 `None`, 받은 계획이 시나리오와
/// 맞지 않으면 오류.
fn own_arrivals(
    p: &pb::Profile,
    scenario: &Scenario,
) -> Result<Option<request_mix::OwnArrivals>, EngineError> {
    let Some(wire) = &p.request_mix else {
        return Ok(None);
    };
    let segments: Vec<request_mix::FlowSegment> = wire
        .segments
        .iter()
        .map(|s| request_mix::FlowSegment {
            duration_seconds: s.duration_seconds,
            start: s.start.clone(),
            end: s.end.clone(),
        })
        .collect();
    let flows = mix::main_mix(&scenario.steps).map_or(1, |(_, m)| m.flows.len());
    let index = wire.owner_index as usize;
    if !request_mix::check_wire(&segments, wire.repeat, &wire.owner_weights, index, flows) {
        return Err(EngineError::RequestMixMismatch);
    }
    Ok(Some(request_mix::OwnArrivals::new(
        &segments,
        wire.repeat,
        &wire.owner_weights,
        index,
    )))
}

/// Closed-loop VU curve when vu_stages is non-empty (spec §3.1). Empty ≡ absent.
fn proto_is_vu_curve(p: &pb::Profile) -> bool {
    !p.vu_stages.is_empty()
}

/// Graceful ramp-down cap (§B9): proto seconds → engine `Duration`. Absent
/// (field not set) → `None` (unbounded graceful drain, unchanged behavior).
fn proto_graceful_ramp_down(p: &pb::Profile) -> Option<Duration> {
    p.graceful_ramp_down_seconds
        .map(|s| Duration::from_secs(u64::from(s)))
}

/// E3: proto `optional uint32`(초) → 엔진 `Option<Duration>`. 부재 = 미설정.
/// `Some(0)`은 `None`으로 접는다 — reqwest는 0을 즉시-실패 타임아웃으로 설치하므로
/// 신뢰 경계에서 막는다(`http_timeout_seconds == 0 → 30` 방어와 같은 이유).
fn proto_connect_timeout(p: &pb::Profile) -> Option<std::time::Duration> {
    p.connect_timeout_seconds
        .filter(|s| *s > 0)
        .map(|s| std::time::Duration::from_secs(u64::from(s)))
}

/// proto `Profile` + shard 배정 → 엔진 `RunPlan`.
///
/// `execute_assignment`에서 추출한 순수 매핑이라 18필드를 단위 테스트로
/// 잠글 수 있다(추출 전엔 0건이었다). `profile`은 참조 — 호출부가 리터럴
/// 뒤에서 `profile.ramp_up_seconds`를 로그로 다시 읽기 때문이다.
#[allow(clippy::too_many_arguments)]
fn to_run_plan(
    profile: &pb::Profile,
    vu_count: u32,
    vu_offset: u32,
    shard_index: u32,
    env: BTreeMap<String, String>,
    data_bindings: Vec<Arc<DataSet>>,
    clock: RunClock,
    setup_bundles: Vec<Arc<SetupBundle>>,
    failure_field_limits: Option<&pb::FailureFieldLimits>,
) -> RunPlan {
    RunPlan {
        clock,
        vus: vu_count,
        ramp_up: Duration::from_secs(profile.ramp_up_seconds.into()),
        duration: Duration::from_secs(run_duration_secs(profile)),
        env,
        loop_breakdown_cap: profile.loop_breakdown_cap,
        vu_offset,
        shard_index,
        // N independent bindings: field 10 (data_bindings) when present, else the
        // legacy field-5 binding as a 1-element list. 로딩은 호출부
        // (`execute_assignment`)가 하고 여기엔 결과만 전달된다.
        data_bindings,
        // proto default 0 (absent field from an old controller) → fall back to 30s
        // so the byte-identical invariant holds; current controllers send 1..=600.
        http_timeout: Duration::from_secs(u64::from(if profile.http_timeout_seconds == 0 {
            30
        } else {
            profile.http_timeout_seconds
        })),
        think_time: profile.think_time.map(|t| handicap_engine::ThinkTime {
            min_ms: t.min_ms,
            max_ms: t.max_ms,
        }),
        think_seed: profile.think_seed,
        // Open-loop: proto optional uint32 → Option<u32>. Some(rps) selects the
        // open-loop execution path in the caller; None → closed-loop run_scenario.
        target_rps: profile.target_rps,
        max_in_flight: profile.max_in_flight,
        // S-D: map proto stages to engine Stage structs; empty → None (closed/fixed path).
        stages: if profile.stages.is_empty() {
            None
        } else {
            Some(
                profile
                    .stages
                    .iter()
                    .map(|s| handicap_engine::Stage {
                        target: s.target,
                        duration_seconds: s.duration_seconds,
                    })
                    .collect(),
            )
        },
        measure_phases: profile.measure_phases,
        // VU-curve: map proto vu_stages → engine Stage vec; empty → None (closed/flat path).
        vu_stages: if profile.vu_stages.is_empty() {
            None
        } else {
            Some(
                profile
                    .vu_stages
                    .iter()
                    .map(|s| handicap_engine::Stage {
                        target: s.target,
                        duration_seconds: s.duration_seconds,
                    })
                    .collect(),
            )
        },
        ramp_down: if profile.ramp_down_immediate {
            RampDown::Immediate
        } else {
            RampDown::Graceful
        },
        // §B9: graceful ramp-down 상한(초) → Duration. 부재 = 무상한.
        graceful_ramp_down: proto_graceful_ramp_down(profile),
        // E3: connect 단계 전용 타임아웃. 부재/0 = None = 빌더 호출 없음(byte-identical).
        connect_timeout: proto_connect_timeout(profile),
        latency_basis: match profile.latency_basis {
            1 => handicap_engine::LatencyBasis::Body,
            _ => handicap_engine::LatencyBasis::Header,
        },
        // 로딩은 호출부(`execute_assignment`)가 한다 — 비면 지금 동작.
        setup_bundles,
        failure_field_limits: failure_field_limits_from_wire(failure_field_limits),
        connection_mode: match profile.connection_mode {
            1 => ConnectionMode::PerIteration,
            _ => ConnectionMode::Reuse,
        },
    }
}

/// 할당의 실패 응답 칸 상한 → 엔진 상한. 없으면 기본(100·200). 있으면 `MIN..=MAX`(1..=1,000)로 묶는다 —
/// 메모리가 K × 4L에 묶이는 근거라 컨트롤러 검증만 믿지 않는다.
fn failure_field_limits_from_wire(
    l: Option<&pb::FailureFieldLimits>,
) -> handicap_engine::FailureFieldLimits {
    match l {
        None => handicap_engine::FailureFieldLimits::DEFAULT,
        Some(l) => handicap_engine::FailureFieldLimits {
            max_values: l.max_values.clamp(
                handicap_engine::FailureFieldLimits::MIN,
                handicap_engine::FailureFieldLimits::MAX,
            ),
            max_chars: l.max_chars.clamp(
                handicap_engine::FailureFieldLimits::MIN,
                handicap_engine::FailureFieldLimits::MAX,
            ),
        },
    }
}

/// 조건 반복 진입 종료 delta (loop-while-report): engine `LoopExitStat` → proto wire.
fn loop_exit_stats_to_proto(stats: Vec<handicap_engine::LoopExitStat>) -> Vec<LoopExitStat> {
    stats
        .into_iter()
        .map(|s| LoopExitStat {
            step_id: s.step_id,
            pass_bucket: s.pass_bucket,
            outcome: s.outcome.as_wire(),
            count: s.count,
            pass_sum: s.pass_sum,
        })
        .collect()
}

/// 한 `MetricBatch`에 싣는 `failure_field_values`의 prost 인코딩 크기 합 상한(gRPC 받기 한도 4 MiB 안에서
/// 창·다른 칸을 위한 여유).
pub const MAX_BATCH_FIELD_VALUE_BYTES: usize = 1_048_576;

/// 한 `MetricBatch`에 싣는 `windows`의 prost 인코딩 크기 합 상한. 사전 항목 1 MiB + 창 2.5 MiB +
/// 다른 칸이 gRPC 받기 한도 4 MiB 안에 들게 한다 — 넘으면 컨트롤러가 스트림을 끊어 run이 실패한다.
pub const MAX_BATCH_WINDOW_BYTES: usize = 2_621_440;

/// `items`를 앞에서부터 예산까지만 남기고, 나머지를 같은 규칙으로 나눈 묶음들을 돌려준다
/// (`tag` = `MetricBatch` 안의 칸 번호, 크기는 그 칸 머리까지 센다). 항목 하나가 예산보다 커도
/// 그 하나는 자기 묶음에 든다(순서 보존).
fn split_by_budget<T: prost::Message>(items: &mut Vec<T>, tag: u32, budget: usize) -> Vec<Vec<T>> {
    let all = std::mem::take(items);
    let mut batches: Vec<Vec<T>> = vec![Vec::new()];
    let mut used = 0usize;
    for v in all {
        let n = prost::encoding::message::encoded_len(tag, &v);
        if used + n > budget && !batches.last().is_some_and(Vec::is_empty) {
            batches.push(Vec::new());
            used = 0;
        }
        used += n;
        if let Some(last) = batches.last_mut() {
            last.push(v);
        }
    }
    let mut it = batches.into_iter();
    *items = it.next().unwrap_or_default();
    it.collect()
}

/// 사전 항목을 `MAX_BATCH_FIELD_VALUE_BYTES`로 나눈다.
fn split_field_values(values: &mut Vec<pb::FailureFieldValue>) -> Vec<Vec<pb::FailureFieldValue>> {
    split_by_budget(values, 16, MAX_BATCH_FIELD_VALUE_BYTES)
}

/// 창을 `MAX_BATCH_WINDOW_BYTES`로 나눈다. 예산 안이면 손대지 않는다(순서 그대로, 빈 벡터를 돌려준다).
/// 나눌 때는 초 순으로 안정 정렬해 예산만큼씩 자르고, **가장 늦은** 조각을 `windows`에 남기고 그 앞
/// 조각들을 순서대로 돌려준다 — 호출자는 앞 조각(창만 든 배치)을 먼저, 남은 조각을 다른 칸과 함께 뒤에
/// 보낸다. 계단 감시는 앞 배치의 가장 늦은 초보다 이른 창을 버리고(그래서 정렬), 계단·초를 다른 칸 배치의
/// open-loop 초나 `ReportedThrough` 신호로 완결시키므로(그래서 다른 칸과 신호가 창보다 뒤) 창이 다 오기
/// 전에는 계단·초를 판정하지 않는다.
fn split_windows(windows: &mut Vec<MetricWindow>) -> Vec<Vec<MetricWindow>> {
    let total: usize = windows
        .iter()
        .map(|w| prost::encoding::message::encoded_len(3, w))
        .sum();
    if total <= MAX_BATCH_WINDOW_BYTES {
        return Vec::new();
    }
    windows.sort_by_key(|w| w.ts_second);
    let mut rest = split_by_budget(windows, 3, MAX_BATCH_WINDOW_BYTES);
    match rest.pop() {
        Some(last) => {
            let first = std::mem::replace(windows, last);
            rest.insert(0, first);
            rest
        }
        None => rest,
    }
}

/// 엔진 flush 하나를 와이어 메시지로 옮긴다: 지표 묶음이 있으면 먼저, 그다음 (컨트롤러가 원했고
/// flush에 값이 있으면) 새 연결 수, 마지막에 (같은 조건으로) `ReportedThrough`. 새 연결 수와 신호는
/// 묶음이 비어 건너뛰는 flush에서도 나간다.
fn flush_to_messages(
    flush: MetricFlush,
    run_id: &str,
    worker_id: &str,
    wants_reported_through: bool,
    wants_connection_seconds: bool,
) -> Vec<WorkerMessage> {
    let through = flush
        .reported_through_second
        .filter(|_| wants_reported_through);
    let connections = flush
        .connection_seconds
        .iter()
        .filter(|_| wants_connection_seconds)
        .map(|c| pb::ConnectionSecond {
            ts_second: c.ts_second,
            opened: c.opened,
        })
        .collect();
    batch_to_messages(
        flush_to_batch(flush, run_id, worker_id),
        connections,
        through,
        run_id,
        worker_id,
    )
}

/// 묶음 하나(있으면)를 받기 한도 안의 배치들로 나누고, 그 뒤에 새 연결 수를
/// `CONNECTION_SECONDS_MAX`줄씩, 신호(있으면)를 맨 뒤에 붙인다.
/// 배치 순서 = 창만 든 배치(이른 초) → 가장 늦은 창·다른 칸 전부·들어가는 사전 항목 → 사전 항목만 든 배치.
fn batch_to_messages(
    batch: Option<MetricBatch>,
    connections: Vec<pb::ConnectionSecond>,
    through: Option<i64>,
    run_id: &str,
    worker_id: &str,
) -> Vec<WorkerMessage> {
    let mut out = Vec::with_capacity(2);
    if let Some(mut batch) = batch {
        let head_windows = split_windows(&mut batch.windows);
        let rest_values = split_field_values(&mut batch.failure_field_values);
        let only = |windows, failure_field_values| WorkerMessage {
            payload: Some(WorkerPayload::MetricBatch(MetricBatch {
                run_id: run_id.to_string(),
                worker_id: worker_id.to_string(),
                windows,
                failure_field_values,
                ..Default::default()
            })),
        };
        for windows in head_windows {
            out.push(only(windows, Vec::new()));
        }
        out.push(WorkerMessage {
            payload: Some(WorkerPayload::MetricBatch(batch)),
        });
        for values in rest_values {
            out.push(only(Vec::new(), values));
        }
    }
    for seconds in connections.chunks(handicap_proto::CONNECTION_SECONDS_MAX) {
        out.push(WorkerMessage {
            payload: Some(WorkerPayload::ConnectionSeconds(pb::ConnectionSeconds {
                run_id: run_id.to_string(),
                worker_id: worker_id.to_string(),
                seconds: seconds.to_vec(),
            })),
        });
    }
    if let Some(through_second) = through {
        out.push(WorkerMessage {
            payload: Some(WorkerPayload::ReportedThrough(pb::ReportedThrough {
                run_id: run_id.to_string(),
                worker_id: worker_id.to_string(),
                through_second,
            })),
        });
    }
    out
}

/// 엔진 flush 하나를 와이어 `MetricBatch`로 옮긴다. 보낼 내용이 하나도 없으면 `None`.
fn flush_to_batch(flush: MetricFlush, run_id: &str, worker_id: &str) -> Option<MetricBatch> {
    let windows: Vec<MetricWindow> = flush
        .windows
        .into_iter()
        .filter_map(|w| {
            let hdr = w.serialize_histogram().ok()?;
            let failed_hdr = w.serialize_failed_histogram().ok()?;
            let body_hdr = w.serialize_body_histogram().ok()?;
            let body_failed_hdr = w.serialize_body_failed_histogram().ok()?;
            let status_counts = w
                .status_counts
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect();
            let fields = w.failure_fields.as_deref().map(window_fields_to_proto);
            Some(MetricWindow {
                ts_second: w.ts_second,
                step_id: w.step_id,
                count: w.count,
                error_count: w.error_count,
                hdr_histogram: hdr,
                status_counts,
                failed_hdr_histogram: Some(failed_hdr),
                body_hdr_histogram: Some(body_hdr),
                body_failed_hdr_histogram: Some(body_failed_hdr),
                failure_kinds: Some(FailureKinds {
                    kinds: w
                        .failure_kinds
                        .into_iter()
                        .map(|(k, v)| (k.to_string(), v))
                        .collect(),
                }),
                failure_fields: fields,
            })
        })
        .collect();
    let loop_stats: Vec<LoopStat> = flush
        .loop_stats
        .into_iter()
        .map(|ls| LoopStat {
            step_id: ls.step_id,
            loop_index: ls.loop_index,
            count: ls.count,
            error_count: ls.error_count,
        })
        .collect();
    let branch_stats: Vec<BranchStat> = flush
        .branch_stats
        .into_iter()
        .map(|bs| BranchStat {
            step_id: bs.step_id,
            branch: bs.branch,
            count: bs.count,
        })
        .collect();
    let group_stats: Vec<GroupStat> = flush
        .group_stats
        .into_iter()
        .filter_map(|g| {
            let hdr = g.serialize_histogram().ok()?;
            Some(GroupStat {
                step_id: g.step_id,
                branch: g.branch,
                hdr_histogram: hdr,
                count: g.count,
            })
        })
        .collect();
    let phase_stats: Vec<PhaseStat> = flush
        .phase_stats
        .into_iter()
        .filter_map(|p| {
            let hdr = p.serialize_histogram().ok()?;
            Some(PhaseStat {
                step_id: p.step_id,
                phase: p.phase,
                hdr_histogram: hdr,
                count: p.count,
            })
        })
        .collect();
    let active_vu_samples: Vec<ActiveVuSample> = flush
        .active_vu_samples
        .into_iter()
        .map(|s| ActiveVuSample {
            ts_second: s.ts_second,
            desired: s.desired,
            actual: s.actual,
        })
        .collect();
    let open_loop_seconds: Vec<pb::OpenLoopSecond> = flush
        .open_loop_seconds
        .iter()
        .map(|s| pb::OpenLoopSecond {
            ts_second: s.ts_second,
            launched: s.launched,
            completed: s.completed,
            dropped: s.dropped,
        })
        .collect();
    let section_step_stats: Vec<pb::SectionStepStat> = flush
        .section_step_stats
        .into_iter()
        .filter_map(|s| {
            let hdr = s.serialize_histogram().ok()?;
            Some(pb::SectionStepStat {
                section: s.section.as_str().to_string(),
                step_id: s.step_id,
                count: s.count,
                error_count: s.error_count,
                status_counts: s
                    .status_counts
                    .into_iter()
                    .map(|(k, v)| (k.to_string(), v))
                    .collect(),
                hdr_histogram: hdr,
                failure_kinds: s
                    .failure_kinds
                    .into_iter()
                    .map(|(k, v)| (k.to_string(), v))
                    .collect(),
            })
        })
        .collect();
    let section_outcomes: Vec<pb::SectionOutcome> = flush
        .section_outcomes
        .into_iter()
        .map(|o| pb::SectionOutcome {
            section: o.section.as_str().to_string(),
            ok: o.ok,
            failed: o.failed,
            interrupted: o.interrupted,
            last_done_ms: o.last_done_ms.unwrap_or(0),
        })
        .collect();
    let failure_field_values: Vec<pb::FailureFieldValue> = flush
        .failure_field_values
        .into_iter()
        .map(|v| pb::FailureFieldValue {
            step_id: v.step_id,
            slot: v.slot.wire(),
            id: v.id,
            text: v.text.to_string(),
            truncated: v.truncated,
        })
        .collect();
    let error_kind_stats = error_kind_stats_to_proto(flush.error_kind_stats);
    let loop_exit_stats = loop_exit_stats_to_proto(flush.loop_exit_stats);
    // Keep the `flush.dropped == 0` term: the open-loop final flush may carry the
    // run-total dropped count with empty windows. Dropping it would silently
    // discard `dropped` on all-empty-window final flushes (the C1 footgun).
    // Keep `error_kind_stats.is_empty()` too (E1): an error_kind-only flush with
    // all other vecs empty must not be silently skipped (the same C1 footgun).
    // loop_exit_stats도 같은 이유. open_loop_seconds도 같은 이유(초 계수만 든 flush를 버리지 않음).
    // section_step_stats·section_outcomes: 준비 통계만 든 flush도 보낸다 — 준비가 첫 반복보다
    // 길면 그것이 첫 배치이고, 컨트롤러의 시작 감시는 첫 배치를 기다린다(spec §4 D7).
    // connection_seconds는 따로 난 메시지로 나간다. `MetricBatch`는 컨트롤러의 시작 감시를 끄므로
    // 이 가드에 넣지 않는다.
    if windows.is_empty()
        && loop_stats.is_empty()
        && branch_stats.is_empty()
        && group_stats.is_empty()
        && phase_stats.is_empty()
        && active_vu_samples.is_empty()
        && error_kind_stats.is_empty()
        && loop_exit_stats.is_empty()
        && flush.open_loop_seconds.is_empty()
        && section_step_stats.is_empty()
        && section_outcomes.is_empty()
        && failure_field_values.is_empty()
        && flush.dropped == 0
    {
        return None;
    }
    Some(MetricBatch {
        run_id: run_id.to_string(),
        worker_id: worker_id.to_string(),
        windows,
        loop_stats,
        branch_stats,
        group_stats,
        phase_stats,
        active_vu_samples,
        error_kind_stats,
        loop_exit_stats,
        dropped: flush.dropped,
        open_loop_seconds,
        open_loop_started_at_ms: flush.open_loop_started_at_ms.unwrap_or(0),
        section_step_stats,
        section_outcomes,
        failure_field_values,
    })
}

/// 창 칸 하나 → 와이어. 코드는 번호 오름차순(`BTreeMap` 순), 메시지 참조는
/// `Id(n)` → n · `NoMessage` → -1 · `Unrecorded` → -2 · 칸 없음 → 비움.
fn window_fields_to_proto(w: &handicap_engine::WindowFields) -> pb::FailureFields {
    pb::FailureFields {
        codes: w
            .codes
            .iter()
            .map(|(id, c)| pb::FailureCode {
                code_id: *id,
                count: c.count,
                message: c.first_message.map(|m| match m {
                    handicap_engine::MsgRef::Id(n) => n as i32,
                    handicap_engine::MsgRef::NoMessage => -1,
                    handicap_engine::MsgRef::Unrecorded => -2,
                }),
                varies: c.varies,
            })
            .collect(),
        no_body: w.no_body,
        not_json: w.not_json,
        missing: w.missing,
        not_scalar: w.not_scalar,
        other: w.other,
    }
}

/// send-실패 분류 delta counts (E1): engine `ErrorKindStat` → proto wire
/// (`kind` becomes the lowercase_snake string (fixed kinds or `other_os_<n>`) via `ErrorKind::as_str()`).
fn error_kind_stats_to_proto(stats: Vec<handicap_engine::ErrorKindStat>) -> Vec<ErrorKindStat> {
    stats
        .into_iter()
        .map(|s| ErrorKindStat {
            step_id: s.step_id,
            kind: s.kind.as_str().to_string(),
            count: s.count,
        })
        .collect()
}

/// Resolve the worker id: explicit `--worker-id` wins; otherwise (K8s Indexed
/// Job) derive `"{run_id}-w{index}"` from `JOB_COMPLETION_INDEX` (default index
/// 0 if unset). Subprocess always passes `--worker-id`, so the fallback is the
/// K8s path only. (A3a spec §7.2.)
fn resolve_worker_id(
    arg: Option<String>,
    run_id: &str,
    completion_index: Option<String>,
) -> String {
    match arg {
        Some(id) => id,
        None => {
            let idx = completion_index.unwrap_or_else(|| "0".to_string());
            format!("{run_id}-w{idx}")
        }
    }
}

/// 배정 실행 오류의 로그 글. 사슬에 엔진 오류가 있으면 그 앞 고리의 글에 엔진 오류의
/// `log_safe_text`를 붙인다 — `EngineError`의 `Debug`·`Display`는 풀린 값·주소·응답 조각을 실을 수
/// 있다. 엔진 오류가 없는 사슬은 `Debug` 그대로.
fn assignment_error_log_text(e: &anyhow::Error) -> String {
    let mut parts: Vec<String> = Vec::new();
    for link in e.chain() {
        if let Some(engine) = engine_error_of(link) {
            parts.push(handicap_engine::log_safe_text(engine));
            return parts.join(": ");
        }
        parts.push(link.to_string());
    }
    format!("{e:?}")
}

/// 고리가 엔진 오류이거나 엔진 오류를 `Display`에 싣는 `WorkerError::Engine`이면 그 엔진 오류.
fn engine_error_of<'a>(link: &'a (dyn std::error::Error + 'static)) -> Option<&'a EngineError> {
    if let Some(engine) = link.downcast_ref::<EngineError>() {
        return Some(engine);
    }
    match link.downcast_ref::<WorkerError>() {
        Some(WorkerError::Engine(engine)) => Some(engine),
        _ => None,
    }
}

/// Map an engine result to the gRPC `Phase` discriminant and error message string.
///
/// `Phase::Aborted` signals the controller to mark the run as aborted (matching
/// the REST abort path). The store's `set_status` has a SQL guard against
/// overwriting an already-aborted row, so the round-trip is idempotent.
/// 실패 글은 `runs.message`(DB·화면)로 가므로 `log_safe_text` — `Display`는 주소(`Http`)·응답
/// 조각(`ExtractFailed`)·풀린 값(`CastFailed`)을 실을 수 있다.
fn phase_for_result(res: &Result<(), EngineError>) -> (i32, String) {
    match res {
        Ok(()) => (pb::run_status::Phase::Completed as i32, String::new()),
        Err(EngineError::Aborted) => (pb::run_status::Phase::Aborted as i32, String::new()),
        Err(e) => (
            pb::run_status::Phase::Failed as i32,
            handicap_engine::log_safe_text(e),
        ),
    }
}

/// 인바운드 서버 스트림에서 이 run의 Abort 신호를 감시한다.
/// - 명시적 `Abort`(run_id 일치) 수신 → 취소하고 반환.
/// - 명시적 Abort 없이 스트림이 닫힘(컨트롤러 크래시/연결 끊김) → **그것도 취소**한다
///   (R4b: cross-platform 하드-크래시 백스톱 — 워커가 좀비 부하를 계속 돌리지 않게).
///
/// 정상 완료 경로에선 호출부가 이 태스크를 `abort()`로 먼저 죽이므로(스트림 close 관찰 전)
/// close-without-abort 취소가 오탐을 내지 않는다. 호출부가 시나리오 완료(lib.rs:427) 직후
/// listener를 abort(lib.rs:430)하는 그 찰나에 스트림이 닫혀 `cancel()`이 발화하더라도
/// **benign-by-construction** — 시나리오는 이미 끝났으니 늦은 취소는 no-op이고, 풀은
/// reconnect-per-run이라 run마다 새 `link`/`inbound_rx`를 받아 stale-channel 누수가 없다.
pub(crate) async fn abort_listener_loop(
    mut inbound_rx: mpsc::Receiver<pb::ServerMessage>,
    run_id: String,
    cancel: CancellationToken,
) {
    while let Some(msg) = inbound_rx.recv().await {
        if let Some(ServerPayload::Abort(a)) = msg.payload {
            if a.run_id == run_id {
                info!(run_id = %run_id, reason = %a.reason, "abort signal received");
                cancel.cancel();
                return;
            }
        }
    }
    // 스트림이 명시적 Abort 없이 닫힘 = 컨트롤러 연결 끊김(크래시). 좀비 run 방지 취소.
    info!(
        run_id = %run_id,
        "inbound stream closed without abort — cancelling run (controller disconnect)"
    );
    cancel.cancel();
}

#[cfg(test)]
mod tests {
    use super::*;
    use handicap_engine::EngineError;

    const LOG_SECRET: &str = "SECRET_RESOLVED_VALUE_a62f";

    fn cast_failed() -> EngineError {
        EngineError::CastFailed {
            var: "{{token}}".into(),
            cast: "num",
            value: LOG_SECRET.into(),
        }
    }

    #[test]
    fn assignment_error_log_text_drops_engine_values_in_chain() {
        // 엔진 오류에 문맥을 단 사슬.
        let e = anyhow::Error::new(cast_failed()).context("parse scenario YAML");
        assert!(
            format!("{e:?}").contains(LOG_SECRET),
            "전제: Debug는 값을 싣는다"
        );
        let text = assignment_error_log_text(&e);
        assert_eq!(
            text,
            "parse scenario YAML: template: cannot cast {{token}} to num"
        );
        // 엔진 오류 그대로.
        let e = anyhow::Error::new(cast_failed());
        assert_eq!(
            assignment_error_log_text(&e),
            "template: cannot cast {{token}} to num"
        );
        // 부하기 오류에 싸인 엔진 오류.
        let e = anyhow::Error::new(WorkerError::Engine(cast_failed())).context("load");
        let text = assignment_error_log_text(&e);
        assert!(!text.contains(LOG_SECRET), "{text}");
        assert_eq!(text, "load: template: cannot cast {{token}} to num");
        // 엔진 오류가 없는 사슬은 예전 그대로(Debug).
        let e = anyhow::anyhow!("plain").context("outer");
        assert_eq!(assignment_error_log_text(&e), format!("{e:?}"));
    }

    fn empty_flush() -> MetricFlush {
        MetricFlush {
            windows: vec![],
            loop_stats: vec![],
            branch_stats: vec![],
            group_stats: vec![],
            dropped: 0,
            phase_stats: vec![],
            active_vu_samples: vec![],
            error_kind_stats: vec![],
            loop_exit_stats: vec![],
            open_loop_seconds: vec![],
            connection_seconds: vec![],
            open_loop_started_at_ms: None,
            section_step_stats: vec![],
            section_outcomes: vec![],
            reported_through_second: None,
            failure_field_values: vec![],
        }
    }

    fn setup_stat() -> handicap_engine::SectionStepStat {
        let mut histogram = hdrhistogram::Histogram::<u64>::new_with_bounds(1, 60_000_000, 3)
            .expect("valid bounds");
        histogram.record(1_500).unwrap();
        histogram.record(2_500).unwrap();
        handicap_engine::SectionStepStat {
            section: handicap_engine::Section::Setup,
            step_id: "s1".into(),
            count: 2,
            error_count: 1,
            status_counts: [(200u16, 1u64), (0u16, 1u64)].into_iter().collect(),
            histogram,
            failure_kinds: [("timeout", 1u64)].into_iter().collect(),
        }
    }

    #[test]
    fn section_only_flush_is_forwarded() {
        let mut f = empty_flush();
        f.section_outcomes = vec![handicap_engine::SectionOutcome {
            section: handicap_engine::Section::Setup,
            ok: 1,
            failed: 0,
            interrupted: 0,
            last_done_ms: None,
        }];
        let b = flush_to_batch(f, "r", "w").expect("section-only flush must be sent");
        assert_eq!(b.section_outcomes.len(), 1);
        assert_eq!(b.section_outcomes[0].section, "setup");
        assert_eq!(b.section_outcomes[0].ok, 1);
        assert_eq!(b.section_outcomes[0].last_done_ms, 0);
    }

    #[test]
    fn section_step_stats_only_flush_is_forwarded() {
        let mut f = empty_flush();
        f.section_step_stats = vec![setup_stat()];
        assert!(flush_to_batch(f, "r", "w").is_some());
    }

    #[test]
    fn section_step_stat_maps_fields() {
        let mut f = empty_flush();
        f.section_step_stats = vec![setup_stat()];
        let b = flush_to_batch(f, "r", "w").unwrap();
        assert_eq!(b.section_step_stats.len(), 1);
        let s = &b.section_step_stats[0];
        assert_eq!(s.section, "setup");
        assert_eq!(s.step_id, "s1");
        assert_eq!(s.count, 2);
        assert_eq!(s.error_count, 1);
        assert_eq!(s.status_counts.get("200"), Some(&1));
        assert_eq!(s.status_counts.get("0"), Some(&1));
        assert_eq!(s.failure_kinds.get("timeout"), Some(&1));
        let h: hdrhistogram::Histogram<u64> = hdrhistogram::serialization::Deserializer::new()
            .deserialize(&mut s.hdr_histogram.as_slice())
            .unwrap();
        assert_eq!(h.len(), 2);
    }

    #[test]
    fn last_done_ms_maps_through() {
        let mut f = empty_flush();
        f.section_outcomes = vec![handicap_engine::SectionOutcome {
            section: handicap_engine::Section::Setup,
            ok: 1,
            failed: 0,
            interrupted: 0,
            last_done_ms: Some(1_234),
        }];
        let b = flush_to_batch(f, "r", "w").unwrap();
        assert_eq!(b.section_outcomes[0].last_done_ms, 1_234);
    }

    /// 최상위 protobuf 필드 번호를 차례로 읽는다(varint 태그 → wire type별로 값을 건너뛴다).
    fn top_level_field_numbers(mut buf: &[u8]) -> Vec<u32> {
        fn varint(buf: &mut &[u8]) -> u64 {
            let mut v = 0u64;
            let mut shift = 0;
            loop {
                let b = buf[0];
                *buf = &buf[1..];
                v |= u64::from(b & 0x7f) << shift;
                if b & 0x80 == 0 {
                    return v;
                }
                shift += 7;
            }
        }
        let mut out = Vec::new();
        while !buf.is_empty() {
            let tag = varint(&mut buf);
            out.push((tag >> 3) as u32);
            match tag & 7 {
                0 => {
                    varint(&mut buf);
                }
                1 => buf = &buf[8..],
                2 => {
                    let len = varint(&mut buf) as usize;
                    buf = &buf[len..];
                }
                5 => buf = &buf[4..],
                w => panic!("unexpected wire type {w}"),
            }
        }
        out
    }

    /// 준비 통계 없는 flush를 실제 변환 경로로 인코딩하면 최상위에 필드 14·15가 없다.
    #[test]
    fn flush_without_sections_encodes_no_section_fields() {
        use prost::Message;
        let mut histogram = hdrhistogram::Histogram::<u64>::new_with_bounds(1, 60_000_000, 3)
            .expect("valid bounds");
        histogram.record(1_000).unwrap();
        let mut f = empty_flush();
        f.windows = vec![handicap_engine::StepWindow {
            step_id: "_all".into(),
            ts_second: 5,
            count: 3,
            error_count: 1,
            status_counts: [(200u16, 2u64)].into_iter().collect(),
            body_histogram: histogram.clone(),
            histogram,
            failed_histogram: None,
            body_failed_histogram: None,
            failure_kinds: Default::default(),
            failure_fields: None,
        }];
        f.dropped = 1;
        let bytes = flush_to_batch(f, "r", "w").unwrap().encode_to_vec();
        let fields = top_level_field_numbers(&bytes);
        assert!(
            fields.contains(&3),
            "windows 필드가 있어야 한다: {fields:?}"
        );
        assert!(
            !fields.contains(&14) && !fields.contains(&15),
            "준비 필드가 나가면 안 된다: {fields:?}"
        );
    }

    /// 필드 번호 재배정 가드: 준비 없는 손 배치의 바이트는 proto 변경 전(필드 14·15 추가 전)에
    /// 캡처한 값과 같다.
    #[test]
    fn hand_built_batch_bytes_pin_field_numbers() {
        use prost::Message;
        let b = MetricBatch {
            run_id: "r".into(),
            worker_id: "w".into(),
            windows: vec![MetricWindow {
                failure_kinds: None,
                failure_fields: None,
                ts_second: 5,
                step_id: "_all".into(),
                count: 3,
                error_count: 1,
                hdr_histogram: vec![],
                status_counts: [("200".to_string(), 2u64)].into_iter().collect(),
                failed_hdr_histogram: None,
                body_hdr_histogram: None,
                body_failed_hdr_histogram: None,
            }],
            dropped: 1,
            section_step_stats: vec![],
            section_outcomes: vec![],
            ..Default::default()
        };
        let before: Vec<u8> = vec![
            10, 1, 114, 18, 1, 119, 26, 21, 8, 5, 18, 4, 95, 97, 108, 108, 24, 3, 32, 1, 50, 7, 10,
            3, 50, 48, 48, 16, 2, 48, 1,
        ];
        assert_eq!(b.encode_to_vec(), before);
    }

    fn one_window() -> handicap_engine::StepWindow {
        handicap_engine::StepWindow {
            step_id: "s".into(),
            ts_second: 5,
            count: 0,
            error_count: 0,
            status_counts: Default::default(),
            histogram: hdrhistogram::Histogram::<u64>::new_with_bounds(1, 60_000_000, 3).unwrap(),
            failed_histogram: None,
            body_histogram: hdrhistogram::Histogram::<u64>::new_with_bounds(1, 60_000_000, 3)
                .unwrap(),
            body_failed_histogram: None,
            failure_kinds: Default::default(),
            failure_fields: None,
        }
    }

    /// 와이어 바이트(HDR V2)를 풀어 최댓값(µs)을 돌려준다.
    fn wire_max(bytes: &[u8]) -> u64 {
        let h: hdrhistogram::Histogram<u64> = hdrhistogram::serialization::Deserializer::new()
            .deserialize(&mut &bytes[..])
            .unwrap();
        h.max()
    }

    #[test]
    fn batch_carries_body_histograms() {
        let mut w = one_window();
        w.record(10_000, 300_000, 200, None);
        let mut f = empty_flush();
        f.windows = vec![w];
        let batch = flush_to_batch(f, "R", "W").unwrap();
        let w = &batch.windows[0];
        let body = wire_max(w.body_hdr_histogram.as_ref().unwrap());
        assert!((299_000..=301_000).contains(&body), "본문까지 max={body}");
        let header = wire_max(&w.hdr_histogram);
        assert!((9_990..=10_010).contains(&header), "헤더까지 max={header}");
        assert_eq!(w.body_failed_hdr_histogram.as_deref(), Some(&[][..]));
    }

    #[test]
    fn batch_carries_body_failed_histogram_when_failed() {
        let mut w = one_window();
        w.record(10_000, 300_000, 500, Some("http_status"));
        let mut f = empty_flush();
        f.windows = vec![w];
        let batch = flush_to_batch(f, "R", "W").unwrap();
        let w = &batch.windows[0];
        let body_failed = wire_max(w.body_failed_hdr_histogram.as_ref().unwrap());
        assert!(
            (299_000..=301_000).contains(&body_failed),
            "본문까지 실패 max={body_failed}"
        );
        let failed = wire_max(w.failed_hdr_histogram.as_ref().unwrap());
        assert!(
            (9_990..=10_010).contains(&failed),
            "헤더까지 실패 max={failed}"
        );
    }

    #[test]
    fn to_run_plan_carries_shard_index() {
        let plan = to_run_plan(
            &pb::Profile::default(),
            1,
            0,
            3,
            BTreeMap::new(),
            vec![],
            RunClock::default(),
            vec![],
            None,
        );
        assert_eq!(plan.shard_index, 3);
    }

    #[test]
    fn to_run_plan_carries_clock() {
        let p = pb::Profile::default();
        let plan = to_run_plan(
            &p,
            1,
            0,
            0,
            BTreeMap::new(),
            vec![],
            RunClock::new(0, Some(1000)),
            vec![],
            None,
        );
        assert!(plan.clock.is_aligned());
        let plan = to_run_plan(
            &p,
            1,
            0,
            0,
            BTreeMap::new(),
            vec![],
            RunClock::default(),
            vec![],
            None,
        );
        assert!(!plan.clock.is_aligned());
    }

    #[test]
    fn plan_takes_basis_from_profile() {
        let plan_of = |basis: u32| {
            let p = pb::Profile {
                latency_basis: basis,
                ..Default::default()
            };
            to_run_plan(
                &p,
                1,
                0,
                0,
                BTreeMap::new(),
                vec![],
                RunClock::default(),
                vec![],
                None,
            )
        };
        assert_eq!(
            plan_of(1).latency_basis,
            handicap_engine::LatencyBasis::Body
        );
        assert_eq!(
            plan_of(0).latency_basis,
            handicap_engine::LatencyBasis::Header
        );
        assert_eq!(
            plan_of(7).latency_basis,
            handicap_engine::LatencyBasis::Header
        );
    }

    /// 칸 8·9의 번호·타입 고정: 손으로 만든 바이트가 풀린다.
    #[test]
    fn hand_built_bytes_pin_body_histogram_fields() {
        use prost::Message;
        let bytes: Vec<u8> = vec![66, 2, 1, 2, 74, 0];
        let w = MetricWindow::decode(bytes.as_slice()).unwrap();
        assert_eq!(w.body_hdr_histogram.as_deref(), Some(&[1u8, 2][..]));
        assert_eq!(w.body_failed_hdr_histogram.as_deref(), Some(&[][..]));
        assert_eq!(w.encode_to_vec(), bytes);
        let old = MetricWindow::decode(&[][..]).unwrap();
        assert!(old.body_hdr_histogram.is_none() && old.body_failed_hdr_histogram.is_none());
    }

    #[test]
    fn flush_carries_failure_kinds() {
        let mut bad = one_window();
        bad.record(2_000, 2_000, 200, Some("body_check"));
        bad.record(2_000, 2_000, 200, Some("body_check"));
        let mut ok = one_window();
        ok.step_id = "ok".into();
        ok.record(1_000, 1_000, 200, None);
        let mut f = empty_flush();
        f.windows = vec![bad, ok];
        let batch = flush_to_batch(f, "r", "w").unwrap();
        let bad = batch.windows.iter().find(|w| w.step_id == "s").unwrap();
        let ok = batch.windows.iter().find(|w| w.step_id == "ok").unwrap();
        assert_eq!(
            bad.failure_kinds,
            Some(FailureKinds {
                kinds: [("body_check".to_string(), 2u64)].into_iter().collect()
            })
        );
        assert_eq!(ok.failure_kinds, Some(FailureKinds::default()));
    }

    /// 실패 응답 칸 시험: 엔진의 `Aggregator`로 창을 만든다(`CodeCell`은 밖에서 리터럴로 못 짓는다).
    mod failure_fields_wire {
        use super::*;
        use handicap_engine::failure_fields::{CodeObs, FieldText, FieldsObs, MsgObs};
        use prost::Message;

        fn t(text: &str) -> FieldText<'_> {
            FieldText {
                text,
                truncated: false,
            }
        }

        fn fail(a: &mut handicap_engine::Aggregator, obs: FieldsObs<'_>) {
            a.record_observed("s", 1_000, 1_000, 500, Some("http_status"), None, Some(obs));
        }

        fn code_msg<'a>(c: &'a str, m: Option<&'a str>) -> FieldsObs<'a> {
            FieldsObs {
                code: CodeObs::Value(t(c)),
                message: match m {
                    Some(m) => MsgObs::Value(t(m)),
                    None => MsgObs::NoMessage,
                },
            }
        }

        fn agg(k: u32) -> handicap_engine::Aggregator {
            handicap_engine::Aggregator::new(0).with_failure_field_limits(
                handicap_engine::FailureFieldLimits {
                    max_values: k,
                    max_chars: 200,
                },
            )
        }

        fn flush_of(windows: Vec<handicap_engine::StepWindow>) -> MetricFlush {
            let mut f = empty_flush();
            f.windows = windows;
            f
        }

        #[test]
        fn flush_carries_window_fields() {
            // K=1: 코드 "a"·메시지 "m1" → 번호 0·0. 창을 비운 뒤 같은 코드 + 다른 메시지 "m2"
            // → 메시지 사전이 차서 「기록 못 함」(-2).
            let mut a = agg(1);
            fail(&mut a, code_msg("a", Some("m1")));
            let first = a.drain_all();
            fail(&mut a, code_msg("a", Some("m2")));
            fail(&mut a, code_msg("a", Some("m3")));
            fail(
                &mut a,
                FieldsObs {
                    code: CodeObs::NotJson,
                    message: MsgObs::NotChosen,
                },
            );
            let second = a.drain_all();
            let mut f = flush_of(first.into_iter().chain(second).collect());
            // 칸 없는 창.
            let mut plain = one_window();
            plain.step_id = "plain".into();
            plain.record(1_000, 1_000, 500, Some("http_status"));
            f.windows.push(plain);

            let batch = flush_to_batch(f, "r", "w").unwrap();
            let with: Vec<&MetricWindow> = batch
                .windows
                .iter()
                .filter(|w| w.failure_fields.is_some())
                .collect();
            assert_eq!(with.len(), 2, "창 칸이 있는 창 둘: {}", with.len());
            // 첫 창: 메시지 번호 0.
            let c0 = &with[0].failure_fields.as_ref().unwrap().codes;
            assert_eq!(
                c0,
                &vec![pb::FailureCode {
                    code_id: 0,
                    count: 1,
                    message: Some(0),
                    varies: false
                }]
            );
            // 둘째 창: 기록 못 함 −2, 다름(m2 ≠ m3), 뽑지 못함 not_json 1.
            let f1 = with[1].failure_fields.as_ref().unwrap();
            assert_eq!(
                f1.codes,
                vec![pb::FailureCode {
                    code_id: 0,
                    count: 2,
                    message: Some(-2),
                    varies: true
                }]
            );
            assert_eq!(f1.not_json, 1);
            let none = batch.windows.iter().find(|w| w.step_id == "plain").unwrap();
            assert!(none.failure_fields.is_none());
        }

        #[test]
        fn message_refs_map_to_wire_numbers() {
            // 메시지 칸을 고르지 않음 → None, 메시지 없음 → -1.
            let mut a = agg(5);
            fail(
                &mut a,
                FieldsObs {
                    code: CodeObs::Value(t("a")),
                    message: MsgObs::NotChosen,
                },
            );
            fail(&mut a, code_msg("b", None));
            let batch = flush_to_batch(flush_of(a.drain_all()), "r", "w").unwrap();
            let codes: Vec<pb::FailureCode> = batch
                .windows
                .iter()
                .flat_map(|w| w.failure_fields.clone().unwrap().codes)
                .collect();
            assert_eq!(codes.len(), 2);
            assert_eq!(codes[0].code_id, 0);
            assert_eq!(codes[0].message, None);
            assert_eq!(codes[1].code_id, 1);
            assert_eq!(codes[1].message, Some(-1));
        }

        fn value(i: u32, bytes: usize) -> handicap_engine::FailureFieldValue {
            handicap_engine::FailureFieldValue {
                step_id: "s".into(),
                slot: handicap_engine::Slot::Code,
                id: i,
                text: "x".repeat(bytes).into(),
                truncated: false,
            }
        }

        #[test]
        fn field_values_split_by_byte_budget() {
            let mut f = empty_flush();
            f.windows = vec![{
                let mut w = one_window();
                w.record(1_000, 1_000, 200, None);
                w
            }];
            f.failure_field_values = (0..300).map(|i| value(i, 4_000)).collect();
            f.reported_through_second = Some(9);
            f.open_loop_started_at_ms = Some(1);
            let msgs = flush_to_messages(f, "r", "w", true, false);
            let batches: Vec<&MetricBatch> = msgs
                .iter()
                .filter_map(|m| match &m.payload {
                    Some(WorkerPayload::MetricBatch(b)) => Some(b),
                    _ => None,
                })
                .collect();
            assert!(batches.len() >= 2, "배치 수 {}", batches.len());
            let mut ids = vec![];
            for (n, b) in batches.iter().enumerate() {
                let sum: usize = b
                    .failure_field_values
                    .iter()
                    .map(|v| prost::encoding::message::encoded_len(16, v))
                    .sum();
                assert!(sum <= MAX_BATCH_FIELD_VALUE_BYTES, "배치 {n} 합 {sum}");
                assert_eq!(b.run_id, "r");
                assert_eq!(b.worker_id, "w");
                // 창은 첫 배치에만.
                assert_eq!(b.windows.len(), usize::from(n == 0), "배치 {n} 창");
                ids.extend(b.failure_field_values.iter().map(|v| v.id));
            }
            assert_eq!(ids, (0..300).collect::<Vec<u32>>(), "순서·총수 보존");
            // ReportedThrough는 맨 뒤.
            assert!(matches!(
                msgs.last().unwrap().payload,
                Some(WorkerPayload::ReportedThrough(_))
            ));
            assert_eq!(
                msgs.iter()
                    .filter(|m| matches!(m.payload, Some(WorkerPayload::ReportedThrough(_))))
                    .count(),
                1
            );
            // 나머지 배치는 사전 항목만 든다.
            for b in &batches[1..] {
                assert_eq!(
                    MetricBatch {
                        failure_field_values: vec![],
                        ..(*b).clone()
                    },
                    MetricBatch {
                        run_id: "r".into(),
                        worker_id: "w".into(),
                        ..Default::default()
                    }
                );
            }
        }

        fn big_window(ts: i64, hdr_bytes: usize) -> MetricWindow {
            MetricWindow {
                ts_second: ts,
                step_id: "s".into(),
                count: 1,
                error_count: 1,
                hdr_histogram: vec![7; hdr_bytes],
                ..Default::default()
            }
        }

        fn window_bytes(ws: &[MetricWindow]) -> usize {
            ws.iter()
                .map(|w| prost::encoding::message::encoded_len(3, w))
                .sum()
        }

        fn metric_batches(msgs: &[WorkerMessage]) -> Vec<&MetricBatch> {
            msgs.iter()
                .filter_map(|m| match &m.payload {
                    Some(WorkerPayload::MetricBatch(b)) => Some(b),
                    _ => None,
                })
                .collect()
        }

        /// 창 인코딩 합이 예산을 넘으면 창을 초 순으로 정렬해 앞(이른 초) 창부터 창만 든 배치로 먼저
        /// 보내고, 가장 늦은 창 + 다른 칸 전부를 든 배치를 그 뒤에, 넘친 사전 항목만 든 배치를 그 뒤에,
        /// 신호를 맨 뒤에 둔다 — 계단 감시는 계단·초를 open-loop 초(다른 칸 배치)나 신호로 완결시키므로,
        /// 창이 다 오기 전에 계단·초를 판정하지 않게.
        #[test]
        fn windows_split_by_window_budget() {
            let ts = [9, 3, 7, 1, 5, 2, 8, 4, 6, 0, 3, 1];
            let windows: Vec<MetricWindow> = ts.iter().map(|&t| big_window(t, 300_000)).collect();
            assert!(
                window_bytes(&windows) > MAX_BATCH_WINDOW_BYTES,
                "전제: 예산을 넘는다"
            );
            let values: Vec<pb::FailureFieldValue> = (0..300)
                .map(|i| pb::FailureFieldValue {
                    step_id: "s".into(),
                    slot: 0,
                    id: i,
                    text: "x".repeat(4_000),
                    truncated: false,
                })
                .collect();
            let batch = MetricBatch {
                run_id: "r".into(),
                worker_id: "w".into(),
                windows: windows.clone(),
                dropped: 7,
                open_loop_started_at_ms: 11,
                open_loop_seconds: vec![pb::OpenLoopSecond {
                    ts_second: 9,
                    launched: 1,
                    completed: 1,
                    dropped: 0,
                }],
                loop_stats: vec![LoopStat {
                    step_id: "s".into(),
                    loop_index: 0,
                    count: 1,
                    error_count: 0,
                }],
                section_outcomes: vec![pb::SectionOutcome {
                    section: "setup".into(),
                    ok: 1,
                    ..Default::default()
                }],
                failure_field_values: values.clone(),
                ..Default::default()
            };
            let msgs = batch_to_messages(Some(batch.clone()), Vec::new(), Some(9), "r", "w");
            let batches = metric_batches(&msgs);
            let blank = MetricBatch {
                run_id: "r".into(),
                worker_id: "w".into(),
                ..Default::default()
            };
            let strip = |b: &MetricBatch| MetricBatch {
                windows: vec![],
                failure_field_values: vec![],
                ..b.clone()
            };
            // 다른 칸이 든 배치는 하나뿐이고, 창이 든 배치들 가운데 맨 뒤다.
            let main: Vec<usize> = (0..batches.len())
                .filter(|&n| strip(batches[n]) != blank)
                .collect();
            assert_eq!(main.len(), 1, "다른 칸이 든 배치 {main:?}");
            let k = main[0];
            assert_eq!(strip(batches[k]), strip(&batch), "다른 칸 전부");
            assert!(k >= 1, "창만 든 배치가 앞에 있다");
            for (n, b) in batches.iter().enumerate() {
                assert!(
                    window_bytes(&b.windows) <= MAX_BATCH_WINDOW_BYTES,
                    "배치 {n} 창 합 {}",
                    window_bytes(&b.windows)
                );
                let sum: usize = b
                    .failure_field_values
                    .iter()
                    .map(|v| prost::encoding::message::encoded_len(16, v))
                    .sum();
                assert!(sum <= MAX_BATCH_FIELD_VALUE_BYTES, "배치 {n} 사전 합 {sum}");
                if n < k {
                    // 앞 배치 = 창만.
                    assert!(!b.windows.is_empty(), "배치 {n}");
                    assert!(b.failure_field_values.is_empty(), "배치 {n}");
                } else if n > k {
                    // 뒤 배치 = 사전 항목만.
                    assert!(b.windows.is_empty(), "배치 {n}");
                    assert!(!b.failure_field_values.is_empty(), "배치 {n}");
                } else {
                    assert!(!b.windows.is_empty(), "다른 칸 배치에도 가장 늦은 창");
                }
            }
            assert!(k + 1 < batches.len(), "전제: 사전 항목도 넘쳤다");
            // 창: 총수 보존 + 초 순(같은 초 안에서는 원래 순서) — 가장 늦은 창이 다른 칸 배치에.
            let got: Vec<MetricWindow> = batches.iter().flat_map(|b| b.windows.clone()).collect();
            let mut want = windows;
            want.sort_by_key(|w| w.ts_second);
            assert_eq!(got, want);
            assert_eq!(batches[k].windows.last(), want.last());
            // 사전 항목: 순서·총수 보존.
            let got: Vec<pb::FailureFieldValue> = batches
                .iter()
                .flat_map(|b| b.failure_field_values.clone())
                .collect();
            assert_eq!(got, values);
            assert!(matches!(
                msgs.last().unwrap().payload,
                Some(WorkerPayload::ReportedThrough(_))
            ));
            assert_eq!(msgs.len(), batches.len() + 1, "신호는 한 번");
        }

        /// 예산 안의 배치는 그대로 하나 — 창 순서도 바꾸지 않는다(바이트 같음).
        #[test]
        fn windows_under_budget_stay_one_batch_unchanged() {
            let batch = MetricBatch {
                run_id: "r".into(),
                worker_id: "w".into(),
                windows: [5, 1, 3].iter().map(|&t| big_window(t, 1_000)).collect(),
                dropped: 2,
                ..Default::default()
            };
            let msgs = batch_to_messages(Some(batch.clone()), Vec::new(), None, "r", "w");
            assert_eq!(msgs.len(), 1);
            let Some(WorkerPayload::MetricBatch(b)) = &msgs[0].payload else {
                panic!("배치여야 한다");
            };
            assert_eq!(b.encode_to_vec(), batch.encode_to_vec());
        }

        /// 창 합이 정확히 예산이면 한 배치, 한 바이트 넘으면 나뉜다.
        #[test]
        fn window_budget_boundary() {
            let first = big_window(1, 1_000_000);
            let rest = MAX_BATCH_WINDOW_BYTES - window_bytes(std::slice::from_ref(&first));
            let n = (0..rest)
                .rev()
                .find(|&n| window_bytes(&[big_window(2, n)]) == rest)
                .expect("정확히 맞는 길이");
            let exact = vec![first.clone(), big_window(2, n)];
            assert_eq!(window_bytes(&exact), MAX_BATCH_WINDOW_BYTES);
            let mut ws = exact.clone();
            assert!(split_windows(&mut ws).is_empty(), "정확히 예산 = 한 배치");
            assert_eq!(ws, exact);
            let mut ws = vec![first, big_window(2, n + 1)];
            assert_eq!(split_windows(&mut ws).len(), 1, "한 바이트 넘으면 나뉜다");
            assert_eq!(ws.len(), 1);
        }

        /// 사전 항목 합이 정확히 1 MiB면 한 배치, 한 바이트 넘으면 나뉜다.
        #[test]
        fn value_budget_boundary() {
            let v = |id: u32, n: usize| pb::FailureFieldValue {
                step_id: "s".into(),
                slot: 0,
                id,
                text: "x".repeat(n),
                truncated: false,
            };
            let len = |v: &pb::FailureFieldValue| prost::encoding::message::encoded_len(16, v);
            let head: Vec<pb::FailureFieldValue> = (0..100).map(|i| v(i, 10_000)).collect();
            let used: usize = head.iter().map(len).sum();
            let rest = MAX_BATCH_FIELD_VALUE_BYTES - used;
            let n = (0..rest)
                .rev()
                .find(|&n| len(&v(100, n)) == rest)
                .expect("정확히 맞는 길이");
            let mut exact = head.clone();
            exact.push(v(100, n));
            assert_eq!(
                exact.iter().map(len).sum::<usize>(),
                MAX_BATCH_FIELD_VALUE_BYTES
            );
            let mut vs = exact.clone();
            assert!(
                split_field_values(&mut vs).is_empty(),
                "정확히 예산 = 한 배치"
            );
            assert_eq!(vs, exact);
            let mut vs = head;
            vs.push(v(100, n + 1));
            let rest = split_field_values(&mut vs);
            assert_eq!(rest.len(), 1, "한 바이트 넘으면 나뉜다");
            assert_eq!(rest[0].len(), 1);
            assert_eq!(vs.len(), 100);
        }

        #[test]
        fn small_values_stay_in_one_batch() {
            let mut f = empty_flush();
            f.failure_field_values = (0..3).map(|i| value(i, 5)).collect();
            let msgs = flush_to_messages(f, "r", "w", true, false);
            assert_eq!(msgs.len(), 1);
            let Some(WorkerPayload::MetricBatch(b)) = &msgs[0].payload else {
                panic!("배치여야 한다");
            };
            assert_eq!(b.failure_field_values.len(), 3);
            assert_eq!(b.failure_field_values[2].slot, 0);
            assert_eq!(&b.failure_field_values[2].text, "xxxxx");
        }

        #[test]
        fn values_only_flush_is_sent() {
            let mut f = empty_flush();
            f.failure_field_values = vec![value(0, 3)];
            let b = flush_to_batch(f, "r", "w").expect("사전 항목만 든 flush도 보낸다");
            assert_eq!(b.failure_field_values.len(), 1);
            assert!(top_level_field_numbers(&b.encode_to_vec()).contains(&16));
        }

        #[test]
        fn to_run_plan_takes_assignment_limits() {
            let p = pb::Profile::default();
            let plan_of = |l: Option<pb::FailureFieldLimits>| {
                to_run_plan(
                    &p,
                    1,
                    0,
                    0,
                    BTreeMap::new(),
                    vec![],
                    RunClock::default(),
                    vec![],
                    l.as_ref(),
                )
                .failure_field_limits
            };
            let lim = |max_values, max_chars| handicap_engine::FailureFieldLimits {
                max_values,
                max_chars,
            };
            assert_eq!(plan_of(None), lim(100, 200));
            assert_eq!(
                plan_of(Some(pb::FailureFieldLimits {
                    max_values: 7,
                    max_chars: 9
                })),
                lim(7, 9)
            );
            // 부하기도 1..=1,000으로 묶는다.
            assert_eq!(
                plan_of(Some(pb::FailureFieldLimits {
                    max_values: 0,
                    max_chars: 5000
                })),
                lim(1, 1000)
            );
        }
    }

    #[test]
    fn flush_always_carries_failed_histogram_field() {
        let mut ok = handicap_engine::StepWindow {
            step_id: "ok".into(),
            ts_second: 5,
            count: 0,
            error_count: 0,
            status_counts: Default::default(),
            histogram: hdrhistogram::Histogram::<u64>::new_with_bounds(1, 60_000_000, 3).unwrap(),
            failed_histogram: None,
            body_histogram: hdrhistogram::Histogram::<u64>::new_with_bounds(1, 60_000_000, 3)
                .unwrap(),
            body_failed_histogram: None,
            failure_kinds: Default::default(),
            failure_fields: None,
        };
        ok.histogram.record(1_000).unwrap();
        let mut bad = handicap_engine::StepWindow {
            step_id: "bad".into(),
            ts_second: 5,
            count: 0,
            error_count: 0,
            status_counts: Default::default(),
            histogram: hdrhistogram::Histogram::<u64>::new_with_bounds(1, 60_000_000, 3).unwrap(),
            failed_histogram: None,
            body_histogram: hdrhistogram::Histogram::<u64>::new_with_bounds(1, 60_000_000, 3)
                .unwrap(),
            body_failed_histogram: None,
            failure_kinds: Default::default(),
            failure_fields: None,
        };
        bad.record(2_000, 2_000, 500, Some("http_status"));
        let mut f = empty_flush();
        f.windows = vec![ok, bad];
        let batch = flush_to_batch(f, "r", "w").unwrap();
        let ok = batch.windows.iter().find(|w| w.step_id == "ok").unwrap();
        let bad = batch.windows.iter().find(|w| w.step_id == "bad").unwrap();
        assert_eq!(ok.failed_hdr_histogram.as_deref(), Some(&[][..]));
        assert!(
            bad.failed_hdr_histogram
                .as_ref()
                .is_some_and(|b| !b.is_empty())
        );
    }

    #[test]
    fn failed_histogram_is_field_7() {
        use prost::Message;
        let w = MetricWindow {
            failed_hdr_histogram: Some(vec![]),
            ..Default::default()
        };
        assert_eq!(w.encode_to_vec(), vec![0x3a, 0x00]);
    }

    fn window_flush() -> MetricFlush {
        let mut f = empty_flush();
        f.windows = vec![one_window()];
        f.reported_through_second = Some(41);
        f
    }

    #[test]
    fn flush_messages_batch_then_signal() {
        let msgs = flush_to_messages(window_flush(), "r", "w", true, false);
        assert_eq!(msgs.len(), 2);
        assert!(matches!(
            msgs[0].payload,
            Some(WorkerPayload::MetricBatch(_))
        ));
        match &msgs[1].payload {
            Some(WorkerPayload::ReportedThrough(rt)) => {
                assert_eq!(rt.run_id, "r");
                assert_eq!(rt.worker_id, "w");
                assert_eq!(rt.through_second, 41);
            }
            other => panic!("두 번째는 신호여야 한다: {other:?}"),
        }
    }

    /// `n`개의 연결 초: 41초부터 1초 간격, 수는 2.
    fn connection_seconds_of(n: i64) -> Vec<handicap_engine::ConnectionSecond> {
        (0..n)
            .map(|i| handicap_engine::ConnectionSecond {
                ts_second: 41 + i,
                opened: 2,
            })
            .collect()
    }

    fn sent_seconds(msg: &WorkerMessage) -> Vec<(i64, u64)> {
        match &msg.payload {
            Some(WorkerPayload::ConnectionSeconds(c)) => {
                assert_eq!((c.run_id.as_str(), c.worker_id.as_str()), ("r", "w"));
                c.seconds.iter().map(|s| (s.ts_second, s.opened)).collect()
            }
            other => panic!("연결 수 메시지여야 한다: {other:?}"),
        }
    }

    #[test]
    fn connection_seconds_go_between_batch_and_signal() {
        let mut f = window_flush();
        f.connection_seconds = connection_seconds_of(1);
        let msgs = flush_to_messages(f, "r", "w", true, true);
        assert_eq!(msgs.len(), 3);
        assert!(matches!(
            msgs[0].payload,
            Some(WorkerPayload::MetricBatch(_))
        ));
        assert_eq!(sent_seconds(&msgs[1]), vec![(41, 2)]);
        assert!(matches!(
            msgs[2].payload,
            Some(WorkerPayload::ReportedThrough(_))
        ));
    }

    #[test]
    fn connection_seconds_alone_do_not_make_a_batch() {
        let mut f = empty_flush();
        f.connection_seconds = connection_seconds_of(1);
        f.reported_through_second = Some(41);
        f.open_loop_started_at_ms = Some(1);
        let msgs = flush_to_messages(f, "r", "w", true, true);
        assert_eq!(msgs.len(), 2);
        assert_eq!(sent_seconds(&msgs[0]), vec![(41, 2)]);
        assert!(matches!(
            msgs[1].payload,
            Some(WorkerPayload::ReportedThrough(_))
        ));
    }

    #[test]
    fn connection_seconds_are_not_sent_when_not_wanted() {
        let mut f = empty_flush();
        f.connection_seconds = connection_seconds_of(1);
        f.reported_through_second = Some(41);
        f.open_loop_started_at_ms = Some(1);
        let msgs = flush_to_messages(f, "r", "w", true, false);
        assert_eq!(msgs.len(), 1);
        assert!(matches!(
            msgs[0].payload,
            Some(WorkerPayload::ReportedThrough(_))
        ));
    }

    #[test]
    fn connection_seconds_split_at_the_cap() {
        let n = handicap_proto::CONNECTION_SECONDS_MAX as i64 + 1;
        assert_eq!(n, 601);
        let mut f = empty_flush();
        f.connection_seconds = connection_seconds_of(n);
        let msgs = flush_to_messages(f, "r", "w", false, true);
        assert_eq!(msgs.len(), 2);
        let (first, second) = (sent_seconds(&msgs[0]), sent_seconds(&msgs[1]));
        assert_eq!((first.len(), second.len()), (600, 1));
        let got: Vec<(i64, u64)> = first.into_iter().chain(second).collect();
        let want: Vec<(i64, u64)> = (0..n).map(|i| (41 + i, 2)).collect();
        assert_eq!(got, want);
    }

    #[test]
    fn empty_flush_with_signal_sends_signal_only() {
        let mut f = empty_flush();
        f.reported_through_second = Some(41);
        f.open_loop_started_at_ms = Some(1);
        let msgs = flush_to_messages(f, "r", "w", true, false);
        assert_eq!(msgs.len(), 1);
        assert!(matches!(
            msgs[0].payload,
            Some(WorkerPayload::ReportedThrough(_))
        ));
    }

    #[test]
    fn signal_is_not_sent_when_not_wanted() {
        let msgs = flush_to_messages(window_flush(), "r", "w", false, false);
        assert_eq!(msgs.len(), 1);
        assert!(matches!(
            msgs[0].payload,
            Some(WorkerPayload::MetricBatch(_))
        ));
        let mut f = empty_flush();
        f.reported_through_second = Some(41);
        f.open_loop_started_at_ms = Some(1);
        assert!(flush_to_messages(f, "r", "w", false, false).is_empty());
    }

    #[test]
    fn empty_flush_is_skipped() {
        assert!(flush_to_batch(empty_flush(), "r", "w").is_none());
    }

    #[test]
    fn final_flush_with_only_dropped_is_sent() {
        let mut f = empty_flush();
        f.dropped = 7;
        let b = flush_to_batch(f, "r", "w").expect("dropped-only flush must be sent");
        assert_eq!(b.dropped, 7);
        assert_eq!(b.run_id, "r");
        assert_eq!(b.worker_id, "w");
    }

    #[test]
    fn batch_carries_open_loop_seconds_and_start() {
        let mut f = empty_flush();
        f.open_loop_seconds = vec![handicap_engine::OpenLoopSecond {
            ts_second: 5,
            launched: 1,
            completed: 2,
            dropped: 3,
        }];
        f.open_loop_started_at_ms = Some(5_123);
        let b = flush_to_batch(f, "r", "w").expect("must be sent");
        assert_eq!(
            b.open_loop_seconds,
            vec![pb::OpenLoopSecond {
                ts_second: 5,
                launched: 1,
                completed: 2,
                dropped: 3
            }]
        );
        assert_eq!(b.open_loop_started_at_ms, 5_123);
    }

    #[test]
    fn flush_with_only_open_loop_seconds_is_not_skipped() {
        let mut f = empty_flush();
        f.open_loop_seconds = vec![handicap_engine::OpenLoopSecond {
            ts_second: 5,
            launched: 1,
            completed: 0,
            dropped: 0,
        }];
        assert!(flush_to_batch(f, "r", "w").is_some());
    }

    #[test]
    fn missing_open_loop_start_maps_to_zero() {
        let mut f = empty_flush();
        f.dropped = 1;
        let b = flush_to_batch(f, "r", "w").unwrap();
        assert_eq!(b.open_loop_started_at_ms, 0);
    }

    #[test]
    fn pool_target_debug_redacts_token() {
        let t = PoolTarget {
            ips: vec![std::net::Ipv4Addr::LOCALHOST],
            port: 1,
            token: "s3cret-token".into(),
            worker_id: "w".into(),
            capacity_vus: 1,
        };
        let d = format!("{t:?}");
        assert!(!d.contains("s3cret-token"), "{d}");
        assert!(d.contains("[REDACTED]"), "{d}");
    }

    /// 약속한 벌보다 적게 받고 스트림이 닫히면 부하 없이 Failed 하나로 끝난다.
    #[tokio::test]
    async fn short_bundles_fail_before_load() {
        use handicap_worker_core::client::ForwarderTask;
        use wiremock::matchers::any;
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        Mock::given(any())
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;
        let yaml = format!(
            "version: 1\nname: short\nsteps:\n  - id: s1\n    name: s1\n    type: http\n    request:\n      method: GET\n      url: \"{}/x\"\n",
            server.uri()
        );
        let assignment = pb::RunAssignment {
            run_id: "r".into(),
            scenario_yaml: yaml,
            profile: Some(pb::Profile {
                vus: 1,
                duration_seconds: 5,
                ..Default::default()
            }),
            vu_count: 1,
            setup_bundle_count: 2,
            ..Default::default()
        };
        let (tx, mut out_rx) = mpsc::channel::<WorkerMessage>(8);
        let (in_tx, inbound_rx) = mpsc::channel::<pb::ServerMessage>(8);
        in_tx
            .send(pb::ServerMessage {
                payload: Some(ServerPayload::SetupBundleBatch(pb::SetupBundleBatch {
                    run_id: "r".into(),
                    bundles: vec![pb::SetupBundle::default()],
                })),
            })
            .await
            .unwrap();
        drop(in_tx);
        let link = WorkerLink {
            tx,
            assignment,
            inbound_rx,
            inbound_fwd: ForwarderTask::new(tokio::spawn(async {})),
            shutdown: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        };
        execute_assignment(link, "w".into(), CancellationToken::new())
            .await
            .unwrap();

        let mut sent = Vec::new();
        while let Some(m) = out_rx.recv().await {
            sent.push(m);
        }
        assert_eq!(sent.len(), 1, "{sent:?}");
        let Some(WorkerPayload::RunStatus(st)) = &sent[0].payload else {
            panic!("RunStatus가 아니다: {sent:?}");
        };
        assert_eq!(st.phase, pb::run_status::Phase::Failed as i32);
        assert_eq!(st.message, "setup bundles incomplete: got 1 of 2");
        assert_eq!(server.received_requests().await.unwrap().len(), 0);
    }

    /// 부하 시작 전 적재 단계만 돌려 본다: 보낸 메시지, `shutdown` 표지, 대상 서버가 받은 요청 수.
    /// `close_after`가 참이면 보낼 메시지를 다 보낸 뒤 스트림을 닫고, 아니면 연 채로 둔다.
    async fn run_until_load_ends(
        mut assignment: pb::RunAssignment,
        inbound: Vec<pb::ServerMessage>,
        close_after: bool,
    ) -> (Vec<WorkerMessage>, bool, usize) {
        use handicap_worker_core::client::ForwarderTask;
        use wiremock::matchers::any;
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        Mock::given(any())
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;
        assignment.run_id = "r".into();
        assignment.scenario_yaml = format!(
            "version: 1\nname: load\nsteps:\n  - id: s1\n    name: s1\n    type: http\n    request:\n      method: GET\n      url: \"{}/x\"\n",
            server.uri()
        );
        assignment.profile.get_or_insert_with(|| pb::Profile {
            vus: 1,
            duration_seconds: 5,
            ..Default::default()
        });
        assignment.vu_count = 1;
        let (tx, mut out_rx) = mpsc::channel::<WorkerMessage>(64);
        let (in_tx, inbound_rx) = mpsc::channel::<pb::ServerMessage>(8);
        for m in inbound {
            in_tx.send(m).await.unwrap();
        }
        let shutdown = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let link = WorkerLink {
            tx,
            assignment,
            inbound_rx,
            inbound_fwd: ForwarderTask::new(tokio::spawn(async {})),
            shutdown: shutdown.clone(),
        };
        if close_after {
            drop(in_tx);
            execute_assignment(link, "w".into(), CancellationToken::new())
                .await
                .unwrap();
        } else {
            execute_assignment(link, "w".into(), CancellationToken::new())
                .await
                .unwrap();
            drop(in_tx);
        }
        let mut sent = Vec::new();
        while let Some(m) = out_rx.recv().await {
            sent.push(m);
        }
        let requests = server.received_requests().await.unwrap().len();
        (sent, shutdown.load(Ordering::Relaxed), requests)
    }

    fn abort_for_r() -> pb::ServerMessage {
        pb::ServerMessage {
            payload: Some(ServerPayload::Abort(pb::AbortRun {
                run_id: "r".into(),
                reason: String::new(),
            })),
        }
    }

    fn only_status(sent: &[WorkerMessage]) -> &RunStatus {
        assert_eq!(sent.len(), 1, "{sent:?}");
        let Some(WorkerPayload::RunStatus(st)) = &sent[0].payload else {
            panic!("RunStatus가 아니다: {sent:?}");
        };
        st
    }

    fn bundles_assignment() -> pb::RunAssignment {
        pb::RunAssignment {
            setup_bundle_count: 2,
            ..Default::default()
        }
    }

    fn dataset_assignment() -> pb::RunAssignment {
        pb::RunAssignment {
            data_bindings: vec![pb::DataBinding {
                policy: pb::data_binding::Policy::PerVu as i32,
                seed: 1,
                row_count: 1,
            }],
            ..Default::default()
        }
    }

    /// 벌을 기다리는 동안 이 run의 Abort가 오면 Aborted 하나로 끝나고 부하는 나가지 않는다.
    #[tokio::test]
    async fn abort_while_waiting_for_bundles_reports_aborted() {
        let (sent, shutdown, requests) =
            run_until_load_ends(bundles_assignment(), vec![abort_for_r()], false).await;
        let st = only_status(&sent);
        assert_eq!(st.phase, pb::run_status::Phase::Aborted as i32);
        assert_eq!(st.message, "");
        assert!(shutdown, "Aborted는 정상 종료라 shutdown 표지를 세운다");
        assert_eq!(requests, 0);
    }

    /// 데이터셋 행을 기다리는 동안 스트림이 닫히면 Failed(표지는 세우지 않는다).
    #[tokio::test]
    async fn dataset_stream_close_reports_failed_without_shutdown_mark() {
        let (sent, shutdown, requests) =
            run_until_load_ends(dataset_assignment(), vec![], true).await;
        let st = only_status(&sent);
        assert_eq!(st.phase, pb::run_status::Phase::Failed as i32);
        assert_eq!(st.message, "dataset stream ended early (0/1 rows)");
        assert!(
            !shutdown,
            "Failed는 이미 끊긴 비정상이라 표지를 세우지 않는다"
        );
        assert_eq!(requests, 0);
    }

    /// 데이터셋 행을 기다리는 동안 이 run의 Abort가 오면 Aborted 하나로 끝난다.
    #[tokio::test]
    async fn abort_while_waiting_for_dataset_reports_aborted() {
        let (sent, shutdown, requests) =
            run_until_load_ends(dataset_assignment(), vec![abort_for_r()], false).await;
        let st = only_status(&sent);
        assert_eq!(st.phase, pb::run_status::Phase::Aborted as i32);
        assert_eq!(st.message, "");
        assert!(shutdown);
        assert_eq!(requests, 0);
    }

    /// 벌을 받는 동안 스트림이 닫혀도 `shutdown` 표지는 세우지 않는다(Failed).
    #[tokio::test]
    async fn bundle_stream_close_leaves_shutdown_mark_unset() {
        let (sent, shutdown, requests) =
            run_until_load_ends(bundles_assignment(), vec![], true).await;
        let st = only_status(&sent);
        assert_eq!(st.phase, pb::run_status::Phase::Failed as i32);
        assert_eq!(st.message, "setup bundles incomplete: got 0 of 2");
        assert!(!shutdown);
        assert_eq!(requests, 0);
    }

    /// 흐름마다 초당 `rates`인 1초와 값이 0인 1초.
    fn request_mix_profile(rates: &[f64]) -> pb::Profile {
        let segment = |rates: Vec<f64>| pb::FlowSegment {
            duration_seconds: 1,
            start: rates.clone(),
            end: rates,
        };
        pb::Profile {
            max_in_flight: Some(5),
            request_mix: Some(pb::RequestMix {
                segments: vec![segment(rates.to_vec()), segment(vec![0.0; rates.len()])],
                repeat: 1,
                owner_weights: vec![5],
                owner_index: 0,
                start_at_ms: None,
            }),
            ..Default::default()
        }
    }

    /// 배정이 준 시작 시각이 엔진에 그대로 간다.
    #[tokio::test]
    async fn request_mix_starts_at_the_assigned_time() {
        let requested = (handicap_engine::RunClock::default().now_ms() / 1_000 + 2) * 1_000;
        let mut profile = request_mix_profile(&[10.0]);
        profile.request_mix.as_mut().unwrap().start_at_ms = Some(requested);
        let assignment = pb::RunAssignment {
            profile: Some(profile),
            ..Default::default()
        };
        let (sent, _, _) = run_until_load_ends(assignment, vec![], false).await;
        let started: Vec<i64> = sent
            .iter()
            .filter_map(|m| match &m.payload {
                Some(WorkerPayload::MetricBatch(b)) => Some(b.open_loop_started_at_ms),
                _ => None,
            })
            .collect();
        assert!(!started.is_empty(), "{sent:?}");
        assert!(started.iter().all(|&ms| ms == requested), "{started:?}");
    }

    /// 계획이 시나리오와 어긋나면 데이터셋 행을 기다리지도, 부하를 걸지도 않고 Failed로 끝난다.
    #[tokio::test]
    async fn request_mix_shape_mismatch_fails_before_load() {
        let mut no_owner = request_mix_profile(&[10.0]);
        no_owner.request_mix.as_mut().unwrap().owner_index = 1;
        for (what, profile) in [
            ("흐름 수", request_mix_profile(&[10.0, 10.0])),
            ("NaN", request_mix_profile(&[f64::NAN])),
            ("부하기 자리", no_owner),
        ] {
            for assignment in [pb::RunAssignment::default(), dataset_assignment()] {
                let assignment = pb::RunAssignment {
                    profile: Some(profile.clone()),
                    ..assignment
                };
                let (sent, shutdown, requests) = tokio::time::timeout(
                    Duration::from_secs(10),
                    run_until_load_ends(assignment, vec![], false),
                )
                .await
                .unwrap_or_else(|_| panic!("{what}: 적재를 기다린다"));
                let st = only_status(&sent);
                assert_eq!(st.phase, pb::run_status::Phase::Failed as i32, "{what}");
                assert_eq!(
                    st.message, "요청별 목표 계획이 시나리오와 맞지 않아 실행하지 않았습니다",
                    "{what}"
                );
                assert!(shutdown, "{what}: 연결이 살아 있는 정상 종료다");
                assert_eq!(requests, 0, "{what}");
            }
        }
    }

    #[tokio::test]
    async fn request_mix_assignment_sends_the_planned_count() {
        let assignment = pb::RunAssignment {
            profile: Some(request_mix_profile(&[10.0])),
            ..Default::default()
        };
        let (sent, _, requests) = run_until_load_ends(assignment, vec![], false).await;
        let Some(WorkerPayload::RunStatus(st)) = &sent.last().unwrap().payload else {
            panic!("RunStatus로 끝나지 않았다: {sent:?}");
        };
        assert_eq!(st.phase, pb::run_status::Phase::Completed as i32);
        assert_eq!(requests, 10);
    }

    /// 길이(`run_duration_secs`)와 실행이 같은 칸을 고른다.
    #[tokio::test]
    async fn request_mix_wins_over_vu_stages() {
        let profile = pb::Profile {
            vu_stages: vec![pb::Stage {
                target: 1,
                duration_seconds: 9,
            }],
            ..request_mix_profile(&[10.0])
        };
        assert_eq!(run_duration_secs(&profile), 2);
        let assignment = pb::RunAssignment {
            profile: Some(profile),
            ..Default::default()
        };
        let (_, _, requests) = run_until_load_ends(assignment, vec![], false).await;
        assert_eq!(requests, 10);
    }

    /// `yaml_name`은 YAML 값 그대로(큰따옴표 이스케이프 가능).
    fn assignment_with(run_id: &str, yaml_name: &str) -> pb::RunAssignment {
        pb::RunAssignment {
            run_id: run_id.into(),
            scenario_yaml: format!("version: 1\nname: {yaml_name}\nsteps: []\n"),
            ..Default::default()
        }
    }

    #[test]
    fn aligned_log_offset_only_when_clock_really_aligned() {
        let ok = pb::RunAssignment {
            clock_offset_ms: Some(1500),
            ..Default::default()
        };
        assert_eq!(aligned_offset(&ok, &run_clock_for(&ok, 7)), Some(1500));
        // 하루를 넘는 값은 RunClock이 벽시계로 되돌린다 — 맞췄다고 알리면 안 된다.
        let huge = pb::RunAssignment {
            clock_offset_ms: Some(90_000_000),
            ..Default::default()
        };
        assert!(!run_clock_for(&huge, 7).is_aligned());
        assert_eq!(aligned_offset(&huge, &run_clock_for(&huge, 7)), None);
        let none = pb::RunAssignment::default();
        assert_eq!(aligned_offset(&none, &run_clock_for(&none, 7)), None);
    }

    #[test]
    fn assignment_offset_aligns_run_clock() {
        let with = pb::RunAssignment {
            clock_offset_ms: Some(1500),
            ..Default::default()
        };
        assert!(run_clock_for(&with, 7).is_aligned());
        let without = pb::RunAssignment::default();
        assert_eq!(run_clock_for(&without, 7), RunClock::new(7, None));
        assert!(!run_clock_for(&without, 7).is_aligned());
    }

    #[test]
    fn run_started_event_sanitizes_scenario_name_and_run_id() {
        let ev = run_started_event(&assignment_with("r\n1\u{202E}", r#""a\u2066b\tc""#));
        assert_eq!(
            ev,
            PoolEvent::RunStarted {
                run_id: "r\u{FFFD}1\u{FFFD}".into(),
                scenario_name: Some("a\u{FFFD}b\u{FFFD}c".into()),
            }
        );
    }

    #[test]
    fn run_started_event_clips_run_id_to_64_and_name_to_80() {
        let ev = run_started_event(&assignment_with(&"r".repeat(100), &"가".repeat(100)));
        let PoolEvent::RunStarted {
            run_id,
            scenario_name,
        } = ev
        else {
            panic!("{ev:?}");
        };
        assert_eq!(run_id.chars().count(), 64);
        assert_eq!(scenario_name.unwrap().chars().count(), 80);
    }

    #[test]
    fn run_started_event_without_parsable_scenario_has_no_name() {
        let a = pb::RunAssignment {
            run_id: "r1".into(),
            scenario_yaml: "not: [valid".into(),
            ..Default::default()
        };
        assert_eq!(
            run_started_event(&a),
            PoolEvent::RunStarted {
                run_id: "r1".into(),
                scenario_name: None,
            }
        );
    }

    #[test]
    fn excluded_candidate_reasons() {
        assert!(!excludes_candidate(&FailReason::Unreachable));
        assert!(excludes_candidate(&FailReason::AuthFailed));
        assert!(excludes_candidate(&FailReason::Protocol));
        assert!(excludes_candidate(&FailReason::Rejected("x".into())));
    }

    fn closed_port() -> u16 {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    }

    fn args_for(p: u16) -> WorkerArgs {
        WorkerArgs {
            controller: format!("http://127.0.0.1:{p}"),
            run_id: None,
            worker_id: Some("t".into()),
            capacity_vus: 1000,
            token: None,
        }
    }

    #[tokio::test]
    async fn run_pool_until_returns_when_precancelled() {
        let c = CancellationToken::new();
        c.cancel();
        tokio::time::timeout(
            Duration::from_secs(2),
            run_pool_until(args_for(closed_port()), c),
        )
        .await
        .expect("must return")
        .unwrap();
    }

    #[tokio::test]
    async fn run_pool_until_stops_on_cancel_during_backoff() {
        let c = CancellationToken::new();
        let c2 = c.clone();
        let h = tokio::spawn(run_pool_until(args_for(closed_port()), c));
        tokio::time::sleep(Duration::from_millis(300)).await;
        c2.cancel();
        tokio::time::timeout(Duration::from_secs(2), h)
            .await
            .expect("must stop")
            .unwrap()
            .unwrap();
    }

    #[test]
    fn phase_for_aborted_is_aborted() {
        let res: Result<(), EngineError> = Err(EngineError::Aborted);
        let (phase, msg) = phase_for_result(&res);
        assert_eq!(phase, pb::run_status::Phase::Aborted as i32);
        assert_eq!(msg, "");
    }

    #[test]
    fn phase_for_ok_is_completed() {
        let (phase, _) = phase_for_result(&Ok(()));
        assert_eq!(phase, pb::run_status::Phase::Completed as i32);
    }

    #[test]
    fn phase_for_other_error_is_failed() {
        let res: Result<(), EngineError> = Err(EngineError::AllVusFailed {
            failed: 5,
            total: 5,
            cause: None,
        });
        let (phase, msg) = phase_for_result(&res);
        assert_eq!(phase, pb::run_status::Phase::Failed as i32);
        assert!(!msg.is_empty(), "failure message should be non-empty");
    }

    /// 실패 글은 `runs.message`(DB·화면)로 간다 — 주소의 비밀·호스트가 실리면 안 된다.
    #[tokio::test]
    async fn phase_for_http_error_drops_url() {
        let secret = "SECRET_QUERY_TOKEN_7a31";
        let port = {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap().port()
        };
        let err = reqwest::Client::new()
            .get(format!("http://127.0.0.1:{port}/pay?token={secret}"))
            .send()
            .await
            .expect_err("닫힌 포트");
        let res: Result<(), EngineError> = Err(EngineError::Http(err));
        assert!(
            res.as_ref().unwrap_err().to_string().contains(secret),
            "전제: Display는 주소를 싣는다"
        );
        let (phase, msg) = phase_for_result(&res);
        assert_eq!(phase, pb::run_status::Phase::Failed as i32);
        assert!(msg.starts_with("http: "), "{msg}");
        assert!(!msg.contains(secret), "{msg}");
        assert!(!msg.contains("127.0.0.1"), "{msg}");
    }

    /// 화면에 그대로 나가는 실패 글(모든 VU 실패의 원인)은 바뀌지 않는다.
    #[test]
    fn phase_for_all_vus_failed_keeps_display() {
        let res: Result<(), EngineError> = Err(EngineError::AllVusFailed {
            failed: 5,
            total: 5,
            cause: Some("template: cannot cast {{token}} to num".to_string()),
        });
        let (_, msg) = phase_for_result(&res);
        assert_eq!(
            msg,
            "all VUs failed (5/5): template: cannot cast {{token}} to num"
        );
    }

    #[test]
    fn resolve_worker_id_prefers_explicit_arg() {
        assert_eq!(
            resolve_worker_id(Some("w-explicit".to_string()), "run-1", None),
            "w-explicit"
        );
    }

    #[test]
    fn resolve_worker_id_falls_back_to_completion_index() {
        // K8s Indexed Job: no --worker-id, JOB_COMPLETION_INDEX present.
        assert_eq!(
            resolve_worker_id(None, "run-9", Some("3".to_string())),
            "run-9-w3"
        );
    }

    #[test]
    fn resolve_worker_id_defaults_when_nothing_present() {
        // Neither arg nor env (shouldn't happen in practice) → deterministic id.
        assert_eq!(resolve_worker_id(None, "run-9", None), "run-9-w0");
    }

    #[test]
    fn run_duration_uses_vu_stage_sum() {
        let p = pb::Profile {
            duration_seconds: 0,
            vu_stages: vec![
                pb::Stage {
                    target: 5,
                    duration_seconds: 3,
                },
                pb::Stage {
                    target: 1,
                    duration_seconds: 4,
                },
            ],
            ..Default::default()
        };
        assert_eq!(run_duration_secs(&p), 7);
        assert!(proto_is_vu_curve(&p));
        assert!(!proto_is_open_loop(&p));

        // When both vu_stages and stages are set, the VU curve wins: run_duration_secs and
        // dispatch both check request_mix, then vu_stages, then stages.
        let p2 = pb::Profile {
            vu_stages: p.vu_stages.clone(),
            stages: vec![pb::Stage {
                target: 100,
                duration_seconds: 99,
            }],
            ..Default::default()
        };
        assert_eq!(run_duration_secs(&p2), 7); // vu_stages sum (3+4), not stages' 99
        assert!(proto_is_vu_curve(&p2));
        // Non-empty stages make this true; dispatch checks is_vu_curve before it.
        assert!(proto_is_open_loop(&p2));
    }

    #[test]
    fn stages_wiring() {
        let p = pb::Profile {
            duration_seconds: 10,
            ..Default::default()
        };
        assert!(!proto_is_open_loop(&p));
        assert_eq!(run_duration_secs(&p), 10);

        let p_with_stages = pb::Profile {
            stages: vec![
                pb::Stage {
                    target: 200,
                    duration_seconds: 30,
                },
                pb::Stage {
                    target: 0,
                    duration_seconds: 30,
                },
            ],
            ..Default::default()
        };
        assert!(proto_is_open_loop(&p_with_stages));
        assert_eq!(run_duration_secs(&p_with_stages), 60);

        let mixed = request_mix_profile(&[10.0]);
        assert!(mixed.target_rps.is_none() && mixed.stages.is_empty());
        assert!(proto_is_open_loop(&mixed));
    }

    // ---- pool worker id tests ----

    #[test]
    fn pool_worker_id_explicit_override() {
        assert_eq!(resolve_pool_worker_id(Some("w-x".into())), "w-x");
    }

    #[test]
    fn pool_worker_id_random_is_nonempty_and_stable() {
        // When no explicit id, a fresh ULID (26 Crockford chars) is generated.
        // Process-lifetime stability is guaranteed by run_pool calling this once
        // outside its loop.
        let id = resolve_pool_worker_id(None);
        assert_eq!(id.len(), 26);
        assert!(!id.is_empty());
    }

    // ---- run_dispatch routing tests (user override: should_run_pool predicate) ----

    #[test]
    fn should_run_pool_returns_false_when_run_id_present() {
        let args = WorkerArgs {
            controller: "http://x".into(),
            run_id: Some("r1".into()),
            worker_id: None,
            capacity_vus: 1,
            token: None,
        };
        assert!(!should_run_pool(&args));
    }

    #[test]
    fn should_run_pool_returns_true_when_run_id_absent() {
        let args = WorkerArgs {
            controller: "http://x".into(),
            run_id: None,
            worker_id: None,
            capacity_vus: 1,
            token: None,
        };
        assert!(should_run_pool(&args));
    }

    #[test]
    fn resolve_hostname_returns_string_or_empty() {
        // 머신마다 값이 다르므로 "panic 없이 String 반환"만 단언(빈 폴백 포함 OK).
        let h = resolve_hostname();
        let _ = h.len(); // 호출이 패닉하지 않음
    }

    #[test]
    fn worker_id_is_stable_reflects_explicit_id() {
        assert!(
            worker_id_is_stable(&Some("w1".to_string())),
            "explicit --worker-id → stable"
        );
        assert!(!worker_id_is_stable(&None), "auto random ULID → ephemeral");
    }

    #[test]
    fn maps_graceful_cap_seconds_to_duration() {
        let p = pb::Profile {
            graceful_ramp_down_seconds: Some(7),
            ..Default::default()
        };
        assert_eq!(proto_graceful_ramp_down(&p), Some(Duration::from_secs(7)));

        let p_absent = pb::Profile {
            graceful_ramp_down_seconds: None,
            ..Default::default()
        };
        assert_eq!(proto_graceful_ramp_down(&p_absent), None);
    }

    #[test]
    fn connect_timeout_maps_seconds_to_duration() {
        // E3: proto optional uint32 → Option<Duration> 직결.
        let p = pb::Profile {
            duration_seconds: 10,
            http_timeout_seconds: 30,
            connect_timeout_seconds: Some(3),
            ..Default::default()
        };
        assert_eq!(
            proto_connect_timeout(&p),
            Some(std::time::Duration::from_secs(3))
        );
    }

    #[test]
    fn connect_timeout_absent_maps_to_none() {
        // 구 컨트롤러(필드 부재) → None → 빌더 호출 없음(byte-identical).
        let p = pb::Profile {
            duration_seconds: 10,
            http_timeout_seconds: 30,
            ..Default::default()
        };
        assert_eq!(proto_connect_timeout(&p), None);
    }

    #[test]
    fn connect_timeout_zero_maps_to_none() {
        // Some(0)을 그대로 넘기면 reqwest가 "즉시 실패" 타임아웃을 설치해 모든 요청이
        // 깨진다. 컨트롤러가 0을 거부하지만 워커가 신뢰 경계 —
        // http_timeout_seconds==0 → 30 방어(lib.rs:243-249)와 같은 자리.
        let p = pb::Profile {
            duration_seconds: 10,
            http_timeout_seconds: 30,
            connect_timeout_seconds: Some(0),
            ..Default::default()
        };
        assert_eq!(proto_connect_timeout(&p), None);
    }

    #[tokio::test]
    async fn abort_listener_explicit_abort_cancels() {
        let (tx, rx) = mpsc::channel::<pb::ServerMessage>(4);
        let cancel = CancellationToken::new();
        let h = tokio::spawn(abort_listener_loop(rx, "run-1".to_string(), cancel.clone()));
        tx.send(pb::ServerMessage {
            payload: Some(ServerPayload::Abort(pb::AbortRun {
                run_id: "run-1".to_string(),
                reason: "user".to_string(),
            })),
        })
        .await
        .unwrap();
        h.await.unwrap();
        assert!(cancel.is_cancelled());
    }

    #[tokio::test]
    async fn abort_listener_inbound_close_cancels() {
        // R4b: 컨트롤러 크래시 시뮬레이션 — 명시적 Abort 없이 송신자 drop으로 스트림 close.
        let (tx, rx) = mpsc::channel::<pb::ServerMessage>(4);
        let cancel = CancellationToken::new();
        let h = tokio::spawn(abort_listener_loop(rx, "run-1".to_string(), cancel.clone()));
        drop(tx);
        h.await.unwrap();
        assert!(cancel.is_cancelled());
    }

    #[tokio::test]
    async fn abort_listener_aborted_before_close_no_false_positive() {
        // 정상 완료 경로: 호출부가 listener를 먼저 abort → 그 뒤 스트림이 닫혀도 취소 안 됨.
        let (tx, rx) = mpsc::channel::<pb::ServerMessage>(4);
        let cancel = CancellationToken::new();
        let h = tokio::spawn(abort_listener_loop(rx, "run-1".to_string(), cancel.clone()));
        h.abort();
        let _ = h.await;
        drop(tx);
        tokio::task::yield_now().await;
        assert!(!cancel.is_cancelled());
    }

    #[test]
    fn error_kind_stats_map_to_proto_wire_strings() {
        use handicap_engine::{ErrorKind, ErrorKindStat};
        let out = error_kind_stats_to_proto(vec![
            ErrorKindStat {
                step_id: "s1".into(),
                kind: ErrorKind::ConnectRefused,
                count: 3,
            },
            ErrorKindStat {
                step_id: "s2".into(),
                kind: ErrorKind::LocalPortExhaustion,
                count: 1,
            },
        ]);
        assert_eq!(out.len(), 2);
        assert_eq!(
            (out[0].step_id.as_str(), out[0].kind.as_str(), out[0].count),
            ("s1", "connect_refused", 3)
        );
        assert_eq!(
            (out[1].step_id.as_str(), out[1].kind.as_str(), out[1].count),
            ("s2", "local_port_exhaustion", 1)
        );
    }

    #[test]
    fn loop_exit_stats_map_to_proto_wire_values() {
        use handicap_engine::{LoopExitOutcome, LoopExitStat};
        let out = loop_exit_stats_to_proto(vec![
            LoopExitStat {
                step_id: "l1".into(),
                pass_bucket: 21,
                outcome: LoopExitOutcome::Truncated,
                count: 2,
                pass_sum: 90,
            },
            LoopExitStat {
                step_id: "l1".into(),
                pass_bucket: 3,
                outcome: LoopExitOutcome::Exhausted,
                count: 1,
                pass_sum: 3,
            },
        ]);
        assert_eq!(
            out.iter()
                .map(|s| (
                    s.step_id.as_str(),
                    s.pass_bucket,
                    s.outcome,
                    s.count,
                    s.pass_sum
                ))
                .collect::<Vec<_>>(),
            vec![("l1", 21, 2, 2, 90), ("l1", 3, 1, 1, 3)]
        );
    }

    /// C1 sentinel `pb::Profile` — 컨트롤러 픽스처(`grpc/profile.rs`)와 같은
    /// 값으로 골랐다(가독성 규약일 뿐 크로스-크레이트로 강제되지 않는다 —
    /// 드리프트해도 양쪽 테스트는 각자 옳다). 필드마다 다르다.
    ///
    /// ⚠ `..Default::default()` 금지 — 16필드 전부 명시하는 것이 목적이다
    /// (proto 필드 추가 시 여기서 컴파일 에러가 나야 한다).
    ///
    /// ⚠ `target_rps` + `stages` + `vu_stages`를 **동시에** 채운 것은 **의도**다.
    /// 실제 run에선 `validate_run_config`가 거부하는 조합이지만, 순수 매핑
    /// 함수는 검증을 하지 않고, 세 필드를 모두 채워야 같은-타입 이웃 전치
    /// 판별력이 최대가 된다. "잘못된 픽스처"로 보고 고치지 말 것.
    fn c1_pb_profile() -> pb::Profile {
        pb::Profile {
            vus: 11,
            ramp_up_seconds: 22,
            duration_seconds: 33,
            loop_breakdown_cap: 44,
            http_timeout_seconds: 55,
            think_time: Some(pb::ThinkTime {
                min_ms: 66,
                max_ms: 77,
            }),
            think_seed: Some(88),
            target_rps: Some(99),
            max_in_flight: Some(111),
            stages: vec![pb::Stage {
                target: 122,
                duration_seconds: 133,
            }],
            measure_phases: true,
            // 원소 2개 필수 — 파생 duration(합=332)이 자기 구성요소와
            // 겹치지 않아야 sentinel 유일성이 유지된다.
            vu_stages: vec![
                pb::Stage {
                    target: 144,
                    duration_seconds: 155,
                },
                pb::Stage {
                    target: 166,
                    duration_seconds: 177,
                },
            ],
            ramp_down_immediate: false,
            graceful_ramp_down_seconds: Some(188),
            connect_timeout_seconds: Some(199),
            latency_basis: 1,
            request_mix: None,
            connection_mode: 1,
        }
    }

    fn c1_dataset() -> Arc<DataSet> {
        Arc::new(DataSet {
            policy: BindingPolicy::PerVu,
            seed: 255,
            rows: vec![BTreeMap::from([("k".to_string(), "v".to_string())])],
        })
    }

    /// C1(워커): 전 필드 sentinel.
    ///
    /// `..` 없는 **전 필드 구조분해**가 핵심 장치다 — `RunPlan`에 필드가
    /// 추가되면 이 패턴이 컴파일 에러를 낸다. (`RunPlan`은 `PartialEq`를
    /// 파생하지 않고, `Vec<Arc<DataSet>>` 때문에 파생시키려면 엔진
    /// 프로덕션 타입까지 손대야 하므로 통째 비교 대신 이 방식을 쓴다.)
    /// 구조분해한 바인딩은 **전부 단언**한다 — 안 하면 `unused_variables`가
    /// `-D warnings`(게이트가 `--all-targets`)로 실패한다.
    #[test]
    fn c1_worker_all_fields_map_to_distinct_sentinels() {
        let env = BTreeMap::from([("E".to_string(), "1".to_string())]);
        let ds = c1_dataset();
        let given_clock = RunClock::new(0, Some(1000));
        let given_bundle = Arc::new(handicap_engine::SetupBundle::default());
        let plan = to_run_plan(
            &c1_pb_profile(),
            233,
            244,
            255,
            env.clone(),
            vec![Arc::clone(&ds)],
            given_clock,
            vec![Arc::clone(&given_bundle)],
            Some(&pb::FailureFieldLimits {
                max_values: 37,
                max_chars: 411,
            }),
        );

        let RunPlan {
            vus,
            ramp_up,
            duration,
            env: plan_env,
            loop_breakdown_cap,
            vu_offset,
            shard_index,
            data_bindings,
            http_timeout,
            think_time,
            think_seed,
            target_rps,
            max_in_flight,
            stages,
            measure_phases,
            vu_stages,
            ramp_down,
            graceful_ramp_down,
            connect_timeout,
            latency_basis,
            setup_bundles,
            clock,
            failure_field_limits,
            connection_mode,
        } = plan;
        assert_eq!(clock, given_clock, "clock");
        assert_eq!(
            failure_field_limits,
            handicap_engine::FailureFieldLimits {
                max_values: 37,
                max_chars: 411
            },
            "failure_field_limits"
        );
        assert_eq!(
            connection_mode,
            ConnectionMode::PerIteration,
            "connection_mode"
        );
        assert_eq!(setup_bundles.len(), 1, "setup_bundles.len");
        assert!(
            Arc::ptr_eq(&setup_bundles[0], &given_bundle),
            "벌은 같은 Arc를 그대로 전달해야 한다"
        );

        assert_eq!(
            vus, 233,
            "vus는 첫 u32 인자에서 온다 — 호출부 전치는 e2e가 잡는다"
        );
        assert_eq!(vu_offset, 244, "vu_offset");
        assert_eq!(shard_index, 255, "shard_index");
        assert_eq!(ramp_up, Duration::from_secs(22), "ramp_up");
        // 파생값: run_duration_secs가 vu_stages 우선 → 155 + 177 = 332.
        // (입력 duration_seconds=33이 아니다.)
        assert_eq!(duration, Duration::from_secs(332), "duration(vu_stages 합)");
        assert_eq!(plan_env, env, "env");
        assert_eq!(loop_breakdown_cap, 44, "loop_breakdown_cap");
        assert_eq!(data_bindings.len(), 1, "data_bindings.len");
        assert!(
            Arc::ptr_eq(&data_bindings[0], &ds),
            "data_bindings는 같은 Arc를 그대로 전달해야 한다"
        );
        assert_eq!(http_timeout, Duration::from_secs(55), "http_timeout");
        assert_eq!(
            think_time.map(|t| (t.min_ms, t.max_ms)),
            Some((66, 77)),
            "think_time"
        );
        assert_eq!(think_seed, Some(88), "think_seed");
        assert_eq!(target_rps, Some(99), "target_rps");
        assert_eq!(max_in_flight, Some(111), "max_in_flight");
        assert_eq!(
            stages.map(|v| v
                .iter()
                .map(|s| (s.target, s.duration_seconds))
                .collect::<Vec<_>>()),
            Some(vec![(122, 133)]),
            "stages"
        );
        assert!(measure_phases, "measure_phases");
        assert_eq!(
            vu_stages.map(|v| v
                .iter()
                .map(|s| (s.target, s.duration_seconds))
                .collect::<Vec<_>>()),
            Some(vec![(144, 155), (166, 177)]),
            "vu_stages"
        );
        assert_eq!(ramp_down, RampDown::Graceful, "ramp_down");
        assert_eq!(
            graceful_ramp_down,
            Some(Duration::from_secs(188)),
            "graceful_ramp_down"
        );
        assert_eq!(
            connect_timeout,
            Some(Duration::from_secs(199)),
            "connect_timeout"
        );
        assert_eq!(
            latency_basis,
            handicap_engine::LatencyBasis::Body,
            "latency_basis"
        );
    }

    /// C2(워커): 전부 부재/기본.
    ///
    /// ⚠ 기대값이 입력의 직역이 **아니다**: `http_timeout_seconds = 0`은
    /// 0-폴백으로 **30초**가 되고(`Duration::ZERO`를 기대하면 엉뚱한 이유로
    /// RED), 모든 stage 리스트가 비어 `duration`은 `duration_seconds`로
    /// 폴백하며, `ramp_down_immediate=false` → `Graceful`이다.
    #[test]
    fn c2_worker_absent_and_defaults() {
        let p = pb::Profile {
            vus: 0,
            ramp_up_seconds: 0,
            duration_seconds: 7,
            loop_breakdown_cap: 0,
            http_timeout_seconds: 0,
            think_time: None,
            think_seed: None,
            target_rps: None,
            max_in_flight: None,
            stages: vec![],
            measure_phases: false,
            vu_stages: vec![],
            ramp_down_immediate: false,
            graceful_ramp_down_seconds: None,
            connect_timeout_seconds: None,
            latency_basis: 0,
            request_mix: None,
            connection_mode: 0,
        };
        let plan = to_run_plan(
            &p,
            0,
            0,
            0,
            BTreeMap::new(),
            vec![],
            RunClock::default(),
            vec![],
            None,
        );

        assert_eq!(plan.stages, None, "빈 stages → None");
        assert_eq!(plan.vu_stages, None, "빈 vu_stages → None");
        assert_eq!(plan.think_time, None, "think_time");
        assert_eq!(plan.think_seed, None, "think_seed");
        assert_eq!(plan.target_rps, None, "target_rps");
        assert_eq!(plan.max_in_flight, None, "max_in_flight");
        assert_eq!(plan.graceful_ramp_down, None, "graceful_ramp_down");
        assert_eq!(plan.connect_timeout, None, "connect_timeout");
        assert!(!plan.measure_phases, "measure_phases");
        assert_eq!(plan.ramp_down, RampDown::Graceful, "ramp_down");
        assert_eq!(plan.duration, Duration::from_secs(7), "duration은 폴백");
        assert!(plan.data_bindings.is_empty(), "data_bindings");
        // 0-폴백. C4와 중복이지만 spec §4.2가 명시적으로 요구한다 — 이 단언이
        // 없으면 위 ⚠ 주석이 존재하지 않는 커버리지를 사칭한다.
        assert_eq!(
            plan.http_timeout,
            Duration::from_secs(30),
            "http_timeout 0-폴백"
        );
    }

    /// C3(워커): `bool` 2상태 → `RampDown`.
    ///
    /// **이 케이스가 없으면 `ramp_down: RampDown::Graceful` 하드코딩 회귀가
    /// 전 케이스를 통과한다** — C1·C2가 둘 다 `false`쪽이기 때문이다.
    /// 이 슬라이스가 겨냥하는 placeholder 실패 모드 그 자체다(R6).
    #[test]
    fn c3_worker_ramp_down_immediate_maps_to_immediate() {
        let mut p = c1_pb_profile();
        p.ramp_down_immediate = true;
        let plan = to_run_plan(
            &p,
            1,
            0,
            0,
            BTreeMap::new(),
            vec![],
            RunClock::default(),
            vec![],
            None,
        );
        assert_eq!(plan.ramp_down, RampDown::Immediate, "true → Immediate");
        // 다른 bool이 이 자리를 대신 채우고 있지 않은지 교차 확인.
        assert!(plan.measure_phases, "measure_phases는 여전히 true");
    }

    #[test]
    fn connection_mode_other_values_mean_reuse() {
        for wire in [0, 7] {
            let mut p = c1_pb_profile();
            p.connection_mode = wire;
            let plan = to_run_plan(
                &p,
                1,
                0,
                0,
                BTreeMap::new(),
                vec![],
                RunClock::default(),
                vec![],
                None,
            );
            assert_eq!(plan.connection_mode, ConnectionMode::Reuse, "wire {wire}");
        }
    }

    /// C4: `http_timeout_seconds == 0` → 30초 폴백(옛 컨트롤러 호환).
    /// `!= 0` 경로는 C1(55초)이 덮는다.
    #[test]
    fn c4_worker_http_timeout_zero_falls_back_to_30s() {
        let mut p = c1_pb_profile();
        p.http_timeout_seconds = 0;
        let plan = to_run_plan(
            &p,
            1,
            0,
            0,
            BTreeMap::new(),
            vec![],
            RunClock::default(),
            vec![],
            None,
        );
        assert_eq!(plan.http_timeout, Duration::from_secs(30));
    }
}
