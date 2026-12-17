use handicap_proto::v1::worker_message::Payload;
use handicap_proto::v1::{
    Register, RunAssignment, WorkerHealth, WorkerHealthSecond, WorkerMessage,
};
use prost::Message;

#[test]
fn health_round_trips_with_absent_values() {
    let absent = WorkerHealthSecond {
        ts_second: 1_700_000_000,
        delay_max_us: 0,
        proc_cpu_permille: None,
        sys_cpu_permille: None,
        proc_mem_bytes: None,
        used_mem_bytes: None,
        swap_used_bytes: None,
    };
    let present = WorkerHealthSecond {
        ts_second: 1_700_000_001,
        delay_max_us: 12_345,
        proc_cpu_permille: Some(0),
        sys_cpu_permille: Some(1000),
        proc_mem_bytes: Some(0),
        used_mem_bytes: Some(u64::MAX),
        swap_used_bytes: Some(1),
    };
    let original = WorkerMessage {
        payload: Some(Payload::Health(WorkerHealth {
            run_id: "r1".into(),
            worker_id: "w1".into(),
            hostname: "host".into(),
            cpu_count: 8,
            total_mem_bytes: 17_179_869_184,
            seconds: vec![absent, present],
        })),
    };
    let decoded = WorkerMessage::decode(original.encode_to_vec().as_slice()).unwrap();
    assert_eq!(decoded, original);

    let Some(Payload::Health(h)) = decoded.payload else {
        panic!("not a Health payload");
    };
    assert_eq!(h.seconds[0].proc_cpu_permille, None);
    assert_eq!(h.seconds[0].used_mem_bytes, None);
    assert_eq!(h.seconds[1].proc_cpu_permille, Some(0));
    assert_eq!(h.seconds[1].proc_mem_bytes, Some(0));
    assert_ne!(
        h.seconds[0].proc_cpu_permille,
        h.seconds[1].proc_cpu_permille
    );
}

#[test]
fn new_flags_default_to_false() {
    assert!(!Register::default().reports_health);
    assert!(!RunAssignment::default().wants_health);
}

#[test]
fn wants_reported_through_defaults_false() {
    use prost::Message;
    // 칸 13이 없는 옛 바이트 = 빈 할당.
    let old = RunAssignment::decode(&[][..]).unwrap();
    assert!(!old.wants_reported_through);
    let a = RunAssignment {
        wants_reported_through: true,
        ..Default::default()
    };
    let back = RunAssignment::decode(a.encode_to_vec().as_slice()).unwrap();
    assert!(back.wants_reported_through);
    assert!(!Register::default().reports_through);
}

#[test]
fn reported_through_fields_have_fixed_wire_numbers() {
    use handicap_proto::v1::ReportedThrough;
    // 칸 13(bool) = 태그 0x68, 칸 10(bool) = 태그 0x50.
    let a = RunAssignment {
        wants_reported_through: true,
        ..Default::default()
    };
    assert_eq!(a.encode_to_vec(), [0x68, 0x01]);
    let r = Register {
        reports_through: true,
        ..Default::default()
    };
    assert_eq!(r.encode_to_vec(), [0x50, 0x01]);
    // WorkerMessage 칸 6 = 길이 구분 태그 0x32.
    let m = WorkerMessage {
        payload: Some(Payload::ReportedThrough(ReportedThrough {
            run_id: "r".into(),
            worker_id: "w".into(),
            through_second: 5,
        })),
    };
    assert_eq!(m.encode_to_vec()[0], 0x32);
}
