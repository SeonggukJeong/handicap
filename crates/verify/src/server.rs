use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::record::{CaseLog, Ending, Record};

#[derive(Clone, Debug)]
pub struct Behavior {
    /// 요청을 읽은 뒤 헤더를 쓰기까지 붙잡는 시간.
    pub head_delay: Duration,
    pub status: u16,
    /// 0이면 본문 없음(`Content-Length: 0`).
    pub body_bytes: u64,
    /// 0이면 헤더와 함께 한 번에. 아니면 16조각으로 고르게.
    pub body_spread: Duration,
    /// true면 `Connection: close` 후 닫음.
    pub close: bool,
}

/// 인자 = 그 시험의 순번(0부터).
pub type BehaviorFn = Arc<dyn Fn(u64) -> Behavior + Send + Sync>;

pub const RECORD_CAP: usize = 2_000_000;

const BODY_CHUNKS: u64 = 16;

struct Case {
    behavior: BehaviorFn,
    next_seq: AtomicU64,
    log: Mutex<CaseLog>,
}

struct Shared {
    cases: Mutex<HashMap<String, Arc<Case>>>,
    cap: usize,
}

pub struct TruthServer {
    addr: SocketAddr,
    shared: Arc<Shared>,
}

impl TruthServer {
    pub async fn start() -> std::io::Result<TruthServer> {
        Self::start_with_cap(RECORD_CAP).await
    }

    pub async fn start_with_cap(cap: usize) -> std::io::Result<TruthServer> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let addr = listener.local_addr()?;
        let shared = Arc::new(Shared {
            cases: Mutex::new(HashMap::new()),
            cap,
        });
        let accept_shared = shared.clone();
        tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    continue;
                };
                let _ = stream.set_nodelay(true);
                tokio::spawn(serve_connection(stream, accept_shared.clone()));
            }
        });
        Ok(TruthServer { addr, shared })
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// 경로 `/t/<case_id>`.
    pub fn register(&self, case_id: &str, f: BehaviorFn) {
        let case = Arc::new(Case {
            behavior: f,
            next_seq: AtomicU64::new(0),
            log: Mutex::new(CaseLog::default()),
        });
        self.shared
            .cases
            .lock()
            .unwrap()
            .insert(case_id.to_string(), case);
    }

    /// 기록을 순번 순서로 꺼내고 비운다.
    pub fn take(&self, case_id: &str) -> CaseLog {
        let case = self.shared.cases.lock().unwrap().get(case_id).cloned();
        let Some(case) = case else {
            return CaseLog::default();
        };
        let mut taken = std::mem::take(&mut *case.log.lock().unwrap());
        taken.records.sort_by_key(|r| r.seq);
        taken
    }
}

struct Head {
    path: String,
    content_length: usize,
    chunked: bool,
    len: usize,
}

enum ParsedHead {
    Complete(Head),
    Malformed,
}

fn parse_head(raw: &[u8], len: usize) -> ParsedHead {
    let Ok(text) = std::str::from_utf8(raw) else {
        return ParsedHead::Malformed;
    };
    let mut lines = text.split("\r\n");
    let mut request_line = lines.next().unwrap_or("").split(' ');
    let (Some(_method), Some(path), Some(_version)) = (
        request_line.next(),
        request_line.next(),
        request_line.next(),
    ) else {
        return ParsedHead::Malformed;
    };
    let mut content_length = 0usize;
    let mut chunked = false;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let name = name.trim();
        let value = value.trim();
        if name.eq_ignore_ascii_case("content-length") {
            let Ok(n) = value.parse() else {
                return ParsedHead::Malformed;
            };
            content_length = n;
        } else if name.eq_ignore_ascii_case("transfer-encoding")
            && value.to_ascii_lowercase().contains("chunked")
        {
            chunked = true;
        }
    }
    ParsedHead::Complete(Head {
        path: path.to_string(),
        content_length,
        chunked,
        len,
    })
}

/// 요청 머리를 `\r\n\r\n`까지 읽는다. 머리 중간에 끝나면 None.
async fn read_head(stream: &mut TcpStream, buf: &mut Vec<u8>) -> Option<ParsedHead> {
    let mut tmp = [0u8; 8192];
    loop {
        if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            return Some(parse_head(&buf[..p], p + 4));
        }
        match stream.read(&mut tmp).await {
            Ok(n) if n > 0 => buf.extend_from_slice(&tmp[..n]),
            _ => return None,
        }
    }
}

