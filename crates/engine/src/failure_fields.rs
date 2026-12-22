//! 스텝의 실패 응답 칸(`failure_fields`) — 실패한 응답 본문에서 고를 JSON 경로(코드·메시지) 모델과
//! 검사 (body-check B1, spec R1), 실패한 응답 본문에서 고른 칸의 값을 관찰하기(spec R2).
//! 값을 세는 일은 집계(`aggregator`)가 얹는다.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::sync::{Arc, OnceLock};

use serde::de::{self, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;
use serde_json_path::JsonPath;

use crate::checks::cmp::BodyJson;
use crate::error::EngineError;
use crate::scenario::{HttpStep, Step};

/// 칸 하나가 값을 뽑는 곳. 지금은 JSON 경로(글자)뿐 — 맵 모양(헤더 등)은 나중 자리로 비워 둔다.
/// 손으로 쓴 직렬화다: derive하면 externally-tagged 맵 enum이 되어 글자 하나로 쓸 수 없다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldSource {
    JsonPath(String),
}

impl Serialize for FieldSource {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            FieldSource::JsonPath(p) => s.serialize_str(p),
        }
    }
}

impl<'de> Deserialize<'de> for FieldSource {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = FieldSource;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("JSON 경로 글자")
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<FieldSource, E> {
                Ok(FieldSource::JsonPath(v.to_string()))
            }
            fn visit_string<E: de::Error>(self, v: String) -> Result<FieldSource, E> {
                Ok(FieldSource::JsonPath(v))
            }
            fn visit_map<A: MapAccess<'de>>(self, _map: A) -> Result<FieldSource, A::Error> {
                Err(de::Error::custom("이 칸 모양은 아직 쓸 수 없습니다"))
            }
        }
        d.deserialize_any(V)
    }
}

/// 칸 자리 번호. 와이어·저장은 번호만 안다.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Code = 0,
    Message = 1,
}

impl Slot {
    pub fn wire(self) -> u32 {
        self as u32
    }

    pub fn label(self) -> &'static str {
        match self {
            Slot::Code => "코드",
            Slot::Message => "메시지",
        }
    }
}

/// 적힌 모양: `{ code: <경로>, message: <경로>? }`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct FailureFieldsSpec {
    pub code: FieldSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<FieldSource>,
}

/// 준비한(컴파일한) 경로 — [`observe`]가 읽는다.
pub(crate) struct PreparedFields {
    pub(crate) code: JsonPath,
    pub(crate) message: Option<JsonPath>,
}

type PreparedResult = Result<PreparedFields, (Slot, String)>;

/// 스텝의 실패 응답 칸. `PartialEq`·`Eq`·`Debug`·`Serialize`·`Deserialize`는 적힌 것(`spec`)만 본다.
/// `Clone`은 준비 칸(`Arc`)을 나눠 쓴다.
#[derive(Clone)]
pub struct FailureFields {
    spec: FailureFieldsSpec,
    prepared: Arc<OnceLock<PreparedResult>>,
}

impl FailureFields {
    pub fn new(spec: FailureFieldsSpec) -> Self {
        Self {
            spec,
            prepared: Arc::new(OnceLock::new()),
        }
    }

    pub fn spec(&self) -> &FailureFieldsSpec {
        &self.spec
    }

    /// 고른 칸을 자리 번호 순서(코드 → 메시지)로.
    pub fn slots(&self) -> impl Iterator<Item = (Slot, &FieldSource)> {
        std::iter::once((Slot::Code, &self.spec.code))
            .chain(self.spec.message.as_ref().map(|m| (Slot::Message, m)))
    }

    /// 준비한 것. 아직 없으면 그 자리에서 준비한다. `Err` = (잘못된 칸, 사유 글).
    pub(crate) fn prepared(&self) -> Result<&PreparedFields, (Slot, &str)> {
        self.prepared
            .get_or_init(|| prepare(&self.spec))
            .as_ref()
            .map_err(|(slot, reason)| (*slot, reason.as_str()))
    }
}

fn prepare(spec: &FailureFieldsSpec) -> PreparedResult {
    let one = |slot: Slot, src: &FieldSource| match src {
        FieldSource::JsonPath(p) => {
            crate::checks::compile_check_path(p).map_err(|reason| (slot, reason))
        }
    };
    let code = one(Slot::Code, &spec.code)?;
    let message = match &spec.message {
        None => None,
        Some(m) => Some(one(Slot::Message, m)?),
    };
    Ok(PreparedFields { code, message })
}

impl PartialEq for FailureFields {
    fn eq(&self, other: &Self) -> bool {
        self.spec == other.spec
    }
}

impl Eq for FailureFields {}

impl fmt::Debug for FailureFields {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("FailureFields").field(&self.spec).finish()
    }
}

impl Serialize for FailureFields {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.spec.serialize(s)
    }
}

impl<'de> Deserialize<'de> for FailureFields {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        FailureFieldsSpec::deserialize(d).map(FailureFields::new)
    }
}

