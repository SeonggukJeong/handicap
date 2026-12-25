use std::collections::{BTreeSet, HashMap, VecDeque};
use std::pin::Pin;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use futures::Stream;
use tokio::sync::{Mutex, watch};
use tokio_stream::StreamExt;
use tokio_stream::wrappers::ReceiverStream;
use tokio_util::sync::CancellationToken;
use tonic::{Request, Response, Status, Streaming};
use tracing::{error, info, warn};

use handicap_engine::SetupBundle;
use handicap_proto::v1 as pb;
use pb::coordinator_server::Coordinator;
use pb::server_message::Payload as ServerPayload;
use pb::worker_message::Payload as WorkerPayload;
use pb::{AbortRun, Profile, RunAssignment, ServerMessage, WorkerMessage};

use crate::auto_stop::{AutoStopRecord, StopInfo, StopKind};
use crate::binding::Mapping;
use crate::dispatcher::SharedDispatcher;
use crate::grpc::setup_bundles::{SetupSend, bundle_share, stream_setup_bundles};
use crate::grpc::shard::{self, shard_split};
use crate::latency_basis::LatencyBasis;
use crate::stair::BandKind;
use crate::stair_live::LiveState;
use crate::stair_monitor::{MonitorHandle, MonitorMsg, StairMonitor, run_monitor};
use crate::store::Db;
use crate::store::runs::{self, RunStatus};

mod clock;
mod connection_seconds;
mod worker_health;
pub(crate) use clock::pool_clock_max_age_ms;
pub use worker_health::HealthLiveness;

const DATASET_BATCH_ROWS: i64 = 1000;

/// How long a pool entry left awaiting re-register survives before it is removed.
const AWAIT_REREGISTER_GRACE: Duration = Duration::from_secs(10);

/// Shortest lifetime of a 「제외」 tombstone, whatever the stale timeout: it matches the
/// worker's reconnect total cap (worker-core `reconnect::TOTAL_CAP`, 60 s), so a worker
/// still in reconnect backoff when it re-registers is bounced.
const TOMBSTONE_MIN_LIFETIME: Duration = Duration::from_secs(60);

/// Abort reason for an idle (empty run_id) register on a controller that is not in pool mode.
const NOT_POOL_MODE_REASON: &str = "controller is not in pool mode";
/// AbortRun reason for a register that arrives after the controller aborted the run.
const ABORTED_BEFORE_ASSIGNMENT_REASON: &str = "run aborted before assignment";
/// AbortRun reason for a register naming a run that is not active.
const RUN_NOT_ACTIVE_REASON: &str = "run is not active";

/// Default per-worker VU capacity used to derive the worker count N. Overridable
/// via the controller's `--worker-capacity-vus` flag (spec §2.1).
pub const DEFAULT_WORKER_CAPACITY_VUS: u32 = 2000;

/// How long to wait for all N workers to register before failing the run
/// fast (spec §8.3). Aligned with worker-core `reconnect::TOTAL_CAP` (60s).
/// In tests a shorter value lets `watchdog_fires_after_deadline` use a real
/// (non-paused) timer without burning wall-clock seconds — sqlx pool management
/// uses `tokio::time::timeout` internally, so `start_paused` causes PoolTimedOut.
#[cfg(not(test))]
const REGISTRATION_DEADLINE: Duration = Duration::from_secs(60);
#[cfg(test)]
const REGISTRATION_DEADLINE: Duration = Duration::from_millis(200);

// ---- PendingDataBinding / PendingAssignment (unchanged) ----

#[derive(Debug, Clone)]
pub struct PendingDataBinding {
    pub dataset_id: String,
    pub policy: pb::data_binding::Policy,
    pub seed: u32,
    pub mappings: Vec<Mapping>,
    pub row_count: u64,
}

/// One worker's resolved dataset stream for ONE binding: which rows to fetch +
/// the mappings to apply + which binding it is. For unique these are a disjoint
/// slice (`offset_i..offset_i+count_i`); for replicated policies it's the whole
/// dataset (`offset 0`). `binding_index` tags the emitted `DatasetBatch` so the
/// worker routes rows to the right binding. (spec §4.4)
struct WorkerStream {
    dataset_id: String,
    mappings: Vec<Mapping>,
    offset: u64,
    count: u64,
    binding_index: u32,
}

/// Worker-common base for a run's assignment (scenario/profile/env/bindings).
/// Per-worker shard fields are filled at register time. `data_bindings` is the
/// full ordered list of N independent bindings (the legacy single binding is
/// folded to a 1-element vec upstream).
#[derive(Debug, Clone)]
pub struct PendingAssignment {
    pub scenario_yaml: String,
    pub profile: Profile,
    pub env: HashMap<String, String>,
    pub data_bindings: Vec<PendingDataBinding>,
    /// 계단 설정(proto엔 없다) — 자동 정지 감시를 띄울지 정한다.
    pub stair: Option<crate::stair::StairConfig>,
    /// 부하 전에 실행한 준비의 결과 벌(자리 k = k번째 실행). 배정과 데이터셋 행 뒤에 부하기마다
    /// 자기 몫을 보낸다. 준비를 나눠 쓰지 않는 run은 `None`. run이 표에서 빠질 때 함께 버려진다.
    pub setup_bundles: Option<Arc<[Arc<SetupBundle>]>>,
    /// 부하기로 가는 스텝에 응답 본문 검사 줄이 있다 — 본문 검사를 모르는 옛 부하기
    /// (`Register.checks_body` 거짓)는 부하 전에 막는다. 준비를 컨트롤러가 나눠 실행하는 run의
    /// 준비 스텝은 부하기로 가지 않으므로 세지 않는다(`api::runs::build_launch`가 정한다).
    pub checks_body: bool,
    /// 부하기로 가는 스텝에 응답 글자 인코딩이 걸린 게 있다(본문 검사 줄 또는 `response_charset`) —
    /// 자동 판단을 모르는 옛 부하기(`Register.decodes_charset` 거짓)는 부하 전에 막는다.
    /// `checks_body`와 같은 규칙으로 준비 스텝을 센다(`api::runs::build_launch`).
    pub decodes_charset: bool,
    /// 부하기로 가는 본 스텝에 실패 응답 칸(`failure_fields`)을 고른 게 있다 — 칸을 모으지 못하는
    /// 옛 부하기(`Register.collects_failure_fields` 거짓)는 부하 전에 막는다. 칸은 본 스텝에만 있을 수
    /// 있어(준비 스텝은 시나리오 읽기에서 거절) 준비를 나눠 실행해도 이 값과 무관하다. `Some`이면
    /// 할당에 상한(`failure_field_limits`)도 싣는다. `api::runs::spawn_run`이 만든 스냅샷을 그대로 받는다.
    pub failure_fields: Option<Arc<crate::failure_fields::FailureFieldsSnapshot>>,
    /// 시나리오에 흐름 나누기(`type: mix`)가 있다 — 그 스텝을 모르는 옛 부하기
    /// (`Register.runs_request_mix` 거짓)는 부하 전에 막는다.
    pub has_mix: bool,
}

pub(crate) type WorkerTx = tokio::sync::mpsc::Sender<Result<ServerMessage, Status>>;

/// 부하기가 `Register`에 실어 알리는 능력 열. 풀 등록이 칸마다 bool을 받지 않도록 묶었다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkerCaps {
    pub records_body: bool,
    pub reports_health: bool,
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

impl WorkerCaps {
    /// 지금 버전 부하기: 능력 모두 참.
    pub const CURRENT: WorkerCaps = WorkerCaps {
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
    };
}

/// 풀 할당이 항목에서 읽는 값 — `pool_assign_info`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PoolAssignInfo {
    reports_health: bool,
    counts_connections: bool,
    clock_offset_ms: Option<i64>,
    /// `reports_through` 이고 시계 값을 실었다 — 신호를 `live_edge`에 믿고 넣어도 된다.
    edge_ok: bool,
}

/// The entry is reserved by `run_id` and its sender is the channel that was reserved.
fn reserved_by(e: &PoolEntry, run_id: &str, tx: &WorkerTx) -> bool {
    e.assigned_run.as_deref() == Some(run_id) && e.tx.as_ref().is_some_and(|t| t.same_channel(tx))
}

/// An idle (or assigned) pool worker registered without a run_id. (LAN L1, R5.)
struct PoolEntry {
    /// Consumed by `assign_pool_workers` to push RunAssignment. `None` while the
    /// entry awaits the worker's re-register (no sender to deliver on).
    tx: Option<WorkerTx>,
    /// Registration generation: stamped on every `pool_register_idle`, so a stream
    /// close or reaper snapshot from an older registration never touches a newer one.
    generation: u64,
    /// Worker-declared capacity (VUs). Used by `effective_capacity_vus()`.
    /// L1 stores this but does NOT enforce it (no overload guard in L1 — see
    /// the runbook over-capacity warning). L2+ use it via capacity math.
    capacity_vus: u32,
    /// Worker machine hostname (display-only; "" if unset). LAN L2.
    hostname: String,
    /// Set by `reserve_idle_pool` when the worker is assigned to a run.
    /// `None` = idle; `Some(run_id)` = busy. Reset to `None` on re-register (R13).
    assigned_run: Option<String>,
    /// Last time we heard from this worker (Pong/MetricBatch/RunStatus/re-Register).
    /// Reaper evicts entries older than the stale timeout. (LAN L6, R1.)
    last_seen: tokio::time::Instant,
    /// Operator drain veto: excluded from new assignments + capacity. (spec R1/R3)
    drained: bool,
    /// Operator capacity override; replaces capacity_vus in all pool math. (R1)
    capacity_override: Option<u32>,
    /// Operator memo (display-only). (R1)
    label: Option<String>,
    /// Whether this worker has a stable, operator-assigned id (Register.stable_id).
    /// Only stable workers persist/re-attach control state (LAN ops). false = ephemeral.
    stable: bool,
    /// The worker's stream closed cleanly after it finished its part of `assigned_run`;
    /// the worker reconnects per run, so the entry is kept (operator control survives)
    /// and stays unreservable (`assigned_run` is still `Some`) until it re-registers.
    /// It holds no sender (`tx` is `None`); the reaper does not ping it. It is removed
    /// by the `AWAIT_REREGISTER_GRACE` timer (10 s), by `last_seen` staleness, or by an
    /// operator exclude.
    awaiting_reregister: bool,
    /// The worker reported a terminal phase that means it finished its part of
    /// `assigned_run`: Completed/Failed, or an Aborted that is controller-requested
    /// or arrives after the run already ended (finalization removed the run entry: a
    /// reply to the sibling fan-out, or a run torn down by `cancel_dispatch_failed`).
    /// An Aborted the worker sent on its own while the run was active does not count.
    /// Set by `record_phase`, cleared on re-register and on reservation;
    /// `pool_stream_closed` keeps the entry instead of removing it when this is set.
    finished_part: bool,
    /// `Register.records_body`: the worker measures 「본문 다 받을 때까지」. `false` = an
    /// older worker build; a `Body`-basis run that reserves it fails before load.
    records_body: bool,
    /// `Register.reports_health`: the worker sends per-second health messages. `false` = an
    /// older worker build; its run member row records that no health data will come.
    reports_health: bool,
    /// `Register.applies_clock_offset`: the worker records with the assignment's clock offset.
    /// `false` = an older worker build; its assignment carries no offset. (usage-fixes 2b)
    applies_clock_offset: bool,
    /// `Register.reports_through`: the worker sends 「몇 초까지 보냈음」 signals.
    /// `false` = an older worker build. (usage-fixes 2c)
    reports_through: bool,
    /// `Register.accepts_setup_bundles`: the worker can receive and use setup bundles.
    /// `false` = an older worker build; a run that needs bundles must not reserve it.
    accepts_setup_bundles: bool,
    /// `Register.checks_body`: the worker judges response body check lines. `false` = an
    /// older worker build; a run whose worker-bound steps have body checks must not reserve it.
    checks_body: bool,
    /// `Register.decodes_charset`: the worker applies the response charset choice (A3).
    /// `false` = an older worker build; a run whose worker-bound steps need it must not reserve it.
    decodes_charset: bool,
    /// `Register.collects_failure_fields`: the worker collects the chosen failure-response fields (B1).
    /// `false` = an older worker build; a run whose worker-bound steps choose such fields must not reserve it.
    collects_failure_fields: bool,
    /// `Register.runs_request_mix`: the worker can run a scenario with a `mix` step.
    /// `false` = an older worker build; a run whose scenario has one must not reserve it.
    runs_request_mix: bool,
    /// `Register.applies_connection_mode`: the worker applies `Profile.connection_mode`.
    /// `false` = an older worker build; a run that `needs_capable_worker` must not reserve it.
    applies_connection_mode: bool,
    /// `Register.counts_connections`: the worker sends `ConnectionSeconds`. `false` = an
    /// older worker build; its run member row records that its connections are not counted.
    counts_connections: bool,
    /// Clock samples this registration's stream accepted (last `clock::RING`), for the
    /// assignment to pick the best fresh one. Cleared on every re-register (new generation).
    clock_samples: VecDeque<clock::ClockSample>,
}

/// Everything the pool lock guards: the entries and the 「제외」 tombstones, so an
/// exclusion and a re-register decide against the same state in one lock section.
struct PoolState {
    entries: HashMap<String, PoolEntry>,
    /// Workers excluded while their stream could not carry the `Disconnect`
    /// (awaiting re-register, or sender already closed). The worker's next idle
    /// Register is bounced with that `Disconnect` and the tombstone is consumed.
    tombstones: HashMap<String, Tombstone>,
}

struct Tombstone {
    reason: String,
    created: tokio::time::Instant,
}

/// Outcome of an idle pool Register.
#[derive(Debug, PartialEq, Eq)]
pub enum IdleRegister {
    /// Entered (or refreshed in) the pool under this registration generation.
    Registered { generation: u64 },
    /// The worker was excluded while unreachable: not added; tell it `reason` and close.
    Tombstoned { reason: String },
}

impl PoolEntry {
    fn effective_capacity_vus(&self) -> u32 {
        self.capacity_override.unwrap_or(self.capacity_vus)
    }
}

/// Display snapshot of one pool worker — returned by `pool_snapshot` (LAN L2 R1).
/// `tx` is intentionally absent; callers only see display fields.
#[derive(Debug, Clone)]
pub struct PoolWorkerInfo {
    pub worker_id: String,
    pub hostname: String,
    pub capacity_vus: u32,
    pub assigned_run: Option<String>,
    pub last_seen_secs_ago: u64,
    pub drained: bool,
    pub capacity_override: Option<u32>,
    pub label: Option<String>,
    pub stable: bool,
}

/// One connected worker's slot in a run.
struct WorkerEntry {
    shard_index: u32,
    vu_offset: u32,
    vu_count: u32,
    /// `None` once the worker reported its end phase: the run no longer holds a
    /// sender to it, so its response stream can close without waiting for siblings.
    tx: Option<WorkerTx>,
    phase: pb::run_status::Phase,
    /// This worker reported `Aborted` on its own (R8 — not a controller-requested
    /// stop): it is leaving, so its pool entry is removed when its stream closes.
    self_aborted: bool,
    /// 이 부하기의 첫 상태 메시지를 이미 받았다(호스트 정보는 첫 메시지에서만 적는다).
    health_seen: bool,
    /// 마지막 상태 메시지를 받은 때. 첫 메시지 전에는 `None`(「기다리는 중」과 「값이 오지 않음」을 가른다).
    health_last: Option<tokio::time::Instant>,
    /// 이 부하기의 「몇 초까지 보냈음」 신호와 시계를 믿고 `live_edge`에 넣어도 되는가. `register`가
    /// 거짓으로 만들고, 할당을 보내기 *전에* 적는다. 지표 행 쓰기가 실패하면 다시 거짓이 된다.
    edge_ok: bool,
    /// 이 부하기의 지표 행 쓰기가 한 번이라도 실패했다. 한 번 서면 `set_edge_ok`가 다시
    /// 참으로 만들지 못한다(다시 등록해도 run이 끝날 때까지 늦음 판단이 꺼진 채).
    write_failed: bool,
    /// 지금까지 받은 가장 큰 `ReportedThrough.through_second`(그 초 포함). 신호가 없으면 `None`.
    through: Option<i64>,
    /// 이 부하기의 스트림이 닫혔거나 같은 이름으로 유휴 재등록했다 — 더는 마지막 보고를 기다리지
    /// 않는다(`pending_reports`가 건너뛴다).
    stream_closed: bool,
}

/// run이 메모리 표를 떠난 뒤에도 마지막 보고를 기다리는 부하기(`take_run`이 옮긴다).
/// `since`가 이 시간(60초)을 넘은 줄은 새 줄을 넣을 때 지운다.
struct Draining {
    workers: BTreeSet<String>,
    since: tokio::time::Instant,
}

fn phase_is_end(p: pb::run_status::Phase) -> bool {
    matches!(
        p,
        pb::run_status::Phase::Completed
            | pb::run_status::Phase::Failed
            | pb::run_status::Phase::Aborted
    )
}

/// 옮긴 줄이 메모리에 남는 최대 시간. 새 줄을 넣을 때만 정리한다(타이머 없음).
const DRAINING_KEEP: Duration = Duration::from_secs(60);

/// Per-run coordination state across N workers (replaces single-assignment
/// pending+active maps). (Spec §2.3.)
struct RunWorkers {
    base: PendingAssignment,
    expected: u32,
    total_vus: u32,
    next_shard: u32,
    workers: HashMap<String, WorkerEntry>,
    reg_deadline: CancellationToken,
    /// Per-shard (vu_offset, vu_count) precomputed by the capacity-aware pool
    /// path. `None` → `register` falls back to even `shard_split` (legacy/open/
    /// curve/force, byte-identical L1). (spec R2/R5.)
    precomputed_counts: Option<Vec<(u32, u32)>>,
    /// Cancelled by `ingest_metrics` on this run's FIRST metric batch (progress
    /// signal). The run_watchdog startup phase (A) selects on it.
    first_load: CancellationToken,
    /// Cancelled at every finalize site (Completed/Failed/Aborted/disconnect/
    /// dispatch-fail) → run_watchdog exits immediately on a healthy/terminal run.
    done: CancellationToken,
    /// Set by `abort()` (inside the runs-lock block that copies the worker txs,
    /// before any Abort is sent): the controller asked for this stop. A worker's
    /// `Aborted` then keeps the legacy path; without it, it is a worker self-abort
    /// (R8: fan out to siblings + record a reason).
    abort_requested: bool,
    /// 계단 자동 정지 감시 송신자 — 계단 run이면 항상. 정지 뒤 `None`.
    monitor: Option<MonitorHandle>,
    /// 감시가 갱신하는 실행 중 요약 — 계단 run이면 항상(정지 뒤에도 마지막 값 유지).
    live: Option<watch::Receiver<LiveState>>,
    /// 자동 정지 기록 — `auto_stop()`만 채운다.
    auto_stop: Option<StopInfo>,
    /// 외부 정지(`abort()` — 사용자 중단·데스크톱 종료·모드 전환)가 왔다.
    external_abort: bool,
    /// 감시가 판정 없이 버린(보류한) 초의 누계.
    suspended_seconds: u32,
    /// 요청별 목표 run의 부하 시작 시각(ms). 첫 배정이 정하고 모든 배정이 같은 값을 싣는다 —
    /// 부하기마다 따로 고르면 배정이 초 경계에 걸릴 때 시작이 1초 어긋난다.
    request_mix_start_ms: Option<i64>,
}

/// 배정에서 부하 시작까지 두는 여유.
const START_LEAD_MS: i64 = 500;

/// `now_ms`에서 `START_LEAD_MS` 뒤 이상인 첫 정각 초(ms).
fn request_mix_start_ms(now_ms: i64) -> i64 {
    let at = now_ms.saturating_add(START_LEAD_MS);
    match at.rem_euclid(1_000) {
        0 => at,
        r => at.saturating_add(1_000 - r),
    }
}

/// `runs.started_at`에 적을 시각(ms): 배정에 부하 시작 시각이 실려 있으면 그 시각, 없으면 지금.
fn run_started_at_ms(assignment: &RunAssignment) -> i64 {
    assignment
        .profile
        .as_ref()
        .and_then(|p| p.request_mix.as_ref())
        .and_then(|m| m.start_at_ms)
        .unwrap_or_else(crate::store::now_ms)
}

/// Outcome of `reserve_idle_pool_capacity` (closed-loop capacity path). (spec R2/R3/R6.)
#[derive(Debug)]
pub enum PoolReservation {
    /// Reserved workers (worker_id-sorted) with their per-shard (vu_offset,
    /// vu_count) from `capacity_split`. Empty `workers` = idle 0 → caller falls
    /// through to the existing empty-pool 400 (NOT Insufficient).
    Reserved {
        workers: Vec<(String, WorkerTx)>,
        counts: Vec<(u32, u32)>,
    },
    /// idle > 0 but Σ capacity < total_vus. Reached only via the rare
    /// pre-insert-check → reserve TOCTOU (the precheck normally 409s first);
    /// caller marks the run failed (`mark_failed_if_active`).
    Insufficient { achievable: u32 },
}

/// Outcome of a Register, returned to the stream handler to drive I/O.
#[derive(Debug)]
pub enum RegisterOutcome {
    /// New worker got a shard. `first` = this is the first registrant (set Running).
    Assigned {
        shard_index: u32,
        shard_count: u32,
        vu_offset: u32,
        vu_count: u32,
        first: bool,
    },
    /// Same worker re-registered: resend its existing shard (idempotent).
    Resend {
        shard_index: u32,
        shard_count: u32,
        vu_offset: u32,
        vu_count: u32,
    },
    /// Over-registration: reply AbortRun, give no shard.
    Reject,
    /// No such run (never enqueued / already removed): reply AbortRun, break the stream.
    NoRun,
    /// The run carries `external_abort`: reply AbortRun, give no shard — to a new
    /// worker and to a re-registering member alike.
    Aborted,
}

/// `CoordinatorState::abort`의 결과.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AbortOutcome {
    /// 그런 run이 없다(없었거나 이미 끝나 제거됨).
    NoRun,
    /// 등록한 부하기가 없어 `abort`가 run을 직접 지우고 정리했거나, 아직 준비 중인 run의
    /// 준비를 취소했다.
    NotStarted,
    /// 중단을 표시하고 등록한 부하기에 Abort를 보냈다. 보낼 부하기가 없었을 수도 있다
    /// (등록한 부하기가 모두 이미 끝 단계를 보고한 경우).
    Marked { registered: u32, expected: u32 },
}

/// `assign_pool_workers` 실패(워커 이탈·배정 불가) — 호출부는 `is_err()`만 본다.
/// `Result<(), ()>`는 clippy `result_unit_err`(Rust 1.99+ CI)가 거부해 이름 있는 단위 타입으로.
#[derive(Debug)]
pub struct PoolAssignFailed;

/// Which step of `assign_pool_workers` failed for reservation `i`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AssignStep {
    /// `register` did not return `Assigned` — worker `i` is not a run member.
    NotAssigned,
    /// `assignment_for` returned `None` — worker `i` is a member.
    NoAssignment,
    /// The assignment `send` failed — worker `i` is a member.
    SendFailed,
    /// `register` returned `Resend` — worker `i` already registered for the run (a
    /// run-id Register on another stream), so it is a member.
    AlreadyMember,
}

/// First reservation index to release: `i` itself only when it never became a
/// run member (it will not receive that run's final Abort).
fn release_start(failed_at: AssignStep, i: usize) -> usize {
    match failed_at {
        AssignStep::NotAssigned => i,
        AssignStep::NoAssignment | AssignStep::SendFailed | AssignStep::AlreadyMember => i + 1,
    }
}

/// Pool capacity snapshot for the pre-insert 409 check: `idle` workers in the
/// pool, `counted` = first-N workers the capacity sum covers, `achievable` = that sum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoolCapacity {
    pub idle: usize,
    pub counted: usize,
    pub achievable: u32,
}

/// 준비 중인 run 하나.
struct Preparing {
    cancel: CancellationToken,
    /// 준비 통계를 다 썼고, 부하기는 풀렸거나 부하를 시작했다.
    saved: CancellationToken,
    done: AtomicU32,
    total: u32,
}

/// 준비 중 표: run id → 준비 상태.
type PreparingTable = Arc<std::sync::Mutex<HashMap<String, Arc<Preparing>>>>;

fn preparing_lock(
    table: &PreparingTable,
) -> std::sync::MutexGuard<'_, HashMap<String, Arc<Preparing>>> {
    table.lock().unwrap_or_else(|e| e.into_inner())
}

/// `setup_begin`이 준다. 쥐고 있는 동안 run이 준비 중 표에 있고, 버리면(패닉에도) 표에서
/// 빠지고 `setup_saved`를 기다리던 쪽이 풀린다.
///
/// `enqueue`가 끝난 *뒤에* 버려야 한다 — 먼저 버리면 그 사이의 `abort`가 run을 어느 표에서도
/// 찾지 못한다. `enqueue` 앞에 온 `abort`는 토큰에만 남으므로, `enqueue` 뒤 부하기에 일을 주기
/// 전에 `cancel_token`을 다시 봐야 한다.
#[must_use = "버리면 run이 준비 중 표에서 바로 빠진다"]
pub struct SetupGuard {
    run_id: String,
    entry: Arc<Preparing>,
    table: PreparingTable,
}

impl SetupGuard {
    /// `abort`나 앱 종료가 켜는 토큰.
    pub fn cancel_token(&self) -> CancellationToken {
        self.entry.cancel.clone()
    }

    /// 준비 한 번이 성공했다.
    pub fn one_done(&self) {
        self.entry.done.fetch_add(1, Ordering::Relaxed);
    }

    /// `setup_saved`를 기다리던 쪽을 푼다. 부하를 시작하지 않고 끝나는 길에서 통계를 쓰고
    /// 예약한 부하기를 푼 *뒤에* 부른다. 부하를 시작하는 길은 부르지 않고, 가드를 버릴 때 풀린다.
    pub fn mark_saved(&self) {
        self.entry.saved.cancel();
    }
}

impl Drop for SetupGuard {
    fn drop(&mut self) {
        preparing_lock(&self.table).remove(&self.run_id);
        self.entry.saved.cancel();
    }
}

/// 시험이 준비 작업을 세우거나 패닉시키는 자리.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SetupHookAt {
    /// 준비 실행 계획을 만든 뒤, 준비를 실행하기 바로 앞.
    BeforeSetupRun,
    /// 준비 한 번이 성공한 바로 뒤(동기 자리 — `Panic`만 쓴다).
    SetupRunDone,
    /// 준비 뒤의 확인을 모두 마치고 `begin_load`를 부르기 바로 앞.
    BeforeEnqueue,
    /// `begin_load`가 돌아온 바로 뒤.
    AfterBeginLoad,
}

#[cfg(test)]
#[derive(Clone)]
pub(crate) enum SetupHookAction {
    /// 알림을 받을 때까지 기다린다.
    Wait(Arc<tokio::sync::Notify>),
    Panic,
}

#[cfg(test)]
#[derive(Clone)]
pub(crate) struct SetupTestHook {
    pub at: SetupHookAt,
    pub action: SetupHookAction,
    /// 준비 작업이 그 자리에 닿으면 알린다.
    pub reached: Arc<tokio::sync::Notify>,
}

#[derive(Clone)]
pub struct CoordinatorState {
    pub db: Db,
    runs: Arc<Mutex<HashMap<String, RunWorkers>>>,
    /// 부하 전에 준비를 실행하고 있는 run. 잠금 순서는 `runs` → `preparing` 하나뿐(거꾸로 잡지
    /// 않는다)이고, `.await` 없이 짧게만 쥔다.
    preparing: PreparingTable,
    /// 끝난(중단·실패) run에서 아직 마지막 보고를 안 보낸 부하기. 잠금 순서는 `runs` → `draining`
    /// 하나뿐(거꾸로 잡지 않는다)이고, `.await` 없이 짧게만 쥔다.
    draining: Arc<std::sync::Mutex<HashMap<String, Draining>>>,
    /// Set once at startup (main.rs) so finalize paths can tear down K8s Jobs /
    /// child processes. Unset in unit/e2e tests → cleanup is a no-op. (A3c spec §7,
    /// §8.) Interior mutability so all clones (AppState.coord, CoordinatorService)
    /// share the same handle regardless of construction order.
    dispatcher: Arc<OnceLock<SharedDispatcher>>,
    /// Set once at startup via `--worker-token`. When set, incoming `Register.token`
    /// must match exactly. When unset (None), any token is accepted (no auth). LAN L1.
    worker_token: Arc<OnceLock<String>>,
    /// Persistent pool of workers that registered without a run_id (LAN L1, R5).
    /// Keyed by worker_id. Task 3's `reserve_idle_pool`/`assign_pool_workers` draw
    /// from here; `pool_stream_closed` routes busy-worker disconnects to the existing
    /// fail-fast (R8).
    pool: Arc<Mutex<PoolState>>,
    /// Set once at startup when `--worker-mode pool`. When true, `spawn_run` uses
    /// the pool path (reserve_idle_pool + assign_pool_workers) instead of dispatcher.
    pool_mode: Arc<OnceLock<bool>>,
    /// Source of `PoolEntry.generation` (starts at 1).
    next_generation: Arc<AtomicU64>,
    /// Cancelled by in-process `RunningController::shutdown` so pool (and
    /// not-yet-registered) worker stream handlers end their loop, run their
    /// cleanup and drop their `tx` — the remote worker then sees end-of-stream
    /// and reconnects to whatever controller listens next (desktop US4). tonic's
    /// graceful shutdown only sends GOAWAY to detached connection tasks, so
    /// without this an idle pool worker stays attached to a dead coordinator.
    /// Never cancelled by the CLI binary (byte-identical there). Clones share it.
    streams_shutdown: CancellationToken,
    #[cfg(test)]
    pub(crate) setup_test_hook: Arc<std::sync::Mutex<Option<SetupTestHook>>>,
}

impl RunWorkers {
    /// 아직 마지막 보고를 안 보낸 부하기: 끝 단계가 아니고 스트림이 닫히지 않은 것(worker_id 순).
    /// `take_run`(옮길 때)과 `pending_reports`(표에 있을 때)가 같은 조건을 쓴다.
    fn pending_ids(&self) -> BTreeSet<String> {
        self.workers
            .iter()
            .filter(|(_, e)| !phase_is_end(e.phase) && !e.stream_closed)
            .map(|(id, _)| id.clone())
            .collect()
    }
}

impl CoordinatorState {
    /// Build a coordinator. Worker capacity is no longer the coordinator's
    /// concern — `SettingsState` (AppState) is the single authority and the
    /// run-create path computes N from `shard::worker_count(total_vus, capacity)`.
    pub fn new(db: Db) -> Self {
        Self {
            db,
            runs: Arc::new(Mutex::new(HashMap::new())),
            preparing: PreparingTable::default(),
            draining: Arc::new(std::sync::Mutex::new(HashMap::new())),
            dispatcher: Arc::new(OnceLock::new()),
            worker_token: Arc::new(OnceLock::new()),
            pool: Arc::new(Mutex::new(PoolState {
                entries: HashMap::new(),
                tombstones: HashMap::new(),
            })),
            pool_mode: Arc::new(OnceLock::new()),
            next_generation: Arc::new(AtomicU64::new(1)),
            streams_shutdown: CancellationToken::new(),
            #[cfg(test)]
            setup_test_hook: Arc::default(),
        }
    }

    /// 시험용 문: `at`에 문이 걸려 있으면 도착을 알리고 시킨 일을 한다.
    #[cfg(test)]
    pub(crate) async fn run_setup_test_hook(&self, at: SetupHookAt) {
        let hook = self.setup_test_hook.lock().unwrap().clone();
        let Some(hook) = hook.filter(|h| h.at == at) else {
            return;
        };
        hook.reached.notify_one();
        match hook.action {
            SetupHookAction::Wait(go) => go.notified().await,
            SetupHookAction::Panic => panic!("setup test hook"),
        }
    }

    /// 동기 자리의 시험 갈고리. 기다릴 수 없는 자리라 `Panic`만 받는다.
    #[cfg(test)]
    pub(crate) fn run_setup_test_hook_sync(&self, at: SetupHookAt) {
        let hook = self.setup_test_hook.lock().unwrap().clone();
        let Some(hook) = hook.filter(|h| h.at == at) else {
            return;
        };
        hook.reached.notify_one();
        match hook.action {
            SetupHookAction::Panic => panic!("setup test hook"),
            SetupHookAction::Wait(_) => panic!("동기 시험 자리 {at:?}에는 Wait를 쓸 수 없다"),
        }
    }

    /// End every pool / not-yet-registered worker stream handler (in-process
    /// shutdown). Legacy per-run streams are left alone — their workers end
    /// on the Abort they were already sent. Idempotent.
    pub fn shutdown_worker_streams(&self) {
        self.streams_shutdown.cancel();
    }

    /// run을 준비 중 표에 올린다. `total` = 준비를 실행할 횟수. 돌려준 것을 버리면 표에서 빠진다.
    /// 취소 토큰은 `streams_shutdown`의 자식이라, 앱이 꺼지는 중에 만든 것은 처음부터 켜져 있다.
    pub fn setup_begin(&self, run_id: &str, total: u32) -> SetupGuard {
        let entry = Arc::new(Preparing {
            cancel: self.streams_shutdown.child_token(),
            saved: CancellationToken::new(),
            done: AtomicU32::new(0),
            total,
        });
        preparing_lock(&self.preparing).insert(run_id.to_string(), entry.clone());
        SetupGuard {
            run_id: run_id.to_string(),
            entry,
            table: self.preparing.clone(),
        }
    }

    fn preparing_of(&self, run_id: &str) -> Option<Arc<Preparing>> {
        preparing_lock(&self.preparing).get(run_id).cloned()
    }

    /// 준비 중인 run의 (끝난 수, 전체). 준비 중이 아니면 `None`.
    pub fn setup_progress(&self, run_id: &str) -> Option<(u32, u32)> {
        let p = self.preparing_of(run_id)?;
        Some((p.done.load(Ordering::Relaxed), p.total))
    }

    /// 준비 통계를 다 쓰고 부하기를 풀었거나 부하를 시작했을 때 켜지는 토큰. 준비 중이 아니면 `None`.
    pub fn setup_saved(&self, run_id: &str) -> Option<CancellationToken> {
        Some(self.preparing_of(run_id)?.saved.clone())
    }

    /// Install the dispatcher handle so finalize paths can clean up. Called once
    /// at startup. Idempotent (later sets are ignored).
    pub fn set_dispatcher(&self, dispatcher: SharedDispatcher) {
        let _ = self.dispatcher.set(dispatcher);
    }

    /// Install the required worker token (startup, once). None = no auth.
    /// All clones share the same OnceLock so this is set-once across the process.
    pub fn set_worker_token(&self, token: Option<String>) {
        if let Some(t) = token {
            let _ = self.worker_token.set(t);
        }
    }

    /// True if `presented` matches the configured token (or no token configured).
    /// Plain string compare: the L1 channel is plaintext so timing-safe compare
    /// is not meaningful here (spec R3/§3.6 scope is transport, not HMAC).
    pub fn check_token(&self, presented: &str) -> bool {
        match self.worker_token.get() {
            None => true,
            Some(expected) => expected == presented,
        }
    }

    /// Activate pool dispatch mode (set once at startup via `--worker-mode pool`).
    /// All clones share the same OnceLock so this is set-once across the process.
    pub fn set_pool_mode(&self, on: bool) {
        let _ = self.pool_mode.set(on);
    }

    /// True when running in pool mode (`--worker-mode pool`). spawn_run uses the
    /// pool path (reserve_idle_pool + assign_pool_workers) instead of dispatcher.
    pub fn is_pool_mode(&self) -> bool {
        *self.pool_mode.get().unwrap_or(&false)
    }

    /// Atomically (under the pool lock) reserve up to `cap` idle workers for
    /// `run_id`: mark each `assigned_run = Some(run_id)` (reservation LOCK —
    /// stops a concurrent launch from grabbing the same worker) and return
    /// (worker_id, tx) for each. (R6/R13.)
    pub async fn reserve_idle_pool(&self, run_id: &str, cap: usize) -> Vec<(String, WorkerTx)> {
        let mut g = self.pool.lock().await;
        let ids: Vec<String> = g
            .entries
            .iter()
            .filter(|(_, e)| e.assigned_run.is_none() && !e.drained && e.tx.is_some())
            .map(|(id, _)| id.clone())
            .take(cap)
            .collect();
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(e) = g.entries.get_mut(&id) {
                e.assigned_run = Some(run_id.to_string()); // 예약 락(같은 guard 내 원자적)
                e.finished_part = false;
                if let Some(tx) = &e.tx {
                    out.push((id, tx.clone()));
                }
            }
        }
        out
    }

    /// Push assignments to reserved pool workers, reusing register()/assignment_for()/
    /// stream_dataset(). On a closed tx (worker vanished between reserve and push),
    /// return Err so the caller fails the run fast (R7) — not the 60s watchdog.
    ///
    /// Each assignment carries the worker's best clock sample younger than `clock_max_age_ms`
    /// (only for a worker that `applies_clock_offset`), and the member row records it.
    pub async fn assign_pool_workers(
        &self,
        run_id: &str,
        reserved: Vec<(String, WorkerTx)>,
        clock_max_age_ms: i64,
    ) -> Result<(), PoolAssignFailed> {
        let ids: Vec<String> = reserved.iter().map(|(id, _)| id.clone()).collect();
        for (i, (worker_id, tx)) in reserved.into_iter().enumerate() {
            let outcome = self.register(run_id, &worker_id, tx.clone()).await;
            let mut clock_offset_ms = None;
            if matches!(outcome, RegisterOutcome::Assigned { .. }) {
                let info = self
                    .pool_assign_info(&worker_id, &tx, crate::store::now_ms(), clock_max_age_ms)
                    .await;
                clock_offset_ms = info.clock_offset_ms;
                // `register`가 부하기를 표에 넣은 뒤 DB 쓰기를 기다리는 동안 폴링이 이 부하기를
                // 믿을 수 없는 것으로 보지 않도록 `edge_ok`를 행 쓰기 *앞*에, 할당 송신 전에 적는다.
                self.set_edge_ok(run_id, &worker_id, info.edge_ok).await;
                // 행(값 포함)을 할당 송신 *전에* 만든다 — 상태 메시지가 먼저 와서 행을 만들면
                // INSERT OR IGNORE가 값을 버린다.
                self.note_run_member(
                    run_id,
                    &worker_id,
                    info.reports_health,
                    info.counts_connections,
                    info.clock_offset_ms,
                )
                .await;
            }
            let (shard_index, shard_count, vu_offset, vu_count, set_running) = match outcome {
                RegisterOutcome::Assigned {
                    shard_index,
                    shard_count,
                    vu_offset,
                    vu_count,
                    first,
                } => (shard_index, shard_count, vu_offset, vu_count, first),
                // `Resend` — k가 이미 구성원(다른 스트림의 run-id Register)이라 k는 풀지 않는다.
                RegisterOutcome::Resend { .. } => {
                    self.release_unsent_reservations(
                        run_id,
                        &ids[release_start(AssignStep::AlreadyMember, i)..],
                    )
                    .await;
                    return Err(PoolAssignFailed);
                }
                // `NoRun`·`Reject`·`Aborted` — k는 구성원이 아니다.
                RegisterOutcome::NoRun | RegisterOutcome::Reject | RegisterOutcome::Aborted => {
                    self.release_unsent_reservations(
                        run_id,
                        &ids[release_start(AssignStep::NotAssigned, i)..],
                    )
                    .await;
                    return Err(PoolAssignFailed);
                }
            };
            let Some((assignment, streams, setup)) = self
                .assignment_for(
                    run_id,
                    &worker_id,
                    shard_index,
                    shard_count,
                    vu_offset,
                    vu_count,
                    clock_offset_ms,
                )
                .await
            else {
                self.release_unsent_reservations(
                    run_id,
                    &ids[release_start(AssignStep::NoAssignment, i)..],
                )
                .await;
                return Err(PoolAssignFailed);
            };
            let started_at_ms = run_started_at_ms(&assignment);
            if tx
                .send(Ok(ServerMessage {
                    payload: Some(ServerPayload::Assignment(assignment)),
                }))
                .await
                .is_err()
            {
                // 워커 이탈 → 즉시 fail-fast (R7). 이 부하기는 이미 `register`로 표에 들어갔으니
                // 닫힌 것으로 표시한다 — 안 하면 실패 처리가 「남은 보고」로 옮겨 60초 동안
                // 거짓으로 「받는 중」이 된다.
                self.report_stream_closed(run_id, &worker_id).await;
                self.release_unsent_reservations(
                    run_id,
                    &ids[release_start(AssignStep::SendFailed, i)..],
                )
                .await;
                return Err(PoolAssignFailed);
            }
            if set_running {
                let _ = runs::set_status(
                    &self.db,
                    run_id,
                    RunStatus::Running,
                    Some(started_at_ms),
                    None,
                )
                .await;
            }
            stream_run_data(self, &tx, run_id, &streams, setup.as_ref()).await;
        }
        Ok(())
    }

    /// Register (or refresh, on reconnect) an idle pool worker. Idempotent on
    /// worker_id: replaces tx/capacity/hostname and RESETS assigned_run to None (R13
    /// reuse). Operator control fields (drained/capacity_override/label) are preserved
    /// across reconnects so operator settings survive transient disconnections. (R2)
    /// A 「제외」 tombstone for `worker_id` wins: it is consumed and nothing is inserted.
    /// The worker is treated as a current build (`records_body`, `reports_health` and
    /// `applies_clock_offset` all `true`).
    pub async fn pool_register_idle(
        &self,
        worker_id: &str,
        tx: WorkerTx,
        capacity_vus: u32,
        hostname: String,
        stable: bool,
    ) -> IdleRegister {
        self.pool_register_idle_with(
            worker_id,
            tx,
            capacity_vus,
            hostname,
            stable,
            WorkerCaps::CURRENT,
        )
        .await
    }

    /// `pool_register_idle` with the worker's `Register` capabilities. Every registration
    /// (new generation) starts with an empty clock-sample ring: a reconnected worker id may be
    /// a different PC.
    pub async fn pool_register_idle_with(
        &self,
        worker_id: &str,
        tx: WorkerTx,
        capacity_vus: u32,
        hostname: String,
        stable: bool,
        caps: WorkerCaps,
    ) -> IdleRegister {
        let WorkerCaps {
            records_body,
            reports_health,
            applies_clock_offset,
            reports_through,
            accepts_setup_bundles,
            checks_body,
            decodes_charset,
            collects_failure_fields,
            runs_request_mix,
            applies_connection_mode,
            counts_connections,
        } = caps;
        // Read persisted override BEFORE locking (R14 — no DB .await under the pool lock).
        // Applied only on the INSERT (entry-absent) branch: cold attach after a controller
        // restart, OR reconnect after the L6 reaper evicted a half-open worker. Warm reconnect
        // (UPDATE) preserves in-memory (L7 R2). Read error → fail-soft to defaults.
        // (On a stable warm reconnect this read is discarded — a benign single PK lookup;
        //  we cannot know INSERT vs UPDATE without holding the lock.)
        let restored = if stable {
            match crate::store::pool_overrides::get_pool_override(&self.db, worker_id).await {
                Ok(o) => o,
                Err(e) => {
                    warn!(worker_id, error = %e, "pool override read failed; using defaults");
                    None
                }
            }
        } else {
            None
        };
        let generation = self.next_generation.fetch_add(1, Ordering::Relaxed);
        let mut g = self.pool.lock().await;
        if let Some(t) = g.tombstones.remove(worker_id) {
            return IdleRegister::Tombstoned { reason: t.reason };
        }
        match g.entries.get_mut(worker_id) {
            Some(e) => {
                // reconnect: refresh transport/identity, preserve operator control, reset to idle.
                e.tx = Some(tx);
                e.generation = generation;
                e.capacity_vus = capacity_vus;
                e.hostname = hostname;
                e.assigned_run = None;
                e.awaiting_reregister = false;
                e.finished_part = false;
                e.last_seen = tokio::time::Instant::now();
                e.stable = stable;
                e.records_body = records_body;
                e.reports_health = reports_health;
                e.applies_clock_offset = applies_clock_offset;
                e.reports_through = reports_through;
                e.accepts_setup_bundles = accepts_setup_bundles;
                e.checks_body = checks_body;
                e.decodes_charset = decodes_charset;
                e.collects_failure_fields = collects_failure_fields;
                e.runs_request_mix = runs_request_mix;
                e.applies_connection_mode = applies_connection_mode;
                e.counts_connections = counts_connections;
                e.clock_samples.clear();
                // drained / capacity_override / label preserved in-memory (L7 R2; no DB re-apply).
            }
            None => {
                let (drained, capacity_override, label) = match restored {
                    Some(o) => (o.drained, o.capacity_override, o.label),
                    None => (false, None, None),
                };
                g.entries.insert(
                    worker_id.to_string(),
                    PoolEntry {
                        tx: Some(tx),
                        generation,
                        capacity_vus,
                        hostname,
                        assigned_run: None,
                        last_seen: tokio::time::Instant::now(),
                        drained,
                        capacity_override,
                        label,
                        stable,
                        awaiting_reregister: false,
                        finished_part: false,
                        records_body,
                        reports_health,
                        applies_clock_offset,
                        reports_through,
                        accepts_setup_bundles,
                        checks_body,
                        decodes_charset,
                        collects_failure_fields,
                        runs_request_mix,
                        applies_connection_mode,
                        counts_connections,
                        clock_samples: VecDeque::with_capacity(clock::RING),
                    },
                );
            }
        }
        IdleRegister::Registered { generation }
    }

    /// A clock sample accepted on the pool stream of registration `generation`. Kept in the
    /// entry's ring (last `clock::RING`) only if the entry is still that registration; a sample
    /// from an older stream is dropped. Takes only the `pool` lock, briefly.
    pub(crate) async fn pool_note_clock_sample(
        &self,
        worker_id: &str,
        generation: u64,
        s: clock::ClockSample,
    ) {
        let mut g = self.pool.lock().await;
        if let Some(e) = g
            .entries
            .get_mut(worker_id)
            .filter(|e| e.generation == generation)
        {
            if e.clock_samples.len() == clock::RING {
                e.clock_samples.pop_front();
            }
            e.clock_samples.push_back(s);
        }
    }

    /// What a pool assignment needs from the entry: whether the worker registered with
    /// `reports_health`, and — only if it `applies_clock_offset` — the offset of its best clock
    /// sample (min rtt, ties later) not older than `clock_max_age_ms` at `now_ms` — and only
    /// from the entry whose live stream is `reserved_tx` (the one the assignment is sent on):
    /// a worker that re-registered since the reservation has a new stream whose samples must
    /// not travel on the old one. `edge_ok` = `reports_through` and an offset was found.
    /// All-false/`None` if the worker is not in the pool. Takes only the `pool` lock (no DB).
    async fn pool_assign_info(
        &self,
        worker_id: &str,
        reserved_tx: &WorkerTx,
        now_ms: i64,
        clock_max_age_ms: i64,
    ) -> PoolAssignInfo {
        let g = self.pool.lock().await;
        let Some(e) = g.entries.get(worker_id) else {
            return PoolAssignInfo {
                reports_health: false,
                counts_connections: false,
                clock_offset_ms: None,
                edge_ok: false,
            };
        };
        let same_stream = e.tx.as_ref().is_some_and(|t| t.same_channel(reserved_tx));
        let offset = if e.applies_clock_offset && same_stream {
            clock::best_since(&e.clock_samples, now_ms.saturating_sub(clock_max_age_ms))
                .map(|s| s.offset_ms)
        } else {
            None
        };
        PoolAssignInfo {
            reports_health: e.reports_health,
            counts_connections: e.counts_connections,
            clock_offset_ms: offset,
            edge_ok: e.reports_through && offset.is_some(),
        }
    }

    /// 이 PC의 subprocess 부하기(시계가 같다)인가: 풀 모드가 아니고 dispatcher가 `workers_local`.
    fn workers_local(&self) -> bool {
        !self.is_pool_mode() && self.dispatcher.get().is_some_and(|d| d.workers_local())
    }

    /// `register` 뒤·할당 송신 *전*에 부하기의 `edge_ok`를 적는다. 모르는 run·부하기는 무시.
    pub(crate) async fn set_edge_ok(&self, run_id: &str, worker_id: &str, ok: bool) {
        let mut g = self.runs.lock().await;
        if let Some(e) = g
            .get_mut(run_id)
            .and_then(|rw| rw.workers.get_mut(worker_id))
        {
            e.edge_ok = ok && !e.write_failed;
        }
    }

    /// 지표 행 쓰기가 실패했다: 이 부하기의 신호를 더는 믿지 않는다(다시 등록해도 꺼진 채).
    async fn note_write_failed(&self, run_id: &str, worker_id: &str) {
        let mut g = self.runs.lock().await;
        if let Some(e) = g
            .get_mut(run_id)
            .and_then(|rw| rw.workers.get_mut(worker_id))
        {
            e.write_failed = true;
            e.edge_ok = false;
        }
    }

    /// `ReportedThrough`를 받아 부하기의 `through`를 키운다(커질 때만). 컨트롤러 시계에서 하루
    /// 넘게 벗어난 값은 버린다. 모르는 run·부하기는 무시. 계단 감시가 있으면 넘긴다.
    /// DB·`first_load`에는 닿지 않는다.
    pub(crate) async fn note_reported_through(
        &self,
        run_id: &str,
        worker_id: &str,
        second: i64,
        now_s: i64,
    ) {
        if !plausible_second(second, now_s) {
            warn!(
                run_id,
                worker_id, second, "dropping reported-through far from controller clock"
            );
            return;
        }
        let mut g = self.runs.lock().await;
        let Some(rw) = g.get_mut(run_id) else {
            return;
        };
        let Some(e) = rw.workers.get_mut(worker_id) else {
            return;
        };
        e.through = Some(e.through.map_or(second, |t| t.max(second)));
        if let Some(m) = &rw.monitor {
            m.send(MonitorMsg::ReportedThrough {
                worker_id: worker_id.to_string(),
                second,
            });
        }
    }

    fn draining_lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Draining>> {
        self.draining.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// `draining`에서 (run, 부하기) 짝을 뺀다. 줄이 비면 줄도 지운다. 호출자는 `runs` 잠금을 쥔다.
    fn draining_remove(&self, run_id: &str, worker_id: &str) {
        let mut d = self.draining_lock();
        if let Some(line) = d.get_mut(run_id) {
            line.workers.remove(worker_id);
            if line.workers.is_empty() {
                d.remove(run_id);
            }
        }
    }

    /// run을 메모리 표에서 지우고, 아직 끝 단계가 아니며 스트림이 닫히지 않은 부하기를 `draining`에
    /// 옮긴다. `runs` 잠금을 쥔 채(`g`) 지우는 것과 옮기는 것이 한 번에 끝나야 `pending_reports`가
    /// 사이를 보지 못한다. 옮길 부하기가 없으면 줄을 만들지 않는다. 넣을 때 60초 넘은 줄을 함께 지운다.
    fn take_run(&self, g: &mut HashMap<String, RunWorkers>, run_id: &str) -> Option<RunWorkers> {
        let rw = g.remove(run_id)?;
        let pending = rw.pending_ids();
        if !pending.is_empty() {
            let now = tokio::time::Instant::now();
            let mut d = self.draining_lock();
            d.retain(|_, line| now.duration_since(line.since) <= DRAINING_KEEP);
            d.insert(
                run_id.to_string(),
                Draining {
                    workers: pending,
                    since: now,
                },
            );
        }
        Some(rw)
    }

    /// run에서 아직 마지막 보고를 안 보낸 부하기(worker_id 오름차순). 표에 있으면 끝 단계가
    /// 아니고 스트림이 닫히지 않은 부하기, 없으면 `draining`의 것.
    pub async fn pending_reports(&self, run_id: &str) -> Vec<String> {
        let g = self.runs.lock().await;
        if let Some(rw) = g.get(run_id) {
            return rw.pending_ids().into_iter().collect();
        }
        self.draining_lock()
            .get(run_id)
            .map(|line| line.workers.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// 이 부하기의 스트림이 닫혔다: 표에 있는 run이면 표시, 없으면 `draining`에서 짝을 뺀다.
    async fn report_stream_closed(&self, run_id: &str, worker_id: &str) {
        let mut g = self.runs.lock().await;
        match g.get_mut(run_id) {
            Some(rw) => {
                if let Some(e) = rw.workers.get_mut(worker_id) {
                    e.stream_closed = true;
                }
            }
            None => self.draining_remove(run_id, worker_id),
        }
    }

    /// 이 부하기가 같은 이름으로 유휴 재등록했다: 모든 run에서 같은 일(표의 줄은 표시, `draining`은 뺌).
    async fn worker_reregistered(&self, worker_id: &str) {
        let mut g = self.runs.lock().await;
        for rw in g.values_mut() {
            if let Some(e) = rw.workers.get_mut(worker_id) {
                e.stream_closed = true;
            }
        }
        let mut d = self.draining_lock();
        d.retain(|_, line| {
            line.workers.remove(worker_id);
            !line.workers.is_empty()
        });
    }

    /// 실행 중 run의 오른쪽 끝(`live_edge::live_edge`). 메모리 표에 없는 run은 `None`.
    pub async fn live_edge(&self, run_id: &str, now_s: i64) -> Option<crate::live_edge::Edge> {
        let inputs: Vec<crate::live_edge::EdgeInput> = {
            let g = self.runs.lock().await;
            g.get(run_id)?
                .workers
                .iter()
                .map(|(id, e)| crate::live_edge::EdgeInput {
                    worker_id: id.clone(),
                    edge_ok: e.edge_ok,
                    through: e.through,
                    ended: e.phase != pb::run_status::Phase::Started,
                })
                .collect()
        };
        crate::live_edge::live_edge(&inputs, now_s)
    }

    /// Record that `worker_id` is a member of `run_id` (and whether it reports health and
    /// counts new connections).
    /// Must be awaited with no `runs`/`pool` lock guard alive: it awaits a DB write.
    pub(crate) async fn note_run_member(
        &self,
        run_id: &str,
        worker_id: &str,
        reports_health: bool,
        counts_connections: bool,
        clock_applied_ms: Option<i64>,
    ) {
        if let Err(e) = crate::store::worker_health::insert_run_member(
            &self.db,
            run_id,
            worker_id,
            reports_health,
            counts_connections,
            clock_applied_ms,
        )
        .await
        {
            warn!(run_id, worker_id, error = %e, "run member row write failed");
        }
    }

    /// Of the given pool worker ids, those registered without `records_body`, sorted.
    /// Ids not in the pool are skipped.
    pub async fn pool_workers_without_body(&self, ids: &[String]) -> Vec<String> {
        let g = self.pool.lock().await;
        let mut out: Vec<String> = ids
            .iter()
            .filter(|id| g.entries.get(*id).is_some_and(|e| !e.records_body))
            .cloned()
            .collect();
        drop(g);
        out.sort();
        out
    }

    /// Of the given pool worker ids, those registered without `accepts_setup_bundles`, sorted.
    /// Ids not in the pool are skipped.
    pub async fn pool_workers_without_bundles(&self, ids: &[String]) -> Vec<String> {
        let g = self.pool.lock().await;
        let mut out: Vec<String> = ids
            .iter()
            .filter(|id| g.entries.get(*id).is_some_and(|e| !e.accepts_setup_bundles))
            .cloned()
            .collect();
        drop(g);
        out.sort();
        out
    }

    /// Of the given pool worker ids, those registered without `decodes_charset`, sorted.
    /// Ids not in the pool are skipped.
    pub async fn pool_workers_without_charset(&self, ids: &[String]) -> Vec<String> {
        let g = self.pool.lock().await;
        let mut out: Vec<String> = ids
            .iter()
            .filter(|id| g.entries.get(*id).is_some_and(|e| !e.decodes_charset))
            .cloned()
            .collect();
        drop(g);
        out.sort();
        out
    }

    /// Of the given pool worker ids, those registered without `collects_failure_fields`, sorted.
    /// Ids not in the pool are skipped.
    pub async fn pool_workers_without_failure_fields(&self, ids: &[String]) -> Vec<String> {
        let g = self.pool.lock().await;
        let mut out: Vec<String> = ids
            .iter()
            .filter(|id| {
                g.entries
                    .get(*id)
                    .is_some_and(|e| !e.collects_failure_fields)
            })
            .cloned()
            .collect();
        drop(g);
        out.sort();
        out
    }

    /// Of the given pool worker ids, those registered without `runs_request_mix`, sorted.
    /// Ids not in the pool are skipped.
    pub async fn pool_workers_without_request_mix(&self, ids: &[String]) -> Vec<String> {
        let g = self.pool.lock().await;
        let mut out: Vec<String> = ids
            .iter()
            .filter(|id| g.entries.get(*id).is_some_and(|e| !e.runs_request_mix))
            .cloned()
            .collect();
        drop(g);
        out.sort();
        out
    }

    /// Of the given pool worker ids, those registered without `applies_connection_mode`, sorted.
    /// Ids not in the pool are skipped.
    pub async fn pool_workers_without_connection_mode(&self, ids: &[String]) -> Vec<String> {
        let g = self.pool.lock().await;
        let mut out: Vec<String> = ids
            .iter()
            .filter(|id| {
                g.entries
                    .get(*id)
                    .is_some_and(|e| !e.applies_connection_mode)
            })
            .cloned()
            .collect();
        drop(g);
        out.sort();
        out
    }

    /// Of the given pool worker ids, those registered without `checks_body`, sorted.
    /// Ids not in the pool are skipped.
    pub async fn pool_workers_without_body_checks(&self, ids: &[String]) -> Vec<String> {
        let g = self.pool.lock().await;
        let mut out: Vec<String> = ids
            .iter()
            .filter(|id| g.entries.get(*id).is_some_and(|e| !e.checks_body))
            .cloned()
            .collect();
        drop(g);
        out.sort();
        out
    }

    /// Test/observability helper: count idle (unassigned) pool workers.
    pub async fn pool_idle_count(&self) -> usize {
        self.pool
            .lock()
            .await
            .entries
            .values()
            .filter(|e| e.assigned_run.is_none())
            .count()
    }

    /// Test helper: number of clock samples held for a pool worker (0 when no entry).
    #[doc(hidden)]
    pub async fn pool_clock_sample_count(&self, worker_id: &str) -> usize {
        self.pool
            .lock()
            .await
            .entries
            .get(worker_id)
            .map_or(0, |e| e.clock_samples.len())
    }

    /// Read-only snapshot of all connected pool workers for the dashboard
    /// (LAN L2 R1). Copies display fields under the lock; never exposes `tx`.
    /// `now` is injected for testability with virtual clocks (LAN L6, R8).
    pub async fn pool_snapshot(&self, now: tokio::time::Instant) -> Vec<PoolWorkerInfo> {
        let g = self.pool.lock().await;
        let mut out: Vec<PoolWorkerInfo> = g
            .entries
            .iter()
            .map(|(id, e)| PoolWorkerInfo {
                worker_id: id.clone(),
                hostname: e.hostname.clone(),
                capacity_vus: e.capacity_vus,
                assigned_run: e.assigned_run.clone(),
                last_seen_secs_ago: now.saturating_duration_since(e.last_seen).as_secs(),
                drained: e.drained,
                capacity_override: e.capacity_override,
                label: e.label.clone(),
                stable: e.stable,
            })
            .collect();
        drop(g);
        out.sort_by(|a, b| {
            (a.hostname.as_str(), a.worker_id.as_str())
                .cmp(&(b.hostname.as_str(), b.worker_id.as_str()))
        });
        out
    }

    /// Stamp a pool worker's last_seen on any inbound message (R1). No-op if the
    /// worker_id is not a pool entry (non-pool stream or already-evicted).
    pub async fn pool_touch(&self, worker_id: &str) {
        if let Some(e) = self.pool.lock().await.entries.get_mut(worker_id) {
            e.last_seen = tokio::time::Instant::now();
        }
    }

    /// One heartbeat sweep (R13, injectable for the virtual-clock unit test):
    /// ping every pool worker, evict any whose last_seen is older than `stale`.
    /// Lock discipline (R14): snapshot (id, tx, generation, is_stale, awaiting) UNDER
    /// the lock with no `.await`, drop the lock, then do all `.await` (Ping send /
    /// eviction) outside it. Only entries holding a sender (`Some`) are pinged; a dead
    /// tx (send Err) means the stream is gone → evict (R3). Tombstones older than
    /// `max(stale, TOMBSTONE_MIN_LIFETIME)` are dropped in the same lock section.
    pub async fn pool_heartbeat_tick(&self, now: tokio::time::Instant, stale: std::time::Duration) {
        let snapshot: Vec<(String, Option<WorkerTx>, u64, bool, bool)> = {
            let mut g = self.pool.lock().await;
            let tombstone_lifetime = stale.max(TOMBSTONE_MIN_LIFETIME);
            g.tombstones
                .retain(|_, t| now.saturating_duration_since(t.created) <= tombstone_lifetime);
            g.entries
                .iter()
                .map(|(id, e)| {
                    (
                        id.clone(),
                        e.tx.clone(),
                        e.generation,
                        now.duration_since(e.last_seen) > stale,
                        e.awaiting_reregister,
                    )
                })
                .collect()
        };
        for (wid, tx, generation, is_stale, awaiting) in snapshot {
            if is_stale {
                // idle → silent remove; busy → worker_disconnected fail-fast (R3/R5).
                // Only the registration this snapshot saw (a re-register in between wins).
                self.pool_evict_if_same(&wid, generation).await;
                continue;
            }
            if awaiting {
                // Its stream is gone by design; wait for the re-register (or staleness).
                continue;
            }
            let Some(tx) = tx else {
                continue;
            };
            let ping = ServerMessage {
                payload: Some(ServerPayload::Ping(pb::Ping {
                    nonce: 0,
                    sent_ms: crate::store::now_ms(),
                })),
            };
            match tx.try_send(Ok(ping)) {
                Ok(()) => {}
                // Closed = stream gone → evict (현 dead-tx 의미 유지).
                Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) => {
                    self.pool_evict_if_same(&wid, generation).await;
                }
                // Full = 일시적 backpressure(워커가 안 읽음). evict 안 함 — last_seen 미갱신이라
                // 다음 sweep stale 체크 + h2 keepalive가 죽은 연결을 자가치유(R8).
                Err(tokio::sync::mpsc::error::TrySendError::Full(_)) => {}
            }
        }
    }

    /// Remove the entry (failing its run if mid-run), but only if it is still the
    /// registration of `generation`. A worker that already re-registered under the same id
    /// has a newer generation; an old stream (or a stale reaper snapshot) must not remove it.
    async fn pool_evict_if_same(&self, worker_id: &str, generation: u64) {
        let assigned = {
            let mut g = self.pool.lock().await;
            match g.entries.get(worker_id) {
                Some(e) if e.generation == generation => {
                    g.entries.remove(worker_id).and_then(|e| e.assigned_run)
                }
                _ => return,
            }
        };
        if let Some(run_id) = assigned {
            self.worker_disconnected(&run_id, worker_id).await;
        }
    }

    /// The pool stream of registration `generation` closed. If the worker finished
    /// its part of its assigned run (`finished_part`: Completed/Failed, or an Aborted
    /// that is controller-requested or arrives after the run ended and its entry was
    /// removed — not one it sent on its own mid-run), it is reconnecting for the
    /// next run: keep the entry —
    /// operator control (drained/capacity_override/label) must survive — and mark it
    /// `awaiting_reregister` (still unreservable). Otherwise (idle close, mid-run
    /// close, self-abort = leaving) remove it as before. Never touches a newer
    /// registration of the same id.
    pub async fn pool_stream_closed(&self, worker_id: &str, generation: u64) {
        {
            let mut g = self.pool.lock().await;
            match g.entries.get_mut(worker_id) {
                Some(e) if e.generation == generation => {
                    if e.assigned_run.is_some() && e.finished_part {
                        e.awaiting_reregister = true;
                        e.tx = None;
                        // Deadline fixed before the spawn: a task's own `sleep` would start
                        // counting only when first polled.
                        let deadline = tokio::time::Instant::now() + AWAIT_REREGISTER_GRACE;
                        let this = self.clone();
                        let wid = worker_id.to_string();
                        tokio::spawn(async move {
                            tokio::select! {
                                _ = tokio::time::sleep_until(deadline) => {
                                    this.pool_expire_awaiting(&wid, generation).await;
                                }
                                _ = this.streams_shutdown.cancelled() => {}
                            }
                        });
                        return;
                    }
                }
                _ => return,
            }
        }
        self.pool_evict_if_same(worker_id, generation).await;
    }

    /// Remove an entry still awaiting re-register under `generation` (no run handling: its
    /// part is already finished). A newer registration of the same id is left alone.
    async fn pool_expire_awaiting(&self, worker_id: &str, generation: u64) {
        let mut g = self.pool.lock().await;
        if g.entries
            .get(worker_id)
            .is_some_and(|e| e.awaiting_reregister && e.generation == generation)
        {
            g.entries.remove(worker_id);
        }
    }

    /// Record that `worker_id` finished its part of `run_id`. Only when the entry is
    /// still assigned to that run: a late report for an older run must not mark the
    /// worker's current assignment.
    async fn pool_mark_finished(&self, run_id: &str, worker_id: &str) {
        let mut g = self.pool.lock().await;
        if let Some(e) = g.entries.get_mut(worker_id) {
            if e.assigned_run.as_deref() == Some(run_id) {
                e.finished_part = true;
            }
        }
    }

    /// Apply operator control to a pool worker. Each Some(...) is applied; None
    /// leaves that field unchanged; Some(None) clears an Option field. Returns
    /// Ok(true) = applied+persisted, Ok(false) = not in pool (404),
    /// Err = applied in-memory but persistence failed (500). (spec R8)
    pub async fn pool_set_control(
        &self,
        worker_id: &str,
        drained: Option<bool>,
        capacity_override: Option<Option<u32>>,
        label: Option<Option<String>>,
    ) -> anyhow::Result<bool> {
        let snapshot = {
            let mut g = self.pool.lock().await;
            let Some(e) = g.entries.get_mut(worker_id) else {
                return Ok(false);
            };
            if let Some(d) = drained {
                e.drained = d;
            }
            if let Some(c) = capacity_override {
                e.capacity_override = c;
            }
            if let Some(l) = label {
                e.label = l;
            }
            // capture under lock (e.stable gates persistence); .await happens after drop.
            (e.stable, e.drained, e.capacity_override, e.label.clone())
        };
        let (stable, drained, cap, label) = snapshot;
        if stable {
            if !drained && cap.is_none() && label.is_none() {
                crate::store::pool_overrides::delete_pool_override(&self.db, worker_id).await?;
            } else {
                crate::store::pool_overrides::upsert_pool_override(
                    &self.db,
                    worker_id,
                    drained,
                    cap,
                    label.as_deref(),
                )
                .await?;
            }
        }
        Ok(true)
    }

    /// Hard-remove a pool worker and ask it to exit. Busy → existing fail-fast
    /// (run failed and removed); the worker's later Aborted/drop finds no run and is
    /// a no-op. Push Disconnect via try_send (non-blocking; R14). When the entry has
    /// no live sender (awaiting re-register, or closed), a tombstone is left instead so
    /// the worker's next idle Register gets the Disconnect. Returns false if not in pool.
    pub async fn pool_exclude(&self, worker_id: &str, reason: &str) -> bool {
        let captured = {
            let mut g = self.pool.lock().await;
            let removed = g.entries.remove(worker_id);
            if let Some(e) = &removed {
                if e.tx.as_ref().is_none_or(|t| t.is_closed()) {
                    g.tombstones.insert(
                        worker_id.to_string(),
                        Tombstone {
                            reason: reason.to_string(),
                            created: tokio::time::Instant::now(),
                        },
                    );
                }
            }
            removed.map(|e| (e.tx, e.assigned_run))
        };
        let Some((tx, assigned)) = captured else {
            return false;
        };
        if let Some(run_id) = assigned {
            self.worker_disconnected(&run_id, worker_id).await;
        }
        if let Some(tx) = tx {
            let _ = tx.try_send(Ok(ServerMessage {
                payload: Some(ServerPayload::Disconnect(pb::Disconnect {
                    reason: reason.to_string(),
                })),
            }));
        }
        true
    }

    /// Read-only: idle count, counted workers (first-N) and Σ achievable capacity
    /// for the pre-insert 409 check.
    /// `worker_cap` limits how many idle workers are considered (same subset as
    /// `reserve_idle_pool_capacity`). Same floor/sum as the reserve path
    /// (shard::achievable_capacity). (spec R6, L4.)
    pub async fn pool_achievable_capacity(&self, worker_cap: u32) -> PoolCapacity {
        let g = self.pool.lock().await;
        // Sort by worker_id for deterministic subset selection — same order as
        // reserve_idle_pool_capacity so both functions consider the same N workers.
        let mut idle: Vec<(String, u32)> = g
            .entries
            .iter()
            .filter(|(_, e)| e.assigned_run.is_none() && !e.drained && e.tx.is_some())
            .map(|(id, e)| (id.clone(), e.effective_capacity_vus()))
            .collect();
        idle.sort_by(|a, b| a.0.cmp(&b.0));
        let n = idle.len().min(worker_cap as usize);
        let caps: Vec<u32> = idle.iter().map(|(_, c)| *c).collect();
        PoolCapacity {
            idle: idle.len(),
            counted: n,
            achievable: shard::achievable_capacity(&caps[..n]),
        }
    }

    /// Atomically (under the pool lock) reserve idle workers for a run,
    /// capacity-aware. `worker_cap` caps how many workers to use (open-loop:
    /// `pool_worker_cap`; closed: vus). `slot_total` is the concurrency demand
    /// (closed: vus; open: max_in_flight). Branch order is load-bearing: empty
    /// FIRST (idle 0 → existing 400), THEN capacity comparison (closed-loop
    /// vus>=1 so an empty pool's achievable 0 < vus would otherwise mis-route
    /// to Insufficient/500). (spec R2/R3/R6/R7; §4.2; L4.)
    pub async fn reserve_idle_pool_capacity(
        &self,
        run_id: &str,
        worker_cap: u32,
        slot_total: u32,
    ) -> PoolReservation {
        let mut g = self.pool.lock().await;
        let mut idle: Vec<(String, u32)> = g
            .entries
            .iter()
            .filter(|(_, e)| e.assigned_run.is_none() && !e.drained && e.tx.is_some())
            .map(|(id, e)| (id.clone(), e.effective_capacity_vus()))
            .collect();
        idle.sort_by(|a, b| a.0.cmp(&b.0)); // deterministic selection order
        // 2. Empty FIRST → existing empty-pool 400.
        if idle.is_empty() {
            return PoolReservation::Reserved {
                workers: vec![],
                counts: vec![],
            };
        }
        let caps: Vec<u32> = idle.iter().map(|(_, c)| *c).collect();
        // N = min(idle, worker_cap) — consider only as many workers as the load needs.
        let n = idle.len().min(worker_cap as usize);
        let achievable = shard::achievable_capacity(&caps[..n]);
        // 3. Insufficient (rare post-precheck TOCTOU).
        if achievable < slot_total {
            return PoolReservation::Insufficient { achievable };
        }
        // 4. capacity_split over the n-worker subset; reserve.
        let split = shard::capacity_split(slot_total, &caps[..n]);
        let mut counts = Vec::with_capacity(n);
        let mut off = 0u32;
        for &c in &split {
            counts.push((off, c));
            off += c;
        }
        let mut workers = Vec::with_capacity(n);
        for (id, _) in idle.into_iter().take(n) {
            if let Some(e) = g.entries.get_mut(&id) {
                e.assigned_run = Some(run_id.to_string());
                e.finished_part = false;
                if let Some(tx) = &e.tx {
                    workers.push((id, tx.clone()));
                }
            }
        }
        PoolReservation::Reserved { workers, counts }
    }

    /// Release a capacity reservation that was made by `reserve_idle_pool_capacity`
    /// but never promoted to `enqueue` (e.g. unique-floor rejection after reserve).
    /// Resets `assigned_run` to `None` only for entries still reserved by `run_id` on the
    /// very channel that was reserved, so a re-registered worker that another run has
    /// since reserved is left alone. (R14.)
    pub async fn release_pool_reservation(&self, run_id: &str, workers: &[(String, WorkerTx)]) {
        let mut g = self.pool.lock().await;
        for (id, tx) in workers {
            if let Some(e) = g.entries.get_mut(id) {
                if reserved_by(e, run_id, tx) {
                    e.assigned_run = None;
                }
            }
        }
    }

    /// The first reserved worker (reservation order) that `run_id` no longer holds on the
    /// reserved channel, or `None` when every reservation is intact.
    pub async fn lost_reservation(
        &self,
        run_id: &str,
        workers: &[(String, WorkerTx)],
    ) -> Option<String> {
        let g = self.pool.lock().await;
        workers
            .iter()
            .find(|(id, tx)| {
                !g.entries
                    .get(id)
                    .is_some_and(|e| reserved_by(e, run_id, tx))
            })
            .map(|(id, _)| id.clone())
    }

    /// After a partial `assign_pool_workers` failure, free the reserved workers that
    /// never received this run's assignment.
    async fn release_unsent_reservations(&self, run_id: &str, worker_ids: &[String]) {
        self.release_reservations_where(run_id, worker_ids, |_| true)
            .await;
    }

    /// Free the listed workers for which `free` holds: only entries still reserved for
    /// `run_id` whose own sender is alive (a closed sender is a vanished worker —
    /// the heartbeat removes it).
    async fn release_reservations_where(
        &self,
        run_id: &str,
        worker_ids: &[String],
        free: impl Fn(&PoolEntry) -> bool,
    ) {
        let mut g = self.pool.lock().await;
        for id in worker_ids {
            if let Some(e) = g.entries.get_mut(id) {
                if e.assigned_run.as_deref() == Some(run_id)
                    && e.tx.as_ref().is_some_and(|t| !t.is_closed())
                    && free(e)
                {
                    e.assigned_run = None;
                }
            }
        }
    }

    /// Best-effort, idempotent teardown of a run's external workers. No-op if no
    /// dispatcher was installed (tests). Errors are logged, never propagated —
    /// the run is already finalized in the DB.
    async fn cleanup_dispatcher(&self, run_id: &str) {
        if let Some(d) = self.dispatcher.get() {
            if let Err(e) = d.cleanup(run_id).await {
                warn!(%run_id, error = %e, "dispatcher cleanup failed");
            }
        }
    }

    /// Register a run for `expected` workers and spawn the registration
    /// watchdog. Returns the watchdog's cancellation token (cancelled when all
    /// workers register). (Spec §2.3 enqueue, §8.3.)
    // 8 args (self + 7): run identity, fan-out shape, and the two liveness graces
    // are all per-run inputs the watchdog needs — a params struct would just
    // shuffle the same fields. (G1a, mirrors the existing pool-path arity.)
    #[allow(clippy::too_many_arguments)]
    pub async fn enqueue(
        &self,
        run_id: String,
        base: PendingAssignment,
        expected: u32,
        total_vus: u32,
        precomputed: Option<Vec<(u32, u32)>>, // capacity-aware pool counts (L3)
        startup_grace: std::time::Duration,   // startup-A liveness budget (G1a)
        backstop_total: std::time::Duration,  // backstop-B liveness budget (G1a)
    ) -> CancellationToken {
        let token = CancellationToken::new();
        let first_load = CancellationToken::new();
        let done = CancellationToken::new();
        let monitor = base.stair.as_ref().map(|c| {
            let (handle, rx) = MonitorHandle::new();
            let mon = StairMonitor::new(c, expected)
                .with_basis(LatencyBasis::from_wire(base.profile.latency_basis));
            let (live_tx, live_rx) = watch::channel(mon.live());
            (handle, rx, mon, live_tx, live_rx)
        });
        let monitor_handle = monitor.as_ref().map(|(h, ..)| h.clone());
        let live = monitor.as_ref().map(|(.., l)| l.clone());
        {
            let mut g = self.runs.lock().await;
            g.insert(
                run_id.clone(),
                RunWorkers {
                    base,
                    expected,
                    total_vus,
                    next_shard: 0,
                    workers: HashMap::new(),
                    reg_deadline: token.clone(),
                    precomputed_counts: precomputed,
                    first_load: first_load.clone(),
                    done: done.clone(),
                    abort_requested: false,
                    monitor: monitor_handle,
                    live,
                    auto_stop: None,
                    external_abort: false,
                    suspended_seconds: 0,
                    request_mix_start_ms: None,
                },
            );
        }
        if let Some((handle, rx, mon, live_tx, _)) = monitor {
            tokio::spawn(run_monitor(
                self.clone(),
                run_id.clone(),
                mon,
                rx,
                done.clone(),
                handle,
                live_tx,
            ));
        }
        let coord = self.clone();
        let reg_token = token.clone(); // clone for the watchdog; `token` is returned below
        tokio::spawn(async move {
            run_watchdog(
                coord,
                run_id,
                reg_token,
                first_load,
                done,
                startup_grace,
                backstop_total,
            )
            .await;
        });
        token
    }

    /// Assign a shard to a registering worker. Pure state mutation; the caller
    /// performs the actual send/stream/DB-Running based on the outcome.
    pub async fn register(&self, run_id: &str, worker_id: &str, tx: WorkerTx) -> RegisterOutcome {
        let mut g = self.runs.lock().await;
        let Some(rw) = g.get_mut(run_id) else {
            return RegisterOutcome::NoRun;
        };
        if rw.external_abort {
            return RegisterOutcome::Aborted;
        }
        if let Some(e) = rw.workers.get(worker_id) {
            return RegisterOutcome::Resend {
                shard_index: e.shard_index,
                shard_count: rw.expected,
                vu_offset: e.vu_offset,
                vu_count: e.vu_count,
            };
        }
        if rw.next_shard >= rw.expected {
            return RegisterOutcome::Reject;
        }
        let shard_index = rw.next_shard;
        let (vu_offset, vu_count) = match &rw.precomputed_counts {
            Some(counts) => counts[shard_index as usize],
            None => shard_split(rw.total_vus, rw.expected, shard_index),
        };
        rw.next_shard += 1;
        let first = rw.workers.is_empty();
        rw.workers.insert(
            worker_id.to_string(),
            WorkerEntry {
                shard_index,
                vu_offset,
                vu_count,
                tx: Some(tx),
                phase: pb::run_status::Phase::Started,
                self_aborted: false,
                health_seen: false,
                health_last: None,
                edge_ok: false,
                write_failed: false,
                through: None,
                stream_closed: false,
            },
        );
        if rw.workers.len() as u32 == rw.expected {
            rw.reg_deadline.cancel();
        }
        RegisterOutcome::Assigned {
            shard_index,
            shard_count: rw.expected,
            vu_offset,
            vu_count,
            first,
        }
    }

    /// Read the run's base + a worker's shard so the handler can build the
    /// RunAssignment + stream the dataset after `register`. Returns None if the
    /// run/worker vanished. `clock_offset_ms` goes into the assignment as is (pool only).
    /// The third value is this worker's share of the setup bundles (`None` = the run has none);
    /// only the `Arc` is cloned under the runs lock.
    #[allow(clippy::too_many_arguments)]
    async fn assignment_for(
        &self,
        run_id: &str,
        worker_id: &str,
        shard_index: u32,
        shard_count: u32,
        vu_offset: u32,
        vu_count: u32,
        clock_offset_ms: Option<i64>,
    ) -> Option<(RunAssignment, Vec<WorkerStream>, Option<SetupSend>)> {
        let mut g = self.runs.lock().await;
        let rw = g.get_mut(run_id)?;
        let start_at_ms = rw.base.profile.request_mix.is_some().then(|| {
            *rw.request_mix_start_ms
                .get_or_insert_with(|| request_mix_start_ms(crate::store::now_ms()))
        });
        let a = &rw.base;
        // Resolve this worker's slice for EACH binding (in order): unique
        // partitions disjointly (its own row_count → its own disjoint slice per
        // worker); replicated policies (per_vu/iter_*) give the whole dataset.
        // The proto DataBinding row_count is the PER-WORKER count (count_i).
        let mut proto_bindings = Vec::with_capacity(a.data_bindings.len());
        let mut streams = Vec::with_capacity(a.data_bindings.len());
        for (i, b) in a.data_bindings.iter().enumerate() {
            let is_unique = b.policy == pb::data_binding::Policy::Unique;
            let (offset, count) =
                crate::grpc::shard::dataset_slice(is_unique, b.row_count, shard_count, shard_index);
            proto_bindings.push(pb::DataBinding {
                policy: b.policy as i32,
                seed: b.seed,
                row_count: count,
            });
            streams.push(WorkerStream {
                dataset_id: b.dataset_id.clone(),
                mappings: b.mappings.clone(),
                offset,
                count,
                binding_index: i as u32,
            });
        }
        let setup = a.setup_bundles.as_ref().map(|bundles| {
            let (first, count) = bundle_share(bundles.len() as u32, vu_offset, vu_count);
            SetupSend {
                bundles: bundles.clone(),
                first,
                count,
                done: rw.done.clone(),
            }
        });
        let assignment = RunAssignment {
            clock_offset_ms,
            run_id: run_id.to_string(),
            scenario_yaml: a.scenario_yaml.clone(),
            profile: Some({
                let mut p = a.profile.clone();
                let slot_weights: Option<Vec<u32>> = rw
                    .precomputed_counts
                    .as_ref()
                    .map(|c| c.iter().map(|(_, cnt)| *cnt).collect());
                // 한 대뿐인 run도 자기 자리를 알아야 하므로, 한 대면 바로 돌아오는
                // `reduce_pool_profile` 안이 아니라 여기서 채운다.
                if let Some(mix) = &mut p.request_mix {
                    mix.owner_weights = slot_weights.clone().unwrap_or_else(|| {
                        (0..shard_count)
                            .map(|i| shard_split(rw.total_vus, shard_count, i).1)
                            .collect()
                    });
                    mix.owner_index = shard_index;
                    mix.start_at_ms = start_at_ms;
                }
                reduce_pool_profile(
                    &mut p,
                    shard_index,
                    shard_count,
                    vu_count,
                    slot_weights.as_deref(),
                );
                if let Some(m) = &rw.monitor {
                    // 계단마다 [상승, 유지] stage — 유지 stage target이 이 워커의 계단 몫.
                    // 무제한 채널이라 잠금 안 송신도 기다리지 않는다.
                    m.send(MonitorMsg::Worker {
                        worker_id: worker_id.to_string(),
                        step_targets: p
                            .stages
                            .iter()
                            .skip(1)
                            .step_by(2)
                            .map(|s| s.target)
                            .collect(),
                    });
                }
                p
            }),
            env: a.env.clone(),
            // Controller writes field 10 (`data_bindings`) only; field 5 stays
            // None. The worker reads field 10 first (Task 4), so a single-binding
            // run travels as `data_bindings=[one]` end-to-end, behaving identically.
            data_binding: None,
            shard_index,
            shard_count,
            vu_offset,
            vu_count,
            data_bindings: proto_bindings,
            wants_health: true,
            wants_reported_through: true,
            wants_connection_seconds: true,
            // 0이면 부하기는 벌을 기다리지 않는다.
            setup_bundle_count: setup.as_ref().map_or(0, |s| s.count),
            failure_field_limits: a.failure_fields.as_ref().map(|s| pb::FailureFieldLimits {
                max_values: s.max_values,
                max_chars: s.max_chars,
            }),
        };
        Some((assignment, streams, setup))
    }

    /// Record a worker's terminal phase and finalize the run when all workers
    /// agree / any fails. Performs DB writes + sibling AbortRun fan-out
    /// internally. (Spec §8.1, §8.2, §8.5 partial.)
    pub async fn record_phase(&self, run_id: &str, worker_id: &str, phase: i32, message: &str) {
        use pb::run_status::Phase;
        let completed = Phase::Completed as i32;
        let failed = Phase::Failed as i32;
        let aborted = Phase::Aborted as i32;

        enum Finalize {
            None,
            /// `record`: `Some` = status와 한 UPDATE로 남길 자동 정지 기록(spec §4.6).
            Completed {
                record: Option<AutoStopRecord>,
            },
            Failed(Vec<WorkerTx>),
            /// `self_abort`: `Some(non-terminal siblings)` = the worker stopped on its
            /// own (R8); `None` = the controller requested it (`abort()` already
            /// fanned out to everyone).
            Aborted {
                self_abort: Option<Vec<WorkerTx>>,
            },
        }

        let is_end_phase = phase == completed || phase == failed || phase == aborted;
        // Whether this report means the worker finished its part (spec R3 table, first
        // matching row wins). Decided under the runs lock, applied to the pool entry
        // right after releasing it and before the finalization's `.await`s.
        let (decision, pool_mark) = 'classify: {
            let mut g = self.runs.lock().await;
            let Some(rw) = g.get_mut(run_id) else {
                // Run already finalized and removed: a late end-phase report still counts.
                if is_end_phase {
                    self.draining_remove(run_id, worker_id);
                }
                break 'classify (Finalize::None, is_end_phase);
            };
            let Some(e) = rw.workers.get_mut(worker_id) else {
                warn!(
                    ?worker_id,
                    ?run_id,
                    "run status from a worker not in this run: ignored"
                );
                break 'classify (Finalize::None, false);
            };
            e.phase = if phase == completed {
                Phase::Completed
            } else if phase == failed {
                Phase::Failed
            } else if phase == aborted {
                Phase::Aborted
            } else {
                Phase::Started
            };
            if is_end_phase {
                // The worker is done with this run: release the run's sender clone so
                // its response stream closes without waiting for siblings (spec R2).
                e.tx.take();
                // 같은 채널이라 그 워커의 마지막 배치(같은 스트림에서 먼저 처리) 뒤에 도착한다.
                if let Some(m) = &rw.monitor {
                    m.send(MonitorMsg::WorkerEnded {
                        worker_id: worker_id.to_string(),
                    });
                }
            }
            let decision = if phase == failed {
                rw.done.cancel(); // finalize → stop run_watchdog (G1a)
                let siblings: Vec<WorkerTx> = rw
                    .workers
                    .iter()
                    .filter(|(wid, _)| wid.as_str() != worker_id)
                    .filter_map(|(_, e)| e.tx.clone())
                    .collect();
                Finalize::Failed(siblings)
            } else if rw.auto_stop.is_some() && (phase == completed || phase == aborted) {
                // 자동 정지 run: 형제 워커의 마지막 flush가 리포트·verdict에 다 들어가도록 전원
                // end-phase까지 미룬다. 외부 중단 여부는 결과만 정한다(R1 — 트리거는 그대로).
                let all_ended = rw.workers.len() as u32 == rw.expected
                    && rw.workers.values().all(|e| phase_is_end(e.phase));
                if !all_ended {
                    Finalize::None
                } else {
                    rw.done.cancel(); // finalize → stop run_watchdog (G1a)
                    if rw.external_abort {
                        Finalize::Aborted { self_abort: None }
                    } else if rw.workers.values().all(|e| e.phase == Phase::Completed) {
                        Finalize::Completed {
                            record: suspended_record(rw.suspended_seconds),
                        }
                    } else {
                        Finalize::Completed {
                            record: Some(AutoStopRecord {
                                stop: rw.auto_stop.clone(),
                                suspended_seconds: rw.suspended_seconds,
                            }),
                        }
                    }
                }
            } else if phase == aborted {
                rw.done.cancel(); // finalize → stop run_watchdog (G1a)
                let self_abort = if rw.abort_requested {
                    None
                } else {
                    if let Some(e) = rw.workers.get_mut(worker_id) {
                        e.self_aborted = true;
                    }
                    Some(
                        rw.workers
                            .values()
                            .filter(|e| !phase_is_end(e.phase))
                            .filter_map(|e| e.tx.clone())
                            .collect(),
                    )
                };
                Finalize::Aborted { self_abort }
            } else if phase == completed
                && rw.workers.values().all(|e| e.phase == Phase::Completed)
                && rw.workers.len() as u32 == rw.expected
            {
                rw.done.cancel(); // finalize → stop run_watchdog (G1a)
                Finalize::Completed {
                    record: suspended_record(rw.suspended_seconds),
                }
            } else {
                Finalize::None
            };
            // Read after the Aborted branch above, which sets `self_aborted`, and
            // before the run entry is removed below.
            let pool_mark = if phase == completed || phase == failed {
                true
            } else if phase == aborted {
                rw.workers.get(worker_id).is_some_and(|e| !e.self_aborted)
            } else {
                false
            };
            if !matches!(decision, Finalize::None) {
                // Finalized: later messages for this run take the run-absent paths.
                self.take_run(&mut g, run_id);
            }
            (decision, pool_mark)
        };
        if pool_mark {
            self.pool_mark_finished(run_id, worker_id).await;
        }

        match decision {
            Finalize::None => {}
            Finalize::Completed { record: None } => {
                let _ = runs::set_status(
                    &self.db,
                    run_id,
                    RunStatus::Completed,
                    None,
                    Some(crate::store::now_ms()),
                )
                .await;
                self.persist_verdict(run_id).await;
                self.cleanup_dispatcher(run_id).await;
            }
            Finalize::Completed {
                record: Some(record),
            } => {
                // status·기록을 가드 단일 UPDATE로 — 경합한 중단 뒤엔 행이 안 바뀌고,
                // 그 aborted run에 verdict 배지를 붙이지 않는다.
                match runs::complete_with_auto_stop(
                    &self.db,
                    run_id,
                    crate::store::now_ms(),
                    &record,
                )
                .await
                {
                    Ok(true) => self.persist_verdict(run_id).await,
                    Ok(false) => warn!(
                        %run_id,
                        "run completion lost the race (status no longer pending/running); verdict skipped"
                    ),
                    Err(e) => warn!(%run_id, error = %e, "failed to persist auto-stop completion"),
                }
                self.cleanup_dispatcher(run_id).await;
            }
            Finalize::Aborted { self_abort: None } => {
                let _ = runs::set_status(
                    &self.db,
                    run_id,
                    RunStatus::Aborted,
                    None,
                    Some(crate::store::now_ms()),
                )
                .await;
                self.cleanup_dispatcher(run_id).await;
            }
            Finalize::Aborted {
                self_abort: Some(siblings),
            } => {
                let suffix = if siblings.is_empty() {
                    ""
                } else {
                    " (other workers stopped)"
                };
                let reason = truncate_message(&format!(
                    "worker {worker_id} stopped mid-run — run aborted{suffix}"
                ));
                if let Err(e) = runs::mark_aborted_if_active(&self.db, run_id, &reason).await {
                    warn!(%run_id, error = %e, "failed to persist worker self-abort reason");
                }
                fan_out_abort(run_id, &siblings, "sibling worker aborted — run stopped").await;
                self.cleanup_dispatcher(run_id).await;
            }
            Finalize::Failed(siblings) => {
                let reason = failure_message(worker_id, message);
                let _ = runs::mark_failed_if_active(&self.db, run_id, &reason).await;
                fan_out_abort(run_id, &siblings, "sibling worker failed — fail-fast").await;
                self.cleanup_dispatcher(run_id).await;
            }
        }
    }

    /// 목록/타임라인 배지용 verdict 영속(forward-only 캐시). on-demand /report verdict와
    /// 동일 — 같은 evaluate_criteria를 동일한 완료-후 불변 메트릭에 적용. fail-soft: 리포트
    /// 빌드 실패는 finalize를 막지 않는다(run은 이미 Completed) — warn! + skip(배지가 NULL로
    /// 남을 뿐, run은 Completed).
    async fn persist_verdict(&self, run_id: &str) {
        match crate::api::runs::build_report_for_run_with(
            &self.db,
            run_id,
            None,
            None,
            crate::api::runs::BasisBlock::Skip,
        )
        .await
        {
            Ok(report) => {
                if let Some(verdict) = &report.verdict {
                    if let Err(e) = runs::set_verdict(&self.db, run_id, verdict).await {
                        warn!(%run_id, error = %e, "failed to persist verdict badge");
                    }
                }
            }
            Err(e) => {
                warn!(%run_id, error = %e, "verdict badge skipped: report build failed");
            }
        }
    }

    /// A worker's stream closed. If the run is still active and the worker never
    /// reported a terminal phase, fail the run fast + abort siblings and remove
    /// the run. (Spec §8.2, §2.3 stream close.)
    pub async fn worker_disconnected(&self, run_id: &str, worker_id: &str) {
        let siblings = {
            let mut g = self.runs.lock().await;
            let Some(rw) = g.get_mut(run_id) else {
                // 이미 끝난 run: 이 부하기는 더 기다릴 보고가 없다.
                self.draining_remove(run_id, worker_id);
                return;
            };
            let was_terminal_phase = rw
                .workers
                .get(worker_id)
                .map(|e| phase_is_end(e.phase))
                .unwrap_or(true); // unknown worker → treat as harmless
            if was_terminal_phase {
                // Terminal worker: KEEP its entry so the completion gate
                // (`workers.len() == expected` && all Completed) still counts it.
                // Workers close their stream right after reporting a terminal phase,
                // so removing here would make an N>=2 run never finalize.
                // (A3a: code-review CRITICAL fix.)
                None
            } else {
                // Non-terminal disconnect = crash → fail-fast: drop it + abort siblings.
                rw.workers.remove(worker_id);
                rw.done.cancel(); // finalize → stop run_watchdog (G1a)
                let siblings = rw
                    .workers
                    .values()
                    .filter_map(|e| e.tx.clone())
                    .collect::<Vec<_>>();
                self.take_run(&mut g, run_id);
                Some(siblings)
            }
        };
        if let Some(siblings) = siblings {
            let reason = truncate_message(&format!(
                "worker {worker_id} disconnected before completing the run"
            ));
            let _ = runs::mark_failed_if_active(&self.db, run_id, &reason).await;
            fan_out_abort(
                run_id,
                &siblings,
                "worker disconnected before completing — fail-fast",
            )
            .await;
            self.cleanup_dispatcher(run_id).await;
        }
    }

    /// Fail a run that cannot make progress and tear it down: remove the run +
    /// snapshot siblings under the runs lock (an absent run = already finalized,
    /// no-op), then (lock-free) mark the run failed with `reason`, abort registered
    /// workers with `abort_msg`, and release the dispatcher. Shared by
    /// `fail_incomplete_registration` (registration timeout) and the run-progress watchdog
    /// A/B (no-load / backstop). R14 lock discipline.
    pub async fn fail_run_hung(&self, run_id: &str, reason: &str, abort_msg: &str) {
        let siblings = {
            let mut g = self.runs.lock().await;
            let Some(rw) = self.take_run(&mut g, run_id) else {
                return;
            };
            rw.done.cancel(); // finalize → stop the other run_watchdog phase (G1a)
            rw.workers
                .values()
                .filter_map(|e| e.tx.clone())
                .collect::<Vec<_>>()
        };
        let _ = runs::mark_failed_if_active(&self.db, run_id, &truncate_message(reason)).await;
        fan_out_abort(run_id, &siblings, abort_msg).await;
        self.cleanup_dispatcher(run_id).await;
    }

    /// A per-run worker registering for `run_id` that cannot do what the run needs: the run
    /// measures 「본문 다 받을 때까지」 and the worker does not (`records_body == false`), or the
    /// run hands out setup bundles and the worker cannot take them
    /// (`accepts_setup_bundles == false`), or the run's steps have body check lines and the
    /// worker cannot judge them (`checks_body == false`), or the run's steps need the response
    /// charset choice (body check lines or `response_charset`) and the worker does not know it
    /// (`decodes_charset == false`; a body-check run with a pre-A1 worker gets the body check
    /// reason first), or the run's steps choose failure-response fields and the worker cannot collect
    /// them (`collects_failure_fields == false`; reported after the charset reason), or the run's
    /// scenario has a `mix` step or the run sends per-request targets (`Profile.request_mix`) and the
    /// worker cannot run it (`runs_request_mix == false`; reported after the failure-fields reason,
    /// with the targets text when the run has targets), or the run's assignment needs a worker that
    /// applies the connection mode (`connection_mode::needs_capable_worker`) and the worker does not
    /// (`applies_connection_mode == false`; reported after every other reason). Fails the run
    /// with that reason (the `fail_run_hung` teardown, after the runs lock is released) and returns
    /// it — the caller sends the worker an AbortRun carrying it instead of registering it.
    /// Otherwise (no such run, or a run the user aborted — `register`'s `Aborted` arm handles that
    /// one) does nothing and returns `None`.
    pub async fn reject_old_worker(
        &self,
        run_id: &str,
        worker_id: &str,
        caps: WorkerCaps,
    ) -> Option<String> {
        if caps.records_body
            && caps.accepts_setup_bundles
            && caps.checks_body
            && caps.decodes_charset
            && caps.collects_failure_fields
            && caps.runs_request_mix
            && caps.applies_connection_mode
        {
            return None;
        }
        let (body, bundles, checks, decodes, fields, mix, targets, connection, per_iteration) = {
            let g = self.runs.lock().await;
            let rw = g.get(run_id).filter(|rw| !rw.external_abort)?;
            (
                LatencyBasis::from_wire(rw.base.profile.latency_basis) == LatencyBasis::Body,
                rw.base.setup_bundles.is_some(),
                rw.base.checks_body,
                rw.base.decodes_charset,
                rw.base.failure_fields.is_some(),
                rw.base.has_mix,
                rw.base.profile.request_mix.is_some(),
                crate::connection_mode::needs_capable_worker(&rw.base.profile),
                crate::connection_mode::ConnectionMode::from_wire(rw.base.profile.connection_mode)
                    == crate::connection_mode::ConnectionMode::PerIteration,
            )
        };
        let ids = [worker_id.to_string()];
        let msg = if body && !caps.records_body {
            old_worker_message(&ids)
        } else if bundles && !caps.accepts_setup_bundles {
            old_worker_setup_message(&ids)
        } else if checks && !caps.checks_body {
            old_worker_body_check_message(&ids)
        } else if decodes && !caps.decodes_charset {
            old_worker_charset_message(&ids)
        } else if fields && !caps.collects_failure_fields {
            old_worker_failure_fields_message(&ids)
        } else if targets && !caps.runs_request_mix {
            old_worker_request_targets_message(&ids)
        } else if mix && !caps.runs_request_mix {
            old_worker_request_mix_message(&ids)
        } else if connection && !caps.applies_connection_mode {
            old_worker_connection_mode_message(&ids, per_iteration)
        } else {
            return None;
        };
        self.fail_run_hung(run_id, &msg, &msg).await;
        Some(msg)
    }

    /// Registration deadline expired: if the run is still active and fewer than
    /// `expected` workers registered, fail it fast + abort whoever did register.
    /// (Spec §8.2 third bullet, §8.3.)
    pub async fn fail_incomplete_registration(&self, run_id: &str) {
        // Registration-specific guard + message; teardown is shared via fail_run_hung.
        let counts = {
            let g = self.runs.lock().await;
            match g.get(run_id) {
                Some(rw) if (rw.workers.len() as u32) < rw.expected => {
                    Some((rw.workers.len(), rw.expected))
                }
                _ => None,
            }
        };
        if let Some((registered, expected)) = counts {
            let reason = format!(
                "only {registered}/{expected} workers registered before the registration deadline"
            );
            self.fail_run_hung(
                run_id,
                &reason,
                "not all workers registered before deadline",
            )
            .await;
        }
    }

    /// Tear down a run whose worker dispatch failed before the run could start:
    /// drop the in-memory entry, cancel the run watchdog via `done` (so it exits
    /// immediately instead of advancing into the startup phase on an already-failed
    /// run), abort any worker that raced in before dispatch errored (subprocess
    /// N≥2 partial spawn), and release dispatcher resources. Does not touch the
    /// DB row: `api/runs.rs::fail_run_start` (every run-start failure) calls it
    /// first and then marks the run `failed` with `mark_failed_if_active`, or
    /// returns the row when it is already `aborted`; `row_if_no_longer_pending`
    /// calls it for a run aborted during creation and leaves that row `aborted`;
    /// `stopped_before_work` calls it when the setup's cancel token is on and
    /// leaves the row as it is. Safe to call when the run is unknown (idempotent
    /// no-op). (codex eval, item 2; G1a §3.1.)
    pub async fn cancel_dispatch_failed(&self, run_id: &str) {
        self.cancel_run_taking_members(run_id).await;
    }

    /// `cancel_dispatch_failed`의 본체. 지운 run의 구성원 이름을 돌려준다 — 지우는 것과 같은
    /// 잠금에서 읽어 그 사이에 등록한 부하기를 놓치지 않는다. run이 이미 표에서 빠졌으면
    /// `draining`에 남은 구성원(아직 끝을 보고하지 않은 부하기)만 돌려준다.
    async fn cancel_run_taking_members(&self, run_id: &str) -> BTreeSet<String> {
        let (txs, members) = {
            let mut g = self.runs.lock().await;
            let Some(rw) = self.take_run(&mut g, run_id) else {
                return self
                    .draining_lock()
                    .get(run_id)
                    .map(|line| line.workers.clone())
                    .unwrap_or_default();
            };
            // dispatch failure is a "stop" signal, not "registration complete":
            // cancel `done` (not reg_deadline, which would wrongly advance the
            // watchdog into Phase 2 and linger for the startup grace). (G1a §3.1.)
            rw.done.cancel();
            let txs: Vec<WorkerTx> = rw.workers.values().filter_map(|e| e.tx.clone()).collect();
            (txs, rw.workers.into_keys().collect())
        };
        fan_out_abort(run_id, &txs, "worker dispatch failed").await;
        self.cleanup_dispatcher(run_id).await;
        members
    }

    /// `enqueue` 뒤에 시작이 실패한 run의 정리: run을 지우고(`cancel_dispatch_failed`), 예약한
    /// 부하기 중 이 run을 배정받지 않은 것만 유휴로 돌린다. 배정받은 부하기는 이 run의 Abort를
    /// 받고 돌고 있으므로 다시 등록할 때까지 「사용 중」으로 둔다. run이 이미 표에서 빠진 뒤에
    /// 불려도 같다 — 끝을 보고한 구성원은 `finished_part`로 알아본다.
    pub async fn cancel_dispatch_and_release(&self, run_id: &str, reserved: &[(String, WorkerTx)]) {
        let members = self.cancel_run_taking_members(run_id).await;
        let unsent: Vec<String> = reserved
            .iter()
            .map(|(id, _)| id)
            .filter(|id| !members.contains(*id))
            .cloned()
            .collect();
        self.release_reservations_where(run_id, &unsent, |e| !e.finished_part)
            .await;
    }

    /// 사용자 중단. 한 잠금 블록에서 중단 표시(또는 run 제거)를 끝낸 뒤에야 Abort를 보낸다.
    ///
    /// - 준비 중 표에 있으면 그 취소 토큰을 켠다 — `runs` 잠금을 쥔 채라 조회와 취소 사이에
    ///   `enqueue`가 끼어들지 못한다. 결과는 아래 그대로이고, run이 아직 없으면 `NotStarted`.
    /// - run 없음 → `NoRun`.
    /// - 등록한 부하기가 없음 → run을 맵에서 지우고 `done`을 취소한 뒤 잠금 밖에서
    ///   `cleanup_dispatcher`. 보낼 Abort도, 정리를 맡을 `Aborted` 보고·끊김도 없으므로 여기서
    ///   정리한다 → `NotStarted`.
    /// - 그 밖 → `abort_requested`·`external_abort`를 표시하고 구성원에게 Abort. 정리는
    ///   부하기의 `Aborted` 보고(`record_phase`)나 끊김(`worker_disconnected`)이 맡는다
    ///   (여기서 하면 부하기가 아직 비우는 중에 조기·중복 정리가 된다). (A3c.)
    ///
    /// `external_abort`가 선 run에는 `register`가 새 구성원을 들이지 않는다.
    pub async fn abort(&self, run_id: &str) -> AbortOutcome {
        let (txs, outcome) = {
            let mut g = self.runs.lock().await;
            let preparing = self.preparing_of(run_id);
            if let Some(p) = &preparing {
                p.cancel.cancel();
            }
            let Some(rw) = g.get_mut(run_id) else {
                return if preparing.is_some() {
                    AbortOutcome::NotStarted
                } else {
                    AbortOutcome::NoRun
                };
            };
            if rw.workers.is_empty() {
                if let Some(rw) = self.take_run(&mut g, run_id) {
                    rw.done.cancel();
                }
                drop(g);
                self.cleanup_dispatcher(run_id).await;
                return AbortOutcome::NotStarted;
            }
            // Mark BEFORE releasing the lock / sending any Abort: a worker's
            // `Aborted` arriving mid-fan-out must see the controller-requested
            // flag (else it takes the R8 self-abort path).
            rw.abort_requested = true;
            rw.external_abort = true;
            let outcome = AbortOutcome::Marked {
                registered: rw.workers.len() as u32,
                expected: rw.expected,
            };
            let txs = rw
                .workers
                .values()
                .filter_map(|e| e.tx.clone())
                .collect::<Vec<_>>();
            (txs, outcome)
        };
        fan_out_abort(run_id, &txs, "user requested abort").await;
        outcome
    }

    /// 계단 자동 정지 — 정지 실행의 유일한 경로(spec §4.5). 한 잠금 블록에서 표시·기록·송신자
    /// 복사를 끝낸 뒤 잠금 밖에서 Abort를 보낸다(송신 중 도착한 워커 `Aborted`가 R8로 빠지지
    /// 않게 — `abort_flag_set_before_sends`와 같은 불변식). 외부 중단이 먼저 왔거나, 이미
    /// 정지했거나, run이 없으면 아무것도 하지 않고 `None`. 정지했으면 `stopped_at_ms`를 채운 기록.
    pub async fn auto_stop(&self, run_id: &str, mut stop: StopInfo) -> Option<StopInfo> {
        let (txs, reason, filled) = {
            let mut g = self.runs.lock().await;
            let rw = g.get_mut(run_id)?;
            if rw.external_abort || rw.auto_stop.is_some() {
                return None;
            }
            stop.stopped_at_ms = crate::store::now_ms();
            let reason = auto_stop_reason(&stop);
            rw.abort_requested = true;
            rw.auto_stop = Some(stop.clone());
            // 정지 뒤 ingest는 계단 아닌 run과 같은 비용 — 끝난 감시에 배치를 보내지 않는다.
            rw.monitor = None;
            let txs: Vec<WorkerTx> = rw.workers.values().filter_map(|e| e.tx.clone()).collect();
            (txs, reason, stop)
        };
        info!(%run_id, %reason, "auto stop");
        fan_out_abort(run_id, &txs, &reason).await;
        Some(filled)
    }

    /// 계단 run의 실행 중 요약(run 없음·계단 아님 → `None`). 잠금 안에서는 수신자만 복제하고
    /// 요약 복사는 잠금 밖에서 한다.
    pub async fn live_of(&self, run_id: &str) -> Option<LiveState> {
        let rx = self.runs.lock().await.get(run_id)?.live.clone()?;
        let live = rx.borrow().clone();
        Some(live)
    }

    /// 감시가 새로 보류한 초를 run 누계에 더한다(finalize가 읽는다).
    pub async fn add_suspended(&self, run_id: &str, n: u32) {
        let mut g = self.runs.lock().await;
        if let Some(rw) = g.get_mut(run_id) {
            rw.suspended_seconds = rw.suspended_seconds.saturating_add(n);
        }
    }

    #[cfg(test)]
    async fn monitor_handle(&self, run_id: &str) -> Option<MonitorHandle> {
        self.runs.lock().await.get(run_id)?.monitor.clone()
    }

    #[cfg(test)]
    async fn set_monitor_for_test(&self, run_id: &str, handle: MonitorHandle) {
        if let Some(rw) = self.runs.lock().await.get_mut(run_id) {
            rw.monitor = Some(handle);
        }
    }

    #[cfg(test)]
    async fn auto_stop_of(&self, run_id: &str) -> Option<StopInfo> {
        self.runs.lock().await.get(run_id)?.auto_stop.clone()
    }

    #[cfg(test)]
    async fn external_abort_of(&self, run_id: &str) -> bool {
        self.runs
            .lock()
            .await
            .get(run_id)
            .is_some_and(|rw| rw.external_abort)
    }

    /// `None` = run이 finalize돼 맵에서 빠짐.
    #[cfg(test)]
    async fn done_cancelled(&self, run_id: &str) -> Option<bool> {
        Some(self.runs.lock().await.get(run_id)?.done.is_cancelled())
    }

    #[cfg(test)]
    async fn suspended_of(&self, run_id: &str) -> u32 {
        self.runs
            .lock()
            .await
            .get(run_id)
            .map_or(0, |rw| rw.suspended_seconds)
    }
}

/// 정지가 효과를 내지 않은 완료의 기록 — 보류 초가 있을 때만(즉시 정지가 일부 시간 동작하지
/// 않았음을 알림, spec §4.6).
fn suspended_record(suspended_seconds: u32) -> Option<AutoStopRecord> {
    (suspended_seconds > 0).then_some(AutoStopRecord {
        stop: None,
        suspended_seconds,
    })
}

/// 워커에 보내는 자동 정지 사유 — 계단 번호는 1부터.
fn auto_stop_reason(stop: &StopInfo) -> String {
    let step = stop.decided_step + 1;
    match stop.kind {
        StopKind::Saturation => {
            let failed: Vec<String> = stop
                .failed_steps
                .iter()
                .map(|i| (i + 1).to_string())
                .collect();
            format!(
                "auto stop: saturation at step {step} (failed steps {})",
                failed.join(", ")
            )
        }
        StopKind::Emergency => {
            let phase = match stop.phase {
                Some(BandKind::Ramp) => " (ramp)",
                Some(BandKind::Discard) => " (discard)",
                Some(BandKind::Measure) => " (measure)",
                None => "",
            };
            format!("auto stop: emergency at step {step}{phase}")
        }
    }
}

/// Reduce a pooled worker's per-shard Profile: open-loop slot/rate split OR
/// closed-loop VU-curve stage scaling. Pure mutation. `slot_weights` = the full
/// per-worker count vector (vu_count per shard), derived by `assignment_for` from
/// `precomputed_counts`; `None` = legacy/force/non-pool even split.
fn reduce_pool_profile(
    profile: &mut pb::Profile,
    shard_index: u32,
    shard_count: u32,
    vu_count: u32,
    slot_weights: Option<&[u32]>,
) {
    let is_open_loop = crate::grpc::profile::is_open_loop(profile);
    let is_curve = !profile.vu_stages.is_empty();
    if shard_count <= 1 || (!is_open_loop && !is_curve) {
        return;
    }
    if is_open_loop {
        // ── open-loop arm (L4, unchanged) ──
        // 요청별 목표는 슬롯만 나눈다: 구간은 모든 부하기가 같고 `owner_weights`로 차례를 가른다.
        profile.max_in_flight = Some(vu_count);
        if let Some(total) = profile.target_rps {
            profile.target_rps = Some(match slot_weights {
                Some(w) => shard::proportional_split_min1(total, w)[shard_index as usize],
                None => shard_split(total, shard_count, shard_index).1,
            });
        }
        for s in &mut profile.stages {
            s.target = match slot_weights {
                Some(w) => shard::proportional_split(s.target, w)[shard_index as usize],
                None => shard_split(s.target, shard_count, shard_index).1,
            };
        }
    } else {
        // ── closed-loop VU-curve arm (L5): scale each stage.target only.
        // 0-share is harmless (engine parks a 0-VU stage; no .max(1) over-fire —
        // run_scenario_vu_curve has no min-1 floor). Do NOT touch max_in_flight.
        for s in &mut profile.vu_stages {
            s.target = match slot_weights {
                Some(w) => shard::proportional_split(s.target, w)[shard_index as usize],
                None => shard_split(s.target, shard_count, shard_index).1,
            };
        }
    }
}

/// 「본문까지」 run에 본문까지를 재지 못하는 옛 부하기가 꼈을 때의 실패 글 — 풀 배정·등록·받는 자리가
/// 모두 이 글을 쓴다. 이름을 싣는 규칙은 `old_worker_subject`.
pub fn old_worker_message(worker_ids: &[String]) -> String {
    let subject = old_worker_subject(worker_ids);
    format!(
        "부하기 {subject} 옛 버전이라 『본문 다 받을 때까지』를 잴 수 없습니다 — 그 부하기를 새 버전으로 올리거나 응답 시간 기준을 『헤더까지』로 실행하세요"
    )
}

/// 준비 결과를 나눠 쓰는 run에 벌을 받지 못하는 옛 부하기가 꼈을 때의 실패 글. 이름은
/// `old_worker_message`와 같은 규칙으로 자른다.
pub fn old_worker_setup_message(worker_ids: &[String]) -> String {
    let subject = old_worker_subject(worker_ids);
    format!(
        "부하기 {subject} 옛 버전이라 준비 스텝 결과를 나눠 받을 수 없습니다 — 그 부하기를 새 버전으로 올리거나 준비 스텝을 『슬롯마다(VU마다) 한 번씩』으로 실행하세요"
    )
}

/// 응답 본문 검사 줄이 든 run에 본문 검사를 모르는 옛 부하기가 꼈을 때의 실패 글. 이름은
/// `old_worker_message`와 같은 규칙으로 자른다.
pub fn old_worker_body_check_message(worker_ids: &[String]) -> String {
    let subject = old_worker_subject(worker_ids);
    format!(
        "부하기 {subject} 옛 버전이라 응답 본문 검사를 할 수 없습니다 — 그 부하기를 새 버전으로 올리거나 본문 검사 줄을 빼고 실행하세요"
    )
}

/// 응답 글자 인코딩(본문 검사 줄 또는 `response_charset`)이 걸린 run에 자동 판단을 모르는 옛
/// 부하기가 꼈을 때의 실패 글. 이름은 `old_worker_message`와 같은 규칙으로 자른다.
pub fn old_worker_charset_message(worker_ids: &[String]) -> String {
    let subject = old_worker_subject(worker_ids);
    format!(
        "부하기 {subject} 옛 버전이라 응답 글자 인코딩을 이 버전과 같게 읽지 못합니다 — 그 부하기를 새 버전으로 올리거나 본문 검사 줄과 응답 글자 인코딩을 빼고 실행하세요"
    )
}

/// 실패 응답 칸을 고른 스텝이 있는 run에 칸을 모으지 못하는 옛 부하기가 꼈을 때의 실패 글. 이름은
/// `old_worker_message`와 같은 규칙으로 자른다.
pub fn old_worker_failure_fields_message(worker_ids: &[String]) -> String {
    let subject = old_worker_subject(worker_ids);
    format!(
        "부하기 {subject} 옛 버전이라 실패 응답 칸을 모으지 못합니다 — 그 부하기를 새 버전으로 올리거나 스텝의 실패 응답 칸을 빼고 실행하세요"
    )
}

/// 흐름 나누기가 든 시나리오의 run에 그것을 모르는 옛 부하기가 꼈을 때의 실패 글. 이름은
/// `old_worker_message`와 같은 규칙으로 자른다.
pub fn old_worker_request_mix_message(worker_ids: &[String]) -> String {
    let subject = old_worker_subject(worker_ids);
    format!(
        "부하기 {subject} 옛 버전이라 흐름 나누기가 든 시나리오를 실행할 수 없습니다 — 그 부하기를 새 버전으로 올리거나 흐름 나누기가 없는 시나리오로 실행하세요"
    )
}

/// 요청별 목표(`request_mix`) run에 그것을 모르는 옛 부하기가 꼈을 때의 실패 글. 시나리오에 흐름
/// 나누기가 있어도 이 글이 먼저다. 이름은 `old_worker_message`와 같은 규칙으로 자른다.
pub fn old_worker_request_targets_message(worker_ids: &[String]) -> String {
    let subject = old_worker_subject(worker_ids);
    format!(
        "부하기 {subject} 옛 버전이라 요청별 목표로 실행할 수 없습니다 — 그 부하기를 새 버전으로 올리거나 다른 부하 방식으로 실행하세요"
    )
}

/// 연결 방식을 적용하지 못하는 옛 부하기가 꼈을 때의 실패 글. `per_iteration`이 아니면 막힌 run은
/// 이어 쓰기 도착률 run이다(`connection_mode::needs_capable_worker`). 이름은 `old_worker_message`와
/// 같은 규칙으로 자른다.
pub fn old_worker_connection_mode_message(worker_ids: &[String], per_iteration: bool) -> String {
    let subject = old_worker_subject(worker_ids);
    if per_iteration {
        format!(
            "부하기 {subject} 옛 버전이라 「반복마다 새 연결」로 실행할 수 없습니다 — 그 부하기를 새 버전으로 올리세요"
        )
    } else {
        format!(
            "부하기 {subject} 옛 버전이라 도착률 방식에서 연결을 이어 쓰지 못합니다 — 그 부하기를 새 버전으로 올리세요"
        )
    }
}

/// 옛 부하기 실패 글의 주어: 「a, b이(가)」 또는 「a, b, c, d, e 외 2개가」.
/// 이름은 앞에서부터 `OLD_WORKER_IDS_SHOWN`개까지 싣고 나머지는 「외 K개」로 센다. 이름 하나는
/// `OLD_WORKER_ID_MAX_CHARS`자에서 자르고 `…`를 붙인다 — 글 전체가 `MESSAGE_MAX_CHARS` 안에 든다.
fn old_worker_subject(worker_ids: &[String]) -> String {
    let shown: Vec<String> = worker_ids
        .iter()
        .take(OLD_WORKER_IDS_SHOWN)
        .map(|id| shortened_worker_id(id))
        .collect();
    let rest = worker_ids.len().saturating_sub(OLD_WORKER_IDS_SHOWN);
    if rest == 0 {
        format!("{}이(가)", shown.join(", "))
    } else {
        format!("{} 외 {rest}개가", shown.join(", "))
    }
}

/// 실패 글에 싣는 부하기 이름: `OLD_WORKER_ID_MAX_CHARS`자를 넘으면 자르고 `…`를 붙인다.
pub fn shortened_worker_id(id: &str) -> String {
    match id.char_indices().nth(OLD_WORKER_ID_MAX_CHARS) {
        Some((byte_idx, _)) => format!("{}…", &id[..byte_idx]),
        None => id.to_string(),
    }
}

/// 옛 부하기 실패 글에 이름을 싣는 부하기 수.
const OLD_WORKER_IDS_SHOWN: usize = 5;
/// 옛 부하기 실패 글에 싣는 부하기 이름 하나의 글자 수 상한.
const OLD_WORKER_ID_MAX_CHARS: usize = 64;

/// Free-form failure reasons persisted to `runs.message` (engine errors can be
/// long). Bound length so the DB column / UI row stays sane.
const MESSAGE_MAX_CHARS: usize = 1000;

/// Char-boundary-safe truncation. Appends `…` ONLY when truncated; returns the
/// input unchanged when it is within the cap.
fn truncate_message(s: &str) -> String {
    match s.char_indices().nth(MESSAGE_MAX_CHARS) {
        Some((byte_idx, _)) => format!("{}…", &s[..byte_idx]),
        None => s.to_string(),
    }
}

/// Build the persisted reason for a worker-reported `Phase::Failed`: the worker's
/// own `RunStatus.message` (the real engine error) when present, else a synthetic
/// fallback. Always length-bounded (R1 fallback + R5).
fn failure_message(worker_id: &str, raw: &str) -> String {
    if raw.trim().is_empty() {
        format!("worker {worker_id} reported failure")
    } else {
        truncate_message(raw)
    }
}

/// Send AbortRun to each tx (best-effort; closed channels ignored).
async fn fan_out_abort(run_id: &str, txs: &[WorkerTx], reason: &str) {
    for tx in txs {
        let msg = ServerMessage {
            payload: Some(ServerPayload::Abort(AbortRun {
                run_id: run_id.to_string(),
                reason: reason.to_string(),
            })),
        };
        let _ = tx.send(Ok(msg)).await;
    }
}

/// Per-run progress watchdog (3 phases). Phase 1 (registration) preserves the old
/// `registration_watchdog` behavior; Phases 2/3 add startup (A) and backstop (B)
/// liveness. All fail paths go through `fail_run_hung` (no-op once the run is finalized).
async fn run_watchdog(
    coord: CoordinatorState,
    run_id: String,
    reg_deadline: CancellationToken,
    first_load: CancellationToken,
    done: CancellationToken,
    startup_grace: std::time::Duration,
    backstop_total: std::time::Duration,
) {
    // Phase 1: registration (unchanged behavior + new done arm).
    tokio::select! {
        _ = tokio::time::sleep(REGISTRATION_DEADLINE) => {
            coord.fail_incomplete_registration(&run_id).await;
            return;
        }
        _ = reg_deadline.cancelled() => {} // all registered → proceed
        _ = done.cancelled() => return,    // already terminal (e.g. dispatch failed)
    }
    let started = tokio::time::Instant::now();
    // Phase 2: startup (A) — first metric must arrive within startup_grace.
    tokio::select! {
        _ = tokio::time::sleep(startup_grace) => {
            let reason = format!(
                "worker registered but produced no load within {}s — the run appears stuck (no metrics received)",
                startup_grace.as_secs()
            );
            coord.fail_run_hung(&run_id, &reason, "no load produced (startup liveness)").await;
            return;
        }
        _ = first_load.cancelled() => {} // first metric → proceed
        _ = done.cancelled() => return,
    }
    // Phase 3: backstop (B) — terminal must arrive within backstop_total of start.
    let remaining = backstop_total.saturating_sub(started.elapsed());
    tokio::select! {
        _ = tokio::time::sleep(remaining) => {
            let reason = format!(
                "run exceeded its expected-duration budget ({}s, incl. grace) without reaching a terminal state — the run appears stuck",
                backstop_total.as_secs()
            );
            coord.fail_run_hung(&run_id, &reason, "exceeded expected duration (backstop)").await;
        }
        _ = done.cancelled() => {}
    }
}

pub struct CoordinatorService {
    pub state: CoordinatorState,
}

type ChannelStream = Pin<Box<dyn Stream<Item = Result<ServerMessage, Status>> + Send>>;

#[tonic::async_trait]
impl Coordinator for CoordinatorService {
    type ChannelStream = ChannelStream;

    async fn channel(
        &self,
        req: Request<Streaming<WorkerMessage>>,
    ) -> Result<Response<Self::ChannelStream>, Status> {
        let mut inbound = req.into_inner();
        let (tx, rx) = tokio::sync::mpsc::channel::<Result<ServerMessage, Status>>(32);
        let state = self.state.clone();

        tokio::spawn(async move {
            let mut run_id: Option<String> = None;
            let mut worker_id: Option<String> = None;
            let mut pool_conn = false;
            let mut pool_gen: Option<u64> = None;
            // 시계 재기의 run(`run_id`와 따로 — 풀 스트림은 run id를 메시지로 처음 안다).
            let mut clock = clock::StreamClock::default();
            let streams_shutdown = state.streams_shutdown.clone();
            loop {
                // Only pool / unregistered connections listen for the in-process
                // shutdown signal; a legacy per-run stream keeps its pre-existing
                // behaviour (the branch is disabled, so a cancelled token never spins).
                let listen_shutdown = pool_conn || worker_id.is_none();
                let next = tokio::select! {
                    biased;
                    _ = streams_shutdown.cancelled(), if listen_shutdown => {
                        info!(?worker_id, "controller shutting down: closing worker stream");
                        break;
                    }
                    m = inbound.next() => m,
                };
                let Some(msg) = next else { break };
                let msg = match msg {
                    Ok(m) => m,
                    Err(e) => {
                        warn!(error = %e, "worker stream error");
                        break;
                    }
                };
                match msg.payload {
                    Some(WorkerPayload::Register(reg)) => {
                        if !state.check_token(&reg.token) {
                            warn!(worker_id = ?reg.worker_id, "register rejected: token mismatch");
                            let _ = tx
                                .send(Ok(ServerMessage {
                                    payload: Some(ServerPayload::Abort(AbortRun {
                                        run_id: reg.run_id.clone(),
                                        reason: handicap_proto::AUTH_FAILED_REASON.to_string(),
                                    })),
                                }))
                                .await;
                            break;
                        }
                        if reg.run_id.is_empty() && !state.is_pool_mode() {
                            warn!(worker_id = ?reg.worker_id, "idle register rejected: controller is not in pool mode");
                            let _ = tx
                                .send(Ok(ServerMessage {
                                    payload: Some(ServerPayload::Abort(AbortRun {
                                        run_id: String::new(),
                                        reason: NOT_POOL_MODE_REASON.to_string(),
                                    })),
                                }))
                                .await;
                            break;
                        }
                        worker_id = Some(reg.worker_id.clone());
                        let caps = WorkerCaps {
                            records_body: reg.records_body,
                            reports_health: reg.reports_health,
                            applies_clock_offset: reg.applies_clock_offset,
                            reports_through: reg.reports_through,
                            accepts_setup_bundles: reg.accepts_setup_bundles,
                            checks_body: reg.checks_body,
                            decodes_charset: reg.decodes_charset,
                            collects_failure_fields: reg.collects_failure_fields,
                            runs_request_mix: reg.runs_request_mix,
                            applies_connection_mode: reg.applies_connection_mode,
                            counts_connections: reg.counts_connections,
                        };
                        if reg.run_id.is_empty() {
                            // 같은 이름의 옛 스트림이 아직 마지막 보고를 기다리는 줄에서 뺀다 —
                            // `pool_register_idle_with` *앞*에서(뒤면 그 사이 새로 예약된 run의 줄을 잘못 표시한다).
                            state.worker_reregistered(&reg.worker_id).await;
                            // Pool mode: register idle, wait for push assignment from assign_pool_workers (Task 3).
                            let registered = state
                                .pool_register_idle_with(
                                    &reg.worker_id,
                                    tx.clone(),
                                    reg.capacity_vus,
                                    reg.hostname.clone(),
                                    reg.stable_id,
                                    caps,
                                )
                                .await;
                            let generation = match registered {
                                IdleRegister::Registered { generation } => {
                                    pool_gen = Some(generation);
                                    generation
                                }
                                IdleRegister::Tombstoned { reason } => {
                                    info!(worker_id = %reg.worker_id, "excluded pool worker re-registered: sending Disconnect");
                                    let _ = tx
                                        .send(Ok(ServerMessage {
                                            payload: Some(ServerPayload::Disconnect(
                                                pb::Disconnect { reason },
                                            )),
                                        }))
                                        .await;
                                    break;
                                }
                            };
                            info!(worker_id = %reg.worker_id, "pool worker registered idle");
                            // 수락 신호: 워커가 받는 첫 Ping = 풀에 등록됨(REST 목록에 보인다).
                            let _ = tx.try_send(Ok(ServerMessage {
                                payload: Some(ServerPayload::Ping(pb::Ping {
                                    nonce: 0,
                                    sent_ms: crate::store::now_ms(),
                                })),
                            }));
                            // 유휴 사슬(nonce 1..=5) — 할당이 쓸 표본을 부하 없을 때 모은다.
                            clock.pool_registered(&tx, generation, reg.applies_clock_offset);
                            pool_conn = true;
                            continue;
                        }
                        run_id = Some(reg.run_id.clone());

                        if let Some(reason) = state
                            .reject_old_worker(&reg.run_id, &reg.worker_id, caps)
                            .await
                        {
                            warn!(run_id = %reg.run_id, worker_id = %reg.worker_id, %reason, "rejecting old worker: it cannot do what this run needs");
                            let _ = tx
                                .send(Ok(ServerMessage {
                                    payload: Some(ServerPayload::Abort(AbortRun {
                                        run_id: reg.run_id.clone(),
                                        reason,
                                    })),
                                }))
                                .await;
                            break;
                        }
                        info!(worker_id = %reg.worker_id, run_id = %reg.run_id, "worker registered");

                        let outcome = state
                            .register(&reg.run_id, &reg.worker_id, tx.clone())
                            .await;
                        if matches!(
                            outcome,
                            RegisterOutcome::Assigned { .. } | RegisterOutcome::Resend { .. }
                        ) {
                            // 할당 송신 *전에*: 다시 등록(`Resend`)해도 다시 적는다. DB 쓰기
                            // (`note_run_member`) *앞* — 이미 도는 run에 두 번째 부하기가 등록하는
                            // 동안의 폴링이 `live_edge`를 잠깐 빠뜨리지 않게.
                            state
                                .set_edge_ok(
                                    &reg.run_id,
                                    &reg.worker_id,
                                    reg.reports_through && state.workers_local(),
                                )
                                .await;
                        }
                        if matches!(outcome, RegisterOutcome::Assigned { .. }) {
                            state
                                .note_run_member(
                                    &reg.run_id,
                                    &reg.worker_id,
                                    reg.reports_health,
                                    reg.counts_connections,
                                    None,
                                )
                                .await;
                        }
                        let (shard_index, shard_count, vu_offset, vu_count, set_running) =
                            match outcome {
                                RegisterOutcome::Assigned {
                                    shard_index,
                                    shard_count,
                                    vu_offset,
                                    vu_count,
                                    first,
                                } => (shard_index, shard_count, vu_offset, vu_count, first),
                                RegisterOutcome::Resend {
                                    shard_index,
                                    shard_count,
                                    vu_offset,
                                    vu_count,
                                } => (shard_index, shard_count, vu_offset, vu_count, false),
                                RegisterOutcome::Reject => {
                                    warn!(run_id = %reg.run_id, worker_id = %reg.worker_id, "rejecting late/over registration");
                                    let _ = tx
                                        .send(Ok(ServerMessage {
                                            payload: Some(ServerPayload::Abort(AbortRun {
                                                run_id: reg.run_id.clone(),
                                                reason: "run already started or fully sharded"
                                                    .to_string(),
                                            })),
                                        }))
                                        .await;
                                    break;
                                }
                                RegisterOutcome::NoRun => {
                                    warn!(run_id = %reg.run_id, "no pending run for worker");
                                    let _ = tx
                                        .send(Ok(ServerMessage {
                                            payload: Some(ServerPayload::Abort(AbortRun {
                                                run_id: reg.run_id.clone(),
                                                reason: RUN_NOT_ACTIVE_REASON.to_string(),
                                            })),
                                        }))
                                        .await;
                                    break;
                                }
                                RegisterOutcome::Aborted => {
                                    warn!(run_id = %reg.run_id, worker_id = %reg.worker_id, "rejecting registration for aborted run");
                                    let _ = tx
                                        .send(Ok(ServerMessage {
                                            payload: Some(ServerPayload::Abort(AbortRun {
                                                run_id: reg.run_id.clone(),
                                                reason: ABORTED_BEFORE_ASSIGNMENT_REASON
                                                    .to_string(),
                                            })),
                                        }))
                                        .await;
                                    break;
                                }
                            };

                        let Some((assignment, streams, setup)) = state
                            .assignment_for(
                                &reg.run_id,
                                &reg.worker_id,
                                shard_index,
                                shard_count,
                                vu_offset,
                                vu_count,
                                // run마다 띄운 부하기는 보정 없음(이 PC 안·K8s).
                                None,
                            )
                            .await
                        else {
                            warn!(run_id = %reg.run_id, "run vanished between register and assignment");
                            break;
                        };

                        let started_at_ms = run_started_at_ms(&assignment);
                        let _ = tx
                            .send(Ok(ServerMessage {
                                payload: Some(ServerPayload::Assignment(assignment)),
                            }))
                            .await;

                        if set_running {
                            let _ = runs::set_status(
                                &state.db,
                                &reg.run_id,
                                RunStatus::Running,
                                Some(started_at_ms),
                                None,
                            )
                            .await;
                        }

                        stream_run_data(&state, &tx, &reg.run_id, &streams, setup.as_ref()).await;
                        // 사슬은 데이터셋 행·벌 스트리밍 뒤에 — 그 전 Ping의 Pong은 스트리밍
                        // 시간만큼 늦게 읽혀 rtt가 부푼다.
                        clock
                            .run_known(&state, &tx, &reg.worker_id, &reg.run_id)
                            .await;
                    }
                    Some(WorkerPayload::MetricBatch(batch)) => {
                        // 이 스트림이 등록한 부하기 이름을 단 묶음만 받는다. 부하기는 스트림마다
                        // Register를 먼저 보내고 등록한 이름으로 묶음을 싣는다(worker-core
                        // `connect_and_register_opts`, worker `execute_assignment`).
                        if worker_id.as_deref() == Some(batch.worker_id.as_str()) {
                            // A3b: run_metrics is keyed by worker_id (per-worker rows, read-time
                            // merge). loop/if metrics accumulate (count + excluded), so N-worker
                            // sums are correct without per-worker keying.
                            clock
                                .run_known(&state, &tx, &batch.worker_id, &batch.run_id)
                                .await;
                            ingest_and_forward(&state, batch).await;
                        } else {
                            warn!(
                                registered = ?worker_id,
                                batch_worker_id = ?batch.worker_id,
                                run_id = ?batch.run_id,
                                "dropping metric batch: not from the worker registered on this stream"
                            );
                        }
                    }
                    Some(WorkerPayload::RunStatus(s)) => {
                        info!(run_id = %s.run_id, phase = ?s.phase, "worker run status");
                        if let Some(wid) = &worker_id {
                            // record_phase 앞: 완료된 run은 UI가 리포트를 한 번만 받고, 중단·실패한 run도
                            // `reports_pending`이 있을 때만 한 번 더 받는다.
                            clock.run_known(&state, &tx, wid, &s.run_id).await;
                            state
                                .record_phase(&s.run_id, wid, s.phase, &s.message)
                                .await;
                        }
                    }
                    Some(WorkerPayload::Pong(p)) => {
                        clock.on_pong(&state, &tx, worker_id.as_deref(), &p).await;
                    }
                    Some(WorkerPayload::ReportedThrough(r)) => {
                        // 상태 메시지와 같은 두 검사: 이 스트림이 등록한 이름, run마다 띄운 스트림이면
                        // 그 run. `note_reported_through`는 메모리만 고치고 계단 감시에 넘긴다(DB
                        // 쓰기·`first_load`·`last_metric_ts` 무접촉) — `clock.run_known`은 시계 칸을 쓸 수 있다.
                        if worker_id.as_deref() == Some(r.worker_id.as_str()) {
                            if run_id.as_deref().is_none_or(|x| x == r.run_id) {
                                clock.run_known(&state, &tx, &r.worker_id, &r.run_id).await;
                                state
                                    .note_reported_through(
                                        &r.run_id,
                                        &r.worker_id,
                                        r.through_second,
                                        crate::store::now_ms().div_euclid(1000),
                                    )
                                    .await;
                            } else {
                                warn!(
                                    registered_run = ?run_id,
                                    through_run_id = ?r.run_id,
                                    "dropping reported-through: not for the run this stream registered on"
                                );
                            }
                        } else {
                            warn!(
                                registered = ?worker_id,
                                through_worker_id = ?r.worker_id,
                                run_id = ?r.run_id,
                                "dropping reported-through: not from the worker registered on this stream"
                            );
                        }
                    }
                    Some(WorkerPayload::ConnectionSeconds(c)) => {
                        // 상태 메시지와 같은 두 검사: 이 스트림이 등록한 이름, run마다 띄운 스트림이면
                        // 그 run. 지표 경로(`ingest_and_forward`)는 지나지 않는다.
                        if worker_id.as_deref() == Some(c.worker_id.as_str()) {
                            if run_id.as_deref().is_none_or(|r| r == c.run_id) {
                                clock.run_known(&state, &tx, &c.worker_id, &c.run_id).await;
                                connection_seconds::ingest_connection_seconds(&state, c).await;
                            } else {
                                warn!(
                                    registered_run = ?run_id,
                                    connections_run_id = ?c.run_id,
                                    "dropping connection seconds: not for the run this stream registered on"
                                );
                            }
                        } else {
                            warn!(
                                registered = ?worker_id,
                                connections_worker_id = ?c.worker_id,
                                run_id = ?c.run_id,
                                "dropping connection seconds: not from the worker registered on this stream"
                            );
                        }
                    }
                    Some(WorkerPayload::Health(h)) => {
                        // 지표 묶음과 같은 규칙: 이 스트림이 등록한 이름의 메시지만 받는다.
                        // 지표 경로(`ingest_and_forward`)는 지나지 않는다.
                        // run마다 띄운 스트림(`run_id`가 Some — 풀 스트림은 None)은 그 run의 메시지만 받는다.
                        if worker_id.as_deref() == Some(h.worker_id.as_str()) {
                            if run_id.as_deref().is_none_or(|r| r == h.run_id) {
                                clock.run_known(&state, &tx, &h.worker_id, &h.run_id).await;
                                worker_health::ingest_health(&state, h).await;
                            } else {
                                warn!(
                                    registered_run = ?run_id,
                                    health_run_id = ?h.run_id,
                                    "dropping health: not for the run this stream registered on"
                                );
                            }
                        } else {
                            warn!(
                                registered = ?worker_id,
                                health_worker_id = ?h.worker_id,
                                run_id = ?h.run_id,
                                "dropping health: not from the worker registered on this stream"
                            );
                        }
                    }
                    None => {}
                }
                // R1: any inbound from a pool connection refreshes liveness. Gated on
                // pool_conn so per-run/k8s MetricBatch hot path never touches the pool lock,
                // and worker_id is Some only after the Register arm ran.
                if pool_conn {
                    if let Some(wid) = &worker_id {
                        state.pool_touch(wid).await;
                    }
                }
            }
            // Stream closed: route to pool or legacy fail-fast based on connection mode.
            if pool_conn {
                if let (Some(wid), Some(generation)) = (worker_id.as_ref(), pool_gen) {
                    // 마지막 보고를 기다리던 줄에서 빼는 것(`record_phase`·`worker_disconnected`가
                    // 이미 한다)의 중복 안전망 — `pool_stream_closed` *앞*에서.
                    if let Some(rid) = clock.run() {
                        state.report_stream_closed(rid, wid).await;
                    }
                    state.pool_stream_closed(wid, generation).await;
                }
            } else if let (Some(rid), Some(wid)) = (run_id.as_ref(), worker_id.as_ref()) {
                state.worker_disconnected(rid, wid).await;
            }
            info!(?run_id, ?worker_id, "worker stream closed");
        });

        let out: ChannelStream = Box::pin(ReceiverStream::new(rx));
        Ok(Response::new(out))
    }
}

/// What follows an assignment on the worker's channel: each binding's dataset slice
/// (disjoint for unique, replicated otherwise), tagged with its binding_index, then
/// the setup bundles. Row and bundle values are NEVER logged (spec §11). If any
/// binding's stream comes up incomplete it already sent AbortRun — nothing more is
/// sent (the worker aborts the whole run on any incomplete binding). A worker that
/// leaves during the bundles is handled by its stream closing, as for the rows.
async fn stream_run_data(
    state: &CoordinatorState,
    tx: &WorkerTx,
    run_id: &str,
    streams: &[WorkerStream],
    setup: Option<&SetupSend>,
) {
    for ws in streams {
        if ws.count > 0 && !stream_dataset(state, tx, run_id, ws).await {
            return;
        }
    }
    if let Some(send) = setup {
        stream_setup_bundles(tx, run_id, send).await;
    }
}

/// Stream this worker's dataset slice for ONE binding. For `unique` the slice is
/// a disjoint contiguous range; for replicated policies it is the whole dataset
/// (offset 0). Each batch carries `ws.binding_index` so the worker routes rows to
/// the right binding. Returns `true` when the full slice was delivered, `false`
/// when it came up incomplete — in which case AbortRun was already sent so the
/// worker's loading stage doesn't hang (spec §6.2, §4.4, controller CLAUDE.md
/// "drop(tx) can't close a blocked stream"). The caller breaks on the first
/// `false`: any incomplete binding aborts the whole run, so later bindings need
/// not be streamed.
async fn stream_dataset(
    state: &CoordinatorState,
    tx: &WorkerTx,
    run_id: &str,
    ws: &WorkerStream,
) -> bool {
    let total = ws.count as i64;
    let mut sent: i64 = 0;
    let mut incomplete = false;
    while sent < total {
        let limit = DATASET_BATCH_ROWS.min(total - sent);
        let src = match crate::store::datasets::get_rows_range(
            &state.db,
            &ws.dataset_id,
            ws.offset as i64 + sent,
            limit,
        )
        .await
        {
            Ok(r) => r,
            Err(e) => {
                error!(run_id = %run_id, error = %e, "dataset row fetch failed");
                incomplete = true;
                break;
            }
        };
        if src.is_empty() {
            error!(
                run_id = %run_id,
                sent,
                total,
                "dataset shrank mid-stream; fewer rows than promised"
            );
            incomplete = true;
            break;
        }
        let proto_rows: Vec<pb::DatasetRow> = src
            .iter()
            .map(|row| pb::DatasetRow {
                values: crate::binding::apply_mappings(&ws.mappings, row)
                    .into_iter()
                    .collect(),
            })
            .collect();
        let n = proto_rows.len() as i64;
        if tx
            .send(Ok(ServerMessage {
                payload: Some(ServerPayload::DatasetBatch(pb::DatasetBatch {
                    run_id: run_id.to_string(),
                    rows: proto_rows,
                    binding_index: ws.binding_index,
                })),
            }))
            .await
            .is_err()
        {
            warn!(run_id = %run_id, "worker disconnected during dataset stream");
            incomplete = true;
            break;
        }
        sent += n;
    }
    if incomplete {
        let _ = tx
            .send(Ok(ServerMessage {
                payload: Some(ServerPayload::Abort(AbortRun {
                    run_id: run_id.to_string(),
                    reason: "dataset streaming incomplete".to_string(),
                })),
            }))
            .await;
        false
    } else {
        info!(run_id = %run_id, rows_sent = sent, "dataset rows streamed to worker");
        true
    }
}

/// Insert one worker's metric batch (windows + loop + if). Unchanged from the
/// previous inline arm; A3b adds run_metrics per-worker keying.
/// open-loop 초·시작 시각이 컨트롤러 시계에서 이만큼(초) 넘게 벗어나면 저장하지 않는다.
const OPEN_LOOP_CLOCK_SKEW_S: u64 = 86_400;
/// 시작 시각은 모든 flush에 실려 오므로 오래 도는 run일수록 과거로 멀어진다 — 과거 쪽만 넉넉히 연다.
const OPEN_LOOP_START_MAX_AGE_MS: i64 = 30 * 86_400_000;
const OPEN_LOOP_START_MAX_AHEAD_MS: i64 = 86_400_000;

/// open-loop 초가 컨트롤러 시계(`now_s`)에서 하루 안인가 — ingest와 계단 감시가 같이 쓴다.
pub fn plausible_second(ts: i64, now_s: i64) -> bool {
    ts.saturating_sub(now_s).unsigned_abs() <= OPEN_LOOP_CLOCK_SKEW_S
}

/// open-loop 시작 시각(ms, 0 아님)이 허용 범위 안인가 — ingest와 계단 감시가 같이 쓴다.
pub fn plausible_start(ms: i64, now_ms: i64) -> bool {
    ms >= now_ms.saturating_sub(OPEN_LOOP_START_MAX_AGE_MS)
        && ms <= now_ms.saturating_add(OPEN_LOOP_START_MAX_AHEAD_MS)
}

/// DB에 쓴 뒤 계단 감시에 배치를 소유권째 넘긴다(복사 0, spec §4.5). 계단 아닌 run의
/// 추가 비용은 `Option` 확인 한 번.
pub(crate) async fn ingest_and_forward(state: &CoordinatorState, batch: pb::MetricBatch) {
    if let Some(m) = ingest_metrics(state, &batch).await {
        m.send(MonitorMsg::Batch(batch));
    }
}

/// 허용 목록에 있는 키만 JSON 객체 글자로 — 워커가 보낸 다른 글자는 저장하지 않는다.
fn sanitize_failure_kinds(m: &std::collections::HashMap<String, u64>) -> String {
    let kept: std::collections::BTreeMap<&str, u64> = m
        .iter()
        .filter(|(k, _)| handicap_engine::is_section_failure_kind(k))
        .map(|(k, v)| (k.as_str(), *v))
        .collect();
    serde_json::to_string(&kept).unwrap_or_else(|_| "{}".to_string())
}

/// 한 번에 저장하는 실패 종류 낱말 수 상한 — 실제 run은 고정 여덟 + `ErrorKind` 낱말 + OS 코드
/// 몇 개라 닿지 않는다. 부하기 입력(`other_os_<n>`이 수만 개)으로 한 창이 커지는 것을 막는다.
const WINDOW_KINDS_MAX_WORDS: usize = 64;

/// 창 실패 종류 맵을 저장하지 못하는 이유 — 고정 낱말만(부하기 글자 없음).
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum WindowKindsReject {
    SumMismatch,
    Overflow,
    TooManyWords,
}

impl WindowKindsReject {
    fn as_str(self) -> &'static str {
        match self {
            Self::SumMismatch => "sum_mismatch",
            Self::Overflow => "overflow",
            Self::TooManyWords => "too_many_words",
        }
    }
}

/// 한 배치에서 이유마다 거른 창 수 — 경고는 배치당 이유마다 한 줄.
#[derive(Default)]
struct WindowRejectTally {
    sum_mismatch: u64,
    overflow: u64,
    too_many_words: u64,
}

impl WindowRejectTally {
    fn note(&mut self, r: WindowKindsReject) {
        match r {
            WindowKindsReject::SumMismatch => self.sum_mismatch += 1,
            WindowKindsReject::Overflow => self.overflow += 1,
            WindowKindsReject::TooManyWords => self.too_many_words += 1,
        }
    }

    fn warn_all(&self, run_id: &str, worker_id: &str) {
        for (reason, count) in [
            (WindowKindsReject::SumMismatch, self.sum_mismatch),
            (WindowKindsReject::Overflow, self.overflow),
            (WindowKindsReject::TooManyWords, self.too_many_words),
        ] {
            if count > 0 {
                warn!(
                    run_id = %run_id,
                    worker_id = %worker_id,
                    reason = reason.as_str(),
                    count,
                    "window failure kinds rejected; storing as unrecorded"
                );
            }
        }
    }
}

/// 한 배치에서 거른 창 칸을 사유(고정 낱말)별로 센다 — 경고는 배치당 사유마다 한 줄, 값 글자 없음.
#[derive(Default)]
struct FieldRejectTally(Vec<(&'static str, u64)>);

impl FieldRejectTally {
    fn note(&mut self, reason: &'static str) {
        match self.0.iter_mut().find(|(r, _)| *r == reason) {
            Some((_, n)) => *n += 1,
            None => self.0.push((reason, 1)),
        }
    }

    fn warn_all(&self, run_id: &str, worker_id: &str, dropped_values: usize) {
        for (reason, count) in &self.0 {
            warn!(
                run_id = %run_id,
                worker_id = %worker_id,
                reason = *reason,
                count,
                "window failure fields rejected; storing as unrecorded"
            );
        }
        if dropped_values > 0 {
            warn!(
                run_id = %run_id,
                worker_id = %worker_id,
                count = dropped_values,
                "failure field values dropped (not in the run snapshot or over its limits)"
            );
        }
    }
}

/// 창 칸을 스냅샷으로 거른 저장 바이트 — 스냅샷이 없으면(칸 없는 run·읽지 못함) 부하기가 실었어도 NULL.
fn window_failure_fields(
    snapshot: Option<&crate::failure_fields::FailureFieldsSnapshot>,
    w: &pb::MetricWindow,
    tally: &mut FieldRejectTally,
) -> Option<Vec<u8>> {
    use crate::failure_fields::{WindowFieldsVerdict, sanitize_window_fields};
    let Some(snap) = snapshot else {
        if w.failure_fields.is_some() {
            tally.note("no_snapshot");
        }
        return None;
    };
    match sanitize_window_fields(snap, &w.step_id, w.error_count, w.failure_fields.as_ref()) {
        WindowFieldsVerdict::Store(b) => Some(b),
        WindowFieldsVerdict::Null => None,
        WindowFieldsVerdict::NullRejected(r) => {
            tally.note(r);
            None
        }
    }
}

/// 본 초 창의 실패 종류 맵을 저장 글자로 — `Err` = 「기록 없음」(NULL).
/// 허용 목록 밖 낱말은 `other`에 더하고(Σ 유지), 0건은 뺀다. 더하기는 `checked_add`(넘치면 Err),
/// 남긴 낱말이 상한을 넘으면(넘는 순간 바로) 또는 Σ ≠ `error_count`이면 Err. 로그는 호출자가 배치 단위로.
fn sanitize_window_kinds(
    m: &std::collections::HashMap<String, u64>,
    error_count: u64,
) -> Result<String, WindowKindsReject> {
    use WindowKindsReject::{Overflow, SumMismatch, TooManyWords};
    let mut kept: std::collections::BTreeMap<&str, u64> = std::collections::BTreeMap::new();
    let mut other: u64 = 0;
    for (k, &v) in m {
        if v == 0 {
            continue;
        }
        if handicap_engine::is_section_failure_kind(k) {
            kept.insert(k.as_str(), v);
            if kept.len() > WINDOW_KINDS_MAX_WORDS {
                return Err(TooManyWords);
            }
        } else {
            other = other.checked_add(v).ok_or(Overflow)?;
        }
    }
    if other > 0 {
        let slot = kept.entry("other").or_insert(0);
        *slot = slot.checked_add(other).ok_or(Overflow)?;
    }
    if kept.len() > WINDOW_KINDS_MAX_WORDS {
        return Err(TooManyWords);
    }
    let mut sum: u64 = 0;
    for v in kept.values() {
        sum = sum.checked_add(*v).ok_or(Overflow)?;
    }
    if sum != error_count {
        return Err(SumMismatch);
    }
    serde_json::to_string(&kept).map_err(|_| SumMismatch)
}

/// 준비 구간 통계 두 필드를 저장한다. 워커 입력은 믿지 않는다 — 모르는 구간 이름의 행은
/// 버리고, 허용 목록 밖 실패 종류 키는 버리고, 말이 안 되는 완료 시각은 0으로 둔다.
/// 로그에는 run·worker id와 고정 문구만 싣는다.
async fn ingest_sections(state: &CoordinatorState, batch: &pb::MetricBatch, now_ms: i64) {
    if !batch.section_step_stats.is_empty() {
        let mut dropped = 0usize;
        let mut rows = Vec::with_capacity(batch.section_step_stats.len());
        for s in &batch.section_step_stats {
            let Some(section) = handicap_engine::Section::from_wire(&s.section) else {
                dropped += 1;
                continue;
            };
            rows.push(crate::store::section::SectionStepRow {
                run_id: batch.run_id.clone(),
                worker_id: batch.worker_id.clone(),
                section: section.as_str().to_string(),
                step_id: s.step_id.clone(),
                count: s.count as i64,
                error_count: s.error_count as i64,
                status_counts: serde_json::to_string(&s.status_counts)
                    .unwrap_or_else(|_| "{}".to_string()),
                failure_kinds: sanitize_failure_kinds(&s.failure_kinds),
                hdr_histogram: s.hdr_histogram.clone(),
            });
        }
        if dropped > 0 {
            warn!(
                run_id = %batch.run_id,
                worker_id = %batch.worker_id,
                dropped,
                "dropping section step stats with unknown section"
            );
        }
        if let Err(e) = crate::store::section::insert_section_step_batch(&state.db, &rows).await {
            warn!(run_id = %batch.run_id, error = %e, "section step metrics insert failed");
        }
    }
    if !batch.section_outcomes.is_empty() {
        let mut dropped = 0usize;
        let mut zeroed = 0usize;
        let mut rows = Vec::with_capacity(batch.section_outcomes.len());
        for o in &batch.section_outcomes {
            let Some(section) = handicap_engine::Section::from_wire(&o.section) else {
                dropped += 1;
                continue;
            };
            let last_done_ms = if o.last_done_ms > 0 && plausible_start(o.last_done_ms, now_ms) {
                o.last_done_ms
            } else {
                if o.last_done_ms != 0 {
                    zeroed += 1;
                }
                0
            };
            rows.push(crate::store::section::SectionOutcomeRow {
                run_id: batch.run_id.clone(),
                worker_id: batch.worker_id.clone(),
                section: section.as_str().to_string(),
                ok: o.ok as i64,
                failed: o.failed as i64,
                interrupted: o.interrupted as i64,
                last_done_ms,
            });
        }
        if dropped > 0 {
            warn!(
                run_id = %batch.run_id,
                worker_id = %batch.worker_id,
                dropped,
                "dropping section outcomes with unknown section"
            );
        }
        if zeroed > 0 {
            warn!(
                run_id = %batch.run_id,
                worker_id = %batch.worker_id,
                zeroed,
                "zeroing section last_done_ms far from controller clock"
            );
        }
        if let Err(e) = crate::store::section::insert_section_outcome_batch(&state.db, &rows).await
        {
            warn!(run_id = %batch.run_id, error = %e, "section outcome metrics insert failed");
        }
    }
}

/// 메모리 표를 떠난 run의 기준을 DB 행에서 읽는다. `Ok(None)` = run 행 없음.
async fn stored_basis(db: &Db, run_id: &str) -> sqlx::Result<Option<LatencyBasis>> {
    Ok(runs::get(db, run_id)
        .await?
        .map(|row| LatencyBasis::of(&row.profile)))
}

/// 메모리 표에 없는 run에 온, 본문까지 칸 없는 창이 든 묶음을 버릴지. 본문까지 run이면 버리고,
/// 기준을 읽지 못했으면(`Err`) 기준을 모르므로 버린다. run 행이 없으면(`Ok(None)`) 헤더까지로 본다.
fn drop_late_batch_without_body<E>(stored: &Result<Option<LatencyBasis>, E>) -> bool {
    match stored {
        Ok(Some(basis)) => *basis == LatencyBasis::Body,
        Ok(None) => false,
        Err(_) => true,
    }
}

/// 반환 = 이 run의 계단 감시 송신자(있으면) — 이미 잡는 잠금 블록에서 꺼낸다(추가 잠금 0).
async fn ingest_metrics(
    state: &CoordinatorState,
    batch: &pb::MetricBatch,
) -> Option<MonitorHandle> {
    // A window without a body histogram comes from an older worker: a `Body`-basis run
    // stores nothing from that batch (and fails, if still active).
    // ~1-2 batches/sec/worker, so the per-batch runs lock is not contention.
    let missing_body = batch.windows.iter().any(|w| w.body_hdr_histogram.is_none());
    let (monitor, live_basis, member, live_snapshot) = {
        let g = state.runs.lock().await;
        match g.get(&batch.run_id) {
            Some(rw) => {
                let basis = LatencyBasis::from_wire(rw.base.profile.latency_basis);
                let member = rw.workers.contains_key(&batch.worker_id);
                let snap = rw.base.failure_fields.clone();
                if missing_body && basis == LatencyBasis::Body {
                    (None, Some(basis), member, snap)
                } else {
                    // First batch from this run's workers = the engine flusher produced
                    // output = not hung at startup. Cancel first_load (idempotent — no-op
                    // after the first).
                    rw.first_load.cancel();
                    (rw.monitor.clone(), Some(basis), member, snap)
                }
            }
            None => (None, None, false, None),
        }
    };
    if missing_body {
        match live_basis {
            Some(LatencyBasis::Body) => {
                // run을 실패시키는 것은 이 run에 등록한 부하기의 묶음뿐이다.
                if member {
                    let msg = old_worker_message(std::slice::from_ref(&batch.worker_id));
                    state.fail_run_hung(&batch.run_id, &msg, &msg).await;
                } else {
                    warn!(
                        run_id = %batch.run_id,
                        worker_id = ?batch.worker_id,
                        "dropping batch without body histograms from a worker not registered on this run"
                    );
                }
                return None;
            }
            Some(LatencyBasis::Header) => {}
            None => {
                let stored = stored_basis(&state.db, &batch.run_id).await;
                if let Err(e) = &stored {
                    warn!(run_id = %batch.run_id, error = %e, "run read failed while checking latency basis; dropping batch without body histograms");
                }
                if drop_late_batch_without_body(&stored) {
                    return None;
                }
            }
        }
    }
    let mut reject_tally = WindowRejectTally::default();
    let mut field_tally = FieldRejectTally::default();
    // 실패 응답 칸: 부하기가 칸을 실었을 때만 스냅샷을 찾는다(메모리 표 → 없으면 DB 한 번).
    let sent_fields = batch.windows.iter().any(|w| w.failure_fields.is_some())
        || !batch.failure_field_values.is_empty();
    // 실패 응답 칸(창 칸·사전 항목)은 그 run의 구성원이 보낸 것만 받는다 — 메모리 표의 run은
    // `rw.workers`, 떠난 run은 `run_workers` 줄로(상태 메시지와 같은 확인). 다른 창 칸은 그대로 둔다.
    let fields_member = if !sent_fields {
        false
    } else if live_basis.is_some() {
        member
    } else {
        match crate::store::worker_health::member_host_missing(
            &state.db,
            &batch.run_id,
            &batch.worker_id,
        )
        .await
        {
            Ok(row) => row.is_some(),
            Err(e) => {
                warn!(run_id = %batch.run_id, error = %e, "run member lookup failed; storing without failure fields");
                false
            }
        }
    };
    if sent_fields && !fields_member {
        warn!(
            run_id = %batch.run_id,
            worker_id = %batch.worker_id,
            cells = batch.windows.iter().filter(|w| w.failure_fields.is_some()).count(),
            values = batch.failure_field_values.len(),
            "dropping failure fields from a worker not registered on this run"
        );
    }
    let snapshot: Option<Arc<crate::failure_fields::FailureFieldsSnapshot>> = if !fields_member {
        None
    } else if live_basis.is_some() {
        live_snapshot
    } else {
        match crate::store::metrics::stored_failure_fields_snapshot(&state.db, &batch.run_id).await
        {
            Ok(text) => text
                .and_then(|t| crate::failure_fields::FailureFieldsSnapshot::from_json(&t))
                .map(Arc::new),
            Err(e) => {
                warn!(run_id = %batch.run_id, error = %e, "failure fields snapshot read failed; storing without failure fields");
                None
            }
        }
    };
    let rows: Vec<crate::store::metrics::MetricRow> = batch
        .windows
        .iter()
        .map(|w| {
            let status_json =
                serde_json::to_string(&w.status_counts).unwrap_or_else(|_| "{}".to_string());
            crate::store::metrics::MetricRow {
                failure_fields: if fields_member {
                    window_failure_fields(snapshot.as_deref(), w, &mut field_tally)
                } else {
                    None
                },
                run_id: batch.run_id.clone(),
                ts_second: w.ts_second,
                step_id: w.step_id.clone(),
                worker_id: batch.worker_id.clone(), // A3b: per-worker keying
                count: w.count as i64,
                error_count: w.error_count as i64,
                hdr_histogram: w.hdr_histogram.clone(),
                status_counts: status_json,
                failed_hdr_histogram: w.failed_hdr_histogram.clone(),
                failure_kinds: w.failure_kinds.as_ref().and_then(|f| {
                    match sanitize_window_kinds(&f.kinds, w.error_count) {
                        Ok(text) => Some(text),
                        Err(r) => {
                            reject_tally.note(r);
                            None
                        }
                    }
                }),
            }
        })
        .collect();
    reject_tally.warn_all(&batch.run_id, &batch.worker_id);
    let (value_rows, dropped_values) = match snapshot.as_deref() {
        Some(snap) => crate::failure_fields::sanitize_values(
            snap,
            &batch.run_id,
            &batch.worker_id,
            &batch.failure_field_values,
        ),
        // 구성원이 아니면 위에서 한 줄로 알렸다.
        None if !fields_member => (Vec::new(), 0),
        None => (Vec::new(), batch.failure_field_values.len()),
    };
    field_tally.warn_all(&batch.run_id, &batch.worker_id, dropped_values);
    let body_rows: Vec<crate::store::metrics::BodyMetricRow> = batch
        .windows
        .iter()
        .filter_map(|w| {
            w.body_hdr_histogram
                .as_ref()
                .map(|h| crate::store::metrics::BodyMetricRow {
                    run_id: batch.run_id.clone(),
                    ts_second: w.ts_second,
                    step_id: w.step_id.clone(),
                    worker_id: batch.worker_id.clone(),
                    hdr_histogram: h.clone(),
                    failed_hdr_histogram: w.body_failed_hdr_histogram.clone(),
                })
        })
        .collect();
    if let Err(e) =
        crate::store::metrics::insert_batch_with_fields(&state.db, &rows, &body_rows, &value_rows)
            .await
    {
        warn!(run_id = %batch.run_id, error = %e, "failed to insert metric batch");
        // 「그 초까지 다 보냈다」는 신호를 더는 믿을 수 없다 → 이 run은 지금 방식으로.
        state
            .note_write_failed(&batch.run_id, &batch.worker_id)
            .await;
    }
    // 계단 리포트는 이 시각들로 계단 구간을 잡는다. 시계에서 하루 넘게 벗어난 값은
    // 부하기 시계 고장·조작으로 보고 버린다(리포트 산술도 포화로 막지만 행 자체를 남기지 않는다).
    let now_s = crate::store::now_ms().div_euclid(1000);
    let plausible_s = |ts: i64| plausible_second(ts, now_s);
    if !batch.open_loop_seconds.is_empty() {
        let implausible = batch
            .open_loop_seconds
            .iter()
            .filter(|s| !plausible_s(s.ts_second))
            .count();
        if implausible > 0 {
            warn!(
                run_id = %batch.run_id,
                worker_id = %batch.worker_id,
                implausible,
                "dropping open-loop seconds far from controller clock"
            );
        }
        let secs: Vec<(i64, i64, i64, i64)> = batch
            .open_loop_seconds
            .iter()
            .filter(|s| plausible_s(s.ts_second))
            .map(|s| {
                (
                    s.ts_second,
                    s.launched as i64,
                    s.completed as i64,
                    s.dropped as i64,
                )
            })
            .collect();
        if let Err(e) = crate::store::open_loop::insert_open_loop_seconds(
            &state.db,
            &batch.run_id,
            &batch.worker_id,
            &secs,
        )
        .await
        {
            warn!(run_id = %batch.run_id, error = %e, "failed to insert open-loop seconds");
        }
    }
    let now_ms = crate::store::now_ms();
    let start_plausible = plausible_start(batch.open_loop_started_at_ms, now_ms);
    if batch.open_loop_started_at_ms > 0 && !start_plausible {
        warn!(
            run_id = %batch.run_id,
            worker_id = %batch.worker_id,
            started_at_ms = batch.open_loop_started_at_ms,
            "dropping worker start time far from controller clock"
        );
    } else if batch.open_loop_started_at_ms > 0 {
        if let Err(e) = crate::store::open_loop::insert_worker_start(
            &state.db,
            &batch.run_id,
            &batch.worker_id,
            batch.open_loop_started_at_ms,
        )
        .await
        {
            warn!(run_id = %batch.run_id, error = %e, "failed to insert worker start");
        }
    }
    let loop_rows: Vec<crate::store::metrics::LoopMetricRow> = batch
        .loop_stats
        .iter()
        .map(|ls| crate::store::metrics::LoopMetricRow {
            run_id: batch.run_id.clone(),
            step_id: ls.step_id.clone(),
            loop_index: ls.loop_index as i64,
            count: ls.count as i64,
            error_count: ls.error_count as i64,
        })
        .collect();
    if !loop_rows.is_empty() {
        if let Err(e) = crate::store::metrics::insert_loop_batch(&state.db, &loop_rows).await {
            warn!(run_id = %batch.run_id, error = %e, "failed to insert loop metrics");
        }
    }
    let branch_rows: Vec<crate::store::metrics::IfBranchRow> = batch
        .branch_stats
        .iter()
        .map(|bs| crate::store::metrics::IfBranchRow {
            run_id: batch.run_id.clone(),
            step_id: bs.step_id.clone(),
            branch: bs.branch.clone(),
            count: bs.count as i64,
        })
        .collect();
    if !branch_rows.is_empty() {
        if let Err(e) = crate::store::metrics::insert_if_branch_batch(&state.db, &branch_rows).await
        {
            warn!(run_id = %batch.run_id, error = %e, "failed to insert if-branch metrics");
        }
    }
    let ek_rows: Vec<crate::store::metrics::ErrorKindRow> = batch
        .error_kind_stats
        .iter()
        .map(|s| crate::store::metrics::ErrorKindRow {
            run_id: batch.run_id.clone(),
            step_id: s.step_id.clone(),
            kind: s.kind.clone(),
            count: s.count as i64,
        })
        .collect();
    if !ek_rows.is_empty() {
        if let Err(e) = crate::store::metrics::insert_error_kind_batch(&state.db, &ek_rows).await {
            warn!(run_id = %batch.run_id, error = %e, "error_kind metrics insert failed");
        }
    }
    // 조건 반복 진입 종료(loop-while-report). 워커 입력은 믿지 않는다 — 칸은 1..=21로 누르고
    // 모르는 outcome은 버린다(loop당 행 수가 최대 63으로 묶인다).
    let loop_exit_rows: Vec<crate::store::metrics::LoopExitRow> = batch
        .loop_exit_stats
        .iter()
        .filter(|s| s.outcome <= 2)
        .map(|s| crate::store::metrics::LoopExitRow {
            run_id: batch.run_id.clone(),
            step_id: s.step_id.clone(),
            pass_bucket: i64::from(
                s.pass_bucket
                    .clamp(1, handicap_engine::LOOP_EXIT_PASS_CAP + 1),
            ),
            outcome: i64::from(s.outcome),
            count: s.count as i64,
            pass_sum: s.pass_sum as i64,
        })
        .collect();
    if !loop_exit_rows.is_empty() {
        if let Err(e) =
            crate::store::metrics::insert_loop_exit_batch(&state.db, &loop_exit_rows).await
        {
            warn!(run_id = %batch.run_id, error = %e, "loop_exit metrics insert failed");
        }
    }
    ingest_sections(state, batch, now_ms).await;
    let group_rows: Vec<crate::store::metrics::GroupMetricRow> = batch
        .group_stats
        .iter()
        .map(|gs| crate::store::metrics::GroupMetricRow {
            run_id: batch.run_id.clone(),
            step_id: gs.step_id.clone(),
            branch: gs.branch.clone(),
            hdr_histogram: gs.hdr_histogram.clone(),
            count: gs.count as i64,
        })
        .collect();
    if !group_rows.is_empty() {
        if let Err(e) = crate::store::metrics::insert_group_batch(&state.db, &group_rows).await {
            warn!(run_id = %batch.run_id, error = %e, "failed to insert group metrics");
        }
    }
    let phase_rows: Vec<crate::store::metrics::PhaseMetricRow> = batch
        .phase_stats
        .iter()
        .map(|ps| crate::store::metrics::PhaseMetricRow {
            run_id: batch.run_id.clone(),
            step_id: ps.step_id.clone(),
            phase: ps.phase.clone(),
            hdr_histogram: ps.hdr_histogram.clone(),
            count: ps.count as i64,
        })
        .collect();
    if !phase_rows.is_empty() {
        if let Err(e) = crate::store::metrics::insert_phase_batch(&state.db, &phase_rows).await {
            warn!(run_id = %batch.run_id, error = %e, "failed to insert phase metrics");
        }
    }
    let active_vu_rows: Vec<crate::store::metrics::ActiveVuRow> = batch
        .active_vu_samples
        .iter()
        .map(|s| crate::store::metrics::ActiveVuRow {
            run_id: batch.run_id.clone(),
            ts_second: s.ts_second,
            desired: s.desired as i64,
            actual: s.actual as i64,
            worker_id: batch.worker_id.clone(), // L5: per-worker keying (run_metrics:1229 동형)
        })
        .collect();
    if !active_vu_rows.is_empty() {
        if let Err(e) =
            crate::store::metrics::insert_active_vu_batch(&state.db, &active_vu_rows).await
        {
            warn!(run_id = %batch.run_id, error = %e, "failed to insert active-vu metrics");
        }
    }
    if batch.dropped > 0 {
        if let Err(e) = sqlx::query("UPDATE runs SET dropped = dropped + ? WHERE id = ?")
            .bind(batch.dropped as i64)
            .bind(&batch.run_id)
            .execute(&state.db)
            .await
        {
            warn!(run_id = %batch.run_id, error = %e, "failed to update dropped");
        }
    }
    monitor
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::runs::{self, RunStatus};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    /// Sub-second grace for the A/B liveness tests (real timer — never `pause()`,
    /// the watchdog does a `mark_failed_if_active` DB write on fire and pausing
    /// time blows up sqlx `acquire_timeout` as PoolTimedOut).
    const TINY: Duration = Duration::from_millis(120);
    /// "Effectively never" grace — healthy/legacy enqueue sites use `LONG, LONG`
    /// so the startup-A / backstop-B phases never trip (byte-identical behavior).
    const LONG: Duration = Duration::from_secs(3600);

    fn metric_batch(run_id: &str) -> pb::MetricBatch {
        pb::MetricBatch {
            run_id: run_id.to_string(),
            worker_id: "w0".to_string(),
            ..Default::default()
        }
    }

    struct CountingDispatcher {
        cleanups: Arc<AtomicUsize>,
    }
    #[async_trait::async_trait]
    impl crate::dispatcher::WorkerDispatcher for CountingDispatcher {
        async fn dispatch(&self, _run_id: &str, _worker_count: u32) -> anyhow::Result<()> {
            Ok(())
        }
        async fn cleanup(&self, _run_id: &str) -> anyhow::Result<()> {
            self.cleanups.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    }

    #[tokio::test]
    async fn finalize_completed_calls_dispatcher_cleanup() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        let cleanups = Arc::new(AtomicUsize::new(0));
        coord.set_dispatcher(Arc::new(CountingDispatcher {
            cleanups: cleanups.clone(),
        }));
        coord
            .enqueue(run_id.clone(), base_assignment(), 1, 4, None, LONG, LONG)
            .await;
        let (tx0, _r0) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        coord
            .record_phase(&run_id, "w0", pb::run_status::Phase::Completed as i32, "")
            .await;
        assert_eq!(
            cleanups.load(Ordering::SeqCst),
            1,
            "run completion must trigger dispatcher cleanup exactly once"
        );
    }

    #[tokio::test]
    async fn finalize_aborted_calls_dispatcher_cleanup() {
        // The Aborted finalize arm wires cleanup too (a worker reporting
        // Phase::Aborted is how user-abort closes — see abort()'s doc).
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        let cleanups = Arc::new(AtomicUsize::new(0));
        coord.set_dispatcher(Arc::new(CountingDispatcher {
            cleanups: cleanups.clone(),
        }));
        coord
            .enqueue(run_id.clone(), base_assignment(), 1, 4, None, LONG, LONG)
            .await;
        let (tx0, _r0) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        coord
            .record_phase(&run_id, "w0", pb::run_status::Phase::Aborted as i32, "")
            .await;
        assert_eq!(
            cleanups.load(Ordering::SeqCst),
            1,
            "aborted run must trigger dispatcher cleanup"
        );
    }

    #[tokio::test]
    async fn finalize_failed_calls_dispatcher_cleanup() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        let cleanups = Arc::new(AtomicUsize::new(0));
        coord.set_dispatcher(Arc::new(CountingDispatcher {
            cleanups: cleanups.clone(),
        }));
        coord
            .enqueue(run_id.clone(), base_assignment(), 2, 4, None, LONG, LONG)
            .await;
        let (tx0, _r0) = fake_tx();
        let (tx1, _r1) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        coord.register(&run_id, "w1", tx1).await;
        coord
            .record_phase(
                &run_id,
                "w0",
                pb::run_status::Phase::Failed as i32,
                "engine error",
            )
            .await;
        assert_eq!(
            cleanups.load(Ordering::SeqCst),
            1,
            "fail-fast must trigger dispatcher cleanup"
        );
    }

    #[tokio::test]
    async fn finalize_without_dispatcher_is_noop() {
        // Unit/e2e paths never call set_dispatcher → cleanup_dispatcher is a no-op
        // (handle unset). Guards against a panic/unwrap on the OnceLock.
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        coord
            .enqueue(run_id.clone(), base_assignment(), 1, 4, None, LONG, LONG)
            .await;
        let (tx0, _r0) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        coord
            .record_phase(&run_id, "w0", pb::run_status::Phase::Completed as i32, "")
            .await;
        assert_eq!(
            runs::get(&db, &run_id).await.unwrap().unwrap().status,
            RunStatus::Completed
        );
    }

    /// criteria가 있는 run을 seed(메트릭 없음 → 오류율 0 <= 1.0 → verdict passed=true).
    /// 요청 0건이어도 결과 행이 생기는 기준(오류율). 새 run은 응답 시간 판정 규칙 2라
    /// 요청이 없으면 시간 기준 행을 만들지 않는다(R10) — 시간 기준만 두면 판정 자체가 없다.
    async fn seed_run_with_criteria(db: &Db) -> String {
        seed_run_criteria(
            db,
            runs::Criteria {
                max_error_rate: Some(1.0),
                ..Default::default()
            },
        )
        .await
    }

    async fn seed_run_criteria(db: &Db, criteria: runs::Criteria) -> String {
        let scenario_yaml = "version: 1\nname: t\nsteps: []\n";
        let sc: handicap_engine::Scenario = serde_yaml::from_str(scenario_yaml).unwrap();
        let scenario = crate::store::scenarios::insert(db, &sc, scenario_yaml)
            .await
            .unwrap();
        let profile = runs::Profile {
            vus: 4,
            ramp_up_seconds: 0,
            duration_seconds: 1,
            loop_breakdown_cap: 256,
            http_timeout_seconds: 30,
            data_binding: None,
            data_bindings: vec![],
            criteria: Some(criteria),
            think_time: None,
            think_seed: None,
            target_rps: None,
            max_in_flight: None,
            stages: None,
            measure_phases: false,
            vu_stages: None,
            ramp_down: None,
            graceful_ramp_down_seconds: None,
            connect_timeout_seconds: None,
            worker_count: None,
            apply_scenario_think_time: true,
            stair: None,
            steady: None,
            jennifer: None,
            latency_basis: None,
            setup_share: None,
            request_mix: None,
            connection_mode: None,
        };
        runs::insert(
            db,
            &scenario.id,
            scenario_yaml,
            &profile,
            &serde_json::json!({}),
            None,
        )
        .await
        .unwrap()
        .id
    }

    #[tokio::test]
    async fn finalize_completed_persists_verdict_for_criteria_run() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run_with_criteria(&db).await;
        let coord = CoordinatorState::new(db.clone());
        coord
            .enqueue(run_id.clone(), base_assignment(), 1, 4, None, LONG, LONG)
            .await;
        let (tx0, _r0) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        coord
            .record_phase(&run_id, "w0", pb::run_status::Phase::Completed as i32, "")
            .await;
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Completed);
        let v = row.verdict.expect("verdict persisted at finalize");
        assert!(v.passed, "no metrics → error_rate 0 <= 1.0 → passed");
        assert_eq!(v.criteria.len(), 1);
    }

    #[tokio::test]
    async fn finalize_completed_time_only_criteria_zero_requests_leaves_verdict_null() {
        // R10: 규칙 2 run(새 run)에서 요청 0건 + 시간 기준만 → 판정·배지 없음.
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run_criteria(
            &db,
            runs::Criteria {
                max_p95_ms: Some(1_000),
                ..Default::default()
            },
        )
        .await;
        let coord = CoordinatorState::new(db.clone());
        coord
            .enqueue(run_id.clone(), base_assignment(), 1, 4, None, LONG, LONG)
            .await;
        let (tx0, _r0) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        coord
            .record_phase(&run_id, "w0", pb::run_status::Phase::Completed as i32, "")
            .await;
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Completed);
        assert!(
            row.verdict.is_none(),
            "시간 기준만 + 요청 0건 → verdict NULL"
        );
    }

    #[tokio::test]
    async fn finalize_completed_no_criteria_leaves_verdict_null() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await; // criteria: None
        let coord = CoordinatorState::new(db.clone());
        coord
            .enqueue(run_id.clone(), base_assignment(), 1, 4, None, LONG, LONG)
            .await;
        let (tx0, _r0) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        coord
            .record_phase(&run_id, "w0", pb::run_status::Phase::Completed as i32, "")
            .await;
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Completed);
        assert!(row.verdict.is_none(), "no criteria → verdict NULL");
    }

    #[tokio::test]
    async fn finalize_failed_does_not_persist_verdict() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run_with_criteria(&db).await;
        let coord = CoordinatorState::new(db.clone());
        coord
            .enqueue(run_id.clone(), base_assignment(), 1, 4, None, LONG, LONG)
            .await;
        let (tx0, _r0) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        coord
            .record_phase(
                &run_id,
                "w0",
                pb::run_status::Phase::Failed as i32,
                "engine error",
            )
            .await;
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Failed);
        assert!(row.verdict.is_none(), "Failed run never gets a verdict");
    }

    /// 앞 15초는 느리고(p95 500 ms) 뒤 25초는 빠른(20 ms) 메트릭을 가진 완료 run의 영속 verdict.
    async fn persisted_verdict_for_ramp_run(steady: Option<crate::steady::SteadyConfig>) -> bool {
        const T0_MS: i64 = 1_700_000_000_000;
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let scenario_yaml = "version: 1\nname: t\nsteps: []\n";
        let sc: handicap_engine::Scenario = serde_yaml::from_str(scenario_yaml).unwrap();
        let scenario = crate::store::scenarios::insert(&db, &sc, scenario_yaml)
            .await
            .unwrap();
        let profile = runs::Profile {
            vus: 4,
            ramp_up_seconds: 10,
            duration_seconds: 40,
            loop_breakdown_cap: 256,
            http_timeout_seconds: 30,
            data_binding: None,
            data_bindings: vec![],
            criteria: Some(runs::Criteria {
                max_p95_ms: Some(100),
                ..Default::default()
            }),
            think_time: None,
            think_seed: None,
            target_rps: None,
            max_in_flight: None,
            stages: None,
            measure_phases: false,
            vu_stages: None,
            ramp_down: None,
            graceful_ramp_down_seconds: None,
            connect_timeout_seconds: None,
            worker_count: None,
            apply_scenario_think_time: true,
            stair: None,
            steady,
            jennifer: None,
            latency_basis: None,
            setup_share: None,
            request_mix: None,
            connection_mode: None,
        };
        let run_id = runs::insert(
            &db,
            &scenario.id,
            scenario_yaml,
            &profile,
            &serde_json::json!({}),
            None,
        )
        .await
        .unwrap()
        .id;
        crate::store::open_loop::insert_worker_start(&db, &run_id, "w0", T0_MS)
            .await
            .unwrap();
        let rows: Vec<crate::store::metrics::MetricRow> = (0..40)
            .map(|o| {
                let slow = o < 15;
                crate::store::metrics::MetricRow {
                    failure_fields: None,
                    failure_kinds: None,
                    failed_hdr_histogram: None,
                    run_id: run_id.clone(),
                    ts_second: T0_MS / 1000 + o,
                    step_id: "s".to_string(),
                    worker_id: "w0".to_string(),
                    count: if slow { 2 } else { 10 },
                    error_count: 0,
                    hdr_histogram: hdr_bytes(if slow { 500_000 } else { 20_000 }),
                    status_counts: r#"{"200":1}"#.to_string(),
                }
            })
            .collect();
        crate::store::metrics::insert_batch(&db, &rows)
            .await
            .unwrap();
        let coord = CoordinatorState::new(db.clone());
        coord
            .enqueue(run_id.clone(), base_assignment(), 1, 4, None, LONG, LONG)
            .await;
        let (tx0, _r0) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        coord
            .record_phase(&run_id, "w0", pb::run_status::Phase::Completed as i32, "")
            .await;
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Completed);
        row.verdict.expect("verdict persisted").passed
    }

    #[tokio::test]
    async fn persisted_verdict_follows_default_basis() {
        let cfg = crate::steady::SteadyConfig {
            ramp_seconds: 10,
            hold_seconds: 30,
            discard_seconds: 5,
            target: None,
        };
        assert!(
            persisted_verdict_for_ramp_run(Some(cfg)).await,
            "유지 구간(20 ms)만 보면 p95 100 ms 기준 합격"
        );
        assert!(
            !persisted_verdict_for_ramp_run(None).await,
            "steady 없는 같은 메트릭은 전체(500 ms)로 불합격"
        );
    }

    /// 통과한 요청 40 ms, 즉시 실패 2 ms가 60%인 나눌 수 있는 run — `max_p50_ms: 10` 기준의 영속 판정.
    #[tokio::test]
    async fn persisted_verdict_uses_passed_sample() {
        use hdrhistogram::serialization::{Serializer, V2Serializer};
        let blob = |values: &[u64]| {
            let mut h = crate::report::fresh_hist();
            for v in values {
                h.record(*v).unwrap();
            }
            let mut b = Vec::new();
            V2Serializer::new().serialize(&h, &mut b).unwrap();
            b
        };
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let scenario_yaml = "version: 1\nname: t\nsteps: []\n";
        let sc: handicap_engine::Scenario = serde_yaml::from_str(scenario_yaml).unwrap();
        let scenario = crate::store::scenarios::insert(&db, &sc, scenario_yaml)
            .await
            .unwrap();
        let profile = runs::Profile {
            vus: 4,
            ramp_up_seconds: 0,
            duration_seconds: 3,
            loop_breakdown_cap: 256,
            http_timeout_seconds: 30,
            data_binding: None,
            data_bindings: vec![],
            criteria: Some(runs::Criteria {
                max_p50_ms: Some(10),
                ..Default::default()
            }),
            think_time: None,
            think_seed: None,
            target_rps: None,
            max_in_flight: None,
            stages: None,
            measure_phases: false,
            vu_stages: None,
            ramp_down: None,
            graceful_ramp_down_seconds: None,
            connect_timeout_seconds: None,
            worker_count: None,
            apply_scenario_think_time: true,
            stair: None,
            steady: None,
            jennifer: None,
            latency_basis: None,
            setup_share: None,
            request_mix: None,
            connection_mode: None,
        };
        let run_id = runs::insert(
            &db,
            &scenario.id,
            scenario_yaml,
            &profile,
            &serde_json::json!({}),
            None,
        )
        .await
        .unwrap()
        .id;
        let rows: Vec<crate::store::metrics::MetricRow> = (0..3)
            .map(|o| crate::store::metrics::MetricRow {
                failure_fields: None,
                failure_kinds: None,
                run_id: run_id.clone(),
                ts_second: 1_700_000_000 + o,
                step_id: "s".to_string(),
                worker_id: "w0".to_string(),
                count: 5,
                error_count: 3,
                hdr_histogram: blob(&[40_000, 40_000, 2_000, 2_000, 2_000]),
                status_counts: r#"{"200":5}"#.to_string(),
                failed_hdr_histogram: Some(blob(&[2_000, 2_000, 2_000])),
            })
            .collect();
        crate::store::metrics::insert_batch(&db, &rows)
            .await
            .unwrap();
        let coord = CoordinatorState::new(db.clone());
        coord
            .enqueue(run_id.clone(), base_assignment(), 1, 4, None, LONG, LONG)
            .await;
        let (tx0, _r0) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        coord
            .record_phase(&run_id, "w0", pb::run_status::Phase::Completed as i32, "")
            .await;
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Completed);
        assert!(
            !row.verdict.expect("verdict persisted").passed,
            "통과 표본 p50 40 ms > 10 ms (모든 요청 표본이면 2 ms라 통과)"
        );
    }

    pub(in crate::grpc::coordinator) fn base_assignment() -> PendingAssignment {
        PendingAssignment {
            scenario_yaml: "version: 1\nname: t\nsteps: []\n".to_string(),
            profile: pb::Profile {
                vus: 4,
                ramp_up_seconds: 0,
                duration_seconds: 1,
                loop_breakdown_cap: 0,
                http_timeout_seconds: 30,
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
            },
            env: HashMap::new(),
            data_bindings: vec![],
            stair: None,
            setup_bundles: None,
            checks_body: false,
            decodes_charset: false,
            failure_fields: None,
            has_mix: false,
        }
    }

    // helper to insert a run row so set_status has a target.
    async fn seed_run(db: &Db) -> String {
        let scenario_yaml = "version: 1\nname: t\nsteps: []\n";
        let sc: handicap_engine::Scenario = serde_yaml::from_str(scenario_yaml).unwrap();
        let scenario = crate::store::scenarios::insert(db, &sc, scenario_yaml)
            .await
            .unwrap();
        let profile = runs::Profile {
            vus: 4,
            ramp_up_seconds: 0,
            duration_seconds: 1,
            loop_breakdown_cap: 256,
            http_timeout_seconds: 30,
            data_binding: None,
            data_bindings: vec![],
            criteria: None,
            think_time: None,
            think_seed: None,
            target_rps: None,
            max_in_flight: None,
            stages: None,
            measure_phases: false,
            vu_stages: None,
            ramp_down: None,
            graceful_ramp_down_seconds: None,
            connect_timeout_seconds: None,
            worker_count: None,
            apply_scenario_think_time: true,
            stair: None,
            steady: None,
            jennifer: None,
            latency_basis: None,
            setup_share: None,
            request_mix: None,
            connection_mode: None,
        };
        let row = runs::insert(
            db,
            &scenario.id,
            scenario_yaml,
            &profile,
            &serde_json::json!({}),
            None,
        )
        .await
        .unwrap();
        row.id
    }

    fn fake_tx() -> (
        WorkerTx,
        tokio::sync::mpsc::Receiver<Result<ServerMessage, Status>>,
    ) {
        tokio::sync::mpsc::channel(8)
    }

    #[test]
    fn split_open_loop_profile_sums_exact_and_byte_identical_at_n1() {
        use handicap_proto::v1::{Profile as PbProfile, Stage as PbStage};
        let base = PbProfile {
            target_rps: Some(10),
            max_in_flight: Some(7),
            stages: vec![PbStage {
                target: 10,
                duration_seconds: 5,
            }],
            ..Default::default()
        };

        // N=2: shard_split(7,2,0)=(0,4),(1)=(4,3) → slots 4+3=7; rps 5+5=10
        let mut w0 = base.clone();
        reduce_pool_profile(&mut w0, 0, 2, 4, None);
        let mut w1 = base.clone();
        reduce_pool_profile(&mut w1, 1, 2, 3, None);
        assert_eq!(w0.target_rps.unwrap() + w1.target_rps.unwrap(), 10);
        assert_eq!(w0.max_in_flight.unwrap(), 4);
        assert_eq!(w1.max_in_flight.unwrap(), 3);
        assert_eq!(w0.stages[0].target + w1.stages[0].target, 10);

        // N=1: byte-identical (shard_count=1 → unchanged)
        let mut solo = base.clone();
        reduce_pool_profile(&mut solo, 0, 1, 7, None);
        assert_eq!(solo, base);

        // closed-loop (not open-loop) profile is untouched (defensive)
        let closed = PbProfile {
            vus: 100,
            ..Default::default()
        };
        let mut c = closed.clone();
        reduce_pool_profile(&mut c, 0, 2, 50, None);
        assert_eq!(c, closed);
    }

    #[test]
    fn split_curve_only_open_loop_splits_each_stage() {
        use handicap_proto::v1::{Profile as PbProfile, Stage as PbStage};
        // Curve-only open-loop (target_rps=None, stages present) — exercises the
        // `!stages.is_empty()` disjunct of the helper's open-loop guard. If that
        // disjunct ever regressed to `target_rps.is_some()` only, curve-only
        // multi-worker runs would silently NOT split → N× load (ADR-0032).
        let base = PbProfile {
            target_rps: None,
            max_in_flight: Some(7),
            stages: vec![
                PbStage {
                    target: 10,
                    duration_seconds: 5,
                },
                PbStage {
                    target: 7,
                    duration_seconds: 3,
                },
            ],
            ..Default::default()
        };

        // N=2: shard_split(7,2,*) → slots 4/3; each stage split: 10→5/5, 7→4/3.
        let mut w0 = base.clone();
        reduce_pool_profile(&mut w0, 0, 2, 4, None);
        let mut w1 = base.clone();
        reduce_pool_profile(&mut w1, 1, 2, 3, None);
        assert!(w0.target_rps.is_none() && w1.target_rps.is_none()); // stays curve-only
        assert_eq!(w0.max_in_flight.unwrap(), 4);
        assert_eq!(w1.max_in_flight.unwrap(), 3);
        assert_eq!(w0.stages[0].target + w1.stages[0].target, 10);
        assert_eq!(w0.stages[1].target + w1.stages[1].target, 7);
        // durations unchanged
        assert_eq!(w0.stages[0].duration_seconds, 5);
        assert_eq!(w0.stages[1].duration_seconds, 3);

        // N=1: byte-identical
        let mut solo = base.clone();
        reduce_pool_profile(&mut solo, 0, 1, 7, None);
        assert_eq!(solo, base);
    }

    #[tokio::test]
    async fn register_assigns_distinct_shards_and_resends_on_reregister() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db);
        coord
            .enqueue(run_id.clone(), base_assignment(), 2, 4, None, LONG, LONG)
            .await;

        let (tx0, _r0) = fake_tx();
        let o0 = coord.register(&run_id, "w0", tx0.clone()).await;
        let (tx1, _r1) = fake_tx();
        let o1 = coord.register(&run_id, "w1", tx1).await;
        match (o0, o1) {
            (
                RegisterOutcome::Assigned {
                    shard_index: 0,
                    vu_offset: 0,
                    vu_count: 2,
                    first: true,
                    shard_count: 2,
                },
                RegisterOutcome::Assigned {
                    shard_index: 1,
                    vu_offset: 2,
                    vu_count: 2,
                    first: false,
                    shard_count: 2,
                },
            ) => {}
            other => panic!("unexpected outcomes: {other:?}"),
        }
        // Re-register w0 (idempotent): same shard, NOT a new slot.
        match coord.register(&run_id, "w0", tx0).await {
            RegisterOutcome::Resend {
                shard_index: 0,
                vu_offset: 0,
                vu_count: 2,
                ..
            } => {}
            other => panic!("expected idempotent resend, got {other:?}"),
        }
        // A 3rd distinct worker over-registers (expected=2): reject.
        let (tx2, _r2) = fake_tx();
        assert!(matches!(
            coord.register(&run_id, "w2", tx2).await,
            RegisterOutcome::Reject
        ));
    }

    #[tokio::test]
    async fn all_completed_sets_run_completed() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        coord
            .enqueue(run_id.clone(), base_assignment(), 2, 4, None, LONG, LONG)
            .await;
        let (tx0, _r0) = fake_tx();
        let (tx1, _r1) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        coord.register(&run_id, "w1", tx1).await;
        coord
            .record_phase(&run_id, "w0", pb::run_status::Phase::Completed as i32, "")
            .await;
        // not all done yet — run stays in its pre-running state (Pending in this
        // unit test; the gRPC handler sets Running when the first worker registers,
        // but unit tests drive the state machine directly without that call).
        assert_ne!(
            runs::get(&db, &run_id).await.unwrap().unwrap().status,
            RunStatus::Completed
        );
        coord
            .record_phase(&run_id, "w1", pb::run_status::Phase::Completed as i32, "")
            .await;
        assert_eq!(
            runs::get(&db, &run_id).await.unwrap().unwrap().status,
            RunStatus::Completed
        );
    }

    #[tokio::test]
    async fn one_failed_fails_run_and_aborts_siblings() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        coord
            .enqueue(run_id.clone(), base_assignment(), 2, 4, None, LONG, LONG)
            .await;
        let (tx0, _r0) = fake_tx();
        let (tx1, mut r1) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        coord.register(&run_id, "w1", tx1).await;
        coord
            .record_phase(
                &run_id,
                "w0",
                pb::run_status::Phase::Failed as i32,
                "engine error",
            )
            .await;
        assert_eq!(
            runs::get(&db, &run_id).await.unwrap().unwrap().status,
            RunStatus::Failed
        );
        // sibling w1 received an AbortRun.
        let msg = r1.try_recv().expect("sibling should get AbortRun");
        let msg = msg.unwrap();
        assert!(matches!(msg.payload, Some(ServerPayload::Abort(_))));
    }

    #[tokio::test]
    async fn disconnect_without_terminal_fails_run() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        coord
            .enqueue(run_id.clone(), base_assignment(), 2, 4, None, LONG, LONG)
            .await;
        let (tx0, _r0) = fake_tx();
        let (tx1, _r1) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        coord.register(&run_id, "w1", tx1).await;
        // w0 drops without reporting a terminal phase → fail-fast.
        coord.worker_disconnected(&run_id, "w0").await;
        assert_eq!(
            runs::get(&db, &run_id).await.unwrap().unwrap().status,
            RunStatus::Failed
        );
    }

    #[tokio::test]
    async fn all_registered_cancels_registration_deadline() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db);
        let token = coord
            .enqueue(run_id.clone(), base_assignment(), 1, 4, None, LONG, LONG)
            .await;
        assert!(!token.is_cancelled());
        let (tx0, _r0) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        assert!(
            token.is_cancelled(),
            "all-registered must cancel the watchdog token"
        );
    }

    #[tokio::test]
    async fn registration_deadline_fails_incomplete_run() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        coord
            .enqueue(run_id.clone(), base_assignment(), 2, 4, None, LONG, LONG)
            .await;
        let (tx0, mut r0) = fake_tx();
        coord.register(&run_id, "w0", tx0).await; // only 1 of 2 registers
        coord.fail_incomplete_registration(&run_id).await;
        assert_eq!(
            runs::get(&db, &run_id).await.unwrap().unwrap().status,
            RunStatus::Failed
        );
        // the one registered worker is told to abort.
        assert!(
            r0.try_recv().is_ok(),
            "registered worker should get AbortRun on deadline"
        );
    }

    #[tokio::test]
    async fn complete_then_disconnect_then_sibling_completes_finalizes() {
        // Regression (A3a code-review CRITICAL): a worker closes its stream right
        // after reporting Completed. If worker_disconnected removed its entry, the
        // `len()==expected` completion gate could never be met at N>=2 and the run
        // would hang in Running. Terminal entries must be kept so the run finalizes.
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        coord
            .enqueue(run_id.clone(), base_assignment(), 2, 4, None, LONG, LONG)
            .await;
        let (tx0, _r0) = fake_tx();
        let (tx1, _r1) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        coord.register(&run_id, "w1", tx1).await;
        coord
            .record_phase(&run_id, "w0", pb::run_status::Phase::Completed as i32, "")
            .await;
        // w0 completes, then its process exits → stream closes.
        coord.worker_disconnected(&run_id, "w0").await;
        assert_ne!(
            runs::get(&db, &run_id).await.unwrap().unwrap().status,
            RunStatus::Completed,
            "run must not finalize while w1 is still running"
        );
        coord
            .record_phase(&run_id, "w1", pb::run_status::Phase::Completed as i32, "")
            .await;
        assert_eq!(
            runs::get(&db, &run_id).await.unwrap().unwrap().status,
            RunStatus::Completed,
            "run must finalize after w1 completes, despite w0 having disconnected"
        );
    }

    #[tokio::test]
    async fn watchdog_fires_after_deadline() {
        // Tests the REAL wiring: `enqueue` spawns the internal watchdog with
        // REGISTRATION_DEADLINE. Only 1 of 2 workers registers, so the token is
        // NOT cancelled; the watchdog fires after REGISTRATION_DEADLINE → run Failed.
        //
        // We use a real (non-paused) timer here because sqlx's pool management
        // uses `tokio::time::timeout` internally — `start_paused` would cause the
        // pool's 30s acquire_timeout to fire immediately when virtual time jumps,
        // producing PoolTimedOut before the assertion (REGISTRATION_DEADLINE is
        // overridden to 200ms in `#[cfg(test)]` so this completes in ~200ms wall-clock).
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        coord
            .enqueue(run_id.clone(), base_assignment(), 2, 4, None, LONG, LONG)
            .await;
        let (tx0, _r0) = fake_tx();
        coord.register(&run_id, "w0", tx0).await; // 1 of 2 → token stays live
        // Sleep past the (test-only) 200ms deadline so the watchdog fires.
        tokio::time::sleep(REGISTRATION_DEADLINE + std::time::Duration::from_millis(50)).await;
        assert_eq!(
            runs::get(&db, &run_id).await.unwrap().unwrap().status,
            RunStatus::Failed
        );
    }

    #[tokio::test]
    async fn startup_hang_fails_run_no_load() {
        // 전원 등록 → 메트릭 0 → startup grace 경과 → Failed(no-load).
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        coord
            .enqueue(run_id.clone(), base_assignment(), 1, 4, None, TINY, LONG)
            .await;
        let (tx0, _r0) = fake_tx();
        coord.register(&run_id, "w0", tx0).await; // 1/1 등록 → Phase 2 진입
        tokio::time::sleep(TINY + Duration::from_millis(80)).await;
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Failed);
        assert!(row.message.unwrap().contains("no metrics"), "no-load 사유");
    }

    #[tokio::test]
    async fn first_metric_prevents_startup_fail() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        coord
            .enqueue(run_id.clone(), base_assignment(), 1, 4, None, TINY, LONG)
            .await;
        let (tx0, _r0) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        ingest_metrics(&coord, &metric_batch(&run_id)).await; // 진행 신호 → first_load cancel
        tokio::time::sleep(TINY + Duration::from_millis(80)).await;
        assert_ne!(
            runs::get(&db, &run_id).await.unwrap().unwrap().status,
            RunStatus::Failed,
            "메트릭이 왔으면 startup-A는 발동 안 함"
        );
    }

    #[tokio::test]
    async fn backstop_fails_run_exceeding_duration() {
        // 메트릭 후 미완료 → backstop 경과 → Failed(exceeded duration).
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        coord
            .enqueue(run_id.clone(), base_assignment(), 1, 4, None, LONG, TINY)
            .await;
        let (tx0, _r0) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        ingest_metrics(&coord, &metric_batch(&run_id)).await; // first_load cancel → Phase 3
        tokio::time::sleep(TINY + Duration::from_millis(80)).await;
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Failed);
        assert!(row.message.unwrap().contains("exceeded"), "backstop 사유");
    }

    #[tokio::test]
    async fn completion_cancels_watchdog_no_spurious_fail() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        coord
            .enqueue(run_id.clone(), base_assignment(), 1, 4, None, TINY, TINY)
            .await;
        let (tx0, _r0) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        coord
            .record_phase(&run_id, "w0", pb::run_status::Phase::Completed as i32, "")
            .await;
        tokio::time::sleep(TINY + Duration::from_millis(80)).await;
        assert_eq!(
            runs::get(&db, &run_id).await.unwrap().unwrap().status,
            RunStatus::Completed,
            "정상 완료는 done cancel → watchdog 미발동"
        );
    }

    #[tokio::test]
    async fn ingest_accumulates_dropped_into_runs() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());

        let mk = |d: u64| pb::MetricBatch {
            section_step_stats: vec![],
            section_outcomes: vec![],
            run_id: run_id.clone(),
            worker_id: "w0".to_string(),
            windows: vec![],
            loop_stats: vec![],
            branch_stats: vec![],
            group_stats: vec![],
            phase_stats: vec![],
            active_vu_samples: vec![],
            error_kind_stats: vec![],
            loop_exit_stats: vec![],
            open_loop_seconds: vec![],
            open_loop_started_at_ms: 0,
            dropped: d,
            failure_field_values: vec![],
        };
        ingest_metrics(&coord, &mk(3)).await;
        ingest_metrics(&coord, &mk(5)).await;

        let d: i64 = sqlx::query_scalar("SELECT dropped FROM runs WHERE id = ?")
            .bind(&run_id)
            .fetch_one(&db)
            .await
            .unwrap();
        assert_eq!(d, 8, "dropped must accumulate across batches");
    }

    #[tokio::test]
    async fn ingest_stores_open_loop_seconds_and_start() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());

        let mk = |secs: Vec<pb::OpenLoopSecond>, started: i64, w: &str| pb::MetricBatch {
            section_step_stats: vec![],
            section_outcomes: vec![],
            run_id: run_id.clone(),
            worker_id: w.to_string(),
            windows: vec![],
            loop_stats: vec![],
            branch_stats: vec![],
            group_stats: vec![],
            phase_stats: vec![],
            active_vu_samples: vec![],
            error_kind_stats: vec![],
            loop_exit_stats: vec![],
            open_loop_seconds: secs,
            open_loop_started_at_ms: started,
            dropped: 4,
            failure_field_values: vec![],
        };
        let now_s = crate::store::now_ms() / 1000;
        let started = (now_s - 2) * 1000 + 300;
        let secs = vec![
            pb::OpenLoopSecond {
                ts_second: now_s - 1,
                launched: 5,
                completed: 4,
                dropped: 1,
            },
            pb::OpenLoopSecond {
                ts_second: now_s,
                launched: 6,
                completed: 6,
                dropped: 0,
            },
        ];
        ingest_metrics(&coord, &mk(secs, started, "w0")).await;
        ingest_metrics(&coord, &mk(vec![], 0, "w1")).await;

        let rows = crate::store::open_loop::open_loop_seconds(&db, &run_id)
            .await
            .unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(
            (
                rows[0].ts_second,
                rows[0].launched,
                rows[0].completed,
                rows[0].dropped
            ),
            (now_s - 1, 5, 4, 1)
        );
        assert_eq!(rows[1].ts_second, now_s);
        let starts = crate::store::open_loop::worker_starts(&db, &run_id)
            .await
            .unwrap();
        assert_eq!(starts.len(), 1, "started_at_ms=0 must not create a row");
        assert_eq!(starts[0].worker_id, "w0");
        assert_eq!(starts[0].started_at_ms, started);
        let d: i64 = sqlx::query_scalar("SELECT dropped FROM runs WHERE id = ?")
            .bind(&run_id)
            .fetch_one(&db)
            .await
            .unwrap();
        assert_eq!(d, 8, "runs.dropped accumulation unchanged");
    }

    type Kinds = Option<Vec<(String, u64)>>;

    fn window_with(
        ts: i64,
        error_count: u64,
        kinds: Option<Vec<(String, u64)>>,
    ) -> pb::MetricWindow {
        pb::MetricWindow {
            ts_second: ts,
            step_id: "_all".to_string(),
            count: 1,
            error_count,
            hdr_histogram: vec![1],
            status_counts: Default::default(),
            failed_hdr_histogram: None,
            body_hdr_histogram: None,
            body_failed_hdr_histogram: None,
            failure_kinds: kinds.map(|k| pb::FailureKinds {
                kinds: k.into_iter().collect(),
            }),
            failure_fields: None,
        }
    }

    /// 창들을 한 배치로 받아 `run_metrics.failure_kinds` 글자들을 ts 순으로 돌려준다.
    async fn ingest_windows_kinds(windows: Vec<(u64, Kinds)>) -> Vec<Option<String>> {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        let now_ms = crate::store::now_ms();
        let batch = pb::MetricBatch {
            section_step_stats: vec![],
            section_outcomes: vec![],
            run_id: run_id.clone(),
            worker_id: "w0".to_string(),
            windows: windows
                .into_iter()
                .enumerate()
                .map(|(i, (e, k))| window_with(now_ms / 1000 + i as i64, e, k))
                .collect(),
            loop_stats: vec![],
            branch_stats: vec![],
            group_stats: vec![],
            phase_stats: vec![],
            active_vu_samples: vec![],
            error_kind_stats: vec![],
            loop_exit_stats: vec![],
            open_loop_seconds: vec![],
            open_loop_started_at_ms: now_ms,
            dropped: 0,
            failure_field_values: vec![],
        };
        ingest_metrics(&coord, &batch).await;
        sqlx::query_scalar(
            "SELECT failure_kinds FROM run_metrics WHERE run_id = ? ORDER BY ts_second",
        )
        .bind(&run_id)
        .fetch_all(&db)
        .await
        .unwrap()
    }

    /// 창 하나를 받아 `run_metrics.failure_kinds` 글자를 돌려준다.
    async fn ingest_window_kinds(
        error_count: u64,
        kinds: Option<Vec<(String, u64)>>,
    ) -> Option<String> {
        ingest_windows_kinds(vec![(error_count, kinds)])
            .await
            .remove(0)
    }

    fn kv(items: &[(&str, u64)]) -> Option<Vec<(String, u64)>> {
        Some(items.iter().map(|(k, v)| (k.to_string(), *v)).collect())
    }

    #[tokio::test]
    async fn ingest_window_kinds_none_vs_empty() {
        assert_eq!(ingest_window_kinds(0, None).await, None);
        assert_eq!(ingest_window_kinds(0, kv(&[])).await.as_deref(), Some("{}"));
    }

    #[tokio::test]
    async fn ingest_window_kinds_fold_unknown_into_other() {
        let got = ingest_window_kinds(11, kv(&[("body_check", 2), ("evil<script>", 9)])).await;
        assert_eq!(got.as_deref(), Some("{\"body_check\":2,\"other\":9}"));
    }

    #[tokio::test]
    async fn ingest_window_kinds_drop_zero() {
        let got = ingest_window_kinds(1, kv(&[("body_check", 1), ("http_status", 0)])).await;
        assert_eq!(got.as_deref(), Some("{\"body_check\":1}"));
    }

    #[tokio::test]
    async fn ingest_window_kinds_sum_mismatch_is_null() {
        assert_eq!(ingest_window_kinds(5, kv(&[("body_check", 2)])).await, None);
    }

    #[tokio::test]
    async fn ingest_window_kinds_sum_overflow_is_null() {
        let got = ingest_window_kinds(0, kv(&[("body_check", u64::MAX), ("http_status", 1)])).await;
        assert_eq!(got, None);
        // 모르는 낱말 둘이 `other`로 합쳐지다 넘치는 경우도 NULL.
        let got = ingest_window_kinds(0, kv(&[("zz1", u64::MAX), ("zz2", 1)])).await;
        assert_eq!(got, None);
        // 허용 낱말 `other`가 이미 꽉 찬 채 모르는 낱말이 접히는 경우도 NULL.
        let got = ingest_window_kinds(0, kv(&[("other", u64::MAX), ("zz", 1)])).await;
        assert_eq!(got, None);
    }

    #[tokio::test]
    async fn ingest_window_kinds_too_many_words_is_null() {
        let many = |n: u64| -> Option<Vec<(String, u64)>> {
            Some((1..=n).map(|i| (format!("other_os_{i}"), 1)).collect())
        };
        assert_eq!(ingest_window_kinds(65, many(65)).await, None);
        let got = ingest_window_kinds(64, many(64)).await.unwrap();
        let parsed: std::collections::BTreeMap<String, u64> = serde_json::from_str(&got).unwrap();
        assert_eq!(parsed.len(), 64);
    }

    fn map(items: &[(&str, u64)]) -> std::collections::HashMap<String, u64> {
        items.iter().map(|(k, v)| (k.to_string(), *v)).collect()
    }

    #[test]
    fn sanitize_window_kinds_reject_reasons() {
        assert_eq!(
            sanitize_window_kinds(&map(&[("body_check", 2)]), 5),
            Err(WindowKindsReject::SumMismatch)
        );
        assert_eq!(
            sanitize_window_kinds(&map(&[("body_check", u64::MAX), ("http_status", 1)]), 0),
            Err(WindowKindsReject::Overflow)
        );
        let many: std::collections::HashMap<String, u64> =
            (1..=65).map(|i| (format!("other_os_{i}"), 1)).collect();
        assert_eq!(
            sanitize_window_kinds(&many, 65),
            Err(WindowKindsReject::TooManyWords)
        );
        assert_eq!(
            sanitize_window_kinds(&map(&[("body_check", 1)]), 1).as_deref(),
            Ok("{\"body_check\":1}")
        );
    }

    /// 낱말 수 초과는 합 검사보다 먼저 판정된다(이유 우선순위). 일찍 멈추는 것(맵을 끝까지
    /// 안 만드는 것) 자체는 결과로 보이지 않아 이 테스트가 잡지 못한다.
    #[test]
    fn sanitize_window_kinds_too_many_words_wins_over_later_overflow() {
        let mut m: std::collections::HashMap<String, u64> =
            (1..=65).map(|i| (format!("other_os_{i}"), 1)).collect();
        m.insert("other_os_66".to_string(), u64::MAX);
        assert_eq!(
            sanitize_window_kinds(&m, 0),
            Err(WindowKindsReject::TooManyWords)
        );
    }

    /// 어긋난 창이 여럿이어도 한 배치에 이유마다 경고 한 줄 — 개수만 늘고 줄은 늘지 않는다.
    #[tokio::test]
    async fn ingest_logs_one_warn_per_reason_per_batch() {
        use std::sync::{Arc, Mutex};
        #[derive(Clone, Default)]
        struct Buf(Arc<Mutex<Vec<u8>>>);
        impl std::io::Write for Buf {
            fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(b);
                Ok(b.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Buf {
            type Writer = Buf;
            fn make_writer(&'a self) -> Buf {
                self.clone()
            }
        }
        let buf = Buf::default();
        let sub = tracing_subscriber::fmt()
            .with_writer(buf.clone())
            .with_ansi(false)
            .with_max_level(tracing::Level::WARN)
            .finish();
        let _g = tracing::subscriber::set_default(sub);
        // 다른 테스트가 먼저 이 경고 자리를 「구독자 없음」으로 굳혔을 수 있다 — 관심 캐시를 다시 만든다.
        tracing::callsite::rebuild_interest_cache();
        let got = ingest_windows_kinds(vec![
            (5, kv(&[("body_check", 2)])),
            (7, kv(&[("body_check", 1)])),
            (9, kv(&[("evil<script>", 1)])),
            (1, kv(&[("body_check", 1)])),
        ])
        .await;
        assert_eq!(got.len(), 4);
        assert_eq!(&got[..3], &[None, None, None]);
        assert_eq!(got[3].as_deref(), Some("{\"body_check\":1}"));
        let text = String::from_utf8(buf.0.lock().unwrap().clone()).unwrap();
        let lines: Vec<&str> = text
            .lines()
            .filter(|l| l.contains("window failure kinds"))
            .collect();
        assert_eq!(lines.len(), 1, "one reason, one line: {text}");
        assert!(lines[0].contains("sum_mismatch"), "{}", lines[0]);
        assert!(lines[0].contains("count=3"), "{}", lines[0]);
        assert!(lines[0].contains("w0"), "{}", lines[0]);
        assert!(!lines[0].contains("evil"), "{}", lines[0]);
    }

    #[tokio::test]
    async fn closed_loop_batch_start_time_is_stored() {
        use hdrhistogram::serialization::{Serializer, V2Serializer};
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());

        let mut h = hdrhistogram::Histogram::<u64>::new_with_bounds(1, 60_000_000, 3).unwrap();
        h.record(2_000).unwrap();
        let mut blob = Vec::new();
        V2Serializer::new().serialize(&h, &mut blob).unwrap();

        let now_ms = crate::store::now_ms();
        let batch = pb::MetricBatch {
            section_step_stats: vec![],
            section_outcomes: vec![],
            run_id: run_id.clone(),
            worker_id: "w0".to_string(),
            windows: vec![pb::MetricWindow {
                failure_kinds: None,
                ts_second: now_ms / 1000,
                step_id: "_all".to_string(),
                count: 1,
                error_count: 0,
                hdr_histogram: blob,
                status_counts: Default::default(),
                failed_hdr_histogram: None,
                body_hdr_histogram: None,
                body_failed_hdr_histogram: None,
                failure_fields: None,
            }],
            loop_stats: vec![],
            branch_stats: vec![],
            group_stats: vec![],
            phase_stats: vec![],
            active_vu_samples: vec![],
            error_kind_stats: vec![],
            loop_exit_stats: vec![],
            open_loop_seconds: vec![],
            open_loop_started_at_ms: now_ms,
            dropped: 0,
            failure_field_values: vec![],
        };
        ingest_metrics(&coord, &batch).await;

        let starts = crate::store::open_loop::worker_starts(&db, &run_id)
            .await
            .unwrap();
        assert_eq!(starts.len(), 1);
        assert_eq!(starts[0].worker_id, "w0");
        assert_eq!(starts[0].started_at_ms, now_ms);
    }

    #[tokio::test]
    async fn ingest_stores_body_rows_only_for_windows_with_body_histogram() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        let win = |ts: i64, body: Option<Vec<u8>>, bfailed: Option<Vec<u8>>| pb::MetricWindow {
            failure_kinds: None,
            ts_second: ts,
            step_id: "_all".to_string(),
            count: 1,
            error_count: 0,
            hdr_histogram: vec![1],
            status_counts: Default::default(),
            failed_hdr_histogram: None,
            body_hdr_histogram: body,
            body_failed_hdr_histogram: bfailed,
            failure_fields: None,
        };
        let batch = pb::MetricBatch {
            section_step_stats: vec![],
            section_outcomes: vec![],
            run_id: run_id.clone(),
            worker_id: "w0".to_string(),
            windows: vec![
                win(10, Some(vec![5, 5]), Some(vec![])),
                win(11, None, None),
                win(12, Some(vec![6]), Some(vec![7])),
            ],
            loop_stats: vec![],
            branch_stats: vec![],
            group_stats: vec![],
            phase_stats: vec![],
            active_vu_samples: vec![],
            error_kind_stats: vec![],
            loop_exit_stats: vec![],
            open_loop_seconds: vec![],
            open_loop_started_at_ms: 0,
            dropped: 0,
            failure_field_values: vec![],
        };
        ingest_metrics(&coord, &batch).await;
        type BodyRow = (i64, String, Vec<u8>, Option<Vec<u8>>);
        let rows: Vec<BodyRow> = sqlx::query_as(
            "SELECT ts_second, worker_id, hdr_histogram, failed_hdr_histogram \
             FROM run_metrics_body WHERE run_id = ? ORDER BY ts_second",
        )
        .bind(&run_id)
        .fetch_all(&db)
        .await
        .unwrap();
        assert_eq!(
            rows,
            vec![
                (10, "w0".to_string(), vec![5, 5], Some(vec![])),
                (12, "w0".to_string(), vec![6], Some(vec![7])),
            ]
        );
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM run_metrics WHERE run_id = ?")
            .bind(&run_id)
            .fetch_one(&db)
            .await
            .unwrap();
        assert_eq!(n, 3);
    }

    #[tokio::test]
    async fn ingest_drops_open_loop_times_far_from_clock() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        let now_s = crate::store::now_ms() / 1000;
        let sec = |ts_second: i64| pb::OpenLoopSecond {
            ts_second,
            launched: 1,
            completed: 1,
            dropped: 0,
        };
        let mk = |secs: Vec<pb::OpenLoopSecond>, started: i64, w: &str| pb::MetricBatch {
            section_step_stats: vec![],
            section_outcomes: vec![],
            run_id: run_id.clone(),
            worker_id: w.to_string(),
            windows: vec![],
            loop_stats: vec![],
            branch_stats: vec![],
            group_stats: vec![],
            phase_stats: vec![],
            active_vu_samples: vec![],
            error_kind_stats: vec![],
            loop_exit_stats: vec![],
            open_loop_seconds: secs,
            open_loop_started_at_ms: started,
            dropped: 0,
            failure_field_values: vec![],
        };
        let secs = vec![
            sec(i64::MAX / 2),
            sec(i64::MIN),
            sec(now_s - 90_000),
            sec(now_s + 90_000),
            sec(now_s),
            sec(now_s - 80_000),
        ];
        ingest_metrics(&coord, &mk(secs, i64::MAX / 2, "w0")).await;
        ingest_metrics(&coord, &mk(vec![], i64::MAX, "w1")).await;
        ingest_metrics(&coord, &mk(vec![], now_s * 1000, "w2")).await;

        let rows = crate::store::open_loop::open_loop_seconds(&db, &run_id)
            .await
            .unwrap();
        let mut ts: Vec<i64> = rows.iter().map(|r| r.ts_second).collect();
        ts.sort_unstable();
        assert_eq!(
            ts,
            vec![now_s - 80_000, now_s],
            "하루 넘게 벗어난 초는 버림"
        );
        let starts = crate::store::open_loop::worker_starts(&db, &run_id)
            .await
            .unwrap();
        let ids: Vec<&str> = starts.iter().map(|s| s.worker_id.as_str()).collect();
        assert_eq!(ids, vec!["w2"], "터무니없는 시작 시각은 버림");
    }

    #[tokio::test]
    async fn ingest_keeps_open_loop_start_of_long_running_run() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        let now_ms = crate::store::now_ms();
        let day_ms = 86_400_000_i64;
        let mk = |started: i64, w: &str| pb::MetricBatch {
            section_step_stats: vec![],
            section_outcomes: vec![],
            run_id: run_id.clone(),
            worker_id: w.to_string(),
            windows: vec![],
            loop_stats: vec![],
            branch_stats: vec![],
            group_stats: vec![],
            phase_stats: vec![],
            active_vu_samples: vec![],
            error_kind_stats: vec![],
            loop_exit_stats: vec![],
            open_loop_seconds: vec![],
            open_loop_started_at_ms: started,
            dropped: 0,
            failure_field_values: vec![],
        };
        ingest_metrics(&coord, &mk(now_ms - 2 * day_ms, "past")).await;
        ingest_metrics(&coord, &mk(now_ms + 2 * day_ms, "future")).await;
        ingest_metrics(&coord, &mk(now_ms - 31 * day_ms, "too_old")).await;

        let starts = crate::store::open_loop::worker_starts(&db, &run_id)
            .await
            .unwrap();
        let ids: Vec<&str> = starts.iter().map(|s| s.worker_id.as_str()).collect();
        assert_eq!(
            ids,
            vec!["past"],
            "이틀 전 시작은 저장, 미래·30일 초과 과거는 버림"
        );
    }

    #[tokio::test]
    async fn ingest_stores_group_stats() {
        use hdrhistogram::serialization::{Serializer, V2Serializer};
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());

        // a valid HDR blob with one ~300ms sample.
        let mut h = hdrhistogram::Histogram::<u64>::new_with_bounds(1, 60_000_000, 3).unwrap();
        h.record(300_000).unwrap();
        let mut blob = Vec::new();
        V2Serializer::new().serialize(&h, &mut blob).unwrap();

        // second HDR blob for the branch="a" stat — same histogram value.
        let mut blob_a = Vec::new();
        V2Serializer::new().serialize(&h, &mut blob_a).unwrap();

        let batch = pb::MetricBatch {
            section_step_stats: vec![],
            section_outcomes: vec![],
            run_id: run_id.clone(),
            worker_id: "w0".to_string(),
            windows: vec![],
            loop_stats: vec![],
            branch_stats: vec![],
            group_stats: vec![
                pb::GroupStat {
                    step_id: "p1".to_string(),
                    branch: String::new(),
                    hdr_histogram: blob,
                    count: 1,
                },
                pb::GroupStat {
                    step_id: "p1".to_string(),
                    branch: "a".to_string(),
                    hdr_histogram: blob_a,
                    count: 1,
                },
            ],
            phase_stats: vec![],
            active_vu_samples: vec![],
            error_kind_stats: vec![],
            loop_exit_stats: vec![],
            open_loop_seconds: vec![],
            open_loop_started_at_ms: 0,
            dropped: 0,
            failure_field_values: vec![],
        };
        ingest_metrics(&coord, &batch).await;

        let rows = crate::store::metrics::group_breakdown(&db, &run_id)
            .await
            .unwrap();
        assert_eq!(
            rows.len(),
            2,
            "page row + branch-a row expected; got: {rows:?}"
        );
        assert_eq!(rows[0].step_id, "p1");
        // The page row (branch == "") and the branch-a row must both be stored.
        let page_row = rows.iter().find(|r| r.branch.is_empty()).expect("page row");
        let branch_a = rows.iter().find(|r| r.branch == "a").expect("branch-a row");
        assert_eq!(page_row.count, 1);
        assert_eq!(branch_a.count, 1, "branch='a' round-trip count must be 1");
    }

    #[tokio::test]
    async fn ingest_persists_loop_exits_and_sanitizes_worker_input() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        let st = |bucket: u32, outcome: u32, count: u64, sum: u64| pb::LoopExitStat {
            step_id: "l1".to_string(),
            pass_bucket: bucket,
            outcome,
            count,
            pass_sum: sum,
        };
        let batch = pb::MetricBatch {
            run_id: run_id.clone(),
            worker_id: "w0".to_string(),
            loop_exit_stats: vec![
                st(2, 0, 3, 6),
                st(0, 0, 1, 1),       // 범위 밖 칸 → 1로
                st(9999, 2, 1, 9999), // 범위 밖 칸 → 21로
                st(2, 7, 5, 10),      // 모르는 outcome → 버림
            ],
            ..Default::default()
        };
        ingest_metrics(&coord, &batch).await;
        ingest_metrics(&coord, &batch).await; // 두 번째 델타 — 누적
        let rows = crate::store::metrics::loop_exit_breakdown(&db, &run_id)
            .await
            .unwrap();
        let got: Vec<_> = rows
            .iter()
            .map(|r| (r.pass_bucket, r.outcome, r.count, r.pass_sum))
            .collect();
        assert_eq!(got, vec![(1, 0, 2, 2), (2, 0, 6, 12), (21, 2, 2, 19998)]);
    }

    fn section_stat(section: &str, kinds: &[(&str, u64)]) -> pb::SectionStepStat {
        pb::SectionStepStat {
            section: section.to_string(),
            step_id: "s1".to_string(),
            count: 2,
            error_count: 1,
            status_counts: [("200".to_string(), 1u64)].into_iter().collect(),
            hdr_histogram: vec![9],
            failure_kinds: kinds.iter().map(|(k, v)| (k.to_string(), *v)).collect(),
        }
    }

    fn section_outcome(section: &str, last_done_ms: i64) -> pb::SectionOutcome {
        pb::SectionOutcome {
            section: section.to_string(),
            ok: 3,
            failed: 1,
            interrupted: 0,
            last_done_ms,
        }
    }

    #[tokio::test]
    async fn ingest_drops_unknown_section() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        let batch = pb::MetricBatch {
            run_id: run_id.clone(),
            worker_id: "w0".to_string(),
            section_step_stats: vec![section_stat("setup", &[]), section_stat("teardown", &[])],
            section_outcomes: vec![section_outcome("setup", 0), section_outcome("bogus", 0)],
            ..Default::default()
        };
        ingest_metrics(&coord, &batch).await;
        let steps = crate::store::section::section_steps(&db, &run_id)
            .await
            .unwrap();
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].section, "setup");
        assert_eq!(steps[0].worker_id, "w0");
        let outs = crate::store::section::section_outcomes(&db, &run_id)
            .await
            .unwrap();
        assert_eq!(outs.len(), 1);
        assert_eq!(outs[0].section, "setup");
    }

    #[tokio::test]
    async fn ingest_zeroes_implausible_last_done() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        let now = crate::store::now_ms();
        let batch = pb::MetricBatch {
            run_id: run_id.clone(),
            worker_id: "w0".to_string(),
            section_outcomes: vec![
                section_outcome("setup", now),
                section_outcome("setup", 5),
                section_outcome("setup", now + 10 * 86_400_000),
                section_outcome("setup", -1),
            ],
            ..Default::default()
        };
        ingest_metrics(&coord, &batch).await;
        let outs = crate::store::section::section_outcomes(&db, &run_id)
            .await
            .unwrap();
        let got: Vec<i64> = outs.iter().map(|o| o.last_done_ms).collect();
        assert_eq!(got.len(), 4);
        assert_eq!(got[0], now);
        assert_eq!(&got[1..], &[0, 0, 0]);
        assert!(outs.iter().all(|o| o.ok == 3 && o.failed == 1));
    }

    #[tokio::test]
    async fn ingest_drops_unknown_failure_kind() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        let batch = pb::MetricBatch {
            run_id: run_id.clone(),
            worker_id: "w0".to_string(),
            section_step_stats: vec![section_stat(
                "setup",
                &[
                    ("timeout", 2),
                    ("status_assert", 1),
                    ("secret-token-abc", 7),
                    ("", 1),
                ],
            )],
            ..Default::default()
        };
        ingest_metrics(&coord, &batch).await;
        let steps = crate::store::section::section_steps(&db, &run_id)
            .await
            .unwrap();
        assert_eq!(steps.len(), 1);
        let kinds: std::collections::BTreeMap<String, u64> =
            serde_json::from_str(&steps[0].failure_kinds).unwrap();
        let want: std::collections::BTreeMap<String, u64> =
            [("timeout".to_string(), 2), ("status_assert".to_string(), 1)]
                .into_iter()
                .collect();
        assert_eq!(kinds, want);
        assert!(!steps[0].failure_kinds.contains("secret"));
        assert_eq!(steps[0].status_counts, "{\"200\":1}");
        assert_eq!(steps[0].hdr_histogram, vec![9]);
    }

    #[tokio::test]
    async fn ingest_accepts_every_kind_the_engine_can_produce() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        let mut engine_kinds: Vec<&str> = handicap_engine::ErrorKind::ALL
            .iter()
            .map(|k| k.as_str())
            .collect();
        engine_kinds.extend(handicap_engine::SECTION_FIXED_FAILURE_KINDS);
        let mut sent: Vec<(&str, u64)> = engine_kinds.iter().map(|k| (*k, 1)).collect();
        sent.push(("not-a-kind", 1));
        sent.push(("other_os_10055", 1));
        let rejected_wire = [
            "other_os_",
            "other_os_0",
            "other_os_012",
            "other_os_100000",
            "other_os_1x",
            "other_os_+1",
        ];
        for r in rejected_wire {
            sent.push((r, 1));
        }
        let batch = pb::MetricBatch {
            run_id: run_id.clone(),
            worker_id: "w0".to_string(),
            section_step_stats: vec![section_stat("setup", &sent)],
            ..Default::default()
        };
        ingest_metrics(&coord, &batch).await;
        let steps = crate::store::section::section_steps(&db, &run_id)
            .await
            .unwrap();
        let kinds: std::collections::BTreeMap<String, u64> =
            serde_json::from_str(&steps[0].failure_kinds).unwrap();
        let got: std::collections::BTreeSet<&str> = kinds.keys().map(String::as_str).collect();
        let mut want: std::collections::BTreeSet<&str> = engine_kinds.iter().copied().collect();
        want.insert("other_os_10055");
        assert_eq!(got, want);
        assert!(got.contains("other_os_10055"));
        for r in rejected_wire {
            assert!(!got.contains(r), "{r}");
        }
    }

    #[tokio::test]
    async fn ingest_empty_section_fields_writes_no_section_rows() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        let batch = pb::MetricBatch {
            run_id: run_id.clone(),
            worker_id: "w0".to_string(),
            ..Default::default()
        };
        ingest_metrics(&coord, &batch).await;
        for t in ["run_section_step_metrics", "run_section_outcomes"] {
            let n: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {t}"))
                .fetch_one(&db)
                .await
                .unwrap();
            assert_eq!(n, 0, "{t}");
        }
    }

    #[tokio::test]
    async fn ingest_stores_error_kind_stats() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());

        let batch = pb::MetricBatch {
            section_step_stats: vec![],
            section_outcomes: vec![],
            run_id: run_id.clone(),
            worker_id: "w0".to_string(),
            windows: vec![],
            loop_stats: vec![],
            branch_stats: vec![],
            group_stats: vec![],
            phase_stats: vec![],
            active_vu_samples: vec![],
            error_kind_stats: vec![pb::ErrorKindStat {
                step_id: "p1".to_string(),
                kind: "connect_refused".to_string(),
                count: 3,
            }],
            loop_exit_stats: vec![],
            open_loop_seconds: vec![],
            open_loop_started_at_ms: 0,
            dropped: 0,
            failure_field_values: vec![],
        };
        ingest_metrics(&coord, &batch).await;

        let rows = crate::store::metrics::error_kind_breakdown(&db, &run_id)
            .await
            .unwrap();
        assert_eq!(
            rows.len(),
            1,
            "single error_kind row (step_id,kind,count) expected; got: {rows:?}"
        );
        assert_eq!(rows[0].step_id, "p1");
        assert_eq!(rows[0].kind, "connect_refused");
        assert_eq!(
            rows[0].count, 3,
            "gRPC ingest 다리: batch count가 그대로 저장돼야 함"
        );
    }

    /// 수락 Ping은 풀 삽입 뒤에 간다. 풀 잠금을 쥔 채 Register를 보내면 핸들러는 `pool_register_idle`
    /// 에서 막혀 Ping이 오지 않아야 하고, 옛 순서(Ping 먼저)면 잠금 중에 Ping이 도착한다.
    #[tokio::test]
    async fn acceptance_ping_is_sent_after_pool_insert() {
        use pb::coordinator_client::CoordinatorClient;
        use pb::coordinator_server::CoordinatorServer;

        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let st = CoordinatorState::new(db);
        st.set_pool_mode(true);
        st.set_worker_token(Some("t".to_string()));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let svc = CoordinatorService { state: st.clone() };
        tokio::spawn(async move {
            tonic::transport::Server::builder()
                .add_service(CoordinatorServer::new(svc))
                .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
                .await
        });

        let g = st.pool.lock().await;
        let mut client = CoordinatorClient::connect(format!("http://{addr}"))
            .await
            .unwrap();
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        tx.send(WorkerMessage {
            payload: Some(WorkerPayload::Register(pb::Register {
                worker_id: "ping-order".into(),
                run_id: String::new(),
                capacity_vus: 10,
                hostname: "h".into(),
                stable_id: false,
                token: "t".into(),
                records_body: false,
                reports_health: false,
                applies_clock_offset: false,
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
        let mut stream = client
            .channel(ReceiverStream::new(rx))
            .await
            .unwrap()
            .into_inner();

        match tokio::time::timeout(Duration::from_millis(500), stream.message()).await {
            Ok(msg) => {
                let msg = msg.unwrap().expect("stream closed");
                assert!(matches!(msg.payload, Some(ServerPayload::Ping(_))));
                assert!(
                    g.entries.contains_key("ping-order"),
                    "Ping arrived before the worker was in the pool"
                );
                drop(g);
            }
            Err(_) => {
                drop(g);
                let msg = tokio::time::timeout(Duration::from_secs(5), stream.message())
                    .await
                    .expect("no Ping after the pool lock was released")
                    .unwrap()
                    .expect("stream closed");
                assert!(matches!(msg.payload, Some(ServerPayload::Ping(_))));
                assert!(st.pool.lock().await.entries.contains_key("ping-order"));
            }
        }
        drop(tx);
    }

    /// 풀 모드가 아닌 컨트롤러에 빈 run_id로 등록하면 Abort 하나를 받고 스트림이 끝난다(풀 삽입 없음).
    #[tokio::test]
    async fn empty_run_id_register_on_non_pool_controller_is_aborted() {
        use pb::coordinator_client::CoordinatorClient;
        use pb::coordinator_server::CoordinatorServer;

        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let st = CoordinatorState::new(db);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let svc = CoordinatorService { state: st.clone() };
        tokio::spawn(async move {
            tonic::transport::Server::builder()
                .add_service(CoordinatorServer::new(svc))
                .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
                .await
        });

        let mut client = CoordinatorClient::connect(format!("http://{addr}"))
            .await
            .unwrap();
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        tx.send(WorkerMessage {
            payload: Some(WorkerPayload::Register(pb::Register {
                worker_id: "not-pool".into(),
                run_id: String::new(),
                capacity_vus: 10,
                hostname: "h".into(),
                stable_id: false,
                token: String::new(),
                records_body: false,
                reports_health: false,
                applies_clock_offset: false,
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
        let mut stream = client
            .channel(ReceiverStream::new(rx))
            .await
            .unwrap()
            .into_inner();
        let first = tokio::time::timeout(Duration::from_secs(5), stream.message())
            .await
            .expect("no server message")
            .unwrap()
            .expect("stream closed before any message");
        let Some(ServerPayload::Abort(a)) = first.payload else {
            panic!("expected Abort, got {:?}", first.payload);
        };
        assert_eq!(a.reason, "controller is not in pool mode");
        let next = tokio::time::timeout(Duration::from_secs(5), stream.message())
            .await
            .expect("stream must end after the Abort");
        assert!(matches!(next, Ok(None)), "got {next:?}");
        assert!(st.pool.lock().await.entries.is_empty(), "no idle insert");
        drop(tx);
    }

    #[tokio::test]
    async fn token_unset_accepts_any() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db);
        // worker_token 미설정 → check_token은 항상 통과
        assert!(coord.check_token(""));
        assert!(coord.check_token("anything"));
    }

    #[tokio::test]
    async fn token_mismatch_rejected() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db);
        coord.set_worker_token(Some("secret".to_string()));
        assert!(coord.check_token("secret"));
        assert!(!coord.check_token("wrong"));
        assert!(!coord.check_token(""));
    }

    #[tokio::test]
    async fn pool_register_idempotent_resets_assigned() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db);
        let (tx0, _r0) = fake_tx();
        coord
            .pool_register_idle("w0", tx0, 100, "host".into(), false)
            .await;
        assert_eq!(coord.pool_idle_count().await, 1);
        // 같은 worker_id 재등록 = tx 교체, 중복 아님
        let (tx0b, _r0b) = fake_tx();
        coord
            .pool_register_idle("w0", tx0b, 100, "host".into(), false)
            .await;
        assert_eq!(
            coord.pool_idle_count().await,
            1,
            "재등록은 멱등(중복 엔트리 없음)"
        );
    }

    #[tokio::test]
    async fn pool_stream_closed_idle_removes() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db);
        let (tx0, _r0) = fake_tx();
        let generation = gen_of(
            coord
                .pool_register_idle("w0", tx0, 100, "host".into(), false)
                .await,
        );
        coord.pool_stream_closed("w0", generation).await;
        assert_eq!(coord.pool_idle_count().await, 0);
    }

    #[tokio::test]
    async fn pool_n_is_min_idle_and_load() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db);
        for w in ["w0", "w1", "w2"] {
            let (tx, _r) = fake_tx();
            coord
                .pool_register_idle(w, tx, 100, "host".into(), false)
                .await;
        }
        // cap=2(부하상한, 예: vus=2) → 3 유휴 중 2개만 예약
        let reserved = coord.reserve_idle_pool("run-x", 2).await;
        assert_eq!(reserved.len(), 2);
        assert_eq!(
            coord.pool_idle_count().await,
            1,
            "예약된 2개는 유휴에서 빠짐"
        );
    }

    #[tokio::test]
    async fn pool_empty_reserves_none() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db);
        let reserved = coord.reserve_idle_pool("run-x", 4).await;
        assert!(reserved.is_empty());
    }

    #[tokio::test]
    async fn pool_launch_assigns_shards() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        let (tx0, mut r0) = fake_tx();
        let (tx1, mut r1) = fake_tx();
        coord
            .pool_register_idle("w0", tx0, 100, "host".into(), false)
            .await;
        coord
            .pool_register_idle("w1", tx1, 100, "host".into(), false)
            .await;
        let reserved = coord.reserve_idle_pool(&run_id, 4).await; // cap=4(vus), 유휴 2 → N=2
        coord
            .enqueue(
                run_id.clone(),
                base_assignment(),
                reserved.len() as u32,
                4,
                None,
                LONG,
                LONG,
            )
            .await;
        coord
            .assign_pool_workers(&run_id, reserved, 600_000)
            .await
            .unwrap();
        // 두 워커가 각각 RunAssignment를 받았고 shard_index가 0/1
        let a0 = r0.try_recv().unwrap().unwrap();
        let a1 = r1.try_recv().unwrap().unwrap();
        let idxs: Vec<u32> = [a0, a1]
            .iter()
            .filter_map(|m| match &m.payload {
                Some(ServerPayload::Assignment(a)) => Some(a.shard_index),
                _ => None,
            })
            .collect();
        assert_eq!(
            {
                let mut v = idxs.clone();
                v.sort();
                v
            },
            vec![0, 1]
        );
    }

    #[tokio::test]
    async fn pool_busy_disconnect_fails_run() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        let (tx0, _r0) = fake_tx();
        let generation = gen_of(
            coord
                .pool_register_idle("w0", tx0, 100, "host".into(), false)
                .await,
        );
        let reserved = coord.reserve_idle_pool(&run_id, 4).await; // assigned_run=Some(run_id)
        coord
            .enqueue(
                run_id.clone(),
                base_assignment(),
                reserved.len() as u32,
                4,
                None,
                LONG,
                LONG,
            )
            .await;
        coord
            .assign_pool_workers(&run_id, reserved, 600_000)
            .await
            .unwrap();
        coord.pool_stream_closed("w0", generation).await; // terminal 보고 없이 끊김
        assert_eq!(
            runs::get(&db, &run_id).await.unwrap().unwrap().status,
            RunStatus::Failed
        );
    }

    #[tokio::test]
    async fn pool_push_to_dead_tx_fails_fast() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        let (tx0, r0) = fake_tx();
        drop(r0); // 수신측 닫힘 → 이후 tx.send 실패
        coord
            .pool_register_idle("w0", tx0, 100, "host".into(), false)
            .await;
        let reserved = coord.reserve_idle_pool(&run_id, 4).await;
        coord
            .enqueue(
                run_id.clone(),
                base_assignment(),
                reserved.len() as u32,
                4,
                None,
                LONG,
                LONG,
            )
            .await;
        assert!(
            coord
                .assign_pool_workers(&run_id, reserved, 600_000)
                .await
                .is_err(),
            "닫힌 tx push는 즉시 Err (호출자가 cancel_dispatch_failed, R7)"
        );
    }

    #[tokio::test]
    async fn assign_to_removed_run_errs_without_db_write() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        let (tx0, _r0) = fake_tx();
        let (tx1, _r1) = fake_tx();
        coord
            .pool_register_idle("w0", tx0, 100, "h0".into(), false)
            .await;
        coord
            .pool_register_idle("w1", tx1, 100, "h1".into(), false)
            .await;
        let reserved = coord.reserve_idle_pool(&run_id, 4).await;
        assert_eq!(reserved.len(), 2);
        coord
            .enqueue(run_id.clone(), base_assignment(), 2, 4, None, LONG, LONG)
            .await;
        coord.cancel_dispatch_failed(&run_id).await;
        assert!(
            coord
                .assign_pool_workers(&run_id, reserved, 600_000)
                .await
                .is_err()
        );
        assert_eq!(
            runs::get(&db, &run_id).await.unwrap().unwrap().status,
            RunStatus::Pending,
            "assign는 DB를 건드리지 않는다"
        );
        assert_eq!(
            coord.reserve_idle_pool("r-next", 4).await.len(),
            2,
            "register 비-Assigned 분기: 예약 워커 둘 다 유휴로"
        );
    }

    #[tokio::test]
    async fn partial_assign_failure_releases_unsent_workers() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        let mut keep = Vec::new();
        for id in ["a", "b", "c", "d"] {
            let (tx, rx) = fake_tx();
            coord
                .pool_register_idle(id, tx, 100, id.into(), false)
                .await;
            if id == "a" || id == "c" {
                keep.push(rx);
            }
        }
        let mut reserved = coord.reserve_idle_pool(&run_id, 8).await;
        assert_eq!(reserved.len(), 4);
        reserved.sort_by(|x, y| x.0.cmp(&y.0));
        coord
            .enqueue(run_id.clone(), base_assignment(), 4, 8, None, LONG, LONG)
            .await;
        assert!(
            coord
                .assign_pool_workers(&run_id, reserved, 600_000)
                .await
                .is_err()
        );
        let g = coord.pool.lock().await;
        let ar = |id: &str| g.entries.get(id).unwrap().assigned_run.clone();
        assert_eq!(ar("a"), Some(run_id.clone()), "배정 받음");
        assert_eq!(ar("b"), Some(run_id.clone()), "실패 지점(닫힌 송신)");
        assert_eq!(ar("c"), None, "배정 못 받은 살아 있는 워커는 풀림");
        assert_eq!(ar("d"), Some(run_id.clone()), "닫힌 송신은 풀지 않음");
        drop(g);
        assert_eq!(coord.reserve_idle_pool("r-next", 8).await.len(), 1);
    }

    #[test]
    fn release_start_per_failure_step() {
        assert_eq!(release_start(AssignStep::NotAssigned, 2), 2);
        assert_eq!(release_start(AssignStep::NoAssignment, 2), 3);
        assert_eq!(release_start(AssignStep::SendFailed, 2), 3);
        assert_eq!(release_start(AssignStep::AlreadyMember, 2), 3);
    }

    #[tokio::test]
    async fn resend_during_assign_keeps_member_reserved() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        let mut keep = Vec::new();
        for id in ["a", "b"] {
            let (tx, rx) = fake_tx();
            coord
                .pool_register_idle(id, tx, 100, id.into(), false)
                .await;
            keep.push(rx);
        }
        let mut reserved = coord.reserve_idle_pool(&run_id, 8).await;
        assert_eq!(reserved.len(), 2);
        reserved.sort_by(|x, y| x.0.cmp(&y.0));
        coord
            .enqueue(run_id.clone(), base_assignment(), 2, 8, None, LONG, LONG)
            .await;
        // 같은 ID의 run-id Register가 다른 스트림에서 먼저 도착 → "a"는 이미 구성원.
        let (tx_dup, _r_dup) = fake_tx();
        assert!(matches!(
            coord.register(&run_id, "a", tx_dup).await,
            RegisterOutcome::Assigned { .. }
        ));
        assert!(
            coord
                .assign_pool_workers(&run_id, reserved, 600_000)
                .await
                .is_err()
        );
        let g = coord.pool.lock().await;
        let ar = |id: &str| g.entries.get(id).unwrap().assigned_run.clone();
        assert_eq!(
            ar("a"),
            Some(run_id.clone()),
            "구성원은 풀지 않음(최종 Abort를 받는다)"
        );
        assert_eq!(ar("b"), None, "배정 못 받은 살아 있는 워커는 풀림");
    }

    #[tokio::test]
    async fn release_unsent_skips_other_run() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db);
        let (tx, _rx) = fake_tx();
        coord
            .pool_register_idle("w0", tx, 100, "h".into(), false)
            .await;
        coord
            .pool
            .lock()
            .await
            .entries
            .get_mut("w0")
            .unwrap()
            .assigned_run = Some("r-other".into());
        coord
            .release_unsent_reservations("r-this", &["w0".to_string()])
            .await;
        assert_eq!(
            coord
                .pool
                .lock()
                .await
                .entries
                .get("w0")
                .unwrap()
                .assigned_run,
            Some("r-other".to_string())
        );
    }

    #[tokio::test]
    async fn pool_completed_then_close_no_fail() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        let (tx0, _r0) = fake_tx(); // _r0 유지 → push 성공
        let generation = gen_of(
            coord
                .pool_register_idle("w0", tx0, 100, "host".into(), false)
                .await,
        );
        let reserved = coord.reserve_idle_pool(&run_id, 4).await;
        coord
            .enqueue(
                run_id.clone(),
                base_assignment(),
                reserved.len() as u32,
                4,
                None,
                LONG,
                LONG,
            )
            .await;
        coord
            .assign_pool_workers(&run_id, reserved, 600_000)
            .await
            .unwrap();
        coord
            .record_phase(&run_id, "w0", pb::run_status::Phase::Completed as i32, "")
            .await; // 완료
        coord.pool_stream_closed("w0", generation).await; // 정상 종료(terminal 보고 후 close)
        assert_eq!(
            runs::get(&db, &run_id).await.unwrap().unwrap().status,
            RunStatus::Completed,
            "Completed 보고 후 정상 종료는 fail-fast 오탐 안 함"
        );
        // 살아있는 경로의 의미: 항목은 지워지지 않고 재등록 대기로 남는다(옛 무조건-제거 경로와 다름).
        assert_eq!(pool_entry_awaiting(&coord, "w0").await, Some(true));
    }

    #[tokio::test]
    async fn pool_reused_worker_is_idle_after_reconnect() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db);
        let (tx0, _r0) = fake_tx();
        coord
            .pool_register_idle("w0", tx0, 100, "host".into(), false)
            .await;
        let _ = coord.reserve_idle_pool("run-x", 4).await; // assigned_run=Some → busy
        assert_eq!(coord.pool_idle_count().await, 0, "예약 후 busy(idle 아님)");
        // run 종료 후 워커가 새 스트림으로 재연결 → 재등록(fresh idle, assigned_run=None)
        let (tx0b, _r0b) = fake_tx();
        coord
            .pool_register_idle("w0", tx0b, 100, "host".into(), false)
            .await;
        assert_eq!(
            coord.pool_idle_count().await,
            1,
            "재연결 워커는 다시 유휴 → reserve가 재사용(R13)"
        );
    }

    #[tokio::test]
    async fn pool_snapshot_lists_idle_and_busy() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db);
        let (tx1, _r1) = fake_tx();
        let (tx2, _r2) = fake_tx();
        coord
            .pool_register_idle("wb", tx1, 100, "beta".into(), false)
            .await;
        coord
            .pool_register_idle("wa", tx2, 200, "alpha".into(), false)
            .await;
        // 한 워커를 busy로(reserve가 assigned_run=Some 마킹; DB run 행 불요 — 풀 맵만 건드림)
        let _ = coord.reserve_idle_pool("run-1", 1).await;
        let snap = coord.pool_snapshot(tokio::time::Instant::now()).await;
        assert_eq!(snap.len(), 2);
        // 정렬: hostname alpha < beta (결정적)
        assert_eq!(snap[0].hostname, "alpha");
        assert_eq!(snap[1].hostname, "beta");
        // 정확히 하나가 busy(어느 워커인지는 비결정적이라 run_id로만 단언)
        let busy: Vec<_> = snap.iter().filter(|w| w.assigned_run.is_some()).collect();
        assert_eq!(busy.len(), 1);
        assert_eq!(busy[0].assigned_run.as_deref(), Some("run-1"));
    }

    async fn assigned_of(coord: &CoordinatorState, id: &str) -> Option<String> {
        let snap = coord.pool_snapshot(tokio::time::Instant::now()).await;
        snap.into_iter()
            .find(|w| w.worker_id == id)
            .unwrap()
            .assigned_run
    }

    #[tokio::test]
    async fn release_keeps_other_runs_reservation() {
        let coord = CoordinatorState::new(crate::store::connect("sqlite::memory:").await.unwrap());
        let (tx, _rx) = fake_tx();
        coord
            .pool_register_idle("w0", tx, 100, "h".into(), false)
            .await;
        let r1 = coord.reserve_idle_pool("run1", 1).await;
        coord.release_pool_reservation("run1", &r1).await;
        let _r2 = coord.reserve_idle_pool("run2", 1).await;
        coord.release_pool_reservation("run1", &r1).await;
        assert_eq!(assigned_of(&coord, "w0").await.as_deref(), Some("run2"));
    }

    #[tokio::test]
    async fn release_keeps_reservation_on_new_channel_of_other_run() {
        let coord = CoordinatorState::new(crate::store::connect("sqlite::memory:").await.unwrap());
        let (tx, _rx) = fake_tx();
        coord
            .pool_register_idle("w0", tx, 100, "h".into(), false)
            .await;
        let r1 = coord.reserve_idle_pool("run1", 1).await;
        let (tx2, _rx2) = fake_tx();
        coord
            .pool_register_idle("w0", tx2, 100, "h".into(), false)
            .await;
        let _r2 = coord.reserve_idle_pool("run2", 1).await;
        coord.release_pool_reservation("run1", &r1).await;
        assert_eq!(assigned_of(&coord, "w0").await.as_deref(), Some("run2"));
    }

    #[tokio::test]
    async fn release_frees_own_reservation() {
        let coord = CoordinatorState::new(crate::store::connect("sqlite::memory:").await.unwrap());
        let (tx, _rx) = fake_tx();
        coord
            .pool_register_idle("w0", tx, 100, "h".into(), false)
            .await;
        let r1 = coord.reserve_idle_pool("run1", 1).await;
        assert_eq!(coord.pool_idle_count().await, 0);
        coord.release_pool_reservation("run1", &r1).await;
        assert_eq!(coord.pool_idle_count().await, 1);
    }

    #[tokio::test]
    async fn release_ignores_same_run_on_new_channel() {
        let coord = CoordinatorState::new(crate::store::connect("sqlite::memory:").await.unwrap());
        let (tx, _rx) = fake_tx();
        coord
            .pool_register_idle("w0", tx, 100, "h".into(), false)
            .await;
        let old = coord.reserve_idle_pool("run1", 1).await;
        let (tx2, _rx2) = fake_tx();
        coord
            .pool_register_idle("w0", tx2, 100, "h".into(), false)
            .await;
        let _new = coord.reserve_idle_pool("run1", 1).await;
        coord.release_pool_reservation("run1", &old).await;
        assert_eq!(assigned_of(&coord, "w0").await.as_deref(), Some("run1"));
    }

    #[tokio::test]
    async fn lost_reservation_names_reregistered_worker() {
        let coord = CoordinatorState::new(crate::store::connect("sqlite::memory:").await.unwrap());
        let (tx0, _rx0) = fake_tx();
        let (tx1, _rx1) = fake_tx();
        coord
            .pool_register_idle("w0", tx0, 100, "h".into(), false)
            .await;
        coord
            .pool_register_idle("w1", tx1, 100, "h".into(), false)
            .await;
        let r = coord.reserve_idle_pool("run1", 2).await;
        assert_eq!(r.len(), 2);
        assert_eq!(coord.lost_reservation("run1", &r).await, None);
        let (tx1b, _rx1b) = fake_tx();
        coord
            .pool_register_idle("w1", tx1b, 100, "h".into(), false)
            .await;
        assert_eq!(
            coord.lost_reservation("run1", &r).await.as_deref(),
            Some("w1")
        );
    }

    #[tokio::test]
    async fn pool_register_stores_hostname() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db);
        let (tx, _r) = fake_tx();
        coord
            .pool_register_idle("w1", tx, 50, "myhost".into(), false)
            .await;
        let snap = coord.pool_snapshot(tokio::time::Instant::now()).await;
        assert_eq!(snap[0].hostname, "myhost");
        assert_eq!(snap[0].capacity_vus, 50);
    }

    // ── Task 2: capacity-aware reservation + register precomputed fallback ──

    #[tokio::test]
    async fn pool_achievable_capacity_sums_idle() {
        let coord = CoordinatorState::new(crate::store::connect("sqlite::memory:").await.unwrap());
        for (id, cap) in [("w0", 5u32), ("w1", 1000u32)] {
            let (tx, _rx) = fake_tx();
            coord
                .pool_register_idle(id, tx, cap, "h".into(), false)
                .await;
        }
        // worker_cap=1005 (closed vus=total cap), all 2 workers considered
        assert_eq!(
            coord.pool_achievable_capacity(1005).await,
            PoolCapacity {
                idle: 2,
                counted: 2,
                achievable: 1005
            }
        );
    }

    #[tokio::test]
    async fn pool_achievable_capacity_counts_first_n() {
        let coord = CoordinatorState::new(crate::store::connect("sqlite::memory:").await.unwrap());
        for id in ["w0", "w1", "w2"] {
            let (tx, _rx) = fake_tx();
            coord.pool_register_idle(id, tx, 5, "h".into(), false).await;
        }
        assert_eq!(
            coord.pool_achievable_capacity(2).await,
            PoolCapacity {
                idle: 3,
                counted: 2,
                achievable: 10
            }
        );
    }

    #[tokio::test]
    async fn reserve_capacity_water_fills_within_caps() {
        let coord = CoordinatorState::new(crate::store::connect("sqlite::memory:").await.unwrap());
        // worker_id sort: "w0"(cap 5) then "w1"(cap 1000)
        for (id, cap) in [("w0", 5u32), ("w1", 1000u32)] {
            let (tx, _rx) = fake_tx();
            coord
                .pool_register_idle(id, tx, cap, "h".into(), false)
                .await;
        }
        // closed-loop: worker_cap=slot_total=vus=30 — assertions unchanged (behavior identical)
        match coord.reserve_idle_pool_capacity("run-x", 30, 30).await {
            PoolReservation::Reserved { workers, counts } => {
                assert_eq!(workers.len(), 2);
                // even 15/15 would overflow w0(cap 5) → 5/25, offsets 0/5
                assert_eq!(counts, vec![(0, 5), (5, 25)]);
                assert_eq!(coord.pool_idle_count().await, 0); // both reserved
            }
            other => panic!("expected Reserved, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn reserve_capacity_insufficient_when_total_capacity_short() {
        let coord = CoordinatorState::new(crate::store::connect("sqlite::memory:").await.unwrap());
        for id in ["w0", "w1"] {
            let (tx, _rx) = fake_tx();
            coord.pool_register_idle(id, tx, 5, "h".into(), false).await;
        }
        // closed-loop: worker_cap=slot_total=vus=30 — assertions unchanged (behavior identical)
        match coord.reserve_idle_pool_capacity("run-x", 30, 30).await {
            PoolReservation::Insufficient { achievable } => assert_eq!(achievable, 10),
            other => panic!("expected Insufficient, got {other:?}"),
        }
        assert_eq!(coord.pool_idle_count().await, 2); // nothing reserved
    }

    #[tokio::test]
    async fn reserve_capacity_empty_pool_returns_empty_reserved_not_insufficient() {
        let coord = CoordinatorState::new(crate::store::connect("sqlite::memory:").await.unwrap());
        // closed-loop: worker_cap=slot_total=vus=30 — assertions unchanged (behavior identical)
        match coord.reserve_idle_pool_capacity("run-x", 30, 30).await {
            PoolReservation::Reserved { workers, counts } => {
                assert!(workers.is_empty() && counts.is_empty());
            }
            other => panic!("expected empty Reserved (→ caller 400), got {other:?}"),
        }
    }

    #[tokio::test]
    async fn register_uses_precomputed_counts_when_present() {
        let coord = CoordinatorState::new(crate::store::connect("sqlite::memory:").await.unwrap());
        // enqueue with explicit per-shard counts; register must read them, not shard_split.
        coord
            .enqueue(
                "run-x".into(),
                base_assignment(),
                2,
                30,
                Some(vec![(0, 5), (5, 25)]),
                LONG,
                LONG,
            )
            .await;
        let (tx, _rx) = fake_tx();
        match coord.register("run-x", "w0", tx).await {
            RegisterOutcome::Assigned {
                vu_offset,
                vu_count,
                ..
            } => {
                assert_eq!((vu_offset, vu_count), (0, 5)); // precomputed, not 15
            }
            other => panic!("expected Assigned, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn register_falls_back_to_shard_split_when_no_precomputed() {
        let coord = CoordinatorState::new(crate::store::connect("sqlite::memory:").await.unwrap());
        coord
            .enqueue("run-x".into(), base_assignment(), 2, 30, None, LONG, LONG)
            .await;
        let (tx, _rx) = fake_tx();
        match coord.register("run-x", "w0", tx).await {
            RegisterOutcome::Assigned {
                vu_offset,
                vu_count,
                ..
            } => {
                assert_eq!((vu_offset, vu_count), (0, 15)); // even split (byte-identical L1)
            }
            other => panic!("expected Assigned, got {other:?}"),
        }
    }

    // ── Task 2: L4 open-loop proportional/min1 rate split unit tests ──

    /// PbProfile fixture for open-loop fixed (target_rps + max_in_flight).
    fn open_fixed_pb(target_rps: u32, max_in_flight: u32) -> pb::Profile {
        pb::Profile {
            target_rps: Some(target_rps),
            max_in_flight: Some(max_in_flight),
            ..Default::default()
        }
    }

    /// PbProfile fixture for open-loop curve (stages, no target_rps).
    fn open_curve_pb(stage_target: u32) -> pb::Profile {
        pb::Profile {
            max_in_flight: Some(stage_target),
            stages: vec![handicap_proto::v1::Stage {
                target: stage_target,
                duration_seconds: 5,
            }],
            ..Default::default()
        }
    }

    #[test]
    fn reduce_open_loop_fixed_uses_min1_with_weights() {
        // proportional_split_min1(30,[5,25])[0]=6, [1]=24 (Σ=30)
        let mut p = open_fixed_pb(30, 30);
        reduce_pool_profile(&mut p, 0, 2, 5, Some(&[5, 25]));
        assert_eq!(p.target_rps, Some(6)); // proportional_split_min1(30,[5,25])[0]
        let mut p1 = open_fixed_pb(30, 30);
        reduce_pool_profile(&mut p1, 1, 2, 25, Some(&[5, 25]));
        assert_eq!(p1.target_rps, Some(24)); // [1]; Σ=30
    }

    #[test]
    fn reduce_open_loop_fixed_min1_no_zero_heterogeneous() {
        // proportional_split(3,[1,25])=[0,3] but min1 → [1,2]
        let mut p = open_fixed_pb(3, 26);
        reduce_pool_profile(&mut p, 0, 2, 1, Some(&[1, 25]));
        assert_eq!(p.target_rps, Some(1)); // min1: small slot still gets ≥1
    }

    #[test]
    fn reduce_open_loop_curve_uses_proportional_with_weights() {
        // proportional_split(30,[5,25])[0]=5 (zero-share allowed for curve)
        let mut p = open_curve_pb(30);
        reduce_pool_profile(&mut p, 0, 2, 5, Some(&[5, 25]));
        assert_eq!(p.stages[0].target, 5); // proportional_split(30,[5,25])[0]
    }

    #[test]
    fn reduce_open_loop_none_is_legacy_shard_split() {
        // None arm = byte-identical legacy (regression guard)
        let mut p = open_fixed_pb(10, 6);
        reduce_pool_profile(&mut p, 0, 2, 3, None);
        assert_eq!(p.target_rps, Some(shard_split(10, 2, 0).1));
    }

    // ── Task 1: L5 closed-loop VU-curve pool guard — reduce_pool_profile ──

    #[test]
    fn reduce_pool_profile_scales_vu_stages_proportionally() {
        // peak 30, weights [5,25] (sum==peak so proportional_split(peak,w)[i]==w[i]).
        // worker 0 vu_count=5, worker 1 vu_count=25.
        // stage targets [30, 10]:
        //   stage[0]: proportional_split(30,[5,25])=[5,25] → w0=5, w1=25
        //   stage[1]: proportional_split(10,[5,25])=[2,8]  → w0=2, w1=8
        // Σ per stage == original target; max(w0 scaled) == vu_count=5 (R3).
        let mk = |stages: Vec<(u32, u32)>| pb::Profile {
            vu_stages: stages
                .into_iter()
                .map(|(t, d)| pb::Stage {
                    target: t,
                    duration_seconds: d,
                })
                .collect(),
            ..Default::default()
        };
        let weights = [5u32, 25u32];

        let mut w0 = mk(vec![(30, 10), (10, 10)]);
        reduce_pool_profile(&mut w0, 0, 2, 5, Some(&weights));
        assert_eq!(
            w0.vu_stages.iter().map(|s| s.target).collect::<Vec<_>>(),
            vec![5, 2],
            "worker0 peak stage == its weight (5); sub-peak proportional"
        );
        // max scaled stage == vu_count (slab size / offset parity, R3)
        assert_eq!(w0.vu_stages.iter().map(|s| s.target).max().unwrap(), 5);
        assert!(
            w0.max_in_flight.is_none(),
            "curve arm must NOT set max_in_flight"
        );

        let mut w1 = mk(vec![(30, 10), (10, 10)]);
        reduce_pool_profile(&mut w1, 1, 2, 25, Some(&weights));
        assert_eq!(
            w1.vu_stages.iter().map(|s| s.target).collect::<Vec<_>>(),
            vec![25, 8]
        );
        // Σ per stage == original stage target
        assert_eq!(w0.vu_stages[0].target + w1.vu_stages[0].target, 30);
        assert_eq!(w0.vu_stages[1].target + w1.vu_stages[1].target, 10);
    }

    #[test]
    fn reduce_pool_profile_curve_none_weights_even_split() {
        // force/legacy path: slot_weights None → shard_split even split.
        let mut p = pb::Profile {
            vu_stages: vec![pb::Stage {
                target: 10,
                duration_seconds: 5,
            }],
            ..Default::default()
        };
        reduce_pool_profile(&mut p, 0, 2, 5, None);
        assert_eq!(p.vu_stages[0].target, shard_split(10, 2, 0).1);
        assert!(p.max_in_flight.is_none());
    }

    #[test]
    fn reduce_pool_profile_single_worker_curve_noop() {
        // shard_count <= 1 → early return, vu_stages untouched (byte-identical, R11).
        let mut p = pb::Profile {
            vu_stages: vec![pb::Stage {
                target: 50,
                duration_seconds: 10,
            }],
            ..Default::default()
        };
        reduce_pool_profile(&mut p, 0, 1, 50, Some(&[50]));
        assert_eq!(p.vu_stages[0].target, 50, "shard_count==1 → unchanged");
    }

    #[test]
    fn nonpool_vu_curve_shard_split_peak_and_subpeak() {
        // Non-pool fan-out: slot_weights=None → each stage shard_split across N (R3).
        // peak stage (target=peak) scaled == shard_split(peak,N,i).1 == vu_count (R5);
        // sub-peak stage target < N → some workers 0-share (engine parks); Σ preserved.
        let stages = vec![
            pb::Stage {
                target: 2,
                duration_seconds: 5,
            }, // sub-peak: < N=3
            pb::Stage {
                target: 50,
                duration_seconds: 5,
            }, // peak
        ];
        let n = 3u32;
        let (mut sub_sum, mut peak_sum) = (0u32, 0u32);
        for i in 0..n {
            let mut p = pb::Profile {
                vu_stages: stages.clone(),
                ..Default::default()
            };
            let vu_count = shard_split(50, n, i).1; // register's slab size for worker i
            reduce_pool_profile(&mut p, i, n, vu_count, None);
            assert_eq!(
                p.vu_stages[1].target, vu_count,
                "peak stage == vu_count (slab size) for worker {i}"
            );
            sub_sum += p.vu_stages[0].target;
            peak_sum += p.vu_stages[1].target;
        }
        assert_eq!(sub_sum, 2, "sub-peak Σ preserved (some workers 0-share)");
        assert_eq!(peak_sum, 50, "peak Σ preserved");
    }

    #[tokio::test]
    async fn reserve_open_loop_slots_capacity_split() {
        // 2 workers cap [5, 25]; worker_cap=8 (pool_worker_cap for max_in_flight=8),
        // slot_total=8 (concurrency_demand=max_in_flight). The capacity_split of 8
        // across caps [5,25] is [5,3] (w0 capped at 5, w1 gets remaining 3).
        let coord = CoordinatorState::new(crate::store::connect("sqlite::memory:").await.unwrap());
        for (id, cap) in [("w0", 5u32), ("w1", 25u32)] {
            let (tx, _rx) = fake_tx();
            coord
                .pool_register_idle(id, tx, cap, "h".into(), false)
                .await;
        }
        match coord.reserve_idle_pool_capacity("run-x", 8, 8).await {
            PoolReservation::Reserved { workers, counts } => {
                assert_eq!(workers.len(), 2);
                // capacity_split(8,[5,25]): even 4/4 → w0 cap 5 ok (4<=5), w1 ok → [4,4]
                // Wait: shard_split(8,2,0)=(0,4), shard_split(8,2,1)=(4,4) → even 4/4 no overflow
                // capacity_split start: [4,4], w0 cap 5 >= 4 ok, w1 cap 25 >= 4 ok → [4,4]
                assert_eq!(counts, vec![(0, 4), (4, 4)]);
            }
            other => panic!("expected Reserved, got {other:?}"),
        }
    }

    // ── Task 1 (LAN L6): last_seen / pool_touch / pool_heartbeat_tick / evict ──
    //
    // Virtual-clock tests: `start_paused` is NOT used because sqlx's pool
    // management uses `tokio::time::timeout` internally — pausing the clock
    // before `connect()` causes the pool's acquire_timeout to fire on the first
    // `advance()`, producing PoolTimedOut (same footgun as watchdog test above).
    // Instead we connect with a live clock, then call `tokio::time::pause()` +
    // `advance()` — the DB connection is already open so no further pool acquire
    // is needed during the test body (REGISTRATION_DEADLINE pattern in this file).

    #[tokio::test]
    async fn pool_touch_advances_last_seen() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db);
        let (tx, _rx) = tokio::sync::mpsc::channel(32);
        coord
            .pool_register_idle("w1", tx, 10, "h".into(), false)
            .await;
        tokio::time::pause();
        tokio::time::advance(std::time::Duration::from_secs(5)).await;
        let before = coord.pool_snapshot(tokio::time::Instant::now()).await[0].last_seen_secs_ago;
        assert!(before >= 5, "before touch: {before}s >= 5s");
        coord.pool_touch("w1").await;
        let after = coord.pool_snapshot(tokio::time::Instant::now()).await[0].last_seen_secs_ago;
        assert_eq!(after, 0, "immediately after touch: 0s ago");
    }

    #[tokio::test]
    async fn stale_idle_evicted() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db);
        let (tx, _rx) = tokio::sync::mpsc::channel(32);
        coord
            .pool_register_idle("w1", tx, 10, "h".into(), false)
            .await;
        assert_eq!(coord.pool_idle_count().await, 1);
        tokio::time::pause();
        tokio::time::advance(std::time::Duration::from_secs(31)).await;
        coord
            .pool_heartbeat_tick(
                tokio::time::Instant::now(),
                std::time::Duration::from_secs(30),
            )
            .await;
        assert_eq!(
            coord.pool_idle_count().await,
            0,
            "stale idle worker evicted"
        );
    }

    /// An entry kept after a clean post-run stream close holds no sender (`tx` is
    /// `None`). The reaper must not evict it for that — only staleness may — or the
    /// worker's re-register lands on a fresh entry and loses operator control.
    async fn awaiting_entry_without_sender(coord: &CoordinatorState) {
        let (tx, _rx) = tokio::sync::mpsc::channel(32);
        coord
            .pool_register_idle("w1", tx, 10, "h".into(), false)
            .await;
        {
            let mut g = coord.pool.lock().await;
            let e = g.entries.get_mut("w1").unwrap();
            e.assigned_run = Some("r-done".into());
            e.awaiting_reregister = true;
            e.tx = None;
            e.label = Some("keep".into());
        }
    }

    /// Pool entry's `awaiting_reregister` (None = entry absent).
    async fn pool_entry_awaiting(coord: &CoordinatorState, wid: &str) -> Option<bool> {
        coord
            .pool
            .lock()
            .await
            .entries
            .get(wid)
            .map(|e| e.awaiting_reregister)
    }

    /// w0 registered in the pool and assigned to a fresh run; returns the run id,
    /// the registration generation, the handler's own sender clone (later tasks drop
    /// it) and the receiver (kept alive so pushes succeed).
    async fn pool_worker_in_run(
        coord: &CoordinatorState,
        db: &Db,
    ) -> (
        String,
        u64,
        WorkerTx,
        tokio::sync::mpsc::Receiver<Result<ServerMessage, Status>>,
    ) {
        let run_id = seed_run(db).await;
        let (tx0, rx0) = fake_tx();
        let stream_tx = tx0.clone();
        let generation = gen_of(
            coord
                .pool_register_idle("w0", tx0, 100, "host".into(), false)
                .await,
        );
        let reserved = coord.reserve_idle_pool(&run_id, 4).await;
        coord
            .enqueue(
                run_id.clone(),
                base_assignment(),
                reserved.len() as u32,
                4,
                None,
                LONG,
                LONG,
            )
            .await;
        coord
            .assign_pool_workers(&run_id, reserved, 600_000)
            .await
            .unwrap();
        (run_id, generation, stream_tx, rx0)
    }

    type PoolWorker = (
        String,
        u64,
        WorkerTx,
        tokio::sync::mpsc::Receiver<Result<ServerMessage, Status>>,
    );

    /// `w0` and `w1` registered in the pool and assigned to one fresh 2-worker run.
    /// Returns the run id and, per worker, (id, generation, handler sender, receiver).
    async fn two_pool_workers_in_run(
        coord: &CoordinatorState,
        db: &Db,
    ) -> (String, [PoolWorker; 2]) {
        let run_id = seed_run(db).await;
        let mut out = Vec::new();
        for wid in ["w0", "w1"] {
            let (tx, rx) = fake_tx();
            let stream_tx = tx.clone();
            let generation = gen_of(
                coord
                    .pool_register_idle(wid, tx, 100, "host".into(), false)
                    .await,
            );
            out.push((wid.to_string(), generation, stream_tx, rx));
        }
        let reserved = coord.reserve_idle_pool(&run_id, 4).await;
        assert_eq!(reserved.len(), 2);
        coord
            .enqueue(run_id.clone(), base_assignment(), 2, 4, None, LONG, LONG)
            .await;
        coord
            .assign_pool_workers(&run_id, reserved, 600_000)
            .await
            .unwrap();
        let w1 = out.pop().unwrap();
        let w0 = out.pop().unwrap();
        (run_id, [w0, w1])
    }

    async fn pool_finished_part(coord: &CoordinatorState, wid: &str) -> Option<bool> {
        coord
            .pool
            .lock()
            .await
            .entries
            .get(wid)
            .map(|e| e.finished_part)
    }

    #[tokio::test]
    async fn aborted_after_run_removed_counts_as_finished() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db.clone());
        let (run_id, generation, _stx, _rx) = pool_worker_in_run(&coord, &db).await;
        coord.cancel_dispatch_failed(&run_id).await;
        coord
            .record_phase(&run_id, "w0", pb::run_status::Phase::Aborted as i32, "")
            .await;
        coord.pool_stream_closed("w0", generation).await;
        assert_eq!(pool_entry_awaiting(&coord, "w0").await, Some(true));
    }

    #[tokio::test]
    async fn awaiting_entry_expires_after_grace() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db.clone());
        let (run_id, generation, _stx, _rx) = pool_worker_in_run(&coord, &db).await;
        coord
            .record_phase(&run_id, "w0", pb::run_status::Phase::Completed as i32, "")
            .await;
        tokio::time::pause();
        coord.pool_stream_closed("w0", generation).await;
        tokio::time::advance(Duration::from_secs(9)).await;
        tokio::task::yield_now().await;
        assert_eq!(pool_entry_awaiting(&coord, "w0").await, Some(true));
        tokio::time::advance(Duration::from_secs(2)).await;
        tokio::task::yield_now().await;
        assert_eq!(pool_entry_awaiting(&coord, "w0").await, None);
    }

    #[tokio::test]
    async fn old_timer_ignores_new_awaiting_generation() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db.clone());
        let (run_id, g1, _stx, _rx) = pool_worker_in_run(&coord, &db).await;
        coord
            .record_phase(&run_id, "w0", pb::run_status::Phase::Completed as i32, "")
            .await;
        tokio::time::pause();
        coord.pool_stream_closed("w0", g1).await;
        tokio::time::advance(Duration::from_secs(5)).await;
        let (tx2, _rx2) = fake_tx();
        let g2 = gen_of(
            coord
                .pool_register_idle("w0", tx2, 100, "host".into(), false)
                .await,
        );
        {
            let mut g = coord.pool.lock().await;
            let e = g.entries.get_mut("w0").unwrap();
            e.assigned_run = Some("r2".into());
            e.finished_part = true;
        }
        coord.pool_stream_closed("w0", g2).await;
        tokio::time::advance(Duration::from_millis(5500)).await;
        tokio::task::yield_now().await;
        assert_eq!(pool_entry_awaiting(&coord, "w0").await, Some(true));
        tokio::time::advance(Duration::from_secs(5)).await;
        tokio::task::yield_now().await;
        assert_eq!(pool_entry_awaiting(&coord, "w0").await, None);
    }

    #[tokio::test]
    async fn report_for_other_run_sets_no_flag() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db.clone());
        let (_run_id, generation, _stx, _rx) = pool_worker_in_run(&coord, &db).await;
        coord
            .record_phase(
                "other-run",
                "w0",
                pb::run_status::Phase::Completed as i32,
                "",
            )
            .await;
        assert_eq!(pool_finished_part(&coord, "w0").await, Some(false));
        coord.pool_stream_closed("w0", generation).await;
        assert_eq!(pool_entry_awaiting(&coord, "w0").await, None);
    }

    #[tokio::test]
    async fn non_member_report_sets_no_flag() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db.clone());
        let (run_id, _g0, _stx, _rx) = pool_worker_in_run(&coord, &db).await;
        let (tx9, _rx9) = fake_tx();
        let g9 = gen_of(
            coord
                .pool_register_idle("w9", tx9, 100, "host".into(), false)
                .await,
        );
        coord
            .pool
            .lock()
            .await
            .entries
            .get_mut("w9")
            .unwrap()
            .assigned_run = Some(run_id.clone());
        coord
            .record_phase(&run_id, "w9", pb::run_status::Phase::Completed as i32, "")
            .await;
        assert_eq!(pool_finished_part(&coord, "w9").await, Some(false));
        coord.pool_stream_closed("w9", g9).await;
        assert_eq!(pool_entry_awaiting(&coord, "w9").await, None);
    }

    #[tokio::test]
    async fn reregister_clears_finished_flag() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db.clone());
        let (run_id, _g, _stx, _rx) = pool_worker_in_run(&coord, &db).await;
        coord.pool_mark_finished(&run_id, "w0").await;
        assert_eq!(pool_finished_part(&coord, "w0").await, Some(true));
        let (tx, _rx2) = fake_tx();
        coord
            .pool_register_idle("w0", tx, 100, "host".into(), false)
            .await;
        assert_eq!(pool_finished_part(&coord, "w0").await, Some(false));
    }

    #[tokio::test]
    async fn failed_run_sibling_late_aborted_keeps_entry() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db.clone());
        let (run_id, [_w0, w1]) = two_pool_workers_in_run(&coord, &db).await;
        coord
            .pool_set_control("w1", None, None, Some(Some("keep".into())))
            .await
            .unwrap();
        coord
            .record_phase(&run_id, "w0", pb::run_status::Phase::Failed as i32, "boom")
            .await;
        coord
            .record_phase(&run_id, "w1", pb::run_status::Phase::Aborted as i32, "")
            .await;
        coord.pool_stream_closed("w1", w1.1).await;
        assert_eq!(pool_entry_awaiting(&coord, "w1").await, Some(true));
        let label = coord
            .pool
            .lock()
            .await
            .entries
            .get("w1")
            .unwrap()
            .label
            .clone();
        assert_eq!(label.as_deref(), Some("keep"));
    }

    #[tokio::test]
    async fn self_abort_sibling_keeps_entry() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db.clone());
        let (run_id, [w0, w1]) = two_pool_workers_in_run(&coord, &db).await;
        coord
            .record_phase(&run_id, "w0", pb::run_status::Phase::Aborted as i32, "left")
            .await;
        coord
            .record_phase(&run_id, "w1", pb::run_status::Phase::Aborted as i32, "")
            .await;
        coord.pool_stream_closed("w1", w1.1).await;
        coord.pool_stream_closed("w0", w0.1).await;
        assert_eq!(pool_entry_awaiting(&coord, "w1").await, Some(true));
        assert_eq!(pool_entry_awaiting(&coord, "w0").await, None);
    }

    #[tokio::test]
    async fn two_pool_workers_controller_abort_keeps_both() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db.clone());
        let (run_id, [w0, w1]) = two_pool_workers_in_run(&coord, &db).await;
        assert!(matches!(
            coord.abort(&run_id).await,
            AbortOutcome::Marked { .. }
        ));
        for wid in ["w0", "w1"] {
            coord
                .record_phase(&run_id, wid, pb::run_status::Phase::Aborted as i32, "")
                .await;
        }
        coord.pool_stream_closed("w0", w0.1).await;
        coord.pool_stream_closed("w1", w1.1).await;
        assert_eq!(pool_entry_awaiting(&coord, "w0").await, Some(true));
        assert_eq!(pool_entry_awaiting(&coord, "w1").await, Some(true));
    }

    /// The run's `done` token (cloned while the run is still in the map).
    async fn run_done_token(coord: &CoordinatorState, run_id: &str) -> CancellationToken {
        coord
            .runs
            .lock()
            .await
            .get(run_id)
            .expect("run must be in the map")
            .done
            .clone()
    }

    async fn run_present(coord: &CoordinatorState, run_id: &str) -> bool {
        coord.runs.lock().await.contains_key(run_id)
    }

    /// A fresh run expecting `n` direct (non-pool) workers `w0..`, all registered.
    /// Returns the run id and the receivers (kept alive so sends succeed).
    async fn run_with_workers(
        coord: &CoordinatorState,
        db: &Db,
        n: u32,
    ) -> (
        String,
        Vec<tokio::sync::mpsc::Receiver<Result<ServerMessage, Status>>>,
    ) {
        let run_id = seed_run(db).await;
        coord
            .enqueue(run_id.clone(), base_assignment(), n, 4, None, LONG, LONG)
            .await;
        let mut rxs = Vec::new();
        for i in 0..n {
            let (tx, rx) = fake_tx();
            coord.register(&run_id, &format!("w{i}"), tx).await;
            rxs.push(rx);
        }
        (run_id, rxs)
    }

    /// Every sender is gone: drain what was already delivered, then the next
    /// receive must report the channel closed (not time out).
    async fn assert_response_closed(
        rx: &mut tokio::sync::mpsc::Receiver<Result<ServerMessage, Status>>,
    ) {
        while rx.try_recv().is_ok() {}
        let next = tokio::time::timeout(Duration::from_secs(1), rx.recv()).await;
        assert!(
            matches!(next, Ok(None)),
            "response stream must close once the worker reported its end phase"
        );
    }

    #[tokio::test]
    async fn run_removed_after_completed_single() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db.clone());
        let (run_id, _rxs) = run_with_workers(&coord, &db, 1).await;
        let done = run_done_token(&coord, &run_id).await;
        coord
            .record_phase(&run_id, "w0", pb::run_status::Phase::Completed as i32, "")
            .await;
        assert!(!run_present(&coord, &run_id).await);
        assert!(done.is_cancelled());
    }

    #[tokio::test]
    async fn run_removed_after_completed_two_workers() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db.clone());
        let (run_id, _rxs) = run_with_workers(&coord, &db, 2).await;
        let done = run_done_token(&coord, &run_id).await;
        coord
            .record_phase(&run_id, "w0", pb::run_status::Phase::Completed as i32, "")
            .await;
        assert!(run_present(&coord, &run_id).await, "sibling still running");
        assert!(!done.is_cancelled());
        coord
            .record_phase(&run_id, "w1", pb::run_status::Phase::Completed as i32, "")
            .await;
        assert!(!run_present(&coord, &run_id).await);
        assert!(done.is_cancelled());
    }

    #[tokio::test]
    async fn run_removed_after_failed() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db.clone());
        let (run_id, _rxs) = run_with_workers(&coord, &db, 2).await;
        let done = run_done_token(&coord, &run_id).await;
        coord
            .record_phase(&run_id, "w0", pb::run_status::Phase::Failed as i32, "boom")
            .await;
        assert!(!run_present(&coord, &run_id).await);
        assert!(done.is_cancelled());
    }

    #[tokio::test]
    async fn run_removed_after_controller_abort() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db.clone());
        let (run_id, _rxs) = run_with_workers(&coord, &db, 1).await;
        let done = run_done_token(&coord, &run_id).await;
        assert!(matches!(
            coord.abort(&run_id).await,
            AbortOutcome::Marked { .. }
        ));
        assert!(
            run_present(&coord, &run_id).await,
            "abort waits for Aborted"
        );
        coord
            .record_phase(&run_id, "w0", pb::run_status::Phase::Aborted as i32, "")
            .await;
        assert!(!run_present(&coord, &run_id).await);
        assert!(done.is_cancelled());
    }

    #[tokio::test]
    async fn run_removed_after_self_abort() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db.clone());
        let (run_id, _rxs) = run_with_workers(&coord, &db, 2).await;
        let done = run_done_token(&coord, &run_id).await;
        coord
            .record_phase(&run_id, "w0", pb::run_status::Phase::Aborted as i32, "left")
            .await;
        assert!(!run_present(&coord, &run_id).await);
        assert!(done.is_cancelled());
    }

    #[tokio::test]
    async fn run_removed_after_worker_disconnected() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db.clone());
        let (run_id, _rxs) = run_with_workers(&coord, &db, 2).await;
        let done = run_done_token(&coord, &run_id).await;
        coord.worker_disconnected(&run_id, "w0").await;
        assert!(!run_present(&coord, &run_id).await);
        assert!(done.is_cancelled());
    }

    #[tokio::test]
    async fn run_removed_after_fail_run_hung() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db.clone());
        let (run_id, _rxs) = run_with_workers(&coord, &db, 1).await;
        let done = run_done_token(&coord, &run_id).await;
        coord.fail_run_hung(&run_id, "stuck", "stuck").await;
        assert!(!run_present(&coord, &run_id).await);
        assert!(done.is_cancelled());
    }

    #[tokio::test]
    async fn run_removed_after_registration_deadline() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db.clone());
        let run_id = seed_run(&db).await;
        coord
            .enqueue(run_id.clone(), base_assignment(), 2, 4, None, LONG, LONG)
            .await;
        let (tx0, _rx0) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        let done = run_done_token(&coord, &run_id).await;
        coord.fail_incomplete_registration(&run_id).await;
        assert!(!run_present(&coord, &run_id).await);
        assert!(done.is_cancelled());
    }

    #[tokio::test]
    async fn worker_response_closes_after_terminal_report() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db.clone());
        let (run_id, generation, stream_tx, mut rx0) = pool_worker_in_run(&coord, &db).await;
        coord
            .record_phase(&run_id, "w0", pb::run_status::Phase::Completed as i32, "")
            .await;
        coord.pool_stream_closed("w0", generation).await;
        drop(stream_tx);
        assert_response_closed(&mut rx0).await;
    }

    #[tokio::test]
    async fn first_finisher_response_closes_before_sibling() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db.clone());
        let (run_id, [w0, _w1]) = two_pool_workers_in_run(&coord, &db).await;
        let (_, g0, stream_tx0, mut rx0) = w0;
        coord
            .record_phase(&run_id, "w0", pb::run_status::Phase::Completed as i32, "")
            .await;
        coord.pool_stream_closed("w0", g0).await;
        drop(stream_tx0);
        assert_response_closed(&mut rx0).await;
        assert!(run_present(&coord, &run_id).await, "w1 still running");
    }

    #[tokio::test]
    async fn duplicate_terminal_report_after_removal_is_noop() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db.clone());
        let (run_id, generation, _stx, _rx) = pool_worker_in_run(&coord, &db).await;
        coord
            .record_phase(&run_id, "w0", pb::run_status::Phase::Completed as i32, "")
            .await;
        coord.pool_stream_closed("w0", generation).await;
        coord
            .record_phase(&run_id, "w0", pb::run_status::Phase::Completed as i32, "")
            .await;
        assert_eq!(pool_entry_awaiting(&coord, "w0").await, Some(true));
        assert_eq!(
            runs::get(&db, &run_id).await.unwrap().unwrap().status,
            RunStatus::Completed
        );
    }

    #[tokio::test]
    async fn late_register_for_finished_run_is_norun() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db.clone());
        let (run_id, _rxs) = run_with_workers(&coord, &db, 1).await;
        coord
            .record_phase(&run_id, "w0", pb::run_status::Phase::Completed as i32, "")
            .await;
        let (tx, _rx) = fake_tx();
        let outcome = coord.register(&run_id, "w5", tx).await;
        assert!(matches!(outcome, RegisterOutcome::NoRun), "{outcome:?}");
    }

    #[tokio::test]
    async fn stream_closed_after_completed_keeps_entry() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db.clone());
        let (run_id, generation, _stx, _rx) = pool_worker_in_run(&coord, &db).await;
        coord
            .record_phase(&run_id, "w0", pb::run_status::Phase::Completed as i32, "")
            .await;
        coord.pool_stream_closed("w0", generation).await;
        assert_eq!(pool_entry_awaiting(&coord, "w0").await, Some(true));
    }

    #[tokio::test]
    async fn stream_closed_after_failed_keeps_entry() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db.clone());
        let (run_id, generation, _stx, _rx) = pool_worker_in_run(&coord, &db).await;
        coord
            .record_phase(&run_id, "w0", pb::run_status::Phase::Failed as i32, "boom")
            .await;
        coord.pool_stream_closed("w0", generation).await;
        assert_eq!(pool_entry_awaiting(&coord, "w0").await, Some(true));
    }

    #[tokio::test]
    async fn stream_closed_after_controller_requested_abort_keeps_entry() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db.clone());
        let (run_id, generation, _stx, _rx) = pool_worker_in_run(&coord, &db).await;
        assert!(matches!(
            coord.abort(&run_id).await,
            AbortOutcome::Marked { .. }
        ));
        coord
            .record_phase(&run_id, "w0", pb::run_status::Phase::Aborted as i32, "")
            .await;
        coord.pool_stream_closed("w0", generation).await;
        assert_eq!(pool_entry_awaiting(&coord, "w0").await, Some(true));
    }

    #[tokio::test]
    async fn stream_closed_after_self_abort_removes_entry() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db.clone());
        let (run_id, generation, _stx, _rx) = pool_worker_in_run(&coord, &db).await;
        coord
            .record_phase(&run_id, "w0", pb::run_status::Phase::Aborted as i32, "left")
            .await;
        coord.pool_stream_closed("w0", generation).await;
        assert_eq!(pool_entry_awaiting(&coord, "w0").await, None);
    }

    #[tokio::test]
    async fn stream_closed_with_only_started_removes_entry() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db.clone());
        let (_run_id, generation, _stx, _rx) = pool_worker_in_run(&coord, &db).await;
        coord.pool_stream_closed("w0", generation).await;
        assert_eq!(pool_entry_awaiting(&coord, "w0").await, None);
    }

    #[tokio::test]
    async fn awaiting_reregister_entry_not_evicted_without_sender() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db);
        awaiting_entry_without_sender(&coord).await;
        coord
            .pool_heartbeat_tick(
                tokio::time::Instant::now(),
                std::time::Duration::from_secs(30),
            )
            .await;
        let snap = coord.pool_snapshot(tokio::time::Instant::now()).await;
        assert_eq!(snap.len(), 1, "awaiting entry must survive a reaper sweep");
        assert_eq!(snap[0].label.as_deref(), Some("keep"));
    }

    #[tokio::test]
    async fn awaiting_reregister_entry_evicted_when_stale() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db);
        awaiting_entry_without_sender(&coord).await;
        coord
            .pool_heartbeat_tick(
                tokio::time::Instant::now() + std::time::Duration::from_secs(31),
                std::time::Duration::from_secs(30),
            )
            .await;
        assert!(
            coord
                .pool_snapshot(tokio::time::Instant::now())
                .await
                .is_empty(),
            "a worker that never re-registers is evicted by staleness"
        );
    }

    /// An old stream's close (or a stale reaper snapshot) carrying the previous
    /// generation must not touch a worker that re-registered under the same id.
    #[tokio::test]
    async fn stale_generation_close_keeps_newer_registration() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db);
        let (tx1, _rx1) = tokio::sync::mpsc::channel(32);
        let (tx2, _rx2) = tokio::sync::mpsc::channel(32);
        let g1 = gen_of(
            coord
                .pool_register_idle("w1", tx1, 10, "h".into(), false)
                .await,
        );
        let g2 = gen_of(
            coord
                .pool_register_idle("w1", tx2, 10, "h".into(), false)
                .await,
        );
        assert_ne!(g1, g2);
        coord.pool_evict_if_same("w1", g1).await;
        assert_eq!(coord.pool_idle_count().await, 1, "newer registration kept");
        coord.pool_stream_closed("w1", g1).await;
        assert_eq!(coord.pool_idle_count().await, 1, "stale close is a no-op");
        coord.pool_evict_if_same("w1", g2).await;
        assert_eq!(coord.pool_idle_count().await, 0, "own registration evicted");
    }

    /// A worker that finished its part and awaits re-register keeps no sender.
    #[tokio::test]
    async fn awaiting_entry_drops_sender() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db.clone());
        let (run_id, generation, _stx, _rx) = pool_worker_in_run(&coord, &db).await;
        coord
            .record_phase(&run_id, "w0", pb::run_status::Phase::Completed as i32, "")
            .await;
        coord.pool_stream_closed("w0", generation).await;
        let g = coord.pool.lock().await;
        let e = g.entries.get("w0").unwrap();
        assert!(e.awaiting_reregister);
        assert!(e.tx.is_none(), "awaiting entry must release its sender");
    }

    #[tokio::test]
    async fn reregister_clears_awaiting_and_keeps_control() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db);
        awaiting_entry_without_sender(&coord).await;
        let (tx2, _rx2) = tokio::sync::mpsc::channel(32);
        coord
            .pool_register_idle("w1", tx2, 10, "h".into(), false)
            .await;
        let g = coord.pool.lock().await;
        let e = g.entries.get("w1").unwrap();
        assert!(!e.awaiting_reregister);
        assert_eq!(e.assigned_run, None, "re-registered worker is idle again");
        assert_eq!(e.label.as_deref(), Some("keep"));
    }

    #[tokio::test]
    async fn fresh_idle_pinged_not_evicted() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db);
        let (tx, mut rx) = tokio::sync::mpsc::channel(32);
        coord
            .pool_register_idle("w1", tx, 10, "h".into(), false)
            .await;
        tokio::time::pause();
        tokio::time::advance(std::time::Duration::from_secs(10)).await; // < stale 30
        coord
            .pool_heartbeat_tick(
                tokio::time::Instant::now(),
                std::time::Duration::from_secs(30),
            )
            .await;
        assert_eq!(coord.pool_idle_count().await, 1, "fresh worker not evicted");
        // fresh worker got a Ping (tick_pings_all_entries)
        let msg = rx.try_recv().expect("ping pushed");
        let Some(super::ServerPayload::Ping(p)) = msg.unwrap().payload else {
            panic!("expected Ping payload");
        };
        assert!(p.sent_ms > 0);
    }

    #[tokio::test]
    async fn stale_busy_routes_worker_disconnected() {
        // Mirror pool_busy_disconnect_fails_run: register idle, reserve to a run
        // (busy), let it go stale, tick → run marked failed + pool entry gone.
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        let (tx, _rx) = fake_tx(); // keep _rx so assign_pool_workers send succeeds
        coord
            .pool_register_idle("w0", tx, 100, "host".into(), false)
            .await;
        let reserved = coord.reserve_idle_pool(&run_id, 4).await; // assigned_run=Some
        coord
            .enqueue(
                run_id.clone(),
                base_assignment(),
                reserved.len() as u32,
                4,
                None,
                LONG,
                LONG,
            )
            .await;
        coord
            .assign_pool_workers(&run_id, reserved, 600_000)
            .await
            .unwrap();
        // Advance past stale threshold and tick (synthetic future instant avoids
        // sqlx pool acquire-timeout from tokio::time::advance — see spec §B).
        coord
            .pool_heartbeat_tick(
                tokio::time::Instant::now() + Duration::from_secs(31),
                std::time::Duration::from_secs(30),
            )
            .await;
        assert_eq!(
            coord.pool_idle_count().await,
            0,
            "stale busy worker evicted"
        );
        assert_eq!(
            runs::get(&db, &run_id).await.unwrap().unwrap().status,
            RunStatus::Failed,
            "stale busy worker → run failed via worker_disconnected"
        );
    }

    #[tokio::test]
    async fn double_evict_idempotent() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db);
        let (tx, _rx) = tokio::sync::mpsc::channel(32);
        let generation = gen_of(
            coord
                .pool_register_idle("w1", tx, 10, "h".into(), false)
                .await,
        );
        tokio::time::pause();
        tokio::time::advance(std::time::Duration::from_secs(31)).await;
        coord
            .pool_heartbeat_tick(
                tokio::time::Instant::now(),
                std::time::Duration::from_secs(30),
            )
            .await;
        // Late stream-close after eviction → no panic, no-op.
        coord.pool_stream_closed("w1", generation).await;
        assert_eq!(coord.pool_idle_count().await, 0);
    }

    #[tokio::test]
    async fn empty_pool_tick_noop() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db);
        // No workers registered — tick must not panic.
        tokio::time::pause();
        coord
            .pool_heartbeat_tick(
                tokio::time::Instant::now(),
                std::time::Duration::from_secs(30),
            )
            .await;
        assert_eq!(coord.pool_idle_count().await, 0);
    }

    // ── Task 1 (LAN L7): PoolEntry 제어 3필드 + 가드 ripple + 대시보드 read-path ──

    #[tokio::test]
    async fn pool_register_idle_preserves_control_and_refreshes_tx() {
        let st = CoordinatorState::new(crate::store::connect("sqlite::memory:").await.unwrap());
        let (tx1, rx1) = tokio::sync::mpsc::channel(32);
        st.pool_register_idle("w1", tx1, 10, "h1".into(), false)
            .await;
        // operator sets control directly (mutator arrives in Task 3; here mutate under lock)
        {
            let mut g = st.pool.lock().await;
            let e = g.entries.get_mut("w1").unwrap();
            e.drained = true;
            e.capacity_override = Some(7);
            e.label = Some("office-pc".into());
            e.assigned_run = Some("r0".into());
        }
        // Drop tx1's receiver: if the entry still holds tx1 after re-register, is_closed()
        // would be true. Re-register with a FRESH tx2 whose receiver stays alive.
        drop(rx1);
        let (tx2, _rx2) = tokio::sync::mpsc::channel(32);
        let tx2_probe = tx2.clone();
        st.pool_register_idle("w1", tx2, 12, "h1b".into(), false)
            .await;
        let g = st.pool.lock().await;
        let e = g.entries.get("w1").unwrap();
        assert!(e.drained, "drain preserved across re-register");
        assert_eq!(e.capacity_override, Some(7), "override preserved");
        assert_eq!(e.label.as_deref(), Some("office-pc"), "label preserved");
        assert_eq!(e.assigned_run, None, "assigned_run reset to idle");
        assert_eq!(e.capacity_vus, 12, "declared capacity refreshed");
        assert_eq!(e.hostname, "h1b", "hostname refreshed");
        assert!(
            e.tx.as_ref().unwrap().same_channel(&tx2_probe),
            "tx refreshed to tx2"
        );
    }

    #[tokio::test]
    async fn pool_register_idle_default_fields_match_old_blind_insert() {
        let st = CoordinatorState::new(crate::store::connect("sqlite::memory:").await.unwrap());
        let (tx, _rx) = tokio::sync::mpsc::channel(32);
        st.pool_register_idle("w1", tx, 5, "h".into(), false).await;
        let g = st.pool.lock().await;
        let e = g.entries.get("w1").unwrap();
        assert!(!e.drained);
        assert_eq!(e.capacity_override, None);
        assert_eq!(e.label, None);
        assert_eq!(e.assigned_run, None); // == old blind-insert behavior
    }

    #[tokio::test]
    async fn effective_capacity_uses_override_then_declared() {
        let (tx, _rx) = tokio::sync::mpsc::channel(32);
        let e = PoolEntry {
            tx: Some(tx),
            generation: 1,
            capacity_vus: 25,
            hostname: "h".into(),
            assigned_run: None,
            last_seen: tokio::time::Instant::now(),
            drained: false,
            capacity_override: None,
            label: None,
            stable: false,
            awaiting_reregister: false,
            finished_part: false,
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
            clock_samples: VecDeque::new(),
        };
        assert_eq!(e.effective_capacity_vus(), 25);
        let e2 = PoolEntry {
            capacity_override: Some(5),
            ..e
        };
        assert_eq!(e2.effective_capacity_vus(), 5);
    }

    #[tokio::test]
    async fn drained_worker_excluded_from_capacity_paths() {
        let st = CoordinatorState::new(crate::store::connect("sqlite::memory:").await.unwrap());
        let mut _rxs = Vec::new(); // keep receivers alive so tx stays open
        for (id, cap) in [("w1", 10u32), ("w2", 10)] {
            let (tx, rx) = tokio::sync::mpsc::channel(32);
            st.pool_register_idle(id, tx, cap, "h".into(), false).await;
            _rxs.push(rx);
        }
        // both idle → achievable = 20
        assert_eq!(
            st.pool_achievable_capacity(100).await,
            PoolCapacity {
                idle: 2,
                counted: 2,
                achievable: 20
            }
        );
        // drain w1 + override w2 to 4
        {
            let mut g = st.pool.lock().await;
            g.entries.get_mut("w1").unwrap().drained = true;
            g.entries.get_mut("w2").unwrap().capacity_override = Some(4);
        }
        // now only w2 idle, effective 4
        assert_eq!(
            st.pool_achievable_capacity(100).await,
            PoolCapacity {
                idle: 1,
                counted: 1,
                achievable: 4
            }
        );
    }

    #[tokio::test]
    async fn drained_worker_excluded_from_reserve_idle_pool() {
        // w1 drained, w2 not — reserve_idle_pool should return only w2.
        let coord = CoordinatorState::new(crate::store::connect("sqlite::memory:").await.unwrap());
        let (tx1, _r1) = fake_tx();
        let (tx2, _r2) = fake_tx();
        coord
            .pool_register_idle("w1", tx1, 10, "h".into(), false)
            .await;
        coord
            .pool_register_idle("w2", tx2, 10, "h".into(), false)
            .await;
        {
            let mut g = coord.pool.lock().await;
            g.entries.get_mut("w1").unwrap().drained = true;
        }
        // cap=10 → room for both, but w1 is drained so only w2 should be reserved
        let reserved = coord.reserve_idle_pool("run-x", 10).await;
        assert_eq!(reserved.len(), 1, "drained w1 excluded; only w2 reserved");
        assert_eq!(reserved[0].0, "w2");
        // w1 (drained) stays with assigned_run=None; w2 is now assigned
        {
            let g = coord.pool.lock().await;
            assert!(
                g.entries.get("w1").unwrap().assigned_run.is_none(),
                "drained w1 was not reserved — assigned_run stays None"
            );
            assert_eq!(
                g.entries.get("w2").unwrap().assigned_run.as_deref(),
                Some("run-x"),
                "w2 was reserved"
            );
        }
    }

    #[tokio::test]
    async fn drained_worker_excluded_from_reserve_idle_pool_capacity() {
        // w1 drained (cap 10), w2 not (cap 10); worker_cap/slot_total cover both.
        // Only w2's capacity should be considered — achievable is 10, not 20.
        let coord = CoordinatorState::new(crate::store::connect("sqlite::memory:").await.unwrap());
        let (tx1, _r1) = fake_tx();
        let (tx2, _r2) = fake_tx();
        coord
            .pool_register_idle("w1", tx1, 10, "h".into(), false)
            .await;
        coord
            .pool_register_idle("w2", tx2, 10, "h".into(), false)
            .await;
        {
            let mut g = coord.pool.lock().await;
            g.entries.get_mut("w1").unwrap().drained = true;
        }
        // Request slot_total=10 which fits w2 alone; worker_cap=20 allows both if not drained.
        match coord.reserve_idle_pool_capacity("run-x", 20, 10).await {
            PoolReservation::Reserved { workers, counts } => {
                assert_eq!(workers.len(), 1, "drained w1 excluded; only w2 reserved");
                assert_eq!(workers[0].0, "w2");
                // w2 gets the full slot_total=10
                assert_eq!(counts, vec![(0, 10)]);
                // w1 (drained) stays unassigned; w2 is now assigned
                let g = coord.pool.lock().await;
                assert!(
                    g.entries.get("w1").unwrap().assigned_run.is_none(),
                    "drained w1 was not reserved — assigned_run stays None"
                );
                assert_eq!(
                    g.entries.get("w2").unwrap().assigned_run.as_deref(),
                    Some("run-x"),
                    "w2 was reserved"
                );
            }
            other => panic!("expected Reserved, got {other:?}"),
        }
    }

    // ── Task 3 (LAN L7): pool_set_control + pool_exclude ──

    #[tokio::test]
    async fn pool_set_control_partial_update_and_404() {
        let st = CoordinatorState::new(crate::store::connect("sqlite::memory:").await.unwrap());
        let (tx, _rx) = tokio::sync::mpsc::channel(32);
        st.pool_register_idle("w1", tx, 10, "h".into(), false).await;
        assert!(
            st.pool_set_control("w1", Some(true), Some(Some(5)), Some(Some("pc".into())))
                .await
                .unwrap()
        );
        {
            let g = st.pool.lock().await;
            let e = g.entries.get("w1").unwrap();
            assert!(e.drained);
            assert_eq!(e.capacity_override, Some(5));
            assert_eq!(e.label.as_deref(), Some("pc"));
        }
        // partial: only undrain; clear override; leave label
        assert!(
            st.pool_set_control("w1", Some(false), Some(None), None)
                .await
                .unwrap()
        );
        {
            let g = st.pool.lock().await;
            let e = g.entries.get("w1").unwrap();
            assert!(!e.drained);
            assert_eq!(e.capacity_override, None);
            assert_eq!(e.label.as_deref(), Some("pc"));
        }
        assert!(
            !st.pool_set_control("missing", Some(true), None, None)
                .await
                .unwrap(),
            "404 → false"
        );
    }

    #[tokio::test]
    async fn pool_exclude_idle_removes_and_busy_fails_run() {
        let st = CoordinatorState::new(crate::store::connect("sqlite::memory:").await.unwrap());
        let (tx, mut rx) = tokio::sync::mpsc::channel(32);
        st.pool_register_idle("w1", tx, 10, "h".into(), false).await;
        assert!(st.pool_exclude("w1", "maintenance").await);
        assert_eq!(st.pool_idle_count().await, 0, "removed from pool");
        // a Disconnect was pushed
        let msg = rx.try_recv().expect("Disconnect pushed");
        assert!(matches!(
            msg.unwrap().payload,
            Some(ServerPayload::Disconnect(_))
        ));
        assert!(!st.pool_exclude("missing", "x").await, "404 → false");
    }

    // ── Task 3 (LAN ops): try_send D1 hardenings ──

    #[tokio::test]
    async fn full_channel_skips_not_evicts() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db);
        let (tx, _rx) = tokio::sync::mpsc::channel(32);
        // Fill the bounded channel so the reaper's try_send returns Full.
        let filler = tx.clone();
        for _ in 0..32 {
            filler
                .try_send(Ok(ServerMessage { payload: None }))
                .expect("prefill");
        }
        coord
            .pool_register_idle("w1", tx, 10, "h".into(), false)
            .await;
        tokio::time::pause();
        tokio::time::advance(std::time::Duration::from_secs(10)).await; // fresh (< stale 30)
        coord
            .pool_heartbeat_tick(
                tokio::time::Instant::now(),
                std::time::Duration::from_secs(30),
            )
            .await;
        assert_eq!(
            coord.pool_idle_count().await,
            1,
            "Full channel → skip, not evict"
        );
    }

    #[tokio::test]
    async fn closed_channel_evicts() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db);
        let (tx, rx) = tokio::sync::mpsc::channel(32);
        coord
            .pool_register_idle("w1", tx, 10, "h".into(), false)
            .await;
        drop(rx); // close the channel → try_send returns Closed
        tokio::time::pause();
        tokio::time::advance(std::time::Duration::from_secs(10)).await; // fresh; eviction must come from Closed, not stale
        coord
            .pool_heartbeat_tick(
                tokio::time::Instant::now(),
                std::time::Duration::from_secs(30),
            )
            .await;
        assert_eq!(coord.pool_idle_count().await, 0, "Closed channel → evict");
    }

    // ── Task 2 (LAN ops persistence): pool override store + coordinator wiring ──

    #[tokio::test]
    async fn anonymous_worker_never_persists() {
        let st = CoordinatorState::new(crate::store::connect("sqlite::memory:").await.unwrap());
        let (tx, _rx) = tokio::sync::mpsc::channel(32);
        st.pool_register_idle("anon", tx, 10, "h".into(), false)
            .await; // stable=false
        assert!(
            st.pool_set_control("anon", Some(true), Some(Some(5)), Some(Some("x".into())))
                .await
                .unwrap()
        );
        // in-memory applied, but no DB row (byte-identical persistence path)
        assert_eq!(
            crate::store::pool_overrides::get_pool_override(&st.db, "anon")
                .await
                .unwrap(),
            None
        );
    }

    #[tokio::test]
    async fn stable_set_control_upserts_then_default_deletes() {
        let st = CoordinatorState::new(crate::store::connect("sqlite::memory:").await.unwrap());
        let (tx, _rx) = tokio::sync::mpsc::channel(32);
        st.pool_register_idle("w1", tx, 10, "h".into(), true).await;
        st.pool_set_control("w1", Some(true), Some(Some(7)), Some(Some("pc".into())))
            .await
            .unwrap();
        let o = crate::store::pool_overrides::get_pool_override(&st.db, "w1")
            .await
            .unwrap()
            .unwrap();
        assert!(o.drained && o.capacity_override == Some(7) && o.label.as_deref() == Some("pc"));
        // return to all-default → row deleted
        st.pool_set_control("w1", Some(false), Some(None), Some(None))
            .await
            .unwrap();
        assert_eq!(
            crate::store::pool_overrides::get_pool_override(&st.db, "w1")
                .await
                .unwrap(),
            None
        );
    }

    #[tokio::test]
    async fn stable_reattach_on_insert_after_restart() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let st = CoordinatorState::new(db.clone());
        let (tx, _rx) = tokio::sync::mpsc::channel(32);
        st.pool_register_idle("w1", tx, 10, "h".into(), true).await;
        st.pool_set_control("w1", Some(true), Some(Some(5)), None)
            .await
            .unwrap();
        // simulate controller restart with a warm DB: drop the in-memory entry, fresh state on same db.
        let st2 = CoordinatorState::new(db);
        let (tx2, _rx2) = tokio::sync::mpsc::channel(32);
        st2.pool_register_idle("w1", tx2, 10, "h".into(), true)
            .await; // INSERT → re-attach from DB
        let g = st2.pool.lock().await;
        let e = g.entries.get("w1").unwrap();
        assert!(e.drained, "drain re-attached from DB on cold register");
        assert_eq!(e.capacity_override, Some(5));
    }

    #[tokio::test]
    async fn warm_reconnect_does_not_reapply_db() {
        let st = CoordinatorState::new(crate::store::connect("sqlite::memory:").await.unwrap());
        let (tx, _rx) = tokio::sync::mpsc::channel(32);
        st.pool_register_idle("w1", tx, 10, "h".into(), true).await; // INSERT, no row → not drained
        // out-of-band: write a drained row to DB, but the entry is already live (warm).
        crate::store::pool_overrides::upsert_pool_override(&st.db, "w1", true, None, None)
            .await
            .unwrap();
        let (tx2, _rx2) = tokio::sync::mpsc::channel(32);
        st.pool_register_idle("w1", tx2, 12, "h".into(), true).await; // UPDATE branch → preserve in-memory
        let g = st.pool.lock().await;
        assert!(
            !g.entries.get("w1").unwrap().drained,
            "warm reconnect preserves in-memory, ignores DB"
        );
    }

    #[tokio::test]
    async fn exclude_leaves_override_row() {
        let st = CoordinatorState::new(crate::store::connect("sqlite::memory:").await.unwrap());
        let (tx, _rx) = tokio::sync::mpsc::channel(32);
        st.pool_register_idle("w1", tx, 10, "h".into(), true).await;
        st.pool_set_control("w1", Some(true), None, None)
            .await
            .unwrap();
        st.pool_exclude("w1", "maintenance").await;
        assert!(
            crate::store::pool_overrides::get_pool_override(&st.db, "w1")
                .await
                .unwrap()
                .is_some(),
            "exclude is a one-shot action; the persisted drain survives (R6)"
        );
    }

    #[tokio::test]
    async fn record_phase_failed_persists_worker_message() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        coord
            .enqueue(run_id.clone(), base_assignment(), 1, 4, None, LONG, LONG)
            .await;
        let (tx0, _r0) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        coord
            .record_phase(
                &run_id,
                "w0",
                pb::run_status::Phase::Failed as i32,
                "Http(\"connection refused\")",
            )
            .await;
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Failed);
        assert_eq!(row.message.as_deref(), Some("Http(\"connection refused\")"));
    }

    #[tokio::test]
    async fn record_phase_failed_empty_message_falls_back() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        coord
            .enqueue(run_id.clone(), base_assignment(), 1, 4, None, LONG, LONG)
            .await;
        let (tx0, _r0) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        coord
            .record_phase(&run_id, "w0", pb::run_status::Phase::Failed as i32, "")
            .await;
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.message.as_deref(), Some("worker w0 reported failure"));
    }

    #[tokio::test]
    async fn worker_disconnected_records_failure_message() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        coord
            .enqueue(run_id.clone(), base_assignment(), 1, 4, None, LONG, LONG)
            .await;
        let (tx0, _r0) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        // w0 is still in `Started` (non-terminal) phase → crash fail-fast.
        coord.worker_disconnected(&run_id, "w0").await;
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Failed);
        assert_eq!(
            row.message.as_deref(),
            Some("worker w0 disconnected before completing the run")
        );
    }

    #[tokio::test]
    async fn incomplete_registration_records_failure_message() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        // expected = 2 but only w0 registers → incomplete at deadline.
        coord
            .enqueue(run_id.clone(), base_assignment(), 2, 8, None, LONG, LONG)
            .await;
        let (tx0, _r0) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        coord.fail_incomplete_registration(&run_id).await;
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Failed);
        assert_eq!(
            row.message.as_deref(),
            Some("only 1/2 workers registered before the registration deadline")
        );
    }

    #[tokio::test]
    async fn fail_run_hung_fails_active_and_noops_terminal() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        coord
            .enqueue(run_id.clone(), base_assignment(), 1, 4, None, LONG, LONG)
            .await;
        let (tx0, mut r0) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;

        coord
            .fail_run_hung(&run_id, "stuck: no metrics", "hung")
            .await;
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Failed);
        assert_eq!(row.message.as_deref(), Some("stuck: no metrics"));
        assert!(r0.try_recv().is_ok(), "registered worker gets AbortRun");

        // 두 번째 호출 = terminal → no-op(메시지 클로버 안 함)
        coord
            .fail_run_hung(&run_id, "different reason", "hung")
            .await;
        let row2 = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(
            row2.message.as_deref(),
            Some("stuck: no metrics"),
            "terminal 비클로버"
        );
    }

    // ---- R8: 한 부하기 중단 = run 전체 중단 ----

    async fn two_worker_run(
        db: &Db,
    ) -> (
        CoordinatorState,
        String,
        tokio::sync::mpsc::Receiver<Result<ServerMessage, Status>>,
        tokio::sync::mpsc::Receiver<Result<ServerMessage, Status>>,
    ) {
        let run_id = seed_run(db).await;
        let coord = CoordinatorState::new(db.clone());
        coord
            .enqueue(run_id.clone(), base_assignment(), 2, 4, None, LONG, LONG)
            .await;
        let (tx0, r0) = fake_tx();
        let (tx1, r1) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        coord.register(&run_id, "w1", tx1).await;
        (coord, run_id, r0, r1)
    }

    fn is_abort(m: Result<ServerMessage, Status>) -> bool {
        matches!(m.unwrap().payload, Some(ServerPayload::Abort(_)))
    }

    const ABORTED: i32 = pb::run_status::Phase::Aborted as i32;

    #[tokio::test]
    async fn self_abort_fans_out_to_siblings_with_message() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id, mut r0, mut r1) = two_worker_run(&db).await;
        coord.record_phase(&run_id, "w0", ABORTED, "").await;
        assert!(is_abort(r1.try_recv().expect("형제에 Abort")));
        assert!(r0.try_recv().is_err(), "중단한 부하기 자신에겐 Abort 없음");
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Aborted);
        assert_eq!(
            row.message.as_deref(),
            Some("worker w0 stopped mid-run — run aborted (other workers stopped)")
        );
    }

    #[tokio::test]
    async fn self_abort_skips_terminal_sibling() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id, _r0, mut r1) = two_worker_run(&db).await;
        // w1 finishes first (run not terminal: w0 still running), then w0 self-aborts.
        coord
            .record_phase(&run_id, "w1", pb::run_status::Phase::Completed as i32, "")
            .await;
        coord.record_phase(&run_id, "w0", ABORTED, "").await;
        assert!(r1.try_recv().is_err(), "이미 끝난 형제엔 Abort 없음");
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Aborted);
        assert_eq!(
            row.message.as_deref(),
            Some("worker w0 stopped mid-run — run aborted")
        );
    }

    #[tokio::test]
    async fn self_abort_single_worker_message_has_no_sibling_suffix() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        coord
            .enqueue(run_id.clone(), base_assignment(), 1, 4, None, LONG, LONG)
            .await;
        let (tx0, _r0) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        coord.record_phase(&run_id, "w0", ABORTED, "").await;
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Aborted);
        assert_eq!(
            row.message.as_deref(),
            Some("worker w0 stopped mid-run — run aborted")
        );
    }

    #[tokio::test]
    async fn controller_abort_then_worker_aborted_keeps_null_message() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id, _r0, mut r1) = two_worker_run(&db).await;
        assert!(matches!(
            coord.abort(&run_id).await,
            AbortOutcome::Marked { .. }
        ));
        coord.record_phase(&run_id, "w0", ABORTED, "").await;
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Aborted);
        assert_eq!(row.message, None);
        assert!(is_abort(r1.try_recv().expect("abort() 몫 Abort 1개")));
        assert!(r1.try_recv().is_err(), "두 번째 fan-out 없음");
    }

    #[tokio::test]
    async fn prior_guarded_message_survives() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id, _r0, mut r1) = two_worker_run(&db).await;
        runs::mark_aborted_if_active(&db, &run_id, "X")
            .await
            .unwrap();
        coord.abort(&run_id).await;
        coord.record_phase(&run_id, "w0", ABORTED, "").await;
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Aborted);
        assert_eq!(row.message.as_deref(), Some("X"));
        assert!(is_abort(r1.try_recv().expect("abort() 몫 Abort 1개")));
        assert!(r1.try_recv().is_err(), "두 번째 fan-out 없음");
    }

    #[tokio::test]
    async fn prior_db_abort_without_coord_abort_keeps_message() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id, _r0, mut r1) = two_worker_run(&db).await;
        runs::mark_aborted_if_active(&db, &run_id, "X")
            .await
            .unwrap();
        coord.record_phase(&run_id, "w0", ABORTED, "").await;
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Aborted);
        assert_eq!(row.message.as_deref(), Some("X"));
        assert!(is_abort(
            r1.try_recv().expect("DB가 이미 terminal이어도 형제 중단")
        ));
    }

    #[tokio::test]
    async fn abort_flag_set_before_sends() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        coord
            .enqueue(run_id.clone(), base_assignment(), 2, 4, None, LONG, LONG)
            .await;
        let (tx0, _r0) = fake_tx();
        // w1: 용량 1 채널을 미리 채워 abort()의 전송이 막히게 한다.
        let (tx1, mut r1) = tokio::sync::mpsc::channel(1);
        tx1.send(Ok(ServerMessage { payload: None })).await.unwrap();
        coord.register(&run_id, "w0", tx0).await;
        coord.register(&run_id, "w1", tx1).await;

        let c2 = coord.clone();
        let rid = run_id.clone();
        let aborter = tokio::spawn(async move { c2.abort(&rid).await });
        tokio::time::sleep(Duration::from_millis(50)).await;

        tokio::time::timeout(
            Duration::from_secs(2),
            coord.record_phase(&run_id, "w0", ABORTED, ""),
        )
        .await
        .expect("record_phase가 막힘 = 표시가 전송 뒤");
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.message, None);

        // 정리: w1 수신자를 비워 abort()를 끝낸다.
        while let Ok(Some(_)) = tokio::time::timeout(Duration::from_millis(200), r1.recv()).await {}
        tokio::time::timeout(Duration::from_secs(2), aborter)
            .await
            .expect("abort() 종료")
            .unwrap();
    }

    async fn assert_non_member_phase_ignored(phase: i32) {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id, mut r0, mut r1) = two_worker_run(&db).await;
        let before = runs::get(&db, &run_id).await.unwrap().unwrap();
        coord.record_phase(&run_id, "intruder", phase, "boom").await;
        assert!(r0.try_recv().is_err(), "구성원 w0에 Abort 없음");
        assert!(r1.try_recv().is_err(), "구성원 w1에 Abort 없음");
        let after = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(after.status, before.status);
        assert_eq!(after.message, before.message);
        // 구성원의 정상 완료가 여전히 run을 끝낸다(무시한 보고가 run을 끝내지 않았다).
        let completed = pb::run_status::Phase::Completed as i32;
        coord.record_phase(&run_id, "w0", completed, "").await;
        coord.record_phase(&run_id, "w1", completed, "").await;
        let done = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(done.status, RunStatus::Completed);
    }

    #[tokio::test]
    async fn non_member_aborted_is_ignored() {
        assert_non_member_phase_ignored(ABORTED).await;
    }

    #[tokio::test]
    async fn non_member_failed_is_ignored() {
        assert_non_member_phase_ignored(pb::run_status::Phase::Failed as i32).await;
    }

    #[test]
    fn truncate_message_is_char_safe() {
        // ≤ cap: returned unchanged, no marker.
        assert_eq!(truncate_message("boom"), "boom");
        // exact boundary: len == cap → unchanged, no marker (guards the
        // off-by-one between nth(MAX) and "first MAX chars + marker").
        let at_cap = "x".repeat(MESSAGE_MAX_CHARS);
        assert_eq!(truncate_message(&at_cap), at_cap);
        assert!(!truncate_message(&at_cap).ends_with('…'));
        // > cap ASCII: first MAX chars + marker.
        let long = "x".repeat(MESSAGE_MAX_CHARS + 50);
        let out = truncate_message(&long);
        assert_eq!(out.chars().count(), MESSAGE_MAX_CHARS + 1);
        assert!(out.ends_with('…'));
        // > cap multibyte: must not panic, must stay valid UTF-8 (char boundary).
        let multi = "가".repeat(MESSAGE_MAX_CHARS + 50);
        let out = truncate_message(&multi);
        assert_eq!(out.chars().count(), MESSAGE_MAX_CHARS + 1);
        assert!(out.ends_with('…'));
    }

    // ── 「제외」 묘비 (spec R6) ──

    fn gen_of(r: IdleRegister) -> u64 {
        match r {
            IdleRegister::Registered { generation } => generation,
            IdleRegister::Tombstoned { reason } => panic!("unexpected tombstone: {reason}"),
        }
    }

    async fn register_w1(coord: &CoordinatorState) -> IdleRegister {
        let (tx, _rx) = tokio::sync::mpsc::channel(32);
        coord
            .pool_register_idle("w1", tx, 10, "h".into(), false)
            .await
    }

    #[tokio::test]
    async fn exclude_awaiting_leaves_tombstone_and_register_is_bounced() {
        let coord = CoordinatorState::new(crate::store::connect("sqlite::memory:").await.unwrap());
        awaiting_entry_without_sender(&coord).await;
        assert!(coord.pool_exclude("w1", "bye").await);
        assert_eq!(
            register_w1(&coord).await,
            IdleRegister::Tombstoned {
                reason: "bye".into()
            }
        );
        assert!(!coord.pool.lock().await.entries.contains_key("w1"));
        assert!(matches!(
            register_w1(&coord).await,
            IdleRegister::Registered { .. }
        ));
        assert!(coord.pool.lock().await.entries.contains_key("w1"));
    }

    #[tokio::test]
    async fn exclude_live_entry_leaves_no_tombstone() {
        let coord = CoordinatorState::new(crate::store::connect("sqlite::memory:").await.unwrap());
        let (tx, _rx) = tokio::sync::mpsc::channel(32);
        coord
            .pool_register_idle("w1", tx, 10, "h".into(), false)
            .await;
        assert!(coord.pool_exclude("w1", "bye").await);
        assert!(matches!(
            register_w1(&coord).await,
            IdleRegister::Registered { .. }
        ));
    }

    #[tokio::test]
    async fn exclude_closed_sender_leaves_tombstone() {
        let coord = CoordinatorState::new(crate::store::connect("sqlite::memory:").await.unwrap());
        let (tx, rx) = tokio::sync::mpsc::channel(32);
        coord
            .pool_register_idle("w1", tx, 10, "h".into(), false)
            .await;
        drop(rx);
        assert!(coord.pool_exclude("w1", "bye").await);
        assert_eq!(
            register_w1(&coord).await,
            IdleRegister::Tombstoned {
                reason: "bye".into()
            }
        );
    }

    #[tokio::test]
    async fn tombstone_expires_after_stale() {
        let coord = CoordinatorState::new(crate::store::connect("sqlite::memory:").await.unwrap());
        awaiting_entry_without_sender(&coord).await;
        assert!(coord.pool_exclude("w1", "bye").await);
        let created = tokio::time::Instant::now();
        coord
            .pool_heartbeat_tick(created + Duration::from_secs(31), Duration::from_secs(30))
            .await;
        assert!(
            coord.pool.lock().await.tombstones.contains_key("w1"),
            "stale(30 s)이 지나도 재연결 창(60 s) 안이면 남는다"
        );
        coord
            .pool_heartbeat_tick(created + Duration::from_secs(61), Duration::from_secs(30))
            .await;
        assert!(matches!(
            register_w1(&coord).await,
            IdleRegister::Registered { .. }
        ));
    }

    #[tokio::test]
    async fn tombstone_outlives_small_stale_for_reconnect_window() {
        let coord = CoordinatorState::new(crate::store::connect("sqlite::memory:").await.unwrap());
        awaiting_entry_without_sender(&coord).await;
        assert!(coord.pool_exclude("w1", "bye").await);
        coord
            .pool_heartbeat_tick(
                tokio::time::Instant::now() + Duration::from_secs(31),
                Duration::from_secs(6),
            )
            .await;
        assert!(matches!(
            register_w1(&coord).await,
            IdleRegister::Tombstoned { .. }
        ));
    }

    #[tokio::test]
    async fn fresh_tombstone_survives_heartbeat() {
        let coord = CoordinatorState::new(crate::store::connect("sqlite::memory:").await.unwrap());
        awaiting_entry_without_sender(&coord).await;
        assert!(coord.pool_exclude("w1", "bye").await);
        coord
            .pool_heartbeat_tick(
                tokio::time::Instant::now() + Duration::from_secs(29),
                Duration::from_secs(30),
            )
            .await;
        assert!(matches!(
            register_w1(&coord).await,
            IdleRegister::Tombstoned { .. }
        ));
    }

    #[tokio::test]
    async fn exclude_before_register_bounces() {
        let coord = CoordinatorState::new(crate::store::connect("sqlite::memory:").await.unwrap());
        awaiting_entry_without_sender(&coord).await;
        assert!(coord.pool_exclude("w1", "bye").await);
        assert!(matches!(
            register_w1(&coord).await,
            IdleRegister::Tombstoned { .. }
        ));
        assert!(coord.pool.lock().await.entries.is_empty());
    }

    #[tokio::test]
    async fn register_before_exclude_delivers_disconnect() {
        let coord = CoordinatorState::new(crate::store::connect("sqlite::memory:").await.unwrap());
        awaiting_entry_without_sender(&coord).await;
        let (tx, mut rx) = tokio::sync::mpsc::channel(32);
        gen_of(
            coord
                .pool_register_idle("w1", tx, 10, "h".into(), false)
                .await,
        );
        assert!(coord.pool_exclude("w1", "bye").await);
        let msg = rx.try_recv().expect("Disconnect delivered").unwrap();
        let Some(ServerPayload::Disconnect(d)) = msg.payload else {
            panic!("expected Disconnect, got {:?}", msg.payload);
        };
        assert_eq!(d.reason, "bye");
        assert!(coord.pool.lock().await.tombstones.is_empty());
        assert!(matches!(
            register_w1(&coord).await,
            IdleRegister::Registered { .. }
        ));
    }

    #[tokio::test]
    async fn double_exclude_awaiting_second_is_not_found() {
        let coord = CoordinatorState::new(crate::store::connect("sqlite::memory:").await.unwrap());
        awaiting_entry_without_sender(&coord).await;
        assert!(coord.pool_exclude("w1", "bye").await);
        assert!(!coord.pool_exclude("w1", "again").await);
        let g = coord.pool.lock().await;
        assert_eq!(g.tombstones.len(), 1);
        assert_eq!(g.tombstones.get("w1").unwrap().reason, "bye");
    }

    /// Pool-mode controller with worker token `t`, served on a random local port.
    async fn tombstone_test_server() -> (CoordinatorState, std::net::SocketAddr) {
        use pb::coordinator_server::CoordinatorServer;
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let st = CoordinatorState::new(db);
        st.set_pool_mode(true);
        st.set_worker_token(Some("t".to_string()));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let svc = CoordinatorService { state: st.clone() };
        tokio::spawn(async move {
            tonic::transport::Server::builder()
                .add_service(CoordinatorServer::new(svc))
                .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
                .await
        });
        (st, addr)
    }

    /// Open a stream and send an idle Register for `w1`. The request sender is
    /// returned so the caller keeps the inbound side open.
    async fn idle_register_stream(
        addr: std::net::SocketAddr,
        token: &str,
    ) -> (
        tokio::sync::mpsc::Sender<WorkerMessage>,
        tonic::Streaming<ServerMessage>,
    ) {
        use pb::coordinator_client::CoordinatorClient;
        let mut client = CoordinatorClient::connect(format!("http://{addr}"))
            .await
            .unwrap();
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        tx.send(WorkerMessage {
            payload: Some(WorkerPayload::Register(pb::Register {
                worker_id: "w1".into(),
                run_id: String::new(),
                capacity_vus: 10,
                hostname: "h".into(),
                stable_id: false,
                token: token.into(),
                records_body: false,
                reports_health: false,
                applies_clock_offset: false,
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
        let stream = client
            .channel(ReceiverStream::new(rx))
            .await
            .unwrap()
            .into_inner();
        (tx, stream)
    }

    #[tokio::test]
    async fn tombstoned_register_gets_disconnect_and_stream_ends() {
        let (st, addr) = tombstone_test_server().await;
        awaiting_entry_without_sender(&st).await;
        assert!(st.pool_exclude("w1", "bye").await);
        let (req_tx, mut stream) = idle_register_stream(addr, "t").await;
        let first = tokio::time::timeout(Duration::from_secs(5), stream.message())
            .await
            .expect("no server message")
            .unwrap()
            .expect("stream closed before any message");
        let Some(ServerPayload::Disconnect(d)) = first.payload else {
            panic!("expected Disconnect, got {:?}", first.payload);
        };
        assert_eq!(d.reason, "bye");
        let next = tokio::time::timeout(Duration::from_secs(2), stream.message()).await;
        assert!(matches!(next, Ok(Ok(None))), "stream must end: {next:?}");
        assert!(st.pool.lock().await.entries.is_empty(), "no pool entry");
        drop(req_tx);
    }

    #[tokio::test]
    async fn wrong_token_register_does_not_consume_tombstone() {
        let (st, addr) = tombstone_test_server().await;
        awaiting_entry_without_sender(&st).await;
        assert!(st.pool_exclude("w1", "bye").await);
        let (bad_tx, mut bad) = idle_register_stream(addr, "x").await;
        let first = tokio::time::timeout(Duration::from_secs(5), bad.message())
            .await
            .expect("no server message")
            .unwrap()
            .expect("stream closed before any message");
        let Some(ServerPayload::Abort(a)) = first.payload else {
            panic!("expected Abort, got {:?}", first.payload);
        };
        assert_eq!(a.reason, handicap_proto::AUTH_FAILED_REASON);
        assert!(st.pool.lock().await.tombstones.contains_key("w1"));
        drop(bad_tx);
        let (ok_tx, mut ok) = idle_register_stream(addr, "t").await;
        let first = tokio::time::timeout(Duration::from_secs(5), ok.message())
            .await
            .expect("no server message")
            .unwrap()
            .expect("stream closed before any message");
        assert!(
            matches!(first.payload, Some(ServerPayload::Disconnect(_))),
            "got {:?}",
            first.payload
        );
        drop(ok_tx);
    }

    // ---- 계단 자동 정지: 감시 작업 연결 (stage-auto-stop Task 8) ----

    use crate::stair::{AutoStopConfig, SaturationStopMode, StairConfig};

    const COMPLETED: i32 = pb::run_status::Phase::Completed as i32;
    /// 계단 하나 = 상승 1초 + 유지 20초.
    const STEP_S: i64 = 21;

    fn stair_cfg(auto_stop: Option<AutoStopConfig>) -> StairConfig {
        StairConfig {
            targets: vec![10, 20, 30, 40, 50],
            hold_seconds: 20,
            ramp_seconds: 1,
            discard_seconds: 5,
            p99_cap_ms: None,
            auto_stop,
        }
    }

    fn two_fails() -> Option<AutoStopConfig> {
        Some(AutoStopConfig {
            saturation: Some(SaturationStopMode::TwoFails),
            emergency: None,
        })
    }

    fn stair_assignment(cfg: StairConfig) -> PendingAssignment {
        let mut a = base_assignment();
        a.profile.vus = 0;
        a.profile.duration_seconds = 0;
        a.profile.max_in_flight = Some(100);
        a.profile.stages = crate::stair::expand_stair(&cfg)
            .iter()
            .map(|s| pb::Stage {
                target: s.target,
                duration_seconds: s.duration_seconds,
            })
            .collect();
        a.stair = Some(cfg);
        a
    }

    fn saturation_stop(decided_step: u32) -> StopInfo {
        StopInfo {
            kind: StopKind::Saturation,
            mode: Some(SaturationStopMode::TwoFails),
            first_bad_step: None,
            failed_steps: vec![decided_step - 1, decided_step],
            decided_step,
            judged_through: i64::from(decided_step),
            phase: None,
            decided_at_ms: 1_000,
            stopped_at_ms: 0,
            emergency: None,
            slot_limited: false,
        }
    }

    fn abort_reason(m: Result<ServerMessage, Status>) -> String {
        match m.unwrap().payload {
            Some(ServerPayload::Abort(a)) => a.reason,
            other => panic!("expected Abort, got {other:?}"),
        }
    }

    fn hdr_bytes(p99_us: u64) -> Vec<u8> {
        use hdrhistogram::serialization::{Serializer, V2Serializer};
        let mut h = crate::report::fresh_hist();
        h.record(p99_us).unwrap();
        let mut b = Vec::new();
        V2Serializer::new().serialize(&h, &mut b).unwrap();
        b
    }

    /// 초 [from, to]를 한 배치로 — 초마다 도착 60·완료 60, 오류는 `errors(ts)`.
    fn stair_batch(
        run_id: &str,
        w: &str,
        t0_ms: i64,
        from: i64,
        to: i64,
        errors: impl Fn(i64) -> u64,
    ) -> pb::MetricBatch {
        pb::MetricBatch {
            run_id: run_id.into(),
            worker_id: w.into(),
            windows: (from..=to)
                .map(|ts| pb::MetricWindow {
                    failure_kinds: None,
                    ts_second: ts,
                    step_id: "_all".into(),
                    count: 60,
                    error_count: errors(ts),
                    hdr_histogram: hdr_bytes(2000),
                    status_counts: Default::default(),
                    failed_hdr_histogram: None,
                    body_hdr_histogram: None,
                    body_failed_hdr_histogram: None,
                    failure_fields: None,
                })
                .collect(),
            open_loop_seconds: (from..=to)
                .map(|ts| pb::OpenLoopSecond {
                    ts_second: ts,
                    launched: 60,
                    completed: 60,
                    dropped: 0,
                })
                .collect(),
            open_loop_started_at_ms: t0_ms,
            ..Default::default()
        }
    }

    /// 계단 2·3(0부터)이 오류 50 %인 run의 오류 함수.
    fn steps_2_3_fail(t0_s: i64) -> impl Fn(i64) -> u64 {
        move |ts| match (ts - t0_s) / STEP_S {
            2 | 3 => 30,
            _ => 0,
        }
    }

    async fn stair_run(db: &Db, cfg: StairConfig, expected: u32) -> (CoordinatorState, String) {
        let run_id = seed_run(db).await;
        let coord = CoordinatorState::new(db.clone());
        coord
            .enqueue(
                run_id.clone(),
                stair_assignment(cfg),
                expected,
                0,
                None,
                LONG,
                LONG,
            )
            .await;
        (coord, run_id)
    }

    async fn register_with_share(
        coord: &CoordinatorState,
        run_id: &str,
        w: &str,
    ) -> tokio::sync::mpsc::Receiver<Result<ServerMessage, Status>> {
        let (tx, rx) = fake_tx();
        let RegisterOutcome::Assigned {
            shard_index,
            shard_count,
            vu_offset,
            vu_count,
            ..
        } = coord.register(run_id, w, tx).await
        else {
            panic!("expected Assigned");
        };
        coord
            .assignment_for(
                run_id,
                w,
                shard_index,
                shard_count,
                vu_offset,
                vu_count,
                None,
            )
            .await
            .expect("assignment");
        rx
    }

    #[tokio::test]
    async fn non_stair_run_has_no_monitor() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        coord
            .enqueue(run_id.clone(), base_assignment(), 1, 4, None, LONG, LONG)
            .await;
        assert!(coord.monitor_handle(&run_id).await.is_none());
    }

    #[tokio::test]
    async fn stair_run_always_has_monitor() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id) = stair_run(&db, stair_cfg(None), 1).await;
        assert!(coord.monitor_handle(&run_id).await.is_some());
        let both_off = Some(AutoStopConfig {
            saturation: None,
            emergency: None,
        });
        let (coord, run_id) = stair_run(&db, stair_cfg(both_off), 1).await;
        assert!(coord.monitor_handle(&run_id).await.is_some());
        let (coord, run_id) = stair_run(&db, stair_cfg(two_fails()), 1).await;
        assert!(coord.monitor_handle(&run_id).await.is_some());
    }

    #[tokio::test]
    async fn live_of_stair_and_non_stair() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id) = stair_run(&db, stair_cfg(two_fails()), 1).await;
        let live = coord.live_of(&run_id).await.expect("계단 run 요약");
        assert_eq!(live.step_states.len(), 5);
        assert!(
            live.step_states
                .iter()
                .all(|s| *s == crate::stair_live::LiveStepState::Pending)
        );
        assert_eq!(live.stop, None);

        let plain = seed_run(&db).await;
        coord
            .enqueue(plain.clone(), base_assignment(), 1, 4, None, LONG, LONG)
            .await;
        assert!(coord.live_of(&plain).await.is_none(), "계단 아닌 run");
        assert!(coord.live_of("no-such-run").await.is_none(), "없는 run");
    }

    #[tokio::test]
    async fn auto_stop_returns_filled_record() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id, _r0, _r1) = two_worker_run(&db).await;
        let s = coord
            .auto_stop(&run_id, saturation_stop(3))
            .await
            .expect("첫 정지는 기록을 돌려준다");
        assert!(s.stopped_at_ms > 0);
        assert_eq!(Some(s), coord.auto_stop_of(&run_id).await);
        assert!(coord.auto_stop(&run_id, saturation_stop(4)).await.is_none());
    }

    async fn run_metric_rows(db: &Db, run_id: &str, ts: i64) -> i64 {
        sqlx::query_scalar("SELECT COUNT(*) FROM run_metrics WHERE run_id = ? AND ts_second = ?")
            .bind(run_id)
            .bind(ts)
            .fetch_one(db)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn forward_after_db_write_in_order() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        coord
            .enqueue(run_id.clone(), base_assignment(), 1, 4, None, LONG, LONG)
            .await;
        let (tx0, _r0) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        let (handle, mut rx) = MonitorHandle::new();
        coord.set_monitor_for_test(&run_id, handle).await;

        let now_s = crate::store::now_ms().div_euclid(1000);
        for k in 0..3 {
            let ts = now_s - 10 + k;
            let b = stair_batch(&run_id, "w0", 0, ts, ts, |_| 0);
            let fut = ingest_and_forward(&coord, b);
            tokio::pin!(fut);
            // 송신이 DB 쓰기보다 먼저면 ingest가 DB를 기다리는 동안 감시가 배치를 받는다.
            let early = tokio::select! {
                biased;
                m = rx.recv() => Some(m.expect("channel open")),
                _ = &mut fut => None,
            };
            let early_seen = early.is_some();
            let msg = match early {
                Some(m) => m,
                None => rx.try_recv().expect("배치가 감시에 전달됨"),
            };
            let MonitorMsg::Batch(got) = msg else {
                panic!("Batch 기대");
            };
            assert_eq!(got.windows[0].ts_second, ts);
            assert_eq!(
                run_metric_rows(&db, &run_id, ts).await,
                1,
                "감시가 받을 때 그 행은 이미 DB에"
            );
            if early_seen {
                fut.await;
            }
        }
        coord.record_phase(&run_id, "w0", COMPLETED, "").await;
        match rx.try_recv().expect("end-phase 알림") {
            MonitorMsg::WorkerEnded { worker_id } => assert_eq!(worker_id, "w0"),
            _ => panic!("WorkerEnded 기대"),
        }
        assert!(rx.try_recv().is_err(), "그 뒤 메시지 없음");
    }

    #[tokio::test]
    async fn auto_stop_sets_flags_before_send() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        coord
            .enqueue(run_id.clone(), base_assignment(), 2, 4, None, LONG, LONG)
            .await;
        let (tx0, _r0) = fake_tx();
        // w1: 용량 1 채널을 미리 채워 auto_stop()의 전송이 막히게 한다.
        let (tx1, mut r1) = tokio::sync::mpsc::channel(1);
        tx1.send(Ok(ServerMessage { payload: None })).await.unwrap();
        coord.register(&run_id, "w0", tx0).await;
        coord.register(&run_id, "w1", tx1).await;

        let c2 = coord.clone();
        let rid = run_id.clone();
        let stopper = tokio::spawn(async move { c2.auto_stop(&rid, saturation_stop(3)).await });
        tokio::time::sleep(Duration::from_millis(50)).await;

        tokio::time::timeout(
            Duration::from_secs(2),
            coord.record_phase(&run_id, "w0", ABORTED, ""),
        )
        .await
        .expect("record_phase가 막힘 = 표시가 전송 뒤");
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.message, None, "R8 사유가 남지 않음");

        while let Ok(Some(_)) = tokio::time::timeout(Duration::from_millis(200), r1.recv()).await {}
        assert!(
            tokio::time::timeout(Duration::from_secs(2), stopper)
                .await
                .expect("auto_stop() 종료")
                .unwrap()
                .is_some()
        );
    }

    #[tokio::test]
    async fn auto_stop_reason_prefix() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id, mut r0, mut r1) = two_worker_run(&db).await;
        let before = crate::store::now_ms();
        assert!(coord.auto_stop(&run_id, saturation_stop(3)).await.is_some());
        let reason = abort_reason(r0.try_recv().expect("w0에 Abort"));
        assert!(reason.starts_with("auto stop:"), "{reason}");
        assert_eq!(
            reason,
            "auto stop: saturation at step 4 (failed steps 3, 4)"
        );
        assert!(abort_reason(r1.try_recv().expect("w1에 Abort")).starts_with("auto stop:"));
        let rec = coord.auto_stop_of(&run_id).await.expect("기록");
        assert!(rec.stopped_at_ms >= before, "stopped_at_ms = 송신 시각");
        assert_eq!(rec.decided_at_ms, 1_000, "decided_at_ms는 감시 값 그대로");
        // 두 번째 정지는 없다.
        assert!(coord.auto_stop(&run_id, saturation_stop(4)).await.is_none());
        assert!(r0.try_recv().is_err());
    }

    #[test]
    fn auto_stop_reason_emergency_names_phase() {
        let stop = StopInfo {
            kind: StopKind::Emergency,
            mode: None,
            failed_steps: vec![],
            decided_step: 2,
            judged_through: 1,
            phase: Some(crate::stair::BandKind::Ramp),
            decided_at_ms: 0,
            stopped_at_ms: 0,
            emergency: None,
            slot_limited: false,
            first_bad_step: None,
        };
        assert_eq!(
            auto_stop_reason(&stop),
            "auto stop: emergency at step 3 (ramp)"
        );
    }

    #[tokio::test]
    async fn auto_stop_after_external_abort_is_noop() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id, mut r0, mut r1) = two_worker_run(&db).await;
        assert!(matches!(
            coord.abort(&run_id).await,
            AbortOutcome::Marked { .. }
        ));
        assert!(is_abort(r0.try_recv().unwrap()));
        assert!(is_abort(r1.try_recv().unwrap()));
        assert!(coord.auto_stop(&run_id, saturation_stop(3)).await.is_none());
        assert!(coord.auto_stop_of(&run_id).await.is_none());
        assert!(r0.try_recv().is_err(), "추가 Abort 없음");
        assert!(r1.try_recv().is_err(), "추가 Abort 없음");
    }

    // ---- 중단된 run의 등록 차단 + 등록자 없는 중단의 즉시 정리 ----

    #[tokio::test]
    async fn abort_with_no_workers_removes_run() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        let cleanups = Arc::new(AtomicUsize::new(0));
        coord.set_dispatcher(Arc::new(CountingDispatcher {
            cleanups: cleanups.clone(),
        }));
        coord
            .enqueue(run_id.clone(), base_assignment(), 1, 4, None, LONG, LONG)
            .await;
        let done = run_done_token(&coord, &run_id).await;
        assert!(!done.is_cancelled());
        assert_eq!(coord.abort(&run_id).await, AbortOutcome::NotStarted);
        assert!(done.is_cancelled(), "감시(done)가 끝나야 한다");
        assert_eq!(cleanups.load(Ordering::SeqCst), 1, "정리는 정확히 한 번");
        let (tx, _rx) = fake_tx();
        assert!(matches!(
            coord.register(&run_id, "w0", tx).await,
            RegisterOutcome::NoRun
        ));
    }

    #[tokio::test]
    async fn abort_with_registered_worker_does_not_clean_up_itself() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        let cleanups = Arc::new(AtomicUsize::new(0));
        coord.set_dispatcher(Arc::new(CountingDispatcher {
            cleanups: cleanups.clone(),
        }));
        coord
            .enqueue(run_id.clone(), base_assignment(), 1, 4, None, LONG, LONG)
            .await;
        let (tx0, _r0) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        assert!(matches!(
            coord.abort(&run_id).await,
            AbortOutcome::Marked { .. }
        ));
        assert_eq!(
            cleanups.load(Ordering::SeqCst),
            0,
            "정리는 부하기의 Aborted 보고가 맡는다"
        );
        assert!(run_present(&coord, &run_id).await);
    }

    #[tokio::test]
    async fn late_worker_after_abort_is_refused() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        coord
            .enqueue(run_id.clone(), base_assignment(), 2, 4, None, LONG, LONG)
            .await;
        let (tx0, mut r0) = fake_tx();
        assert!(matches!(
            coord.register(&run_id, "w0", tx0).await,
            RegisterOutcome::Assigned { .. }
        ));
        assert_eq!(
            coord.abort(&run_id).await,
            AbortOutcome::Marked {
                registered: 1,
                expected: 2
            }
        );
        assert_eq!(abort_reason(r0.try_recv().unwrap()), "user requested abort");
        let (tx1, _r1) = fake_tx();
        assert!(matches!(
            coord.register(&run_id, "w1", tx1).await,
            RegisterOutcome::Aborted
        ));
        assert_eq!(
            coord.abort(&run_id).await,
            AbortOutcome::Marked {
                registered: 1,
                expected: 2
            }
        );
    }

    #[tokio::test]
    async fn reregister_after_abort_is_refused() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        coord
            .enqueue(run_id.clone(), base_assignment(), 1, 4, None, LONG, LONG)
            .await;
        let (tx0, _r0) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        assert!(matches!(
            coord.abort(&run_id).await,
            AbortOutcome::Marked { .. }
        ));
        let (tx0b, _r0b) = fake_tx();
        assert!(matches!(
            coord.register(&run_id, "w0", tx0b).await,
            RegisterOutcome::Aborted
        ));
    }

    #[tokio::test]
    async fn register_without_abort_is_unchanged() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        coord
            .enqueue(run_id.clone(), base_assignment(), 1, 4, None, LONG, LONG)
            .await;
        let (tx0, _r0) = fake_tx();
        assert!(matches!(
            coord.register(&run_id, "w0", tx0).await,
            RegisterOutcome::Assigned { first: true, .. }
        ));
        let (tx0b, _r0b) = fake_tx();
        assert!(matches!(
            coord.register(&run_id, "w0", tx0b).await,
            RegisterOutcome::Resend { .. }
        ));
        let (tx1, _r1) = fake_tx();
        assert!(matches!(
            coord.register(&run_id, "w1", tx1).await,
            RegisterOutcome::Reject
        ));
    }

    #[tokio::test]
    async fn auto_stop_does_not_block_register() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        coord
            .enqueue(run_id.clone(), base_assignment(), 2, 4, None, LONG, LONG)
            .await;
        let (tx0, _r0) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        assert!(coord.auto_stop(&run_id, saturation_stop(3)).await.is_some());
        let (tx1, _r1) = fake_tx();
        assert!(matches!(
            coord.register(&run_id, "w1", tx1).await,
            RegisterOutcome::Assigned { .. }
        ));
    }

    #[tokio::test]
    async fn assign_pool_workers_on_aborted_run_releases_reservation() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        let (tx0, _r0) = fake_tx();
        let (tx1, _r1) = fake_tx();
        coord
            .pool_register_idle("w0", tx0, 100, "h0".into(), false)
            .await;
        coord
            .pool_register_idle("w1", tx1, 100, "h1".into(), false)
            .await;
        let reserved = coord.reserve_idle_pool(&run_id, 4).await;
        assert_eq!(reserved.len(), 2);
        coord
            .enqueue(run_id.clone(), base_assignment(), 2, 4, None, LONG, LONG)
            .await;
        assert_eq!(coord.abort(&run_id).await, AbortOutcome::NotStarted);
        assert!(
            coord
                .assign_pool_workers(&run_id, reserved, 600_000)
                .await
                .is_err()
        );
        let snap = coord.pool_snapshot(tokio::time::Instant::now()).await;
        assert_eq!(snap.len(), 2);
        assert!(snap.iter().all(|w| w.assigned_run.is_none()), "{snap:?}");
    }

    #[tokio::test]
    async fn assignment_asks_for_health() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db);
        coord
            .enqueue(run_id.clone(), base_assignment(), 1, 4, None, LONG, LONG)
            .await;
        let (tx0, _r0) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        let (a, _streams, _setup) = coord
            .assignment_for(&run_id, "w0", 0, 1, 0, 4, None)
            .await
            .unwrap();
        assert!(a.wants_health);
    }

    #[tokio::test]
    async fn pool_assign_writes_member_rows_with_each_workers_flag() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        let (tx_old, _r0) = fake_tx();
        let (tx_new, _r1) = fake_tx();
        coord
            .pool_register_idle_with(
                "old",
                tx_old,
                100,
                "h0".into(),
                false,
                WorkerCaps {
                    reports_health: false,
                    ..WorkerCaps::CURRENT
                },
            )
            .await;
        coord
            .pool_register_idle_with("new", tx_new, 100, "h1".into(), false, WorkerCaps::CURRENT)
            .await;
        let reserved = coord.reserve_idle_pool(&run_id, 4).await;
        assert_eq!(reserved.len(), 2);
        coord
            .enqueue(run_id.clone(), base_assignment(), 2, 4, None, LONG, LONG)
            .await;
        coord
            .assign_pool_workers(&run_id, reserved, 600_000)
            .await
            .unwrap();
        let rows = crate::store::worker_health::run_workers(&db, &run_id)
            .await
            .unwrap();
        let got: Vec<(&str, bool, Option<&str>)> = rows
            .iter()
            .map(|r| {
                (
                    r.worker_id.as_str(),
                    r.reports_health,
                    r.hostname.as_deref(),
                )
            })
            .collect();
        assert_eq!(got, vec![("new", true, None), ("old", false, None)]);
    }

    async fn stream_register_rows(
        reports_health: bool,
    ) -> Vec<crate::store::worker_health::RunWorkerRow> {
        use pb::coordinator_client::CoordinatorClient;
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (st, run_id) = basis_run(&db, None).await;
        let url = serve_coordinator(st).await;
        let mut client = CoordinatorClient::connect(url).await.unwrap();
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        tx.send(WorkerMessage {
            payload: Some(WorkerPayload::Register(pb::Register {
                worker_id: "w-a".into(),
                run_id: run_id.clone(),
                capacity_vus: 0,
                hostname: String::new(),
                stable_id: false,
                token: String::new(),
                records_body: true,
                reports_health,
                applies_clock_offset: false,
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
        let mut stream = client
            .channel(ReceiverStream::new(rx))
            .await
            .unwrap()
            .into_inner();
        let first = tokio::time::timeout(Duration::from_secs(5), stream.message())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert!(matches!(first.payload, Some(ServerPayload::Assignment(_))));
        let rows = crate::store::worker_health::run_workers(&db, &run_id)
            .await
            .unwrap();
        drop(tx);
        rows
    }

    #[tokio::test]
    async fn stream_register_writes_member_row() {
        for flag in [false, true] {
            let rows = stream_register_rows(flag).await;
            assert_eq!(rows.len(), 1, "{rows:?}");
            assert_eq!(rows[0].worker_id, "w-a");
            assert_eq!(rows[0].reports_health, flag);
        }
    }

    #[tokio::test]
    async fn rejected_register_writes_no_member_row() {
        use pb::coordinator_client::CoordinatorClient;
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (st, run_id) = basis_run(&db, None).await;
        let (tx0, _r0) = fake_tx();
        assert!(matches!(
            st.register(&run_id, "w0", tx0).await,
            RegisterOutcome::Assigned { .. }
        ));
        st.note_run_member(&run_id, "w0", true, false, None).await;
        let url = serve_coordinator(st.clone()).await;
        let mut client = CoordinatorClient::connect(url).await.unwrap();
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        tx.send(WorkerMessage {
            payload: Some(WorkerPayload::Register(pb::Register {
                worker_id: "w1".into(),
                run_id: run_id.clone(),
                capacity_vus: 0,
                hostname: String::new(),
                stable_id: false,
                token: String::new(),
                records_body: true,
                reports_health: true,
                applies_clock_offset: false,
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
        let stream = client
            .channel(ReceiverStream::new(rx))
            .await
            .unwrap()
            .into_inner();
        expect_abort_then_end(stream, "run already started or fully sharded").await;
        let rows = crate::store::worker_health::run_workers(&db, &run_id)
            .await
            .unwrap();
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0].worker_id, "w0");
        drop(tx);
    }

    /// 실제 gRPC 스트림으로 `run_id`가 채워진 Register를 보낸다(토큰 `t`).
    async fn run_register_stream(
        addr: std::net::SocketAddr,
        run_id: &str,
        worker_id: &str,
    ) -> (
        tokio::sync::mpsc::Sender<WorkerMessage>,
        tonic::Streaming<ServerMessage>,
    ) {
        use pb::coordinator_client::CoordinatorClient;
        let mut client = CoordinatorClient::connect(format!("http://{addr}"))
            .await
            .unwrap();
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        tx.send(WorkerMessage {
            payload: Some(WorkerPayload::Register(pb::Register {
                worker_id: worker_id.into(),
                run_id: run_id.into(),
                capacity_vus: 10,
                hostname: "h".into(),
                stable_id: false,
                token: "t".into(),
                records_body: false,
                reports_health: false,
                applies_clock_offset: false,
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
        let stream = client
            .channel(ReceiverStream::new(rx))
            .await
            .unwrap()
            .into_inner();
        (tx, stream)
    }

    async fn expect_abort_then_end(mut stream: tonic::Streaming<ServerMessage>, reason: &str) {
        let first = tokio::time::timeout(Duration::from_secs(5), stream.message())
            .await
            .expect("no server message")
            .unwrap()
            .expect("stream closed before any message");
        let Some(ServerPayload::Abort(a)) = first.payload else {
            panic!("expected Abort, got {:?}", first.payload);
        };
        assert_eq!(a.reason, reason);
        let next = tokio::time::timeout(Duration::from_secs(5), stream.message())
            .await
            .expect("stream must end after the Abort");
        assert!(matches!(next, Ok(None)), "got {next:?}");
    }

    #[tokio::test]
    async fn register_for_unknown_run_gets_abort() {
        let (_st, addr) = tombstone_test_server().await;
        let (req_tx, stream) = run_register_stream(addr, "no-such-run", "w1").await;
        expect_abort_then_end(stream, "run is not active").await;
        drop(req_tx);
    }

    #[tokio::test]
    async fn register_for_aborted_run_gets_abort() {
        let (st, addr) = tombstone_test_server().await;
        let run_id = seed_run(&st.db).await;
        st.enqueue(run_id.clone(), base_assignment(), 2, 4, None, LONG, LONG)
            .await;
        let (tx0, _r0) = fake_tx();
        st.register(&run_id, "w0", tx0).await;
        assert!(matches!(
            st.abort(&run_id).await,
            AbortOutcome::Marked { .. }
        ));
        let (req_tx, stream) = run_register_stream(addr, &run_id, "w1").await;
        expect_abort_then_end(stream, "run aborted before assignment").await;
        drop(req_tx);
    }

    #[tokio::test]
    async fn abort_sets_external_abort() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id, _r0, _r1) = two_worker_run(&db).await;
        assert!(!coord.external_abort_of(&run_id).await);
        coord.abort(&run_id).await;
        assert!(coord.external_abort_of(&run_id).await);
    }

    #[tokio::test]
    async fn auto_stop_on_removed_run_is_noop() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db.clone());
        assert!(
            coord
                .auto_stop("no-such-run", saturation_stop(3))
                .await
                .is_none()
        );
        coord.add_suspended("no-such-run", 3).await; // 패닉 없음
    }

    #[tokio::test]
    async fn add_suspended_accumulates() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id, _r0, _r1) = two_worker_run(&db).await;
        coord.add_suspended(&run_id, 2).await;
        coord.add_suspended(&run_id, 3).await;
        assert_eq!(coord.suspended_of(&run_id).await, 5);
    }

    #[tokio::test]
    async fn monitor_task_ends_with_done() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id) = stair_run(&db, stair_cfg(two_fails()), 1).await;
        let handle = coord.monitor_handle(&run_id).await.expect("감시 있음");
        let (tx0, _r0) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        assert!(!handle.is_closed());
        // 마지막 워커 Completed = finalize → done 취소 → 감시 작업 끝(수신자 drop).
        coord.record_phase(&run_id, "w0", COMPLETED, "").await;
        tokio::time::timeout(Duration::from_secs(2), async {
            while !handle.is_closed() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("done 취소 뒤 감시 작업이 끝남");
    }

    /// 헤더까지 10 ms·본문까지 800 ms인 창으로 계단 0·1을 보낸 뒤 계단 0의 실행 중 판정.
    async fn live_step0_with_basis(basis: u32) -> crate::stair_live::LiveStepState {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        let mut cfg = stair_cfg(two_fails());
        cfg.p99_cap_ms = Some(500);
        let mut a = stair_assignment(cfg);
        a.profile.latency_basis = basis;
        coord
            .enqueue(run_id.clone(), a, 1, 0, None, LONG, LONG)
            .await;
        let _r0 = register_with_share(&coord, &run_id, "w0").await;
        let t0_s = crate::store::now_ms().div_euclid(1000) - 200;
        let mut b = stair_batch(
            &run_id,
            "w0",
            t0_s * 1000,
            t0_s,
            t0_s + STEP_S * 2 - 1,
            |_| 0,
        );
        for w in &mut b.windows {
            w.hdr_histogram = hdr_bytes(10_000);
            w.body_hdr_histogram = Some(hdr_bytes(800_000));
        }
        ingest_and_forward(&coord, b).await;
        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                let l = coord.live_of(&run_id).await.expect("요약");
                if l.step_states[0] != crate::stair_live::LiveStepState::Pending
                    && l.step_states[0] != crate::stair_live::LiveStepState::Measuring
                {
                    return l.step_states[0];
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("계단 0 판정")
    }

    #[tokio::test]
    async fn stair_monitor_follows_profile_latency_basis() {
        use crate::stair_live::LiveStepState;
        assert_eq!(live_step0_with_basis(0).await, LiveStepState::Ok);
        assert_ne!(live_step0_with_basis(1).await, LiveStepState::Ok);
    }

    #[tokio::test]
    async fn two_worker_stair_run_auto_stops() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id) = stair_run(&db, stair_cfg(two_fails()), 2).await;
        let mut r0 = register_with_share(&coord, &run_id, "w0").await;
        let mut r1 = register_with_share(&coord, &run_id, "w1").await;
        let t0_s = crate::store::now_ms().div_euclid(1000) - 200;
        let t0_ms = t0_s * 1000;
        let end3 = t0_s + STEP_S * 4 - 1;
        for w in ["w0", "w1"] {
            ingest_and_forward(
                &coord,
                stair_batch(&run_id, w, t0_ms, t0_s, end3, steps_2_3_fail(t0_s)),
            )
            .await;
        }
        for r in [&mut r0, &mut r1] {
            let m = tokio::time::timeout(Duration::from_secs(2), r.recv())
                .await
                .expect("Abort 수신")
                .expect("열린 채널");
            assert_eq!(
                abort_reason(m),
                "auto stop: saturation at step 4 (failed steps 3, 4)"
            );
        }
        let rec = coord.auto_stop_of(&run_id).await.expect("기록");
        assert_eq!(rec.decided_step, 3);
        assert_eq!(rec.failed_steps, vec![2, 3]);
        assert!(rec.stopped_at_ms >= rec.decided_at_ms);
        // 감시는 Abort를 보낸 `auto_stop()`이 돌아온 뒤에 기록을 요약에 싣는다 — 기다려 읽는다.
        let live = tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                if let Some(l) = coord.live_of(&run_id).await
                    && l.stop.is_some()
                {
                    return l;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("정지 기록이 실린 요약");
        let stop = live.stop.unwrap();
        assert!(stop.stopped_at_ms > 0);
        assert_eq!(stop, rec);
        assert!(!live.next_fail_stops);
    }

    /// 전 일정을 다 보낸 뒤 end-phase를 보고한 워커(자연 종료)는 포화 판정을 동결하지 않는다 —
    /// WorkerEnded가 그 워커의 마지막 배치 뒤에 도착해야 성립한다.
    #[tokio::test]
    async fn natural_worker_end_does_not_freeze() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id) = stair_run(&db, stair_cfg(two_fails()), 2).await;
        let _r0 = register_with_share(&coord, &run_id, "w0").await;
        let mut r1 = register_with_share(&coord, &run_id, "w1").await;
        let t0_s = crate::store::now_ms().div_euclid(1000) - 200;
        let t0_ms = t0_s * 1000;
        let last = t0_s + STEP_S * 5 - 1;
        // w0: 전 일정(5계단) → Completed.
        ingest_and_forward(
            &coord,
            stair_batch(&run_id, "w0", t0_ms, t0_s, last, steps_2_3_fail(t0_s)),
        )
        .await;
        coord.record_phase(&run_id, "w0", COMPLETED, "").await;
        // w1: 늦게 따라온다 — 계단 3 완결에서 포화 정지.
        let end3 = t0_s + STEP_S * 4 - 1;
        ingest_and_forward(
            &coord,
            stair_batch(&run_id, "w1", t0_ms, t0_s, end3, steps_2_3_fail(t0_s)),
        )
        .await;
        let m = tokio::time::timeout(Duration::from_secs(2), r1.recv())
            .await
            .expect("동결 없이 포화 정지 → w1에 Abort")
            .expect("열린 채널");
        assert_eq!(
            abort_reason(m),
            "auto stop: saturation at step 4 (failed steps 3, 4)"
        );
    }

    // ---- 계단 자동 정지: 미룬 finalize + 기록 영속 + verdict 가드 (Task 9) ----

    const FAILED: i32 = pb::run_status::Phase::Failed as i32;

    /// 두 워커 run(계단 아님 — 감시 없이 `auto_stop()`을 직접 부른다)을 자동 정지 상태로.
    /// 반환 = (coord, 정지 기록). 두 워커에 보낸 Abort는 비워 둔다.
    async fn auto_stopped_two_workers(db: &Db, run_id: &str) -> (CoordinatorState, StopInfo) {
        let coord = CoordinatorState::new(db.clone());
        coord
            .enqueue(
                run_id.to_string(),
                base_assignment(),
                2,
                4,
                None,
                LONG,
                LONG,
            )
            .await;
        let (tx0, mut r0) = fake_tx();
        let (tx1, mut r1) = fake_tx();
        coord.register(run_id, "w0", tx0).await;
        coord.register(run_id, "w1", tx1).await;
        assert!(coord.auto_stop(run_id, saturation_stop(3)).await.is_some());
        assert!(is_abort(r0.try_recv().expect("w0에 Abort")));
        assert!(is_abort(r1.try_recv().expect("w1에 Abort")));
        let stop = coord.auto_stop_of(run_id).await.expect("정지 기록");
        (coord, stop)
    }

    /// 한 초 한 스텝 창 — 요청 `count`개 중 `errors`개 오류.
    fn err_batch(run_id: &str, w: &str, ts: i64, count: u64, errors: u64) -> pb::MetricBatch {
        pb::MetricBatch {
            run_id: run_id.into(),
            worker_id: w.into(),
            windows: vec![pb::MetricWindow {
                failure_kinds: None,
                ts_second: ts,
                step_id: "s1".into(),
                count,
                error_count: errors,
                hdr_histogram: hdr_bytes(2000),
                status_counts: Default::default(),
                failed_hdr_histogram: None,
                body_hdr_histogram: None,
                body_failed_hdr_histogram: None,
                failure_fields: None,
            }],
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn auto_stop_waits_all_end_phase() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let (coord, stop) = auto_stopped_two_workers(&db, &run_id).await;
        coord.record_phase(&run_id, "w0", ABORTED, "").await;
        assert_eq!(
            coord.done_cancelled(&run_id).await,
            Some(false),
            "w0 Aborted만으로는 finalize 안 함(run 남음·done 미취소)"
        );
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert!(
            matches!(row.status, RunStatus::Pending | RunStatus::Running),
            "아직 활성: {:?}",
            row.status
        );
        coord.record_phase(&run_id, "w1", ABORTED, "").await;
        assert_eq!(coord.done_cancelled(&run_id).await, None, "finalize = 제거");
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Completed);
        assert!(row.ended_at.is_some());
        assert_eq!(
            row.auto_stop,
            Some(AutoStopRecord {
                stop: Some(stop),
                suspended_seconds: 0,
            })
        );
    }

    #[tokio::test]
    async fn auto_stop_all_completed_late_records_null_stop() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let (coord, _stop) = auto_stopped_two_workers(&db, &run_id).await;
        coord.record_phase(&run_id, "w0", COMPLETED, "").await;
        coord.record_phase(&run_id, "w1", COMPLETED, "").await;
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Completed);
        assert!(
            row.auto_stop.is_none(),
            "정지가 효과 없음 + 보류 0 → 기록 NULL"
        );
    }

    /// 정지가 효과 없이 전원 Completed여도 보류 초가 있으면 기록(stop: null)을 남긴다.
    #[tokio::test]
    async fn auto_stop_all_completed_with_suspended_records_null_stop() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let (coord, _stop) = auto_stopped_two_workers(&db, &run_id).await;
        coord.add_suspended(&run_id, 2).await;
        coord.record_phase(&run_id, "w0", COMPLETED, "").await;
        coord.record_phase(&run_id, "w1", COMPLETED, "").await;
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Completed);
        assert_eq!(
            row.auto_stop,
            Some(AutoStopRecord {
                stop: None,
                suspended_seconds: 2,
            })
        );
    }

    #[tokio::test]
    async fn auto_stop_mixed_completed_aborted_records_stop() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let (coord, stop) = auto_stopped_two_workers(&db, &run_id).await;
        coord.add_suspended(&run_id, 2).await;
        coord.record_phase(&run_id, "w0", COMPLETED, "").await;
        assert_eq!(coord.done_cancelled(&run_id).await, Some(false));
        coord.record_phase(&run_id, "w1", ABORTED, "").await;
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Completed);
        assert_eq!(
            row.auto_stop,
            Some(AutoStopRecord {
                stop: Some(stop),
                suspended_seconds: 2,
            })
        );
    }

    #[tokio::test]
    async fn auto_stop_with_failed_is_failed() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let (coord, _stop) = auto_stopped_two_workers(&db, &run_id).await;
        coord.record_phase(&run_id, "w0", ABORTED, "").await;
        coord.record_phase(&run_id, "w1", FAILED, "boom").await;
        assert_eq!(coord.done_cancelled(&run_id).await, None);
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Failed);
        assert!(row.auto_stop.is_none());
    }

    #[tokio::test]
    async fn external_abort_before_auto_stop_aborted() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id, _r0, _r1) = two_worker_run(&db).await;
        assert!(matches!(
            coord.abort(&run_id).await,
            AbortOutcome::Marked { .. }
        ));
        assert!(coord.auto_stop(&run_id, saturation_stop(3)).await.is_none());
        // 미룸 없음 — 첫 Aborted에서 지금처럼 finalize.
        coord.record_phase(&run_id, "w0", ABORTED, "").await;
        assert_eq!(coord.done_cancelled(&run_id).await, None);
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Aborted);
        assert!(row.auto_stop.is_none());
    }

    #[tokio::test]
    async fn external_abort_after_auto_stop_aborted() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let (coord, _stop) = auto_stopped_two_workers(&db, &run_id).await;
        coord.abort(&run_id).await;
        coord.record_phase(&run_id, "w0", ABORTED, "").await;
        assert_eq!(coord.done_cancelled(&run_id).await, Some(false));
        coord.record_phase(&run_id, "w1", ABORTED, "").await;
        assert_eq!(coord.done_cancelled(&run_id).await, None);
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Aborted);
        assert!(row.auto_stop.is_none());
    }

    /// R1: 자동 정지로 w0이 Aborted(미룸) → 사용자 중단 → w1이 자연 Completed. 전원 end-phase
    /// 트리거가 외부 중단과 무관해야 backstop까지 매달리지 않는다.
    #[tokio::test]
    async fn auto_stop_then_external_abort_then_natural_completed_finalizes_aborted() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let (coord, _stop) = auto_stopped_two_workers(&db, &run_id).await;
        coord.record_phase(&run_id, "w0", ABORTED, "").await;
        coord.abort(&run_id).await;
        coord.record_phase(&run_id, "w1", COMPLETED, "").await;
        assert_eq!(
            coord.done_cancelled(&run_id).await,
            None,
            "마지막 end-phase에서 즉시 finalize"
        );
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Aborted);
        assert!(row.auto_stop.is_none());
    }

    /// w1의 마지막 배치(w0의 Aborted 뒤에 도착)가 오류를 실어 verdict를 실패로 뒤집는다.
    /// 리포트는 요청 때마다 DB에서 다시 만들므로, 회귀를 잡는 것은 finalize 시점의 영속 verdict뿐.
    #[tokio::test]
    async fn sibling_last_flush_in_persisted_verdict() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run_criteria(
            &db,
            runs::Criteria {
                max_error_rate: Some(0.05),
                ..Default::default()
            },
        )
        .await;
        let (coord, _stop) = auto_stopped_two_workers(&db, &run_id).await;
        let ts = crate::store::now_ms().div_euclid(1000) - 5;
        ingest_and_forward(&coord, err_batch(&run_id, "w0", ts, 100, 0)).await;
        coord.record_phase(&run_id, "w0", ABORTED, "").await;
        ingest_and_forward(&coord, err_batch(&run_id, "w1", ts, 100, 50)).await;
        coord.record_phase(&run_id, "w1", ABORTED, "").await;
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Completed);
        let v = row.verdict.expect("verdict 영속");
        assert!(!v.passed, "w1 마지막 배치의 오류 25 % > 5 % → 실패");
    }

    #[tokio::test]
    async fn verdict_skipped_when_update_lost() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run_with_criteria(&db).await;
        let (coord, _stop) = auto_stopped_two_workers(&db, &run_id).await;
        coord.record_phase(&run_id, "w0", ABORTED, "").await;
        // finalize 전에 경합한 REST 중단.
        assert!(runs::abort_if_active(&db, &run_id).await.unwrap());
        coord.record_phase(&run_id, "w1", ABORTED, "").await;
        assert_eq!(coord.done_cancelled(&run_id).await, None);
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Aborted, "aborted 유지");
        assert!(row.verdict.is_none(), "UPDATE를 잃은 run엔 verdict 없음");
        assert!(row.auto_stop.is_none());
    }

    #[tokio::test]
    async fn suspended_only_natural_completion_records() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id, _r0, _r1) = two_worker_run(&db).await;
        coord.add_suspended(&run_id, 3).await;
        coord.record_phase(&run_id, "w0", COMPLETED, "").await;
        coord.record_phase(&run_id, "w1", COMPLETED, "").await;
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Completed);
        assert_eq!(
            row.auto_stop,
            Some(AutoStopRecord {
                stop: None,
                suspended_seconds: 3,
            })
        );
    }

    #[tokio::test]
    async fn auto_stop_drops_monitor_sender() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id) = stair_run(&db, stair_cfg(two_fails()), 1).await;
        let (tx0, _r0) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        assert!(coord.monitor_handle(&run_id).await.is_some());
        assert!(coord.auto_stop(&run_id, saturation_stop(3)).await.is_some());
        assert!(
            coord.monitor_handle(&run_id).await.is_none(),
            "정지 뒤 ingest는 감시에 배치를 보내지 않는다"
        );
    }

    // ---- Task 8: 옛 부하기 막기(본문까지 run) ----

    /// DB 행 기준 = `basis`, 메모리 표의 와이어 기준도 같게 enqueue한다.
    async fn basis_run(db: &Db, basis: Option<&str>) -> (CoordinatorState, String) {
        let scenario_yaml = "version: 1\nname: t\nsteps: []\n";
        let sc: handicap_engine::Scenario = serde_yaml::from_str(scenario_yaml).unwrap();
        let scenario = crate::store::scenarios::insert(db, &sc, scenario_yaml)
            .await
            .unwrap();
        let mut p = serde_json::json!({ "vus": 4, "duration_seconds": 1 });
        if let Some(b) = basis {
            p["latency_basis"] = serde_json::json!(b);
        }
        let profile: runs::Profile = serde_json::from_value(p).unwrap();
        let row = runs::insert(
            db,
            &scenario.id,
            scenario_yaml,
            &profile,
            &serde_json::json!({}),
            None,
        )
        .await
        .unwrap();
        let coord = CoordinatorState::new(db.clone());
        let mut a = base_assignment();
        a.profile.latency_basis = LatencyBasis::of(&profile).to_wire();
        coord
            .enqueue(row.id.clone(), a, 1, 4, None, LONG, LONG)
            .await;
        (coord, row.id)
    }

    fn one_window_batch(run_id: &str, worker_id: &str, body: bool) -> pb::MetricBatch {
        pb::MetricBatch {
            run_id: run_id.into(),
            worker_id: worker_id.into(),
            windows: vec![pb::MetricWindow {
                failure_kinds: None,
                ts_second: 100,
                step_id: "_all".into(),
                count: 1,
                error_count: 0,
                hdr_histogram: hdr_bytes(2000),
                status_counts: Default::default(),
                failed_hdr_histogram: Some(vec![]),
                body_hdr_histogram: body.then(|| hdr_bytes(3000)),
                body_failed_hdr_histogram: body.then(Vec::new),
                failure_fields: None,
            }],
            dropped: 5,
            ..Default::default()
        }
    }

    async fn count_rows(db: &Db, table: &str, run_id: &str) -> i64 {
        sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {table} WHERE run_id = ?"))
            .bind(run_id)
            .fetch_one(db)
            .await
            .unwrap()
    }

    async fn dropped_of(db: &Db, run_id: &str) -> i64 {
        sqlx::query_scalar("SELECT dropped FROM runs WHERE id = ?")
            .bind(run_id)
            .fetch_one(db)
            .await
            .unwrap()
    }

    #[test]
    fn old_worker_message_joins_ids() {
        assert_eq!(
            old_worker_message(&["a".to_string(), "b".to_string()]),
            "부하기 a, b이(가) 옛 버전이라 『본문 다 받을 때까지』를 잴 수 없습니다 — 그 부하기를 새 버전으로 올리거나 응답 시간 기준을 『헤더까지』로 실행하세요"
        );
    }

    const OLD_WORKER_TAIL: &str = " 옛 버전이라 『본문 다 받을 때까지』를 잴 수 없습니다 — 그 부하기를 새 버전으로 올리거나 응답 시간 기준을 『헤더까지』로 실행하세요";

    #[test]
    fn old_worker_message_names_first_five_and_counts_rest() {
        let ids: Vec<String> = (1..=7).map(|i| format!("w{i}")).collect();
        assert_eq!(
            old_worker_message(&ids),
            format!("부하기 w1, w2, w3, w4, w5 외 2개가{OLD_WORKER_TAIL}")
        );
        let five: Vec<String> = (1..=5).map(|i| format!("w{i}")).collect();
        assert_eq!(
            old_worker_message(&five),
            format!("부하기 w1, w2, w3, w4, w5이(가){OLD_WORKER_TAIL}")
        );
    }

    #[test]
    fn old_worker_message_clips_long_and_multibyte_ids() {
        let long = "x".repeat(65);
        let multi = "가".repeat(65);
        let exact = "y".repeat(64);
        let got = old_worker_message(&[long, multi, exact.clone()]);
        assert_eq!(
            got,
            format!(
                "부하기 {}…, {}…, {exact}이(가){OLD_WORKER_TAIL}",
                "x".repeat(64),
                "가".repeat(64)
            )
        );
    }

    #[test]
    fn old_worker_message_stays_under_message_cap() {
        let ids: Vec<String> = (0..10_000)
            .map(|i| format!("{i}{}", "가".repeat(500)))
            .collect();
        let got = old_worker_message(&ids);
        assert!(
            got.ends_with(&format!(" 외 9995개가{OLD_WORKER_TAIL}")),
            "{got}"
        );
        // "부하기 "(4) + 이름 5×65 + ", " 4×2 + " 외 9995개가"(9) + 꼬리
        let want = 4 + 5 * 65 + 4 * 2 + 9 + OLD_WORKER_TAIL.chars().count();
        assert_eq!(got.chars().count(), want);
        assert!(want <= MESSAGE_MAX_CHARS);
    }

    /// 이 run의 구성원이 아닌 부하기 이름으로 온 본문 칸 없는 묶음은 run을 실패시키지 않고 버린다.
    #[tokio::test]
    async fn body_run_batch_without_body_from_non_member_does_not_fail_run() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id) = basis_run(&db, Some("body")).await;
        let (tx0, mut r0) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;

        ingest_and_forward(&coord, one_window_batch(&run_id, "intruder", false)).await;
        assert_eq!(count_rows(&db, "run_metrics", &run_id).await, 0);
        assert_eq!(count_rows(&db, "run_metrics_body", &run_id).await, 0);
        assert_eq!(dropped_of(&db, &run_id).await, 0);
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Pending);
        assert!(coord.runs.lock().await.get(&run_id).is_some());
        assert!(r0.try_recv().is_err(), "구성원에게 AbortRun이 가면 안 된다");
    }

    async fn serve_coordinator(st: CoordinatorState) -> String {
        use pb::coordinator_server::CoordinatorServer;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let svc = CoordinatorService { state: st };
        tokio::spawn(async move {
            tonic::transport::Server::builder()
                .add_service(CoordinatorServer::new(svc))
                .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
                .await
        });
        format!("http://{addr}")
    }

    /// 등록하지 않은 스트림의 묶음은 받지 않는다 — 구성원 이름을 달고 와도 run을 실패시키지 못한다.
    #[tokio::test]
    async fn unregistered_stream_batch_is_ignored() {
        use pb::coordinator_client::CoordinatorClient;
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (st, run_id) = basis_run(&db, Some("body")).await;
        let (tx0, _r0) = fake_tx();
        st.register(&run_id, "w0", tx0).await;
        let url = serve_coordinator(st.clone()).await;
        let mut client = CoordinatorClient::connect(url).await.unwrap();
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        tx.send(WorkerMessage {
            payload: Some(WorkerPayload::MetricBatch(one_window_batch(
                &run_id, "w0", false,
            ))),
        })
        .await
        .unwrap();
        drop(tx);
        let mut stream = client
            .channel(ReceiverStream::new(rx))
            .await
            .unwrap()
            .into_inner();
        // 처리기가 입력 끝을 보고 끝나면 응답 스트림도 닫힌다 = 묶음 처리가 끝났다.
        while let Ok(Ok(Some(_))) =
            tokio::time::timeout(Duration::from_secs(5), stream.message()).await
        {}
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Pending);
        assert!(st.runs.lock().await.get(&run_id).is_some());
        assert_eq!(count_rows(&db, "run_metrics", &run_id).await, 0);
    }

    async fn rows_of_worker(db: &Db, run_id: &str, worker_id: &str) -> i64 {
        sqlx::query_scalar("SELECT COUNT(*) FROM run_metrics WHERE run_id = ? AND worker_id = ?")
            .bind(run_id)
            .bind(worker_id)
            .fetch_one(db)
            .await
            .unwrap()
    }

    /// 등록한 스트림이라도 다른 부하기 이름을 단 묶음은 받지 않는다.
    #[tokio::test]
    async fn registered_stream_batch_for_other_worker_is_ignored() {
        use pb::coordinator_client::CoordinatorClient;
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (st, run_id) = basis_run(&db, None).await;
        let url = serve_coordinator(st.clone()).await;
        let mut client = CoordinatorClient::connect(url).await.unwrap();
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        tx.send(WorkerMessage {
            payload: Some(WorkerPayload::Register(pb::Register {
                worker_id: "w-a".into(),
                run_id: run_id.clone(),
                capacity_vus: 0,
                hostname: String::new(),
                stable_id: false,
                token: String::new(),
                records_body: true,
                reports_health: false,
                applies_clock_offset: false,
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
        let mut stream = client
            .channel(ReceiverStream::new(rx))
            .await
            .unwrap()
            .into_inner();
        let first = tokio::time::timeout(Duration::from_secs(5), stream.message())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert!(matches!(first.payload, Some(ServerPayload::Assignment(_))));
        for w in ["w-b", "w-a"] {
            tx.send(WorkerMessage {
                payload: Some(WorkerPayload::MetricBatch(one_window_batch(
                    &run_id, w, false,
                ))),
            })
            .await
            .unwrap();
        }
        // 같은 스트림의 메시지는 차례대로 처리된다 — w-a 행이 보이면 w-b 묶음도 처리가 끝났다.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        while rows_of_worker(&db, &run_id, "w-a").await == 0 {
            assert!(
                tokio::time::Instant::now() < deadline,
                "w-a 묶음이 저장되지 않음"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(rows_of_worker(&db, &run_id, "w-b").await, 0);
        drop(tx);
    }

    #[tokio::test]
    async fn pool_workers_without_body_lists_only_old_ones() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db);
        let (t1, _r1) = fake_tx();
        let (t2, _r2) = fake_tx();
        let (t3, _r3) = fake_tx();
        coord
            .pool_register_idle_with(
                "old-b",
                t1,
                10,
                "h".into(),
                false,
                WorkerCaps {
                    records_body: false,
                    ..WorkerCaps::CURRENT
                },
            )
            .await;
        coord
            .pool_register_idle_with("new", t2, 10, "h".into(), false, WorkerCaps::CURRENT)
            .await;
        // 기존 함수 = 지금 버전 부하기.
        coord
            .pool_register_idle("plain", t3, 10, "h".into(), false)
            .await;
        let ids: Vec<String> = ["old-b", "new", "plain", "gone"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(coord.pool_workers_without_body(&ids).await, vec!["old-b"]);
    }

    #[tokio::test]
    async fn pool_workers_without_bundles_lists_only_old_ones() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db);
        let (t1, _r1) = fake_tx();
        let (t2, _r2) = fake_tx();
        let (t3, _r3) = fake_tx();
        coord
            .pool_register_idle_with(
                "old-z",
                t1,
                10,
                "h".into(),
                false,
                WorkerCaps {
                    accepts_setup_bundles: false,
                    ..WorkerCaps::CURRENT
                },
            )
            .await;
        coord
            .pool_register_idle_with("new", t2, 10, "h".into(), false, WorkerCaps::CURRENT)
            .await;
        coord
            .pool_register_idle_with(
                "old-a",
                t3,
                10,
                "h".into(),
                false,
                WorkerCaps {
                    accepts_setup_bundles: false,
                    ..WorkerCaps::CURRENT
                },
            )
            .await;
        let ids: Vec<String> = ["old-z", "new", "old-a", "gone"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(
            coord.pool_workers_without_bundles(&ids).await,
            vec!["old-a", "old-z"]
        );
    }

    fn clock_s(offset_ms: i64, rtt_ms: i64, at_ms: i64) -> clock::ClockSample {
        clock::ClockSample {
            offset_ms,
            err_ms: rtt_ms / 2 + 1,
            rtt_ms,
            at_ms,
        }
    }

    async fn register_idle_gen(
        coord: &CoordinatorState,
        worker_id: &str,
        applies_clock_offset: bool,
    ) -> (
        u64,
        tokio::sync::mpsc::Receiver<Result<ServerMessage, Status>>,
    ) {
        let (tx, rx) = fake_tx();
        (
            register_idle_with_tx(coord, worker_id, applies_clock_offset, tx).await,
            rx,
        )
    }

    async fn register_idle_with_tx(
        coord: &CoordinatorState,
        worker_id: &str,
        applies_clock_offset: bool,
        tx: WorkerTx,
    ) -> u64 {
        let IdleRegister::Registered { generation } = coord
            .pool_register_idle_with(
                worker_id,
                tx,
                100,
                "h".into(),
                false,
                WorkerCaps {
                    applies_clock_offset,
                    ..WorkerCaps::CURRENT
                },
            )
            .await
        else {
            panic!("tombstoned");
        };
        generation
    }

    async fn live_tx(coord: &CoordinatorState, id: &str) -> WorkerTx {
        coord.pool.lock().await.entries[id].tx.clone().unwrap()
    }

    fn pool_ring_len(g: &PoolState, worker_id: &str) -> usize {
        g.entries.get(worker_id).unwrap().clock_samples.len()
    }

    #[tokio::test]
    async fn pool_sample_from_old_generation_dropped() {
        let coord = CoordinatorState::new(crate::store::connect("sqlite::memory:").await.unwrap());
        let (g1, _r1) = register_idle_gen(&coord, "w", true).await;
        let (g2, _r2) = register_idle_gen(&coord, "w", true).await;
        assert_ne!(g1, g2);
        let now = crate::store::now_ms();
        coord
            .pool_note_clock_sample("w", g1, clock_s(5, 2, now))
            .await;
        assert_eq!(pool_ring_len(&*coord.pool.lock().await, "w"), 0);
        coord
            .pool_note_clock_sample("w", g2, clock_s(5, 2, now))
            .await;
        assert_eq!(pool_ring_len(&*coord.pool.lock().await, "w"), 1);
        // 풀에 없는 부하기는 무시.
        coord
            .pool_note_clock_sample("gone", g2, clock_s(5, 2, now))
            .await;
    }

    #[tokio::test]
    async fn pool_ring_keeps_last_eight() {
        let coord = CoordinatorState::new(crate::store::connect("sqlite::memory:").await.unwrap());
        let (g, _r) = register_idle_gen(&coord, "w", true).await;
        let now = crate::store::now_ms();
        coord
            .pool_note_clock_sample("w", g, clock_s(111, 1, now))
            .await;
        for i in 0..8 {
            coord
                .pool_note_clock_sample("w", g, clock_s(i, 5, now))
                .await;
        }
        assert_eq!(pool_ring_len(&*coord.pool.lock().await, "w"), 8);
        let tx = live_tx(&coord, "w").await;
        let offset = coord
            .pool_assign_info("w", &tx, now, 600_000)
            .await
            .clock_offset_ms;
        assert_eq!(offset, Some(7), "rtt 1 표본은 밀려남 — 같은 rtt 5 중 나중");
    }

    #[tokio::test]
    async fn reregister_clears_clock_samples() {
        let coord = CoordinatorState::new(crate::store::connect("sqlite::memory:").await.unwrap());
        let (g1, _r1) = register_idle_gen(&coord, "w", true).await;
        let now = crate::store::now_ms();
        for o in [10, 20, 30] {
            coord
                .pool_note_clock_sample("w", g1, clock_s(o, 3, now))
                .await;
        }
        let tx1 = live_tx(&coord, "w").await;
        assert_eq!(
            coord.pool_assign_info("w", &tx1, now, 600_000).await,
            PoolAssignInfo {
                reports_health: true,
                counts_connections: true,
                clock_offset_ms: Some(30),
                edge_ok: true
            }
        );
        let (_g2, _r2) = register_idle_gen(&coord, "w", true).await;
        let tx2 = live_tx(&coord, "w").await;
        assert_eq!(
            coord.pool_assign_info("w", &tx2, now, 600_000).await,
            PoolAssignInfo {
                reports_health: true,
                counts_connections: true,
                clock_offset_ms: None,
                edge_ok: false
            }
        );
    }

    /// 풀 부하기 하나를 등록·표본을 넣고 할당해 (보낸 시계 값, 기록한 `clock_applied_ms`)를 돌려준다.
    async fn assign_one_with_clock(
        applies_clock_offset: bool,
        samples: &[clock::ClockSample],
        clock_max_age_ms: i64,
    ) -> (Option<i64>, Option<i64>) {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        let (generation, mut rx) = register_idle_gen(&coord, "w", applies_clock_offset).await;
        for s in samples {
            coord.pool_note_clock_sample("w", generation, *s).await;
        }
        let reserved = coord.reserve_idle_pool(&run_id, 4).await;
        assert_eq!(reserved.len(), 1);
        coord
            .enqueue(run_id.clone(), base_assignment(), 1, 4, None, LONG, LONG)
            .await;
        coord
            .assign_pool_workers(&run_id, reserved, clock_max_age_ms)
            .await
            .unwrap();
        let sent = loop {
            match rx.try_recv().expect("assignment").unwrap().payload {
                Some(ServerPayload::Assignment(a)) => break a.clock_offset_ms,
                _ => continue,
            }
        };
        let rows = crate::store::worker_health::run_workers(&db, &run_id)
            .await
            .unwrap();
        assert_eq!(rows.len(), 1, "{rows:?}");
        (sent, rows[0].clock_applied_ms)
    }

    #[tokio::test]
    async fn assign_sends_best_fresh_offset_and_records_it() {
        let now = crate::store::now_ms();
        let samples = [
            clock_s(2000, 8, now - 3),
            clock_s(2010, 3, now - 2),
            clock_s(1990, 3, now - 1),
        ];
        assert_eq!(
            assign_one_with_clock(true, &samples, 600_000).await,
            (Some(1990), Some(1990))
        );
    }

    /// 예약한 뒤 같은 id가 새 스트림으로 다시 등록되면, 새 스트림의 표본은 옛 스트림(예약한 tx)
    /// 으로 가는 할당에 실리지 않는다.
    #[tokio::test]
    async fn assign_ignores_clock_of_reregistered_stream() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        let (g1, mut rx_a) = register_idle_gen(&coord, "w", true).await;
        let now = crate::store::now_ms();
        coord
            .pool_note_clock_sample("w", g1, clock_s(111, 2, now))
            .await;
        let reserved = coord.reserve_idle_pool(&run_id, 4).await;
        assert_eq!(reserved.len(), 1);
        let tx_a = reserved[0].1.clone();
        // 예약 뒤 다시 등록 — 새 세대·새 tx·새 표본(다른 값).
        let (tx_b, _rx_b) = fake_tx();
        let g2 = register_idle_with_tx(&coord, "w", true, tx_b.clone()).await;
        coord
            .pool_note_clock_sample("w", g2, clock_s(999, 1, now))
            .await;
        assert_eq!(
            coord
                .pool_assign_info("w", &tx_a, now, 600_000)
                .await
                .clock_offset_ms,
            None,
            "예약한 스트림은 더 이상 항목의 살아 있는 스트림이 아니다"
        );
        assert_eq!(
            coord
                .pool_assign_info("w", &tx_b, now, 600_000)
                .await
                .clock_offset_ms,
            Some(999)
        );
        coord
            .enqueue(run_id.clone(), base_assignment(), 1, 4, None, LONG, LONG)
            .await;
        let _ = coord.assign_pool_workers(&run_id, reserved, 600_000).await;
        let mut sent = None;
        while let Ok(m) = rx_a.try_recv() {
            if let Some(ServerPayload::Assignment(a)) = m.unwrap().payload {
                sent = Some(a.clock_offset_ms);
            }
        }
        if let Some(offset) = sent {
            assert_eq!(offset, None, "새 스트림의 값이 옛 스트림 할당에 실림");
        }
        let rows = crate::store::worker_health::run_workers(&db, &run_id)
            .await
            .unwrap();
        for r in rows {
            assert_eq!(r.clock_applied_ms, None);
        }
    }

    #[tokio::test]
    async fn assign_old_worker_sends_none() {
        let now = crate::store::now_ms();
        let samples = [clock_s(2000, 3, now)];
        assert_eq!(
            assign_one_with_clock(false, &samples, 600_000).await,
            (None, None)
        );
    }

    #[tokio::test]
    async fn assign_without_fresh_sample_sends_none() {
        assert_eq!(
            assign_one_with_clock(true, &[], 600_000).await,
            (None, None)
        );
        let now = crate::store::now_ms();
        let stale = [clock_s(2000, 3, now - 600_001)];
        assert_eq!(
            assign_one_with_clock(true, &stale, 600_000).await,
            (None, None)
        );
        assert_eq!(
            assign_one_with_clock(true, &stale, 1_800_000).await,
            (Some(2000), Some(2000)),
            "나이 상한은 인자를 따른다"
        );
    }

    /// run id를 실은 Register(첫 등록과 `Resend`)는 시계 값을 싣지도 기록하지도 않는다 —
    /// 같은 이름의 풀 항목에 새 표본이 있어도.
    #[tokio::test]
    async fn per_run_register_sends_no_clock() {
        use pb::coordinator_client::CoordinatorClient;
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (st, run_id) = basis_run(&db, None).await;
        let (g, _pr) = register_idle_gen(&st, "w-a", true).await;
        st.pool_note_clock_sample("w-a", g, clock_s(2000, 1, crate::store::now_ms()))
            .await;
        let url = serve_coordinator(st).await;
        let mut keep = Vec::new();
        for _ in 0..2 {
            let mut client = CoordinatorClient::connect(url.clone()).await.unwrap();
            let (tx, rx) = tokio::sync::mpsc::channel(4);
            tx.send(WorkerMessage {
                payload: Some(WorkerPayload::Register(pb::Register {
                    worker_id: "w-a".into(),
                    run_id: run_id.clone(),
                    capacity_vus: 0,
                    hostname: String::new(),
                    stable_id: false,
                    token: String::new(),
                    records_body: true,
                    reports_health: true,
                    applies_clock_offset: true,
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
            let mut stream = client
                .channel(ReceiverStream::new(rx))
                .await
                .unwrap()
                .into_inner();
            let first = tokio::time::timeout(Duration::from_secs(5), stream.message())
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            let Some(ServerPayload::Assignment(a)) = first.payload else {
                panic!("expected Assignment, got {:?}", first.payload);
            };
            assert_eq!(a.clock_offset_ms, None);
            keep.push((tx, stream));
        }
        let rows = crate::store::worker_health::run_workers(&db, &run_id)
            .await
            .unwrap();
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0].clock_applied_ms, None);
    }

    /// (c) run마다 띄우는 모드: 본문까지 run + 옛 부하기 = 실패, 헤더까지 run = 그대로.
    #[tokio::test]
    async fn reject_old_worker_fails_body_run_only() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, body_run) = basis_run(&db, Some("body")).await;
        let caps = |records_body| WorkerCaps {
            records_body,
            ..WorkerCaps::CURRENT
        };
        assert!(
            coord
                .reject_old_worker(&body_run, "w", caps(true))
                .await
                .is_none()
        );
        assert!(
            coord
                .reject_old_worker(&body_run, "w", caps(false))
                .await
                .is_some()
        );
        let row = runs::get(&db, &body_run).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Failed);
        assert_eq!(
            row.message.as_deref(),
            Some(old_worker_message(&["w".to_string()]).as_str())
        );
        assert!(coord.runs.lock().await.get(&body_run).is_none());

        let (coord, header_run) = basis_run(&db, None).await;
        assert!(
            coord
                .reject_old_worker(&header_run, "w", caps(false))
                .await
                .is_none()
        );
        let row = runs::get(&db, &header_run).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Pending);
        assert!(coord.runs.lock().await.get(&header_run).is_some());

        assert!(
            coord
                .reject_old_worker("no-such-run", "w", caps(false))
                .await
                .is_none()
        );
    }

    /// 사용자가 중단한 본문까지 run은 옛 부하기 검사가 건드리지 않는다 — 그 등록은 `register`의
    /// `Aborted` 가지(기존 중단 정리 경로)로 간다.
    #[tokio::test]
    async fn reject_old_worker_leaves_aborted_run_alone() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id) = basis_run(&db, Some("body")).await;
        let (tx0, _r0) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        assert!(matches!(
            coord.abort(&run_id).await,
            AbortOutcome::Marked { .. }
        ));
        let old = WorkerCaps {
            records_body: false,
            ..WorkerCaps::CURRENT
        };
        assert!(coord.reject_old_worker(&run_id, "w", old).await.is_none());
        assert!(coord.runs.lock().await.get(&run_id).is_some());
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_ne!(row.status, RunStatus::Failed);
    }

    /// 메모리 표에 없는 run의 본문 칸 없는 묶음: 본문까지 = 버림, 헤더까지 = 저장,
    /// 행 없음 = 저장(헤더까지로 봄), DB 읽기 실패 = 버림(기준을 모른다).
    #[test]
    fn drop_late_batch_without_body_table() {
        let cases: [(Result<Option<LatencyBasis>, &str>, bool); 4] = [
            (Ok(Some(LatencyBasis::Body)), true),
            (Ok(Some(LatencyBasis::Header)), false),
            (Ok(None), false),
            (Err("db closed"), true),
        ];
        for (stored, want) in cases {
            assert_eq!(drop_late_batch_without_body(&stored), want, "{stored:?}");
        }
    }

    /// (c) 스트림 처리기: 옛 부하기가 본문까지 run에 등록하면 AbortRun만 받는다.
    #[tokio::test]
    async fn old_worker_register_on_body_run_gets_abort_not_assignment() {
        use pb::coordinator_client::CoordinatorClient;
        use pb::coordinator_server::CoordinatorServer;
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (st, run_id) = basis_run(&db, Some("body")).await;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let svc = CoordinatorService { state: st.clone() };
        tokio::spawn(async move {
            tonic::transport::Server::builder()
                .add_service(CoordinatorServer::new(svc))
                .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
                .await
        });
        let mut client = CoordinatorClient::connect(format!("http://{addr}"))
            .await
            .unwrap();
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        tx.send(WorkerMessage {
            payload: Some(WorkerPayload::Register(pb::Register {
                worker_id: "w-old".into(),
                run_id: run_id.clone(),
                capacity_vus: 0,
                hostname: String::new(),
                stable_id: false,
                token: String::new(),
                records_body: false,
                reports_health: false,
                applies_clock_offset: false,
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
        let mut stream = client
            .channel(ReceiverStream::new(rx))
            .await
            .unwrap()
            .into_inner();
        let want = old_worker_message(&["w-old".to_string()]);
        let mut got = Vec::new();
        while let Ok(Ok(Some(m))) =
            tokio::time::timeout(Duration::from_secs(5), stream.message()).await
        {
            got.push(m.payload);
        }
        assert_eq!(got.len(), 1, "{got:?}");
        let Some(ServerPayload::Abort(a)) = &got[0] else {
            panic!("expected Abort, got {:?}", got[0]);
        };
        assert_eq!(a.run_id, run_id);
        assert_eq!(a.reason, want);
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Failed);
        assert_eq!(row.message.as_deref(), Some(want.as_str()));
        drop(tx);
    }

    /// (d) 받는 자리 + (e) 늦은 묶음.
    #[tokio::test]
    async fn body_run_batch_without_body_is_dropped_and_fails_run() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id) = basis_run(&db, Some("body")).await;
        let (tx0, mut r0) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        let (handle, mut mon_rx) = MonitorHandle::new();
        coord.set_monitor_for_test(&run_id, handle).await;

        ingest_and_forward(&coord, one_window_batch(&run_id, "w0", false)).await;
        assert_eq!(count_rows(&db, "run_metrics", &run_id).await, 0);
        assert_eq!(count_rows(&db, "run_metrics_body", &run_id).await, 0);
        assert_eq!(
            dropped_of(&db, &run_id).await,
            0,
            "묶음의 다른 값도 저장 안 함"
        );
        let want = old_worker_message(&["w0".to_string()]);
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Failed);
        assert_eq!(row.message.as_deref(), Some(want.as_str()));
        while let Ok(m) = mon_rx.try_recv() {
            assert!(!matches!(m, MonitorMsg::Batch(_)), "계단 감시에 전달됨");
        }
        let Ok(Ok(ServerMessage {
            payload: Some(ServerPayload::Abort(_)),
        })) = r0.try_recv()
        else {
            panic!("부하기가 AbortRun을 받아야 한다");
        };

        // (e) run은 이미 메모리 표에 없다.
        assert!(coord.runs.lock().await.get(&run_id).is_none());
        let late = ingest_metrics(&coord, &one_window_batch(&run_id, "w0", false)).await;
        assert!(late.is_none());
        assert_eq!(count_rows(&db, "run_metrics", &run_id).await, 0);
        assert_eq!(dropped_of(&db, &run_id).await, 0);
    }

    /// (f) 헤더까지 run에 본문 칸 없는 묶음 = 정상 저장.
    #[tokio::test]
    async fn header_run_batch_without_body_is_stored() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id) = basis_run(&db, None).await;
        let (tx0, _r0) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        ingest_metrics(&coord, &one_window_batch(&run_id, "w0", false)).await;
        assert_eq!(count_rows(&db, "run_metrics", &run_id).await, 1);
        assert_eq!(count_rows(&db, "run_metrics_body", &run_id).await, 0);
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_ne!(row.status, RunStatus::Failed);
    }

    /// (g) 본문까지 run에 본문 칸 있는 묶음 = 두 표에 1행씩.
    #[tokio::test]
    async fn body_run_batch_with_body_is_stored_in_both_tables() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id) = basis_run(&db, Some("body")).await;
        let (tx0, _r0) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        ingest_metrics(&coord, &one_window_batch(&run_id, "w0", true)).await;
        assert_eq!(count_rows(&db, "run_metrics", &run_id).await, 1);
        assert_eq!(count_rows(&db, "run_metrics_body", &run_id).await, 1);
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_ne!(row.status, RunStatus::Failed);
        assert!(coord.runs.lock().await.get(&run_id).is_some());
    }

    // ---- worker-overload A1 Task 4: 스트림 갈래의 부하기 상태 메시지 ----

    fn health_msg(worker_id: &str, run_id: &str) -> pb::WorkerHealth {
        pb::WorkerHealth {
            run_id: run_id.into(),
            worker_id: worker_id.into(),
            hostname: "host-a".into(),
            cpu_count: 4,
            total_mem_bytes: 8_000_000_000,
            seconds: vec![pb::WorkerHealthSecond {
                ts_second: crate::store::now_ms() / 1000,
                delay_max_us: 1500,
                proc_cpu_permille: Some(250),
                sys_cpu_permille: None,
                proc_mem_bytes: None,
                used_mem_bytes: None,
                swap_used_bytes: None,
            }],
        }
    }

    /// 구성원 둘(`w1` 스트림 등록, `w2` 직접 등록)인 run에서 `w1` 스트림이 `sent_worker_id`로
    /// 상태 메시지를 보낸 뒤의 초별 줄.
    async fn health_stream_rows(
        sent_worker_id: &str,
    ) -> Vec<crate::store::worker_health::HealthSecondRow> {
        use pb::coordinator_client::CoordinatorClient;
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (st, run_id) = basis_run(&db, None).await;
        st.enqueue(run_id.clone(), base_assignment(), 2, 4, None, LONG, LONG)
            .await;
        let (tx2, _r2) = fake_tx();
        assert!(matches!(
            st.register(&run_id, "w2", tx2).await,
            RegisterOutcome::Assigned { .. }
        ));
        st.note_run_member(&run_id, "w2", true, false, None).await;
        let url = serve_coordinator(st).await;
        let mut client = CoordinatorClient::connect(url).await.unwrap();
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        tx.send(WorkerMessage {
            payload: Some(WorkerPayload::Register(pb::Register {
                worker_id: "w1".into(),
                run_id: run_id.clone(),
                capacity_vus: 0,
                hostname: String::new(),
                stable_id: false,
                token: String::new(),
                records_body: true,
                reports_health: true,
                applies_clock_offset: false,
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
        tx.send(WorkerMessage {
            payload: Some(WorkerPayload::Health(health_msg(sent_worker_id, &run_id))),
        })
        .await
        .unwrap();
        drop(tx);
        let mut stream = client
            .channel(ReceiverStream::new(rx))
            .await
            .unwrap()
            .into_inner();
        // 처리기가 입력 끝을 보고 끝나면 응답 스트림도 닫힌다 = 상태 메시지 처리가 끝났다.
        while let Ok(Ok(Some(_))) =
            tokio::time::timeout(Duration::from_secs(5), stream.message()).await
        {}
        crate::store::worker_health::health_seconds(&db, &run_id)
            .await
            .unwrap()
    }

    /// 등록한 스트림이라도 다른 부하기 이름을 단 상태 메시지는 받지 않는다.
    #[tokio::test]
    async fn health_with_other_worker_id_is_dropped() {
        let rows = health_stream_rows("w2").await;
        assert!(rows.is_empty(), "{rows:?}");
    }

    /// run마다 띄운 스트림이 다른 run(그 부하기 이름의 구성원 줄이 있는 run)의 `run_id`로 보낸
    /// 상태 메시지는 받지 않는다.
    #[tokio::test]
    async fn health_for_another_run_on_a_per_run_stream_is_dropped() {
        use pb::coordinator_client::CoordinatorClient;
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (st, run_id) = basis_run(&db, None).await;
        crate::store::worker_health::insert_run_worker(&db, "other-run", "w1", true)
            .await
            .unwrap();
        let url = serve_coordinator(st).await;
        let mut client = CoordinatorClient::connect(url).await.unwrap();
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        tx.send(WorkerMessage {
            payload: Some(WorkerPayload::Register(pb::Register {
                worker_id: "w1".into(),
                run_id: run_id.clone(),
                capacity_vus: 0,
                hostname: String::new(),
                stable_id: false,
                token: String::new(),
                records_body: true,
                reports_health: true,
                applies_clock_offset: false,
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
        tx.send(WorkerMessage {
            payload: Some(WorkerPayload::Health(health_msg("w1", "other-run"))),
        })
        .await
        .unwrap();
        tx.send(WorkerMessage {
            payload: Some(WorkerPayload::Health(health_msg("w1", &run_id))),
        })
        .await
        .unwrap();
        drop(tx);
        let mut stream = client
            .channel(ReceiverStream::new(rx))
            .await
            .unwrap()
            .into_inner();
        while let Ok(Ok(Some(_))) =
            tokio::time::timeout(Duration::from_secs(5), stream.message()).await
        {}
        let rows = crate::store::worker_health::health_seconds(&db, "other-run")
            .await
            .unwrap();
        assert!(rows.is_empty(), "{rows:?}");
        // 등록이 실패해 아무것도 안 받는 경우와 구별: 자기 run의 메시지는 저장된다.
        let own = crate::store::worker_health::health_seconds(&db, &run_id)
            .await
            .unwrap();
        assert_eq!(own.len(), 1, "{own:?}");
    }

    #[tokio::test]
    async fn health_on_registered_stream_is_stored() {
        let rows = health_stream_rows("w1").await;
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0].worker_id, "w1");
        assert_eq!(rows[0].delay_max_us, 1500);
        assert_eq!(rows[0].proc_cpu_permille, Some(250));
        assert_eq!(rows[0].sys_cpu_permille, None);
    }

    /// 옛 부하기(R14): 구성원 줄은 있고 상태 줄은 없다.
    #[tokio::test]
    async fn old_worker_run_has_member_row_and_no_health() {
        use pb::coordinator_client::CoordinatorClient;
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (st, run_id) = basis_run(&db, None).await;
        let url = serve_coordinator(st).await;
        let mut client = CoordinatorClient::connect(url).await.unwrap();
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        tx.send(WorkerMessage {
            payload: Some(WorkerPayload::Register(pb::Register {
                worker_id: "w-old".into(),
                run_id: run_id.clone(),
                capacity_vus: 0,
                hostname: String::new(),
                stable_id: false,
                token: String::new(),
                records_body: true,
                reports_health: false,
                applies_clock_offset: false,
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
        tx.send(WorkerMessage {
            payload: Some(WorkerPayload::MetricBatch(one_window_batch(
                &run_id, "w-old", false,
            ))),
        })
        .await
        .unwrap();
        drop(tx);
        let mut stream = client
            .channel(ReceiverStream::new(rx))
            .await
            .unwrap()
            .into_inner();
        while let Ok(Ok(Some(_))) =
            tokio::time::timeout(Duration::from_secs(5), stream.message()).await
        {}
        let members = crate::store::worker_health::run_workers(&db, &run_id)
            .await
            .unwrap();
        assert_eq!(members.len(), 1, "{members:?}");
        assert!(!members[0].reports_health);
        let health = crate::store::worker_health::health_seconds(&db, &run_id)
            .await
            .unwrap();
        assert!(health.is_empty(), "{health:?}");
    }

    fn register_msg(worker_id: &str, run_id: &str, counts_connections: bool) -> WorkerMessage {
        WorkerMessage {
            payload: Some(WorkerPayload::Register(pb::Register {
                worker_id: worker_id.into(),
                run_id: run_id.into(),
                capacity_vus: 0,
                hostname: String::new(),
                stable_id: false,
                token: String::new(),
                records_body: true,
                reports_health: true,
                applies_clock_offset: false,
                reports_through: false,
                accepts_setup_bundles: false,
                checks_body: false,
                decodes_charset: false,
                collects_failure_fields: false,
                runs_request_mix: false,
                applies_connection_mode: true,
                counts_connections,
            })),
        }
    }

    fn connection_msg(worker_id: &str, run_id: &str, opened: u64) -> WorkerMessage {
        WorkerMessage {
            payload: Some(WorkerPayload::ConnectionSeconds(pb::ConnectionSeconds {
                run_id: run_id.into(),
                worker_id: worker_id.into(),
                seconds: vec![pb::ConnectionSecond {
                    ts_second: crate::store::now_ms() / 1000,
                    opened,
                }],
            })),
        }
    }

    /// run마다 띄운 `w1` 스트림으로 `messages`를 보내고 처리가 끝날 때까지 기다린다.
    async fn send_on_w1_stream(st: CoordinatorState, run_id: &str, messages: Vec<WorkerMessage>) {
        use pb::coordinator_client::CoordinatorClient;
        let url = serve_coordinator(st).await;
        let mut client = CoordinatorClient::connect(url).await.unwrap();
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        tx.send(register_msg("w1", run_id, true)).await.unwrap();
        for m in messages {
            tx.send(m).await.unwrap();
        }
        drop(tx);
        let mut stream = client
            .channel(ReceiverStream::new(rx))
            .await
            .unwrap()
            .into_inner();
        // 처리기가 입력 끝을 보고 끝나면 응답 스트림도 닫힌다.
        while let Ok(Ok(Some(_))) =
            tokio::time::timeout(Duration::from_secs(5), stream.message()).await
        {}
    }

    /// 등록한 스트림이라도 다른 부하기 이름을 단 연결 수는 받지 않는다.
    #[tokio::test]
    async fn connection_seconds_with_other_worker_id_are_dropped() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (st, run_id) = basis_run(&db, None).await;
        st.enqueue(run_id.clone(), base_assignment(), 2, 4, None, LONG, LONG)
            .await;
        let (tx2, _r2) = fake_tx();
        assert!(matches!(
            st.register(&run_id, "w2", tx2).await,
            RegisterOutcome::Assigned { .. }
        ));
        st.note_run_member(&run_id, "w2", true, true, None).await;
        send_on_w1_stream(
            st,
            &run_id,
            vec![
                connection_msg("w2", &run_id, 3),
                connection_msg("w1", &run_id, 5),
            ],
        )
        .await;
        let rows = crate::store::connections::connection_seconds(&db, &run_id)
            .await
            .unwrap();
        // 자기 이름의 메시지는 저장된다.
        let got: Vec<(&str, i64)> = rows
            .iter()
            .map(|r| (r.worker_id.as_str(), r.opened))
            .collect();
        assert_eq!(got, [("w1", 5)]);
    }

    /// run마다 띄운 스트림이 다른 run의 `run_id`로 보낸 연결 수는 받지 않는다.
    #[tokio::test]
    async fn connection_seconds_for_another_run_on_a_per_run_stream_are_dropped() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (st, run_id) = basis_run(&db, None).await;
        crate::store::worker_health::insert_run_worker(&db, "other-run", "w1", true)
            .await
            .unwrap();
        send_on_w1_stream(
            st,
            &run_id,
            vec![
                connection_msg("w1", "other-run", 3),
                connection_msg("w1", &run_id, 5),
            ],
        )
        .await;
        let other = crate::store::connections::connection_seconds(&db, "other-run")
            .await
            .unwrap();
        assert!(other.is_empty(), "{other:?}");
        // 등록이 실패해 아무것도 안 받는 경우와 구별: 자기 run의 메시지는 저장된다.
        let own = crate::store::connections::connection_seconds(&db, &run_id)
            .await
            .unwrap();
        assert_eq!(own.len(), 1, "{own:?}");
        assert_eq!(own[0].opened, 5);
    }

    /// 연결은 맺지만 지표가 없는 run은 시작 감시에 걸려 실패한다.
    #[tokio::test]
    async fn connection_seconds_do_not_stop_the_startup_watchdog() {
        use pb::coordinator_client::CoordinatorClient;
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let st = CoordinatorState::new(db.clone());
        st.enqueue(run_id.clone(), base_assignment(), 1, 4, None, TINY, LONG)
            .await;
        let url = serve_coordinator(st).await;
        let mut client = CoordinatorClient::connect(url).await.unwrap();
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        tx.send(register_msg("w1", &run_id, true)).await.unwrap();
        let mut stream = client
            .channel(ReceiverStream::new(rx))
            .await
            .unwrap()
            .into_inner();
        let first = tokio::time::timeout(Duration::from_secs(5), stream.message())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert!(matches!(first.payload, Some(ServerPayload::Assignment(_))));
        tx.send(connection_msg("w1", &run_id, 3)).await.unwrap();

        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        loop {
            let stored = crate::store::connections::connection_seconds(&db, &run_id)
                .await
                .unwrap()
                .len();
            let row = runs::get(&db, &run_id).await.unwrap().unwrap();
            if stored == 1 && row.status == RunStatus::Failed {
                let message = row.message.unwrap();
                assert!(message.contains("no metrics"), "{message}");
                break;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "stored={stored} status={:?}",
                row.status
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        drop(tx);
    }

    #[tokio::test]
    async fn assignment_wants_connection_seconds() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        coord
            .enqueue(run_id.clone(), base_assignment(), 1, 4, None, LONG, LONG)
            .await;
        let (tx, _rx) = fake_tx();
        coord.register(&run_id, "w0", tx).await;
        let (a, _streams, _setup) = coord
            .assignment_for(&run_id, "w0", 0, 1, 0, 4, None)
            .await
            .unwrap();
        assert!(a.wants_connection_seconds);
    }

    async fn counts_connections_column(db: &Db, run_id: &str, worker_id: &str) -> i64 {
        sqlx::query_scalar(
            "SELECT counts_connections FROM run_workers WHERE run_id = ? AND worker_id = ?",
        )
        .bind(run_id)
        .bind(worker_id)
        .fetch_one(db)
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn member_row_records_counts_connections() {
        use pb::coordinator_client::CoordinatorClient;
        // run마다 띄운 스트림.
        for (counts, want) in [(true, 1), (false, 0)] {
            let db = crate::store::connect("sqlite::memory:").await.unwrap();
            let (st, run_id) = basis_run(&db, None).await;
            let url = serve_coordinator(st).await;
            let mut client = CoordinatorClient::connect(url).await.unwrap();
            let (tx, rx) = tokio::sync::mpsc::channel(4);
            tx.send(register_msg("w-a", &run_id, counts)).await.unwrap();
            let mut stream = client
                .channel(ReceiverStream::new(rx))
                .await
                .unwrap()
                .into_inner();
            let first = tokio::time::timeout(Duration::from_secs(5), stream.message())
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            assert!(matches!(first.payload, Some(ServerPayload::Assignment(_))));
            assert_eq!(counts_connections_column(&db, &run_id, "w-a").await, want);
            drop(tx);
        }

        // 풀 배정.
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        let (tx_old, _r0) = fake_tx();
        let (tx_new, _r1) = fake_tx();
        coord
            .pool_register_idle_with(
                "old",
                tx_old,
                100,
                "h0".into(),
                false,
                WorkerCaps {
                    counts_connections: false,
                    ..WorkerCaps::CURRENT
                },
            )
            .await;
        coord
            .pool_register_idle_with("new", tx_new, 100, "h1".into(), false, WorkerCaps::CURRENT)
            .await;
        let reserved = coord.reserve_idle_pool(&run_id, 4).await;
        assert_eq!(reserved.len(), 2);
        coord
            .enqueue(run_id.clone(), base_assignment(), 2, 4, None, LONG, LONG)
            .await;
        coord
            .assign_pool_workers(&run_id, reserved, 600_000)
            .await
            .unwrap();
        assert_eq!(counts_connections_column(&db, &run_id, "new").await, 1);
        assert_eq!(counts_connections_column(&db, &run_id, "old").await, 0);
    }

    /// 부하기 하나(`w`)가 등록된 run — 신호를 믿는 부하기(`edge_ok`)로 둔다.
    async fn edge_run(db: &Db, trusted: bool) -> (CoordinatorState, String) {
        let run_id = seed_run(db).await;
        let coord = CoordinatorState::new(db.clone());
        coord
            .enqueue(run_id.clone(), base_assignment(), 1, 4, None, LONG, LONG)
            .await;
        let (tx, _rx) = fake_tx();
        coord.register(&run_id, "w", tx).await;
        coord.set_edge_ok(&run_id, "w", trusted).await;
        (coord, run_id)
    }

    #[tokio::test]
    async fn reported_through_keeps_max_and_drops_implausible() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id) = edge_run(&db, true).await;
        let now = crate::store::now_ms().div_euclid(1000);
        coord
            .note_reported_through(&run_id, "w", now - 1, now)
            .await;
        coord
            .note_reported_through(&run_id, "w", now - 10, now)
            .await;
        coord
            .note_reported_through(&run_id, "w", now + 200_000, now)
            .await;
        let e = coord.live_edge(&run_id, now).await.expect("edge");
        assert_eq!(e.complete_through, now - 1);
        // 모르는 run·부하기는 아무 일 없다.
        coord.note_reported_through("nope", "w", now, now).await;
        coord.note_reported_through(&run_id, "nope", now, now).await;
        let e = coord.live_edge(&run_id, now).await.expect("edge");
        assert_eq!(e.complete_through, now - 1);
    }

    #[tokio::test]
    async fn reported_through_reaches_monitor_after_its_batch() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id) = edge_run(&db, true).await;
        let (handle, mut rx) = MonitorHandle::new();
        coord.set_monitor_for_test(&run_id, handle).await;
        let now = crate::store::now_ms().div_euclid(1000);

        ingest_and_forward(
            &coord,
            stair_batch(&run_id, "w", 0, now - 1, now - 1, |_| 0),
        )
        .await;
        coord
            .note_reported_through(&run_id, "w", now - 1, now)
            .await;
        assert!(matches!(rx.try_recv(), Ok(MonitorMsg::Batch(_))));
        match rx.try_recv() {
            Ok(MonitorMsg::ReportedThrough { worker_id, second }) => {
                assert_eq!((worker_id.as_str(), second), ("w", now - 1));
            }
            _ => panic!("ReportedThrough 기대"),
        }
        // 구성원 아닌 이름과 하루 넘게 벗어난 초는 감시에 닿지 않는다.
        coord.note_reported_through(&run_id, "nope", now, now).await;
        coord
            .note_reported_through(&run_id, "w", now + 200_000, now)
            .await;
        assert!(rx.try_recv().is_err());
    }

    #[tokio::test]
    async fn edge_ok_defaults_false() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        coord
            .enqueue(run_id.clone(), base_assignment(), 1, 4, None, LONG, LONG)
            .await;
        let (tx, _rx) = fake_tx();
        coord.register(&run_id, "w", tx).await;
        let now = crate::store::now_ms().div_euclid(1000);
        coord
            .note_reported_through(&run_id, "w", now - 1, now)
            .await;
        assert_eq!(coord.live_edge(&run_id, now).await, None);
    }

    #[tokio::test]
    async fn insert_failure_disables_edge() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id) = edge_run(&db, true).await;
        let now = crate::store::now_ms().div_euclid(1000);
        coord
            .note_reported_through(&run_id, "w", now - 1, now)
            .await;
        assert!(coord.live_edge(&run_id, now).await.is_some());
        db.close().await;
        // 창이 하나 든 묶음만 DB에 닿는다(창이 없으면 `Ok`).
        ingest_and_forward(&coord, err_batch(&run_id, "w", now - 1, 1, 0)).await;
        assert_eq!(coord.live_edge(&run_id, now).await, None);
        // 다시 등록(`Resend`)이 `edge_ok`를 참으로 적어도 run이 끝날 때까지 꺼진 채다.
        coord.set_edge_ok(&run_id, "w", true).await;
        assert_eq!(coord.live_edge(&run_id, now).await, None);
    }

    // ---- usage-fixes 2c Task 4: 중단·실패한 run의 남은 마지막 보고 ----

    /// 부하기 a·b가 등록한 2대 run(`enqueue` 뒤 `register`). tx 수신단은 살려 둔다.
    async fn run_ab(
        coord: &CoordinatorState,
        db: &Db,
    ) -> (
        String,
        [tokio::sync::mpsc::Receiver<Result<ServerMessage, Status>>; 2],
    ) {
        let run_id = seed_run(db).await;
        coord
            .enqueue(run_id.clone(), base_assignment(), 2, 4, None, LONG, LONG)
            .await;
        let (ta, ra) = fake_tx();
        let (tb, rb) = fake_tx();
        coord.register(&run_id, "a", ta).await;
        coord.register(&run_id, "b", tb).await;
        (run_id, [ra, rb])
    }

    fn ids(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[tokio::test]
    async fn aborted_first_report_keeps_sibling_pending() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db.clone());
        let (run_id, _rx) = run_ab(&coord, &db).await;
        coord.abort(&run_id).await;
        assert_eq!(coord.pending_reports(&run_id).await, ids(&["a", "b"]));
        let aborted = pb::run_status::Phase::Aborted as i32;
        coord.record_phase(&run_id, "a", aborted, "").await;
        assert_eq!(coord.pending_reports(&run_id).await, ids(&["b"]));
        // run이 표에서 사라진 뒤 끝 단계가 아닌 상태가 와도 b는 아직 마지막 보고를 안 했다.
        coord
            .record_phase(&run_id, "b", pb::run_status::Phase::Started as i32, "")
            .await;
        assert_eq!(coord.pending_reports(&run_id).await, ids(&["b"]));
        coord.record_phase(&run_id, "b", aborted, "").await;
        assert_eq!(coord.pending_reports(&run_id).await, ids(&[]));
    }

    #[tokio::test]
    async fn failed_and_hung_and_disconnect_and_dispatch_failed_move_siblings() {
        #[derive(Clone, Copy, Debug)]
        enum Way {
            Failed,
            Disconnect,
            Hung,
            DispatchFailed,
        }
        let table: [(Way, &[&str]); 4] = [
            (Way::Failed, &["b"]),
            (Way::Disconnect, &["b"]),
            (Way::Hung, &["a", "b"]),
            (Way::DispatchFailed, &["a", "b"]),
        ];
        for (way, want) in table {
            let db = crate::store::connect("sqlite::memory:").await.unwrap();
            let coord = CoordinatorState::new(db.clone());
            let (run_id, _rx) = run_ab(&coord, &db).await;
            match way {
                Way::Failed => {
                    let failed = pb::run_status::Phase::Failed as i32;
                    coord.record_phase(&run_id, "a", failed, "x").await;
                }
                Way::Disconnect => coord.worker_disconnected(&run_id, "a").await,
                Way::Hung => coord.fail_run_hung(&run_id, "r", "m").await,
                Way::DispatchFailed => coord.cancel_dispatch_failed(&run_id).await,
            }
            assert_eq!(coord.pending_reports(&run_id).await, ids(want), "{way:?}");
        }
    }

    /// 예약된 부하기의 스트림이 할당 전에 이미 닫혔다: 송신이 실패해 배정이 무너져도, 그 부하기는
    /// 「마지막 보고를 받는 중」에 남지 않는다(형제는 남는다).
    #[tokio::test]
    async fn send_failed_worker_is_not_pending() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db.clone());
        let run_id = seed_run(&db).await;
        let (ta, _ra) = fake_tx();
        let (tb, rb) = fake_tx();
        for (id, tx) in [("a", ta), ("b", tb)] {
            coord
                .pool_register_idle(id, tx, 100, "host".into(), false)
                .await;
        }
        drop(rb); // b의 스트림이 이미 닫혔다.
        let mut reserved = coord.reserve_idle_pool(&run_id, 4).await;
        assert_eq!(reserved.len(), 2);
        // 풀 표는 HashMap 순서라 a가 먼저 배정되고 b에서 송신이 실패하도록 고정한다.
        reserved.sort_by(|x, y| x.0.cmp(&y.0));
        coord
            .enqueue(run_id.clone(), base_assignment(), 2, 4, None, LONG, LONG)
            .await;
        assert!(
            coord
                .assign_pool_workers(&run_id, reserved, 600_000)
                .await
                .is_err()
        );
        coord.cancel_dispatch_failed(&run_id).await;
        assert_eq!(coord.pending_reports(&run_id).await, ids(&["a"]));
    }

    #[tokio::test]
    async fn completed_run_has_nothing_pending() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db.clone());
        let (run_id, _rx) = run_ab(&coord, &db).await;
        let completed = pb::run_status::Phase::Completed as i32;
        coord.record_phase(&run_id, "a", completed, "").await;
        coord.record_phase(&run_id, "b", completed, "").await;
        assert_eq!(coord.pending_reports(&run_id).await, ids(&[]));
    }

    #[tokio::test]
    async fn auto_stopped_completion_has_nothing_pending() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db.clone());
        let (run_id, _rx) = run_ab(&coord, &db).await;
        assert!(coord.auto_stop(&run_id, saturation_stop(3)).await.is_some());
        let completed = pb::run_status::Phase::Completed as i32;
        coord.record_phase(&run_id, "a", completed, "").await;
        assert_eq!(coord.pending_reports(&run_id).await, ids(&["b"]));
        coord.record_phase(&run_id, "b", completed, "").await;
        assert_eq!(coord.pending_reports(&run_id).await, ids(&[]));
    }

    #[tokio::test]
    async fn reregistered_worker_leaves_pending() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db.clone());
        // 이미 옮겨진 줄에서 빠진다.
        let (run_id, _rx) = run_ab(&coord, &db).await;
        let failed = pb::run_status::Phase::Failed as i32;
        coord.record_phase(&run_id, "a", failed, "x").await;
        assert_eq!(coord.pending_reports(&run_id).await, ids(&["b"]));
        coord.worker_reregistered("b").await;
        assert_eq!(coord.pending_reports(&run_id).await, ids(&[]));
        // run이 아직 표에 있을 때 불러도, 뒤에 run이 실패했을 때 b는 나오지 않는다.
        let (run2, _rx2) = run_ab(&coord, &db).await;
        coord.worker_reregistered("b").await;
        assert_eq!(coord.pending_reports(&run2).await, ids(&["a"]));
        coord.record_phase(&run2, "a", failed, "x").await;
        assert_eq!(coord.pending_reports(&run2).await, ids(&[]));
    }

    #[tokio::test]
    async fn late_close_of_old_stream_keeps_other_run() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db.clone());
        let (r1, _rx1) = run_ab(&coord, &db).await;
        let (r2, _rx2) = run_ab(&coord, &db).await;
        let failed = pb::run_status::Phase::Failed as i32;
        coord.record_phase(&r1, "a", failed, "x").await;
        coord.record_phase(&r2, "a", failed, "x").await;
        assert_eq!(coord.pending_reports(&r1).await, ids(&["b"]));
        assert_eq!(coord.pending_reports(&r2).await, ids(&["b"]));
        coord.report_stream_closed(&r1, "b").await;
        assert_eq!(coord.pending_reports(&r1).await, ids(&[]));
        assert_eq!(coord.pending_reports(&r2).await, ids(&["b"]));
        // 표에 남은 run의 줄은 지우지 않고 표시한다.
        let (r3, _rx3) = run_ab(&coord, &db).await;
        coord.report_stream_closed(&r3, "b").await;
        assert_eq!(coord.pending_reports(&r3).await, ids(&["a"]));
    }

    #[tokio::test]
    async fn disconnect_after_run_gone_drops_pair() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db.clone());
        let (run_id, _rx) = run_ab(&coord, &db).await;
        let failed = pb::run_status::Phase::Failed as i32;
        coord.record_phase(&run_id, "a", failed, "x").await;
        assert_eq!(coord.pending_reports(&run_id).await, ids(&["b"]));
        coord.worker_disconnected(&run_id, "b").await;
        assert_eq!(coord.pending_reports(&run_id).await, ids(&[]));
    }

    #[tokio::test]
    async fn old_draining_rows_are_purged_on_insert() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db.clone());
        let (r1, _rx1) = run_ab(&coord, &db).await;
        let (r2, _rx2) = run_ab(&coord, &db).await;
        // DB를 더 쓰지 않는 길만 가상 시계 위에서 부른다(sqlx 풀 시간 초과 회피).
        tokio::time::pause();
        coord.cancel_dispatch_failed(&r1).await;
        assert_eq!(coord.pending_reports(&r1).await, ids(&["a", "b"]));
        tokio::time::advance(Duration::from_secs(61)).await;
        coord.cancel_dispatch_failed(&r2).await;
        assert_eq!(coord.pending_reports(&r1).await, ids(&[]));
        assert_eq!(coord.pending_reports(&r2).await, ids(&["a", "b"]));
    }

    // ---- setup-share A: 벌 보내기 · 옛 부하기 · 준비 중 표 ----

    /// 값이 `v0`, `v1`, …인 벌 `k`개.
    fn test_bundles(k: usize) -> Arc<[Arc<SetupBundle>]> {
        (0..k)
            .map(|i| {
                Arc::new(SetupBundle {
                    values: Arc::new([("token".to_string(), format!("v{i}"))].into()),
                    cookies: vec![],
                })
            })
            .collect()
    }

    fn assignment_with_bundles(k: usize) -> PendingAssignment {
        PendingAssignment {
            setup_bundles: Some(test_bundles(k)),
            ..base_assignment()
        }
    }

    /// `f`를 돌리는 동안 줄을 계속 읽는다. `f`의 결과와 받은 payload 전부(순서대로).
    async fn reading_while<F: std::future::Future>(
        rx: &mut tokio::sync::mpsc::Receiver<Result<ServerMessage, Status>>,
        f: F,
    ) -> (F::Output, Vec<ServerPayload>) {
        let mut got = Vec::new();
        tokio::pin!(f);
        let out = loop {
            tokio::select! {
                biased;
                Some(m) = rx.recv() => got.extend(m.unwrap().payload),
                out = &mut f => break out,
            }
        };
        while let Ok(m) = rx.try_recv() {
            got.extend(m.unwrap().payload);
        }
        (out, got)
    }

    fn payload_kind(p: &ServerPayload) -> &'static str {
        match p {
            ServerPayload::Assignment(_) => "assignment",
            ServerPayload::DatasetBatch(_) => "rows",
            ServerPayload::SetupBundleBatch(_) => "bundles",
            ServerPayload::Abort(_) => "abort",
            _ => "other",
        }
    }

    fn assigned_bundle_count(got: &[ServerPayload]) -> u32 {
        let Some(ServerPayload::Assignment(a)) = got.first() else {
            panic!("첫 메시지가 배정이 아니다");
        };
        a.setup_bundle_count
    }

    /// 행이 `rows`개인 데이터셋을 만들고 `promised`개를 보낸다고 약속한 바인딩.
    async fn binding_with_rows(db: &Db, rows: usize, promised: u64) -> PendingDataBinding {
        let data: Vec<Vec<String>> = (0..rows).map(|i| vec![format!("u{i}")]).collect();
        let id = crate::store::datasets::insert(db, "d", &["user".to_string()], &data, 0)
            .await
            .unwrap();
        PendingDataBinding {
            dataset_id: id,
            policy: pb::data_binding::Policy::IterSequential,
            seed: 0,
            mappings: vec![Mapping::Column {
                var: "user".into(),
                column: "user".into(),
            }],
            row_count: promised,
        }
    }

    /// 풀 부하기 한 대에 `base`를 배정하고 그 줄로 간 메시지를 돌려준다.
    async fn pool_assign_one(db: &Db, base: PendingAssignment) -> Vec<ServerPayload> {
        let run_id = seed_run(db).await;
        let coord = CoordinatorState::new(db.clone());
        let (tx, mut rx) = fake_tx();
        coord
            .pool_register_idle("w0", tx, 100, "h".into(), false)
            .await;
        let reserved = coord.reserve_idle_pool(&run_id, 1).await;
        coord
            .enqueue(run_id.clone(), base, 1, 4, None, LONG, LONG)
            .await;
        let (out, got) = reading_while(
            &mut rx,
            coord.assign_pool_workers(&run_id, reserved, 600_000),
        )
        .await;
        out.unwrap();
        got
    }

    #[tokio::test]
    async fn pool_assignment_sends_rows_then_bundles() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let mut base = assignment_with_bundles(3);
        base.data_bindings = vec![binding_with_rows(&db, 2, 2).await];
        let got = pool_assign_one(&db, base).await;
        let kinds: Vec<_> = got.iter().map(payload_kind).collect();
        assert_eq!(kinds, ["assignment", "rows", "bundles"]);
        assert_eq!(assigned_bundle_count(&got), 3);
        let Some(ServerPayload::SetupBundleBatch(b)) = got.last() else {
            unreachable!()
        };
        let tokens: Vec<&str> = b
            .bundles
            .iter()
            .map(|b| b.values["token"].as_str())
            .collect();
        assert_eq!(tokens, ["v0", "v1", "v2"]);
    }

    /// 두 부하기가 저마다 자기 몫(`vu_offset`부터)의 벌을 받는다.
    #[tokio::test]
    async fn each_pool_worker_gets_its_own_share() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        let (tx0, mut r0) = fake_tx();
        let (tx1, mut r1) = fake_tx();
        coord
            .pool_register_idle("w0", tx0, 100, "h0".into(), false)
            .await;
        coord
            .pool_register_idle("w1", tx1, 100, "h1".into(), false)
            .await;
        let mut reserved = coord.reserve_idle_pool(&run_id, 2).await;
        reserved.sort_by(|a, b| a.0.cmp(&b.0));
        let counts = Some(vec![(0, 3), (3, 2)]);
        coord
            .enqueue(
                run_id.clone(),
                assignment_with_bundles(4),
                2,
                5,
                counts,
                LONG,
                LONG,
            )
            .await;
        let ((out, got0), got1) = {
            let assign = coord.assign_pool_workers(&run_id, reserved, 600_000);
            let (inner, got1) = reading_while(&mut r1, reading_while(&mut r0, assign)).await;
            (inner, got1)
        };
        out.unwrap();
        let tokens = |got: &[ServerPayload]| -> Vec<String> {
            got.iter()
                .filter_map(|p| match p {
                    ServerPayload::SetupBundleBatch(b) => Some(&b.bundles),
                    _ => None,
                })
                .flatten()
                .map(|b| b.values["token"].clone())
                .collect()
        };
        assert_eq!(assigned_bundle_count(&got0), 3);
        assert_eq!(tokens(&got0), ["v0", "v1", "v2"]);
        assert_eq!(assigned_bundle_count(&got1), 2);
        assert_eq!(tokens(&got1), ["v3", "v0"]);
    }

    #[tokio::test]
    async fn assignment_without_bundles_has_no_bundle_messages() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let mut base = base_assignment();
        base.data_bindings = vec![binding_with_rows(&db, 2, 2).await];
        let got = pool_assign_one(&db, base).await;
        let kinds: Vec<_> = got.iter().map(payload_kind).collect();
        assert_eq!(kinds, ["assignment", "rows"]);
        assert_eq!(assigned_bundle_count(&got), 0);
    }

    #[tokio::test]
    async fn incomplete_dataset_stops_before_bundles() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let mut base = assignment_with_bundles(3);
        base.data_bindings = vec![binding_with_rows(&db, 2, 5).await];
        let got = pool_assign_one(&db, base).await;
        let kinds: Vec<_> = got.iter().map(payload_kind).collect();
        assert_eq!(kinds, ["assignment", "rows", "abort"]);
    }

    #[tokio::test]
    async fn abort_cancels_preparing_run() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db);
        let guard = coord.setup_begin("r", 3);
        let other = coord.setup_begin("r-other", 3);
        assert!(!guard.cancel_token().is_cancelled());
        assert_eq!(coord.abort("r").await, AbortOutcome::NotStarted);
        assert!(guard.cancel_token().is_cancelled());
        assert!(!other.cancel_token().is_cancelled());
        drop(guard);
        assert_eq!(coord.abort("r").await, AbortOutcome::NoRun);
    }

    /// 중단이 `enqueue`와 준비 표에서 빠지는 것 사이에 와도 두 쪽이 모두 안다.
    #[tokio::test]
    async fn abort_after_enqueue_also_cancels_setup_token() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db);
        let guard = coord.setup_begin(&run_id, 1);
        coord
            .enqueue(run_id.clone(), base_assignment(), 1, 4, None, LONG, LONG)
            .await;
        assert_eq!(coord.abort(&run_id).await, AbortOutcome::NotStarted);
        assert!(guard.cancel_token().is_cancelled());
        assert!(coord.runs.lock().await.get(&run_id).is_none());
    }

    /// 등록한 부하기가 있으면 결과는 지금과 같은 `Marked`이고, 토큰도 켜진다.
    #[tokio::test]
    async fn abort_with_member_keeps_marked_outcome_and_cancels_token() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db);
        let guard = coord.setup_begin(&run_id, 1);
        coord
            .enqueue(run_id.clone(), base_assignment(), 2, 4, None, LONG, LONG)
            .await;
        let (tx, _rx) = fake_tx();
        coord.register(&run_id, "w0", tx).await;
        assert_eq!(
            coord.abort(&run_id).await,
            AbortOutcome::Marked {
                registered: 1,
                expected: 2
            }
        );
        assert!(guard.cancel_token().is_cancelled());
    }

    #[tokio::test]
    async fn dropping_guard_marks_saved() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db);
        assert!(coord.setup_saved("r").is_none());
        let guard = coord.setup_begin("r", 1);
        let saved = coord.setup_saved("r").unwrap();
        assert!(!saved.is_cancelled());
        guard.mark_saved();
        assert!(saved.is_cancelled());
        drop(guard);

        // 저장 표시 없이 패닉으로 버려져도 기다리는 쪽이 풀리고 표에서 빠진다.
        let guard = coord.setup_begin("r2", 1);
        let saved = coord.setup_saved("r2").unwrap();
        let panicked = tokio::spawn(async move {
            let _guard = guard;
            panic!("setup task panic");
        })
        .await;
        assert!(panicked.is_err());
        assert!(saved.is_cancelled());
        assert!(coord.setup_saved("r2").is_none());
        assert_eq!(coord.setup_progress("r2"), None);
    }

    #[tokio::test]
    async fn progress_counts_done() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db);
        assert_eq!(coord.setup_progress("r"), None);
        let guard = coord.setup_begin("r", 5);
        assert_eq!(coord.setup_progress("r"), Some((0, 5)));
        guard.one_done();
        guard.one_done();
        assert_eq!(coord.setup_progress("r"), Some((2, 5)));
        drop(guard);
        assert_eq!(coord.setup_progress("r"), None);
    }

    #[tokio::test]
    async fn setup_begin_after_shutdown_is_cancelled() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db);
        let before = coord.setup_begin("r0", 1);
        coord.shutdown_worker_streams();
        assert!(before.cancel_token().is_cancelled());
        let after = coord.setup_begin("r1", 1);
        assert!(after.cancel_token().is_cancelled());
    }

    type ServerRx = tokio::sync::mpsc::Receiver<Result<ServerMessage, Status>>;

    /// 풀 부하기 `w0`·`w1`을 예약하고 `w0`만 구성원으로 등록한 run:
    /// (coord, run id, 예약, 부하기마다의 줄).
    async fn two_reserved_w0_member() -> (
        CoordinatorState,
        String,
        Vec<(String, WorkerTx)>,
        Vec<ServerRx>,
    ) {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db);
        let mut keep = Vec::new();
        for id in ["w0", "w1"] {
            let (tx, rx) = fake_tx();
            coord
                .pool_register_idle(id, tx, 100, id.into(), false)
                .await;
            keep.push(rx);
        }
        let mut reserved = coord.reserve_idle_pool(&run_id, 2).await;
        reserved.sort_by(|a, b| a.0.cmp(&b.0));
        coord
            .enqueue(
                run_id.clone(),
                assignment_with_bundles(1),
                2,
                4,
                None,
                LONG,
                LONG,
            )
            .await;
        coord.register(&run_id, "w0", reserved[0].1.clone()).await;
        (coord, run_id, reserved, keep)
    }

    /// 두 대를 예약하고 첫 대만 배정한 뒤의 정리: 배정받은 부하기는 이 run의 것으로 남는다.
    #[tokio::test]
    async fn cancel_and_release_keeps_assigned_member() {
        let (coord, run_id, reserved, mut keep) = two_reserved_w0_member().await;
        coord.cancel_dispatch_and_release(&run_id, &reserved).await;
        assert!(coord.runs.lock().await.get(&run_id).is_none());
        assert_eq!(
            assigned_of(&coord, "w0").await.as_deref(),
            Some(run_id.as_str())
        );
        assert_eq!(assigned_of(&coord, "w1").await, None);
        assert!(is_abort(keep[0].try_recv().unwrap()));
        assert!(keep[1].try_recv().is_err());
    }

    /// run이 이미 표에서 빠졌어도, 배정받고 아직 끝을 보고하지 않은 부하기는 풀지 않는다.
    #[tokio::test]
    async fn cancel_and_release_after_run_gone_keeps_draining_member() {
        let (coord, run_id, reserved, _keep) = two_reserved_w0_member().await;
        coord.cancel_dispatch_failed(&run_id).await;
        assert_eq!(coord.pending_reports(&run_id).await, ids(&["w0"]));
        coord.cancel_dispatch_and_release(&run_id, &reserved).await;
        assert_eq!(
            assigned_of(&coord, "w0").await.as_deref(),
            Some(run_id.as_str())
        );
        assert_eq!(assigned_of(&coord, "w1").await, None);
    }

    /// 끝을 이미 보고한 구성원은 「남은 보고」에 없다. 다시 등록하기를 기다리므로 풀지 않는다.
    #[tokio::test]
    async fn cancel_and_release_after_run_gone_keeps_finished_member() {
        let (coord, run_id, reserved, _keep) = two_reserved_w0_member().await;
        let completed = pb::run_status::Phase::Completed as i32;
        coord.record_phase(&run_id, "w0", completed, "").await;
        coord.cancel_dispatch_failed(&run_id).await;
        assert_eq!(coord.pending_reports(&run_id).await, ids(&[]));
        coord.cancel_dispatch_and_release(&run_id, &reserved).await;
        assert_eq!(
            assigned_of(&coord, "w0").await.as_deref(),
            Some(run_id.as_str())
        );
        assert_eq!(assigned_of(&coord, "w1").await, None);
    }

    /// `assign_pool_workers`의 실패 정리는 `finished_part`를 보지 않는다 — 같은 이름의 다른
    /// 스트림이 끝낸 run 때문에 이 풀 스트림이 「사용 중」으로 남지 않는다.
    #[tokio::test]
    async fn release_unsent_frees_finished_entry() {
        let (coord, run_id, _reserved, _keep) = two_reserved_w0_member().await;
        let completed = pb::run_status::Phase::Completed as i32;
        coord.record_phase(&run_id, "w0", completed, "").await;
        assert_eq!(pool_finished_part(&coord, "w0").await, Some(true));
        coord
            .release_unsent_reservations(&run_id, &["w0".to_string()])
            .await;
        assert_eq!(assigned_of(&coord, "w0").await, None);
    }

    /// `basis`로 재는 run에 벌 2개를 달아 `enqueue`한다.
    async fn bundle_run(db: &Db, basis: LatencyBasis) -> (CoordinatorState, String) {
        let run_id = seed_run(db).await;
        let coord = CoordinatorState::new(db.clone());
        let mut base = assignment_with_bundles(2);
        base.profile.latency_basis = basis.to_wire();
        coord
            .enqueue(run_id.clone(), base, 1, 4, None, LONG, LONG)
            .await;
        (coord, run_id)
    }

    const NO_BUNDLES: WorkerCaps = WorkerCaps {
        accepts_setup_bundles: false,
        ..WorkerCaps::CURRENT
    };

    #[tokio::test]
    async fn old_worker_is_rejected_for_bundle_run() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id) = bundle_run(&db, LatencyBasis::Header).await;
        assert_eq!(
            coord
                .reject_old_worker(&run_id, "w", WorkerCaps::CURRENT)
                .await,
            None
        );
        let want = old_worker_setup_message(&["w".to_string()]);
        assert_eq!(
            coord.reject_old_worker(&run_id, "w", NO_BUNDLES).await,
            Some(want.clone())
        );
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Failed);
        assert_eq!(row.message.as_deref(), Some(want.as_str()));
        assert!(coord.runs.lock().await.get(&run_id).is_none());

        // 벌이 없는 run은 벌을 모르는 부하기도 그대로 받는다.
        let (coord, run_id) = basis_run(&db, None).await;
        assert_eq!(
            coord.reject_old_worker(&run_id, "w", NO_BUNDLES).await,
            None
        );
        assert!(coord.runs.lock().await.get(&run_id).is_some());

        // 둘 다 모르면 본문 글이 먼저다.
        let (coord, run_id) = bundle_run(&db, LatencyBasis::Body).await;
        let caps = WorkerCaps {
            records_body: false,
            ..NO_BUNDLES
        };
        assert_eq!(
            coord.reject_old_worker(&run_id, "w", caps).await,
            Some(old_worker_message(&["w".to_string()]))
        );
    }

    /// 스트림 처리기: 벌을 모르는 부하기가 벌 있는 run에 등록하면 그 까닭이 실린 Abort만 받는다.
    #[tokio::test]
    async fn old_worker_register_on_bundle_run_gets_setup_reason() {
        use pb::coordinator_client::CoordinatorClient;
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (st, run_id) = bundle_run(&db, LatencyBasis::Header).await;
        let url = serve_coordinator(st).await;
        let mut client = CoordinatorClient::connect(url).await.unwrap();
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        tx.send(WorkerMessage {
            payload: Some(WorkerPayload::Register(pb::Register {
                worker_id: "w-old".into(),
                run_id: run_id.clone(),
                records_body: true,
                applies_connection_mode: true,
                ..Default::default()
            })),
        })
        .await
        .unwrap();
        let mut stream = client
            .channel(ReceiverStream::new(rx))
            .await
            .unwrap()
            .into_inner();
        let mut got = Vec::new();
        while let Ok(Ok(Some(m))) =
            tokio::time::timeout(Duration::from_secs(5), stream.message()).await
        {
            got.extend(m.payload);
        }
        let kinds: Vec<_> = got.iter().map(payload_kind).collect();
        assert_eq!(kinds, ["abort"]);
        let Some(ServerPayload::Abort(a)) = got.first() else {
            unreachable!()
        };
        assert_eq!(a.reason, old_worker_setup_message(&["w-old".to_string()]));
    }

    #[test]
    fn old_worker_setup_message_text() {
        const TAIL: &str = " 옛 버전이라 준비 스텝 결과를 나눠 받을 수 없습니다 — 그 부하기를 새 버전으로 올리거나 준비 스텝을 『슬롯마다(VU마다) 한 번씩』으로 실행하세요";
        assert_eq!(
            old_worker_setup_message(&["w1".to_string()]),
            format!("부하기 w1이(가){TAIL}")
        );
        let six: Vec<String> = (1..=6).map(|i| format!("w{i}")).collect();
        assert_eq!(
            old_worker_setup_message(&six),
            format!("부하기 w1, w2, w3, w4, w5 외 1개가{TAIL}")
        );
    }

    #[test]
    fn pending_assignment_debug_hides_bundle_values() {
        let secret = SetupBundle {
            values: Arc::new([("token".to_string(), "SECRET_V".to_string())].into()),
            cookies: vec![handicap_engine::SetCookie {
                url: "http://h/SECRET_P".into(),
                header: b"sid=SECRET_C".to_vec(),
            }],
        };
        let a = PendingAssignment {
            setup_bundles: Some([Arc::new(secret)].into()),
            ..base_assignment()
        };
        let s = format!("{a:?}");
        assert!(s.contains("token"), "{s}");
        assert!(!s.contains("SECRET"), "{s}");
    }

    // ---- 본문 검사(A1 R9): 옛 부하기 막기 ----

    /// 본문 검사 줄이 든(`checks_body`) run 하나를 `enqueue`한다(헤더까지·벌 없음).
    async fn body_check_run(db: &Db, checks_body: bool) -> (CoordinatorState, String) {
        let run_id = seed_run(db).await;
        let coord = CoordinatorState::new(db.clone());
        let base = PendingAssignment {
            checks_body,
            ..base_assignment()
        };
        coord
            .enqueue(run_id.clone(), base, 1, 4, None, LONG, LONG)
            .await;
        (coord, run_id)
    }

    const NO_BODY_CHECKS: WorkerCaps = WorkerCaps {
        checks_body: false,
        decodes_charset: false,
        ..WorkerCaps::CURRENT
    };

    #[tokio::test]
    async fn reject_old_worker_fails_body_check_run() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id) = body_check_run(&db, true).await;
        assert_eq!(
            coord
                .reject_old_worker(&run_id, "w", WorkerCaps::CURRENT)
                .await,
            None
        );
        let want = old_worker_body_check_message(&["w".to_string()]);
        assert_eq!(
            coord.reject_old_worker(&run_id, "w", NO_BODY_CHECKS).await,
            Some(want.clone())
        );
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Failed);
        assert_eq!(row.message.as_deref(), Some(want.as_str()));
        assert!(coord.runs.lock().await.get(&run_id).is_none());
    }

    #[tokio::test]
    async fn old_worker_runs_scenario_without_body_checks() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id) = body_check_run(&db, false).await;
        assert_eq!(
            coord.reject_old_worker(&run_id, "w", NO_BODY_CHECKS).await,
            None
        );
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Pending);
        assert!(coord.runs.lock().await.get(&run_id).is_some());
    }

    /// 여러 능력이 모자라면 앞선 글(본문까지 → 벌 → 본문 검사)이 먼저다.
    #[tokio::test]
    async fn old_worker_body_check_message_comes_after_older_reasons() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        let mut base = assignment_with_bundles(2);
        base.checks_body = true;
        coord
            .enqueue(run_id.clone(), base, 1, 4, None, LONG, LONG)
            .await;
        let caps = WorkerCaps {
            accepts_setup_bundles: false,
            ..NO_BODY_CHECKS
        };
        assert_eq!(
            coord.reject_old_worker(&run_id, "w", caps).await,
            Some(old_worker_setup_message(&["w".to_string()]))
        );
    }

    // ---- 응답 글자 인코딩(A3): Register.decodes_charset ----

    async fn charset_run(
        db: &Db,
        checks_body: bool,
        decodes_charset: bool,
    ) -> (CoordinatorState, String) {
        let run_id = seed_run(db).await;
        let coord = CoordinatorState::new(db.clone());
        let base = PendingAssignment {
            checks_body,
            decodes_charset,
            ..base_assignment()
        };
        coord
            .enqueue(run_id.clone(), base, 1, 4, None, LONG, LONG)
            .await;
        (coord, run_id)
    }

    const NO_CHARSET: WorkerCaps = WorkerCaps {
        decodes_charset: false,
        ..WorkerCaps::CURRENT
    };

    const PRE_A1: WorkerCaps = WorkerCaps {
        checks_body: false,
        decodes_charset: false,
        ..WorkerCaps::CURRENT
    };

    #[tokio::test]
    async fn reject_old_worker_charset_body_check_run() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id) = charset_run(&db, true, true).await;
        let caps = WorkerCaps {
            checks_body: true,
            decodes_charset: false,
            ..WorkerCaps::CURRENT
        };
        let want = old_worker_charset_message(&["w".to_string()]);
        assert_eq!(
            coord.reject_old_worker(&run_id, "w", caps).await,
            Some(want.clone())
        );
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Failed);
        assert_eq!(row.message.as_deref(), Some(want.as_str()));
    }

    #[tokio::test]
    async fn reject_old_worker_charset_only_run() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id) = charset_run(&db, false, true).await;
        let want = old_worker_charset_message(&["w".to_string()]);
        assert_eq!(
            coord.reject_old_worker(&run_id, "w", NO_CHARSET).await,
            Some(want.clone())
        );
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Failed);
        assert_eq!(row.message.as_deref(), Some(want.as_str()));
    }

    #[tokio::test]
    async fn pre_a1_worker_gets_body_check_message_first() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id) = charset_run(&db, true, true).await;
        assert_eq!(
            coord.reject_old_worker(&run_id, "w", PRE_A1).await,
            Some(old_worker_body_check_message(&["w".to_string()]))
        );
    }

    #[tokio::test]
    async fn old_worker_runs_scenario_without_charset_needs() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id) = charset_run(&db, false, false).await;
        assert_eq!(coord.reject_old_worker(&run_id, "w", PRE_A1).await, None);
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Pending);
    }

    #[tokio::test]
    async fn pool_workers_without_charset_lists_only_old_ones() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db);
        let (t1, _r1) = fake_tx();
        let (t2, _r2) = fake_tx();
        let (t3, _r3) = fake_tx();
        coord
            .pool_register_idle_with("old-z", t1, 10, "h".into(), false, NO_CHARSET)
            .await;
        coord
            .pool_register_idle_with("new", t2, 10, "h".into(), false, WorkerCaps::CURRENT)
            .await;
        coord
            .pool_register_idle_with("old-a", t3, 10, "h".into(), false, NO_CHARSET)
            .await;
        let ids: Vec<String> = ["old-z", "new", "old-a", "gone"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(
            coord.pool_workers_without_charset(&ids).await,
            vec!["old-a", "old-z"]
        );
        // 같은 id로 새 버전이 다시 등록하면(재연결 갱신 자리) 더 막히지 않는다.
        let (t4, _r4) = fake_tx();
        coord
            .pool_register_idle_with("old-a", t4, 10, "h".into(), false, WorkerCaps::CURRENT)
            .await;
        assert_eq!(
            coord.pool_workers_without_charset(&ids).await,
            vec!["old-z"]
        );
    }

    #[test]
    fn old_worker_charset_message_text() {
        const TAIL: &str = " 옛 버전이라 응답 글자 인코딩을 이 버전과 같게 읽지 못합니다 — 그 부하기를 새 버전으로 올리거나 본문 검사 줄과 응답 글자 인코딩을 빼고 실행하세요";
        assert_eq!(
            old_worker_charset_message(&["w1".to_string()]),
            format!("부하기 w1이(가){TAIL}")
        );
    }

    #[tokio::test]
    async fn pool_workers_without_body_checks_lists_only_old_ones() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db);
        let (t1, _r1) = fake_tx();
        let (t2, _r2) = fake_tx();
        let (t3, _r3) = fake_tx();
        coord
            .pool_register_idle_with("old-z", t1, 10, "h".into(), false, NO_BODY_CHECKS)
            .await;
        coord
            .pool_register_idle_with("new", t2, 10, "h".into(), false, WorkerCaps::CURRENT)
            .await;
        coord
            .pool_register_idle_with("old-a", t3, 10, "h".into(), false, NO_BODY_CHECKS)
            .await;
        let ids: Vec<String> = ["old-z", "new", "old-a", "gone"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(
            coord.pool_workers_without_body_checks(&ids).await,
            vec!["old-a", "old-z"]
        );
        // 다시 등록하면 새 값이 된다.
        let (t4, _r4) = fake_tx();
        coord
            .pool_register_idle_with("old-a", t4, 10, "h".into(), false, WorkerCaps::CURRENT)
            .await;
        assert_eq!(
            coord.pool_workers_without_body_checks(&ids).await,
            vec!["old-z"]
        );
    }

    /// 스트림 처리기: `Register.checks_body`가 없는 부하기가 본문 검사 run에 등록하면 그 까닭이
    /// 실린 Abort만 받는다.
    #[tokio::test]
    async fn old_worker_register_on_body_check_run_gets_reason() {
        use pb::coordinator_client::CoordinatorClient;
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (st, run_id) = body_check_run(&db, true).await;
        let url = serve_coordinator(st).await;
        let mut client = CoordinatorClient::connect(url).await.unwrap();
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        tx.send(WorkerMessage {
            payload: Some(WorkerPayload::Register(pb::Register {
                worker_id: "w-old".into(),
                run_id: run_id.clone(),
                records_body: true,
                accepts_setup_bundles: true,
                applies_connection_mode: true,
                ..Default::default()
            })),
        })
        .await
        .unwrap();
        let mut stream = client
            .channel(ReceiverStream::new(rx))
            .await
            .unwrap()
            .into_inner();
        let mut got = Vec::new();
        while let Ok(Ok(Some(m))) =
            tokio::time::timeout(Duration::from_secs(5), stream.message()).await
        {
            got.extend(m.payload);
        }
        let kinds: Vec<_> = got.iter().map(payload_kind).collect();
        assert_eq!(kinds, ["abort"]);
        let Some(ServerPayload::Abort(a)) = got.first() else {
            unreachable!()
        };
        assert_eq!(
            a.reason,
            old_worker_body_check_message(&["w-old".to_string()])
        );
    }

    #[test]
    fn old_worker_body_check_message_text() {
        const TAIL: &str = " 옛 버전이라 응답 본문 검사를 할 수 없습니다 — 그 부하기를 새 버전으로 올리거나 본문 검사 줄을 빼고 실행하세요";
        assert_eq!(
            old_worker_body_check_message(&["w1".to_string()]),
            format!("부하기 w1이(가){TAIL}")
        );
        let six: Vec<String> = (1..=6).map(|i| format!("w{i}")).collect();
        assert_eq!(
            old_worker_body_check_message(&six),
            format!("부하기 w1, w2, w3, w4, w5 외 1개가{TAIL}")
        );
    }

    // ---- 실패 응답 칸(B1 R6·R8): 상한 할당 · 옛 부하기 막기 ----

    fn ff_snapshot() -> Arc<crate::failure_fields::FailureFieldsSnapshot> {
        Arc::new(crate::failure_fields::FailureFieldsSnapshot {
            max_values: 7,
            max_chars: 9,
            steps: vec![crate::failure_fields::SnapshotStep {
                step_id: "S1".into(),
                code: "$.code".into(),
                message: None,
            }],
        })
    }

    /// 칸을 고른 스텝이 있는(`with_fields`) run 하나를 `enqueue`한다.
    async fn failure_fields_run(db: &Db, with_fields: bool) -> (CoordinatorState, String) {
        let run_id = seed_run(db).await;
        let coord = CoordinatorState::new(db.clone());
        let base = PendingAssignment {
            failure_fields: with_fields.then(ff_snapshot),
            ..base_assignment()
        };
        coord
            .enqueue(run_id.clone(), base, 1, 4, None, LONG, LONG)
            .await;
        (coord, run_id)
    }

    /// `failure_fields_run(true)` + 부하기 `w0`을 구성원으로 등록한다.
    async fn ff_member_run(db: &Db) -> (CoordinatorState, String) {
        let (coord, run_id) = failure_fields_run(db, true).await;
        let (tx, _rx) = fake_tx();
        coord.register(&run_id, "w0", tx).await;
        (coord, run_id)
    }

    const NO_FAILURE_FIELDS: WorkerCaps = WorkerCaps {
        collects_failure_fields: false,
        ..WorkerCaps::CURRENT
    };

    #[tokio::test]
    async fn reject_old_worker_failure_fields_run_only() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id) = failure_fields_run(&db, true).await;
        assert_eq!(
            coord
                .reject_old_worker(&run_id, "w", WorkerCaps::CURRENT)
                .await,
            None
        );
        let want = old_worker_failure_fields_message(&["w".to_string()]);
        assert_eq!(
            coord
                .reject_old_worker(&run_id, "w", NO_FAILURE_FIELDS)
                .await,
            Some(want.clone())
        );
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Failed);
        assert_eq!(row.message.as_deref(), Some(want.as_str()));
        assert!(coord.runs.lock().await.get(&run_id).is_none());

        // 칸 없는 run은 옛 부하기도 받는다.
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id) = failure_fields_run(&db, false).await;
        assert_eq!(
            coord
                .reject_old_worker(&run_id, "w", NO_FAILURE_FIELDS)
                .await,
            None
        );
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Pending);
        assert!(coord.runs.lock().await.get(&run_id).is_some());
    }

    /// 여러 능력이 모자라면 앞선 글(글자 인코딩)이 먼저다.
    #[tokio::test]
    async fn failure_fields_message_comes_after_charset() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        let base = PendingAssignment {
            decodes_charset: true,
            failure_fields: Some(ff_snapshot()),
            ..base_assignment()
        };
        coord
            .enqueue(run_id.clone(), base, 1, 4, None, LONG, LONG)
            .await;
        let caps = WorkerCaps {
            decodes_charset: false,
            collects_failure_fields: false,
            ..WorkerCaps::CURRENT
        };
        assert_eq!(
            coord.reject_old_worker(&run_id, "w", caps).await,
            Some(old_worker_charset_message(&["w".to_string()]))
        );
    }

    #[tokio::test]
    async fn assignment_carries_failure_field_limits() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id) = failure_fields_run(&db, true).await;
        let (tx0, _r0) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        let (a, _streams, _setup) = coord
            .assignment_for(&run_id, "w0", 0, 1, 0, 4, None)
            .await
            .unwrap();
        assert_eq!(
            a.failure_field_limits,
            Some(pb::FailureFieldLimits {
                max_values: 7,
                max_chars: 9,
            })
        );

        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id) = failure_fields_run(&db, false).await;
        let (tx0, _r0) = fake_tx();
        coord.register(&run_id, "w0", tx0).await;
        let (a, _streams, _setup) = coord
            .assignment_for(&run_id, "w0", 0, 1, 0, 4, None)
            .await
            .unwrap();
        assert_eq!(a.failure_field_limits, None);
    }

    #[tokio::test]
    async fn pool_reregister_updates_collects_failure_fields() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db);
        let (t1, _r1) = fake_tx();
        let (t2, _r2) = fake_tx();
        let (t3, _r3) = fake_tx();
        coord
            .pool_register_idle_with("old-z", t1, 10, "h".into(), false, NO_FAILURE_FIELDS)
            .await;
        coord
            .pool_register_idle_with("new", t2, 10, "h".into(), false, WorkerCaps::CURRENT)
            .await;
        coord
            .pool_register_idle_with("old-a", t3, 10, "h".into(), false, NO_FAILURE_FIELDS)
            .await;
        let ids: Vec<String> = ["old-z", "new", "old-a", "gone"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(
            coord.pool_workers_without_failure_fields(&ids).await,
            vec!["old-a", "old-z"]
        );
        // 같은 id로 새 버전이 다시 등록하면(재연결 갱신 자리) 더 막히지 않는다.
        let (t4, _r4) = fake_tx();
        coord
            .pool_register_idle_with("old-a", t4, 10, "h".into(), false, WorkerCaps::CURRENT)
            .await;
        assert_eq!(
            coord.pool_workers_without_failure_fields(&ids).await,
            vec!["old-z"]
        );
    }

    // ---- 흐름 나누기(request-mix A1 R7): 옛 부하기 막기 ----

    const NO_REQUEST_MIX: WorkerCaps = WorkerCaps {
        runs_request_mix: false,
        ..WorkerCaps::CURRENT
    };

    /// 모자란 능력이 흐름 나누기 하나뿐이어도 막고, 실패 응답 칸도 모자라면 그 글이 먼저다.
    #[tokio::test]
    async fn reject_old_worker_request_mix_run() {
        for (fields, caps, want) in [
            (
                false,
                NO_REQUEST_MIX,
                old_worker_request_mix_message(&["w".to_string()]),
            ),
            (
                true,
                WorkerCaps {
                    collects_failure_fields: false,
                    ..NO_REQUEST_MIX
                },
                old_worker_failure_fields_message(&["w".to_string()]),
            ),
        ] {
            let db = crate::store::connect("sqlite::memory:").await.unwrap();
            let run_id = seed_run(&db).await;
            let coord = CoordinatorState::new(db.clone());
            let base = PendingAssignment {
                has_mix: true,
                failure_fields: fields.then(ff_snapshot),
                ..base_assignment()
            };
            coord
                .enqueue(run_id.clone(), base, 1, 4, None, LONG, LONG)
                .await;
            assert_eq!(
                coord
                    .reject_old_worker(&run_id, "w", WorkerCaps::CURRENT)
                    .await,
                None
            );
            assert_eq!(
                coord.reject_old_worker(&run_id, "w", caps).await,
                Some(want.clone())
            );
            let row = runs::get(&db, &run_id).await.unwrap().unwrap();
            assert_eq!(row.status, RunStatus::Failed);
            assert_eq!(row.message.as_deref(), Some(want.as_str()));
        }
    }

    // ---- 연결 방식(connection-mode A1 R11): 옛 부하기 막기 ----

    const NO_CONNECTION_MODE: WorkerCaps = WorkerCaps {
        applies_connection_mode: false,
        ..WorkerCaps::CURRENT
    };

    #[tokio::test]
    async fn reject_old_worker_connection_mode_table() {
        let stage = pb::Stage {
            target: 3,
            duration_seconds: 5,
        };
        let mut fixed_new = base_assignment();
        fixed_new.profile.connection_mode = 1;
        let mut curve = base_assignment();
        curve.profile.vu_stages = vec![stage];
        let mut curve_new = curve.clone();
        curve_new.profile.connection_mode = 1;
        let mut rate = base_assignment();
        rate.profile.target_rps = Some(3);
        let mut stages = base_assignment();
        stages.profile.stages = vec![stage];
        let mut rate_new = rate.clone();
        rate_new.profile.connection_mode = 1;
        for (name, base, per_iteration) in [
            ("fixed reuse", base_assignment(), None),
            ("curve reuse", curve, None),
            ("fixed per_iteration", fixed_new, Some(true)),
            ("curve per_iteration", curve_new, Some(true)),
            ("target_rps reuse", rate, Some(false)),
            ("stages reuse", stages, Some(false)),
            (
                "request_mix reuse",
                request_targets_assignment(4),
                Some(false),
            ),
            ("target_rps per_iteration", rate_new, Some(true)),
        ] {
            let db = crate::store::connect("sqlite::memory:").await.unwrap();
            let run_id = seed_run(&db).await;
            let coord = CoordinatorState::new(db.clone());
            coord
                .enqueue(run_id.clone(), base, 1, 4, None, LONG, LONG)
                .await;
            assert_eq!(
                coord
                    .reject_old_worker(&run_id, "w", WorkerCaps::CURRENT)
                    .await,
                None,
                "{name}"
            );
            let want = per_iteration.map(|p| old_worker_connection_mode_message(&["w".into()], p));
            assert_eq!(
                coord
                    .reject_old_worker(&run_id, "w", NO_CONNECTION_MODE)
                    .await,
                want,
                "{name}"
            );
            let row = runs::get(&db, &run_id).await.unwrap().unwrap();
            assert_eq!(row.status == RunStatus::Failed, want.is_some(), "{name}");
            assert_eq!(row.message, want, "{name}");
        }
    }

    /// 모자란 능력이 여럿이면 연결 방식 글은 맨 뒤다.
    #[tokio::test]
    async fn old_worker_connection_mode_message_comes_after_older_reasons() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db);
        coord
            .enqueue(
                run_id.clone(),
                request_targets_assignment(4),
                1,
                4,
                None,
                LONG,
                LONG,
            )
            .await;
        let caps = WorkerCaps {
            runs_request_mix: false,
            ..NO_CONNECTION_MODE
        };
        assert_eq!(
            coord.reject_old_worker(&run_id, "w", caps).await,
            Some(old_worker_request_targets_message(&["w".to_string()]))
        );
    }

    #[test]
    fn old_worker_connection_mode_message_text() {
        assert_eq!(
            old_worker_connection_mode_message(&["w1".to_string()], true),
            "부하기 w1이(가) 옛 버전이라 「반복마다 새 연결」로 실행할 수 없습니다 — 그 부하기를 새 버전으로 올리세요"
        );
        assert_eq!(
            old_worker_connection_mode_message(&["w1".to_string()], false),
            "부하기 w1이(가) 옛 버전이라 도착률 방식에서 연결을 이어 쓰지 못합니다 — 그 부하기를 새 버전으로 올리세요"
        );
    }

    // ---- 요청별 목표(request-mix A2): 부하기마다 자기 차례를 알게 하기 ----

    /// 흐름 둘·60초짜리 `request_mix`가 든 배정(시나리오에는 `mix`가 없다).
    fn request_targets_assignment(slots: u32) -> PendingAssignment {
        let mut base = base_assignment();
        base.profile.vus = 0;
        base.profile.duration_seconds = 0;
        base.profile.max_in_flight = Some(slots);
        base.profile.request_mix = Some(pb::RequestMix {
            segments: vec![pb::FlowSegment {
                duration_seconds: 60,
                start: vec![3.0, 1.0],
                end: vec![5.0, 0.5],
            }],
            repeat: 2,
            owner_weights: vec![],
            owner_index: 0,
            start_at_ms: None,
        });
        base
    }

    #[test]
    fn request_mix_start_is_the_first_whole_second_after_the_lead() {
        // 여유 500 ms를 더한 시각 이상인 첫 정각 초.
        assert_eq!(request_mix_start_ms(10_499), 11_000);
        assert_eq!(request_mix_start_ms(10_500), 11_000);
        assert_eq!(request_mix_start_ms(10_501), 12_000);
        assert_eq!(request_mix_start_ms(i64::MAX), i64::MAX);
    }

    /// 등록·배정을 `n`대에 하고 각 배정의 `start_at_ms`를 돌려준다.
    async fn start_times(
        coord: &CoordinatorState,
        run_id: &str,
        n: u32,
    ) -> Vec<Option<Option<i64>>> {
        let mut out = Vec::new();
        for i in 0..n {
            let (tx, _rx) = fake_tx();
            let (shard_index, shard_count, vu_offset, vu_count) =
                match coord.register(run_id, &format!("w{i}"), tx).await {
                    RegisterOutcome::Assigned {
                        shard_index,
                        shard_count,
                        vu_offset,
                        vu_count,
                        ..
                    }
                    | RegisterOutcome::Resend {
                        shard_index,
                        shard_count,
                        vu_offset,
                        vu_count,
                    } => (shard_index, shard_count, vu_offset, vu_count),
                    other => panic!("expected a shard: {other:?}"),
                };
            let (a, _, _) = coord
                .assignment_for(
                    run_id,
                    &format!("w{i}"),
                    shard_index,
                    shard_count,
                    vu_offset,
                    vu_count,
                    None,
                )
                .await
                .expect("assignment");
            out.push(a.profile.unwrap().request_mix.map(|m| m.start_at_ms));
        }
        out
    }

    #[tokio::test]
    async fn request_mix_start_is_chosen_once_per_run() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db);
        coord
            .enqueue(
                run_id.clone(),
                request_targets_assignment(30),
                3,
                30,
                None,
                LONG,
                LONG,
            )
            .await;
        let before = crate::store::now_ms();
        let first = start_times(&coord, &run_id, 3).await;
        let after = crate::store::now_ms();
        let start = first[0].unwrap().expect("start time");
        assert_eq!(start % 1_000, 0);
        assert!(
            (before + 500..after + 1_500).contains(&start),
            "{before} {start} {after}"
        );
        assert_eq!(first, vec![Some(Some(start)); 3]);
        // 새로 고른다면 다른 초가 나올 만큼 지난 뒤 다시 보낸다.
        tokio::time::sleep(std::time::Duration::from_millis(1_100)).await;
        assert_eq!(start_times(&coord, &run_id, 3).await, first);
    }

    /// 풀 배정을 한 대에 하고 (배정에 실은 `start_at_ms`, 저장한 `runs.started_at`)을 돌려준다.
    async fn started_by_pool_assignment(base: PendingAssignment) -> (Option<i64>, i64) {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        let (tx, mut rx) = fake_tx();
        coord
            .pool_register_idle("w0", tx, 100, "host".into(), false)
            .await;
        let reserved = coord.reserve_idle_pool(&run_id, 1).await;
        coord
            .enqueue(run_id.clone(), base, 1, 4, None, LONG, LONG)
            .await;
        coord
            .assign_pool_workers(&run_id, reserved, 600_000)
            .await
            .unwrap();
        let sent = loop {
            let msg = rx.try_recv().expect("assignment").unwrap();
            if let Some(ServerPayload::Assignment(a)) = msg.payload {
                break a.profile.unwrap().request_mix.and_then(|m| m.start_at_ms);
            }
        };
        let row = runs::get(&db, &run_id).await.unwrap().unwrap();
        assert_eq!(row.status, RunStatus::Running);
        (sent, row.started_at.expect("started_at"))
    }

    /// run마다 띄운 부하기처럼 gRPC로 등록하고 (배정의 `start_at_ms`, `runs.started_at`)을 돌려준다.
    async fn started_by_registration(base: PendingAssignment) -> (Option<i64>, i64) {
        use pb::coordinator_client::CoordinatorClient;
        use pb::coordinator_server::CoordinatorServer;

        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db.clone());
        coord
            .enqueue(run_id.clone(), base, 1, 4, None, LONG, LONG)
            .await;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let svc = CoordinatorService { state: coord };
        tokio::spawn(async move {
            tonic::transport::Server::builder()
                .add_service(CoordinatorServer::new(svc))
                .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
                .await
        });
        let mut client = CoordinatorClient::connect(format!("http://{addr}"))
            .await
            .unwrap();
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        tx.send(WorkerMessage {
            payload: Some(WorkerPayload::Register(pb::Register {
                worker_id: "w0".into(),
                run_id: run_id.clone(),
                capacity_vus: 100,
                hostname: "h".into(),
                runs_request_mix: true,
                applies_connection_mode: true,
                ..Default::default()
            })),
        })
        .await
        .unwrap();
        let mut stream = client
            .channel(ReceiverStream::new(rx))
            .await
            .unwrap()
            .into_inner();
        let sent = loop {
            let msg = tokio::time::timeout(Duration::from_secs(5), stream.message())
                .await
                .expect("no assignment")
                .unwrap()
                .expect("stream closed");
            if let Some(ServerPayload::Assignment(a)) = msg.payload {
                break a.profile.unwrap().request_mix.and_then(|m| m.start_at_ms);
            }
        };
        // 상태는 배정을 보낸 뒤에 적는다.
        let started = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let row = runs::get(&db, &run_id).await.unwrap().unwrap();
                if row.status == RunStatus::Running {
                    break row.started_at.expect("started_at");
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("run never became running");
        drop(tx);
        (sent, started)
    }

    #[tokio::test]
    async fn pool_assignment_records_the_load_start_of_a_request_mix_run() {
        let (sent, started) = started_by_pool_assignment(request_targets_assignment(30)).await;
        assert_eq!(Some(started), sent);
    }

    #[tokio::test]
    async fn registration_records_the_load_start_of_a_request_mix_run() {
        let (sent, started) = started_by_registration(request_targets_assignment(30)).await;
        assert_eq!(Some(started), sent);
    }

    #[tokio::test]
    async fn run_without_request_mix_records_the_assignment_time() {
        for pool in [true, false] {
            let before = crate::store::now_ms();
            let (sent, started) = if pool {
                started_by_pool_assignment(base_assignment()).await
            } else {
                started_by_registration(base_assignment()).await
            };
            assert_eq!(sent, None);
            assert!(
                (before..=crate::store::now_ms()).contains(&started),
                "pool={pool} {before} {started}"
            );
        }
    }

    #[tokio::test]
    async fn run_without_request_mix_gets_no_start_time() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await;
        let coord = CoordinatorState::new(db);
        coord
            .enqueue(run_id.clone(), base_assignment(), 1, 4, None, LONG, LONG)
            .await;
        assert_eq!(start_times(&coord, &run_id, 1).await, vec![None]);
    }

    #[tokio::test]
    async fn owner_weights_are_filled_for_every_shard_count() {
        // (슬롯 수, 예약한 몫, 부하기별 슬롯). 한 대인 경우가 핵심이다 — 나누기가 한 대면 바로 돌아간다.
        type Case = (u32, Option<Vec<(u32, u32)>>, Vec<u32>);
        let cases: Vec<Case> = vec![
            (30, None, vec![30]),
            (30, Some(vec![(0, 30)]), vec![30]),
            (30, Some(vec![(0, 6), (6, 24)]), vec![6, 24]),
            (10, None, vec![4, 3, 3]),
        ];
        for (slots, counts, want) in cases {
            let db = crate::store::connect("sqlite::memory:").await.unwrap();
            let run_id = seed_run(&db).await;
            let coord = CoordinatorState::new(db);
            let base = request_targets_assignment(slots);
            let sent = base.profile.request_mix.clone().unwrap();
            coord
                .enqueue(
                    run_id.clone(),
                    base,
                    want.len() as u32,
                    slots,
                    counts.clone(),
                    LONG,
                    LONG,
                )
                .await;
            for (i, own) in want.iter().enumerate() {
                let w = format!("w{i}");
                let (tx, _rx) = fake_tx();
                let RegisterOutcome::Assigned {
                    shard_index,
                    shard_count,
                    vu_offset,
                    vu_count,
                    ..
                } = coord.register(&run_id, &w, tx).await
                else {
                    panic!("expected Assigned");
                };
                let (a, _, _) = coord
                    .assignment_for(
                        &run_id,
                        &w,
                        shard_index,
                        shard_count,
                        vu_offset,
                        vu_count,
                        None,
                    )
                    .await
                    .expect("assignment");
                let p = a.profile.unwrap();
                let mix = p.request_mix.unwrap();
                assert_eq!(mix.owner_weights, want, "slots={slots} counts={counts:?}");
                assert_eq!(mix.owner_index, i as u32);
                assert_eq!(p.max_in_flight, Some(*own));
                assert_eq!(mix.segments, sent.segments, "구간은 나누지 않는다");
                assert_eq!(mix.repeat, sent.repeat);
            }
        }
    }

    /// `request_mix` run은 시나리오에 `mix`가 있든 없든 요청별 목표 글이다.
    #[tokio::test]
    async fn reject_old_worker_request_targets_run() {
        for has_mix in [false, true] {
            let db = crate::store::connect("sqlite::memory:").await.unwrap();
            let run_id = seed_run(&db).await;
            let coord = CoordinatorState::new(db.clone());
            let base = PendingAssignment {
                has_mix,
                ..request_targets_assignment(4)
            };
            coord
                .enqueue(run_id.clone(), base, 1, 4, None, LONG, LONG)
                .await;
            assert_eq!(
                coord
                    .reject_old_worker(&run_id, "w", WorkerCaps::CURRENT)
                    .await,
                None
            );
            let want = "부하기 w이(가) 옛 버전이라 요청별 목표로 실행할 수 없습니다 — 그 부하기를 새 버전으로 올리거나 다른 부하 방식으로 실행하세요";
            assert_eq!(
                coord
                    .reject_old_worker(&run_id, "w", NO_REQUEST_MIX)
                    .await
                    .as_deref(),
                Some(want),
                "has_mix={has_mix}"
            );
            let row = runs::get(&db, &run_id).await.unwrap().unwrap();
            assert_eq!(row.status, RunStatus::Failed);
            assert_eq!(row.message.as_deref(), Some(want));
        }
    }

    #[tokio::test]
    async fn pool_reregister_updates_runs_request_mix() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let coord = CoordinatorState::new(db);
        let (t1, _r1) = fake_tx();
        let (t2, _r2) = fake_tx();
        coord
            .pool_register_idle_with("old", t1, 10, "h".into(), false, NO_REQUEST_MIX)
            .await;
        coord
            .pool_register_idle_with("new", t2, 10, "h".into(), false, WorkerCaps::CURRENT)
            .await;
        let ids: Vec<String> = ["old", "new", "gone"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(
            coord.pool_workers_without_request_mix(&ids).await,
            vec!["old"]
        );
        let (t3, _r3) = fake_tx();
        coord
            .pool_register_idle_with("old", t3, 10, "h".into(), false, WorkerCaps::CURRENT)
            .await;
        assert!(
            coord
                .pool_workers_without_request_mix(&ids)
                .await
                .is_empty()
        );
    }

    #[test]
    fn old_worker_failure_fields_message_text() {
        const TAIL: &str = " 옛 버전이라 실패 응답 칸을 모으지 못합니다 — 그 부하기를 새 버전으로 올리거나 스텝의 실패 응답 칸을 빼고 실행하세요";
        assert_eq!(
            old_worker_failure_fields_message(&["w1".to_string()]),
            format!("부하기 w1이(가){TAIL}")
        );
    }

    // ---- 실패 응답 칸 받기·거르기·저장(B1 R4) ----

    fn ff_window(ts: i64, error_count: u64, f: Option<pb::FailureFields>) -> pb::MetricWindow {
        pb::MetricWindow {
            failure_kinds: None,
            ts_second: ts,
            step_id: "S1".to_string(),
            count: error_count.max(1),
            error_count,
            hdr_histogram: vec![1],
            status_counts: Default::default(),
            failed_hdr_histogram: None,
            body_hdr_histogram: None,
            body_failed_hdr_histogram: None,
            failure_fields: f,
        }
    }

    fn ff_code(id: u32, count: u64) -> pb::FailureCode {
        pb::FailureCode {
            code_id: id,
            count,
            message: None,
            varies: false,
        }
    }

    fn ff_val(id: u32, text: &str) -> pb::FailureFieldValue {
        pb::FailureFieldValue {
            step_id: "S1".to_string(),
            slot: 0,
            id,
            text: text.to_string(),
            truncated: false,
        }
    }

    fn ff_batch(
        run_id: &str,
        windows: Vec<pb::MetricWindow>,
        values: Vec<pb::FailureFieldValue>,
    ) -> pb::MetricBatch {
        pb::MetricBatch {
            run_id: run_id.to_string(),
            worker_id: "w0".to_string(),
            windows,
            failure_field_values: values,
            ..Default::default()
        }
    }

    async fn stored_cells(db: &Db, run_id: &str) -> Vec<(i64, Option<Vec<u8>>)> {
        sqlx::query_as(
            "SELECT ts_second, failure_fields FROM run_metrics WHERE run_id = ? ORDER BY ts_second",
        )
        .bind(run_id)
        .fetch_all(db)
        .await
        .unwrap()
    }

    async fn stored_values(db: &Db, run_id: &str) -> Vec<(i64, String, bool)> {
        sqlx::query_as(
            "SELECT id, text, truncated FROM run_failure_field_values WHERE run_id = ? ORDER BY id",
        )
        .bind(run_id)
        .fetch_all(db)
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn ingest_stores_fields_and_values() {
        use prost::Message;
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id) = ff_member_run(&db).await; // K=7, L=9
        let good = pb::FailureFields {
            codes: vec![ff_code(0, 2), ff_code(6, 1)],
            other: 1,
            ..Default::default()
        };
        let bad = pb::FailureFields {
            codes: vec![ff_code(7, 4)], // id >= K
            ..Default::default()
        };
        let batch = ff_batch(
            &run_id,
            vec![
                ff_window(10, 4, Some(good.clone())),
                ff_window(11, 4, Some(bad)),
                ff_window(12, 0, None),
            ],
            vec![
                ff_val(0, "E1"),
                ff_val(6, "0123456789ABC"), // L=9로 다시 잘림
                ff_val(7, "넘침"),          // id == K는 버림
            ],
        );
        ingest_metrics(&coord, &batch).await;
        let cells = stored_cells(&db, &run_id).await;
        assert_eq!(cells.len(), 3, "다른 칸은 그대로 저장");
        assert_eq!(
            pb::FailureFields::decode(cells[0].1.as_deref().unwrap()).unwrap(),
            good
        );
        assert_eq!(cells[1].1, None, "거른 창은 NULL");
        assert_eq!(cells[2].1, None);
        assert_eq!(
            stored_values(&db, &run_id).await,
            vec![
                (0, "E1".to_string(), false),
                (6, "012345678".to_string(), true)
            ]
        );
    }

    #[tokio::test]
    async fn ingest_without_snapshot_drops_fields() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id) = failure_fields_run(&db, false).await;
        let f = pb::FailureFields {
            codes: vec![ff_code(0, 1)],
            ..Default::default()
        };
        let batch = ff_batch(
            &run_id,
            vec![ff_window(10, 1, Some(f))],
            vec![ff_val(0, "E")],
        );
        ingest_metrics(&coord, &batch).await;
        assert_eq!(stored_cells(&db, &run_id).await, vec![(10, None)]);
        assert!(stored_values(&db, &run_id).await.is_empty());
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM run_metrics WHERE run_id = ?")
            .bind(&run_id)
            .fetch_one(&db)
            .await
            .unwrap();
        assert_eq!(n, 1, "다른 칸은 저장");
    }

    #[tokio::test]
    async fn late_values_after_run_left_memory_are_stored() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await; // 메모리 표에 없다
        sqlx::query("UPDATE runs SET failure_fields_snapshot = ? WHERE id = ?")
            .bind(ff_snapshot().to_json())
            .bind(&run_id)
            .execute(&db)
            .await
            .unwrap();
        crate::store::worker_health::insert_run_member(&db, &run_id, "w0", false, false, None)
            .await
            .unwrap();
        let coord = CoordinatorState::new(db.clone());
        // 사전 항목만 든 배치(창 없음).
        let batch = ff_batch(&run_id, vec![], vec![ff_val(2, "늦음"), ff_val(9, "버림")]);
        ingest_metrics(&coord, &batch).await;
        assert_eq!(
            stored_values(&db, &run_id).await,
            vec![(2, "늦음".to_string(), false)]
        );
        // 창도 DB 스냅샷으로 거른다.
        let f = pb::FailureFields {
            codes: vec![ff_code(2, 1)],
            ..Default::default()
        };
        let batch = ff_batch(&run_id, vec![ff_window(10, 1, Some(f))], vec![]);
        ingest_metrics(&coord, &batch).await;
        assert!(stored_cells(&db, &run_id).await[0].1.is_some());
    }

    /// 구성원이 아닌 부하기가 보낸 실패 응답 칸(창 칸·사전 항목)은 버리고 다른 창 칸은 저장한다.
    #[tokio::test]
    async fn ingest_drops_failure_fields_from_non_member() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id) = ff_member_run(&db).await;
        let f = pb::FailureFields {
            codes: vec![ff_code(0, 1)],
            ..Default::default()
        };
        let mut stranger = ff_batch(
            &run_id,
            vec![ff_window(10, 1, Some(f.clone()))],
            vec![ff_val(0, "남의 값")],
        );
        stranger.worker_id = "wX".to_string();
        ingest_metrics(&coord, &stranger).await;
        assert_eq!(
            stored_cells(&db, &run_id).await,
            vec![(10, None)],
            "창은 저장, 칸은 NULL"
        );
        assert!(stored_values(&db, &run_id).await.is_empty());
        // 구성원의 것은 저장한다.
        let batch = ff_batch(
            &run_id,
            vec![ff_window(11, 1, Some(f))],
            vec![ff_val(0, "E")],
        );
        ingest_metrics(&coord, &batch).await;
        let cells = stored_cells(&db, &run_id).await;
        assert!(cells[1].1.is_some(), "구성원의 칸은 저장");
        assert_eq!(
            stored_values(&db, &run_id).await,
            vec![(0, "E".to_string(), false)]
        );
    }

    /// 메모리 표를 떠난 run: `run_workers` 줄이 있는 부하기의 칸만 저장한다.
    #[tokio::test]
    async fn late_failure_fields_need_run_workers_row() {
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let run_id = seed_run(&db).await; // 메모리 표에 없다
        sqlx::query("UPDATE runs SET failure_fields_snapshot = ? WHERE id = ?")
            .bind(ff_snapshot().to_json())
            .bind(&run_id)
            .execute(&db)
            .await
            .unwrap();
        crate::store::worker_health::insert_run_member(&db, &run_id, "w0", false, false, None)
            .await
            .unwrap();
        let coord = CoordinatorState::new(db.clone());
        let f = pb::FailureFields {
            codes: vec![ff_code(2, 1)],
            ..Default::default()
        };
        let mut stranger = ff_batch(
            &run_id,
            vec![ff_window(10, 1, Some(f.clone()))],
            vec![ff_val(2, "남의 값")],
        );
        stranger.worker_id = "wX".to_string();
        ingest_metrics(&coord, &stranger).await;
        assert_eq!(stored_cells(&db, &run_id).await, vec![(10, None)]);
        assert!(stored_values(&db, &run_id).await.is_empty());
        let batch = ff_batch(
            &run_id,
            vec![ff_window(11, 1, Some(f))],
            vec![ff_val(2, "늦음")],
        );
        ingest_metrics(&coord, &batch).await;
        let cells = stored_cells(&db, &run_id).await;
        assert!(cells[1].1.is_some(), "구성원 줄이 있는 부하기의 칸은 저장");
        assert_eq!(
            stored_values(&db, &run_id).await,
            vec![(2, "늦음".to_string(), false)]
        );
    }

    #[tokio::test]
    async fn warn_has_no_value_text() {
        use std::sync::{Arc, Mutex};
        #[derive(Clone, Default)]
        struct Buf(Arc<Mutex<Vec<u8>>>);
        impl std::io::Write for Buf {
            fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(b);
                Ok(b.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Buf {
            type Writer = Buf;
            fn make_writer(&'a self) -> Buf {
                self.clone()
            }
        }
        let buf = Buf::default();
        let sub = tracing_subscriber::fmt()
            .with_writer(buf.clone())
            .with_ansi(false)
            .with_max_level(tracing::Level::WARN)
            .finish();
        let _g = tracing::subscriber::set_default(sub);
        // 다른 테스트가 먼저 이 경고 자리를 「구독자 없음」으로 굳혔을 수 있다 — 관심 캐시를 다시 만든다.
        tracing::callsite::rebuild_interest_cache();
        let db = crate::store::connect("sqlite::memory:").await.unwrap();
        let (coord, run_id) = ff_member_run(&db).await;
        let bad = pb::FailureFields {
            codes: vec![ff_code(0, 1)],
            ..Default::default()
        };
        let mut v = ff_val(0, "SECRET-VALUE");
        v.step_id = "SECRET-STEP".to_string();
        let batch = ff_batch(&run_id, vec![ff_window(10, 9, Some(bad))], vec![v]);
        ingest_metrics(&coord, &batch).await;
        let text = String::from_utf8(buf.0.lock().unwrap().clone()).unwrap();
        assert!(text.contains("sum_mismatch"), "{text}");
        assert!(text.contains("failure field"), "{text}");
        assert!(!text.contains("SECRET"), "{text}");
    }
}
