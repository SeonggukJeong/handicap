//! 외부 도구 프로세스를 자기 묶음(process group)으로 띄우고, 시간이 넘거나 future가 버려지면 묶음째 끝낸다.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use tokio::io::AsyncReadExt;

use crate::driver::create_private_dir;

/// 시간 넘김으로 끝내기를 보낸 뒤 자식이 거둬지기를 기다리는 한도.
const REAP_WAIT: Duration = Duration::from_secs(5);
/// 자식이 끝난 뒤 표준 출력의 남은 글자를 읽어 주는 한도(자식이 따로 띄운 프로세스가 파이프를 쥐고 있을 수 있다).
const DRAIN_GRACE: Duration = Duration::from_millis(500);

/// `run_bounded`가 묶음에 끝내기를 보낼 때 띄우는 명령.
pub const KILL_PROGRAM: &str = "/bin/kill";

/// 판이 끝나거나 끊기면 지워지는 임시 폴더(0700).
pub struct ScratchDir(PathBuf);

impl ScratchDir {
    pub fn create() -> std::io::Result<ScratchDir> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let stem = format!("handicap-verify-tools-{}-{nanos}", std::process::id());
        create_private_dir(&std::env::temp_dir(), &stem).map(ScratchDir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Exit {
    /// 끝남(신호로 끝났으면 `Code(-1)`).
    Code(i32),
    /// 시간을 넘겨 끝냄, 끝난 것을 확인함.
    TimedOut,
    /// 끝내려 했으나 끝났는지 확인하지 못함.
    KillFailed,
    /// 띄우지 못함.
    SpawnFailed,
}

/// 묶음이 비었는지 본 결과.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupCheck {
    /// 산 프로세스가 없다.
    Empty,
    /// 산 프로세스가 있다.
    Alive,
    /// 비었는지 알 수 없다: `ps`를 띄우지 못했거나 그 종료 코드가 0이 아니다 · `ps`가 `REAP_WAIT` 안에
    /// 한 번도 끝나지 않았다 · 맏이를 기다리다 오류가 났다 · 묶음 번호가 없다(유닉스가 아닌 곳).
    Unknown,
}

/// `stdout`은 앞 `keep_stdout` 바이트만.
pub struct Finished {
    pub exit: Exit,
    pub stdout: Vec<u8>,
    /// `exit`가 `KillFailed`일 때 끝내지 못한 까닭 — 산 프로세스를 봤으면(묶음의 맏이가 거둬지지 않은 것도) `Alive`,
    /// 그 밖은 `Unknown`. `KillFailed`가 아니면 None.
    pub left: Option<GroupCheck>,
}

/// `program args…`를 `cwd`에서 띄우고 `limit` 안에 끝나기를 기다린다.
/// 표준 입력은 닫고, 표준 오류는 버리고, 표준 출력은 앞 `keep_stdout` 바이트만 남기고 나머지는 읽어 버린다.
/// 환경 변수는 `env_clear()` 뒤 `kept_env(std::env::vars_os(), drop_env_prefixes)`.
pub struct Launch<'a> {
    pub program: &'a Path,
    pub args: &'a [&'a str],
    pub cwd: &'a Path,
    pub limit: Duration,
    pub keep_stdout: usize,
    /// 이 글자로 시작하는 이름의 환경 변수는 물려주지 않는다(k6: `["K6_"]`).
    pub drop_env_prefixes: &'a [&'a str],
    /// 스스로 끝난 뒤 묶음에 산 프로세스가 남았으면 끝내기를 보내고 비었는지 확인한다(자식을 따로 띄우는 도구용 —
    /// k6는 거짓, JMeter는 참).
    pub kill_leftovers: bool,
}

/// 물려줄 환경 변수(이름이 `drop_prefixes`의 어느 것으로 시작하면 뺀다, 대소문자를 가린다).
pub fn kept_env(
    vars: impl Iterator<Item = (OsString, OsString)>,
    drop_prefixes: &[&str],
) -> Vec<(OsString, OsString)> {
    vars.filter(|(name, _)| {
        let name = name.to_string_lossy();
        !drop_prefixes.iter().any(|p| name.starts_with(p))
    })
    .collect()
}

/// 묶음의 맏이가 거둬지기 전에 future가 버려져도 묶음을 끝낸다. `Drop`은 await할 수 없어 막는 `std::process::Command`를 쓴다.
/// 맏이가 거둬진 뒤 묶음에 남은 프로세스가 없으면 그 번호가 다른 묶음에 다시 쓰일 수 있으므로,
/// 정상 종료 뒤에는 `kill_leftovers`이고 묶음이 비었다고 확인되지 않을 때만(산 것을 봤거나 알 수 없을 때) `fire`한다(`disarm`하면 `Drop`도 보내지 않는다).
struct GroupGuard {
    #[cfg(unix)]
    pgid: Option<i32>,
    #[cfg(unix)]
    killer: PathBuf,
}

