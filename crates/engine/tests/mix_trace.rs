//! 흐름 나누기의 미리 실행: 모든 흐름을 선언 순서로 한 번씩, 흐름마다 앞 스텝 → 흐름 → 뒤 스텝
//! (request-mix A1).

use std::collections::BTreeMap;
use std::time::Duration;

use handicap_engine::{
    MAX_FLOW_VARS_BYTES, Scenario, ScenarioTrace, StepTrace, TraceOptions, VarDecl, trace_scenario,
    trace_scenario_rows,
};
use wiremock::matchers::{any, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const MIX: &str = "01HX00000000000000000000M1";
const LOOP: &str = "01HX00000000000000000000L1";

fn opts(max_requests: u32) -> TraceOptions {
    TraceOptions {
        env: BTreeMap::new(),
        max_requests,
        max_wall: Duration::from_secs(30),
        apply_think_time: false,
    }
}

async fn server() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(any())
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    server
}

/// `at` 경로만 따로 응답한다.
async fn respond(server: &MockServer, at: &str, response: ResponseTemplate) {
    Mock::given(path(at))
        .respond_with(response)
        .with_priority(1)
        .mount(server)
        .await;
}

fn slow(ms: u64) -> ResponseTemplate {
    ResponseTemplate::new(200).set_delay(Duration::from_millis(ms))
}

/// 도착 순서의 경로(쿼리 포함).
async fn paths(server: &MockServer) -> Vec<String> {
    server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .map(|r| match r.url.query() {
            Some(q) => format!("{}?{q}", r.url.path()),
            None => r.url.path().to_string(),
        })
        .collect()
}

fn http(base: &str, id: &str, url: &str, extra: &str) -> String {
    format!(
        "{{ id: \"{id}\", name: \"{id}\", type: http, request: {{ method: GET, url: \"{base}{url}\" }}{extra} }}"
    )
}

fn extract(var: &str) -> String {
    format!(", extract: [{{ from: body, var: {var}, path: \"$.{var}\" }}]")
}

/// `before` → `mix`(흐름 a, b) → `after`.
fn yaml(setup: &str, before: &[String], a: &[String], b: &[String], after: &[String]) -> String {
    let mix = format!(
        "{{ id: \"{MIX}\", name: m, type: mix, flows: [{{ name: a, steps: [{}] }}, {{ name: b, steps: [{}] }}] }}",
        a.join(", "),
        b.join(", ")
    );
    let steps: Vec<String> = before
        .iter()
        .cloned()
        .chain([mix])
        .chain(after.iter().cloned())
        .collect();
    format!(
        "version: 1\nname: t\n{setup}steps: [{}]\n",
        steps.join(", ")
    )
}

/// `/pre` → 흐름 a: `/a` · 흐름 b: `/b1`, `/b2` → `/post`.
fn basic(base: &str, setup: &str) -> String {
    yaml(
        setup,
        &[http(base, "pre", "/pre", "")],
        &[http(base, "a", "/a", "")],
        &[http(base, "b1", "/b1", ""), http(base, "b2", "/b2", "")],
        &[http(base, "post", "/post", "")],
    )
}

fn login_setup(base: &str, extra: &str) -> String {
    format!(
        "setup:\n  steps: [{}]\n",
        http(base, "01HX00000000000000000000S1", "/login", extra)
    )
}

fn parse(y: &str) -> Scenario {
    Scenario::from_yaml(y).expect("parses")
}

async fn run(y: &str, max_requests: u32) -> ScenarioTrace {
    trace_scenario(&parse(y), &opts(max_requests)).await
}

fn ids(steps: &[StepTrace]) -> Vec<&str> {
    steps.iter().map(|s| s.step_id.as_str()).collect()
}

fn flows_of(steps: &[StepTrace]) -> Vec<Option<u32>> {
    steps.iter().map(|s| s.flow).collect()
}