/// http 스텝 하나의 칸 경로를 검사한다. 오류 글: 「실패 응답 칸 오류 — 스텝 「이름」(id) 코드 칸: 사유」.
pub(crate) fn prepare_http_fields(step: &HttpStep) -> Result<(), EngineError> {
    if let Some(ff) = &step.failure_fields {
        ff.prepared().map_err(|(slot, reason)| {
            EngineError::BodyCheckInvalid(format!(
                "실패 응답 칸 오류 — 스텝 「{}」({}) {} 칸: {reason}",
                step.name,
                step.id,
                slot.label()
            ))
        })?;
    }
    Ok(())
}

/// 스텝 목록(loop·if·parallel·흐름 안 포함)에 실패 응답 칸을 고른 http 스텝이 하나라도 있는가.
/// 준비 스텝은 호출자가 `Scenario::setup_steps()`로 따로 넘긴다.
pub fn steps_have_failure_fields(steps: &[Step]) -> bool {
    steps.iter().any(|step| match step {
        Step::Http(h) => h.failure_fields.is_some(),
        Step::Loop(l) => steps_have_failure_fields(&l.do_),
        Step::If(i) => {
            steps_have_failure_fields(&i.then_)
                || i.elif.iter().any(|e| steps_have_failure_fields(&e.then_))
                || steps_have_failure_fields(&i.else_)
        }
        Step::Parallel(p) => p
            .branches
            .iter()
            .any(|b| steps_have_failure_fields(&b.steps)),
        Step::Mix(m) => m.flows.iter().any(|f| steps_have_failure_fields(&f.steps)),
    })
}

fn walk<'a>(steps: &'a [Step], f: &mut dyn FnMut(&'a HttpStep)) {
    for step in steps {
        match step {
            Step::Http(h) => f(h),
            Step::Loop(l) => walk(&l.do_, f),
            Step::If(i) => {
                walk(&i.then_, f);
                for e in &i.elif {
                    walk(&e.then_, f);
                }
                walk(&i.else_, f);
            }
            Step::Parallel(p) => {
                for b in &p.branches {
                    walk(&b.steps, f);
                }
            }
            Step::Mix(m) => {
                for flow in &m.flows {
                    walk(&flow.steps, f);
                }
            }
        }
    }
}

/// 칸을 고른 http 스텝(스텝 id, 칸)을 시나리오 순서로(loop 본문·if `then`→`elif`→`else`·parallel 분기·흐름 순).
pub fn collect_failure_fields(steps: &[Step]) -> Vec<(&str, &FailureFields)> {
    let mut out = Vec::new();
    walk(steps, &mut |h| {
        if let Some(ff) = &h.failure_fields {
            out.push((h.id.as_str(), ff));
        }
    });
    out
}

/// 준비 스텝에는 실패 응답 칸을 둘 수 없다 — 첫 칸 든 스텝에서 거절한다.
pub(crate) fn reject_setup_failure_fields(steps: &[Step]) -> Result<(), EngineError> {
    let mut first: Option<&HttpStep> = None;
    walk(steps, &mut |h| {
        if first.is_none() && h.failure_fields.is_some() {
            first = Some(h);
        }
    });
    match first {
        None => Ok(()),
        Some(h) => Err(EngineError::BodyCheckInvalid(format!(
            "실패 응답 칸 오류 — 스텝 「{}」({}): 실패 응답 칸 모으기는 준비 스텝에서 아직 쓸 수 없습니다",
            h.name, h.id
        ))),
    }
}

/// 실패한 요청의 응답 본문 — executor가 그 요청이 실패했고 스텝에 칸이 있을 때만 싣는다(spec R2).
/// `Json`은 얕은 값(바깥만 푼 본문)이다. 값은 서버가 보낸 것이라 `Debug`는 갈래 이름만 찍는다.
#[derive(Clone)]
pub enum FailureBody {
    Json(Value),
    /// 본문을 JSON으로 읽지 못함.
    NotJson,
    /// 본문이 없음(보내기 실패·본문 읽기 실패).
    NoBody,
}

impl fmt::Debug for FailureBody {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            FailureBody::Json(_) => "Json(..)",
            FailureBody::NotJson => "NotJson",
            FailureBody::NoBody => "NoBody",
        })
    }
}

/// 칸에서 뽑은 값의 글자(L 코드포인트에서 자름). `Debug`는 글자 수만.
pub struct FieldText<'a> {
    pub text: &'a str,
    pub truncated: bool,
}

impl fmt::Debug for FieldText<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FieldText")
            .field("chars", &self.text.chars().count())
            .field("truncated", &self.truncated)
            .finish()
    }
}

/// 코드 칸의 결과 다섯 갈래 — 값 · 본문 없음 · JSON 아님 · 칸 없음 · 객체·배열·null.
#[derive(Debug)]
pub enum CodeObs<'a> {
    Value(FieldText<'a>),
    NoBody,
    NotJson,
    Missing,
    NotScalar,
}

/// 메시지 칸의 결과. 코드 칸이 값일 때만 본다 — 그 밖에는(메시지 칸이 없을 때도) `NotChosen`.
#[derive(Debug)]
pub enum MsgObs<'a> {
    NotChosen,
    Value(FieldText<'a>),
    /// 칸 없음·객체·배열·null 모두.
    NoMessage,
}

