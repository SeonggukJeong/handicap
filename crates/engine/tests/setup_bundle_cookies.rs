//! 벌의 쿠키를 넣고 시작하는 클라이언트 (`VuClient::with_cookies`) — 공개 함수만 쓴다.
use std::time::Duration;

use handicap_engine::{CookieJarMode, SetCookie, VuClient, execute_step};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn step(base: &str) -> handicap_engine::HttpStep {
    let yaml = format!(
        "version: 1\nname: t\nsteps:\n  - {{ id: \"01HX0000000000000000000001\", name: s, type: http, request: {{ method: GET, url: \"{base}/who\" }}, assert: [] }}\n"
    );
    let sc = handicap_engine::Scenario::from_yaml(&yaml).unwrap();
    match sc.steps.into_iter().next().unwrap() {
        handicap_engine::Step::Http(h) => h,
        _ => unreachable!(),
    }
}

async fn send(client: &VuClient, base: &str) {
    let h = step(base);
    let vars = std::collections::BTreeMap::new();
    let env = std::collections::BTreeMap::new();
    let ctx = handicap_engine::TemplateContext {
        vars: &vars,
        env: &env,
        vu_id: 0,
        iter_id: 0,
        loop_index: None,
    };
    let out = execute_step(client, &h, &ctx).await.expect("step runs");
    assert_eq!(out.status, 200);
}

fn cookie(base: &str, header: &str) -> SetCookie {
    SetCookie {
        url: format!("{base}/login"),
        header: header.as_bytes().to_vec(),
    }
}

#[tokio::test]
async fn with_cookies_skips_unreadable_entries() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/who"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    let base = server.uri();
    let cookies = vec![
        SetCookie {
            url: "::".into(),
            header: b"bad=url".to_vec(),
        },
        SetCookie {
            url: format!("{base}/login"),
            header: b"\xff\n".to_vec(),
        },
        cookie(&base, "sid=ok1; Path=/"),
        cookie(&base, "k2=v2; Path=/"),
    ];
    let client = VuClient::with_cookies(
        CookieJarMode::Auto,
        Duration::from_secs(5),
        false,
        None,
        &cookies,
    )
    .expect("builds despite unreadable entries");
    send(&client, &base).await;
    let reqs = server.received_requests().await.unwrap();
    let sent = reqs[0]
        .headers
        .get("cookie")
        .expect("cookie header")
        .to_str()
        .unwrap();
    let mut got: Vec<&str> = sent.split("; ").collect();
    got.sort();
    assert_eq!(got, ["k2=v2", "sid=ok1"]);
}

#[tokio::test]
async fn cookie_off_ignores_bundle_cookies() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/who"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    let base = server.uri();
    let cookies = vec![cookie(&base, "sid=ok1; Path=/")];
    let client = VuClient::with_cookies(
        CookieJarMode::Off,
        Duration::from_secs(5),
        false,
        None,
        &cookies,
    )
    .unwrap();
    send(&client, &base).await;
    let reqs = server.received_requests().await.unwrap();
    assert_eq!(reqs.len(), 1);
    assert!(reqs[0].headers.get("cookie").is_none());
}

#[tokio::test]
async fn bundle_cookie_goes_only_to_the_host_that_set_it() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/who"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    // 쿠키는 포트를 가리지 않으므로 같은 서버를 두 호스트 이름(127.0.0.1·localhost)으로 부른다.
    let host_a = server.uri();
    let port = host_a.rsplit(':').next().unwrap().to_string();
    let host_b = format!("http://localhost:{port}");
    let cookies = vec![cookie(&host_a, "sid=from_a; Path=/")];
    let client = VuClient::with_cookies(
        CookieJarMode::Auto,
        Duration::from_secs(5),
        false,
        None,
        &cookies,
    )
    .unwrap();
    send(&client, &host_b).await;
    send(&client, &host_a).await;
    let reqs = server.received_requests().await.unwrap();
    assert_eq!(reqs.len(), 2);
    assert!(
        reqs[0].headers.get("cookie").is_none(),
        "다른 호스트로 가는 요청에 쿠키가 실렸다"
    );
    assert_eq!(
        reqs[1].headers.get("cookie").unwrap().to_str().unwrap(),
        "sid=from_a"
    );
}
