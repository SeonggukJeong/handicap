//! 미리 실행(trace) 경로의 본문 검사 판정 (body-check A1, spec R2·R8).
//!
//! trace는 잘리지 않은 전체 바이트로 판정하고, 실패 행의 `error`에 R2 trace 글을 싣는다. 기대값은
//! YAML에 적힌 글자 그대로(렌더한 값은 싣지 않는다). 변수 든 기대값의 풀리지 않은 이름은 행의
//! `unbound_vars`에 더한다.
use std::collections::BTreeMap;
use std::time::Duration;

use handicap_engine::{
    CookieJarMode, ExecOutcome, ExtractMode, HttpStep, HttpTrace, Scenario, Step, TemplateContext,
    TraceOptions, VuClient, execute_step_traced_with, execute_step_with, trace_scenario,
};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn step(url: &str, assert: &str, extract: &str) -> HttpStep {
    let yaml = format!(
        r#"
version: 1
name: body-check-trace
steps:
  - id: "01HX0000000000000000000001"
    name: order
    type: http
    request: {{ method: GET, url: "{url}" }}
    assert:
{assert}
    extract:
{extract}
"#
    );
    let sc = Scenario::from_yaml(&yaml).expect("parses");
    match sc.steps.into_iter().next() {
        Some(Step::Http(h)) => h,
        other => panic!("http 스텝이어야 한다: {other:?}"),
    }
}

async fn serve_bytes(status: u16, body: Vec<u8>) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/o"))
        .respond_with(ResponseTemplate::new(status).set_body_bytes(body))
        .mount(&server)
        .await;
    server
}

async fn serve(status: u16, body: &str) -> MockServer {
    serve_bytes(status, body.as_bytes().to_vec()).await
}