#[tokio::test]
async fn runs_every_flow_with_pre_and_post() {
    let server = server().await;
    let base = server.uri();
    let t = run(&basic(&base, &login_setup(&base, "")), 50).await;
    assert_eq!(
        paths(&server).await,
        [
            "/login", "/pre", "/a", "/post", "/pre", "/b1", "/b2", "/post"
        ]
    );
    assert_eq!(
        flows_of(&t.steps),
        [
            None,
            Some(0),
            Some(0),
            Some(0),
            Some(1),
            Some(1),
            Some(1),
            Some(1)
        ]
    );
    assert_eq!(t.flows.iter().map(|f| f.flow).collect::<Vec<_>>(), [0, 1]);
    assert!(t.ok && !t.truncated, "{t:?}");
}

#[tokio::test]
async fn value_from_one_flow_does_not_leak_into_the_next() {
    let server = server().await;
    respond(
        &server,
        "/login",
        ResponseTemplate::new(200).set_body_json(serde_json::json!({ "sess": "s" })),
    )
    .await;
    respond(
        &server,
        "/a",
        ResponseTemplate::new(200).set_body_json(serde_json::json!({ "tok": "t" })),
    )
    .await;
    let base = server.uri();
    let y = yaml(
        &login_setup(&base, &extract("sess")),
        &[],
        &[http(&base, "a", "/a", &extract("tok"))],
        &[http(&base, "b1", "/b1", "")],
        &[http(&base, "post", "/post?s={{sess}}&t={{tok}}", "")],
    );
    let t = run(&y, 50).await;
    assert_eq!(ids(&t.steps)[1..], ["a", "post", "b1", "post"]);
    assert!(t.steps[2].unbound_vars.is_empty(), "{:?}", t.steps[2]);
    assert_eq!(t.steps[4].unbound_vars, ["tok"]);
    assert_eq!(t.flows[0].final_vars["tok"], "t");
    assert!(!t.flows[1].final_vars.contains_key("tok"));
    assert_eq!(t.flows[0].final_vars["sess"], "s");
    assert_eq!(t.flows[1].final_vars["sess"], "s");
    assert_eq!(t.final_vars, t.flows[1].final_vars);
}

#[tokio::test]
async fn cookies_carry_over_between_flows() {
    let server = server().await;
    respond(
        &server,
        "/a",
        ResponseTemplate::new(200).insert_header("set-cookie", "sid=from-a; Path=/"),
    )
    .await;
    let base = server.uri();
    let y = yaml(
        "",
        &[],
        &[http(&base, "a", "/a", "")],
        &[http(&base, "b1", "/b1", "")],
        &[],
    );
    run(&y, 50).await;
    let got = server.received_requests().await.unwrap();
    assert_eq!(got[1].url.path(), "/b1");
    assert_eq!(got[1].headers.get("cookie").unwrap(), "sid=from-a");
}

#[tokio::test]
async fn cap_between_flows_is_truncated() {
    // 요청 상한: 준비 1 + 흐름 0의 3.
    let server_a = server().await;
    let base = server_a.uri();
    let t = run(&basic(&base, &login_setup(&base, "")), 4).await;
    assert!(t.truncated && t.ok, "{t:?}");
    assert_eq!(ids(&t.steps)[1..], ["pre", "a", "post"]);
    assert_eq!(t.flows.len(), 1);

    // 시간 상한: 흐름 0의 마지막 요청 도중에 넘긴다.
    let server_b = server().await;
    respond(&server_b, "/post", slow(600)).await;
    let mut o = opts(50);
    o.max_wall = Duration::from_millis(300);
    let t = trace_scenario(&parse(&basic(&server_b.uri(), "")), &o).await;
    assert!(t.truncated && t.ok, "{t:?}");
    assert_eq!(ids(&t.steps), ["pre", "a", "post"]);
    assert_eq!(t.flows.len(), 1);
}

