//! 허용되지 않는 추출 경로는 기본값·조건 반복과 상관없이 스텝 오류이고, 같은 스텝의 다른 추출은
//! 그대로다 (ADR-0075). 부하용·미리 실행용 두 실행 경로를 함께 본다.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use handicap_engine::scenario::{Decode, DisabledRows, Extract};
use handicap_engine::{
    CookieJarMode, ErrorClass, ExtractMode, HttpMethod, HttpStep, Request, Scenario,
    TemplateContext, TraceOptions, VuClient, execute_step_traced_with, execute_step_with,
    trace_scenario,
};
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, ResponseTemplate};

/// 허용되지 않지만 라이브러리는 읽고, `items`가 든 응답에서는 값도 나오는 경로.
const REFUSED: &str = "$.items[?@..id].id";
const ABSENT: &str = "$.absent";
const REASON: &str = "extract failed: bad: 추출 경로의 조건 안에서는 `..`를 쓸 수 없습니다";
const MODES: [ExtractMode; 3] = [
    ExtractMode::Strict,
    ExtractMode::Lenient,
    ExtractMode::StrictNoDefaults,
];

async fn server(body: &str) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_string(body))
        .mount(&server)
        .await;
    server
}

fn body(var: &str, path: &str, default: Option<&str>) -> Extract {
    Extract::Body {
        var: var.into(),
        path: path.into(),
        decode: None,
        claim: None,
        default: default.map(String::from),
    }
}

fn step(url: String, extract: Vec<Extract>) -> HttpStep {
    HttpStep {
        id: "01HX0000000000000000000010".into(),
        name: "s".into(),
        request: Request {
            method: HttpMethod::Get,
            url,
            headers: BTreeMap::new(),
            body: None,
            disabled: DisabledRows::default(),
        },
        assert: vec![],
        extract,
        timeout_seconds: None,
        think_time: None,
        response_charset: None,
        failure_fields: None,
    }
}

struct Seen {
    error: Option<String>,
    extracted: BTreeMap<String, String>,
}

/// 새로 읽은 스텝(준비되지 않은 경로)의 첫 요청을 부하용·미리 실행용으로 하나씩 보낸다.
async fn first_requests(url: &str, extract: &[Extract], mode: ExtractMode) -> [Seen; 2] {
    let fresh = || {
        let yaml = serde_yaml::to_string(&step(url.to_string(), extract.to_vec())).unwrap();
        serde_yaml::from_str::<HttpStep>(&yaml).unwrap()
    };
    let (vars, env) = (BTreeMap::new(), BTreeMap::new());
    let ctx = TemplateContext {
        vars: &vars,
        env: &env,
        vu_id: 0,
        iter_id: 0,
        loop_index: None,
    };
    let client = VuClient::new(CookieJarMode::Off).unwrap();
    let load = execute_step_with(&client, &fresh(), &ctx, mode)
        .await
        .unwrap();
    assert_eq!(
        load.error_class,
        load.error.as_ref().map(|_| ErrorClass::Extract)
    );
    let trace = execute_step_traced_with(&client, &fresh(), &ctx, mode).await;
    [
        Seen {
            error: load.error,
            extracted: load.extracted,
        },
        Seen {
            error: trace.error,
            extracted: trace.extracted,
        },
    ]
}

