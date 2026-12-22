//! 준비 스텝을 부하 전에 K번 실행해 벌(`SetupBundle`)을 모은다(spec D3·D4·D9·D10).
//!
//! 한 번에 최대 `MAX_CONCURRENT_SETUPS`개를 돌리고, 하나라도 실패하면 나머지를 끊는다.
//! 값·쿠키·주소·데이터 행·응답 본문은 로그·오류 글·`Debug`에 싣지 않는다 — 이 모듈의 공개
//! 타입 중 그런 값을 든 것(`SetupPlan`·`PrepSource`)은 `Debug`를 갖지 않는다.
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use futures::StreamExt;
use handicap_engine::{
    EngineError, Section, SectionStepStat, SetupBundle, SetupRunOutcome, SetupRunner,
};
use tokio_util::sync::CancellationToken;

use crate::binding::Mapping;
use crate::setup_share::SetupShare;
use crate::store::Db;
use crate::store::section::{SectionOutcomeRow, SectionStepRow};

pub const MAX_CONCURRENT_SETUPS: usize = 10;
pub const BUNDLE_COOKIES_MAX_COUNT: usize = 50;
pub const BUNDLE_COOKIES_MAX_BYTES: usize = 64 << 10;
pub const BUNDLE_MAX_BYTES: usize = 1 << 20;
pub const BUNDLES_TOTAL_MAX_BYTES: usize = 256 << 20;
/// 부하기 이름과 겹치지 않는 통계 행의 `worker_id`.
pub const SETUP_WORKER_ID: &str = "(controller)";

const HEAD: &str = "준비 스텝에 실패해 부하를 시작하지 않았습니다.";
const ROW_READ_FAILED: &str = "데이터셋 행을 읽지 못해 부하를 시작하지 않았습니다";
const NAME_MAX_CHARS: usize = 64;

/// 준비 바인딩 하나: 실행마다 `k mod row_count`번째 행 한 줄만 읽어 매핑을 적용한다.
pub struct PrepSource {
    pub dataset_id: String,
    pub mappings: Vec<Mapping>,
    pub row_count: u64,
}

pub struct SetupPlan {
    pub runner: SetupRunner,
    pub share: SetupShare,
    pub count: u32,
    /// 벌에 남길 이름(본 스텝에 나오는 것).
    pub keep: BTreeSet<String>,
    /// 준비 바인딩이 아닌 바인딩의 고정값 매핑.
    pub literals: BTreeMap<String, String>,
    pub db: Db,
    pub prep: Vec<PrepSource>,
    pub step_names: HashMap<String, String>,
    pub cookies_max_count: usize,
    pub cookies_max: usize,
    pub bundle_max: usize,
    pub total_max: usize,
}

#[derive(Debug)]
pub enum SetupEnd {
    /// 자리 k = k번째 실행의 벌.
    Ready(Arc<[Arc<SetupBundle>]>),
    Failed(String),
    Cancelled,
}

#[derive(Debug)]
pub struct SetupSummary {
    pub end: SetupEnd,
    pub ok: u32,
    pub failed: u32,
    pub interrupted: u32,
    pub step_stats: Vec<SectionStepStat>,
}

enum One {
    Done(SetupBundle),
    Failed(String),
    Cancelled,
}

/// 바이트 수를 글에 싣는 모양: 1 MiB의 배수면 MiB, 1 KiB의 배수면 KiB, 그 밖은 B.
fn size_text(n: usize) -> String {
    if n != 0 && n % (1 << 20) == 0 {
        format!("{} MiB", n >> 20)
    } else if n != 0 && n % (1 << 10) == 0 {
        format!("{} KiB", n >> 10)
    } else {
        format!("{n} B")
    }
}

fn cookie_count_text(n: usize) -> String {
    format!(
        "준비 스텝을 한 번 실행하는 동안 서버가 서로 다른 쿠키를 {n}개 보냈습니다. 실행 한 번에 {BUNDLE_COOKIES_MAX_COUNT}개까지만 쓸 수 있어 부하를 시작하지 않았습니다"
    )
}

fn cookie_size_text() -> String {
    format!(
        "준비 스텝에서 받은 쿠키가 너무 큽니다(실행 한 번에 {}까지)",
        size_text(BUNDLE_COOKIES_MAX_BYTES)
    )
}

fn bundle_size_text() -> String {
    format!(
        "준비 스텝에서 받은 값이 너무 큽니다(실행 한 번에 {}까지)",
        size_text(BUNDLE_MAX_BYTES)
    )
}

fn total_size_text() -> String {
    format!(
        "준비 스텝에서 받은 값의 합이 너무 큽니다({}까지)",
        size_text(BUNDLES_TOTAL_MAX_BYTES)
    )
}

#[cfg(test)]
fn limit_texts() -> [String; 4] {
    [
        cookie_count_text(BUNDLE_COOKIES_MAX_COUNT + 1),
        cookie_size_text(),
        bundle_size_text(),
        total_size_text(),
    ]
}

/// 상한을 앞에서부터 본다: 쿠키 개수 → 쿠키 크기 → 벌 크기 → 합계. 넘으면 사용자 글.
fn over_limit(
    cookies_max_count: usize,
    cookies_max: usize,
    bundle_max: usize,
    total_max: usize,
    b: &SetupBundle,
    total: usize,
) -> Option<String> {
    let n = b.cookie_count();
    if n > cookies_max_count {
        return Some(cookie_count_text(n));
    }
    if b.cookie_byte_len() > cookies_max {
        return Some(cookie_size_text());
    }
    let len = b.byte_len();
    if len > bundle_max {
        return Some(bundle_size_text());
    }
    if total.saturating_add(len) > total_max {
        return Some(total_size_text());
    }
    None
}

