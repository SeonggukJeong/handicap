use std::time::Duration;

use handicap_verify::driver::{Target, WaitOutcome, parse_version, rest_error_text, wait_run};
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
