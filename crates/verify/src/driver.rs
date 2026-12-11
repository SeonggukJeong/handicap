use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, anyhow};
use serde_json::{Value, json};

use crate::cases::{CaseSpec, CompareDef, Prep, Shape, Suite, scenario_yaml, suite};
use crate::compare::{
    CaseOutcome, UNREACHABLE_REASON, compare_with_seconds_at, handicap_tool_values, second_frame,
    steady_info, steady_key,
};
use crate::exports::{CellCheck, ExportFile, export_items};
use crate::exports_compare::{CompareFile, compare_export_items};
use crate::record::{CaseLog, Ending};
use crate::seconds::request_span;
use crate::server::TruthServer;
use crate::tolerance::{Tolerances, default_edge_margin_ms};
use crate::tools::{ALL_TOOLS, Side, ToolKind, ToolRow, build_rows, order_for, truth_of};
use crate::tools_k6::{Load, load_of};
use crate::tools_proc::ScratchDir;
use crate::tools_run::{RunState, ToolBin, ToolRun, run_tool_case};
use crate::wake::{Stalls, WakeDelay, WakeProbe, stall_limit_us};

pub const MIN_VERSION: (u64, u64, u64) = (0, 19, 0);

pub(crate) const SETTLE_SLEEP: Duration = Duration::from_millis(500);
pub(crate) const SETTLE_WITHIN: Duration = Duration::from_secs(5);
const POLL_EVERY: Duration = Duration::from_millis(250);
const HEALTH_LIMIT: Duration = Duration::from_secs(30);
pub(crate) const RUN_EXTRA_SECS: u64 = 120;
const POLL_FAILURES_MAX: u32 = 3;
const STOP_BOUND: Duration = Duration::from_secs(30);
const SPAWN_ATTEMPTS: u32 = 3;
const BIND_SETTLE: Duration = Duration::from_millis(300);

/// 진행 중인 run의 상태.
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub enum SlotState {
    #[default]
    Idle,
    /// run 생성 요청을 보냈고 응답을 아직 받지 못함.
    Creating,
    Running {
        base: String,
        id: String,
    },
}

#[derive(Default, Debug)]
struct SlotInner {
    state: SlotState,
    unaccounted: bool,
}

/// 지금 돌고 있는 run의 자리. 시험이 run 생성 요청을 보내기 직전부터 그 시험이 끝날 때까지 채워지고,
/// 멈추지 못했거나 id가 올바르지 않았던 앞 시험의 run은 따로 기억한다.
#[derive(Clone, Default, Debug)]
pub struct RunSlot(Arc<Mutex<SlotInner>>);

impl RunSlot {
    pub fn state(&self) -> SlotState {
        self.0.lock().unwrap().state.clone()
    }

    /// 돌고 있는 run의 id(`Running`일 때만).
    pub fn get(&self) -> Option<String> {
        match self.state() {
            SlotState::Running { id, .. } => Some(id),
            _ => None,
        }
    }

    /// 이 묶음의 앞 시험에서 멈추지 못했거나 id가 올바르지 않았던 run이 있는가.
    pub fn unaccounted(&self) -> bool {
        self.0.lock().unwrap().unaccounted
    }

    fn set(&self, state: SlotState) {
        self.0.lock().unwrap().state = state;
    }

    fn remember_unaccounted(&self) {
        self.0.lock().unwrap().unaccounted = true;
    }
}

pub struct Target {
    pub base: String,
    pub version: String,
    pub attached: bool,
    /// 붙기 방식에서 읽은 풀 모드 여부. 띄우기 방식은 거짓.
    pub pool: bool,
    child: Option<std::process::Child>,
    dir: Option<PathBuf>,
    in_flight: RunSlot,
}

impl Drop for Target {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(dir) = self.dir.take() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

/// REST 오류를 글자로. 이 글이 「실행 실패」 사유로 보고서에 들어가므로 주소를 뺀다.
pub fn rest_error_text(e: reqwest::Error) -> String {
    e.without_url().to_string()
}

/// 대상이 돌려주는 응답 본문의 상한(바이트, 압축을 푼 뒤).
pub const MAX_BODY: usize = 16 * 1024 * 1024;
const TOO_LARGE: &str = "응답이 너무 큼";
const ECHO_MAX: usize = 2_048;
const BAD_ID: &str = "대상이 돌려준 id가 올바르지 않음";
const BAD_VERSION: &str = "버전 글자를 읽지 못함";

/// 띄운 컨트롤러의 `RUST_LOG`. 호출한 쪽의 값이 INFO를 가려도 `REST listening` 줄이 찍히게 한다.
pub fn controller_rust_log(caller: Option<&str>) -> String {
    match caller {
        Some(v) if !v.is_empty() => format!("{v},controller=info"),
        _ => "info".to_string(),
    }
}

/// run이 `completed`가 아니게 끝났을 때 표준 오류에 적는 줄. 대상이 준 `message`는 `echo_text`를 거친다.
pub fn run_end_line(case_id: &str, status: &str, message: &str) -> String {
    format!(
        "[{case_id}] run이 {status}로 끝남: {}",
        echo_text(message.as_bytes())
    )
}

/// 응답 본문을 조각으로 읽되 `MAX_BODY`를 넘으면 멈춘다.
async fn read_body(mut resp: reqwest::Response) -> Result<Vec<u8>, String> {
    if resp.content_length().is_some_and(|n| n > MAX_BODY as u64) {
        return Err(TOO_LARGE.to_string());
    }
    let mut body = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(rest_error_text)? {
        if body.len() + chunk.len() > MAX_BODY {
            return Err(TOO_LARGE.to_string());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

async fn read_json(resp: reqwest::Response) -> Result<Value, String> {
    let body = read_body(resp).await?;
    serde_json::from_slice(&body).map_err(|e| format!("JSON을 읽지 못함: {e}"))
}

/// 표준 오류에 되풀이할 응답 본문. 2,048바이트(글자 경계)에서 자르고 `\n`·`\t`가 아닌 제어 문자는 바꾼다.
pub fn echo_text(body: &[u8]) -> String {
    let text = String::from_utf8_lossy(body);
    let mut end = text.len().min(ECHO_MAX);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let mut out: String = text[..end]
        .chars()
        .map(|c| {
            if c.is_control() && c != '\n' && c != '\t' {
                '?'
            } else {
                c
            }
        })
        .collect();
    if end < text.len() {
        out.push('…');
    }
    out
}

/// 버전 글자: 전체가 `[0-9A-Za-z.+-]` 1–64자이고 앞부분이 `major.minor.patch`.
fn checked_version(s: &str) -> Option<(u64, u64, u64)> {
    let charset_ok = (1..=64).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'+' | b'-'));
    if !charset_ok {
        return None;
    }
    parse_version(s)
}

/// 26자 Crockford base32(대소문자 무관, `I`·`L`·`O`·`U` 없음).
fn valid_id(s: &str) -> bool {
    s.len() == 26
        && s.bytes().all(|b| {
            let u = b.to_ascii_uppercase();
            u.is_ascii_digit()
                || (u.is_ascii_uppercase() && !matches!(u, b'I' | b'L' | b'O' | b'U'))
        })
}

/// 붙을 주소 검사. 사용자 정보가 든 주소는 늘 거부하고, 루프백이 아닌 호스트는
/// `allow_remote`일 때만 받는다. 오류 글에 주소를 되풀이하지 않는다.
pub fn check_controller_url(url: &str, allow_remote: bool) -> Result<(), String> {
    let parsed =
        reqwest::Url::parse(url).map_err(|_| "--controller 주소를 읽지 못함".to_string())?;
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("--controller 주소에 사용자 정보(user:pass@)가 있어 거부함".to_string());
    }
    let host = parsed.host_str().unwrap_or("");
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    let loopback = match bare.parse::<std::net::IpAddr>() {
        Ok(ip) => ip.is_loopback(),
        Err(_) => host.eq_ignore_ascii_case("localhost"),
    };
    if loopback || allow_remote {
        Ok(())
    } else {
        Err("--controller 주소가 이 PC(127.0.0.0/8, ::1, localhost)가 아니어서 거부함. 정답 서버는 이 PC의 127.0.0.1에만 붙으므로 대상의 부하기도 이 PC에 있어야 한다. 그래도 붙으려면 --allow-remote-controller를 준다.".to_string())
    }
}

/// 붙기 방식의 안전 검사를 끄는 선택.
#[derive(Clone, Copy, Default, Debug)]
pub struct AttachOptions {
    /// 루프백이 아닌 `--controller` 주소를 받는다.
    pub allow_remote: bool,
    /// 풀 모드 Handicap에도 붙는다.
    pub allow_pool: bool,
}

const POOL_REFUSED: &str = "대상 Handicap이 풀 모드여서 거부함. 풀 모드의 run은 다른 PC의 부하기에 맡겨질 수 있고, 그 부하기는 이 PC의 정답 서버에 닿지 못한다. 그래도 붙으려면 --allow-pool을 준다.";

/// `GET /api/pool/workers`의 `pool_mode`. 이 길이 없으면(404) 풀 모드가 아니다.
async fn read_pool_mode(base: &str) -> Result<bool, String> {
    let resp = client()
        .get(format!("{base}/api/pool/workers"))
        .send()
        .await
        .map_err(rest_error_text)?;
    let status = resp.status();
    if status == reqwest::StatusCode::NOT_FOUND {
        return Ok(false);
    }
    if !status.is_success() {
        return Err(format!("HTTP {}", status.as_u16()));
    }
    read_json(resp)
        .await?
        .get("pool_mode")
        .and_then(Value::as_bool)
        .ok_or_else(|| "응답에 pool_mode가 없음".to_string())
}

pub fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let core = s.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

fn client_with_timeout(timeout: Duration) -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(timeout)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .expect("reqwest client")
}

