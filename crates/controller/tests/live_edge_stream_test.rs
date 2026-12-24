//! 실행 중 지표의 `live_edge`(usage-fixes 2c, ADR-0069 「2c」): 손 부하기가 보낸
//! 「몇 초까지 보냈음」 신호가 `GET /api/runs/{id}/metrics`에 어떻게 나오는지.
mod common;

use std::time::Duration;

use common::*;
use handicap_controller::grpc::coordinator::PendingAssignment;
use handicap_controller::store::runs::{self, Profile};
use handicap_proto::v1 as pb;
use serde_json::{Value, json};

/// 풀 부하기 둘(a·b)이 유휴 사슬까지 끝낸 채 run 하나를 받고 `Running`이 된 상태.
async fn pool_run(
    b_caps: Caps,
    b_answers_pings: bool,
) -> (Env, HandWorker, HandWorker, String, pb::RunAssignment) {
    let env = boot(Mode::Pool).await;
    let a = HandWorker::connect(&env, "a", "", "h", Caps::CURRENT, true).await;
    let b = HandWorker::connect(&env, "b", "", "h", b_caps, b_answers_pings).await;
    wait_pool(&env, 2).await;
    a.wait_idle_chain().await;
    if b_answers_pings {
        b.wait_idle_chain().await;
    }
    let sid = create_scenario(&env).await;
    let run_id = create_run(&env, &sid, 2).await;
    let (mut a, mut b) = (a, b);
    let asg_a = a.next_assignment().await;
    let _ = b.next_assignment().await;
    wait_status(&env, &run_id, "running").await;
    (env, a, b, run_id, asg_a)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pool_edge_reports_late_worker() {
    let (env, a, b, run_id, asg) = pool_run(Caps::CURRENT, true).await;
    assert!(asg.wants_reported_through);
    let t_b = now_s() - 10;
    b.through(&run_id, t_b).await;
    // 호스트 이름은 첫 상태 메시지를 보낸 뒤에야 나온다.
    let first = poll(Duration::from_secs(5), || async {
        a.through(&run_id, now_s() - 1).await;
        let edge = metrics(&env, &run_id).await.get("live_edge").cloned()?;
        (edge["late_workers"][0]["worker_id"] == json!("b")).then_some(edge)
    })
    .await;
    assert_eq!(first["late_workers"][0]["hostname"], Value::Null, "{first}");
    b.health(&run_id, "h").await;
    let late = poll(Duration::from_secs(5), || async {
        a.through(&run_id, now_s() - 1).await;
        let edge = metrics(&env, &run_id).await["live_edge"].clone();
        (edge["late_workers"][0]["hostname"] == json!("h")).then_some(edge)
    })
    .await;
    assert_eq!(
        late["late_workers"],
        json!([{ "worker_id": "b", "number": 2, "hostname": "h" }])
    );
    assert_eq!(late["complete_through"], json!(t_b));
    assert_eq!(late["caught_up"], json!(false));

    // 따라잡으면 안내가 거두어진다.
    let edge = poll(Duration::from_secs(5), || async {
        let t = now_s() - 1;
        a.through(&run_id, t).await;
        b.through(&run_id, t).await;
        let edge = metrics(&env, &run_id).await["live_edge"].clone();
        (edge["late_workers"] == json!([]) && edge["caught_up"] == json!(true)).then_some(edge)
    })
    .await;
    assert_eq!(edge["late_workers"], json!([]));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn old_worker_or_no_clock_has_no_edge() {
    // 신호를 못 보내는 옛 부하기가 섞인 run.
    let old = Caps {
        applies_clock_offset: true,
        reports_through: false,
        accepts_setup_bundles: true,
        checks_body: true,
        decodes_charset: true,
        collects_failure_fields: true,
        runs_request_mix: true,
        applies_connection_mode: true,
        counts_connections: false,
    };
    let (env, a, b, run_id, _) = pool_run(old, true).await;
    for _ in 0..6 {
        a.through(&run_id, now_s() - 1).await;
        b.through(&run_id, now_s() - 1).await;
        assert!(metrics(&env, &run_id).await.get("live_edge").is_none());
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert_eq!(run_status(&env, &run_id).await, "running");

    // Pong에 답하지 않아 시계를 맞추지 못한 부하기가 섞인 run.
    let (env, a, b, run_id, _) = pool_run(Caps::CURRENT, false).await;
    for _ in 0..6 {
        a.through(&run_id, now_s() - 1).await;
        b.through(&run_id, now_s() - 1).await;
        assert!(metrics(&env, &run_id).await.get("live_edge").is_none());
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert_eq!(run_status(&env, &run_id).await, "running");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn foreign_signal_is_dropped() {
    let (env, a, _b, run_id, _) = pool_run(Caps::CURRENT, true).await;
    // a만 제 이름으로 보낸다. b는 신호가 없어 셈에서 빠진다. 값은 고정 — 같은 스트림의
    // 순서가 장벽이라 시간에 기대지 않는다.
    let t0 = now_s() - 2;
    a.through(&run_id, t0).await;
    poll(Duration::from_secs(5), || async {
        let m = metrics(&env, &run_id).await;
        (m["live_edge"]["complete_through"] == json!(t0)).then_some(())
    })
    .await;
    // a의 스트림이 b의 이름으로, 또 다른 run으로 보낸 신호는 버려진다.
    a.through_as("b", &run_id, t0 - 7).await;
    a.through_as("a", "other-run", t0 - 7).await;
    // 장벽: 뒤에 보낸 제 신호가 처리됐으면 앞의 신호도 처리됐다. 새어 들어왔으면 `t0 - 7`에 묶인다.
    a.through(&run_id, t0 + 1).await;
    poll(Duration::from_secs(5), || async {
        let m = metrics(&env, &run_id).await;
        (m["live_edge"]["complete_through"] == json!(t0 + 1)).then_some(())
    })
    .await;
}

/// run마다 띄운 스트림이 같은 이름으로 다른 run의 신호를 보내면 버려진다(그 run의 줄이 있어도).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn per_run_stream_drops_signal_for_another_run() {
    let env = boot(Mode::Local).await;
    let sid = create_scenario(&env).await;
    let run1 = create_run(&env, &sid, 1).await;
    let run2 = create_run(&env, &sid, 1).await;
    let mut w1 = HandWorker::connect(&env, "w", &run1, "h", Caps::CURRENT, true).await;
    let mut w2 = HandWorker::connect(&env, "w", &run2, "h", Caps::CURRENT, true).await;
    let _ = w1.next_assignment().await;
    let _ = w2.next_assignment().await;
    wait_status(&env, &run1, "running").await;
    wait_status(&env, &run2, "running").await;
    let t2 = now_s() - 3;
    w2.through(&run2, t2).await;
    poll(Duration::from_secs(5), || async {
        let m = metrics(&env, &run2).await;
        (m["live_edge"]["complete_through"] == json!(t2)).then_some(())
    })
    .await;
    // 스트림 1이 run 2의 더 큰 값을 보낸다 — 받았다면 run 2의 `through`가 커진다.
    w1.through_as("w", &run2, t2 + 2).await;
    // 장벽: 같은 스트림의 뒤 신호가 처리되면 앞의 것도 처리됐다.
    let t1 = now_s() - 1;
    w1.through(&run1, t1).await;
    poll(Duration::from_secs(5), || async {
        let m = metrics(&env, &run1).await;
        (m["live_edge"]["complete_through"] == json!(t1)).then_some(())
    })
    .await;
    assert_eq!(
        metrics(&env, &run2).await["live_edge"]["complete_through"],
        json!(t2)
    );
}

/// 중단한 run(DB는 `aborted`, 부하기가 답하지 않아 메모리 표에는 남음)은 키가 없다.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn aborted_run_still_in_memory_has_no_edge() {
    let env = boot(Mode::Local).await;
    let sid = create_scenario(&env).await;
    let run_id = create_run(&env, &sid, 1).await;
    let mut w = HandWorker::connect(&env, "w1", &run_id, "h", Caps::CURRENT, true).await;
    let _ = w.next_assignment().await;
    wait_status(&env, &run_id, "running").await;
    poll(Duration::from_secs(5), || async {
        w.through(&run_id, now_s() - 1).await;
        metrics(&env, &run_id).await.get("live_edge").cloned()
    })
    .await;
    let resp = env
        .http
        .post(format!("{}/api/runs/{run_id}/abort", env.rest_base))
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_success(), "{}", resp.status());
    for _ in 0..5 {
        w.through(&run_id, now_s() - 1).await;
        assert_eq!(run_status(&env, &run_id).await, "aborted");
        assert!(metrics(&env, &run_id).await.get("live_edge").is_none());
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn signal_alone_does_not_cancel_first_load() {
    let env = boot(Mode::Pool).await;
    let mut w = HandWorker::connect(&env, "w", "", "h", Caps::CURRENT, true).await;
    wait_pool(&env, 1).await;
    w.wait_idle_chain().await;
    let sid = create_scenario(&env).await;
    let profile: Profile =
        serde_json::from_value(json!({ "vus": 1, "duration_seconds": 60 })).unwrap();
    let scenario = handicap_controller::store::scenarios::get(&env.db, &sid)
        .await
        .unwrap()
        .unwrap();
    let row = runs::insert(&env.db, &sid, &scenario.yaml, &profile, &json!({}), None)
        .await
        .unwrap();
    let run_id = row.id;
    let reserved = env.coord.reserve_idle_pool(&run_id, 1).await;
    assert_eq!(reserved.len(), 1);
    env.coord
        .enqueue(
            run_id.clone(),
            PendingAssignment {
                scenario_yaml: scenario.yaml.clone(),
                profile: pb::Profile {
                    vus: 1,
                    duration_seconds: 60,
                    ..Default::default()
                },
                env: Default::default(),
                data_bindings: vec![],
                stair: None,
                setup_bundles: None,
                checks_body: false,
                decodes_charset: false,
                failure_fields: None,
                has_mix: false,
            },
            1,
            1,
            None,
            Duration::from_secs(2),
            Duration::from_secs(3600),
        )
        .await;
    env.coord
        .assign_pool_workers(&run_id, reserved, 600_000)
        .await
        .unwrap();
    let _ = w.next_assignment().await;
    // 신호만 보내고 지표는 한 번도 보내지 않는다 → 시작 감시가 지금처럼 run을 실패시킨다.
    let msg = poll(Duration::from_secs(10), || async {
        w.through(&run_id, now_s() - 1).await;
        let v = get_json(&env, &format!("/api/runs/{run_id}")).await;
        (v["status"] == json!("failed")).then(|| v["message"].as_str().unwrap_or("").to_string())
    })
    .await;
    assert!(msg.contains("produced no load within"), "{msg}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn per_run_local_worker_has_edge() {
    let env = boot(Mode::Local).await;
    let sid = create_scenario(&env).await;
    let run_id = create_run(&env, &sid, 1).await;
    let mut w = HandWorker::connect(&env, "w1", &run_id, "h", Caps::CURRENT, true).await;
    let asg = w.next_assignment().await;
    assert!(asg.wants_reported_through);
    wait_status(&env, &run_id, "running").await;
    let t = now_s() - 1;
    let edge = poll(Duration::from_secs(5), || async {
        w.through(&run_id, t).await;
        metrics(&env, &run_id).await.get("live_edge").cloned()
    })
    .await;
    assert_eq!(edge["complete_through"], json!(t));
    assert_eq!(edge["late_workers"], json!([]));

    // 이 PC에서 띄우는 dispatcher가 아니면(시계를 믿을 수 없다) 키가 없다.
    let env = boot(Mode::Plain).await;
    let sid = create_scenario(&env).await;
    let run_id = create_run(&env, &sid, 1).await;
    let mut w = HandWorker::connect(&env, "w1", &run_id, "h", Caps::CURRENT, true).await;
    let _ = w.next_assignment().await;
    wait_status(&env, &run_id, "running").await;
    for _ in 0..6 {
        w.through(&run_id, now_s() - 1).await;
        assert!(metrics(&env, &run_id).await.get("live_edge").is_none());
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn terminal_run_has_no_edge() {
    let env = boot(Mode::Local).await;
    let sid = create_scenario(&env).await;
    let run_id = create_run(&env, &sid, 1).await;
    let mut w = HandWorker::connect(&env, "w1", &run_id, "h", Caps::CURRENT, true).await;
    let _ = w.next_assignment().await;
    wait_status(&env, &run_id, "running").await;
    poll(Duration::from_secs(5), || async {
        w.through(&run_id, now_s() - 1).await;
        metrics(&env, &run_id).await.get("live_edge").cloned()
    })
    .await;
    w.status(&run_id, pb::run_status::Phase::Completed).await;
    wait_status(&env, &run_id, "completed").await;
    assert!(metrics(&env, &run_id).await.get("live_edge").is_none());
}
