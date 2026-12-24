//! 요청별 목표의 실행: 계획한 횟수대로 흐름을 시작한다 (request-mix A2, ADR-0073).
//! 건수를 정확히 견주는 계획은 모두 끝에 값이 0인 1초가 있다 — 끝 시각이 지나면 남은 도착을
//! 보내지 않으므로, 마지막 도착이 끝에 붙어 있으면 늦게 깨어난 날 한 건이 빠진다.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use handicap_engine::request_mix::{FlowSegment, OwnArrivals};
use handicap_engine::{
    EngineError, FailureFieldLimits, LatencyBasis, MetricFlush, RampDown, RunClock, RunPlan,
    Scenario, run_scenario_open_loop, run_scenario_request_mix,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use wiremock::matchers::any;
use wiremock::{Mock, MockServer, ResponseTemplate};

const MIX: &str = "01HX00000000000000000000M1";

fn seg(duration_seconds: u32, rates: &[f64]) -> FlowSegment {
    FlowSegment {
        duration_seconds,
        start: rates.to_vec(),
        end: rates.to_vec(),
    }
}

/// `seconds`초 동안 흐름마다 초당 `rates`, 그 뒤 0인 1초.
fn steady(seconds: u32, rates: &[f64]) -> Vec<FlowSegment> {
    vec![seg(seconds, rates), seg(1, &vec![0.0; rates.len()])]
}

fn plan(segments: &[FlowSegment], slots: u32) -> RunPlan {
    let seconds = segments.iter().map(|s| u64::from(s.duration_seconds)).sum();
    RunPlan {
        clock: RunClock::default(),
        vus: 0,
        ramp_up: Duration::ZERO,
        duration: Duration::from_secs(seconds),
        env: BTreeMap::new(),
        loop_breakdown_cap: 0,
        vu_offset: 0,
        shard_index: 0,
        data_bindings: vec![],
        http_timeout: Duration::from_secs(30),
        think_time: None,
        think_seed: None,
        target_rps: None,
        max_in_flight: Some(slots),
        stages: None,
        measure_phases: false,
        vu_stages: None,
        ramp_down: RampDown::Graceful,
        graceful_ramp_down: None,
        connect_timeout: None,
        latency_basis: LatencyBasis::Header,
        setup_bundles: Vec::new(),
        failure_field_limits: FailureFieldLimits::DEFAULT,
        connection_mode: Default::default(),
    }
}

fn http(base: &str, id: &str) -> String {
    format!(
        "{{ id: \"{id}\", name: \"{id}\", type: http, request: {{ method: GET, url: \"{base}/{id}\" }} }}"
    )
}

/// 요청 하나씩인 흐름 `f0`, `f1`, ….
fn mix_yaml(base: &str, flows: usize, setup: &str) -> String {
    let flows: Vec<String> = (0..flows)
        .map(|i| {
            format!(
                "{{ name: n{i}, steps: [{}] }}",
                http(base, &format!("f{i}"))
            )
        })
        .collect();
    format!(
        "version: 1\nname: t\n{setup}steps: [{{ id: \"{MIX}\", name: m, type: mix, flows: [{}] }}]\n",
        flows.join(", ")
    )
}

async fn server(delay: Duration) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(any())
        .respond_with(ResponseTemplate::new(200).set_delay(delay))
        .mount(&server)
        .await;
    server
}

struct Out {
    result: Result<(), EngineError>,
    branches: BTreeMap<(String, String), u64>,
    launched: u64,
    dropped: u64,
    /// `(초, 그 초의 시작 수)`, 받은 행 전부.
    seconds: Vec<(i64, u64)>,
    started_at_ms: Option<i64>,
}

async fn run(yaml: &str, plan: RunPlan, arrivals: OwnArrivals, cancel: CancellationToken) -> Out {
    run_at(yaml, plan, arrivals, None, cancel).await
}

async fn run_at(
    yaml: &str,
    plan: RunPlan,
    arrivals: OwnArrivals,
    start_at_ms: Option<i64>,
    cancel: CancellationToken,
) -> Out {
    let scenario = Arc::new(Scenario::from_yaml(yaml).expect("parses"));
    let (tx, mut rx) = mpsc::channel::<MetricFlush>(1024);
    let h = tokio::spawn(run_scenario_request_mix(
        scenario,
        plan,
        arrivals,
        start_at_ms,
        tx,
        cancel,
    ));
    let (mut branches, mut launched, mut dropped) = (BTreeMap::new(), 0, 0);
    let (mut seconds, mut started_at_ms) = (Vec::new(), None);
    while let Some(f) = rx.recv().await {
        for b in f.branch_stats {
            *branches.entry((b.step_id, b.branch)).or_default() += b.count;
        }
        seconds.extend(
            f.open_loop_seconds
                .iter()
                .map(|s| (s.ts_second, s.launched)),
        );
        started_at_ms = f.open_loop_started_at_ms.or(started_at_ms);
        launched += f.open_loop_seconds.iter().map(|s| s.launched).sum::<u64>();
        dropped += f.dropped;
    }
    Out {
        result: h.await.expect("join"),
        branches,
        launched,
        dropped,
        seconds,
        started_at_ms,
    }
}

