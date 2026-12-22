//! 본문 검사 줄이 든 run은 본문 검사를 모르는 옛 부하기(`Register.checks_body` 거짓)를 부하 전에
//! 막는다 — 풀 모드 예약 자리(`pool_old_worker_violation`). 준비를 컨트롤러가 나눠 실행하는 run의
//! 준비 스텝 본문 줄은 부하기로 가지 않으므로 옛 부하기를 막지 않는다. (body-check A1 R9)

mod common;

use std::collections::HashMap;
use std::time::Duration;

use common::{Caps, Env, HandWorker, Mode, boot, wait_pool};
use reqwest::StatusCode;
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const OLD: Caps = Caps {
    checks_body: false,
    decodes_charset: false,
    collects_failure_fields: false,
    ..Caps::CURRENT
};

const BODY_CHECK_TAIL: &str = " 옛 버전이라 응답 본문 검사를 할 수 없습니다 — 그 부하기를 새 버전으로 올리거나 본문 검사 줄을 빼고 실행하세요";

async fn create_scenario(env: &Env, yaml: &str) -> String {
    let resp = env
        .http
        .post(format!("{}/api/scenarios", env.rest_base))
        .json(&json!({ "yaml": yaml }))
        .send()
        .await
        .unwrap();
    let status = resp.status();
    let v: Value = resp.json().await.unwrap();
    assert!(status.is_success(), "{status}: {v}");
    v["id"].as_str().expect("scenario id").to_string()
}

/// 본 스텝 하나. `body_check`면 그 스텝에 본문 검사 줄이 하나 있다.
fn main_only_yaml(body_check: bool) -> String {
    let assert = if body_check {
        r#"[{ status: 200 }, { body: { path: "$.code", op: eq, value: "0000" } }]"#
    } else {
        "[{ status: 200 }]"
    };
    format!(
        "version: 1\nname: t\nsteps:\n  - {{ id: \"01HX0000000000000000000002\", name: me, type: http, request: {{ method: GET, url: \"http://127.0.0.1:1/me\" }}, assert: {assert} }}\n"
    )
}

async fn post_run(env: &Env, sid: &str, profile: &Value, force: bool) -> (StatusCode, Value) {
    let q = if force { "?force=true" } else { "" };
    let resp = env
        .http
        .post(format!("{}/api/runs{q}", env.rest_base))
        .json(&json!({ "scenario_id": sid, "profile": profile, "env": {} }))
        .send()
        .await
        .unwrap();
    (resp.status(), resp.json().await.unwrap())
}

/// 풀의 부하기 이름 → 묶인 run.
async fn assigned(env: &Env) -> HashMap<String, Option<String>> {
    env.coord
        .pool_snapshot(tokio::time::Instant::now())
        .await
        .into_iter()
        .map(|w| (w.worker_id, w.assigned_run))
        .collect()
}

