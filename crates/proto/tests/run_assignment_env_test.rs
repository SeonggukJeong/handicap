use handicap_proto::v1::{
    DataBinding, DatasetBatch, Profile, RunAssignment, Stage, data_binding::Policy,
};
use prost::Message;
use std::collections::HashMap;

/// Compile-time + runtime guard: RunAssignment must have an `env` map<string,string> field
/// and the 4 shard fields (shard_index, shard_count, vu_offset, vu_count).
#[test]
fn run_assignment_env_field_exists() {
    let mut env = HashMap::new();
    env.insert("BASE_URL".to_string(), "http://example.com".to_string());
    let a = RunAssignment {
        clock_offset_ms: None,
        run_id: "r1".to_string(),
        scenario_yaml: "yaml: true".to_string(),
        profile: Some(Profile {
            vus: 1,
            ramp_up_seconds: 0,
            duration_seconds: 10,
            loop_breakdown_cap: 0,
            http_timeout_seconds: 30,
            think_time: None,
            think_seed: None,
            target_rps: None,
            max_in_flight: None,
            stages: vec![
                Stage {
                    target: 200,
                    duration_seconds: 30,
                },
                Stage {
                    target: 0,
                    duration_seconds: 30,
                },
            ],
            measure_phases: false,
            vu_stages: vec![],
            ramp_down_immediate: false,
            graceful_ramp_down_seconds: None,
            connect_timeout_seconds: None,
            latency_basis: 0,
        }),
        env,
        data_binding: None,
        shard_index: 2,
        shard_count: 4,
        vu_offset: 10,
        vu_count: 5,
        data_bindings: vec![],
        wants_health: false,
        wants_reported_through: false,
    };
    assert_eq!(
        a.env.get("BASE_URL").map(String::as_str),
        Some("http://example.com")
    );
    assert_eq!(
        (a.shard_index, a.shard_count, a.vu_offset, a.vu_count),
        (2, 4, 10, 5)
    );
}

/// Proto round-trip guard: Profile.stages must survive encode→decode.
#[test]
fn profile_stages_round_trip() {
    let original = RunAssignment {
        clock_offset_ms: None,
        run_id: "r2".to_string(),
        scenario_yaml: "yaml: true".to_string(),
        profile: Some(Profile {
            vus: 10,
            ramp_up_seconds: 0,
            duration_seconds: 60,
            loop_breakdown_cap: 0,
            http_timeout_seconds: 30,
            think_time: None,
            think_seed: None,
            target_rps: None,
            max_in_flight: None,
            stages: vec![
                Stage {
                    target: 200,
                    duration_seconds: 30,
                },
                Stage {
                    target: 0,
                    duration_seconds: 30,
                },
            ],
            measure_phases: false,
            vu_stages: vec![],
            ramp_down_immediate: false,
            graceful_ramp_down_seconds: None,
            connect_timeout_seconds: None,
            latency_basis: 0,
        }),
        env: HashMap::new(),
        data_binding: None,
        shard_index: 0,
        shard_count: 1,
        vu_offset: 0,
        vu_count: 10,
        data_bindings: vec![],
        wants_health: false,
        wants_reported_through: false,
    };

    // encode → decode round-trip
    let mut buf = Vec::new();
    original.encode(&mut buf).expect("encode failed");
    let decoded = RunAssignment::decode(buf.as_slice()).expect("decode failed");

    assert_eq!(decoded.profile.as_ref().unwrap().stages.len(), 2);
    assert_eq!(decoded.profile.as_ref().unwrap().stages[0].target, 200);
    assert_eq!(decoded.profile.as_ref().unwrap().stages[1].target, 0);
    assert_eq!(
        decoded.profile.as_ref().unwrap().stages[0].duration_seconds,
        30
    );
}

#[test]
fn run_assignment_carries_multiple_bindings() {
    let a = RunAssignment {
        clock_offset_ms: None,
        run_id: "r".into(),
        data_bindings: vec![
            DataBinding {
                policy: Policy::PerVu as i32,
                seed: 1,
                row_count: 3,
            },
            DataBinding {
                policy: Policy::Unique as i32,
                seed: 1,
                row_count: 20,
            },
        ],
        ..Default::default()
    };
    let bytes = a.encode_to_vec();
    let back = RunAssignment::decode(bytes.as_slice()).unwrap();
    assert_eq!(back.data_bindings.len(), 2);
    assert_eq!(back.data_bindings[1].row_count, 20);
}

#[test]
fn dataset_batch_carries_binding_index() {
    let b = DatasetBatch {
        run_id: "r".into(),
        rows: vec![],
        binding_index: 2,
    };
    let back = DatasetBatch::decode(b.encode_to_vec().as_slice()).unwrap();
    assert_eq!(back.binding_index, 2);
}

#[test]
fn clock_offset_round_trips() {
    for v in [Some(2000), Some(-86_400_000), None] {
        let a = RunAssignment {
            run_id: "r1".into(),
            clock_offset_ms: v,
            ..Default::default()
        };
        let back = RunAssignment::decode(a.encode_to_vec().as_slice()).unwrap();
        assert_eq!(back.clock_offset_ms, v);
    }
    // 필드 12가 없는 옛 바이트는 None.
    let old = RunAssignment {
        run_id: "r1".into(),
        ..Default::default()
    };
    let back = RunAssignment::decode(old.encode_to_vec().as_slice()).unwrap();
    assert_eq!(back.clock_offset_ms, None);
}
