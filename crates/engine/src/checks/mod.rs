//! 응답 본문 검사의 공용 판정기 모음 (ADR-0071). 부하 run의 `assert` 본문 줄과 운영 모니터 칸 조건이 같이 쓴다.
//!
//! 본문 검사 줄 하나는 「적힌 것」(`BodyCheckSpec`)과 「준비된 것」(`Prepared`: 컴파일한 경로·정규식,
//! 정규화한 기대값, 미리 읽은 숫자)을 함께 든다. 준비는 `Scenario::from_yaml`이 읽은 뒤 한 번 훑어
//! (`prepare_steps`) 채우고, 그 길을 거치지 않은 줄은 처음 쓸 때 채운다(`BodyCheck::prepared`).

pub mod limits;
pub mod number;

use std::fmt;
use std::sync::{Arc, OnceLock};

use serde::de::{self, MapAccess, Visitor};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::error::EngineError;
use crate::scenario::{HttpStep, Step};
use limits::{
    MAX_BODY_CHECKS_PER_STEP, MAX_CHECK_PATH_CHARS, MAX_CHECK_VALUE_CHARS, MAX_ONE_OF_ITEMS,
    MAX_REGEX_CHARS, REGEX_SIZE_LIMIT,
};

/// 따옴표 규칙 거부 글 — `0001`을 따옴표 없이 쓰면 YAML 숫자 1로 읽혀 모든 요청이 실패한다(R1).
pub const QUOTE_VALUE_HINT: &str = "값을 따옴표로 감싸세요(예: \"0001\")";

/// 본문 검사의 비교(`op`). 화면 이름은 [`CheckOp::label`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum CheckOp {
    Exists,
    NotExists,
    NotEmpty,
    Empty,
    Eq,
    Ne,
    Contains,
    NotContains,
    OneOf,
    NotOneOf,
    Matches,
    NotMatches,
    Gt,
    Gte,
    Lt,
    Lte,
}

/// `op`가 받는 `value`의 모양 (R1 표의 `value` 칸).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ValueKind {
    /// 값을 적지 않는다.
    None,
    /// 글자 하나.
    One,
    /// 글자 하나, 빈 글자 금지.
    NonEmpty,
    /// 글자 목록(1–64개).
    List,
    /// 정규식 하나(변수 없음).
    Regex,
    /// 유한한 숫자(변수면 요청마다 읽는다).
    Number,
}

impl CheckOp {
    /// 경로 없이 본문 전체 글자에 쓸 수 있는가.
    pub fn allows_body_text(self) -> bool {
        use CheckOp::*;
        matches!(
            self,
            NotEmpty | Empty | Contains | NotContains | Matches | NotMatches
        )
    }

    pub fn value_kind(self) -> ValueKind {
        use CheckOp::*;
        match self {
            Exists | NotExists | NotEmpty | Empty => ValueKind::None,
            Eq | Ne => ValueKind::One,
            Contains | NotContains => ValueKind::NonEmpty,
            OneOf | NotOneOf => ValueKind::List,
            Matches | NotMatches => ValueKind::Regex,
            Gt | Gte | Lt | Lte => ValueKind::Number,
        }
    }

    /// 「대소문자 무시」를 쓸 수 있는가.
    pub fn allows_ignore_case(self) -> bool {
        use CheckOp::*;
        matches!(
            self,
            Eq | Ne | Contains | NotContains | OneOf | NotOneOf | Matches | NotMatches
        )
    }

    /// 「앞뒤 공백 무시」를 쓸 수 있는가.
    pub fn allows_trim(self) -> bool {
        use CheckOp::*;
        matches!(self, Eq | Ne | Contains | NotContains | OneOf | NotOneOf)
    }

    /// 화면 이름 (R1 표).
    pub fn label(self) -> &'static str {
        use CheckOp::*;
        match self {
            Exists => "있음",
            NotExists => "없음",
            NotEmpty => "비어 있지 않음",
            Empty => "비어 있음",
            Eq => "같음",
            Ne => "같지 않음",
            Contains => "포함",
            NotContains => "포함하지 않음",
            OneOf => "목록 중 하나",
            NotOneOf => "목록에 없음",
            Matches => "정규식에 맞음",
            NotMatches => "정규식에 안 맞음",
            Gt => "보다 큼",
            Gte => "이상",
            Lt => "보다 작음",
            Lte => "이하",
        }
    }
}

/// 적힌 기대값: 글자 하나 또는 글자 목록. 숫자로 적힌 크다/작다 기대값도 그 글자로 담는다
/// (`f64`를 담으면 `Scenario`의 `Eq` 파생이 깨진다).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum CheckValue {
    One(String),
    List(Vec<String>),
}

impl Serialize for CheckValue {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            CheckValue::One(v) => s.serialize_str(v),
            CheckValue::List(vs) => vs.serialize(s),
        }
    }
}

