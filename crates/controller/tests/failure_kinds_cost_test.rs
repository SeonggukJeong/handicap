//! 스텝별 실패 종류(A2)가 리포트 만들기 시간·DB 크기에 얼마나 드는지 재는 측정 테스트.
//! 숫자는 `cargo test -p handicap-controller --release --test failure_kinds_cost_test -- --ignored --nocapture`로
//! 잰다(릴리즈). 단언은 (c)의 스텝 합이 기대값과 같다는 것 하나 — 측정이 공허하지 않게.

use handicap_controller::report::build_report;
use handicap_controller::stair::StairInputs;
use handicap_controller::store::metrics::{MetricRow, WindowWithHdr, insert_batch};
use handicap_controller::store::runs::{
    LATENCY_RULE_LEGACY, Profile, RunRow, RunStatus, STATUS_RULE_LEGACY,
};
use hdrhistogram::Histogram;
use hdrhistogram::serialization::{Serializer, V2Serializer};
use std::time::Instant;

const SECS: i64 = 3_600;
const STEPS: u64 = 10;
const BODY_CHECK: u64 = 3;
const HTTP_STATUS: u64 = 2;

#[derive(Clone, Copy)]
enum Shape {
    /// (a) 옛 run — 모든 행 NULL
    AllNull,
    /// (b) 모든 행 `{}`
    AllEmpty,
    /// (c) 10%의 행이 실패 종류 두 가지, 나머지 `{}`
    TenPercent,
    /// (d) 모든 행이 낱말 22개(최악)
    Worst22,
}

fn hdr(samples: &[u64]) -> Vec<u8> {
    let mut h = Histogram::<u64>::new_with_bounds(1, 60_000_000, 3).unwrap();
    for &v in samples {
        h.record(v).unwrap();
    }
    let mut buf = Vec::new();
    V2Serializer::new().serialize(&h, &mut buf).unwrap();
    buf
}

