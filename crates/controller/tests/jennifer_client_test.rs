use std::time::Duration;

use handicap_controller::jennifer::client::{
    DomainInfo, FetchError, FetchErrorKind, Fetched, JenniferClient, MAX_BODY_BYTES, gunzip, gzip,
};
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const TOKEN: &str = "tok-test-1";
const T: Duration = Duration::from_secs(5);

const DOMAIN_BODY: &str = r#"{"result":[{"domainId":10000,"name":"테스트서비스A","instanceCount":{"total":24,"live":24,"stopped":0,"unlicensed":0}}]}"#;

fn client(server: &MockServer) -> JenniferClient {
    JenniferClient::new(&server.uri(), TOKEN).unwrap()
}

async fn instance_server(body: Vec<u8>) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/realtime/instance"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(body))
        .mount(&server)
        .await;
    server
}

#[tokio::test]
async fn list_domains_parses_sample() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/domain"))
        .respond_with(ResponseTemplate::new(200).set_body_string(DOMAIN_BODY))
        .mount(&server)
        .await;
    let got = client(&server).list_domains(T).await.unwrap();
    assert_eq!(
        got,
        vec![DomainInfo {
            domain_id: 10000,
            name: "테스트서비스A".into(),
            instances_total: 24,
            instances_live: 24
        }]
    );
}

#[tokio::test]
async fn list_domains_sends_token_header() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/domain"))
        .and(header("authorization", "Bearer tok-test-1"))
        .respond_with(ResponseTemplate::new(200).set_body_string(DOMAIN_BODY))
        .expect(1)
        .mount(&server)
        .await;
    client(&server).list_domains(T).await.unwrap();
}

#[tokio::test]
async fn fetch_instances_returns_raw_body() {
    let server = MockServer::start().await;
    let raw = br#"{"result":[ {"a": 1} ]}"#.to_vec();
    Mock::given(method("GET"))
        .and(path("/api/realtime/instance"))
        .and(query_param("domain_id", "10000"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(raw.clone()))
        .expect(1)
        .mount(&server)
        .await;
    let got = client(&server).fetch_instances(10000, T).await.unwrap();
    assert_eq!(got.status, 200);
    assert_eq!(got.body, raw);
}

#[tokio::test]
async fn fetch_keeps_received_2xx_status() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(203).set_body_string(r#"{"result":[]}"#))
        .mount(&server)
        .await;
    let got = client(&server).fetch_instances(1, T).await.unwrap();
    assert_eq!(got.status, 203);
}

#[test]
fn fetched_debug_has_no_body() {
    let f = Fetched {
        status: 200,
        body: br#"{"result":["app-7b7c7946df-aaaaa"]}"#.to_vec(),
    };
    let dbg = format!("{f:?}");
    assert!(!dbg.contains("app-7b7c7946df-aaaaa"), "{dbg}");
    assert!(!dbg.contains("result"), "{dbg}");
    assert!(dbg.contains("200"), "{dbg}");
}

#[tokio::test]
async fn fetch_non_2xx_is_http_status() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;
    let err = client(&server).fetch_instances(1, T).await.unwrap_err();
    assert_eq!(err.kind, FetchErrorKind::HttpStatus(401));
    assert_eq!(err.http_status(), Some(401));
}

#[tokio::test]
async fn fetch_not_json_object_is_bad_body() {
    for body in [
        "[]",
        "[[]]",
        "[[1,2]]",
        "hello",
        r#"{"x":1}"#,
        r#"{"result":3}"#,
    ] {
        let server = instance_server(body.as_bytes().to_vec()).await;
        let err = client(&server).fetch_instances(1, T).await.unwrap_err();
        assert_eq!(err.kind, FetchErrorKind::BadBody, "body {body}");
    }
}

fn valid_body_of_len(len: usize) -> Vec<u8> {
    let head = br#"{"result":["#;
    let tail = b"]}";
    let mut body = head.to_vec();
    body.resize(len - tail.len(), b' ');
    body.extend_from_slice(tail);
    assert_eq!(body.len(), len);
    body
}

#[tokio::test]
async fn fetch_over_8mib_is_bad_body() {
    let body = valid_body_of_len(MAX_BODY_BYTES + 1);
    serde_json::from_slice::<serde_json::Value>(&body).expect("본문 자체는 올바른 JSON");
    let server = instance_server(body).await;
    let err = client(&server).fetch_instances(1, T).await.unwrap_err();
    assert_eq!(err.kind, FetchErrorKind::BadBody);
}

#[tokio::test]
async fn fetch_exactly_8mib_is_ok() {
    let body = valid_body_of_len(MAX_BODY_BYTES);
    let server = instance_server(body.clone()).await;
    let got = client(&server).fetch_instances(1, T).await.unwrap();
    assert_eq!(got.body, body);
}

