//! 요청별 목표(request-mix, ADR-0073): 시점마다 적은 요청별 횟수(또는 전체와 비율)에서
//! 흐름별 초당 시작 횟수를 구한다. 계산은 여기 한 곳이고 run마다 한 번 한다.

mod counts;
mod explain;
mod plan;
mod schedule;
mod solve;

use serde::{Deserialize, Serialize};

pub use counts::{Counts, FlowCounts, StepCount, StepCounts, step_counts};
pub use explain::{Fixed, Problem, Reason};
pub use plan::{
    FlowSegment, MixPlan, PlanRow, PlanStep, PointPlan, arrivals_until, plan, segments_of,
    starts_ceil,
};
pub(crate) use schedule::ramp_tau;
pub use schedule::{FlowSchedule, OwnArrivals, check_wire};

pub const MAX_ROWS: usize = 200;
pub const MAX_POINTS: usize = 100;
pub const MAX_REPEAT: u32 = 1_000;
/// 31일.
pub const MAX_TOTAL_SECONDS: u64 = 2_678_400;
/// 값 하나, `total_rps`, 한 시점의 합.
pub const MAX_RATE: f64 = 1_000_000.0;
pub const MAX_ROW_URL_CHARS: usize = 2_000;
/// 한 run의 부하기 슬롯 합(`max_in_flight`의 상한).
pub const MAX_TOTAL_SLOTS: u64 = 10_000;

/// run 설정의 `request_mix`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RequestMix {
    pub entry: Entry,
    pub rows: Vec<Row>,
    pub points: Vec<Point>,
    pub repeat: u32,
    /// 시점이 하나일 때만. 둘 이상이면 마지막 시점이 한 번의 길이다.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length_seconds: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Entry {
    /// `values`가 초당 횟수.
    Rate,
    /// 시점마다 `total_rps`가 있고 요청 줄의 `values`는 비율. 흐름·시작 줄은 초당 시작 횟수 그대로다.
    Share,
}

/// 목표를 적는 줄. 셋 가운데 하나만 있다.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steps: Option<Vec<StepRef>>,
    /// 셀 수 있는 요청이 없는 흐름의 이름. 값은 그 흐름의 초당 시작 횟수.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flow: Option<String>,
    /// 흐름 나누기도 셀 수 있는 요청도 없는 시나리오의 초당 시작 횟수.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StepRef {
    pub id: String,
    /// 묶을 때의 메서드와 주소. 화면이 바뀐 것을 알아내는 데만 쓴다.
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Point {
    pub name: String,
    pub at_seconds: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_rps: Option<f64>,
    /// 줄마다 하나.
    pub values: Vec<f64>,
}
