//! 요청별 목표(run 설정 `request_mix`, ADR-0073)의 컨트롤러 쪽: 저장 전 검사와 run에 고정하는
//! 계산 결과 스냅샷. 계산은 `handicap_engine::request_mix::plan` 한 곳이다.

pub mod report;

use std::sync::Arc;

use handicap_engine::Scenario;
use handicap_engine::request_mix::{
    MixPlan, PlanRow, arrivals_until, plan, segments_of, starts_ceil,
};
use serde::{Deserialize, Serialize};

use crate::error::ApiError;
use crate::store::runs::Profile;

/// `request_mix`가 있으면 시나리오와 맞춰 계산한다(없으면 `None`). 계산은 요청 하나에 한 번이라
/// 부르는 쪽이 결과를 그대로 넘겨 쓴다.
pub async fn validate(profile: &Profile, yaml: &str) -> Result<Option<Arc<MixPlan>>, ApiError> {
    let Some(mix) = profile.request_mix.clone() else {
        return Ok(None);
    };
    let yaml = yaml.to_owned();
    compute(move || plan(&parse_scenario(&yaml)?, &mix))
        .await
        .map(|p| Some(Arc::new(p)))
}

pub(crate) fn parse_scenario(yaml: &str) -> Result<Scenario, String> {
    Scenario::from_yaml(yaml).map_err(|e| format!("시나리오 파싱 실패: {e}"))
}

/// 무거운 계산을 `spawn_blocking`에서 돌린다. `Err` 글은 400이 된다.
pub(crate) async fn compute<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| {
            // `JoinError`의 글(패닉 메시지)에는 사용자 글자가 들 수 있어 종류만 남긴다.
            tracing::error!(
                panicked = e.is_panic(),
                cancelled = e.is_cancelled(),
                "요청별 목표 계산 작업이 끝나지 못함"
            );
            ApiError::Internal(anyhow::anyhow!("요청별 목표 계산이 끝나지 못했습니다"))
        })?
        .map_err(ApiError::BadRequest)
}