impl GroupGuard {
    #[cfg(unix)]
    fn new(pid: Option<u32>, killer: &Path) -> GroupGuard {
        GroupGuard {
            pgid: pid.and_then(|p| i32::try_from(p).ok()),
            killer: killer.to_path_buf(),
        }
    }

    #[cfg(not(unix))]
    fn new(_pid: Option<u32>, _killer: &Path) -> GroupGuard {
        GroupGuard {}
    }

    /// 아직 끝내기를 보내지 않은 묶음의 번호.
    #[cfg(unix)]
    fn pgid(&self) -> Option<i32> {
        self.pgid
    }

    #[cfg(not(unix))]
    fn pgid(&self) -> Option<i32> {
        None
    }

    /// 묶음에 끝내기를 보낸다. 한 번만 보낸다. 끝내기 명령의 결과(띄우지 못함·실패한 종료 코드)는 보지 않는다.
    /// `run_bounded_with`는 부른 뒤 묶음이 비었는지 확인하지만, `Drop`으로 부를 때는 확인하지 않는다.
    #[cfg(unix)]
    fn fire(&mut self) {
        if let Some(pgid) = self.pgid.take() {
            let _ = std::process::Command::new(&self.killer)
                .args(["-KILL", "--", &format!("-{pgid}")])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
        }
    }

    #[cfg(unix)]
    fn disarm(&mut self) {
        self.pgid = None;
    }

    #[cfg(not(unix))]
    fn fire(&mut self) {}

    #[cfg(not(unix))]
    fn disarm(&mut self) {}
}

impl Drop for GroupGuard {
    fn drop(&mut self) {
        self.fire();
    }
}

async fn read_some(
    out: &mut Option<tokio::process::ChildStdout>,
    buf: &mut Vec<u8>,
    keep: usize,
) -> bool {
    let Some(reader) = out.as_mut() else {
        return false;
    };
    let mut chunk = [0u8; 8192];
    match reader.read(&mut chunk).await {
        Ok(0) | Err(_) => {
            *out = None;
            false
        }
        Ok(n) => {
            let room = keep.saturating_sub(buf.len()).min(n);
            buf.extend_from_slice(&chunk[..room]);
            true
        }
    }
}

/// `ps -A -o pgid= -o stat=`의 출력에서 묶음 번호가 `pgid`이고 상태가 `Z`로 시작하지 않는 줄이 있으면 참.
/// 두 칸이 모두 읽히지 않는 줄은 무시한다.
pub fn has_live_member(ps_stdout: &[u8], pgid: i32) -> bool {
    String::from_utf8_lossy(ps_stdout).lines().any(|line| {
        let mut cols = line.split_whitespace();
        let group = cols.next().and_then(|c| c.parse::<i32>().ok());
        let stat = cols.next();
        group == Some(pgid) && stat.is_some_and(|s| !s.starts_with('Z'))
    })
}

/// 묶음 번호가 `pgid`인 산 프로세스가 하나도 없으면 참(끝났지만 아직 거둬지지 않은 것은 산 것이 아니다).
/// `group_check`가 `Empty`일 때만 참.
#[cfg(unix)]
pub async fn group_empty(pgid: i32) -> bool {
    group_check(pgid).await == GroupCheck::Empty
}

/// `/bin/ps`로 `group_check_with`.
#[cfg(unix)]
pub async fn group_check(pgid: i32) -> GroupCheck {
    group_check_with(pgid, Path::new("/bin/ps")).await
}

/// `<ps> -A -o pgid= -o stat=`의 출력을 `has_live_member`로 본다. `ps`를 띄우지 못하거나 종료 코드가 0이 아니면 `Unknown`.
#[cfg(unix)]
pub async fn group_check_with(pgid: i32, ps: &Path) -> GroupCheck {
    let out = tokio::process::Command::new(ps)
        .args(["-A", "-o", "pgid=", "-o", "stat="])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .output()
        .await;
    let Ok(out) = out else {
        return GroupCheck::Unknown;
    };
    if !out.status.success() {
        return GroupCheck::Unknown;
    }
    if has_live_member(&out.stdout, pgid) {
        GroupCheck::Alive
    } else {
        GroupCheck::Empty
    }
}

