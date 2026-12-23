use std::collections::BTreeSet;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use handicap_controller::dispatcher::NoopDispatcher;
use handicap_controller::grpc::coordinator::CoordinatorState;
use handicap_controller::jennifer::client::gzip;
use handicap_controller::store::jennifer::{self as js, SampleInsert};
use handicap_controller::store::runs::{self, RunStatus};
use handicap_controller::store::scenarios;
use handicap_controller::{app, store};
use serde_json::{Value, json};
use tower::ServiceExt;

const SCENARIO_YAML: &str = "version: 1\nname: jennifer-pods-fixture\nsteps: []\n";
const T0: i64 = 1_000_000;
const DOMAIN: i64 = 10000;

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

async fn call(
    app: &axum::Router,
    m: Method,
    uri: &str,
    content_type: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, String) {
    let mut builder = Request::builder().method(m).uri(uri);
    if let Some(ct) = content_type {
        builder = builder.header("content-type", ct);
    }
    let req = builder
        .body(match body {
            Some(b) => Body::from(b.to_string()),
            None => Body::empty(),
        })
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, String::from_utf8_lossy(&bytes).into_owned())
}

async fn get(app: &axum::Router, uri: &str) -> (StatusCode, String) {
    call(app, Method::GET, uri, None, None).await
}

async fn post(app: &axum::Router, uri: &str, body: Value) -> (StatusCode, String) {
    call(app, Method::POST, uri, Some("application/json"), Some(body)).await
}

fn parse(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|e| panic!("JSON이 아닌 응답({e}): {text}"))
}

async fn make_run(db: &store::Db) -> String {
    let scenario: handicap_engine::Scenario = serde_yaml::from_str(SCENARIO_YAML).unwrap();
    let sc = scenarios::insert(db, &scenario, SCENARIO_YAML)
        .await
        .unwrap();
    let profile: runs::Profile =
        serde_json::from_value(json!({"vus": 1, "duration_seconds": 20})).unwrap();
    runs::insert(db, &sc.id, SCENARIO_YAML, &profile, &json!({}), None)
        .await
        .unwrap()
        .id
}

fn snapshot_json() -> String {
    json!({
        "connection_id": 1,
        "connection_name": "Jennifer",
        "poll_seconds": 5,
        "node_cores": 8,
        "mode": "selected",
        "domain_ids": [DOMAIN],
        "baselines": {},
        "workers_local": true,
    })
    .to_string()
}

