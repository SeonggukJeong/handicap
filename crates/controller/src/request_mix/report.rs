//! 리포트의 요청별 목표·흐름 나누기 숫자(순수 계산).

use handicap_engine::Scenario;
use handicap_engine::mix::{flow_label, main_mix};
use serde::{Deserialize, Serialize};

use crate::store::metrics::IfBranchRow;

/// 흐름 하나의 시작 수(run 전체).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlowStart {
    pub flow: u32,
    pub name: String,
    pub count: u64,
}

/// 분기 행에서 흐름 나누기 스텝의 것을 떼어 흐름 순서의 목록으로 만든다(고르지 않은 흐름은 0).
/// 시나리오를 못 읽거나 `mix`가 없으면 행을 그대로 돌려주고 `None`.
pub fn split_flow_starts(
    scenario: Option<&Scenario>,
    mut branches: Vec<IfBranchRow>,
) -> (Vec<IfBranchRow>, Option<Vec<FlowStart>>) {
    let Some((_, mix)) = scenario.and_then(|sc| main_mix(&sc.steps)) else {
        return (branches, None);
    };
    let starts = mix
        .flows
        .iter()
        .enumerate()
        .map(|(i, flow)| {
            let label = flow_label(i);
            FlowStart {
                flow: i as u32,
                name: flow.name.clone(),
                count: branches
                    .iter()
                    .filter(|r| r.step_id == mix.id && r.branch == label)
                    .map(|r| r.count.max(0) as u64)
                    .sum(),
            }
        })
        .collect();
    branches.retain(|r| r.step_id != mix.id);
    (branches, Some(starts))
}
