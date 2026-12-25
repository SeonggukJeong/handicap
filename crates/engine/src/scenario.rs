use serde::de::{self, MapAccess, Visitor};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;
use std::fmt;

use crate::checks::BodyCheck;
use crate::error::{EngineError, Result};
use crate::extract_path::ExtractPath;
use crate::genvars::VarDecl;
use crate::pacing::ThinkTime;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    pub version: u32,
    pub name: String,
    #[serde(default)]
    pub variables: BTreeMap<String, VarDecl>,
    #[serde(default = "default_cookie_jar")]
    pub cookie_jar: CookieJarMode,
    /// 시나리오 기본 think time. http 스텝에 `think_time`이 없으면 이 값을 상속하고,
    /// `{min_ms: 0, max_ms: 0}`이면 그 스텝만 대기 없음, 값이 있으면 override.
    /// **parallel 분기 서브트리에는 적용되지 않는다** — runner/trace의 Parallel arm이
    /// 분기 재귀에 `None`을 넘겨 구조적으로 강제한다(분기 = 동시 리소스 로딩이라 사람의
    /// 대기가 낄 자리가 아니고, 그룹/페이지 레이턴시 지표가 수면만큼 오염된다 — ADR-0033).
    /// 분기 스텝에 **명시된** `think_time`은 지금처럼 적용된다.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_think_time: Option<ThinkTime>,
    /// 팀 공유용 메모(2026-07-24 scenario-notes). 운반-전용 — 실행 경로(runner/trace/
    /// 템플릿)는 이 값을 읽지 않는다. 없으면 직렬화 생략(기존 YAML byte-identical).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// VU당 한 번 실행하는 준비 구간(http 스텝만). 없으면 직렬화 생략.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup: Option<SetupSection>,
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetupSection {
    #[serde(deserialize_with = "de_http_only_steps")]
    pub steps: Vec<Step>,
}

fn de_http_only_steps<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Vec<Step>, D::Error> {
    let steps = Vec::<Step>::deserialize(d)?;
    if let Some(bad) = steps.iter().find(|s| !matches!(s, Step::Http(_))) {
        return Err(de::Error::custom(format!(
            "setup.steps: only http steps are allowed (step {})",
            bad.id()
        )));
    }
    Ok(steps)
}

fn default_cookie_jar() -> CookieJarMode {
    CookieJarMode::Auto
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum CookieJarMode {
    Auto,
    Off,
}

/// A scenario step. Internally-tagged on `type` so the YAML shape is
/// `{type: http, ...}` / `{type: loop, ...}` — matching the UI wire format and
/// ADR-0020. Internal tagging round-trips in serde_yaml 0.9 (proven by the
/// `Extract` enum, Slice 4). NOTE: serde does not enforce `deny_unknown_fields`
/// through internal tagging, so the engine is lenient about unknown fields
/// inside a step; the UI Zod schema (`ui/src/scenario/model.ts`) is the strict
/// authoring gate. `do_` is `Vec<Step>` (not `Vec<HttpStep>`) so the engine
/// supports nesting for free; single-level is enforced UI-side for Slice 7.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Step {
    Http(HttpStep),
    Loop(LoopStep),
    If(IfStep),
    Parallel(ParallelStep),
    Mix(MixStep),
}

