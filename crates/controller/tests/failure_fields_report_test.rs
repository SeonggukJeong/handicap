//! 리포트 JSON의 `ReportStep.failure_fields`(body-check B1 R5) — 실제 `build_report_for_run` 경로.
//! DB에 run·창 칸·사전 항목을 직접 넣는다.

use handicap_controller::api::runs::build_report_for_run;
use handicap_controller::failure_fields::{FailureFieldsSnapshot, SnapshotStep};
use handicap_controller::steady::Basis;
use handicap_controller::store;
use handicap_controller::store::metrics::{FailureValueRow, MetricRow, insert_batch_with_fields};
use handicap_controller::store::runs::{Profile, RunStatus};
use handicap_proto::v1 as pb;
use prost::Message;
use serde_json::Value;

const T0: i64 = 1_700_000_000_000;
const SECONDS: i64 = 40;
/// 메시지 칸을 고른 스텝.
const A: &str = "A";
/// 코드 칸만 고른 스텝 — 기록 없음이 되게 NULL 행을 섞는다.
const B: &str = "B";
/// 칸을 고르지 않은 스텝.
const C: &str = "C";

fn snapshot() -> FailureFieldsSnapshot {
    FailureFieldsSnapshot {
        max_values: 100,
        max_chars: 200,
        steps: vec![
            SnapshotStep {
                step_id: A.into(),
                code: "$.code".into(),
                message: Some("$.message".into()),
            },
            SnapshotStep {
                step_id: B.into(),
                code: "$.err".into(),
                message: None,
            },
        ],
    }
}

/// 초 오프셋 `o`의 스텝 A 실패: 짝수 초엔 코드 "E1" 2건(메시지 "M"), 3의 배수 초엔 「칸 없음」 1건.
fn a_fails(o: i64) -> (u64, u64) {
    (
        if o % 2 == 0 { 2 } else { 0 },
        if o % 3 == 0 { 1 } else { 0 },
    )
}

fn cell(run_id: &str, o: i64, step: &str, ec: u64, ff: Option<Vec<u8>>) -> MetricRow {
    MetricRow {
        run_id: run_id.into(),
        ts_second: T0 / 1000 + o,
        step_id: step.into(),
        worker_id: "w0".into(),
        count: ec as i64 + 5,
        error_count: ec as i64,
        hdr_histogram: Vec::new(),
        status_counts: "{}".into(),
        failed_hdr_histogram: None,
        failure_kinds: None,
        failure_fields: ff,
    }
}

async fn seed(db: &store::Db, with_snapshot: bool, steady: bool) -> String {
    use handicap_controller::store::open_loop::insert_worker_start;
    let yaml = "version: 1\nname: ff\nsteps: []\n";
    let mut p = serde_json::json!({
        "vus": 2, "ramp_up_seconds": 10, "duration_seconds": SECONDS,
    });
    if steady {
        p["steady"] =
            serde_json::json!({"ramp_seconds": 10, "hold_seconds": 30, "discard_seconds": 5});
    }
    let mut profile: Profile = serde_json::from_value(p).unwrap();
    handicap_controller::steady::normalize_steady(&mut profile).unwrap();
    sqlx::query(
        "INSERT OR IGNORE INTO scenarios(id, name, yaml, created_at, updated_at, version) \
         VALUES('S-ff','ff',?,1,1,1)",
    )
    .bind(yaml)
    .execute(db)
    .await
    .unwrap();
    let snap = with_snapshot.then(|| snapshot().to_json());
    let row = store::runs::insert_run(
        db,
        store::runs::NewRun {
            scenario_id: "S-ff",
            scenario_yaml: yaml,
            profile: &profile,
            env: &serde_json::json!({}),
            label: None,
            failure_fields_snapshot: snap.as_deref(),
            request_mix_snapshot: None,
        },
    )
    .await
    .unwrap();
    store::runs::set_status(
        db,
        &row.id,
        RunStatus::Completed,
        Some(T0),
        Some(T0 + SECONDS * 1000),
    )
    .await
    .unwrap();
    insert_worker_start(db, &row.id, "w0", T0).await.unwrap();
    let mut rows = Vec::new();
    for o in 0..SECONDS {
        let (coded, missing) = a_fails(o);
        let ec = coded + missing;
        let ff = (ec > 0).then(|| {
            pb::FailureFields {
                codes: if coded > 0 {
                    vec![pb::FailureCode {
                        code_id: 0,
                        count: coded,
                        message: Some(0),
                        varies: false,
                    }]
                } else {
                    vec![]
                },
                missing,
                ..Default::default()
            }
            .encode_to_vec()
        });
        rows.push(cell(&row.id, o, A, ec, ff));
        // B: 실패 1건인데 칸이 NULL(걸러진 창) → 기록 없음.
        rows.push(cell(&row.id, o, B, u64::from(o == 7), None));
        rows.push(cell(&row.id, o, C, 1, None));
    }
    let values = vec![
        FailureValueRow {
            run_id: row.id.clone(),
            worker_id: "w0".into(),
            step_id: A.into(),
            slot: 0,
            id: 0,
            text: "E1".into(),
            truncated: false,
        },
        FailureValueRow {
            run_id: row.id.clone(),
            worker_id: "w0".into(),
            step_id: A.into(),
            slot: 1,
            id: 0,
            text: "M".into(),
            truncated: false,
        },
    ];
    insert_batch_with_fields(db, &rows, &[], &values)
        .await
        .unwrap();
    row.id
}