/// 적힌 본문 검사 줄 (YAML `body: {path, op, value, ignore_case, trim}`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BodyCheckSpec {
    /// 있으면 JSON 경로, 없으면 본문 전체 글자.
    pub path: Option<String>,
    pub op: CheckOp,
    pub value: Option<CheckValue>,
    pub ignore_case: bool,
    pub trim: bool,
}

const SPEC_FIELDS: &[&str] = &["path", "op", "value", "ignore_case", "trim"];

impl Serialize for BodyCheckSpec {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(None)?;
        if let Some(p) = &self.path {
            map.serialize_entry("path", p)?;
        }
        map.serialize_entry("op", &self.op)?;
        if let Some(v) = &self.value {
            map.serialize_entry("value", v)?;
        }
        if self.ignore_case {
            map.serialize_entry("ignore_case", &true)?;
        }
        if self.trim {
            map.serialize_entry("trim", &true)?;
        }
        map.end()
    }
}

/// YAML 값 하나를 기대값 글자로. 글자는 그대로, 숫자는 크다/작다 비교일 때만 그 글자로,
/// 그 밖(숫자·불·`null`·맵·태그)은 따옴표 규칙 글로 거부한다.
fn value_text<E: de::Error>(v: serde_yaml::Value, numeric_op: bool) -> Result<String, E> {
    match v {
        serde_yaml::Value::String(s) => Ok(s),
        serde_yaml::Value::Number(n) if numeric_op => Ok(n.to_string()),
        _ => Err(E::custom(QUOTE_VALUE_HINT)),
    }
}

impl<'de> Deserialize<'de> for BodyCheckSpec {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct SpecVisitor;
        impl<'de> Visitor<'de> for SpecVisitor {
            type Value = BodyCheckSpec;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a body check map {path, op, value, ignore_case, trim}")
            }
            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<BodyCheckSpec, M::Error> {
                let mut path: Option<serde_yaml::Value> = None;
                let mut op: Option<CheckOp> = None;
                let mut value: Option<serde_yaml::Value> = None;
                let mut ignore_case: Option<bool> = None;
                let mut trim: Option<bool> = None;
                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "path" if path.is_none() => path = Some(map.next_value()?),
                        "op" if op.is_none() => op = Some(map.next_value()?),
                        "value" if value.is_none() => value = Some(map.next_value()?),
                        "ignore_case" if ignore_case.is_none() => {
                            ignore_case = Some(map.next_value()?)
                        }
                        "trim" if trim.is_none() => trim = Some(map.next_value()?),
                        "path" => return Err(de::Error::duplicate_field("path")),
                        "op" => return Err(de::Error::duplicate_field("op")),
                        "value" => return Err(de::Error::duplicate_field("value")),
                        "ignore_case" => return Err(de::Error::duplicate_field("ignore_case")),
                        "trim" => return Err(de::Error::duplicate_field("trim")),
                        other => return Err(de::Error::unknown_field(other, SPEC_FIELDS)),
                    }
                }
                let op = op.ok_or_else(|| de::Error::missing_field("op"))?;
                let path = match path {
                    None => None,
                    Some(serde_yaml::Value::String(p)) => Some(p),
                    Some(_) => return Err(de::Error::custom("path: JSON 경로는 글자여야 합니다")),
                };
                // `value:`(빈 값)은 YAML `null` — 키가 있으면 모양을 본다(없음과 다르다).
                let numeric = op.value_kind() == ValueKind::Number;
                let value = match value {
                    None => None,
                    Some(serde_yaml::Value::Sequence(items)) => Some(CheckValue::List(
                        items
                            .into_iter()
                            .map(|v| value_text::<M::Error>(v, numeric))
                            .collect::<Result<_, _>>()?,
                    )),
                    Some(v) => Some(CheckValue::One(value_text::<M::Error>(v, numeric)?)),
                };
                Ok(BodyCheckSpec {
                    path,
                    op,
                    value,
                    ignore_case: ignore_case.unwrap_or(false),
                    trim: trim.unwrap_or(false),
                })
            }
        }
        d.deserialize_map(SpecVisitor)
    }
}

/// 준비한 기대값 하나.
#[derive(Debug)]
#[cfg_attr(not(test), allow(dead_code))] // 판정기(`judge_body`)가 읽는다 — body-check A1 Task 3
pub(crate) enum Expected {
    /// 변수 없는 글자: 적힌 글자, 옵션대로 정규화한 글자(`trim` → 앞뒤 공백 제거,
    /// `ignore_case` → `to_lowercase`), 유한한 숫자로 읽히면 그 수.
    Static {
        raw: String,
        norm: String,
        num: Option<f64>,
    },
    /// `{{var}}`·`${ENV}`가 든 글자 — 요청마다 너그럽게 렌더한다.
    Template(String),
}

