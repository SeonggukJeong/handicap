//! 중단·실패한 run의 남은 마지막 보고(usage-fixes 2c, R8·R9 서버 쪽): 한 부하기가 끝 보고를 해서
//! run이 메모리 표를 떠나도, 아직 안 보낸 부하기를 `GET /api/runs/{id}`의 `reports_pending`과
//! `GET /api/runs/{id}/report`의 `reports_pending: true`가 알린다.
mod common;

use std::time::Duration;

use common::*;
use handicap_proto::v1 as pb;
use serde_json::{Value, json};

/// 풀 부하기 a·b가 유휴 사슬까지 끝낸 채 run 하나를 받고 `Running`이 된 상태.
async fn pool_run() -> (Env, HandWorker, HandWorker, String) {
    let env = boot(Mode::Pool).await;
    let a = HandWorker::connect(&env, "a", "", "h", Caps::CURRENT, true).await;
    let b = HandWorker::connect(&env, "b", "", "h", Caps::CURRENT, true).await;
    wait_pool(&env, 2).await;
    a.wait_idle_chain().await;
    b.wait_idle_chain().await;
    let sid = create_scenario(&env).await;
    let run_id = create_run(&env, &sid, 2).await;
    let (mut a, mut b) = (a, b);
    let _ = a.next_assignment().await;
    let _ = b.next_assignment().await;
    wait_status(&env, &run_id, "running").await;
    (env, a, b, run_id)
}

async fn abort(env: &Env, run_id: &str) {
    let resp = env
        .http
        .post(format!("{}/api/runs/{run_id}/abort", env.rest_base))
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_success(), "abort: {}", resp.status());
}

async fn run_pending(env: &Env, run_id: &str) -> Value {
    get_json(env, &format!("/api/runs/{run_id}")).await["reports_pending"].clone()
}

async fn report(env: &Env, run_id: &str) -> Value {
    get_json(env, &format!("/api/runs/{run_id}/report")).await
}

/// 두 응답 모두에 `reports_pending` 키가 없다.
async fn assert_nothing_pending(env: &Env, run_id: &str) {
    let run = get_json(env, &format!("/api/runs/{run_id}")).await;
    assert!(
        !run.as_object().unwrap().contains_key("reports_pending"),
        "{run}"
    );
    let rep = report(env, run_id).await;
    assert!(
        !rep.as_object().unwrap().contains_key("reports_pending"),
        "리포트에 키가 남음"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pending_shows_from_abort_until_last_report() {
    let (env, a, b, run_id) = pool_run().await;
    abort(&env, &run_id).await;
    // 부하기가 아직 아무 답도 안 했다.
    assert_eq!(
        run_pending(&env, &run_id).await,
        json!([
            { "worker_id": "a", "number": 1, "hostname": null },
            { "worker_id": "b", "number": 2, "hostname": null }
        ])
    );
    assert_eq!(report(&env, &run_id).await["reports_pending"], json!(true));

    // a의 끝 보고 → run이 표를 떠나도 b는 남는다.
    a.status(&run_id, pb::run_status::Phase::Aborted).await;
    poll(Duration::from_secs(5), || async {
        let p = run_pending(&env, &run_id).await;
        (p.as_array().is_some_and(|v| v.len() == 1) && p[0]["worker_id"] == json!("b"))
            .then_some(())
    })
    .await;
    assert_eq!(report(&env, &run_id).await["reports_pending"], json!(true));

    // b가 묶음을 보낸 *뒤* 끝 보고 → 키가 사라지고, 그 리포트에 b의 마지막 묶음이 들어 있다.
    b.batch(&run_id, now_s() - 1, 7).await;
    b.status(&run_id, pb::run_status::Phase::Aborted).await;
    poll(Duration::from_secs(5), || async {
        run_pending(&env, &run_id).await.is_null().then_some(())
    })
    .await;
    assert_nothing_pending(&env, &run_id).await;
    let rep = report(&env, &run_id).await;
    assert_eq!(rep["summary"]["count"], json!(7), "{}", rep["summary"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn running_and_completed_have_no_key() {
    let (env, a, b, run_id) = pool_run().await;
    let run = get_json(&env, &format!("/api/runs/{run_id}")).await;
    assert_eq!(run["status"], json!("running"));
    assert!(!run.as_object().unwrap().contains_key("reports_pending"));

    a.status(&run_id, pb::run_status::Phase::Completed).await;
    b.status(&run_id, pb::run_status::Phase::Completed).await;
    wait_status(&env, &run_id, "completed").await;
    assert_nothing_pending(&env, &run_id).await;
}

/// 이 시험은 처리기 끝의 `report_stream_closed` 호출을 빼도 `pool_stream_closed` →
/// `worker_disconnected` 길로 통과한다 — 함수의 동작은 coordinator 인라인
/// `late_close_of_old_stream_keeps_other_run`이 보고, 처리기 끝의 호출 자리를 따로 보는 시험은
/// 없다(spec이 요구하는 중복 안전망).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn stream_close_drops_worker() {
    let (env, a, b, run_id) = pool_run().await;
    abort(&env, &run_id).await;
    a.status(&run_id, pb::run_status::Phase::Aborted).await;
    poll(Duration::from_secs(5), || async {
        let p = run_pending(&env, &run_id).await;
        (p.as_array().is_some_and(|v| v.len() == 1)).then_some(())
    })
    .await;
    drop(b); // 마지막 보고 없이 스트림이 닫힌다.
    poll(Duration::from_secs(5), || async {
        run_pending(&env, &run_id).await.is_null().then_some(())
    })
    .await;
    assert_nothing_pending(&env, &run_id).await;
}

/// b가 새 스트림으로 유휴 재등록 — 옛 스트림은 열린 채 — 해도 「마지막 보고를 받는 중」에 남지 않는다.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn reregister_before_old_stream_closes() {
    let (env, a, _b_old, run_id) = pool_run().await;
    abort(&env, &run_id).await;
    a.status(&run_id, pb::run_status::Phase::Aborted).await;
    poll(Duration::from_secs(5), || async {
        let p = run_pending(&env, &run_id).await;
        (p.as_array().is_some_and(|v| v.len() == 1)).then_some(())
    })
    .await;
    let _b_new = HandWorker::connect(&env, "b", "", "h", Caps::CURRENT, true).await;
    poll(Duration::from_secs(5), || async {
        run_pending(&env, &run_id).await.is_null().then_some(())
    })
    .await;
    assert_nothing_pending(&env, &run_id).await;
}
