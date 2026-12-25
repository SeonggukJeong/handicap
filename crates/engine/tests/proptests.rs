//! Property tests for engine core contracts: template render must not panic
//! on arbitrary input, scenario YAML round-trips identity, and the extract
//! evaluator is deterministic. Strategies are intentionally narrow — just
//! enough to exercise parser paths without becoming a fuzzer.

use std::collections::BTreeMap;

use handicap_engine::ResponseCharset;
use handicap_engine::extract::ResponseFacts;
use handicap_engine::scenario::{
    Assertion, Body, CompareOp, Condition, CookieJarMode, Decode, DisabledRows, ElifBranch,
    Extract, HttpMethod, HttpStep, IfStep, LoopStep, Request, StatusExpect, Step,
};
use handicap_engine::template::{TemplateContext, render};
use handicap_engine::{FailureFields, FailureFieldsSpec, FieldSource};
use handicap_engine::{
    GenSpec, RandomIntGen, RandomStringGen, Refresh, Scenario, VarDecl, evaluate_extracts,
};
use proptest::collection::{btree_map, vec};
use proptest::option;
use proptest::prelude::*;

fn arb_ident() -> impl Strategy<Value = String> {
    "[a-z]{1,10}"
}

fn arb_http_method() -> impl Strategy<Value = HttpMethod> {
    prop_oneof![
        Just(HttpMethod::Get),
        Just(HttpMethod::Post),
        Just(HttpMethod::Put),
        Just(HttpMethod::Patch),
        Just(HttpMethod::Delete),
        Just(HttpMethod::Head),
        Just(HttpMethod::Options),
    ]
}

fn arb_assertion() -> impl Strategy<Value = Assertion> {
    prop_oneof![
        (100u16..600u16).prop_map(StatusExpect::One),
        proptest::collection::vec(100u16..600u16, 2..5).prop_map(StatusExpect::AnyOf),
        Just(StatusExpect::Any),
    ]
    .prop_map(Assertion::Status)
}

fn arb_decode() -> impl Strategy<Value = Decode> {
    prop_oneof![Just(Decode::Base64), Just(Decode::Jwt)]
}

fn arb_extract() -> impl Strategy<Value = Extract> {
    prop_oneof![
        (
            arb_ident(),
            "[a-zA-Z_][a-zA-Z0-9_.$]{0,16}",
            option::of(arb_decode()),
            option::of("\\$\\.[a-z]{1,8}"),
            option::of("[a-z0-9_-]{1,12}"),
        )
            .prop_map(|(var, path, decode, claim, default)| Extract::Body {
                var,
                path: format!("${path}").into(),
                decode,
                claim: claim.map(Into::into),
                default,
            }),
        (
            arb_ident(),
            "[A-Za-z][A-Za-z0-9-]{0,20}",
            option::of(arb_decode()),
            option::of("\\$\\.[a-z]{1,8}"),
            option::of("[a-z0-9_-]{1,12}"),
        )
            .prop_map(|(var, name, decode, claim, default)| Extract::Header {
                var,
                name,
                decode,
                claim: claim.map(Into::into),
                default
            }),
        (
            arb_ident(),
            "[A-Za-z][A-Za-z0-9_]{0,20}",
            option::of(arb_decode()),
            option::of("\\$\\.[a-z]{1,8}"),
            option::of("[a-z0-9_-]{1,12}"),
        )
            .prop_map(|(var, name, decode, claim, default)| Extract::Cookie {
                var,
                name,
                decode,
                claim: claim.map(Into::into),
                default
            }),
        arb_ident().prop_map(|var| Extract::Status { var }),
    ]
}

fn arb_body() -> impl Strategy<Value = Body> {
    prop_oneof![
        ".*".prop_map(Body::Raw),
        btree_map(arb_ident(), ".*", 0..3).prop_map(Body::Form),
        ".*".prop_map(|s| Body::Json(serde_json::Value::String(s))),
    ]
}