impl Step {
    pub fn id(&self) -> &str {
        match self {
            Step::Http(h) => &h.id,
            Step::Loop(l) => &l.id,
            Step::If(i) => &i.id,
            Step::Parallel(p) => &p.id,
            Step::Mix(m) => &m.id,
        }
    }
    pub fn name(&self) -> &str {
        match self {
            Step::Http(h) => &h.name,
            Step::Loop(l) => &l.name,
            Step::If(i) => &i.name,
            Step::Parallel(p) => &p.name,
            Step::Mix(m) => &m.name,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct HttpStep {
    pub id: String,
    pub name: String,
    pub request: Request,
    #[serde(default)]
    pub assert: Vec<Assertion>,
    #[serde(default)]
    pub extract: Vec<Extract>,
    /// Per-step total request timeout (seconds), overriding the run-level
    /// `http_timeout`. Absent → use the client default. Authoring-validated
    /// (1..=600) UI-side; the executor ignores `Some(0)` (lenient).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_seconds: Option<u32>,
    /// Per-step think time: pause AFTER this step's request runs (every time the
    /// step executes — per loop repeat, per chosen if-branch). Absent → no pause.
    /// Randomness uses the run-level `Profile.think_seed` (RNG threaded by the
    /// interpreter). Authoring-validated (min<=max<=600000) UI-side; engine lenient.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub think_time: Option<ThinkTime>,
    /// 응답 본문 글자 인코딩 직접 지정(`utf-8` | `euc-kr`). 없으면 자동 판단
    /// (`charset` 모듈). 본문 검사·미리 실행 화면에만 쓰이고 값 추출은 바뀌지 않는다.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response_charset: Option<crate::charset::ResponseCharset>,
    /// 실패한 응답 본문에서 고를 칸(코드·메시지 JSON 경로). 없으면 모으지 않는다.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_fields: Option<crate::failure_fields::FailureFields>,
}

impl HttpStep {
    /// 본문 검사 줄(`assert`의 `body:`)을 적힌 순서대로.
    pub fn body_checks(&self) -> impl Iterator<Item = &BodyCheck> {
        self.assert.iter().filter_map(|a| match a {
            Assertion::Body(b) => Some(b),
            Assertion::Status(_) => None,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct LoopStep {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat: Option<u32>,
    #[serde(rename = "do")]
    pub do_: Vec<Step>,
    #[serde(rename = "while", default, skip_serializing_if = "Option::is_none")]
    pub while_: Option<Condition>,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub keep_think: bool,
}

fn default_true() -> bool {
    true
}

fn is_true(b: &bool) -> bool {
    *b
}

impl LoopStep {
    /// while 없는 loop의 반복 횟수: repeat.unwrap_or(1)
    pub fn plain_repeat(&self) -> u32 {
        self.repeat.unwrap_or(1)
    }

    /// while 있는 loop의 최대 회차: repeat.map(|n| n.max(1)). None = 무제한
    pub fn max_passes(&self) -> Option<u32> {
        self.repeat.map(|n| n.max(1))
    }

    /// while이 있고 keep_think가 true
    pub fn keeps_think(&self) -> bool {
        self.while_.is_some() && self.keep_think
    }
}

/// Branch control-flow node. `then` runs when `cond` is true; otherwise the first
/// `elif` whose cond is true runs; otherwise `else` (a top-level catch-all). The
/// engine type uses `Vec<Step>` for free nesting (single-level / mutual-1-level is
/// the UI Zod gate — 9b/9c), same as `LoopStep.do_`. Per-variant
/// `deny_unknown_fields` (internal `type` tag does not enforce it — engine CLAUDE.md).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct IfStep {
    pub id: String,
    pub name: String,
    pub cond: Condition,
    #[serde(rename = "then")]
    pub then_: Vec<Step>,
    #[serde(default)]
    pub elif: Vec<ElifBranch>,
    #[serde(rename = "else", default)]
    pub else_: Vec<Step>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ElifBranch {
    pub cond: Condition,
    #[serde(rename = "then")]
    pub then_: Vec<Step>,
}

/// Concurrent fan-out node. All `branches` run at once within one VU (shared
/// cookie jar / client, ADR-0018); the node completes when all finish (wait-all).
/// Like `LoopStep`/`IfStep` this is a plain-derive struct variant (round-trips in
/// serde_yaml 0.9; NOT a map-shape manual-serde enum). `Vec<Step>` per branch for
/// free nesting (single-level / top-level-only is the UI Zod gate). ADR-0033.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ParallelStep {
    pub id: String,
    pub name: String,
    pub branches: Vec<Branch>,
}

/// One lane of a `ParallelStep`. `name` is the namespace key for this branch's
/// outputs (`{{name.var}}` downstream) — required, unique within the node (UI Zod).
/// No `id` (like `ElifBranch`): the branch is a label/group, its http children
/// carry the metric ids.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Branch {
    pub name: String,
    pub steps: Vec<Step>,
}

/// 흐름 나누기(ADR-0073): 한 번의 시나리오 반복은 `flows` 중 하나만 지난다.
/// 맨 위 본 스텝에만, 시나리오에 하나만(`mix::validate_main_steps`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct MixStep {
    pub id: String,
    pub name: String,
    pub flows: Vec<Flow>,
}

/// `MixStep`의 흐름 하나. `name`은 그 노드 안에서 서로 다르다. `Branch`처럼 id가 없다.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Flow {
    pub name: String,
    pub steps: Vec<Step>,
}

impl Branch {
    /// Variable names this branch declares as extract outputs. The parallel merge
    /// namespaces exactly these keys (key-origin, not value-diff — a branch that
    /// re-extracts a parent's value is still exposed; design §3.2).
    ///
    /// Recurses into nested `Loop`(`do`) and `If`(`then`/`elif[].then`/`else`) so
    /// extracts inside a branch's control-flow subtree are found, not just its
    /// top-level `Http` steps. Deliberately does **not** recurse into a nested
    /// `Parallel` — that would need multi-layer `{{B.inner.v}}` namespacing, out of
    /// scope (spec §3.2; `parallel_var_scope` task-1-brief).
    ///
    /// The returned `Vec` is a **multiset**, not a deduped set: the same name
    /// declared in two `if` arms, or in both a top-level `Http` and a nested
    /// `Loop`, yields duplicate entries. Both current callers
    /// (`runner.rs`/`trace.rs` Parallel-arm merge) insert each into a
    /// `BTreeMap<String, String>` keyed by the namespaced `"{branch}.{name}"`,
    /// so duplicates are idempotent today — a future caller that counts or
    /// zips this `Vec` instead of just inserting would be surprised.
    ///
    /// Because recursion covers **every** `If` arm regardless of which one
    /// actually executes, the exposed key set can include a name declared only
    /// in an `elif`/`else` arm that did **not** run. `branch_vars` (the callers'
    /// per-branch scope) starts as a clone of the parent scope, so if that name
    /// already existed upstream, the un-taken arm's declaration still makes it
    /// a merge *candidate* and it surfaces as `{branch}.{name}` carrying the
    /// **parent's** value (not re-extracted); if the name didn't exist upstream
    /// either, the candidate is silently absent (no `branch_vars.get` hit). This
    /// extends the documented key-origin rule above (key-origin, not
    /// value-diff) — not a regression — but only the "branch re-extracts a
    /// parent's value" case was previously written down here.
    pub fn output_var_names(&self) -> Vec<&str> {
        let mut out = Vec::new();
        collect_output_var_names(&self.steps, &mut out);
        out
    }
}

/// Walker shared by [`Branch::output_var_names`] — see that method's doc for the
/// recursion rules (Loop/If yes, `mix`는 모든 흐름으로 내려감, nested Parallel no).
fn collect_output_var_names<'a>(steps: &'a [Step], out: &mut Vec<&'a str>) {
    for s in steps {
        match s {
            Step::Http(h) => {
                for e in &h.extract {
                    out.push(e.var());
                }
            }
            Step::Loop(l) => collect_output_var_names(&l.do_, out),
            Step::If(i) => {
                collect_output_var_names(&i.then_, out);
                for elif in &i.elif {
                    collect_output_var_names(&elif.then_, out);
                }
                collect_output_var_names(&i.else_, out);
            }
            Step::Parallel(_) => {}
            Step::Mix(m) => {
                for f in &m.flows {
                    collect_output_var_names(&f.steps, out);
                }
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub method: HttpMethod,
    pub url: String,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    #[serde(default)]
    pub body: Option<Body>,
    /// Authoring-only "disabled" rows persisted in the scenario YAML. The
    /// executor NEVER reads this — disabled headers/form fields are kept here
    /// (not in `headers`/`body`) so they survive reload but are not sent during
    /// a run. Empty → omitted on serialize (byte-identical to pre-feature YAML).
    #[serde(default, skip_serializing_if = "DisabledRows::is_empty")]
    pub disabled: DisabledRows,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct DisabledRows {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub form: BTreeMap<String, String>,
}

impl DisabledRows {
    pub fn is_empty(&self) -> bool {
        self.headers.is_empty() && self.form.is_empty()
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "UPPERCASE")]
pub enum HttpMethod {
    Get,
    Post,
    Put,
    Patch,
    Delete,
    Head,
    Options,
}

/// Request body variant. Serializes/deserializes as a single-entry YAML map
/// `{json|form|raw: <value>}` to match the wire format the UI (`ui/src/scenario/`)
/// emits and the format documented in ADR-0014.
///
/// Manual impl required for the same reason as [`Assertion`] below: serde_yaml 0.9
/// derive on an externally-tagged enum with map-shaped variants emits/expects
/// `!variant value` YAML tags, not `{variant: value}` maps. This was silently
/// broken until Slice 3's BodyEditor became the first caller to actually use
/// a body — the Slice 1 fixture had no body field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Body {
    Json(serde_json::Value),
    Form(BTreeMap<String, String>),
    Raw(String),
}

impl Serialize for Body {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(Some(1))?;
        match self {
            Body::Json(v) => map.serialize_entry("json", v)?,
            Body::Form(m) => map.serialize_entry("form", m)?,
            Body::Raw(t) => map.serialize_entry("raw", t)?,
        }
        map.end()
    }
}

impl<'de> Deserialize<'de> for Body {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        struct BodyVisitor;
        impl<'de> Visitor<'de> for BodyVisitor {
            type Value = Body;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a map with a single key: json, form, or raw")
            }
            fn visit_map<M: MapAccess<'de>>(
                self,
                mut map: M,
            ) -> std::result::Result<Body, M::Error> {
                let key: String = map
                    .next_key()?
                    .ok_or_else(|| de::Error::custom("empty body map"))?;
                let body = match key.as_str() {
                    "json" => Body::Json(map.next_value()?),
                    "form" => Body::Form(map.next_value()?),
                    "raw" => Body::Raw(map.next_value()?),
                    other => {
                        return Err(de::Error::unknown_field(other, &["json", "form", "raw"]));
                    }
                };
                if map.next_key::<String>()?.is_some() {
                    return Err(de::Error::custom(
                        "body map must have exactly one key (json|form|raw)",
                    ));
                }
                Ok(body)
            }
        }
        d.deserialize_map(BodyVisitor)
    }
}

/// 상태 코드 목록의 최대 길이. 실패 요청마다 오류 글자에 목록이 통째로 실리므로
/// 길이를 묶어 둔다(UI `MAX_STATUS_CODES`와 같은 값).
pub const MAX_STATUS_CODES: usize = 64;

/// Assertion variant. Serializes/deserializes as a YAML map `{status: <expect>}`
/// where `<expect>` is one code (`200`), a list (`[200, 409]`), or `any`. A
/// one-element list reads as one code; an empty list, any other word, or more
/// than `MAX_STATUS_CODES` codes is an error. `{body: {path, op, value, …}}` is a
/// response-body check line (body-check A1, `crate::checks`).
/// Manual impl required because serde_yaml 0.9 does not support externally-tagged
/// enums backed by map values (it expects a `!tag` anchor instead).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Assertion {
    Status(StatusExpect),
    Body(BodyCheck),
}

/// 상태 코드 검사의 기대값: 숫자 하나 · 숫자 목록 · `any`(무엇이든).
/// YAML은 `status: 200` · `status: [200, 409]` · `status: any`. 읽을 때 원소 하나짜리
/// 목록은 `One`으로 정규화하므로 읽어 만든 `AnyOf`는 늘 둘 이상이다.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatusExpect {
    One(u16),
    AnyOf(Vec<u16>),
    Any,
}

impl Serialize for StatusExpect {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        match self {
            StatusExpect::One(c) => s.serialize_u16(*c),
            StatusExpect::AnyOf(cs) if cs.len() == 1 => s.serialize_u16(cs[0]),
            StatusExpect::AnyOf(cs) => cs.serialize(s),
            StatusExpect::Any => s.serialize_str("any"),
        }
    }
}

impl<'de> Deserialize<'de> for StatusExpect {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        let v = serde_yaml::Value::deserialize(d)?;
        let code = |v: serde_yaml::Value| -> std::result::Result<u16, D::Error> {
            serde_yaml::from_value::<u16>(v).map_err(de::Error::custom)
        };
        match v {
            serde_yaml::Value::Number(_) => Ok(StatusExpect::One(code(v)?)),
            serde_yaml::Value::Sequence(items) => {
                if items.len() > MAX_STATUS_CODES {
                    return Err(de::Error::custom(format!(
                        "status list must have at most {MAX_STATUS_CODES} codes"
                    )));
                }
                let mut codes = items
                    .into_iter()
                    .map(code)
                    .collect::<std::result::Result<Vec<_>, _>>()?;
                match codes.len() {
                    0 => Err(de::Error::custom("status list must not be empty")),
                    1 => Ok(StatusExpect::One(codes.remove(0))),
                    _ => Ok(StatusExpect::AnyOf(codes)),
                }
            }
            serde_yaml::Value::String(s) if s == "any" => Ok(StatusExpect::Any),
            _ => Err(de::Error::custom(
                "status must be a code, a list of codes, or \"any\"",
            )),
        }
    }
}

