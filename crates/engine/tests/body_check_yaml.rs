//! 본문 검사 줄(`assert`의 `body:`)의 YAML 읽기·쓰기 (body-check A1, spec R1).

use handicap_engine::checks::{BodyCheck, BodyCheckSpec, CheckOp, CheckValue};
use handicap_engine::scenario::{Assertion, Scenario, Step};
use proptest::prelude::*;

const R1_EXAMPLE: &str = r#"
version: 1
name: body-check
steps:
  - id: "01HX0000000000000000000001"
    name: order
    type: http
    request:
      method: GET
      url: "http://127.0.0.1/order"
    assert:
      - status: [200, 409]
      - body: { path: $.code, op: one_of, value: ["0000", "0001"] }
      - body: { path: $.result.message, op: not_contains, value: "오류", trim: true }
      - body: { op: not_contains, value: Exception, ignore_case: true }
"#;

fn scenario_with_asserts(asserts: &str) -> String {
    format!(
        r#"
version: 1
name: body-check
steps:
  - id: "01HX0000000000000000000001"
    name: order
    type: http
    request:
      method: GET
      url: "http://127.0.0.1/order"
    assert:
{asserts}
"#
    )
}

fn http_asserts(sc: &Scenario) -> &[Assertion] {
    match &sc.steps[0] {
        Step::Http(h) => &h.assert,
        other => panic!("http 스텝이어야 한다: {other:?}"),
    }
}

fn body_specs(sc: &Scenario) -> Vec<BodyCheckSpec> {
    http_asserts(sc)
        .iter()
        .filter_map(|a| match a {
            Assertion::Body(b) => Some(b.spec().clone()),
            Assertion::Status(_) => None,
        })
        .collect()
}

#[test]
fn roundtrip_body_lines() {
    let sc = Scenario::from_yaml(R1_EXAMPLE).expect("R1 예가 읽혀야 한다");
    let specs = body_specs(&sc);
    assert_eq!(
        specs,
        vec![
            BodyCheckSpec {
                path: Some("$.code".into()),
                op: CheckOp::OneOf,
                value: Some(CheckValue::List(vec!["0000".into(), "0001".into()])),
                ignore_case: false,
                trim: false,
            },
            BodyCheckSpec {
                path: Some("$.result.message".into()),
                op: CheckOp::NotContains,
                value: Some(CheckValue::One("오류".into())),
                ignore_case: false,
                trim: true,
            },
            BodyCheckSpec {
                path: None,
                op: CheckOp::NotContains,
                value: Some(CheckValue::One("Exception".into())),
                ignore_case: true,
                trim: false,
            },
        ]
    );
    let out = sc.to_yaml().expect("쓰기");
    let again = Scenario::from_yaml(&out).unwrap_or_else(|e| panic!("다시 읽기 {e}:\n{out}"));
    assert_eq!(again, sc);
    assert!(!out.contains("ignore_case: false"), "{out}");
    assert!(!out.contains("trim: false"), "{out}");
    // 키 순서 path, op, value, ignore_case, trim
    let p = out.find("path: $.result.message").expect("path");
    let o = out[p..].find("op: not_contains").expect("op") + p;
    let v = out[o..].find("value:").expect("value") + o;
    let t = out[v..].find("trim: true").expect("trim") + v;
    assert!(p < o && o < v && v < t, "{out}");
}

/// 이 슬라이스 전 코드(master `bf3f47cc` 위 `0fe20286`)로 `two_step.yaml`을 읽고 쓴 글자.
const TWO_STEP_BEFORE: &str = "version: 1\nname: two step token flow\nvariables:\n  base: http://placeholder\ncookie_jar: auto\nsteps:\n- type: http\n  id: 01HX0000000000000000000001\n  name: login\n  request:\n    method: POST\n    url: '{{base}}/login'\n    headers: {}\n    body:\n      json:\n        password: ${PASSWORD:-pw}\n        username: ${USERNAME:-demo}\n  assert:\n  - status: 200\n  extract:\n  - from: body\n    var: token\n    path: $.access_token\n- type: http\n  id: 01HX0000000000000000000002\n  name: profile\n  request:\n    method: GET\n    url: '{{base}}/me'\n    headers:\n      Authorization: Bearer {{token}}\n    body: null\n  assert:\n  - status: 200\n  extract: []\n";

