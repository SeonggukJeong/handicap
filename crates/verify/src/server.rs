use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::cases::Suite;
use crate::record::{CaseLog, Ending, Record, Tags};
use crate::tolerance::default_edge_margin_ms;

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
    /// Some이면 본문은 이 글자(`Content-Type: application/json`). `body_bytes`·`body_spread`는 쓰지 않는다.
    pub json: Option<String>,
    /// 기록의 mark로 옮겨 적는다(시험이 응답 종류를 표시).
    pub mark: u8,
    /// Some이면 응답 머리에 `Location:` 줄을 더한다.
    pub location: Option<String>,
    /// true면 한 번에 쓰는 응답을 벽시계 초의 가운데 구간에서만 내보낸다.
    pub avoid_edge: bool,
}

pub const EDGE_RETRIES: u32 = 3;

/// 초 안의 위치 `pos_ms`(0–999)에서 가운데 구간 `[margin, 1000 − margin)`에 들어가기까지 기다릴 ms.
pub fn edge_wait_ms(pos_ms: u32, margin_ms: u32) -> u32 {
    debug_assert!((1..=250).contains(&margin_ms), "{margin_ms}");
    if pos_ms < margin_ms {
        margin_ms - pos_ms
    } else if pos_ms >= 1000 - margin_ms {
        1000 - pos_ms + margin_ms
    } else {
        0
    }
}

fn wall_us() -> u64 {
    let d = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    u64::try_from(d.as_micros()).unwrap_or(u64::MAX)
}

/// 벽시계를 읽어 돌려준다. `avoid_edge`면 가운데 구간 밖일 때 `EDGE_RETRIES`번까지 기다렸다 다시 읽는다.
async fn wall_for_send(avoid_edge: bool, margin_ms: u32) -> u64 {
    let mut wall = wall_us();
    if !avoid_edge {
        return wall;
    }
    for _ in 0..EDGE_RETRIES {
        let pos_ms = ((wall % 1_000_000) / 1_000) as u32;
        let wait = edge_wait_ms(pos_ms, margin_ms);
        if wait == 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(u64::from(wait))).await;
        wall = wall_us();
    }
    wall
}

pub struct Req<'a> {
    pub step: &'a str,
    /// 그 시험의 순번(0부터).
    pub seq: u64,
    /// 그 스텝 안의 순번(0부터).
    pub step_seq: u64,
    pub v: Option<u32>,
    pub i: Option<u32>,
    pub l: Option<u32>,
}

pub type BehaviorFn = Arc<dyn Fn(&Req) -> Behavior + Send + Sync>;

pub const MAX_JSON_BODY: usize = 256;
pub const MAX_STEP_NAME: usize = 16;
pub const MAX_K_CHARS: usize = 64;
/// 스텝별 순번을 따로 세는 이름 종류의 상한.
const MAX_STEP_KINDS: usize = 64;

fn parse_num(value: &str) -> Option<u32> {
    if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    value.parse().ok()
}

/// `/t/<id>[/<step>][?query]` → (시험 id, 꼬리표). `/t/`로 시작하지 않거나 id가 비면 None.
pub fn parse_target(path: &str) -> Option<(String, Tags)> {
    let (path, query) = match path.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (path, None),
    };
    let rest = path.strip_prefix("/t/")?;
    let mut parts = rest.split('/');
    let id = parts.next().unwrap_or("");
    if id.is_empty() {
        return None;
    }
    let mut tags = Tags::default();
    match (parts.next(), parts.next()) {
        (None, _) => {}
        (Some(step), None) => {
            let ok = !step.is_empty()
                && step.len() <= MAX_STEP_NAME
                && step
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
            if ok {
                tags.step = step.to_string();
            } else {
                tags.broken = true;
            }
        }
        (Some(_), Some(_)) => tags.broken = true,
    }
    if let Some(query) = query {
        let (mut seen_v, mut seen_i, mut seen_l) = (false, false, false);
        for pair in query.split('&') {
            let Some((key, value)) = pair.split_once('=') else {
                continue;
            };
            let (slot, seen) = match key {
                "v" => (&mut tags.v, &mut seen_v),
                "i" => (&mut tags.i, &mut seen_i),
                "l" => (&mut tags.l, &mut seen_l),
                "k" => {
                    if tags.k.is_none() {
                        tags.k = Some(value.chars().take(MAX_K_CHARS).collect());
                    }
                    continue;
                }
                _ => continue,
            };
            if *seen {
                tags.broken = true;
                continue;
            }
            *seen = true;
            match parse_num(value) {
                Some(n) => *slot = Some(n),
                None => tags.broken = true,
            }
        }
    }
    Some((id.to_string(), tags))
}

