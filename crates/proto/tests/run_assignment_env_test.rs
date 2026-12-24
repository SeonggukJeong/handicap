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
            request_mix: None,
            connection_mode: 0,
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
        wants_connection_seconds: false,
        setup_bundle_count: 0,
        failure_field_limits: None,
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
            request_mix: None,
            connection_mode: 0,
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
        wants_connection_seconds: false,
        setup_bundle_count: 0,
        failure_field_limits: None,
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

/// 새 칸(Register 11, RunAssignment 14)이 기본값이면 와이어에 나가지 않는다 —
/// 비교 바이트는 새 칸이 없던 때의 고정 리터럴이다. 칸이 없는 옛 바이트는 false·0.
#[test]
fn bundle_fields_default_to_absent() {
    use handicap_proto::v1::Register;

    let reg = Register {
        worker_id: "w".into(),
        ..Default::default()
    };
    assert_eq!(reg.encode_to_vec(), [0x0a, 0x01, b'w']);
    let asg = RunAssignment {
        run_id: "r".into(),
        ..Default::default()
    };
    assert_eq!(asg.encode_to_vec(), [0x0a, 0x01, b'r']);

    let old_reg = Register::decode([0x0a, 0x01, b'w'].as_slice()).unwrap();
    assert!(!old_reg.accepts_setup_bundles);
    let old_asg = RunAssignment::decode([0x0a, 0x01, b'r'].as_slice()).unwrap();
    assert_eq!(old_asg.setup_bundle_count, 0);

    // 칸 번호: Register 11 = 태그 0x58, RunAssignment 14 = 태그 0x70.
    let on = Register {
        accepts_setup_bundles: true,
        ..Default::default()
    };
    assert_eq!(on.encode_to_vec(), [0x58, 0x01]);
    let three = RunAssignment {
        setup_bundle_count: 3,
        ..Default::default()
    };
    assert_eq!(three.encode_to_vec(), [0x70, 0x03]);
}

/// `ServerMessage.setup_bundle_batch = 6`, 묶음·쿠키 왕복.
#[test]
fn setup_bundle_batch_round_trips() {
    use handicap_proto::v1::server_message::Payload;
    use handicap_proto::v1::{ServerMessage, SetCookie, SetupBundle, SetupBundleBatch};

    let msg = ServerMessage {
        payload: Some(Payload::SetupBundleBatch(SetupBundleBatch {
            run_id: "r".into(),
            bundles: vec![SetupBundle {
                values: HashMap::from([("token".to_string(), "t1".to_string())]),
                cookies: vec![SetCookie {
                    url: "http://h/".into(),
                    header: b"sid=1; Path=/".to_vec(),
                }],
            }],
        })),
    };
    let bytes = msg.encode_to_vec();
    // 칸 6, 길이 구분 = 태그 0x32.
    assert_eq!(bytes[0], 0x32);
    let back = ServerMessage::decode(bytes.as_slice()).unwrap();
    assert_eq!(back, msg);
}

/// `Register.checks_body`(12, 본문 검사): 기본값이면 와이어에 나가지 않고, 칸이 없는 옛 바이트는
/// false, 켜면 태그 0x60(= 12 << 3).
#[test]
fn checks_body_field_is_12() {
    use handicap_proto::v1::Register;

    let old_reg = Register::decode([0x0a, 0x01, b'w'].as_slice()).unwrap();
    assert!(!old_reg.checks_body);
    let on = Register {
        checks_body: true,
        ..Default::default()
    };
    assert_eq!(on.encode_to_vec(), [0x60, 0x01]);
}

/// `Register.decodes_charset`(13, 응답 글자 인코딩 자동 판단): 기본값이면 와이어에 나가지 않고,
/// 칸이 없는 옛 바이트는 false, 켜면 태그 0x68(= 13 << 3).
#[test]
fn decodes_charset_field_is_13() {
    use handicap_proto::v1::Register;

    let old_reg = Register::decode([0x0a, 0x01, b'w'].as_slice()).unwrap();
    assert!(!old_reg.decodes_charset);
    assert!(Register::default().encode_to_vec().is_empty());
    let on = Register {
        decodes_charset: true,
        ..Default::default()
    };
    assert_eq!(on.encode_to_vec(), [0x68, 0x01]);
}