#[derive(Debug)]
pub struct FieldsObs<'a> {
    pub code: CodeObs<'a>,
    pub message: MsgObs<'a>,
}

/// 숫자 값의 글자를 쓰는 그릇. 정수는 스택(할당 없음), 소수는 `number_text`의 `String`.
/// 값 글자를 들므로 `Debug`는 길이만.
#[derive(Default)]
pub struct NumBuf(NumRepr);

#[derive(Default)]
enum NumRepr {
    #[default]
    Empty,
    /// 십진 글자가 `buf[start..]`에 있다(`u64::MAX`·`i64::MIN` 모두 20바이트).
    Int {
        buf: [u8; 20],
        start: u8,
    },
    Float(String),
}

impl NumBuf {
    pub fn new() -> Self {
        Self::default()
    }

    fn text(&self) -> &str {
        match &self.0 {
            NumRepr::Empty => "",
            NumRepr::Int { buf, start } => {
                std::str::from_utf8(&buf[usize::from(*start)..]).expect("십진 숫자 글자는 ASCII")
            }
            NumRepr::Float(s) => s,
        }
    }

    /// 정수를 십진 글자로(할당 없음).
    fn int(&mut self, neg: bool, mut mag: u64) -> &str {
        let mut buf = [0u8; 20];
        let mut i = buf.len();
        loop {
            i -= 1;
            buf[i] = b'0' + (mag % 10) as u8;
            mag /= 10;
            if mag == 0 {
                break;
            }
        }
        if neg {
            i -= 1;
            buf[i] = b'-';
        }
        self.0 = NumRepr::Int {
            buf,
            start: i as u8,
        };
        self.text()
    }

    /// JSON 숫자의 글자 — `checks::number::number_text`와 같은 글자.
    fn number(&mut self, n: &serde_json::Number) -> &str {
        if let Some(u) = n.as_u64() {
            return self.int(false, u);
        }
        if let Some(i) = n.as_i64() {
            return self.int(i < 0, i.unsigned_abs());
        }
        self.0 = NumRepr::Float(crate::checks::number::number_text(n));
        self.text()
    }
}

impl fmt::Debug for NumBuf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NumBuf")
            .field("len", &self.text().len())
            .finish()
    }
}

/// 값 하나의 글자. 객체·배열·`null`이면 `None`.
fn scalar_text<'a>(v: &'a Value, buf: &'a mut NumBuf) -> Option<&'a str> {
    match v {
        Value::String(s) => Some(s),
        Value::Number(n) => Some(buf.number(n)),
        Value::Bool(true) => Some("true"),
        Value::Bool(false) => Some("false"),
        Value::Null | Value::Array(_) | Value::Object(_) => None,
    }
}

/// 코드포인트 `max_chars`개에서 자른다(빌린 조각).
fn cut(text: &str, max_chars: u32) -> FieldText<'_> {
    match text.char_indices().nth(max_chars as usize) {
        Some((at, _)) => FieldText {
            text: &text[..at],
            truncated: true,
        },
        None => FieldText {
            text,
            truncated: false,
        },
    }
}

/// 읽은 응답 JSON에서 고른 칸의 값을 관찰한다. 찾기는 본문 검사 경로 줄과 같은 [`BodyJson::find`]
/// (얕은 값 → 없으면 안쪽 감싼 JSON까지 푼 사본). 숫자 글자는 `code_buf`·`msg_buf`에 쓴다.
/// 경로는 시나리오를 읽을 때 검사했다 — 준비가 실패한 칸이면 `Missing`.
pub fn observe<'a>(
    fields: &FailureFields,
    body: &'a BodyJson<'_>,
    max_chars: u32,
    code_buf: &'a mut NumBuf,
    msg_buf: &'a mut NumBuf,
) -> FieldsObs<'a> {
    let not_chosen = |code: CodeObs<'a>| FieldsObs {
        code,
        message: MsgObs::NotChosen,
    };
    let Ok(prep) = fields.prepared() else {
        debug_assert!(false, "실패 응답 칸 경로는 시나리오를 읽을 때 검사한다");
        return not_chosen(CodeObs::Missing);
    };
    let code = match body.find(&prep.code) {
        None => return not_chosen(CodeObs::Missing),
        Some(v) => match scalar_text(v, code_buf) {
            None => return not_chosen(CodeObs::NotScalar),
            Some(t) => cut(t, max_chars),
        },
    };
    let message = match &prep.message {
        None => MsgObs::NotChosen,
        Some(p) => match body.find(p).and_then(|v| scalar_text(v, msg_buf)) {
            Some(t) => MsgObs::Value(cut(t, max_chars)),
            None => MsgObs::NoMessage,
        },
    };
    FieldsObs {
        code: CodeObs::Value(code),
        message,
    }
}

