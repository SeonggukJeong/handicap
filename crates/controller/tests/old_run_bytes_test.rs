//! 응답 시간 기준(`latency_basis`)이 없고 본문까지 행도 없는 옛 run의 산출물 고정.
//! 리포트 JSON·저장 판정·CSV·XLSX·비교 내보내기를 `tests/testdata/old_run/`의 파일과 맞댄다.
//! 고정 파일을 다시 쓰려면 `UPDATE_OLD_RUN_FIXTURES=1`로 실행한다.

use std::path::PathBuf;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use calamine::{Data, Reader, Xlsx, open_workbook_from_rs};
use handicap_controller::dispatcher::NoopDispatcher;
use handicap_controller::grpc::coordinator::CoordinatorState;
use handicap_controller::store::metrics::{MetricRow, insert_batch};
use handicap_controller::store::runs::{LATENCY_RULE_CURRENT, STATUS_RULE_CURRENT};
use handicap_controller::{app, store};
use hdrhistogram::Histogram;
use hdrhistogram::serialization::{Serializer, V2Serializer};
use tower::ServiceExt;

const SCENARIO_ID: &str = "S-old-run";
const RUN_PLAIN: &str = "01OLDRUN000000000000PLAIN0";
const RUN_STEADY: &str = "01OLDRUN00000000000STEADY0";

const YAML: &str = concat!(
    "version: 1\n",
    "name: old-run\n",
    "steps:\n",
    "  - id: stepA\n",
    "    name: first\n",
    "    type: http\n",
    "    request:\n",
    "      method: GET\n",
    "      url: http://example.test/a\n",
    "  - id: stepB\n",
    "    name: second\n",
    "    type: http\n",
    "    request:\n",
    "      method: GET\n",
    "      url: http://example.test/b\n",
);

const CRITERIA: &str = r#""criteria":{"max_p95_ms":40,"max_error_rate":0.5,"step_criteria":[{"metric":"p95_ms","op":"max","threshold":25.0,"target":"stepA"},{"metric":"p99_ms","op":"max","threshold":100.0,"target":"stepB"}]}"#;

