//! 리포트의 `latency_basis` 블록(R13–R15): 기준 이름, 스텝별 두 기준 통계, 저장 판정.
//! DB에 창 행을 직접 넣는다 — 헤더까지 분포는 10ms, 본문까지 분포는 300ms, 일부 초에 실패.

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use handicap_controller::dispatcher::subprocess::SubprocessDispatcher;
use handicap_controller::grpc::coordinator::CoordinatorState;
use handicap_controller::store::metrics::{BodyMetricRow, MetricRow, insert_batch_with_body};
use handicap_controller::store::runs::{Profile, RunStatus};
use handicap_controller::{app, store};
use hdrhistogram::Histogram;
use hdrhistogram::serialization::{Serializer, V2Serializer};
use serde_json::Value;
use tower::ServiceExt;

const T0: i64 = 1_700_000_000_000;
const SECONDS: i64 = 40;
const OK_PER_SEC: u64 = 8;
const FAIL_PER_SEC: u64 = 2;
/// `o % FAIL_EVERY == 0`인 초에만 실패가 있다.
const FAIL_EVERY: i64 = 4;
const HDR_OK_US: u64 = 10_000;
const HDR_FAIL_US: u64 = 50_000;
const BODY_OK_US: u64 = 300_000;
const BODY_FAIL_US: u64 = 400_000;
const STEP: &str = "s";

fn fails_at(o: i64) -> u64 {
    if o % FAIL_EVERY == 0 { FAIL_PER_SEC } else { 0 }
}

/// 초 오프셋 `o`가 `keep`을 만족하는 초의 (통과, 실패) 건수 합.
fn expected(keep: impl Fn(i64) -> bool) -> (u64, u64) {
    (0..SECONDS)
        .filter(|o| keep(*o))
        .fold((0, 0), |(p, f), o| (p + OK_PER_SEC, f + fails_at(o)))
}

fn hdr_bytes(samples: &[u64]) -> Vec<u8> {
    if samples.is_empty() {
        return Vec::new();
    }
    let mut h = Histogram::<u64>::new_with_bounds(1, 60_000_000, 3).unwrap();
    for &v in samples {
        h.record(v).unwrap();
    }
    let mut buf = Vec::new();
    V2Serializer::new().serialize(&h, &mut buf).unwrap();
    buf
}

fn make_app(db: store::Db) -> axum::Router {
    let coord = CoordinatorState::new(db.clone());
    app::router(app::AppState {
        db: db.clone(),
        coord,
        dispatcher: Arc::new(SubprocessDispatcher::new(
            "/nonexistent".to_string(),
            "127.0.0.1:0".parse().unwrap(),
            db,
        )),
        ui_dir: None,
        settings: handicap_controller::settings::SettingsState::build(
            &std::collections::HashMap::new(),
            &[],
        ),
        scheduler_tz: chrono_tz::UTC,
        monitor: handicap_controller::monitor::MonitorSupervisor::default(),
    })
}

#[derive(Clone, Copy, PartialEq)]
enum BodyRows {
    /// 모든 창에 본문까지 행
    Full,
    /// 앞 절반 초에만
    Partial,
    /// 없음(옛 run)
    None,
}

struct Seed {
    basis: Option<&'static str>,
    steady: bool,
    criteria: Option<Value>,
    body: BodyRows,
}

impl Seed {
    fn new(basis: Option<&'static str>) -> Self {
        Seed {
            basis,
            steady: false,
            criteria: None,
            body: BodyRows::Full,
        }
    }
}