/// executor가 넘긴 실패 본문의 관찰 — `Json`이면 그 값을 `json`에 옮겨 두고 [`observe`],
/// `NotJson`·`NoBody`면 그 갈래(메시지는 보지 않는다). 돌려준 관찰은 `json`의 값을 빌리므로
/// 호출자는 `json`을 관찰과 같이 둔다(`BodyJson`은 `!Sync` — `&BodyJson`을 `.await` 너머로 쥐지 말 것).
pub fn observe_failure<'a>(
    fields: &FailureFields,
    body: FailureBody,
    json: &'a mut Option<BodyJson<'static>>,
    max_chars: u32,
    code_buf: &'a mut NumBuf,
    msg_buf: &'a mut NumBuf,
) -> FieldsObs<'a> {
    let code = match body {
        FailureBody::Json(v) => {
            let bj: &'a BodyJson<'static> = json.insert(BodyJson::owned(v));
            return observe(fields, bj, max_chars, code_buf, msg_buf);
        }
        FailureBody::NotJson => CodeObs::NotJson,
        FailureBody::NoBody => CodeObs::NoBody,
    };
    FieldsObs {
        code,
        message: MsgObs::NotChosen,
    }
}

/// 보내지 않은 요청의 관찰 — 코드 = 본문 없음, 메시지는 보지 않는다(코드가 값이 아니므로).
pub fn not_sent_obs() -> FieldsObs<'static> {
    FieldsObs {
        code: CodeObs::NoBody,
        message: MsgObs::NotChosen,
    }
}

/// 값 사전·창 칸의 상한(spec R6). 할당에 없으면 [`FailureFieldLimits::DEFAULT`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FailureFieldLimits {
    /// 스텝·슬롯마다 사전에 드는 값 종류 수 K.
    pub max_values: u32,
    /// 값 길이 L(코드포인트).
    pub max_chars: u32,
}

impl FailureFieldLimits {
    /// 두 상한이 받는 범위(설정 등록부·부하기의 할당 묶기가 함께 쓴다) — 메모리가 K × 4L에 묶이는 근거.
    pub const MIN: u32 = 1;
    pub const MAX: u32 = 1_000;
    pub const DEFAULT: Self = Self {
        max_values: 100,
        max_chars: 200,
    };
}

impl Default for FailureFieldLimits {
    /// `Aggregator`가 `Default`를 derive한다 — 0·0이면 사전이 늘 차 있게 된다.
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// 사전에 새로 들어간 값 하나 — 부하기는 같은 (스텝, 슬롯, 번호)를 한 번만 내보낸다.
/// 값 글자를 들므로 `Debug`는 번호와 글자 수만.
#[derive(Clone, PartialEq, Eq)]
pub struct FailureFieldValue {
    pub step_id: String,
    pub slot: Slot,
    pub id: u32,
    pub text: Arc<str>,
    pub truncated: bool,
}

impl fmt::Debug for FailureFieldValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FailureFieldValue")
            .field("step_id", &self.step_id)
            .field("slot", &self.slot)
            .field("id", &self.id)
            .field("chars", &self.text.chars().count())
            .field("truncated", &self.truncated)
            .finish()
    }
}

/// 코드 번호 칸의 「처음 받은 메시지」.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MsgRef {
    /// 메시지 사전 번호.
    Id(u32),
    /// 메시지 칸이 값을 뽑지 못함.
    NoMessage,
    /// 메시지 사전이 차서 기록하지 못함.
    Unrecorded,
}

/// 창 하나에서 코드 번호 하나의 칸.
pub struct CodeCell {
    pub count: u64,
    /// `None` = 메시지 칸을 고르지 않음.
    pub first_message: Option<MsgRef>,
    /// 그 창에서 처음 것과 다른 메시지가 나왔는가.
    pub varies: bool,
    /// 처음 메시지가 `Unrecorded`일 때 그 (잘린 글자, 잘림 여부) — 사전 키와 같은 모양.
    /// 같은 창의 뒤 메시지와 비교만 하고 와이어로 보내지 않는다.
    unrecorded_first: Option<(Box<str>, bool)>,
}

impl CodeCell {
    fn new(m: Option<MsgRef>, text: Option<&FieldText<'_>>) -> Self {
        Self {
            count: 1,
            first_message: m,
            varies: false,
            unrecorded_first: match m {
                Some(MsgRef::Unrecorded) => text.map(|t| (Box::from(t.text), t.truncated)),
                _ => None,
            },
        }
    }

    /// 같은 코드의 다음 메시지(`text` = `Unrecorded`일 때 그 글자와 잘림 여부).
    fn add(&mut self, m: Option<MsgRef>, text: Option<&FieldText<'_>>) {
        self.count += 1;
        if self.varies {
            return;
        }
        self.varies = match (self.first_message, m) {
            (None, None) => false,
            (Some(MsgRef::Id(a)), Some(MsgRef::Id(b))) => a != b,
            (Some(MsgRef::NoMessage), Some(MsgRef::NoMessage)) => false,
            (Some(MsgRef::Unrecorded), Some(MsgRef::Unrecorded)) => {
                self.unrecorded_first.as_ref().map(|(t, cut)| (&**t, *cut))
                    != text.map(|t| (t.text, t.truncated))
            }
            // 사전에 없는 값은 사전의 어느 값과도, 「메시지 없음」과도 다르다.
            _ => true,
        };
    }
}