fn client() -> reqwest::Client {
    client_with_timeout(Duration::from_secs(30))
}

async fn get_json(c: &reqwest::Client, url: &str) -> Result<Value, String> {
    let resp = c.get(url).send().await.map_err(rest_error_text)?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("HTTP {}", status.as_u16()));
    }
    read_json(resp).await
}

/// 본문을 바이트로 받는다. 상태가 성공이 아니면 `HTTP <코드>`, 본문은 `MAX_BODY`까지만.
pub async fn get_bytes(c: &reqwest::Client, url: &str) -> Result<Vec<u8>, String> {
    let resp = c.get(url).send().await.map_err(rest_error_text)?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("HTTP {}", status.as_u16()));
    }
    read_body(resp).await
}

async fn send_json(
    c: &reqwest::Client,
    method: reqwest::Method,
    url: &str,
    body: &Value,
) -> Result<Value, String> {
    let resp = c
        .request(method.clone(), url)
        .json(body)
        .send()
        .await
        .map_err(rest_error_text)?;
    let status = resp.status();
    if !status.is_success() {
        let body = read_body(resp).await.unwrap_or_default();
        eprintln!(
            "{method} 응답 HTTP {}: {}",
            status.as_u16(),
            echo_text(&body)
        );
        return Err(format!("HTTP {}", status.as_u16()));
    }
    read_json(resp).await
}

async fn post_json(c: &reqwest::Client, url: &str, body: &Value) -> Result<Value, String> {
    send_json(c, reqwest::Method::POST, url, body).await
}

async fn put_json(c: &reqwest::Client, url: &str, body: &Value) -> Result<Value, String> {
    send_json(c, reqwest::Method::PUT, url, body).await
}

async fn read_version(base: &str) -> anyhow::Result<String> {
    let v = get_json(&client(), &format!("{base}/api/version"))
        .await
        .map_err(|e| anyhow!("버전을 읽지 못함: {e}"))?;
    let version = v
        .get("version")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("버전 응답에 version이 없음"))?
        .to_string();
    let parsed = checked_version(&version).ok_or_else(|| anyhow!(BAD_VERSION))?;
    if parsed < MIN_VERSION {
        return Err(anyhow!(
            "Handicap {version}은 지원하지 않음 (최소 {}.{}.{})",
            MIN_VERSION.0,
            MIN_VERSION.1,
            MIN_VERSION.2
        ));
    }
    Ok(version)
}

/// `parent` 아래에 `stem`, `stem-1`, `stem-2` 순서로 새 폴더를 만든다. 이미 있는 이름은 쓰지 않는다.
/// Unix에서는 모드 0700.
pub fn create_private_dir(parent: &Path, stem: &str) -> std::io::Result<PathBuf> {
    let mut last = std::io::Error::other("임시 폴더 이름이 모두 쓰이고 있음");
    for attempt in 0..3 {
        let name = if attempt == 0 {
            stem.to_string()
        } else {
            format!("{stem}-{attempt}")
        };
        let dir = parent.join(name);
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        match builder.create(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => last = e,
            Err(e) => return Err(e),
        }
    }
    Err(last)
}

/// 글자에서 ANSI 색 코드(`ESC [ … 끝 글자`)를 뺀다.
fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.next() == Some('[') {
                for d in chars.by_ref() {
                    if ('@'..='~').contains(&d) {
                        break;
                    }
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// 컨트롤러 로그에 `addr=<addr>`가 붙은 `REST listening` 줄이 있는가.
pub fn log_has_rest_listening(log: &str, addr: &str) -> bool {
    let key = format!("addr={addr}");
    strip_ansi(log).lines().any(|line| {
        line.contains("REST listening")
            && line.match_indices(&key).any(|(at, _)| {
                !line[at + key.len()..]
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_digit())
            })
    })
}

fn child_alive(child: &mut Option<std::process::Child>) -> bool {
    child
        .as_mut()
        .is_some_and(|ch| matches!(ch.try_wait(), Ok(None)))
}

fn log_tail(path: &Path) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(20)..].join("\n")
}

impl Target {
    pub async fn spawn(controller: &Path, worker: &Path) -> anyhow::Result<Target> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = create_private_dir(
            &std::env::temp_dir(),
            &format!("handicap-verify-{}-{nanos}", std::process::id()),
        )
        .context("임시 폴더를 만들지 못함")?;
        let mut target = Target {
            base: String::new(),
            version: String::new(),
            attached: false,
            pool: false,
            child: None,
            dir: Some(dir.clone()),
            in_flight: RunSlot::default(),
        };

