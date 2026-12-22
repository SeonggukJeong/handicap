//! 응답 본문 검사의 공용 판정기 모음 (ADR-0071). 부하 run의 `assert` 본문 줄과 운영 모니터 칸 조건이 같이 쓴다.
//!
//! 본문 검사 줄 하나는 「적힌 것」(`BodyCheckSpec`)과 「준비된 것」(`Prepared`: 컴파일한 경로·정규식,
//! 정규화한 기대값, 미리 읽은 숫자)을 함께 든다. 준비는 `Scenario::from_yaml`이 읽은 뒤 한 번 훑어
//! (`prepare_scenario_steps`) 채우고, 그 길을 거치지 않은 줄은 처음 쓸 때 채운다(`BodyCheck::prepared`).

pub mod cmp;
pub mod limits;
pub mod number;

use std::borrow::Cow;
use std::cell::OnceCell;
use std::fmt;
use std::sync::{Arc, OnceLock};

use serde::de::{self, MapAccess, Visitor};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use crate::charset::{self, Choice, ResponseCharset};
use crate::error::EngineError;
use crate::extract::ParsedBody;
use crate::scenario::{HttpStep, Step};
use crate::template::{TemplateContext, render_collecting, render_lenient};
use cmp::{
    BodyJson, CmpOpts, Got, contains_passes, eq_passes, got_from_json, got_from_json_ref,
    json_is_empty, normalize, order_passes, parse_finite,
};
use limits::{
    MAX_BODY_CHECKS_PER_STEP, MAX_CHECK_PATH_CHARS, MAX_CHECK_VALUE_CHARS, MAX_ONE_OF_ITEMS,
    MAX_REGEX_CHARS, MAX_REGEX_LINES_PER_SCENARIO, MAX_SHOWN_ACTUAL_CHARS, REGEX_SIZE_LIMIT,
};

/// 따옴표 규칙 거부 글(R1). 따옴표 없는 `1`·`1.5`·`true`·`null`은 serde_yaml 0.9·UI `yaml` 2.x 모두
/// 글자가 아닌 값으로 읽어 기대한 글자와 맞지 않는다(모든 요청 실패) — 그래서 거부한다. 앞자리 0인
/// `0001`은 UI `yaml`만 숫자 1로 읽는다(serde_yaml 0.9는 글자 "0001").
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
pub(crate) enum Expected {
    /// 변수 없는 글자: 적힌 글자, 옵션대로 정규화한 글자(`cmp::normalize` — `trim` → 앞뒤 공백 제거,
    /// `ignore_case` → `to_lowercase`), 유한한 숫자로 읽히면 그 수(`cmp::parse_finite`).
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

fn opts_of(spec: &BodyCheckSpec) -> CmpOpts {
    CmpOpts {
        ignore_case: spec.ignore_case,
        trim: spec.trim,
    }
}

fn expected_of(s: &str, spec: &BodyCheckSpec) -> Expected {
    if has_template(s) {
        Expected::Template(s.to_string())
    } else {
        Expected::Static {
            raw: s.to_string(),
            norm: normalize(s, opts_of(spec)).into_owned(),
            num: parse_finite(s),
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

/// 본문 검사·실패 응답 칸이 같이 쓰는 JSON 경로 검사·컴파일. `Err` = 사유 글.
pub(crate) fn compile_check_path(p: &str) -> Result<serde_json_path::JsonPath, String> {
    let n = p.chars().count();
    if n == 0 || n > MAX_CHECK_PATH_CHARS {
        return Err(format!("JSON 경로는 1–{MAX_CHECK_PATH_CHARS}자여야 합니다"));
    }
    // 허용 문법(글자 한 번 훑기)을 먼저 본다 — serde_json_path 파서는 중첩 필터에 겹마다
    // 시간이 두 배로 들어(500자 안에서 몇 시간) 허용 문법 밖 경로는 파싱하지 않는다.
    if !crate::extract::jsonpath_is_simple(p) {
        return Err(
            "이 JSON 경로 문법은 쓸 수 없습니다(필터·여러 선택·`..` 두 번 이상)".to_string(),
        );
    }
    serde_json_path::JsonPath::parse(p).map_err(|_| "JSON 경로를 읽을 수 없습니다".to_string())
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
        Some(p) => Some(compile_check_path(p)?),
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
                let Some(n) = parse_finite(v) else {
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
    crate::failure_fields::prepare_http_fields(step)?;
    Ok(())
}

/// 스텝 목록(loop·if·parallel·흐름 안 포함)의 정규식 줄(`matches`·`not_matches`) 수.
fn regex_line_count(steps: &[Step]) -> usize {
    steps
        .iter()
        .map(|step| match step {
            Step::Http(h) => h
                .body_checks()
                .filter(|c| matches!(c.spec().op, CheckOp::Matches | CheckOp::NotMatches))
                .count(),
            Step::Loop(l) => regex_line_count(&l.do_),
            Step::If(i) => {
                regex_line_count(&i.then_)
                    + i.elif
                        .iter()
                        .map(|e| regex_line_count(&e.then_))
                        .sum::<usize>()
                    + regex_line_count(&i.else_)
            }
            Step::Parallel(p) => p.branches.iter().map(|b| regex_line_count(&b.steps)).sum(),
            Step::Mix(m) => m.flows.iter().map(|f| regex_line_count(&f.steps)).sum(),
        })
        .sum()
}

/// 시나리오 전체(준비 스텝과 본 스텝을 함께)의 정규식 줄 수 상한(R9). 정규식은 읽을 때 모두
/// 컴파일하므로 [`prepare_steps`]보다 먼저 — 넘으면 하나도 컴파일하지 않는다.
fn check_regex_line_budget(groups: &[&[Step]]) -> Result<(), EngineError> {
    let n: usize = groups.iter().map(|g| regex_line_count(g)).sum();
    if n > MAX_REGEX_LINES_PER_SCENARIO {
        return Err(EngineError::BodyCheckInvalid(format!(
            "본문 검사 오류 — 정규식 검사 줄은 시나리오 전체에서 {MAX_REGEX_LINES_PER_SCENARIO}개까지입니다(지금 {n}개)"
        )));
    }
    Ok(())
}

/// 본문 검사 줄을 읽는 자리(시나리오 `from_yaml`·스텝 템플릿 저장)의 단 하나의 입구(R9).
/// `groups` = 한 시나리오(또는 템플릿)를 이루는 스텝 목록들(준비 스텝·본 스텝). 시나리오 전체 정규식
/// 줄 상한을 **먼저** 보고(넘으면 아무것도 컴파일하지 않는다) 그다음 목록마다 검사·준비한다 —
/// 상한 없는 `prepare_steps`는 이 모듈 밖에서 부를 수 없다.
pub fn prepare_scenario_steps(groups: &[&[Step]]) -> Result<(), EngineError> {
    check_regex_line_budget(groups)?;
    for steps in groups {
        prepare_steps(steps)?;
    }
    Ok(())
}

/// 모든 http 스텝(loop·if·parallel·흐름 안 포함)의 본문 검사 줄을 검사하고 준비한다.
/// 첫 오류를 스텝 이름·id·줄 번호(그 스텝 본문 줄 중 1부터)와 함께 돌려준다.
/// 시나리오 전체 정규식 줄 상한은 보지 않으므로 [`prepare_scenario_steps`]로만 부른다.
fn prepare_steps(steps: &[Step]) -> Result<(), EngineError> {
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
            Step::Mix(m) => {
                for f in &m.flows {
                    prepare_steps(&f.steps)?;
                }
            }
        }
    }
    Ok(())
}

/// 스텝 목록(loop·if·parallel·흐름 안 포함)에 본문 검사 줄이 하나라도 있는가.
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
        Step::Mix(m) => m.flows.iter().any(|f| steps_have_body_checks(&f.steps)),
    })
}

/// 스텝 목록(loop·if·parallel·흐름 안 포함)에 응답 글자를 풀어 읽는 스텝 — 본문 검사 줄이나
/// `response_charset`이 있는 http 스텝 — 이 하나라도 있는가(옛 부하기 막기, A3).
/// 준비 스텝은 호출자가 `Scenario::setup_steps()`로 따로 넘긴다.
pub fn steps_need_charset(steps: &[Step]) -> bool {
    steps.iter().any(|step| match step {
        Step::Http(h) => h.body_checks().next().is_some() || h.response_charset.is_some(),
        Step::Loop(l) => steps_need_charset(&l.do_),
        Step::If(i) => {
            steps_need_charset(&i.then_)
                || i.elif.iter().any(|e| steps_need_charset(&e.then_))
                || steps_need_charset(&i.else_)
        }
        Step::Parallel(p) => p.branches.iter().any(|b| steps_need_charset(&b.steps)),
        Step::Mix(m) => m.flows.iter().any(|f| steps_need_charset(&f.steps)),
    })
}

/// 본문 검사 줄에서 요청마다 렌더하는 값(R1): 값 칸 글자(목록은 원소마다). 정규식(`matches` 계열)은
/// 변수를 쓰지 않으므로 비어 있다.
fn rendered_values(spec: &BodyCheckSpec) -> &[String] {
    if matches!(spec.op, CheckOp::Matches | CheckOp::NotMatches) {
        return &[];
    }
    match &spec.value {
        None => &[],
        Some(CheckValue::One(v)) => std::slice::from_ref(v),
        Some(CheckValue::List(items)) => items,
    }
}