/// 실행 하나: 데이터 행 한 줄씩 읽고 준비를 돈 뒤 벌을 만든다(상한은 호출자가 본다).
async fn run_one(plan: &SetupPlan, k: u32, cancel: &CancellationToken) -> One {
    let mut data: BTreeMap<String, String> = BTreeMap::new();
    for src in &plan.prep {
        if src.row_count == 0 {
            return One::Failed(ROW_READ_FAILED.to_string());
        }
        let idx = (u64::from(k) % src.row_count) as i64;
        let row =
            match crate::store::datasets::get_rows_range(&plan.db, &src.dataset_id, idx, 1).await {
                Ok(mut rows) if !rows.is_empty() => rows.remove(0),
                Ok(_) => return One::Failed(ROW_READ_FAILED.to_string()),
                Err(e) => {
                    // sqlx 오류는 SQL·바인딩 값을 실을 수 있어 종류만 남긴다.
                    tracing::warn!(kind = sqlx_error_kind(&e), "setup dataset row read failed");
                    return One::Failed(ROW_READ_FAILED.to_string());
                }
            };
        // 본 스텝에 행을 보낼 때와 같은 규칙(빈 칸은 빈 글자)을 쓴다.
        data.extend(crate::binding::apply_mappings(&src.mappings, &row));
    }
    let mut injected = plan.literals.clone();
    injected.extend(data.iter().map(|(a, b)| (a.clone(), b.clone())));
    match plan.runner.run_once(k, &injected, cancel).await {
        Ok(SetupRunOutcome::Done { extracted, cookies }) => {
            // 같은 이름이면 데이터가 이긴다.
            let mut values = extracted;
            values.extend(data);
            values.retain(|name, _| plan.keep.contains(name));
            One::Done(SetupBundle {
                values: Arc::new(values),
                cookies,
            })
        }
        Ok(SetupRunOutcome::Failed(e)) => {
            let name = match &e {
                EngineError::SetupFailed { step_id, .. } => plan
                    .step_names
                    .get(step_id)
                    .map(String::as_str)
                    .unwrap_or(""),
                _ => "",
            };
            One::Failed(failure_text(plan.share, plan.count, k, name, &e))
        }
        Ok(SetupRunOutcome::Cancelled) => One::Cancelled,
        // 엔진이 분류하지 못한 오류: 내용(값·주소를 실을 수 있다)은 싣지 않고 종류만 남긴다.
        Err(e) => {
            tracing::warn!(
                variant = engine_error_variant(&e),
                "setup run failed with unclassified engine error"
            );
            One::Failed(HEAD.to_string())
        }
    }
}

fn engine_error_variant(e: &EngineError) -> &'static str {
    match e {
        EngineError::ScenarioParse(_) => "scenario_parse",
        EngineError::UnknownVar(_) => "unknown_var",
        EngineError::MalformedTemplate(_) => "malformed_template",
        EngineError::Http(_) => "http",
        EngineError::AllVusFailed { .. } => "all_vus_failed",
        EngineError::Histogram(_) => "histogram",
        EngineError::Io(_) => "io",
        EngineError::ExtractFailed(_) => "extract_failed",
        EngineError::CastFailed { .. } => "cast_failed",
        EngineError::SetupFailed { .. } => "setup_failed",
        EngineError::Aborted => "aborted",
        EngineError::BodyCheckInvalid(_) => "body_check_invalid",
        EngineError::RequestMixMismatch => "request_mix_mismatch",
    }
}

pub(crate) fn sqlx_error_kind(e: &sqlx::Error) -> &'static str {
    match e {
        sqlx::Error::Database(_) => "database",
        sqlx::Error::Io(_) => "io",
        sqlx::Error::PoolTimedOut => "pool_timed_out",
        sqlx::Error::PoolClosed => "pool_closed",
        sqlx::Error::RowNotFound => "row_not_found",
        sqlx::Error::ColumnDecode { .. } | sqlx::Error::Decode(_) => "decode",
        _ => "other",
    }
}

/// 실패 글을 받았을 때의 끝과 실패로 셀 수. 다른 스레드가 방금 취소했다면 실패가 아니라
/// 취소로 끝내고 세지 않는다.
fn end_of_failure(cancelled: bool, text: String) -> (SetupEnd, u32) {
    if cancelled {
        (SetupEnd::Cancelled, 0)
    } else {
        (SetupEnd::Failed(text), 1)
    }
}

/// 준비를 `plan.count`번 실행한다. `on_start`는 실행을 시작할 때마다, `on_done`은 성공한 실행마다
/// 한 번 부른다.
pub async fn execute(
    plan: &SetupPlan,
    cancel: &CancellationToken,
    on_start: impl Fn() + Send + Sync,
    on_done: impl Fn() + Send + Sync,
) -> SetupSummary {
    let started = AtomicU32::new(0);
    let mut slots: Vec<Option<Arc<SetupBundle>>> = vec![None; plan.count as usize];
    let (mut ok, mut failed, mut total) = (0u32, 0u32, 0usize);
    let mut end: Option<SetupEnd> = None;
    {
        let started = &started;
        let on_start = &on_start;
        let mut results = futures::stream::iter(0..plan.count)
            .map(|k| async move {
                started.fetch_add(1, Ordering::SeqCst);
                on_start();
                (k, run_one(plan, k, cancel).await)
            })
            .buffer_unordered(MAX_CONCURRENT_SETUPS);
        loop {
            let item = tokio::select! {
                biased;
                _ = cancel.cancelled() => {
                    end = Some(SetupEnd::Cancelled);
                    break;
                }
                next = results.next() => next,
            };
            let Some((k, one)) = item else { break };
            match one {
                One::Cancelled => {
                    end = Some(SetupEnd::Cancelled);
                    break;
                }
                One::Failed(text) => {
                    let (e, counted) = end_of_failure(cancel.is_cancelled(), text);
                    failed += counted;
                    end = Some(e);
                    break;
                }
                One::Done(bundle) => {
                    if let Some(text) = over_limit(
                        plan.cookies_max_count,
                        plan.cookies_max,
                        plan.bundle_max,
                        plan.total_max,
                        &bundle,
                        total,
                    ) {
                        let (e, counted) = end_of_failure(cancel.is_cancelled(), text);
                        failed += counted;
                        end = Some(e);
                        break;
                    }
                    total += bundle.byte_len();
                    slots[k as usize] = Some(Arc::new(bundle));
                    ok += 1;
                    on_done();
                }
            }
        }
        // 블록이 끝나면 stream이 버려져 나가 있는 요청이 끊긴다.
    }
    let interrupted = started.load(Ordering::SeqCst).saturating_sub(ok + failed);
    let end = end.unwrap_or_else(|| {
        let all: Arc<[Arc<SetupBundle>]> = slots.into_iter().flatten().collect();
        SetupEnd::Ready(all)
    });
    SetupSummary {
        end,
        ok,
        failed,
        interrupted,
        step_stats: plan.runner.take_step_stats(),
    }
}

