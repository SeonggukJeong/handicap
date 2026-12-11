//! 실제 바이너리의 종료 코드.

use std::process::{Command, Output};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_handicap-verify"))
}

fn out_dir(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("handicap-verify-cli-{name}-{}", std::process::id()))
}

async fn run(mut cmd: Command) -> Output {
    tokio::task::spawn_blocking(move || cmd.output().expect("바이너리 실행"))
        .await
        .unwrap()
}

#[tokio::test]
async fn help_exits_0() {
    let mut cmd = bin();
    cmd.arg("--help");
    let out = run(cmd).await;
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("--allow-remote-controller"), "{text}");
    assert!(text.contains("--allow-pool"), "{text}");
    assert!(text.contains("--dump-exports"), "{text}");
}

#[tokio::test]
async fn hidden_flags_are_not_in_help() {
    let mut cmd = bin();
    cmd.arg("--help");
    let out = run(cmd).await;
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(!text.contains("edge-margin-ms"), "{text}");
    assert!(!text.contains("--only"), "{text}");
}

#[tokio::test]
async fn edge_margin_flag_range() {
    for value in ["0", "251", "abc"] {
        let dir = out_dir("margin");
        let mut cmd = bin();
        cmd.args([
            "--controller",
            "http://127.0.0.1:9",
            "--edge-margin-ms",
            value,
            "--out",
        ])
        .arg(&dir);
        let out = run(cmd).await;
        assert_eq!(out.status.code(), Some(2), "{value}: {out:?}");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(!err.contains("대상에 붙지 못함"), "{value}: {err}");
        assert!(!err.contains("unexpected argument"), "{value}: {err}");
        assert!(err.contains("edge-margin-ms"), "{value}: {err}");
        assert!(!dir.exists());
    }
}

#[tokio::test]
async fn only_flag_unknown_id() {
    let closed = {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        l.local_addr().unwrap()
    };
    let mut cmd = bin();
    cmd.args([
        "--controller",
        &format!("http://{closed}"),
        "--only",
        "nope",
    ]);
    let out = run(cmd).await;
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("nope"), "{err}");
    assert!(!err.contains("대상에 붙지 못함"), "{err}");
}

#[tokio::test]
async fn attach_unreachable_exits_2() {
    let dir = out_dir("unreachable");
    let mut cmd = bin();
    cmd.args(["--controller", "http://127.0.0.1:9", "--out"])
        .arg(&dir);
    let out = run(cmd).await;
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    assert!(!dir.exists());
}

#[tokio::test]
async fn non_loopback_controller_exits_2() {
    let dir = out_dir("remote");
    let started = Instant::now();
    let mut cmd = bin();
    cmd.args(["--controller", "http://192.0.2.1:1", "--out"])
        .arg(&dir);
    let out = run(cmd).await;
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("--allow-remote-controller"), "{err}");
    assert!(!dir.exists());
}

#[tokio::test]
async fn userinfo_controller_exits_2_without_echo() {
    let mut cmd = bin();
    cmd.args(["--controller", "http://user:secret-pw@127.0.0.1:9"]);
    let out = run(cmd).await;
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    let all = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!all.contains("secret"), "{all}");
}

#[tokio::test(flavor = "multi_thread")]
async fn version_floor_exits_2() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let posts = Arc::new(AtomicUsize::new(0));
    let p = posts.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            let p = p.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                let n = s.read(&mut buf).await.unwrap_or(0);
                if buf[..n].starts_with(b"POST") {
                    p.fetch_add(1, Ordering::SeqCst);
                }
                let body = r#"{"version":"0.18.0","pool_mode":false}"#;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = s.write_all(resp.as_bytes()).await;
            });
        }
    });
    let dir = out_dir("floor");
    let mut cmd = bin();
    cmd.args(["--controller", &format!("http://{addr}"), "--out"])
        .arg(&dir);
    let out = run(cmd).await;
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("0.19.0"), "{err}");
    assert_eq!(posts.load(Ordering::SeqCst), 0);
    assert!(!dir.exists());
}

