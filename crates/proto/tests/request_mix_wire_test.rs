//! 흐름 나누기(request-mix A1) 와이어: `Register` 칸 번호를 손으로 짠 바이트로 잠근다.

use handicap_proto::v1::Register;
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