/// 본문 검사 값을 `render_collecting`으로 미리 푼다 — trace([`CheckValues::Pre`])와 요청 단위 생성
/// 변수의 렌더 자리 계산(`executor::request_flow_refs`)이 같이 쓴다(렌더 자리 lockstep).
/// 줄마다 한 칸: 변수 든 값이 하나라도 있는 줄은 값 자리마다 푼 글자(자리 = `Prepared::expected`의
/// 자리 — `One`은 0, 목록은 원소 자리), 없는 줄은 빈 `Vec`(판정은 준비한 값을 쓴다).
/// 풀리지 않은 이름은 `unbound`에 더한다.
pub(crate) fn render_check_values<'s>(
    checks: impl Iterator<Item = &'s BodyCheck>,
    ctx: &TemplateContext<'_>,
    unbound: &mut Vec<String>,
) -> Vec<Vec<String>> {
    checks
        .map(|check| {
            let values = rendered_values(check.spec());
            if values.iter().any(|v| has_template(v)) {
                values
                    .iter()
                    .map(|v| render_collecting(v, ctx, unbound))
                    .collect()
            } else {
                Vec::new()
            }
        })
        .collect()
}

/// 본문 검사 줄의 변수 든 기대값을 푸는 길.
pub(crate) enum CheckValues<'a> {
    /// 요청마다 너그럽게 렌더한다(`render_lenient` — 풀리지 않은 토큰 = 빈 글자).
    Ctx(&'a TemplateContext<'a>),
    /// trace가 미리 푼 값: 바깥 자리 = 줄 자리(0부터), 안 자리 = 그 줄 `Prepared::expected`의 자리.
    /// `Expected::Template` 칸만 읽는다(변수 없는 칸은 준비한 값). 없는 칸은 빈 글자.
    /// 만드는 곳은 [`render_check_values`].
    Pre(&'a [Vec<String>]),
}

/// 처음 실패한 본문 검사 줄.
#[derive(Debug)]
pub(crate) struct CheckFailure {
    /// 그 스텝 본문 검사 줄의 1부터 센 자리.
    pub line: usize,
    /// trace 글의 설명 부분 `{대상} {규칙}`(R2) — `detail: true`일 때만. 온전한 글은 [`Self::trace_text`].
    pub detail: Option<String>,
}

impl CheckFailure {
    /// trace 행 `error`에 싣는 온전한 글 `body check #{line}: {detail}`(R2). 접두 `body check`는 모니터
    /// `classify`가 가르는 표지다. `detail: true`로 판정한 결과에 부른다.
    pub(crate) fn trace_text(&self) -> String {
        format!(
            "body check #{}: {}",
            self.line,
            self.detail.as_deref().unwrap_or_default()
        )
    }
}

/// 실패 이유 — 글은 `detail`일 때만 만든다(부하 경로는 할당 없음).
enum Why<'p, 'v> {
    /// 준비 실패(검사를 거치지 않은 줄) — 늘 실패(fail-closed).
    Invalid(&'p str),
    /// 경로 줄인데 본문이 JSON이 아님(`not_exists` 포함 — fail-closed).
    NotJson,
    /// 경로가 값을 찾지 못함.
    Missing,
    /// `not_exists`인데 값이 있음(받은 값의 글자는 `describe`에서만 만든다).
    Present(&'v Value),
    /// 경로 줄의 `empty`/`not_empty` 실패(받은 값의 글자는 `describe`에서만 만든다).
    Emptiness(&'v Value),
    /// 비교 실패. 경로 줄이면 받은 값, 본문 전체면 `None`(본문은 싣지 않는다).
    Failed(Option<Got<'v>>),
}

/// 응답 본문 글자를 어떻게 풀지(A3): 스텝의 `response_charset` + 응답 헤더(이름은 소문자).
#[derive(Clone, Copy)]
pub(crate) struct BodyText<'h> {
    explicit: Option<ResponseCharset>,
    headers: &'h [(String, String)],
}

impl<'h> BodyText<'h> {
    pub(crate) fn new(explicit: Option<ResponseCharset>, headers: &'h [(String, String)]) -> Self {
        BodyText { explicit, headers }
    }
}

/// 스텝의 본문 검사 줄을 적힌 순서로 판정해 처음 실패한 줄을 돌려준다(그 뒤 줄은 보지 않는다).
/// 본문 글자는 줄 사이에 한 번만 푼다(`how`로 고른 인코딩 — 자동·올바른 UTF-8이면 확인한 글자를 빌린다).
/// 본문 전체 줄은 그 푼 글자를 읽는다. 경로 줄은 지정이 `euc-kr`이 아니면 먼저 바이트에서
/// `parsed.shallow(body)`(처음 경로 줄에서 한 번 읽음)로 찾는다 — 같은 `parsed`를 추출
/// (`evaluate_*_seeded`)에 넘기면 JSON을 다시 읽지 않는다. 바이트로 못 읽었고 자동이면 인코딩을 골라
/// UTF-8이 아닐 때만, 지정 `euc-kr`이면 곧장, 푼 글자를 다시 읽는다 — 그 값은 판정 안에만 두고
/// `parsed`(추출에 넘기는 바이트 파싱 결과)에는 넣지 않는다.
pub(crate) fn judge_body<'s>(
    checks: impl Iterator<Item = &'s BodyCheck>,
    body: &[u8],
    parsed: &ParsedBody,
    how: BodyText<'_>,
    values: CheckValues<'_>,
    detail: bool,
) -> Option<CheckFailure> {
    #[cfg(test)]
    crate::extract::bump(&crate::extract::JUDGE_BODY_CALLS);
    let chosen: OnceCell<(Choice, Option<&str>)> = OnceCell::new();
    let text: OnceCell<Cow<'_, str>> = OnceCell::new();
    let json: OnceCell<Option<BodyJson<'_>>> = OnceCell::new();
    for (idx, check) in checks.enumerate() {
        let why = match check.prepared() {
            Err(reason) => Why::Invalid(reason),
            Ok(prep) => {
                let lookup = Lookup {
                    values: &values,
                    line: idx,
                };
                let cache = BodyCache {
                    chosen: &chosen,
                    text: &text,
                    json: &json,
                };
                match judge_line(check.spec(), prep, body, parsed, how, cache, &lookup) {
                    None => continue,
                    Some(why) => why,
                }
            }
        };
        let line = idx + 1;
        return Some(CheckFailure {
            line,
            detail: detail.then(|| describe(check.spec(), &why)),
        });
    }
    None
}

/// 줄 하나의 변수 든 기대값 찾기.
struct Lookup<'v> {
    values: &'v CheckValues<'v>,
    line: usize,
}

impl Lookup<'_> {
    fn rendered(&self, j: usize, template: &str) -> Cow<'_, str> {
        match self.values {
            CheckValues::Ctx(ctx) => Cow::Owned(render_lenient(template, ctx)),
            CheckValues::Pre(pre) => Cow::Borrowed(
                pre.get(self.line)
                    .and_then(|v| v.get(j))
                    .map_or("", String::as_str),
            ),
        }
    }

    fn eq(&self, j: usize, e: &Expected, got: &Got, opts: CmpOpts) -> bool {
        match e {
            Expected::Static { raw, norm, num } => eq_passes(got, raw, norm, *num, opts),
            Expected::Template(t) => {
                let r = self.rendered(j, t);
                eq_passes(got, &r, &normalize(&r, opts), parse_finite(&r), opts)
            }
        }
    }

    fn contains(&self, e: &Expected, hay: &str, opts: CmpOpts) -> bool {
        match e {
            Expected::Static { raw, norm, .. } => contains_passes(hay, raw, norm, opts),
            Expected::Template(t) => {
                let r = self.rendered(0, t);
                contains_passes(hay, &r, &normalize(&r, opts), opts)
            }
        }
    }
}

/// 줄 사이에 한 번만 구하는 것: 고른 인코딩(+ 확인한 UTF-8 글자) · 푼 글자 · 읽은 JSON.
#[derive(Clone, Copy)]
struct BodyCache<'j, 'b> {
    chosen: &'j OnceCell<(Choice, Option<&'b str>)>,
    text: &'j OnceCell<Cow<'b, str>>,
    json: &'j OnceCell<Option<BodyJson<'b>>>,
}

/// 본문 JSON을 어디서 읽나 — 본문 검사 경로 줄과 실패 응답 칸(`failure_json`)이 같이 쓴다.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum JsonFrom {
    /// 본문 바이트를 그대로 읽은 값.
    Bytes,
    /// 고른 인코딩으로 푼 글자를 읽는다.
    Decoded,
    NotJson,
}

/// 지정이 `euc-kr`이면 곧장 푼 글자. 아니면 바이트로 읽히면(`bytes_ok`) 그 값. 지정(`utf-8`)이
/// 있으면 JSON 아님. 자동이면 인코딩을 골라(`chosen_is_utf8`) UTF-8이면 바이트 파싱과 같은 답이라
/// 풀지 않고 JSON 아님, UTF-8이 아닐 때만 푼 글자.
fn json_from(
    explicit: Option<ResponseCharset>,
    bytes_ok: impl FnOnce() -> bool,
    chosen_is_utf8: impl FnOnce() -> bool,
) -> JsonFrom {
    if explicit == Some(ResponseCharset::EucKr) {
        return JsonFrom::Decoded;
    }
    if bytes_ok() {
        return JsonFrom::Bytes;
    }
    if explicit.is_some() || chosen_is_utf8() {
        return JsonFrom::NotJson;
    }
    JsonFrom::Decoded
}