impl Serialize for Assertion {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        match self {
            Assertion::Status(expect) => {
                let mut map = s.serialize_map(Some(1))?;
                map.serialize_entry("status", expect)?;
                map.end()
            }
            Assertion::Body(check) => {
                let mut map = s.serialize_map(Some(1))?;
                map.serialize_entry("body", check)?;
                map.end()
            }
        }
    }
}

impl<'de> Deserialize<'de> for Assertion {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        struct AssertionVisitor;
        impl<'de> Visitor<'de> for AssertionVisitor {
            type Value = Assertion;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a map with a single key: status or body")
            }
            fn visit_map<M: MapAccess<'de>>(
                self,
                mut map: M,
            ) -> std::result::Result<Assertion, M::Error> {
                let key: String = map
                    .next_key()?
                    .ok_or_else(|| de::Error::custom("empty assertion map"))?;
                match key.as_str() {
                    "status" => {
                        let expect: StatusExpect = map.next_value()?;
                        // consume any extra keys — treat as unknown field error
                        if map.next_key::<String>()?.is_some() {
                            return Err(de::Error::custom("unknown field in assertion"));
                        }
                        Ok(Assertion::Status(expect))
                    }
                    "body" => {
                        let check: BodyCheck = map.next_value()?;
                        if map.next_key::<String>()?.is_some() {
                            return Err(de::Error::custom("unknown field in assertion"));
                        }
                        Ok(Assertion::Body(check))
                    }
                    other => Err(de::Error::unknown_field(other, &["status", "body"])),
                }
            }
        }
        d.deserialize_map(AssertionVisitor)
    }
}

/// Post-extract decoding (extract-base64-decode). Data-less enum → derive
/// round-trips in serde_yaml 0.9 (same class as `CompareOp`/`CookieJarMode`).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Decode {
    Base64,
    Jwt,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "from", rename_all = "lowercase", deny_unknown_fields)]
pub enum Extract {
    Body {
        var: String,
        path: ExtractPath,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        decode: Option<Decode>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        claim: Option<ExtractPath>,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "de_extract_default"
        )]
        default: Option<String>,
    },
    Header {
        var: String,
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        decode: Option<Decode>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        claim: Option<ExtractPath>,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "de_extract_default"
        )]
        default: Option<String>,
    },
    Cookie {
        var: String,
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        decode: Option<Decode>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        claim: Option<ExtractPath>,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "de_extract_default"
        )]
        default: Option<String>,
    },
    // No decode for status: a 3-digit code has nothing to decode (spec §3.6);
    // enum-level deny_unknown_fields rejects `decode` here at parse time.
    Status {
        var: String,
    },
}

impl Extract {
    /// The flow variable this extract writes to.
    pub fn var(&self) -> &str {
        match self {
            Extract::Body { var, .. }
            | Extract::Header { var, .. }
            | Extract::Cookie { var, .. }
            | Extract::Status { var } => var,
        }
    }

    /// 값을 못 뽑을 때 대신 쓸 글자(extract-default). `status`에는 없다.
    pub fn default_value(&self) -> Option<&str> {
        match self {
            Extract::Body { default, .. }
            | Extract::Header { default, .. }
            | Extract::Cookie { default, .. } => default.as_deref(),
            Extract::Status { .. } => None,
        }
    }
}

/// 추출 기본값 글자 수 상한(코드포인트).
pub const EXTRACT_DEFAULT_MAX_CHARS: usize = 256;

/// 추출 기본값 규칙: 빈 값 → `{{`/`${` → 길이 → 제어 문자 순으로 검사한다.
/// 거절 문구는 값을 싣지 않는다.
pub fn validate_extract_default(s: &str) -> std::result::Result<(), &'static str> {
    if s.is_empty() {
        return Err("extract default must not be empty");
    }
    if s.contains("{{") || s.contains("${") {
        return Err("extract default must not contain {{ or ${");
    }
    if s.chars().count() > EXTRACT_DEFAULT_MAX_CHARS {
        return Err("extract default too long (max 256)");
    }
    if s.chars().any(char::is_control) {
        return Err("extract default must not contain control characters");
    }
    Ok(())
}

fn de_extract_default<'de, D>(d: D) -> std::result::Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let s = String::deserialize(d)?;
    validate_extract_default(&s).map_err(de::Error::custom)?;
    Ok(Some(s))
}

/// Comparison operator for a condition leaf. Plain unit-variant enum → `derive`
/// round-trips in serde_yaml 0.9 (same class as `CookieJarMode`/`HttpMethod`,
/// unlike the map-shaped `Condition` below which needs manual serde — engine CLAUDE.md).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum CompareOp {
    Eq,
    Ne,
    Contains,
    Matches,
    Lt,
    Gt,
    Lte,
    Gte,
    Exists,
    Empty,
}

/// A recursive condition tree: a leaf comparison or an AND/OR group.
///
/// Map-shaped YAML (`{left, op, right?}` / `{all: [...]}` / `{any: [...]}`), so —
/// like [`Body`] and [`Assertion`] — it needs a **manual** `Serialize`/`Deserialize`:
/// serde_yaml 0.9 derive on an externally-tagged enum with map variants emits/expects
/// `!variant value` tags, breaking round-trip (engine CLAUDE.md). The three shapes are
/// disambiguated by key presence (`all` / `any` / `left`); `Compare` always carries
/// `left`, which never collides with `all`/`any`, so there is no ambiguity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Condition {
    Compare {
        left: String,
        op: CompareOp,
        right: Option<String>,
    },
    All(Vec<Condition>),
    Any(Vec<Condition>),
}

impl Serialize for Condition {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        match self {
            Condition::All(v) => {
                let mut map = s.serialize_map(Some(1))?;
                map.serialize_entry("all", v)?;
                map.end()
            }
            Condition::Any(v) => {
                let mut map = s.serialize_map(Some(1))?;
                map.serialize_entry("any", v)?;
                map.end()
            }
            Condition::Compare { left, op, right } => {
                let n = if right.is_some() { 3 } else { 2 };
                let mut map = s.serialize_map(Some(n))?;
                map.serialize_entry("left", left)?;
                map.serialize_entry("op", op)?;
                if let Some(r) = right {
                    map.serialize_entry("right", r)?;
                }
                map.end()
            }
        }
    }
}

impl<'de> Deserialize<'de> for Condition {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        struct CondVisitor;
        impl<'de> Visitor<'de> for CondVisitor {
            type Value = Condition;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a condition map: {all: [...]}, {any: [...]}, or {left, op, right?}")
            }
            fn visit_map<M: MapAccess<'de>>(
                self,
                mut map: M,
            ) -> std::result::Result<Condition, M::Error> {
                let mut left: Option<String> = None;
                let mut op: Option<CompareOp> = None;
                let mut right: Option<String> = None;
                let mut all: Option<Vec<Condition>> = None;
                let mut any: Option<Vec<Condition>> = None;
                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "all" => {
                            if all.is_some() {
                                return Err(de::Error::duplicate_field("all"));
                            }
                            all = Some(map.next_value()?);
                        }
                        "any" => {
                            if any.is_some() {
                                return Err(de::Error::duplicate_field("any"));
                            }
                            any = Some(map.next_value()?);
                        }
                        "left" => {
                            if left.is_some() {
                                return Err(de::Error::duplicate_field("left"));
                            }
                            left = Some(map.next_value()?);
                        }
                        "op" => {
                            if op.is_some() {
                                return Err(de::Error::duplicate_field("op"));
                            }
                            op = Some(map.next_value()?);
                        }
                        "right" => {
                            if right.is_some() {
                                return Err(de::Error::duplicate_field("right"));
                            }
                            right = Some(map.next_value()?);
                        }
                        other => {
                            return Err(de::Error::unknown_field(
                                other,
                                &["all", "any", "left", "op", "right"],
                            ));
                        }
                    }
                }
                match (all, any, left) {
                    (Some(v), None, None) => {
                        if op.is_some() || right.is_some() {
                            return Err(de::Error::custom(
                                "`all` group cannot also have left/op/right",
                            ));
                        }
                        Ok(Condition::All(v))
                    }
                    (None, Some(v), None) => {
                        if op.is_some() || right.is_some() {
                            return Err(de::Error::custom(
                                "`any` group cannot also have left/op/right",
                            ));
                        }
                        Ok(Condition::Any(v))
                    }
                    (None, None, Some(l)) => {
                        let op = op.ok_or_else(|| de::Error::missing_field("op"))?;
                        Ok(Condition::Compare { left: l, op, right })
                    }
                    (None, None, None) => Err(de::Error::custom(
                        "condition must have `all`, `any`, or `left`",
                    )),
                    _ => Err(de::Error::custom(
                        "condition must be exactly one of: all-group, any-group, or compare",
                    )),
                }
            }
        }
        d.deserialize_map(CondVisitor)
    }
}