#[tokio::test]
async fn cap_inside_a_flow_keeps_its_entry() {
    let server = server().await;
    let t = run(&basic(&server.uri(), ""), 5).await;
    assert!(t.truncated, "{t:?}");
    assert_eq!(ids(&t.steps), ["pre", "a", "post", "pre", "b1"]);
    assert_eq!(t.flows.len(), 2);
}

#[tokio::test]
async fn cap_reached_at_end_of_last_flow_is_not_truncated() {
    let server = server().await;
    let t = run(&basic(&server.uri(), ""), 7).await;
    assert!(!t.truncated, "{t:?}");
    assert_eq!(t.steps.len(), 7);
    assert_eq!(t.flows.len(), 2);
}

#[tokio::test]
async fn loop_exhausted_flow_does_not_stop_the_next() {
    let server = server().await;
    let base = server.uri();
    let poll = format!(
        "{{ id: \"{LOOP}\", name: l, type: loop, repeat: 2, while: {{ left: \"1\", op: eq, right: \"1\" }}, do: [{}] }}",
        http(&base, "w", "/w", "")
    );
    let y = yaml(
        "",
        &[],
        &[poll],
        &[http(&base, "b1", "/b1", "")],
        &[http(&base, "post", "/post", "")],
    );
    let t = run(&y, 50).await;
    assert_eq!(paths(&server).await, ["/w", "/w", "/b1", "/post"]);
    assert_eq!(t.flows[0].ended_by_loop.as_deref(), Some(LOOP));
    assert_eq!(t.flows[1].ended_by_loop, None);
    assert_eq!(t.ended_by_loop, None);
}

#[tokio::test]
async fn rows_run_every_flow_per_row() {
    let server = server().await;
    let base = server.uri();
    let y = yaml(
        "",
        &[],
        &[http(&base, "a", "/a?u={{u}}&i=${iter_id}", "")],
        &[http(&base, "b1", "/b1?u={{u}}&i=${iter_id}", "")],
        &[],
    );
    let seeds: Vec<(u64, BTreeMap<String, String>)> = ["x", "y"]
        .iter()
        .enumerate()
        .map(|(i, u)| (i as u64, BTreeMap::from([("u".to_string(), u.to_string())])))
        .collect();
    let rt = trace_scenario_rows(&parse(&y), &opts(50), &seeds).await;
    assert_eq!(
        paths(&server).await,
        ["/a?u=x&i=0", "/b1?u=x&i=0", "/a?u=y&i=1", "/b1?u=y&i=1"]
    );
    assert_eq!(rt.rows.len(), 2);
    for row in &rt.rows {
        assert_eq!(flows_of(&row.trace.steps), [Some(0), Some(1)]);
        assert_eq!(row.trace.flows.len(), 2);
    }
    assert!(rt.ok && !rt.truncated, "{rt:?}");
}

#[tokio::test]
async fn flow_total_excludes_setup() {
    let server = server().await;
    respond(&server, "/login", slow(2000)).await;
    let base = server.uri();
    let t = run(&basic(&base, &login_setup(&base, "")), 50).await;
    assert!(t.total_ms >= 2000, "{t:?}");
    assert_eq!(t.flows.len(), 2);
    assert!(t.flows.iter().all(|f| f.total_ms < 2000), "{t:?}");
}

#[tokio::test]
async fn total_covers_all_flows_without_setup() {
    let server = server().await;
    respond(&server, "/a", slow(200)).await;
    respond(&server, "/b1", slow(200)).await;
    let t = run(&basic(&server.uri(), ""), 50).await;
    assert!(t.total_ms >= 400, "{t:?}");
    assert!(t.flows.iter().all(|f| f.total_ms >= 200), "{t:?}");
}

