use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use handicap_verify::cases::Suite;
use handicap_verify::compare::CaseOutcome;
use handicap_verify::driver::{
    AttachOptions, Bounds, HALTED_REASON, MAX_BODY, NOT_REACHED_REASON, SlotState, Target,
    WaitOutcome, check_controller_url, controller_rust_log, create_private_dir, echo_text,
    log_has_rest_listening, parse_version, rest_error_text, run_end_line, run_suite_with, stop_run,
    wait_run,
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
    assert_eq!(parse_version("0.19.0"), Some((0, 19, 0)));
    assert_eq!(parse_version("0.18.0-rc1"), Some((0, 18, 0)));
    assert_eq!(parse_version("x"), None);
}

#[tokio::test]
async fn version_floor_rejects_old() {
    let base = json_server(r#"{"version":"0.18.0"}"#).await;
    let err = Target::attach(&base).await.err().expect("Err여야 함");
    assert!(err.to_string().contains("0.19.0"), "{err}");
}

#[tokio::test]
async fn attach_accepts_current_version() {
    let base = json_server(r#"{"version":"0.19.0","pool_mode":false}"#).await;
    let t = Target::attach(&base).await.unwrap();
    assert!(t.attached);
    assert_eq!(t.version, "0.19.0");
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
    gets: Arc<AtomicUsize>,
}

const SCENARIO_ID: &str = "01HX0000000000000000000002";
const RUN_ID: &str = "01HX0000000000000000000003";

#[derive(Clone, Copy)]
enum PoolReply {
    Mode(bool),
    NotFound,
}

#[derive(Clone, Copy)]
struct StubCfg {
    fail_gets: usize,
    normal: &'static str,
    abort_works: bool,
    scenario_id: &'static str,
    run_id: &'static str,
    pool: PoolReply,
    run_post_delay_ms: u64,
}

fn cfg(fail_gets: usize, normal: &'static str, abort_works: bool) -> StubCfg {
    StubCfg {
        fail_gets,
        normal,
        abort_works,
        scenario_id: SCENARIO_ID,
        run_id: RUN_ID,
        pool: PoolReply::Mode(false),
        run_post_delay_ms: 0,
    }
}

async fn reply_status(s: &mut tokio::net::TcpStream, code: u16) {
    let resp = format!("HTTP/1.1 {code} X\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    let _ = s.write_all(resp.as_bytes()).await;
}

/// 상태 조회가 앞의 `fail_gets`번은 연결을 끊고, 그 뒤로는 `normal`을 답한다.
/// 중단 요청이 오면 `abort_works`일 때만 이후 `aborted`를 답한다.
async fn run_stub(fail_gets: usize, normal: &'static str, abort_works: bool) -> RunStub {
    run_stub_with(cfg(fail_gets, normal, abort_works)).await
}

async fn run_stub_with(c: StubCfg) -> RunStub {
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
                    reply(&mut s, &format!(r#"{{"id":"{}"}}"#, c.scenario_id)).await;
                } else if line.starts_with("POST /api/runs") {
                    rp.fetch_add(1, Ordering::SeqCst);
                    tokio::time::sleep(Duration::from_millis(c.run_post_delay_ms)).await;
                    reply(&mut s, &format!(r#"{{"id":"{}"}}"#, c.run_id)).await;
                } else if line.starts_with("GET /api/version") {
                    reply(&mut s, r#"{"version":"0.19.0"}"#).await;
                } else if line.starts_with("GET /api/pool/workers") {
                    match c.pool {
                        PoolReply::Mode(m) => {
                            reply(&mut s, &format!(r#"{{"pool_mode":{m},"workers":[]}}"#)).await
                        }
                        PoolReply::NotFound => reply_status(&mut s, 404).await,
                    }
                } else if line.starts_with("GET /api/runs/") {
                    if g.fetch_add(1, Ordering::SeqCst) < c.fail_gets {
                        return;
                    }
                    let status = if c.abort_works && a.load(Ordering::SeqCst) {
                        "aborted"
                    } else {
                        c.normal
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
        gets,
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
    assert_eq!(ids, ["fixed", "errors", "timeout", "steps"]);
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
    assert_eq!(stub.run_posts.load(Ordering::SeqCst), 4);
}

// ---- 붙기 방식의 안전 검사 ----

#[test]
fn controller_url_host_must_be_loopback() {
    for ok in [
        "http://127.0.0.1:8080",
        "http://127.5.6.7:1/",
        "http://[::1]:8080",
        "http://localhost:8080",
        "http://LOCALHOST:8080",
    ] {
        assert!(check_controller_url(ok, false).is_ok(), "{ok}");
    }
    for bad in [
        "http://192.0.2.1:1",
        "http://0.0.0.0:8080",
        "http://[::]:8080",
        "http://example.invalid:8080",
        "http://localhost.example.invalid:8080",
    ] {
        let e = check_controller_url(bad, false).expect_err(bad);
        assert!(e.contains("--allow-remote-controller"), "{bad}: {e}");
        assert!(check_controller_url(bad, true).is_ok(), "{bad}");
    }
    assert!(check_controller_url("이건 주소가 아님", true).is_err());
}

#[test]
fn controller_url_with_userinfo_is_refused_and_not_echoed() {
    for url in [
        "http://user:secret-pw@127.0.0.1:8080",
        "http://secret-user@127.0.0.1:8080",
        "http://user:secret-pw@192.0.2.1:1",
    ] {
        for allow in [false, true] {
            let e = check_controller_url(url, allow).expect_err(url);
            assert!(!e.contains("secret"), "{e}");
            assert!(!e.contains("127.0.0.1"), "{e}");
        }
    }
}

#[tokio::test]
async fn non_loopback_attach_is_refused_before_connecting() {
    let started = std::time::Instant::now();
    let r = tokio::time::timeout(
        Duration::from_secs(1),
        Target::attach_with("http://192.0.2.1:1", AttachOptions::default()),
    )
    .await
    .expect("1초 안에 거부해야 함");
    let e = r.err().expect("Err여야 함").to_string();
    assert!(e.contains("--allow-remote-controller"), "{e}");
    assert!(
        started.elapsed() < Duration::from_millis(200),
        "{:?}",
        started.elapsed()
    );
}

#[tokio::test]
async fn userinfo_attach_is_refused() {
    let stub = run_stub(0, "completed", true).await;
    let url = stub.base.replace("http://", "http://user:secret-pw@");
    let e = Target::attach_with(&url, AttachOptions::default())
        .await
        .err()
        .expect("Err여야 함")
        .to_string();
    assert!(!e.contains("secret"), "{e}");
    assert_eq!(stub.gets.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn pool_mode_target_is_refused() {
    let stub = run_stub_with(StubCfg {
        pool: PoolReply::Mode(true),
        ..cfg(0, "completed", true)
    })
    .await;
    let e = Target::attach_with(&stub.base, AttachOptions::default())
        .await
        .err()
        .expect("Err여야 함")
        .to_string();
    assert!(e.contains("풀 모드"), "{e}");
    assert!(e.contains("--allow-pool"), "{e}");
    assert_eq!(stub.scenario_posts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn pool_mode_target_is_accepted_with_flag() {
    let stub = run_stub_with(StubCfg {
        pool: PoolReply::Mode(true),
        ..cfg(0, "completed", true)
    })
    .await;
    let t = Target::attach_with(
        &stub.base,
        AttachOptions {
            allow_remote: false,
            allow_pool: true,
        },
    )
    .await
    .unwrap();
    assert!(t.attached);
}

#[tokio::test]
async fn missing_pool_endpoint_is_not_pool_mode() {
    let stub = run_stub_with(StubCfg {
        pool: PoolReply::NotFound,
        ..cfg(0, "completed", true)
    })
    .await;
    let t = Target::attach_with(&stub.base, AttachOptions::default())
        .await
        .unwrap();
    assert_eq!(t.version, "0.19.0");
}

#[tokio::test]
async fn pool_endpoint_error_is_refused() {
    let base = json_server(r#"{"version":"0.19.0"}"#).await;
    let e = Target::attach(&base)
        .await
        .err()
        .expect("Err여야 함")
        .to_string();
    assert!(e.contains("pool_mode"), "{e}");
}

// ---- 응답 크기 상한 ----

/// 머리 뒤에 상한보다 큰 본문을 Content-Length 없이 흘려 보낸다.
async fn huge_body_server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            tokio::spawn(async move {
                let _ = read_request(&mut s).await;
                let head = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n";
                if s.write_all(head.as_bytes()).await.is_err() {
                    return;
                }
                let chunk = vec![b' '; 1 << 20];
                for _ in 0..(MAX_BODY / chunk.len() + 4) {
                    if s.write_all(&chunk).await.is_err() {
                        return;
                    }
                }
                let _ = s.write_all(b"{}").await;
            });
        }
    });
    format!("http://{addr}")
}

#[tokio::test]
async fn oversized_body_is_refused() {
    assert_eq!(MAX_BODY, 16 * 1024 * 1024);
    let base = huge_body_server().await;
    let e = Target::attach(&base)
        .await
        .err()
        .expect("Err여야 함")
        .to_string();
    assert!(e.contains("응답이 너무 큼"), "{e}");
}

#[test]
fn echo_text_truncates_and_strips_controls() {
    let long = "a".repeat(3_000);
    let out = echo_text(long.as_bytes());
    assert!(out.len() <= 2_048 + "…".len(), "{}", out.len());
    assert!(out.starts_with(&"a".repeat(2_048)));
    // 경계가 글자 중간이면 그 글자 앞에서 자른다.
    let edge = format!("{}가나", "a".repeat(2_047));
    let out = echo_text(edge.as_bytes());
    assert!(out.starts_with(&"a".repeat(2_047)));
    assert!(!out.contains('가'), "{out}");
    let out = echo_text("x\u{1b}[31my\r\n\tz\u{7}".as_bytes());
    assert!(!out.contains('\u{1b}'), "{out:?}");
    assert!(!out.contains('\r'), "{out:?}");
    assert!(!out.contains('\u{7}'), "{out:?}");
    assert!(out.contains("\n\tz"), "{out:?}");
    assert_eq!(echo_text(b"short"), "short");
}

// ---- 리다이렉트 ----

#[tokio::test]
async fn redirects_are_not_followed() {
    let hits = Arc::new(AtomicUsize::new(0));
    let second = {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let h = hits.clone();
        tokio::spawn(async move {
            loop {
                let Ok((mut s, _)) = listener.accept().await else {
                    return;
                };
                h.fetch_add(1, Ordering::SeqCst);
                let _ = read_request(&mut s).await;
                reply(&mut s, r#"{"version":"0.19.0","pool_mode":false}"#).await;
            }
        });
        format!("http://{addr}")
    };
    let first = {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let Ok((mut s, _)) = listener.accept().await else {
                    return;
                };
                let to = second.clone();
                tokio::spawn(async move {
                    let _ = read_request(&mut s).await;
                    let resp = format!(
                        "HTTP/1.1 307 X\r\nLocation: {to}/api/version\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    );
                    let _ = s.write_all(resp.as_bytes()).await;
                });
            }
        });
        format!("http://{addr}")
    };
    let e = Target::attach(&first)
        .await
        .err()
        .expect("Err여야 함")
        .to_string();
    assert!(e.contains("HTTP 307"), "{e}");
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(hits.load(Ordering::SeqCst), 0);
}

// ---- 대상이 돌려준 글자 ----

#[tokio::test]
async fn bad_version_text_is_refused() {
    for body in [
        r#"{"version":"0.19.0\u001b[31m"}"#,
        r#"{"version":"<b>0.19.0</b>"}"#,
        r#"{"version":"0.19.0 rc"}"#,
        r#"{"version":""}"#,
        r#"{"version":"abc"}"#,
    ] {
        let base = json_server(body).await;
        let e = Target::attach(&base).await.err().expect(body).to_string();
        assert!(e.contains("버전 글자를 읽지 못함"), "{body}: {e}");
        assert!(!e.contains('\u{1b}') && !e.contains("<b>"), "{e}");
    }
    let long = format!(r#"{{"version":"0.19.0+{}"}}"#, "a".repeat(58));
    let base = json_server(Box::leak(long.into_boxed_str())).await;
    let e = Target::attach(&base).await.err().expect("65자").to_string();
    assert!(e.contains("버전 글자를 읽지 못함"), "{e}");
    let ok = format!(
        r#"{{"version":"0.19.0+{}","pool_mode":false}}"#,
        "a".repeat(57)
    );
    let base = json_server(Box::leak(ok.into_boxed_str())).await;
    assert!(Target::attach(&base).await.is_ok(), "64자는 받아야 함");
}

#[tokio::test(flavor = "multi_thread")]
async fn bad_scenario_id_requests_nothing_with_it() {
    let stub = run_stub_with(StubCfg {
        scenario_id: "../../api/x",
        ..cfg(0, "completed", true)
    })
    .await;
    let target = Target::attach(&stub.base).await.unwrap();
    let r = run_suite_with(&target, Suite::Short, false, &Bounds::default())
        .await
        .unwrap();
    for c in &r.cases {
        assert!(
            matches!(&c.outcome, CaseOutcome::ExecFailed(m) if m == "대상이 돌려준 id가 올바르지 않음"),
            "{}",
            c.id
        );
    }
    assert_eq!(stub.run_posts.load(Ordering::SeqCst), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn bad_run_id_requests_nothing_with_it() {
    for bad in [
        "01HX000000000000000000000I",
        "01HX00000000000000000000",
        "01HX0000000000000000000003/abort",
    ] {
        let stub = run_stub_with(StubCfg {
            run_id: bad,
            ..cfg(0, "completed", true)
        })
        .await;
        let target = Target::attach(&stub.base).await.unwrap();
        let r = run_suite_with(&target, Suite::Short, false, &Bounds::default())
            .await
            .unwrap();
        assert!(
            matches!(&r.cases[0].outcome, CaseOutcome::ExecFailed(m) if m == "대상이 돌려준 id가 올바르지 않음"),
            "{bad}"
        );
        assert!(r.cases[0].run_id.is_none(), "{bad}");
        for c in &r.cases[1..] {
            assert!(
                matches!(&c.outcome, CaseOutcome::ExecFailed(m) if m == HALTED_REASON),
                "{bad}: {}",
                c.id
            );
        }
        assert_eq!(stub.run_posts.load(Ordering::SeqCst), 1, "{bad}");
        assert_eq!(stub.gets.load(Ordering::SeqCst), 0, "{bad}");
        assert!(!stub.abort_seen.load(Ordering::SeqCst), "{bad}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn lowercase_ulid_is_accepted() {
    let stub = run_stub_with(StubCfg {
        run_id: "01hx0000000000000000000003",
        ..cfg(0, "completed", true)
    })
    .await;
    let target = Target::attach(&stub.base).await.unwrap();
    let r = run_suite_with(&target, Suite::Short, false, &Bounds::default())
        .await
        .unwrap();
    assert!(
        !matches!(&r.cases[0].outcome, CaseOutcome::ExecFailed(m) if m == "대상이 돌려준 id가 올바르지 않음"),
        "소문자 ULID를 거부함"
    );
    assert!(stub.gets.load(Ordering::SeqCst) > 0);
}

// ---- 임시 폴더 ----

fn scratch_parent(name: &str) -> std::path::PathBuf {
    let p = std::env::temp_dir().join(format!(
        "handicap-verify-test-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&p).unwrap();
    p
}

#[test]
fn private_dir_skips_existing_paths() {
    let parent = scratch_parent("skip");
    std::fs::create_dir(parent.join("d")).unwrap();
    std::fs::write(parent.join("d-1"), b"x").unwrap();
    let made = create_private_dir(&parent, "d").unwrap();
    assert_eq!(made, parent.join("d-2"));
    assert!(
        std::fs::read_dir(parent.join("d"))
            .unwrap()
            .next()
            .is_none()
    );
    assert!(
        create_private_dir(&parent, "d").is_err(),
        "세 이름이 모두 있으면 실패해야 함"
    );
    std::fs::remove_dir_all(&parent).unwrap();
}

#[cfg(unix)]
#[test]
fn private_dir_mode_is_0700() {
    use std::os::unix::fs::PermissionsExt;
    let parent = scratch_parent("mode");
    let made = create_private_dir(&parent, "m").unwrap();
    let mode = std::fs::metadata(&made).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700, "{mode:o}");
    std::fs::remove_dir_all(&parent).unwrap();
}

// ---- 띄운 컨트롤러의 주소 확인 ----

/// `controller --rest 127.0.0.1:18085`를 띄워 받은 로그 줄 그대로(기본은 색 있음, `NO_COLOR=1`은 색 없음).
const LOG_PLAIN: &str =
    "2026-11-30T06:34:23.545415Z  INFO controller: REST listening addr=127.0.0.1:18085\n";
const LOG_ANSI: &str = "\u{1b}[2m2026-11-30T06:34:12.764305Z\u{1b}[0m \u{1b}[32m INFO\u{1b}[0m \u{1b}[2mcontroller\u{1b}[0m\u{1b}[2m:\u{1b}[0m REST listening \u{1b}[3maddr\u{1b}[0m\u{1b}[2m=\u{1b}[0m127.0.0.1:18085\n";

#[test]
fn rest_listening_line_matches_our_address_only() {
    for log in [LOG_PLAIN, LOG_ANSI] {
        assert!(log_has_rest_listening(log, "127.0.0.1:18085"), "{log:?}");
        assert!(!log_has_rest_listening(log, "127.0.0.1:1808"), "{log:?}");
        assert!(!log_has_rest_listening(log, "127.0.0.1:18086"), "{log:?}");
    }
    let grpc = "2026-11-30T09:12:01Z  INFO controller: gRPC listening addr=127.0.0.1:18085\n";
    assert!(!log_has_rest_listening(grpc, "127.0.0.1:18085"));
    assert!(!log_has_rest_listening("", "127.0.0.1:18085"));
}

// ---- 진행 중인 run 자리 ----

#[tokio::test(flavor = "multi_thread")]
async fn in_flight_slot_holds_run_while_polling_and_clears_after() {
    let stub = run_stub(0, "running", true).await;
    let target = Target::attach(&stub.base).await.unwrap();
    let slot = target.in_flight();
    assert_eq!(slot.get(), None);
    let bounds = Bounds {
        run_limit: Some(Duration::from_secs(30)),
        stop: Duration::from_secs(5),
    };
    let watcher = async {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(id) = slot.get() {
                // 중단 처리와 같은 길: 진행 중인 run을 멈춘다.
                let stopped = target.stop_in_flight().await;
                return (Some(id), stopped);
            }
            if tokio::time::Instant::now() >= deadline {
                return (None, None);
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    let (r, (seen, stopped)) = tokio::join!(
        run_suite_with(&target, Suite::Short, false, &bounds),
        watcher
    );
    let r = r.unwrap();
    assert_eq!(seen.as_deref(), Some(RUN_ID));
    assert_eq!(stopped, Some(true));
    assert!(stub.abort_seen.load(Ordering::SeqCst));
    assert!(
        matches!(&r.cases[0].outcome, CaseOutcome::ExecFailed(m) if m == "run이 aborted로 끝남"),
        "첫 시험 결과가 다름"
    );
    assert_eq!(slot.get(), None);
}

#[tokio::test]
async fn stop_in_flight_without_run_does_nothing() {
    let stub = run_stub(0, "running", true).await;
    let target = Target::attach(&stub.base).await.unwrap();
    assert_eq!(target.stop_in_flight().await, None);
    assert!(!stub.abort_seen.load(Ordering::SeqCst));
}

#[tokio::test(flavor = "multi_thread")]
async fn slot_reads_creating_then_running_then_cleared() {
    let stub = run_stub_with(StubCfg {
        run_post_delay_ms: 600,
        ..cfg(0, "running", true)
    })
    .await;
    let target = Target::attach(&stub.base).await.unwrap();
    let slot = target.in_flight();
    assert_eq!(slot.state(), SlotState::Idle);
    let bounds = Bounds {
        run_limit: Some(Duration::from_secs(1)),
        stop: Duration::from_secs(5),
    };
    let watcher = async {
        let mut seen: Vec<SlotState> = Vec::new();
        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        while tokio::time::Instant::now() < deadline {
            let st = slot.state();
            if seen.last() != Some(&st) {
                seen.push(st.clone());
            }
            if matches!(st, SlotState::Idle) && seen.len() > 1 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        seen
    };
    let (r, seen) = tokio::join!(
        run_suite_with(&target, Suite::Short, false, &bounds),
        watcher
    );
    r.unwrap();
    assert_eq!(
        seen[..3],
        [
            SlotState::Idle,
            SlotState::Creating,
            SlotState::Running {
                base: stub.base.clone(),
                id: RUN_ID.to_string()
            },
        ]
    );
    assert_eq!(seen.last(), Some(&SlotState::Idle));
    assert_eq!(slot.state(), SlotState::Idle);
    assert!(!slot.unaccounted());
}

#[tokio::test(flavor = "multi_thread")]
async fn unstopped_or_invalid_run_is_remembered() {
    let stub = run_stub(0, "running", false).await;
    let target = Target::attach(&stub.base).await.unwrap();
    let bounds = Bounds {
        run_limit: Some(Duration::from_secs(1)),
        stop: Duration::from_secs(1),
    };
    run_suite_with(&target, Suite::Short, false, &bounds)
        .await
        .unwrap();
    assert!(target.in_flight().unaccounted());
    assert_eq!(target.in_flight().state(), SlotState::Idle);

    let stub = run_stub_with(StubCfg {
        run_id: "01HX000000000000000000000I",
        ..cfg(0, "completed", true)
    })
    .await;
    let target = Target::attach(&stub.base).await.unwrap();
    run_suite_with(&target, Suite::Short, false, &Bounds::default())
        .await
        .unwrap();
    assert!(target.in_flight().unaccounted());
}

#[tokio::test(flavor = "multi_thread")]
async fn unreachable_truth_server_stops_remaining_cases() {
    let stub = run_stub(0, "completed", true).await;
    let target = Target::attach(&stub.base).await.unwrap();
    let r = run_suite_with(&target, Suite::Short, false, &Bounds::default())
        .await
        .unwrap();
    assert!(
        matches!(&r.cases[0].outcome, CaseOutcome::ExecFailed(m) if m == "부하기가 정답 서버에 닿지 않음"),
        "첫 시험 사유가 다름"
    );
    for c in &r.cases[1..] {
        assert!(
            matches!(&c.outcome, CaseOutcome::ExecFailed(m) if m == NOT_REACHED_REASON),
            "{}: 사유가 다름",
            c.id
        );
    }
    assert_eq!(
        NOT_REACHED_REASON,
        "앞 시험에서 부하기가 정답 서버에 닿지 않아 돌리지 않음"
    );
    assert_eq!(stub.scenario_posts.load(Ordering::SeqCst), 1);
    assert_eq!(stub.run_posts.load(Ordering::SeqCst), 1);
}

#[test]
fn child_rust_log_is_composed_with_info_for_our_line() {
    assert_eq!(controller_rust_log(None), "info");
    assert_eq!(controller_rust_log(Some("")), "info");
    assert_eq!(controller_rust_log(Some("warn")), "warn,controller=info");
    assert_eq!(
        controller_rust_log(Some("handicap_controller=debug")),
        "handicap_controller=debug,controller=info"
    );
}

#[test]
fn run_end_line_echoes_message_through_echo_text() {
    let line = run_end_line("fixed", "failed", "\u{1b}[31m붉은\u{7}글자");
    assert!(!line.contains('\u{1b}'), "{line:?}");
    assert!(!line.contains('\u{7}'), "{line:?}");
    assert_eq!(line, "[fixed] run이 failed로 끝남: ?[31m붉은?글자");
    let long = run_end_line("fixed", "failed", &"가".repeat(5_000));
    assert!(long.ends_with('…'), "{}", long.len());
}
