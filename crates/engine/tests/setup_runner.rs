//! 준비 구간을 부하 밖에서 한 번 실행하는 `SetupRunner` — 공개 함수만 쓴다.
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use handicap_engine::{
    CookieJarMode, EngineError, LatencyBasis, Scenario, SetupRunOutcome, SetupRunner,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

const S1: &str = "01HX0000000000000000000001";
const S2: &str = "01HX0000000000000000000002";

/// (요청 대상, `Cookie` 헤더) 목록.
type Seen = Arc<Mutex<Vec<(String, Option<String>)>>>;

/// 요청 한 줄과 `Cookie` 헤더를 적고, keep-alive로 응답하는 손 응답기.
struct Server {
    base: String,
    conns: Arc<AtomicUsize>,
    seen: Seen,
    /// 응답을 기다리게 한 요청이 동시에 최대 몇 개였나(`peak.store(0)`으로 다시 잰다).
    peak: Arc<AtomicUsize>,
}

type Reply = Arc<dyn Fn(&str) -> (u16, Vec<String>, String) + Send + Sync>;

async fn serve(reply: Reply) -> Server {
    serve_delayed(reply, Duration::ZERO).await
}

/// 응답 전에 `delay`만큼 쉬는 응답기(실행이 서로 겹치게 한다).
async fn serve_delayed(reply: Reply, delay: Duration) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let conns = Arc::new(AtomicUsize::new(0));
    let seen: Seen = Arc::default();
    let peak = Arc::new(AtomicUsize::new(0));
    let inflight = Arc::new(AtomicUsize::new(0));
    let (c, s, pk) = (conns.clone(), seen.clone(), peak.clone());
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                return;
            };
            c.fetch_add(1, Ordering::SeqCst);
            let (s, reply) = (s.clone(), reply.clone());
            let (pk, inflight) = (pk.clone(), inflight.clone());
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut chunk = [0u8; 4096];
                loop {
                    let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") else {
                        match sock.read(&mut chunk).await {
                            Ok(0) | Err(_) => return,
                            Ok(n) => {
                                buf.extend_from_slice(&chunk[..n]);
                                continue;
                            }
                        }
                    };
                    let head = String::from_utf8_lossy(&buf[..end]).to_string();
                    buf.drain(..end + 4);
                    let mut lines = head.lines();
                    let target = lines
                        .next()
                        .unwrap_or("")
                        .split(' ')
                        .nth(1)
                        .unwrap_or("")
                        .to_string();
                    let cookie = lines
                        .filter_map(|l| l.split_once(':'))
                        .find(|(k, _)| k.eq_ignore_ascii_case("cookie"))
                        .map(|(_, v)| v.trim().to_string());
                    s.lock().unwrap().push((target.clone(), cookie));
                    let (status, set, body) = reply(&target);
                    let now = inflight.fetch_add(1, Ordering::SeqCst) + 1;
                    pk.fetch_max(now, Ordering::SeqCst);
                    if !delay.is_zero() {
                        tokio::time::sleep(delay).await;
                    }
                    inflight.fetch_sub(1, Ordering::SeqCst);
                    let mut out =
                        format!("HTTP/1.1 {status} X\r\ncontent-length: {}\r\n", body.len());
                    for h in set {
                        out.push_str(&format!("set-cookie: {h}\r\n"));
                    }
                    out.push_str("\r\n");
                    out.push_str(&body);
                    if sock.write_all(out.as_bytes()).await.is_err() {
                        return;
                    }
                }
            });
        }
    });
    Server {
        base,
        conns,
        seen,
        peak,
    }
}

fn http_step(id: &str, extra: &str) -> String {
    format!("    - {{ type: http, id: \"{id}\", {extra} }}\n")
}

fn scenario(vars: &str, steps: &str, jar: &str) -> Arc<Scenario> {
    let yaml = format!(
        "version: 1\nname: t\ncookie_jar: {jar}\n{vars}setup:\n  steps:\n{steps}steps: []\n"
    );
    Arc::new(Scenario::from_yaml(&yaml).unwrap())
}

fn runner(sc: Arc<Scenario>) -> SetupRunner {
    SetupRunner::new(
        sc,
        BTreeMap::new(),
        Duration::from_secs(5),
        None,
        LatencyBasis::default(),
    )
}

fn plain_reply() -> Reply {
    Arc::new(|_| (200, vec![], "{\"token\":\"t\"}".to_string()))
}

