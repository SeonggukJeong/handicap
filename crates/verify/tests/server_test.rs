use std::sync::Arc;
use std::time::Duration;

use handicap_verify::record::{CaseLog, Ending};
use handicap_verify::server::{Behavior, BehaviorFn, TruthServer};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

fn behavior() -> Behavior {
    Behavior {
        head_delay: Duration::ZERO,
        status: 200,
        body_bytes: 0,
        body_spread: Duration::ZERO,
        close: false,
    }
}

fn fixed(b: Behavior) -> BehaviorFn {
    Arc::new(move |_| b.clone())
}

async fn read_response(stream: &mut TcpStream) -> (String, Vec<u8>) {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 8192];
    let head_end = loop {
        if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break p + 4;
        }
        let n = stream.read(&mut tmp).await.unwrap();
        assert!(n > 0, "응답 머리를 다 받기 전에 연결이 닫혔다");
        buf.extend_from_slice(&tmp[..n]);
    };
    let head = String::from_utf8(buf[..head_end].to_vec()).unwrap();
    let len: usize = head
        .lines()
        .find_map(|l| l.strip_prefix("Content-Length: "))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    let mut body = buf[head_end..].to_vec();
    while body.len() < len {
        let n = stream.read(&mut tmp).await.unwrap();
        assert!(n > 0, "응답 본문을 다 받기 전에 연결이 닫혔다");
        body.extend_from_slice(&tmp[..n]);
    }
    (head, body)
}

async fn get(stream: &mut TcpStream, path: &str) -> (u16, Vec<u8>) {
    let req = format!("GET {path} HTTP/1.1\r\nHost: x\r\n\r\n");
    stream.write_all(req.as_bytes()).await.unwrap();
    let (head, body) = read_response(stream).await;
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    (status, body)
}

