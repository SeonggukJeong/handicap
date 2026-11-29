use std::sync::Arc;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use handicap_controller::dispatcher::NoopDispatcher;
use handicap_controller::grpc::coordinator::CoordinatorState;
use handicap_controller::{app, store};
use serde_json::{Value, json};
use tower::ServiceExt;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn make_app(db: store::Db) -> axum::Router {
    let coord = CoordinatorState::new(db.clone());
    app::router(app::AppState {
        db: db.clone(),
        coord,
        dispatcher: Arc::new(NoopDispatcher),
        ui_dir: None,
        settings: handicap_controller::settings::SettingsState::build(
            &std::collections::HashMap::new(),
            &[],
        ),
        scheduler_tz: chrono_tz::UTC,
        monitor: handicap_controller::monitor::MonitorSupervisor::default(),
    })
}

async fn send_raw(
    app: &axum::Router,
    m: Method,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, String) {
    let builder = Request::builder().method(m).uri(uri);
    let req = match body {
        Some(b) => builder
            .header("content-type", "application/json")
            .body(Body::from(b.to_string()))
            .unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    };
    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, String::from_utf8_lossy(&bytes).into_owned())
}

async fn send(
    app: &axum::Router,
    m: Method,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let (s, t) = send_raw(app, m, uri, body).await;
    (s, serde_json::from_str(&t).unwrap_or(Value::Null))
}

async fn new_app() -> axum::Router {
    make_app(store::connect("sqlite::memory:").await.unwrap())
}

fn put_body(url: &str, token: Option<&str>) -> Value {
    let mut b = json!({"base_url": url, "node_cores": null, "poll_seconds": 5});
    if let Some(t) = token {
        b["token"] = json!(t);
    }
    b
}

async fn put_conn(app: &axum::Router, body: Value) -> (StatusCode, Value) {
    send(app, Method::PUT, "/api/jennifer/connection", Some(body)).await
}

fn domain_list() -> Value {
    json!({"result": [{"domainId": 10000, "name": "테스트서비스A",
        "instanceCount": {"total": 3, "live": 2}}]})
}

#[tokio::test]
async fn get_unregistered() {
    let app = new_app().await;
    let (s, v) = send(&app, Method::GET, "/api/jennifer/connection", None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v, json!({"registered": false}));
}

