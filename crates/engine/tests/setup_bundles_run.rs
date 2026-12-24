//! 미리 받은 준비 결과(벌)로 VU·슬롯을 시작하는 세 부하 진입점 — 공개 함수만 쓴다.
//! 벌이 없는(지금처럼 슬롯마다 준비하는) run에서 준비 값이 시나리오 변수를 이기는지도 여기서 본다.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use handicap_engine::{
    BindingPolicy, DataSet, EngineError, LatencyBasis, MetricFlush, RampDown, RunClock, RunPlan,
    Scenario, SetCookie, SetupBundle, Stage, run_scenario, run_scenario_open_loop,
    run_scenario_vu_curve,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use wiremock::matchers::any;
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

const LOGIN_ID: &str = "01HX0000000000000000000001";
const ORDERS_ID: &str = "01HX0000000000000000000002";
const PAR_ID: &str = "01HX0000000000000000000003";
const PAR_HTTP_ID: &str = "01HX0000000000000000000004";

#[derive(Clone, Copy, Debug)]
enum Mode {
    Closed,
    Curve,
    Open,
}

const MODES: [Mode; 3] = [Mode::Closed, Mode::Curve, Mode::Open];

#[derive(Clone, Debug)]
struct Row {
    path: String,
    vu: String,
    n: String,
    token: String,
    cookie: String,
    at_ms: u128,
}

struct Log {
    rows: Mutex<Vec<Row>>,
    logins: AtomicUsize,
    start: Instant,
}

struct Responder(Arc<Log>);

impl Respond for Responder {
    fn respond(&self, req: &Request) -> ResponseTemplate {
        let path = req.url.path().to_string();
        if path == "/login" {
            let n = self.0.logins.fetch_add(1, Ordering::SeqCst);
            return ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({ "token": format!("tok-{n}") }));
        }
        let q = |key: &str| {
            req.url
                .query_pairs()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.to_string())
                .unwrap_or_default()
        };
        let header = |name: &str| {
            req.headers
                .get(name)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_string()
        };
        let token = header("authorization")
            .strip_prefix("Bearer ")
            .unwrap_or("")
            .to_string();
        self.0.rows.lock().unwrap().push(Row {
            path,
            vu: q("vu"),
            n: q("n"),
            token,
            cookie: header("cookie"),
            at_ms: self.0.start.elapsed().as_millis(),
        });
        ResponseTemplate::new(200).set_delay(Duration::from_millis(30))
    }
}

async fn server() -> (MockServer, Arc<Log>) {
    let log = Arc::new(Log {
        rows: Mutex::default(),
        logins: AtomicUsize::new(0),
        start: Instant::now(),
    });
    let server = MockServer::start().await;
    Mock::given(any())
        .respond_with(Responder(log.clone()))
        .mount(&server)
        .await;
    (server, log)
}

fn bundle(uri: &str, token: &str, sid: &str, extra: &[(&str, &str)]) -> Arc<SetupBundle> {
    let mut values: BTreeMap<String, String> = BTreeMap::new();
    values.insert("token".into(), token.into());
    for (k, v) in extra {
        values.insert((*k).into(), (*v).into());
    }
    Arc::new(SetupBundle {
        values: Arc::new(values),
        cookies: vec![SetCookie {
            url: format!("{uri}/"),
            header: format!("sid={sid}; Path=/").into_bytes(),
        }],
    })
}

/// 본 스텝 하나: 토큰을 헤더로, `vu`·`n`을 주소로 보낸다.
fn main_yaml(uri: &str, variables: &str) -> String {
    format!(
        r#"version: 1
name: t
{variables}steps:
  - type: http
    id: {ORDERS_ID}
    name: orders
    request:
      method: GET
      url: "{uri}/orders?vu=${{vu_id}}&n={{{{n}}}}"
      headers: {{ Authorization: "Bearer {{{{token}}}}" }}
    assert:
      - status: 200
    think_time: {{ min_ms: 100, max_ms: 100 }}
"#
    )
}

fn no_main_yaml() -> String {
    "version: 1\nname: t\nsteps: []\n".to_string()
}

