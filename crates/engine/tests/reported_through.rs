//! 플러셔 신호: 각 flush가 「몇 초까지 다 냈는지」를 싣는다(usage-fixes 2c R2).

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use handicap_engine::{
    MetricFlush, RampDown, RunPlan, Scenario, Stage, ThinkTime, run_scenario,
    run_scenario_open_loop, run_scenario_vu_curve,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, ResponseTemplate};

fn plan(secs: u64) -> RunPlan {
    RunPlan {
        clock: handicap_engine::RunClock::default(),
        vus: 1,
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
        target_rps: None,
        max_in_flight: None,
        stages: None,
        measure_phases: false,
        vu_stages: None,
        ramp_down: RampDown::Graceful,
        graceful_ramp_down: None,
        connect_timeout: None,
        latency_basis: handicap_engine::LatencyBasis::Header,
        setup_bundles: Vec::new(),
        failure_field_limits: handicap_engine::FailureFieldLimits::DEFAULT,
        connection_mode: Default::default(),
    }
}

fn scenario(url: &str) -> Arc<Scenario> {
    let yaml = format!(
        "version: 1\nname: rt\nsteps:\n  - id: 01HX0000000000000000000010\n    name: get\n    type: http\n    request:\n      method: GET\n      url: {url}\n    assert:\n      - status: 200\n"
    );
    Arc::new(serde_yaml::from_str(&yaml).unwrap())
}

async fn server() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    server
}

async fn collect(mut rx: mpsc::Receiver<MetricFlush>) -> Vec<MetricFlush> {
    let mut flushes = Vec::new();
    while let Some(f) = rx.recv().await {
        flushes.push(f);
    }
    flushes
}

/// 공통 신호 계약: 신호는 강하게 커지고, 신호 이하의 초는 그 뒤 어느 flush에도 없다(마지막도).
fn assert_signal_contract(flushes: &[MetricFlush]) {
    assert!(!flushes.is_empty(), "flush가 없다");
    assert!(
        flushes[0].reported_through_second.is_some(),
        "첫 flush에 값이 없다"
    );
    let mut last: Option<i64> = None;
    for f in flushes.iter() {
        if let Some(s) = f.reported_through_second {
            if let Some(prev) = last {
                assert!(s > prev, "값이 강하게 커지지 않는다: {prev} -> {s}");
            }
            last = Some(s);
        }
    }
    let mut signalled: Option<i64> = None;
    for f in flushes {
        if let Some(s) = signalled {
            for w in &f.windows {
                assert!(w.ts_second > s, "신호 {s} 뒤 flush에 {} 초 창", w.ts_second);
            }
            for o in &f.open_loop_seconds {
                assert!(
                    o.ts_second > s,
                    "신호 {s} 뒤 flush에 {} 초 open-loop 행",
                    o.ts_second
                );
            }
        }
        if f.reported_through_second.is_some() {
            signalled = f.reported_through_second;
        }
    }
}

#[tokio::test]
async fn closed_loop_signals_seconds_without_requests() {
    let server = server().await;
    let mut p = plan(7);
    p.think_time = Some(ThinkTime {
        min_ms: 3000,
        max_ms: 3000,
    });
    let (tx, rx) = mpsc::channel::<MetricFlush>(256);
    let h = tokio::spawn(run_scenario(
        scenario(&format!("{}/", server.uri())),
        p,
        tx,
        CancellationToken::new(),
    ));
    let flushes = collect(rx).await;
    h.await.unwrap().unwrap();
    assert_signal_contract(&flushes);
    let signals = flushes
        .iter()
        .filter(|f| f.reported_through_second.is_some())
        .count();
    assert!(signals >= 5, "신호가 {signals}개뿐이다");
    assert!(
        flushes
            .iter()
            .any(|f| f.windows.is_empty() && f.reported_through_second.is_some()),
        "창이 없는 flush에 신호가 실리지 않았다"
    );
}

