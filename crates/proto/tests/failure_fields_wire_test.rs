//! 실패 응답 칸(B1) 와이어: 칸 번호를 손으로 짠 바이트로 잠그고, 값 글자가 `Debug`에 안 나오며,
//! 창 칸 한 줄의 크기가 spec R4·R11 숫자와 같음을 잠근다.

use handicap_proto::v1::{
    FailureCode, FailureFieldLimits, FailureFieldValue, FailureFields, MetricBatch, MetricWindow,
    Register, RunAssignment,
};
use prost::Message;

#[test]
fn field_numbers_pinned() {
    // MetricWindow 칸 11, 길이 구분 → 태그 (11 << 3) | 2 = 0x5a. 안은 FailureFields.no_body(2) = 3.
    let w = MetricWindow::decode(&[0x5a, 0x02, 0x10, 0x03][..]).unwrap();
    assert_eq!(w.failure_fields.unwrap().no_body, 3);

    // MetricBatch 칸 16 → 태그 (16 << 3) | 2 = 128 + 2 = 130 → 0x82 0x01.
    // 안은 FailureFieldValue{ step_id=1 "s", slot=2 =1, id=3 =7, text=4 "x", truncated=5 =true }.
    let item = [
        0x0a, 0x01, b's', 0x10, 0x01, 0x18, 0x07, 0x22, 0x01, b'x', 0x28, 0x01,
    ];
    let mut bytes = vec![0x82, 0x01, item.len() as u8];
    bytes.extend_from_slice(&item);
    let b = MetricBatch::decode(&bytes[..]).unwrap();
    assert_eq!(
        b.failure_field_values,
        vec![FailureFieldValue {
            step_id: "s".into(),
            slot: 1,
            id: 7,
            text: "x".into(),
            truncated: true,
        }]
    );

    // Register 칸 14, 변수 길이 아님 → 태그 (14 << 3) | 0 = 0x70.
    let r = Register::decode(&[0x70, 0x01][..]).unwrap();
    assert!(r.collects_failure_fields);

    // RunAssignment 칸 15, 길이 구분 → 태그 (15 << 3) | 2 = 0x7a. 안은 max_values(1)=7, max_chars(2)=9.
    let a = RunAssignment::decode(&[0x7a, 0x04, 0x08, 0x07, 0x10, 0x09][..]).unwrap();
    assert_eq!(
        a.failure_field_limits,
        Some(FailureFieldLimits {
            max_values: 7,
            max_chars: 9
        })
    );
}

#[test]
fn failure_field_value_debug_hides_text() {
    let v = FailureFieldValue {
        step_id: "step1".into(),
        slot: 0,
        id: 3,
        text: "SECRET-사용자".into(),
        truncated: false,
    };
    let s = format!("{v:?}");
    assert!(!s.contains("SECRET"), "{s}");
    assert!(!s.contains("사용자"), "{s}");
    assert!(s.contains("step1"), "{s}");
    // 글자 수(코드포인트) = 10.
    assert!(s.contains("10"), "{s}");
}

#[test]
fn code_entry_sizes() {
    let worst = FailureFields {
        codes: vec![FailureCode {
            code_id: 999,
            count: u64::MAX,
            message: Some(999),
            varies: true,
        }],
        ..Default::default()
    };
    assert_eq!(worst.encoded_len(), 21);
    let with_branches = FailureFields {
        no_body: u64::MAX,
        not_json: u64::MAX,
        missing: u64::MAX,
        not_scalar: u64::MAX,
        other: u64::MAX,
        ..worst
    };
    assert_eq!(with_branches.encoded_len(), 21 + 55);
    let common = FailureFields {
        codes: vec![FailureCode {
            code_id: 999,
            count: 999_999,
            message: Some(999),
            varies: false,
        }],
        ..Default::default()
    };
    assert_eq!(common.encoded_len(), 12);
}

/// 최악 창 칸(번호 0..K, 건수 `u64::MAX`, 메시지 번호 999, 여러 가지, 갈래 다섯 `u64::MAX`)의 크기.
/// 0은 기본값이라 칸이 빠지고 127 이하 번호는 varint 1바이트라 spec R11의 상한(2,155·21,055)보다 작다.
fn worst_cell(k: u32) -> FailureFields {
    FailureFields {
        codes: (0..k)
            .map(|id| FailureCode {
                code_id: id,
                count: u64::MAX,
                message: Some(999),
                varies: true,
            })
            .collect(),
        no_body: u64::MAX,
        not_json: u64::MAX,
        missing: u64::MAX,
        not_scalar: u64::MAX,
        other: u64::MAX,
    }
}

#[test]
fn window_cell_bytes() {
    assert_eq!(worst_cell(100).encoded_len(), 2_053);
    assert_eq!(worst_cell(1_000).encoded_len(), 20_925);
    // spec R11 상한 안.
    assert!(worst_cell(100).encoded_len() <= 2_155);
    assert!(worst_cell(1_000).encoded_len() <= 21_055);
    // 흔한 칸: 코드 5개, 건수 999,999.
    let common = FailureFields {
        codes: (0..5)
            .map(|id| FailureCode {
                code_id: id,
                count: 999_999,
                message: Some(999),
                varies: false,
            })
            .collect(),
        ..Default::default()
    };
    assert!(common.encoded_len() <= 80, "{}", common.encoded_len());
}