/// run 행 전부(생성 순서): (status, message).
async fn run_rows(env: &Env) -> Vec<(String, Option<String>)> {
    sqlx::query_as("SELECT status, message FROM runs ORDER BY created_at, id")
        .fetch_all(&env.db)
        .await
        .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pool_old_worker_body_check_rejected_before_load() {
    let env = boot(Mode::Pool).await;
    let sid = create_scenario(&env, &main_only_yaml(true)).await;
    let _new = HandWorker::connect(&env, "w-new", "", "h", Caps::CURRENT, true).await;
    let mut old = HandWorker::connect(&env, "w-old", "", "h", OLD, true).await;
    wait_pool(&env, 2).await;

    let want = format!("부하기 w-old이(가){BODY_CHECK_TAIL}");
    let profile = json!({ "vus": 20, "duration_seconds": 60 });
    for (i, force) in [false, true].into_iter().enumerate() {
        let (st, body) = post_run(&env, &sid, &profile, force).await;
        assert_eq!(st, StatusCode::BAD_REQUEST, "force={force}: {body}");
        assert_eq!(body["error"], want.as_str());
        // 예약이 풀렸다.
        assert!(assigned(&env).await.values().all(Option::is_none));
        // run 행은 사유와 함께 failed.
        let rows = run_rows(&env).await;
        assert_eq!(rows.len(), i + 1);
        assert_eq!(rows[i].0, "failed");
        assert_eq!(rows[i].1.as_deref(), Some(want.as_str()));
    }
    assert!(old.assignments.try_recv().is_err());

    // 본문 검사 줄이 없는 run은 옛 부하기로도 그대로 시작한다.
    let plain = create_scenario(&env, &main_only_yaml(false)).await;
    let (st, body) = post_run(&env, &plain, &profile, false).await;
    assert_eq!(st, StatusCode::CREATED, "{body}");
    assert_eq!(
        old.next_assignment().await.run_id,
        body["id"].as_str().unwrap()
    );
}

/// 준비 스텝에만 본문 검사 줄이 있는 시나리오: 준비를 컨트롤러가 실행하는 run(`setup_share`)은
/// 옛 부하기도 받고, 준비가 부하기로 가는 run은 막는다.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn setup_share_body_check_only_in_setup_allows_old_worker() {
    let env = boot(Mode::Pool).await;
    let login = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/login"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "token": "t", "code": "0000" })),
        )
        .mount(&login)
        .await;
    let base = login.uri();
    let yaml = format!(
        r#"version: 1
name: shared
setup:
  steps:
    - {{ id: "01HX0000000000000000000001", name: login, type: http, request: {{ method: POST, url: "{base}/login" }}, assert: [{{ status: 200 }}, {{ body: {{ path: "$.code", op: eq, value: "0000" }} }}], extract: [{{ var: token, from: body, path: "$.token" }}] }}
steps:
  - {{ id: "01HX0000000000000000000002", name: me, type: http, request: {{ method: GET, url: "{base}/me", headers: {{ Authorization: "Bearer {{{{token}}}}" }} }}, assert: [] }}
"#
    );
    let sid = create_scenario(&env, &yaml).await;
    let mut old = HandWorker::connect(&env, "w-old", "", "h", OLD, true).await;
    wait_pool(&env, 1).await;

    // 준비가 부하기로 가는 run: 그 본문 줄 때문에 막힌다.
    let (st, body) = post_run(
        &env,
        &sid,
        &json!({ "vus": 2, "duration_seconds": 60 }),
        false,
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(
        body["error"],
        format!("부하기 w-old이(가){BODY_CHECK_TAIL}")
    );
    assert!(assigned(&env).await.values().all(Option::is_none));

    // 준비를 컨트롤러가 나눠 실행하는 run: 옛 부하기도 받는다.
    let shared = json!({ "vus": 2, "duration_seconds": 60, "setup_share": "once" });
    let (st, body) = post_run(&env, &sid, &shared, false).await;
    assert_eq!(st, StatusCode::CREATED, "{body}");
    let a = tokio::time::timeout(Duration::from_secs(10), old.assignments.recv())
        .await
        .expect("no Assignment within 10s")
        .expect("stream closed");
    assert_eq!(a.run_id, body["id"].as_str().unwrap());
    assert!(!a.scenario_yaml.contains("setup"), "{}", a.scenario_yaml);
}

const CHARSET_TAIL: &str = " 옛 버전이라 응답 글자 인코딩을 이 버전과 같게 읽지 못합니다 — 그 부하기를 새 버전으로 올리거나 본문 검사 줄과 응답 글자 인코딩을 빼고 실행하세요";

/// `response_charset`만 든 run(본문 검사 줄 없음): 본문 검사는 아는 부하기여도 인코딩 판단을
/// 모르면(`decodes_charset` 거짓) 부하 전에 막힌다.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pool_old_worker_charset_rejected_before_load() {
    let env = boot(Mode::Pool).await;
    let yaml = "version: 1\nname: t\nsteps:\n  - { id: \"01HX0000000000000000000002\", name: me, type: http, request: { method: GET, url: \"http://127.0.0.1:1/me\" }, assert: [{ status: 200 }], response_charset: euc-kr }\n";
    let sid = create_scenario(&env, yaml).await;
    let _new = HandWorker::connect(&env, "w-new", "", "h", Caps::CURRENT, true).await;
    let mut old = HandWorker::connect(
        &env,
        "w-old",
        "",
        "h",
        Caps {
            decodes_charset: false,
            ..Caps::CURRENT
        },
        true,
    )
    .await;
    wait_pool(&env, 2).await;

    let want = format!("부하기 w-old이(가){CHARSET_TAIL}");
    let profile = json!({ "vus": 20, "duration_seconds": 60 });
    for (i, force) in [false, true].into_iter().enumerate() {
        let (st, body) = post_run(&env, &sid, &profile, force).await;
        assert_eq!(st, StatusCode::BAD_REQUEST, "force={force}: {body}");
        assert_eq!(body["error"], want.as_str());
        assert!(assigned(&env).await.values().all(Option::is_none));
        let rows = run_rows(&env).await;
        assert_eq!(rows.len(), i + 1);
        assert_eq!(rows[i].0, "failed");
        assert_eq!(rows[i].1.as_deref(), Some(want.as_str()));
    }
    assert!(old.assignments.try_recv().is_err());
}

