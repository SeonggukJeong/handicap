//! k6를 띄워 시험 하나를 정답 서버에 대고 돌리고, 끝난 모습을 `ToolRun`으로 만든다.
//! 도구가 낸 글자(표준 출력·표준 오류)와 경로는 사유 글에 싣지 않는다 — 사유는 이 파일의 상수와 종료 코드뿐이다.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::cases::CaseSpec;
use crate::driver::{MAX_BODY, SETTLE_SLEEP, SETTLE_WITHIN, create_private_dir};
use crate::record::CaseLog;
use crate::seconds::request_span;
use crate::server::TruthServer;
use crate::tools::{NO_ANSWER_REASON, Side, ToolKind, first_version, truth_of};
use crate::tools_k6::{
    CONFIG_NAME, CONFIG_TEXT, K6_ARGS, SCRIPT_NAME, SUMMARY_NAME, UNREADABLE, load_of,
    parse_summary, script,
};
use crate::tools_proc::{Exit, Launch, ScratchDir, run_bounded};
use crate::wake::{Stalls, WakeDelay, WakeProbe, stall_limit_us};

pub struct ToolBin {
    pub kind: ToolKind,
    pub path: PathBuf,
    pub version: String,
}

pub const NOT_FOUND: &str = "PATH에서 찾지 못함";
pub const NOT_RUNNABLE: &str = "띄우지 못함";
pub const NO_VERSION: &str = "판 번호를 읽지 못함";

const PROBE_LIMIT: Duration = Duration::from_secs(30);
const VERSION_BYTES: usize = 4096;

/// 판 번호를 물어 쓸 수 있는지 본다(R4): `<path> version`이 30초 안에 종료 코드 0, 출력 앞 4,096바이트에서 `first_version`.
/// `path`가 None이면 이름 `k6`로 띄운다(운영체제가 PATH에서 찾는다). 띄우지 못하면 `path`가 None일 때 Err(NOT_FOUND),
/// Some일 때 Err(NOT_RUNNABLE). 그 밖은 Err(NO_VERSION). `Some`인 `path`는 절대 경로여야 한다(부른 쪽이 `canonicalize`한다 —
/// 작업 폴더를 임시 폴더로 바꿔 띄우므로 상대 경로는 다른 파일을 가리킨다). `None`이면 돌려주는 `ToolBin.path`는
/// 맨 이름 `k6`이고 띄울 때마다 PATH에서 찾는다. 이때도 `K6_` 환경 변수는 뺀다.
pub async fn probe_k6(path: Option<&Path>, cwd: &Path) -> Result<ToolBin, &'static str> {
    let program = path.unwrap_or(Path::new("k6"));
    let finished = run_bounded(Launch {
        program,
        args: &["version"],
        cwd,
        limit: PROBE_LIMIT,
        keep_stdout: VERSION_BYTES,
        drop_env_prefixes: &["K6_"],
        kill_leftovers: false,
    })
    .await;
    match finished.exit {
        Exit::SpawnFailed => Err(if path.is_none() {
            NOT_FOUND
        } else {
            NOT_RUNNABLE
        }),
        Exit::Code(0) => match first_version(&finished.stdout) {
            Some(version) => Ok(ToolBin {
                kind: ToolKind::K6,
                path: program.to_path_buf(),
                version,
            }),
            None => Err(NO_VERSION),
        },
        _ => Err(NO_VERSION),
    }
}

#[derive(Debug)]
pub enum RunState {
    Ran,
    Failed(String),
    Skipped(String),
}

pub struct ToolRun {
    pub kind: ToolKind,
    pub state: RunState,
    /// 그 도구의 등록에 남은 기록 수(실패해도 센 만큼).
    pub requests: u64,
    pub new_conn_requests: u64,
    pub wake: Option<WakeDelay>,
    /// 멈춤 — 그 도구의 요청 구간으로 번호를 매긴 것. 벽시계 초가 든 `StallLog`는 `run_k6_case` 밖으로 내보내지 않는다.
    pub stalls: Option<Stalls>,
    /// 끝까지 돌았을 때만 Some.
    pub side: Option<Side>,
    /// `keep_records`일 때만.
    pub log: Option<CaseLog>,
    /// 부하가 아직 돌고 있을 수 있다 — 뒤를 모두 돌리지 않는다.
    pub may_still_run: bool,
}

pub const LOAD_UNSUPPORTED: &str = "이 시험의 부하 조건을 k6로 옮길 수 없음";
pub const TIMED_OUT: &str = "정한 시간 안에 끝나지 않아 끝냄";
pub const KILL_FAILED: &str = "끝내지 못함";
pub const SPAWN_FAILED: &str = "띄우지 못함";
pub const UNSETTLED: &str = "정답 기록이 정착하지 않음";
pub const RECORD_OVERFLOW: &str = "정답 서버 기록 상한 초과";

