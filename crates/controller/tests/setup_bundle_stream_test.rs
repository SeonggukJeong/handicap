//! 준비 결과 벌이 진짜 gRPC 스트림으로 가는 길과, `Register`의 벌 능력 칸이 풀 항목까지 가는 길
//! (setup-share A). 손 부하기는 `mod common`.
mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{Caps, HandWorker, Mode, boot, create_scenario, poll, wait_pool};
use handicap_controller::grpc::coordinator::PendingAssignment;
use handicap_controller::store::runs::{self, Profile};
use handicap_engine::{SetCookie, SetupBundle};
use handicap_proto::v1 as pb;
use serde_json::json;

const LONG: Duration = Duration::from_secs(3600);

async fn next_bundle(w: &mut HandWorker) -> pb::SetupBundle {
    tokio::time::timeout(Duration::from_secs(5), w.bundles.recv())
        .await
        .expect("no bundle within 5s")
        .expect("stream closed")
}

/// 배정과 벌 3개를 받아 순서와 내용을 본다.
async fn expect_three_bundles(w: &mut HandWorker) {
    let a = w.next_assignment().await;
    assert_eq!(a.setup_bundle_count, 3);
    for i in 0..3 {
        let b = next_bundle(w).await;
        assert_eq!(b.values["token"], format!("tok{i}"));
        assert_eq!(b.cookies.len(), 1);
        assert_eq!(b.cookies[0].url, "http://h/login");
        assert_eq!(b.cookies[0].header, format!("sid=c{i}").into_bytes());
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn registered_worker_receives_bundles_and_resend_repeats_them() {
    let env = boot(Mode::Plain).await;
    let sid = create_scenario(&env).await;
    let scenario = handicap_controller::store::scenarios::get(&env.db, &sid)
        .await
        .unwrap()
        .unwrap();
    let profile: Profile =
        serde_json::from_value(json!({ "vus": 4, "duration_seconds": 60 })).unwrap();
    let run_id = runs::insert(&env.db, &sid, &scenario.yaml, &profile, &json!({}), None)
        .await
        .unwrap()
        .id;
    let bundles: Arc<[Arc<SetupBundle>]> = (0..3)
        .map(|i| {
            Arc::new(SetupBundle {
                values: Arc::new([("token".to_string(), format!("tok{i}"))].into()),
                cookies: vec![SetCookie {
                    url: "http://h/login".into(),
                    header: format!("sid=c{i}").into_bytes(),
                }],
            })
        })
        .collect();
    env.coord
        .enqueue(
            run_id.clone(),
            PendingAssignment {
                scenario_yaml: scenario.yaml.clone(),
                profile: pb::Profile {
                    vus: 4,
                    duration_seconds: 60,
                    ..Default::default()
                },
                env: Default::default(),
                data_bindings: vec![],
                stair: None,
                setup_bundles: Some(bundles),
                checks_body: false,
                decodes_charset: false,
                failure_fields: None,
                has_mix: false,
            },
            1,
            4,
            None,
            LONG,
            LONG,
        )
        .await;

    let mut first = HandWorker::connect(&env, "w1", &run_id, "h", Caps::CURRENT, true).await;
    expect_three_bundles(&mut first).await;
    // 옛 스트림을 열어 둔 채 같은 이름으로 다시 등록한다(닫으면 run이 실패로 끝난다).
    let mut again = HandWorker::connect(&env, "w1", &run_id, "h", Caps::CURRENT, true).await;
    expect_three_bundles(&mut again).await;
    assert!(again.bundles.try_recv().is_err());
    assert!(first.bundles.try_recv().is_err());
}

/// `Register.accepts_setup_bundles`가 풀 항목에 그대로 적히고, 다시 등록하면 새 값이 된다.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn register_bundle_flag_reaches_pool_entry() {
    let env = boot(Mode::Pool).await;
    let old = Caps {
        accepts_setup_bundles: false,
        ..Caps::CURRENT
    };
    let _new = HandWorker::connect(&env, "w-new", "", "h", Caps::CURRENT, true).await;
    // 거짓인 proto3 칸은 와이어에 실리지 않는다 — 칸을 모르는 옛 부하기의 `Register`와 같다.
    let _old = HandWorker::connect(&env, "w-old", "", "h", old, true).await;
    wait_pool(&env, 2).await;
    let ids = ["w-new".to_string(), "w-old".to_string()];
    assert_eq!(
        env.coord.pool_workers_without_bundles(&ids).await,
        ["w-old"]
    );

    let _upgraded = HandWorker::connect(&env, "w-old", "", "h", Caps::CURRENT, true).await;
    poll(Duration::from_secs(5), || async {
        env.coord
            .pool_workers_without_bundles(&ids)
            .await
            .is_empty()
            .then_some(())
    })
    .await;
    // 항목이 없어져서 빈 것이 아니라 새 값으로 남아 있다.
    assert_eq!(env.coord.pool_idle_count().await, 2);
}
