//! 실패 응답 칸(B1)이 리포트 만들기 메모리·시간·DB 크기에 얼마나 드는지 재는 측정 테스트(spec R11).
//! `cargo test -p handicap-controller --release --test failure_fields_cost_test -- --ignored --nocapture --test-threads=1`.
//! 전역 할당기가 최고치 하나만 세므로 이 파일엔 `#[test]`가 하나뿐이다.
//! 단언은 공허 방지용: (c)의 한 스텝 Σ가 기대값 · (d)의 최고 할당이 run 길이에 따라 늘지 않음.

use handicap_controller::api::runs::build_report_for_run;
use handicap_controller::failure_fields::{
    FailureFieldsSnapshot, SnapshotStep, attach_failure_fields,
};
use handicap_controller::report::ReportJson;
use handicap_controller::store::metrics::{FailureValueRow, MetricRow, insert_batch_with_fields};
use handicap_controller::store::runs::{Profile, RunStatus};
use handicap_proto::v1 as pb;
use prost::Message;
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

const STEPS: u64 = 10;
const SECS: i64 = 3_600;
const SHORT_SECS: i64 = 360;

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

fn measure<T>(f: impl FnOnce() -> T) -> (usize, T) {
    let base = CUR.load(Ordering::SeqCst);
    PEAK.store(base, Ordering::SeqCst);
    let out = f();
    let peak = PEAK.load(Ordering::SeqCst);
    (peak - base, out)
}

#[derive(Clone, Copy, PartialEq)]
enum Shape {
    /// (a) 스냅샷 NULL
    NoSnapshot,
    /// (b) 스냅샷 있음, 창 칸 NULL, 실패 0
    NoFailures,
    /// (c) 10%의 행이 코드 5가지(건수 1씩)
    TenPercentFive,
    /// (d) 모든 행이 코드 100가지(건수 1씩, K=100)
    AllHundred,
}

fn step_id(s: u64) -> String {
    format!("s{s:02}")
}

fn cell_bytes(codes: u32) -> Vec<u8> {
    pb::FailureFields {
        codes: (0..codes)
            .map(|id| pb::FailureCode {
                code_id: id,
                count: 1,
                message: None,
                varies: false,
            })
            .collect(),
        ..Default::default()
    }
    .encode_to_vec()
}

/// 임시 파일 DB에 run·창·값 표를 채우고 (db, run 행, 크기 바이트)를 돌려준다.
async fn seed(
    shape: Shape,
    secs: i64,
    dir: &std::path::Path,
) -> (handicap_controller::store::Db, String, i64) {
    let url = format!(
        "sqlite://{}",
        dir.join(format!("c{}.db", secs + shape as i64)).display()
    );
    let db = handicap_controller::store::connect(&url).await.unwrap();
    let yaml = "version: 1\nname: x\nsteps: []\n";
    sqlx::query(
        "INSERT INTO scenarios(id, name, yaml, created_at, updated_at, version) VALUES('S1','x',?,1,1,1)",
    )
    .bind(yaml)
    .execute(&db)
    .await
    .unwrap();
    let snapshot = (shape != Shape::NoSnapshot).then(|| {
        FailureFieldsSnapshot {
            max_values: 100,
            max_chars: 200,
            steps: (0..STEPS)
                .map(|s| SnapshotStep {
                    step_id: step_id(s),
                    code: "$.code".into(),
                    message: None,
                })
                .collect(),
        }
        .to_json()
    });
    let profile: Profile = serde_json::from_value(
        serde_json::json!({"vus": 1, "ramp_up_seconds": 0, "duration_seconds": secs}),
    )
    .unwrap();
    let run = handicap_controller::store::runs::insert_run(
        &db,
        handicap_controller::store::runs::NewRun {
            scenario_id: "S1",
            scenario_yaml: yaml,
            profile: &profile,
            env: &serde_json::json!({}),
            label: None,
            failure_fields_snapshot: snapshot.as_deref(),
            request_mix_snapshot: None,
        },
    )
    .await
    .unwrap();
    handicap_controller::store::runs::set_status(
        &db,
        &run.id,
        RunStatus::Completed,
        Some(1_000),
        Some(1_000 + secs * 1000),
    )
    .await
    .unwrap();

    let blob5 = cell_bytes(5);
    let blob100 = cell_bytes(100);
    let mut chunk: Vec<MetricRow> = Vec::new();
    for ts in 0..secs {
        for s in 0..STEPS {
            let (ec, ff) = match shape {
                Shape::NoSnapshot | Shape::NoFailures => (0, None),
                Shape::TenPercentFive if (ts as u64 + s) % 10 == 0 => (5, Some(blob5.clone())),
                Shape::TenPercentFive => (0, None),
                Shape::AllHundred => (100, Some(blob100.clone())),
            };
            chunk.push(MetricRow {
                run_id: run.id.clone(),
                ts_second: ts,
                step_id: step_id(s),
                worker_id: "w-0".into(),
                count: 100,
                error_count: ec,
                hdr_histogram: Vec::new(),
                status_counts: r#"{"200":100}"#.into(),
                failed_hdr_histogram: None,
                failure_kinds: None,
                failure_fields: ff,
            });
            if chunk.len() == 5_000 {
                insert_batch_with_fields(&db, &chunk, &[], &[])
                    .await
                    .unwrap();
                chunk.clear();
            }
        }
    }
    insert_batch_with_fields(&db, &chunk, &[], &[])
        .await
        .unwrap();
    if matches!(shape, Shape::TenPercentFive | Shape::AllHundred) {
        let n = if shape == Shape::AllHundred { 100 } else { 5 };
        let values: Vec<FailureValueRow> = (0..STEPS)
            .flat_map(|s| {
                let run_id = run.id.clone();
                (0..n).map(move |id| FailureValueRow {
                    run_id: run_id.clone(),
                    worker_id: "w-0".into(),
                    step_id: step_id(s),
                    slot: 0,
                    id,
                    text: format!("CODE-{id:03}"),
                    truncated: false,
                })
            })
            .collect();
        insert_batch_with_fields(&db, &[], &[], &values)
            .await
            .unwrap();
    }
    sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
        .execute(&db)
        .await
        .unwrap();
    let pages: i64 = sqlx::query_scalar("PRAGMA page_count")
        .fetch_one(&db)
        .await
        .unwrap();
    let size: i64 = sqlx::query_scalar("PRAGMA page_size")
        .fetch_one(&db)
        .await
        .unwrap();
    (db, run.id, pages * size)
}