fn plan(vus: u32, dur_ms: u64) -> RunPlan {
    RunPlan {
        clock: RunClock::default(),
        vus,
        ramp_up: Duration::ZERO,
        duration: Duration::from_millis(dur_ms),
        env: Default::default(),
        loop_breakdown_cap: 0,
        vu_offset: 0,
        shard_index: 0,
        data_bindings: vec![],
        http_timeout: Duration::from_secs(30),
        think_time: None,
        think_seed: None,
        target_rps: None,
        max_in_flight: None,
        stages: None,
        measure_phases: false,
        vu_stages: None,
        ramp_down: RampDown::Graceful,
        graceful_ramp_down: None,
        connect_timeout: None,
        latency_basis: LatencyBasis::Header,
        setup_bundles: vec![],
        failure_field_limits: handicap_engine::FailureFieldLimits::DEFAULT,
        connection_mode: Default::default(),
    }
}

fn stages_plan(stages: &[(u32, u32)]) -> RunPlan {
    let secs: u64 = stages.iter().map(|s| u64::from(s.1)).sum();
    let mut p = plan(0, secs * 1000);
    p.vu_stages = Some(
        stages
            .iter()
            .map(|&(target, duration_seconds)| Stage {
                target,
                duration_seconds,
            })
            .collect(),
    );
    p.ramp_down = RampDown::Immediate;
    p
}

/// 모드마다 같은 크기(VU·슬롯 `n`)의 계획. 고정 VU·곡선은 2초, open-loop는 초당 40번 2초.
fn plan_for(mode: Mode, n: u32) -> RunPlan {
    match mode {
        Mode::Closed => plan(n, 2000),
        Mode::Curve => stages_plan(&[(n, 1), (n, 1)]),
        Mode::Open => {
            let mut p = plan(0, 2000);
            p.target_rps = Some(40);
            p.max_in_flight = Some(n);
            p
        }
    }
}

async fn run(mode: Mode, yaml: &str, plan: RunPlan) -> (Result<(), EngineError>, Vec<MetricFlush>) {
    let scenario = Arc::new(Scenario::from_yaml(yaml).unwrap());
    let (tx, mut rx) = mpsc::channel::<MetricFlush>(256);
    let cancel = CancellationToken::new();
    let h = match mode {
        Mode::Closed => tokio::spawn(run_scenario(scenario, plan, tx, cancel)),
        Mode::Curve => tokio::spawn(run_scenario_vu_curve(scenario, plan, tx, cancel)),
        Mode::Open => tokio::spawn(run_scenario_open_loop(scenario, plan, tx, cancel)),
    };
    let mut flushes = Vec::new();
    while let Some(f) = rx.recv().await {
        flushes.push(f);
    }
    (h.await.unwrap(), flushes)
}

fn orders(log: &Log) -> Vec<Row> {
    log.rows
        .lock()
        .unwrap()
        .iter()
        .filter(|r| r.path == "/orders")
        .cloned()
        .collect()
}

#[tokio::test]
async fn bundles_replace_setup_in_all_three_modes() {
    for mode in MODES {
        let (srv, log) = server().await;
        let uri = srv.uri();
        let mut p = plan_for(mode, 4);
        p.setup_bundles = vec![bundle(&uri, "t0", "c0", &[]), bundle(&uri, "t1", "c1", &[])];
        let (res, _) = run(mode, &main_yaml(&uri, "variables: { n: x }\n"), p).await;
        res.unwrap();
        assert_eq!(log.logins.load(Ordering::SeqCst), 0, "{mode:?}");
        let rows = orders(&log);
        assert!(rows.len() >= 4, "{mode:?}: {}", rows.len());
        let pairs: BTreeSet<(String, String)> = rows
            .iter()
            .map(|r| (r.token.clone(), r.cookie.clone()))
            .collect();
        let want: BTreeSet<(String, String)> = [("t0", "sid=c0"), ("t1", "sid=c1")]
            .iter()
            .map(|(a, b)| ((*a).to_string(), (*b).to_string()))
            .collect();
        assert_eq!(pairs, want, "{mode:?}");
    }
}

