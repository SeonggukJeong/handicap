//! 새 연결 수(connection-mode) — 부하기가 초마다 보고하는 수가 서버가 받아들인 연결과 같다.

mod support;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use handicap_engine::{
    ConnectionMode, MetricFlush, RampDown, RunPlan, Scenario, Stage, run_scenario,
    run_scenario_open_loop, run_scenario_vu_curve,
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

/// 고정 VU run의 계획.
fn closed_plan(vus: u32, secs: u64, mode: ConnectionMode) -> RunPlan {
    let mut plan = open_plan(1, 1, secs, mode);
    plan.vus = vus;
    plan.target_rps = None;
    plan.max_in_flight = None;
    plan
}

/// VU 곡선 계획. `(길이(초), 끝 VU 수)` 구간들이고 길이 0은 계단이다.
fn curve_plan(stages: &[(u32, u32)], mode: ConnectionMode) -> RunPlan {
    let secs = stages.iter().map(|(d, _)| u64::from(*d)).sum();
    let mut plan = closed_plan(0, secs, mode);
    plan.vu_stages = Some(
        stages
            .iter()
            .map(|&(duration_seconds, target)| Stage {
                target,
                duration_seconds,
            })
            .collect(),
    );
    plan
}

fn http_step(id: u32, url: String) -> String {
    format!(
        "  - id: 01HX00000000000000000000{id:02}\n    name: s{id}\n    type: http\n    request:\n      method: GET\n      url: \"{url}\"\n"
    )
}

/// 본 스텝 `GET /x`(또는 `path`) 하나.
fn one_step(server: &ConnServer, path: &str) -> Arc<Scenario> {
    one_step_url(format!("http://{}{path}", server.addr))
}

fn one_step_url(url: String) -> Arc<Scenario> {
    let yaml = format!("version: 1\nname: one\nsteps:\n{}", http_step(10, url));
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

async fn run(scenario: Arc<Scenario>, plan: RunPlan) -> Vec<MetricFlush> {
    let (tx, mut rx) = mpsc::channel::<MetricFlush>(256);
    let cancel = CancellationToken::new();
    let task = if plan.target_rps.is_some() {
        tokio::spawn(run_scenario_open_loop(scenario, plan, tx, cancel))
    } else if plan.vu_stages.is_some() {
        tokio::spawn(run_scenario_vu_curve(scenario, plan, tx, cancel))
    } else {
        tokio::spawn(run_scenario(scenario, plan, tx, cancel))
    };
    let mut flushes = Vec::new();
    while let Some(f) = rx.recv().await {
        flushes.push(f);
    }
    task.await.unwrap().unwrap();
    flushes
}

fn opened(flushes: &[MetricFlush]) -> u64 {
    flushes
        .iter()
        .flat_map(|f| f.connection_seconds.iter())
        .map(|s| s.opened)
        .sum()
}

/// 커널이 맺은 연결을 시험 서버의 accept 루프가 늦게 셀 수 있어, `want`개가 될 때까지(최대 2초)
/// 기다린 뒤 100ms 더 쉬고 읽는다(그 뒤에 더 온 연결도 들어간다).
async fn settled(server: &ConnServer, want: usize) -> usize {
    for _ in 0..200 {
        if server.accepted() >= want {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    server.accepted()
}

// 도착률, 이어 쓰기: 초당 200번 · 3초, 칸 50, 지연 20ms, 준비 스텝 있음.
#[tokio::test(flavor = "multi_thread")]
async fn open_loop_count_matches_the_server() {
    let server = spawn_conn_server(Duration::from_millis(20)).await;
    let plan = open_plan(200, 50, 3, ConnectionMode::Reuse);
    let flushes = run(login_scenario(&server, "auto"), plan).await;

    let n = opened(&flushes);
    assert!(n > 0);
    assert_eq!(settled(&server, n as usize).await as u64, n);
}

// 고정 VU 3명 · 2초, 반복마다 새 연결. 준비 스텝이 맺은 연결까지 센다.
#[tokio::test(flavor = "multi_thread")]
async fn closed_loop_per_iteration_count_matches_the_server() {
    let server = spawn_conn_server(Duration::from_millis(20)).await;
    let plan = closed_plan(3, 2, ConnectionMode::PerIteration);
    let flushes = run(login_scenario(&server, "auto"), plan).await;

    let n = opened(&flushes);
    assert!(n > 0);
    assert_eq!(settled(&server, n as usize).await as u64, n);
}

// VU 곡선, 반복마다 새 연결.
#[tokio::test(flavor = "multi_thread")]
async fn vu_curve_count_matches_the_server() {
    let server = spawn_conn_server(Duration::from_millis(20)).await;
    let plan = curve_plan(&[(3, 1), (3, 1)], ConnectionMode::PerIteration);
    let flushes = run(login_scenario(&server, "auto"), plan).await;

    let n = opened(&flushes);
    assert!(n > 0);
    assert_eq!(settled(&server, n as usize).await as u64, n);
}

// 시간 재기 층을 함께 설치해도 한 번만 센다.
#[tokio::test(flavor = "multi_thread")]
async fn measuring_phases_does_not_count_twice() {
    let server = spawn_conn_server(Duration::from_millis(20)).await;
    let mut plan = closed_plan(3, 2, ConnectionMode::Reuse);
    plan.measure_phases = true;
    let flushes = run(one_step(&server, "/x"), plan).await;

    let n = opened(&flushes);
    assert!(n > 0);
    assert_eq!(settled(&server, n as usize).await as u64, n);
}

/// 보내는 값의 꼴: 주기 flush가 싣고, 0인 초가 없고, 같은 초가 두 번 나오지 않고, 신호가 말한
/// 초보다 늦게 오지 않는다. 맨 마지막 flush는 신호 검사에서 뺀다(`reported_through_second` 주석의 예외).
async fn assert_seconds_sent_once_and_never_after_the_signal(plan: RunPlan) {
    let server = spawn_conn_server(Duration::from_millis(20)).await;
    let flushes = run(one_step(&server, "/x"), plan).await;

    let mut seen = BTreeSet::new();
    let mut through = i64::MIN;
    let last = flushes.len() - 1;
    for (i, f) in flushes.iter().enumerate() {
        for s in &f.connection_seconds {
            assert!(s.opened >= 1);
            assert!(seen.insert(s.ts_second), "{}초가 두 번", s.ts_second);
            assert!(
                i == last || s.ts_second > through,
                "신호 뒤에 온 {}초",
                s.ts_second
            );
        }
        if let Some(t) = f.reported_through_second {
            through = through.max(t);
        }
    }
    assert!(seen.len() >= 3, "{seen:?}");
    assert!(
        flushes[..last]
            .iter()
            .any(|f| !f.connection_seconds.is_empty()),
        "주기 flush에 실린 초가 없다"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn closed_loop_seconds_are_sent_once_and_never_after_the_signal() {
    let plan = closed_plan(2, 3, ConnectionMode::PerIteration);
    assert_seconds_sent_once_and_never_after_the_signal(plan).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn open_loop_seconds_are_sent_once_and_never_after_the_signal() {
    let plan = open_plan(20, 10, 3, ConnectionMode::PerIteration);
    assert_seconds_sent_once_and_never_after_the_signal(plan).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn vu_curve_seconds_are_sent_once_and_never_after_the_signal() {
    let plan = curve_plan(&[(0, 2), (3, 2)], ConnectionMode::PerIteration);
    assert_seconds_sent_once_and_never_after_the_signal(plan).await;
}

// 서버가 3초 동안 답하지 않는 run: 응답이 오기 전에 연결 수가 나오고, 그 flush에는 창이 없다.
#[tokio::test(flavor = "multi_thread")]
async fn hung_run_reports_its_connection_without_windows() {
    let server = spawn_conn_server(Duration::ZERO).await;
    let mut plan = closed_plan(1, 1, ConnectionMode::Reuse);
    plan.http_timeout = Duration::from_secs(10);
    let flushes = run(one_step(&server, "/hang"), plan).await;

    let first = flushes
        .iter()
        .position(|f| !f.connection_seconds.is_empty())
        .unwrap();
    assert_eq!(flushes[first].connection_seconds[0].opened, 1);
    assert!(flushes[..=first].iter().all(|f| f.windows.is_empty()));
}

// 연결을 거절하는 주소: 하나도 세지 않는다.
#[tokio::test(flavor = "multi_thread")]
async fn refused_connections_are_not_counted() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);
    let plan = closed_plan(1, 1, ConnectionMode::Reuse);
    let flushes = run(one_step_url(format!("http://{addr}/")), plan).await;

    let errors: u64 = flushes
        .iter()
        .flat_map(|f| f.windows.iter())
        .map(|w| w.error_count)
        .sum();
    assert!(errors > 0, "연결을 시도했다");
    assert_eq!(opened(&flushes), 0);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "초당 5,000건 — 릴리즈 빌드로 따로 돌린다"]
async fn count_matches_at_5000_per_second() {
    let server = spawn_conn_server(Duration::from_millis(5)).await;
    let plan = open_plan(5000, 500, 10, ConnectionMode::Reuse);
    let flushes = run(one_step(&server, "/x"), plan).await;

    let n = opened(&flushes);
    println!(
        "opened={n} accepted={} used={} peak_inflight={}",
        server.accepted(),
        server.conns(),
        server.peak_inflight()
    );
    assert_eq!(settled(&server, n as usize).await as u64, n);
}
