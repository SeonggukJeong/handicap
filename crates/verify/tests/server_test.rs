use std::sync::Arc;
use std::time::Duration;

use handicap_verify::record::{CaseLog, Ending, Tags};
use handicap_verify::server::{Behavior, BehaviorFn, TruthServer, edge_wait_ms, parse_target};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

fn behavior() -> Behavior {
    Behavior {
        head_delay: Duration::ZERO,
        status: 200,
        body_bytes: 0,
        body_spread: Duration::ZERO,
        close: false,
        json: None,
        mark: 0,
        location: None,
        avoid_edge: false,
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

async fn bytes_until_close(stream: &mut TcpStream) -> usize {
    let mut total = 0;
    let mut tmp = [0u8; 4096];
    loop {
        match tokio::time::timeout(Duration::from_secs(2), stream.read(&mut tmp)).await {
            Ok(Ok(n)) if n > 0 => total += n,
            Ok(_) => return total,
            Err(_) => panic!("연결이 2초 안에 닫히지 않았다"),
        }
    }
}

async fn wait_until(what: &str, mut pred: impl FnMut() -> bool) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while !pred() {
        assert!(
            tokio::time::Instant::now() < deadline,
            "5초 안에 충족되지 않았다: {what}"
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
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
        Arc::new(|r| Behavior {
            status: if r.seq % 2 == 0 { 200 } else { 500 },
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

#[test]
fn edge_wait_table() {
    for (pos, want) in [
        (0, 100),
        (99, 1),
        (100, 0),
        (899, 0),
        (900, 200),
        (999, 101),
    ] {
        assert_eq!(edge_wait_ms(pos, 100), want, "pos {pos} margin 100");
    }
    for (pos, want) in [(249, 1), (250, 0), (749, 0), (750, 500)] {
        assert_eq!(edge_wait_ms(pos, 250), want, "pos {pos} margin 250");
    }
}

#[tokio::test]
#[should_panic]
async fn edge_margin_zero_panics() {
    let server = TruthServer::start().await.unwrap();
    server.set_edge_margin_ms(0);
}

#[tokio::test]
#[should_panic]
async fn edge_margin_251_panics() {
    let server = TruthServer::start().await.unwrap();
    server.set_edge_margin_ms(251);
}

#[tokio::test]
async fn wall_times_recorded() {
    let server = TruthServer::start().await.unwrap();
    server.register(
        "w",
        fixed(Behavior {
            head_delay: Duration::from_millis(5),
            ..behavior()
        }),
    );
    let mut s = TcpStream::connect(server.addr()).await.unwrap();
    for _ in 0..3 {
        get(&mut s, "/t/w").await;
    }
    let log = server.take("w");
    assert_eq!(log.records.len(), 3);
    for r in &log.records {
        let sent = r.wall_sent_us.unwrap();
        let after = r.wall_after_us.unwrap();
        assert!(r.wall_read_us > 0);
        assert!(r.wall_read_us <= sent && sent <= after);
        assert!((5_000..1_000_000).contains(&(sent - r.wall_read_us)));
    }
}

#[tokio::test]
async fn unanswered_has_no_sent_time() {
    let server = TruthServer::start().await.unwrap();
    server.register(
        "u",
        fixed(Behavior {
            head_delay: Duration::from_secs(3),
            ..behavior()
        }),
    );
    let mut s = TcpStream::connect(server.addr()).await.unwrap();
    s.write_all(b"GET /t/u HTTP/1.1\r\nHost: x\r\n\r\n")
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    drop(s);
    let log = take_when_nonempty(&server, "u", Duration::from_millis(500)).await;
    assert_eq!(log.records.len(), 1);
    let r = &log.records[0];
    assert!(r.wall_read_us > 0);
    assert!(r.wall_sent_us.is_none());
    assert!(r.wall_after_us.is_none());
}

async fn hammer(server: &TruthServer, case: &str, secs_ms: u64) -> CaseLog {
    let addr = server.addr();
    let path = format!("/t/{case}");
    let end = tokio::time::Instant::now() + Duration::from_millis(secs_ms);
    let mut tasks = Vec::new();
    for _ in 0..4 {
        let path = path.clone();
        tasks.push(tokio::spawn(async move {
            let mut s = TcpStream::connect(addr).await.unwrap();
            while tokio::time::Instant::now() < end {
                get(&mut s, &path).await;
            }
        }));
    }
    for t in tasks {
        t.await.unwrap();
    }
    server.take(case)
}

#[tokio::test]
async fn avoid_edge_sends_mid_second() {
    let server = TruthServer::start().await.unwrap();
    server.set_edge_margin_ms(200);
    server.register(
        "e",
        fixed(Behavior {
            avoid_edge: true,
            ..behavior()
        }),
    );
    let log = hammer(&server, "e", 2_200).await;
    assert!(log.records.len() >= 20, "기록 {}건", log.records.len());
    for r in &log.records {
        let sent = r.wall_sent_us.unwrap();
        let pos_ms = (sent % 1_000_000) / 1_000;
        assert!((200..800).contains(&pos_ms), "초 안 위치 {pos_ms}ms");
        assert_eq!(r.wall_after_us.unwrap() / 1_000_000, sent / 1_000_000);
    }
}

#[tokio::test]
async fn avoid_edge_off_is_not_held() {
    let server = TruthServer::start().await.unwrap();
    server.set_edge_margin_ms(200);
    server.register("n", fixed(behavior()));
    let log = hammer(&server, "n", 2_200).await;
    let outside = log
        .records
        .iter()
        .filter(|r| {
            let pos_ms = (r.wall_sent_us.unwrap() % 1_000_000) / 1_000;
            !(200..800).contains(&pos_ms)
        })
        .count();
    assert!(outside >= 1);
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
    assert_eq!(bytes_until_close(&mut s).await, 0);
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
    assert_eq!(bytes_until_close(&mut s).await, 0);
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

#[tokio::test]
async fn one_shot_body_has_equal_head_and_last() {
    let server = TruthServer::start().await.unwrap();
    server.register(
        "o",
        fixed(Behavior {
            body_bytes: 1000,
            ..behavior()
        }),
    );
    let mut s = TcpStream::connect(server.addr()).await.unwrap();
    get(&mut s, "/t/o").await;
    let log = server.take("o");
    assert_eq!(log.records.len(), 1);
    assert_eq!(log.records[0].t_last, log.records[0].t_head);
}

async fn malformed_case(case: &str, raw: &[u8]) -> (CaseLog, usize) {
    let server = TruthServer::start().await.unwrap();
    server.register(case, fixed(behavior()));
    let mut s = TcpStream::connect(server.addr()).await.unwrap();
    s.write_all(raw).await.unwrap();
    let extra = bytes_until_close(&mut s).await;
    (
        server.take_settled(case, Duration::from_secs(2)).await.log,
        extra,
    )
}

#[tokio::test]
async fn bad_content_length_is_out_of_protocol() {
    let (log, extra) =
        malformed_case("m", b"POST /t/m HTTP/1.1\r\nContent-Length: abc\r\n\r\n").await;
    assert_eq!(log.records.len(), 1);
    assert_eq!(log.records[0].ending, Ending::OutOfProtocol);
    assert_eq!(extra, 0);
}

#[tokio::test]
async fn header_without_colon_is_out_of_protocol() {
    let (log, extra) = malformed_case("n", b"GET /t/n HTTP/1.1\r\nno colon here\r\n\r\n").await;
    assert_eq!(log.records.len(), 1);
    assert_eq!(log.records[0].ending, Ending::OutOfProtocol);
    assert_eq!(extra, 0);
}

#[tokio::test]
async fn overflowing_content_length_is_out_of_protocol() {
    let raw = format!(
        "POST /t/v HTTP/1.1\r\nContent-Length: {}\r\n\r\n",
        usize::MAX
    );
    let (log, extra) = malformed_case("v", raw.as_bytes()).await;
    assert_eq!(log.records.len(), 1);
    assert_eq!(log.records[0].ending, Ending::OutOfProtocol);
    assert_eq!(extra, 0);
}

#[tokio::test]
async fn garbage_request_line_leaves_no_record() {
    let (log, extra) = malformed_case("g", b"garbage\r\n\r\n").await;
    assert_eq!(log.records.len(), 0);
    assert_eq!(extra, 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn take_settled_waits_for_in_flight_records() {
    let server = TruthServer::start().await.unwrap();
    for round in 0..20 {
        let id = format!("settle{round}");
        server.register(
            &id,
            fixed(Behavior {
                head_delay: Duration::from_secs(3),
                ..behavior()
            }),
        );
        let mut conns = Vec::new();
        for _ in 0..20 {
            let mut s = TcpStream::connect(server.addr()).await.unwrap();
            s.write_all(format!("GET /t/{id} HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes())
                .await
                .unwrap();
            conns.push(s);
        }
        wait_until("요청 20건이 서버에 들어옴", || {
            server.in_flight(&id) == 20
        })
        .await;
        drop(conns);
        let settled = server.take_settled(&id, Duration::from_secs(2)).await;
        assert_eq!(settled.unsettled, 0, "round {round}");
        let log = settled.log;
        assert_eq!(log.records.len(), 20, "round {round}");
        assert!(
            log.records
                .iter()
                .all(|r| r.ending == Ending::ClosedBeforeResponse),
            "round {round}"
        );
    }
}

#[tokio::test]
async fn in_flight_counts_held_request() {
    let server = TruthServer::start().await.unwrap();
    server.register(
        "q",
        fixed(Behavior {
            head_delay: Duration::from_millis(300),
            ..behavior()
        }),
    );
    assert_eq!(server.in_flight("q"), 0);
    assert_eq!(server.in_flight("unknown"), 0);
    let mut s = TcpStream::connect(server.addr()).await.unwrap();
    s.write_all(b"GET /t/q HTTP/1.1\r\nHost: x\r\n\r\n")
        .await
        .unwrap();
    wait_until("in_flight 1", || server.in_flight("q") == 1).await;
    read_response(&mut s).await;
    wait_until("in_flight 0", || server.in_flight("q") == 0).await;
    let log = server.take_settled("q", Duration::from_secs(2)).await.log;
    assert_eq!(log.records.len(), 1);
}

#[tokio::test]
async fn zero_delay_head_is_not_held() {
    let server = TruthServer::start().await.unwrap();
    server.register("z", fixed(behavior()));
    let mut s = TcpStream::connect(server.addr()).await.unwrap();
    for _ in 0..200 {
        get(&mut s, "/t/z").await;
    }
    let log = server.take_settled("z", Duration::from_secs(2)).await.log;
    let mut us: Vec<u64> = log.records.iter().map(|r| r.head_us().unwrap()).collect();
    assert_eq!(us.len(), 200);
    us.sort_unstable();
    let median = us[us.len() / 2];
    assert!(median < 500, "중앙값 {median}us");
}

#[tokio::test]
async fn short_body_spreads_over_full_window() {
    let server = TruthServer::start().await.unwrap();
    server.register(
        "w",
        fixed(Behavior {
            body_bytes: 4,
            body_spread: Duration::from_millis(160),
            ..behavior()
        }),
    );
    let mut s = TcpStream::connect(server.addr()).await.unwrap();
    let (_, body) = get(&mut s, "/t/w").await;
    assert_eq!(body.len(), 4);
    let log = server.take_settled("w", Duration::from_secs(2)).await.log;
    assert!(log.records[0].body_us().unwrap() >= 150_000);
}

#[tokio::test]
async fn single_byte_body_spreads_over_window() {
    let server = TruthServer::start().await.unwrap();
    server.register(
        "u",
        fixed(Behavior {
            body_bytes: 1,
            body_spread: Duration::from_millis(160),
            ..behavior()
        }),
    );
    let mut s = TcpStream::connect(server.addr()).await.unwrap();
    let (_, body) = get(&mut s, "/t/u").await;
    assert_eq!(body.len(), 1);
    let log = server.take_settled("u", Duration::from_secs(2)).await.log;
    assert!(log.records[0].body_us().unwrap() >= 150_000);
}

#[tokio::test]
async fn take_settled_reports_unsettled_on_timeout() {
    let server = TruthServer::start().await.unwrap();
    server.register(
        "h",
        fixed(Behavior {
            head_delay: Duration::from_secs(3),
            ..behavior()
        }),
    );
    let mut s = TcpStream::connect(server.addr()).await.unwrap();
    s.write_all(b"GET /t/h HTTP/1.1\r\nHost: x\r\n\r\n")
        .await
        .unwrap();
    wait_until("in_flight 1", || server.in_flight("h") == 1).await;
    let settled = server.take_settled("h", Duration::from_millis(100)).await;
    assert_eq!(settled.unsettled, 1);
    assert_eq!(settled.log.records.len(), 0);
}

#[tokio::test]
async fn dropping_server_stops_accepting() {
    let server = TruthServer::start().await.unwrap();
    let addr = server.addr();
    let id = format!(
        "dropped-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    server.register(&id, fixed(behavior()));
    drop(server);
    tokio::time::sleep(Duration::from_millis(100)).await;
    let Ok(Ok(mut s)) =
        tokio::time::timeout(Duration::from_secs(1), TcpStream::connect(addr)).await
    else {
        return;
    };
    let req = format!("GET /t/{id} HTTP/1.1\r\nHost: x\r\n\r\n");
    if s.write_all(req.as_bytes()).await.is_err() {
        return;
    }
    let mut tmp = [0u8; 256];
    match tokio::time::timeout(Duration::from_secs(1), s.read(&mut tmp)).await {
        Ok(Ok(n)) if n > 0 => {
            let head = String::from_utf8_lossy(&tmp[..n]);
            assert!(head.starts_with("HTTP/1.1 404"), "{head}");
        }
        _ => {}
    }
}

// ---- 요청 크기 상한 ----

#[tokio::test]
async fn oversized_head_without_blank_line_is_out_of_protocol() {
    let server = TruthServer::start().await.unwrap();
    server.register("big", fixed(behavior()));
    let mut s = TcpStream::connect(server.addr()).await.unwrap();
    let mut raw = b"GET /t/big HTTP/1.1\r\nX-Pad: ".to_vec();
    raw.resize(70_000, b'a');
    let _ = s.write_all(&raw).await;
    assert_eq!(bytes_until_close(&mut s).await, 0);
    let log = server.take_settled("big", Duration::from_secs(2)).await.log;
    assert_eq!(log.records.len(), 1);
    assert_eq!(log.records[0].ending, Ending::OutOfProtocol);
}

#[tokio::test]
async fn oversized_head_without_request_line_leaves_no_record() {
    let server = TruthServer::start().await.unwrap();
    server.register("nl", fixed(behavior()));
    let mut s = TcpStream::connect(server.addr()).await.unwrap();
    let mut raw = b"GET /t/nl HTTP/1.1".to_vec();
    raw.resize(70_000, b'a');
    let _ = s.write_all(&raw).await;
    assert_eq!(bytes_until_close(&mut s).await, 0);
    assert_eq!(
        server
            .take_settled("nl", Duration::from_secs(1))
            .await
            .log
            .records
            .len(),
        0
    );
}

#[tokio::test]
async fn huge_content_length_is_out_of_protocol() {
    let (log, extra) = malformed_case(
        "cl",
        b"POST /t/cl HTTP/1.1\r\nContent-Length: 2000000\r\n\r\n",
    )
    .await;
    assert_eq!(log.records.len(), 1);
    assert_eq!(log.records[0].ending, Ending::OutOfProtocol);
    assert_eq!(extra, 0);
}

#[tokio::test]
async fn content_length_at_cap_is_read() {
    let server = TruthServer::start().await.unwrap();
    server.register("cap", fixed(behavior()));
    let mut s = TcpStream::connect(server.addr()).await.unwrap();
    let mut raw = b"POST /t/cap HTTP/1.1\r\nContent-Length: 1048576\r\n\r\n".to_vec();
    raw.resize(raw.len() + 1_048_576, b'b');
    s.write_all(&raw).await.unwrap();
    let (head, _) = read_response(&mut s).await;
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
}

#[tokio::test]
async fn large_head_with_blank_line_still_works() {
    let server = TruthServer::start().await.unwrap();
    server.register("lh", fixed(behavior()));
    let mut s = TcpStream::connect(server.addr()).await.unwrap();
    let mut raw = b"GET /t/lh HTTP/1.1\r\nX-Pad: ".to_vec();
    raw.resize(60_000, b'a');
    raw.extend_from_slice(b"\r\n\r\n");
    s.write_all(&raw).await.unwrap();
    let (head, _) = read_response(&mut s).await;
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    // 같은 연결의 다음 요청도 그대로 받는다.
    assert_eq!(get(&mut s, "/t/lh").await.0, 200);
    let log = server.take_settled("lh", Duration::from_secs(2)).await.log;
    assert_eq!(log.records.len(), 2);
    assert!(log.records.iter().all(|r| r.ending == Ending::Responded));
}

/// 머리가 여러 조각으로 오고 빈 줄이 조각 경계에 걸려도 찾는다.
#[tokio::test]
async fn blank_line_split_across_reads_is_found() {
    let server = TruthServer::start().await.unwrap();
    server.register("sp", fixed(behavior()));
    let mut s = TcpStream::connect(server.addr()).await.unwrap();
    for part in [&b"GET /t/sp HTTP/1.1\r\nHost: x\r"[..], b"\n", b"\r", b"\n"] {
        s.write_all(part).await.unwrap();
        s.flush().await.unwrap();
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    let (head, _) = tokio::time::timeout(Duration::from_secs(2), read_response(&mut s))
        .await
        .expect("2초 안에 응답이 와야 함");
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
}

fn tags(path: &str) -> Tags {
    parse_target(path).expect("target").1
}

#[test]
fn parse_target_plain_case_has_no_tags() {
    let (id, t) = parse_target("/t/fixed").unwrap();
    assert_eq!(id, "fixed");
    assert_eq!(t, Tags::default());
}

#[test]
fn parse_target_step_and_tags() {
    let (id, t) = parse_target("/t/loop/l?v=7&i=12&l=2&k=t7&zz=1&junk").unwrap();
    assert_eq!(id, "loop");
    assert_eq!(t.step, "l");
    assert_eq!((t.v, t.i, t.l), (Some(7), Some(12), Some(2)));
    assert_eq!(t.k.as_deref(), Some("t7"));
    assert!(!t.broken);
}

#[test]
fn parse_target_broken_values() {
    for p in [
        "/t/x/a?v=+1",
        "/t/x/a?v=",
        "/t/x/a?v=1a",
        "/t/x/a?i=4294967296",
        "/t/x/a?v=1&v=2",
        "/t/x/A",
        "/t/x/a-b",
        "/t/x/abcdefghijklmnopq",
        "/t/x/a/b",
        "/t/x/",
    ] {
        assert!(tags(p).broken, "{p}");
    }
    assert_eq!(tags("/t/x/abcdefghijklmnop").step, "abcdefghijklmnop");
    assert_eq!(tags("/t/x/a?i=4294967295").i, Some(u32::MAX));
}

#[test]
fn parse_target_k_is_cut_at_64_chars() {
    let long = "가".repeat(70);
    let t = tags(&format!("/t/x/a?k={long}"));
    assert_eq!(t.k.unwrap().chars().count(), 64);
    assert!(!t.broken);
}

#[test]
fn parse_target_rejects_other_prefix() {
    assert!(parse_target("/x/fixed").is_none());
    assert!(parse_target("/t/").is_none());
}

type Seen = (String, u64, u64, Option<u32>, Option<u32>, Option<u32>);

#[tokio::test]
async fn records_step_tags_and_step_seq() {
    let server = TruthServer::start().await.unwrap();
    let seen: Arc<std::sync::Mutex<Vec<Seen>>> = Arc::default();
    let sink = seen.clone();
    server.register(
        "x",
        Arc::new(move |r| {
            sink.lock()
                .unwrap()
                .push((r.step.to_string(), r.seq, r.step_seq, r.v, r.i, r.l));
            behavior()
        }),
    );
    let mut s = TcpStream::connect(server.addr()).await.unwrap();
    get(&mut s, "/t/x/a?v=1&i=0").await;
    get(&mut s, "/t/x/b?v=1&i=0").await;
    get(&mut s, "/t/x/a?v=1&i=1&l=3").await;
    let a = |step: &str, seq, step_seq, i, l| -> Seen {
        (step.to_string(), seq, step_seq, Some(1), Some(i), l)
    };
    assert_eq!(
        *seen.lock().unwrap(),
        vec![
            a("a", 0, 0, 0, None),
            a("b", 1, 0, 0, None),
            a("a", 2, 1, 1, Some(3))
        ]
    );
    let log = server.take("x");
    let steps: Vec<&str> = log.records.iter().map(|r| r.tags.step.as_str()).collect();
    assert_eq!(steps, ["a", "b", "a"]);
    assert_eq!(log.records[2].tags.l, Some(3));
}

#[tokio::test]
async fn json_body_and_mark() {
    let server = TruthServer::start().await.unwrap();
    server.register(
        "j",
        fixed(Behavior {
            json: Some("{\"kind\":\"a\"}".to_string()),
            mark: 2,
            ..behavior()
        }),
    );
    let mut s = TcpStream::connect(server.addr()).await.unwrap();
    s.write_all(b"GET /t/j HTTP/1.1\r\nHost: x\r\n\r\n")
        .await
        .unwrap();
    let (head, body) = read_response(&mut s).await;
    assert!(head.contains("Content-Type: application/json"), "{head}");
    assert!(head.contains("Content-Length: 12"), "{head}");
    assert_eq!(body, b"{\"kind\":\"a\"}");
    let log = server.take("j");
    assert_eq!(log.records.len(), 1);
    let r = &log.records[0];
    assert_eq!((r.mark, r.body_bytes, r.ending), (2, 12, Ending::Responded));
}

async fn raw_head(server: &TruthServer, path: &str) -> String {
    let mut s = TcpStream::connect(server.addr()).await.unwrap();
    let req = format!("GET {path} HTTP/1.1\r\nHost: x\r\n\r\n");
    s.write_all(req.as_bytes()).await.unwrap();
    read_response(&mut s).await.0
}

#[tokio::test]
async fn location_header_is_sent() {
    let server = TruthServer::start().await.unwrap();
    server.register(
        "x",
        fixed(Behavior {
            status: 302,
            location: Some("/t/x/land?v=3&i=7".into()),
            ..behavior()
        }),
    );
    let head = raw_head(&server, "/t/x/hop?v=3&i=7").await;
    assert!(head.contains("HTTP/1.1 302 "), "{head}");
    assert!(
        head.contains("\r\nLocation: /t/x/land?v=3&i=7\r\n"),
        "{head}"
    );
    assert!(head.contains("Content-Length: 0"), "{head}");
    let log = server.take("x");
    assert_eq!(log.records.len(), 1);
    assert_eq!(log.records[0].status, 302);
    assert_eq!(log.records[0].ending, Ending::Responded);
}

#[tokio::test]
async fn no_location_header_by_default() {
    let server = TruthServer::start().await.unwrap();
    server.register("x", fixed(behavior()));
    let head = raw_head(&server, "/t/x/hop?v=3&i=7").await;
    assert!(!head.contains("Location"), "{head}");
}
