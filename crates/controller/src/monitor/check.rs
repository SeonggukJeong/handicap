//! 점검 1회(`run_check`)와 순수 판정(`judge`) — spec §6.1–6.2.
//!
//! 벽 화면에 나가는 `reason`은 이 파일의 고정 문구 + 시나리오 작성자의 스텝 이름뿐이다.
//! 엔진 error 원문은 `starts_with` 분류에만 쓰고 절대 `reason`에 싣지 않는다.
//! 단 조건 판정 결과일 때만 사용자가 고른 경로의 실제 값·비교값이 `reason`/`detail`에 나간다
//! (`shown`으로 제어·서식 문자를 공백으로 바꾸고 200자로 자른 뒤).

use std::collections::BTreeMap;
use std::time::Duration;

use handicap_engine::checks::CheckOp;
use handicap_engine::checks::cmp::{
    BodyJson, CmpOpts, Got, contains_passes, eq_passes, got_from_json, normalize, order_passes,
};
use handicap_engine::mix::main_mix;
use handicap_engine::{
    HttpStep, Scenario, ScenarioTrace, StatusVerdict, Step, StepKind, StepTrace, TraceOptions,
    TracedResponse, judge_status, trace_scenario,
};
use serde::{Deserialize, Serialize};

use super::config::{
    AUTH_HEADERS, Condition, ConditionOp, ConditionSource, DisplaySource, LatencySource,
    PanelConfig, one_of_candidates, parse_finite,
};
use crate::store::{self, Db};

/// 점검 1회 요청 상한 — 설정 `max_test_run_requests`와 무관(spec §6.1).
pub const MONITOR_MAX_REQUESTS: u32 = 50;

pub const REASON_SCENARIO_MISSING: &str = "시나리오를 찾을 수 없음";
pub const REASON_ENV_MISSING: &str = "환경을 찾을 수 없음";
pub const REASON_SCENARIO_INVALID: &str = "시나리오 오류";
pub const REASON_LATENCY_STEP_MISSING: &str = "응답 시간 기준 스텝 없음";
pub const REASON_REQUEST_CAP: &str = "요청 수 상한(50) 초과";
pub const REASON_TRACE_ERROR: &str = "시나리오 실행 오류";
pub const REASON_MIX_UNSUPPORTED: &str = "흐름 나누기 지원 안 함";
pub const REASON_LOOP_EXHAUSTED: &str = "조건 반복 최대 횟수 도달";
pub const REASON_JUDGE_ROW_CAP: &str = "판정 줄 상한 초과";
pub const REASON_BAD_REQUEST_BUILD: &str = "요청 구성 오류";
pub const REASON_READ_BODY: &str = "응답 본문 읽기 실패";
/// 본문 검사 줄 실패(trace 오류 글이 `body check`로 시작) — 받은 값은 싣지 않는다(R8).
pub const REASON_BODY_CHECK: &str = "본문 검사 실패";
pub const REASON_EXTRACT: &str = "값 추출 실패";
pub const REASON_REQUEST_FAILED: &str = "요청 실패";
pub const REASON_UNBOUND_VAR: &str = "변수 미설정";
pub const REASON_COND_STEP_MISSING: &str = "조건 기준 스텝 없음";
pub const REASON_COND_STEP_NOT_RUN: &str = "조건 스텝 미실행";
pub const REASON_BODY_NOT_JSON: &str = "본문이 JSON 아님";
pub const REASON_BODY_TOO_LARGE: &str = "응답 본문이 너무 큼";
pub const REASON_NO_VALUE: &str = "값 없음";
pub const REASON_EMPTY: &str = "비어 있음";
pub const REASON_VALUE_DIFFERS: &str = "값 다름";
const REASON_NOT_CONTAINED_TAIL: &str = "\" 포함 안 됨";

/// 조건 결과 `reason`·`detail`의 문자 수 상한.
pub const SHOWN_MAX_CHARS: usize = 200;

/// Unicode 서식 문자(Cf) 코드포인트 — 새 의존성 없이 하드코딩.
fn is_format_char(c: char) -> bool {
    matches!(c as u32,
        0x00AD
        | 0x0600..=0x0605
        | 0x061C
        | 0x06DD
        | 0x070F
        | 0x0890..=0x0891
        | 0x08E2
        | 0x180E
        | 0x200B..=0x200F
        | 0x202A..=0x202E
        | 0x2060..=0x2064
        | 0x2066..=0x206F
        | 0xFEFF
        | 0xFFF9..=0xFFFB
        | 0x110BD
        | 0x110CD
        | 0x13430..=0x1343F
        | 0x1BCA0..=0x1BCA3
        | 0x1D173..=0x1D17A
        | 0xE0001
        | 0xE0020..=0xE007F)
}

/// 제어·서식·줄/문단 구분 문자를 공백 하나로 바꾼다.
fn normalize_chars(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_control() || c == '\u{2028}' || c == '\u{2029}' || is_format_char(c) {
                ' '
            } else {
                c
            }
        })
        .collect()
}

/// 벽 화면에 나가는 사용자 값의 정규화 + 200자(문자 경계) 상한(`…`).
pub(crate) fn shown(s: &str) -> String {
    // normalize_chars is 1:1 per char, so cutting first is identical but avoids
    // allocating full-size copies of a huge body: SHOWN_MAX_CHARS + 1 chars are
    // enough to tell whether the `…` is needed.
    let head: String = s.chars().take(SHOWN_MAX_CHARS + 1).collect();
    let n = normalize_chars(&head);
    if n.chars().count() <= SHOWN_MAX_CHARS {
        return n;
    }
    let mut out: String = n.chars().take(SHOWN_MAX_CHARS - 1).collect();
    out.push('…');
    out
}

/// `"{비교값}" 포함 안 됨` — 비교값을 먼저 줄여 꼬리가 항상 남는다.
fn reason_not_contained(needle: &str) -> String {
    let n = normalize_chars(needle);
    let overhead = 1 + REASON_NOT_CONTAINED_TAIL.chars().count();
    let max = SHOWN_MAX_CHARS - overhead;
    let body = if n.chars().count() > max {
        let mut t: String = n.chars().take(max - 1).collect();
        t.push('…');
        t
    } else {
        n
    };
    format!("\"{body}{REASON_NOT_CONTAINED_TAIL}")
}

pub(crate) fn reason_timeout(secs: u32) -> String {
    format!("시간 초과({secs}초)")
}

/// 잘린(`truncated`) trace의 사유 글자 — 순서는 요청 수 상한 → 판정 줄 상한 → 시간 초과.
/// 판정 줄 상한은 엔진 `judge_rows_exhausted`가 판정한다. 줄의 `branch_eval`을 읽으므로
/// 가공 전 trace로 불러야 한다(`build_record_body`가 `branch_eval`을 비우기 전).
pub(crate) fn truncated_reason(trace: &ScenarioTrace, timeout_secs: u32) -> String {
    let http_rows = trace
        .steps
        .iter()
        .filter(|s| s.kind == StepKind::Http)
        .count();
    if http_rows >= MONITOR_MAX_REQUESTS as usize {
        REASON_REQUEST_CAP.to_string()
    } else if handicap_engine::trace::judge_rows_exhausted(&trace.steps, MONITOR_MAX_REQUESTS) {
        REASON_JUDGE_ROW_CAP.to_string()
    } else {
        reason_timeout(timeout_secs)
    }
}

pub const REASON_UPSTREAM: &str = "앞 단계 실패";
pub const REASON_BRANCH_VALUE_MISSING: &str = "분기 값 없음";

fn reason_http(status: u16) -> String {
    format!("HTTP {status}")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Ok,
    Fail,
    ConfigError,
    /// 앞 단계 실패로 이 칸을 확인하지 못함.
    UpstreamFailed,
    /// 분기가 이 칸을 지나치지 않아 제외됨.
    BranchSkipped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckResult {
    /// 점검 시작 시각 epoch ms.
    pub at_ms: i64,
    pub verdict: Verdict,
    pub latency_ms: Option<u64>,
    pub reason: Option<String>,
    /// 작은 줄 — 조건 판정 결과에만 `Some`(항상 직렬화, null 포함).
    pub detail: Option<String>,
    /// 벽 표시 전용 값 — `display_items`와 같은 길이·순서(trace 없으면 빈 배열). 항상 직렬화.
    pub display: Vec<Option<String>>,
}

impl CheckResult {
    fn with_reason(at_ms: i64, verdict: Verdict, reason: impl Into<String>) -> Self {
        Self {
            at_ms,
            verdict,
            latency_ms: None,
            reason: Some(reason.into()),
            detail: None,
            display: Vec::new(),
        }
    }

    /// 조건 판정 결과 — `reason`·`detail` 둘 다 `shown`을 통과한다.
    fn cond_result(at_ms: i64, verdict: Verdict, reason: &str, detail: &str) -> Self {
        Self {
            at_ms,
            verdict,
            latency_ms: None,
            reason: Some(shown(reason)),
            detail: Some(shown(detail)),
            display: Vec::new(),
        }
    }
}

fn target_label(c: &Condition) -> String {
    match c.source {
        ConditionSource::Body => {
            if c.path == "$" {
                "본문".to_string()
            } else if let Some(rest) = c.path.strip_prefix("$.") {
                rest.to_string()
            } else if c.path.starts_with("$[") {
                c.path[1..].to_string()
            } else {
                c.path.clone()
            }
        }
        ConditionSource::Header => format!("헤더 {}", c.path),
        ConditionSource::Status => "상태코드".to_string(),
        ConditionSource::BodyText => "본문 전체".to_string(),
    }
}

fn rule_label(op: ConditionOp) -> &'static str {
    match op {
        ConditionOp::Exists => "키 있음",
        ConditionOp::NotEmpty => "값 있음",
        ConditionOp::Eq => "=",
        ConditionOp::Ne => "≠",
        ConditionOp::Contains => "글자 포함",
        ConditionOp::Gt => ">",
        ConditionOp::Lt => "<",
        ConditionOp::Gte => "≥",
        ConditionOp::Lte => "≤",
        ConditionOp::OneOf => "∈",
    }
}

/// `{대상} {기호}[ {비교값}][ · {스텝 이름}]` — 정규화 전 원문(호출부가 `shown`).
fn condition_detail(c: &Condition, step_name: Option<&str>) -> String {
    let mut s = format!("{} {}", target_label(c), rule_label(c.op));
    if c.op.needs_value() {
        s.push(' ');
        if c.op == ConditionOp::OneOf {
            s.push('{');
            s.push_str(&one_of_candidates(&c.value).join(", "));
            s.push('}');
        } else if c.value.is_empty() {
            s.push_str("\"\"");
        } else {
            s.push_str(&c.value);
        }
    }
    if let Some(n) = step_name {
        s.push_str(" · ");
        s.push_str(n);
    }
    s
}

/// 조건 스텝이 시나리오 http 스텝이 아니면 설정 오류(요청 전·judge 공유).
fn condition_step_missing(
    scenario: &Scenario,
    panel: &PanelConfig,
    at_ms: i64,
) -> Option<CheckResult> {
    if panel.conditions.is_empty() {
        return None;
    }
    let mut all = Vec::new();
    collect_scenario_http_steps(scenario, &mut all);
    let c = panel
        .conditions
        .iter()
        .find(|c| !all.iter().any(|h| h.id == c.step_id))?;
    Some(CheckResult::cond_result(
        at_ms,
        Verdict::ConfigError,
        REASON_COND_STEP_MISSING,
        &condition_detail(c, None),
    ))
}

/// 받은 값 — 고정 사유(본문이 너무 큼·JSON 아님), 경로·헤더 없음, 또는 비교할 값.
/// 비교 규칙은 엔진 `checks::cmp` 한 곳(부하 run의 본문 검사 줄과 같은 판정기, spec R6).
enum Actual<'r> {
    Fixed(&'static str),
    Missing,
    Val(Got<'r>),
}

/// 헤더·상태 코드·본문 전체의 받은 값(글자뿐 — 수·빈 그릇 아님).
fn text_got(text: std::borrow::Cow<'_, str>) -> Got<'_> {
    Got {
        text,
        num: None,
        empty_container: false,
    }
}

/// 본문 JSON은 `BodyJson::parse(&resp.body)` — 엔진 부하 경로와 달리 바이트가 아니라 trace 응답 글자에서
/// 읽는다(옛 모니터와 같은 입력). 헤더 값·본문 전체는 빌려 읽는다(복사 없음).
fn actual_value<'r>(
    c: &Condition,
    resp: &'r TracedResponse,
    json: Option<&BodyJson<'static>>,
) -> Actual<'r> {
    match c.source {
        ConditionSource::Body => {
            if resp.body_truncated {
                return Actual::Fixed(REASON_BODY_TOO_LARGE);
            }
            let Some(json) = json else {
                return Actual::Fixed(REASON_BODY_NOT_JSON);
            };
            match json.path_first(&c.path) {
                None => Actual::Missing,
                Some(v) => Actual::Val(got_from_json(&v)),
            }
        }
        ConditionSource::Header => {
            let name = c.path.trim();
            match resp
                .headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(name))
            {
                Some((_, v)) => Actual::Val(text_got(std::borrow::Cow::Borrowed(v))),
                None => Actual::Missing,
            }
        }
        ConditionSource::Status => {
            Actual::Val(text_got(std::borrow::Cow::Owned(resp.status.to_string())))
        }
        ConditionSource::BodyText => {
            if resp.body_truncated {
                Actual::Fixed(REASON_BODY_TOO_LARGE)
            } else {
                Actual::Val(text_got(std::borrow::Cow::Borrowed(&resp.body)))
            }
        }
    }
}

/// 크다/작다 연산자 → 엔진 `CheckOp`.
fn order_op(op: ConditionOp) -> Option<CheckOp> {
    match op {
        ConditionOp::Gt => Some(CheckOp::Gt),
        ConditionOp::Lt => Some(CheckOp::Lt),
        ConditionOp::Gte => Some(CheckOp::Gte),
        ConditionOp::Lte => Some(CheckOp::Lte),
        _ => None,
    }
}

/// 칸 조건 하나의 통과 — 연산자를 엔진 비교 함수에 잇는다. `one_of`는 지금처럼 후보를 늘 trim한
/// 목록(`one_of_candidates`) 각각을 같음으로 본다.
fn op_passes(c: &Condition, got: &Got) -> bool {
    let opts = CmpOpts {
        ignore_case: c.ignore_case,
        trim: c.trim,
    };
    let eq = |expected: &str| {
        eq_passes(
            got,
            expected,
            &normalize(expected, opts),
            parse_finite(expected),
            opts,
        )
    };
    match c.op {
        ConditionOp::Exists => true,
        ConditionOp::NotEmpty => !got.text.is_empty() && !got.empty_container,
        ConditionOp::Eq => eq(&c.value),
        ConditionOp::Ne => !eq(&c.value),
        ConditionOp::Contains => {
            contains_passes(&got.text, &c.value, &normalize(&c.value, opts), opts)
        }
        ConditionOp::Gt | ConditionOp::Lt | ConditionOp::Gte | ConditionOp::Lte => {
            match (order_op(c.op), parse_finite(&c.value)) {
                (Some(op), Some(b)) => order_passes(op, &got.text, b),
                _ => false,
            }
        }
        ConditionOp::OneOf => one_of_candidates(&c.value).into_iter().any(eq),
    }
}