#[derive(Debug)]
pub struct Settled {
    pub log: CaseLog,
    /// 기록이 아직 들어오지 않은 진행 중 요청 수. 0이면 완전한 기록.
    pub unsettled: u64,
}

pub const RECORD_CAP: usize = 2_000_000;

const BODY_CHUNKS: u64 = 16;
/// 빈 줄 없이 이보다 길어진 요청 머리는 깨진 머리로 본다.
pub const MAX_HEAD_BYTES: usize = 64 * 1024;
/// 이보다 큰 `Content-Length`는 본문을 읽지 않고 깨진 요청으로 본다.
pub const MAX_REQUEST_BODY: usize = 1024 * 1024;

struct Case {
    behavior: BehaviorFn,
    next_seq: AtomicU64,
    step_seq: Mutex<HashMap<String, u64>>,
    in_flight: AtomicU64,
    log: Mutex<CaseLog>,
}

struct Shared {
    cases: Mutex<HashMap<String, Arc<Case>>>,
    cap: usize,
    edge_margin_ms: AtomicU32,
}

pub struct TruthServer {
    addr: SocketAddr,
    shared: Arc<Shared>,
    accept_task: tokio::task::JoinHandle<()>,
}

impl Drop for TruthServer {
    fn drop(&mut self) {
        self.accept_task.abort();
    }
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
            edge_margin_ms: AtomicU32::new(default_edge_margin_ms(Suite::Full)),
        });
        let accept_shared = shared.clone();
        let accept_task = tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    continue;
                };
                let _ = stream.set_nodelay(true);
                tokio::spawn(serve_connection(stream, accept_shared.clone()));
            }
        });
        Ok(TruthServer {
            addr,
            shared,
            accept_task,
        })
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// 경계 피하기의 여유(ms). 이 호출 뒤에 오는 요청부터 적용된다.
    pub fn set_edge_margin_ms(&self, margin_ms: u32) {
        assert!(
            (1..=250).contains(&margin_ms),
            "경계 피하기 여유는 1–250ms여야 한다: {margin_ms}"
        );
        self.shared
            .edge_margin_ms
            .store(margin_ms, Ordering::SeqCst);
    }

    /// 경로 `/t/<case_id>`.
    pub fn register(&self, case_id: &str, f: BehaviorFn) {
        let case = Arc::new(Case {
            behavior: f,
            next_seq: AtomicU64::new(0),
            step_seq: Mutex::new(HashMap::new()),
            in_flight: AtomicU64::new(0),
            log: Mutex::new(CaseLog::default()),
        });
        self.shared
            .cases
            .lock()
            .unwrap()
            .insert(case_id.to_string(), case);
    }

    /// 끝까지 읽었지만 아직 기록이 들어가지 않은 요청 수.
    pub fn in_flight(&self, case_id: &str) -> u64 {
        self.shared
            .cases
            .lock()
            .unwrap()
            .get(case_id)
            .map_or(0, |c| c.in_flight.load(Ordering::SeqCst))
    }

    /// 진행 중인 요청이 모두 기록될 때까지(최대 `within`) 기다린 뒤 `take`한다.
    /// `unsettled`는 꺼낸 시점에 기록이 아직 들어오지 않은 요청 수(0이면 완전).
    pub async fn take_settled(&self, case_id: &str, within: Duration) -> Settled {
        let case = self.shared.cases.lock().unwrap().get(case_id).cloned();
        let Some(case) = case else {
            return Settled {
                log: CaseLog::default(),
                unsettled: 0,
            };
        };
        let deadline = tokio::time::Instant::now() + within;
        while case.in_flight.load(Ordering::SeqCst) > 0 && tokio::time::Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
        let mut log = case.log.lock().unwrap();
        let unsettled = case.in_flight.load(Ordering::SeqCst);
        let mut taken = std::mem::take(&mut *log);
        drop(log);
        taken.records.sort_by_key(|r| r.seq);
        Settled {
            log: taken,
            unsettled,
        }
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
    chunked: bool,
    total: usize,
}

enum ParsedHead {
    Complete(Head),
    /// 요청줄에서 경로를 알아낸 경우 그 경로. 모르면 None.
    Malformed(Option<String>),
}

/// 요청줄(`METHOD PATH VERSION`)에서 경로.
fn request_path(line: &[u8]) -> Option<&str> {
    let line = std::str::from_utf8(line).ok()?;
    let mut parts = line.split(' ');
    let (Some(_method), Some(path), Some(_version)) = (parts.next(), parts.next(), parts.next())
    else {
        return None;
    };
    Some(path)
}