/// 통계를 두 표에 한 번씩 쓴다. 결과 행은 성공이 없어도 하나 쓴다.
pub async fn save_stats(db: &Db, run_id: &str, s: &SetupSummary) -> sqlx::Result<()> {
    let rows: Vec<SectionStepRow> = s
        .step_stats
        .iter()
        .filter_map(|st| {
            let Ok(hdr) = st.serialize_histogram() else {
                tracing::warn!("setup step stats dropped: histogram serialize failed");
                return None;
            };
            let status: BTreeMap<String, u64> = st
                .status_counts
                .iter()
                .map(|(k, v)| (k.to_string(), *v))
                .collect();
            Some(SectionStepRow {
                run_id: run_id.to_string(),
                worker_id: SETUP_WORKER_ID.to_string(),
                section: st.section.as_str().to_string(),
                step_id: st.step_id.clone(),
                count: st.count as i64,
                error_count: st.error_count as i64,
                status_counts: serde_json::to_string(&status).unwrap_or_else(|_| "{}".to_string()),
                failure_kinds: serde_json::to_string(&st.failure_kinds)
                    .unwrap_or_else(|_| "{}".to_string()),
                hdr_histogram: hdr,
            })
        })
        .collect();
    // 둘 다 시도하고, 앞의 오류를 돌려준다.
    let steps_res = crate::store::section::insert_section_step_batch(db, &rows).await;
    let outcome_res = crate::store::section::insert_section_outcome_batch(
        db,
        &[SectionOutcomeRow {
            run_id: run_id.to_string(),
            worker_id: SETUP_WORKER_ID.to_string(),
            section: Section::Setup.as_str().to_string(),
            ok: i64::from(s.ok),
            failed: i64::from(s.failed),
            interrupted: i64::from(s.interrupted),
            last_done_ms: 0,
        }],
    )
    .await;
    steps_res.and(outcome_res)
}

