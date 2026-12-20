//! 실패한 요청에서만 응답 본문 JSON을 러너에 넘긴다 — `ExecOutcome.failure_body` (body-check B1, spec R2).
use std::collections::BTreeMap;

use handicap_engine::failure_fields::FailureBody;
use handicap_engine::{
    CookieJarMode, ExecOutcome, ExtractMode, HttpStep, Scenario, Step, TemplateContext, VuClient,
    execute_step_with,
};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// `assert`·`extract`·`failure_fields` 줄을 끼운 GET 스텝 하나.
fn step(url: &str, assert: &str, extract: &str, fields: bool) -> HttpStep {
    let ff = if fields {
        "\n    failure_fields: { code: $.code, message: $.message }"
    } else {
        ""
    };
    let yaml = format!(
        r#"
version: 1
name: failure-fields-observe
steps:
  - id: "01HX0000000000000000000001"
    name: order
    type: http
    request: {{ method: GET, url: "{url}" }}
    assert:
{assert}
    extract:
{extract}{ff}
"#
    );
    let sc = Scenario::from_yaml(&yaml).expect("parses");
    match sc.steps.into_iter().next() {
        Some(Step::Http(h)) => h,
        other => panic!("http 스텝이어야 한다: {other:?}"),
    }
}

async fn serve(status: u16, body: &str) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/o"))
        .respond_with(ResponseTemplate::new(status).set_body_string(body))
        .mount(&server)
        .await;
    server
}

async fn exec(s: &HttpStep) -> ExecOutcome {
    let vars = BTreeMap::new();
    let env = BTreeMap::new();
    let ctx = TemplateContext {
        vars: &vars,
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

const CODE_EQ_0000: &str = r#"      - body: { path: $.code, op: eq, value: "0000" }"#;
const NO_ASSERT: &str = "      []";
const NO_EXTRACT: &str = "      []";
const EXTRACT_MISSING: &str = r#"      - { var: v, from: body, path: "$.nope" }"#;

#[tokio::test]
async fn success_has_no_failure_body() {
    let srv = serve(200, r#"{"code":"0000"}"#).await;
    let s = step(&format!("{}/o", srv.uri()), CODE_EQ_0000, NO_EXTRACT, true);
    let o = exec(&s).await;
    assert_eq!(o.error, None);
    assert!(o.failure_body.is_none());
}

#[tokio::test]
async fn no_fields_failure_has_no_failure_body() {
    let srv = serve(500, r#"{"code":"E1"}"#).await;
    let s = step(&format!("{}/o", srv.uri()), NO_ASSERT, NO_EXTRACT, false);
    let o = exec(&s).await;
    assert!(o.error.is_some());
    assert!(o.failure_body.is_none());
}

#[tokio::test]
async fn send_failure_is_no_body() {
    // 닫힌 포트: 리스너를 묶었다가 바로 놓는다.
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let s = step(
        &format!("http://127.0.0.1:{port}/o"),
        NO_ASSERT,
        NO_EXTRACT,
        true,
    );
    let o = exec(&s).await;
    assert_eq!(o.status, 0);
    assert!(matches!(
        o.failure_body.as_deref(),
        Some(FailureBody::NoBody)
    ));
}

#[tokio::test]
async fn status_failure_reads_json() {
    let srv = serve(500, r#"{"code":"E1"}"#).await;
    let s = step(&format!("{}/o", srv.uri()), CODE_EQ_0000, NO_EXTRACT, true);
    let o = exec(&s).await;
    assert!(o.error.is_some());
    match o.failure_body.as_deref() {
        Some(FailureBody::Json(v)) => assert_eq!(v, &serde_json::json!({"code":"E1"})),
        other => panic!("Json이어야 한다: {other:?}"),
    }
}

#[tokio::test]
async fn not_json_body() {
    let srv = serve(500, "<html>oops</html>").await;
    let s = step(&format!("{}/o", srv.uri()), NO_ASSERT, NO_EXTRACT, true);
    let o = exec(&s).await;
    assert!(o.error.is_some());
    assert!(matches!(
        o.failure_body.as_deref(),
        Some(FailureBody::NotJson)
    ));
}

#[tokio::test]
async fn extract_failure_reads_json_again() {
    let srv = serve(200, r#"{"code":"0000","message":"ok"}"#).await;
    let s = step(
        &format!("{}/o", srv.uri()),
        CODE_EQ_0000,
        EXTRACT_MISSING,
        true,
    );
    let o = exec(&s).await;
    assert!(o.error.is_some(), "추출 실패");
    match o.failure_body.as_deref() {
        Some(FailureBody::Json(v)) => {
            assert_eq!(v, &serde_json::json!({"code":"0000","message":"ok"}))
        }
        other => panic!("Json이어야 한다: {other:?}"),
    }
}

#[tokio::test]
async fn body_check_failure_reuses_json() {
    let srv = serve(200, r#"{"code":"E9"}"#).await;
    let s = step(&format!("{}/o", srv.uri()), CODE_EQ_0000, NO_EXTRACT, true);
    let o = exec(&s).await;
    assert_eq!(o.error.as_deref(), Some("body check"));
    match o.failure_body.as_deref() {
        Some(FailureBody::Json(v)) => assert_eq!(v, &serde_json::json!({"code":"E9"})),
        other => panic!("Json이어야 한다: {other:?}"),
    }
}