/// 빈 줄 없이 상한을 넘은 머리. 요청줄이 끝까지 왔으면 그 경로를 돌려준다.
fn oversized_head(raw: &[u8]) -> ParsedHead {
    let path = raw
        .windows(2)
        .position(|w| w == b"\r\n")
        .and_then(|p| request_path(&raw[..p]));
    ParsedHead::Malformed(path.map(str::to_string))
}

fn parse_head(raw: &[u8], len: usize) -> ParsedHead {
    let line_end = raw.windows(2).position(|w| w == b"\r\n");
    let (line, rest) = match line_end {
        Some(p) => (&raw[..p], &raw[p + 2..]),
        None => (raw, &raw[raw.len()..]),
    };
    let Some(path) = request_path(line) else {
        return ParsedHead::Malformed(None);
    };
    let malformed = || ParsedHead::Malformed(Some(path.to_string()));
    let Ok(rest) = std::str::from_utf8(rest) else {
        return malformed();
    };
    let mut content_length = 0usize;
    let mut chunked = false;
    if !rest.is_empty() {
        for line in rest.split("\r\n") {
            let Some((name, value)) = line.split_once(':') else {
                return malformed();
            };
            let name = name.trim();
            let value = value.trim();
            if name.eq_ignore_ascii_case("content-length") {
                let Ok(n) = value.parse::<usize>() else {
                    return malformed();
                };
                if n > MAX_REQUEST_BODY {
                    return malformed();
                }
                content_length = n;
            } else if name.eq_ignore_ascii_case("transfer-encoding")
                && value.to_ascii_lowercase().contains("chunked")
            {
                chunked = true;
            }
        }
    }
    let Some(total) = len.checked_add(content_length) else {
        return malformed();
    };
    ParsedHead::Complete(Head {
        path: path.to_string(),
        chunked,
        total,
    })
}

/// 요청 머리를 `\r\n\r\n`까지 읽는다. 머리 중간에 끝나면 None. 빈 줄 없이
/// `MAX_HEAD_BYTES`를 넘으면 깨진 머리. 새로 들어온 바이트(와 그 앞 3바이트)만 찾는다.
async fn read_head(stream: &mut TcpStream, buf: &mut Vec<u8>) -> Option<ParsedHead> {
    let mut tmp = [0u8; 8192];
    let mut searched = 0usize;
    loop {
        let from = searched.saturating_sub(3);
        if let Some(p) = buf[from..].windows(4).position(|w| w == b"\r\n\r\n") {
            let p = from + p;
            return Some(parse_head(&buf[..p], p + 4));
        }
        searched = buf.len();
        if buf.len() > MAX_HEAD_BYTES {
            return Some(oversized_head(buf));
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
    wall_sent_us: Option<u64>,
    wall_after_us: Option<u64>,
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
            wall_sent_us: None,
            wall_after_us: None,
            body_bytes: 0,
            keep_alive: false,
        }
    }
}

