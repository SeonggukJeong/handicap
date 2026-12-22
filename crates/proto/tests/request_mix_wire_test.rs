//! 요청별로 양을 다르게 보내기(request-mix) 와이어: 칸 번호를 손으로 짠 바이트로 잠근다.

use handicap_proto::v1::{FlowSegment, Profile, Register, RequestMix};
use prost::Message;

#[test]
fn register_runs_request_mix_is_field_15() {
    // 칸 15, 변수 길이 → 태그 (15 << 3) | 0 = 0x78.
    let r = Register::decode(&[0x78, 0x01][..]).unwrap();
    assert!(r.runs_request_mix);
    let sent = Register {
        runs_request_mix: true,
        ..Default::default()
    };
    assert_eq!(sent.encode_to_vec(), vec![0x78, 0x01]);
}

/// 칸이 없는 옛 부하기의 바이트는 `false`로 읽힌다.
#[test]
fn register_without_the_field_reads_false() {
    let r = Register::decode(&[0x70, 0x01][..]).unwrap();
    assert!(r.collects_failure_fields);
    assert!(!r.runs_request_mix);
}

/// 구간 하나(5초, 1.5 → 2.0), 반복 2, 부하기 몫 3·4 가운데 1번.
const REQUEST_MIX: [u8; 38] = [
    0x8A, 0x01, 0x23, // Profile 칸 17, 길이 35
    0x0A, 0x16, // segments(1), 길이 22
    0x08, 0x05, // duration_seconds(1) = 5
    0x12, 0x08, 0, 0, 0, 0, 0, 0, 0xF8, 0x3F, // start(2) = [1.5]
    0x1A, 0x08, 0, 0, 0, 0, 0, 0, 0x00, 0x40, // end(3) = [2.0]
    0x10, 0x02, // repeat(2) = 2
    0x1A, 0x02, 0x03, 0x04, // owner_weights(3) = [3, 4]
    0x20, 0x01, // owner_index(4) = 1
    0x28, 0xE8, 0x07, // start_at_ms(5) = 1000
];

#[test]
fn profile_request_mix_is_field_17() {
    let sent = Profile {
        request_mix: Some(RequestMix {
            segments: vec![FlowSegment {
                duration_seconds: 5,
                start: vec![1.5],
                end: vec![2.0],
            }],
            repeat: 2,
            owner_weights: vec![3, 4],
            owner_index: 1,
            start_at_ms: Some(1000),
        }),
        ..Default::default()
    };
    assert_eq!(sent.encode_to_vec(), REQUEST_MIX);
    assert_eq!(Profile::decode(&REQUEST_MIX[..]).unwrap(), sent);
}

/// 요청별 목표가 없는 run의 바이트에는 칸 17이 없다.
#[test]
fn profile_without_request_mix_keeps_its_bytes() {
    let bytes = [0x08, 0x03, 0x18, 0x0A, 0x80, 0x01, 0x01];
    let p = Profile::decode(&bytes[..]).unwrap();
    assert_eq!((p.vus, p.duration_seconds, p.latency_basis), (3, 10, 1));
    assert_eq!(p.request_mix, None);
    assert_eq!(p.encode_to_vec(), bytes);
}
