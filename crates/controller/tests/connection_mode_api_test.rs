//! `Profile.connection_mode`: 저장·검사·기본값(run에만), 그리고 연결 방식을 모르는 옛 풀 부하기를
//! 부하 전에 막는 것. (connection-mode A1 R9·R11)

mod common;

use std::collections::HashMap;

use common::{Caps, Env, HandWorker, Mode, boot, wait_pool};
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};

const YAML: &str = "version: 1\nname: cm\nsteps:\n  - { id: \"01HX0000000000000000000002\", name: a, type: http, request: { method: GET, url: \"http://127.0.0.1:1/a\" }, assert: [{ status: 200 }] }\n";

const INVALID: &str = "connection_mode must be \"reuse\" or \"per_iteration\"";

async fn send(env: &Env, method: Method, path: &str, body: Option<Value>) -> (StatusCode, Value) {
    let mut req = env.http.request(method, format!("{}{path}", env.rest_base));
    if let Some(b) = body {
        req = req.json(&b);
    }
    let resp = req.send().await.unwrap();
    let status = resp.status();
    (status, resp.json().await.unwrap_or(Value::Null))
}

async fn setup(mode: Mode) -> (Env, String) {
    let env = boot(mode).await;
    let (st, v) = send(
        &env,
        Method::POST,
        "/api/scenarios",
        Some(json!({ "yaml": YAML })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "{v}");
    let sid = v["id"].as_str().unwrap().to_string();
    (env, sid)
}

fn closed(mode: Option<&str>) -> Value {
    let mut p = json!({ "vus": 2, "duration_seconds": 60 });
    if let Some(m) = mode {
        p["connection_mode"] = json!(m);
    }
    p
}

fn open(mode: Option<&str>) -> Value {
    let mut p = json!({
        "duration_seconds": 60,
        "target_rps": 20,
        "max_in_flight": 10,
        "worker_count": 2
    });
    if let Some(m) = mode {
        p["connection_mode"] = json!(m);
    }
    p
}

async fn create_run(env: &Env, sid: &str, profile: Value) -> (StatusCode, Value) {
    send(
        env,
        Method::POST,
        "/api/runs",
        Some(json!({ "scenario_id": sid, "profile": profile, "env": {} })),
    )
    .await
}

fn preset(sid: &str, name: &str, profile: Value) -> (String, Value) {
    (
        format!("/api/scenarios/{sid}/presets"),
        json!({ "name": name, "profile": profile, "env": {} }),
    )
}

fn schedule(sid: &str, name: &str, profile: Value) -> Value {
    json!({
        "name": name,
        "scenario_id": sid,
        "profile": profile,
        "env": {},
        "trigger": { "kind": "cron", "cron_expr": "0 3 * * *" }
    })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn new_run_stores_reuse_when_the_setting_is_absent() {
    let (env, sid) = setup(Mode::Plain).await;
    let open_one = json!({ "duration_seconds": 60, "target_rps": 20, "max_in_flight": 10 });
    for (profile, want) in [
        (closed(None), "reuse"),
        (open_one, "reuse"),
        (closed(Some("per_iteration")), "per_iteration"),
    ] {
        let (st, v) = create_run(&env, &sid, profile.clone()).await;
        assert_eq!(st, StatusCode::CREATED, "{v}");
        assert_eq!(v["profile"]["connection_mode"], want, "{profile}");
        let id = v["id"].as_str().unwrap();
        let (st, got) = send(&env, Method::GET, &format!("/api/runs/{id}"), None).await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(got["profile"]["connection_mode"], want, "{profile}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn unknown_connection_mode_is_400_for_run_preset_and_schedule() {
    let (env, sid) = setup(Mode::Plain).await;
    let (uri, body) = preset(&sid, "p", closed(Some("keep")));
    for (path, body) in [
        (
            "/api/runs".to_string(),
            json!({ "scenario_id": sid, "profile": closed(Some("keep")), "env": {} }),
        ),
        (uri, body),
        (
            "/api/schedules".to_string(),
            schedule(&sid, "s", closed(Some("keep"))),
        ),
    ] {
        let (st, v) = send(&env, Method::POST, &path, Some(body)).await;
        assert_eq!(st, StatusCode::BAD_REQUEST, "{path}: {v}");
        assert_eq!(v["error"], INVALID, "{path}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preset_and_schedule_keep_the_setting_as_received() {
    let (env, sid) = setup(Mode::Plain).await;
    for (i, mode) in [None, Some("per_iteration")].into_iter().enumerate() {
        let (uri, body) = preset(&sid, &format!("p{i}"), closed(mode));
        let (preset_st, p) = send(&env, Method::POST, &uri, Some(body)).await;
        assert_eq!(preset_st, StatusCode::CREATED, "{p}");
        let (sched_st, s) = send(
            &env,
            Method::POST,
            "/api/schedules",
            Some(schedule(&sid, &format!("s{i}"), closed(mode))),
        )
        .await;
        assert_eq!(sched_st, StatusCode::CREATED, "{s}");
        for v in [p, s] {
            let profile = v["profile"].as_object().unwrap();
            assert_eq!(
                profile.get("connection_mode").and_then(Value::as_str),
                mode,
                "{v}"
            );
        }
    }
}

/// 연결 방식을 모르는 옛 풀 부하기(`Register.applies_connection_mode` 거짓): 결과가 달라지는 run은
/// 부하 전에 막고 예약을 돌려놓는다. VU로 주는 이어 쓰기 run은 그대로 만든다.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pool_old_worker_connection_mode_rejected_before_load() {
    let (env, sid) = setup(Mode::Pool).await;
    let _new = HandWorker::connect(&env, "new-a", "", "h", Caps::CURRENT, true).await;
    let mut old = HandWorker::connect(
        &env,
        "old-b",
        "",
        "h",
        Caps {
            applies_connection_mode: false,
            ..Caps::CURRENT
        },
        true,
    )
    .await;
    wait_pool(&env, 2).await;

    for (profile, tail) in [
        (
            open(None),
            "옛 버전이라 도착률 방식에서 연결을 이어 쓰지 못합니다 — 그 부하기를 새 버전으로 올리세요",
        ),
        (
            closed(Some("per_iteration")),
            "옛 버전이라 「반복마다 새 연결」로 실행할 수 없습니다 — 그 부하기를 새 버전으로 올리세요",
        ),
    ] {
        let (st, v) = create_run(&env, &sid, profile.clone()).await;
        assert_eq!(st, StatusCode::BAD_REQUEST, "{profile}: {v}");
        let want = format!("부하기 old-b이(가) {tail}");
        assert_eq!(v["error"], want.as_str(), "{profile}");
        assert!(!want.contains("new-a"));
        assert_eq!(env.coord.pool_idle_count().await, 2, "{profile}");
    }
    assert!(old.assignments.try_recv().is_err());

    let (st, v) = create_run(&env, &sid, closed(None)).await;
    assert_eq!(st, StatusCode::CREATED, "{v}");
    let assignment = old.next_assignment().await;
    assert_eq!(assignment.run_id, v["id"].as_str().unwrap());
    assert_eq!(assignment.profile.unwrap().connection_mode, 0);
    let rows: HashMap<String, String> = sqlx::query_as("SELECT id, status FROM runs")
        .fetch_all(&env.db)
        .await
        .unwrap()
        .into_iter()
        .collect();
    assert_eq!(rows.values().filter(|s| *s == "failed").count(), 2);
}