/// 머리 뒤 본문 `n`바이트가 버퍼에 모일 때까지 읽는다.
async fn read_body(stream: &mut TcpStream, buf: &mut Vec<u8>, total: usize) -> bool {
    let mut tmp = [0u8; 8192];
    while buf.len() < total {
        match stream.read(&mut tmp).await {
            Ok(n) if n > 0 => buf.extend_from_slice(&tmp[..n]),
            _ => return false,
        }
    }
    true
}

struct Outcome {
    ending: Ending,
    status: u16,
    t_head: Option<Instant>,
    t_last: Option<Instant>,
    body_bytes: u64,
    keep_alive: bool,
}

impl Outcome {
    fn ended(ending: Ending) -> Outcome {
        Outcome {
            ending,
            status: 0,
            t_head: None,
            t_last: None,
            body_bytes: 0,
            keep_alive: false,
        }
    }
}

async fn serve_connection(mut stream: TcpStream, shared: Arc<Shared>) {
    let mut buf: Vec<u8> = Vec::new();
    let mut first_on_conn = true;
    loop {
        let Some(ParsedHead::Complete(head)) = read_head(&mut stream, &mut buf).await else {
            return;
        };
        let case = head
            .path
            .strip_prefix("/t/")
            .and_then(|id| shared.cases.lock().unwrap().get(id).cloned());
        let Some(case) = case else {
            let _ = stream
                .write_all(b"HTTP/1.1 404 X\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .await;
            return;
        };

        let chunked = head.chunked;
        let total = head.len + head.content_length;
        if !chunked && !read_body(&mut stream, &mut buf, total).await {
            return;
        }
        let t_read = Instant::now();
        let seq = case.next_seq.fetch_add(1, Ordering::SeqCst);
        let behavior = (case.behavior)(seq);

        let outcome = if chunked || buf.len() > total {
            Outcome::ended(Ending::OutOfProtocol)
        } else {
            respond(&mut stream, &behavior).await
        };

        let record = Record {
            seq,
            first_on_conn,
            t_read,
            t_head: outcome.t_head,
            t_last: outcome.t_last,
            status: outcome.status,
            body_bytes: outcome.body_bytes,
            ending: outcome.ending,
        };
        {
            let mut log = case.log.lock().unwrap();
            if log.records.len() >= shared.cap {
                log.overflowed = true;
            } else {
                log.records.push(record);
            }
        }

        if !outcome.keep_alive {
            return;
        }
        buf.drain(..total);
        first_on_conn = false;
    }
}

/// 붙잡기 → 헤더 → 본문. 어떻게 끝나든 Outcome 하나를 돌려준다.
async fn respond(stream: &mut TcpStream, b: &Behavior) -> Outcome {
    let mut probe = [0u8; 1];
    let held = tokio::select! {
        biased;
        _ = tokio::time::sleep(b.head_delay) => None,
        r = stream.read(&mut probe) => Some(r),
    };
    match held {
        Some(Ok(n)) if n > 0 => return Outcome::ended(Ending::OutOfProtocol),
        Some(_) => return Outcome::ended(Ending::ClosedBeforeResponse),
        None => {}
    }

    let mut header = format!(
        "HTTP/1.1 {} X\r\nContent-Length: {}\r\n",
        b.status, b.body_bytes
    );
    if b.close {
        header.push_str("Connection: close\r\n");
    }
    header.push_str("\r\n");

    let one_shot = b.body_spread.is_zero() || b.body_bytes == 0;
    let mut out = Vec::from(header.as_bytes());
    if one_shot {
        out.resize(out.len() + b.body_bytes as usize, b'x');
    }

    let t_head = Instant::now();
    if stream.write_all(&out).await.is_err() {
        return Outcome::ended(Ending::ClosedBeforeResponse);
    }
    let mut outcome = Outcome {
        ending: Ending::Responded,
        status: b.status,
        t_head: Some(t_head),
        t_last: Some(t_head),
        body_bytes: b.body_bytes,
        keep_alive: !b.close,
    };
    if one_shot {
        return outcome;
    }

    let count = BODY_CHUNKS.min(b.body_bytes);
    let base = b.body_bytes / count;
    let extra = b.body_bytes % count;
    let mut written = 0u64;
    for i in 0..count {
        let at = t_head + b.body_spread / BODY_CHUNKS as u32 * i as u32;
        tokio::time::sleep_until(tokio::time::Instant::from_std(at)).await;
        let size = base + u64::from(i < extra);
        outcome.t_last = Some(Instant::now());
        if stream.write_all(&vec![b'x'; size as usize]).await.is_err() {
            outcome.ending = Ending::ClosedDuringBody;
            outcome.body_bytes = written;
            outcome.keep_alive = false;
            return outcome;
        }
        written += size;
    }
    outcome
}
