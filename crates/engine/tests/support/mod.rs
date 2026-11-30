#![allow(dead_code)]
//! 응답 시간을 단계별로 늦추는 손수 만든 HTTP/1.1 시험 서버(연결 유지, 연결마다 태스크).

use std::net::SocketAddr;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// 요청 머리를 `\r\n\r\n`까지 읽는다. 연결이 닫히면 `false`.
async fn read_request_head(sock: &mut TcpStream, buf: &mut Vec<u8>) -> bool {
    loop {
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            buf.drain(..pos + 4);
            return true;
        }
        let mut chunk = [0u8; 1024];
        match sock.read(&mut chunk).await {
            Ok(0) | Err(_) => return false,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
}

/// 머리는 `head_delay` 뒤에 보내고, 본문(`body_bytes`)은 4조각으로 나눠, 조각마다 `body_spread / 4`를 쉬고 보내 `body_spread` 전체가 걸리게 한다.
/// 요청 본문은 읽지 않는다(본문 없는 요청 전용).
pub async fn spawn_slow_body(
    head_delay: Duration,
    body_bytes: usize,
    body_spread: Duration,
) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                return;
            };
            tokio::spawn(async move {
                let mut buf = Vec::new();
                while read_request_head(&mut sock, &mut buf).await {
                    tokio::time::sleep(head_delay).await;
                    let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {body_bytes}\r\n\r\n");
                    if sock.write_all(head.as_bytes()).await.is_err() || sock.flush().await.is_err()
                    {
                        return;
                    }
                    if body_bytes == 0 {
                        continue;
                    }
                    let piece = body_bytes.div_ceil(4);
                    let mut left = body_bytes;
                    for _ in 0..4 {
                        tokio::time::sleep(body_spread / 4).await;
                        let n = piece.min(left);
                        if n > 0 {
                            if sock.write_all(&vec![b'x'; n]).await.is_err()
                                || sock.flush().await.is_err()
                            {
                                return;
                            }
                            left -= n;
                        }
                    }
                }
            });
        }
    });
    addr
}

/// `spawn_cut_body`가 본문 절반을 쓴 뒤 소켓을 닫기까지 쉬는 시간.
pub const CUT_BODY_PAUSE: Duration = Duration::from_millis(100);

/// 머리와 `Content-Length: {body_bytes}`를 보내고 본문의 절반만 쓴 뒤 `CUT_BODY_PAUSE`(100ms) 뒤에 소켓을 닫는다.
pub async fn spawn_cut_body(body_bytes: usize) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                return;
            };
            tokio::spawn(async move {
                let mut buf = Vec::new();
                if !read_request_head(&mut sock, &mut buf).await {
                    return;
                }
                let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {body_bytes}\r\n\r\n");
                let _ = sock.write_all(head.as_bytes()).await;
                let _ = sock.write_all(&vec![b'x'; body_bytes / 2]).await;
                let _ = sock.flush().await;
                tokio::time::sleep(CUT_BODY_PAUSE).await;
                let _ = sock.shutdown().await;
            });
        }
    });
    addr
}
