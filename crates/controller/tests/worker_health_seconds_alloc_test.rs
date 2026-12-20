//! 부하기 한 대의 초별 줄 조회(`GET /api/runs/{id}/worker-health/seconds?worker_id=`)가 쥐는 최대 메모리
//! (worker-overload B). 9대 × 28,800초 run에서 한 대를 한 번 부른다. 세는 것은 Rust 할당뿐이다
//! (SQLite의 C 할당은 세지 않는다). 전역 할당기가 최대치를 하나만 세므로 이 파일엔 `#[test]`가 하나뿐이다.
//! `#[ignore]` — 일반 게이트는 돌리지 않는다. 실행:
//! `cargo nextest run -p handicap-controller --release --run-ignored only one_worker_seconds_peak_is_bounded --no-capture`

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use handicap_controller::dispatcher::subprocess::SubprocessDispatcher;
use handicap_controller::grpc::coordinator::CoordinatorState;
use handicap_controller::store::metrics::{MetricRow, insert_batch};
use handicap_controller::store::runs::{Profile, RunStatus};
use handicap_controller::store::worker_health::{
    HealthSecondValues, insert_health_seconds, insert_run_worker, set_worker_host,
};
use handicap_controller::{app, store};
use hdrhistogram::Histogram;
use hdrhistogram::serialization::{Serializer, V2Serializer};
use tower::ServiceExt;

/// 9대 × 28,800초 run에서 한 대 조회 한 번이 Rust 쪽에서 더 쥐는 최대 바이트.
const SECONDS_PEAK_MAX: usize = 16_777_216; // 16 MiB

const WORKERS: usize = 9;
const SECONDS: i64 = 28_800;
const BASE: i64 = 1_700_000_000;
const CHUNK: usize = 600;

static CUR: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

struct Counting;

fn add(n: usize) {
    let cur = CUR.fetch_add(n, Ordering::SeqCst) + n;
    PEAK.fetch_max(cur, Ordering::SeqCst);
}

// SAFETY: 모든 호출을 System에 그대로 위임하고 크기만 센다.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            add(layout.size());
        }
        p
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) };
        CUR.fetch_sub(layout.size(), Ordering::SeqCst);
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let p = unsafe { System.realloc(ptr, layout, new_size) };
        if !p.is_null() {
            if new_size >= layout.size() {
                add(new_size - layout.size());
            } else {
                CUR.fetch_sub(layout.size() - new_size, Ordering::SeqCst);
            }
        }
        p
    }
}

#[global_allocator]
static A: Counting = Counting;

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

fn hdr_bytes(samples_us: &[u64]) -> Vec<u8> {
    let mut h = Histogram::<u64>::new_with_bounds(1, 60_000_000, 3).unwrap();
    for &v in samples_us {
        h.record(v).unwrap();
    }
    let mut buf = Vec::new();
    V2Serializer::new().serialize(&h, &mut buf).unwrap();
    buf
}

#[test]
#[ignore = "메모리 측정 — release로 따로 돌린다"]
fn one_worker_seconds_peak_is_bounded() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let url = format!("sqlite://{}", dir.path().join("alloc.db").display());
    let (db, run_id) = rt.block_on(async {
        let db = store::connect(&url).await.unwrap();
        let yaml = "version: 1\nname: t\nsteps:\n  - id: stepA\n    name: ping\n    type: http\n    request:\n      method: GET\n      url: http://x/ping\n";
        sqlx::query(
            "INSERT INTO scenarios(id, name, yaml, created_at, updated_at, version) \
             VALUES('S-alloc','t',?,1,1,1)",
        )
        .bind(yaml)
        .execute(&db)
        .await
        .unwrap();
        let profile: Profile =
            serde_json::from_value(serde_json::json!({"vus": 1, "duration_seconds": SECONDS}))
                .unwrap();
        let row = store::runs::insert(&db, "S-alloc", yaml, &profile, &serde_json::json!({}), None)
            .await
            .unwrap();
        let run_id = row.id;
        store::runs::set_status(
            &db,
            &run_id,
            RunStatus::Completed,
            Some(BASE * 1000),
            Some((BASE + SECONDS) * 1000),
        )
        .await
        .unwrap();
        let metric = MetricRow {
 failure_fields: None,
            failure_kinds: None,
            failed_hdr_histogram: None,
            run_id: run_id.clone(),
            ts_second: BASE,
            step_id: "stepA".to_string(),
            worker_id: "w0".to_string(),
            count: 5,
            error_count: 0,
            hdr_histogram: hdr_bytes(&[10_000, 20_000]),
            status_counts: r#"{"200":5}"#.to_string(),
        };
        insert_batch(&db, &[metric]).await.unwrap();
        for w in 0..WORKERS {
            let wid = format!("w{w}");
            insert_run_worker(&db, &run_id, &wid, true).await.unwrap();
            set_worker_host(&db, &run_id, &wid, "pc", 4, 8_000_000_000)
                .await
                .unwrap();
            let mut start = 0_i64;
            while start < SECONDS {
                let end = (start + CHUNK as i64).min(SECONDS);
                let rows: Vec<HealthSecondValues> = (start..end)
                    .map(|o| HealthSecondValues {
                        ts_second: BASE + o,
                        delay_max_us: 100,
                        proc_cpu_permille: Some(10),
                        sys_cpu_permille: Some(100 + (o % 900)),
                        proc_mem_bytes: Some(1_000_000 + o),
                        used_mem_bytes: Some(2_000_000 + o),
                        swap_used_bytes: Some(o * 1024),
                    })
                    .collect();
                insert_health_seconds(&db, &run_id, &wid, &rows)
                    .await
                    .unwrap();
                start = end;
            }
        }
        (db, run_id)
    });
    let app = make_app(db.clone());

    let base = CUR.load(Ordering::SeqCst);
    PEAK.store(base, Ordering::SeqCst);
    let body = rt.block_on(async {
        let resp = app
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri(format!(
                        "/api/runs/{run_id}/worker-health/seconds?worker_id=w0"
                    ))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        axum::body::to_bytes(resp.into_body(), 256 * 1024 * 1024)
            .await
            .unwrap()
    });
    let peak = PEAK.load(Ordering::SeqCst).saturating_sub(base);
    eprintln!("peak={peak} response_bytes={}", body.len());

    let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(v["workers"].as_array().unwrap().len(), 1);
    assert_eq!(
        v["workers"][0]["t"].as_array().unwrap().len(),
        SECONDS as usize
    );
    assert!(peak <= SECONDS_PEAK_MAX, "peak {peak}");
}
