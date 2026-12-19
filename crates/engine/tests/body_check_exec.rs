//! 부하 경로(`execute_step_with`)의 본문 검사 판정 (body-check A1, spec R2·R6).
use std::collections::BTreeMap;

use handicap_engine::{
    CookieJarMode, ErrorClass, ExecOutcome, ExtractMode, HttpStep, ResponseCharset, Scenario, Step,
    TemplateContext, VuClient, execute_step_with,
};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// `assert`·`extract` 줄을 끼운 GET 스텝 하나(`Scenario::from_yaml`을 거쳐 준비된 검사 줄).
fn step(url: &str, assert: &str, extract: &str) -> HttpStep {
    let yaml = format!(
        r#"
version: 1
name: body-check-exec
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

async fn serve(status: u16, body: &str) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/o"))
        .respond_with(ResponseTemplate::new(status).set_body_string(body))
        .mount(&server)
        .await;
    server
}

async fn exec(s: &HttpStep, vars: &BTreeMap<String, String>, mode: ExtractMode) -> ExecOutcome {
    let env = BTreeMap::new();
    let ctx = TemplateContext {
        vars,
        env: &env,
        vu_id: 0,
        iter_id: 0,
        loop_index: None,
    };
    let client = VuClient::new(CookieJarMode::Off).unwrap();
    execute_step_with(&client, s, &ctx, mode)
        .await
        .expect("VU는 살아 있어야 한다(Err 아님)")
}

const CODE_EQ_0000: &str = r#"      - body: { path: $.code, op: eq, value: "0000" }"#;
const EXTRACT_CODE: &str = r#"      - { var: code, from: body, path: "$.code" }"#;
const NO_EXTRACT: &str = "      []";

#[tokio::test]
async fn body_check_fails_200() {
    let srv = serve(200, r#"{"code":"E1001"}"#).await;
    let s = step(&format!("{}/o", srv.uri()), CODE_EQ_0000, NO_EXTRACT);
    let o = exec(&s, &BTreeMap::new(), ExtractMode::Strict).await;
    assert_eq!(o.status, 200);
    assert_eq!(o.error.as_deref(), Some("body check"));
    assert_eq!(o.error_class, Some(ErrorClass::BodyCheck));
    assert_eq!(o.error_kind, None);
}

#[tokio::test]
async fn body_check_passes_200() {
    let srv = serve(200, r#"{"code":"0000"}"#).await;
    let s = step(&format!("{}/o", srv.uri()), CODE_EQ_0000, NO_EXTRACT);
    let o = exec(&s, &BTreeMap::new(), ExtractMode::Strict).await;
    assert_eq!(o.error, None);
    assert_eq!(o.error_class, None);
}

#[tokio::test]
async fn status_failure_skips_body_check() {
    // 통과할 본문 — 상태 코드 판정(상태 코드 줄이 없으니 400 이상은 오류)이 이긴다.
    let srv = serve(500, r#"{"code":"0000"}"#).await;
    let s = step(&format!("{}/o", srv.uri()), CODE_EQ_0000, NO_EXTRACT);
    let o = exec(&s, &BTreeMap::new(), ExtractMode::Strict).await;
    assert_eq!(o.status, 500);
    assert_eq!(o.error_class, Some(ErrorClass::HttpStatus));
    assert_ne!(o.error.as_deref(), Some("body check"));

    // 실패할 본문이어도 상태 코드 실패가 남는다(본문 검사는 하지 않는다).
    let srv = serve(500, r#"{"code":"E1"}"#).await;
    let s = step(&format!("{}/o", srv.uri()), CODE_EQ_0000, NO_EXTRACT);
    let o = exec(&s, &BTreeMap::new(), ExtractMode::Strict).await;
    assert_eq!(o.error_class, Some(ErrorClass::HttpStatus));

    // 상태 코드 줄이 실패해도 같다.
    let srv = serve(201, r#"{"code":"E1"}"#).await;
    let assert = format!("      - status: 200\n{CODE_EQ_0000}");
    let s = step(&format!("{}/o", srv.uri()), &assert, NO_EXTRACT);
    let o = exec(&s, &BTreeMap::new(), ExtractMode::Strict).await;
    assert_eq!(o.error_class, Some(ErrorClass::StatusAssert));
}

#[tokio::test]
async fn body_check_failure_skips_extract() {
    let srv = serve(200, r#"{"code":"E1"}"#).await;
    let s = step(&format!("{}/o", srv.uri()), CODE_EQ_0000, EXTRACT_CODE);
    for mode in [
        ExtractMode::Strict,
        ExtractMode::StrictNoDefaults,
        ExtractMode::Lenient,
    ] {
        let o = exec(&s, &BTreeMap::new(), mode).await;
        assert_eq!(o.error_class, Some(ErrorClass::BodyCheck), "{mode:?}");
        assert!(o.extracted.is_empty(), "{mode:?}: {:?}", o.extracted);
    }
}

#[tokio::test]
async fn body_check_pass_then_extract_reads_same_body() {
    // 본문 검사가 읽은 JSON을 추출이 넘겨받는다 — 결과는 혼자 읽을 때와 같다.
    let srv = serve(200, r#"{"code":"0000","id":"A-9"}"#).await;
    let extract = format!("{EXTRACT_CODE}\n      - {{ var: id, from: body, path: \"$.id\" }}");
    let s = step(&format!("{}/o", srv.uri()), CODE_EQ_0000, &extract);
    for mode in [
        ExtractMode::Strict,
        ExtractMode::StrictNoDefaults,
        ExtractMode::Lenient,
    ] {
        let o = exec(&s, &BTreeMap::new(), mode).await;
        assert_eq!(o.error, None, "{mode:?}");
        assert_eq!(o.extracted.get("code").map(String::as_str), Some("0000"));
        assert_eq!(o.extracted.get("id").map(String::as_str), Some("A-9"));
    }
    // 본문 전체 줄만 있어 JSON을 읽지 않은 경우에도 추출은 혼자 읽는다.
    let whole = r#"      - body: { op: not_contains, value: Exception }"#;
    let s = step(&format!("{}/o", srv.uri()), whole, EXTRACT_CODE);
    let o = exec(&s, &BTreeMap::new(), ExtractMode::Strict).await;
    assert_eq!(o.error, None);
    assert_eq!(o.extracted.get("code").map(String::as_str), Some("0000"));
}

#[tokio::test]
async fn unbound_value_fails_line_vu_survives() {
    let srv = serve(200, r#"{"code":"0000"}"#).await;
    let assert = r#"      - body: { path: $.code, op: eq, value: "{{missing}}" }"#;
    let s = step(&format!("{}/o", srv.uri()), assert, NO_EXTRACT);
    let o = exec(&s, &BTreeMap::new(), ExtractMode::Strict).await;
    assert_eq!(o.error.as_deref(), Some("body check"));
    assert_eq!(o.error_class, Some(ErrorClass::BodyCheck));
}

#[tokio::test]
async fn templated_value_renders_per_request() {
    let srv = serve(200, r#"{"code":"0000"}"#).await;
    let assert = r#"      - body: { path: $.code, op: eq, value: "{{want}}" }"#;
    let s = step(&format!("{}/o", srv.uri()), assert, NO_EXTRACT);
    let mut vars = BTreeMap::new();
    vars.insert("want".to_string(), "0000".to_string());
    let o = exec(&s, &vars, ExtractMode::Strict).await;
    assert_eq!(o.error, None);
    vars.insert("want".to_string(), "0001".to_string());
    let o = exec(&s, &vars, ExtractMode::Strict).await;
    assert_eq!(o.error_class, Some(ErrorClass::BodyCheck));
}

#[tokio::test]
async fn non_json_body_fails_path_lines_including_not_exists() {
    let srv = serve(200, "<html>error</html>").await;
    let assert = r#"      - body: { path: $.error, op: not_exists }"#;
    let s = step(&format!("{}/o", srv.uri()), assert, NO_EXTRACT);
    let o = exec(&s, &BTreeMap::new(), ExtractMode::Strict).await;
    assert_eq!(o.error_class, Some(ErrorClass::BodyCheck));
}

/// 지키는 것: 본문 줄이 없으면 JSON이 아닌 본문도 오류가 아니다. 「본문 줄이 없으면 판정기에 들어가지 않고
/// JSON을 더 읽지 않는다」는 바깥에서 볼 수 없어 크레이트 안 테스트가 센다 — `executor.rs`의
/// `no_body_lines_keeps_the_unseeded_extract_path`·`body_lines_and_extracts_read_json_once`.
#[tokio::test]
async fn no_body_lines_non_json_is_not_error() {
    let srv = serve(200, "<html>not json</html>").await;
    let s = step(&format!("{}/o", srv.uri()), "      []", NO_EXTRACT);
    let o = exec(&s, &BTreeMap::new(), ExtractMode::Strict).await;
    assert_eq!(o.error, None);
    assert_eq!(o.error_class, None);
    // 상태 코드 줄만 있어도 같다.
    let s = step(
        &format!("{}/o", srv.uri()),
        "      - status: 200",
        NO_EXTRACT,
    );
    let o = exec(&s, &BTreeMap::new(), ExtractMode::Strict).await;
    assert_eq!(o.error, None);
}

// ---- 응답 글자 인코딩 (body-check A3, spec R5) ----

fn euc(s: &str) -> Vec<u8> {
    encoding_rs::EUC_KR.encode(s).0.into_owned()
}

/// 경로마다 (본문 바이트, `Content-Type` — `None`이면 헤더 없음)을 돌려주는 응답기.
async fn serve_raw(routes: Vec<(&str, Vec<u8>, Option<&str>)>) -> MockServer {
    let server = MockServer::start().await;
    for (p, body, ct) in routes {
        let t = match ct {
            Some(ct) => ResponseTemplate::new(200).set_body_raw(body, ct),
            None => ResponseTemplate::new(200).set_body_bytes(body),
        };
        Mock::given(method("GET"))
            .and(path(p))
            .respond_with(t)
            .mount(&server)
            .await;
    }
    server
}

const NOT_CONTAINS_ERR: &str = r#"      - body: { op: not_contains, value: "오류" }"#;

#[tokio::test]
async fn euc_kr_header_body_check_counts_only_error_responses() {
    let ct = Some("text/html; charset=euc-kr");
    let srv = serve_raw(vec![
        ("/ok", euc("정상 처리"), ct),
        ("/bad", euc("오류 발생"), ct),
    ])
    .await;
    let ok = step(&format!("{}/ok", srv.uri()), NOT_CONTAINS_ERR, NO_EXTRACT);
    let o = exec(&ok, &BTreeMap::new(), ExtractMode::Strict).await;
    assert_eq!(o.error, None);
    assert_eq!(o.error_class, None);
    let bad = step(&format!("{}/bad", srv.uri()), NOT_CONTAINS_ERR, NO_EXTRACT);
    let o = exec(&bad, &BTreeMap::new(), ExtractMode::Strict).await;
    assert_eq!(o.error.as_deref(), Some("body check"));
    assert_eq!(o.error_class, Some(ErrorClass::BodyCheck));
}

#[tokio::test]
async fn explicit_euc_kr_beats_missing_header() {
    let srv = serve_raw(vec![("/o", euc("오류 발생"), None)]).await;
    let mut s = step(&format!("{}/o", srv.uri()), NOT_CONTAINS_ERR, NO_EXTRACT);
    // 지정 없음: 헤더·<meta> 없음 → 손실 UTF-8(지금 동작) — 깨진 글자에 「오류」가 없어 통과.
    let o = exec(&s, &BTreeMap::new(), ExtractMode::Strict).await;
    assert_eq!(o.error_class, None);
    s.response_charset = Some(ResponseCharset::EucKr);
    let o = exec(&s, &BTreeMap::new(), ExtractMode::Strict).await;
    assert_eq!(o.error_class, Some(ErrorClass::BodyCheck));
}

#[tokio::test]
async fn latin1_header_valid_utf8_unchanged() {
    let srv = serve_raw(vec![(
        "/o",
        "오류 발생".as_bytes().to_vec(),
        Some("text/html; charset=ISO-8859-1"),
    )])
    .await;
    let s = step(&format!("{}/o", srv.uri()), NOT_CONTAINS_ERR, NO_EXTRACT);
    let o = exec(&s, &BTreeMap::new(), ExtractMode::Strict).await;
    assert_eq!(o.error_class, Some(ErrorClass::BodyCheck));
}

#[tokio::test]
async fn euc_kr_json_path_check_passes_extract_unchanged() {
    let json = r#"{"msg":"성공"}"#;
    let srv = serve_raw(vec![
        ("/euc", euc(json), Some("application/json; charset=euc-kr")),
        ("/utf8", json.as_bytes().to_vec(), Some("application/json")),
    ])
    .await;
    let assert = r#"      - body: { path: $.msg, op: eq, value: "성공" }"#;
    let extract = r#"      - { var: msg, from: body, path: "$.msg" }"#;
    // 판정만: 푼 글자로 통과.
    let s = step(&format!("{}/euc", srv.uri()), assert, NO_EXTRACT);
    let o = exec(&s, &BTreeMap::new(), ExtractMode::Strict).await;
    assert_eq!(o.error, None);
    // 같은 스텝에 추출: 추출은 바이트 그대로라 지금처럼 「body not JSON」.
    let s = step(&format!("{}/euc", srv.uri()), assert, extract);
    let o = exec(&s, &BTreeMap::new(), ExtractMode::Strict).await;
    assert_eq!(o.error_class, Some(ErrorClass::Extract), "{:?}", o.error);
    let e = o.error.expect("추출 오류");
    assert!(e.contains("body not JSON"), "{e}");
    // UTF-8 본문이면 옛 길 그대로 — 추출 값 「성공」.
    let s = step(&format!("{}/utf8", srv.uri()), assert, extract);
    let o = exec(&s, &BTreeMap::new(), ExtractMode::Strict).await;
    assert_eq!(o.error, None);
    assert_eq!(o.extracted.get("msg").map(String::as_str), Some("성공"));
}