fn vars_of(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

async fn trace(s: &HttpStep, vars: &BTreeMap<String, String>) -> HttpTrace {
    let env = BTreeMap::new();
    let ctx = TemplateContext {
        vars,
        env: &env,
        vu_id: 0,
        iter_id: 0,
        loop_index: None,
    };
    let client = VuClient::new(CookieJarMode::Off).unwrap();
    execute_step_traced_with(&client, s, &ctx, ExtractMode::Strict).await
}

async fn load(s: &HttpStep, vars: &BTreeMap<String, String>) -> ExecOutcome {
    let env = BTreeMap::new();
    let ctx = TemplateContext {
        vars,
        env: &env,
        vu_id: 0,
        iter_id: 0,
        loop_index: None,
    };
    let client = VuClient::new(CookieJarMode::Off).unwrap();
    execute_step_with(&client, s, &ctx, ExtractMode::Strict)
        .await
        .expect("VU는 살아 있어야 한다(Err 아님)")
}

fn line(body: &str) -> String {
    format!("      - body: {body}")
}

const NO_EXTRACT: &str = "      []";

#[tokio::test]
async fn trace_error_text_line_and_value() {
    let srv = serve(200, r#"{"code":"E1001"}"#).await;
    let assert = line(r#"{ path: $.code, op: one_of, value: ["0000", "0001"] }"#);
    let s = step(&format!("{}/o", srv.uri()), &assert, NO_EXTRACT);
    let t = trace(&s, &BTreeMap::new()).await;
    assert_eq!(
        t.error.as_deref(),
        Some(r#"body check #1: $.code "E1001" not in ["0000", "0001"]"#)
    );
    // 둘째 줄이 실패하면 #2, 그 뒤 줄은 보지 않는다.
    let assert = format!(
        "{}\n{}\n{}",
        line(r#"{ path: $.code, op: exists }"#),
        line(r#"{ op: contains, value: "Exception" }"#),
        line(r#"{ path: $.nope, op: exists }"#),
    );
    let s = step(&format!("{}/o", srv.uri()), &assert, NO_EXTRACT);
    let t = trace(&s, &BTreeMap::new()).await;
    assert_eq!(
        t.error.as_deref(),
        Some(r#"body check #2: body does not contain "Exception""#)
    );
}

#[tokio::test]
async fn trace_judges_full_body_over_trace_cap() {
    let mut body = vec![b'a'; 1024 * 1024 + 10 - "NEEDLE".len()];
    body.extend_from_slice(b"NEEDLE");
    assert_eq!(body.len(), 1024 * 1024 + 10);
    let srv = serve_bytes(200, body).await;
    let assert = line(r#"{ op: contains, value: "NEEDLE" }"#);
    let s = step(&format!("{}/o", srv.uri()), &assert, NO_EXTRACT);
    let t = trace(&s, &BTreeMap::new()).await;
    assert_eq!(t.error, None, "잘리지 않은 전체 바이트로 판정해야 한다");
    let resp = t.response.expect("응답");
    assert!(resp.body_truncated, "화면용 본문은 잘린다");
    assert!(!resp.body.contains("NEEDLE"));
    // 부하 경로도 같은 답
    assert_eq!(load(&s, &BTreeMap::new()).await.error, None);
}

#[tokio::test]
async fn trace_collects_unbound_from_check_values() {
    let srv = serve(200, r#"{"code":"0000"}"#).await;
    let assert = line(r#"{ path: $.code, op: eq, value: "{{tok}}" }"#);
    let s = step(&format!("{}/o", srv.uri()), &assert, NO_EXTRACT);
    let t = trace(&s, &BTreeMap::new()).await;
    assert_eq!(t.unbound_vars, vec!["tok".to_string()]);
    assert_eq!(
        t.error.as_deref(),
        Some(r#"body check #1: $.code "0000" != "{{tok}}""#)
    );
    // 요청에서도 쓰인 이름은 한 번만, 요청 쪽 이름이 앞.
    let assert = format!(
        "{}\n{}",
        line(r#"{ path: $.code, op: one_of, value: ["{{tok}}", "{{q}}"] }"#),
        line(r#"{ op: contains, value: "${ENVX}" }"#),
    );
    let s = step(&format!("{}/o?a={{{{q}}}}", srv.uri()), &assert, NO_EXTRACT);
    let t = trace(&s, &BTreeMap::new()).await;
    assert_eq!(
        t.unbound_vars,
        vec!["q".to_string(), "tok".to_string(), "ENVX".to_string()]
    );
}

#[tokio::test]
async fn trace_error_has_no_rendered_value() {
    let srv = serve(200, r#"{"orderId":"A-9"}"#).await;
    let assert = line(r#"{ path: $.orderId, op: eq, value: "{{orderId}}" }"#);
    let s = step(&format!("{}/o", srv.uri()), &assert, NO_EXTRACT);
    let vars = vars_of(&[("orderId", "SECRET-1")]);
    let t = trace(&s, &vars).await;
    let e = t.error.expect("실패");
    assert_eq!(e, r#"body check #1: $.orderId "A-9" != "{{orderId}}""#);
    assert!(!e.contains("SECRET-1"), "{e}");
    assert!(t.unbound_vars.is_empty());
    // 목록 원소도 같다
    let assert = line(r#"{ path: $.orderId, op: one_of, value: ["x", "{{orderId}}"] }"#);
    let s = step(&format!("{}/o", srv.uri()), &assert, NO_EXTRACT);
    let e = trace(&s, &vars).await.error.expect("실패");
    assert!(!e.contains("SECRET-1"), "{e}");
    assert!(e.contains("{{orderId}}"), "{e}");
    // 렌더한 값이 맞으면 통과(렌더는 한다)
    let vars = vars_of(&[("orderId", "A-9")]);
    assert_eq!(trace(&s, &vars).await.error, None);
}

/// 판정 표: (줄들, 본문, 변수). trace 통과/실패 == 부하 통과/실패.
#[tokio::test]
async fn trace_equals_load_verdict() {
    type Row<'a> = (Vec<&'a str>, &'a str, Vec<(&'a str, &'a str)>);
    let rows: Vec<Row> = vec![
        (
            vec![r#"{path: $.code, op: one_of, value: ["0000", "0001"]}"#],
            r#"{"code":"0001"}"#,
            vec![],
        ),
        (
            vec![r#"{path: $.code, op: one_of, value: ["0000", "0001"]}"#],
            r#"{"code":"E1001"}"#,
            vec![],
        ),
        (
            vec![
                r#"{path: $.c, op: one_of, value: ["x", "{{v}}"], ignore_case: true, trim: true}"#,
            ],
            r#"{"c":" abc"}"#,
            vec![("v", "AbC ")],
        ),
        (
            vec![
                r#"{path: $.c, op: one_of, value: ["x", "{{v}}"], ignore_case: true, trim: true}"#,
            ],
            r#"{"c":"abc"}"#,
            vec![],
        ),
        (
            vec![r#"{path: $.code, op: not_one_of, value: ["0000", "0001"]}"#],
            r#"{"code":"0000"}"#,
            vec![],
        ),
        (
            vec![r#"{path: $.error, op: not_exists}"#],
            "<html>err</html>",
            vec![],
        ),
        (vec![r#"{path: $.error, op: not_exists}"#], "{}", vec![]),
        (
            vec![r#"{path: $.error, op: exists}"#],
            r#"{"error":null}"#,
            vec![],
        ),
        (
            vec![r#"{path: "$.a[*]", op: eq, value: "x"}"#],
            r#"{"a":["x","y"]}"#,
            vec![],
        ),
        (
            vec![r#"{path: "$.a[*]", op: eq, value: "y"}"#],
            r#"{"a":["x","y"]}"#,
            vec![],
        ),
        (
            vec![r#"{path: $..x, op: eq, value: "inner"}"#],
            r#"{"a":"{\"x\":\"inner\"}"}"#,
            vec![],
        ),
        (
            vec![r#"{path: $.n, op: eq, value: "1"}"#],
            r#"{"n":1.0}"#,
            vec![],
        ),
        (vec![r#"{path: $.v, op: empty}"#], r#"{"v":[]}"#, vec![]),
        (
            vec![r#"{path: $.v, op: not_empty}"#],
            r#"{"v":"[]"}"#,
            vec![],
        ),
        (vec![r#"{op: not_empty}"#], "[]", vec![]),
        (
            vec![r#"{path: $.n, op: gt, value: 5}"#],
            r#"{"n":"5.5"}"#,
            vec![],
        ),
        (
            vec![r#"{path: $.n, op: gt, value: "{{lim}}"}"#],
            r#"{"n":3}"#,
            vec![("lim", "1")],
        ),
        (
            vec![r#"{path: $.n, op: gt, value: "{{lim}}"}"#],
            r#"{"n":3}"#,
            vec![("lim", "x")],
        ),
        (
            vec![r#"{op: matches, value: "Error\\s+\\d+"}"#],
            "xx Error 42 yy",
            vec![],
        ),
        (
            vec![r#"{op: not_matches, value: "Error\\s+\\d+"}"#],
            "xx Error 42 yy",
            vec![],
        ),
        (
            vec![r#"{path: $.m, op: eq, value: " ok", trim: true}"#],
            r#"{"m":" ok "}"#,
            vec![],
        ),
        (
            vec![r#"{op: not_contains, value: "exception", ignore_case: true}"#],
            "java.lang.Exception",
            vec![],
        ),
        (
            vec![r#"{op: contains, value: "{{t}}", ignore_case: true}"#],
            "id=ABC",
            vec![("t", "abc")],
        ),
        (
            vec![r#"{path: $.a, op: eq, value: "{{x}}"}"#],
            r#"{"a":"a"}"#,
            vec![],
        ),
        (
            vec![r#"{path: $.a, op: eq, value: "{{x}}"}"#],
            r#"{"a":""}"#,
            vec![],
        ),
        (
            vec![r#"{path: $.a, op: ne, value: "{{x}}"}"#],
            r#"{"a":"a"}"#,
            vec![],
        ),
        (
            vec![r#"{path: $.code, op: eq, value: "0000"}"#],
            r#""{\"code\":\"0000\"}""#,
            vec![],
        ),
        (
            vec![
                r#"{path: $.a, op: exists}"#,
                r#"{path: $.a, op: one_of, value: ["x", "{{v}}"]}"#,
                r#"{op: contains, value: "{{w}}"}"#,
            ],
            r#"{"a":"y"}"#,
            vec![("v", "y"), ("w", "\"a\"")],
        ),
        (
            vec![
                r#"{path: $.a, op: exists}"#,
                r#"{path: $.a, op: one_of, value: ["x", "{{v}}"]}"#,
                r#"{op: contains, value: "{{w}}"}"#,
            ],
            r#"{"a":"y"}"#,
            vec![("v", "y"), ("w", "zzz")],
        ),
    ];
    let mut passes = 0;
    let mut fails = 0;
    for (lines, body, vars) in rows {
        let srv = serve(200, body).await;
        let assert = lines.iter().map(|l| line(l)).collect::<Vec<_>>().join("\n");
        let s = step(&format!("{}/o", srv.uri()), &assert, NO_EXTRACT);
        let vars = vars_of(&vars);
        let t = trace(&s, &vars).await;
        let o = load(&s, &vars).await;
        assert_eq!(
            t.error.is_none(),
            o.error.is_none(),
            "{lines:?} / {body}: trace {:?} load {:?}",
            t.error,
            o.error
        );
        if o.error.is_none() {
            passes += 1;
        } else {
            fails += 1;
            assert!(
                t.error.as_deref().unwrap().starts_with("body check #"),
                "{:?}",
                t.error
            );
        }
    }
    assert!(passes >= 10 && fails >= 10, "통과 {passes} 실패 {fails}");
}

#[tokio::test]
async fn matches_value_not_rendered() {
    let srv = serve(200, "{x} {{x}} $x").await;
    for (re, ok) in [
        (r#"\\{\\{x\\}\\}"#, true),
        // 글자 class 안의 `{{x}}`·`${x}` — 렌더했다면 이름이 모일 자리.
        ("[{{x}}]", true),
        ("[${x}]", true),
    ] {
        let assert = line(&format!(r#"{{ op: matches, value: "{re}" }}"#));
        let s = step(&format!("{}/o", srv.uri()), &assert, NO_EXTRACT);
        let t = trace(&s, &BTreeMap::new()).await;
        assert!(t.unbound_vars.is_empty(), "{re}: {:?}", t.unbound_vars);
        assert_eq!(t.error.is_none(), ok, "{re}: {:?}", t.error);
        let assert = line(&format!(r#"{{ op: not_matches, value: "{re}" }}"#));
        let s = step(&format!("{}/o", srv.uri()), &assert, NO_EXTRACT);
        let t = trace(&s, &BTreeMap::new()).await;
        assert!(t.unbound_vars.is_empty(), "{re}: {:?}", t.unbound_vars);
    }
}

#[tokio::test]
async fn trace_string_wrapped_root() {
    let srv = serve(200, r#""{\"code\":\"0000\"}""#).await;
    let assert = line(r#"{ path: $.code, op: eq, value: "0000" }"#);
    let s = step(&format!("{}/o", srv.uri()), &assert, NO_EXTRACT);
    assert_eq!(trace(&s, &BTreeMap::new()).await.error, None);
    // 판정은 실제로 한다 — 다른 값이면 실패
    let assert = line(r#"{ path: $.code, op: eq, value: "0001" }"#);
    let s = step(&format!("{}/o", srv.uri()), &assert, NO_EXTRACT);
    assert_eq!(
        trace(&s, &BTreeMap::new()).await.error.as_deref(),
        Some(r#"body check #1: $.code "0000" != "0001""#)
    );
}

#[tokio::test]
async fn trace_check_pass_then_extract() {
    let srv = serve(200, r#"{"code":"0000","id":"A-9"}"#).await;
    let assert = line(r#"{ path: $.code, op: eq, value: "0000" }"#);
    let extract = r#"      - { var: id, from: body, path: "$.id" }"#;
    let s = step(&format!("{}/o", srv.uri()), &assert, extract);
    let t = trace(&s, &BTreeMap::new()).await;
    assert_eq!(t.error, None);
    assert_eq!(t.extracted.get("id").map(String::as_str), Some("A-9"));
    // 본문 검사가 실패하면 추출하지 않는다
    let assert = line(r#"{ path: $.code, op: eq, value: "1" }"#);
    let s = step(&format!("{}/o", srv.uri()), &assert, extract);
    let t = trace(&s, &BTreeMap::new()).await;
    assert!(t.error.is_some());
    assert!(t.extracted.is_empty(), "{:?}", t.extracted);
}

/// 준비 구간 trace는 요청 렌더의 미바인딩만 보고 보내지 않는다(부하 경로의 엄격 렌더와 같은 결과).
/// 본문 검사 값의 미바인딩은 부하에서도 너그럽게 렌더되므로 보내고 판정한다 — 이름은 행에 남는다.
#[tokio::test]
async fn setup_pass_sends_when_only_check_value_unbound() {
    let srv = serve(200, r#"{"code":"0000"}"#).await;
    let yaml = format!(
        r#"
version: 1
name: setup-check
setup:
  steps:
    - id: "01HX0000000000000000000001"
      name: login
      type: http
      request: {{ method: GET, url: "{}/o" }}
      assert:
        - body: {{ path: $.code, op: ne, value: "{{{{nope}}}}" }}
steps: []
"#,
        srv.uri()
    );
    let sc = Scenario::from_yaml(&yaml).expect("parses");
    let opts = TraceOptions {
        env: BTreeMap::new(),
        max_requests: 10,
        max_wall: Duration::from_secs(10),
        apply_think_time: false,
    };
    let tr = trace_scenario(&sc, &opts).await;
    assert!(!tr.setup_failed, "{tr:?}");
    let row = &tr.steps[0];
    assert!(row.response.is_some(), "보냈어야 한다: {row:?}");
    assert_eq!(row.error, None);
    assert_eq!(row.unbound_vars, vec!["nope".to_string()]);
}

// ---- 응답 글자 인코딩 (body-check A3, spec R5) — 미리 실행 화면 글자 ----

fn euc(s: &str) -> Vec<u8> {
    encoding_rs::EUC_KR.encode(s).0.into_owned()
}

async fn serve_raw(body: Vec<u8>, ct: &str) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/o"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(body, ct))
        .mount(&server)
        .await;
    server
}

#[tokio::test]
async fn trace_body_text_decoded_from_header() {
    let srv = serve_raw(euc("오류 발생"), "text/html; charset=euc-kr").await;
    let assert = line(r#"{ op: not_contains, value: "오류" }"#);
    let s = step(&format!("{}/o", srv.uri()), &assert, NO_EXTRACT);
    let t = trace(&s, &BTreeMap::new()).await;
    let resp = t.response.as_ref().expect("응답");
    assert_eq!(resp.body, "오류 발생");
    assert!(!resp.body_truncated);
    assert_eq!(
        t.error.as_deref(),
        Some(r#"body check #1: body contains "오류""#)
    );
}

/// 화면 글자 풀기(③)는 판정과 별개 — 본문 검사 줄 없는 스텝도 풀린다.
#[tokio::test]
async fn trace_body_text_without_checks_also_decoded() {
    let srv = serve_raw(euc("정상 처리"), "text/html; charset=euc-kr").await;
    let s = step(&format!("{}/o", srv.uri()), NO_EXTRACT, NO_EXTRACT);
    let t = trace(&s, &BTreeMap::new()).await;
    assert_eq!(t.error, None);
    assert_eq!(t.response.expect("응답").body, "정상 처리");
}