/// 조건을 위에서부터 평가 — 처음 깨진 하나만. 전부 통과면 `None`.
pub(crate) fn eval_conditions(
    all: &[&HttpStep],
    panel: &PanelConfig,
    trace: &ScenarioTrace,
    at_ms: i64,
) -> Option<CheckResult> {
    // 스텝 trace 인덱스 → 본문 JSON(한 판정 안에서 한 번만 파싱).
    let mut json_cache: std::collections::HashMap<usize, Option<BodyJson<'static>>> =
        std::collections::HashMap::new();
    for c in &panel.conditions {
        let name = (all.len() >= 2)
            .then(|| {
                all.iter()
                    .find(|h| h.id == c.step_id)
                    .map(|h| h.name.as_str())
            })
            .flatten();
        let detail = condition_detail(c, name);
        let fail = |reason: &str| {
            Some(CheckResult::cond_result(
                at_ms,
                Verdict::Fail,
                reason,
                &detail,
            ))
        };
        let Some((idx, resp)) = trace
            .steps
            .iter()
            .enumerate()
            .rfind(|(_, s)| s.kind == StepKind::Http && s.step_id == c.step_id)
            .and_then(|(i, s)| s.response.as_ref().map(|r| (i, r)))
        else {
            return fail(REASON_COND_STEP_NOT_RUN);
        };
        let json = if c.source == ConditionSource::Body && !resp.body_truncated {
            json_cache
                .entry(idx)
                .or_insert_with(|| BodyJson::parse(&resp.body))
                .as_ref()
        } else {
            None
        };
        match actual_value(c, resp, json) {
            Actual::Fixed(r) => return fail(r),
            Actual::Missing => return fail(REASON_NO_VALUE),
            Actual::Val(got) => {
                if op_passes(c, &got) {
                    continue;
                }
                if c.source == ConditionSource::BodyText && c.op == ConditionOp::Contains {
                    return fail(&reason_not_contained(&c.value));
                }
                if got.text.is_empty() || got.empty_container {
                    return fail(REASON_EMPTY);
                }
                // 인증 헤더의 실제 값은 사유(벽 큰 줄·보관 기록·REST)에 싣지 않는다.
                // 조건 자체는 허용(`set-cookie 키 있음`은 정당) — 값 대신 고정 문구만.
                if c.source == ConditionSource::Header
                    && AUTH_HEADERS
                        .iter()
                        .any(|h| c.path.trim().eq_ignore_ascii_case(h))
                {
                    return fail(REASON_VALUE_DIFFERS);
                }
                return fail(&got.text);
            }
        }
    }
    None
}

/// 시나리오의 http 스텝 전부 — 준비 스텝 먼저, 그다음 본 스텝.
pub(crate) fn collect_scenario_http_steps<'a>(scenario: &'a Scenario, out: &mut Vec<&'a HttpStep>) {
    collect_http_steps(scenario.setup_steps(), out);
    collect_http_steps(&scenario.steps, out);
}

/// 스텝 목록의 http 스텝 전부(loop/if/parallel/mix 재귀).
pub(crate) fn collect_http_steps<'a>(steps: &'a [Step], out: &mut Vec<&'a HttpStep>) {
    for s in steps {
        match s {
            Step::Http(h) => out.push(h),
            Step::Loop(l) => collect_http_steps(&l.do_, out),
            Step::If(i) => {
                collect_http_steps(&i.then_, out);
                for e in &i.elif {
                    collect_http_steps(&e.then_, out);
                }
                collect_http_steps(&i.else_, out);
            }
            Step::Parallel(p) => {
                for b in &p.branches {
                    collect_http_steps(&b.steps, out);
                }
            }
            Step::Mix(m) => {
                for f in &m.flows {
                    collect_http_steps(&f.steps, out);
                }
            }
        }
    }
}

fn latency_step_exists(scenario: &Scenario, panel: &PanelConfig) -> bool {
    match &panel.latency_source {
        LatencySource::Total => true,
        LatencySource::Step { step_id } => {
            let mut all = Vec::new();
            collect_scenario_http_steps(scenario, &mut all);
            all.iter().any(|h| &h.id == step_id)
        }
    }
}

/// 그 스텝의 상태 코드 판정이 통과가 아니면(검사 줄 불일치 또는 검사 없는 스텝의 400 이상) 응답 status.
fn status_mismatch(http: Option<&HttpStep>, st: &StepTrace) -> Option<u16> {
    let resp = st.response.as_ref()?;
    let h = http?;
    (!matches!(judge_status(&h.assert, resp.status), StatusVerdict::Pass)).then_some(resp.status)
}

/// 실패한 스텝 한 개의 사유(접미 제외). 분류 순서는 task-2 brief 정본:
/// ① invalid header ② 상태 코드 판정 실패(검사 불일치·기본 규칙) ③ 본문 검사 줄(`body check`) ④ read body
/// ⑤ 그 외(응답 있음) ⑥ 응답 없음.
pub(crate) fn classify(http: Option<&HttpStep>, st: &StepTrace, err: &str) -> String {
    if err.starts_with("invalid header") {
        return REASON_BAD_REQUEST_BUILD.to_string();
    }
    let Some(resp) = &st.response else {
        return REASON_REQUEST_FAILED.to_string();
    };
    if status_mismatch(http, st).is_some() {
        return reason_http(resp.status);
    }
    if err.starts_with("body check") {
        return REASON_BODY_CHECK.to_string();
    }
    if err.starts_with("read body:") {
        return REASON_READ_BODY.to_string();
    }
    REASON_EXTRACT.to_string()
}

/// 스텝 표시 이름 — 이름이 비었거나 시나리오에 없으면 id.
pub(super) fn step_label(h: Option<&HttpStep>, id: &str) -> String {
    match h {
        Some(h) if !h.name.trim().is_empty() => h.name.clone(),
        _ => id.to_string(),
    }
}

/// 조건 반복이 최대 횟수를 다 쓰고 끝났으면 그 반복 id. `ended_by_loop`만으로는 모자라다 —
/// 한 회차가 통째로 못 보내 끝난 경우에도 달리는데 그땐 `exhausted` 판정 행이 없다
/// (blank-var-url-guard).
pub(super) fn loop_exhausted(trace: &ScenarioTrace) -> Option<&str> {
    let id = trace.ended_by_loop.as_deref()?;
    trace
        .steps
        .iter()
        .any(|s| {
            s.kind == StepKind::Loop && s.step_id == id && s.branch.as_deref() == Some("exhausted")
        })
        .then_some(id)
}

/// 순수 판정 — spec §6.2.
pub fn judge(
    scenario: &Scenario,
    panel: &PanelConfig,
    trace: &ScenarioTrace,
    at_ms: i64,
) -> CheckResult {
    if !latency_step_exists(scenario, panel) {
        return CheckResult::with_reason(at_ms, Verdict::ConfigError, REASON_LATENCY_STEP_MISSING);
    }
    if let Some(r) = condition_step_missing(scenario, panel, at_ms) {
        return r;
    }
    if trace.truncated {
        let reason = truncated_reason(trace, panel.timeout_seconds);
        return CheckResult::with_reason(at_ms, Verdict::Fail, reason);
    }
    if trace.error.is_some() {
        return CheckResult::with_reason(at_ms, Verdict::Fail, REASON_TRACE_ERROR);
    }
    let mut all = Vec::new();
    collect_scenario_http_steps(scenario, &mut all);

    let first_error = trace
        .steps
        .iter()
        .filter(|s| s.kind == StepKind::Http)
        .find_map(|s| s.error.as_deref().map(|e| (s, e)));
    // 보내지 않은 행(비워진 값이 주소에 쓰임)은 변수 미설정·분류보다, 그리고 조건 반복 종료
    // (`ended_by_loop`)보다 먼저 — 앞 단계 실패. 스스로 잠긴 반복은 막힌 회차에서 끝나므로
    // `ended_by_loop`이 함께 붙는데, 원인은 최대 횟수가 아니라 빠진 값이다(blank-var-url-guard G3).
    if let Some((st, _)) = first_error
        && let Some(b) = st.blocked.as_ref()
    {
        let http = all.iter().copied().find(|h| h.id == st.step_id);
        let blocked = step_label(http, &st.step_id);
        let cause = step_label(all.iter().copied().find(|h| h.id == b.by_step), &b.by_step);
        return CheckResult::cond_result(
            at_ms,
            Verdict::Fail,
            REASON_UPSTREAM,
            &format!("{blocked} · {cause} · {REASON_NO_VALUE}"),
        );
    }
    if loop_exhausted(trace).is_some() {
        return CheckResult::with_reason(at_ms, Verdict::Fail, REASON_LOOP_EXHAUSTED);
    }

    if let Some((st, err)) = first_error {
        let http = all.iter().copied().find(|h| h.id == st.step_id);
        // 치환 안 된 변수는 시스템 장애가 아니라 설정 오류 — 빨강(Fail)이 아니라 설정 오류로.
        let (verdict, mut reason) = if st.unbound_vars.is_empty() {
            (Verdict::Fail, classify(http, st, err))
        } else {
            (Verdict::ConfigError, REASON_UNBOUND_VAR.to_string())
        };
        if all.len() >= 2
            && let Some(h) = http
        {
            reason = format!("{reason} · {}", h.name);
        }
        return CheckResult::with_reason(at_ms, verdict, reason);
    }

    if let Some(r) = eval_conditions(&all, panel, trace, at_ms) {
        return r;
    }

    let latency_ms = match &panel.latency_source {
        LatencySource::Total => Some(trace.total_ms),
        LatencySource::Step { step_id } => trace
            .steps
            .iter()
            .rfind(|s| s.kind == StepKind::Http && &s.step_id == step_id)
            .and_then(|s| s.response.as_ref())
            .map(|r| r.latency_ms),
    };
    CheckResult {
        at_ms,
        verdict: Verdict::Ok,
        latency_ms,
        reason: None,
        detail: None,
        display: Vec::new(),
    }
}

/// 표시 전용 항목 값 추출 — 조건과 같은 "마지막 http 실행" 응답에서. 없으면 `None`.
pub(crate) fn display_values(panel: &PanelConfig, trace: &ScenarioTrace) -> Vec<Option<String>> {
    let mut json_cache: std::collections::HashMap<usize, Option<BodyJson<'static>>> =
        std::collections::HashMap::new();
    panel
        .display_items
        .iter()
        .map(|it| {
            let (idx, resp) = trace
                .steps
                .iter()
                .enumerate()
                .rfind(|(_, s)| s.kind == StepKind::Http && s.step_id == it.step_id)
                .and_then(|(i, s)| s.response.as_ref().map(|r| (i, r)))?;
            match it.source {
                DisplaySource::Body => {
                    if resp.body_truncated {
                        return None;
                    }
                    let json = json_cache
                        .entry(idx)
                        .or_insert_with(|| BodyJson::parse(&resp.body))
                        .as_ref()?;
                    json.path_first(&it.path)
                        .map(|v| shown(&got_from_json(&v).text))
                }
                DisplaySource::Header => resp
                    .headers
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case(it.path.trim()))
                    .map(|(_, v)| shown(v)),
                DisplaySource::Status => Some(resp.status.to_string()),
            }
        })
        .collect()
}

/// 점검 실행 전 DB에서 시나리오·환경을 다시 읽는다. 실패 시 고정 설정 오류 사유.
pub(crate) async fn load_scenario_env(
    db: &Db,
    scenario_id: &str,
    environment_id: Option<&str>,
) -> Result<(Scenario, BTreeMap<String, String>), &'static str> {
    let Ok(Some(row)) = store::scenarios::get(db, scenario_id).await else {
        return Err(REASON_SCENARIO_MISSING);
    };
    let Ok(scenario) = Scenario::from_yaml(&row.yaml) else {
        return Err(REASON_SCENARIO_INVALID);
    };
    if main_mix(&scenario.steps).is_some() {
        return Err(REASON_MIX_UNSUPPORTED);
    }
    let env: BTreeMap<String, String> = match environment_id {
        None => BTreeMap::new(),
        Some(id) => match store::environments::get(db, id).await {
            Ok(Some(e)) => e.vars,
            _ => return Err(REASON_ENV_MISSING),
        },
    };
    Ok((scenario, env))
}

/// 점검 1회 — spec §6.1. 매번 DB에서 시나리오·환경을 다시 읽는다.
pub async fn run_check(db: &Db, panel: &PanelConfig) -> (Option<ScenarioTrace>, CheckResult) {
    let at_ms = store::now_ms();
    let cfg_err = |reason: &str| {
        (
            None,
            CheckResult::with_reason(at_ms, Verdict::ConfigError, reason),
        )
    };

    let (scenario, env) =
        match load_scenario_env(db, &panel.scenario_id, panel.environment_id.as_deref()).await {
            Ok(v) => v,
            Err(reason) => return cfg_err(reason),
        };
    // 요청을 내보내기 전에 기준 스텝부터 확인 — 설정 오류에 부하를 쓰지 않는다.
    if !latency_step_exists(&scenario, panel) {
        return cfg_err(REASON_LATENCY_STEP_MISSING);
    }
    if let Some(r) = condition_step_missing(&scenario, panel, at_ms) {
        return (None, r);
    }

    let timeout = Duration::from_secs(u64::from(panel.timeout_seconds));
    let opts = TraceOptions {
        env,
        max_requests: MONITOR_MAX_REQUESTS,
        max_wall: timeout,
        apply_think_time: false,
    };
    match tokio::time::timeout(timeout, trace_scenario(&scenario, &opts)).await {
        Err(_) => (
            None,
            CheckResult::with_reason(at_ms, Verdict::Fail, reason_timeout(panel.timeout_seconds)),
        ),
        Ok(trace) => {
            let mut result = judge(&scenario, panel, &trace, at_ms);
            result.display = display_values(panel, &trace);
            (Some(trace), result)
        }
    }
}

/// 이 슬라이스(body-check A1) 전의 모니터 칸 조건 판정 코드 — 동등성 테스트
/// (`equivalence_all_sources_ops_options`) 전용 사본. 고치지 말 것: 새 판정기(엔진 `checks::cmp`)가
/// 옛 결과(통과/실패·사유 글)를 그대로 내는지 대조하는 기준이다. 바뀌지 않은 도우미
/// (`condition_detail`·`reason_not_contained`·`CheckResult::cond_result`)는 상위 모듈 것을 쓴다.
#[cfg(test)]
mod reference {
    use handicap_engine::extract::{jsonpath_first, stringify};
    use handicap_engine::json_unwrap::{parse_body_json, unwrap_json_str, unwrap_nested};
    use handicap_engine::{HttpStep, ScenarioTrace, StepKind, TracedResponse};

    use super::super::config::{
        AUTH_HEADERS, Condition, ConditionOp, ConditionSource, PanelConfig, one_of_candidates,
    };
    use super::{
        CheckResult, REASON_BODY_NOT_JSON, REASON_BODY_TOO_LARGE, REASON_COND_STEP_NOT_RUN,
        REASON_EMPTY, REASON_NO_VALUE, REASON_VALUE_DIFFERS, Verdict, condition_detail,
        reason_not_contained,
    };

    /// 옛 `config::parse_finite`.
    pub(super) fn parse_finite(s: &str) -> Option<f64> {
        s.trim().parse::<f64>().ok().filter(|v| v.is_finite())
    }

    /// 받은 값의 글자 — 숫자는 `monitor::number`(GUI `String(v)`와 같은 글자), 그 밖은 엔진 `stringify`.
    fn value_text(v: &serde_json::Value) -> String {
        match v {
            serde_json::Value::Number(n) => super::super::number::number_text(n),
            other => stringify(other),
        }
    }

    /// 조건·표시 값이 읽는 본문 JSON. 경로는 원래 본문(바깥만 푼 것)에서 먼저 찾고,
    /// 없을 때만 안쪽 필드의 감싼 JSON까지 푼 본문에서 다시 찾는다 — 기존에 찾히던 경로의 값은 그대로.
    pub(crate) struct BodyJson {
        shallow: serde_json::Value,
        nested: std::cell::OnceCell<Option<serde_json::Value>>,
    }

    impl BodyJson {
        pub(crate) fn parse(body: &str) -> Option<Self> {
            parse_body_json(body).map(|shallow| Self {
                shallow,
                nested: std::cell::OnceCell::new(),
            })
        }

        pub(crate) fn path_first(&self, path: &str) -> Option<serde_json::Value> {
            jsonpath_first(&self.shallow, path).or_else(|| {
                self.nested
                    .get_or_init(|| unwrap_nested(&self.shallow))
                    .as_ref()
                    .and_then(|n| jsonpath_first(n, path))
            })
        }
    }

    enum Actual {
        Fixed(&'static str),
        Missing,
        Val {
            text: String,
            num: Option<f64>,
            /// 본문 값이 빈 배열·빈 객체(`[]`·`{}`) — "값 있음"은 이를 비어 있음으로 본다.
            empty_container: bool,
        },
    }