        let mut last_err = anyhow!("컨트롤러를 띄우지 못함");
        for _ in 0..SPAWN_ATTEMPTS {
            let started = match target.start_once(controller, worker, &dir).await {
                Ok(()) => {
                    target.version = read_version(&target.base).await?;
                    tokio::time::sleep(BIND_SETTLE).await;
                    if child_alive(&mut target.child) {
                        Ok(())
                    } else {
                        Err(anyhow!("버전을 읽은 뒤 컨트롤러가 끝남"))
                    }
                }
                Err(e) => Err(e),
            };
            match started {
                Ok(()) => return Ok(target),
                Err(e) => {
                    if let Some(mut child) = target.child.take() {
                        let _ = child.kill();
                        let _ = child.wait();
                    }
                    last_err = e;
                }
            }
        }
        Err(last_err)
    }

    async fn start_once(
        &mut self,
        controller: &Path,
        worker: &Path,
        dir: &Path,
    ) -> anyhow::Result<()> {
        let l1 = std::net::TcpListener::bind("127.0.0.1:0")?;
        let l2 = std::net::TcpListener::bind("127.0.0.1:0")?;
        let rest_port = l1.local_addr()?.port();
        let grpc_port = l2.local_addr()?.port();
        drop((l1, l2));

        let log_path = dir.join("controller.log");
        let log = std::fs::File::create(&log_path)?;
        let rest_addr = format!("127.0.0.1:{rest_port}");
        let child = std::process::Command::new(controller)
            .arg("--db")
            .arg(dir.join("verify.db"))
            .arg("--rest")
            .arg(&rest_addr)
            .arg("--grpc")
            .arg(format!("127.0.0.1:{grpc_port}"))
            .arg("--worker-bin")
            .arg(worker)
            .args(["--worker-mode", "subprocess"])
            .env(
                "RUST_LOG",
                controller_rust_log(std::env::var("RUST_LOG").ok().as_deref()),
            )
            .stdin(std::process::Stdio::null())
            .stdout(log.try_clone()?)
            .stderr(log)
            .spawn()
            .context("컨트롤러를 띄우지 못함")?;
        self.child = Some(child);
        self.base = format!("http://{rest_addr}");

        let c = client_with_timeout(Duration::from_secs(1));
        let deadline = Instant::now() + HEALTH_LIMIT;
        loop {
            // 컨트롤러는 REST를 묶기 전에 `REST listening` 줄을 찍으므로 그 줄만으로는
            // 묶기가 성공했다는 증거가 아니다.
            if let Ok(r) = c.get(format!("{}/api/health", self.base)).send().await
                && r.status().is_success()
                && child_alive(&mut self.child)
                && log_has_rest_listening(
                    &std::fs::read_to_string(&log_path).unwrap_or_default(),
                    &rest_addr,
                )
            {
                return Ok(());
            }
            let exited = self
                .child
                .as_mut()
                .and_then(|ch| ch.try_wait().ok().flatten());
            if exited.is_some() || Instant::now() >= deadline {
                return Err(anyhow!(
                    "컨트롤러가 뜨지 않음. 로그 끝 20줄:\n{}",
                    log_tail(&log_path)
                ));
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }

    /// 안전 검사를 모두 켠 채 붙는다.
    pub async fn attach(base_url: &str) -> anyhow::Result<Target> {
        Self::attach_with(base_url, AttachOptions::default()).await
    }

    /// 주소 검사 → 버전 확인 → 풀 모드 확인. 주소 검사는 어떤 연결보다 먼저다.
    pub async fn attach_with(base_url: &str, opts: AttachOptions) -> anyhow::Result<Target> {
        check_controller_url(base_url, opts.allow_remote).map_err(|e| anyhow!(e))?;
        let base = base_url.trim_end_matches('/').to_string();
        let version = read_version(&base).await?;
        let pool = read_pool_mode(&base)
            .await
            .map_err(|e| anyhow!("풀 모드 여부를 읽지 못함: {e}"))?;
        if pool && !opts.allow_pool {
            return Err(anyhow!(POOL_REFUSED));
        }
        Ok(Target {
            base,
            version,
            attached: true,
            pool,
            child: None,
            dir: None,
            in_flight: RunSlot::default(),
        })
    }

    /// 진행 중인 run을 가리키는 자리(복제본은 같은 자리를 본다).
    pub fn in_flight(&self) -> RunSlot {
        self.in_flight.clone()
    }

    /// 붙기 방식에서 진행 중인 run이 있으면 중단을 요청하고 끝난 상태를 `STOP_BOUND`까지 본다.
    /// 멈출 run이 없거나 띄우기 방식이면 None(띄우기 방식은 `Target`을 버리면 컨트롤러가 끝난다).
    pub async fn stop_in_flight(&self) -> Option<bool> {
        if !self.attached {
            return None;
        }
        let id = self.in_flight.get()?;
        eprintln!("run을 멈추는 중(최대 60초)");
        Some(stop_run(&self.base, &id, STOP_BOUND).await)
    }
}

#[derive(Debug)]
pub enum WaitOutcome {
    /// `completed`·`failed`·`aborted` 가운데 하나.
    Terminal(String),
    LimitExceeded,
    RestError(String),
}

pub async fn wait_run(base: &str, id: &str, limit: Duration) -> WaitOutcome {
    let c = client();
    let deadline = Instant::now() + limit;
    let mut failures = 0;
    loop {
        match get_json(&c, &format!("{base}/api/runs/{id}")).await {
            Err(e) => {
                failures += 1;
                if failures >= POLL_FAILURES_MAX {
                    return WaitOutcome::RestError(e);
                }
            }
            Ok(v) => {
                failures = 0;
                if let Some(s) = v.get("status").and_then(Value::as_str)
                    && matches!(s, "completed" | "failed" | "aborted")
                {
                    return WaitOutcome::Terminal(s.to_string());
                }
            }
        }
        if Instant::now() >= deadline {
            return WaitOutcome::LimitExceeded;
        }
        tokio::time::sleep(POLL_EVERY).await;
    }
}

/// 끝나지 않은 run에 중단을 요청하고 끝난 상태가 확인될 때까지 `bound` 동안 본다.
pub async fn stop_run(base: &str, id: &str, bound: Duration) -> bool {
    let _ = client()
        .post(format!("{base}/api/runs/{id}/abort"))
        .send()
        .await;
    matches!(wait_run(base, id, bound).await, WaitOutcome::Terminal(_))
}

pub const HALTED_REASON: &str = "앞 시험의 run을 멈추지 못해 돌리지 않음";
pub const NOT_REACHED_REASON: &str = "앞 시험에서 부하기가 정답 서버에 닿지 않아 돌리지 않음";

pub const SKIP_ATTACHED: &str = "대상 Handicap의 설정(부하기당 VU 수)을 바꿔야 하므로 검증 도구가 직접 띄운 Handicap에서만 돌린다";
pub const SKIP_POOL: &str =
    "풀 모드 대상은 붙어 있는 부하기를 모두 쓰므로 부하기 수를 시험이 정할 수 없다";
pub const SETTINGS_READ_FAILED: &str = "대상의 설정을 읽지 못함";
pub const SETTING_PUT_FAILED: &str = "대상의 설정을 바꾸지 못함";
pub const SETTING_RESTORE_FAILED: &str = "바꾼 설정을 되돌리지 못함";
pub const SETTING_DIRTY_REASON: &str = "앞 시험이 바꾼 설정을 되돌리지 못해 돌리지 않음";

const OPEN_WORKERS_KEY: &str = "max_open_loop_worker_count";
const CAPACITY_KEY: &str = "worker_capacity_vus";
const BACKSTOP_KEY: &str = "run_backstop_grace_seconds";

#[derive(Debug, PartialEq, Eq)]
pub enum Precheck {
    Run,
    Skip(String),
    Fail(String),
}

/// 시험을 돌려도 되는지. 대상에 요청을 보내는 것은 `Prep::OpenWorkers`·`Prep::SingleWorker`·`Prep::BackstopGrace`에서 `GET /api/settings` 한 번뿐이다.
pub async fn precheck(target: &Target, prep: Prep) -> Precheck {
    if let Prep::BackstopGrace(min) = prep {
        let Some(v) = read_setting_i64(&target.base, BACKSTOP_KEY).await else {
            return Precheck::Fail(SETTINGS_READ_FAILED.to_string());
        };
        return if v < i64::from(min) {
            Precheck::Skip(format!(
                "대상 설정(run 감시 여유 {v}초)이 61초 응답을 기다리기에 짧다({min}초 이상이어야 한다)"
            ))
        } else {
            Precheck::Run
        };
    }
    if prep == Prep::None {
        return Precheck::Run;
    }
    if target.pool {
        return Precheck::Skip(SKIP_POOL.to_string());
    }
    match prep {
        Prep::None | Prep::BackstopGrace(_) => Precheck::Run,
        Prep::CapacityVus(_) if target.attached => Precheck::Skip(SKIP_ATTACHED.to_string()),
        Prep::CapacityVus(_) => Precheck::Run,
        Prep::SingleWorker(vus) => {
            let Some(limit) = read_setting_i64(&target.base, CAPACITY_KEY).await else {
                return Precheck::Fail(SETTINGS_READ_FAILED.to_string());
            };
            if limit < i64::from(vus) {
                Precheck::Skip(format!(
                    "대상 설정(부하기당 VU 수 {limit})으로는 VU {vus}이 부하기 여러 대로 나뉜다"
                ))
            } else {
                Precheck::Run
            }
        }
        Prep::OpenWorkers(n) => {
            let Some(limit) = read_setting_i64(&target.base, OPEN_WORKERS_KEY).await else {
                return Precheck::Fail(SETTINGS_READ_FAILED.to_string());
            };
            if limit < i64::from(n) {
                Precheck::Skip(format!(
                    "대상 설정(열린 루프 워커 수 상한 {limit})이 부하기 {n}대를 허용하지 않는다"
                ))
            } else {
                Precheck::Run
            }
        }
    }
}

async fn read_setting_i64(base: &str, key: &str) -> Option<i64> {
    let v = get_json(&client(), &format!("{base}/api/settings"))
        .await
        .ok()?;
    v.get("settings")?
        .as_array()?
        .iter()
        .find(|s| s.get("key").and_then(Value::as_str) == Some(key))?
        .get("value")?
        .as_i64()
}

#[derive(Debug, PartialEq, Eq)]
pub enum SettingRun<T> {
    PutFailed { restored: bool },
    Ran { value: T, restored: bool },
}

async fn request_ok(req: reqwest::RequestBuilder) -> bool {
    match req.send().await {
        Ok(resp) => resp.status().is_success(),
        Err(_) => false,
    }
}

/// `PUT /api/settings/{key}` → body → `DELETE /api/settings/{key}`. PUT이 실패하면 body를 돌리지 않는다.
/// DELETE는 PUT의 성패와 body의 결과에 상관없이 한 번 보낸다. 띄우기 방식에서만 부른다.
pub async fn with_setting<T>(
    base: &str,
    key: &str,
    value: i64,
    body: impl Future<Output = T>,
) -> SettingRun<T> {
    let c = client();
    let url = format!("{base}/api/settings/{key}");
    let put_ok = request_ok(c.put(&url).json(&json!({ "value": value }))).await;
    let ran = if put_ok { Some(body.await) } else { None };
    let restored = request_ok(c.delete(&url)).await;
    match ran {
        Some(value) => SettingRun::Ran { value, restored },
        None => SettingRun::PutFailed { restored },
    }
}

/// 설정을 넣고 되돌린 결과에서 그 시험의 「실행 실패」 사유. 없으면 None.
pub fn setting_failure<T>(r: &SettingRun<T>) -> Option<&'static str> {
    match r {
        SettingRun::Ran { restored: true, .. } => None,
        SettingRun::PutFailed { restored: true } => Some(SETTING_PUT_FAILED),
        SettingRun::Ran {
            restored: false, ..
        }
        | SettingRun::PutFailed { restored: false } => Some(SETTING_RESTORE_FAILED),
    }
}