/// 실패한 요청의 응답 본문 JSON(spec R2) — 본문 검사 경로 줄과 같은 규칙([`json_from`])으로 읽는다.
/// `seed`는 본문 검사가 이미 읽은 것(바이트로 읽은 JSON은 옮긴다 — 다시 읽지 않음), 없으면 새로 읽는다.
/// 푼 글자는 `BodyJson::parse`와 같은 얕은 값(`json_unwrap::parse_body_json`)이다.
pub(crate) fn failure_json(
    body: &[u8],
    seed: Option<ParsedBody>,
    how: BodyText<'_>,
) -> crate::failure_fields::FailureBody {
    use crate::failure_fields::FailureBody;
    let parsed = seed.unwrap_or_default();
    let chosen: OnceCell<(Choice, Option<&str>)> = OnceCell::new();
    let choose =
        || *chosen.get_or_init(|| charset::choose_checked(how.explicit, how.headers, body));
    let from = json_from(
        how.explicit,
        || parsed.shallow(body).is_some(),
        || choose().0.is_utf8(),
    );
    let value = match from {
        JsonFrom::Bytes => parsed.into_shallow(body),
        JsonFrom::Decoded => {
            let (choice, checked) = choose();
            crate::json_unwrap::parse_body_json(&charset::text_of(choice, checked, body))
        }
        JsonFrom::NotJson => None,
    };
    value.map_or(FailureBody::NotJson, FailureBody::Json)
}

/// 줄 하나. `None` = 통과. 받은 값은 빌려 읽는다 — 글자 값은 복사하지 않고, `empty`/`not_empty`는
/// 글자를 만들지 않고 판정한다(R6 「요청마다 복사 없음」).
fn judge_line<'p, 'b, 'j>(
    spec: &BodyCheckSpec,
    prep: &'p Prepared,
    body: &'b [u8],
    parsed: &'b ParsedBody,
    how: BodyText<'_>,
    cache: BodyCache<'j, 'b>,
    lookup: &Lookup<'_>,
) -> Option<Why<'p, 'j>> {
    let op = spec.op;
    let BodyCache { chosen, text, json } = cache;
    let chosen =
        move || *chosen.get_or_init(|| charset::choose_checked(how.explicit, how.headers, body));
    let decoded = move || {
        text.get_or_init(|| {
            let (choice, checked) = chosen();
            charset::text_of(choice, checked, body)
        })
    };
    match &prep.path {
        Some(path) => {
            let j = json.get_or_init(|| {
                match json_from(
                    how.explicit,
                    || parsed.shallow(body).is_some(),
                    || chosen().0.is_utf8(),
                ) {
                    // 방금 읽은 값(두 번째 `shallow`는 다시 읽지 않는다).
                    JsonFrom::Bytes => parsed.shallow(body).map(BodyJson::borrowed),
                    JsonFrom::Decoded => BodyJson::parse(decoded()),
                    JsonFrom::NotJson => None,
                }
            });
            let Some(j) = j else {
                return Some(Why::NotJson);
            };
            match (j.find(path), op) {
                (None, CheckOp::NotExists) => None,
                (None, _) => Some(Why::Missing),
                (Some(v), CheckOp::NotExists) => Some(Why::Present(v)),
                (Some(_), CheckOp::Exists) => None,
                (Some(v), CheckOp::Empty | CheckOp::NotEmpty) => {
                    (json_is_empty(v) != (op == CheckOp::Empty)).then_some(Why::Emptiness(v))
                }
                (Some(v), _) => {
                    let got = got_from_json_ref(v);
                    (!op_passes(spec, prep, &got, lookup)).then_some(Why::Failed(Some(got)))
                }
            }
        }
        None => {
            let t = decoded();
            let got = Got {
                text: Cow::Borrowed(t),
                num: None,
                empty_container: false,
            };
            (!op_passes(spec, prep, &got, lookup)).then_some(Why::Failed(None))
        }
    }
}

/// 값을 찾은 뒤의 비교(R1 표·R2). 준비가 기대한 칸이 비어 있으면 실패.
fn op_passes(spec: &BodyCheckSpec, prep: &Prepared, got: &Got, lookup: &Lookup<'_>) -> bool {
    let opts = opts_of(spec);
    let first = prep.expected.first();
    match spec.op {
        CheckOp::Exists => true,
        CheckOp::NotExists => false,
        // 경로 줄의 비어 있음은 `judge_line`이 `json_is_empty`로 판정한다 — 여기는 본문 전체 줄만.
        CheckOp::NotEmpty => {
            debug_assert!(
                prep.path.is_none(),
                "path-line not_empty must use json_is_empty"
            );
            !got.text.is_empty() && !got.empty_container
        }
        CheckOp::Empty => {
            debug_assert!(
                prep.path.is_none(),
                "path-line empty must use json_is_empty"
            );
            got.text.is_empty() || got.empty_container
        }
        CheckOp::Eq => first.is_some_and(|e| lookup.eq(0, e, got, opts)),
        CheckOp::Ne => first.is_some_and(|e| !lookup.eq(0, e, got, opts)),
        CheckOp::Contains => first.is_some_and(|e| lookup.contains(e, &got.text, opts)),
        CheckOp::NotContains => first.is_some_and(|e| !lookup.contains(e, &got.text, opts)),
        CheckOp::OneOf => {
            (prep.expected.iter().enumerate()).any(|(j, e)| lookup.eq(j, e, got, opts))
        }
        CheckOp::NotOneOf => {
            !prep.expected.is_empty()
                && !(prep.expected.iter().enumerate()).any(|(j, e)| lookup.eq(j, e, got, opts))
        }
        CheckOp::Matches => prep.regex.as_ref().is_some_and(|re| re.is_match(&got.text)),
        CheckOp::NotMatches => prep
            .regex
            .as_ref()
            .is_some_and(|re| !re.is_match(&got.text)),
        CheckOp::Gt | CheckOp::Gte | CheckOp::Lt | CheckOp::Lte => {
            let expected = prep.order_num.or_else(|| match first {
                Some(Expected::Template(t)) => parse_finite(&lookup.rendered(0, t)),
                _ => None,
            });
            expected.is_some_and(|n| order_passes(spec.op, &got.text, n))
        }
    }
}

/// 글 조각(이스케이프 단위)들을 이어 붙이되 `MAX_SHOWN_ACTUAL_CHARS` 코드포인트(`…` 포함)를 넘으면
/// 그 안에 드는 단위까지만 남기고 `…` — 단위 하나(`\u{1b}` 같은 이스케이프)를 가르지 않는다.
/// 모니터 `check.rs` `shown`과 같은 관례(값 하나 = 200자 이하). 넘는 순간 멈추므로 큰 값도 앞만 본다.
fn bounded<'a>(units: impl IntoIterator<Item = Cow<'a, str>>) -> String {
    let mut out = String::new();
    let mut count = 0usize;
    // `…`를 붙일 때 남길 길이(바이트) — 코드포인트 `MAX_SHOWN_ACTUAL_CHARS - 1` 이하인 마지막 단위 경계.
    let mut keep = 0usize;
    for unit in units {
        let n = unit.chars().count();
        if count + n > MAX_SHOWN_ACTUAL_CHARS {
            out.truncate(keep);
            out.push('…');
            return out;
        }
        out.push_str(&unit);
        count += n;
        if count < MAX_SHOWN_ACTUAL_CHARS {
            keep = out.len();
        }
    }
    out
}

/// 글자 하나씩 Rust `{:?}`(str) 이스케이프 단위 — 이어 붙이면 `format!("{s:?}")`에서 바깥 따옴표를 뺀
/// 것과 같다(str의 `Debug`는 글자마다 따로 이스케이프한다 — 테스트 `detail_text_bounded_after_escaping`).
fn escaped_units(s: &str) -> impl Iterator<Item = Cow<'_, str>> {
    s.char_indices().map(|(i, c)| {
        let one = &s[i..i + c.len_utf8()];
        if c.is_ascii() && !c.is_ascii_control() && c != '"' && c != '\\' {
            Cow::Borrowed(one)
        } else {
            let d = format!("{one:?}");
            Cow::Owned(d[1..d.len() - 1].to_string())
        }
    })
}

/// 따옴표 없이 보이는 값(정규식·숫자): 글자 그대로, 상한에서 자른다.
fn shown(s: &str) -> String {
    bounded(
        s.char_indices()
            .map(|(i, c)| Cow::Borrowed(&s[i..i + c.len_utf8()])),
    )
}

/// 받은 값·기대값 하나: Rust `{:?}` 따옴표(한글 그대로, 제어 문자만 이스케이프) — 이스케이프한 뒤
/// 따옴표 안을 상한에서 자른다.
fn quoted(s: &str) -> String {
    format!("\"{}\"", bounded(escaped_units(s)))
}

/// 적힌 기대값 글자(변수는 푼 값이 아니라 적힌 그대로 — R2). 목록은 `["a", "b"]` 꼴 전체를 자른다.
fn written_value(spec: &BodyCheckSpec, quote: bool) -> String {
    match &spec.value {
        None => String::new(),
        Some(CheckValue::One(v)) if quote => quoted(v),
        Some(CheckValue::One(v)) => shown(v),
        Some(CheckValue::List(items)) => {
            let units = std::iter::once(Cow::Borrowed("["))
                .chain(items.iter().enumerate().flat_map(|(i, item)| {
                    (i > 0)
                        .then_some(Cow::Borrowed(", "))
                        .into_iter()
                        .chain(std::iter::once(Cow::Borrowed("\"")))
                        .chain(escaped_units(item))
                        .chain(std::iter::once(Cow::Borrowed("\"")))
                }))
                .chain(std::iter::once(Cow::Borrowed("]")));
            bounded(units)
        }
    }
}