async fn seed(db: &store::Db, s: Seed) -> String {
    use handicap_controller::store::open_loop::insert_worker_start;
    let yaml = "version: 1\nname: lb\nsteps: []\n";
    let mut p = serde_json::json!({
        "vus": 2, "ramp_up_seconds": 10, "duration_seconds": SECONDS,
    });
    if let Some(b) = s.basis {
        p["latency_basis"] = serde_json::json!(b);
    }
    if s.steady {
        p["steady"] =
            serde_json::json!({"ramp_seconds": 10, "hold_seconds": 30, "discard_seconds": 5});
    }
    if let Some(c) = s.criteria {
        p["criteria"] = c;
    }
    let mut profile: Profile = serde_json::from_value(p).unwrap();
    handicap_controller::steady::normalize_steady(&mut profile).unwrap();
    sqlx::query(
        "INSERT OR IGNORE INTO scenarios(id, name, yaml, created_at, updated_at, version) \
         VALUES('S-lb','lb',?,1,1,1)",
    )
    .bind(yaml)
    .execute(db)
    .await
    .unwrap();
    let row = store::runs::insert(db, "S-lb", yaml, &profile, &serde_json::json!({}), None)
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
    let base = T0 / 1000;
    let mut rows = Vec::new();
    let mut body_rows = Vec::new();
    for o in 0..SECONDS {
        let fails = fails_at(o);
        let mut all = vec![HDR_OK_US; OK_PER_SEC as usize];
        all.extend(vec![HDR_FAIL_US; fails as usize]);
        let mut body_all = vec![BODY_OK_US; OK_PER_SEC as usize];
        body_all.extend(vec![BODY_FAIL_US; fails as usize]);
        rows.push(MetricRow {
            failure_fields: None,
            failure_kinds: None,
            run_id: row.id.clone(),
            ts_second: base + o,
            step_id: STEP.into(),
            worker_id: "w0".into(),
            count: (OK_PER_SEC + fails) as i64,
            error_count: fails as i64,
            hdr_histogram: hdr_bytes(&all),
            status_counts: format!(r#"{{"200":{OK_PER_SEC},"500":{fails}}}"#),
            failed_hdr_histogram: Some(hdr_bytes(&vec![HDR_FAIL_US; fails as usize])),
        });
        let with_body = match s.body {
            BodyRows::Full => true,
            BodyRows::Partial => o < SECONDS / 2,
            BodyRows::None => false,
        };
        if with_body {
            body_rows.push(BodyMetricRow {
                run_id: row.id.clone(),
                ts_second: base + o,
                step_id: STEP.into(),
                worker_id: "w0".into(),
                hdr_histogram: hdr_bytes(&body_all),
                failed_hdr_histogram: Some(hdr_bytes(&vec![BODY_FAIL_US; fails as usize])),
            });
        }
    }
    insert_batch_with_body(db, &rows, &body_rows).await.unwrap();
    row.id
}

async fn get_bytes(db: &store::Db, uri: &str) -> Vec<u8> {
    let resp = make_app(db.clone())
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(uri)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK, "{uri}");
    axum::body::to_bytes(resp.into_body(), 16 * 1024 * 1024)
        .await
        .unwrap()
        .to_vec()
}

async fn report(db: &store::Db, uri: &str) -> Value {
    serde_json::from_slice(&get_bytes(db, uri).await).unwrap()
}

fn step_entry(json: &Value) -> &Value {
    let steps = json["latency_basis"]["steps"].as_array().expect("steps");
    assert_eq!(steps.len(), 1, "{steps:?}");
    assert_eq!(steps[0]["step_id"], STEP);
    &steps[0]
}

fn report_step_stats(json: &Value) -> &serde_json::Map<String, Value> {
    let steps = json["steps"].as_array().unwrap();
    assert_eq!(steps.len(), 1);
    steps[0]["stats"].as_object().expect("step stats")
}

/// 기준 쪽 통계의 칸(LatencyStats 전부)이 그 스텝의 `stats`와 같다.
fn assert_side_equals_step_stats(side: &Value, step_stats: &serde_json::Map<String, Value>) {
    let side = side.as_object().expect("side stats");
    for (k, v) in step_stats {
        assert_eq!(side.get(k), Some(v), "field {k}");
    }
    assert_eq!(side.len(), step_stats.len() + 1, "LatencyStats + count");
}

fn count_of(side: &Value) -> u64 {
    side["count"].as_u64().expect("count")
}

/// (1) body run, 두 표가 모두 찬 경우.
#[tokio::test]
async fn body_run_block_selected_side_equals_step_stats() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let id = seed(&db, Seed::new(Some("body"))).await;
    let json = report(&db, &format!("/api/runs/{id}/report")).await;
    let p50 = json["summary"]["p50_ms"].as_u64().unwrap();
    assert!((295..=305).contains(&p50), "p50_ms {p50}");
    assert_eq!(json["latency_basis"]["selected"], "body");
    let e = step_entry(&json);
    assert_side_equals_step_stats(&e["body"], report_step_stats(&json));
    let hp50 = e["header"]["p50_us"].as_u64().unwrap();
    assert!((9_900..=10_100).contains(&hp50), "header p50_us {hp50}");
    let (passed, _) = expected(|_| true);
    assert_eq!(count_of(&e["header"]), passed);
    assert_eq!(count_of(&e["body"]), passed);
}

