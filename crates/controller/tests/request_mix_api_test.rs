//! run 설정 `request_mix`의 저장과 검사(run 생성·프리셋·예약).

mod common;

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use handicap_controller::dispatcher::NoopDispatcher;
use handicap_controller::grpc::coordinator::CoordinatorState;
use handicap_controller::{app, store};
use handicap_engine::request_mix::RequestMix;
use serde_json::{Value, json};
use tower::ServiceExt;

const YAML: &str = "version: 1\nname: mix\nsteps:\n  - id: a\n    name: 목록 조회\n    type: http\n    request:\n      method: GET\n      url: http://x/list\n  - id: b\n    name: 구매하기\n    type: http\n    request:\n      method: POST\n      url: http://x/buy\n";

/// `b`를 뺀 시나리오.
const YAML_WITHOUT_B: &str = "version: 1\nname: mix\nsteps:\n  - id: a\n    name: 목록 조회\n    type: http\n    request:\n      method: GET\n      url: http://x/list\n";

async fn make_app() -> axum::Router {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let coord = CoordinatorState::new(db.clone());
    app::router(app::AppState {
        db,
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

async fn send(app: &axum::Router, method: Method, uri: &str, body: Value) -> (StatusCode, Value) {
    let req = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn seed_scenario(app: &axum::Router) -> String {
    let (status, v) = send(app, Method::POST, "/api/scenarios", json!({ "yaml": YAML })).await;
    assert_eq!(status, StatusCode::CREATED, "{v}");
    v["id"].as_str().unwrap().to_string()
}

fn row_a() -> Value {
    json!({ "steps": [{ "id": "a", "url": "GET http://x/list" }] })
}

fn row_b() -> Value {
    json!({ "steps": [{ "id": "b", "url": "POST http://x/buy" }] })
}

fn mix_of(rows: Vec<Value>, values: Vec<f64>) -> Value {
    json!({
        "entry": "rate",
        "rows": rows,
        "points": [{ "name": "마감", "at_seconds": 0, "values": values }],
        "repeat": 1,
        "length_seconds": 10
    })
}

fn mix() -> Value {
    mix_of(vec![row_a(), row_b()], vec![2.0, 2.0])
}

fn profile() -> Value {
    json!({ "request_mix": mix(), "max_in_flight": 3 })
}

/// `b`의 줄이 없는 설정.
fn mismatched_profile() -> Value {
    json!({ "request_mix": mix_of(vec![row_a()], vec![2.0]), "max_in_flight": 3 })
}

fn run_body(sid: &str, profile: Value) -> Value {
    json!({ "scenario_id": sid, "profile": profile })
}

fn preset_body(name: &str, profile: Value) -> Value {
    json!({ "name": name, "profile": profile, "env": {} })
}

fn schedule_body(sid: &str, profile: Value, enabled: bool) -> Value {
    json!({
        "name": "nightly",
        "scenario_id": sid,
        "profile": profile,
        "env": {},
        "trigger": { "kind": "cron", "cron_expr": "0 2 * * *" },
        "enabled": enabled,
    })
}

fn error_of(v: &Value) -> &str {
    v["error"].as_str().unwrap_or_default()
}

#[tokio::test]
async fn conflicting_fields_are_400() {
    let app = make_app().await;
    let sid = seed_scenario(&app).await;
    let stages = json!([{ "target": 1, "duration_seconds": 1 }]);
    // (칸, 값)
    let cases = [
        (
            "stair",
            json!({ "targets": [1, 2], "hold_seconds": 20, "ramp_seconds": 1, "discard_seconds": 0 }),
        ),
        (
            "steady",
            json!({ "ramp_seconds": 0, "hold_seconds": 30, "discard_seconds": 5 }),
        ),
        ("vu_stages", stages.clone()),
        ("stages", stages),
        ("target_rps", json!(5)),
        ("vus", json!(1)),
        ("duration_seconds", json!(1)),
        ("ramp_up_seconds", json!(1)),
        ("think_time", json!({ "min_ms": 1, "max_ms": 2 })),
    ];
    for (field, value) in cases {
        let mut p = profile();
        p[field] = value;
        let (status, v) = send(&app, Method::POST, "/api/runs", run_body(&sid, p)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{field}: {v}");
        assert_eq!(
            error_of(&v),
            format!("요청별 목표(request_mix)에는 {field}을 함께 쓸 수 없습니다")
        );
    }

    let (status, v) = send(
        &app,
        Method::POST,
        "/api/runs",
        run_body(&sid, json!({ "request_mix": mix() })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        error_of(&v),
        "요청별 목표(request_mix)는 max_in_flight가 필요합니다"
    );

    for slots in [0, 10_001] {
        let (status, v) = send(
            &app,
            Method::POST,
            "/api/runs",
            run_body(
                &sid,
                json!({ "request_mix": mix(), "max_in_flight": slots }),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(error_of(&v), "max_in_flight must be between 1 and 10000");
    }
}

#[tokio::test]
async fn worker_count_only_needs_slots() {
    let app = make_app().await;
    let sid = seed_scenario(&app).await;
    let uri = format!("/api/scenarios/{sid}/presets");
    let body = |name: &str, slots: u32| {
        preset_body(
            name,
            json!({
                "request_mix": mix_of(vec![row_a(), row_b()], vec![0.3, 0.3]),
                "worker_count": 3,
                "max_in_flight": slots
            }),
        )
    };
    let (status, v) = send(&app, Method::POST, &uri, body("ok", 3)).await;
    assert_eq!(status, StatusCode::CREATED, "{v}");
    let (status, v) = send(&app, Method::POST, &uri, body("short", 2)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        error_of(&v),
        "worker_count=3이면 max_in_flight >= 3 필요 (워커당 ≥1 슬롯)"
    );
}

#[tokio::test]
async fn mismatch_is_400_everywhere() {
    let app = make_app().await;
    let sid = seed_scenario(&app).await;
    let presets = format!("/api/scenarios/{sid}/presets");

    let (status, preset) = send(&app, Method::POST, &presets, preset_body("p", profile())).await;
    assert_eq!(status, StatusCode::CREATED, "{preset}");
    let preset_uri = format!("/api/presets/{}", preset["id"].as_str().unwrap());
    let (status, schedule) = send(
        &app,
        Method::POST,
        "/api/schedules",
        schedule_body(&sid, profile(), true),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{schedule}");
    let schedule_uri = format!("/api/schedules/{}", schedule["id"].as_str().unwrap());

    let mut other = schedule_body(&sid, mismatched_profile(), true);
    other["name"] = json!("other");
    let cases = [
        (
            Method::POST,
            "/api/runs".to_string(),
            run_body(&sid, mismatched_profile()),
        ),
        (
            Method::POST,
            presets,
            preset_body("q", mismatched_profile()),
        ),
        (
            Method::PUT,
            preset_uri,
            preset_body("p", mismatched_profile()),
        ),
        (Method::POST, "/api/schedules".to_string(), other),
        (
            Method::PUT,
            schedule_uri,
            schedule_body(&sid, mismatched_profile(), true),
        ),
    ];
    for (method, uri, body) in cases {
        let (status, v) = send(&app, method.clone(), &uri, body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{method} {uri}: {v}");
        assert!(
            error_of(&v).contains("스텝 「구매하기」의 목표가 없습니다"),
            "{method} {uri}: {v}"
        );
    }
}

fn mix_in(v: &Value) -> RequestMix {
    serde_json::from_value(v["profile"]["request_mix"].clone()).unwrap()
}

/// run에 남긴 스냅샷의 시작 횟수와 부하기가 받은 구간이 같은 계산 결과다.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn run_create_accepts_and_stores() {
    use common::{Caps, HandWorker, Mode, boot, get_json};
    use handicap_controller::request_mix::Snapshot;
    use handicap_engine::request_mix::segments_of;

    // `b`는 두 번째 시점에서 `a`보다 많다 — 흐름이 하나라 적은 그대로는 만들 수 없다(그래도 받는다).
    let mix = json!({
        "entry": "rate",
        "rows": [row_a(), row_b()],
        "points": [
            { "name": "시작", "at_seconds": 0, "values": [2.0, 2.0] },
            { "name": "마감", "at_seconds": 10, "values": [3.0, 6.0] }
        ],
        "repeat": 2
    });
    let sent: RequestMix = serde_json::from_value(mix.clone()).unwrap();

    let env = boot(Mode::Plain).await;
    let post = async |uri: &str, body: Value| {
        let resp = env
            .http
            .post(format!("{}{uri}", env.rest_base))
            .json(&body)
            .send()
            .await
            .unwrap();
        let status = resp.status();
        let v: Value = resp.json().await.unwrap();
        assert_eq!(status, StatusCode::CREATED, "{v}");
        v["id"].as_str().unwrap().to_string()
    };
    let sid = post("/api/scenarios", json!({ "yaml": YAML })).await;
    let run_id = post(
        "/api/runs",
        run_body(&sid, json!({ "request_mix": mix, "max_in_flight": 3 })),
    )
    .await;

    let got = get_json(&env, &format!("/api/runs/{run_id}")).await;
    assert_eq!(mix_in(&got), sent);

    let stored: String = sqlx::query_scalar("SELECT request_mix_snapshot FROM runs WHERE id = ?")
        .bind(&run_id)
        .fetch_one(&env.db)
        .await
        .unwrap();
    let snapshot = Snapshot::parse(&stored).unwrap();
    // 줄 둘이 모두 흐름 하나에 1번씩 → 가장 가까운 답은 두 목표의 평균.
    let starts: Vec<(u32, &[f64])> = snapshot
        .points
        .iter()
        .map(|p| (p.at_seconds, p.starts.as_slice()))
        .collect();
    assert!((starts[0].1[0] - 2.0).abs() < 1e-9, "{starts:?}");
    assert!((starts[1].1[0] - 4.5).abs() < 1e-9, "{starts:?}");

    let mut worker = HandWorker::connect(&env, "w0", &run_id, "h", Caps::CURRENT, true).await;
    let profile = worker.next_assignment().await.profile.unwrap();
    let wire = profile.request_mix.unwrap();
    let segments: Vec<_> = segments_of(&starts, snapshot.length_seconds)
        .into_iter()
        .map(|s| (s.duration_seconds, s.start, s.end))
        .collect();
    let received: Vec<_> = wire
        .segments
        .into_iter()
        .map(|s| (s.duration_seconds, s.start, s.end))
        .collect();
    assert_eq!(received, segments);
    assert_eq!(wire.repeat, 2);
    assert_eq!(wire.owner_weights, [3]);
    assert_eq!(wire.owner_index, 0);
    assert_eq!(profile.max_in_flight, Some(3));
}

#[tokio::test]
async fn preset_and_schedule_keep_request_mix() {
    let app = make_app().await;
    let sid = seed_scenario(&app).await;
    let sent: RequestMix = serde_json::from_value(mix()).unwrap();

    let (status, created) = send(
        &app,
        Method::POST,
        &format!("/api/scenarios/{sid}/presets"),
        preset_body("p", profile()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let uri = format!("/api/presets/{}", created["id"].as_str().unwrap());
    let (status, got) = send(&app, Method::GET, &uri, Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(mix_in(&got), sent);

    let (status, created) = send(
        &app,
        Method::POST,
        "/api/schedules",
        schedule_body(&sid, profile(), true),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let uri = format!("/api/schedules/{}", created["id"].as_str().unwrap());
    let (status, got) = send(&app, Method::GET, &uri, Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(mix_in(&got), sent);
}

#[tokio::test]
async fn mismatched_schedule_can_be_turned_off() {
    let app = make_app().await;
    let sid = seed_scenario(&app).await;
    let (status, created) = send(
        &app,
        Method::POST,
        "/api/schedules",
        schedule_body(&sid, profile(), true),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let uri = format!("/api/schedules/{}", created["id"].as_str().unwrap());

    let (status, v) = send(
        &app,
        Method::PUT,
        &format!("/api/scenarios/{sid}"),
        json!({ "yaml": YAML_WITHOUT_B, "version": 1 }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{v}");

    let (status, v) = send(
        &app,
        Method::PUT,
        &uri,
        schedule_body(&sid, profile(), false),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{v}");
    let (status, v) = send(
        &app,
        Method::PUT,
        &uri,
        schedule_body(&sid, json!({ "request_mix": mix() }), false),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{v}");
    assert_eq!(
        error_of(&v),
        "요청별 목표(request_mix)는 max_in_flight가 필요합니다"
    );
    let (status, v) = send(
        &app,
        Method::PUT,
        &uri,
        schedule_body(&sid, profile(), true),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{v}");
}
