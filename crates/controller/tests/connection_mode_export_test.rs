//! 내보내기 라우트와 연결 방식: `connection_mode`를 저장한 run의 파일에는 방식과 새 연결 수가
//! 있고, 저장하지 않은 옛 run만의 파일에는 없다.

use std::io::Cursor;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use calamine::{Data, Reader, Xlsx, open_workbook_from_rs};
use handicap_controller::dispatcher::subprocess::SubprocessDispatcher;
use handicap_controller::grpc::coordinator::CoordinatorState;
use handicap_controller::store::connections::insert_connection_seconds;
use handicap_controller::store::metrics::{MetricRow, insert_batch_with_body};
use handicap_controller::store::open_loop::insert_worker_start;
use handicap_controller::store::runs::{Profile, RunStatus};
use handicap_controller::store::worker_health::insert_run_member;
use handicap_controller::{app, store};
use hdrhistogram::Histogram;
use hdrhistogram::serialization::{Serializer, V2Serializer};
use tower::ServiceExt;

const T0: i64 = 1_700_000_000_000;
const SECONDS: i64 = 40;
const OPENED: i64 = 312;
const OPENED_LINE: &str = "connections_opened_whole_run,312";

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
            &[("dataset_max_rows", 1_000_000)],
        ),
        scheduler_tz: chrono_tz::UTC,
        monitor: handicap_controller::monitor::MonitorSupervisor::default(),
    })
}

fn one_sample() -> Vec<u8> {
    let mut h = Histogram::<u64>::new_with_bounds(1, 60_000_000, 3).unwrap();
    h.record(10_000).unwrap();
    let mut buf = Vec::new();
    V2Serializer::new().serialize(&h, &mut buf).unwrap();
    buf
}

/// 유지 구간이 있는 끝난 run 하나. `mode`가 있으면 설정에 방식을 적고, 앞 5초(유지 구간 밖)를
/// 포함한 초에 새 연결 312개를 기록한다.
async fn seed(db: &store::Db, mode: Option<&str>) -> String {
    let yaml = "version: 1\nname: cm\nsteps: []\n";
    let mut p = serde_json::json!({
        "vus": 2, "ramp_up_seconds": 10, "duration_seconds": SECONDS,
        "steady": {"ramp_seconds": 10, "hold_seconds": 30, "discard_seconds": 5},
    });
    if let Some(m) = mode {
        p["connection_mode"] = serde_json::json!(m);
    }
    let mut profile: Profile = serde_json::from_value(p).unwrap();
    handicap_controller::steady::normalize_steady(&mut profile).unwrap();
    sqlx::query(
        "INSERT OR IGNORE INTO scenarios(id, name, yaml, created_at, updated_at, version) \
         VALUES('S-cm','cm',?,1,1,1)",
    )
    .bind(yaml)
    .execute(db)
    .await
    .unwrap();
    let row = store::runs::insert(db, "S-cm", yaml, &profile, &serde_json::json!({}), None)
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
    let rows: Vec<MetricRow> = (0..SECONDS)
        .map(|o| MetricRow {
            failure_fields: None,
            failure_kinds: None,
            run_id: row.id.clone(),
            ts_second: base + o,
            step_id: "s".into(),
            worker_id: "w0".into(),
            count: 1,
            error_count: 0,
            hdr_histogram: one_sample(),
            status_counts: r#"{"200":1}"#.into(),
            failed_hdr_histogram: Some(Vec::new()),
        })
        .collect();
    insert_batch_with_body(db, &rows, &[]).await.unwrap();
    insert_run_member(db, &row.id, "w0", false, true, None)
        .await
        .unwrap();
    insert_connection_seconds(db, &row.id, "w0", &[(base, OPENED - 2), (base + 20, 2)])
        .await
        .unwrap();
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

async fn text(db: &store::Db, uri: &str) -> String {
    String::from_utf8(get_bytes(db, uri).await).unwrap()
}

/// `Summary` 시트에서 첫 칸이 `name`인 줄의 값 칸.
async fn summary_value(db: &store::Db, uri: &str, name: &str) -> Option<Data> {
    let bytes = get_bytes(db, uri).await;
    let mut wb: Xlsx<_> = open_workbook_from_rs(Cursor::new(bytes)).unwrap();
    let ws = wb.worksheet_range("Summary").unwrap();
    ws.rows()
        .find(|r| r.first() == Some(&Data::String(name.into())))
        .and_then(|r| r.get(1).cloned())
}

#[tokio::test]
async fn single_run_files_carry_the_mode_only_for_new_runs() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let new = seed(&db, Some("reuse")).await;
    let old = seed(&db, None).await;

    let json: serde_json::Value =
        serde_json::from_str(&text(&db, &format!("/api/runs/{new}/report")).await).unwrap();
    assert_eq!(json["basis"]["selected"], "steady");

    for file in ["report.csv", "report-insights.csv"] {
        for query in ["", "?basis=whole"] {
            let got = text(&db, &format!("/api/runs/{new}/{file}{query}")).await;
            assert!(
                got.contains("\nconnection_mode,reuse\n") && got.contains(OPENED_LINE),
                "{file}{query}: {got}"
            );
            let got = text(&db, &format!("/api/runs/{old}/{file}{query}")).await;
            assert!(!got.contains("connection"), "{file}{query}: {got}");
        }
    }
    for query in ["", "?basis=whole"] {
        let uri = format!("/api/runs/{new}/report.xlsx{query}");
        assert_eq!(
            summary_value(&db, &uri, "connections_opened_whole_run").await,
            Some(Data::Float(312.0)),
            "{query}"
        );
        assert_eq!(
            summary_value(&db, &uri, "connection_mode").await,
            Some(Data::String("reuse".into())),
            "{query}"
        );
        let uri = format!("/api/runs/{old}/report.xlsx{query}");
        assert_eq!(summary_value(&db, &uri, "connection_mode").await, None);
        assert_eq!(
            summary_value(&db, &uri, "connections_opened_whole_run").await,
            None
        );
    }
}

#[tokio::test]
async fn compare_csv_carries_the_mode_only_when_a_run_has_it() {
    let db = store::connect("sqlite::memory:").await.unwrap();
    let new = seed(&db, Some("per_iteration")).await;
    let old = seed(&db, None).await;
    let old2 = seed(&db, None).await;

    let uri = |a: &str, b: &str| {
        format!("/api/scenarios/S-cm/runs/compare.csv?run_ids={a},{b}&baseline={a}")
    };
    let got = text(&db, &uri(&old, &new)).await;
    assert!(
        got.ends_with("\nconnection_mode,,per_iteration,\nconnections_opened_whole_run,,312,\n"),
        "{got}"
    );
    let got = text(&db, &uri(&old, &old2)).await;
    assert!(!got.contains("connection"), "{got}");
}
