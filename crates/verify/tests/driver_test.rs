use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use handicap_verify::cases::{Prep, SteadyDef, Suite, steady_case};
use handicap_verify::compare::{CaseOutcome, UNREACHABLE_REASON};
use handicap_verify::driver::{
    AttachOptions, Bounds, HALTED_REASON, MAX_BODY, NOT_REACHED_REASON, Precheck,
    SETTING_PUT_FAILED, SETTING_RESTORE_FAILED, SETTINGS_READ_FAILED, SKIP_ATTACHED, SKIP_POOL,
    SettingRun, SlotState, Target, WaitOutcome, check_controller_url, controller_rust_log,
    create_private_dir, echo_text, log_has_rest_listening, parse_version, precheck, report_queries,
    rest_error_text, run_end_line, run_suite_with, setting_failure, stop_run, wait_run,
    with_setting,
};
use handicap_verify::tolerance::default_edge_margin_ms;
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
    read_request_with_body(s).await.map(|(line, _)| line)
}

/// 요청 한 개를 머리와 본문까지 읽어 (요청줄, 본문)을 돌려준다.
async fn read_request_with_body(s: &mut tokio::net::TcpStream) -> Option<(String, String)> {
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
            let body = String::from_utf8_lossy(&data[pos + 4..]).to_string();
            return head.lines().next().map(|l| (l.to_string(), body));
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
    settings_hits: Arc<AtomicUsize>,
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
    settings: Option<&'static str>,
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
        settings: None,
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
    let settings_hits = Arc::new(AtomicUsize::new(0));
    let (a, g, sp, rp, sh) = (
        abort_seen.clone(),
        gets.clone(),
        scenario_posts.clone(),
        run_posts.clone(),
        settings_hits.clone(),
    );
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            let (a, g, sp, rp, sh) = (a.clone(), g.clone(), sp.clone(), rp.clone(), sh.clone());
            tokio::spawn(async move {
                let Some(line) = read_request(&mut s).await else {
                    return;
                };
                if line.contains(" /api/settings") {
                    sh.fetch_add(1, Ordering::SeqCst);
                    match c.settings {
                        Some(body) => reply(&mut s, body).await,
                        None => reply_status(&mut s, 500).await,
                    }
                } else if line.starts_with("POST /api/runs/") && line.contains("/abort") {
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
        settings_hits,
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
        ..Bounds::default()
    };
    let r = run_suite_with(&target, Suite::Short, false, &bounds)
        .await
        .unwrap();
    let ids: Vec<&str> = r.cases.iter().map(|c| c.id).collect();
    assert_eq!(
        ids,
        [
            "fixed",
            "errors",
            "timeout",
            "steps",
            "steady",
            "cmp_change",
            "fanout_vu"
        ]
    );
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
    let stub = run_stub_with(StubCfg {
        settings: Some(settings_body("2000")),
        ..cfg(0, "running", true)
    })
    .await;
    let target = Target::attach(&stub.base).await.unwrap();
    let bounds = Bounds {
        run_limit: Some(Duration::from_secs(1)),
        stop: Duration::from_secs(5),
        ..Bounds::default()
    };
    let r = run_suite_with(&target, Suite::Short, false, &bounds)
        .await
        .unwrap();
    for c in r.cases.iter().filter(|c| c.id != "fanout_vu") {
        assert!(
            matches!(&c.outcome, CaseOutcome::ExecFailed(m) if m != HALTED_REASON),
            "{}: 돌리지 않음 사유가 됨",
            c.id
        );
    }
    assert!(
        matches!(&r.cases.iter().find(|c| c.id == "fanout_vu").unwrap().outcome, CaseOutcome::Skipped(m) if m == SKIP_ATTACHED),
        "fanout_vu가 돌리지 않음이 아님"
    );
    assert!(
        matches!(&r.cases[0].outcome, CaseOutcome::ExecFailed(m) if m == "run이 끝나지 않음"),
        "첫 시험 결과가 다름"
    );
    assert_eq!(stub.run_posts.load(Ordering::SeqCst), 6);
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
async fn bounds_edge_margin_in_result() {
    let stub = run_stub_with(StubCfg {
        scenario_id: "../../api/x",
        ..cfg(0, "completed", true)
    })
    .await;
    let target = Target::attach(&stub.base).await.unwrap();
    let set = Bounds {
        edge_margin_ms: Some(180),
        ..Bounds::default()
    };
    let r = run_suite_with(&target, Suite::Short, false, &set)
        .await
        .unwrap();
    assert_eq!((r.edge_margin_ms, r.edge_margin_default), (180, false));
    assert_eq!(r.only, None);
    // 기본값과 같은 값을 플래그로 줘도 기본값이다.
    let same = Bounds {
        edge_margin_ms: Some(default_edge_margin_ms(Suite::Short)),
        ..Bounds::default()
    };
    let r = run_suite_with(&target, Suite::Short, false, &same)
        .await
        .unwrap();
    assert!(r.edge_margin_default);
    // 범위 밖 여유는 패닉이 아니라 Err.
    for bad in [0, 251] {
        let b = Bounds {
            edge_margin_ms: Some(bad),
            ..Bounds::default()
        };
        assert!(
            run_suite_with(&target, Suite::Short, false, &b)
                .await
                .is_err()
        );
    }
    let r = run_suite_with(&target, Suite::Short, false, &Bounds::default())
        .await
        .unwrap();
    assert_eq!(
        (r.edge_margin_ms, r.edge_margin_default),
        (default_edge_margin_ms(Suite::Short), true)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn bounds_only_filters_suite() {
    let stub = run_stub_with(StubCfg {
        scenario_id: "../../api/x",
        ..cfg(0, "completed", true)
    })
    .await;
    let target = Target::attach(&stub.base).await.unwrap();
    let only = Bounds {
        only: Some("errors".into()),
        ..Bounds::default()
    };
    let r = run_suite_with(&target, Suite::Short, false, &only)
        .await
        .unwrap();
    let ids: Vec<&str> = r.cases.iter().map(|c| c.id).collect();
    assert_eq!(ids, ["errors"]);
    assert_eq!(r.only.as_deref(), Some("errors"));
    let none = Bounds {
        only: Some("nope".into()),
        ..Bounds::default()
    };
    assert!(
        run_suite_with(&target, Suite::Short, false, &none)
            .await
            .is_err()
    );
    assert_eq!(stub.run_posts.load(Ordering::SeqCst), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn bad_scenario_id_requests_nothing_with_it() {
    let stub = run_stub_with(StubCfg {
        scenario_id: "../../api/x",
        settings: Some(settings_body("2000")),
        ..cfg(0, "completed", true)
    })
    .await;
    let target = Target::attach(&stub.base).await.unwrap();
    let r = run_suite_with(&target, Suite::Short, false, &Bounds::default())
        .await
        .unwrap();
    for c in r.cases.iter().filter(|c| c.id != "fanout_vu") {
        assert!(
            matches!(&c.outcome, CaseOutcome::ExecFailed(m) if m == "대상이 돌려준 id가 올바르지 않음"),
            "{}",
            c.id
        );
    }
    assert!(
        matches!(&r.cases.iter().find(|c| c.id == "fanout_vu").unwrap().outcome, CaseOutcome::Skipped(m) if m == SKIP_ATTACHED),
        "fanout_vu가 돌리지 않음이 아님"
    );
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
        ..Bounds::default()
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
        ..Bounds::default()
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
        ..Bounds::default()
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
// ---- 설정 넣고 되돌리기 · 사전 조건 ----

struct SettingsStub {
    base: String,
    log: Arc<std::sync::Mutex<Vec<String>>>,
    put_bodies: Arc<std::sync::Mutex<Vec<String>>>,
}

/// `PUT`·`DELETE /api/settings/…`에 정해 둔 상태로 답하고 받은 요청줄과 PUT 본문을 순서대로 적는다.
async fn settings_stub(put_status: u16, delete_status: u16) -> SettingsStub {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let log = Arc::new(std::sync::Mutex::new(Vec::new()));
    let put_bodies = Arc::new(std::sync::Mutex::new(Vec::new()));
    let (l, b) = (log.clone(), put_bodies.clone());
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            let (l, b) = (l.clone(), b.clone());
            tokio::spawn(async move {
                let Some((line, body)) = read_request_with_body(&mut s).await else {
                    return;
                };
                let method_path: String = line.split(' ').take(2).collect::<Vec<_>>().join(" ");
                l.lock().unwrap().push(method_path);
                if line.starts_with("PUT ") {
                    b.lock().unwrap().push(body);
                    if put_status == 200 {
                        reply(&mut s, "{}").await;
                    } else {
                        reply_status(&mut s, put_status).await;
                    }
                } else {
                    reply_status(&mut s, delete_status).await;
                }
            });
        }
    });
    SettingsStub {
        base: format!("http://{addr}"),
        log,
        put_bodies,
    }
}

const PUT_LINE: &str = "PUT /api/settings/worker_capacity_vus";
const DELETE_LINE: &str = "DELETE /api/settings/worker_capacity_vus";

#[tokio::test]
async fn with_setting_puts_runs_then_deletes() {
    let stub = settings_stub(200, 204).await;
    let log = stub.log.clone();
    let r = with_setting(&stub.base, "worker_capacity_vus", 2, async {
        log.lock().unwrap().len()
    })
    .await;
    assert_eq!(
        r,
        SettingRun::Ran {
            value: 1,
            restored: true
        }
    );
    assert_eq!(*stub.log.lock().unwrap(), [PUT_LINE, DELETE_LINE]);
    let bodies = stub.put_bodies.lock().unwrap();
    let v: serde_json::Value = serde_json::from_str(&bodies[0]).unwrap();
    assert_eq!(v, serde_json::json!({"value": 2}));
}

#[tokio::test]
async fn with_setting_put_failure_skips_body_but_still_deletes() {
    let stub = settings_stub(400, 204).await;
    let ran = AtomicBool::new(false);
    let r = with_setting(&stub.base, "worker_capacity_vus", 2, async {
        ran.store(true, Ordering::SeqCst);
    })
    .await;
    assert_eq!(r, SettingRun::PutFailed { restored: true });
    assert!(!ran.load(Ordering::SeqCst));
    let log = stub.log.lock().unwrap();
    assert_eq!(log.iter().filter(|l| l.as_str() == DELETE_LINE).count(), 1);
}

#[tokio::test]
async fn with_setting_restore_failure_is_reported() {
    let stub = settings_stub(200, 500).await;
    let r = with_setting(&stub.base, "worker_capacity_vus", 2, async { 7 }).await;
    assert_eq!(
        r,
        SettingRun::Ran {
            value: 7,
            restored: false
        }
    );
}

#[tokio::test]
async fn with_setting_put_and_delete_failure() {
    let stub = settings_stub(500, 500).await;
    let r = with_setting(&stub.base, "worker_capacity_vus", 2, async {}).await;
    assert_eq!(r, SettingRun::PutFailed { restored: false });
}

#[tokio::test]
async fn with_setting_unreachable_target() {
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let ran = AtomicBool::new(false);
    let r = with_setting(
        &format!("http://127.0.0.1:{port}"),
        "worker_capacity_vus",
        2,
        async {
            ran.store(true, Ordering::SeqCst);
        },
    )
    .await;
    assert_eq!(r, SettingRun::PutFailed { restored: false });
    assert!(!ran.load(Ordering::SeqCst));
}

#[test]
fn setting_failure_table() {
    assert_eq!(
        setting_failure(&SettingRun::Ran {
            value: (),
            restored: true
        }),
        None
    );
    assert_eq!(
        setting_failure(&SettingRun::Ran {
            value: (),
            restored: false
        }),
        Some(SETTING_RESTORE_FAILED)
    );
    assert_eq!(
        setting_failure(&SettingRun::<()>::PutFailed { restored: true }),
        Some(SETTING_PUT_FAILED)
    );
    assert_eq!(
        setting_failure(&SettingRun::<()>::PutFailed { restored: false }),
        Some(SETTING_RESTORE_FAILED)
    );
}

const SETTINGS_BODY_64: &str = r#"{"version":"0.19.0","pool_mode":false,"settings":[{"key":"worker_capacity_vus","value":2000},{"key":"max_open_loop_worker_count","value":64}]}"#;

#[tokio::test]
async fn precheck_none_is_run() {
    let base = json_server(SETTINGS_BODY_64).await;
    let target = Target::attach(&base).await.unwrap();
    assert_eq!(precheck(&target, Prep::None).await, Precheck::Run);
}

#[tokio::test]
async fn precheck_attached_capacity_case_is_skipped() {
    let stub = run_stub(0, "completed", true).await;
    let target = Target::attach(&stub.base).await.unwrap();
    assert_eq!(
        precheck(&target, Prep::CapacityVus(4)).await,
        Precheck::Skip(SKIP_ATTACHED.into())
    );
    assert_eq!(stub.settings_hits.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn precheck_pool_target_skips_both() {
    let stub = run_stub_with(StubCfg {
        pool: PoolReply::Mode(true),
        ..cfg(0, "completed", true)
    })
    .await;
    let target = Target::attach_with(
        &stub.base,
        AttachOptions {
            allow_remote: false,
            allow_pool: true,
        },
    )
    .await
    .unwrap();
    assert!(target.pool);
    for prep in [Prep::CapacityVus(4), Prep::OpenWorkers(2)] {
        assert_eq!(
            precheck(&target, prep).await,
            Precheck::Skip(SKIP_POOL.into())
        );
    }
    assert_eq!(stub.settings_hits.load(Ordering::SeqCst), 0);
    assert_eq!(stub.scenario_posts.load(Ordering::SeqCst), 0);
    assert_eq!(stub.run_posts.load(Ordering::SeqCst), 0);
}

fn settings_with_limit(value: u32) -> &'static str {
    Box::leak(
        format!(
            r#"{{"version":"0.19.0","pool_mode":false,"settings":[{{"key":"worker_capacity_vus","value":2000}},{{"key":"max_open_loop_worker_count","value":{value}}}]}}"#
        )
        .into_boxed_str(),
    )
}

#[tokio::test]
async fn precheck_open_workers_reads_setting() {
    let base = json_server(SETTINGS_BODY_64).await;
    let target = Target::attach(&base).await.unwrap();
    assert_eq!(precheck(&target, Prep::OpenWorkers(2)).await, Precheck::Run);

    let base = json_server(settings_with_limit(1)).await;
    let target = Target::attach(&base).await.unwrap();
    assert_eq!(
        precheck(&target, Prep::OpenWorkers(2)).await,
        Precheck::Skip("대상 설정(열린 루프 워커 수 상한 1)이 부하기 2대를 허용하지 않는다".into())
    );

    let base = json_server(settings_with_limit(2)).await;
    let target = Target::attach(&base).await.unwrap();
    assert_eq!(precheck(&target, Prep::OpenWorkers(2)).await, Precheck::Run);
}

#[tokio::test]
async fn precheck_open_workers_read_failures() {
    for body in [
        r#"{"version":"0.19.0","pool_mode":false,"settings":[{"key":"worker_capacity_vus","value":2000}]}"#,
        r#"{"version":"0.19.0","pool_mode":false,"settings":[{"key":"max_open_loop_worker_count","value":"many"}]}"#,
        r#"{"version":"0.19.0","pool_mode":false}"#,
    ] {
        let base = json_server(body).await;
        let target = Target::attach(&base).await.unwrap();
        assert_eq!(
            precheck(&target, Prep::OpenWorkers(2)).await,
            Precheck::Fail(SETTINGS_READ_FAILED.into()),
            "{body}"
        );
    }
    let stub = run_stub(0, "completed", true).await;
    let target = Target::attach(&stub.base).await.unwrap();
    assert_eq!(
        precheck(&target, Prep::OpenWorkers(2)).await,
        Precheck::Fail(SETTINGS_READ_FAILED.into())
    );
    assert_eq!(stub.settings_hits.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn skip_and_fail_reasons_have_no_target_text() {
    let base = json_server(settings_with_limit(1)).await;
    let target = Target::attach(&base).await.unwrap();
    let skip = precheck(&target, Prep::OpenWorkers(2)).await;
    let stub = run_stub(0, "completed", true).await;
    let t2 = Target::attach(&stub.base).await.unwrap();
    let fail = precheck(&t2, Prep::OpenWorkers(2)).await;
    let cap = precheck(&t2, Prep::CapacityVus(4)).await;
    for p in [skip, fail, cap] {
        let (Precheck::Skip(m) | Precheck::Fail(m)) = p else {
            panic!("Run이 나옴");
        };
        assert!(!m.contains("127.0.0.1") && !m.contains("http"), "{m}");
    }
    for m in [SKIP_ATTACHED, SKIP_POOL, SETTINGS_READ_FAILED] {
        assert!(!m.contains("127.0.0.1") && !m.contains("http"), "{m}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn attached_short_suite_skips_fanout_vu() {
    let stub = run_stub_with(StubCfg {
        settings: Some(settings_body("2000")),
        ..cfg(0, "running", true)
    })
    .await;
    let target = Target::attach(&stub.base).await.unwrap();
    let bounds = Bounds {
        run_limit: Some(Duration::from_secs(1)),
        stop: Duration::from_secs(5),
        ..Bounds::default()
    };
    let r = run_suite_with(&target, Suite::Short, true, &bounds)
        .await
        .unwrap();
    let c = r.cases.last().unwrap();
    assert_eq!(c.id, "fanout_vu");
    assert!(
        matches!(&c.outcome, CaseOutcome::Skipped(m) if m == SKIP_ATTACHED),
        "fanout_vu가 돌리지 않음이 아님"
    );
    assert!(
        c.run_id.is_none()
            && c.wake.is_none()
            && c.stalls.is_none()
            && c.log.is_none()
            && c.tag_summary.is_none()
    );
    assert!(c.step_new_conn.is_empty() && c.reports.is_empty());
    assert_eq!(c.new_conn_requests, 0);
    assert_eq!(c.endings, [0; 4]);
    assert_eq!(stub.settings_hits.load(Ordering::SeqCst), 1);
    assert_eq!(stub.run_posts.load(Ordering::SeqCst), 6);
}

#[tokio::test(flavor = "multi_thread")]
async fn steady_settings_unreadable_creates_no_run() {
    let stub = run_stub_with(cfg(0, "completed", true)).await;
    let target = Target::attach(&stub.base).await.unwrap();
    let bounds = Bounds {
        only: Some("steady".to_string()),
        ..Bounds::default()
    };
    let r = run_suite_with(&target, Suite::Short, false, &bounds)
        .await
        .unwrap();
    let c = r.cases.iter().find(|c| c.id == "steady").unwrap();
    assert!(
        matches!(&c.outcome, CaseOutcome::ExecFailed(m) if m == SETTINGS_READ_FAILED),
        "steady가 실행 실패(설정 읽기)가 아님"
    );
    assert_eq!(stub.run_posts.load(Ordering::SeqCst), 0);
    assert_eq!(stub.settings_hits.load(Ordering::SeqCst), 1);
}

/// `--dump-requests` 길: 요청 기록은 남기고 리포트는 비교 직후 버린다.
/// 기본값(테스트가 쓰는 길)에서는 리포트가 남는다.
#[tokio::test(flavor = "multi_thread")]
async fn drop_reports_keeps_log_but_not_reports() {
    let stub = run_stub(0, "completed", true).await;
    let target = Target::attach(&stub.base).await.unwrap();
    let bounds = |drop_reports| Bounds {
        only: Some("errors".into()),
        drop_reports,
        ..Bounds::default()
    };
    let kept = run_suite_with(&target, Suite::Short, true, &bounds(false))
        .await
        .unwrap();
    let c = &kept.cases[0];
    // 스텁은 부하를 내지 않으니 비교가 「닿지 않음」을 낸다 — 리포트를 읽고 비교까지 갔다는 표시.
    assert!(
        matches!(&c.outcome, CaseOutcome::ExecFailed(m) if m == UNREACHABLE_REASON),
        "비교까지 가지 못함"
    );
    assert!(c.log.is_some());
    assert!(!c.reports.is_empty(), "기본값에서 리포트가 남지 않음");
    match handicap_verify::wake::stall_limit_us(std::env::consts::OS) {
        Some(limit) => {
            let s = c
                .stalls
                .as_ref()
                .expect("기준이 있는 운영체제는 멈춤 값을 싣는다");
            assert_eq!(s.limit_us, limit);
            assert!(
                s.numbered.is_none(),
                "정답 기록이 빈 시험은 번호를 붙이지 않는다"
            );
        }
        None => assert!(c.stalls.is_none()),
    }

    let dropped = run_suite_with(&target, Suite::Short, true, &bounds(true))
        .await
        .unwrap();
    let d = &dropped.cases[0];
    assert!(
        matches!(&d.outcome, CaseOutcome::ExecFailed(m) if m == UNREACHABLE_REASON),
        "리포트를 버리자 비교까지 가지 못함"
    );
    assert!(d.log.is_some(), "요청 기록이 사라짐");
    assert!(d.reports.is_empty(), "리포트가 남음");
}

fn settings_body(capacity: &str) -> &'static str {
    Box::leak(
        format!(
            r#"{{"version":"0.19.0","pool_mode":false,"settings":[{{"key":"worker_capacity_vus","value":{capacity}}},{{"key":"max_open_loop_worker_count","value":64}}]}}"#
        )
        .into_boxed_str(),
    )
}

async fn single_worker_precheck(capacity: &str, vus: u32) -> Precheck {
    let stub = run_stub_with(StubCfg {
        settings: Some(settings_body(capacity)),
        ..cfg(0, "completed", true)
    })
    .await;
    let target = Target::attach(&stub.base).await.unwrap();
    precheck(&target, Prep::SingleWorker(vus)).await
}

#[tokio::test]
async fn single_worker_precheck_compares_capacity() {
    assert_eq!(single_worker_precheck("20", 20).await, Precheck::Run);
    assert_eq!(single_worker_precheck("2000", 20).await, Precheck::Run);
    assert_eq!(
        single_worker_precheck("19", 20).await,
        Precheck::Skip("대상 설정(부하기당 VU 수 19)으로는 VU 20이 부하기 여러 대로 나뉜다".into())
    );
}

#[tokio::test]
async fn single_worker_precheck_read_failures() {
    let stub = run_stub(0, "completed", true).await;
    let target = Target::attach(&stub.base).await.unwrap();
    assert_eq!(
        precheck(&target, Prep::SingleWorker(20)).await,
        Precheck::Fail(SETTINGS_READ_FAILED.into())
    );
    assert_eq!(stub.settings_hits.load(Ordering::SeqCst), 1);
    for body in [
        r#"{"version":"0.19.0","pool_mode":false,"settings":[{"key":"max_open_loop_worker_count","value":64}]}"#,
        r#"{"version":"0.19.0","pool_mode":false,"settings":[{"key":"worker_capacity_vus","value":"many"}]}"#,
    ] {
        let base = json_server(body).await;
        let target = Target::attach(&base).await.unwrap();
        assert_eq!(
            precheck(&target, Prep::SingleWorker(20)).await,
            Precheck::Fail(SETTINGS_READ_FAILED.into()),
            "{body}"
        );
    }
}

#[tokio::test]
async fn single_worker_precheck_pool_skips_without_request() {
    let stub = run_stub_with(StubCfg {
        pool: PoolReply::Mode(true),
        settings: Some(settings_body("2000")),
        ..cfg(0, "completed", true)
    })
    .await;
    let target = Target::attach_with(
        &stub.base,
        AttachOptions {
            allow_remote: false,
            allow_pool: true,
        },
    )
    .await
    .unwrap();
    assert!(target.pool);
    assert_eq!(
        precheck(&target, Prep::SingleWorker(20)).await,
        Precheck::Skip(SKIP_POOL.into())
    );
    assert_eq!(stub.settings_hits.load(Ordering::SeqCst), 0);
}

#[test]
fn report_queries_plain_and_steady() {
    let pairs = |id: &str| {
        let spec = handicap_verify::cases::suite(Suite::Short)
            .into_iter()
            .find(|c| c.id == id)
            .unwrap();
        report_queries(&spec)
    };
    let own = |v: &[(&str, &str)]| -> Vec<(String, String)> {
        v.iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    };
    assert_eq!(pairs("fixed"), own(&[("", "")]));
    assert_eq!(
        pairs("errors"),
        own(&[
            ("passed", "?sample=passed"),
            ("failed", "?sample=failed"),
            ("all", "?sample=all")
        ])
    );
    let steady = steady_case(
        20,
        SteadyDef {
            ramp_secs: 5,
            hold_secs: 20,
            discard_secs: 5,
        },
    );
    assert_eq!(
        report_queries(&steady),
        own(&[
            ("passed", "?basis=whole&sample=passed"),
            ("steady:passed", "?basis=steady&sample=passed"),
            ("failed", "?basis=whole&sample=failed"),
            ("steady:failed", "?basis=steady&sample=failed"),
            ("all", "?basis=whole&sample=all"),
            ("steady:all", "?basis=steady&sample=all"),
        ])
    );
}

fn backstop_body(value: &str) -> &'static str {
    Box::leak(
        format!(
            r#"{{"version":"0.19.0","pool_mode":false,"settings":[{{"key":"worker_capacity_vus","value":2000}},{{"key":"run_backstop_grace_seconds","value":{value}}}]}}"#
        )
        .into_boxed_str(),
    )
}

async fn backstop_precheck(value: &str) -> Precheck {
    let stub = run_stub_with(StubCfg {
        settings: Some(backstop_body(value)),
        ..cfg(0, "completed", true)
    })
    .await;
    let target = Target::attach(&stub.base).await.unwrap();
    precheck(&target, Prep::BackstopGrace(60)).await
}

#[tokio::test]
async fn backstop_precheck_runs_at_or_above_min() {
    assert_eq!(backstop_precheck("60").await, Precheck::Run);
    assert_eq!(backstop_precheck("120").await, Precheck::Run);
}

#[tokio::test]
async fn backstop_precheck_skips_below_min() {
    assert_eq!(
        backstop_precheck("59").await,
        Precheck::Skip(
            "대상 설정(run 감시 여유 59초)이 61초 응답을 기다리기에 짧다(60초 이상이어야 한다)"
                .into()
        )
    );
}

#[tokio::test]
async fn backstop_precheck_fails_when_unreadable() {
    let stub = run_stub(0, "completed", true).await;
    let target = Target::attach(&stub.base).await.unwrap();
    assert_eq!(
        precheck(&target, Prep::BackstopGrace(60)).await,
        Precheck::Fail(SETTINGS_READ_FAILED.into())
    );
    for body in [
        r#"{"version":"0.19.0","pool_mode":false,"settings":[{"key":"worker_capacity_vus","value":2000}]}"#,
        r#"{"version":"0.19.0","pool_mode":false,"settings":[{"key":"run_backstop_grace_seconds","value":"long"}]}"#,
    ] {
        let base = json_server(body).await;
        let target = Target::attach(&base).await.unwrap();
        assert_eq!(
            precheck(&target, Prep::BackstopGrace(60)).await,
            Precheck::Fail(SETTINGS_READ_FAILED.into()),
            "{body}"
        );
    }
}

async fn pool_target(stub: &RunStub) -> Target {
    let target = Target::attach_with(
        &stub.base,
        AttachOptions {
            allow_remote: false,
            allow_pool: true,
        },
    )
    .await
    .unwrap();
    assert!(target.pool && target.attached);
    target
}

#[tokio::test]
async fn backstop_precheck_ignores_pool_and_attach() {
    let stub = run_stub_with(StubCfg {
        pool: PoolReply::Mode(true),
        settings: Some(backstop_body("120")),
        ..cfg(0, "completed", true)
    })
    .await;
    let target = pool_target(&stub).await;
    assert_eq!(
        precheck(&target, Prep::BackstopGrace(60)).await,
        Precheck::Run
    );
    assert_eq!(stub.settings_hits.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn precheck_other_preps_unchanged() {
    let stub = run_stub_with(StubCfg {
        pool: PoolReply::Mode(true),
        settings: Some(backstop_body("120")),
        ..cfg(0, "completed", true)
    })
    .await;
    let target = pool_target(&stub).await;
    for prep in [
        Prep::CapacityVus(4),
        Prep::OpenWorkers(2),
        Prep::SingleWorker(20),
    ] {
        assert_eq!(
            precheck(&target, prep).await,
            Precheck::Skip(SKIP_POOL.into()),
            "{prep:?}"
        );
    }
    assert_eq!(stub.settings_hits.load(Ordering::SeqCst), 0);
}

#[test]
fn export_plan_reuses_or_fetches() {
    use handicap_verify::cases::suite;
    use handicap_verify::driver::export_plan;
    let short = suite(Suite::Short);
    let by = |id: &str| short.iter().find(|s| s.id == id).unwrap();

    let fixed = export_plan(by("fixed"));
    assert_eq!(fixed.len(), 1);
    assert_eq!((fixed[0].basis, fixed[0].query), ("", ""));
    assert_eq!(fixed[0].reuse.as_deref(), Some(""));

    // 표본을 이름 붙여 받는 시험은 표본 인자 없는 리포트를 더 받는다.
    let errors = export_plan(by("errors"));
    assert_eq!((errors[0].basis, errors[0].query), ("", ""));
    assert_eq!(errors[0].reuse, None);

    let steady = export_plan(by("steady"));
    let got: Vec<(&str, &str, Option<&str>)> = steady
        .iter()
        .map(|f| (f.basis, f.query, f.reuse.as_deref()))
        .collect();
    assert_eq!(
        got,
        [
            ("whole", "?basis=whole", None),
            ("steady", "?basis=steady", None)
        ]
    );
}

async fn serve_once(head: String, body_len: usize) -> String {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move {
        let (mut s, _) = l.accept().await.unwrap();
        let mut buf = [0u8; 4096];
        let _ = s.read(&mut buf).await;
        let _ = s.write_all(head.as_bytes()).await;
        let chunk = vec![b'x'; 64 * 1024];
        let mut left = body_len;
        while left > 0 {
            let n = left.min(chunk.len());
            if s.write_all(&chunk[..n]).await.is_err() {
                break;
            }
            left -= n;
        }
        let _ = s.shutdown().await;
    });
    format!("http://{addr}/api/runs/x/report.csv")
}

#[tokio::test]
async fn get_bytes_http_error_is_a_reason() {
    use handicap_verify::driver::get_bytes;
    let url = serve_once(
        "HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n".to_string(),
        0,
    )
    .await;
    assert_eq!(
        get_bytes(&reqwest::Client::new(), &url).await,
        Err("HTTP 404".to_string())
    );
}

#[tokio::test]
async fn get_bytes_reads_a_body() {
    use handicap_verify::driver::get_bytes;
    let url = serve_once(
        "HTTP/1.1 200 OK\r\ncontent-length: 5\r\nconnection: close\r\n\r\n".to_string(),
        5,
    )
    .await;
    assert_eq!(
        get_bytes(&reqwest::Client::new(), &url).await,
        Ok(b"xxxxx".to_vec())
    );
}

#[tokio::test]
async fn get_bytes_stops_at_max_body() {
    use handicap_verify::driver::get_bytes;
    // 길이를 알리지 않고 MAX_BODY + 1바이트를 흘려보낸다 — 읽으면서 세는 상한이 걸려야 한다.
    let url = serve_once(
        "HTTP/1.1 200 OK\r\nconnection: close\r\n\r\n".to_string(),
        MAX_BODY + 1,
    )
    .await;
    assert_eq!(
        get_bytes(&reqwest::Client::new(), &url).await,
        Err("응답이 너무 큼".to_string())
    );
}
// ---- 비교 시험: run 여럿과 파일 받기 ----

fn cmp_run_id(n: usize) -> String {
    format!("01HX{n:022}")
}

#[derive(Clone, Copy)]
struct CmpCfg {
    /// 만들기 응답의 `version`. None이면 키가 없다.
    create_version: Option<u64>,
    put_status: u16,
    /// run 번호(1부터)별 상태. 모자라면 마지막 값을 쓴다.
    statuses: &'static [&'static str],
    same_run_id: bool,
    /// 둘째 run의 id는 첫째와 대소문자만 다르다.
    case_only_run_id: bool,
    /// 이 번호(1부터)의 run이 기준인 `compare.csv`는 404.
    csv_404_for: Option<usize>,
    /// `compare.xlsx`의 본문. None이면 404.
    xlsx: Option<&'static [u8]>,
}

fn cmp_cfg() -> CmpCfg {
    CmpCfg {
        create_version: Some(1),
        put_status: 200,
        statuses: &["completed"],
        same_run_id: false,
        case_only_run_id: false,
        csv_404_for: None,
        xlsx: None,
    }
}

/// 시트 하나짜리 통합 문서. `CmpCfg`가 `Copy`라 `'static`으로 둔다.
fn one_sheet_xlsx() -> &'static [u8] {
    let mut wb = rust_xlsxwriter::Workbook::new();
    let ws = wb.add_worksheet();
    ws.set_name("Summary").unwrap();
    ws.write_string(0, 0, "metric").unwrap();
    Box::leak(wb.save_to_buffer().unwrap().into_boxed_slice())
}

async fn reply_bytes(s: &mut tokio::net::TcpStream, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = s.write_all(head.as_bytes()).await;
    let _ = s.write_all(body).await;
}

/// `compare.csv` 요청줄만, 받은 순서.
fn csv_lines(stub: &CmpStub) -> Vec<(String, String)> {
    stub.lines("GET /api/scenarios/")
        .into_iter()
        .filter(|(l, _)| l.contains("compare.csv"))
        .collect()
}

struct CmpStub {
    base: String,
    /// (요청줄, 본문), 받은 순서.
    log: Arc<std::sync::Mutex<Vec<(String, String)>>>,
}

impl CmpStub {
    fn lines(&self, prefix: &str) -> Vec<(String, String)> {
        self.log
            .lock()
            .unwrap()
            .iter()
            .filter(|(l, _)| l.starts_with(prefix))
            .cloned()
            .collect()
    }

    fn count(&self, prefix: &str) -> usize {
        self.lines(prefix).len()
    }
}

fn cmp_query<'a>(line: &'a str, key: &str) -> &'a str {
    let q = line.split_once('?').unwrap().1;
    let q = q.split(' ').next().unwrap();
    q.split('&')
        .find_map(|kv| kv.strip_prefix(&format!("{key}=")))
        .unwrap()
}

fn cmp_run_number(id: &str) -> usize {
    id.to_ascii_uppercase()
        .trim_start_matches("01HX")
        .parse()
        .unwrap()
}

async fn cmp_stub(c: CmpCfg) -> CmpStub {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let log = Arc::new(std::sync::Mutex::new(Vec::new()));
    let runs = Arc::new(AtomicUsize::new(0));
    let (lg, rn) = (log.clone(), runs.clone());
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            let (lg, rn) = (lg.clone(), rn.clone());
            tokio::spawn(async move {
                let Some((line, body)) = read_request_with_body(&mut s).await else {
                    return;
                };
                lg.lock().unwrap().push((line.clone(), body.clone()));
                if line.starts_with("GET /api/settings") {
                    reply(&mut s, settings_body("2000")).await;
                } else if line.starts_with("POST /api/runs/") && line.contains("/abort") {
                    reply(&mut s, "").await;
                } else if line.starts_with("POST /api/scenarios") {
                    let b = match c.create_version {
                        Some(v) => format!(r#"{{"id":"{SCENARIO_ID}","version":{v}}}"#),
                        None => format!(r#"{{"id":"{SCENARIO_ID}"}}"#),
                    };
                    reply(&mut s, &b).await;
                } else if line.starts_with("PUT /api/scenarios/") {
                    if c.put_status != 200 {
                        reply_status(&mut s, c.put_status).await;
                        return;
                    }
                    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
                    let next = v["version"].as_u64().unwrap() + 1;
                    let b = format!(r#"{{"id":"{SCENARIO_ID}","version":{next}}}"#);
                    reply(&mut s, &b).await;
                } else if line.starts_with("POST /api/runs") {
                    let n = rn.fetch_add(1, Ordering::SeqCst) + 1;
                    let mut id = cmp_run_id(if c.same_run_id || c.case_only_run_id {
                        1
                    } else {
                        n
                    });
                    if c.case_only_run_id && n >= 2 {
                        id = id.to_ascii_lowercase();
                    }
                    reply(&mut s, &format!(r#"{{"id":"{id}"}}"#)).await;
                } else if line.starts_with("GET /api/version") {
                    reply(&mut s, r#"{"version":"0.19.0"}"#).await;
                } else if line.starts_with("GET /api/pool/workers") {
                    reply(&mut s, r#"{"pool_mode":false,"workers":[]}"#).await;
                } else if line.contains("/runs/compare.xlsx") {
                    match c.xlsx {
                        Some(b) => reply_bytes(&mut s, b).await,
                        None => reply_status(&mut s, 404).await,
                    }
                } else if line.contains("/runs/compare-insights.csv") {
                    reply(&mut s, "kind\n").await;
                } else if line.contains("/runs/compare.csv") {
                    let base = cmp_run_number(cmp_query(&line, "baseline"));
                    if c.csv_404_for == Some(base) {
                        reply_status(&mut s, 404).await;
                    } else {
                        reply(&mut s, "metric\n").await;
                    }
                } else if line.starts_with("GET /api/runs/") && line.contains("/report") {
                    reply(&mut s, r#"{"summary":{"count":1},"steps":[]}"#).await;
                } else if line.starts_with("GET /api/runs/") {
                    let id = line.split(' ').nth(1).unwrap().rsplit('/').next().unwrap();
                    let n = cmp_run_number(id);
                    let status = c.statuses[(n - 1).min(c.statuses.len() - 1)];
                    reply(&mut s, &format!(r#"{{"status":"{status}"}}"#)).await;
                }
            });
        }
    });
    CmpStub {
        base: format!("http://{addr}"),
        log,
    }
}

fn only(id: &str) -> Bounds {
    Bounds {
        only: Some(id.to_string()),
        ..Bounds::default()
    }
}

async fn run_cmp(stub: &CmpStub, id: &str) -> handicap_verify::driver::SuiteResult {
    let target = Target::attach(&stub.base).await.unwrap();
    run_suite_with(&target, Suite::Full, false, &only(id))
        .await
        .unwrap()
}

fn failure_text(o: &CaseOutcome) -> &str {
    match o {
        CaseOutcome::ExecFailed(m) => m.as_str(),
        _ => "실행 실패가 아님",
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn compare_case_runs_each_run_and_fetches_per_base() {
    let stub = cmp_stub(cmp_cfg()).await;
    let r = run_cmp(&stub, "cmp_steps").await;
    assert_eq!(stub.count("POST /api/scenarios"), 1);
    assert_eq!(stub.count("PUT /api/scenarios/"), 1);
    assert_eq!(stub.count("POST /api/runs HTTP"), 2);
    let reports = stub
        .lines("GET /api/runs/")
        .iter()
        .filter(|(l, _)| l.contains("/report"))
        .count();
    assert_eq!(reports, 2);
    let csv = csv_lines(&stub);
    assert_eq!(csv.len(), 2);
    let ids = format!("{},{}", cmp_run_id(1), cmp_run_id(2));
    for (i, (l, _)) in csv.iter().enumerate() {
        assert_eq!(cmp_query(l, "run_ids"), ids);
        assert_eq!(cmp_query(l, "baseline"), cmp_run_id(i + 1));
    }
    let c = &r.cases[0];
    assert!(c.compare);
    let CaseOutcome::Compared(items) = &c.outcome else {
        panic!("Compared가 아님");
    };
    assert!(!items.is_empty());
    assert!(
        items
            .iter()
            .all(|i| i.section.as_deref() == Some("내보낸 파일"))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn compare_insights_csv_is_fetched_once() {
    let stub = cmp_stub(cmp_cfg()).await;
    run_cmp(&stub, "cmp_change").await;
    let lines: Vec<(String, String)> = stub
        .lines("GET /api/scenarios/")
        .into_iter()
        .filter(|(l, _)| l.contains("/runs/compare-insights.csv"))
        .collect();
    assert_eq!(lines.len(), 1, "{lines:?}");
    let ids = format!("{},{},{}", cmp_run_id(1), cmp_run_id(2), cmp_run_id(3));
    assert_eq!(cmp_query(&lines[0].0, "run_ids"), ids);
    assert_eq!(cmp_query(&lines[0].0, "baseline"), cmp_run_id(1));
}

#[tokio::test(flavor = "multi_thread")]
async fn put_carries_version_from_create() {
    let stub = cmp_stub(cmp_cfg()).await;
    run_cmp(&stub, "cmp_steps").await;
    let put = stub.lines("PUT /api/scenarios/");
    assert_eq!(put.len(), 1);
    let v: serde_json::Value = serde_json::from_str(&put[0].1).unwrap();
    assert_eq!(v["version"], 1);
    assert!(v["yaml"].as_str().unwrap().contains("/t/cmp_steps/c?"));
}

#[tokio::test(flavor = "multi_thread")]
async fn same_yaml_skips_put() {
    let stub = cmp_stub(cmp_cfg()).await;
    run_cmp(&stub, "cmp_change").await;
    assert_eq!(stub.count("PUT /api/scenarios/"), 0);
    assert_eq!(stub.count("POST /api/runs HTTP"), 3);
    assert_eq!(csv_lines(&stub).len(), 3);
    assert_eq!(stub.count("GET /api/scenarios/"), 7);
}

#[tokio::test(flavor = "multi_thread")]
async fn second_run_failed_is_exec_failure() {
    let stub = cmp_stub(CmpCfg {
        statuses: &["completed", "failed"],
        ..cmp_cfg()
    })
    .await;
    let r = run_cmp(&stub, "cmp_change").await;
    assert_eq!(failure_text(&r.cases[0].outcome), "run이 failed로 끝남");
    assert_eq!(stub.count("POST /api/runs HTTP"), 2);
    assert_eq!(stub.count("GET /api/scenarios/"), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn put_failure_is_exec_failure() {
    let stub = cmp_stub(CmpCfg {
        put_status: 409,
        ..cmp_cfg()
    })
    .await;
    let r = run_cmp(&stub, "cmp_steps").await;
    assert!(
        failure_text(&r.cases[0].outcome).starts_with("시나리오 고치기 실패"),
        "{}",
        failure_text(&r.cases[0].outcome)
    );
    assert_eq!(stub.count("POST /api/runs HTTP"), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn compare_file_404_is_one_line() {
    let stub = cmp_stub(CmpCfg {
        csv_404_for: Some(2),
        ..cmp_cfg()
    })
    .await;
    let r = run_cmp(&stub, "cmp_steps").await;
    let CaseOutcome::Compared(items) = &r.cases[0].outcome else {
        panic!("Compared가 아님");
    };
    let lost_label = "비교 CSV(기준 run 2) · 파일을 읽지 못함";
    let lost: Vec<_> = items.iter().filter(|i| i.label == lost_label).collect();
    assert_eq!(lost.len(), 1);
    assert_eq!(lost[0].note.as_deref(), Some("HTTP 404"));
    assert!(
        !items
            .iter()
            .any(|i| i.label.starts_with("비교 CSV(기준 run 2)") && i.label != lost_label)
    );
    assert!(
        items
            .iter()
            .any(|i| i.label.starts_with("비교 CSV(기준 run 1)"))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn attached_compare_case_lists_run_ids() {
    let stub = cmp_stub(cmp_cfg()).await;
    let r = run_cmp(&stub, "cmp_steps").await;
    let c = &r.cases[0];
    assert_eq!(c.run_ids, [cmp_run_id(1), cmp_run_id(2)]);
    assert!(c.run_id.is_none() && !c.has_setup);
}

#[tokio::test(flavor = "multi_thread")]
async fn compare_case_keeps_no_log() {
    let stub = cmp_stub(cmp_cfg()).await;
    let target = Target::attach(&stub.base).await.unwrap();
    let r = run_suite_with(&target, Suite::Full, true, &only("cmp_setup"))
        .await
        .unwrap();
    let c = &r.cases[0];
    assert!(c.log.is_none() && !c.has_setup && c.tag_summary.is_none());
    assert!(c.step_new_conn.is_empty() && c.reports.is_empty());
    assert_eq!((c.new_conn_requests, c.endings), (0, [0; 4]));
}

#[tokio::test(flavor = "multi_thread")]
async fn failed_compare_case_lists_created_run_ids() {
    let stub = cmp_stub(CmpCfg {
        statuses: &["completed", "failed"],
        ..cmp_cfg()
    })
    .await;
    let r = run_cmp(&stub, "cmp_steps").await;
    let c = &r.cases[0];
    assert_eq!(c.run_ids, [cmp_run_id(1), cmp_run_id(2)]);
    assert!(c.run_id.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn spawned_like_target_hides_run_ids() {
    let stub = cmp_stub(cmp_cfg()).await;
    let mut target = Target::attach(&stub.base).await.unwrap();
    target.attached = false;
    let r = run_suite_with(&target, Suite::Full, false, &only("cmp_steps"))
        .await
        .unwrap();
    assert!(r.cases[0].run_ids.is_empty());
    assert!(r.cases[0].run_id.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn same_run_id_twice_is_exec_failure() {
    let stub = cmp_stub(CmpCfg {
        same_run_id: true,
        ..cmp_cfg()
    })
    .await;
    let target = Target::attach(&stub.base).await.unwrap();
    let r = run_suite_with(&target, Suite::Full, false, &only("cmp_change"))
        .await
        .unwrap();
    let c = &r.cases[0];
    assert_eq!(
        failure_text(&c.outcome),
        "대상이 같은 run id를 두 번 돌려줌"
    );
    assert_eq!(stub.count("POST /api/runs HTTP"), 2);
    assert_eq!(stub.count("PUT /api/scenarios/"), 0);
    assert_eq!(stub.count("GET /api/scenarios/"), 0);
    assert_eq!(
        stub.count("GET /api/runs/01HX0000000000000000000001/report"),
        0
    );
    assert_eq!(c.run_ids, [cmp_run_id(1)]);
    assert!(c.run_id.is_none());
    assert!(target.in_flight().unaccounted());
}

#[tokio::test(flavor = "multi_thread")]
async fn case_only_run_id_twice_is_exec_failure() {
    let stub = cmp_stub(CmpCfg {
        case_only_run_id: true,
        ..cmp_cfg()
    })
    .await;
    let target = Target::attach(&stub.base).await.unwrap();
    let r = run_suite_with(&target, Suite::Full, false, &only("cmp_change"))
        .await
        .unwrap();
    let c = &r.cases[0];
    assert_eq!(
        failure_text(&c.outcome),
        "대상이 같은 run id를 두 번 돌려줌"
    );
    assert_eq!(stub.count("POST /api/runs HTTP"), 2);
    assert_eq!(c.run_ids, [cmp_run_id(1)]);
    assert!(target.in_flight().unaccounted());
}

#[tokio::test(flavor = "multi_thread")]
async fn missing_version_fails_only_when_put_needed() {
    let no_version = CmpCfg {
        create_version: None,
        ..cmp_cfg()
    };
    let stub = cmp_stub(no_version).await;
    let r = run_cmp(&stub, "cmp_change").await;
    assert!(matches!(&r.cases[0].outcome, CaseOutcome::Compared(_)));
    assert_eq!(stub.count("PUT /api/scenarios/"), 0);

    let stub = cmp_stub(no_version).await;
    let r = run_cmp(&stub, "cmp_steps").await;
    assert_eq!(
        failure_text(&r.cases[0].outcome),
        "시나리오 응답에 version이 없음"
    );
    assert_eq!(stub.count("PUT /api/scenarios/"), 0);
    assert_eq!(stub.count("POST /api/runs HTTP"), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn dump_exports_keeps_compare_checks() {
    let stub = cmp_stub(cmp_cfg()).await;
    let target = Target::attach(&stub.base).await.unwrap();
    let bounds = Bounds {
        dump_exports: true,
        only: Some("cmp_steps".to_string()),
        ..Bounds::default()
    };
    let r = run_suite_with(&target, Suite::Full, false, &bounds)
        .await
        .unwrap();
    let checks = &r.cases[0].export_checks;
    assert!(!checks.is_empty());
    assert!(
        checks
            .iter()
            .all(|c| c.file.starts_with("비교 CSV(기준 run "))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn compare_case_fetches_xlsx_per_base() {
    let stub = cmp_stub(CmpCfg {
        xlsx: Some(one_sheet_xlsx()),
        ..cmp_cfg()
    })
    .await;
    let r = run_cmp(&stub, "cmp_steps").await;
    assert!(matches!(&r.cases[0].outcome, CaseOutcome::Compared(_)));
    let files: Vec<String> = stub
        .lines("GET /api/scenarios/")
        .into_iter()
        .map(|(l, _)| l)
        .filter(|l| l.contains("/runs/compare."))
        .collect();
    assert_eq!(files.len(), 4, "{files:?}");
    for (i, pair) in files.chunks(2).enumerate() {
        let (csv, xlsx) = (&pair[0], &pair[1]);
        assert!(csv.contains("/runs/compare.csv?"), "{csv}");
        assert!(xlsx.contains("/runs/compare.xlsx?"), "{xlsx}");
        assert_eq!(cmp_query(xlsx, "run_ids"), cmp_query(csv, "run_ids"));
        assert_eq!(cmp_query(xlsx, "baseline"), cmp_query(csv, "baseline"));
        assert_eq!(cmp_query(xlsx, "baseline"), cmp_run_id(i + 1));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn compare_xlsx_404_is_one_line() {
    let stub = cmp_stub(cmp_cfg()).await;
    let r = run_cmp(&stub, "cmp_steps").await;
    let CaseOutcome::Compared(items) = &r.cases[0].outcome else {
        panic!("Compared가 아님");
    };
    for n in 1..=2 {
        let lost_label = format!("비교 XLSX(기준 run {n}) · 파일을 읽지 못함");
        let lost: Vec<_> = items.iter().filter(|i| i.label == lost_label).collect();
        assert_eq!(lost.len(), 1, "{lost_label}");
        assert_eq!(lost[0].note.as_deref(), Some("HTTP 404"));
        assert_eq!(lost[0].verdict, handicap_verify::compare::Verdict::Mismatch);
        assert!(
            !items
                .iter()
                .any(|i| i.label.starts_with(&format!("비교 XLSX(기준 run {n})"))
                    && i.label != lost_label)
        );
        let csv_labels: Vec<&str> = items
            .iter()
            .map(|i| i.label.as_str())
            .filter(|l| l.starts_with(&format!("비교 CSV(기준 run {n})")))
            .collect();
        let want: Vec<String> = ["요약 지표의 run별 값", "요약 지표의 변화율"]
            .iter()
            .map(|name| format!("비교 CSV(기준 run {n}) · {name}"))
            .collect();
        assert_eq!(csv_labels, want, "기준 run {n}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn second_run_failed_fetches_no_xlsx() {
    let stub = cmp_stub(CmpCfg {
        statuses: &["completed", "failed"],
        xlsx: Some(one_sheet_xlsx()),
        ..cmp_cfg()
    })
    .await;
    let r = run_cmp(&stub, "cmp_change").await;
    assert_eq!(failure_text(&r.cases[0].outcome), "run이 failed로 끝남");
    let xlsx = stub
        .lines("GET /api/scenarios/")
        .iter()
        .filter(|(l, _)| l.contains("compare.xlsx"))
        .count();
    assert_eq!(xlsx, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn dump_exports_keeps_xlsx_checks() {
    let stub = cmp_stub(CmpCfg {
        xlsx: Some(one_sheet_xlsx()),
        ..cmp_cfg()
    })
    .await;
    let target = Target::attach(&stub.base).await.unwrap();
    let bounds = Bounds {
        dump_exports: true,
        only: Some("cmp_steps".to_string()),
        ..Bounds::default()
    };
    let r = run_suite_with(&target, Suite::Full, false, &bounds)
        .await
        .unwrap();
    let checks = &r.cases[0].export_checks;
    assert!(
        checks
            .iter()
            .any(|c| c.file.starts_with("비교 XLSX(기준 run "))
    );
}

// ---- 도구 견주기 판(`bounds.tools`)의 차례·멈춤 ----

#[cfg(unix)]
mod tools_suite {
    use super::*;
    use handicap_verify::cases::{CaseSpec, suite};
    use handicap_verify::driver::{
        CaseResult, SETTING_DIRTY_REASON, TOOL_HALTED, ToolEnv, ToolPlan, handicap_gate, run_group,
        run_suite_with_runner,
    };
    use handicap_verify::server::TruthServer;
    use handicap_verify::tools::ToolKind;
    use handicap_verify::tools_proc::ScratchDir;
    use handicap_verify::tools_run::{NOT_FOUND, RunState, ToolBin, ToolRun, UNSETTLED};
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    /// 한 번 돌 때마다 표시 파일에 한 줄을 덧붙이고 종료 코드 1로 끝나는 가짜 k6.
    fn fake_k6(dir: &Path, marker: &Path) -> ToolBin {
        let path = dir.join("fake-k6.sh");
        std::fs::write(
            &path,
            format!("#!/bin/sh\necho ran >> '{}'\nexit 1\n", marker.display()),
        )
        .unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        ToolBin {
            kind: ToolKind::K6,
            path,
            version: "9.9.9".to_string(),
        }
    }

    fn tools_bounds(plan: ToolPlan) -> Bounds {
        Bounds {
            tools: Some(vec![(ToolKind::K6, plan)]),
            ..Bounds::default()
        }
    }

    fn marker_lines(marker: &Path) -> usize {
        std::fs::read_to_string(marker)
            .map(|t| t.lines().count())
            .unwrap_or(0)
    }

    fn state_of(c: &CaseResult, kind: ToolKind) -> &RunState {
        &c.tools
            .as_ref()
            .unwrap()
            .runs
            .iter()
            .find(|r| r.kind == kind)
            .unwrap()
            .state
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn handicap_halt_stops_k6_after_it_and_every_later_case() {
        let stub = run_stub(0, "running", false).await;
        let target = Target::attach(&stub.base).await.unwrap();
        let scratch = ScratchDir::create().unwrap();
        let marker = scratch.path().join("marker");
        let mut bounds = tools_bounds(ToolPlan::Use(fake_k6(scratch.path(), &marker)));
        bounds.run_limit = Some(Duration::from_secs(1));
        bounds.stop = Duration::from_secs(1);
        let r = run_suite_with(&target, Suite::Tools, false, &bounds)
            .await
            .unwrap();
        let first = &r.cases[0];
        assert_eq!(
            first.tools.as_ref().unwrap().order,
            [ToolKind::Handicap, ToolKind::K6]
        );
        assert!(
            matches!(&first.outcome, CaseOutcome::ExecFailed(m) if m == "run이 끝나지 않음"),
            "첫 시험 결과가 다름"
        );
        assert!(
            matches!(state_of(first, ToolKind::K6), RunState::Skipped(m) if m == TOOL_HALTED),
            "{:?}",
            state_of(first, ToolKind::K6)
        );
        for c in &r.cases[1..] {
            assert!(
                matches!(state_of(c, ToolKind::K6), RunState::Skipped(m) if m == TOOL_HALTED),
                "{}: {:?}",
                c.id,
                state_of(c, ToolKind::K6)
            );
            assert!(
                matches!(&c.outcome, CaseOutcome::ExecFailed(m) if m == HALTED_REASON),
                "{}: Handicap 돌리지 않음 사유가 HALTED_REASON이 아님",
                c.id
            );
            assert!(
                matches!(state_of(c, ToolKind::Handicap), RunState::Skipped(m) if m == HALTED_REASON),
                "{}: {:?}",
                c.id,
                state_of(c, ToolKind::Handicap)
            );
        }
        assert_eq!(marker_lines(&marker), 0, "멈춘 뒤에 k6가 돌았다");
        assert_eq!(stub.run_posts.load(Ordering::SeqCst), 1);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn front_k6_runs_before_handicap_halts() {
        let stub = run_stub(0, "running", false).await;
        let target = Target::attach(&stub.base).await.unwrap();
        let scratch = ScratchDir::create().unwrap();
        let marker = scratch.path().join("marker");
        let mut bounds = tools_bounds(ToolPlan::Use(fake_k6(scratch.path(), &marker)));
        bounds.run_limit = Some(Duration::from_secs(1));
        bounds.stop = Duration::from_secs(1);
        let ids: Vec<&str> = suite(Suite::Tools).iter().map(|s| s.id).collect();
        bounds.only = Some(ids[1].to_string());
        let r = run_suite_with(&target, Suite::Tools, false, &bounds)
            .await
            .unwrap();
        assert_eq!(r.cases.len(), 1);
        let c = &r.cases[0];
        assert_eq!(
            c.tools.as_ref().unwrap().order,
            [ToolKind::K6, ToolKind::Handicap]
        );
        assert_eq!(
            marker_lines(&marker),
            1,
            "k6가 Handicap보다 먼저 돌지 않았다"
        );
        assert!(
            matches!(state_of(c, ToolKind::K6), RunState::Failed(m) if m == "종료 코드 1"),
            "{:?}",
            state_of(c, ToolKind::K6)
        );
        assert!(
            matches!(&c.outcome, CaseOutcome::ExecFailed(m) if m == "run이 끝나지 않음"),
            "Handicap 결과가 다름"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn run_is_recorded_under_the_planned_kind() {
        let stub = run_stub_with(StubCfg {
            scenario_id: "../../api/x",
            ..cfg(0, "completed", true)
        })
        .await;
        let target = Target::attach(&stub.base).await.unwrap();
        let scratch = ScratchDir::create().unwrap();
        let marker = scratch.path().join("marker");
        let mut bin = fake_k6(scratch.path(), &marker);
        bin.kind = ToolKind::Handicap;
        let bounds = tools_bounds(ToolPlan::Use(bin));
        let r = run_suite_with(&target, Suite::Tools, false, &bounds)
            .await
            .unwrap();
        for c in &r.cases {
            let t = c.tools.as_ref().unwrap();
            assert_eq!(t.runs.len(), 2, "{}", c.id);
            assert!(
                matches!(state_of(c, ToolKind::K6), RunState::Failed(m) if m == "종료 코드 1"),
                "{}: {:?}",
                c.id,
                state_of(c, ToolKind::K6)
            );
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn tool_order_follows_position_before_only() {
        let stub = run_stub_with(StubCfg {
            scenario_id: "../../api/x",
            ..cfg(0, "completed", true)
        })
        .await;
        let target = Target::attach(&stub.base).await.unwrap();
        let scratch = ScratchDir::create().unwrap();
        let marker = scratch.path().join("marker");
        let bounds = tools_bounds(ToolPlan::Use(fake_k6(scratch.path(), &marker)));
        let r = run_suite_with(&target, Suite::Tools, false, &bounds)
            .await
            .unwrap();
        let ids: Vec<&str> = suite(Suite::Tools).iter().map(|s| s.id).collect();
        assert_eq!(r.cases.len(), ids.len());
        let both = [ToolKind::Handicap, ToolKind::K6];
        let swapped = [ToolKind::K6, ToolKind::Handicap];
        for (i, c) in r.cases.iter().enumerate() {
            let want = if i == 1 || i == 4 { swapped } else { both };
            assert_eq!(c.tools.as_ref().unwrap().order, want, "{}", c.id);
            assert_eq!(c.tools.as_ref().unwrap().runs.len(), 2, "{}", c.id);
        }
        assert_eq!(marker_lines(&marker), ids.len());
        assert_eq!(r.tools.len(), 1);
        assert_eq!(r.tools[0].kind, ToolKind::K6);
        assert_eq!(r.tools[0].version.as_deref(), Some("9.9.9"));
        assert_eq!(r.tools[0].skipped, None);

        let mut one = tools_bounds(ToolPlan::Use(fake_k6(scratch.path(), &marker)));
        one.only = Some(ids[1].to_string());
        let r = run_suite_with(&target, Suite::Tools, false, &one)
            .await
            .unwrap();
        assert_eq!(r.cases.len(), 1);
        assert_eq!(r.cases[0].tools.as_ref().unwrap().order, swapped);
    }

    fn jmeter_dummy_bin() -> ToolBin {
        ToolBin {
            kind: ToolKind::JMeter,
            path: std::path::PathBuf::from("/nonexistent/jmeter"),
            version: "5.6.3".to_string(),
        }
    }

    fn ran_without_load(kind: ToolKind) -> ToolRun {
        ToolRun {
            kind,
            state: RunState::Failed("종료 코드 1".to_string()),
            requests: 0,
            new_conn_requests: 0,
            wake: None,
            stalls: None,
            side: None,
            log: None,
            may_still_run: false,
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn three_tools_run_in_the_rotated_order() {
        use ToolKind::{Handicap, JMeter, K6};
        let stub = run_stub_with(StubCfg {
            scenario_id: "../../api/x",
            ..cfg(0, "completed", true)
        })
        .await;
        let target = Target::attach(&stub.base).await.unwrap();
        let ids: Vec<&str> = suite(Suite::Tools).iter().map(|s| s.id).collect();
        assert_eq!(ids, ["fixed", "errors", "slow_body", "arrival", "spread"]);

        let called = std::sync::Mutex::new(Vec::<(String, ToolKind)>::new());
        let runner = async |kind: ToolKind, _: &ToolBin, spec: &CaseSpec, _: &ToolEnv<'_>| {
            called.lock().unwrap().push((spec.id.to_string(), kind));
            ran_without_load(kind)
        };

        let all = Bounds {
            tools: Some(vec![
                (ToolKind::K6, ToolPlan::Use(dummy_bin())),
                (ToolKind::JMeter, ToolPlan::Use(jmeter_dummy_bin())),
            ]),
            ..Bounds::default()
        };
        let r = run_suite_with_runner(&target, Suite::Tools, false, &all, &runner)
            .await
            .unwrap();
        let want: [&[ToolKind]; 5] = [
            &[Handicap, K6, JMeter],
            &[K6, JMeter, Handicap],
            &[JMeter, Handicap, K6],
            &[Handicap, K6, JMeter],
            &[K6, JMeter, Handicap],
        ];
        let mut want_calls = Vec::new();
        for (i, c) in r.cases.iter().enumerate() {
            assert_eq!(c.tools.as_ref().unwrap().order, want[i], "{}", c.id);
            for k in want[i].iter().filter(|k| **k != Handicap) {
                want_calls.push((c.id.to_string(), *k));
            }
        }
        assert_eq!(*called.lock().unwrap(), want_calls);
        assert_eq!(r.tools.len(), 2);

        called.lock().unwrap().clear();
        let no_k6 = Bounds {
            tools: Some(vec![
                (ToolKind::K6, ToolPlan::Skip(NOT_FOUND)),
                (ToolKind::JMeter, ToolPlan::Use(jmeter_dummy_bin())),
            ]),
            ..Bounds::default()
        };
        let r = run_suite_with_runner(&target, Suite::Tools, false, &no_k6, &runner)
            .await
            .unwrap();
        let want: [&[ToolKind]; 5] = [
            &[Handicap, JMeter],
            &[JMeter, Handicap],
            &[JMeter, Handicap],
            &[Handicap, JMeter],
            &[JMeter, Handicap],
        ];
        for (i, c) in r.cases.iter().enumerate() {
            assert_eq!(c.tools.as_ref().unwrap().order, want[i], "{}", c.id);
        }
        assert_eq!(r.tools.len(), 2);
        assert_eq!(r.tools[0].kind, K6);
        assert_eq!(r.tools[0].skipped, Some(NOT_FOUND));
        assert_eq!(r.tools[1].kind, JMeter);
        assert_eq!(r.tools[1].version.as_deref(), Some("5.6.3"));
        assert_eq!(r.tools[1].skipped, None);
        assert!(called.lock().unwrap().iter().all(|(_, k)| *k == JMeter));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn skipped_k6_leaves_only_handicap_and_the_same_outcomes() {
        let stub = run_stub_with(StubCfg {
            scenario_id: "../../api/x",
            ..cfg(0, "completed", true)
        })
        .await;
        let target = Target::attach(&stub.base).await.unwrap();
        let plain = run_suite_with(&target, Suite::Tools, false, &Bounds::default())
            .await
            .unwrap();
        let bounds = tools_bounds(ToolPlan::Skip(NOT_FOUND));
        let r = run_suite_with(&target, Suite::Tools, false, &bounds)
            .await
            .unwrap();
        assert_eq!(r.cases.len(), plain.cases.len());
        for (c, p) in r.cases.iter().zip(&plain.cases) {
            let t = c.tools.as_ref().unwrap();
            assert_eq!(t.order, [ToolKind::Handicap], "{}", c.id);
            assert_eq!(t.runs.len(), 1, "{}", c.id);
            assert_eq!(c.id, p.id);
            assert_eq!(
                failure_text(&c.outcome),
                failure_text(&p.outcome),
                "{}",
                c.id
            );
        }
        assert!(plain.cases.iter().all(|c| c.tools.is_none()));
        assert!(plain.tools.is_empty());
        assert_eq!(r.tools.len(), 1);
        assert_eq!(r.tools[0].skipped, Some(NOT_FOUND));
    }

    // ---- 도구 때문에 멈추는 길(R15): 부하가 아직 돌 수 있는 도구 실행 뒤에는 아무것도 돌리지 않는다 ----

    #[test]
    fn handicap_gate_table() {
        assert_eq!(handicap_gate(true, false, false, false), Some(TOOL_HALTED));
        assert_eq!(handicap_gate(true, false, true, true), Some(TOOL_HALTED));
        assert_eq!(handicap_gate(true, true, false, false), Some(HALTED_REASON));
        assert_eq!(handicap_gate(false, true, true, true), Some(HALTED_REASON));
        assert_eq!(
            handicap_gate(false, false, true, false),
            Some(NOT_REACHED_REASON)
        );
        assert_eq!(
            handicap_gate(false, false, true, true),
            Some(NOT_REACHED_REASON)
        );
        assert_eq!(
            handicap_gate(false, false, false, true),
            Some(SETTING_DIRTY_REASON)
        );
        assert_eq!(handicap_gate(false, false, false, false), None);
    }

    /// 부하가 아직 돌고 있을 수 있는 도구 실행(시간을 넘긴 정답 기록 등).
    fn unsettled_run(kind: ToolKind) -> ToolRun {
        ToolRun {
            kind,
            state: RunState::Failed(UNSETTLED.to_string()),
            requests: 0,
            new_conn_requests: 0,
            wake: None,
            stalls: None,
            side: None,
            log: None,
            may_still_run: true,
        }
    }

    fn dummy_bin() -> ToolBin {
        ToolBin {
            kind: ToolKind::K6,
            path: std::path::PathBuf::from("/nonexistent/k6"),
            version: "9.9.9".to_string(),
        }
    }

    #[tokio::test]
    async fn run_group_stops_after_a_run_that_may_still_be_running() {
        let server = TruthServer::start().await.unwrap();
        let scratch = ScratchDir::create().unwrap();
        let env = ToolEnv {
            server: &server,
            scratch: &scratch,
            os: "macos",
            keep_records: false,
        };
        let spec = suite(Suite::Tools).into_iter().next().unwrap();
        let bin = dummy_bin();
        let bins = [(ToolKind::K6, &bin)];
        let calls = AtomicUsize::new(0);
        let runner = async |kind: ToolKind, _: &ToolBin, _: &CaseSpec, _: &ToolEnv<'_>| {
            calls.fetch_add(1, Ordering::SeqCst);
            unsettled_run(kind)
        };
        let mut tool_halted = false;
        let mut first = Vec::new();
        run_group(&bins, &spec, &env, &mut tool_halted, &mut first, &runner).await;
        assert!(
            tool_halted,
            "부하가 돌 수 있는 실행 뒤에 멈춤이 켜지지 않음"
        );
        assert_eq!(first.len(), 1);
        assert!(first[0].may_still_run);

        let mut next = Vec::new();
        run_group(&bins, &spec, &env, &mut tool_halted, &mut next, &runner).await;
        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "멈춘 뒤에 도구를 또 불렀다"
        );
        assert_eq!(next.len(), 1);
        assert!(
            matches!(&next[0].state, RunState::Skipped(m) if m == TOOL_HALTED),
            "{:?}",
            next[0].state
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn tool_that_may_still_run_stops_handicap_and_every_later_case() {
        let stub = run_stub(0, "completed", true).await;
        let target = Target::attach(&stub.base).await.unwrap();
        let bounds = tools_bounds(ToolPlan::Use(dummy_bin()));
        let ids: Vec<&str> = suite(Suite::Tools).iter().map(|s| s.id).collect();
        let calls = AtomicUsize::new(0);
        let runner = async |kind: ToolKind, _: &ToolBin, _: &CaseSpec, _: &ToolEnv<'_>| {
            calls.fetch_add(1, Ordering::SeqCst);
            unsettled_run(kind)
        };

        // 앞 차례(k6 → Handicap)인 시험 하나: k6 뒤의 Handicap은 run을 만들지 않는다.
        let mut front = tools_bounds(ToolPlan::Use(dummy_bin()));
        front.only = Some(ids[1].to_string());
        let r = run_suite_with_runner(&target, Suite::Tools, false, &front, &runner)
            .await
            .unwrap();
        assert_eq!(r.cases.len(), 1);
        let c = &r.cases[0];
        assert_eq!(
            c.tools.as_ref().unwrap().order,
            [ToolKind::K6, ToolKind::Handicap]
        );
        assert!(
            matches!(&c.outcome, CaseOutcome::ExecFailed(m) if m == TOOL_HALTED),
            "{}: {:?}",
            c.id,
            failure_text(&c.outcome)
        );
        assert!(
            matches!(state_of(c, ToolKind::Handicap), RunState::Skipped(m) if m == TOOL_HALTED),
            "{:?}",
            state_of(c, ToolKind::Handicap)
        );
        assert!(
            matches!(state_of(c, ToolKind::K6), RunState::Failed(m) if m == UNSETTLED),
            "{:?}",
            state_of(c, ToolKind::K6)
        );
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(
            stub.run_posts.load(Ordering::SeqCst),
            0,
            "Handicap run을 만들었다"
        );

        // 판 전체: 첫 시험(Handicap → k6)의 k6 뒤로는 어느 시험도 돌지 않는다.
        calls.store(0, Ordering::SeqCst);
        let r = run_suite_with_runner(&target, Suite::Tools, false, &bounds, &runner)
            .await
            .unwrap();
        assert_eq!(r.cases.len(), ids.len());
        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "멈춘 뒤에 도구를 또 불렀다"
        );
        assert_eq!(
            stub.run_posts.load(Ordering::SeqCst),
            1,
            "멈춘 뒤에 run을 만들었다"
        );
        for c in &r.cases[1..] {
            assert!(
                matches!(&c.outcome, CaseOutcome::ExecFailed(m) if m == TOOL_HALTED),
                "{}: {:?}",
                c.id,
                failure_text(&c.outcome)
            );
            for kind in [ToolKind::Handicap, ToolKind::K6] {
                assert!(
                    matches!(state_of(c, kind), RunState::Skipped(m) if m == TOOL_HALTED),
                    "{} {kind:?}: {:?}",
                    c.id,
                    state_of(c, kind)
                );
            }
        }
        for c in &r.cases {
            assert!(
                !matches!(&c.outcome, CaseOutcome::ExecFailed(m) if m == HALTED_REASON),
                "{}: Handicap 쪽 멈춤 사유가 나옴",
                c.id
            );
        }
    }
}
