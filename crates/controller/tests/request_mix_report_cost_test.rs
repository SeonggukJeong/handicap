//! 요청별 목표 숫자(`request_mix::report::build`)와 리포트(`build_report`)의 시간 비교.
//! release에서 혼자 돌린다:
//! `cargo nextest run -p handicap-controller --release --run-ignored only --test request_mix_report_cost_test --no-capture`

use std::time::{Duration, Instant};

use handicap_controller::report::build_report;
use handicap_controller::request_mix::report::{MixInput, build};
use handicap_controller::request_mix::{Snapshot, SnapshotPoint, SnapshotRow, SnapshotStep};
use handicap_controller::sample::{Sample, SampleBlock};
use handicap_controller::stair::StairInputs;
use handicap_controller::store::metrics::WindowWithHdr;
use handicap_controller::store::runs::{
    LATENCY_RULE_LEGACY, Profile, RunRow, RunStatus, STATUS_RULE_LEGACY,
};
use hdrhistogram::Histogram;
use hdrhistogram::serialization::{Serializer, V2Serializer};

fn hdr(samples: &[u64]) -> Vec<u8> {
    let mut h = Histogram::<u64>::new_with_bounds(1, 60_000_000, 3).unwrap();
    for &v in samples {
        h.record(v).unwrap();
    }
    let mut buf = Vec::new();
    V2Serializer::new().serialize(&h, &mut buf).unwrap();
    buf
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
        started_at: Some(0),
        ended_at: Some(2_000),
        created_at: 0,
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

/// 창마다 100건(그 가운데 실패 5건).
fn windows(steps: usize, secs: i64) -> Vec<WindowWithHdr> {
    let blobs: Vec<(Vec<u8>, Vec<u8>)> = (0..64_u64)
        .map(|v| {
            let samples: Vec<u64> = (0..100_u64)
                .map(|i| 1_000 + (i * 997 + v * 31) % 90_000)
                .collect();
            (hdr(&samples), hdr(&samples[..5]))
        })
        .collect();
    let mut rows = Vec::with_capacity(secs as usize * steps);
    for ts in 0..secs {
        for s in 0..steps {
            let (all, failed) = &blobs[(ts as usize * 7 + s) % blobs.len()];
            rows.push(WindowWithHdr {
                failure_kinds: None,
                ts_second: ts,
                step_id: format!("s{s:03}"),
                worker_id: "w-0".into(),
                count: 100,
                error_count: 5,
                status_counts: r#"{"200":95,"500":5}"#.into(),
                hdr_histogram: all.clone(),
                failed_hdr_histogram: Some(failed.clone()),
            });
        }
    }
    rows
}

fn snapshot(steps: usize, at: impl Fn(u32) -> u32, repeat: u32) -> Snapshot {
    Snapshot {
        flows: vec![None],
        rows: (0..steps)
            .map(|s| {
                SnapshotRow::Steps(vec![SnapshotStep {
                    id: format!("s{s:03}"),
                    name: format!("s{s:03}"),
                }])
            })
            .collect(),
        points: (0..100)
            .map(|i| SnapshotPoint {
                name: String::new(),
                at_seconds: at(i),
                targets: vec![100.0; steps],
                actual: vec![100.0; steps],
                starts: vec![100.0],
            })
            .collect(),
        length_seconds: at(99),
        repeat,
        counts: vec![vec![1]; steps],
    }
}

/// 3번 가운데 최솟값.
fn fastest<T>(mut f: impl FnMut() -> T) -> Duration {
    (0..3)
        .map(|_| {
            let start = Instant::now();
            let out = f();
            let took = start.elapsed();
            drop(out);
            took
        })
        .min()
        .unwrap()
}

fn measure(label: &str, steps: usize, secs: i64, snapshot: &Snapshot) {
    let rows = windows(steps, secs);
    let run = run_row();
    let input = MixInput {
        windows: &rows,
        flow_starts: &[1],
        launched: &[],
        started_at_ms: Some(0),
        sample: SampleBlock {
            selected: Sample::Passed,
            default: Sample::Passed,
            split: true,
        },
    };
    let report = build(snapshot, &input);
    let sent: u64 = report.rows.iter().map(|r| r.sent).sum();
    assert_eq!(sent, rows.len() as u64 * 100);
    drop(report);
    let mix = fastest(|| build(snapshot, &input));
    let whole = fastest(|| {
        build_report(
            &run,
            &run.scenario_yaml,
            &rows,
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
    });
    eprintln!("{label}: build {mix:?}, build_report {whole:?}");
}

#[test]
#[ignore]
fn request_mix_report_cost() {
    measure(
        "200 steps x 3600 s",
        200,
        3_600,
        &snapshot(200, |i| i * 3_600 / 99, 1),
    );
    measure(
        "10 steps x 99000 s",
        10,
        99_000,
        &snapshot(10, |i| i, 1_000),
    );
}