pub struct Bounds {
    /// None이면 시험 길이에 `RUN_EXTRA_SECS`를 더한 값.
    pub run_limit: Option<Duration>,
    pub stop: Duration,
    /// 경계 피하기 여유(ms). None이면 그 판의 기본값.
    pub edge_margin_ms: Option<u32>,
    /// 그 id의 시험만 돌린다. 묶음에 없는 id면 `run_suite_with`가 Err.
    pub only: Option<String>,
    /// 참이면 리포트를 비교 직후 버린다(`keep_records`여도 `CaseResult::reports`가 빈다).
    /// 요청 기록만 쓰는 CLI가 켠다 — 시험 수만큼 리포트가 쌓이지 않게.
    pub drop_reports: bool,
    /// 참이면 비교한 시험마다 내보낸 파일과 리포트를 맞댄 칸을 `CaseResult::export_checks`에 남긴다.
    pub dump_exports: bool,
    /// None = 도구 견주기 판이 아님. Handicap은 넣지 않는다.
    pub tools: Option<Vec<(ToolKind, ToolPlan)>>,
}

impl Default for Bounds {
    fn default() -> Self {
        Bounds {
            run_limit: None,
            stop: STOP_BOUND,
            edge_margin_ms: None,
            only: None,
            drop_reports: false,
            dump_exports: false,
            tools: None,
        }
    }
}

/// 판 전체에서 그 도구를 돌리는가.
pub enum ToolPlan {
    Use(ToolBin),
    Skip(&'static str),
}

pub struct ToolStatus {
    pub kind: ToolKind,
    pub version: Option<String>,
    pub skipped: Option<&'static str>,
}

pub struct CaseTools {
    pub order: Vec<ToolKind>,
    pub runs: Vec<ToolRun>,
    pub rows: Vec<ToolRow>,
    /// 그 시험의 부하가 초당 도착 수 고정(`Load::Rate`)이다 — JMeter는 `OpenModelThreadGroup`으로 건다.
    pub open_model: bool,
}

pub const TOOL_HALTED: &str = "앞에서 돈 것이 끝났는지 알 수 없어 돌리지 않음";

/// Handicap의 그 시험을 도구 견주기의 한 실행으로. 「돌리지 않음」 사유 넷은 기존 루프가 `ExecFailed`로 내므로
/// 여기서 `Skipped`로 옮긴다(기존 `CaseOutcome`은 그대로 둔다).
pub fn handicap_run(
    spec: &CaseSpec,
    outcome: &CaseOutcome,
    log: &CaseLog,
    reports: &BTreeMap<String, Value>,
    wake: Option<WakeDelay>,
    stalls: Option<Stalls>,
) -> ToolRun {
    let mut side = None;
    let state = match outcome {
        CaseOutcome::Compared(_) => match truth_of(log) {
            Err(m) => RunState::Failed(m.to_string()),
            Ok(truth) => match handicap_tool_values(spec, reports, truth.error_responses) {
                Err(m) => RunState::Failed(m.to_string()),
                Ok(values) => {
                    side = Some(Side {
                        tool: ToolKind::Handicap,
                        truth,
                        values,
                    });
                    RunState::Ran
                }
            },
        },
        CaseOutcome::ExecFailed(m)
            if [
                HALTED_REASON,
                NOT_REACHED_REASON,
                SETTING_DIRTY_REASON,
                TOOL_HALTED,
            ]
            .contains(&m.as_str()) =>
        {
            RunState::Skipped(m.clone())
        }
        CaseOutcome::ExecFailed(m) => RunState::Failed(m.clone()),
        CaseOutcome::Skipped(m) => RunState::Skipped(m.clone()),
    };
    ToolRun {
        kind: ToolKind::Handicap,
        state,
        requests: log.records.len() as u64,
        new_conn_requests: log.records.iter().filter(|r| r.first_on_conn).count() as u64,
        wake,
        stalls,
        side,
        log: None,
        may_still_run: false,
    }
}

/// 시험 하나의 실행들에서 줄을 만든다. `runs`는 돌리기로 한 도구 전부(Handicap 포함), 순서 무관.
pub fn case_tools(order: Vec<ToolKind>, mut runs: Vec<ToolRun>) -> CaseTools {
    runs.sort_by_key(|r| ALL_TOOLS.iter().position(|k| *k == r.kind));
    let complete = runs.iter().all(|r| matches!(r.state, RunState::Ran));
    let sides: Vec<Side> = runs.iter().filter_map(|r| r.side.clone()).collect();
    let rows = if sides.is_empty() {
        Vec::new()
    } else {
        build_rows(&sides, complete)
    };
    CaseTools {
        order,
        runs,
        rows,
        open_model: false,
    }
}

fn skipped_run(kind: ToolKind) -> ToolRun {
    ToolRun {
        kind,
        state: RunState::Skipped(TOOL_HALTED.to_string()),
        requests: 0,
        new_conn_requests: 0,
        wake: None,
        stalls: None,
        side: None,
        log: None,
        may_still_run: false,
    }
}

/// 도구 하나를 시험 하나에 대고 돌릴 때 판 전체에서 같은 것들.
pub struct ToolEnv<'a> {
    pub server: &'a TruthServer,
    pub scratch: &'a ScratchDir,
    pub os: &'a str,
    pub keep_records: bool,
}

/// 판 루프가 쓰는 도구 실행 — 도구 종류에 맞는 실행 함수를 부른다.
pub async fn run_tool(
    kind: ToolKind,
    bin: &ToolBin,
    spec: &CaseSpec,
    env: &ToolEnv<'_>,
) -> ToolRun {
    match kind {
        ToolKind::K6 | ToolKind::JMeter => {
            let limit = Duration::from_secs(spec.duration_secs + RUN_EXTRA_SECS);
            run_tool_case(
                kind,
                env.server,
                bin,
                spec,
                env.scratch,
                limit,
                env.os,
                env.keep_records,
            )
            .await
        }
        ToolKind::Handicap => {
            unreachable!("Handicap은 도구 무리에 들지 않는다 — 판 루프가 따로 돌린다")
        }
    }
}