#[tokio::test]
async fn tools_suite_refuses_remote_and_pool_flags() {
    for flag in ["--allow-remote-controller", "--allow-pool"] {
        let mut cmd = bin();
        cmd.args([
            "--controller",
            "http://127.0.0.1:9",
            "--suite",
            "tools",
            flag,
        ]);
        let out = run(cmd).await;
        assert_eq!(out.status.code(), Some(2), "{flag}");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains("도구 견주기 판"), "{err}");
        assert!(
            err.contains("--allow-remote-controller·--allow-pool"),
            "{err}"
        );
    }
}

#[tokio::test]
async fn k6_bin_flag_needs_tools_suite() {
    let mut cmd = bin();
    cmd.args([
        "--controller",
        "http://127.0.0.1:9",
        "--k6-bin",
        "/nonexistent/k6",
    ]);
    let out = run(cmd).await;
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("--suite tools"));
}
#[tokio::test]
async fn bad_k6_bin_is_usage_error_before_any_run() {
    let dir = out_dir("bad-k6");
    let mut cmd = bin();
    cmd.args([
        "--controller",
        "http://127.0.0.1:9",
        "--suite",
        "tools",
        "--k6-bin",
        "/nonexistent/k6",
        "--out",
    ])
    .arg(&dir);
    let out = run(cmd).await;
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{err}");
    assert!(err.contains("--k6-bin으로 준 k6를 쓸 수 없음"), "{err}");
    assert!(!err.contains("/nonexistent"), "{err}");
}