#[tokio::test]
async fn put_creates_and_get_returns_without_token() {
    let app = new_app().await;
    let (s, put_v) = put_conn(&app, put_body("http://j1.test:7900", Some("tok-test-1"))).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(put_v["registered"], true);
    let (s, text) = send_raw(&app, Method::GET, "/api/jennifer/connection", None).await;
    assert_eq!(s, StatusCode::OK);
    assert!(!text.contains("tok-test-1"), "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert!(!v.as_object().unwrap().contains_key("token"));
    assert_eq!(
        v,
        json!({
            "registered": true,
            "id": v["id"],
            "name": "Jennifer",
            "base_url": "http://j1.test:7900",
            "node_cores": null,
            "poll_seconds": 5,
            "baselines": {}
        })
    );
    assert!(v["id"].is_i64());
    let (_, put_text) = send_raw(
        &app,
        Method::PUT,
        "/api/jennifer/connection",
        Some(put_body("http://j1.test:7900", None)),
    )
    .await;
    assert!(!put_text.contains("tok-test-1"));
}

#[tokio::test]
async fn first_put_response_text_has_no_token() {
    let app = new_app().await;
    let (s, text) = send_raw(
        &app,
        Method::PUT,
        "/api/jennifer/connection",
        Some(put_body("http://j1.test:7900", Some("tok-test-1"))),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert!(!text.contains("tok-test-1"), "{text}");
}

#[tokio::test]
async fn put_connection_keeps_baselines() {
    let app = new_app().await;
    put_conn(&app, put_body("http://j1.test:7900", Some("tok-test-1"))).await;
    send(
        &app,
        Method::PUT,
        "/api/jennifer/baselines",
        Some(json!({"10000": {"mem_request_mb": 2048}})),
    )
    .await;
    let mut b = put_body("http://j1.test:7900", None);
    b["poll_seconds"] = json!(30);
    let (s, v) = put_conn(&app, b).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["baselines"], json!({"10000": {"mem_request_mb": 2048}}));
    let (_, g) = send(&app, Method::GET, "/api/jennifer/connection", None).await;
    assert_eq!(g["baselines"], json!({"10000": {"mem_request_mb": 2048}}));
}

#[tokio::test]
async fn put_first_time_requires_token() {
    let app = new_app().await;
    let (s, v) = put_conn(&app, put_body("http://j1.test:7900", None)).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert!(v["error"].is_string());
    let (_, g) = send(&app, Method::GET, "/api/jennifer/connection", None).await;
    assert_eq!(g, json!({"registered": false}));
}

#[tokio::test]
async fn put_same_url_without_token_keeps_token() {
    let jen = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/domain"))
        .and(header("Authorization", "Bearer tok-test-1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(domain_list()))
        .mount(&jen)
        .await;
    let app = new_app().await;
    let (s, _) = put_conn(&app, put_body(&jen.uri(), Some("tok-test-1"))).await;
    assert_eq!(s, StatusCode::OK);
    let mut b = put_body(&jen.uri(), None);
    b["poll_seconds"] = json!(10);
    let (s, v) = put_conn(&app, b).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["poll_seconds"], 10);
    let (s, _) = send(&app, Method::GET, "/api/jennifer/domains", None).await;
    assert_eq!(s, StatusCode::OK);
}

#[tokio::test]
async fn put_changed_url_requires_token() {
    let app = new_app().await;
    put_conn(&app, put_body("http://j1.test:7900", Some("tok-test-1"))).await;
    let (s, _) = put_conn(&app, put_body("http://j2.test:7900", None)).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (_, g) = send(&app, Method::GET, "/api/jennifer/connection", None).await;
    assert_eq!(g["base_url"], "http://j1.test:7900");
}

#[tokio::test]
async fn put_node_cores_null_clears() {
    let app = new_app().await;
    let mut b = put_body("http://j1.test:7900", Some("tok-test-1"));
    b["node_cores"] = json!(8);
    put_conn(&app, b).await;
    let (_, g) = send(&app, Method::GET, "/api/jennifer/connection", None).await;
    assert_eq!(g["node_cores"], 8);
    put_conn(&app, put_body("http://j1.test:7900", None)).await;
    let (_, g) = send(&app, Method::GET, "/api/jennifer/connection", None).await;
    assert!(g.as_object().unwrap()["node_cores"].is_null());
}

#[tokio::test]
async fn put_validates() {
    let app = new_app().await;
    let base = || put_body("http://j1.test:7900", Some("tok-test-1"));
    let mut cases: Vec<Value> = Vec::new();
    for p in [4, 61] {
        let mut b = base();
        b["poll_seconds"] = json!(p);
        cases.push(b);
    }
    for n in [0, 1025] {
        let mut b = base();
        b["node_cores"] = json!(n);
        cases.push(b);
    }
    cases.push(put_body("not a url", Some("tok-test-1")));
    cases.push(put_body("http://j1.test:7900/path", Some("tok-test-1")));
    cases.push(put_body("http://j1.test:7900", Some("")));
    cases.push(put_body("http://j1.test:7900", Some("토큰")));
    cases.push(put_body("http://j1.test:7900", Some(&"a".repeat(4097))));
    cases.push(put_body("http://j1.test:7900", Some("tok\u{7f}x")));
    cases.push(put_body("http://j1.test:7900", Some("tok\u{1}x")));
    cases.push(put_body("http://j1.test:7900", Some("tok\nx")));
    for b in cases {
        let (s, v) = put_conn(&app, b.clone()).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{b}");
        assert!(v["error"].is_string());
    }
    let (_, g) = send(&app, Method::GET, "/api/jennifer/connection", None).await;
    assert_eq!(g, json!({"registered": false}));
}

#[tokio::test]
async fn put_wrong_types_are_422() {
    let app = new_app().await;
    let mut a = put_body("http://j1.test:7900", Some("tok-test-1"));
    a["poll_seconds"] = json!("5");
    let mut b = put_body("http://j1.test:7900", Some("tok-test-1"));
    b["node_cores"] = json!(-1);
    let mut c = put_body("http://j1.test:7900", Some("tok-test-1"));
    c["extra"] = json!(1);
    for body in [a, b, c] {
        let (s, _) = put_conn(&app, body.clone()).await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    }
}

#[tokio::test]
async fn put_normalizes_trailing_slash() {
    let app = new_app().await;
    let (s, _) = put_conn(&app, put_body("http://h:1/", Some("tok-test-1"))).await;
    assert_eq!(s, StatusCode::OK);
    let (_, g) = send(&app, Method::GET, "/api/jennifer/connection", None).await;
    assert_eq!(g["base_url"], "http://h:1");
    let (s, _) = put_conn(&app, put_body("http://h:1", None)).await;
    assert_eq!(s, StatusCode::OK);
}

#[tokio::test]
async fn baselines_put_merges_and_validates() {
    let app = new_app().await;
    put_conn(&app, put_body("http://j1.test:7900", Some("tok-test-1"))).await;
    let (s, v) = send(
        &app,
        Method::PUT,
        "/api/jennifer/baselines",
        Some(json!({"10000": {"mem_request_mb": 2048}})),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v, json!({"baselines": {"10000": {"mem_request_mb": 2048}}}));
    let (s, v) = send(
        &app,
        Method::PUT,
        "/api/jennifer/baselines",
        Some(json!({"10001": {"cpu_limit_m": 500}})),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(
        v,
        json!({"baselines": {"10000": {"mem_request_mb": 2048}, "10001": {"cpu_limit_m": 500}}})
    );
    let (_, g) = send(&app, Method::GET, "/api/jennifer/connection", None).await;
    assert_eq!(g["baselines"], v["baselines"]);

    for bad in [0u64, 10_000_001] {
        let (s, _) = send(
            &app,
            Method::PUT,
            "/api/jennifer/baselines",
            Some(json!({"10000": {"mem_request_mb": bad}})),
        )
        .await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{bad}");
    }
    for bad in [
        json!({"abc": {"mem_request_mb": 1}}),
        json!({"+10000": {"mem_request_mb": 1}}),
        json!({"010000": {"mem_request_mb": 1}}),
        json!({"01": {"mem_request_mb": 1}}),
        json!({"-0": {"mem_request_mb": 1}}),
        json!({" 1": {"mem_request_mb": 1}}),
        json!({"10000": {"mem_request_mb": "x"}}),
        json!({"10000": {"nope": 1}}),
    ] {
        let (s, _) = send(
            &app,
            Method::PUT,
            "/api/jennifer/baselines",
            Some(bad.clone()),
        )
        .await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{bad}");
    }
    let (_, g) = send(&app, Method::GET, "/api/jennifer/connection", None).await;
    assert_eq!(g["baselines"], v["baselines"]);
}

#[tokio::test]
async fn baselines_put_rejects_non_positive_keys() {
    let app = new_app().await;
    put_conn(&app, put_body("http://j1.test:7900", Some("tok-test-1"))).await;
    for key in ["0", "-5"] {
        let (s, _) = send(
            &app,
            Method::PUT,
            "/api/jennifer/baselines",
            Some(json!({ key: {"mem_request_mb": 1} })),
        )
        .await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{key}");
    }
    let (_, g) = send(&app, Method::GET, "/api/jennifer/connection", None).await;
    assert_eq!(g["baselines"], json!({}));
}

#[tokio::test]
async fn baselines_put_caps_domain_count() {
    let app = new_app().await;
    put_conn(&app, put_body("http://j1.test:7900", Some("tok-test-1"))).await;
    let full: serde_json::Map<String, Value> = (1..=1024)
        .map(|i| (i.to_string(), json!({"mem_request_mb": 1})))
        .collect();
    let (s, _) = send(
        &app,
        Method::PUT,
        "/api/jennifer/baselines",
        Some(Value::Object(full)),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let (_, before) = send(&app, Method::GET, "/api/jennifer/connection", None).await;
    assert_eq!(before["baselines"].as_object().unwrap().len(), 1024);

    let (s, v) = send(
        &app,
        Method::PUT,
        "/api/jennifer/baselines",
        Some(json!({"1025": {"mem_request_mb": 1}})),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert_eq!(v["error"], "기준선은 도메인 1,024개까지 저장할 수 있습니다");
    let (_, g) = send(&app, Method::GET, "/api/jennifer/connection", None).await;
    assert_eq!(g["baselines"], before["baselines"]);

    let (s, v) = send(
        &app,
        Method::PUT,
        "/api/jennifer/baselines",
        Some(json!({"1": {"cpu_limit_m": 500}})),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "있는 도메인 바꾸기");
    assert_eq!(v["baselines"]["1"], json!({"cpu_limit_m": 500}));
    assert_eq!(v["baselines"].as_object().unwrap().len(), 1024);

    let (s, v) = send(
        &app,
        Method::PUT,
        "/api/jennifer/baselines",
        Some(json!({"2": {}})),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "도메인 지우기");
    assert_eq!(v["baselines"].as_object().unwrap().len(), 1023);
}

#[tokio::test]
async fn baselines_put_without_connection_404() {
    let app = new_app().await;
    let (s, _) = send(
        &app,
        Method::PUT,
        "/api/jennifer/baselines",
        Some(json!({"1": {"mem_request_mb": 1}})),
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn delete_removes_and_is_idempotent() {
    let app = new_app().await;
    put_conn(&app, put_body("http://j1.test:7900", Some("tok-test-1"))).await;
    let (s, _) = send(&app, Method::DELETE, "/api/jennifer/connection", None).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (s, _) = send(&app, Method::DELETE, "/api/jennifer/connection", None).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (_, g) = send(&app, Method::GET, "/api/jennifer/connection", None).await;
    assert_eq!(g, json!({"registered": false}));
}

#[tokio::test]
async fn domains_unregistered_404() {
    let app = new_app().await;
    let (s, _) = send(&app, Method::GET, "/api/jennifer/domains", None).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn domains_ok() {
    let jen = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/domain"))
        .respond_with(ResponseTemplate::new(200).set_body_json(domain_list()))
        .mount(&jen)
        .await;
    let app = new_app().await;
    put_conn(&app, put_body(&jen.uri(), Some("tok-test-1"))).await;
    let (s, v) = send(&app, Method::GET, "/api/jennifer/domains", None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(
        v,
        json!({"domains": [{"domain_id": 10000, "name": "테스트서비스A",
            "instances_total": 3, "instances_live": 2}]})
    );
}

#[tokio::test]
async fn domains_upstream_failure_is_502_without_secrets() {
    let jen = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/domain"))
        .respond_with(ResponseTemplate::new(401).set_body_string("UPSTREAM-BODY tok-test-1"))
        .mount(&jen)
        .await;
    let app = new_app().await;
    let url = jen.uri();
    put_conn(&app, put_body(&url, Some("tok-test-1"))).await;
    let (s, text) = send_raw(&app, Method::GET, "/api/jennifer/domains", None).await;
    assert_eq!(s, StatusCode::BAD_GATEWAY);
    for secret in ["tok-test-1", "UPSTREAM-BODY", url.as_str()] {
        assert!(!text.contains(secret), "{secret} leaked: {text}");
    }
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        v["error"],
        "Jennifer가 오류 응답을 보냈습니다(상태 코드 401)"
    );

    // 닫힌 포트
    let closed = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        format!("http://{}", l.local_addr().unwrap())
    };
    let app2 = new_app().await;
    put_conn(&app2, put_body(&closed, Some("tok-test-1"))).await;
    let (s, text) = send_raw(&app2, Method::GET, "/api/jennifer/domains", None).await;
    assert_eq!(s, StatusCode::BAD_GATEWAY);
    for secret in ["tok-test-1", closed.as_str()] {
        assert!(!text.contains(secret), "{secret} leaked: {text}");
    }
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["error"], "Jennifer에 연결하지 못했습니다");
}