#[tokio::test]
async fn vu_i_uses_bundle_i_mod_len() {
    for mode in MODES {
        let (srv, log) = server().await;
        let uri = srv.uri();
        let mut p = plan_for(mode, 5);
        p.vu_offset = 7;
        p.setup_bundles = (0..3)
            .map(|i| bundle(&uri, &format!("t{i}"), &format!("c{i}"), &[]))
            .collect();
        let (res, _) = run(mode, &main_yaml(&uri, "variables: { n: x }\n"), p).await;
        res.unwrap();
        let mut by_vu: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for r in orders(&log) {
            by_vu.entry(r.vu).or_default().insert(r.token);
        }
        let got: Vec<(String, Vec<String>)> = by_vu
            .into_iter()
            .map(|(k, v)| (k, v.into_iter().collect()))
            .collect();
        let want: Vec<(String, Vec<String>)> = [
            ("10", "t0"),
            ("11", "t1"),
            ("7", "t0"),
            ("8", "t1"),
            ("9", "t2"),
        ]
        .iter()
        .map(|(vu, t)| ((*vu).to_string(), vec![(*t).to_string()]))
        .collect();
        assert_eq!(got, want, "{mode:?}");
    }
}

#[tokio::test]
async fn bundle_beats_scenario_var_and_request_generator() {
    for variables in [
        "variables: { n: x, token: scen }\n",
        "variables: { n: x, token: { gen: uuid, refresh: request } }\n",
    ] {
        for mode in MODES {
            let (srv, log) = server().await;
            let uri = srv.uri();
            let mut p = plan_for(mode, 2);
            p.setup_bundles = vec![bundle(&uri, "t0", "c0", &[]), bundle(&uri, "t1", "c1", &[])];
            let (res, _) = run(mode, &main_yaml(&uri, variables), p).await;
            res.unwrap();
            let rows = orders(&log);
            assert!(!rows.is_empty(), "{mode:?} {variables}");
            for r in rows {
                assert!(
                    r.token == "t0" || r.token == "t1",
                    "{mode:?} {variables}: {}",
                    r.token
                );
            }
        }
    }
}

#[tokio::test]
async fn remaining_binding_keeps_changing_and_beats_bundle() {
    let (srv, log) = server().await;
    let uri = srv.uri();
    let mut p = plan(1, 1800);
    p.data_bindings = vec![Arc::new(DataSet {
        policy: BindingPolicy::IterSequential,
        seed: 0,
        rows: ["r0", "r1", "r2"]
            .iter()
            .map(|v| BTreeMap::from([("n".to_string(), (*v).to_string())]))
            .collect(),
    })];
    p.setup_bundles = vec![bundle(&uri, "t0", "c0", &[("n", "bundle")])];
    let (res, _) = run(Mode::Closed, &main_yaml(&uri, ""), p).await;
    res.unwrap();
    let seen: BTreeSet<String> = orders(&log).into_iter().map(|r| r.n).collect();
    let want: BTreeSet<String> = ["r0", "r1", "r2"]
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    assert_eq!(seen, want);
}

#[tokio::test]
async fn bundle_survives_park_and_resume() {
    let (srv, log) = server().await;
    let uri = srv.uri();
    // 둘째 VU(vu 1)는 앞 두 구간에 활성 → 하나로 내려가며 은퇴해 두 구간(약 3초) 쉬고 → 다시 활성.
    let mut p = stages_plan(&[(2, 1), (2, 1), (1, 1), (1, 2), (2, 1), (2, 1)]);
    p.setup_bundles = vec![bundle(&uri, "t0", "c0", &[]), bundle(&uri, "t1", "c1", &[])];
    let (res, _) = run(Mode::Curve, &main_yaml(&uri, "variables: { n: x }\n"), p).await;
    res.unwrap();
    let mut by_vu: BTreeMap<String, (BTreeSet<String>, Vec<u128>)> = BTreeMap::new();
    for r in orders(&log) {
        let e = by_vu.entry(r.vu).or_default();
        e.0.insert(r.token);
        e.1.push(r.at_ms);
    }
    assert_eq!(by_vu.len(), 2, "{by_vu:?}");
    // 한 VU의 요청 사이 가장 긴 틈 — 쉰 동안은 요청이 없다(요청 간격은 think 100ms + 응답 30ms).
    let max_gap = |times: &mut Vec<u128>| {
        times.sort_unstable();
        times.windows(2).map(|w| w[1] - w[0]).max().unwrap_or(0)
    };
    for (vu, (tokens, times)) in by_vu.iter_mut() {
        assert_eq!(tokens.len(), 1, "vu {vu}: {tokens:?}");
        let gap = max_gap(times);
        if vu == "1" {
            // 쉬기 전과 뒤에 모두 요청이 있고(틈은 요청 사이에서만 잰다) 틈이 1.5초를 넘는다.
            assert!(
                gap > 1500,
                "vu 1이 내려갔다 올라오지 않았다: 가장 긴 틈 {gap}ms"
            );
        } else {
            assert!(gap < 600, "vu {vu}는 쉬지 않아야 한다: 가장 긴 틈 {gap}ms");
        }
    }
    assert_ne!(by_vu["0"].0, by_vu["1"].0);
}