pub fn exit_reason(code: i32) -> String {
    format!("종료 코드 {code}")
}

fn bare(state: RunState) -> ToolRun {
    ToolRun {
        kind: ToolKind::K6,
        state,
        requests: 0,
        new_conn_requests: 0,
        wake: None,
        stalls: None,
        side: None,
        log: None,
        may_still_run: false,
    }
}

fn prepare_dir(scratch: &ScratchDir, key: &str, script_text: &str) -> std::io::Result<PathBuf> {
    let dir = scratch.path().join(key);
    match std::fs::remove_dir_all(&dir) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let made = create_private_dir(scratch.path(), key)?;
    std::fs::write(made.join(SCRIPT_NAME), script_text)?;
    std::fs::write(made.join(CONFIG_NAME), CONFIG_TEXT)?;
    Ok(made)
}

fn read_summary(dir: &Path) -> Option<Vec<u8>> {
    let file = dir.join(SUMMARY_NAME);
    // 열기 전에 일반 파일만 통과시킨다 — FIFO는 열기에서 막히고, 심볼릭 링크는 따라가면 길이 0인 끝없는 파일(`/dev/zero`)일 수 있다.
    if !std::fs::symlink_metadata(&file).ok()?.is_file() {
        return None;
    }
    let handle = std::fs::File::open(&file).ok()?;
    let meta = handle.metadata().ok()?;
    if !meta.is_file() || meta.len() > MAX_BODY as u64 {
        return None;
    }
    let mut bytes = Vec::new();
    handle
        .take(MAX_BODY as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() <= MAX_BODY).then_some(bytes)
}

/// k6로 시험 하나를 돌린다. `limit` = 프로세스를 기다릴 시간.
pub async fn run_k6_case(
    server: &TruthServer,
    bin: &ToolBin,
    spec: &CaseSpec,
    scratch: &ScratchDir,
    limit: Duration,
    os: &str,
    keep_records: bool,
) -> ToolRun {
    let Some(load) = load_of(&spec.profile) else {
        return bare(RunState::Failed(LOAD_UNSUPPORTED.to_string()));
    };
    let key = ToolKind::K6.case_key(spec.id);
    server.register(&key, spec.behavior.clone());
    let dir = match prepare_dir(scratch, &key, &script(server.addr(), &key, load)) {
        Ok(d) => d,
        Err(_) => return bare(RunState::Failed(SPAWN_FAILED.to_string())),
    };

    let probe = WakeProbe::start(stall_limit_us(os));
    let finished = run_bounded(Launch {
        program: &bin.path,
        args: &K6_ARGS,
        cwd: &dir,
        limit,
        keep_stdout: 0,
        drop_env_prefixes: &["K6_"],
        kill_leftovers: false,
    })
    .await;
    let (wake, stall_log) = probe.finish();

    tokio::time::sleep(SETTLE_SLEEP).await;
    let settled = server.take_settled(&key, SETTLE_WITHIN).await;
    let log = settled.log;
    let unsettled = settled.unsettled;

    let requests = log.records.len() as u64;
    let new_conn_requests = log.records.iter().filter(|r| r.first_on_conn).count() as u64;
    let stalls = stall_limit_us(os)
        .zip(stall_log)
        .map(|(l, s)| s.numbered(l, request_span(&log)));

    let mut may_still_run = false;
    let mut side = None;
    let state = if finished.exit == Exit::KillFailed {
        may_still_run = true;
        RunState::Failed(KILL_FAILED.to_string())
    } else if unsettled > 0 {
        may_still_run = true;
        RunState::Failed(UNSETTLED.to_string())
    } else {
        match finished.exit {
            Exit::SpawnFailed => RunState::Failed(SPAWN_FAILED.to_string()),
            Exit::TimedOut => RunState::Failed(TIMED_OUT.to_string()),
            Exit::Code(c) if c != 0 => RunState::Failed(exit_reason(c)),
            _ if log.overflowed => RunState::Failed(RECORD_OVERFLOW.to_string()),
            _ => match read_summary(&dir).map(|b| parse_summary(&b)) {
                None | Some(Err(_)) => RunState::Failed(UNREADABLE.to_string()),
                Some(Ok(values)) => match truth_of(&log) {
                    Err(_) => RunState::Failed(NO_ANSWER_REASON.to_string()),
                    Ok(truth) => {
                        side = Some(Side {
                            tool: ToolKind::K6,
                            truth,
                            values,
                        });
                        RunState::Ran
                    }
                },
            },
        }
    };

    ToolRun {
        kind: ToolKind::K6,
        state,
        requests,
        new_conn_requests,
        wake,
        stalls,
        side,
        log: keep_records.then_some(log),
        may_still_run,
    }
}
