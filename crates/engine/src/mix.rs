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

/// 맨 위 `mix`의 `(자리, 흐름 수)`. 부하 진입점이 run마다 한 번 부른다.
pub(crate) fn main_mix_shape(steps: &[Step]) -> Option<(usize, usize)> {
    main_mix(steps).map(|(at, m)| (at, m.flows.len()))
}

/// 동시 사용자 방식의 흐름 번호: `(vu_id + 그 VU의 반복 번호) mod 흐름 수`.
pub fn closed_flow(vu_id: u32, iter_id: u32, flows: usize) -> usize {
    ((u64::from(vu_id) + u64::from(iter_id)) % flows as u64) as usize
}

/// 도착률 방식의 흐름 번호: `(부하기 번호 + 그 부하기의 시작 순번) mod 흐름 수`.
pub fn arrival_flow(shard_index: u32, arrival: u32, flows: usize) -> usize {
    ((u64::from(shard_index) + u64::from(arrival)) % flows as u64) as usize
}

/// `i`번째(0부터) 흐름의 갈래 이름.
pub fn flow_label(i: usize) -> String {
    format!("flow_{i}")
}

/// 본 스텝을 앞·고른 흐름·뒤 세 조각으로 나눈다. `flow`는 `(mix 자리, 흐름 번호)`이고,
/// 없으면 첫 조각이 전체다.
pub fn segments(steps: &[Step], flow: Option<(usize, usize)>) -> [&[Step]; 3] {
    if let Some((at, i)) = flow
        && let Some(Step::Mix(mix)) = steps.get(at)
    {
        [&steps[..at], &mix.flows[i].steps, &steps[at + 1..]]
    } else {
        [steps, &[], &[]]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenario::Scenario;

    #[test]
    fn four_shards_split_every_tick_evenly() {
        for tick in 0..100u32 {
            let first = (0..4u32).filter(|s| arrival_flow(*s, tick, 2) == 0).count();
            assert_eq!(first, 2, "tick={tick}");
        }
    }

    #[test]
    fn sums_do_not_wrap() {
        assert_eq!(
            closed_flow(u32::MAX, 1, 3),
            (u64::from(u32::MAX) + 1) as usize % 3
        );
        assert_eq!(
            arrival_flow(1, u32::MAX, 3),
            (u64::from(u32::MAX) + 1) as usize % 3
        );
    }

    #[test]
    fn flow_labels_count_from_zero() {
        assert_eq!(flow_label(0), "flow_0");
        assert_eq!(flow_label(12), "flow_12");
    }

    fn http(name: &str) -> String {
        format!(
            "{{ id: \"{name}\", name: {name}, type: http, request: {{ method: GET, url: \"http://x/\" }} }}"
        )
    }

    fn ids(part: &[Step]) -> Vec<&str> {
        part.iter().map(Step::id).collect()
    }

    /// `before` 뒤에 흐름 둘짜리 `mix`, 그 뒤에 `after`.
    fn steps(before: &[&str], after: &[&str]) -> Vec<Step> {
        let mix = format!(
            "{{ id: M, name: m, type: mix, flows: [{{ name: a, steps: [{}] }}, {{ name: b, steps: [{}] }}] }}",
            http("A"),
            http("B")
        );
        let all: Vec<String> = before
            .iter()
            .map(|n| http(n))
            .chain([mix])
            .chain(after.iter().map(|n| http(n)))
            .collect();
        let yaml = format!("version: 1\nname: t\nsteps: [{}]\n", all.join(", "));
        Scenario::from_yaml(&yaml).unwrap().steps
    }

    #[test]
    fn segments_keep_empty_parts_in_place() {
        let first = steps(&[], &["z"]);
        let [pre, flow, post] = segments(&first, Some((0, 0)));
        assert_eq!(
            (ids(pre), ids(flow), ids(post)),
            (vec![], vec!["A"], vec!["z"])
        );

        let middle = steps(&["a"], &["z"]);
        let [pre, flow, post] = segments(&middle, Some((1, 1)));
        assert_eq!(
            (ids(pre), ids(flow), ids(post)),
            (vec!["a"], vec!["B"], vec!["z"])
        );

        let last = steps(&["a"], &[]);
        let [pre, flow, post] = segments(&last, Some((1, 0)));
        assert_eq!(
            (ids(pre), ids(flow), ids(post)),
            (vec!["a"], vec!["A"], vec![])
        );

        let [whole, flow, post] = segments(&middle, None);
        assert_eq!(whole.len(), middle.len());
        assert!(flow.is_empty() && post.is_empty());
    }
}