/// Handicap 앞(또는 뒤)의 도구들을 `runner`로 차례로 돌려 `out`에 더한다. 멈춤이 켜져 있으면 돌리지 않고
/// 「돌리지 않음」으로 적는다. 부하가 아직 돌고 있을 수 있는 실행(`may_still_run`)은 멈춤을 켠다(R15).
pub async fn run_group<R>(
    bins: &[(ToolKind, &ToolBin)],
    spec: &CaseSpec,
    env: &ToolEnv<'_>,
    tool_halted: &mut bool,
    out: &mut Vec<ToolRun>,
    runner: &R,
) where
    R: AsyncFn(ToolKind, &ToolBin, &CaseSpec, &ToolEnv<'_>) -> ToolRun,
{
    for (kind, bin) in bins {
        if *tool_halted {
            out.push(skipped_run(*kind));
            continue;
        }
        let run = runner(*kind, bin, spec, env).await;
        *tool_halted |= run.may_still_run;
        out.push(run);
    }
}

/// Handicap의 그 시험을 돌리지 않을 사유(앞 시험들이 남긴 상태에서). None이면 `precheck`로 넘어간다.
/// 도구 때문에 멈춘 것은 Handicap 자신의 멈춤이 없을 때만 그 사유로 적는다.
pub fn handicap_gate(
    tool_halted: bool,
    halted: bool,
    not_reached: bool,
    settings_dirty: bool,
) -> Option<&'static str> {
    if tool_halted && !halted {
        Some(TOOL_HALTED)
    } else if halted {
        Some(HALTED_REASON)
    } else if not_reached {
        Some(NOT_REACHED_REASON)
    } else if settings_dirty {
        Some(SETTING_DIRTY_REASON)
    } else {
        None
    }
}

type StructureSummary = (Vec<(String, u64, u64)>, Option<(u64, u64)>);

/// 구조 시험의 스텝별 (요청 수, 새 연결 요청 수)와 (VU 수, 반복 수). VU·반복은 본 스텝 기록 기준.
fn structure_summary(spec: &crate::cases::CaseSpec, log: &CaseLog) -> StructureSummary {
    let Some(st) = &spec.structure else {
        return (Vec::new(), None);
    };
    let steps = st
        .steps
        .iter()
        .map(|d| {
            let of = || log.records.iter().filter(|r| r.tags.step == d.name);
            (
                d.name.to_string(),
                of().count() as u64,
                of().filter(|r| r.first_on_conn).count() as u64,
            )
        })
        .collect();
    let main: Vec<&crate::record::Record> = log
        .records
        .iter()
        .filter(|r| st.steps.iter().any(|d| !d.setup && d.name == r.tags.step))
        .collect();
    let vus: std::collections::BTreeSet<u32> = main.iter().filter_map(|r| r.tags.v).collect();
    let iters: std::collections::BTreeSet<(u32, u32)> = main
        .iter()
        .filter_map(|r| Some((r.tags.v?, r.tags.i?)))
        .collect();
    (steps, Some((vus.len() as u64, iters.len() as u64)))
}

pub struct CaseResult {
    pub id: &'static str,
    pub title: &'static str,
    pub condition: String,
    /// 붙기 방식만 Some.
    pub run_id: Option<String>,
    pub new_conn_requests: u64,
    /// `[Responded, ClosedBeforeResponse, ClosedDuringBody, OutOfProtocol]` 순서.
    pub endings: [u64; 4],
    pub outcome: CaseOutcome,
    pub log: Option<CaseLog>,
    pub reports: BTreeMap<String, Value>,
    /// 내보낸 파일과 리포트를 맞댄 칸. `Bounds::dump_exports`가 참이고 비교한 시험일 때만 찬다.
    pub export_checks: Vec<CellCheck>,
    /// 구조 시험만: (스텝 이름, 요청 수, 새 연결 요청 수), 시험 정의의 스텝 순서.
    pub step_new_conn: Vec<(String, u64, u64)>,
    /// 구조 시험만: (VU 수, 반복 수).
    pub tag_summary: Option<(u64, u64)>,
    /// 시험 정의에 준비 스텝이 있다.
    pub has_setup: bool,
    /// 시험 정의에 부하기 구성이 있다.
    pub fanout: bool,
    /// 시험 정의의 모양이 리다이렉트다.
    pub redirect: bool,
    /// 이 시험이 도는 동안 잰 깨어남 지연. 돌리지 않은 시험은 None.
    pub wake: Option<WakeDelay>,
    /// 이 시험이 도는 동안의 멈춤. 재지 않은 시험과 기준이 없는 운영체제는 None.
    pub stalls: Option<Stalls>,
    /// 초별 줄을 만든 시험의 초마다 두 쪽 값(`raw.json`에 싣는다). 비교하지 못한 시험은 None.
    pub seconds: Option<Value>,
    /// 유지 구간을 맞댄 시험의 구간(기준 초부터 센 시작·끝 초와 측정 초 수). 그 밖의 시험은 None.
    pub steady: Option<Value>,
    /// 시험 정의가 60초를 넘는 응답을 담는다.
    pub over60: bool,
    /// 비교 시험이다(run 여럿을 만든다). 이 시험의 `run_id`는 None.
    pub compare: bool,
    /// 붙기 방식의 비교 시험만: 만든 run의 id, 만든 순서(실패한 run 포함). 그 밖은 빈 벡터.
    pub run_ids: Vec<String>,
    /// 도구 견주기 판만 Some.
    pub tools: Option<CaseTools>,
}

pub struct SuiteResult {
    pub version: String,
    pub started_utc: String,
    pub os: &'static str,
    pub cores: usize,
    pub elapsed_secs: u64,
    pub tolerances_measured_here: bool,
    pub suite: Suite,
    /// 경계 피하기 여유(ms).
    pub edge_margin_ms: u32,
    /// 여유가 그 판의 기본값이다.
    pub edge_margin_default: bool,
    /// `--only`로 시험 하나만 돌렸으면 그 id.
    pub only: Option<String>,
    pub cases: Vec<CaseResult>,
    /// 도구 견주기 판이 아니면 빈 벡터.
    pub tools: Vec<ToolStatus>,
}

struct Executed {
    run_id: String,
    /// `POST /api/runs`를 보내기 직전의 벽시계(UNIX ms). 시계를 읽지 못했으면 None.
    posted_wall_ms: Option<u64>,
    log: CaseLog,
    reports: BTreeMap<String, Value>,
    /// 받은 내보내기 파일. `reports`에는 섞지 않는다.
    exports: Vec<ExportFile>,
}

/// 시험 하나가 끝까지 돈 결과.
enum Done {
    Single(Box<Executed>),
    Compare(Fetched),
}

struct Failure {
    run_id: Option<String>,
    reason: String,
    /// run이 끝나지 않았고 멈춘 것도 확인하지 못함.
    still_running: bool,
}

fn plain_failure(reason: String) -> Failure {
    Failure {
        run_id: None,
        reason,
        still_running: false,
    }
}

/// 받을 리포트마다 (맵 열쇠, 리포트 주소 뒤에 붙일 질의 글).
pub fn report_queries(spec: &CaseSpec) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for &name in spec.samples {
        if spec.steady.is_none() {
            let q = if name.is_empty() {
                String::new()
            } else {
                format!("?sample={name}")
            };
            out.push((name.to_string(), q));
        } else {
            let tail = if name.is_empty() {
                String::new()
            } else {
                format!("&sample={name}")
            };
            out.push((name.to_string(), format!("?basis=whole{tail}")));
            out.push((steady_key(name), format!("?basis=steady{tail}")));
        }
    }
    out
}

/// 내보내기 파일 하나를 받을 계획.
pub struct ExportFetch {
    pub basis: &'static str,
    /// 리포트·파일 주소 뒤에 붙일 질의 글.
    pub query: &'static str,
    /// 맞댈 리포트가 `report_queries`의 이 열쇠로 이미 받아져 있으면 그 열쇠. 없으면 더 받는다.
    pub reuse: Option<String>,
}

