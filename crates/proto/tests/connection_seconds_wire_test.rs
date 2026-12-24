//! 새 연결 수(connection-mode A2) 와이어: 칸 번호를 손으로 짠 바이트로 잠근다.

use handicap_proto::v1::worker_message::Payload as WorkerPayload;
use handicap_proto::v1::{
    ConnectionSecond, ConnectionSeconds, Register, RunAssignment, WorkerMessage,
};
use prost::Message;

#[test]
fn worker_message_connection_seconds_is_field_7() {
    // WorkerMessage 칸 7: 0x3a, 길이 12.
    let bytes = [
        0x3a, 0x0c, 0x0a, 0x01, b'r', 0x12, 0x01, b'w', 0x1a, 0x04, 0x08, 0x05, 0x10, 0x03,
    ];
    let sent = WorkerMessage {
        payload: Some(WorkerPayload::ConnectionSeconds(ConnectionSeconds {
            run_id: "r".into(),
            worker_id: "w".into(),
            seconds: vec![ConnectionSecond {
                ts_second: 5,
                opened: 3,
            }],
        })),
    };
    assert_eq!(sent.encode_to_vec(), bytes);
    assert_eq!(WorkerMessage::decode(&bytes[..]).unwrap(), sent);
}

#[test]
fn register_counts_connections_is_field_17() {
    // 칸 17, 변수 길이 → 태그 (17 << 3) | 0 = 136 = 0x88 0x01.
    let bytes = [0x88, 0x01, 0x01];
    let sent = Register {
        counts_connections: true,
        ..Default::default()
    };
    assert_eq!(sent.encode_to_vec(), bytes);
    assert_eq!(Register::decode(&bytes[..]).unwrap(), sent);
}

#[test]
fn run_assignment_wants_connection_seconds_is_field_16() {
    // 칸 16, 변수 길이 → 태그 (16 << 3) | 0 = 128 = 0x80 0x01.
    let bytes = [0x80, 0x01, 0x01];
    let sent = RunAssignment {
        wants_connection_seconds: true,
        ..Default::default()
    };
    assert_eq!(sent.encode_to_vec(), bytes);
    assert_eq!(RunAssignment::decode(&bytes[..]).unwrap(), sent);
}

/// 칸 16까지만 든 옛 부하기의 바이트는 `false`로 읽힌다.
#[test]
fn register_without_counts_connections_reads_false() {
    let r = Register::decode(&[0x80, 0x01, 0x01][..]).unwrap();
    assert!(r.applies_connection_mode);
    assert!(!r.counts_connections);
}