#[tokio::test]
async fn no_main_steps_with_bundles_ends_at_once() {
    for mode in MODES {
        let (srv, _log) = server().await;
        let uri = srv.uri();
        let mut p = match mode {
            Mode::Closed => plan(4, 30_000),
            Mode::Curve => stages_plan(&[(4, 30)]),
            Mode::Open => {
                let mut p = plan(0, 30_000);
                p.target_rps = Some(10);
                p.max_in_flight = Some(4);
                p
            }
        };
        p.setup_bundles = vec![bundle(&uri, "t0", "c0", &[]), bundle(&uri, "t1", "c1", &[])];
        let res = tokio::time::timeout(Duration::from_secs(3), run(mode, &no_main_yaml(), p))
            .await
            .unwrap_or_else(|_| panic!("{mode:?}: 3초 안에 끝나지 않았다"));
        res.0.unwrap();
    }
    // 준비 구간이 선언돼 있어도(벌이 대신한다) 본 스텝이 없으면 곧바로 끝난다.
    for mode in MODES {
        let (srv, log) = server().await;
        let uri = srv.uri();
        let mut p = match mode {
            Mode::Closed => plan(4, 30_000),
            Mode::Curve => stages_plan(&[(4, 30)]),
            Mode::Open => {
                let mut p = plan(0, 30_000);
                p.target_rps = Some(10);
                p.max_in_flight = Some(4);
                p
            }
        };
        p.setup_bundles = vec![bundle(&uri, "t0", "c0", &[]), bundle(&uri, "t1", "c1", &[])];
        let yaml = no_main_setup_yaml(&uri);
        let res = tokio::time::timeout(Duration::from_secs(3), run(mode, &yaml, p))
            .await
            .unwrap_or_else(|_| panic!("{mode:?}(준비 구간 선언): 3초 안에 끝나지 않았다"));
        res.0.unwrap();
        assert_eq!(log.logins.load(Ordering::SeqCst), 0, "{mode:?}");
    }
    // 올리는 시간(ramp_up)이 길어도 기다리지 않는다.
    let (srv, _log) = server().await;
    let uri = srv.uri();
    let mut p = plan(60, 30_000);
    p.ramp_up = Duration::from_secs(60);
    p.setup_bundles = vec![bundle(&uri, "t0", "c0", &[]), bundle(&uri, "t1", "c1", &[])];
    let res = tokio::time::timeout(
        Duration::from_secs(3),
        run(Mode::Closed, &no_main_yaml(), p),
    )
    .await
    .unwrap_or_else(|_| panic!("ramp_up 60초: 3초 안에 끝나지 않았다"));
    res.0.unwrap();
}

fn no_main_setup_yaml(uri: &str) -> String {
    format!(
        r#"version: 1
name: t
setup:
  steps:
    - type: http
      id: {LOGIN_ID}
      name: login
      request: {{ method: POST, url: "{uri}/login", body: {{ raw: "u" }} }}
      extract:
        - {{ from: body, var: token, path: "$.token" }}
steps: []
"#
    )
}