/// 시험이 받을 내보내기 파일들. 유지 구간이 있으면 두 기준, 없으면 기준 없는 하나.
pub fn export_plan(spec: &CaseSpec) -> Vec<ExportFetch> {
    let queries = report_queries(spec);
    let reuse_of = |query: &str| {
        queries
            .iter()
            .find(|(_, q)| q == query)
            .map(|(k, _)| k.clone())
    };
    let bases: &[(&'static str, &'static str)] = if spec.steady.is_none() {
        &[("", "")]
    } else {
        &[("whole", "?basis=whole"), ("steady", "?basis=steady")]
    };
    bases
        .iter()
        .map(|&(basis, query)| ExportFetch {
            basis,
            query,
            reuse: reuse_of(query),
        })
        .collect()
}

/// 끝까지 돈 run 하나.
struct Ran {
    run_id: String,
    /// `POST /api/runs`를 보내기 직전의 벽시계(UNIX ms). 시계를 읽지 못했으면 None.
    posted_wall_ms: Option<u64>,
    log: CaseLog,
}

fn failure(run: Option<&String>, reason: String) -> Failure {
    Failure {
        run_id: run.cloned(),
        reason,
        still_running: false,
    }
}

/// run을 만들어 끝날 때까지 기다리고 정답 서버 기록이 정착하기까지 본다.
/// 실패하면 `Failure`(만든 run의 id, 사유, run이 아직 돌 수 있는지).
/// `earlier`는 같은 시험에서 앞서 만든 run의 id다. 같은 id가 다시 오면 그 run을
/// 가리킬 수 없으므로 돌고 있는 것으로 본다.
async fn run_and_settle(
    c: &reqwest::Client,
    target: &Target,
    server: &TruthServer,
    spec: &CaseSpec,
    scenario_id: &str,
    bounds: &Bounds,
    earlier: &[String],
) -> Result<Ran, Failure> {
    target.in_flight.set(SlotState::Creating);
    let posted_wall_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_millis() as u64);
    let run = post_json(
        c,
        &format!("{}/api/runs", target.base),
        &json!({ "scenario_id": scenario_id, "profile": spec.profile, "env": {} }),
    )
    .await
    .map_err(|e| failure(None, format!("run 생성 실패: {e}")))?;
    let run_id = run
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| failure(None, "run 응답에 id가 없음".to_string()))?
        .to_string();
    if !valid_id(&run_id) {
        // run은 만들어졌지만 그 id로는 멈출 수 없으므로 돌고 있는 것으로 본다.
        return Err(Failure {
            run_id: None,
            reason: BAD_ID.to_string(),
            still_running: true,
        });
    }
    if earlier.iter().any(|e| e.eq_ignore_ascii_case(&run_id)) {
        return Err(Failure {
            run_id: None,
            reason: SAME_RUN_ID.to_string(),
            still_running: true,
        });
    }

    target.in_flight.set(SlotState::Running {
        base: target.base.clone(),
        id: run_id.clone(),
    });

    let limit = bounds
        .run_limit
        .unwrap_or(Duration::from_secs(spec.duration_secs + RUN_EXTRA_SECS));
    let unfinished = |reason: String| async {
        let stopped = stop_run(&target.base, &run_id, bounds.stop).await;
        Failure {
            run_id: Some(run_id.clone()),
            reason,
            still_running: !stopped,
        }
    };
    match wait_run(&target.base, &run_id, limit).await {
        WaitOutcome::Terminal(s) if s == "completed" => {}
        WaitOutcome::Terminal(s) => {
            if let Ok(v) = get_json(c, &format!("{}/api/runs/{run_id}", target.base)).await {
                eprintln!(
                    "{}",
                    run_end_line(
                        spec.id,
                        &s,
                        v.get("message").and_then(Value::as_str).unwrap_or("")
                    )
                );
            }
            return Err(failure(Some(&run_id), format!("run이 {s}로 끝남")));
        }
        WaitOutcome::LimitExceeded => {
            return Err(unfinished("run이 끝나지 않음".to_string()).await);
        }
        WaitOutcome::RestError(e) => {
            return Err(unfinished(format!("run 상태를 읽지 못함: {e}")).await);
        }
    }

    tokio::time::sleep(SETTLE_SLEEP).await;
    let settled = server.take_settled(spec.id, SETTLE_WITHIN).await;
    if settled.unsettled > 0 {
        return Err(failure(
            Some(&run_id),
            "정답 서버 기록이 정착하지 않음".to_string(),
        ));
    }
    Ok(Ran {
        run_id,
        posted_wall_ms,
        log: settled.log,
    })
}

/// 비교 시험이 끝까지 돌고 받아 둔 것.
struct Fetched {
    run_ids: Vec<String>,
    /// run마다의 리포트(인자 없음), 만든 순서.
    reports: Vec<Value>,
    /// 기준 run마다의 `compare.csv`·`compare.xlsx`, 만든 순서.
    files: Vec<CompareFile>,
    /// 첫 run을 기준으로 한 번만 받은 `compare-insights.csv`.
    insights_csv: Result<Vec<u8>, String>,
}

/// 시나리오 응답에서 읽은 현재 `version`과 마지막으로 보낸 YAML.
struct Authored {
    id: String,
    version: Option<u64>,
    yaml: String,
}

const NO_VERSION: &str = "시나리오 응답에 version이 없음";
const SAME_RUN_ID: &str = "대상이 같은 run id를 두 번 돌려줌";

/// 비교 시험의 run마다 시나리오를 만들거나 고쳐 run을 돌리고, 끝나면 리포트와 기준별 `compare.csv`·`compare.xlsx`를 받는다.
/// 만든 run의 id는 실패해도 `created`에 남는다.
async fn execute_compare(
    c: &reqwest::Client,
    target: &Target,
    server: &TruthServer,
    def: &CompareDef,
    stamp: &str,
    bounds: &Bounds,
    created: &mut Vec<String>,
) -> Result<Fetched, Failure> {
    let mut authored: Option<Authored> = None;
    for run in &def.runs {
        server.register(run.id, run.behavior.clone());
        let yaml = scenario_yaml(run, server.addr(), stamp);
        let scenario_id = match authored.take() {
            None => {
                let sc = post_json(
                    c,
                    &format!("{}/api/scenarios", target.base),
                    &json!({ "yaml": yaml }),
                )
                .await
                .map_err(|e| plain_failure(format!("시나리오 생성 실패: {e}")))?;
                let id = sc
                    .get("id")
                    .and_then(Value::as_str)
                    .ok_or_else(|| plain_failure("시나리오 응답에 id가 없음".to_string()))?;
                if !valid_id(id) {
                    return Err(plain_failure(BAD_ID.to_string()));
                }
                authored = Some(Authored {
                    id: id.to_string(),
                    version: sc.get("version").and_then(Value::as_u64),
                    yaml,
                });
                id.to_string()
            }
            Some(prev) if prev.yaml == yaml => {
                let id = prev.id.clone();
                authored = Some(prev);
                id
            }
            Some(prev) => {
                let version = prev
                    .version
                    .ok_or_else(|| plain_failure(NO_VERSION.to_string()))?;
                let sc = put_json(
                    c,
                    &format!("{}/api/scenarios/{}", target.base, prev.id),
                    &json!({ "yaml": yaml, "version": version }),
                )
                .await
                .map_err(|e| plain_failure(format!("시나리오 고치기 실패: {e}")))?;
                authored = Some(Authored {
                    id: prev.id.clone(),
                    version: sc.get("version").and_then(Value::as_u64),
                    yaml,
                });
                prev.id
            }
        };
        match run_and_settle(c, target, server, run, &scenario_id, bounds, created).await {
            Ok(ran) => created.push(ran.run_id),
            Err(f) => {
                created.extend(f.run_id.clone());
                return Err(f);
            }
        }
    }
    let scenario_id = authored.map(|a| a.id).unwrap_or_default();
    let mut reports = Vec::with_capacity(created.len());
    for id in created.iter() {
        let url = format!("{}/api/runs/{id}/report", target.base);
        let r = get_json(c, &url)
            .await
            .map_err(|e| plain_failure(format!("리포트를 읽지 못함: {e}")))?;
        reports.push(r);
    }
    let all = created.join(",");
    let mut files = Vec::with_capacity(created.len());
    for (base, id) in created.iter().enumerate() {
        let url = |ext: &str| {
            format!(
                "{}/api/scenarios/{scenario_id}/runs/compare.{ext}?run_ids={all}&baseline={id}",
                target.base
            )
        };
        let csv = get_bytes(c, &url("csv")).await;
        let xlsx = get_bytes(c, &url("xlsx")).await;
        files.push(CompareFile { base, csv, xlsx });
    }
    let insights_url = format!(
        "{}/api/scenarios/{scenario_id}/runs/compare-insights.csv?run_ids={all}&baseline={}",
        target.base,
        created.first().map(String::as_str).unwrap_or_default()
    );
    let insights_csv = get_bytes(c, &insights_url).await;
    Ok(Fetched {
        run_ids: created.clone(),
        reports,
        files,
        insights_csv,
    })
}