/// trace 글의 `body check #N: ` 뒤(R2): `{대상} {규칙}`.
fn describe(spec: &BodyCheckSpec, why: &Why<'_, '_>) -> String {
    let path = spec.path.as_deref().unwrap_or_default();
    let owned;
    let got = match why {
        Why::Invalid(reason) => return format!("invalid: {reason}"),
        Why::NotJson => return "body not JSON".to_string(),
        Why::Missing => return format!("{path} missing"),
        Why::Present(v) => return format!("{path} present {}", quoted(&got_from_json(v).text)),
        Why::Emptiness(v) => {
            owned = Some(got_from_json(v));
            &owned
        }
        Why::Failed(got) => got,
    };
    let subject = match got {
        // 「비어 있지 않음」 실패 = 받은 값이 비어 있다 — 따로 싣지 않는다.
        // 부정 비교(`ne`·`not_one_of`·`not_contains`) 실패 = 받은 값이 *푼* 기대값과 같다(또는 그것을
        // 품는다) — 받은 값을 실으면 `${API_KEY}`·`{{tok}}`의 값이 글로 샌다. 적힌 값(규칙 쪽)만 싣는다.
        Some(_)
            if matches!(
                spec.op,
                CheckOp::NotEmpty | CheckOp::Ne | CheckOp::NotOneOf | CheckOp::NotContains
            ) =>
        {
            path.to_string()
        }
        Some(g) => format!("{path} {}", quoted(&g.text)),
        None => "body".to_string(),
    };
    let rule = match spec.op {
        CheckOp::Exists | CheckOp::NotExists => String::new(),
        CheckOp::NotEmpty => "empty".to_string(),
        CheckOp::Empty => "not empty".to_string(),
        CheckOp::Eq => format!("!= {}", written_value(spec, true)),
        CheckOp::Ne => format!("== {}", written_value(spec, true)),
        CheckOp::Contains => format!("does not contain {}", written_value(spec, true)),
        CheckOp::NotContains => format!("contains {}", written_value(spec, true)),
        CheckOp::OneOf => format!("not in {}", written_value(spec, true)),
        CheckOp::NotOneOf => format!("in {}", written_value(spec, true)),
        CheckOp::Matches => format!("does not match /{}/", written_value(spec, false)),
        CheckOp::NotMatches => format!("matches /{}/", written_value(spec, false)),
        CheckOp::Gt => format!("not > {}", written_value(spec, false)),
        CheckOp::Gte => format!("not >= {}", written_value(spec, false)),
        CheckOp::Lt => format!("not < {}", written_value(spec, false)),
        CheckOp::Lte => format!("not <= {}", written_value(spec, false)),
    };
    format!("{subject} {rule}")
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
                // 허용 문법(글자) 안이지만 RFC 9535로 읽히지 않는 경로 — 알 수 없는 이스케이프.
                format!("{{path: {}, op: exists}}", quoted(r"$['\q']")),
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
        for p in ["$..a..b", "$[?@.a]", "$[0,1]", "$["] {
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

    /// `n`겹 중첩 필터 경로 `$[?$[?…@]…]`. serde_json_path 0.7.2 파서는 이 모양에 겹마다 시간이
    /// 두 배로 든다 — 허용 문법 검사(`jsonpath_is_simple`, 글자 한 번 훑기)가 먼저여야 한다.
    pub(crate) fn nested_filter_path(n: usize) -> String {
        let mut p = String::from("@");
        for _ in 0..n {
            p = format!("$[?{p}]");
        }
        p
    }

    #[test]
    fn nested_filter_path_is_rejected_without_parsing() {
        let p = nested_filter_path(30);
        assert!(p.chars().count() <= MAX_CHECK_PATH_CHARS, "{}", p.len());
        let started = std::time::Instant::now();
        let m = second_line(&format!("{{path: {}, op: exists}}", quoted(&p)));
        let took = started.elapsed();
        assert_eq!(
            m,
            full(
                2,
                "이 JSON 경로 문법은 쓸 수 없습니다(필터·여러 선택·`..` 두 번 이상)"
            )
        );
        assert!(took < std::time::Duration::from_secs(1), "{took:?}");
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

    /// 정규식 줄 `n`개(`matches`·`not_matches` 번갈아)를 든 http 스텝.
    fn regex_step(id: &str, n: usize) -> String {
        let mut s = format!(
            "- id: \"{id}\"\n  name: 정규식{n}\n  type: http\n  request:\n    method: GET\n    url: \"http://127.0.0.1/\"\n  assert:\n"
        );
        for i in 0..n {
            let op = if i % 2 == 0 { "matches" } else { "not_matches" };
            s.push_str(&format!("    - body: {{op: {op}, value: \"a{i}\"}}\n"));
        }
        s
    }

    /// 준비 스텝 하나(`setup`개) + 본 스텝 하나(`top`개) + loop 안 스텝 하나(`nested`개).
    fn regex_scenario(setup: usize, top: usize, nested: usize) -> String {
        let mut y = String::from("version: 1\nname: t\n");
        if setup > 0 {
            y.push_str("setup:\n  steps:\n");
            y.push_str(&indent(&regex_step("01HX00000000000000000000S1", setup), 4));
        }
        y.push_str("steps:\n");
        y.push_str(&indent(&regex_step("01HX00000000000000000000A1", top), 2));
        y.push_str(&format!(
            "  - id: \"01HX00000000000000000000C1\"\n    name: 반복\n    type: loop\n    repeat: 2\n    do:\n{}",
            indent(&regex_step("01HX00000000000000000000B1", nested), 6)
        ));
        y
    }

    #[test]
    fn regex_lines_capped_per_scenario() {
        assert_eq!(limits::MAX_REGEX_LINES_PER_SCENARIO, 64);
        // 32 + 32 = 64 — 상한 안(본 스텝 + loop 안).
        Scenario::from_yaml(&regex_scenario(0, 32, 32)).expect("64줄은 받는다");
        let want = "본문 검사 오류 — 정규식 검사 줄은 시나리오 전체에서 64개까지입니다(지금 65개)";
        // 준비 스텝의 줄도 센다: 1 + 32 + 32 = 65.
        for (setup, top, nested) in [(1, 32, 32), (0, 33, 32), (0, 32, 33)] {
            let y = regex_scenario(setup, top, nested);
            match Scenario::from_yaml(&y) {
                Err(EngineError::BodyCheckInvalid(m)) => {
                    assert_eq!(m, want, "{setup}+{top}+{nested}")
                }
                Err(other) => panic!("{other}"),
                Ok(_) => panic!("{setup}+{top}+{nested}: 거부되어야 한다"),
            }
        }
        // 정규식 아닌 줄은 세지 않는다: 본문 줄 32 + 32(전부 정규식) 옆에 다른 줄이 있어도 받는다.
        let mut y = regex_scenario(0, 32, 32);
        y.push_str(&indent(
            "- id: \"01HX00000000000000000000D1\"\n  name: 다른\n  type: http\n  request:\n    method: GET\n    url: \"http://127.0.0.1/\"\n  assert:\n    - body: {op: contains, value: \"a\"}\n",
            2,
        ));
        Scenario::from_yaml(&y).expect("정규식 아닌 줄은 세지 않는다");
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
        let in_flow = mix_of(&http("01HX00000000000000000000A1", "안", false));
        assert!(steps_have_body_checks(
            &Scenario::from_yaml(&in_flow).unwrap().steps
        ));
    }

    /// 흐름 하나짜리 `mix`에 `step`을 담은 시나리오.
    fn mix_of(step: &str) -> String {
        format!(
            "version: 1\nname: t\nsteps:\n  - id: \"01HX00000000000000000000M1\"\n    name: 흐름\n    type: mix\n    flows:\n      - name: a\n        steps:\n{}",
            indent(step, 10)
        )
    }

    /// 본문 줄 없는 http 스텝(`response_charset` 줄을 붙일 수 있다).
    fn http_plain(id: &str, name: &str, charset: Option<&str>) -> String {
        let cs = charset.map_or(String::new(), |c| format!("  response_charset: {c}\n"));
        format!(
            "- id: \"{id}\"\n  name: {name}\n  type: http\n  request:\n    method: GET\n    url: \"http://127.0.0.1/\"\n{cs}"
        )
    }

    #[test]
    fn steps_need_charset_walks_nested() {
        let plain =
            Scenario::from_yaml(include_str!("../../tests/fixtures/two_step.yaml")).unwrap();
        assert!(!steps_need_charset(&plain.steps));
        let par = |a: &str, b: &str| {
            format!(
                "version: 1\nname: t\nsteps:\n  - id: \"01HX00000000000000000000C1\"\n    name: 동시\n    type: parallel\n    branches:\n      - name: a\n        steps:\n{}      - name: b\n        steps:\n{}",
                indent(a, 10),
                indent(b, 10)
            )
        };
        let a = http_plain("01HX00000000000000000000A1", "가", None);
        // 본문 줄 없이 parallel 갈래 안 스텝에만 인코딩 칸.
        let b = http_plain("01HX00000000000000000000A2", "나", Some("euc-kr"));
        let sc = Scenario::from_yaml(&par(&a, &b)).unwrap();
        assert!(!steps_have_body_checks(&sc.steps));
        assert!(steps_need_charset(&sc.steps));
        // 둘 다 없으면 거짓.
        let b0 = http_plain("01HX00000000000000000000A2", "나", None);
        let sc = Scenario::from_yaml(&par(&a, &b0)).unwrap();
        assert!(!steps_need_charset(&sc.steps));
        // 본문 줄만 있어도 참(loop 안).
        let y = format!(
            "version: 1\nname: t\nsteps:\n  - id: \"01HX00000000000000000000C1\"\n    name: 반복\n    type: loop\n    repeat: 2\n    do:\n{}",
            indent(&http("01HX00000000000000000000A1", "안", false), 6)
        );
        assert!(steps_need_charset(&Scenario::from_yaml(&y).unwrap().steps));
        // if: 인코딩 칸이 then·elif·else 중 한 갈래에만 있어도 참, 어느 갈래에도 없으면 거짓.
        let plain_arm = http_plain("01HX00000000000000000000A1", "가", None);
        let cs_arm = http_plain("01HX00000000000000000000A2", "나", Some("euc-kr"));
        let iff = |place: &str| {
            let arm = |which: &str| {
                if which == place {
                    indent(&cs_arm, 6)
                } else {
                    indent(&plain_arm, 6)
                }
            };
            format!(
                "version: 1\nname: t\nsteps:\n  - id: \"01HX00000000000000000000C1\"\n    name: 갈래\n    type: if\n    cond: {{left: \"a\", op: eq, right: \"a\"}}\n    then:\n{}    elif:\n      - cond: {{left: \"a\", op: eq, right: \"b\"}}\n        then:\n{}    else:\n{}",
                arm("then"),
                indent(&arm("elif"), 4),
                arm("else")
            )
        };
        for place in ["then", "elif", "else"] {
            let sc = Scenario::from_yaml(&iff(place)).unwrap();
            assert!(steps_need_charset(&sc.steps), "{place}");
        }
        let sc = Scenario::from_yaml(&iff("none")).unwrap();
        assert!(!steps_need_charset(&sc.steps));
        // mix: 흐름 안 스텝에만 있어도 참.
        let sc = Scenario::from_yaml(&mix_of(&cs_arm)).unwrap();
        assert!(steps_need_charset(&sc.steps));
        let sc = Scenario::from_yaml(&mix_of(&plain_arm)).unwrap();
        assert!(!steps_need_charset(&sc.steps));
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

    // ---- 판정기 (judge_body) ----

    fn run_with(
        lines: &[BodyCheck],
        body: &str,
        vars: &[(&str, &str)],
        detail: bool,
    ) -> Option<CheckFailure> {
        let vars: std::collections::BTreeMap<String, String> = vars
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        let env = std::collections::BTreeMap::new();
        let ctx = crate::template::TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let parsed = crate::extract::ParsedBody::new();
        judge_body(
            lines.iter(),
            body.as_bytes(),
            &parsed,
            BodyText::new(None, &[]),
            CheckValues::Ctx(&ctx),
            detail,
        )
    }

    fn passes_with(line: &str, body: &str, vars: &[(&str, &str)]) -> bool {
        run_with(&[prepared_of(line)], body, vars, false).is_none()
    }

    fn passes(line: &str, body: &str) -> bool {
        passes_with(line, body, &[])
    }

    fn detail_of(lines: &[&str], body: &str, vars: &[(&str, &str)]) -> String {
        let lines: Vec<BodyCheck> = lines.iter().map(|l| prepared_of(l)).collect();
        run_with(&lines, body, vars, true)
            .expect("실패해야 한다")
            .trace_text()
    }

    #[test]
    fn one_of_codes() {
        let l = r#"{path: $.code, op: one_of, value: ["0000", "0001"]}"#;
        assert!(passes(l, r#"{"code":"0001"}"#));
        assert!(!passes(l, r#"{"code":"E1001"}"#));
        let ic = r#"{path: $.c, op: one_of, value: [" AbC "], ignore_case: true, trim: true}"#;
        assert!(passes(ic, r#"{"c":"abc"}"#));
        let tpl =
            r#"{path: $.c, op: one_of, value: ["x", "{{v}}"], ignore_case: true, trim: true}"#;
        assert!(passes_with(tpl, r#"{"c":" abc"}"#, &[("v", "AbC ")]));
        assert!(!passes_with(tpl, r#"{"c":"abc"}"#, &[]));
        let not = r#"{path: $.code, op: not_one_of, value: ["0000", "0001"]}"#;
        assert!(passes(not, r#"{"code":"E1001"}"#));
        assert!(!passes(not, r#"{"code":"0000"}"#));
    }

    #[test]
    fn not_exists_on_non_json_fails() {
        let l = r#"{path: $.error, op: not_exists}"#;
        assert!(!passes(l, "<html>err</html>"));
        assert!(passes(l, "{}"));
        assert!(!passes(l, r#"{"error":null}"#));
        assert!(!passes(
            r#"{path: $.error, op: exists}"#,
            "<html>err</html>"
        ));
        assert!(passes(
            r#"{path: $.error, op: exists}"#,
            r#"{"error":null}"#
        ));
    }

    #[test]
    fn first_value_wins() {
        let body = r#"{"a":["x","y"]}"#;
        assert!(passes(r#"{path: "$.a[*]", op: eq, value: "x"}"#, body));
        assert!(!passes(r#"{path: "$.a[*]", op: eq, value: "y"}"#, body));
    }

    #[test]
    fn shallow_first_then_nested() {
        // `$..x`: 얕은 값에서는 b.x, 안쪽까지 풀면 a.x가 먼저 — 얕은 값에 있으면 그 값.
        let both = r#"{"a":"{\"x\":\"inner\"}","b":{"x":"outer"}}"#;
        assert!(passes(r#"{path: $..x, op: eq, value: "outer"}"#, both));
        assert!(!passes(r#"{path: $..x, op: eq, value: "inner"}"#, both));
        // 얕은 값에 없을 때만 안쪽
        let inner_only = r#"{"a":"{\"x\":\"inner\"}"}"#;
        assert!(passes(
            r#"{path: $..x, op: eq, value: "inner"}"#,
            inner_only
        ));
        assert!(passes(
            r#"{path: $.a.x, op: eq, value: "inner"}"#,
            inner_only
        ));
        assert!(!passes(r#"{path: $.a.x, op: not_exists}"#, inner_only));
    }

    #[test]
    fn numeric_eq() {
        assert!(passes(r#"{path: $.n, op: eq, value: "1"}"#, r#"{"n":1.0}"#));
        assert!(!passes(
            r#"{path: $.c, op: eq, value: "0"}"#,
            r#"{"c":"0000"}"#
        ));
        assert!(!passes(
            r#"{path: $.n, op: ne, value: "1.0"}"#,
            r#"{"n":1}"#
        ));
    }

    #[test]
    fn empty_rules() {
        for v in ["null", "[]", "{}", r#""[]""#, r#""{}""#, r#""""#] {
            let body = format!(r#"{{"v":{v}}}"#);
            assert!(passes(r#"{path: $.v, op: empty}"#, &body), "{v}");
            assert!(!passes(r#"{path: $.v, op: not_empty}"#, &body), "{v}");
        }
        for v in ["0", "false", r#""x""#, "[1]", r#"{"a":1}"#] {
            let body = format!(r#"{{"v":{v}}}"#);
            assert!(!passes(r#"{path: $.v, op: empty}"#, &body), "{v}");
            assert!(passes(r#"{path: $.v, op: not_empty}"#, &body), "{v}");
        }
        assert!(passes(r#"{op: empty}"#, ""));
        assert!(
            passes(r#"{op: not_empty}"#, "[]"),
            "본문 전체는 글자로 본다"
        );
    }

    #[test]
    fn order_ops() {
        assert!(passes(r#"{path: $.n, op: gte, value: "5"}"#, r#"{"n":5}"#));
        assert!(!passes(
            r#"{path: $.n, op: gt, value: "1"}"#,
            r#"{"n":"abc"}"#
        ));
        assert!(passes(r#"{path: $.n, op: gt, value: 5}"#, r#"{"n":"5.5"}"#));
        assert!(passes(r#"{path: $.n, op: lt, value: 5}"#, r#"{"n":4}"#));
        assert!(!passes(r#"{path: $.n, op: lte, value: 5}"#, r#"{"n":6}"#));
        let tpl = r#"{path: $.n, op: gt, value: "{{lim}}"}"#;
        assert!(passes_with(tpl, r#"{"n":3}"#, &[("lim", "1")]));
        assert!(!passes_with(tpl, r#"{"n":3}"#, &[("lim", "x")]));
        assert!(!passes_with(tpl, r#"{"n":3}"#, &[]));
    }

    #[test]
    fn regex_anywhere() {
        let body = "xx Error 42 yy";
        assert!(passes(r#"{op: matches, value: "Error\\s+\\d+"}"#, body));
        assert!(!passes(
            r#"{op: not_matches, value: "Error\\s+\\d+"}"#,
            body
        ));
        assert!(passes(
            r#"{op: matches, value: "error", ignore_case: true}"#,
            body
        ));
        assert!(!passes(r#"{op: matches, value: "error"}"#, body));
        assert!(passes(
            r#"{path: $.m, op: matches, value: "^E\\d"}"#,
            r#"{"m":"E1"}"#
        ));
    }

    #[test]
    fn trim_both_sides() {
        assert!(passes(
            r#"{path: $.m, op: eq, value: " ok", trim: true}"#,
            r#"{"m":" ok "}"#
        ));
        assert!(!passes(
            r#"{path: $.m, op: eq, value: " ok"}"#,
            r#"{"m":" ok "}"#
        ));
        assert!(passes(
            r#"{path: $.m, op: contains, value: "k ", trim: true}"#,
            r#"{"m":" ok "}"#
        ));
    }

    #[test]
    fn contains_body_and_path() {
        assert!(passes(r#"{op: contains, value: "오류"}"#, "처리 오류 발생"));
        assert!(!passes(
            r#"{op: not_contains, value: "Exception"}"#,
            "java.lang.Exception"
        ));
        assert!(passes(
            r#"{op: not_contains, value: "exception"}"#,
            "java.lang.Exception"
        ));
        assert!(!passes(
            r#"{op: not_contains, value: "exception", ignore_case: true}"#,
            "java.lang.Exception"
        ));
        assert!(passes(
            r#"{path: $.m, op: contains, value: "B", ignore_case: true}"#,
            r#"{"m":"abc"}"#
        ));
        let tpl = r#"{op: contains, value: "{{t}}", ignore_case: true}"#;
        assert!(passes_with(tpl, "id=ABC", &[("t", "abc")]));
    }

    #[test]
    fn unbound_value_is_empty() {
        let l = r#"{path: $.a, op: eq, value: "{{x}}"}"#;
        assert!(!passes(l, r#"{"a":"a"}"#));
        assert!(passes_with(l, r#"{"a":"a"}"#, &[("x", "a")]));
        assert!(passes(l, r#"{"a":""}"#), "풀리지 않은 변수 = 빈 글자");
    }

    #[test]
    fn string_wrapped_root() {
        assert!(passes(
            r#"{path: $.code, op: eq, value: "0000"}"#,
            r#""{\"code\":\"0000\"}""#
        ));
    }

    fn invalid_line() -> BodyCheck {
        // 본문 전체에 eq — 준비가 실패한다(검사를 거치지 않은 줄).
        BodyCheck::new(BodyCheckSpec {
            path: None,
            op: CheckOp::Eq,
            value: Some(CheckValue::One("x".into())),
            ignore_case: false,
            trim: false,
        })
    }

    #[test]
    fn stops_at_first_failure() {
        let lines = vec![
            prepared_of(r#"{path: $.a, op: exists}"#),
            prepared_of(r#"{path: $.a, op: eq, value: "nope"}"#),
            invalid_line(),
        ];
        let f = run_with(&lines, r#"{"a":"x"}"#, &[], false).expect("실패");
        assert_eq!(f.line, 2);
        assert!(f.detail.is_none(), "부하 경로는 글을 만들지 않는다");
        // 앞 두 줄이 통과하면 잘못 준비된 셋째 줄에서 실패(fail-closed)
        let f = run_with(&lines, r#"{"a":"nope"}"#, &[], false).expect("실패");
        assert_eq!(f.line, 3);
        let f = run_with(&[invalid_line()], "{}", &[], false).expect("실패");
        assert_eq!(f.line, 1);
        assert!(run_with(&lines[..1], r#"{"a":1}"#, &[], false).is_none());
        assert!(run_with(&[], "<html>", &[], true).is_none());
    }

    #[test]
    fn pre_rendered_values() {
        let lines = [
            prepared_of(r#"{path: $.a, op: exists}"#),
            prepared_of(r#"{path: $.a, op: one_of, value: ["x", "{{v}}"]}"#),
        ];
        let pre = vec![vec![], vec!["x".to_string(), "y".to_string()]];
        let judge = |body: &str, pre: &[Vec<String>]| {
            let parsed = crate::extract::ParsedBody::new();
            judge_body(
                lines.iter(),
                body.as_bytes(),
                &parsed,
                BodyText::new(None, &[]),
                CheckValues::Pre(pre),
                false,
            )
        };
        assert!(judge(r#"{"a":"y"}"#, &pre).is_none());
        assert!(judge(r#"{"a":"x"}"#, &pre).is_none());
        assert_eq!(judge(r#"{"a":"z"}"#, &pre).map(|f| f.line), Some(2));
        // 미리 푼 값이 없으면 빈 글자
        assert_eq!(judge(r#"{"a":"y"}"#, &[]).map(|f| f.line), Some(2));
        assert!(judge(r#"{"a":""}"#, &[]).is_none());
    }

    #[test]
    fn judge_reads_json_once_and_hands_it_to_extract() {
        let lines = [prepared_of(r#"{path: $.a, op: exists}"#)];
        let parsed = crate::extract::ParsedBody::new();
        let body = br#"{"a":1}"#;
        let env = std::collections::BTreeMap::new();
        let vars = std::collections::BTreeMap::new();
        let ctx = crate::template::TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        assert!(
            judge_body(
                lines.iter(),
                body,
                &parsed,
                BodyText::new(None, &[]),
                CheckValues::Ctx(&ctx),
                false
            )
            .is_none()
        );
        // 판정이 읽은 값을 그대로 돌려준다(다시 읽지 않는다 — 다른 본문을 줘도 첫 값).
        assert_eq!(
            parsed.shallow(b"<html>"),
            Some(&serde_json::json!({"a": 1}))
        );
    }

    // ---- 응답 글자 인코딩 (A3) ----

    fn euc(s: &str) -> Vec<u8> {
        encoding_rs::EUC_KR.encode(s).0.into_owned()
    }

    /// 빈 변수로 `how`에 따라 판정.
    fn judge_how(lines: &[BodyCheck], body: &[u8], how: BodyText<'_>) -> Option<CheckFailure> {
        let vars = std::collections::BTreeMap::new();
        let env = std::collections::BTreeMap::new();
        let ctx = crate::template::TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let parsed = crate::extract::ParsedBody::new();
        judge_body(
            lines.iter(),
            body,
            &parsed,
            how,
            CheckValues::Ctx(&ctx),
            false,
        )
    }

    fn json_parses() -> usize {
        crate::extract::BODY_JSON_PARSES.with(|c| c.get())
    }

    #[test]
    fn json_from_rule_table() {
        use ResponseCharset::{EucKr, Utf8};
        // (지정, 바이트로 읽힘, 고른 인코딩이 UTF-8) → 갈래. 부르지 않을 질문은 panic으로 잠근다.
        let ask = |b: Option<bool>| move || b.expect("묻지 않아야 한다");
        let cases = [
            (Some(EucKr), None, None, JsonFrom::Decoded),
            (Some(Utf8), Some(true), None, JsonFrom::Bytes),
            (Some(Utf8), Some(false), None, JsonFrom::NotJson),
            (None, Some(true), None, JsonFrom::Bytes),
            (None, Some(false), Some(true), JsonFrom::NotJson),
            (None, Some(false), Some(false), JsonFrom::Decoded),
        ];
        for (explicit, bytes_ok, utf8, want) in cases {
            assert_eq!(
                json_from(explicit, ask(bytes_ok), ask(utf8)),
                want,
                "{explicit:?} {bytes_ok:?} {utf8:?}"
            );
        }
    }

    #[test]
    fn utf8_path_check_reuses_parsed_seed() {
        let lines = [
            prepared_of(r#"{path: $.msg, op: eq, value: "성공"}"#),
            prepared_of(r#"{path: $.msg, op: exists}"#),
        ];
        let none: Vec<(String, String)> = vec![];
        let euc_hdr = vec![(
            "content-type".to_string(),
            "application/json; charset=euc-kr".to_string(),
        )];
        // 자동·UTF-8: 바이트 파싱 한 번(지금과 같음).
        crate::extract::BODY_JSON_PARSES.with(|c| c.set(0));
        let utf8 = r#"{"msg":"성공"}"#.as_bytes();
        assert!(judge_how(&lines, utf8, BodyText::new(None, &none)).is_none());
        assert_eq!(json_parses(), 1);
        // 자동·EUC-KR 헤더: 바이트 파싱 시도 한 번(실패) 뒤 푼 글자로 다시 읽어 통과.
        crate::extract::BODY_JSON_PARSES.with(|c| c.set(0));
        let e = euc(r#"{"msg":"성공"}"#);
        assert!(judge_how(&lines, &e, BodyText::new(None, &euc_hdr)).is_none());
        assert_eq!(json_parses(), 1);
        // 「JSON이 아님」만 따로 가르는 줄: 손실 글자 `{"msg":"\u{FFFD}…"}`를 다시 읽으면 `exists`는
        // 통과해 버린다 — 실패해야 「다시 읽지 않았다」.
        let exists_only = [prepared_of(r#"{path: $.msg, op: exists}"#)];
        // 헤더 없는 EUC-KR은 고른 인코딩이 UTF-8(손실)이라 다시 읽지 않는다 — 지금처럼 JSON이 아님.
        assert_eq!(
            judge_how(&exists_only, &e, BodyText::new(None, &none)).map(|f| f.line),
            Some(1)
        );
        // 지정 EucKr: 바이트 파싱을 하지 않는다.
        crate::extract::BODY_JSON_PARSES.with(|c| c.set(0));
        let how = BodyText::new(Some(crate::charset::ResponseCharset::EucKr), &none);
        assert!(judge_how(&lines, &e, how).is_none());
        assert_eq!(json_parses(), 0);
        // 지정 Utf8: 바이트 파싱만(실패해도 다시 읽지 않는다 — 지금 동작).
        let how = BodyText::new(Some(crate::charset::ResponseCharset::Utf8), &euc_hdr);
        assert_eq!(judge_how(&exists_only, &e, how).map(|f| f.line), Some(1));
    }

    #[test]
    fn path_only_utf8_skips_validation() {
        let none: Vec<(String, String)> = vec![];
        let body = r#"{"msg":"성공"}"#.as_bytes();
        let path_only = [prepared_of(r#"{path: $.msg, op: exists}"#)];
        crate::charset::BODY_DECODES.with(|c| c.set(0));
        assert!(judge_how(&path_only, body, BodyText::new(None, &none)).is_none());
        assert_eq!(crate::charset::BODY_DECODES.with(|c| c.get()), 0);
        // 대조: 본문 전체 줄은 한 번 푼다(두 줄이어도 한 번).
        let whole = [
            prepared_of(r#"{op: contains, value: "성공"}"#),
            prepared_of(r#"{op: not_contains, value: "오류"}"#),
        ];
        assert!(judge_how(&whole, body, BodyText::new(None, &none)).is_none());
        assert_eq!(crate::charset::BODY_DECODES.with(|c| c.get()), 1);
    }

    /// 자동 + 경로 줄 + 바이트로 못 읽는 본문 + 단서 없음(BOM·헤더 charset·`<meta>` 모두 없음): 고르는
    /// 인코딩이 UTF-8이라 「JSON이 아님」으로 끝난다 — 본문을 풀지도(손실 UTF-8 사본), UTF-8 확인을
    /// 따로 하지도 않는다(A3 최종 리뷰 F1).
    #[test]
    fn auto_path_line_on_invalid_body_does_not_decode() {
        let body = vec![0x80u8; 1024 * 1024];
        let none: Vec<(String, String)> = vec![];
        let lines = [prepared_of(r#"{path: $.msg, op: exists}"#)];
        let vars = std::collections::BTreeMap::new();
        let env = std::collections::BTreeMap::new();
        let ctx = crate::template::TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        crate::charset::BODY_DECODES.with(|c| c.set(0));
        crate::charset::UTF8_CHECKS.with(|c| c.set(0));
        let parsed = crate::extract::ParsedBody::new();
        let f = judge_body(
            lines.iter(),
            &body,
            &parsed,
            BodyText::new(None, &none),
            CheckValues::Ctx(&ctx),
            true,
        )
        .expect("not JSON fails");
        assert_eq!(f.trace_text(), "body check #1: body not JSON");
        assert_eq!(crate::charset::BODY_DECODES.with(|c| c.get()), 0);
        assert_eq!(crate::charset::UTF8_CHECKS.with(|c| c.get()), 0);
        // 경로 줄이 UTF-8 아닌 인코딩을 골라 푼 글자를 같은 스텝의 본문 전체 줄이 다시 쓴다(한 번만 푼다).
        let euc_hdr = vec![(
            "content-type".to_string(),
            "application/json; charset=euc-kr".to_string(),
        )];
        let e = euc(r#"{"msg":"성공"}"#);
        let both = [
            prepared_of(r#"{path: $.msg, op: eq, value: "성공"}"#),
            prepared_of(r#"{op: contains, value: "성공"}"#),
            prepared_of(r#"{op: not_empty}"#),
        ];
        crate::charset::BODY_DECODES.with(|c| c.set(0));
        assert!(judge_how(&both, &e, BodyText::new(None, &euc_hdr)).is_none());
        assert_eq!(crate::charset::BODY_DECODES.with(|c| c.get()), 1);
    }

    /// 부정 비교(`ne`·`not_one_of`·`not_contains`)가 실패했다 = 받은 값이 *푼* 기대값과 같다(또는 그것을
    /// 품는다) — 받은 값을 실으면 `${API_KEY}`·`{{tok}}`의 비밀 값이 trace 글로 샌다. 적힌 값만 싣는다.
    #[test]
    fn negative_op_failure_never_quotes_the_rendered_secret() {
        const SECRET: &str = "s3cr3t-K3y";
        let vars: std::collections::BTreeMap<String, String> =
            [("tok".to_string(), SECRET.to_string())].into();
        let env: std::collections::BTreeMap<String, String> =
            [("API_KEY".to_string(), SECRET.to_string())].into();
        let ctx = crate::template::TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        let echo = |v: &str| serde_json::json!({ "echo": v }).to_string();
        let mut rows: Vec<(String, String, String)> = Vec::new();
        for written in ["${API_KEY}", "{{tok}}"] {
            let w = quoted(written);
            rows.extend([
                (
                    format!("{{path: $.echo, op: ne, value: {w}}}"),
                    echo(SECRET),
                    format!("body check #1: $.echo == {w}"),
                ),
                (
                    format!("{{path: $.echo, op: ne, value: {w}, ignore_case: true}}"),
                    echo(&SECRET.to_uppercase()),
                    format!("body check #1: $.echo == {w}"),
                ),
                (
                    format!("{{path: $.echo, op: ne, value: {w}, trim: true}}"),
                    echo(&format!("  {SECRET} ")),
                    format!("body check #1: $.echo == {w}"),
                ),
                (
                    format!("{{path: $.echo, op: ne, value: {w}, ignore_case: true, trim: true}}"),
                    echo(&format!(" {} ", SECRET.to_lowercase())),
                    format!("body check #1: $.echo == {w}"),
                ),
                (
                    format!("{{path: $.echo, op: not_one_of, value: [\"x\", {w}]}}"),
                    echo(SECRET),
                    format!("body check #1: $.echo in [\"x\", {w}]"),
                ),
                (
                    format!("{{path: $.echo, op: not_contains, value: {w}}}"),
                    echo(&format!("before-{SECRET}-after")),
                    format!("body check #1: $.echo contains {w}"),
                ),
                (
                    format!("{{op: not_contains, value: {w}}}"),
                    format!("<p>before-{SECRET}-after</p>"),
                    format!("body check #1: body contains {w}"),
                ),
            ]);
        }
        for (line, body, want) in rows {
            let lines = [prepared_of(&line)];
            let parsed = crate::extract::ParsedBody::new();
            let text = judge_body(
                lines.iter(),
                body.as_bytes(),
                &parsed,
                BodyText::new(None, &[]),
                CheckValues::Ctx(&ctx),
                true,
            )
            .unwrap_or_else(|| panic!("실패해야 한다: {line} / {body}"))
            .trace_text();
            assert!(
                !text.to_lowercase().contains(&SECRET.to_lowercase()),
                "{line}: {text}"
            );
            assert_eq!(text, want, "{line}");
        }
    }

    #[test]
    fn detail_texts() {
        type Row<'a> = (Vec<&'a str>, &'a str, Vec<(&'a str, &'a str)>, &'a str);
        let rows: Vec<Row> = vec![
            (
                vec![r#"{path: $.code, op: one_of, value: ["0000", "0001"]}"#],
                r#"{"code":"E1001"}"#,
                vec![],
                r#"body check #1: $.code "E1001" not in ["0000", "0001"]"#,
            ),
            (
                vec![
                    r#"{path: $.code, op: exists}"#,
                    r#"{op: not_contains, value: Exception}"#,
                ],
                r#"{"code":1,"m":"Exception"}"#,
                vec![],
                r#"body check #2: body contains "Exception""#,
            ),
            (
                vec![r#"{path: $.orderId, op: eq, value: "{{orderId}}"}"#],
                r#"{"orderId":"A-9"}"#,
                vec![("orderId", "A-1")],
                r#"body check #1: $.orderId "A-9" != "{{orderId}}""#,
            ),
            (
                vec![r#"{path: $.code, op: eq, value: "x"}"#],
                "{}",
                vec![],
                "body check #1: $.code missing",
            ),
            (
                vec![r#"{path: $.code, op: exists}"#],
                "{}",
                vec![],
                "body check #1: $.code missing",
            ),
            (
                vec![r#"{path: $.code, op: eq, value: "x"}"#],
                "<html>",
                vec![],
                "body check #1: body not JSON",
            ),
            (
                vec![r#"{path: $.x, op: not_exists}"#],
                "<html>",
                vec![],
                "body check #1: body not JSON",
            ),
            (
                vec![r#"{path: $.x, op: not_exists}"#],
                r#"{"x":1}"#,
                vec![],
                r#"body check #1: $.x present "1""#,
            ),
            (
                vec![r#"{path: $.x, op: not_empty}"#],
                r#"{"x":""}"#,
                vec![],
                "body check #1: $.x empty",
            ),
            (
                vec![r#"{path: $.x, op: empty}"#],
                r#"{"x":"v"}"#,
                vec![],
                r#"body check #1: $.x "v" not empty"#,
            ),
            (
                vec![r#"{op: not_empty}"#],
                "",
                vec![],
                "body check #1: body empty",
            ),
            (
                vec![r#"{op: empty}"#],
                "x",
                vec![],
                "body check #1: body not empty",
            ),
            (
                vec![r#"{path: $.x, op: ne, value: "a"}"#],
                r#"{"x":"a"}"#,
                vec![],
                r#"body check #1: $.x == "a""#,
            ),
            (
                vec![r#"{path: $.x, op: contains, value: "b"}"#],
                r#"{"x":"a"}"#,
                vec![],
                r#"body check #1: $.x "a" does not contain "b""#,
            ),
            (
                vec![r#"{op: contains, value: "zz"}"#],
                "a",
                vec![],
                r#"body check #1: body does not contain "zz""#,
            ),
            (
                vec![r#"{path: $.x, op: not_contains, value: "a"}"#],
                r#"{"x":"a"}"#,
                vec![],
                r#"body check #1: $.x contains "a""#,
            ),
            (
                vec![r#"{path: $.m, op: not_contains, value: "오류"}"#],
                r#"{"m":"처리 오류"}"#,
                vec![],
                r#"body check #1: $.m contains "오류""#,
            ),
            (
                vec![r#"{path: $.code, op: not_one_of, value: ["0000"]}"#],
                r#"{"code":"0000"}"#,
                vec![],
                r#"body check #1: $.code in ["0000"]"#,
            ),
            (
                vec![r#"{path: $.x, op: matches, value: "b"}"#],
                r#"{"x":"a"}"#,
                vec![],
                r#"body check #1: $.x "a" does not match /b/"#,
            ),
            (
                vec![r#"{op: matches, value: "zz"}"#],
                "a",
                vec![],
                "body check #1: body does not match /zz/",
            ),
            (
                vec![r#"{op: not_matches, value: "Err"}"#],
                "Err!",
                vec![],
                "body check #1: body matches /Err/",
            ),
            (
                vec![r#"{path: $.x, op: not_matches, value: "a"}"#],
                r#"{"x":"a"}"#,
                vec![],
                r#"body check #1: $.x "a" matches /a/"#,
            ),
            (
                vec![r#"{path: $.n, op: gt, value: 5}"#],
                r#"{"n":3}"#,
                vec![],
                r#"body check #1: $.n "3" not > 5"#,
            ),
            (
                vec![r#"{path: $.n, op: gte, value: 5}"#],
                r#"{"n":3}"#,
                vec![],
                r#"body check #1: $.n "3" not >= 5"#,
            ),
            (
                vec![r#"{path: $.n, op: lt, value: 5}"#],
                r#"{"n":7}"#,
                vec![],
                r#"body check #1: $.n "7" not < 5"#,
            ),
            (
                vec![r#"{path: $.n, op: lte, value: 5}"#],
                r#"{"n":7}"#,
                vec![],
                r#"body check #1: $.n "7" not <= 5"#,
            ),
            (
                vec![r#"{path: $.n, op: gt, value: "{{lim}}"}"#],
                r#"{"n":3}"#,
                vec![("lim", "9")],
                r#"body check #1: $.n "3" not > {{lim}}"#,
            ),
            (
                vec![r#"{path: $.m, op: eq, value: "x"}"#],
                "{\"m\":\"a\\nb\"}",
                vec![],
                r#"body check #1: $.m "a\nb" != "x""#,
            ),
        ];
        for (lines, body, vars, want) in rows {
            let got = detail_of(&lines, body, &vars);
            assert_eq!(got, want, "lines={lines:?} body={body:?}");
        }
        let d = detail_of(
            &[r#"{path: $.orderId, op: eq, value: "{{orderId}}"}"#],
            r#"{"orderId":"A-9"}"#,
            &[("orderId", "A-1")],
        );
        assert!(!d.contains("A-1"), "푼 변수 값은 글에 싣지 않는다: {d}");
    }

    #[test]
    fn invalid_line_detail() {
        let f = run_with(&[invalid_line()], "{}", &[], true).expect("실패");
        assert_eq!(f.line, 1);
        assert!(f.detail.is_some());
        let d = f.trace_text();
        assert!(d.starts_with("body check #1: invalid: "), "{d}");
    }

    #[test]
    fn detail_text_is_bounded() {
        let item = "a".repeat(1000);
        let list = BodyCheck::new(BodyCheckSpec {
            path: Some("$.c".into()),
            op: CheckOp::OneOf,
            value: Some(CheckValue::List(vec![item.clone(); 64])),
            ignore_case: false,
            trim: false,
        });
        let d = run_with(&[list], r#"{"c":"x"}"#, &[], true)
            .unwrap()
            .trace_text();
        assert!(d.chars().count() <= 500, "{}", d.chars().count());
        assert!(d.ends_with('…'), "{d}");
        assert!(
            d.starts_with(r#"body check #1: $.c "x" not in ["aaa"#),
            "{d}"
        );
        // 목록 글 전체(`[`부터 `…`까지)도 MAX_SHOWN_ACTUAL_CHARS 코드포인트 이하
        let shown_list = d.strip_prefix(r#"body check #1: $.c "x" not in "#).unwrap();
        assert_eq!(shown_list.chars().count(), limits::MAX_SHOWN_ACTUAL_CHARS);
        // 긴 받은 값·긴 기대값
        let eq = BodyCheck::new(BodyCheckSpec {
            path: Some("$.c".into()),
            op: CheckOp::Eq,
            value: Some(CheckValue::One(item.clone())),
            ignore_case: false,
            trim: false,
        });
        let long_got = format!(r#"{{"c":"{}"}}"#, "가".repeat(5000));
        let d = run_with(&[eq], &long_got, &[], true).unwrap().trace_text();
        assert!(d.chars().count() <= 500, "{}", d.chars().count());
        // 값 하나(따옴표 안, `…` 포함)는 MAX_SHOWN_ACTUAL_CHARS 코드포인트 이하 — 모니터 `shown`과 같은 관례.
        let shown_got = format!("\"{}…\"", "가".repeat(limits::MAX_SHOWN_ACTUAL_CHARS - 1));
        assert!(d.contains(&shown_got), "{d}");
        let shown_exp = format!("\"{}…\"", "a".repeat(limits::MAX_SHOWN_ACTUAL_CHARS - 1));
        assert!(d.ends_with(&format!("!= {shown_exp}")), "{d}");

        // 정확히 200자는 자르지 않는다
        let exact = format!(
            r#"{{"c":"{}"}}"#,
            "b".repeat(limits::MAX_SHOWN_ACTUAL_CHARS)
        );
        let d = detail_of(&[r#"{path: $.c, op: eq, value: "x"}"#], &exact, &[]);
        assert!(!d.contains('…'), "{d}");
    }

    /// 자르기는 `{:?}` 이스케이프 뒤에, 이스케이프 하나를 가르지 않고 — 제어 문자가 많은 값도
    /// 값 하나(`…` 포함)가 MAX_SHOWN_ACTUAL_CHARS 코드포인트 이하이고 `\u{…}` 중간에서 끝나지 않는다.
    #[test]
    fn detail_text_bounded_after_escaping() {
        let max = limits::MAX_SHOWN_ACTUAL_CHARS;
        // 받은 값: 제어 문자(이스케이프 6자 `\u{1b}`) 300개
        let ctrl = "\u{1b}".repeat(300);
        let body = serde_json::json!({ "c": ctrl }).to_string();
        let d = detail_of(&[r#"{path: $.c, op: eq, value: "x"}"#], &body, &[]);
        let got = d
            .strip_prefix("body check #1: $.c \"")
            .and_then(|r| r.strip_suffix("\" != \"x\""))
            .unwrap_or_else(|| panic!("{d}"));
        assert!(got.chars().count() <= max, "{}", got.chars().count());
        assert!(got.ends_with("\\u{1b}…"), "{got}");
        let unit = "\\u{1b}";
        assert_eq!(got.trim_end_matches('…').len() % unit.len(), 0, "{got}");
        assert_eq!(
            got.trim_end_matches('…'),
            unit.repeat((max - 1) / unit.chars().count())
        );
        // 기대값 목록: 원소마다 제어 문자 — 목록 글 전체도 상한 안, 이스케이프 중간에서 끝나지 않음
        let item = "\n\t\u{7}".repeat(100);
        let list = BodyCheck::new(BodyCheckSpec {
            path: Some("$.c".into()),
            op: CheckOp::OneOf,
            value: Some(CheckValue::List(vec![item.clone(); 3])),
            ignore_case: false,
            trim: false,
        });
        let d = run_with(&[list], r#"{"c":"x"}"#, &[], true)
            .unwrap()
            .trace_text();
        let shown_list = d
            .strip_prefix(r#"body check #1: $.c "x" not in "#)
            .unwrap_or_else(|| panic!("{d}"));
        assert!(
            shown_list.chars().count() <= max,
            "{}",
            shown_list.chars().count()
        );
        let head = shown_list
            .strip_suffix('…')
            .unwrap_or_else(|| panic!("{shown_list}"));
        let full = format!("{:?}", [item.as_str(); 3]);
        assert!(full.starts_with(head), "{head}");
        // 머리 뒤가 이스케이프 단위의 시작이어야 한다(`\n`·`\t`·`\u{7}` 중간이 아님)
        let rest = &full[head.len()..];
        assert!(
            rest.starts_with("\\n") || rest.starts_with("\\t") || rest.starts_with("\\u{7}"),
            "{rest}"
        );
        // 자르지 않는 값은 `{:?}`와 바이트 같다(작은따옴표·큰따옴표·역슬래시·결합 문자·한글)
        for v in [
            "it's",
            "say \"hi\"",
            "a\\b",
            "e\u{301}",
            "\u{301}x",
            "한글",
            "\u{202e}",
        ] {
            assert_eq!(super::quoted(v), format!("{v:?}"), "{v:?}");
        }
        let short_list = CheckValue::List(vec!["a\"b".into(), "\u{1b}".into()]);
        let spec = BodyCheckSpec {
            path: Some("$.c".into()),
            op: CheckOp::OneOf,
            value: Some(short_list),
            ignore_case: false,
            trim: false,
        };
        assert_eq!(
            written_value(&spec, true),
            format!("{:?}", ["a\"b", "\u{1b}"])
        );
    }

    #[test]
    fn detail_false_has_no_text() {
        let f = run_with(
            &[prepared_of(r#"{path: $.code, op: eq, value: "x"}"#)],
            r#"{"code":"y"}"#,
            &[],
            false,
        )
        .unwrap();
        assert_eq!(f.line, 1);
        assert!(f.detail.is_none());
    }
}
