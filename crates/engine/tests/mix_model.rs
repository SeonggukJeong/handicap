//! 흐름 나누기(`type: mix`) 스텝의 모델과 검사 (request-mix A1, ADR-0073).

use std::sync::Arc;
use std::time::Duration;

use handicap_engine::mix::{MAX_FLOW_NAME_CHARS, MAX_FLOWS, contains_mix, main_mix};
use handicap_engine::{
    FailureFieldLimits, LatencyBasis, MetricFlush, RampDown, RunClock, RunPlan, Scenario, Step,
    TraceOptions, collect_failure_fields, run_scenario, trace_scenario,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use wiremock::matchers::any;
use wiremock::{Mock, MockServer, ResponseTemplate};

const A: &str = "01HX00000000000000000000A1";
const Z: &str = "01HX00000000000000000000Z1";
const MIX: &str = "01HX00000000000000000000M1";
const INNER: &str = "01HX00000000000000000000M2";
const C: &str = "01HX00000000000000000000C1";

fn json(s: &str) -> String {
    serde_json::to_string(s).unwrap()
}

fn http_with(id: &str, name: &str, extra: &str) -> String {
    format!(
        "{{ id: \"{id}\", name: {name}, type: http, request: {{ method: GET, url: \"http://x/{name}\" }}{extra} }}"
    )
}

fn http(id: &str, name: &str) -> String {
    http_with(id, name, "")
}

fn flow(name: &str, steps: &[String]) -> String {
    format!("{{ name: {}, steps: [{}] }}", json(name), steps.join(", "))
}

fn mix(id: &str, name: &str, flows: &[String]) -> String {
    format!(
        "{{ id: \"{id}\", name: {name}, type: mix, flows: [{}] }}",
        flows.join(", ")
    )
}

fn scenario_yaml(steps: &[String]) -> String {
    let mut y = String::from("version: 1\nname: t\nsteps:\n");
    for s in steps {
        y.push_str(&format!("  - {s}\n"));
    }
    y
}

/// 앞 스텝 `a`, `mix`, 뒤 스텝 `z`.
fn mix_yaml(flows: &str) -> String {
    scenario_yaml(&[
        http(A, "a"),
        format!("{{ id: \"{MIX}\", name: 하는 일, type: mix, flows: [{flows}] }}"),
        http(Z, "z"),
    ])
}

fn one(name: &str) -> String {
    flow(name, &[http(C, "c")])
}

fn many(n: usize) -> String {
    (0..n)
        .map(|i| one(&format!("흐름{i}")))
        .collect::<Vec<_>>()
        .join(", ")
}

fn err_of(yaml: &str) -> String {
    Scenario::from_yaml(yaml)
        .expect_err("거절해야 한다")
        .to_string()
}

#[test]
fn two_flows_round_trip() {
    let y = mix_yaml(&[one("목록 보기"), one("구매")].join(", "));
    let first = Scenario::from_yaml(&y).unwrap();
    let again = Scenario::from_yaml(&first.to_yaml().unwrap()).unwrap();
    assert_eq!(first, again);
    let Step::Mix(m) = &first.steps[1] else {
        panic!("mix");
    };
    let names: Vec<&str> = m.flows.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["목록 보기", "구매"]);
    assert_eq!(first.steps[1].id(), MIX);
    assert_eq!(first.steps[1].name(), "하는 일");
}

#[test]
fn contains_and_main_mix() {
    let sc = Scenario::from_yaml(&mix_yaml(&one("x"))).unwrap();
    assert!(contains_mix(&sc.steps));
    let (at, m) = main_mix(&sc.steps).unwrap();
    assert_eq!((at, m.id.as_str()), (1, MIX));

    let plain = Scenario::from_yaml(&scenario_yaml(&[http(A, "a")])).unwrap();
    assert!(!contains_mix(&plain.steps));
    assert!(main_mix(&plain.steps).is_none());

    // 깊이까지 보는 것은 `contains_mix`뿐이다(스텝 템플릿처럼 검사를 거치지 않은 트리).
    let nested: Scenario = serde_yaml::from_str(&scenario_yaml(&[format!(
        "{{ id: \"{C}\", name: l, type: loop, repeat: 1, do: [{}] }}",
        mix(INNER, "m", &[one("x")])
    )]))
    .unwrap();
    assert!(contains_mix(&nested.steps));
    assert!(main_mix(&nested.steps).is_none());
}

