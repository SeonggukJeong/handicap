//! 요청별 목표 미리보기 — 저장도 전송도 하지 않는다. 검사 글은 run 생성과 같은 코드에서 나온다.

use axum::Json;
use axum::extract::{Path, State};
use handicap_engine::request_mix::{
    Counts, MixPlan, PointPlan, Problem, Reason, RequestMix, StepCounts, plan, step_counts,
};
use serde::{Deserialize, Serialize};

use crate::app::AppState;
use crate::error::ApiError;
use crate::request_mix::{compute, parse_scenario};
use crate::store::scenarios;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreviewRequest {
    #[serde(default)]
    pub request_mix: Option<RequestMix>,
}

#[derive(Debug, Serialize)]
pub struct PreviewResponse {
    flows: Vec<FlowOut>,
    needs_start_row: bool,
    steps: Vec<StepOut>,
    #[serde(skip_serializing_if = "Option::is_none")]
    plan: Option<PlanOut>,
}

#[derive(Debug, Serialize)]
struct FlowOut {
    name: Option<String>,
    needs_flow_row: bool,
}

/// `counts`와 `uncounted` 가운데 하나만 있다.
#[derive(Debug, Serialize)]
struct StepOut {
    id: String,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    counts: Option<Vec<u32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    uncounted: Option<&'static str>,
}

#[derive(Debug, Serialize)]
struct PlanOut {
    points: Vec<PointOut>,
    peak_starts: f64,
    total_seconds: u64,
    expected_requests: Vec<f64>,
}

#[derive(Debug, Serialize)]
struct PointOut {
    name: String,
    at_seconds: u32,
    targets: Vec<f64>,
    actual: Vec<f64>,
    starts: Vec<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    problem: Option<ProblemOut>,
}

#[derive(Debug, Serialize)]
struct ProblemOut {
    reasons: Vec<ReasonOut>,
    fixed: FixedOut,
}

/// 번호는 줄 번호(0부터).
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum ReasonOut {
    Pair {
        row: usize,
        needs: usize,
        per: [u32; 2],
        short: f64,
    },
    Tied {
        short: Vec<usize>,
        more: Vec<usize>,
    },
}

#[derive(Debug, Serialize)]
struct FixedOut {
    values: Vec<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    total_rps: Option<f64>,
}

pub async fn preview(
    State(state): State<AppState>,
    Path(scenario_id): Path<String>,
    Json(body): Json<PreviewRequest>,
) -> Result<Json<PreviewResponse>, ApiError> {
    let row = scenarios::get(&state.db, &scenario_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    compute(move || {
        let scenario = parse_scenario(&row.yaml)?;
        let plan = body
            .request_mix
            .map(|mix| plan(&scenario, &mix))
            .transpose()?;
        Ok(response(step_counts(&scenario), plan))
    })
    .await
    .map(Json)
}

fn response(counts: StepCounts, plan: Option<MixPlan>) -> PreviewResponse {
    PreviewResponse {
        flows: counts
            .flows
            .into_iter()
            .map(|f| FlowOut {
                name: f.name,
                needs_flow_row: f.needs_flow_row,
            })
            .collect(),
        needs_start_row: counts.needs_start_row,
        steps: counts
            .steps
            .into_iter()
            .map(|s| {
                let (counts, uncounted) = match s.counts {
                    Counts::PerFlow(counts) => (Some(counts), None),
                    Counts::Conditional => (None, Some("conditional")),
                    Counts::Never => (None, Some("never")),
                };
                StepOut {
                    id: s.id,
                    name: s.name,
                    counts,
                    uncounted,
                }
            })
            .collect(),
        plan: plan.map(plan_out),
    }
}

fn plan_out(plan: MixPlan) -> PlanOut {
    let expected_requests = plan.expected_requests();
    PlanOut {
        points: plan.points.into_iter().map(point_out).collect(),
        peak_starts: plan.peak_starts,
        total_seconds: plan.total_seconds,
        expected_requests,
    }
}

fn point_out(point: PointPlan) -> PointOut {
    PointOut {
        name: point.name,
        at_seconds: point.at_seconds,
        targets: point.targets,
        actual: point.actual,
        starts: point.starts,
        problem: point.problem.map(problem_out),
    }
}

fn problem_out(problem: Problem) -> ProblemOut {
    ProblemOut {
        reasons: problem
            .reasons
            .into_iter()
            .map(|r| match r {
                Reason::Pair {
                    row,
                    needs,
                    per,
                    short,
                } => ReasonOut::Pair {
                    row,
                    needs,
                    per,
                    short,
                },
                Reason::Tied { short, more } => ReasonOut::Tied { short, more },
            })
            .collect(),
        fixed: FixedOut {
            values: problem.fixed.values,
            total_rps: problem.fixed.total_rps,
        },
    }
}