/// 실패하면 `Failure`(만든 run의 id, 사유, run이 아직 돌 수 있는지).
async fn execute(
    c: &reqwest::Client,
    target: &Target,
    server: &TruthServer,
    spec: &CaseSpec,
    stamp: &str,
    bounds: &Bounds,
) -> Result<Executed, Failure> {
    server.register(spec.id, spec.behavior.clone());
    let yaml = scenario_yaml(spec, server.addr(), stamp);
    let sc = post_json(
        c,
        &format!("{}/api/scenarios", target.base),
        &json!({ "yaml": yaml }),
    )
    .await
    .map_err(|e| failure(None, format!("시나리오 생성 실패: {e}")))?;
    let scenario_id = sc
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| failure(None, "시나리오 응답에 id가 없음".to_string()))?;
    if !valid_id(scenario_id) {
        return Err(failure(None, BAD_ID.to_string()));
    }
    let Ran {
        run_id,
        posted_wall_ms,
        log,
    } = run_and_settle(c, target, server, spec, scenario_id, bounds, &[]).await?;

    let mut reports = BTreeMap::new();
    for (key, query) in report_queries(spec) {
        let url = format!("{}/api/runs/{run_id}/report{query}", target.base);
        let r = get_json(c, &url)
            .await
            .map_err(|e| failure(Some(&run_id), format!("리포트를 읽지 못함: {e}")))?;
        reports.insert(key, r);
    }
    let plan = export_plan(spec);
    let mut shared: Vec<Arc<Value>> = Vec::with_capacity(plan.len());
    for fetch in &plan {
        let report = match fetch.reuse.as_ref().and_then(|k| reports.get(k)) {
            Some(r) => r.clone(),
            None => {
                let url = format!("{}/api/runs/{run_id}/report{}", target.base, fetch.query);
                get_json(c, &url)
                    .await
                    .map_err(|e| failure(Some(&run_id), format!("리포트를 읽지 못함: {e}")))?
            }
        };
        shared.push(Arc::new(report));
    }
    let mut exports = Vec::new();
    for (i, (fetch, report)) in plan.iter().zip(&shared).enumerate() {
        let csv_url = format!(
            "{}/api/runs/{run_id}/report.csv{}",
            target.base, fetch.query
        );
        let insights_url = format!(
            "{}/api/runs/{run_id}/report-insights.csv{}",
            target.base, fetch.query
        );
        let xlsx_url = format!(
            "{}/api/runs/{run_id}/report.xlsx{}",
            target.base, fetch.query
        );
        let other = if plan.len() == 2 {
            shared.get(1 - i).cloned()
        } else {
            None
        };
        exports.push(ExportFile {
            basis: fetch.basis,
            csv: get_bytes(c, &csv_url).await,
            insights_csv: get_bytes(c, &insights_url).await,
            xlsx: get_bytes(c, &xlsx_url).await,
            report: report.clone(),
            other,
        });
    }
    Ok(Executed {
        run_id,
        posted_wall_ms,
        log,
        reports,
        exports,
    })
}

pub async fn run_suite(
    target: &Target,
    kind: Suite,
    keep_records: bool,
) -> anyhow::Result<SuiteResult> {
    run_suite_with(target, kind, keep_records, &Bounds::default()).await
}

pub async fn run_suite_with(
    target: &Target,
    kind: Suite,
    keep_records: bool,
    bounds: &Bounds,
) -> anyhow::Result<SuiteResult> {
    run_suite_with_runner(target, kind, keep_records, bounds, &run_tool).await
}

