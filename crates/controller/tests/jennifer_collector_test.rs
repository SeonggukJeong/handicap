//! Jennifer 수집 작업(spec §6.3 R16–R28). 가짜 Jennifer는 이 파일 안의 작은 axum 서버다 —
//! 응답기 안에서 지연·진행 중 수·「요청을 처리하는 도중」의 상태 변경을 다룰 수 있어야 해서.
//! 기다림은 `wait_until!`(20ms마다 확인, 5초 넘으면 실패). 가상 시계는 쓰지 않는다(sqlx 풀).

use std::collections::{HashMap, HashSet, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU16, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::get;
use handicap_controller::jennifer::client::gunzip;
use handicap_controller::jennifer::collector::{self, StartArgs, Timing};
use handicap_controller::jennifer::config::{
    Baseline, Baselines, JenniferRunConfig, JenniferTarget, TargetMode,
};
use handicap_controller::jennifer::{
    NOTE_CONNECTION_CHANGED, NOTE_DOMAINS_CAPPED, NOTE_LIFETIME_CAP, NOTE_NEVER_POLLED,
    NOTE_NO_CONNECTION, NOTE_NO_DOMAIN_LIST, NOTE_STATUS_READ_FAILED,
};
use handicap_controller::store::{self, jennifer as js, runs, scenarios};
use runs::RunStatus;
use sqlx::Row;
use tokio::task::JoinHandle;

const TOKEN: &str = "tok-test-1";
const TOKEN_2: &str = "tok-test-2";
const DOMAIN_A: i64 = 10000;
const INSTANCE_BODY: &str = r#"{"result":[{"instanceName":"app-7b7c7946df-aaaaa","tps":1.5}]}"#;
const INSTANCE_PATH: &str = "/api/realtime/instance";
const DOMAIN_PATH: &str = "/api/domain";

macro_rules! wait_until {
    ($what:expr, $cond:expr) => {{
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if $cond {
                break;
            }
            assert!(Instant::now() < deadline, "5초 안에 되지 않음: {}", $what);
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }};
}

// ---------------------------------------------------------------- 가짜 Jennifer

type Hook = Box<dyn FnOnce() -> Pin<Box<dyn Future<Output = ()> + Send>> + Send>;

#[derive(Clone, Debug)]
struct Req {
    at: Instant,
    path: &'static str,
    domain_id: Option<i64>,
    auth: Option<String>,
}

#[derive(Default)]
struct FakeState {
    instance_delay_ms: AtomicU64,
    /// 0이면 200.
    instance_status: AtomicU16,
    /// 앞에서부터 하나씩 쓰고, 비면 `instance_status`.
    instance_statuses: Mutex<VecDeque<u16>>,
    list_failures_left: Mutex<u32>,
    /// 있으면 목록 요청은 이것이 풀릴 때까지 응답하지 않는다.
    list_gate: Mutex<Option<Arc<tokio::sync::Notify>>>,
    domains: Mutex<Vec<(i64, String)>>,
    log: Mutex<Vec<Req>>,
    /// 도메인별 (지금 진행 중, 최댓값).
    in_flight: Mutex<HashMap<i64, (u32, u32)>>,
    instance_count: AtomicU32,
    /// n번째 instance 요청을 처리하는 도중(응답하기 전)에 한 번 부른다.
    hook: Mutex<Option<(u32, Hook)>>,
    hook_done_at: Mutex<Option<Instant>>,
}

impl FakeState {
    fn record(&self, path: &'static str, domain_id: Option<i64>, headers: &HeaderMap) {
        let auth = headers
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        self.log.lock().unwrap().push(Req {
            at: Instant::now(),
            path,
            domain_id,
            auth,
        });
    }

    fn requests(&self, path: &str) -> Vec<Req> {
        self.log
            .lock()
            .unwrap()
            .iter()
            .filter(|r| r.path == path)
            .cloned()
            .collect()
    }

    fn total_requests(&self) -> usize {
        self.log.lock().unwrap().len()
    }

    fn max_in_flight(&self, domain_id: i64) -> u32 {
        self.in_flight
            .lock()
            .unwrap()
            .get(&domain_id)
            .map(|(_, m)| *m)
            .unwrap_or(0)
    }

    fn set_hook(&self, nth: u32, hook: Hook) {
        *self.hook.lock().unwrap() = Some((nth, hook));
    }

    fn hook_done_at(&self) -> Option<Instant> {
        *self.hook_done_at.lock().unwrap()
    }

    fn instance_requests_after_hook(&self) -> Vec<Req> {
        let at = self.hook_done_at().expect("hook ran");
        self.requests(INSTANCE_PATH)
            .into_iter()
            .filter(|r| r.at > at)
            .collect()
    }
}

struct InFlightGuard {
    state: Arc<FakeState>,
    domain_id: i64,
}

impl InFlightGuard {
    fn enter(state: &Arc<FakeState>, domain_id: i64) -> Self {
        let mut m = state.in_flight.lock().unwrap();
        let e = m.entry(domain_id).or_insert((0, 0));
        e.0 += 1;
        e.1 = e.1.max(e.0);
        Self {
            state: state.clone(),
            domain_id,
        }
    }
}

impl Drop for InFlightGuard {
    fn drop(&mut self) {
        if let Some(e) = self
            .state
            .in_flight
            .lock()
            .unwrap()
            .get_mut(&self.domain_id)
        {
            e.0 -= 1;
        }
    }
}

async fn domain_handler(
    State(s): State<Arc<FakeState>>,
    headers: HeaderMap,
) -> (StatusCode, String) {
    s.record(DOMAIN_PATH, None, &headers);
    let gate = s.list_gate.lock().unwrap().clone();
    if let Some(gate) = gate {
        gate.notified().await;
    }
    let fail = {
        let mut left = s.list_failures_left.lock().unwrap();
        let fail = *left > 0;
        *left = left.saturating_sub(1);
        fail
    };
    if fail {
        return (StatusCode::INTERNAL_SERVER_ERROR, "{}".into());
    }
    let result: Vec<serde_json::Value> = s
        .domains
        .lock()
        .unwrap()
        .iter()
        .map(|(id, name)| {
            serde_json::json!({"domainId": id, "name": name,
                "instanceCount": {"total": 1, "live": 1}})
        })
        .collect();
    (
        StatusCode::OK,
        serde_json::json!({ "result": result }).to_string(),
    )
}

#[derive(serde::Deserialize)]
struct InstanceQuery {
    domain_id: i64,
}

async fn instance_handler(
    State(s): State<Arc<FakeState>>,
    Query(q): Query<InstanceQuery>,
    headers: HeaderMap,
) -> (StatusCode, &'static str) {
    s.record(INSTANCE_PATH, Some(q.domain_id), &headers);
    let n = s.instance_count.fetch_add(1, Ordering::SeqCst) + 1;
    let _guard = InFlightGuard::enter(&s, q.domain_id);
    let hook = {
        let mut h = s.hook.lock().unwrap();
        if h.as_ref().is_some_and(|(nth, _)| *nth == n) {
            h.take().map(|(_, f)| f)
        } else {
            None
        }
    };
    if let Some(f) = hook {
        f().await;
        *s.hook_done_at.lock().unwrap() = Some(Instant::now());
    }
    let delay = s.instance_delay_ms.load(Ordering::SeqCst);
    if delay > 0 {
        tokio::time::sleep(Duration::from_millis(delay)).await;
    }
    let queued = s.instance_statuses.lock().unwrap().pop_front();
    let code = queued.unwrap_or_else(|| s.instance_status.load(Ordering::SeqCst));
    if code == 0 || code == 200 {
        (StatusCode::OK, INSTANCE_BODY)
    } else {
        (StatusCode::from_u16(code).unwrap(), "{}")
    }
}

async fn start_fake(state: Arc<FakeState>) -> String {
    let app = axum::Router::new()
        .route(DOMAIN_PATH, get(domain_handler))
        .route(INSTANCE_PATH, get(instance_handler))
        .with_state(state);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{addr}")
}

// ---------------------------------------------------------------- 시험 틀

struct H {
    _dir: tempfile::TempDir,
    db: store::Db,
    scenario_id: String,
    run_id: String,
    fake: Arc<FakeState>,
    url: String,
    conn_id: i64,
}

fn timing() -> Timing {
    Timing {
        interval: Duration::from_millis(100),
        request_timeout: Duration::from_millis(80),
        domain_list_timeout: Duration::from_millis(200),
    }
}

/// 가짜 서버(도메인 10000 「테스트서비스A」) + 임시 DB + pending run. `register`면 연결도 등록한다.
async fn setup(register: bool) -> H {
    let dir = tempfile::tempdir().unwrap();
    let url = format!("sqlite://{}", dir.path().join("c.db").display());
    let db = store::connect(&url).await.unwrap();
    let fake = Arc::new(FakeState::default());
    fake.domains
        .lock()
        .unwrap()
        .push((DOMAIN_A, "테스트서비스A".into()));
    let fake_url = start_fake(fake.clone()).await;
    let conn_id = if register {
        js::upsert_connection(&db, &fake_url, Some(TOKEN), None, 5, 1)
            .await
            .unwrap()
            .unwrap()
            .id
    } else {
        0
    };
    let yaml = "version: 1\nname: t\nsteps: []\n";
    let sc: handicap_engine::Scenario = serde_yaml::from_str(yaml).unwrap();
    let scenario = scenarios::insert(&db, &sc, yaml).await.unwrap();
    let run_id = insert_run(&db, &scenario.id).await;
    H {
        _dir: dir,
        db,
        scenario_id: scenario.id,
        run_id,
        fake,
        url: fake_url,
        conn_id,
    }
}

async fn insert_run(db: &store::Db, scenario_id: &str) -> String {
    let profile: runs::Profile =
        serde_json::from_value(serde_json::json!({"vus": 1, "duration_seconds": 1})).unwrap();
    runs::insert(
        db,
        scenario_id,
        "version: 1\nname: t\nsteps: []\n",
        &profile,
        &serde_json::json!({}),
        None,
    )
    .await
    .unwrap()
    .id
}

fn selected(conn_id: i64, ids: &[i64]) -> JenniferRunConfig {
    JenniferRunConfig {
        targets: vec![JenniferTarget {
            connection_id: conn_id,
            mode: TargetMode::Selected,
            domain_ids: ids.to_vec(),
        }],
    }
}

fn all(conn_id: i64) -> JenniferRunConfig {
    JenniferRunConfig {
        targets: vec![JenniferTarget {
            connection_id: conn_id,
            mode: TargetMode::All,
            domain_ids: vec![],
        }],
    }
}

fn start_with(h: &H, config: JenniferRunConfig, cap: Duration, t: Timing) -> JoinHandle<()> {
    start_run(h, &h.run_id, config, true, cap, t)
}

fn start_run(
    h: &H,
    run_id: &str,
    config: JenniferRunConfig,
    workers_local: bool,
    cap: Duration,
    t: Timing,
) -> JoinHandle<()> {
    tokio::spawn(collector::run_collector(
        StartArgs {
            db: h.db.clone(),
            run_id: run_id.to_string(),
            config,
            workers_local,
            lifetime_cap: cap,
        },
        Some(t),
    ))
}

fn start(h: &H, config: JenniferRunConfig) -> JoinHandle<()> {
    start_with(h, config, Duration::from_secs(5), timing())
}

async fn set_running(h: &H) {
    runs::set_status(
        &h.db,
        &h.run_id,
        RunStatus::Running,
        Some(store::now_ms()),
        None,
    )
    .await
    .unwrap();
}

async fn set_completed(db: &store::Db, run_id: &str) {
    runs::set_status(
        db,
        run_id,
        RunStatus::Completed,
        None,
        Some(store::now_ms()),
    )
    .await
    .unwrap();
}

async fn samples(h: &H) -> i64 {
    js::count_samples(&h.db, &h.run_id).await.unwrap()
}

async fn jrow(h: &H) -> Option<js::RunJenniferRow> {
    js::get_run(&h.db, &h.run_id).await.unwrap()
}

async fn ended(h: &H) -> bool {
    jrow(h).await.is_some_and(|r| r.ended_ms.is_some())
}

async fn join(handle: JoinHandle<()>) {
    tokio::time::timeout(Duration::from_secs(5), handle)
        .await
        .expect("수집 작업이 5초 안에 끝나야 한다")
        .unwrap();
}

/// run을 끝내고 수집 작업이 끝나기를 기다린다.
async fn finish(h: &H, handle: JoinHandle<()>) {
    set_completed(&h.db, &h.run_id).await;
    join(handle).await;
}

struct SampleRow {
    domain_id: i64,
    seq: i64,
    sent_ms: i64,
    ok: i64,
    error_kind: Option<String>,
    http_status: Option<i64>,
    body_gz: Option<Vec<u8>>,
}

async fn sample_rows(h: &H) -> Vec<SampleRow> {
    sqlx::query(
        "SELECT domain_id, seq, sent_ms, ok, error_kind, http_status, body_gz \
         FROM run_jennifer_samples WHERE run_id = ? ORDER BY seq, domain_id",
    )
    .bind(&h.run_id)
    .fetch_all(&h.db)
    .await
    .unwrap()
    .into_iter()
    .map(|r| SampleRow {
        domain_id: r.get("domain_id"),
        seq: r.get("seq"),
        sent_ms: r.get("sent_ms"),
        ok: r.get("ok"),
        error_kind: r.get("error_kind"),
        http_status: r.get("http_status"),
        body_gz: r.get("body_gz"),
    })
    .collect()
}

fn hook<F, Fut>(f: F) -> Hook
where
    F: FnOnce() -> Fut + Send + 'static,
    Fut: Future<Output = ()> + Send + 'static,
{
    Box::new(move || -> Pin<Box<dyn Future<Output = ()> + Send>> { Box::pin(f()) })
}

// ---------------------------------------------------------------- 시험

#[tokio::test]
async fn no_connection_writes_note_only() {
    let h = setup(false).await;
    set_running(&h).await;
    join(start(&h, selected(1, &[DOMAIN_A]))).await;
    let r = jrow(&h).await.expect("run_jennifer 행");
    assert_eq!(r.snapshot_json, None);
    assert_eq!(r.note.as_deref(), Some(NOTE_NO_CONNECTION));
    assert_eq!(r.ended_ms, Some(r.started_ms));
    assert_eq!(samples(&h).await, 0);
    assert_eq!(h.fake.total_requests(), 0);
}

#[tokio::test]
async fn unknown_connection_id_is_no_connection() {
    let h = setup(true).await;
    assert_eq!(h.conn_id, 1);
    set_running(&h).await;
    join(start(&h, selected(99, &[DOMAIN_A]))).await;
    let r = jrow(&h).await.expect("run_jennifer 행");
    assert_eq!(r.snapshot_json, None);
    assert_eq!(r.note.as_deref(), Some(NOTE_NO_CONNECTION));
    assert_eq!(r.ended_ms, Some(r.started_ms));
    assert_eq!(samples(&h).await, 0);
    assert_eq!(h.fake.total_requests(), 0);
}

#[tokio::test]
async fn pending_run_is_not_polled() {
    let h = setup(true).await;
    let handle = start(&h, selected(h.conn_id, &[DOMAIN_A]));
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(h.fake.total_requests(), 0);
    runs::mark_failed_if_active(&h.db, &h.run_id, "x")
        .await
        .unwrap();
    join(handle).await;
    assert_eq!(h.fake.total_requests(), 0);
}

#[tokio::test]
async fn running_run_is_polled_each_interval() {
    let h = setup(true).await;
    set_running(&h).await;
    let handle = start(&h, selected(h.conn_id, &[DOMAIN_A]));
    wait_until!("표본 3개", samples(&h).await >= 3);
    let rows = sample_rows(&h).await;
    for (i, r) in rows.iter().take(3).enumerate() {
        assert_eq!(r.seq, i as i64);
        assert_eq!(r.domain_id, DOMAIN_A);
        assert_eq!(r.ok, 1);
        assert_eq!(r.error_kind, None);
        assert_eq!(
            r.http_status,
            Some(200),
            "성공 행은 받은 상태 코드를 남긴다"
        );
        let body = gunzip(r.body_gz.as_deref().expect("body_gz")).unwrap();
        assert_eq!(body, INSTANCE_BODY.as_bytes());
    }
    for w in rows.windows(2).take(2) {
        assert!(
            w[1].sent_ms - w[0].sent_ms >= 50,
            "차례 간격이 너무 짧다: {} → {}",
            w[0].sent_ms,
            w[1].sent_ms
        );
    }
    finish(&h, handle).await;
    let r = jrow(&h).await.unwrap();
    assert_eq!(r.note, None);
}

#[tokio::test]
async fn selected_two_domains_same_seq() {
    let h = setup(true).await;
    set_running(&h).await;
    let handle = start(&h, selected(h.conn_id, &[DOMAIN_A, 10001]));
    wait_until!(
        "seq 0의 두 도메인",
        sample_rows(&h).await.iter().filter(|r| r.seq == 0).count() == 2
    );
    let ids: HashSet<i64> = sample_rows(&h)
        .await
        .iter()
        .filter(|r| r.seq == 0)
        .map(|r| r.domain_id)
        .collect();
    assert_eq!(ids, HashSet::from([DOMAIN_A, 10001]));
    finish(&h, handle).await;
}

#[tokio::test]
async fn snapshot_written_at_start() {
    let h = setup(true).await;
    js::upsert_connection(&h.db, &h.url, None, Some(8), 5, 2)
        .await
        .unwrap()
        .unwrap();
    let mut b = Baselines::new();
    b.insert(
        DOMAIN_A,
        Baseline {
            mem_request_mb: Some(2048),
            ..Default::default()
        },
    );
    js::patch_baselines(&h.db, &b, 3)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    for workers_local in [true, false] {
        let run_id = insert_run(&h.db, &h.scenario_id).await;
        let handle = start_run(
            &h,
            &run_id,
            selected(h.conn_id, &[DOMAIN_A]),
            workers_local,
            Duration::from_secs(5),
            timing(),
        );
        wait_until!(
            "run_jennifer 행",
            js::get_run(&h.db, &run_id).await.unwrap().is_some()
        );
        let r = js::get_run(&h.db, &run_id).await.unwrap().unwrap();
        let expected = format!(
            r#"{{"connection_id":1,"connection_name":"Jennifer","poll_seconds":5,"node_cores":8,"mode":"selected","domain_ids":[10000],"baselines":{{"10000":{{"mem_request_mb":2048}}}},"workers_local":{workers_local}}}"#
        );
        assert_eq!(r.snapshot_json.as_deref(), Some(expected.as_str()));
        assert_eq!(r.note, None);
        runs::mark_failed_if_active(&h.db, &run_id, "x")
            .await
            .unwrap();
        join(handle).await;
    }
}

#[tokio::test]
async fn all_mode_snapshot_has_empty_domain_ids() {
    let h = setup(true).await;
    let handle = start(&h, all(h.conn_id));
    wait_until!("run_jennifer 행", jrow(&h).await.is_some());
    assert_eq!(
        jrow(&h).await.unwrap().snapshot_json.as_deref(),
        Some(
            r#"{"connection_id":1,"connection_name":"Jennifer","poll_seconds":5,"node_cores":null,"mode":"all","domain_ids":[],"baselines":{},"workers_local":true}"#
        )
    );
    runs::mark_failed_if_active(&h.db, &h.run_id, "x")
        .await
        .unwrap();
    join(handle).await;
}

#[tokio::test]
async fn snapshot_not_changed_by_later_edit() {
    let h = setup(true).await;
    set_running(&h).await;
    let handle = start(&h, selected(h.conn_id, &[DOMAIN_A]));
    wait_until!("표본 1개", samples(&h).await >= 1);
    let before = jrow(&h).await.unwrap().snapshot_json;
    js::upsert_connection(&h.db, &h.url, None, Some(16), 30, 9)
        .await
        .unwrap()
        .unwrap();
    let mut b = Baselines::new();
    b.insert(
        DOMAIN_A,
        Baseline {
            cpu_limit_m: Some(2000),
            ..Default::default()
        },
    );
    js::patch_baselines(&h.db, &b, 10)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let n = samples(&h).await;
    wait_until!("고친 뒤 표본 2개 더", samples(&h).await >= n + 2);
    assert_eq!(jrow(&h).await.unwrap().snapshot_json, before);
    finish(&h, handle).await;
    assert_eq!(jrow(&h).await.unwrap().snapshot_json, before);
}

#[tokio::test]
async fn domains_json_written_when_list_arrives() {
    let h = setup(true).await;
    *h.fake.list_failures_left.lock().unwrap() = 2;
    set_running(&h).await;
    let handle = start(&h, selected(h.conn_id, &[DOMAIN_A, 10001]));
    wait_until!(
        "domains_json",
        jrow(&h).await.is_some_and(|r| r.domains_json.is_some())
    );
    assert_eq!(
        jrow(&h).await.unwrap().domains_json.as_deref(),
        Some(r#"[{"domain_id":10000,"name":"테스트서비스A"},{"domain_id":10001,"name":null}]"#)
    );
    let lists = h.fake.requests(DOMAIN_PATH);
    assert_eq!(lists.len(), 3, "실패 2번 뒤 세 번째에 받는다");
    let before_list = h
        .fake
        .requests(INSTANCE_PATH)
        .iter()
        .filter(|r| r.at < lists[2].at)
        .count();
    assert!(
        before_list >= 2,
        "목록을 받기 전에도 수집한다: {before_list}"
    );
    finish(&h, handle).await;
    assert_eq!(h.fake.requests(DOMAIN_PATH).len(), 3);
}

#[tokio::test]
async fn all_mode_waits_for_list() {
    let h = setup(true).await;
    *h.fake.list_failures_left.lock().unwrap() = u32::MAX;
    set_running(&h).await;
    let handle = start(&h, all(h.conn_id));
    wait_until!("목록 요청 3번", h.fake.requests(DOMAIN_PATH).len() >= 3);
    assert_eq!(samples(&h).await, 0);
    assert!(h.fake.requests(INSTANCE_PATH).is_empty());
    finish(&h, handle).await;
    let r = jrow(&h).await.unwrap();
    assert_eq!(r.note.as_deref(), Some(NOTE_NO_DOMAIN_LIST));
    assert!(r.ended_ms.is_some());
    assert_eq!(r.domains_json, None);
}

#[tokio::test]
async fn all_mode_never_running_is_never_polled() {
    let h = setup(true).await;
    let handle = start(&h, all(h.conn_id));
    wait_until!("run_jennifer 행", jrow(&h).await.is_some());
    runs::mark_failed_if_active(&h.db, &h.run_id, "x")
        .await
        .unwrap();
    join(handle).await;
    let r = jrow(&h).await.unwrap();
    assert_eq!(r.note.as_deref(), Some(NOTE_NEVER_POLLED));
    assert!(r.ended_ms.is_some());
    assert_eq!(h.fake.total_requests(), 0, "목록 요청도 없다");
}

#[tokio::test]
async fn all_mode_collects_every_domain() {
    let h = setup(true).await;
    {
        let mut d = h.fake.domains.lock().unwrap();
        d.push((10001, "테스트서비스B".into()));
        d.push((10002, "테스트서비스C".into()));
    }
    set_running(&h).await;
    let handle = start(&h, all(h.conn_id));
    wait_until!(
        "도메인 3개 표본",
        sample_rows(&h)
            .await
            .iter()
            .map(|r| r.domain_id)
            .collect::<HashSet<_>>()
            .len()
            == 3
    );
    let ids: HashSet<i64> = sample_rows(&h).await.iter().map(|r| r.domain_id).collect();
    assert_eq!(ids, HashSet::from([DOMAIN_A, 10001, 10002]));
    let asked: HashSet<i64> = h
        .fake
        .requests(INSTANCE_PATH)
        .iter()
        .filter_map(|r| r.domain_id)
        .collect();
    assert_eq!(asked, ids, "목록의 도메인만 불렀다");
    finish(&h, handle).await;
    assert_eq!(
        jrow(&h).await.unwrap().domains_json.as_deref(),
        Some(
            r#"[{"domain_id":10000,"name":"테스트서비스A"},{"domain_id":10001,"name":"테스트서비스B"},{"domain_id":10002,"name":"테스트서비스C"}]"#
        )
    );
    assert_eq!(jrow(&h).await.unwrap().note, None);
}

/// 목록에 도메인 `n`개(10000부터)를 둔다. `dup`이면 둘째 자리에 첫 도메인을 한 번 더 넣는다.
fn set_domain_list(h: &H, n: i64, dup: bool) {
    let mut d = h.fake.domains.lock().unwrap();
    d.clear();
    for i in 0..n {
        d.push((DOMAIN_A + i, format!("테스트서비스{i}")));
        if dup && i == 0 {
            d.push((DOMAIN_A, "테스트서비스0".into()));
        }
    }
}

fn domains_json_ids(r: &js::RunJenniferRow) -> Vec<i64> {
    let v: serde_json::Value = serde_json::from_str(r.domains_json.as_deref().unwrap()).unwrap();
    v.as_array()
        .unwrap()
        .iter()
        .map(|e| e["domain_id"].as_i64().unwrap())
        .collect()
}

#[tokio::test]
async fn all_mode_caps_domains_at_64() {
    let h = setup(true).await;
    set_domain_list(&h, 70, true);
    set_running(&h).await;
    let handle = start(&h, all(h.conn_id));
    wait_until!("둘째 차례까지 수집", {
        let rows = sample_rows(&h).await;
        rows.iter().any(|r| r.seq >= 2)
    });
    finish(&h, handle).await;
    let expected: Vec<i64> = (0..64).map(|i| DOMAIN_A + i).collect();
    let rows = sample_rows(&h).await;
    let sampled: HashSet<i64> = rows.iter().map(|r| r.domain_id).collect();
    assert_eq!(sampled, expected.iter().copied().collect::<HashSet<_>>());
    let mut per_seq: HashMap<i64, usize> = HashMap::new();
    for r in &rows {
        *per_seq.entry(r.seq).or_default() += 1;
    }
    assert!(per_seq.values().all(|&n| n <= 64), "{per_seq:?}");
    let asked: HashSet<i64> = h
        .fake
        .requests(INSTANCE_PATH)
        .iter()
        .filter_map(|r| r.domain_id)
        .collect();
    assert_eq!(asked, sampled, "앞의 64개만 불렀다");
    let r = jrow(&h).await.unwrap();
    assert_eq!(domains_json_ids(&r), expected);
    assert_eq!(r.note.as_deref(), Some(NOTE_DOMAINS_CAPPED));
}

#[tokio::test]
async fn all_mode_exactly_64_domains_has_no_note() {
    let h = setup(true).await;
    set_domain_list(&h, 64, false);
    set_running(&h).await;
    let handle = start(&h, all(h.conn_id));
    wait_until!(
        "도메인 64개 표본",
        sample_rows(&h)
            .await
            .iter()
            .map(|r| r.domain_id)
            .collect::<HashSet<_>>()
            .len()
            == 64
    );
    finish(&h, handle).await;
    let r = jrow(&h).await.unwrap();
    assert_eq!(domains_json_ids(&r).len(), 64);
    assert_eq!(r.note, None);
}

#[tokio::test]
async fn all_mode_capped_then_stop_note_wins() {
    let h = setup(true).await;
    set_domain_list(&h, 70, false);
    set_running(&h).await;
    let handle = start(&h, all(h.conn_id));
    wait_until!(
        "표본",
        jrow(&h).await.is_some_and(|r| r.domains_json.is_some()) && samples(&h).await > 0
    );
    js::delete_connection(&h.db).await.unwrap();
    join(handle).await;
    let r = jrow(&h).await.unwrap();
    assert_eq!(r.note.as_deref(), Some(NOTE_CONNECTION_CHANGED));
}

#[tokio::test]
async fn terminal_then_one_more_poll() {
    let h = setup(true).await;
    let (db, run_id) = (h.db.clone(), h.run_id.clone());
    h.fake.set_hook(
        2,
        hook(move || async move { set_completed(&db, &run_id).await }),
    );
    set_running(&h).await;
    // 둘째 요청(훅·응답·행 쓰기)이 다음 차례 전에 끝나야 마지막 차례가 그 도메인을 건너뛰지 않는다.
    let t = Timing {
        interval: Duration::from_millis(500),
        request_timeout: Duration::from_millis(400),
        ..timing()
    };
    let handle = start_with(
        &h,
        selected(h.conn_id, &[DOMAIN_A]),
        Duration::from_secs(60),
        t,
    );
    wait_until!("ended_ms", ended(&h).await);
    assert_eq!(
        h.fake.instance_requests_after_hook().len(),
        1,
        "끝난 뒤 마지막 한 차례"
    );
    assert_eq!(samples(&h).await, 3);
    let total = h.fake.total_requests();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(
        h.fake.total_requests(),
        total,
        "마지막 차례 뒤에는 요청이 없다"
    );
    join(handle).await;
    assert_eq!(jrow(&h).await.unwrap().note, None);
}

#[tokio::test]
async fn never_polled_note() {
    let h = setup(true).await;
    let handle = start(&h, selected(h.conn_id, &[DOMAIN_A]));
    wait_until!("run_jennifer 행", jrow(&h).await.is_some());
    runs::mark_failed_if_active(&h.db, &h.run_id, "x")
        .await
        .unwrap();
    join(handle).await;
    let r = jrow(&h).await.unwrap();
    assert_eq!(samples(&h).await, 0);
    assert_eq!(r.note.as_deref(), Some(NOTE_NEVER_POLLED));
    assert!(r.ended_ms.is_some());
    assert_eq!(h.fake.total_requests(), 0);
}

#[tokio::test]
async fn failure_rows_recorded() {
    let h = setup(true).await;
    h.fake.instance_status.store(500, Ordering::SeqCst);
    set_running(&h).await;
    let handle = start(&h, selected(h.conn_id, &[DOMAIN_A]));
    wait_until!("표본 1개", samples(&h).await >= 1);
    let r = &sample_rows(&h).await[0];
    assert_eq!(r.ok, 0);
    assert_eq!(r.error_kind.as_deref(), Some("http_status"));
    assert_eq!(r.http_status, Some(500));
    assert_eq!(r.body_gz, None);
    finish(&h, handle).await;
}

#[tokio::test]
async fn timeout_rows_recorded() {
    let h = setup(true).await;
    h.fake.instance_delay_ms.store(200, Ordering::SeqCst);
    set_running(&h).await;
    let handle = start(&h, selected(h.conn_id, &[DOMAIN_A]));
    wait_until!("표본 1개", samples(&h).await >= 1);
    let r = &sample_rows(&h).await[0];
    assert_eq!(r.ok, 0);
    assert_eq!(r.error_kind.as_deref(), Some("timeout"));
    assert_eq!(r.http_status, None);
    assert_eq!(r.body_gz, None);
    finish(&h, handle).await;
}

#[tokio::test]
async fn skip_when_previous_in_flight() {
    let h = setup(true).await;
    h.fake.instance_delay_ms.store(250, Ordering::SeqCst);
    set_running(&h).await;
    let t = Timing {
        request_timeout: Duration::from_millis(300),
        ..timing()
    };
    let handle = start_with(
        &h,
        selected(h.conn_id, &[DOMAIN_A]),
        Duration::from_secs(5),
        t,
    );
    wait_until!("표본 2개", samples(&h).await >= 2);
    assert_eq!(h.fake.max_in_flight(DOMAIN_A), 1, "한 도메인에 동시 요청");
    assert!(jrow(&h).await.unwrap().skipped >= 1);
    finish(&h, handle).await;
    assert_eq!(h.fake.max_in_flight(DOMAIN_A), 1, "한 도메인에 동시 요청");
}

#[tokio::test]
async fn ended_after_in_flight_rows_written() {
    let h = setup(true).await;
    h.fake.instance_delay_ms.store(150, Ordering::SeqCst);
    set_running(&h).await;
    let t = Timing {
        request_timeout: Duration::from_millis(300),
        ..timing()
    };
    let handle = start_with(
        &h,
        selected(h.conn_id, &[DOMAIN_A]),
        Duration::from_secs(5),
        t,
    );
    wait_until!("표본 1개", samples(&h).await >= 1);
    set_completed(&h.db, &h.run_id).await;
    wait_until!("ended_ms", ended(&h).await);
    let at_end = samples(&h).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(samples(&h).await, at_end, "ended_ms 뒤에 표본이 더 쓰였다");
    assert_eq!(h.fake.requests(INSTANCE_PATH).len() as i64, at_end);
    join(handle).await;
}

#[tokio::test]
async fn connection_deleted_midrun_stops() {
    let h = setup(true).await;
    let db = h.db.clone();
    h.fake.set_hook(
        2,
        hook(move || async move { js::delete_connection(&db).await.unwrap() }),
    );
    set_running(&h).await;
    let handle = start(&h, selected(h.conn_id, &[DOMAIN_A]));
    wait_until!("ended_ms", ended(&h).await);
    join(handle).await;
    assert_eq!(
        jrow(&h).await.unwrap().note.as_deref(),
        Some(NOTE_CONNECTION_CHANGED)
    );
    assert!(h.fake.instance_requests_after_hook().is_empty());
}

#[tokio::test]
async fn base_url_changed_midrun_stops() {
    let h = setup(true).await;
    let other = Arc::new(FakeState::default());
    let other_url = start_fake(other.clone()).await;
    let db = h.db.clone();
    h.fake.set_hook(
        2,
        hook(move || async move {
            js::upsert_connection(&db, &other_url, Some(TOKEN), None, 5, 9)
                .await
                .unwrap()
                .unwrap();
        }),
    );
    set_running(&h).await;
    let handle = start(&h, selected(h.conn_id, &[DOMAIN_A]));
    wait_until!("ended_ms", ended(&h).await);
    join(handle).await;
    assert_eq!(
        jrow(&h).await.unwrap().note.as_deref(),
        Some(NOTE_CONNECTION_CHANGED)
    );
    assert_eq!(other.total_requests(), 0);
    assert!(h.fake.instance_requests_after_hook().is_empty());
}

#[tokio::test]
async fn token_changed_midrun_continues() {
    let h = setup(true).await;
    let (db, url) = (h.db.clone(), h.url.clone());
    h.fake.set_hook(
        2,
        hook(move || async move {
            js::upsert_connection(&db, &url, Some(TOKEN_2), None, 5, 9)
                .await
                .unwrap()
                .unwrap();
        }),
    );
    set_running(&h).await;
    let handle = start(&h, selected(h.conn_id, &[DOMAIN_A]));
    wait_until!(
        "새 토큰으로 요청 2번",
        h.fake.hook_done_at().is_some() && h.fake.instance_requests_after_hook().len() >= 2
    );
    let first = &h.fake.requests(INSTANCE_PATH)[0];
    assert_eq!(first.auth.as_deref(), Some("Bearer tok-test-1"));
    for r in h.fake.instance_requests_after_hook() {
        assert_eq!(r.auth.as_deref(), Some("Bearer tok-test-2"));
    }
    assert!(!ended(&h).await);
    finish(&h, handle).await;
    assert_eq!(jrow(&h).await.unwrap().note, None);
}

#[tokio::test]
async fn lifetime_cap_stops() {
    let h = setup(true).await;
    set_running(&h).await;
    let handle = start_with(
        &h,
        selected(h.conn_id, &[DOMAIN_A]),
        Duration::from_millis(300),
        timing(),
    );
    wait_until!("ended_ms", ended(&h).await);
    join(handle).await;
    let r = jrow(&h).await.unwrap();
    assert_eq!(r.note.as_deref(), Some(NOTE_LIFETIME_CAP));
    assert!(r.ended_ms.unwrap() - r.started_ms >= 300);
    assert_eq!(
        runs::get(&h.db, &h.run_id).await.unwrap().unwrap().status,
        RunStatus::Running
    );
}

#[tokio::test]
async fn status_read_failure_stops() {
    let h = setup(true).await;
    set_running(&h).await;
    let handle = start_with(
        &h,
        selected(h.conn_id, &[DOMAIN_A]),
        Duration::from_secs(60),
        timing(),
    );
    wait_until!("표본 1개", samples(&h).await >= 1);
    h.db.close().await;
    tokio::time::timeout(Duration::from_secs(1), handle)
        .await
        .expect("DB를 닫은 뒤 1초 안에 수집 작업이 끝나야 한다")
        .unwrap();
}

#[tokio::test]
async fn status_read_failure_writes_note() {
    let h = setup(true).await;
    let db = h.db.clone();
    h.fake.set_hook(
        2,
        hook(move || async move {
            sqlx::query("ALTER TABLE runs RENAME TO runs_x")
                .execute(&db)
                .await
                .unwrap();
        }),
    );
    set_running(&h).await;
    let handle = start_with(
        &h,
        selected(h.conn_id, &[DOMAIN_A]),
        Duration::from_secs(60),
        timing(),
    );
    wait_until!("ended_ms", ended(&h).await);
    join(handle).await;
    let r = jrow(&h).await.unwrap();
    assert_eq!(r.note.as_deref(), Some(NOTE_STATUS_READ_FAILED));
    assert!(r.ended_ms.is_some());
    assert!(
        h.fake.instance_requests_after_hook().is_empty(),
        "상태를 못 읽은 뒤에는 Jennifer를 부르지 않는다"
    );
    assert_eq!(samples(&h).await, 2, "진행 중이던 요청의 행은 쓴다");
}

#[tokio::test]
async fn corrupt_baselines_midrun_keeps_polling() {
    let h = setup(true).await;
    set_running(&h).await;
    let handle = start(&h, selected(h.conn_id, &[DOMAIN_A]));
    wait_until!("표본 1개", samples(&h).await >= 1);
    sqlx::query("UPDATE jennifer_connections SET baselines_json = 'not json'")
        .execute(&h.db)
        .await
        .unwrap();
    let n = samples(&h).await;
    wait_until!("기준선이 깨진 뒤 표본 2개 더", samples(&h).await >= n + 2);
    finish(&h, handle).await;
    assert_eq!(jrow(&h).await.unwrap().note, None);
}

#[tokio::test]
async fn run_row_missing_at_start_leaves_no_record() {
    for register in [true, false] {
        let h = setup(register).await;
        let id = if register { h.conn_id } else { 1 };
        let missing = "01JMISSINGRUN0000000000000";
        join(start_run(
            &h,
            missing,
            selected(id, &[DOMAIN_A]),
            true,
            Duration::from_secs(60),
            timing(),
        ))
        .await;
        assert!(
            js::get_run(&h.db, missing).await.unwrap().is_none(),
            "register={register}: run 행이 없으면 run_jennifer 행을 남기지 않는다"
        );
        assert_eq!(js::count_samples(&h.db, missing).await.unwrap(), 0);
        assert_eq!(h.fake.total_requests(), 0);
    }
}

#[tokio::test]
async fn run_row_deleted_midrun_removes_record() {
    let h = setup(true).await;
    let (db, run_id) = (h.db.clone(), h.run_id.clone());
    h.fake.set_hook(
        2,
        hook(move || async move {
            sqlx::query("DELETE FROM runs WHERE id = ?")
                .bind(&run_id)
                .execute(&db)
                .await
                .unwrap();
        }),
    );
    set_running(&h).await;
    let handle = start(&h, selected(h.conn_id, &[DOMAIN_A]));
    wait_until!("hook", h.fake.hook_done_at().is_some());
    join(handle).await;
    assert!(h.fake.instance_requests_after_hook().is_empty());
    assert!(jrow(&h).await.is_none(), "run_jennifer 행도 치운다");
    assert_eq!(samples(&h).await, 0);
}

#[tokio::test]
async fn run_row_gone_stops_without_final_poll() {
    let h = setup(true).await;
    h.fake.instance_delay_ms.store(30, Ordering::SeqCst);
    let (db, run_id, scenario_id) = (h.db.clone(), h.run_id.clone(), h.scenario_id.clone());
    h.fake.set_hook(
        2,
        hook(move || async move {
            set_completed(&db, &run_id).await;
            assert_eq!(
                scenarios::delete_cascade(&db, &scenario_id).await.unwrap(),
                scenarios::DeleteOutcome::Deleted
            );
        }),
    );
    set_running(&h).await;
    let handle = start(&h, selected(h.conn_id, &[DOMAIN_A]));
    wait_until!("hook", h.fake.hook_done_at().is_some());
    join(handle).await;
    assert!(h.fake.instance_requests_after_hook().is_empty());
    assert!(jrow(&h).await.is_none());
    assert_eq!(
        samples(&h).await,
        0,
        "지운 뒤 끝난 요청의 표본이 남지 않는다"
    );
}

#[tokio::test]
async fn sample_insert_failure_continues() {
    let h = setup(true).await;
    set_running(&h).await;
    let handle = start(&h, selected(h.conn_id, &[DOMAIN_A]));
    wait_until!("표본 1개", samples(&h).await >= 1);
    sqlx::query("DROP TABLE run_jennifer_samples")
        .execute(&h.db)
        .await
        .unwrap();
    let n = h.fake.requests(INSTANCE_PATH).len();
    wait_until!(
        "표 지운 뒤 요청 2번",
        h.fake.requests(INSTANCE_PATH).len() >= n + 2
    );
    assert!(!handle.is_finished());
    set_completed(&h.db, &h.run_id).await;
    wait_until!("ended_ms", ended(&h).await);
    join(handle).await;
}

#[tokio::test]
async fn slow_domain_list_does_not_block_polling() {
    let h = setup(true).await;
    let gate = Arc::new(tokio::sync::Notify::new());
    *h.fake.list_gate.lock().unwrap() = Some(gate.clone());
    set_running(&h).await;
    let t = Timing {
        domain_list_timeout: Duration::from_secs(30),
        ..timing()
    };
    let handle = start_with(
        &h,
        selected(h.conn_id, &[DOMAIN_A]),
        Duration::from_secs(60),
        t,
    );
    wait_until!("표본 3개", samples(&h).await >= 3);
    assert_eq!(
        jrow(&h).await.unwrap().domains_json,
        None,
        "목록 요청이 응답하지 않는 동안 표본 3개"
    );
    wait_until!("목록 요청", !h.fake.requests(DOMAIN_PATH).is_empty());
    assert_eq!(h.fake.requests(DOMAIN_PATH).len(), 1);
    assert_eq!(jrow(&h).await.unwrap().domains_json, None);
    gate.notify_one();
    finish(&h, handle).await;
    assert!(jrow(&h).await.unwrap().domains_json.is_some());
}

#[tokio::test]
async fn run_status_untouched_by_failures() {
    let h = setup(true).await;
    h.fake.instance_status.store(503, Ordering::SeqCst);
    *h.fake.list_failures_left.lock().unwrap() = u32::MAX;
    runs::set_status(&h.db, &h.run_id, RunStatus::Running, Some(1000), None)
        .await
        .unwrap();
    let handle = start(&h, selected(h.conn_id, &[DOMAIN_A]));
    wait_until!("표본 3개", samples(&h).await >= 3);
    let r = runs::get(&h.db, &h.run_id).await.unwrap().unwrap();
    assert_eq!(r.status, RunStatus::Running);
    assert_eq!(r.message, None);
    assert_eq!(r.started_at, Some(1000));
    runs::set_status(&h.db, &h.run_id, RunStatus::Completed, None, Some(2000))
        .await
        .unwrap();
    join(handle).await;
    let r = runs::get(&h.db, &h.run_id).await.unwrap().unwrap();
    assert_eq!(r.status, RunStatus::Completed);
    assert_eq!(r.message, None);
    assert_eq!((r.started_at, r.ended_at), (Some(1000), Some(2000)));
    assert!(r.verdict.is_none());
}

#[tokio::test]
async fn rows_never_contain_token() {
    let h = setup(true).await;
    h.fake
        .instance_statuses
        .lock()
        .unwrap()
        .extend([500, 200, 503]);
    let db = h.db.clone();
    h.fake.set_hook(
        5,
        hook(move || async move { js::delete_connection(&db).await.unwrap() }),
    );
    set_running(&h).await;
    let handle = start(&h, selected(h.conn_id, &[DOMAIN_A]));
    wait_until!("ended_ms", ended(&h).await);
    join(handle).await;
    let r = jrow(&h).await.unwrap();
    assert!(r.note.is_some() && r.domains_json.is_some() && r.snapshot_json.is_some());
    let kinds: HashSet<Option<String>> = sample_rows(&h)
        .await
        .into_iter()
        .map(|r| r.error_kind)
        .collect();
    assert!(kinds.contains(&None) && kinds.contains(&Some("http_status".into())));

    let host = h.url.trim_start_matches("http://").to_string();
    let mut texts: Vec<String> =
        sqlx::query("SELECT run_id, snapshot_json, domains_json, note FROM run_jennifer")
            .fetch_all(&h.db)
            .await
            .unwrap()
            .into_iter()
            .flat_map(|r| {
                ["run_id", "snapshot_json", "domains_json", "note"]
                    .map(|c| r.get::<Option<String>, _>(c).unwrap_or_default())
            })
            .collect();
    texts.extend(
        sqlx::query("SELECT run_id, error_kind FROM run_jennifer_samples")
            .fetch_all(&h.db)
            .await
            .unwrap()
            .into_iter()
            .flat_map(|r| {
                ["run_id", "error_kind"].map(|c| r.get::<Option<String>, _>(c).unwrap_or_default())
            }),
    );
    assert!(texts.len() > 4);
    for t in texts {
        assert!(!t.contains(TOKEN), "토큰이 기록에 있다: {t}");
        assert!(!t.contains(&host), "주소가 기록에 있다: {t}");
        assert!(!t.contains("127.0.0.1"), "주소가 기록에 있다: {t}");
    }
    assert_eq!(r.note.as_deref(), Some(NOTE_CONNECTION_CHANGED));
}
