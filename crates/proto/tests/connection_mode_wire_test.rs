//! 연결 방식(connection-mode) 와이어: 칸 번호를 손으로 짠 바이트로 잠근다.

use handicap_proto::v1::{Profile, Register};
use prost::Message;

#[test]
fn register_applies_connection_mode_is_field_16() {
    // 칸 16, 변수 길이 → 태그 (16 << 3) | 0 = 128 = 0x80 0x01.
    let bytes = [0x80, 0x01, 0x01];
    let r = Register::decode(&bytes[..]).unwrap();
    assert!(r.applies_connection_mode);
    let sent = Register {
        applies_connection_mode: true,
        ..Default::default()
    };
    assert_eq!(sent.encode_to_vec(), bytes);
}

/// 칸이 없는 옛 부하기의 바이트는 `false`로 읽힌다.
#[test]
fn register_without_the_field_reads_false() {
    // 칸 15(runs_request_mix)만 있다.
    let r = Register::decode(&[0x78, 0x01][..]).unwrap();
    assert!(r.runs_request_mix);
    assert!(!r.applies_connection_mode);
}

#[test]
fn profile_connection_mode_is_field_18() {
    // 칸 18, 변수 길이 → 태그 (18 << 3) | 0 = 144 = 0x90 0x01.
    let bytes = [0x90, 0x01, 0x01];
    let sent = Profile {
        connection_mode: 1,
        ..Default::default()
    };
    assert_eq!(sent.encode_to_vec(), bytes);
    assert_eq!(Profile::decode(&bytes[..]).unwrap(), sent);
}

/// 칸이 없는 바이트는 0(이어 쓰기)으로 읽히고, 0은 보내지 않는다.
#[test]
fn profile_without_the_field_reads_zero() {
    let bytes = [0x08, 0x03];
    let p = Profile::decode(&bytes[..]).unwrap();
    assert_eq!(p.connection_mode, 0);
    assert_eq!(p.encode_to_vec(), bytes);
}