fn arb_http_step() -> impl Strategy<Value = HttpStep> {
    (
        "[0-9A-HJKMNP-TV-Z]{26}",
        arb_ident(),
        arb_http_method(),
        "(/[a-z0-9/_-]{0,20}|\\{\\{[a-z]{1,5}\\}\\}/[a-z0-9/_-]{0,10})",
        btree_map("[A-Za-z][A-Za-z0-9-]{0,10}", ".*", 0..3),
        option::of(arb_body()),
        vec(arb_assertion(), 0..3),
        vec(arb_extract(), 0..3),
        prop_oneof![
            Just(None),
            Just(Some(ResponseCharset::Utf8)),
            Just(Some(ResponseCharset::EucKr))
        ],
        prop_oneof![
            Just(None),
            Just(Some(FailureFields::new(FailureFieldsSpec {
                code: FieldSource::JsonPath("$.code".into()),
                message: None,
            }))),
            Just(Some(FailureFields::new(FailureFieldsSpec {
                code: FieldSource::JsonPath("$.code".into()),
                message: Some(FieldSource::JsonPath("$.result.message".into())),
            })))
        ],
    )
        .prop_map(
            |(
                id,
                name,
                method,
                url,
                headers,
                body,
                assert,
                extract,
                response_charset,
                failure_fields,
            )| HttpStep {
                id,
                name,
                request: Request {
                    method,
                    url,
                    headers,
                    body,
                    disabled: DisabledRows::default(),
                },
                assert,
                extract,
                timeout_seconds: None,
                think_time: None,
                response_charset,
                failure_fields,
            },
        )
}

fn arb_compare_op() -> impl Strategy<Value = CompareOp> {
    prop_oneof![
        Just(CompareOp::Eq),
        Just(CompareOp::Ne),
        Just(CompareOp::Contains),
        Just(CompareOp::Matches),
        Just(CompareOp::Lt),
        Just(CompareOp::Gt),
        Just(CompareOp::Lte),
        Just(CompareOp::Gte),
        Just(CompareOp::Exists),
        Just(CompareOp::Empty),
    ]
}

// Operand alphabet is intentionally restricted to `[a-z0-9]` (+ `{{var}}` form): this
// property pins the structural manual-serde round-trip, not YAML-special-string quoting.
// Special operands (yaml keywords, `:` / `#` / leading-space, etc.) are covered by the
// deterministic unit tests in `scenario.rs` (the Condition serde tests). All-digit
// operands ARE generated here and provably round-trip (serde forces the typed String).
fn arb_compare() -> impl Strategy<Value = Condition> {
    (
        "(\\{\\{[a-z]{1,5}\\}\\}|[a-z0-9]{0,8})",
        arb_compare_op(),
        option::of("[a-z0-9]{0,8}"),
    )
        .prop_map(|(left, op, right)| Condition::Compare { left, op, right })
}

// One level of grouping over leaves — bounded so the generator terminates.
fn arb_condition() -> impl Strategy<Value = Condition> {
    prop_oneof![
        3 => arb_compare(),
        1 => vec(arb_compare(), 1..3).prop_map(Condition::All),
        1 => vec(arb_compare(), 1..3).prop_map(Condition::Any),
    ]
}

fn arb_if_step() -> impl Strategy<Value = Step> {
    (
        "[0-9A-HJKMNP-TV-Z]{26}",
        arb_ident(),
        arb_condition(),
        vec(arb_http_step().prop_map(Step::Http), 0..3),
        vec(
            (
                arb_condition(),
                vec(arb_http_step().prop_map(Step::Http), 0..2),
            )
                .prop_map(|(cond, then_)| ElifBranch { cond, then_ }),
            0..2,
        ),
        vec(arb_http_step().prop_map(Step::Http), 0..2),
    )
        .prop_map(|(id, name, cond, then_, elif, else_)| {
            Step::If(IfStep {
                id,
                name,
                cond,
                then_,
                elif,
                else_,
            })
        })
}