    fn actual_value(c: &Condition, resp: &TracedResponse, json: Option<&BodyJson>) -> Actual {
        match c.source {
            ConditionSource::Body => {
                if resp.body_truncated {
                    return Actual::Fixed(REASON_BODY_TOO_LARGE);
                }
                let Some(json) = json else {
                    return Actual::Fixed(REASON_BODY_NOT_JSON);
                };
                match json.path_first(&c.path) {
                    None => Actual::Missing,
                    Some(v) => Actual::Val {
                        empty_container: match &v {
                            serde_json::Value::Array(a) => a.is_empty(),
                            serde_json::Value::Object(o) => o.is_empty(),
                            // `"[]"`·`"{}"`처럼 문자열로 감싼 빈 배열·객체도 비어 있음("값 있음" 전용).
                            serde_json::Value::String(s) => unwrap_json_str(s).is_some_and(|u| {
                                u.as_array().is_some_and(Vec::is_empty)
                                    || u.as_object().is_some_and(serde_json::Map::is_empty)
                            }),
                            _ => false,
                        },
                        text: value_text(&v),
                        num: match &v {
                            serde_json::Value::Number(n) => n.as_f64(),
                            _ => None,
                        },
                    },
                }
            }
            ConditionSource::Header => {
                let name = c.path.trim();
                match resp
                    .headers
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case(name))
                {
                    Some((_, v)) => Actual::Val {
                        text: v.clone(),
                        num: None,
                        empty_container: false,
                    },
                    None => Actual::Missing,
                }
            }
            ConditionSource::Status => Actual::Val {
                text: resp.status.to_string(),
                num: None,
                empty_container: false,
            },
            ConditionSource::BodyText => {
                if resp.body_truncated {
                    Actual::Fixed(REASON_BODY_TOO_LARGE)
                } else {
                    Actual::Val {
                        text: resp.body.clone(),
                        num: None,
                        empty_container: false,
                    }
                }
            }
        }
    }

    fn normalize_cmp(s: &str, c: &Condition) -> String {
        let s = if c.trim { s.trim() } else { s };
        if c.ignore_case {
            s.to_lowercase()
        } else {
            s.to_string()
        }
    }

    fn op_passes(c: &Condition, text: &str, num: Option<f64>, empty_container: bool) -> bool {
        match c.op {
            ConditionOp::Exists => true,
            ConditionOp::NotEmpty => !text.is_empty() && !empty_container,
            ConditionOp::Eq | ConditionOp::Ne => {
                let eq = if let Some(n) = num
                    && let Some(v) = parse_finite(&c.value)
                {
                    n == v
                } else {
                    normalize_cmp(text, c) == normalize_cmp(&c.value, c)
                };
                if c.op == ConditionOp::Eq { eq } else { !eq }
            }
            ConditionOp::Contains => normalize_cmp(text, c).contains(&normalize_cmp(&c.value, c)),
            ConditionOp::Gt | ConditionOp::Lt | ConditionOp::Gte | ConditionOp::Lte => {
                match (parse_finite(text), parse_finite(&c.value)) {
                    (Some(a), Some(b)) => match c.op {
                        ConditionOp::Gt => a > b,
                        ConditionOp::Lt => a < b,
                        ConditionOp::Gte => a >= b,
                        ConditionOp::Lte => a <= b,
                        _ => unreachable!("outer arm limits c.op to Gt/Lt/Gte/Lte"),
                    },
                    _ => false,
                }
            }
            ConditionOp::OneOf => one_of_candidates(&c.value).into_iter().any(|cand| {
                if let Some(n) = num
                    && let Some(v) = parse_finite(cand)
                {
                    n == v
                } else {
                    normalize_cmp(text, c) == normalize_cmp(cand, c)
                }
            }),
        }
    }

    /// 조건을 위에서부터 평가 — 처음 깨진 하나만. 전부 통과면 `None`.
    pub(crate) fn eval_conditions(
        all: &[&HttpStep],
        panel: &PanelConfig,
        trace: &ScenarioTrace,
        at_ms: i64,
    ) -> Option<CheckResult> {
        // 스텝 trace 인덱스 → 본문 JSON(한 판정 안에서 한 번만 파싱).
        let mut json_cache: std::collections::HashMap<usize, Option<BodyJson>> =
            std::collections::HashMap::new();
        for c in &panel.conditions {
            let name = (all.len() >= 2)
                .then(|| {
                    all.iter()
                        .find(|h| h.id == c.step_id)
                        .map(|h| h.name.as_str())
                })
                .flatten();
            let detail = condition_detail(c, name);
            let fail = |reason: &str| {
                Some(CheckResult::cond_result(
                    at_ms,
                    Verdict::Fail,
                    reason,
                    &detail,
                ))
            };
            let Some((idx, resp)) = trace
                .steps
                .iter()
                .enumerate()
                .rfind(|(_, s)| s.kind == StepKind::Http && s.step_id == c.step_id)
                .and_then(|(i, s)| s.response.as_ref().map(|r| (i, r)))
            else {
                return fail(REASON_COND_STEP_NOT_RUN);
            };
            let json = if c.source == ConditionSource::Body && !resp.body_truncated {
                json_cache
                    .entry(idx)
                    .or_insert_with(|| BodyJson::parse(&resp.body))
                    .as_ref()
            } else {
                None
            };
            match actual_value(c, resp, json) {
                Actual::Fixed(r) => return fail(r),
                Actual::Missing => return fail(REASON_NO_VALUE),
                Actual::Val {
                    text,
                    num,
                    empty_container,
                } => {
                    if op_passes(c, &text, num, empty_container) {
                        continue;
                    }
                    if c.source == ConditionSource::BodyText && c.op == ConditionOp::Contains {
                        return fail(&reason_not_contained(&c.value));
                    }
                    if text.is_empty() || empty_container {
                        return fail(REASON_EMPTY);
                    }
                    // 인증 헤더의 실제 값은 사유(벽 큰 줄·보관 기록·REST)에 싣지 않는다.
                    // 조건 자체는 허용(`set-cookie 키 있음`은 정당) — 값 대신 고정 문구만.
                    if c.source == ConditionSource::Header
                        && AUTH_HEADERS
                            .iter()
                            .any(|h| c.path.trim().eq_ignore_ascii_case(h))
                    {
                        return fail(REASON_VALUE_DIFFERS);
                    }
                    return fail(&text);
                }
            }
        }
        None
    }

