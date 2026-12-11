//! 헤더까지 줄의 차이를 가르는 실측: 같은 정답 서버(handicap-verify의 TruthServer)에
//! (가) 맨 소켓 (나) reqwest만 쓴 손님을 `arrival` 조건(10ms 고정 · 초당 200 · 30초)으로 건다.
//! (다) reqwest 닫힌 고리 20개 · 20ms 고정에서 연결의 첫 요청과 나머지를 따로 본다.
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use handicap_verify::server::{Behavior, TruthServer};
use handicap_verify::stats::{TruthStats, truth_stats};

fn plain(ms: u64) -> Behavior {
    Behavior {
        head_delay: Duration::from_millis(ms),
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

fn us(d: Duration) -> u64 {
    d.as_micros() as u64
}

fn line(name: &str, s: &TruthStats, t: &TruthStats) {
    let d = |a: u64, b: u64| a as i64 - b as i64;
    println!(
        "{name}\tn={}\tmin{:+}\tmean{:+}\tp50{:+}\tp90{:+}\tp99{:+}\tmax{:+}\t(truth mean {} max {})",
        s.n,
        d(s.min_us, t.min_us),
        d(s.mean_us, t.mean_us),
        d(s.p50_us, t.p50_us),
        d(s.p90_us, t.p90_us),
        d(s.p99_us, t.p99_us),
        d(s.max_us, t.max_us),
        t.mean_us,
        t.max_us
    );
}

async fn truth(server: &TruthServer, id: &str) -> (TruthStats, usize, usize) {
    let settled = server.take_settled(id, Duration::from_secs(5)).await;
    let n = settled.log.records.len();
    let firsts = settled
        .log
        .records
        .iter()
        .filter(|r| r.first_on_conn)
        .count();
    let samples: Vec<u64> = settled
        .log
        .records
        .iter()
        .filter_map(|r| r.head_us())
        .collect();
    (truth_stats(samples).expect("truth"), n, firsts)
}

/// 맨 소켓: 일꾼 스레드 20개가 저마다 연결 하나를 미리 맺고, 5ms마다 일 하나를 받는다.
fn raw_arrival(addr: SocketAddr, id: &str, rate: u64, secs: u64) -> (Vec<u64>, Vec<u64>) {
    let (tx, rx) = mpsc::channel::<()>();
    let rx = Arc::new(Mutex::new(rx));
    let out = Arc::new(Mutex::new((Vec::new(), Vec::new())));
    let req = format!("GET /t/{id} HTTP/1.1\r\nHost: {addr}\r\n\r\n");
    let mut hs = Vec::new();
    for _ in 0..20 {
        let rx = rx.clone();
        let out = out.clone();
        let req = req.clone();
        hs.push(std::thread::spawn(move || {
            let mut s = TcpStream::connect(addr).unwrap();
            s.set_nodelay(true).unwrap();
            let mut buf = [0u8; 4096];
            loop {
                let job = rx.lock().unwrap().recv();
                if job.is_err() {
                    break;
                }
                let t0 = Instant::now();
                s.write_all(req.as_bytes()).unwrap();
                let t1 = Instant::now();
                let n = s.read(&mut buf).unwrap();
                let t2 = Instant::now();
                assert!(n > 0);
                let mut got = n;
                while !buf[..got].windows(4).any(|w| w == b"\r\n\r\n") {
                    got += s.read(&mut buf[got..]).unwrap();
                }
                let mut o = out.lock().unwrap();
                o.0.push(us(t2 - t0));
                o.1.push(us(t2 - t1));
            }
        }));
    }
    std::thread::sleep(Duration::from_millis(200));
    let start = Instant::now();
    let total = rate * secs;
    let gap = Duration::from_micros(1_000_000 / rate);
    for k in 0..total {
        let due = start + gap * k as u32;
        if let Some(w) = due.checked_duration_since(Instant::now()) {
            std::thread::sleep(w);
        }
        tx.send(()).unwrap();
    }
    drop(tx);
    for h in hs {
        h.join().unwrap();
    }
    let o = out.lock().unwrap();
    (o.0.clone(), o.1.clone())
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .user_agent("handicap/0.1")
        .cookie_provider(Arc::new(reqwest::cookie::Jar::default()))
        .build()
        .unwrap()
}

/// reqwest만: 5ms마다 task 하나. 응답 시간 = send().await가 돌아올 때까지(Handicap과 같은 자리).
async fn reqwest_arrival(addr: SocketAddr, id: &str, rate: u64, secs: u64) -> Vec<u64> {
    let c = client();
    let url = format!("http://{addr}/t/{id}");
    let out = Arc::new(Mutex::new(Vec::new()));
    let start = tokio::time::Instant::now();
    let gap = Duration::from_micros(1_000_000 / rate);
    let mut hs = Vec::new();
    for k in 0..rate * secs {
        tokio::time::sleep_until(start + gap * k as u32).await;
        let c = c.clone();
        let url = url.clone();
        let out = out.clone();
        hs.push(tokio::spawn(async move {
            let t0 = Instant::now();
            let resp = c.get(&url).send().await.unwrap();
            let h = t0.elapsed();
            let _ = resp.bytes().await.unwrap();
            out.lock().unwrap().push(us(h));
        }));
    }
    for h in hs {
        h.await.unwrap();
    }
    out.lock().unwrap().clone()
}

/// reqwest 닫힌 고리: VU마다 첫 요청(새 연결)과 나머지를 따로 모은다.
async fn reqwest_closed(addr: SocketAddr, id: &str, vus: usize, secs: u64) -> (Vec<u64>, Vec<u64>) {
    let c = client();
    let url = format!("http://{addr}/t/{id}");
    let end = Instant::now() + Duration::from_secs(secs);
    let mut hs = Vec::new();
    for _ in 0..vus {
        let c = c.clone();
        let url = url.clone();
        hs.push(tokio::spawn(async move {
            let mut first = Vec::new();
            let mut rest = Vec::new();
            let mut k = 0u64;
            while Instant::now() < end {
                let t0 = Instant::now();
                let resp = c.get(&url).send().await.unwrap();
                let h = t0.elapsed();
                let _ = resp.bytes().await.unwrap();
                if k == 0 {
                    first.push(us(h))
                } else {
                    rest.push(us(h))
                }
                k += 1;
            }
            (first, rest)
        }));
    }
    let (mut f, mut r) = (Vec::new(), Vec::new());
    for h in hs {
        let (a, b) = h.await.unwrap();
        f.extend(a);
        r.extend(b);
    }
    (f, r)
}

fn main() {
    let rounds: usize = std::env::args().nth(1).map_or(3, |s| s.parse().unwrap());
    let secs: u64 = std::env::args().nth(2).map_or(30, |s| s.parse().unwrap());
    let srv_rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let cli_rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let server = srv_rt.block_on(TruthServer::start()).unwrap();
    let addr = server.addr();
    for round in 0..rounds {
        let id = format!("raw{round}");
        server.register(&id, Arc::new(|_| plain(10)));
        let (pre, post) = raw_arrival(addr, &id, 200, secs);
        let (t, n, firsts) = srv_rt.block_on(truth(&server, &id));
        println!("# round {round} raw: records {n} new-conn {firsts}");
        line(
            "raw  write-before→first-byte",
            &truth_stats(pre).unwrap(),
            &t,
        );
        line(
            "raw  write-after →first-byte",
            &truth_stats(post).unwrap(),
            &t,
        );

        let id = format!("rq{round}");
        server.register(&id, Arc::new(|_| plain(10)));
        let s = cli_rt.block_on(reqwest_arrival(addr, &id, 200, secs));
        let (t, n, firsts) = srv_rt.block_on(truth(&server, &id));
        println!("# round {round} reqwest: records {n} new-conn {firsts}");
        line("reqwest send().await        ", &truth_stats(s).unwrap(), &t);

        let id = format!("cl{round}");
        server.register(&id, Arc::new(|_| plain(20)));
        let (f, r) = cli_rt.block_on(reqwest_closed(addr, &id, 20, secs.min(10)));
        let (t, n, firsts) = srv_rt.block_on(truth(&server, &id));
        println!("# round {round} reqwest closed: records {n} new-conn {firsts}");
        line("closed first-on-conn        ", &truth_stats(f).unwrap(), &t);
        line("closed rest                 ", &truth_stats(r).unwrap(), &t);
    }
}