#[tokio::test]
async fn list_domains_top_level_array_is_bad_body() {
    let body = format!(
        "[{}]",
        r#"[{"domainId":10000,"name":"테스트서비스A","instanceCount":{"total":24,"live":24}}]"#
    );
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/domain"))
        .respond_with(ResponseTemplate::new(200).set_body_string(body))
        .mount(&server)
        .await;
    let err = client(&server).list_domains(T).await.unwrap_err();
    assert_eq!(err.kind, FetchErrorKind::BadBody);
}

#[tokio::test]
async fn fetch_body_stalling_after_headers_is_timeout() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let uri = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        let mut buf = [0u8; 1024];
        let _ = sock.read(&mut buf).await;
        sock.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 100\r\n\r\n{\"result\"")
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_secs(30)).await;
    });
    let c = JenniferClient::new(&uri, TOKEN).unwrap();
    let started = std::time::Instant::now();
    let err = c
        .fetch_instances(1, Duration::from_millis(300))
        .await
        .unwrap_err();
    assert_eq!(err.kind, FetchErrorKind::Timeout);
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_clean(&err, &uri);
}

#[tokio::test]
async fn fetch_timeout_is_timeout() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_string(r#"{"result":[]}"#)
                .set_delay(Duration::from_millis(300)),
        )
        .mount(&server)
        .await;
    let err = client(&server)
        .fetch_instances(1, Duration::from_millis(50))
        .await
        .unwrap_err();
    assert_eq!(err.kind, FetchErrorKind::Timeout);
}

async fn refused_client() -> (JenniferClient, String) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let uri = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    (JenniferClient::new(&uri, TOKEN).unwrap(), uri)
}

#[tokio::test]
async fn fetch_refused_is_connect() {
    let (c, _) = refused_client().await;
    let err = c.fetch_instances(1, T).await.unwrap_err();
    assert_eq!(err.kind, FetchErrorKind::Connect);
}

#[tokio::test]
async fn redirect_is_not_followed() {
    let other = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"result":[]}"#))
        .mount(&other)
        .await;
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(302).insert_header("location", other.uri().as_str()))
        .mount(&server)
        .await;
    let err = client(&server).fetch_instances(1, T).await.unwrap_err();
    assert_eq!(err.kind, FetchErrorKind::HttpStatus(302));
    assert_eq!(err.http_status(), Some(302));
    assert!(other.received_requests().await.unwrap().is_empty());
}

fn assert_clean(err: &FetchError, server_uri: &str) {
    let dbg = format!("{err:?}");
    assert!(!dbg.contains(TOKEN), "{dbg}");
    assert!(!dbg.contains(server_uri), "{dbg}");
    let host_port = server_uri.trim_start_matches("http://");
    assert!(!dbg.contains(host_port), "{dbg}");
}

#[tokio::test]
async fn errors_never_contain_token_or_url() {
    let s = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&s)
        .await;
    assert_clean(
        &client(&s).fetch_instances(1, T).await.unwrap_err(),
        &s.uri(),
    );
    assert_clean(&client(&s).list_domains(T).await.unwrap_err(), &s.uri());

    let s = instance_server(b"hello".to_vec()).await;
    assert_clean(
        &client(&s).fetch_instances(1, T).await.unwrap_err(),
        &s.uri(),
    );

    let s = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(302).insert_header("location", "http://127.0.0.1:1/x"))
        .mount(&s)
        .await;
    assert_clean(
        &client(&s).fetch_instances(1, T).await.unwrap_err(),
        &s.uri(),
    );

    let s = instance_server(valid_body_of_len(MAX_BODY_BYTES + 1)).await;
    assert_clean(
        &client(&s).fetch_instances(1, T).await.unwrap_err(),
        &s.uri(),
    );

    let s = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_millis(300)))
        .mount(&s)
        .await;
    let e = client(&s)
        .fetch_instances(1, Duration::from_millis(50))
        .await
        .unwrap_err();
    assert_clean(&e, &s.uri());

    let (c, uri) = refused_client().await;
    assert_clean(&c.fetch_instances(1, T).await.unwrap_err(), &uri);
    assert_clean(&c.list_domains(T).await.unwrap_err(), &uri);
}

#[test]
fn client_debug_hides_token() {
    let c = JenniferClient::new("http://10.0.0.10:7900", TOKEN).unwrap();
    let dbg = format!("{c:?}");
    assert!(!dbg.contains(TOKEN), "{dbg}");
    assert!(dbg.contains("***"), "{dbg}");
}

#[test]
fn gzip_roundtrip() {
    let raw = br#"{"result":[1,2,3]}"#.repeat(100);
    assert_eq!(gunzip(&gzip(&raw)).unwrap(), raw);
}