/// 지금보다 1초 넘게, 2초 안쪽으로 뒤인 정각 초(ms).
fn coming_second() -> i64 {
    (RunClock::default().now_ms() / 1_000 + 2) * 1_000
}

#[tokio::test]
async fn starts_at_the_requested_second_and_counts_each_second_exactly() {
    let server = server(Duration::ZERO).await;
    // 초당 2건은 250·750 ms에 놓여 초 경계에서 250 ms씩 떨어진다.
    let segments = steady(3, &[1.0, 1.0]);
    let requested = coming_second();
    let out = run_at(
        &mix_yaml(&server.uri(), 2, ""),
        plan(&segments, 20),
        OwnArrivals::new(&segments, 1, &[20], 0),
        Some(requested),
        CancellationToken::new(),
    )
    .await;
    out.result.unwrap();
    assert_eq!(out.started_at_ms, Some(requested));
    let first = requested / 1_000;
    assert!(
        out.seconds.iter().all(|&(ts, _)| ts >= first),
        "{:?}",
        out.seconds
    );
    let mut by_second = BTreeMap::new();
    for (ts, n) in out.seconds {
        *by_second.entry(ts - first).or_insert(0) += n;
    }
    by_second.retain(|_, n| *n > 0);
    assert_eq!(by_second, BTreeMap::from([(0, 2), (1, 2), (2, 2)]));
}

#[tokio::test]
async fn cancel_while_waiting_for_the_start_ends_at_once() {
    let server = server(Duration::ZERO).await;
    let segments = steady(2, &[20.0]);
    let requested = coming_second();
    let cancel = CancellationToken::new();
    let trigger = cancel.clone();
    let started = Instant::now();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(100)).await;
        trigger.cancel();
    });
    let out = run_at(
        &mix_yaml(&server.uri(), 1, ""),
        plan(&segments, 5),
        OwnArrivals::new(&segments, 1, &[5], 0),
        Some(requested),
        cancel,
    )
    .await;
    assert!(matches!(out.result, Err(EngineError::Aborted)));
    assert!(started.elapsed() < Duration::from_millis(900));
    assert_eq!(out.started_at_ms, Some(requested));
    assert_eq!((out.launched, out.dropped), (0, 0));
    assert!(out.seconds.is_empty(), "{:?}", out.seconds);
    assert_eq!(hits(&server).await, paths([]));
}

/// 고정 도착률 run은 시작을 정각 초로 옮기지 않는다.
#[tokio::test]
async fn fixed_rate_run_does_not_wait_for_a_whole_second() {
    let server = server(Duration::ZERO).await;
    let yaml = format!(
        "version: 1\nname: t\nsteps: [{}]\n",
        http(&server.uri(), "a")
    );
    let scenario = Arc::new(Scenario::from_yaml(&yaml).expect("parses"));
    let wall = Duration::from_millis(1_765_000_000_500);
    let plan = RunPlan {
        clock: RunClock::new_at(0, Some(0), Some(wall), Instant::now()),
        duration: Duration::from_secs(1),
        target_rps: Some(10),
        ..plan(&[], 5)
    };
    let (tx, mut rx) = mpsc::channel::<MetricFlush>(1024);
    let h = tokio::spawn(run_scenario_open_loop(
        scenario,
        plan,
        tx,
        CancellationToken::new(),
    ));
    let mut started_at_ms = None;
    while let Some(f) = rx.recv().await {
        started_at_ms = f.open_loop_started_at_ms.or(started_at_ms);
    }
    h.await.expect("join").unwrap();
    let ms = started_at_ms.expect("started").rem_euclid(1_000);
    assert!((500..1_000).contains(&ms), "{ms}");
}

/// 부하기 한 대로 `segments`를 한 번 돌린다.
async fn run_alone(yaml: &str, segments: &[FlowSegment], slots: u32) -> Out {
    let arrivals = OwnArrivals::new(segments, 1, &[slots], 0);
    run(
        yaml,
        plan(segments, slots),
        arrivals,
        CancellationToken::new(),
    )
    .await
}

/// 경로마다 온 요청 수.
async fn hits(server: &MockServer) -> BTreeMap<String, u64> {
    let mut hits = BTreeMap::new();
    for r in server.received_requests().await.unwrap() {
        *hits.entry(r.url.path().to_string()).or_default() += 1;
    }
    hits
}

fn paths<const N: usize>(want: [(&str, u64); N]) -> BTreeMap<String, u64> {
    want.map(|(p, n)| (p.to_string(), n)).into()
}

fn flows<const N: usize>(want: [u64; N]) -> BTreeMap<(String, String), u64> {
    want.into_iter()
        .enumerate()
        .map(|(i, n)| ((MIX.to_string(), format!("flow_{i}")), n))
        .collect()
}