fn make_app(db: handicap_controller::store::Db) -> axum::Router {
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

fn hdr(samples_us: &[u64]) -> Vec<u8> {
    let mut h = Histogram::<u64>::new_with_bounds(1, 60_000_000, 3).unwrap();
    for &v in samples_us {
        h.record(v).unwrap();
    }
    let mut buf = Vec::new();
    V2Serializer::new().serialize(&h, &mut buf).unwrap();
    buf
}

async fn insert_run(db: &store::Db, id: &str, profile_json: &str, started_at: i64, ended_at: i64) {
    sqlx::query(
        "INSERT INTO runs(id,scenario_id,scenario_yaml,profile_json,env_json,status,started_at,ended_at,created_at,status_rule,latency_rule) \
         VALUES(?,?,?,?,?,?,?,?,?,?,?)",
    )
    .bind(id)
    .bind(SCENARIO_ID)
    .bind(YAML)
    .bind(profile_json)
    .bind("{}")
    .bind("completed")
    .bind(started_at)
    .bind(ended_at)
    .bind(started_at - 1000)
    .bind(STATUS_RULE_CURRENT as i64)
    .bind(LATENCY_RULE_CURRENT as i64)
    .execute(db)
    .await
    .unwrap();
}

fn plain_profile() -> String {
    format!(
        r#"{{"vus":2,"ramp_up_seconds":0,"duration_seconds":4,"loop_breakdown_cap":256,"http_timeout_seconds":30,{CRITERIA}}}"#
    )
}

fn steady_profile() -> String {
    format!(
        r#"{{"vus":2,"ramp_up_seconds":2,"duration_seconds":12,"loop_breakdown_cap":256,"http_timeout_seconds":30,{CRITERIA},"steady":{{"ramp_seconds":2,"hold_seconds":5,"discard_seconds":1}}}}"#
    )
}

/// 실패 칸이 없는(NULL) 옛 부하기 형태의 run: 초 100..=103, 스텝 둘.
async fn seed_plain(db: &store::Db) {
    insert_run(db, RUN_PLAIN, &plain_profile(), 100_000, 104_000).await;
    let mut rows = Vec::new();
    for ts in 100..=103_i64 {
        for (step, base) in [("stepA", 10_000_u64), ("stepB", 30_000_u64)] {
            let k = (ts - 100) as u64;
            rows.push(MetricRow {
                failure_fields: None,
                failure_kinds: None,
                run_id: RUN_PLAIN.to_string(),
                ts_second: ts,
                step_id: step.to_string(),
                worker_id: "".to_string(),
                count: 4,
                error_count: i64::from(ts == 102 && step == "stepB"),
                hdr_histogram: hdr(&[
                    base + k * 1_000,
                    base + 2_000 + k * 1_000,
                    base + 4_000,
                    base + 9_000,
                ]),
                status_counts: if ts == 102 && step == "stepB" {
                    r#"{"200":3,"500":1}"#.to_string()
                } else {
                    r#"{"200":4}"#.to_string()
                },
                failed_hdr_histogram: None,
            });
        }
    }
    insert_batch(db, &rows).await.unwrap();
}

/// 실패 분포가 있는 창과 없는 창이 섞인 run: 초 100..=111, 스텝 둘.
/// 유지 구간 = [103, 107) (상승 2 + 버림 1 → 103초, 상승 2 + 유지 5 → 107초).
async fn seed_steady(db: &store::Db) {
    insert_run(db, RUN_STEADY, &steady_profile(), 100_000, 112_000).await;
    let mut rows = Vec::new();
    for ts in 100..=111_i64 {
        for (step, base) in [("stepA", 12_000_u64), ("stepB", 35_000_u64)] {
            let k = (ts - 100) as u64;
            let fails = (ts % 3 == 0 && step == "stepB") || (ts == 105 && step == "stepA");
            let ok_samples = [base + k * 500, base + 3_000, base + 7_000];
            let fail_samples = [base * 4 + k * 1_000];
            let mut all: Vec<u64> = ok_samples.to_vec();
            let (status, errors, failed) = if fails {
                all.extend_from_slice(&fail_samples);
                (r#"{"200":3,"503":1}"#, 1, Some(hdr(&fail_samples)))
            } else {
                (r#"{"200":3}"#, 0, Some(Vec::new()))
            };
            rows.push(MetricRow {
                failure_fields: None,
                failure_kinds: None,
                run_id: RUN_STEADY.to_string(),
                ts_second: ts,
                step_id: step.to_string(),
                worker_id: "".to_string(),
                count: all.len() as i64,
                error_count: errors,
                hdr_histogram: hdr(&all),
                status_counts: status.to_string(),
                failed_hdr_histogram: failed,
            });
        }
    }
    insert_batch(db, &rows).await.unwrap();
}

async fn seeded_app() -> (axum::Router, store::Db) {
    let db = store::connect("sqlite::memory:").await.unwrap();
    sqlx::query(
        "INSERT INTO scenarios(id, name, yaml, created_at, updated_at, version) VALUES(?,?,?,?,?,?)",
    )
    .bind(SCENARIO_ID)
    .bind("old-run")
    .bind(YAML)
    .bind(1_i64)
    .bind(1_i64)
    .bind(1_i64)
    .execute(&db)
    .await
    .unwrap();
    seed_plain(&db).await;
    seed_steady(&db).await;
    (make_app(db.clone()), db)
}

async fn get(app: &axum::Router, uri: &str) -> Vec<u8> {
    let resp = app
        .clone()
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

fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/testdata/old_run")
        .join(name)
}

/// `UPDATE_OLD_RUN_FIXTURES`가 정확히 `"1"`일 때만 갱신 모드다.
fn update_mode() -> bool {
    std::env::var("UPDATE_OLD_RUN_FIXTURES").is_ok_and(|v| v == "1")
}

/// 고정 파일과 맞댄다. 갱신 모드면 다시 쓰고, 아니면 파일이 없거나 다를 때 실패한다.
fn check(name: &str, actual: &[u8]) {
    let path = fixture_path(name);
    if update_mode() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, actual).unwrap();
        return;
    }
    let expected =
        std::fs::read(&path).unwrap_or_else(|e| panic!("고정 파일 {} 없음: {e}", path.display()));
    if expected != actual {
        panic!(
            "{name}: 고정 파일과 다르다\n--- 고정\n{}\n--- 지금\n{}",
            String::from_utf8_lossy(&expected),
            String::from_utf8_lossy(actual)
        );
    }
}

/// XLSX를 시트 이름과 칸 값 전체로 풀어 글로 만든다. 같은 run의 `report.xlsx`를 2초 간격으로
/// 두 번 받으면 바이트가 서로 달라(2026-11-30 실측) 바이트 대신 이 글을 고정한다.
fn xlsx_dump(bytes: &[u8]) -> Vec<u8> {
    let mut wb: Xlsx<_> = open_workbook_from_rs(std::io::Cursor::new(bytes.to_vec())).unwrap();
    let mut out = String::new();
    for name in wb.sheet_names() {
        out.push_str(&format!("## {name}\n"));
        let range = wb.worksheet_range(&name).unwrap();
        out.push_str(&format!("start\t{:?}\n", range.start()));
        for (r, row) in range.rows().enumerate() {
            let cells: Vec<String> = row
                .iter()
                .map(|c| match c {
                    Data::Empty => String::new(),
                    other => format!("{other:?}"),
                })
                .collect();
            out.push_str(&format!("{r}\t{}\n", cells.join("\t")));
        }
    }
    out.into_bytes()
}

#[tokio::test]
async fn old_run_outputs_are_pinned() {
    let (app, db) = seeded_app().await;

    // 리포트 JSON — steady 없는 run
    check(
        "plain.report.json",
        &get(&app, &format!("/api/runs/{RUN_PLAIN}/report")).await,
    );
    for (name, q) in [
        ("plain.sample-failed.report.json", "sample=failed"),
        ("plain.basis-whole.report.json", "basis=whole"),
        ("plain.basis-steady.report.json", "basis=steady"),
    ] {
        check(
            name,
            &get(&app, &format!("/api/runs/{RUN_PLAIN}/report?{q}")).await,
        );
    }
    check(
        "steady.basis-whole.sample-failed.report.json",
        &get(
            &app,
            &format!("/api/runs/{RUN_STEADY}/report?basis=whole&sample=failed"),
        )
        .await,
    );
    check(
        "steady.basis-whole.report-insights.csv",
        &get(
            &app,
            &format!("/api/runs/{RUN_STEADY}/report-insights.csv?basis=whole"),
        )
        .await,
    );

    // steady run: 유지 구간에 닿았는지(고정이 전체 구간 고정과 같아지지 않게)
    let steady_default = get(&app, &format!("/api/runs/{RUN_STEADY}/report")).await;
    let v: serde_json::Value = serde_json::from_slice(&steady_default).unwrap();
    assert_eq!(v["basis"]["state"], "measured");
    assert_eq!(v["basis"]["selected"], "steady");
    assert_eq!(v["basis"]["window"]["start_ms"], 103_000);
    assert_eq!(v["basis"]["window"]["end_ms"], 107_000);
    assert_eq!(v["basis"]["window"]["measured_seconds"], 4);
    check("steady.report.json", &steady_default);
    for (name, q) in [
        ("steady.basis-steady.report.json", "basis=steady"),
        ("steady.basis-whole.report.json", "basis=whole"),
        ("steady.sample-passed.report.json", "sample=passed"),
        ("steady.sample-failed.report.json", "sample=failed"),
        ("steady.sample-all.report.json", "sample=all"),
    ] {
        check(
            name,
            &get(&app, &format!("/api/runs/{RUN_STEADY}/report?{q}")).await,
        );
    }

    // 저장 판정의 원천(`persist_verdict`가 쓰는 값)
    for (name, id) in [
        ("plain.verdict.json", RUN_PLAIN),
        ("steady.verdict.json", RUN_STEADY),
    ] {
        let report = handicap_controller::api::runs::build_report_for_run(&db, id, None, None)
            .await
            .unwrap();
        assert!(
            report.verdict.is_some(),
            "{id}: 판정이 있어야 고정할 것이 있다"
        );
        check(
            name,
            serde_json::to_string(&report.verdict).unwrap().as_bytes(),
        );
    }

    // 단일 run 내보내기
    for (stem, id) in [("plain", RUN_PLAIN), ("steady", RUN_STEADY)] {
        check(
            &format!("{stem}.report.csv"),
            &get(&app, &format!("/api/runs/{id}/report.csv")).await,
        );
        check(
            &format!("{stem}.report-insights.csv"),
            &get(&app, &format!("/api/runs/{id}/report-insights.csv")).await,
        );
        check(
            &format!("{stem}.report.xlsx.txt"),
            &xlsx_dump(&get(&app, &format!("/api/runs/{id}/report.xlsx")).await),
        );
    }
    check(
        "steady.basis-whole.report.csv",
        &get(
            &app,
            &format!("/api/runs/{RUN_STEADY}/report.csv?basis=whole"),
        )
        .await,
    );
    check(
        "steady.basis-whole.report.xlsx.txt",
        &xlsx_dump(
            &get(
                &app,
                &format!("/api/runs/{RUN_STEADY}/report.xlsx?basis=whole"),
            )
            .await,
        ),
    );

    // 비교 내보내기(두 옛 run)
    let q = format!("run_ids={RUN_PLAIN},{RUN_STEADY}&baseline={RUN_PLAIN}");
    let base = format!("/api/scenarios/{SCENARIO_ID}/runs");
    check(
        "compare.csv",
        &get(&app, &format!("{base}/compare.csv?{q}")).await,
    );
    check(
        "compare-insights.csv",
        &get(&app, &format!("{base}/compare-insights.csv?{q}")).await,
    );
    check(
        "compare.xlsx.txt",
        &xlsx_dump(&get(&app, &format!("{base}/compare.xlsx?{q}")).await),
    );

    assert!(
        !update_mode(),
        "고정 파일을 다시 썼다 — UPDATE_OLD_RUN_FIXTURES 없이 다시 돌려 확인할 것"
    );
}

/// 응답 머리 `content-disposition` 값.
async fn disposition(app: &axum::Router, uri: &str) -> String {
    let resp = app
        .clone()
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
    resp.headers()
        .get("content-disposition")
        .unwrap_or_else(|| panic!("content-disposition 없음: {uri}"))
        .to_str()
        .unwrap()
        .to_string()
}

#[tokio::test]
async fn export_file_names_are_pinned() {
    let (app, _db) = seeded_app().await;
    let q = format!("run_ids={RUN_PLAIN},{RUN_STEADY}&baseline={RUN_PLAIN}");
    let base = format!("/api/scenarios/{SCENARIO_ID}/runs");
    let cases = [
        (
            format!("/api/runs/{RUN_PLAIN}/report.csv"),
            format!("run-{RUN_PLAIN}-report.csv"),
        ),
        (
            format!("/api/runs/{RUN_PLAIN}/report.xlsx"),
            format!("run-{RUN_PLAIN}-report.xlsx"),
        ),
        (
            format!("/api/runs/{RUN_PLAIN}/report-insights.csv"),
            format!("run-{RUN_PLAIN}-insights.csv"),
        ),
        (
            format!("/api/runs/{RUN_STEADY}/report.csv"),
            format!("run-{RUN_STEADY}-report-steady.csv"),
        ),
        (
            format!("/api/runs/{RUN_STEADY}/report.csv?basis=whole"),
            format!("run-{RUN_STEADY}-report-whole.csv"),
        ),
        (
            format!("/api/runs/{RUN_STEADY}/report.xlsx?basis=whole"),
            format!("run-{RUN_STEADY}-report-whole.xlsx"),
        ),
        (
            format!("/api/runs/{RUN_STEADY}/report-insights.csv?basis=whole"),
            format!("run-{RUN_STEADY}-insights-whole.csv"),
        ),
        (
            format!("{base}/compare.csv?{q}"),
            "comparison.csv".to_string(),
        ),
        (
            format!("{base}/compare.xlsx?{q}"),
            "comparison.xlsx".to_string(),
        ),
        (
            format!("{base}/compare-insights.csv?{q}"),
            "comparison-insights.csv".to_string(),
        ),
    ];
    for (uri, name) in cases {
        assert_eq!(
            disposition(&app, &uri).await,
            format!("attachment; filename=\"{name}\""),
            "{uri}"
        );
    }
}