async fn once(r: &SetupRunner, k: u32) -> SetupRunOutcome {
    r.run_once(k, &BTreeMap::new(), &CancellationToken::new())
        .await
        .unwrap()
}

fn done(o: SetupRunOutcome) -> (BTreeMap<String, String>, Vec<handicap_engine::SetCookie>) {
    match o {
        SetupRunOutcome::Done { extracted, cookies } => (extracted, cookies),
        SetupRunOutcome::Failed(e) => panic!("failed: {e}"),
        SetupRunOutcome::Cancelled => panic!("cancelled"),
    }
}

fn failed(o: SetupRunOutcome) -> EngineError {
    match o {
        SetupRunOutcome::Failed(e) => e,
        SetupRunOutcome::Done { .. } => panic!("expected failure, got done"),
        SetupRunOutcome::Cancelled => panic!("cancelled"),
    }
}

#[tokio::test]
async fn run_once_uses_k_as_vu_id_and_zero_iter() {
    let srv = serve(plain_reply()).await;
    let steps = http_step(
        S1,
        &format!(
            "name: a, request: {{ method: GET, url: \"{}/login?v=${{vu_id}}&i=${{iter_id}}\" }}",
            srv.base
        ),
    );
    let r = runner(scenario("", &steps, "auto"));
    done(once(&r, 3).await);
    let seen = srv.seen.lock().unwrap();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].0, "/login?v=3&i=0");
}

#[tokio::test]
async fn injected_values_win_over_scenario_vars_and_request_generators() {
    let srv = serve(plain_reply()).await;
    let steps = format!(
        "{}{}",
        http_step(
            S1,
            &format!(
                "name: a, request: {{ method: GET, url: \"{}/a?u={{{{user}}}}&t={{{{tok}}}}\" }}",
                srv.base
            )
        ),
        http_step(
            S2,
            &format!(
                "name: b, request: {{ method: GET, url: \"{}/b?u={{{{user}}}}&t={{{{tok}}}}\" }}",
                srv.base
            )
        ),
    );
    let vars = "variables:\n  user: a\n  tok: {gen: uuid, refresh: request}\n";
    let r = runner(scenario(vars, &steps, "auto"));
    let mut injected = BTreeMap::new();
    injected.insert("user".to_string(), "row-user".to_string());
    injected.insert("tok".to_string(), "row-tok".to_string());
    let o = r
        .run_once(0, &injected, &CancellationToken::new())
        .await
        .unwrap();
    done(o);
    let seen = srv.seen.lock().unwrap();
    assert_eq!(seen[0].0, "/a?u=row-user&t=row-tok");
    assert_eq!(seen[1].0, "/b?u=row-user&t=row-tok");
}

#[tokio::test]
async fn each_run_starts_with_an_empty_jar() {
    let srv = serve(Arc::new(|_| {
        (200, vec!["sid=1; Path=/".to_string()], String::new())
    }))
    .await;
    let steps = http_step(
        S1,
        &format!(
            "name: a, request: {{ method: GET, url: \"{}/login\" }}",
            srv.base
        ),
    );
    let r = runner(scenario("", &steps, "auto"));
    for k in 0..2 {
        let (_, cookies) = done(once(&r, k).await);
        assert_eq!(cookies.len(), 1, "run {k}");
    }
    let seen = srv.seen.lock().unwrap();
    assert_eq!(seen.len(), 2);
    assert!(seen.iter().all(|(_, c)| c.is_none()), "{seen:?}");
}