#[tokio::test]
async fn bundles_replace_declared_setup_in_all_three_modes() {
    for mode in MODES {
        let (srv, log) = server().await;
        let uri = srv.uri();
        let yaml = SETUP_YAML
            .replace("@URI@", &uri)
            .replace("@LOGIN@", LOGIN_ID)
            .replace("@ORDERS@", ORDERS_ID)
            .replace("@PAR@", PAR_ID)
            .replace("@PARHTTP@", PAR_HTTP_ID);
        let mut p = plan_for(mode, 4);
        p.setup_bundles = vec![bundle(&uri, "t0", "c0", &[]), bundle(&uri, "t1", "c1", &[])];
        let (res, _) = run(mode, &yaml, p).await;
        res.unwrap();
        assert_eq!(log.logins.load(Ordering::SeqCst), 0, "{mode:?}");
        let rows: Vec<Row> = log.rows.lock().unwrap().clone();
        for path in ["/orders", "/par"] {
            let of: Vec<&Row> = rows.iter().filter(|r| r.path == path).collect();
            assert!(of.len() >= 4, "{mode:?} {path}: {}", of.len());
            let pairs: BTreeSet<(String, String)> = of
                .iter()
                .map(|r| (r.token.clone(), r.cookie.clone()))
                .collect();
            let want: BTreeSet<(String, String)> = [("t0", "sid=c0"), ("t1", "sid=c1")]
                .iter()
                .map(|(a, b)| ((*a).to_string(), (*b).to_string()))
                .collect();
            assert_eq!(pairs, want, "{mode:?} {path}");
        }
    }
}

const SETUP_YAML: &str = r#"version: 1
name: t
variables:
  token: scen
  n: x
setup:
  steps:
    - type: http
      id: @LOGIN@
      name: login
      request: { method: POST, url: "@URI@/login", body: { raw: "u" } }
      assert:
        - status: 200
      extract:
        - { from: body, var: token, path: "$.token" }
steps:
  - type: http
    id: @ORDERS@
    name: orders
    request:
      method: GET
      url: "@URI@/orders?vu=${vu_id}&n={{n}}"
      headers: { Authorization: "Bearer {{token}}" }
    think_time: { min_ms: 100, max_ms: 100 }
  - type: parallel
    id: @PAR@
    name: par
    branches:
      - name: a
        steps:
          - type: http
            id: @PARHTTP@
            name: pa
            request:
              method: GET
              url: "@URI@/par?vu=${vu_id}&n={{n}}"
              headers: { Authorization: "Bearer {{token}}" }
"#;

#[tokio::test]
async fn setup_value_beats_scenario_var_of_same_name() {
    for mode in MODES {
        let (srv, log) = server().await;
        let uri = srv.uri();
        let yaml = SETUP_YAML
            .replace("@URI@", &uri)
            .replace("@LOGIN@", LOGIN_ID)
            .replace("@ORDERS@", ORDERS_ID)
            .replace("@PAR@", PAR_ID)
            .replace("@PARHTTP@", PAR_HTTP_ID);
        let (res, _) = run(mode, &yaml, plan_for(mode, 2)).await;
        res.unwrap();
        assert!(log.logins.load(Ordering::SeqCst) >= 1, "{mode:?}");
        let rows: Vec<Row> = log.rows.lock().unwrap().clone();
        for path in ["/orders", "/par"] {
            let of: Vec<&Row> = rows.iter().filter(|r| r.path == path).collect();
            // 한 VU(슬롯)의 첫 반복과 뒤 반복이 모두 준비 값을 싣는지 보려면 한 곳이 두 번 이상 보내야 한다.
            let mut per_vu: BTreeMap<&str, usize> = BTreeMap::new();
            for r in &of {
                *per_vu.entry(r.vu.as_str()).or_default() += 1;
            }
            assert!(
                per_vu.values().any(|&n| n >= 2),
                "{mode:?} {path}: VU·슬롯마다 한 번뿐 {per_vu:?}"
            );
            for r in of {
                assert!(
                    r.token.starts_with("tok-"),
                    "{mode:?} {path}: 준비 값이 아닌 {}",
                    r.token
                );
            }
        }
    }
}
