use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use handicap_verify::cases::Suite;
use handicap_verify::compare::CaseOutcome;
use handicap_verify::driver::{
    Bounds, HALTED_REASON, Target, WaitOutcome, parse_version, rest_error_text, run_suite_with,
    stop_run, wait_run,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// 어떤 요청에도 같은 JSON 본문을 답하는 작은 서버. 주소를 돌려준다.
async fn json_server(body: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                let _ = s.read(&mut buf).await;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = s.write_all(resp.as_bytes()).await;
            });
        }
    });
    format!("http://{addr}")
}

#[test]
fn parse_version_cases() {
    assert_eq!(parse_version("0.17.0"), Some((0, 17, 0)));
    assert_eq!(parse_version("0.18.0-rc1"), Some((0, 18, 0)));
    assert_eq!(parse_version("x"), None);
}

#[tokio::test]
async fn version_floor_rejects_old() {
    let base = json_server(r#"{"version":"0.16.3"}"#).await;
    let err = Target::attach(&base).await.err().expect("Err여야 함");
    assert!(err.to_string().contains("0.17.0"), "{err}");
}

#[tokio::test]
async fn attach_accepts_current_version() {
    let base = json_server(r#"{"version":"0.17.0"}"#).await;
    let t = Target::attach(&base).await.unwrap();
    assert!(t.attached);
    assert_eq!(t.version, "0.17.0");
    assert_eq!(t.base, base);
}

#[tokio::test]
async fn attach_unreachable_is_err() {
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    assert!(
        Target::attach(&format!("http://127.0.0.1:{port}"))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn poll_timeout_is_exec_failure() {
    let base = json_server(r#"{"status":"running"}"#).await;
    let out = wait_run(&base, "X", Duration::from_secs(1)).await;
    assert!(matches!(out, WaitOutcome::LimitExceeded), "{out:?}");
}

#[tokio::test]
async fn wait_run_returns_terminal_status() {
    let base = json_server(r#"{"status":"failed"}"#).await;
    let out = wait_run(&base, "X", Duration::from_secs(5)).await;
    assert!(
        matches!(&out, WaitOutcome::Terminal(s) if s == "failed"),
        "{out:?}"
    );
}

#[tokio::test]
async fn rest_error_has_no_address() {
    let e = reqwest::Client::new()
        .get("http://127.0.0.1:9/x")
        .send()
        .await
        .expect_err("닫힌 포트라 실패해야 함");
    let text = rest_error_text(e);
    assert!(!text.contains("127.0.0.1"), "{text}");
    assert!(!text.is_empty());
}

/// 요청 한 개를 머리와 본문까지 읽어 요청줄을 돌려준다.
async fn read_request(s: &mut tokio::net::TcpStream) -> Option<String> {
    let mut data = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        let n = s.read(&mut buf).await.ok()?;
        if n == 0 {
            return None;
        }
        data.extend_from_slice(&buf[..n]);
        if let Some(pos) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&data[..pos]).to_string();
            let len = head
                .lines()
                .find_map(|l| {
                    l.to_ascii_lowercase()
                        .strip_prefix("content-length:")
                        .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                })
                .unwrap_or(0);
            while data.len() < pos + 4 + len {
                let n = s.read(&mut buf).await.ok()?;
                if n == 0 {
                    break;
                }
                data.extend_from_slice(&buf[..n]);
            }
            return head.lines().next().map(str::to_string);
        }
    }
}

async fn reply(s: &mut tokio::net::TcpStream, body: &str) {
    let resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    let _ = s.write_all(resp.as_bytes()).await;
}

struct RunStub {
    base: String,
    abort_seen: Arc<AtomicBool>,
    scenario_posts: Arc<AtomicUsize>,
    run_posts: Arc<AtomicUsize>,
}

/// 상태 조회가 앞의 `fail_gets`번은 연결을 끊고, 그 뒤로는 `normal`을 답한다.
/// 중단 요청이 오면 `abort_works`일 때만 이후 `aborted`를 답한다.
async fn run_stub(fail_gets: usize, normal: &'static str, abort_works: bool) -> RunStub {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let abort_seen = Arc::new(AtomicBool::new(false));
    let gets = Arc::new(AtomicUsize::new(0));
    let scenario_posts = Arc::new(AtomicUsize::new(0));
    let run_posts = Arc::new(AtomicUsize::new(0));
    let (a, g, sp, rp) = (
        abort_seen.clone(),
        gets.clone(),
        scenario_posts.clone(),
        run_posts.clone(),
    );
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            let (a, g, sp, rp) = (a.clone(), g.clone(), sp.clone(), rp.clone());
            tokio::spawn(async move {
                let Some(line) = read_request(&mut s).await else {
                    return;
                };
                if line.starts_with("POST /api/runs/") && line.contains("/abort") {
                    a.store(true, Ordering::SeqCst);
                    reply(&mut s, "").await;
                } else if line.starts_with("POST /api/scenarios") {
                    sp.fetch_add(1, Ordering::SeqCst);
                    reply(&mut s, r#"{"id":"S"}"#).await;
                } else if line.starts_with("POST /api/runs") {
                    rp.fetch_add(1, Ordering::SeqCst);
                    reply(&mut s, r#"{"id":"R"}"#).await;
                } else if line.starts_with("GET /api/version") {
                    reply(&mut s, r#"{"version":"0.17.0"}"#).await;
                } else if line.starts_with("GET /api/runs/") {
                    if g.fetch_add(1, Ordering::SeqCst) < fail_gets {
                        return;
                    }
                    let status = if abort_works && a.load(Ordering::SeqCst) {
                        "aborted"
                    } else {
                        normal
                    };
                    reply(&mut s, &format!(r#"{{"status":"{status}"}}"#)).await;
                }
            });
        }
    });
    RunStub {
        base: format!("http://{addr}"),
        abort_seen,
        scenario_posts,
        run_posts,
    }
}

#[tokio::test]
async fn poll_retries_transient_error() {
    let stub = run_stub(2, "completed", true).await;
    let out = wait_run(&stub.base, "R", Duration::from_secs(10)).await;
    assert!(
        matches!(&out, WaitOutcome::Terminal(s) if s == "completed"),
        "{out:?}"
    );
}

#[tokio::test]
async fn poll_gives_up_after_three_failures() {
    let stub = run_stub(usize::MAX, "running", true).await;
    let out = wait_run(&stub.base, "R", Duration::from_secs(10)).await;
    assert!(matches!(out, WaitOutcome::RestError(_)), "{out:?}");
}

#[tokio::test]
async fn abort_is_called_after_limit() {
    let stub = run_stub(0, "running", true).await;
    let out = wait_run(&stub.base, "R", Duration::from_secs(1)).await;
    assert!(matches!(out, WaitOutcome::LimitExceeded), "{out:?}");
    let stopped = stop_run(&stub.base, "R", Duration::from_secs(5)).await;
    assert!(stopped);
    assert!(stub.abort_seen.load(Ordering::SeqCst));
}

#[tokio::test]
async fn unstoppable_run_is_reported() {
    let stub = run_stub(0, "running", false).await;
    let stopped = stop_run(&stub.base, "R", Duration::from_secs(1)).await;
    assert!(!stopped);
    assert!(stub.abort_seen.load(Ordering::SeqCst));
}

#[tokio::test(flavor = "multi_thread")]
async fn unconfirmed_stop_skips_remaining_cases() {
    let stub = run_stub(0, "running", false).await;
    let target = Target::attach(&stub.base).await.unwrap();
    let bounds = Bounds {
        run_limit: Some(Duration::from_secs(1)),
        stop: Duration::from_secs(1),
    };
    let r = run_suite_with(&target, Suite::Short, false, &bounds)
        .await
        .unwrap();
    let ids: Vec<&str> = r.cases.iter().map(|c| c.id).collect();
    assert_eq!(ids, ["fixed", "errors", "timeout"]);
    assert_eq!(r.suite, Suite::Short);
    assert!(
        matches!(&r.cases[0].outcome, CaseOutcome::ExecFailed(m) if m == "run이 끝나지 않음"),
        "첫 시험 결과가 다름"
    );
    for c in &r.cases[1..] {
        assert!(
            matches!(&c.outcome, CaseOutcome::ExecFailed(m) if m == HALTED_REASON),
            "{}: 돌리지 않음 사유가 아님",
            c.id
        );
    }
    assert_eq!(stub.scenario_posts.load(Ordering::SeqCst), 1);
    assert_eq!(stub.run_posts.load(Ordering::SeqCst), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn confirmed_stop_continues_with_next_case() {
    let stub = run_stub(0, "running", true).await;
    let target = Target::attach(&stub.base).await.unwrap();
    let bounds = Bounds {
        run_limit: Some(Duration::from_secs(1)),
        stop: Duration::from_secs(5),
    };
    let r = run_suite_with(&target, Suite::Short, false, &bounds)
        .await
        .unwrap();
    for c in &r.cases {
        assert!(
            matches!(&c.outcome, CaseOutcome::ExecFailed(m) if m != HALTED_REASON),
            "{}: 돌리지 않음 사유가 됨",
            c.id
        );
    }
    assert!(
        matches!(&r.cases[0].outcome, CaseOutcome::ExecFailed(m) if m == "run이 끝나지 않음"),
        "첫 시험 결과가 다름"
    );
    assert_eq!(stub.run_posts.load(Ordering::SeqCst), 3);
}
