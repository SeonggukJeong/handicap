#![allow(dead_code)]
//! 응답 시간을 단계별로 늦추는 손수 만든 HTTP/1.1 시험 서버(연결 유지, 연결마다 태스크).

use std::collections::{BTreeMap, BTreeSet};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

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

/// 시험 서버가 받은 요청 하나.
#[derive(Debug, Clone)]
pub struct Seen {
    /// 연결 번호(받은 순서).
    pub conn: u32,
    pub path: String,
    /// `Cookie` 머리의 `sid=` 값.
    pub sid: Option<String>,
    pub at: Instant,
}

#[derive(Default)]
struct ConnLog {
    seen: Vec<Seen>,
    closed: BTreeMap<u32, Instant>,
    logins: u32,
    hung: bool,
    accepted: usize,
    inflight: usize,
    peak_inflight: usize,
}

/// 연결마다 받은 요청과 닫힌 때를 적는 HTTP/1.1 시험 서버.
pub struct ConnServer {
    pub addr: SocketAddr,
    log: Arc<Mutex<ConnLog>>,
}

impl ConnServer {
    pub fn seen(&self) -> Vec<Seen> {
        self.log.lock().unwrap().seen.clone()
    }

    /// 요청을 하나라도 받은 연결 수.
    pub fn conns(&self) -> usize {
        let log = self.log.lock().unwrap();
        log.seen
            .iter()
            .map(|s| s.conn)
            .collect::<BTreeSet<_>>()
            .len()
    }

    /// 받아들인 연결 수(요청이 없는 연결도 센다).
    pub fn accepted(&self) -> usize {
        self.log.lock().unwrap().accepted
    }

    /// 머리를 읽은 뒤 답을 다 쓰기 전인 요청의 최대 동시 수.
    pub fn peak_inflight(&self) -> usize {
        self.log.lock().unwrap().peak_inflight
    }

    /// `at`까지 요청을 받았고 그때까지 닫히지 않은 연결 수.
    pub fn open_at(&self, at: Instant) -> usize {
        let log = self.log.lock().unwrap();
        log.seen
            .iter()
            .filter(|s| s.at <= at && log.closed.get(&s.conn).is_none_or(|closed| *closed > at))
            .map(|s| s.conn)
            .collect::<BTreeSet<_>>()
            .len()
    }

    /// 상대가 연결 `conn`을 닫은 것을 본 때.
    pub fn closed_at(&self, conn: u32) -> Option<Instant> {
        self.log.lock().unwrap().closed.get(&conn).copied()
    }
}

/// `spawn_conn_server`의 첫 `/hang`이 답하기까지 걸리는 시간.
pub const HANG: Duration = Duration::from_secs(3);

/// `spawn_conn_server`의 `/late/<vu>`가 답하기까지 걸리는 시간.
pub const LATE: Duration = Duration::from_millis(700);

/// 요청 머리 하나를 읽어 (경로, `sid` 쿠키)를 돌려준다. 연결이 닫히면 `None`.
async fn read_path_and_sid(
    sock: &mut TcpStream,
    buf: &mut Vec<u8>,
) -> Option<(String, Option<String>)> {
    loop {
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&buf[..pos]).into_owned();
            buf.drain(..pos + 4);
            let mut lines = head.split("\r\n");
            let path = lines.next()?.split(' ').nth(1)?.to_string();
            let sid = lines
                .filter_map(|line| line.split_once(':'))
                .filter(|(name, _)| name.eq_ignore_ascii_case("cookie"))
                .flat_map(|(_, value)| value.split(';'))
                .find_map(|pair| pair.trim().strip_prefix("sid=").map(str::to_string));
            return Some((path, sid));
        }
        let mut chunk = [0u8; 1024];
        match sock.read(&mut chunk).await {
            Ok(0) | Err(_) => return None,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
}

/// `/hang`과 `/late/<vu>`가 아닌 응답은 `delay` 뒤에 한다.
/// - `/login/<vu>`: `302` → `/home/<vu>`, `Set-Cookie: sid=s<vu>-<n>`(`n` = 서버 전체의 로그인 번호).
/// - `/hang`: 서버가 받은 첫 것만 [`HANG`] 뒤에 답하고, 그다음부터는 바로 답한다.
/// - `/late/<vu>`: [`LATE`] 뒤에 `200`, `Set-Cookie: sid=late-<vu>`.
/// - 그 밖: `200`, 본문 `ok`.
pub async fn spawn_conn_server(delay: Duration) -> ConnServer {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let log = Arc::new(Mutex::new(ConnLog::default()));
    let server_log = log.clone();
    tokio::spawn(async move {
        let mut conn = 0u32;
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                return;
            };
            let log = server_log.clone();
            log.lock().unwrap().accepted += 1;
            let this = conn;
            conn += 1;
            tokio::spawn(async move {
                let mut buf = Vec::new();
                while let Some((path, sid)) = read_path_and_sid(&mut sock, &mut buf).await {
                    let (wait, response) = {
                        let mut log = log.lock().unwrap();
                        log.inflight += 1;
                        log.peak_inflight = log.peak_inflight.max(log.inflight);
                        log.seen.push(Seen {
                            conn: this,
                            path: path.clone(),
                            sid,
                            at: Instant::now(),
                        });
                        let ok = "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok".to_string();
                        if let Some(vu) = path.strip_prefix("/login/") {
                            log.logins += 1;
                            let n = log.logins;
                            let redirect = format!(
                                "HTTP/1.1 302 Found\r\nLocation: /home/{vu}\r\nSet-Cookie: sid=s{vu}-{n}; Path=/\r\nContent-Length: 0\r\n\r\n"
                            );
                            (delay, redirect)
                        } else if let Some(vu) = path.strip_prefix("/late/") {
                            let late = format!(
                                "HTTP/1.1 200 OK\r\nSet-Cookie: sid=late-{vu}; Path=/\r\nContent-Length: 2\r\n\r\nok"
                            );
                            (LATE, late)
                        } else if path == "/hang" {
                            let first = !std::mem::replace(&mut log.hung, true);
                            (if first { HANG } else { Duration::ZERO }, ok)
                        } else {
                            (delay, ok)
                        }
                    };
                    tokio::time::sleep(wait).await;
                    let written = sock.write_all(response.as_bytes()).await;
                    log.lock().unwrap().inflight -= 1;
                    if written.is_err() {
                        break;
                    }
                }
                log.lock().unwrap().closed.insert(this, Instant::now());
            });
        }
    });
    ConnServer { addr, log }
}
