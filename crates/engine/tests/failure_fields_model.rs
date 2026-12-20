//! 스텝 `failure_fields`(실패 응답 칸)의 YAML 읽기·쓰기와 경로 검사 (body-check B1, spec R1).

use handicap_engine::scenario::{Scenario, Step};
use handicap_engine::{
    EngineError, FailureFields, FieldSource, prepare_scenario_steps, steps_have_failure_fields,
};

const ID: &str = "01HX0000000000000000000001";

fn http_step_yaml(indent: &str, id: &str, name: &str, fields: &str) -> String {
    let mut s = String::new();
    s.push_str(&format!("{indent}- id: \"{id}\"\n"));
    s.push_str(&format!("{indent}  name: {name}\n"));
    s.push_str(&format!("{indent}  type: http\n"));
    s.push_str(&format!("{indent}  request:\n"));
    s.push_str(&format!("{indent}    method: GET\n"));
    s.push_str(&format!("{indent}    url: \"http://127.0.0.1/o\"\n"));
    for line in fields.lines() {
        s.push_str(&format!("{indent}  {line}\n"));
    }
    s
}

fn scenario_with(fields: &str) -> String {
    format!(
        "version: 1\nname: ff\nsteps:\n{}",
        http_step_yaml("  ", ID, "주문", fields)
    )
}

fn first_fields(sc: &Scenario) -> Option<&FailureFields> {
    match &sc.steps[0] {
        Step::Http(h) => h.failure_fields.as_ref(),
        other => panic!("http 스텝이어야 한다: {other:?}"),
    }
}

fn err_text(r: Result<Scenario, EngineError>) -> String {
    match r {
        Ok(_) => panic!("거절돼야 한다"),
        Err(EngineError::BodyCheckInvalid(m)) => m,
        Err(other) => panic!("BodyCheckInvalid여야 한다: {other:?}"),
    }
}

#[test]
fn yaml_round_trip_code_only() {
    let sc = Scenario::from_yaml(&scenario_with("failure_fields: { code: $.code }")).unwrap();
    let f = first_fields(&sc).unwrap();
    assert_eq!(f.spec().code, FieldSource::JsonPath("$.code".into()));
    assert_eq!(f.spec().message, None);
    let out = sc.to_yaml().unwrap();
    assert!(out.contains("failure_fields"), "{out}");
    assert!(!out.contains("message"), "message 없으면 키 없음: {out}");
    let again = Scenario::from_yaml(&out).unwrap();
    assert_eq!(again, sc);
}

#[test]
fn yaml_round_trip_code_and_message() {
    let sc = Scenario::from_yaml(&scenario_with(
        "failure_fields: { code: $.code, message: $.message }",
    ))
    .unwrap();
    let f = first_fields(&sc).unwrap();
    assert_eq!(
        f.spec().message,
        Some(FieldSource::JsonPath("$.message".into()))
    );
    let out = sc.to_yaml().unwrap();
    assert!(out.contains("message"), "{out}");
    assert_eq!(Scenario::from_yaml(&out).unwrap(), sc);
}

#[test]
fn scenario_without_fields_bytes_unchanged() {
    let fixture = include_str!("fixtures/two_step.yaml");
    let sc = Scenario::from_yaml(fixture).unwrap();
    let out = sc.to_yaml().unwrap();
    assert!(!out.contains("failure_fields"), "{out}");
    // 읽고 쓴 글자가 다시 읽고 써도 같다(칸이 없을 때 새 키가 끼지 않는다).
    assert_eq!(Scenario::from_yaml(&out).unwrap().to_yaml().unwrap(), out);
    // 칸이 None인 스텝을 직접 직렬화해도 키가 없다.
    for s in &sc.steps {
        if let Step::Http(h) = s {
            assert!(h.failure_fields.is_none());
            let y = serde_yaml::to_string(h).unwrap();
            assert!(!y.contains("failure_fields"), "{y}");
        }
    }
}

#[test]
fn map_value_rejected_with_reason() {
    let e = Scenario::from_yaml(&scenario_with("failure_fields: { code: { header: X } }"))
        .unwrap_err()
        .to_string();
    assert!(e.contains("이 칸 모양은 아직 쓸 수 없습니다"), "{e}");
}

#[test]
fn unknown_key_rejected() {
    assert!(Scenario::from_yaml(&scenario_with("failure_fields: { codee: $.code }")).is_err());
    assert!(
        Scenario::from_yaml(&scenario_with(
            "failure_fields: { code: $.code, extra: $.x }"
        ))
        .is_err()
    );
}

#[test]
fn code_required() {
    assert!(Scenario::from_yaml(&scenario_with("failure_fields: { message: $.message }")).is_err());
}