fn body(items: &[(&str, &str)]) -> Vec<u8> {
    let parts: Vec<String> = items
        .iter()
        .map(|(name, rest)| {
            if rest.is_empty() {
                format!(r#"{{"instanceName":"{name}"}}"#)
            } else {
                format!(r#"{{"instanceName":"{name}",{rest}}}"#)
            }
        })
        .collect();
    gzip(format!(r#"{{"result":[{}]}}"#, parts.join(",")).as_bytes())
}

async fn sample(db: &store::Db, run: &str, domain_id: i64, seq: i64, recv: i64, b: Option<&[u8]>) {
    js::insert_sample(
        db,
        &SampleInsert {
            run_id: run,
            connection_id: 1,
            domain_id,
            seq,
            sent_ms: recv - 100,
            recv_ms: recv,
            ok: b.is_some(),
            error_kind: if b.is_some() { None } else { Some("timeout") },
            http_status: None,
            body_gz: b,
        },
    )
    .await
    .unwrap();
}

/// 도메인 10000에 5행: 실패 하나 + 본문 넷(pod a·b·c·d).
async fn insert_fixture_rows(db: &store::Db, run: &str) {
    sample(db, run, DOMAIN, 0, T0 + 2_000, None).await;
    let rows: [Vec<u8>; 4] = [
        body(&[
            (
                "a",
                r#""procCPU":0.10,"heapUsed":100,"procMemory":200,"tps":2"#,
            ),
            (
                "b",
                r#""procCPU":0.30,"heapUsed":90,"procMemory":210,"tps":4"#,
            ),
        ]),
        body(&[
            (
                "a",
                r#""procCPU":0.20,"heapUsed":110,"procMemory":220,"tps":4"#,
            ),
            ("b", r#""procCPU":0.10,"heapUsed":95,"procMemory":205"#),
            ("a", r#""procCPU":9.9"#),
        ]),
        body(&[
            (
                "a",
                r#""procCPU":0.40,"heapUsed":105,"procMemory":230,"tps":6"#,
            ),
            (
                "c",
                r#""procCPU":0.05,"heapUsed":200,"procMemory":60,"tps":1"#,
            ),
        ]),
        body(&[("a", r#""procCPU":5.0"#), ("d", r#""procCPU":7.0"#)]),
    ];
    for (i, b) in rows.iter().enumerate() {
        let seq = i as i64 + 1;
        sample(db, run, DOMAIN, seq, T0 + 2_000 + 5_000 * seq, Some(b)).await;
    }
}

/// `ended`가 `Some`이면 끝난 run, `None`이면 실행 중(`ended_at` NULL).
async fn seeded(ended: Option<i64>) -> (axum::Router, String, store::Db) {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let id = make_run(&db).await;
    match ended {
        Some(e) => runs::set_status(&db, &id, RunStatus::Completed, Some(T0), Some(e))
            .await
            .unwrap(),
        None => runs::set_status(&db, &id, RunStatus::Running, Some(T0), None)
            .await
            .unwrap(),
    }
    js::insert_run(&db, &id, Some(&snapshot_json()), T0, ended, None)
        .await
        .unwrap();
    insert_fixture_rows(&db, &id).await;
    (make_app(db.clone()), id, db)
}

fn pods_uri(run: &str, domain: i64) -> String {
    format!("/api/runs/{run}/jennifer/pods?domain_id={domain}")
}

fn series_uri(run: &str) -> String {
    format!("/api/runs/{run}/jennifer/pods/series")
}

fn key_set(v: &Value) -> BTreeSet<&str> {
    v.as_object().unwrap().keys().map(String::as_str).collect()
}

fn names_of(v: &Value) -> Vec<&str> {
    v["pods"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect()
}

#[tokio::test]
async fn pods_returns_summary() {
    let (app, id, _db) = seeded(Some(T0 + 20_000)).await;
    let (s, t) = get(&app, &pods_uri(&id, DOMAIN)).await;
    assert_eq!(s, StatusCode::OK, "{t}");
    let v = parse(&t);
    assert_eq!(v["domain_id"], DOMAIN);
    assert_eq!(v["slots"], 5);
    assert_eq!(v["truncated"], false);
    assert_eq!(names_of(&v), ["a", "b", "c"]);
    assert_eq!(v["top"]["proc_cpu"], json!(["a", "b", "c"]));
    assert_eq!(v["pods"][0]["cpu_spark"], json!([null, 0.1, 0.2, 0.4]));
}

#[tokio::test]
async fn pods_wire_keys_exact() {
    let (app, id, _db) = seeded(Some(T0 + 20_000)).await;
    let (s, t) = get(&app, &pods_uri(&id, DOMAIN)).await;
    assert_eq!(s, StatusCode::OK, "{t}");
    let v = parse(&t);
    assert_eq!(
        key_set(&v),
        BTreeSet::from(["domain_id", "slots", "truncated", "pods", "top"])
    );
    let pod = &v["pods"][0];
    assert_eq!(
        key_set(pod),
        BTreeSet::from([
            "name",
            "cpu_max",
            "cpu_avg",
            "heap_max",
            "mem_max",
            "tps_avg",
            "first_ms",
            "last_ms",
            "appeared",
            "gone",
            "cpu_spark"
        ])
    );
    assert_eq!(
        key_set(&v["top"]),
        BTreeSet::from(["proc_cpu", "heap_used", "proc_memory"])
    );
}

#[tokio::test]
async fn pods_404_cases() {
    let (app, id, db) = seeded(Some(T0 + 20_000)).await;
    let (s, _) = get(&app, &pods_uri(&id, DOMAIN)).await;
    assert_eq!(s, StatusCode::OK, "같은 앱에서 정상 요청은 200이어야 한다");

    let not_found = |s: StatusCode, t: &str, what: &str| {
        assert_eq!(s, StatusCode::NOT_FOUND, "{what}: {t}");
        assert_eq!(parse(t)["error"], "not found", "{what}");
    };

    let (s, t) = get(&app, &pods_uri("nope", DOMAIN)).await;
    not_found(s, &t, "run 없음");

    let (s, t) = get(&app, &pods_uri(&id, 99999)).await;
    not_found(s, &t, "그 도메인 표본 없음");

    let no_record = make_run(&db).await;
    sample(&db, &no_record, DOMAIN, 0, T0 + 2_000, None).await;
    let (s, t) = get(&app, &pods_uri(&no_record, DOMAIN)).await;
    not_found(s, &t, "run_jennifer 없음");

    let no_snapshot = make_run(&db).await;
    runs::set_status(
        &db,
        &no_snapshot,
        RunStatus::Completed,
        Some(T0),
        Some(T0 + 20_000),
    )
    .await
    .unwrap();
    js::insert_run(&db, &no_snapshot, None, T0, Some(T0), Some("note"))
        .await
        .unwrap();
    sample(&db, &no_snapshot, DOMAIN, 0, T0 + 2_000, None).await;
    let (s, t) = get(&app, &pods_uri(&no_snapshot, DOMAIN)).await;
    not_found(s, &t, "snapshot NULL");

    let never_started = make_run(&db).await;
    js::insert_run(&db, &never_started, Some(&snapshot_json()), T0, None, None)
        .await
        .unwrap();
    sample(&db, &never_started, DOMAIN, 0, T0 + 2_000, None).await;
    let (s, t) = get(&app, &pods_uri(&never_started, DOMAIN)).await;
    not_found(s, &t, "started_at NULL");

    for uri in [&series_uri("nope"), &series_uri(&no_snapshot)] {
        let (s, t) = post(&app, uri, json!({"domain_id": DOMAIN, "names": ["a"]})).await;
        not_found(s, &t, "series");
    }
    let (s, t) = post(
        &app,
        &series_uri(&id),
        json!({"domain_id": 99999, "names": ["a"]}),
    )
    .await;
    not_found(s, &t, "series 그 도메인 표본 없음");
}

#[tokio::test]
async fn pods_bad_domain_id_is_400() {
    let (app, id, _db) = seeded(Some(T0 + 20_000)).await;
    let (s, _) = get(&app, &pods_uri(&id, DOMAIN)).await;
    assert_eq!(s, StatusCode::OK);
    for uri in [
        format!("/api/runs/{id}/jennifer/pods?domain_id=abc"),
        format!("/api/runs/{id}/jennifer/pods"),
    ] {
        let (s, t) = get(&app, &uri).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{uri}: {t}");
    }
}

#[tokio::test]
async fn pods_unended_run_uses_latest_recv() {
    let (app, id, db) = seeded(None).await;
    // 이 도메인의 가장 늦은 값은 T0 + 22_000 — end_ms가 22_000이면 길이 4가 된다.
    sample(&db, &id, DOMAIN + 1, 0, T0 + 40_000, None).await;
    let (s, t) = get(&app, &pods_uri(&id, DOMAIN)).await;
    assert_eq!(s, StatusCode::OK, "{t}");
    let v = parse(&t);
    assert_eq!(names_of(&v), ["a", "b", "c", "d"]);
    assert_eq!(v["pods"][0]["cpu_spark"].as_array().unwrap().len(), 8);
}

#[tokio::test]
async fn series_returns_arrays() {
    let (app, id, _db) = seeded(Some(T0 + 20_000)).await;
    let (s, t) = post(
        &app,
        &series_uri(&id),
        json!({"domain_id": DOMAIN, "names": ["a", "nope"]}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{t}");
    let v = parse(&t);
    assert_eq!(
        key_set(&v),
        BTreeSet::from(["domain_id", "slots", "series"])
    );
    assert_eq!(v["domain_id"], DOMAIN);
    assert_eq!(v["slots"], 5);
    let lines = v["series"].as_array().expect("series는 배열");
    assert_eq!(lines.len(), 2);
    for line in lines {
        assert_eq!(
            key_set(line),
            BTreeSet::from([
                "name",
                "proc_cpu",
                "heap_used",
                "proc_memory",
                "response_time"
            ])
        );
    }
    let a = &lines[0];
    assert_eq!(a["name"], "a");
    assert_eq!(a["proc_cpu"], json!([null, 0.1, 0.2, 0.4, 5.0]));
    let nope = &lines[1];
    assert_eq!(nope["name"], "nope");
    for key in ["proc_cpu", "heap_used", "proc_memory", "response_time"] {
        assert_eq!(nope[key], json!([null, null, null, null, null]), "{key}");
    }
}

/// pod 이름은 응답에서 객체 키가 되지 않는다 — `__proto__`라는 pod도 이름 그대로 오간다.
#[tokio::test]
async fn proto_named_pod_round_trips() {
    let (app, id, db) = seeded(Some(T0 + 40_000)).await;
    let b = body(&[("__proto__", r#""procCPU":9.0,"heapUsed":50,"tps":1"#)]);
    sample(&db, &id, DOMAIN, 5, T0 + 30_000, Some(&b)).await;

    let (s, t) = get(&app, &pods_uri(&id, DOMAIN)).await;
    assert_eq!(s, StatusCode::OK, "{t}");
    let v = parse(&t);
    assert_eq!(v["top"]["proc_cpu"], json!(["__proto__", "d", "a"]));
    assert!(names_of(&v).contains(&"__proto__"));

    let (s, t) = post(
        &app,
        &series_uri(&id),
        json!({"domain_id": DOMAIN, "names": ["__proto__", "a"]}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{t}");
    let v = parse(&t);
    let lines = v["series"].as_array().expect("series는 배열");
    assert_eq!(lines[0]["name"], "__proto__");
    assert_eq!(
        lines[0]["proc_cpu"],
        json!([null, null, null, null, null, 9.0])
    );
    assert_eq!(
        lines[0]["heap_used"],
        json!([null, null, null, null, null, 50.0])
    );
    assert_eq!(lines[1]["name"], "a");
}

#[tokio::test]
async fn series_body_over_16_kib_is_rejected() {
    let (app, id, _db) = seeded(Some(T0 + 20_000)).await;
    let ok = json!({"domain_id": DOMAIN, "names": ["a"]});
    let (s, t) = post(&app, &series_uri(&id), ok).await;
    assert_eq!(s, StatusCode::OK, "{t}");
    // 이름 칸 검증보다 먼저 막히는지 보려고, 크기만 큰 올바른 JSON을 보낸다.
    let filler = "x".repeat(17 * 1024);
    let big = json!({"domain_id": DOMAIN, "names": ["a"], "pad": filler});
    assert!(big.to_string().len() > 16 * 1024);
    let (s, t) = post(&app, &series_uri(&id), big).await;
    assert_eq!(s, StatusCode::PAYLOAD_TOO_LARGE, "{t}");
}

#[tokio::test]
async fn series_rejects_bad_names() {
    let (app, id, _db) = seeded(Some(T0 + 20_000)).await;
    let (s, _) = post(
        &app,
        &series_uri(&id),
        json!({"domain_id": DOMAIN, "names": ["a"]}),
    )
    .await;
    assert_eq!(s, StatusCode::OK);

    let count = "pod 이름은 1개 이상 3개 이하로 보내야 합니다";
    let size = "pod 이름은 1바이트 이상 512바이트 이하여야 합니다";
    let dup = "같은 pod 이름을 두 번 보낼 수 없습니다";
    let long = "a".repeat(513);
    let cases: Vec<(Value, &str)> = vec![
        (json!([]), count),
        (json!(["a", "b", "c", "d"]), count),
        (json!([""]), size),
        (json!([long]), size),
        (json!(["a", "a"]), dup),
    ];
    for (names, msg) in cases {
        let (s, t) = post(
            &app,
            &series_uri(&id),
            json!({"domain_id": DOMAIN, "names": names}),
        )
        .await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{names}: {t}");
        assert_eq!(parse(&t)["error"], msg, "{names}");
    }
    let exactly = "a".repeat(512);
    let (s, t) = post(
        &app,
        &series_uri(&id),
        json!({"domain_id": DOMAIN, "names": [exactly, "b", "c"]}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{t}");
}

#[tokio::test]
async fn series_needs_json_content_type() {
    let (app, id, _db) = seeded(Some(T0 + 20_000)).await;
    let payload = json!({"domain_id": DOMAIN, "names": ["a"]});
    let (s, _) = call(
        &app,
        Method::POST,
        &series_uri(&id),
        Some("application/json"),
        Some(payload.clone()),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    for ct in [None, Some("text/plain")] {
        let (s, t) = call(
            &app,
            Method::POST,
            &series_uri(&id),
            ct,
            Some(payload.clone()),
        )
        .await;
        assert_eq!(s, StatusCode::UNSUPPORTED_MEDIA_TYPE, "{ct:?}: {t}");
    }
}

#[tokio::test]
async fn series_rejects_unknown_keys() {
    let (app, id, _db) = seeded(Some(T0 + 20_000)).await;
    let (s, _) = post(
        &app,
        &series_uri(&id),
        json!({"domain_id": DOMAIN, "names": ["a"]}),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let (s, t) = post(
        &app,
        &series_uri(&id),
        json!({"domain_id": DOMAIN, "names": ["a"], "extra": 1}),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{t}");
}

#[tokio::test]
async fn b1_response_unchanged() {
    let (app, id, _db) = seeded(Some(T0 + 20_000)).await;
    let (s, t) = get(&app, &format!("/api/runs/{id}/jennifer")).await;
    assert_eq!(s, StatusCode::OK, "{t}");
    let v = parse(&t);
    assert!(!v.as_object().unwrap().contains_key("pods"));
    let domain = &v["domains"][0];
    assert_eq!(domain["domain_id"], DOMAIN);
    assert_eq!(
        key_set(domain),
        BTreeSet::from([
            "connection_id",
            "domain_id",
            "name",
            "t_ms",
            "ok",
            "lag_seconds",
            "pod_count",
            "metrics"
        ])
    );
}

/// 요청별 목표 run을 부하 시작을 기다리는 중에 중단하면 리포트와 Jennifer 응답에 「시작 전」으로 나온다.
/// 다른 방식의 run은 끝 시각이 시작보다 일러도 저장한 값 그대로다.
#[tokio::test]
async fn run_aborted_before_its_load_start_is_reported_as_not_started() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let scenario: handicap_engine::Scenario = serde_yaml::from_str(SCENARIO_YAML).unwrap();
    let sc = scenarios::insert(&db, &scenario, SCENARIO_YAML)
        .await
        .unwrap();
    let profile: runs::Profile = serde_json::from_value(json!({
        "vus": 0, "duration_seconds": 0, "max_in_flight": 5,
        "request_mix": {
            "entry": "rate",
            "rows": [{ "steps": [{ "id": "a", "url": "GET /a" }] }],
            "points": [{ "name": "", "at_seconds": 0, "values": [1.0] }],
            "repeat": 1, "length_seconds": 10
        }
    }))
    .unwrap();
    let id = runs::insert(&db, &sc.id, SCENARIO_YAML, &profile, &json!({}), None)
        .await
        .unwrap()
        .id;
    let start = store::now_ms() + 60_000;
    runs::set_status(&db, &id, RunStatus::Running, Some(start), None)
        .await
        .unwrap();
    js::insert_run(&db, &id, Some(&snapshot_json()), start, None, None)
        .await
        .unwrap();
    insert_fixture_rows(&db, &id).await;
    assert!(runs::abort_if_active(&db, &id).await.unwrap());
    let app = make_app(db.clone());

    let (status, text) = get(&app, &format!("/api/runs/{id}/report")).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let report = parse(&text);
    assert_eq!(report["run"]["started_at"], Value::Null, "{text}");
    assert!(report["run"]["ended_at"].is_i64(), "{text}");
    assert_eq!(report["summary"]["duration_seconds"], 0, "{text}");

    let (status, text) = get(&app, &format!("/api/runs/{id}/jennifer")).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let jennifer = parse(&text);
    assert_eq!(jennifer["t0_ms"], Value::Null, "{text}");
    assert_eq!(jennifer["end_ms"], Value::Null, "{text}");
    let (status, text) = get(&app, &pods_uri(&id, DOMAIN)).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{text}");

    let other = make_run(&db).await;
    runs::set_status(&db, &other, RunStatus::Completed, Some(T0), Some(T0 - 500))
        .await
        .unwrap();
    let (_, text) = get(&app, &format!("/api/runs/{other}/report")).await;
    let report = parse(&text);
    assert_eq!(report["run"]["started_at"], T0, "{text}");
    assert_eq!(report["run"]["ended_at"], T0 - 500, "{text}");
}