/// 묶음이 빌 때까지 `REAP_WAIT` 안에서 100ms마다 본다. 비면 `Empty`, 아니면 마지막으로 본 결과(한 번도 다 보지 못했으면 `Unknown`).
#[cfg(unix)]
async fn wait_group_empty(pgid: Option<i32>) -> GroupCheck {
    let Some(pgid) = pgid else {
        return GroupCheck::Empty;
    };
    let mut last = GroupCheck::Unknown;
    let emptied = tokio::time::timeout(REAP_WAIT, async {
        loop {
            last = group_check(pgid).await;
            if last == GroupCheck::Empty {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .is_ok();
    if emptied { GroupCheck::Empty } else { last }
}

#[cfg(not(unix))]
async fn wait_group_empty(_pgid: Option<i32>) -> GroupCheck {
    GroupCheck::Empty
}

#[cfg(unix)]
async fn group_now(pgid: Option<i32>) -> GroupCheck {
    match pgid {
        Some(pgid) => group_check(pgid).await,
        None => GroupCheck::Empty,
    }
}

#[cfg(not(unix))]
async fn group_now(_pgid: Option<i32>) -> GroupCheck {
    GroupCheck::Empty
}

pub async fn run_bounded(l: Launch<'_>) -> Finished {
    run_bounded_with(l, Path::new(KILL_PROGRAM)).await
}

/// `run_bounded`와 같되 묶음에 끝내기를 보낼 때 `killer`를 띄운다(인자: `-KILL -- -<pgid>`).
/// 시간을 넘겼거나 `kill_leftovers`일 때는 끝낸 뒤 묶음이 비었는지 확인하고, 비지 않으면 `KillFailed`다.
/// 묶음 번호가 없으면(유닉스가 아닌 곳) 묶음을 볼 수 없어, `kill_leftovers`인 도구가 시간을 넘기면 `KillFailed`다.
pub async fn run_bounded_with(l: Launch<'_>, killer: &Path) -> Finished {
    let mut cmd = tokio::process::Command::new(l.program);
    cmd.args(l.args)
        .current_dir(l.cwd)
        .env_clear()
        .envs(kept_env(std::env::vars_os(), l.drop_env_prefixes))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    #[cfg(unix)]
    cmd.process_group(0);
    cmd.kill_on_drop(true);

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(_) => {
            return Finished {
                exit: Exit::SpawnFailed,
                stdout: Vec::new(),
                left: None,
            };
        }
    };
    // `guard`는 `child`보다 뒤에 선언해 먼저 버려진다 — `Child`의 drop이 프로세스를 거두면 묶음 번호가 다시 쓰일 수 있다.
    let mut guard = GroupGuard::new(child.id(), killer);
    let pgid = guard.pgid();
    let mut out = child.stdout.take();
    let mut buf: Vec<u8> = Vec::new();
    let keep = l.keep_stdout;

    let waited = tokio::time::timeout(l.limit, async {
        loop {
            tokio::select! {
                status = child.wait() => break status,
                _ = read_some(&mut out, &mut buf, keep), if out.is_some() => {}
            }
        }
    })
    .await;

    match waited {
        Ok(Err(_)) => {
            guard.fire();
            let _ = child.start_kill();
            Finished {
                exit: Exit::KillFailed,
                stdout: buf,
                left: Some(GroupCheck::Unknown),
            }
        }
        Ok(Ok(status)) => {
            let code = status.code().unwrap_or(-1);
            let (exit, left) = if !l.kill_leftovers || group_now(pgid).await == GroupCheck::Empty {
                guard.disarm();
                (Exit::Code(code), None)
            } else {
                guard.fire();
                match wait_group_empty(pgid).await {
                    GroupCheck::Empty => (Exit::Code(code), None),
                    check => (Exit::KillFailed, Some(check)),
                }
            };
            let _ = tokio::time::timeout(DRAIN_GRACE, async {
                while read_some(&mut out, &mut buf, keep).await {}
            })
            .await;
            Finished {
                exit,
                stdout: buf,
                left,
            }
        }
        Err(_) => {
            guard.fire();
            let _ = child.start_kill();
            let reaped = tokio::time::timeout(REAP_WAIT, child.wait()).await;
            let (exit, left) = match reaped {
                Ok(Ok(_)) => match wait_group_empty(pgid).await {
                    GroupCheck::Empty if pgid.is_none() && l.kill_leftovers => {
                        (Exit::KillFailed, Some(GroupCheck::Unknown))
                    }
                    GroupCheck::Empty => (Exit::TimedOut, None),
                    check => (Exit::KillFailed, Some(check)),
                },
                Ok(Err(_)) => (Exit::KillFailed, Some(GroupCheck::Unknown)),
                Err(_) => (Exit::KillFailed, Some(GroupCheck::Alive)),
            };
            Finished {
                exit,
                stdout: buf,
                left,
            }
        }
    }
}
