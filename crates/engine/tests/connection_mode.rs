//! 연결 방식(connection-mode) — 사용자(칸: 쿠키 통·vu_id·데이터 행·준비 상태)와
//! 연결(통로: HTTP 클라이언트)이 따로 움직인다.

mod support;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use handicap_engine::{
    ConnectionMode, MetricFlush, RampDown, RunPlan, Scenario, run_scenario_open_loop,
};
use support::{ConnServer, spawn_conn_server};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

fn open_plan(target_rps: u32, max_in_flight: u32, secs: u64, mode: ConnectionMode) -> RunPlan {
    RunPlan {
        clock: handicap_engine::RunClock::default(),
        vus: 0,
        ramp_up: Duration::ZERO,
        duration: Duration::from_secs(secs),
        env: BTreeMap::new(),
        loop_breakdown_cap: 256,
        vu_offset: 0,
        shard_index: 0,
        data_bindings: vec![],
        http_timeout: Duration::from_secs(30),
        think_time: None,
        think_seed: None,
        target_rps: Some(target_rps),
        max_in_flight: Some(max_in_flight),
        stages: None,
        measure_phases: false,
        vu_stages: None,
        ramp_down: RampDown::Graceful,
        graceful_ramp_down: None,
        connect_timeout: None,
        latency_basis: handicap_engine::LatencyBasis::Header,
        setup_bundles: Vec::new(),
        failure_field_limits: handicap_engine::FailureFieldLimits::DEFAULT,
        connection_mode: mode,
    }
}

fn http_step(id: u32, url: String) -> String {
    format!(
        "  - id: 01HX00000000000000000000{id:02}\n    name: s{id}\n    type: http\n    request:\n      method: GET\n      url: \"{url}\"\n"
    )
}

/// 본 스텝 `GET /x`(또는 `path`) 하나.
fn one_step(server: &ConnServer, path: &str) -> Arc<Scenario> {
    let yaml = format!(
        "version: 1\nname: one\nsteps:\n{}",
        http_step(10, format!("http://{}{path}", server.addr))
    );
    Arc::new(serde_yaml::from_str(&yaml).unwrap())
}

/// 시나리오 A: 준비 `GET /login/${vu_id}`, 본 `GET /m/${vu_id}`.
fn login_scenario(server: &ConnServer, cookie_jar: &str) -> Arc<Scenario> {
    let base = format!("http://{}", server.addr);
    let setup: String = http_step(11, format!("{base}/login/${{vu_id}}"))
        .lines()
        .map(|line| format!("  {line}\n"))
        .collect();
    let yaml = format!(
        "version: 1\nname: login\ncookie_jar: {cookie_jar}\nsetup:\n  steps:\n{setup}steps:\n{}",
        http_step(12, format!("{base}/m/${{vu_id}}"))
    );
    Arc::new(serde_yaml::from_str(&yaml).unwrap())
}

async fn run_open(scenario: Arc<Scenario>, plan: RunPlan) -> Vec<MetricFlush> {
    let (tx, mut rx) = mpsc::channel::<MetricFlush>(256);
    let run = tokio::spawn(run_scenario_open_loop(
        scenario,
        plan,
        tx,
        CancellationToken::new(),
    ));
    let mut flushes = Vec::new();
    while let Some(f) = rx.recv().await {
        flushes.push(f);
    }
    run.await.unwrap().unwrap();
    flushes
}

// 초당 20번 · 3초 = 도착 60번, 칸 40개. 칸마다 연결이면 40개가 열린다.
// 20개가 되려면 도착 하나가 1초 넘게 걸려야 한다.
#[tokio::test(flavor = "multi_thread")]
async fn open_loop_reuses_connections_and_keeps_every_user() {
    let server = spawn_conn_server(Duration::from_millis(5)).await;
    let plan = open_plan(20, 40, 3, ConnectionMode::Reuse);
    run_open(login_scenario(&server, "auto"), plan).await;

    assert!(server.conns() < 20, "연결 {}개", server.conns());
    let seen = server.seen();
    let main: Vec<_> = seen.iter().filter(|s| s.path.starts_with("/m/")).collect();
    let users: BTreeSet<&str> = main.iter().map(|s| &s.path[3..]).collect();
    assert_eq!(users.len(), 40, "모든 칸이 쓰인다");
    for s in &main {
        let want = format!("s{}-", &s.path[3..]);
        assert!(
            s.sid.as_deref().is_some_and(|v| v.starts_with(&want)),
            "{s:?}"
        );
    }
    let logins = seen
        .iter()
        .filter(|s| s.path.starts_with("/login/"))
        .count();
    assert_eq!(logins, 40, "칸마다 준비 한 번");
}

// 칸이 다 차는 부하에서도 통로가 칸 수를 넘지 않는다.
#[tokio::test(flavor = "multi_thread")]
async fn lanes_never_exceed_max_in_flight() {
    let server = spawn_conn_server(Duration::from_millis(100)).await;
    let plan = open_plan(100, 5, 3, ConnectionMode::Reuse);
    run_open(one_step(&server, "/x"), plan).await;

    assert!(server.conns() <= 5, "연결 {}개", server.conns());
}

#[tokio::test(flavor = "multi_thread")]
async fn cookies_off_sends_none_on_shared_lanes() {
    let server = spawn_conn_server(Duration::from_millis(5)).await;
    let plan = open_plan(20, 10, 2, ConnectionMode::Reuse);
    run_open(login_scenario(&server, "off"), plan).await;

    let seen = server.seen();
    assert!(seen.iter().any(|s| s.path.starts_with("/m/")));
    assert!(seen.iter().all(|s| s.sid.is_none()), "{seen:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn lane_recovers_after_a_timed_out_request() {
    let server = spawn_conn_server(Duration::ZERO).await;
    let mut plan = open_plan(2, 1, 4, ConnectionMode::Reuse);
    plan.http_timeout = Duration::from_secs(1);
    let flushes = run_open(one_step(&server, "/hang"), plan).await;

    let seen = server.seen();
    assert!(seen.len() >= 2, "시간 초과 뒤에도 요청이 나간다");
    assert_ne!(seen[0].conn, seen[1].conn);
    let total_errors: u64 = flushes
        .iter()
        .flat_map(|f| f.windows.iter())
        .map(|w| w.error_count)
        .sum();
    assert_eq!(total_errors, 1, "첫 요청의 시간 초과뿐");
}
