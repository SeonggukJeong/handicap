//! run의 응답 시간 기준 배선(body-timing): 진입점 셋·조건 반복 나눔·준비 구간이 같은 기준을 따른다.
mod support;

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use hdrhistogram::Histogram;

use handicap_engine::{
    LatencyBasis, MetricFlush, PHASE_LOOP_FINAL, RampDown, RunPlan, Scenario, Stage, run_scenario,
    run_scenario_open_loop, run_scenario_vu_curve,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

const STEP_ID: &str = "01HX0000000000000000000070";
const SETUP_ID: &str = "01HX0000000000000000000071";
const LOOP_ID: &str = "01HX0000000000000000000072";

#[derive(Clone, Copy)]
enum Mode {
    Closed,
    Curve,
    Open,
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn plan(mode: Mode, basis: LatencyBasis, dur_ms: u64) -> RunPlan {
    let mut p = RunPlan {
        clock: handicap_engine::RunClock::default(),
        vus: 2,
        ramp_up: Duration::from_secs(0),
        duration: Duration::from_millis(dur_ms),
        env: Default::default(),
        loop_breakdown_cap: 0,
        vu_offset: 0,
        shard_index: 0,
        data_bindings: vec![],
        http_timeout: Duration::from_secs(30),
        think_time: None,
        think_seed: None,
        target_rps: None,
        max_in_flight: None,
        stages: None,
        measure_phases: false,
        vu_stages: None,
        ramp_down: RampDown::Graceful,
        graceful_ramp_down: None,
        connect_timeout: None,
        latency_basis: basis,
        setup_bundles: Vec::new(),
        failure_field_limits: handicap_engine::FailureFieldLimits::DEFAULT,
        connection_mode: Default::default(),
    };
    match mode {
        Mode::Closed => {}
        Mode::Curve => {
            p.vu_stages = Some(vec![Stage {
                target: 2,
                duration_seconds: (dur_ms / 1000).max(1) as u32,
            }]);
        }
        Mode::Open => {
            p.target_rps = Some(20);
            p.max_in_flight = Some(8);
        }
    }
    p
}

async fn run(mode: Mode, yaml: &str, basis: LatencyBasis, dur_ms: u64) -> Vec<MetricFlush> {
    let scenario = Arc::new(Scenario::from_yaml(yaml).expect("parses"));
    let p = plan(mode, basis, dur_ms);
    let (tx, mut rx) = mpsc::channel::<MetricFlush>(1024);
    let cancel = CancellationToken::new();
    let h = match mode {
        Mode::Closed => tokio::spawn(run_scenario(scenario, p, tx, cancel)),
        Mode::Curve => tokio::spawn(run_scenario_vu_curve(scenario, p, tx, cancel)),
        Mode::Open => tokio::spawn(run_scenario_open_loop(scenario, p, tx, cancel)),
    };
    let mut flushes = Vec::new();
    while let Some(f) = rx.recv().await {
        flushes.push(f);
    }
    h.await.expect("join").expect("run ok");
    flushes
}

/// `- ` 뒤에 이어 붙이는 http 스텝. `pad`는 `- `가 놓인 칸 수.
fn http_step(id: &str, addr: SocketAddr, pad: usize) -> String {
    let p = " ".repeat(pad + 2);
    format!(
        "type: http\n{p}id: {id}\n{p}name: s\n{p}request:\n{p}  method: GET\n{p}  url: \"http://{addr}/p\"\n"
    )
}

fn main_yaml(addr: SocketAddr) -> String {
    format!(
        "version: 1\nname: t\nsteps:\n  - {}",
        http_step(STEP_ID, addr, 2)
    )
}

fn loop_yaml(addr: SocketAddr) -> String {
    format!(
        "version: 1\nname: t\nvariables:\n  code: \"\"\nsteps:\n  - id: {LOOP_ID}\n    name: poll\n    type: loop\n    while: {{ left: \"{{{{code}}}}\", op: eq, right: \"WAIT\" }}\n    do:\n      - {}",
        http_step(STEP_ID, addr, 6)
    )
}

fn setup_yaml(addr: SocketAddr) -> String {
    format!(
        "version: 1\nname: t\nsetup:\n  steps:\n    - {}steps:\n  - {}",
        http_step(SETUP_ID, addr, 4),
        http_step(STEP_ID, addr, 2)
    )
}

fn merged(hs: impl Iterator<Item = Histogram<u64>>) -> Histogram<u64> {
    let mut all = Histogram::<u64>::new_with_bounds(1, 60_000_000, 3).unwrap();
    for h in hs {
        all.add(&h).unwrap();
    }
    all
}

async fn both_bases(mode: Mode, basis: LatencyBasis) {
    let addr = support::spawn_slow_body(ms(10), 32 * 1024, ms(200)).await;
    let flushes = run(mode, &main_yaml(addr), basis, 2000).await;
    let windows: Vec<_> = flushes
        .iter()
        .flat_map(|f| f.windows.iter())
        .filter(|w| w.step_id == STEP_ID)
        .collect();
    let total: u64 = windows.iter().map(|w| w.count).sum();
    assert!(total > 0);
    for w in &windows {
        assert_eq!(w.histogram.len(), w.body_histogram.len());
    }
    let header = merged(windows.iter().map(|w| w.histogram.clone()));
    let body = merged(windows.iter().map(|w| w.body_histogram.clone()));
    let gap = body.value_at_quantile(0.5) as i64 - header.value_at_quantile(0.5) as i64;
    assert!(gap >= 150_000, "gap={gap}µs");
}

#[tokio::test]
async fn closed_records_both_bases() {
    both_bases(Mode::Closed, LatencyBasis::Header).await;
    both_bases(Mode::Closed, LatencyBasis::Body).await;
}
#[tokio::test]
async fn curve_records_both_bases() {
    both_bases(Mode::Curve, LatencyBasis::Header).await;
    both_bases(Mode::Curve, LatencyBasis::Body).await;
}
#[tokio::test]
async fn open_records_both_bases() {
    both_bases(Mode::Open, LatencyBasis::Header).await;
    both_bases(Mode::Open, LatencyBasis::Body).await;
}

fn loop_final_max(flushes: &[MetricFlush]) -> (u64, u64) {
    let hs: Vec<_> = flushes
        .iter()
        .flat_map(|f| f.phase_stats.iter())
        .filter(|p| p.step_id == STEP_ID && p.phase == PHASE_LOOP_FINAL)
        .collect();
    let n: u64 = hs.iter().map(|p| p.count).sum();
    (merged(hs.iter().map(|p| p.histogram.clone())).max(), n)
}

async fn loop_split(mode: Mode) {
    let addr = support::spawn_slow_body(ms(10), 32 * 1024, ms(200)).await;
    let y = loop_yaml(addr);
    let (body_max, n) = loop_final_max(&run(mode, &y, LatencyBasis::Body, 2000).await);
    assert!(n > 0);
    assert!(body_max >= 200_000, "body max={body_max}µs");
    let (header_max, n) = loop_final_max(&run(mode, &y, LatencyBasis::Header, 2000).await);
    assert!(n > 0);
    assert!(header_max < 150_000, "header max={header_max}µs");
}

#[tokio::test]
async fn loop_split_follows_basis_closed() {
    loop_split(Mode::Closed).await
}
#[tokio::test]
async fn loop_split_follows_basis_curve() {
    loop_split(Mode::Curve).await
}
#[tokio::test]
async fn loop_split_follows_basis_open() {
    loop_split(Mode::Open).await
}

fn setup_max(flushes: &[MetricFlush]) -> (u64, u64) {
    let ss: Vec<_> = flushes
        .iter()
        .flat_map(|f| f.section_step_stats.iter())
        .filter(|s| s.step_id == SETUP_ID)
        .collect();
    let n: u64 = ss.iter().map(|s| s.count).sum();
    (merged(ss.iter().map(|s| s.histogram.clone())).max(), n)
}

async fn setup(mode: Mode) {
    let addr = support::spawn_slow_body(ms(10), 32 * 1024, ms(200)).await;
    let y = setup_yaml(addr);
    let (body_max, n) = setup_max(&run(mode, &y, LatencyBasis::Body, 2000).await);
    assert!(n > 0);
    assert!(body_max >= 200_000, "body max={body_max}µs");
    let (header_max, n) = setup_max(&run(mode, &y, LatencyBasis::Header, 2000).await);
    assert!(n > 0);
    assert!(header_max < 150_000, "header max={header_max}µs");
}

#[tokio::test]
async fn setup_stats_follow_basis_closed() {
    setup(Mode::Closed).await
}
#[tokio::test]
async fn setup_stats_follow_basis_curve() {
    setup(Mode::Curve).await
}
#[tokio::test]
async fn setup_stats_follow_basis_open() {
    setup(Mode::Open).await
}

#[tokio::test]
async fn cut_body_failed_counts_match_in_both_distributions() {
    let addr = support::spawn_cut_body(64 * 1024).await;
    let flushes = run(Mode::Closed, &main_yaml(addr), LatencyBasis::Body, 1500).await;
    let windows: Vec<_> = flushes
        .iter()
        .flat_map(|f| f.windows.iter())
        .filter(|w| w.step_id == STEP_ID)
        .collect();
    let errors: u64 = windows.iter().map(|w| w.error_count).sum();
    assert!(errors > 0);
    let failed: u64 = windows
        .iter()
        .map(|w| w.failed_histogram.as_ref().map_or(0, |h| h.len()))
        .sum();
    let body_failed: u64 = windows
        .iter()
        .map(|w| w.body_failed_histogram.as_ref().map_or(0, |h| h.len()))
        .sum();
    assert_eq!(errors, failed);
    assert_eq!(errors, body_failed);
    for w in &windows {
        assert_eq!(w.histogram.len(), w.body_histogram.len());
    }
}
