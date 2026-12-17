//! 준비를 먼저 실행하고 그 결과로 부하를 시작하는 run — REST와 진짜 gRPC 스트림으로 본다
//! (setup-share A). 손 부하기는 `mod common`.
mod common;

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use common::{Caps, Env, HandWorker, Mode, boot, get_json, poll, wait_pool, wait_status};
use handicap_controller::store::datasets;
use handicap_proto::v1 as pb;
use reqwest::StatusCode;
use serde_json::{Value, json};
use sqlx::Sqlite;
use sqlx::pool::PoolConnection;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

/// 로그인 응답기. 계정마다 토큰이 다르다(`tok-<username>`).
struct Login {
    server: MockServer,
    hits: Arc<AtomicUsize>,
}

impl Login {
    async fn start(delay: Duration, status: u16) -> Login {
        let server = MockServer::start().await;
        let hits = Arc::new(AtomicUsize::new(0));
        let counted = hits.clone();
        Mock::given(method("POST"))
            .and(path("/login"))
            .respond_with(move |req: &Request| {
                counted.fetch_add(1, Ordering::SeqCst);
                let body: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
                let user = body["username"].as_str().unwrap_or("").to_string();
                ResponseTemplate::new(status)
                    .set_body_json(json!({ "token": format!("tok-{user}") }))
                    .set_delay(delay)
            })
            .mount(&server)
            .await;
        Login { server, hits }
    }

    fn hits(&self) -> usize {
        self.hits.load(Ordering::SeqCst)
    }

    async fn wait_first_hit(&self) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while self.hits() == 0 {
            assert!(Instant::now() < deadline, "no login within 10s");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }
}