    /// 표시 전용 항목의 본문 값 글자(옛 `display_values`의 본문 가지).
    pub(super) fn display_body_value(body: &str, path: &str) -> Option<String> {
        BodyJson::parse(body)?
            .path_first(path)
            .map(|v| super::shown(&value_text(&v)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use handicap_engine::json_unwrap::{parse_body_json, unwrap_nested};
    use handicap_engine::{TracedRequest, TracedResponse};
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const A: &str = "01HX0000000000000000000001";
    const B: &str = "01HX0000000000000000000002";

    fn one_step() -> Scenario {
        Scenario::from_yaml(&format!(
            "version: 1\nname: s\nsteps:\n  - id: \"{A}\"\n    name: 인증\n    type: http\n    request: {{ method: GET, url: \"http://x/a\" }}\n    assert:\n      - status: 200\n"
        ))
        .unwrap()
    }

    fn two_steps() -> Scenario {
        Scenario::from_yaml(&format!(
            "version: 1\nname: s\nsteps:\n  - id: \"{A}\"\n    name: 인증\n    type: http\n    request: {{ method: GET, url: \"http://x/a\" }}\n    assert:\n      - status: 200\n  - id: \"{B}\"\n    name: 조회\n    type: http\n    request: {{ method: GET, url: \"http://x/b\" }}\n"
        ))
        .unwrap()
    }

    fn nested() -> Scenario {
        let c = "01HX0000000000000000000003";
        let d = "01HX0000000000000000000004";
        let e = "01HX0000000000000000000005";
        let f = "01HX0000000000000000000006";
        Scenario::from_yaml(&format!(
            r#"version: 1
name: n
steps:
  - id: "{c}"
    name: L
    type: loop
    repeat: 2
    do:
      - id: "{A}"
        name: in-loop
        type: http
        request: {{ method: GET, url: "http://x/a" }}
  - id: "{d}"
    name: I
    type: if
    cond: {{ left: "1", op: eq, right: "1" }}
    then:
      - id: "{B}"
        name: in-then
        type: http
        request: {{ method: GET, url: "http://x/b" }}
    else:
      - id: "{e}"
        name: in-else
        type: http
        request: {{ method: GET, url: "http://x/e" }}
  - id: "{f}"
    name: P
    type: parallel
    branches:
      - name: br
        steps:
          - id: "01HX0000000000000000000007"
            name: in-par
            type: http
            request: {{ method: GET, url: "http://x/p" }}
"#
        ))
        .unwrap()
    }

    fn resp(status: u16, latency: u64) -> TracedResponse {
        TracedResponse {
            status,
            latency_ms: latency,
            download_ms: None,
            headers: BTreeMap::new(),
            set_cookies: vec![],
            body: "SECRET-BODY".into(),
            body_truncated: false,
        }
    }

    fn st(id: &str, response: Option<TracedResponse>, error: Option<&str>) -> StepTrace {
        StepTrace {
            step_id: id.into(),
            kind: StepKind::Http,
            loop_index: None,
            branch: None,
            request: Some(TracedRequest {
                method: "GET".into(),
                url: "http://secret/url".into(),
                headers: BTreeMap::new(),
                body: None,
            }),
            response,
            extracted: BTreeMap::new(),
            unbound_vars: vec![],
            error: error.map(String::from),
            branch_eval: vec![],
            timed_out: false,
            blocked: None,
            defaulted: Vec::new(),
            section: None,
            flow: None,
        }
    }

    fn tr(steps: Vec<StepTrace>) -> ScenarioTrace {
        ScenarioTrace {
            ok: steps.iter().all(|s| s.error.is_none()),
            total_ms: 777,
            steps,
            final_vars: BTreeMap::new(),
            truncated: false,
            error: None,
            ended_by_loop: None,
            setup_failed: false,
            setup_ms: None,
            flows: Vec::new(),
        }
    }

    fn panel(src: LatencySource) -> PanelConfig {
        PanelConfig {
            scenario_id: "sc".into(),
            latency_source: src,
            timeout_seconds: 5,
            ..PanelConfig::default()
        }
    }

    fn fail_reason(s: &Scenario, t: &ScenarioTrace) -> String {
        let r = judge(s, &panel(LatencySource::Total), t, 1);
        assert_eq!(r.verdict, Verdict::Fail);
        assert_eq!(r.latency_ms, None);
        r.reason.unwrap()
    }

    const POLL: &str = "01HX00000000000000000000P1";
    const DEL: &str = "01HX00000000000000000000D1";

    fn blocked_flow() -> Scenario {
        Scenario::from_yaml(&format!(
            "version: 1\nname: s\nsteps:\n  - id: \"{POLL}\"\n    name: 상태 조회\n    type: http\n    request: {{ method: GET, url: \"http://x/p\" }}\n  - id: \"{DEL}\"\n    name: 주문 삭제\n    type: http\n    request: {{ method: GET, url: \"http://x/d\" }}\n"
        ))
        .unwrap()
    }

    fn blocked_st() -> StepTrace {
        let mut row = st(DEL, None, Some("not sent: blank value in url"));
        row.request = None;
        row.blocked = Some(handicap_engine::BlockedInfo {
            vars: vec!["orderId".into()],
            by_step: POLL.into(),
        });
        row
    }

    #[test]
    fn monitor_check_fails_on_setup_failed() {
        let y = format!(
            "version: 1\nname: s\nsetup:\n  steps:\n    - id: \"{A}\"\n      name: 로그인\n      type: http\n      request: {{ method: POST, url: \"http://x/login\" }}\n      assert:\n        - status: 200\nsteps:\n  - id: \"{B}\"\n    name: 조회\n    type: http\n    request: {{ method: GET, url: \"http://x/b\" }}\n"
        );
        let s = Scenario::from_yaml(&y).unwrap();
        let mut row = st(A, Some(resp(401, 3)), Some("assertion failed"));
        row.section = Some(handicap_engine::Section::Setup);
        let mut t = tr(vec![row]);
        t.setup_failed = true;
        let r = judge(&s, &panel(LatencySource::Total), &t, 1);
        assert_eq!(r.verdict, Verdict::Fail, "{r:?}");
        assert_eq!(r.reason.as_deref(), Some("HTTP 401 · 로그인"), "{r:?}");
    }

    #[test]
    fn flow_cell_blocked() {
        let t = tr(vec![st(POLL, Some(resp(200, 3)), None), blocked_st()]);
        let r = judge(&blocked_flow(), &panel(LatencySource::Total), &t, 1);
        assert_eq!(r.verdict, Verdict::Fail, "{r:?}");
        assert_eq!(r.reason.as_deref(), Some("앞 단계 실패"));
        assert_eq!(r.detail.as_deref(), Some("주문 삭제 · 상태 조회 · 값 없음"));
        assert_eq!(r.latency_ms, None);
    }

    #[test]
    fn flow_cell_blocked_whitespace_name_uses_id() {
        let s = Scenario::from_yaml(&format!(
            "version: 1\nname: s\nsteps:\n  - id: \"{POLL}\"\n    name: 상태 조회\n    type: http\n    request: {{ method: GET, url: \"http://x/p\" }}\n  - id: \"{DEL}\"\n    name: \" \"\n    type: http\n    request: {{ method: GET, url: \"http://x/d\" }}\n"
        ))
        .unwrap();
        let t = tr(vec![st(POLL, Some(resp(200, 3)), None), blocked_st()]);
        let r = judge(&s, &panel(LatencySource::Total), &t, 1);
        assert_eq!(
            r.detail.as_deref(),
            Some("01HX00000000000000000000D1 · 상태 조회 · 값 없음")
        );
    }

    /// 스스로 잠긴 조건 반복: 회차 1은 보내고 회차 2는 자기 값이 비어 막힌다 → trace는 그 회차를
    /// 끝내며 `ended_by_loop`을 단다. 사유는 반복 최대 횟수가 아니라 막힌 행(앞 단계 실패)이다.
    #[test]
    fn blocked_wins_over_ended_by_loop() {
        const LP: &str = "01HX0000000000000000000009";
        let s = Scenario::from_yaml(&format!(
            "version: 1\nname: s\nsteps:\n  - id: \"{LP}\"\n    name: 대기\n    type: loop\n    while: {{ left: \"{{{{state}}}}\", op: ne, right: \"DONE\" }}\n    do:\n      - id: \"{POLL}\"\n        name: 상태 조회\n        type: http\n        request: {{ method: GET, url: \"http://x/p/{{{{etag}}}}\" }}\n  - id: \"{DEL}\"\n    name: 주문 삭제\n    type: http\n    request: {{ method: GET, url: \"http://x/d\" }}\n"
        ))
        .unwrap();
        let mut self_blocked = st(POLL, None, Some("not sent: blank value in url"));
        self_blocked.request = None;
        self_blocked.blocked = Some(handicap_engine::BlockedInfo {
            vars: vec!["etag".into()],
            by_step: POLL.into(),
        });
        let mut t = tr(vec![st(POLL, Some(resp(200, 3)), None), self_blocked]);
        t.ended_by_loop = Some(LP.into());
        let r = judge(&s, &panel(LatencySource::Total), &t, 1);
        assert_eq!(r.verdict, Verdict::Fail, "{r:?}");
        assert_eq!(r.reason.as_deref(), Some(REASON_UPSTREAM));
        assert_eq!(r.detail.as_deref(), Some("상태 조회 · 상태 조회 · 값 없음"));
    }

    #[test]
    fn blocked_wins_over_unbound_flow() {
        let mut row = blocked_st();
        row.unbound_vars = vec!["x".into()];
        let t = tr(vec![st(POLL, Some(resp(200, 3)), None), row]);
        let r = judge(&blocked_flow(), &panel(LatencySource::Total), &t, 1);
        assert_eq!(r.verdict, Verdict::Fail, "{r:?}");
        assert_eq!(r.reason.as_deref(), Some("앞 단계 실패"));
    }

    #[test]
    fn verdict_wire_strings() {
        assert_eq!(
            serde_json::to_string(&Verdict::UpstreamFailed).unwrap(),
            "\"upstream_failed\""
        );
        assert_eq!(
            serde_json::to_string(&Verdict::BranchSkipped).unwrap(),
            "\"branch_skipped\""
        );
    }

    #[test]
    fn ok_when_all_steps_pass() {
        let t = tr(vec![st(A, Some(resp(200, 10)), None)]);
        let r = judge(&one_step(), &panel(LatencySource::Total), &t, 42);
        assert_eq!(
            r,
            CheckResult {
                at_ms: 42,
                verdict: Verdict::Ok,
                latency_ms: Some(777),
                reason: None,
                detail: None,
                display: vec![]
            }
        );
    }

    fn loop_judge_row(id: &str, branch: &str) -> StepTrace {
        let mut r = st(id, None, None);
        r.kind = StepKind::Loop;
        r.request = None;
        r.branch = Some(branch.into());
        r
    }

    /// 한 번 보낸 뒤 시간 초과(실패)·「again」 판정·다음 회차 전부 못 보냄 → 반복에 최대 횟수가
    /// 없을 수 있다. 첫 실패 행(시간 초과)의 사유여야지 「최대 횟수 도달」이 아니다.
    #[test]
    fn dead_pass_with_real_failure_is_not_exhausted() {
        const LP: &str = "01HX0000000000000000000009";
        let mut timeout = st(POLL, None, Some("request timed out"));
        timeout.timed_out = true;
        let mut dead = st(POLL, None, Some("not sent: blank value in url"));
        dead.request = None;
        dead.blocked = Some(handicap_engine::BlockedInfo {
            vars: vec!["etag".into()],
            by_step: POLL.into(),
        });
        let mut t = tr(vec![timeout, loop_judge_row(LP, "again"), dead]);
        t.ended_by_loop = Some(LP.into());
        let r = judge(&blocked_flow(), &panel(LatencySource::Total), &t, 1);
        assert_eq!(r.verdict, Verdict::Fail, "{r:?}");
        assert_ne!(r.reason.as_deref(), Some(REASON_LOOP_EXHAUSTED), "{r:?}");
    }

    #[test]
    fn ended_by_loop_fails_with_reason() {
        let mut t = tr(vec![
            st(A, Some(resp(200, 10)), None),
            loop_judge_row("01HX0000000000000000000009", "exhausted"),
        ]);
        t.ended_by_loop = Some("01HX0000000000000000000009".into());
        let r = judge(&one_step(), &panel(LatencySource::Total), &t, 1);
        assert_eq!(r.verdict, Verdict::Fail);
        assert_eq!(r.reason.as_deref(), Some(REASON_LOOP_EXHAUSTED));
    }

    #[test]
    fn truncated_reason_wins_over_ended_by_loop() {
        let mut t = tr(vec![st(A, Some(resp(200, 10)), None)]);
        t.ended_by_loop = Some("01HX0000000000000000000009".into());
        t.truncated = true;
        let r = judge(&one_step(), &panel(LatencySource::Total), &t, 1);
        assert_eq!(r.verdict, Verdict::Fail);
        assert_eq!(r.reason, Some(reason_timeout(5)));
    }

    #[test]
    fn error_reason_wins_over_ended_by_loop() {
        let mut t = tr(vec![st(A, Some(resp(200, 10)), None)]);
        t.ended_by_loop = Some("01HX0000000000000000000009".into());
        t.error = Some("boom".into());
        let r = judge(&one_step(), &panel(LatencySource::Total), &t, 1);
        assert_eq!(r.verdict, Verdict::Fail);
        assert_eq!(r.reason.as_deref(), Some(REASON_TRACE_ERROR));
    }

    #[test]
    fn loop_judge_rows_use_last_http_row_for_conditions() {
        let mut judge_row = st("01HX0000000000000000000009", None, None);
        judge_row.kind = StepKind::Loop;
        judge_row.request = None;
        let rows = |first: &str, last: &str| {
            tr(vec![
                st(A, Some(resp_with(200, first, &[])), None),
                judge_row.clone(),
                st(A, Some(resp_with(200, last, &[])), None),
                judge_row.clone(),
            ])
        };
        let c = || vec![cond(A, Src::Body, "$.s", Op::Eq, "ok")];
        let pass = judge_c(&one_step(), c(), &rows(r#"{"s":"wait"}"#, r#"{"s":"ok"}"#));
        assert_eq!(pass.verdict, Verdict::Ok, "{pass:?}");
        let fail = judge_c(&one_step(), c(), &rows(r#"{"s":"ok"}"#, r#"{"s":"wait"}"#));
        assert_eq!(fail.verdict, Verdict::Fail, "{fail:?}");
    }

    #[test]
    fn loop_judge_rows_ignored_by_judging() {
        let mut judge_row = st("01HX0000000000000000000009", None, None);
        judge_row.kind = StepKind::Loop;
        judge_row.request = None;
        let t = tr(vec![
            st(A, Some(resp(200, 10)), None),
            judge_row.clone(),
            st(A, Some(resp(200, 55)), None),
            judge_row,
        ]);
        let p = panel(LatencySource::Step { step_id: A.into() });
        let r = judge(&one_step(), &p, &t, 1);
        assert_eq!(r.verdict, Verdict::Ok);
        assert_eq!(r.latency_ms, Some(55));
    }

    #[test]
    fn latency_from_last_execution_of_step() {
        let t = tr(vec![
            st(A, Some(resp(200, 10)), None),
            st(A, Some(resp(200, 55)), None),
        ]);
        let p = panel(LatencySource::Step { step_id: A.into() });
        assert_eq!(judge(&one_step(), &p, &t, 1).latency_ms, Some(55));
    }

    #[test]
    fn ok_with_null_latency_when_step_not_executed() {
        let t = tr(vec![st(A, Some(resp(200, 10)), None)]);
        let p = panel(LatencySource::Step { step_id: B.into() });
        let r = judge(&two_steps(), &p, &t, 1);
        assert_eq!(r.verdict, Verdict::Ok);
        assert_eq!(r.latency_ms, None);
    }

    #[test]
    fn fail_http_status_when_assert_mismatch() {
        let t = tr(vec![st(A, Some(resp(503, 10)), Some("status 503 != 200"))]);
        assert_eq!(fail_reason(&one_step(), &t), "HTTP 503");
    }

    #[test]
    fn fail_http_status_when_no_assert_and_5xx() {
        let s = Scenario::from_yaml(&format!(
            "version: 1\nname: s\nsteps:\n  - id: \"{A}\"\n    name: 인증\n    type: http\n    request: {{ method: GET, url: \"http://x/a\" }}\n"
        ))
        .unwrap();
        let t = tr(vec![st(
            A,
            Some(resp(503, 10)),
            Some("status 503 (>= 400)"),
        )]);
        assert_eq!(fail_reason(&s, &t), "HTTP 503");
    }

    #[test]
    fn fail_invalid_header_with_response() {
        let t = tr(vec![st(A, Some(resp(500, 10)), Some("invalid header X-A"))]);
        assert_eq!(fail_reason(&one_step(), &t), "요청 구성 오류");
    }

    #[test]
    fn fail_invalid_header_without_response() {
        let t = tr(vec![st(A, None, Some("invalid header X-A"))]);
        assert_eq!(fail_reason(&one_step(), &t), "요청 구성 오류");
    }

    #[test]
    fn fail_read_body_label() {
        let t = tr(vec![st(A, Some(resp(200, 10)), Some("read body: reset"))]);
        assert_eq!(fail_reason(&one_step(), &t), "응답 본문 읽기 실패");
    }

    #[test]
    fn fail_extract_label() {
        let t = tr(vec![st(A, Some(resp(200, 10)), Some("no match: $.t"))]);
        let r = fail_reason(&one_step(), &t);
        assert_eq!(r, "값 추출 실패");
        assert!(!r.contains("$.t"));
    }

    #[test]
    fn fail_no_response_label() {
        let t = tr(vec![st(
            A,
            None,
            Some("error sending request for url (http://secret/url)"),
        )]);
        let r = fail_reason(&one_step(), &t);
        assert_eq!(r, "요청 실패");
        assert!(!r.contains("secret"));
    }

    #[test]
    fn step_suffix_only_when_multiple_http_steps() {
        let t = tr(vec![st(A, Some(resp(503, 10)), Some("status"))]);
        assert_eq!(fail_reason(&one_step(), &t), "HTTP 503");
        assert_eq!(fail_reason(&two_steps(), &t), "HTTP 503 · 인증");
    }

    #[test]
    fn truncated_request_cap_reason() {
        let steps = (0..50).map(|_| st(A, Some(resp(200, 1)), None)).collect();
        let mut t = tr(steps);
        t.truncated = true;
        assert_eq!(fail_reason(&one_step(), &t), "요청 수 상한(50) 초과");
    }

    #[test]
    fn truncated_time_reason() {
        let mut t = tr(vec![st(A, Some(resp(200, 1)), None)]);
        t.truncated = true;
        assert_eq!(fail_reason(&one_step(), &t), "시간 초과(5초)");
    }

    fn judge_rows(kind: StepKind, n: usize, left: &str) -> Vec<StepTrace> {
        (0..n)
            .map(|_| StepTrace {
                step_id: "01HX00000000000000000000ZZ".into(),
                kind: kind.clone(),
                loop_index: None,
                branch: Some("none".into()),
                request: None,
                response: None,
                extracted: BTreeMap::new(),
                unbound_vars: vec![],
                error: None,
                branch_eval: vec![handicap_engine::BranchEval {
                    branch: "then".into(),
                    passed: false,
                    leaf: Some(handicap_engine::LeafEval {
                        left: left.into(),
                        op: handicap_engine::scenario::CompareOp::Eq,
                        right: Some("2".into()),
                        left_value: None,
                        right_value: None,
                        left_unbound: false,
                    }),
                }],
                timed_out: false,
                blocked: None,
                defaulted: Vec::new(),
                section: None,
                flow: None,
            })
            .collect()
    }

    #[test]
    fn truncated_judge_row_cap_reason() {
        // if 줄 수 상한
        let mut t = tr(judge_rows(StepKind::If, 1000, "1"));
        t.truncated = true;
        assert_eq!(fail_reason(&one_step(), &t), "판정 줄 상한 초과");
        // 조건 반복 줄 수 상한
        let mut t = tr(judge_rows(StepKind::Loop, 200, "1"));
        t.truncated = true;
        assert_eq!(fail_reason(&one_step(), &t), REASON_JUDGE_ROW_CAP);
        // 바이트 예산
        let mut t = tr(judge_rows(StepKind::If, 4, &"a".repeat(1_300_000)));
        t.truncated = true;
        assert_eq!(fail_reason(&one_step(), &t), REASON_JUDGE_ROW_CAP);
    }

    #[test]
    fn truncated_reason_order() {
        // 요청 줄 50 + if 줄 1,000 → 요청 수 상한이 먼저
        let mut steps: Vec<StepTrace> = (0..50).map(|_| st(A, Some(resp(200, 1)), None)).collect();
        steps.extend(judge_rows(StepKind::If, 1000, "1"));
        let mut t = tr(steps);
        t.truncated = true;
        assert_eq!(fail_reason(&one_step(), &t), "요청 수 상한(50) 초과");
        // 판정 줄이 상한 미만 → 시간 초과
        let mut steps = judge_rows(StepKind::If, 999, "1");
        steps.extend(judge_rows(StepKind::Loop, 199, "1"));
        let mut t = tr(steps);
        t.truncated = true;
        assert_eq!(fail_reason(&one_step(), &t), "시간 초과(5초)");
    }

    #[test]
    fn trace_error_reason() {
        let mut t = tr(vec![]);
        t.error = Some("client build: boom".into());
        assert_eq!(fail_reason(&one_step(), &t), "시나리오 실행 오류");
    }

    #[test]
    fn config_error_when_latency_step_missing() {
        let t = tr(vec![]);
        let sc = nested();
        // 중첩(loop/if-then/if-else/parallel) 안의 http 스텝은 찾아야 한다.
        for id in [
            A,
            B,
            "01HX0000000000000000000005",
            "01HX0000000000000000000007",
        ] {
            let p = panel(LatencySource::Step { step_id: id.into() });
            assert_eq!(judge(&sc, &p, &t, 1).verdict, Verdict::Ok, "{id}");
        }
        // 존재하지 않거나 http 스텝이 아닌 id(loop 노드)는 설정 오류.
        for id in ["01HX0000000000000000000009", "01HX0000000000000000000003"] {
            let p = panel(LatencySource::Step { step_id: id.into() });
            let r = judge(&sc, &p, &t, 9);
            assert_eq!(r.verdict, Verdict::ConfigError, "{id}");
            assert_eq!(r.reason.as_deref(), Some("응답 시간 기준 스텝 없음"));
            assert_eq!(r.latency_ms, None);
        }
    }

    fn st_unbound(id: &str, response: Option<TracedResponse>, error: Option<&str>) -> StepTrace {
        let mut s = st(id, response, error);
        s.unbound_vars = vec!["BASE_URL".into()];
        s
    }

    #[test]
    fn unbound_on_failing_step_without_response_is_config_error() {
        let t = tr(vec![st_unbound(A, None, Some("builder error"))]);
        let r = judge(&one_step(), &panel(LatencySource::Total), &t, 1);
        assert_eq!(r.verdict, Verdict::ConfigError);
        assert_eq!(r.reason.as_deref(), Some("변수 미설정"));
        assert_eq!(r.latency_ms, None);
    }

    #[test]
    fn unbound_on_failing_step_with_response_is_config_error() {
        let t = tr(vec![st_unbound(
            A,
            Some(resp(401, 10)),
            Some("status 401 != 200"),
        )]);
        let r = judge(&one_step(), &panel(LatencySource::Total), &t, 1);
        assert_eq!(r.verdict, Verdict::ConfigError);
        assert_eq!(r.reason.as_deref(), Some("변수 미설정"));
    }

    #[test]
    fn unbound_reason_gets_step_suffix_with_multiple_steps() {
        let t = tr(vec![st_unbound(A, None, Some("builder error"))]);
        let r = judge(&two_steps(), &panel(LatencySource::Total), &t, 1);
        assert_eq!(r.verdict, Verdict::ConfigError);
        assert_eq!(r.reason.as_deref(), Some("변수 미설정 · 인증"));
    }

    #[test]
    fn unbound_only_on_passing_step_stays_ok() {
        let t = tr(vec![st_unbound(A, Some(resp(200, 10)), None)]);
        let r = judge(&one_step(), &panel(LatencySource::Total), &t, 1);
        assert_eq!(r.verdict, Verdict::Ok);
    }

    async fn db_with(yaml: &str) -> (Db, String) {
        let db = store::connect("sqlite::memory:").await.unwrap();
        let sc = Scenario::from_yaml(yaml).unwrap();
        let row = store::scenarios::insert(&db, &sc, yaml).await.unwrap();
        (db, row.id)
    }

    fn yaml_for(url: &str) -> String {
        format!(
            "version: 1\nname: s\nsteps:\n  - id: \"{A}\"\n    name: 인증\n    type: http\n    request: {{ method: GET, url: \"{url}\" }}\n    assert:\n      - status: 200\n"
        )
    }

    #[tokio::test]
    async fn outer_timeout_fails_and_cancels() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/slow"))
            .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(3)))
            .mount(&server)
            .await;
        let (db, id) = db_with(&yaml_for(&format!("{}/slow", server.uri()))).await;
        let p = PanelConfig {
            scenario_id: id,
            timeout_seconds: 1,
            ..PanelConfig::default()
        };
        let started = std::time::Instant::now();
        let (trace, r) = run_check(&db, &p).await;
        assert!(started.elapsed() < Duration::from_secs(2));
        assert!(trace.is_none());
        assert_eq!(r.verdict, Verdict::Fail);
        assert_eq!(r.reason.as_deref(), Some("시간 초과(1초)"));
        assert_eq!(r.latency_ms, None);
    }

    #[tokio::test]
    async fn config_error_when_scenario_has_mix_sends_nothing() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;
        let url = format!("{}/a", server.uri());
        let yaml = format!(
            "version: 1\nname: s\nsteps:\n  - id: \"01HX0000000000000000000090\"\n    name: 비율\n    type: mix\n    flows:\n      - name: 조회\n        steps:\n          - id: \"{A}\"\n            name: 인증\n            type: http\n            request: {{ method: GET, url: \"{url}\" }}\n"
        );
        let (db, id) = db_with(&yaml).await;
        let p = PanelConfig {
            scenario_id: id,
            ..PanelConfig::default()
        };
        let (trace, r) = run_check(&db, &p).await;
        assert!(server.received_requests().await.unwrap().is_empty());
        assert!(trace.is_none());
        assert_eq!(r.verdict, Verdict::ConfigError);
        assert_eq!(r.reason.as_deref(), Some("흐름 나누기 지원 안 함"));
    }

    #[tokio::test]
    async fn run_check_ok_against_wiremock() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;
        let (db, id) = db_with(&yaml_for(&format!("{}/a", server.uri()))).await;
        let p = PanelConfig {
            scenario_id: id,
            ..PanelConfig::default()
        };
        let (trace, r) = run_check(&db, &p).await;
        assert!(trace.is_some());
        assert_eq!(r.verdict, Verdict::Ok);
        assert!(r.latency_ms.is_some());
    }

    #[tokio::test]
    async fn config_error_when_scenario_missing() {
        let db = store::connect("sqlite::memory:").await.unwrap();
        let p = PanelConfig {
            scenario_id: "nope".into(),
            ..PanelConfig::default()
        };
        let (trace, r) = run_check(&db, &p).await;
        assert!(trace.is_none());
        assert_eq!(r.verdict, Verdict::ConfigError);
        assert_eq!(r.reason.as_deref(), Some("시나리오를 찾을 수 없음"));
    }

    #[tokio::test]
    async fn config_error_when_environment_missing() {
        let (db, id) = db_with(&yaml_for("http://127.0.0.1:1/a")).await;
        let p = PanelConfig {
            scenario_id: id,
            environment_id: Some("gone".into()),
            ..PanelConfig::default()
        };
        let (_, r) = run_check(&db, &p).await;
        assert_eq!(r.verdict, Verdict::ConfigError);
        assert_eq!(r.reason.as_deref(), Some("환경을 찾을 수 없음"));
    }

    #[tokio::test]
    async fn config_error_when_scenario_yaml_invalid() {
        let (db, id) = db_with(&yaml_for("http://127.0.0.1:1/a")).await;
        sqlx::query("UPDATE scenarios SET yaml = ? WHERE id = ?")
            .bind("version: [not a scenario")
            .bind(&id)
            .execute(&db)
            .await
            .unwrap();
        let p = PanelConfig {
            scenario_id: id,
            ..PanelConfig::default()
        };
        let (_, r) = run_check(&db, &p).await;
        assert_eq!(r.verdict, Verdict::ConfigError);
        assert_eq!(r.reason.as_deref(), Some("시나리오 오류"));
    }

    #[tokio::test]
    async fn config_error_before_sending_when_latency_step_missing() {
        let (db, id) = db_with(&yaml_for("http://127.0.0.1:1/a")).await;
        let p = PanelConfig {
            scenario_id: id,
            latency_source: LatencySource::Step { step_id: B.into() },
            ..PanelConfig::default()
        };
        let (trace, r) = run_check(&db, &p).await;
        assert!(trace.is_none());
        assert_eq!(r.reason.as_deref(), Some("응답 시간 기준 스텝 없음"));
    }

    #[tokio::test]
    async fn env_vars_applied_from_environment() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/a"))
            .respond_with(ResponseTemplate::new(200))
            .expect(1)
            .mount(&server)
            .await;
        let (db, id) = db_with(&yaml_for("${BASE}/a")).await;
        let mut vars = BTreeMap::new();
        vars.insert("BASE".to_string(), server.uri());
        let env = store::environments::insert(&db, "e", &vars).await.unwrap();
        let p = PanelConfig {
            scenario_id: id,
            environment_id: Some(env.id),
            ..PanelConfig::default()
        };
        let (_, r) = run_check(&db, &p).await;
        assert_eq!(r.verdict, Verdict::Ok);
    }

    #[tokio::test]
    async fn unbound_env_var_is_config_error_via_run_check() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;
        let (db, id) = db_with(&yaml_for("${BASE_URL}/a")).await;
        let p = PanelConfig {
            scenario_id: id,
            environment_id: None,
            ..PanelConfig::default()
        };
        let (_, r) = run_check(&db, &p).await;
        assert_eq!(r.verdict, Verdict::ConfigError);
        assert_eq!(r.reason.as_deref(), Some("변수 미설정"));
    }