#[test]
fn bad_path_rejected_with_step_and_slot() {
    let m = err_text(Scenario::from_yaml(&scenario_with(
        "failure_fields: { code: \"$..a..b\" }",
    )));
    assert!(
        m.starts_with(&format!("실패 응답 칸 오류 — 스텝 「주문」({ID}) 코드 칸:")),
        "{m}"
    );
    assert!(m.contains("이 JSON 경로 문법은 쓸 수 없습니다"), "{m}");

    let m = err_text(Scenario::from_yaml(&scenario_with(
        "failure_fields: { code: $.code, message: \"\" }",
    )));
    assert!(m.contains("메시지 칸"), "{m}");
    assert!(m.contains("JSON 경로는 1–500자여야 합니다"), "{m}");
}

#[test]
fn path_501_chars_rejected() {
    let p = format!("$.{}", "a".repeat(499)); // 501자
    assert_eq!(p.chars().count(), 501);
    let m = err_text(Scenario::from_yaml(&scenario_with(&format!(
        "failure_fields: {{ code: \"{p}\" }}"
    ))));
    assert!(m.contains("JSON 경로는 1–500자여야 합니다"), "{m}");
}

#[test]
fn path_500_chars_ok() {
    let p = format!("$.{}", "a".repeat(498)); // 500자
    assert_eq!(p.chars().count(), 500);
    Scenario::from_yaml(&scenario_with(&format!(
        "failure_fields: {{ code: \"{p}\" }}"
    )))
    .unwrap();
}

#[test]
fn nested_steps_validated() {
    let bad = "failure_fields: { code: \"$..a..b\" }";
    let inner = |kind: &str| -> String {
        let h = http_step_yaml("        ", "01HX0000000000000000000009", "안쪽", bad);
        match kind {
            "loop" => format!(
                "version: 1\nname: n\nsteps:\n  - id: \"01HX0000000000000000000002\"\n    name: L\n    type: loop\n    repeat: 2\n    do:\n{h}"
            ),
            "elif" => format!(
                "version: 1\nname: n\nsteps:\n  - id: \"01HX0000000000000000000002\"\n    name: I\n    type: if\n    cond: {{ left: \"1\", op: eq, right: \"1\" }}\n    then: []\n    elif:\n      - cond: {{ left: \"1\", op: eq, right: \"1\" }}\n        then:\n{h}"
            ),
            _ => format!(
                "version: 1\nname: n\nsteps:\n  - id: \"01HX0000000000000000000002\"\n    name: P\n    type: parallel\n    branches:\n      - name: b\n        steps:\n{h}"
            ),
        }
    };
    for kind in ["loop", "elif", "parallel"] {
        let y = inner(kind);
        let m = err_text(Scenario::from_yaml(&y));
        assert!(
            m.contains("실패 응답 칸 오류 — 스텝 「안쪽」"),
            "{kind}: {m}"
        );
    }
}

#[test]
fn setup_step_rejected() {
    // 준비 구간은 http 스텝만 받는다(loop·if·parallel은 읽을 때 거절) — 그 http 스텝에 칸을 둔 경우.
    let h = http_step_yaml(
        "    ",
        "01HX0000000000000000000009",
        "준비",
        "failure_fields: { code: $.code }",
    );
    let body = http_step_yaml("  ", ID, "본", "failure_fields: { code: $.code }");
    let y = format!("version: 1\nname: s\nsetup:\n  steps:\n{h}steps:\n{body}");
    let m = err_text(Scenario::from_yaml(&y));
    assert!(
        m.contains("실패 응답 칸 모으기는 준비 스텝에서 아직 쓸 수 없습니다"),
        "{m}"
    );
    assert!(m.contains("「준비」"), "{m}");
    // 본 스텝만 칸이 있으면 통과.
    let ok = format!(
        "version: 1\nname: s\nsetup:\n  steps:\n{}steps:\n{body}",
        http_step_yaml("    ", "01HX0000000000000000000003", "준비", "")
    );
    Scenario::from_yaml(&ok).unwrap();
}

#[test]
fn template_prepare_validates_paths() {
    let y = scenario_with("failure_fields: { code: $.code }");
    let good = Scenario::from_yaml(&y).unwrap();
    assert!(prepare_scenario_steps(&[&good.steps]).is_ok());
    assert!(steps_have_failure_fields(&good.steps));
    // 읽기 단계의 검사를 거치지 않고 만든 나쁜 경로.
    let bad_yaml = scenario_with("failure_fields: { code: \"$..a..b\" }");
    let bad: Scenario = serde_yaml::from_str(&bad_yaml).unwrap();
    let e = prepare_scenario_steps(&[&bad.steps]).unwrap_err();
    assert!(matches!(e, EngineError::BodyCheckInvalid(m) if m.contains("코드 칸")));
}
