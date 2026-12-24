// 초 창(StepWindow)마다 실패 종류 수가 error_count와 같은지 — 3 진입점·loop·parallel·while·보내지 않음·전송 실패 (A2).
use handicap_engine::{MetricFlush, RampDown, RunPlan, Scenario, run_scenario};
use handicap_engine::{run_scenario_open_loop, run_scenario_vu_curve};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[derive(Clone, Copy, Debug)]
enum Mode {
    Closed,
    Curve,
    Open,
}

fn base_plan(dur_ms: u64) -> RunPlan {
    RunPlan {
        clock: handicap_engine::RunClock::default(),
        vus: 1,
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
        latency_basis: handicap_engine::LatencyBasis::Header,
        setup_bundles: Vec::new(),
        failure_field_limits: handicap_engine::FailureFieldLimits::DEFAULT,
        connection_mode: Default::default(),
    }
}

/// 실행 결과도 함께 돌려준다 — 준비 구간이 실패하는 시나리오만 `Err`(AllVusFailed)를 기대한다.
async fn collect_flushes(
    mode: Mode,
    yaml: &str,
    dur_ms: u64,
) -> (Vec<MetricFlush>, handicap_engine::Result<()>) {
    let scenario = Arc::new(Scenario::from_yaml(yaml).unwrap());
    let mut plan = base_plan(dur_ms);
    if let Mode::Open = mode {
        plan.target_rps = Some(20);
        plan.max_in_flight = Some(4);
    }
    if let Mode::Curve = mode {
        plan.vu_stages = Some(vec![handicap_engine::Stage {
            target: 1,
            duration_seconds: (dur_ms / 1000).max(1) as u32,
        }]);
    }
    let (tx, mut rx) = mpsc::channel::<MetricFlush>(64);
    let cancel = CancellationToken::new();
    let h = match mode {
        Mode::Closed => tokio::spawn(run_scenario(scenario, plan, tx, cancel)),
        Mode::Curve => tokio::spawn(run_scenario_vu_curve(scenario, plan, tx, cancel)),
        Mode::Open => tokio::spawn(run_scenario_open_loop(scenario, plan, tx, cancel)),
    };
    let mut out = Vec::new();
    while let Some(f) = rx.recv().await {
        out.push(f);
    }
    (out, h.await.unwrap())
}