#[tokio::test]
async fn clients_are_reused() {
    let srv = serve(plain_reply()).await;
    let steps = http_step(
        S1,
        &format!(
            "name: a, request: {{ method: GET, url: \"{}/x\" }}",
            srv.base
        ),
    );
    let r = runner(scenario("", &steps, "auto"));
    for k in 0..6 {
        done(once(&r, k).await);
    }
    assert_eq!(srv.conns.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn idle_connection_is_not_reused() {
    let srv = serve(plain_reply()).await;
    let steps = http_step(
        S1,
        &format!(
            "name: a, request: {{ method: GET, url: \"{}/x\" }}",
            srv.base
        ),
    );
    let r = runner(scenario("", &steps, "auto"));
    done(once(&r, 0).await);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    done(once(&r, 1).await);
    assert_eq!(srv.conns.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn done_returns_extracts_and_cookies() {
    let srv = serve(Arc::new(|_| {
        (
            200,
            vec!["sid=abc; Path=/".to_string()],
            "{\"token\":\"t1\"}".to_string(),
        )
    }))
    .await;
    let steps = http_step(
        S1,
        &format!(
            "name: a, request: {{ method: GET, url: \"{}/login\" }}, extract: [{{ from: body, var: token, path: \"$.token\" }}]",
            srv.base
        ),
    );
    let r = runner(scenario("", &steps, "auto"));
    let (extracted, cookies) = done(once(&r, 0).await);
    assert_eq!(extracted.get("token").map(String::as_str), Some("t1"));
    assert_eq!(cookies.len(), 1);
    assert_eq!(cookies[0].header, b"sid=abc; Path=/".to_vec());
    assert_eq!(cookies[0].url, format!("{}/login", srv.base));
}

#[tokio::test]
async fn cookie_off_returns_no_cookies() {
    let srv = serve(Arc::new(|_| {
        (200, vec!["sid=abc; Path=/".to_string()], String::new())
    }))
    .await;
    let steps = http_step(
        S1,
        &format!(
            "name: a, request: {{ method: GET, url: \"{}/login\" }}",
            srv.base
        ),
    );
    let sc = scenario("", &steps, "off");
    assert_eq!(sc.cookie_jar, CookieJarMode::Off);
    let r = runner(sc);
    let (_, cookies) = done(once(&r, 0).await);
    assert!(cookies.is_empty());
}

#[tokio::test]
async fn failed_status_assert_carries_status() {
    let srv = serve(Arc::new(|_| (401, vec![], String::new()))).await;
    let steps = http_step(
        S1,
        &format!(
            "name: a, request: {{ method: GET, url: \"{}/x\" }}, assert: [{{ status: 200 }}]",
            srv.base
        ),
    );
    let r = runner(scenario("", &steps, "auto"));
    match failed(once(&r, 0).await) {
        EngineError::SetupFailed {
            step_id,
            kind,
            var,
            status,
        } => {
            assert_eq!(step_id, S1);
            assert_eq!(kind, "status_assert");
            assert_eq!(var, None);
            assert_eq!(status, Some(401));
        }
        e => panic!("{e}"),
    }
}

#[tokio::test]
async fn failed_http_status_and_extract_carry_status_only_when_status_kind() {
    let srv = serve(Arc::new(|_| (500, vec![], String::new()))).await;
    let steps = http_step(
        S1,
        &format!(
            "name: a, request: {{ method: GET, url: \"{}/x\" }}",
            srv.base
        ),
    );
    let r = runner(scenario("", &steps, "auto"));
    match failed(once(&r, 0).await) {
        EngineError::SetupFailed { kind, status, .. } => {
            assert_eq!(kind, "http_status");
            assert_eq!(status, Some(500));
        }
        e => panic!("{e}"),
    }

    let srv = serve(plain_reply()).await;
    let steps = http_step(
        S1,
        &format!(
            "name: a, request: {{ method: GET, url: \"{}/x\" }}, extract: [{{ from: body, var: nope, path: \"$.missing\" }}]",
            srv.base
        ),
    );
    let r = runner(scenario("", &steps, "auto"));
    match failed(once(&r, 0).await) {
        EngineError::SetupFailed { kind, status, .. } => {
            assert_eq!(kind, "extract");
            assert_eq!(status, None);
        }
        e => panic!("{e}"),
    }
}

#[test]
fn setup_failed_text_is_unchanged() {
    let e = EngineError::SetupFailed {
        step_id: "s1".into(),
        kind: "status_assert",
        var: None,
        status: Some(401),
    };
    assert_eq!(e.to_string(), "준비 스텝 s1 실패: status_assert");
    let e = EngineError::SetupFailed {
        step_id: "s1".into(),
        kind: "unknown_var",
        var: Some("token".into()),
        status: None,
    };
    assert_eq!(e.to_string(), "준비 스텝 s1 실패: unknown_var (token)");
}

#[tokio::test]
async fn cancel_during_think_returns_cancelled() {
    let srv = serve(plain_reply()).await;
    let steps = http_step(
        S1,
        &format!(
            "name: a, request: {{ method: GET, url: \"{}/x\" }}, think_time: {{ min_ms: 60000, max_ms: 60000 }}",
            srv.base
        ),
    );
    let r = runner(scenario("", &steps, "auto"));
    let cancel = CancellationToken::new();
    let c2 = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(50)).await;
        c2.cancel();
    });
    let t = Instant::now();
    let o = r.run_once(0, &BTreeMap::new(), &cancel).await.unwrap();
    assert!(matches!(o, SetupRunOutcome::Cancelled));
    assert!(t.elapsed() < Duration::from_secs(1));
}

#[tokio::test]
async fn step_stats_merge_all_runs() {
    let srv = serve(plain_reply()).await;
    let steps = http_step(
        S1,
        &format!(
            "name: a, request: {{ method: GET, url: \"{}/x\" }}",
            srv.base
        ),
    );
    let r = runner(scenario("", &steps, "auto"));
    for k in 0..3 {
        done(once(&r, k).await);
    }
    let stats = r.take_step_stats();
    assert_eq!(stats.len(), 1);
    assert_eq!(stats[0].count, 3);
    assert!(r.take_step_stats().is_empty());
}

#[tokio::test]
async fn failed_run_client_is_not_reused() {
    let calls = Arc::new(AtomicUsize::new(0));
    let c = calls.clone();
    let srv = serve(Arc::new(move |_| {
        let n = c.fetch_add(1, Ordering::SeqCst);
        let status = if n == 0 { 401 } else { 200 };
        (status, vec!["sid=1; Path=/".to_string()], String::new())
    }))
    .await;
    let steps = http_step(
        S1,
        &format!(
            "name: a, request: {{ method: GET, url: \"{}/login\" }}, assert: [{{ status: 200 }}]",
            srv.base
        ),
    );
    let r = runner(scenario("", &steps, "auto"));
    failed(once(&r, 0).await);
    done(once(&r, 1).await);
    let seen = srv.seen.lock().unwrap();
    assert_eq!(seen.len(), 2);
    assert!(seen[1].1.is_none(), "{seen:?}");
    assert_eq!(srv.conns.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn cancelled_run_client_is_not_reused() {
    let srv = serve(Arc::new(|_| {
        (200, vec!["sid=1; Path=/".to_string()], String::new())
    }))
    .await;
    let steps = http_step(
        S1,
        &format!(
            "name: a, request: {{ method: GET, url: \"{}/login\" }}, think_time: {{ min_ms: 60000, max_ms: 60000 }}",
            srv.base
        ),
    );
    let r = runner(scenario("", &steps, "auto"));
    for k in 0..2 {
        let cancel = CancellationToken::new();
        let c2 = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(200)).await;
            c2.cancel();
        });
        let o = r.run_once(k, &BTreeMap::new(), &cancel).await.unwrap();
        assert!(matches!(o, SetupRunOutcome::Cancelled), "run {k}");
    }
    let seen = srv.seen.lock().unwrap();
    assert_eq!(seen.len(), 2);
    assert!(seen[1].1.is_none(), "{seen:?}");
    assert_eq!(srv.conns.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn concurrent_runs_keep_cookies_apart() {
    let srv = serve_delayed(
        Arc::new(|target| {
            let v = target.rsplit('=').next().unwrap_or("").to_string();
            (
                200,
                vec![format!("sid={v}; Path=/")],
                format!("{{\"token\":\"tok{v}\"}}"),
            )
        }),
        Duration::from_millis(100),
    )
    .await;
    let steps = http_step(
        S1,
        &format!(
            "name: a, request: {{ method: GET, url: \"{}/login?v=${{vu_id}}\" }}, extract: [{{ from: body, var: token, path: \"$.token\" }}]",
            srv.base
        ),
    );
    let r = runner(scenario("", &steps, "auto"));
    for batch in 0..2 {
        srv.peak.store(0, Ordering::SeqCst);
        let outcomes = futures::future::join_all((0..10u32).map(|k| {
            let r = &r;
            async move { (k, once(r, k).await) }
        }))
        .await;
        // 겹쳐 돌았다면 응답기가 동시에 둘 이상을 들고 있던 때가 있다.
        assert!(srv.peak.load(Ordering::SeqCst) > 1, "batch {batch}");
        for (k, o) in outcomes {
            let (extracted, cookies) = done(o);
            assert_eq!(
                extracted.get("token").map(String::as_str),
                Some(format!("tok{k}").as_str()),
                "batch {batch} k {k}"
            );
            assert_eq!(cookies.len(), 1, "batch {batch} k {k}");
            assert_eq!(cookies[0].header, format!("sid={k}; Path=/").into_bytes());
        }
    }
    let seen = srv.seen.lock().unwrap();
    assert_eq!(seen.len(), 20);
    assert!(seen.iter().all(|(_, c)| c.is_none()), "{seen:?}");
}