impl fmt::Debug for CodeCell {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CodeCell")
            .field("count", &self.count)
            .field("first_message", &self.first_message)
            .field("varies", &self.varies)
            .field(
                "unrecorded_first_chars",
                &self
                    .unrecorded_first
                    .as_ref()
                    .map(|(t, _)| t.chars().count()),
            )
            .finish()
    }
}

/// 칸을 고른 스텝의 창 하나(스텝 × 초) — 그 창의 첫 실패 때 만든다.
/// 불변식: Σ `codes[].count` + `no_body` + `not_json` + `missing` + `not_scalar` + `other` = 창 `error_count`.
#[derive(Debug, Default)]
pub struct WindowFields {
    pub codes: BTreeMap<u32, CodeCell>,
    pub no_body: u64,
    pub not_json: u64,
    pub missing: u64,
    pub not_scalar: u64,
    /// 코드 사전이 차서 번호를 받지 못한 값.
    pub other: u64,
}

/// 슬롯 하나의 값 사전(값 → 부하기 안 번호). 키 = (잘린 글자, 잘림 여부).
#[derive(Default)]
struct Dict {
    /// `[잘림 거짓, 잘림 참]`.
    by_text: [HashMap<Arc<str>, u32>; 2],
    len: u32,
}

enum Lookup {
    Known(u32),
    Added(u32, Arc<str>),
    Full,
}

impl Dict {
    fn lookup(&mut self, t: &FieldText<'_>, max_values: u32) -> Lookup {
        let map = &mut self.by_text[usize::from(t.truncated)];
        if let Some(&id) = map.get(t.text) {
            return Lookup::Known(id);
        }
        if self.len >= max_values {
            return Lookup::Full;
        }
        let id = self.len;
        let text: Arc<str> = Arc::from(t.text);
        map.insert(text.clone(), id);
        self.len += 1;
        Lookup::Added(id, text)
    }
}

impl fmt::Debug for Dict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Dict").field("len", &self.len).finish()
    }
}

#[derive(Debug, Default)]
struct StepDicts {
    code: Dict,
    message: Dict,
}

/// 부하기의 값 사전 전부 + 아직 내보내지 않은 새 항목. `Aggregator` 안에 산다.
#[derive(Debug, Default)]
pub(crate) struct FieldDicts {
    pub(crate) limits: FailureFieldLimits,
    steps: HashMap<String, StepDicts>,
    pending: Vec<FailureFieldValue>,
}

impl FieldDicts {
    /// 실패 요청 하나의 관찰을 사전과 창 칸에 센다(잠금 안 — 사전 찾기와 메시지 비교만).
    pub(crate) fn count(&mut self, step_id: &str, obs: FieldsObs<'_>, w: &mut WindowFields) {
        let branch = match obs.code {
            CodeObs::Value(t) => {
                self.count_value(step_id, t, &obs.message, w);
                return;
            }
            CodeObs::NoBody => &mut w.no_body,
            CodeObs::NotJson => &mut w.not_json,
            CodeObs::Missing => &mut w.missing,
            CodeObs::NotScalar => &mut w.not_scalar,
        };
        *branch += 1;
    }

    fn count_value(
        &mut self,
        step_id: &str,
        code: FieldText<'_>,
        message: &MsgObs<'_>,
        w: &mut WindowFields,
    ) {
        let max = self.limits.max_values;
        // 아는 스텝은 찾기 한 번(스텝 id 글자 할당 없음), 처음 본 스텝만 넣는다.
        if let Some(sd) = self.steps.get_mut(step_id) {
            return count_in(sd, &mut self.pending, max, step_id, code, message, w);
        }
        let sd = self.steps.entry(step_id.to_string()).or_default();
        count_in(sd, &mut self.pending, max, step_id, code, message, w);
    }

    pub(crate) fn take_pending(&mut self) -> Vec<FailureFieldValue> {
        std::mem::take(&mut self.pending)
    }
}