/// `run_suite_with`의 본문. 도구(`bounds.tools`)는 `runner`로 돌린다 — 판은 `run_tool`을 넘긴다.
pub async fn run_suite_with_runner<R>(
    target: &Target,
    kind: Suite,
    keep_records: bool,
    bounds: &Bounds,
    runner: &R,
) -> anyhow::Result<SuiteResult>
where
    R: AsyncFn(ToolKind, &ToolBin, &CaseSpec, &ToolEnv<'_>) -> ToolRun,
{
    let started = Instant::now();
    let stamp = chrono::Utc::now()
        .format("%Y-%m-%d %H:%M:%S UTC")
        .to_string();
    let os = std::env::consts::OS;
    // 도구 차례는 `--only`로 거르기 전의 자리로 정한다.
    let mut specs: Vec<(usize, CaseSpec)> = suite(kind).into_iter().enumerate().collect();
    if let Some(only) = &bounds.only {
        specs.retain(|(_, s)| s.id == only);
        if specs.is_empty() {
            anyhow::bail!("이 판에 시험 {only}이(가) 없음");
        }
    }
    let edge_margin_ms = bounds
        .edge_margin_ms
        .unwrap_or_else(|| default_edge_margin_ms(kind));
    if !(1..=250).contains(&edge_margin_ms) {
        anyhow::bail!("경계 피하기 여유는 1–250ms여야 한다: {edge_margin_ms}");
    }
    let tol = Tolerances::for_os(os, kind).with_edge_margin_ms(edge_margin_ms);
    let server = TruthServer::start()
        .await
        .context("정답 서버를 띄우지 못함")?;
    server.set_edge_margin_ms(edge_margin_ms);
    let c = client();
    let scratch = match &bounds.tools {
        Some(_) => {
            Some(ScratchDir::create().map_err(|_| anyhow!("도구용 임시 폴더를 만들지 못함"))?)
        }
        None => None,
    };
    let mut cases = Vec::new();
    let mut halted = false;
    let mut tool_halted = false;
    let mut not_reached = false;
    let mut settings_dirty = false;
    for (position, spec) in specs {
        let tool_ctx = bounds.tools.as_deref().zip(scratch.as_ref());
        let mut full_order = Vec::new();
        let mut tool_runs: Vec<ToolRun> = Vec::new();
        let mut back: Vec<(ToolKind, &ToolBin)> = Vec::new();
        if let Some((plans, scratch)) = tool_ctx {
            let mut front: Vec<(ToolKind, &ToolBin)> = Vec::new();
            let mut handicap_seen = false;
            for k in order_for(position, &ALL_TOOLS) {
                if k == ToolKind::Handicap {
                    full_order.push(k);
                    handicap_seen = true;
                    continue;
                }
                let planned = plans.iter().find_map(|(pk, p)| match p {
                    ToolPlan::Use(b) if *pk == k => Some(b),
                    _ => None,
                });
                let Some(bin) = planned else { continue };
                full_order.push(k);
                if handicap_seen {
                    back.push((k, bin));
                } else {
                    front.push((k, bin));
                }
            }
            let env = ToolEnv {
                server: &server,
                scratch,
                os,
                keep_records,
            };
            run_group(
                &front,
                &spec,
                &env,
                &mut tool_halted,
                &mut tool_runs,
                runner,
            )
            .await;
        }
        let mut wake = None;
        let mut stall_log = None;
        let mut skipped = None;
        let mut created: Vec<String> = Vec::new();
        let gate = handicap_gate(tool_halted, halted, not_reached, settings_dirty);
        let result = if let Some(reason) = gate {
            Err(plain_failure(reason.to_string()))
        } else {
            match precheck(target, spec.prep).await {
                Precheck::Skip(m) => {
                    skipped = Some(m);
                    Err(plain_failure(String::new()))
                }
                Precheck::Fail(m) => Err(plain_failure(m)),
                Precheck::Run => {
                    let probe = WakeProbe::start(stall_limit_us(os));
                    let r = match spec.prep {
                        Prep::CapacityVus(cap) if !target.attached => {
                            let s = with_setting(
                                &target.base,
                                "worker_capacity_vus",
                                i64::from(cap),
                                execute(&c, target, &server, &spec, &stamp, bounds),
                            )
                            .await;
                            let failure = setting_failure(&s);
                            let (restored, inner) = match s {
                                SettingRun::Ran { value, restored } => (restored, Some(value)),
                                SettingRun::PutFailed { restored } => (restored, None),
                            };
                            settings_dirty |= !restored;
                            match (failure, inner) {
                                (None, Some(r)) => r.map(|e| Done::Single(Box::new(e))),
                                (Some(m), Some(Ok(e))) => Err(Failure {
                                    run_id: Some(e.run_id),
                                    ..plain_failure(m.to_string())
                                }),
                                (Some(m), Some(Err(f))) => Err(Failure {
                                    reason: m.to_string(),
                                    ..f
                                }),
                                (_, None) => Err(plain_failure(
                                    failure.unwrap_or(SETTING_PUT_FAILED).to_string(),
                                )),
                            }
                        }
                        Prep::CapacityVus(_) => Err(plain_failure(SKIP_ATTACHED.to_string())),
                        Prep::None
                        | Prep::OpenWorkers(_)
                        | Prep::SingleWorker(_)
                        | Prep::BackstopGrace(_) => match &spec.compare {
                            Some(def) => execute_compare(
                                &c,
                                target,
                                &server,
                                def,
                                &stamp,
                                bounds,
                                &mut created,
                            )
                            .await
                            .map(Done::Compare),
                            None => execute(&c, target, &server, &spec, &stamp, bounds)
                                .await
                                .map(|e| Done::Single(Box::new(e))),
                        },
                    };
                    let (w, s) = probe.finish();
                    wake = w;
                    stall_log = s;
                    target.in_flight.set(SlotState::Idle);
                    r
                }
            }
        };
        let mut export_checks = Vec::new();
        let (run_id, log, reports, outcome, seconds, steady) = match result {
            Err(_) if skipped.is_some() => (
                None,
                CaseLog::default(),
                BTreeMap::new(),
                CaseOutcome::Skipped(skipped.take().unwrap_or_default()),
                None,
                None,
            ),
            Ok(Done::Compare(f)) => {
                let compared = compare_export_items(
                    &f.files,
                    &f.insights_csv,
                    &f.reports,
                    &f.run_ids,
                    spec.id,
                    bounds.dump_exports,
                );
                export_checks = compared.checks;
                (
                    None,
                    CaseLog::default(),
                    BTreeMap::new(),
                    CaseOutcome::Compared(compared.items),
                    None,
                    None,
                )
            }
            Ok(Done::Single(e)) => {
                let e = *e;
                let (mut outcome, seconds) =
                    compare_with_seconds_at(&spec, &e.log, &e.reports, &tol, e.posted_wall_ms);
                if let CaseOutcome::Compared(items) = &mut outcome {
                    let exported = export_items(
                        &e.exports,
                        second_frame(&e.log).as_ref(),
                        spec.over60,
                        bounds.dump_exports,
                    );
                    items.extend(exported.items);
                    export_checks = exported.checks;
                }
                not_reached |=
                    matches!(&outcome, CaseOutcome::ExecFailed(m) if m == UNREACHABLE_REASON);
                let steady = if matches!(outcome, CaseOutcome::Compared(_)) {
                    steady_info(&spec, &e.log, &e.reports)
                } else {
                    None
                };
                (Some(e.run_id), e.log, e.reports, outcome, seconds, steady)
            }
            Err(f) => {
                if f.still_running {
                    halted = true;
                    target.in_flight.remember_unaccounted();
                }
                (
                    f.run_id,
                    CaseLog::default(),
                    BTreeMap::new(),
                    CaseOutcome::ExecFailed(f.reason),
                    None,
                    None,
                )
            }
        };
        if tool_ctx.is_some() {
            tool_halted |= halted;
        }
        let count = |e: Ending| log.records.iter().filter(|r| r.ending == e).count() as u64;
        let endings = [
            count(Ending::Responded),
            count(Ending::ClosedBeforeResponse),
            count(Ending::ClosedDuringBody),
            count(Ending::OutOfProtocol),
        ];
        let new_conn_requests = log.records.iter().filter(|r| r.first_on_conn).count() as u64;
        let was_skipped = matches!(outcome, CaseOutcome::Skipped(_));
        let is_compare = spec.compare.is_some();
        let (step_new_conn, tag_summary) = if was_skipped || is_compare {
            (Vec::new(), None)
        } else {
            structure_summary(&spec, &log)
        };
        // 비교 시험 갈래의 `log`는 늘 빈 기록이라 이 가드는 테스트로 가를 수 없다.
        let span = if is_compare { None } else { request_span(&log) };
        let stalls = stall_limit_us(os)
            .zip(stall_log)
            .map(|(limit, l)| l.numbered(limit, span));
        if tool_ctx.is_some() {
            tool_runs.push(handicap_run(
                &spec,
                &outcome,
                &log,
                &reports,
                wake.clone(),
                stalls.clone(),
            ));
        }
        cases.push(CaseResult {
            id: spec.id,
            title: spec.title,
            condition: spec.condition.clone(),
            run_id: if target.attached && !is_compare {
                run_id
            } else {
                None
            },
            new_conn_requests,
            endings,
            outcome,
            log: (keep_records && !was_skipped && !is_compare).then_some(log),
            reports: if keep_records && !bounds.drop_reports {
                reports
            } else {
                BTreeMap::new()
            },
            export_checks,
            step_new_conn,
            tag_summary,
            has_setup: !is_compare
                && spec
                    .structure
                    .as_ref()
                    .is_some_and(|s| s.steps.iter().any(|d| d.setup)),
            fanout: !is_compare && spec.structure.as_ref().is_some_and(|s| s.fanout.is_some()),
            redirect: !is_compare
                && spec
                    .structure
                    .as_ref()
                    .is_some_and(|s| s.shape == Shape::Redirect),
            wake,
            stalls,
            seconds,
            steady,
            over60: spec.over60,
            compare: is_compare,
            run_ids: if is_compare && target.attached {
                created
            } else {
                Vec::new()
            },
            tools: None,
        });
        if let Some((_, scratch)) = tool_ctx {
            let env = ToolEnv {
                server: &server,
                scratch,
                os,
                keep_records,
            };
            run_group(&back, &spec, &env, &mut tool_halted, &mut tool_runs, runner).await;
            if let Some(last) = cases.last_mut() {
                let mut tools = case_tools(full_order, tool_runs);
                tools.open_model = matches!(load_of(&spec.profile), Some(Load::Rate { .. }));
                last.tools = Some(tools);
            }
        }
    }
    Ok(SuiteResult {
        version: target.version.clone(),
        started_utc: stamp,
        os,
        cores: std::thread::available_parallelism().map_or(1, |n| n.get()),
        elapsed_secs: started.elapsed().as_secs(),
        tolerances_measured_here: tol.measured_here(),
        suite: kind,
        edge_margin_ms,
        edge_margin_default: edge_margin_ms == default_edge_margin_ms(kind),
        only: bounds.only.clone(),
        cases,
        tools: bounds
            .tools
            .iter()
            .flatten()
            .map(|(kind, plan)| match plan {
                ToolPlan::Use(b) => ToolStatus {
                    kind: *kind,
                    version: Some(b.version.clone()),
                    skipped: None,
                },
                ToolPlan::Skip(why) => ToolStatus {
                    kind: *kind,
                    version: None,
                    skipped: Some(why),
                },
            })
            .collect(),
    })
}