#[tokio::test]
async fn refused_path_is_an_error_and_neighbours_do_not_change() {
    let srv = server(r#"{"items":[{"id":1}],"a":"A","b":"B"}"#).await;
    for mode in MODES {
        for bad_default in [None, Some("d")] {
            for order in 0..2 {
                let items = |bad: &str| {
                    let mut v = vec![
                        body("a", "$.a", Some("x")),
                        body("bad", bad, bad_default),
                        body("b", "$.b", None),
                    ];
                    if order == 1 {
                        v.reverse();
                    }
                    v
                };
                let what = format!("{mode:?} default={bad_default:?} order={order}");
                let refused = first_requests(&srv.uri(), &items(REFUSED), mode).await;
                let absent = first_requests(&srv.uri(), &items(ABSENT), mode).await;
                for (r, a) in refused.iter().zip(&absent) {
                    assert_eq!(r.error.as_deref(), Some(REASON), "{what}");
                    assert_eq!(r.extracted, a.extracted, "{what}");
                }
            }
        }
    }
}

#[tokio::test]
async fn first_request_shows_the_reason_when_an_earlier_item_fails() {
    let srv = server(r#"{"a":1}"#).await;
    let items = [body("gone", ABSENT, None), body("bad", REFUSED, None)];
    for mode in MODES {
        for seen in first_requests(&srv.uri(), &items, mode).await {
            assert_eq!(seen.error.as_deref(), Some(REASON), "{mode:?}");
        }
    }
}

#[tokio::test]
async fn first_request_shows_the_reason_when_the_body_is_not_json() {
    let srv = server("<html>").await;
    for mode in MODES {
        for seen in first_requests(&srv.uri(), &[body("bad", REFUSED, Some("d"))], mode).await {
            assert_eq!(seen.error.as_deref(), Some(REASON), "{mode:?}");
        }
    }
}

#[tokio::test]
async fn first_request_shows_the_claim_reason_when_the_header_is_missing() {
    let srv = server("{}").await;
    let items = [Extract::Header {
        var: "bad".into(),
        name: "x-token".into(),
        decode: Some(Decode::Jwt),
        claim: Some("$..a..b".into()),
        default: Some("d".into()),
    }];
    for mode in MODES {
        for seen in first_requests(&srv.uri(), &items, mode).await {
            assert_eq!(
                seen.error.as_deref(),
                Some("extract failed: bad: claim 경로에는 `..`를 한 번만 쓸 수 있습니다"),
                "{mode:?}"
            );
        }
    }
}

async fn trace(yaml: &str) -> handicap_engine::ScenarioTrace {
    let opts = TraceOptions {
        env: BTreeMap::new(),
        max_requests: 50,
        max_wall: Duration::from_secs(20),
        apply_think_time: false,
    };
    trace_scenario(&Scenario::from_yaml(yaml).unwrap(), &opts).await
}

#[tokio::test]
async fn setup_step_with_a_refused_path_fails_the_setup() {
    let srv = server("{}").await;
    let url = srv.uri();
    let t = trace(&format!(
        r#"version: 1
name: g
setup:
  steps:
    - {{ id: "01HX0000000000000000000009", name: s, type: http, request: {{ method: GET, url: "{url}/s" }}, extract: [{{ var: bad, from: body, path: "{REFUSED}", default: d }}] }}
steps:
  - {{ id: "01HX0000000000000000000010", name: m, type: http, request: {{ method: GET, url: "{url}/m" }} }}
"#
    ))
    .await;
    assert!(t.setup_failed);
    assert_eq!(t.steps.len(), 1);
    assert_eq!(t.steps[0].error.as_deref(), Some(REASON));
}

/// 조건 반복 안: 스텝은 오류이고, 조건이 보는 이웃 값은 뽑혀 반복이 한 번에 끝난다.
#[tokio::test]
async fn loop_body_with_a_refused_path_shows_the_error_and_keeps_the_neighbour() {
    let srv = server(r#"{"state":"DONE"}"#).await;
    let url = srv.uri();
    let t = trace(&format!(
        r#"version: 1
name: g
variables: {{ state: "" }}
steps:
  - id: "01HX0000000000000000000001"
    name: lp
    type: loop
    while: {{ left: "{{{{state}}}}", op: ne, right: "DONE" }}
    repeat: 3
    do:
      - {{ id: "01HX0000000000000000000002", name: poll, type: http, request: {{ method: GET, url: "{url}/p" }}, extract: [{{ var: bad, from: body, path: "{REFUSED}", default: d }}, {{ var: state, from: body, path: "$.state" }}] }}
"#
    ))
    .await;
    let polls: Vec<_> = t
        .steps
        .iter()
        .filter(|s| s.step_id == "01HX0000000000000000000002")
        .collect();
    assert_eq!(polls.len(), 1);
    assert_eq!(polls[0].error.as_deref(), Some(REASON));
    assert_eq!(polls[0].extracted["state"], "DONE");
    assert_eq!(polls[0].defaulted, ["bad"]);
}

/// US2: 1,300개 배열에서 정규식으로 찾는 시간. 재는 값이라 손으로 돌린다:
/// `cargo test -p handicap-engine --release --test extract_path_guard -- --ignored --nocapture`
#[test]
#[ignore = "timing; run by hand in release"]
fn regex_lookup_over_1300_items_is_under_1ms_from_the_second_request() {
    use handicap_engine::{ResponseFacts, evaluate_extracts};
    let items: Vec<_> = (0..1300)
        .map(|i| serde_json::json!({"id": i, "name": format!("상품{i}{}", if i % 100 == 7 { " 할인" } else { "" })}))
        .collect();
    let with = |path: &str| {
        let bytes = serde_json::json!({ "items": items })
            .to_string()
            .into_bytes();
        let extract = [body("id", path, None)];
        let facts = ResponseFacts {
            status: 200,
            headers: &[],
            set_cookies: &[],
            body: &bytes,
        };
        let mut best = Duration::MAX;
        for i in 0..50 {
            let t = Instant::now();
            assert_eq!(evaluate_extracts(&extract, &facts).unwrap()["id"], "7");
            if i > 0 {
                best = best.min(t.elapsed());
            }
        }
        best
    };
    // 본문 읽기까지 든 시간이라, 같은 본문의 평범한 경로와의 차이가 정규식으로 찾는 시간이다.
    let (search, plain) = (
        with("$.items[?search(@.name,'할인')].id"),
        with("$.items[7].id"),
    );
    println!("search {search:?} plain {plain:?}");
    assert!(search.saturating_sub(plain) < Duration::from_millis(1));
}

/// `match`나 `search`의 등록이 빠져도 결과는 같고 느리기만 하므로 실행 파일에서 직접 확인한다(R10).
#[test]
fn regex_functions_are_linked_into_this_binary() {
    assert!(handicap_engine::extract_path::regex_functions_linked());
}
