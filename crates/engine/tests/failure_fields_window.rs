// 실패 응답 칸 창 집계(body-check B1, spec R3) — 3 진입점·loop·if·parallel·while·보내지 않음·전송 실패에서
// 칸 고른 스텝의 창마다 Σ(코드 건수) + 뽑지 못함 넷 + 그 밖의 값 = error_count, 값 사전은 K개에서 멈춘다.
use handicap_engine::failure_fields::WindowFields;
use handicap_engine::{FailureFieldLimits, MetricFlush, RampDown, RunPlan, Scenario, Slot};
use handicap_engine::{run_scenario, run_scenario_open_loop, run_scenario_vu_curve};
use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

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
        failure_field_limits: FailureFieldLimits::DEFAULT,
        connection_mode: Default::default(),
    }
}

async fn collect_flushes(
    mode: Mode,
    yaml: &str,
    dur_ms: u64,
    limits: FailureFieldLimits,
) -> Vec<MetricFlush> {
    let scenario = Arc::new(Scenario::from_yaml(yaml).unwrap());
    let mut plan = base_plan(dur_ms);
    plan.failure_field_limits = limits;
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
    h.await
        .unwrap()
        .unwrap_or_else(|e| panic!("{mode:?}: run failed: {e}"));
    out
}

async fn server() -> MockServer {
    let s = MockServer::start().await;
    for (p, status, body) in [
        ("/ok", 200, r#"{"code":"0000"}"#),
        ("/a", 500, r#"{"code":"E1","message":"m1"}"#),
        ("/b", 200, r#"{"code":"E2"}"#),
        ("/c", 500, "<html>oops</html>"),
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
const FF: &str = r#"failure_fields: { code: $.code, message: $.message }"#;

/// 칸을 고른 스텝 id.
const FIELD_STEPS: [&str; 5] = [
    "01HX0000000000000000000011", // loop /a — 500 + JSON
    "01HX0000000000000000000021", // if /b — 200 + 본문 검사 실패
    "01HX0000000000000000000031", // parallel /c — 500 + JSON 아님
    "01HX0000000000000000000032", // parallel 닫힌 포트 — 본문 없음
    "01HX0000000000000000000042", // while 보내지 않음 — 본문 없음
];

fn mixed_yaml(base: &str, refused: &str) -> String {
    format!(
        r#"version: 1
name: ffw
variables: {{ etag: "" }}
steps:
  - id: "01HX0000000000000000000010"
    name: rep
    type: loop
    repeat: 2
    do:
      - {{ id: "01HX0000000000000000000011", name: lp-a, type: http, request: {{ method: GET, url: "{base}/a" }}, {FF} }}
      - {{ id: "01HX0000000000000000000012", name: lp-ok, type: http, request: {{ method: GET, url: "{base}/ok" }} }}
  - id: "01HX0000000000000000000020"
    name: cond
    type: if
    cond: {{ left: "1", op: eq, right: "1" }}
    then:
      - {{ id: "01HX0000000000000000000021", name: if-b, type: http, request: {{ method: GET, url: "{base}/b" }}, {CHECK}, {FF} }}
  - id: "01HX0000000000000000000030"
    name: par
    type: parallel
    branches:
      - name: x
        steps:
          - {{ id: "01HX0000000000000000000031", name: px, type: http, request: {{ method: GET, url: "{base}/c" }}, {FF} }}
      - name: y
        steps:
          - {{ id: "01HX0000000000000000000032", name: py, type: http, request: {{ method: GET, url: "{refused}" }}, {FF} }}
  # 조건이 계속 참인 채 회차를 다 쓴 while은 EndIteration으로 그 반복을 끝낸다(ADR-0056) — 맨 뒤에 둔다.
  - id: "01HX0000000000000000000040"
    name: wh
    type: loop
    while: {{ left: "{{{{etag}}}}", op: eq, right: "" }}
    repeat: 2
    do:
      - {{ id: "01HX0000000000000000000041", name: wh-get, type: http, request: {{ method: GET, url: "{base}/ok" }}, extract: [{{ var: etag, from: body, path: "$.etag" }}] }}
      - {{ id: "01HX0000000000000000000042", name: wh-blank, type: http, request: {{ method: GET, url: "{base}/ok?since={{{{etag}}}}" }}, {FF} }}
"#
    )
}

fn fields_sum(f: &WindowFields) -> u64 {
    f.codes.values().map(|c| c.count).sum::<u64>()
        + f.no_body
        + f.not_json
        + f.missing
        + f.not_scalar
        + f.other
}

#[tokio::test]
async fn window_fields_sum_all_modes() {
    let s = server().await;
    let yaml = mixed_yaml(&s.uri(), REFUSED_URL);
    let field_steps: BTreeSet<&str> = FIELD_STEPS.into_iter().collect();
    for mode in [Mode::Closed, Mode::Curve, Mode::Open] {
        let flushes = collect_flushes(mode, &yaml, 2000, FailureFieldLimits::DEFAULT).await;
        let (mut code_values, mut no_body, mut not_json) = (0u64, 0u64, 0u64);
        let mut failed_steps: BTreeSet<&str> = BTreeSet::new();
        for w in flushes.iter().flat_map(|f| f.windows.iter()) {
            let chosen = field_steps.contains(w.step_id.as_str());
            match (&w.failure_fields, chosen, w.error_count) {
                (None, false, _) | (None, true, 0) => {}
                (Some(f), true, n) if n > 0 => {
                    assert_eq!(
                        fields_sum(f),
                        n,
                        "{mode:?} step {} ts {}: {f:?}",
                        w.step_id,
                        w.ts_second
                    );
                    code_values += f.codes.values().map(|c| c.count).sum::<u64>();
                    no_body += f.no_body;
                    not_json += f.not_json;
                    failed_steps.insert(*field_steps.get(w.step_id.as_str()).unwrap());
                }
                (got, _, n) => panic!(
                    "{mode:?} step {} ts {} (칸 {chosen}, 실패 {n}): {got:?}",
                    w.step_id, w.ts_second
                ),
            }
        }
        assert!(code_values > 0, "{mode:?}: 코드 값 없음");
        assert!(no_body > 0, "{mode:?}: 본문 없음 없음");
        assert!(not_json > 0, "{mode:?}: JSON 아님 없음");
        assert_eq!(failed_steps, field_steps, "{mode:?}: 실패 칸 없는 스텝");
        // 값 사전: 코드 E1·E2와 메시지 m1이 한 번씩.
        let mut values: Vec<(String, u32, String)> = flushes
            .iter()
            .flat_map(|f| f.failure_field_values.iter())
            .map(|v| (v.step_id.clone(), v.slot.wire(), v.text.to_string()))
            .collect();
        values.sort();
        assert_eq!(
            values,
            [
                (FIELD_STEPS[0].to_string(), 0, "E1".to_string()),
                (FIELD_STEPS[0].to_string(), 1, "m1".to_string()),
                (FIELD_STEPS[1].to_string(), 0, "E2".to_string()),
            ],
            "{mode:?}"
        );
    }
}

/// 요청마다 다른 코드 글자.
struct Unique(AtomicU64);

impl Respond for Unique {
    fn respond(&self, _req: &Request) -> ResponseTemplate {
        let n = self.0.fetch_add(1, Ordering::SeqCst);
        ResponseTemplate::new(500).set_body_string(format!(r#"{{"code":"U{n}"}}"#))
    }
}

#[tokio::test]
async fn unique_values_fill_dictionary_once_then_other() {
    let s = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/u"))
        .respond_with(Unique(AtomicU64::new(0)))
        .mount(&s)
        .await;
    let step = "01HX0000000000000000000011";
    let yaml = format!(
        "version: 1\nname: uq\nsteps:\n  - {{ id: \"{step}\", name: u, type: http, request: {{ method: GET, url: \"{}/u\" }}, failure_fields: {{ code: $.code }} }}\n",
        s.uri()
    );
    let limits = FailureFieldLimits {
        max_values: 5,
        max_chars: 200,
    };
    let flushes = collect_flushes(Mode::Closed, &yaml, 2000, limits).await;
    let values: Vec<_> = flushes
        .iter()
        .flat_map(|f| f.failure_field_values.iter())
        .collect();
    assert_eq!(values.len(), 5, "{values:?}");
    let ids: BTreeSet<u32> = values.iter().map(|v| v.id).collect();
    assert_eq!(ids, (0..5).collect());
    assert!(
        values
            .iter()
            .all(|v| v.slot == Slot::Code && v.step_id == step)
    );
    let windows: Vec<_> = flushes.iter().flat_map(|f| f.windows.iter()).collect();
    let failures: u64 = windows.iter().map(|w| w.error_count).sum();
    assert!(failures > 5, "실패 {failures}");
    let other: u64 = windows
        .iter()
        .filter_map(|w| w.failure_fields.as_ref())
        .map(|f| f.other)
        .sum();
    assert_eq!(other, failures - 5);
    for w in &windows {
        let f = w.failure_fields.as_ref().expect("모든 요청이 실패");
        assert_eq!(fields_sum(f), w.error_count);
        assert!(
            f.codes
                .values()
                .all(|c| c.count == 1 && c.first_message.is_none())
        );
    }
    // 다섯째 항목(번호 4)이 처음 쓰인 창보다 뒤 창에는 코드 번호가 없다.
    let last_ts = windows
        .iter()
        .filter(|w| w.failure_fields.as_ref().unwrap().codes.contains_key(&4))
        .map(|w| w.ts_second)
        .min()
        .expect("번호 4가 쓰인 창");
    for w in windows.iter().filter(|w| w.ts_second > last_ts) {
        assert!(
            w.failure_fields.as_ref().unwrap().codes.is_empty(),
            "ts {}",
            w.ts_second
        );
    }
}