#[tokio::test]
async fn flow_starts_match_the_plan() {
    let server = server(Duration::ZERO).await;
    let segments = steady(2, &[30.0, 10.0, 5.0]);
    let started = Instant::now();
    let out = run_alone(&mix_yaml(&server.uri(), 3, ""), &segments, 50).await;
    // 도착은 2초 전에 끝나지만 run은 계획한 3초를 채운다.
    assert!(started.elapsed() >= Duration::from_secs(3));
    out.result.unwrap();
    assert_eq!(
        hits(&server).await,
        paths([("/f0", 60), ("/f1", 20), ("/f2", 10)])
    );
    assert_eq!(out.branches, flows([60, 20, 10]));
    assert_eq!((out.launched, out.dropped), (90, 0));
}

#[tokio::test]
async fn scenario_without_mix_uses_one_flow() {
    let server = server(Duration::ZERO).await;
    let yaml = format!(
        "version: 1\nname: t\nsteps: [{}]\n",
        http(&server.uri(), "a")
    );
    let out = run_alone(&yaml, &steady(2, &[20.0]), 50).await;
    out.result.unwrap();
    assert_eq!(hits(&server).await, paths([("/a", 40)]));
    assert!(out.branches.is_empty(), "{:?}", out.branches);
    assert_eq!(out.dropped, 0);
}

#[tokio::test]
async fn dropped_arrivals_use_up_the_flow_share() {
    // 도착은 25·75·125…ms(50ms 격자)이고 슬롯은 430ms 뒤에 빈다 — 두 때가 겹치지 않는다.
    let server = server(Duration::from_millis(430)).await;
    let yaml = mix_yaml(&server.uri(), 2, "");
    let out = run_alone(&yaml, &steady(1, &[10.0, 10.0]), 1).await;
    out.result.unwrap();
    assert_eq!(out.launched + out.dropped, 20);
    assert!((1..=3).contains(&out.launched), "시작 {}", out.launched);
    assert_eq!(hits(&server).await.values().sum::<u64>(), out.launched);
}

#[tokio::test]
async fn zero_weight_worker_waits_for_the_deadline_and_obeys_cancel() {
    let server = server(Duration::ZERO).await;
    let yaml = mix_yaml(&server.uri(), 1, "");

    let short = [seg(1, &[20.0])];
    let started = Instant::now();
    let out = run(
        &yaml,
        plan(&short, 1),
        OwnArrivals::new(&short, 1, &[1, 0], 1),
        CancellationToken::new(),
    )
    .await;
    out.result.unwrap();
    assert!(started.elapsed() >= Duration::from_secs(1));
    assert_eq!((out.launched, out.dropped), (0, 0));

    let long = [seg(60, &[20.0])];
    let cancel = CancellationToken::new();
    let trigger = cancel.clone();
    let started = Instant::now();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(100)).await;
        trigger.cancel();
    });
    let out = run(
        &yaml,
        plan(&long, 1),
        OwnArrivals::new(&long, 1, &[1, 0], 1),
        cancel,
    )
    .await;
    assert!(matches!(out.result, Err(EngineError::Aborted)));
    assert!(started.elapsed() < Duration::from_millis(1_100));
    assert_eq!(hits(&server).await, paths([]));
}

#[tokio::test]
async fn setup_runs_once_per_slot() {
    let server = server(Duration::ZERO).await;
    let setup = format!("setup:\n  steps: [{}]\n", http(&server.uri(), "login"));
    let yaml = mix_yaml(&server.uri(), 2, &setup);
    let out = run_alone(&yaml, &steady(2, &[15.0, 5.0]), 5).await;
    out.result.unwrap();
    let mut got = hits(&server).await;
    let logins = got.remove("/login").unwrap_or(0);
    assert!((1..=5).contains(&logins), "준비 요청 {logins}");
    assert_eq!(got, paths([("/f0", 30), ("/f1", 10)]));
    assert_eq!(out.branches, flows([30, 10]));
}

/// 부하기가 검사하지 않은 계획이 들어와도 패닉 없이 부하 전에 끝난다.
#[tokio::test]
async fn unchecked_plan_is_refused_without_load() {
    let server = server(Duration::ZERO).await;
    let yaml = mix_yaml(&server.uri(), 2, "");
    let good = steady(1, &[5.0, 5.0]);
    let three = steady(1, &[5.0, 5.0, 5.0]);
    let nan = steady(1, &[5.0, f64::NAN]);
    let negative = steady(1, &[5.0, -9.0]);
    let mut ragged = good.clone();
    ragged[0].end.pop();
    for (what, segments, index) in [
        ("흐름 수", &three, 0),
        ("NaN", &nan, 0),
        ("음수", &negative, 0),
        ("start·end 길이", &ragged, 0),
        ("index 밖", &good, 1),
    ] {
        let out = run(
            &yaml,
            plan(segments, 1),
            OwnArrivals::new(segments, 1, &[1], index),
            CancellationToken::new(),
        )
        .await;
        assert!(
            matches!(out.result, Err(EngineError::RequestMixMismatch)),
            "{what}: {:?}",
            out.result
        );
    }
    assert_eq!(hits(&server).await, paths([]));
}
