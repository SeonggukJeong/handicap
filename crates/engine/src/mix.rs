//! 흐름 나누기(`type: mix`) 스텝의 검사와 훑기 (request-mix, ADR-0073).
//! 맨 위 본 스텝에만, 시나리오에 하나만 둘 수 있다.

use crate::error::EngineError;
use crate::scenario::{MixStep, Step};
use crate::text_guard::is_forbidden_text_char;

pub const MAX_FLOWS: usize = 50;
pub const MAX_FLOW_NAME_CHARS: usize = 100;

const NOT_TOP_LEVEL: &str =
    "맨 위 본 스텝에만 둘 수 있습니다(반복·조건·동시·다른 흐름 안에는 둘 수 없습니다)";

fn error(mix: &MixStep, reason: impl std::fmt::Display) -> EngineError {
    EngineError::BodyCheckInvalid(format!(
        "흐름 나누기 오류 — 스텝 「{}」({}): {reason}",
        mix.name, mix.id
    ))
}

/// 맨 위가 아닌 자리에서 `mix`를 만난 실행 경로가 내는 오류.
pub(crate) fn nested_error(mix: &MixStep) -> EngineError {
    error(mix, NOT_TOP_LEVEL)
}

/// 흐름 개수·이름·스텝 수.
fn validate_flows(mix: &MixStep) -> Result<(), EngineError> {
    if !(1..=MAX_FLOWS).contains(&mix.flows.len()) {
        return Err(error(
            mix,
            format_args!("흐름은 1개 이상 {MAX_FLOWS}개 이하여야 합니다"),
        ));
    }
    for (i, flow) in mix.flows.iter().enumerate() {
        let n = i + 1;
        if flow.name.trim().is_empty() {
            return Err(error(
                mix,
                format_args!("{n}번째 흐름의 이름이 비어 있습니다"),
            ));
        }
        if flow.name.chars().count() > MAX_FLOW_NAME_CHARS {
            return Err(error(
                mix,
                format_args!("{n}번째 흐름의 이름은 {MAX_FLOW_NAME_CHARS}자 이하여야 합니다"),
            ));
        }
        if flow.name.chars().any(is_forbidden_text_char) {
            return Err(error(
                mix,
                format_args!(
                    "{n}번째 흐름의 이름에 쓸 수 없는 글자(제어·방향 제어·줄 구분 문자)가 있습니다"
                ),
            ));
        }
        if let Some(a) = mix.flows[..i].iter().position(|f| f.name == flow.name) {
            return Err(error(
                mix,
                format_args!("{}번째와 {n}번째 흐름의 이름이 같습니다", a + 1),
            ));
        }
        if flow.steps.is_empty() {
            return Err(error(mix, format_args!("{n}번째 흐름에 스텝이 없습니다")));
        }
    }
    Ok(())
}

/// 본 스텝 목록의 `mix` 규칙. `Scenario::from_yaml`이 부른다.
pub fn validate_main_steps(steps: &[Step]) -> Result<(), EngineError> {
    let mut seen = false;
    for step in steps {
        if let Step::Mix(mix) = step {
            if seen {
                return Err(error(mix, "시나리오에 하나만 둘 수 있습니다"));
            }
            seen = true;
            validate_flows(mix)?;
            if let Some(inner) = mix.flows.iter().find_map(|f| find_mix(&f.steps)) {
                return Err(nested_error(inner));
            }
        } else if let Some(inner) = find_mix(std::slice::from_ref(step)) {
            return Err(nested_error(inner));
        }
    }
    Ok(())
}

/// 깊이까지 훑어 처음 만나는 `mix`.
fn find_mix(steps: &[Step]) -> Option<&MixStep> {
    steps.iter().find_map(|step| match step {
        Step::Http(_) => None,
        Step::Loop(l) => find_mix(&l.do_),
        Step::If(i) => find_mix(&i.then_)
            .or_else(|| i.elif.iter().find_map(|e| find_mix(&e.then_)))
            .or_else(|| find_mix(&i.else_)),
        Step::Parallel(p) => p.branches.iter().find_map(|b| find_mix(&b.steps)),
        Step::Mix(m) => Some(m),
    })
}

/// 어느 깊이에든 `mix`가 있는가.
pub fn contains_mix(steps: &[Step]) -> bool {
    find_mix(steps).is_some()
}

/// 맨 위의 `mix`와 그 자리.
pub fn main_mix(steps: &[Step]) -> Option<(usize, &MixStep)> {
    steps.iter().enumerate().find_map(|(i, step)| match step {
        Step::Mix(m) => Some((i, m)),
        _ => None,
    })
}
