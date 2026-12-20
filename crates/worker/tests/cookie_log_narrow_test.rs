//! 사용자가 `RUST_LOG=cookie_store::cookie_store=debug`처럼 더 좁은 지시문을 줘도 쿠키 값이 안 나온다
//! (setup-share D13). 이 파일의 유일한 테스트다 — 전역 subscriber를 한 번만 설치한다.

use std::collections::BTreeMap;
use std::io::Write;
use std::sync::{Arc, Mutex};

use handicap_engine::scenario::{DisabledRows, Request};
use handicap_engine::{
    CookieJarMode, HttpMethod, HttpStep, TemplateContext, VuClient, execute_step,
};
use tracing_subscriber::EnvFilter;
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, ResponseTemplate};

#[derive(Clone)]
struct Mem(Arc<Mutex<Vec<u8>>>);
impl Write for Mem {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn narrow_directive_cannot_bring_cookie_values_back() {
    let buf = Arc::new(Mutex::new(Vec::new()));
    let sink = Mem(buf.clone());
    tracing_subscriber::fmt()
        .with_env_filter(handicap_worker::quiet_cookie_log(EnvFilter::new(
            "debug,cookie_store::cookie_store=debug",
        )))
        .with_writer(move || sink.clone())
        .init();

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(
            ResponseTemplate::new(200).insert_header("Set-Cookie", "sid=SECRET_C; Path=/"),
        )
        .mount(&server)
        .await;

    let client = VuClient::new(CookieJarMode::Auto).unwrap();
    let step = HttpStep {
        id: "s1".into(),
        name: "s1".into(),
        request: Request {
            method: HttpMethod::Get,
            url: server.uri(),
            headers: BTreeMap::new(),
            body: None,
            disabled: DisabledRows::default(),
        },
        assert: Vec::new(),
        extract: Vec::new(),
        timeout_seconds: None,
        think_time: None,
        response_charset: None,
        failure_fields: None,
    };
    let vars: BTreeMap<String, String> = BTreeMap::new();
    let env: BTreeMap<String, String> = BTreeMap::new();
    let ctx = TemplateContext {
        vars: &vars,
        env: &env,
        vu_id: 0,
        iter_id: 0,
        loop_index: None,
    };
    execute_step(&client, &step, &ctx).await.unwrap();
    execute_step(&client, &step, &ctx).await.unwrap();

    let text = String::from_utf8(buf.lock().unwrap().clone()).unwrap();
    // 필터를 안 걸면 쿠키 라이브러리가 `debug!`로 값을 찍는다(재현: 같은 요청에서 기록에 SECRET_C 포함).
    assert!(
        !text.contains("SECRET_C"),
        "쿠키 값이 로그에 나왔다: {text}"
    );
    // 기록 자체는 살아 있다 — 다른 debug 줄은 그대로 나온다.
    assert!(text.contains("starting new connection"), "{text}");
}
