//! 스텝의 실패 응답 칸(`failure_fields`) — 실패한 응답 본문에서 고를 JSON 경로(코드·메시지) 모델과
//! 검사 (body-check B1, spec R1). 값을 뽑아 세는 일은 뒤 조각이 얹는다.

use std::fmt;
use std::sync::{Arc, OnceLock};

use serde::de::{self, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json_path::JsonPath;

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

/// 준비한(컴파일한) 경로. 값을 뽑는 조각(B1 다음 task)이 읽는다.
#[allow(dead_code)]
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

/// 스텝 목록(loop·if·parallel 안 포함)에 실패 응답 칸을 고른 http 스텝이 하나라도 있는가.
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
        }
    }
}

/// 칸을 고른 http 스텝(스텝 id, 칸)을 시나리오 순서로(loop 본문·if `then`→`elif`→`else`·parallel 분기 순).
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenario::Scenario;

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
}