fn arb_step() -> impl Strategy<Value = Step> {
    prop_oneof![
        4 => arb_http_step().prop_map(Step::Http),
        1 => (
            "[0-9A-HJKMNP-TV-Z]{26}",
            arb_ident(),
            1u32..4u32,
            vec(arb_http_step().prop_map(Step::Http), 1..3),
            proptest::option::of(arb_compare()),
            any::<bool>(),
            any::<bool>(),
        )
            .prop_map(|(id, name, repeat, do_, while_, keep_think, no_repeat)| {
                // repeat 없음은 while이 있을 때만(while 없는 loop은 repeat이 의미).
                let repeat = if while_.is_some() && no_repeat {
                    None
                } else {
                    Some(repeat)
                };
                Step::Loop(LoopStep {
                    id,
                    name,
                    repeat,
                    do_,
                    while_,
                    keep_think,
                })
            }),
        1 => arb_if_step(),
    ]
}

// variables 값 전략: 정적 문자열 또는 생성기(GenSpec 4종). round-trip proptest가
// 생성기까지 실제로 커버하도록 naive `VarDecl::Static` 래핑만 하지 않는다
// (dynamic-vars Task 2). date는 serde 경유로만 만든다 — offset_secs/tz_parsed가
// pub(crate)라 이 테스트 크레이트에서 DateGen 구조체 리터럴을 만들 수 없고,
// serde가 캐시 필드를 정합되게 채우는 유일한 경로다.
fn arb_var_decl_base() -> impl Strategy<Value = VarDecl> {
    prop_oneof![
        ".*".prop_map(VarDecl::Static),
        // date: 유효 파라미터만 (proptest는 round-trip 검증이 목적 — 거부 케이스는
        // genvars 단위 테스트 소유).
        (
            prop_oneof![
                Just(None),
                Just(Some("+7d".to_string())),
                Just(Some("-30m".to_string()))
            ],
            prop_oneof![
                Just(None),
                Just(Some("Asia/Seoul".to_string())),
                Just(Some("UTC".to_string()))
            ],
            prop_oneof![
                Just("%Y-%m-%d"),
                Just("unix"),
                Just("unix_ms"),
                Just("%H:%M:%S")
            ],
        )
            .prop_map(|(offset, tz, f)| {
                // TryFrom 경유로 도메인 불변식(offset_secs/tz_parsed 캐시) 구축 — 수동 조립 금지.
                let mut m = serde_yaml::Mapping::new();
                m.insert("gen".into(), "date".into());
                m.insert("format".into(), f.into());
                if let Some(o) = &offset {
                    m.insert("offset".into(), o.clone().into());
                }
                if let Some(t) = &tz {
                    m.insert("tz".into(), t.clone().into());
                }
                serde_yaml::from_value::<VarDecl>(serde_yaml::Value::Mapping(m)).unwrap()
            }),
        (any::<i64>(), 0u32..10_000, 1u32..1000).prop_map(|(min, span, step)| {
            let max = min.saturating_add(span as i64);
            VarDecl::Gen {
                spec: GenSpec::RandomInt(RandomIntGen {
                    min,
                    max: max.max(min),
                    step,
                }),
                refresh: Refresh::Iteration,
            }
        }),
        Just(VarDecl::Gen {
            spec: GenSpec::Uuid,
            refresh: Refresh::Iteration
        }),
        (1u32..=64).prop_map(|length| VarDecl::Gen {
            spec: GenSpec::RandomString(RandomStringGen { length }),
            refresh: Refresh::Iteration,
        }),
        // pick_array: serde 경유 구성(candidates 캐시가 pub(crate)) — 유효 파라미터만.
        (
            1u32..=40,
            prop_oneof![Just(None), Just(Some("1")), Just(Some("1-3, 5"))],
            prop_oneof![
                Just(None),
                Just(Some(serde_yaml::Value::from("True"))),
                Just(Some(serde_yaml::Value::Number(1.into()))),
                Just(Some(serde_yaml::Value::Null)),
            ],
        )
            .prop_map(|(len, pos, pick)| {
                let length = len.max(5); // "1-3, 5"가 유효하도록
                let mut m = serde_yaml::Mapping::new();
                m.insert("gen".into(), "pick_array".into());
                m.insert(
                    "length".into(),
                    serde_yaml::Value::Number(u64::from(length).into()),
                );
                m.insert("min".into(), serde_yaml::Value::Number(1.into()));
                m.insert("max".into(), serde_yaml::Value::Number(2.into()));
                if let Some(p) = pos {
                    m.insert("positions".into(), p.into());
                }
                if let Some(v) = pick {
                    m.insert("pick".into(), v);
                }
                serde_yaml::from_value::<VarDecl>(serde_yaml::Value::Mapping(m)).unwrap()
            }),
    ]
}