#[test]
fn no_body_lines_yaml_byte_identical() {
    let sc = Scenario::from_yaml(include_str!("fixtures/two_step.yaml")).expect("픽스처");
    assert_eq!(sc.to_yaml().expect("쓰기"), TWO_STEP_BEFORE);
}

const QUOTE_HINT: &str = "값을 따옴표로 감싸세요(예: \"0001\")";

fn parse_err(asserts: &str) -> String {
    match Scenario::from_yaml(&scenario_with_asserts(asserts)) {
        Ok(_) => panic!("거부되어야 한다:\n{asserts}"),
        Err(e) => e.to_string(),
    }
}

#[test]
fn unquoted_number_value_rejected() {
    for line in [
        "      - body: { path: $.code, op: eq, value: 1 }",
        "      - body: { path: $.code, op: eq, value: 1.5 }",
        "      - body: { path: $.code, op: one_of, value: [\"0000\", 1] }",
        "      - body: { path: $.ok, op: eq, value: true }",
        "      - body: { path: $.ok, op: eq, value: null }",
    ] {
        let e = parse_err(line);
        assert!(e.contains(QUOTE_HINT), "{line} → {e}");
    }
}

/// serde_yaml 0.9.34는 앞자리가 0인 숫자 글자를 글자로 읽는다(`de.rs` `digits_but_not_number`) —
/// 엔진은 "0001"을 그대로 받는다. UI `yaml` 2.x는 숫자 1로 읽어 에디터가 표시한다(UI가 더 엄격한 쪽).
#[test]
fn unquoted_leading_zero_reads_as_text() {
    let sc = Scenario::from_yaml(&scenario_with_asserts(
        "      - body: { path: $.code, op: eq, value: 0001 }",
    ))
    .expect("앞자리 0 숫자 글자는 글자로 읽힌다");
    let specs = body_specs(&sc);
    assert_eq!(specs[0].value, Some(CheckValue::One("0001".into())));
    let out = sc.to_yaml().expect("쓰기");
    let again = Scenario::from_yaml(&out).unwrap_or_else(|e| panic!("다시 읽기 {e}:\n{out}"));
    assert_eq!(body_specs(&again), specs);
}

#[test]
fn gt_accepts_number() {
    let sc = Scenario::from_yaml(&scenario_with_asserts(
        "      - body: { path: $.n, op: gt, value: 5 }",
    ))
    .expect("크다 비교는 숫자를 받는다");
    let specs = body_specs(&sc);
    assert_eq!(specs[0].value, Some(CheckValue::One("5".into())));
}

/// 크다/작다 줄: 숫자로 적은 값과 변수 든 값이 쓰고 다시 읽어도 같다.
#[test]
fn roundtrip_order_lines() {
    let sc = Scenario::from_yaml(&scenario_with_asserts(
        "      - body: { path: $.n, op: gt, value: 5 }\n      - body: { path: $.n, op: lte, value: \"{{n}}\" }\n      - body: { path: $.n, op: gte, value: -1.5 }",
    ))
    .expect("크다/작다 줄");
    let specs = body_specs(&sc);
    assert_eq!(
        specs
            .iter()
            .map(|s| (s.op, s.value.clone()))
            .collect::<Vec<_>>(),
        vec![
            (CheckOp::Gt, Some(CheckValue::One("5".into()))),
            (CheckOp::Lte, Some(CheckValue::One("{{n}}".into()))),
            (CheckOp::Gte, Some(CheckValue::One("-1.5".into()))),
        ]
    );
    let out = sc.to_yaml().expect("쓰기");
    let again = Scenario::from_yaml(&out).unwrap_or_else(|e| panic!("다시 읽기 {e}:\n{out}"));
    assert_eq!(again, sc);
    assert_eq!(body_specs(&again), specs);
}

#[test]
fn unknown_key_rejected() {
    let e = parse_err("      - body: { op: contains, value: \"x\", foo: 1 }");
    assert!(e.contains("foo"), "{e}");
}