async fn report_json(db: &store::Db, id: &str, basis: Option<Basis>) -> Value {
    let r = build_report_for_run(db, id, basis, None).await.unwrap();
    serde_json::to_value(&r).unwrap()
}

fn step<'a>(json: &'a Value, id: &str) -> &'a serde_json::Map<String, Value> {
    json["steps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["step_id"] == id)
        .unwrap_or_else(|| panic!("step {id}"))
        .as_object()
        .unwrap()
}

/// 기대 (코드 E1 건수, 칸 없음 건수) — `keep`을 만족하는 초만.
fn expected(keep: impl Fn(i64) -> bool) -> (u64, u64) {
    (0..SECONDS).filter(|o| keep(*o)).fold((0, 0), |(c, m), o| {
        let (a, b) = a_fails(o);
        (c + a, m + b)
    })
}

#[tokio::test]
async fn report_json_shape() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let id = seed(&db, true, false).await;
    let json = report_json(&db, &id, None).await;

    // 키 이름·순서는 직렬화 글자로 본다(serde_json `Map`은 키를 정렬해 들고 있다).
    let raw =
        serde_json::to_string(&build_report_for_run(&db, &id, None, None).await.unwrap()).unwrap();
    let (coded, missing) = expected(|_| true);
    let want_a = format!(
        r#""failure_fields":{{"code_path":"$.code","message_path":"$.message","max_values":100,"max_chars":200,"counts":{{"codes":[{{"value":"E1","truncated":false,"count":{coded},"message":{{"state":"same","text":"M","truncated":false}}}}],"no_body":0,"not_json":0,"missing":{missing},"not_scalar":0,"other":0}}}}"#
    );
    assert!(raw.contains(&want_a), "{raw}");
    assert!(
        raw.contains(r#""failure_fields":{"code_path":"$.err","max_values":100,"max_chars":200,"counts":null}"#),
        "{raw}"
    );

    let a = step(&json, A);
    let ff = a["failure_fields"].as_object().expect("A failure_fields");
    assert_eq!(ff["code_path"], "$.code");
    assert_eq!(ff["message_path"], "$.message");
    assert_eq!(ff["max_values"], 100);
    assert_eq!(ff["max_chars"], 200);
    let counts = ff["counts"].as_object().expect("counts object");
    assert_eq!(
        counts["codes"],
        serde_json::json!([{
            "value": "E1", "truncated": false, "count": coded,
            "message": {"state": "same", "text": "M", "truncated": false}
        }])
    );
    assert_eq!(counts["missing"], missing);
    assert_eq!(a["error_count"].as_u64().unwrap(), coded + missing);

    // B: 기록 없음 → counts 키가 있고 null, 메시지 칸을 안 골랐으니 message_path 키 없음.
    let b = step(&json, B);
    let ff = b["failure_fields"].as_object().expect("B failure_fields");
    assert!(ff.contains_key("counts"));
    assert!(ff["counts"].is_null());
    assert!(!ff.contains_key("message_path"));
    assert_eq!(ff["code_path"], "$.err");

    // C: 스냅샷에 없는 스텝 → 키 없음.
    assert!(!step(&json, C).contains_key("failure_fields"));

    // 양방향: 직렬화한 JSON을 다시 ReportJson으로 읽는다.
    let back: handicap_controller::report::ReportJson =
        serde_json::from_value(json.clone()).unwrap();
    assert_eq!(serde_json::to_value(&back).unwrap(), json);
}

#[tokio::test]
async fn old_run_has_no_key() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let id = seed(&db, false, false).await;
    let json = report_json(&db, &id, None).await;
    for s in [A, B, C] {
        assert!(!step(&json, s).contains_key("failure_fields"), "{s}");
    }
}

#[tokio::test]
async fn steady_basis_uses_range() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let id = seed(&db, true, true).await;
    let steady = report_json(&db, &id, Some(Basis::Steady)).await;
    let whole = report_json(&db, &id, Some(Basis::Whole)).await;
    assert_eq!(steady["basis"]["selected"], "steady");
    assert_eq!(whole["basis"]["selected"], "whole");
    let win = &steady["basis"]["window"];
    let lo = win["start_ms"].as_i64().unwrap() / 1000;
    let hi = win["end_ms"].as_i64().unwrap() / 1000;
    let base = T0 / 1000;
    let in_window = |o: i64| base + o >= lo && base + o < hi;

    for (json, want) in [(&steady, expected(in_window)), (&whole, expected(|_| true))] {
        let a = step(json, A);
        let c = &a["failure_fields"]["counts"];
        assert_eq!(c["codes"][0]["count"].as_u64().unwrap(), want.0);
        assert_eq!(c["missing"].as_u64().unwrap(), want.1);
        // 불변식: 그 기준의 error_count와 합이 같다.
        assert_eq!(a["error_count"].as_u64().unwrap(), want.0 + want.1);
    }
    assert!(
        expected(in_window).0 < expected(|_| true).0,
        "window {lo}..{hi}"
    );
    // B의 NULL 행(o=7)은 유지 구간 밖이면 그 기준에선 기록 있음.
    let b_steady = &step(&steady, B)["failure_fields"]["counts"];
    // NULL 행(o == 7)이 유지 구간 밖이어야 이 단언이 「범위 밖 NULL 행은 무시」를 잠근다.
    assert!(!in_window(7), "window {lo}..{hi}");
    assert_eq!(!in_window(7), !b_steady.is_null(), "window {lo}..{hi}");
    assert!(step(&whole, B)["failure_fields"]["counts"].is_null());
}