async fn server() -> MockServer {
    let s = MockServer::start().await;
    for (p, status, body) in [
        ("/ok", 200, r#"{"code":"0000"}"#),
        ("/bad", 200, r#"{"code":"E1001"}"#),
        ("/err", 500, ""),
    ] {
        Mock::given(method("GET"))
            .and(path(p))
            .respond_with(ResponseTemplate::new(status).set_body_string(body))
            .mount(&s)
            .await;
    }
    s
}

/// 고정 포트 1 — 포트 0으로 잡았다 놓은 포트는 병렬 테스트의 서버가 가져갈 수 있다.
const REFUSED_URL: &str = "http://127.0.0.1:1/";

const CHECK: &str = r#"assert: [{ body: { path: $.code, op: one_of, value: ["0000"] } }]"#;

fn mixed_yaml(base: &str, refused: &str) -> String {
    format!(
        r#"version: 1
name: fk
variables: {{ etag: "" }}
steps:
  - id: "01HX0000000000000000000010"
    name: rep
    type: loop
    repeat: 2
    do:
      - {{ id: "01HX0000000000000000000011", name: lp-ok, type: http, request: {{ method: GET, url: "{base}/ok" }}, {CHECK} }}
      - {{ id: "01HX0000000000000000000012", name: lp-bad, type: http, request: {{ method: GET, url: "{base}/bad" }}, {CHECK} }}
  - {{ id: "01HX0000000000000000000020", name: err, type: http, request: {{ method: GET, url: "{base}/err" }} }}
  - id: "01HX0000000000000000000030"
    name: par
    type: parallel
    branches:
      - name: x
        steps:
          - {{ id: "01HX0000000000000000000031", name: px, type: http, request: {{ method: GET, url: "{base}/ok" }} }}
      - name: y
        steps:
          - {{ id: "01HX0000000000000000000032", name: py, type: http, request: {{ method: GET, url: "{base}/err" }} }}
  - {{ id: "01HX0000000000000000000050", name: refused, type: http, request: {{ method: GET, url: "{refused}" }} }}
  # refused는 wh보다 앞에 둔다: 조건이 계속 참인 채 회차를 다 쓴 while은 EndIteration으로
  # 그 반복을 끝내(ADR-0056) 뒤 스텝이 돌지 않는다.
  - id: "01HX0000000000000000000040"
    name: wh
    type: loop
    while: {{ left: "{{{{etag}}}}", op: eq, right: "" }}
    repeat: 2
    do:
      - {{ id: "01HX0000000000000000000041", name: wh-get, type: http, request: {{ method: GET, url: "{base}/ok" }}, extract: [{{ var: etag, from: body, path: "$.etag" }}] }}
      - {{ id: "01HX0000000000000000000042", name: wh-blank, type: http, request: {{ method: GET, url: "{base}/ok?since={{{{etag}}}}" }} }}
      - {{ id: "01HX0000000000000000000043", name: wh-bad, type: http, request: {{ method: GET, url: "{base}/bad" }}, {CHECK} }}
"#
    )
}

fn kind_sum(flushes: &[MetricFlush], kind: &str) -> u64 {
    flushes
        .iter()
        .flat_map(|f| f.windows.iter())
        .map(|w| w.failure_kinds.get(kind).copied().unwrap_or(0))
        .sum()
}

#[tokio::test]
async fn window_kinds_sum_to_error_count_all_modes() {
    let s = server().await;
    let yaml = mixed_yaml(&s.uri(), REFUSED_URL);
    for mode in [Mode::Closed, Mode::Curve, Mode::Open] {
        let (flushes, res) = collect_flushes(mode, &yaml, 2000).await;
        res.unwrap_or_else(|e| panic!("{mode:?}: run failed: {e}"));
        let mut windows = 0;
        for w in flushes.iter().flat_map(|f| f.windows.iter()) {
            windows += 1;
            assert_eq!(
                w.failure_kinds.values().sum::<u64>(),
                w.error_count,
                "{mode:?} step {} ts {}: {:?}",
                w.step_id,
                w.ts_second,
                w.failure_kinds
            );
        }
        assert!(windows > 0, "{mode:?}: no windows");
        for kind in ["body_check", "http_status", "blank_var", "connect_refused"] {
            assert!(kind_sum(&flushes, kind) > 0, "{mode:?}: no {kind}");
        }
    }
}

#[tokio::test]
async fn section_and_window_share_words() {
    let s = server().await;
    let step = |id: &str, base: &str| {
        format!(
            r#"{{ id: "{id}", name: n, type: http, request: {{ method: GET, url: "{base}/bad" }}, {CHECK} }}"#
        )
    };
    // 준비 구간 실패.
    let setup_yaml = format!(
        "version: 1\nname: sw\nsetup:\n  steps:\n    - {}\nsteps:\n  - {}\n",
        step("01HX0000000000000000000099", &s.uri()),
        step("01HX0000000000000000000010", &s.uri())
    );
    let (flushes, res) = collect_flushes(Mode::Closed, &setup_yaml, 1000).await;
    assert!(
        matches!(res, Err(handicap_engine::EngineError::AllVusFailed { .. })),
        "{res:?}"
    );
    let mut section: BTreeMap<&str, u64> = BTreeMap::new();
    for st in flushes.iter().flat_map(|f| f.section_step_stats.iter()) {
        for (k, v) in &st.failure_kinds {
            *section.entry(k).or_default() += v;
        }
    }
    assert_eq!(section.keys().copied().collect::<Vec<_>>(), ["body_check"]);
    // 본 스텝 같은 실패.
    let main_yaml = format!(
        "version: 1\nname: sw\nsteps:\n  - {}\n",
        step("01HX0000000000000000000010", &s.uri())
    );
    let (flushes, res) = collect_flushes(Mode::Closed, &main_yaml, 1000).await;
    res.unwrap();
    assert!(kind_sum(&flushes, "body_check") > 0);
    let words: Vec<&str> = flushes
        .iter()
        .flat_map(|f| f.windows.iter())
        .flat_map(|w| w.failure_kinds.keys().copied())
        .collect();
    assert!(words.iter().all(|k| *k == "body_check"), "{words:?}");
}