    // ---- 성공 조건 (①b Task 2) ----

    use super::super::config::{Condition, ConditionOp as Op, ConditionSource as Src};

    fn resp_with(status: u16, body: &str, headers: &[(&str, &str)]) -> TracedResponse {
        TracedResponse {
            status,
            latency_ms: 5,
            download_ms: None,
            headers: headers
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            set_cookies: vec![],
            body: body.into(),
            body_truncated: false,
        }
    }

    fn cond(step: &str, source: Src, path: &str, op: Op, value: &str) -> Condition {
        Condition {
            step_id: step.into(),
            source,
            path: path.into(),
            op,
            value: value.into(),
            ..Condition::default()
        }
    }

    fn judge_c(sc: &Scenario, conds: Vec<Condition>, t: &ScenarioTrace) -> CheckResult {
        let p = PanelConfig {
            conditions: conds,
            ..panel(LatencySource::Total)
        };
        judge(sc, &p, t, 1)
    }

    fn t_body(body: &str) -> ScenarioTrace {
        tr(vec![st(A, Some(resp_with(200, body, &[])), None)])
    }

    #[test]
    fn cond_float_exact_read() {
        // 값 묶음마다 (본문 글자, 서버 표기) — `shown`은 check.rs의 fn 이름이라 `want`
        for (lit, want) in [
            ("972.0979928970337", "972.0979928970337"),
            ("1.5e-300", "1.5e-300"),
            ("4.5e250", "4.5e+250"),
        ] {
            let body = format!(r#"{{"v":{lit}}}"#);
            let t = t_body(&body);
            let ok =
                |op, val: &str| judge_c(&one_step(), vec![cond(A, Src::Body, "$.v", op, val)], &t);
            assert_eq!(ok(Op::Eq, lit).verdict, Verdict::Ok, "= {lit}");
            assert_eq!(
                ok(Op::OneOf, &format!("1, {lit}")).verdict,
                Verdict::Ok,
                "∈ {lit}"
            );
            assert_eq!(ok(Op::Gte, lit).verdict, Verdict::Ok, "≥ {lit}");
            // ≤는 RED가 아니다: 옛 오독은 실제보다 작아 지금도 통과 — 함께 단언만
            assert_eq!(ok(Op::Lte, lit).verdict, Verdict::Ok, "≤ {lit}");
            let ne = ok(Op::Ne, lit);
            assert_eq!(ne.verdict, Verdict::Fail, "≠ {lit}");
            assert_eq!(ne.reason.as_deref(), Some(want), "≠ 사유 {lit}");
        }
    }

    #[test]
    fn cond_number_text_is_js_notation() {
        for (lit, want) in [
            ("1.0", "1"),
            ("1E5", "100000"),
            ("1e16", "10000000000000000"),
            ("0.000001", "0.000001"),
            ("-0.0", "0"),
            ("12345678901234567890", "12345678901234567890"),
        ] {
            let t = t_body(&format!(r#"{{"v":{lit}}}"#));
            let r = judge_c(
                &one_step(),
                vec![cond(A, Src::Body, "$.v", Op::Ne, want)],
                &t,
            );
            assert_eq!(r.verdict, Verdict::Fail, "≠ {want} ({lit})");
            assert_eq!(r.reason.as_deref(), Some(want), "사유 {lit}");
        }
    }

    #[test]
    fn cond_number_ops_unchanged_by_notation() {
        let t = t_body(r#"{"v":1.0}"#);
        let run =
            |op, val: &str| judge_c(&one_step(), vec![cond(A, Src::Body, "$.v", op, val)], &t);
        for (op, val) in [
            (Op::Eq, "1"),
            (Op::Eq, "1.0"),
            (Op::OneOf, "1, 2"),
            (Op::Gte, "1"),
            (Op::Lte, "1.0"),
            (Op::NotEmpty, ""),
            (Op::Exists, ""),
        ] {
            assert_eq!(run(op, val).verdict, Verdict::Ok, "{op:?} {val}");
        }
        assert_eq!(run(Op::Ne, "1.0").verdict, Verdict::Fail, "≠ 1.0");
        let t = t_body(r#"{"v":1e16}"#);
        let run =
            |op, val: &str| judge_c(&one_step(), vec![cond(A, Src::Body, "$.v", op, val)], &t);
        for (op, val) in [
            (Op::Eq, "10000000000000000"),
            (Op::Eq, "1e16"),
            (Op::Gt, "9000000000000000"),
        ] {
            assert_eq!(run(op, val).verdict, Verdict::Ok, "{op:?} {val}");
        }
    }

    #[test]
    fn cond_contains_sees_new_number_text() {
        let t = t_body(r#"{"v":1.0}"#);
        let run =
            |op, val: &str| judge_c(&one_step(), vec![cond(A, Src::Body, "$.v", op, val)], &t);
        assert_eq!(run(Op::Contains, ".0").verdict, Verdict::Fail);
        assert_eq!(run(Op::Contains, "1").verdict, Verdict::Ok);
        let t = t_body(r#"{"v":1e16}"#);
        let run =
            |op, val: &str| judge_c(&one_step(), vec![cond(A, Src::Body, "$.v", op, val)], &t);
        assert_eq!(run(Op::Contains, "e+").verdict, Verdict::Fail);
        assert_eq!(run(Op::Contains, "0000").verdict, Verdict::Ok);
    }

    #[test]
    fn cond_eq_pass_and_fail_detail_one_step() {
        let c = cond(A, Src::Body, "$.resultCode", Op::Eq, "0000");
        let r = judge_c(
            &one_step(),
            vec![c.clone()],
            &t_body(r#"{"resultCode":"E1023"}"#),
        );
        assert_eq!(r.verdict, Verdict::Fail);
        assert_eq!(r.reason.as_deref(), Some("E1023"));
        assert_eq!(r.detail.as_deref(), Some("resultCode = 0000"));
        assert_eq!(r.latency_ms, None);
        let r = judge_c(&one_step(), vec![c], &t_body(r#"{"resultCode":"0000"}"#));
        assert_eq!(r.verdict, Verdict::Ok);
        assert_eq!(r.detail, None);
        assert_eq!(r.latency_ms, Some(777));
    }

    #[test]
    fn cond_detail_has_step_name_with_two_steps() {
        let c = cond(A, Src::Body, "$.resultCode", Op::Eq, "0000");
        let r = judge_c(&two_steps(), vec![c], &t_body(r#"{"resultCode":"E1"}"#));
        assert_eq!(r.detail.as_deref(), Some("resultCode = 0000 · 인증"));
        assert_eq!(r.reason.as_deref(), Some("E1"));
    }

    #[test]
    fn detail_symbols_table() {
        let rows: Vec<(Src, &str, Op, &str, &str)> = vec![
            (
                Src::Body,
                "$.resultCode",
                Op::Eq,
                "0000",
                "resultCode = 0000",
            ),
            (
                Src::Body,
                "$.resultCode",
                Op::Ne,
                "0000",
                "resultCode ≠ 0000",
            ),
            (Src::Body, "$.data.count", Op::Gte, "1", "data.count ≥ 1"),
            (Src::Body, "$.n", Op::Lte, "9", "n ≤ 9"),
            (
                Src::Body,
                "$.resultCode",
                Op::OneOf,
                " 0000,0020 ",
                "resultCode ∈ {0000, 0020}",
            ),
            (
                Src::BodyText,
                "",
                Op::Contains,
                "OK",
                "본문 전체 글자 포함 OK",
            ),
            (
                Src::Body,
                "$.data.token",
                Op::Exists,
                "",
                "data.token 키 있음",
            ),
            (
                Src::Body,
                "$.data.token",
                Op::NotEmpty,
                "",
                "data.token 값 있음",
            ),
            (Src::Status, "", Op::Gt, "300", "상태코드 > 300"),
            (Src::Status, "", Op::Lt, "300", "상태코드 < 300"),
            (Src::Body, "$.resultCode", Op::Eq, "", "resultCode = \"\""),
        ];
        for (src, path, op, val, want) in rows {
            assert_eq!(condition_detail(&cond(A, src, path, op, val), None), want);
        }
    }

    #[test]
    fn cond_not_empty_rejects_empty_containers() {
        let body = r#"{"list":[],"obj":{},"one":[0],"m":{"a":1}}"#;
        for path in ["$.list", "$.obj"] {
            let r = judge_c(
                &one_step(),
                vec![cond(A, Src::Body, path, Op::NotEmpty, "")],
                &t_body(body),
            );
            assert_eq!(r.verdict, Verdict::Fail, "{path}");
            assert_eq!(r.reason.as_deref(), Some("비어 있음"), "{path}");
        }
        for path in ["$.one", "$.m"] {
            let r = judge_c(
                &one_step(),
                vec![cond(A, Src::Body, path, Op::NotEmpty, "")],
                &t_body(body),
            );
            assert_eq!(r.verdict, Verdict::Ok, "{path}");
        }
        let r = judge_c(
            &one_step(),
            vec![cond(A, Src::Body, "$.list", Op::Exists, "")],
            &t_body(body),
        );
        assert_eq!(r.verdict, Verdict::Ok);
    }

    #[test]
    fn cond_ops_table() {
        // (본문, op, 비교값, 기대: None=통과 / Some(사유))
        let rows: Vec<(&str, Op, &str, Option<&str>)> = vec![
            (r#"{"v":null}"#, Op::Exists, "", None),
            (r#"{}"#, Op::Exists, "", Some("값 없음")),
            (r#"{"v":null}"#, Op::NotEmpty, "", Some("비어 있음")),
            (r#"{"v":""}"#, Op::NotEmpty, "", Some("비어 있음")),
            (r#"{}"#, Op::NotEmpty, "", Some("값 없음")),
            (r#"{"v":"x"}"#, Op::NotEmpty, "", None),
            (r#"{"v":"0000"}"#, Op::Ne, "0000", Some("0000")),
            (r#"{"v":"ALL OK"}"#, Op::Contains, "OK", None),
            (r#"{"v":5}"#, Op::Gt, "3", None),
            (r#"{"v":2}"#, Op::Lt, "3", None),
            (r#"{"v":"abc"}"#, Op::Gt, "3", Some("abc")),
            (r#"{"v":"inf"}"#, Op::Gt, "3", Some("inf")),
            (r#"{"v":"NaN"}"#, Op::Lt, "3", Some("NaN")),
            (r#"{"v":5}"#, Op::Gt, "abc", Some("5")),
            (r#"{"v":{"a":1}}"#, Op::Eq, "x", Some(r#"{"a":1}"#)),
            (r#"{}"#, Op::Eq, "x", Some("값 없음")),
            (r#"{"v":5}"#, Op::Gte, "5", None),
            (r#"{"v":4}"#, Op::Gte, "5", Some("4")),
            (r#"{"v":5}"#, Op::Lte, "5", None),
            (r#"{"v":"abc"}"#, Op::Gte, "5", Some("abc")),
            (r#"{"v":6}"#, Op::Lte, "5", Some("6")),
            (r#"{"v":1}"#, Op::OneOf, "1, 20", None),
            (r#"{"v":20}"#, Op::OneOf, "1, 20", None),
            (r#"{"v":2}"#, Op::OneOf, "1, 20", Some("2")),
            (r#"{"v":1.0}"#, Op::OneOf, "1", None),
            (r#"{"v":"0020"}"#, Op::OneOf, "0000, 0020", None),
            (r#"{"v":"20"}"#, Op::OneOf, "020", Some("20")),
        ];
        for (body, op, val, want) in rows {
            let r = judge_c(
                &one_step(),
                vec![cond(A, Src::Body, "$.v", op, val)],
                &t_body(body),
            );
            match want {
                None => assert_eq!(r.verdict, Verdict::Ok, "{body} {op:?} {val}"),
                Some(reason) => {
                    assert_eq!(r.verdict, Verdict::Fail, "{body} {op:?} {val}");
                    assert_eq!(r.reason.as_deref(), Some(reason), "{body} {op:?} {val}");
                }
            }
        }
    }

    fn flagged(op: Op, val: &str, ic: bool, tm: bool) -> Condition {
        Condition {
            ignore_case: ic,
            trim: tm,
            ..cond(A, Src::Body, "$.v", op, val)
        }
    }

    #[test]
    fn cond_flags() {
        let run = |body: &str, c: Condition| judge_c(&one_step(), vec![c], &t_body(body));
        // eq: 실제 "OK ", 비교 "ok"
        let b = r#"{"v":"OK "}"#;
        let r = run(b, flagged(Op::Eq, "ok", false, false));
        assert_eq!(r.verdict, Verdict::Fail);
        assert_eq!(r.reason.as_deref(), Some("OK "));
        assert_eq!(
            run(b, flagged(Op::Eq, "ok", false, true)).verdict,
            Verdict::Fail
        );
        assert_eq!(
            run(b, flagged(Op::Eq, "ok", true, false)).verdict,
            Verdict::Fail
        );
        assert_eq!(
            run(b, flagged(Op::Eq, "ok", true, true)).verdict,
            Verdict::Ok
        );
        // ne
        assert_eq!(
            run(b, flagged(Op::Ne, "ok", false, false)).verdict,
            Verdict::Ok
        );
        assert_eq!(
            run(b, flagged(Op::Ne, "ok", true, true)).verdict,
            Verdict::Fail
        );
        // contains: 비교 "Ok " (뒤 공백)
        let b = r#"{"v":"ALL OK"}"#;
        assert_eq!(
            run(b, flagged(Op::Contains, "Ok ", true, false)).verdict,
            Verdict::Fail
        );
        assert_eq!(
            run(b, flagged(Op::Contains, "Ok ", true, true)).verdict,
            Verdict::Ok
        );
        // gt는 플래그 무관
        let b = r#"{"v":" 5 "}"#;
        assert_eq!(
            run(b, flagged(Op::Gt, "3", false, false)).verdict,
            Verdict::Ok
        );
        assert_eq!(
            run(b, flagged(Op::Gt, "3", true, true)).verdict,
            Verdict::Ok
        );
    }

    #[test]
    fn one_of_candidates_trim_skip_empty_and_flags() {
        assert_eq!(one_of_candidates(" 0000 ,, ok "), vec!["0000", "ok"]);
        let run = |c: Condition| judge_c(&one_step(), vec![c], &t_body(r#"{"v":"OK"}"#));
        assert_eq!(
            run(flagged(Op::OneOf, " 0000 ,, ok ", true, false)).verdict,
            Verdict::Ok
        );
        assert_eq!(
            run(flagged(Op::OneOf, " 0000 ,, ok ", false, false)).verdict,
            Verdict::Fail
        );
    }

    #[test]
    fn parse_body_json_table() {
        use serde_json::{Value, json};
        let wrap = |v: &Value| serde_json::to_string(v).unwrap();
        let o = json!({"code":1});
        let l1 = wrap(&Value::String(wrap(&o)));
        let l2 = wrap(&Value::String(l1.clone()));
        let l3 = wrap(&Value::String(l2.clone()));
        let l4 = wrap(&Value::String(l3.clone()));
        assert_eq!(parse_body_json(r#"{"a":1}"#), Some(json!({"a":1})));
        assert_eq!(parse_body_json(&l1), Some(o.clone()));
        assert_eq!(parse_body_json(&l2), Some(o.clone()));
        assert_eq!(parse_body_json(&l3), Some(o));
        // 4겹: 풀기 한도 초과 → 처음 읽은 문자열 그대로
        assert_eq!(parse_body_json(&l4), Some(Value::String(l3)));
        assert_eq!(parse_body_json(r#""hello""#), Some(json!("hello")));
        assert_eq!(parse_body_json(r#""12""#), Some(json!("12")));
        assert_eq!(parse_body_json(r#""[1,2]""#), Some(json!([1, 2])));
        assert_eq!(parse_body_json("not json"), None);
    }

    #[test]
    fn wrapped_json_condition_passes() {
        let c = cond(A, Src::Body, "$.code", Op::Eq, "1");
        let r = judge_c(&one_step(), vec![c], &t_body(r#""{\"code\":1}""#));
        assert_eq!(r.verdict, Verdict::Ok);
    }

    #[test]
    fn body_text_contains_uses_raw_wrapped_body() {
        let t = t_body(r#""{\"code\":1}""#);
        let c = cond(A, Src::BodyText, "", Op::Contains, r#"\"code\""#);
        assert_eq!(judge_c(&one_step(), vec![c], &t).verdict, Verdict::Ok);
        let c = cond(A, Src::BodyText, "", Op::Contains, r#""code":1"#);
        assert_eq!(judge_c(&one_step(), vec![c], &t).verdict, Verdict::Fail);
    }

    /// 안쪽 필드가 문자열로 감싼 JSON — 원래 본문에서 못 찾는 경로만 풀어서 찾는다.
    #[test]
    fn nested_wrapped_json_field_path_found() {
        use serde_json::json;
        let v = |c: Condition, t: &ScenarioTrace| judge_c(&one_step(), vec![c], t).verdict;
        let inner = json!({"id":7,"items":[],"deep":json!({"k":"x"}).to_string()}).to_string();
        let outer =
            json!({"code":1,"data": inner, "empty":"[]", "eobj":" {} ", "full":"[0]", "n":"007"})
                .to_string();
        let root_wrapped = serde_json::to_string(&outer).unwrap();
        for body in [outer.as_str(), root_wrapped.as_str()] {
            let t = t_body(body);
            assert_eq!(
                v(cond(A, Src::Body, "$.data.id", Op::Eq, "7"), &t),
                Verdict::Ok
            );
            // 풀린 문자열 안의 또 다른 감싼 필드도
            assert_eq!(
                v(cond(A, Src::Body, "$.data.deep.k", Op::Eq, "x"), &t),
                Verdict::Ok
            );
            // 배열: 값 있음 = 빈 배열이면 실패
            let c = cond(A, Src::Body, "$.data.items", Op::NotEmpty, "");
            assert_eq!(v(c, &t), Verdict::Fail);
            // 원래 본문에서 찾히는 경로는 그대로 문자열로 판정
            let c = cond(A, Src::Body, "$.data", Op::Contains, r#""id":7"#);
            assert_eq!(v(c, &t), Verdict::Ok);
            assert_eq!(v(cond(A, Src::Body, "$.n", Op::Eq, "007"), &t), Verdict::Ok);
            // "값 있음"만은 감싼 빈 배열·객체를 비어 있음으로 본다
            let ne = |p: &str| v(cond(A, Src::Body, p, Op::NotEmpty, ""), &t);
            assert_eq!(ne("$.empty"), Verdict::Fail);
            assert_eq!(ne("$.eobj"), Verdict::Fail);
            assert_eq!(ne("$.full"), Verdict::Ok);
            // 다른 규칙은 원래 문자열로
            assert_eq!(
                v(cond(A, Src::Body, "$.empty", Op::Eq, "[]"), &t),
                Verdict::Ok
            );
            // 없는 경로는 여전히 값 없음
            let c = cond(A, Src::Body, "$.data.nope", Op::Exists, "");
            assert_eq!(v(c, &t), Verdict::Fail);
        }
    }

    #[test]
    fn nested_unwrap_table() {
        use serde_json::{Value, json};
        let wrap = |v: &Value| serde_json::to_string(v).unwrap();
        let o = json!({"k":1});
        let l1 = Value::String(wrap(&o));
        let l3 = Value::String(wrap(&Value::String(wrap(&l1))));
        let l4 = Value::String(wrap(&l3));
        let bj = |v: Value| BodyJson::parse(&wrap(&v)).unwrap();
        // 필드 하나당 최대 3겹
        assert_eq!(bj(json!({"a": l3})).path_first("$.a.k"), Some(json!(1)));
        assert_eq!(bj(json!({"a": l4})).path_first("$.a.k"), None);
        // 배열 안 / 앞뒤 공백
        assert_eq!(
            bj(json!([" \n[1,2] "])).path_first("$[0][1]"),
            Some(json!(2))
        );
        // 객체/배열이 아니게 풀리는 문자열은 안 건드림
        assert_eq!(unwrap_nested(&json!({"a":"\"12\"","b":"7"})), None);
        assert_eq!(bj(json!({"a":"{oops"})).path_first("$.a.oops"), None);
        // 원래 경로 우선
        assert_eq!(bj(json!({"a":"[]"})).path_first("$.a"), Some(json!("[]")));
    }

    #[test]
    fn vectors_every_leaf_resolves_in_monitor() {
        let fx: serde_json::Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../testdata/nested_json_vectors.json"
        )))
        .unwrap();
        let mut checked = 0;
        for case in fx["cases"].as_array().unwrap() {
            let name = case["name"].as_str().unwrap();
            let bj = BodyJson::parse(case["body"].as_str().unwrap()).unwrap();
            for leaf in case["leaves"].as_array().unwrap() {
                let path = leaf[0].as_str().unwrap();
                assert_eq!(bj.path_first(path), Some(leaf[1].clone()), "{name} {path}");
                checked += 1;
            }
        }
        assert!(checked > 20, "fixture leaves checked: {checked}");
        for case in fx["known_divergence"].as_array().unwrap() {
            let name = case["name"].as_str().unwrap();
            let bj = BodyJson::parse(case["body"].as_str().unwrap()).unwrap();
            assert_eq!(
                bj.path_first(case["path"].as_str().unwrap()),
                None,
                "{name}"
            );
        }
    }

    #[test]
    fn string_body_not_unwrapped() {
        let c = cond(A, Src::Body, "$", Op::Eq, "hello");
        let r = judge_c(&one_step(), vec![c], &t_body(r#""hello""#));
        assert_eq!(r.verdict, Verdict::Ok);
    }

    #[test]
    fn cond_status_one_of() {
        let t = tr(vec![st(A, Some(resp_with(204, "", &[])), None)]);
        let c = cond(A, Src::Status, "", Op::OneOf, "200, 204");
        assert_eq!(judge_c(&one_step(), vec![c], &t).verdict, Verdict::Ok);
        let c = cond(A, Src::Status, "", Op::OneOf, "200, 201");
        let r = judge_c(&one_step(), vec![c], &t);
        assert_eq!(r.verdict, Verdict::Fail);
        assert_eq!(r.reason.as_deref(), Some("204"));
    }

    #[test]
    fn cond_json_number_compare() {
        let c = cond(A, Src::Body, "$.v", Op::Eq, "1");
        assert_eq!(
            judge_c(&one_step(), vec![c], &t_body(r#"{"v":1.0}"#)).verdict,
            Verdict::Ok
        );
        let c = cond(A, Src::Body, "$.v", Op::Eq, "0");
        let r = judge_c(&one_step(), vec![c], &t_body(r#"{"v":"0000"}"#));
        assert_eq!(r.verdict, Verdict::Fail);
        assert_eq!(r.reason.as_deref(), Some("0000"));
    }

    #[test]
    fn cond_body_text_not_contained() {
        let c = cond(A, Src::BodyText, "", Op::Contains, "OK");
        let r = judge_c(&one_step(), vec![c], &t_body("fail"));
        assert_eq!(r.reason.as_deref(), Some("\"OK\" 포함 안 됨"));
        assert_eq!(r.detail.as_deref(), Some("본문 전체 글자 포함 OK"));
        let c = cond(A, Src::BodyText, "", Op::Contains, &"x".repeat(200));
        let r = judge_c(&one_step(), vec![c], &t_body("fail"));
        let reason = r.reason.unwrap();
        assert!(reason.chars().count() <= 200);
        assert!(reason.ends_with("\" 포함 안 됨"));
        assert!(reason.contains('…'));
        // 비교값이 한글이어도 문자 경계 안전
        let c = cond(A, Src::BodyText, "", Op::Contains, &"가".repeat(300));
        let reason = judge_c(&one_step(), vec![c], &t_body("fail"))
            .reason
            .unwrap();
        assert!(reason.chars().count() <= 200);
        assert!(reason.ends_with("\" 포함 안 됨"));
    }

    #[test]
    fn cond_body_truncated_and_not_json() {
        let mut resp = resp_with(200, "{}", &[]);
        resp.body_truncated = true;
        let t = tr(vec![st(A, Some(resp), None)]);
        for c in [
            cond(A, Src::Body, "$.v", Op::Exists, ""),
            cond(A, Src::BodyText, "", Op::Contains, "x"),
        ] {
            let r = judge_c(&one_step(), vec![c], &t);
            assert_eq!(r.verdict, Verdict::Fail);
            assert_eq!(r.reason.as_deref(), Some("응답 본문이 너무 큼"));
        }
        let r = judge_c(
            &one_step(),
            vec![cond(A, Src::Body, "$.v", Op::Exists, "")],
            &t_body("not json"),
        );
        assert_eq!(r.reason.as_deref(), Some("본문이 JSON 아님"));
        assert!(r.detail.is_some());
    }

    #[test]
    fn header_lookup_ignores_case() {
        let t = tr(vec![st(
            A,
            Some(resp_with(200, "", &[("content-type", "application/json")])),
            None,
        )]);
        let ok = cond(A, Src::Header, "Content-Type", Op::Contains, "json");
        assert_eq!(judge_c(&one_step(), vec![ok], &t).verdict, Verdict::Ok);
        let none = cond(A, Src::Header, "X-None", Op::Exists, "");
        let r = judge_c(&one_step(), vec![none], &t);
        assert_eq!(r.reason.as_deref(), Some("값 없음"));
        assert_eq!(r.detail.as_deref(), Some("헤더 X-None 키 있음"));
    }

    #[test]
    fn auth_header_condition_failure_hides_actual_value() {
        let t = tr(vec![st(
            A,
            Some(resp_with(
                200,
                "",
                &[
                    ("Set-Cookie", "sid=SECRETV; Path=/"),
                    ("authorization", "Bearer SECRETV"),
                    ("x-trace", "trace-123"),
                ],
            )),
            None,
        )]);
        for name in ["set-cookie", " AUTHORIZATION "] {
            for op in [Op::Eq, Op::Contains, Op::OneOf, Op::Gt] {
                let c = cond(A, Src::Header, name, op, "other");
                let r = judge_c(&one_step(), vec![c], &t);
                assert_eq!(r.verdict, Verdict::Fail, "{name} {op:?}");
                let reason = r.reason.unwrap();
                let detail = r.detail.unwrap();
                assert_eq!(reason, "값 다름", "{name} {op:?}");
                assert!(!detail.contains("SECRETV"), "{name} {op:?}: {detail}");
            }
        }
        // 조건 자체는 허용 — 키 있음은 그대로 통과.
        let ok = cond(A, Src::Header, "set-cookie", Op::Exists, "");
        assert_eq!(judge_c(&one_step(), vec![ok], &t).verdict, Verdict::Ok);
        // 인증 헤더가 아니면 실제 값을 그대로 보여준다.
        let c = cond(A, Src::Header, "x-trace", Op::Eq, "other");
        let r = judge_c(&one_step(), vec![c], &t);
        assert_eq!(r.reason.as_deref(), Some("trace-123"));
    }

    #[test]
    fn cond_status() {
        let t = t_body("");
        let ok = cond(A, Src::Status, "", Op::Eq, "200");
        assert_eq!(judge_c(&one_step(), vec![ok], &t).verdict, Verdict::Ok);
        let r = judge_c(
            &one_step(),
            vec![cond(A, Src::Status, "", Op::Gt, "300")],
            &t,
        );
        assert_eq!(r.reason.as_deref(), Some("200"));
        assert_eq!(r.detail.as_deref(), Some("상태코드 > 300"));
    }

    #[test]
    fn cond_uses_last_execution() {
        let t = tr(vec![
            st(A, Some(resp_with(200, r#"{"v":"0000"}"#, &[])), None),
            st(A, Some(resp_with(200, r#"{"v":"E1"}"#, &[])), None),
        ]);
        let r = judge_c(
            &one_step(),
            vec![cond(A, Src::Body, "$.v", Op::Eq, "0000")],
            &t,
        );
        assert_eq!(r.reason.as_deref(), Some("E1"));
    }

    #[test]
    fn cond_step_not_run() {
        let t = t_body("{}");
        let c = cond(B, Src::Body, "$.v", Op::Exists, "");
        let r = judge_c(&two_steps(), vec![c], &t);
        assert_eq!(r.verdict, Verdict::Fail);
        assert_eq!(r.reason.as_deref(), Some("조건 스텝 미실행"));
        assert_eq!(r.detail.as_deref(), Some("v 키 있음 · 조회"));
    }

    #[test]
    fn cond_first_failing_only() {
        let t = t_body(r#"{"a":"1","b":"2"}"#);
        let r = judge_c(
            &one_step(),
            vec![
                cond(A, Src::Body, "$.a", Op::Eq, "x"),
                cond(A, Src::Body, "$.b", Op::Eq, "y"),
            ],
            &t,
        );
        assert_eq!(r.reason.as_deref(), Some("1"));
        assert_eq!(r.detail.as_deref(), Some("a = x"));
    }

    #[test]
    fn scenario_failure_beats_conditions() {
        let t = tr(vec![st(
            A,
            Some(resp_with(503, "{}", &[])),
            Some("status 503 != 200"),
        )]);
        let r = judge_c(
            &one_step(),
            vec![cond(A, Src::Body, "$.v", Op::Eq, "x")],
            &t,
        );
        assert_eq!(r.reason.as_deref(), Some("HTTP 503"));
        assert_eq!(r.detail, None);
    }

    #[test]
    fn cond_step_missing_is_config_error_before_truncation() {
        let mut t = t_body("{}");
        t.truncated = true;
        let c = cond(
            "01HX0000000000000000000009",
            Src::Body,
            "$.resultCode",
            Op::Eq,
            "0000",
        );
        let r = judge_c(&two_steps(), vec![c], &t);
        assert_eq!(r.verdict, Verdict::ConfigError);
        assert_eq!(r.reason.as_deref(), Some("조건 기준 스텝 없음"));
        assert_eq!(r.detail.as_deref(), Some("resultCode = 0000"));
    }

    #[test]
    fn body_root_and_bracket_target_labels() {
        let r = judge_c(
            &one_step(),
            vec![cond(A, Src::Body, "$", Op::NotEmpty, "")],
            &t_body(""),
        );
        assert_eq!(r.detail.as_deref(), Some("본문 값 있음"));
        let r = judge_c(
            &one_step(),
            vec![cond(A, Src::Body, "$['a b'][0]", Op::Exists, "")],
            &t_body("{}"),
        );
        assert_eq!(r.detail.as_deref(), Some("['a b'][0] 키 있음"));
    }

    #[test]
    fn shown_cuts_at_char_boundary_with_ellipsis() {
        let s = shown(&"가".repeat(300));
        assert_eq!(s.chars().count(), 200);
        assert!(s.ends_with('…'));
        let s = shown(&"😀".repeat(300));
        assert_eq!(s.chars().count(), 200);
        assert!(s.ends_with('…'));
        let exact = "가".repeat(200);
        assert_eq!(shown(&exact), exact);
    }

    #[test]
    fn shown_prefix_cut_matches_full_normalize_when_controls_straddle_cut() {
        // reference = the old algorithm (normalize whole string, then cut)
        fn old(s: &str) -> String {
            let n = normalize_chars(s);
            if n.chars().count() <= SHOWN_MAX_CHARS {
                return n;
            }
            let mut out: String = n.chars().take(SHOWN_MAX_CHARS - 1).collect();
            out.push('…');
            out
        }
        for pos in [197usize, 198, 199, 200, 201, 202] {
            for c in ['\n', '\u{202E}', '\u{200B}', '\u{2028}', 'x'] {
                let mut s: String = "가".repeat(pos);
                s.push(c);
                s.push_str(&"😀\t".repeat(300));
                assert_eq!(shown(&s), old(&s), "pos={pos} c={c:?}");
            }
        }
        let exact: String = "a\n".repeat(100);
        assert_eq!(shown(&exact), old(&exact));
        let over: String = "a\n".repeat(100) + "\u{200B}";
        assert_eq!(shown(&over), old(&over));
    }

    #[test]
    fn shown_replaces_cf_and_controls() {
        assert_eq!(
            shown("a\u{202E}b\u{200B}c\u{FEFF}d\ne\tf\u{2028}g\u{2029}h"),
            "a b c d e f g h"
        );
    }

    #[test]
    fn no_condition_results_have_null_detail() {
        let t = tr(vec![st(A, Some(resp(503, 10)), Some("status"))]);
        let r = judge(&one_step(), &panel(LatencySource::Total), &t, 1);
        assert_eq!(r.detail, None);
        let r = judge(
            &one_step(),
            &panel(LatencySource::Step { step_id: B.into() }),
            &t,
            1,
        );
        assert_eq!(r.detail, None);
    }

    #[tokio::test]
    async fn run_check_condition_step_missing_sends_nothing() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200))
            .expect(0)
            .mount(&server)
            .await;
        let (db, id) = db_with(&yaml_for(&format!("{}/a", server.uri()))).await;
        let p = PanelConfig {
            scenario_id: id,
            conditions: vec![cond(
                "01HX0000000000000000000009",
                Src::Body,
                "$.v",
                Op::Eq,
                "x",
            )],
            ..PanelConfig::default()
        };
        let (trace, r) = run_check(&db, &p).await;
        assert!(trace.is_none());
        assert_eq!(r.verdict, Verdict::ConfigError);
        assert_eq!(r.reason.as_deref(), Some("조건 기준 스텝 없음"));
    }

    #[tokio::test]
    async fn run_check_condition_fail_against_wiremock() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"resultCode":"E1023"}"#))
            .mount(&server)
            .await;
        let (db, id) = db_with(&yaml_for(&format!("{}/a", server.uri()))).await;
        let p = PanelConfig {
            scenario_id: id,
            conditions: vec![cond(A, Src::Body, "$.resultCode", Op::Eq, "0000")],
            ..PanelConfig::default()
        };
        let (trace, r) = run_check(&db, &p).await;
        assert!(trace.is_some());
        assert_eq!(r.verdict, Verdict::Fail);
        assert_eq!(r.reason.as_deref(), Some("E1023"));
    }

    // ---- 표시 전용 항목 (polish Task 4) ----

    use super::super::config::{DisplayItem, DisplaySource as Dsp};

    fn ditem(step: &str, source: Dsp, path: &str) -> DisplayItem {
        DisplayItem {
            step_id: step.into(),
            source,
            path: path.into(),
        }
    }

    fn dpanel(items: Vec<DisplayItem>) -> PanelConfig {
        PanelConfig {
            display_items: items,
            ..panel(LatencySource::Total)
        }
    }

    #[test]
    fn display_values_table() {
        let two = dpanel(vec![
            ditem(A, Dsp::Body, "$.resultCode"),
            ditem(A, Dsp::Body, "$.message"),
        ]);
        let t = t_body(r#"{"resultCode":"0000","message":"정상"}"#);
        assert_eq!(
            display_values(&two, &t),
            vec![Some("0000".to_string()), Some("정상".to_string())]
        );
        // 경로 없음
        let t = t_body(r#"{"resultCode":"0000"}"#);
        assert_eq!(
            display_values(&two, &t),
            vec![Some("0000".to_string()), None]
        );
        // 스텝 미실행
        let other = dpanel(vec![ditem(B, Dsp::Status, "")]);
        assert_eq!(display_values(&other, &t), vec![None]);
        // 응답 없음(전송 실패)
        let noresp = tr(vec![st(A, None, Some("boom"))]);
        assert_eq!(
            display_values(&dpanel(vec![ditem(A, Dsp::Status, "")]), &noresp),
            vec![None]
        );
        // 잘림
        let mut r = resp_with(200, r#"{"a":1}"#, &[]);
        r.body_truncated = true;
        let tt = tr(vec![st(A, Some(r), None)]);
        assert_eq!(
            display_values(&dpanel(vec![ditem(A, Dsp::Body, "$.a")]), &tt),
            vec![None]
        );
        // 비JSON
        assert_eq!(
            display_values(&dpanel(vec![ditem(A, Dsp::Body, "$.a")]), &t_body("nope")),
            vec![None]
        );
        // 감싼 JSON 풀림
        let wrapped = serde_json::to_string(&r#"{"a":"v"}"#).unwrap();
        assert_eq!(
            display_values(&dpanel(vec![ditem(A, Dsp::Body, "$.a")]), &t_body(&wrapped)),
            vec![Some("v".to_string())]
        );
        // 안쪽 필드의 감싼 JSON도 풀림
        let nested = r#"{"data":"{\"a\":\"w\"}"}"#;
        assert_eq!(
            display_values(
                &dpanel(vec![ditem(A, Dsp::Body, "$.data.a")]),
                &t_body(nested)
            ),
            vec![Some("w".to_string())]
        );
        // 헤더 대소문자 무시
        let th = tr(vec![st(
            A,
            Some(resp_with(200, "", &[("X-Trace", "t1")])),
            None,
        )]);
        assert_eq!(
            display_values(&dpanel(vec![ditem(A, Dsp::Header, "x-trace")]), &th),
            vec![Some("t1".to_string())]
        );
        assert_eq!(
            display_values(&dpanel(vec![ditem(A, Dsp::Header, "x-none")]), &th),
            vec![None]
        );
        // 상태
        assert_eq!(
            display_values(&dpanel(vec![ditem(A, Dsp::Status, "")]), &th),
            vec![Some("200".to_string())]
        );
        // 300자 → 200자 …
        let long = format!(r#"{{"a":"{}"}}"#, "x".repeat(300));
        let v = display_values(&dpanel(vec![ditem(A, Dsp::Body, "$.a")]), &t_body(&long));
        let v = v[0].clone().unwrap();
        assert_eq!(v.chars().count(), 200);
        assert!(v.ends_with('…'));
        // JSON null → Some("")
        assert_eq!(
            display_values(
                &dpanel(vec![ditem(A, Dsp::Body, "$.a")]),
                &t_body(r#"{"a":null}"#)
            ),
            vec![Some(String::new())]
        );
    }

    #[test]
    fn display_number_text_is_js_notation() {
        let body = r#"{"a":1.0,"b":1e16,"c":0.000001,"d":100.25,"e":12345678901234567890}"#;
        for (path, want) in [
            ("$.a", "1"),
            ("$.b", "10000000000000000"),
            ("$.c", "0.000001"),
            ("$.d", "100.25"),
            ("$.e", "12345678901234567890"),
        ] {
            assert_eq!(
                display_values(&dpanel(vec![ditem(A, Dsp::Body, path)]), &t_body(body)),
                vec![Some(want.to_string())],
                "{path}"
            );
        }
    }

    #[test]
    fn non_number_values_keep_engine_text() {
        let body = r#"{"s":"1.0","arr":[1.0,2],"o":{"k":1.0},"t":true,"n":null}"#;
        for (path, want) in [
            ("$.s", "1.0"),
            ("$.arr", "[1.0,2]"),
            ("$.o", r#"{"k":1.0}"#),
            ("$.t", "true"),
        ] {
            assert_eq!(
                display_values(&dpanel(vec![ditem(A, Dsp::Body, path)]), &t_body(body)),
                vec![Some(want.to_string())],
                "{path}"
            );
        }
    }

    fn yaml_run_panel(id: String, items: Vec<DisplayItem>) -> PanelConfig {
        PanelConfig {
            scenario_id: id,
            display_items: items,
            ..PanelConfig::default()
        }
    }

    #[tokio::test]
    async fn display_step_missing_is_not_config_error() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;
        let (db, id) = db_with(&yaml_for(&format!("{}/a", server.uri()))).await;
        let p = yaml_run_panel(id, vec![ditem(B, Dsp::Status, "")]);
        let (_, r) = run_check(&db, &p).await;
        assert_eq!(r.verdict, Verdict::Ok);
        assert_eq!(r.display, vec![None]);
    }

    #[tokio::test]
    async fn display_filled_on_fail_verdict() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"resultCode":"E1"}"#))
            .mount(&server)
            .await;
        let (db, id) = db_with(&yaml_for(&format!("{}/a", server.uri()))).await;
        let mut p = yaml_run_panel(id, vec![ditem(A, Dsp::Body, "$.resultCode")]);
        p.conditions = vec![cond(A, Src::Body, "$.resultCode", Op::Eq, "0000")];
        let (_, r) = run_check(&db, &p).await;
        assert_eq!(r.verdict, Verdict::Fail);
        assert_eq!(r.display, vec![Some("E1".to_string())]);
    }

    #[tokio::test]
    async fn display_empty_without_trace() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(3)))
            .mount(&server)
            .await;
        let (db, id) = db_with(&yaml_for(&format!("{}/slow", server.uri()))).await;
        let mut p = yaml_run_panel(id, vec![ditem(A, Dsp::Status, "")]);
        p.timeout_seconds = 1;
        let (trace, r) = run_check(&db, &p).await;
        assert!(trace.is_none());
        assert!(r.display.is_empty());
    }

    // ---- 동등성: 새 판정기(엔진 `checks::cmp`) == 옛 모니터 코드(`mod reference`) (body-check A1, R6) ----

    const ALL_SRCS: [Src; 4] = [Src::Body, Src::Header, Src::Status, Src::BodyText];
    const ALL_OPS: [Op; 10] = [
        Op::Exists,
        Op::NotEmpty,
        Op::Eq,
        Op::Ne,
        Op::Contains,
        Op::Gt,
        Op::Lt,
        Op::Gte,
        Op::Lte,
        Op::OneOf,
    ];
    const ALL_FLAGS: [(bool, bool); 4] =
        [(false, false), (true, false), (false, true), (true, true)];

    /// 비교값·헤더 값·본문 글자로 쓰는 입력 — ASCII·한글·ß·İ·K(U+212A)·Σ/ς·빈 글자·숫자 글자·
    /// 감싼 JSON 글자·목록 글자.
    const EQ_TEXTS: &[&str] = &[
        "",
        "  ",
        "Hello World",
        "hello world",
        " HELLO ",
        "hello",
        "한글",
        "한글 본문",
        "Straße",
        "STRASSE",
        "ß",
        "ẞ",
        "İstanbul",
        "i\u{307}stanbul",
        "istanbul",
        "İ",
        "\u{212A}elvin",
        "kelvin",
        "KELVIN",
        "ΣΑΣ",
        "σας",
        "σασ",
        "ς",
        "12",
        " 12 ",
        "12.0",
        "1.0",
        "1e21",
        "1000000000000000000000",
        "-3.5",
        "NaN",
        "inf",
        "abc",
        "0000",
        "\"0000\"",
        "0000, 0001",
        "x, , hello world",
        "[]",
        "{}",
        "true",
        "null",
        r#"{"code":"0000"}"#,
        r#""{\"code\":\"0000\"}""#,
    ];

    /// 본문 — JSON 객체(숫자 `1.0`/`1e21`·감싼 JSON 필드·중첩 감싼 JSON)·뿌리가 감싼 JSON 글자·
    /// 배열·숫자 뿌리·공백 두른 JSON·JSON 아님·빈 본문.
    fn eq_bodies() -> Vec<String> {
        let wrap = |v: &serde_json::Value| serde_json::to_string(v).unwrap();
        let deep = serde_json::json!({"c": "[1,2]"});
        let nested = serde_json::json!({"b": "x", "code": "0000", "deep": wrap(&deep)});
        let big = serde_json::json!({
            "a": "Hello World", "code": "0000", "n": 1.0, "i": 12, "big": 1e21, "neg": -3.5,
            "s": "Straße", "k": "\u{212A}elvin", "di": "İstanbul", "g": "ΣΑΣ", "h": "한글 본문",
            "e": "", "z": null, "t": true, "arr": [], "obj": {}, "sarr": "[]", "sobj": "{}",
            "nested": wrap(&nested), "num_s": " 12 ", "list": [1, "x", {"a": 2}],
        });
        vec![
            wrap(&big),
            // 뿌리가 감싼 JSON 글자
            wrap(&serde_json::Value::String(r#"{"code":"0000"}"#.into())),
            r#"[1,"x",{"a":2}]"#.into(),
            "12".into(),
            "1.0".into(),
            "1e21".into(),
            "  {\"code\":\" 0000 \", \"n\": 12}  ".into(),
            "Hello World 한글 Straße İstanbul \u{212A}elvin ΣΑΣ".into(),
            String::new(),
        ]
    }

    const EQ_PATHS: &[&str] = &[
        "$",
        "$.a",
        "$.code",
        "$.n",
        "$.i",
        "$.big",
        "$.neg",
        "$.s",
        "$.k",
        "$.di",
        "$.g",
        "$.h",
        "$.e",
        "$.z",
        "$.t",
        "$.arr",
        "$.obj",
        "$.sarr",
        "$.sobj",
        "$.nested.b",
        "$.nested.code",
        "$.nested.deep.c[1]",
        "$.num_s",
        "$[2].a",
        "$.missing",
    ];

    /// Body 경로에서 쓰는 비교값 — 본문 경로마다 `EQ_TEXTS` 전부를 돌리면 debug에서 너무 느려
    /// 받은 값과 겹치는 글자 위주로 고른다(대소문자·숫자 표기·감싼 JSON 포함).
    const EQ_BODY_VALUES: &[&str] = &[
        "",
        "hello world",
        " HELLO ",
        "한글",
        "STRASSE",
        "straße",
        "istanbul",
        "i\u{307}stanbul",
        "kelvin",
        "σας",
        "12",
        " 12 ",
        "1",
        "1e21",
        "1000000000000000000000",
        "-3.5",
        "0000",
        "0000, 0001",
        "[]",
        "true",
        "x",
        r#"{"code":"0000"}"#,
    ];

    fn eq_cond(src: Src, path: &str, op: Op, value: &str, (ic, tm): (bool, bool)) -> Condition {
        Condition {
            ignore_case: ic,
            trim: tm,
            ..cond(A, src, path, op, value)
        }
    }

    /// 한 응답에 대해 조건 목록 각각을 옛·새 판정기로 평가해 같은지. 평가한 조합 수를 돌려준다.
    fn eq_compare(
        resp: TracedResponse,
        conds: impl Iterator<Item = Condition>,
        seen: &mut Vec<Src>,
    ) -> usize {
        let sc = one_step();
        let mut all = Vec::new();
        collect_scenario_http_steps(&sc, &mut all);
        let t = tr(vec![st(A, Some(resp), None)]);
        let mut p = panel(LatencySource::Total);
        let mut n = 0;
        for c in conds {
            if !seen.contains(&c.source) {
                seen.push(c.source);
            }
            p.conditions = vec![c];
            let live = eval_conditions(&all, &p, &t, 1);
            let old = reference::eval_conditions(&all, &p, &t, 1);
            assert_eq!(
                live, old,
                "{:?} / {:?}",
                p.conditions[0], t.steps[0].response
            );
            n += 1;
        }
        n
    }

    fn values_for(op: Op, values: &'static [&'static str]) -> &'static [&'static str] {
        if op.needs_value() { values } else { &[""] }
    }

    #[test]
    fn equivalence_all_sources_ops_options() {
        let mut n = 0usize;
        let mut seen = Vec::new();
        // Body·BodyText: 본문마다, 잘린 본문(`body_truncated`)도.
        for body in eq_bodies() {
            for truncated in [false, true] {
                let mut r = resp_with(200, &body, &[]);
                r.body_truncated = truncated;
                let body_conds = EQ_PATHS.iter().flat_map(|path| {
                    ALL_OPS.iter().flat_map(move |&op| {
                        ALL_FLAGS.iter().flat_map(move |&f| {
                            values_for(op, EQ_BODY_VALUES)
                                .iter()
                                .map(move |v| eq_cond(Src::Body, path, op, v, f))
                        })
                    })
                });
                n += eq_compare(r.clone(), body_conds, &mut seen);
                let text_conds = ALL_OPS.iter().flat_map(|&op| {
                    ALL_FLAGS.iter().flat_map(move |&f| {
                        values_for(op, EQ_TEXTS)
                            .iter()
                            .map(move |v| eq_cond(Src::BodyText, "", op, v, f))
                    })
                });
                n += eq_compare(r, text_conds, &mut seen);
            }
        }
        // BodyText: 입력 글자 각각이 본문 전체일 때.
        for body in EQ_TEXTS {
            let conds = ALL_OPS.iter().flat_map(|&op| {
                ALL_FLAGS.iter().flat_map(move |&f| {
                    values_for(op, EQ_TEXTS)
                        .iter()
                        .map(move |v| eq_cond(Src::BodyText, "", op, v, f))
                })
            });
            n += eq_compare(resp_with(200, body, &[]), conds, &mut seen);
        }
        // Header: 입력 글자 각각이 헤더 값일 때 — 이름 대소문자·앞뒤 공백·없는 헤더·인증 헤더.
        for hv in EQ_TEXTS {
            let r = resp_with(200, "", &[("X-A", hv), ("Authorization", hv)]);
            let conds = ["x-a", " X-A ", "x-none", "authorization"]
                .iter()
                .flat_map(|path| {
                    ALL_OPS.iter().flat_map(move |&op| {
                        ALL_FLAGS.iter().flat_map(move |&f| {
                            values_for(op, EQ_TEXTS)
                                .iter()
                                .map(move |v| eq_cond(Src::Header, path, op, v, f))
                        })
                    })
                });
            n += eq_compare(r, conds, &mut seen);
        }
        // Status.
        for status in [200u16, 404, 503] {
            let conds = ALL_OPS.iter().flat_map(|&op| {
                ALL_FLAGS.iter().flat_map(move |&f| {
                    [
                        "200", " 200 ", "200.0", "2", "20", "404, 200", "503, x", "abc", "",
                    ]
                    .iter()
                    .map(move |v| eq_cond(Src::Status, "", op, v, f))
                })
            });
            n += eq_compare(resp_with(status, "", &[]), conds, &mut seen);
        }
        // 네 출처 × 열 연산 × 옵션 넷이 모두 돌았는지 — 조합 수를 고정한다(표를 줄이면 RED).
        let bodies = eq_bodies().len();
        let per_op = |vals: usize| (2 + 8 * vals) * 4; // Exists·NotEmpty는 비교값 1개
        let body_n = bodies * 2 * EQ_PATHS.len() * per_op(EQ_BODY_VALUES.len());
        let text_n = (bodies * 2 + EQ_TEXTS.len()) * per_op(EQ_TEXTS.len());
        let header_n = EQ_TEXTS.len() * 4 * per_op(EQ_TEXTS.len());
        let status_n = 3 * (10 * 9 * 4);
        assert_eq!(n, body_n + text_n + header_n + status_n);
        assert!(ALL_SRCS.iter().all(|s| seen.contains(s)), "{seen:?}");
        eprintln!(
            "equivalence: {n} 조합 (body {body_n} · body_text {text_n} · header {header_n} · status {status_n})"
        );
    }

    /// 여러 조건이 한 판정에서 본문 JSON 캐시를 나눠 쓸 때도 같다 — 처음 깨진 조건이 같다.
    #[test]
    fn equivalence_multi_condition_panels() {
        let mut n = 0usize;
        for body in eq_bodies() {
            for &f in &ALL_FLAGS {
                for &op in &ALL_OPS {
                    for v in values_for(op, EQ_BODY_VALUES) {
                        let conds: Vec<Condition> = EQ_PATHS
                            .iter()
                            .map(|p| eq_cond(Src::Body, p, op, v, f))
                            .chain(std::iter::once(eq_cond(Src::BodyText, "", op, v, f)))
                            .collect();
                        let sc = one_step();
                        let mut all = Vec::new();
                        collect_scenario_http_steps(&sc, &mut all);
                        let t = tr(vec![st(A, Some(resp_with(200, &body, &[])), None)]);
                        let p = PanelConfig {
                            conditions: conds,
                            ..panel(LatencySource::Total)
                        };
                        assert_eq!(
                            eval_conditions(&all, &p, &t, 1),
                            reference::eval_conditions(&all, &p, &t, 1),
                            "{body} {op:?} {v:?} {f:?}"
                        );
                        n += 1;
                    }
                }
            }
        }
        assert!(n > 0);
    }

    /// 표시 전용 본문 값도 옛 글자와 같다(`value_text` → 엔진 `got_from_json`).
    #[test]
    fn equivalence_display_body_values() {
        for body in eq_bodies() {
            let t = tr(vec![st(A, Some(resp_with(200, &body, &[])), None)]);
            let items: Vec<DisplayItem> = EQ_PATHS.iter().map(|p| ditem(A, Dsp::Body, p)).collect();
            let live = display_values(&dpanel(items), &t);
            let old: Vec<Option<String>> = EQ_PATHS
                .iter()
                .map(|p| reference::display_body_value(&body, p))
                .collect();
            assert_eq!(live, old, "{body}");
        }
    }

    // ---- 본문 검사 실패 사유 (body-check A1, R8) ----

    #[test]
    fn classify_body_check() {
        let one = one_step();
        let mut all = Vec::new();
        collect_scenario_http_steps(&one, &mut all);
        let h = all.first().copied();
        for err in [
            r#"body check #1: $.code "E1001" != "0000""#,
            r#"body check #2: body contains "Exception""#,
            "body check #3: invalid: 값을 따옴표로 감싸세요(예: \"0001\")",
        ] {
            let row = st(A, Some(resp(200, 10)), Some(err));
            assert_eq!(classify(h, &row, err), "본문 검사 실패", "{err}");
            assert_eq!(classify(h, &row, err), REASON_BODY_CHECK, "{err}");
        }
        // 상태 코드 판정 실패가 먼저다(R2 — 상태 코드에서 실패한 요청은 본문 검사를 안 한다).
        let err = r#"body check #1: $.code "E1001" != "0000""#;
        assert_eq!(
            classify(h, &st(A, Some(resp(500, 10)), Some(err)), err),
            "HTTP 500"
        );
        // 잘못된 헤더가 가장 먼저, 응답 없음은 요청 실패 — 그대로.
        assert_eq!(
            classify(
                h,
                &st(A, Some(resp(200, 10)), Some("invalid header x")),
                "invalid header x"
            ),
            REASON_BAD_REQUEST_BUILD
        );
        assert_eq!(
            classify(h, &st(A, None, Some(err)), err),
            REASON_REQUEST_FAILED
        );
        // 본문 읽기 실패·추출 실패는 그대로.
        let rb = "read body: reset";
        assert_eq!(
            classify(h, &st(A, Some(resp(200, 10)), Some(rb)), rb),
            REASON_READ_BODY
        );
        let ex = "no match: $.t";
        assert_eq!(
            classify(h, &st(A, Some(resp(200, 10)), Some(ex)), ex),
            REASON_EXTRACT
        );
    }

    fn yaml_body_check(url: &str, line: &str) -> String {
        format!(
            "version: 1\nname: s\nsteps:\n  - id: \"{A}\"\n    name: 인증\n    type: http\n    request: {{ method: GET, url: \"{url}\" }}\n    assert:\n      - status: 200\n      - {line}\n"
        )
    }

    const SERVER_BODY: &str = r#"{"code":"E1001-SERVER-VALUE","msg":"한글 오류 메시지"}"#;

    async fn server_with_body() -> MockServer {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_string(SERVER_BODY))
            .mount(&server)
            .await;
        server
    }

    #[tokio::test]
    async fn monitor_body_check_reason_has_no_value() {
        let server = server_with_body().await;
        let yaml = yaml_body_check(
            &format!("{}/a", server.uri()),
            r#"body: { path: $.code, op: eq, value: "0000" }"#,
        );
        let (db, id) = db_with(&yaml).await;
        let p = PanelConfig {
            scenario_id: id,
            ..PanelConfig::default()
        };
        let (trace, r) = run_check(&db, &p).await;
        // 점검 기록의 trace에는 서버 값이 든 오류 글이 남는다(값은 거기서 본다).
        let err = trace.unwrap().steps[0].error.clone().unwrap();
        assert!(err.starts_with("body check #1:"), "{err}");
        assert!(err.contains("E1001-SERVER-VALUE"), "{err}");
        // 사유는 고정 글뿐 — 받은 값은 싣지 않는다.
        assert_eq!(r.verdict, Verdict::Fail);
        assert_eq!(r.reason.as_deref(), Some("본문 검사 실패"));
        assert_eq!(r.detail, None);

        // 스텝이 둘 이상이면 기존 꼴대로 「· 스텝 이름」이 붙는다.
        let t = tr(vec![st(A, Some(resp(200, 10)), Some(&err))]);
        let reason = fail_reason(&two_steps(), &t);
        assert_eq!(reason, "본문 검사 실패 · 인증");
        assert!(!reason.contains("E1001"), "{reason}");
    }

    #[tokio::test]
    async fn monitor_unbound_check_value_is_unbound_reason() {
        let server = server_with_body().await;
        let yaml = yaml_body_check(
            &format!("{}/a", server.uri()),
            r#"body: { path: $.code, op: eq, value: "{{tok}}" }"#,
        );
        let (db, id) = db_with(&yaml).await;
        let p = PanelConfig {
            scenario_id: id,
            ..PanelConfig::default()
        };
        let (trace, r) = run_check(&db, &p).await;
        let row = &trace.unwrap().steps[0];
        assert!(row.error.as_deref().unwrap().starts_with("body check"));
        assert_eq!(row.unbound_vars, vec!["tok".to_string()]);
        assert_eq!(r.verdict, Verdict::ConfigError);
        assert_eq!(r.reason.as_deref(), Some(REASON_UNBOUND_VAR));
    }

    #[tokio::test]
    async fn record_body_unchanged_on_body_check_failure() {
        use super::super::record::build_record_body;
        let server = server_with_body().await;
        let url = format!("{}/a", server.uri());
        // ① 본문 검사 줄이 실패한 점검
        let (db, id) = db_with(&yaml_body_check(
            &url,
            r#"body: { op: not_contains, value: "오류" }"#,
        ))
        .await;
        let p = PanelConfig {
            scenario_id: id,
            ..PanelConfig::default()
        };
        let (trace, r) = run_check(&db, &p).await;
        assert_eq!(r.reason.as_deref(), Some("본문 검사 실패"));
        let rec = build_record_body(trace, 1024);
        let body = &rec.trace.as_ref().unwrap().steps[0]
            .response
            .as_ref()
            .unwrap()
            .body;
        assert_eq!(body, SERVER_BODY);
        assert!(rec.clipped.is_empty());

        // ② 칸 조건이 실패한 점검(본문 검사 줄 없음)
        let (db, id) = db_with(&yaml_for(&url)).await;
        let p = PanelConfig {
            scenario_id: id,
            conditions: vec![cond(A, Src::Body, "$.code", Op::Eq, "0000")],
            ..PanelConfig::default()
        };
        let (trace, r) = run_check(&db, &p).await;
        assert_eq!(r.reason.as_deref(), Some("E1001-SERVER-VALUE"));
        let rec = build_record_body(trace, 1024);
        let body = &rec.trace.as_ref().unwrap().steps[0]
            .response
            .as_ref()
            .unwrap()
            .body;
        assert_eq!(body, SERVER_BODY);
    }

    #[tokio::test]
    async fn record_body_decoded_on_euc_kr_body_check_failure() {
        use super::super::record::build_record_body;
        let (bytes, _, _) = encoding_rs::EUC_KR.encode("오류 발생");
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("content-type", "text/html; charset=euc-kr")
                    .set_body_bytes(bytes.into_owned()),
            )
            .mount(&server)
            .await;
        let (db, id) = db_with(&yaml_body_check(
            &format!("{}/a", server.uri()),
            r#"body: { op: not_contains, value: "오류" }"#,
        ))
        .await;
        let p = PanelConfig {
            scenario_id: id,
            ..PanelConfig::default()
        };
        let (trace, r) = run_check(&db, &p).await;
        assert_eq!(r.reason.as_deref(), Some("본문 검사 실패"));
        let rec = build_record_body(trace, 1024);
        let body = &rec.trace.as_ref().unwrap().steps[0]
            .response
            .as_ref()
            .unwrap()
            .body;
        assert_eq!(body, "오류 발생");
        assert!(rec.clipped.is_empty());
    }

    #[test]
    fn reference_parse_finite_matches_config() {
        for s in EQ_TEXTS.iter().chain(EQ_BODY_VALUES) {
            assert_eq!(
                parse_finite(s).map(f64::to_bits),
                reference::parse_finite(s).map(f64::to_bits),
                "{s:?}"
            );
        }
    }
}