const FAILURE_FIELDS_TAIL: &str = " 옛 버전이라 실패 응답 칸을 모으지 못합니다 — 그 부하기를 새 버전으로 올리거나 스텝의 실패 응답 칸을 빼고 실행하세요";

/// 본 스텝에 실패 응답 칸(`failure_fields`)만 고른 run(본문 검사 줄 없음): 칸을 모으지 못하는
/// 부하기(`collects_failure_fields` 거짓)는 부하 전에 막힌다. 칸 없는 run은 옛 부하기도 받는다. (body-check B1 R8)
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn old_worker_blocked_for_failure_fields_scenario() {
    let env = boot(Mode::Pool).await;
    let yaml = "version: 1\nname: t\nsteps:\n  - { id: \"01HX0000000000000000000002\", name: me, type: http, request: { method: GET, url: \"http://127.0.0.1:1/me\" }, assert: [{ status: 200 }], failure_fields: { code: $.code } }\n";
    let sid = create_scenario(&env, yaml).await;
    let _new = HandWorker::connect(&env, "w-new", "", "h", Caps::CURRENT, true).await;
    let mut old = HandWorker::connect(
        &env,
        "w-old",
        "",
        "h",
        Caps {
            collects_failure_fields: false,
            ..Caps::CURRENT
        },
        true,
    )
    .await;
    wait_pool(&env, 2).await;

    let want = format!("부하기 w-old이(가){FAILURE_FIELDS_TAIL}");
    let profile = json!({ "vus": 20, "duration_seconds": 60 });
    for (i, force) in [false, true].into_iter().enumerate() {
        let (st, body) = post_run(&env, &sid, &profile, force).await;
        assert_eq!(st, StatusCode::BAD_REQUEST, "force={force}: {body}");
        assert_eq!(body["error"], want.as_str());
        assert!(assigned(&env).await.values().all(Option::is_none));
        let rows = run_rows(&env).await;
        assert_eq!(rows.len(), i + 1);
        assert_eq!(rows[i].0, "failed");
        assert_eq!(rows[i].1.as_deref(), Some(want.as_str()));
    }
    assert!(old.assignments.try_recv().is_err());

    // 칸 없는 run은 옛 부하기로도 그대로 시작한다.
    let plain = create_scenario(&env, &main_only_yaml(false)).await;
    let (st, body) = post_run(&env, &plain, &profile, false).await;
    assert_eq!(st, StatusCode::CREATED, "{body}");
    assert_eq!(
        old.next_assignment().await.run_id,
        body["id"].as_str().unwrap()
    );
}

const REQUEST_MIX_TAIL: &str = " 옛 버전이라 흐름 나누기가 든 시나리오를 실행할 수 없습니다 — 그 부하기를 새 버전으로 올리거나 흐름 나누기가 없는 시나리오로 실행하세요";

const NO_REQUEST_MIX: Caps = Caps {
    runs_request_mix: false,
    ..Caps::CURRENT
};

/// 흐름 하나짜리 `mix`. `flow_extra`는 그 흐름의 http 스텝에 덧붙이는 글자.
fn mix_yaml(flow_extra: &str) -> String {
    format!(
        "version: 1\nname: t\nsteps:\n  - {{ id: \"01HX0000000000000000000003\", name: m, type: mix, flows: [{{ name: buy, steps: [{{ id: \"01HX0000000000000000000002\", name: me, type: http, request: {{ method: GET, url: \"http://127.0.0.1:1/me\" }}, assert: [{{ status: 200 }}]{flow_extra} }}] }}] }}\n"
    )
}