async fn create_login_scenario(env: &Env, login: &Login) -> String {
    let base = login.server.uri();
    let yaml = format!(
        r#"version: 1
name: shared
setup:
  steps:
    - {{ id: "01HX0000000000000000000001", name: login, type: http, request: {{ method: POST, url: "{base}/login", body: {{ json: {{ username: "{{{{username}}}}" }} }} }}, assert: [{{ status: 200 }}], extract: [{{ var: token, from: body, path: "$.token" }}] }}
steps:
  - {{ id: "01HX0000000000000000000002", name: me, type: http, request: {{ method: GET, url: "{base}/me", headers: {{ Authorization: "Bearer {{{{token}}}}", X-Acct: "{{{{account_no}}}}" }} }}, assert: [] }}
"#
    );
    let v: Value = env
        .http
        .post(format!("{}/api/scenarios", env.rest_base))
        .json(&json!({ "yaml": yaml }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    v["id"].as_str().expect("scenario id").to_string()
}

/// 계정 `n`행: i번째 행은 `u<i>` / `acct-<i>`.
async fn accounts(env: &Env, n: usize) -> String {
    let rows: Vec<Vec<String>> = (0..n)
        .map(|i| vec![format!("u{i}"), format!("acct-{i}")])
        .collect();
    datasets::insert(
        &env.db,
        "accounts",
        &["username".to_string(), "account_no".to_string()],
        &rows,
        0,
    )
    .await
    .unwrap()
}

/// `per_row` run의 프로필: 계정 두 열을 `unique`로 연결하고 `extra`를 덮는다.
fn per_row(dataset: &str, extra: Value) -> Value {
    let col = |v: &str| json!({ "kind": "column", "var": v, "column": v });
    let mut p = json!({
        "duration_seconds": 60,
        "setup_share": "per_row",
        "data_bindings": [{
            "dataset_id": dataset,
            "policy": "unique",
            "mappings": [col("username"), col("account_no")],
        }],
    });
    for (k, v) in extra.as_object().unwrap() {
        p[k] = v.clone();
    }
    p
}

async fn post_run(env: &Env, sid: &str, profile: &Value, force: bool) -> (StatusCode, Value) {
    let q = if force { "?force=true" } else { "" };
    let resp = env
        .http
        .post(format!("{}/api/runs{q}", env.rest_base))
        .json(&json!({ "scenario_id": sid, "profile": profile, "env": {} }))
        .send()
        .await
        .unwrap();
    (resp.status(), resp.json().await.unwrap())
}

async fn start_run(env: &Env, sid: &str, profile: &Value, force: bool) -> String {
    let (st, body) = post_run(env, sid, profile, force).await;
    assert_eq!(st, StatusCode::CREATED, "{body}");
    assert_eq!(body["status"], "pending");
    body["id"].as_str().unwrap().to_string()
}

async fn pool_worker(env: &Env, id: &str) -> HandWorker {
    HandWorker::connect(env, id, "", "h", Caps::CURRENT, true).await
}

/// 풀의 부하기 이름 → 묶인 run.
async fn assigned(env: &Env) -> HashMap<String, Option<String>> {
    env.coord
        .pool_snapshot(tokio::time::Instant::now())
        .await
        .into_iter()
        .map(|w| (w.worker_id, w.assigned_run))
        .collect()
}

fn assert_no_assignment(w: &mut HandWorker) {
    assert!(
        w.assignments.try_recv().is_err(),
        "{} got an assignment",
        w.worker_id
    );
}

async fn next_bundle(w: &mut HandWorker) -> pb::SetupBundle {
    tokio::time::timeout(Duration::from_secs(5), w.bundles.recv())
        .await
        .expect("no bundle within 5s")
        .expect("stream closed")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preparing_run_shows_progress() {
    let env = boot(Mode::Pool).await;
    let login = Login::start(Duration::from_secs(2), 200).await;
    let sid = create_login_scenario(&env, &login).await;
    let ds = accounts(&env, 5).await;
    let mut w = pool_worker(&env, "w1").await;
    wait_pool(&env, 1).await;

    let run = start_run(&env, &sid, &per_row(&ds, json!({ "vus": 10 })), false).await;
    let v = get_json(&env, &format!("/api/runs/{run}")).await;
    assert_eq!(v["status"], "pending");
    assert_eq!(
        v["setup_live"],
        json!({ "ok": 0, "failed": 0, "interrupted": 0, "total": 5 })
    );

    w.next_assignment().await;
    wait_status(&env, &run, "running").await;
    let v = get_json(&env, &format!("/api/runs/{run}")).await;
    assert_eq!(
        v["setup_live"],
        json!({ "ok": 5, "failed": 0, "interrupted": 0 }),
        "running에는 total 키가 없다"
    );
    assert_eq!(login.hits(), 5);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_workers_get_matching_rows() {
    let env = boot(Mode::Pool).await;
    let login = Login::start(Duration::ZERO, 200).await;
    let sid = create_login_scenario(&env, &login).await;
    let ds = accounts(&env, 5).await;
    let mut workers = [pool_worker(&env, "w1").await, pool_worker(&env, "w2").await];
    wait_pool(&env, 2).await;

    let profile = per_row(&ds, json!({ "target_rps": 20, "max_in_flight": 20 }));
    start_run(&env, &sid, &profile, false).await;
    for w in &mut workers {
        let a = w.next_assignment().await;
        assert_eq!(a.setup_bundle_count, 5);
        assert!(a.data_bindings.is_empty(), "계정 바인딩은 보내지 않는다");
        let mut accounts = Vec::new();
        for _ in 0..5 {
            let b = next_bundle(w).await;
            let n = b.values["token"].strip_prefix("tok-u").expect("token");
            assert_eq!(b.values["account_no"], format!("acct-{n}"));
            assert!(
                !b.values.contains_key("username"),
                "본 스텝이 쓰지 않는 값은 보내지 않는다"
            );
            accounts.push(n.to_string());
        }
        accounts.sort();
        assert_eq!(accounts, ["0", "1", "2", "3", "4"]);
    }
    assert_eq!(login.hits(), 5);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn worker_leaving_during_setup_stops_the_run() {
    let env = boot(Mode::Pool).await;
    let login = Login::start(Duration::from_millis(500), 200).await;
    let sid = create_login_scenario(&env, &login).await;
    let ds = accounts(&env, 100).await;
    let mut stays = pool_worker(&env, "w-stays").await;
    let leaves = pool_worker(&env, "w-leaves").await;
    wait_pool(&env, 2).await;

    // 용량(10 + 10)보다 큰 100 VU라 force로 만든다 — 행 100개를 10개씩 준비하면 5초가 걸린다.
    let run = start_run(&env, &sid, &per_row(&ds, json!({ "vus": 100 })), true).await;
    login.wait_first_hit().await;
    drop(leaves);
    wait_status(&env, &run, "failed").await;
    let v = get_json(&env, &format!("/api/runs/{run}")).await;
    assert_eq!(
        v["message"],
        "준비하는 동안 부하기 w-leaves이(가) 빠져 부하를 시작하지 않았습니다"
    );
    assert_eq!(assigned(&env).await.get("w-stays"), Some(&None));
    assert_no_assignment(&mut stays);
    assert!(login.hits() < 100, "{}", login.hits());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn reregistered_worker_is_not_assigned_on_old_channel() {
    let env = boot(Mode::Pool).await;
    let login = Login::start(Duration::from_secs(2), 200).await;
    let sid = create_login_scenario(&env, &login).await;
    let ds = accounts(&env, 5).await;
    let mut w1 = pool_worker(&env, "w1").await;
    let mut w2_old = pool_worker(&env, "w2").await;
    wait_pool(&env, 2).await;

    let run = start_run(&env, &sid, &per_row(&ds, json!({ "vus": 20 })), false).await;
    login.wait_first_hit().await;
    assert_eq!(assigned(&env).await["w2"], Some(run.clone()));
    // 옛 스트림을 열어 둔 채 같은 이름으로 다시 등록한다.
    let mut w2_new = pool_worker(&env, "w2").await;
    poll(Duration::from_secs(5), || async {
        assigned(&env).await["w2"].is_none().then_some(())
    })
    .await;
    let v = get_json(&env, &format!("/api/runs/{run}")).await;
    assert_eq!(v["status"], "pending", "다시 등록한 때 아직 준비 중이다");

    wait_status(&env, &run, "failed").await;
    let v = get_json(&env, &format!("/api/runs/{run}")).await;
    assert_eq!(
        v["message"],
        "준비하는 동안 부하기 w2이(가) 빠져 부하를 시작하지 않았습니다"
    );
    assert_eq!(login.hits(), 5, "닫히지 않은 채널은 준비를 멈추지 않는다");
    let now = assigned(&env).await;
    assert_eq!((&now["w1"], &now["w2"]), (&None, &None));
    for w in [&mut w1, &mut w2_old, &mut w2_new] {
        assert_no_assignment(w);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn old_worker_in_pool_is_rejected_before_setup() {
    let env = boot(Mode::Pool).await;
    let login = Login::start(Duration::ZERO, 200).await;
    let sid = create_login_scenario(&env, &login).await;
    let ds = accounts(&env, 5).await;
    let _new = pool_worker(&env, "w-new").await;
    let old = Caps {
        accepts_setup_bundles: false,
        ..Caps::CURRENT
    };
    let _old = HandWorker::connect(&env, "w-old", "", "h", old, true).await;
    wait_pool(&env, 2).await;

    let want = "부하기 w-old이(가) 옛 버전이라 준비 스텝 결과를 나눠 받을 수 없습니다 — 그 부하기를 새 버전으로 올리거나 준비 스텝을 『슬롯마다(VU마다) 한 번씩』으로 실행하세요";
    for force in [false, true] {
        let (st, body) = post_run(&env, &sid, &per_row(&ds, json!({ "vus": 20 })), force).await;
        assert_eq!(st, StatusCode::BAD_REQUEST, "force={force}: {body}");
        assert_eq!(body["error"], want);
        assert!(assigned(&env).await.values().all(Option::is_none));
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(login.hits(), 0);

    // 키가 없는 run은 옛 부하기로도 그대로 시작한다.
    let mut plain = per_row(&ds, json!({ "vus": 20 }));
    plain.as_object_mut().unwrap().remove("setup_share");
    start_run(&env, &sid, &plain, false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn second_run_while_preparing_does_not_steal_workers() {
    let env = boot(Mode::Pool).await;
    let login = Login::start(Duration::from_secs(1), 200).await;
    let sid = create_login_scenario(&env, &login).await;
    let ds = accounts(&env, 5).await;
    let mut workers = [pool_worker(&env, "w1").await, pool_worker(&env, "w2").await];
    wait_pool(&env, 2).await;

    let profile = per_row(&ds, json!({ "vus": 20 }));
    let first = start_run(&env, &sid, &profile, false).await;
    let (st, body) = post_run(&env, &sid, &profile, false).await;
    assert_eq!(st, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(
        body["error"],
        "연결된 LAN 워커가 없습니다 — 워커를 1대 이상 띄우세요"
    );
    for w in &mut workers {
        assert_eq!(w.next_assignment().await.run_id, first);
    }
    wait_status(&env, &first, "running").await;
    assert_eq!(login.hits(), 5);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn abort_during_hung_setup_is_prompt() {
    let env = boot(Mode::Pool).await;
    let login = Login::start(Duration::from_secs(3600), 200).await;
    let sid = create_login_scenario(&env, &login).await;
    let ds = accounts(&env, 5).await;
    let mut w = pool_worker(&env, "w1").await;
    wait_pool(&env, 1).await;

    let profile = per_row(&ds, json!({ "vus": 10, "http_timeout_seconds": 600 }));
    let run = start_run(&env, &sid, &profile, false).await;
    login.wait_first_hit().await;
    let started = Instant::now();
    let resp = env
        .http
        .post(format!("{}/api/runs/{run}/abort", env.rest_base))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert!(started.elapsed() < Duration::from_secs(3));
    poll(Duration::from_secs(5), || async {
        assigned(&env).await["w1"].is_none().then_some(())
    })
    .await;
    assert!(started.elapsed() < Duration::from_secs(5));
    let v = get_json(&env, &format!("/api/runs/{run}")).await;
    assert_eq!(v["status"], "aborted");
    assert_eq!(v["message"], "부하를 시작하기 전에 중단했습니다");
    assert!(v.get("setup_live").is_none());
    assert_no_assignment(&mut w);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn dataset_delete_is_refused_while_preparing() {
    let env = boot(Mode::Pool).await;
    let login = Login::start(Duration::from_secs(3600), 200).await;
    let sid = create_login_scenario(&env, &login).await;
    let ds = accounts(&env, 5).await;
    let _w = pool_worker(&env, "w1").await;
    wait_pool(&env, 1).await;

    let run = start_run(&env, &sid, &per_row(&ds, json!({ "vus": 10 })), false).await;
    login.wait_first_hit().await;
    let resp = env
        .http
        .delete(format!("{}/api/datasets/{ds}?force=true", env.rest_base))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CONFLICT);
    let v = get_json(&env, &format!("/api/runs/{run}")).await;
    assert_eq!(v["status"], "pending");
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CutAt {
    /// `runs::insert`가 쓰기 잠금을 기다리는 동안.
    Insert,
    /// 부하기를 예약한 뒤 다음 DB 읽기가 연결을 기다리는 동안.
    AfterReservation,
}

/// 답을 받기 전에 끊을 수 있는 POST 하나.
struct CutRequest(TcpStream);

impl CutRequest {
    async fn post(env: &Env, path: &str, body: &str) -> CutRequest {
        let addr = env.rest_base.strip_prefix("http://").unwrap();
        let mut stream = TcpStream::connect(addr).await.unwrap();
        let head = format!(
            "POST {path} HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
            body.len()
        );
        stream.write_all(head.as_bytes()).await.unwrap();
        stream.write_all(body.as_bytes()).await.unwrap();
        CutRequest(stream)
    }

    /// 보내는 쪽을 닫고 서버가 연결을 버릴 때까지 기다린다. 서버는 연결과 함께 그 요청의 처리도
    /// 버린다. 서버가 끊김을 알아채지 못하면 시간 초과로 실패한다.
    async fn cut(mut self) {
        self.0.shutdown().await.unwrap();
        let mut got = Vec::new();
        // 닫힘은 EOF로도 연결 초기화 오류로도 온다.
        let _ = tokio::time::timeout(Duration::from_secs(3), self.0.read_to_end(&mut got))
            .await
            .expect("서버가 끊김을 알아채지 못했다");
        assert!(got.is_empty(), "끊기 전에 이미 답했다");
    }
}

type NextConnection = Pin<Box<dyn Future<Output = sqlx::Result<PoolConnection<Sqlite>>> + Send>>;

/// 요청이 풀에 하나 남은 연결을 쥔 채 쓰기 잠금을 기다릴 때까지 기다린다 — 읽기는 연결을 곧
/// 돌려주지만 잠금을 기다리는 쓰기는 1초가 지나도 돌려주지 않는다. 돌려준 것은 그 연결의 다음
/// 차례라, 쥐고 있으면 그 쓰기 다음의 DB 호출은 연결을 얻지 못해 선다.
async fn wait_write_is_stuck(env: &Env) -> NextConnection {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let mut next: NextConnection = Box::pin(env.db.acquire());
        if tokio::time::timeout(Duration::from_secs(1), &mut next)
            .await
            .is_err()
        {
            return next;
        }
        assert!(Instant::now() < deadline, "요청이 쓰기에 닿지 않았다");
        drop(next);
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// 쓰기 잠금을 쥔 연결과, 풀의 연결 8개 중 하나만 남기도록 붙잡은 나머지 여섯.
async fn lock_writes(env: &Env) -> (PoolConnection<Sqlite>, Vec<PoolConnection<Sqlite>>) {
    let mut lock = env.db.acquire().await.unwrap();
    sqlx::query("BEGIN IMMEDIATE")
        .execute(&mut *lock)
        .await
        .unwrap();
    let mut held = Vec::new();
    for _ in 0..6 {
        held.push(env.db.acquire().await.unwrap());
    }
    (lock, held)
}

async fn unlock_writes(lock: &mut PoolConnection<Sqlite>) {
    sqlx::query("ROLLBACK").execute(&mut **lock).await.unwrap();
}

/// 중단 요청이 DB를 고친 뒤 부하기에 알리기 전에 끊겨도 부하기는 `Abort`를 받는다.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn abort_reaches_worker_after_client_disconnect() {
    let env = boot(Mode::Pool).await;
    let login = Login::start(Duration::ZERO, 200).await;
    let sid = create_login_scenario(&env, &login).await;
    let ds = accounts(&env, 5).await;
    // Ping에 답하지 않으면 시계 표본을 쓰는 DB 호출이 없어, 막힌 쓰기는 중단 요청뿐이다.
    let mut w = HandWorker::connect(&env, "w1", "", "h", Caps::CURRENT, false).await;
    wait_pool(&env, 1).await;
    let mut profile = per_row(&ds, json!({ "vus": 10 }));
    profile.as_object_mut().unwrap().remove("setup_share");
    let run = start_run(&env, &sid, &profile, false).await;
    w.next_assignment().await;
    wait_status(&env, &run, "running").await;

    let (mut lock, held) = lock_writes(&env).await;
    let request = CutRequest::post(&env, &format!("/api/runs/{run}/abort"), "").await;
    let next = wait_write_is_stuck(&env).await;
    request.cut().await;
    unlock_writes(&mut lock).await;
    drop((next, held, lock));

    wait_status(&env, &run, "aborted").await;
    let got = tokio::time::timeout(Duration::from_secs(5), w.aborts.recv())
        .await
        .expect("5초 안에 Abort가 오지 않았다");
    assert_eq!(got.as_deref(), Some(run.as_str()));
}

/// run 생성 요청을 `at`에 세워 두고 클라이언트 연결을 끊는다. 그래도 run은 시작돼야 한다.
async fn run_starts_after_client_disconnect(shared: bool, at: CutAt) {
    let env = boot(Mode::Pool).await;
    let login = Login::start(Duration::ZERO, 200).await;
    let sid = create_login_scenario(&env, &login).await;
    let ds = accounts(&env, 5).await;
    let mut w = pool_worker(&env, "w1").await;
    wait_pool(&env, 1).await;
    let mut profile = per_row(&ds, json!({ "vus": 10 }));
    if !shared {
        profile.as_object_mut().unwrap().remove("setup_share");
    }

    let (mut lock, held) = lock_writes(&env).await;
    let body = json!({ "scenario_id": sid, "profile": profile, "env": {} }).to_string();
    let request = CutRequest::post(&env, "/api/runs", &body).await;
    let next = wait_write_is_stuck(&env).await;
    assert_eq!(assigned(&env).await["w1"], None);
    if at == CutAt::AfterReservation {
        unlock_writes(&mut lock).await;
        poll(Duration::from_secs(5), || async {
            assigned(&env).await["w1"].is_some().then_some(())
        })
        .await;
    }
    request.cut().await;
    if at == CutAt::Insert {
        unlock_writes(&mut lock).await;
    }
    drop((next, held, lock));

    let run = w.next_assignment().await.run_id;
    wait_status(&env, &run, "running").await;
    assert_eq!(login.hits(), if shared { 5 } else { 0 });
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn plain_run_starts_after_disconnect_during_insert() {
    run_starts_after_client_disconnect(false, CutAt::Insert).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn plain_run_starts_after_disconnect_past_reservation() {
    run_starts_after_client_disconnect(false, CutAt::AfterReservation).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn shared_run_starts_after_disconnect_during_insert() {
    run_starts_after_client_disconnect(true, CutAt::Insert).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn shared_run_starts_after_disconnect_past_reservation() {
    run_starts_after_client_disconnect(true, CutAt::AfterReservation).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn failed_setup_report_is_readable() {
    let env = boot(Mode::Pool).await;
    let login = Login::start(Duration::ZERO, 401).await;
    let sid = create_login_scenario(&env, &login).await;
    // 한 행이면 준비도 한 번이라 실패 수가 늘 1이다.
    let ds = accounts(&env, 1).await;
    let _w = pool_worker(&env, "w1").await;
    wait_pool(&env, 1).await;

    let run = start_run(&env, &sid, &per_row(&ds, json!({ "vus": 10 })), false).await;
    wait_status(&env, &run, "failed").await;
    let v = get_json(&env, &format!("/api/runs/{run}")).await;
    assert_eq!(
        v["message"],
        "준비 스텝에 실패해 부하를 시작하지 않았습니다. 1번 중 1번째 실행, 「login」 스텝: 상태 코드 검증 실패 (401)"
    );
    for file in ["report", "report.csv", "report.xlsx"] {
        let resp = env
            .http
            .get(format!("{}/api/runs/{run}/{file}", env.rest_base))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK, "{file}");
        assert!(!resp.bytes().await.unwrap().is_empty(), "{file}");
    }
    let report = get_json(&env, &format!("/api/runs/{run}/report")).await;
    assert_eq!(report["setup"]["failed"], 1);
    assert_eq!(report["setup"]["ok"], 0);
    assert_eq!(report["setup"]["steps"][0]["status_counts"]["401"], 1);
    let run_block = report["run"].as_object().unwrap();
    assert!(run_block.contains_key("started_at"));
    assert!(run_block["started_at"].is_null());
}