/// `runs.request_mix_snapshot`의 모양 — 리포트가 이것만 읽는다(계산법이 바뀌어도 옛 run은 그대로).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    /// 시나리오의 흐름 순서. 흐름 나누기가 없으면 `[null]`.
    pub flows: Vec<Option<String>>,
    pub rows: Vec<SnapshotRow>,
    pub points: Vec<SnapshotPoint>,
    /// 한 번의 길이.
    pub length_seconds: u32,
    pub repeat: u32,
    /// `[줄][흐름]` — 흐름을 한 번 돌 때 그 줄의 횟수.
    pub counts: Vec<Vec<u32>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SnapshotRow {
    Steps(Vec<SnapshotStep>),
    /// 흐름 번호.
    Flow(usize),
    Start(bool),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnapshotStep {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnapshotPoint {
    pub name: String,
    pub at_seconds: u32,
    /// 줄마다 적은 초당 횟수.
    pub targets: Vec<f64>,
    /// 줄마다 나갈 초당 횟수.
    pub actual: Vec<f64>,
    /// 흐름마다 초당 시작 횟수.
    pub starts: Vec<f64>,
}

impl Snapshot {
    pub fn parse(json: &str) -> Option<Self> {
        serde_json::from_str(json).ok()
    }

    /// 모든 흐름을 더한 초당 시작 횟수의 최댓값(정수로 올림).
    pub fn peak_starts_ceil(&self) -> u32 {
        let peak = self
            .points
            .iter()
            .map(|p| p.starts.iter().sum())
            .fold(0.0, f64::max);
        starts_ceil(peak)
    }

    /// 시작부터 `seconds`까지 계획한 시작 횟수.
    pub fn arrivals_until(&self, seconds: f64) -> f64 {
        let starts: Vec<(u32, &[f64])> = self
            .points
            .iter()
            .map(|p| (p.at_seconds, p.starts.as_slice()))
            .collect();
        let segments = segments_of(&starts, self.length_seconds);
        arrivals_until(&segments, self.repeat, seconds)
    }
}

impl From<&MixPlan> for Snapshot {
    fn from(plan: &MixPlan) -> Self {
        let rows = plan
            .rows
            .iter()
            .map(|row| match row {
                PlanRow::Steps(steps) => SnapshotRow::Steps(
                    steps
                        .iter()
                        .map(|s| SnapshotStep {
                            id: s.id.clone(),
                            name: s.name.clone(),
                        })
                        .collect(),
                ),
                PlanRow::Flow(f) => SnapshotRow::Flow(*f),
                PlanRow::Start => SnapshotRow::Start(true),
            })
            .collect();
        let points = plan
            .points
            .iter()
            .map(|p| SnapshotPoint {
                name: p.name.clone(),
                at_seconds: p.at_seconds,
                targets: p.targets.clone(),
                actual: p.actual.clone(),
                starts: p.starts.clone(),
            })
            .collect();
        Snapshot {
            flows: plan.flows.clone(),
            rows,
            points,
            length_seconds: plan.length_seconds,
            repeat: plan.repeat,
            counts: plan.counts.clone(),
        }
    }
}

pub fn snapshot_json(plan: &MixPlan) -> String {
    serde_json::to_string(&Snapshot::from(plan)).expect("serialize request mix snapshot")
}

#[cfg(test)]
mod tests {
    use handicap_engine::request_mix::{PlanStep, PointPlan};
    use serde_json::json;

    use super::*;

    #[tokio::test]
    async fn a_panic_in_the_work_is_internal_without_its_text() {
        const USER_TEXT: &str = "비밀-흐름-이름";
        let got = compute::<()>(|| panic!("{USER_TEXT}")).await;
        let Err(ApiError::Internal(e)) = got else {
            panic!("internal error expected: {got:?}");
        };
        let text = format!("{e} {e:?}");
        assert!(!text.contains(USER_TEXT), "{text}");
    }

    #[test]
    fn snapshot_shape_and_round_trip() {
        let plan = MixPlan {
            flows: vec![Some("구매".into()), None],
            rows: vec![
                PlanRow::Steps(vec![PlanStep {
                    id: "b".into(),
                    name: "구매하기".into(),
                }]),
                PlanRow::Flow(1),
                PlanRow::Start,
            ],
            points: vec![PointPlan {
                name: "마감".into(),
                at_seconds: 0,
                targets: vec![2.0, 1.0, 0.5],
                actual: vec![2.0, 1.0, 0.5],
                starts: vec![2.0, 1.0],
                problem: None,
            }],
            segments: vec![],
            counts: vec![vec![1, 2], vec![0, 1], vec![1, 0]],
            length_seconds: 10,
            repeat: 2,
            peak_starts: 3.0,
            total_seconds: 20,
            first_arrival_seconds: 1,
        };
        let text = snapshot_json(&plan);
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&text).unwrap(),
            json!({
                "flows": ["구매", null],
                "rows": [
                    { "steps": [{ "id": "b", "name": "구매하기" }] },
                    { "flow": 1 },
                    { "start": true }
                ],
                "points": [{
                    "name": "마감",
                    "at_seconds": 0,
                    "targets": [2.0, 1.0, 0.5],
                    "actual": [2.0, 1.0, 0.5],
                    "starts": [2.0, 1.0]
                }],
                "length_seconds": 10,
                "repeat": 2,
                "counts": [[1, 2], [0, 1], [1, 0]]
            })
        );
        assert_eq!(Snapshot::parse(&text), Some(Snapshot::from(&plan)));
        assert_eq!(Snapshot::parse("{"), None);
        let mut without: serde_json::Value = serde_json::from_str(&text).unwrap();
        without.as_object_mut().unwrap().remove("counts");
        assert_eq!(Snapshot::parse(&without.to_string()), None);
    }
}
