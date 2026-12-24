//! usage-fixes 2b — 모든 기록 시각이 `RunPlan.clock` 하나를 따른다.
//! aligned 시계(컨트롤러 시계 기준, PC가 2초 앞선 경우)면 기록한 초는 PC 벽시계보다 약 2초 뒤처진다.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use handicap_engine::{
    LatencyBasis, MetricFlush, RampDown, RunClock, RunPlan, Scenario, Stage, run_scenario,
    run_scenario_open_loop, run_scenario_vu_curve,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, ResponseTemplate};

fn wall_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

fn wall_s() -> i64 {
    wall_ms().div_euclid(1000)
}

fn base_plan(clock: RunClock) -> RunPlan {
    RunPlan {
        vus: 1,
        ramp_up: Duration::ZERO,
        duration: Duration::from_secs(3),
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
        latency_basis: LatencyBasis::Header,
        setup_bundles: Vec::new(),
        clock,
        failure_field_limits: handicap_engine::FailureFieldLimits::DEFAULT,
        connection_mode: Default::default(),
    }
}

fn scenario(url: &str, with_setup: bool) -> Arc<Scenario> {
    let setup = if with_setup {
        format!(
            "setup:\n  steps:\n    - id: 01HX0000000000000000000099\n      name: login\n      type: http\n      request:\n        method: GET\n        url: {url}\n      assert:\n        - status: 200\n"
        )
    } else {
        String::new()
    };
    let yaml = format!(
        "version: 1\nname: rc\n{setup}steps:\n  - id: 01HX0000000000000000000010\n    name: get\n    type: http\n    request:\n      method: GET\n      url: {url}\n    assert:\n      - status: 200\n"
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

async fn collect<F, Fut>(f: F) -> Vec<MetricFlush>
where
    F: FnOnce(mpsc::Sender<MetricFlush>) -> Fut,
    Fut: std::future::Future<Output = handicap_engine::Result<()>> + Send + 'static,
{
    let (tx, mut rx) = mpsc::channel::<MetricFlush>(256);
    let h = tokio::spawn(f(tx));
    let mut flushes = Vec::new();
    while let Some(fl) = rx.recv().await {
        flushes.push(fl);
    }
    h.await.unwrap().unwrap();
    flushes
}

fn aligned() -> RunClock {
    RunClock::new(0, Some(2000))
}

/// 공통 단언 ①②: 모든 초가 `[ws-3, we-1]`, 최소가 `ws-1` 이하(밀리지 않았으면 최소는 `ws`).
fn assert_shifted(secs: &[i64], ws: i64, we: i64, what: &str) {
    assert!(!secs.is_empty(), "{what}: no seconds recorded");
    for s in secs {
        assert!(
            (ws - 3..=we - 1).contains(s),
            "{what}: second {s} outside [{}, {}]",
            ws - 3,
            we - 1
        );
    }
    let min = secs.iter().min().unwrap();
    assert!(*min < ws, "{what}: min {min} not shifted (ws={ws})");
}

/// ③: 같은 키가 두 flush에 나오지 않는다(플러셔가 집계기와 다른 시계로 초를 잡으면 창이 쪼개진다).
fn assert_no_split<K: std::hash::Hash + Eq + std::fmt::Debug>(per_flush: Vec<Vec<K>>, what: &str) {
    let mut seen: HashSet<K> = HashSet::new();
    for keys in per_flush {
        let mut here: HashSet<K> = HashSet::new();
        for k in keys {
            assert!(!seen.contains(&k), "{what}: {k:?} in two flushes");
            here.insert(k);
        }
        seen.extend(here);
    }
}

fn window_checks(flushes: &[MetricFlush], ws: i64, we: i64) {
    let secs: Vec<i64> = flushes
        .iter()
        .flat_map(|f| f.windows.iter().map(|w| w.ts_second))
        .collect();
    assert_shifted(&secs, ws, we, "windows");
    assert_no_split(
        flushes
            .iter()
            .map(|f| {
                f.windows
                    .iter()
                    .map(|w| (w.step_id.clone(), w.ts_second))
                    .collect()
            })
            .collect(),
        "windows",
    );
}

#[tokio::test]
async fn aligned_clock_shifts_window_and_setup_seconds() {
    let server = server().await;
    let sc = scenario(&format!("{}/", server.uri()), true);
    let ws = wall_s();
    let plan = base_plan(aligned());
    let flushes = collect(|tx| run_scenario(sc, plan, tx, CancellationToken::new())).await;
    let we = wall_s();
    let wms = wall_ms();
    window_checks(&flushes, ws, we);
    let done: Vec<i64> = flushes
        .iter()
        .flat_map(|f| f.section_outcomes.iter())
        .filter_map(|o| o.last_done_ms)
        .collect();
    assert!(!done.is_empty(), "setup section recorded a done time");
    for d in done {
        assert!(
            (ws * 1000 - 3000..=we * 1000 - 1000).contains(&d),
            "last_done_ms {d} outside [{}, {}]",
            ws * 1000 - 3000,
            we * 1000 - 1000
        );
        assert!(d <= wms - 1000, "last_done_ms {d} not behind wall {wms}");
    }
}

#[tokio::test]
async fn aligned_clock_shifts_open_loop() {
    let server = server().await;
    let sc = scenario(&format!("{}/", server.uri()), false);
    let mut plan = base_plan(aligned());
    plan.vus = 0;
    plan.target_rps = Some(20);
    plan.max_in_flight = Some(4);
    let ws = wall_s();
    let flushes =
        collect(|tx| run_scenario_open_loop(sc, plan, tx, CancellationToken::new())).await;
    let we = wall_s();
    window_checks(&flushes, ws, we);
    let ol: Vec<i64> = flushes
        .iter()
        .flat_map(|f| f.open_loop_seconds.iter().map(|r| r.ts_second))
        .collect();
    assert_shifted(&ol, ws, we, "open_loop_seconds");
    assert_no_split(
        flushes
            .iter()
            .map(|f| f.open_loop_seconds.iter().map(|r| r.ts_second).collect())
            .collect(),
        "open_loop_seconds",
    );
    let started = flushes[0]
        .open_loop_started_at_ms
        .expect("open-loop flush carries started_at");
    assert!(
        (ws * 1000 - 3000..=ws * 1000 - 1000).contains(&started),
        "open_loop_started_at_ms {started} outside [{}, {}]",
        ws * 1000 - 3000,
        ws * 1000 - 1000
    );
}

#[tokio::test]
async fn aligned_clock_shifts_vu_curve() {
    let server = server().await;
    let sc = scenario(&format!("{}/", server.uri()), false);
    let mut plan = base_plan(aligned());
    plan.vus = 0;
    plan.vu_stages = Some(vec![Stage {
        target: 4,
        duration_seconds: 3,
    }]);
    let ws = wall_s();
    let flushes = collect(|tx| run_scenario_vu_curve(sc, plan, tx, CancellationToken::new())).await;
    let we = wall_s();
    window_checks(&flushes, ws, we);
    let vu: Vec<i64> = flushes
        .iter()
        .flat_map(|f| f.active_vu_samples.iter().map(|s| s.ts_second))
        .collect();
    assert_shifted(&vu, ws, we, "active_vu_samples");
}

#[tokio::test]
async fn default_clock_records_wall_seconds() {
    let server = server().await;
    let sc = scenario(&format!("{}/", server.uri()), false);
    let ws = wall_s();
    let plan = base_plan(RunClock::default());
    let flushes = collect(|tx| run_scenario(sc, plan, tx, CancellationToken::new())).await;
    let we = wall_s();
    let secs: Vec<i64> = flushes
        .iter()
        .flat_map(|f| f.windows.iter().map(|w| w.ts_second))
        .collect();
    assert!(!secs.is_empty());
    for s in secs {
        assert!((ws..=we).contains(&s), "second {s} outside [{ws}, {we}]");
    }
}
