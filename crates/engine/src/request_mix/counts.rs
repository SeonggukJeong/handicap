//! 횟수표 — 흐름을 한 번 지날 때 스텝마다 요청이 몇 번 나가는가.

use std::collections::HashMap;

use crate::mix::main_mix;
use crate::scenario::{Scenario, Step};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepCounts {
    /// 시나리오의 흐름 순서. 흐름 나누기가 없으면 이름 없는 흐름 하나.
    pub flows: Vec<FlowCounts>,
    /// 본 스텝의 http 스텝, 시나리오 순서. id가 같은 스텝은 하나로 센다(지표가 id로 모인다).
    pub steps: Vec<StepCount>,
    /// 흐름 나누기도 셀 수 있는 요청도 없다.
    pub needs_start_row: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowCounts {
    pub name: Option<String>,
    /// 그 흐름 안의 스텝 가운데 id를 합친 뒤에도 그 흐름에서 셀 수 있게 나가는 것이 없다
    /// (앞·뒤 스텝은 보지 않는다).
    pub needs_flow_row: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepCount {
    pub id: String,
    pub name: String,
    pub counts: Counts,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Counts {
    /// 흐름마다 한 번에 나가는 횟수. 적어도 한 흐름은 1 이상이다.
    PerFlow(Vec<u32>),
    /// 조건에 따라 다르다(`if` 안, `while` loop 안).
    Conditional,
    /// 나가지 않는다(`repeat: 0` 안).
    Never,
}

impl Counts {
    /// 흐름 `flow`를 한 번 지날 때 셀 수 있게 나간다.
    fn sends(&self, flow: usize) -> bool {
        matches!(self, Counts::PerFlow(counts) if counts[flow] > 0)
    }

    /// id가 같은 스텝의 횟수를 더한다.
    fn add(&mut self, other: Counts) {
        match (&mut *self, other) {
            (Counts::PerFlow(a), Counts::PerFlow(b)) => {
                for (a, b) in a.iter_mut().zip(b) {
                    *a = a.saturating_add(b);
                }
            }
            (_, Counts::Never) | (Counts::Conditional, _) => {}
            (_, other) => *self = other,
        }
    }
}

struct Walk<'a> {
    flows: usize,
    steps: Vec<StepCount>,
    index: HashMap<&'a str, usize>,
}

impl<'a> Walk<'a> {
    /// `flow`가 없으면 모든 흐름이 지나는 자리다. 지나간 스텝의 번호를 `found`에 담는다.
    fn visit(
        &mut self,
        steps: &'a [Step],
        times: u64,
        conditional: bool,
        flow: Option<usize>,
        found: &mut Vec<usize>,
    ) {
        for step in steps {
            match step {
                Step::Http(h) => {
                    let counts = self.counts(times, conditional, flow);
                    found.push(self.record(&h.id, &h.name, counts));
                }
                Step::Loop(l) if l.while_.is_some() => {
                    self.visit(&l.do_, times, true, flow, found);
                }
                Step::Loop(l) => {
                    let times = times.saturating_mul(u64::from(l.plain_repeat()));
                    self.visit(&l.do_, times, conditional, flow, found);
                }
                Step::If(i) => {
                    self.visit(&i.then_, times, true, flow, found);
                    for e in &i.elif {
                        self.visit(&e.then_, times, true, flow, found);
                    }
                    self.visit(&i.else_, times, true, flow, found);
                }
                Step::Parallel(p) => {
                    for b in &p.branches {
                        self.visit(&b.steps, times, conditional, flow, found);
                    }
                }
                // 맨 위의 하나는 `step_counts`가 흐름마다 부른다. 다른 자리에는 둘 수 없다.
                Step::Mix(_) => {}
            }
        }
    }

    fn counts(&self, times: u64, conditional: bool, flow: Option<usize>) -> Counts {
        if times == 0 {
            return Counts::Never;
        }
        if conditional {
            return Counts::Conditional;
        }
        let times = u32::try_from(times).unwrap_or(u32::MAX);
        Counts::PerFlow(
            (0..self.flows)
                .map(|f| {
                    if flow.is_none_or(|own| own == f) {
                        times
                    } else {
                        0
                    }
                })
                .collect(),
        )
    }

    /// 스텝의 번호를 낸다.
    fn record(&mut self, id: &'a str, name: &str, counts: Counts) -> usize {
        if let Some(&at) = self.index.get(id) {
            self.steps[at].counts.add(counts);
            return at;
        }
        let at = self.steps.len();
        self.index.insert(id, at);
        self.steps.push(StepCount {
            id: id.to_string(),
            name: name.to_string(),
            counts,
        });
        at
    }
}

pub fn step_counts(scenario: &Scenario) -> StepCounts {
    let steps = &scenario.steps;
    let mix = main_mix(steps);
    let mut walk = Walk {
        flows: mix.map_or(1, |(_, m)| m.flows.len()),
        steps: Vec::new(),
        index: HashMap::new(),
    };
    let Some((at, mix)) = mix else {
        walk.visit(steps, 1, false, None, &mut Vec::new());
        let countable = walk
            .steps
            .iter()
            .any(|s| matches!(s.counts, Counts::PerFlow(_)));
        return StepCounts {
            flows: vec![FlowCounts {
                name: None,
                needs_flow_row: false,
            }],
            steps: walk.steps,
            needs_start_row: !countable,
        };
    };
    walk.visit(&steps[..at], 1, false, None, &mut Vec::new());
    let own: Vec<Vec<usize>> = mix
        .flows
        .iter()
        .enumerate()
        .map(|(i, flow)| {
            let mut found = Vec::new();
            walk.visit(&flow.steps, 1, false, Some(i), &mut found);
            found
        })
        .collect();
    walk.visit(&steps[at + 1..], 1, false, None, &mut Vec::new());
    // 뒤에 나온 같은 id가 횟수를 바꿀 수 있어 다 훑은 뒤에 정한다.
    let flows = mix
        .flows
        .iter()
        .zip(own)
        .enumerate()
        .map(|(i, (flow, own))| FlowCounts {
            name: Some(flow.name.clone()),
            needs_flow_row: !own.iter().any(|&s| walk.steps[s].counts.sends(i)),
        })
        .collect();
    StepCounts {
        flows,
        steps: walk.steps,
        needs_start_row: false,
    }
}