/// (2) 같은 자료를 header run으로.
#[tokio::test]
async fn header_run_block_selected_side_equals_step_stats() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let body_id = seed(&db, Seed::new(Some("body"))).await;
    let header_id = seed(&db, Seed::new(Some("header"))).await;
    let body = report(&db, &format!("/api/runs/{body_id}/report")).await;
    let json = report(&db, &format!("/api/runs/{header_id}/report")).await;
    let p50 = json["summary"]["p50_ms"].as_u64().unwrap();
    assert!((9..=11).contains(&p50), "p50_ms {p50}");
    assert_eq!(json["latency_basis"]["selected"], "header");
    let e = step_entry(&json);
    assert_side_equals_step_stats(&e["header"], report_step_stats(&json));
    assert_eq!(
        json["latency_basis"]["steps"],
        body["latency_basis"]["steps"]
    );
}

/// (3) ?sample=failed·?sample=all: 두 쪽이 같은 표본·같은 건수.
#[tokio::test]
async fn block_follows_sample_param() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let id = seed(&db, Seed::new(Some("body"))).await;
    let (passed, failed) = expected(|_| true);
    assert!(failed > 0);

    let json = report(&db, &format!("/api/runs/{id}/report?sample=failed")).await;
    assert_eq!(json["sample"]["selected"], "failed");
    let e = step_entry(&json);
    assert_eq!(count_of(&e["header"]), failed);
    assert_eq!(count_of(&e["body"]), failed);
    assert_side_equals_step_stats(&e["body"], report_step_stats(&json));

    let json = report(&db, &format!("/api/runs/{id}/report?sample=all")).await;
    let e = step_entry(&json);
    assert_eq!(count_of(&e["header"]), passed + failed);
    assert_eq!(count_of(&e["body"]), passed + failed);
    assert_side_equals_step_stats(&e["body"], report_step_stats(&json));
}

/// (4) 유지 구간: ?basis=steady는 창 안 건수, ?basis=whole은 전체. 표본과 함께 골라도 같은 구간.
#[tokio::test]
async fn block_follows_steady_basis_and_sample_together() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let id = seed(
        &db,
        Seed {
            steady: true,
            ..Seed::new(Some("body"))
        },
    )
    .await;
    let steady = report(&db, &format!("/api/runs/{id}/report?basis=steady")).await;
    assert_eq!(steady["basis"]["selected"], "steady");
    let win = &steady["basis"]["window"];
    let lo = win["start_ms"].as_i64().unwrap() / 1000;
    let hi = win["end_ms"].as_i64().unwrap() / 1000;
    let base = T0 / 1000;
    let in_window = |o: i64| base + o >= lo && base + o < hi;
    let (passed_in, failed_in) = expected(in_window);
    let (passed_all, failed_all) = expected(|_| true);
    assert!(passed_in < passed_all, "window {lo}..{hi}");
    assert!(failed_in > 0 && failed_in < failed_all, "window {lo}..{hi}");

    let e = step_entry(&steady);
    assert_eq!(count_of(&e["header"]), passed_in);
    assert_eq!(count_of(&e["body"]), passed_in);
    assert_side_equals_step_stats(&e["body"], report_step_stats(&steady));

    let both = report(
        &db,
        &format!("/api/runs/{id}/report?basis=steady&sample=failed"),
    )
    .await;
    assert_eq!(both["basis"]["selected"], "steady");
    assert_eq!(both["sample"]["selected"], "failed");
    let e = step_entry(&both);
    assert_eq!(count_of(&e["header"]), failed_in);
    assert_eq!(count_of(&e["body"]), failed_in);
    assert_side_equals_step_stats(&e["body"], report_step_stats(&both));

    let whole = report(&db, &format!("/api/runs/{id}/report?basis=whole")).await;
    assert_eq!(whole["basis"]["selected"], "whole");
    let e = step_entry(&whole);
    assert_eq!(count_of(&e["header"]), passed_all);
    assert_eq!(count_of(&e["body"]), passed_all);
    assert_side_equals_step_stats(&e["body"], report_step_stats(&whole));
}

