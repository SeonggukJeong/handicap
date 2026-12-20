mod support;

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::time::Duration;

use handicap_engine::scenario::DisabledRows;
use handicap_engine::{
    CookieJarMode, ErrorClass, ExecOutcome, HttpMethod, HttpStep, Request, TemplateContext,
    VuClient, execute_step,
};

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn step(url: String) -> HttpStep {
    HttpStep {
        id: "01HX0000000000000000000060".into(),
        name: "s".into(),
        request: Request {
            method: HttpMethod::Get,
            url,
            headers: BTreeMap::new(),
            body: None,
            disabled: DisabledRows::default(),
        },
        assert: vec![],
        extract: vec![],
        timeout_seconds: None,
        think_time: None,
        response_charset: None,
        failure_fields: None,
    }
}

async fn run_one(addr: SocketAddr) -> ExecOutcome {
    let (vars, env) = (BTreeMap::new(), BTreeMap::new());
    let ctx = TemplateContext {
        vars: &vars,
        env: &env,
        vu_id: 0,
        iter_id: 0,
        loop_index: None,
    };
    let client = VuClient::new(CookieJarMode::Off).unwrap();
    execute_step(&client, &step(format!("http://{addr}/p")), &ctx)
        .await
        .unwrap()
}

async fn closed_port() -> SocketAddr {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    l.local_addr().unwrap()
}

#[tokio::test]
async fn total_includes_body_download() {
    let o = run_one(support::spawn_slow_body(ms(20), 64 * 1024, ms(300)).await).await;
    assert!(o.error.is_none());
    assert!(o.latency < ms(150), "헤더까지 {:?}", o.latency);
    assert!(
        o.total >= o.latency + ms(250),
        "본문까지 {:?} 헤더까지 {:?}",
        o.total,
        o.latency
    );
}

#[tokio::test]
async fn empty_body_total_not_less_than_latency() {
    let o = run_one(support::spawn_slow_body(ms(0), 0, ms(0)).await).await;
    assert!(o.error.is_none());
    assert!(o.total >= o.latency);
}

#[tokio::test]
async fn cut_body_reports_time_until_failure() {
    let o = run_one(support::spawn_cut_body(64 * 1024).await).await;
    assert_eq!(o.error_class, Some(ErrorClass::ReadBody));
    assert!(o.download.is_none());
    assert!(
        o.total >= o.latency + ms(80),
        "total={:?} latency={:?}",
        o.total,
        o.latency
    );
}

#[tokio::test]
async fn send_failure_total_equals_latency() {
    let o = run_one(closed_port().await).await;
    assert_eq!(o.status, 0);
    assert_eq!(o.total, o.latency);
}