/// 이름을 64자에서 자르고 `…`를 붙인다.
fn clip(s: &str) -> String {
    let mut it = s.chars();
    let head: String = it.by_ref().take(NAME_MAX_CHARS).collect();
    if it.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

/// 사용자에게 보이는 준비 실패 글. 응답 본문·추출한 값·주소는 싣지 않는다.
pub fn failure_text(
    share: SetupShare,
    count: u32,
    k: u32,
    step_name: &str,
    err: &EngineError,
) -> String {
    let EngineError::SetupFailed {
        step_id,
        kind,
        var,
        status,
    } = err
    else {
        return HEAD.to_string();
    };
    let name = clip(if step_name.is_empty() {
        step_id
    } else {
        step_name
    });
    let pos = match share {
        SetupShare::Once => String::new(),
        SetupShare::PerRow => format!(" {count}번 중 {}번째 실행,", u64::from(k) + 1),
    };
    let paren = match *kind {
        "status_assert" | "http_status" => status.map(|s| format!(" ({s})")),
        "unknown_var" | "cast_failed" => var.as_ref().map(|v| format!(" ({})", clip(v))),
        _ => None,
    }
    .unwrap_or_default();
    format!("{HEAD}{pos} 「{name}」 스텝: {}{paren}", failure_word(kind))
}

/// 실패 종류의 낱말 — `ko.report.errorKinds.labels`와 같다(`testdata/setup_failure_words.json`).
pub fn failure_word(kind: &str) -> String {
    let w = match kind {
        "connect_refused" => "연결 거부",
        "connection_reset" => "연결 끊김(reset)",
        "connect_timeout" => "연결 수립 타임아웃",
        "timeout" => "요청 타임아웃",
        "dns" => "DNS 실패",
        "tls" => "TLS 실패",
        "local_port_exhaustion" => "테스터 포트 고갈",
        "blank_var" => "보내지 않음 (앞 스텝 값 없음)",
        "read_body" => "응답 본문 읽기 실패",
        "status_assert" => "상태 코드 검증 실패",
        "http_status" => "상태 코드 400 이상",
        "extract" => "값 추출 실패",
        "unknown_var" => "정의되지 않은 변수",
        "malformed_template" => "잘못된 변수 표기",
        "cast_failed" => "타입 변환 실패",
        "body_check" => "본문 검사 실패",
        "connection_aborted" => "연결 중단(abort)",
        "network_unreachable" => "네트워크 도달 불가",
        "permission_denied" => "연결 차단됨(권한)",
        "too_many_open_files" => "테스터 파일 핸들 부족",
        "canceled" => "요청 취소됨(연결 닫힘)",
        _ => {
            return match kind.strip_prefix("other_os_") {
                Some(n) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => {
                    format!("기타 (운영체제 오류 {n})")
                }
                _ => "기타".to_string(),
            };
        }
    };
    w.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Db;
    use crate::store::section::SectionTotals;
    use handicap_engine::{ErrorKind, LatencyBasis, SECTION_FIXED_FAILURE_KINDS, Scenario, Step};
    use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    const S1: &str = "01HX0000000000000000000001";
    const S2: &str = "01HX0000000000000000000002";
    const HEAD: &str = "준비 스텝에 실패해 부하를 시작하지 않았습니다.";

    // ── 손 응답기: 요청 본문을 읽고, 정한 시간 뒤에 답하며, 동시 요청 최댓값을 센다 ──
    struct Req {
        path: String,
        body: String,
    }
    struct Reply {
        delay: Duration,
        status: u16,
        headers: Vec<String>,
        body: String,
        /// 서버가 이만큼의 요청을 받을 때까지 답을 미룬다(최대 10초).
        wait_hits: Option<usize>,
    }
    impl Reply {
        fn ok(body: &str) -> Self {
            Reply {
                wait_hits: None,
                delay: Duration::ZERO,
                status: 200,
                headers: vec![],
                body: body.to_string(),
            }
        }
        fn after(mut self, ms: u64) -> Self {
            self.delay = Duration::from_millis(ms);
            self
        }
    }
    type Handler = Arc<dyn Fn(&Req) -> Reply + Send + Sync>;
    struct Server {
        base: String,
        hits: Arc<AtomicUsize>,
        peak: Arc<AtomicUsize>,
        bodies: Arc<Mutex<Vec<String>>>,
    }

    async fn serve(h: Handler) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let hits = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let inflight = Arc::new(AtomicUsize::new(0));
        let bodies: Arc<Mutex<Vec<String>>> = Arc::default();
        let (hits2, peak2, bodies2) = (hits.clone(), peak.clone(), bodies.clone());
        tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    return;
                };
                let (h, hits, peak, inflight, bodies) = (
                    h.clone(),
                    hits2.clone(),
                    peak2.clone(),
                    inflight.clone(),
                    bodies2.clone(),
                );
                tokio::spawn(async move {
                    let mut buf: Vec<u8> = Vec::new();
                    let mut chunk = [0u8; 4096];
                    loop {
                        let (head_end, clen) = loop {
                            if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                                let head = String::from_utf8_lossy(&buf[..p]).to_ascii_lowercase();
                                let clen = head
                                    .lines()
                                    .find_map(|l| {
                                        l.strip_prefix("content-length:")
                                            .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                                    })
                                    .unwrap_or(0);
                                break (p + 4, clen);
                            }
                            match sock.read(&mut chunk).await {
                                Ok(0) | Err(_) => return,
                                Ok(n) => buf.extend_from_slice(&chunk[..n]),
                            }
                        };
                        while buf.len() < head_end + clen {
                            match sock.read(&mut chunk).await {
                                Ok(0) | Err(_) => return,
                                Ok(n) => buf.extend_from_slice(&chunk[..n]),
                            }
                        }
                        let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
                        let path = head.split_whitespace().nth(1).unwrap_or("").to_string();
                        let body =
                            String::from_utf8_lossy(&buf[head_end..head_end + clen]).to_string();
                        buf.drain(..head_end + clen);
                        hits.fetch_add(1, Ordering::SeqCst);
                        let now = inflight.fetch_add(1, Ordering::SeqCst) + 1;
                        peak.fetch_max(now, Ordering::SeqCst);
                        bodies.lock().unwrap().push(body.clone());
                        let r = h(&Req { path, body });
                        if let Some(n) = r.wait_hits {
                            let limit = Instant::now() + Duration::from_secs(10);
                            while hits.load(Ordering::SeqCst) < n && Instant::now() < limit {
                                tokio::time::sleep(Duration::from_millis(2)).await;
                            }
                        }
                        tokio::time::sleep(r.delay).await;
                        let mut out = format!(
                            "HTTP/1.1 {} X\r\nContent-Length: {}\r\nContent-Type: application/json\r\n",
                            r.status,
                            r.body.len()
                        );
                        for hd in &r.headers {
                            out.push_str(&format!("Set-Cookie: {hd}\r\n"));
                        }
                        out.push_str("\r\n");
                        out.push_str(&r.body);
                        let wrote = sock.write_all(out.as_bytes()).await;
                        inflight.fetch_sub(1, Ordering::SeqCst);
                        if wrote.is_err() {
                            return;
                        }
                    }
                });
            }
        });
        Server {
            base,
            hits,
            peak,
            bodies,
        }
    }

    fn user_of(req: &Req) -> String {
        serde_json::from_str::<serde_json::Value>(&req.body)
            .ok()
            .and_then(|v| v["username"].as_str().map(str::to_string))
            .unwrap_or_default()
    }

    /// 로그인 응답: `{"token":"tok-<username>","csrf":"c"}`.
    fn login_handler() -> Handler {
        Arc::new(|req| {
            let u = user_of(req);
            Reply::ok(&format!("{{\"token\":\"tok-{u}\",\"csrf\":\"c\"}}"))
        })
    }

    fn std_yaml(base: &str) -> String {
        format!(
            r#"version: 1
name: t
setup:
  steps:
    - {{ id: "{S1}", name: login, type: http, request: {{ method: POST, url: "{base}/login", body: {{ json: {{ username: "{{{{username}}}}", password: "{{{{password}}}}" }} }} }}, assert: [{{ status: 200 }}], extract: [{{ var: token, from: body, path: "$.token" }}, {{ var: csrf, from: body, path: "$.csrf" }}] }}
steps:
  - {{ id: "{S2}", name: me, type: http, request: {{ method: GET, url: "{base}/me", headers: {{ Authorization: "Bearer {{{{token}}}}", X-Acct: "{{{{account_no}}}}" }} }}, assert: [] }}
"#
        )
    }

    async fn db() -> Db {
        crate::store::connect("sqlite::memory:").await.unwrap()
    }

    async fn dataset(db: &Db, cols: &[&str], rows: Vec<Vec<String>>) -> PrepSource {
        let columns: Vec<String> = cols.iter().map(|c| c.to_string()).collect();
        let id = crate::store::datasets::insert(db, "d", &columns, &rows, 0)
            .await
            .unwrap();
        PrepSource {
            dataset_id: id,
            mappings: cols
                .iter()
                .map(|c| Mapping::Column {
                    var: c.to_string(),
                    column: c.to_string(),
                })
                .collect(),
            row_count: rows.len() as u64,
        }
    }

    fn plan(
        db: &Db,
        yaml: String,
        count: u32,
        share: SetupShare,
        prep: Vec<PrepSource>,
        timeout: Duration,
    ) -> SetupPlan {
        let sc = Arc::new(Scenario::from_yaml(&yaml).unwrap());
        let extra: Vec<String> = prep
            .iter()
            .flat_map(|p| p.mappings.iter())
            .map(|m| match m {
                Mapping::Column { var, .. } | Mapping::Literal { var, .. } => var.clone(),
            })
            .collect();
        let keep = handicap_engine::names_kept_for_main(&sc, &extra).unwrap();
        let step_names = sc
            .setup_steps()
            .iter()
            .filter_map(|s| match s {
                Step::Http(h) => Some((h.id.clone(), h.name.clone())),
                _ => None,
            })
            .collect();
        SetupPlan {
            runner: handicap_engine::SetupRunner::new(
                sc,
                Default::default(),
                timeout,
                None,
                LatencyBasis::default(),
            ),
            share,
            count,
            keep,
            // 연결된 데이터가 없는 계획의 로그인 변수. 데이터 열이 있으면 열이 이긴다.
            literals: [("username", "u"), ("password", "p")]
                .into_iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect(),
            db: db.clone(),
            prep,
            step_names,
            cookies_max_count: BUNDLE_COOKIES_MAX_COUNT,
            cookies_max: BUNDLE_COOKIES_MAX_BYTES,
            bundle_max: BUNDLE_MAX_BYTES,
            total_max: BUNDLES_TOTAL_MAX_BYTES,
        }
    }

    fn std_plan(db: &Db, base: &str, count: u32, prep: Vec<PrepSource>) -> SetupPlan {
        let share = if prep.is_empty() {
            SetupShare::Once
        } else {
            SetupShare::PerRow
        };
        plan(
            db,
            std_yaml(base),
            count,
            share,
            prep,
            Duration::from_secs(5),
        )
    }

    fn account_rows(n: usize) -> Vec<Vec<String>> {
        (0..n)
            .map(|i| vec![format!("u{i}"), format!("p{i}"), format!("a{i}")])
            .collect()
    }

    const ACCOUNT_COLS: [&str; 3] = ["username", "password", "account_no"];

    async fn run(p: &SetupPlan) -> SetupSummary {
        execute(p, &CancellationToken::new(), || {}, || {}).await
    }

    fn ready(s: &SetupSummary) -> &Arc<[Arc<SetupBundle>]> {
        match &s.end {
            SetupEnd::Ready(b) => b,
            other => panic!("not ready: {other:?}"),
        }
    }

    fn failed_text(s: &SetupSummary) -> &str {
        match &s.end {
            SetupEnd::Failed(t) => t,
            other => panic!("not failed: {other:?}"),
        }
    }

    // ── 실행 ──

    #[tokio::test]
    async fn runs_exactly_count_times_with_row_k() {
        let db = db().await;
        // 뒤 행일수록 빨리 끝나게 해서, 끝난 순서로 쌓으면 자리가 뒤집힌다.
        let srv = serve(Arc::new(|req| {
            let u = user_of(req);
            let i: u64 = u.trim_start_matches('u').parse().unwrap_or(0);
            Reply::ok(&format!("{{\"token\":\"tok-{u}\",\"csrf\":\"c\"}}")).after((5 - i) * 40)
        }))
        .await;
        let prep = dataset(&db, &ACCOUNT_COLS, account_rows(5)).await;
        let p = std_plan(&db, &srv.base, 5, vec![prep]);
        let done = Arc::new(AtomicU32::new(0));
        let d2 = done.clone();
        let s = execute(
            &p,
            &CancellationToken::new(),
            || {},
            move || {
                d2.fetch_add(1, Ordering::SeqCst);
            },
        )
        .await;
        let b = ready(&s);
        assert_eq!(b.len(), 5);
        assert_eq!(srv.hits.load(Ordering::SeqCst), 5);
        assert_eq!((s.ok, s.failed, s.interrupted), (5, 0, 0));
        assert_eq!(done.load(Ordering::SeqCst), 5);
        let mut users: Vec<String> = srv
            .bodies
            .lock()
            .unwrap()
            .iter()
            .map(|b| {
                serde_json::from_str::<serde_json::Value>(b).unwrap()["username"]
                    .as_str()
                    .unwrap()
                    .to_string()
            })
            .collect();
        users.sort();
        assert_eq!(users, ["u0", "u1", "u2", "u3", "u4"]);
        for (k, bundle) in b.iter().enumerate() {
            assert_eq!(bundle.values["token"], format!("tok-u{k}"), "k={k}");
            assert_eq!(bundle.values["account_no"], format!("a{k}"), "k={k}");
            assert!(!bundle.values.contains_key("password"), "k={k}");
        }
    }

    #[tokio::test]
    async fn two_prep_bindings_wrap_independently() {
        let db = db().await;
        let srv = serve(login_handler()).await;
        let a_rows: Vec<Vec<String>> = (0..3)
            .map(|i| vec![format!("ua{i}"), format!("pa{i}")])
            .collect();
        let b_rows: Vec<Vec<String>> = (0..7).map(|i| vec![format!("b{i}")]).collect();
        let a = dataset(&db, &["username", "password"], a_rows).await;
        let b = dataset(&db, &["account_no"], b_rows).await;
        let mut p = std_plan(&db, &srv.base, 7, vec![a, b]);
        p.keep.insert("username".to_string());
        let s = run(&p).await;
        let bundles = ready(&s);
        assert_eq!(bundles.len(), 7);
        assert_eq!(bundles[4].values["username"], "ua1");
        assert_eq!(bundles[4].values["account_no"], "b4");
        assert_eq!(bundles[6].values["username"], "ua0");
    }

    #[tokio::test]
    async fn data_column_beats_extract_of_same_name() {
        let db = db().await;
        let srv = serve(Arc::new(|_| {
            Reply::ok("{\"token\":\"from-server\",\"csrf\":\"c\"}")
        }))
        .await;
        let mut prep = dataset(&db, &["tok"], vec![vec!["from-data".to_string()]]).await;
        prep.mappings = vec![Mapping::Column {
            var: "token".to_string(),
            column: "tok".to_string(),
        }];
        let p = std_plan(&db, &srv.base, 1, vec![prep]);
        let s = run(&p).await;
        assert_eq!(ready(&s)[0].values["token"], "from-data");
    }

    #[tokio::test]
    async fn missing_row_fails_setup() {
        let db = db().await;
        let srv = serve(login_handler()).await;
        let mut prep = dataset(&db, &ACCOUNT_COLS, account_rows(3)).await;
        prep.row_count = 5;
        let p = std_plan(&db, &srv.base, 5, vec![prep]);
        let s = run(&p).await;
        assert_eq!(
            failed_text(&s),
            "데이터셋 행을 읽지 못해 부하를 시작하지 않았습니다"
        );
        assert_eq!(s.failed, 1);
    }

    #[tokio::test]
    async fn at_most_ten_at_once() {
        let db = db().await;
        let srv = serve(Arc::new(|req| {
            Reply::ok(&format!(
                "{{\"token\":\"t{}\",\"csrf\":\"c\"}}",
                req.path.len()
            ))
            .after(50)
        }))
        .await;
        let p = std_plan(&db, &srv.base, 40, vec![]);
        let s = run(&p).await;
        assert_eq!(ready(&s).len(), 40);
        assert_eq!(srv.hits.load(Ordering::SeqCst), 40);
        assert_eq!(srv.peak.load(Ordering::SeqCst), MAX_CONCURRENT_SETUPS);
    }

    #[tokio::test]
    async fn first_failure_stops_the_rest() {
        let db = db().await;
        // k = 3은 열 건이 모두 도착한 뒤에야 401로 답하고, 나머지는 오래 붙잡는다.
        let srv = serve(Arc::new(|req| {
            if user_of(req) == "u3" {
                let mut r = Reply::ok("{}");
                r.status = 401;
                r.wait_hits = Some(MAX_CONCURRENT_SETUPS);
                r
            } else {
                Reply::ok("{\"token\":\"t\",\"csrf\":\"c\"}").after(30_000)
            }
        }))
        .await;
        let prep = dataset(&db, &ACCOUNT_COLS, account_rows(100)).await;
        let p = std_plan(&db, &srv.base, 100, vec![prep]);
        let s = run(&p).await;
        assert_eq!(
            failed_text(&s),
            format!("{HEAD} 100번 중 4번째 실행, 「login」 스텝: 상태 코드 검증 실패 (401)")
        );
        assert_eq!(s.failed, 1);
        let hits = srv.hits.load(Ordering::SeqCst);
        assert!(hits < 30, "hits={hits}");
        assert_eq!((s.ok + s.failed + s.interrupted) as usize, hits);
    }

    #[tokio::test]
    async fn cancel_drops_in_flight_requests() {
        let db = db().await;
        let srv = serve(Arc::new(|_| Reply::ok("{}").after(3_600_000))).await;
        let p = plan(
            &db,
            std_yaml(&srv.base),
            100,
            SetupShare::Once,
            vec![],
            Duration::from_secs(30),
        );
        let cancel = CancellationToken::new();
        let c2 = cancel.clone();
        let hits = srv.hits.clone();
        let cancelled_at: Arc<Mutex<Option<Instant>>> = Arc::default();
        let at = cancelled_at.clone();
        // 서버가 열 건을 받으면(넉넉히 10초 기다린다) 취소한다.
        tokio::spawn(async move {
            let limit = Instant::now() + Duration::from_secs(10);
            while hits.load(Ordering::SeqCst) < MAX_CONCURRENT_SETUPS && Instant::now() < limit {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            *at.lock().unwrap() = Some(Instant::now());
            c2.cancel();
        });
        let s = execute(&p, &cancel, || {}, || {}).await;
        let at = cancelled_at.lock().unwrap().expect("cancelled");
        assert!(at.elapsed() < Duration::from_secs(1), "{:?}", at.elapsed());
        assert!(matches!(s.end, SetupEnd::Cancelled));
        assert_eq!(srv.hits.load(Ordering::SeqCst), MAX_CONCURRENT_SETUPS);
        assert_eq!(s.interrupted, 10);
        assert_eq!((s.ok, s.failed), (0, 0));
    }

    #[test]
    fn failure_after_cancel_is_not_counted() {
        assert!(matches!(
            end_of_failure(true, "t".to_string()),
            (SetupEnd::Cancelled, 0)
        ));
        let (end, counted) = end_of_failure(false, "t".to_string());
        assert!(matches!(&end, SetupEnd::Failed(t) if t == "t"), "{end:?}");
        assert_eq!(counted, 1);
    }

    /// 실패 응답이 오기 전에 취소가 켜져 있으면 실행 고리가 취소를 먼저 본다. 실패를 받은 뒤의
    /// 취소 확인은 `failure_after_cancel_is_not_counted`가 본다.
    #[tokio::test]
    async fn cancel_before_the_failure_reply_is_seen_first() {
        let db = db().await;
        let cancel = CancellationToken::new();
        let c = cancel.clone();
        let srv = serve(Arc::new(move |_| {
            c.cancel();
            let mut r = Reply::ok("{}");
            r.status = 401;
            r
        }))
        .await;
        let p = std_plan(&db, &srv.base, 1, vec![]);
        let s = execute(&p, &cancel, || {}, || {}).await;
        assert!(matches!(s.end, SetupEnd::Cancelled), "{:?}", s.end);
        assert_eq!(s.failed, 0);
    }

    // ── 상한 ──

    fn cookie_server(cookies: Vec<String>) -> Handler {
        Arc::new(move |_| {
            let mut r = Reply::ok("{\"token\":\"t\",\"csrf\":\"c\"}");
            r.headers = cookies.clone();
            r
        })
    }

    #[tokio::test]
    async fn cookie_count_over_limit_stops() {
        let db = db().await;
        let distinct =
            |n: usize| -> Vec<String> { (0..n).map(|i| format!("c{i}=1; Path=/")).collect() };
        let srv = serve(cookie_server(distinct(50))).await;
        let s = run(&std_plan(&db, &srv.base, 1, vec![])).await;
        assert_eq!(ready(&s)[0].cookies.len(), 50);

        let srv = serve(cookie_server(distinct(51))).await;
        let s = run(&std_plan(&db, &srv.base, 1, vec![])).await;
        assert_eq!(
            failed_text(&s),
            "준비 스텝을 한 번 실행하는 동안 서버가 서로 다른 쿠키를 51개 보냈습니다. 실행 한 번에 50개까지만 쓸 수 있어 부하를 시작하지 않았습니다"
        );
        assert_eq!(s.failed, 1);

        // 같은 쿠키 60번은 하나로 센다.
        let srv = serve(cookie_server(vec!["same=1; Path=/".to_string(); 60])).await;
        let s = run(&std_plan(&db, &srv.base, 1, vec![])).await;
        assert_eq!(s.ok, 1);

        // 실행 60번이 쿠키를 2개씩 받아도 실행마다 따로 센다. 요청마다 쿠키 이름이 달라서,
        // 실행 사이에 쿠키가 이어지면 벌의 쿠키가 2개를 넘는다.
        let n = Arc::new(AtomicUsize::new(0));
        let srv = serve(Arc::new(move |_| {
            let i = n.fetch_add(1, Ordering::SeqCst);
            let mut r = Reply::ok("{\"token\":\"t\",\"csrf\":\"c\"}");
            r.headers = vec![format!("r{i}a=1; Path=/"), format!("r{i}b=1; Path=/")];
            r
        }))
        .await;
        let s = run(&std_plan(&db, &srv.base, 60, vec![])).await;
        let bundles = ready(&s);
        assert_eq!(bundles.len(), 60);
        for (k, b) in bundles.iter().enumerate() {
            assert_eq!(b.cookies.len(), 2, "k={k}");
            assert_eq!(b.cookie_count(), 2, "k={k}");
        }
    }

    #[tokio::test]
    async fn cookies_over_limit_stops() {
        let db = db().await;
        let srv = serve(cookie_server(vec![format!(
            "a={}; Path=/",
            "x".repeat(200)
        )]))
        .await;
        let mut p = std_plan(&db, &srv.base, 1, vec![]);
        p.cookies_max = 100;
        let s = run(&p).await;
        assert_eq!(
            failed_text(&s),
            "준비 스텝에서 받은 쿠키가 너무 큽니다(실행 한 번에 64 KiB까지)"
        );
        assert_eq!(s.failed, 1);
    }

    #[tokio::test]
    async fn bundle_over_limit_stops() {
        let db = db().await;
        let srv = serve(Arc::new(|_| {
            Reply::ok(&format!(
                "{{\"token\":\"{}\",\"csrf\":\"c\"}}",
                "x".repeat(200)
            ))
        }))
        .await;
        let mut p = std_plan(&db, &srv.base, 1, vec![]);
        p.bundle_max = 100;
        let s = run(&p).await;
        assert_eq!(
            failed_text(&s),
            "준비 스텝에서 받은 값이 너무 큽니다(실행 한 번에 1 MiB까지)"
        );
        assert_eq!(s.failed, 1);
    }

    #[tokio::test]
    async fn total_over_limit_stops() {
        let db = db().await;
        let srv = serve(Arc::new(|_| {
            Reply::ok(&format!(
                "{{\"token\":\"{}\",\"csrf\":\"c\"}}",
                "x".repeat(45)
            ))
        }))
        .await;
        // 벌 하나 = "token"(5) + 45 = 50바이트. 둘은 100, 셋째에서 120을 넘는다.
        let mut p = std_plan(&db, &srv.base, 5, vec![]);
        p.total_max = 120;
        let s = run(&p).await;
        assert_eq!(
            failed_text(&s),
            "준비 스텝에서 받은 값의 합이 너무 큽니다(256 MiB까지)"
        );
        assert_eq!((s.ok, s.failed), (2, 1));
    }

    #[test]
    fn limit_texts_follow_the_constants() {
        assert_eq!(
            limit_texts(),
            [
                "준비 스텝을 한 번 실행하는 동안 서버가 서로 다른 쿠키를 51개 보냈습니다. 실행 한 번에 50개까지만 쓸 수 있어 부하를 시작하지 않았습니다",
                "준비 스텝에서 받은 쿠키가 너무 큽니다(실행 한 번에 64 KiB까지)",
                "준비 스텝에서 받은 값이 너무 큽니다(실행 한 번에 1 MiB까지)",
                "준비 스텝에서 받은 값의 합이 너무 큽니다(256 MiB까지)",
            ]
        );
        assert_eq!(size_text(64 << 10), "64 KiB");
        assert_eq!(size_text(3 << 20), "3 MiB");
        assert_eq!(size_text(1536), "1536 B");
        assert_eq!(size_text(0), "0 B");
    }

    #[test]
    fn limits_are_checked_in_order() {
        let cookie = |n: &str| handicap_engine::SetCookie {
            url: "http://h/".to_string(),
            header: format!("{n}=1; Path=/").into_bytes(),
        };
        let bundle = SetupBundle {
            values: Arc::new([("token".to_string(), "v".to_string())].into()),
            cookies: vec![cookie("a"), cookie("b")],
        };
        let t = |cc, cm, bm, tm| over_limit(cc, cm, bm, tm, &bundle, 100).unwrap();
        assert!(t(1, 1, 1, 1).contains("서로 다른 쿠키를 2개"));
        assert!(t(50, 1, 1, 1).contains("쿠키가 너무 큽니다"));
        assert!(t(50, 64 << 10, 1, 1).contains("받은 값이 너무 큽니다"));
        assert!(t(50, 64 << 10, 1 << 20, 1).contains("값의 합이 너무 큽니다"));
        assert!(over_limit(50, 64 << 10, 1 << 20, 256 << 20, &bundle, 100).is_none());
    }

    #[tokio::test]
    async fn limit_counts_kept_values_only() {
        let db = db().await;
        // csrf는 본 스텝에 나오지 않아 벌에서 빠지므로 10 KB여도 세지 않는다.
        let srv = serve(Arc::new(|_| {
            Reply::ok(&format!(
                "{{\"token\":\"t\",\"csrf\":\"{}\"}}",
                "x".repeat(10_000)
            ))
        }))
        .await;
        let mut p = std_plan(&db, &srv.base, 1, vec![]);
        p.bundle_max = 1_000;
        let s = run(&p).await;
        let b = &ready(&s)[0];
        assert!(!b.values.contains_key("csrf"));
        assert_eq!(b.values["token"], "t");
    }

    // ── 글 ──

    fn setup_failed(kind: &'static str, var: Option<&str>, status: Option<u16>) -> EngineError {
        EngineError::SetupFailed {
            step_id: S1.to_string(),
            kind,
            var: var.map(str::to_string),
            status,
        }
    }

    #[test]
    fn once_text_has_no_position() {
        let e = setup_failed("status_assert", None, Some(401));
        assert_eq!(
            failure_text(SetupShare::Once, 1, 0, "login", &e),
            format!("{HEAD} 「login」 스텝: 상태 코드 검증 실패 (401)")
        );
        assert_eq!(
            failure_text(SetupShare::PerRow, 5, 3, "login", &e),
            format!("{HEAD} 5번 중 4번째 실행, 「login」 스텝: 상태 코드 검증 실패 (401)")
        );
        let e = setup_failed("unknown_var", Some("nope"), None);
        assert_eq!(
            failure_text(SetupShare::Once, 1, 0, "login", &e),
            format!("{HEAD} 「login」 스텝: 정의되지 않은 변수 (nope)")
        );
        let e = setup_failed("extract", Some("hidden"), Some(200));
        assert_eq!(
            failure_text(SetupShare::Once, 1, 0, "login", &e),
            format!("{HEAD} 「login」 스텝: 값 추출 실패")
        );
        assert_eq!(
            failure_text(SetupShare::Once, 1, 0, "login", &EngineError::Aborted),
            HEAD
        );
    }

    #[test]
    fn failure_text_handles_empty_and_long_names() {
        let e = setup_failed("timeout", None, None);
        let t = failure_text(SetupShare::Once, 1, 0, "", &e);
        assert!(t.contains(&format!("「{S1}」")), "{t}");
        let long = "가".repeat(100);
        let t = failure_text(SetupShare::Once, 1, 0, &long, &e);
        assert!(t.contains(&format!("「{}…」", "가".repeat(64))), "{t}");
        assert!(!t.contains(&"가".repeat(65)));
        let e = setup_failed("cast_failed", Some(&"v".repeat(5_000)), None);
        let t = failure_text(SetupShare::PerRow, u32::MAX, u32::MAX - 1, &long, &e);
        assert!(t.chars().count() <= 1_000, "{}", t.chars().count());
    }

    #[test]
    fn failure_words_match_shared_table() {
        let raw = include_str!("../../../testdata/setup_failure_words.json");
        let table: serde_json::Value = serde_json::from_str(raw).unwrap();
        let labels = table["labels"].as_object().unwrap();
        assert_eq!(labels.len(), 22);
        for (k, v) in labels {
            assert_eq!(failure_word(k), v.as_str().unwrap(), "{k}");
        }
        for k in ErrorKind::ALL {
            assert!(labels.contains_key(k.as_str()), "{}", k.as_str());
        }
        for k in SECTION_FIXED_FAILURE_KINDS {
            assert!(labels.contains_key(k), "{k}");
        }
        let other = &table["other_os"];
        let kind = ErrorKind::other_os(other["n"].as_str().unwrap().parse().unwrap()).unwrap();
        assert_eq!(kind.as_str(), "other_os_10013");
        assert_eq!(failure_word(kind.as_str()), other["text"].as_str().unwrap());
    }

    #[tokio::test]
    async fn failure_text_never_contains_values_or_urls() {
        let db = db().await;
        let srv = serve(Arc::new(|req| {
            let mut r = Reply::ok("{\"x\":\"SECRET\"}");
            if req.path.starts_with("/status") {
                r.status = 500;
                r.body = "SECRET".to_string();
            }
            r
        }))
        .await;
        // 닫힌 포트: 주소에 SECRET.
        let closed = {
            let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
            l.local_addr().unwrap().port()
        };
        let b = &srv.base;
        let step = |url: &str, extra: &str| {
            format!(
                "version: 1\nname: t\nsetup:\n  steps:\n    - {{ id: \"{S1}\", name: s, type: http, request: {{ method: GET, url: \"{url}\" }}, assert: [{{ status: 200 }}]{extra} }}\nsteps: []\n"
            )
        };
        // (이름, 시나리오, 실패한 스텝 이름, 낱말 + 괄호) — 맨 머리 글로 떨어지면 실패한다.
        let cases = vec![
            (
                "transport",
                step(&format!("http://127.0.0.1:{closed}/SECRET"), ""),
                "s",
                "연결 거부",
            ),
            (
                "status",
                step(&format!("{b}/status/SECRET"), ""),
                "s",
                "상태 코드 검증 실패 (500)",
            ),
            (
                "extract",
                step(
                    &format!("{b}/SECRET"),
                    ", extract: [{ var: y, from: body, path: \"$.missing\" }]",
                ),
                "s",
                "값 추출 실패",
            ),
            (
                "unknown",
                step(&format!("{b}/SECRET/{{{{nope}}}}"), ""),
                "s",
                "정의되지 않은 변수 (nope)",
            ),
            (
                "malformed",
                step(&format!("{b}/SECRET/{{{{unclosed"), ""),
                "s",
                "잘못된 변수 표기",
            ),
            (
                "cast",
                format!(
                    "version: 1\nname: t\nsetup:\n  steps:\n    - {{ id: \"{S1}\", name: a, type: http, request: {{ method: GET, url: \"{b}/SECRET\" }}, assert: [{{ status: 200 }}], extract: [{{ var: x, from: body, path: \"$.x\" }}] }}\n    - {{ id: \"{S2}\", name: b, type: http, request: {{ method: POST, url: \"{b}/SECRET\", body: {{ json: {{ n: \"{{{{x:num}}}}\" }} }} }}, assert: [] }}\nsteps: []\n"
                ),
                "b",
                // 엔진이 `CastFailed.var`에 토큰 글자(`{{x}}`)를 그대로 담는다.
                "타입 변환 실패 ({{x}})",
            ),
        ];
        for (name, yaml, step_name, word) in cases {
            let p = plan(
                &db,
                yaml,
                1,
                SetupShare::Once,
                vec![],
                Duration::from_secs(5),
            );
            let s = run(&p).await;
            let t = failed_text(&s);
            assert_eq!(t, format!("{HEAD} 「{step_name}」 스텝: {word}"), "{name}");
            assert!(!t.contains("SECRET"), "{name}: {t}");
            assert!(!t.contains("127.0.0.1"), "{name}: {t}");
        }
    }

    #[tokio::test]
    async fn save_stats_is_readable_by_report() {
        let db = db().await;
        let srv = serve(login_handler()).await;
        let p = std_plan(&db, &srv.base, 3, vec![]);
        let s = run(&p).await;
        assert_eq!(s.ok, 3);
        save_stats(&db, "R1", &s).await.unwrap();
        assert_eq!(
            crate::store::section::section_outcome_totals(&db, "R1", "setup")
                .await
                .unwrap(),
            Some(SectionTotals {
                ok: 3,
                failed: 0,
                interrupted: 0
            })
        );
        let sc = Scenario::from_yaml(&std_yaml(&srv.base)).unwrap();
        let steps = crate::store::section::section_steps(&db, "R1")
            .await
            .unwrap();
        let outs = crate::store::section::section_outcomes(&db, "R1")
            .await
            .unwrap();
        assert!(steps.iter().all(|r| r.worker_id == SETUP_WORKER_ID));
        assert_eq!(outs.len(), 1);
        assert_eq!(outs[0].last_done_ms, 0);
        let report = crate::report::build_setup_report(sc.setup_steps(), &steps, &outs).unwrap();
        assert_eq!(
            report.steps[0].count,
            srv.hits.load(Ordering::SeqCst) as u64
        );
        assert_eq!(report.steps[0].count, 3);
        assert_eq!(report.ok, 3);
    }

    #[tokio::test]
    async fn save_stats_writes_one_outcome_row_even_when_nothing_succeeded() {
        let db = db().await;
        let s = SetupSummary {
            end: SetupEnd::Cancelled,
            ok: 0,
            failed: 0,
            interrupted: 0,
            step_stats: vec![],
        };
        save_stats(&db, "R2", &s).await.unwrap();
        assert_eq!(
            crate::store::section::section_outcome_totals(&db, "R2", "setup")
                .await
                .unwrap(),
            Some(SectionTotals {
                ok: 0,
                failed: 0,
                interrupted: 0
            })
        );
    }
}