/// 스텝 하나의 사전에서 코드·메시지 번호를 찾고(새 값은 `pending`에) 창 칸을 갱신한다.
fn count_in(
    sd: &mut StepDicts,
    pending: &mut Vec<FailureFieldValue>,
    max: u32,
    step_id: &str,
    code: FieldText<'_>,
    message: &MsgObs<'_>,
    w: &mut WindowFields,
) {
    let code_id = match sd.code.lookup(&code, max) {
        Lookup::Known(id) => id,
        Lookup::Added(id, text) => {
            pending.push(FailureFieldValue {
                step_id: step_id.to_string(),
                slot: Slot::Code,
                id,
                text,
                truncated: code.truncated,
            });
            id
        }
        Lookup::Full => {
            w.other += 1;
            return;
        }
    };
    let (m, unrecorded_text) = match message {
        MsgObs::NotChosen => (None, None),
        MsgObs::NoMessage => (Some(MsgRef::NoMessage), None),
        MsgObs::Value(t) => match sd.message.lookup(t, max) {
            Lookup::Known(id) => (Some(MsgRef::Id(id)), None),
            Lookup::Added(id, text) => {
                pending.push(FailureFieldValue {
                    step_id: step_id.to_string(),
                    slot: Slot::Message,
                    id,
                    text,
                    truncated: t.truncated,
                });
                (Some(MsgRef::Id(id)), None)
            }
            Lookup::Full => (Some(MsgRef::Unrecorded), Some(t)),
        },
    };
    match w.codes.entry(code_id) {
        std::collections::btree_map::Entry::Vacant(e) => {
            e.insert(CodeCell::new(m, unrecorded_text));
        }
        std::collections::btree_map::Entry::Occupied(mut e) => {
            e.get_mut().add(m, unrecorded_text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenario::Scenario;

    #[test]
    fn limits_range_constants() {
        assert_eq!(FailureFieldLimits::MIN, 1);
        assert_eq!(FailureFieldLimits::MAX, 1_000);
        const {
            assert!(FailureFieldLimits::DEFAULT.max_values >= FailureFieldLimits::MIN);
            assert!(FailureFieldLimits::DEFAULT.max_values <= FailureFieldLimits::MAX);
            assert!(FailureFieldLimits::DEFAULT.max_chars >= FailureFieldLimits::MIN);
            assert!(FailureFieldLimits::DEFAULT.max_chars <= FailureFieldLimits::MAX);
        }
    }

    fn http(id: &str, with: bool) -> String {
        let ff = if with {
            "\n  failure_fields: { code: $.code }"
        } else {
            ""
        };
        format!(
            "- id: \"{id}\"\n  name: s{id}\n  type: http\n  request:\n    method: GET\n    url: \"http://x/\"{ff}\n"
        )
    }

    fn indent(s: &str, n: usize) -> String {
        s.lines()
            .map(|l| format!("{}{l}\n", " ".repeat(n)))
            .collect()
    }

    fn sc(steps: &str) -> Scenario {
        Scenario::from_yaml(&format!("version: 1\nname: t\nsteps:\n{steps}")).unwrap()
    }

    fn loop_of(inner: &str) -> String {
        format!(
            "- id: \"L1\"\n  name: L\n  type: loop\n  repeat: 1\n  do:\n{}",
            indent(inner, 4)
        )
    }

    fn if_of(then: &str, els: &str) -> String {
        format!(
            "- id: \"I1\"\n  name: I\n  type: if\n  cond: {{ left: \"1\", op: eq, right: \"1\" }}\n  then:\n{}  else:\n{}",
            indent(then, 4),
            indent(els, 4)
        )
    }

    fn par_of(a: &str, b: &str) -> String {
        format!(
            "- id: \"P1\"\n  name: P\n  type: parallel\n  branches:\n    - name: a\n      steps:\n{}    - name: b\n      steps:\n{}",
            indent(a, 8),
            indent(b, 8)
        )
    }

    fn mix_of(inner: &str) -> String {
        format!(
            "- id: \"M1\"\n  name: M\n  type: mix\n  flows:\n    - name: a\n      steps:\n{}",
            indent(inner, 8)
        )
    }

    #[test]
    fn steps_have_failure_fields_walks_nested() {
        assert!(!steps_have_failure_fields(&sc(&http("H1", false)).steps));
        assert!(steps_have_failure_fields(&sc(&http("H1", true)).steps));
        assert!(!steps_have_failure_fields(
            &sc(&loop_of(&http("H1", false))).steps
        ));
        assert!(steps_have_failure_fields(
            &sc(&loop_of(&http("H1", true))).steps
        ));
        assert!(!steps_have_failure_fields(
            &sc(&if_of(&http("H1", false), &http("H2", false))).steps
        ));
        assert!(steps_have_failure_fields(
            &sc(&if_of(&http("H1", false), &http("H2", true))).steps
        ));
        assert!(!steps_have_failure_fields(
            &sc(&par_of(&http("H1", false), &http("H2", false))).steps
        ));
        assert!(steps_have_failure_fields(
            &sc(&par_of(&http("H1", false), &http("H2", true))).steps
        ));
        assert!(!steps_have_failure_fields(
            &sc(&mix_of(&http("H1", false))).steps
        ));
        assert!(steps_have_failure_fields(
            &sc(&mix_of(&http("H1", true))).steps
        ));
    }

    #[test]
    fn collect_failure_fields_in_scenario_order() {
        let y = format!(
            "{}{}{}{}",
            http("A1", true),
            loop_of(&http("A2", true)),
            if_of(&http("A3", true), &http("A4", true)),
            par_of(&http("A5", true), &(http("A6", false) + &http("A7", true)))
        );
        let s = sc(&y);
        let ids: Vec<&str> = collect_failure_fields(&s.steps)
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        assert_eq!(ids, ["A1", "A2", "A3", "A4", "A5", "A7"]);
    }

    #[test]
    fn slots_and_labels() {
        let f = FailureFields::new(FailureFieldsSpec {
            code: FieldSource::JsonPath("$.c".into()),
            message: Some(FieldSource::JsonPath("$.m".into())),
        });
        let s: Vec<_> = f.slots().map(|(s, _)| (s.wire(), s.label())).collect();
        assert_eq!(s, [(0, "코드"), (1, "메시지")]);
    }

    fn ff(code: &str, message: Option<&str>) -> FailureFields {
        FailureFields::new(FailureFieldsSpec {
            code: FieldSource::JsonPath(code.into()),
            message: message.map(|m| FieldSource::JsonPath(m.into())),
        })
    }

    /// 코드 칸 `$.code`(메시지 없음)의 관찰을 (글자, 잘림) 또는 갈래 이름으로.
    fn code_of(body: Value, max_chars: u32) -> Result<(String, bool), &'static str> {
        let f = ff("$.code", None);
        let j = BodyJson::owned(body);
        let (mut a, mut b) = (NumBuf::new(), NumBuf::new());
        match observe(&f, &j, max_chars, &mut a, &mut b).code {
            CodeObs::Value(t) => Ok((t.text.to_string(), t.truncated)),
            CodeObs::NoBody => Err("NoBody"),
            CodeObs::NotJson => Err("NotJson"),
            CodeObs::Missing => Err("Missing"),
            CodeObs::NotScalar => Err("NotScalar"),
        }
    }

    fn val(s: &str) -> Result<(String, bool), &'static str> {
        Ok((s.to_string(), false))
    }

    #[test]
    fn observe_string_value() {
        assert_eq!(
            code_of(serde_json::json!({"code": "E1001"}), 200),
            val("E1001")
        );
    }

    #[test]
    fn observe_integers_match_number_text() {
        use crate::checks::number::number_text;
        for raw in [
            "1001",
            "-5",
            "0",
            "18446744073709551615",
            "-9223372036854775808",
        ] {
            let body: Value = serde_json::from_str(&format!(r#"{{"code":{raw}}}"#)).unwrap();
            let Value::Number(n) = &body["code"] else {
                panic!("숫자")
            };
            let want = number_text(n);
            assert_eq!(want, raw);
            assert_eq!(code_of(body.clone(), 200), val(&want), "{raw}");
        }
        assert_eq!(u64::MAX.to_string(), "18446744073709551615");
    }

    #[test]
    fn observe_floats_match_number_text() {
        use crate::checks::number::number_text;
        for raw in ["1.5", "1e21", "-0.000001", "100.0"] {
            let body: Value = serde_json::from_str(&format!(r#"{{"code":{raw}}}"#)).unwrap();
            let Value::Number(n) = &body["code"] else {
                panic!("숫자")
            };
            let want = number_text(n);
            assert_eq!(code_of(body.clone(), 200), val(&want), "{raw}");
        }
        assert_eq!(code_of(serde_json::json!({"code": 1.5}), 200), val("1.5"));
        assert_eq!(
            code_of(serde_json::from_str(r#"{"code":1e21}"#).unwrap(), 200),
            val("1e+21")
        );
    }

    #[test]
    fn observe_bool_and_not_scalar_and_missing() {
        assert_eq!(code_of(serde_json::json!({"code": true}), 200), val("true"));
        assert_eq!(
            code_of(serde_json::json!({"code": false}), 200),
            val("false")
        );
        for v in [
            serde_json::json!(null),
            serde_json::json!({}),
            serde_json::json!([]),
        ] {
            assert_eq!(
                code_of(serde_json::json!({ "code": v }), 200),
                Err("NotScalar")
            );
        }
        assert_eq!(
            code_of(serde_json::json!({"other": 1}), 200),
            Err("Missing")
        );
    }

    #[test]
    fn observe_finds_inside_wrapped_json_text() {
        // 본문 검사 경로 줄과 같은 찾기 — 얕은 값에 없으면 안쪽 감싼 JSON까지 푼다.
        let f = ff("$.data.code", None);
        let j = BodyJson::owned(serde_json::json!({"data": "{\"code\":\"E9\"}"}));
        let (mut a, mut b) = (NumBuf::new(), NumBuf::new());
        match observe(&f, &j, 200, &mut a, &mut b).code {
            CodeObs::Value(t) => assert_eq!((t.text, t.truncated), ("E9", false)),
            other => panic!("값이어야 한다: {other:?}"),
        }
    }

    #[test]
    fn observe_truncates_at_code_points() {
        assert_eq!(
            code_of(serde_json::json!({"code": "가나다"}), 3),
            val("가나다")
        );
        assert_eq!(
            code_of(serde_json::json!({"code": "가나다라"}), 3),
            Ok(("가나다".to_string(), true))
        );
        // 숫자도 같은 규칙.
        assert_eq!(
            code_of(serde_json::json!({"code": 12345}), 3),
            Ok(("123".to_string(), true))
        );
    }

    #[test]
    fn observe_message_rules() {
        let f = ff("$.code", Some("$.message"));
        let (mut a, mut b) = (NumBuf::new(), NumBuf::new());
        // 코드 값 + 메시지 값.
        let j = BodyJson::owned(serde_json::json!({"code": "E1", "message": "잘못된 요청"}));
        let o = observe(&f, &j, 200, &mut a, &mut b);
        assert!(matches!(o.code, CodeObs::Value(_)));
        match o.message {
            MsgObs::Value(t) => assert_eq!((t.text, t.truncated), ("잘못된 요청", false)),
            other => panic!("{other:?}"),
        }
        // 코드 값 + 메시지 없음·null·객체·배열 → NoMessage.
        for m in [
            None,
            Some(serde_json::json!(null)),
            Some(serde_json::json!({})),
            Some(serde_json::json!([1])),
        ] {
            let mut body = serde_json::json!({"code": "E1"});
            if let Some(m) = m {
                body["message"] = m;
            }
            let j = BodyJson::owned(body);
            let (mut a, mut b) = (NumBuf::new(), NumBuf::new());
            let o = observe(&f, &j, 200, &mut a, &mut b);
            assert!(matches!(o.message, MsgObs::NoMessage), "{:?}", o.message);
        }
        // 숫자 메시지는 메시지 그릇에.
        let j = BodyJson::owned(serde_json::json!({"code": 7, "message": 42}));
        let (mut a, mut b) = (NumBuf::new(), NumBuf::new());
        let o = observe(&f, &j, 200, &mut a, &mut b);
        match (o.code, o.message) {
            (CodeObs::Value(c), MsgObs::Value(m)) => assert_eq!((c.text, m.text), ("7", "42")),
            other => panic!("{other:?}"),
        }
        // 코드 칸 없음 → 메시지는 보지 않는다.
        let j = BodyJson::owned(serde_json::json!({"message": "x"}));
        let (mut a, mut b) = (NumBuf::new(), NumBuf::new());
        let o = observe(&f, &j, 200, &mut a, &mut b);
        assert!(matches!(o.code, CodeObs::Missing));
        assert!(matches!(o.message, MsgObs::NotChosen));
        // 코드가 객체 → 메시지는 보지 않는다.
        let j = BodyJson::owned(serde_json::json!({"code": {}, "message": "x"}));
        let (mut a, mut b) = (NumBuf::new(), NumBuf::new());
        let o = observe(&f, &j, 200, &mut a, &mut b);
        assert!(matches!(o.code, CodeObs::NotScalar));
        assert!(matches!(o.message, MsgObs::NotChosen));
        // 메시지 칸을 고르지 않으면 NotChosen.
        let f1 = ff("$.code", None);
        let j = BodyJson::owned(serde_json::json!({"code": "E1", "message": "x"}));
        let (mut a, mut b) = (NumBuf::new(), NumBuf::new());
        let o = observe(&f1, &j, 200, &mut a, &mut b);
        assert!(matches!(o.message, MsgObs::NotChosen));
    }

    #[test]
    fn not_sent_is_no_body_without_message() {
        let o = not_sent_obs();
        assert!(matches!(o.code, CodeObs::NoBody));
        assert!(matches!(o.message, MsgObs::NotChosen));
    }

    #[test]
    fn observe_integer_does_not_allocate() {
        let f = ff("$.code", Some("$.message"));
        let j =
            BodyJson::owned(serde_json::json!({"code": -1001, "message": 18446744073709551615u64}));
        let (mut a, mut b) = (NumBuf::new(), NumBuf::new());
        let o = observe(&f, &j, 200, &mut a, &mut b);
        assert!(matches!(o.code, CodeObs::Value(_)));
        assert!(
            matches!(a.0, NumRepr::Int { .. }),
            "정수 코드는 String을 쓰지 않는다"
        );
        assert!(matches!(b.0, NumRepr::Int { .. }), "정수 메시지도");
        assert_eq!((a.text(), b.text()), ("-1001", "18446744073709551615"));
        // 소수는 number_text의 String.
        let j = BodyJson::owned(serde_json::json!({"code": 1.5}));
        let (mut a, mut b) = (NumBuf::new(), NumBuf::new());
        let _ = observe(&f, &j, 200, &mut a, &mut b);
        assert!(matches!(a.0, NumRepr::Float(_)));
    }

    #[test]
    fn failure_body_slot_is_one_pointer() {
        // `ExecOutcome.failure_body`는 8 B(성공이면 `None`, 할당 없음) — spec R2.
        assert_eq!(
            std::mem::size_of::<Option<Box<FailureBody>>>(),
            std::mem::size_of::<usize>()
        );
    }

    #[test]
    fn debug_hides_observed_text() {
        let secret = "SECRET-7731";
        let mut buf = NumBuf::new();
        buf.int(false, 987_654_321);
        let dbg = format!("{buf:?}");
        assert!(!dbg.contains("987654321"), "{dbg}");
        let t = FieldText {
            text: secret,
            truncated: false,
        };
        let dbg = format!("{t:?}");
        assert!(!dbg.contains(secret), "{dbg}");
        let obs = FieldsObs {
            code: CodeObs::Value(FieldText {
                text: secret,
                truncated: true,
            }),
            message: MsgObs::Value(FieldText {
                text: secret,
                truncated: false,
            }),
        };
        let dbg = format!("{obs:?}");
        assert!(!dbg.contains(secret), "{dbg}");
        let fb = FailureBody::Json(serde_json::json!({"code": secret}));
        let dbg = format!("{fb:?}");
        assert_eq!(dbg, "Json(..)");
        assert_eq!(format!("{:?}", FailureBody::NotJson), "NotJson");
        assert_eq!(format!("{:?}", FailureBody::NoBody), "NoBody");
    }
}