/// (5) 기준 없음 + 본문까지 행 없음(옛 run): 키 자체가 없다.
#[tokio::test]
async fn old_run_has_no_latency_basis_key() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let id = seed(
        &db,
        Seed {
            body: BodyRows::None,
            ..Seed::new(None)
        },
    )
    .await;
    let bytes = get_bytes(&db, &format!("/api/runs/{id}/report")).await;
    let text = String::from_utf8(bytes).unwrap();
    assert!(!text.contains("latency_basis"), "{text}");
}

/// (6) 기준 없음 + 본문까지 행 일부만: 블록은 있고 헤더까지, `steps` 키는 없다.
#[tokio::test]
async fn partial_body_rows_block_without_steps() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let id = seed(
        &db,
        Seed {
            body: BodyRows::Partial,
            ..Seed::new(None)
        },
    )
    .await;
    let json = report(&db, &format!("/api/runs/{id}/report")).await;
    let block = json["latency_basis"].as_object().expect("block");
    assert_eq!(block["selected"], "header");
    assert!(!block.contains_key("steps"), "{block:?}");
}

/// (7) 완료 때 저장되는 판정의 원천: p95 100ms 기준이 body run은 실패, header run은 통과.
/// 판정을 저장하는 `persist_verdict`와 같은 길(블록을 건너뛰는 빌드)로 만든다.
#[tokio::test]
async fn stored_verdict_follows_run_basis() {
    use handicap_controller::api::runs::{BasisBlock, build_report_for_run_with};
    let db = store::connect("sqlite::memory:").await.unwrap();
    let criteria = serde_json::json!({"max_p95_ms": 100});
    let body_id = seed(
        &db,
        Seed {
            criteria: Some(criteria.clone()),
            ..Seed::new(Some("body"))
        },
    )
    .await;
    let header_id = seed(
        &db,
        Seed {
            criteria: Some(criteria),
            ..Seed::new(Some("header"))
        },
    )
    .await;
    let body = build_report_for_run_with(&db, &body_id, None, None, BasisBlock::Skip)
        .await
        .unwrap();
    let header = build_report_for_run_with(&db, &header_id, None, None, BasisBlock::Skip)
        .await
        .unwrap();
    assert!(body.latency_basis.is_none() && header.latency_basis.is_none());
    assert!(!body.verdict.expect("body verdict").passed);
    assert!(header.verdict.expect("header verdict").passed);
}

/// (8) 블록을 건너뛴 리포트는 `latency_basis`만 `None`이고 판정을 포함한 나머지는 붙인 리포트와 같다.
#[tokio::test]
async fn skipping_the_block_changes_only_the_block() {
    use handicap_controller::api::runs::{BasisBlock, build_reports_for_run_with};
    let db = store::connect("sqlite::memory:").await.unwrap();
    let id = seed(
        &db,
        Seed {
            steady: true,
            criteria: Some(serde_json::json!({"max_p95_ms": 100})),
            ..Seed::new(Some("body"))
        },
    )
    .await;
    let (attached, attached_other) =
        build_reports_for_run_with(&db, &id, None, None, BasisBlock::Attach)
            .await
            .unwrap();
    let (skipped, skipped_other) =
        build_reports_for_run_with(&db, &id, None, None, BasisBlock::Skip)
            .await
            .unwrap();
    let attached_other = attached_other.expect("steady run has a second report");
    let skipped_other = skipped_other.expect("steady run has a second report");

    let pairs = [(attached, skipped), (attached_other, skipped_other)];
    for (a, s) in pairs {
        assert!(a.latency_basis.is_some());
        assert!(s.latency_basis.is_none());
        assert!(!s.verdict.as_ref().expect("verdict").passed);
        let mut a = serde_json::to_value(&a).unwrap();
        let s = serde_json::to_value(&s).unwrap();
        assert!(a.as_object_mut().unwrap().remove("latency_basis").is_some());
        assert_eq!(a, s);
    }
}