impl Scenario {
    /// 읽은 뒤 흐름 나누기(`mix`)의 자리·개수·흐름 이름을 검사하고, 본문 검사 줄을 모두(준비 스텝·
    /// loop·if·parallel·흐름 안 포함) 검사해 준비한다(body-check R6·R9, request-mix) — 어기면
    /// `EngineError::BodyCheckInvalid`.
    pub fn from_yaml(s: &str) -> Result<Self> {
        let sc: Scenario = serde_yaml::from_str(s)?;
        crate::mix::validate_main_steps(&sc.steps)?;
        crate::checks::prepare_scenario_steps(&[sc.setup_steps(), &sc.steps])?;
        crate::failure_fields::reject_setup_failure_fields(sc.setup_steps())?;
        Ok(sc)
    }

    pub fn to_yaml(&self) -> Result<String> {
        serde_yaml::to_string(self).map_err(EngineError::from)
    }

    /// 준비 스텝. `setup`이 없거나 `steps`가 비면 빈 조각.
    pub fn setup_steps(&self) -> &[Step] {
        self.setup.as_ref().map_or(&[], |s| s.steps.as_slice())
    }

    /// setup → steps 순서.
    pub fn all_steps(&self) -> impl Iterator<Item = &Step> {
        self.setup_steps().iter().chain(self.steps.iter())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = include_str!("../tests/fixtures/single_step.yaml");
    const TWO_STEP_FIXTURE: &str = include_str!("../tests/fixtures/two_step.yaml");

    const LOOP_LEGACY_YAML: &str = r#"
version: 1
name: loopy
steps:
  - id: "01HX0000000000000000000001"
    name: repeat-add
    type: loop
    repeat: 3
    do:
      - id: "01HX0000000000000000000002"
        name: add
        type: http
        request: { method: GET, url: "/x" }
"#;

    fn first_loop(s: &Scenario) -> &LoopStep {
        match &s.steps[0] {
            Step::Loop(l) => l,
            other => panic!("expected loop, got {other:?}"),
        }
    }

    #[test]
    fn loop_legacy_yaml_roundtrips_byte_identical() {
        let s = Scenario::from_yaml(LOOP_LEGACY_YAML).unwrap();
        let l = first_loop(&s);
        assert_eq!(l.repeat, Some(3));
        assert!(l.while_.is_none());
        assert!(l.keep_think);
        let out = s.to_yaml().unwrap();
        // 기존 loop의 직렬화 글자 고정(R0): 이 문자열은 이 task 이전 LoopStep
        // (id, name, repeat: u32, do) 필드 순서가 낸 것과 같다 — repeat은 name 뒤·do 앞.
        const EXPECTED: &str = "\
version: 1
name: loopy
variables: {}
cookie_jar: auto
steps:
- type: loop
  id: 01HX0000000000000000000001
  name: repeat-add
  repeat: 3
  do:
  - type: http
    id: 01HX0000000000000000000002
    name: add
    request:
      method: GET
      url: /x
      headers: {}
      body: null
    assert: []
    extract: []
";
        assert_eq!(out, EXPECTED);
        assert!(!out.contains("while"), "{out}");
        assert!(!out.contains("keep_think"), "{out}");
        let s2 = Scenario::from_yaml(&out).unwrap();
        assert_eq!(s, s2);
    }

    #[test]
    fn loop_while_parses_and_roundtrips() {
        let y = r#"
version: 1
name: loopy
steps:
  - id: "01HX0000000000000000000001"
    name: poll
    type: loop
    while: { left: "{{code}}", op: eq, right: "WAIT" }
    keep_think: false
    do:
      - id: "01HX0000000000000000000002"
        name: add
        type: http
        request: { method: GET, url: "/x" }
"#;
        let s = Scenario::from_yaml(y).unwrap();
        let l = first_loop(&s);
        assert_eq!(l.repeat, None);
        assert!(matches!(l.while_, Some(Condition::Compare { .. })));
        assert!(!l.keep_think);
        let out = s.to_yaml().unwrap();
        assert!(out.contains("keep_think: false"), "{out}");
        assert!(!out.contains("repeat"), "{out}");
        assert_eq!(Scenario::from_yaml(&out).unwrap(), s);
    }

    #[test]
    fn loop_helpers() {
        let mk = |repeat, while_: Option<Condition>, keep_think| LoopStep {
            id: "a".into(),
            name: "a".into(),
            repeat,
            do_: vec![],
            while_,
            keep_think,
        };
        assert_eq!(mk(Some(0), None, true).plain_repeat(), 0);
        assert_eq!(mk(None, None, true).plain_repeat(), 1);
        assert_eq!(mk(Some(0), None, true).max_passes(), Some(1));
        assert_eq!(mk(Some(5), None, true).max_passes(), Some(5));
        assert_eq!(mk(None, None, true).max_passes(), None);
        assert!(!mk(None, None, true).keeps_think());
        let c = Condition::Compare {
            left: "a".into(),
            op: CompareOp::Eq,
            right: Some("b".into()),
        };
        assert!(mk(None, Some(c.clone()), true).keeps_think());
        assert!(!mk(None, Some(c), false).keeps_think());
    }

    #[test]
    fn loop_unknown_field_rejected() {
        let y = LOOP_LEGACY_YAML.replace("    repeat: 3\n", "    repeat: 3\n    until: x\n");
        assert!(y.contains("until"));
        assert!(Scenario::from_yaml(&y).is_err());
    }

    #[test]
    fn parses_loop_step() {
        let y = r#"
version: 1
name: loopy
steps:
  - id: "01HX0000000000000000000001"
    name: repeat-add
    type: loop
    repeat: 3
    do:
      - id: "01HX0000000000000000000002"
        name: add
        type: http
        request: { method: POST, url: "/cart" }
        assert:
          - status: 200
"#;
        let s = Scenario::from_yaml(y).expect("parses loop");
        assert_eq!(s.steps.len(), 1);
        match &s.steps[0] {
            Step::Loop(l) => {
                assert_eq!(l.id, "01HX0000000000000000000001");
                assert_eq!(l.repeat, Some(3));
                assert_eq!(l.do_.len(), 1);
                assert!(matches!(l.do_[0], Step::Http(_)));
            }
            other => panic!("expected loop, got {other:?}"),
        }
    }

    #[test]
    fn loop_round_trips() {
        let y = r#"
version: 1
name: loopy
steps:
  - id: "01HX0000000000000000000001"
    name: repeat-add
    type: loop
    repeat: 2
    do:
      - id: "01HX0000000000000000000002"
        name: add
        type: http
        request: { method: GET, url: "/x" }
        assert: []
"#;
        let s = Scenario::from_yaml(y).unwrap();
        let s2 = Scenario::from_yaml(&s.to_yaml().unwrap()).unwrap();
        assert_eq!(s, s2);
    }

    #[test]
    fn inner_http_step_keeps_type_tag_when_serialized() {
        let s = Scenario::from_yaml(
            "version: 1\nname: x\nsteps:\n  - id: \"01HX0000000000000000000001\"\n    name: l\n    type: loop\n    repeat: 1\n    do:\n      - id: \"01HX0000000000000000000002\"\n        name: h\n        type: http\n        request: { method: GET, url: \"/\" }\n        assert: []\n",
        )
        .unwrap();
        let out = s.to_yaml().unwrap();
        assert!(
            out.contains("type: http"),
            "inner step must keep type tag:\n{out}"
        );
        assert!(out.contains("type: loop"));
    }

    #[test]
    fn parses_two_step_fixture() {
        let s = Scenario::from_yaml(TWO_STEP_FIXTURE).expect("parses");
        assert_eq!(s.steps.len(), 2);
        let Step::Http(login) = &s.steps[0] else {
            panic!("expected http step");
        };
        assert_eq!(login.extract.len(), 1);
        match &login.extract[0] {
            Extract::Body { var, path, .. } => {
                assert_eq!(var, "token");
                assert_eq!(path, "$.access_token");
            }
            other => panic!("expected Body extract, got {:?}", other),
        }
        let Step::Http(second) = &s.steps[1] else {
            panic!("expected http step");
        };
        assert_eq!(second.extract.len(), 0);
    }

    #[test]
    fn parses_each_extract_variant() {
        let y = r#"
version: 1
name: x
steps:
  - id: "01HX0000000000000000000001"
    name: x
    type: http
    request:
      method: GET
      url: "/"
    assert: []
    extract:
      - var: t
        from: body
        path: "$.a"
      - var: h
        from: header
        name: X-Trace
      - var: c
        from: cookie
        name: JSESSIONID
      - var: s
        from: status
"#;
        let s = Scenario::from_yaml(y).expect("parses");
        let Step::Http(step) = &s.steps[0] else {
            panic!("expected http step");
        };
        let xs = &step.extract;
        assert_eq!(xs.len(), 4);
        assert!(matches!(xs[0], Extract::Body { .. }));
        assert!(matches!(xs[1], Extract::Header { .. }));
        assert!(matches!(xs[2], Extract::Cookie { .. }));
        assert!(matches!(xs[3], Extract::Status { .. }));
    }

    #[test]
    fn extract_round_trips() {
        let s = Scenario::from_yaml(TWO_STEP_FIXTURE).unwrap();
        let yaml = s.to_yaml().unwrap();
        let s2 = Scenario::from_yaml(&yaml).unwrap();
        assert_eq!(s, s2);
    }

    #[test]
    fn rejects_extract_with_unknown_from() {
        let y = r#"
version: 1
name: x
steps:
  - id: "01HX0000000000000000000001"
    name: x
    type: http
    request: { method: GET, url: "/" }
    assert: []
    extract:
      - var: t
        from: nope
        path: "$.a"
"#;
        assert!(Scenario::from_yaml(y).is_err());
    }

    #[test]
    fn response_charset_round_trips() {
        let y = |extra: &str| {
            format!(
                "version: 1\nname: x\nsteps:\n  - id: \"01HX0000000000000000000001\"\n    name: x\n    type: http\n    request: {{ method: GET, url: \"/\" }}\n{extra}"
            )
        };
        let s = Scenario::from_yaml(&y("    response_charset: euc-kr\n")).expect("parses");
        let Step::Http(h) = &s.steps[0] else {
            panic!("http");
        };
        assert_eq!(
            h.response_charset,
            Some(crate::charset::ResponseCharset::EucKr)
        );
        assert!(s.to_yaml().unwrap().contains("response_charset: euc-kr"));
        assert!(Scenario::from_yaml(&y("    response_charset: EUC-KR\n")).is_err());
        assert!(Scenario::from_yaml(&y("    response_charset: shift_jis\n")).is_err());
        let s = Scenario::from_yaml(&y("")).expect("parses");
        assert!(!s.to_yaml().unwrap().contains("response_charset"));
    }

    #[test]
    fn extract_decode_fields_round_trip() {
        let y = r#"
version: 1
name: x
steps:
  - id: "01HX0000000000000000000001"
    name: x
    type: http
    request: { method: GET, url: "/" }
    extract:
      - var: uid
        from: body
        path: "$.access_token"
        decode: jwt
        claim: "$.sub"
      - var: raw
        from: header
        name: X-Blob
        decode: base64
      - var: c
        from: cookie
        name: SID
        decode: base64
        claim: "$.k"
"#;
        let s = Scenario::from_yaml(y).expect("parses");
        let Step::Http(step) = &s.steps[0] else {
            panic!("expected http step");
        };
        assert_eq!(
            step.extract[0],
            Extract::Body {
                var: "uid".into(),
                path: "$.access_token".into(),
                decode: Some(Decode::Jwt),
                claim: Some("$.sub".into()),
                default: None,
            }
        );
        assert_eq!(
            step.extract[1],
            Extract::Header {
                var: "raw".into(),
                name: "X-Blob".into(),
                decode: Some(Decode::Base64),
                claim: None,
                default: None,
            }
        );
        let yaml = s.to_yaml().unwrap();
        assert!(yaml.contains("decode: jwt"), "{yaml}");
        assert!(yaml.contains("decode: base64"), "{yaml}");
        assert_eq!(Scenario::from_yaml(&yaml).unwrap(), s);
    }

    #[test]
    fn extract_without_decode_serializes_no_new_keys() {
        let s = Scenario::from_yaml(TWO_STEP_FIXTURE).unwrap();
        let yaml = s.to_yaml().unwrap();
        assert!(!yaml.contains("decode"), "{yaml}");
        assert!(!yaml.contains("claim"), "{yaml}");
    }

    #[test]
    fn header_cookie_extract_without_decode_serializes_no_new_keys() {
        let y = r#"
version: 1
name: x
steps:
  - id: "01HX0000000000000000000001"
    name: x
    type: http
    request: { method: GET, url: "/" }
    extract:
      - var: h
        from: header
        name: X-A
      - var: c
        from: cookie
        name: SID
"#;
        let yaml = Scenario::from_yaml(y).unwrap().to_yaml().unwrap();
        assert!(!yaml.contains("decode"), "{yaml}");
        assert!(!yaml.contains("claim"), "{yaml}");
    }

    #[test]
    fn rejects_status_extract_with_decode() {
        let y = r#"
version: 1
name: x
steps:
  - id: "01HX0000000000000000000001"
    name: x
    type: http
    request: { method: GET, url: "/" }
    extract:
      - var: s
        from: status
        decode: base64
"#;
        assert!(Scenario::from_yaml(y).is_err());
    }

    #[test]
    fn rejects_unknown_decode_value() {
        let y = r#"
version: 1
name: x
steps:
  - id: "01HX0000000000000000000001"
    name: x
    type: http
    request: { method: GET, url: "/" }
    extract:
      - var: t
        from: body
        path: "$.a"
        decode: base64url
"#;
        assert!(Scenario::from_yaml(y).is_err());
    }

    #[test]
    fn rejects_body_extract_without_path() {
        let y = r#"
version: 1
name: x
steps:
  - id: "01HX0000000000000000000001"
    name: x
    type: http
    request: { method: GET, url: "/" }
    assert: []
    extract:
      - var: t
        from: body
"#;
        assert!(Scenario::from_yaml(y).is_err());
    }

    #[test]
    fn status_list_is_capped_at_max_codes() {
        let list = |n: usize| {
            let codes = vec!["200"; n].join(", ");
            format!("[{codes}]")
        };
        let ok: StatusExpect = serde_yaml::from_str(&list(MAX_STATUS_CODES)).expect("cap ok");
        assert!(matches!(ok, StatusExpect::AnyOf(ref v) if v.len() == MAX_STATUS_CODES));
        let err = serde_yaml::from_str::<StatusExpect>(&list(MAX_STATUS_CODES + 1))
            .expect_err("over cap")
            .to_string();
        assert!(err.contains("64"), "{err}");
    }

    #[test]
    fn parses_single_step_fixture() {
        let s = Scenario::from_yaml(FIXTURE).expect("parses");
        assert_eq!(s.version, 1);
        assert_eq!(s.name, "GET status root");
        assert_eq!(s.steps.len(), 1);
        let Step::Http(step) = &s.steps[0] else {
            panic!("expected http step");
        };
        assert_eq!(step.id, "root");
        assert_eq!(step.request.method, HttpMethod::Get);
        assert_eq!(step.request.url, "{{base_url}}/");
        assert_eq!(step.assert, vec![Assertion::Status(StatusExpect::One(200))]);
        assert_eq!(s.cookie_jar, CookieJarMode::Auto);
    }

    #[test]
    fn round_trips() {
        let s = Scenario::from_yaml(FIXTURE).unwrap();
        let yaml = s.to_yaml().unwrap();
        let s2 = Scenario::from_yaml(&yaml).unwrap();
        assert_eq!(s, s2);
    }

    #[test]
    fn rejects_unknown_field() {
        let bad = r#"
version: 1
name: x
mystery_field: nope
steps: []
"#;
        assert!(Scenario::from_yaml(bad).is_err());
    }

    #[test]
    fn cookie_jar_off_parses() {
        let y = r#"
version: 1
name: x
cookie_jar: off
steps: []
"#;
        let s = Scenario::from_yaml(y).unwrap();
        assert_eq!(s.cookie_jar, CookieJarMode::Off);
    }

    // Slice 3 UI writes `body: { form: {...} }` / `{ json: ... }` / `{ raw: ... }`
    // as plain YAML maps (matching the ADR-0014 wire format). The engine must
    // accept that shape — not require serde_yaml's `!form value` external tag
    // form, which was the silent default of `derive(Deserialize)` on this enum
    // before the manual impl was added.

    #[test]
    fn parses_body_form_in_map_shape() {
        let y = r#"
version: 1
name: x
steps:
  - id: "01HX0000000000000000000001"
    name: login
    type: http
    request:
      method: POST
      url: "/login"
      body:
        form:
          user: "a"
          pass: "b"
    assert: []
"#;
        let s = Scenario::from_yaml(y).expect("parses with map-shaped body");
        let Step::Http(step) = &s.steps[0] else {
            panic!("expected http step");
        };
        match step.request.body.as_ref().expect("body present") {
            Body::Form(m) => {
                assert_eq!(m.get("user").map(String::as_str), Some("a"));
                assert_eq!(m.get("pass").map(String::as_str), Some("b"));
            }
            other => panic!("expected Form, got {:?}", other),
        }
    }

    #[test]
    fn parses_body_json_in_map_shape() {
        let y = r#"
version: 1
name: x
steps:
  - id: "01HX0000000000000000000001"
    name: x
    type: http
    request:
      method: POST
      url: "/"
      body:
        json:
          a: 1
          b: [1, 2]
    assert: []
"#;
        let s = Scenario::from_yaml(y).expect("parses");
        let Step::Http(step) = &s.steps[0] else {
            panic!("expected http step");
        };
        match step.request.body.as_ref().expect("body") {
            Body::Json(v) => {
                assert_eq!(v["a"], 1);
                assert_eq!(v["b"], serde_json::json!([1, 2]));
            }
            other => panic!("expected Json, got {:?}", other),
        }
    }

    #[test]
    fn parses_body_raw_in_map_shape() {
        let y = r#"
version: 1
name: x
steps:
  - id: "01HX0000000000000000000001"
    name: x
    type: http
    request:
      method: POST
      url: "/"
      body:
        raw: "hello"
    assert: []
"#;
        let s = Scenario::from_yaml(y).expect("parses");
        let Step::Http(step) = &s.steps[0] else {
            panic!("expected http step");
        };
        match step.request.body.as_ref().expect("body") {
            Body::Raw(t) => assert_eq!(t, "hello"),
            other => panic!("expected Raw, got {:?}", other),
        }
    }

    #[test]
    fn body_round_trips_map_shape() {
        let original = r#"
version: 1
name: x
steps:
  - id: "01HX0000000000000000000001"
    name: x
    type: http
    request:
      method: POST
      url: "/"
      body:
        form:
          a: "1"
    assert: []
"#;
        let parsed = Scenario::from_yaml(original).unwrap();
        let re_serialized = parsed.to_yaml().unwrap();
        assert!(
            re_serialized.contains("form:"),
            "serialized output should contain `form:` map key, got:\n{re_serialized}"
        );
        assert!(
            !re_serialized.contains("!form"),
            "serialized output should NOT contain external `!form` tag, got:\n{re_serialized}"
        );
        let re_parsed = Scenario::from_yaml(&re_serialized).unwrap();
        assert_eq!(parsed, re_parsed);
    }

    #[test]
    fn body_map_rejects_multiple_top_level_keys() {
        let y = r#"
version: 1
name: x
steps:
  - id: "01HX0000000000000000000001"
    name: x
    type: http
    request:
      method: POST
      url: "/"
      body:
        form: { a: "1" }
        bogus: 42
    assert: []
"#;
        assert!(
            Scenario::from_yaml(y).is_err(),
            "body map must have exactly one key (json|form|raw)"
        );
    }

    #[test]
    fn body_map_rejects_unknown_variant() {
        let y = r#"
version: 1
name: x
steps:
  - id: "01HX0000000000000000000001"
    name: x
    type: http
    request:
      method: POST
      url: "/"
      body:
        xml: "<a/>"
    assert: []
"#;
        assert!(
            Scenario::from_yaml(y).is_err(),
            "unknown body variant must be rejected"
        );
    }

    // ---- Slice 9a: Condition serde ----

    fn cond_round_trip(yaml: &str) -> Condition {
        let c: Condition = serde_yaml::from_str(yaml).expect("cond parses");
        let out = serde_yaml::to_string(&c).expect("cond serializes");
        let c2: Condition = serde_yaml::from_str(&out).expect("cond re-parses");
        assert_eq!(c, c2, "condition must round-trip:\n{out}");
        c
    }

    #[test]
    fn condition_compare_round_trips() {
        let c = cond_round_trip("{ left: \"{{code}}\", op: eq, right: \"200\" }");
        assert_eq!(
            c,
            Condition::Compare {
                left: "{{code}}".into(),
                op: CompareOp::Eq,
                right: Some("200".into()),
            }
        );
    }

    #[test]
    fn condition_exists_omits_right() {
        let c = cond_round_trip("{ left: \"{{token}}\", op: exists }");
        assert_eq!(
            c,
            Condition::Compare {
                left: "{{token}}".into(),
                op: CompareOp::Exists,
                right: None,
            }
        );
        // serialized form must NOT contain a `right:` key for exists.
        let out = serde_yaml::to_string(&c).unwrap();
        assert!(!out.contains("right"), "exists must omit right:\n{out}");
    }

    #[test]
    fn condition_nested_all_any_round_trips() {
        let c = cond_round_trip(
            "all:\n  - { left: \"{{a}}\", op: eq, right: \"1\" }\n  - any:\n      - { left: \"{{b}}\", op: contains, right: \"x\" }\n      - { left: \"{{c}}\", op: gte, right: \"3\" }\n",
        );
        match c {
            Condition::All(v) => {
                assert_eq!(v.len(), 2);
                assert!(matches!(v[0], Condition::Compare { .. }));
                assert!(matches!(v[1], Condition::Any(_)));
            }
            other => panic!("expected All, got {other:?}"),
        }
    }

    #[test]
    fn condition_key_order_independent() {
        // op/left/right in any order must parse to the same Compare.
        let c: Condition =
            serde_yaml::from_str("{ op: ne, right: \"x\", left: \"{{v}}\" }").unwrap();
        assert_eq!(
            c,
            Condition::Compare {
                left: "{{v}}".into(),
                op: CompareOp::Ne,
                right: Some("x".into()),
            }
        );
    }

    #[test]
    fn condition_rejects_malformed_map() {
        // No `all`/`any`/`left` key → cannot disambiguate → error.
        assert!(serde_yaml::from_str::<Condition>("{ op: eq, right: \"1\" }").is_err());
        // Unknown key.
        assert!(serde_yaml::from_str::<Condition>("{ left: \"a\", op: eq, bogus: 1 }").is_err());
        // Mixing group + compare.
        assert!(serde_yaml::from_str::<Condition>("{ all: [], left: \"a\", op: eq }").is_err());
        // Empty map has no discriminator → error.
        assert!(serde_yaml::from_str::<Condition>("{}").is_err());
    }

    // ---- Slice 9a: IfStep / ElifBranch round-trip ----

    #[test]
    fn if_step_round_trips() {
        // Case 1: minimal IfStep — empty elif and else_ verify that
        // `#[serde(default)]` empty-vec behavior and the `then`/`else` renames
        // hold in both directions.
        let minimal = r#"
version: 1
name: if-minimal
steps:
  - id: "01HX0000000000000000000001"
    name: check-status
    type: if
    cond: { left: "{{code}}", op: eq, right: "200" }
    then:
      - id: "01HX0000000000000000000002"
        name: ok-step
        type: http
        request: { method: GET, url: "/ok" }
        assert: []
"#;
        let s = Scenario::from_yaml(minimal).unwrap();
        let yaml = s.to_yaml().unwrap();
        let s2 = Scenario::from_yaml(&yaml).unwrap();
        assert_eq!(s, s2, "minimal IfStep must round-trip:\n{yaml}");

        // Serialized form must use `then:` (not `then_:`).
        // `elif:` and `else:` are emitted even when empty (no skip_serializing_if),
        // and the `#[serde(default)]` annotation means they round-trip correctly
        // when deserialized from an empty list or when absent.
        assert!(
            yaml.contains("then:"),
            "serialized form must use `then:` key:\n{yaml}"
        );
        assert!(
            !yaml.contains("then_:"),
            "serialized form must NOT use `then_:` key:\n{yaml}"
        );

        // Case 2: full IfStep — populated elif (≥1 ElifBranch) and non-empty else_
        // to verify that the rename/default annotations survive a full round-trip.
        let full = r#"
version: 1
name: if-full
steps:
  - id: "01HX0000000000000000000003"
    name: branch
    type: if
    cond: { left: "{{code}}", op: eq, right: "200" }
    then:
      - id: "01HX0000000000000000000004"
        name: then-step
        type: http
        request: { method: GET, url: "/then" }
        assert: []
    elif:
      - cond: { left: "{{code}}", op: eq, right: "404" }
        then:
          - id: "01HX0000000000000000000005"
            name: elif-step
            type: http
            request: { method: GET, url: "/not-found" }
            assert: []
    else:
      - id: "01HX0000000000000000000006"
        name: else-step
        type: http
        request: { method: GET, url: "/fallback" }
        assert: []
"#;
        let s = Scenario::from_yaml(full).unwrap();
        let yaml = s.to_yaml().unwrap();
        let s2 = Scenario::from_yaml(&yaml).unwrap();
        assert_eq!(s, s2, "full IfStep must round-trip:\n{yaml}");

        // Confirm the serde renames appear in the wire form.
        assert!(
            yaml.contains("then:"),
            "serialized form must use `then:` key:\n{yaml}"
        );
        assert!(
            yaml.contains("else:"),
            "non-empty else_ must serialize as `else:` key:\n{yaml}"
        );
        assert!(
            !yaml.contains("then_:"),
            "serialized form must NOT use `then_:` key:\n{yaml}"
        );
        assert!(
            !yaml.contains("else_:"),
            "serialized form must NOT use `else_:` key:\n{yaml}"
        );
    }

    // ---- B4: DisabledRows serde ----

    #[test]
    fn request_disabled_round_trips() {
        let yaml = r#"
method: POST
url: https://api/login
headers:
  Content-Type: application/json
disabled:
  headers:
    X-Debug: "on"
  form:
    skip: "2"
"#;
        let req: Request = serde_yaml::from_str(yaml).expect("parses disabled");
        assert_eq!(
            req.disabled.headers.get("X-Debug").map(String::as_str),
            Some("on")
        );
        assert_eq!(req.disabled.form.get("skip").map(String::as_str), Some("2"));
        assert!(req.headers.contains_key("Content-Type")); // active untouched
        let out = serde_yaml::to_string(&req).expect("serializes");
        assert!(
            out.contains("disabled:"),
            "round-trip keeps disabled: {out}"
        );
        assert!(out.contains("X-Debug"));
    }

    #[test]
    fn request_without_disabled_parses_and_omits_on_serialize() {
        let yaml = "method: GET\nurl: https://api/x\n";
        let req: Request = serde_yaml::from_str(yaml).expect("parses w/o disabled");
        assert!(req.disabled.is_empty());
        let out = serde_yaml::to_string(&req).expect("serializes");
        assert!(
            !out.contains("disabled"),
            "empty disabled must be omitted: {out}"
        );
    }

    #[test]
    fn request_still_rejects_unknown_fields() {
        let yaml = "method: GET\nurl: https://api/x\nbogus: 1\n";
        assert!(serde_yaml::from_str::<Request>(yaml).is_err());
    }

    // ---- Parallel: serde round-trip ----

    #[test]
    fn parses_parallel_step() {
        let y = r#"
version: 1
name: par
steps:
  - id: "01HX0000000000000000000010"
    name: fanout
    type: parallel
    branches:
      - name: user
        steps:
          - id: "01HX0000000000000000000011"
            name: get-user
            type: http
            request: { method: GET, url: "/api/user" }
            assert: []
      - name: feed
        steps:
          - id: "01HX0000000000000000000012"
            name: get-feed
            type: http
            request: { method: GET, url: "/api/feed" }
            assert: []
"#;
        let s = Scenario::from_yaml(y).expect("parses parallel");
        let Step::Parallel(p) = &s.steps[0] else {
            panic!("expected parallel");
        };
        assert_eq!(p.id, "01HX0000000000000000000010");
        assert_eq!(p.branches.len(), 2);
        assert_eq!(p.branches[0].name, "user");
        assert_eq!(p.branches[0].steps.len(), 1);
        assert!(matches!(p.branches[0].steps[0], Step::Http(_)));
    }

    #[test]
    fn parallel_round_trips_keeping_inner_type_tag() {
        let y = r#"
version: 1
name: par
steps:
  - id: "01HX0000000000000000000010"
    name: fanout
    type: parallel
    branches:
      - name: a
        steps:
          - id: "01HX0000000000000000000011"
            name: h
            type: http
            request: { method: GET, url: "/x" }
            assert: []
"#;
        let s = Scenario::from_yaml(y).unwrap();
        let out = s.to_yaml().unwrap();
        assert!(out.contains("type: parallel"), "keeps parallel tag:\n{out}");
        assert!(out.contains("type: http"), "inner http keeps tag:\n{out}");
        assert!(out.contains("branches:"));
        let s2 = Scenario::from_yaml(&out).unwrap();
        assert_eq!(s, s2, "parallel must round-trip");
    }

    #[test]
    fn parallel_rejects_unknown_field() {
        let y = r#"
version: 1
name: x
steps:
  - id: "01HX0000000000000000000010"
    name: p
    type: parallel
    branches: []
    bogus: 1
"#;
        assert!(Scenario::from_yaml(y).is_err());
    }

    #[test]
    fn branch_output_var_names_lists_extract_vars() {
        let b = Branch {
            name: "user".into(),
            steps: vec![Step::Http(HttpStep {
                id: "01HX0000000000000000000011".into(),
                name: "h".into(),
                request: Request {
                    method: HttpMethod::Get,
                    url: "/u".into(),
                    headers: BTreeMap::new(),
                    body: None,
                    disabled: DisabledRows::default(),
                },
                assert: vec![],
                extract: vec![
                    Extract::Body {
                        decode: None,
                        claim: None,
                        var: "id".into(),
                        path: "$.id".into(),
                        default: None,
                    },
                    Extract::Status { var: "code".into() },
                ],
                timeout_seconds: None,
                think_time: None,
                response_charset: None,
                failure_fields: None,
            })],
        };
        assert_eq!(b.output_var_names(), vec!["id", "code"]);
    }

    /// Builds a minimal `Step::Http` that extracts `var` from `$.<var>` via
    /// `Extract::Body`, for the recursion tests below (task-1-brief acceptance).
    fn mk_extract_http(id: &str, var: &str) -> Step {
        Step::Http(HttpStep {
            id: id.into(),
            name: format!("h_{var}"),
            request: Request {
                method: HttpMethod::Get,
                url: "/u".into(),
                headers: BTreeMap::new(),
                body: None,
                disabled: DisabledRows::default(),
            },
            assert: vec![],
            extract: vec![Extract::Body {
                decode: None,
                claim: None,
                var: var.into(),
                path: format!("$.{var}").into(),
                default: None,
            }],
            timeout_seconds: None,
            think_time: None,
            response_charset: None,
            failure_fields: None,
        })
    }

    #[test]
    fn branch_output_var_names_recurses_into_loop() {
        // Branch { loop { http(extract v) } } — output_var_names() must walk into
        // the loop body, not just the branch's top-level steps (task-1-brief §acceptance).
        let b = Branch {
            name: "auth".into(),
            steps: vec![Step::Loop(LoopStep {
                id: "01HX0000000000000000000020".into(),
                name: "lp".into(),
                repeat: Some(1),
                do_: vec![mk_extract_http("01HX0000000000000000000021", "v")],
                while_: None,
                keep_think: true,
            })],
        };
        assert_eq!(b.output_var_names(), vec!["v"]);
    }

    #[test]
    fn branch_output_var_names_recurses_into_if_all_arms() {
        // Branch { if { then: [http(a)], elif: [http(b)], else: [http(c)] } } — all
        // three arms must be walked (task-1-brief §acceptance: a,b,c all present).
        let b = Branch {
            name: "auth".into(),
            steps: vec![Step::If(IfStep {
                id: "01HX0000000000000000000030".into(),
                name: "cond".into(),
                cond: Condition::Compare {
                    left: "1".into(),
                    op: CompareOp::Eq,
                    right: Some("1".into()),
                },
                then_: vec![mk_extract_http("01HX0000000000000000000031", "a")],
                elif: vec![ElifBranch {
                    cond: Condition::Compare {
                        left: "1".into(),
                        op: CompareOp::Eq,
                        right: Some("2".into()),
                    },
                    then_: vec![mk_extract_http("01HX0000000000000000000032", "b")],
                }],
                else_: vec![mk_extract_http("01HX0000000000000000000033", "c")],
            })],
        };
        let names = b.output_var_names();
        assert!(names.contains(&"a"), "then arm missing: {names:?}");
        assert!(names.contains(&"b"), "elif arm missing: {names:?}");
        assert!(names.contains(&"c"), "else arm missing: {names:?}");
    }

    #[test]
    fn branch_output_var_names_does_not_recurse_into_nested_parallel() {
        // Branch { parallel { branch inner { http(extract x) } } } — nested parallel
        // is a deliberate limit (spec §3.2: avoids multi-layer B.inner.v namespacing),
        // NOT a bug. output_var_names() must NOT descend into it.
        let b = Branch {
            name: "outer".into(),
            steps: vec![Step::Parallel(ParallelStep {
                id: "01HX0000000000000000000040".into(),
                name: "inner_par".into(),
                branches: vec![Branch {
                    name: "inner".into(),
                    steps: vec![mk_extract_http("01HX0000000000000000000041", "x")],
                }],
            })],
        };
        assert_eq!(
            b.output_var_names(),
            Vec::<&str>::new(),
            "nested parallel extract must not surface (§3.2 limit)"
        );
    }

    #[test]
    fn http_step_timeout_seconds_round_trips_and_omits_when_absent() {
        let with = r#"
version: 1
name: t
steps:
  - id: "01HX0000000000000000000051"
    name: slow
    type: http
    timeout_seconds: 5
    request: { method: GET, url: "/x" }
    assert: []
"#;
        let s = Scenario::from_yaml(with).unwrap();
        let Step::Http(h) = &s.steps[0] else {
            panic!("http")
        };
        assert_eq!(h.timeout_seconds, Some(5));
        let out = s.to_yaml().unwrap();
        assert!(out.contains("timeout_seconds: 5"), "round-trips:\n{out}");
        let s2 = Scenario::from_yaml(&out).unwrap();
        assert_eq!(s, s2);

        // Absent → field None → key omitted on serialize (byte-identical).
        let without = r#"
version: 1
name: t
steps:
  - id: "01HX0000000000000000000052"
    name: x
    type: http
    request: { method: GET, url: "/x" }
    assert: []
"#;
        let s3 = Scenario::from_yaml(without).unwrap();
        let Step::Http(h3) = &s3.steps[0] else {
            panic!("http")
        };
        assert_eq!(h3.timeout_seconds, None);
        assert!(!s3.to_yaml().unwrap().contains("timeout_seconds"));
    }

    #[test]
    fn http_step_think_time_round_trips_and_omits_when_absent() {
        let yaml = r#"
version: 1
name: t
steps:
  - type: http
    id: s1
    name: pace
    request:
      method: GET
      url: http://x/
    think_time:
      min_ms: 100
      max_ms: 500
"#;
        let s = Scenario::from_yaml(yaml).unwrap();
        let Step::Http(h) = &s.steps[0] else {
            panic!("expected http")
        };
        assert_eq!(
            h.think_time,
            Some(ThinkTime {
                min_ms: 100,
                max_ms: 500
            })
        );
        let out = s.to_yaml().unwrap();
        assert!(out.contains("min_ms: 100"), "round-trips:\n{out}");

        // absent → no key (byte-identical to pre-feature YAML)
        let yaml2 = r#"
version: 1
name: t
steps:
  - type: http
    id: s2
    name: nopace
    request:
      method: GET
      url: http://x/
"#;
        let s2 = Scenario::from_yaml(yaml2).unwrap();
        let Step::Http(h2) = &s2.steps[0] else {
            panic!()
        };
        assert_eq!(h2.think_time, None);
        assert!(!s2.to_yaml().unwrap().contains("think_time"));
    }

    #[test]
    fn scenario_default_think_time_round_trips_and_omits_when_absent() {
        let yaml = "version: 1
name: t
default_think_time:
  min_ms: 500
  max_ms: 1000
steps:
  - type: http
    id: 01ARZ3NDEKTSV4RRFFQ69G5FAV
    name: s
    request:
      method: GET
      url: http://x/
";
        let s = Scenario::from_yaml(yaml).unwrap();
        assert_eq!(
            s.default_think_time,
            Some(ThinkTime {
                min_ms: 500,
                max_ms: 1000
            })
        );
        // round-trip: 재직렬화 → 재파싱해도 같은 값
        let s2 = Scenario::from_yaml(&s.to_yaml().unwrap()).unwrap();
        assert_eq!(s2.default_think_time, s.default_think_time);

        // 없으면 키 자체가 안 나간다(기존 시나리오 byte-identical)
        let bare = "version: 1
name: t
steps: []
";
        let b = Scenario::from_yaml(bare).unwrap();
        assert_eq!(b.default_think_time, None);
        assert!(!b.to_yaml().unwrap().contains("default_think_time"));
    }

    // ---- dynamic-vars T2: variables: BTreeMap<String, VarDecl> 통합 ----
    #[test]
    fn static_only_scenario_serializes_without_gen_keys() {
        let s = Scenario::from_yaml(FIXTURE).unwrap(); // 기존 fixture = 정적 변수만
        let out = s.to_yaml().unwrap();
        assert!(!out.contains("gen:"));
        assert_eq!(Scenario::from_yaml(&out).unwrap(), s);
    }

    #[test]
    fn generator_scenario_roundtrips() {
        let y = "version: 1\nname: g\nvariables:\n  d: {gen: date, offset: \"+7d\", tz: Asia/Seoul}\nsteps: []";
        let s = Scenario::from_yaml(y).unwrap();
        assert_eq!(Scenario::from_yaml(&s.to_yaml().unwrap()).unwrap(), s);
    }

    #[test]
    fn extract_default_roundtrips_and_is_absent_when_none() {
        let y = "- {var: a, from: body, path: $.a, default: none}\n- {var: b, from: header, name: X-B}\n";
        let v: Vec<Extract> = serde_yaml::from_str(y).unwrap();
        assert_eq!(v[0].default_value(), Some("none"));
        assert_eq!(v[1].default_value(), None);
        let out = serde_yaml::to_string(&v).unwrap();
        assert_eq!(out.matches("default:").count(), 1);
    }

    #[test]
    fn extract_default_rejections_are_value_free() {
        let long = "x".repeat(257);
        for (bad, want) in [
            ("\"\"", "extract default must not be empty"),
            ("\"a{{b}}\"", "extract default must not contain {{ or ${"),
            (
                "\"${SECRET_ENV}\"",
                "extract default must not contain {{ or ${",
            ),
            (long.as_str(), "extract default too long (max 256)"),
            (
                "\"a\\nb\"",
                "extract default must not contain control characters",
            ),
        ] {
            let y = format!("{{var: a, from: cookie, name: c, default: {bad}}}");
            let e = serde_yaml::from_str::<Extract>(&y).unwrap_err().to_string();
            assert!(e.contains(want), "{e}");
            assert!(!e.contains("SECRET_ENV"), "{e}");
        }
        // 256자는 통과, 멀티바이트는 코드포인트로 센다.
        let ok = "가".repeat(256);
        assert!(
            serde_yaml::from_str::<Extract>(&format!(
                "{{var: a, from: cookie, name: c, default: {ok}}}"
            ))
            .is_ok()
        );
        // 따옴표 붙은 숫자꼴은 문자열로 읽는다(UI가 이렇게 쓴다). 따옴표 없는 `default: 0`은 타입 에러로 거절된다(손 YAML — 수용).
        let v: Extract =
            serde_yaml::from_str("{var: a, from: cookie, name: c, default: \"0x1F\"}").unwrap();
        assert_eq!(v.default_value(), Some("0x1F"));
        assert!(
            serde_yaml::from_str::<Extract>("{var: a, from: cookie, name: c, default: 0}").is_err()
        );
        // status에는 default가 없다.
        assert!(serde_yaml::from_str::<Extract>("{var: s, from: status, default: x}").is_err());
    }
}