async fn serve_connection(mut stream: TcpStream, shared: Arc<Shared>) {
    let mut buf: Vec<u8> = Vec::new();
    let mut first_on_conn = true;
    loop {
        let Some(parsed) = read_head(&mut stream, &mut buf).await else {
            return;
        };
        let (path, head) = match parsed {
            ParsedHead::Complete(head) => (Some(head.path.clone()), Some(head)),
            ParsedHead::Malformed(path) => (path, None),
        };
        let target = path.as_deref().and_then(parse_target);
        let case = target
            .as_ref()
            .and_then(|(id, _)| shared.cases.lock().unwrap().get(id).cloned());
        let Some(case) = case else {
            if path.is_some() {
                let _ = stream
                    .write_all(b"HTTP/1.1 404 X\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                    .await;
            }
            return;
        };

        let mut total = 0;
        if let Some(head) = &head
            && !head.chunked
        {
            total = head.total;
            if !read_body(&mut stream, &mut buf, total).await {
                return;
            }
        }
        let t_read = Instant::now();
        let wall_read_us = wall_us();
        case.in_flight.fetch_add(1, Ordering::SeqCst);
        let seq = case.next_seq.fetch_add(1, Ordering::SeqCst);
        let tags = target.map(|(_, t)| t).unwrap_or_default();
        let step_seq = {
            let mut map = case.step_seq.lock().unwrap();
            if let Some(n) = map.get_mut(&tags.step) {
                let cur = *n;
                *n += 1;
                cur
            } else {
                if map.len() < MAX_STEP_KINDS {
                    map.insert(tags.step.clone(), 1);
                }
                0
            }
        };

        let mut mark = 0;
        let outcome = match &head {
            Some(head) if !head.chunked && buf.len() <= total => {
                let b = (case.behavior)(&Req {
                    step: &tags.step,
                    seq,
                    step_seq,
                    v: tags.v,
                    i: tags.i,
                    l: tags.l,
                });
                mark = b.mark;
                respond(
                    &mut stream,
                    &b,
                    shared.edge_margin_ms.load(Ordering::SeqCst),
                )
                .await
            }
            _ => Outcome::ended(Ending::OutOfProtocol),
        };

        let record = Record {
            seq,
            first_on_conn,
            t_read,
            wall_read_us,
            wall_sent_us: outcome.wall_sent_us,
            wall_after_us: outcome.wall_after_us,
            t_head: outcome.t_head,
            t_last: outcome.t_last,
            status: outcome.status,
            body_bytes: outcome.body_bytes,
            ending: outcome.ending,
            tags,
            mark,
        };
        {
            let mut log = case.log.lock().unwrap();
            if log.records.len() >= shared.cap {
                log.overflowed = true;
            } else {
                log.records.push(record);
            }
            case.in_flight.fetch_sub(1, Ordering::SeqCst);
        }

        if !outcome.keep_alive {
            return;
        }
        buf.drain(..total);
        first_on_conn = false;
    }
}

fn location_line(b: &Behavior) -> String {
    b.location
        .as_ref()
        .map_or_else(String::new, |l| format!("Location: {l}\r\n"))
}

/// 붙잡기 → 헤더 → 본문. 어떻게 끝나든 Outcome 하나를 돌려준다.
async fn respond(stream: &mut TcpStream, b: &Behavior, edge_margin_ms: u32) -> Outcome {
    if !b.head_delay.is_zero() {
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
    }

    if let Some(json) = &b.json {
        debug_assert!(json.len() <= MAX_JSON_BODY);
        let close = if b.close { "Connection: close\r\n" } else { "" };
        let location = location_line(b);
        let out = format!(
            "HTTP/1.1 {} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\n{location}{close}\r\n{json}",
            b.status,
            json.len()
        );
        let wall_sent = wall_for_send(b.avoid_edge, edge_margin_ms).await;
        let t_head = Instant::now();
        if stream.write_all(out.as_bytes()).await.is_err() {
            return Outcome::ended(Ending::ClosedBeforeResponse);
        }
        return Outcome {
            ending: Ending::Responded,
            status: b.status,
            t_head: Some(t_head),
            t_last: Some(t_head),
            wall_sent_us: Some(wall_sent),
            wall_after_us: Some(wall_us()),
            body_bytes: json.len() as u64,
            keep_alive: !b.close,
        };
    }

    let mut header = format!(
        "HTTP/1.1 {} X\r\nContent-Length: {}\r\n",
        b.status, b.body_bytes
    );
    header.push_str(&location_line(b));
    if b.close {
        header.push_str("Connection: close\r\n");
    }
    header.push_str("\r\n");

    let one_shot = b.body_spread.is_zero() || b.body_bytes == 0;
    let mut out = Vec::from(header.as_bytes());
    if one_shot {
        out.resize(out.len() + b.body_bytes as usize, b'x');
    }

    let wall_sent = wall_for_send(b.avoid_edge && one_shot, edge_margin_ms).await;
    let t_head = Instant::now();
    if stream.write_all(&out).await.is_err() {
        return Outcome::ended(Ending::ClosedBeforeResponse);
    }
    let mut outcome = Outcome {
        ending: Ending::Responded,
        status: b.status,
        t_head: Some(t_head),
        t_last: Some(t_head),
        wall_sent_us: Some(wall_sent),
        wall_after_us: one_shot.then(wall_us),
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
        let at = t_head + chunk_offset(b.body_spread, i, count);
        tokio::time::sleep_until(tokio::time::Instant::from_std(at)).await;
        let size = base + u64::from(i < extra);
        outcome.t_last = Some(Instant::now());
        if i + 1 == count {
            outcome.wall_sent_us = Some(wall_us());
        }
        if stream.write_all(&vec![b'x'; size as usize]).await.is_err() {
            outcome.ending = Ending::ClosedDuringBody;
            outcome.body_bytes = written;
            outcome.keep_alive = false;
            return outcome;
        }
        written += size;
    }
    outcome.wall_after_us = Some(wall_us());
    outcome
}

/// 조각 `i`를 쓸 시각의 `t_head`로부터의 간격. 마지막 조각은 `spread × 15/16` 자리.
fn chunk_offset(spread: Duration, i: u64, count: u64) -> Duration {
    if count == BODY_CHUNKS {
        return spread / BODY_CHUNKS as u32 * i as u32;
    }
    if count <= 1 {
        return spread / 16 * 15;
    }
    let nanos = spread.as_nanos() * 15 * u128::from(i) / (16 * u128::from(count - 1));
    Duration::from_nanos(nanos as u64)
}
