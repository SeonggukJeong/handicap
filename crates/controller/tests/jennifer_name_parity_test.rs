//! `instanceName`을 읽는 규칙이 하나임을 잡는다: B1의 `decode_slot`과 pod 요약·선이 같은 본문에서
//! 같은 자리를 성공/실패로 친다.

use handicap_controller::jennifer::client::gzip;
use handicap_controller::jennifer::pods::{PodSeriesBuilder, PodSummaryBuilder};
use handicap_controller::jennifer::read::decode_slot;
use handicap_controller::store::jennifer::SampleRow;

fn row(body: Vec<u8>) -> SampleRow {
    SampleRow {
        seq: 0,
        sent_ms: 0,
        recv_ms: 1_000,
        ok: true,
        body_gz: Some(gzip(&body)),
    }
}

/// 이름 칸에 `name_value`(JSON 원문 바이트)를 넣은 둘째 항목이 든 본문.
fn body_with(name_value: &[u8]) -> Vec<u8> {
    let mut b = br#"{"result":[{"instanceName":"a","procCPU":1},{"instanceName":"#.to_vec();
    b.extend_from_slice(name_value);
    b.extend_from_slice(br#","procCPU":2}]}"#);
    b
}

/// (B1 `decode_slot` 성공, 요약 성공, 선 성공)
fn outcomes(name_value: &[u8]) -> (bool, bool, bool) {
    let body = body_with(name_value);
    let b1 = decode_slot(&gzip(&body)).is_some();
    let mut sum = PodSummaryBuilder::new(0, 10_000, 5);
    sum.push(row(body.clone()));
    let summary = !sum.finish().pods.is_empty();
    let mut ser = PodSeriesBuilder::new(&["a".to_owned()]);
    ser.push(row(body));
    let (_, lines) = ser.finish();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].name, "a");
    let series = lines[0].proc_cpu[0].is_some();
    (b1, summary, series)
}

/// JSON `\uXXXX` 이스케이프 원문(소스에 `\u`를 쓰면 도구가 글자로 바꿔 버려 코드로 만든다).
fn esc(hex4: &str) -> String {
    format!("{}u{hex4}", '\\')
}

fn quoted(head: &str, fill: usize, tail: &[u8]) -> Vec<u8> {
    let mut v = vec![b'"'];
    v.extend_from_slice(head.as_bytes());
    v.extend(std::iter::repeat_n(b'x', fill));
    v.extend_from_slice(tail);
    v.push(b'"');
    v
}

#[test]
fn name_rule_is_the_same_in_b1_and_pods() {
    let long = 4_000;
    let pair = esc("D83D") + &esc("DE00");
    let pairs = pair.repeat(600);
    let (nul, hi, lo, a) = (esc("0000"), esc("D800"), esc("DC00"), esc("0041"));
    let cases: Vec<(&str, Vec<u8>, bool)> = vec![
        ("short valid", quoted("", 5, b""), true),
        ("long valid", quoted("", long, b""), true),
        ("long valid surrogate pair", quoted(&pairs, 0, b""), true),
        ("short valid surrogate pair", quoted(&pair, 3, b""), true),
        ("long nul escape", quoted(&nul, long, b""), true),
        ("short lone high", quoted(&hi, 5, b""), false),
        ("long lone high", quoted(&hi, long, b""), false),
        ("short lone low", quoted(&lo, 5, b""), false),
        ("long lone low", quoted(&lo, long, b""), false),
        (
            "short high then non-surrogate escape",
            quoted(&(hi.clone() + &a), 5, b""),
            false,
        ),
        (
            "long high then non-surrogate escape",
            quoted(&(hi.clone() + &a), long, b""),
            false,
        ),
        (
            "long high at the very end",
            quoted("", long, hi.as_bytes()),
            false,
        ),
        (
            "long escaped backslash then u-text is not an escape",
            quoted(&format!("{0}{0}uD800", '\\'), long, b""),
            true,
        ),
        ("long bad hex", quoted(&esc("ZZZZ"), long, b""), false),
        ("short bad hex", quoted(&esc("ZZZZ"), 5, b""), false),
        ("long unknown escape", quoted(r"\x", long, b""), false),
        ("short unknown escape", quoted(r"\x", 5, b""), false),
        ("long raw control char", quoted("", long, b"\x01"), false),
        ("short raw control char", quoted("", 5, b"\x01"), false),
        ("long invalid utf-8", quoted("", long, b"\xff"), false),
        ("short invalid utf-8", quoted("", 5, b"\xff"), false),
        (
            "array name with invalid utf-8",
            b"[\"\xff\"]".to_vec(),
            false,
        ),
        ("array name valid", br#"["a"]"#.to_vec(), true),
        ("number name", b"12".to_vec(), true),
        ("number name out of range", b"1e400".to_vec(), true),
        (
            "negative number name out of range",
            b"-1e400".to_vec(),
            true,
        ),
        ("null name", b"null".to_vec(), true),
    ];
    let mut bad = Vec::new();
    for (what, value, expect) in &cases {
        let (b1, summary, series) = outcomes(value);
        if !(b1 == *expect && summary == *expect && series == *expect) {
            bad.push(format!(
                "{what}: 기대 {expect}, B1 {b1}, 요약 {summary}, 선 {series}"
            ));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
