//! 엔진의 VU·도착 실패 로그 줄(`vu failed`·`arrival failed`)에 풀린 값이 나가지 않는다.
//! 진입점 셋(`run_scenario`·`run_scenario_vu_curve`·`run_scenario_open_loop`)을 직접 탄다 —
//! 로그 줄이 진입점마다 따로 있다. 이 파일의 유일한 테스트다 — 전역 subscriber를 한 번만 설치한다.

use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use handicap_engine::{
    MetricFlush, RampDown, RunPlan, Scenario, Stage, run_scenario, run_scenario_open_loop,
    run_scenario_vu_curve,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use tracing_subscriber::EnvFilter;

#[derive(Clone)]
struct Mem(Arc<Mutex<Vec<u8>>>);
impl Write for Mem {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

const SECRET: &str = "SECRET_SHARED_TOKEN_c81d";

fn plan() -> RunPlan {
    RunPlan {
        clock: handicap_engine::RunClock::default(),
        vus: 1,
        ramp_up: Duration::from_secs(0),
        duration: Duration::from_millis(400),
        env: std::collections::BTreeMap::new(),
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
        latency_basis: handicap_engine::LatencyBasis::Header,
        setup_bundles: Vec::new(),
        failure_field_limits: handicap_engine::FailureFieldLimits::DEFAULT,
        connection_mode: Default::default(),
    }
}

#[tokio::test]
async fn engine_failure_logs_carry_no_resolved_value() {
    let buf = Arc::new(Mutex::new(Vec::new()));
    let sink = Mem(buf.clone());
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::new("debug"))
        .with_ansi(false)
        .with_writer(move || sink.clone())
        .init();

    // `:num` 캐스트가 풀린 값(SECRET)을 숫자로 못 바꿔 `CastFailed { value: SECRET }`로 VU가 죽는다.
    let yaml = format!(
        r#"
version: 1
name: bad
variables:
  billing_token: "{SECRET}"
steps:
  - id: bad
    name: bad
    type: http
    request:
      method: POST
      url: "http://127.0.0.1:1/pay"
      body:
        json:
          amount: "{{{{billing_token:num}}}}"
    assert:
      - status: 200
"#
    );
    let scenario = Arc::new(Scenario::from_yaml(&yaml).unwrap());

    let (tx, _rx) = mpsc::channel::<MetricFlush>(1024);
    let _ = run_scenario(scenario.clone(), plan(), tx, CancellationToken::new()).await;

    let mut curve = plan();
    curve.vu_stages = Some(vec![Stage {
        target: 1,
        duration_seconds: 1,
    }]);
    curve.duration = Duration::from_secs(1);
    let (tx, _rx) = mpsc::channel::<MetricFlush>(1024);
    let _ = run_scenario_vu_curve(scenario.clone(), curve, tx, CancellationToken::new()).await;

    let mut open = plan();
    open.target_rps = Some(20);
    open.max_in_flight = Some(2);
    let (tx, _rx) = mpsc::channel::<MetricFlush>(1024);
    let _ = run_scenario_open_loop(scenario, open, tx, CancellationToken::new()).await;

    let text = String::from_utf8(buf.lock().unwrap().clone()).unwrap();
    // 세 줄이 실제로 찍혔다 — 안 찍혔으면 아래 확인이 공허하다.
    let vu_failed = text.lines().filter(|l| l.contains("vu failed")).count();
    assert!(vu_failed >= 2, "closed·curve의 vu failed 줄: {text}");
    assert!(text.contains("arrival failed"), "{text}");
    assert!(
        text.contains("template: cannot cast {{billing_token}} to num"),
        "{text}"
    );
    assert!(!text.contains(SECRET), "풀린 값이 로그에 나왔다: {text}");
}