async fn take_when_nonempty(server: &TruthServer, case: &str, within: Duration) -> CaseLog {
    let deadline = tokio::time::Instant::now() + within;
    loop {
        let log = server.take(case);
        if !log.records.is_empty() || tokio::time::Instant::now() >= deadline {
            return log;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn seq_drives_behavior() {
    let server = TruthServer::start().await.unwrap();
    server.register(
        "seq",
        Arc::new(|seq| Behavior {
            status: if seq % 2 == 0 { 200 } else { 500 },
            ..behavior()
        }),
    );
    let mut s = TcpStream::connect(server.addr()).await.unwrap();
    let mut statuses = Vec::new();
    for _ in 0..4 {
        statuses.push(get(&mut s, "/t/seq").await.0);
    }
    assert_eq!(statuses, [200, 500, 200, 500]);
    let log = server.take("seq");
    assert_eq!(log.records.len(), 4);
    let seqs: Vec<u64> = log.records.iter().map(|r| r.seq).collect();
    assert_eq!(seqs, [0, 1, 2, 3]);
    assert!(log.records.iter().all(|r| r.ending == Ending::Responded));
}

#[tokio::test]
async fn first_on_conn_flag() {
    let server = TruthServer::start().await.unwrap();
    server.register("f", fixed(behavior()));
    let mut a = TcpStream::connect(server.addr()).await.unwrap();
    for _ in 0..3 {
        get(&mut a, "/t/f").await;
    }
    let mut b = TcpStream::connect(server.addr()).await.unwrap();
    get(&mut b, "/t/f").await;
    let log = server.take("f");
    assert_eq!(log.records.len(), 4);
    assert_eq!(log.records.iter().filter(|r| r.first_on_conn).count(), 2);
}

#[tokio::test]
async fn head_delay_is_measured_not_nominal() {
    let server = TruthServer::start().await.unwrap();
    server.register(
        "d",
        fixed(Behavior {
            head_delay: Duration::from_millis(30),
            ..behavior()
        }),
    );
    let mut s = TcpStream::connect(server.addr()).await.unwrap();
    get(&mut s, "/t/d").await;
    let log = server.take("d");
    assert_eq!(log.records.len(), 1);
    assert!(log.records[0].head_us().unwrap() >= 30_000);
}

#[tokio::test]
async fn closed_before_response() {
    let server = TruthServer::start().await.unwrap();
    server.register(
        "c",
        fixed(Behavior {
            head_delay: Duration::from_secs(3),
            ..behavior()
        }),
    );
    let mut s = TcpStream::connect(server.addr()).await.unwrap();
    s.write_all(b"GET /t/c HTTP/1.1\r\nHost: x\r\n\r\n")
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    drop(s);
    let log = take_when_nonempty(&server, "c", Duration::from_millis(500)).await;
    assert_eq!(log.records.len(), 1);
    let r = &log.records[0];
    assert_eq!(r.ending, Ending::ClosedBeforeResponse);
    assert_eq!(r.status, 0);
    assert!(r.t_head.is_none());
}

#[tokio::test]
async fn idle_close_leaves_no_record() {
    let server = TruthServer::start().await.unwrap();
    server.register("i", fixed(behavior()));
    let mut s = TcpStream::connect(server.addr()).await.unwrap();
    get(&mut s, "/t/i").await;
    drop(s);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(server.take("i").records.len(), 1);
}

#[tokio::test]
async fn bytes_during_hold_is_out_of_protocol() {
    let server = TruthServer::start().await.unwrap();
    server.register(
        "b",
        fixed(Behavior {
            head_delay: Duration::from_millis(500),
            ..behavior()
        }),
    );
    let mut s = TcpStream::connect(server.addr()).await.unwrap();
    s.write_all(b"GET /t/b HTTP/1.1\r\nHost: x\r\n\r\n")
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;
    s.write_all(b"GET /t/b HTTP/1.1\r\nHost: x\r\n\r\n")
        .await
        .unwrap();
    let log = take_when_nonempty(&server, "b", Duration::from_secs(2)).await;
    assert_eq!(log.records.len(), 1);
    assert_eq!(log.records[0].ending, Ending::OutOfProtocol);
}

#[tokio::test]
async fn chunked_request_is_out_of_protocol() {
    let server = TruthServer::start().await.unwrap();
    server.register("k", fixed(behavior()));
    let mut s = TcpStream::connect(server.addr()).await.unwrap();
    s.write_all(b"POST /t/k HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n")
        .await
        .unwrap();
    let log = take_when_nonempty(&server, "k", Duration::from_secs(2)).await;
    assert_eq!(log.records.len(), 1);
    assert_eq!(log.records[0].ending, Ending::OutOfProtocol);
}

#[tokio::test]
async fn slow_body_times() {
    let server = TruthServer::start().await.unwrap();
    server.register(
        "s",
        fixed(Behavior {
            body_bytes: 65536,
            body_spread: Duration::from_millis(160),
            ..behavior()
        }),
    );
    let mut s = TcpStream::connect(server.addr()).await.unwrap();
    let (status, body) = get(&mut s, "/t/s").await;
    assert_eq!(status, 200);
    assert_eq!(body.len(), 65536);
    let log = server.take("s");
    assert_eq!(log.records.len(), 1);
    assert!(log.records[0].body_us().unwrap() >= 150_000);
}

#[tokio::test]
async fn cap_stops_recording() {
    let server = TruthServer::start_with_cap(3).await.unwrap();
    server.register("p", fixed(behavior()));
    let mut s = TcpStream::connect(server.addr()).await.unwrap();
    for _ in 0..5 {
        assert_eq!(get(&mut s, "/t/p").await.0, 200);
    }
    let log = server.take("p");
    assert_eq!(log.records.len(), 3);
    assert!(log.overflowed);
}

#[tokio::test]
async fn connection_close() {
    let server = TruthServer::start().await.unwrap();
    server.register(
        "x",
        fixed(Behavior {
            close: true,
            ..behavior()
        }),
    );
    let mut s = TcpStream::connect(server.addr()).await.unwrap();
    s.write_all(b"GET /t/x HTTP/1.1\r\nHost: x\r\n\r\n")
        .await
        .unwrap();
    let (head, _) = read_response(&mut s).await;
    assert!(head.contains("Connection: close"));
    let mut tmp = [0u8; 16];
    assert_eq!(s.read(&mut tmp).await.unwrap(), 0);
}

#[tokio::test]
async fn take_clears() {
    let server = TruthServer::start().await.unwrap();
    server.register("t", fixed(behavior()));
    let mut s = TcpStream::connect(server.addr()).await.unwrap();
    get(&mut s, "/t/t").await;
    assert_eq!(server.take("t").records.len(), 1);
    assert_eq!(server.take("t").records.len(), 0);
}