#[tokio::test]
async fn name_only_block_has_selected_without_steps() {
    use handicap_controller::api::runs::{BasisBlock, build_reports_for_run_with};
    use handicap_controller::latency_basis::LatencyBasis;
    let db = store::connect("sqlite::memory:").await.unwrap();
    // (a) 본문까지 run  (b) 헤더까지를 적은 run  (c) 기준을 적지 않았지만 본문까지 행이 있는 run
    // (d) 옛 run: 기준 없음 + 본문까지 행 없음
    let cases = [
        (
            Seed {
                steady: true,
                ..Seed::new(Some("body"))
            },
            Some(LatencyBasis::Body),
        ),
        (
            Seed {
                body: BodyRows::None,
                ..Seed::new(Some("header"))
            },
            Some(LatencyBasis::Header),
        ),
        (Seed::new(None), Some(LatencyBasis::Header)),
        (
            Seed {
                body: BodyRows::None,
                ..Seed::new(None)
            },
            None,
        ),
    ];
    for (s, want) in cases {
        let id = seed(&db, s).await;
        let (named, named_other) =
            build_reports_for_run_with(&db, &id, None, None, BasisBlock::NameOnly)
                .await
                .unwrap();
        let (skipped, _) = build_reports_for_run_with(&db, &id, None, None, BasisBlock::Skip)
            .await
            .unwrap();
        for r in std::iter::once(&named).chain(named_other.as_ref()) {
            assert_eq!(r.latency_basis.as_ref().map(|b| b.selected), want, "{id}");
            assert!(
                r.latency_basis.as_ref().is_none_or(|b| b.steps.is_none()),
                "{id}"
            );
        }
        // 블록 말고는 Skip과 같다
        let mut a = serde_json::to_value(&named).unwrap();
        a.as_object_mut().unwrap().remove("latency_basis");
        assert_eq!(a, serde_json::to_value(&skipped).unwrap(), "{id}");
    }
}

#[tokio::test]
async fn latency_basis_in_compare_csv_route() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let old = seed(
        &db,
        Seed {
            body: BodyRows::None,
            ..Seed::new(None)
        },
    )
    .await;
    let body = seed(&db, Seed::new(Some("body"))).await;
    let csv = String::from_utf8(
        get_bytes(
            &db,
            &format!("/api/scenarios/S-lb/runs/compare.csv?run_ids={old},{body}&baseline={old}"),
        )
        .await,
    )
    .unwrap();
    assert_eq!(csv.lines().last(), Some("latency_basis,header,body,"));
}

#[tokio::test]
async fn latency_basis_in_single_csv_route() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let body = seed(&db, Seed::new(Some("body"))).await;
    let old = seed(
        &db,
        Seed {
            body: BodyRows::None,
            ..Seed::new(None)
        },
    )
    .await;
    let get = |id: String| {
        let db = db.clone();
        async move {
            String::from_utf8(get_bytes(&db, &format!("/api/runs/{id}/report.csv")).await).unwrap()
        }
    };
    assert!(get(body).await.ends_with("\nlatency_basis,body\n"));
    assert!(!get(old).await.contains("latency_basis"));
}

/// 단일 run 내보내기 나머지 경로(`report-insights.csv`·`report.xlsx`)도 기준 이름을 적고,
/// 옛 run에는 적지 않는다.
#[tokio::test]
async fn latency_basis_in_insights_csv_and_xlsx_routes() {
    use calamine::{Data, Reader, Xlsx, open_workbook_from_rs};
    let db = store::connect("sqlite::memory:").await.unwrap();
    let body = seed(&db, Seed::new(Some("body"))).await;
    let old = seed(
        &db,
        Seed {
            body: BodyRows::None,
            ..Seed::new(None)
        },
    )
    .await;

    let csv = |id: String| {
        let db = db.clone();
        async move {
            String::from_utf8(get_bytes(&db, &format!("/api/runs/{id}/report-insights.csv")).await)
                .unwrap()
        }
    };
    assert!(csv(body.clone()).await.ends_with("\nlatency_basis,body\n"));
    assert!(!csv(old.clone()).await.contains("latency_basis"));

    let summary_basis = |id: String| {
        let db = db.clone();
        async move {
            let bytes = get_bytes(&db, &format!("/api/runs/{id}/report.xlsx")).await;
            let mut wb: Xlsx<_> = open_workbook_from_rs(std::io::Cursor::new(bytes)).unwrap();
            let range = wb.worksheet_range("Summary").unwrap();
            range
                .rows()
                .find(|r| matches!(r.first(), Some(Data::String(s)) if s == "latency_basis"))
                .map(|r| r.get(1).map(|c| c.to_string()))
        }
    };
    assert_eq!(summary_basis(body).await, Some(Some("body".to_string())));
    assert_eq!(summary_basis(old).await, None);
}