#[test]
fn rejects_bad_flows() {
    let long = "가".repeat(MAX_FLOW_NAME_CHARS + 1);
    let cases: Vec<(String, &str)> = vec![
        (String::new(), "흐름은 1개 이상 50개 이하여야 합니다"),
        (many(MAX_FLOWS + 1), "흐름은 1개 이상 50개 이하여야 합니다"),
        (one("   "), "1번째 흐름의 이름이 비어 있습니다"),
        (
            [one("x"), one(&long)].join(", "),
            "2번째 흐름의 이름은 100자 이하여야 합니다",
        ),
        (
            one("a\u{202E}b"),
            "1번째 흐름의 이름에 쓸 수 없는 글자(제어·방향 제어·줄 구분 문자)가 있습니다",
        ),
        (
            [one("같음"), one("다름"), one("같음")].join(", "),
            "1번째와 3번째 흐름의 이름이 같습니다",
        ),
        (
            [one("x"), flow("y", &[])].join(", "),
            "2번째 흐름에 스텝이 없습니다",
        ),
    ];
    for (flows, reason) in cases {
        assert_eq!(
            err_of(&mix_yaml(&flows)),
            format!("흐름 나누기 오류 — 스텝 「하는 일」({MIX}): {reason}")
        );
    }
    assert_eq!((MAX_FLOWS, MAX_FLOW_NAME_CHARS), (50, 100));
    Scenario::from_yaml(&mix_yaml(&many(MAX_FLOWS))).unwrap();
    Scenario::from_yaml(&mix_yaml(&one(&"가".repeat(MAX_FLOW_NAME_CHARS)))).unwrap();
}

/// 중첩·둘째 `mix`를 만든 시나리오와 사유.
fn nesting_cases() -> Vec<(Vec<String>, &'static str)> {
    const NESTED: &str =
        "맨 위 본 스텝에만 둘 수 있습니다(반복·조건·동시·다른 흐름 안에는 둘 수 없습니다)";
    let inner = mix(INNER, "안쪽", &[one("x")]);
    let cond = "{ left: a, op: eq, right: b }";
    let in_loop = format!("{{ id: \"{C}\", name: l, type: loop, repeat: 1, do: [{inner}] }}");
    let h = http(A, "h");
    vec![
        (vec![in_loop.clone()], NESTED),
        (
            vec![format!(
                "{{ id: \"{C}\", name: i, type: if, cond: {cond}, then: [{inner}] }}"
            )],
            NESTED,
        ),
        (
            vec![format!(
                "{{ id: \"{C}\", name: i, type: if, cond: {cond}, then: [{h}], elif: [{{ cond: {cond}, then: [{inner}] }}] }}"
            )],
            NESTED,
        ),
        (
            vec![format!(
                "{{ id: \"{C}\", name: i, type: if, cond: {cond}, then: [{h}], else: [{inner}] }}"
            )],
            NESTED,
        ),
        (
            vec![format!(
                "{{ id: \"{C}\", name: p, type: parallel, branches: [{{ name: b, steps: [{inner}] }}] }}"
            )],
            NESTED,
        ),
        (
            vec![mix(MIX, "바깥", &[flow("f", std::slice::from_ref(&inner))])],
            NESTED,
        ),
        (vec![mix(MIX, "바깥", &[flow("f", &[in_loop])])], NESTED),
        (
            vec![mix(MIX, "바깥", &[one("x")]), inner],
            "시나리오에 하나만 둘 수 있습니다",
        ),
    ]
}

#[test]
fn rejects_nested_and_second_mix() {
    for (steps, reason) in nesting_cases() {
        let y = scenario_yaml(&steps);
        assert_eq!(
            err_of(&y),
            format!("흐름 나누기 오류 — 스텝 「안쪽」({INNER}): {reason}"),
            "{y}"
        );
    }
}

#[test]
fn setup_mix_is_rejected_by_the_http_only_rule_first() {
    let y = format!(
        "version: 1\nname: t\nsetup:\n  steps:\n    - {}\nsteps:\n  - {}\n",
        mix(INNER, "m", &[one("x")]),
        http(A, "a")
    );
    let e = err_of(&y);
    assert!(!e.starts_with("흐름 나누기 오류"), "{e}");
    assert!(e.contains(INNER), "{e}");
}

#[test]
fn unknown_keys_rejected() {
    let step_key = scenario_yaml(&[format!(
        "{{ id: \"{MIX}\", name: m, type: mix, weight: 1, flows: [{}] }}",
        one("x")
    )]);
    assert!(Scenario::from_yaml(&step_key).is_err());
    let flow_key = mix_yaml(&format!(
        "{{ name: x, weight: 1, steps: [{}] }}",
        http(C, "c")
    ));
    assert!(Scenario::from_yaml(&flow_key).is_err());
}