#[tokio::test]
async fn open_loop_signal_contract() {
    let server = server().await;
    let mut p = plan(4);
    p.vus = 0;
    p.target_rps = Some(20);
    p.max_in_flight = Some(20);
    let (tx, rx) = mpsc::channel::<MetricFlush>(256);
    let h = tokio::spawn(run_scenario_open_loop(
        scenario(&format!("{}/", server.uri())),
        p,
        tx,
        CancellationToken::new(),
    ));
    let flushes = collect(rx).await;
    h.await.unwrap().unwrap();
    assert_signal_contract(&flushes);
    assert_eq!(
        flushes.last().unwrap().reported_through_second,
        None,
        "마지막 flush의 값은 None이어야 한다"
    );
}

#[tokio::test]
async fn vu_curve_signal_contract() {
    let server = server().await;
    let mut p = plan(3);
    p.vus = 0;
    p.vu_stages = Some(vec![Stage {
        target: 4,
        duration_seconds: 3,
    }]);
    let (tx, rx) = mpsc::channel::<MetricFlush>(256);
    let h = tokio::spawn(run_scenario_vu_curve(
        scenario(&format!("{}/", server.uri())),
        p,
        tx,
        CancellationToken::new(),
    ));
    let flushes = collect(rx).await;
    h.await.unwrap().unwrap();
    assert_signal_contract(&flushes);
}

async fn slow_server(delay_ms: u64) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_millis(delay_ms)))
        .mount(&server)
        .await;
    server
}

fn has_empty_signal_flush(flushes: &[MetricFlush]) -> bool {
    flushes.iter().any(|f| {
        f.windows.is_empty()
            && f.open_loop_seconds.is_empty()
            && f.active_vu_samples.is_empty()
            && f.reported_through_second.is_some()
    })
}

#[tokio::test]
async fn open_loop_signals_while_only_requests_in_flight() {
    let server = slow_server(4000).await;
    let mut p = plan(1);
    p.vus = 0;
    p.target_rps = Some(5);
    p.max_in_flight = Some(20);
    let (tx, rx) = mpsc::channel::<MetricFlush>(256);
    let h = tokio::spawn(run_scenario_open_loop(
        scenario(&format!("{}/", server.uri())),
        p,
        tx,
        CancellationToken::new(),
    ));
    let flushes = collect(rx).await;
    h.await.unwrap().unwrap();
    assert_signal_contract(&flushes);
    assert!(
        has_empty_signal_flush(&flushes),
        "세 칸이 모두 빈 flush에 신호가 실리지 않았다"
    );
}

#[tokio::test]
async fn vu_curve_signals_while_only_requests_in_flight() {
    let server = slow_server(4000).await;
    let mut p = plan(1);
    p.vus = 0;
    p.vu_stages = Some(vec![Stage {
        target: 2,
        duration_seconds: 1,
    }]);
    let (tx, rx) = mpsc::channel::<MetricFlush>(256);
    let h = tokio::spawn(run_scenario_vu_curve(
        scenario(&format!("{}/", server.uri())),
        p,
        tx,
        CancellationToken::new(),
    ));
    let flushes = collect(rx).await;
    h.await.unwrap().unwrap();
    assert_signal_contract(&flushes);
    assert!(
        has_empty_signal_flush(&flushes),
        "세 칸이 모두 빈 flush에 신호가 실리지 않았다"
    );
}

type Run = tokio::task::JoinHandle<Result<(), handicap_engine::EngineError>>;

/// 세 진입점을 1초짜리 run으로 띄운다.
fn spawn_each(url: &str, tx: impl Fn() -> mpsc::Sender<MetricFlush>) -> Vec<Run> {
    let sc = scenario(url);
    let mut open = plan(1);
    open.vus = 0;
    open.target_rps = Some(50);
    open.max_in_flight = Some(20);
    let mut curve = plan(1);
    curve.vus = 0;
    curve.vu_stages = Some(vec![Stage {
        target: 2,
        duration_seconds: 1,
    }]);
    let stop = CancellationToken::new;
    vec![
        tokio::spawn(run_scenario(sc.clone(), plan(1), tx(), stop())),
        tokio::spawn(run_scenario_open_loop(sc.clone(), open, tx(), stop())),
        tokio::spawn(run_scenario_vu_curve(sc, curve, tx(), stop())),
    ]
}