/// 흐름 나누기를 실행할 줄 모르는 풀 부하기는 부하 전에 막힌다. (request-mix A1 R7)
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn old_worker_blocked_for_mix_scenario_in_pool() {
    let env = boot(Mode::Pool).await;
    let sid = create_scenario(&env, &mix_yaml("")).await;
    let _new = HandWorker::connect(&env, "w-new", "", "h", Caps::CURRENT, true).await;
    let mut old = HandWorker::connect(&env, "w-old", "", "h", NO_REQUEST_MIX, true).await;
    wait_pool(&env, 2).await;

    let want = format!("부하기 w-old이(가){REQUEST_MIX_TAIL}");
    let profile = json!({ "vus": 20, "duration_seconds": 60 });
    for (i, force) in [false, true].into_iter().enumerate() {
        let (st, body) = post_run(&env, &sid, &profile, force).await;
        assert_eq!(st, StatusCode::BAD_REQUEST, "force={force}: {body}");
        assert_eq!(body["error"], want.as_str());
        assert!(assigned(&env).await.values().all(Option::is_none));
        let rows = run_rows(&env).await;
        assert_eq!(rows.len(), i + 1);
        assert_eq!(rows[i].0, "failed");
        assert_eq!(rows[i].1.as_deref(), Some(want.as_str()));
    }
    assert!(old.assignments.try_recv().is_err());
}

/// run마다 띄운 옛 부하기는 등록에서 `AbortRun`을 받고 run이 같은 글로 실패한다.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn old_worker_blocked_for_mix_scenario_at_register() {
    let env = boot(Mode::Plain).await;
    let sid = create_scenario(&env, &mix_yaml("")).await;
    let profile = json!({ "vus": 2, "duration_seconds": 60 });
    let (st, body) = post_run(&env, &sid, &profile, false).await;
    assert_eq!(st, StatusCode::CREATED, "{body}");
    let run_id = body["id"].as_str().unwrap().to_string();

    let mut old = HandWorker::connect(&env, "w-old", &run_id, "h", NO_REQUEST_MIX, true).await;
    let reason = tokio::time::timeout(Duration::from_secs(5), old.abort_reasons.recv())
        .await
        .expect("no AbortRun within 5s")
        .expect("stream closed");
    let want = format!("부하기 w-old이(가){REQUEST_MIX_TAIL}");
    assert_eq!(reason, want);
    let rows = run_rows(&env).await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0, "failed");
    assert_eq!(rows[0].1.as_deref(), Some(want.as_str()));
    assert!(old.assignments.try_recv().is_err());
}

const REQUEST_TARGETS_TAIL: &str = " 옛 버전이라 요청별 목표로 실행할 수 없습니다 — 그 부하기를 새 버전으로 올리거나 다른 부하 방식으로 실행하세요";

/// `main_only_yaml`의 스텝을 초당 `rate`번 보내는 요청별 목표(시나리오에 `mix`가 없다).
fn request_targets_profile(rate: f64) -> Value {
    json!({
        "max_in_flight": 20,
        "request_mix": {
            "entry": "rate",
            "rows": [{ "steps": [{ "id": "01HX0000000000000000000002", "url": "GET http://127.0.0.1:1/me" }] }],
            "points": [{ "name": "", "at_seconds": 0, "values": [rate] }],
            "repeat": 1,
            "length_seconds": 60
        }
    })
}

/// `mix` 없는 시나리오라도 요청별 목표 run이면 옛 풀 부하기를 부하 전에 막는다. (request-mix A2 R7)
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn old_worker_blocked_for_request_targets_in_pool() {
    let env = boot(Mode::Pool).await;
    let sid = create_scenario(&env, &main_only_yaml(false)).await;
    let mut new = HandWorker::connect(&env, "w-new", "", "h", Caps::CURRENT, true).await;
    let mut old = HandWorker::connect(&env, "w-old", "", "h", NO_REQUEST_MIX, true).await;
    wait_pool(&env, 2).await;

    let want = format!("부하기 w-old이(가){REQUEST_TARGETS_TAIL}");
    for (i, force) in [false, true].into_iter().enumerate() {
        let (st, body) = post_run(&env, &sid, &request_targets_profile(20.0), force).await;
        assert_eq!(st, StatusCode::BAD_REQUEST, "force={force}: {body}");
        assert_eq!(body["error"], want.as_str());
        assert!(assigned(&env).await.values().all(Option::is_none));
        let rows = run_rows(&env).await;
        assert_eq!(rows.len(), i + 1);
        assert_eq!(rows[i].0, "failed");
        assert_eq!(rows[i].1.as_deref(), Some(want.as_str()));
    }
    assert!(old.assignments.try_recv().is_err());

    // 초당 1번이면 한 대(이름순으로 w-new)만 쓴다 — 표지가 있는 부하기는 받는다.
    let mut one = request_targets_profile(1.0);
    one["max_in_flight"] = json!(10);
    let (st, body) = post_run(&env, &sid, &one, false).await;
    assert_eq!(st, StatusCode::CREATED, "{body}");
    let assignment = new.next_assignment().await;
    assert_eq!(assignment.run_id, body["id"].as_str().unwrap());
    let mix = assignment.profile.unwrap().request_mix.unwrap();
    assert_eq!(mix.owner_weights, [10]);
    assert_eq!(mix.owner_index, 0);
}