fn kinds_text(shape: Shape, ts: i64, step: u64) -> Option<String> {
    match shape {
        Shape::AllNull => None,
        Shape::AllEmpty => Some("{}".into()),
        Shape::TenPercent => Some(if (ts as u64 + step) % 10 == 0 {
            format!(r#"{{"body_check":{BODY_CHECK},"http_status":{HTTP_STATUS}}}"#)
        } else {
            "{}".into()
        }),
        Shape::Worst22 => {
            let body: Vec<String> = (0..22)
                .map(|i| format!(r#""kind_word_{i:02}":1"#))
                .collect();
            Some(format!("{{{}}}", body.join(",")))
        }
    }
}

fn rows(shape: Shape) -> Vec<WindowWithHdr> {
    let h = hdr(&(0..100_u64).map(|i| 1_000 + i * 97).collect::<Vec<_>>());
    let mut out = Vec::with_capacity((SECS as u64 * STEPS) as usize);
    for ts in 0..SECS {
        for s in 0..STEPS {
            out.push(WindowWithHdr {
                failure_kinds: kinds_text(shape, ts, s),
                ts_second: ts,
                step_id: format!("s{s:02}"),
                worker_id: "w-0".into(),
                count: 100,
                error_count: 5,
                status_counts: r#"{"200":100}"#.into(),
                hdr_histogram: h.clone(),
                failed_hdr_histogram: Some(hdr(&[1_000; 5])),
            });
        }
    }
    out
}

fn run_row() -> RunRow {
    RunRow {
        id: "R1".into(),
        scenario_id: "S1".into(),
        scenario_yaml: "version: 1\nname: x\nsteps: []\n".into(),
        profile: Profile {
            vus: 1,
            ramp_up_seconds: 0,
            duration_seconds: 2,
            loop_breakdown_cap: 256,
            http_timeout_seconds: 30,
            data_binding: None,
            data_bindings: vec![],
            criteria: None,
            think_time: None,
            think_seed: None,
            target_rps: None,
            max_in_flight: None,
            stages: None,
            measure_phases: false,
            vu_stages: None,
            ramp_down: None,
            graceful_ramp_down_seconds: None,
            connect_timeout_seconds: None,
            worker_count: None,
            apply_scenario_think_time: true,
            stair: None,
            steady: None,
            jennifer: None,
            latency_basis: None,
            setup_share: None,
            request_mix: None,
            connection_mode: None,
        },
        env: serde_json::Value::Object(serde_json::Map::new()),
        status: RunStatus::Completed,
        started_at: Some(100_000),
        ended_at: Some(102_000),
        created_at: 99_000,
        message: None,
        dropped: 0,
        verdict: None,
        label: None,
        auto_stop: None,
        status_rule: STATUS_RULE_LEGACY,
        latency_rule: LATENCY_RULE_LEGACY,
        failure_fields_snapshot: None,
        request_mix_snapshot: None,
    }
}

fn build(rows: &[WindowWithHdr]) -> handicap_controller::report::ReportJson {
    let run = run_row();
    build_report(
        &run,
        &run.scenario_yaml,
        rows,
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &StairInputs::default(),
        &[],
        None,
        None,
        None,
    )
}

async fn db_bytes(rows: &[WindowWithHdr]) -> i64 {
    let dir = tempfile::tempdir().unwrap();
    let url = format!("sqlite://{}", dir.path().join("cost.db").display());
    let db = handicap_controller::store::connect(&url).await.unwrap();
    let yaml = "version: 1\nname: x\nsteps: []\n";
    let sc: handicap_engine::Scenario = serde_yaml::from_str(yaml).unwrap();
    let scenario = handicap_controller::store::scenarios::insert(&db, &sc, yaml)
        .await
        .unwrap();
    let run = handicap_controller::store::runs::insert(
        &db,
        &scenario.id,
        yaml,
        &run_row().profile,
        &serde_json::json!({}),
        None,
    )
    .await
    .unwrap();
    for chunk in rows.chunks(5_000) {
        let batch: Vec<MetricRow> = chunk
            .iter()
            .map(|r| MetricRow {
                failure_fields: None,
                run_id: run.id.clone(),
                ts_second: r.ts_second,
                step_id: r.step_id.clone(),
                worker_id: r.worker_id.clone(),
                count: r.count,
                error_count: r.error_count,
                hdr_histogram: r.hdr_histogram.clone(),
                status_counts: r.status_counts.clone(),
                failed_hdr_histogram: r.failed_hdr_histogram.clone(),
                failure_kinds: r.failure_kinds.clone(),
            })
            .collect();
        insert_batch(&db, &batch).await.unwrap();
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
    pages * size
}

#[test]
#[ignore = "측정용 — release로 --ignored --nocapture"]
fn failure_kinds_cost() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    for (name, shape) in [
        ("a 모두 NULL", Shape::AllNull),
        ("b 모두 {}", Shape::AllEmpty),
        ("c 10% 실패", Shape::TenPercent),
        ("d 낱말 22개(최악)", Shape::Worst22),
    ] {
        let rs = rows(shape);
        let mut best = std::time::Duration::MAX;
        let mut last = None;
        for _ in 0..5 {
            let t = Instant::now();
            let rep = build(&rs);
            best = best.min(t.elapsed());
            last = Some(rep);
        }
        eprintln!("COST build_report {name}: 최소 {best:?}");
        eprintln!("COST db_bytes {name}: {}", rt.block_on(db_bytes(&rs)));
        if let Shape::TenPercent = shape {
            // (ts + 스텝 번호) % 10 == 0인 행이 실패 행 — 스텝마다 SECS / 10행(SECS는 10의 배수).
            let fail_rows_per_step = SECS as u64 / 10;
            let rep = last.unwrap();
            assert_eq!(rep.steps.len() as u64, STEPS);
            for s in &rep.steps {
                let k = s.failure_kinds.as_ref().expect("c 꼴은 모든 행이 기록됨");
                assert_eq!(
                    k.get("body_check").copied(),
                    Some(fail_rows_per_step * BODY_CHECK)
                );
                assert_eq!(
                    k.get("http_status").copied(),
                    Some(fail_rows_per_step * HTTP_STATUS)
                );
            }
        }
    }
}