/// 리포트 골격(스텝 열 개). `build_report_for_run`이 이미 `failure_fields`를 붙이므로 아래 `fresh`가
/// 읽을 때마다 그 칸을 비운다 — 재는 구간의 `attach_failure_fields`가 아무 일도 안 하면 단언이 깨진다.
async fn skeleton(db: &handicap_controller::store::Db, run_id: &str) -> ReportJson {
    build_report_for_run(db, run_id, None, None).await.unwrap()
}

/// 골격 Value에서 새 리포트를 읽고 모든 스텝의 `failure_fields`를 비운다.
fn fresh(base: &serde_json::Value) -> ReportJson {
    let mut r: ReportJson = serde_json::from_value(base.clone()).unwrap();
    for s in &mut r.steps {
        s.failure_fields = None;
    }
    r
}

#[test]
#[ignore = "측정용 — release로 --ignored --nocapture"]
fn report_scan_cost() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut peak_d = (0usize, 0usize);
    for (name, shape) in [
        ("a 스냅샷 NULL", Shape::NoSnapshot),
        ("b 스냅샷 있음·실패 없음", Shape::NoFailures),
        ("c 10% 행·코드 5가지", Shape::TenPercentFive),
        ("d 모든 행·코드 100가지(K=100)", Shape::AllHundred),
    ] {
        for secs in [SECS, SHORT_SECS] {
            if secs == SHORT_SECS && shape != Shape::AllHundred {
                continue;
            }
            let (db, run_id, bytes) = rt.block_on(seed(shape, secs, dir.path()));
            let run = rt
                .block_on(handicap_controller::store::runs::get(&db, &run_id))
                .unwrap()
                .unwrap();
            let base = serde_json::to_value(rt.block_on(skeleton(&db, &run_id))).unwrap();
            let attach = |rep: &mut ReportJson| {
                rt.block_on(attach_failure_fields(&db, &run, None, rep))
                    .unwrap();
            };
            // 최고 할당(첫 호출).
            let mut rep = fresh(&base);
            let (peak, ()) = measure(|| attach(&mut rep));
            // 최소 시간(5회).
            let mut best = std::time::Duration::MAX;
            for _ in 0..5 {
                let mut r = fresh(&base);
                let t = Instant::now();
                attach(&mut r);
                best = best.min(t.elapsed());
            }
            eprintln!(
                "COST {name} {secs}s: attach 최고 할당 {peak} B, 최소 {best:?}, DB {bytes} B"
            );
            if shape == Shape::AllHundred {
                if secs == SECS {
                    peak_d.0 = peak;
                } else {
                    peak_d.1 = peak;
                }
            }
            // 스텝마다 Σ(코드 건수)의 기대값 — 시드에서 구한다. (c) (ts + 스텝) % 10 == 0인 초 = SECS / 10개 x 5건,
            // (d) 모든 초 x 100건.
            let expected = match shape {
                Shape::TenPercentFive => Some((secs as u64 / 10 * 5, 5)),
                Shape::AllHundred => Some((secs as u64 * 100, 100)),
                _ => None,
            };
            if let Some((want, rows)) = expected {
                assert_eq!(rep.steps.len() as u64, STEPS);
                for s in &rep.steps {
                    let c = s
                        .failure_fields
                        .as_ref()
                        .and_then(|f| f.counts.as_ref())
                        .expect("c·d 꼴은 모든 스텝에 counts가 있다");
                    let sum: u64 = c.codes.iter().map(|r| r.count).sum();
                    assert_eq!(sum, want, "{} {name} {secs}s", s.step_id);
                    assert_eq!(c.codes.len(), rows, "{}", s.step_id);
                }
            }
        }
    }
    eprintln!(
        "COST d 최고 할당 3600s={} B vs 360s={} B (비 {:.2})",
        peak_d.0,
        peak_d.1,
        peak_d.0 as f64 / peak_d.1 as f64
    );
    assert!(
        peak_d.0 as f64 <= peak_d.1 as f64 * 1.5,
        "d 최고 할당이 run 길이에 따라 늘었다: 3600s={} B, 360s={} B",
        peak_d.0,
        peak_d.1
    );
}