/// 한 번 준비한 검사 줄.
#[derive(Debug)]
#[cfg_attr(not(test), allow(dead_code))] // 판정기(`judge_body`)가 읽는다 — body-check A1 Task 3
pub(crate) struct Prepared {
    /// 컴파일한 JSON 경로. `None` = 본문 전체.
    pub(crate) path: Option<serde_json_path::JsonPath>,
    /// 기대값(글자 하나면 1개, 목록이면 원소마다). 값 없는 op·정규식은 비어 있다.
    pub(crate) expected: Vec<Expected>,
    /// `matches`·`not_matches`의 정규식.
    pub(crate) regex: Option<regex::Regex>,
    /// 크다/작다 비교의 기대 숫자(변수 없을 때).
    pub(crate) order_num: Option<f64>,
}

/// 본문 검사 줄. `PartialEq`·`Eq`·`Serialize`·`Debug`는 적힌 것(`spec`)만 본다.
/// `Clone`은 준비 칸(`Arc`)을 나눠 쓴다 — 복제본도 한 번 준비한 것을 그대로 본다.
#[derive(Clone)]
pub struct BodyCheck {
    spec: BodyCheckSpec,
    prepared: Arc<OnceLock<Result<Prepared, String>>>,
}

impl BodyCheck {
    pub fn new(spec: BodyCheckSpec) -> Self {
        Self {
            spec,
            prepared: Arc::new(OnceLock::new()),
        }
    }

    pub fn spec(&self) -> &BodyCheckSpec {
        &self.spec
    }

    /// 준비한 것. 아직 없으면 그 자리에서 준비한다. `Err`는 사유 글(스텝·줄 번호 없음) —
    /// 검사를 거치지 않은 줄일 수 있으므로 판정기는 이 줄을 늘 실패로 센다.
    pub(crate) fn prepared(&self) -> Result<&Prepared, &str> {
        self.prepared
            .get_or_init(|| prepare(&self.spec))
            .as_ref()
            .map_err(String::as_str)
    }
}

impl PartialEq for BodyCheck {
    fn eq(&self, other: &Self) -> bool {
        self.spec == other.spec
    }
}

impl Eq for BodyCheck {}

impl fmt::Debug for BodyCheck {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("BodyCheck").field(&self.spec).finish()
    }
}

impl Serialize for BodyCheck {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.spec.serialize(s)
    }
}

impl<'de> Deserialize<'de> for BodyCheck {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        BodyCheckSpec::deserialize(d).map(BodyCheck::new)
    }
}

/// `1000` → `1,000`.
fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// 주제 조사: 받침 있는 한글로 끝나면 「은」, 아니면 「는」.
fn topic_particle(word: &str) -> &'static str {
    match word.chars().last() {
        Some(c @ '\u{AC00}'..='\u{D7A3}') if (c as u32 - 0xAC00) % 28 != 0 => "은",
        _ => "는",
    }
}

fn has_template(s: &str) -> bool {
    s.contains("{{") || s.contains("${")
}