#[tokio::test]
async fn no_mix_json_has_no_new_keys() {
    let server = server().await;
    let base = server.uri();
    let y = format!(
        "version: 1\nname: t\n{}steps: [{}]\n",
        login_setup(&base, ""),
        http(&base, "a", "/a", "")
    );
    let v = serde_json::to_value(run(&y, 50).await).unwrap();
    assert!(!v.as_object().unwrap().contains_key("flows"), "{v}");
    for row in v["steps"].as_array().unwrap() {
        assert!(!row.as_object().unwrap().contains_key("flow"), "{v}");
    }
}

#[tokio::test]
async fn failure_in_an_earlier_flow_keeps_the_trace_failed() {
    let server = server().await;
    respond(&server, "/a", ResponseTemplate::new(500)).await;
    let t = run(&basic(&server.uri(), ""), 50).await;
    assert_eq!(
        paths(&server).await,
        ["/pre", "/a", "/post", "/pre", "/b1", "/b2", "/post"]
    );
    assert_eq!(t.flows.len(), 2);
    assert!(!t.ok, "{t:?}");
}

const MIB: usize = 1024 * 1024;

/// 요청을 하나도 보내지 않는 흐름(`repeat: 0`).
fn idle_loop() -> String {
    format!(
        "{{ id: \"{LOOP}\", name: l, type: loop, repeat: 0, do: [{}] }}",
        http("http://127.0.0.1:9", "w", "/w", "")
    )
}

/// 큰 문자열 변수 하나를 든 시나리오. YAML로 만들지 않고 값을 바꿔 넣는다.
fn with_big_var(y: &str, bytes: usize) -> Scenario {
    let mut s = parse(y);
    s.variables
        .insert("big".to_string(), VarDecl::Static("x".repeat(bytes)));
    s
}

fn idle_flows(count: usize, bytes: usize) -> Scenario {
    let flows: Vec<String> = (0..count)
        .map(|i| format!("{{ name: f{i}, steps: [{}] }}", idle_loop()))
        .collect();
    with_big_var(
        &format!(
            "version: 1\nname: t\nsteps: [{{ id: \"{MIX}\", name: m, type: mix, flows: [{}] }}]\n",
            flows.join(", ")
        ),
        bytes,
    )
}

#[tokio::test]
async fn empty_flows_stop_at_the_vars_budget() {
    let size = 30 * MIB;
    assert!(2 * size < MAX_FLOW_VARS_BYTES as usize && 3 * size > MAX_FLOW_VARS_BYTES as usize);
    let t = trace_scenario(&idle_flows(5, size), &opts(1)).await;
    assert_eq!(t.flows.len(), 3);
    assert!(t.truncated && t.ok);
}

#[tokio::test]
async fn vars_budget_is_shared_across_rows() {
    let seeds: Vec<(u64, BTreeMap<String, String>)> =
        (0..4).map(|i| (i, BTreeMap::new())).collect();
    let rt = trace_scenario_rows(&idle_flows(2, 30 * MIB), &opts(1), &seeds).await;
    assert_eq!(rt.rows.len(), 2);
    assert_eq!(rt.rows[0].trace.flows.len(), 2);
    assert!(!rt.rows[0].trace.truncated);
    assert_eq!(rt.rows[1].trace.flows.len(), 1);
    assert!(rt.rows[1].trace.truncated && rt.truncated);
}

#[tokio::test]
async fn rows_without_mix_are_not_cut_by_the_vars_budget() {
    let size = 22 * MIB;
    // 세 행의 합이 상한을 넘어, 셌다면 넷째 행이 돌지 않는다.
    assert!(3 * size > MAX_FLOW_VARS_BYTES as usize);
    let s = with_big_var(
        &format!("version: 1\nname: t\nsteps: [{}]\n", idle_loop()),
        size,
    );
    let seeds: Vec<(u64, BTreeMap<String, String>)> =
        (0..4).map(|i| (i, BTreeMap::new())).collect();
    let rt = trace_scenario_rows(&s, &opts(1), &seeds).await;
    assert_eq!(rt.rows.len(), 4);
    assert!(rt.ok && !rt.truncated);
}