/// 부하기 두 대는 같은 몫 목록을 받고, 번호와 그 번호의 슬롯 수가 다르다.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_pool_workers_get_their_own_request_target_share() {
    let env = boot(Mode::Pool).await;
    let sid = create_scenario(&env, &main_only_yaml(false)).await;
    let mut a = HandWorker::connect(&env, "w-a", "", "h", Caps::CURRENT, true).await;
    let mut b = HandWorker::connect(&env, "w-b", "", "h", Caps::CURRENT, true).await;
    wait_pool(&env, 2).await;

    let mut profile = request_targets_profile(20.0);
    profile["max_in_flight"] = json!(11);
    let (st, body) = post_run(&env, &sid, &profile, false).await;
    assert_eq!(st, StatusCode::CREATED, "{body}");

    let mut shares = Vec::new();
    for assignment in [a.next_assignment().await, b.next_assignment().await] {
        let profile = assignment.profile.unwrap();
        let slots = profile.max_in_flight.unwrap();
        let mix = profile.request_mix.unwrap();
        assert_eq!(mix.owner_weights, [6, 5]);
        assert_eq!(slots, mix.owner_weights[mix.owner_index as usize]);
        shares.push(mix.owner_index);
    }
    shares.sort_unstable();
    assert_eq!(shares, [0, 1]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn old_worker_blocked_for_request_targets_at_register() {
    let env = boot(Mode::Plain).await;
    let sid = create_scenario(&env, &main_only_yaml(false)).await;
    let (st, body) = post_run(&env, &sid, &request_targets_profile(1.0), false).await;
    assert_eq!(st, StatusCode::CREATED, "{body}");
    let run_id = body["id"].as_str().unwrap().to_string();

    let mut old = HandWorker::connect(&env, "w-old", &run_id, "h", NO_REQUEST_MIX, true).await;
    let reason = tokio::time::timeout(Duration::from_secs(5), old.abort_reasons.recv())
        .await
        .expect("no AbortRun within 5s")
        .expect("stream closed");
    let want = format!("부하기 w-old이(가){REQUEST_TARGETS_TAIL}");
    assert_eq!(reason, want);
    let rows = run_rows(&env).await;
    assert_eq!(rows[0].0, "failed");
    assert_eq!(rows[0].1.as_deref(), Some(want.as_str()));
    assert!(old.assignments.try_recv().is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn mixless_run_accepts_old_worker() {
    let env = boot(Mode::Pool).await;
    let sid = create_scenario(&env, &main_only_yaml(false)).await;
    let mut old = HandWorker::connect(&env, "w-old", "", "h", NO_REQUEST_MIX, true).await;
    wait_pool(&env, 1).await;

    let profile = json!({ "vus": 2, "duration_seconds": 60 });
    let (st, body) = post_run(&env, &sid, &profile, false).await;
    assert_eq!(st, StatusCode::CREATED, "{body}");
    assert_eq!(
        old.next_assignment().await.run_id,
        body["id"].as_str().unwrap()
    );
}

/// 실패 응답 칸과 흐름 나누기를 둘 다 못 하는 부하기에게는 실패 응답 칸 글이 먼저다.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn failure_fields_reason_comes_before_request_mix() {
    let env = boot(Mode::Pool).await;
    let sid = create_scenario(&env, &mix_yaml(", failure_fields: { code: $.code }")).await;
    let _old = HandWorker::connect(
        &env,
        "w-old",
        "",
        "h",
        Caps {
            collects_failure_fields: false,
            ..NO_REQUEST_MIX
        },
        true,
    )
    .await;
    wait_pool(&env, 1).await;

    let profile = json!({ "vus": 2, "duration_seconds": 60 });
    let (st, body) = post_run(&env, &sid, &profile, false).await;
    assert_eq!(st, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(
        body["error"],
        format!("부하기 w-old이(가){FAILURE_FIELDS_TAIL}")
    );
}
