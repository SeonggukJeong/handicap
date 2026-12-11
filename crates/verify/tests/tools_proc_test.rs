#![cfg(unix)]

use std::ffi::OsString;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;
use std::time::{Duration, Instant};

use handicap_verify::tools_proc::{
    Exit, GroupCheck, Launch, ScratchDir, group_check_with, group_empty, has_live_member, kept_env,
    run_bounded, run_bounded_with,
};

const SLEEP_SCRIPT: &str = "sleep 300 & echo $! > child.pid\necho $$ > pid\nwait\n";

fn write_tool(dir: &ScratchDir, body: &str) -> std::path::PathBuf {
    let path = dir.path().join("tool.sh");
    std::fs::write(&path, format!("#!/bin/sh\n{body}")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
    path
}

fn launch<'a>(program: &'a Path, cwd: &'a Path, limit: Duration, keep: usize) -> Launch<'a> {
    Launch {
        program,
        args: &[],
        cwd,
        limit,
        keep_stdout: keep,
        drop_env_prefixes: &[],
        kill_leftovers: false,
    }
}

async fn read_pid(path: &Path) -> i32 {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Ok(text) = std::fs::read_to_string(path)
            && let Ok(pid) = text.trim().parse::<i32>()
        {
            return pid;
        }
        assert!(Instant::now() < deadline, "pid 파일이 나타나지 않음");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn is_gone(pid: i32) -> bool {
    let out = std::process::Command::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()
        .unwrap();
    let stat = String::from_utf8_lossy(&out.stdout);
    let stat = stat.trim();
    stat.is_empty() || stat.starts_with('Z')
}

async fn gone_within(pid: i32, limit: Duration) -> bool {
    let deadline = Instant::now() + limit;
    loop {
        if is_gone(pid) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn kill_now(pid: i32) {
    let _ = std::process::Command::new("kill")
        .args(["-KILL", &pid.to_string()])
        .status();
}

/// 시험이 단언에서 멈춰도 기록해 둔 프로세스를 남기지 않는다. 이미 끝난 번호는 다른 프로세스가 받았을 수 있어 보내지 않는다.
struct KillOnDrop(Vec<i32>);

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        for pid in &self.0 {
            if !is_gone(*pid) {
                kill_now(*pid);
            }
        }
    }
}

#[tokio::test]
async fn exit_code_and_stdout_head() {
    let dir = ScratchDir::create().unwrap();
    let tool = write_tool(&dir, "echo hello; exit 3\n");
    let done = run_bounded(launch(&tool, dir.path(), Duration::from_secs(10), 1024)).await;
    assert_eq!(done.exit, Exit::Code(3));
    assert_eq!(done.stdout, b"hello\n");
}

#[tokio::test]
async fn stdout_is_capped_but_drained() {
    let dir = ScratchDir::create().unwrap();
    let tool = write_tool(&dir, "yes | head -c 3000000\n");
    let done = run_bounded(launch(&tool, dir.path(), Duration::from_secs(20), 16)).await;
    assert_eq!(done.exit, Exit::Code(0));
    assert_eq!(done.stdout.len(), 16);
}

#[tokio::test]
async fn stderr_is_discarded_without_blocking() {
    let dir = ScratchDir::create().unwrap();
    let tool = write_tool(&dir, "yes | head -c 3000000 >&2\n");
    let done = run_bounded(launch(&tool, dir.path(), Duration::from_secs(20), 16)).await;
    assert_eq!(done.exit, Exit::Code(0));
}

#[tokio::test]
async fn timeout_kills_the_whole_group() {
    let dir = ScratchDir::create().unwrap();
    let tool = write_tool(&dir, SLEEP_SCRIPT);
    let done = run_bounded(launch(&tool, dir.path(), Duration::from_secs(1), 16)).await;
    let pid = read_pid(&dir.path().join("pid")).await;
    let child = read_pid(&dir.path().join("child.pid")).await;
    let _cleanup = KillOnDrop(vec![pid, child]);
    assert_eq!(done.exit, Exit::TimedOut);
    let tool_gone = gone_within(pid, Duration::from_secs(2)).await;
    let child_gone = gone_within(child, Duration::from_secs(2)).await;
    assert!(tool_gone, "도구가 남음");
    assert!(child_gone, "도구의 자식이 남음");
}

#[tokio::test]
async fn drop_kills_group() {
    let dir = ScratchDir::create().unwrap();
    let tool = write_tool(&dir, SLEEP_SCRIPT);
    let waited = tokio::time::timeout(
        Duration::from_secs(1),
        run_bounded(launch(&tool, dir.path(), Duration::from_secs(300), 16)),
    )
    .await;
    let pid = read_pid(&dir.path().join("pid")).await;
    let child = read_pid(&dir.path().join("child.pid")).await;
    let _cleanup = KillOnDrop(vec![pid, child]);
    assert!(waited.is_err(), "future가 시간 안에 끝나면 안 됨");
    let tool_gone = gone_within(pid, Duration::from_secs(2)).await;
    let child_gone = gone_within(child, Duration::from_secs(2)).await;
    assert!(tool_gone, "도구가 남음");
    assert!(child_gone, "도구의 자식이 남음");
}

#[tokio::test]
async fn leftover_child_is_killed_after_normal_exit() {
    let dir = ScratchDir::create().unwrap();
    let tool = write_tool(&dir, "sleep 300 & echo $! > child.pid\nexit 0\n");
    let mut l = launch(&tool, dir.path(), Duration::from_secs(10), 16);
    l.kill_leftovers = true;
    let done = run_bounded(l).await;
    let child = read_pid(&dir.path().join("child.pid")).await;
    let _cleanup = KillOnDrop(vec![child]);
    assert_eq!(done.exit, Exit::Code(0));
    let gone = gone_within(child, Duration::from_secs(2)).await;
    assert!(gone, "남은 자식이 안 끝남");
}

#[tokio::test]
async fn leftover_child_lives_without_kill_leftovers() {
    let dir = ScratchDir::create().unwrap();
    let tool = write_tool(&dir, "sleep 300 & echo $! > child.pid\nexit 0\n");
    let done = run_bounded(launch(&tool, dir.path(), Duration::from_secs(10), 16)).await;
    let child = read_pid(&dir.path().join("child.pid")).await;
    let _cleanup = KillOnDrop(vec![child]);
    assert_eq!(done.exit, Exit::Code(0));
    let alive = !is_gone(child);
    assert!(alive, "kill_leftovers 거짓인데 자식이 끝남");
}

#[test]
fn has_live_member_reads_ps_lines() {
    let only_zombie = b"  100 Z\n  200 S\n";
    assert!(!has_live_member(only_zombie, 100), "좀비만 있는 묶음");
    assert!(has_live_member(b"  100 Z\n  100 S+\n", 100));
    assert!(has_live_member(b"  100 Ss\n", 100));
    assert!(has_live_member(b"100 Z+\n100 R\n", 100));
    assert!(!has_live_member(b"  100 S\n", 101), "다른 묶음");
    assert!(!has_live_member(b"", 100));
    assert!(!has_live_member(b"garbage\n\n  x S\n  100\n", 100));
    assert!(has_live_member(b"garbage\n  100 S\n", 100));
}

#[tokio::test]
async fn group_empty_sees_live_members_only() {
    let dir = ScratchDir::create().unwrap();
    let tool = write_tool(&dir, SLEEP_SCRIPT);
    let program = tool.clone();
    let cwd = dir.path().to_path_buf();
    let task = tokio::spawn(async move {
        run_bounded(launch(&program, &cwd, Duration::from_secs(300), 16)).await
    });
    let pid = read_pid(&dir.path().join("pid")).await;
    let child = read_pid(&dir.path().join("child.pid")).await;
    let _cleanup = KillOnDrop(vec![pid, child]);
    assert!(!group_empty(pid).await, "산 묶음을 빈 것으로 봄");
    task.abort();
    let _ = task.await;
    assert!(
        gone_within(pid, Duration::from_secs(2)).await,
        "도구가 남음"
    );
    assert!(
        gone_within(child, Duration::from_secs(2)).await,
        "도구의 자식이 남음"
    );
    assert!(group_empty(pid).await, "끝난 묶음을 산 것으로 봄");
    assert!(group_empty(i32::MAX).await, "없는 묶음을 산 것으로 봄");
}

#[tokio::test]
async fn kill_that_does_nothing_is_kill_failed_on_timeout() {
    let dir = ScratchDir::create().unwrap();
    let tool = write_tool(&dir, SLEEP_SCRIPT);
    let done = run_bounded_with(
        launch(&tool, dir.path(), Duration::from_secs(1), 16),
        Path::new("/usr/bin/true"),
    )
    .await;
    let pid = read_pid(&dir.path().join("pid")).await;
    let child = read_pid(&dir.path().join("child.pid")).await;
    let _cleanup = KillOnDrop(vec![pid, child]);
    assert_eq!(done.exit, Exit::KillFailed);
    assert!(!is_gone(child), "끝내기가 아무것도 안 했는데 자식이 끝남");
}

#[tokio::test]
async fn leftover_that_survives_the_kill_is_kill_failed() {
    let dir = ScratchDir::create().unwrap();
    let tool = write_tool(&dir, "sleep 300 & echo $! > child.pid\nexit 0\n");
    let mut l = launch(&tool, dir.path(), Duration::from_secs(10), 16);
    l.kill_leftovers = true;
    let done = run_bounded_with(l, Path::new("/usr/bin/true")).await;
    let child = read_pid(&dir.path().join("child.pid")).await;
    let _cleanup = KillOnDrop(vec![child]);
    assert_eq!(done.exit, Exit::KillFailed);
}

#[tokio::test]
async fn kill_failed_on_timeout_says_something_is_alive() {
    let dir = ScratchDir::create().unwrap();
    let tool = write_tool(&dir, SLEEP_SCRIPT);
    let done = run_bounded_with(
        launch(&tool, dir.path(), Duration::from_secs(1), 16),
        Path::new("/usr/bin/true"),
    )
    .await;
    let pid = read_pid(&dir.path().join("pid")).await;
    let child = read_pid(&dir.path().join("child.pid")).await;
    let _cleanup = KillOnDrop(vec![pid, child]);
    assert_eq!(done.exit, Exit::KillFailed);
    assert_eq!(done.left, Some(GroupCheck::Alive));
}

#[tokio::test]
async fn kill_failed_after_normal_exit_says_something_is_alive() {
    let dir = ScratchDir::create().unwrap();
    let tool = write_tool(&dir, "sleep 300 & echo $! > child.pid\nexit 0\n");
    let mut l = launch(&tool, dir.path(), Duration::from_secs(10), 16);
    l.kill_leftovers = true;
    let done = run_bounded_with(l, Path::new("/usr/bin/true")).await;
    let child = read_pid(&dir.path().join("child.pid")).await;
    let _cleanup = KillOnDrop(vec![child]);
    assert_eq!(done.exit, Exit::KillFailed);
    assert_eq!(done.left, Some(GroupCheck::Alive));
}

#[tokio::test]
async fn finished_runs_leave_nothing() {
    let dir = ScratchDir::create().unwrap();
    let tool = write_tool(&dir, "sleep 300 & echo $! > child.pid\nexit 0\n");
    let mut l = launch(&tool, dir.path(), Duration::from_secs(10), 16);
    l.kill_leftovers = true;
    let done = run_bounded(l).await;
    let child = read_pid(&dir.path().join("child.pid")).await;
    let _cleanup = KillOnDrop(vec![child]);
    assert_eq!(done.exit, Exit::Code(0));
    assert_eq!(done.left, None);

    let tool = write_tool(&dir, SLEEP_SCRIPT);
    let done = run_bounded(launch(&tool, dir.path(), Duration::from_secs(1), 16)).await;
    let pid = read_pid(&dir.path().join("pid")).await;
    let child = read_pid(&dir.path().join("child.pid")).await;
    let _cleanup = KillOnDrop(vec![pid, child]);
    assert_eq!(done.exit, Exit::TimedOut);
    assert_eq!(done.left, None);
}

#[tokio::test]
async fn group_check_tells_alive_from_unknown() {
    let dir = ScratchDir::create().unwrap();
    let tool = write_tool(&dir, SLEEP_SCRIPT);
    let program = tool.clone();
    let cwd = dir.path().to_path_buf();
    let task = tokio::spawn(async move {
        run_bounded(launch(&program, &cwd, Duration::from_secs(300), 16)).await
    });
    let pid = read_pid(&dir.path().join("pid")).await;
    let child = read_pid(&dir.path().join("child.pid")).await;
    let _cleanup = KillOnDrop(vec![pid, child]);
    let ps = Path::new("/bin/ps");
    assert_eq!(group_check_with(pid, ps).await, GroupCheck::Alive);
    assert_eq!(group_check_with(i32::MAX, ps).await, GroupCheck::Empty);
    let missing = dir.path().join("no-such-ps");
    assert_eq!(
        group_check_with(pid, &missing).await,
        GroupCheck::Unknown,
        "ps를 띄우지 못함"
    );
    assert_eq!(
        group_check_with(pid, Path::new("/usr/bin/false")).await,
        GroupCheck::Unknown,
        "ps의 종료 코드가 0이 아님"
    );
    task.abort();
    let _ = task.await;
    assert!(
        gone_within(pid, Duration::from_secs(2)).await,
        "도구가 남음"
    );
    assert!(
        gone_within(child, Duration::from_secs(2)).await,
        "도구의 자식이 남음"
    );
}

#[tokio::test]
async fn no_leftover_means_no_kill_is_sent() {
    let dir = ScratchDir::create().unwrap();
    let tool = write_tool(&dir, "exit 0\n");
    let killer = dir.path().join("killer.sh");
    std::fs::write(&killer, "#!/bin/sh\ntouch \"${0%/*}/fired\"\n").unwrap();
    std::fs::set_permissions(&killer, std::fs::Permissions::from_mode(0o700)).unwrap();
    let mut l = launch(&tool, dir.path(), Duration::from_secs(10), 16);
    l.kill_leftovers = true;
    let done = run_bounded_with(l, &killer).await;
    assert_eq!(done.exit, Exit::Code(0));
    assert!(!dir.path().join("fired").exists(), "끝내기를 보냄");
}

fn os(s: &str) -> OsString {
    OsString::from(s)
}

#[test]
fn kept_env_drops_by_prefix() {
    let vars = vec![
        (os("K6_VUS"), os("9")),
        (os("K6_OUT"), os("x")),
        (os("PLAIN_X"), os("1")),
        (os("k6_lower"), os("2")),
    ];
    let kept = kept_env(vars.into_iter(), &["K6_"]);
    assert_eq!(
        kept,
        vec![(os("PLAIN_X"), os("1")), (os("k6_lower"), os("2"))]
    );
}

#[tokio::test]
async fn dropped_env_does_not_reach_the_tool() {
    let dir = ScratchDir::create().unwrap();
    let tool = write_tool(&dir, "/usr/bin/env > env.txt\n");
    let mut l = launch(&tool, dir.path(), Duration::from_secs(10), 16);
    l.drop_env_prefixes = &["PATH"];
    let done = run_bounded(l).await;
    assert_eq!(done.exit, Exit::Code(0));
    let text = std::fs::read_to_string(dir.path().join("env.txt")).unwrap();
    assert!(!text.lines().any(|l| l.starts_with("PATH=")), "{text}");
}

#[tokio::test]
async fn missing_program_is_spawn_failed() {
    let dir = ScratchDir::create().unwrap();
    let missing = dir.path().join("no-such-tool");
    let done = run_bounded(launch(&missing, dir.path(), Duration::from_secs(5), 16)).await;
    assert_eq!(done.exit, Exit::SpawnFailed);
    assert!(done.stdout.is_empty());
}

#[test]
fn scratch_dir_is_removed_on_drop() {
    let dir = ScratchDir::create().unwrap();
    let path = dir.path().to_path_buf();
    std::fs::write(path.join("a.txt"), b"x").unwrap();
    assert_eq!(std::fs::metadata(&path).unwrap().mode() & 0o777, 0o700);
    drop(dir);
    assert!(!path.exists());
}