#[test]
fn empty_value_is_null_rejected() {
    let e = parse_err("      - body:\n          path: $.code\n          op: eq\n          value:");
    assert!(e.contains(QUOTE_HINT), "{e}");
}

// ── 임의 글자 왕복 ────────────────────────────────────────────────

/// 따옴표·YAML 특수 글자·숫자처럼 보이는 글자·제어 문자·여러 줄을 섞은 글자.
fn arb_text() -> impl Strategy<Value = String> {
    prop_oneof![
        any::<String>(),
        "[\\x00-\\x1f :#\"'~0-9a-zA-Z가-힣\\-\\n\\t\\r\\\\{}\\[\\],&*!|>%@`]{0,40}",
        prop_oneof![
            Just("0001".to_string()),
            Just("true".to_string()),
            Just("false".to_string()),
            Just("~".to_string()),
            Just("null".to_string()),
            Just("1e3".to_string()),
            Just("0x1F".to_string()),
            Just("0o17".to_string()),
            Just(".inf".to_string()),
            Just("-.nan".to_string()),
            Just(" 앞뒤 공백 ".to_string()),
            Just("a: b".to_string()),
            Just("# 주석".to_string()),
            Just("- x".to_string()),
            Just("첫 줄\n둘째 줄\n".to_string()),
            Just("\n\n".to_string()),
            Just("yes".to_string()),
            Just("Off".to_string()),
            Just("".to_string()),
        ],
    ]
    .prop_filter("값 상한 1,000자", |s| s.chars().count() <= 1000)
}

/// RFC 9535 작은따옴표 이름 하나로 감싼 경로 — 어떤 글자든 담을 수 있다.
fn quoted_path(name: &str) -> String {
    let mut p = String::from("$['");
    for c in name.chars() {
        match c {
            '\\' => p.push_str("\\\\"),
            '\'' => p.push_str("\\'"),
            c if (c as u32) < 0x20 => p.push_str(&format!("\\u{:04x}", c as u32)),
            c => p.push(c),
        }
    }
    p.push_str("']");
    p
}

fn arb_spec() -> impl Strategy<Value = BodyCheckSpec> {
    (
        arb_text(),
        arb_text(),
        proptest::collection::vec(arb_text(), 1..5),
        0u8..4,
        any::<bool>(),
        any::<bool>(),
    )
        .prop_filter_map(
            "상한 안의 경로",
            |(name, one, list, kind, ignore_case, trim)| {
                let path = quoted_path(&name);
                if path.chars().count() > 500 {
                    return None;
                }
                let spec = match kind {
                    0 => BodyCheckSpec {
                        path: Some(path),
                        op: CheckOp::Eq,
                        value: Some(CheckValue::One(one)),
                        ignore_case,
                        trim,
                    },
                    1 => BodyCheckSpec {
                        path: Some(path),
                        op: CheckOp::OneOf,
                        value: Some(CheckValue::List(list)),
                        ignore_case,
                        trim,
                    },
                    2 => {
                        if one.is_empty() {
                            return None;
                        }
                        BodyCheckSpec {
                            path: None,
                            op: CheckOp::Contains,
                            value: Some(CheckValue::One(one)),
                            ignore_case,
                            trim,
                        }
                    }
                    _ => BodyCheckSpec {
                        path: Some(path),
                        op: CheckOp::Exists,
                        value: None,
                        ignore_case: false,
                        trim: false,
                    },
                };
                Some(spec)
            },
        )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]
    #[test]
    fn proptest_string_values_roundtrip(specs in proptest::collection::vec(arb_spec(), 1..4)) {
        let mut sc = Scenario::from_yaml(&scenario_with_asserts("      - status: 200")).unwrap();
        if let Step::Http(h) = &mut sc.steps[0] {
            for s in &specs {
                h.assert.push(Assertion::Body(BodyCheck::new(s.clone())));
            }
        }
        let y = sc.to_yaml().expect("쓰기");
        let back = Scenario::from_yaml(&y).unwrap_or_else(|e| panic!("다시 읽기 {e}:\n{y}"));
        prop_assert_eq!(body_specs(&back), specs);
    }
}