// refresh 차원(spec 2026-10-17-genvar-per-request §9): 생성기면 절반 확률로 Request.
// round-trip이 `refresh: request` 방출·재파싱까지 덮는다.
fn arb_var_decl() -> impl Strategy<Value = VarDecl> {
    (arb_var_decl_base(), any::<bool>()).prop_map(|(d, per_request)| match d {
        VarDecl::Gen { spec, .. } if per_request => VarDecl::Gen {
            spec,
            refresh: Refresh::Request,
        },
        other => other,
    })
}

fn arb_scenario() -> impl Strategy<Value = Scenario> {
    (
        arb_ident(),
        prop_oneof![Just(CookieJarMode::Auto), Just(CookieJarMode::Off)],
        btree_map(arb_ident(), arb_var_decl(), 0..3),
        vec(arb_step(), 0..4),
    )
        .prop_map(|(name, cookie_jar, variables, steps)| Scenario {
            version: 1,
            name,
            cookie_jar,
            default_think_time: None,
            notes: None,
            setup: None,
            variables,
            steps,
        })
}

proptest! {
    #[test]
    fn template_render_never_panics(input in ".*") {
        let vars: BTreeMap<String, String> = BTreeMap::new();
        let env: BTreeMap<String, String> = BTreeMap::new();
        let ctx = TemplateContext { vars: &vars, env: &env, vu_id: 0, iter_id: 0, loop_index: None };
        let _ = render(&input, &ctx);
    }

    #[test]
    fn scenario_yaml_round_trip(s in arb_scenario()) {
        let y = s.to_yaml().expect("serialize");
        let s2 = Scenario::from_yaml(&y).unwrap_or_else(|_| panic!("deserialize:\n{y}"));
        prop_assert_eq!(s, s2);
    }

    #[test]
    fn evaluate_is_deterministic(body in ".*", name in "[A-Z][A-Z0-9_]{0,8}") {
        let facts = ResponseFacts {
            status: 200,
            headers: &[("X-T".into(), "v".into())],
            set_cookies: &[format!("{name}=v; Path=/")],
            body: body.as_bytes(),
        };
        let xs = vec![
            Extract::Header { var: "h".into(), name: "X-T".into(), decode: None, claim: None, default: None },
            Extract::Cookie { var: "c".into(), name: name.clone(), decode: None, claim: None, default: None },
            Extract::Status { var: "s".into() },
        ];
        let a = evaluate_extracts(&xs, &facts);
        let b = evaluate_extracts(&xs, &facts);
        match (a, b) {
            (Ok(a), Ok(b)) => prop_assert_eq!(a, b),
            (Err(a), Err(b)) => prop_assert_eq!(a.to_string(), b.to_string()),
            _ => prop_assert!(false, "non-deterministic result"),
        }
    }
}