fn finite(s: &str) -> Option<f64> {
    s.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

fn normalize(s: &str, spec: &BodyCheckSpec) -> String {
    let s = if spec.trim { s.trim() } else { s };
    if spec.ignore_case {
        s.to_lowercase()
    } else {
        s.to_string()
    }
}

fn expected_of(s: &str, spec: &BodyCheckSpec) -> Expected {
    if has_template(s) {
        Expected::Template(s.to_string())
    } else {
        Expected::Static {
            raw: s.to_string(),
            norm: normalize(s, spec),
            num: finite(s),
        }
    }
}

fn value_len_ok(s: &str) -> Result<(), String> {
    if s.chars().count() > MAX_CHECK_VALUE_CHARS {
        return Err(format!(
            "값은 {}자까지입니다",
            grouped(MAX_CHECK_VALUE_CHARS)
        ));
    }
    Ok(())
}

/// 검사 줄 하나를 검사하고 준비한다. `Err` = 사유 글(R9).
fn prepare(spec: &BodyCheckSpec) -> Result<Prepared, String> {
    let op = spec.op;
    if spec.path.is_none() && !op.allows_body_text() {
        return Err(format!(
            "「{}」{} 본문 전체에 쓸 수 없습니다 — JSON 경로를 적으세요",
            op.label(),
            topic_particle(op.label())
        ));
    }
    let path = match &spec.path {
        None => None,
        Some(p) => {
            let n = p.chars().count();
            if n == 0 || n > MAX_CHECK_PATH_CHARS {
                return Err(format!("JSON 경로는 1–{MAX_CHECK_PATH_CHARS}자여야 합니다"));
            }
            let parsed = serde_json_path::JsonPath::parse(p)
                .map_err(|_| "JSON 경로를 읽을 수 없습니다".to_string())?;
            if !crate::extract::jsonpath_is_simple(p) {
                return Err(
                    "이 JSON 경로 문법은 쓸 수 없습니다(필터·여러 선택·`..` 두 번 이상)"
                        .to_string(),
                );
            }
            Some(parsed)
        }
    };
    let kind = op.value_kind();
    match (kind, &spec.value) {
        (ValueKind::None, Some(_)) => return Err("이 비교에는 값을 적지 않습니다".to_string()),
        (ValueKind::None, None) => {}
        (_, None) => return Err("값이 필요합니다".to_string()),
        (ValueKind::List, Some(CheckValue::One(_))) => return Err(SHAPE_REASON.to_string()),
        (_, Some(CheckValue::List(_))) if kind != ValueKind::List => {
            return Err(SHAPE_REASON.to_string());
        }
        (_, Some(_)) => {}
    }
    if spec.ignore_case && !op.allows_ignore_case() {
        return Err("이 비교에는 「대소문자 무시」를 쓸 수 없습니다".to_string());
    }
    if spec.trim && !op.allows_trim() {
        return Err("이 비교에는 「앞뒤 공백 무시」를 쓸 수 없습니다".to_string());
    }
    let mut prepared = Prepared {
        path,
        expected: Vec::new(),
        regex: None,
        order_num: None,
    };
    match (kind, &spec.value) {
        (ValueKind::List, Some(CheckValue::List(items))) => {
            if items.is_empty() || items.len() > MAX_ONE_OF_ITEMS {
                return Err(format!("목록은 1–{MAX_ONE_OF_ITEMS}개여야 합니다"));
            }
            for item in items {
                value_len_ok(item)?;
            }
            prepared.expected = items.iter().map(|s| expected_of(s, spec)).collect();
        }
        (ValueKind::Regex, Some(CheckValue::One(re))) => {
            if re.chars().count() > MAX_REGEX_CHARS {
                return Err(format!("정규식은 {}자까지입니다", grouped(MAX_REGEX_CHARS)));
            }
            let compiled = regex::RegexBuilder::new(re)
                .size_limit(REGEX_SIZE_LIMIT)
                .case_insensitive(spec.ignore_case)
                .build()
                .map_err(|e| {
                    // 첫 줄 `regex parse error:`는 정보가 없다 — 마지막 비지 않은 줄(사유)만.
                    let text = e.to_string();
                    let last = text
                        .lines()
                        .rfind(|l| !l.trim().is_empty())
                        .map(str::trim)
                        .unwrap_or_default()
                        .to_string();
                    format!("정규식을 읽을 수 없습니다: {last}")
                })?;
            prepared.regex = Some(compiled);
        }
        (ValueKind::NonEmpty, Some(CheckValue::One(v))) => {
            value_len_ok(v)?;
            if v.is_empty() {
                return Err("「포함」·「포함하지 않음」의 값은 비울 수 없습니다".to_string());
            }
            prepared.expected = vec![expected_of(v, spec)];
        }
        (ValueKind::Number, Some(CheckValue::One(v))) => {
            value_len_ok(v)?;
            if !has_template(v) {
                let Some(n) = finite(v) else {
                    return Err("크다·작다 비교의 값은 숫자여야 합니다".to_string());
                };
                prepared.order_num = Some(n);
            }
            prepared.expected = vec![expected_of(v, spec)];
        }
        (ValueKind::One, Some(CheckValue::One(v))) => {
            value_len_ok(v)?;
            prepared.expected = vec![expected_of(v, spec)];
        }
        _ => {}
    }
    Ok(prepared)
}

const SHAPE_REASON: &str = "목록 중 하나·목록에 없음은 목록으로, 나머지는 글자 하나로 적습니다";

fn invalid_line(step: &HttpStep, n: usize, reason: &str) -> EngineError {
    EngineError::BodyCheckInvalid(format!(
        "본문 검사 오류 — 스텝 「{}」({}) {n}번째 줄: {reason}",
        step.name, step.id
    ))
}

fn prepare_http(step: &HttpStep) -> Result<(), EngineError> {
    for (i, check) in step.body_checks().enumerate() {
        let n = i + 1;
        if n > MAX_BODY_CHECKS_PER_STEP {
            return Err(invalid_line(
                step,
                n,
                &format!("본문 검사는 스텝마다 {MAX_BODY_CHECKS_PER_STEP}줄까지입니다"),
            ));
        }
        check
            .prepared()
            .map_err(|reason| invalid_line(step, n, reason))?;
    }
    Ok(())
}

/// 모든 http 스텝(loop·if·parallel 안 포함)의 본문 검사 줄을 검사하고 준비한다.
/// 첫 오류를 스텝 이름·id·줄 번호(그 스텝 본문 줄 중 1부터)와 함께 돌려준다.
/// 준비 스텝은 호출자가 `Scenario::setup_steps()`로 따로 넘긴다.
pub fn prepare_steps(steps: &[Step]) -> Result<(), EngineError> {
    for step in steps {
        match step {
            Step::Http(h) => prepare_http(h)?,
            Step::Loop(l) => prepare_steps(&l.do_)?,
            Step::If(i) => {
                prepare_steps(&i.then_)?;
                for e in &i.elif {
                    prepare_steps(&e.then_)?;
                }
                prepare_steps(&i.else_)?;
            }
            Step::Parallel(p) => {
                for b in &p.branches {
                    prepare_steps(&b.steps)?;
                }
            }
        }
    }
    Ok(())
}

/// 스텝 목록(loop·if·parallel 안 포함)에 본문 검사 줄이 하나라도 있는가.
/// 준비 스텝은 호출자가 `Scenario::setup_steps()`로 따로 넘긴다.
pub fn steps_have_body_checks(steps: &[Step]) -> bool {
    steps.iter().any(|step| match step {
        Step::Http(h) => h.body_checks().next().is_some(),
        Step::Loop(l) => steps_have_body_checks(&l.do_),
        Step::If(i) => {
            steps_have_body_checks(&i.then_)
                || i.elif.iter().any(|e| steps_have_body_checks(&e.then_))
                || steps_have_body_checks(&i.else_)
        }
        Step::Parallel(p) => p.branches.iter().any(|b| steps_have_body_checks(&b.steps)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::EngineError;
    use crate::scenario::Scenario;

    const STEP_ID: &str = "01HX0000000000000000000001";
    const STEP_NAME: &str = "주문";

    fn scenario(asserts: &[String]) -> String {
        let mut y = format!(
            "version: 1\nname: t\nsteps:\n  - id: \"{STEP_ID}\"\n    name: {STEP_NAME}\n    type: http\n    request:\n      method: GET\n      url: \"http://127.0.0.1/\"\n    assert:\n      - status: 200\n"
        );
        for a in asserts {
            y.push_str("      - body: ");
            y.push_str(a);
            y.push('\n');
        }
        y
    }

    fn invalid(asserts: &[String]) -> String {
        match Scenario::from_yaml(&scenario(asserts)) {
            Err(EngineError::BodyCheckInvalid(m)) => m,
            Err(other) => panic!("BodyCheckInvalid여야 한다: {other}"),
            Ok(_) => panic!("거부되어야 한다: {asserts:?}"),
        }
    }

    fn full(n: usize, reason: &str) -> String {
        format!("본문 검사 오류 — 스텝 「{STEP_NAME}」({STEP_ID}) {n}번째 줄: {reason}")
    }

    /// 앞에 맞는 줄을 하나 두어 「2번째 줄」이 나오는지도 본다.
    fn second_line(bad: &str) -> String {
        invalid(&[r#"{path: $.ok, op: exists}"#.to_string(), bad.to_string()])
    }

    fn quoted(s: &str) -> String {
        format!("{s:?}")
    }

    #[test]
    fn validation_table() {
        let a1001 = "a".repeat(1001);
        let path501 = format!("$.{}", "a".repeat(499));
        let list65 = format!(
            "[{}]",
            (0..65)
                .map(|i| format!("\"{i}\""))
                .collect::<Vec<_>>()
                .join(", ")
        );
        // 일부러 깨진 정규식 — 글자 그대로 넘기면 clippy `invalid_regex`가 막는다.
        let broken = String::from("(");
        let regex_err = regex::Regex::new(&broken).unwrap_err().to_string();
        let regex_last = regex_err
            .lines()
            .rfind(|l| !l.trim().is_empty())
            .unwrap()
            .trim()
            .to_string();
        let rows: Vec<(String, String)> = vec![
            (
                r#"{op: eq, value: "a"}"#.into(),
                "「같음」은 본문 전체에 쓸 수 없습니다 — JSON 경로를 적으세요".into(),
            ),
            (
                r#"{op: one_of, value: ["a"]}"#.into(),
                "「목록 중 하나」는 본문 전체에 쓸 수 없습니다 — JSON 경로를 적으세요".into(),
            ),
            (
                r#"{path: $.a, op: exists, value: "x"}"#.into(),
                "이 비교에는 값을 적지 않습니다".into(),
            ),
            (r#"{path: $.a, op: eq}"#.into(), "값이 필요합니다".into()),
            (
                r#"{path: $.a, op: one_of, value: "x"}"#.into(),
                "목록 중 하나·목록에 없음은 목록으로, 나머지는 글자 하나로 적습니다".into(),
            ),
            (
                r#"{path: $.a, op: eq, value: ["x"]}"#.into(),
                "목록 중 하나·목록에 없음은 목록으로, 나머지는 글자 하나로 적습니다".into(),
            ),
            (
                r#"{path: $.a, op: exists, ignore_case: true}"#.into(),
                "이 비교에는 「대소문자 무시」를 쓸 수 없습니다".into(),
            ),
            (
                r#"{path: $.a, op: gt, value: "1", trim: true}"#.into(),
                "이 비교에는 「앞뒤 공백 무시」를 쓸 수 없습니다".into(),
            ),
            (
                r#"{path: "", op: exists}"#.into(),
                "JSON 경로는 1–500자여야 합니다".into(),
            ),
            (
                format!("{{path: {}, op: exists}}", quoted(&path501)),
                "JSON 경로는 1–500자여야 합니다".into(),
            ),
            (
                r#"{path: "$[", op: exists}"#.into(),
                "JSON 경로를 읽을 수 없습니다".into(),
            ),
            (
                format!(
                    "{{path: {}, op: eq, value: {}}}",
                    quoted("$.a"),
                    quoted(&a1001)
                ),
                "값은 1,000자까지입니다".into(),
            ),
            (
                format!(
                    "{{path: $.a, op: eq, value: {}}}",
                    quoted(&"가".repeat(1001))
                ),
                "값은 1,000자까지입니다".into(),
            ),
            (
                format!(
                    "{{path: $.a, op: one_of, value: [\"x\", {}]}}",
                    quoted(&a1001)
                ),
                "값은 1,000자까지입니다".into(),
            ),
            (
                r#"{path: $.a, op: one_of, value: []}"#.into(),
                "목록은 1–64개여야 합니다".into(),
            ),
            (
                format!("{{path: $.a, op: not_one_of, value: {list65}}}"),
                "목록은 1–64개여야 합니다".into(),
            ),
            (
                r#"{op: contains, value: ""}"#.into(),
                "「포함」·「포함하지 않음」의 값은 비울 수 없습니다".into(),
            ),
            (
                r#"{path: $.a, op: not_contains, value: ""}"#.into(),
                "「포함」·「포함하지 않음」의 값은 비울 수 없습니다".into(),
            ),
            (
                r#"{op: matches, value: "("}"#.into(),
                format!("정규식을 읽을 수 없습니다: {regex_last}"),
            ),
            (
                format!("{{op: not_matches, value: {}}}", quoted(&a1001)),
                "정규식은 1,000자까지입니다".into(),
            ),
            (
                r#"{path: $.n, op: gt, value: "abc"}"#.into(),
                "크다·작다 비교의 값은 숫자여야 합니다".into(),
            ),
            (
                r#"{path: $.n, op: lte, value: ".inf"}"#.into(),
                "크다·작다 비교의 값은 숫자여야 합니다".into(),
            ),
        ];
        for (line, reason) in rows {
            assert_eq!(second_line(&line), full(2, &reason), "{line}");
        }
        for p in ["$..a..b", "$[?@.a]", "$[0,1]"] {
            assert_eq!(
                second_line(&format!("{{path: {}, op: exists}}", quoted(p))),
                full(
                    2,
                    "이 JSON 경로 문법은 쓸 수 없습니다(필터·여러 선택·`..` 두 번 이상)"
                ),
                "{p}"
            );
        }
    }

    #[test]
    fn regex_error_reason_is_one_informative_line() {
        let m = second_line(r#"{op: matches, value: "("}"#);
        assert!(!m.contains('\n'), "{m}");
        assert!(!m.contains("regex parse error"), "{m}");
    }

    #[test]
    fn valid_lines_pass() {
        let ok = [
            r#"{path: $.n, op: gt, value: "{{n}}"}"#,
            r#"{path: $.n, op: gte, value: "${LIMIT}"}"#,
            r#"{path: $.n, op: lt, value: 5}"#,
            r#"{path: $.n, op: lte, value: "-1.5e3"}"#,
            r#"{path: $..a, op: not_exists}"#,
            r#"{path: $.a, op: eq, value: ""}"#,
            r#"{path: $.a, op: ne, value: "x", ignore_case: true, trim: true}"#,
            r#"{op: not_empty}"#,
            r#"{op: empty}"#,
            r#"{path: $.a, op: empty}"#,
            r#"{op: contains, value: "Exception", ignore_case: true, trim: true}"#,
            r#"{op: matches, value: "^ok$", ignore_case: true}"#,
        ];
        let mut lines: Vec<String> = ok.iter().map(|s| s.to_string()).collect();
        lines.push(format!(
            "{{path: $.a, op: eq, value: {}}}",
            quoted(&"가".repeat(1000))
        ));
        lines.push(format!(
            "{{path: {}, op: exists}}",
            quoted(&format!("$.{}", "a".repeat(498)))
        ));
        lines.push(format!(
            "{{path: $.a, op: one_of, value: [{}]}}",
            (0..64)
                .map(|i| format!("\"{i}\""))
                .collect::<Vec<_>>()
                .join(", ")
        ));
        lines.push(format!(
            "{{op: matches, value: {}}}",
            quoted(&"a".repeat(1000))
        ));
        // 32줄 = 상한 안
        while lines.len() < limits::MAX_BODY_CHECKS_PER_STEP {
            lines.push(r#"{path: $.ok, op: exists}"#.to_string());
        }
        assert_eq!(lines.len(), limits::MAX_BODY_CHECKS_PER_STEP);
        Scenario::from_yaml(&scenario(&lines)).expect("모두 맞는 줄");
    }

    #[test]
    fn too_many_lines_per_step() {
        let lines: Vec<String> = (0..limits::MAX_BODY_CHECKS_PER_STEP + 1)
            .map(|_| r#"{path: $.ok, op: exists}"#.to_string())
            .collect();
        assert_eq!(
            invalid(&lines),
            full(33, "본문 검사는 스텝마다 32줄까지입니다")
        );
    }

    fn http(id: &str, name: &str, bad: bool) -> String {
        let line = if bad {
            r#"{op: eq, value: "x"}"#
        } else {
            r#"{op: not_empty}"#
        };
        format!(
            "- id: \"{id}\"\n  name: {name}\n  type: http\n  request:\n    method: GET\n    url: \"http://127.0.0.1/\"\n  assert:\n    - body: {line}\n"
        )
    }

    fn indent(s: &str, n: usize) -> String {
        let pad = " ".repeat(n);
        s.lines().map(|l| format!("{pad}{l}\n")).collect()
    }

    #[test]
    fn nested_steps_are_walked() {
        const BAD: &str = "01HX00000000000000000000B1";
        const OK: &str = "01HX00000000000000000000A1";
        let wrap = |place: &str| -> String {
            let bad = http(BAD, "안쪽", true);
            let ok = http(OK, "바깥", false);
            match place {
                "setup" => format!(
                    "version: 1\nname: t\nsetup:\n  steps:\n{}steps:\n{}",
                    indent(&bad, 4),
                    indent(&ok, 2)
                ),
                "loop" => format!(
                    "version: 1\nname: t\nsteps:\n  - id: \"01HX00000000000000000000C1\"\n    name: 반복\n    type: loop\n    repeat: 2\n    do:\n{}",
                    indent(&bad, 6)
                ),
                "then" | "elif" | "else" => {
                    let arm = |which: &str| {
                        if which == place {
                            indent(&bad, 6)
                        } else {
                            indent(&ok, 6)
                        }
                    };
                    format!(
                        "version: 1\nname: t\nsteps:\n  - id: \"01HX00000000000000000000C1\"\n    name: 갈래\n    type: if\n    cond: {{left: \"a\", op: eq, right: \"a\"}}\n    then:\n{}    elif:\n      - cond: {{left: \"a\", op: eq, right: \"b\"}}\n        then:\n{}    else:\n{}",
                        arm("then"),
                        indent(&arm("elif"), 4),
                        arm("else")
                    )
                }
                "parallel" => format!(
                    "version: 1\nname: t\nsteps:\n  - id: \"01HX00000000000000000000C1\"\n    name: 동시\n    type: parallel\n    branches:\n      - name: a\n        steps:\n{}      - name: b\n        steps:\n{}",
                    indent(&ok, 10),
                    indent(&bad, 10)
                ),
                _ => unreachable!(),
            }
        };
        let want = format!(
            "본문 검사 오류 — 스텝 「안쪽」({BAD}) 1번째 줄: 「같음」은 본문 전체에 쓸 수 없습니다 — JSON 경로를 적으세요"
        );
        for place in ["setup", "loop", "then", "elif", "else", "parallel"] {
            let y = wrap(place);
            match Scenario::from_yaml(&y) {
                Err(EngineError::BodyCheckInvalid(m)) => assert_eq!(m, want, "{place}"),
                Err(other) => panic!("{place}: {other}\n{y}"),
                Ok(_) => panic!("{place}: 거부되어야 한다\n{y}"),
            }
        }
    }

    #[test]
    fn lazy_prepare_failure_always_fails() {
        let bad = BodyCheck::new(BodyCheckSpec {
            path: None,
            op: CheckOp::Eq,
            value: Some(CheckValue::One("x".into())),
            ignore_case: false,
            trim: false,
        });
        assert!(bad.prepared().is_err());
        let copy = bad.clone();
        assert!(bad.prepared().is_err(), "두 번째에도 실패");
        assert!(copy.prepared().is_err(), "복제본도 실패");
    }

    #[test]
    fn lazy_prepare_success_without_sweep() {
        let ok = BodyCheck::new(BodyCheckSpec {
            path: Some("$.a".into()),
            op: CheckOp::Eq,
            value: Some(CheckValue::One("x".into())),
            ignore_case: false,
            trim: false,
        });
        let p = ok.prepared().expect("준비");
        assert!(p.path.is_some());
    }

    fn prepared_of(line: &str) -> BodyCheck {
        let sc = Scenario::from_yaml(&scenario(&[line.to_string()])).expect("맞는 줄");
        let crate::scenario::Step::Http(h) = &sc.steps[0] else {
            panic!("http")
        };
        h.body_checks().next().expect("본문 줄").clone()
    }

    #[test]
    fn prepared_holds_normalized_values() {
        let c = prepared_of(
            r#"{path: $.a, op: one_of, value: [" AbC ", "{{x}}", "${E}", " 12 "], ignore_case: true, trim: true}"#,
        );
        let p = c.prepared().unwrap();
        assert_eq!(p.expected.len(), 4);
        match &p.expected[0] {
            Expected::Static { raw, norm, num } => {
                assert_eq!(raw, " AbC ");
                assert_eq!(norm, "abc");
                assert_eq!(*num, None);
            }
            Expected::Template(_) => panic!("글자"),
        }
        assert!(matches!(&p.expected[1], Expected::Template(t) if t == "{{x}}"));
        assert!(matches!(&p.expected[2], Expected::Template(t) if t == "${E}"));
        assert!(
            matches!(&p.expected[3], Expected::Static { num: Some(n), norm, .. } if *n == 12.0 && norm == "12")
        );
        assert!(p.regex.is_none());
        assert_eq!(p.order_num, None);

        // 옵션이 없으면 그대로
        let c = prepared_of(r#"{path: $.a, op: eq, value: " AbC "}"#);
        assert!(
            matches!(&c.prepared().unwrap().expected[0], Expected::Static { norm, .. } if norm == " AbC ")
        );

        // 정규식: ignore_case가 정규식 엔진 대소문자 무시
        let c = prepared_of(r#"{op: matches, value: "^ok$", ignore_case: true}"#);
        let p = c.prepared().unwrap();
        assert!(p.regex.as_ref().unwrap().is_match("OK"));
        assert!(p.expected.is_empty());
        assert!(p.path.is_none());

        // 크다/작다: 변수 없으면 숫자를 미리 읽는다
        let c = prepared_of(r#"{path: $.n, op: gt, value: " 5 "}"#);
        assert_eq!(c.prepared().unwrap().order_num, Some(5.0));
        let c = prepared_of(r#"{path: $.n, op: gt, value: "{{n}}"}"#);
        let p = c.prepared().unwrap();
        assert_eq!(p.order_num, None);
        assert!(matches!(&p.expected[0], Expected::Template(_)));
    }

    #[test]
    fn sweep_fills_shared_cell() {
        // from_yaml이 준비해 둔 칸을 복제본도 같이 본다(요청마다 다시 준비하지 않음).
        let c = prepared_of(r#"{path: $.a, op: eq, value: "x"}"#);
        assert!(c.prepared.get().is_some(), "훑기가 이미 채웠다");
    }

    #[test]
    fn op_rule_table_matches_r1() {
        use CheckOp::*;
        // (op, 본문 전체, 값 모양, 대소문자 무시, 앞뒤 공백 무시)
        let table = [
            (Exists, false, ValueKind::None, false, false),
            (NotExists, false, ValueKind::None, false, false),
            (NotEmpty, true, ValueKind::None, false, false),
            (Empty, true, ValueKind::None, false, false),
            (Eq, false, ValueKind::One, true, true),
            (Ne, false, ValueKind::One, true, true),
            (Contains, true, ValueKind::NonEmpty, true, true),
            (NotContains, true, ValueKind::NonEmpty, true, true),
            (OneOf, false, ValueKind::List, true, true),
            (NotOneOf, false, ValueKind::List, true, true),
            (Matches, true, ValueKind::Regex, true, false),
            (NotMatches, true, ValueKind::Regex, true, false),
            (Gt, false, ValueKind::Number, false, false),
            (Gte, false, ValueKind::Number, false, false),
            (Lt, false, ValueKind::Number, false, false),
            (Lte, false, ValueKind::Number, false, false),
        ];
        for (op, body, kind, ic, trim) in table {
            assert_eq!(op.allows_body_text(), body, "{op:?}");
            assert_eq!(op.value_kind(), kind, "{op:?}");
            assert_eq!(op.allows_ignore_case(), ic, "{op:?}");
            assert_eq!(op.allows_trim(), trim, "{op:?}");
        }
    }

    #[test]
    fn steps_have_body_checks_walks_nested() {
        let plain =
            Scenario::from_yaml(include_str!("../../tests/fixtures/two_step.yaml")).unwrap();
        assert!(!steps_have_body_checks(&plain.steps));
        let y = format!(
            "version: 1\nname: t\nsteps:\n  - id: \"01HX00000000000000000000C1\"\n    name: 반복\n    type: loop\n    repeat: 2\n    do:\n{}",
            indent(&http("01HX00000000000000000000A1", "안", false), 6)
        );
        let nested = Scenario::from_yaml(&y).unwrap();
        assert!(steps_have_body_checks(&nested.steps));
        assert!(!steps_have_body_checks(nested.setup_steps()));
    }

    #[test]
    fn debug_and_eq_look_only_at_spec() {
        let spec = BodyCheckSpec {
            path: Some("$.a".into()),
            op: CheckOp::Eq,
            value: Some(CheckValue::One("x".into())),
            ignore_case: false,
            trim: false,
        };
        let a = BodyCheck::new(spec.clone());
        let b = BodyCheck::new(spec.clone());
        a.prepared().unwrap();
        assert_eq!(a, b, "준비 여부와 관계없이 같다");
        assert_eq!(format!("{a:?}"), format!("{b:?}"));
        assert_eq!(a.spec(), &spec);
    }
}
