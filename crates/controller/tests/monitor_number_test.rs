//! 모니터 숫자 글자(`monitor::number`)는 엔진 `checks::number`의 다시 내보내기다 — 본체 테스트는
//! `crates/engine/tests/number_text_test.rs`.

#[test]
fn monitor_number_reexport_compiles() {
    assert_eq!(
        handicap_controller::monitor::number::number_text(&serde_json::Number::from(1)),
        "1"
    );
}