#[tokio::test]
async fn run_ends_when_the_receiver_is_gone() {
    let server = server().await;
    let runs = spawn_each(&format!("{}/", server.uri()), || mpsc::channel(1).0);
    for h in runs {
        let done = tokio::time::timeout(Duration::from_secs(20), h).await;
        done.expect("run이 끝나지 않는다").unwrap().unwrap();
    }
}

#[tokio::test]
async fn slow_receiver_keeps_the_signal_contract() {
    let server = server().await;
    let rxs = std::cell::RefCell::new(Vec::new());
    let runs = spawn_each(&format!("{}/", server.uri()), || {
        let (tx, rx) = mpsc::channel(1);
        rxs.borrow_mut().push(rx);
        tx
    });
    let readers: Vec<_> = rxs
        .into_inner()
        .into_iter()
        .map(|mut rx| {
            tokio::spawn(async move {
                let mut flushes = Vec::new();
                while let Some(f) = rx.recv().await {
                    flushes.push(f);
                    tokio::time::sleep(Duration::from_millis(700)).await;
                }
                flushes
            })
        })
        .collect();
    for (h, r) in runs.into_iter().zip(readers) {
        let done = tokio::time::timeout(Duration::from_secs(20), h).await;
        done.expect("run이 끝나지 않는다").unwrap().unwrap();
        assert_signal_contract(&r.await.unwrap());
    }
}

/// 첫 flush를 받은 뒤 run(3초)보다 오래 쉬고 나머지를 받는다.
async fn collect_after_stall(mut rx: mpsc::Receiver<MetricFlush>) -> Vec<MetricFlush> {
    let first = rx.recv().await.expect("flush가 없다");
    tokio::time::sleep(Duration::from_millis(3500)).await;
    let mut flushes = vec![first];
    flushes.extend(collect(rx).await);
    flushes
}

/// 부하가 끝나는 때에 플러셔가 `send`에서 막혀 있어도, 그때 쥔 창은 받는 쪽에 닿는다.
#[tokio::test]
async fn flusher_blocked_at_run_end_loses_no_window() {
    let servers = [server().await, server().await, server().await];
    let sc = |i: usize| scenario(&format!("{}/", servers[i].uri()));
    let think = Some(ThinkTime {
        min_ms: 100,
        max_ms: 100,
    });
    let mut closed = plan(3);
    closed.think_time = think;
    let mut open = plan(3);
    open.vus = 0;
    open.target_rps = Some(20);
    open.max_in_flight = Some(20);
    let mut curve = plan(3);
    curve.vus = 0;
    curve.think_time = think;
    curve.vu_stages = Some(vec![Stage {
        target: 2,
        duration_seconds: 3,
    }]);

    let (closed_tx, closed_rx) = mpsc::channel(1);
    let (open_tx, open_rx) = mpsc::channel(1);
    let (curve_tx, curve_rx) = mpsc::channel(1);
    let stop = CancellationToken::new;
    let runs = async {
        tokio::join!(
            run_scenario(sc(0), closed, closed_tx, stop()),
            run_scenario_open_loop(sc(1), open, open_tx, stop()),
            run_scenario_vu_curve(sc(2), curve, curve_tx, stop()),
        )
    };
    let all = async {
        tokio::join!(
            runs,
            collect_after_stall(closed_rx),
            collect_after_stall(open_rx),
            collect_after_stall(curve_rx),
        )
    };
    let ((a, b, c), closed, open, curve) = tokio::time::timeout(Duration::from_secs(20), all)
        .await
        .expect("run이 끝나지 않는다");
    a.unwrap();
    b.unwrap();
    c.unwrap();

    // [closed-loop, open-loop, VU 곡선]
    let mut recorded = [0u64; 3];
    let mut received = [0u64; 3];
    for (i, flushes) in [closed, open, curve].iter().enumerate() {
        assert_signal_contract(flushes);
        recorded[i] = flushes
            .iter()
            .flat_map(|f| &f.windows)
            .map(|w| w.count)
            .sum();
        received[i] = servers[i].received_requests().await.unwrap().len() as u64;
    }
    assert!(received.iter().all(|&n| n > 0), "요청이 없다: {received:?}");
    assert_eq!(recorded, received, "창의 요청 수가 서버가 받은 수와 다르다");
}