/// 판 번호를 묻는 동안 끊어도 「중단됨」·종료 코드 130으로 끝나고, 임시 폴더와 k6 프로세스를 남기지 않는다.
#[cfg(unix)]
#[test]
fn interrupt_during_the_version_probe_cleans_up() {
    use std::os::unix::fs::PermissionsExt;
    let dir = out_dir("probe-int");
    let _ = std::fs::remove_dir_all(&dir);
    let tmp = dir.join("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let pid_file = dir.join("k6.pid");
    let fake = dir.join("k6");
    std::fs::write(
        &fake,
        format!(
            "#!/bin/sh\necho $$ > '{}'\nexec sleep 300\n",
            pid_file.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o700)).unwrap();

    let mut cmd = bin();
    cmd.env("TMPDIR", &tmp)
        .args(["--suite", "tools", "--k6-bin"])
        .arg(&fake)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let child = cmd.spawn().unwrap();

    let deadline = Instant::now() + Duration::from_secs(10);
    let k6_pid = loop {
        if let Ok(text) = std::fs::read_to_string(&pid_file)
            && let Ok(pid) = text.trim().parse::<i32>()
        {
            break pid;
        }
        assert!(Instant::now() < deadline, "가짜 k6가 뜨지 않음");
        std::thread::sleep(Duration::from_millis(20));
    };
    let sent = Command::new("kill")
        .args(["-INT", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(sent.success());
    let out = child.wait_with_output().unwrap();
    let k6_stat_now = || {
        let ps = Command::new("ps")
            .args(["-o", "stat=", "-p", &k6_pid.to_string()])
            .output()
            .unwrap();
        String::from_utf8_lossy(&ps.stdout).trim().to_string()
    };
    let gone_by = Instant::now() + Duration::from_secs(2);
    let mut k6_stat = k6_stat_now();
    while !(k6_stat.is_empty() || k6_stat.starts_with('Z')) && Instant::now() < gone_by {
        std::thread::sleep(Duration::from_millis(50));
        k6_stat = k6_stat_now();
    }
    if !(k6_stat.is_empty() || k6_stat.starts_with('Z')) {
        let _ = Command::new("kill")
            .args(["-KILL", &k6_pid.to_string()])
            .status();
    }

    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(130), "{err}");
    assert!(err.contains("중단됨"), "{err}");
    let left: Vec<String> = std::fs::read_dir(&tmp)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("handicap-verify-tools-"))
        .collect();
    assert!(left.is_empty(), "임시 폴더가 남음: {left:?}");
    assert!(
        k6_stat.is_empty() || k6_stat.starts_with('Z'),
        "k6가 남음: {k6_stat}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// 판 번호를 물은 뒤 대상을 띄우는 동안 들어온 끊기 신호도 「중단됨」·130으로 끝나고 컨트롤러를 남기지 않는다.
#[cfg(unix)]
#[test]
fn interrupt_between_probe_and_suite_is_not_swallowed() {
    use std::os::unix::fs::PermissionsExt;
    let dir = out_dir("between-int");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let write_script = |name: &str, body: String| {
        let p = dir.join(name);
        std::fs::write(&p, body).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o700)).unwrap();
        p
    };
    let k6 = write_script("k6", "#!/bin/sh\necho \"k6 v9.9.9\"\n".to_string());
    let pid_file = dir.join("controller.pid");
    let controller = write_script(
        "controller",
        format!(
            "#!/bin/sh\necho $$ > '{}'\nexec sleep 60\n",
            pid_file.display()
        ),
    );

    let tmp = dir.join("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let mut child = bin()
        .env("TMPDIR", &tmp)
        .arg("--spawn")
        .arg(&controller)
        .arg("--worker-bin")
        .arg(&controller)
        .args(["--suite", "tools", "--only", "fixed", "--k6-bin"])
        .arg(&k6)
        .arg("--out")
        .arg(dir.join("out"))
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();

    let controller_pid = |file: &std::path::Path| -> Option<i32> {
        std::fs::read_to_string(file).ok()?.trim().parse().ok()
    };
    let alive = |pid: i32| {
        let ps = Command::new("ps")
            .args(["-o", "stat=", "-p", &pid.to_string()])
            .output()
            .unwrap();
        let stat = String::from_utf8_lossy(&ps.stdout).trim().to_string();
        !(stat.is_empty() || stat.starts_with('Z'))
    };

    let up_by = Instant::now() + Duration::from_secs(10);
    while controller_pid(&pid_file).is_none() && Instant::now() < up_by {
        std::thread::sleep(Duration::from_millis(20));
    }
    let sent = Command::new("/bin/kill")
        .args(["-TERM", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(sent.success());

    let deadline = Instant::now() + Duration::from_secs(10);
    let status = loop {
        if let Some(s) = child.try_wait().unwrap() {
            break Some(s);
        }
        if Instant::now() >= deadline {
            break None;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let spawned = controller_pid(&pid_file);
    let leaked_until = Instant::now() + Duration::from_secs(2);
    let mut leaked = spawned.is_some_and(alive);
    while leaked && Instant::now() < leaked_until {
        std::thread::sleep(Duration::from_millis(50));
        leaked = spawned.is_some_and(alive);
    }
    if status.is_none() {
        let _ = child.kill();
        let _ = child.wait();
    }
    if let Some(pid) = spawned.filter(|_| leaked) {
        let _ = Command::new("/bin/kill")
            .args(["-KILL", &pid.to_string()])
            .status();
    }
    let left: Vec<String> = std::fs::read_dir(&tmp)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("handicap-verify-"))
        .collect();
    let _ = std::fs::remove_dir_all(&dir);

    let status = status.expect("끊기 신호 뒤 10초 안에 끝나지 않음");
    assert_eq!(status.code(), Some(130));
    assert!(spawned.is_some(), "가짜 컨트롤러가 뜨지 않음");
    assert!(!leaked, "띄운 컨트롤러가 남음");
    assert!(left.is_empty(), "임시 폴더가 남음: {left:?}");
}

#[cfg(unix)]
#[tokio::test]
async fn relative_k6_bin_is_resolved_before_the_probe() {
    use std::os::unix::fs::PermissionsExt;
    let dir = out_dir("rel-k6");
    std::fs::create_dir_all(&dir).unwrap();
    let fake = dir.join("k6");
    std::fs::write(&fake, "#!/bin/sh\necho \"k6 v9.9.9\"\n").unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o700)).unwrap();
    let mut cmd = bin();
    cmd.current_dir(&dir).args([
        "--k6-bin",
        "./k6",
        "--suite",
        "tools",
        "--controller",
        "http://127.0.0.1:9",
    ]);
    let out = run(cmd).await;
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!err.contains("--k6-bin으로 준 k6를 쓸 수 없음"), "{err}");
    assert_eq!(out.status.code(), Some(2), "{err}");
    assert!(err.contains("대상에 붙지 못함"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn jmeter_bin_flag_needs_tools_suite() {
    let mut cmd = bin();
    cmd.args([
        "--controller",
        "http://127.0.0.1:9",
        "--jmeter-bin",
        "/nonexistent/jmeter",
    ]);
    let out = run(cmd).await;
    assert_eq!(out.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("--jmeter-bin은 --suite tools와만 쓴다.")
    );
}

#[tokio::test]
async fn bad_jmeter_bin_is_usage_error_before_any_run() {
    let dir = out_dir("bad-jmeter");
    let mut cmd = bin();
    cmd.args([
        "--controller",
        "http://127.0.0.1:9",
        "--suite",
        "tools",
        "--jmeter-bin",
        "/nonexistent/jmeter",
        "--out",
    ])
    .arg(&dir);
    let out = run(cmd).await;
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{err}");
    assert!(
        err.contains("--jmeter-bin으로 준 JMeter를 쓸 수 없음"),
        "{err}"
    );
    assert!(!err.contains("/nonexistent"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[tokio::test]
async fn relative_jmeter_bin_is_resolved_and_asked_with_its_own_arguments() {
    use std::os::unix::fs::PermissionsExt;
    let dir = out_dir("rel-jmeter");
    std::fs::create_dir_all(&dir).unwrap();
    let fake = dir.join("jmeter");
    std::fs::write(
        &fake,
        "#!/bin/sh\n[ \"$1\" = \"--version\" ] || exit 9\n: > jmeter.log\necho 5.6.3\n",
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o700)).unwrap();
    let mut cmd = bin();
    cmd.current_dir(&dir).args([
        "--jmeter-bin",
        "./jmeter",
        "--suite",
        "tools",
        "--controller",
        "http://127.0.0.1:9",
    ]);
    let out = run(cmd).await;
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        !err.contains("--jmeter-bin으로 준 JMeter를 쓸 수 없음"),
        "{err}"
    );
    assert_eq!(out.status.code(), Some(2), "{err}");
    assert!(err.contains("대상에 붙지 못함"), "{err}");
    assert!(
        !dir.join("jmeter.log").exists(),
        "가짜 JMeter가 부른 쪽 작업 폴더에서 돌았음"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[tokio::test]
async fn bad_jmeter_bin_does_not_hide_behind_a_good_k6() {
    use std::os::unix::fs::PermissionsExt;
    let dir = out_dir("jmeter-after-k6");
    std::fs::create_dir_all(&dir).unwrap();
    let k6 = dir.join("k6");
    std::fs::write(&k6, "#!/bin/sh\necho \"k6 v9.9.9\"\n").unwrap();
    std::fs::set_permissions(&k6, std::fs::Permissions::from_mode(0o700)).unwrap();
    let mut cmd = bin();
    cmd.args([
        "--controller",
        "http://127.0.0.1:9",
        "--suite",
        "tools",
        "--k6-bin",
    ])
    .arg(&k6)
    .args(["--jmeter-bin", "/nonexistent/jmeter", "--out"])
    .arg(dir.join("out"));
    let out = run(cmd).await;
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{err}");
    assert!(
        err.contains("--jmeter-bin으로 준 JMeter를 쓸 수 없음"),
        "{err}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