fn regex_http(id: &str, n: usize) -> String {
    let lines = vec!["{ body: { op: matches, value: x } }"; n].join(", ");
    http_with(id, "r", &format!(", assert: [{lines}]"))
}

#[test]
fn body_checks_inside_flows_are_prepared() {
    let bad = http_with(
        C,
        "c",
        ", assert: [{ body: { op: matches, value: \"(\" } }]",
    );
    let e = err_of(&mix_yaml(&[one("x"), flow("y", &[bad])].join(", ")));
    assert!(e.starts_with("본문 검사 오류"), "{e}");

    let flows = |a, b| {
        mix_yaml(
            &[
                flow("x", &[regex_http(C, a)]),
                flow("y", &[regex_http(INNER, b)]),
            ]
            .join(", "),
        )
    };
    let e = err_of(&flows(33, 32));
    assert!(e.contains("64개까지") && e.contains("지금 65개"), "{e}");
    Scenario::from_yaml(&flows(32, 32)).unwrap();
}

#[test]
fn refresh_and_failure_fields_see_flow_steps() {
    let ff = ", failure_fields: { code: $.code }";
    let y = scenario_yaml(&[
        http_with(A, "a", ff),
        mix(
            MIX,
            "m",
            &[
                flow("x", &[http_with(C, "c", ff)]),
                flow("y", &[http_with(INNER, "d", ff)]),
            ],
        ),
        http_with(Z, "z", ff),
    ]);
    let sc = Scenario::from_yaml(&y).unwrap();
    let ids: Vec<&str> = collect_failure_fields(&sc.steps)
        .iter()
        .map(|(id, _)| *id)
        .collect();
    assert_eq!(ids, [A, C, INNER, Z]);
}

/// `from_yaml`을 거치지 않고 만든 중첩 `mix`는 조용히 건너뛰지 않고 같은 글의 오류 행이 된다.
#[tokio::test]
async fn trace_reports_nested_mix_as_an_error_row() {
    let sc: Scenario = serde_yaml::from_str(&scenario_yaml(&[format!(
        "{{ id: \"{C}\", name: l, type: loop, repeat: 1, do: [{}] }}",
        mix(INNER, "안쪽", &[one("x")])
    )]))
    .unwrap();
    let t = trace_scenario(
        &sc,
        &TraceOptions {
            env: Default::default(),
            max_requests: 10,
            max_wall: Duration::from_secs(5),
            apply_think_time: false,
        },
    )
    .await;
    assert!(!t.ok);
    assert_eq!(t.steps.len(), 1);
    assert_eq!(t.steps[0].step_id, INNER);
    let e = t.steps[0].error.as_deref().unwrap();
    assert!(e.contains("맨 위 본 스텝에만"), "{e}");
}

/// 부하 실행 경로도 검사를 거치지 않은 중첩 `mix`를 조용히 건너뛰지 않는다.
#[tokio::test]
async fn load_run_fails_on_nested_mix() {
    let server = MockServer::start().await;
    Mock::given(any())
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    let step = http(C, "c").replace("http://x", &server.uri());
    let sc: Scenario = serde_yaml::from_str(&scenario_yaml(&[format!(
        "{{ id: \"{Z}\", name: l, type: loop, repeat: 1, do: [{}] }}",
        mix(INNER, "안쪽", &[flow("x", &[step])])
    )]))
    .unwrap();
    let plan = RunPlan {
        clock: RunClock::default(),
        vus: 1,
        ramp_up: Duration::ZERO,
        duration: Duration::from_millis(200),
        env: Default::default(),
        loop_breakdown_cap: 0,
        vu_offset: 0,
        shard_index: 0,
        data_bindings: vec![],
        http_timeout: Duration::from_secs(5),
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
        failure_field_limits: FailureFieldLimits::DEFAULT,
        connection_mode: Default::default(),
    };
    let (tx, mut rx) = mpsc::channel::<MetricFlush>(64);
    let run = tokio::spawn(run_scenario(
        Arc::new(sc),
        plan,
        tx,
        CancellationToken::new(),
    ));
    while rx.recv().await.is_some() {}
    let e = run.await.unwrap().expect_err("실패해야 한다").to_string();
    assert!(e.contains("맨 위 본 스텝에만"), "{e}");
    assert_eq!(server.received_requests().await.unwrap().len(), 0);
}
